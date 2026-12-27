//! Triangle continuity is topological. Overlap in plan view, a nearby
//! floor and a row of successful point probes are all insufficient.
use super::*;

#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub p: P,
    pub face: usize,
}

#[derive(Clone, Copy)]
struct Exit {
    to: usize,
    side: usize,
    lo: f64,
    hi: f64,
}

struct Face {
    v: [P; 3],
    node: u32,
    tile: BlockId,
    exits: Vec<Exit>,
}

impl Face {
    fn edge(&self, i: usize) -> [P; 2] {
        [self.v[i], self.v[(i + 1) % 3]]
    }
    fn signed(&self, i: usize, p: P) -> f64 {
        let [a, b] = self.edge(i);
        cross(a, b, p)
    }
    fn floor(&self, p: P) -> Option<f64> {
        let [a, b, c] = self.v;
        let w = [self.signed(1, p), self.signed(2, p), self.signed(0, p)];
        if w.iter().any(|&x| x < -1e-8) {
            return None;
        }
        Some((w[0] * a[2] + w[1] * b[2] + w[2] * c[2]) / cross(a, b, c))
    }
    fn permits(&self, e: Exit, p: P) -> bool {
        let [a, b] = self.edge(e.side);
        let t = project(a, b, p);
        t >= e.lo - 1e-8 && t <= e.hi + 1e-8 && dist(mix(a, b, t), p) < 1e-6
    }
}

type Cell = (i32, i32);
fn cell(p: P) -> Cell {
    ((p[0] / 4.).floor() as i32, (p[1] / 4.).floor() as i32)
}
fn cells(ps: &[P], pad: f64) -> impl Iterator<Item = Cell> {
    let range = |i: usize| {
        let v = ps.iter().map(|p| p[i]);
        (((v.clone().fold(f64::INFINITY, f64::min) - pad) / 4.).floor() as i32)
            ..=(((v.fold(f64::NEG_INFINITY, f64::max) + pad) / 4.).floor() as i32)
    };
    let y = range(1);
    range(0).flat_map(move |x| y.clone().map(move |i| (x, i)))
}

// Every fan triangle must have the same winding, and a ring may
// not touch or cross itself. Otherwise the fan can cover a notch.
fn valid_fan(v: &[P]) -> bool {
    if v.len() < 3 || !v.iter().flatten().all(|a| a.is_finite()) {
        return false;
    }
    let sign = cross(v[0], v[1], v[2]).signum();
    if v[1..]
        .windows(2)
        .any(|e| sign * cross(v[0], e[0], e[1]) < 1e-8)
    {
        return false;
    }
    for i in 0..v.len() {
        let (a, b) = (v[i], v[(i + 1) % v.len()]);
        for j in i + 2..v.len() {
            if i == 0 && j + 1 == v.len() {
                continue;
            }
            let (c, d) = (v[j], v[(j + 1) % v.len()]);
            if (0..2).all(|k| a[k].min(b[k]) <= c[k].max(d[k]) && c[k].min(d[k]) <= a[k].max(b[k]))
                && cross(a, b, c) * cross(a, b, d) <= 0.
                && cross(c, d, a) * cross(c, d, b) <= 0.
            {
                return false;
            }
        }
    }
    true
}

// Only adjacent grid sections can weld, with opposed collinear boundaries
// and positive overlap. Both ends must agree on the floor.
fn seam([a, b]: [P; 2], [c, d]: [P; 2]) -> Option<[f64; 2]> {
    let (u, v) = (project(a, b, c), project(a, b, d));
    let (lo, hi) = (0f64.max(v), 1f64.min(u));
    if (hi - lo) * dist(a, b) <= 1e-8 {
        return None;
    }
    for t in [lo, hi] {
        let p = mix(a, b, t);
        let q = mix(c, d, (t - u) / (v - u));
        if dist(p, q) > 1e-7 || (p[2] - q[2]).abs() > 0.25 {
            return None;
        }
    }
    Some([lo, hi])
}

#[derive(Default)]
pub struct Mesh {
    faces: Vec<Face>,
    lookup: HashMap<Cell, Vec<usize>>,
    walls: HashMap<Cell, Vec<[P; 2]>>,
    pub welds: usize,
}

impl Mesh {
    pub fn build(tiles: &[(BlockId, &[Poly])], plain: impl Fn(u32, u32) -> bool) -> Self {
        let mut mesh = Self::default();
        let mut inside = HashMap::new();
        let mut rim = Vec::new();
        for &(tile, polys) in tiles {
            for (node, vs, borders) in polys {
                if !valid_fan(vs) {
                    continue;
                }
                for k in 1..vs.len() - 1 {
                    let mut v = [vs[0], vs[k], vs[k + 1]];
                    let mut border = [
                        k == 1 && borders.contains(&0),
                        borders.contains(&k),
                        k == vs.len() - 2 && borders.contains(&(k + 1)),
                    ];
                    let area = cross(v[0], v[1], v[2]);
                    if area.abs() < 1e-8 {
                        continue;
                    }
                    if area < 0. {
                        v.swap(1, 2);
                        border.swap(0, 2)
                    }
                    let i = mesh.faces.len();
                    mesh.faces.push(Face {
                        v,
                        node: *node,
                        tile,
                        exits: Vec::new(),
                    });
                    for key in cells(&v, 0.) {
                        mesh.lookup.entry(key).or_default().push(i)
                    }
                    for (s, is_border) in border.into_iter().enumerate() {
                        let [a, b] = mesh.faces[i].edge(s);
                        if is_border {
                            if tile.is_grid() {
                                rim.push((i, s))
                            }
                        } else {
                            let key = |p: P| p.map(f64::to_bits);
                            inside
                                .entry((tile, key(a), key(b)))
                                .or_insert_with(Vec::new)
                                .push((i, s));
                        }
                    }
                }
            }
        }
        for (&(tile, a, b), pairs) in &inside {
            if let [(i, s)] = pairs[..]
                && let Some(&[(j, _)]) = inside.get(&(tile, b, a)).map(Vec::as_slice)
                && plain(mesh.faces[i].node, mesh.faces[j].node)
            {
                mesh.faces[i].exits.push(Exit {
                    to: j,
                    side: s,
                    lo: 0.,
                    hi: 1.,
                })
            }
        }
        let mut open = HashMap::<Cell, Vec<(usize, usize)>>::new();
        for &(i, s) in &rim {
            let a = &mesh.faces[i];
            let e = a.edge(s);
            for key in cells(&e, 0.) {
                open.entry(key).or_default().push((i, s))
            }
        }
        // Keep only mutually unambiguous proposals. A one-sided exit
        // can otherwise enter the wrong layer at a stacked seam.
        let mut proposals = HashMap::new();
        let mut groups = Vec::new();
        for (i, s) in rim {
            let a = &mesh.faces[i];
            let t = a.tile;
            let e = a.edge(s);
            let mut mates = Vec::new();
            for key in cells(&e, 0.) {
                for &(j, k) in &open[&key] {
                    let b = &mesh.faces[j];
                    let u = b.tile;
                    if t.area() == u.area()
                        && t.index() == u.index()
                        && t.block().abs_diff(u.block()) + t.region().abs_diff(u.region()) == 1
                        && !mates.iter().any(|x: &Exit| x.to == j)
                        && let Some([lo, hi]) = seam(e, b.edge(k))
                    {
                        mates.push(Exit {
                            to: j,
                            side: s,
                            lo,
                            hi,
                        })
                    }
                }
            }
            mates.sort_by(|a, b| a.lo.total_cmp(&b.lo));
            if mates.windows(2).all(|e| e[0].hi <= e[1].lo + 1e-8) {
                mates.retain(|x| plain(a.node, mesh.faces[x.to].node));
                if !mates.is_empty() {
                    for &exit in &mates {
                        proposals.insert((i, exit.to), exit);
                    }
                    groups.push((i, e, mates));
                }
            }
        }
        let mut accepted = std::collections::HashSet::new();
        for (i, e, mut mates) in groups {
            // A rejected neighbour cannot contribute to the width.
            mates.retain(|x| proposals.contains_key(&(x.to, i)));
            // The other side may subdivide one continuous opening.
            // Merge only where the two opposite faces actually meet
            // at the same height. A sliver alone is never a portal.
            let mut first = 0;
            while first < mates.len() {
                let mut end = first + 1;
                while end < mates.len() {
                    let (left, right) = (mates[end - 1], mates[end]);
                    let p = mix(e[0], e[1], left.hi);
                    let floor = |exit: Exit| mesh.faces[exit.to].floor(p);
                    if (right.lo - left.hi).abs() > 1e-8
                        || !matches!((floor(left),floor(right)), (Some(x),Some(y)) if (x-y).abs()<1e-5)
                    {
                        break;
                    }
                    end += 1;
                }
                let wide = (mates[end - 1].hi - mates[first].lo) * dist(e[0], e[1]) >= 0.05;
                if wide {
                    for &exit in &mates[first..end] {
                        if accepted.insert((i.min(exit.to), i.max(exit.to))) {
                            // Install both directions together. The
                            // reverse interval can itself be a sliver.
                            let back = proposals[&(exit.to, i)];
                            mesh.faces[i].exits.push(exit);
                            mesh.faces[exit.to].exits.push(back);
                            mesh.welds += 2;
                        }
                    }
                }
                first = end;
            }
        }
        for face in &mut mesh.faces {
            face.exits
                .sort_by(|a, b| a.side.cmp(&b.side).then(a.lo.total_cmp(&b.lo)));
            for i in 0..3 {
                let [a, b] = face.edge(i);
                let mut from = 0.;
                let mut add = |l: f64, r: f64| {
                    if r - l > 1e-8 {
                        let edge = [mix(a, b, l), mix(a, b, r)];
                        for key in cells(&edge, 1.5) {
                            mesh.walls.entry(key).or_default().push(edge)
                        }
                    }
                };
                for e in face.exits.iter().filter(|e| e.side == i) {
                    add(from, e.lo);
                    from = e.hi;
                }
                add(from, 1.);
            }
        }
        mesh
    }
    pub fn tile(&self, f: usize) -> BlockId {
        self.faces[f].tile
    }
    pub fn size(&self) -> usize {
        self.faces.len()
    }

    pub fn locate(&self, p: P, node: Option<u32>, tolerance: f64) -> Option<Site> {
        let mut best = None;
        let mut score = f64::INFINITY;
        for &i in self.lookup.get(&cell(p))? {
            let f = &self.faces[i];
            if let Some(h) = f.floor(p) {
                let dh = (h - p[2]).abs();
                let cost = dh
                    + if node.is_some_and(|n| f.node != n) {
                        1.
                    } else {
                        0.
                    };
                if dh <= tolerance && cost < score {
                    best = Some(Site {
                        p: [p[0], p[1], h],
                        face: i,
                    });
                    score = cost;
                }
            }
        }
        best
    }

    // Follow the chord through consecutive triangles. Report each exit
    // with height on both sides. Never jump to a face found by proximity.
    pub fn trace(&self, a: Site, b: Site, mut visit: impl FnMut(P, usize, P)) -> bool {
        let mut f = a.face;
        let mut t = 0.;
        let mut start = a.p;
        for _ in 0..512 {
            let tri = &self.faces[f];
            if f == b.face
                || tri
                    .exits
                    .iter()
                    .any(|&e| e.to == b.face && tri.permits(e, b.p))
            {
                visit(start, f, b.p);
                return true;
            }
            let mut end = 2.;
            let mut side = 0;
            for s in 0..3 {
                let y = tri.signed(s, b.p);
                if y >= -1e-8 {
                    continue;
                }
                let x = tri.signed(s, a.p);
                let u = x / (x - y);
                if u >= t - 1e-7 && u < end {
                    end = u;
                    side = s;
                }
            }
            if end > 1. {
                return false;
            }
            let mut p = mix(a.p, b.p, end);
            let Some(e) = tri
                .exits
                .iter()
                .find(|e| e.side == side && tri.permits(**e, p))
            else {
                return false;
            };
            let Some(h) = tri.floor(p) else { return false };
            p[2] = h;
            visit(start, f, p);
            f = e.to;
            let Some(h) = self.faces[f].floor(p) else {
                return false;
            };
            start = [p[0], p[1], h];
            t = end;
        }
        false
    }
    pub fn visible(&self, a: Site, b: Site) -> bool {
        self.trace(a, b, |_, _, _| {})
    }

    // The reference follows the ordered node pairs. If a graph chord
    // clips a wall, prefer the nearest connected portals in the two
    // original regions. No off-mesh connection is inferred.
    pub fn bridge(&self, a: Site, b: Site) -> Option<Vec<Site>> {
        if self.visible(a, b) {
            return Some(vec![b]);
        }
        self.search(a, b, false).or_else(|| self.search(a, b, true))
    }
    fn search(&self, a: Site, b: Site, expand: bool) -> Option<Vec<Site>> {
        let mut todo = std::collections::BinaryHeap::new();
        let mut cost = HashMap::new();
        let mut via = HashMap::new();
        cost.insert(a.face, 0u64);
        todo.push((std::cmp::Reverse(0u64), a.face));
        let allowed = [self.faces[a.face].node, self.faces[b.face].node];
        while let Some((std::cmp::Reverse(d), i)) = todo.pop() {
            if d != cost[&i] {
                continue;
            }
            if i == b.face {
                let mut out = vec![b];
                let mut j = i;
                while j != a.face {
                    let prev: Site = via[&j];
                    out.push(prev);
                    j = prev.face;
                }
                out.reverse();
                return Some(out);
            }
            let f = &self.faces[i];
            for e in &f.exits {
                if !expand && !allowed.contains(&self.faces[e.to].node) {
                    continue;
                }
                let [v, w] = f.edge(e.side);
                let p = mix(v, w, (e.lo + e.hi) * 0.5);
                let dev = dist(p, nearest(a.p, b.p, p));
                if dev > 9.5
                    || (expand && (dev > 3. || (p[2] - nearest(a.p, b.p, p)[2]).abs() > 2.))
                {
                    continue;
                }
                let last = via.get(&i).map_or(a.p, |x: &Site| x.p);
                let score = d + 1 + ((dist(last, p) * (1. + dev * dev) + dev) * 1000.) as u64;
                if cost.get(&e.to).is_none_or(|&c| score < c) {
                    cost.insert(e.to, score);
                    via.insert(e.to, Site { p, face: i });
                    todo.push((std::cmp::Reverse(score), e.to));
                }
            }
        }
        None
    }
    pub fn closest(&self, p: P) -> (f64, P) {
        let mut best = (1.5, p);
        if let Some(edges) = self.walls.get(&cell(p)) {
            for &[a, b] in edges {
                let q = nearest(a, b, p);
                let d = dist(p, q);
                if d < best.0 && (p[2] - q[2]).abs() < 1.25 {
                    best = (d, q)
                }
            }
        }
        best
    }

    // Don't pull a loop across the end of a wall or a hole, even if
    // the candidate chord itself clears it. Conservative on overpasses.
    pub fn same_side(&self, line: &[Site]) -> bool {
        if line.len() < 3 {
            return true;
        }
        let points: Vec<_> = line.iter().map(|s| s.p).collect();
        let (mut lo, mut hi) = (points[0], points[0]);
        for p in &points {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        for key in cells(&points, 0.) {
            if let Some(edges) = self.walls.get(&key) {
                for &p in edges.iter().flatten() {
                    if p[0] <= lo[0]
                        || p[0] >= hi[0]
                        || p[1] <= lo[1]
                        || p[1] >= hi[1]
                        || p[2] < lo[2] - 1.25
                        || p[2] > hi[2] + 1.25
                    {
                        continue;
                    }
                    let mut winding = 0;
                    let mut a = *points.last().unwrap();
                    for &b in &points {
                        if a[1] <= p[1] && b[1] > p[1] && cross(a, b, p) > 0. {
                            winding += 1
                        }
                        if b[1] <= p[1] && a[1] > p[1] && cross(a, b, p) < 0. {
                            winding -= 1
                        }
                        a = b;
                    }
                    if winding != 0 {
                        return false;
                    }
                }
            }
        }
        true
    }
}
