//! Offline experiment only. A display line with the same station numbers
//! as the original plan. No clock, player position or changing ray budget.
use codex_core::paths::Point;

fn flat(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn mix(a: Point, b: Point, t: f32) -> Point {
    std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
}

/// The even points are the original stations, odd points the half stations.
/// Use the original distances, counted back from the fixed stop, even when
/// a bend gets shorter. Call on the full immutable run, before clipping it.
/// The caller must pin both ends of every non-walk edge, all stops, seams,
/// and every station with missing provenance. An action stays straight.
///
/// `checked` must prove the *whole* new chord for the original edge index
/// in a fixed scene. Each move replaces two chords atomically. A rejected
/// proposal cannot leave half a shortcut in the result.
pub fn preview(
    points: &[Point],
    pinned: &[bool],
    mut checked: impl FnMut(usize, Point, Point) -> bool,
) -> Option<Vec<Point>> {
    if points.len() != pinned.len()
        || points.len() < 2
        || !points.iter().flatten().all(|p| p.is_finite())
    {
        return None;
    }
    let mut base = vec![points[0]];
    let mut fixed = vec![true];
    for (i, w) in points.windows(2).enumerate() {
        base.push(mix(w[0], w[1], 0.5));
        base.push(w[1]);
        fixed.push(pinned[i] && pinned[i + 1]);
        fixed.push(pinned[i + 1]);
    }
    let mut out = base.clone();
    // Work from the fixed destination. Two bounded sweeps, so advancing
    // the start cannot change the far end of the same graph suffix.
    for _ in 0..2 {
        for i in (1..out.len() - 1).rev() {
            if fixed[i] {
                continue;
            }
            let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
            let (u, v) = (flat(a, b), flat(b, c));
            if u.min(v) < 0.2 {
                continue;
            }
            // Non-uniform spacing: a straight line must not slide along itself.
            let chord = mix(a, c, u / (u + v));
            for t in [0.76, 0.38, 0.19] {
                let p = mix(b, chord, t);
                if flat(p, b) < 0.025 || flat(base[i], p) > 3.0 || flat(a, p).min(flat(p, c)) < 0.2
                {
                    continue;
                }
                if checked((i - 1) / 2, a, p) && checked(i / 2, p, c) {
                    out[i] = p;
                    break;
                }
            }
        }
    }
    Some(out)
}

/// Offline height treatment for settled lights. A sample is (floor, highest
/// checked light centre). Split at actions. Unknown samples break the filter.
/// Refuse to put a light where even the minimum clearance is unavailable.
#[cfg(test)]
fn lights(samples: &[Option<[f32; 2]>], up: f32, smooth: bool) -> Vec<Option<f32>> {
    use codex_core::line::{Column, height};
    let columns: Vec<_> = samples
        .iter()
        .map(|s| s.map(|[floor, limit]| Column { floor, limit }))
        .collect();
    (0..columns.len())
        .map(|i| height(&columns, i, up, smooth))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use codex_core::corridor::covered_by;

    const BEND: [Point; 3] = [[0., 0., 0.], [4., 0., 0.], [4., 4., 0.]];
    const FREE: [bool; 3] = [true, false, true];
    fn slab(x: f32, y: f32, z: f32, h: f32) -> [[Point; 3]; 2] {
        let [a, b, c, d] = [[x, -1., h], [y, -1., h], [y, z, h], [x, z, h]];
        [[a, b, c], [a, c, d]]
    }
    #[test]
    fn gap_and_other_floor_cannot_support_a_shortcut() {
        for other in [None, Some(2.0)] {
            let mut ground = Vec::from(slab(-1., 4., 0., 0.));
            ground.extend(slab(4., 5., 5., 0.));
            if let Some(h) = other {
                ground.extend(slab(-1., 5., 5., h));
            }
            let line = preview(&BEND, &FREE, |_, a, b| {
                covered_by(ground.iter().copied(), a, b, 0.1)
            })
            .unwrap();
            assert_eq!(line[2], BEND[1]);
        }
    }
    #[test]
    fn wall_on_second_chord_rejects_both() {
        let out = preview(&BEND, &FREE, |edge, a, b| {
            edge == 0 || (a[0] >= 4. && b[0] >= 4.)
        })
        .unwrap();
        assert_eq!(out[2], BEND[1]);
    }
    #[test]
    fn door_and_vertical_action_are_exact() {
        let mut p = BEND.to_vec();
        p.extend([[4., 4., 6.], [8., 5., 6.], [9., 9., 6.]]);
        let out = preview(&p, &[true, false, true, true, false, true], |_, _, _| true).unwrap();
        assert_ne!(out[2], p[1]);
        assert_ne!(out[8], p[4]);
        assert_eq!(
            [out[0], out[4], out[5], out[6], out[10]],
            [p[0], p[2], [4., 4., 3.], p[3], p[5]]
        );
    }
    #[test]
    fn replan_has_the_same_distant_stations_and_unknown_stays_put() {
        let p: Vec<_> = (0..10)
            .map(|i| [i as f32 * 4., (i % 2) as f32, 0.])
            .collect();
        let mut pins = [false; 10];
        pins[0] = true;
        pins[9] = true;
        let first = preview(&p, &pins, |_, _, _| true).unwrap();
        pins[1] = true;
        let again = preview(&p[1..], &pins[1..], |_, _, _| true).unwrap();
        assert_eq!(first[8..], again[6..]);
        let old = preview(&p, &pins, |_, _, _| false).unwrap();
        assert_eq!(old.into_iter().step_by(2).collect::<Vec<_>>(), p);
    }
    #[test]
    fn no_ceiling_or_floor_crossing_or_filter_across_a_break() {
        let samples = [
            Some([0., 2.]),
            Some([5., 6.]),
            Some([0., 0.4]),
            None,
            Some([3., 3.1]),
        ];
        assert_eq!(
            lights(&samples, 0.8, true),
            [Some(0.8), Some(5.15), Some(0.4), None, None]
        );
    }
}
