//! Distances along a polyline on the ground plane, with positions in
//! `[x, height, z]`. Walking paths use [`Curve::new`] and keep every
//! distinct 3D bend. Only the optional spline helpers round corners.

/// Points nearer than this to the one before are left out.
const SAME: f32 = 0.05;

/// Distance on the ground plane.
pub fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// `points` without those that repeat the one before.
fn distinct(points: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut out: Vec<[f32; 3]> = Vec::with_capacity(points.len());
    for p in points {
        if p.iter().all(|v| v.is_finite()) && out.last().is_none_or(|q| flat(*q, *p) > SAME) {
            out.push(*p);
        }
    }
    out
}

/// One point of the centripetal Catmull-Rom span from `p1` to `p2` (with
/// the neighbours `p0` and `p3`), `t` from 0 to 1. The knots are spaced by
/// the square root of the ground distance; the height goes along.
fn span(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3], t: f32) -> [f32; 3] {
    let knot = |a: [f32; 3], b: [f32; 3]| flat(a, b).sqrt().max(1e-3);
    let t0 = 0.0;
    let t1 = t0 + knot(p0, p1);
    let t2 = t1 + knot(p1, p2);
    let t3 = t2 + knot(p2, p3);
    let u = t1 + (t2 - t1) * t;
    let mix = |a: [f32; 3], b: [f32; 3], ta: f32, tb: f32| lerp(a, b, (u - ta) / (tb - ta));
    let a1 = mix(p0, p1, t0, t1);
    let a2 = mix(p1, p2, t1, t2);
    let a3 = mix(p2, p3, t2, t3);
    let b1 = mix(a1, a2, t0, t2);
    let b2 = mix(a2, a3, t1, t3);
    mix(b1, b2, t1, t2)
}

/// The way through `points` as a smooth line: a point about every `fine`
/// metres, every given point among them. Fewer than three points (a
/// straight hop) come back as they are.
pub fn smooth(points: &[[f32; 3]], fine: f32) -> Vec<[f32; 3]> {
    let p = distinct(points);
    if p.len() < 3 {
        return p;
    }
    let fine = fine.max(0.05);
    let n = p.len();
    let mut out = Vec::with_capacity(n * 4);
    out.push(p[0]);
    for i in 0..n - 1 {
        // Past the ends the neighbour is the mirror image of the next
        // point, so the line leaves and arrives straight.
        let mirror =
            |a: [f32; 3], b: [f32; 3]| [2.0 * a[0] - b[0], 2.0 * a[1] - b[1], 2.0 * a[2] - b[2]];
        let p0 = if i == 0 { mirror(p[0], p[1]) } else { p[i - 1] };
        let p3 = if i + 2 < n {
            p[i + 2]
        } else {
            mirror(p[n - 1], p[n - 2])
        };
        let steps = (flat(p[i], p[i + 1]) / fine).ceil().clamp(1.0, 400.0) as usize;
        for k in 1..=steps {
            out.push(if k == steps {
                p[i + 1]
            } else {
                span(p0, p[i], p[i + 1], p3, k as f32 / steps as f32)
            });
        }
    }
    out
}

/// A line of points with the metres along it (on the ground plane) at
/// each.
#[derive(Clone, Debug, Default)]
pub struct Curve {
    points: Vec<[f32; 3]>,
    along: Vec<f32>,
}

impl Curve {
    pub fn new(points: &[[f32; 3]]) -> Curve {
        // Never join across invalid coordinates or discard a short bend
        // or vertical transition in a graph-backed walking run.
        let mut points: Vec<_> = points
            .iter()
            .copied()
            .take_while(|p| p.iter().all(|v| v.is_finite()))
            .collect();
        points.dedup();
        let mut along = Vec::with_capacity(points.len());
        let mut s = 0.0;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                s += flat(points[i - 1], *p);
            }
            along.push(s);
        }
        Curve { points, along }
    }

    /// The smooth line through `points` ([`smooth`]).
    pub fn through(points: &[[f32; 3]], fine: f32) -> Curve {
        Curve::new(&smooth(points, fine))
    }

    /// [`Curve::through`], and for every point given (those that repeat
    /// the one before left out): the metres to it along the straight
    /// hops, and along the smooth line (which goes through it).
    pub fn through_knots(points: &[[f32; 3]], fine: f32) -> (Curve, Vec<[f32; 2]>) {
        let curve = Curve::through(points, fine);
        let given = distinct(points);
        let mut knots = Vec::with_capacity(given.len());
        let mut straight = 0.0;
        let mut j = 0;
        for (i, p) in given.iter().enumerate() {
            if i > 0 {
                straight += flat(given[i - 1], *p);
            }
            while j < curve.points.len() && curve.points[j] != *p {
                j += 1;
            }
            let Some(s) = curve.along.get(j) else { break };
            knots.push([straight, *s]);
        }
        (curve, knots)
    }

    pub fn len(&self) -> f32 {
        self.along.last().copied().unwrap_or(0.0)
    }

    pub fn is_empty(&self) -> bool {
        self.points.len() < 2
    }

    /// The point `s` metres along (the ends beyond them).
    pub fn at(&self, s: f32) -> [f32; 3] {
        match self.points.len() {
            0 => [0.0; 3],
            1 => self.points[0],
            n => {
                let s = s.clamp(0.0, self.len());
                let i = self.along.partition_point(|a| *a < s).clamp(1, n - 1);
                let l = self.along[i] - self.along[i - 1];
                let t = if l > f32::EPSILON {
                    ((s - self.along[i - 1]) / l).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                lerp(self.points[i - 1], self.points[i], t)
            }
        }
    }

    /// How far along the line the point nearest to `p` is (on the ground
    /// plane), and how far from `p` that point is.
    pub fn nearest(&self, p: [f32; 3]) -> (f32, f32) {
        let mut best = (0.0, f32::INFINITY);
        for i in 1..self.points.len() {
            let (a, b) = (self.points[i - 1], self.points[i]);
            let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
            let l2 = dx * dx + dz * dz;
            let t = if l2 > f32::EPSILON {
                (((p[0] - a[0]) * dx + (p[2] - a[2]) * dz) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = flat(lerp(a, b, t), p);
            if d < best.1 {
                best = (
                    self.along[i - 1] + (self.along[i] - self.along[i - 1]) * t,
                    d,
                );
            }
        }
        if self.points.len() == 1 {
            best = (0.0, flat(self.points[0], p));
        }
        best
    }

    /// The line's direction at `s`: radians clockwise from north (+z), and
    /// its slope upwards, taken over `over` metres around `s`.
    pub fn heading(&self, s: f32, over: f32) -> (f32, f32) {
        let h = (over / 2.0).max(0.05);
        let (a, b) = (self.at(s - h), self.at(s + h));
        let run = flat(a, b);
        if run <= 1e-4 {
            return (0.0, 0.0);
        }
        (
            (b[0] - a[0]).atan2(b[2] - a[2]),
            ((b[1] - a[1]) / run).atan(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    /// The turn (radians) between two legs of a polyline at each inner
    /// point.
    fn turns(p: &[[f32; 3]]) -> Vec<f32> {
        p.windows(3)
            .map(|w| {
                let a = (w[1][0] - w[0][0]).atan2(w[1][2] - w[0][2]);
                let b = (w[2][0] - w[1][0]).atan2(w[2][2] - w[1][2]);
                let d = (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                d.abs()
            })
            .collect()
    }

    #[test]
    fn a_straight_way_stays_straight_and_two_points_stay_as_they_are() {
        let two = [[0.0, 1.0, 0.0], [0.0, 2.0, 10.0]];
        assert_eq!(smooth(&two, 0.5), two.to_vec());
        let line = [
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 7.0],
            [0.0, 0.0, 30.0],
            [0.0, 0.0, 31.0],
        ];
        let s = smooth(&line, 0.5);
        assert!(s.len() > 40);
        assert!(s.iter().all(|p| p[0].abs() < 1e-4 && p[1].abs() < 1e-4));
        assert!(s.windows(2).all(|w| w[1][2] > w[0][2]), "never backwards");
        // Repeated and broken points are left out.
        let messy = [
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [f32::NAN, 0.0, 1.0],
            [0.0, 0.0, 5.0],
        ];
        assert_eq!(smooth(&messy, 0.5).len(), 2);
        assert!(smooth(&[], 0.5).is_empty());
    }

    #[test]
    fn a_corner_is_rounded_and_every_given_point_is_on_the_line() {
        // North 20 m, east 20 m, north again: two right angles.
        let path = [
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 20.0],
            [20.0, 2.0, 20.0],
            [20.0, 2.0, 40.0],
        ];
        let s = smooth(&path, 0.5);
        for p in &path {
            assert!(s.iter().any(|q| flat(*p, *q) < 1e-3), "{p:?}");
        }
        // No step turns by more than a little: the right angle is spread
        // over the points around it.
        let sharpest = turns(&s).into_iter().fold(0.0, f32::max);
        assert!(sharpest < 0.5, "{sharpest}");
        // It does not stray far from the corners' legs, and heights stay
        // between those given.
        for q in &s {
            assert!(
                q[0] > -3.0 && q[0] < 23.0 && q[2] > -1.0 && q[2] < 41.0,
                "{q:?}"
            );
            assert!(q[1] > -0.5 && q[1] < 2.5, "{q:?}");
        }
        // A switchback (there and back 4 m beside) has no loop: the line
        // is not much longer than the legs.
        let back = [
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 30.0],
            [4.0, 0.0, 30.0],
            [4.0, 0.0, 0.0],
        ];
        let c = Curve::through(&back, 0.25);
        assert!(c.len() > 58.0 && c.len() < 75.0, "{}", c.len());
    }

    #[test]
    fn hard_anchors_keep_short_bends_and_vertical_landings() {
        let points = [[0., 0., 0.], [0.01, 0., 0.], [0.01, 8., 0.], [0.01, 8., 1.]];
        let c = Curve::new(&points);
        assert_eq!(c.points, points);
        assert_eq!(c.at(0.51), [0.01, 8., 0.5]);
    }

    #[test]
    fn a_curve_is_measured_along_the_ground() {
        let c = Curve::new(&[[0.0, 0.0, 0.0], [0.0, 5.0, 10.0], [10.0, 5.0, 10.0]]);
        assert!((c.len() - 20.0).abs() < 1e-4 && !c.is_empty());
        assert_eq!(c.at(5.0), [0.0, 2.5, 5.0]);
        assert_eq!(c.at(15.0), [5.0, 5.0, 10.0]);
        assert_eq!(c.at(-3.0), [0.0, 0.0, 0.0]);
        assert_eq!(c.at(99.0), [10.0, 5.0, 10.0]);
        // The nearest point: beside the first leg, and past the end.
        let (s, d) = c.nearest([2.0, 0.0, 4.0]);
        assert!((s - 4.0).abs() < 1e-4 && (d - 2.0).abs() < 1e-4);
        let (s, d) = c.nearest([14.0, 0.0, 10.0]);
        assert!((s - 20.0).abs() < 1e-4 && (d - 4.0).abs() < 1e-4);
        // Heading: north and rising on the first leg, east and level on
        // the second.
        let (yaw, slope) = c.heading(5.0, 1.0);
        assert!(yaw.abs() < 1e-4 && (slope - 0.5f32.atan()).abs() < 1e-4);
        let (yaw, slope) = c.heading(15.0, 1.0);
        assert!((yaw - FRAC_PI_2).abs() < 1e-4 && slope.abs() < 1e-4);
        assert!(Curve::new(&[]).is_empty() && Curve::new(&[]).len() == 0.0);
    }
}
