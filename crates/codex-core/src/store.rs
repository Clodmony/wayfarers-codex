//! Routes and personal markers, stored as files in the data folder next to
//! the DLL:
//!
//! - `routes/<id>.json`: one route per file, in the export format plus the
//!   route's progress. The file name is the route's id.
//! - `markers.json`: all personal markers.
//! - `state.json`: which route is active (followed while playing).
//!
//! Every write goes to a `.tmp` file first and is renamed over the old one,
//! so a crash never leaves half a file. Files that cannot be read are left
//! alone and reported on the page: only a missing file is empty (see
//! [`crate::kept`]); one that is there but cannot be read is never saved
//! over and is read again later.
//!
//! Positions are map pixels on the map named by `map` (`overworld`,
//! `underground`, `dlc`; missing means `overworld`): one pixel per metre,
//! x east, y south, the same grid on every map (see `coords::map_px`). A
//! route can mix maps; a file naming a map this version does not know is
//! refused with a message.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::kept::{Kept, read_kept, read_once};

/// `format` of an exported route file.
pub const ROUTE_FORMAT: &str = "wayfarers-codex-route";
/// `format` of `markers.json`.
pub const MARKERS_FORMAT: &str = "wayfarers-codex-markers";
pub const FORMAT_VERSION: u32 = 1;

/// A waypoint counts as reached within this distance (metres), unless the
/// route sets its own.
pub const DEFAULT_RADIUS_M: f32 = 30.0;
pub const MIN_RADIUS_M: f32 = 5.0;
pub const MAX_RADIUS_M: f32 = 500.0;
/// The next waypoint and this many after it can be reached; reaching a later
/// one marks the pending ones before it as skipped. Waypoints further ahead
/// are not checked, so a route that passes the same place twice does not
/// skip half of itself.
pub const LOOKAHEAD: usize = 3;

pub const MAX_ROUTES: usize = 500;
pub const MAX_WAYPOINTS: usize = 1000;
pub const MAX_MARKERS: usize = 5000;
/// Item flags a waypoint may carry.
pub const MAX_STOP_ITEMS: usize = 32;
pub const MAX_NAME_CHARS: usize = 80;
pub const MAX_NOTE_CHARS: usize = 1000;
/// Positions must lie on the map image (10 496 px square, the same for
/// every map) or close to it.
pub const COORD_MIN: f32 = -2048.0;
pub const COORD_MAX: f32 = 12544.0;

/// Which map a position is on.
pub use crate::coords::MapName;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waypoint {
    /// Unique within its route, from 1. 0 in an import means "assign one".
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub name: String,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub map: MapName,
    /// Its height in the game's metres, when it was put on a place, an
    /// item or a boss: the walking path then ends on the floor at this
    /// height (the door at the foot of a wall, not the top of the wall).
    /// None for a point picked on the map, and in older files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f32>,
    /// The small dungeon it lies in (`m31_03`), when it was put on a
    /// grace, a boss or an item in there: it is reached only from inside
    /// that dungeon, not from the land over it or before its mouth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dungeon: Option<String>,
    /// The event flag of the Site of Grace it was put on: the waypoint is
    /// also reached when that grace is lit while it is the next one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grace: Option<u32>,
    /// The flags of the items it was put on (stage 71): it is reached when
    /// they are picked up, not by being near. Empty in older files; those
    /// stops are known by their spot ([`crate::itemstops`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The place of the last death (stage 51), put there by the mod: at
    /// most one in all routes, removed once reached, never exported.
    #[serde(default, skip_serializing_if = "is_false")]
    pub death: bool,
    /// Reached by travel (stage 60): "Best order" found the leg to it
    /// shortest by travelling to a lit Site of Grace and walking on from
    /// there. Only for the leg from the waypoint `after`: once the route
    /// is edited so that another waypoint comes before it, the mark no
    /// longer fits ([`Waypoint::travel_fits`]) and goes on the next save.
    /// None in older files; a reader without the field skips it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travel: Option<Travel>,
    /// What the stop waits on (stage 72), written by the page from the
    /// quest tracker: its items are quest rewards whose step is not
    /// reached yet ("Sorcerer Thops's quest"). The guide's banner says so
    /// when it is the target. The page clears it once the step is
    /// reached; empty in older files and for every other stop.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub needs: String,
}

/// The travel to a grace before a waypoint (stage 60).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Travel {
    /// The grace's `BonfireWarpParam` row (`g<row>` in `places.json`).
    pub grace: u32,
    /// The walk on from the grace to the waypoint, in metres.
    pub foot_m: f32,
    /// The id of the waypoint before it when the mark was made; 0: it was
    /// the route's first.
    #[serde(default)]
    pub after: u32,
    /// Earlier waypoints needed to light the grace and clear any bosses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlocks: Vec<u32>,
}

impl Waypoint {
    /// Its travel mark, if it still fits the leg from `before` (the
    /// waypoint before it in the route, `None` for the first).
    pub fn travel_fits(&self, before: Option<&Waypoint>) -> Option<&Travel> {
        self.travel
            .as_ref()
            .filter(|t| t.after == before.map_or(0, |b| b.id))
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// The names of the death waypoint: at the runes, or where the player
/// died with none to drop.
pub const DEATH_RUNES_NAME: &str = "Your runes";
pub const DEATH_NAME: &str = "Where you died";
/// The name a route gets that is made without one being asked (the page's
/// quick route, and the one a death makes with no route followed).
pub const QUICK_ROUTE_NAME: &str = "Quick route";

/// What the player chose for the routes (`[guide]` in `config.toml`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteOptions {
    /// The place of the last death becomes the next waypoint.
    pub death_waypoint: bool,
    /// A passed waypoint goes from sight once the next one is passed, and
    /// a route walked to its end is no longer shown or followed.
    pub hide_passed: bool,
}

impl Default for RouteOptions {
    fn default() -> Self {
        RouteOptions {
            death_waypoint: true,
            hide_passed: true,
        }
    }
}

/// A small dungeon's id (`m31_03`) as its area and block.
pub fn dungeon_id(id: &str) -> Option<(u8, u8)> {
    let b = id.as_bytes();
    let ok = b.len() == 6
        && b[0] == b'm'
        && b[3] == b'_'
        && [1, 2, 4, 5].iter().all(|&i| b[i].is_ascii_digit());
    let area: u8 = ok.then(|| id[1..3].parse().ok()).flatten()?;
    crate::coords::DUNGEON_AREAS
        .contains(&area)
        .then(|| id[4..6].parse().ok().map(|block| (area, block)))
        .flatten()
}

/// Heights a waypoint may carry (metres): the game's world lies well
/// within.
pub const HEIGHT_MIN: f32 = -3000.0;
pub const HEIGHT_MAX: f32 = 6000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoneState {
    Reached,
    Skipped,
}

/// A waypoint that is no longer pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Done {
    pub waypoint: u32,
    pub state: DoneState,
    pub unix_ms: u64,
}

/// A route file, as exported and as stored (with `progress`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouteFile {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default = "default_radius")]
    pub radius_m: f32,
    pub waypoints: Vec<Waypoint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub progress: Vec<Done>,
    /// The route was made for a death waypoint alone: it goes with it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub for_death: bool,
    /// The questline it was made for by the page's "Make the quest my
    /// route" (stage 72, the line's id in quests.json): the page finds it
    /// again by this. Empty for every other route and in older files.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quest: String,
}

fn default_radius() -> f32 {
    DEFAULT_RADIUS_M
}

/// What a page sends to change a route.
#[derive(Clone, Debug, Deserialize)]
pub struct RouteEdit {
    /// The `rev` the page last saw; a mismatch is a conflict.
    pub rev: u64,
    pub name: String,
    #[serde(default = "default_radius")]
    pub radius_m: f32,
    pub waypoints: Vec<Waypoint>,
    /// The questline it is for (stage 72); left out: kept as it is.
    #[serde(default)]
    pub quest: Option<String>,
    /// The player moved a stop by hand: the one that comes first by it is
    /// their choice, as by "Make next". Never for an order worked out
    /// ("Best order", its undo, where a new stop goes).
    #[serde(default)]
    pub by_hand: bool,
}

/// A new route: either just a name, or a whole route file (import).
#[derive(Clone, Debug, Deserialize)]
pub struct NewRoute {
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub version: Option<u32>,
    pub name: String,
    #[serde(default = "default_radius")]
    pub radius_m: f32,
    #[serde(default)]
    pub waypoints: Vec<Waypoint>,
    /// The questline it is for (stage 72, [`RouteFile::quest`]).
    #[serde(default)]
    pub quest: String,
}

impl NewRoute {
    /// An empty route.
    pub(crate) fn named(name: &str) -> Self {
        NewRoute {
            format: None,
            version: None,
            name: name.into(),
            radius_m: DEFAULT_RADIUS_M,
            waypoints: Vec::new(),
            quest: String::new(),
        }
    }
}

/// The waypoint the player is on the way to.
#[derive(Clone, Debug, PartialEq)]
pub struct NextWaypoint {
    /// The route's id.
    pub route: String,
    /// Its place in the route, from 0.
    pub index: usize,
    /// Waypoints in the route.
    pub total: usize,
    pub waypoint: Waypoint,
    /// The waypoints still to visit after it, in the route's order, as
    /// far as they are on the same map (at most [`ONWARD`]).
    pub onward: Vec<Waypoint>,
    /// A later stop is walked to first ([`Store::set_detour`]): the
    /// route's own next one it goes before.
    pub before: Option<u32>,
}

/// A later stop of a route walked to before the route's own next one.
#[derive(Clone, Debug, PartialEq)]
struct Detour {
    /// The route and the stop.
    stop: (String, u32),
    /// The route's own next stop when it was taken: it goes before this
    /// one, not before whatever comes first later.
    over: u32,
}

/// How many waypoints past the next one the guide looks ahead.
pub const ONWARD: usize = 6;

/// A route as the page sees it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Route {
    pub id: String,
    /// Changes with every edit of name, radius or waypoints (not progress).
    pub rev: u64,
    pub name: String,
    pub radius_m: f32,
    pub waypoints: Vec<Waypoint>,
    pub progress: Vec<Done>,
    /// Index of the next waypoint, none when the route is done.
    pub next: Option<usize>,
    /// Passed waypoints not to be shown (`RouteOptions::hide_passed`):
    /// all but the last one passed, and all of a route walked to its end.
    pub hidden: Vec<u32>,
    /// Made for a death waypoint alone.
    #[serde(skip_serializing_if = "is_false")]
    pub for_death: bool,
    /// The questline it was made for ([`RouteFile::quest`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub quest: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerColor {
    #[default]
    Gold,
    Red,
    Blue,
    Green,
    Purple,
    White,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    #[serde(default)]
    pub id: u32,
    pub label: String,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub map: MapName,
    #[serde(default)]
    pub color: MarkerColor,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Serialize, Deserialize)]
struct MarkersFile {
    format: String,
    version: u32,
    markers: Vec<Marker>,
}

#[derive(Default, Serialize, Deserialize)]
struct StateFile {
    #[serde(default)]
    active: Option<String>,
    /// The route walked to its end last, while no other was chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    finished: Option<String>,
}

/// What a page can do with a route's progress.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ProgressAction {
    /// Every waypoint pending again.
    Reset,
    /// This waypoint is next: pending ones before it are skipped, it and
    /// all after it are pending again.
    SetNext { waypoint: u32 },
    /// Tick a pending waypoint off by hand, or make a done one pending.
    Toggle { waypoint: u32 },
    /// Skip a pending waypoint (stage 72: a stop that waits on a quest),
    /// leaving the others as they are; a done one stays done.
    Skip { waypoint: u32 },
}

/// Everything the page shows (`/api/data`).
#[derive(Clone, Debug, Serialize)]
pub struct DataView {
    pub routes: Vec<Route>,
    pub markers: Vec<Marker>,
    pub active: Option<String>,
    /// The route walked to its end last, if no other was chosen since:
    /// adding a waypoint then asks whether to go on with it.
    pub finished: Option<String>,
    pub radius_default_m: f32,
    /// Files that could not be read or written, for the page to show.
    pub problems: Vec<String>,
    /// The data folder cannot be written (why), so nothing can be saved.
    pub folder_error: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum StoreError {
    NotFound,
    /// The route changed since the page read it.
    Conflict,
    Invalid(String),
    Io(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::NotFound => write!(f, "not found"),
            StoreError::Conflict => write!(f, "changed elsewhere; reload and try again"),
            StoreError::Invalid(m) => write!(f, "{m}"),
            StoreError::Io(m) => write!(f, "could not save: {m}"),
        }
    }
}

fn invalid<T>(msg: impl Into<String>) -> Result<T, StoreError> {
    Err(StoreError::Invalid(msg.into()))
}

/// Route ids are file names: letters, digits, `-` and `_`.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn clean_text(what: &str, text: &str, max: usize) -> Result<String, StoreError> {
    let t = text.trim();
    if t.chars().count() > max {
        return invalid(format!("{what} is longer than {max} characters"));
    }
    if t.chars().any(|c| c.is_control() && c != '\n') {
        return invalid(format!("{what} contains control characters"));
    }
    Ok(t.to_string())
}

fn check_point(what: &str, x: f32, y: f32) -> Result<(), StoreError> {
    let ok = |v: f32| v.is_finite() && (COORD_MIN..=COORD_MAX).contains(&v);
    if ok(x) && ok(y) {
        Ok(())
    } else {
        invalid(format!("{what} is not on the map ({x}, {y})"))
    }
}

/// Checks a route's content and gives every waypoint a unique id. Ids
/// already in use stay, so progress and other devices keep pointing at the
/// same waypoints; new ones are above `ids_from` (the highest id the route
/// had), so a new waypoint never takes over a deleted one's progress.
/// A travel mark's walk on from the grace is at most this long (the
/// world map's width, with room).
const MAX_TRAVEL_FOOT_M: f32 = 20_000.0;

fn clean_route(
    name: &str,
    radius_m: f32,
    waypoints: &[Waypoint],
    ids_from: u32,
) -> Result<(String, f32, Vec<Waypoint>), StoreError> {
    let name = clean_text("the route name", name, MAX_NAME_CHARS)?;
    let name = if name.is_empty() {
        "Route".to_string()
    } else {
        name
    };
    if !radius_m.is_finite() || !(MIN_RADIUS_M..=MAX_RADIUS_M).contains(&radius_m) {
        return invalid(format!(
            "the reach distance must be {MIN_RADIUS_M} to {MAX_RADIUS_M} m"
        ));
    }
    if waypoints.len() > MAX_WAYPOINTS {
        return invalid(format!(
            "a route can have at most {MAX_WAYPOINTS} waypoints"
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::with_capacity(waypoints.len());
    for (i, w) in waypoints.iter().enumerate() {
        let what = format!("waypoint {}", i + 1);
        check_point(&what, w.x, w.y)?;
        if w.h
            .is_some_and(|h| !h.is_finite() || !(HEIGHT_MIN..=HEIGHT_MAX).contains(&h))
        {
            return invalid(format!("the height of {what} is not a height in the game"));
        }
        if w.dungeon
            .as_deref()
            .is_some_and(|d| dungeon_id(d).is_none())
        {
            return invalid(format!("the dungeon of {what} is not a small dungeon's id"));
        }
        if w.grace == Some(0) {
            return invalid(format!("the grace of {what} has no flag"));
        }
        let mut w = w.clone();
        w.items.retain(|&f| f != 0);
        w.items.sort_unstable();
        w.items.dedup();
        w.items.truncate(MAX_STOP_ITEMS);
        w.name = clean_text(&format!("the name of {what}"), &w.name, MAX_NAME_CHARS)?;
        w.note = clean_text(&format!("the note of {what}"), &w.note, MAX_NOTE_CHARS)?;
        w.needs = clean_text(&format!("the quest of {what}"), &w.needs, MAX_NAME_CHARS)?;
        if w.id != 0 && !seen.insert(w.id) {
            w.id = 0;
        }
        if w.travel.as_ref().is_some_and(|t| {
            t.grace == 0 || !t.foot_m.is_finite() || !(0.0..=MAX_TRAVEL_FOOT_M).contains(&t.foot_m)
        }) {
            return invalid(format!("the travel of {what} is not a grace and a walk"));
        }
        out.push(w);
    }
    let mut next_id = seen.last().copied().unwrap_or(0).max(ids_from);
    for w in out.iter_mut().filter(|w| w.id == 0) {
        next_id += 1;
        w.id = next_id;
    }
    // A travel mark that no longer fits its leg (the route was edited:
    // reordered, a waypoint deleted or put in before it) goes.
    let mut earlier = std::collections::HashSet::new();
    let mut prev = 0;
    for w in &mut out {
        if w.travel
            .as_ref()
            .is_some_and(|t| t.after != prev || t.unlocks.iter().any(|id| !earlier.contains(id)))
        {
            w.travel = None;
        }
        earlier.insert(w.id);
        prev = w.id;
    }
    Ok((name, radius_m, out))
}

fn clean_marker(m: &Marker) -> Result<Marker, StoreError> {
    check_point("the marker", m.x, m.y)?;
    let mut m = m.clone();
    m.label = clean_text("the label", &m.label, MAX_NAME_CHARS)?;
    m.note = clean_text("the note", &m.note, MAX_NOTE_CHARS)?;
    Ok(m)
}

/// Turns a route name into a file-name id: `Margit, the Fell` -> `margit-the-fell`.
fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
        if s.len() >= 40 {
            break;
        }
    }
    let s = s.trim_end_matches('-').to_string();
    if s.is_empty() { "route".into() } else { s }
}

#[derive(Clone, Debug)]
struct StoredRoute {
    rev: u64,
    file: RouteFile,
    /// The stop the player put first ("Make next", or moved there by
    /// hand): nothing is taken before it ([`StoredRoute::next_is_fixed`]).
    /// For this session only, never in the file. Kept while the stop is
    /// done, so a tick taken back leaves all as it was.
    chosen: Option<u32>,
}

impl StoredRoute {
    /// Whether the route's next stop is walked to first whatever lies
    /// beside the player: the place of the last death, or the player's
    /// own choice.
    fn next_is_fixed(&self) -> bool {
        next_index(&self.file)
            .map(|i| &self.file.waypoints[i])
            .is_some_and(|w| w.death || self.chosen == Some(w.id))
    }

    fn view(&self, id: &str, options: RouteOptions) -> Route {
        Route {
            id: id.to_string(),
            rev: self.rev,
            name: self.file.name.clone(),
            radius_m: self.file.radius_m,
            waypoints: self.file.waypoints.clone(),
            progress: self.file.progress.clone(),
            next: next_index(&self.file),
            hidden: if options.hide_passed {
                hidden(&self.file)
            } else {
                Vec::new()
            },
            for_death: self.file.for_death,
            quest: self.file.quest.clone(),
        }
    }
}

fn is_done(file: &RouteFile, id: u32) -> bool {
    file.progress.iter().any(|d| d.waypoint == id)
}

fn next_index(file: &RouteFile) -> Option<usize> {
    file.waypoints.iter().position(|w| !is_done(file, w.id))
}

fn next_id(file: &RouteFile) -> Option<u32> {
    next_index(file).map(|i| file.waypoints[i].id)
}

/// The next one after the place of a death.
fn next_own_id(file: &RouteFile) -> Option<u32> {
    let mut own = file.waypoints.iter().filter(|w| !w.death);
    own.find(|w| !is_done(file, w.id)).map(|w| w.id)
}

/// Where the stop of the detour `d` is in the route, while it still goes
/// before the route's next one.
fn detour_index(file: &RouteFile, d: &Detour) -> Option<usize> {
    let next = next_index(file).filter(|&i| file.waypoints[i].id == d.over)?;
    let at = file.waypoints.iter().position(|w| w.id == d.stop.1)?;
    (at > next && !is_done(file, d.stop.1)).then_some(at)
}

/// Walked to its end: it has waypoints and none is left.
fn walked(file: &RouteFile) -> bool {
    !file.waypoints.is_empty() && next_index(file).is_none()
}

/// The passed waypoints that are out of sight: all but the one passed
/// last, and all of them once the route is walked.
fn hidden(file: &RouteFile) -> Vec<u32> {
    let last = file
        .progress
        .last()
        .map(|d| d.waypoint)
        .filter(|_| !walked(file));
    file.waypoints
        .iter()
        .map(|w| w.id)
        .filter(|&id| is_done(file, id) && Some(id) != last)
        .collect()
}

/// Takes a passed death waypoint out of the route; true if one went.
fn drop_passed_death(file: &mut RouteFile) -> bool {
    let gone: Vec<u32> = file
        .waypoints
        .iter()
        .filter(|w| w.death && is_done(file, w.id))
        .map(|w| w.id)
        .collect();
    file.waypoints.retain(|w| !gone.contains(&w.id));
    file.progress.retain(|d| !gone.contains(&d.waypoint));
    !gone.is_empty()
}

/// Known-height waypoints use the same vertical tolerance as the
/// walking graph, both above and below the player.
pub const REACH_FLOOR_M: f32 = crate::paths::START_HEIGHT_M;
/// Retained for consumers of the older constant names.
pub const REACH_BELOW_M: f32 = REACH_FLOOR_M;
pub const REACH_INSIDE_M: f32 = REACH_FLOOR_M;

/// The player's height for [`Store::observe_at`], and whether the player
/// is inside a small dungeon (under the map).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Height {
    pub h: Option<f32>,
    pub inside: bool,
    /// The small dungeon the player is in (area, block), when inside.
    pub dungeon: Option<(u8, u8)>,
}

impl Height {
    /// Whether a waypoint at height `w` (none: a click on the map) counts
    /// as reached from here, once it is near enough on the map.
    fn reaches_waypoint(self, w: &Waypoint) -> bool {
        match w.dungeon.as_deref() {
            // What lies in a small dungeon: only from inside that one,
            // on its floor. Never from the land, however near its mouth.
            Some(d) => {
                self.inside
                    && self.dungeon.is_some()
                    && self.dungeon == dungeon_id(d)
                    && match (w.h, self.h) {
                        (Some(w), Some(h)) => (w - h).abs() <= REACH_INSIDE_M,
                        _ => true,
                    }
            }
            None => self.reaches(w.h),
        }
    }

    /// Whether a waypoint at height `w` (none: a click on the map) counts
    /// as reached from here, once it is near enough on the map.
    fn reaches(self, w: Option<f32>) -> bool {
        match (self.inside, w, self.h) {
            // Under the land only what is known to lie on this floor: a
            // click on the map means the land above.
            (true, Some(w), Some(h)) => (w - h).abs() <= REACH_INSIDE_M,
            (true, ..) => false,
            (false, Some(w), Some(h)) => (w - h).abs() <= REACH_FLOOR_M,
            (false, ..) => true,
        }
    }
}

/// Whose save the flags are from: the character, or while it is not known
/// this one load alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Who {
    Character(String),
    Load(u64),
    #[default]
    Nobody,
}

/// Watches the grace of the next waypoint: the waypoint is reached when
/// its grace's flag was seen unset while the waypoint was the next one
/// and is set now (the player lit it). A grace lit before the waypoint
/// became the next one says nothing: the player may be far from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraceWatch {
    who: Who,
    /// The (route, waypoint, flag) last seen unlit.
    unlit: Option<(String, u32, u32)>,
}

impl GraceWatch {
    /// Says whose save is looked at from now on: what another character
    /// left unlit says nothing about this one.
    pub fn of(&mut self, who: &Who) {
        if self.who != *who {
            *self = GraceWatch {
                who: who.clone(),
                unlit: None,
            };
        }
    }

    /// One look: `next` is [`Store::next_grace`], `lit` whether a flag
    /// is set in the save. True when the waypoint counts as reached.
    pub fn step(&mut self, next: Option<&(String, u32, u32)>, lit: impl Fn(u32) -> bool) -> bool {
        let Some(key) = next else {
            self.unlit = None;
            return false;
        };
        if !lit(key.2) {
            self.unlit = Some(key.clone());
            return false;
        }
        let fire = self.unlit.as_ref() == Some(key);
        self.unlit = None;
        fire
    }
}

/// A grace's flag counts only while the player is this near the waypoint
/// on its map (metres): the mark a waypoint was put on may lie some way
/// from the grace itself, but another character's save, loaded with the
/// route still open, lights nothing here.
pub const GRACE_NEAR_M: f32 = 150.0;

/// Where a waypoint put on items stands (stage 71).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemState {
    /// No item stop: the distance rule.
    NotItem,
    /// No item stop either, and the player was at it while that was not
    /// known: reached.
    Passed,
    /// Whether it is one, or is picked up, is not known now: it waits.
    Waits,
    /// Not picked up yet.
    Left,
    /// Picked up just now, here.
    Taken,
    /// Picked up before it was seen on this route: being at it is enough.
    Before,
}

/// What was seen of one waypoint's items.
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    /// They were still there.
    left: bool,
    /// The player was near at the last look that saw them there.
    near: bool,
    /// The player was at them while their state was not known.
    visited: bool,
}

/// Watches the items of the followed route's waypoints: one counts as
/// picked up when its flags were seen off and are on now, with the player
/// near now or when they were last off. All of it is about one character:
/// another one's save, loaded with the route still open, starts anew.
#[derive(Clone, Debug, Default)]
pub struct ItemWatch {
    route: String,
    who: Who,
    seen: std::collections::HashMap<u32, Seen>,
}

impl ItemWatch {
    /// Says which route and whose save the next looks are about.
    pub fn of(&mut self, route: &str, who: &Who) {
        if self.route != route || self.who != *who {
            *self = ItemWatch {
                route: route.to_string(),
                who: who.clone(),
                seen: Default::default(),
            };
        }
    }

    /// One look at `waypoint`: whether all its flags are on (`None`: not
    /// known now) and whether the player is near it.
    pub fn step(&mut self, waypoint: u32, picked: Option<bool>, near: bool) -> ItemState {
        match picked {
            None => ItemState::Waits,
            Some(false) => {
                self.seen.insert(
                    waypoint,
                    Seen {
                        left: true,
                        near,
                        visited: false,
                    },
                );
                ItemState::Left
            }
            Some(true) => match self.seen.get(&waypoint) {
                Some(s) if s.visited || (s.left && (near || s.near)) => ItemState::Taken,
                _ => ItemState::Before,
            },
        }
    }

    /// A waypoint now known to be no item stop.
    pub fn plain(&self, waypoint: u32) -> ItemState {
        if self.seen.get(&waypoint).is_some_and(|s| s.visited) {
            ItemState::Passed
        } else {
            ItemState::NotItem
        }
    }

    /// The player is at a waypoint that waits: once its items are known
    /// to be picked up, or it to have none, it was passed.
    pub fn visited(&mut self, waypoint: u32) {
        self.seen.entry(waypoint).or_default().visited = true;
    }

    /// The waypoints just written as done: what was seen of them is used.
    pub fn done(&mut self, waypoints: &[u32]) {
        for w in waypoints {
            self.seen.remove(w);
        }
    }
}

/// The followed route as it was at one look. What the look finds is
/// worked out on this copy, away from the store, and written only if the
/// same route is still followed and unchanged ([`Store::keep_look`]).
#[derive(Clone, Debug)]
pub struct Followed {
    route: String,
    file: RouteFile,
}

impl Followed {
    pub fn route(&self) -> &str {
        &self.route
    }

    pub fn radius_m(&self) -> f32 {
        self.file.radius_m
    }

    /// The waypoints still ahead.
    pub fn pending(&self) -> impl Iterator<Item = &Waypoint> {
        self.file
            .waypoints
            .iter()
            .filter(|w| !is_done(&self.file, w.id))
    }

    /// The waypoints that being there could tick off, near in a straight
    /// line: the walk to them has to be looked at.
    pub fn near(
        &self,
        map: MapName,
        at: [f32; 2],
        height: Height,
        items: &dyn Fn(&Waypoint) -> ItemState,
        stands: &dyn Fn(&Waypoint) -> Option<f32>,
    ) -> Vec<&Waypoint> {
        let plain = in_reach(&self.file, items);
        self.file
            .waypoints
            .iter()
            .enumerate()
            .filter(|(i, w)| {
                !w.death
                    && !is_done(&self.file, w.id)
                    && near_flat(&self.file, w, map, at, height, stands)
                    && (plain.contains(i)
                        || matches!(items(w), ItemState::Before | ItemState::Waits))
            })
            .map(|(_, w)| w)
            .collect()
    }

    /// What the player's position ticks off: the route's file after it,
    /// `None` when nothing changes.
    pub fn look(
        &self,
        map: MapName,
        at: [f32; 2],
        height: Height,
        looks: &Looks,
        unix_ms: u64,
    ) -> Option<Progressed> {
        let mut file = self.file.clone();
        observe_route(&mut file, map, at, height, looks, unix_ms).then(|| Progressed {
            done: file.progress[self.file.progress.len()..]
                .iter()
                .map(|d| d.waypoint)
                .collect(),
            file,
        })
    }
}

/// What [`Followed::look`] found, to be written.
#[derive(Clone, Debug)]
pub struct Progressed {
    file: RouteFile,
    /// The waypoints done by it.
    pub done: Vec<u32>,
}

/// What the caller knows of the waypoints beyond the position.
pub struct Looks<'a> {
    pub items: &'a dyn Fn(&Waypoint) -> ItemState,
    /// Whether a waypoint near in a straight line is near on foot too.
    pub walked: &'a dyn Fn(&Waypoint) -> bool,
    /// The height the player stands at for a waypoint, where that is not the
    /// marker's own (a boss's marker 29 m under its arena).
    pub stands: &'a dyn Fn(&Waypoint) -> Option<f32>,
}

/// The waypoints the distance rule looks at: the first pending ones that
/// are no item stops ([`LOOKAHEAD`]). Item stops, done in any order, do
/// not move this window.
fn in_reach(file: &RouteFile, items: &dyn Fn(&Waypoint) -> ItemState) -> Vec<usize> {
    file.waypoints
        .iter()
        .enumerate()
        .filter(|(_, w)| !w.death && !is_done(file, w.id))
        .filter(|(_, w)| matches!(items(w), ItemState::NotItem | ItemState::Passed))
        .map(|(i, _)| i)
        .take(LOOKAHEAD)
        .collect()
}

/// `stands`: the height the player has at a waypoint whose marker hangs over
/// its floor or lies under it.
fn near_flat(
    file: &RouteFile,
    w: &Waypoint,
    map: MapName,
    at: [f32; 2],
    height: Height,
    stands: &dyn Fn(&Waypoint) -> Option<f32>,
) -> bool {
    w.map == map
        && (w.x - at[0]).powi(2) + (w.y - at[1]).powi(2) <= file.radius_m * file.radius_m
        && (height.reaches_waypoint(w)
            || stands(w).is_some_and(|h| {
                height.reaches_waypoint(&Waypoint {
                    h: Some(h),
                    ..w.clone()
                })
            }))
}

/// Ticks off a waypoint the player is at, on `map`; true when the progress
/// changed. Waypoints on other maps count in the look-ahead but are reached
/// only on their own map. Item stops go when their items are picked up, in
/// any order, skip nothing and are never skipped.
fn observe_route(
    file: &mut RouteFile,
    map: MapName,
    at: [f32; 2],
    height: Height,
    looks: &Looks,
    unix_ms: u64,
) -> bool {
    let done = |w: &Waypoint, state| Done {
        waypoint: w.id,
        state,
        unix_ms,
    };
    // The place of the last death is reached on its own: it skips nothing,
    // and passing later waypoints does not skip it.
    let here = |w: &Waypoint| near_flat(file, w, map, at, height, looks.stands);
    if let Some(w) = file
        .waypoints
        .iter()
        .find(|w| w.death && !is_done(file, w.id) && here(w))
    {
        let d = done(w, DoneState::Reached);
        file.progress.push(d);
        return true;
    }
    // Item stops: picked up now, or before and the player is at them.
    let taken: Vec<Done> = file
        .waypoints
        .iter()
        .filter(|w| !w.death && !is_done(file, w.id))
        .filter(|w| match (looks.items)(w) {
            ItemState::Taken => true,
            ItemState::Before => here(w) && (looks.walked)(w),
            _ => false,
        })
        .map(|w| done(w, DoneState::Reached))
        .collect();
    if !taken.is_empty() {
        file.progress.extend(taken);
        return true;
    }
    let pending = in_reach(file, looks.items);
    let Some(pos) = pending.iter().position(|&i| {
        let w = &file.waypoints[i];
        (looks.items)(w) == ItemState::Passed || (here(w) && (looks.walked)(w))
    }) else {
        return false;
    };
    let passed: Vec<Done> = pending[..=pos]
        .iter()
        .enumerate()
        .map(|(k, &i)| {
            let state = if k == pos {
                DoneState::Reached
            } else {
                DoneState::Skipped
            };
            done(&file.waypoints[i], state)
        })
        .collect();
    file.progress.extend(passed);
    true
}

fn apply_progress(
    file: &mut RouteFile,
    action: &ProgressAction,
    unix_ms: u64,
) -> Result<(), StoreError> {
    let find = |id: u32| {
        file.waypoints
            .iter()
            .position(|w| w.id == id)
            .ok_or(StoreError::NotFound)
    };
    match *action {
        ProgressAction::Reset => file.progress.clear(),
        ProgressAction::SetNext { waypoint } => {
            let at = find(waypoint)?;
            let later: Vec<u32> = file.waypoints[at..].iter().map(|w| w.id).collect();
            file.progress.retain(|d| !later.contains(&d.waypoint));
            for w in &file.waypoints[..at] {
                if !file.progress.iter().any(|d| d.waypoint == w.id) {
                    file.progress.push(Done {
                        waypoint: w.id,
                        state: DoneState::Skipped,
                        unix_ms,
                    });
                }
            }
        }
        ProgressAction::Toggle { waypoint } => {
            find(waypoint)?;
            if is_done(file, waypoint) {
                file.progress.retain(|d| d.waypoint != waypoint);
            } else {
                file.progress.push(Done {
                    waypoint,
                    state: DoneState::Reached,
                    unix_ms,
                });
            }
        }
        ProgressAction::Skip { waypoint } => {
            find(waypoint)?;
            if !is_done(file, waypoint) {
                file.progress.push(Done {
                    waypoint,
                    state: DoneState::Skipped,
                    unix_ms,
                });
            }
        }
    }
    Ok(())
}

/// Writes `bytes` to `path` through a temporary file and a rename. The
/// bytes are on the disk before the rename, so after a power cut the name
/// never points to empty content. That takes a few milliseconds: never
/// call it on the game's frame thread.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    use std::io::Write as _;
    let io = |e: std::io::Error| StoreError::Io(format!("{}: {e}", path.display()));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut f = std::fs::File::create(&tmp).map_err(io)?;
    f.write_all(bytes).map_err(io)?;
    f.sync_all().map_err(io)?;
    drop(f);
    #[cfg(test)]
    SYNCED.with(|n| n.set(n.get() + 1));
    std::fs::rename(&tmp, path).map_err(io)?;
    // The rename itself on the disk too (where a folder can be synced).
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        let _ = std::fs::File::open(dir).and_then(|d| d.sync_all());
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// Tests: the files [`write_atomic`] put on the disk on this thread.
    pub(crate) static SYNCED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether files can be made in `dir` (made if missing): a test file is
/// written and removed. A folder under `Program Files`, one Windows'
/// Controlled Folder Access guards or a read-only one fails here; the
/// error says why, without the path (the page shows it to paired devices
/// too).
pub fn writable(dir: &Path) -> Result<(), String> {
    let why = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(dir).map_err(why)?;
    let probe = dir.join(".write-check.tmp");
    std::fs::write(&probe, b"ok").map_err(why)?;
    std::fs::remove_file(&probe).map_err(why)
}

fn to_json<T: Serialize>(value: &T) -> Vec<u8> {
    let mut v = serde_json::to_vec_pretty(value).unwrap_or_default();
    v.push(b'\n');
    v
}

/// The routes, markers and active route, in memory and on disk.
pub struct Store {
    dir: PathBuf,
    routes: BTreeMap<String, StoredRoute>,
    markers: Vec<Marker>,
    active: Option<String>,
    /// The route walked to its end last (saved; see [`DataView`]).
    finished: Option<String>,
    /// The route that stopped being followed by being walked to its end,
    /// until another is chosen: the in-game guide fades it out as such.
    walked_off: Option<String>,
    options: RouteOptions,
    /// [`Store::set_options`] was called once.
    options_set: bool,
    problems: Vec<String>,
    folder_error: Option<String>,
    next_rev: u64,
    /// A later stop of the active route right beside the player, walked
    /// to before the route's next one (route id, waypoint id; not saved).
    detour: Option<Detour>,
    /// Files that are there but could not be read (name as the page shows
    /// it, e.g. `markers.json` or `routes/x.json` → the page's sentence):
    /// never saved over, read again by [`Store::retry_held`].
    held: BTreeMap<String, String>,
    /// When [`Store::retry_held`] last tried them.
    held_tried: Option<Instant>,
}

/// How often [`Store::retry_held`] tries the held files again.
const HELD_RETRY: Duration = Duration::from_secs(10);

impl Store {
    /// Reads the data folder. Never fails: unreadable files are reported
    /// in `problems` and left untouched.
    pub fn open(dir: &Path) -> Store {
        let mut store = Store {
            dir: dir.to_path_buf(),
            routes: BTreeMap::new(),
            markers: Vec::new(),
            active: None,
            finished: None,
            walked_off: None,
            options: RouteOptions::default(),
            options_set: false,
            problems: Vec::new(),
            folder_error: writable(dir).err(),
            next_rev: 1,
            detour: None,
            held: BTreeMap::new(),
            held_tried: None,
        };
        store.load_routes();
        store.load_markers();
        match read_kept(&dir.join("state.json")) {
            Kept::Missing => {}
            Kept::Held(why) => store.hold("state.json", &why),
            Kept::Read(b) => store.take_state(&b),
        }
        store
    }

    fn take_state(&mut self, bytes: &[u8]) {
        match serde_json::from_slice::<StateFile>(bytes) {
            Ok(s) => {
                self.active = s.active.filter(|id| self.routes.contains_key(id));
                self.finished = s.finished.filter(|id| self.routes.contains_key(id));
            }
            Err(e) => self.problems.push(format!("state.json: {e}")),
        }
    }

    /// Marks the file `name` held: it stays as it is, the page says why.
    fn hold(&mut self, name: &str, why: &str) {
        let sentence = crate::kept::held_sentence(name, why);
        if !self.problems.contains(&sentence) {
            self.problems.push(sentence.clone());
        }
        self.held.insert(name.to_string(), sentence);
    }

    /// The file `name` can be read again: its sentence goes from the page.
    fn release(&mut self, name: &str) {
        if let Some(sentence) = self.held.remove(name) {
            self.problems.retain(|p| p != &sentence);
        }
    }

    /// The error for a change that would save over a held file.
    fn held_error(&self, name: &str) -> Option<StoreError> {
        self.held.get(name).map(|s| StoreError::Io(s.clone()))
    }

    /// Tries the held files again, at most every 10 s (the progress
    /// thread calls it). True if one could be read and the data changed.
    pub fn retry_held(&mut self) -> bool {
        if self.held.is_empty() || self.held_tried.is_some_and(|t| t.elapsed() < HELD_RETRY) {
            return false;
        }
        self.held_tried = Some(Instant::now());
        self.retry_held_now()
    }

    /// Tries every held file once. One that can be read again is taken:
    /// markers and routes as at the start (nothing was added to them
    /// meanwhile, as changes to them were refused), the active route only
    /// if none was chosen meanwhile (a choice made since is saved instead).
    fn retry_held_now(&mut self) -> bool {
        let mut changed = false;
        for name in self.held.keys().cloned().collect::<Vec<_>>() {
            if name == "routes" {
                if std::fs::read_dir(self.routes_dir())
                    .is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound)
                {
                    continue;
                }
                self.release(&name);
                changed = true;
                self.load_routes();
                continue;
            }
            let got = read_once(&self.dir.join(&name));
            if matches!(got, Kept::Held(_)) {
                continue;
            }
            self.release(&name);
            changed = true;
            let bytes = match got {
                Kept::Read(b) => Some(b),
                _ => None,
            };
            if name == "markers.json" {
                if let Some(b) = bytes {
                    self.take_markers(&b);
                }
            } else if name == "state.json" {
                if self.active.is_some() || self.finished.is_some() {
                    self.keep_state();
                } else if let Some(b) = bytes {
                    self.take_state(&b);
                }
            } else if let Some(b) = bytes {
                let path = self.dir.join(&name);
                self.take_route(&path, &name, &b);
            }
        }
        changed
    }

    fn routes_dir(&self) -> PathBuf {
        self.dir.join("routes")
    }

    fn route_path(&self, id: &str) -> PathBuf {
        self.routes_dir().join(format!("{id}.json"))
    }

    /// Reads the routes folder; routes already in memory stay as they are.
    fn load_routes(&mut self) {
        let entries = match std::fs::read_dir(self.routes_dir()) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => return self.hold("routes", &e.to_string()),
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        paths.sort();
        for path in paths {
            let shown = format!(
                "routes/{}",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
            let id = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if self.routes.contains_key(&id) {
                continue;
            }
            if !valid_id(&id) {
                self.problems.push(format!(
                    "{shown}: the file name may only use letters, digits, - and _"
                ));
                continue;
            }
            if self.routes.len() >= MAX_ROUTES {
                self.problems
                    .push(format!("{shown}: more than {MAX_ROUTES} routes"));
                continue;
            }
            match read_kept(&path) {
                Kept::Read(b) => self.take_route(&path, &shown, &b),
                Kept::Held(why) => self.hold(&shown, &why),
                Kept::Missing => {}
            }
        }
    }

    /// Takes the route file `path` (`shown` as the page names it) read as
    /// `bytes`; a file that does not parse stays where it is, reported (a
    /// new route never gets its name, see [`Store::new_id`]).
    fn take_route(&mut self, path: &Path, shown: &str, bytes: &[u8]) {
        let id = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        match std::str::from_utf8(bytes)
            .map_err(|e| format!("not UTF-8 text ({e})"))
            .and_then(Self::parse_route_file)
        {
            Ok(file) => {
                let rev = self.take_rev();
                self.routes.insert(
                    id,
                    StoredRoute {
                        rev,
                        file,
                        chosen: None,
                    },
                );
            }
            Err(e) => self.problems.push(format!("{shown}: {e}")),
        }
    }

    /// Parses and checks a stored or imported route file.
    pub(crate) fn parse_route_file(text: &str) -> Result<RouteFile, String> {
        let file: RouteFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.format != ROUTE_FORMAT {
            return Err(format!("not a route file (format {:?})", file.format));
        }
        if file.version > FORMAT_VERSION {
            return Err(format!(
                "made by a newer Wayfarer’s Codex (version {})",
                file.version
            ));
        }
        let (name, radius_m, waypoints) =
            clean_route(&file.name, file.radius_m, &file.waypoints, 0)
                .map_err(|e| e.to_string())?;
        let ids: Vec<u32> = waypoints.iter().map(|w| w.id).collect();
        let mut progress = file.progress;
        progress.retain(|d| ids.contains(&d.waypoint));
        let quest = clean_text("the route's quest", &file.quest, MAX_NAME_CHARS)
            .map_err(|e| e.to_string())?;
        Ok(RouteFile {
            format: ROUTE_FORMAT.into(),
            version: FORMAT_VERSION,
            name,
            radius_m,
            waypoints,
            progress,
            for_death: file.for_death,
            quest,
        })
    }

    fn load_markers(&mut self) {
        match read_kept(&self.dir.join("markers.json")) {
            Kept::Missing => {}
            Kept::Held(why) => self.hold("markers.json", &why),
            Kept::Read(b) => self.take_markers(&b),
        }
    }

    /// Takes `markers.json` read as `bytes`. One that does not parse (also
    /// text in another encoding than UTF-8) is set aside first, as the
    /// next save would overwrite it.
    fn take_markers(&mut self, bytes: &[u8]) {
        let path = self.dir.join("markers.json");
        let parsed = serde_json::from_slice::<MarkersFile>(bytes)
            .map_err(|e| e.to_string())
            .and_then(|f| {
                if f.format != MARKERS_FORMAT {
                    return Err(format!("not a markers file (format {:?})", f.format));
                }
                Ok(f.markers)
            });
        match parsed {
            Ok(markers) => {
                let mut seen = std::collections::BTreeSet::new();
                for m in markers.iter().take(MAX_MARKERS) {
                    match clean_marker(m) {
                        Ok(m) if m.id != 0 && seen.insert(m.id) => self.markers.push(m),
                        Ok(_) => self
                            .problems
                            .push(format!("markers.json: duplicate marker id {}", m.id)),
                        Err(e) => self.problems.push(format!("markers.json: {e}")),
                    }
                }
            }
            Err(e) => {
                // Keep the unreadable file: the next save would overwrite
                // it, so set it aside first.
                let aside = self.dir.join("markers.json.unreadable");
                let _ = std::fs::rename(&path, &aside);
                self.problems.push(format!(
                    "markers.json: {e} (kept as markers.json.unreadable)"
                ));
            }
        }
    }

    fn take_rev(&mut self) -> u64 {
        self.next_rev += 1;
        self.next_rev
    }

    /// Why the data folder cannot be written, if it cannot.
    pub fn folder_error(&self) -> Option<&str> {
        self.folder_error.as_deref()
    }

    pub fn view(&self) -> DataView {
        DataView {
            routes: self
                .routes
                .iter()
                .map(|(id, r)| r.view(id, self.options))
                .collect(),
            markers: self.markers.clone(),
            active: self.active.clone(),
            finished: self.finished.clone(),
            radius_default_m: DEFAULT_RADIUS_M,
            problems: self.problems.clone(),
            folder_error: self.folder_error.clone(),
        }
    }

    pub fn route(&self, id: &str) -> Option<Route> {
        self.routes.get(id).map(|r| r.view(id, self.options))
    }

    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// The active route's next waypoint, if there is one.
    /// The route being followed, if any (also when all of it is reached).
    pub fn active_id(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// The route the in-game guide is on: the one followed, else the one
    /// just walked to its end.
    pub fn guide_route(&self) -> Option<&str> {
        self.active.as_deref().or(self.walked_off.as_deref())
    }

    /// The later stops of the active route with items still to pick up,
    /// past its next one (route id, waypoint): the ones a detour may take
    /// ([`Store::set_detour`]). None while the next one goes first
    /// whatever is near ([`StoredRoute::next_is_fixed`]).
    pub fn detour_candidates(&self) -> Vec<(String, Waypoint)> {
        let Some(id) = self.active.as_deref() else {
            return Vec::new();
        };
        let Some(stored) = self.routes.get(id).filter(|r| !r.next_is_fixed()) else {
            return Vec::new();
        };
        let file = &stored.file;
        let Some(next) = next_index(file) else {
            return Vec::new();
        };
        file.waypoints[next + 1..]
            .iter()
            .filter(|w| !w.items.is_empty() && !is_done(file, w.id))
            .map(|w| (id.to_string(), w.clone()))
            .collect()
    }

    /// The active route's next stop by its own order, whatever detour is
    /// taken.
    pub fn route_next_waypoint(&self) -> Option<Waypoint> {
        let file = &self.routes.get(self.active.as_deref()?)?.file;
        file.waypoints.get(next_index(file)?).cloned()
    }

    /// The detour taken, if any.
    pub fn detour(&self) -> Option<&(String, u32)> {
        let d = self.detour.as_ref()?;
        let file = &self.routes.get(self.active.as_deref()?)?.file;
        (self.active.as_ref() == Some(&d.stop.0) && detour_index(file, d).is_some())
            .then_some(&d.stop)
    }

    /// The player is elsewhere (a load, fast travel, a death): whatever
    /// lies beside them there is looked at afresh.
    pub fn end_detour(&mut self) {
        self.detour = None;
    }

    /// Walks to a later stop of the active route first (`None`: the
    /// route's order again). The route itself does not change. Refused
    /// before a stop that goes first (chosen while this one was looked
    /// for). True when the stop walked to changed.
    pub fn set_detour(&mut self, detour: Option<(String, u32)>) -> bool {
        let was = self.detour().cloned();
        self.detour = detour.and_then(|stop| {
            let stored = self.routes.get(&stop.0).filter(|r| !r.next_is_fixed())?;
            let over = next_id(&stored.file)?;
            Some(Detour { stop, over })
        });
        self.detour() != was.as_ref()
    }

    /// The player put `waypoint` of route `id` first: a nearby stop taken
    /// before it ends, and none is taken until it is done or another one
    /// is chosen. The place of a death says so by itself.
    fn choose(&mut self, id: &str, waypoint: u32) {
        self.detour.take_if(|d| d.stop.0 == id);
        if let Some(r) = self.routes.get_mut(id)
            && r.file
                .waypoints
                .iter()
                .any(|w| w.id == waypoint && !w.death)
        {
            r.chosen = Some(waypoint);
        }
    }

    /// The stop walked to: the detour while it is still to be picked up,
    /// else the route's next one.
    fn current_index(&self, id: &str, file: &RouteFile) -> Option<usize> {
        self.detour
            .as_ref()
            .filter(|d| d.stop.0 == id)
            .and_then(|d| detour_index(file, d))
            .or_else(|| next_index(file))
    }

    pub fn next_waypoint(&self) -> Option<NextWaypoint> {
        let id = self.active.as_deref()?;
        let stored = self.routes.get(id)?;
        let index = self.current_index(id, &stored.file)?;
        let first = next_index(&stored.file)?;
        let detour = index != first;
        let mut waypoint = stored.file.waypoints[index].clone();
        // A travel mark only for the leg it was made for (a death waypoint
        // put in before it is another leg).
        let before = index.checked_sub(1).map(|i| &stored.file.waypoints[i]);
        if waypoint.travel_fits(before).is_none() {
            waypoint.travel = None;
        }
        // On a detour the route's order goes on afterwards: no legs after.
        let onward = stored.file.waypoints[if detour {
            stored.file.waypoints.len()
        } else {
            index + 1
        }..]
            .iter()
            .filter(|w| !is_done(&stored.file, w.id))
            .take_while(|w| w.map == waypoint.map)
            .take(ONWARD)
            .cloned()
            .collect();
        Some(NextWaypoint {
            route: id.to_string(),
            index,
            total: stored.file.waypoints.len(),
            waypoint,
            onward,
            before: detour.then(|| stored.file.waypoints[first].id),
        })
    }

    /// The active route's waypoint ticked off last, if it was reached
    /// (not skipped, not put back), with the route's reach radius: the
    /// way to the next one may go on round it (stage 31,
    /// `navigate::Corner`).
    pub fn just_reached(&self) -> Option<crate::navigate::Reached> {
        let id = self.active.as_deref()?;
        let file = &self.routes.get(id)?.file;
        let last = file.progress.last()?;
        (last.state == DoneState::Reached).then_some(crate::navigate::Reached {
            waypoint: last.waypoint,
            radius_m: file.radius_m,
        })
    }

    fn save_route(&self, id: &str, file: &RouteFile) -> Result<(), StoreError> {
        write_atomic(&self.route_path(id), &to_json(file))
    }

    fn save_markers(&self, markers: &[Marker]) -> Result<(), StoreError> {
        let file = MarkersFile {
            format: MARKERS_FORMAT.into(),
            version: FORMAT_VERSION,
            markers: markers.to_vec(),
        };
        write_atomic(&self.dir.join("markers.json"), &to_json(&file))
    }

    fn save_state(&self, active: Option<&str>, finished: Option<&str>) -> Result<(), StoreError> {
        if self.held.contains_key("state.json") {
            // Kept in memory: the file is not saved over (the page says so).
            return Ok(());
        }
        let file = StateFile {
            active: active.map(String::from),
            finished: finished.map(String::from),
        };
        write_atomic(&self.dir.join("state.json"), &to_json(&file))
    }

    /// A free id for a new route named `name`, never the name of a file
    /// already in the routes folder (readable or not).
    fn new_id(&self, name: &str) -> String {
        let base = slug(name);
        let free = |id: &str| !self.routes.contains_key(id) && !self.route_path(id).exists();
        if free(&base) {
            return base;
        }
        (2..)
            .map(|n| format!("{base}-{n}"))
            .find(|id| free(id))
            .unwrap_or(base)
    }

    /// Creates a route, empty or from an imported file. Progress in an
    /// import is dropped.
    pub fn create_route(&mut self, new: &NewRoute) -> Result<Route, StoreError> {
        if let Some(f) = &new.format
            && f != ROUTE_FORMAT
        {
            return invalid(format!("not a route file (format {f:?})"));
        }
        if new.version.is_some_and(|v| v > FORMAT_VERSION) {
            return invalid("made by a newer Wayfarer’s Codex");
        }
        if self.routes.len() >= MAX_ROUTES {
            return invalid(format!("at most {MAX_ROUTES} routes"));
        }
        let (name, radius_m, mut waypoints) =
            clean_route(&new.name, new.radius_m, &new.waypoints, 0)?;
        // A death is the player's own: never one from a file.
        waypoints.iter_mut().for_each(|w| w.death = false);
        let quest = clean_text("the route's quest", &new.quest, MAX_NAME_CHARS)?;
        let id = self.new_id(&name);
        let file = RouteFile {
            format: ROUTE_FORMAT.into(),
            version: FORMAT_VERSION,
            name,
            radius_m,
            waypoints,
            progress: Vec::new(),
            for_death: false,
            quest,
        };
        self.save_route(&id, &file)?;
        let rev = self.take_rev();
        let stored = StoredRoute {
            rev,
            file,
            chosen: None,
        };
        let view = stored.view(&id, self.options);
        self.routes.insert(id, stored);
        Ok(view)
    }

    /// Replaces a route's name, radius and waypoints. Progress of waypoints
    /// that still exist is kept.
    pub fn update_route(&mut self, id: &str, edit: &RouteEdit) -> Result<Route, StoreError> {
        let current = self.routes.get(id).ok_or(StoreError::NotFound)?;
        if current.rev != edit.rev {
            return Err(StoreError::Conflict);
        }
        let highest = current
            .file
            .waypoints
            .iter()
            .map(|w| w.id)
            .max()
            .unwrap_or(0);
        let (name, radius_m, waypoints) =
            clean_route(&edit.name, edit.radius_m, &edit.waypoints, highest)?;
        let quest = match &edit.quest {
            Some(q) => Some(clean_text("the route's quest", q, MAX_NAME_CHARS)?),
            None => None,
        };
        let mut file = current.file.clone();
        if let Some(q) = quest {
            file.quest = q;
        }
        let ids: Vec<u32> = waypoints.iter().map(|w| w.id).collect();
        file.progress.retain(|d| ids.contains(&d.waypoint));
        // A name of the player's own: the route is theirs to keep.
        file.for_death &= file.name == name;
        (file.name, file.radius_m, file.waypoints) = (name, radius_m, waypoints);
        self.save_route(id, &file)?;
        let rev = self.take_rev();
        let stored = self.routes.get_mut(id).ok_or(StoreError::NotFound)?;
        let firsts = |f: &RouteFile| [next_id(f), next_own_id(f)];
        let was = firsts(&stored.file);
        // Taken out: its id may be another stop's later.
        stored.chosen = stored.chosen.filter(|c| ids.contains(c));
        (stored.rev, stored.file) = (rev, file);
        let view = stored.view(id, self.options);
        if edit.by_hand {
            let now = firsts(&stored.file);
            let put = now.into_iter().zip(was).filter(|(n, w)| n != w);
            for first in put.filter_map(|(n, _)| n) {
                self.choose(id, first);
            }
        }
        Ok(view)
    }

    /// Puts waypoints where `to` says they belong (an item an older list had
    /// at a wrong spot). Nothing else of a route changes. How many moved.
    pub fn move_waypoints(
        &mut self,
        to: impl Fn(&Waypoint) -> Option<[f32; 2]>,
    ) -> Result<usize, StoreError> {
        let ids: Vec<String> = self.routes.keys().cloned().collect();
        let mut moved = 0;
        for id in ids {
            let mut file = match self.routes.get(&id) {
                Some(r) if r.file.waypoints.iter().any(|w| to(w).is_some()) => r.file.clone(),
                _ => continue,
            };
            for w in &mut file.waypoints {
                if let Some([x, y]) = to(w) {
                    (w.x, w.y) = (x, y);
                    moved += 1;
                }
            }
            self.save_route(&id, &file)?;
            let rev = self.take_rev();
            if let Some(stored) = self.routes.get_mut(&id) {
                (stored.rev, stored.file) = (rev, file);
            }
        }
        Ok(moved)
    }

    /// Deletes a route. Its file is kept as `routes/<id>.json.deleted` (the
    /// last deleted one with that id), so a slip can be undone by hand.
    pub fn delete_route(&mut self, id: &str) -> Result<(), StoreError> {
        if !self.routes.contains_key(id) {
            return Err(StoreError::NotFound);
        }
        let path = self.route_path(id);
        let mut aside = path.as_os_str().to_owned();
        aside.push(".deleted");
        std::fs::rename(&path, PathBuf::from(aside))
            .map_err(|e| StoreError::Io(format!("{}: {e}", path.display())))?;
        self.routes.remove(id);
        self.forget(id);
        Ok(())
    }

    /// The folder all of it is kept in.
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    /// A route's rev and file.
    pub(crate) fn route_file(&self, id: &str) -> Option<(u64, RouteFile)> {
        self.routes.get(id).map(|r| (r.rev, r.file.clone()))
    }

    /// One waypoint of a partner's, checked as an imported one is.
    pub(crate) fn clean_waypoint(w: &Waypoint) -> Option<Waypoint> {
        let (_, _, all) = clean_route("", DEFAULT_RADIUS_M, std::slice::from_ref(w), 0).ok()?;
        all.into_iter().next()
    }

    /// The shared route's waypoints ([`crate::together`]), as they are
    /// with the partner's changes.
    pub(crate) fn put_waypoints(
        &mut self,
        id: &str,
        waypoints: Vec<Waypoint>,
    ) -> Result<(), StoreError> {
        let stored = self.routes.get(id).ok_or(StoreError::NotFound)?;
        let edit = RouteEdit {
            rev: stored.rev,
            name: stored.file.name.clone(),
            radius_m: stored.file.radius_m,
            waypoints,
            quest: None,
            by_hand: false,
        };
        self.update_route(id, &edit).map(|_| ())
    }

    /// The route followed, for the co-op partners: with what is reached of
    /// it, without the places of the player's own deaths.
    pub fn followed_for_partners(&self) -> Option<crate::coop::Followed> {
        let mut file = self.routes.get(self.active.as_deref()?)?.file.clone();
        file.waypoints.retain(|w| !w.death);
        file.progress
            .retain(|d| file.waypoints.iter().any(|w| w.id == d.waypoint));
        file.for_death = false;
        let next = self.next_waypoint().filter(|n| !n.waypoint.death);
        Some(crate::coop::Followed {
            next: next.map(|n| n.waypoint.id),
            file,
            together: false,
            id: self.active.clone().unwrap_or_default(),
        })
    }

    /// The route as a file to share: no progress.
    pub fn export_route(&self, id: &str) -> Result<Vec<u8>, StoreError> {
        let mut file = self
            .routes
            .get(id)
            .ok_or(StoreError::NotFound)?
            .file
            .clone();
        file.progress.clear();
        file.waypoints.retain(|w| !w.death);
        file.for_death = false;
        Ok(to_json(&file))
    }

    /// File name for an export: the route's name, as an id would be.
    pub fn export_file_name(&self, id: &str) -> Result<String, StoreError> {
        let r = self.routes.get(id).ok_or(StoreError::NotFound)?;
        Ok(format!("{}.route.json", slug(&r.file.name)))
    }

    pub fn set_active(&mut self, id: Option<&str>) -> Result<(), StoreError> {
        if id.is_some_and(|id| !self.routes.contains_key(id)) {
            return Err(StoreError::NotFound);
        }
        self.save_state(id, None)?;
        if self.active.as_deref() != id {
            self.end_detour();
        }
        self.active = id.map(String::from);
        self.finished = None;
        self.walked_off = None;
        Ok(())
    }

    pub fn progress(
        &mut self,
        id: &str,
        action: &ProgressAction,
        unix_ms: u64,
    ) -> Result<Route, StoreError> {
        let stored = self.routes.get(id).ok_or(StoreError::NotFound)?;
        // "Make next" on the route's next stop only ends what is taken
        // before it: stops done early or skipped keep their marks.
        if let ProgressAction::SetNext { waypoint } = *action
            && next_id(&stored.file) == Some(waypoint)
        {
            let view = stored.view(id, self.options);
            self.choose(id, waypoint);
            return Ok(view);
        }
        let mut file = stored.file.clone();
        let was_walking = next_index(&file).is_some();
        apply_progress(&mut file, action, unix_ms)?;
        let died = drop_passed_death(&mut file);
        self.save_route(id, &file)?;
        // Walking a finished route again follows it again.
        if matches!(action, ProgressAction::Reset)
            && self.active.is_none()
            && self.finished.as_deref() == Some(id)
        {
            self.set_active(Some(id))?;
        }
        let rev = died.then(|| self.take_rev());
        let stored = self.routes.get_mut(id).ok_or(StoreError::NotFound)?;
        stored.file = file;
        stored.rev = rev.unwrap_or(stored.rev);
        let view = stored.view(id, self.options);
        match *action {
            ProgressAction::SetNext { waypoint } => self.choose(id, waypoint),
            // Walked again from the start: nothing chosen on this walk.
            ProgressAction::Reset => stored.chosen = None,
            _ => {}
        }
        self.settle(id, was_walking, died);
        Ok(view)
    }

    /// Stops following `id` and remembers it as walked to its end.
    fn retire(&mut self, id: &str) {
        self.active = None;
        self.finished = Some(id.to_string());
        self.walked_off = Some(id.to_string());
        self.keep_state();
    }

    /// Drops every mention of a route that is gone.
    fn forget(&mut self, id: &str) {
        let gone = |r: &Option<String>| r.as_deref() == Some(id);
        if gone(&self.walked_off) {
            self.walked_off = None;
        }
        if gone(&self.active) || gone(&self.finished) {
            if gone(&self.active) {
                self.active = None;
            }
            if gone(&self.finished) {
                self.finished = None;
            }
            self.keep_state();
        }
    }

    /// Saves the state; a failure is told on the page.
    fn keep_state(&mut self) {
        if let Err(e) = self.save_state(self.active.as_deref(), self.finished.as_deref()) {
            self.problem(e);
        }
    }

    fn problem(&mut self, e: StoreError) {
        let msg = e.to_string();
        if !self.problems.contains(&msg) {
            self.problems.push(msg);
        }
    }

    /// Removes a route made for a death waypoint alone, once that is gone:
    /// nothing of the player's is in it.
    fn remove_death_route(&mut self, id: &str) {
        let empty = self
            .routes
            .get(id)
            .is_some_and(|r| r.file.for_death && r.file.waypoints.is_empty());
        if empty {
            if let Err(e) = std::fs::remove_file(self.route_path(id)) {
                self.problem(StoreError::Io(e.to_string()));
            }
            self.routes.remove(id);
            let was = self.active.as_deref() == Some(id);
            if was {
                self.active = None;
                self.walked_off = Some(id.to_string());
                self.keep_state();
            }
        }
    }

    /// After progress on route `id`: the route made for a death goes with
    /// its death waypoint (`died`), and, hiding passed waypoints, a route
    /// that was just walked to its end is no longer followed.
    fn settle(&mut self, id: &str, was_walking: bool, died: bool) {
        if died {
            self.remove_death_route(id);
        }
        if was_walking
            && self.options.hide_passed
            && self.active.as_deref() == Some(id)
            && self.routes.get(id).is_some_and(|r| walked(&r.file))
        {
            self.retire(id);
        }
    }

    /// Takes the player's choices for the routes. Switching the death
    /// waypoint off removes it; switching the hiding on (and the first
    /// call after a start) lets a followed route that is walked go.
    /// True when something a page shows changed.
    pub fn set_options(&mut self, options: RouteOptions) -> bool {
        let first = !std::mem::replace(&mut self.options_set, true);
        let was = std::mem::replace(&mut self.options, options);
        let mut changed = was != options;
        if !options.death_waypoint {
            changed |= self.remove_death_waypoints(None).is_some();
        }
        if options.hide_passed
            && (first || !was.hide_passed)
            && let Some(id) = self.active.clone()
            && self.routes.get(&id).is_some_and(|r| walked(&r.file))
        {
            self.retire(&id);
            changed = true;
        }
        changed
    }

    pub fn options(&self) -> RouteOptions {
        self.options
    }

    /// Removes the death waypoint from whatever route has it; routes made
    /// for it alone go too, but `keep`. The highest waypoint id removed.
    fn remove_death_waypoints(&mut self, keep: Option<&str>) -> Option<u32> {
        let with: Vec<String> = self
            .routes
            .iter()
            .filter(|(_, r)| r.file.waypoints.iter().any(|w| w.death))
            .map(|(id, _)| id.clone())
            .collect();
        let mut highest = None;
        for id in with {
            let rev = self.take_rev();
            let Some(stored) = self.routes.get_mut(&id) else {
                continue;
            };
            let gone: Vec<u32> = stored
                .file
                .waypoints
                .iter()
                .filter(|w| w.death)
                .map(|w| w.id)
                .collect();
            highest = highest.max(gone.iter().copied().max());
            stored.file.waypoints.retain(|w| !w.death);
            stored.file.progress.retain(|d| !gone.contains(&d.waypoint));
            stored.rev = rev;
            let file = stored.file.clone();
            if let Err(e) = self.save_route(&id, &file) {
                self.problem(e);
            }
            if keep != Some(id.as_str()) {
                self.remove_death_route(&id);
            }
        }
        highest
    }

    /// The place of the last death becomes the next waypoint of the route
    /// followed, in place of an earlier one; with no route followed, of a
    /// new quick route. False when the setting is off.
    pub fn set_death_waypoint(&mut self, spot: &crate::death::Spot) -> Result<bool, StoreError> {
        if !self.options.death_waypoint {
            return Ok(false);
        }
        check_point("the place of death", spot.x, spot.y)?;
        let followed = self.active.clone();
        // Ids are not used again: the guide tells waypoints apart by them.
        let old = self.remove_death_waypoints(followed.as_deref());
        let id = match followed {
            Some(id) => id,
            None => self.death_route()?,
        };
        let mut file = self
            .routes
            .get(&id)
            .ok_or(StoreError::NotFound)?
            .file
            .clone();
        if file.waypoints.len() >= MAX_WAYPOINTS {
            return invalid("the route is full");
        }
        let highest = file.waypoints.iter().map(|w| w.id).max();
        let name = if spot.runes {
            DEATH_RUNES_NAME
        } else {
            DEATH_NAME
        };
        let waypoint = Waypoint {
            id: highest.max(old).unwrap_or(0) + 1,
            name: name.into(),
            x: spot.x,
            y: spot.y,
            map: spot.map,
            h: spot.h.filter(|h| (HEIGHT_MIN..=HEIGHT_MAX).contains(h)),
            dungeon: spot.dungeon.clone().filter(|d| dungeon_id(d).is_some()),
            grace: None,
            note: String::new(),
            items: Vec::new(),
            death: true,
            travel: None,
            needs: String::new(),
        };
        let at = next_index(&file).unwrap_or(file.waypoints.len());
        file.waypoints.insert(at, waypoint);
        self.save_route(&id, &file)?;
        let rev = self.take_rev();
        if let Some(stored) = self.routes.get_mut(&id) {
            (stored.rev, stored.file) = (rev, file);
        }
        Ok(true)
    }

    /// A new quick route for a death waypoint, followed. The route walked
    /// last stays remembered.
    fn death_route(&mut self) -> Result<String, StoreError> {
        let taken = |name: &str| self.routes.values().any(|r| r.file.name == name);
        let name = std::iter::once(QUICK_ROUTE_NAME.to_string())
            .chain((2..).map(|n| format!("{QUICK_ROUTE_NAME} {n}")))
            .find(|n| !taken(n))
            .unwrap_or_else(|| QUICK_ROUTE_NAME.into());
        let finished = self.finished.clone();
        let id = self
            .create_route(&NewRoute {
                quest: String::new(),
                format: None,
                version: None,
                name,
                radius_m: DEFAULT_RADIUS_M,
                waypoints: Vec::new(),
            })?
            .id;
        if let Some(r) = self.routes.get_mut(&id) {
            r.file.for_death = true;
        }
        self.save_state(Some(&id), finished.as_deref())?;
        self.active = Some(id.clone());
        self.walked_off = None;
        Ok(id)
    }

    /// Ticks off waypoints of the active route at the player's live point
    /// on `map`. True when the progress changed (and was saved).
    pub fn observe(&mut self, map: MapName, x: f32, y: f32, unix_ms: u64) -> bool {
        self.observe_at(map, x, y, Height::default(), unix_ms)
    }

    /// [`Store::observe`] with the player's height. A waypoint with
    /// a known elevation is reached on its own floor (see [`Height`]).
    pub fn observe_at(
        &mut self,
        map: MapName,
        x: f32,
        y: f32,
        height: Height,
        unix_ms: u64,
    ) -> bool {
        self.observe_looks(
            map,
            [x, y],
            height,
            &Looks {
                items: &|w| {
                    if w.items.is_empty() {
                        ItemState::NotItem
                    } else {
                        ItemState::Left
                    }
                },
                walked: &|_| true,
                stands: &|_| None,
            },
            unix_ms,
        )
    }

    /// The route followed, as it is now.
    pub fn followed(&self) -> Option<Followed> {
        let route = self.active.clone()?;
        let file = self.routes.get(&route)?.file.clone();
        Some(Followed { route, file })
    }

    /// [`Store::observe_at`] with what is known of the waypoints' items
    /// and of the walk to them (stage 71).
    pub fn observe_looks(
        &mut self,
        map: MapName,
        at: [f32; 2],
        height: Height,
        looks: &Looks,
        unix_ms: u64,
    ) -> bool {
        let Some(seen) = self.followed() else {
            return false;
        };
        seen.look(map, at, height, looks, unix_ms)
            .is_some_and(|new| self.keep_look(&seen, new))
    }

    /// Writes what a look at `seen` found. False, and nothing written,
    /// when another route is followed by now or the route was changed
    /// (edited, ticked off by hand): the next look starts from that.
    pub fn keep_look(&mut self, seen: &Followed, new: Progressed) -> bool {
        let same = self.active.as_deref() == Some(&seen.route)
            && self
                .routes
                .get(&seen.route)
                .is_some_and(|s| s.file == seen.file);
        if same {
            let was_walking = next_index(&seen.file).is_some();
            self.keep_progress(&seen.route, new.file, was_walking);
        }
        same
    }

    /// Takes in a route's file after progress made while playing.
    fn keep_progress(&mut self, id: &str, mut file: RouteFile, was_walking: bool) {
        let died = drop_passed_death(&mut file);
        // Progress counts even if the disk is full; the page shows why it
        // was not saved.
        if let Err(e) = self.save_route(id, &file) {
            self.problem(e);
        }
        let rev = died.then(|| self.take_rev());
        if let Some(stored) = self.routes.get_mut(id) {
            stored.file = file;
            stored.rev = rev.unwrap_or(stored.rev);
        }
        self.settle(id, was_walking, died);
    }

    /// The active route's next waypoint when it was put on a Site of
    /// Grace: the route, the waypoint and the grace's flag.
    pub fn next_grace(&self) -> Option<(String, u32, u32)> {
        let next = self.next_waypoint()?;
        Some((next.route, next.waypoint.id, next.waypoint.grace?))
    }

    /// Ticks off `waypoint` of the active route `route` if it is still
    /// the next one (its grace was lit). True when the progress changed.
    pub fn reach_next(&mut self, route: &str, waypoint: u32, unix_ms: u64) -> bool {
        if self.active.as_deref() != Some(route) {
            return false;
        }
        let Some(stored) = self.routes.get(route) else {
            return false;
        };
        let mut file = stored.file.clone();
        if next_index(&file).map(|i| file.waypoints[i].id) != Some(waypoint) {
            return false;
        }
        file.progress.push(Done {
            waypoint,
            state: DoneState::Reached,
            unix_ms,
        });
        self.keep_progress(route, file, true);
        true
    }

    pub fn add_marker(&mut self, marker: &Marker) -> Result<Marker, StoreError> {
        // A held markers.json: read it again first, never save over it.
        if self.held.contains_key("markers.json") {
            self.held_tried = Some(Instant::now());
            self.retry_held_now();
        }
        if let Some(e) = self.held_error("markers.json") {
            return Err(e);
        }
        if self.markers.len() >= MAX_MARKERS {
            return invalid(format!("at most {MAX_MARKERS} markers"));
        }
        let mut m = clean_marker(marker)?;
        m.id = self.markers.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        let mut markers = self.markers.clone();
        markers.push(m.clone());
        self.save_markers(&markers)?;
        self.markers = markers;
        Ok(m)
    }

    pub fn update_marker(&mut self, id: u32, marker: &Marker) -> Result<Marker, StoreError> {
        let at = self
            .markers
            .iter()
            .position(|m| m.id == id)
            .ok_or(StoreError::NotFound)?;
        let mut m = clean_marker(marker)?;
        m.id = id;
        let mut markers = self.markers.clone();
        markers[at] = m.clone();
        self.save_markers(&markers)?;
        self.markers = markers;
        Ok(m)
    }

    pub fn delete_marker(&mut self, id: u32) -> Result<(), StoreError> {
        let at = self
            .markers
            .iter()
            .position(|m| m.id == id)
            .ok_or(StoreError::NotFound)?;
        let mut markers = self.markers.clone();
        markers.remove(at);
        self.save_markers(&markers)?;
        self.markers = markers;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder in the build's target folder, next to the test
    /// binary (not in the system temp folder).
    fn temp_dir(name: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join("codex-store-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn wp(name: &str, x: f32, y: f32) -> Waypoint {
        Waypoint {
            id: 0,
            name: name.into(),
            x,
            y,
            map: MapName::Overworld,
            h: None,
            dungeon: None,
            grace: None,
            note: String::new(),
            items: Vec::new(),
            death: false,
            travel: None,
            needs: String::new(),
        }
    }

    #[test]
    fn later_travel_requires_the_unlock_before_its_destination() {
        let mut w = vec![
            wp("Grace", 1., 1.),
            wp("Boss", 2., 2.),
            wp("A", 3., 3.),
            wp("B", 4., 4.),
        ];
        for (i, stop) in w.iter_mut().enumerate() {
            stop.id = (i + 1) as u32;
        }
        w[3].travel = Some(Travel {
            grace: 7,
            foot_m: 10.,
            after: 3,
            unlocks: vec![1, 2],
        });
        let clean = |points: &[Waypoint]| clean_route("test", 12., points, 0).unwrap().2;
        assert_eq!(clean(&w)[3].travel, w[3].travel);
        for i in 0..2 {
            let mut edited = w.clone();
            let dependency = edited.remove(i);
            assert!(clean(&edited)[2].travel.is_none());
            edited.push(dependency);
            assert!(clean(&edited)[2].travel.is_none());
        }
    }

    #[test]
    fn a_travel_mark_stays_with_its_leg_and_old_routes_read_without_one() {
        let dir = temp_dir("travel-mark");
        let mut s = Store::open(&dir);
        let r = s
            .create_route(&new_route(
                "T",
                vec![wp("a", 1.0, 1.0), wp("b", 2.0, 2.0), wp("c", 3.0, 3.0)],
            ))
            .unwrap();
        assert!(
            r.waypoints.iter().all(|w| w.travel.is_none()),
            "none without one"
        );
        // Best order marks c, reached from b by travel.
        let mut w = r.waypoints.clone();
        w[2].travel = Some(Travel {
            grace: 160000,
            foot_m: 85.0,
            unlocks: vec![],
            after: w[1].id,
        });
        let edit = |rev, waypoints| RouteEdit {
            quest: None,
            rev,
            name: "T".into(),
            radius_m: 12.0,
            waypoints,
            by_hand: false,
        };
        let e = s.update_route(&r.id, &edit(r.rev, w)).unwrap();
        assert_eq!(
            e.waypoints[2].travel.as_ref().map(|t| t.grace),
            Some(160000)
        );
        // Written as an added field, and read back.
        let text =
            std::fs::read_to_string(dir.join("routes").join(format!("{}.json", r.id))).unwrap();
        assert!(text.contains("\"travel\""), "{text}");
        assert_eq!(
            Store::open(&dir).route(&r.id).unwrap().waypoints[2].travel,
            e.waypoints[2].travel
        );
        // Renamed, the leg the same: kept. Then reordered (c after a): gone.
        let mut w = e.waypoints.clone();
        w[0].name = "first".into();
        let e = s.update_route(&r.id, &edit(e.rev, w)).unwrap();
        assert!(e.waypoints[2].travel.is_some());
        let mut w = e.waypoints.clone();
        w.swap(1, 2);
        let e = s.update_route(&r.id, &edit(e.rev, w)).unwrap();
        assert!(e.waypoints.iter().all(|w| w.travel.is_none()));
        // A waypoint put in before it, or the one before deleted: gone too.
        let mut w = e.waypoints.clone();
        w[1].travel = Some(Travel {
            grace: 1,
            foot_m: 10.0,
            unlocks: vec![],
            after: w[0].id,
        });
        let e = s.update_route(&r.id, &edit(e.rev, w)).unwrap();
        assert!(e.waypoints[1].travel.is_some());
        let mut w = e.waypoints.clone();
        w.remove(0);
        let e = s.update_route(&r.id, &edit(e.rev, w)).unwrap();
        assert!(e.waypoints[0].travel.is_none());
        // A mark that is no grace and a walk is refused.
        let mut w = e.waypoints.clone();
        w[1].travel = Some(Travel {
            grace: 0,
            foot_m: 10.0,
            unlocks: vec![],
            after: w[0].id,
        });
        assert!(s.update_route(&r.id, &edit(e.rev, w)).is_err());
        // A waypoint of an older file (no field) and one with a field this
        // version does not know (the way 0.5.6 reads a mark) both read.
        let old: Waypoint = serde_json::from_str(r#"{"id":1,"name":"x","x":1,"y":2}"#).unwrap();
        assert_eq!(old.travel, None);
        let newer: Waypoint = serde_json::from_str(
            r#"{"id":1,"x":1,"y":2,"travel":{"grace":5,"foot_m":3},"later":{"a":1}}"#,
        )
        .unwrap();
        assert_eq!(
            newer.travel,
            Some(Travel {
                grace: 5,
                foot_m: 3.0,
                unlocks: vec![],
                after: 0
            })
        );
        // The guide's next waypoint: only a mark that fits its leg.
        // (The route's first: after 0.)
        let mut w = e.waypoints.clone();
        w[0].travel = Some(Travel {
            grace: 7,
            foot_m: 10.0,
            unlocks: vec![],
            after: 0,
        });
        let e = s.update_route(&r.id, &edit(e.rev, w)).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        let n = s.next_waypoint().unwrap();
        assert_eq!(
            (n.waypoint.id, n.waypoint.travel.map(|t| t.grace)),
            (e.waypoints[0].id, Some(7))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn new_route(name: &str, waypoints: Vec<Waypoint>) -> NewRoute {
        NewRoute {
            quest: String::new(),
            format: None,
            version: None,
            name: name.into(),
            radius_m: DEFAULT_RADIUS_M,
            waypoints,
        }
    }

    fn line_route() -> Vec<Waypoint> {
        // Five waypoints 100 m apart, west to east.
        (0..5)
            .map(|i| wp(&format!("w{i}"), 1000.0 + 100.0 * i as f32, 2000.0))
            .collect()
    }

    fn states(r: &Route) -> Vec<&'static str> {
        r.waypoints
            .iter()
            .map(|w| {
                match r
                    .progress
                    .iter()
                    .find(|d| d.waypoint == w.id)
                    .map(|d| d.state)
                {
                    Some(DoneState::Reached) => "R",
                    Some(DoneState::Skipped) => "S",
                    None => ".",
                }
            })
            .collect()
    }

    #[test]
    fn create_edit_reload_and_delete() {
        let dir = temp_dir("crud");
        let mut s = Store::open(&dir);
        let r = s
            .create_route(&new_route("  Margit, the Fell!  ", line_route()))
            .unwrap();
        assert_eq!(r.id, "margit-the-fell");
        assert_eq!(r.name, "Margit, the Fell!");
        assert_eq!(
            r.waypoints.iter().map(|w| w.id).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5]
        );
        // Same name again: a new id, never the same file.
        let r2 = s
            .create_route(&new_route("Margit the fell", vec![]))
            .unwrap();
        assert_eq!(r2.id, "margit-the-fell-2");
        let r3 = s.create_route(&new_route("Ünïcode ✓", vec![])).unwrap();
        assert_eq!(r3.id, "n-code");

        // Reorder, rename, delete one, add one: ids stay, the new one gets 6.
        let mut w = r.waypoints.clone();
        w.swap(0, 1);
        w[0].name = "first".into();
        w.remove(4);
        w.push(wp("new", 5.0, 6.0));
        let edit = RouteEdit {
            quest: None,
            rev: r.rev,
            name: "Renamed".into(),
            radius_m: 12.0,
            waypoints: w,
            by_hand: false,
        };
        let e = s.update_route(&r.id, &edit).unwrap();
        assert_eq!(e.id, "margit-the-fell", "a rename keeps the file");
        assert_eq!(
            e.waypoints.iter().map(|w| w.id).collect::<Vec<_>>(),
            [2, 1, 3, 4, 6]
        );
        // The old rev is stale now.
        assert_eq!(s.update_route(&r.id, &edit), Err(StoreError::Conflict));

        s.set_active(Some(&r.id)).unwrap();
        let m = s
            .add_marker(&Marker {
                id: 0,
                label: "Smithing stone".into(),
                x: 10.0,
                y: 20.0,
                map: MapName::Overworld,
                color: MarkerColor::Blue,
                note: "behind the tree".into(),
            })
            .unwrap();
        assert_eq!(m.id, 1);

        // Everything is back after a reload.
        let before = s.view();
        let s = Store::open(&dir);
        let after = s.view();
        assert!(after.problems.is_empty(), "{:?}", after.problems);
        assert_eq!(after.active.as_deref(), Some("margit-the-fell"));
        assert_eq!(after.markers, before.markers);
        let names = |v: &DataView| {
            v.routes
                .iter()
                .map(|r| (r.id.clone(), r.name.clone(), r.waypoints.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&after), names(&before));

        let mut s = s;
        s.delete_route("margit-the-fell").unwrap();
        assert_eq!(s.active(), None);
        assert!(dir.join("routes/margit-the-fell.json.deleted").exists());
        assert!(!dir.join("routes/margit-the-fell.json").exists());
        assert_eq!(Store::open(&dir).view().routes.len(), 2);
    }

    #[test]
    fn export_import_round_trip() {
        let dir = temp_dir("export");
        let mut s = Store::open(&dir);
        let mut w = line_route();
        w[2].note = "watch out: \"quotes\", ünïcode\nand a new line".into();
        w[3].x = 1_234.567_8;
        let r = s.create_route(&new_route("Shared", w)).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        assert!(s.observe(MapName::Overworld, 1000.0, 2000.0, 1));
        let exported = s.export_route(&r.id).unwrap();
        let text = String::from_utf8(exported.clone()).unwrap();
        assert!(text.contains("\"format\": \"wayfarers-codex-route\""));
        assert!(!text.contains("progress"), "exports carry no progress");

        // Import elsewhere: identical content, fresh progress.
        let other = temp_dir("import");
        let mut t = Store::open(&other);
        let new: NewRoute = serde_json::from_slice(&exported).unwrap();
        let imported = t.create_route(&new).unwrap();
        assert_eq!(imported.name, r.name);
        assert_eq!(imported.radius_m, r.radius_m);
        assert_eq!(imported.waypoints, r.waypoints);
        assert!(imported.progress.is_empty());
        assert_eq!(t.export_route(&imported.id).unwrap(), exported);
    }

    #[test]
    fn rejects_bad_input() {
        let dir = temp_dir("bad");
        let mut s = Store::open(&dir);
        let bad = |w: Waypoint| new_route("x", vec![w]);
        for w in [
            wp("", f32::NAN, 0.0),
            wp("", 0.0, f32::INFINITY),
            wp("", 99999.0, 0.0),
            wp("bell\u{7}", 0.0, 0.0),
            wp(&"x".repeat(MAX_NAME_CHARS + 1), 0.0, 0.0),
        ] {
            assert!(
                matches!(s.create_route(&bad(w)), Err(StoreError::Invalid(_))),
                "accepted"
            );
        }
        let mut r = new_route("x", vec![]);
        r.radius_m = 0.0;
        assert!(matches!(s.create_route(&r), Err(StoreError::Invalid(_))));
        r.radius_m = 30.0;
        r.format = Some("something-else".into());
        assert!(matches!(s.create_route(&r), Err(StoreError::Invalid(_))));
        r.format = Some(ROUTE_FORMAT.into());
        r.version = Some(FORMAT_VERSION + 1);
        assert!(matches!(s.create_route(&r), Err(StoreError::Invalid(_))));
        assert!(s.view().routes.is_empty());
        assert!(
            !dir.join("routes").exists()
                || std::fs::read_dir(dir.join("routes")).unwrap().count() == 0
        );
    }

    #[test]
    fn duplicate_waypoint_ids_are_renumbered() {
        let dir = temp_dir("dup");
        let mut s = Store::open(&dir);
        let mut w = line_route();
        w[0].id = 7;
        w[1].id = 7;
        w[2].id = 3;
        let r = s.create_route(&new_route("dup", w)).unwrap();
        assert_eq!(
            r.waypoints.iter().map(|w| w.id).collect::<Vec<_>>(),
            [7, 8, 3, 9, 10]
        );
    }

    #[test]
    fn a_waypoint_in_a_cave_is_reached_in_it_not_over_it() {
        let dir = temp_dir("inside");
        let mut s = Store::open(&dir);
        // A boss in a cave at height 60, then a spot clicked on the hill
        // over the cave, then an item on a tower's top at height 140.
        let mut boss = wp("boss", 1000.0, 2000.0);
        boss.h = Some(60.0);
        let mut top = wp("top", 1500.0, 2000.0);
        top.h = Some(140.0);
        let r = s
            .create_route(&new_route("c", vec![boss, wp("hill", 1060.0, 2000.0), top]))
            .unwrap();
        s.set_active(Some(&r.id)).unwrap();
        let land = |h| Height {
            h: Some(h),
            inside: false,
            dungeon: None,
        };
        let cave = |h| Height {
            h: Some(h),
            inside: true,
            dungeon: Some((31, 3)),
        };
        let next = |s: &Store| s.route(&r.id).unwrap().next;
        // Walking on the hill over the cave (height 100), 20 m from the
        // boss on the map but off the hill's own spot: the boss 40 m
        // under the player's feet is not reached.
        assert!(!s.observe_at(MapName::Overworld, 980.0, 2000.0, land(100.0), 1));
        assert_eq!(next(&s), Some(0));
        // In the cave on another floor: not yet; on its floor: reached.
        assert!(!s.observe_at(MapName::Overworld, 1000.0, 2000.0, cave(75.0), 2));
        assert!(s.observe_at(MapName::Overworld, 1005.0, 2000.0, cave(62.0), 3));
        assert_eq!(next(&s), Some(1));
        // Still in the cave, under the spot on the hill: a click on the
        // map is never reached from inside.
        assert!(!s.observe_at(MapName::Overworld, 1060.0, 2000.0, cave(62.0), 4));
        assert!(s.observe_at(MapName::Overworld, 1060.0, 2000.0, land(100.0), 5));
        // The foot of a tower cannot complete its rooftop waypoint.
        for h in [100., 180., 135.9, 144.1] {
            assert!(!s.observe_at(MapName::Overworld, 1500., 2000., land(h), 6));
            assert_eq!(next(&s), Some(2));
        }
        assert!(s.observe_at(MapName::Overworld, 1500., 2000., land(136.), 7));
        assert_eq!(next(&s), None);
        assert!(Height::default().reaches(Some(-500.0)) && Height::default().reaches(None));
        assert!(!land(100.).reaches(Some(95.9)) && land(100.).reaches(Some(104.)));
        assert!(!land(341.5).reaches(Some(287.5)));
        assert!(!land(341.5).reaches(Some(348.5)));
        assert!(!cave(100.).reaches(Some(105.)));
    }

    /// The route recorded in a live game (stage 30): the Site of Grace
    /// in Groveside Cave (10 m inside its mouth, at the land's height),
    /// then an item outside.
    fn groveside_route(s: &mut Store, with_dungeon: bool) -> Route {
        let mut grace = wp("Groveside Cave", 3647.7, 7042.6);
        grace.h = Some(110.2);
        if with_dungeon {
            grace.dungeon = Some("m31_03".into());
            grace.grace = Some(73103);
        }
        let mut kukri = wp("Kukri", 3726.5, 7085.7);
        kukri.h = Some(105.2);
        let r = s.create_route(&new_route("q", vec![grace, kukri])).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        r
    }

    #[test]
    fn a_grace_in_a_cave_is_not_reached_from_the_land_before_its_mouth() {
        let land = |h| Height {
            h: Some(h),
            inside: false,
            dungeon: None,
        };
        let cave = |h, dungeon| Height {
            h: Some(h),
            inside: true,
            dungeon: Some(dungeon),
        };
        // As it was (a waypoint that does not know its dungeon): walking
        // up to the cave on the land, 27 m from the grace, ticks it.
        let mut s = Store::open(&temp_dir("groveside-old"));
        let r = groveside_route(&mut s, false);
        assert!(s.observe_at(MapName::Overworld, 3671.0, 7056.0, land(111.0), 1));
        assert_eq!(s.route(&r.id).unwrap().next, Some(1));

        // Now: not on the way there, not at the mouth itself (the last
        // point on the land in the recording), not back out of the
        // boss's teleport.
        let mut s = Store::open(&temp_dir("groveside"));
        let r = groveside_route(&mut s, true);
        let next = |s: &Store| s.route(&r.id).unwrap().next;
        assert!(!s.observe_at(MapName::Overworld, 3671.0, 7056.0, land(111.0), 1));
        assert!(!s.observe_at(MapName::Overworld, 3653.2, 7050.6, land(110.8), 2));
        // In another dungeon, or in the cave's boss room 90 m in and
        // 22 m down (where the recording was taken): not reached.
        assert!(!s.observe_at(MapName::Overworld, 3649.0, 7045.0, cave(110.0, (30, 3)), 3));
        assert!(!s.observe_at(MapName::Overworld, 3598.7, 6970.9, cave(88.1, (31, 3)), 4));
        assert_eq!(next(&s), Some(0));
        // Inside, at the grace: reached.
        assert!(s.observe_at(MapName::Overworld, 3649.0, 7045.0, cave(110.0, (31, 3)), 5));
        assert_eq!(next(&s), Some(1));
        // The item outside is not reached from inside the cave under it
        // by its floor's rule, and is on the land.
        assert!(s.observe_at(MapName::Overworld, 3706.8, 7083.2, land(106.2), 6));
        assert_eq!(next(&s), None);
    }

    #[test]
    fn a_grace_waypoint_is_reached_when_its_grace_is_lit() {
        let mut s = Store::open(&temp_dir("grace-lit"));
        let r = groveside_route(&mut s, true);
        let mut watch = GraceWatch::default();
        let key = s.next_grace().expect("the next waypoint's grace");
        assert_eq!(key, (r.id.clone(), 1, 73103));
        // Not lit yet, seen so while the waypoint is next; then lit.
        assert!(!watch.step(Some(&key), |_| false));
        assert!(watch.step(Some(&key), |f| f == 73103));
        assert!(s.reach_next(&key.0, key.1, 7));
        let route = s.route(&r.id).unwrap();
        assert_eq!(route.next, Some(1));
        assert_eq!(
            route.progress,
            vec![Done {
                waypoint: 1,
                state: DoneState::Reached,
                unix_ms: 7
            }]
        );
        // Once only, and the item after it has no grace to watch.
        assert!(!s.reach_next(&key.0, key.1, 8));
        assert_eq!(s.next_grace(), None);
        assert!(!watch.step(None, |_| true));

        // A grace that was lit before its waypoint became the next one
        // says nothing (the player may be far away), also after the
        // watch looked at another waypoint in between.
        let mut watch = GraceWatch::default();
        assert!(!watch.step(Some(&key), |_| true));
        assert!(!watch.step(Some(&key), |_| true));
        let other = ("q".to_string(), 9, 71002);
        assert!(!watch.step(Some(&other), |_| false));
        assert!(!watch.step(Some(&key), |_| true));
        // Out of reach of the waypoint and back (no waypoint watched in
        // between): the unlit sighting is forgotten.
        assert!(!watch.step(Some(&other), |_| false));
        assert!(!watch.step(None, |_| false));
        assert!(!watch.step(Some(&other), |_| true));
    }

    #[test]
    fn a_waypoints_dungeon_and_grace_are_checked_and_kept() {
        let mut s = Store::open(&temp_dir("dungeon-field"));
        let r = groveside_route(&mut s, true);
        let text = String::from_utf8(s.export_route(&r.id).unwrap()).unwrap();
        assert!(
            text.contains(r#""dungeon": "m31_03""#) && text.contains(r#""grace": 73103"#),
            "{text}"
        );
        // A waypoint without them is written as before.
        let plain = serde_json::to_string(&wp("a", 1.0, 2.0)).unwrap();
        assert!(
            !plain.contains("dungeon") && !plain.contains("grace"),
            "{plain}"
        );
        assert_eq!(dungeon_id("m31_03"), Some((31, 3)));
        assert_eq!(dungeon_id("m43_01"), Some((43, 1)));
        for bad in ["m60_42", "m10_00", "m31_3", "31_03x", "m31_03_00_00", ""] {
            assert_eq!(dungeon_id(bad), None, "{bad}");
            let mut w = wp("w", 1.0, 2.0);
            w.dungeon = Some(bad.into());
            assert!(s.create_route(&new_route("bad", vec![w])).is_err(), "{bad}");
        }
        let mut w = wp("w", 1.0, 2.0);
        w.grace = Some(0);
        assert!(s.create_route(&new_route("bad", vec![w])).is_err());
    }

    #[test]
    fn progress_ticks_in_order_and_skips_within_lookahead() {
        let dir = temp_dir("progress");
        let mut s = Store::open(&dir);
        let r = s.create_route(&new_route("p", line_route())).unwrap();
        // No active route: nothing happens.
        assert!(!s.observe(MapName::Overworld, 1000.0, 2000.0, 1));
        s.set_active(Some(&r.id)).unwrap();
        // Far from every waypoint.
        assert!(!s.observe(MapName::Overworld, 0.0, 0.0, 1));
        // Within 30 m of w0.
        assert!(s.observe(MapName::Overworld, 1020.0, 2010.0, 2));
        assert!(
            !s.observe(MapName::Overworld, 1020.0, 2010.0, 3),
            "a reached waypoint stays put"
        );
        let v = s.route(&r.id).unwrap();
        assert_eq!(states(&v), ["R", ".", ".", ".", "."]);
        assert_eq!(v.next, Some(1));
        // w4 is beyond the lookahead (w1, w2, w3): ignored.
        assert!(!s.observe(MapName::Overworld, 1400.0, 2000.0, 4));
        // w3 is within it: w1 and w2 are skipped.
        assert!(s.observe(MapName::Overworld, 1300.0, 2000.0, 5));
        let v = s.route(&r.id).unwrap();
        assert_eq!(states(&v), ["R", "S", "S", "R", "."]);
        assert_eq!(v.next, Some(4));
        assert!(s.observe(MapName::Overworld, 1400.0, 2029.0, 6));
        let v = s.route(&r.id).unwrap();
        assert_eq!(v.next, None, "route done");
        assert!(
            !s.observe(MapName::Overworld, 1000.0, 2000.0, 7),
            "nothing left to reach"
        );

        // Progress is saved with the route.
        let s2 = Store::open(&dir);
        assert_eq!(states(&s2.route(&r.id).unwrap()), ["R", "S", "S", "R", "R"]);

        // Set next, toggle, reset.
        let id3 = v.waypoints[2].id;
        let v = s
            .progress(&r.id, &ProgressAction::SetNext { waypoint: id3 }, 8)
            .unwrap();
        assert_eq!(states(&v), ["R", "S", ".", ".", "."]);
        assert_eq!(v.next, Some(2));
        let v = s
            .progress(&r.id, &ProgressAction::Toggle { waypoint: id3 }, 9)
            .unwrap();
        assert_eq!(states(&v), ["R", "S", "R", ".", "."]);
        let v = s
            .progress(&r.id, &ProgressAction::Toggle { waypoint: id3 }, 9)
            .unwrap();
        assert_eq!(states(&v), ["R", "S", ".", ".", "."]);
        let v = s.progress(&r.id, &ProgressAction::Reset, 10).unwrap();
        assert_eq!(states(&v), [".", ".", ".", ".", "."]);
        assert_eq!(
            s.progress(&r.id, &ProgressAction::Toggle { waypoint: 999 }, 11),
            Err(StoreError::NotFound)
        );
    }

    fn spot(x: f32, y: f32) -> crate::death::Spot {
        crate::death::Spot {
            map: MapName::Overworld,
            x,
            y,
            h: None,
            dungeon: None,
            runes: true,
        }
    }

    const OLD: RouteOptions = RouteOptions {
        death_waypoint: true,
        hide_passed: false,
    };

    fn names(r: &Route) -> Vec<&str> {
        r.waypoints.iter().map(|w| w.name.as_str()).collect()
    }

    /// The names of the waypoints a page shows.
    fn shown(r: &Route) -> Vec<&str> {
        r.waypoints
            .iter()
            .filter(|w| !r.hidden.contains(&w.id))
            .map(|w| w.name.as_str())
            .collect()
    }

    fn active_route(s: &Store) -> Route {
        s.route(s.active().expect("a route is followed")).unwrap()
    }

    fn deaths(s: &Store) -> usize {
        s.view()
            .routes
            .iter()
            .flat_map(|r| &r.waypoints)
            .filter(|w| w.death)
            .count()
    }

    #[test]
    fn a_route_of_places_never_takes_a_detour() {
        // Finding 28, the owner's hard rule: only the route's own later
        // item stops can go first; a route of places only, however many
        // items lie beside it, never can.
        let dir = temp_dir("detour-places");
        let mut s = Store::open(&dir);
        let r = s.create_route(&new_route("p", line_route())).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        assert!(
            active_route(&s)
                .waypoints
                .iter()
                .all(|w| w.items.is_empty())
        );
        assert!(s.detour_candidates().is_empty());
        // The next stop by the route's own order, a detour or not.
        let mut w = line_route();
        w[2].items = vec![14007870];
        let r = s.create_route(&new_route("i", w)).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        let ids: Vec<u32> = active_route(&s).waypoints.iter().map(|w| w.id).collect();
        let c = s.detour_candidates();
        assert_eq!(c.iter().map(|(_, w)| w.id).collect::<Vec<_>>(), [ids[2]]);
        s.set_detour(Some((r.id.clone(), ids[2])));
        assert_eq!(s.next_waypoint().unwrap().waypoint.id, ids[2]);
        assert_eq!(s.route_next_waypoint().unwrap().id, ids[0]);
    }

    #[test]
    fn a_detour_to_a_later_item_stop_keeps_the_route_and_ends_once_picked() {
        let dir = temp_dir("detour");
        let mut s = Store::open(&dir);
        let mut w = line_route();
        w[3].items = vec![14007870];
        let r = s.create_route(&new_route("d", w)).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        let ids: Vec<u32> = active_route(&s).waypoints.iter().map(|w| w.id).collect();
        // Only later stops with items to pick up.
        let c = s.detour_candidates();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].1.name, "w3");
        assert!(s.set_detour(Some((r.id.clone(), ids[3]))));
        assert!(!s.set_detour(Some((r.id.clone(), ids[3]))));
        let n = s.next_waypoint().unwrap();
        assert_eq!((n.waypoint.name.as_str(), n.index), ("w3", 3));
        assert!(n.onward.is_empty());
        assert_eq!(crate::navigate::Target::next(&s).unwrap().waypoint, ids[3]);
        // The route's own order is untouched.
        assert_eq!(active_route(&s).next, Some(0));
        // Picked: the route's order again, though the detour is still set.
        s.progress(&r.id, &ProgressAction::Toggle { waypoint: ids[3] }, 1)
            .unwrap();
        assert_eq!(s.next_waypoint().unwrap().waypoint.name, "w0");
        assert!(s.detour_candidates().is_empty());
    }

    /// Everything that puts another stop first ends a detour: it was taken
    /// before the route's next stop of then, and only the walks changing
    /// is no reason to drop it.
    #[test]
    fn a_detour_gives_way_to_whatever_changes_the_routes_next_stop() {
        let mut w = line_route();
        w[2].items = vec![1];
        w[3].items = vec![2];
        let taken = |name: &str| {
            let mut s = Store::open(&temp_dir(&format!("detour-{name}")));
            let r = s.create_route(&new_route("d", w.clone())).unwrap();
            s.set_active(Some(&r.id)).unwrap();
            let ids: Vec<u32> = r.waypoints.iter().map(|w| w.id).collect();
            s.set_detour(Some((r.id.clone(), ids[3])));
            assert_eq!(s.next_waypoint().unwrap().before, Some(ids[0]));
            (s, r.id, ids)
        };
        let next = |s: &Store| {
            let n = s.next_waypoint().unwrap();
            assert_eq!(n.before, None);
            n.waypoint.id
        };
        let free = |s: &Store| {
            let c = s.detour_candidates();
            c.iter().map(|(_, w)| w.id).collect::<Vec<_>>()
        };
        // Put first by the player, or by a death: that one is walked to,
        // and nothing is taken before it.
        let set = |waypoint| ProgressAction::SetNext { waypoint };
        let (mut s, id, ids) = taken("make-next");
        s.progress(&id, &set(ids[1]), 1).unwrap();
        assert_eq!((next(&s), free(&s)), (ids[1], vec![]));
        assert!(!s.set_detour(Some((id.clone(), ids[3]))));
        assert_eq!(next(&s), ids[1]);
        // ... also the one that is the route's next already.
        let (mut s, id, ids) = taken("make-first-next");
        s.progress(&id, &set(ids[0]), 1).unwrap();
        assert_eq!((next(&s), free(&s)), (ids[0], vec![]));
        // Not after a load either; once that one is done: free.
        s.end_detour();
        assert!(free(&s).is_empty());
        s.progress(&id, &ProgressAction::Skip { waypoint: ids[0] }, 1)
            .unwrap();
        assert_eq!(free(&s), [ids[2], ids[3]]);
        let (mut s, _, ids) = taken("a-death");
        assert!(s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap());
        assert!(!ids.contains(&next(&s)));
        s.end_detour();
        assert!(free(&s).is_empty());
        // A second death: its place, not the first one's.
        assert!(s.set_death_waypoint(&spot(3100.0, 3000.0)).unwrap());
        assert!(!ids.contains(&next(&s)));
        assert!(free(&s).is_empty());
        let reorder = |s: &mut Store, id: &str, order: &[usize]| {
            let r = s.route(id).unwrap();
            let waypoints = order.iter().map(|&i| r.waypoints[i].clone()).collect();
            let edit = RouteEdit {
                rev: r.rev,
                name: r.name,
                radius_m: r.radius_m,
                waypoints,
                quest: None,
                by_hand: false,
            };
            s.update_route(id, &edit).unwrap();
        };
        let (mut s, id, ids) = taken("reorder");
        reorder(&mut s, &id, &[1, 0, 2, 3]);
        // An order worked out is no choice: looked at anew.
        assert_eq!((next(&s), free(&s)), (ids[1], vec![ids[2], ids[3]]));
        // Put back or walked again: an earlier stop is next.
        let (mut s, id, ids) = taken("untick");
        s.end_detour();
        let toggle = ProgressAction::Toggle { waypoint: ids[0] };
        s.progress(&id, &toggle, 1).unwrap();
        s.set_detour(Some((id.clone(), ids[3])));
        s.progress(&id, &toggle, 1).unwrap();
        assert_eq!(next(&s), ids[0]);

        // Its first stop skipped, picked up or taken out: looked at anew.
        for name in ["skip", "reached", "removed"] {
            let (mut s, id, ids) = taken(name);
            match name {
                "skip" => {
                    let skip = ProgressAction::Skip { waypoint: ids[0] };
                    s.progress(&id, &skip, 1).unwrap();
                }
                "reached" => assert!(s.reach_next(&id, ids[0], 1)),
                _ => reorder(&mut s, &id, &[1, 2, 3]),
            }
            assert_eq!(next(&s), ids[1], "{name}");
            assert_eq!(free(&s), [ids[2], ids[3]], "{name}");
        }
        // Another route, and back; a load.
        let (mut s, id, ids) = taken("another-route");
        s.set_active(None).unwrap();
        s.set_active(Some(&id)).unwrap();
        assert_eq!(next(&s), ids[0]);
        let (mut s, _, ids) = taken("a-load");
        s.end_detour();
        assert_eq!((next(&s), free(&s)), (ids[0], vec![ids[2], ids[3]]));

        // Nothing of that: an edit after the next stop, a later one done.
        let (mut s, id, ids) = taken("stays");
        reorder(&mut s, &id, &[0, 2, 1, 3]);
        let toggle = ProgressAction::Toggle { waypoint: ids[1] };
        s.progress(&id, &toggle, 1).unwrap();
        assert_eq!(s.next_waypoint().unwrap().waypoint.id, ids[3]);
        // Put first itself: it is the route's next one.
        reorder(&mut s, &id, &[3, 0, 1, 2]);
        assert_eq!(next(&s), ids[3]);
    }

    /// A route of four stops, the last two on items, followed.
    fn chosen_route(name: &str) -> (Store, String, Vec<u32>) {
        let mut w = line_route();
        w.truncate(4);
        w[2].items = vec![1];
        w[3].items = vec![2];
        let mut s = Store::open(&temp_dir(name));
        let r = s.create_route(&new_route("c", w)).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        (s, r.id, r.waypoints.iter().map(|w| w.id).collect())
    }

    fn reordered(s: &mut Store, id: &str, order: &[u32], by_hand: bool) {
        let r = s.route(id).unwrap();
        let at = |id: &u32| r.waypoints.iter().find(|w| w.id == *id).unwrap().clone();
        let edit = RouteEdit {
            rev: r.rev,
            name: r.name.clone(),
            radius_m: r.radius_m,
            waypoints: order.iter().map(at).collect(),
            quest: None,
            by_hand,
        };
        s.update_route(id, &edit).unwrap();
    }

    /// Back to the first stop from a nearby one: what was picked up early
    /// or skipped stays done, and no file is written.
    #[test]
    fn make_next_on_the_next_stop_only_ends_the_nearby_one() {
        let (mut s, id, ids) = chosen_route("choose-keeps");
        s.progress(&id, &ProgressAction::Toggle { waypoint: ids[2] }, 1)
            .unwrap();
        s.progress(&id, &ProgressAction::Skip { waypoint: ids[1] }, 2)
            .unwrap();
        assert!(s.set_detour(Some((id.clone(), ids[3]))));
        let before = s.route(&id).unwrap();
        assert_eq!(before.progress.len(), 2);
        let file = s.route_path(&id);
        std::fs::remove_file(&file).unwrap();
        let set = ProgressAction::SetNext { waypoint: ids[0] };
        assert_eq!(s.progress(&id, &set, 3).unwrap(), before);
        assert_eq!(s.route(&id).unwrap(), before);
        assert!(!file.exists(), "saved over");
        assert_eq!(s.detour(), None);
        assert_eq!(s.next_waypoint().unwrap().waypoint.id, ids[0]);
        // On another stop it goes there as ever: from it on all is ahead.
        let set = ProgressAction::SetNext { waypoint: ids[1] };
        let r = s.progress(&id, &set, 4).unwrap();
        let done: Vec<_> = r.progress.iter().map(|d| (d.waypoint, d.state)).collect();
        assert_eq!(done, [(ids[0], DoneState::Skipped)]);
        let none = ProgressAction::SetNext { waypoint: 99 };
        assert!(s.progress(&id, &none, 5).is_err());
    }

    /// The player's choice lasts until its stop is done or gone, or
    /// another one is chosen, and is nothing the route's file knows.
    #[test]
    fn nothing_is_taken_before_a_stop_the_player_chose() {
        let free = |s: &Store| s.detour_candidates().len();
        let next = |s: &Store| s.next_waypoint().unwrap().waypoint.id;
        let toggle = |waypoint| ProgressAction::Toggle { waypoint };
        let set = |waypoint| ProgressAction::SetNext { waypoint };

        // Moved first by hand; a later one moved changes nothing.
        let (mut s, id, i) = chosen_route("choose-move");
        s.set_detour(Some((id.clone(), i[3])));
        reordered(&mut s, &id, &[i[0], i[2], i[1], i[3]], true);
        assert_eq!((next(&s), free(&s)), (i[3], 2));
        reordered(&mut s, &id, &[i[1], i[0], i[2], i[3]], true);
        assert_eq!((next(&s), free(&s)), (i[1], 0));
        // And back before the next look: the old detour does not return.
        reordered(&mut s, &id, &i, true);
        assert_eq!((next(&s), free(&s)), (i[0], 0));
        // Best order puts another one first; its undo brings the choice back.
        reordered(&mut s, &id, &[i[1], i[0], i[2], i[3]], false);
        assert_eq!((next(&s), free(&s)), (i[1], 2));
        reordered(&mut s, &id, &i, false);
        assert_eq!((next(&s), free(&s)), (i[0], 0));
        // Another route in between.
        s.set_active(None).unwrap();
        s.set_active(Some(&id)).unwrap();
        assert_eq!(free(&s), 0);
        // A tick by mistake, taken back.
        s.progress(&id, &toggle(i[0]), 1).unwrap();
        assert_eq!((next(&s), free(&s)), (i[1], 2));
        s.progress(&id, &toggle(i[0]), 1).unwrap();
        assert_eq!((next(&s), free(&s)), (i[0], 0));
        // Walked again: a new walk.
        s.progress(&id, &ProgressAction::Reset, 1).unwrap();
        assert_eq!((next(&s), free(&s)), (i[0], 2));

        // A death goes before it, and leaves it the next one again. What
        // is moved behind the death is a choice too.
        let (mut s, id, i) = chosen_route("choose-death");
        s.progress(&id, &set(i[0]), 1).unwrap();
        s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap();
        let runes = next(&s);
        assert_eq!(free(&s), 0);
        assert!(!s.set_detour(Some((id.clone(), i[3]))));
        assert!(s.reach_next(&id, runes, 1));
        assert_eq!((next(&s), free(&s)), (i[0], 0));
        s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap();
        let runes = next(&s);
        reordered(&mut s, &id, &[runes, i[1], i[0], i[2], i[3]], true);
        assert!(s.reach_next(&id, runes, 1));
        assert_eq!((next(&s), free(&s)), (i[1], 0));

        // Taken out: a new stop with its id is not the chosen one.
        let (mut s, id, i) = chosen_route("choose-removed");
        reordered(&mut s, &id, &[i[3], i[0], i[1], i[2]], true);
        assert_eq!(free(&s), 0);
        reordered(&mut s, &id, &i[..3], false);
        let r = s.route(&id).unwrap();
        let mut waypoints = r.waypoints.clone();
        waypoints.insert(0, wp("new", 100.0, 100.0));
        let edit = RouteEdit {
            rev: r.rev,
            name: r.name,
            radius_m: r.radius_m,
            waypoints,
            quest: None,
            by_hand: false,
        };
        s.update_route(&id, &edit).unwrap();
        assert_eq!((next(&s), free(&s)), (i[3], 1));

        // Not in the file: another session, an import, a route made anew
        // under the same id know nothing of it.
        let (mut s, id, i) = chosen_route("choose-session");
        s.progress(&id, &set(i[0]), 1).unwrap();
        assert_eq!(free(&s), 0);
        assert_eq!(free(&Store::open(&s.dir)), 2);
        let file: NewRoute = serde_json::from_slice(&s.export_route(&id).unwrap()).unwrap();
        s.delete_route(&id).unwrap();
        assert_eq!(s.create_route(&file).unwrap().id, id);
        s.set_active(Some(&id)).unwrap();
        assert_eq!(free(&s), 2);
    }

    #[test]
    fn the_place_of_death_is_the_next_waypoint_and_the_next_death_replaces_it() {
        let dir = temp_dir("death");
        let mut s = Store::open(&dir);
        let r = s.create_route(&new_route("d", line_route())).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        assert!(s.observe(MapName::Overworld, 1000.0, 2000.0, 1));
        assert!(s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap());
        let v = active_route(&s);
        assert_eq!(names(&v), ["w0", "Your runes", "w1", "w2", "w3", "w4"]);
        assert_eq!(v.next, Some(1));
        assert_eq!(s.next_waypoint().unwrap().waypoint.name, "Your runes");
        assert_eq!(s.next_waypoint().unwrap().onward[0].name, "w1");
        assert!(v.rev > r.rev, "a page must not save over it");
        let first = v.waypoints[1].id;

        // Another death: the only death waypoint moves, with a new id.
        assert!(
            s.set_death_waypoint(&crate::death::Spot {
                runes: false,
                ..spot(4000.0, 3000.0)
            })
            .unwrap()
        );
        let v = active_route(&s);
        assert_eq!(names(&v), ["w0", "Where you died", "w1", "w2", "w3", "w4"]);
        assert!(v.waypoints[1].id > first);
        assert_eq!(deaths(&s), 1);

        // It is kept with the route, but never exported.
        assert_eq!(deaths(&Store::open(&dir)), 1);
        let text = String::from_utf8(s.export_route(&r.id).unwrap()).unwrap();
        assert!(!text.contains("death") && !text.contains("Where you died"));
        // An import cannot bring one in.
        let mut file = new_route("in", vec![wp("a", 1.0, 1.0)]);
        file.waypoints[0].death = true;
        assert!(!s.create_route(&file).unwrap().waypoints[0].death);
    }

    #[test]
    fn a_death_waypoint_is_never_skipped_and_goes_once_reached() {
        let dir = temp_dir("death-reach");
        let mut s = Store::open(&dir);
        let r = s.create_route(&new_route("d", line_route())).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap();
        // The owner's next waypoints are passed: the runes stay next, and
        // the look-ahead still reaches three of the owner's.
        assert!(s.observe(MapName::Overworld, 1200.0, 2000.0, 1));
        let v = active_route(&s);
        assert_eq!(states(&v), [".", "S", "S", "R", ".", "."]);
        assert_eq!(v.next, Some(0));
        // Reached: it goes, and the route goes on as before.
        assert!(s.observe(MapName::Overworld, 3010.0, 3000.0, 2));
        let v = active_route(&s);
        assert_eq!(names(&v), ["w0", "w1", "w2", "w3", "w4"]);
        assert_eq!(states(&v), ["S", "S", "R", ".", "."]);
        assert_eq!(s.next_waypoint().unwrap().waypoint.name, "w3");
        assert_eq!(deaths(&Store::open(&dir)), 0);

        // Ticked off by hand, or passed by "Make next": gone as well.
        s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap();
        let id = s.next_waypoint().unwrap().waypoint.id;
        let v = s
            .progress(&r.id, &ProgressAction::Toggle { waypoint: id }, 3)
            .unwrap();
        assert_eq!(names(&v), ["w0", "w1", "w2", "w3", "w4"]);
        s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap();
        let w4 = v.waypoints[4].id;
        let v = s
            .progress(&r.id, &ProgressAction::SetNext { waypoint: w4 }, 4)
            .unwrap();
        assert_eq!(names(&v), ["w0", "w1", "w2", "w3", "w4"]);
    }

    #[test]
    fn with_no_route_followed_a_death_makes_a_quick_route_that_goes_with_it() {
        let dir = temp_dir("death-quick");
        let mut s = Store::open(&dir);
        s.create_route(&new_route("Quick route", vec![])).unwrap();
        assert!(s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap());
        let v = active_route(&s);
        assert_eq!(v.name, "Quick route 2");
        assert!(v.for_death);
        assert_eq!(v.next, Some(0));
        // A second death stays in it.
        s.set_death_waypoint(&spot(3100.0, 3000.0)).unwrap();
        assert_eq!(active_route(&s).id, v.id);
        assert_eq!(s.view().routes.len(), 2);
        // Reached: the route made for it is gone, nothing is followed.
        assert!(s.observe(MapName::Overworld, 3100.0, 3000.0, 1));
        assert_eq!(s.active(), None);
        assert_eq!(s.guide_route(), Some(v.id.as_str()), "the guide fades it");
        assert_eq!(s.view().routes.len(), 1);
        assert_eq!(Store::open(&dir).view().routes.len(), 1);

        // A waypoint of the player's own in it: the route stays.
        s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap();
        let v = active_route(&s);
        let mut edit = RouteEdit {
            quest: None,
            rev: v.rev,
            name: v.name.clone(),
            radius_m: v.radius_m,
            waypoints: v.waypoints.clone(),
            by_hand: false,
        };
        edit.waypoints.push(wp("mine", 100.0, 100.0));
        s.update_route(&v.id, &edit).unwrap();
        assert!(s.observe(MapName::Overworld, 3000.0, 3000.0, 2));
        assert_eq!(names(&active_route(&s)), ["mine"]);

        // Given a name of its own, a route made for a death is kept.
        s.set_active(None).unwrap();
        s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap();
        let v = active_route(&s);
        s.update_route(
            &v.id,
            &RouteEdit {
                quest: None,
                rev: v.rev,
                name: "Back there".into(),
                radius_m: v.radius_m,
                waypoints: v.waypoints.clone(),
                by_hand: false,
            },
        )
        .unwrap();
        assert!(s.observe(MapName::Overworld, 3000.0, 3000.0, 3));
        assert_eq!(s.route(&v.id).unwrap().name, "Back there");
    }

    #[test]
    fn switched_off_a_death_adds_nothing_and_removes_the_one_there() {
        let mut s = Store::open(&temp_dir("death-off"));
        let off = RouteOptions {
            death_waypoint: false,
            ..RouteOptions::default()
        };
        s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap();
        assert!(s.set_options(off));
        assert_eq!(deaths(&s), 0);
        assert_eq!(s.view().routes.len(), 0, "its quick route went too");
        assert_eq!(s.active(), None);
        assert!(!s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap());
        assert_eq!(s.view().routes.len(), 0);
    }

    #[test]
    fn a_passed_waypoint_is_hidden_once_the_next_is_passed() {
        let mut s = Store::open(&temp_dir("hide"));
        let r = s.create_route(&new_route("h", line_route())).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        s.observe(MapName::Overworld, 1000.0, 2000.0, 1);
        assert_eq!(shown(&active_route(&s)), ["w0", "w1", "w2", "w3", "w4"]);
        s.observe(MapName::Overworld, 1100.0, 2000.0, 2);
        assert_eq!(shown(&active_route(&s)), ["w1", "w2", "w3", "w4"]);
        // Skipped ones go as well.
        s.observe(MapName::Overworld, 1300.0, 2000.0, 3);
        let v = active_route(&s);
        assert_eq!(shown(&v), ["w3", "w4"]);
        assert_eq!(v.waypoints.len(), 5, "nothing is deleted");
        // The old way: everything stays.
        s.set_options(OLD);
        assert!(active_route(&s).hidden.is_empty());
    }

    #[test]
    fn a_route_walked_to_its_end_is_hidden_and_not_followed_until_walked_again() {
        let dir = temp_dir("walked");
        let mut s = Store::open(&dir);
        let two = vec![wp("a", 1000.0, 2000.0), wp("b", 1100.0, 2000.0)];
        let r = s.create_route(&new_route("t", two)).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        s.observe(MapName::Overworld, 1000.0, 2000.0, 1);
        s.observe(MapName::Overworld, 1100.0, 2000.0, 2);
        assert_eq!(s.active(), None);
        assert_eq!(s.view().finished.as_deref(), Some(r.id.as_str()));
        assert_eq!(s.guide_route(), Some(r.id.as_str()));
        assert!(shown(&s.route(&r.id).unwrap()).is_empty());
        // Kept on disk with all of it, also over a restart.
        let again = Store::open(&dir);
        assert_eq!(again.route(&r.id).unwrap().waypoints.len(), 2);
        assert_eq!(again.view().finished.as_deref(), Some(r.id.as_str()));
        // A death meanwhile does not lose what was walked.
        s.set_death_waypoint(&spot(3000.0, 3000.0)).unwrap();
        s.observe(MapName::Overworld, 3000.0, 3000.0, 3);
        assert_eq!(s.view().finished.as_deref(), Some(r.id.as_str()));
        // Walk again: everything back, followed again.
        let v = s.progress(&r.id, &ProgressAction::Reset, 4).unwrap();
        assert_eq!(shown(&v), ["a", "b"]);
        assert_eq!(s.active(), Some(r.id.as_str()));
        assert_eq!(s.view().finished, None);
        // Ticking the last by hand walks it too; choosing it again keeps
        // it chosen, and choosing forgets what was walked.
        for w in &v.waypoints {
            s.progress(&r.id, &ProgressAction::Toggle { waypoint: w.id }, 5)
                .unwrap();
        }
        assert_eq!(s.active(), None);
        s.set_active(Some(&r.id)).unwrap();
        assert_eq!((s.active(), s.view().finished), (Some(r.id.as_str()), None));
        // Deleting a walked route forgets it.
        s.set_active(None).unwrap();
        s.progress(&r.id, &ProgressAction::Reset, 6).unwrap();
        s.delete_route(&r.id).unwrap();
        assert_eq!(s.view().finished, None);
    }

    #[test]
    fn the_old_way_keeps_a_walked_route_and_a_start_lets_one_go() {
        let dir = temp_dir("walked-old");
        let mut s = Store::open(&dir);
        s.set_options(OLD);
        let r = s
            .create_route(&new_route("t", vec![wp("a", 1000.0, 2000.0)]))
            .unwrap();
        s.set_active(Some(&r.id)).unwrap();
        s.observe(MapName::Overworld, 1000.0, 2000.0, 1);
        assert_eq!(s.active(), Some(r.id.as_str()));
        assert_eq!(shown(&active_route(&s)), ["a"]);
        // Switched on: the walked route goes.
        assert!(s.set_options(RouteOptions::default()));
        assert_eq!(s.active(), None);
        // Chosen again, another change of settings leaves it chosen.
        s.set_active(Some(&r.id)).unwrap();
        s.set_options(RouteOptions::default());
        assert_eq!(s.active(), Some(r.id.as_str()));
        // After a start, a followed route that is walked goes.
        let mut again = Store::open(&dir);
        again.set_options(RouteOptions::default());
        assert_eq!(again.active(), None);
    }

    #[test]
    fn editing_keeps_progress_of_remaining_waypoints() {
        let dir = temp_dir("edit-progress");
        let mut s = Store::open(&dir);
        let r = s.create_route(&new_route("p", line_route())).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        assert!(s.observe(MapName::Overworld, 1000.0, 2000.0, 1));
        assert!(s.observe(MapName::Overworld, 1100.0, 2000.0, 2));
        let mut w = r.waypoints.clone();
        w.remove(1);
        w.reverse();
        let v = s
            .update_route(
                &r.id,
                &RouteEdit {
                    quest: None,
                    rev: r.rev,
                    name: r.name.clone(),
                    radius_m: r.radius_m,
                    waypoints: w,
                    by_hand: false,
                },
            )
            .unwrap();
        assert_eq!(v.progress.len(), 1);
        assert_eq!(v.progress[0].waypoint, r.waypoints[0].id);
        assert_eq!(states(&v), [".", ".", ".", "R"]);
    }

    #[test]
    fn unreadable_files_are_reported_and_kept() {
        let dir = temp_dir("unreadable");
        std::fs::create_dir_all(dir.join("routes")).unwrap();
        std::fs::write(dir.join("routes/broken.json"), "{ not json").unwrap();
        std::fs::write(dir.join("routes/My Route.json"), "{}").unwrap();
        std::fs::write(
            dir.join("routes/future.json"),
            r#"{"format":"wayfarers-codex-route","version":99,"name":"f","waypoints":[]}"#,
        )
        .unwrap();
        std::fs::write(dir.join("markers.json"), "garbage").unwrap();
        let mut s = Store::open(&dir);
        let v = s.view();
        assert!(v.routes.is_empty());
        assert_eq!(v.problems.len(), 4, "{:?}", v.problems);
        // A new route never takes the broken file's name.
        let r = s.create_route(&new_route("broken", vec![])).unwrap();
        assert_eq!(r.id, "broken-2");
        assert_eq!(
            std::fs::read_to_string(dir.join("routes/broken.json")).unwrap(),
            "{ not json"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("markers.json.unreadable")).unwrap(),
            "garbage"
        );
    }

    /// A file that is there but cannot be read (a scanner holds it) is
    /// never taken for an empty one: nothing is saved over it, the page
    /// says so, and it is taken when it can be read again.
    #[test]
    fn held_files_are_never_saved_over() {
        let dir = temp_dir("held");
        let mk = |label: &str| Marker {
            id: 0,
            label: label.into(),
            x: 100.0,
            y: 200.0,
            map: MapName::Overworld,
            color: MarkerColor::Gold,
            note: String::new(),
        };
        let mut s = Store::open(&dir);
        for l in ["a", "b", "c"] {
            s.add_marker(&mk(l)).unwrap();
        }
        let r = s.create_route(&new_route("kept", vec![])).unwrap();
        s.set_active(Some(&r.id)).unwrap();
        let files = ["markers.json", "state.json", "routes/kept.json"];
        let before: Vec<Vec<u8>> = files
            .iter()
            .map(|f| std::fs::read(dir.join(f)).unwrap())
            .collect();
        if !files
            .iter()
            .all(|f| crate::kept::hold_for_test(&dir.join(f)))
        {
            files
                .iter()
                .for_each(|f| crate::kept::release_for_test(&dir.join(f)));
            eprintln!("skipped: files cannot be made unreadable here");
            return;
        }
        let mut s = Store::open(&dir);
        let v = s.view();
        assert!(v.markers.is_empty() && v.routes.is_empty() && v.active.is_none());
        assert_eq!(v.problems.len(), 3, "{:?}", v.problems);
        assert!(
            v.problems
                .iter()
                .all(|p| p.contains("nothing is saved over it"))
        );
        // A new marker would save over the held file: refused, with why.
        let e = s.add_marker(&mk("d")).unwrap_err();
        assert!(
            e.to_string().contains("markers.json could not be read"),
            "{e}"
        );
        // A new route never takes the held file's name; choosing it as the
        // active one is kept in memory only.
        let other = s.create_route(&new_route("kept", vec![])).unwrap();
        assert_eq!(other.id, "kept-2");
        s.set_active(Some(&other.id)).unwrap();
        assert!(!s.retry_held_now(), "still held");
        files
            .iter()
            .for_each(|f| crate::kept::release_for_test(&dir.join(f)));
        for (f, b) in files.iter().zip(&before) {
            assert_eq!(
                &std::fs::read(dir.join(f)).unwrap(),
                b,
                "{f} was saved over"
            );
        }
        // Readable again: taken, the sentences go, the choice made
        // meanwhile is saved.
        assert!(s.retry_held_now());
        let v = s.view();
        assert_eq!(v.markers.len(), 3);
        assert_eq!(v.routes.len(), 2);
        assert!(v.problems.is_empty(), "{:?}", v.problems);
        assert_eq!(v.active.as_deref(), Some("kept-2"));
        s.add_marker(&mk("d")).unwrap();
        let again = Store::open(&dir).view();
        assert_eq!(again.markers.len(), 4);
        assert_eq!(again.active.as_deref(), Some("kept-2"));
    }

    /// Every save is on the disk before its rename (a power cut never
    /// leaves an empty file). How long that takes here is printed (run
    /// with --nocapture).
    #[test]
    fn saves_are_on_the_disk_before_the_rename() {
        let dir = temp_dir("synced");
        let mut s = Store::open(&dir);
        let before = SYNCED.with(|n| n.get());
        s.add_marker(&Marker {
            id: 0,
            label: "m".into(),
            x: 1.0,
            y: 2.0,
            map: MapName::Overworld,
            color: MarkerColor::Gold,
            note: String::new(),
        })
        .unwrap();
        assert_eq!(SYNCED.with(|n| n.get()), before + 1);
        for kib in [4, 256] {
            let bytes = vec![b'x'; kib * 1024];
            let t = Instant::now();
            for i in 0..10 {
                write_atomic(&dir.join(format!("big{i}.json")), &bytes).unwrap();
            }
            let each = t.elapsed() / 10;
            eprintln!("a save of {kib} KiB, put on the disk: {each:?}");
            assert!(each < Duration::from_secs(2), "{each:?}");
        }
    }

    /// A markers.json saved by hand in an old encoding ("é" as one byte)
    /// is set aside as broken JSON is, never overwritten.
    #[test]
    fn markers_in_another_encoding_are_set_aside() {
        let dir = temp_dir("latin1");
        let bytes = b"{\"format\":\"wayfarers-codex-markers\",\"version\":1,\"markers\":[{\"id\":1,\"label\":\"caf\xe9\",\"x\":1,\"y\":2}]}";
        std::fs::write(dir.join("markers.json"), bytes).unwrap();
        let mut s = Store::open(&dir);
        assert_eq!(s.view().problems.len(), 1, "{:?}", s.view().problems);
        assert_eq!(
            std::fs::read(dir.join("markers.json.unreadable")).unwrap(),
            bytes
        );
        s.add_marker(&Marker {
            id: 0,
            label: "new".into(),
            x: 1.0,
            y: 2.0,
            map: MapName::Overworld,
            color: MarkerColor::Gold,
            note: String::new(),
        })
        .unwrap();
        assert_eq!(
            std::fs::read(dir.join("markers.json.unreadable")).unwrap(),
            bytes
        );
    }

    #[test]
    fn markers_add_update_delete() {
        let dir = temp_dir("markers");
        let mut s = Store::open(&dir);
        let mk = |label: &str| Marker {
            id: 0,
            label: label.into(),
            x: 100.0,
            y: 200.0,
            map: MapName::Overworld,
            color: MarkerColor::Gold,
            note: String::new(),
        };
        let a = s.add_marker(&mk("a")).unwrap();
        let b = s.add_marker(&mk("b")).unwrap();
        assert_eq!((a.id, b.id), (1, 2));
        let mut changed = mk("b2");
        changed.color = MarkerColor::Red;
        let b2 = s.update_marker(b.id, &changed).unwrap();
        assert_eq!((b2.id, b2.label.as_str()), (2, "b2"));
        s.delete_marker(a.id).unwrap();
        assert_eq!(s.delete_marker(a.id), Err(StoreError::NotFound));
        let v = Store::open(&dir).view();
        assert_eq!(v.markers, vec![b2]);
        let mut bad = mk("x");
        bad.x = f32::NAN;
        assert!(matches!(s.add_marker(&bad), Err(StoreError::Invalid(_))));
    }

    #[test]
    fn route_ids_are_file_names() {
        assert!(valid_id("margit-the-fell_2"));
        for bad in ["", "../x", "a b", "a.json", "ä", &"x".repeat(65)] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert_eq!(slug("--Hello,  World--"), "hello-world");
        assert_eq!(slug("✓✓"), "route");
    }

    /// A data folder that cannot be written: the store opens, reads what is
    /// there, says why it cannot save, and saving fails without a panic.
    #[cfg(unix)]
    #[test]
    fn read_only_folder_is_reported() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("read-only");
        assert!(Store::open(&dir).view().folder_error.is_none());
        let mut store = Store::open(&dir);
        store.create_route(&new_route("Before", vec![])).unwrap();
        let mode = |m| {
            for d in [dir.join("routes"), dir.clone()] {
                std::fs::set_permissions(d, std::fs::Permissions::from_mode(m)).unwrap();
            }
        };
        mode(0o555);
        let mut store = Store::open(&dir);
        let view = store.view();
        let folder_error = view.folder_error.clone();
        let created = store.create_route(&new_route("After", vec![]));
        mode(0o755);
        let _ = std::fs::remove_dir_all(&dir);
        // Root may write anywhere; then there is nothing to see.
        if folder_error.is_none() && created.is_ok() {
            eprintln!("folder writable despite 0555 (root?): skipped");
            return;
        }
        assert!(folder_error.unwrap().contains("ermission denied"));
        assert_eq!(view.routes.len(), 1, "routes already there are still read");
        assert!(matches!(created, Err(StoreError::Io(_))));
    }

    #[test]
    fn a_route_across_maps_counts_each_waypoint_on_its_own_map() {
        let dir = temp_dir("cross-map");
        let mut s = Store::open(&dir);
        let on = |map: MapName, name: &str, x: f32, y: f32| Waypoint {
            map,
            h: None,
            dungeon: None,
            grace: None,
            ..wp(name, x, y)
        };
        // Overworld, then two underground waypoints at the same pixels as
        // overworld places (the maps share their grid), then the DLC.
        let r = s
            .create_route(&new_route(
                "Across",
                vec![
                    on(MapName::Overworld, "Mistwood", 5000.0, 6300.0),
                    on(MapName::Underground, "Siofra lift", 5000.0, 6300.0),
                    on(MapName::Underground, "Siofra grace", 5026.0, 6285.0),
                    on(MapName::Dlc, "Gravesite Plain", 4472.0, 5960.0),
                ],
            ))
            .unwrap();
        s.set_active(Some(&r.id)).unwrap();
        // The same pixel on the wrong map reaches nothing.
        assert!(!s.observe(MapName::Dlc, 5000.0, 6300.0, 1));
        assert!(s.observe(MapName::Overworld, 5000.0, 6300.0, 2));
        assert_eq!(states(&s.route(&r.id).unwrap()), ["R", ".", ".", "."]);
        // Still on the overworld above the underground waypoint: not reached.
        assert!(!s.observe(MapName::Overworld, 5000.0, 6300.0, 3));
        assert!(s.observe(MapName::Underground, 5001.0, 6301.0, 4));
        assert!(s.observe(MapName::Underground, 5026.0, 6285.0, 5));
        assert!(!s.observe(MapName::Overworld, 4472.0, 5960.0, 6));
        assert!(s.observe(MapName::Dlc, 4470.0, 5962.0, 7));
        let v = s.route(&r.id).unwrap();
        assert_eq!(states(&v), ["R", "R", "R", "R"]);
        assert_eq!(v.next, None);
        // Maps are kept in the file and the export.
        let text = String::from_utf8(s.export_route(&r.id).unwrap()).unwrap();
        for m in ["overworld", "underground", "dlc"] {
            assert!(text.contains(&format!("\"map\": \"{m}\"")), "{text}");
        }
        let back = Store::open(&dir).route(&r.id).unwrap();
        assert_eq!(
            back.waypoints.iter().map(|w| w.map).collect::<Vec<_>>(),
            [
                MapName::Overworld,
                MapName::Underground,
                MapName::Underground,
                MapName::Dlc
            ]
        );
    }

    #[test]
    fn a_later_waypoint_on_the_players_map_skips_one_on_another_map() {
        let dir = temp_dir("cross-map-skip");
        let mut s = Store::open(&dir);
        let r = s
            .create_route(&new_route(
                "Skip",
                vec![
                    Waypoint {
                        map: MapName::Underground,
                        h: None,
                        dungeon: None,
                        grace: None,
                        ..wp("below", 1000.0, 2000.0)
                    },
                    wp("after", 1100.0, 2000.0),
                ],
            ))
            .unwrap();
        s.set_active(Some(&r.id)).unwrap();
        assert!(s.observe(MapName::Overworld, 1100.0, 2000.0, 1));
        assert_eq!(states(&s.route(&r.id).unwrap()), ["S", "R"]);
    }

    #[test]
    fn waypoints_may_carry_a_height_and_old_files_have_none() {
        // A route file from before heights: read, saved and exported
        // without one.
        let old = r#"{"format":"wayfarers-codex-route","version":1,"name":"Old",
            "waypoints":[{"name":"a","x":1,"y":2},{"name":"b","x":3,"y":4,"h":-482.5}]}"#;
        let new: NewRoute = serde_json::from_str(old).unwrap();
        assert_eq!(new.waypoints[0].h, None);
        assert_eq!(new.waypoints[1].h, Some(-482.5));
        let dir = temp_dir("heights");
        let mut s = Store::open(&dir);
        let r = s.create_route(&new).unwrap();
        assert_eq!(r.waypoints[0].h, None);
        assert_eq!(r.waypoints[1].h, Some(-482.5));
        let file = String::from_utf8(s.export_route(&r.id).unwrap()).unwrap();
        assert_eq!(file.matches("\"h\"").count(), 1, "{file}");
        let back: NewRoute = serde_json::from_str(&file).unwrap();
        assert_eq!(back.waypoints[1].h, Some(-482.5));
        // Read again from disk.
        let again = Store::open(&dir);
        assert_eq!(again.route(&r.id).unwrap().waypoints[1].h, Some(-482.5));
        // A height that is none is refused.
        for bad in [f32::NAN, f32::INFINITY, 1.0e6, -1.0e6] {
            let mut w = wp("x", 0.0, 0.0);
            w.h = Some(bad);
            assert!(s.create_route(&new_route("x", vec![w])).is_err());
        }
    }

    #[test]
    fn route_and_marker_files_name_their_map() {
        // A file without "map" is the overworld (files from 0.1).
        let old = r#"{"format":"wayfarers-codex-route","version":1,"name":"Old",
            "waypoints":[{"name":"a","x":1,"y":2}]}"#;
        let new: NewRoute = serde_json::from_str(old).unwrap();
        assert_eq!(new.waypoints[0].map, MapName::Overworld);
        let ug = old.replace(r#""y":2}"#, r#""y":2,"map":"underground"}"#);
        let new: NewRoute = serde_json::from_str(&ug).unwrap();
        assert_eq!(new.waypoints[0].map, MapName::Underground);
        // An unknown map is refused with a message naming it.
        let bad = old.replace(r#""y":2}"#, r#""y":2,"map":"moon"}"#);
        let err = serde_json::from_str::<NewRoute>(&bad)
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown map \"moon\""), "{err}");
        // Markers: the same field, overworld when missing.
        let mk: Marker = serde_json::from_str(r#"{"label":"m","x":1,"y":2}"#).unwrap();
        assert_eq!(mk.map, MapName::Overworld);
        let dir = temp_dir("marker-maps");
        let mut s = Store::open(&dir);
        let saved = s
            .add_marker(&Marker {
                map: MapName::Dlc,
                ..mk
            })
            .unwrap();
        assert_eq!(saved.map, MapName::Dlc);
        let text = std::fs::read_to_string(dir.join("markers.json")).unwrap();
        assert!(text.contains("\"map\": \"dlc\""), "{text}");
        assert_eq!(Store::open(&dir).view().markers[0].map, MapName::Dlc);
        // A stored route file naming an unknown map is left alone and
        // listed as a problem.
        std::fs::create_dir_all(dir.join("routes")).unwrap();
        std::fs::write(dir.join("routes/moon.json"), &bad).unwrap();
        let v = Store::open(&dir).view();
        assert!(
            v.problems.iter().any(|p| p.contains("unknown map")),
            "{:?}",
            v.problems
        );
        assert!(dir.join("routes/moon.json").exists());
    }

    /// Stage 71: an item stop is done by picking it up, whatever the
    /// player passes, and is never skipped.
    #[test]
    fn item_stops_go_when_picked_up_and_are_never_skipped() {
        let mut s = Store::open(&temp_dir("item-stops"));
        let item = |name: &str, x: f32, flag: u32| Waypoint {
            items: vec![flag],
            ..wp(name, x, 2000.)
        };
        let r = s
            .create_route(&NewRoute {
                quest: String::new(),
                name: "Items".into(),
                waypoints: vec![
                    item("Rune Arc", 1000., 11),
                    item("Stone", 1005., 12),
                    wp("Spot", 1010., 2000.),
                    wp("Grace", 1015., 2000.),
                    item("Far", 3000., 13),
                ],
                ..serde_json::from_str("{\"name\":\"Items\"}").unwrap()
            })
            .unwrap();
        s.set_active(Some(&r.id)).unwrap();
        let mut watch = ItemWatch::default();
        let mut on: Vec<u32> = Vec::new();
        let mut look = |s: &mut Store, x: f32, on: &[u32]| {
            let seen = s.followed().unwrap();
            watch.of(seen.route(), &Who::Character("slot0".into()));
            let states: BTreeMap<u32, ItemState> = seen
                .pending()
                .filter(|w| !w.items.is_empty())
                .map(|w| {
                    let picked = w.items.iter().all(|f| on.contains(f));
                    let near = (w.x - x).abs() <= GRACE_NEAR_M;
                    (w.id, watch.step(w.id, Some(picked), near))
                })
                .collect();
            s.observe_looks(
                MapName::Overworld,
                [x, 2000.],
                Height::default(),
                &Looks {
                    items: &|w| states.get(&w.id).copied().unwrap_or(ItemState::NotItem),
                    walked: &|_| true,
                    stands: &|_| None,
                },
                1,
            )
        };
        // At all of them, nothing picked up: the two plain stops only.
        while look(&mut s, 1010., &on) {}
        let state = |s: &Store| -> Vec<(u32, DoneState)> {
            s.routes[&r.id]
                .file
                .progress
                .iter()
                .map(|d| (d.waypoint, d.state))
                .collect()
        };
        use DoneState::Reached;
        assert_eq!(state(&s), vec![(3, Reached), (4, Reached)]);
        assert_eq!(s.next_waypoint().unwrap().waypoint.id, 1);
        // The second one first, then another character's save (all on, far
        // from the last): that one stays.
        on.push(12);
        assert!(look(&mut s, 1010., &on));
        on.extend([11, 13]);
        assert!(look(&mut s, 1010., &on));
        assert!(!look(&mut s, 1010., &on));
        assert_eq!(
            state(&s)[2..],
            [(2, Reached), (1, Reached)],
            "picked up in any order, none skipped"
        );
        // Picked up before: passing it is enough.
        assert!(look(&mut s, 3000., &on));
        assert_eq!(state(&s).len(), 5);
    }

    /// Stage 71: files of 0.5.6 and later trials load with their progress
    /// and are written back without what they did not have.
    #[test]
    fn older_route_files_keep_their_progress() {
        let dir = temp_dir("older-route");
        std::fs::create_dir_all(dir.join("routes")).unwrap();
        let old = r#"{"format":"wayfarers-codex-route","version":1,"name":"Old","radius_m":30.0,
            "waypoints":[{"id":65,"name":"Academy","x":1800.7,"y":4808.0,"map":"overworld","h":360.6},
            {"id":11,"name":"Rune Arc","x":1751.0,"y":4894.9,"map":"overworld","h":372.6},
            {"id":63,"name":"Church","x":1794.0,"y":4893.4,"map":"overworld","h":372.6,"grace":71402}],
            "progress":[{"waypoint":65,"state":"reached","unix_ms":5},
            {"waypoint":11,"state":"skipped","unix_ms":6}]}"#;
        std::fs::write(dir.join("routes/old.json"), old).unwrap();
        let mut s = Store::open(&dir);
        s.set_active(Some("old")).unwrap();
        assert_eq!(s.next_waypoint().unwrap().waypoint.id, 63);
        assert!(s.observe_at(
            MapName::Overworld,
            1794.,
            4893.4,
            Height {
                h: Some(372.6),
                ..Default::default()
            },
            9
        ));
        let file: RouteFile =
            serde_json::from_slice(&std::fs::read(dir.join("routes/old.json")).unwrap()).unwrap();
        assert_eq!(file.progress.len(), 3);
        assert_eq!(file.progress[1].state, DoneState::Skipped);
        assert!(file.waypoints.iter().all(|w| w.items.is_empty()));
        assert!(file.waypoints.iter().all(|w| w.needs.is_empty()));
        let text = std::fs::read_to_string(dir.join("routes/old.json")).unwrap();
        assert!(!text.contains("needs"), "no empty field written: {text}");
        assert!(!text.contains("quest"), "no empty field written: {text}");
    }

    /// Stage 72: a route made for a questline keeps the line's id, which
    /// the page finds it again by; an edit that does not send it keeps it.
    #[test]
    fn a_quest_s_route_keeps_its_quest_through_edits() {
        let dir = temp_dir("quest-route");
        let mut s = Store::open(&dir);
        let mut new = new_route("Sorcerer Thops's quest", vec![wp("Step 3", 1933.0, 4972.1)]);
        new.quest = " thops ".into();
        let r = s.create_route(&new).unwrap();
        assert_eq!(r.quest, "thops");
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.contains(r#""quest":"thops""#), "{json}");
        let file = std::fs::read_to_string(dir.join(format!("routes/{}.json", r.id))).unwrap();
        assert!(file.contains(r#""quest": "thops""#), "{file}");
        // An older page's edit (no "quest"): kept.
        let edit: RouteEdit = serde_json::from_str(&format!(
            r#"{{"rev":{},"name":"Thops","radius_m":30,"waypoints":[]}}"#,
            r.rev
        ))
        .unwrap();
        let r = s.update_route(&r.id, &edit).unwrap();
        assert_eq!(r.quest, "thops");
        assert_eq!(Store::open(&dir).route(&r.id).unwrap().quest, "thops");
        // Cleared only when sent empty.
        let r = s
            .update_route(
                &r.id,
                &RouteEdit {
                    quest: Some(String::new()),
                    rev: r.rev,
                    name: r.name.clone(),
                    radius_m: r.radius_m,
                    waypoints: Vec::new(),
                    by_hand: false,
                },
            )
            .unwrap();
        assert!(r.quest.is_empty());
        let json = serde_json::to_string(&r).unwrap();
        assert!(!json.contains("\"quest\":"), "{json}");
    }

    /// Stage 72: a stop that waits on a quest carries what it waits on,
    /// through a save and to the guide; the page clears it, and "skip"
    /// skips that stop alone.
    #[test]
    fn a_stop_waiting_on_a_quest_keeps_its_note_and_can_be_skipped() {
        let dir = temp_dir("quest-stop");
        let mut s = Store::open(&dir);
        let gated = Waypoint {
            items: vec![400360],
            needs: "  Sorcerer Thops's quest ".into(),
            ..wp("Thops's Bell Bearing", 1933.0, 4972.1)
        };
        let r = s
            .create_route(&new_route(
                "Academy",
                vec![
                    wp("first", 1000.0, 2000.0),
                    wp("second", 1100.0, 2000.0),
                    gated,
                ],
            ))
            .unwrap();
        assert_eq!(r.waypoints[2].needs, "Sorcerer Thops's quest", "trimmed");
        let file = std::fs::read_to_string(dir.join(format!("routes/{}.json", r.id))).unwrap();
        assert!(
            file.contains(r#""needs": "Sorcerer Thops's quest""#),
            "{file}"
        );
        assert_eq!(file.matches("needs").count(), 1, "only where set: {file}");
        let reopened = Store::open(&dir);
        assert_eq!(
            reopened.route(&r.id).unwrap().waypoints[2].needs,
            "Sorcerer Thops's quest"
        );

        // Too long for a line in the game: refused, as a long name is.
        let mut ws = r.waypoints.clone();
        ws[2].needs = "q".repeat(MAX_NAME_CHARS + 1);
        let edit = RouteEdit {
            quest: None,
            rev: r.rev,
            name: r.name.clone(),
            radius_m: r.radius_m,
            waypoints: ws,
            by_hand: false,
        };
        assert!(matches!(
            s.update_route(&r.id, &edit),
            Err(StoreError::Invalid(_))
        ));

        // "skip" from the page's JSON: that stop alone, the others stay.
        let skip: ProgressAction = serde_json::from_str(&format!(
            r#"{{"action":"skip","waypoint":{}}}"#,
            r.waypoints[2].id
        ))
        .unwrap();
        let v = s.progress(&r.id, &skip, 5).unwrap();
        assert_eq!(states(&v), [".", ".", "S"]);
        assert_eq!(v.next, Some(0));
        s.progress(
            &r.id,
            &ProgressAction::Toggle {
                waypoint: r.waypoints[0].id,
            },
            6,
        )
        .unwrap();
        let v = s
            .progress(
                &r.id,
                &ProgressAction::Skip {
                    waypoint: r.waypoints[0].id,
                },
                7,
            )
            .unwrap();
        assert_eq!(states(&v), ["R", ".", "S"], "a done one stays done");
        assert_eq!(
            s.progress(&r.id, &ProgressAction::Skip { waypoint: 999 }, 8),
            Err(StoreError::NotFound)
        );

        // The page clears it once the quest step is reached.
        let v = s.progress(&r.id, &ProgressAction::Reset, 9).unwrap();
        let mut ws = v.waypoints.clone();
        ws[2].needs.clear();
        let edit = RouteEdit {
            quest: None,
            rev: v.rev,
            name: v.name.clone(),
            radius_m: v.radius_m,
            waypoints: ws,
            by_hand: false,
        };
        let v = s.update_route(&r.id, &edit).unwrap();
        assert!(v.waypoints[2].needs.is_empty());
        let file = std::fs::read_to_string(dir.join(format!("routes/{}.json", r.id))).unwrap();
        assert!(!file.contains("needs"), "{file}");
    }

    #[test]
    fn a_marker_under_its_floor_is_reached_where_the_player_stands() {
        let wp: Waypoint = serde_json::from_value(serde_json::json!({
            "id": 1, "name": "Mimic Tear", "map": "underground",
            "x": 4871.3, "y": 7021.1, "h": -222.9
        }))
        .unwrap();
        let file = RouteFile {
            radius_m: 30.0,
            ..serde_json::from_value(serde_json::json!({
                "format": ROUTE_FORMAT, "version": 1, "name": "t", "waypoints": [wp.clone()]
            }))
            .unwrap()
        };
        let here = |z: f32, stands: Option<f32>| {
            let height = Height {
                h: Some(z),
                ..Height::default()
            };
            near_flat(
                &file,
                &wp,
                MapName::Underground,
                [4870.9, 7021.3],
                height,
                &|_| stands,
            )
        };
        assert!(!here(-193.3, None));
        assert!(here(-193.3, Some(-193.48)));
        assert!(!here(-160.0, Some(-193.48)));
    }
}
