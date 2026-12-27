//! The picked-up state of gathered and mined pickups (stage 45), read live
//! from the game where the item flags are read.
//!
//! The game keeps no event flag for a picked glovewort, ore vein or rare
//! plant ([`codex_items::geom`] has the record format). It keeps:
//!
//! - for tiles that are loaded, the live asset instances of
//!   `CSWorldGeomMan`: per block, a list of `CSWorldGeomIns`. An instance
//!   carries its model id (+0x28) and its layout part (+0x48, whose
//!   `InstanceID` is at +0x08). It is gone when bit 1 of +0x263 is clear
//!   (picked in an earlier visit: set when the tile loads) or bit 4 of
//!   +0x26B is set (picked just now);
//! - for tiles that are not loaded, the table of `GeomFlagSaveDataManager`
//!   (class `CS::GeomFlagSaveDataManagerImp`): from +0x08 pairs of
//!   (tile id u64, block pointer), ended by a zero pair; a block holds its
//!   record count at +0x08 and the 8-byte records from +0x10. The loaded
//!   tiles' state is in the instances only: they win.
//!
//! Both are found by the game's own list of singletons, the way
//! fromsoftware-rs finds every manager (`CSWorldGeomMan` is one of its
//! types; `GeomFlagSaveDataManager` is listed under that name).
//!
//! Fail soft: what cannot be found is logged once, and the page keeps
//! saying the state is not read. Memory outside the game's structures is
//! read only after `VirtualQuery` says it is committed and readable.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use codex_items::geom::{Record, Table};
use eldenring::cs::CSWorldGeomMan;
use fromsoftware_shared::{FromSingleton, FromStatic, InstanceError};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_GUARD,
    PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
};

use crate::game::log;

/// The limited gathered pickups of the item list, once it is built.
pub static TABLE: OnceLock<Arc<Table>> = OnceLock::new();
/// Their keys by asset (`m60_42_36_00/AEG099_651_9001`), for test runs.
pub static ASSETS: OnceLock<HashMap<String, u32>> = OnceLock::new();
/// What the last read found (test runs and the log).
pub static LAST: Mutex<Option<Snapshot>> = Mutex::new(None);

/// Offsets in `CSWorldGeomIns` and its layout part.
const INS_MODEL: usize = 0x28;
const INS_PART: usize = 0x48;
const PART_INSTANCE: usize = 0x08;
const INS_PERSISTENT: usize = 0x263;
const INS_IMMEDIATE: usize = 0x26B;
/// `GeomFlagSaveDataManager`: the table and a block's count and records.
const GEOF_TABLE: usize = 0x08;
const GEOF_COUNT: usize = 0x08;
const GEOF_RECORDS: usize = 0x10;
/// Bounds against a table that is not what it seems.
const GEOF_MAX_TILES: usize = 4096;
const GEOF_MAX_RECORDS: usize = 0x4000;
/// The unloaded tiles' table changes only when a tile streams in or out:
/// read every this many polls (the loaded tiles every poll).
const GEOF_EVERY: u32 = 4;
/// Reads of it that may fail in a row (a load screen) before its last
/// state is dropped.
const GEOF_MISSES: u32 = 8;

/// The game's singleton of the unloaded tiles' table (class
/// `CS::GeomFlagSaveDataManagerImp`), by its name.
struct GeomFlagSaveDataManager;
impl FromSingleton for GeomFlagSaveDataManager {}

/// Where one asset's state came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// A live instance of a loaded tile.
    Loaded,
    /// The unloaded tiles' table.
    Table,
}

/// One read.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// Keys picked up, and where each was read.
    pub picked: HashMap<u32, Source>,
    /// Listed assets seen alive in loaded tiles.
    pub alive: BTreeSet<u32>,
    /// Loaded tiles (all, not only the listed ones').
    pub loaded: BTreeSet<u32>,
    /// Tiles of the unloaded tiles' table, when it was read.
    pub table_tiles: Option<BTreeSet<u32>>,
    pub micros: u128,
}

/// The unloaded tiles' table as last read: its tiles, and the listed
/// pickups it holds as (tile, key).
type SaveTable = (BTreeSet<u32>, Vec<(u32, u32)>);

/// The reader, kept by the flag reader of the frame task.
#[derive(Default)]
pub struct Reader {
    polls: u32,
    /// The unloaded tiles' last state (kept between its reads), and the
    /// reads of it that failed since.
    table: Option<SaveTable>,
    misses: u32,
    regions: Regions,
    told_wgm: bool,
    told_geof: bool,
    told_table: bool,
    told_first: bool,
    checked_names: bool,
}

impl Reader {
    /// Another character may be loaded: the unloaded tiles' last state is
    /// not theirs.
    pub fn forget(&mut self) {
        self.table = None;
        self.misses = 0;
    }

    /// Whether the last read had the unloaded tiles' table too: only then
    /// is every listed pickup's state known.
    pub fn complete(&self) -> bool {
        self.table.is_some()
    }

    /// The keys of the listed gathered pickups that are picked up, or
    /// `None` while nothing can be read (no item list, no geometry
    /// manager).
    pub fn read(&mut self) -> Option<Vec<u32>> {
        let table = TABLE.get()?.clone();
        let started = Instant::now();
        let wgm = match unsafe { CSWorldGeomMan::instance() } {
            Ok(w) => w,
            Err(e) => {
                if !self.told_wgm {
                    self.told_wgm = true;
                    log(&format!(
                        "geom: CSWorldGeomMan not available ({e}); gathered pickups' state not read"
                    ));
                }
                return None;
            }
        };
        let mut snap = Snapshot::default();
        let mut names_checked = 0usize;
        let mut names_wrong = 0usize;
        for pair in wgm.blocks.iter() {
            let tile = i32::from(pair.first) as u32;
            snap.loaded.insert(tile);
            if !table.has_tile(tile) {
                continue;
            }
            let block = pair.second.as_ref();
            for ins in block.geom_ins_vector.iter() {
                let p = ins.as_ptr() as usize;
                // SAFETY: a live instance of the game's geometry manager,
                // read on the game's frame task; the part pointer is
                // checked before it is followed.
                let (model, part) = unsafe {
                    (
                        ((p + INS_MODEL) as *const u32).read_unaligned(),
                        ((p + INS_PART) as *const usize).read_unaligned(),
                    )
                };
                if !table.has_model(model) || !plausible(part) {
                    continue;
                }
                let instance = unsafe { ((part + PART_INSTANCE) as *const u32).read_unaligned() };
                let Some(key) = table.key(tile, model, instance) else {
                    continue;
                };
                if !self.checked_names && names_checked < 64 {
                    names_checked += 1;
                    if !name_matches(part, model) {
                        names_wrong += 1;
                    }
                }
                let (persistent, immediate) = unsafe {
                    (
                        ((p + INS_PERSISTENT) as *const u8).read(),
                        ((p + INS_IMMEDIATE) as *const u8).read(),
                    )
                };
                let alive = persistent & 0x02 != 0 && immediate & 0x10 == 0;
                if alive {
                    snap.alive.insert(key);
                } else {
                    snap.picked.insert(key, Source::Loaded);
                }
            }
        }
        if names_checked > 0 && !self.checked_names {
            self.checked_names = true;
            log(&format!(
                "geom: {names_checked} listed assets matched in the loaded tiles, {names_wrong} whose part name is not their model's"
            ));
        }
        // The unloaded tiles: every few polls, kept in between.
        if self.polls.is_multiple_of(GEOF_EVERY) || self.table.is_none() {
            match self.read_table(&table) {
                Some(t) => {
                    self.table = Some(t);
                    self.misses = 0;
                }
                None => {
                    self.misses += 1;
                    if self.misses >= GEOF_MISSES {
                        self.table = None;
                    }
                }
            }
        }
        self.polls = self.polls.wrapping_add(1);
        if let Some((tiles, picked)) = &self.table {
            for &(tile, key) in picked {
                if !snap.loaded.contains(&tile) {
                    snap.picked.entry(key).or_insert(Source::Table);
                }
            }
            snap.table_tiles = Some(tiles.clone());
        }
        snap.micros = started.elapsed().as_micros();
        if !self.told_first {
            self.told_first = true;
            log(&format!(
                "geom: first read: {} listed pickups in {} tiles; {} tiles loaded, {} in the save table; {} picked up ({} µs)",
                table.len(),
                table.tiles(),
                snap.loaded.len(),
                snap.table_tiles.as_ref().map_or(0, BTreeSet::len),
                snap.picked.len(),
                snap.micros
            ));
        }
        let keys = snap.picked.keys().copied().collect();
        if let Ok(mut last) = LAST.lock() {
            *last = Some(snap);
        }
        Some(keys)
    }

    /// The unloaded tiles' table: its tiles and the listed keys it holds
    /// by tile. `None` while it is not found.
    fn read_table(&mut self, table: &Table) -> Option<SaveTable> {
        let obj = match GeomFlagSaveDataManager::instance_ptr() {
            Ok(p) => p as usize,
            // Listed but not made yet: no table to read now.
            Err(InstanceError::Null(_)) => return None,
            Err(e) => {
                if !self.told_geof {
                    self.told_geof = true;
                    log(&format!(
                        "geom: the save table of unloaded tiles was not found ({e}): only loaded tiles' pickups are read, the page keeps them uncounted"
                    ));
                }
                return None;
            }
        };
        if !self.told_table {
            self.told_table = true;
            log("geom: the save table of unloaded tiles found (GeomFlagSaveDataManager)");
        }
        if !plausible(obj) || !self.regions.readable(obj, GEOF_TABLE + 16) {
            return None;
        }
        let mut tiles = BTreeSet::new();
        let mut picked = Vec::new();
        for i in 0..GEOF_MAX_TILES {
            let at = obj + GEOF_TABLE + 16 * i;
            if !self.regions.readable(at, 16) {
                break;
            }
            // SAFETY: checked readable just above.
            let (tile, block) = unsafe {
                (
                    (at as *const u64).read_unaligned(),
                    ((at + 8) as *const usize).read_unaligned(),
                )
            };
            if tile == 0 && block == 0 {
                break;
            }
            let area = (tile >> 24) as u8;
            if tile >> 32 != 0 || !(10..=99).contains(&area) || !plausible(block) {
                break;
            }
            let tile = tile as u32;
            tiles.insert(tile);
            if !table.has_tile(tile) || !self.regions.readable(block, GEOF_RECORDS) {
                continue;
            }
            let count = unsafe { ((block + GEOF_COUNT) as *const u32).read_unaligned() } as usize;
            if count > GEOF_MAX_RECORDS
                || !self
                    .regions
                    .readable(block + GEOF_RECORDS, 8 * count.max(1))
            {
                continue;
            }
            for k in 0..count {
                let raw =
                    unsafe { ((block + GEOF_RECORDS + 8 * k) as *const u64).read_unaligned() };
                let r = Record::from_raw(raw);
                if let Some(key) = table.key(tile, r.model, r.instance) {
                    picked.push((tile, key));
                }
            }
        }
        Some((tiles, picked))
    }
}

/// A user-space pointer that may be followed (still checked where it
/// leads outside the game's own structures).
fn plausible(p: usize) -> bool {
    (0x10000..0x7FFF_FFFF_0000).contains(&p) && p.is_multiple_of(8)
}

/// Whether a layout part's name (`AEG099_870_9000`, maybe after
/// `m60_42_37_00-`) is of model `model`: a check of the offsets on the
/// game's version.
fn name_matches(part: usize, model: u32) -> bool {
    // SAFETY: the part's name pointer, read up to 64 characters.
    let name = unsafe {
        let p = (part as *const *const u16).read_unaligned();
        if !plausible(p as usize & !7) || p.is_null() {
            return false;
        }
        let mut s = String::new();
        for i in 0..64 {
            let c = p.add(i).read_unaligned();
            if c == 0 {
                break;
            }
            s.push(char::from_u32(c as u32).unwrap_or('?'));
        }
        s
    };
    let name = name.rsplit_once('-').map_or(&name[..], |(_, n)| n);
    name.rsplit_once('_')
        .and_then(|(m, _)| codex_items::geom::model_id(m))
        == Some(model)
}

/// Memory regions known committed and readable (`VirtualQuery`), so the
/// table is read without a fault even when it is not what it seems.
struct Regions {
    /// Readable regions by start: their end.
    known: BTreeMap<usize, usize>,
    /// Queries since the regions were last forgotten, and the most
    /// allowed in that time.
    asked: u32,
    cap: u32,
    since: Option<Instant>,
}

impl Default for Regions {
    fn default() -> Self {
        Regions::with_cap(5_000)
    }
}

/// A region `VirtualQuery` reports: start, end, readable.
fn region_of(at: usize) -> Option<(usize, usize, bool)> {
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: only asks about the address.
    let n = unsafe {
        VirtualQuery(
            at as *const core::ffi::c_void,
            &mut info,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    if n == 0 {
        return None;
    }
    let start = info.BaseAddress as usize;
    let end = start.checked_add(info.RegionSize)?;
    let readable_kinds = PAGE_READONLY
        | PAGE_READWRITE
        | PAGE_WRITECOPY
        | PAGE_EXECUTE_READ
        | PAGE_EXECUTE_READWRITE;
    let readable = info.State == MEM_COMMIT
        && info.Protect & readable_kinds != 0
        && info.Protect & PAGE_GUARD == 0;
    Some((start, end, readable))
}

impl Regions {
    fn with_cap(cap: u32) -> Regions {
        Regions {
            known: BTreeMap::new(),
            asked: 0,
            cap,
            since: None,
        }
    }

    fn readable(&mut self, at: usize, len: usize) -> bool {
        // Forgotten now and then: the game frees and maps memory.
        if self
            .since
            .is_none_or(|s| s.elapsed() > Duration::from_secs(20))
        {
            self.known.clear();
            self.asked = 0;
            self.since = Some(Instant::now());
        }
        let Some(end) = at.checked_add(len) else {
            return false;
        };
        if let Some((_, &e)) = self.known.range(..=at).next_back()
            && end <= e
        {
            return true;
        }
        if self.asked >= self.cap {
            return false;
        }
        self.asked += 1;
        let Some((s, e, readable)) = region_of(at) else {
            return false;
        };
        if !readable {
            return false;
        }
        self.known.insert(s, e);
        s <= at && end <= e
    }
}
