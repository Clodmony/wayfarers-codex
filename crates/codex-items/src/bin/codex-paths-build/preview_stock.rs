//! Stock-archive diagnostics, never a live collision oracle. Emit locally
//! clipped walk surfaces for plots, and compare both lines in the same scene.
use super::line_preview::preview;
use super::*;
use codex_core::{
    coords::{BlockId, WorldMapper},
    corridor::{Profile, Surface, covered_by, footprint_by},
};
use codex_map::{
    collision::{Block, Catalog, Frame, Layer, drops, segment_clear, stack_at, walking::Ground},
    oodle::Oodle,
    pathgraph::{Placement, from_point},
};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Deserialize)]
struct Walk {
    id: usize,
    map: String,
    points: Vec<Point>,
    nodes: Vec<u32>,
    blocks: Vec<String>,
    exact: bool,
    locked: Vec<bool>,
}

const PROFILE: Profile = Profile {
    radius: 0.18,
    height: 1.65,
    step: 0.42,
    min_up: 0.6,
    pitch: 0.16,
    tolerance: 0.42,
};

type Tri = [Point; 3];
struct Patch {
    triangles: HashMap<u32, Vec<Tri>>,
    portals: HashSet<(u32, u32)>,
    boundary: Vec<[Point; 2]>,
}

fn distance(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// The centre may clear a wall yet still hug it. Reject changes inside a
// half-metre of any open mesh edge in the same height band. Subdivide only
// the test, adding half a sample interval to cover the intervening chord.
fn away_from_edge(a: Point, b: Point, [c, d]: [Point; 2]) -> bool {
    for (i, margin) in [0.61, 0.61, 0.85].into_iter().enumerate() {
        if a[i].max(b[i]) + margin < c[i].min(d[i]) || c[i].max(d[i]) + margin < a[i].min(b[i]) {
            return true;
        }
    }
    let [dx, dy] = [d[0] - c[0], d[1] - c[1]];
    let len2 = (dx * dx + dy * dy).max(f32::EPSILON);
    let count = (distance(a, b) / 0.2).ceil().max(1.) as usize;
    (0..=count).all(|i| {
        let p = mix(a, b, i as f32 / count as f32);
        let t = (((p[0] - c[0]) * dx + (p[1] - c[1]) * dy) / len2).clamp(0., 1.);
        distance(p, mix(c, d, t)) > 0.601
    })
}

impl Patch {
    fn load(
        catalog: &mut Catalog,
        frame: Frame,
        regions: &Regions<'_>,
        node: u32,
        focus: &[Point],
    ) -> Result<Self> {
        let meshes: Vec<_> = catalog.nav(frame.id)?.into_iter().map(|(_, m)| m).collect();
        let at = Placement {
            block: frame.id,
            offset: from_point(&frame.origin),
            grid: matches!(frame.id.area(), 60 | 61),
        };
        let members = regions
            .membership(node, &at, &meshes)
            .ok_or("mesh differs from graph")?;
        let mut triangles = HashMap::<u32, Vec<Tri>>::new();
        let mut portals = HashSet::new();
        let mut boundary = Vec::new();
        let mut faces = Vec::new();
        for (m, ids) in meshes.iter().zip(members) {
            let vertex = |id: u32| frame.project(m.vertices[id as usize]);
            for (i, &n) in ids.iter().enumerate() {
                let edges = m.face_edges(i);
                if edges.len() < 3
                    || !edges
                        .iter()
                        .zip(edges.iter().cycle().skip(1))
                        .all(|(e, f)| e.b == f.a)
                {
                    continue;
                }
                let p = vertex(edges[0].a);
                if !focus.iter().any(|q| distance(p, *q) < 48.) {
                    continue;
                }
                let poly: Vec<_> = edges.iter().map(|e| vertex(e.a)).collect();
                let mut borders = Vec::new();
                for (j, e) in edges.iter().enumerate() {
                    let other = e.opposite().filter(|&k| {
                        (k as usize) < ids.len()
                            && m.face_edges(k as usize)
                                .iter()
                                .any(|f| f.opposite() == Some(i as u32) && f.a == e.b && f.b == e.a)
                    });
                    if let Some(k) = other {
                        if distance(vertex(e.a), vertex(e.b)) > 2. * PROFILE.radius {
                            portals.insert((n, ids[k as usize]));
                        }
                    } else {
                        boundary.push([vertex(e.a), vertex(e.b)]);
                        borders.push(j)
                    }
                }
                faces.push((n, poly, borders));
                for e in &edges[1..edges.len() - 1] {
                    triangles
                        .entry(n)
                        .or_default()
                        .push([p, vertex(e.a), vertex(e.b)]);
                }
            }
        }
        println!("{}", json!({"tile":frame.id.name(),"faces":faces}));
        Ok(Self {
            triangles,
            portals,
            boundary,
        })
    }
    fn covers(&self, n: u32, m: u32, a: Point, b: Point) -> bool {
        if !self.portals.contains(&(n, m)) {
            return false;
        }
        let tris = || {
            [n, m]
                .into_iter()
                .filter_map(|k| self.triangles.get(&k))
                .flatten()
                .copied()
        };
        covered_by(tris(), a, b, PROFILE.tolerance)
            && footprint_by(tris(), a, b, PROFILE.radius, PROFILE.step)
            && self.boundary.iter().all(|&edge| away_from_edge(a, b, edge))
    }
}

struct Scene {
    terrain: Block,
    assets: Block,
}

impl Scene {
    fn load(catalog: &mut Catalog, frame: Frame) -> Result<Self> {
        let parts = catalog.parts(frame.id)?;
        let mut load = |layer| {
            catalog.load(frame, &parts, layer, |label, p| {
                drops::member(layer, label, p)
            })
        };
        let (terrain, g) = load(Layer::Low)?;
        let (assets, a) = load(Layer::AssetLow)?;
        eprintln!(
            "{} triangles {} + {}, partial members {} + {}, errors {} + {}",
            frame.id.name(),
            terrain.triangles(),
            assets.triangles(),
            g.partial.len(),
            a.partial.len(),
            g.errors.len(),
            a.errors.len()
        );
        if terrain.triangles() == 0 || !g.errors.is_empty() || !a.errors.is_empty() {
            return Err("missing terrain or decode error".into());
        }
        Ok(Self { terrain, assets })
    }
    fn clear(&self, a: Point, b: Point) -> bool {
        let ground = Ground::new(&self.terrain, PROFILE, |_, _, _| true);
        let lift = |[x, y, z]: Point| [x, y, z + PROFILE.step];
        if !ground.clear(a, b, PROFILE.radius, PROFILE.height)
            || (self.assets.triangles() > 0
                && !segment_clear(
                    &self.assets,
                    lift(a),
                    lift(b),
                    PROFILE.radius,
                    PROFILE.height - PROFILE.step,
                ))
            || !ground.covered(a, b)
            || !ground.footprint(a, b, PROFILE.radius)
        {
            return false;
        }
        let count = (distance(a, b) / PROFILE.pitch).ceil().max(1.) as usize;
        (0..=count).all(|i| {
            ground
                .floor(mix(a, b, i as f32 / count as f32), PROFILE.tolerance)
                .is_some()
        })
    }
    // Offline approximation to the height-near ray. Keep a margin below
    // the first overhead hit. Refuse gaps, ambiguous levels and obstructions.
    fn column(&self, [x, y, h]: Point) -> Option<[f32; 2]> {
        let ground = Ground::new(&self.terrain, PROFILE, |_, _, _| true);
        let floor = ground.floor([x, y, h], 0.6)?.height;
        let mut limit = floor + 1.5;
        for tile in [&self.terrain, &self.assets] {
            if tile.triangles() == 0 {
                continue;
            }
            for hit in stack_at(tile, [x, y]) {
                if hit.height > floor + 0.015 {
                    limit = limit.min(hit.height - 0.12);
                }
            }
            if limit < floor + 0.15
                || !segment_clear(
                    tile,
                    [x, y, floor + 0.08],
                    [x, y, floor + 0.08],
                    0.02,
                    limit - floor - 0.08,
                )
            {
                return None;
            }
        }
        Some([floor, limit])
    }
}

fn mix(a: Point, b: Point, t: f32) -> Point {
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}

impl Walk {
    fn draw(&self, name: &str, patch: &Patch, scene: Option<&Scene>) -> Result<()> {
        let here = |i: usize| self.blocks.get(i).is_some_and(|b| b == name);
        let mut locked = self.locked.clone();
        for (i, pin) in locked.iter_mut().enumerate() {
            *pin |= !self.exact || !here(i);
        }
        let check = |i: usize, a, b| {
            here(i)
                && here(i + 1)
                && !self.locked[i..=i + 1].iter().all(|v| *v)
                && patch.covers(self.nodes[i], self.nodes[i + 1], a, b)
                && scene.is_some_and(|s| s.clear(a, b))
        };
        let old = preview(&self.points, &locked, |_, _, _| false).ok_or("invalid walk")?;
        let new = preview(&self.points, &locked, check).ok_or("invalid walk")?;
        let mut nav = 0;
        let mut tested = 0;
        let mut failed = 0;
        let mut samples = Vec::new();
        let mut remaining = 0.;
        let mut next = 0.;
        for i in (0..old.len() - 1).rev() {
            let j = i / 2;
            let d = distance(old[i], old[i + 1]);
            if new[i..=i + 1] != old[i..=i + 1] {
                tested += 1;
                if !check(j, new[i], new[i + 1]) {
                    failed += 1
                }
            }
            if self.exact
                && here(j)
                && here(j + 1)
                && patch.covers(self.nodes[j], self.nodes[j + 1], old[i], old[i + 1])
            {
                nav += 1
            }
            while d > 0. && next <= remaining + d {
                if here(j) && here(j + 1) {
                    let at = |v: &[Point]| mix(v[i + 1], v[i], (next - remaining) / d);
                    let columns = [at(&old), at(&new)].map(|p| scene.and_then(|s| s.column(p)));
                    samples.push((next, j, at(&old), at(&new), columns));
                }
                next += codex_core::line::STEP;
            }
            remaining += d;
        }
        println!(
            "{}",
            json!({"id":self.id,"tile":name,"old":old,"new":new,"samples":samples,"tested":tested,"failed":failed,"nav":nav,"collision":scene.is_some()})
        );
        Ok(())
    }
}

/// Input is a subset of preview-walks, as a JSON array. Reload one block at a time.
pub fn run(args: &[String]) -> Result<()> {
    let [game, rows, dir, input] = args else {
        return Err("preview-mist <game> <conversions.json> <paths> <walks.json>".into());
    };
    let walks: Vec<Walk> = read(input)?;
    let mapper = WorldMapper::new(read(rows)?);
    let game = Path::new(game);
    let decoder = Oodle::load(game)?;
    let mut catalog = Catalog::open(game, &decoder)?;
    for map in MapName::ALL {
        let mut jobs = BTreeMap::<&str, Vec<&Walk>>::new();
        for w in walks.iter().filter(|w| w.map == map.as_str()) {
            if w.nodes.len() != w.blocks.len() || (w.exact && w.nodes.len() != w.points.len()) {
                return Err("bad walk sizes".into());
            }
            let mut seen = HashSet::new();
            for b in &w.blocks {
                if seen.insert(b) {
                    jobs.entry(b).or_default().push(w);
                }
            }
        }
        if jobs.is_empty() {
            continue;
        }
        let file = |ext: &str| {
            std::fs::read(Path::new(dir).join(format!("{}.{ext}", map.as_str())))
                .map_err(|e| e.to_string())
        };
        let bytes = file("bin")?;
        let index = file("regions.bin")?;
        let g = Graph::from_bytes(&bytes)?;
        let regions =
            Regions::read(&index, &bytes, g.node_count() as u32).ok_or("invalid region index")?;
        for (name, group) in jobs {
            let id = BlockId::parse(name).ok_or("bad block name")?;
            let frame = Frame::mapped(id, map, &mapper).ok_or("unplaced block")?;
            let focus: Vec<_> = group
                .iter()
                .flat_map(|w| w.points.iter().copied())
                .collect();
            let first = group[0];
            let node = first.nodes[first
                .blocks
                .iter()
                .position(|b| b == name)
                .ok_or("missing block")?];
            let patch = Patch::load(&mut catalog, frame, &regions, node, &focus)?;
            let scene = Scene::load(&mut catalog, frame)
                .map_err(|e| eprintln!("{name}: {e}"))
                .ok();
            for w in group {
                w.draw(name, &patch, scene.as_ref())?;
            }
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct Probe {
    tile: String,
    map: String,
    from: Point,
    to: Point,
}

/// Replay the exact proposed segments against the stock scene separately.
/// A disagreement is a diagnostic, never input to the face walk.
pub fn probe(args: &[String]) -> Result<()> {
    let [game, rows, input] = args else {
        return Err("preview-probe <game> <conversions.json> <probes.json>".into());
    };
    let tests: Vec<Probe> = read(input)?;
    let mapper = WorldMapper::new(read(rows)?);
    let game = Path::new(game);
    let decoder = Oodle::load(game)?;
    let mut catalog = Catalog::open(game, &decoder)?;
    let mut jobs = BTreeMap::<(&str, &str), Vec<usize>>::new();
    for (i, p) in tests.iter().enumerate() {
        jobs.entry((&p.map, &p.tile)).or_default().push(i);
    }
    let mut failures = 0;
    for ((name, tile), group) in jobs {
        let id = BlockId::parse(tile).ok_or("invalid tile")?;
        let map = MapName::ALL
            .into_iter()
            .find(|m| m.as_str() == name)
            .ok_or("invalid map")?;
        let frame = Frame::mapped(id, map, &mapper).ok_or("unplaced tile")?;
        let scene = Scene::load(&mut catalog, frame)?;
        let ground = Ground::new(&scene.terrain, PROFILE, |_, _, _| true);
        let lift = |[x, y, z]: Point| [x, y, z + PROFILE.step];
        for i in group {
            let (a, b) = (tests[i].from, tests[i].to);
            let mut why = Vec::new();
            if !ground.clear(a, b, PROFILE.radius, PROFILE.height) {
                why.push("terrain")
            }
            if scene.assets.triangles() > 0
                && !segment_clear(
                    &scene.assets,
                    lift(a),
                    lift(b),
                    PROFILE.radius,
                    PROFILE.height - PROFILE.step,
                )
            {
                why.push("asset")
            }
            if !ground.covered(a, b) {
                why.push("support")
            }
            if !ground.footprint(a, b, PROFILE.radius) {
                why.push("footprint")
            }
            let n = (distance(a, b) / PROFILE.pitch).ceil().max(1.) as usize;
            if (0..=n).any(|j| {
                ground
                    .floor(mix(a, b, j as f32 / n as f32), PROFILE.tolerance)
                    .is_none()
            }) {
                why.push("floor")
            }
            failures += usize::from(!why.is_empty());
            println!("{}", json!([i, why]));
        }
    }
    eprintln!(
        "Collision comparison finished: {} spans, {failures} disagreements",
        tests.len()
    );
    Ok(())
}
