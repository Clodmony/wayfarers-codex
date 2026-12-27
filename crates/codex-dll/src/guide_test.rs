//! Test-only: checks of the in-game guide and the stage 9 spikes, for
//! scripted runs with the test save.
//!
//! Enabled only by the flag file `wayfarers_codex_guide.txt` next to the
//! DLL. Each line is one switch:
//!
//! - `checks`: once the player is in the world, a route "Guide check" is
//!   made with a waypoint ahead of the camera, then the guide is shown in
//!   phases (depth modes, a waypoint behind, near, another colour, off, a
//!   menu open), each held for a few seconds so the test script can take a
//!   screenshot. The report (`/api/guidetest`, and
//!   `wayfarers_codex_guidetest.json` at the end) says what was drawn.
//! - `place <grace>`: first puts the character on that grace's own
//!   position (after the warp to it), as the tour does: the warp's spawn
//!   point can be on an enemy's path.
//! - `rays`: casts rays down from the player with several filter values
//!   and logs where they hit (ground heights for the trail).
//! - `sfx <id>...`: the effects spike: asks the game's effect system to
//!   show each effect id in front of the camera (its developer path), one
//!   phase each (`sfx_<id>`).
//! - `sfxlist`: logs the effect ids the game's own data uses for graces
//!   (`BonfireWarpParam`), as candidates.
//! - `asset <name>...`: the asset spike: spawns each asset a few metres in
//!   front of the player, one phase each (`asset_<name>`), and logs whether
//!   it could be found and removed again.
//! - `fx <id> [yaw] [ahead] [up] [count] [pitch] [right] [scale] [roll] [gap] [row]`: the grace-light spike
//!   (`docs/grace-mist-research.md`): starts the game's effect `id` with
//!   the effect system's own calls (`crate::fx`), `ahead` metres in front
//!   of the camera (default 6) and `up` metres above the feet, turned
//!   `yaw` degrees from the camera's direction and tilted `pitch` degrees;
//!   `count` of them in a row `gap` metres apart (default 4), the row
//!   `right` metres to the right, each turned `roll` degrees around its
//!   own forward axis; the row runs `row` degrees to the right of the
//!   camera's view. One phase each (`fx<n>_<id>`); the effects are stopped when
//!   the phase ends and given back one phase later, with their state
//!   logged in between. The report gives each phase's mean and longest
//!   frame time.
//! - `fxrun <id> [key=value ...]`: effect `id` as runners: each instance is
//!   moved every frame along a line across the view (10 m ahead, 30 m
//!   long) and starts again at its end (`fxrun<n>_<id>`): whether an
//!   effect leaves its light behind where it was, as a trail. Keys:
//!   `speed` (metres a second, default 10), `count` (runners), `up`
//!   (metres above the feet), `circle=1` (round a circle of 8 m instead:
//!   does the trail follow a bend?), `yaw`, `pitch` and `roll` (degrees:
//!   the effect turned from its way, tilted up, rolled), `once=1` (one
//!   pass, then the effect is asked to stop: how long its light stays),
//!   `fresh=1` (at a lap's end the effect is given back and a new one
//!   starts at the beginning, instead of the live one jumping back),
//!   `len` (metres of the line used, at most 30). The runners' states
//!   are logged a second and five seconds into the phase.
//!   Given back when the phase ends.
//! - `fxdef <id> <file>`: registers the effect file `file` (a path the
//!   game can read) with the game's effect system as effect `id`
//!   (`crate::fx::define`), once, when the phases begin; the report says
//!   whether the game took it. Later `fx`, `fxrun` and `walk` lines can
//!   name the id.
//! - `view <label> <north> <east> [face]`: puts the character that many
//!   metres north and east of where the phases began and turns it (with
//!   the camera behind) to look back at that place, or `face` degrees
//!   clockwise from north (`view<n>_<label>`): a look at what stands
//!   there, a grace's own light for one, from a side of the test's
//!   choosing.
//! - `flag <id> [0|1]`: reads the game's event flag `id` and, with a
//!   second word, sets it (in the run's copy of the test save), once,
//!   when the phases begin: a grace lit (its guidance starts), or a
//!   guidance's destination reached (it ends).
//! - `lift <label> <gate> <flag> <x> <y> <h> <x> <y> <h>`: the way over a
//!   lift that is not active yet (`lift_<label>`): puts the character at
//!   the first map point, sets a waypoint at the second and the lift's
//!   activation flag off, then on, with nothing else changed. The report's
//!   `lifts` holds what the route said each time, and how many frames
//!   after the flag it was another one.
//! - `pause`: a phase with nothing new (what is left of the phase before).
//! - `health`: the character's health is kept full until the phases are
//!   over (enemies hit a character that stands about; a death would end
//!   the run at the last grace).
//! - `grace`: the grace light (the guide's style): a waypoint 120 m ahead
//!   with the style "grace" and the brightness "subtle" (`grace`: lights
//!   stand, nothing is drawn), the brightness "clear" (`grace_clear`:
//!   more lights come in, one after the other), the style
//!   "both" (`grace_both`), another waypoint to the right (`grace_turn`:
//!   the lights follow), a menu open (`grace_menu`: the light
//!   stays) and closed (`grace_back`), "drawn" (`grace_drawn`: none left),
//!   and last a failure of the grace light (`grace_fail`: every effect
//!   given back, the drawn guide stands in, the page says why).
//! - `walk <label> <style> <x> <y> [step] [max]`: walks the guide's way to
//!   the map pixel (x, y) (`h=<metres>`: on the floor at that height, a
//!   place inside a small dungeon) with the style `drawn`, `grace` or `both`: the
//!   character is put `step` metres (default 6) further along the way
//!   every few seconds, facing along it with the camera behind, for at
//!   most `max` metres (default 150). The report's `shot` names each stop
//!   (`walk_<label>_<nn>`) for the script's screenshot and `walk` lists
//!   the lights standing and the effect instances at each.
//!   A seventh word sets the grace light's brightness for the walk
//!   (`subtle`, `clear` or `day`, the default). Further words:
//!   `turn=<degrees>` faces the character that far to the right of the
//!   way (the camera behind it: 90 looks at the way from the side, 180
//!   back along it); `speed=<m/s>` makes it a ride: the character moves on
//!   every frame without stopping, with a screenshot every `step` metres.
//!   `range=<metres>` sets Path shown ahead for any style.
//!   `flow` shows it as the flow, with `fspeed` (metres a second),
//!   `apart`, `from`, `fahead` and `fup` (metres) for its look;
//!   `rays` shows the grace light as rays instead of the line; `every`,
//!   `ahead`, `up` and `gap` set the line's look instead of the
//!   setting's (a light at every n-th place, metres ahead, metres above
//!   the ground, metres of the gap around the player); `effect=<id>` the
//!   effect its lights are made of. `then=<x>,<y>` (as often as wanted)
//!   adds further waypoints to the route after the one walked to; with
//!   `rel` all of them are metres ahead and to the right of the camera's
//!   view when the walk begins.
//! - `routeoff`: stops following the route (`routeoff`: no effect left).
//! - `height <metres>`: change the live grace light setting on the same route.
//! - `home`: puts the character back where the phases began (so the next
//!   walk goes over the same ground).
//! - `time <hour> [hold]`: sets the game's clock (in memory; the run's
//!   save is a copy; `18.5` is half past six), a short phase of its own. With `hold` the clock is
//!   kept at that hour from then on (the same daylight in every phase),
//!   until a `time` line without it.
//! - `look <label> [subtle|clear|off] [key=value ...]`: the grace light
//!   with a look of the test's own on the route of the walk before it,
//!   the character standing where the walk ended (`look<n>_<label>`; the
//!   script takes a row of screenshots of it). Starts from the subtle
//!   look with every light standing; `off` shows no light at all (the
//!   picture to compare with). Keys: `density`, `copies`, `fan`, `lift`
//!   and `rise` (degrees), `apart`, `stack` and `up` (metres), `level`,
//!   `effect` (another effect id), `hold` (frames), `brightness`
//!   (`subtle`, `clear` or `day`: the setting itself, no look of the
//!   test's). Every effect of the look before is given back first.
//! - `fxprobe <from> <to>`: asks the effect system for an instance of
//!   every effect id in the range (far under the ground, given back a
//!   second later) and logs which ids it made one for.
//! - `fxlist`: at each phase's start and middle, logs which effect ids
//!   the game's effect system is playing (id: count).
//!
//! Nothing here runs without the flag file.

use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;

use codex_core::coords::map_px;
use codex_core::grace::Look;
use codex_core::guide::{GraceBrightness, GraceShape, GuideSettings, GuideStyle};
use codex_core::server::Hub;
use codex_core::store::{NewRoute, Waypoint};
use codex_core::tracker::{Position, Status};
use eldenring::cs::{
    BonfireWarpParam, CSCamExt, CSCamera, CSHavokMan, CSSfxImp, CSWorldGeomMan, ChrInsExt,
    GeometrySpawnParameters, PlayerIns, SoloParamRepository,
};
use eldenring::position::{HavokPosition, PositionDelta};
use fromsoftware_shared::FromStatic;
use serde::Serialize;

use crate::game::log;
use crate::guide::Guide;

/// Frames in the world before the checks start.
const SETTLE_FRAMES: u32 = 240;
/// Frames each phase is held.
const PHASE_FRAMES: u32 = 360;
/// Raycast filter values tried by `rays`.
const RAY_FILTERS: [u32; 8] = [0, 1, 2, 3, 0x10, 0x2000000, 0x4000000, 0xFFFFFFFF];

#[derive(Clone, Debug, Default, Serialize)]
struct PhaseResult {
    name: String,
    /// Shapes drawn in the phase's last frame and most in any frame.
    drawn_last: usize,
    drawn_max: usize,
    hud: Option<u8>,
    /// Mean and longest time between two frames in the phase.
    frame_ms: f32,
    frame_ms_max: f32,
    frame_ms_p95: f32,
    frame_ms_p99: f32,
    guide_us_mean: f32,
    #[cfg(feature = "ribbon-test")]
    frame_ms_p50: f32,
    #[cfg(feature = "ribbon-test")]
    guide_us_p50: f32,
    #[cfg(feature = "ribbon-test")]
    guide_us_p95: f32,
    #[cfg(feature = "ribbon-test")]
    samples: usize,
    #[cfg(feature = "ribbon-test")]
    ribbon_m: f32,
    #[cfg(feature = "ribbon-test")]
    ribbon_casts_max: u32,
    flow_casts: u32,
    flow_casts_max: u32,
    flow_misses: u32,
    flow_spawns: u32,
    held_max: usize,
    /// Lights of the grace light standing at the phase's end, and most.
    grace_last: usize,
    grace_max: usize,
    /// Lights fading out and effect instances held at the phase's end.
    grace_fading: usize,
    grace_held: usize,
    /// Guidance ray effects the game's effect system holds at the end
    /// (ours and the game's own at graces nearby).
    rays: Option<u32>,
    /// Item glow effects (what the line is made of) it holds then: the
    /// game's own, for items lying about, and ours.
    glows: Option<u32>,
    /// The grace light has failed for the session (and why).
    grace_failed: Option<String>,
    /// How far the look is from subtle (0) to clear (1) at the end, and
    /// the game's clock then.
    level: f32,
    clock: String,
}

/// One `look` line of the flag file.
#[derive(Clone, Copy, Debug)]
struct LookSpec {
    /// The look to show (`None`: the setting's own).
    look: Option<Look>,
    effect: Option<i32>,
    brightness: Option<GraceBrightness>,
    hold: u32,
}

fn look_spec(words: &[&str]) -> LookSpec {
    let mut look = Look {
        level: 1.0,
        ..Look::SUBTLE
    };
    let mut spec = LookSpec {
        look: None,
        effect: None,
        brightness: None,
        hold: 600,
    };
    for word in words {
        match word.split_once('=') {
            None => match *word {
                "off" => look.copies = 0,
                "clear" => look = Look::CLEAR,
                _ => {}
            },
            Some(("brightness", v)) => spec.brightness = GraceBrightness::parse(v),
            Some((k, v)) => {
                let Ok(x) = v.parse::<f32>() else { continue };
                match k {
                    "density" => look.density = x as u32,
                    "copies" => look.copies = x as u32,
                    "fan" => look.fan = x.to_radians(),
                    "lift" => look.lift = x.to_radians(),
                    "rise" => look.rise = x.to_radians(),
                    "apart" => look.apart = x,
                    "stack" => look.stack = x,
                    "up" => look.up = x,
                    "level" => look.level = x,
                    "effect" => spec.effect = Some(x as i32),
                    "hold" => spec.hold = (x as u32).clamp(60, 3600),
                    _ => {}
                }
            }
        }
    }
    if spec.brightness.is_none() {
        spec.look = Some(look);
    }
    spec
}

/// One `walk` line of the flag file.
#[derive(Clone, Debug)]
struct WalkSpec {
    path_ahead_m: u16,
    style: GuideStyle,
    brightness: GraceBrightness,
    to: [f32; 2],
    /// The height of the floor to walk to there (`h=<metres>`): a place
    /// inside a small dungeon, under the land.
    h: Option<f32>,
    /// The route's waypoints after that one (map pixels).
    then: Vec<[f32; 2]>,
    /// The waypoints are metres ahead and to the right of where the
    /// camera looks when the walk begins, not map pixels.
    rel: bool,
    step: f32,
    max: f32,
    /// The character faces this far (radians) to the right of the way,
    /// with the camera behind it: a look at the way from the side (a
    /// quarter turn) or back along it (a half turn).
    turn: f32,
    /// Metres a second for a ride: the character is moved on every frame
    /// without a stop, with a screenshot every `step` metres (0: a walk
    /// with stops).
    speed: f32,
    /// The grace light as a line or as rays, the line's look instead of
    /// the setting's, and the effect instead of the usual one.
    shape: GraceShape,
    line: Option<codex_core::line::Look>,
    effect: Option<i32>,
    /// The flow's look instead of the setting's.
    flow: Option<codex_core::flow::Look>,
}

/// A walk under way.
struct Walk {
    spec: WalkSpec,
    /// Stops so far, frames at this one, metres walked.
    stop: u32,
    frames: u32,
    walked: f32,
    /// The guide's target for the walk was there (with its path).
    started: bool,
    done: bool,
}

/// One stop of a walk.
#[derive(Clone, Debug, Default, Serialize)]
struct WalkStop {
    phase: String,
    stop: u32,
    waypoint: Option<u32>,
    searches: u64,
    plan_points: usize,
    guide_points: usize,
    corner: Option<usize>,
    plan_off_m: Option<f32>,
    local: [f32; 3],
    camera_forward: Option<[f32; 2]>,
    flow_running: usize,
    walked_m: f32,
    to_go_m: Option<f32>,
    /// A walking path is followed.
    path: bool,
    standing: usize,
    fading: usize,
    held: usize,
    rays: Option<u32>,
    drawn: usize,
    #[cfg(feature = "ribbon-test")]
    ribbon_m: f32,
    clock: String,
    level: f32,
}

/// Frames the route gets to settle with the flag off, and again with it on.
const LIFT_FRAMES: u32 = 600;

/// One `lift` line of the flag file.
#[derive(Clone, Copy, Debug)]
struct LiftSpec {
    gate: u32,
    flag: u32,
    from: [f32; 3],
    to: [f32; 3],
}

/// What a lift phase found.
#[derive(Clone, Debug, Default, Serialize)]
struct LiftSeen {
    phase: String,
    gate: u32,
    off: LiftRoute,
    on: LiftRoute,
    /// Frames from the flag to the first other route.
    changed_after: Option<u32>,
}

/// The route as the page has it, as far as the lift matters.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct LiftRoute {
    found: bool,
    length_m: f32,
    via: Vec<String>,
    closed: Option<u32>,
    inactive: bool,
    says: String,
    shorter_closed: Option<u32>,
    player: Option<[f32; 3]>,
}

impl LiftRoute {
    fn now(hub: &Hub, position: &Position) -> LiftRoute {
        let player = position
            .walking()
            .zip(position.global)
            .map(|(m, g)| [m.x, m.y, g.y]);
        let Some(i) = hub.path_view().path else {
            return LiftRoute {
                player,
                ..Default::default()
            };
        };
        LiftRoute {
            found: i.found,
            length_m: i.length_m,
            via: i.via.iter().map(|v| v.kind.to_string()).collect(),
            closed: i.blocked.as_ref().map(|b| b.id),
            inactive: i.blocked.as_ref().is_some_and(|b| b.inactive),
            says: i.blocked.map(|b| b.says).unwrap_or_default(),
            shorter_closed: i.shorter_closed.map(|b| b.id),
            player,
        }
    }
}

/// What the test asks of the character this frame.
#[derive(Clone, Copy, Debug)]
pub struct Move {
    pub by: [f32; 3],
    /// Face this way (radians clockwise from north) with the camera
    /// behind.
    pub face: Option<f32>,
}

/// One `fx` line of the flag file.
#[derive(Clone, Copy, Debug)]
struct FxSpec {
    id: i32,
    yaw: f32,
    ahead: f32,
    up: f32,
    count: usize,
    pitch: f32,
    right: f32,
    scale: f32,
    roll: f32,
    /// Metres between two of the row.
    gap: f32,
    /// The row runs this many degrees to the right of the camera's view.
    row: f32,
}

#[derive(Clone, Debug, Default, Serialize)]
struct Report {
    /// The phase now shown (the script takes its screenshot then).
    phase: String,
    /// Frames into it.
    frames: u32,
    phases: Vec<PhaseResult>,
    /// Camera forward (x, z) when the checks began.
    camera_forward: Option<[f32; 2]>,
    rays: Vec<String>,
    spikes: Vec<String>,
    /// The stop of a walk to take a screenshot of now.
    shot: String,
    walk: Vec<WalkStop>,
    lifts: Vec<LiftSeen>,
    /// Guidance ray effects the game held before any of ours.
    rays_before: Option<u32>,
    glows_before: Option<u32>,
    done: bool,
}

pub struct GuideTest {
    /// The grace to stand on, and whether that was done.
    place: Option<u32>,
    placed: bool,
    rays: bool,
    health: bool,
    sfxlist: bool,
    fxlist: bool,
    /// The phases in order (`done` last).
    phases: Vec<String>,
    settled: u32,
    phase: usize,
    frames: u32,
    started: bool,
    rays_done: bool,
    saved: Option<GuideSettings>,
    report: Report,
    written: bool,
    /// The `fx` lines, by phase name, and the effects now running.
    fx: Vec<(String, FxSpec)>,
    effects: Vec<crate::fx::Effect>,
    /// The effects of the phase before: stopped, not yet given back.
    stopped: Vec<crate::fx::Effect>,
    /// The effects of two phases before: ended, not yet given back.
    ended: Vec<crate::fx::Effect>,
    /// The player's physics position this frame.
    havok: [f32; 3],
    last_frame: Option<std::time::Instant>,
    /// Frame times of the phase: sum, count, longest (ms).
    times: (f32, u32, f32),
    frame_times: Vec<f32>,
    /// Flush together at phase end to keep disk writes out of the timings.
    flow_trace: String,
    /// The ribbon test: the guide's times of the phase, the frames of
    /// each `still` phase, and a death asked for.
    #[cfg(feature = "ribbon-test")]
    guide_times: Vec<f32>,
    #[cfg(feature = "ribbon-test")]
    stills: Vec<(String, u32)>,
    #[cfg(feature = "ribbon-test")]
    pub die: bool,
    /// The `walk` lines, by phase name, and the walk under way.
    walks: Vec<(String, WalkSpec)>,
    walk: Option<Walk>,
    /// Frames the phase is held (walks end by themselves).
    hold: u32,
    /// The `look` lines, by phase name.
    looks: Vec<(String, LookSpec)>,
    /// The hour the clock is kept at.
    clock_hold: Option<(u32, u32)>,
    /// Where the phases began (frame and place), and whether the
    /// character is to be put back there now (`home`).
    home: Option<(String, [f32; 3])>,
    go_home: bool,
    /// The effects of an `fxprobe` phase, by id.
    probe: Vec<(i32, crate::fx::Effect)>,
    /// The `fxrun` lines, by phase name, the one now running, and its
    /// runners: each effect and how far along it is.
    runs: Vec<(String, RunSpec)>,
    /// The `view` lines, by phase name: metres north and east of home
    /// and the direction to face; and the one of this phase, with
    /// whether the character was put there yet.
    views: Vec<(String, [f32; 3])>,
    view: Option<([f32; 3], bool)>,
    lifts: Vec<(String, LiftSpec)>,
    /// The lift phase under way and its frames.
    lift: Option<(LiftSpec, u32)>,
    /// The `flag` lines still to do: the flag and what to set it to.
    flags: Vec<(u32, Option<bool>)>,
    /// The `fxdef` lines still to do: effect id and file.
    defs: Vec<(i32, String)>,
    run: Option<RunSpec>,
    runners: Vec<(crate::fx::Effect, f32)>,
    /// The line the runners run along (physics coordinates): from, to.
    run_line: ([f32; 3], [f32; 3]),
}

/// One `fxrun` line of the flag file.
#[derive(Clone, Copy, Debug)]
struct RunSpec {
    id: i32,
    /// Metres a second, how many runners, metres above the feet.
    speed: f32,
    count: usize,
    up: f32,
    /// Round a circle instead of along the line.
    circle: bool,
    /// The effect turned (to the right of its way), tilted up and rolled,
    /// in radians.
    yaw: f32,
    pitch: f32,
    roll: f32,
    /// One pass only: at the end the effect is asked to stop and stays.
    once: bool,
    /// At the end of a lap the effect is given back and a new one starts
    /// at the lap's beginning (no jump of a live effect across the lap).
    fresh: bool,
    /// Metres of a lap along the line (the circle's lap is its round).
    len: f32,
}

/// Metres of a runner's lap (`fxrun`).
const RUN_M: f32 = 30.0;
/// Frames at a stop of a walk before its screenshot, and in all.
const STOP_SHOT_FRAMES: u32 = 120;
const STOP_FRAMES: u32 = 300;
/// Frames a walk waits for the guide's target and its path.
const WALK_WAIT_FRAMES: u32 = 480;

/// Presses Esc on its own thread: the press holds the key for a while,
/// and the game must run frames to see it.
fn escape() {
    std::thread::spawn(|| crate::autoload::press(crate::autoload::VK_ESCAPE));
}

/// How many of the grace rows' effect ids `sfxlist` tries.
const SFX_PHASES: usize = 4;

const CHECK_PHASES: [&str; 10] = [
    "ahead", "depth0", "depth1", "depth2", "depth3", "behind", "near", "colour", "off", "menu",
];

const GRACE_PHASES: [&str; 8] = [
    "grace",
    "grace_clear",
    "grace_both",
    "grace_turn",
    "grace_menu",
    "grace_back",
    "grace_drawn",
    "grace_fail",
];

/// The camera's forward direction on the ground (x east, z north).
pub(crate) fn camera_forward() -> Option<[f32; 2]> {
    let cam = unsafe { CSCamera::instance() }.ok()?;
    let f = cam.pers_cam_1.forward();
    let l = (f.0 * f.0 + f.2 * f.2).sqrt();
    (l > 0.01).then(|| [f.0 / l, f.2 / l])
}

impl GuideTest {
    pub fn is_done(&self) -> bool {
        self.report.done
    }

    /// The `health` line: health kept full while the phases run.
    pub fn keeps_health(&self) -> bool {
        self.health && self.started && !self.report.done
    }

    pub fn from_flag_file(dir: &Path) -> Option<GuideTest> {
        let text = std::fs::read_to_string(dir.join("wayfarers_codex_guide.txt")).ok()?;
        let mut t = GuideTest {
            place: None,
            placed: false,
            rays: false,
            health: false,
            sfxlist: false,
            fxlist: false,
            phases: Vec::new(),
            settled: 0,
            phase: 0,
            frames: 0,
            started: false,
            rays_done: false,
            saved: None,
            report: Report::default(),
            written: false,
            fx: Vec::new(),
            effects: Vec::new(),
            stopped: Vec::new(),
            ended: Vec::new(),
            havok: [0.0; 3],
            last_frame: None,
            times: (0.0, 0, 0.0),
            frame_times: Vec::new(),
            flow_trace: String::new(),
            #[cfg(feature = "ribbon-test")]
            guide_times: Vec::new(),
            #[cfg(feature = "ribbon-test")]
            stills: Vec::new(),
            #[cfg(feature = "ribbon-test")]
            die: false,
            walks: Vec::new(),
            walk: None,
            hold: PHASE_FRAMES,
            looks: Vec::new(),
            clock_hold: None,
            home: None,
            go_home: false,
            probe: Vec::new(),
            runs: Vec::new(),
            runners: Vec::new(),
            defs: Vec::new(),
            lifts: Vec::new(),
            lift: None,
            flags: Vec::new(),
            views: Vec::new(),
            view: None,
            run_line: ([0.0; 3], [0.0; 3]),
            run: None,
        };
        let (mut checks, mut sfx, mut assets) = (false, Vec::new(), Vec::new());
        let mut grace = false;
        let (mut times, mut homes) = (0, 0);
        #[cfg(feature = "ribbon-test")]
        let mut steps = 0;
        // The `fx` and `pause` phases, in the file's order.
        let (mut late, mut pauses) = (Vec::new(), 0);
        for line in text.lines() {
            let mut w = line.split_whitespace();
            match w.next() {
                Some("checks") => checks = true,
                Some("place") => t.place = w.next().and_then(|g| g.parse().ok()),
                Some("rays") => t.rays = true,
                Some("health") => t.health = true,
                Some("time") => {
                    if let Some(h) = w
                        .next()
                        .and_then(|h| h.parse::<f32>().ok())
                        .filter(|h| (0.0..24.0).contains(h))
                    {
                        times += 1;
                        let hold = if w.next() == Some("hold") {
                            "_hold"
                        } else {
                            ""
                        };
                        late.push(format!("time{times}_{h}{hold}"));
                    }
                }
                Some("walk") => {
                    let v: Vec<&str> = w.collect();
                    let num = |i: usize| v.get(i).and_then(|x| x.parse::<f32>().ok());
                    let key = |k: &str| {
                        v.iter()
                            .filter_map(|w| w.split_once('='))
                            .find(|(name, _)| *name == k)
                            .and_then(|(_, x)| x.parse::<f32>().ok())
                    };
                    if let (Some(label), Some(style), Some(x), Some(y)) = (
                        v.first(),
                        v.get(1).and_then(|s| GuideStyle::parse(s)),
                        num(2),
                        num(3),
                    ) {
                        let name = format!("walk_{label}");
                        t.walks.push((
                            name.clone(),
                            WalkSpec {
                                path_ahead_m: key("range").unwrap_or_default() as u16,
                                style,
                                brightness: v
                                    .get(6)
                                    .and_then(|b| GraceBrightness::parse(b))
                                    .unwrap_or_default(),
                                to: [x, y],
                                h: key("h"),
                                then: v
                                    .iter()
                                    .filter_map(|w| w.strip_prefix("then="))
                                    .filter_map(|w| w.split_once(','))
                                    .filter_map(|(x, y)| Some([x.parse().ok()?, y.parse().ok()?]))
                                    .collect(),
                                rel: v.contains(&"rel"),
                                step: num(4).unwrap_or(6.0).clamp(1.0, 25.0),
                                max: num(5).unwrap_or(150.0),
                                turn: key("turn").unwrap_or(0.0).to_radians(),
                                speed: key("speed").unwrap_or(0.0).clamp(0.0, 30.0),
                                shape: if v.contains(&"rays") {
                                    GraceShape::Rays
                                } else if v.contains(&"flow") {
                                    GraceShape::Flow
                                } else {
                                    GraceShape::Line
                                },
                                line: (key("every").is_some()
                                    || key("ahead").is_some()
                                    || key("up").is_some()
                                    || key("gap").is_some())
                                .then(|| {
                                    let d = codex_core::line::Look::CLEAR;
                                    codex_core::line::Look {
                                        every: key("every").unwrap_or(d.every as f32) as u32,
                                        ahead: key("ahead").unwrap_or(d.ahead),
                                        up: key("up").unwrap_or(d.up),
                                        gap: key("gap").unwrap_or(d.gap),
                                    }
                                }),
                                effect: key("effect").map(|x| x as i32),
                                flow: (key("fspeed").is_some()
                                    || key("apart").is_some()
                                    || key("from").is_some()
                                    || key("fahead").is_some()
                                    || key("fup").is_some())
                                .then(|| {
                                    let d = codex_core::flow::Look::CLEAR;
                                    codex_core::flow::Look {
                                        speed: key("fspeed").unwrap_or(d.speed),
                                        apart: key("apart").unwrap_or(d.apart),
                                        from: key("from").unwrap_or(d.from),
                                        ahead: key("fahead").unwrap_or(d.ahead),
                                        up: key("fup").unwrap_or(d.up),
                                        offset: d.offset,
                                    }
                                }),
                            },
                        ));
                        late.push(name);
                    }
                }
                Some("routeoff") => late.push("routeoff".into()),
                Some("height") => {
                    if let Some(h) = w.next().and_then(|s| s.parse::<f64>().ok()) {
                        late.push(format!("height_{h}"));
                    }
                }
                Some("home") => {
                    homes += 1;
                    late.push(format!("home{homes}"));
                }
                Some("look") => {
                    let v: Vec<&str> = w.collect();
                    if let Some(label) = v.first() {
                        let name = format!("look{}_{label}", t.looks.len());
                        t.looks.push((name.clone(), look_spec(&v[1..])));
                        late.push(name);
                    }
                }
                Some("fxprobe") => {
                    let v: Vec<i32> = w.filter_map(|x| x.parse().ok()).collect();
                    if let [from, to] = v[..] {
                        late.push(format!("fxprobe_{from}_{}", to.clamp(from, from + 399)));
                    }
                }
                Some("sfxlist") => t.sfxlist = true,
                Some("fxlist") => t.fxlist = true,
                Some("grace") => grace = true,
                Some("sfx") => sfx.extend(w.filter_map(|x| x.parse::<u32>().ok())),
                Some("asset") => assets.extend(w.map(String::from)),
                Some("fx") => {
                    let v: Vec<f32> = w.filter_map(|x| x.parse().ok()).collect();
                    let at = |i: usize, d: f32| v.get(i).copied().unwrap_or(d);
                    if let Some(&id) = v.first() {
                        let spec = FxSpec {
                            id: id as i32,
                            yaw: at(1, 0.0),
                            ahead: at(2, 6.0),
                            up: at(3, 0.0),
                            count: (at(4, 1.0) as usize).clamp(1, 400),
                            pitch: at(5, 0.0),
                            right: at(6, 0.0),
                            scale: at(7, 1.0),
                            roll: at(8, 0.0),
                            gap: at(9, 4.0),
                            row: at(10, 0.0),
                        };
                        let name = format!("fx{}_{}", t.fx.len(), spec.id);
                        t.fx.push((name.clone(), spec));
                        late.push(name);
                    }
                }
                Some("fxrun") => {
                    let v: Vec<&str> = w.collect();
                    let key = |k: &str, d: f32| {
                        v.iter()
                            .filter_map(|w| w.split_once('='))
                            .find(|(name, _)| *name == k)
                            .and_then(|(_, x)| x.parse::<f32>().ok())
                            .unwrap_or(d)
                    };
                    if let Some(id) = v.first().and_then(|x| x.parse::<i32>().ok()) {
                        let name = format!("fxrun{}_{id}", t.runs.len());
                        t.runs.push((
                            name.clone(),
                            RunSpec {
                                id,
                                speed: key("speed", 10.0),
                                count: (key("count", 1.0) as usize).clamp(1, 40),
                                up: key("up", 0.3),
                                circle: key("circle", 0.0) > 0.0,
                                yaw: key("yaw", 0.0).to_radians(),
                                pitch: key("pitch", 0.0).to_radians(),
                                roll: key("roll", 0.0).to_radians(),
                                once: key("once", 0.0) > 0.0,
                                fresh: key("fresh", 0.0) > 0.0,
                                len: key("len", RUN_M).clamp(2.0, RUN_M),
                            },
                        ));
                        late.push(name);
                    }
                }
                Some("view") => {
                    let v: Vec<&str> = w.collect();
                    let num = |i: usize| v.get(i).and_then(|x| x.parse::<f32>().ok());
                    if let (Some(label), Some(north), Some(east)) = (v.first(), num(1), num(2)) {
                        let face = num(3)
                            .map(f32::to_radians)
                            .unwrap_or_else(|| (-east).atan2(-north));
                        let name = format!("view{}_{label}", t.views.len());
                        t.views.push((name.clone(), [north, east, face]));
                        late.push(name);
                    }
                }
                Some("flag") => {
                    if let Some(id) = w.next().and_then(|x| x.parse().ok()) {
                        t.flags.push((id, w.next().map(|x| x != "0")));
                    }
                }
                Some("lift") => {
                    let v: Vec<&str> = w.collect();
                    let n: Vec<f32> = v.iter().skip(3).filter_map(|x| x.parse().ok()).collect();
                    let id = |i: usize| v.get(i).and_then(|x| x.parse::<u32>().ok());
                    if let (Some(label), Some(gate), Some(flag), &[a, b, c, d, e, f]) =
                        (v.first(), id(1), id(2), &n[..])
                    {
                        let name = format!("lift_{label}");
                        let (from, to) = ([a, b, c], [d, e, f]);
                        let spec = LiftSpec {
                            gate,
                            flag,
                            from,
                            to,
                        };
                        t.lifts.push((name.clone(), spec));
                        late.push(name);
                    }
                }
                Some("fxdef") => {
                    if let (Some(id), Some(file)) =
                        (w.next().and_then(|x| x.parse().ok()), w.next())
                    {
                        t.defs.push((id, file.to_string()));
                    }
                }
                #[cfg(feature = "ribbon-test")]
                Some("still") => {
                    if let Some(label) = w.next() {
                        let name = format!("perf_{label}");
                        let n = w.next().and_then(|n| n.parse().ok()).unwrap_or(600);
                        t.stills.push((name.clone(), n));
                        late.push(name);
                    }
                }
                // A row of screenshots of what stands (the script).
                Some("burst") => {
                    if let Some(label) = w.next() {
                        late.push(format!("burst_{label}"));
                    }
                }
                #[cfg(feature = "ribbon-test")]
                Some(word @ ("menu" | "off" | "on" | "die")) => {
                    steps += 1;
                    late.push(format!("cln{steps}_{word}"));
                }
                #[cfg(feature = "ribbon-test")]
                Some("mode") => {
                    if let Some(mode) = w.next() {
                        steps += 1;
                        late.push(format!("mode{steps}_{mode}"));
                    }
                }
                #[cfg(feature = "ribbon-test")]
                Some("warp") => {
                    if let Some(grace) = w.next() {
                        steps += 1;
                        late.push(format!("warp{steps}_{grace}"));
                    }
                }
                Some("pause") => {
                    pauses += 1;
                    late.push(format!("pause{pauses}"));
                }
                _ => {}
            }
        }
        if checks {
            t.phases.extend(CHECK_PHASES.iter().map(|p| p.to_string()));
        }
        t.phases.extend(sfx.iter().map(|id| format!("sfx_{id}")));
        t.phases.extend(assets.iter().map(|a| format!("asset_{a}")));
        if grace {
            t.phases.extend(GRACE_PHASES.map(String::from));
        }
        t.phases.extend(late);
        if !t.fx.is_empty()
            || !t.runs.is_empty()
            || t.phases.iter().any(|p| p.starts_with("fxprobe"))
        {
            // Found here, on the DLL's own thread: the search takes a moment.
            match crate::fx::resolve() {
                Ok(()) => log("guide test: the game's effect functions were found"),
                Err(e) => log(&format!("guide test: effect functions: {e}")),
            }
        }
        if !t.phases.is_empty() {
            t.phases.push("done".into());
        }
        log(&format!(
            "guide test enabled: rays {}, sfxlist {}, phases {:?}",
            t.rays, t.sfxlist, t.phases
        ));
        Some(t)
    }

    /// A route of one waypoint `ahead` metres along the camera's view and
    /// `right` metres to its right, made the active route.
    fn seed(&self, hub: &Hub, position: &Position, ahead: f32, right: f32, name: &str) -> bool {
        let (Some(g), Some(f), Some(m)) =
            (position.global, self.report.camera_forward, position.map)
        else {
            return false;
        };
        let mut at = g;
        at.x += f[0] * ahead + f[1] * right;
        at.z += f[1] * ahead - f[0] * right;
        let Some(px) = map_px(m.name, &at) else {
            return false;
        };
        log(&format!(
            "guide test: waypoint {name} {ahead} m ahead, {right} m right"
        ));
        Self::seed_px(hub, position, px, name)
    }

    /// A route of one waypoint at the pixel `px` of the player's map,
    /// made the active route.
    fn seed_px(hub: &Hub, position: &Position, px: [f32; 2], name: &str) -> bool {
        Self::seed_route(hub, position, &[px], None, name)
    }

    /// The same with a route of several waypoints, in their order; the
    /// first at the height `h`, if it has one. Inside a small dungeon
    /// the map is the one the dungeon lies under.
    fn seed_route(
        hub: &Hub,
        position: &Position,
        px: &[[f32; 2]],
        h: Option<f32>,
        name: &str,
    ) -> bool {
        let Some(m) = position.walking().or(position.map) else {
            return false;
        };
        let route = NewRoute {
            quest: String::new(),
            format: None,
            version: None,
            name: name.into(),
            radius_m: 10.0,
            waypoints: px
                .iter()
                .enumerate()
                .map(|(i, px)| Waypoint {
                    id: 0,
                    name: name.into(),
                    x: px[0],
                    y: px[1],
                    map: m.name,
                    h: h.filter(|_| i == 0),
                    dungeon: None,
                    grace: None,
                    note: String::new(),
                    items: Vec::new(),
                    death: false,
                    travel: None,
                    needs: String::new(),
                })
                .collect(),
        };
        let ok = hub
            .with_store(|s| {
                let r = s.create_route(&route).map_err(|e| e.to_string())?;
                s.set_active(Some(&r.id)).map_err(|e| e.to_string())
            })
            .map(|r| {
                r.map_err(|e| log(&format!("guide test: route: {e}")))
                    .is_ok()
            })
            .unwrap_or(false);
        hub.data_changed();
        log(&format!(
            "guide test: waypoint {name} at {:?} ({:.1}, {:.1}), {} after it",
            m.name,
            px[0][0],
            px[0][1],
            px.len() - 1
        ));
        ok
    }

    fn set_settings(hub: &Hub, f: impl FnOnce(&mut GuideSettings)) {
        let mut s = hub.guide_settings();
        f(&mut s);
        if let Err(e) = hub.set_guide_settings(s) {
            log(&format!("guide test: settings: {e}"));
        }
    }

    fn enter(&mut self, hub: &Hub, position: &Position, player: &PlayerIns, guide: &mut Guide) {
        let name = self.phases[self.phase].clone();
        self.report.phase = name.clone();
        self.frames = 0;
        log(&format!("guide test: phase {name}"));
        // The spikes' state is undone when their phase ends, and the menu
        // closed after its phase.
        self.undo_sfx();
        if !self.ended.is_empty() {
            let states: Vec<u32> = self.ended.iter().map(|e| e.state()).collect();
            self.note(format!(
                "fx: giving back {} ended effects (states one phase after the end {:?})",
                states.len(),
                &states[..states.len().min(8)]
            ));
            self.ended.clear();
        }
        if !self.stopped.is_empty() {
            let states: Vec<u32> = self.stopped.iter().map(|e| e.state()).collect();
            self.note(format!(
                "fx: ending {} stopped effects (states one phase after the stop {:?})",
                states.len(),
                &states[..states.len().min(8)]
            ));
            for e in &mut self.stopped {
                e.end();
            }
            self.ended = std::mem::take(&mut self.stopped);
        }
        if !self.effects.is_empty() {
            let states: Vec<u32> = self.effects.iter().map(|e| e.state()).collect();
            self.note(format!(
                "fx: stopping {} effects (states at the end {:?})",
                states.len(),
                &states[..states.len().min(8)]
            ));
            for e in &mut self.effects {
                e.stop();
            }
            self.stopped = std::mem::take(&mut self.effects);
        }
        if let Some(spec) = self.fx.iter().find(|(n, _)| *n == name).map(|(_, s)| *s) {
            self.fx_spawn(&name, spec);
        }
        // The runners of the phase before are given back; this phase's
        // start along a line across the view, 10 m ahead, 30 m long.
        self.runners.clear();
        self.run = self.runs.iter().find(|(n, _)| *n == name).map(|(_, s)| *s);
        if let Some(spec) = self.run {
            let f = camera_forward()
                .or(self.report.camera_forward)
                .unwrap_or([0.0, 1.0]);
            let end = |right: f32| {
                [
                    self.havok[0] + f[0] * 10.0 + f[1] * right,
                    self.havok[1] + spec.up,
                    self.havok[2] + f[1] * 10.0 - f[0] * right,
                ]
            };
            self.run_line = (end(-15.0), end(15.0));
            for k in 0..spec.count {
                let m = crate::fx::Matrix::at(self.run_line.0, 0.0, 0.0);
                if let Some(e) = crate::fx::Effect::spawn(spec.id, &m) {
                    self.runners.push((e, RUN_M * k as f32 / spec.count as f32));
                }
            }
            self.note(format!("{name}: {} runners: {spec:?}", self.runners.len()));
        }
        if self.phase > 0 && self.phases[self.phase - 1].ends_with("menu") {
            escape();
        }
        self.hold = PHASE_FRAMES;
        self.walk = None;
        self.lift = self
            .lifts
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, s)| (*s, 0));
        guide.depth_seen.clear();
        if name.starts_with("burst_") {
            self.hold = 2 * PHASE_FRAMES;
        }
        #[cfg(feature = "ribbon-test")]
        self.ribbon_enter(hub, &name);
        self.view = self
            .views
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| (*v, false));
        if name.starts_with("home") {
            self.go_home = true;
            self.hold = 120;
        }
        if let Some(h) = name.strip_prefix("height_").and_then(|m| m.parse().ok()) {
            Self::set_settings(hub, |s| s.height_m = h);
            self.hold = 180;
        }
        if let Some((hour, hold)) = name
            .strip_prefix("time")
            .and_then(|n| n.split_once('_'))
            .map(|(_, h)| (h.strip_suffix("_hold").unwrap_or(h), h.ends_with("_hold")))
            && let Ok(h) = hour.parse::<f32>()
        {
            // Hours with their fraction, as (hour, minute).
            let h = (
                (h * 60.0).round() as u32 / 60,
                (h * 60.0).round() as u32 % 60,
            );
            self.clock(Some(h));
            self.clock_hold = hold.then_some(h);
            self.hold = 180;
        }
        if let Some(spec) = self.looks.iter().find(|(n, _)| *n == name).map(|(_, s)| *s) {
            guide.grace_release_for_test();
            guide.look_override = spec.look;
            guide.effect_override = spec.effect;
            // The looks are the rays' looks.
            guide.shape_override = Some(GraceShape::Rays);
            guide.line_override = None;
            if let Some(b) = spec.brightness {
                Self::set_settings(hub, |s| s.brightness = b);
            }
            self.hold = spec.hold;
            self.note(format!("{name}: {spec:?}"));
        }
        if let Some((from, to)) = name
            .strip_prefix("fxprobe_")
            .and_then(|r| r.split_once('_'))
            .and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?)))
        {
            let m = crate::fx::Matrix::at(
                [self.havok[0], self.havok[1] - 300.0, self.havok[2]],
                0.0,
                0.0,
            );
            for id in from..=to {
                if let Some(e) = crate::fx::Effect::spawn(id, &m) {
                    self.probe.push((id, e));
                }
            }
            self.note(format!(
                "{name}: an instance for {} of {} ids",
                self.probe.len(),
                to - from + 1
            ));
            self.hold = 120;
        }
        if let Some(spec) = self
            .walks
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, s)| s.clone())
        {
            self.saved.get_or_insert_with(|| hub.guide_settings());
            let mut route = vec![spec.to];
            route.extend_from_slice(&spec.then);
            if spec.rel
                && let (Some(g), Some(f), Some(m)) = (
                    position.global,
                    camera_forward().or(self.report.camera_forward),
                    position.map,
                )
            {
                for p in &mut route {
                    let mut at = g;
                    at.x += f[0] * p[0] + f[1] * p[1];
                    at.z += f[1] * p[0] - f[0] * p[1];
                    if let Some(px) = map_px(m.name, &at) {
                        *p = px;
                    }
                }
            }
            Self::seed_route(hub, position, &route, spec.h, &name);
            let (style, brightness, shape) = (spec.style, spec.brightness, spec.shape);
            guide.look_override = None;
            guide.effect_override = spec.effect;
            guide.line_override = spec.line;
            guide.flow_override = spec.flow;
            guide.shape_override = None;
            Self::set_settings(hub, |s| {
                *s = GuideSettings {
                    style,
                    brightness,
                    shape,
                    path_ahead_m: spec.path_ahead_m,
                    ..Default::default()
                }
            });
            self.walk = Some(Walk {
                spec,
                stop: 0,
                frames: 0,
                walked: 0.0,
                started: false,
                done: false,
            });
        }
        if let Some(id) = name.strip_prefix("sfx_").and_then(|i| i.parse().ok()) {
            self.sfx(id);
        } else if let Some(asset) = name.strip_prefix("asset_") {
            self.asset(asset, player);
        }
        #[cfg(feature = "ribbon-test")]
        if name.starts_with("mode") {
            guide.ribbon_mode = name.split_once('_').and_then(|(_, m)| m.parse().ok());
        }
        match name.as_str() {
            "ahead" => {
                self.saved = Some(hub.guide_settings());
                self.seed(hub, position, 120.0, -15.0, "Guide check ahead");
            }
            "depth0" | "depth1" | "depth2" | "depth3" => {
                guide.depth_mode = name[5..].parse().ok();
            }
            "behind" => {
                guide.depth_mode = None;
                self.seed(hub, position, -60.0, 8.0, "Guide check behind");
            }
            "near" => {
                self.seed(hub, position, 18.0, -5.0, "Guide check near");
            }
            "colour" => {
                self.seed(hub, position, 90.0, -20.0, "Guide check colour");
                Self::set_settings(hub, |s| s.color = "#40a0ff".into());
            }
            "off" => Self::set_settings(hub, |s| s.enabled = false),
            "grace" => {
                self.saved.get_or_insert_with(|| hub.guide_settings());
                self.seed(hub, position, 120.0, -10.0, "Grace check ahead");
                Self::set_settings(hub, |s| {
                    *s = GuideSettings {
                        style: GuideStyle::Grace,
                        brightness: GraceBrightness::Subtle,
                        ..Default::default()
                    }
                });
            }
            "grace_clear" => Self::set_settings(hub, |s| s.brightness = GraceBrightness::Clear),
            "grace_both" => Self::set_settings(hub, |s| s.style = GuideStyle::Both),
            "grace_turn" => {
                self.seed(hub, position, 60.0, 70.0, "Grace check right");
            }
            "grace_menu" => escape(),
            "grace_drawn" => Self::set_settings(hub, |s| s.style = GuideStyle::Drawn),
            "grace_fail" => {
                Self::set_settings(hub, |s| s.style = GuideStyle::Grace);
                guide.grace_fail_for_test();
            }
            "routeoff" => {
                let _ = hub.with_store(|s| s.set_active(None));
                hub.data_changed();
            }
            "menu" => {
                Self::set_settings(hub, |s| s.enabled = true);
                escape();
            }
            "done" => {
                if let Some(s) = self.saved.take()
                    && let Err(e) = hub.set_guide_settings(s)
                {
                    log(&format!("guide test: settings: {e}"));
                }
                self.report.done = true;
            }
            _ => {}
        }
        self.fx_census("start");
        self.report.phases.push(PhaseResult {
            name,
            ..Default::default()
        });
    }

    fn rays(&mut self, player: &PlayerIns, havok: HavokPosition) {
        let Ok(havok_man) = (unsafe { CSHavokMan::instance() }) else {
            self.report.rays.push("CSHavokMan not found".into());
            return;
        };
        let origin = HavokPosition(havok.0, havok.1 + 3.0, havok.2, 0.0);
        for filter in RAY_FILTERS {
            let hit = havok_man.phys_world.cast_ray(
                filter,
                &origin,
                PositionDelta(0.0, -30.0, 0.0),
                player,
            );
            let line = format!(
                "filter {filter:#x}: {}",
                hit.map_or("no hit".into(), |h| format!(
                    "hit {:.2} m below the feet",
                    havok.1 - h.1
                ))
            );
            log(&format!("guide test: ray {line}"));
            self.report.rays.push(line);
        }
    }

    /// Sets the game's clock to `hour` (in memory only: the run's save
    /// is a copy), or only reads it. Gives the time as text.
    fn clock(&mut self, hour: Option<(u32, u32)>) -> String {
        let Ok(t) = (unsafe { eldenring::cs::WorldAreaTime::instance_mut() }) else {
            return "unknown".into();
        };
        let before = format!("{:02}:{:02}", t.clock.hours(), t.clock.minutes());
        if let Some((h, m)) = hour {
            t.clock.date.set_hours(h as u8);
            t.clock.date.set_minutes(m as u8);
            self.note(format!("clock set to {h:02}:{m:02} (was {before})"));
            return format!("{h:02}:{m:02}");
        }
        before
    }

    fn note(&mut self, line: String) {
        log(&format!("guide test: {line}"));
        self.report.spikes.push(line);
    }

    /// The effect ids the game's grace rows use (unlit grace effects).
    fn sfx_candidates(&mut self) {
        let Ok(repo) = (unsafe { SoloParamRepository::instance() }) else {
            return;
        };
        let mut ids = std::collections::BTreeMap::<i32, u32>::new();
        for (_, row) in repo.rows::<BonfireWarpParam>() {
            for id in [row.no_ignition_sfx_id_0(), row.no_ignition_sfx_id_1()] {
                if id > 0 {
                    *ids.entry(id).or_default() += 1;
                }
            }
        }
        self.note(format!(
            "sfx candidates from BonfireWarpParam (id: rows): {}",
            ids.iter()
                .map(|(id, n)| format!("{id}: {n}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        // A phase for each of the most used ones (before `done`).
        let mut top: Vec<_> = ids.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let at = self.phases.len().saturating_sub(1);
        for (id, _) in top.into_iter().take(SFX_PHASES).rev() {
            let phase = format!("sfx_{id}");
            if !self.phases.contains(&phase) {
                self.phases.insert(at, phase);
            }
        }
        if self.phases.last().is_some_and(|p| p != "done") {
            self.phases.push("done".into());
        }
    }

    /// Asks the effect system's developer path for effect `id` in front of
    /// the camera.
    fn sfx(&mut self, id: u32) {
        let line = match unsafe { CSSfxImp::instance_mut() } {
            Ok(sfx) => {
                let before = sfx.debug_spawn_ffx_id;
                sfx.debug_spawn_use_distance_from_camera = true;
                sfx.debug_spawn_distance_from_camera = 6.0;
                sfx.debug_spawn_ffx_id = id;
                format!("sfx {id}: debug spawn id set (was {before})")
            }
            Err(e) => format!("sfx {id}: CSSfx not found ({e:?})"),
        };
        self.note(line);
    }

    /// Starts the effects of one `fx` line in front of the camera.
    fn fx_spawn(&mut self, name: &str, spec: FxSpec) {
        // The camera as it looks now (a walk before turned it).
        let f = camera_forward()
            .or(self.report.camera_forward)
            .unwrap_or([0.0, 1.0]);
        let yaw = f[0].atan2(f[1]) + spec.yaw.to_radians();
        let mut made = 0;
        for k in 0..spec.count {
            let (rs, rc) = (f[0].atan2(f[1]) + spec.row.to_radians()).sin_cos();
            let d = spec.gap * k as f32;
            let at = [
                self.havok[0] + f[0] * spec.ahead + f[1] * spec.right + rs * d,
                self.havok[1] + spec.up,
                self.havok[2] + f[1] * spec.ahead - f[0] * spec.right + rc * d,
            ];
            let m = crate::fx::Matrix::at(at, yaw, spec.pitch.to_radians())
                .rolled(spec.roll.to_radians())
                .scaled(spec.scale);
            if let Some(e) = crate::fx::Effect::spawn(spec.id, &m) {
                made += 1;
                self.effects.push(e);
            }
        }
        let states: Vec<u32> = self.effects.iter().take(8).map(|e| e.state()).collect();
        self.note(format!(
            "{name}: effect {} x{} made {made} (available {}), yaw {:.0} deg from the camera, \
             {} m ahead, {} m up, pitch {}, scale {}; states {states:?}",
            spec.id,
            spec.count,
            crate::fx::available(),
            spec.yaw,
            spec.ahead,
            spec.up,
            spec.pitch,
            spec.scale
        ));
    }

    /// Logs the effects the game plays now (`fxlist`).
    fn fx_census(&mut self, when: &str) {
        if !self.fxlist {
            return;
        }
        let line = match crate::fx::census() {
            Some(ids) => format!(
                "fxlist {} {when}: {} instances: {}",
                self.report.phase,
                ids.values().sum::<u32>(),
                ids.iter()
                    .map(|(id, n)| format!("{id}: {n}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            None => "fxlist: the effect system's list could not be read".into(),
        };
        self.note(line);
    }

    fn undo_sfx(&mut self) {
        if let Ok(sfx) = unsafe { CSSfxImp::instance_mut() }
            && sfx.debug_spawn_ffx_id != 0
            && self.phases.iter().any(|p| p.starts_with("sfx_"))
        {
            let id = sfx.debug_spawn_ffx_id;
            sfx.debug_spawn_ffx_id = 0;
            sfx.debug_spawn_use_distance_from_camera = false;
            self.note(format!("sfx {id}: debug spawn id cleared"));
        }
    }

    /// Spawns `name` a few metres in front of the camera, in the player's
    /// block.
    fn asset(&mut self, name: &str, player: &PlayerIns) {
        let block = player.chr_ins.block_id();
        let line = match unsafe { CSWorldGeomMan::instance_mut() }
            .ok()
            .and_then(|m| m.geom_block_data_by_id_mut(&block))
        {
            Some(data) => {
                let before = data.geom_ins_vector.len();
                let mut at = player.block_position;
                if let Some(f) = camera_forward() {
                    at.x += f[0] * 5.0;
                    at.z += f[1] * 5.0;
                }
                let spawned = data.spawn_geometry(
                    name,
                    &GeometrySpawnParameters {
                        position: at,
                        rot_x: 0.0,
                        rot_y: 0.0,
                        rot_z: 0.0,
                        scale_x: 1.0,
                        scale_y: 1.0,
                        scale_z: 1.0,
                    },
                );
                format!(
                    "asset {name}: spawned {} (geometry in the block {before} -> {}); \
                     no despawn call is known, so it stays until the block unloads",
                    spawned.is_some(),
                    data.geom_ins_vector.len()
                )
            }
            None => format!("asset {name}: no geometry data for the player's block"),
        };
        self.note(line);
    }

    /// One stop further on a walk, or its end: where to put the character
    /// (`None`: stay).
    #[cfg(feature = "ribbon-test")]
    fn ribbon_enter(&mut self, hub: &Hub, name: &str) {
        if let Some((_, n)) = self.stills.iter().find(|(p, _)| p == name) {
            self.hold = PHASE_FRAMES + n;
        }
        if let Some(grace) = name
            .strip_prefix("warp")
            .and_then(|n| n.split_once('_'))
            .and_then(|(_, g)| g.parse().ok())
        {
            // Frames count only while the player is tracked, and again
            // only a while after the loading screen.
            crate::warp::request(grace, 0);
            self.hold = 600;
        }
        if !name.starts_with("cln") {
            return;
        }
        if name.ends_with("_menu") {
            escape();
            self.hold = 300;
        } else if name.ends_with("_off") {
            Self::set_settings(hub, |s| s.enabled = false);
        } else if name.ends_with("_on") {
            Self::set_settings(hub, |s| s.enabled = true);
        } else if name.ends_with("_die") {
            self.die = true;
            self.hold = 900;
        }
    }

    fn walk_on(&mut self, hub: &Hub, position: &Position, player: &PlayerIns) -> Option<Move> {
        let w = self.walk.as_mut()?;
        let name = self.report.phase.clone();
        let target = hub
            .guide_frame()
            .and_then(|f| f.target)
            .filter(|t| t.name == name && t.frame == position.frame && t.on_player_map);
        // The walking paths are still being built (a fresh run folder):
        // the walk waits for them.
        if !w.started && hub.path_view().status.state == codex_core::server::MapState::Building {
            return None;
        }
        w.frames += 1;
        if !w.started {
            // The guide's target for this route, and its walking path (there
            // may be none).
            let ready = target
                .as_deref()
                .is_some_and(|t| t.path.is_some() || w.frames > WALK_WAIT_FRAMES / 2);
            if !ready {
                if w.frames > WALK_WAIT_FRAMES {
                    w.done = true;
                    self.note(format!("{name}: the guide has no target for the walk"));
                }
                return None;
            }
            w.started = true;
            w.frames = 0;
            let t = target.as_deref()?;
            // Without a walking path there is no way to walk: the camera
            // faces the waypoint, for the screenshot of what stands there.
            let face = codex_core::grace::along(t, position.local, 0.5)
                .map(|(_, yaw, _)| yaw)
                .or_else(|| {
                    let to = t.local?;
                    Some((to[0] - position.local[0]).atan2(to[2] - position.local[2]))
                })
                .map(|yaw| yaw + w.spec.turn);
            log(&format!(
                "guide test: {name}: walking {} ({:?} m to go)",
                if t.path.is_some() {
                    "the path"
                } else {
                    "no walking path: nothing to walk"
                },
                t.distance_m
            ));
            return Some(Move { by: [0.0; 3], face });
        }
        let riding = w.spec.speed > 0.0;
        if !riding && w.frames < STOP_FRAMES {
            return None;
        }
        let by = if riding {
            w.spec.speed / 60.0
        } else {
            w.spec.step
        };
        let next = target
            .as_deref()
            .and_then(|t| codex_core::grace::along(t, position.local, by).map(|a| (t, a)));
        let Some((t, (p, yaw, length))) =
            next.filter(|(_, (_, _, length))| *length > by + 2.0 && w.walked < w.spec.max)
        else {
            w.done = true;
            return None;
        };
        w.walked += by.min(length);
        if riding {
            // A screenshot every `step` metres, taken while moving.
            if w.walked >= (w.stop + 1) as f32 * w.spec.step {
                w.stop += 1;
                w.frames = STOP_SHOT_FRAMES - 1;
            }
        } else {
            w.stop += 1;
            w.frames = 0;
        }
        // Onto the path's ground there, or the ground a ray finds.
        let chunk = [
            self.havok[0] - position.local[0],
            self.havok[1] - position.local[1],
            self.havok[2] - position.local[2],
        ];
        let y = if t.path_heights {
            p[1]
        } else {
            unsafe { CSHavokMan::instance() }
                .ok()
                .and_then(|m| {
                    m.phys_world.cast_ray(
                        0x0200_0000,
                        &HavokPosition(p[0] + chunk[0], self.havok[1] + 6.0, p[2] + chunk[2], 0.0),
                        PositionDelta(0.0, -20.0, 0.0),
                        player,
                    )
                })
                .map_or(position.local[1], |hit| hit.1 - chunk[1])
        };
        Some(Move {
            by: [
                p[0] - position.local[0],
                y + if riding { 0.05 } else { 0.4 } - position.local[1],
                p[2] - position.local[2],
            ],
            face: Some(yaw + w.spec.turn),
        })
    }

    /// One frame of a lift phase: true once it is over.
    fn lift_on(&mut self, hub: &Hub, position: &Position) -> (bool, Option<Move>) {
        // A fresh run folder: the walking paths come first.
        if hub.path_view().status.state == codex_core::server::MapState::Building {
            return (false, None);
        }
        let Some((spec, frames)) = self.lift.as_mut() else {
            return (true, None);
        };
        let (spec, frame) = (*spec, *frames);
        *frames += 1;
        // Flag 0: a way nothing closes, no flag to set.
        let set = |on: bool| {
            if spec.flag != 0
                && let Ok(man) = unsafe { eldenring::cs::CSEventFlagMan::instance_mut() }
            {
                man.virtual_memory_flag.set_flag(spec.flag, on);
            }
        };
        let name = self.report.phase.clone();
        match frame {
            0 => {
                set(false);
                let (Some(m), Some(g)) = (position.walking(), position.global) else {
                    self.note(format!("{name}: not on a map"));
                    return (true, None);
                };
                // A map pixel is a metre; north is up.
                let [x, y, h] = spec.from;
                let by = [x - m.x, h + 0.4 - g.y, m.y - y];
                return (false, Some(Move { by, face: None }));
            }
            60 => {
                let [x, y, h] = spec.to;
                Self::seed_route(hub, position, &[[x, y]], Some(h), &name);
            }
            LIFT_FRAMES => {
                let off = LiftRoute::now(hub, position);
                self.note(format!("{name}: flag {} off: {off:?}", spec.flag));
                self.report.lifts.push(LiftSeen {
                    phase: name,
                    gate: spec.gate,
                    off,
                    ..Default::default()
                });
                set(true);
            }
            f if f > LIFT_FRAMES => {
                let now = LiftRoute::now(hub, position);
                let over = f >= 2 * LIFT_FRAMES;
                if let Some(seen) = self.report.lifts.last_mut() {
                    let key = |r: &LiftRoute| (r.found, r.closed, r.inactive, r.length_m.round());
                    if seen.changed_after.is_none() && key(&now) != key(&seen.off) {
                        seen.changed_after = Some(f - LIFT_FRAMES);
                    }
                    if over {
                        seen.on = now.clone();
                    }
                }
                if over {
                    self.note(format!("{name}: flag {} on: {now:?}", spec.flag));
                    return (true, None);
                }
            }
            _ => {}
        }
        (false, None)
    }

    /// One frame; returns what to do with the character (to stand on the
    /// grace of `place`, or a stop further on a walk).
    pub fn frame(
        &mut self,
        hub: &Arc<Hub>,
        position: &Position,
        player: &PlayerIns,
        havok: [f32; 3],
        guide: &mut Guide,
        frame_count: u64,
    ) -> Option<Move> {
        guide.measure = !self.report.done;
        // On a map, or inside a small dungeon (the guide goes on there).
        if position.status != Status::Tracking || position.walking().is_none() {
            self.settled = 0;
            return None;
        }
        self.settled += 1;
        if self.settled < SETTLE_FRAMES {
            return None;
        }
        if let Some(grace) = self.place.filter(|_| !self.placed) {
            let Some((block, _, pos)) = crate::warp::grace_row(grace) else {
                self.placed = true;
                return None;
            };
            if position.frame != block.name() {
                // Not there yet (the warp lands later).
                return None;
            }
            self.placed = true;
            // A small dungeon's row holds where its mark is drawn (on
            // the land over it), not where the grace stands: the warp's
            // own spawn point by the grace it is.
            if codex_core::coords::DUNGEON_AREAS.contains(&block.area()) {
                log(&format!(
                    "guide test: grace {grace} is inside a small dungeon: staying where the warp landed"
                ));
                return None;
            }
            self.settled = 0;
            log(&format!("guide test: standing on grace {grace} at {pos:?}"));
            return Some(Move {
                by: [
                    pos[0] - position.local[0],
                    pos[1] + 1.0 - position.local[1],
                    pos[2] - position.local[2],
                ],
                face: None,
            });
        }
        self.havok = havok;
        if let Some((h, m)) = self.clock_hold
            && let Ok(t) = unsafe { eldenring::cs::WorldAreaTime::instance_mut() }
        {
            t.clock.date.set_hours(h as u8);
            t.clock.date.set_minutes(m as u8);
        }
        // An `fxprobe` phase: which ids got an instance, and its state a
        // second on; then every one is given back.
        // Runners: each a step further along its line every frame, back to
        // the start at its end.
        if let Some(spec) = self.run.filter(|_| !self.runners.is_empty()) {
            let (a, b) = self.run_line;
            let along = (b[0] - a[0]).atan2(b[2] - a[2]);
            let step = spec.speed / 60.0;
            if self.frames == 60 || self.frames == 300 {
                let states: Vec<String> = self
                    .runners
                    .iter()
                    .map(|(e, s)| format!("{}@{s:.0}", e.state()))
                    .collect();
                let line = format!(
                    "{}: runner states at frame {}: {}",
                    self.report.phase,
                    self.frames,
                    states.join(" ")
                );
                self.note(line);
            }
            let lap = if spec.circle { RUN_M } else { spec.len };
            for (e, s) in &mut self.runners {
                if spec.once && *s >= lap {
                    continue;
                }
                *s += step;
                if spec.once && *s >= lap {
                    e.stop();
                    continue;
                }
                if *s >= lap && spec.fresh {
                    let m = crate::fx::Matrix::at(a, along + spec.yaw, spec.pitch);
                    if let Some(new) = crate::fx::Effect::spawn(spec.id, &m) {
                        *e = new;
                    }
                }
                *s %= lap;
                let t = *s / RUN_M;
                let (at, yaw) = if spec.circle {
                    // Round a circle of 8 m about the line's middle,
                    // clockwise seen from above.
                    let (sn, cs) = (t * std::f32::consts::TAU).sin_cos();
                    let mid = [
                        (a[0] + b[0]) / 2.0,
                        (a[1] + b[1]) / 2.0,
                        (a[2] + b[2]) / 2.0,
                    ];
                    (
                        [mid[0] + 8.0 * sn, mid[1], mid[2] + 8.0 * cs],
                        t * std::f32::consts::TAU + std::f32::consts::FRAC_PI_2,
                    )
                } else {
                    (
                        [
                            a[0] + (b[0] - a[0]) * t,
                            a[1] + (b[1] - a[1]) * t,
                            a[2] + (b[2] - a[2]) * t,
                        ],
                        along,
                    )
                };
                e.place(&crate::fx::Matrix::at(at, yaw + spec.yaw, spec.pitch).rolled(spec.roll));
            }
        }
        if self.frames == 60 && !self.probe.is_empty() {
            let made: Vec<String> = self
                .probe
                .iter()
                .map(|(id, e)| format!("{id}:{}", e.state()))
                .collect();
            self.note(format!(
                "{}: made (id:state after 1 s) {}",
                self.report.phase,
                made.join(" ")
            ));
            self.probe.clear();
        }
        let now = std::time::Instant::now();
        if let Some(last) = self.last_frame.replace(now) {
            let ms = now.duration_since(last).as_secs_f32() * 1000.0;
            if !self.report.done && ms > 80. {
                log(&format!(
                    "guide test: {} frame {} took {ms:.1} ms, guide {:.2} ms, lights {:?}",
                    self.report.phase,
                    self.frames,
                    guide.guide_us * 0.001,
                    guide.grace_count()
                ));
            }
            self.times = (self.times.0 + ms, self.times.1 + 1, self.times.2.max(ms));
            if !self.report.done {
                self.frame_times.push(ms);
            }
        }
        let havok = HavokPosition(havok[0], havok[1], havok[2], 0.0);
        if !self.rays_done {
            self.rays_done = true;
            if self.rays {
                self.rays(player, havok);
            }
            if self.sfxlist {
                self.sfx_candidates();
            }
            for (id, set) in std::mem::take(&mut self.flags) {
                let line = match unsafe { eldenring::cs::CSEventFlagMan::instance_mut() } {
                    Ok(man) => {
                        let was = man.virtual_memory_flag.get_flag(id);
                        if let Some(on) = set {
                            man.virtual_memory_flag.set_flag(id, on);
                        }
                        format!(
                            "flag {id}: was {was}, now {}",
                            man.virtual_memory_flag.get_flag(id)
                        )
                    }
                    Err(_) => format!("flag {id}: no event flag manager"),
                };
                self.note(line);
            }
            for (id, file) in std::mem::take(&mut self.defs) {
                let done = std::fs::read(&file)
                    .map_err(|e| format!("not read: {e}"))
                    .and_then(|bytes| {
                        let n = bytes.len();
                        crate::fx::define(id, bytes).map(|()| n)
                    });
                self.note(match done {
                    Ok(n) => format!("fxdef {id}: registered ({n} bytes)"),
                    Err(e) => format!("fxdef {id}: failed: {e}"),
                });
            }
        }
        let mut walk_move = None;
        if !self.phases.is_empty() && !self.report.done {
            if !self.started {
                self.started = true;
                self.report.camera_forward = camera_forward();
                self.report.rays_before = rays_now();
                self.report.glows_before = glows_now();
                self.home = Some((position.frame.clone(), position.local));
                log(&format!(
                    "guide test: camera forward {:?} at {:?}",
                    self.report.camera_forward, position.map
                ));
                self.enter(hub, position, player, guide);
            } else {
                self.frames += 1;
                if self.frames == PHASE_FRAMES / 2 {
                    self.fx_census("middle");
                    if !self.ended.is_empty() {
                        let states: Vec<u32> =
                            self.ended.iter().take(8).map(|e| e.state()).collect();
                        self.note(format!(
                            "fx: {} ended effects, states 3 s after the end {states:?}",
                            self.ended.len()
                        ));
                    }
                    if !self.stopped.is_empty() {
                        let states: Vec<u32> =
                            self.stopped.iter().take(8).map(|e| e.state()).collect();
                        self.note(format!(
                            "fx: {} stopped effects, states 3 s after the stop {states:?}",
                            self.stopped.len()
                        ));
                    }
                }
                let (standing, fading, held) = guide.grace_count();
                if let Some(r) = self.report.phases.last_mut() {
                    r.drawn_last = guide.drawn;
                    r.drawn_max = r.drawn_max.max(guide.drawn);
                    r.hud = guide.hud();
                    r.frame_ms = self.times.0 / self.times.1.max(1) as f32;
                    r.frame_ms_max = self.times.2;
                    r.guide_us_mean += (guide.guide_us - r.guide_us_mean) / self.frames as f32;
                    #[cfg(feature = "ribbon-test")]
                    {
                        // A `still` phase is timed only once it has
                        // settled, past its screenshot.
                        if r.name.starts_with("perf_") && self.frames == PHASE_FRAMES {
                            self.frame_times.clear();
                            self.guide_times.clear();
                            self.times = (0.0, 0, 0.0);
                        }
                        self.guide_times.push(guide.guide_us);
                        r.ribbon_m = guide.ribbon_m;
                        r.ribbon_casts_max = r.ribbon_casts_max.max(guide.ribbon_casts);
                    }
                    r.flow_casts += guide.flow_casts;
                    r.flow_casts_max = r.flow_casts_max.max(guide.flow_casts);
                    r.flow_misses += guide.flow_misses;
                    r.flow_spawns += guide.flow_spawns;
                    if !guide.flow_trace.is_empty() {
                        let _ = writeln!(
                            self.flow_trace,
                            "flow {} {} ms={:.3} guide_us={:.1} active={standing} held={held} spawns={} {}",
                            r.name,
                            self.frames,
                            self.frame_times.last().copied().unwrap_or_default(),
                            guide.guide_us,
                            guide.flow_spawns,
                            guide.flow_trace
                        );
                    }
                    r.held_max = r.held_max.max(held);
                    r.grace_last = standing;
                    r.grace_max = r.grace_max.max(standing);
                    r.grace_fading = fading;
                    r.grace_held = held;
                    r.grace_failed = guide.grace_failure().map(String::from);
                    r.level = guide.grace_level();
                    if self.frames.is_multiple_of(30) {
                        r.rays = rays_now();
                        r.glows = glows_now();
                    }
                }
                // A stop of a walk: what stands there, for its screenshot.
                if let Some(w) = self.walk.as_ref().filter(|w| w.started)
                    && w.frames == STOP_SHOT_FRAMES
                {
                    let target = hub.guide_frame().and_then(|f| f.target);
                    let view = hub.path_view();
                    let path = view.path.as_ref();
                    let here = codex_core::navigate::Here::of(position);
                    let stop = WalkStop {
                        phase: self.report.phase.clone(),
                        stop: w.stop,
                        waypoint: target.as_ref().map(|t| t.waypoint),
                        searches: view.searches,
                        plan_points: path.map_or(0, |p| p.points.len()),
                        guide_points: target.as_ref().map_or(0, |t| t.path_local.len()),
                        corner: target.as_ref().and_then(|t| t.path_corner),
                        plan_off_m: path.zip(here).and_then(|(p, h)| {
                            codex_core::navigate::cursor(&p.points, h.at, h.have_height)
                                .map(|c| c.2)
                        }),
                        local: position.local,
                        camera_forward: camera_forward(),
                        flow_running: guide.flow_running(),
                        walked_m: w.walked,
                        to_go_m: target.as_deref().and_then(|t| t.distance_m),
                        path: target.as_deref().is_some_and(|t| t.path.is_some()),
                        standing,
                        fading,
                        held,
                        rays: rays_now(),
                        drawn: guide.drawn,
                        #[cfg(feature = "ribbon-test")]
                        ribbon_m: guide.ribbon_m,
                        clock: self.clock(None),
                        level: guide.grace_level(),
                    };
                    self.report.shot = format!("{}_{:02}", stop.phase, stop.stop);
                    self.report.walk.push(stop);
                }
                walk_move = self.walk_on(hub, position, player);
                if std::mem::take(&mut self.go_home) {
                    match &self.home {
                        Some((frame, at)) if *frame == position.frame => {
                            walk_move = Some(Move {
                                by: [
                                    at[0] - position.local[0],
                                    at[1] + 0.4 - position.local[1],
                                    at[2] - position.local[2],
                                ],
                                face: None,
                            });
                        }
                        _ => self.note("home: the start is in another block, staying".into()),
                    }
                }
                if let Some(([north, east, face], put)) = self.view.as_mut() {
                    match &self.home {
                        Some((frame, at)) if *frame == position.frame => {
                            // Put there once (from a little above: the
                            // ground may be higher), then only turned.
                            let by = if *put {
                                [0.0; 3]
                            } else {
                                [
                                    at[0] + *east - position.local[0],
                                    at[1] + 1.5 - position.local[1],
                                    at[2] + *north - position.local[2],
                                ]
                            };
                            *put = true;
                            walk_move = Some(Move {
                                by,
                                face: Some(*face),
                            });
                        }
                        _ => {}
                    }
                }
                let mut lift_over = None;
                if self.lift.is_some() {
                    let (over, put) = self.lift_on(hub, position);
                    walk_move = put.or(walk_move);
                    lift_over = Some(over);
                }
                let over = match (&self.walk, lift_over) {
                    (_, Some(over)) => over,
                    (Some(w), _) => w.done,
                    _ => self.frames >= self.hold,
                };
                if over && let Some(r) = self.report.phases.last_mut() {
                    if !self.flow_trace.is_empty() {
                        log(self.flow_trace.trim_end());
                        self.flow_trace.clear();
                    }
                    r.clock = clock_now();
                    self.frame_times.sort_unstable_by(f32::total_cmp);
                    let percentile = |p: usize| {
                        let i = (self.frame_times.len() * p).div_ceil(100).saturating_sub(1);
                        self.frame_times.get(i).copied().unwrap_or_default()
                    };
                    #[cfg(feature = "ribbon-test")]
                    {
                        self.guide_times.sort_unstable_by(f32::total_cmp);
                        let guide_at = |p: usize| {
                            let i = (self.guide_times.len() * p).div_ceil(100).saturating_sub(1);
                            self.guide_times.get(i).copied().unwrap_or_default()
                        };
                        r.frame_ms_p50 = percentile(50);
                        r.guide_us_p50 = guide_at(50);
                        r.guide_us_p95 = guide_at(95);
                        r.samples = self.guide_times.len();
                        self.guide_times.clear();
                    }
                    r.frame_ms_p95 = percentile(95);
                    r.frame_ms_p99 = percentile(99);
                    self.frame_times.clear();
                }
                if over && self.phase + 1 < self.phases.len() {
                    self.phase += 1;
                    self.times = (0.0, 0, 0.0);
                    self.enter(hub, position, player, guide);
                }
            }
            self.report.frames = self.frames;
        }
        let finished = self.report.done && !self.written;
        if frame_count.is_multiple_of(15) || finished {
            let json = serde_json::to_string_pretty(&self.report).unwrap_or_default();
            hub.set_report("guidetest", json.clone());
            if finished {
                self.written = true;
                if let Some(dir) = crate::game::dll_dir() {
                    let _ = std::fs::write(dir.join("wayfarers_codex_guidetest.json"), json);
                }
                log("guide test finished");
            }
        }
        walk_move
    }
}

/// The game's clock as text.
fn clock_now() -> String {
    match unsafe { eldenring::cs::WorldAreaTime::instance() } {
        Ok(t) => format!("{:02}:{:02}", t.clock.hours(), t.clock.minutes()),
        Err(_) => "unknown".into(),
    }
}

/// How many item glow effects the game's effect system holds.
fn glows_now() -> Option<u32> {
    crate::fx::census().map(|c| c.get(&crate::fx::ITEM_GLOW).copied().unwrap_or(0))
}

/// How many Guidance of Grace ray effects the game's effect system holds.
fn rays_now() -> Option<u32> {
    crate::fx::census().map(|c| c.get(&crate::fx::GUIDANCE_RAYS).copied().unwrap_or(0))
}
