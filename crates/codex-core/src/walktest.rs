//! Test-only walk test: does the drawn path lie on ground the character can
//! stand on?
//!
//! For each case it warps to a Site of Grace, puts the character on the
//! grace, asks for the walking path from there to a point on the map (found
//! off the game thread by the caller: [`WalkTest::wants_path`] and
//! [`WalkTest::give_path`]), then puts the character on the path every
//! [`STEP_M`] metres and checks after [`CHECK_FRAMES`] frames that it
//! stands there: no load screen (died, fell out of the world), not more
//! than [`FALL_M`] below the point (no ground), not pushed up or sideways
//! (inside geometry), and still (not falling or sliding). Deep water kills
//! the character in this game, so it shows as a load screen. It also lists
//! steep climbs along the path, which a character cannot walk up.
//!
//! Two things the game does on its own are told apart from a path off the
//! ground. A load screen with full hit points and no fall (the game sends
//! a character back to its grace after some of the test's quick moves):
//! the point is tried once more, approached in small steps from the point
//! before it; the same again is *sent back by the game*, counted with the
//! points held back (it happens where the ground belongs to one of the
//! game's large map tiles, as on the bridge to the Weeping Peninsula). And a character the game puts back onto the path behind the
//! point, twice (a boss's fog gate not open in the test save): the point
//! is *held back*, counted apart, and after two in a row at the same spot
//! the rest of the case is left unchecked.
//!
//! With `stray` on ([`WalkTest::with_stray`]) it first measures how the
//! path to the route's waypoint follows a player who leaves it
//! ([`StrayResult`]).
//!
//! A drawn path is straight between its points, which can lie far apart:
//! its height between them is a guess. Each point also carries the height
//! of the graph's ground nearest it ([`targets`]); the character is put
//! above the higher of the two and judged against both.

pub mod trial;
use serde::Serialize;

use crate::coords::{BlockId, MAP_ORIGIN_TILE, MapName, TILE_SIZE};
use crate::paths::Point;
use crate::tour::Action;
use crate::tracker::{Position, Status};

/// Frames in the world before asking for a warp.
const SETTLE_FRAMES: u32 = 60;
/// Frames after landing before moving onto the grace.
const LANDED_FRAMES: u32 = 30;
/// Frames on the grace before asking for the path.
const ON_GRACE_FRAMES: u32 = 60;
/// Frames to wait for a warp, and for the path graphs.
const GIVE_UP_FRAMES: u32 = 60 * 90;
/// Distance between checked points along the path (metres).
pub const STEP_M: f32 = 25.0;
/// Frames at a point before judging; the height must not change over the
/// last [`STILL_FRAMES`] of them (else it waits as long again).
pub const CHECK_FRAMES: u32 = 90;
const STILL_FRAMES: u32 = 30;
/// Height added when putting the character on a point.
const LIFT_M: f32 = 0.5;
/// Below the point by more than this: no ground there.
pub const FALL_M: f32 = 3.0;
/// Above it by more, or off it sideways by more: pushed out of geometry.
pub const PUSHED_UP_M: f32 = 2.0;
pub const PUSHED_SIDE_M: f32 = 2.5;
/// Still means the height changes less than this over the last frames.
const STILL_M: f32 = 0.3;
/// After a load screen, a point farther than this from the grace (a
/// legacy dungeon's inside) is reached by going back along the path, at
/// [`CATCH_UP_FRAMES`] a point, so the game loads the way as before;
/// nearer ones directly (quick moves over open land make the game send
/// the character back to the save's grace).
const CATCH_UP_FROM_M: f32 = 300.0;
const CATCH_UP_FRAMES: u32 = 60;
/// Put back along the path by more than this (metres): held back by the
/// game, when it stands within [`PUSHED_SIDE_M`] of the path there.
const HELD_BACK_M: f32 = 8.0;
/// Two points held back within this of each other: the same spot.
const HELD_SAME_M: f32 = 3.0;
/// The second try after a load screen: from the point before, after
/// [`APPROACH_WAIT_FRAMES`], [`SMALL_STEP_M`] every [`SMALL_STEP_FRAMES`].
const APPROACH_WAIT_FRAMES: u32 = 45;
const SMALL_STEP_M: f32 = 1.5;
const SMALL_STEP_FRAMES: u32 = 4;
/// The stray measurement: along the path for [`STRAY_ALONG_M`] at
/// [`STRAY_SPEED_M`] a frame (a run), then [`STRAY_ASIDE_M`] to its side
/// and on beside it for [`STRAY_ASIDE_S`] seconds.
const STRAY_FROM_M: f32 = 6.0;
const STRAY_ALONG_M: f32 = 45.0;
const STRAY_SPEED_M: f32 = 0.1;
const STRAY_ASIDE_M: f32 = 11.0;
const STRAY_ASIDE_S: f32 = 9.0;
/// Frames to wait for the route's path before the stray measurement.
const STRAY_WAIT_FRAMES: u32 = 60 * 8;
/// Frames to stay at a failed point (for page screenshots).
pub const FAILED_DWELL_FRAMES: u32 = 60 * 4;
/// A climb steeper than this (rise over run) and higher than
/// [`STEEP_RISE_M`] between two path points is listed.
const STEEP: f32 = 1.2;
const STEEP_RISE_M: f32 = 2.0;

/// One walk: from a grace to a point on the grace's map.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub label: String,
    pub grace: u32,
    pub block: BlockId,
    /// The grace in its block's frame.
    pub pos: [f32; 3],
    /// Where to walk to: a pixel on the grace's map.
    pub to: [f32; 2],
    /// The height of the floor to walk to there, if it is to be that one
    /// (a door at the foot of a cliff).
    pub h: Option<f32>,
    /// Event flags set (true) or cleared before the warp (stage 57: a
    /// gate open or closed in the run's world).
    pub flags: Vec<(u32, bool)>,
    /// Key items held (true) or not, whatever the save holds (stage 57b:
    /// a Grand Lift with its medallion or without): the world state the
    /// paths take, not the inventory.
    pub items: Vec<(u32, bool)>,
    /// Optional measured start in the grace's block (map pixel and floor).
    pub start: Option<Point>,
}

/// How the path of a case goes in the run's world (stage 57b): the gate
/// it ends at, closed, and the connections it takes (their kinds).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct WayNote {
    pub closed: Option<u32>,
    pub closed_says: Option<String>,
    pub shorter_closed: Option<u32>,
    pub via: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<crate::paths::WayNote>,
}

/// A point to check on a path.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Target {
    /// Along the path, from the start (metres, on the map).
    pub along_m: f32,
    /// The point: map pixel and the drawn line's height there.
    pub at: Point,
    /// The height of the graph's ground nearest the point.
    pub ground: Option<f32>,
    /// That ground's node (a face's middle: on the ground for sure).
    pub node: Option<[f32; 2]>,
}

impl Target {
    fn low(&self) -> f32 {
        self.ground.map_or(self.at[2], |g| g.min(self.at[2]))
    }

    fn high(&self) -> f32 {
        self.ground.map_or(self.at[2], |g| g.max(self.at[2]))
    }
}

/// How far from a point the graph's ground is looked for (metres).
pub const GROUND_NEAR_M: f32 = 8.0;

/// The points to check on `path` (as [`crate::paths::Graph::find`] gives
/// it, from the player to `to`): every [`STEP_M`] metres and its end,
/// with the ground near each. The graph never appends an unsupported goal.
pub fn targets(
    path: &[Point],
    _to: [f32; 2],
    ground: impl Fn([f32; 2], f32) -> Option<Point>,
) -> Vec<Target> {
    sample(path, STEP_M)
        .into_iter()
        .map(|(along_m, at)| {
            let g = ground([at[0], at[1]], at[2]);
            Target {
                along_m,
                at,
                ground: g.map(|g| g[2]),
                node: g.map(|g| [g[0], g[1]]),
            }
        })
        .collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct PointResult {
    /// Along the path, from the start (metres, on the map).
    pub along_m: f32,
    /// The point: map pixel and the drawn line's height there.
    pub at: Point,
    /// The graph's ground near it.
    pub ground: Option<f32>,
    /// Where the character ended up (map pixel and height).
    pub found: Option<Point>,
    pub passed: bool,
    /// Not passed, and not the path's fault: the game put the character
    /// back onto the path behind the point.
    pub held: bool,
    pub note: String,
}

/// The path to the route's waypoint, as the caller sees it each frame of
/// the stray measurement ([`WalkTest::wants_follow`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Follow {
    /// The path's number (a new one with every new path), if one is found.
    pub seq: Option<u64>,
    /// How far the character is from it (metres, on the map).
    pub off_m: Option<f32>,
    /// Searches made so far, and those dropped as the old way again.
    pub searches: u64,
    pub kept_same: u64,
    /// The time, in seconds on any steady clock.
    pub now_s: f64,
}

/// How the path to the waypoint followed a character that left it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct StrayResult {
    /// Why it was not measured, if so.
    pub note: String,
    /// Walked along the path (metres), the searches made meanwhile (none
    /// expected) and the farthest off it.
    pub along_m: f32,
    pub searches_along: u64,
    pub off_along_m: f32,
    /// Seconds from the first step aside until the character was more
    /// than the leaving distance off the path.
    pub left_after_s: Option<f32>,
    /// Seconds from then until a new path was there, and how far off the
    /// old one the character was by then.
    pub found_again_after_s: Option<f32>,
    pub off_then_m: Option<f32>,
    /// How far from the new path half a second later.
    pub off_new_m: Option<f32>,
    /// While beside the path: seconds, searches, those dropped as the old
    /// way again, new paths.
    pub aside_s: f32,
    pub searches_aside: u64,
    pub kept_same_aside: u64,
    pub new_paths_aside: u64,
}

/// Evidence from the game thread. Never use a successful retry at a
/// different position to certify the original point.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Probe {
    pub index: usize,
    pub retry: bool,
    pub frames: u32,
    pub aim: Point,
    pub actual: Option<Point>,
    pub hp_lost: Option<i32>,
    pub unix_ms: u64,
    pub block: String,
    pub frame: String,
    pub uncertain: bool,
    pub havok: Point,
    pub chunk: Point,
    pub contacts: Contacts,
}

/// Controller observations in the same physics frame as the five rays.
/// The two material fields belong to different game structures. Neither
/// is assumed to be a collision shape key or a material index in a mesh.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Controller {
    pub standing: bool,
    pub touching: bool,
    pub grounded: bool,
    pub falling: bool,
    pub sliding_surface: bool,
    pub no_fall_damage: bool,
    pub material_param: i16,
    pub hit_material: i32,
    /// Surface normal in map axes, east, south and up.
    pub normal: Point,
    /// Raw controller and character dimensions, radius then height.
    pub hit: [f32; 2],
    pub character_hit: [f32; 2],
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Contacts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub controller: Option<Controller>,
    pub frame_number: u64,
    pub mounted: bool,
    /// Down rays at the player and 0.25 m east, west, south, north.
    /// World heights. A miss is unknown, not evidence of an open drop.
    pub heights: [Option<f32>; 5],
    pub state: crate::ways::WorldState,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CaseResult {
    pub label: String,
    pub grace: u32,
    pub map: Option<MapName>,
    pub to: [f32; 2],
    pub length_m: f32,
    pub straight_m: f32,
    /// Why the case could not be walked (no path, warp did not land).
    pub note: String,
    pub path: Vec<Point>,
    pub points: Vec<PointResult>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub probes: Vec<Probe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trial: Option<trial::Trial>,
    pub checked: usize,
    pub failed: usize,
    /// Points held back by the game (not failed), and points behind them
    /// left unchecked.
    pub held: usize,
    pub unchecked: usize,
    /// Steep climbs along the path: (along the path in metres, rise).
    pub steep: Vec<(f32, f32)>,
    /// The closed way it ends at and the connections it takes.
    pub way: WayNote,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub finished: bool,
    /// Cases walked, points checked and failed, over all cases.
    pub checked: usize,
    pub failed: usize,
    /// Points held back by the game, over all cases.
    pub held: usize,
    /// The stray measurement, when asked for.
    pub stray: Option<StrayResult>,
    pub current: usize,
    /// `settle`, `warp`, `landed`, `grace`, `path`, `stray`, `point`,
    /// `approach`, `failed` or `done`.
    pub phase: &'static str,
    /// Points failed so far (screenshots are taken when it changes).
    pub failures: usize,
    pub cases: Vec<CaseResult>,
}

#[derive(Debug)]
enum Phase {
    Settle(u32),
    Warping {
        frames: u32,
        left: bool,
    },
    Landed(u32),
    OnGrace(u32),
    /// Waiting for the path (frames waited, asked).
    Path(u32),
    /// At a point: index, frames, height `STILL_FRAMES` ago.
    Point {
        i: usize,
        frames: u32,
        heights: Vec<f32>,
    },
    Failed {
        i: usize,
        frames: u32,
    },
    /// To point `i` in small steps from the one before (after a load
    /// screen).
    Approach {
        i: usize,
        frames: u32,
    },
    Stray(Box<StrayRun>),
    Done,
}

/// What a judged point was.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    Passed,
    Failed,
    Held(Point),
}

/// The stray measurement under way.
#[derive(Debug)]
struct StrayRun {
    map: MapName,
    path: Vec<Point>,
    frames: u32,
    /// Along the path (metres) and to its side.
    along: f32,
    aside: f32,
    /// The follower's counters and path number when the walk began, and
    /// when the first step aside was made (with the time).
    began: Option<Follow>,
    turned: Option<(Follow, f64)>,
    left: Option<f64>,
    /// When the new path came, and frames since.
    again: Option<(f64, u32)>,
    seq: Option<u64>,
    result: StrayResult,
}

/// The point `along` metres along `path` and the way it runs there.
fn at_along(path: &[Point], along: f32) -> Option<(Point, [f32; 2])> {
    let mut left = along;
    for w in path.windows(2) {
        let l = dist2(&w[0], &w[1]);
        if l > 0.0 && left <= l {
            let t = left / l;
            let at = [
                w[0][0] + t * (w[1][0] - w[0][0]),
                w[0][1] + t * (w[1][1] - w[0][1]),
                w[0][2] + t * (w[1][2] - w[0][2]),
            ];
            return Some((at, [(w[1][0] - w[0][0]) / l, (w[1][1] - w[0][1]) / l]));
        }
        left -= l;
    }
    None
}

/// How far `p` is from `path` (on the map), and how far along the path
/// the nearest spot is.
fn nearest_along(path: &[Point], p: &Point) -> (f32, f32) {
    let mut best = (f32::INFINITY, 0.0);
    let mut along = 0.0;
    for w in path.windows(2) {
        let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let l = (dx * dx + dy * dy).sqrt();
        let t = if l < 1e-3 {
            0.0
        } else {
            (((p[0] - w[0][0]) * dx + (p[1] - w[0][1]) * dy) / (l * l)).clamp(0.0, 1.0)
        };
        let d = dist2(p, &[w[0][0] + t * dx, w[0][1] + t * dy, 0.0]);
        if d < best.0 {
            best = (d, along + t * l);
        }
        along += l;
    }
    best
}

pub struct WalkTest {
    trials: trial::Trials,
    cases: Vec<Case>,
    index: usize,
    phase: Phase,
    /// The points to check on the current case's path.
    targets: Vec<Target>,
    report: Report,
    /// A path request is out.
    asked: bool,
    /// How the path about to be given goes (stage 57b).
    way: WayNote,
    /// The character's hit points (now, and the least since the last
    /// move), as the caller reports them; the caller refills them at
    /// each move ([`WalkTest::refill`]).
    hp: Option<(i32, i32)>,
    least_hp: Option<i32>,
    /// Why the current point failed at the first try: it is tried once
    /// more (the collision of a bridge or a building may not be loaded
    /// yet right after a long move).
    first_try: Option<String>,
    /// After a load screen: the point to go on from, once back on the
    /// case's grace.
    resume_at: Option<usize>,
    /// Going back through the points before this one (no judging, a short
    /// stay each), so the game loads the way as it did the first time.
    catch_up: Option<usize>,
    /// The next point is approached in small steps (after a load screen).
    small_steps: bool,
    /// Where the last point of this case was held back.
    held_at: Option<Point>,
    /// The stray measurement is still to do (before the first case).
    stray_todo: bool,
    follow: Follow,
}

/// A map pixel and height in global metres on the map's grid.
fn global_of(p: &Point) -> [f32; 3] {
    [
        p[0] + (MAP_ORIGIN_TILE.0 as f32 * TILE_SIZE - TILE_SIZE / 2.0),
        p[2],
        (MAP_ORIGIN_TILE.1 as f32 * TILE_SIZE + TILE_SIZE / 2.0) - p[1],
    ]
}

/// The player's map pixel and height, on `map`.
fn here(p: &Position, map: MapName) -> Option<Point> {
    let m = p.walking().filter(|m| m.name == map)?;
    Some([m.x, m.y, p.global?.y])
}

/// Only a lower position *after* a peak is evidence of a fall. On a
/// rejected placement the game can restore the preceding, higher point
/// just before a loading screen.
fn descent(heights: &[f32]) -> f32 {
    let mut peak = f32::NEG_INFINITY;
    let mut drop = 0_f32;
    for &h in heights.iter().filter(|h| h.is_finite()) {
        peak = peak.max(h);
        drop = drop.max(peak - h);
    }
    drop
}

/// A stationary placement can be embedded under a roof. Require
/// repeated agreement between the centre ray and a downward controller
/// normal before rejecting it for this reason. Ray-only reports retain
/// the previous judgement.
fn beneath_surface(probes: &[Probe], index: usize, retry: bool) -> bool {
    let mut samples = probes
        .iter()
        .rev()
        .filter(|s| s.index == index && s.retry == retry && s.frames >= CHECK_FRAMES / 2);
    let (Some(a), Some(b)) = (samples.next(), samples.next()) else {
        return false;
    };
    a.contacts.frame_number > b.contacts.frame_number
        && a.block == b.block
        && a.frame == b.frame
        && [a, b].iter().all(|s| {
            !s.uncertain
                && !s.contacts.mounted
                && s.contacts
                    .controller
                    .as_ref()
                    .is_some_and(|c| c.grounded && !c.falling && c.normal[2] < 0.)
                && s.actual
                    .zip(s.contacts.heights[0])
                    .is_some_and(|(p, h)| h - p[2] > STILL_M)
        })
}

fn dist2(a: &Point, b: &Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Points every `step` metres along `path` (not the start; the end
/// always), with their distance along it.
pub fn sample(path: &[Point], step: f32) -> Vec<(f32, Point)> {
    let mut out = Vec::new();
    let mut along = 0.0;
    let mut next = step;
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = dist2(&a, &b);
        while l > 0.0 && along + l >= next {
            let t = (next - along) / l;
            out.push((
                next,
                [
                    a[0] + t * (b[0] - a[0]),
                    a[1] + t * (b[1] - a[1]),
                    a[2] + t * (b[2] - a[2]),
                ],
            ));
            next += step;
        }
        along += l;
    }
    if let Some(&end) = path.last()
        && path.len() > 1
        && out.last().is_none_or(|(d, _)| along - d > 1.0)
    {
        out.push((along, end));
    }
    out
}

/// Climbs steeper than a character walks up: (along the path, rise).
pub fn steep_climbs(path: &[Point]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut along = 0.0;
    for w in path.windows(2) {
        let run = dist2(&w[0], &w[1]);
        let rise = w[1][2] - w[0][2];
        if rise > STEEP_RISE_M && rise > STEEP * run {
            out.push((along, rise));
        }
        along += run;
    }
    out
}

impl WalkTest {
    pub fn new(cases: Vec<Case>) -> Self {
        let mut t = WalkTest {
            trials: Default::default(),
            cases,
            index: 0,
            phase: Phase::Settle(0),
            targets: Vec::new(),
            report: Report::default(),
            asked: false,
            way: WayNote::default(),
            hp: None,
            least_hp: None,
            first_try: None,
            resume_at: None,
            catch_up: None,
            small_steps: false,
            held_at: None,
            stray_todo: false,
            follow: Follow::default(),
        };
        if t.cases.is_empty() {
            t.phase = Phase::Done;
        }
        t.sync();
        t
    }

    /// Measures first, on the first case's path, how the path to the
    /// route's waypoint follows a character that leaves it (the route's
    /// next waypoint must be the first case's target).
    pub fn with_stray(mut self) -> Self {
        self.stray_todo = !self.cases.is_empty();
        self
    }

    /// Whether the caller should tell the path to the route's waypoint
    /// this frame ([`WalkTest::note_follow`]).
    pub fn wants_follow(&self) -> bool {
        matches!(self.phase, Phase::Stray(_))
    }

    pub fn note_follow(&mut self, f: Follow) {
        self.follow = f;
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    pub fn is_done(&self) -> bool {
        matches!(self.phase, Phase::Done)
    }

    fn sync(&mut self) {
        self.report.current = self.index;
        self.report.phase = match self.phase {
            Phase::Settle(_) => "settle",
            Phase::Warping { .. } => "warp",
            Phase::Landed(_) => "landed",
            Phase::OnGrace(_) => "grace",
            Phase::Path(_) => "path",
            Phase::Point { .. } => "point",
            Phase::Failed { .. } => "failed",
            Phase::Approach { .. } => "approach",
            Phase::Stray(_) => "stray",
            Phase::Done => "done",
        };
        self.report.finished = self.is_done();
        self.report.checked = self.report.cases.iter().map(|c| c.checked).sum();
        self.report.failed = self.report.cases.iter().map(|c| c.failed).sum();
        self.report.held = self.report.cases.iter().map(|c| c.held).sum();
        self.report.failures = self.report.failed;
    }

    /// The path the test waits for: map, from (pixel and height), to.
    /// The caller finds it off the game thread and calls
    /// [`WalkTest::give_path`].
    pub fn wants_path(&mut self, p: &Position) -> Option<(MapName, Point, [f32; 2], Option<f32>)> {
        if !matches!(self.phase, Phase::Path(_)) || self.asked {
            return None;
        }
        let map = p.walking()?.name;
        let from = here(p, map)?;
        self.asked = true;
        let case = &self.cases[self.index];
        Some((map, from, case.to, case.h))
    }

    /// A warp, death or respawn can relocate the player while a search
    /// runs. Never start placements across that discontinuity.
    pub fn give_path_at(
        &mut self,
        p: &Position,
        map: MapName,
        from: Point,
        found: Result<(Vec<Point>, f32, Vec<Target>), String>,
    ) {
        if !self.asked || !matches!(self.phase, Phase::Path(_)) {
            return;
        }
        if p.frame != self.cases[self.index].block.name()
            || p.frame_uncertain
            || p.settling
            || !here(p, map).is_some_and(|at| {
                dist2(&from, &at) <= PUSHED_SIDE_M && (at[2] - from[2]).abs() <= FALL_M
            })
        {
            self.skip_case(p, "lost the grace while waiting for a path");
            self.sync();
            return;
        }
        self.give_path(map, from, found);
    }

    /// The path asked for (smoothed points as drawn, its length and the
    /// points to check: [`targets`]), or why there is none.
    pub fn give_path(
        &mut self,
        map: MapName,
        from: Point,
        found: Result<(Vec<Point>, f32, Vec<Target>), String>,
    ) {
        if !matches!(self.phase, Phase::Path(_)) {
            return;
        }
        self.asked = false;
        if self.stray_todo {
            self.stray_todo = false;
            match found {
                Ok((path, ..)) if crate::paths::length(&path) > STRAY_ALONG_M + 60.0 => {
                    self.phase = Phase::Stray(Box::new(StrayRun {
                        map,
                        path,
                        frames: 0,
                        along: STRAY_FROM_M,
                        aside: 0.0,
                        began: None,
                        turned: None,
                        left: None,
                        again: None,
                        seq: None,
                        result: StrayResult::default(),
                    }));
                }
                _ => {
                    self.report.stray = Some(StrayResult {
                        note: "no path long enough from the first case's grace".into(),
                        ..Default::default()
                    });
                    self.phase = Phase::Settle(0);
                }
            }
            self.sync();
            return;
        }
        let case = &self.cases[self.index];
        let mut r = CaseResult {
            label: case.label.clone(),
            grace: case.grace,
            map: Some(map),
            to: case.to,
            straight_m: dist2(&from, &[case.to[0], case.to[1], 0.0]),
            way: std::mem::take(&mut self.way),
            ..Default::default()
        };
        // Physical calibration must be possible even when the graph
        // under test rejects the edge. Do not synthesize a successful
        // path or run placement checks for a controller-only case.
        if self.independent_trial(&case.label) {
            r.note = "controller trial only".into();
            self.targets.clear();
            self.report.cases.push(r);
            self.phase = Phase::Point {
                i: 0,
                frames: 0,
                heights: Vec::new(),
            };
            self.sync();
            return;
        }
        match found {
            Ok((path, length, targets)) => {
                r.length_m = length;
                r.steep = steep_climbs(&path);
                self.targets = targets;
                r.path = path;
                self.report.cases.push(r);
                if self.targets.is_empty() {
                    self.next();
                } else {
                    self.phase = Phase::Point {
                        i: 0,
                        frames: 0,
                        heights: Vec::new(),
                    };
                }
            }
            Err(e) => {
                r.note = format!("no path: {e}");
                self.report.cases.push(r);
                self.next();
            }
        }
        self.sync();
    }

    fn skip_case(&mut self, p: &Position, note: &str) {
        let case = &self.cases[self.index];
        self.report.cases.push(CaseResult {
            label: case.label.clone(),
            grace: case.grace,
            map: p.map.map(|m| m.name),
            to: case.to,
            note: note.to_string(),
            ..Default::default()
        });
        self.next();
    }

    fn next(&mut self) {
        self.index += 1;
        self.first_try = None;
        self.resume_at = None;
        self.catch_up = None;
        self.small_steps = false;
        self.held_at = None;
        self.targets.clear();
        self.asked = false;
        self.phase = if self.index >= self.cases.len() {
            Phase::Done
        } else {
            Phase::Settle(0)
        };
    }

    /// Moves the character onto target `i` of the path.
    fn move_to(&self, p: &Position, i: usize) -> Action {
        let Some(g) = p.global else {
            return Action::Nothing;
        };
        let target = &self.targets[i];
        let t = global_of(&self.aim(i));
        Action::MoveBy([t[0] - g.x, target.high() + LIFT_M - g.y, t[2] - g.z])
    }

    /// Where point `i` is tried: on the drawn line, or at the second try
    /// at the graph's node nearest it (the line may cross a small
    /// obstacle the graph goes around: a pillar, a lamp).
    fn aim(&self, i: usize) -> Point {
        let t = &self.targets[i];
        match (self.first_try.is_some(), t.node, t.ground) {
            (true, Some(n), Some(h)) => [n[0], n[1], h],
            _ => t.at,
        }
    }

    /// Whether the height changed over the last [`STILL_FRAMES`] frames.
    fn moving(heights: &[f32]) -> bool {
        let n = STILL_FRAMES as usize;
        heights.len() > n && {
            let last = &heights[heights.len() - n..];
            let (lo, hi) = last
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &h| {
                    (a.min(h), b.max(h))
                });
            hi - lo > STILL_M
        }
    }

    /// Whether the game put the character back onto the path behind
    /// point `i`: where it stands now is on the path, well before the
    /// point.
    fn held_back(&self, i: usize, found: &Point) -> Option<f32> {
        let t = &self.targets[i];
        let path = &self.report.cases.last()?.path;
        let (off, along) = nearest_along(path, found);
        (dist2(found, &self.aim(i)) > HELD_BACK_M
            && off <= PUSHED_SIDE_M
            && along < t.along_m - HELD_BACK_M / 2.0)
            .then_some(t.along_m - along)
    }

    /// A load screen at point `i`, recorded, and on from the next point:
    /// failed, or with `sent_back` (full hit points and no fall at both
    /// tries, the second in small steps) the game's own doing, counted
    /// with the points held back.
    fn load_screen_failed(&mut self, i: usize, note: String, sent_back: bool) {
        let t = self.targets[i];
        if let Some(c) = self.report.cases.last_mut() {
            c.points.push(PointResult {
                along_m: t.along_m,
                at: t.at,
                ground: t.ground,
                found: None,
                passed: false,
                held: sent_back,
                note,
            });
            c.checked += 1;
            if sent_back {
                c.held += 1;
            } else {
                c.failed += 1;
            }
        }
        self.first_try = None;
        self.small_steps = false;
        if i + 1 < self.targets.len() {
            self.resume_at = Some(i + 1);
            self.phase = Phase::Settle(0);
        } else {
            self.next();
        }
    }

    /// Judges point `i`: `None` to try it once more, else what it was
    /// (and records it).
    fn judge(&mut self, i: usize, p: &Position, heights: &[f32]) -> Option<Outcome> {
        let t = self.targets[i];
        let map = self.report.cases.last().and_then(|c| c.map);
        let found = map.and_then(|m| here(p, m));
        let note =
            match found {
                None => "not on the map after the move".to_string(),
                Some(f) => {
                    let side = dist2(&f, &self.aim(i));
                    if f[2] < t.low() - FALL_M {
                        format!("fell {:.1} m: no ground here", t.low() - f[2])
                    } else if f[2] > t.high() + PUSHED_UP_M {
                        format!("pushed up {:.1} m: inside geometry?", f[2] - t.high())
                    } else if side > PUSHED_SIDE_M {
                        format!("pushed {side:.1} m sideways: inside geometry?")
                    } else if Self::moving(heights) {
                        "still falling or sliding".to_string()
                    } else if self.report.cases.last().is_some_and(|case| {
                        beneath_surface(&case.probes, i, self.first_try.is_some())
                    }) {
                        "stationary below the surface with a downward contact normal".to_string()
                    } else {
                        String::new()
                    }
                }
            };
        let passed = note.is_empty();
        if !passed && self.first_try.is_none() {
            self.first_try = Some(note);
            return None;
        }
        let aside = dist2(&self.aim(i), &t.at);
        let back = found
            .filter(|_| !passed)
            .and_then(|f| self.held_back(i, &f));
        let note = match (self.first_try.take(), back, found) {
            (_, Some(back), Some(f)) => format!(
                "held back by the game: put back {back:.0} m along the path to ({:.0}, {:.0}) \
                 at both tries (a fog gate not open in the test save?)",
                f[0], f[1]
            ),
            (Some(first), ..) if passed && first.starts_with("load screen") => format!(
                "stood when approached in small steps, at the graph's node {aside:.1} m from \
                 the line (first: {first})"
            ),
            (Some(first), ..) if passed => format!(
                "stood at the second try, at the graph's node {aside:.1} m from the line \
                 (first: {first})"
            ),
            (Some(_), ..) => format!("{note} (twice; the second at the node {aside:.1} m away)"),
            (None, ..) => note,
        };
        let passed = passed || note.starts_with("stood ");
        let note = match self.hp_lost() {
            Some(l) if note.is_empty() => format!("ok, lost {l} HP (enemies?)"),
            Some(l) => format!("{note}; lost {l} HP (enemies?)"),
            None => note,
        };
        if let Some(c) = self.report.cases.last_mut() {
            c.points.push(PointResult {
                along_m: t.along_m,
                at: t.at,
                ground: t.ground,
                found,
                passed,
                held: back.is_some(),
                note,
            });
            c.checked += 1;
            if back.is_some() {
                c.held += 1;
            } else if !passed {
                c.failed += 1;
            }
        }
        Some(match (back, found) {
            (Some(_), Some(f)) => Outcome::Held(f),
            _ if passed => Outcome::Passed,
            _ => Outcome::Failed,
        })
    }

    /// One frame of the stray measurement: the move to make, or `None`
    /// when it is over (the result is in the report).
    fn stray_step(&mut self, p: &Position) -> Option<Action> {
        use crate::navigate::LEAVING_M;
        let follow = self.follow;
        let Phase::Stray(run) = &mut self.phase else {
            return None;
        };
        let now = follow.now_s;
        run.frames += 1;
        let done = |run: &mut StrayRun, note: &str| {
            run.result.note = note.to_string();
            None
        };
        let Some(began) = run.began else {
            // The route's path must be there first.
            if follow.seq.is_some() {
                run.began = Some(follow);
                run.seq = follow.seq;
            } else if run.frames > STRAY_WAIT_FRAMES {
                let r = done(run, "no walking path to the route's waypoint");
                self.report.stray = Some(run.result.clone());
                return r;
            }
            return Some(Action::Nothing);
        };
        let (Some(g), Some(_)) = (p.global, here(p, run.map)) else {
            let r = done(run, "left the map during the measurement");
            self.report.stray = Some(run.result.clone());
            return r;
        };
        let off = follow.off_m.unwrap_or(0.0);
        run.along += STRAY_SPEED_M;
        match run.turned {
            None => {
                run.result.along_m = run.along - STRAY_FROM_M;
                run.result.searches_along = follow.searches - began.searches;
                run.result.off_along_m = run.result.off_along_m.max(off);
                if run.along >= STRAY_FROM_M + STRAY_ALONG_M {
                    run.turned = Some((follow, now));
                }
            }
            Some((then, turned)) => {
                run.aside = (run.aside + STRAY_SPEED_M).min(STRAY_ASIDE_M);
                let r = &mut run.result;
                r.aside_s = (now - turned) as f32;
                r.searches_aside = follow.searches - then.searches;
                r.kept_same_aside = follow.kept_same - then.kept_same;
                if follow.seq != run.seq {
                    run.seq = follow.seq;
                    r.new_paths_aside += 1;
                    if run.again.is_none() {
                        run.again = Some((now, 0));
                        r.found_again_after_s = Some((now - run.left.unwrap_or(turned)) as f32);
                    }
                } else if run.again.is_none() {
                    // Off the path it left (the new one starts under it).
                    r.off_then_m = Some(off);
                    if run.left.is_none() && off > LEAVING_M {
                        run.left = Some(now);
                        r.left_after_s = Some((now - turned) as f32);
                    }
                }
                if let Some((_, n)) = &mut run.again {
                    *n += 1;
                    if *n == 30 {
                        r.off_new_m = Some(off);
                    }
                }
                if r.aside_s >= STRAY_ASIDE_S + r.left_after_s.unwrap_or(4.0) {
                    self.report.stray = Some(run.result.clone());
                    return None;
                }
            }
        }
        let Some((at, way)) = at_along(&run.path, run.along) else {
            let r = done(run, "the path ended during the measurement");
            self.report.stray = Some(run.result.clone());
            return r;
        };
        // To the right of the way it runs, never down (the ground beside
        // the path is not known).
        let aim = [
            at[0] - way[1] * run.aside,
            at[1] + way[0] * run.aside,
            at[2],
        ];
        let t = global_of(&aim);
        let up = (at[2] + 0.2 - g.y).clamp(0.0, 0.5);
        Some(Action::MoveBy([t[0] - g.x, up, t[2] - g.z]))
    }

    /// The character's hit points and their most, every frame.
    pub fn note_hp(&mut self, hp: i32, max: i32) {
        self.hp = Some((hp, max));
        self.least_hp = Some(self.least_hp.map_or(hp, |l| l.min(hp)));
    }

    /// Whether the caller should refill the hit points now (at each move
    /// onto a point: enemies hit a character standing about).
    pub fn refill(&self) -> bool {
        matches!(self.phase, Phase::Point { frames: 1, .. })
    }

    /// Hit points lost since the last move, if any.
    fn hp_lost(&self) -> Option<i32> {
        let (_, max) = self.hp?;
        let lost = max - self.least_hp?;
        (lost > 0).then_some(lost)
    }

    /// The key items of the case being walked (held or not).
    pub fn case_items(&self) -> &[(u32, bool)] {
        self.cases
            .get(self.index)
            .map_or(&[], |c| c.items.as_slice())
    }

    /// How the path about to be given goes ([`WayNote`]).
    pub fn note_way(&mut self, way: WayNote) {
        self.way = way;
    }

    /// The flags of the case being walked, set before its warp.
    pub fn case_flags(&self) -> &[(u32, bool)] {
        self.cases
            .get(self.index)
            .map_or(&[], |c| c.flags.as_slice())
    }

    /// Capture early contact and both possible judgement frames.
    /// Only the test harness calls this. No game reference leaves the frame.
    pub fn probe(&mut self, p: &Position, sample: impl FnOnce() -> Contacts) {
        let Phase::Point { i, frames, .. } = self.phase else {
            return;
        };
        // Keep mid-placement contacts too: a load screen can arrive
        // before judgement after an apparent landing on the first frame.
        if frames != 1
            && (frames == 0 || !frames.is_multiple_of(15))
            && frames + 1 != CHECK_FRAMES
            && frames + 1 != 2 * CHECK_FRAMES
        {
            return;
        }
        let aim = self.aim(i);
        let hp_lost = self.hp_lost();
        if let Some(case) = self.report.cases.last_mut() {
            case.probes.push(Probe {
                index: i,
                retry: self.first_try.is_some(),
                frames,
                aim,
                actual: case.map.and_then(|map| here(p, map)),
                hp_lost,
                unix_ms: p.unix_ms,
                block: p.block.clone(),
                frame: p.frame.clone(),
                uncertain: p.frame_uncertain || p.settling || p.status != Status::Tracking,
                havok: p.debug.havok,
                chunk: p.debug.chunk,
                contacts: sample(),
            });
        }
    }

    /// Some loading screens remove the player object completely.
    /// Deliver the same loss of contact the tracker sees without issuing
    /// any movement or advancing a warp timer.
    pub fn lost_player(&mut self, p: &Position) {
        if p.status == Status::NoPlayer
            && matches!(
                self.phase,
                Phase::Point { frames: 1.., .. } | Phase::Approach { .. }
            )
        {
            let _ = self.step(p);
        }
    }

    /// Called every frame with the latest position.
    pub fn step(&mut self, p: &Position) -> Action {
        let in_world = matches!(p.status, Status::Tracking | Status::Unmapped);
        let mut action = Action::Nothing;
        match &mut self.phase {
            Phase::Done => return Action::Nothing,
            Phase::Settle(n) => {
                if in_world {
                    *n += 1;
                }
                if *n >= SETTLE_FRAMES {
                    action = Action::Warp(self.cases[self.index].grace);
                    self.phase = Phase::Warping {
                        frames: 0,
                        left: false,
                    };
                }
            }
            Phase::Warping { frames, left } => {
                *frames += 1;
                *left |= !in_world;
                let target = self.cases[self.index].block.name();
                if *left && in_world && p.frame == target {
                    self.phase = Phase::Landed(0);
                } else if *frames >= GIVE_UP_FRAMES {
                    if self.resume_at.is_some() {
                        if let Some(c) = self.report.cases.last_mut() {
                            c.note = "could not warp back after a load screen".into();
                        }
                        self.next();
                    } else {
                        let note =
                            format!("warp did not land in the grace's block, but in {}", p.frame);
                        self.skip_case(p, &note);
                    }
                }
            }
            Phase::Landed(n) => {
                *n += 1;
                if *n >= LANDED_FRAMES {
                    let case = &self.cases[self.index];
                    if p.frame != case.block.name() || !in_world {
                        self.skip_case(p, "left the grace's block before the move");
                    } else {
                        let delta = match (case.start, p.global) {
                            (Some(at), Some(g)) => {
                                let t = global_of(&at);
                                [t[0] - g.x, t[1] + LIFT_M - g.y, t[2] - g.z]
                            }
                            _ => [
                                case.pos[0] - p.local[0],
                                case.pos[1] + 1.0 - p.local[1],
                                case.pos[2] - p.local[2],
                            ],
                        };
                        action = Action::MoveBy(delta);
                        self.phase = Phase::OnGrace(0);
                    }
                }
            }
            Phase::OnGrace(n) => {
                *n += 1;
                if *n >= ON_GRACE_FRAMES {
                    if !in_world
                        || p.frame_uncertain
                        || p.settling
                        || p.frame != self.cases[self.index].block.name()
                    {
                        if let Some(i) = self.resume_at.take() {
                            if let Some(c) = self.report.cases.last_mut() {
                                c.note = "lost the grace on return".into();
                                c.unchecked = self.targets.len().saturating_sub(i);
                            }
                            self.next();
                        } else {
                            self.skip_case(p, "lost the grace before requesting a path");
                        }
                        self.sync();
                        return Action::Nothing;
                    }
                    if let Some(start) = self.cases[self.index].start
                        && !p.walking().and_then(|m| here(p, m.name)).is_some_and(|at| {
                            dist2(&start, &at) <= 1. && (start[2] - at[2]).abs() <= 1.
                        })
                    {
                        self.skip_case(p, "did not settle on the requested start floor");
                        self.sync();
                        return Action::Nothing;
                    }
                    self.phase = match self.resume_at.take() {
                        Some(i) => {
                            let far = self
                                .report
                                .cases
                                .last()
                                .and_then(|c| c.path.first())
                                .is_some_and(|g| dist2(g, &self.targets[i].at) > CATCH_UP_FROM_M);
                            self.catch_up = far.then_some(i);
                            Phase::Point {
                                i: if far { 0 } else { i },
                                frames: 0,
                                heights: Vec::new(),
                            }
                        }
                        None => Phase::Path(0),
                    };
                }
            }
            Phase::Path(n) => {
                *n += 1;
                if *n >= GIVE_UP_FRAMES {
                    self.skip_case(p, "no path in time (graphs not ready?)");
                }
            }
            Phase::Point { i, frames, .. } if self.catch_up.is_some_and(|c| *i < c) => {
                let i = *i;
                if !in_world {
                    // The quick way back over open land brings the load
                    // screen again (walking it in small steps takes so
                    // long in the air that the game ends it): the rest of
                    // the case is left.
                    let rest = self.targets.len() - self.catch_up.unwrap_or(i);
                    if let Some(c) = self.report.cases.last_mut() {
                        c.unchecked = rest;
                        c.note = format!(
                            "a load screen again while going back along the path: {rest} points \
                             not checked"
                        );
                    }
                    self.next();
                } else if *frames == 0 {
                    *frames = 1;
                    action = self.move_to(p, i);
                } else {
                    *frames += 1;
                    if *frames >= CATCH_UP_FRAMES {
                        if self.catch_up == Some(i + 1) {
                            self.catch_up = None;
                        }
                        self.phase = Phase::Point {
                            i: i + 1,
                            frames: 0,
                            heights: Vec::new(),
                        };
                    }
                }
            }
            Phase::Stray(_) => match self.stray_step(p) {
                Some(a) => action = a,
                // Over: the first case from its grace again.
                None => self.phase = Phase::Settle(0),
            },
            Phase::Approach { i, frames } => {
                let i = *i;
                *frames += 1;
                let n = *frames;
                if !in_world {
                    let first = self.first_try.take().unwrap_or_default();
                    self.load_screen_failed(
                        i,
                        format!(
                            "sent back by the game: {first}, and again when approached in \
                             small steps"
                        ),
                        true,
                    );
                } else if n == 1 {
                    action = self.move_to(p, i - 1);
                } else if n > APPROACH_WAIT_FRAMES
                    && (n - APPROACH_WAIT_FRAMES).is_multiple_of(SMALL_STEP_FRAMES)
                    && let Some(g) = p.global
                {
                    let (a, b) = (self.targets[i - 1], self.targets[i]);
                    let k = ((n - APPROACH_WAIT_FRAMES) / SMALL_STEP_FRAMES) as f32;
                    let f = k * SMALL_STEP_M / dist2(&a.at, &b.at).max(0.1);
                    if f >= 1.0 {
                        self.small_steps = false;
                        self.phase = Phase::Point {
                            i,
                            frames: 0,
                            heights: Vec::new(),
                        };
                    } else {
                        let t = global_of(&[
                            a.at[0] + f * (b.at[0] - a.at[0]),
                            a.at[1] + f * (b.at[1] - a.at[1]),
                            a.high() + f * (b.high() - a.high()),
                        ]);
                        action = Action::MoveBy([t[0] - g.x, t[1] + LIFT_M - g.y, t[2] - g.z]);
                    }
                }
            }
            Phase::Point { i, frames, heights } => {
                let i = *i;
                if !in_world {
                    // A load screen: died (deep water, a fall, enemies) or
                    // fell out of the world. Back to the case's grace, and
                    // on from the next point; with full hit points and no
                    // fall (the game's answer to a quick move), the point
                    // once more, in small steps.
                    let fell = descent(heights);
                    let why = match (self.hp_lost(), fell > 5.0) {
                        (_, true) => format!("fell {fell:.0} m first"),
                        (Some(l), false) => format!("lost {l} HP first: enemies?"),
                        (None, false) => {
                            "no fall, full HP: the game put the character back, not a death"
                                .to_string()
                        }
                    };
                    let quiet = self.hp_lost().is_none() && fell <= 5.0;
                    let note = format!("load screen ({why})");
                    if quiet && i > 0 && self.first_try.is_none() {
                        self.first_try = Some(note);
                        self.small_steps = true;
                        self.resume_at = Some(i);
                        self.phase = Phase::Settle(0);
                    } else {
                        // Quiet again after the small steps: the game's
                        // own doing, as at the first try.
                        let first = self.first_try.take();
                        let sent_back = quiet && first.is_some();
                        let note = match first {
                            Some(_) if sent_back => format!("sent back by the game: {note}, twice"),
                            Some(first) => format!("{note} (first: {first})"),
                            None => note,
                        };
                        self.load_screen_failed(i, note, sent_back);
                    }
                } else if *frames == 0 && self.small_steps && i > 0 {
                    self.phase = Phase::Approach { i, frames: 0 };
                } else if *frames == 0 {
                    *frames = 1;
                    self.least_hp = self.hp.map(|h| h.1);
                    action = self.move_to(p, i);
                } else {
                    *frames += 1;
                    if let Some(g) = p.global {
                        heights.push(g.y);
                    }
                    // Still falling or sliding: give it as long again.
                    let wait = *frames < 2 * CHECK_FRAMES && Self::moving(heights);
                    if *frames >= CHECK_FRAMES && !wait {
                        let heights = std::mem::take(heights);
                        let outcome = self.judge(i, p, &heights);
                        // Held back at the same spot as the point before:
                        // the rest of the case lies behind it.
                        let stuck = match (outcome, self.held_at) {
                            (Some(Outcome::Held(f)), Some(was)) => dist2(&f, &was) <= HELD_SAME_M,
                            _ => false,
                        };
                        match outcome {
                            Some(Outcome::Held(f)) => self.held_at = Some(f),
                            Some(_) => self.held_at = None,
                            None => {}
                        }
                        if stuck {
                            let rest = self.targets.len() - i - 1;
                            if let Some(c) = self.report.cases.last_mut() {
                                c.unchecked = rest;
                                c.note = format!(
                                    "the game holds the character on the path at one spot: \
                                     {rest} points behind it not checked"
                                );
                            }
                            self.next();
                            self.sync();
                            return action;
                        }
                        self.phase = if outcome.is_none() {
                            Phase::Point {
                                i,
                                frames: 0,
                                heights: Vec::new(),
                            }
                        } else if outcome == Some(Outcome::Failed) {
                            Phase::Failed { i, frames: 0 }
                        } else if i + 1 < self.targets.len() {
                            Phase::Point {
                                i: i + 1,
                                frames: 0,
                                heights: Vec::new(),
                            }
                        } else {
                            self.next();
                            self.sync();
                            return action;
                        };
                    }
                }
            }
            Phase::Failed { i, frames } => {
                *frames += 1;
                if *frames >= FAILED_DWELL_FRAMES {
                    let i = *i;
                    if i + 1 < self.targets.len() {
                        self.phase = Phase::Point {
                            i: i + 1,
                            frames: 0,
                            heights: Vec::new(),
                        };
                    } else {
                        self.next();
                    }
                }
            }
        }
        self.sync();
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coords::{LegacyConv, WorldMapper};
    use crate::tracker::{RawSample, Tracker};

    #[test]
    fn samples_every_step_and_the_end() {
        let path = [[0.0, 0.0, 0.0], [60.0, 0.0, 6.0], [60.0, 10.0, 6.0]];
        let s = sample(&path, 25.0);
        let along: Vec<f32> = s.iter().map(|x| x.0).collect();
        assert_eq!(along, [25.0, 50.0, 70.0]);
        assert!((s[0].1[2] - 2.5).abs() < 1e-4);
        assert_eq!(s[2].1, [60.0, 10.0, 6.0]);
        assert!(sample(&path[..1], 25.0).is_empty());
    }

    #[test]
    fn targets_keep_the_last_real_leg_and_carry_the_ground() {
        let path = [[0.0, 0.0, 5.0], [50.0, 0.0, 5.0], [50.0, 40.0, 5.0]];
        // The final segment happens to end exactly at the waypoint.
        let t = targets(&path, [50.0, 40.0], |p, _| {
            (p[0] > 30.0).then_some([p[0], p[1], 2.0])
        });
        let along: Vec<f32> = t.iter().map(|t| t.along_m).collect();
        assert_eq!(along, [25.0, 50.0, 75.0, 90.0]);
        assert_eq!(t[0].ground, None);
        assert_eq!((t[1].low(), t[1].high()), (2.0, 5.0));
        // A path that reaches its target keeps its end.
        let t = targets(&path, [60.0, 40.0], |p, h| Some([p[0], p[1], h]));
        assert_eq!(t.last().unwrap().along_m, 90.0);
    }

    #[test]
    fn steep_climbs_are_listed_and_drops_are_not() {
        let path = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 5.0],
            [2.0, 0.0, 0.0],
            [20.0, 0.0, 3.0],
        ];
        assert_eq!(steep_climbs(&path), [(0.0, 5.0)]);
    }

    /// A fake game in the Elleh block: the character falls to the ground
    /// height `ground(x)` under wherever it is put.
    struct Game {
        tracker: Tracker,
        mapper: WorldMapper,
        block: i32,
        local: [f32; 3],
        loading: u32,
    }

    impl Game {
        fn frame(&mut self, ground: &dyn Fn(f32) -> f32) -> Position {
            if self.loading > 0 {
                self.loading -= 1;
                return self.tracker.no_player(1);
            }
            let g = ground(self.local[0]);
            if self.local[1] > g {
                self.local[1] = (self.local[1] - 1.0).max(g);
            }
            // Out of the world: a load screen, back on the grace.
            if self.local[1] < -40.0 {
                self.loading = 10;
                self.local = [0.0, 50.0, 0.0];
            }
            self.tracker.update(
                &RawSample {
                    unix_ms: 1,
                    player_ptr: 1,
                    block: self.block,
                    previous_block: -1,
                    havok: self.local,
                    chunk: [0.0; 3],
                    debug_blocks: [-1, -1],
                    game: None,
                },
                &self.mapper,
            )
        }

        fn apply(&mut self, a: Action) {
            match a {
                Action::Warp(_) => {
                    self.loading = 10;
                    self.local = [0.0, 50.0, 0.0];
                }
                Action::MoveBy(d) => {
                    for k in 0..3 {
                        self.local[k] += d[k];
                    }
                }
                Action::Nothing => {}
            }
        }
    }

    fn run(ground: &dyn Fn(f32) -> f32, path_ground: &dyn Fn(f32) -> f32) -> Report {
        run_with_nodes(ground, path_ground, 0.0)
    }

    #[test]
    fn testing_a_rejected_edge_requires_a_guard_and_never_claims_a_route() {
        for guarded in [false, true] {
            let mut t = WalkTest::new(vec![Case {
                label: "test".into(),
                grace: 312000,
                block: BlockId::from_parts(31, 20, 0, 0),
                pos: [0.; 3],
                to: [0.; 2],
                h: None,
                flags: vec![],
                items: vec![],
                start: None,
            }])
            .with_trials("test trial=1,2,6,4,3,0 drive=only");
            t.require_trial_guard();
            t.note_trial_guard(guarded);
            t.phase = Phase::Path(0);
            t.give_path(MapName::Overworld, [0.; 3], Err("unreachable".into()));
            assert!(t.report.cases[0].path.is_empty());
            assert_eq!(t.prepare_trial(), guarded);
            assert_eq!(t.is_done(), !guarded);
        }
    }

    #[test]
    fn a_respawn_during_a_search_must_not_move_to_the_previous_block() {
        let block = BlockId::from_parts(60, 42, 36, 0);
        let mut game = Game {
            tracker: Tracker::new(),
            mapper: WorldMapper::new(vec![]),
            block: block.0,
            local: [0.; 3],
            loading: 0,
        };
        let mut t = WalkTest::new(vec![Case {
            label: "respawn".into(),
            grace: 61423600,
            block,
            pos: [0.; 3],
            to: [0.; 2],
            h: None,
            flags: Vec::new(),
            items: Vec::new(),
            start: None,
        }]);
        t.phase = Phase::Path(0);
        let mut p = game.frame(&|_| 0.);
        let (map, from, _, _) = t.wants_path(&p).unwrap();
        p.frame = "m31_03_00_00".into();
        t.give_path_at(&p, map, from, Ok((vec![from], 0., vec![])));
        assert!(t.is_done());
        assert!(t.report.cases[0].note.contains("lost the grace"));
        assert!(t.report.cases[0].path.is_empty());
        assert!(matches!(t.step(&p), Action::Nothing));
    }

    /// As [`run`], the graph's nodes `shift` metres east of the line.
    fn run_with_nodes(
        ground: &dyn Fn(f32) -> f32,
        path_ground: &dyn Fn(f32) -> f32,
        shift: f32,
    ) -> Report {
        let block = BlockId::from_parts(60, 42, 36, 0);
        let mut game = Game {
            tracker: Tracker::new(),
            mapper: WorldMapper::new(Vec::<LegacyConv>::new()),
            block: block.0,
            local: [0.0, ground(0.0), 0.0],
            loading: 0,
        };
        let mut t = WalkTest::new(vec![Case {
            label: "east".into(),
            grace: 61423600,
            block,
            pos: [0.0, ground(0.0), 0.0],
            to: [0.0; 2],
            h: None,
            flags: Vec::new(),
            items: Vec::new(),
            start: None,
        }]);
        for _ in 0..20_000 {
            let p = game.frame(ground);
            if let Some((map, from, to, _)) = t.wants_path(&p) {
                // 60 m east on the map, at the path's own heights.
                let path: Vec<Point> = (0..=6)
                    .map(|k| {
                        let x = 10.0 * k as f32;
                        [from[0] + x, from[1], path_ground(x)]
                    })
                    .collect();
                let targets = targets(&path, to, |p, h| Some([p[0] + shift, p[1], h]));
                t.give_path(map, from, Ok((path, 60.0, targets)));
            }
            if p.status == Status::NoPlayer
                && matches!(
                    t.phase,
                    Phase::Point { frames: 1.., .. } | Phase::Approach { .. }
                )
            {
                t.lost_player(&p);
                continue;
            }
            t.probe(&p, Contacts::default);
            let a = t.step(&p);
            game.apply(a);
            if t.is_done() {
                break;
            }
        }
        t.report().clone()
    }

    #[test]
    fn a_path_on_the_ground_passes() {
        let r = run(&|_| 10.0, &|_| 10.0);
        assert!(r.finished);
        assert_eq!((r.checked, r.failed), (3, 0), "{:?}", r.cases);
        let along: Vec<f32> = r.cases[0].points.iter().map(|p| p.along_m).collect();
        assert_eq!(along, [25.0, 50.0, 60.0]);
    }

    #[test]
    fn a_point_that_stands_at_the_second_try_passes_with_a_note() {
        // The ground under 50 m east is missing while the character is
        // there the first time (the first try covers the first 90 calls
        // of `ground` there: collision not loaded yet), then there.
        let frames = std::cell::Cell::new(0u32);
        let r = run(
            &|x| {
                if (40.0..55.0).contains(&x) {
                    frames.set(frames.get() + 1);
                    if frames.get() <= 90 { -10.0 } else { 10.0 }
                } else {
                    10.0
                }
            },
            &|_| 10.0,
        );
        assert_eq!(r.failed, 0, "{:?}", r.cases[0].points);
        let probes: Vec<_> = r.cases[0].probes.iter().filter(|p| p.index == 1).collect();
        for (retry, expected) in [(false, -10.), (true, 10.)] {
            let attempt: Vec<_> = probes.iter().filter(|p| p.retry == retry).collect();
            assert_eq!(
                attempt.iter().map(|p| p.frames).collect::<Vec<_>>(),
                [1, 15, 30, 45, 60, 75, CHECK_FRAMES - 1]
            );
            assert_eq!(attempt.last().unwrap().actual.unwrap()[2], expected);
        }
        assert!(
            r.cases[0].points[1]
                .note
                .starts_with("stood at the second try")
        );
    }

    #[test]
    fn after_a_load_screen_the_walk_goes_on_from_the_next_point() {
        let r = run(
            &|x| {
                if (40.0..55.0).contains(&x) {
                    -60.0
                } else {
                    10.0
                }
            },
            &|_| 10.0,
        );
        assert!(r.finished);
        let notes: Vec<&str> = r.cases[0].points.iter().map(|p| p.note.as_str()).collect();
        assert_eq!((r.checked, r.failed), (3, 1), "{notes:?}");
        assert!(notes[1].starts_with("load screen (fell"), "{notes:?}");
        assert!(r.cases[0].points[2].passed);
    }

    /// A fake game that takes the test's moves as `moved(x)` says.
    fn run_moved(moved: &dyn Fn(&mut Game, f32)) -> Report {
        let block = BlockId::from_parts(60, 42, 36, 0);
        let mut game = Game {
            tracker: Tracker::new(),
            mapper: WorldMapper::new(Vec::<LegacyConv>::new()),
            block: block.0,
            local: [0.0, 10.0, 0.0],
            loading: 0,
        };
        let mut t = WalkTest::new(vec![Case {
            label: "east".into(),
            grace: 61423600,
            block,
            pos: [0.0, 10.0, 0.0],
            to: [0.0; 2],
            h: None,
            flags: Vec::new(),
            items: Vec::new(),
            start: None,
        }]);
        for _ in 0..40_000 {
            let p = game.frame(&|_| 10.0);
            if let Some((map, from, to, _)) = t.wants_path(&p) {
                let path: Vec<Point> = (0..=12)
                    .map(|k| [from[0] + 10.0 * k as f32, from[1], 10.0])
                    .collect();
                let targets = targets(&path, to, |p, h| Some([p[0], p[1], h]));
                t.give_path(map, from, Ok((path, 120.0, targets)));
            }
            let a = t.step(&p);
            let moves = matches!(a, Action::MoveBy(_));
            game.apply(a);
            if moves {
                let x = game.local[0];
                moved(&mut game, x);
            }
            if t.is_done() {
                break;
            }
        }
        assert!(t.is_done());
        t.report().clone()
    }

    #[test]
    fn a_character_put_back_onto_the_path_is_held_back_not_failed() {
        // A fog gate at 60 m east: whoever is behind it stands at 55 m
        // again.
        let r = run_moved(&|g, x| {
            if x > 60.0 {
                g.local[0] = 55.0;
            }
        });
        let c = &r.cases[0];
        let notes: Vec<&str> = c.points.iter().map(|p| p.note.as_str()).collect();
        // 25 and 50 m pass, 75 and 100 m are held back, 120 m is left.
        assert_eq!(
            (c.checked, c.failed, c.held, c.unchecked),
            (4, 0, 2, 1),
            "{notes:?}"
        );
        assert_eq!((r.failed, r.held), (0, 2));
        assert!(
            notes[2].starts_with("held back by the game: put back 20 m"),
            "{notes:?}"
        );
        assert!(c.points[2].held && !c.points[2].passed);
        assert!(
            c.note.contains("1 points behind it not checked"),
            "{}",
            c.note
        );
    }

    #[test]
    fn a_push_to_the_side_of_the_path_is_still_a_failure() {
        // Pushed 12 m off the path's side at 50 m (geometry), not back
        // along it.
        let r = run_moved(&|g, x| {
            if (x - 50.0).abs() < 0.1 {
                g.local[2] += 12.0;
            }
        });
        let c = &r.cases[0];
        assert_eq!((c.failed, c.held), (1, 0), "{:?}", c.points);
        assert!(c.points[1].note.starts_with("pushed 12.0 m sideways"));
    }

    #[test]
    fn a_return_to_a_higher_floor_is_not_a_fall() {
        assert_eq!(descent(&[1059., 1064.47]), 0.);
        assert_eq!(descent(&[459.9, 476.8]), 0.);
        assert_eq!(descent(&[481., 477., 463., 481.]), 18.);
        assert_eq!(descent(&[]), 0.);
    }

    #[test]
    fn stationary_below_the_roof_needs_a_retry() {
        let sample = |frames| Probe {
            index: 2,
            frames,
            actual: Some([5634.193, 4453.009, 459.903]),
            contacts: Contacts {
                frame_number: u64::from(frames),
                heights: [Some(460.419); 5],
                controller: Some(Controller {
                    grounded: true,
                    normal: [0., 0., -1.],
                    ..Controller::default()
                }),
                ..Contacts::default()
            },
            ..Probe::default()
        };
        let mut pair = [sample(75), sample(89)];
        assert!(beneath_surface(&pair, 2, false));
        assert!(!beneath_surface(&pair, 2, true));
        assert!(!beneath_surface(&pair[..1], 2, false));
        pair[0].contacts.controller.as_mut().unwrap().normal[2] = 1.;
        assert!(!beneath_surface(&pair, 2, false));
        pair[0] = sample(75);
        pair[1].contacts.heights[0] = None;
        assert!(!beneath_surface(&pair, 2, false));
    }

    #[test]
    fn a_quiet_load_screen_is_tried_again_in_small_steps() {
        // A move of more than 20 m at once onto 75 m east: a load screen
        // at full hit points, without a fall. In small steps it stands.
        let last = std::cell::Cell::new(0.0f32);
        let screens = std::cell::Cell::new(0);
        let r = run_moved(&|g, x| {
            if (x - 75.0).abs() < 0.1 && (x - last.get()).abs() > 20.0 {
                g.loading = 10;
                g.local = [0.0, 50.0, 0.0];
                screens.set(screens.get() + 1);
            }
            last.set(g.local[0]);
        });
        let c = &r.cases[0];
        let notes: Vec<&str> = c.points.iter().map(|p| p.note.as_str()).collect();
        assert_eq!(screens.get(), 1);
        assert_eq!((c.checked, c.failed), (5, 0), "{notes:?}");
        assert!(
            notes[2].starts_with("stood when approached in small steps")
                && notes[2].contains("first: load screen (no fall, full HP"),
            "{notes:?}"
        );
        // Every time, however it is approached: failed, and on.
        let r = run_moved(&|g, x| {
            if (70.0..80.0).contains(&x) {
                g.loading = 10;
                g.local = [0.0, 50.0, 0.0];
            }
        });
        let c = &r.cases[0];
        let notes: Vec<&str> = c.points.iter().map(|p| p.note.as_str()).collect();
        // Not a path off the ground: counted with the points held back.
        assert_eq!((c.checked, c.failed, c.held), (5, 0, 1), "{notes:?}");
        assert!(
            notes[2].starts_with("sent back by the game: load screen (no fall, full HP")
                && notes[2].ends_with("and again when approached in small steps"),
            "{notes:?}"
        );
    }

    #[test]
    fn the_stray_measurement_walks_along_and_then_beside_the_path() {
        let block = BlockId::from_parts(60, 42, 36, 0);
        let mut game = Game {
            tracker: Tracker::new(),
            mapper: WorldMapper::new(Vec::<LegacyConv>::new()),
            block: block.0,
            local: [0.0, 10.0, 0.0],
            loading: 0,
        };
        let mut t = WalkTest::new(vec![Case {
            label: "east".into(),
            grace: 61423600,
            block,
            pos: [0.0, 10.0, 0.0],
            to: [0.0; 2],
            h: None,
            flags: Vec::new(),
            items: Vec::new(),
            start: None,
        }])
        .with_stray();
        // The follower: a path along the line the character starts on,
        // found again 100 frames after the character is 7 m off it.
        let (mut line, mut seq, mut off_frames, mut searches) = (None::<f32>, 1u64, 0, 1u64);
        let mut paths = 0;
        for frame in 0..40_000 {
            let p = game.frame(&|_| 10.0);
            if let Some((map, from, to, _)) = t.wants_path(&p) {
                paths += 1;
                let path: Vec<Point> = (0..=20)
                    .map(|k| [from[0] + 10.0 * k as f32, from[1], 10.0])
                    .collect();
                let targets = targets(&path, to, |p, h| Some([p[0], p[1], h]));
                t.give_path(map, from, Ok((path, 200.0, targets)));
            }
            if t.wants_follow() {
                let y = p.map.unwrap().y;
                let l = *line.get_or_insert(y);
                let off = (y - l).abs();
                off_frames = if off > 7.0 { off_frames + 1 } else { 0 };
                if off_frames == 100 {
                    line = Some(y);
                    seq += 1;
                    searches += 1;
                }
                t.note_follow(Follow {
                    seq: Some(seq),
                    off_m: Some((y - line.unwrap()).abs()),
                    searches,
                    kept_same: 0,
                    now_s: frame as f64 / 60.0,
                });
            }
            if p.status == Status::NoPlayer
                && matches!(
                    t.phase,
                    Phase::Point { frames: 1.., .. } | Phase::Approach { .. }
                )
            {
                t.lost_player(&p);
                continue;
            }
            t.probe(&p, Contacts::default);
            let a = t.step(&p);
            game.apply(a);
            if t.is_done() {
                break;
            }
        }
        let r = t.report();
        assert!(r.finished);
        // The first case is walked after the measurement, from its grace.
        assert_eq!((paths, r.cases.len(), r.failed), (2, 1, 0));
        let s = r.stray.clone().unwrap();
        assert_eq!(s.note, "");
        assert!(
            (s.along_m - 45.0).abs() < 0.2 && s.searches_along == 0,
            "{s:?}"
        );
        assert!(s.off_along_m < 0.5, "{s:?}");
        assert!(
            s.left_after_s.is_some() && s.found_again_after_s.is_some(),
            "{s:?}"
        );
        assert!((10.0..11.1).contains(&s.off_then_m.unwrap()), "{s:?}");
        assert!(
            (s.found_again_after_s.unwrap() - 1.65).abs() < 0.05,
            "{s:?}"
        );
        assert!(s.off_new_m.unwrap() < 4.0, "{s:?}");
        assert_eq!((s.searches_aside, s.new_paths_aside), (1, 1), "{s:?}");
    }

    #[test]
    fn a_point_over_a_small_hole_passes_at_the_node_beside_it() {
        // A pillar's hole in the ground at 48–52 m east; the graph's node
        // is 4 m west of the line's point.
        let r = run_with_nodes(
            &|x| {
                if (48.0..52.0).contains(&x) {
                    -10.0
                } else {
                    10.0
                }
            },
            &|_| 10.0,
            -4.0,
        );
        assert_eq!(r.failed, 0, "{:?}", r.cases[0].points);
        let note = &r.cases[0].points[1].note;
        assert!(
            note.starts_with("stood at the second try, at the graph's node 4.0 m"),
            "{note}"
        );
    }

    #[test]
    fn a_path_over_a_hole_fails_there() {
        // The ground drops 20 m between 40 and 55 m east; the path does not.
        let r = run(
            &|x| {
                if (40.0..55.0).contains(&x) {
                    -10.0
                } else {
                    10.0
                }
            },
            &|_| 10.0,
        );
        assert!(r.finished);
        let notes: Vec<&str> = r.cases[0].points.iter().map(|p| p.note.as_str()).collect();
        assert_eq!(r.failed, 1, "{notes:?}");
        assert!(notes[1].starts_with("fell"), "{notes:?}");
    }
}
