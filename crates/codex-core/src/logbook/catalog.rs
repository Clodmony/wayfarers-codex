//! What the flags the mod reads mean for the logbook: which flag is an
//! item picked up, a grace lit, a boss defeated or a quest step, with its
//! name, place and region. Made from the lists the DLL built (`items.json`,
//! `places.json`, `quests.json`), read here without their crate: only the
//! fields the logbook needs, everything else ignored.

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;

use crate::coords::MapName;

// --- the lists, as far as the logbook reads them ----------------------------------

#[derive(Deserialize, Default)]
struct ItemsList {
    #[serde(default)]
    entries: Vec<ItemEntry>,
    #[serde(default)]
    dungeons: Vec<Dungeon>,
    #[serde(default)]
    areas: Vec<Area>,
}

#[derive(Deserialize)]
struct ItemEntry {
    flag: u32,
    #[serde(default)]
    npc: Option<i32>,
    #[serde(default)]
    fight: Vec<FightMember>,
    #[serde(default)]
    items: Vec<Item>,
    #[serde(default)]
    places: Vec<ItemPlace>,
}

#[derive(Deserialize)]
struct FightMember {
    #[serde(default)]
    npc: i32,
}

#[derive(Deserialize)]
struct Item {
    #[serde(default)]
    name: String,
    #[serde(default = "one", rename = "n")]
    count: u32,
}

fn one() -> u32 {
    1
}

#[derive(Deserialize)]
struct ItemPlace {
    #[serde(default)]
    block: Option<String>,
    #[serde(default)]
    map: Option<MapName>,
    #[serde(default)]
    x: Option<f32>,
    #[serde(default)]
    y: Option<f32>,
    #[serde(default)]
    dungeon: Option<String>,
}

#[derive(Deserialize)]
struct Dungeon {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    map: Option<MapName>,
    #[serde(default)]
    x: Option<f32>,
    #[serde(default)]
    y: Option<f32>,
}

#[derive(Deserialize)]
struct Area {
    id: String,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize, Default)]
struct PlacesList {
    #[serde(default)]
    places: Vec<PlaceEntry>,
}

#[derive(Deserialize)]
struct PlaceEntry {
    id: String,
    kind: String,
    #[serde(default)]
    name: Option<String>,
    map: MapName,
    x: f32,
    y: f32,
    #[serde(default)]
    flags: Vec<u32>,
    #[serde(default)]
    region: Option<String>,
    #[serde(default)]
    dungeon: Option<String>,
    #[serde(default)]
    inner: Option<[f32; 3]>,
}

#[derive(Deserialize, Default)]
struct QuestsList {
    #[serde(default)]
    lines: Vec<QuestLine>,
}

#[derive(Deserialize)]
struct QuestLine {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    steps: Vec<QuestStep>,
    #[serde(default)]
    ends: Vec<QuestEnd>,
}

#[derive(Deserialize)]
struct QuestStep {
    #[serde(default)]
    text: String,
    #[serde(default)]
    done: Cond,
}

#[derive(Deserialize)]
struct QuestEnd {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    when: Cond,
}

/// A condition on the flags as `quests.json` writes it: one of the lists
/// holds, each in full. No list: never.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(transparent)]
pub struct Cond(pub Vec<Vec<Lit>>);

/// A flag (negative: off) or a range `{"r": [first, last], "s": state}`
/// (0 all off, 1 all on, 2 one or more on, 3 one or more off).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Lit {
    Flag(i64),
    Range { r: [u32; 2], s: u8 },
}

/// A range longer than this is not followed (as the quests' build).
const MAX_RANGE: u32 = 64;

impl Lit {
    fn holds(self, on: &dyn Fn(u32) -> bool) -> bool {
        match self {
            Lit::Flag(f) => on(f.unsigned_abs() as u32) == (f > 0),
            Lit::Range { r: [lo, hi], s } => {
                let mut flags = lo..=hi.min(lo.saturating_add(MAX_RANGE));
                match s {
                    0 => !flags.any(on),
                    1 => flags.all(on),
                    2 => flags.any(on),
                    _ => !flags.all(on),
                }
            }
        }
    }

    fn flags(self, out: &mut Vec<u32>) {
        match self {
            Lit::Flag(f) => out.push(f.unsigned_abs() as u32),
            Lit::Range { r: [lo, hi], .. } => out.extend(lo..=hi.min(lo.saturating_add(MAX_RANGE))),
        }
    }
}

impl Cond {
    pub fn holds(&self, on: &dyn Fn(u32) -> bool) -> bool {
        self.0.iter().any(|all| all.iter().all(|l| l.holds(on)))
    }

    pub(crate) fn flags(&self, out: &mut Vec<u32>) {
        for l in self.0.iter().flatten() {
            l.flags(out);
        }
    }
}

// --- the catalog ----------------------------------------------------------------

/// A pickup of the item list.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemInfo {
    /// The items it gives, by name (`Kukri ×4, Rune Arc`).
    pub what: String,
    pub region: Option<String>,
}

/// A grace or a boss of the places.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceInfo {
    /// `g<row>` or `b<flag>`.
    pub id: String,
    pub boss: bool,
    pub name: Option<String>,
    pub map: MapName,
    pub x: f32,
    pub y: f32,
    /// Where it really is inside a small dungeon (a pixel of `map`).
    pub inner: Option<[f32; 2]>,
    pub region: Option<String>,
    pub flags: Vec<u32>,
}

/// A questline: its steps' and ends' conditions.
#[derive(Clone, Debug, PartialEq)]
pub struct LineInfo {
    pub id: String,
    pub name: String,
    pub steps: Vec<(String, Cond)>,
    /// The ends that count as the quest done.
    pub done: Vec<Cond>,
}

/// The block of Leyndell, Ashen Capital; the Royal Capital's is `m11_00`.
pub const ASH_BLOCK: &str = "m11_05";

/// Whether a grace (`g<row>`) is the Ashen Capital's (rows 1105xx) or the
/// Royal Capital's (1100xx); `None` for every other place.
pub(super) fn ash_grace(id: &str) -> Option<bool> {
    let row: u32 = id.strip_prefix('g')?.parse().ok()?;
    match row / 100 {
        1100 => Some(false),
        1105 => Some(true),
        _ => None,
    }
}

/// A Site of Grace with a region, for the region of a position.
#[derive(Clone, Debug, PartialEq)]
struct RegionMark {
    map: MapName,
    x: f32,
    y: f32,
    region: String,
    /// Of which Leyndell, when it is one of its graces.
    ash: Option<bool>,
}

/// Everything the logbook knows about the flags and the regions.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    /// Build ids of the lists it was made from (items, places, quests).
    pub builds: [Option<String>; 3],
    pub items: HashMap<u32, ItemInfo>,
    pub places: Vec<PlaceInfo>,
    /// Flag → index in `places`.
    place_of: HashMap<u32, usize>,
    /// A boss's `NpcParam` rows (its health bars) → index in `places`.
    boss_of_npc: HashMap<i32, usize>,
    pub lines: Vec<LineInfo>,
    /// Flag → the lines whose steps or ends read it.
    lines_of: HashMap<u32, Vec<usize>>,
    marks: Vec<RegionMark>,
    /// Small dungeon (`m31_03`) → its region (from its grace).
    dungeon_region: HashMap<String, String>,
    /// Small dungeons and legacy dungeons (`m10_00`) by id → name.
    pub dungeon_names: HashMap<String, String>,
}

impl Catalog {
    /// The catalog of the lists given (each may be missing or unreadable:
    /// then it adds nothing).
    pub fn from_lists(
        items: Option<&[u8]>,
        places: Option<&[u8]>,
        quests: Option<&[u8]>,
    ) -> Catalog {
        let items: ItemsList = items
            .and_then(|b| serde_json::from_slice(b).ok())
            .unwrap_or_default();
        let places: PlacesList = places
            .and_then(|b| serde_json::from_slice(b).ok())
            .unwrap_or_default();
        let quests: QuestsList = quests
            .and_then(|b| serde_json::from_slice(b).ok())
            .unwrap_or_default();
        let mut c = Catalog::default();
        for p in places.places {
            let boss = match p.kind.as_str() {
                "grace" => false,
                "boss" => true,
                _ => continue,
            };
            if let (false, Some(region), Some(d)) = (boss, &p.region, &p.dungeon) {
                c.dungeon_region.entry(d.clone()).or_insert(region.clone());
            }
            if !boss && let Some(region) = &p.region {
                c.marks.push(RegionMark {
                    map: p.map,
                    x: p.x,
                    y: p.y,
                    region: region.clone(),
                    ash: ash_grace(&p.id),
                });
            }
            let i = c.places.len();
            for &f in &p.flags {
                c.place_of.entry(f).or_insert(i);
            }
            c.places.push(PlaceInfo {
                id: p.id,
                boss,
                name: p.name,
                map: p.map,
                x: p.x,
                y: p.y,
                inner: p.inner.map(|v| [v[0], v[1]]),
                region: p.region,
                flags: p.flags,
            });
        }
        for d in &items.dungeons {
            c.dungeon_names.insert(d.id.clone(), d.name.clone());
        }
        for a in &items.areas {
            c.dungeon_names.insert(a.id.clone(), a.name.clone());
        }
        for e in &items.entries {
            // A boss's health bars name the boss whose reward this is.
            if let Some(&i) = c.place_of.get(&e.flag).filter(|&&i| c.places[i].boss) {
                for npc in e.npc.into_iter().chain(e.fight.iter().map(|m| m.npc)) {
                    if npc > 0 {
                        c.boss_of_npc.entry(npc).or_insert(i);
                    }
                }
            }
            let what = names(&e.items);
            let region = e
                .places
                .first()
                .map(|p| (p, p.block.as_deref() == Some(ASH_BLOCK)))
                .and_then(|(p, ash)| match (&p.dungeon, p.map, p.x, p.y) {
                    (Some(d), ..) => c.dungeon_region.get(d).cloned().or_else(|| {
                        let d = items.dungeons.iter().find(|x| &x.id == d)?;
                        c.region_at(d.map?, d.x?, d.y?, ash)
                    }),
                    (None, Some(m), Some(x), Some(y)) => c.region_at(m, x, y, ash),
                    _ => None,
                });
            c.items.entry(e.flag).or_insert(ItemInfo { what, region });
        }
        for l in quests.lines {
            let i = c.lines.len();
            let mut flags = Vec::new();
            for s in &l.steps {
                s.done.flags(&mut flags);
            }
            let done: Vec<Cond> = l
                .ends
                .into_iter()
                .filter(|e| e.kind == "done")
                .map(|e| e.when)
                .collect();
            for d in &done {
                d.flags(&mut flags);
            }
            flags.sort_unstable();
            flags.dedup();
            for f in flags {
                c.lines_of.entry(f).or_default().push(i);
            }
            c.lines.push(LineInfo {
                id: l.id,
                name: l.name,
                steps: l.steps.into_iter().map(|s| (s.text, s.done)).collect(),
                done,
            });
        }
        c
    }

    /// The region at a pixel of a map: the nearest grace's on that map.
    /// Leyndell's two states lie on the same spot: only the graces of the
    /// one that stands (`ash`: the Ashen Capital) count.
    pub fn region_at(&self, map: MapName, x: f32, y: f32, ash: bool) -> Option<String> {
        self.marks
            .iter()
            .filter(|m| m.map == map && m.ash.is_none_or(|a| a == ash))
            .min_by(|a, b| {
                let da = (a.x - x).powi(2) + (a.y - y).powi(2);
                let db = (b.x - x).powi(2) + (b.y - y).powi(2);
                da.total_cmp(&db)
            })
            .map(|m| m.region.clone())
    }

    /// The names of Leyndell's two states: the Ashen Capital's, the Royal
    /// Capital's.
    pub(super) fn leyndells(&self) -> Option<(&str, &str)> {
        let of = |ash| self.marks.iter().find(|m| m.ash == Some(ash));
        let (a, r) = (&of(true)?.region, &of(false)?.region);
        (a != r).then_some((a, r))
    }

    /// The region of a small dungeon (`m31_03`), from its grace.
    pub fn dungeon_region(&self, id: &str) -> Option<String> {
        self.dungeon_region.get(id).cloned()
    }

    /// The grace or boss a flag belongs to.
    pub fn place(&self, flag: u32) -> Option<(usize, &PlaceInfo)> {
        self.place_of.get(&flag).map(|&i| (i, &self.places[i]))
    }

    /// The boss whose health bar this `NpcParam` row is.
    pub fn boss_of_npc(&self, npc: i32) -> Option<&PlaceInfo> {
        self.boss_of_npc.get(&npc).map(|&i| &self.places[i])
    }

    /// The questlines that read a flag.
    pub fn lines_of(&self, flag: u32) -> &[usize] {
        self.lines_of.get(&flag).map_or(&[], Vec::as_slice)
    }

    /// The grace nearest a pixel within `r` metres, by name (where a fast
    /// travel landed), in the Leyndell that stands.
    pub fn grace_near(
        &self,
        map: MapName,
        x: f32,
        y: f32,
        r: f32,
        ash: bool,
    ) -> Option<&PlaceInfo> {
        self.places
            .iter()
            .filter(|p| !p.boss && p.map == map && ash_grace(&p.id).is_none_or(|a| a == ash))
            .map(|p| (p, (p.x - x).powi(2) + (p.y - y).powi(2)))
            .filter(|(_, d)| *d <= r * r)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    }

    /// Counts from the save's flags (`on`): items picked up, graces lit,
    /// bosses defeated, quests done, and the first three by region.
    pub fn counts(&self, on: &dyn Fn(u32) -> bool) -> Counts {
        let mut c = Counts::default();
        for (&flag, item) in &self.items {
            if on(flag) {
                c.items += 1;
                if let Some(r) = &item.region {
                    c.regions.entry(r.clone()).or_default().items += 1;
                }
            }
        }
        for p in &self.places {
            if p.flags.iter().any(|&f| on(f)) {
                let r = p
                    .region
                    .as_ref()
                    .map(|r| c.regions.entry(r.clone()).or_default());
                if p.boss {
                    c.bosses += 1;
                    if let Some(r) = r {
                        r.bosses += 1;
                    }
                } else {
                    c.graces += 1;
                    if let Some(r) = r {
                        r.graces += 1;
                    }
                }
            }
        }
        c.quests = self
            .lines
            .iter()
            .filter(|l| l.done.iter().any(|d| d.holds(on)))
            .count() as u32;
        c
    }
}

/// What the save's flags say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub items: u32,
    pub graces: u32,
    pub bosses: u32,
    pub quests: u32,
    pub regions: BTreeMap<String, RegionFlags>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RegionFlags {
    pub items: u32,
    pub graces: u32,
    pub bosses: u32,
}

/// The names of a pickup's items: `Kukri ×4, Rune Arc` (three at most).
fn names(items: &[Item]) -> String {
    let mut out: Vec<String> = items
        .iter()
        .filter(|i| !i.name.is_empty())
        .take(3)
        .map(|i| {
            if i.count > 1 {
                format!("{} ×{}", i.name, i.count)
            } else {
                i.name.clone()
            }
        })
        .collect();
    if items.len() > 3 {
        out.push(format!("+{}", items.len() - 3));
    }
    out.join(", ")
}
