//! Recover a local corridor from a loaded block's original navmesh.
//! Only reciprocal geometric portals are walking adjacency. Off-mesh
//! actions and changes of block are resolved outside this search.
use crate::{navmesh::NavMesh, pathgraph::to_point};
use codex_core::{
    corridor::{Budget, Floor, Profile, Surface, Walk, covered_by, footprint_by},
    paths::Point,
};
use std::collections::{HashMap, VecDeque};

/// One portal in map coordinates. Retain the original edge for checks
/// against both the active gates and the player's measured width.
#[derive(Debug, Clone, Copy)]
pub struct Portal {
    pub from: u32,
    pub to: u32,
    pub edge: [Point; 2],
}

impl Portal {
    pub fn inset(&self, radius: f32) -> Option<[Point; 2]> {
        let [a, b] = self.edge;
        let width = (a[0] - b[0]).hypot(a[1] - b[1]);
        if !width.is_finite() || !radius.is_finite() || radius <= 0. || width <= radius * 2. {
            return None;
        }
        let fraction = radius / width;
        Some([fraction, 1. - fraction].map(|t| std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))))
    }
}

/// The entire usable interval must match on both original borders.
/// Quantized node centres or a single touching midpoint cannot prove a seam.
fn shared_border([a, b]: [Point; 2], [c, d]: [Point; 2], profile: Profile) -> Option<[Point; 2]> {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let norm = dx.hypot(dy);
    if !norm.is_finite() || norm <= 2. * profile.radius {
        return None;
    }
    let project = |p: Point| ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (norm * norm);
    let (v, w) = (project(c), project(d));
    let (lo, hi) = (w.max(0.), v.min(1.));
    if !v.is_finite() || !w.is_finite() || (hi - lo) * norm <= 2. * profile.radius {
        return None;
    }
    let at = |t: f32| {
        let u = (t - v) / (w - v);
        let p: Point = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
        let q: Point = std::array::from_fn(|i| c[i] + u * (d[i] - c[i]));
        ((p[0] - q[0]).hypot(p[1] - q[1]) <= 0.001
            && (p[2] - q[2]).abs() <= profile.tolerance.min(profile.step))
        .then_some(p)
    };
    Some([at(lo)?, at(hi)?])
}

pub struct Corridor {
    pub portals: Vec<Portal>,
    triangles: Vec<[Point; 3]>,
    sides: Vec<[Point; 3]>,
}

fn face_triangles(
    mesh: &NavMesh,
    face: u32,
    vertex: impl Fn(u32) -> Option<Point>,
) -> Option<Vec<[Point; 3]>> {
    let mut triangles = Vec::new();
    // Navmesh faces are convex. Reject broken loops instead of
    // building a fan across unknown ground.
    let edges = mesh.face_edges(face as usize);
    if edges.len() < 3
        || edges
            .iter()
            .zip(edges.iter().cycle().skip(1))
            .any(|(a, b)| a.b != b.a)
    {
        return None;
    }
    let origin = vertex(edges[0].a)?;
    let mut winding = 0.;
    for edge in &edges[1..edges.len() - 1] {
        let a = vertex(edge.a)?;
        let b = vertex(edge.b)?;
        let cross =
            (a[0] - origin[0]) * (b[1] - origin[1]) - (a[1] - origin[1]) * (b[0] - origin[0]);
        if cross * winding < 0. {
            return None;
        }
        if cross != 0. {
            triangles.push([origin, a, b]);
            winding = cross;
        }
    }
    if winding == 0. {
        return None;
    }
    Some(triangles)
}

/// Recover one chain of faces without crossing a gated edge, user edge
/// or a point contact. The caller restricts the search to the ordered
/// walk's region, state and allowed movement mode.
pub fn recover(
    mesh: &NavMesh,
    offset: Point,
    first: u32,
    last: u32,
    radius: f32,
    limit: usize,
    allowed: impl Fn(&Portal) -> bool,
) -> Option<Corridor> {
    if first as usize >= mesh.faces.len() || last as usize >= mesh.faces.len() || limit == 0 {
        return None;
    }
    let vertex = |v: u32| {
        let p = mesh.vertices.get(v as usize)?;
        let q = to_point(std::array::from_fn(|i| p[i] + offset[i]));
        q.iter().all(|v| v.is_finite()).then_some(q)
    };
    let mut parent = HashMap::from([(first, None::<Portal>)]);
    let mut queue = VecDeque::from([first]);
    while let Some(from) = queue.pop_front() {
        if from == last {
            break;
        }
        for edge in mesh.face_edges(from as usize) {
            let Some(to) = edge.opposite() else { continue };
            if parent.contains_key(&to) || to as usize >= mesh.faces.len() {
                continue;
            }
            if !mesh
                .face_edges(to as usize)
                .iter()
                .any(|twin| twin.opposite() == Some(from) && twin.a == edge.b && twin.b == edge.a)
            {
                continue;
            }
            let portal = Portal {
                from,
                to,
                edge: [vertex(edge.a)?, vertex(edge.b)?],
            };
            if portal.inset(radius).is_none() || !allowed(&portal) {
                continue;
            }
            if parent.len() >= limit {
                return None;
            }
            parent.insert(to, Some(portal));
            queue.push_back(to);
        }
    }
    let mut triangles = Vec::new();
    let mut portals = Vec::new();
    let mut face = last;
    loop {
        let portal = parent.get(&face)?;
        triangles.extend(face_triangles(mesh, face, vertex)?);
        let Some(portal) = portal else { break };
        portals.push(*portal);
        face = portal.from;
    }
    portals.reverse();
    Some(Corridor {
        portals,
        triangles,
        sides: Vec::new(),
    })
}

struct InCorridor<'a, S> {
    solids: &'a S,
    triangles: &'a [[Point; 3]],
    sides: &'a [[Point; 3]],
    tolerance: f32,
}

impl<S: Surface> Surface for InCorridor<'_, S> {
    fn floor(&self, point: Point, tolerance: f32) -> Option<Floor> {
        self.solids.floor(point, tolerance)
    }
    fn clear(&self, a: Point, b: Point, radius: f32, height: f32) -> bool {
        self.solids.clear(a, b, radius, height)
    }
    fn covered(&self, a: Point, b: Point) -> bool {
        self.solids.covered(a, b)
            && covered_by(self.triangles.iter().copied(), a, b, self.tolerance)
    }

    fn footprint(&self, a: Point, b: Point, radius: f32) -> bool {
        self.solids.footprint(a, b, radius)
            && footprint_by(
                self.triangles.iter().chain(self.sides).copied(),
                a,
                b,
                radius,
                self.tolerance,
            )
    }

    fn covered_side(&self, a: Point, b: Point) -> bool {
        self.solids.covered_side(a, b)
            && covered_by(
                self.triangles.iter().chain(self.sides).copied(),
                a,
                b,
                self.tolerance,
            )
    }
}

impl Corridor {
    /// Guide the local search through the inset portals. Each shortcut
    /// must pass both the surface test and the independent solid sweep.
    pub fn walk(
        &self,
        solids: &impl Surface,
        profile: Profile,
        start: Point,
        end: Point,
        budget: Budget,
    ) -> Walk {
        let mut points = vec![start];
        for portal in &self.portals {
            let Some([a, b]) = portal.inset(profile.radius) else {
                return Walk {
                    points: vec![],
                    complete: false,
                };
            };
            points.push(std::array::from_fn(|i| (a[i] + b[i]) * 0.5));
        }
        points.push(end);
        let surface = InCorridor {
            solids,
            triangles: &self.triangles,
            sides: &self.sides,
            tolerance: profile.tolerance,
        };
        profile.walk(&surface, &points, budget)
    }
}

/// One reloaded mesh section and its verified face-to-node table.
/// Reuse the inverse lookup for every search in this tile.
pub struct Section {
    mesh: NavMesh,
    offset: Point,
    nodes: Box<[u32]>,
    faces: Box<[(u32, u32)]>,
}

impl Section {
    pub fn new(mesh: NavMesh, offset: Point, nodes: Vec<u32>) -> Option<Self> {
        if mesh.faces.len() != nodes.len() {
            return None;
        }
        let mut faces: Box<[_]> = nodes
            .iter()
            .enumerate()
            .map(|(i, &n)| (n, i as u32))
            .collect();
        faces.sort_unstable();
        Some(Self {
            mesh,
            offset,
            nodes: nodes.into_boxed_slice(),
            faces,
        })
    }

    pub(crate) fn bytes(&self) -> usize {
        fn storage<T>(v: &Vec<T>) -> usize {
            v.capacity() * size_of::<T>()
        }
        size_of::<Self>()
            + size_of_val(&*self.nodes)
            + size_of_val(&*self.faces)
            + storage(&self.mesh.vertices)
            + storage(&self.mesh.edges)
            + storage(&self.mesh.faces)
    }

    fn faces(&self, node: u32) -> &[(u32, u32)] {
        &self.faces[self.faces.partition_point(|&(n, _)| n < node)
            ..self.faces.partition_point(|&(n, _)| n <= node)]
    }

    /// Search only in the chosen component. A nearby wall or floor
    /// with the same map coordinates cannot supply a missing endpoint.
    fn containing(&self, node: u32, at: Point, tolerance: f32) -> Option<u32> {
        let point = |i: u32| {
            let v = self.mesh.vertices[i as usize];
            to_point(std::array::from_fn(|k| v[k] + self.offset[k]))
        };
        self.faces(node).iter().map(|&(_, f)| f).find(|&f| {
            let edges = self.mesh.face_edges(f as usize);
            if edges.len() < 3 {
                return false;
            }
            let p = point(edges[0].a);
            let triangles = edges[1..edges.len() - 1]
                .iter()
                .map(|e| [p, point(e.a), point(e.b)]);
            covered_by(triangles, at, at, tolerance)
        })
    }

    /// One ring of reciprocal neighbours in the same coarse region.
    /// A path beginning close to a shared edge can have a foot over that
    /// edge. Keep centreline visibility confined to the ordered chain.
    fn include_sides(&self, corridor: &mut Corridor, first: u32, radius: f32, limit: usize) {
        let vertex = |i: u32| {
            let v = self.mesh.vertices.get(i as usize)?;
            let p = to_point(std::array::from_fn(|k| v[k] + self.offset[k]));
            p.iter().all(|v| v.is_finite()).then_some(p)
        };
        let chain: Vec<_> = std::iter::once(first)
            .chain(corridor.portals.iter().map(|p| p.to))
            .collect();
        let mut used: std::collections::HashSet<_> = chain.iter().copied().collect();
        for from in chain {
            for e in self.mesh.face_edges(from as usize) {
                if used.len() >= limit {
                    return;
                }
                let Some(to) = e.opposite() else { continue };
                if used.contains(&to)
                    || self.nodes.get(to as usize) != self.nodes.get(from as usize)
                {
                    continue;
                }
                let (Some(a), Some(b)) = (vertex(e.a), vertex(e.b)) else {
                    continue;
                };
                let portal = Portal {
                    from,
                    to,
                    edge: [a, b],
                };
                if portal.inset(radius).is_none()
                    || !self
                        .mesh
                        .face_edges(to as usize)
                        .iter()
                        .any(|t| t.opposite() == Some(from) && t.a == e.b && t.b == e.a)
                {
                    continue;
                }
                if let Some(faces) = face_triangles(&self.mesh, to, vertex) {
                    used.insert(to);
                    corridor.sides.extend(faces);
                }
            }
        }
    }

    fn borders(&self, node: u32, limit: usize) -> Option<Vec<Portal>> {
        let mut borders = Vec::new();
        for &(_, face) in self.faces(node) {
            let vertex = |i: u32| {
                let v = self.mesh.vertices.get(i as usize)?;
                Some(to_point(std::array::from_fn(|k| v[k] + self.offset[k])))
            };
            for e in self.mesh.face_edges(face as usize) {
                if e.opposite().is_some() {
                    continue;
                }
                if borders.len() >= limit {
                    return None;
                }
                borders.push(Portal {
                    from: face,
                    to: face,
                    edge: [vertex(e.a)?, vertex(e.b)?],
                });
            }
        }
        Some(borders)
    }

    /// Recover one ordinary cross-section edge. Both faces must be
    /// reachable through their own region, and the collision caller must
    /// supply the complete active window across the two placements.
    pub fn seam(
        &self,
        next: &Section,
        graph: &codex_core::paths::Graph,
        edge: [u32; 2],
        endpoints: [Point; 2],
        profile: Profile,
        budget: Budget,
    ) -> Option<Corridor> {
        let [a, b] = edge;
        if std::ptr::eq(self, next) || !graph.walk_edge(a, b) {
            return None;
        }
        let first = self.containing(a, endpoints[0], profile.tolerance)?;
        let last = next.containing(b, endpoints[1], profile.tolerance)?;
        let left = self.borders(a, budget.expansions)?;
        let right = next.borders(b, budget.expansions)?;
        let mut matched = None;
        for l in &left {
            for r in &right {
                if let Some(edge) = shared_border(l.edge, r.edge, profile) {
                    if matched.is_some() {
                        return None;
                    }
                    matched = Some(Portal {
                        from: l.from,
                        to: r.from,
                        edge,
                    });
                }
            }
        }
        let portal = matched?;
        let side = |section: &Self, node: u32, from: u32, to: u32| {
            let mut chain = recover(
                &section.mesh,
                section.offset,
                from,
                to,
                profile.radius,
                budget.expansions,
                |p| section.nodes[p.from as usize] == node && section.nodes[p.to as usize] == node,
            )?;
            section.include_sides(&mut chain, from, profile.radius, budget.expansions);
            Some(chain)
        };
        let mut approach = side(self, a, first, portal.from)?;
        let landing = side(next, b, portal.to, last)?;
        approach.portals.push(portal);
        approach.portals.extend(landing.portals);
        approach.triangles.extend(landing.triangles);
        approach.sides.extend(landing.sides);
        Some(approach)
    }

    /// Refine the ordinary prefix of the search using its original
    /// endpoints. Stop at a gate, climb, drop or missing tile. The
    /// first and last spans are subject to the same checks as the rest.
    pub fn refine(
        &self,
        graph: &codex_core::paths::Graph,
        found: &codex_core::paths::Found,
        endpoints: [Point; 2],
        ground: &impl Surface,
        profile: Profile,
        budget: Budget,
    ) -> Walk {
        let Some(nodes) = codex_core::paths::WalkRun::from(found).in_graph(graph) else {
            return Walk {
                points: Vec::new(),
                complete: false,
            };
        };
        self.run(
            graph,
            nodes,
            endpoints[0],
            (!found.ends_short).then_some(endpoints[1]),
            ground,
            (profile, budget),
        )
    }

    fn run(
        &self,
        graph: &codex_core::paths::Graph,
        nodes: &[u32],
        start: Point,
        goal: Option<Point>,
        ground: &impl Surface,
        (profile, budget): (Profile, Budget),
    ) -> Walk {
        let empty = || Walk {
            points: Vec::new(),
            complete: false,
        };
        let Some(&s) = nodes.first() else {
            return empty();
        };
        let Some(first) = self.containing(s, start, profile.tolerance) else {
            return empty();
        };
        let runs = nodes
            .windows(2)
            .take_while(|w| graph.walk_edge(w[0], w[1]) && !self.faces(w[1]).is_empty())
            .count()
            + 1;
        let mut length = runs;
        let mut complete = length == nodes.len() && goal.is_some();
        let mut target = goal.unwrap_or(start);
        let mut last = if complete {
            self.containing(nodes[length - 1], target, profile.tolerance)
        } else {
            None
        };
        if last.is_none() {
            complete = false;
            while length > 0 {
                let n = nodes[length - 1];
                target = graph.position(n);
                last = self.containing(n, target, profile.tolerance);
                if last.is_some() {
                    break;
                }
                length -= 1;
            }
        }
        let Some(last) = last else { return empty() };
        let order: HashMap<_, _> = nodes[..length]
            .iter()
            .enumerate()
            .map(|(i, &n)| (n, i))
            .collect();
        let Some(mut corridor) = recover(
            &self.mesh,
            self.offset,
            first,
            last,
            profile.radius,
            budget.expansions,
            |portal| {
                let a = self.nodes[portal.from as usize];
                let b = self.nodes[portal.to as usize];
                matches!((order.get(&a),order.get(&b)),(Some(&i),Some(&j)) if i==j || i+1==j)
            },
        ) else {
            return empty();
        };
        self.include_sides(&mut corridor, first, profile.radius, budget.expansions);
        let mut path = corridor.walk(ground, profile, start, target, budget);
        path.complete &= complete;
        path
    }
}

/// Refine a search in the currently loaded sections. The supplied ground
/// covers all of them in the same activation epoch. Each change of mesh
/// requires a verified seam and exact contact with both walking runs.
/// Unknown geometry or an action leaves only the verified approach.
pub fn refine<'a, 'r>(
    sections: impl IntoIterator<Item = &'a Section>,
    graph: &codex_core::paths::Graph,
    found: impl Into<codex_core::paths::WalkRun<'r>>,
    endpoints: [Point; 2],
    ground: &impl Surface,
    profile: Profile,
    budget: Budget,
) -> Walk {
    let found = found.into();
    let Some(nodes) = found.in_graph(graph) else {
        return Walk {
            points: Vec::new(),
            complete: false,
        };
    };
    refine_nodes(
        sections,
        graph,
        nodes,
        endpoints,
        ground,
        (profile, budget),
        found.ends_short,
    )
}

pub(crate) fn refine_nodes<'a>(
    sections: impl IntoIterator<Item = &'a Section>,
    graph: &codex_core::paths::Graph,
    nodes: &[u32],
    endpoints: [Point; 2],
    ground: &impl Surface,
    (profile, budget): (Profile, Budget),
    ends_short: bool,
) -> Walk {
    let mut result = Walk {
        points: Vec::new(),
        complete: false,
    };
    let sections: Vec<_> = sections.into_iter().collect();
    let owner = |node: u32, p: Point| {
        let mut matches = sections
            .iter()
            .copied()
            .filter(|s| s.containing(node, p, profile.tolerance).is_some());
        let section = matches.next()?;
        matches.next().is_none().then_some(section)
    };
    let mut start = endpoints[0];
    let mut i = 0;
    let mut section = match owner(nodes[0], start) {
        Some(s) => s,
        None => return result,
    };
    let append = |result: &mut Walk, mut segment: Walk| {
        if segment.points.is_empty() {
            return false;
        }
        if !result.points.is_empty() {
            if result.points.last() != segment.points.first() {
                return false;
            }
            segment.points.remove(0);
        }
        result.points.append(&mut segment.points);
        segment.complete
    };
    loop {
        let mut end = i;
        while end + 1 < nodes.len()
            && graph.walk_edge(nodes[end], nodes[end + 1])
            && !section.faces(nodes[end + 1]).is_empty()
        {
            end += 1;
        }
        let last = end + 1 == nodes.len();
        let goal = if last {
            (!ends_short).then_some(endpoints[1])
        } else {
            Some(graph.position(nodes[end]))
        };
        let run = section.run(
            graph,
            &nodes[i..=end],
            start,
            goal,
            ground,
            (profile, budget),
        );
        if !append(&mut result, run) {
            return result;
        }
        if last {
            result.complete = true;
            return result;
        }
        let [a, b] = [nodes[end], nodes[end + 1]];
        if !graph.walk_edge(a, b) {
            return result;
        }
        let landing = graph.position(b);
        let Some(next) = owner(b, landing) else {
            return result;
        };
        let origin = *result.points.last().unwrap();
        let Some(join) = section.seam(next, graph, [a, b], [origin, landing], profile, budget)
        else {
            return result;
        };
        if !append(
            &mut result,
            join.walk(ground, profile, origin, landing, budget),
        ) {
            return result;
        }
        i = end + 1;
        start = *result.points.last().unwrap();
        section = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navmesh::tests::two_squares;
    struct Ramp;
    impl Surface for Ramp {
        fn floor(&self, p: Point, _: f32) -> Option<Floor> {
            let x = crate::pathgraph::from_point(&p)[0];
            Some(Floor {
                height: (x - 4.).max(0.) / 4.,
                up: 0.97,
            })
        }
        fn clear(&self, _: Point, _: Point, _: f32, _: f32) -> bool {
            true
        }
        fn footprint(&self, _: Point, _: Point, _: f32) -> bool {
            true
        }
        fn covered(&self, _: Point, _: Point) -> bool {
            true
        }
    }
    #[test]
    fn end_connectors_require_the_original_face_and_floor() {
        use codex_core::{coords::MapName, paths::GraphBuilder};
        let mesh = NavMesh::read(&two_squares()).unwrap();
        let a = to_point([1., 0., 2.]);
        let b = to_point([7., 0.75, 2.]);
        let mut builder = GraphBuilder::default();
        builder.add_node(a);
        builder.add_node(b);
        builder.add_two_way(0, 1);
        let g = builder.finish(MapName::Overworld);
        let route = g.find(a, true, [b[0], b[1]], Some(b[2])).unwrap();
        let section = Section::new(mesh, [0.; 3], vec![0, 1]).unwrap();
        let profile = Profile {
            radius: 0.25,
            height: 1.8,
            step: 0.3,
            min_up: 0.75,
            pitch: 0.25,
            tolerance: 0.15,
        };
        let budget = Budget {
            margin: 0.5,
            expansions: 20,
        };
        let walk = |from, to| section.refine(&g, &route, [from, to], &Ramp, profile, budget);
        assert!(walk(a, b).complete);
        let beyond = walk(a, to_point([9., 1.25, 2.]));
        assert!(!beyond.complete);
        assert_eq!(beyond.points.last(), Some(&b));
        assert!(walk(to_point([1., 2., 2.]), b).points.is_empty());
    }

    #[test]
    fn opposed_borders_require_full_width_and_both_heights() {
        use codex_core::{coords::MapName, paths::GraphBuilder};
        let profile = Profile {
            radius: 0.25,
            height: 1.8,
            step: 0.3,
            min_up: 0.75,
            pitch: 0.25,
            tolerance: 0.15,
        };
        let budget = Budget {
            margin: 0.5,
            expansions: 20,
        };
        let edge = [[0., 0., 0.], [4., 0., 0.]];
        assert!(shared_border(edge, edge, profile).is_none());
        assert!(shared_border(edge, [[5., 0., 0.], [3.75, 0., 0.]], profile).is_none());
        assert!(shared_border(edge, [[4., 0., 0.5], [0., 0., -0.5]], profile).is_none());
        let flat = |x| {
            let mut m = NavMesh::read(&two_squares()).unwrap();
            for p in &mut m.vertices {
                p[1] = 0.;
            }
            Section::new(m, [x, 0., 0.], vec![u32::from(x > 0.); 2]).unwrap()
        };
        let mut b = GraphBuilder::default();
        let points = [to_point([7., 0., 2.]), to_point([9., 0., 2.])];
        for p in points {
            b.add_node(p);
        }
        b.add_edge(0, 1);
        let g = b.finish(MapName::Overworld);
        let a = flat(0.);
        assert!(
            a.seam(&flat(8.25), &g, [0, 1], points, profile, budget)
                .is_none()
        );
        let c = a
            .seam(&flat(8.), &g, [0, 1], points, profile, budget)
            .unwrap();
        assert_eq!(c.portals.len(), 1);
        struct Flat(bool);
        impl Surface for Flat {
            fn floor(&self, _: Point, _: f32) -> Option<Floor> {
                Some(Floor { height: 0., up: 1. })
            }
            fn footprint(&self, _: Point, _: Point, _: f32) -> bool {
                true
            }
            fn covered(&self, _: Point, _: Point) -> bool {
                true
            }
            fn clear(&self, a: Point, b: Point, r: f32, _: f32) -> bool {
                !self.0 || a[0].max(b[0]) + r < to_point([8., 0., 0.])[0]
            }
        }
        let walk = |wall| c.walk(&Flat(wall), profile, points[0], points[1], budget);
        assert!(walk(false).complete);
        assert!(!walk(true).complete);
        let route = g
            .find(points[0], true, [points[1][0], points[1][1]], Some(0.))
            .unwrap();
        let right = flat(8.);
        let run = |sections: Vec<&Section>, wall| {
            refine(sections, &g, &route, points, &Flat(wall), profile, budget)
        };
        assert!(run(vec![&a, &right], false).complete);
        assert_eq!(run(vec![&a], false).points, [points[0]]);
        assert!(!run(vec![&a, &right], true).complete);
        assert!(run(vec![&a, &a, &right], false).points.is_empty());
    }

    #[test]
    fn footprint_may_straddle_only_a_reciprocal_edge_of_the_same_region() {
        use codex_core::{coords::MapName, paths::GraphBuilder};
        let mut b = GraphBuilder::default();
        let a = to_point([3.875, 0., 2.]);
        let z = to_point([2., 0., 2.]);
        b.add_node(a);
        let g = b.finish(MapName::Overworld);
        let found = g.find(a, true, [z[0], z[1]], Some(z[2])).unwrap();
        let walk = |nodes| {
            let section =
                Section::new(NavMesh::read(&two_squares()).unwrap(), [0.; 3], nodes).unwrap();
            section.refine(
                &g,
                &found,
                [a, z],
                &Ramp,
                Profile {
                    radius: 0.25,
                    height: 1.8,
                    step: 0.3,
                    min_up: 0.75,
                    pitch: 0.25,
                    tolerance: 0.15,
                },
                Budget {
                    margin: 0.5,
                    expansions: 20,
                },
            )
        };
        assert!(walk(vec![0, 0]).complete);
        assert!(walk(vec![0, 1]).points.is_empty());
    }

    #[test]
    fn reciprocal_portal_is_admitted_only_with_width_and_state() {
        let m = NavMesh::read(&two_squares()).unwrap();
        let get = |radius, open| recover(&m, [0.; 3], 0, 1, radius, 8, |_| open);
        assert!(get(2., true).is_none());
        assert!(get(0.25, false).is_none());
        let corridor = get(0.25, true).unwrap();
        assert_eq!(corridor.portals.len(), 1);
        let profile = Profile {
            radius: 0.25,
            height: 1.8,
            step: 0.3,
            min_up: 0.75,
            pitch: 0.25,
            tolerance: 0.15,
        };
        let budget = Budget {
            margin: 0.5,
            expansions: 20,
        };
        let a = to_point([1., 0., 2.]);
        let b = to_point([7., 0.75, 2.]);
        let path = corridor.walk(&Ramp, profile, a, b, budget);
        assert!(path.complete, "{path:?}");
        assert_eq!(path.points.len(), 3);
        assert!(
            !corridor
                .walk(&Ramp, profile, a, to_point([9., 1.25, 2.]), budget)
                .complete
        );
    }
}
