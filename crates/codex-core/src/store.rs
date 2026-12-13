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
//! alone and reported on the page.
//!
//! Positions are map pixels on the map named by `map` (`overworld`,
//! `underground`, `dlc`; missing means `overworld`): one pixel per metre,
//! x east, y south, the same grid on every map (see `coords::map_px`). A
//! route can mix maps; a file naming a map this version does not know is
//! refused with a message.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The place of the last death (stage 51), put there by the mod: at
    /// most one in all routes, removed once reached, never exported.
    #[serde(default, skip_serializing_if = "is_false")]
    pub death: bool,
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
        w.name = clean_text(&format!("the name of {what}"), &w.name, MAX_NAME_CHARS)?;
        w.note = clean_text(&format!("the note of {what}"), &w.note, MAX_NOTE_CHARS)?;
        if w.id != 0 && !seen.insert(w.id) {
            w.id = 0;
        }
        out.push(w);
    }
    let mut next_id = seen.last().copied().unwrap_or(0).max(ids_from);
    for w in out.iter_mut().filter(|w| w.id == 0) {
        next_id += 1;
        w.id = next_id;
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
}

impl StoredRoute {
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
        }
    }
}

fn is_done(file: &RouteFile, id: u32) -> bool {
    file.progress.iter().any(|d| d.waypoint == id)
}

fn next_index(file: &RouteFile) -> Option<usize> {
    file.waypoints.iter().position(|w| !is_done(file, w.id))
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

/// A waypoint this far under the player's feet is not reached by walking
/// over it: it lies in a cave under the land, or at a cliff's foot.
pub const REACH_BELOW_M: f32 = 20.0;
/// Inside a small dungeon a waypoint is reached on its own floor: its
/// height within this of the player's.
pub const REACH_INSIDE_M: f32 = 8.0;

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
            (false, Some(w), Some(h)) => w >= h - REACH_BELOW_M,
            (false, ..) => true,
        }
    }
}

/// Watches the grace of the next waypoint: the waypoint is reached when
/// its grace's flag was seen unset while the waypoint was the next one
/// and is set now (the player lit it). A grace lit before the waypoint
/// became the next one says nothing: the player may be far from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraceWatch {
    /// The (route, waypoint, flag) last seen unlit.
    unlit: Option<(String, u32, u32)>,
}

impl GraceWatch {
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

/// Ticks off a waypoint the player is at, on `map`; true when the progress
/// changed. Waypoints on other maps count in the look-ahead but are reached
/// only on their own map.
fn observe_route(
    file: &mut RouteFile,
    map: MapName,
    x: f32,
    y: f32,
    height: Height,
    unix_ms: u64,
) -> bool {
    let r2 = file.radius_m * file.radius_m;
    let here = |w: &Waypoint| {
        w.map == map && (w.x - x).powi(2) + (w.y - y).powi(2) <= r2 && height.reaches_waypoint(w)
    };
    // The place of the last death is reached on its own: it skips nothing,
    // and passing later waypoints does not skip it.
    if let Some(w) = file
        .waypoints
        .iter()
        .find(|w| w.death && !is_done(file, w.id) && here(w))
    {
        file.progress.push(Done {
            waypoint: w.id,
            state: DoneState::Reached,
            unix_ms,
        });
        return true;
    }
    let pending: Vec<usize> = (0..file.waypoints.len())
        .filter(|&i| !file.waypoints[i].death && !is_done(file, file.waypoints[i].id))
        .take(LOOKAHEAD)
        .collect();
    let Some(pos) = pending.iter().position(|&i| here(&file.waypoints[i])) else {
        return false;
    };
    for (k, &i) in pending[..=pos].iter().enumerate() {
        file.progress.push(Done {
            waypoint: file.waypoints[i].id,
            state: if k == pos {
                DoneState::Reached
            } else {
                DoneState::Skipped
            },
            unix_ms,
        });
    }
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
    }
    Ok(())
}

/// Writes `bytes` to `path` through a temporary file and a rename.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let io = |e: std::io::Error| StoreError::Io(format!("{}: {e}", path.display()));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(io)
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
}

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
        };
        store.load_routes();
        store.load_markers();
        if let Ok(text) = std::fs::read_to_string(dir.join("state.json")) {
            match serde_json::from_str::<StateFile>(&text) {
                Ok(s) => {
                    store.active = s.active.filter(|id| store.routes.contains_key(id));
                    store.finished = s.finished.filter(|id| store.routes.contains_key(id));
                }
                Err(e) => store.problems.push(format!("state.json: {e}")),
            }
        }
        store
    }

    fn routes_dir(&self) -> PathBuf {
        self.dir.join("routes")
    }

    fn route_path(&self, id: &str) -> PathBuf {
        self.routes_dir().join(format!("{id}.json"))
    }

    fn load_routes(&mut self) {
        let Ok(entries) = std::fs::read_dir(self.routes_dir()) else {
            return;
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
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|t| Self::parse_route_file(&t))
            {
                Ok(file) => {
                    let rev = self.take_rev();
                    self.routes.insert(id, StoredRoute { rev, file });
                }
                Err(e) => self.problems.push(format!("{shown}: {e}")),
            }
        }
    }

    /// Parses and checks a stored or imported route file.
    fn parse_route_file(text: &str) -> Result<RouteFile, String> {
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
        Ok(RouteFile {
            format: ROUTE_FORMAT.into(),
            version: FORMAT_VERSION,
            name,
            radius_m,
            waypoints,
            progress,
            for_death: file.for_death,
        })
    }

    fn load_markers(&mut self) {
        let path = self.dir.join("markers.json");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let parsed = serde_json::from_str::<MarkersFile>(&text)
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

    pub fn next_waypoint(&self) -> Option<NextWaypoint> {
        let id = self.active.as_deref()?;
        let stored = self.routes.get(id)?;
        let index = next_index(&stored.file)?;
        let waypoint = stored.file.waypoints[index].clone();
        let onward = stored.file.waypoints[index + 1..]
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
        let id = self.new_id(&name);
        let file = RouteFile {
            format: ROUTE_FORMAT.into(),
            version: FORMAT_VERSION,
            name,
            radius_m,
            waypoints,
            progress: Vec::new(),
            for_death: false,
        };
        self.save_route(&id, &file)?;
        let rev = self.take_rev();
        let stored = StoredRoute { rev, file };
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
        let mut file = current.file.clone();
        let ids: Vec<u32> = waypoints.iter().map(|w| w.id).collect();
        file.progress.retain(|d| ids.contains(&d.waypoint));
        // A name of the player's own: the route is theirs to keep.
        file.for_death &= file.name == name;
        (file.name, file.radius_m, file.waypoints) = (name, radius_m, waypoints);
        self.save_route(id, &file)?;
        let rev = self.take_rev();
        let stored = StoredRoute { rev, file };
        let view = stored.view(id, self.options);
        self.routes.insert(id.to_string(), stored);
        Ok(view)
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
        let mut file = self
            .routes
            .get(id)
            .ok_or(StoreError::NotFound)?
            .file
            .clone();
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
            death: true,
        };
        let at = next_index(&file).unwrap_or(file.waypoints.len());
        file.waypoints.insert(at, waypoint);
        self.save_route(&id, &file)?;
        let rev = self.take_rev();
        self.routes.insert(id, StoredRoute { rev, file });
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

    /// [`Store::observe`] with the player's height: a waypoint far under
    /// the player's feet is not reached, and inside a small dungeon only
    /// one on the player's floor is (see [`Height`]).
    pub fn observe_at(
        &mut self,
        map: MapName,
        x: f32,
        y: f32,
        height: Height,
        unix_ms: u64,
    ) -> bool {
        let Some(id) = self.active.clone() else {
            return false;
        };
        let Some(stored) = self.routes.get(&id) else {
            return false;
        };
        let mut file = stored.file.clone();
        let was_walking = next_index(&file).is_some();
        if !observe_route(&mut file, map, x, y, height, unix_ms) {
            return false;
        }
        self.keep_progress(&id, file, was_walking);
        true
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
            death: false,
        }
    }

    fn new_route(name: &str, waypoints: Vec<Waypoint>) -> NewRoute {
        NewRoute {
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
            rev: r.rev,
            name: "Renamed".into(),
            radius_m: 12.0,
            waypoints: w,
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
        // A waypoint over the player (a tower's top) is reached at its
        // foot, as before; without a height known, everything is.
        assert!(s.observe_at(MapName::Overworld, 1500.0, 2000.0, land(100.0), 6));
        assert_eq!(next(&s), None);
        assert!(Height::default().reaches(Some(-500.0)) && Height::default().reaches(None));
        assert!(!land(100.0).reaches(Some(79.0)) && land(100.0).reaches(Some(81.0)));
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
            rev: v.rev,
            name: v.name.clone(),
            radius_m: v.radius_m,
            waypoints: v.waypoints.clone(),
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
                rev: v.rev,
                name: "Back there".into(),
                radius_m: v.radius_m,
                waypoints: v.waypoints.clone(),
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
                    rev: r.rev,
                    name: r.name.clone(),
                    radius_m: r.radius_m,
                    waypoints: w,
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
}
