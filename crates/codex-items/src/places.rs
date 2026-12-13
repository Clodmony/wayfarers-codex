//! Places on the maps, from the player's own game: Sites of Grace
//! (`BonfireWarpParam`), the dungeons, landmarks and other marks of the
//! game's world map (`WorldMapPointParam`), and the bosses (where stage 11
//! found a boss's reward: where the boss stands).
//!
//! Each place has a kind, its name in the game's language (`PlaceName`),
//! its map and pixel, the id of the game's own map symbol (a frame of the
//! world map's symbol clip, see [`crate::symbols`]) and the event flags
//! that say it is discovered: a grace's flag is set when it is lit, a map
//! point's when the game shows it on its map, a boss's when its reward was
//! given. The result is `places.json` in the data folder; nothing of the
//! game ships with the mod.
//!
//! Rules:
//! - the map is the one the game shows the row on (its `dispMask`), and
//!   the position goes through the same conversion as everything else;
//! - rows that are no place are left out and counted: region names
//!   (symbol 0), the characters' and quests' marks (80, 87, 88), the rays
//!   of the Guidance of Grace and of the catacomb statues (83, 84);
//! - a boss in a small dungeon stands at the dungeon's entrance, as the
//!   items of the dungeon do;
//! - a fight with more than one foe from its start is named for all of
//!   them ([`fight_name`]): "Crystalian (Staff, Spear)", "Kindred of Rot
//!   ×2", "Misbegotten Warrior and Perfumer Tricia".

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use codex_core::coords::{BlockId, MapName, WorldMapper, map_px};
use serde::{Deserialize, Serialize};

use crate::{EntrySource, GameParams, ItemsFile, Names, Result, round1, short_hash};

/// Bumped when the file's layout or its contents' rules change.
pub const FORMAT: u32 = 6;
/// The places file in the data folder.
pub const FILE: &str = "places.json";

/// The game's symbol of a Site of Grace, when the row names none.
pub const ICON_GRACE: u16 = 1;

// --- params, read live from the game by the DLL ---------------------------

/// Which of its maps the game shows a row on (`dispMask00..02`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub overworld: bool,
    pub underground: bool,
    pub dlc: bool,
}

impl Shown {
    fn map(self) -> Option<MapName> {
        if self.overworld {
            Some(MapName::Overworld)
        } else if self.underground {
            Some(MapName::Underground)
        } else if self.dlc {
            Some(MapName::Dlc)
        } else {
            None
        }
    }
}

/// A `BonfireWarpParam` row: a Site of Grace.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GraceParam {
    pub id: u32,
    /// Set when the grace is lit.
    pub flag: u32,
    pub icon: u16,
    pub shown: Shown,
    /// `(area, grid x, grid z)` and the position in that block.
    pub block: (u8, u8, u8),
    pub pos: [f32; 3],
    /// `PlaceName` text.
    pub text_id: i32,
    /// `bonfireSubCategoryId`: the region the game lists it under.
    #[serde(default)]
    pub region: u32,
}

/// A `WorldMapPointParam` row: a mark on the game's world map.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PointParam {
    pub id: u32,
    /// Set when the game shows the mark.
    pub flag: u32,
    pub icon: u16,
    pub shown: Shown,
    pub block: (u8, u8, u8),
    pub pos: [f32; 3],
    /// The row's texts that are set (`textId1..8`): `PlaceName` ids.
    pub text_ids: Vec<i32>,
}

/// What the places need from the game's params.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaceParams {
    pub graces: Vec<GraceParam>,
    pub points: Vec<PointParam>,
    /// `BonfireWarpSubCategoryParam`: a region's name in the menu's text.
    #[serde(default)]
    pub regions: BTreeMap<u32, i32>,
}

impl PlaceParams {
    pub fn hash(&self) -> String {
        short_hash(&serde_json::to_string(self).unwrap_or_default())
    }

    pub fn is_complete(&self) -> bool {
        !self.graces.is_empty() && !self.points.is_empty()
    }
}

// --- the file -----------------------------------------------------------------

/// What a place is. The order is the order of the page's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Grace,
    Boss,
    /// Legacy dungeons.
    Legacy,
    Catacombs,
    Cave,
    Tunnel,
    /// Hero's graves.
    Grave,
    Gaol,
    Forge,
    Evergaol,
    /// Divine towers.
    DivineTower,
    Colosseum,
    /// Castles and forts.
    Castle,
    Church,
    Ruins,
    /// Towns and villages.
    Village,
    Shack,
    /// Rises and lookout towers.
    Tower,
    /// Minor Erdtrees.
    Erdtree,
    /// Lifts, wells, gates and bridges.
    Passage,
    /// Miquella's Crosses.
    Cross,
    /// The statues that point to a catacomb.
    Statue,
    /// Every other mark of the game's map.
    Landmark,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Grace => "grace",
            Kind::Boss => "boss",
            Kind::Legacy => "legacy",
            Kind::Catacombs => "catacombs",
            Kind::Cave => "cave",
            Kind::Tunnel => "tunnel",
            Kind::Grave => "grave",
            Kind::Gaol => "gaol",
            Kind::Forge => "forge",
            Kind::Evergaol => "evergaol",
            Kind::DivineTower => "divine_tower",
            Kind::Colosseum => "colosseum",
            Kind::Castle => "castle",
            Kind::Church => "church",
            Kind::Ruins => "ruins",
            Kind::Village => "village",
            Kind::Shack => "shack",
            Kind::Tower => "tower",
            Kind::Erdtree => "erdtree",
            Kind::Passage => "passage",
            Kind::Cross => "cross",
            Kind::Statue => "statue",
            Kind::Landmark => "landmark",
        }
    }
}

/// Symbols of the game's map that are no place: region names (0), marks of
/// characters and quests (80, 87, 88), the rays of the Guidance of Grace
/// (83) and of the catacomb statues (84).
const NO_PLACE: [u16; 6] = [0, 80, 83, 84, 87, 88];

/// The kind of a map point by the symbol the game gives it (ids of
/// `WorldMapPointParam.iconId`; the DLC's start at 208). A symbol not
/// listed is a landmark.
pub fn kind_of_icon(icon: u16) -> Option<Kind> {
    if NO_PLACE.contains(&icon) {
        return None;
    }
    Some(match icon {
        4 | 230 => Kind::Catacombs,
        13 | 234 => Kind::Cave,
        14 => Kind::Tunnel,
        16 => Kind::Grave,
        231 => Kind::Gaol,
        232 => Kind::Forge,
        9 => Kind::Evergaol,
        23 => Kind::DivineTower,
        24 => Kind::Colosseum,
        50 | 51 | 53 | 55 | 56 | 58..=61 | 66 | 210 | 211 | 213 | 217 | 218 => Kind::Legacy,
        18 | 25..=29 | 241..=243 => Kind::Castle,
        3 | 20 | 247..=249 => Kind::Church,
        5 | 250 | 252..=255 => Kind::Ruins,
        32..=40 | 244..=246 | 251 | 261 => Kind::Village,
        6 | 259 => Kind::Shack,
        8 | 17 | 258 => Kind::Tower,
        30 => Kind::Erdtree,
        10 | 11 | 15 | 21 | 260 => Kind::Passage,
        208 => Kind::Cross,
        85 => Kind::Statue,
        _ => Kind::Landmark,
    })
}

/// One place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceEntry {
    /// `g<row>` (grace), `p<row>` (map point) or `b<flag>` (boss).
    pub id: String,
    pub kind: Kind,
    /// Its name in the game's language; none for marks the game shows
    /// without a name.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub name: Option<String>,
    pub map: MapName,
    pub x: f32,
    pub y: f32,
    /// Its height in the game's metres (the grace itself, the mark's
    /// own position: a dungeon's door), so that a waypoint put on it ends
    /// on its floor: at the foot of a wall, not on top of it.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub h: Option<f32>,
    /// The game's symbol (0: none, the page draws a shape).
    pub icon: u16,
    /// Discovered (lit, shown, defeated) when any of these is set.
    pub flags: Vec<u32>,
    /// A boss's small dungeon, by name: it stands at its entrance.
    #[serde(rename = "in", skip_serializing_if = "Option::is_none", default)]
    pub inside: Option<String>,
    /// The region, as the game's list of Sites of Grace names it: a
    /// grace's own, otherwise that of its dungeon's grace or of the
    /// nearest grace on its map.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub region: Option<String>,
    /// The small dungeon a place is (its mark on the map), is in (a boss)
    /// or belongs to (a grace): the item list's dungeon id (`m30_02`).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub dungeon: Option<String>,
    /// In a small dungeon (a grace, a boss): where it really is, as a
    /// pixel of `map` and its height in metres, for a walking path into
    /// the dungeon. `x`, `y` stay where the map shows it.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub inner: Option<[f32; 3]>,
}

/// What the build found and left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub by_kind: BTreeMap<String, usize>,
    pub by_map: BTreeMap<String, usize>,
    /// Rows that are no place, by symbol.
    pub no_place: BTreeMap<String, usize>,
    /// Rows no map shows, or whose position converts to none.
    pub graces_unmapped: usize,
    pub points_unmapped: usize,
    pub graces_without_flag: usize,
    pub unnamed: usize,
    /// Boss rewards without a boss name or without a position.
    pub bosses_unplaced: usize,
    /// Rows no map shows that have no name either (`g<row>`, `p<row>`):
    /// rows the game does not use, no places.
    #[serde(default)]
    pub unused_rows: Vec<String>,
}

/// `places.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacesFile {
    pub format: u32,
    pub fingerprint: String,
    /// Short id of the build, for the page's cache.
    pub build: String,
    pub lang: String,
    pub places: Vec<PlaceEntry>,
    pub stats: Stats,
}

impl PlacesFile {
    /// Every flag to watch.
    pub fn flags(&self) -> Vec<u32> {
        let mut f: Vec<u32> = self
            .places
            .iter()
            .flat_map(|p| p.flags.iter().copied())
            .collect();
        f.sort_unstable();
        f.dedup();
        f
    }

    /// The symbols the places use.
    pub fn icons(&self) -> Vec<u16> {
        let mut i: Vec<u16> = self
            .places
            .iter()
            .map(|p| p.icon)
            .filter(|&i| i != 0)
            .collect();
        i.sort_unstable();
        i.dedup();
        i
    }
}

// --- the build ------------------------------------------------------------------

/// The small dungeon of a row id `AABBnn` (areas 30 to 45): the map
/// points' and the graces' ids name their dungeon's block.
/// The name of a fight that starts with more than one foe (its first
/// phase's health bars; a duo sharing one bar is named by the bar): the
/// foes of one kind together, "Crystalian (Staff, Spear)" or "Kindred of
/// Rot ×2", kinds joined by "and". `None` for a single foe.
pub fn fight_name(fight: &[crate::FightMember]) -> Option<String> {
    let names: Vec<&str> = fight
        .iter()
        .filter(|m| m.phase == 1 && !m.shares)
        .filter_map(|m| m.name.as_deref())
        .collect();
    if names.len() < 2 {
        return None;
    }
    // By kind ("Crystalian" of "Crystalian (Staff)"), in the bars' order.
    let mut kinds: Vec<(&str, Vec<Option<&str>>)> = Vec::new();
    for n in names {
        let (kind, sort) = match n.strip_suffix(')').and_then(|r| r.split_once(" (")) {
            Some((k, s)) => (k.trim(), Some(s.trim())),
            None => (n.trim(), None),
        };
        match kinds.iter_mut().find(|k| k.0 == kind) {
            Some(k) => k.1.push(sort),
            None => kinds.push((kind, vec![sort])),
        }
    }
    let parts: Vec<String> = kinds
        .into_iter()
        .map(|(kind, sorts)| {
            let mut named: Vec<&str> = sorts.iter().flatten().copied().collect();
            named.dedup();
            if sorts.len() == 1 {
                sorts[0].map_or(kind.to_string(), |s| format!("{kind} ({s})"))
            } else if named.len() == sorts.len() {
                format!("{kind} ({})", named.join(", "))
            } else {
                format!("{kind} ×{}", sorts.len())
            }
        })
        .collect();
    Some(parts.join(" and "))
}

pub fn dungeon_of_row(id: u32) -> Option<String> {
    (300_000..460_000)
        .contains(&id)
        .then(|| format!("m{:02}_{:02}", id / 10000, id / 100 % 100))
}

fn place_at(
    mapper: &WorldMapper,
    shown: Shown,
    block: (u8, u8, u8),
    pos: [f32; 3],
) -> Option<(MapName, f32, f32, f32)> {
    let map = shown.map()?;
    let block = BlockId::from_parts(block.0, block.1, block.2, 0);
    // A block no map has a place for is shown where it is entered.
    let g = mapper.to_global(block, pos)?;
    let [x, y] = map_px(map, &g)?;
    Some((map, round1(x), round1(y), round1(g.y)))
}

/// Builds the places from the params, the names and the item list (for
/// the bosses and the small dungeons' entrances).
pub fn build(
    params: &GameParams,
    places: &PlaceParams,
    names: &Names,
    items: &ItemsFile,
) -> PlacesFile {
    let mut stats = Stats::default();
    let mut out = Vec::new();
    let mapper = params.mapper();
    for g in &places.graces {
        // Row 0 is the param's placeholder.
        if g.id == 0 {
            continue;
        }
        if g.flag == 0 {
            stats.graces_without_flag += 1;
            continue;
        }
        let Some((map, x, y, h)) = place_at(&mapper, g.shown, g.block, g.pos) else {
            // No name either: a row the game does not use.
            if names.place(g.text_id).is_none() {
                stats.unused_rows.push(format!("g{}", g.id));
            } else {
                stats.graces_unmapped += 1;
            }
            continue;
        };
        out.push(PlaceEntry {
            id: format!("g{}", g.id),
            kind: Kind::Grace,
            name: names.place(g.text_id).map(str::to_string),
            map,
            x,
            y,
            h: Some(h),
            icon: if g.icon == 0 { ICON_GRACE } else { g.icon },
            flags: vec![g.flag],
            inside: None,
            region: places
                .regions
                .get(&g.region)
                .and_then(|&t| names.menu(t))
                .map(|t| t.replace('\n', " ")),
            dungeon: dungeon_of_row(g.id),
            // Only on the map that shows it (the dungeon lies under it).
            inner: items.graces_inside.get(&g.id).copied().filter(|_| {
                let id = dungeon_of_row(g.id);
                !items
                    .dungeons
                    .iter()
                    .any(|d| Some(&d.id) == id.as_ref() && d.map.is_some_and(|m| m != map))
            }),
        });
    }
    for p in &places.points {
        let Some(kind) = kind_of_icon(p.icon) else {
            *stats.no_place.entry(p.icon.to_string()).or_default() += 1;
            continue;
        };
        let Some((map, x, y, h)) = place_at(&mapper, p.shown, p.block, p.pos) else {
            if p.text_ids.iter().all(|&t| names.place(t).is_none()) {
                stats.unused_rows.push(format!("p{}", p.id));
            } else {
                stats.points_unmapped += 1;
            }
            continue;
        };
        out.push(PlaceEntry {
            id: format!("p{}", p.id),
            kind,
            name: p
                .text_ids
                .iter()
                .find_map(|&t| names.place(t))
                .map(str::to_string),
            map,
            x,
            y,
            h: Some(h),
            icon: p.icon,
            flags: if p.flag == 0 { vec![] } else { vec![p.flag] },
            inside: None,
            region: None,
            // Only a dungeon's own mark (`AABB00`), not a statue near it.
            dungeon: dungeon_of_row(p.id).filter(|_| p.id % 100 == 0),
            inner: None,
        });
    }
    // Bosses: one per name and place, with the flags of all its rewards.
    let mut bosses: Vec<PlaceEntry> = Vec::new();
    // A boss in a block the game ties to the map only from the other
    // side (the Ancestor Spirit's ground, from Siofra River): the block
    // on that other side, whose region is the boss's.
    let mut reached_from: HashMap<String, [(u8, u8, u8); 2]> = HashMap::new();
    let other_side = |block: &str| {
        // "m12_08": area and block; the open world's blocks have three
        // parts and rows of their own.
        let mut parts = block.strip_prefix('m')?.split('_').map(str::parse::<u8>);
        let key = (parts.next()?.ok()?, parts.next()?.ok()?, 0);
        if parts.next().is_some() || params.convs.iter().any(|c| c.src == key) {
            return None;
        }
        params
            .convs
            .iter()
            .find(|c| c.dst == key)
            .map(|c| [key, c.src])
    };
    for e in &items.entries {
        if e.source != EntrySource::Boss {
            continue;
        }
        let at = e.places.first().and_then(|p| match (p.map, p.x, p.y) {
            (Some(map), Some(x), Some(y)) => Some((map, x, y, p.h, None, None, None)),
            _ => {
                let d = items
                    .dungeons
                    .iter()
                    .find(|d| Some(&d.id) == p.dungeon.as_ref())?;
                Some((
                    d.map?,
                    d.x?,
                    d.y?,
                    d.h,
                    Some(d.name.clone()),
                    Some(d.id.clone()),
                    p.inner,
                ))
            }
        });
        let (Some(who), Some((map, x, y, h, inside, dungeon, inner))) = (&e.who, at) else {
            stats.bosses_unplaced += 1;
            continue;
        };
        let who = &fight_name(&e.fight).unwrap_or_else(|| who.clone());
        match bosses
            .iter_mut()
            .find(|b| b.name.as_deref() == Some(who) && b.map == map && b.x == x && b.y == y)
        {
            Some(b) => b.flags.push(e.flag),
            None => {
                if let Some(from) = e.places.first().and_then(|p| other_side(&p.block)) {
                    reached_from.insert(format!("b{}", e.flag), from);
                }
                bosses.push(PlaceEntry {
                    id: format!("b{}", e.flag),
                    kind: Kind::Boss,
                    name: Some(who.clone()),
                    map,
                    x,
                    y,
                    h,
                    icon: 0,
                    flags: vec![e.flag],
                    inside,
                    region: None,
                    dungeon,
                    inner,
                })
            }
        }
    }
    out.extend(bosses);
    // The region of everything that is no grace: its dungeon's grace's,
    // else the nearest grace's on its map; of a boss reached from another
    // block, the nearest grace of its own block, else of that block.
    type Grace = (MapName, f32, f32, Option<String>, String, (u8, u8, u8));
    let blocks: HashMap<String, (u8, u8, u8)> = places
        .graces
        .iter()
        .map(|g| (format!("g{}", g.id), g.block))
        .collect();
    let graces: Vec<Grace> = out
        .iter()
        .filter(|p| p.kind == Kind::Grace)
        .filter_map(|p| {
            Some((
                p.map,
                p.x,
                p.y,
                p.dungeon.clone(),
                p.region.clone()?,
                *blocks.get(&p.id)?,
            ))
        })
        .collect();
    for p in out.iter_mut().filter(|p| p.kind != Kind::Grace) {
        let own = graces
            .iter()
            .find(|g| p.dungeon.is_some() && g.3 == p.dungeon);
        let from = reached_from.get(&p.id);
        let nearest = |of: &dyn Fn(&Grace) -> bool| {
            graces
                .iter()
                .filter(|g| g.0 == p.map && of(g))
                .min_by(|a, b| {
                    let d = |g: &Grace| (g.1 - p.x).powi(2) + (g.2 - p.y).powi(2);
                    d(a).total_cmp(&d(b))
                })
        };
        let near = || {
            from.and_then(|f| nearest(&|g| g.5 == f[0]).or_else(|| nearest(&|g| g.5 == f[1])))
                .or_else(|| nearest(&|_| true))
        };
        p.region = own.or_else(near).map(|g| g.4.clone());
    }
    for p in &out {
        *stats.by_kind.entry(p.kind.as_str().into()).or_default() += 1;
        *stats.by_map.entry(p.map.as_str().into()).or_default() += 1;
        stats.unnamed += usize::from(p.name.is_none());
    }
    PlacesFile {
        format: FORMAT,
        fingerprint: String::new(),
        build: String::new(),
        lang: String::new(),
        places: out,
        stats,
    }
}

/// Identifies what a build is made from: the item list it stands on (the
/// game's files, version, params and language) and the places' rows.
pub fn fingerprint(items: &ItemsFile, places: &PlaceParams) -> String {
    format!("p{FORMAT}_{}_{}", items.fingerprint, places.hash())
}

/// The places file in `data_dir` if it was built from these.
pub fn load_ready(data_dir: &Path, fingerprint: &str) -> Option<PlacesFile> {
    let text = std::fs::read_to_string(data_dir.join(FILE)).ok()?;
    let f: PlacesFile = serde_json::from_str(&text).ok()?;
    (f.format == FORMAT && f.fingerprint == fingerprint).then_some(f)
}

/// What [`ensure`] did.
pub struct Ready {
    pub file: PlacesFile,
    pub path: PathBuf,
    pub built: bool,
}

/// Makes sure `places.json` in `data_dir` is built from this item list
/// and these rows, building it if not; `names` is asked for only then.
pub fn ensure(
    data_dir: &Path,
    params: &GameParams,
    places: &PlaceParams,
    items: &ItemsFile,
    names: &dyn Fn() -> Result<Names>,
) -> Result<Ready> {
    if !places.is_complete() {
        return Err("the game's map points were not read".into());
    }
    let fp = fingerprint(items, places);
    let path = data_dir.join(FILE);
    if let Some(file) = load_ready(data_dir, &fp) {
        return Ok(Ready {
            file,
            path,
            built: false,
        });
    }
    let mut file = build(params, places, &names()?, items);
    file.build = short_hash(&fp);
    file.fingerprint = fp;
    file.lang = items.lang.clone();
    std::fs::create_dir_all(data_dir).map_err(|e| format!("{}: {e}", data_dir.display()))?;
    let json = serde_json::to_string(&file).map_err(|e| e.to_string())?;
    let partial = data_dir.join(format!("{FILE}.partial"));
    std::fs::write(&partial, json).map_err(|e| format!("write {}: {e}", partial.display()))?;
    std::fs::rename(&partial, &path).map_err(|e| format!("rename {FILE}: {e}"))?;
    Ok(Ready {
        file,
        path,
        built: true,
    })
}

#[cfg(test)]
mod tests;
