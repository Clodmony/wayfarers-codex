//! The explored map: where a character has been, on each map, as cells of
//! a grid over the map image (one pixel per metre).
//!
//! - A cell is `CELL_M` metres square: a quarter of the page's grid (the
//!   game's 256 m map blocks, `app.js`), so its lines fall on the page's.
//!   A whole block is too coarse for this: one walk down a road would
//!   uncover a band of 256 to 512 m. At 64 m a map is at most
//!   `GRID` × `GRID` cells, 8 KB of bits, drawn quickly on a phone.
//! - Cells within `RADIUS_M` of where the player walked count as explored,
//!   so a path along a cell's edge uncovers both sides. Between two
//!   positions close together the way between them counts too (a horse
//!   at full gallop moves a few metres between two positions).
//! - One file per character in the data folder's `explored/`
//!   (`explored/<key>.json`), the cells of each map as a sorted list of
//!   numbers (`row * GRID + column`). The key tells characters apart
//!   (save slot and name, made by the DLL); the name is kept to show it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::coords::MapName;
use crate::kept::Kept;

pub const FORMAT: &str = "wayfarers-codex-explored";
pub const VERSION: u32 = 1;
/// The side of a cell, in metres (map pixels).
pub const CELL_M: f32 = 64.0;
/// Cells per side: 16 384 m, more than any map image.
pub const GRID: u32 = 256;
/// Around the player, this far counts as explored.
pub const RADIUS_M: f32 = 40.0;
/// Two positions further apart than this are a jump (fast travel, a
/// load): only the new one counts.
pub const JUMP_M: f32 = 120.0;
/// Longest character name kept (the game's limit is 16).
const MAX_NAME_CHARS: usize = 32;

/// A character, as the DLL tells them apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    /// File name of its explored map: letters, digits, `-` and `_`.
    pub key: String,
    /// The character's name in the game.
    pub name: String,
}

impl Character {
    /// A character by save slot and name: the key is the slot and a hash
    /// of the name, so the file name never holds the player's text.
    pub fn new(slot: i32, name: &str) -> Character {
        // FNV-1a, 32 bit: stable across builds and platforms.
        let mut h: u32 = 0x811c_9dc5;
        for b in name.as_bytes() {
            h ^= u32::from(*b);
            h = h.wrapping_mul(0x0100_0193);
        }
        let slot = if (0..100).contains(&slot) {
            slot.to_string()
        } else {
            "x".into()
        };
        Character {
            key: format!("slot{slot}-{h:08x}"),
            name: name.chars().take(MAX_NAME_CHARS).collect(),
        }
    }
}

/// The cell of a map pixel, if it is on the grid.
pub fn cell_of(x: f32, y: f32) -> Option<u32> {
    if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 {
        return None;
    }
    let (c, r) = ((x / CELL_M) as u32, (y / CELL_M) as u32);
    (c < GRID && r < GRID).then_some(r * GRID + c)
}

/// The cells within `radius` of the pixel (x, y).
pub fn cells_around(x: f32, y: f32, radius: f32) -> Vec<u32> {
    let mut out = Vec::new();
    if !x.is_finite() || !y.is_finite() {
        return out;
    }
    let lo = |v: f32| ((v - radius) / CELL_M).floor().max(0.0) as i64;
    let hi = |v: f32| ((v + radius) / CELL_M).floor().min(GRID as f32 - 1.0) as i64;
    for r in lo(y)..=hi(y) {
        for c in lo(x)..=hi(x) {
            // The nearest point of the cell to (x, y).
            let (x0, y0) = (c as f32 * CELL_M, r as f32 * CELL_M);
            let dx = x - x.clamp(x0, x0 + CELL_M);
            let dy = y - y.clamp(y0, y0 + CELL_M);
            if dx * dx + dy * dy <= radius * radius {
                out.push(r as u32 * GRID + c as u32);
            }
        }
    }
    out
}

/// One map's explored cells, as bits.
#[derive(Clone, PartialEq)]
struct Bits(Vec<u64>);

impl Default for Bits {
    fn default() -> Self {
        Bits(vec![0; (GRID * GRID / 64) as usize])
    }
}

impl Bits {
    fn has(&self, cell: u32) -> bool {
        self.0
            .get((cell / 64) as usize)
            .is_some_and(|w| w & (1 << (cell % 64)) != 0)
    }

    /// Sets the bit; true if it was not set.
    fn set(&mut self, cell: u32) -> bool {
        let Some(w) = self.0.get_mut((cell / 64) as usize) else {
            return false;
        };
        let bit = 1 << (cell % 64);
        let new = *w & bit == 0;
        *w |= bit;
        new
    }

    fn cells(&self) -> Vec<u32> {
        let mut out = Vec::new();
        for (i, w) in self.0.iter().enumerate() {
            let mut w = *w;
            while w != 0 {
                let b = w.trailing_zeros();
                out.push(i as u32 * 64 + b);
                w &= w - 1;
            }
        }
        out
    }

    fn count(&self) -> usize {
        self.0.iter().map(|w| w.count_ones() as usize).sum()
    }
}

/// One character's explored cells on every map.
#[derive(Clone, Default, PartialEq)]
pub struct Explored {
    maps: BTreeMap<MapName, Bits>,
    /// The last position counted, to count the way from it.
    last: Option<(MapName, f32, f32)>,
}

impl std::fmt::Debug for Explored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let counts: Vec<(MapName, usize)> =
            self.maps.iter().map(|(m, b)| (*m, b.count())).collect();
        f.debug_struct("Explored").field("cells", &counts).finish()
    }
}

/// The file of one character.
#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    cell_m: f32,
    grid: u32,
    character: Character,
    maps: BTreeMap<MapName, Vec<u32>>,
}

impl Explored {
    pub fn has(&self, map: MapName, cell: u32) -> bool {
        self.maps.get(&map).is_some_and(|b| b.has(cell))
    }

    /// The explored cells of a map, sorted.
    pub fn cells(&self, map: MapName) -> Vec<u32> {
        self.maps.get(&map).map_or_else(Vec::new, Bits::cells)
    }

    /// Every map's explored cells, sorted (maps with none left out).
    pub fn all(&self) -> BTreeMap<MapName, Vec<u32>> {
        self.maps
            .iter()
            .map(|(m, b)| (*m, b.cells()))
            .filter(|(_, c)| !c.is_empty())
            .collect()
    }

    pub fn count(&self, map: MapName) -> usize {
        self.maps.get(&map).map_or(0, Bits::count)
    }

    /// Adds the cells of `other` (a file that could be read again later):
    /// nothing explored meanwhile is lost.
    pub fn merge(&mut self, other: &Explored) {
        for (m, b) in &other.maps {
            let mine = self.maps.entry(*m).or_default();
            for (w, o) in mine.0.iter_mut().zip(&b.0) {
                *w |= o;
            }
        }
    }

    /// The player stands at (x, y) on `map`: the cells around it, and
    /// around the way from the last position if it was close, count as
    /// explored. Returns the cells new to the map.
    pub fn walk(&mut self, map: MapName, x: f32, y: f32) -> Vec<u32> {
        if !x.is_finite() || !y.is_finite() {
            return Vec::new();
        }
        let mut points = vec![(x, y)];
        if let Some((m, lx, ly)) = self.last
            && m == map
        {
            let d = (x - lx).hypot(y - ly);
            if d < 1.0 {
                return Vec::new();
            }
            if d <= JUMP_M {
                // Steps of a quarter cell along the way.
                let n = (d / (CELL_M / 4.0)).ceil() as usize;
                points = (1..=n)
                    .map(|i| {
                        let t = i as f32 / n as f32;
                        (lx + (x - lx) * t, ly + (y - ly) * t)
                    })
                    .collect();
            }
        }
        self.last = Some((map, x, y));
        let bits = self.maps.entry(map).or_default();
        let mut new = Vec::new();
        for (px, py) in points {
            for cell in cells_around(px, py, RADIUS_M) {
                if bits.set(cell) {
                    new.push(cell);
                }
            }
        }
        new.sort_unstable();
        new
    }

    /// Forgets the last position (after a load or a character switch).
    pub fn break_way(&mut self) {
        self.last = None;
    }

    fn to_file(&self, character: &Character) -> File {
        File {
            format: FORMAT.into(),
            version: VERSION,
            cell_m: CELL_M,
            grid: GRID,
            character: character.clone(),
            maps: self.all(),
        }
    }

    fn from_file(file: File) -> Result<Explored, String> {
        if file.format != FORMAT {
            return Err(format!("not an explored map (format {:?})", file.format));
        }
        if file.version > VERSION {
            return Err(format!(
                "made by a newer Wayfarer’s Codex (version {})",
                file.version
            ));
        }
        if file.cell_m != CELL_M || file.grid != GRID {
            return Err(format!(
                "cells of {} m on a grid of {} (this version uses {CELL_M} m and {GRID})",
                file.cell_m, file.grid
            ));
        }
        let mut out = Explored::default();
        for (map, cells) in file.maps {
            let bits = out.maps.entry(map).or_default();
            for cell in cells {
                if cell < GRID * GRID {
                    bits.set(cell);
                }
            }
        }
        Ok(out)
    }
}

/// One character's explored map as read from its file.
pub struct Loaded {
    pub data: Explored,
    /// For the page: why the file was set aside or is held.
    pub problem: Option<String>,
    /// The file is there but could not be read: never save over it.
    pub held: bool,
}

/// The `explored/` folder of the data folder.
pub struct ExploredStore {
    dir: PathBuf,
}

impl ExploredStore {
    /// The store in `<data folder>/explored` (made when first written).
    pub fn new(data_dir: &Path) -> ExploredStore {
        ExploredStore {
            dir: data_dir.join("explored"),
        }
    }

    fn path(&self, key: &str) -> Option<PathBuf> {
        crate::store::valid_id(key).then(|| self.dir.join(format!("{key}.json")))
    }

    /// The character's explored map: empty for a new character. A file
    /// that does not parse is set aside (`.unreadable`) and reported, so
    /// the next save does not overwrite it.
    pub fn load(&self, key: &str) -> (Explored, Option<String>) {
        let l = self.read(key, true);
        (l.data, l.problem)
    }

    /// The character's explored map as [`ExploredStore::load`], and
    /// whether its file is there but could not be read (`held`): the
    /// caller then must not save over it and tries again later. `wait`:
    /// first try again for about a second (never on the game's frame
    /// thread).
    pub fn read(&self, key: &str, wait: bool) -> Loaded {
        let empty = |problem: Option<String>, held: bool| Loaded {
            data: Explored::default(),
            problem,
            held,
        };
        let Some(path) = self.path(key) else {
            return empty(Some(format!("bad key {key:?}")), false);
        };
        let got = if wait {
            crate::kept::read_kept(&path)
        } else {
            crate::kept::read_once(&path)
        };
        let bytes = match got {
            Kept::Missing => return empty(None, false),
            Kept::Held(why) => {
                let name = format!("explored/{key}.json");
                return empty(Some(crate::kept::held_sentence(&name, &why)), true);
            }
            Kept::Read(b) => b,
        };
        let ok = |data| Loaded {
            data,
            problem: None,
            held: false,
        };
        match serde_json::from_slice::<File>(&bytes)
            .map_err(|e| e.to_string())
            .and_then(Explored::from_file)
        {
            Ok(e) => ok(e),
            Err(e) => {
                let aside = path.with_extension("json.unreadable");
                let _ = std::fs::rename(&path, &aside);
                empty(
                    Some(format!(
                        "explored/{key}.json: {e} (kept as {key}.json.unreadable)"
                    )),
                    false,
                )
            }
        }
    }

    /// Writes the character's explored map (as every data file: through a
    /// `.tmp` file put on the disk and a rename, so neither a crash nor a
    /// power cut leaves half a file or an empty one).
    pub fn save(&self, character: &Character, explored: &Explored) -> Result<(), String> {
        let path = self
            .path(&character.key)
            .ok_or_else(|| format!("bad key {:?}", character.key))?;
        let mut bytes =
            serde_json::to_vec(&explored.to_file(character)).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        crate::store::write_atomic(&path, &bytes).map_err(|e| e.to_string())
    }

    /// Forgets the character's explored map: its file is removed.
    pub fn forget(&self, key: &str) -> Result<(), String> {
        let path = self.path(key).ok_or_else(|| format!("bad key {key:?}"))?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder in the build's target folder, next to the test
    /// binary (not in the system temp folder).
    fn scratch(name: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let dir = exe
            .parent()
            .unwrap()
            .join("codex-explored-tests")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn cells_and_radius() {
        assert_eq!(cell_of(0.0, 0.0), Some(0));
        assert_eq!(cell_of(64.0, 0.0), Some(1));
        assert_eq!(cell_of(0.0, 64.0), Some(GRID));
        assert_eq!(cell_of(-1.0, 5.0), None);
        assert_eq!(cell_of(16384.0, 5.0), None);
        assert_eq!(cell_of(f32::NAN, 5.0), None);
        // In the middle of a cell: only that one.
        assert_eq!(cells_around(96.0, 96.0, 30.0), vec![GRID + 1]);
        // Near a corner: the four around it.
        let mut c = cells_around(126.0, 126.0, 10.0);
        c.sort_unstable();
        assert_eq!(c, vec![GRID + 1, GRID + 2, 2 * GRID + 1, 2 * GRID + 2]);
        // The diagonal neighbour only within the radius (corner 9.9 m away).
        assert!(!cells_around(121.0, 121.0, 9.0).contains(&(2 * GRID + 2)));
        assert!(cells_around(121.0, 121.0, 10.0).contains(&(2 * GRID + 2)));
        // At the grid's edge nothing outside it.
        assert!(
            cells_around(1.0, 1.0, 40.0)
                .iter()
                .all(|&c| c < GRID * GRID)
        );
    }

    #[test]
    fn walking_counts_the_way_and_not_jumps() {
        let mut e = Explored::default();
        let m = MapName::Overworld;
        let first = e.walk(m, 1000.0, 1000.0);
        assert!(first.contains(&cell_of(1000.0, 1000.0).unwrap()));
        // Standing still: nothing new.
        assert!(e.walk(m, 1000.2, 1000.0).is_empty());
        // 100 m east in one step (a gallop between two reads): the cells
        // along the way count.
        let new = e.walk(m, 1100.0, 1000.0);
        assert!(e.has(m, cell_of(1050.0, 1000.0).unwrap()));
        assert!(!new.is_empty());
        // A jump (fast travel): only around the new place.
        e.walk(m, 3000.0, 1000.0);
        assert!(!e.has(m, cell_of(2000.0, 1000.0).unwrap()));
        assert!(e.has(m, cell_of(3000.0, 1000.0).unwrap()));
        // Another map is its own.
        assert_eq!(e.count(MapName::Underground), 0);
        e.walk(MapName::Underground, 3000.0, 1000.0);
        assert!(e.count(MapName::Underground) > 0);
        assert!(!e.has(MapName::Dlc, cell_of(3000.0, 1000.0).unwrap()));
        // After a break the way back is not filled in.
        e.break_way();
        e.walk(m, 1100.0, 1000.0);
        e.walk(m, 1100.0, 1100.0);
        assert!(!e.has(m, cell_of(2000.0, 1000.0).unwrap()));
        // The cells come sorted.
        let cells = e.cells(m);
        assert!(cells.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn keys_tell_characters_apart() {
        let a = Character::new(0, "Tester");
        let b = Character::new(1, "Tester");
        let c = Character::new(0, "Other");
        assert_ne!(a.key, b.key);
        assert_ne!(a.key, c.key);
        assert_eq!(a, Character::new(0, "Tester"));
        assert!(crate::store::valid_id(&a.key));
        assert!(crate::store::valid_id(
            &Character::new(-1, "<b>x</b>/..").key
        ));
        assert!(!a.key.contains("Tester"));
    }

    #[test]
    fn store_saves_loads_and_forgets() {
        let dir = scratch("store");
        let store = ExploredStore::new(&dir);
        let who = Character::new(2, "Tester");
        let (mut e, problem) = store.load(&who.key);
        assert!(problem.is_none());
        assert_eq!(e, Explored::default());
        e.walk(MapName::Overworld, 3671.0, 7216.0);
        e.walk(MapName::Dlc, 100.0, 100.0);
        let synced = crate::store::SYNCED.with(|n| n.get());
        store.save(&who, &e).unwrap();
        // On the disk before the rename, as every data file.
        assert_eq!(crate::store::SYNCED.with(|n| n.get()), synced + 1);
        let (back, problem) = store.load(&who.key);
        assert!(problem.is_none());
        assert_eq!(back.all(), e.all());
        // Another character starts empty.
        let (other, _) = store.load(&Character::new(3, "Tester").key);
        assert!(other.all().is_empty());
        // The file names the character and nothing of the way taken.
        let text = std::fs::read_to_string(dir.join("explored").join(format!("{}.json", who.key)))
            .unwrap();
        assert!(text.contains("\"name\":\"Tester\""));
        store.forget(&who.key).unwrap();
        store.forget(&who.key).unwrap();
        assert!(store.load(&who.key).0.all().is_empty());
        // A damaged file is set aside and reported.
        std::fs::write(dir.join("explored").join("slot1-0.json"), "{oops").unwrap();
        let (e, problem) = store.load("slot1-0");
        assert!(e.all().is_empty());
        assert!(problem.unwrap().contains("unreadable"));
        assert!(
            dir.join("explored")
                .join("slot1-0.json.unreadable")
                .exists()
        );
        // Keys that are not file names are refused.
        assert!(store.load("../x").1.is_some());
        assert!(store.forget("../x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
