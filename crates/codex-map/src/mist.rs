//! On-demand, graph-bound scenery for the in-game guide. All archive
//! access, decoding and geometry work stays on the display worker.
use crate::{
    collision::{
        Block, Catalog, Frame, Layer, Source, drops, segment_clear, support_below, walking::Ground,
    },
    mods::ModFiles,
    pathgraph::{Placement, from_point},
    regions::Regions,
};
use codex_core::{
    coords::{BlockId, WorldMapper},
    corridor::{Profile, Surface},
    paths::{Graph, Point, altered::Altered},
    pull::{Edge, Mesh, P, Piece, Plan, Poly, Step, ordinary},
};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, path::Path};

const LIMIT: usize = 96 * 1024 * 1024;
const PROFILE: Profile = Profile {
    radius: 0.18,
    height: 1.65,
    step: 0.42,
    min_up: 0.6,
    pitch: 0.16,
    tolerance: 0.42,
};

struct Tile {
    id: BlockId,
    polys: Vec<Poly>,
    terrain: Block,
    assets: Block,
    bytes: usize,
}

impl Tile {
    fn load(
        catalog: &mut Catalog,
        mods: &ModFiles,
        regions: &Regions,
        node: u32,
        frame: Frame,
        centre: [f32; 2],
        half: f32,
    ) -> Option<Self> {
        let id = frame.id;
        let name = id.name();
        // The archive scene describes stock placements. A replacement
        // scene cannot be checked against the stock collision layers.
        if mods
            .find(&format!("/map/mapstudio/{name}.msb.dcx"))
            .is_some()
            || mods
                .below(&format!("/map/m{:02}/{name}", id.area()))
                .next()
                .is_some()
        {
            return None;
        }
        let meshes: Vec<_> = catalog.nav(id).ok()?.into_iter().map(|(_, m)| m).collect();
        let at = Placement {
            block: id,
            offset: from_point(&frame.origin),
            grid: id.is_grid(),
        };
        let members = regions.membership(node, &at, &meshes)?;
        let mut polys = Vec::new();
        for (m, ids) in meshes.iter().zip(members) {
            let vertex = |v: u32| frame.project(m.vertices[v as usize]);
            for (i, &n) in ids.iter().enumerate() {
                let edges = m.face_edges(i);
                if edges.len() < 3
                    || !edges
                        .iter()
                        .zip(edges.iter().cycle().skip(1))
                        .all(|(a, b)| a.b == b.a)
                {
                    continue;
                }
                let v = vertex(edges[0].a);
                if (0..2).any(|k| (v[k] - centre[k]).abs() > half + 16.) {
                    continue;
                }
                let mut border = Vec::new();
                let mut poly = Vec::with_capacity(edges.len());
                for (j, e) in edges.iter().enumerate() {
                    let p = vertex(e.a);
                    if !p.iter().all(|v| v.is_finite())
                        || (0..2).any(|k| (p[k] - v[k]).abs() > 512.)
                    {
                        return None;
                    }
                    poly.push(p.map(f64::from));
                    if !e.opposite().is_some_and(|k| {
                        (k as usize) < ids.len()
                            && m.face_edges(k as usize)
                                .iter()
                                .any(|f| f.opposite() == Some(i as u32) && f.a == e.b && f.b == e.a)
                    }) {
                        border.push(j)
                    }
                }
                polys.push((n, poly, border));
            }
        }
        let parts = catalog.parts(id).ok()?;
        let mut load = |layer| {
            let (block, report) = catalog
                .load_window(frame, &parts, layer, centre, half, |label, p| {
                    drops::member(layer, label, p)
                })
                .ok()?;
            report.errors.is_empty().then_some(block)
        };
        let terrain = load(Layer::Low)?;
        let assets = load(Layer::AssetLow)?;
        // An empty local terrain window can be an asset-only floor.
        if terrain.triangles() == 0 && assets.triangles() == 0 {
            return None;
        }
        let bytes = size_of::<Self>()
            + polys.capacity() * size_of::<Poly>()
            + polys
                .iter()
                .map(|(_, p, b)| p.capacity() * size_of::<P>() + b.capacity() * size_of::<usize>())
                .sum::<usize>()
            + [&terrain, &assets]
                .iter()
                .map(|b| {
                    b.index_bytes()
                        + b.sources.capacity() * size_of::<Source>()
                        + b.sources
                            .iter()
                            .map(|s| s.member.capacity() + s.part.capacity())
                            .sum::<usize>()
                })
                .sum::<usize>();
        Some(Self {
            id,
            polys,
            terrain,
            assets,
            bytes,
        })
    }

    fn step(&self, a: Point, b: Point) -> Option<Step> {
        let p = PROFILE;
        let layers = [&self.terrain, &self.assets];
        let floor = |[x, y, h]: Point| {
            layers
                .iter()
                .filter_map(|l| support_below(l, [x, y, h + p.step]).map(|s| s.0))
                .max_by(f32::total_cmp)
        };
        let clear = |a, b, radius, height| {
            layers
                .iter()
                .all(|l| l.triangles() == 0 || segment_clear(l, a, b, radius, height))
        };
        let walk = |a, b| {
            let lift = |[x, y, h]: Point| [x, y, h + p.step];
            layers
                .iter()
                .any(|l| Ground::new(l, p, |_, _, _| true).covered(a, b))
                && clear(lift(a), lift(b), p.radius, p.height - p.step)
        };
        let open = |[x, y, h]: Point, [u, v, w]: Point| {
            let over = [u, v, h + 0.35];
            clear([x, y, h + 0.35], over, 0.30, 1.80) && clear(over, [u, v, w + 0.35], 0.30, 1.80)
        };
        survey_step(a, b, floor, walk, open)
    }

    fn clear(&self, from: P, to: P) -> bool {
        let p = PROFILE;
        let a = from.map(|x| x as f32);
        let b = to.map(|x| x as f32);
        if [a, b]
            .iter()
            .any(|q| !self.terrain.contains([q[0], q[1]], p.radius))
        {
            return false;
        }
        let lift = |[x, y, h]: Point| [x, y, h + p.step];
        Ground::new(&self.terrain, p, |_, _, _| true).clear(a, b, p.radius, p.height)
            && (self.assets.triangles() == 0
                || segment_clear(&self.assets, lift(a), lift(b), p.radius, p.height - p.step))
    }
}

/// Sample the actual floor from each end, as in the one-way drop survey.
/// A representative point in a lower graph cell is not proof of a fall.
/// Walk only along covered, body-clear chords and test the fall column
/// separately. No diagonal across the gap is ever returned.
fn survey_step(
    a: Point,
    b: Point,
    floor: impl Fn(Point) -> Option<f32>,
    walk: impl Fn(Point, Point) -> bool,
    open: impl Fn(Point, Point) -> bool,
) -> Option<Step> {
    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
    if !(0.05..=40.).contains(&length) {
        return None;
    }
    let n = (length / PROFILE.pitch).ceil().max(2.) as usize;
    let sample = |i: usize, h: f32| {
        let t = i as f32 / n as f32;
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, h]
    };
    let trace = |mut prev: Point, reverse: bool| {
        let mut points = Vec::new();
        for j in 1..n {
            let mut q = sample(if reverse { n - j } else { j }, prev[2]);
            let Some(h) = floor(q) else { break };
            if (h - prev[2]).abs() > PROFILE.step {
                break;
            }
            q[2] = h;
            if !walk(prev, q) {
                break;
            }
            points.push(q);
            prev = q;
        }
        points
    };
    let mut approach = trace(a, false);
    let lip = *approach.last().unwrap_or(&a);
    if approach.len() == n - 1 && (lip[2] - b[2]).abs() <= PROFILE.step && walk(lip, b) {
        return Some(Step::Walk(approach));
    }
    let mut landing = trace(b, true);
    // Never extend two stacked, overlapping surfaces past each other.
    if approach.len() + landing.len() >= n {
        approach.clear();
        landing.clear();
    }
    let mut kind = Edge::Unknown;
    if a[2] > b[2] && !approach.is_empty() && !landing.is_empty() {
        let end = n - landing.len();
        for i in approach.len() + 1..=end {
            let top = sample(i, lip[2]);
            let Some(h) = floor(top) else { continue };
            let depth = lip[2] - h;
            if depth >= codex_core::fall::KILLS_FROM_M {
                kind = Edge::Danger;
                break;
            }
        }
        if kind != Edge::Danger {
            for i in end..=n {
                let q = if i == n { b } else { landing[n - i - 1] };
                if (q[0] - lip[0]).hypot(q[1] - lip[1]) > 0.6 {
                    break;
                }
                let depth = lip[2] - q[2];
                if (PROFILE.step..codex_core::fall::HURTS_FROM_M).contains(&depth) && open(lip, q) {
                    kind = Edge::Down;
                    break;
                }
            }
        }
    }
    landing.reverse();
    Some(Step::Edge {
        approach,
        landing,
        kind,
    })
}

#[derive(Default)]
pub struct Cache {
    graph: Option<[u8; 32]>,
    /// Where a mod changed the shape of objects: beside them the original
    /// line stays, checked by nothing.
    altered: Altered,
    recent: VecDeque<Tile>,
    resident: usize,
}

pub struct Patch<'a> {
    pub mesh: Mesh,
    altered: &'a Altered,
    tiles: Vec<&'a Tile>,
}

impl Patch<'_> {
    pub fn solve(&self, plan: &Plan, previous: Option<(&Plan, &[Piece])>) -> Vec<Piece> {
        let clear = |id, a: P, b: P| {
            !self
                .altered
                .on_line(a.map(|x| x as f32), b.map(|x| x as f32))
                && self
                    .tiles
                    .iter()
                    .find(|t| t.id == id)
                    .is_some_and(|t| t.clear(a, b))
        };
        plan.checked(&self.mesh, &clear, previous)
    }
}

pub struct Reader<'a> {
    pub catalog: Catalog<'a>,
    pub mods: &'a ModFiles,
    pub mapper: &'a WorldMapper,
    pub paths: &'a Path,
}

impl Cache {
    /// Bound temporary geometry even for a multi-kilometre walk. Work
    /// backwards so the same suffix has the same window boundaries.
    pub fn route(
        &mut self,
        r: &mut Reader,
        g: &Graph,
        plan: &Plan,
        old: Option<&codex_core::pull::Drawing>,
        active: &dyn Fn() -> bool,
    ) -> Vec<Piece> {
        let mut index = Vec::new();
        let Some(regions) = self.regions(r, g, &mut index) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let shared = old.map_or(0, |d| plan.common(&d.plan));
        let mut last = plan.locked.len();
        while last > 0 {
            if !active() {
                return Vec::new();
            }
            let mut first = last;
            let mut length = 0.;
            while first > 0 && last - first < 64 {
                let a = plan.points[first - 1];
                let b = plan.points[first];
                length += (a[0] - b[0]).hypot(a[1] - b[1]);
                if length > 384. && first != last {
                    break;
                }
                first -= 1;
            }
            let local = Plan {
                points: plan.points[first..=last].to_vec(),
                nodes: plan.nodes[first..=last].to_vec(),
                locked: plan.locked[first..last].to_vec(),
            };
            let offset = plan.locked.len() - last;
            let retained = old
                .filter(|_| offset < shared)
                .and_then(|d| d.window(offset, last - first));
            let previous = retained.as_ref().map(|p| (&p.plan, p.pieces.as_slice()));
            let pieces = match self.window(r, g, &local, &regions) {
                Some(patch) => {
                    let mut pieces = patch.solve(&local, previous);
                    for p in &mut pieces {
                        let i = p.first;
                        if p.last != i + 1 || !local.locked[i] || p.step.is_some() {
                            continue;
                        }
                        let [a, b] =
                            [local.points[i], local.points[i + 1]].map(|v| v.map(|x| x as f32));
                        if !codex_core::guide::unsupported(a, b) || patch.altered.at_fall(a, b) {
                            continue;
                        }
                        // Only the original graph edge on its own tile.
                        // Never reinterpret a ladder, gate or lift as stairs.
                        let (Some(u), Some(v)) = (local.nodes[i], local.nodes[i + 1]) else {
                            continue;
                        };
                        let Some(id) = regions.block(u) else { continue };
                        if regions.block(v) != Some(id) {
                            continue;
                        }
                        let walk = g.walk_edge(u, v);
                        if !walk
                            && !g.descent_action(u, v).is_some_and(|action| {
                                action.phases.first().is_some_and(|p| {
                                    p.step == codex_core::ways::actions::Step::Drop
                                })
                            })
                        {
                            continue;
                        }
                        if let Some(tile) = patch.tiles.iter().find(|t| t.id == id) {
                            // Even when samples look continuous, an explicit
                            // drop keeps its split. Only refine its two sides.
                            p.step = tile
                                .step(a, b)
                                .filter(|s| walk || matches!(s, Step::Edge { .. }));
                        }
                    }
                    pieces
                }
                None => (0..last - first)
                    .map(|i| local.original(i, "no connection"))
                    .collect(),
            };
            for mut p in pieces.into_iter().rev() {
                p.first += first;
                p.last += first;
                out.push(p);
            }
            last = first;
        }
        out.reverse();
        plan.validate(out)
    }

    pub fn resident_bytes(&self) -> usize {
        self.resident
    }

    pub fn prepare(&mut self, r: &mut Reader, g: &Graph, plan: &Plan) -> Option<Patch<'_>> {
        let mut index = Vec::new();
        let regions = self.regions(r, g, &mut index)?;
        self.window(r, g, plan, &regions)
    }

    /// Bind the sidecar to the original graph once per walk, before using
    /// even its node-to-tile index. Missing or obsolete data is a cache miss.
    fn regions<'a>(
        &mut self,
        r: &Reader,
        g: &Graph,
        index: &'a mut Vec<u8>,
    ) -> Option<Regions<'a>> {
        let map = g.map;
        let digest = g.source_digest?;
        if self.graph != Some(digest) {
            *self = Self {
                graph: Some(digest),
                altered: Altered::read(r.paths, map),
                ..Self::default()
            };
        }
        let bytes = std::fs::read(crate::pathgraph::graph_path(r.paths, map)).ok()?;
        if Sha256::digest(&bytes)[..] != digest {
            return None;
        }
        *index = std::fs::read(r.paths.join(format!("{}.regions.bin", map.as_str()))).ok()?;
        Regions::read(index, &bytes, g.node_count() as u32)
    }

    fn window(
        &mut self,
        r: &mut Reader,
        g: &Graph,
        plan: &Plan,
        regions: &Regions,
    ) -> Option<Patch<'_>> {
        let map = g.map;
        let mut needed = Vec::new();
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for (&p, &node) in plan.points.iter().zip(&plan.nodes) {
            for k in 0..2 {
                min[k] = min[k].min(p[k] as f32);
                max[k] = max[k].max(p[k] as f32);
            }
            if let Some(n) = node {
                let id = regions.block(n)?;
                if !needed.iter().any(|&(t, _)| t == id) {
                    needed.push((id, n))
                }
            }
        }
        let centre = std::array::from_fn(|i| (min[i] + max[i]) * 0.5);
        let half = (max[0] - min[0]).max(max[1] - min[1]) * 0.5 + 16.;
        if !half.is_finite() || half > 224. || needed.is_empty() {
            return None;
        }
        for &(id, n) in &needed {
            if let Some(i) = self
                .recent
                .iter()
                .position(|t| t.id == id && t.terrain.contains(centre, half))
            {
                let hit = self.recent.remove(i)?;
                self.recent.push_front(hit);
                continue;
            }
            let Some(frame) = Frame::mapped(id, map, r.mapper) else {
                continue;
            };
            let Some(tile) = Tile::load(
                &mut r.catalog,
                r.mods,
                regions,
                n,
                frame,
                centre,
                half + 24.,
            ) else {
                continue;
            };
            if tile.bytes > LIMIT {
                continue;
            }
            while self.resident > LIMIT - tile.bytes {
                self.resident -= self.recent.pop_back()?.bytes;
            }
            self.resident += tile.bytes;
            self.recent.push_front(tile);
        }
        let tiles: Vec<_> = needed
            .iter()
            .filter_map(|&(id, _)| {
                self.recent
                    .iter()
                    .find(|t| t.id == id && t.terrain.contains(centre, half))
            })
            .collect();
        if tiles.len() != needed.len() {
            return None;
        }
        let polys: Vec<_> = tiles.iter().map(|t| (t.id, t.polys.as_slice())).collect();
        let mesh = Mesh::build(&polys, |a, b| ordinary(g, a, b));
        Some(Patch {
            mesh,
            altered: &self.altered,
            tiles,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stairs_need_continuous_support_and_clearance_in_both_directions() {
        let a = [0., 0., 0.];
        let b = [4., 0., 5.];
        assert!(codex_core::guide::unsupported(a, b));
        for (from, to) in [(a, b), (b, a)] {
            for stairs in [false, true] {
                let ground = |[x, _, _]: Point| {
                    Some(if stairs {
                        (x * 5.).round() / 4.
                    } else {
                        x * 1.25
                    })
                };
                let step = survey_step(from, to, ground, |_, _| true, |_, _| false);
                assert!(matches!(step, Some(Step::Walk(_))));
                let wall = |p: Point, q: Point| (p[0] - 2.) * (q[0] - 2.) > 0.;
                let step = survey_step(from, to, ground, wall, |_, _| false);
                assert!(matches!(
                    step,
                    Some(Step::Edge {
                        kind: Edge::Unknown,
                        ..
                    })
                ));
            }
        }
    }

    #[test]
    fn a_gap_between_harmless_heights_can_still_be_fatal() {
        let a = [0., 0., 8.];
        let b = [4., 0., 0.];
        for (pit, clear, expected) in [
            (Some(0.), true, Edge::Down),
            (Some(0.), false, Edge::Unknown),
            (None, true, Edge::Unknown),
            (Some(-20.), true, Edge::Danger),
        ] {
            let ground = |[x, _, _]: Point| {
                if x < 2. {
                    Some(8.)
                } else if x < 3. {
                    pit
                } else {
                    Some(0.)
                }
            };
            let step = survey_step(a, b, ground, |_, _| true, |_, _| clear).unwrap();
            let Step::Edge {
                approach,
                landing,
                kind,
            } = step
            else {
                panic!("walked across a gap")
            };
            assert_eq!(kind, expected);
            assert!(approach.iter().all(|p| p[2] == 8.));
            assert!(landing.iter().all(|p| p[2] == 0.));
        }
    }

    /// Flat ground with a crooked line over it: straightened, but not where
    /// a mod changed the object beside it.
    #[test]
    fn the_line_beside_a_changed_object_stays_the_original() {
        use crate::{collision::Builder, navmesh::tests as nav};
        let verts = [[0., 0., 0.], [20., 0., 0.], [20., 0., -20.], [0., 0., -20.]];
        let face = nav::TestFace {
            verts: vec![0, 1, 2, 3],
            across: vec![None; 4],
            user: Vec::new(),
        };
        let ground = crate::navmesh::NavMesh::read(&nav::navmesh_hkx(&verts, &[face])).unwrap();
        let id = BlockId::from_parts(60, 40, 40, 0);
        let mut floor = Builder::new(Frame::local(id));
        floor.reference("ground", &ground).unwrap();
        let square = vec![[0., 0., 0.], [20., 0., 0.], [20., 20., 0.], [0., 20., 0.]];
        let polys: Vec<Poly> = vec![(0, square, vec![0, 1, 2, 3])];
        let tile = Tile {
            id,
            polys: polys.clone(),
            terrain: floor.finish(),
            assets: Builder::new(Frame::local(id)).finish(),
            bytes: 0,
        };
        let plan = Plan {
            points: vec![[5., 5., 0.], [8., 6., 0.], [12., 5., 0.]],
            nodes: vec![None; 3],
            locked: vec![false; 2],
        };
        let line = |x: f32| {
            let altered = Altered::new(&[[[x, 5., 0.], [x + 1., 6., 2.]]]);
            let patch = Patch {
                mesh: Mesh::build(&[(id, polys.as_slice())], |_, _| true),
                altered: &altered,
                tiles: vec![&tile],
            };
            let pieces = patch.solve(&plan, None);
            pieces.iter().map(|p| p.reason).collect::<Vec<_>>()
        };
        assert_eq!(line(17.), ["pull"], "a changed object further off");
        assert!(line(8.).iter().all(|r| *r != "pull"));
    }
}
