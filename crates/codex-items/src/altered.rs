//! Which objects a mod gave another shape, and where they stand: the list the
//! routes and the light read (`codex_core::paths::altered`).
//!
//! It is made when a mod brings collision files of objects (`asset/`), and
//! again only when those, the map layouts or the game change. At every other
//! start their names, sizes and times are compared, nothing is read.

use crate::{GameFiles, Result, Source, inside, links, parse_block};
use codex_core::{
    coords::{BlockId, MapName, WorldMapper},
    kept::Unread,
    paths::altered::{FILE, File, Spot},
};
use codex_map::{
    Decompress,
    collision::{Catalog, Kind, Part, Placement, altered::Shape, parts},
    mods::{ModFile, ModFiles, SHAPE, read_file},
};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

const FOLDER: &str = "/asset/aeg";
const FORMAT: u32 = 1;
/// So many boxes in the list at most; with more every object gets a single
/// one. (1,000 objects changed at random have about 200,000.)
const MOST: usize = 300_000;
/// How far around an object is doubted whose shape cannot be measured
/// (metres).
const UNKNOWN_M: f32 = 64.;

/// The mods' collision files by the object's model (`aeg099_001`).
fn changed(mods: &ModFiles) -> BTreeMap<String, Vec<(&str, &ModFile)>> {
    let mut out: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for (path, file) in mods.below(FOLDER) {
        // `aeg099_001_h` and `_l`, the fine and the coarse one.
        let name = path.rsplit('/').next().and_then(|n| n.strip_suffix(SHAPE));
        if let Some((model, "h" | "l")) = name.and_then(|n| n.rsplit_once('_')) {
            out.entry(model.into()).or_default().push((path, file));
        }
    }
    out
}

/// The boxes around one placed object, on its map.
fn placed(
    block: BlockId,
    part: &Part,
    shape: &Shape,
    mapper: &WorldMapper,
) -> Option<(MapName, Vec<Spot>)> {
    let from = part.transform.position;
    let around = [from.map(|v| v - UNKNOWN_M), from.map(|v| v + UNKNOWN_M)];
    let boxes = match shape {
        Shape::Same => return None,
        Shape::Within(all) => all.iter().map(|&b| part.transform.corners(b)).collect(),
        Shape::Unknown => vec![Placement::IDENTITY.corners(around)],
    };
    let place = |p| links::place(block, p, mapper).or_else(|| inside::place(block, p, mapper));
    // The corners go by the object: one beyond a border keeps to its map.
    let at = place(from)?;
    let spot = |corners: [[f32; 3]; 8]| {
        // The map's pixels run south, the layout's metres north.
        let corners = corners.map(|[x, y, z]| {
            [
                at.at[0] + x - from[0],
                at.at[1] - (z - from[2]),
                at.at[2] + y - from[1],
            ]
        });
        let to = |pick: fn(f32, f32) -> f32| {
            corners
                .into_iter()
                .reduce(|a, b| std::array::from_fn(|i| pick(a[i], b[i])))
                .unwrap()
        };
        [to(f32::min), to(f32::max)]
    };
    let mut spots: Vec<Spot> = boxes.into_iter().map(spot).collect();
    spots.retain(|s| s.iter().flatten().all(|v| v.is_finite()));
    Some((at.map, spots))
}

/// The boxes of all objects with another shape: `shape` is asked once for
/// each changed model that stands somewhere.
fn spots(
    src: &dyn Source,
    mapper: &WorldMapper,
    changed: &dyn Fn(&str) -> bool,
    shape: &mut dyn FnMut(&str) -> Shape,
    places: &mut usize,
    failed: &mut Vec<String>,
) -> Result<HashMap<MapName, Vec<Spot>>> {
    let mut known: HashMap<String, Shape> = HashMap::new();
    let mut objects: Vec<(MapName, Vec<Spot>)> = Vec::new();
    let mut count = 0;
    src.each_msb(&mut |_, _, name, bytes| {
        let Some(block) = parse_block(name) else {
            return;
        };
        let all = match bytes.and_then(|b| parts(&b)) {
            Ok(all) => all,
            Err(e) => return failed.push(format!("{name}: {e}")),
        };
        for p in all.iter().filter(|p| p.kind == Kind::Asset) {
            if !changed(&p.model) {
                continue;
            }
            let shape = (known.entry(p.model.clone())).or_insert_with(|| shape(&p.model));
            if let Some((map, spots)) = placed(block, p, shape, mapper) {
                count += spots.len();
                objects.push((map, spots));
                if count > MOST {
                    objects.iter_mut().for_each(|(_, s)| *s = whole(s));
                    count = objects.len();
                }
            }
        }
    })?;
    *places = objects.len();
    let mut out: HashMap<MapName, Vec<Spot>> = HashMap::new();
    for (map, spots) in objects {
        out.entry(map).or_default().extend(spots);
    }
    Ok(out)
}

/// One box around all of an object's.
fn whole(spots: &[Spot]) -> Vec<Spot> {
    let join = |a: Spot, b: Spot| {
        [
            std::array::from_fn(|i| a[0][i].min(b[0][i])),
            std::array::from_fn(|i| a[1][i].max(b[1][i])),
        ]
    };
    spots.iter().copied().reduce(join).into_iter().collect()
}

/// Makes sure the list beside the path graphs in `dir` fits the mods; without
/// changed objects there is none. `paths` is the graphs' own fingerprint. Says
/// for the log what was made, if anything.
pub fn ensure(
    game_dir: &Path,
    dir: &Path,
    mods: &ModFiles,
    mapper: &WorldMapper,
    oodle: &dyn Decompress,
    paths: &str,
) -> Result<Option<String>> {
    let file = dir.join(FILE);
    let changed = changed(mods);
    if changed.is_empty() {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("remove {}: {e}", file.display()))
            }
            _ => Ok(None),
        };
    }
    let fingerprint = format!("a{FORMAT}_{paths}_{}", mods.stamp(&[FOLDER]));
    let old = std::fs::read(&file).ok();
    if old
        .and_then(|b| serde_json::from_slice::<File>(&b).ok())
        .is_some_and(|f| f.fingerprint == fingerprint)
    {
        return Ok(None);
    }
    let started = std::time::Instant::now();
    let files = GameFiles::open(game_dir, mods, oodle)?;
    let mut stock = Catalog::open(game_dir, oodle)?;
    let mut unread = Unread::default();
    let (mut same, mut other, mut unknown, mut places) = (0, 0, 0, 0);
    let mut failed = Vec::new();
    let spots = spots(
        &files,
        mapper,
        &|model| changed.contains_key(model),
        &mut |model| {
            let files: Result<Vec<_>> = (changed[model].iter())
                .map(|&(path, file)| Ok((path, unread.read(path, || read_file(file))?)))
                .collect();
            let shape = files.map_or(Shape::Unknown, |f| stock.changed_shape(&f));
            match &shape {
                Shape::Same => same += 1,
                Shape::Within(_) => other += 1,
                Shape::Unknown => unknown += 1,
            }
            shape
        },
        &mut places,
        &mut failed,
    )?;
    let mut held = Source::unread(&files);
    held.extend_from_slice(unread.files());
    // With a file that could not be read it is made anew at the next start.
    let list = File::new(Unread::mark(&held, &fingerprint), spots);
    let json = serde_json::to_vec(&list).map_err(|e| e.to_string())?;
    std::fs::write(&file, json).map_err(|e| format!("write {}: {e}", file.display()))?;
    let mut said = format!(
        "{} collision files of objects: {other} objects with another shape, {unknown} that cannot \
         be measured, {same} like the game's; they stand at {places} places ({:.1}s)",
        mods.below(FOLDER).count(),
        started.elapsed().as_secs_f32()
    );
    for what in held.iter().chain(&failed) {
        said.push_str(&format!("; not read: {what}"));
    }
    Ok(Some(said))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_very_long_list_keeps_one_box_for_each_object() {
        let all = [[[0., 5., 0.], [1., 6., 1.]], [[-3., 7., 0.], [0., 9., 4.]]];
        assert_eq!(whole(&all), [[[-3., 5., 0.], [1., 9., 4.]]]);
        assert!(whole(&[]).is_empty());
    }

    fn part(position: [f32; 3], degrees: [f32; 3]) -> Part {
        Part {
            name: "AEG001_001_9000".into(),
            model: "aeg001_001".into(),
            kind: Kind::Asset,
            transform: Placement {
                position,
                degrees,
                scale: [2., 1., 1.],
            },
            entity: 0,
            instance: 9000,
            display: [0; 8],
            draw: [0; 8],
            collision_mask: [0; 32],
            connection: None,
        }
    }

    #[test]
    fn the_box_stands_where_the_object_stands() {
        let mapper = WorldMapper::new(vec![]);
        let block = parse_block("m60_42_36_00").unwrap();
        let at = links::place(block, [10., 50., 20.], &mapper).unwrap();
        // 6 m long after its scale, 1 m deep, 3 m high, from its own corner.
        let shape = Shape::Within(vec![[[0.; 3], [3., 3., 1.]]]);
        let spot = |part: &Part, shape: &Shape| {
            let (map, spots) = placed(block, part, shape, &mapper)?;
            assert_eq!(spots.len(), 1);
            Some((map, spots[0]))
        };
        let (map, [lo, hi]) = spot(&part([10., 50., 20.], [0.; 3]), &shape).unwrap();
        assert_eq!(map, MapName::Overworld);
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.01);
        let [x, y, h] = at.at;
        assert!(near(lo, [x, y - 1., h]) && near(hi, [x + 6., y, h + 3.]));
        // Each corner is where the layout reader puts it.
        let corner = links::place(block, [16., 53., 21.], &mapper).unwrap().at;
        assert!(near(corner, [hi[0], lo[1], hi[2]]));
        // Turned a quarter: 6 m from north to south, 1 m wide.
        let turned = part([10., 50., 20.], [0., 90., 0.]);
        let (_, [lo, hi]) = spot(&turned, &shape).unwrap();
        assert!((hi[0] - lo[0] - 1.).abs() < 0.01 && (hi[1] - lo[1] - 6.).abs() < 0.01);
        // Unmeasured: all around it. The same shape: nothing.
        let (_, [lo, hi]) = spot(&turned, &Shape::Unknown).unwrap();
        assert!(near(lo, [x - 64., y - 64., h - 64.]) && near(hi, [x + 64., y + 64., h + 64.]));
        assert!(spot(&turned, &Shape::Same).is_none());
    }

    #[test]
    fn only_shape_files_make_an_object_a_changed_one_and_without_them_the_list_goes() {
        let dir = std::env::temp_dir().join(format!("codex-objects-{}", std::process::id()));
        let object = dir.join("mod/asset/aeg/aeg001");
        std::fs::create_dir_all(&object).unwrap();
        let put = |name: &str| std::fs::write(object.join(name), b"x").unwrap();
        let scan = || ModFiles::scan(&[dir.join("mod")]);
        put("aeg001_001.geombnd.dcx");
        put("aeg001_002_l.tpf.dcx");
        assert!(changed(&scan()).is_empty());
        // Looks alone: an old list is gone, and no game file is asked for.
        std::fs::write(dir.join(FILE), b"{}").unwrap();
        let (none, mapper) = (Path::new("/no/game"), WorldMapper::new(vec![]));
        let run = |mods: &ModFiles| ensure(none, &dir, mods, &mapper, &NoOodle, "p");
        assert_eq!(run(&scan()), Ok(None));
        assert!(!dir.join(FILE).exists());
        assert_eq!(run(&scan()), Ok(None), "none to remove");
        put("aeg001_003_h.geomhkxbnd.dcx");
        put("aeg001_003_l.geomhkxbnd.dcx");
        let mods = scan();
        let found = changed(&mods);
        assert_eq!(found.keys().collect::<Vec<_>>(), ["aeg001_003"]);
        assert_eq!(found["aeg001_003"].len(), 2);
        // A list made from these files is taken as it is, without the game.
        let list = |stamp: String| {
            let file = File::new(stamp, HashMap::new());
            std::fs::write(dir.join(FILE), serde_json::to_vec(&file).unwrap()).unwrap();
        };
        list(format!("a{FORMAT}_p_{}", mods.stamp(&[FOLDER])));
        assert_eq!(run(&mods), Ok(None));
        // One of other paths is made anew: only here the game is opened.
        list(format!("a{FORMAT}_q_{}", mods.stamp(&[FOLDER])));
        assert!(run(&mods).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    struct NoOodle;
    impl Decompress for NoOodle {
        fn kraken(&self, _: &[u8], _: usize) -> Result<Vec<u8>> {
            Err("no oodle in tests".into())
        }
    }
}
