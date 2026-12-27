//! The flowing light's way as one line without a break (the owner,
//! 26 Dec): from the player to the end of what is shown, over every ledge,
//! jump, ladder and lift, round at every corner and in every change of
//! height.
//!
//! [`Glide`] is the line. The walks of the path and what lies between them
//! are laid end to end with a point every half metre. Then every point
//! becomes the weighted mean of its neighbours along the line. Seen over
//! about five metres either way that lets the light rise before a slope
//! and sink before an edge, and small steps and stones do not show. Over a
//! floor the light keeps a least height, so it never dips into a brow.
//!
//! [`Flock`] is what runs along it: lights that follow one another in a
//! second or two, whatever their speed. Far off they run faster and stand
//! further apart in the same measure, so the trail of one always ends
//! where the next begins. A new line takes them over from where they are.

use crate::flow::Look;
use crate::guide::{GuideTarget, unsupported};

type P = [f32; 3];

/// Metres between two points of the line.
pub const STEP: f32 = 0.5;
/// How far the mean reaches for the height (its standard deviation,
/// metres).
const HEIGHT: f32 = 2.5;
/// A corner is treated the same this far to both sides of where something
/// was met.
const AROUND_M: f32 = 4.0;

/// How the light takes a corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Corner {
    /// Cut round: at a right angle it passes about a metre inside.
    #[default]
    Round,
    /// A slope or a wall is inside: round, and swung out a little past the
    /// way's own corner.
    Out,
    /// Something is outside as well: on the way, as round as that goes.
    On,
}

impl Corner {
    /// How far the mean reaches, and how much of what it cuts off is put
    /// on outside before.
    fn shape(self) -> [f32; 2] {
        match self {
            Corner::Round => [2.1, 0.0],
            Corner::Out => [2.1, 3.2],
            Corner::On => [1.0, 2.1],
        }
    }

    /// What to try where this one runs into something.
    pub fn next(self) -> Corner {
        match self {
            Corner::Round => Corner::Out,
            Corner::Out | Corner::On => Corner::On,
        }
    }
}

/// The least and most the light stands over a floor (metres; less with a
/// low light).
const LOW: f32 = 0.4;
const HIGH: f32 = 1.0;
/// How much higher it passes over the edge of a fall.
const OVER_EDGE: f32 = 0.55;
/// Over a brow it is raised by this much of what rounding it off cuts.
const BROW: f32 = 1.2;

fn dist(a: P, b: P) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn flat(a: P, b: P) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

fn mix(a: P, b: P, t: f32) -> P {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// The walks of the way to `target` and on along the route, one after the
/// other: what lies between two of them is a fall, a jump, a ladder or a
/// lift. `None` without a path that knows its heights.
pub fn walks(target: &GuideTarget, player: P) -> Option<Vec<Vec<P>>> {
    if !target.path_heights {
        return None;
    }
    let (mut first, _, from) = crate::grace::approach(target, player)?;
    let mut out = Vec::new();
    if target.lift_exit {
        // Riding: up or down the shaft from where the player stands.
        out.push(vec![player]);
    } else {
        // The whole of it: over what looks like another floor as well.
        first.truncate(1);
        first.extend_from_slice(target.path_local.get(from..)?);
    }
    out.push(first);
    out.extend(target.landings.iter().map(|l| l.points.clone()));
    let end = target.landings.last().map_or(target.stop, |l| l.stop);
    if end.is_none() && !target.path_ends_short {
        for leg in &target.onward_legs {
            if !leg.heights {
                break;
            }
            out.push(leg.points.clone());
        }
        out.extend(target.onward_rest.iter().cloned());
    }
    out.retain(|w| !w.is_empty());
    (!out.is_empty()).then_some(out)
}

/// A point of the way before it is smoothed.
#[derive(Clone, Copy, Debug)]
struct Sample {
    at: P,
    /// No floor under it: on a fall, a jump, a ladder or a lift.
    air: bool,
}

/// The walks end to end, a point every [`STEP`], up to `reach` metres.
fn samples(walks: &[Vec<P>], reach: f32) -> Vec<Sample> {
    let map = |p: P| [p[0], p[2], p[1]];
    let mut out: Vec<Sample> = Vec::new();
    let mut last: Option<P> = None;
    // Metres since the last sample.
    let mut since = 0.0;
    let most = (reach.max(0.0) / STEP) as usize + 1;
    for walk in walks {
        for (i, &p) in walk.iter().enumerate() {
            if !p.iter().all(|v| v.is_finite()) {
                continue;
            }
            let Some(a) = last.replace(p) else {
                out.push(Sample { at: p, air: false });
                continue;
            };
            let over = flat(a, p);
            let air = unsupported(map(a), map(p)) || (i == 0 && over > 1.5);
            // A leap goes up a little on its way over.
            let hop = if air && over > 2.0 {
                (0.2 * over).min(1.5)
            } else {
                0.0
            };
            let length = dist(a, p);
            let mut s = STEP - since;
            while s <= length {
                let t = s / length;
                let mut at = mix(a, p, t);
                at[1] += hop * 4.0 * t * (1.0 - t);
                out.push(Sample { at, air });
                if out.len() >= most {
                    return out;
                }
                s += STEP;
            }
            since = length - (s - STEP);
        }
    }
    out
}

/// Every value becomes the mean of those around it, weighted by a bell
/// `sigma[i]` metres wide. `pinned`: the two ends stay where they are;
/// else the values are taken to go on as they end.
fn mean<const N: usize>(
    values: &[[f32; N]],
    pinned: bool,
    sigma: impl Fn(usize) -> f32,
) -> Vec<[f32; N]> {
    let n = values.len();
    (0..n)
        .map(|i| {
            let room = if pinned { i.min(n - 1 - i) } else { n };
            let sigma = (sigma(i) / STEP).min(room as f32 / 2.0);
            if sigma < 0.2 {
                return values[i];
            }
            let reach = ((sigma * 2.5).ceil() as usize).min(room);
            let (mut sum, mut weight) = (values[i], 1.0);
            for k in 1..=reach {
                let w = (-0.5 * (k as f32 / sigma).powi(2)).exp();
                for (j, sum) in sum.iter_mut().enumerate() {
                    *sum += w * (values[i.saturating_sub(k)][j] + values[(i + k).min(n - 1)][j]);
                }
                weight += 2.0 * w;
            }
            sum.map(|v| v / weight)
        })
        .collect()
}

/// The line the light runs along.
#[derive(Clone, Debug, Default)]
pub struct Glide {
    points: Vec<P>,
    /// Metres along the line, up and down included, at each point.
    along: Vec<f32>,
    /// Where the way itself is, and whether a floor is under it.
    base: Vec<Sample>,
    /// How the corners there are taken.
    kind: Vec<Corner>,
}

/// A piece of the line that leaves the way at a corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// Metres along.
    pub s: f32,
    pub from: P,
    pub to: P,
    /// The place on the way there, and how the corner is taken now.
    pub way: P,
    pub kind: Corner,
}

/// What is known of the corners: how to take the one at a place, and the
/// kind that was last looked at there and found free.
#[derive(Clone, Debug, Default)]
pub struct Corners {
    known: std::collections::HashMap<[i32; 3], (Corner, Option<Corner>)>,
    /// How many pieces of the present line were looked at.
    looked: usize,
}

impl Corners {
    fn cell(p: P) -> [i32; 3] {
        [p[0], p[1] / 2.0, p[2]].map(|v| v.round() as i32)
    }

    pub fn at(&self, way: P) -> Corner {
        self.known
            .get(&Corners::cell(way))
            .map_or(Corner::Round, |k| k.0)
    }

    /// There is a new line: its pieces are looked at from the first on.
    pub fn renew(&mut self) {
        self.looked = 0;
    }

    /// Looks at up to `most` pieces of the line within `reach` metres that
    /// are not known to be free, each once: the next line is laid by what
    /// is found, and looked at anew. `met`: whether a piece runs into
    /// something. How many were looked at.
    pub fn look(
        &mut self,
        line: &Glide,
        reach: f32,
        most: usize,
        mut met: impl FnMut(&Piece) -> bool,
    ) -> usize {
        let mut n = 0;
        for piece in line.corners().skip(self.looked) {
            if piece.s > reach || n >= most {
                break;
            }
            self.looked += 1;
            let known = self.known.entry(Corners::cell(piece.way)).or_default();
            if known.1 == Some(piece.kind) {
                continue;
            }
            n += 1;
            if piece.kind != Corner::On && met(&piece) {
                known.0 = known.0.max(piece.kind.next());
            } else {
                known.1 = Some(piece.kind);
            }
        }
        n
    }
}

impl Glide {
    /// `up`: metres over the floor. `floor`: the floor the game has under a
    /// point at about its height, where it is known (else the path's own
    /// counts). `corner`: how to take a corner of the way there.
    pub fn new(
        walks: &[Vec<P>],
        reach: f32,
        up: f32,
        floor: impl Fn(P) -> Option<f32>,
        corner: impl Fn(P) -> Corner,
    ) -> Option<Glide> {
        let base = samples(walks, reach);
        let n = base.len();
        if n < 3 {
            return None;
        }
        // Round the corners.
        let mut kind = vec![Corner::Round; n];
        let around = (AROUND_M / STEP) as usize;
        for (i, s) in base.iter().enumerate() {
            let here = corner(s.at);
            if here != Corner::Round {
                for k in &mut kind[i.saturating_sub(around)..(i + around + 1).min(n)] {
                    *k = here.max(*k);
                }
            }
        }
        let shape: Vec<[f32; 2]> = kind.iter().map(|k| k.shape()).collect();
        let shape = mean(&shape, false, |_| 1.0);
        let way: Vec<[f32; 2]> = base.iter().map(|s| [s.at[0], s.at[2]]).collect();
        let cut = mean(&way, true, |i| shape[i][0]);
        let swung: Vec<[f32; 2]> = (0..n)
            .map(|i| std::array::from_fn(|k| way[i][k] + shape[i][1] * (way[i][k] - cut[i][k])))
            .collect();
        let plan = mean(&swung, true, |i| shape[i][0]);
        // The floor there, and the height over it.
        let floors: Vec<Option<f32>> = (base.iter().zip(&plan))
            .map(|(s, p)| (!s.air).then(|| floor([p[0], s.at[1], p[1]]).unwrap_or(s.at[1])))
            .collect();
        let (low, high) = (LOW.min(0.7 * up), up + HIGH);
        // Over the edge of a fall and over the top of a ladder it goes a
        // little higher, or the bend there would cut through the edge; at
        // the foot it may leave the floor early.
        let mut lift = vec![0.0f32; n];
        let mut free = vec![false; n];
        let mut i = 0;
        while i < n {
            let to = i + base[i..].iter().take_while(|s| s.air).count();
            if to == i {
                i += 1;
                continue;
            }
            let (a, b) = (i.saturating_sub(1), to.min(n - 1));
            let rise = base[b].at[1] - base[a].at[1];
            if rise.abs() > 1.5 {
                let edge = if rise > 0.0 { b } else { a };
                for (k, l) in lift.iter_mut().enumerate() {
                    let away = k.abs_diff(edge) as f32 * STEP / HEIGHT;
                    *l = l.max(OVER_EDGE * (-0.5 * away * away).exp());
                }
            }
            let near = (3.0 * HEIGHT / STEP) as usize;
            free[a.saturating_sub(near)..(b + near).min(n)].fill(true);
            i = to;
        }
        let mut raw: Vec<[f32; 1]> = (base.iter().zip(&floors))
            .map(|(s, f)| [f.unwrap_or(s.at[1]) + up])
            .collect();
        // So does the brow of a hill: what the mean would cut off there.
        let (near, wide) = (mean(&raw, false, |_| 0.8), mean(&raw, false, |_| HEIGHT));
        for (i, y) in raw.iter_mut().enumerate() {
            let brow = match base[i].air {
                true => 0.0,
                false => BROW * (near[i][0] - wide[i][0]).max(0.0),
            };
            y[0] += lift[i].max(brow);
        }
        let keep = |ys: &mut [[f32; 1]], low: f32| {
            for ((y, f), free) in ys.iter_mut().zip(&floors).zip(&free) {
                if let Some(f) = f {
                    let high = if *free { f32::MAX } else { f + high };
                    y[0] = y[0].clamp(f + low, high);
                }
            }
        };
        let mut ys = mean(&raw, false, |_| HEIGHT);
        keep(&mut ys, low);
        let mut ys = mean(&ys, false, |_| 0.8);
        keep(&mut ys, 0.75 * low);
        let points: Vec<P> = plan
            .iter()
            .zip(&ys)
            .map(|(p, y)| [p[0], y[0], p[1]])
            .collect();
        let mut along = Vec::with_capacity(n);
        let mut s = 0.0;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                s += dist(points[i - 1], *p);
            }
            along.push(s);
        }
        Some(Glide {
            points,
            along,
            base,
            kind,
        })
    }

    pub fn len(&self) -> f32 {
        self.along.last().copied().unwrap_or(0.0)
    }

    pub fn is_empty(&self) -> bool {
        self.points.len() < 2
    }

    /// The point `s` metres along (the ends beyond them).
    pub fn at(&self, s: f32) -> P {
        let n = self.points.len();
        if n < 2 {
            return self.points.first().copied().unwrap_or_default();
        }
        let i = self.along.partition_point(|a| *a < s).clamp(1, n - 1);
        let l = self.along[i] - self.along[i - 1];
        let t = if l > 1e-6 {
            ((s - self.along[i - 1]) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        mix(self.points[i - 1], self.points[i], t)
    }

    /// Radians clockwise from north and upwards.
    pub fn heading(&self, s: f32) -> (f32, f32) {
        let (a, b) = (self.at(s - STEP), self.at(s + STEP));
        let run = flat(a, b);
        if run <= 1e-4 && (b[1] - a[1]).abs() <= 1e-4 {
            return (0.0, 0.0);
        }
        ((b[0] - a[0]).atan2(b[2] - a[2]), (b[1] - a[1]).atan2(run))
    }

    /// Where on the line `p` is, and how far off it (metres); of places as
    /// near as each other the one nearest to `about` metres along.
    pub fn nearest(&self, p: P, about: f32) -> Option<(f32, f32)> {
        let score = |s: f32, off: f32| off + 0.02 * (s - about).abs();
        (0..self.points.len().saturating_sub(1))
            .map(|i| {
                let (a, b) = (self.points[i], self.points[i + 1]);
                let l = dist(a, b).max(1e-6);
                let t = (0..3).map(|k| (p[k] - a[k]) * (b[k] - a[k])).sum::<f32>() / (l * l);
                let t = t.clamp(0.0, 1.0);
                (self.along[i] + t * l, dist(p, mix(a, b, t)))
            })
            .min_by(|x, y| score(x.0, x.1).total_cmp(&score(y.0, y.1)))
    }

    /// Where the floor under the line is worth looking for: metres along,
    /// and the point at the path's own height.
    pub fn floors(&self) -> impl Iterator<Item = (f32, P)> + '_ {
        (0..self.points.len())
            .filter(|&i| !self.base[i].air)
            .map(|i| {
                let p = self.points[i];
                (self.along[i], [p[0], self.base[i].at[1], p[2]])
            })
    }

    /// The pieces of the line that leave the way at a corner.
    pub fn corners(&self) -> impl Iterator<Item = Piece> + '_ {
        (2..self.points.len()).step_by(2).filter_map(|i| {
            let (base, to) = (self.base[i], self.points[i]);
            (!base.air && flat(base.at, to) > 0.15).then(|| Piece {
                s: self.along[i],
                from: self.points[i - 2],
                to,
                way: base.at,
                kind: self.kind[i],
            })
        })
    }
}

/// The lights' speed `s` metres ahead, as a factor: they run as set up to
/// here, and evenly faster to three times that further off.
const EVEN_M: f32 = 40.0;
const FASTER_M: f32 = 130.0;
const FASTEST: f32 = 3.0;

fn pace(s: f32) -> f32 {
    (1.0 + (s - EVEN_M).max(0.0) / FASTER_M).min(FASTEST)
}

/// One light on its run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flyer {
    pub key: u64,
    /// Metres along the line from the player.
    pub s: f32,
    pub at: P,
    pub yaw: f32,
    pub pitch: f32,
    /// How far off the line it still is, after a new one took it over.
    off: P,
}

/// All lights under way, the nearest first.
#[derive(Clone, Debug, Default)]
pub struct Flock {
    flyers: Vec<Flyer>,
    next: u64,
}

/// A light this far off a new line does not follow it.
const FOLLOW_M: f32 = 4.0;

impl Flock {
    pub fn flyers(&self) -> &[Flyer] {
        &self.flyers
    }

    pub fn clear(&mut self) {
        self.flyers.clear();
    }

    /// The line is a new one: each light goes on along it from where it is.
    /// `shift`: what a point's coordinates changed by, if the frame did.
    pub fn follow(&mut self, line: &Glide, shift: P) {
        self.flyers.retain_mut(|f| {
            let moved = std::array::from_fn(|i| f.at[i] + shift[i]);
            let found = [moved, f.at].into_iter().find_map(|p| {
                let (s, off) = line.nearest(p, f.s)?;
                (off <= FOLLOW_M).then_some((p, s))
            });
            let Some((p, s)) = found else { return false };
            let on = line.at(s);
            f.s = s;
            f.off = std::array::from_fn(|i| p[i] - on[i]);
            f.at = p;
            true
        });
    }

    /// `dt` seconds on. A light the player has reached or that is at the
    /// end goes; where there is room between two (or at an end) one starts,
    /// at most `starts` of them and never more than `cap` in all.
    pub fn step(&mut self, line: &Glide, look: &Look, dt: f32, starts: usize, cap: usize) {
        let end = look.ahead.min(line.len());
        let from = look.from.max(0.0);
        if end <= from || look.apart <= 0.1 || look.speed <= 0.0 {
            self.flyers.clear();
            return;
        }
        let left = (-3.0 * dt).exp();
        for f in &mut self.flyers {
            f.s += look.speed * pace(f.s) * dt;
            f.off = f.off.map(|v| v * left);
        }
        self.flyers.retain(|f| f.s <= end && f.s >= 0.3 * from);
        self.flyers.sort_by(|a, b| a.s.total_cmp(&b.s));
        for _ in 0..starts {
            if self.flyers.len() >= cap {
                break;
            }
            let Some(s) = self.room(look, from, end) else {
                break;
            };
            let i = self.flyers.partition_point(|f| f.s < s);
            self.next += 1;
            self.flyers.insert(
                i,
                Flyer {
                    key: self.next,
                    s,
                    at: [0.0; 3],
                    yaw: 0.0,
                    pitch: 0.0,
                    off: [0.0; 3],
                },
            );
        }
        for f in &mut self.flyers {
            let on = line.at(f.s);
            f.at = std::array::from_fn(|i| on[i] + f.off[i]);
            (f.yaw, f.pitch) = line.heading(f.s);
        }
    }

    /// The nearest place a light is missing at.
    fn room(&self, look: &Look, from: f32, end: f32) -> Option<f32> {
        // Never more than a second behind one another: that is as long as
        // the trail of one is.
        let apart = |s: f32| look.apart.min(look.speed) * pace(s);
        let Some(first) = self.flyers.first() else {
            return Some(from);
        };
        if first.s - from >= apart(from) {
            return Some(from);
        }
        let ends = self.flyers.iter().skip(1).map(|f| f.s).chain([end]);
        self.flyers
            .iter()
            .zip(ends)
            .find_map(|(f, next)| (next - f.s > 1.4 * apart(f.s)).then_some(f.s + apart(f.s)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(walks: &[Vec<P>]) -> Glide {
        Glide::new(walks, 500.0, 1.2, |_| None, |_| Corner::Round).unwrap()
    }

    /// No two neighbours far apart, and no bend sharper than `most` degrees
    /// from one half metre to the next.
    fn smooth(l: &Glide, most: f32) {
        for w in l.points.windows(2) {
            assert!(dist(w[0], w[1]) < 1.3 * STEP + 0.3, "a gap: {w:?}");
        }
        for w in l.points.windows(3) {
            let (a, b): (P, P) = (
                std::array::from_fn(|i| w[1][i] - w[0][i]),
                std::array::from_fn(|i| w[2][i] - w[1][i]),
            );
            let (la, lb) = (dist(a, [0.0; 3]), dist(b, [0.0; 3]));
            if la < 0.05 || lb < 0.05 {
                continue;
            }
            let cos = (0..3).map(|i| a[i] * b[i]).sum::<f32>() / (la * lb);
            let bend = cos.clamp(-1.0, 1.0).acos().to_degrees();
            assert!(bend < most, "{bend} degrees at {w:?}");
        }
    }

    /// A way with a fall on it, a lift behind that, and a later stop.
    fn route() -> GuideTarget {
        let mut t = crate::guide::tests::on_map_target([0., 20., 60.], Vec::new());
        t.path_heights = true;
        t.path_local = vec![[0., 0., 0.], [0., 0., 20.]];
        t.stop = Some(crate::guide::Cue::Down);
        let landing = |points: &[P], stop| crate::guide::Landing {
            points: points.to_vec(),
            stop,
        };
        t.landings = vec![
            landing(
                &[[0., -10., 21.], [0., -10., 40.]],
                Some(crate::guide::Cue::Up),
            ),
            landing(&[[0., 20., 40.5], [0., 20., 60.]], None),
        ];
        t.onward_rest = vec![vec![[0., 20., 60.], [40., 20., 60.]]];
        t
    }

    #[test]
    fn the_whole_way_is_one_line_and_ends_only_where_it_ends() {
        let mut t = route();
        let l = line(&walks(&t, [0.; 3]).unwrap());
        smooth(&l, 30.0);
        assert!(
            dist(l.at(l.len()), [40., 21.2, 60.]) < 1.,
            "{:?}",
            l.at(l.len())
        );
        // At a closed door it ends in front of it.
        t.landings[1].stop = Some(crate::guide::Cue::Stop);
        let l = line(&walks(&t, [0.; 3]).unwrap());
        assert!(
            dist(l.at(l.len()), [0., 21.2, 60.]) < 1.,
            "{:?}",
            l.at(l.len())
        );
        t.path_heights = false;
        assert!(walks(&t, [0.; 3]).is_none());
    }

    #[test]
    fn at_night_there_are_no_gaps_either() {
        let l = line(&[vec![[0., 0., 0.], [0., 0., 400.]]]);
        let mut flock = Flock::default();
        for _ in 0..600 {
            flock.step(&l, &Look::SUBTLE, 1. / 30., 2, 32);
        }
        for w in flock.flyers().windows(2) {
            let speed = Look::SUBTLE.speed * pace(w[0].s);
            assert!((w[1].s - w[0].s) / speed <= 1.5);
        }
    }

    #[test]
    fn a_right_angle_is_cut_round_or_swung_out_where_something_is_inside() {
        let walk = vec![vec![[0., 0., 0.], [0., 0., 30.], [30., 0., 30.]]];
        // How far inside the corner the light passes; less than 0: outside.
        let inside = |kind: Corner, most: f32| {
            let at = |p: P| match flat(p, [0., 0., 30.]) < 1. {
                true => kind,
                false => Corner::Round,
            };
            let l = Glide::new(&walk, 500., 1.2, |_| None, at).unwrap();
            smooth(&l, most);
            let depth = |p: &P| p[0].min(30. - p[2]);
            let near = l.points.iter().filter(|p| flat(**p, [0., 0., 30.]) < 3.);
            near.map(depth).fold(f32::MIN, f32::max)
        };
        let round = inside(Corner::Round, 15.);
        assert!((0.6..1.2).contains(&round), "{round}");
        let out = inside(Corner::Out, 26.);
        assert!(out < -0.05, "{out}");
        let on = inside(Corner::On, 42.);
        assert!(on < 0.1, "{on}");
    }

    #[test]
    fn a_corner_swings_out_of_a_slope_and_keeps_to_the_way_between_walls() {
        let walk = vec![vec![[0., 0., 0.], [0., 0., 30.], [30., 0., 30.]]];
        // Lines laid one after the other, with `solid` in the world; how
        // the corner is taken at last, and whether that line is free.
        let settle = |solid: &dyn Fn(P) -> bool| {
            let mut corners = Corners::default();
            let mut kinds = Vec::new();
            for _ in 0..5 {
                let l = Glide::new(&walk, 500., 1.2, |_| None, |p| corners.at(p)).unwrap();
                corners.renew();
                // A few in a frame, over several frames.
                for _ in 0..20 {
                    corners.look(&l, 150., 3, |p| solid(p.to));
                }
                kinds.push(corners.at([0., 0., 29.5]).max(corners.at([0.5, 0., 30.])));
            }
            let l = Glide::new(&walk, 500., 1.2, |_| None, |p| corners.at(p)).unwrap();
            (kinds, l.points.iter().any(|p| solid(*p)))
        };
        let slope = |p: P| p[0] > 0.1 && p[2] < 29.9;
        let (kinds, hit) = settle(&|_| false);
        assert!(kinds.iter().all(|k| *k == Corner::Round) && !hit);
        let (kinds, hit) = settle(&slope);
        assert_eq!((kinds[0], kinds[4], hit), (Corner::Out, Corner::Out, false));
        let wall = |p: P| slope(p) || p[0] < -0.4 || p[2] > 30.4;
        let (kinds, hit) = settle(&wall);
        assert_eq!((kinds[0], kinds[4], hit), (Corner::Out, Corner::On, false));
    }

    #[test]
    fn it_does_not_cut_through_the_brow_of_a_hill() {
        // Up at 45 degrees, and level from there.
        let walk = vec![vec![
            [0., 0., 0.],
            [0., 0., 10.],
            [0., 12., 22.],
            [0., 12., 40.],
        ]];
        let l = line(&walk);
        smooth(&l, 20.0);
        for (p, s) in l.points.iter().zip(&l.base) {
            assert!(p[1] > s.at[1] + 0.8, "{p:?} {s:?}");
        }
    }

    #[test]
    fn it_rises_before_a_step_up_and_sinks_before_an_edge() {
        // 3 m up at 30 m, 6 m down at 60 m.
        let l = line(&[
            vec![[0., 0., 0.], [0., 0., 30.]],
            vec![[0., 3., 30.5], [0., 3., 60.]],
            vec![[0., -3., 61.], [0., -3., 90.]],
        ]);
        smooth(&l, 25.0);
        let over = |z: f32| {
            let i = l.points.iter().position(|p| p[2] >= z).unwrap();
            l.points[i][1]
        };
        assert!((over(20.) - 1.2).abs() < 0.02);
        assert!(
            over(27.) > 1.3 && over(29.5) > 1.7,
            "{} {}",
            over(27.),
            over(29.5)
        );
        // Level up to there, down in a bend, and no higher hump than a hand.
        assert!((over(45.) - 4.2).abs() < 0.05, "{}", over(45.));
        assert!((50..60).all(|z| over(z as f32) < 4.4));
        assert!(over(59.5) < 4.1, "{}", over(59.5));
        // Never into the ground.
        for (p, s) in l.points.iter().zip(&l.base) {
            assert!(s.air || p[1] >= s.at[1] + 0.29, "{p:?} {s:?}");
        }
        assert!((over(75.) + 1.8).abs() < 0.02);
    }

    #[test]
    fn one_line_goes_down_a_fall_over_a_gap_up_a_ladder_and_a_lift() {
        let l = line(&[
            vec![[0., 0., 0.], [0., 0., 20.]],
            vec![[0., -12., 21.], [0., -12., 40.]],
            vec![[0., -12., 45.], [0., -12., 60.]],
            vec![[0., 8., 60.5], [20., 8., 60.5]],
            vec![[21., 108., 60.5], [50., 108., 60.5]],
        ]);
        smooth(&l, 30.0);
        assert!(l.len() > 230., "{}", l.len());
        // Over the gap it goes up a little.
        assert!(
            l.points
                .iter()
                .any(|p| (42. ..44.).contains(&p[2]) && p[1] > -10.6)
        );
        assert!(l.at(l.len())[1] > 109.);
    }

    #[test]
    fn stones_and_steps_do_not_show() {
        let walk = vec![vec![[0., 0., 0.], [0., 0., 60.]]];
        let bumpy = |p: P| Some(if (p[2] as i32) % 5 == 0 { 0.3 } else { 0.0 });
        let l = Glide::new(&walk, 500., 1.2, bumpy, |_| Corner::Round).unwrap();
        let ys: Vec<f32> = l.points[20..100].iter().map(|p| p[1]).collect();
        let (lo, hi) = ys
            .iter()
            .fold((9f32, -9f32), |(a, b), y| (a.min(*y), b.max(*y)));
        assert!(hi - lo < 0.06, "{lo} {hi}");
    }

    #[test]
    fn the_lights_follow_one_another_without_a_gap() {
        let l = line(&[vec![[0., 0., 0.], [0., 0., 700.]]]);
        for (ahead, most) in [(40., 6), (300., 26), (500., 32)] {
            let look = Look {
                ahead,
                ..Look::CLEAR
            };
            let mut flock = Flock::default();
            for i in 0..1200 {
                flock.step(&l, &look, 1. / 30., 2, 40);
                if i < 60 {
                    continue;
                }
                let f = flock.flyers();
                assert!(f.len() <= most, "{ahead}: {}", f.len());
                assert!(f[0].s < 12.);
                // The one behind is where this one is in under 1.5 s.
                for w in f.windows(2) {
                    let gap = w[1].s - w[0].s;
                    assert!(gap <= 1.5 * 8. * pace(w[0].s), "{gap} at {}", w[0].s);
                }
                assert!(f.last().unwrap().s > ahead - 36., "{ahead} {:?}", f.last());
            }
        }
    }

    #[test]
    fn a_new_line_takes_the_lights_over_without_a_jump() {
        let old = line(&[vec![[0., 0., 0.], [0., 0., 200.]]]);
        let mut flock = Flock::default();
        for _ in 0..300 {
            flock.step(&old, &Look::CLEAR, 1. / 30., 2, 32);
        }
        let before = flock.flyers().to_vec();
        // The player walked 2 m on, and the way bends off after 60 m.
        let new = line(&[vec![[0.5, 0., 2.], [0.5, 0., 60.], [80., 0., 60.]]]);
        flock.follow(&new, [0.; 3]);
        flock.step(&new, &Look::CLEAR, 1. / 30., 0, 32);
        let after = flock.flyers();
        assert!(after.len() >= 6 && after.len() < before.len());
        for f in after {
            let b = before.iter().find(|b| b.key == f.key).unwrap();
            assert!(dist(b.at, f.at) < 0.6, "{b:?} {f:?}");
        }
        for _ in 0..60 {
            flock.step(&new, &Look::CLEAR, 1. / 30., 0, 32);
        }
        for f in flock.flyers() {
            assert!(new.nearest(f.at, f.s).unwrap().1 < 0.02);
        }
        // In another frame the same places have other coordinates.
        let mut there = flock.clone();
        let far = line(&[vec![[256.5, 0., 2.], [256.5, 0., 60.], [336., 0., 60.]]]);
        there.follow(&far, [256., 0., 0.]);
        assert_eq!(there.flyers().len(), flock.flyers().len());
    }
}
