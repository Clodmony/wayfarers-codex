//! The route network from the 3D map for any part of the three maps. It
//! replaces the plan 35 network in the cells its table names and joins it
//! at their edge. A table holds points and links only, no collision shapes.
//!
//! It stands in for the Caria pilot too. `CODEX_CARIA_MESH=caria` leaves
//! only the pilot, `0` neither. A table counts only on the exact plan 35
//! file it was made for.

use super::caria_mesh::Leap;
use super::{Graph, Links, NewLinks, NodeIndex, Point, Ways};
use crate::store::MapName;
use std::collections::HashSet;
use std::sync::Arc;

/// Edge of the replaced cells, in metres.
const CELL_M: f32 = 64.0;
/// Width of the joining strip inside a patch's outer edge.
const BAND_M: f32 = 10.0;

/// The switch: on unless `CODEX_CARIA_MESH` is `0` or `caria`.
pub(super) fn enabled() -> bool {
    std::env::var_os("CODEX_CARIA_MESH").is_none_or(|v| v != "0" && v != "caria")
}

fn data(map: MapName) -> Option<&'static [u8]> {
    match map {
        MapName::Overworld => Some(include_bytes!("world_overworld.bin")),
        MapName::Underground => Some(include_bytes!("world_underground.bin")),
        _ => None,
    }
}

/// The map's network as it is shipped, while it is switched on.
pub(super) fn in_use(map: MapName) -> Option<Table> {
    let d = data(map).filter(|_| enabled())?;
    let nodes = u32::from_le_bytes(d[40..44].try_into().unwrap());
    read(d, Some(d[8..40].try_into().unwrap()), nodes as usize)
}

/// The replaced 64 m cells, one bit each.
#[derive(Default)]
struct Cells {
    min: [i32; 2],
    size: [i32; 2],
    bits: Vec<u64>,
}

impl Cells {
    fn new(cells: &[[i32; 2]]) -> Cells {
        let end = |k: usize, f: fn(i32, i32) -> i32| cells.iter().map(|c| c[k]).reduce(f);
        let min = [0, 1].map(|k| end(k, i32::min).unwrap_or(0));
        let size = [0, 1].map(|k| end(k, i32::max).map_or(0, |m| m - min[k] + 1));
        let mut out = Cells {
            min,
            size,
            bits: vec![0; (size[0] * size[1]) as usize / 64 + 1],
        };
        for &c in cells {
            let i = out.slot(c).unwrap_or_default();
            out.bits[i / 64] |= 1 << (i % 64);
        }
        out
    }

    fn slot(&self, c: [i32; 2]) -> Option<usize> {
        let [x, y] = [c[0] - self.min[0], c[1] - self.min[1]];
        ((0..self.size[0]).contains(&x) && (0..self.size[1]).contains(&y))
            .then_some((y * self.size[0] + x) as usize)
    }

    fn has(&self, c: [i32; 2]) -> bool {
        self.slot(c)
            .is_some_and(|i| self.bits[i / 64] >> (i % 64) & 1 == 1)
    }

    /// Whether plan 35 gives way at `p`: the square a strip's width round it
    /// lies in replaced cells. A far edge belongs to the cell before it.
    fn inner(&self, p: Point) -> bool {
        let low = [p[0], p[1]].map(|v| ((v - BAND_M) / CELL_M).floor() as i32);
        let high = [p[0], p[1]].map(|v| ((v + BAND_M) / CELL_M).ceil() as i32 - 1);
        self.has(low)
            && self.has(high)
            && self.has([low[0], high[1]])
            && self.has([high[0], low[1]])
    }
}

pub(super) struct Table {
    cells: Cells,
    pub(super) points: Vec<Point>,
    /// Both ways: floor walks, and the joins from a plan 35 node.
    pub(super) walks: Links,
    /// One way.
    pub(super) drops: Links,
    /// Plan 35 links that stay in the replaced cells.
    keep: HashSet<(u32, u32)>,
    /// Plan 35 links in the strip that the floor does not carry.
    cut: HashSet<(u32, u32)>,
    /// Kept plan 35 links nothing proves: neither the floor nor a checked
    /// drop. They cost what an unproved step costs today ([`super::LEAP_COST_M`]).
    doubtful: Links,
    /// The same for links that are no drop: level, rising, or down 1 m at
    /// most, and for walks of ours to take only when nothing else leads
    /// there. They cost as much, and have words of their own.
    unproved: Links,
    /// One way: running jumps made in the game, with what the player is
    /// told there.
    leaps: Vec<Leap>,
}

impl Table {
    /// Whether plan 35 gives way at `p`.
    pub(super) fn inner(&self, p: Point) -> bool {
        self.cells.inner(p)
    }
}

#[cfg(test)]
impl Table {
    /// Whether nothing proves the kept plan 35 link `e`.
    pub(super) fn doubts(&self, e: (u32, u32)) -> bool {
        self.doubtful.contains(&e) || self.unproved.contains(&e)
    }

    /// Whether the table takes out the plan 35 link `e` from `p` to `q`,
    /// or the way back in the strip.
    pub(super) fn replaces(&self, e: (u32, u32), p: Point, q: Point) -> bool {
        let given = (self.inner(p) || self.inner(q)) && !self.keep.contains(&e);
        given || self.cut.contains(&e) || self.cut.contains(&(e.1, e.0))
    }
}

/// Numbers of 7 bits a byte, low bits first.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn num(&mut self) -> Option<u32> {
        let mut v = 0;
        for shift in (0..32).step_by(7) {
            let (&b, rest) = self.0.split_first()?;
            self.0 = rest;
            v |= u32::from(b & 127) << shift;
            if b < 128 {
                return Some(v);
            }
        }
        None
    }

    fn signed(&mut self) -> Option<i32> {
        let v = self.num()?;
        Some((v >> 1) as i32 ^ -((v & 1) as i32))
    }

    /// `n` numbers stored as steps from the one before.
    fn steps(&mut self, n: usize) -> Option<Vec<i32>> {
        let mut at = 0i32;
        (0..n)
            .map(|_| {
                at = at.checked_add(self.signed()?)?;
                Some(at)
            })
            .collect()
    }

    fn rising(&mut self, n: usize) -> Option<Vec<u32>> {
        let mut at = 0u32;
        (0..n)
            .map(|_| {
                at = at.checked_add(self.num()?)?;
                Some(at)
            })
            .collect()
    }

    /// Links by rising start, each end as a step from its start.
    fn links(&mut self, n: usize) -> Option<Links> {
        self.rising(n)?
            .into_iter()
            .map(|a| Some((a, a.checked_add_signed(self.signed()?)?)))
            .collect()
    }

    /// A length and UTF-8.
    fn words(&mut self) -> Option<String> {
        let n = self.num()? as usize;
        let (text, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        String::from_utf8(text.to_vec()).ok()
    }
}

/// Bytes before the packed numbers: name, plan 35 digest, nodes before
/// ours, unpacked size, check.
const HEAD: usize = 52;

/// First bytes of a digest over all but the check itself: whether stored
/// bytes are the ones written.
fn check(head: &[u8], packed: &[u8]) -> [u8; 4] {
    use sha2::{Digest, Sha256};
    let all = Sha256::new().chain_update(head).chain_update(packed);
    let all = all.finalize();
    [all[0], all[1], all[2], all[3]]
}

/// The table, if it was made for this plan 35 file and node count.
fn read(data: &[u8], digest: Option<[u8; 32]>, nodes: usize) -> Option<Table> {
    let (head, packed) = data.split_at_checked(HEAD)?;
    let (made_for, numbers) = head
        .strip_prefix(b"WMESH4\0\0")?
        .split_first_chunk::<32>()?;
    let ([base, size, sum], []) = numbers.as_chunks::<4>() else {
        return None;
    };
    let (base, size) = (u32::from_le_bytes(*base), u32::from_le_bytes(*size));
    if digest != Some(*made_for)
        || nodes != base as usize
        || check(&head[..HEAD - 4], packed) != *sum
    {
        return None;
    }
    let body = miniz_oxide::inflate::decompress_to_vec_with_limit(packed, size as usize).ok()?;
    numbers_of(&body, base)
}

/// The table's numbers, unpacked.
fn numbers_of(body: &[u8], base: u32) -> Option<Table> {
    let mut r = Reader(body);
    let mut count = || r.num().map(|n| n as usize);
    let [cells, points, walks] = [count()?, count()?, count()?];
    let [joins, drops, keep] = [count()?, count()?, count()?];
    let [cut, doubtful, unproved, leaps] = [count()?, count()?, count()?, count()?];
    let (x, y) = (r.steps(cells)?, r.steps(cells)?);
    let cells: Vec<[i32; 2]> = x.into_iter().zip(y).map(|(x, y)| [x, y]).collect();
    let (x, y, z) = (r.steps(points)?, r.steps(points)?, r.steps(points)?);
    let points: Vec<Point> = x
        .into_iter()
        .zip(y)
        .zip(z)
        .map(|((x, y), z)| {
            [
                (x as f32 + 0.5) / 5.0,
                (y as f32 + 0.5) / 5.0,
                z as f32 / 20.0,
            ]
        })
        .collect();
    let ends = (0..points.len())
        .map(|_| r.num())
        .collect::<Option<Vec<u32>>>()?;
    // Every link takes a byte at least: a broken count asks for no more.
    let mut all: Links = Vec::with_capacity((walks + joins).min(body.len()));
    for (a, &n) in (base..).zip(&ends) {
        let mut b = a;
        for _ in 0..n {
            b = b.checked_add(r.num()?)?;
            all.push((a, b));
        }
    }
    if all.len() != walks {
        return None;
    }
    let node = r.rising(joins)?;
    for (n, to) in node.into_iter().zip(r.steps(joins)?) {
        all.push((n, base.checked_add_signed(to)?));
    }
    let ours = |e: Links| -> Option<Links> {
        e.into_iter()
            .map(|(a, b)| Some((base.checked_add(a)?, base.checked_add(b)?)))
            .collect()
    };
    let drops = ours(r.links(drops)?)?;
    let [keep, cut] = [r.links(keep)?, r.links(cut)?];
    let [doubtful, unproved] = [r.links(doubtful)?, r.links(unproved)?];
    let leaps: Vec<Leap> = ours(r.links(leaps)?)?
        .into_iter()
        .map(|e| Some((e, r.words()?)))
        .collect::<Option<_>>()?;
    let end = base as usize + points.len();
    let known = |e: &(u32, u32), n: usize| (e.0 as usize) < n && (e.1 as usize) < n;
    let whole = r.0.is_empty()
        && all.iter().chain(&drops).all(|e| known(e, end))
        && leaps.iter().all(|(e, _)| known(e, end))
        && unproved.iter().all(|e| known(e, end))
        && [&keep, &cut, &doubtful]
            .into_iter()
            .flatten()
            .all(|e| known(e, base as usize));
    whole.then(|| Table {
        cells: Cells::new(&cells),
        points,
        walks: all,
        drops,
        keep: keep.into_iter().collect(),
        cut: cut.into_iter().collect(),
        doubtful,
        unproved,
        leaps,
    })
}

impl Graph {
    /// Put the map's network in: `walks` and `steps` hold the surveyed links
    /// to add so far. Returns what else there is to add, or gives the walks
    /// back when no table fits this graph; then nothing has changed.
    pub(super) fn world_routes(
        &mut self,
        blocked: &mut HashSet<(u32, u32)>,
        steps: &mut Links,
        walks: Links,
    ) -> Result<NewLinks, Links> {
        let table = data(self.map).and_then(|d| read(d, self.ground_digest, self.node_count()));
        match table {
            Some(t) => Ok(self.put_in(t, blocked, steps, walks)),
            None => Err(walks),
        }
    }

    fn put_in(
        &mut self,
        t: Table,
        blocked: &mut HashSet<(u32, u32)>,
        steps: &mut Links,
        mut walks: Links,
    ) -> NewLinks {
        // Surveyed points at the end may have no links listed yet.
        self.ways.grow(self.pos.len());
        let inner: Vec<bool> = self.pos.iter().map(|&p| t.cells.inner(p)).collect();
        let stays = |(a, b): (u32, u32)| {
            !(inner[a as usize] || inner[b as usize]) || t.keep.contains(&(a, b))
        };
        // Most of a cell's links go: take them out in one pass, not by name.
        let mut to = Vec::with_capacity(self.edge_count());
        let mut first = Vec::with_capacity(inner.len() + t.points.len() + 1);
        first.push(0);
        for a in 0..inner.len() as u32 {
            to.extend(self.edges(a).filter(|&b| stays((a, b))));
            first.push(to.len() as u32);
        }
        first.resize(inner.len() + t.points.len() + 1, to.len() as u32);
        steps.retain(|&e| stays(e) && !t.cut.contains(&e));
        walks.retain(|&(a, b)| {
            stays((a, b)) && !t.cut.contains(&(a, b)) && !t.cut.contains(&(b, a))
        });
        blocked.extend(&t.cut);
        let mut gone = inner;
        for &(a, b) in &t.keep {
            gone[a as usize] = false;
            gone[b as usize] = false;
        }
        // A ledge only a moving lift reaches has no links of its own.
        for (i, g) in gone.iter_mut().enumerate() {
            *g &= !super::step_off::is_ledge(self.map, self.pos[i]);
        }
        self.note_file_points();
        Arc::make_mut(&mut self.pos).extend_from_slice(&t.points);
        self.ways = Ways::new(first, to);
        // Nodes that gave way stay drawn, but no place snaps there.
        self.index = Arc::new(NodeIndex::without(&self.pos, |i| {
            gone.get(i).copied().unwrap_or(false)
        }));
        self.falls.from.resize(self.pos.len().div_ceil(64), 0);
        steps.extend(&t.drops);
        steps.extend(t.leaps.iter().map(|(e, _)| e));
        // The table's list is the long one: the few others go behind it.
        let mut all = t.walks;
        all.reserve_exact(walks.len());
        all.extend(walks);
        NewLinks {
            walks: all,
            jumps: Vec::new(),
            leaps: t.leaps,
            doubtful: t.doubtful,
            unproved: t.unproved,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::LEAP_COST_M;
    use super::*;

    /// The tables as they ship, each with the file it was made for.
    fn shipped() -> impl Iterator<Item = (&'static [u8], [u8; 32], usize)> {
        [MapName::Overworld, MapName::Underground]
            .map(|map| {
                let d = data(map).unwrap();
                let nodes = u32::from_le_bytes(d[40..44].try_into().unwrap());
                (d, d[8..40].try_into().unwrap(), nodes as usize)
            })
            .into_iter()
    }

    #[test]
    fn the_table_reads_back_and_its_links_are_sound() {
        let mut deep = 0;
        for (d, digest, nodes) in shipped() {
            let t = read(d, Some(digest), nodes).unwrap();
            assert!(t.points.len() > 1000 && t.walks.len() > t.points.len());
            let at = |n: u32| (n as usize).checked_sub(nodes).map(|i| t.points[i]);
            for &(a, b) in &t.walks {
                assert_ne!(a, b);
                // A join starts at a plan 35 node; the mod reads 15 m as a fall.
                if let (Some(p), Some(q)) = (at(a), at(b)) {
                    assert!((p[2] - q[2]).abs() < 15.0, "{p:?} {q:?}");
                }
            }
            for &(a, b) in &t.drops {
                // Two hurt, both walked in the game: 17.8 m to the Church of
                // the Plague, 16.3 m onto the pipes over the Leyndell Catacombs.
                let (p, q) = (at(a).unwrap(), at(b).unwrap());
                let fall = p[2] - q[2];
                assert!(
                    fall > 0.0 && fall < crate::fall::KILLS_FROM_M,
                    "{p:?} {q:?}"
                );
                deep += usize::from(fall >= 16.0);
            }
            assert!(t.keep.is_disjoint(&t.cut));
        }
        assert_eq!(deep, 2);
    }

    #[test]
    fn a_table_for_another_network_or_a_broken_one_is_not_used() {
        for (d, digest, nodes) in shipped() {
            assert!(read(d, None, nodes).is_none());
            assert!(read(d, Some([0; 32]), nodes).is_none());
            assert!(read(d, Some(digest), nodes + 1).is_none());
            for old in [b"WMESH1\0\0", b"WMESH3\0\0"] {
                let t = [old, &d[8..]].concat();
                assert!(read(&t, Some(digest), nodes).is_none());
            }
            for n in [0, 7, 39, 43, 47, 51, 52, 53, 200, d.len() / 2, d.len() - 1] {
                assert!(read(&d[..n], Some(digest), nodes).is_none(), "{n} bytes");
            }
            for at in [41, 45, 49, 52, 60, 90, d.len() / 2, d.len() - 3] {
                let mut bad = d.to_vec();
                bad[at] ^= 16;
                assert!(read(&bad, Some(digest), nodes).is_none(), "byte {at}");
            }
        }
    }

    /// Numbers as the table has them; signed ones come doubled.
    fn packed(numbers: &[u32]) -> Vec<u8> {
        let mut out = Vec::new();
        for &v in numbers {
            let mut v = v;
            while v > 127 {
                out.push(v as u8 | 128);
                v >>= 7;
            }
            out.push(v as u8);
        }
        out
    }

    #[test]
    fn a_table_with_every_kind_of_link_reads_back() {
        // One cell, three points in a row, two walks, a join, and one each
        // of the other links; four nodes come before ours.
        let mut body = packed(&[
            1, 3, 2, 1, 1, 1, 1, 1, 2, 1, // counts
            4, 6, // the cell
            20, 10, 9, 0, 0, 0, 40, 79, 0, // points: x, y, height
            1, 1, 0, 1, 1, // walks
            3, 4, // join
            0, 4, 0, 2, 1, 4, 2, 1, // drop, kept, cut, doubtful
            1, 3, 2, 2, // unproved: one of plan 35, one of ours
            2, 3, 5, // running jump, its words' length
        ]);
        body.extend("Läuf".as_bytes());
        let t = numbers_of(&body, 4).unwrap();
        assert!(t.cells.has([2, 3]) && !t.cells.has([3, 2]));
        assert_eq!(
            t.points,
            [[2.1, 0.1, 1.0], [3.1, 0.1, -1.0], [2.1, 0.1, -1.0]]
        );
        assert_eq!(t.walks, [(4, 5), (5, 6), (3, 6)]);
        assert_eq!(t.drops, [(4, 6)]);
        assert_eq!(t.keep, HashSet::from([(0, 1)]));
        assert_eq!(t.cut, HashSet::from([(1, 3)]));
        assert_eq!(
            (t.doubtful, t.unproved),
            (vec![(2, 1)], vec![(1, 2), (4, 5)])
        );
        assert_eq!(t.leaps, [((6, 4), "Läuf".to_string())]);

        let mut file = [&b"WMESH4\0\0"[..], &[7; 32], &4u32.to_le_bytes()].concat();
        file.extend((body.len() as u32).to_le_bytes());
        let rest = miniz_oxide::deflate::compress_to_vec(&body, 9);
        file.extend(check(&file, &rest));
        file.extend(rest);
        assert_eq!(read(&file, Some([7; 32]), 4).unwrap().leaps, t.leaps);

        // A step to a point the table does not have is refused.
        let far = body.len() - 11;
        assert_eq!(body[far..far + 3], [3, 2, 2]);
        let mut wrong = body.clone();
        wrong[far] = 7;
        assert!(numbers_of(&wrong, 4).is_none());

        // The check comes first; without it any bytes must still end.
        for n in 0..body.len() {
            assert!(numbers_of(&body[..n], 4).is_none(), "{n} bytes");
        }
        for at in 10..body.len() {
            for bit in 0..8 {
                let mut bad = body.clone();
                bad[at] ^= 1 << bit;
                let _ = numbers_of(&bad, 4);
            }
        }
        let huge = packed(&[0, 0, u32::MAX, u32::MAX, 0, 0, 0, 0, 0, 0]);
        assert!(numbers_of(&huge, 4).is_none());
    }

    #[test]
    fn a_running_jump_is_drawn_and_worded_as_the_pilot_has_it() {
        let mut b = super::super::GraphBuilder::default();
        b.add_node([20.0, 30.0, 12.0]);
        b.add_node([24.0, 30.0, 0.0]);
        b.add_edge(0, 1);
        let mut g = b.finish(MapName::Dlc);
        let words = "Take a running jump.".to_string();
        let t = Table {
            cells: Cells::new(&[[0, 0]]),
            points: vec![[20.1, 30.1, 12.0], [24.1, 30.1, 0.0]],
            walks: Vec::new(),
            drops: Vec::new(),
            keep: HashSet::new(),
            cut: HashSet::new(),
            doubtful: Vec::new(),
            unproved: Vec::new(),
            leaps: vec![((2, 3), words.clone())],
        };
        let (mut blocked, mut steps) = (HashSet::new(), Vec::new());
        let new = g.put_in(t, &mut blocked, &mut steps, Vec::new());
        assert_eq!((steps.as_slice(), new.leaps.len()), (&[(2, 3)][..], 1));
        g.add_survey(&blocked, &steps, &new.walks);
        for (e, words) in new.leaps {
            g.walked_leap(e, words);
        }
        assert!(g.edges(2) == [3] && g.edges(3).is_empty() && g.edges(0).is_empty());
        assert_eq!(
            g.falls.ledges.get(&(2, 3)),
            Some(&super::super::NoteKind::Jump)
        );
        let way = &g.falls.ways[&(2, 3)];
        assert_eq!((way.via.as_str(), way.depth_m), (words.as_str(), 12.0));
        assert!(!g.falls.pending.contains(&(2, 3)) && g.falls.cost(2, 3) < LEAP_COST_M);
    }

    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn every_jump_of_the_stock_tables_is_announced_at_its_edge() {
        use super::super::NoteKind;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for map in [MapName::Overworld, MapName::Dlc, MapName::Underground] {
            let Some(t) = in_use(map) else { continue };
            let g = graphs.get(map, &|_| {}).unwrap();
            for ((a, b), words) in &t.leaps {
                let (from, to) = (g.position(*a), g.position(*b));
                // Its square may be the calculated network's by now.
                if g.exact_points() > 0 && !g.edges(*a).contains(b) {
                    continue;
                }
                assert!(g.edges(*a).contains(b), "{from:?} -> {to:?} is no way");
                let notes = g.notes_on(&[*a, *b]);
                let note = (notes.iter().find(|n| n.kind == NoteKind::Jump))
                    .unwrap_or_else(|| panic!("{from:?} -> {to:?} says nothing"));
                assert_eq!((note.at, note.text.as_ref()), (from, Some(words)));
                assert_eq!(note.miss_kills(), words.contains("deadly"), "{words}");
                // The page reads the note as JSON: the mark stays inside.
                let page = serde_json::to_string(note).unwrap();
                assert!(!page.contains("deadly"), "{page}");
                // Back over it only where the table has a jump of its own.
                let own = t.leaps.iter().any(|(e, _)| *e == (*b, *a));
                assert!(own || !g.edges(*b).contains(a), "{to:?} -> {from:?}");
                println!("{map:?} {from:?} -> {to:?}: {words}");
            }
        }
        // The deepest drop of the tables, 17.8 m down to the Church of the
        // Plague, says what health it costs (38 % in the game). The calculated
        // network jumps down in two parts that hurt nobody.
        let g = graphs.get(MapName::Overworld, &|_| {}).unwrap();
        let down = [5795.0, 6445.1, 210.6];
        let way = g.find(
            [5794.5, 6439.5, 229.6],
            true,
            [down[0], down[1]],
            Some(down[2]),
        );
        let way = way.unwrap();
        let hurts: Vec<_> = way.notes.iter().filter(|n| n.hp_pct > 0).collect();
        if g.exact_points() > 0 && hurts.is_empty() {
            let jumps = way.notes.iter().filter(|n| n.kind == NoteKind::Jump);
            assert!(!way.ends_short && jumps.count() >= 2, "{:?}", way.notes);
            return;
        }
        assert_eq!(hurts.len(), 1, "{:?}", way.notes);
        assert_eq!((hurts[0].kind, hurts[0].hp_pct), (NoteKind::Drop, 39));
    }

    #[test]
    fn a_doubtful_drop_costs_and_reads_like_an_unproved_one_today() {
        // Two ways down 4 m, each alone in its cell of the old network: one
        // is in today's list of hard steps, one in the table's.
        let build = || {
            let mut b = super::super::GraphBuilder::default();
            for x in [20.0, 40.0] {
                b.add_node([x, 30.0, 4.0]);
                b.add_node([x + 2.0, 30.0, 0.0]);
            }
            b.add_edge(0, 1);
            b.add_edge(2, 3);
            b.finish(MapName::Dlc)
        };
        let table = |doubtful: Links| Table {
            cells: Cells::new(&[[0, 0]]),
            points: vec![[60.1, 60.1, 0.0], [62.1, 60.1, 0.0]],
            walks: vec![(4, 5)],
            drops: Vec::new(),
            keep: HashSet::from([(0, 1), (2, 3), (0, 3)]),
            cut: HashSet::new(),
            doubtful,
            unproved: Vec::new(),
            leaps: Vec::new(),
        };
        let made = |today: &[(u32, u32, f32)], doubtful: Links| {
            let mut g = build();
            g.set_leaps(today);
            let (mut blocked, mut steps) = (HashSet::new(), Vec::new());
            // A drop the survey brings: no link of the graph before.
            steps.push((0, 3));
            let new = g.put_in(table(doubtful), &mut blocked, &mut steps, Vec::new());
            g.add_survey(&blocked, &steps, &new.walks);
            g.doubt(&new.doubtful, &new.unproved);
            g
        };
        let plain = made(&[], Vec::new());
        assert_eq!(plain.falls.cost(0, 1), 0.0);
        let g = made(&[(0, 1, LEAP_COST_M)], vec![(2, 3)]);
        assert_eq!(g.falls.cost(0, 1), LEAP_COST_M);
        assert_eq!(g.falls.cost(2, 3), LEAP_COST_M);
        let way = |a: u32, b: u32| {
            let q = g.position(b);
            g.find(g.position(a), true, [q[0], q[1]], Some(q[2]))
                .unwrap()
        };
        let (today, new) = (way(0, 1), way(2, 3));
        assert_eq!((today.nodes(), new.nodes()), (&[0, 1][..], &[2, 3][..]));
        assert_eq!((today.cost_m, today.length_m), (new.cost_m, new.length_m));
        assert!(new.cost_m > LEAP_COST_M && !new.no_way_in);
        assert_eq!(
            (today.notes.len(), today.no_way_in),
            (new.notes.len(), new.no_way_in)
        );
        let words = |a, b| {
            g.descent_action(a, b)
                .map(|a| (a.cost_m, a.phases[0].instruction.clone()))
        };
        assert_eq!(words(0, 1), words(2, 3));
        // The searches for the nearest grace price it the same way.
        assert_eq!(g.reach_cost(2, 3), Some(LEAP_COST_M));
        // So does one of the survey's own drops, which joins the graph last.
        let word = |g: &Graph, b| {
            g.descent_action(0, b)
                .map(|a| a.phases[0].instruction.clone())
        };
        assert_ne!(word(&plain, 3), word(&plain, 1));
        let g = made(&[], vec![(0, 1), (0, 3)]);
        assert_eq!(g.falls.cost(0, 3), LEAP_COST_M);
        assert_eq!(word(&g, 3), word(&g, 1));
        // And a drop of the old network that its survey marked as good.
        let mut g = build();
        g.set_leaps(&[(0, 1, LEAP_COST_M)]);
        g.falls.ledges.insert((2, 3), crate::paths::NoteKind::Drop);
        g.doubt(&[(2, 3)], &[]);
        assert_eq!(g.falls.cost(2, 3), LEAP_COST_M);
        let said = |a, b| {
            g.descent_action(a, b)
                .map(|a| a.phases[0].instruction.clone())
        };
        assert_eq!(said(0, 1), said(2, 3));
        // A hard stop stays one, and the small old price goes up.
        let g = made(
            &[(0, 1, super::super::OBSTRUCTION_COST_M), (2, 3, 100.0)],
            vec![(0, 1), (2, 3)],
        );
        assert!(g.falls.obstructed(0, 1));
        assert_eq!(g.falls.cost(2, 3), LEAP_COST_M);
    }

    #[test]
    fn an_unproved_step_costs_as_much_and_never_reads_like_a_drop() {
        use super::super::{NoteKind, UNPROVED};
        // Level, up 2 m and down 1 m, each in a row of its own; the survey
        // calls the last one a drop.
        let mut b = super::super::GraphBuilder::default();
        let rows = [(20.0, 0.0), (30.0, 2.0), (40.0, -1.0)];
        for (x, h) in rows {
            let a = b.add_node([x, 30.0, 5.0]);
            b.add_node([x, 34.0, 5.0 + h]);
            b.add_node([x, 38.0, 5.0 + h]);
            if h >= 0.0 {
                b.add_two_way(a, a + 1);
            }
            b.add_two_way(a + 1, a + 2);
        }
        let mut g = b.finish(MapName::Dlc);
        let steps_in = [(0, 1), (3, 4), (6, 7)];
        let t = Table {
            cells: Cells::new(&[[0, 0]]),
            points: vec![[60.1, 60.1, 0.0], [62.1, 60.1, 0.0]],
            walks: vec![(9, 10)],
            drops: Vec::new(),
            keep: (0..9).flat_map(|a| (0..9).map(move |b| (a, b))).collect(),
            cut: HashSet::new(),
            doubtful: Vec::new(),
            unproved: steps_in.to_vec(),
            leaps: Vec::new(),
        };
        let (mut blocked, mut steps) = (HashSet::new(), vec![(6, 7)]);
        let new = g.put_in(t, &mut blocked, &mut steps, Vec::new());
        g.add_survey(&blocked, &steps, &new.walks);
        assert_eq!(g.falls.ledges.get(&(6, 7)), Some(&NoteKind::Drop));
        g.doubt(&new.doubtful, &new.unproved);
        for (a, b) in steps_in {
            assert_eq!(g.falls.cost(a, b), LEAP_COST_M);
            assert_eq!(g.reach_cost(a, b), Some(LEAP_COST_M));
            assert!(g.descent_action(a, b).is_none() && g.falls.ledges.is_empty());
            let q = g.position(b + 1);
            let way = g
                .find(g.position(a), true, [q[0], q[1]], Some(q[2]))
                .unwrap();
            assert!(way.cost_m > LEAP_COST_M && !way.no_way_in && !way.ends_short);
            let [note] = way.notes.as_slice() else {
                panic!("{:?}", way.notes)
            };
            assert_eq!((note.kind, note.at), (NoteKind::Unproved, g.position(a)));
            assert_eq!(note.text.as_deref(), Some(UNPROVED));
            assert!(way.points.contains(&note.at));
            // The other way is priced and worded only if the table says so.
            assert_eq!(g.falls.cost(b, a), 0.0);
            assert!(g.notes_on(&[b, a]).is_empty());
        }
    }

    #[test]
    fn a_table_with_walks_only_is_put_in_whole() {
        // Four nodes of the old network in one cell, two links; the new one
        // has two points and a walk, and nothing cut or dropped.
        let mut b = super::super::GraphBuilder::default();
        for x in [20.0, 25.0, 30.0, 35.0] {
            b.add_node([x, 30.0, 0.0]);
        }
        b.add_two_way(0, 1);
        b.add_two_way(2, 3);
        let mut g = b.finish(MapName::Dlc);
        let t = Table {
            cells: Cells::new(&[[0, 0]]),
            points: vec![[22.1, 30.1, 0.0], [28.1, 30.1, 0.0]],
            walks: vec![(4, 5)],
            drops: Vec::new(),
            keep: HashSet::new(),
            cut: HashSet::new(),
            doubtful: Vec::new(),
            unproved: Vec::new(),
            leaps: Vec::new(),
        };
        let (mut blocked, mut steps) = (HashSet::new(), Vec::new());
        let walks = g.put_in(t, &mut blocked, &mut steps, Vec::new()).walks;
        assert!(blocked.is_empty() && steps.is_empty());
        g.add_survey(&blocked, &steps, &walks);
        assert_eq!(g.edge_count(), 2);
        assert!(g.edges(4) == [5] && g.edges(5) == [4] && g.edges(0).is_empty());
        assert_eq!(g.comp[4], g.comp[5]);
        assert_eq!(g.comp[1], 1);
    }

    #[test]
    fn plan_35_gives_way_only_well_inside_the_cells() {
        // The Caria box: 8 x 8 cells.
        let cells: Vec<[i32; 2]> = (26..34)
            .flat_map(|x| (54..62).map(move |y| [x, y]))
            .collect();
        let c = Cells::new(&cells);
        for (p, want) in [
            ([1674.0, 3466.0, 0.0], true),
            ([1673.9, 3700.0, 0.0], false),
            ([2166.0, 3958.0, 0.0], true),
            ([2166.1, 3700.0, 0.0], false),
            ([1900.0, 3700.0, 0.0], true),
            ([-50.0, 3700.0, 0.0], false),
        ] {
            assert_eq!(c.inner(p), want, "{p:?}");
        }
        assert!(!Cells::default().inner([0.0; 3]));
    }
}
