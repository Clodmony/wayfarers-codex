//! The grace light: the way to the next waypoint from where the player
//! stands, which its lights ([`crate::flow`], [`crate::line`]) lead along,
//! and how far the day has come.
//!
//! Nothing here touches the game.

use crate::guide::GuideTarget;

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
    let first = Stretch { points, offset: 0. };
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
        Some(Stretch { points, offset })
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
