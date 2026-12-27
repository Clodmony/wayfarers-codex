//! The grace light as one line (stage 16): a golden line on the ground
//! along the way to the next waypoint and on along the route.
//!
//! The game has no effect that is a line, and its guidance rays (effects
//! 6400 and 6401) are light that flies: laid flat they are streaks that
//! rise and pulse, moved they leave the way (`docs/grace-mist-research.md`).
//! What does lie on the ground is the golden glow of an item to pick up
//! (effect 7000): a point of gold with a soft light around it, by day
//! too. Every few metres along the way, the points are a dotted golden
//! line and their light one band on the ground that follows every bend.
//!
//! This module is the layout without the game: the way as a polyline
//! ([`Line`]) and the places of the lights on it ([`Line::spots`]). The
//! places are counted from the waypoint, so a light stays where it is
//! while the player walks; the game side lets each rise out of the ground
//! and sink back, so none pops in or out.

use crate::curve::{Curve, flat};
use crate::guide::{GuideSettings, GuideTarget};

/// Keep this much path beyond the visible end to measure headings.
pub const MARGIN: f32 = 10.0;
/// A line shorter than this is not shown (the waypoint is at the feet).
pub const MIN_LENGTH: f32 = 2.0;
/// The lights' places are this many metres apart along the way.
pub const STEP: f32 = 3.0;
/// The line runs this far ahead of the player.
pub const AHEAD: f32 = 60.0;
/// Never more lights than this at once: those ahead (20 at most) and
/// those the player has passed and that still stand (see the game side).
/// The frame time does not change with 32 (measured in the game).
pub const CAP: usize = 32;
/// A light's direction is taken over this many metres of the curve.
pub const HEADING_OVER: f32 = 1.0;
/// The metres over which a light comes up out of the gap around the
/// player ([`Look::gap`]).
pub const GAP_OVER: f32 = 4.0;

/// How the line looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// A light at every place ([`STEP`] metres apart), or at every
    /// second, third...: fewer make the line fainter.
    pub every: u32,
    /// The line ends this far along the way from the player (or where
    /// the route ends).
    pub ahead: f32,
    /// Metres above the ground.
    pub up: f32,
    /// A light nearer to the player than this is under the ground, and
    /// from there it comes up over [`GAP_OVER`] metres: the player walks
    /// in a gap of the line, not in its light (0: no gap).
    pub gap: f32,
}

impl Default for Look {
    fn default() -> Look {
        Look::CLEAR
    }
}

impl Look {
    /// Night, or by choice: a light every 6 m.
    pub const SUBTLE: Look = Look {
        every: 2,
        ..Look::CLEAR
    };
    /// To be seen in daylight: a light every 3 m.
    pub const CLEAR: Look = Look {
        every: 1,
        ahead: AHEAD,
        up: 1.2,
        gap: 3.0,
    };

    /// The look `level` of the way from subtle (0) to clear (1): clear
    /// from half way.
    pub fn mix(level: f32) -> Look {
        if level.is_nan() || level >= 0.5 {
            Look::CLEAR
        } else {
            Look::SUBTLE
        }
    }

    /// How far a light `distance` metres from the player is out of the
    /// ground for the gap around the player: 0 (under) to 1 (up).
    pub fn out(&self, distance: f32) -> f32 {
        if self.gap <= 0.0 {
            return 1.0;
        }
        ((distance - self.gap) / GAP_OVER).clamp(0.0, 1.0)
    }
}

/// The way the line runs along, in the player's frame: from the player
/// along the walking path to the next waypoint, and on from waypoint to
/// waypoint of the route as far as walking paths are known, as one smooth
/// curve.
#[derive(Clone, Debug)]
pub struct Line {
    pub curve: Curve,
    /// Each landing has its own curve and heading, with its start
    /// measured along the whole route including the intervening gaps.
    landings: Vec<(f32, Line)>,
    /// Whether the curve's heights are the path's own (the floor to stand
    /// on); otherwise they are the player's and the ground is to be found.
    pub on_ground: bool,
    /// The block whose frame the curve is in.
    pub frame: String,
    /// Metres along the way from the player to the waypoint, however
    /// much of it the curve shows.
    pub to_waypoint: f32,
    /// The route and the waypoint the lights are counted from: this
    /// waypoint, or the one just reached that the way still turns at
    /// (stage 31). While it stays the same, a number is the same place.
    pub keys: (String, u32),
    /// Metres along the way from the player to where the lights are
    /// counted from (below zero once that is behind): the light
    /// numbered 0 stands there, so the lights stay where they are while
    /// the player walks.
    pub count_from: f32,
}

/// The polyline `points` up to `length` metres along it.
fn cut(points: &[[f32; 3]], length: f32) -> Vec<[f32; 3]> {
    let mut out: Vec<[f32; 3]> = Vec::new();
    let mut s = 0.0;
    for p in points {
        let Some(last) = out.last().copied() else {
            out.push(*p);
            continue;
        };
        let d = flat(last, *p);
        if s + d >= length && d > f32::EPSILON {
            let t = ((length - s) / d).clamp(0.0, 1.0);
            out.push([
                last[0] + (p[0] - last[0]) * t,
                last[1] + (p[1] - last[1]) * t,
                last[2] + (p[2] - last[2]) * t,
            ]);
            break;
        }
        s += d;
        out.push(*p);
    }
    out
}

/// The line for a player at `player` (frame position): `None` when the
/// guide is off, the waypoint is not on the player's map or there is no
/// walking way to it. (Whether the
/// style has the grace light at all is the caller's question.)
pub fn line(
    target: &GuideTarget,
    player: [f32; 3],
    settings: &GuideSettings,
    look: &Look,
) -> Option<Line> {
    if !settings.enabled {
        return None;
    }
    let (mut walks, on_ground, from) = crate::grace::stretches(target, player, look.ahead)?;
    let mut points = walks.next()?.points;
    let to_waypoint = Curve::new(&points).len();
    // Counted from the waypoint the way turned at, while it goes round
    // one just reached: from the player to the first path point on the
    // way, then along the path to where that waypoint lies on it.
    let path = &target.path_local;
    let (keys_from, count_from) = match target.keys_from {
        Some((waypoint, at)) if from < path.len() => {
            let behind: f32 = path[..=from].windows(2).map(|w| flat(w[0], w[1])).sum();
            (waypoint, flat(player, path[from]) + at - behind)
        }
        _ => (target.waypoint, to_waypoint),
    };
    // On past the waypoint, from one to the next: along each leg's
    // walking path (with its heights when the way to the waypoint has its
    // own), and at the waypoint's own point at the height the way arrived
    // at (waypoints have none of their own). Where there is no walking
    // path the line ends.
    let mut height = points.last().map_or(player[1], |p| p[1]);
    let onward = match target.path_ends_short {
        true => &[][..],
        false => &target.onward[..],
    };
    for ((_, p), leg) in onward.iter().zip(&target.onward_legs) {
        let own = on_ground && leg.heights;
        if on_ground && (!own || points.last() != leg.points.first()) {
            break;
        }
        for q in &leg.points {
            points.push(if own { *q } else { [q[0], height, q[2]] });
        }
        if own {
            height = leg.points.last().map_or(height, |q| q[1]);
        }
        if !leg.whole {
            // Cut off beyond what the line shows, or short of its
            // waypoint: it ends there.
            break;
        }
        if !on_ground {
            points.push([p[0], height, p[2]]);
        }
    }
    // Each bend and grade change is a hard anchor. Interpolate only
    // along the actual segments, independent of the effect density.
    let curve = Curve::new(&cut(&points, look.ahead + MARGIN));
    let keys = (target.route.clone(), keys_from);
    let landings: Vec<_> = walks
        .map(|walk| {
            let offset = walk.offset;
            let curve = Curve::new(&walk.points);
            (
                offset,
                Line {
                    to_waypoint: curve.len(),
                    curve,
                    landings: Vec::new(),
                    on_ground,
                    frame: target.frame.clone(),
                    keys: keys.clone(),
                    count_from: count_from - offset,
                },
            )
        })
        .collect();
    if curve.is_empty() && landings.iter().all(|(_, l)| l.curve.is_empty()) {
        return None;
    }
    Some(Line {
        curve,
        landings,
        on_ground,
        frame: target.frame.clone(),
        to_waypoint,
        keys,
        count_from,
    })
}

/// A light on the line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    stretch: usize,
    /// Counted from the waypoint back toward the player (and below zero
    /// past it): the same number is the same place on the way, wherever
    /// the player is.
    pub key: i32,
    /// Metres along the curve, the point there (at the curve's height)
    /// and the line's direction there, radians clockwise from north.
    pub s: f32,
    pub at: [f32; 3],
    pub yaw: f32,
}

impl Line {
    /// Distinct keys also separate the moving emitters' histories. A long
    /// frame can skip a short gap; even then no ribbon may connect it.
    pub fn flow(&self, look: &crate::flow::Look, time: f64) -> Vec<crate::flow::Runner> {
        let mut out = self.runners(look, time);
        for (i, (offset, line)) in self.landings.iter().enumerate() {
            let local = crate::flow::Look {
                from: look.from - offset,
                ahead: look.ahead - offset,
                offset: *offset,
                ..*look
            };
            for mut runner in line.runners(&local, time) {
                if out.len() == crate::flow::CAP {
                    return out;
                }
                runner.s += offset;
                runner.key = ((i as i64 + 1) << 32) | i64::from(runner.key as u32);
                out.push(runner);
            }
        }
        out
    }

    /// The lights of the line for `look`, nearest first: at every
    /// `look.every`-th place from the player to the line's end.
    pub fn spots(&self, look: &Look) -> Vec<Spot> {
        let mut out = Vec::new();
        self.add_spots(look, 0, 0., &mut out);
        for (i, (offset, line)) in self.landings.iter().enumerate() {
            line.add_spots(look, i + 1, *offset, &mut out);
        }
        out
    }

    fn add_spots(&self, look: &Look, stretch: usize, offset: f32, out: &mut Vec<Spot>) {
        let end = (look.ahead - offset).min(self.curve.len());
        if end < MIN_LENGTH {
            return;
        }
        let every = look.every.max(1) as i32;
        // The nearest: the first place from the waypoint that is not
        // behind the player.
        let mut key = (self.count_from / STEP).floor() as i32;
        key -= key.rem_euclid(every);
        while out.len() < CAP {
            let s = self.count_from - key as f32 * STEP;
            if s > end {
                break;
            }
            out.push(Spot {
                stretch,
                key,
                s: s + offset,
                at: self.curve.at(s),
                yaw: self.curve.heading(s, HEADING_OVER).0,
            });
            key -= every;
        }
    }
}

/// At most this many lights are made at one look.
pub const MAKE_A_LOOK: usize = 3;
/// A standing light is put anew when its place on the way moved by more
/// than this (metres): the way was found again, a little to the side.
pub const MOVE_M: f32 = 0.75;
/// ... and not carried along when it moved by more than this: it would
/// vanish here and show up there. It is no more of the way (see
/// [`Lights`]), and a new one rises at the new place.
pub const JUMP_M: f32 = STEP;
/// A light rises by this part of the way at each look, from
/// [`DEPTH_M`] under the ground (about two seconds at six looks a
/// second), and sinks the same way before it is given back.
pub const RISE_STEP: f32 = 0.08;
pub const DEPTH_M: f32 = 10.0;
/// A light behind the player stays until the player is this far from it
/// (metres): the line does not end at the heels when the camera turns.
pub const KEEP_PAST_M: f32 = 25.0;

/// The floor and the highest safe light centre at one point on a walk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub floor: f32,
    pub limit: f32,
}

impl Column {
    /// Leave room for the glow even at the lowest point of an arch.
    pub fn new(floor: f32, ceiling: Option<f32>) -> Option<Self> {
        let top = ceiling.unwrap_or(floor + 1.62);
        let limit = (top - 0.12).min(floor + 1.5);
        (floor.is_finite() && top.is_finite() && floor + 0.15 <= limit)
            .then_some(Self { floor, limit })
    }

    pub(crate) fn raw(self, up: f32) -> Option<f32> {
        (self.floor.is_finite()
            && self.limit.is_finite()
            && up.is_finite()
            && up >= 0.15
            && self.floor + 0.15 <= self.limit)
            .then_some((self.floor + up).min(self.limit))
    }
}

/// Only sample neighbours in this walking run. The guide splits at actions
/// before layout. An unsupported point likewise ends the filter on both sides.
pub fn height(samples: &[Option<Column>], i: usize, up: f32, smooth: bool) -> Option<f32> {
    let sample = samples[i]?;
    let mid = sample.raw(up)?;
    if smooth
        && i > 0
        && i + 1 < samples.len()
        && let (Some(a), Some(b)) = (
            samples[i - 1].and_then(|c| c.raw(up)),
            samples[i + 1].and_then(|c| c.raw(up)),
        )
    {
        Some((0.25 * a + 0.5 * mid + 0.25 * b).clamp(sample.floor + 0.15, sample.limit))
    } else {
        Some(mid)
    }
}

/// What the game side does with one light of the line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    /// Make light `id` below its settled centre `at` (risen 0).
    Make { id: u32, at: [f32; 3], yaw: f32 },
    /// Put light `id` again: it moved, rose or sank (`rise` from 0, under
    /// the ground, to 1, standing).
    Put {
        id: u32,
        at: [f32; 3],
        yaw: f32,
        rise: f32,
    },
    /// Give it back: it has sunk, or its frame is gone.
    Give { id: u32 },
}

/// One light of the line the game holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub id: u32,
    /// Its number on the way ([`Spot::key`]); none once the way it stood
    /// on is no more (another waypoint, a way found anew): then it stays
    /// while it is behind the player and sinks where it is otherwise.
    pub key: Option<i32>,
    /// Settled centre in frame coordinates and the way's direction there.
    pub at: [f32; 3],
    column: Column,
    up: f32,
    pub yaw: f32,
    /// How far it has risen out of the ground (1: it stands), and
    /// whether it is sinking to be given back.
    pub rise: f32,
    pub leaving: bool,
    /// The player has passed it: behind the player along the way it
    /// stood on (kept when that way is no more).
    pub passed: bool,
}

/// The line's lights the game holds, looked at with the way (six times a
/// second): which to make, put anew, sink and give back. A new light is
/// made under the ground and rises over about two seconds, so nothing
/// pops in; nothing vanishes in one frame either:
///
/// - a light the way still has stays, moved a little if the way moved
///   a little ([`MOVE_M`]);
/// - one the player has passed stays until the player is
///   [`KEEP_PAST_M`] from it, then sinks and is given back;
/// - one the way has no more ahead of the player (the look changed, the
///   way ends sooner) sinks where it stands;
/// - when the way changes under them (stage 31: the target waypoint
///   changed, reached, skipped or chosen with Go here, or the way was
///   found anew), a light that stands on one of the new way's places
///   takes that place's number; the others are no more of the way: those
///   behind the player stay as passed ones do, those ahead of or beside
///   the player sink where they stand. A place moved further than
///   [`JUMP_M`] is the same: the old light stays or sinks, a new one
///   rises at the new place.
///
/// Round a waypoint just reached the way keeps counting from it
/// ([`Line::keys`]), so its lights keep their numbers and stand on.
#[derive(Debug, Default)]
pub struct Lights {
    held: Vec<Held>,
    /// What the numbers are counted from, and the frame the places are in.
    keys: Option<(String, u32)>,
    frame: String,
    next_id: u32,
}

impl Lights {
    /// The lights held, standing, rising and sinking.
    pub fn held(&self) -> &[Held] {
        &self.held
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// The frame the places are in.
    pub fn frame(&self) -> &str {
        &self.frame
    }

    /// A background solve can arrive after some lights have risen.
    /// Retire displaced lights in place instead of moving them sideways.
    /// The existing make budget and rise/sink animation do the handover.
    pub fn settle(&mut self, way: &Line, look: &Look) {
        if self.frame != way.frame || self.keys.as_ref() != Some(&way.keys) {
            return;
        }
        let wanted = way.spots(look);
        for h in &mut self.held {
            if let Some(w) = wanted.iter().find(|w| Some(w.key) == h.key)
                && flat(w.at, h.at) > MOVE_M
            {
                h.key = None;
                h.leaving = true;
            }
        }
    }

    /// One look: the player at `here` in `frame`, the way as it is now
    /// (none: the route's end, or nothing to show: everything sinks).
    /// `sample`: floor and headroom at a new place on the way.
    pub fn step(
        &mut self,
        here: [f32; 3],
        frame: &str,
        way: Option<&Line>,
        look: &Look,
        sample: &dyn Fn([f32; 3]) -> Option<Column>,
    ) -> Vec<Do> {
        let mut acts = Vec::new();
        if self.held.is_empty() && way.is_none() {
            return acts;
        }
        if way.is_some_and(|w| w.frame != frame) {
            // The way is a frame behind for a moment.
            return acts;
        }
        let wanted = way.map(|w| w.spots(look)).unwrap_or_default();
        let reframed = self.frame != frame;
        if reframed {
            // Another frame: the places kept are in the one before. Those
            // on the way are put anew below; the others go at once.
            self.held.retain(|h| {
                let keep = h.key.is_some_and(|k| wanted.iter().any(|w| w.key == k));
                if !keep {
                    acts.push(Do::Give { id: h.id });
                }
                keep
            });
            frame.clone_into(&mut self.frame);
        }
        if let Some(w) = way
            && self.keys.as_ref() != Some(&w.keys)
        {
            // Counted from elsewhere now: a light on one of the new
            // places takes its number, the others are no more of the way.
            let mut taken = vec![false; wanted.len()];
            for h in &mut self.held {
                let on = (0..wanted.len())
                    .filter(|i| !taken[*i] && !h.leaving)
                    .map(|i| (i, flat(wanted[i].at, h.at)))
                    .filter(|(_, d)| *d <= MOVE_M)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                h.key = on.map(|(i, _)| {
                    taken[i] = true;
                    wanted[i].key
                });
            }
            self.keys = Some(w.keys.clone());
        }
        // Keep the column of a standing light at its actual position, even
        // if the path cursor shifted a little. A height change reuses it.
        let columns: Vec<_> = wanted
            .iter()
            .map(|w| {
                self.held
                    .iter()
                    .find(|h| !reframed && h.key == Some(w.key) && flat(h.at, w.at) <= MOVE_M)
                    .map(|h| h.column)
                    .or_else(|| sample(w.at))
            })
            .collect();
        let placed: Vec<_> = wanted
            .iter()
            .enumerate()
            .filter_map(|(i, w)| {
                let mut spot = *w;
                let smooth = i > 0
                    && i + 1 < wanted.len()
                    && wanted[i - 1].stretch == w.stretch
                    && wanted[i + 1].stretch == w.stretch;
                spot.at[1] = height(&columns, i, look.up, smooth)?;
                Some((spot, columns[i]?))
            })
            .collect();
        let nearest = wanted.first().map(|w| w.key);
        let every = look.every.max(1) as i32;
        // The way's direction at the player: what lies against it is
        // behind.
        let forward = way.map(|w| {
            let (yaw, _) = w.curve.heading(0.0, HEADING_OVER);
            [yaw.sin(), yaw.cos()]
        });
        let behind = |at: [f32; 3]| {
            forward.is_some_and(|f| (at[0] - here[0]) * f[0] + (at[2] - here[2]) * f[1] < 0.0)
        };
        for h in &mut self.held {
            let before = (h.at, h.rise);
            let spot = h.key.and_then(|k| placed.iter().find(|(w, _)| w.key == k));
            match spot {
                Some((w, column)) if flat(h.at, w.at) <= JUMP_M => {
                    h.leaving = false;
                    h.passed = false;
                    h.yaw = w.yaw;
                    if reframed || flat(h.at, w.at) > MOVE_M {
                        h.at = w.at;
                    }
                    h.at[1] = w.at[1];
                    h.column = *column;
                    h.up = look.up;
                }
                _ => {
                    if h.up != look.up
                        && let Some(y) = h.column.raw(look.up)
                    {
                        h.at[1] = y;
                        h.up = look.up;
                    }
                    if spot.is_some() {
                        h.key = None;
                    }
                    // Behind the player: passed (its number is higher
                    // than the nearest one's; or passed on the way it
                    // stood on, or against the new way's direction, once
                    // that is no more). It stays for a while; one ahead
                    // or beside goes now.
                    h.passed = match h.key {
                        Some(k) => nearest.is_some_and(|n| k > n && k.rem_euclid(every) == 0),
                        None => h.passed || behind(h.at),
                    };
                    h.leaving |= !h.passed || flat(h.at, here) > KEEP_PAST_M;
                }
            }
            h.rise = if h.leaving {
                h.rise - RISE_STEP
            } else {
                (h.rise + RISE_STEP).min(1.0)
            };
            if before != (h.at, h.rise) && h.rise > 0.0 {
                acts.push(Do::Put {
                    id: h.id,
                    at: h.at,
                    yaw: h.yaw,
                    rise: h.rise,
                });
            }
        }
        self.held.retain(|h| {
            let gone = h.leaving && h.rise <= 0.0;
            if gone {
                acts.push(Do::Give { id: h.id });
            }
            !gone
        });
        let mut made = 0;
        for &(w, column) in &placed {
            if made >= MAKE_A_LOOK || self.held.len() >= CAP {
                break;
            }
            if self.held.iter().any(|h| h.key == Some(w.key)) {
                continue;
            }
            made += 1;
            let id = self.next_id;
            self.next_id = self.next_id.wrapping_add(1);
            let at = w.at;
            self.held.push(Held {
                id,
                key: Some(w.key),
                at,
                column,
                up: look.up,
                yaw: w.yaw,
                rise: 0.0,
                leaving: false,
                passed: false,
            });
            acts.push(Do::Make { id, at, yaw: w.yaw });
        }
        acts
    }

    /// The game made no light for `id`: it is tried again later.
    pub fn not_made(&mut self, id: u32) {
        self.held.retain(|h| h.id != id);
    }

    /// Everything goes at once (another route, the grace light off, a
    /// loading screen): the ids to give back.
    pub fn clear(&mut self) -> Vec<u32> {
        self.keys = None;
        self.frame.clear();
        self.held.drain(..).map(|h| h.id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::tests::on_map_target;
    use std::f32::consts::FRAC_PI_2;

    fn on() -> GuideSettings {
        GuideSettings::default()
    }

    fn spots(t: &GuideTarget, player: [f32; 3], look: &Look) -> Vec<Spot> {
        line(t, player, &on(), look).unwrap().spots(look)
    }

    #[test]
    fn the_line_runs_from_the_player_straight_to_the_waypoint() {
        // 40 m north, no path, nothing after it: the line ends there.
        let t = on_map_target([0.0, 5.0, 40.0], Vec::new());
        let l = line(&t, [0.0, 5.0, 0.0], &on(), &Look::CLEAR).unwrap();
        assert!((l.curve.len() - 40.0).abs() < 1e-3 && !l.on_ground);
        assert!((l.to_waypoint - 40.0).abs() < 1e-3);
        // A light every 3 m, counted from the waypoint: 1, 4 .. 40 m.
        let s = l.spots(&Look::CLEAR);
        assert_eq!(s.len(), 14, "{s:?}");
        for (i, p) in s.iter().enumerate() {
            assert!((p.s - (1.0 + 3.0 * i as f32)).abs() < 1e-3, "{p:?}");
            assert!(p.at[0].abs() < 1e-4 && (p.at[2] - p.s).abs() < 1e-3);
            assert!(p.yaw.abs() < 1e-4 && p.at[1] == 5.0);
            assert_eq!(p.key, 13 - i as i32);
        }
        // Off, or not on the player's map: no line.
        let mut off = on();
        off.enabled = false;
        assert!(line(&t, [0.0, 5.0, 0.0], &off, &Look::CLEAR).is_none());
        let mut away = t.clone();
        away.on_player_map = false;
        assert!(line(&away, [0.0, 5.0, 0.0], &on(), &Look::CLEAR).is_none());
        // The waypoint at the feet: nothing to show.
        let near = on_map_target([0.0, 0.0, 1.5], Vec::new());
        assert!(spots(&near, [0.0; 3], &Look::CLEAR).is_empty());
    }

    #[test]
    fn a_long_way_is_shown_as_far_as_the_look_reaches_and_no_further() {
        let t = on_map_target([0.0, 0.0, 500.0], Vec::new());
        let l = line(&t, [0.0; 3], &on(), &Look::CLEAR).unwrap();
        assert!((l.curve.len() - (AHEAD + MARGIN)).abs() < 1e-2);
        let s = l.spots(&Look::CLEAR);
        // 500 - 3 k from 2 m to 59 m ahead: twenty of them.
        assert_eq!(s.len(), 20, "{s:?}");
        assert!(s.iter().all(|p| (0.0..=AHEAD).contains(&p.s)));
        for w in s.windows(2) {
            assert!((w[1].s - w[0].s - STEP).abs() < 1e-3 && w[1].key == w[0].key - 1);
        }
        // Never more than the cap, however far a look reaches.
        let wild = Look {
            ahead: 5000.0,
            ..Look::CLEAR
        };
        let far = on_map_target([0.0, 0.0, 9000.0], Vec::new());
        assert_eq!(spots(&far, [0.0; 3], &wild).len(), CAP);
    }

    #[test]
    fn lights_stay_where_they_are_while_the_player_walks() {
        // 100 m north. From the start, and from 4 m further on.
        let t = on_map_target([0.0, 0.0, 100.0], Vec::new());
        let a = spots(&t, [0.0; 3], &Look::CLEAR);
        let b = spots(&t, [0.0, 0.0, 4.0], &Look::CLEAR);
        assert!(
            (a[0].at[2] - 1.0).abs() < 1e-3 && a[0].key == 33,
            "{:?}",
            a[0]
        );
        // Further on, the same numbers are at the same places; the
        // nearest is behind the player now and one more is at the far end.
        for y in &b {
            match a.iter().find(|x| x.key == y.key) {
                Some(x) => assert!((x.at[2] - y.at[2]).abs() < 1e-3, "{x:?} {y:?}"),
                None => assert!(y.at[2] > 58.0, "{y:?}"),
            }
        }
        assert!((b[0].at[2] - 4.0).abs() < 1e-3 && b.last().unwrap().at[2] > 60.0);
        assert!(!b.iter().any(|y| y.key == 33));
    }

    #[test]
    fn the_subtle_look_has_every_second_light_at_the_same_places() {
        let t = on_map_target([0.0, 0.0, 100.0], Vec::new());
        let clear = spots(&t, [0.0; 3], &Look::CLEAR);
        let subtle = spots(&t, [0.0; 3], &Look::SUBTLE);
        assert_eq!((clear.len(), subtle.len()), (20, 10));
        for p in &subtle {
            assert_eq!(p.key % 2, 0);
            assert!(clear.contains(p), "{p:?}");
        }
        for w in subtle.windows(2) {
            assert!((w[1].s - w[0].s - 2.0 * STEP).abs() < 1e-3);
        }
        // From subtle to clear: clear from half way (the lights between
        // come up one after the other on the game side).
        assert_eq!(Look::mix(0.0), Look::SUBTLE);
        assert_eq!(Look::mix(0.49), Look::SUBTLE);
        assert_eq!(Look::mix(0.5), Look::CLEAR);
        assert_eq!(Look::mix(1.0), Look::CLEAR);
        assert_eq!(Look::mix(f32::NAN), Look::CLEAR);
    }

    #[test]
    fn the_line_follows_the_path_round_its_bends() {
        // A path north 20 m, east 20 m, north again 20 m (an S), with its
        // own heights rising a metre every 10 m.
        let path = vec![
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 10.0],
            [0.0, 2.0, 20.0],
            [10.0, 3.0, 20.0],
            [20.0, 4.0, 20.0],
            [20.0, 5.0, 30.0],
            [20.0, 6.0, 40.0],
        ];
        let mut t = on_map_target([20.0, 0.0, 40.0], path.clone());
        t.path_heights = true;
        let l = line(&t, [0.0, 0.0, 0.0], &on(), &Look::CLEAR).unwrap();
        assert!(l.on_ground);
        // Every point of the path is on the line.
        for p in &path {
            let (_, off) = l.curve.nearest(*p);
            assert!(off < 0.05, "{p:?} is {off} m off the line");
        }
        let s = l.spots(&Look::CLEAR);
        assert!(s.len() >= 19, "{s:?}");
        let mut yaws = Vec::new();
        for (i, p) in s.iter().enumerate() {
            // On the path's corridor, at the path's height there.
            let off = path
                .windows(2)
                .map(|w| Curve::new(w).nearest(p.at).1)
                .fold(f32::MAX, f32::min);
            assert!(off < 0.001, "{p:?} is {off} m off the path");
            assert!((p.at[1] - p.s / 10.0).abs() < 0.3, "{p:?}");
            // Each points along its own piece of the line.
            if p.s > 1.0 && p.s < l.curve.len() - 1.0 {
                let (a, b) = (l.curve.at(p.s - 0.5), l.curve.at(p.s + 0.5));
                let want = (b[0] - a[0]).atan2(b[2] - a[2]);
                assert!((p.yaw - want).abs() < 0.05, "{p:?} wants {want}");
            }
            // Evenly apart along the line, also round the bends: no gap
            // and no two on one spot.
            if i > 0 {
                let d = flat(s[i - 1].at, p.at);
                assert!(d > 2.0 && d < 3.01, "{d} m from {:?} to {p:?}", s[i - 1]);
            }
            yaws.push(p.yaw);
        }
        // Both legs stay exactly on the original path.
        assert!(yaws.iter().any(|y| y.abs() < 0.1));
        assert!(yaws.iter().any(|y| (y - FRAC_PI_2).abs() < 0.1));
        assert!(
            yaws.iter()
                .all(|y| y.abs() < 0.1 || (y - FRAC_PI_2).abs() < 0.1)
        );
    }

    #[test]
    fn past_the_waypoint_the_line_follows_the_next_legs_walking_path() {
        use crate::guide::OnwardLeg;
        // The waypoint 20 m north; the next one 40 m east of it, behind
        // a wall: the leg's walking path goes 15 m further north, east,
        // and back down (and climbs 3 m on the way).
        let mut t = on_map_target([0.0, 0.0, 20.0], Vec::new());
        t.onward = vec![(2, [40.0, 9.0, 20.0]), (3, [40.0, 9.0, 300.0])];
        // (A point every few metres, as a walking path has them.)
        let mut points = Vec::new();
        for i in 0..=5 {
            points.push([0.0, i as f32 * 0.2, 20.0 + i as f32 * 3.0]);
        }
        for i in 1..=10 {
            points.push([i as f32 * 4.0, 1.0 + i as f32 * 0.2, 35.0]);
        }
        for i in 1..=5 {
            points.push([40.0, 3.0, 35.0 - i as f32 * 3.0]);
        }
        let leg = OnwardLeg {
            points,
            heights: true,
            whole: true,
        };
        t.onward_legs = vec![leg.clone()];
        let look = Look {
            ahead: 200.0,
            ..Look::CLEAR
        };
        let l = line(&t, [0.0; 3], &on(), &look).unwrap();
        // Through the leg's corners, not straight across (the corners
        // are rounded).
        for p in [[0.0, 0.0, 27.0], [20.0, 0.0, 35.0], [40.0, 0.0, 27.0]] {
            assert!(
                l.curve.nearest(p).1 < 1.0,
                "{p:?}: {}",
                l.curve.nearest(p).1
            );
        }
        assert!(l.curve.nearest([20.0, 0.0, 20.0]).1 > 10.0);
        // The way to the waypoint is straight (the player's height), so
        // the leg lies at that height too.
        let (s, _) = l.curve.nearest([20.0, 0.0, 35.0]);
        assert!(l.curve.at(s)[1].abs() < 1e-3);
        // No walking path on to the third waypoint: the line ends at the
        // second, not straight on.
        assert!(l.curve.nearest([40.0, 0.0, 20.0]).1 < 0.5);
        assert!(l.curve.nearest([40.0, 0.0, 100.0]).1 > 60.0);
        assert!((l.to_waypoint - 20.0).abs() < 1e-3);

        // With a walking path to the waypoint that has its own heights,
        // the leg keeps its own, and its waypoint lies at the height the
        // leg ended at.
        let mut g = on_map_target([0.0, 0.0, 20.0], vec![[0.0, 0.5, 10.0], [0.0, 0.0, 20.0]]);
        g.path_heights = true;
        g.onward = t.onward.clone();
        g.onward_legs = vec![leg.clone()];
        let l = line(&g, [0.0; 3], &on(), &look).unwrap();
        assert!(l.on_ground);
        let (s, _) = l.curve.nearest([20.0, 2.0, 35.0]);
        assert!((l.curve.at(s)[1] - 2.0).abs() < 0.3, "{:?}", l.curve.at(s));
        let (s, _) = l.curve.nearest([40.0, 3.0, 20.0]);
        assert!((l.curve.at(s)[1] - 3.0).abs() < 0.1);

        // A leg cut short (it is longer than the line shows): the line
        // ends with it, and does not jump to the waypoint.
        let mut c = t.clone();
        c.onward_legs = vec![OnwardLeg {
            points: vec![[0.0, 0.0, 20.0], [0.0, 0.0, 35.0], [25.0, 0.0, 35.0]],
            heights: false,
            whole: false,
        }];
        let l = line(&c, [0.0; 3], &on(), &look).unwrap();
        assert!((l.curve.len() - 60.0).abs() < 3.0, "{}", l.curve.len());
        assert!(l.curve.nearest([40.0, 0.0, 20.0]).1 > 14.0);
    }

    #[test]
    fn the_line_goes_on_past_the_waypoint_along_the_route() {
        // The waypoint 20 m north; the route then turns east for 30 m and
        // north again.
        let mut t = on_map_target([0.0, 0.0, 20.0], Vec::new());
        t.onward = vec![(2, [30.0, 9.0, 20.0]), (3, [30.0, 9.0, 200.0])];
        let leg = |points: &[[f32; 3]]| crate::guide::OnwardLeg {
            points: points.to_vec(),
            heights: false,
            whole: true,
        };
        t.onward_legs = vec![
            leg(&[[0.0, 0.0, 20.0], [15.0, 0.0, 20.0], [30.0, 0.0, 20.0]]),
            leg(&[[30.0, 0.0, 20.0], [30.0, 0.0, 110.0], [30.0, 0.0, 200.0]]),
        ];
        // A way that ends short of its waypoint goes no farther, whatever
        // legs are known.
        let mut short = t.clone();
        short.path_local = vec![[0.0, 0.0, 8.0]];
        short.path_ends_short = true;
        let l = line(&short, [0.0; 3], &on(), &Look::CLEAR).unwrap();
        assert!((l.curve.len() - 8.0).abs() < 1e-3, "{}", l.curve.len());
        // Without the legs' walking paths the line ends at the waypoint.
        let mut alone = t.clone();
        alone.onward_legs.clear();
        let l = line(&alone, [0.0; 3], &on(), &Look::CLEAR).unwrap();
        assert!((l.curve.len() - 20.0).abs() < 1e-3, "{}", l.curve.len());
        let l = line(&t, [0.0; 3], &on(), &Look::CLEAR).unwrap();
        assert!((l.to_waypoint - 20.0).abs() < 1e-3);
        assert!(l.curve.len() > 65.0, "{}", l.curve.len());
        // It passes through both waypoints, at the height of the way.
        for p in [[0.0, 0.0, 20.0], [30.0, 0.0, 20.0]] {
            let (s, off) = l.curve.nearest(p);
            assert!(off < 0.05 && l.curve.at(s)[1].abs() < 1e-4, "{p:?}: {off}");
        }
        // Past the first waypoint it runs east (the corners are rounded:
        // roughly east in the middle of that leg).
        let (yaw, _) = l.curve.heading(35.0, HEADING_OVER);
        assert!((yaw - FRAC_PI_2).abs() < 0.3, "{yaw}");
        // The lights count on below zero past the waypoint, without a
        // break at it.
        let s = l.spots(&Look::CLEAR);
        assert!(
            s.iter().any(|x| x.key == 0) && s.iter().any(|x| x.key < -5),
            "{s:?}"
        );
        for w in s.windows(2) {
            assert!(w[1].key == w[0].key - 1 && (w[1].s - w[0].s - STEP).abs() < 1e-3);
        }
        // The last waypoint of a route ends the line.
        let last = on_map_target([0.0, 0.0, 20.0], Vec::new());
        let s = spots(&last, [0.0; 3], &Look::CLEAR);
        assert!(s.last().unwrap().key == 0 && (s.last().unwrap().at[2] - 20.0).abs() < 1e-3);
    }

    // --- stage 31: the hand-over at a waypoint reached early ---------------

    const FRAME: &str = "m60_42_36_00";

    #[test]
    fn steps_are_evened_within_each_floor_and_ceiling() {
        let low = Column::new(0., Some(0.7));
        assert!(Column::new(0., Some(0.26)).is_none());
        assert!(Column::new(0., Some(f32::NAN)).is_none());
        let base = Column::new(0., None);
        let step = Column::new(0.4, None);
        let y = |cols: [Option<Column>; 3], up| height(&cols, 1, up, true).unwrap();
        assert!((y([base, step, base], 1.2) - 1.4).abs() < 0.001);
        assert!((y([base, low, step], 1.2) - 0.58).abs() < 0.001);
        assert!((y([base, step, base], 0.2) - 0.55).abs() < 0.001);
        assert_eq!(y([None, step, base], 1.2), 1.6);
        assert_eq!(y([base, step, None], 1.2), 1.6);
    }

    #[test]
    fn changing_height_moves_standing_lights_in_place_even_under_an_arch() {
        let mut lights = Lights::default();
        let mut look = Look::CLEAR;
        let way = line(&to_first(), [0.; 3], &on(), &look).unwrap();
        let sample = |p: [f32; 3]| Column::new(0., (p[2] == 12.).then_some(0.9));
        for _ in 0..30 {
            lights.step([0.; 3], FRAME, Some(&way), &look, &sample);
        }
        let before = lights.held().to_vec();
        assert!(before.iter().any(|h| (h.at[1] - 0.78).abs() < 0.001));
        assert!(before.iter().any(|h| h.at[1] == 1.2));
        look.up = 0.2;
        let acts = lights.step([0.; 3], FRAME, Some(&way), &look, &|_| {
            panic!("lost column")
        });
        assert_eq!(acts.len(), before.len());
        for (a, b) in acts.iter().zip(before) {
            assert!(
                matches!(a, Do::Put { id, at, rise: 1., .. } if *id == b.id && at[1] == 0.2 && flat(*at,b.at) == 0.)
            );
        }
    }

    /// The way to waypoint 1 at (0, 60) (north), and on round a sharp
    /// corner to waypoint 2 at (30, 30) (back to the south-east).
    fn to_first() -> GuideTarget {
        use crate::guide::OnwardLeg;
        let mut t = on_map_target(
            [0.0, 0.0, 60.0],
            vec![[0.0, 0.0, 0.0], [0.0, 0.0, 30.0], [0.0, 0.0, 60.0]],
        );
        t.onward = vec![(2, [30.0, 0.0, 30.0])];
        t.onward_legs = vec![OnwardLeg {
            points: vec![[0.0, 0.0, 60.0], [15.0, 0.0, 45.0], [30.0, 0.0, 30.0]],
            heights: false,
            whole: true,
        }];
        t
    }

    /// Waypoint 1 reached 30 m before it: the way to 2 as the path thread
    /// hands it on, round 1 and still counted from it.
    fn round_first() -> GuideTarget {
        let mut t = on_map_target(
            [30.0, 0.0, 30.0],
            vec![
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 30.0],
                [0.0, 0.0, 60.0],
                [15.0, 0.0, 45.0],
                [30.0, 0.0, 30.0],
            ],
        );
        t.waypoint = 2;
        t.path_corner = Some(2);
        t.keys_from = Some((1, 60.0));
        t
    }

    /// The point `d` metres along the walk north to (0, 60) and on to
    /// (30, 30).
    fn walked(d: f32) -> [f32; 3] {
        if d <= 60.0 {
            return [0.0, 0.0, d];
        }
        let k = ((d - 60.0) / 2f32.sqrt()).min(30.0);
        [k, 0.0, 60.0 - k]
    }

    /// One look at the way to `t` from `player`.
    fn look_at(lights: &mut Lights, t: &GuideTarget, player: [f32; 3]) -> Vec<Do> {
        let w = line(t, player, &on(), &Look::CLEAR);
        lights.step(player, FRAME, w.as_ref(), &Look::CLEAR, &|p| {
            Column::new(p[1], None)
        })
    }

    /// Watches a walk: a light never vanishes at once (it sinks from as
    /// high as it rose, a step a look, before it is given back), and one
    /// starts to sink only behind the player and 25 m from them, unless
    /// `ahead_may_sink`.
    #[derive(Default)]
    struct Watch {
        sinking: std::collections::HashMap<u32, u32>,
        given: usize,
        peak: std::collections::HashMap<u32, f32>,
    }

    impl Watch {
        fn check(&mut self, lights: &Lights, acts: &[Do], player: [f32; 3], ahead_may_sink: bool) {
            for a in acts {
                if let Do::Give { id } = a {
                    let looks = self.sinking.remove(id).unwrap_or(0);
                    let peak = self.peak.remove(id).unwrap_or(0.0);
                    assert!(
                        looks as f32 + 1.0 >= (peak / RISE_STEP).round(),
                        "light {id} given back after {looks} looks of sinking from {peak}"
                    );
                    self.given += 1;
                }
            }
            for h in lights.held() {
                let peak = self.peak.entry(h.id).or_insert(0.0);
                *peak = peak.max(h.rise);
                if !h.leaving {
                    continue;
                }
                let looks = self.sinking.entry(h.id).or_insert(0);
                if *looks == 0 && !ahead_may_sink {
                    let d = flat(h.at, player);
                    assert!(d >= KEEP_PAST_M, "light {h:?} sinks {d} m from {player:?}");
                }
                *looks += 1;
            }
        }
    }

    #[test]
    fn a_waypoint_reached_early_keeps_the_line_round_it() {
        let (first, round) = (to_first(), round_first());
        // The same way on the ground, counted from the same place.
        let player = walked(30.0);
        let (a, b) = (
            line(&first, player, &on(), &Look::CLEAR).unwrap(),
            line(&round, player, &on(), &Look::CLEAR).unwrap(),
        );
        assert_eq!((a.keys.1, b.keys.1), (1, 1));
        assert!((a.count_from - b.count_from).abs() < 1e-3);
        assert!((a.count_from - 30.0).abs() < 1.0, "{}", a.count_from);
        assert!((b.to_waypoint - (30.0 + 30.0 * 2f32.sqrt())).abs() < 1e-2);
        assert_eq!(a.spots(&Look::CLEAR), b.spots(&Look::CLEAR));

        // The walk: up to 30 m before waypoint 1, a metre a look.
        let mut lights = Lights::default();
        let mut watch = Watch::default();
        let mut d = 0.0;
        while d < 30.0 {
            let acts = look_at(&mut lights, &first, walked(d));
            watch.check(&lights, &acts, walked(d), false);
            d += 1.0;
        }
        // Round the corner they stand too (the onward leg's).
        assert!(
            lights
                .held()
                .iter()
                .any(|h| h.key.is_some_and(|k| k < -3) && h.at[0] > 5.0)
        );
        let before: Vec<Held> = lights.held().to_vec();
        // Reached at 30 m: the next waypoint is 2, the way goes round 1.
        let acts = look_at(&mut lights, &round, walked(30.0));
        watch.check(&lights, &acts, walked(30.0), false);
        assert!(
            !acts.iter().any(|a| matches!(a, Do::Give { .. })),
            "{acts:?}"
        );
        for h in &before {
            let now = lights.held().iter().find(|x| x.id == h.id).expect("kept");
            assert_eq!((now.key, now.leaving, now.at), (h.key, h.leaving, h.at));
        }
        // Then on: up to the corner, round it and along the leg; the
        // line is never cut short, and the lights passed sink only
        // behind the player.
        d = 31.0;
        while d < 95.0 {
            let acts = look_at(&mut lights, &round, walked(d));
            watch.check(&lights, &acts, walked(d), false);
            d += 1.0;
        }
        assert!(watch.given > 0, "the lights passed are given back");
        // Past the corner the way goes on from the player along the leg,
        // not back to the corner.
        let on_leg = line(&round, walked(80.0), &on(), &Look::CLEAR).unwrap();
        assert!(on_leg.curve.nearest([0.0, 0.0, 60.0]).1 > 10.0);
        assert!(on_leg.count_from < 0.0);
        // Before the corner it is the corner the way leads to, even
        // where the leg runs nearer.
        let near_leg = line(&round, [4.0, 0.0, 44.0], &on(), &Look::CLEAR).unwrap();
        assert!(near_leg.curve.nearest([0.0, 0.0, 58.0]).1 < 1.0);
    }

    #[test]
    fn lights_off_a_new_way_sink_slowly_and_never_vanish_at_once() {
        // The old way to the next waypoint: straight from the player to
        // it, the lights round the corner are no more of the way.
        let first = to_first();
        let mut straight = on_map_target([30.0, 0.0, 30.0], Vec::new());
        straight.waypoint = 2;
        let mut lights = Lights::default();
        let mut watch = Watch::default();
        let mut d = 0.0;
        while d < 30.0 {
            let acts = look_at(&mut lights, &first, walked(d));
            watch.check(&lights, &acts, walked(d), false);
            d += 1.0;
        }
        let before: Vec<Held> = lights.held().to_vec();
        let player = walked(30.0);
        let acts = look_at(&mut lights, &straight, player);
        watch.check(&lights, &acts, player, true);
        // (Given back at once only one that had only begun to rise, ten
        // metres under the ground.)
        for a in &acts {
            if let Do::Give { id } = a {
                let h = before.iter().find(|h| h.id == *id).unwrap();
                assert!(h.rise <= RISE_STEP + 1e-5, "{h:?}");
            }
        }
        // Every light that stood is still there; those ahead of the
        // player sink from where they stood, one step at a time.
        let mut sinking = 0;
        for h in before.iter().filter(|h| h.rise > RISE_STEP + 1e-5) {
            let now = lights.held().iter().find(|x| x.id == h.id).expect("kept");
            assert!(flat(now.at, h.at) < 1e-3, "{h:?} moved to {now:?}");
            if now.leaving && !h.leaving {
                assert!(h.at[2] > player[2] - 0.5, "{h:?} is behind");
                assert!((now.rise - (h.rise - RISE_STEP)).abs() < 1e-5, "{now:?}");
                sinking += 1;
            }
        }
        assert!(sinking >= 8, "{sinking}");
        // The new way's lights rise, a few a look.
        let made = acts.iter().filter(|a| matches!(a, Do::Make { .. })).count();
        assert!((1..=MAKE_A_LOOK).contains(&made));
        // On along the new way: the old ones go only after sinking.
        for i in 1..30 {
            let p = [i as f32 * 0.7, 0.0, 30.0 - i as f32 * 0.0];
            let acts = look_at(&mut lights, &straight, p);
            watch.check(&lights, &acts, p, true);
        }
        assert!(watch.given >= sinking);
    }

    #[test]
    fn a_light_behind_the_player_stays_when_the_way_changes() {
        // North along a straight way; then the next waypoint lies to the
        // east (Go here): the lights behind stay until 25 m back.
        let north = on_map_target([0.0, 0.0, 200.0], Vec::new());
        let mut east = on_map_target([100.0, 0.0, 40.0], Vec::new());
        east.waypoint = 4;
        let mut lights = Lights::default();
        for z in 0..40 {
            look_at(&mut lights, &north, [0.0, 0.0, z as f32]);
        }
        let behind: Vec<u32> = lights
            .held()
            .iter()
            .filter(|h| h.at[2] < 39.0 && h.at[2] > 17.0 && !h.leaving)
            .map(|h| h.id)
            .collect();
        assert!(!behind.is_empty());
        look_at(&mut lights, &east, [0.0, 0.0, 40.0]);
        for id in &behind {
            let h = lights.held().iter().find(|h| h.id == *id).unwrap();
            assert!(!h.leaving && h.key.is_none(), "{h:?}");
        }
        // Walking east, each sinks once it is 25 m away.
        for x in 1..60 {
            let p = [x as f32, 0.0, 40.0];
            look_at(&mut lights, &east, p);
            for h in lights.held().iter().filter(|h| behind.contains(&h.id)) {
                if flat(h.at, p) < KEEP_PAST_M - 1.0 {
                    assert!(!h.leaving, "{h:?} at {p:?}");
                }
            }
        }
    }

    #[test]
    fn counted_from_elsewhere_a_light_on_a_new_place_takes_its_number() {
        let at = |z: f32, w: u32| {
            let mut t = on_map_target([0.0, 0.0, z], Vec::new());
            t.waypoint = w;
            t
        };
        let mut lights = Lights::default();
        for _ in 0..20 {
            look_at(&mut lights, &at(100.0, 1), [0.0; 3]);
        }
        let before: Vec<Held> = lights.held().to_vec();
        assert_eq!(before.len(), 20);
        // Go here: a waypoint 30 m further on the same line. The same
        // places: the lights stand on, under new numbers.
        let acts = look_at(&mut lights, &at(130.0, 5), [0.0; 3]);
        assert!(
            !acts
                .iter()
                .any(|a| matches!(a, Do::Make { .. } | Do::Give { .. })),
            "{acts:?}"
        );
        for h in &before {
            let now = lights.held().iter().find(|x| x.id == h.id).unwrap();
            assert_eq!(now.key, h.key.map(|k| k + 10));
            assert!(!now.leaving);
        }
        // And one half a step further: no light stands on a new place;
        // they sink where they are and the new ones rise.
        let acts = look_at(&mut lights, &at(131.5, 6), [0.0; 3]);
        let made = acts.iter().filter(|a| matches!(a, Do::Make { .. })).count();
        assert_eq!(made, MAKE_A_LOOK);
        assert!(before.iter().all(|h| {
            lights
                .held()
                .iter()
                .any(|x| x.id == h.id && x.leaving && x.key.is_none())
        }));
        assert!(!acts.iter().any(|a| matches!(a, Do::Give { .. })));
    }

    #[test]
    fn delayed_drawing_retires_displaced_lights_in_place() {
        let mut lights = Lights::default();
        let t = on_map_target([0., 0., 100.], Vec::new());
        for _ in 0..20 {
            look_at(&mut lights, &t, [0.; 3]);
        }
        let side = on_map_target([2., 0., 100.], vec![[2., 0., 0.], [2., 0., 100.]]);
        let way = line(
            &side,
            [0.; 3],
            &GuideSettings {
                enabled: true,
                ..Default::default()
            },
            &Look::CLEAR,
        )
        .unwrap();
        lights.settle(&way, &Look::CLEAR);
        let acts = look_at(&mut lights, &side, [0.; 3]);
        assert!(
            acts.iter()
                .all(|a| !matches!(a,Do::Put{at,..} if at[0]>0.75))
        );
        assert!(lights.held().iter().any(|h| h.leaving));
    }

    #[test]
    fn a_place_moved_far_is_not_jumped_to() {
        let mut lights = Lights::default();
        let t = on_map_target([0.0, 0.0, 100.0], Vec::new());
        for _ in 0..20 {
            look_at(&mut lights, &t, [0.0; 3]);
        }
        // The way found anew, 0.5 m to the side: put there.
        let side = on_map_target([0.5, 0.0, 100.0], vec![[0.5, 0.0, 0.0], [0.5, 0.0, 100.0]]);
        let acts = look_at(&mut lights, &side, [0.0; 3]);
        assert!(acts.iter().all(|a| matches!(a, Do::Put { .. })), "{acts:?}");
        // 1.5 m: moved (and risen no further).
        let near = on_map_target([1.5, 0.0, 100.0], vec![[1.5, 0.0, 0.0], [1.5, 0.0, 100.0]]);
        let acts = look_at(&mut lights, &near, [0.0; 3]);
        // (The way comes in from the player at x = 0: round there.)
        let moved = acts
            .iter()
            .filter(|a| matches!(a, Do::Put { at, .. } if at[0] > 1.0 && at[0] < 3.2))
            .count();
        assert!(moved >= 15, "{acts:?}");
        // 8 m: not carried over there; the old ones sink where they
        // stand, new ones rise at the new places.
        let far = on_map_target([9.5, 0.0, 100.0], vec![[9.5, 0.0, 0.0], [9.5, 0.0, 100.0]]);
        let acts = look_at(&mut lights, &far, [0.0; 3]);
        for a in &acts {
            if let Do::Put { at, .. } = a {
                assert!(at[0] < 4.0, "jumped: {a:?}");
            }
        }
        assert_eq!(
            acts.iter().filter(|a| matches!(a, Do::Make { .. })).count(),
            MAKE_A_LOOK
        );
        assert!(lights.held().iter().filter(|h| h.leaving).count() >= 15);
    }

    #[test]
    fn the_line_s_lights_frame_failures_and_clear() {
        let t = on_map_target([0.0, 0.0, 100.0], Vec::new());
        let mut lights = Lights::default();
        let acts = look_at(&mut lights, &t, [0.0; 3]);
        assert_eq!(acts.len(), MAKE_A_LOOK);
        let Do::Make { id, .. } = acts[0] else {
            panic!()
        };
        // The game made none: tried again at the next look.
        lights.not_made(id);
        assert_eq!(lights.held().len(), MAKE_A_LOOK - 1);
        // Nothing to show and nothing held: nothing to do.
        let mut none = Lights::default();
        assert!(
            none.step([0.0; 3], FRAME, None, &Look::CLEAR, &|p| Column::new(
                p[1], None
            ))
            .is_empty()
        );
        // The way a frame behind: nothing changes.
        let mut other = t.clone();
        other.frame = "m60_43_36_00".into();
        let w = line(&other, [0.0; 3], &on(), &Look::CLEAR);
        assert!(
            lights
                .step([0.0; 3], FRAME, w.as_ref(), &Look::CLEAR, &|p| Column::new(
                    p[1], None
                ))
                .is_empty()
        );
        // Into another frame: those not on the way go at once (their
        // places are the old frame's).
        let w = line(&other, [0.0; 3], &on(), &Look::CLEAR);
        let mut moved = Lights::default();
        look_at(&mut moved, &t, [0.0; 3]);
        let n = moved.held().len();
        let mut gone = on_map_target([0.0, 0.0, 300.0], Vec::new());
        gone.frame = other.frame.clone();
        let w2 = line(&gone, [0.0; 3], &on(), &Look::CLEAR);
        let acts = moved.step([0.0; 3], &other.frame, w2.as_ref(), &Look::CLEAR, &|p| {
            Column::new(p[1], None)
        });
        assert_eq!(
            acts.iter().filter(|a| matches!(a, Do::Give { .. })).count(),
            n
        );
        drop(w);
        // Clear: every id back.
        let ids = lights.clear();
        assert_eq!(ids.len(), MAKE_A_LOOK - 1);
        assert!(lights.is_empty() && lights.frame().is_empty());
    }

    #[test]
    fn the_gap_around_the_player_opens_and_closes_by_distance() {
        let look = Look::CLEAR;
        assert_eq!(look.out(0.0), 0.0);
        assert_eq!(look.out(3.0), 0.0);
        assert!((look.out(5.0) - 0.5).abs() < 1e-6);
        assert_eq!(look.out(7.0), 1.0);
        assert_eq!(look.out(50.0), 1.0);
        let none = Look { gap: 0.0, ..look };
        assert_eq!(none.out(0.0), 1.0);
    }
}
