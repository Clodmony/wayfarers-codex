//! The quest tracker (stage 25): where the quest NPCs stand, which flags
//! put them there, and each questline as steps that follow the save.
//!
//! From the player's own game:
//!
//! - the **characters**: every enemy part of the map layouts whose
//!   `NpcParam` row carries one of the quest NPCs' names (`NpcName` text
//!   ids, [`lines`]); one per place the NPC can stand at;
//! - **when each one is shown**: the event scripts that switch the
//!   character on and off, read by [`script`]: the flag combinations that
//!   leave it on. The game keeps one flag per stage of an NPC's story, so
//!   the place whose combination holds is where the NPC is now;
//! - the **names** of NPCs, items and places in the game's language, and
//!   the place next to each character (the nearest named place of
//!   `places.json`).
//!
//! Written by hand ([`lines`]): the order of each questline's steps, their
//! wording in our own words, and the numbers of the game's flags that say
//! a step is done.
//!
//! What each line gives ([`rewards`], stage 34): the item list's entries
//! and shop wares tied to the step or end that gives them, by their flags,
//! the steps' texts and the item list's NPC names, with a short table by
//! hand.
//!
//! The result is `quests.json` in the data folder. The page follows the
//! flags live (they travel with the items' picked-up flags); [`QuestsFile::
//! state`] is the same reading in Rust, for the tests and the game run's
//! log.

pub mod lines;
pub mod rewards;
pub mod script;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use codex_core::coords::{BlockId, Layer, MapName, WorldMapper, map_px};
use codex_core::kept::Unread;
use serde::{Deserialize, Serialize};

use crate::emevd::{self, Emevd};
use crate::places::{PlaceParams, PlacesFile};
use crate::{
    GameParams, ItemsFile, Names, Result, Source, msb, parse_block, round1, short_block, short_hash,
};
use crate::{category, to_level0};

/// Bumped when the file's layout or its contents' rules change.
pub const FORMAT: u32 = 3;
/// The quests file in the data folder.
pub const FILE: &str = "quests.json";

/// How far a named place may be to name a character's spot, in metres.
const NEAR_M: f32 = 400.0;
/// A Site of Grace this near names the spot before any other place.
const GRACE_M: f32 = 150.0;
/// A character named by two events: at most this many flag lists.
const MAX_LISTS: usize = 64;
const MAX_DEPTH: usize = 6;
const MAX_STARTED: usize = 200_000;
/// A range of flags longer than this is not followed.
const MAX_RANGE: u32 = 64;

// --- the file -----------------------------------------------------------------

/// One thing that must hold. In the file a flag is a number (negative:
/// the flag is off) and a range `{"r": [first, last], "s": state}` with
/// the state 0 all off, 1 all on, 2 one or more on, 3 one or more off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Lit {
    Flag(i64),
    Range { r: [u32; 2], s: u8 },
}

impl Lit {
    pub fn holds(self, on: &dyn Fn(u32) -> bool) -> bool {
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

    fn flags(self, out: &mut BTreeSet<u32>) {
        match self {
            Lit::Flag(f) => {
                out.insert(f.unsigned_abs() as u32);
            }
            Lit::Range { r: [lo, hi], .. } => {
                out.extend(lo..=hi.min(lo.saturating_add(MAX_RANGE)));
            }
        }
    }
}

/// A condition on the flags: one of the lists holds, each list in full.
/// No list: never.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Cond(pub Vec<Vec<Lit>>);

impl Cond {
    pub fn holds(&self, on: &dyn Fn(u32) -> bool) -> bool {
        self.0.iter().any(|all| all.iter().all(|l| l.holds(on)))
    }

    fn flags(&self, out: &mut BTreeSet<u32>) {
        for l in self.0.iter().flatten() {
            l.flags(out);
        }
    }

    fn from_lists(lists: &[&[i64]]) -> Cond {
        Cond(
            lists
                .iter()
                .map(|l| l.iter().map(|&f| Lit::Flag(f)).collect())
                .collect(),
        )
    }
}

/// A position on a map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub map: MapName,
    pub x: f32,
    pub y: f32,
    /// Height in the game's metres.
    pub h: f32,
}

/// One place an NPC can stand at: a character of a map layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NpcPlace {
    pub entity: u32,
    /// The block it is placed in (`m60_42_36`).
    pub block: String,
    /// Where on a map; a character in a small dungeon stands at the
    /// dungeon's entrance; none in a block no map shows.
    #[serde(flatten, skip_serializing_if = "Option::is_none", default)]
    pub spot: Option<Spot>,
    /// The named place next to it (or the dungeon it is in), in the
    /// game's language.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub near: Option<String>,
    /// The small dungeon it is in (`m31_15`).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub dungeon: Option<String>,
    /// Shown when this holds. Empty with `always`.
    pub when: Cond,
    /// No script hides it.
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub always: bool,
    /// The scripts hide it by more than flags (where the player is, the
    /// time of day), or were not understood: it may be hidden although
    /// `when` holds.
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub unsure: bool,
}

/// A quest NPC under one of its names, with every place it can stand at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Npc {
    /// The `NpcName` text id.
    pub id: i32,
    pub name: String,
    pub places: Vec<NpcPlace>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// A step of the line: done when a later one is.
    Step,
    /// Can be left out: not done just because a later step is, and never
    /// the current step.
    Optional,
    /// A choice or a deed that ends another questline or locks a step.
    NoReturn,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestStep {
    /// What to do, in our words, with the game's names put in.
    pub text: String,
    pub kind: StepKind,
    /// Where to go, when the step names a fixed place.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub at: Option<Spot>,
    /// The name of that place.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub near: Option<String>,
    /// The NPC (name id) to go to, wherever it stands now.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub npc: Option<i32>,
    pub done: Cond,
    /// A warning or what we are not sure of.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndKind {
    Done,
    Failed,
    /// Cannot go on in this playthrough.
    Locked,
}

/// How a questline can end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestEnd {
    pub text: String,
    pub kind: EndKind,
    pub when: Cond,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestLine {
    pub id: String,
    /// The NPC's name in the game's language (the first of `npcs`).
    pub name: String,
    /// The `NpcName` ids the NPC goes by.
    pub npcs: Vec<i32>,
    /// The page of the Elden Ring wiki (its English title).
    pub wiki: String,
    pub dlc: bool,
    /// The player has met the NPC.
    pub met: Cond,
    /// One of these flags is on: the NPC is dead.
    pub dead: Vec<u32>,
    pub steps: Vec<QuestStep>,
    pub ends: Vec<QuestEnd>,
    /// How sure the steps' flags are, in a sentence.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub sure: Option<String>,
    /// What the line gives, by step and end (stage 34), from the item
    /// list.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub rewards: Vec<rewards::QuestReward>,
}

/// What the build found and left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub lines: usize,
    pub steps: usize,
    pub npcs: usize,
    pub places: usize,
    /// Characters no script hides.
    pub places_always: usize,
    /// Characters hidden by more than flags, or by scripts not understood.
    pub places_unsure: usize,
    pub places_not_understood: usize,
    /// Characters in blocks no map shows (the Roundtable Hold).
    pub places_off_map: usize,
    pub scripts: usize,
    pub scripts_unreadable: usize,
    pub events_started: usize,
    /// Names of the lines no character carries.
    pub names_without_character: Vec<i32>,
    /// Steps whose place (an entity, grace or map point) was not found.
    pub steps_without_place: Vec<String>,
    /// Texts whose name the game does not have (the English one is shown).
    pub names_not_in_game: Vec<String>,
    pub flags: usize,
    /// The rewards (stage 34).
    #[serde(default)]
    pub rewards: rewards::RewardStats,
}

/// `quests.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestsFile {
    pub format: u32,
    pub fingerprint: String,
    /// Short id of the build, for the page's cache.
    pub build: String,
    pub lang: String,
    pub npcs: Vec<Npc>,
    pub lines: Vec<QuestLine>,
    pub stats: Stats,
}

impl QuestsFile {
    /// Every flag to watch.
    pub fn flags(&self) -> Vec<u32> {
        let mut out = BTreeSet::new();
        for p in self.npcs.iter().flat_map(|n| &n.places) {
            p.when.flags(&mut out);
        }
        for l in &self.lines {
            l.met.flags(&mut out);
            out.extend(l.dead.iter().copied());
            for s in &l.steps {
                s.done.flags(&mut out);
            }
            for e in &l.ends {
                e.when.flags(&mut out);
            }
            for r in &l.rewards {
                out.insert(r.flag);
                out.extend(r.rel);
                if let Some(from) = &r.from {
                    from.flags(&mut out);
                }
            }
        }
        out.remove(&0);
        out.into_iter().collect()
    }

    pub fn npc(&self, id: i32) -> Option<&Npc> {
        self.npcs.iter().find(|n| n.id == id)
    }

    /// Where the NPCs of `line` stand with the flags `on`: `(name id,
    /// index of the place)`.
    pub fn standing(&self, line: &QuestLine, on: &dyn Fn(u32) -> bool) -> Vec<(i32, usize)> {
        let mut out = Vec::new();
        for id in &line.npcs {
            let Some(npc) = self.npc(*id) else { continue };
            let here: Vec<usize> = (0..npc.places.len())
                .filter(|&i| !npc.places[i].always && npc.places[i].when.holds(on))
                .collect();
            // Of several places at once, those the scripts are sure of.
            let sure = here.iter().any(|&i| !npc.places[i].unsure);
            out.extend(
                here.into_iter()
                    .filter(|&i| !(sure && npc.places[i].unsure))
                    .map(|i| (npc.id, i)),
            );
        }
        out
    }

    /// The state of every line with the flags `on`.
    pub fn state(&self, on: &dyn Fn(u32) -> bool) -> Vec<LineState> {
        self.lines.iter().map(|l| l.state(on)).collect()
    }
}

/// Where a questline is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    NotMet,
    /// At the step `LineState::step`.
    Active,
    Done,
    Failed,
    Locked,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LineState {
    pub progress: Progress,
    /// Each step: done.
    pub done: Vec<bool>,
    /// The current step: the first that is neither done nor optional.
    pub step: Option<usize>,
    /// The end reached (index into `ends`).
    pub end: Option<usize>,
    pub dead: bool,
}

impl QuestLine {
    pub fn state(&self, on: &dyn Fn(u32) -> bool) -> LineState {
        // A step is done when its flags say so, or a later step of the
        // line is done (optional ones tell nothing about the others).
        let mut done: Vec<bool> = self.steps.iter().map(|s| s.done.holds(on)).collect();
        let mut later = false;
        for (i, s) in self.steps.iter().enumerate().rev() {
            if s.kind != StepKind::Optional {
                done[i] |= later;
                later |= done[i];
            }
        }
        let step = self
            .steps
            .iter()
            .enumerate()
            .position(|(i, s)| !done[i] && s.kind != StepKind::Optional);
        let end = self.ends.iter().position(|e| e.when.holds(on));
        let dead = self.dead.iter().any(|&f| on(f));
        let progress = match end.map(|i| self.ends[i].kind) {
            Some(EndKind::Done) => Progress::Done,
            Some(EndKind::Failed) => Progress::Failed,
            Some(EndKind::Locked) => Progress::Locked,
            None if dead => Progress::Failed,
            None if step.is_none() && !self.steps.is_empty() => Progress::Done,
            None if done.iter().any(|&d| d) || self.met.holds(on) => Progress::Active,
            None => Progress::NotMet,
        };
        LineState {
            progress,
            done,
            step: step.filter(|_| progress == Progress::Active || progress == Progress::NotMet),
            end,
            dead,
        }
    }
}

// --- the build ------------------------------------------------------------------

/// A part of a layout: where it stands.
struct Standing {
    block: BlockId,
    pos: [f32; 3],
}

/// When the scripts show an entity: every event that switches it.
#[derive(Default)]
struct Switched {
    shown: Vec<script::Shown>,
    not_understood: bool,
}

struct Places<'a> {
    mapper: WorldMapper,
    file: &'a PlacesFile,
    rows: &'a PlaceParams,
    names: &'a Names,
}

impl Places<'_> {
    /// The named place nearest to a spot of a map.
    fn near(&self, s: &Spot) -> Option<String> {
        let nearest = |graces: bool, within: f32| {
            self.file
                .places
                .iter()
                .filter(|p| p.map == s.map && p.name.is_some())
                .filter(|p| match p.kind {
                    crate::places::Kind::Boss => false,
                    crate::places::Kind::Grace => true,
                    _ => !graces,
                })
                .map(|p| ((p.x - s.x).powi(2) + (p.y - s.y).powi(2), p))
                .filter(|(d, _)| *d <= within * within)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .and_then(|(_, p)| p.name.clone())
        };
        // A Site of Grace close by says more than a mark that many
        // places share (the DLC's crosses).
        nearest(true, GRACE_M).or_else(|| nearest(false, NEAR_M))
    }

    /// The Site of Grace nearest to a position of a block no map shows.
    fn grace_in_block(&self, block: BlockId, pos: [f32; 3]) -> Option<String> {
        self.rows
            .graces
            .iter()
            .filter(|g| g.block.0 == block.area() && g.block.1 == block.block())
            .map(|g| {
                let d: f32 = (0..3).map(|i| (g.pos[i] - pos[i]).powi(2)).sum();
                (d, g)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .and_then(|(_, g)| self.names.place(g.text_id).map(str::to_string))
    }

    /// Where a position of a layout is: `(spot, name, dungeon)`.
    fn locate(&self, at: &Standing) -> (Option<Spot>, Option<String>, Option<String>) {
        let (block, pos) = to_level0(at.block, at.pos);
        let global = self.mapper.to_global(block, pos);
        let layer = Layer::of(block, global.as_ref());
        if layer == Layer::Dungeon {
            let id = short_block(block);
            let mark = self.file.places.iter().find(|p| {
                p.dungeon.as_deref() == Some(&id)
                    && !matches!(
                        p.kind,
                        crate::places::Kind::Boss | crate::places::Kind::Grace
                    )
            });
            let spot = mark.map(|p| Spot {
                map: p.map,
                x: p.x,
                y: p.y,
                h: p.h.unwrap_or(0.0),
            });
            let name = mark
                .and_then(|p| p.name.clone())
                .or_else(|| self.grace_in_block(block, pos));
            return (spot, name, Some(id));
        }
        // A block whose Sites of Grace no map shows (the Roundtable Hold)
        // is not on a map either, wherever the game's numbers put it.
        let mut in_block = self
            .rows
            .graces
            .iter()
            .filter(|g| g.block.0 == block.area() && g.block.1 == block.block())
            .peekable();
        let hidden = in_block.peek().is_some()
            && in_block.all(|g| !(g.shown.overworld || g.shown.underground || g.shown.dlc));
        let spot = global.filter(|_| !hidden).and_then(|g| {
            let map = MapName::of(layer, &g)?;
            let [x, y] = map_px(map, &g)?;
            Some(Spot {
                map,
                x: round1(x),
                y: round1(y),
                h: round1(g.y),
            })
        });
        let name = match &spot {
            Some(s) => self.near(s),
            None => self.grace_in_block(block, pos),
        };
        (spot, name, None)
    }

    fn row(&self, shown: crate::places::Shown, block: (u8, u8, u8), pos: [f32; 3]) -> Option<Spot> {
        let map = if shown.overworld {
            MapName::Overworld
        } else if shown.underground {
            MapName::Underground
        } else if shown.dlc {
            MapName::Dlc
        } else {
            return None;
        };
        let g = self
            .mapper
            .to_global(BlockId::from_parts(block.0, block.1, block.2, 0), pos)?;
        let [x, y] = map_px(map, &g)?;
        Some(Spot {
            map,
            x: round1(x),
            y: round1(y),
            h: round1(g.y),
        })
    }
}

/// Both hold: every list of `a` with every list of `b` that does not
/// contradict it.
fn both(a: &[Vec<script::Literal>], b: &[Vec<script::Literal>]) -> Vec<Vec<script::Literal>> {
    let mut out = Vec::new();
    for x in a {
        for y in b {
            if x.iter()
                .any(|(k, v)| y.iter().any(|(l, w)| k == l && v != w))
            {
                continue;
            }
            let mut all = x.clone();
            for l in y {
                if !all.contains(l) {
                    all.push(*l);
                }
            }
            all.sort();
            if !out.contains(&all) {
                out.push(all);
            }
        }
    }
    out
}

fn lit(l: &script::Literal) -> Option<Lit> {
    Some(match *l {
        (script::Atom::Flag(f), on) => Lit::Flag(if on { f as i64 } else { -(f as i64) }),
        (script::Atom::Range(s, lo, hi), _) => Lit::Range { r: [lo, hi], s },
        (script::Atom::Other(_), _) => return None,
    })
}

/// A text of [`lines`] with the game's names put in: `{g:8105|Name}` is a
/// goods name (`w` weapon, `p` armour, `a` talisman, `s` ash of war, `n`
/// an NPC, `l` a place); the English name after the bar is shown when
/// the game has none.
fn fill(text: &str, names: &Names, missing: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        let inner = &rest[start + 1..start + end];
        rest = &rest[start + end + 1..];
        let (key, english) = inner.split_once('|').unwrap_or((inner, ""));
        let found = key.split_once(':').and_then(|(kind, id)| {
            let id: i32 = id.parse().ok()?;
            match kind {
                "g" => names.item(category::LOT_GOODS, id),
                "w" => names.item(category::LOT_WEAPON, id),
                "p" => names.item(category::LOT_ARMOUR, id),
                "a" => names.item(category::LOT_TALISMAN, id),
                "s" => names.item(category::LOT_ASH_OF_WAR, id),
                "n" => names.npc(id),
                "l" => names.place(id),
                _ => None,
            }
        });
        match found {
            Some(name) => out.push_str(name),
            None => {
                if !missing.iter().any(|m| m == key) {
                    missing.push(key.to_string());
                }
                out.push_str(english);
            }
        }
    }
    out.push_str(rest);
    out
}

/// Builds the quests from the game's layouts and scripts (`source`), the
/// params, the places, the item list (the rewards) and the names.
pub fn build(
    source: &dyn Source,
    params: &GameParams,
    rows: &PlaceParams,
    places: &PlacesFile,
    items: &ItemsFile,
    names: &Names,
) -> Result<QuestsFile> {
    let mut file = build_lines(lines::LINES, source, params, rows, places, names)?;
    let name = |id: i32| names.npc(id).map(str::to_string);
    let ctx = rewards::Ctx {
        items,
        npc_names: &params.npc_names,
        custom_weapons: &params.custom_weapons,
        name: &name,
    };
    rewards::add(&mut file, lines::LINES, rewards::TABLE, &ctx);
    file.stats.flags = file.flags().len();
    Ok(file)
}

/// [`build`] for the questlines `lines`.
pub fn build_lines(
    lines: &[lines::Line],
    source: &dyn Source,
    params: &GameParams,
    rows: &PlaceParams,
    places: &PlacesFile,
    names: &Names,
) -> Result<QuestsFile> {
    let mut stats = Stats::default();
    let wanted_names: BTreeSet<i32> = lines.iter().flat_map(|l| l.npcs.iter().copied()).collect();
    let wanted_entities: BTreeSet<u32> = lines
        .iter()
        .flat_map(|l| l.steps.iter())
        .filter_map(|s| match s.at {
            lines::At::Entity(e) => Some(e),
            _ => None,
        })
        .collect();
    // The layouts: the NPCs' characters and the entities the steps name.
    let mut characters: Vec<(i32, u32, Standing)> = Vec::new();
    let mut entities: HashMap<u32, Standing> = HashMap::new();
    source.each_msb(&mut |_, _, name, bytes| {
        let (Some(block), Ok(bytes)) = (parse_block(name), bytes) else {
            return;
        };
        let Ok(layout) = msb::parse(&bytes) else {
            return;
        };
        for p in &layout.parts {
            let entity = p.entity as u32;
            let at = || Standing { block, pos: p.pos };
            if entity != 0 && wanted_entities.contains(&entity) {
                entities.entry(entity).or_insert_with(at);
            }
            if p.kind == msb::PART_ENEMY
                && let Some(name) = params.npc_names.get(&p.npc_param)
                && wanted_names.contains(name)
            {
                characters.push((*name, entity, at()));
            }
        }
    })?;
    // The scripts: every event started from a block's start events that
    // switches one of the characters.
    let npc_entities: BTreeSet<u32> = characters.iter().map(|c| c.1).filter(|&e| e != 0).collect();
    let mut switched: HashMap<u32, Switched> = HashMap::new();
    let mut shared: Option<Emevd> = None;
    let mut started = 0usize;
    source.each_emevd(&mut |name, bytes| {
        let parsed = bytes.and_then(|b| emevd::parse(&b));
        let Ok(file) = parsed else {
            stats.scripts_unreadable += 1;
            return;
        };
        stats.scripts += 1;
        if name == "common_func" {
            shared = Some(file);
            return;
        }
        let mut todo: Vec<(bool, u64, Vec<u8>, usize)> =
            vec![(false, 0, Vec::new(), 0), (false, 50, Vec::new(), 0)];
        while let Some((in_shared, id, args, depth)) = todo.pop() {
            let event = match (in_shared, &shared) {
                (false, _) => file.get(id),
                (true, Some(s)) => s.get(id),
                (true, None) => None,
            };
            let Some(event) = event else { continue };
            started += 1;
            if started > MAX_STARTED {
                return;
            }
            let ins = script::with_args(event, &args);
            for e in script::switched(&ins) {
                if !npc_entities.contains(&e) {
                    continue;
                }
                let s = switched.entry(e).or_default();
                match script::shown(&ins, e) {
                    Some(shown) => s.shown.push(shown),
                    None => s.not_understood = true,
                }
            }
            if depth < MAX_DEPTH {
                for i in &ins {
                    if let Some((in_shared, id, args)) = script::started(i) {
                        todo.push((in_shared, id, args.to_vec(), depth + 1));
                    }
                }
            }
        }
    })?;
    stats.events_started = started;
    let finder = Places {
        mapper: params.mapper(),
        file: places,
        rows,
        names,
    };
    // The NPCs with their places, in the order of the lines' names.
    let mut npcs: Vec<Npc> = Vec::new();
    for (name_id, entity, at) in characters {
        let (spot, near, dungeon) = finder.locate(&at);
        let mut place = NpcPlace {
            entity,
            block: short_block(to_level0(at.block, at.pos).0),
            spot,
            near,
            dungeon,
            when: Cond::default(),
            always: true,
            unsure: false,
        };
        if let Some(s) = switched.get(&entity) {
            let mut lists: Option<Vec<Vec<script::Literal>>> = None;
            for shown in s.shown.iter().filter(|s| !s.always) {
                place.unsure |= shown.unsure;
                lists = Some(match lists {
                    None => shown.any.clone(),
                    Some(l) => {
                        let b = both(&l, &shown.any);
                        if b.len() > MAX_LISTS {
                            place.unsure = true;
                            l
                        } else {
                            b
                        }
                    }
                });
            }
            if let Some(lists) = lists {
                place.always = false;
                place.when = Cond(
                    lists
                        .iter()
                        .map(|l| l.iter().filter_map(lit).collect())
                        .collect(),
                );
            }
            if s.not_understood {
                place.unsure = true;
                stats.places_not_understood += 1;
            }
        }
        if let Some((_, only)) = lines::ONLY_WHEN.iter().find(|(e, _)| *e == entity) {
            let only = Cond::from_lists(only);
            place.when = if place.always {
                only
            } else {
                Cond(
                    place
                        .when
                        .0
                        .iter()
                        .flat_map(|a| {
                            only.0
                                .iter()
                                .map(move |b| [a.as_slice(), b.as_slice()].concat())
                        })
                        .collect(),
                )
            };
            place.always = false;
        }
        if let Some(&(_, shows)) = lines::DISGUISED.iter().find(|(e, _)| *e == entity) {
            for all in &mut place.when.0 {
                all.retain(|l| *l != Lit::Flag(i64::from(shows)));
            }
        }
        stats.places += 1;
        stats.places_always += usize::from(place.always);
        stats.places_unsure += usize::from(place.unsure);
        stats.places_off_map += usize::from(place.spot.is_none());
        match npcs.iter_mut().find(|n| n.id == name_id) {
            Some(n) => n.places.push(place),
            None => npcs.push(Npc {
                id: name_id,
                name: names
                    .npc(name_id)
                    .map_or_else(|| format!("NPC {name_id}"), str::to_string),
                places: vec![place],
            }),
        }
    }
    npcs.sort_by_key(|n| n.id);
    stats.npcs = npcs.len();
    stats.names_without_character = wanted_names
        .iter()
        .copied()
        .filter(|id| !npcs.iter().any(|n| n.id == *id))
        .collect();
    // The lines.
    let mut missing = Vec::new();
    let mut out_lines = Vec::new();
    for l in lines {
        let mut steps = Vec::new();
        for (i, s) in l.steps.iter().enumerate() {
            let mut step = QuestStep {
                text: fill(s.text, names, &mut missing),
                kind: s.kind,
                at: None,
                near: None,
                npc: None,
                done: Cond::from_lists(s.done),
                note: (!s.note.is_empty()).then(|| fill(s.note, names, &mut missing)),
            };
            let mut not_found = false;
            match s.at {
                lines::At::None => {}
                lines::At::Npc(id) => step.npc = Some(id),
                lines::At::Entity(e) => match entities.get(&e) {
                    Some(at) => {
                        let (spot, near, _) = finder.locate(at);
                        not_found = spot.is_none();
                        step.at = spot;
                        step.near = near;
                    }
                    None => not_found = true,
                },
                lines::At::Grace(id) => {
                    match rows.graces.iter().find(|g| g.id == id) {
                        Some(g) => {
                            step.at = finder.row(g.shown, g.block, g.pos);
                            step.near = names.place(g.text_id).map(str::to_string);
                        }
                        None => not_found = true,
                    }
                    not_found |= step.at.is_none();
                }
                lines::At::Point(id) => {
                    match rows.points.iter().find(|p| p.id == id) {
                        Some(p) => {
                            step.at = finder.row(p.shown, p.block, p.pos);
                            step.near = p
                                .text_ids
                                .iter()
                                .find_map(|&t| names.place(t))
                                .map(str::to_string);
                        }
                        None => not_found = true,
                    }
                    not_found |= step.at.is_none();
                }
            }
            if not_found {
                stats
                    .steps_without_place
                    .push(format!("{} {}", l.id, i + 1));
            }
            steps.push(step);
        }
        stats.steps += steps.len();
        out_lines.push(QuestLine {
            id: l.id.to_string(),
            name: l
                .npcs
                .first()
                .and_then(|&id| names.npc(id))
                .unwrap_or(l.name)
                .to_string(),
            npcs: l.npcs.to_vec(),
            wiki: l.wiki.to_string(),
            dlc: l.dlc,
            met: Cond::from_lists(l.met),
            dead: l.dead.to_vec(),
            steps,
            ends: l
                .ends
                .iter()
                .map(|e| QuestEnd {
                    text: fill(e.text, names, &mut missing),
                    kind: e.kind,
                    when: Cond::from_lists(e.when),
                })
                .collect(),
            sure: (!l.sure.is_empty()).then(|| l.sure.to_string()),
            rewards: Vec::new(),
        });
    }
    stats.lines = out_lines.len();
    stats.names_not_in_game = missing;
    let mut file = QuestsFile {
        format: FORMAT,
        fingerprint: String::new(),
        build: String::new(),
        lang: String::new(),
        npcs,
        lines: out_lines,
        stats,
    };
    file.stats.flags = file.flags().len();
    Ok(file)
}

/// Identifies what a build is made from: the places it stands on (the
/// game's files, version, params and language), the item list the
/// rewards come from, and the questlines with their rewards' table.
pub fn fingerprint(places: &PlacesFile, items: &ItemsFile) -> String {
    format!(
        "q{FORMAT}_{}{}_{}_{}",
        lines::stamp(),
        rewards::stamp(),
        items.build,
        places.fingerprint
    )
}

/// The quests file in `data_dir` if it was built from these.
pub fn load_ready(data_dir: &Path, fingerprint: &str) -> Option<QuestsFile> {
    let text = std::fs::read_to_string(data_dir.join(FILE)).ok()?;
    let f: QuestsFile = serde_json::from_str(&text).ok()?;
    (f.format == FORMAT && f.fingerprint == fingerprint).then_some(f)
}

/// What [`ensure`] did.
pub struct Ready {
    pub file: QuestsFile,
    pub path: PathBuf,
    pub built: bool,
}

/// Makes sure `quests.json` in `data_dir` is built from these places,
/// item list and questlines, building it if not; the layouts, scripts and
/// names are asked for only then.
pub fn ensure<'a>(
    data_dir: &Path,
    params: &GameParams,
    rows: &PlaceParams,
    places: &PlacesFile,
    items: &ItemsFile,
    source: &dyn Fn() -> Result<Box<dyn Source + 'a>>,
    names: &dyn Fn() -> Result<Names>,
) -> Result<Ready> {
    let fp = fingerprint(places, items);
    let path = data_dir.join(FILE);
    if let Some(file) = load_ready(data_dir, &fp) {
        return Ok(Ready {
            file,
            path,
            built: false,
        });
    }
    let source = source()?;
    let mut file = build(source.as_ref(), params, rows, places, items, &names()?)?;
    // Built without a file that could not be read: again at the next start.
    file.fingerprint = Unread::mark(&source.unread(), &fp);
    file.build = short_hash(&file.fingerprint);
    file.lang = places.lang.clone();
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

/// The lines' flags in a map by line id, for the game run's log.
pub fn summary(file: &QuestsFile, on: &dyn Fn(u32) -> bool) -> BTreeMap<String, String> {
    file.lines
        .iter()
        .map(|l| {
            let s = l.state(on);
            let at: Vec<String> = file
                .standing(l, on)
                .iter()
                .filter_map(|&(id, i)| {
                    let p = &file.npc(id)?.places[i];
                    Some(p.near.clone().unwrap_or_else(|| p.block.clone()))
                })
                .collect();
            let text = format!(
                "{:?}{} at [{}]",
                s.progress,
                s.step.map_or(String::new(), |i| format!(" step {}", i + 1)),
                at.join(", ")
            );
            (l.id.clone(), text)
        })
        .collect()
}

#[cfg(test)]
mod tests;
