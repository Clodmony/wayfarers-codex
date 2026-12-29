//! Offline collision queries for one block and one explicit choice of geometry.
//!
//! All public query positions are route metres `[map X east, map Y south, height up]`.
//! Build a separate [Block] for each instance and collision family. [Frame] maps
//! MSB/nav coordinates into that space. Without a conversion, use [Frame::local]
//! and query `[east, -north, up]` relative to this block alone.
//!
//! [stack_at] gives both sides, [support_below] the nearest upward-facing surface,
//! [segment_clear] only tests obstruction. Check support along the whole walk,
//! slope, step limits, active groups, missing bodies and adjacent blocks separately.
//! No family or material has been calibrated as player-solid by this pilot.
//! A hit identifies its source via [Block::sources]. The caller controls which
//! placements enter a block. Never union h/l/f as interchangeable floors.
//!
//! Lifetime: decode a member, place its instances into a [Builder], drop the
//! decoded member. Finish once per block. No disk cache or global state.
//!
//! ```no_run
//! use codex_map::collision::*;
//! # fn check(catalog:&mut Catalog,frame:Frame,a:Point,b:Point)->codex_map::Result<()> {
//! let parts = catalog.parts(frame.id)?;
//! let (low, report) = catalog.load(frame, &parts, Layer::Low,
//!     |_, part| part.kind == Kind::Collision)?;
//! // Diagnostic only. Resolve missing data and active groups before routing.
//! let stack = stack_at(&low, [a[0], a[1]]);
//! let support = support_below(&low, a);
//! let clear = segment_clear(&low, a, b, 0.3, 1.8);
//! # Ok(()) }
//! ```

use crate::Result;
use codex_core::coords::{BlockId, MapName, WorldMapper, map_px};

pub mod altered;
mod decode;
pub mod drops;
pub(crate) mod known;
mod load;
pub mod walking;
pub mod walls;
pub use decode::*;
pub use load::*;

pub type Point = [f32; 3];
/// HitMtrlParam row, absent for unbound, ambiguous or unkeyed geometry.
pub type Material = Option<i32>;

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub id: BlockId,
    pub map: Option<MapName>,
    pub origin: Point,
}
impl Frame {
    pub fn local(id: BlockId) -> Self {
        Self {
            id,
            map: None,
            origin: [0.; 3],
        }
    }
    pub fn mapped(id: BlockId, map: MapName, mapper: &WorldMapper) -> Option<Self> {
        let g = mapper.to_global_or_back(id, [0.; 3])?;
        let [x, y] = map_px(map, &g)?;
        Some(Self {
            id,
            map: Some(map),
            origin: [x, y, g.y],
        })
    }
    pub fn project(&self, [x, y, z]: Point) -> Point {
        add(self.origin, [x, -z, y])
    }
}

#[derive(Clone, Debug)]
pub struct Source {
    /// Keep placement identity when adjoining tiles share an MSB name.
    pub block: BlockId,
    /// Absent for reference meshes and raw decoder tests.
    pub layer: Option<Layer>,
    pub member: String,
    pub part: String,
    pub body: usize,
    pub filter: u32,
    pub convex: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub height: f32,
    pub material: Material,
    /// Signed vertical component of the unit normal.
    pub up: f32,
    pub source: u32,
    pub key: Option<u32>,
}

#[derive(Clone, Copy)]
struct Triangle {
    p: [Point; 3],
    source: u32,
    key: u32,
    material: i32,
}

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] + b[i])
}
fn mul(a: Point, k: f32) -> Point {
    a.map(|x| x * k)
}
fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross([x, y, z]: Point, [u, v, w]: Point) -> Point {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}
/// The box around two boxes.
fn join(a: [Point; 2], b: [Point; 2]) -> [Point; 2] {
    std::array::from_fn(|k| {
        std::array::from_fn(|i| {
            if k == 0 {
                a[0][i].min(b[0][i])
            } else {
                a[1][i].max(b[1][i])
            }
        })
    })
}
fn valid(p: Point) -> bool {
    p.iter().all(|v| v.abs() < 1e6)
}

impl Triangle {
    fn hit(&self, [x, y]: [f32; 2]) -> Option<Hit> {
        let [a, b, c] = self.p;
        let (e, f, d) = (sub(b, a), sub(c, a), sub([x, y, 0.], a));
        let n = cross(e, f);
        if n[2] == 0. {
            return None;
        }
        let u = cross(d, f)[2] / n[2];
        let v = cross(e, d)[2] / n[2];
        if u < -1e-6 || v < -1e-6 || u + v > 1.000001 {
            return None;
        }
        Some(Hit {
            height: a[2] + u * e[2] + v * f[2],
            up: n[2] / dot(n, n).sqrt(),
            source: self.source,
            key: (self.key != u32::MAX).then_some(self.key),
            material: (self.material >= 0).then_some(self.material),
        })
    }

    // Separating axes for a triangle and the Minkowski sum of a box and
    // a segment. Face normals, plus each edge crossed with each generator.
    // Use differences from the start to retain precision far from the origin.
    fn blocks(&self, start: Point, delta: Point, half: Point) -> bool {
        let [a, b, c] = self.p.map(|p| sub(p, start));
        let apart = |n: Point| {
            let extent = dot(half, n.map(f32::abs));
            let end = dot(n, delta);
            let (u, v, w) = (dot(n, a), dot(n, b), dot(n, c));
            u.min(v).min(w) > end.max(0.) + extent || u.max(v).max(w) < end.min(0.) - extent
        };
        let edges = [sub(b, a), sub(c, b), sub(a, c)];
        if apart(cross(edges[0], edges[1])) {
            return false;
        }
        let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        for n in axes {
            if apart(n) || apart(cross(n, delta)) {
                return false;
            }
        }
        !edges
            .into_iter()
            .any(|e| axes.into_iter().chain([delta]).any(|n| apart(cross(e, n))))
    }
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    lo: Point,
    hi: Point,
}
impl Bounds {
    fn of(faces: &[Triangle]) -> Self {
        let mut b = Self {
            lo: [f32::INFINITY; 3],
            hi: [f32::NEG_INFINITY; 3],
        };
        for t in faces {
            for p in t.p {
                for (i, x) in p.into_iter().enumerate() {
                    b.lo[i] = b.lo[i].min(x);
                    b.hi[i] = b.hi[i].max(x)
                }
            }
        }
        b
    }
    fn overlaps(self, b: Self) -> bool {
        (0..3).all(|i| self.lo[i] <= b.hi[i] && b.lo[i] <= self.hi[i])
    }
}

struct Node {
    bounds: Bounds,
    // Preorder traversal can skip this subtree in one step.
    next: usize,
    leaves: std::ops::Range<usize>,
}
fn split(faces: &mut [Triangle], base: usize, nodes: &mut Vec<Node>) {
    let bounds = Bounds::of(faces);
    let here = nodes.len();
    nodes.push(Node {
        bounds,
        next: here + 1,
        leaves: base..base + faces.len(),
    });
    if faces.len() > 16 {
        let size = sub(bounds.hi, bounds.lo);
        let axis = (0..3).max_by(|&i, &j| size[i].total_cmp(&size[j])).unwrap();
        let mid = faces.len() / 2;
        let centre = |t: &Triangle| t.p[0][axis] + t.p[1][axis] + t.p[2][axis];
        faces.select_nth_unstable_by(mid, |a, b| centre(a).total_cmp(&centre(b)));
        let (left, right) = faces.split_at_mut(mid);
        split(left, base, nodes);
        split(right, base + mid, nodes);
        nodes[here].next = nodes.len();
        nodes[here].leaves = 0..0;
    }
}

pub struct Builder {
    frame: Frame,
    faces: Vec<Triangle>,
    sources: Vec<Source>,
    window: Option<Bounds>,
}
impl Builder {
    pub fn new(frame: Frame) -> Self {
        Self {
            frame,
            faces: vec![],
            sources: vec![],
            window: None,
        }
    }
    /// Restrict transformed geometry before allocating the tree. Do not
    /// clip a triangle or omit the other floors at the same coordinates.
    fn local(frame: Frame, centre: [f32; 2], half: f32) -> Option<Self> {
        if half <= 0. || !valid([centre[0], centre[1], half]) {
            return None;
        }
        let mut b = Self::new(frame);
        b.window = Some(Bounds {
            lo: [centre[0] - half, centre[1] - half, f32::NEG_INFINITY],
            hi: [centre[0] + half, centre[1] + half, f32::INFINITY],
        });
        Some(b)
    }

    fn push(&mut self, t: Triangle) {
        if self
            .window
            .is_none_or(|bounds| Bounds::of(std::slice::from_ref(&t)).overlaps(bounds))
        {
            self.faces.push(t);
        }
    }

    pub fn finish(self) -> Block {
        let mut faces = self.faces.into_boxed_slice();
        let mut nodes = vec![];
        if !faces.is_empty() {
            split(&mut faces, 0, &mut nodes)
        }
        Block {
            frame: self.frame,
            faces,
            sources: self.sources,
            nodes: nodes.into_boxed_slice(),
            window: self.window,
        }
    }
}
pub struct Block {
    pub frame: Frame,
    pub sources: Vec<Source>,
    faces: Box<[Triangle]>,
    nodes: Box<[Node]>,
    window: Option<Bounds>,
}
impl Block {
    /// Nearest triangle contact on a finite ray, in map metres. Like the
    /// live ground query, a miss alone does not establish clear ground.
    pub fn ray(&self, a: Point, b: Point) -> Option<Point> {
        if !valid(a) || !valid(b) {
            return None;
        }
        let d = sub(b, a);
        let bounds = Bounds {
            lo: std::array::from_fn(|i| a[i].min(b[i])),
            hi: std::array::from_fn(|i| a[i].max(b[i])),
        };
        let mut first = None;
        self.any(bounds, |t| {
            let [p, q, r] = t.p;
            let (e, f, s) = (sub(q, p), sub(r, p), sub(a, p));
            let h = cross(d, f);
            let det = dot(e, h);
            if det.abs() > 1e-8 {
                let k = cross(s, e);
                let (u, v, w) = (dot(s, h) / det, dot(d, k) / det, dot(f, k) / det);
                if u >= 0. && v >= 0. && u + v <= 1. && (0.0..=1.0).contains(&w) {
                    first = Some(w.min(first.unwrap_or(1.)));
                }
            }
            false
        });
        first.map(|w| std::array::from_fn(|i| a[i] + w * d[i]))
    }

    /// Assemble a single walk window across occupied neighbour blocks.
    /// Inputs are already in map metres. The caller supplies the complete
    /// set of loaded layers after checking each load report. An unresolved
    /// body invalidates the window. An active obstacle remains in the
    /// sweep even if it cannot be used as ground.
    pub fn active_window(
        frame: Frame,
        centre: [f32; 2],
        half: f32,
        layers: impl IntoIterator<Item = Block>,
        active: impl Fn(&Source) -> Option<bool>,
    ) -> Result<Self> {
        let mut b = Builder::local(frame, centre, half).ok_or("invalid walk window")?;
        let mut seen = std::collections::HashSet::new();
        for layer in layers {
            if frame.map.is_none() || layer.frame.map != frame.map || !layer.contains(centre, half)
            {
                return Err("incompatible active collision extent or map".into());
            }
            let mut indices = Vec::with_capacity(layer.sources.len());
            for s in layer.sources {
                let family = s.layer.ok_or("unclassified collision source")?;
                if !active(&s).ok_or("unknown collision activity")? {
                    indices.push(None);
                    continue;
                }
                if !seen.insert((s.block, family, s.member.clone(), s.part.clone(), s.body)) {
                    return Err("duplicate active collision placement".into());
                }
                indices.push(Some(
                    u32::try_from(b.sources.len()).map_err(|_| "too many collision bodies")?,
                ));
                b.sources.push(s);
            }
            for t in layer.faces.into_vec() {
                if let Some(&Some(source)) = indices.get(t.source as usize) {
                    b.push(Triangle { source, ..t });
                } else if t.source as usize >= indices.len() {
                    return Err("missing collision body".into());
                }
            }
        }
        if b.faces.is_empty() {
            return Err("no active collision".into());
        }
        Ok(b.finish())
    }

    /// Extract a local collision tree for a route worker. Keep entire
    /// columns, including every floor of overlapping or convex geometry.
    /// A triangle reaching beyond the window grants no clearance there.
    pub fn window(&self, centre: [f32; 2], half: f32) -> Option<Self> {
        if !(half > 0. && half.is_finite() && self.contains(centre, half)) {
            return None;
        }
        let mut b = Builder::local(self.frame, centre, half)?;
        // Stable source indices permit comparison with contact probes.
        b.sources.clone_from(&self.sources);
        self.any(b.window?, |t| {
            b.push(*t);
            false
        });
        Some(b.finish())
    }

    pub(crate) fn contains(&self, p: [f32; 2], r: f32) -> bool {
        valid([p[0], p[1], r])
            && r >= 0.
            && self
                .window
                .is_none_or(|b| (0..2).all(|i| p[i] - r >= b.lo[i] && p[i] + r <= b.hi[i]))
    }

    pub fn triangles(&self) -> usize {
        self.faces.len()
    }
    pub fn bounds(&self) -> Option<[Point; 2]> {
        self.nodes.first().map(|n| [n.bounds.lo, n.bounds.hi])
    }
    /// Resident triangle and BVH buffers, excluding source metadata.
    pub fn index_bytes(&self) -> usize {
        std::mem::size_of_val(&*self.faces) + std::mem::size_of_val(&*self.nodes)
    }
    fn any(&self, bounds: Bounds, mut test: impl FnMut(&Triangle) -> bool) -> bool {
        let mut i = 0;
        while let Some(n) = self.nodes.get(i) {
            if !n.bounds.overlaps(bounds) {
                i = n.next;
                continue;
            }
            if self.faces[n.leaves.clone()].iter().any(&mut test) {
                return true;
            }
            i += 1
        }
        false
    }
}

fn column([x, y]: [f32; 2]) -> Bounds {
    Bounds {
        lo: [x, y, f32::NEG_INFINITY],
        hi: [x, y, f32::INFINITY],
    }
}

/// All vertical intersections, highest first. Preserve coincident faces
/// (including shared edges) so callers can see conflicting materials.
pub fn stack_at(block: &Block, xy: [f32; 2]) -> Vec<Hit> {
    let mut hits = vec![];
    if !block.contains(xy, 0.) {
        return hits;
    }
    block.any(column(xy), |t| {
        hits.extend(t.hit(xy));
        false
    });
    hits.sort_by(|a, b| {
        b.height
            .total_cmp(&a.height)
            .then(a.source.cmp(&b.source))
            .then(a.key.cmp(&b.key))
    });
    hits
}

/// Nearest upward-facing intersection at or below the given foot position.
/// A missing hit and a hit with unknown material are distinct. Coincident
/// surfaces with conflicting IDs return an unknown material.
pub fn support_below(block: &Block, [x, y, h]: Point) -> Option<(f32, Material)> {
    if !valid([x, y, h]) || !block.contains([x, y], 0.) {
        return None;
    }
    let mut result = None;
    let mut bounds = column([x, y]);
    bounds.hi[2] = h;
    block.any(bounds, |t| {
        if let Some(hit) = t.hit([x, y])
            && hit.up > 0.
            && hit.height <= h
        {
            match result {
                Some((z, _)) if z > hit.height => {}
                Some((z, mat)) if z == hit.height && mat != hit.material => {
                    result = Some((z, None))
                }
                _ => result = Some((hit.height, hit.material)),
            }
        }
        false
    });
    result
}

/// Continuous upright box sweep, conservative for a cylindrical character.
/// The segment runs between the feet. Ignore the bottom millimetre for
/// ground contact. Walls, undersides and touching the head count as blocked.
/// Empty blocks and invalid inputs fail closed. Does not test for a drop.
pub fn segment_clear(block: &Block, a: Point, b: Point, radius: f32, height: f32) -> bool {
    if block.faces.is_empty()
        || !block.contains([a[0], a[1]], radius)
        || !block.contains([b[0], b[1]], radius)
        || !valid(a)
        || !valid(b)
        || !valid([radius, height, 0.])
        || radius < 0.
        || height <= 0.001
    {
        return false;
    }
    let half = [radius, radius, (height - 0.001) * 0.5];
    let start = add(a, [0., 0., height - half[2]]);
    let delta = sub(b, a);
    let end = add(start, delta);
    let bounds = Bounds {
        lo: sub(std::array::from_fn(|i| start[i].min(end[i])), half),
        hi: add(std::array::from_fn(|i| start[i].max(end[i])), half),
    };
    if block.any(bounds, |t| t.blocks(start, delta, half)) {
        return false;
    }
    // A swept box wholly inside a convex hull touches no boundary. At an
    // interior point the first crossing above it is an outward top face.
    // A top alone is insufficient: require the bottom below the point too.
    let mut above = Vec::new();
    let mut below = Vec::new();
    let xy = [start[0], start[1]];
    block.any(column(xy), |t| {
        if block
            .sources
            .get(t.source as usize)
            .is_some_and(|s| s.convex)
            && let Some(hit) = t.hit(xy)
        {
            if hit.up > 0. && hit.height >= start[2] {
                above.push(t.source)
            }
            if hit.up < 0. && hit.height <= start[2] {
                below.push(t.source)
            }
        }
        false
    });
    !above.iter().any(|s| below.contains(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn builder() -> Builder {
        Builder::new(Frame::local(BlockId::NONE))
    }
    fn tri(p: [Point; 3], material: i32) -> Triangle {
        Triangle {
            p,
            material,
            source: 0,
            key: u32::MAX,
        }
    }
    fn floor(z: f32) -> Triangle {
        tri([[-5., -5., z], [5., -5., z], [0., 5., z]], 7)
    }
    #[test]
    fn stack_keeps_floors_and_undersides() {
        let mut b = builder();
        b.faces = (0..32).map(|i| floor(i as f32 * 3.)).collect();
        let mut ceiling = floor(2.);
        ceiling.p.swap(1, 2);
        b.faces.push(ceiling);
        let b = b.finish();
        let hits = stack_at(&b, [0., 0.]);
        assert_eq!(hits.len(), 33);
        assert_eq!(hits[31].up, -1.);
        assert_eq!(support_below(&b, [0., 0., 2.5]), Some((0., Some(7))));
        assert_eq!(support_below(&b, [0., 0., 3.]), Some((3., Some(7))));
        assert_eq!(support_below(&b, [0., 0., -1.]), None);
        assert_eq!(support_below(&b, [3., 4., 1.]), None);
        assert!(segment_clear(&b, [0.; 3], [1., 0., 0.], 0.3, 1.8));
        assert!(!segment_clear(&b, [0.; 3], [1., 0., 0.], 0.3, 2.1));
    }
    #[test]
    fn active_neighbours_keep_their_frame_and_obstacles() {
        let frame = Frame {
            id: BlockId(1),
            map: Some(MapName::Dlc),
            origin: [0.; 3],
        };
        let tile = |id, face| {
            let mut b = Builder::new(Frame {
                id: BlockId(id),
                origin: [(id - 1) as f32 * 256., 0., 0.],
                ..frame
            });
            b.sources.push(Source {
                block: b.frame.id,
                layer: Some(Layer::Low),
                member: "collision".into(),
                part: "wall".into(),
                body: 0,
                filter: 0,
                convex: false,
            });
            b.faces.push(face);
            b.finish()
        };
        let wall = tri([[0.1, -1., 0.], [0.1, 1., 0.], [0.1, 0., 2.]], 1);
        let window = |enabled| {
            Block::active_window(
                frame,
                [0.; 2],
                2.,
                [tile(1, floor(0.)), tile(2, wall)],
                |s| {
                    if s.block == frame.id {
                        Some(true)
                    } else {
                        enabled
                    }
                },
            )
        };
        let clear = |b: &Block| segment_clear(b, [-1., 0., 0.], [1., 0., 0.], 0.25, 1.8);
        assert!(window(None).is_err());
        assert!(clear(&window(Some(false)).unwrap()));
        assert!(!clear(&window(Some(true)).unwrap()));
        assert!(
            Block::active_window(
                frame,
                [0.; 2],
                2.,
                [tile(1, floor(0.)), tile(1, floor(0.))],
                |_| Some(true)
            )
            .is_err()
        );
        let other = Frame {
            map: Some(MapName::Overworld),
            ..frame
        };
        assert!(
            Block::active_window(other, [0.; 2], 2., [tile(1, floor(0.))], |_| Some(true)).is_err()
        );
    }

    #[test]
    fn window_retains_all_layers_and_limits_the_whole_body() {
        let mut b = builder();
        let mut distant = floor(5.);
        for v in &mut distant.p {
            v[0] += 20.;
        }
        b.faces = vec![floor(0.), floor(10.), distant];
        let b = b.finish();
        let local = b.window([0., 0.], 1.).unwrap();
        assert_eq!(local.triangles(), 2);
        assert_eq!(stack_at(&local, [0., 0.]), stack_at(&b, [0., 0.]));
        assert!(stack_at(&local, [1.1, 0.]).is_empty());
        assert!(support_below(&local, [1.1, 0., 0.]).is_none());
        assert!(segment_clear(&local, [0.; 3], [0.7, 0., 0.], 0.25, 1.8));
        assert!(!segment_clear(&local, [0.; 3], [0.8, 0., 0.], 0.25, 1.8));
        assert!(local.window([0.5, 0.], 1.).is_none());
        assert!(b.window([0.; 2], f32::NAN).is_none());
    }
    #[test]
    fn coincident_ids_do_not_depend_on_tree_order() {
        let mut b = builder();
        let mut other = floor(0.);
        other.material = 12;
        b.faces.extend([floor(0.), other]);
        let b = b.finish();
        assert_eq!(stack_at(&b, [0., 0.]).len(), 2);
        assert_eq!(support_below(&b, [0., 0., 1.]), Some((0., None)));
    }
    #[test]
    fn inside_a_solid_and_crossing_a_gap() {
        let mut b = builder();
        let mut base = floor(0.);
        base.p.swap(1, 2);
        b.faces.extend([base, floor(4.)]);
        b.sources.push(Source {
            block: b.frame.id,
            layer: None,
            member: String::new(),
            part: String::new(),
            body: 0,
            filter: 0,
            convex: true,
        });
        let b = b.finish();
        assert!(!segment_clear(&b, [0., 0., 1.], [0.2, 0.2, 1.], 0.2, 1.));
        assert!(segment_clear(&b, [0., 0., 4.], [20., 0., 4.], 0.2, 1.));
        assert_eq!(support_below(&b, [20., 0., 4.]), None);
    }
    #[test]
    fn continuous_thin_wall_and_corner() {
        let mut b = builder();
        b.faces.push(floor(0.));
        b.faces
            .push(tri([[0.17, 0., 0.], [0.17, 2., 0.], [0.17, 0., 2.]], -1));
        let b = b.finish();
        let a = [-2., 0.5, 1.];
        let z = [2., 0.5, 1.];
        for (p, q) in [(a, z), (z, a)] {
            assert!((b.ray(p, q).unwrap()[0] - 0.17).abs() < 0.001);
        }
        assert!(b.ray(a, [0., 0.5, 1.]).is_none());
        assert!(b.ray([-2., 1.5, 1.], [2., 1.5, 1.]).is_none());
        let clear = |y| segment_clear(&b, [-2., y, 0.], [2., y, 0.], 0.3, 1.8);
        assert!(!clear(0.5));
        assert!(!clear(-0.29));
        assert!(clear(-0.31));
        assert!(segment_clear(&b, [-1., 0., 0.], [1., -2., 0.], 0.2, 1.));
        assert!(!segment_clear(&b, [0.; 3], [f32::NAN; 3], 0.2, 1.));
    }
}
