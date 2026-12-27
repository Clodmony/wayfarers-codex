//! Recoverable local face membership for a coarse walking graph.
//!
//! Store just one compressed node ID per original face, never the game
//! meshes. A region is usable only with the same coarse graph and a
//! reload of the same source faces, in the same order and frame.
use crate::{navmesh::NavMesh, pathgraph::Placement};
use codex_core::coords::BlockId;
use sha2::{Digest, Sha256};

fn identity(at: &Placement, meshes: &[NavMesh]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(at.block.0.to_le_bytes());
    for v in at.offset {
        h.update(v.to_le_bytes())
    }
    for m in meshes {
        for size in [m.vertices.len(), m.faces.len(), m.edges.len()] {
            h.update((size as u64).to_le_bytes());
        }
        for vertex in &m.vertices {
            for v in vertex {
                h.update(v.to_le_bytes())
            }
        }
        for f in &m.faces {
            h.update(f.start_edge.to_le_bytes());
            h.update(f.start_user_edge.to_le_bytes());
            h.update(f.edges.to_le_bytes());
            h.update(f.user_edges.to_le_bytes());
        }
        for e in &m.edges {
            for v in [e.a, e.b, e.opposite_face, e.opposite_edge] {
                h.update(v.to_le_bytes())
            }
            h.update([e.flags]);
        }
    }
    h.finalize().into()
}

const MAGIC: &[u8; 4] = b"RGN1";
const DIGEST: usize = 32;
#[derive(Default)]
pub struct Index(Vec<u8>);

impl Index {
    pub(crate) fn record(
        &mut self,
        at: &Placement,
        meshes: &[NavMesh],
        range: [u32; 2],
        nodes: &[u32],
    ) {
        if nodes.is_empty() {
            return;
        }
        debug_assert_eq!(
            nodes.len(),
            meshes.iter().map(|m| m.faces.len()).sum::<usize>()
        );
        let raw: Vec<u8> = nodes.iter().flat_map(|n| n.to_le_bytes()).collect();
        let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1);
        self.0.extend(at.block.0.to_le_bytes());
        for v in range {
            self.0.extend(v.to_le_bytes())
        }
        self.0.extend(identity(at, meshes));
        self.0.extend((compressed.len() as u32).to_le_bytes());
        self.0.extend(compressed);
    }

    pub fn finish(self, graph: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.0.len() + 4 + DIGEST);
        bytes.extend(MAGIC);
        bytes.extend(
            Sha256::new()
                .chain_update(graph)
                .chain_update(&self.0)
                .finalize(),
        );
        bytes.extend(self.0);
        bytes
    }
}

struct Entry<'a> {
    block: BlockId,
    range: std::ops::Range<u32>,
    identity: &'a [u8],
    payload: &'a [u8],
}

pub struct Regions<'a>(Vec<Entry<'a>>);

fn word(bytes: &mut &[u8]) -> Option<u32> {
    let (head, rest) = bytes.split_at_checked(4)?;
    *bytes = rest;
    Some(u32::from_le_bytes(head.try_into().ok()?))
}

impl<'a> Regions<'a> {
    pub fn read(bytes: &'a [u8], graph: &[u8], nodes: u32) -> Option<Self> {
        let (expected, mut data) = bytes.strip_prefix(MAGIC)?.split_at_checked(DIGEST)?;
        let actual = Sha256::new()
            .chain_update(graph)
            .chain_update(data)
            .finalize();
        if &actual[..] != expected {
            return None;
        }
        let mut entries = Vec::new();
        let mut next = 0;
        while !data.is_empty() {
            let block = BlockId(word(&mut data)? as i32);
            let range = word(&mut data)?..word(&mut data)?;
            if range.start != next || range.is_empty() || range.end > nodes {
                return None;
            }
            next = range.end;
            let (identity, mut rest) = data.split_at_checked(DIGEST)?;
            let n = word(&mut rest)? as usize;
            let (payload, tail) = rest.split_at_checked(n)?;
            entries.push(Entry {
                block,
                range,
                identity,
                payload,
            });
            data = tail;
        }
        (next == nodes).then_some(Self(entries))
    }

    fn entry(&self, node: u32) -> Option<&Entry<'a>> {
        self.0.get(self.0.partition_point(|e| e.range.end <= node))
    }

    pub fn block(&self, node: u32) -> Option<BlockId> {
        Some(self.entry(node)?.block)
    }

    /// Load one block at a time and verify against its effective meshes.
    pub fn membership(
        &self,
        node: u32,
        at: &Placement,
        meshes: &[NavMesh],
    ) -> Option<Vec<Vec<u32>>> {
        let e = self.entry(node)?;
        if at.block != e.block || e.identity != identity(at, meshes) {
            return None;
        }
        let n = meshes
            .iter()
            .try_fold(0usize, |s, m| s.checked_add(m.faces.len()))?;
        let len = n.checked_mul(4)?;
        let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(e.payload, len).ok()?;
        if bytes.len() != len {
            return None;
        }
        let mut data = bytes.as_slice();
        meshes
            .iter()
            .map(|m| {
                m.faces
                    .iter()
                    .map(|_| word(&mut data).filter(|v| e.range.contains(v)))
                    .collect()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navmesh::tests::two_squares;
    #[test]
    fn region_membership_is_bound_to_both_mesh_and_graph() {
        let mut mesh = [NavMesh::read(&two_squares()).unwrap()];
        let p = Placement {
            block: BlockId::from_parts(10, 0, 0, 0),
            offset: [0.; 3],
            grid: false,
        };
        let mut index = Index::default();
        index.record(&p, &mesh, [0, 2], &[0, 1]);
        let graph = b"fixture";
        let mut bytes = index.finish(graph);
        let read = Regions::read(&bytes, graph, 2).unwrap();
        assert_eq!(read.block(1), Some(p.block));
        assert_eq!(read.block(2), None);
        assert_eq!(read.membership(0, &p, &mesh), Some(vec![vec![0, 1]]));
        mesh[0].vertices[0][0] += 0.1;
        assert_eq!(read.membership(0, &p, &mesh), None);
        assert!(Regions::read(&bytes, b"stale", 2).is_none());
        assert!(Regions::read(&bytes, graph, 3).is_none());
        bytes.pop();
        assert!(Regions::read(&bytes, graph, 2).is_none());
    }
}

// A cache is scoped to one graph and map. Its owner changes the epoch
// whenever the loaded set, game or mod inputs, active bodies or world
// predicates change. No result is shared with the render thread.
use crate::{Result, collision::Block, nav_corridor::Section, pathgraph::to_point};
use codex_core::coords::MapName;
use std::collections::VecDeque;

pub struct Tile {
    block: Block,
    sections: Box<[Section]>,
    first: u32,
    bytes: usize,
}

impl Tile {
    pub fn collision(&self) -> &Block {
        &self.block
    }

    pub fn sections(&self) -> &[Section] {
        &self.sections
    }
}

pub struct Cache<'a> {
    regions: Regions<'a>,
    map: MapName,
    epoch: Option<u64>,
    limit: usize,
    resident: usize,
    recent: VecDeque<Tile>,
}

impl<'a> Cache<'a> {
    pub fn new(regions: Regions<'a>, map: MapName, limit: usize) -> Self {
        Self {
            regions,
            map,
            epoch: None,
            limit,
            resident: 0,
            recent: VecDeque::new(),
        }
    }

    /// Resident mesh, reverse lookup and collision buffers, including
    /// source names. Temporary decoding buffers belong to the loader.
    pub fn resident_bytes(&self) -> usize {
        self.resident
    }

    /// Load only on a miss. The loader supplies all active obstructions
    /// in this frame and rejects unresolved placements. Borrowing the
    /// result prevents outstanding references from defeating eviction.
    pub fn at(
        &mut self,
        node: u32,
        epoch: u64,
        centre: [f32; 2],
        half: f32,
        load: impl FnOnce(BlockId) -> Result<(Placement, Vec<NavMesh>, Block)>,
    ) -> Result<&Tile> {
        if self.epoch != Some(epoch) {
            self.recent.clear();
            self.resident = 0;
            self.epoch = Some(epoch);
        }
        if !(half.is_finite() && half > 0. && centre.iter().all(|v| v.is_finite())) {
            return Err("invalid route window".into());
        }
        let entry = self.regions.entry(node).ok_or("unknown route region")?;
        let first = entry.range.start;
        if let Some(i) = self
            .recent
            .iter()
            .position(|t| t.first == first && t.block.contains(centre, half))
        {
            let tile = self.recent.remove(i).unwrap();
            self.recent.push_front(tile);
            return Ok(&self.recent[0]);
        }
        let (at, meshes, block) = load(entry.block)?;
        if !block.contains(centre, half) {
            return Err("collision tile misses the requested route window".into());
        }
        if block.frame.id != entry.block
            || block.frame.map != Some(self.map)
            || block.frame.origin != to_point(at.offset)
        {
            return Err("collision and navigation frames disagree".into());
        }
        let nodes = self
            .regions
            .membership(node, &at, &meshes)
            .ok_or("stale route region")?;
        let sections: Box<[_]> = meshes
            .into_iter()
            .zip(nodes)
            .map(|(mesh, n)| Section::new(mesh, at.offset, n).ok_or("invalid route section"))
            .collect::<std::result::Result<_, _>>()?;
        let bytes = size_of::<Tile>()
            + block.index_bytes()
            + block.sources.capacity() * size_of::<crate::collision::Source>()
            + block
                .sources
                .iter()
                .map(|s| s.member.capacity() + s.part.capacity())
                .sum::<usize>()
            + sections.iter().map(Section::bytes).sum::<usize>();
        if bytes > self.limit {
            return Err("route tile exceeds memory budget".into());
        }
        while self.resident > self.limit - bytes {
            self.resident -= self.recent.pop_back().unwrap().bytes;
        }
        self.resident += bytes;
        self.recent.push_front(Tile {
            block,
            sections,
            first,
            bytes,
        });
        Ok(&self.recent[0])
    }
}

#[derive(Clone, Copy)]
/// One search in a single world epoch. The profile and body selector
/// must come from the same observation as the active collision window.
pub struct Check<'a> {
    pub graph: &'a codex_core::paths::Graph,
    pub run: codex_core::paths::WalkRun<'a>,
    pub endpoints: [codex_core::paths::Point; 2],
    pub profile: codex_core::corridor::Profile,
    pub budget: codex_core::corridor::Budget,
    pub epoch: u64,
    pub half: f32,
    pub max_windows: usize,
}

/// An incomplete answer is still useful. No position past a missing
/// window or unknown action is appended to the supported prefix.
#[derive(Debug, PartialEq)]
pub enum Stop {
    Action { from: u32, to: u32 },
    WindowLimit,
    Missing(String),
    Unsupported,
    Short,
}

pub struct Checked {
    pub points: Vec<codex_core::paths::Point>,
    pub stop: Option<Stop>,
    pub windows: usize,
    pub epoch: u64,
}

impl Cache<'_> {
    /// Stream the original path one collision window at a time. Both
    /// sides of a block seam must fit in memory together. The loader must
    /// include active neighbouring obstructions in *every* returned
    /// window, even if the navigation meshes belong to different blocks.
    pub fn check(
        &mut self,
        check: Check<'_>,
        mut load: impl FnMut(BlockId, [f32; 2], f32) -> Result<(Placement, Vec<NavMesh>, Block)>,
        supports: impl Fn(&crate::collision::Source, crate::collision::Material, Option<u32>) -> bool,
    ) -> Checked {
        use crate::{collision::walking::Ground, nav_corridor};
        let Check {
            graph,
            run,
            endpoints,
            profile,
            budget,
            epoch,
            half,
            max_windows,
        } = check;
        let mut out = Checked {
            points: Vec::new(),
            stop: Some(Stop::Unsupported),
            windows: 0,
            epoch,
        };
        let Some(nodes) = run.in_graph(graph) else {
            return out;
        };
        let room = half - profile.radius * std::f32::consts::SQRT_2;
        if self.map != graph.map || !room.is_finite() || room <= 0. {
            return out;
        }
        let mut at = 0;
        let mut start = endpoints[0];
        while out.windows < max_windows {
            let centre = [start[0], start[1]];
            let Some(primary) = self.regions.entry(nodes[at]).map(|e| e.range.start) else {
                out.stop = Some(Stop::Missing("unknown route block".into()));
                return out;
            };
            let mut end = at;
            let mut other = None;
            while end + 1 < nodes.len() {
                let (a, b) = (nodes[end], nodes[end + 1]);
                if !graph.walk_edge(a, b) {
                    break;
                }
                let p = graph.position(b);
                if (0..2).any(|i| (p[i] - centre[i]).abs() > room) {
                    break;
                }
                let Some(entry) = self.regions.entry(b) else {
                    break;
                };
                if entry.range.start != primary {
                    // Take just the seam here. The next window starts
                    // on the landing and loads the next region as owner.
                    other = Some((entry.range.start, b));
                    end += 1;
                    break;
                }
                end += 1;
            }
            out.windows += 1;
            for n in std::iter::once(nodes[at]).chain(other.map(|(_, n)| n)) {
                if let Err(reason) =
                    self.at(n, epoch, centre, half, |block| load(block, centre, half))
                {
                    out.stop = Some(Stop::Missing(reason));
                    return out;
                }
            }
            let tile = |first| {
                self.recent
                    .iter()
                    .find(|t| t.first == first && t.block.contains(centre, half))
            };
            let Some(home) = tile(primary) else {
                out.stop = Some(Stop::Missing("route seam exceeds tile budget".into()));
                return out;
            };
            let neighbour = other.and_then(|(id, _)| tile(id));
            let sections = home
                .sections()
                .iter()
                .chain(neighbour.into_iter().flat_map(Tile::sections));
            let ground = Ground::new(home.collision(), profile, &supports);
            let last = end + 1 == nodes.len();
            let goal = if last && !run.ends_short {
                endpoints[1]
            } else {
                graph.position(nodes[end])
            };
            let walk = nav_corridor::refine_nodes(
                sections,
                graph,
                &nodes[at..=end],
                [start, goal],
                &ground,
                (profile, budget),
                false,
            );
            if walk.points.is_empty()
                || (!out.points.is_empty() && walk.points.first() != out.points.last())
            {
                return out;
            }
            let skip = usize::from(!out.points.is_empty());
            out.points.extend(walk.points.into_iter().skip(skip));
            if !walk.complete {
                return out;
            }
            if last {
                out.stop = run.ends_short.then_some(Stop::Short);
                return out;
            }
            let (from, to) = (nodes[end], nodes[end + 1]);
            if !graph.walk_edge(from, to) {
                out.stop = Some(Stop::Action { from, to });
                return out;
            }
            if end == at {
                out.stop = Some(Stop::Missing(
                    "next route node outside window or unmapped".into(),
                ));
                return out;
            }
            start = *out.points.last().unwrap();
            at = end;
        }
        out.stop = Some(Stop::WindowLimit);
        out
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use crate::{
        collision::{Builder, Frame},
        navmesh::tests::two_squares,
    };

    fn load(id: BlockId) -> (Placement, Vec<NavMesh>, Block) {
        let at = Placement {
            block: id,
            offset: [0.; 3],
            grid: false,
        };
        let block = Builder::new(Frame {
            id,
            map: Some(MapName::Overworld),
            origin: to_point(at.offset),
        })
        .finish();
        (at, vec![NavMesh::read(&two_squares()).unwrap()], block)
    }

    #[test]
    fn one_block_can_hold_several_collision_windows() {
        let (at, meshes, _) = load(BlockId(1));
        let mut index = Index::default();
        index.record(&at, &meshes, [0, 2], &[0, 1]);
        let data = index.finish(b"map");
        let mut cache = Cache::new(
            Regions::read(&data, b"map", 2).unwrap(),
            MapName::Overworld,
            usize::MAX,
        );
        let fetch = |id, centre| {
            let (at, meshes, block) = load(id);
            Ok((at, meshes, block.window(centre, 16.).unwrap()))
        };
        cache
            .at(0, 1, [0.; 2], 16., |id| fetch(id, [0.; 2]))
            .unwrap();
        cache
            .at(1, 1, [1.; 2], 14., |_| panic!("contained"))
            .unwrap();
        assert!(
            cache
                .at(1, 1, [30.; 2], 4., |id| fetch(id, [0.; 2]))
                .is_err()
        );
        cache
            .at(1, 1, [30.; 2], 4., |id| fetch(id, [30.; 2]))
            .unwrap();
        cache
            .at(1, 1, [0.; 2], 16., |_| {
                panic!("first window still resident")
            })
            .unwrap();
    }

    #[test]
    fn cache_checks_identity_reuses_and_evicts_whole_tiles() {
        let mut index = Index::default();
        for n in 0..3 {
            let (at, meshes, _) = load(BlockId(n));
            let i = n as u32 * 2;
            index.record(&at, &meshes, [i, i + 2], &[i, i + 1]);
        }
        let data = index.finish(b"map");
        let mut cache = Cache::new(
            Regions::read(&data, b"map", 6).unwrap(),
            MapName::Overworld,
            usize::MAX,
        );
        let get = |id| Ok(load(id));
        cache.at(0, 1, [0.; 2], 16., get).unwrap();
        cache
            .at(1, 1, [0.; 2], 16., |_| panic!("same tile"))
            .unwrap();
        let bytes = cache.resident_bytes();
        cache.limit = 2 * bytes;
        cache.at(2, 1, [0.; 2], 16., get).unwrap();
        cache
            .at(0, 1, [0.; 2], 16., |_| panic!("still resident"))
            .unwrap();
        cache.at(4, 1, [0.; 2], 16., get).unwrap();
        assert_eq!(cache.resident_bytes(), cache.limit);
        assert!(
            cache
                .at(2, 1, [0.; 2], 16., |_| Err("evicted".into()))
                .is_err()
        );
        assert!(
            cache
                .at(0, 2, [0.; 2], 16., |_| Err("changed world".into()))
                .is_err()
        );
        assert_eq!(cache.resident_bytes(), 0);
        assert!(
            cache
                .at(0, 2, [0.; 2], 16., |id| {
                    let (at, meshes, mut block) = load(id);
                    block.frame.origin[2] += 0.25;
                    Ok((at, meshes, block))
                })
                .is_err()
        );
        cache.limit = bytes - 1;
        assert!(cache.at(0, 2, [0.; 2], 16., get).is_err());
        assert_eq!(cache.resident_bytes(), 0);
    }
}
