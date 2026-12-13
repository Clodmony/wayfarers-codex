//! The in-game guide: the way to the next waypoint drawn in the game world
//! with the game's own debug renderer (`CSEzDraw`), and the Sites of Grace
//! the player has discovered (for "fast travel, then this way").
//!
//! What to draw is worked out in `codex-core::guide` (tested there); this
//! file only reads the game and hands the shapes to the renderer. It runs
//! in the frame task, under its own `catch_unwind`: after a panic the guide
//! switches itself off for the rest of the session.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use codex_core::coords::{BlockId, Layer, MapName, WorldMapper, map_px};
use codex_core::flow;
use codex_core::grace::{self, Act, Light, Look, Trail};
use codex_core::guide::{self, Grace, GraceShape, Shape};
use codex_core::line::{self, Line};
use codex_core::server::Hub;
use codex_core::tracker::{Position, Status};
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
/// The flow: frames a runner that has ended its run is kept (asked to
/// stop, its light fading where it lies) before it is given back, and
/// the most instances held at once, those fading among them.
const FLOW_FADE_FRAMES: u32 = 360;
const FLOW_HELD: usize = 3 * flow::CAP;

/// Names the graces in the player's language, from the game's own text
/// files (read by codex-items, as for the item names). Runs in the map
/// thread, after the item list; until then the page shows grace numbers.
pub fn read_names(hub: &Hub, files: &Path, dll_dir: &Path, oodle: &dyn codex_map::Decompress) {
    let started = Instant::now();
    let lang = crate::items::language(dll_dir);
    match crate::items::names(files, oodle, lang) {
        Ok(names) => {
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
        }
        Err(e) => log(&format!(
            "guide: no place names ({e}); graces are shown by number"
        )),
    }
}

/// A grace row and the event flag that says it is discovered.
struct GraceRow {
    grace: Grace,
    flag: u32,
}

#[derive(Default)]
pub struct Guide {
    graces: Option<Vec<GraceRow>>,
    /// The list still to hand to the hub (its lock was busy).
    graces_pending: bool,
    mapper_sent: bool,
    disabled: bool,
    last_hud: Option<u8>,
    /// The discovered count last logged.
    logged_discovered: Option<usize>,
    /// Shapes drawn in the last frame, for the test report.
    pub drawn: usize,
    /// Test runs: the depth mode to draw with (the game's default if none).
    pub depth_mode: Option<u32>,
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
    flow_last: Option<Instant>,
    /// Test runs: the flow's look instead of the setting's.
    pub flow_override: Option<flow::Look>,
}

/// One runner of the flow.
struct Running {
    key: i64,
    /// Frames since it ended its run and was asked to stop.
    gone: Option<u32>,
    effect: crate::fx::Effect,
}

/// The effect instance of one light of the line, by its id in
/// `line::Lights`.
struct SpotFx {
    id: u32,
    effect: crate::fx::Effect,
}

/// Where a light of the line is put: `at` (frame position, on the ground)
/// lifted by the look, as far under the ground as it has not yet risen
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
    let y = at[1] + look.up - (1.0 - rise) * line::DEPTH_M - (1.0 - out) * GAP_DEPTH_M;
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
    /// The height it stands at, in the player's frame.
    y: f32,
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
    Some(unsafe { (&fe.hud_state as *const _ as *const u8).read() })
}

fn color(rgba: [f32; 4]) -> F32Vector4 {
    F32Vector4(rgba[0], rgba[1], rgba[2], rgba[3])
}

/// Puts shapes on the ground: each vertex drawn at the player's height
/// is moved to the ground under it, found with a ray down.
struct Ground<'a> {
    world: &'a CSPhysWorld,
    player: &'a PlayerIns,
    /// The player in the frame (`local`) and the frame offset.
    at: [f32; 3],
    chunk: [f32; 3],
    /// Under a low ceiling (inside a small dungeon).
    roofed: bool,
}

impl Ground<'_> {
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
        let origin = HavokPosition(
            p[0] + self.chunk[0],
            p[1] + GRACE_RAY_UP + self.chunk[1],
            p[2] + self.chunk[2],
            0.0,
        );
        let hit = self.world.cast_ray(
            GROUND_FILTER,
            &origin,
            PositionDelta(0.0, -(GRACE_RAY_UP + GRACE_RAY_DOWN), 0.0),
            self.player,
        )?;
        Some(hit.1 - self.chunk[1])
    }

    /// `p` lifted onto the ground (or left where it was).
    fn put(&self, p: [f32; 3]) -> [f32; 3] {
        match self.height(p) {
            Some(h) => [p[0], h + guide::ABOVE_FEET, p[2]],
            None => p,
        }
    }
}

/// The shape with its ground vertices on the ground.
fn grounded(shape: Shape, ground: Option<&Ground>) -> Shape {
    let Some(g) = ground else { return shape };
    match shape {
        Shape::Line {
            from,
            to,
            half_width,
            rgba,
        } => Shape::Line {
            from: g.put(from),
            to: g.put(to),
            half_width,
            rgba,
        },
        Shape::Triangle { a, b, c, rgba } => {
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
    }
}

impl Guide {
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
            self.step(hub, mapper, position, player, chunk, frame_count);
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
    }

    /// Whether the game shows the grace light at all (its functions were
    /// found and it has not failed).
    fn grace_works(&self) -> bool {
        crate::fx::available() && self.grace_failed.is_none()
    }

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

    /// How far the look is from subtle (0) to clear (1) (test report).
    pub fn grace_level(&self) -> f32 {
        self.grace_level
    }

    /// Test runs: every effect instance given back at once (before another
    /// look is tried).
    pub fn grace_release_for_test(&mut self) {
        self.grace_release();
    }

    /// Why the grace light is off for the session, if it failed.
    pub fn grace_failure(&self) -> Option<&str> {
        self.grace_failed.as_deref()
    }

    /// Test runs: the grace light fails now, as after an error in the
    /// game (what the page and the drawn guide do then).
    pub fn grace_fail_for_test(&mut self) {
        self.grace_fail("it was stopped by the test");
    }

    /// Gives back every effect instance at once.
    fn grace_release(&mut self) {
        self.trail.clear();
        self.grace_route = None;
        self.line = None;
        // Dropping an instance ends it and gives its reference back.
        self.effects.clear();
        self.lights.clear();
        self.spot_fx.clear();
        self.runners.clear();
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
        self.menu_frames = if self.last_hud == Some(HUD_DEFAULT) {
            0
        } else {
            self.menu_frames.saturating_add(1)
        };
        if position.status != Status::Tracking || dead || warped || self.menu_frames >= MENU_FRAMES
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
        if self.grace_route.as_deref() != route {
            if !self.effects.is_empty() || !self.spot_fx.is_empty() || !self.runners.is_empty() {
                self.grace_release();
            }
            self.grace_route = route.map(String::from);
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
            self.line_look = self
                .line_override
                .unwrap_or_else(|| line::Look::mix(self.grace_level));
            self.line = target
                .and_then(|t| line::line(t, position.local, &frame.settings, &self.line_look));
            if shape == GraceShape::Flow {
                // The flow runs along the same way; lights of the line
                // that stood (the shape was changed) go at once.
                self.lights.clear();
                self.spot_fx.clear();
                self.flow_on = true;
                self.flow_look = self
                    .flow_override
                    .unwrap_or_else(|| flow::Look::mix(self.grace_level));
                self.flow_frame(position, player, chunk);
            } else {
                self.flow_on = false;
                self.runners.clear();
                self.spots_step(position, player, chunk);
            }
            return;
        }
        self.line = None;
        self.flow_on = false;
        self.runners.clear();
        self.lights.clear();
        self.spot_fx.clear();
        let look = self
            .look_override
            .unwrap_or_else(|| Look::mix(self.grace_level));
        let effect_id = self.effect_override.unwrap_or(crate::fx::GUIDANCE_RAYS);
        let lights = target
            .map(|t| grace::lights(t, position.local, &frame.settings, &look))
            .unwrap_or_default();
        let moved = (0..3).any(|i| (chunk[i] - self.grace_chunk[i]).abs() > 0.01);
        self.grace_chunk = chunk;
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
        let havok_man = unsafe { CSHavokMan::instance() }.ok();
        let ground = havok_man.map(|m| Ground {
            world: &m.phys_world,
            player,
            at: position.local,
            chunk,
            roofed: position.layer == codex_core::coords::Layer::Dungeon,
        });
        // The height a light stands at: the ground under it, near the
        // path's height if the path has one.
        let height = |l: &Light| -> Option<f32> {
            let g = ground.as_ref();
            if l.on_ground {
                Some(g.and_then(|g| g.height_near(l.at)).unwrap_or(l.at[1]))
            } else {
                g.and_then(|g| g.height(l.at))
            }
        };
        let matrix = |l: &Light, y: f32| {
            crate::fx::Matrix::at(
                [l.at[0] + chunk[0], y + l.up + chunk[1], l.at[2] + chunk[2]],
                l.yaw,
                l.pitch,
            )
        };
        for act in acts {
            match act {
                Act::Spawn { slot, light } => {
                    let made = (self.effects.len() < grace::CAP)
                        .then(|| height(&light))
                        .flatten()
                        .and_then(|y| {
                            if self.look_override.is_some() {
                                // Test runs: where each light of a look stands.
                                log(&format!(
                                    "guide: light {} {:.0} m ahead at {:.1?}, ground {y:.1}, player {:.1?}",
                                    light.key, light.ahead, light.at, position.local
                                ));
                            }
                            let m = matrix(&light, y);
                            crate::fx::Effect::spawn(effect_id, &m)
                                .map(|effect| Held { slot, y, effect })
                        });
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
                Act::Move {
                    slot,
                    light,
                    ground: over_ground,
                } => {
                    if let Some(h) = self.effects.iter_mut().find(|h| h.slot == slot) {
                        if over_ground {
                            h.y = height(&light).unwrap_or(h.y);
                        }
                        h.effect.place(&matrix(&light, h.y));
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
        let ground = havok_man.map(|m| Ground {
            world: &m.phys_world,
            player,
            at: here,
            chunk,
            roofed: position.layer == codex_core::coords::Layer::Dungeon,
        });
        let floor = |at: [f32; 3]| {
            ground
                .as_ref()
                .and_then(|g| {
                    if on_ground {
                        g.height_near(at)
                    } else {
                        g.height(at)
                    }
                })
                .unwrap_or(at[1])
        };
        let acts = self
            .lights
            .step(here, &position.frame, self.line.as_ref(), &look, &floor);
        let effect_id = self.effect_override.unwrap_or(crate::fx::ITEM_GLOW);
        for act in acts {
            match act {
                line::Do::Make { id, at, yaw } => {
                    let m = spot_matrix(&look, here, chunk, at, 0.0, yaw);
                    match crate::fx::Effect::spawn(effect_id, &m) {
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

    /// The flow, in every frame: each runner is put where it is on the
    /// way now ([`Line::runners`]). One that has reached the end of its
    /// run is asked to stop and kept while its light fades where it lies;
    /// a new one starts at the near end. Nothing is made anew per frame:
    /// a runner is one effect instance for its whole run.
    fn flow_frame(&mut self, position: &Position, player: &PlayerIns, chunk: [f32; 3]) {
        let now = Instant::now();
        if let Some(last) = self.flow_last.replace(now) {
            // A long frame (a loading screen) does not make the flow jump.
            self.flow_clock += now.duration_since(last).as_secs_f64().min(0.1);
        }
        if self.runners.is_empty() && !(self.flow_on && self.line.is_some()) {
            return;
        }
        let way = self.line.as_ref().filter(|_| self.flow_on);
        if way.is_some_and(|w| w.frame != position.frame) {
            // The way is a frame behind for a moment.
            return;
        }
        let look = self.flow_look;
        let wanted = way
            .map(|w| w.runners(&look, self.flow_clock))
            .unwrap_or_default();
        let on_ground = way.is_some_and(|w| w.on_ground);
        let havok_man = unsafe { CSHavokMan::instance() }.ok();
        let ground = havok_man.map(|m| Ground {
            world: &m.phys_world,
            player,
            at: position.local,
            chunk,
            roofed: position.layer == codex_core::coords::Layer::Dungeon,
        });
        let matrix = |r: &flow::Runner| {
            let floor = ground
                .as_ref()
                .and_then(|g| {
                    if on_ground {
                        g.height_near(r.at)
                    } else {
                        g.height(r.at)
                    }
                })
                .unwrap_or(r.at[1]);
            crate::fx::Matrix::at(
                [
                    r.at[0] + chunk[0],
                    floor + look.up + chunk[1],
                    r.at[2] + chunk[2],
                ],
                r.yaw,
                r.pitch,
            )
        };
        let effect_id = self.effect_override.unwrap_or(crate::fx::GUIDANCE_FLOW);
        for r in &mut self.runners {
            if let Some(gone) = r.gone.as_mut() {
                *gone += 1;
                continue;
            }
            match wanted.iter().find(|w| w.key == r.key) {
                Some(w) => {
                    let m = matrix(w);
                    if r.effect.state() >= 3 {
                        // It ended by itself under way: another goes on
                        // from where it is.
                        match crate::fx::Effect::spawn(effect_id, &m) {
                            Some(e) => r.effect = e,
                            None => self.grace_misses += 1,
                        }
                    } else {
                        r.effect.place(&m);
                    }
                }
                None => {
                    r.effect.stop();
                    r.gone = Some(0);
                }
            }
        }
        self.runners
            .retain(|r| r.gone.is_none_or(|g| g < FLOW_FADE_FRAMES));
        while self.runners.len() > FLOW_HELD {
            // Too many fading at once (the way changed again and again):
            // the oldest go now.
            let Some(i) = self.runners.iter().position(|r| r.gone.is_some()) else {
                break;
            };
            self.runners.remove(i);
        }
        for w in &wanted {
            if self.runners.len() >= FLOW_HELD {
                break;
            }
            if self
                .runners
                .iter()
                .any(|r| r.gone.is_none() && r.key == w.key)
            {
                continue;
            }
            match crate::fx::Effect::spawn(effect_id, &matrix(w)) {
                Some(effect) => {
                    self.grace_misses = 0;
                    self.runners.push(Running {
                        key: w.key,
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

    fn step(
        &mut self,
        hub: &Arc<Hub>,
        mapper: Option<&WorldMapper>,
        position: &Position,
        player: &PlayerIns,
        chunk: [f32; 3],
        frame_count: u64,
    ) {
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
        let hud = hud_state();
        if hud != self.last_hud {
            log(&format!("guide: HUD state {hud:?}"));
            self.last_hud = hud;
        }
        if hud != Some(HUD_DEFAULT) {
            return;
        }
        let Some(frame) = hub.guide_frame() else {
            return;
        };
        let Some(target) = frame.target.filter(|t| t.frame == position.frame) else {
            return;
        };
        // The drawn guide: part of the style, or standing in where the
        // game has no grace light; its pillar alone where no walking path
        // leads and the grace light cannot.
        let shapes = guide::drawn(&target, position.local, &frame.settings, self.grace_works());
        if shapes.is_empty() {
            return;
        }
        let Some(ez) = (unsafe { RendMan::instance_mut() })
            .ok()
            .map(|r| r.debug_ez_draw.as_mut())
        else {
            return;
        };
        let h = |p: [f32; 3]| HavokPosition(p[0] + chunk[0], p[1] + chunk[1], p[2] + chunk[2], 0.0);
        if let Some(mode) = self.depth_mode {
            ez.set_depth_mode(mode);
        }
        let havok_man = unsafe { CSHavokMan::instance() }.ok();
        let ground = havok_man.map(|m| Ground {
            world: &m.phys_world,
            player,
            at: position.local,
            chunk,
            roofed: position.layer == codex_core::coords::Layer::Dungeon,
        });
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
        for s in shapes.iter().map(|s| grounded(*s, ground.as_ref())) {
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
        self.drawn = shapes.len();
    }
}
