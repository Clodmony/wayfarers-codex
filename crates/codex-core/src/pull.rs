//! A display copy of a finished walk. Each replacement is independently
//! reversible at exact graph points. Only the path worker uses the mesh.
use crate::{
    coords::BlockId,
    paths::{Graph, Point},
};
use serde::Serialize;
use std::collections::HashMap;
mod band;
mod ground;
mod steps;
pub use ground::{Mesh, Site};
pub use steps::{Edge, Step};

pub type P = [f64; 3];
pub type Poly = (u32, Vec<P>, Vec<usize>);
fn mix(a: P, b: P, t: f64) -> P {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
fn dist(a: P, b: P) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn cross(a: P, b: P, c: P) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn project(a: P, b: P, p: P) -> f64 {
    let (x, y) = (b[0] - a[0], b[1] - a[1]);
    ((p[0] - a[0]) * x + (p[1] - a[1]) * y) / (x * x + y * y).max(1e-16)
}
fn nearest(a: P, b: P, p: P) -> P {
    mix(a, b, project(a, b, p).clamp(0., 1.))
}

pub fn ordinary(g: &Graph, a: u32, b: u32) -> bool {
    a == b
        || (g.walk_edge(a, b)
            && g.walk_edge(b, a)
            && g.descent_action(a, b).is_none()
            && g.descent_action(b, a).is_none())
}

#[derive(Clone, Serialize)]
pub struct Piece {
    pub first: usize,
    pub last: usize,
    pub reason: &'static str,
    pub points: Vec<P>,
    #[serde(serialize_with = "tile_names")]
    pub tiles: Vec<BlockId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<Step>,
}

#[derive(Clone)]
pub struct Plan {
    pub points: Vec<P>,
    pub nodes: Vec<Option<u32>>,
    pub locked: Vec<bool>,
}
impl Plan {
    /// Match only exact, unambiguous graph nodes. Authored steering,
    /// collapsed spans and any missing provenance are hard boundaries.
    pub fn new(g: &Graph, points: &[Point]) -> Self {
        let nodes: Vec<_> = points.iter().map(|&p| g.unique_node(p)).collect();
        let locked = nodes
            .windows(2)
            .map(|v| match v {
                // A judged leg is drawn as it was judged.
                [Some(a), Some(b)] => g.judged(*a, *b) || !ordinary(g, *a, *b),
                _ => true,
            })
            .collect();
        Self {
            points: points.iter().map(|p| p.map(f64::from)).collect(),
            nodes,
            locked,
        }
    }
    fn pinned(&self, i: usize) -> bool {
        i == 0 || i == self.locked.len() || self.locked[i - 1] || self.locked[i]
    }
    fn sites(&self, m: &Mesh) -> Vec<Option<Site>> {
        self.points
            .iter()
            .zip(&self.nodes)
            .map(|(&p, &node)| m.locate(p, node, 0.55))
            .collect()
    }
    pub fn cheap(&self, m: &Mesh) -> (Vec<P>, usize) {
        let mut sites = self.sites(m);
        for (i, s) in sites.iter_mut().enumerate() {
            if !self.pinned(i)
                && let Some(a) = s
            {
                *a = band::inset(m, *a)
            }
        }
        let p: Vec<_> = sites
            .iter()
            .enumerate()
            .map(|(i, s)| {
                s.filter(|a| a.p[..2] != self.points[i][..2])
                    .map_or(self.points[i], |a| a.p)
            })
            .collect();
        let bad = sites
            .windows(2)
            .enumerate()
            .filter(|(i, e)| {
                p[*i..=*i + 1] != self.points[*i..=*i + 1]
                    && !matches!(e,[Some(a),Some(b)] if m.visible(*a,*b))
            })
            .count();
        (p, bad)
    }
    /// The whole way as it was found, nothing smoothed or judged.
    pub fn as_found(&self) -> Vec<Piece> {
        (0..self.locked.len())
            .map(|i| self.original(i, "as found"))
            .collect()
    }

    pub fn original(&self, i: usize, reason: &'static str) -> Piece {
        Piece {
            first: i,
            last: i + 1,
            reason,
            points: self.points[i..=i + 1].to_vec(),
            step: None,
            tiles: Vec::new(),
        }
    }

    pub fn solve(&self, m: &Mesh) -> Vec<Piece> {
        self.checked(m, &|_, _, _| true, None)
    }

    /// Never allow a visual improvement to borrow turn from another
    /// stretch. Count both joins, including the new heading on either side.
    fn better(&self, piece: &Piece, before: Option<P>, after: Option<P>) -> bool {
        let old = &self.points[piece.first..=piece.last];
        let score = |line: &[P]| {
            let mut total = 0.;
            let mut sharp = 0;
            let mut prev = None;
            let mut heading = None::<f64>;
            for p in before.into_iter().chain(line.iter().copied()).chain(after) {
                if let Some(q) = prev
                    && dist(q, p) > 1e-7
                {
                    let a = (p[1] - q[1]).atan2(p[0] - q[0]);
                    if let Some(b) = heading {
                        let d = (a - b).sin().atan2((a - b).cos()).abs();
                        total += d;
                        sharp += usize::from(d >= std::f64::consts::FRAC_PI_4);
                    }
                    heading = Some(a);
                }
                prev = Some(p);
            }
            (total, sharp)
        };
        let (turn, count) = score(&piece.points);
        let (base, corners) = score(old);
        turn + 1e-5 < base && count <= corners
    }

    fn trace(&self, m: &Mesh, first: usize, last: usize, line: &[Site]) -> Option<Piece> {
        let mut points = vec![self.points[first]];
        let mut tiles = Vec::new();
        for e in line.windows(2) {
            if !m.trace(e[0], e[1], |a, f, b| {
                if dist(a, b) < 1e-8 {
                    return;
                }
                if points.len() > 1 {
                    let p = points.last_mut().unwrap();
                    p[2] = (a[2] + p[2]) * 0.5;
                }
                points.push(b);
                tiles.push(m.tile(f));
            }) {
                return None;
            }
        }
        if points.len() < 2 {
            return None;
        }
        *points.last_mut()? = self.points[last];
        Some(Piece {
            first,
            last,
            points,
            step: None,
            tiles,
            reason: "pull",
        })
    }

    fn proposal(&self, area: &Area, first: usize, last: usize, local: bool) -> Option<Piece> {
        let mut seed = vec![area.sites[first]?];
        for &site in &area.sites[first + 1..=last] {
            seed.extend(area.mesh.bridge(*seed.last()?, site?)?);
        }
        let band = band::Band {
            ground: area.mesh,
            plan: &self.points[first..=last],
        };
        let line = if local {
            band.local(&seed)?
        } else {
            band.refine(&seed)?
        };
        let piece = self.trace(area.mesh, first, last, &line)?;
        self.accept(&piece, area.clear).then_some(piece)
    }

    /// Fit whole runs first. A bad patch of scenery, or an approach
    /// forced to double back, need not cost the whole run.
    fn fit(&self, area: &Area, first: usize, last: usize, out: &mut Vec<Piece>) {
        if last - first >= 2 {
            if let Some(piece) = self.proposal(area, first, last, false) {
                out.push(piece);
                return;
            }
            let mid = (first + last) / 2;
            self.fit(area, first, mid, out);
            self.fit(area, mid, last, out);
        } else {
            out.push(self.original(first, "no connection"));
        }
    }

    // A turn at the split belongs to neither half. Try short, overlapping
    // stretches of the remaining original edges, within this connected run
    // only. Never replace a successful pull or step over a pin.
    fn retry(&self, area: &Area, mut i: usize, out: &mut Vec<Piece>) {
        while i + 1 < out.len() {
            let first = out[i].first;
            let count = out[i..]
                .iter()
                .take(4)
                .take_while(|p| p.tiles.is_empty())
                .count();
            for len in (2..=count).rev() {
                if let Some(piece) = self.proposal(area, first, first + len, true)
                    && self.fits_between(&piece, &out[..i], &out[i + len..])
                {
                    out.splice(i..i + len, [piece]);
                    break;
                }
            }
            i += 1;
        }
    }

    // Don't recover one bend at the expense of an already fitted neighbour.
    fn fits_between(&self, p: &Piece, before: &[Piece], after: &[Piece]) -> bool {
        self.joins(p, before.last(), after.first())
            && before
                .split_last()
                .is_none_or(|(left, rest)| self.joins(left, rest.last(), Some(p)))
            && after
                .split_first()
                .is_none_or(|(right, rest)| self.joins(right, Some(p), rest.first()))
    }

    fn within(&self, p: &Piece, mesh: &Mesh) -> bool {
        let band = band::Band {
            plan: &self.points[p.first..=p.last],
            ground: mesh,
        };
        p.points.windows(2).all(|e| {
            let n = (dist(e[0], e[1]) * 2.).ceil().max(1.) as usize;
            (0..=n).all(|i| band.inside(mix(e[0], e[1], i as f64 / n as f64)))
        })
    }

    // A kept tail can save enough turn farther on to hide a much
    // sharper entrance. Check the actual approach in isolation too.
    fn worse_join(&self, p: &Piece, left: Option<P>) -> bool {
        let Some(a) = left else { return false };
        let b = p.points[0];
        let turn = |c: P| {
            cross(a, b, c)
                .abs()
                .atan2((b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]))
        };
        matches!(p.reason, "shared" | "retained")
            && turn(p.points[1]) > turn(self.points[p.first + 1]) + 1e-5
    }

    fn accept(&self, piece: &Piece, clear: &Clear<'_>) -> bool {
        let left = piece.first.checked_sub(1).map(|i| self.points[i]);
        let right = self.points.get(piece.last + 1).copied();
        !self.worse_join(piece, left)
            && ((piece.reason == "retained" && piece.first == 0) || self.better(piece, left, right))
            && piece
                .tiles
                .iter()
                .zip(piece.points.windows(2))
                .all(|(&t, v)| clear(t, v[0], v[1]))
    }

    pub fn checked(
        &self,
        m: &Mesh,
        clear: &Clear<'_>,
        previous: Option<(&Plan, &[Piece])>,
    ) -> Vec<Piece> {
        let sites = self.sites(m);
        let area = Area {
            mesh: m,
            sites: &sites,
            clear,
        };
        let tail = previous
            .map(|(old, line)| self.shared(&area, old, line))
            .unwrap_or_default();
        let limit = tail.first().map_or(self.locked.len(), |p| p.first);
        let mut out = Vec::new();
        let mut i = 0;
        while i < limit {
            if self.locked[i] {
                out.push(self.original(i, "pin"));
                i += 1;
                continue;
            }
            let start = i;
            while i < limit && i - start < 48 && !self.locked[i] {
                let (Some(a), Some(b)) = (sites[i], sites[i + 1]) else {
                    break;
                };
                if m.bridge(a, b).is_none() {
                    break;
                }
                i += 1;
            }
            if i == start {
                out.push(self.original(i, "no connection"));
                i += 1;
            } else {
                let begin = out.len();
                self.fit(&area, start, i, &mut out);
                self.retry(&area, begin, &mut out);
            }
        }
        out.extend(tail);
        self.validate(out)
    }

    fn joins(&self, p: &Piece, before: Option<&Piece>, after: Option<&Piece>) -> bool {
        if p.tiles.is_empty() {
            return true;
        }
        // Only the first point can be clipped beside the player. A
        // section that follows another must meet it at the exact pin.
        if p.first > 0 && p.points[0] != self.points[p.first] {
            return false;
        }
        if p.reason == "retained" && p.first == 0 {
            return true;
        }
        let left = before.map(|q| q.points[q.points.len() - 2]);
        let right = after.map(|q| q.points[1]);
        !self.worse_join(p, left) && self.better(p, left, right)
    }

    pub fn validate(&self, mut out: Vec<Piece>) -> Vec<Piece> {
        // Neighbouring replacements can change each other's entry
        // angle. Recheck after every rejection until all joins pass.
        while let Some(k) = out
            .iter()
            .enumerate()
            .position(|(k, p)| !self.joins(p, out[..k].last(), out.get(k + 1)))
            .or_else(|| crossing(&out))
        {
            let p = &out[k];
            let old = (p.first..p.last).map(|i| self.original(i, "no connection"));
            out.splice(k..=k, old);
        }
        out
    }

    // Work back from the destination. Only keep exact common edges,
    // including their action status. If the join bisects an old pull,
    // trace a new approach from a common node to the retained line.
    pub fn common(&self, old: &Plan) -> usize {
        let mut n = 0;
        for (i, j) in (0..self.locked.len())
            .rev()
            .zip((0..old.locked.len()).rev())
        {
            if self.points[i..=i + 1] != old.points[j..=j + 1]
                || self.nodes[i..=i + 1] != old.nodes[j..=j + 1]
                || self.locked[i] != old.locked[j]
            {
                break;
            }
            n += 1;
        }
        n
    }

    /// While the archives load, carry intact, already-checked pieces
    /// back to the first common anchor. A changed approach starts raw.
    pub(crate) fn interim(&self, old: &Drawing) -> Option<Drawing> {
        let common = self.common(&old.plan);
        let n = self.locked.len();
        let end = old.plan.locked.len();
        let start = end - common;
        let mut result = Vec::new();
        for p in old.pieces.iter().filter(|p| p.last > start) {
            if p.first < start {
                if common != n {
                    continue;
                }
                // No new approach at all. The same cursor as on the
                // previous frame clips this line at the player.
                let mut piece = p.clone();
                piece.first = 0;
                piece.last = n - (end - p.last);
                result.push(piece);
                continue;
            }
            let first = n - (end - p.first);
            if first > 0 && p.points[0] != self.points[first] {
                continue;
            }
            if result.is_empty() {
                result.extend((0..first).map(|i| self.original(i, "no connection")));
            }
            result.push(Piece {
                first,
                reason: if p.first == start && first > 0 && !p.tiles.is_empty() {
                    "shared"
                } else {
                    p.reason
                },
                last: n - (end - p.last),
                ..p.clone()
            });
        }
        if result
            .iter()
            .all(|p| p.tiles.is_empty() && p.step.is_none())
        {
            return None;
        }
        Some(Drawing {
            plan: self.clone(),
            pieces: self.validate(result),
        })
    }

    fn shared(&self, area: &Area, old: &Plan, line: &[Piece]) -> Vec<Piece> {
        let start = old.locked.len() - self.common(old);
        let shift = |i: usize| self.locked.len() - (old.locked.len() - i);
        let mut tail = Vec::new();
        for p in line.iter().filter(|p| p.last > start) {
            if p.first >= start {
                // A player-clipped start is not an anchor for a later
                // replan approaching that same point from elsewhere.
                if shift(p.first) > 0 && p.points[0] != old.points[p.first] {
                    continue;
                }
                tail.push(Piece {
                    first: shift(p.first),
                    reason: if p.first == start && shift(p.first) > 0 && !p.tiles.is_empty() {
                        "shared"
                    } else {
                        p.reason
                    },
                    last: shift(p.last),
                    ..p.clone()
                });
                continue;
            }
            let last = shift(p.last);
            // A changed first step can meet the retained line before
            // reaching its first shared graph centre. Never bypass an
            // action or use a previous solution across a missing patch.
            let common = shift(start);
            let begin = if common == 1 && !self.locked[0] {
                0
            } else {
                common
            };
            for first in begin..last {
                let Some(a) = area.sites[first] else { continue };
                let cost = |p: P| dist(a.p, p) + 2. * (p[2] - a.p[2]).abs();
                let Some((k, _)) = p
                    .points
                    .iter()
                    .enumerate()
                    .min_by(|(_, x), (_, y)| cost(**x).total_cmp(&cost(**y)))
                else {
                    continue;
                };
                let mut kept = None;
                for j in k..p.points.len() - 1 {
                    let at = p.points[j];
                    if cost(at) > 9.75 {
                        break;
                    }
                    let Some(b) = area.mesh.locate(at, None, 0.55) else {
                        continue;
                    };
                    // When the player is already beside the shared
                    // line, clip its start. The cursor never draws the
                    // lateral chord. Require a visible approach on this
                    // floor, even though no new segment is drawn.
                    if first == 0
                        && (cost(at) <= 5. || (common == 0 && j == k))
                        && area.mesh.visible(a, b)
                    {
                        let clipped = Piece {
                            first,
                            last,
                            points: p.points[j..].to_vec(),
                            step: None,
                            tiles: p.tiles[j..].to_vec(),
                            // Pure cursor advance within an already accepted
                            // run. Do not compare a clipped old line to a
                            // differently clipped graph at every step.
                            reason: if common == 0 && j == k {
                                "retained"
                            } else {
                                "pull"
                            },
                        };
                        if self.within(&clipped, area.mesh) && self.accept(&clipped, area.clear) {
                            kept = Some(clipped);
                            break;
                        }
                    }
                    if first < common {
                        continue;
                    }
                    let Some(mut join) = self.trace(area.mesh, first, last, &[a, b]) else {
                        continue;
                    };
                    join.reason = "shared";
                    *join.points.last_mut().unwrap() = at;
                    join.points.extend_from_slice(&p.points[j + 1..]);
                    join.tiles.extend_from_slice(&p.tiles[j..]);
                    if self.within(&join, area.mesh) && self.accept(&join, area.clear) {
                        kept = Some(join);
                        break;
                    }
                }
                if let Some(piece) = kept {
                    tail.push(piece);
                    break;
                }
            }
        }
        tail
    }
}

pub type Clear<'a> = dyn Fn(BlockId, P, P) -> bool + 'a;
struct Area<'a> {
    mesh: &'a Mesh,
    sites: &'a [Option<Site>],
    clear: &'a Clear<'a>,
}
fn tile_names<S: serde::Serializer>(tiles: &[BlockId], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(tiles.iter().map(|t| t.name()))
}
fn crossing(pieces: &[Piece]) -> Option<usize> {
    let edges: Vec<_> = pieces
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.points.windows(2).map(move |v| (i, v[0], v[1])))
        .collect();
    for (k, &(i, a, b)) in edges.iter().enumerate() {
        for &(j, c, d) in edges.iter().skip(k + 2) {
            if pieces[i].tiles.is_empty() && pieces[j].tiles.is_empty() {
                continue;
            }
            if (0..2).any(|axis| {
                a[axis].max(b[axis]) < c[axis].min(d[axis])
                    || c[axis].max(d[axis]) < a[axis].min(b[axis])
            }) {
                continue;
            }
            let (x, y, u, v) = (
                cross(c, d, a),
                cross(c, d, b),
                cross(a, b, c),
                cross(a, b, d),
            );
            if x * y < 0.
                && u * v < 0.
                && (mix(a, b, x / (x - y))[2] - mix(c, d, u / (u - v))[2]).abs() < 0.8
            {
                return Some(if !pieces[i].tiles.is_empty() { i } else { j });
            }
        }
    }
    None
}

/// Separate from the route, including its run indices, costs and progress.
pub struct Drawing {
    pub plan: Plan,
    pub pieces: Vec<Piece>,
}

impl Drawing {
    /// Local indices for the same window counted back from the stop.
    /// Never truncate a retained piece at an arbitrary new endpoint.
    pub fn window(&self, offset: usize, count: usize) -> Option<Self> {
        let last = self.plan.locked.len().checked_sub(offset)?;
        let end = self.pieces.partition_point(|p| p.last <= last);
        if end == 0 || self.pieces[end - 1].last != last {
            return None;
        }
        let begin = self.pieces[..end].partition_point(|p| p.last <= last.saturating_sub(count));
        let first = self.pieces.get(begin)?.first;
        let mut pieces = self.pieces[begin..end].to_vec();
        for p in &mut pieces {
            p.first -= first;
            p.last -= first
        }
        Some(Self {
            plan: Plan {
                points: self.plan.points[first..=last].to_vec(),
                nodes: self.plan.nodes[first..=last].to_vec(),
                locked: self.plan.locked[first..last].to_vec(),
            },
            pieces,
        })
    }

    /// The action split was computed on the unmodified graph walk.
    /// Never bridge an endpoint lost to clipping.
    pub fn run(&self, range: std::ops::Range<usize>) -> Option<Vec<Point>> {
        if range.len() < 2 {
            return None;
        }
        let mut next = range.start;
        let mut out = Vec::new();
        for p in self.pieces.iter().skip_while(|p| p.last <= range.start) {
            if p.first != next || p.last >= range.end {
                return None;
            }
            if out.is_empty() {
                out.push(p.points[0].map(|x| x as f32));
            }
            match &p.step {
                Some(Step::Walk(samples)) => {
                    out.extend_from_slice(samples);
                    out.push(p.points.last()?.map(|x| x as f32));
                }
                Some(Step::Edge { .. }) => return None,
                None => out.extend(p.points[1..].iter().map(|v| v.map(|x| x as f32))),
            }
            next = p.last;
            if next + 1 == range.end {
                return Some(out);
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn rect(n: u32, x: f64, r: f64, z: f64, edges: &[usize]) -> Poly {
        (
            n,
            vec![[x, 0., z], [r, 0., z], [r, 4., z], [x, 4., z]],
            edges.to_vec(),
        )
    }
    fn trace(tiles: &[(BlockId, &[Poly])], h: f64) -> bool {
        let m = Mesh::build(tiles, |_, _| true);
        let a = m.locate([0.5, 1.5, 0.], None, 0.01).unwrap();
        let b = m.locate([3.5, 1.5, h], None, 0.01).unwrap();
        m.visible(a, b)
    }
    const CLOSED: [usize; 4] = [0, 1, 2, 3];
    #[test]
    fn rejects_a_loop_at_the_join_but_not_a_bridge() {
        let check = |h| {
            crossing(&[
                Piece {
                    first: 0,
                    last: 1,
                    reason: "pull",
                    points: vec![[0., 0., 0.], [2., 2., 0.], [2., 0., h]],
                    step: None,
                    tiles: vec![BlockId::NONE; 2],
                },
                Piece {
                    first: 1,
                    last: 2,
                    reason: "no connection",
                    points: vec![[2., 0., h], [0., 2., h]],
                    step: None,
                    tiles: Vec::new(),
                },
            ])
        };
        assert_eq!(check(0.25), Some(0));
        assert_eq!(check(3.), None);
    }

    #[test]
    fn missing_mesh_scenery_and_an_extra_turn_preserve_the_original() {
        let points = vec![[1., 1., 0.], [4., 2., 0.], [8., 1., 0.]];
        let plan = Plan {
            points: points.clone(),
            nodes: vec![None; 3],
            locked: vec![false; 2],
        };
        let tile = BlockId::from_parts(60, 40, 40, 0);
        let m = Mesh::build(&[(tile, &[rect(0, 0., 10., 0., &CLOSED)])], |_, _| true);
        let denied = plan.checked(&m, &|_, _, _| false, None);
        for pieces in [plan.solve(&Mesh::default()), denied] {
            assert!(pieces.iter().all(|p| p.reason != "pull"));
            let display = Drawing {
                plan: plan.clone(),
                pieces,
            };
            assert_eq!(
                display.run(0..3),
                Some(points.iter().map(|p| p.map(|x| x as f32)).collect())
            );
        }
        let mut pieces = plan.solve(&m);
        assert_eq!(pieces.len(), 1);
        pieces[0].points = vec![points[0], [1., 3., 0.], [5., 1., 0.], points[2]];
        assert!(plan.validate(pieces).iter().all(|p| p.reason != "pull"));
    }

    #[test]
    fn scenery_in_one_half_does_not_cost_the_bend_at_the_split() {
        let tile = BlockId::from_parts(60, 40, 40, 0);
        let m = Mesh::build(&[(tile, &[rect(0, 0., 10., 0., &CLOSED)])], |_, _| true);
        let mut plan = Plan {
            points: vec![[1., 2., 0.], [3., 0.8, 0.], [5., 2., 0.], [7., 1., 0.]],
            nodes: vec![None; 4],
            locked: vec![false; 3],
        };
        // The whole stretch and the right half end in blocked scenery.
        // The left half alone is a single edge and can't remove the bend.
        let clear = |id, a: P, b: P| id == tile && a[0].max(b[0]) < 6.;
        let pieces = plan.checked(&m, &clear, None);
        assert_eq!(pieces.len(), 2);
        let p = &pieces[0];
        assert_eq!((p.first, p.last, p.reason), (0, 2, "pull"));
        assert!(p.points.windows(2).all(|e| clear(tile, e[0], e[1])));
        assert_eq!(pieces[1].points, plan.points[2..]);

        plan.locked[1] = true;
        let pinned = plan.checked(&m, &clear, None);
        assert_eq!(pinned[1].reason, "pin");
        assert!(pinned.iter().all(|p| p.tiles.is_empty()));
    }

    #[test]
    fn a_short_fit_can_avoid_an_extra_turn_near_a_wall() {
        let m = Mesh::build(
            &[(BlockId::NONE, &[rect(0, 0., 10., 0., &CLOSED)])],
            |_, _| true,
        );
        let plan = Plan {
            points: vec![[1., 0.3, 0.], [4., 0.4, 0.], [7., 0.3, 0.]],
            nodes: vec![None; 3],
            locked: vec![false; 2],
        };
        let area = Area {
            mesh: &m,
            sites: &plan.sites(&m),
            clear: &|_, _, _| true,
        };
        assert!(plan.proposal(&area, 0, 2, false).is_none());
        let pieces = plan.solve(&m);
        assert_eq!(pieces.len(), 1);
        assert!(plan.better(&pieces[0], None, None));
        assert!(pieces[0].points.iter().all(|p| p[1] >= 0.3));
    }

    #[test]
    fn a_retry_must_preserve_the_previous_pulls_turn_saving() {
        let plan = Plan {
            points: vec![
                [-1., -0.75, 0.],
                [0., 0., 0.],
                [1., 0.5, 0.],
                [2., 0., 0.],
                [3., 1., 0.],
                [4., -1., 0.],
            ],
            nodes: vec![None; 6],
            locked: vec![true, false, false, false, false],
        };
        let pull = |i| Piece {
            first: i,
            last: i + 2,
            points: vec![plan.points[i], plan.points[i + 2]],
            tiles: vec![BlockId::NONE],
            reason: "pull",
            step: None,
        };
        let before = [plan.original(0, "pin"), pull(1)];
        let retry = pull(3);
        assert!(plan.accept(&before[1], &|_, _, _| true));
        assert!(plan.accept(&retry, &|_, _, _| true));
        assert!(plan.joins(&retry, before.last(), None));
        assert!(!plan.fits_between(&retry, &before, &[]));
    }

    #[test]
    fn changing_the_approach_keeps_the_shared_line_and_its_lights() {
        let tile = BlockId::from_parts(60, 40, 40, 0);
        let m = Mesh::build(&[(tile, &[rect(0, 0., 40., 0., &CLOSED)])], |_, _| true);
        let mut plan = Plan {
            points: vec![
                [1., 2., 0.],
                [2., 2., 0.],
                [3., 2., 0.],
                [7., 1., 0.],
                [23., 3., 0.],
                [39., 2., 0.],
            ],
            nodes: vec![None; 6],
            locked: vec![true, true, false, false, false],
        };
        let old = plan.clone();
        let pieces = old.solve(&m);
        let drawing = Drawing {
            plan: old.clone(),
            pieces: pieces.clone(),
        };
        let kept = drawing.window(0, 3).unwrap();
        assert_eq!(kept.pieces[0].first, 0);
        assert_eq!(kept.run(0..4), drawing.run(2..6));
        assert!(drawing.window(1, 2).is_none());
        assert_eq!(pieces.last().unwrap().reason, "pull");
        plan.points[0][1] = 3.;
        let line = plan.checked(&m, &|_, _, _| true, Some((&old, &pieces)));
        assert_eq!(line.last().unwrap().points, pieces.last().unwrap().points);
        let lights = |p: &[Piece]| {
            let points: Vec<_> = p
                .last()
                .unwrap()
                .points
                .iter()
                .map(|&[x, y, z]| [x as f32, z as f32, y as f32])
                .collect();
            let c = crate::curve::Curve::new(&points);
            (0..12)
                .map(|i| c.at(c.len() - i as f32 * crate::line::STEP))
                .collect::<Vec<_>>()
        };
        assert_eq!(lights(&pieces), lights(&line));
        plan.locked[3] = true;
        let pinned = plan.checked(&m, &|_, _, _| true, Some((&old, &pieces)));
        assert!(pinned.iter().any(|p| p.first == 3 && p.reason == "pin"));
    }

    #[test]
    fn skips_a_notch_and_an_invalid_ring() {
        let tile = BlockId::from_parts(60, 40, 40, 0);
        for v in [
            vec![
                [0., 0., 0.],
                [4., 0., 0.],
                [4., 4., 0.],
                [3., 1., 0.],
                [0., 4., 0.],
            ],
            vec![[0., 0., 0.], [1., 2., 0.], [0., 2., 0.], [1., 0., 0.]],
            vec![[0., 0., 0.], [1., 2., 0.], [1., 2., 0.], [1., 0., 0.]],
        ] {
            let mesh = Mesh::build(&[(tile, &[(0, v, vec![])])], |_, _| true);
            assert_eq!(mesh.size(), 0);
        }
    }

    #[test]
    fn seams_require_a_mutually_unambiguous_continuous_opening() {
        let a = BlockId::from_parts(60, 40, 40, 0);
        let b = BlockId::from_parts(60, 41, 40, 0);
        let slice = |node, x, y, h| {
            let mut v = rect(node, x, x + 1., h, &CLOSED);
            for p in &mut v.1 {
                p[1] = p[1] * 0.0075 + y
            }
            v
        };
        let left = rect(0, 0., 1., 0., &CLOSED);
        let make = |l: &[Poly], r: &[Poly]| Mesh::build(&[(a, l), (b, r)], |_, _| true);
        let narrow = slice(1, 1., 1., 0.);
        assert_eq!(
            make(std::slice::from_ref(&left), std::slice::from_ref(&narrow)).welds,
            0
        );
        let split = [narrow, slice(2, 1., 1.03, 0.)];
        assert_eq!(make(std::slice::from_ref(&left), &split).welds, 4);
        assert_eq!(
            make(&[left, rect(3, 0., 1., 0.15, &CLOSED)], &split).welds,
            0
        );
    }

    #[test]
    fn a_changed_approach_cannot_sharpen_the_join_beside_a_door() {
        let points = vec![
            [0., 1., 0.],
            [1., 1., 0.],
            [2., 1., 0.],
            [2., 2., 0.],
            [4., 2., 0.],
            [5., 2., 0.],
        ];
        let plan = Plan {
            points: points.clone(),
            nodes: vec![None; 6],
            locked: vec![true, false, false, false, true],
        };
        let tail = Piece {
            first: 1,
            last: 4,
            reason: "retained",
            points: vec![points[1], points[4]],
            step: None,
            tiles: vec![BlockId::NONE],
        };
        assert!(!plan.accept(&tail, &|_, _, _| true));
        let old = plan.original(0, "pin");
        let door = plan.original(4, "pin");
        assert!(plan.better(&tail, Some(points[0]), Some(points[5])));
        let checked = plan.validate(vec![old, tail, door]);
        assert_eq!(checked.len(), 5);
        assert_eq!(checked.last().unwrap().points, points[4..]);
    }

    #[test]
    fn accepts_only_continuous_open_faces() {
        let id = BlockId::from_parts(60, 40, 40, 0);
        let pair =
            |x, h, edges: &[usize]| [rect(0, 0., 2., 0., &[0, 2, 3]), rect(1, x, 4., h, edges)];
        assert!(trace(&[(id, &pair(2., 0., &[0, 1, 2]))], 0.));
        assert!(!trace(&[(id, &pair(2.001, 0., &[0, 1, 2]))], 0.)); // thin gap
        assert!(!trace(&[(id, &pair(2., 0., &CLOSED))], 0.)); // wall
        assert!(!trace(&[(id, &pair(1., 3., &[0, 1, 2]))], 3.)); // overpass
        assert!(!trace(&[(id, &pair(2., -5., &[0, 1, 2]))], -5.)); // drop
    }
    #[test]
    fn seam_requires_opposed_overlap_and_matching_height() {
        let a = BlockId::from_parts(60, 40, 40, 0);
        let b = BlockId::from_parts(60, 41, 40, 0);
        let check = |x, h| {
            trace(
                &[
                    (a, &[rect(0, 0., 2., 0., &CLOSED)]),
                    (b, &[rect(1, x, 4., h, &CLOSED)]),
                ],
                h,
            )
        };
        assert!(check(2., 0.1));
        assert!(!check(2.002, 0.1));
        assert!(!check(2., 1.));
    }
    #[test]
    fn never_pulls_through_a_door_and_keeps_the_destination() {
        let tile = BlockId::from_parts(60, 40, 40, 0);
        let m = Mesh::build(&[(tile, &[rect(0, 0., 20., 0., &CLOSED)])], |_, _| true);
        let points = vec![
            [1., 2., 0.],
            [3., 1., 0.],
            [6., 2., 0.],
            [9., 2., 0.],
            [10., 3., 0.],
            [19., 2., 0.],
        ];
        let plan = Plan {
            points: points.clone(),
            nodes: vec![None; 6],
            locked: vec![false, false, true, false, false],
        };
        let solved = plan.solve(&m);
        assert_eq!(solved.len(), 3);
        assert_eq!(solved[0].points.first(), points.first());
        assert_eq!(solved[0].points.last(), Some(&points[2]));
        assert_eq!(solved[1].points, points[2..4]);
        assert_eq!(solved[2].points.first(), Some(&points[3]));
        assert_eq!(solved[2].points.last(), points.last());
        assert!(solved[0].points.iter().all(|p| (p[1] - 2.).abs() < 1e-6));
    }
    #[test]
    fn pulls_cannot_leave_the_plan_or_switch_sides_of_a_pillar() {
        let tile = BlockId::from_parts(60, 40, 40, 0);
        let m = Mesh::build(&[(tile, &[rect(0, 0., 30., 0., &CLOSED)])], |_, _| true);
        let sites = |p: P| Site { p, face: 0 };
        assert!(!m.same_side(&[
            sites([-1., -1., 0.]),
            sites([2., -1., 0.]),
            sites([2., 2., 0.]),
            sites([-1., 2., 0.])
        ]));
        let a = m.locate([1., 2., 0.], None, 0.1).unwrap();
        let b = m.locate([29., 2., 0.], None, 0.1).unwrap();
        let band = band::Band {
            ground: &m,
            plan: &[a.p, [1., 20., 0.], [29., 20., 0.], b.p],
        };
        assert!(band.refine(&[a, b]).is_none());
    }
}
