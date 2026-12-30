//! The logbook (stage 33): a playthrough's journey and statistics, per
//! character, recorded beside the game. The page reads it through the
//! routes of `docs/logbook-api.md`.
//!
//! - **Readings:** the progress thread gives the [`Recorder`] every new
//!   position, the DLL's latest [`Live`] readings of the character (level,
//!   attributes, runes, play time, equipment, on Torrent or not, deaths)
//!   and the flags the mod reads anyway (items, graces, bosses, quests).
//! - **Events:** what changed becomes an [`Event`]: a death, an item
//!   picked up, a boss defeated, a grace lit, a waypoint reached, a route
//!   made, another map, a dungeon entered, a fast travel, a level up, a
//!   quest step. The first flags read of a character (and a burst of many
//!   at once, a load) are its state, not events: nothing that happened
//!   before the mod saw it is recorded as happening now.
//! - **Totals:** metres on foot and on Torrent (between readings, never
//!   across warps, load screens and falls), deaths, time in the world, by
//!   region (the nearest grace's, as the places list names it), boss tries,
//!   the level over time and the deaths per hour. Items, graces, bosses and
//!   quests are counted from the save's flags, so a character the mod meets
//!   late is counted in full.
//! - **Trail:** where the player went on each map, thinned (a point every
//!   5 m, or after 10 s with any move), in pieces split at load screens,
//!   warps and map changes.
//! - **Stored** per character in the data folder's `logbook/<key>/`:
//!   `events.jsonl` (appended), `trail-<map>.bin` (appended, 16 bytes a
//!   point), `totals.json` (written every 10 s while it changes) and
//!   `settings.json`. Nothing here touches the game.
//! - **The walk record** beside the trail ([`walk`]): the height, the ways
//!   shown and the gates' flags, so that a walk can be checked against the
//!   route network.

pub mod catalog;
mod city;
pub mod preview;
pub mod walk;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::coords::{BlockId, DUNGEON_AREAS, MapName};
use crate::explored::Character;
use crate::kept::Kept;
use crate::tracker::{Position, Status};

pub use catalog::Catalog;

/// The logbook's folder in the data folder.
pub const DIR: &str = "logbook";
/// Bumped when the files' layout changes.
pub const FORMAT: u32 = 1;
/// The trail gets a point when the player moved this far...
pub const TRAIL_STEP_M: f32 = 5.0;
/// ... or this long passed with any move.
pub const TRAIL_EVERY_MS: u64 = 10_000;
/// Two readings further apart than this are a warp, not a walk.
pub const JUMP_M: f32 = 50.0;
/// Faster than this is no walk or ride (a warp, a lift's load).
pub const MAX_SPEED_MPS: f32 = 35.0;
/// Movement is counted in steps of at least this much (no jitter).
const MIN_STEP_M: f32 = 1.0;
/// Readings further apart in time than this count no time and no way.
const MAX_GAP_MS: u64 = 2_000;
/// A position this far from the one before a load screen was a travel.
pub const TRAVEL_M: f32 = 150.0;
/// The same dungeon entered again this soon is told once.
const DUNGEON_AGAIN_MS: u64 = 5 * 60_000;
/// A load this soon after a death is the respawn.
const RESPAWN_MS: u64 = 60_000;
/// A fast travel landing this near a grace names it.
const GRACE_LANDING_M: f32 = 40.0;
/// More flags than this set at once are a load, not things done.
pub const FLAG_BURST: usize = 40;
/// A new character's flags count as its state after this long, even if
/// they did not change since the switch.
const BASELINE_AFTER_MS: u64 = 2_000;
/// A death this near a boss (with no health bar read) is a try at it.
const ARENA_M: f32 = 30.0;
/// The level series keeps at most this many points.
const MAX_SERIES: usize = 1_000;
/// Events a page asks for at once, at most.
pub const MAX_PAGE: usize = 1_000;
const HOUR_MS: u64 = 3_600_000;

/// A trail point: time (ms), x, y.
pub type TrailPoint = (u64, f32, f32);
/// A map's trail in pieces.
type Pieces = Vec<Vec<TrailPoint>>;

// --- the DLL's readings --------------------------------------------------------------

/// The character's eight attributes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attributes {
    pub vigor: u32,
    pub mind: u32,
    pub endurance: u32,
    pub strength: u32,
    pub dexterity: u32,
    pub intelligence: u32,
    pub faith: u32,
    pub arcane: u32,
}

/// What the character wears: the game's param ids of each slot that is
/// not empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Equipment {
    pub right: Vec<i32>,
    pub left: Vec<i32>,
    pub armour: Vec<i32>,
    pub talismans: Vec<i32>,
    /// The armour by its place: head, chest, arms, legs (stage 52, for the
    /// character card; `armour` leaves the empty places out).
    #[serde(default)]
    pub armour_slots: Option<[Option<i32>; 4]>,
    /// The weapon held in each hand now, of the slots in `right` and
    /// `left` (stage 52); the bare hands' own id when unarmed.
    #[serde(default)]
    pub held_right: Option<i32>,
    #[serde(default)]
    pub held_left: Option<i32>,
}

/// The DLL's latest readings of the character in the game. `None` where
/// the game could not be read.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Live {
    pub level: Option<u32>,
    pub attributes: Option<Attributes>,
    pub runes_held: Option<u32>,
    pub ng_cycle: Option<u32>,
    /// The game's own play time.
    pub play_ms: Option<u64>,
    pub equipment: Option<Equipment>,
    /// The names the game shows for the equipped ids (id as text).
    pub equipment_names: Option<BTreeMap<String, String>>,
    /// The equipped ids' icons (`iconId`, id as text; stage 36).
    pub equipment_icons: Option<BTreeMap<String, u32>>,
    /// On Torrent.
    pub mounted: bool,
    /// Deaths the DLL saw since the game started (counts up).
    pub deaths: u32,
    /// The boss health bar shown at the last of them (its `NpcParam` row).
    pub death_boss: Option<i32>,
    /// The game's own death count of the character (for the log).
    pub game_deaths: Option<u32>,
    /// Normal enemies the DLL saw the player kill since the game started
    /// (counts up; stage 35).
    pub kills: u32,
    /// The last of them (at most [`RECENT_KILLS`], oldest first): the
    /// last one is kill number `kills`.
    pub recent_kills: Vec<KillSeen>,
}

/// The DLL keeps this many of its last kills for the recorder.
pub const RECENT_KILLS: usize = 64;

/// A normal enemy killed, as the DLL saw it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KillSeen {
    /// Its `NpcParam` row.
    pub npc_param: i32,
    /// Its model (`c4300` is 4300).
    pub model: u32,
    /// The row's `NpcName` text id, if it has one.
    pub name_id: Option<i32>,
    /// That name in the game's language, once the game's texts were read.
    pub name: Option<String>,
    /// Counted by the radius rule: the game named no killer and the enemy
    /// died near the player ([`crate::kills::Rule::Near`]); `false`: the
    /// game names the player or their summon as the killer (stage 38).
    #[serde(default)]
    pub near: bool,
}

/// The name of the enemies the game gives no name.
pub const UNKNOWN_ENEMY: &str = "Unknown enemy";
/// The kill groups the overview lists at most (the most killed first).
pub const MAX_KILL_GROUPS: usize = 500;

// --- what is stored ----------------------------------------------------------------

/// A place on a map, as the page's coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub map: Option<MapName>,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub region: Option<String>,
}

/// One thing that happened (`events.jsonl`, `/api/logbook/events`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub t: u64,
    pub kind: String,
    pub what: Option<String>,
    pub id: Option<String>,
    pub map: Option<MapName>,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub region: Option<String>,
    /// `death`: what killed, when the game tells (a boss's health bar).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// `waypoint`, `route`: the route's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// `level`: the new level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    /// `quest`: the questline's name and the step's number (from 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    /// `travel`: where from (the event's own place is where to).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Spot>,
}

impl Event {
    fn new(t: u64, kind: &str, at: &Spot) -> Event {
        Event {
            t,
            kind: kind.into(),
            what: None,
            id: None,
            map: at.map,
            x: at.x,
            y: at.y,
            region: at.region.clone(),
            by: None,
            route: None,
            level: None,
            quest: None,
            step: None,
            from: None,
        }
    }

    fn what(mut self, what: impl Into<String>) -> Event {
        self.what = Some(what.into());
        self
    }

    fn id(mut self, id: impl Into<String>) -> Event {
        self.id = Some(id.into());
        self
    }
}

/// The kinds of event, as the page filters them.
pub const KINDS: [&str; 13] = [
    "death", "pickup", "boss", "grace", "waypoint", "route", "map", "dungeon", "travel", "level",
    "quest", "door", "lift",
];

/// What is shown and recorded (`settings.json`, per character).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub record: bool,
    pub trail: bool,
    pub journey: bool,
    /// Normal enemy kills counted (the DLL watches the characters around
    /// the player only then; stage 35).
    #[serde(default = "yes")]
    pub kills: bool,
    /// Harmless animals (the name table's critters: birds, sheep, ...)
    /// counted, apart from the enemies (stage 37).
    #[serde(default = "yes")]
    pub critters: bool,
    /// The walk record: height, doors and lifts, and the ways shown.
    #[serde(default = "yes")]
    pub walk: bool,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            record: true,
            trail: true,
            journey: true,
            kills: true,
            critters: true,
            walk: true,
        }
    }
}

/// A change of the settings: what is left out stays.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsChange {
    pub record: Option<bool>,
    pub trail: Option<bool>,
    pub journey: Option<bool>,
    pub kills: Option<bool>,
    pub critters: Option<bool>,
    pub walk: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct RegionCount {
    seen_ms: u64,
    deaths: u32,
    #[serde(default)]
    kills: u32,
}

/// The kills of one `NpcParam` row, as stored: the overview groups the
/// rows by name ([`crate::kills::enemy_name`]) when it is asked, so a
/// better name later regroups the counts without losing them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct ParamKills {
    model: u32,
    name_id: Option<i32>,
    /// The game's name of `name_id`, once read.
    name: Option<String>,
    count: u32,
    /// Those of `count` counted by the radius rule (no killer named).
    #[serde(default)]
    near: u32,
    /// Kills by region (those with a region).
    regions: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct BossCount {
    name: Option<String>,
    tries: u32,
    deaths: u32,
    defeated_unix_ms: Option<u64>,
    last_unix_ms: u64,
}

/// The character as last read, for the overview between readings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct LastRead {
    level: Option<u32>,
    attributes: Option<Attributes>,
    runes_held: Option<u32>,
    ng_cycle: Option<u32>,
    play_ms: Option<u64>,
    equipment: Option<Equipment>,
    #[serde(default)]
    equipment_names: Option<BTreeMap<String, String>>,
    #[serde(default)]
    equipment_icons: Option<BTreeMap<String, u32>>,
}

/// `totals.json`: counted as it goes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Totals {
    format: u32,
    since_unix_ms: u64,
    /// Time the mod saw the character in the world.
    seen_ms: u64,
    walked_m: f64,
    ridden_m: f64,
    deaths: u32,
    regions: BTreeMap<String, RegionCount>,
    bosses: BTreeMap<String, BossCount>,
    level: Vec<(u64, u32)>,
    /// Deaths by the hour they happened in (the hour's start), with every
    /// hour the character was seen in.
    deaths_hours: BTreeMap<u64, u32>,
    /// Quest steps seen done (`<line>:<step>`), so each is told once.
    steps: BTreeSet<String>,
    last: LastRead,
    /// Normal enemies killed (stage 35), and by kind.
    #[serde(default)]
    kills: u32,
    /// Those of `kills` counted by the radius rule (stage 38).
    #[serde(default)]
    kills_near: u32,
    #[serde(default)]
    kill_params: BTreeMap<i32, ParamKills>,
}

impl Totals {
    fn new(now: u64) -> Totals {
        Totals {
            format: FORMAT,
            since_unix_ms: now,
            ..Default::default()
        }
    }
}

/// The routes as the logbook follows them: names, and the waypoints
/// reached (route id, waypoint id, when).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RouteMarks {
    pub routes: Vec<(String, String)>,
    pub reached: Vec<(String, u32, u64, String)>,
}

impl RouteMarks {
    /// From the store's routes.
    pub fn from_routes(routes: &[crate::store::Route]) -> RouteMarks {
        let mut m = RouteMarks::default();
        for r in routes {
            // A route made for a death waypoint is not one the player made.
            if !r.for_death {
                m.routes.push((r.id.clone(), r.name.clone()));
            }
            for d in &r.progress {
                if d.state == crate::store::DoneState::Reached {
                    let name = r
                        .waypoints
                        .iter()
                        .find(|w| w.id == d.waypoint)
                        .map(|w| w.name.clone())
                        .unwrap_or_default();
                    m.reached.push((r.id.clone(), d.waypoint, d.unix_ms, name));
                }
            }
        }
        m
    }
}

/// One reading for the recorder.
pub struct Reading<'a> {
    pub position: &'a Position,
    pub live: Option<&'a Live>,
    /// The set flags (sorted), once the game was read.
    pub flags: Option<&'a Arc<Vec<u32>>>,
    /// The routes, when they changed since the last reading.
    pub routes: Option<&'a RouteMarks>,
}

// --- the views ----------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CharacterView {
    pub key: String,
    pub name: String,
    pub level: Option<u32>,
    pub attributes: Option<Attributes>,
    pub runes_held: Option<u32>,
    pub ng_cycle: Option<u32>,
    pub equipment: Option<Equipment>,
    /// The names the game shows for the equipped ids (id as text), when
    /// the game's texts were read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment_names: Option<BTreeMap<String, String>>,
    /// The equipped ids' icons (`iconId`, id as text; for
    /// `/api/icon?id=`), when the game's params were read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment_icons: Option<BTreeMap<String, u32>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ExploredPct {
    pub overworld: Option<f32>,
    pub underground: Option<f32>,
    pub dlc: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TotalsView {
    pub play_seconds: u64,
    pub walked_m: f64,
    pub ridden_m: f64,
    pub deaths: u32,
    /// Normal enemies killed (bosses and critters not).
    pub kills: u32,
    /// Those of `kills` the game named no killer for, counted because
    /// they died near the player.
    pub kills_near: u32,
    /// Harmless animals killed (the name table's critters; stage 37).
    pub critters: u32,
    pub bosses_defeated: Option<u32>,
    pub graces_lit: Option<u32>,
    pub items_picked: Option<u32>,
    pub quests_done: Option<u32>,
    pub explored_pct: ExploredPct,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RegionView {
    pub region: String,
    pub play_seconds: u64,
    pub deaths: u32,
    /// Normal enemies killed there (critters not).
    pub kills: u32,
    /// Harmless animals killed there.
    pub critters: u32,
    pub items_picked: u32,
    pub bosses_defeated: u32,
    pub graces_lit: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BossView {
    pub boss: String,
    pub name: Option<String>,
    /// Deaths at it plus the win; `null` for a boss defeated before the
    /// logbook saw the character.
    pub tries: Option<u32>,
    pub defeated_unix_ms: Option<u64>,
    pub deaths_to_it: Option<u32>,
}

/// One kind of enemy killed (`kills[]` of the overview).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct KillView {
    /// The game's name, or `Unknown enemy`.
    pub name: String,
    /// The `NpcName` text id; `null` for an enemy the game gives no name.
    pub npc_name_id: Option<i32>,
    /// The model (`c4300`) when all rows counted here share one.
    pub model: Option<String>,
    /// The `NpcParam` rows counted here.
    pub npc_param_ids: Vec<i32>,
    pub count: u32,
    /// Those of `count` counted by the radius rule (no killer named).
    pub near: u32,
    pub regions: BTreeMap<String, u32>,
    /// A harmless animal (the name table's critters; stage 37).
    pub critter: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Series {
    pub level: Vec<(u64, u32)>,
    pub deaths_per_hour: Vec<(u64, u32)>,
}

/// `GET /api/logbook`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Overview {
    pub format: u32,
    /// `null` until a character was loaded.
    pub character: Option<CharacterView>,
    pub since_unix_ms: Option<u64>,
    pub totals: Option<TotalsView>,
    pub regions: Vec<RegionView>,
    pub bosses: Vec<BossView>,
    /// Normal enemies killed, by kind, the most killed first.
    pub kills: Vec<KillView>,
    pub series: Series,
    pub settings: Settings,
    /// How many events the journey holds and the time of the newest, so a
    /// page that has them all need not ask again.
    pub events_count: usize,
    pub events_newest: Option<u64>,
    /// A file that could not be read or written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// How urgent a change of the overview is for the pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    #[default]
    None,
    /// Only play time, metres or the trail: told every 10 s.
    Slow,
    /// Anything else: told at once (at most once a second).
    Now,
}

/// `GET /api/logbook/events`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EventsPage {
    pub events: Vec<Event>,
    pub more: bool,
}

/// `GET /api/logbook/trail`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TrailView {
    pub map: MapName,
    pub pieces: Pieces,
}

// --- the recorder ----------------------------------------------------------------

/// Where the player was at a reading.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Anchor {
    t: u64,
    map: MapName,
    x: f32,
    y: f32,
    h: Option<f32>,
    inside: bool,
}

/// The last trail point and the last live point read.
#[derive(Clone, Copy, Debug)]
struct TrailAt {
    t: u64,
    map: MapName,
    x: f32,
    y: f32,
}

/// One character's logbook while it is in the game.
struct Book {
    who: Character,
    dir: Option<PathBuf>,
    settings: Settings,
    totals: Totals,
    events: Vec<Event>,
    trail: BTreeMap<MapName, Pieces>,
    /// Trail records not written yet: map, point (`None`: a new piece).
    trail_pending: Vec<(MapName, Option<TrailPoint>)>,
    walk: walk::Walk,
    /// The heights of the last seconds, and a lift beside the player that
    /// moved: it was ridden when they went up or down with it.
    heights: std::collections::VecDeque<(u64, f32)>,
    lift: Option<(u64, u32)>,
    dirty: bool,
    saved_at: u64,
    problem: Option<String>,
    /// Files that are there but could not be read (their names): never
    /// written over, read again at each save (every 10 s).
    held: BTreeSet<String>,
    /// For the log, at the switch.
    notes: Vec<String>,
    // What the readings were, for the next one.
    last_t: Option<u64>,
    anchor: Option<Anchor>,
    trail_last: Option<TrailAt>,
    live_last: Option<TrailAt>,
    /// A trail piece must start anew (a load, a warp).
    trail_break: bool,
    /// Where the player was before a load screen, a warp or another map,
    /// and whether a load screen or a warp came since (only then can it
    /// be a travel: a lift is none).
    away: Option<(Spot, Anchor, bool)>,
    /// The last dungeon entered and when: going out and in again soon is
    /// told once.
    dungeon_told: Option<(String, u64)>,
    /// When the player last died: a load soon after is a respawn.
    died_at: Option<u64>,
    loading: bool,
    spot: Spot,
    map: Option<MapName>,
    dungeon: Option<String>,
    flags: Option<Arc<Vec<u32>>>,
    /// The flags at the switch and when it was: the baseline waits for
    /// the new character's.
    flags_wait: Option<(Option<Arc<Vec<u32>>>, u64)>,
    routes: Option<RouteMarks>,
    deaths_seen: Option<u32>,
    kills_seen: Option<u32>,
    level_seen: Option<u32>,
    /// Region cache: map, cell and region.
    /// The names of Leyndell put right ([`city`]).
    city: city::Check,
    region_cache: Option<(MapName, i32, i32, bool, bool, Option<String>)>,
}

/// The logbook of the character in the game: readings in, events,
/// totals and trail out, kept in the data folder.
#[derive(Default)]
pub struct Recorder {
    dir: Option<PathBuf>,
    pub catalog: Catalog,
    book: Option<Book>,
    log: Vec<String>,
}

/// Rounded to a tenth (positions, metres).
fn tenth(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

impl Recorder {
    /// A recorder that keeps its files in `data_dir/logbook/`.
    pub fn new(data_dir: Option<&Path>) -> Recorder {
        Recorder {
            dir: data_dir.map(|d| d.join(DIR)),
            ..Default::default()
        }
    }

    /// What it wants written to the log since the last call.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    pub fn character(&self) -> Option<&Character> {
        self.book.as_ref().map(|b| &b.who)
    }

    /// The time of the last position read in the world.
    #[cfg(test)]
    pub(crate) fn last_read(&self) -> Option<u64> {
        self.book.as_ref().and_then(|b| b.last_t)
    }

    /// Whether the character in the game is recorded (the DLL reads its
    /// stats only then); true before a character is known.
    pub fn recording(&self) -> bool {
        self.book.as_ref().is_none_or(|b| b.settings.record)
    }

    /// Follows the character in the game: saves the last one's logbook
    /// and reads this one's. Nothing when it is the same.
    pub fn switch(&mut self, who: &Character, now: u64) {
        if self.book.as_ref().is_some_and(|b| &b.who == who) {
            return;
        }
        let flags_then = self.book.as_ref().and_then(|b| b.flags.clone());
        self.flush(now, true);
        let book = Book::open(self.dir.as_deref(), who, now, flags_then);
        self.log.push(format!(
            "logbook: character {} ({} events, since {})",
            who.key,
            book.events.len(),
            book.totals.since_unix_ms
        ));
        if let Some(p) = &book.problem {
            self.log.push(format!("logbook: {p}"));
        }
        let mut book = book;
        for n in book.notes.drain(..) {
            self.log.push(format!("logbook: {}: {n}", who.key));
        }
        self.book = Some(book);
    }

    /// One reading: how the overview changed.
    pub fn step(&mut self, r: &Reading) -> Change {
        let Some(book) = self.book.as_mut() else {
            return Change::None;
        };
        let changed = book.step(r, &self.catalog, &mut self.log);
        self.flush(r.position.unix_ms, false);
        changed
    }

    /// Writes the trail and the totals: every 10 s while they change, or
    /// now with `force`.
    pub fn flush(&mut self, now: u64, force: bool) {
        if let Some(b) = self.book.as_mut()
            && (force || now.saturating_sub(b.saved_at) >= 10_000)
        {
            b.save(now);
        }
    }

    pub fn settings(&self) -> Settings {
        self.book.as_ref().map(|b| b.settings).unwrap_or_default()
    }

    /// Changes the character's settings and saves them.
    pub fn set_settings(&mut self, change: SettingsChange) -> Result<Settings, String> {
        let b = self.book.as_mut().ok_or("no character loaded yet")?;
        if let Some(dir) = b.dir.clone().filter(|_| b.held.contains("settings.json")) {
            b.retry_held(&dir);
            if b.held.contains("settings.json") {
                return Err(b.problem.clone().unwrap_or_default());
            }
        }
        let mut s = b.settings;
        s.record = change.record.unwrap_or(s.record);
        s.trail = change.trail.unwrap_or(s.trail);
        s.journey = change.journey.unwrap_or(s.journey);
        s.kills = change.kills.unwrap_or(s.kills);
        s.critters = change.critters.unwrap_or(s.critters);
        s.walk = change.walk.unwrap_or(s.walk);
        if let Some(dir) = &b.dir {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let text = serde_json::to_vec_pretty(&s).map_err(|e| e.to_string())?;
            crate::store::write_atomic(&dir.join("settings.json"), &text)
                .map_err(|e| format!("settings.json: {e}"))?;
        }
        if s.record != b.settings.record {
            // From here on (or no longer): no walk across the pause.
            b.anchor = None;
            b.trail_break = true;
            b.away = None;
        }
        if !(s.record && s.walk) {
            b.walk.end();
        }
        b.settings = s;
        Ok(s)
    }

    /// Forgets the trail, the journey or all of the character's logbook.
    pub fn forget(&mut self, what: &str, now: u64) -> Result<(), String> {
        if !matches!(what, "trail" | "journey" | "all") {
            return Err(format!("nothing called {what:?} to forget"));
        }
        let b = self.book.as_mut().ok_or("no character loaded yet")?;
        let remove = |dir: &Option<PathBuf>, name: &str| -> Result<(), String> {
            let Some(dir) = dir else { return Ok(()) };
            match std::fs::remove_file(dir.join(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{name}: {e}")),
                _ => Ok(()),
            }
        };
        if matches!(what, "trail" | "all") {
            for m in MapName::ALL {
                remove(&b.dir, &format!("trail-{}.bin", m.as_str()))?;
                b.held.remove(&format!("trail-{}.bin", m.as_str()));
                remove(&b.dir, &walk::file(m))?;
            }
            remove(&b.dir, walk::WAYS)?;
            b.walk.forget();
            b.trail.clear();
            b.trail_pending.clear();
            b.trail_last = None;
            b.trail_break = true;
        }
        if matches!(what, "journey" | "all") {
            remove(&b.dir, "events.jsonl")?;
            remove(&b.dir, city::OLD_EVENTS)?;
            b.held.remove("events.jsonl");
            b.events.clear();
        }
        if what == "all" {
            let last = std::mem::take(&mut b.totals.last);
            let steps = std::mem::take(&mut b.totals.steps);
            b.totals = Totals::new(now);
            b.totals.last = last;
            // The steps done stay known: they are the save's, not news.
            b.totals.steps = steps;
            // Asked for: the held totals may be written over now.
            b.held.remove("totals.json");
            b.anchor = None;
            b.away = None;
            b.dirty = true;
            b.save(now);
        }
        self.log
            .push(format!("logbook: forgot the {what} of {}", b.who.key));
        Ok(())
    }

    /// The overview. `explored`: each map's explored share in percent,
    /// where known.
    pub fn overview(&self, live: Option<&Live>, explored: &BTreeMap<MapName, f32>) -> Overview {
        let Some(b) = self.book.as_ref() else {
            return Overview {
                format: FORMAT,
                character: None,
                since_unix_ms: None,
                totals: None,
                regions: Vec::new(),
                bosses: Vec::new(),
                kills: Vec::new(),
                series: Series::default(),
                settings: Settings::default(),
                events_count: 0,
                events_newest: None,
                problem: None,
            };
        };
        b.overview(&self.catalog, live, explored)
    }

    /// The events of the kinds given (all when empty), newest first,
    /// older than `from` (exclusive), at most `limit`, and on to the end of
    /// the last moment reached: the next part asks for older ones than
    /// that, so events of the same moment must not be split.
    pub fn events(&self, kinds: &[&str], from: Option<u64>, limit: usize) -> EventsPage {
        let limit = limit.clamp(1, MAX_PAGE);
        let Some(b) = self.book.as_ref() else {
            return EventsPage {
                events: Vec::new(),
                more: false,
            };
        };
        let mut it = b
            .events
            .iter()
            .rev()
            .filter(|e| from.is_none_or(|f| e.t < f))
            .filter(|e| kinds.is_empty() || kinds.contains(&e.kind.as_str()))
            .peekable();
        let mut events: Vec<Event> = it.by_ref().take(limit).cloned().collect();
        if let Some(t) = events.last().map(|e| e.t) {
            while let Some(e) = it.next_if(|e| e.t == t) {
                events.push(e.clone());
            }
        }
        EventsPage {
            more: it.peek().is_some(),
            events,
        }
    }

    /// The trail on one map since `since` (all without).
    pub fn trail(&self, map: MapName, since: Option<u64>) -> TrailView {
        let pieces = self
            .book
            .as_ref()
            .and_then(|b| b.trail.get(&map))
            .map(|ps| {
                ps.iter()
                    .map(|p| {
                        p.iter()
                            .filter(|q| since.is_none_or(|s| q.0 >= s))
                            .copied()
                            .collect::<Vec<_>>()
                    })
                    .filter(|p| !p.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        TrailView { map, pieces }
    }
}

/// What opened or moved beside the player ([`Recorder::gate`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateSeen {
    /// What it was, as the line of the timeline has it ("a door").
    Opened(&'static str),
    /// A lift went to its other stop.
    Moved,
}

impl Recorder {
    /// Whether the walk record is kept.
    pub fn walking(&self) -> bool {
        (self.book.as_ref()).is_some_and(|b| b.settings.record && b.settings.walk)
    }

    /// A gate opened or a lift moved beside the player.
    pub fn gate(&mut self, id: u32, seen: GateSeen, now: u64) {
        let Some(b) = self
            .book
            .as_mut()
            .filter(|b| b.settings.record && b.settings.walk)
        else {
            return;
        };
        match seen {
            GateSeen::Opened(what) => {
                let e = Event::new(now, "door", &b.spot)
                    .what(what)
                    .id(id.to_string());
                b.push(e);
            }
            GateSeen::Moved => b.lift = Some((now, id)),
        }
    }

    /// A line for the ways file: a way shown, or the gates' flags.
    pub fn way(&mut self, line: &serde_json::Value) {
        if let Some(b) = self
            .book
            .as_mut()
            .filter(|b| b.settings.record && b.settings.walk)
        {
            b.walk.line(line);
        }
    }

    fn walk_bytes(&mut self, name: &str) -> Vec<u8> {
        let Some(b) = self.book.as_mut() else {
            return Vec::new();
        };
        b.save(b.saved_at);
        (b.dir.as_ref())
            .and_then(|d| std::fs::read(d.join(name)).ok())
            .unwrap_or_default()
    }

    /// The walk on one map since `since`, with the height.
    pub fn walk(&mut self, map: MapName, since: u64) -> Vec<Vec<walk::WalkPoint>> {
        walk::read(&self.walk_bytes(&walk::file(map)), since)
    }

    /// The ways shown and the gates' flags since `since`.
    pub fn ways(&mut self, since: u64) -> Vec<serde_json::Value> {
        walk::read_lines(&self.walk_bytes(walk::WAYS), since)
    }

    /// The walk record since `since` as one text to hand on. It says no
    /// name and no time of day: the times count from its start.
    pub fn record(&mut self, since: u64, version: &str) -> Option<String> {
        use serde_json::{Value, json};
        let mut maps: Vec<_> = MapName::ALL.map(|m| (m, self.walk(m, since))).into();
        maps.retain(|m| !m.1.is_empty());
        let start = maps.iter().flat_map(|m| &m.1).map(|p| p[0].t).min()?;
        let rel = |t: u64| t.saturating_sub(start) as f64 / 1000.;
        let round = |v: f32| (f64::from(v) * 10.).round() / 10.;
        let walk: serde_json::Map<String, Value> = (maps.iter())
            .map(|(m, pieces)| {
                let point = |p: &walk::WalkPoint| {
                    let [x, y, h] = p.at.map(round);
                    json!([(rel(p.t) * 10.).round() / 10., x, y, h, p.marks])
                };
                let all = pieces
                    .iter()
                    .map(|p| p.iter().map(point).collect::<Vec<_>>());
                (m.as_str().to_string(), json!(all.collect::<Vec<_>>()))
            })
            .collect();
        let mut ways = self.ways(start);
        for w in &mut ways {
            w["t"] = json!(rel(w["t"].as_u64().unwrap_or(start)));
        }
        const TOLD: [&str; 7] = ["death", "pickup", "boss", "grace", "travel", "door", "lift"];
        let events = (self.book.as_ref()?.events.iter())
            .filter(|e| e.t >= start && TOLD.contains(&e.kind.as_str()))
            .map(|e| json!([rel(e.t), e.kind, e.id, e.map, e.x, e.y]));
        // A line each for the walk's maps, the events and the ways.
        let lines = |v: Vec<String>| v.join(",\n");
        Some(format!(
            "{{\"walk_record\":1,\"version\":{},\n\"walk\":{{\n{}\n}},\n\"events\":[\n{}\n],\n\"ways\":[\n{}\n]}}\n",
            json!(version),
            lines(
                walk.iter()
                    .map(|(k, v)| format!("{}:{v}", json!(k)))
                    .collect()
            ),
            lines(events.map(|e| e.to_string()).collect()),
            lines(ways.iter().map(Value::to_string).collect()),
        ))
    }
}

/// A lift was ridden when the player went this far up or down...
const LIFT_M: f32 = 3.0;
/// ... within this time before or after it moved.
const LIFT_MS: u64 = 20_000;

impl Book {
    /// The walk record's reading: the place with its height, and whether the
    /// lift that moved took the player along.
    fn walk_step(&mut self, p: &Position, mounted: bool) -> bool {
        let here = (p.walking()).filter(|_| p.status == Status::Tracking && !p.settling);
        let (Some(w), Some(g), true) =
            (here, &p.global, self.settings.record && self.settings.walk)
        else {
            if p.status == Status::NoPlayer || !self.settings.record || !self.settings.walk {
                self.walk.end();
                self.heights.clear();
                self.lift = None;
            }
            return false;
        };
        let inside = p.inside.is_some() && !p.map.is_some_and(|m| m.live);
        let marks = if mounted { walk::MOUNTED } else { 0 } | if inside { walk::INSIDE } else { 0 };
        let t = p.unix_ms;
        let at = [w.x, w.y, g.y];
        self.walk.add(w.name, walk::WalkPoint { t, at, marks });
        if self
            .heights
            .back()
            .is_none_or(|b| t.saturating_sub(b.0) >= 500)
        {
            self.heights.push_back((t, g.y));
        }
        while (self.heights.front()).is_some_and(|f| t.saturating_sub(f.0) > LIFT_MS) {
            self.heights.pop_front();
        }
        let Some((at, id)) = self.lift else {
            return false;
        };
        if t.saturating_sub(at) > LIFT_MS {
            self.lift = None;
            return false;
        }
        // Told once the ride is over: no change of height for two seconds.
        let still = |&(_, h): &(u64, f32)| (h - g.y).abs() < 0.2;
        if !self.heights.iter().rev().take(4).all(still) {
            return false;
        }
        let Some(from) = (self.heights.iter()).max_by(|a, b| {
            let d = |h: &(u64, f32)| (h.1 - g.y).abs();
            d(a).total_cmp(&d(b))
        }) else {
            return false;
        };
        let up = g.y - from.1;
        if up.abs() < LIFT_M {
            return false;
        }
        self.lift = None;
        let e = Event::new(t, "lift", &self.spot)
            .what(if up > 0. { "up" } else { "down" })
            .id(id.to_string());
        self.push(e);
        true
    }

    fn open(
        root: Option<&Path>,
        who: &Character,
        now: u64,
        flags_then: Option<Arc<Vec<u32>>>,
    ) -> Book {
        let dir = root.map(|r| r.join(&who.key));
        let mut book = Book {
            who: who.clone(),
            dir: dir.clone(),
            settings: Settings::default(),
            totals: Totals::new(now),
            events: Vec::new(),
            trail: BTreeMap::new(),
            trail_pending: Vec::new(),
            walk: Default::default(),
            heights: Default::default(),
            lift: None,
            dirty: false,
            saved_at: now,
            problem: None,
            held: BTreeSet::new(),
            notes: Vec::new(),
            last_t: None,
            anchor: None,
            trail_last: None,
            live_last: None,
            trail_break: true,
            away: None,
            dungeon_told: None,
            died_at: None,
            loading: false,
            spot: Spot {
                map: None,
                x: None,
                y: None,
                region: None,
            },
            map: None,
            dungeon: None,
            flags: None,
            flags_wait: Some((flags_then, now)),
            routes: None,
            deaths_seen: None,
            kills_seen: None,
            level_seen: None,
            city: city::Check::default(),
            region_cache: None,
        };
        if let Some(dir) = &dir {
            let mut names = vec!["totals.json".to_string(), "settings.json".into()];
            names.push("events.jsonl".into());
            names.extend(MapName::ALL.map(|m| format!("trail-{}.bin", m.as_str())));
            let mut why = None;
            for name in names {
                match crate::kept::read_kept(&dir.join(&name)) {
                    Kept::Missing => {}
                    Kept::Read(b) => book.take(dir, &name, &b),
                    Kept::Held(e) => {
                        why.get_or_insert(e);
                        book.held.insert(name);
                    }
                }
            }
            if let Some(why) = why {
                book.problem = Some(book.held_sentence(&why));
            }
        }
        book.dirty = book.totals.since_unix_ms == now;
        book
    }

    /// The page's sentence for the held files.
    fn held_sentence(&self, why: &str) -> String {
        let names: Vec<&str> = self.held.iter().map(String::as_str).collect();
        crate::kept::held_sentence(
            &format!("logbook/{}/{}", self.who.key, names.join(", ")),
            why,
        )
    }

    /// Takes the file `name` of the character's folder `dir`, read as
    /// `bytes`.
    fn take(&mut self, dir: &Path, name: &str, bytes: &[u8]) {
        match name {
            "totals.json" => match serde_json::from_slice::<Totals>(bytes) {
                Ok(t) => self.totals = t,
                Err(e) => {
                    let aside = dir.join("totals.json.unreadable");
                    let _ = std::fs::rename(dir.join("totals.json"), &aside);
                    self.problem = Some(format!(
                        "totals.json was unreadable ({e}); set aside, the totals start again"
                    ));
                }
            },
            "settings.json" => {
                if let Ok(s) = serde_json::from_slice(bytes) {
                    self.settings = s;
                }
            }
            "events.jsonl" => {
                // A line cut in the middle of a letter (a crash while it
                // was written) costs that line, not the timeline.
                self.events = String::from_utf8_lossy(bytes)
                    .lines()
                    .filter_map(|l| serde_json::from_str::<Event>(l).ok())
                    .collect();
                self.events.sort_by_key(|e| e.t);
            }
            _ => {
                if let Some(m) = MapName::ALL
                    .into_iter()
                    .find(|m| name == format!("trail-{}.bin", m.as_str()))
                {
                    if !(bytes.len() as u64).is_multiple_of(TRAIL_RECORD) {
                        // Where the half point is cannot be told: at the
                        // end (cut back at the next save, nothing lost) or,
                        // from a release before the cut, further up (the
                        // points after it show wrong lines). Not guessed.
                        self.notes.push(format!(
                            "{name} ends in half a point ({} bytes over): it is cut back to \
                             whole points at the next save; should the trail show wrong \
                             lines, Forget the trail clears it",
                            bytes.len() as u64 % TRAIL_RECORD
                        ));
                    }
                    let pieces = read_trail(bytes);
                    if pieces.is_empty() {
                        self.trail.remove(&m);
                    } else {
                        self.trail.insert(m, pieces);
                    }
                }
            }
        }
    }

    /// Reads the held files again; one that can be read is taken. The
    /// appended files (events, trail) hold what came meanwhile as well; the
    /// totals and settings of the file replace the ones counted meanwhile.
    fn retry_held(&mut self, dir: &Path) {
        let mut why = None;
        for name in std::mem::take(&mut self.held) {
            match crate::kept::read_once(&dir.join(&name)) {
                Kept::Missing => {}
                Kept::Read(b) => self.take(dir, &name, &b),
                Kept::Held(e) => {
                    why.get_or_insert(e);
                    self.held.insert(name);
                }
            }
        }
        let held = why.map(|w| self.held_sentence(&w));
        if self
            .problem
            .as_deref()
            .is_some_and(|p| p.contains("nothing is saved over it"))
        {
            self.problem = held;
        }
    }

    fn step(&mut self, r: &Reading, cat: &Catalog, log: &mut Vec<String>) -> Change {
        let p = &*r.position.for_records();
        let t = p.unix_ms;
        let record = self.settings.record;
        let mut changed = false;
        // Only play time or metres changed: no hurry to tell the pages.
        let mut slow = false;
        let in_world = matches!(p.status, Status::Tracking | Status::Unmapped);
        // Where the player is, for the events.
        let walking = p.walking().filter(|_| p.status == Status::Tracking);
        let dungeon = small_dungeon(p).or_else(|| legacy_dungeon(p, cat));
        if p.map.is_some() || walking.is_some() {
            let region = self.region_of(p, cat);
            let m = p.map;
            self.spot = Spot {
                map: m.map(|m| m.name),
                x: m.map(|m| tenth(m.x)),
                y: m.map(|m| tenth(m.y)),
                region,
            };
        }
        // Time in the world, by region and by hour.
        if let Some(last) = self.last_t
            && in_world
            && record
        {
            let dt = t.saturating_sub(last);
            if dt <= MAX_GAP_MS {
                self.totals.seen_ms += dt;
                if let Some(region) = &self.spot.region {
                    self.totals
                        .regions
                        .entry(region.clone())
                        .or_default()
                        .seen_ms += dt;
                }
                self.totals
                    .deaths_hours
                    .entry(t / HOUR_MS * HOUR_MS)
                    .or_insert(0);
                self.dirty = true;
                slow = true;
            }
        }
        self.last_t = in_world.then_some(t);
        if p.status == Status::NoPlayer {
            self.loading = true;
        }

        // The DLL's readings: level, deaths.
        let live = r.live;
        if let Some(l) = live {
            let read = LastRead {
                level: l.level,
                attributes: l.attributes,
                runes_held: l.runes_held,
                ng_cycle: l.ng_cycle,
                play_ms: l.play_ms,
                equipment: l.equipment.clone(),
                equipment_names: l.equipment_names.clone(),
                equipment_icons: l.equipment_icons.clone(),
            };
            if read != self.totals.last && read.level.is_some() {
                // The play time moves with every reading.
                let same = LastRead {
                    play_ms: self.totals.last.play_ms,
                    ..read.clone()
                } == self.totals.last;
                self.totals.last = read;
                self.dirty = true;
                if same {
                    slow = true;
                } else {
                    changed = true;
                }
            }
            if let Some(level) = l.level.filter(|_| record) {
                match self.level_seen {
                    Some(old) if level > old => {
                        let e = Event {
                            level: Some(level),
                            ..Event::new(t, "level", &self.spot)
                        }
                        .what(format!("Level {level}"));
                        self.push(e);
                        self.totals.level.push((t, level));
                        changed = true;
                    }
                    None if self.totals.level.last().is_none_or(|&(_, v)| v != level) => {
                        self.totals.level.push((t, level));
                        self.dirty = true;
                    }
                    _ => {}
                }
                if self.totals.level.len() > MAX_SERIES {
                    // Every other old point goes; the newest stay.
                    let keep: Vec<_> = self
                        .totals
                        .level
                        .iter()
                        .copied()
                        .enumerate()
                        .filter(|(i, _)| {
                            i % 2 == 0 || *i + MAX_SERIES / 2 >= self.totals.level.len()
                        })
                        .map(|(_, v)| v)
                        .collect();
                    self.totals.level = keep;
                }
            }
            if l.level.is_some() {
                self.level_seen = l.level;
            }
            match self.deaths_seen {
                Some(n) if l.deaths > n && record => {
                    for _ in n..l.deaths {
                        self.death(
                            t,
                            l.death_boss,
                            walking.map(|w| [w.x, w.y]),
                            p.inside.is_some(),
                            cat,
                        );
                    }
                    changed = true;
                }
                _ => {}
            }
            self.deaths_seen = Some(l.deaths);
            let critters = self.settings.critters;
            changed |= self.kills_step(l, record && self.settings.kills, critters, cat, log);
        }

        // Movement: the way on foot and on Torrent, the trail, travels.
        if record {
            changed |= self.movement(p, walking, live.is_some_and(|l| l.mounted), cat, &mut slow);
        } else {
            self.anchor = None;
            self.away = None;
            self.trail_break = true;
        }

        changed |= self.walk_step(p, live.is_some_and(|l| l.mounted));

        // Another map, another dungeon.
        if let Some(w) = walking {
            if self.map.is_some_and(|m| m != w.name) && record {
                let e = Event::new(t, "map", &self.spot)
                    .what(map_title(w.name))
                    .id(w.name.as_str());
                self.push(e);
                changed = true;
            }
            self.map = Some(w.name);
            if dungeon != self.dungeon {
                let again = |d: &String| {
                    self.dungeon_told
                        .as_ref()
                        .is_some_and(|(o, at)| o == d && t.saturating_sub(*at) < DUNGEON_AGAIN_MS)
                };
                if let (Some(d), true) = (&dungeon, record)
                    && !again(d)
                {
                    let mut e = Event::new(t, "dungeon", &self.spot).id(d.clone());
                    e.what = cat.dungeon_names.get(d).cloned();
                    self.push(e);
                    changed = true;
                }
                if let Some(d) = &dungeon {
                    self.dungeon_told = Some((d.clone(), t));
                }
                self.dungeon = dungeon;
            }
        }

        // The flags: items, graces, bosses, quests.
        if let Some(flags) = r.flags {
            changed |= self.flags_step(flags, t, cat, log);
        }
        changed |= self.city_step(r, cat, log);
        if let Some(routes) = r.routes {
            changed |= self.routes_step(routes, t);
        }
        if changed {
            Change::Now
        } else if slow {
            Change::Slow
        } else {
            Change::None
        }
    }

    /// The region of a reading: a small dungeon's, else the nearest
    /// grace's on the map (cached per 64 m cell).
    fn region_of(&mut self, p: &Position, cat: &Catalog) -> Option<String> {
        if let Some(d) = small_dungeon(p)
            && let Some(r) = cat.dungeon_region(&d)
        {
            return Some(r);
        }
        let m = p.walking().or(p.map)?;
        let (cx, cy) = ((m.x / 64.0).floor() as i32, (m.y / 64.0).floor() as i32);
        let inside = p.inside.is_some();
        let ash = self.ash(p);
        if let Some((cm, x, y, i, a, r)) = &self.region_cache
            && *cm == m.name
            && *x == cx
            && *y == cy
            && *i == inside
            && *a == ash
        {
            return r.clone();
        }
        let r = cat.region_at(m.name, m.x, m.y, ash);
        self.region_cache = Some((m.name, cx, cy, inside, ash, r.clone()));
        r
    }

    /// Whether Leyndell stands as the Ashen Capital: by the block the
    /// player is in, elsewhere by the world's flag.
    fn ash(&self, p: &Position) -> bool {
        match BlockId::parse(&p.block) {
            Some(b) if b.area() == 11 => b.block() == 5,
            _ => (self.flags.as_ref()).is_some_and(|f| f.binary_search(&ASH_FLAG).is_ok()),
        }
    }

    /// The kills the DLL saw since the last reading: counted by kind and
    /// region (not bosses: they are logged as bosses; critters only while
    /// `critters` is on).
    fn kills_step(
        &mut self,
        l: &Live,
        count: bool,
        critters: bool,
        cat: &Catalog,
        log: &mut Vec<String>,
    ) -> bool {
        let Some(seen) = self.kills_seen.replace(l.kills) else {
            return false;
        };
        if l.kills <= seen || !count {
            return false;
        }
        let new = ((l.kills - seen) as usize).min(l.recent_kills.len());
        let mut changed = false;
        for k in &l.recent_kills[l.recent_kills.len() - new..] {
            if cat.boss_of_npc(k.npc_param).is_some() {
                log.push(format!(
                    "logbook: a kill of NpcParam {} not counted (a boss)",
                    k.npc_param
                ));
                continue;
            }
            let game = k.name.as_deref().filter(|_| k.name_id.is_some());
            if !critters
                && crate::kills::is_critter(game, k.model, k.npc_param, crate::kills::ENEMY_NAMES)
            {
                continue;
            }
            self.totals.kills += 1;
            self.totals.kills_near += u32::from(k.near);
            let g = self.totals.kill_params.entry(k.npc_param).or_default();
            g.count += 1;
            g.near += u32::from(k.near);
            g.model = k.model;
            g.name_id = k.name_id;
            if k.name.is_some() {
                g.name = k.name.clone();
            }
            if let Some(r) = &self.spot.region {
                *g.regions.entry(r.clone()).or_insert(0) += 1;
                self.totals.regions.entry(r.clone()).or_default().kills += 1;
            }
            self.dirty = true;
            changed = true;
        }
        changed
    }

    fn death(
        &mut self,
        t: u64,
        npc: Option<i32>,
        at: Option<[f32; 2]>,
        inside: bool,
        cat: &Catalog,
    ) {
        let flags = self.flags.clone();
        let defeated = |b: &catalog::PlaceInfo| {
            flags
                .as_ref()
                .is_some_and(|f| b.flags.iter().any(|x| f.binary_search(x).is_ok()))
        };
        // The boss whose health bar was shown, else one undefeated boss
        // the player died right beside. A boss inside a small dungeon
        // counts only deaths in there: outside, its place on the map is the
        // entrance, where invaders and the enemies at the mouth kill too.
        let by_bar = npc.and_then(|n| cat.boss_of_npc(n));
        let boss = by_bar.or_else(|| {
            let [x, y] = at?;
            let map = self.map?;
            cat.places
                .iter()
                .filter(|b| b.boss && b.map == map && !defeated(b))
                .filter_map(|b| {
                    let [bx, by] = match (inside, b.inner) {
                        (true, inner) => inner?,
                        (false, Some(_)) => return None,
                        (false, None) => [b.x, b.y],
                    };
                    Some((b, (bx - x).powi(2) + (by - y).powi(2)))
                })
                .filter(|(_, d)| *d <= ARENA_M * ARENA_M)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(b, _)| b)
        });
        self.totals.deaths += 1;
        *self
            .totals
            .deaths_hours
            .entry(t / HOUR_MS * HOUR_MS)
            .or_insert(0) += 1;
        if let Some(r) = &self.spot.region {
            self.totals.regions.entry(r.clone()).or_default().deaths += 1;
        }
        let mut e = Event::new(t, "death", &self.spot);
        if let Some(b) = boss {
            let c = self.totals.bosses.entry(b.id.clone()).or_default();
            c.name = b.name.clone();
            c.tries += 1;
            c.deaths += 1;
            c.last_unix_ms = t;
            if by_bar.is_some() {
                e.by = b.name.clone();
            }
            e.id = Some(b.id.clone());
        }
        self.died_at = Some(t);
        self.push(e);
    }

    fn movement(
        &mut self,
        p: &Position,
        walking: Option<crate::tracker::MapPoint>,
        mounted: bool,
        cat: &Catalog,
        slow: &mut bool,
    ) -> bool {
        let t = p.unix_ms;
        let mut changed = false;
        let Some(w) = walking else {
            // A load screen or no map: the walk breaks here; where the
            // player was is kept to see a travel.
            if let Some(a) = self.anchor.take() {
                self.away = Some((self.spot.clone(), a, false));
            }
            if p.status == Status::NoPlayer {
                self.trail_break = true;
                if let Some((_, _, loaded)) = self.away.as_mut() {
                    *loaded = true;
                }
            }
            return false;
        };
        let here = Anchor {
            t,
            map: w.name,
            x: w.x,
            y: w.y,
            h: p.global.as_ref().map(|g| g.y),
            inside: p.inside.is_some() && !p.map.is_some_and(|m| m.live),
        };
        match self.anchor {
            Some(a) if a.map == here.map && a.inside == here.inside => {
                let d = (here.x - a.x).hypot(here.y - a.y);
                let dt = t.saturating_sub(a.t);
                let speed = d / (dt.max(1) as f32 / 1000.0);
                if d > JUMP_M && speed > MAX_SPEED_MPS {
                    // A warp in the world (a teleport, a waygate).
                    self.away = Some((self.spot.clone(), a, true));
                    self.trail_break = true;
                    self.anchor = Some(here);
                    changed |= self.travel(here, self.ash(p), cat);
                } else if d >= MIN_STEP_M {
                    let fall = match (a.h, here.h) {
                        (Some(h0), Some(h1)) => h0 - h1 > 2.0 && h0 - h1 > 1.5 * d,
                        _ => false,
                    };
                    if dt <= MAX_GAP_MS && speed <= MAX_SPEED_MPS && !fall {
                        if mounted {
                            self.totals.ridden_m += f64::from(d);
                        } else {
                            self.totals.walked_m += f64::from(d);
                        }
                        self.dirty = true;
                        *slow = true;
                    }
                    self.anchor = Some(here);
                }
            }
            Some(a) => {
                // Another map or in or out of a dungeon: a lift, a door.
                self.away = Some((self.spot.clone(), a, false));
                self.anchor = Some(here);
                changed |= self.travel(here, self.ash(p), cat);
            }
            None => {
                self.anchor = Some(here);
                changed |= self.travel(here, self.ash(p), cat);
            }
        }
        self.loading = false;
        // The trail: live points on a map.
        if let Some(m) = p.map.filter(|m| m.live) {
            let jump = self
                .live_last
                .is_none_or(|l| l.map != m.name || (l.x - m.x).hypot(l.y - m.y) > JUMP_M);
            if jump {
                self.trail_break = true;
            }
            self.live_last = Some(TrailAt {
                t,
                map: m.name,
                x: m.x,
                y: m.y,
            });
            let add = self.trail_break
                || self.trail_last.is_none_or(|l| {
                    let d = (l.x - m.x).hypot(l.y - m.y);
                    d >= TRAIL_STEP_M || (t.saturating_sub(l.t) >= TRAIL_EVERY_MS && d >= 0.5)
                });
            if add {
                let pt = (t, tenth(m.x), tenth(m.y));
                let pieces = self.trail.entry(m.name).or_default();
                if self.trail_break || pieces.is_empty() {
                    pieces.push(Vec::new());
                    self.trail_pending.push((m.name, None));
                }
                if let Some(piece) = pieces.last_mut() {
                    piece.push(pt);
                }
                self.trail_pending.push((m.name, Some(pt)));
                self.trail_break = false;
                self.trail_last = Some(TrailAt {
                    t,
                    map: m.name,
                    x: m.x,
                    y: m.y,
                });
                *slow = true;
            }
        }
        changed
    }

    /// After a load screen or a warp: a travel when the player is far
    /// from where they were and did not die just before (that is a
    /// respawn). Another map without either (a lift) is no travel.
    fn travel(&mut self, here: Anchor, ash: bool, cat: &Catalog) -> bool {
        let Some((from, a, loaded)) = self.away.take() else {
            return false;
        };
        if !loaded {
            return false;
        }
        let died = self
            .died_at
            .take()
            .is_some_and(|d| here.t.saturating_sub(d) < RESPAWN_MS);
        let far = a.map != here.map || (a.x - here.x).hypot(a.y - here.y) > TRAVEL_M;
        if died || !far || a.inside != here.inside && a.map == here.map {
            return false;
        }
        let mut e = Event::new(here.t, "travel", &self.spot);
        if let Some(g) = self
            .spot
            .map
            .zip(self.spot.x.zip(self.spot.y))
            .and_then(|(m, (x, y))| cat.grace_near(m, x, y, GRACE_LANDING_M, ash))
        {
            e.what = g.name.clone();
            e.id = Some(g.id.clone());
        }
        e.from = Some(from);
        self.push(e);
        true
    }

    fn flags_step(
        &mut self,
        flags: &Arc<Vec<u32>>,
        t: u64,
        cat: &Catalog,
        log: &mut Vec<String>,
    ) -> bool {
        if let Some((then, at)) = &self.flags_wait {
            // The character's own flags: once they changed since the
            // switch, or after a moment.
            let same = then
                .as_ref()
                .is_some_and(|f| Arc::ptr_eq(f, flags) || f == flags);
            if same && t.saturating_sub(*at) < BASELINE_AFTER_MS {
                return false;
            }
            self.flags_wait = None;
            self.baseline(flags, cat);
            return true;
        }
        let Some(old) = self.flags.clone() else {
            self.baseline(flags, cat);
            return true;
        };
        if Arc::ptr_eq(&old, flags) || &old == flags {
            return false;
        }
        let (added, removed) = diff(&old, flags);
        if added.len() > FLAG_BURST || !self.settings.record {
            if self.settings.record {
                log.push(format!(
                    "logbook: {} flags set at once: taken as the save's state, not as events",
                    added.len()
                ));
            }
            self.baseline(flags, cat);
            return true;
        }
        let was = |f: u32| old.binary_search(&f).is_ok();
        let now = |f: u32| flags.binary_search(&f).is_ok();
        let mut changed = false;
        let mut places_done = BTreeSet::new();
        for &f in &added {
            if let Some((i, place)) = cat.place(f) {
                if places_done.insert(i) && !place.flags.iter().any(|&g| was(g)) {
                    let what = place.name.clone();
                    if place.boss {
                        let c = self.totals.bosses.entry(place.id.clone()).or_default();
                        c.name = place.name.clone();
                        c.tries += 1;
                        c.defeated_unix_ms = Some(t);
                        c.last_unix_ms = t;
                    }
                    let mut e =
                        Event::new(t, if place.boss { "boss" } else { "grace" }, &self.spot)
                            .id(place.id.clone());
                    e.what = what;
                    self.push(e);
                    changed = true;
                }
                if place.boss {
                    // Its reward is told by the boss event.
                    continue;
                }
            }
            if let Some(item) = cat.items.get(&f) {
                let e = Event::new(t, "pickup", &self.spot)
                    .what(item.what.clone())
                    .id(f.to_string());
                self.push(e);
                changed = true;
            }
        }
        // The quest steps whose flags changed.
        let mut lines: Vec<usize> = added
            .iter()
            .chain(&removed)
            .flat_map(|&f| cat.lines_of(f).iter().copied())
            .collect();
        lines.sort_unstable();
        lines.dedup();
        for i in lines {
            let line = &cat.lines[i];
            for (n, (text, cond)) in line.steps.iter().enumerate() {
                let key = format!("{}:{n}", line.id);
                if self.totals.steps.contains(&key) || !cond.holds(&now) || cond.holds(&was) {
                    continue;
                }
                self.totals.steps.insert(key);
                let e = Event {
                    quest: Some(line.name.clone()),
                    step: Some(n as u32 + 1),
                    ..Event::new(t, "quest", &self.spot)
                }
                .what(text.clone())
                .id(line.id.clone());
                self.push(e);
                changed = true;
            }
        }
        self.flags = Some(flags.clone());
        changed
    }

    /// The flags as the character's state: no events; the quest steps
    /// done so far are known as done.
    fn baseline(&mut self, flags: &Arc<Vec<u32>>, cat: &Catalog) {
        let on = |f: u32| flags.binary_search(&f).is_ok();
        for line in &cat.lines {
            for (n, (_, cond)) in line.steps.iter().enumerate() {
                if cond.holds(&on) && self.totals.steps.insert(format!("{}:{n}", line.id)) {
                    self.dirty = true;
                }
            }
        }
        self.flags = Some(flags.clone());
    }

    fn routes_step(&mut self, routes: &RouteMarks, t: u64) -> bool {
        let Some(old) = self.routes.replace(routes.clone()) else {
            return false;
        };
        if !self.settings.record {
            return false;
        }
        let mut changed = false;
        for (id, name) in &routes.routes {
            if !old.routes.iter().any(|(o, _)| o == id) {
                let e = Event {
                    route: Some(name.clone()),
                    ..Event::new(t, "route", &self.spot)
                }
                .what(name.clone())
                .id(id.clone());
                self.push(e);
                changed = true;
            }
        }
        for (route, wp, when, name) in &routes.reached {
            if !old
                .reached
                .iter()
                .any(|(r, w, u, _)| r == route && w == wp && u == when)
            {
                let rname = routes
                    .routes
                    .iter()
                    .find(|(i, _)| i == route)
                    .map(|(_, n)| n.clone());
                let mut e = Event {
                    route: rname,
                    ..Event::new(*when, "waypoint", &self.spot)
                }
                .id(format!("{route}/{wp}"));
                e.what = (!name.is_empty()).then(|| name.clone());
                self.push(e);
                changed = true;
            }
        }
        changed
    }

    /// Records an event: in memory and appended to `events.jsonl`.
    fn push(&mut self, e: Event) {
        if let Some(dir) = &self.dir {
            let line = serde_json::to_string(&e).unwrap_or_default();
            let wrote = std::fs::create_dir_all(dir).and_then(|_| {
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .read(true)
                    .append(true)
                    .open(dir.join("events.jsonl"))?;
                // A last line without its end (a crash while it was
                // written) is ended first, or this event would join it.
                let len = f.metadata()?.len();
                if len > 0 {
                    let mut last = [0u8];
                    f.seek(std::io::SeekFrom::Start(len - 1))?;
                    f.read_exact(&mut last)?;
                    if last[0] != b'\n' {
                        f.write_all(b"\n")?;
                    }
                }
                writeln!(f, "{line}")
            });
            if let Err(err) = wrote {
                self.problem = Some(format!("events.jsonl: {err}"));
            }
        }
        // Events come in time order, but a waypoint carries its own time.
        let at = self.events.partition_point(|x| x.t <= e.t);
        self.events.insert(at, e);
        self.dirty = true;
    }

    fn save(&mut self, now: u64) {
        self.saved_at = now;
        let Some(dir) = self.dir.clone() else {
            self.trail_pending.clear();
            self.dirty = false;
            return;
        };
        if self.trail_pending.is_empty()
            && self.walk.is_empty()
            && !self.dirty
            && self.held.is_empty()
        {
            return;
        }
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.problem = Some(format!("{}: {e}", dir.display()));
            return;
        }
        if let Err(e) = self.walk.save(&dir) {
            self.problem = Some(e);
        }
        let mut by_map: BTreeMap<MapName, Vec<u8>> = BTreeMap::new();
        for (m, pt) in self.trail_pending.drain(..) {
            let buf = by_map.entry(m).or_default();
            let (t, x, y) = pt.unwrap_or((0, f32::NAN, f32::NAN));
            buf.extend_from_slice(&t.to_le_bytes());
            buf.extend_from_slice(&x.to_le_bytes());
            buf.extend_from_slice(&y.to_le_bytes());
        }
        for (m, buf) in by_map {
            let name = format!("trail-{}.bin", m.as_str());
            // Not in append mode: cutting needs full write access on Windows.
            let wrote = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(dir.join(&name))
                .and_then(|mut f| {
                    // Half a point at the end (a full disk, a crash while
                    // it was written) would shift every point after it:
                    // cut back to whole points first.
                    let len = f.metadata()?.len();
                    let whole = len - len % TRAIL_RECORD;
                    if whole != len {
                        f.set_len(whole)?;
                    }
                    f.seek(std::io::SeekFrom::Start(whole))?;
                    f.write_all(&buf)
                });
            if let Err(e) = wrote {
                self.problem = Some(format!("{name}: {e}"));
            }
        }
        if !self.held.is_empty() {
            self.retry_held(&dir);
        }
        if self.dirty && !self.held.contains("totals.json") {
            match serde_json::to_vec(&self.totals) {
                Ok(text) => {
                    if let Err(e) = crate::store::write_atomic(&dir.join("totals.json"), &text) {
                        self.problem = Some(format!("totals.json: {e}"));
                    }
                }
                Err(e) => self.problem = Some(format!("totals.json: {e}")),
            }
            self.dirty = false;
        }
    }

    fn overview(
        &self,
        cat: &Catalog,
        live: Option<&Live>,
        explored: &BTreeMap<MapName, f32>,
    ) -> Overview {
        let last = &self.totals.last;
        let live = live.filter(|l| l.level.is_some());
        let character = CharacterView {
            key: self.who.key.clone(),
            name: self.who.name.clone(),
            level: live.and_then(|l| l.level).or(last.level),
            attributes: live.and_then(|l| l.attributes).or(last.attributes),
            runes_held: live.and_then(|l| l.runes_held).or(last.runes_held),
            ng_cycle: live.and_then(|l| l.ng_cycle).or(last.ng_cycle),
            equipment: live
                .and_then(|l| l.equipment.clone())
                .or_else(|| last.equipment.clone()),
            equipment_names: live
                .and_then(|l| l.equipment_names.clone())
                .or_else(|| last.equipment_names.clone()),
            equipment_icons: live
                .and_then(|l| l.equipment_icons.clone())
                .or_else(|| last.equipment_icons.clone()),
        };
        let play_ms = live.and_then(|l| l.play_ms).or(last.play_ms);
        let counts = self
            .flags
            .as_ref()
            .map(|f| cat.counts(&|x| f.binary_search(&x).is_ok()));
        let pct = |m: MapName| explored.get(&m).map(|v| tenth(*v));
        let critters = critter_counts(&self.totals.kill_params);
        let totals = TotalsView {
            play_seconds: play_ms.unwrap_or(self.totals.seen_ms) / 1000,
            walked_m: f64::from(tenth(self.totals.walked_m as f32)),
            ridden_m: f64::from(tenth(self.totals.ridden_m as f32)),
            deaths: self.totals.deaths,
            kills: self.totals.kills.saturating_sub(critters.total),
            kills_near: self.totals.kills_near.saturating_sub(critters.near),
            critters: critters.total,
            bosses_defeated: counts.as_ref().map(|c| c.bosses),
            graces_lit: counts.as_ref().map(|c| c.graces),
            items_picked: counts.as_ref().map(|c| c.items),
            quests_done: counts.as_ref().map(|c| c.quests),
            explored_pct: ExploredPct {
                overworld: pct(MapName::Overworld),
                underground: pct(MapName::Underground),
                dlc: pct(MapName::Dlc),
            },
        };
        let mut names: BTreeSet<&String> = self.totals.regions.keys().collect();
        if let Some(c) = &counts {
            names.extend(c.regions.keys());
        }
        let mut regions: Vec<RegionView> = names
            .into_iter()
            .map(|r| {
                let seen = self.totals.regions.get(r).cloned().unwrap_or_default();
                let f = counts
                    .as_ref()
                    .and_then(|c| c.regions.get(r).copied())
                    .unwrap_or_default();
                RegionView {
                    region: r.clone(),
                    play_seconds: seen.seen_ms / 1000,
                    deaths: seen.deaths,
                    kills: seen
                        .kills
                        .saturating_sub(critters.regions.get(r).copied().unwrap_or(0)),
                    critters: critters.regions.get(r).copied().unwrap_or(0),
                    items_picked: f.items,
                    bosses_defeated: f.bosses,
                    graces_lit: f.graces,
                }
            })
            .filter(|r| {
                r.play_seconds > 0
                    || r.deaths > 0
                    || r.kills > 0
                    || r.critters > 0
                    || r.items_picked > 0
                    || r.graces_lit > 0
                    || r.bosses_defeated > 0
            })
            .collect();
        regions.sort_by(|a, b| {
            b.play_seconds
                .cmp(&a.play_seconds)
                .then(a.region.cmp(&b.region))
        });
        // The bosses tried or defeated while recorded, newest first; then
        // those defeated before, by name.
        let mut tried: Vec<(&String, &BossCount)> = self.totals.bosses.iter().collect();
        tried.sort_by_key(|b| std::cmp::Reverse(b.1.last_unix_ms));
        let mut bosses: Vec<BossView> = tried
            .into_iter()
            .map(|(id, c)| BossView {
                boss: id.clone(),
                name: c.name.clone(),
                tries: Some(c.tries),
                defeated_unix_ms: c.defeated_unix_ms,
                deaths_to_it: Some(c.deaths),
            })
            .collect();
        if let Some(f) = &self.flags {
            let mut before: Vec<BossView> = cat
                .places
                .iter()
                .filter(|b| b.boss && !self.totals.bosses.contains_key(&b.id))
                .filter(|b| b.flags.iter().any(|x| f.binary_search(x).is_ok()))
                .map(|b| BossView {
                    boss: b.id.clone(),
                    name: b.name.clone(),
                    tries: None,
                    defeated_unix_ms: None,
                    deaths_to_it: None,
                })
                .collect();
            before.sort_by(|a, b| a.name.cmp(&b.name));
            bosses.extend(before);
        }
        let mut kills = kill_views(&self.totals.kill_params);
        kills.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then(a.name.cmp(&b.name))
                .then(a.model.cmp(&b.model))
        });
        kills.truncate(MAX_KILL_GROUPS);
        Overview {
            format: FORMAT,
            character: Some(character),
            since_unix_ms: Some(self.totals.since_unix_ms),
            totals: Some(totals),
            regions,
            bosses,
            kills,
            series: Series {
                level: self.totals.level.clone(),
                deaths_per_hour: self
                    .totals
                    .deaths_hours
                    .iter()
                    .map(|(&h, &n)| (h, n))
                    .collect(),
            },
            settings: self.settings,
            events_count: self.events.len(),
            events_newest: self.events.last().map(|e| e.t),
            problem: self.problem.clone(),
        }
    }
}

/// The kills grouped by name: rows with the same game name (`NpcName`
/// id) together, then rows the name table names alike, then the unnamed
/// by model.
fn kill_views(rows: &BTreeMap<i32, ParamKills>) -> Vec<KillView> {
    struct Group {
        name: Option<String>,
        name_id: Option<i32>,
        models: BTreeSet<u32>,
        params: Vec<i32>,
        count: u32,
        near: u32,
        regions: BTreeMap<String, u32>,
        critter: bool,
    }
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for (&param, r) in rows {
        let name = crate::kills::enemy_name(
            r.name.as_deref().filter(|_| r.name_id.is_some()),
            r.model,
            param,
            crate::kills::ENEMY_NAMES,
        );
        let critter = crate::kills::is_critter(
            r.name.as_deref().filter(|_| r.name_id.is_some()),
            r.model,
            param,
            crate::kills::ENEMY_NAMES,
        );
        // Critters apart from enemies of the same name.
        let key = match (r.name_id, name) {
            (Some(id), _) => format!("n{id}"),
            (None, Some(n)) => format!("t{}{n}", if critter { "c" } else { "e" }),
            (None, None) => format!("m{}", r.model),
        };
        let g = groups.entry(key).or_insert_with(|| Group {
            name: None,
            name_id: r.name_id,
            models: BTreeSet::new(),
            params: Vec::new(),
            count: 0,
            near: 0,
            regions: BTreeMap::new(),
            critter,
        });
        if g.name.is_none() {
            g.name = name.map(str::to_string);
        }
        g.models.insert(r.model);
        g.params.push(param);
        g.count += r.count;
        g.near += r.near;
        for (region, n) in &r.regions {
            *g.regions.entry(region.clone()).or_insert(0) += n;
        }
    }
    groups
        .into_values()
        .map(|g| KillView {
            model: (g.models.len() == 1)
                .then(|| g.models.first().map(|m| format!("c{m:04}")))
                .flatten(),
            name: g.name.unwrap_or_else(|| UNKNOWN_ENEMY.to_string()),
            npc_name_id: g.name_id,
            npc_param_ids: g.params,
            count: g.count,
            near: g.near,
            regions: g.regions,
            critter: g.critter,
        })
        .collect()
}

/// The critters among the stored kills: in all and by region.
#[derive(Default)]
struct CritterCounts {
    total: u32,
    /// Those of `total` counted by the radius rule.
    near: u32,
    regions: BTreeMap<String, u32>,
}

fn critter_counts(rows: &BTreeMap<i32, ParamKills>) -> CritterCounts {
    let mut c = CritterCounts::default();
    for (&param, r) in rows {
        let game = r.name.as_deref().filter(|_| r.name_id.is_some());
        if crate::kills::is_critter(game, r.model, param, crate::kills::ENEMY_NAMES) {
            c.total += r.count;
            c.near += r.near;
            for (region, n) in &r.regions {
                *c.regions.entry(region.clone()).or_insert(0) += n;
            }
        }
    }
    c
}

/// The game's flag for Leyndell being the Ashen Capital.
const ASH_FLAG: u32 = 300;

/// The small dungeon the player is in (`m31_03`), from the block.
fn small_dungeon(p: &Position) -> Option<String> {
    let b = BlockId::parse(&p.block)?;
    (DUNGEON_AREAS.contains(&b.area()) && p.status == Status::Tracking)
        .then(|| format!("m{:02}_{:02}", b.area(), b.block()))
}

/// The legacy dungeon the player is in (`m10_00`), when the item list
/// names its block.
fn legacy_dungeon(p: &Position, cat: &Catalog) -> Option<String> {
    let b = BlockId::parse(&p.block)?;
    if p.status != Status::Tracking || matches!(b.area(), 60 | 61) {
        return None;
    }
    let id = format!("m{:02}_{:02}", b.area(), b.block());
    cat.dungeon_names.contains_key(&id).then_some(id)
}

fn map_title(m: MapName) -> &'static str {
    match m {
        MapName::Overworld => "Overworld",
        MapName::Underground => "Underground",
        MapName::Dlc => "Realm of Shadow",
    }
}

/// Flags in `new` and not in `old`, and the other way round (both sorted).
fn diff(old: &[u32], new: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let add = new
        .iter()
        .filter(|f| old.binary_search(f).is_err())
        .copied()
        .collect();
    let remove = old
        .iter()
        .filter(|f| new.binary_search(f).is_err())
        .copied()
        .collect();
    (add, remove)
}

/// The bytes of one trail point.
const TRAIL_RECORD: u64 = 16;

/// The pieces of a trail file: 16 bytes a point (time in ms, x, y, little
/// endian); a point with x = NaN starts a new piece. Bytes after the last
/// whole point are left out.
fn read_trail(b: &[u8]) -> Pieces {
    let mut pieces: Pieces = Vec::new();
    for rec in b.as_chunks::<16>().0 {
        let t = u64::from_le_bytes(rec[0..8].try_into().unwrap_or_default());
        let x = f32::from_le_bytes(rec[8..12].try_into().unwrap_or_default());
        let y = f32::from_le_bytes(rec[12..16].try_into().unwrap_or_default());
        if x.is_nan() || pieces.is_empty() {
            pieces.push(Vec::new());
        }
        if !x.is_nan()
            && let Some(p) = pieces.last_mut()
        {
            p.push((t, x, y));
        }
    }
    pieces.retain(|p| !p.is_empty());
    pieces
}

/// The explored map's cells with ground on the land of one map, sorted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LandCells {
    /// Of the graph the ways go by.
    pub now: Vec<u32>,
    /// Of the path file alone: what every version up to 0.5.7 counted.
    pub before: Vec<u32>,
}

/// Each map's explored share in percent, by the ground the ways go by.
/// Explored cells off it that counted before still count, and the whole is
/// never more than it was: so no share is lower than it was, and the ways
/// lead to all of it.
pub fn explored_pct(
    land: &BTreeMap<MapName, LandCells>,
    explored: &crate::explored::Explored,
) -> BTreeMap<MapName, f32> {
    land.iter()
        .filter(|(_, l)| !l.now.is_empty() && !l.before.is_empty())
        .map(|(&m, l)| {
            let seen = |cells: &[u32]| cells.iter().filter(|&&c| explored.has(m, c)).count();
            let off = (l.before.iter())
                .filter(|&&c| explored.has(m, c) && l.now.binary_search(&c).is_err())
                .count();
            let all = (l.now.len() + off).min(l.before.len());
            let share = (seen(&l.now) + off) as f32 * 100.0 / all as f32;
            (m, share.min(100.0))
        })
        .collect()
}

/// The cells of the land of a path graph as it is in its file (small
/// dungeons left out).
pub fn land_cells(g: &crate::paths::Graph) -> LandCells {
    let cells = |points: &mut dyn Iterator<Item = crate::paths::Point>| {
        let mut cells: Vec<u32> = points
            .filter_map(|p| crate::explored::cell_of(p[0], p[1]))
            .collect();
        cells.sort_unstable();
        cells.dedup();
        cells
    };
    let old = (0..g.node_count() as u32).filter(|&n| !g.is_inside(n));
    let before = cells(&mut old.map(|n| g.position(n)));
    let now = g.land_in_use().map(|p| cells(&mut p.into_iter()));
    LandCells {
        now: now.unwrap_or_else(|| before.clone()),
        before,
    }
}

#[cfg(test)]
mod tests;
