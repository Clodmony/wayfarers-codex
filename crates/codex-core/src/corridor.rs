//! Walk refinement in map metres [east, south, height]. Each request is
//! one uninterrupted walk in one world state. Its caller splits out
//! actions and owns the set of tiles and surfaces admitted for this walk.
mod footprint;
use crate::paths::Point;
pub use footprint::footprint_by;
use std::collections::{BinaryHeap, HashMap};

/// Movement limits measured for one body and mode. No game defaults are
/// assumed. Pitch is the maximum distance between support checks.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub radius: f32,
    pub height: f32,
    pub step: f32,
    pub min_up: f32,
    pub pitch: f32,
    /// Maximum vertical error between a proposed point and its floor.
    pub tolerance: f32,
}

/// A verified floor in the active world, with the upward component of
/// its unit normal. Vertical walls and undersides are never floors.
#[derive(Clone, Copy, Debug)]
pub struct Floor {
    pub height: f32,
    pub up: f32,
}

pub trait Surface {
    /// Closest active support to the requested height. Missing, ambiguous
    /// and uncalibrated data return None. Never select the top floor by XY.
    fn floor(&self, point: Point, tolerance: f32) -> Option<Floor>;
    /// Continuous sweep of the upright body, including head and sides.
    fn clear(&self, from: Point, to: Point, radius: f32, height: f32) -> bool;
    /// The full span stays in the allowed surface or verified extension.
    /// This check is also made on lanes beside the centre of the walk.
    fn covered(&self, from: Point, to: Point) -> bool;
    /// Prove area coverage between the sample lanes and at both caps.
    fn footprint(&self, from: Point, to: Point, radius: f32) -> bool;
    /// Side lanes can use verified adjacent ground without licensing a
    /// shortcut by the centre of the walk.
    fn covered_side(&self, from: Point, to: Point) -> bool {
        self.covered(from, to)
    }
}

fn flat(a: Point, b: Point) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn mix(a: Point, b: Point, t: f32) -> Point {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Intersect a span with the three side planes of a triangle and a
/// tolerance band around its surface. Parameter t runs from 0 to 1.
/// Compute after promotion so small gaps survive large world offsets.
fn interval(tri: [Point; 3], a: Point, b: Point, tolerance: f32) -> Option<(f64, f64)> {
    let [p, q, r] = tri.map(|v| v.map(f64::from));
    let cross = |x: [f64; 3], y: [f64; 3], z: [f64; 3]| {
        (y[0] - x[0]) * (z[1] - x[1]) - (y[1] - x[1]) * (z[0] - x[0])
    };
    let den = cross(p, q, r);
    if !den.is_finite() || den.abs() < 1e-10 {
        return None;
    }
    let planes = |v: Point| {
        let v = v.map(f64::from);
        let u = cross(q, r, v) / den;
        let w = cross(r, p, v) / den;
        let h = cross(p, q, v) / den;
        let err = v[2] - (u * p[2] + w * q[2] + h * r[2]);
        [
            u,
            w,
            h,
            f64::from(tolerance) - err,
            f64::from(tolerance) + err,
        ]
    };
    let (mut lo, mut hi) = (0f64, 1f64);
    for (x, y) in planes(a).into_iter().zip(planes(b)) {
        if !x.is_finite() || !y.is_finite() || (x < 0. && y < 0.) {
            return None;
        }
        if x < 0. {
            lo = lo.max(x / (x - y))
        }
        if y < 0. {
            hi = hi.min(x / (x - y))
        }
    }
    (lo <= hi).then_some((lo, hi))
}

/// Does the union of the admitted supporting triangles cover the whole
/// span at the requested height? Feed only local triangles in the
/// reachable region. A seam cannot be bridged by a polling interval.
pub fn covered_by(
    triangles: impl IntoIterator<Item = [Point; 3]>,
    a: Point,
    b: Point,
    tolerance: f32,
) -> bool {
    if !tolerance.is_finite() || tolerance < 0. {
        return false;
    }
    let mut spans: Vec<_> = triangles
        .into_iter()
        .filter_map(|tri| interval(tri, a, b, tolerance))
        .collect();
    spans.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));
    let mut end = 0f64;
    for (lo, hi) in spans {
        if lo > end + 1e-12 {
            return false;
        }
        end = end.max(hi);
        if end >= 1. {
            return true;
        }
    }
    false
}

impl Profile {
    fn valid(&self) -> bool {
        [
            self.radius,
            self.height,
            self.step,
            self.min_up,
            self.pitch,
            self.tolerance,
        ]
        .iter()
        .all(|v| v.is_finite() && *v > 0.)
            && self.min_up <= 1.
            && self.step < self.height
            && self.pitch <= self.radius
    }

    fn foot(&self, ground: &impl Surface, p: Point, tolerance: f32) -> Option<Point> {
        let f = ground.floor(p, tolerance)?;
        (f.up >= self.min_up && f.up <= 1. && (f.height - p[2]).abs() <= tolerance)
            .then_some([p[0], p[1], f.height])
    }

    /// Both endpoints must be on the same continuous walking surface.
    /// Sweep between *actual* supports as well as testing the emitted
    /// chord, so a low ceiling above a rise cannot hide between samples.
    pub fn supported(&self, ground: &impl Surface, a: Point, b: Point) -> bool {
        if !self.valid() || !a.into_iter().chain(b).all(f32::is_finite) {
            return false;
        }
        let dist = flat(a, b);
        let n = (dist / self.pitch).ceil().max(1.);
        if n > 4096.
            || (dist < 0.001 && (a[2] - b[2]).abs() > 0.001)
            || !ground.clear(a, b, self.radius, self.height)
        {
            return false;
        }
        let n = n as usize;
        // Include the front and rear cap at each end. A centreline on
        // an edge is insufficient even if the obstruction sweep passes.
        let r = self.radius;
        let d = r * std::f32::consts::FRAC_1_SQRT_2;
        for [x, y] in [
            [0., 0.],
            [r, 0.],
            [-r, 0.],
            [0., r],
            [0., -r],
            [d, d],
            [d, -d],
            [-d, d],
            [-d, -d],
        ] {
            let offset = |p: Point| [p[0] + x, p[1] + y, p[2]];
            let centre = x == 0. && y == 0.;
            let covered = if centre {
                ground.covered(a, b)
            } else {
                ground.covered_side(offset(a), offset(b))
            };
            if !covered {
                return false;
            }
            let tolerance = if centre { self.tolerance } else { self.step };
            let mut prev: Option<Point> = None;
            for i in 0..=n {
                let p = offset(mix(a, b, i as f32 / n as f32));
                let Some(q) = self.foot(ground, p, tolerance) else {
                    return false;
                };
                if let Some(last) = prev
                    && ((last[2] - q[2]).abs() > self.step
                        || (centre && !ground.clear(last, q, self.radius, self.height)))
                {
                    return false;
                }
                prev = Some(q);
            }
        }
        ground.footprint(a, b, r)
    }
}

/// The returned prefix stops *before* an unsupported span. The caller
/// may try a different corridor, or present this as an incomplete walk.
#[derive(Debug, PartialEq)]
pub struct Walk {
    pub points: Vec<Point>,
    pub complete: bool,
}

/// A local repair search bounded both spatially and by work. Height is
/// part of every key, so a bridge and the ground beneath it never merge.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub margin: f32,
    pub expansions: usize,
}

type Cell = (i32, i32, i32);

impl Profile {
    fn detour(
        &self,
        ground: &impl Surface,
        a: Point,
        b: Point,
        budget: &mut Budget,
    ) -> Option<Vec<Point>> {
        if !budget.margin.is_finite() || budget.margin <= 0. || budget.expansions == 0 {
            return None;
        }
        let pitch = self.pitch;
        let key = |x, y, h: f32| (x, y, (h * 1000.).round() as i32);
        let start = key(0, 0, a[2]);
        let mut open = BinaryHeap::new();
        let mut seen = HashMap::new();
        seen.insert(start, (0f32, a, None::<Cell>));
        open.push((std::cmp::Reverse(0u32), start, 0u32));
        while let Some((_, here, cost)) = open.pop() {
            let (g, p, _) = seen[&here];
            if g.to_bits() != cost {
                continue;
            }
            budget.expansions = budget.expansions.checked_sub(1)?;
            if flat(p, b) <= 1.5 * pitch && self.supported(ground, p, b) {
                let mut path = vec![b];
                let mut at = Some(here);
                while let Some(node) = at {
                    let (_, q, parent) = seen[&node];
                    if path.last() != Some(&q) {
                        path.push(q)
                    }
                    at = parent;
                }
                path.reverse();
                return Some(path);
            }
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (x, y) = (here.0 + dx, here.1 + dy);
                    let at = [a[0] + x as f32 * pitch, a[1] + y as f32 * pitch, p[2]];
                    if (0..2).any(|i| {
                        at[i] < a[i].min(b[i]) - budget.margin
                            || at[i] > a[i].max(b[i]) + budget.margin
                    }) {
                        continue;
                    }
                    let Some(q) = self.foot(ground, at, self.step) else {
                        continue;
                    };
                    let next = key(x, y, q[2]);
                    let cost = g + flat(p, q).hypot(q[2] - p[2]);
                    if seen.get(&next).is_some_and(|(best, _, _)| *best <= cost)
                        || !self.supported(ground, p, q)
                    {
                        continue;
                    }
                    seen.insert(next, (cost, q, Some(here)));
                    let lower = cost + flat(q, b).hypot(q[2] - b[2]);
                    open.push((std::cmp::Reverse(lower.to_bits()), next, cost.to_bits()));
                }
            }
        }
        None
    }

    /// Refine guide points or portal centres, checking every shortcut.
    /// Actions are deliberately outside this API. Separate calls preserve
    /// their approach and landing even on a perfectly straight route.
    pub fn walk(&self, ground: &impl Surface, points: &[Point], mut budget: Budget) -> Walk {
        let mut result = Walk {
            points: vec![],
            complete: false,
        };
        if !self.valid() {
            return result;
        }
        for &p in points {
            if !p.into_iter().all(f32::is_finite) {
                return result;
            }
            let Some(q) = self.foot(ground, p, self.tolerance) else {
                return result;
            };
            let Some(&prev) = result.points.last() else {
                if !self.supported(ground, q, q) {
                    return result;
                }
                result.points.push(q);
                continue;
            };
            if prev == q {
                continue;
            }
            if self.supported(ground, prev, q) {
                result.points.push(q);
            } else if let Some(repair) = self.detour(ground, prev, q, &mut budget) {
                result.points.extend_from_slice(&repair[1..]);
            } else {
                return result;
            }
        }
        result.complete = !result.points.is_empty();
        // Bound visibility attempts even on a winding repair. The next
        // raw segment is already checked and always available.
        let mut index = 0;
        let raw = std::mem::take(&mut result.points);
        while index < raw.len() {
            result.points.push(raw[index]);
            index = ((index + 2)..raw.len().min(index + 33))
                .rev()
                .find(|&i| self.supported(ground, raw[index], raw[i]))
                .unwrap_or(index + 1);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BODY: Profile = Profile {
        radius: 0.25,
        height: 1.8,
        step: 0.3,
        min_up: 0.75,
        pitch: 0.25,
        tolerance: 0.18,
    };
    const LIMIT: Budget = Budget {
        margin: 3.,
        expansions: 800,
    };

    #[derive(Default)]
    struct Room {
        walls: Vec<[f32; 4]>,
        bridge: Option<f32>,
        seam: bool,
        ceiling: Option<f32>,
        drop: bool,
        overpass: bool,
        steep: bool,
    }
    impl Surface for Room {
        fn floor(&self, p: Point, _: f32) -> Option<Floor> {
            if self.bridge.is_some_and(|width| p[1].abs() > width / 2.) {
                return None;
            }
            let height = if self.drop && p[0] >= 0. {
                -22.
            } else if self.overpass && p[2] > 2. {
                4.
            } else {
                0.
            };
            Some(Floor {
                height,
                up: if self.steep { 0.6 } else { 1. },
            })
        }
        fn clear(&self, a: Point, b: Point, r: f32, h: f32) -> bool {
            if self.ceiling.is_some_and(|z| z <= a[2].max(b[2]) + h) {
                return false;
            }
            !self.walls.iter().any(|wall| {
                let (mut enter, mut exit) = (0f32, 1f32);
                for axis in 0..2 {
                    let (lo, hi) = (wall[axis] - r, wall[axis + 2] + r);
                    let d = b[axis] - a[axis];
                    if d == 0. {
                        if a[axis] < lo || a[axis] > hi {
                            return false;
                        }
                    } else {
                        let x = (lo - a[axis]) / d;
                        let y = (hi - a[axis]) / d;
                        enter = enter.max(x.min(y));
                        exit = exit.min(x.max(y));
                    }
                }
                enter <= exit
            })
        }
        fn footprint(&self, a: Point, b: Point, r: f32) -> bool {
            !self.seam || a[0].max(b[0]) + r <= 0. || a[0].min(b[0]) - r >= 0.25
        }
        fn covered(&self, a: Point, b: Point) -> bool {
            !self.seam || a[0].max(b[0]) <= 0. || a[0].min(b[0]) >= 0.25
        }
    }
    const ACROSS: [Point; 2] = [[-2., 0., 0.], [2., 0., 0.]];
    #[test]
    fn thin_wall_is_walked_around_or_stops_the_run() {
        let room = Room {
            walls: vec![[0.04, -0.5, 0.05, 0.5]],
            ..Room::default()
        };
        let path = BODY.walk(&room, &ACROSS, LIMIT);
        assert!(path.complete && path.points.len() >= 3, "{path:?}");
        assert!(
            path.points
                .windows(2)
                .all(|w| BODY.supported(&room, w[0], w[1]))
        );
        let stop = BODY.walk(
            &room,
            &ACROSS,
            Budget {
                expansions: 1,
                ..LIMIT
            },
        );
        assert_eq!(
            stop,
            Walk {
                points: vec![ACROSS[0]],
                complete: false
            }
        );
    }
    #[test]
    fn bridge_needs_room_for_both_feet_and_the_head() {
        let mut room = Room {
            bridge: Some(0.48),
            ..Room::default()
        };
        assert!(BODY.walk(&room, &ACROSS, LIMIT).points.is_empty());
        room.bridge = Some(0.75);
        assert!(BODY.walk(&room, &ACROSS, LIMIT).complete);
        room.ceiling = Some(1.79);
        assert!(BODY.walk(&room, &ACROSS, LIMIT).points.is_empty());
    }
    #[test]
    fn switchback_preserves_both_bends() {
        let room = Room {
            walls: vec![[0., -3., 0.05, 0.7], [1., -0.7, 1.05, 3.]],
            ..Room::default()
        };
        let path = BODY.walk(&room, &ACROSS, LIMIT);
        assert!(path.complete && path.points.len() >= 4, "{path:?}");
        assert!(path.points.iter().any(|p| p[1] > 0.9));
        assert!(path.points.iter().any(|p| p[1] < -0.9));
    }
    #[test]
    fn tiny_gap_cannot_hide_between_samples_or_under_an_overpass() {
        let rect = |x, y, z| {
            let a = [x, -1., z];
            let b = [x, 1., z];
            let c = [y, 1., z];
            let d = [y, -1., z];
            [[a, b, c], [a, d, c]]
        };
        let (a, b) = ([6000., 0., 0.], [6002., 0., 0.]);
        let left = rect(6000., 6001., 0.);
        let right = rect(6001.002, 6002., 0.);
        let upper = rect(6000., 6002., 4.);
        let parts = left.into_iter().chain(right).chain(upper);
        assert!(!covered_by(parts.clone(), a, b, 0.1));
        assert!(!covered_by(parts.clone(), b, a, 0.1));
        let patch = rect(6001., 6001.002, 0.);
        assert!(covered_by(parts.chain(patch), a, b, 0.1));
        assert!(covered_by(upper, [6001., 0., 4.], [6001., 0., 4.], 0.01));
        assert!(!covered_by(upper, a, b, 0.1));
    }

    #[test]
    fn quarter_metre_seam_requires_continuous_coverage() {
        let room = Room {
            seam: true,
            ..Room::default()
        };
        assert!(!BODY.walk(&room, &ACROSS, LIMIT).complete);
    }
    #[test]
    fn overpass_is_never_an_exit_onto_the_lower_road() {
        let room = Room {
            overpass: true,
            ..Room::default()
        };
        let upper = ACROSS.map(|[x, y, _]| [x, y, 4.]);
        assert_eq!(BODY.walk(&room, &upper, LIMIT).points, upper);
        assert!(!BODY.walk(&room, &[upper[0], ACROSS[1]], LIMIT).complete);
        assert!(BODY.walk(&room, &ACROSS, LIMIT).complete);
    }
    #[test]
    fn false_descent_and_unwalkable_slopes_are_rejected() {
        let room = Room {
            drop: true,
            ..Room::default()
        };
        let path = BODY.walk(&room, &[ACROSS[0], [2., 0., -22.]], LIMIT);
        assert!(!path.complete);
        assert_eq!(path.points, [ACROSS[0]]);
        let steep = Room {
            steep: true,
            ..Room::default()
        };
        assert!(BODY.walk(&steep, &ACROSS, LIMIT).points.is_empty());
    }
}
