//! The grace light: where the game's own Guidance of Grace rays stand
//! along the way to the next waypoint, and the bookkeeping of the effect
//! instances that show them.
//!
//! Nothing here touches the game. [`lights`] says where rays belong for a
//! target and a player position; [`Trail`] turns that, tick after tick,
//! into what the DLL does with its effect instances: make one, move it,
//! fade it out, end it, give it back.
//!
//! Layout: one ray source ("light") every [`STEP`] metres of the way,
//! counted from the waypoint backwards, so the lights stand still while
//! the player walks. Each is aimed at the next one, as the game's own rays
//! point from a grace along the road. Where the way bends between two
//! lights, an extra light stands at the bend and the one before it aims
//! there, so no ray is aimed across the inside of a bend.
//!
//! How bright the way reads is the [`Look`]: the subtle one is the layout
//! above with one ray effect at each light; the clear one (for daylight)
//! has several on the same line, whose light adds up. Between the two,
//! [`Look::mix`] lets the further ones in one after the other, so nothing
//! pops when day turns to night.

use crate::guide::{GuideSettings, GuideTarget};

/// A light every this many metres of the way.
pub const STEP: f32 = 14.0;
/// New lights are made from this far ahead of the player to [`END`]
/// metres ahead; a standing one stays until the player is [`KEEP_FROM`]
/// metres before it (or it is more than [`END`] + [`KEEP_PAST`] ahead
/// again).
pub const START: f32 = 9.0;
pub const END: f32 = 80.0;
pub const KEEP_FROM: f32 = 3.0;
pub const KEEP_PAST: f32 = 8.0;
/// The way between a light and the one it aims at stays within this
/// distance of the straight line between them.
pub const CORRIDOR: f32 = 1.0;
/// A hop between two lights is at least this long: where the way winds
/// more tightly than that, the light is left out.
pub const MIN_HOP: f32 = 5.0;
/// No light this close before the waypoint.
pub const BEFORE_WAYPOINT: f32 = 4.0;
/// The rays rise this much (radians) above the way's slope, as the game's
/// own rise from a grace.
pub const RISE: f32 = 0.05;
/// The steepest a ray is aimed along a slope.
pub const MAX_SLOPE: f32 = 0.6;
/// At most this many effect instances at once, standing and fading: as
/// many as the game shows at 60 frames a second without a longer frame
/// (measured: none up to 40, 1 % at 50, 7 % at 80).
pub const CAP: usize = 48;
/// At most this many ray effects at one light.
pub const MAX_COPIES: u32 = 8;
/// The rays start this far above the ground.
pub const UP: f32 = 1.2;
/// A light that is no longer wanted fades for this many ticks' worth of
/// frames (its rays are gone within about 5 s), is ended, and given back
/// [`END_FRAMES`] later.
pub const FADE_FRAMES: u64 = 390;
pub const END_FRAMES: u64 = 60;
/// A standing light further than this from where it belongs is moved.
pub const MOVE_M: f32 = 1.0;
pub const MOVE_YAW: f32 = 0.15;

/// How the lights of the way stand: how many, and how each is aimed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Lights per [`STEP`] metres: 1, or 2 (one more halfway).
    pub density: u32,
    /// Ray effects at each light (0: none at all; at most
    /// [`MAX_COPIES`]). The first stands on the way and aims along it.
    pub copies: u32,
    /// The further ones are turned this far (radians) to the right, to the
    /// left, twice as far to the right, ...
    pub fan: f32,
    /// ... stand this far (metres) to that side,
    pub apart: f32,
    /// this much higher each (metres),
    pub stack: f32,
    /// and are tilted this much further up each (radians).
    pub lift: f32,
    /// The rays rise this much (radians) above the way's slope.
    pub rise: f32,
    /// The first ray effect starts this far above the ground.
    pub up: f32,
    /// How many of the lights the subtle look does not have stand: none
    /// at 0, all of them at 1, one after the other in between.
    pub level: f32,
}

impl Look {
    /// Stage 12's look: one ray effect every [`STEP`] metres.
    pub const SUBTLE: Look = Look {
        density: 1,
        copies: 1,
        fan: 0.0,
        apart: 0.0,
        stack: 0.0,
        lift: 0.0,
        rise: RISE,
        up: UP,
        level: 0.0,
    };

    /// The clear look, for daylight: six ray effects on the same line at
    /// each light. They pulse together, so their light adds up to one
    /// bright ray where a single one is lost against a sunlit background
    /// (of all that was tried, the only thing that makes a ray itself
    /// brighter).
    pub const CLEAR: Look = Look {
        copies: 6,
        level: 1.0,
        ..Look::SUBTLE
    };

    /// The look `level` of the way from subtle (0) to clear (1).
    pub fn mix(level: f32) -> Look {
        let level = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if level <= 0.0 {
            return Look::SUBTLE;
        }
        let (a, b) = (Look::SUBTLE, Look::CLEAR);
        let m = |x: f32, y: f32| x + (y - x) * level;
        Look {
            rise: m(a.rise, b.rise),
            up: m(a.up, b.up),
            level,
            ..b
        }
    }

    /// The most ray effects that stand at once with this look on a
    /// straight way (lights kept from [`KEEP_FROM`] to [`END`] +
    /// [`KEEP_PAST`] metres ahead).
    pub fn most(&self) -> usize {
        let step = STEP / self.density.clamp(1, 2) as f32;
        (((END + KEEP_PAST - KEEP_FROM) / step).floor() as usize + 1)
            * self.copies.min(MAX_COPIES) as usize
    }
}

/// When a light the subtle look does not have comes in on the way from
/// subtle to clear: a level from 0.1 to 0.9, its own for every light.
fn comes_in(key: u32) -> f32 {
    let h = key.wrapping_mul(2_654_435_761);
    0.1 + 0.8 * ((h >> 12) & 0xffff) as f32 / 65535.0
}

/// How far the day has come, for the look: 0 at night, 1 by day, rising
/// through dawn and falling through dusk. `hour`: the game's clock, hours
/// with their fraction.
pub fn day_level(hour: f32) -> f32 {
    if !hour.is_finite() {
        return 1.0;
    }
    let h = hour.rem_euclid(24.0);
    let up = ((h - DAWN) / TWILIGHT).clamp(0.0, 1.0);
    let down = ((DUSK + TWILIGHT - h) / TWILIGHT).clamp(0.0, 1.0);
    up.min(down)
}

/// The clear look comes in over the [`TWILIGHT`] hours after [`DAWN`] and
/// goes over those after [`DUSK`] (the game's clock).
pub const DAWN: f32 = 5.5;
pub const DUSK: f32 = 18.0;
pub const TWILIGHT: f32 = 1.0;

/// One light of the way, in the player's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Which light of the way it is, counted from the waypoint; it keeps
    /// its number, and its place, while the player walks towards it.
    pub key: u32,
    /// On the way. The height is the path's when `on_ground`, else the
    /// player's (the DLL looks for the ground there).
    pub at: [f32; 3],
    pub on_ground: bool,
    /// Towards the next light: radians clockwise from north (+z), and
    /// upwards.
    pub yaw: f32,
    pub pitch: f32,
    /// How far above the ground the rays start.
    pub up: f32,
    /// Metres of the way from the player to it, and from it to the light
    /// it aims at.
    pub ahead: f32,
    pub hop: f32,
    /// Near limit for new sources, reduced only for short windows.
    pub spawn_from: f32,
}

/// The way from the player to the waypoint, with heights.
struct Way {
    points: Vec<[f32; 3]>,
    /// Metres along the way (on the ground plane) at each point.
    along: Vec<f32>,
}

fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

impl Way {
    fn new(points: Vec<[f32; 3]>) -> Way {
        let mut along = Vec::with_capacity(points.len());
        let mut s = 0.0;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                s += flat(points[i - 1], *p);
            }
            along.push(s);
        }
        Way { points, along }
    }

    fn len(&self) -> f32 {
        self.along.last().copied().unwrap_or(0.0)
    }

    /// The point `s` metres along.
    fn at(&self, s: f32) -> [f32; 3] {
        let s = s.clamp(0.0, self.len());
        let i = self
            .along
            .partition_point(|a| *a < s)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let l = self.along[i] - self.along[i - 1];
        let t = if l > f32::EPSILON {
            ((s - self.along[i - 1]) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    }

    /// Whether the way from `s` to `e` stays within [`CORRIDOR`] of the
    /// straight line between the two (on the ground plane).
    fn straight(&self, s: f32, e: f32) -> bool {
        let (a, b) = (self.at(s), self.at(e));
        let l = flat(a, b);
        if l <= f32::EPSILON {
            return e - s <= CORRIDOR;
        }
        let d = [(b[0] - a[0]) / l, (b[2] - a[2]) / l];
        let off = |p: [f32; 3]| ((p[0] - a[0]) * d[1] - (p[2] - a[2]) * d[0]).abs();
        // The way's own corners between the two, and every metre.
        let corners = self
            .along
            .iter()
            .zip(&self.points)
            .filter(|(x, _)| **x > s && **x < e)
            .all(|(_, p)| off(*p) <= CORRIDOR);
        let mut x = s + 1.0;
        let mut every = true;
        while every && x < e {
            every = off(self.at(x)) <= CORRIDOR;
            x += 1.0;
        }
        corners && every
    }

    /// The farthest `e` in (`s`, `to`] the way runs straight to from `s`
    /// (at least half a metre on).
    fn reach(&self, s: f32, to: f32) -> f32 {
        let mut e = to;
        while e - s > 0.5 && !self.straight(s, e) {
            e -= 0.5;
        }
        e.max(s + 0.5).min(to)
    }
}

/// The way to the waypoint from `player`: the walking path from the point
/// nearest the player: its points, and whether they carry the path's own
/// heights. `None` when the waypoint is not on the player's map, or there
/// is no walking way to it from here ([`GuideTarget::path_ahead`]):
/// nothing is laid straight.
pub fn way_points(target: &GuideTarget, player: [f32; 3]) -> Option<(Vec<[f32; 3]>, bool)> {
    way_from(target, player).map(|(points, heights, _)| (points, heights))
}

/// [`way_points`], and the index in `path_local` of the first path point
/// on the way.
pub(crate) fn way_from(
    target: &GuideTarget,
    player: [f32; 3],
) -> Option<(Vec<[f32; 3]>, bool, usize)> {
    let (points, heights, from) = approach(target, player)?;
    (!points.is_empty()).then_some((points, heights, from))
}

/// Only the first stretch is clipped to the player's cursor. A landing
/// starts at its own first supported point, even if it doubles back.
pub(crate) struct Stretch {
    pub points: Vec<[f32; 3]>,
    pub offset: f32,
    pub stop: Option<crate::guide::Cue>,
}

/// Two points of a line right over each other are two floors. Less than
/// a stair's height apart they are one: a smoothed piece starts on the
/// sampled ground, up to 25 cm off the graph's point it joins (finding
/// 13: the light ended there without a sign).
fn other_floor(a: [f32; 3], b: [f32; 3]) -> bool {
    flat(a, b) < 0.05 && (a[1] - b[1]).abs() > 0.5
}

/// Keep previews off a different floor directly underfoot or overhead.
/// Use the same four metres of height tolerance as the walking cursor.
/// Check the inside of long segments too, including the return of a bend.
fn stacked(a: [f32; 3], b: [f32; 3], player: [f32; 3]) -> Option<[f32; 3]> {
    let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
    let t = (((player[0] - a[0]) * dx + (player[2] - a[2]) * dz) / (dx * dx + dz * dz).max(1e-6))
        .clamp(0., 1.);
    let p = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
    (flat(player, p) < 2. && (player[1] - p[1]).abs() > 4.).then_some(p)
}

/// A ledge often lands directly under the lip. Resume on that same
/// supported segment where it comes out from under the player.
fn trim_stacked(points: &mut Vec<[f32; 3]>, player: [f32; 3]) -> f32 {
    let hidden = |p| stacked(p, p, player).is_some();
    let mut skipped = 0.;
    let mut first = 0;
    let mut visible = 0.;
    for i in 1..points.len() {
        let (prev, next) = (points[i - 1], points[i]);
        let Some(mut a) = stacked(prev, next, player) else {
            visible += flat(prev, next);
            if visible >= crate::line::MIN_LENGTH {
                break;
            }
            continue;
        };
        // A long way up to the overlap is a stretch of its own.
        if !hidden(prev) && visible + (flat(prev, a) - 2.).max(0.) >= crate::line::MIN_LENGTH {
            break;
        }
        // The approach to an overlap can itself be too short to light.
        // In that case start beyond it, including on a long single edge.
        skipped += visible;
        visible = 0.;
        first = i;
        if hidden(next) {
            skipped += flat(prev, next);
            continue;
        }
        let mut b = next;
        for _ in 0..12 {
            let mid = std::array::from_fn(|i| (a[i] + b[i]) * 0.5);
            if hidden(mid) {
                a = mid;
            } else {
                b = mid;
            }
        }
        first -= 1;
        skipped += flat(prev, b);
        points[first] = b;
        visible = flat(b, next);
        if visible >= crate::line::MIN_LENGTH {
            break;
        }
    }
    points.drain(..first);
    skipped
}

pub(crate) fn stretches(
    target: &GuideTarget,
    player: [f32; 3],
    reach: f32,
) -> Option<(impl Iterator<Item = Stretch>, bool, usize)> {
    let (points, heights, from) = approach(target, player)?;
    let length = |ps: &[[f32; 3]]| ps.windows(2).map(|w| flat(w[0], w[1])).sum::<f32>();
    let mut end = *points.last()?;
    let mut distance = if heights
        && !target.lift_exit
        && !target.landings.is_empty()
        && Some(&end) == target.path_local.last()
    {
        length(&points)
    } else {
        reach
    };
    let first = Stretch {
        points,
        offset: 0.,
        stop: target.stop,
    };
    let following = target.landings.iter().map_while(move |landing| {
        if distance >= reach {
            return None;
        }
        let start = *landing.points.first()?;
        // The gap spends range but is never a segment of either walk.
        let mut offset = distance + flat(end, start).hypot(end[1] - start[1]);
        if offset >= reach {
            return None;
        }
        let mut points = landing.points.clone();
        distance = offset + length(&points);
        end = *points.last()?;
        offset += trim_stacked(&mut points, player);
        if offset >= reach {
            return None;
        }
        if let Some(i) = points.windows(2).position(|w| other_floor(w[0], w[1])) {
            points.truncate(i + 1);
            distance = reach;
        }
        Some(Stretch {
            points,
            offset,
            stop: landing.stop,
        })
    });
    Some((std::iter::once(first).chain(following), heights, from))
}

pub(crate) fn approach(
    target: &GuideTarget,
    player: [f32; 3],
) -> Option<(Vec<[f32; 3]>, bool, usize)> {
    let goal = target.local.filter(|_| target.on_player_map)?;
    if target.path_heights {
        // Lay light on the polyline, never on a chord from the player.
        let path = &target.path_local;
        if target.lift_exit {
            // The guide already checked the player's position on the
            // platform. Start at the landing, never at the player's feet.
            return (path.len() >= 2).then(|| (path.clone(), true, 0));
        }
        let map = |p: [f32; 3]| [p[0], p[2], p[1]];
        let points: Vec<_> = path.iter().copied().map(map).collect();
        let mut first = 0;
        let mut last = points.len();
        if let Some(c) = target.path_corner.filter(|&i| i + 1 < path.len()) {
            let xy: Vec<_> = points.iter().map(|p| [p[0], p[1]]).collect();
            let here = [player[0], player[2]];
            if (target.corner_passed || crate::navigate::corner_passed(&xy, c, here))
                && !crate::navigate::corner_short_of(&xy, c, here)
            {
                first = c;
            } else {
                last = c + 1;
            }
        }
        let (i, q, error) = crate::navigate::cursor(&points[first..last], map(player), true)?;
        // A jump on the steed goes higher than a floor's tolerance: the
        // light below stays (finding 13).
        if error > crate::guide::WALK_OFF_M || !(-4. ..=8.).contains(&(player[1] - q[2])) {
            return None;
        }
        let from = first + i + 1;
        let mut run = vec![map(q)];
        run.extend_from_slice(&path[from..]);
        if let Some(i) = run.windows(2).position(|w| other_floor(w[0], w[1])) {
            run.truncate(i + 1);
        }
        return Some((run, true, from));
    }
    let mut points = vec![player];
    let flat_path: Vec<[f32; 2]> = target.path_local.iter().map(|p| [p[0], p[2]]).collect();
    let from = target.path_ahead(&flat_path, [player[0], player[2]], [goal[0], goal[2]])?;
    for p in &target.path_local[from..] {
        points.push([p[0], player[1], p[2]]);
    }
    let there = flat_path.last() == Some(&[goal[0], goal[2]]) && from < flat_path.len();
    if !target.path_ends_short && target.stop.is_none() && !there {
        points.push([goal[0], player[1], goal[2]]);
    }
    Some((points, false, from))
}

fn way_to(target: &GuideTarget, player: [f32; 3]) -> Option<(Way, bool)> {
    way_points(target, player).map(|(points, heights)| (Way::new(points), heights))
}

/// Where the rays belong on the way to `target` for a player at `player`
/// (frame position): every light from [`KEEP_FROM`] to [`END`] +
/// [`KEEP_PAST`] metres ahead, nearest first. Empty when the guide is off
/// or the waypoint is not on the player's map. (Whether the style has the
/// grace light at all is the caller's question:
/// [`crate::guide::GuideStyle::shows`].) `look`: how many ray effects
/// stand at each place and how they are aimed.
pub fn lights(
    target: &GuideTarget,
    player: [f32; 3],
    settings: &GuideSettings,
    look: &Look,
) -> Vec<Light> {
    let mut out = Vec::new();
    let copies = look.copies.min(MAX_COPIES);
    if !settings.enabled || copies == 0 {
        return out;
    }
    let range = settings.ahead(END + KEEP_PAST);
    let Some((walks, on_ground, _)) = stretches(target, player, range) else {
        return out;
    };
    for (i, walk) in walks.enumerate() {
        let offset = walk.offset;
        let way = Way::new(walk.points);
        let length = way.len();
        // A stock ray flies on after emission. Leave room for it to stop.
        let last = length
            - if walk.stop.is_some() || target.path_ends_short {
                STEP + 1.
            } else {
                BEFORE_WAYPOINT
            };
        // Hop k runs from k steps before the waypoint to k - 1 steps before.
        // A hop counts from its start: once the player is nearly there, its
        // lights (the one at its start and those at its bends) go together,
        // so none of them ever depends on where the player stands.
        let density = look.density.clamp(1, 2);
        // Even the 5 m window needs an eligible source at night.
        let spawn_from = (range - STEP).clamp(KEEP_FROM, START);
        let step = (STEP / density as f32).min(range - spawn_from);
        let first = ((length + offset - range) / step).ceil().max(1.0) as i64;
        let mut k = ((length - (KEEP_FROM - offset).max(0.)) / step).floor() as i64;
        while k >= first {
            // Numbered in half steps whatever the density, so a light keeps
            // its number when the look changes.
            let half = k as u32 * (2 / density);
            let (from, to) = (length - k as f32 * step, length - (k - 1) as f32 * step);
            k -= 1;
            // The hop's lights: at its start, and at each bend in it.
            let mut s = from;
            let mut part = 0;
            while s < to - 0.25 && part < 8 {
                let e = way.reach(s, to);
                let (a, b) = (way.at(s), way.at(e));
                let hop = e - s;
                let wanted = s + offset <= range
                    && s <= last
                    && (hop >= MIN_HOP.min(step) || e >= length - 0.25);
                if wanted {
                    let run = flat(a, b).max(0.01);
                    let yaw = (b[0] - a[0]).atan2(b[2] - a[2]);
                    let slope = ((b[1] - a[1]) / run).atan().clamp(-MAX_SLOPE, MAX_SLOPE);
                    for c in 0..copies {
                        let key = ((half * 8 + part) << 3) | c;
                        // Each landing has its own last hop. Never move a
                        // source across the gap to reuse its number.
                        let key = key | ((i as u32) << 24);
                        // What the subtle look has is always there.
                        let further = c > 0 || half % 2 == 1;
                        if further && look.level < comes_in(key) {
                            continue;
                        }
                        // To the right, to the left, further right, ...
                        let side = c.div_ceil(2) as f32 * if c % 2 == 1 { 1.0 } else { -1.0 };
                        let (sy, cy) = yaw.sin_cos();
                        out.push(Light {
                            key,
                            at: [
                                a[0] + cy * side * look.apart,
                                a[1],
                                a[2] - sy * side * look.apart,
                            ],
                            on_ground,
                            yaw: yaw + side * look.fan,
                            pitch: slope + look.rise + c as f32 * look.lift,
                            up: look.up + c as f32 * look.stack,
                            ahead: s + offset,
                            hop,
                            spawn_from,
                        });
                    }
                }
                s = e;
                part += 1;
            }
        }
        out.sort_by(|a, b| a.ahead.total_cmp(&b.ahead));
    }
    out
}

/// Set the sources before the trail compares them with its standing lights.
/// The clear look stacks six copies. Count a shared origin just once.
pub fn settle(lights: &mut Vec<Light>, sample: impl Fn(&Light) -> Option<crate::line::Column>) {
    let same = |a: &Light, b: &Light| a.at == b.at && a.ahead == b.ahead;
    for group in lights.chunk_by_mut(same) {
        // The next source may already be on the other side of a crest.
        let support = sample(&group[0]);
        for l in group {
            if let Some(column) = support
                && let Some(y) = column.raw(l.up)
            {
                l.at[1] = column.floor;
                l.up = y - column.floor;
            } else {
                l.up = 0.0;
            }
        }
    }
    lights.retain(|l| l.up > 0.);
}

/// What the DLL does with one effect instance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Make an instance for `slot` at the light.
    Spawn { slot: u32, light: Light },
    /// Place the slot's instance again. `ground` distinguishes a change
    /// in the source placement from a shift of the game's origin.
    Move {
        slot: u32,
        light: Light,
        ground: bool,
    },
    /// Ask the slot's instance to fade out.
    Fade { slot: u32 },
    /// End it (its rays are gone by now).
    End { slot: u32 },
    /// Give it back.
    Release { slot: u32 },
}

#[derive(Clone, Debug, PartialEq)]
struct Standing {
    slot: u32,
    light: Light,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Fading {
    slot: u32,
    end_at: u64,
    release_at: u64,
    ended: bool,
}

/// The effect instances of the grace light: which stand where, and which
/// are on their way out. The DLL holds the instances by `slot`.
#[derive(Debug, Default)]
pub struct Trail {
    standing: Vec<Standing>,
    fading: Vec<Fading>,
    /// The route and waypoint the standing lights lead to, and the frame
    /// their places are in.
    leads_to: Option<(String, u32)>,
    frame: String,
    next_slot: u32,
}

impl Trail {
    /// (standing, fading)
    pub fn count(&self) -> (usize, usize) {
        (self.standing.len(), self.fading.len())
    }

    /// Every slot that holds an instance.
    pub fn slots(&self) -> Vec<u32> {
        self.standing
            .iter()
            .map(|s| s.slot)
            .chain(self.fading.iter().map(|f| f.slot))
            .collect()
    }

    /// One tick at frame `now`: `lights` as [`lights`] gave them for the
    /// target `leads_to` (route, waypoint) in the frame `frame`; none to
    /// show nothing. `origin_moved`: the game moved its physics origin,
    /// so every instance must be placed again.
    pub fn step(
        &mut self,
        now: u64,
        leads_to: Option<(&str, u32)>,
        frame: &str,
        lights: &[Light],
        origin_moved: bool,
    ) -> Vec<Act> {
        let mut acts = Vec::new();
        // Those on their way out: ended once faded, then given back.
        for f in &mut self.fading {
            if !f.ended && now >= f.end_at {
                f.ended = true;
                acts.push(Act::End { slot: f.slot });
            }
        }
        self.fading.retain(|f| {
            let done = now >= f.release_at;
            if done {
                acts.push(Act::Release { slot: f.slot });
            }
            !done
        });
        let same_way =
            leads_to.is_some() && self.leads_to.as_ref().map(|(r, w)| (r.as_str(), *w)) == leads_to;
        // Another frame: the same places have other coordinates.
        let reframed = self.frame != frame;
        self.leads_to = leads_to.map(|(r, w)| (r.to_string(), w));
        self.frame = frame.to_string();
        // Standing lights: kept where they are, moved, or faded out.
        for mut st in std::mem::take(&mut self.standing) {
            let wanted = lights.iter().find(|l| l.key == st.light.key);
            match wanted.filter(|_| same_way) {
                Some(l) => {
                    let far = flat(st.light.at, l.at) > MOVE_M
                        || (st.light.at[1] + st.light.up) != (l.at[1] + l.up)
                        || angle(st.light.yaw - l.yaw).abs() > MOVE_YAW
                        || (st.light.pitch - l.pitch).abs() > MOVE_YAW;
                    if far || reframed {
                        st.light = *l;
                        acts.push(Act::Move {
                            slot: st.slot,
                            light: *l,
                            ground: true,
                        });
                    } else if origin_moved {
                        acts.push(Act::Move {
                            slot: st.slot,
                            light: st.light,
                            ground: false,
                        });
                    }
                    self.standing.push(st);
                }
                None => {
                    acts.push(Act::Fade { slot: st.slot });
                    self.fading.push(Fading {
                        slot: st.slot,
                        end_at: now + FADE_FRAMES,
                        release_at: now + FADE_FRAMES + END_FRAMES,
                        ended: false,
                    });
                }
            }
        }
        // New lights, nearest first, as far as the cap allows.
        for l in lights {
            if !(l.spawn_from..=END).contains(&l.ahead)
                || self.standing.iter().any(|s| s.light.key == l.key)
            {
                continue;
            }
            if self.standing.len() + self.fading.len() >= CAP {
                // No room: the light that has faded longest goes now (its
                // rays are behind the player, or of the leg before).
                let Some(oldest) = (0..self.fading.len()).min_by_key(|i| self.fading[*i].end_at)
                else {
                    break;
                };
                acts.push(Act::Release {
                    slot: self.fading.remove(oldest).slot,
                });
            }
            let slot = self.next_slot;
            self.next_slot = self.next_slot.wrapping_add(1);
            self.standing.push(Standing { slot, light: *l });
            acts.push(Act::Spawn { slot, light: *l });
        }
        acts
    }

    /// The game made no instance for `slot`: it is tried again later.
    pub fn not_made(&mut self, slot: u32) {
        self.standing.retain(|s| s.slot != slot);
    }

    /// Everything goes at once (a loading screen, a warp, a death, a
    /// menu, an error): every slot is given back now.
    pub fn clear(&mut self) -> Vec<Act> {
        let acts = self
            .slots()
            .into_iter()
            .map(|slot| Act::Release { slot })
            .collect();
        self.standing.clear();
        self.fading.clear();
        self.leads_to = None;
        acts
    }
}

/// An angle difference brought into -pi..pi.
fn angle(a: f32) -> f32 {
    let two_pi = std::f32::consts::TAU;
    (a + std::f32::consts::PI).rem_euclid(two_pi) - std::f32::consts::PI
}

/// The point `ahead` metres along the way to `target` from `player`, and
/// the way's direction there (radians clockwise from north): where a walk
/// along the guide goes next (test runs). `None` at the waypoint or when
/// it is not on the player's map.
pub fn along(target: &GuideTarget, player: [f32; 3], ahead: f32) -> Option<([f32; 3], f32, f32)> {
    let (way, _) = way_to(target, player)?;
    let length = way.len();
    if length < 0.5 {
        return None;
    }
    let s = ahead.min(length);
    let (a, b) = (way.at(s), way.at((s + 2.0).min(length)));
    let back = way.at((s - 2.0).max(0.0));
    let (dx, dz) = if flat(a, b) > 0.1 {
        (b[0] - a[0], b[2] - a[2])
    } else {
        (a[0] - back[0], a[2] - back[2])
    };
    Some((a, dx.atan2(dz), length))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::tests::on_map_target;
    use std::f32::consts::FRAC_PI_2;

    fn on() -> GuideSettings {
        GuideSettings::default()
    }

    /// The acts of one kind, as slots.
    fn slots(acts: &[Act], pick: impl Fn(&Act) -> Option<u32>) -> Vec<u32> {
        acts.iter().filter_map(pick).collect()
    }
    fn spawned(acts: &[Act]) -> Vec<u32> {
        slots(acts, |a| match a {
            Act::Spawn { slot, .. } => Some(*slot),
            _ => None,
        })
    }
    fn faded(acts: &[Act]) -> Vec<u32> {
        slots(acts, |a| match a {
            Act::Fade { slot } => Some(*slot),
            _ => None,
        })
    }

    /// Finding 13: a smoothed piece starts up to 25 cm off the graph's
    /// point it joins. That is no other floor, and a jump keeps the light.
    #[test]
    fn a_seam_in_the_height_or_a_jump_does_not_end_the_light() {
        let path = vec![
            [0., 10., 0.],
            [0., 10., 20.],
            [0., 9.8, 20.],
            [0., 10., 40.],
        ];
        let mut t = on_map_target([0., 10., 40.], path);
        t.path_heights = true;
        let len = |t: &GuideTarget, player| {
            approach(t, player).map(|(p, ..)| p.windows(2).map(|w| flat(w[0], w[1])).sum::<f32>())
        };
        assert_eq!(len(&t, [0., 10., 5.]), Some(35.));
        assert_eq!(len(&t, [0., 17., 5.]), Some(35.));
        // Far over it, or under it: another floor.
        assert_eq!(len(&t, [0., 19., 5.]), None);
        assert_eq!(len(&t, [0., 5., 5.]), None);
        t.path_local[2][1] = 7.;
        t.path_local[3][1] = 7.;
        assert_eq!(len(&t, [0., 10., 5.]), Some(15.));
    }

    #[test]
    fn lights_stand_every_step_and_aim_at_the_next() {
        // 200 m north, straight, no path.
        let t = on_map_target([0.0, 5.0, 200.0], Vec::new());
        let l = lights(&t, [0.0, 5.0, 0.0], &on(), &Look::SUBTLE);
        // From 4 m ahead (200 - 14 * 14) every 14 m up to 88 m ahead.
        assert_eq!(l.len(), 7, "{l:?}");
        for (i, x) in l.iter().enumerate() {
            assert!((x.ahead - (4.0 + STEP * i as f32)).abs() < 1e-3, "{x:?}");
            assert!((x.at[2] - x.ahead).abs() < 1e-3 && x.at[0].abs() < 1e-4);
            assert!(x.yaw.abs() < 1e-4 && (x.hop - STEP).abs() < 1e-3);
            assert!((x.pitch - RISE).abs() < 1e-4 && !x.on_ground);
            assert_eq!(x.at[1], 5.0, "at the player's height without a path");
        }
        // Counted from the waypoint: the nearest has the highest number.
        assert!(l.windows(2).all(|w| w[0].key == w[1].key + 128));
        assert_eq!(l[0].key, 14 * 128);
        // Walking on, a light keeps its number and its place.
        let m = lights(&t, [0.0, 5.0, 6.0], &on(), &Look::SUBTLE);
        for x in &m {
            let before = l.iter().find(|y| y.key == x.key);
            assert!(before.is_none_or(|y| flat(y.at, x.at) < 1e-3), "{x:?}");
        }
        assert!(
            m.iter().all(|x| x.key != l[0].key),
            "the passed one is gone"
        );
        // The guide off, or the waypoint on another map: none.
        let off = GuideSettings {
            enabled: false,
            ..on()
        };
        assert!(lights(&t, [0.0; 3], &off, &Look::SUBTLE).is_empty());
        let mut away = t.clone();
        away.on_player_map = false;
        assert!(lights(&away, [0.0; 3], &on(), &Look::SUBTLE).is_empty());
    }

    #[test]
    fn the_rays_end_at_the_waypoint() {
        // 30 m to go: lights 28 and 14 m before it, none beside it.
        let t = on_map_target([0.0, 0.0, 30.0], Vec::new());
        let l = lights(&t, [0.0; 3], &on(), &Look::SUBTLE);
        assert_eq!(l.len(), 1, "{l:?}");
        assert!((l[0].ahead - 16.0).abs() < 1e-3 && (l[0].hop - STEP).abs() < 1e-3);
        // Nearly there: nothing left to show.
        let t = on_map_target([0.0, 0.0, 6.0], Vec::new());
        assert!(lights(&t, [0.0; 3], &on(), &Look::SUBTLE).is_empty());
    }

    #[test]
    fn a_bend_gets_a_light_of_its_own() {
        // North 30 m, then east 40 m: the waypoint 40 m east of the bend.
        let path = vec![[0.0, 0.0, 0.0], [0.0, 0.0, 30.0], [40.0, 0.0, 30.0]];
        let t = on_map_target([40.0, 0.0, 30.0], path);
        let l = lights(&t, [0.0; 3], &on(), &Look::SUBTLE);
        // Before the bend every ray goes north and ends at the bend at the
        // latest; after it every ray goes east. None cuts the corner.
        let mut at_bend = 0;
        for x in &l {
            let north = x.yaw.abs() < 1e-3;
            let east = (x.yaw - FRAC_PI_2).abs() < 1e-3;
            assert!(north || east, "{x:?}");
            if north {
                assert!(
                    x.at[0].abs() < 1e-3 && x.at[2] + x.hop <= 30.0 + 1e-3,
                    "{x:?}"
                );
            } else {
                assert!((x.at[2] - 30.0).abs() < 1e-3, "{x:?}");
                at_bend += (x.at[0].abs() < 1.5) as usize;
            }
        }
        assert_eq!(
            at_bend, 1,
            "one light at the bend, aimed along the new leg: {l:?}"
        );
        assert!(l.iter().any(|x| x.yaw.abs() < 1e-3));
        // A gentle bend within the corridor needs none: 60 m with a
        // sideways step of half a metre.
        let path = vec![[0.0, 0.0, 0.0], [0.5, 0.0, 30.0], [0.0, 0.0, 60.0]];
        let t = on_map_target([0.0, 0.0, 60.0], path);
        let l = lights(&t, [0.0; 3], &on(), &Look::SUBTLE);
        assert!(l.iter().all(|x| x.key % 128 == 0), "{l:?}");
    }

    #[test]
    fn a_winding_stretch_is_left_dark() {
        // A zigzag of 3 m legs, then 40 m straight to the waypoint.
        let mut path = vec![[0.0, 0.0, 0.0]];
        for i in 1..=10 {
            path.push([if i % 2 == 1 { 3.0 } else { 0.0 }, 0.0, 2.0 * i as f32]);
        }
        path.push([0.0, 0.0, 60.0]);
        let t = on_map_target([0.0, 0.0, 60.0], path);
        let l = lights(&t, [0.0; 3], &on(), &Look::SUBTLE);
        assert!(!l.is_empty());
        // Every light has room for its ray.
        for x in &l {
            assert!(x.hop >= MIN_HOP, "{x:?}");
        }
        // And the straight part has its lights.
        assert!(l.iter().filter(|x| x.at[2] >= 20.0).count() >= 2, "{l:?}");
    }

    #[test]
    fn lights_stand_on_the_paths_ground_and_follow_its_slope() {
        // 100 m north, rising 20 m over the second half.
        let path = vec![[0.0, 10.0, 0.0], [0.0, 10.0, 50.0], [0.0, 30.0, 100.0]];
        let mut t = on_map_target([0.0, 10.0, 100.0], path);
        t.path_heights = true;
        let l = lights(&t, [0.0, 10.0, 0.0], &on(), &Look::SUBTLE);
        let flat_one = l.iter().find(|x| x.at[2] < 30.0).unwrap();
        assert!(flat_one.on_ground && (flat_one.at[1] - 10.0).abs() < 1e-3);
        assert!((flat_one.pitch - RISE).abs() < 1e-3);
        let up = l.iter().find(|x| x.at[2] > 55.0).unwrap();
        assert!(up.at[1] > 12.0, "{up:?}");
        assert!((up.pitch - ((0.4f32).atan() + RISE)).abs() < 1e-3, "{up:?}");
    }

    /// One tick for a player `z` metres along a straight way of `length`.
    fn tick(trail: &mut Trail, now: u64, z: f32, length: f32, waypoint: u32) -> Vec<Act> {
        let t = on_map_target([0.0, 0.0, length], Vec::new());
        let l = lights(&t, [0.0, 0.0, z], &on(), &Look::SUBTLE);
        trail.step(now, Some(("r", waypoint)), "m60_42_36_00", &l, false)
    }

    #[test]
    fn instances_are_reused_while_the_player_walks() {
        let mut trail = Trail::default();
        let acts = tick(&mut trail, 0, 0.0, 300.0, 1);
        // Lights 20, 34, 48, 62 and 76 m ahead (300 = 21 * 14 + 6); the
        // ones 6 m and 90 m ahead are not made (too near, too far).
        assert_eq!(spawned(&acts), vec![0, 1, 2, 3, 4], "{acts:?}");
        assert_eq!(acts.len(), 5);
        // Standing still: nothing to do, however often it is asked.
        for now in 1..50 {
            assert!(tick(&mut trail, now, 0.0, 300.0, 1).is_empty());
        }
        // A step of 5 m: no light made, moved or faded.
        assert!(tick(&mut trail, 60, 5.0, 300.0, 1).is_empty());
        assert_eq!(trail.count(), (5, 0));
        // 12 m on: the light at 90 m is now 78 m ahead and is made; the
        // others are the same instances, untouched.
        let acts = tick(&mut trail, 120, 12.0, 300.0, 1);
        assert_eq!(acts.len(), 1, "{acts:?}");
        assert_eq!(spawned(&acts), vec![5]);
        assert_eq!(trail.count(), (6, 0));
    }

    #[test]
    fn passed_lights_fade_are_ended_and_given_back() {
        let mut trail = Trail::default();
        tick(&mut trail, 0, 0.0, 300.0, 1);
        // The first light (20 m along) is passed once it is less than
        // 3 m ahead.
        assert!(faded(&tick(&mut trail, 10, 16.0, 300.0, 1)).is_empty());
        let acts = tick(&mut trail, 20, 18.0, 300.0, 1);
        assert_eq!(faded(&acts), vec![0], "{acts:?}");
        assert_eq!(trail.count(), (5, 1));
        // It fades, is ended, then given back; nothing twice.
        assert!(tick(&mut trail, 20 + FADE_FRAMES - 1, 18.0, 300.0, 1).is_empty());
        let acts = tick(&mut trail, 20 + FADE_FRAMES, 18.0, 300.0, 1);
        assert_eq!(acts, vec![Act::End { slot: 0 }]);
        assert!(tick(&mut trail, 25 + FADE_FRAMES, 18.0, 300.0, 1).is_empty());
        let acts = tick(&mut trail, 20 + FADE_FRAMES + END_FRAMES, 18.0, 300.0, 1);
        assert_eq!(acts, vec![Act::Release { slot: 0 }]);
        assert_eq!(trail.count(), (5, 0));
        assert!(!trail.slots().contains(&0));
    }

    #[test]
    fn the_waypoint_reached_fades_the_leg_and_the_next_one_begins() {
        let mut trail = Trail::default();
        tick(&mut trail, 0, 0.0, 60.0, 1);
        let (standing, _) = trail.count();
        assert!(standing >= 3);
        // Reached: the route's next waypoint, 200 m on.
        let acts = tick(&mut trail, 30, 58.0, 258.0, 2);
        assert_eq!(faded(&acts).len(), standing, "{acts:?}");
        let fresh = spawned(&acts);
        assert!(fresh.len() >= 4, "{acts:?}");
        assert!(fresh.iter().all(|s| *s >= standing as u32));
        assert_eq!(trail.count(), (fresh.len(), standing));
        // The route switched off: the rest fades too, and in the end
        // nothing is left.
        let acts = trail.step(40, None, "m60_42_36_00", &[], false);
        assert_eq!(faded(&acts).len(), fresh.len());
        assert_eq!(trail.count().0, 0);
        let acts = trail.step(40 + FADE_FRAMES + END_FRAMES, None, "", &[], false);
        assert_eq!(
            acts.iter()
                .filter(|a| matches!(a, Act::Release { .. }))
                .count(),
            standing + fresh.len()
        );
        assert_eq!(trail.count(), (0, 0));
        assert!(trail.slots().is_empty());
    }

    #[test]
    fn ray_sources_stay_at_the_selected_height_on_a_crest_and_in_a_dip() {
        let t = on_map_target([0., 0., 100.], Vec::new());
        let look = Look {
            up: 1.2,
            ..Look::CLEAR
        };
        let mut sources = lights(&t, [0.; 3], &on(), &look);
        let i = std::cell::Cell::new(0);
        settle(&mut sources, |_| {
            let floor = [0., 4., 0., -4.][i.get() % 4];
            i.set(i.get() + 1);
            crate::line::Column::new(floor, None)
        });
        assert!(i.get() >= 5);
        assert!(sources.iter().all(|l| (l.up - 1.2).abs() < 0.001));
    }

    #[test]
    fn ray_copies_share_headroom_and_a_small_height_change_moves_the_source() {
        let t = on_map_target([0., 0., 100.], Vec::new());
        let mut trail = Trail::default();
        let mut sources = lights(&t, [0.; 3], &on(), &Look::CLEAR);
        let calls = std::cell::Cell::new(0);
        settle(&mut sources, |_| {
            calls.set(calls.get() + 1);
            crate::line::Column::new(1., Some(1.72))
        });
        assert_eq!(sources.len(), calls.get() * Look::CLEAR.copies as usize);
        assert!(sources.iter().all(|l| (l.up - 0.6).abs() < 0.001));
        let count = trail.step(0, Some(("r", 1)), "a", &sources, false).len();
        assert!(count > 0);
        let mut lower = lights(
            &t,
            [0.; 3],
            &on(),
            &Look {
                up: 0.5,
                ..Look::CLEAR
            },
        );
        settle(&mut lower, |_| crate::line::Column::new(1., Some(1.72)));
        let acts = trail.step(10, Some(("r", 1)), "a", &lower, false);
        assert_eq!(acts.len(), count);
        assert!(
            acts.iter()
                .all(|a| matches!(a, Act::Move { light, .. } if light.up == 0.5))
        );
    }

    #[test]
    fn lights_are_moved_not_remade_when_the_frame_or_the_origin_changes() {
        let mut trail = Trail::default();
        let t = on_map_target([0.0, 0.0, 100.0], Vec::new());
        let l = lights(&t, [0.0; 3], &on(), &Look::SUBTLE);
        let made = spawned(&trail.step(0, Some(("r", 1)), "a", &l, false)).len();
        assert!(made >= 5);
        // The game moved its origin: every instance is placed again, at
        // its old height.
        let acts = trail.step(6, Some(("r", 1)), "a", &l, true);
        assert_eq!(acts.len(), made);
        assert!(
            acts.iter()
                .all(|a| matches!(a, Act::Move { ground: false, .. }))
        );
        // The player crossed into the next block: the same places, in the
        // new frame's coordinates (here 256 m less to the north).
        let t2 = on_map_target([0.0, 0.0, -156.0], Vec::new());
        let l2 = lights(&t2, [0.0, 0.0, -256.0], &on(), &Look::SUBTLE);
        let acts = trail.step(12, Some(("r", 1)), "b", &l2, false);
        assert_eq!(acts.len(), made, "{acts:?}");
        for a in &acts {
            let Act::Move {
                light,
                ground: true,
                ..
            } = a
            else {
                panic!("{a:?}");
            };
            assert!(light.at[2] < -150.0);
        }
        assert_eq!(trail.count(), (made, 0));
        // A path found anew that shifts a light sideways moves it.
        let mut l3 = l2.clone();
        l3[0].at[0] += 2.0;
        let acts = trail.step(18, Some(("r", 1)), "b", &l3, false);
        assert_eq!(acts.len(), 1);
        assert!(matches!(acts[0], Act::Move { ground: true, .. }));
    }

    #[test]
    fn never_more_than_the_cap_and_clear_gives_everything_back() {
        let mut trail = Trail::default();
        // Waypoint after waypoint, faster than the lights fade.
        let mut most = 0;
        for i in 0..24u32 {
            tick(&mut trail, i as u64 * 10, 0.0, 300.0, i);
            let (standing, fading) = trail.count();
            most = most.max(standing + fading);
            assert!(standing + fading <= CAP, "{standing} + {fading}");
        }
        assert_eq!(most, CAP);
        let held = trail.slots();
        assert_eq!(held.len(), CAP);
        let acts = trail.clear();
        let mut released = slots(&acts, |a| match a {
            Act::Release { slot } => Some(*slot),
            _ => None,
        });
        released.sort();
        let mut held = held;
        held.sort();
        assert_eq!(released, held);
        assert_eq!(trail.count(), (0, 0));
        // A light the game made no instance for is not counted as held.
        let acts = tick(&mut trail, 500, 0.0, 300.0, 1);
        let first = spawned(&acts)[0];
        trail.not_made(first);
        assert!(!trail.slots().contains(&first));
        assert!(spawned(&tick(&mut trail, 506, 0.0, 300.0, 1)).len() == 1);
    }

    /// The lights of a straight way of 200 m north with `look`.
    fn straight(look: &Look) -> Vec<Light> {
        let t = on_map_target([0.0, 5.0, 200.0], Vec::new());
        lights(&t, [0.0, 5.0, 0.0], &on(), look)
    }

    #[test]
    fn the_clear_look_adds_lights_to_the_subtle_ones() {
        let subtle = straight(&Look::SUBTLE);
        let clear = straight(&Look::CLEAR);
        let c = Look::CLEAR;
        assert!(c.copies >= 1 && c.copies <= MAX_COPIES && (1..=2).contains(&c.density));
        // Every place of the subtle look has a light in the clear one,
        // with the same number, on the way and aimed along it.
        for l in &subtle {
            let same = clear.iter().find(|x| x.key == l.key).expect("kept");
            assert!(flat(same.at, l.at) < 1e-3 && (same.yaw - l.yaw).abs() < 1e-4);
            assert_eq!(l.key & 7, 0);
        }
        // Places: every STEP / density metres; `copies` ray effects each.
        let places: Vec<f32> = {
            let mut p: Vec<f32> = clear.iter().map(|x| x.ahead).collect();
            p.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
            p
        };
        assert_eq!(places.len() * c.copies as usize, clear.len(), "{clear:?}");
        assert_eq!(
            places.len(),
            (subtle.len() - 1) * c.density as usize + 1,
            "{places:?}"
        );
        for w in places.windows(2) {
            assert!((w[1] - w[0] - STEP / c.density as f32).abs() < 1e-3);
        }
        // The further ray effects of a place: beside the first, turned
        // outwards, higher and steeper by the look's amounts.
        for at in &places {
            let here: Vec<&Light> = clear
                .iter()
                .filter(|x| (x.ahead - at).abs() < 1e-3)
                .collect();
            assert_eq!(here[0].key & 7, 0);
            assert!(here[0].at[0].abs() < 1e-4 && here[0].yaw.abs() < 1e-4);
            assert!((here[0].pitch - c.rise).abs() < 1e-4 && (here[0].up - c.up).abs() < 1e-4);
            for (i, x) in here.iter().enumerate().skip(1) {
                assert_eq!(x.key, here[0].key + i as u32);
                let side = i.div_ceil(2) as f32 * if i % 2 == 1 { 1.0 } else { -1.0 };
                assert!((x.at[0] - side * c.apart).abs() < 1e-3, "{x:?}");
                assert!((x.at[2] - here[0].at[2]).abs() < 1e-3, "{x:?}");
                assert!((x.yaw - side * c.fan).abs() < 1e-4, "{x:?}");
                assert!((x.pitch - c.rise - i as f32 * c.lift).abs() < 1e-4);
                assert!((x.up - c.up - i as f32 * c.stack).abs() < 1e-4);
            }
        }
        // Never more than the cap.
        assert!(clear.len() <= c.most() && c.most() <= CAP, "{}", c.most());
        assert_eq!(Look::SUBTLE.most(), 7);
        // A look without ray effects shows nothing.
        let none = Look {
            copies: 0,
            ..Look::CLEAR
        };
        assert!(straight(&none).is_empty());
    }

    #[test]
    fn between_subtle_and_clear_the_lights_come_one_after_the_other() {
        // The ends are the two looks themselves.
        assert_eq!(Look::mix(0.0), Look::SUBTLE);
        assert_eq!(Look::mix(-1.0), Look::SUBTLE);
        assert_eq!(Look::mix(f32::NAN), Look::SUBTLE);
        assert_eq!(Look::mix(1.0), Look::CLEAR);
        assert_eq!(Look::mix(7.0), Look::CLEAR);
        let subtle = straight(&Look::SUBTLE);
        let clear = straight(&Look::CLEAR);
        let further = clear.len() - subtle.len();
        let mut before: Vec<u32> = subtle.iter().map(|l| l.key).collect();
        let mut biggest = 0;
        for i in 1..=100 {
            let now: Vec<u32> = straight(&Look::mix(i as f32 / 100.0))
                .iter()
                .map(|l| l.key)
                .collect();
            // A light that stands stays (the subtle ones always), and
            // only a few come at once.
            assert!(before.iter().all(|k| now.contains(k)), "level {i}");
            biggest = biggest.max(now.len() - before.len());
            before = now;
        }
        assert_eq!(before.len(), clear.len());
        if further > 0 {
            assert!(biggest <= 2 + further / 8, "{biggest} of {further}");
        }
        // Half way, about half of the further ones stand.
        let half = straight(&Look::mix(0.5)).len() - subtle.len();
        assert!(
            half * 4 >= further && half * 4 <= further * 3,
            "{half} of {further}"
        );
    }

    #[test]
    fn day_turning_to_night_fades_the_further_lights_and_leaves_the_rest() {
        let mut trail = Trail::default();
        let t = on_map_target([0.0, 0.0, 300.0], Vec::new());
        let at = |level: f32| lights(&t, [0.0; 3], &on(), &Look::mix(level));
        let made = spawned(&trail.step(0, Some(("r", 1)), "a", &at(1.0), false)).len();
        assert_eq!(trail.count(), (made, 0));
        assert!(made <= CAP);
        // Dusk, step by step: each tick fades a few, makes none, and
        // touches no light of the subtle look.
        let subtle = lights(&t, [0.0; 3], &on(), &Look::SUBTLE);
        let mut now = 0;
        let mut faded_all = 0;
        for i in (0..100).rev() {
            now += 10;
            let acts = trail.step(now, Some(("r", 1)), "a", &at(i as f32 / 100.0), false);
            assert!(spawned(&acts).is_empty(), "{acts:?}");
            let gone = faded(&acts).len();
            assert!(gone <= 2 + made / 8, "level {i}: {gone} at once");
            faded_all += gone;
        }
        // (Those faded first were ended and given back meanwhile.)
        let standing = trail.count().0;
        assert!(standing >= 5 && standing <= subtle.len(), "{standing}");
        assert_eq!(faded_all, made - standing);
        // Dawn: they come back the same way, never past the cap.
        for i in 1..=100 {
            now += 10;
            let acts = trail.step(now, Some(("r", 1)), "a", &at(i as f32 / 100.0), false);
            assert!(faded(&acts).is_empty());
            assert!(spawned(&acts).len() <= 2 + made / 8);
            let (standing, fading) = trail.count();
            assert!(standing + fading <= CAP);
        }
        assert_eq!(trail.count().0, made);
    }

    #[test]
    fn a_new_leg_gets_its_lights_at_once_even_at_the_cap() {
        let mut trail = Trail::default();
        let clear = |length: f32, z: f32| {
            let t = on_map_target([0.0, 0.0, length], Vec::new());
            lights(&t, [0.0, 0.0, z], &on(), &Look::CLEAR)
        };
        let first = clear(300.0, 0.0);
        let made = spawned(&trail.step(0, Some(("r", 1)), "a", &first, false)).len();
        assert!(made * 2 > CAP, "the two legs do not fit together: {made}");
        // The waypoint reached: its lights fade, and the next leg's are
        // all made in the same tick; the ones that do not fit are given
        // back before their fade is over.
        let next = clear(558.0, 258.0);
        let wanted = next
            .iter()
            .filter(|l| (START..=END).contains(&l.ahead))
            .count();
        let acts = trail.step(10, Some(("r", 2)), "a", &next, false);
        assert_eq!(faded(&acts).len(), made);
        assert_eq!(spawned(&acts).len(), wanted, "{acts:?}");
        let early = acts
            .iter()
            .filter(|a| matches!(a, Act::Release { .. }))
            .count();
        assert_eq!(early, made + wanted - CAP);
        let (standing, fading) = trail.count();
        assert_eq!((standing, standing + fading), (wanted, CAP));
        // Every slot is still accounted for: held, or given back.
        assert_eq!(trail.slots().len(), CAP);
    }

    #[test]
    fn along_gives_the_next_place_of_a_walk() {
        let path = vec![[0.0, 3.0, 0.0], [0.0, 3.0, 30.0], [40.0, 3.0, 30.0]];
        let mut t = on_map_target([40.0, 0.0, 30.0], path);
        t.path_heights = true;
        let (p, yaw, length) = along(&t, [0.0, 3.0, 0.0], 10.0).unwrap();
        assert!((p[2] - 10.0).abs() < 1e-3 && yaw.abs() < 1e-3 && (length - 70.0).abs() < 1e-3);
        let (p, yaw, _) = along(&t, [0.0, 3.0, 0.0], 50.0).unwrap();
        assert!((p[0] - 20.0).abs() < 1e-3 && (yaw - FRAC_PI_2).abs() < 1e-3);
        assert_eq!(p[1], 3.0);
        // Past the end: the waypoint itself, still facing along the way.
        let (p, yaw, _) = along(&t, [0.0, 3.0, 0.0], 500.0).unwrap();
        assert!((p[0] - 40.0).abs() < 1e-3 && (yaw - FRAC_PI_2).abs() < 1e-3);
    }
}
