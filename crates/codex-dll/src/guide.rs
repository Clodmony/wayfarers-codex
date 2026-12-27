//! The in-game guide: the way to the next waypoint drawn in the game world
//! with the game's own debug renderer (`CSEzDraw`), and the Sites of Grace
//! the player has discovered (for "fast travel, then this way").
//!
//! What to draw is worked out in `codex-core::guide` (tested there); this
//! file only reads the game and hands the shapes to the renderer. It runs
//! in the frame task, under its own `catch_unwind`: after a panic the guide
//! switches itself off for the rest of the session.

mod notice;

use std::collections::HashMap;
use std::fmt::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use codex_core::coords::{BlockId, Layer, MapName, WorldMapper, map_px};
use codex_core::flow;
use codex_core::glide;
use codex_core::grace::{self, Act, Light, Look, Trail};
use codex_core::guide::{self, Grace, GraceShape, Shape};
use codex_core::line::{self, Line};
use codex_core::server::Hub;
use codex_core::tracker::{Position, Status};
use codex_core::walls::{Evidence, Sweep};
use eldenring::cs::{
    BonfireWarpParam, CSEventFlagMan, CSFeManImp, CSHavokMan, CSPhysWorld, EzDrawFillMode,
    PlayerIns, RendMan, SoloParamRepository,
};
use eldenring::position::{HavokPosition, PositionDelta};
use fromsoftware_shared::{F32Vector4, FromStatic, Triangle};

use crate::game::log;

/// Frames between two looks at the graces' discovered flags.
const FLAGS_EVERY: u64 = 120;
/// `CSFeMan`'s HUD state in normal play (menus and the like use others).
pub(crate) const HUD_DEFAULT: u8 = 3;
/// The raycast filter that hit the ground under the player in the stage 9
/// game run (the others hit the player's own capsule, or nothing).
const GROUND_FILTER: u32 = 0x0200_0000;
/// A ray for the ground at distance `d` from the player starts this far
/// above the player's height (plus `RAY_SLOPE * d`) and goes as far below.
const RAY_UP: f32 = 2.5;
const RAY_DOWN: f32 = 4.0;
const RAY_SLOPE: f32 = 0.4;
/// Inside a small dungeon (a cave, a catacomb) the ceiling is low: a ray
/// from that high would start in the vault or over it and find the roof.
/// It starts this far above the player's height there, and rises less.
const ROOFED_RAY_UP: f32 = 1.6;
const ROOFED_RAY_SLOPE: f32 = 0.15;
/// The grace light is looked at every this many frames.
const GRACE_EVERY: u64 = 10;
/// The look moves at most this far from subtle (0) to clear (1) at each
/// look at the grace light: the whole way takes about 17 s, so the lights
/// of the clear look come and go one after the other, whatever changed
/// (the game's clock, a rest that passed the time, the setting).
const LEVEL_STEP: f32 = 0.01;
/// The ground under a light is looked for from this far above the path's
/// height to this far below it.
const GRACE_RAY_UP: f32 = 2.0;
const GRACE_RAY_DOWN: f32 = 4.0;
/// Stay on the floor belonging to a path with known heights.
const MIST_FLOOR_BAND: f32 = 0.6;
/// A straight span between ground samples can clear a hollow or cut
/// through a brow, in a castle's yard as on open land. Keep the
/// second probe shorter than a storey.
const WIDE_FLOOR_BAND: f32 = 1.2;
/// The ground ribbon looks from just above the floor it expects, under
/// roofs and branches.
const RIBBON_RAY_UP: f32 = 1.2;
const RIBBON_RAY_DOWN: f32 = 2.0;
/// The draw state's depth mode picks the blending too, and the game's two
/// command buffers hold different ones (a solid one and a blending one). The
/// guide draws in the one that blends by alpha, and puts the buffer's own back.
const BLEND_MODE: u32 = 2;
/// After this many frames in a menu the grace light is taken away (a
/// shorter change of the HUD state is not a menu).
const MENU_FRAMES: u32 = 20;
/// A move of more than this in one frame is a warp, not a walk.
const WARP_M: f32 = 30.0;
/// After this many lights in a row that the game made no instance for
/// (for the line: frames in a row), the grace light gives up for the
/// session.
const GRACE_MISSES: u32 = 30;
/// In the gap around the player a light is this far under the ground: its
/// point of gold is out of sight and its light on the ground is faint.
/// (How the line's lights rise, stay and sink is `codex_core::line`'s
/// `Lights`.)
const GAP_DEPTH_M: f32 = 3.0;
/// The flow: seconds an effect whose runner has ended its run is kept
/// (asked to stop, its light fading where it lies) before it is given back, and
/// the most instances held at once, those fading among them.
const FLOW_FADE_S: f32 = 4.5;
const FLOW_HELD: usize = 3 * flow::CAP;
/// Seconds two effects run together on one runner.
const FLOW_BOTH_S: f32 = 1.2;
/// Marks the numbers of [`glide::Flock`]'s lights among the runners'.
const FLYER: i64 = 1 << 61;
/// Rays a frame for the floor and the corners along the flow's line, and
/// seconds until a floor that was not found is looked for again.
const FLOW_RAYS: u32 = 24;
const FLOOR_AGAIN: f64 = 2.0;
/// Seconds the flow stays on its line without a way from the player.
const LINE_KEPT_S: f64 = 3.0;
/// Never more new runners than this in one frame.
const FLOW_STARTS: usize = 2;

/// Names the graces in the player's language, from the game's own text
/// files (read by codex-items, as for the item names). Runs in the map
/// thread, after the item list; until then the page shows grace numbers.
pub fn read_names(
    hub: &Hub,
    files: &Path,
    dll_dir: &Path,
    oodle: &dyn codex_map::Decompress,
) -> crate::items::Archives {
    let started = Instant::now();
    let lang = crate::items::language(dll_dir);
    match crate::items::names_and_archives(files, oodle, lang) {
        Ok((names, archives)) => {
            let places: HashMap<i32, String> = names
                .places()
                .map(|(id, name)| (id, name.to_string()))
                .collect();
            let count = places.len();
            let named = hub.set_place_names(places);
            log(&format!(
                "guide: {count} place names ({lang}) in {:.1}s ({named} graces named so far)",
                started.elapsed().as_secs_f32()
            ));
            archives
        }
        Err(e) => {
            log(&format!(
                "guide: no place names ({e}); graces are shown by number"
            ));
            Vec::new()
        }
    }
}

/// A grace row and the event flag that says it is discovered.
struct GraceRow {
    grace: Grace,
    flag: u32,
}

#[derive(Default)]
pub struct Guide {
    wall: Option<(BlockId, Sweep, Instant)>,
    wall_frames: u64,
    wall_max_us: u128,
    notices: Option<notice::Banners>,
    graces: Option<Vec<GraceRow>>,
    /// The list still to hand to the hub (its lock was busy).
    graces_pending: bool,
    mapper_sent: bool,
    disabled: bool,
    last_hud: Option<u8>,
    boss_bar: bool,
    /// The discovered count last logged.
    logged_discovered: Option<usize>,
    /// Shapes drawn in the last frame, for the test report.
    pub drawn: usize,
    /// Enabled only by a GUIDE test run.
    pub measure: bool,
    pub guide_us: f32,
    pub flow_casts: u32,
    /// Test builds: the ribbon's length and floor probes in this frame.
    #[cfg(feature = "ribbon-test")]
    pub ribbon_m: f32,
    #[cfg(feature = "ribbon-test")]
    pub ribbon_casts: u32,
    /// Test builds: the length last logged with its probes.
    #[cfg(feature = "ribbon-test")]
    ribbon_logged: f32,
    pub flow_misses: u32,
    pub flow_spawns: u32,
    /// GUIDE only. Keep the individual runner events with this frame's timing.
    pub flow_trace: String,
    /// Test runs: another depth mode to draw with than [`BLEND_MODE`].
    pub depth_mode: Option<u32>,
    /// Test runs: the draw state's depth mode as found at our draw, frame by
    /// frame since the phase began.
    pub depth_seen: Vec<u32>,
    /// The ground ribbon's floor probes kept between frames, and the frame
    /// offset they belong to.
    ribbon_floor: guide::ribbon::FloorCache,
    ribbon_chunk: [f32; 3],
    /// Test builds: another depth mode for the ribbon alone, and the draw states
    /// already logged.
    #[cfg(feature = "ribbon-test")]
    pub ribbon_mode: Option<u32>,
    #[cfg(feature = "ribbon-test")]
    ribbon_states: Vec<[u32; 4]>,
    /// The grace light: which of the game's own ray effects stand along
    /// the way, and the instances themselves, by the trail's slot. Every
    /// instance made is in here until it is given back.
    trail: Trail,
    effects: Vec<Held>,
    /// The grace light as a line: the way it runs along now, its look,
    /// and its lights by their number on the way. Every instance made is
    /// in here until it is given back.
    line: Option<Line>,
    line_look: line::Look,
    lights: line::Lights,
    spot_fx: Vec<SpotFx>,
    /// The route the lights lead along.
    grace_route: Option<String>,
    /// Do not let a light on a previous floor or beyond a newly closed
    /// passage linger through a transition.
    boundary: Option<(guide::Cue, [f32; 3])>,
    /// The physics offset the lights were placed with.
    grace_chunk: [f32; 3],
    /// Why the grace light is off for the rest of the session, and
    /// whether the page was told.
    grace_failed: Option<String>,
    grace_told: bool,
    /// Lights in a row the game made no instance for.
    grace_misses: u32,
    /// Frames in a row with the HUD not in normal play.
    menu_frames: u32,
    /// The player's global position in the last frame (a warp shows as a
    /// jump).
    last_global: Option<[f32; 3]>,
    /// How far the look is from subtle (0) to clear (1) now.
    grace_level: f32,
    /// Test runs: the look to show instead of the setting's, and the
    /// effect to show it with instead of the guidance rays.
    pub look_override: Option<Look>,
    pub effect_override: Option<i32>,
    /// Test runs: rays or line instead of the setting's, and the line's
    /// look instead of the setting's.
    pub shape_override: Option<GraceShape>,
    pub line_override: Option<line::Look>,
    /// The grace light as a flow: its runners (every instance made is in
    /// here until it is given back), its look, whether it is the shape
    /// now, and its clock (seconds, counted in frames' real time).
    runners: Vec<Running>,
    flow_look: flow::Look,
    flow_on: bool,
    flow_clock: f64,
    epoch: flow::Epoch,
    flow_tracks: flow::Tracks,
    /// The one line of a way that knows its heights, the lights under way
    /// on it, what the ground is like there, and where the frame of all
    /// that lies in the world.
    glide: Option<glide::Glide>,
    flock: glide::Flock,
    along: Along,
    flow_origin: Option<[f32; 3]>,
    /// When the way was last known (the flow's clock).
    line_at: f64,
    flow_last: Option<Instant>,
    /// Test runs: the flow's look instead of the setting's.
    pub flow_override: Option<flow::Look>,
}

/// One effect of a runner of the flow. The game ends every one after about
/// seven seconds, with all the light it left; a runner is under way for
/// longer. So the next one starts on the same runner in time, and both run
/// together until it has a trail of its own ([`Running::due`]).
struct Running {
    key: i64,
    /// Seconds since it was made.
    age: f32,
    /// Seconds since it was asked to stop.
    gone: Option<f32>,
    effect: crate::fx::Effect,
}

impl Running {
    /// The age the next one starts at: not the same for all, as many are
    /// made at once when a way appears.
    fn due(key: i64) -> f32 {
        4.0 + 0.4 * key.rem_euclid(4) as f32
    }
}

/// What the game's ground is like along the flow's line, kept while the
/// frame stays the same: how far the floor is from the path's own height
/// (`None`: not found), by the metre, and how each corner is taken.
#[derive(Default)]
struct Along {
    frame: String,
    floors: HashMap<[i32; 3], Floor>,
    corners: glide::Corners,
}

#[derive(Clone, Copy)]
struct Floor {
    y: f32,
    off: Option<f32>,
    /// When it was looked at (the flow's clock), and from far away.
    at: f64,
    far: bool,
}

impl Along {
    fn cell(p: [f32; 3]) -> [i32; 3] {
        [p[0], p[1] / 2.0, p[2]].map(|v| v.round() as i32)
    }

    /// The floor known at `p`, at about its height.
    fn known(&self, p: [f32; 3]) -> Option<Floor> {
        let [x, y, z] = Along::cell(p);
        ([y, y - 1, y + 1].iter())
            .filter_map(|y| self.floors.get(&[x, *y, z]))
            .find(|f| (f.y - p[1]).abs() <= 2.0)
            .copied()
    }

    fn floor(&self, p: [f32; 3]) -> Option<f32> {
        Some(p[1] + self.known(p)?.off?)
    }

    /// Looks at what is not known yet, the nearest first and at most
    /// [`FLOW_RAYS`] rays in a frame. The rays cast, and whether a floor
    /// was missing.
    fn look(&mut self, line: &glide::Glide, ground: &Ground, clock: f64) -> (u32, bool) {
        let (mut casts, mut missed) = (0, false);
        for (s, p) in line.floors() {
            if s > flow::PROBE_M || casts >= FLOW_RAYS {
                break;
            }
            let far = s > flow::TRUST_M;
            if self
                .known(p)
                .is_some_and(|f| (far || !f.far) && (f.off.is_some() || clock - f.at < FLOOR_AGAIN))
            {
                continue;
            }
            let (floor, n) = ground.mist_floor(p, true);
            casts += n;
            missed |= floor.is_none();
            let floor = Floor {
                y: p[1],
                off: floor.filter(|y| y.is_finite()).map(|y| y - p[1]),
                at: clock,
                far,
            };
            self.floors.insert(Along::cell(p), floor);
        }
        // Into a wall or a slope on this piece, or between it and the way;
        // or up onto something the way goes round.
        let mut corners = std::mem::take(&mut self.corners);
        let left = FLOW_RAYS.saturating_sub(casts) as usize / 2;
        let met = |p: &glide::Piece| {
            let over = [p.way[0], p.to[1], p.way[2]];
            let up = self.known([p.to[0], p.way[1], p.to[2]]);
            !ground.unobstructed(p.from, p.to)
                || !ground.unobstructed(over, p.to)
                || up.and_then(|f| f.off).is_some_and(|up| up > 0.6)
        };
        // Not from far off: the game may not hold the walls there yet.
        casts += 2 * corners.look(line, flow::TRUST_M, left, met) as u32;
        self.corners = corners;
        (casts, missed)
    }
}

/// The effect instance of one light of the line, by its id in
/// `line::Lights`.
struct SpotFx {
    id: u32,
    effect: crate::fx::Effect,
}

/// Where a light of the line is put: `at` (its settled centre) lowered as far under the ground as it has not yet risen
/// (`rise` from 0 to 1) and as the gap around the player at `here` asks.
fn spot_matrix(
    look: &line::Look,
    here: [f32; 3],
    chunk: [f32; 3],
    at: [f32; 3],
    rise: f32,
    yaw: f32,
) -> crate::fx::Matrix {
    let out = look.out((at[0] - here[0]).hypot(at[2] - here[2]));
    let y = at[1] - (1.0 - rise) * line::DEPTH_M - (1.0 - out) * GAP_DEPTH_M;
    crate::fx::Matrix::at([at[0] + chunk[0], y + chunk[1], at[2] + chunk[2]], yaw, 0.0)
}

/// The game's clock, in hours with their fraction.
fn clock_hour() -> Option<f32> {
    let t = unsafe { eldenring::cs::WorldAreaTime::instance() }.ok()?;
    let (h, m) = (t.clock.hours() as f32, t.clock.minutes() as f32);
    (h < 24.0 && m < 60.0).then_some(h + m / 60.0)
}

/// One effect instance of the grace light.
struct Held {
    slot: u32,
    effect: crate::fx::Effect,
}

/// The graces of `BonfireWarpParam` that lie on a map, without their
/// discovered state.
fn read_graces(mapper: &WorldMapper) -> Option<Vec<GraceRow>> {
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let mut out = Vec::new();
    for (id, row) in repo.rows::<BonfireWarpParam>() {
        // Row 0 is the param's placeholder (no name, but its flag is set
        // on a played save): never a place to fast travel to.
        let flag = row.eventflag_id();
        if id == 0 || flag == 0 {
            continue;
        }
        let block = BlockId::from_parts(row.area_no(), row.grid_x_no(), row.grid_z_no(), 0);
        let Some(g) = mapper.to_global(block, [row.pos_x(), row.pos_y(), row.pos_z()]) else {
            continue;
        };
        let Some(map) = MapName::of(Layer::of(block, Some(&g)), &g) else {
            continue;
        };
        let Some([x, y]) = map_px(map, &g) else {
            continue;
        };
        out.push(GraceRow {
            grace: Grace {
                id,
                map,
                x,
                y,
                h: Some(g.y),
                name: None,
                text_id: row.text_id1(),
                discovered: false,
            },
            flag,
        });
    }
    (!out.is_empty()).then_some(out)
}

/// Reads the discovered flags; true if any changed.
fn read_flags(rows: &mut [GraceRow]) -> bool {
    let Ok(flags) = (unsafe { CSEventFlagMan::instance() }) else {
        return false;
    };
    let mut changed = false;
    for r in rows.iter_mut() {
        let on = flags.virtual_memory_flag.get_flag(r.flag);
        changed |= on != r.grace.discovered;
        r.grace.discovered = on;
    }
    changed
}

/// The HUD state byte (read raw: the game may hold values the enum lacks).
pub(crate) fn hud_state() -> Option<u8> {
    let fe = unsafe { CSFeManImp::instance() }.ok()?;
    Some(hud_byte(fe))
}

fn hud_byte(fe: &CSFeManImp) -> u8 {
    unsafe { (&fe.hud_state as *const _ as *const u8).read() }
}

fn color(rgba: [f32; 4]) -> F32Vector4 {
    F32Vector4(rgba[0], rgba[1], rgba[2], rgba[3])
}

/// Find ground under the drawn guide and grace lights with downward rays.
struct Ground<'a> {
    world: &'a CSPhysWorld,
    player: &'a PlayerIns,
    /// The player in the frame (`local`) and the frame offset.
    at: [f32; 3],
    chunk: [f32; 3],
    /// Under a low ceiling (inside a small dungeon).
    roofed: bool,
}

impl<'a> Ground<'a> {
    fn new(
        world: &'a CSPhysWorld,
        player: &'a PlayerIns,
        position: &Position,
        chunk: [f32; 3],
    ) -> Self {
        Self {
            world,
            player,
            at: position.local,
            chunk,
            roofed: position.layer == Layer::Dungeon,
        }
    }

    /// The height of the ground at `p` (frame position), if a ray finds it.
    fn height(&self, p: [f32; 3]) -> Option<f32> {
        let d = ((p[0] - self.at[0]).powi(2) + (p[2] - self.at[2]).powi(2)).sqrt();
        let (up, slope) = match self.roofed {
            true => (ROOFED_RAY_UP, ROOFED_RAY_SLOPE),
            false => (RAY_UP, RAY_SLOPE),
        };
        let top = self.at[1] + up + slope * d;
        // As far down as on open land, whatever the start.
        let depth = up + RAY_DOWN + (slope + RAY_SLOPE) * d;
        let origin = HavokPosition(
            p[0] + self.chunk[0],
            top + self.chunk[1],
            p[2] + self.chunk[2],
            0.0,
        );
        let hit = self.world.cast_ray(
            GROUND_FILTER,
            &origin,
            PositionDelta(0.0, -depth, 0.0),
            self.player,
        )?;
        Some(hit.1 - self.chunk[1])
    }

    /// The height of the ground at `p` near `p`'s own height (the path's):
    /// in a place with several floors, the one the path runs on.
    fn height_near(&self, p: [f32; 3]) -> Option<f32> {
        self.height_between(p, GRACE_RAY_UP, GRACE_RAY_DOWN)
    }

    /// Floor and number of casts. Prefer the path floor even under a
    /// bridge. Only a miss is looked at again, over a wider band.
    fn mist_floor(&self, at: [f32; 3], on_ground: bool) -> (Option<f32>, u32) {
        if !on_ground {
            return (self.height(at), 1);
        }
        let near = self.height_between(at, MIST_FLOOR_BAND, MIST_FLOOR_BAND);
        if near.is_none() {
            return (self.height_between(at, WIDE_FLOOR_BAND, WIDE_FLOOR_BAND), 2);
        }
        (near, 1)
    }

    /// Look up from just off the supporting floor. Only the nearest
    /// obstruction matters, even when several floors share this position.
    fn column(&self, at: [f32; 3], floor: f32) -> Option<line::Column> {
        let ceiling = self.vertical([at[0], floor, at[2]], 0.02, 1.60);
        line::Column::new(floor, ceiling)
    }

    /// A ribbon draws the straight segment between consecutive centres.
    /// A vertical probe at each end alone could miss a thin wall.
    fn unobstructed(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        self.contact(a, b).is_none()
    }

    fn contact(&self, a: [f32; 3], b: [f32; 3]) -> Option<[f32; 3]> {
        let [x, y, z] = std::array::from_fn(|i| a[i] + self.chunk[i]);
        self.world
            .cast_ray(
                GROUND_FILTER,
                &HavokPosition(x, y, z, 0.0),
                PositionDelta(b[0] - a[0], b[1] - a[1], b[2] - a[2]),
                self.player,
            )
            .map(|p| {
                [
                    p.0 - self.chunk[0],
                    p.1 - self.chunk[1],
                    p.2 - self.chunk[2],
                ]
            })
    }

    /// The first ground from `up` above `p` to `down` below it.
    fn height_between(&self, p: [f32; 3], up: f32, down: f32) -> Option<f32> {
        self.vertical(p, up, -(up + down))
    }

    fn vertical(&self, p: [f32; 3], up: f32, delta: f32) -> Option<f32> {
        let origin = HavokPosition(
            p[0] + self.chunk[0],
            p[1] + up + self.chunk[1],
            p[2] + self.chunk[2],
            0.0,
        );
        let hit = self.world.cast_ray(
            GROUND_FILTER,
            &origin,
            PositionDelta(0.0, delta, 0.0),
            self.player,
        )?;
        Some(hit.1 - self.chunk[1])
    }
}

/// Per-frame Flow probes, including the trace only during GUIDE tests.
struct FlowProbe<'a> {
    ground: Option<Ground<'a>>,
    on_ground: bool,
    casts: u32,
    missed: bool,
    trace: Option<&'a mut String>,
}

impl FlowProbe<'_> {
    fn miss(&mut self, r: &flow::Runner, reason: &str, at: [f32; 3]) {
        self.missed = true;
        if let Some(trace) = self.trace.as_mut() {
            let _ = write!(
                trace,
                " miss={reason} key={} distance={:.3} slope_deg={:.2} y={:.3}",
                r.key,
                r.s,
                r.pitch.to_degrees(),
                at[1]
            );
        }
    }

    fn floor(&mut self, r: &flow::Runner, at: [f32; 3]) -> Option<f32> {
        let Some(g) = self.ground.as_ref() else {
            self.miss(r, "no_world", at);
            return None;
        };
        let (floor, casts) = g.mist_floor(at, self.on_ground);
        self.casts += casts;
        let Some(floor) = floor.filter(|y| y.is_finite()) else {
            // The old wide cast is diagnostic only.
            let reason = if self.trace.is_some() && self.on_ground {
                match g.height_near(at) {
                    Some(h) if (h - at[1]).abs() > WIDE_FLOOR_BAND => "outside_band",
                    Some(_) => "inconsistent_hit",
                    None => "no_floor",
                }
            } else {
                "no_floor"
            };
            self.miss(r, reason, at);
            return None;
        };
        Some(floor)
    }

    fn column(&mut self, r: &flow::Runner, at: [f32; 3]) -> Option<line::Column> {
        // Probe both at the same position. Reusing a nearby floor can
        // start the upward cast inside a step or carry light over a lip.
        let floor = self.floor(r, at)?;
        let g = self.ground.as_ref()?;
        self.casts += 1;
        let column = g.column(at, floor);
        if column.is_none() {
            self.miss(r, "no_headroom", at);
        }
        column
    }

    fn clear(&mut self, r: &flow::Runner, a: flow::Source, b: flow::Source) -> bool {
        if a.at != b.at {
            self.casts += 1;
            if !self
                .ground
                .as_ref()
                .is_some_and(|g| g.unobstructed(a.at, b.at))
            {
                self.miss(r, "obstruction", r.at);
                return false;
            }
        }
        let mut missing = false;
        let supported = a.supported_to(b, |at| {
            let column = self.column(r, at);
            missing = column.is_none();
            column
        });
        if !supported && !missing {
            self.miss(r, "unsafe_height", r.at);
        }
        supported
    }
}

/// Drop the entire dash if either end lacks consistent support.
fn grounded(shape: Shape, ground: Option<&Ground>, path_heights: bool) -> Option<Shape> {
    Some(match shape {
        Shape::Line {
            from,
            to,
            half_width,
            rgba,
        } => {
            let g = ground?;
            let (from, to) = guide::ground_dash(from, to, path_heights, |p| {
                if path_heights {
                    g.height_near(p)
                } else {
                    g.height(p)
                }
            })?;
            Shape::Line {
                from,
                to,
                half_width,
                rgba,
            }
        }
        Shape::Triangle { a, b, c, rgba } => {
            let Some(g) = ground else { return Some(shape) };
            // One ray at the middle; the chevron stays flat.
            let mid = [(a[0] + b[0] + c[0]) / 3.0, a[1], (a[2] + b[2] + c[2]) / 3.0];
            match g.height(mid) {
                Some(h) => {
                    let dy = h + guide::ABOVE_FEET - a[1];
                    let up = |p: [f32; 3]| [p[0], p[1] + dy, p[2]];
                    Shape::Triangle {
                        a: up(a),
                        b: up(b),
                        c: up(c),
                        rgba,
                    }
                }
                None => shape,
            }
        }
        other => other,
    })
}

impl Guide {
    pub fn start(hub: Arc<Hub>) -> Self {
        Self {
            notices: notice::Banners::start(hub),
            ..Self::default()
        }
    }

    #[cfg(feature = "game-tests")]
    /// The HUD state last seen (test report).
    pub fn hud(&self) -> Option<u8> {
        self.last_hud
    }

    /// Called every frame with this frame's position. `havok` is the
    /// player's physics position, `chunk` the offset between it and the
    /// player's frame (`local = havok - chunk`); `dead`: the player has no
    /// hit points left.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        hub: &Arc<Hub>,
        mapper: Option<&WorldMapper>,
        position: &Position,
        player: &PlayerIns,
        chunk: [f32; 3],
        frame_count: u64,
        dead: bool,
    ) {
        let started = self.measure.then(Instant::now);
        self.flow_casts = 0;
        self.flow_misses = 0;
        self.flow_spawns = 0;
        self.flow_trace.clear();
        #[cfg(feature = "ribbon-test")]
        {
            self.ribbon_m = 0.;
            self.ribbon_casts = 0;
        }
        self.guide_us = 0.;
        // A failure of the grace light is told to the page (the lock may
        // be busy: tried until it went through).
        if self.grace_failed.is_some() && !self.grace_told {
            let why = format!(
                "{}; it stays off until the game restarts",
                self.grace_failed.as_deref().unwrap_or_default()
            );
            self.grace_told = hub.try_set_grace_light(Err(why));
        }
        if self.disabled {
            return;
        }
        let ok = catch_unwind(AssertUnwindSafe(|| {
            self.step(hub, mapper, position, player, chunk, frame_count, dead);
        }));
        if ok.is_err() {
            self.disabled = true;
            self.grace_fail("the guide stopped after an error");
            log("panic in the in-game guide (caught): guide off until the game restarts");
            return;
        }
        // The grace light under its own guard: if it fails, everything it
        // made is given back and the drawn guide stands in.
        let ok = catch_unwind(AssertUnwindSafe(|| {
            self.grace_step(hub, position, player, chunk, frame_count, dead);
        }));
        if ok.is_err() {
            self.grace_fail("it stopped after an error in the game");
        }
        if let Some(started) = started {
            self.guide_us = started.elapsed().as_secs_f32() * 1e6;
        }
    }

    /// Whether the game shows the grace light at all (its functions were
    /// found and it has not failed).
    fn grace_works(&self) -> bool {
        crate::fx::available() && self.grace_failed.is_none()
    }

    #[cfg(feature = "game-tests")]
    /// How many lights of the grace light stand now, and how many are
    /// fading out; and how many effect instances are held (test report).
    pub fn grace_count(&self) -> (usize, usize, usize) {
        let (standing, fading) = self.trail.count();
        let leaving = self.lights.held().iter().filter(|h| h.leaving).count();
        (
            standing + self.lights.held().len() - leaving
                + self.runners.iter().filter(|r| r.gone.is_none()).count(),
            fading + leaving + self.runners.iter().filter(|r| r.gone.is_some()).count(),
            self.effects.len() + self.spot_fx.len() + self.runners.len(),
        )
    }

    #[cfg(feature = "game-tests")]
    /// At a test stop, distinguish running effects from queued instances.
    pub fn flow_running(&self) -> usize {
        self.runners
            .iter()
            .filter(|r| r.gone.is_none() && r.effect.state() == 1)
            .count()
    }

    #[cfg(feature = "game-tests")]
    /// How far the look is from subtle (0) to clear (1) (test report).
    pub fn grace_level(&self) -> f32 {
        self.grace_level
    }

    #[cfg(feature = "game-tests")]
    /// Test runs: every effect instance given back at once (before another
    /// look is tried).
    pub fn grace_release_for_test(&mut self) {
        self.grace_release();
    }

    #[cfg(feature = "game-tests")]
    /// Why the grace light is off for the session, if it failed.
    pub fn grace_failure(&self) -> Option<&str> {
        self.grace_failed.as_deref()
    }

    #[cfg(feature = "game-tests")]
    /// Test runs: the grace light fails now, as after an error in the
    /// game (what the page and the drawn guide do then).
    pub fn grace_fail_for_test(&mut self) {
        self.grace_fail("it was stopped by the test");
    }

    /// Gives back every effect instance at once.
    fn grace_release(&mut self) {
        self.trail.clear();
        self.grace_route = None;
        self.boundary = None;
        self.line = None;
        // Dropping an instance ends it and gives its reference back.
        self.effects.clear();
        self.lights.clear();
        self.spot_fx.clear();
        self.glide = None;
        self.flock.clear();
        self.runners.clear();
        self.flow_tracks.clear();
    }

    /// The grace light is off for the rest of the session: everything is
    /// given back (if even that fails, the instances are left to the game
    /// rather than touched again).
    fn grace_fail(&mut self, why: &str) {
        if self.grace_failed.is_some() {
            return;
        }
        self.grace_failed = Some(why.to_string());
        let held = std::mem::take(&mut self.effects);
        let spots = std::mem::take(&mut self.spot_fx);
        let runners = std::mem::take(&mut self.runners);
        let count = held.len() + spots.len() + runners.len();
        self.trail.clear();
        self.lights.clear();
        self.grace_route = None;
        self.boundary = None;
        self.line = None;
        let mut held = std::mem::ManuallyDrop::new(held);
        let mut spots = std::mem::ManuallyDrop::new(spots);
        let mut runners = std::mem::ManuallyDrop::new(runners);
        let dropped = catch_unwind(AssertUnwindSafe(|| {
            while held.pop().is_some() {}
            while spots.pop().is_some() {}
            while runners.pop().is_some() {}
        }));
        log(&format!(
            "guide: the grace light is off for this session ({why}); {count} effects given back{}",
            if dropped.is_err() {
                " (giving back failed: the rest is left to the game)"
            } else {
                ""
            }
        ));
    }

    /// The grace light: keeps the game's own light along the way to the
    /// next waypoint, as a line of lights on the ground or as rays that stand
    /// (the setting's shape). Everything is given back at once on
    /// a loading screen, a warp, a death, in a menu, on another map, when
    /// the style or the guide is switched off and when the route changes;
    /// a waypoint reached fades its lights out.
    fn grace_step(
        &mut self,
        hub: &Arc<Hub>,
        position: &Position,
        player: &PlayerIns,
        chunk: [f32; 3],
        frame_count: u64,
        dead: bool,
    ) {
        if !self.grace_works() {
            return;
        }
        let global = position.global.map(|g| [g.x, g.y, g.z]);
        let warped = match (self.last_global, global) {
            (Some(a), Some(b)) => (0..3).any(|i| (a[i] - b[i]).abs() > WARP_M),
            _ => false,
        };
        self.last_global = global;
        // Over an open menu or a message the world goes on, and so does the
        // light. Without any display (0) a loading screen may be near.
        self.menu_frames = if matches!(self.last_hud, Some(1..=HUD_DEFAULT)) {
            0
        } else {
            self.menu_frames.saturating_add(1)
        };
        if position.status != Status::Tracking
            || dead
            || self.boss_bar
            || warped
            || self.menu_frames >= MENU_FRAMES
        {
            // The world the lights stood in is gone, or not to be seen.
            if !self.effects.is_empty()
                || !self.spot_fx.is_empty()
                || !self.runners.is_empty()
                || self.line.is_some()
            {
                self.grace_release();
            }
            return;
        }
        if !frame_count.is_multiple_of(GRACE_EVERY) {
            // The gap in the line around the player moves with the
            // player in every frame, and the flow's runners run.
            self.spots_gap(position, chunk);
            self.flow_frame(position, player, chunk);
            return;
        }
        // The page holds the lock for a moment: leave things as they are.
        let Some(frame) = hub.guide_frame() else {
            return;
        };
        let on = frame.settings.enabled && frame.settings.style.shows(true).1;
        if frame
            .target
            .as_deref()
            .is_some_and(|t| on && t.on_player_map && t.frame != position.frame)
        {
            // At a block border the target is a position behind for a
            // moment: the lights stay as they are until it has caught up
            // (the line waits: its way is in the frame before).
            return;
        }
        // Until the warp the page names the grace and walking guidance waits.
        let target = frame
            .target
            .as_deref()
            .filter(|t| on && t.on_player_map && t.local.is_some());
        // Another route, none (unless this one was walked to its end), or
        // the grace light switched off: everything goes at once. The next
        // waypoint of the same route, also one the game cannot show the
        // way to (on another map): its lights fade or sink.
        let route = frame
            .target
            .as_deref()
            .filter(|_| on)
            .map(|t| t.route.as_str())
            .or_else(|| {
                frame
                    .active_route
                    .as_deref()
                    .filter(|_| on && frame.target.is_none())
            });
        let boundary = target.and_then(|t| Some((t.stop?, *t.path_local.last()?)));
        // The flow's runners tell a new stretch by themselves and fade.
        let flows = self.shape_override.unwrap_or(frame.settings.shape) == GraceShape::Flow;
        let new_route = self.grace_route.as_deref() != route;
        if new_route || (!flows && self.boundary != boundary) {
            if flows && self.effects.is_empty() && self.spot_fx.is_empty() {
                // They go on along the new way where it is near, and fade
                // where it is not.
            } else if !self.effects.is_empty()
                || !self.spot_fx.is_empty()
                || !self.runners.is_empty()
            {
                self.grace_release();
            }
            self.grace_route = route.map(String::from);
            self.boundary = boundary;
        }
        // The look: the setting's, by the game's clock; it moves there
        // step by step while lights stand.
        // As rays the look moves there step by step while lights stand;
        // the line's lights come and go softly by themselves.
        let shape = self.shape_override.unwrap_or(frame.settings.shape);
        let as_line = shape != GraceShape::Rays;
        if self.look_override.is_none() {
            let wanted = frame.settings.brightness.level(clock_hour());
            self.grace_level = if as_line || self.effects.is_empty() {
                wanted
            } else {
                self.grace_level + (wanted - self.grace_level).clamp(-LEVEL_STEP, LEVEL_STEP)
            };
        }
        // The line: its way from here, as it is now; its lights go on
        // along it. Rays that stood (the shape was changed) go at once.
        if as_line {
            if !self.effects.is_empty() {
                self.trail.clear();
                self.effects.clear();
            }
            let previous_up = self.line_look.up;
            self.line_look = self
                .line_override
                .unwrap_or_else(|| line::Look::mix(self.grace_level));
            self.line_look = frame.settings.line_look(self.line_look);
            if let Some(test) = self.line_override {
                self.line_look.up = test.up;
            }
            if shape == GraceShape::Flow {
                let look = self
                    .flow_override
                    .unwrap_or_else(|| flow::Look::mix(self.grace_level));
                self.line_look.ahead = frame.settings.flow_look(look).ahead;
            }
            let way = target
                .and_then(|t| line::line(t, position.local, &frame.settings, &self.line_look));
            // In a fall, or a step off the way until it is searched anew,
            // the flow stays on the line it has for a moment.
            let keep = flows
                && way.is_none()
                && !new_route
                && target.is_some_and(|t| !t.no_path)
                && (self.line.as_ref()).is_some_and(|l| l.on_ground && l.frame == position.frame)
                && self.flow_clock - self.line_at < LINE_KEPT_S;
            if way.is_some() {
                self.line_at = self.flow_clock;
            }
            if !keep {
                self.line = way;
            }
            if shape == GraceShape::Flow {
                // The flow runs along the same way; lights of the line
                // that stood (the shape was changed) go at once.
                self.lights.clear();
                self.spot_fx.clear();
                self.flow_on = true;
                self.flow_look = self
                    .flow_override
                    .unwrap_or_else(|| flow::Look::mix(self.grace_level));
                self.flow_look = frame.settings.flow_look(self.flow_look);
                if let Some(test) = self.flow_override {
                    self.flow_look.up = test.up;
                }
                if let Some(t) = target {
                    self.epoch = flow::Epoch {
                        run: t.run,
                        waypoint: t.waypoint,
                        apart: self.flow_look.apart,
                    };
                }
                if !keep {
                    self.glide_step(target, position);
                }
                self.flow_frame(position, player, chunk);
            } else {
                self.flow_on = false;
                self.glide = None;
                self.flock.clear();
                self.runners.clear();
                self.flow_tracks.clear();
                self.spots_step(position, player, chunk);
                if self.measure && previous_up != self.line_look.up {
                    let standing: Vec<_> = self
                        .lights
                        .held()
                        .iter()
                        .filter(|h| !h.leaving && h.rise == 1.)
                        .map(|h| (h.id, h.at[1]))
                        .collect();
                    log(&format!(
                        "guide test: height {:.1} -> {:.1} m, standing (id, y) {standing:?}",
                        previous_up, self.line_look.up
                    ));
                }
            }
            return;
        }
        self.line = None;
        self.flow_on = false;
        self.glide = None;
        self.flock.clear();
        self.runners.clear();
        self.flow_tracks.clear();
        self.lights.clear();
        self.spot_fx.clear();
        let look = self
            .look_override
            .unwrap_or_else(|| frame.settings.ray_look(Look::mix(self.grace_level)));
        let effect_id = self.effect_override.unwrap_or(crate::fx::GUIDANCE_RAYS);
        let mut lights = target
            .map(|t| grace::lights(t, position.local, &frame.settings, &look))
            .unwrap_or_default();
        let moved = (0..3).any(|i| (chunk[i] - self.grace_chunk[i]).abs() > 0.01);
        self.grace_chunk = chunk;
        let havok_man = unsafe { CSHavokMan::instance() }.ok();
        let ground = havok_man.map(|m| Ground::new(&m.phys_world, player, position, chunk));
        grace::settle(&mut lights, |l| {
            let g = ground.as_ref()?;
            g.column(l.at, g.mist_floor(l.at, l.on_ground).0?)
        });
        let acts = self.trail.step(
            frame_count,
            target.map(|t| (t.route.as_str(), t.waypoint)),
            &position.frame,
            &lights,
            moved,
        );
        if acts.is_empty() {
            return;
        }
        let matrix = |l: &Light| {
            crate::fx::Matrix::at(
                [
                    l.at[0] + chunk[0],
                    l.at[1] + l.up + chunk[1],
                    l.at[2] + chunk[2],
                ],
                l.yaw,
                l.pitch,
            )
        };
        for act in acts {
            match act {
                Act::Spawn { slot, light } => {
                    let made = (self.effects.len() < grace::CAP)
                        .then(|| crate::fx::Effect::spawn(effect_id, &matrix(&light)))
                        .flatten()
                        .map(|effect| Held { slot, effect });
                    if self.look_override.is_some() {
                        log(&format!(
                            "guide: light {} {:.0} m ahead at {:.1?}, ground {:.1}, player {:.1?}",
                            light.key, light.ahead, light.at, light.at[1], position.local
                        ));
                    }
                    match made {
                        Some(held) => {
                            self.effects.push(held);
                            self.grace_misses = 0;
                        }
                        None => {
                            self.trail.not_made(slot);
                            self.grace_misses += 1;
                        }
                    }
                }
                Act::Move { slot, light, .. } => {
                    if let Some(h) = self.effects.iter_mut().find(|h| h.slot == slot) {
                        h.effect.place(&matrix(&light));
                    }
                }
                Act::Fade { slot } => {
                    if let Some(h) = self.effects.iter_mut().find(|h| h.slot == slot) {
                        h.effect.stop();
                    }
                }
                Act::End { slot } => {
                    if let Some(h) = self.effects.iter_mut().find(|h| h.slot == slot) {
                        h.effect.end();
                    }
                }
                Act::Release { slot } => self.effects.retain(|h| h.slot != slot),
            }
        }
        if self.grace_misses >= GRACE_MISSES {
            self.grace_fail("the game made no light effect");
        }
    }

    /// The line's lights, looked at with the way (`line::Lights` says
    /// what to make, put anew and give back): a new one is made under the
    /// ground and rises over about two seconds, one the way has no more
    /// stays behind the player for a while or sinks where it stands.
    /// Nothing pops in or out.
    fn spots_step(&mut self, position: &Position, player: &PlayerIns, chunk: [f32; 3]) {
        if self.lights.is_empty() && self.line.is_none() {
            return;
        }
        let look = self.line_look;
        let on_ground = self.line.as_ref().is_some_and(|w| w.on_ground);
        let here = position.local;
        let havok_man = unsafe { CSHavokMan::instance() }.ok();
        let ground = havok_man.map(|m| Ground::new(&m.phys_world, player, position, chunk));
        let sample = |at| {
            let g = ground.as_ref()?;
            g.column(at, g.mist_floor(at, on_ground).0?)
        };
        if let Some(line) = &self.line {
            self.lights.settle(line, &look)
        }
        let acts = self
            .lights
            .step(here, &position.frame, self.line.as_ref(), &look, &sample);
        let effect_id = self.effect_override.unwrap_or(crate::fx::ITEM_GLOW);
        for act in acts {
            match act {
                line::Do::Make { id, at, yaw } => {
                    let m = spot_matrix(&look, here, chunk, at, 0.0, yaw);
                    let start = self.measure.then(Instant::now);
                    let made = crate::fx::Effect::spawn(effect_id, &m);
                    if let Some(start) = start
                        && start.elapsed().as_millis() >= 10
                    {
                        log(&format!(
                            "guide test: spawn of light {id} took {:.1} ms",
                            start.elapsed().as_secs_f32() * 1000.
                        ));
                    }
                    match made {
                        Some(effect) => {
                            self.grace_misses = 0;
                            self.spot_fx.push(SpotFx { id, effect });
                        }
                        None => {
                            self.lights.not_made(id);
                            self.grace_misses += 1;
                        }
                    }
                }
                line::Do::Put { id, at, yaw, rise } => {
                    if let Some(f) = self.spot_fx.iter_mut().find(|f| f.id == id) {
                        f.effect
                            .place(&spot_matrix(&look, here, chunk, at, rise, yaw));
                    }
                }
                // Dropping an instance ends it and gives its reference back.
                line::Do::Give { id } => self.spot_fx.retain(|f| f.id != id),
            }
        }
        if self.grace_misses >= GRACE_MISSES {
            self.grace_fail("the game made no light effect");
        }
    }

    /// The one line along the way as it is now ([`glide::Glide`]). The
    /// lights under way go over to it from where they are.
    fn glide_step(&mut self, target: Option<&guide::GuideTarget>, position: &Position) {
        let origin = (position.global)
            .map(|g| [g.x, g.y, g.z])
            .map(|g| std::array::from_fn::<f32, 3, _>(|i| g[i] - position.local[i]));
        let shift = match (self.flow_origin, origin) {
            (Some(a), Some(b)) => std::array::from_fn(|i| a[i] - b[i]),
            _ => [0.0; 3],
        };
        self.flow_origin = origin;
        if self.along.frame != position.frame {
            self.along = Along {
                frame: position.frame.clone(),
                ..Along::default()
            };
        }
        if self.along.floors.len() > 20_000 {
            self.along.floors.clear();
        }
        let shown = self.line.as_ref().is_some_and(|l| l.on_ground);
        let look = self.flow_look;
        self.glide = target
            .filter(|_| shown)
            .and_then(|t| glide::walks(t, position.local))
            .and_then(|walks| {
                glide::Glide::new(
                    &walks,
                    look.ahead + 10.0,
                    look.up,
                    |p| self.along.floor(p),
                    |p| self.along.corners.at(p),
                )
            });
        if let Some(line) = &self.glide {
            // The frame moves by whole blocks; less is rounding.
            let shift = shift.map(|v: f32| if v.abs() < 0.5 { 0.0 } else { v });
            self.flock.follow(line, shift);
        }
        self.along.corners.renew();
    }

    /// The flow, in every frame: each runner is put where it is on the
    /// way now ([`glide::Flock`], or [`Line::runners`] on a way without
    /// heights of its own). One that has reached the end of its run is
    /// asked to stop and kept while its light fades where it lies; a new
    /// one starts at the near end.
    fn flow_frame(&mut self, position: &Position, player: &PlayerIns, chunk: [f32; 3]) {
        let now = Instant::now();
        let before = self.flow_clock;
        if let Some(last) = self.flow_last.replace(now) {
            // A long frame (a loading screen) does not make the flow jump.
            self.flow_clock += now.duration_since(last).as_secs_f64().min(0.1);
        }
        if self.runners.is_empty() && !(self.flow_on && self.line.is_some()) {
            self.flow_tracks.clear();
            return;
        }
        let way = self.line.as_ref().filter(|_| self.flow_on);
        if way.is_some_and(|w| w.frame != position.frame) {
            // The way is a frame behind for a moment.
            return;
        }
        let look = self.flow_look;
        let dt = (self.flow_clock - before) as f32;
        let gliding = way.is_some_and(|w| w.on_ground);
        let wanted = way
            .filter(|w| !w.on_ground)
            .map(|w| w.flow(&look, self.flow_clock))
            .unwrap_or_default();
        let havok_man = unsafe { CSHavokMan::instance() }.ok();
        let ground = havok_man.map(|m| Ground::new(&m.phys_world, player, position, chunk));
        let same_origin = flow::same_origin(self.grace_chunk, chunk);
        self.grace_chunk = chunk;
        if self.measure
            && let Some(first) = wanted.first()
        {
            let _ = write!(
                self.flow_trace,
                "wanted={} near={} s={:.3}",
                wanted.len(),
                first.key,
                first.s
            );
        }
        if !same_origin {
            self.flow_tracks.clear();
        }
        let wanted = if gliding {
            self.flow_tracks.clear();
            if let Some(line) = &self.glide {
                self.flock.step(line, &look, dt, FLOW_STARTS, flow::CAP);
                if let Some(ground) = &ground {
                    let (casts, missed) = self.along.look(line, ground, self.flow_clock);
                    self.flow_casts = casts;
                    self.flow_misses = u32::from(missed);
                }
            } else {
                self.flock.clear();
            }
            let flyers = self.flock.flyers().iter();
            let wanted: Vec<_> = flyers
                .map(|f| flow::Runner {
                    key: FLYER | f.key as i64,
                    s: f.s,
                    at: f.at,
                    yaw: f.yaw,
                    pitch: f.pitch,
                })
                .collect();
            if self.measure {
                let gap = (wanted.windows(2))
                    .map(|w| w[1].s - w[0].s)
                    .fold(0.0, f32::max);
                let far = wanted.last().map_or(0.0, |r| r.s);
                let _ = write!(
                    self.flow_trace,
                    "flyers={} far={far:.1} widest={gap:.1} line={:.1}",
                    wanted.len(),
                    self.glide.as_ref().map_or(0.0, |l| l.len())
                );
            }
            wanted.into_iter().map(|r| (r, true)).collect()
        } else {
            self.flock.clear();
            let mut probe = FlowProbe {
                ground,
                on_ground: false,
                casts: 0,
                missed: false,
                trace: self.measure.then_some(&mut self.flow_trace),
            };
            let mut columns = [None; flow::CAP];
            for (i, r) in wanted.iter().enumerate() {
                columns[i] = probe.column(r, r.at);
            }
            let ready = self.flow_tracks.step(
                self.epoch,
                &wanted,
                &columns,
                look.up,
                dt * look.speed,
                |r, a, b| probe.clear(r, a, b),
            );
            self.flow_misses = u32::from(probe.missed);
            self.flow_casts = probe.casts;
            ready
        };
        let matrix = |r: &flow::Runner| {
            crate::fx::Matrix::at(std::array::from_fn(|i| r.at[i] + chunk[i]), r.yaw, r.pitch)
        };
        let effect_id = self.effect_override.unwrap_or(crate::fx::GUIDANCE_FLOW);
        // The age of the youngest effect on each runner under way.
        let youngest = |runners: &[Running], key: i64| {
            let on = runners.iter().filter(|r| r.gone.is_none() && r.key == key);
            on.map(|r| r.age).reduce(f32::min)
        };
        for i in 0..self.runners.len() {
            let followed = youngest(&self.runners, self.runners[i].key);
            let r = &mut self.runners[i];
            if let Some(gone) = r.gone.as_mut() {
                *gone += dt;
                continue;
            }
            r.age += dt;
            // The next one has run beside it for long enough.
            let relieved = followed.is_some_and(|a| (FLOW_BOTH_S..r.age - 0.5).contains(&a));
            match wanted
                .iter()
                .find(|(next, continuing)| next.key == r.key && *continuing && !relieved)
            {
                Some((next, _)) => {
                    if r.effect.state() >= 3 {
                        if self.measure {
                            let _ = write!(self.flow_trace, " expired={}", r.key);
                        }
                        // Release the expired reference before its replacement
                        // is spawned below, even at the held cap.
                        r.gone = Some(FLOW_FADE_S);
                    } else {
                        r.effect.place(&matrix(next));
                    }
                }
                None => {
                    if self.measure {
                        let _ = write!(self.flow_trace, " stop={}", r.key);
                    }
                    r.effect.stop();
                    r.gone = Some(0.0);
                }
            }
        }
        self.runners
            .retain(|r| r.gone.is_none_or(|g| g < FLOW_FADE_S));
        // The nearest first, a few in each frame: a long way does not start
        // all of its lights at once. A runner without an effect comes
        // before one that needs its next.
        let mut starts: Vec<_> = (wanted.iter())
            .filter_map(|(next, _)| match youngest(&self.runners, next.key) {
                None => Some((false, next)),
                Some(age) => (age >= Running::due(next.key)).then_some((true, next)),
            })
            .collect();
        starts.sort_by_key(|(relief, _)| *relief);
        for (_, next) in starts.into_iter().take(FLOW_STARTS) {
            let key = next.key;
            let ages = self.runners.iter();
            let ages = ages.map(|r| r.gone.map(|g| (g * 1000.0) as u32));
            if let Some(i) = flow::evict(ages, FLOW_HELD) {
                self.runners.remove(i);
            }
            if self.runners.len() >= FLOW_HELD {
                break;
            }
            match crate::fx::Effect::spawn(effect_id, &matrix(next)) {
                Some(effect) => {
                    self.flow_spawns += 1;
                    if self.measure {
                        let _ = write!(self.flow_trace, " spawn={key}");
                    }
                    self.grace_misses = 0;
                    self.runners.push(Running {
                        key,
                        age: 0.0,
                        gone: None,
                        effect,
                    });
                }
                None => self.grace_misses += 1,
            }
        }
        if self.grace_misses >= GRACE_MISSES {
            self.grace_fail("the game made no light effect");
        }
    }

    /// The gap in the line around the player, in every frame: the lights
    /// near the player are put as far under the ground as the player is
    /// near (a few of them at most).
    fn spots_gap(&mut self, position: &Position, chunk: [f32; 3]) {
        let look = self.line_look;
        if look.gap <= 0.0 || self.lights.frame() != position.frame {
            return;
        }
        let here = position.local;
        let reach = look.gap + line::GAP_OVER + 3.0;
        for h in self.lights.held() {
            if h.rise > 0.0
                && (h.at[0] - here[0]).hypot(h.at[2] - here[2]) < reach
                && let Some(f) = self.spot_fx.iter_mut().find(|f| f.id == h.id)
            {
                f.effect
                    .place(&spot_matrix(&look, here, chunk, h.at, h.rise, h.yaw));
            }
        }
    }

    /// Use the mapped movement controls (including keyboard), projected
    /// through the camera into east/south. Never infer input from facing.
    fn wall_input() -> Option<[f32; 2]> {
        use eldenring::cs::{CSCamExt, CSCamera, UserInputKey};
        use eldenring::fd4::FD4PadManager;
        // SAFETY: read only during the game frame, as with the guide camera.
        let pads = unsafe { FD4PadManager::instance() }.ok()?;
        let pad = pads.get_in_game_pad()?;
        let pressed = |key| {
            if pad.poll_digital_input(key) {
                1.0_f32
            } else {
                0.
            }
        };
        let f = pressed(UserInputKey::MoveForwards) - pressed(UserInputKey::MoveBackwards);
        let r = pressed(UserInputKey::MoveRight) - pressed(UserInputKey::MoveLeft);
        if f == 0. && r == 0. {
            return None;
        }
        // SAFETY: the live camera is only borrowed for this frame.
        let camera = unsafe { CSCamera::instance() }.ok()?;
        let v = camera.pers_cam_1.forward();
        let n = f.hypot(r) * v.0.hypot(v.2);
        (n > 0.01).then(|| [(v.0 * f + v.2 * r) / n, (-v.2 * f + v.0 * r) / n])
    }

    fn wall_step(
        &mut self,
        hub: &Hub,
        position: &Position,
        player: &PlayerIns,
        chunk: [f32; 3],
        dead: bool,
    ) {
        let here = codex_core::navigate::Here::of(position).filter(|h| {
            !dead
                && !player.chr_ins.modules.ride.is_mounted
                && h.have_height
                && !position.settling
                && !position.frame_uncertain
                && position.walking().is_some_and(|p| p.live)
        });
        let Some(check) = hub.try_wall_check(|link| {
            let h = here.as_ref().filter(|h| link.near(h.map, h.at))?;
            Some((h.at, Self::wall_input()?))
        }) else {
            // Lock contention may lose one frame, never the accumulated grid.
            return;
        };
        let start = Instant::now();
        let Some(here) = here.filter(|h| check.link.near(h.map, h.at)) else {
            self.wall = None;
            hub.try_wall_result(check, BlockId::NONE, Evidence::Unknown);
            return;
        };
        let Some(id) = BlockId::parse(&position.block) else {
            self.wall = None;
            return;
        };
        // SAFETY: same physics singleton and frame lifetime as the mist rays.
        let Ok(havok) = (unsafe { CSHavokMan::instance() }) else {
            self.wall = None;
            return;
        };
        let ground = Ground::new(&havok.phys_world, player, position, chunk);
        if self.wall.as_ref().is_none_or(|(block, s, t)| {
            *block != id || s.check != check || t.elapsed().as_secs_f32() > 0.5
        }) {
            self.wall = Some((id, Sweep::new(check), start));
        }
        let (_, sweep, last) = self.wall.as_mut().unwrap();
        *last = start;
        let [x, y, z] = position.local;
        let [east, south, h] = here.at;
        let local = |p: [f32; 3]| [x + (p[0] - east), y + (p[2] - h), z - (p[1] - south)];
        // Include a fresh control under the player in the eight-ray cap.
        let mut result = (!ground
            .height_between(position.local, 0.45, 0.5)
            .is_some_and(|floor| (floor - y).abs() < 0.25))
        .then_some(Evidence::Unknown);
        for _ in 1..8 {
            if result.is_some() || start.elapsed().as_micros() >= 220 {
                break;
            }
            result = sweep.advance(|a, b| {
                ground
                    .contact(local(a), local(b))
                    .map(|p| [east + (p[0] - x), south - (p[2] - z), h + (p[1] - y)])
            });
        }
        self.wall_frames += 1;
        self.wall_max_us = self.wall_max_us.max(start.elapsed().as_micros());
        if let Some(e) = result {
            self.wall = None;
            hub.try_wall_result(check, id, e);
        }
        if self.wall_frames.is_multiple_of(300) {
            log(&format!(
                "wall checks: {} active frames, peak {} us",
                self.wall_frames, self.wall_max_us
            ));
            self.wall_max_us = 0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        hub: &Arc<Hub>,
        mapper: Option<&WorldMapper>,
        position: &Position,
        player: &PlayerIns,
        chunk: [f32; 3],
        frame_count: u64,
        dead: bool,
    ) {
        self.wall_step(hub, position, player, chunk, dead);
        self.drawn = 0;
        if let Some(m) = mapper {
            if !self.mapper_sent {
                self.mapper_sent = hub.try_set_mapper(m.clone());
            }
            if self.graces.is_none()
                && frame_count.is_multiple_of(60)
                && let Some(rows) = read_graces(m)
            {
                log(&format!(
                    "guide: {} graces on the maps (overworld {}, underground {}, dlc {})",
                    rows.len(),
                    rows.iter()
                        .filter(|r| r.grace.map == MapName::Overworld)
                        .count(),
                    rows.iter()
                        .filter(|r| r.grace.map == MapName::Underground)
                        .count(),
                    rows.iter().filter(|r| r.grace.map == MapName::Dlc).count(),
                ));
                self.graces = Some(rows);
                self.graces_pending = true;
            }
        }
        if position.status != Status::Tracking {
            return;
        }
        if let Some(rows) = self.graces.as_mut()
            && frame_count.is_multiple_of(FLAGS_EVERY)
            && read_flags(rows)
        {
            self.graces_pending = true;
        }
        if self.graces_pending
            && let Some(rows) = &self.graces
            && hub.try_set_graces(rows.iter().map(|r| r.grace.clone()).collect())
        {
            self.graces_pending = false;
            let count = rows.iter().filter(|r| r.grace.discovered).count();
            if self.logged_discovered != Some(count) {
                log(&format!("guide: {count} graces discovered"));
                self.logged_discovered = Some(count);
            }
        }

        // Only in normal play: not in menus or loading screens.
        // Sample once for both guide passes, before either can draw or
        // enqueue a banner. Ordinary enemy tags only matter for travel.
        // SAFETY: the game's frontend singleton, read on the frame thread.
        let fe = unsafe { CSFeManImp::instance() }.ok();
        let hud = fe.map(hud_byte);
        let boss_bar = fe.is_some_and(|fe| {
            guide::boss_bar_visible(
                fe.frontend_values
                    .boss_list_tag_data
                    .iter()
                    .map(|t| (t.is_visible, !t.field_ins_handle.is_empty())),
            )
        });
        if boss_bar != self.boss_bar {
            log(&format!("guide: boss health bar visible {boss_bar}"));
            self.boss_bar = boss_bar;
        }
        if hud != self.last_hud {
            log(&format!("guide: HUD state {hud:?}"));
            self.last_hud = hud;
        }
        if self.boss_bar || hud != Some(HUD_DEFAULT) {
            return;
        }
        let Some(frame) = hub.guide_frame() else {
            return;
        };
        // Drop existing effects this frame, including on the same route
        // and between updates of the walking line. Still send the notice.
        if !dead
            && frame_count.is_multiple_of(15)
            && frame.settings.enabled
            && frame.settings.notices
            && frame
                .target
                .as_ref()
                .is_none_or(|t| t.frame == position.frame)
            && let Some(banners) = &mut self.notices
        {
            banners.show(&frame);
        }
        let Some(target) = frame.target.filter(|t| t.frame == position.frame) else {
            return;
        };
        // Action cues apply to every style, including the grace light.
        let shapes = guide::drawn(&target, position.local, &frame.settings, self.grace_works());
        let ribbon = cfg!(feature = "ground-ribbon")
            && !dead
            && self.grace_works()
            && frame.settings.show_ribbon();
        if shapes.is_empty() && !ribbon {
            return;
        }
        let Some(ez) = (unsafe { RendMan::instance_mut() })
            .ok()
            .map(|r| r.debug_ez_draw.as_mut())
        else {
            return;
        };
        let h = |p: [f32; 3]| HavokPosition(p[0] + chunk[0], p[1] + chunk[1], p[2] + chunk[2], 0.0);
        let before = ez.current_buffer().ez_draw_state.base.depth_mode;
        if self.measure && self.depth_seen.len() < 16 {
            self.depth_seen.push(before);
            if self.depth_seen.len() == 16 {
                log(&format!(
                    "guide test: depth mode found at our draw, 16 frames: {:?}",
                    self.depth_seen
                ));
            }
        }
        ez.set_depth_mode(self.depth_mode.unwrap_or(BLEND_MODE));
        let havok_man = unsafe { CSHavokMan::instance() }.ok();
        let ground = havok_man.map(|m| Ground::new(&m.phys_world, player, position, chunk));
        let triangle = |ez: &mut eldenring::cs::CSEzDraw,
                        a: HavokPosition,
                        b: HavokPosition,
                        c: HavokPosition| {
            ez.draw_triangle(&Triangle {
                origin: F32Vector4(a.0, a.1, a.2, 1.0),
                edge1: F32Vector4(b.0 - a.0, b.1 - a.1, b.2 - a.2, 0.0),
                edge2: F32Vector4(c.0 - a.0, c.1 - a.1, c.2 - a.2, 0.0),
            });
        };
        // Ribbon vertices already have individual floor hits. The flat
        // chevron adjustment in grounded() would move them off that floor.
        #[cfg(feature = "ribbon-test")]
        let mut probes = Vec::new();
        // Kept probes are frame positions: a new offset makes them stale.
        if !ribbon || self.ribbon_chunk != chunk {
            self.ribbon_floor.clear();
            self.ribbon_chunk = chunk;
        }
        let strip = if ribbon && let Some(g) = &ground {
            let cache = &mut self.ribbon_floor;
            cache.next_frame();
            guide::ribbon::triangles(&target, position.local, &frame.settings, |p| {
                cache.floor(p, |at| {
                    let hit = g.height_between(at, RIBBON_RAY_UP, RIBBON_RAY_DOWN);
                    #[cfg(feature = "ribbon-test")]
                    probes.push((at, hit));
                    hit
                })
            })
        } else {
            Vec::new()
        };
        #[cfg(feature = "ribbon-test")]
        {
            self.ribbon_casts = probes.len() as u32;
            self.ribbon_m = strip_m(&strip);
            // Why a short strip ended: its last two rows of probes, each
            // as x, z, the path's height and the floor found.
            if ribbon && self.ribbon_m < 19.5 && (self.ribbon_m - self.ribbon_logged).abs() > 0.5 {
                self.ribbon_logged = self.ribbon_m;
                let tail: Vec<String> = probes[probes.len().saturating_sub(6)..]
                    .iter()
                    .map(|(p, hit)| {
                        let hit = hit.map_or("-".into(), |h| format!("{h:.2}"));
                        format!("({:.2},{:.2}) {:.2}/{hit}", p[0], p[2], p[1])
                    })
                    .collect();
                log(&format!(
                    "ribbon test: {:.2} m, {} probes, player {:.2},{:.2},{:.2}: {}",
                    self.ribbon_m,
                    probes.len(),
                    position.local[0],
                    position.local[1],
                    position.local[2],
                    tail.join(" ")
                ));
                // The way ahead: each point as metres along, then height.
                if let Some((way, _)) = codex_core::grace::way_points(&target, position.local) {
                    let mut along = 0.;
                    let mut last = way.first().copied().unwrap_or_default();
                    let ahead: Vec<String> = way
                        .iter()
                        .map(|p| {
                            along += (p[0] - last[0]).hypot(p[2] - last[2]);
                            last = *p;
                            format!("{along:.2}/{:.2}({:.1},{:.1})", p[1], p[0], p[2])
                        })
                        .take(14)
                        .collect();
                    log(&format!("ribbon test way: {}", ahead.join(" ")));
                }
            }
        }
        for s in shapes
            .into_iter()
            .filter_map(|s| grounded(s, ground.as_ref(), target.path_heights))
        {
            self.drawn += 1;
            match s {
                Shape::Line {
                    from,
                    to,
                    half_width,
                    rgba,
                } => {
                    ez.set_color(&color(rgba));
                    ez.draw_line(&h(from), &h(to));
                    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
                    let l = (dx * dx + dz * dz).sqrt();
                    if half_width > 0.0 && l > f32::EPSILON {
                        let (sx, sz) = (-dz / l * half_width, dx / l * half_width);
                        let side = |p: [f32; 3], k: f32| h([p[0] + sx * k, p[1], p[2] + sz * k]);
                        ez.set_fill_mode(EzDrawFillMode::Fill);
                        triangle(ez, side(from, 1.0), side(to, 1.0), side(to, -1.0));
                        triangle(ez, side(from, 1.0), side(to, -1.0), side(from, -1.0));
                    }
                }
                Shape::Capsule {
                    bottom,
                    top,
                    radius,
                    rgba,
                } => {
                    ez.set_fill_mode(EzDrawFillMode::Fill);
                    ez.set_color(&color(rgba));
                    ez.draw_capsule(&h(top), &h(bottom), radius);
                }
                Shape::Triangle { a, b, c, rgba } => {
                    ez.set_fill_mode(EzDrawFillMode::Fill);
                    ez.set_color(&color(rgba));
                    triangle(ez, h(a), h(b), h(c));
                }
            }
        }
        if !strip.is_empty() {
            // Drawn inside the guide's own blending mode (above).
            #[cfg(feature = "ribbon-test")]
            {
                let mode = self.ribbon_mode.or(self.depth_mode).unwrap_or(BLEND_MODE);
                self.log_ribbon_state(ez, before, mode);
                ez.set_depth_mode(mode);
            }
            ez.set_fill_mode(EzDrawFillMode::Fill);
            for s in strip {
                if let Shape::Triangle { a, b, c, rgba } = s {
                    self.drawn += 1;
                    ez.set_color(&color(rgba));
                    triangle(ez, h(a), h(b), h(c));
                }
            }
        }
        ez.set_depth_mode(before);
    }

    /// Test builds: the draw state the ribbon found, when it changes.
    #[cfg(feature = "ribbon-test")]
    fn log_ribbon_state(&mut self, ez: &eldenring::cs::CSEzDraw, found: u32, mode: u32) {
        let base = &ez.current_buffer().ez_draw_state.base;
        let at = (base as *const eldenring::cs::FD4EzDrawState).cast::<u8>();
        // SAFETY: fields of the state inside its own 0xb0 bytes.
        let word = |o: usize| unsafe { at.add(o).cast::<u32>().read_unaligned() };
        let state = [found, word(0x2c), word(0x30), mode];
        if !self.ribbon_states.contains(&state) {
            self.ribbon_states.push(state);
            log(&format!(
                "ribbon test: draw state depth mode {}, +2c {}, +30 {}, ribbon draws with {}, see-through {}",
                state[0],
                state[1],
                state[2],
                state[3],
                word(0x34) & 0xff
            ));
        }
    }
}
/// Test builds: metres of the ribbon's middle, six triangles a segment:
/// the first starts at the left edge (a to b), the last two end at the
/// right one (c of the fifth, c of the sixth).
#[cfg(feature = "ribbon-test")]
fn strip_m(strip: &[guide::Shape]) -> f32 {
    strip
        .as_chunks::<6>()
        .0
        .iter()
        .map(|p| match (&p[0], &p[4], &p[5]) {
            (
                guide::Shape::Triangle { a, b, .. },
                guide::Shape::Triangle { c, .. },
                guide::Shape::Triangle { c: d, .. },
            ) => ((b[0] + c[0] - a[0] - d[0]) * 0.5).hypot((b[2] + c[2] - a[2] - d[2]) * 0.5),
            _ => 0.,
        })
        .sum()
}
