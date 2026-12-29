//! What the drop survey ([`super::drops`]) finds on the game's own maps. It
//! takes most of the time of a first path build and gives the same answer on
//! every machine, so the answer is shipped. It counts only for the very same
//! links, places and map files, without a mod's maps; else the survey runs as
//! ever.
//! Verdicts only, no collision data.

use super::Catalog;
use super::drops::{Evidence, Survey};
use crate::regions::Regions;
use codex_core::{coords::BlockId, paths::Graph};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};

/// One part of [`pack`] after the other: the `<map>.survey.bin` of a build
/// with `codex-paths-build ... check cuts`, which surveys all, put together.
/// To be made anew when [`crate::pathgraph::PATHS_PLAN`] goes up; without that
/// the game's update or the new plan costs a player the survey's minutes.
const STOCK: &[u8] = include_bytes!("known_drops.bin");
const DIGEST: usize = 32;

/// The survey's answer for one map.
#[derive(Debug)]
pub(crate) struct Answer {
    pub rows: Vec<Survey>,
    /// The field links with a wall across.
    pub walls: Vec<(u32, u32)>,
}

/// The drops the survey looks at, still without an answer. `None` where one
/// has no block: the survey says so itself.
fn asked(graph: &Graph, regions: &Regions<'_>) -> Option<Vec<Survey>> {
    let rows = graph.drop_candidates().map(|(a, b)| {
        Some(Survey {
            nodes: [a, b],
            blocks: [regions.block(a)?, regions.block(b)?],
            families: Default::default(),
        })
    });
    rows.collect()
}

/// All the survey goes by: every link with its ends' places and blocks, and
/// the sizes of the blocks' files.
fn digest(
    sizes: &dyn Fn(BlockId) -> [u64; 5],
    graph: &Graph,
    regions: &Regions<'_>,
    rows: &[Survey],
    links: &[(u32, u32)],
) -> [u8; DIGEST] {
    let mut h = Sha256::new();
    h.update(graph.map.as_str());
    let mut blocks = BTreeSet::new();
    let mut link = |a: u32, b: u32| {
        for n in [a, b] {
            h.update(n.to_le_bytes());
            for v in graph.position(n) {
                h.update(v.to_bits().to_le_bytes());
            }
            let block = regions.block(n);
            h.update(block.map_or(0, |b| b.0).to_le_bytes());
            blocks.extend(block.map(|b| b.0));
        }
    };
    rows.iter().for_each(|r| link(r.nodes[0], r.nodes[1]));
    // Between the two lists: no link leads from a point to itself.
    link(0, 0);
    links.iter().for_each(|&(a, b)| link(a, b));
    for b in blocks {
        for size in sizes(BlockId(b)) {
            h.update(size.to_le_bytes());
        }
    }
    h.finalize().into()
}

/// The answer for this map, if it was asked the very same before.
pub(crate) fn answer(
    catalog: &Catalog<'_>,
    graph: &Graph,
    regions: &Regions<'_>,
    links: &[(u32, u32)],
) -> Option<Answer> {
    look_up(STOCK, &|b| catalog.sizes(b), graph, regions, links)
}

fn look_up(
    shipped: &[u8],
    sizes: &dyn Fn(BlockId) -> [u64; 5],
    graph: &Graph,
    regions: &Regions<'_>,
    links: &[(u32, u32)],
) -> Option<Answer> {
    if graph.node_count() == 0 {
        return None;
    }
    let mut rows = asked(graph, regions)?;
    let digest = digest(sizes, graph, regions, &rows, links);
    let body = find(shipped, &digest)?;
    let (found, walls) = body.split_at_checked(rows.len())?;
    for (row, &b) in rows.iter_mut().zip(found) {
        row.families = [evidence(b & 3)?, evidence(b >> 2)?];
    }
    let walls = (walls.as_chunks::<4>().0.iter())
        .map(|i| links.get(u32::from_le_bytes(*i) as usize).copied())
        .collect::<Option<_>>()?;
    Some(Answer { rows, walls })
}

/// One map's part of the shipped file.
pub(crate) fn pack(
    catalog: &Catalog<'_>,
    graph: &Graph,
    regions: &Regions<'_>,
    links: &[(u32, u32)],
    found: &Answer,
) -> Vec<u8> {
    pack_with(&|b| catalog.sizes(b), graph, regions, links, found)
}

fn pack_with(
    sizes: &dyn Fn(BlockId) -> [u64; 5],
    graph: &Graph,
    regions: &Regions<'_>,
    links: &[(u32, u32)],
    Answer { rows, walls }: &Answer,
) -> Vec<u8> {
    let mut body: Vec<u8> = (rows.iter())
        .map(|r| r.families[0] as u8 | (r.families[1] as u8) << 2)
        .collect();
    let walls: HashSet<_> = walls.iter().collect();
    for (i, l) in links.iter().enumerate() {
        if walls.contains(l) {
            body.extend((i as u32).to_le_bytes());
        }
    }
    let size = body.len() as u32;
    let body = miniz_oxide::deflate::compress_to_vec(&body, 9);
    let mut out = digest(sizes, graph, regions, rows, links).to_vec();
    out.extend(size.to_le_bytes());
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

fn evidence(b: u8) -> Option<Evidence> {
    [Evidence::Blocked, Evidence::Opening, Evidence::Supported]
        .into_iter()
        .find(|e| *e as u8 == b)
}

/// The unpacked part with this digest.
fn find(mut all: &[u8], digest: &[u8; DIGEST]) -> Option<Vec<u8>> {
    loop {
        let (of, rest) = all.split_first_chunk::<DIGEST>()?;
        let (size, rest) = rest.split_first_chunk::<4>()?;
        let (packed, rest) = rest.split_first_chunk::<4>()?;
        let (body, rest) = rest.split_at_checked(u32::from_le_bytes(*packed) as usize)?;
        if of == digest {
            let size = u32::from_le_bytes(*size) as usize;
            let body = miniz_oxide::inflate::decompress_to_vec_with_limit(body, size).ok()?;
            return (body.len() == size).then_some(body);
        }
        all = rest;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{navmesh::tests::two_squares, regions::Index};
    use codex_core::{coords::MapName, paths::GraphBuilder};

    #[test]
    fn the_answer_counts_for_the_very_same_question_only() {
        let graph = |x: f32| {
            let mut b = GraphBuilder::default();
            for p in [[x, 0., 10.], [2., 0., 0.], [5., 0., 0.], [7., 0., 0.]] {
                b.add_node(p);
            }
            b.add_edge(0, 1);
            b.add_edge(1, 2);
            b.finish(MapName::Overworld)
        };
        let place = crate::pathgraph::Placement {
            block: BlockId::from_parts(60, 40, 40, 0),
            offset: [0.; 3],
            grid: true,
        };
        let mesh = [crate::navmesh::NavMesh::read(&two_squares()).unwrap()];
        let mut index = Index::default();
        index.record(&place, &mesh, [0, 4], &[0, 1]);
        let bytes = index.finish(b"g");
        let regions = Regions::read(&bytes, b"g", 4).unwrap();
        let g = graph(0.);
        let links = [(1, 2), (2, 3)];
        let mut rows = asked(&g, &regions).unwrap();
        assert_eq!(rows.len(), 1);
        rows[0].families = [Evidence::Supported, Evidence::Opening];
        let walls = vec![(2, 3)];
        let sizes = |_| [7; 5];
        // The part of another map stands before it.
        let found = Answer { rows, walls };
        let mut all = pack_with(&sizes, &graph(9.), &regions, &links, &found);
        all.extend(pack_with(&sizes, &g, &regions, &links, &found));

        let read = look_up(&all, &sizes, &g, &regions, &links).unwrap();
        assert_eq!(read.rows[0].nodes, [0, 1]);
        assert_eq!(read.rows[0].families, found.rows[0].families);
        assert_eq!(read.walls, found.walls);
        // Another place, another link, another file: the survey runs.
        assert!(look_up(&all, &sizes, &graph(1.), &regions, &links).is_none());
        assert!(look_up(&all, &sizes, &g, &regions, &links[..1]).is_none());
        assert!(look_up(&all, &|_| [8; 5], &g, &regions, &links).is_none());
        // A torn file is no answer.
        assert!(look_up(&all[..all.len() - 1], &sizes, &g, &regions, &links).is_none());
    }

    #[test]
    fn the_shipped_answer_has_its_three_maps() {
        let mut all = STOCK;
        let mut parts = 0;
        while let Some((digest, rest)) = all.split_first_chunk::<DIGEST>() {
            assert!(find(STOCK, digest).is_some_and(|b| !b.is_empty()));
            let packed = u32::from_le_bytes(rest[4..8].try_into().unwrap());
            all = &rest[8 + packed as usize..];
            parts += 1;
        }
        assert_eq!((parts, all.len()), (3, 0));
        // A new plan may ask other questions: make the file anew, see STOCK.
        assert_eq!(crate::pathgraph::PATHS_PLAN, 36);
    }
}
