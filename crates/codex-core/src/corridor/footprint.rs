//! Prove area coverage between the centre and side lanes, including
//! the caps of the body. All clipping is in double precision.
use super::Point;
type Vertex = [f64; 3];
type Polygon = Vec<Vertex>;

fn cross(a: Vertex, b: Vertex, p: Vertex) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

// Drop only roundoff and zero-area edges shared by adjacent triangles.
fn area(poly: &Polygon) -> bool {
    poly.windows(2)
        .any(|w| cross(poly[0], w[0], w[1]).abs() > 1e-12)
}

fn split(poly: Polygon, side: impl Fn(Vertex) -> f64) -> (Polygon, Polygon) {
    let mut inside = Vec::new();
    let mut outside = Vec::new();
    let mut a = *poly.last().unwrap();
    let mut x = side(a);
    for b in poly {
        let y = side(b);
        if (x > 0. && y < 0.) || (x < 0. && y > 0.) {
            let t = x / (x - y);
            let p = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
            inside.push(p);
            outside.push(p);
        }
        if y >= 0. {
            inside.push(b);
        }
        if y <= 0. {
            outside.push(b);
        }
        a = b;
        x = y;
    }
    (inside, outside)
}

/// Subtract each admissible triangle from a swept rectangle. A retained
/// fragment has no support. A nearby floor is only admissible where the
/// height of its plane agrees with that part of the sweep.
pub fn footprint_by(
    triangles: impl IntoIterator<Item = [Point; 3]>,
    a: Point,
    b: Point,
    radius: f32,
    tolerance: f32,
) -> bool {
    if !a
        .into_iter()
        .chain(b)
        .chain([radius, tolerance])
        .all(f32::is_finite)
        || radius <= 0.
        || tolerance < 0.
    {
        return false;
    }
    let a = a.map(f64::from);
    let b = b.map(f64::from);
    let radius = f64::from(radius);
    let band = f64::from(tolerance);
    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
    let [x, y] = if length > 0. {
        [(b[0] - a[0]) / length, (b[1] - a[1]) / length]
    } else {
        if a[2] != b[2] {
            return false;
        }
        [1., 0.]
    };
    // End caps at the end heights. Between them the reference height
    // follows the proposed chord. The square caps enclose round feet.
    let section = |p: Vertex, offset: f64| {
        [-radius, radius].map(|w| [p[0] + x * offset - y * w, p[1] + y * offset + x * w, p[2]])
    };
    let mut rest = Vec::new();
    for (left, right) in [
        (section(a, -radius), section(a, 0.)),
        (section(a, 0.), section(b, 0.)),
        (section(b, 0.), section(b, radius)),
    ] {
        let poly = vec![left[0], left[1], right[1], right[0]];
        if area(&poly) {
            rest.push(poly);
        }
    }
    if rest.is_empty() {
        return false;
    }
    let mut budget = 65536usize;
    for tri in triangles {
        let [p, q, r] = tri.map(|v| v.map(f64::from));
        let den = cross(p, q, r);
        if !den.is_finite()
            || den.abs() < 1e-10
            || ![p, q, r].into_iter().flatten().all(f64::is_finite)
        {
            continue;
        }
        let plane = |v| {
            let u = cross(q, r, v) / den;
            let w = cross(r, p, v) / den;
            let t = cross(p, q, v) / den;
            let e = v[2] - (p[2] * u + q[2] * w + r[2] * t);
            [u, w, t, band - e, band + e]
        };
        let mut next = Vec::new();
        for mut fragment in rest {
            if fragment.len() > budget {
                return false;
            }
            budget -= fragment.len();
            for i in 0..5 {
                let test = |v| plane(v)[i];
                // A coplanar face on a band boundary is admissible.
                if fragment.iter().all(|&v| test(v) >= 0.) {
                    continue;
                }
                let (kept, out) = split(fragment, test);
                if area(&out) {
                    next.push(out);
                }
                if !area(&kept) {
                    break;
                }
                fragment = kept;
            }
        }
        if next.is_empty() {
            return true;
        }
        rest = next;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    fn strip(y: f32, z: f32, h: f32) -> [[Point; 3]; 2] {
        let [a, b, c, d] = [[-3., y, h], [3., y, h], [3., z, h], [-3., z, h]];
        [[a, b, c], [a, c, d]]
    }

    #[test]
    fn holes_between_the_nine_lanes_do_not_support_the_body() {
        let a = [-1., 0., 0.];
        let b = [1., 0., 0.];
        let test = |tris: Vec<_>| footprint_by(tris, a, b, 0.25, 0.15);
        let floor = [strip(-2., 0.08, 0.), strip(0.09, 2., 0.)].concat();
        assert!(!test(floor.clone()));
        assert!(!test(
            [floor.clone(), strip(0.08, 0.09, -5.).to_vec()].concat()
        ));
        assert!(test([floor, strip(0.08, 0.09, 0.).to_vec()].concat()));
        assert!(!footprint_by(strip(-1., 0.23, 0.), a, a, 0.25, 0.15));
        assert!(footprint_by(strip(-1., 1., 0.), a, a, 0.25, 0.15));
    }

    #[test]
    fn slopes_crossing_a_seam_are_checked_in_both_directions() {
        let floor = strip(-3., 3., 0.).map(|t| t.map(|[x, y, _]| [5000. + x, 7000. + y, x * 0.25]));
        let a = [4999., 6999., -0.25];
        let b = [5001., 7001., 0.25];
        assert!(footprint_by(floor, a, b, 0.25, 0.15));
        assert!(footprint_by(floor, b, a, 0.25, 0.15));
        assert!(!footprint_by(floor, b, a, 0.25, 0.02));
        assert!(!footprint_by(floor, a, [4999., 6999., 2.], 0.25, 0.15));
    }
}
