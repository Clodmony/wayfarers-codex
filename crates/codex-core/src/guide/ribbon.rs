//! Experimental ground strip along the current walk, in frame coordinates.

use std::collections::HashMap;

use super::{GuideSettings, GuideTarget, Shape, flat};

type Point = [f32; 3];
const REACH: f32 = 20.;

// The look, in one place for a later setting: a see-through band in the
// chosen colour with a narrow, stronger and paler core along it.
/// Half the width of the whole strip, and of the core (metres).
const HALF_WIDTH: f32 = 0.15;
const CORE_HALF_WIDTH: f32 = 0.05;
/// Opacity of the band beside the core, and of the core.
const BAND_ALPHA: f32 = 0.55;
const CORE_ALPHA: f32 = 0.9;
/// How far the core's colour is from the chosen one towards white (0 to 1).
const CORE_WHITE: f32 = 0.35;
/// Metres over which the strip fades in at its start and out at its end.
const FADE_IN: f32 = 0.5;
const FADE_OUT: f32 = 2.0;
/// Height above the floor. Grass has no collision, so the rays cannot tell
/// it from bare floor: one value for both.
const LIFT: f32 = 0.09;

const STEP: f32 = 0.25;
const MAX_ROWS: usize = 96; // At most 288 floor probes per frame.
/// Rows in a row without support (about 1 m) before the floor is no longer
/// expected to follow from the last one: the strip then starts afresh.
const MAX_MISS: usize = 4;
/// Rows in a row without support before the strip ends (about 3 m).
const MAX_GAP: usize = 12;
/// The floor may leave the path's straight line between two nodes this far.
const DRIFT: f32 = 2.0;
/// An edge this far above or below the centre is narrowed to the centre.
const EDGE: f32 = 0.09;

struct Row {
    s: f32,
    /// The path's own height, and the floor found under the centre.
    path: f32,
    floor: f32,
    // Left edge, centre, right edge.
    points: [Point; 3],
}

/// Why a row was left out.
#[derive(Clone, Copy, PartialEq)]
enum Miss {
    /// Something stands above the expected floor: the strip passes under it.
    Above,
    /// No floor, or one too low: the strip must not span it.
    Hole,
}

fn normal(a: Point, b: Point) -> [f32; 2] {
    let d = flat(a, b);
    [(a[2] - b[2]) / d, (b[0] - a[0]) / d]
}

/// The row at `p`, checked against the last supported floor, not the path's
/// straight line: `skipped` rows since then widen what it may have risen.
fn supported(
    p: Point,
    side: [f32; 2],
    s: f32,
    prev: Option<&Row>,
    skipped: usize,
    start: f32,
    floor: &mut impl FnMut(Point) -> Option<f32>,
) -> Result<Row, Miss> {
    let expected = prev.map_or(start, |last| last.floor + (p[1] - last.path));
    let mid = floor([p[0], expected, p[2]])
        .filter(|h| h.is_finite())
        .ok_or(Miss::Hole)?;
    let wider = 0.1 * skipped as f32;
    let (off, rise) = match prev {
        Some(_) => ((0.22 + wider).min(0.5), (0.30 + wider).min(0.6)),
        None => (0.75, f32::MAX),
    };
    let climbed = prev.map_or(0., |last| mid - last.floor);
    if (mid - p[1]).abs() > DRIFT || (mid - expected).abs() > off || climbed.abs() > rise {
        return Err(if mid > expected {
            Miss::Above
        } else {
            Miss::Hole
        });
    }
    let mut points = [[p[0], mid + LIFT, p[2]]; 3];
    for i in [0, 2] {
        let k = (1. - i as f32) * HALF_WIDTH;
        let q = [p[0] + side[0] * k, mid, p[2] + side[1] * k];
        points[i] = match floor(q).filter(|h| (h - mid).abs() <= EDGE) {
            Some(hit) => [q[0], hit + LIFT, q[2]],
            // Beside a wall, a plant or a ledge: stay by the centre.
            None => [
                p[0] + side[0] * k * 0.25,
                mid + LIFT,
                p[2] + side[1] * k * 0.25,
            ],
        };
    }
    Ok(Row {
        s,
        path: p[1],
        floor: mid,
        points,
    })
}

/// Distances along one path segment to sample. They are counted from the
/// segment's fixed end (`anchor`), so that they, and the floor found there,
/// stay the same while the character walks.
fn samples(take: f32, anchor: f32) -> impl Iterator<Item = f32> {
    let first = ((0.06 - anchor) / STEP).ceil() as i32;
    let inner = (first..)
        .map(move |m| anchor + m as f32 * STEP)
        .take_while(move |d| *d < take - 0.06);
    std::iter::once(0.)
        .chain(inner)
        .chain(std::iter::once(take))
}

/// Floor probes kept between frames, so that only new places are cast: a
/// standing strip costs next to nothing, a walking one its two ends.
#[derive(Default)]
pub struct FloorCache {
    hits: HashMap<[i32; 3], Probe>,
    frame: u64,
    refreshed: usize,
}

struct Probe {
    hit: Option<f32>,
    cast: u64,
    used: u64,
}

/// A kept probe is cast again after this many frames (lifts, doors)...
const FRESH: u64 = 60;
/// ...but no more than this many in one frame.
const REFRESH: usize = 12;

impl FloorCache {
    pub fn clear(&mut self) {
        self.hits.clear();
    }

    /// Forget what the last strip did not use.
    pub fn next_frame(&mut self) {
        let frame = self.frame;
        self.hits.retain(|_, p| p.used == frame);
        self.frame += 1;
        self.refreshed = 0;
    }

    /// The floor under `p`, looked for around the height `p[1]`. `cast`
    /// gets `p` with that height rounded, so it answers for the whole key.
    pub fn floor(&mut self, p: Point, cast: impl FnOnce(Point) -> Option<f32>) -> Option<f32> {
        let level = (p[1] * 2.).round();
        let key = [
            (p[0] * 100.).round() as i32,
            level as i32,
            (p[2] * 100.).round() as i32,
        ];
        let at = [p[0], level * 0.5, p[2]];
        let frame = self.frame;
        if let Some(probe) = self.hits.get_mut(&key) {
            probe.used = frame;
            if frame - probe.cast >= FRESH && self.refreshed < REFRESH {
                self.refreshed += 1;
                probe.hit = cast(at);
                probe.cast = frame;
            }
            return probe.hit;
        }
        let hit = cast(at);
        self.hits.insert(
            key,
            Probe {
                hit,
                cast: frame,
                used: frame,
            },
        );
        hit
    }
}

/// Use the same floor-aware cursor, vertical cut and action setback as Flow.
/// Without path heights a ray cannot reliably identify the intended floor.
pub fn triangles(
    target: &GuideTarget,
    player: Point,
    settings: &GuideSettings,
    mut floor: impl FnMut(Point) -> Option<f32>,
) -> Vec<Shape> {
    if !settings.enabled || target.no_path || !target.path_heights {
        return Vec::new();
    }
    let reach = settings.ahead(REACH).min(REACH);
    let Some((walks, _, _)) = crate::grace::stretches(target, player, reach) else {
        return Vec::new();
    };
    let mut tried = 0;
    let mut out = Vec::new();
    for walk in walks {
        out.extend(strip(
            walk.points,
            player,
            settings,
            reach - walk.offset,
            &mut tried,
            &mut floor,
        ));
    }
    out
}

// Start each strip with a fresh row. Only the probe budget is shared.
fn strip(
    mut path: Vec<Point>,
    player: Point,
    settings: &GuideSettings,
    end: f32,
    tried: &mut usize,
    floor: &mut impl FnMut(Point) -> Option<f32>,
) -> Vec<Shape> {
    path.dedup();
    let mut rows: Vec<Row> = Vec::new();
    // Rows drawn to the one before them.
    let mut joined = Vec::new();
    let (mut skipped, mut hole) = (0, false);
    // The segment before this one ends square, at a sharp turn.
    let mut sharp = false;
    let mut s = 0.;
    'walk: for (i, w) in path.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let len = flat(a, b);
        if len < 0.001
            || !len.is_finite()
            || !(b[1] - a[1]).is_finite()
            || (b[1] - a[1]).abs() > len + 0.05
        {
            break;
        }
        let n = normal(a, b);
        let take = len.min(end - s);
        // The first segment starts at the cursor, which moves.
        // Its first point is the last one of the segment before, except
        // where that ended square.
        let shared = usize::from(i != 0 && !sharp);
        let mut square = std::mem::take(&mut sharp);
        for d in samples(take, if i == 0 { len } else { 0. }).skip(shared) {
            if *tried == MAX_ROWS {
                break 'walk;
            }
            *tried += 1;
            let p = if d == len {
                b
            } else {
                std::array::from_fn(|k| a[k] + (b[k] - a[k]) * (d / len))
            };
            let mut side = n;
            if d == len
                && s + take < end
                && let Some(&c) = path.get(i + 2)
            {
                // Shared miter, bounded to twice the half width. A sharper
                // turn ends square and the strip starts again; end before
                // a reversal instead of laying the strip over itself.
                let m = normal(b, c);
                let denom = 1. + n[0] * m[0] + n[1] * m[1];
                if !denom.is_finite() || denom < 0.06 {
                    break 'walk;
                }
                if denom < 0.5 {
                    sharp = true;
                } else {
                    side = [(n[0] + m[0]) / denom, (n[1] + m[1]) / denom];
                }
            }
            // Near the character their own height is the better first guess.
            let start = if flat(p, player) < 3. && (player[1] - p[1]).abs() < DRIFT {
                player[1]
            } else {
                p[1]
            };
            let near = rows.last().filter(|_| skipped <= MAX_MISS);
            match supported(p, side, s + d, near, skipped, start, floor) {
                Ok(mut row) => {
                    let join = near.is_some() && !hole && !std::mem::take(&mut square);
                    if let Some(last) = rows.last()
                        && join
                    {
                        // On very short bends an inside edge can run
                        // backwards: hold it where it was.
                        for k in [0, 2] {
                            let (u, v) = (last.points[k], row.points[k]);
                            if (v[0] - u[0]) * n[1] - (v[2] - u[2]) * n[0] <= 0. {
                                row.points[k] = u;
                            }
                        }
                    }
                    rows.push(row);
                    joined.push(join);
                    (skipped, hole) = (0, false);
                }
                Err(miss) => {
                    skipped += 1;
                    hole |= miss == Miss::Hole;
                    if skipped > MAX_GAP {
                        break 'walk;
                    }
                }
            }
        }
        s += take;
        if take < len || s >= end {
            break;
        }
    }

    let rgb = settings.rgb();
    let pale = rgb.map(|v| v + (1. - v) * CORE_WHITE);
    // The player's setting, over band and core alike.
    let opacity = f32::from(settings.ribbon_opacity) / 100.;
    // Across a row: left edge, the core's two sides, right edge.
    let across = |row: &Row| {
        let [l, c, r] = row.points;
        let k = CORE_HALF_WIDTH / HALF_WIDTH;
        let core = |e: Point| std::array::from_fn(|i| c[i] + (e[i] - c[i]) * k);
        [l, core(l), core(r), r]
    };
    let first = rows.first().map_or(0., |row| row.s);
    let length = rows.last().map_or(0., |row| row.s);
    let mut out = Vec::with_capacity(6 * rows.len());
    for (pair, _) in rows
        .windows(2)
        .zip(joined.iter().skip(1))
        .filter(|(_, j)| **j)
    {
        let mid = (pair[0].s + pair[1].s) * 0.5;
        let fade = ((mid - first) / FADE_IN)
            .min((length - mid) / FADE_OUT)
            .clamp(0., 1.);
        let (u, v) = (across(&pair[0]), across(&pair[1]));
        // Side by side, not on top of each other: nothing to flicker.
        let lanes = [(rgb, BAND_ALPHA), (pale, CORE_ALPHA), (rgb, BAND_ALPHA)];
        for (i, ([r, g, b], alpha)) in lanes.into_iter().enumerate() {
            let rgba = [r, g, b, (alpha * opacity).min(1.) * fade];
            let [a, b, c, d] = [u[i], v[i], v[i + 1], u[i + 1]];
            out.push(Shape::Triangle { a, b, c, rgba });
            out.push(Shape::Triangle {
                a,
                b: c,
                c: d,
                rgba,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::{Cue, Run, tests::on_map_target};

    fn x(d: f32) -> Point {
        [d, 0., 0.]
    }

    fn target(points: Vec<Point>) -> GuideTarget {
        let mut t = on_map_target(*points.last().unwrap(), points);
        t.path_heights = true;
        t
    }

    fn strip(t: &GuideTarget) -> Vec<Shape> {
        triangles(t, x(0.), &GuideSettings::default(), |p| Some(p[1]))
    }

    fn vertices(shape: Shape) -> [Point; 3] {
        let Shape::Triangle { a, b, c, .. } = shape else {
            panic!()
        };
        [a, b, c]
    }

    fn end(shapes: &[Shape]) -> f32 {
        vertices(*shapes.last().unwrap())[1][0]
    }

    #[test]
    fn capped_from_cursor_and_faded_at_both_ends() {
        let t = target(vec![x(0.), x(90.)]);
        for (path_ahead_m, length) in [(0, 20.), (5, 5.), (80, 20.)] {
            let settings = GuideSettings {
                path_ahead_m,
                ..Default::default()
            };
            let shapes = triangles(&t, x(7.), &settings, |_| Some(0.1));
            assert!((end(&shapes) - 7. - length).abs() < 0.0001);
            let [start, height, width] = vertices(shapes[0])[0];
            assert!((start - 7.).abs() < 0.0001);
            assert_eq!([height, width], [0.1 + LIFT, HALF_WIDTH]);
            let alpha = |i: usize| match shapes[i] {
                Shape::Triangle { rgba, .. } => rgba[3],
                _ => panic!(),
            };
            let middle = alpha(shapes.len() / 2);
            assert!(alpha(0) < middle && alpha(shapes.len() - 1) < middle);
        }
    }

    #[test]
    fn a_paler_stronger_core_runs_inside_the_band() {
        let shapes = strip(&target(vec![x(0.), x(10.)]));
        let piece = &shapes[shapes.len() / 2 / 6 * 6..][..6];
        let looks: Vec<[f32; 4]> = piece
            .iter()
            .map(|s| match s {
                Shape::Triangle { rgba, .. } => *rgba,
                _ => panic!(),
            })
            .collect();
        assert_eq!([looks[0], looks[1]], [looks[4], looks[5]]);
        assert_eq!([looks[0][3], looks[2][3]], [BAND_ALPHA, CORE_ALPHA]);
        assert!(looks[2][2] > looks[0][2]);
        let widest = |s: Shape| vertices(s).iter().fold(0f32, |w, p| w.max(p[2].abs()));
        assert!((widest(piece[2]) - CORE_HALF_WIDTH).abs() < 0.0001);
        assert!((widest(piece[0]) - HALF_WIDTH).abs() < 0.0001);
    }

    #[test]
    fn opacity_scales_the_entire_fade_even_with_drawn_trail_off() {
        let t = target(vec![x(0.), x(10.)]);
        let full = strip(&t);
        let settings = GuideSettings {
            ground_ribbon: true,
            ribbon_opacity: 50,
            trail: false,
            ..Default::default()
        };
        let half = triangles(&t, x(0.), &settings, |p| Some(p[1]));
        assert!(!half.is_empty());
        assert_eq!(half.len(), full.len());
        for (mut expected, actual) in full.into_iter().zip(half) {
            if let Shape::Triangle { rgba, .. } = &mut expected {
                rgba[3] *= 0.5;
            }
            assert_eq!(expected, actual);
        }
    }

    #[test]
    fn duplicated_corner_has_one_shared_bounded_join() {
        let t = target(vec![x(0.), x(1.), x(1.), [1., 0., 2.]]);
        let shapes = strip(&t);
        assert_eq!(shapes.len(), 72);
        // The outer corners of the fourth piece are the fifth's first ones.
        let (l, r) = (vertices(shapes[18])[1], vertices(shapes[22])[2]);
        assert_eq!(vertices(shapes[24])[0], l);
        assert_eq!(vertices(shapes[29])[2], r);
        assert!(flat(l, r) <= 4. * HALF_WIDTH);
        for [a, b, c] in shapes.into_iter().map(vertices) {
            assert!((b[2] - a[2]) * (c[0] - a[0]) > (c[2] - a[2]) * (b[0] - a[0]));
        }
        assert!(strip(&target(vec![x(0.), x(0.)])).is_empty());
        assert!(end(&strip(&target(vec![x(0.), x(3.), x(1.)]))) < 3.);
    }

    /// How far the strip is drawn, and whether it spans `x`.
    fn covers(shapes: &[Shape], x: f32) -> bool {
        shapes.iter().any(|&s| {
            let v = vertices(s);
            v.iter().any(|p| p[0] < x - 0.001) && v.iter().any(|p| p[0] > x + 0.001)
        })
    }

    #[test]
    fn a_bad_row_leaves_a_hole_or_is_passed_under() {
        let t = target(vec![x(0.), x(10.)]);
        for (hit, spanned) in [(None, false), (Some(-1.), false), (Some(1.), true)] {
            let shapes = triangles(&t, x(0.), &GuideSettings::default(), |p| {
                if p[0] == 2. { hit } else { Some(0.) }
            });
            assert_eq!(end(&shapes), 10.);
            assert_eq!(covers(&shapes, 2.), spanned);
            assert!(covers(&shapes, 3.1));
        }
    }

    #[test]
    fn a_long_gap_ends_the_strip() {
        let t = target(vec![x(0.), x(10.)]);
        let shapes = triangles(&t, x(0.), &GuideSettings::default(), |p| {
            (p[0] < 2. || p[0] > 6.).then_some(0.)
        });
        assert_eq!(end(&shapes), 1.75);
        // A drop is not followed either.
        let shapes = triangles(&t, x(0.), &GuideSettings::default(), |p| {
            Some(if p[0] >= 2. { -0.8 } else { 0. })
        });
        assert_eq!(end(&shapes), 1.75);
    }

    #[test]
    fn starts_again_past_a_ledge_near_the_path() {
        // The floor steps up 0.7 m, too much for one row.
        let t = target(vec![x(0.), x(10.)]);
        let shapes = triangles(&t, x(0.), &GuideSettings::default(), |p| {
            Some(if p[0] >= 3. { 0.7 } else { 0. })
        });
        assert_eq!(end(&shapes), 10.);
        assert!(!covers(&shapes, 2.9) && !covers(&shapes, 3.5));
        for p in shapes.into_iter().flat_map(vertices) {
            assert_eq!(p[1], if p[0] >= 3. { 0.7 } else { 0. } + LIFT);
        }
    }

    #[test]
    fn carries_on_round_a_sharp_turn_with_square_ends() {
        // A turn of about 135 degrees.
        let t = target(vec![x(0.), x(4.), [1., 0., 3.]]);
        let shapes = strip(&t);
        let far = shapes.iter().flat_map(|&s| vertices(s));
        assert!(far.clone().any(|p| p[2] > 2.9));
        assert!(far.into_iter().all(|p| p[0] <= 4. + HALF_WIDTH));
    }

    #[test]
    fn follows_a_floor_that_leaves_the_path_line() {
        // A hump 1.2 m above the straight line between two nodes.
        let t = target(vec![x(0.), x(12.)]);
        let hump = |d: f32| 1.2 - (d - 6.).abs() * 0.2;
        let shapes = triangles(&t, x(0.), &GuideSettings::default(), |p| {
            Some(hump(p[0]).max(0.))
        });
        assert_eq!(end(&shapes), 12.);
        for p in shapes.into_iter().flat_map(vertices) {
            assert!((p[1] - LIFT - hump(p[0]).max(0.)).abs() < 0.01);
        }
    }

    #[test]
    fn a_bad_edge_narrows_the_strip_without_ending_it() {
        let t = target(vec![x(0.), x(10.)]);
        for hit in [None, Some(f32::NAN), Some(1.), Some(-0.5)] {
            let shapes = triangles(&t, x(0.), &GuideSettings::default(), |p| {
                if p[2] > 0. { hit } else { Some(0.) }
            });
            assert_eq!(end(&shapes), 10.);
            for p in shapes.into_iter().flat_map(vertices) {
                assert!(p[1] == LIFT && p[2] <= HALF_WIDTH * 0.25 + 0.001);
            }
        }
    }

    #[test]
    fn the_cache_casts_only_new_places_while_walking() {
        let t = target(vec![x(0.), x(9.), [9., 0., 30.]]);
        let mut cache = FloorCache::default();
        let mut frame = |player: f32| {
            let mut casts = 0;
            cache.next_frame();
            triangles(&t, x(player), &GuideSettings::default(), |p| {
                cache.floor(p, |_| {
                    casts += 1;
                    Some(0.)
                })
            });
            casts
        };
        assert!(frame(0.) > 200);
        assert_eq!(frame(0.), 0);
        // One step on: the cursor's row, and the far end's.
        assert!(frame(0.1) <= 9);
        for _ in 0..200 {
            assert!(frame(0.1) <= REFRESH);
        }
    }

    #[test]
    fn vertical_drop_and_action_cut_never_continue_to_the_next_leg() {
        let t = target(vec![x(0.), x(3.), [3., -4., 0.], [8., -4., 0.]]);
        assert_eq!(end(&strip(&t)), 3.);
        let mut t = target(vec![x(0.), x(3.), x(3.5), x(10.)]);
        Run {
            seq: 1,
            points: 0..3,
            stop: Some(Cue::Down),
            ..Run::default()
        }
        .apply(&mut t);
        assert_eq!(end(&strip(&t)), 3.5);
        t.path_heights = false;
        assert!(strip(&t).is_empty());
    }

    #[test]
    fn follows_supported_grade_and_keeps_off_a_side_ledge() {
        let t = target(vec![x(0.), [4., 2., 0.]]);
        let shapes = triangles(&t, x(0.), &GuideSettings::default(), |p| {
            Some(p[0] * 0.5 + if p[2] > 0. && p[0] >= 3. { 0.18 } else { 0. })
        });
        assert_eq!(end(&shapes), 4.);
        for p in shapes.into_iter().flat_map(vertices) {
            assert_eq!(p[1], p[0] * 0.5 + LIFT);
        }
    }

    #[test]
    fn dense_path_stays_within_ray_budget() {
        let t = target((0..400).map(|i| x(i as f32 * 0.1)).collect());
        let mut calls = 0;
        let shapes = triangles(&t, x(0.), &GuideSettings::default(), |_| {
            calls += 1;
            Some(0.)
        });
        assert_eq!(calls, MAX_ROWS * 3);
        assert!(end(&shapes) < REACH);
    }
}
