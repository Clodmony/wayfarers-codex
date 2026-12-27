//! Walk checks on a single explicitly selected collision family and
//! instance. The caller supplies verified support identities and includes
//! all active obstructions in the block. No material is walkable by default.
use super::*;
use codex_core::corridor::{Floor, Profile, Surface, covered_by, footprint_by};

pub struct Ground<'a, F> {
    block: &'a Block,
    profile: Profile,
    supports: F,
}

impl<'a, F: Fn(&Source, Material, Option<u32>) -> bool> Ground<'a, F> {
    pub fn new(block: &'a Block, profile: Profile, supports: F) -> Self {
        Self {
            block,
            profile,
            supports,
        }
    }

    fn allowed(&self, source: u32, material: Material, key: Option<u32>) -> bool {
        self.block
            .sources
            .get(source as usize)
            .is_some_and(|s| (self.supports)(s, material, key))
    }
}

impl<F: Fn(&Source, Material, Option<u32>) -> bool> Surface for Ground<'_, F> {
    fn floor(&self, p: Point, tolerance: f32) -> Option<Floor> {
        let mut floor: Option<Floor> = None;
        for hit in stack_at(self.block, [p[0], p[1]]) {
            if hit.up <= 0. || (p[2] - hit.height).abs() > tolerance {
                continue;
            }
            if !self.allowed(hit.source, hit.material, hit.key) {
                return None;
            }
            // Coincident triangles share a seam. Two plausible layers
            // within tolerance cannot be resolved by nearest height.
            if let Some(old) = floor {
                if (hit.height - old.height).abs() > 0.001 {
                    return None;
                }
                floor = Some(Floor {
                    height: old.height,
                    up: old.up.min(hit.up),
                });
            } else {
                floor = Some(Floor {
                    height: hit.height,
                    up: hit.up,
                });
            }
        }
        floor
    }

    fn clear(&self, a: Point, b: Point, radius: f32, height: f32) -> bool {
        if segment_clear(self.block, a, b, radius, height) {
            return true;
        }
        // A level box on a ramp intersects its own supporting plane.
        // Only an admitted, upward walking face may touch the foot band.
        // Sweep the rest of the body unchanged, including its full height.
        let step = self.profile.step;
        let lift = |p| add(p, [0., 0., step]);
        if !segment_clear(self.block, lift(a), lift(b), radius, height - step) {
            return false;
        }
        let half = [radius, radius, step * 0.5];
        let start = add(a, [0., 0., half[2]]);
        let delta = sub(b, a);
        let bounds = Bounds {
            lo: sub(
                std::array::from_fn(|i| a[i].min(b[i])),
                [radius, radius, 0.],
            ),
            hi: add(
                std::array::from_fn(|i| a[i].max(b[i])),
                [radius, radius, step],
            ),
        };
        !self.block.any(bounds, |t| {
            if !t.blocks(start, delta, half) {
                return false;
            }
            let [v, w, x] = t.p;
            let n = cross(sub(w, v), sub(x, v));
            n[2] <= 0.
                || n[2] < self.profile.min_up * dot(n, n).sqrt()
                || !self.allowed(
                    t.source,
                    (t.material >= 0).then_some(t.material),
                    (t.key != u32::MAX).then_some(t.key),
                )
        })
    }

    fn covered(&self, a: Point, b: Point) -> bool {
        if !self.block.contains([a[0], a[1]], 0.) || !self.block.contains([b[0], b[1]], 0.) {
            return false;
        }
        let band = self.profile.step.max(self.profile.tolerance);
        covered_by(self.supports_near(a, b, 0.), a, b, band)
    }
    fn footprint(&self, a: Point, b: Point, radius: f32) -> bool {
        // Diagonal square caps extend beyond the nominal radius.
        let extent = radius * std::f32::consts::SQRT_2;
        if !self.block.contains([a[0], a[1]], extent) || !self.block.contains([b[0], b[1]], extent)
        {
            return false;
        }
        footprint_by(
            self.supports_near(a, b, extent),
            a,
            b,
            radius,
            self.profile.step,
        )
    }
}

impl<F: Fn(&Source, Material, Option<u32>) -> bool> Ground<'_, F> {
    fn supports_near(&self, a: Point, b: Point, extent: f32) -> Vec<[Point; 3]> {
        let band = self.profile.step.max(self.profile.tolerance);
        let mut bounds = Bounds {
            lo: std::array::from_fn(|i| a[i].min(b[i])),
            hi: std::array::from_fn(|i| a[i].max(b[i])),
        };
        for axis in 0..2 {
            bounds.lo[axis] -= extent;
            bounds.hi[axis] += extent;
        }
        bounds.lo[2] -= band;
        bounds.hi[2] += band;
        let mut tris = Vec::new();
        self.block.any(bounds, |t| {
            let [v, w, x] = t.p;
            let n = cross(sub(w, v), sub(x, v));
            if n[2] > 0.
                && n[2] >= self.profile.min_up * dot(n, n).sqrt()
                && self.allowed(
                    t.source,
                    (t.material >= 0).then_some(t.material),
                    (t.key != u32::MAX).then_some(t.key),
                )
            {
                tris.push(t.p);
            }
            false
        });
        tris
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use codex_core::corridor::Budget;

    fn plate(z: f32) -> Triangle {
        Triangle {
            p: [[-10., -10., z], [10., -10., z], [0., 10., z]],
            source: 0,
            key: 7,
            material: 4,
        }
    }

    #[test]
    fn cached_route_checks_bind_ground_to_world_and_chain() {
        use crate::{
            navmesh::{NavMesh, tests::two_squares},
            pathgraph::{Placement, to_point},
            regions::{Cache, Check, Index, Regions, Stop},
        };
        use codex_core::{
            coords::MapName,
            paths::{GraphBuilder, NoteKind},
        };
        let map = MapName::Overworld;
        let mut builder = GraphBuilder::default();
        let a = to_point([1., 0., 2.]);
        let b = to_point([7., 0.75, 2.]);
        builder.add_node(a);
        builder.add_node(b);
        builder.add_two_way(0, 1);
        let mut g = builder.finish(map);
        let bytes = g.to_bytes();
        let found = g.find(a, true, [b[0], b[1]], Some(b[2])).unwrap();
        let mesh = || NavMesh::read(&two_squares()).unwrap();
        let at = Placement {
            block: BlockId(1),
            offset: [0.; 3],
            grid: false,
        };
        let mut index = Index::default();
        index.record(&at, &[mesh()], [0, 2], &[0, 1]);
        let data = index.finish(&bytes);
        let mut cache = Cache::new(Regions::read(&data, &bytes, 2).unwrap(), map, 1 << 20);
        let mut load = |id, _, _| {
            let mut builder = Builder::new(Frame {
                id,
                map: Some(map),
                origin: to_point(at.offset),
            });
            builder.sources.push(Source {
                block: id,
                layer: None,
                member: "test".into(),
                part: "test".into(),
                body: 1,
                filter: 1,
                convex: false,
            });
            let mesh = mesh();
            for tri in [[0, 2, 1], [0, 3, 2], [1, 5, 4], [1, 2, 5]] {
                builder.push(Triangle {
                    p: tri.map(|i| to_point(mesh.vertices[i])),
                    source: 0,
                    key: 4,
                    material: 1,
                });
            }
            Ok((at, vec![mesh], builder.finish()))
        };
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
            expansions: 32,
        };
        let observed = |_: &Source, m: Material, _: Option<u32>| m == Some(1);
        let check = Check {
            graph: &g,
            run: (&found).into(),
            endpoints: [a, b],
            profile,
            budget,
            epoch: 1,
            half: 16.,
            max_windows: 2,
        };
        let full = cache.check(check, &mut load, observed);
        assert_eq!(full.stop, None);
        assert_eq!(full.points.first(), Some(&a));
        assert_eq!(full.points.last(), Some(&b));
        let unknown = cache.check(check, |_, _, _| panic!("cached"), |_, _, _| false);
        assert!(unknown.points.is_empty());
        let expired = cache.check(
            Check { epoch: 2, ..check },
            |_, _, _| Err("unloaded".into()),
            observed,
        );
        assert_eq!(expired.stop, Some(Stop::Missing("unloaded".into())));
        assert!(expired.points.is_empty());
        g.set_climbs(&[(0, 1, NoteKind::Ladder)]);
        let check = Check {
            graph: &g,
            run: (&found).into(),
            endpoints: [a, b],
            profile,
            budget,
            epoch: 3,
            half: 16.,
            max_windows: 2,
        };
        let stop = cache.check(check, load, observed);
        assert_eq!(stop.stop, Some(Stop::Action { from: 0, to: 1 }));
        assert_eq!(stop.points, vec![a]);
    }

    #[test]
    fn only_cross_a_streaming_seam_when_both_regions_are_loaded() {
        use crate::{
            navmesh::{NavMesh, tests::two_squares},
            pathgraph::{Placement, to_point},
            regions::{Cache, Check, Index, Regions, Stop},
        };
        use codex_core::{coords::MapName, paths::GraphBuilder};
        let map = MapName::Overworld;
        let [a, b, c] = [7., 9., 17.].map(|x| to_point([x, 0., 2.]));
        let mut builder = GraphBuilder::default();
        let mut index = Index::default();
        let placement = |block: BlockId| Placement {
            block,
            offset: [8. * (block.0 - 1) as f32, 0., 0.],
            grid: false,
        };
        let mut mesh = NavMesh::read(&two_squares()).unwrap();
        for p in &mut mesh.vertices {
            p[1] = 0.;
        }
        for p in [a, b, c] {
            let n = builder.add_node(p);
            index.record(
                &placement(BlockId(n as i32 + 1)),
                std::slice::from_ref(&mesh),
                [n, n + 1],
                &[n, n],
            );
        }
        builder.add_edge(0, 1);
        builder.add_edge(1, 2);
        let graph = builder.finish(map);
        let bytes = graph.to_bytes();
        let data = index.finish(&bytes);
        let route = graph.find(a, true, [c[0], c[1]], Some(0.)).unwrap();
        let check = Check {
            graph: &graph,
            run: (&route).into(),
            endpoints: [a, c],
            profile: Profile {
                radius: 0.25,
                height: 1.8,
                step: 0.3,
                min_up: 0.75,
                pitch: 0.25,
                tolerance: 0.15,
            },
            budget: Budget {
                margin: 0.5,
                expansions: 32,
            },
            epoch: 0,
            half: 10.,
            max_windows: 2,
        };
        let replay = |max_windows, missing| {
            let regions = Regions::read(&data, &bytes, 3).unwrap();
            Cache::new(regions, map, 1 << 20).check(
                Check {
                    max_windows,
                    ..check
                },
                |id, centre, half| {
                    if id.0 == missing {
                        return Err("unloaded".into());
                    }
                    let at = placement(id);
                    let frame = Frame {
                        id,
                        map: Some(map),
                        origin: to_point(at.offset),
                    };
                    let mut builder = Builder::local(frame, centre, half).unwrap();
                    builder.sources.push(Source {
                        block: id,
                        layer: None,
                        member: "test".into(),
                        part: "floor".into(),
                        body: 1,
                        filter: 1,
                        convex: false,
                    });
                    builder.push(Triangle {
                        p: [[-24., 24.], [56., 24.], [12., -24.]]
                            .map(|[x, z]| to_point([x, 0., z])),
                        ..plate(0.)
                    });
                    Ok((at, vec![mesh.clone()], builder.finish()))
                },
                |_, m, _| m == Some(4),
            )
        };
        let complete = replay(2, 0);
        assert_eq!(complete.stop, None);
        assert_eq!(complete.windows, 2);
        assert_eq!(complete.points.last(), Some(&c));
        assert_eq!(complete.points.iter().filter(|&&p| p == b).count(), 1);
        let prefix = replay(1, 0);
        assert_eq!(prefix.stop, Some(Stop::WindowLimit));
        assert_eq!(prefix.points.last(), Some(&b));
        let stopped = replay(2, 3);
        assert_eq!(stopped.stop, Some(Stop::Missing("unloaded".into())));
        assert_eq!(stopped.points, prefix.points);
        assert!(replay(2, 2).points.is_empty());
    }

    #[test]
    fn a_source_must_be_verified_and_the_layer_unambiguous() {
        let profile = Profile {
            radius: 0.25,
            height: 1.8,
            step: 0.3,
            min_up: 0.75,
            pitch: 0.25,
            tolerance: 0.15,
        };
        let points = [[-1., 0., 0.], [1., 0., 0.]];
        let test = |faces: Vec<Triangle>, accept: bool| {
            let mut b = Builder::new(Frame::local(BlockId::NONE));
            b.sources.push(Source {
                block: b.frame.id,
                layer: None,
                member: String::new(),
                part: "floor".into(),
                body: 3,
                filter: 9,
                convex: false,
            });
            b.faces = faces;
            let block = b.finish();
            let surface = Ground::new(&block, profile, |s, m, k| {
                accept && s.body == 3 && m == Some(4) && k == Some(7)
            });
            profile.walk(
                &surface,
                &points,
                Budget {
                    expansions: 0,
                    margin: 0.,
                },
            )
        };
        assert!(test(vec![plate(0.)], true).complete);
        let mut slope = plate(0.);
        for p in &mut slope.p {
            p[2] = p[0] * 0.1;
        }
        assert!(test(vec![slope], true).complete);
        assert!(!test(vec![plate(0.)], false).complete);
        assert!(!test(vec![plate(0.), plate(-0.1)], true).complete);
        let wall = Triangle {
            p: [[0.03, -1., 0.], [0.03, 1., 0.], [0.03, 0., 2.]],
            ..plate(0.)
        };
        let stopped = test(vec![plate(0.), wall], true);
        assert_eq!(stopped.points, [points[0]]);
        assert!(!stopped.complete);
    }
}
