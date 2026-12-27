//! Small dungeons in the walking-path graphs: caves, catacombs, tunnels,
//! hero's graves, the sewers, and the Realm of Shadow's gaols, forges and
//! small catacombs.
//!
//! No map draws them, but their frames are true places in the world (the
//! game's conversion rows put a cave under the hill its mouth is in), so
//! each one is a block of its map's graph like a legacy dungeon
//! ([`crate::pathgraph::plan`]), with its nodes' range in the manifest.
//!
//! Their navmeshes differ from the land's in one way: a dungeon's block is
//! made of many small meshes whose borders do not lie on each other. The
//! rooms end half a metre short of each other (the walking margin of both
//! sides), a ledge ends above the floor it drops to, and the mouth ends a
//! few metres short of the land. So beside seams, overlaps and passages
//! the builder looks at **gaps**: two border edges of a dungeon (or one of
//! a dungeon and one of the land) that come within reach of each other.
//! A gap joins two pieces of the graph that nothing else joins:
//!
//! - a **step**: at most [`STEP_ACROSS_M`] across and [`STEP_HEIGHT_M`] in
//!   height, walked both ways;
//! - a **doorway**: where a fog wall, a door or a dungeon's mouth stands
//!   (a passage within [`DOOR_NEAR_M`]), up to [`DOOR_ACROSS_M`] across and
//!   [`DOOR_HEIGHT_M`] in height, both ways;
//! - a **drop**: at most [`DROP_ACROSS_M`] across and [`DROP_HEIGHT_M`]
//!   down, one way (never climbed);
//! - a **long drop** (stage 50d): onto ground that nothing else leads
//!   to, from the nearest ledge above it, up to [`LONG_DROP_HEIGHT_M`]
//!   down and [`long_drop_across`] out, one way (a fall the character
//!   survives, off a ledge it runs off);
//! - a **mouth**: a dungeon that nothing joins to the ground outside is
//!   joined at the land's border nearest its own, up to
//!   [`MOUTH_ACROSS_M`] across and [`MOUTH_HEIGHT_M`] in height (a cave's
//!   mouth slopes down from the land's last face to the cave's first).
//!
//! Only pieces that are not joined yet are joined, at their nearest gap:
//! a wall between two rooms that a corridor already joins is never
//! crossed.

use std::collections::{HashMap, HashSet};

use codex_core::coords::{BlockId, DUNGEON_AREAS};
use codex_core::paths::GraphBuilder;

/// A step between two meshes: how far apart their borders may be, and
/// how much higher one may lie (metres).
pub const STEP_ACROSS_M: f32 = 2.0;
pub const STEP_HEIGHT_M: f32 = 1.2;
/// At a doorway (a fog wall, a door, the mouth of a cave).
pub const DOOR_ACROSS_M: f32 = 6.0;
pub const DOOR_HEIGHT_M: f32 = 2.5;
/// How near a gap a passage must stand to make it a doorway (metres,
/// horizontal; and in height).
pub const DOOR_NEAR_M: f32 = 5.0;
const DOOR_NEAR_HEIGHT_M: f32 = 3.5;
/// A drop off a ledge: how far out the floor below may begin, and how
/// far down it may lie (a fall the game lets a character walk away from).
pub const DROP_ACROSS_M: f32 = 2.2;
pub const DROP_HEIGHT_M: f32 = 12.0;
/// A long drop's depth at most: a metre short of a deadly fall
/// (`codex_core::fall`, stage 61: measured, falls kill from 20 m and hurt
/// from 16 m). Those deeper than [`codex_core::fall::HURTS_FROM_M`] are
/// kept as drops that hurt ([`Gaps::falls`]).
pub const LONG_DROP_HEIGHT_M: f32 = codex_core::fall::KILLS_FROM_M - 1.0;
/// How far out a long drop may land at most (the doorways' reach: no
/// wider search).
pub const LONG_DROP_ACROSS_M: f32 = DOOR_ACROSS_M;

/// How far out a drop this deep may land: a character running off a
/// ledge goes farther the longer it falls (2.2 m, and half a metre more
/// per metre of fall, at most [`LONG_DROP_ACROSS_M`]).
pub fn long_drop_across(depth: f32) -> f32 {
    (DROP_ACROSS_M + 0.5 * depth).min(LONG_DROP_ACROSS_M)
}
/// The mouth of a dungeon nothing else joins to the land.
pub const MOUTH_ACROSS_M: f32 = 12.0;
pub const MOUTH_HEIGHT_M: f32 = 3.0;
/// A piece of the graph with this many nodes outside the dungeons is the
/// land (not a rock's top or a ledge beside a mouth).
#[cfg(not(test))]
const LAND_NODES: u32 = 500;
#[cfg(test)]
const LAND_NODES: u32 = 3;

/// How far apart two border edges are looked at: inside a dungeon (the
/// widest doorway), and between a dungeon and the land (a mouth).
const REACH_M: f32 = DOOR_ACROSS_M;
const REACH_OUT_M: f32 = MOUTH_ACROSS_M;
const CELL_M: f32 = 8.0;
const TILE_M: f32 = 64.0;

/// Whether a block is a small dungeon.
pub fn is_small(block: BlockId) -> bool {
    DUNGEON_AREAS.contains(&block.area())
}

/// A border edge of a dungeon's mesh, in global metres.
#[derive(Clone, Copy)]
struct Edge {
    a: [f32; 3],
    b: [f32; 3],
    node: u32,
}

/// Two border edges within reach of each other: their nodes, how far
/// apart they are, and how much higher `to` lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub from: u32,
    pub to: u32,
    pub across: f32,
    pub dh: f32,
    /// Its middle, in global metres.
    pub at: [f32; 3],
}

/// What the gaps joined.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Joined {
    pub steps: usize,
    pub doorways: usize,
    pub drops: usize,
    pub long_drops: usize,
    pub mouths: usize,
}

/// The dungeons' border edges while a map's graph is built, and the gaps
/// found at them.
#[derive(Default)]
pub struct Gaps {
    cells: HashMap<(i32, i32), Vec<u32>>,
    tiles: HashSet<(i32, i32)>,
    edges: Vec<Edge>,
    /// The nearest gap of each pair of nodes.
    found: HashMap<(u32, u32), Gap>,
    /// The dungeons' nodes: first and one past the last, per block.
    ranges: Vec<[u32; 2]>,
    /// The other blocks' a conversion row places (stage 50b).
    legacy: Vec<[u32; 2]>,
    /// Kept between lookups (no allocation per edge).
    near: Vec<u32>,
    /// The doorways (fog walls, doors, mouths; global metres), and the
    /// cells within reach of one: only there are gaps wider than a step
    /// kept inside a dungeon.
    doorways: Vec<[f32; 3]>,
    door_cells: HashSet<(i32, i32)>,
    /// The drops [`Gaps::join`] made that hurt (stage 61): top and bottom
    /// node, depth, where (global metres), and whether a long drop.
    pub falls: Vec<(u32, u32, f32, [f32; 3], bool)>,
}

fn cell(v: f32, size: f32) -> i32 {
    (v / size).floor() as i32
}

/// The nearest points of two segments seen from above (x, z), as
/// fractions along each.
fn nearest(p: &Edge, q: &Edge) -> (f32, f32) {
    let (d1x, d1z) = (p.b[0] - p.a[0], p.b[2] - p.a[2]);
    let (d2x, d2z) = (q.b[0] - q.a[0], q.b[2] - q.a[2]);
    let (rx, rz) = (p.a[0] - q.a[0], p.a[2] - q.a[2]);
    let a = d1x * d1x + d1z * d1z;
    let e = d2x * d2x + d2z * d2z;
    let f = d2x * rx + d2z * rz;
    const EPS: f32 = 1e-9;
    if a <= EPS && e <= EPS {
        return (0.0, 0.0);
    }
    if a <= EPS {
        return (0.0, (f / e).clamp(0.0, 1.0));
    }
    let c = d1x * rx + d1z * rz;
    if e <= EPS {
        return ((-c / a).clamp(0.0, 1.0), 0.0);
    }
    let b = d1x * d2x + d1z * d2z;
    let denom = a * e - b * b;
    let mut s = if denom > EPS {
        ((b * f - c * e) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = (b * s + f) / e;
    if t < 0.0 {
        t = 0.0;
        s = (-c / a).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((b - c) / a).clamp(0.0, 1.0);
    }
    (s, t)
}

fn along(e: &Edge, t: f32) -> [f32; 3] {
    [
        e.a[0] + (e.b[0] - e.a[0]) * t,
        e.a[1] + (e.b[1] - e.a[1]) * t,
        e.a[2] + (e.b[2] - e.a[2]) * t,
    ]
}

impl Gaps {
    /// The doorways of the map (global metres). Give them before the
    /// blocks: the wide gaps at them are only kept from then on.
    pub fn add_doorways(&mut self, doorways: impl Iterator<Item = [f32; 3]>) {
        let r = DOOR_NEAR_M + DOOR_ACROSS_M;
        for d in doorways {
            for x in cell(d[0] - r, CELL_M)..=cell(d[0] + r, CELL_M) {
                for z in cell(d[2] - r, CELL_M)..=cell(d[2] + r, CELL_M) {
                    self.door_cells.insert((x, z));
                }
            }
            self.doorways.push(d);
        }
    }

    /// Whether a node is a dungeon's.
    pub fn is_inside(&self, node: u32) -> bool {
        self.ranges.iter().any(|r| node >= r[0] && node < r[1])
    }

    /// Whether a node is a block's a conversion row places (a small or a
    /// legacy dungeon, the underground): built of rooms, ledges and
    /// shafts, where a small piece of ground is no furniture's top.
    pub fn is_placed(&self, node: u32) -> bool {
        self.is_inside(node) || self.legacy.iter().any(|r| node >= r[0] && node < r[1])
    }

    /// The cells an edge crosses, widened by `reach` metres.
    fn cells_of(e: &Edge, reach: f32) -> impl Iterator<Item = (i32, i32)> {
        let (x0, x1) = (
            cell(e.a[0].min(e.b[0]) - reach, CELL_M),
            cell(e.a[0].max(e.b[0]) + reach, CELL_M),
        );
        let (z0, z1) = (
            cell(e.a[2].min(e.b[2]) - reach, CELL_M),
            cell(e.a[2].max(e.b[2]) + reach, CELL_M),
        );
        (x0..=x1).flat_map(move |x| (z0..=z1).map(move |z| (x, z)))
    }

    /// The gaps between `e` and the dungeons' edges kept so far, up to
    /// `reach` metres across.
    fn look(&mut self, e: &Edge, reach: f32) {
        // The edges kept lie in the cells they cross: those within
        // reach of `e` are in the cells around it.
        let mut near = std::mem::take(&mut self.near);
        near.clear();
        for c in Self::cells_of(e, reach) {
            near.extend(self.cells.get(&c).into_iter().flatten());
        }
        near.sort_unstable();
        near.dedup();
        for &i in &near {
            self.look_at(e, i, reach);
        }
        self.near = near;
    }

    fn look_at(&mut self, e: &Edge, i: u32, reach: f32) {
        let o = self.edges[i as usize];
        if o.node == e.node {
            return;
        }
        let (s, t) = nearest(e, &o);
        let (p, q) = (along(e, s), along(&o, t));
        let across = (p[0] - q[0]).hypot(p[2] - q[2]);
        let dh = q[1] - p[1];
        if across > reach || dh.abs() > LONG_DROP_HEIGHT_M {
            return;
        }
        // Wider than a step or a drop inside a dungeon: only a doorway
        // or a long drop makes something of it.
        let long = dh.abs() > STEP_HEIGHT_M && across <= long_drop_across(dh.abs());
        if across > DROP_ACROSS_M
            && reach <= REACH_M
            && !long
            && !self
                .door_cells
                .contains(&(cell(p[0], CELL_M), cell(p[2], CELL_M)))
        {
            return;
        }
        let key = (e.node.min(o.node), e.node.max(o.node));
        let gap = Gap {
            from: e.node,
            to: o.node,
            across,
            dh,
            at: [
                (p[0] + q[0]) / 2.0,
                (p[1] + q[1]) / 2.0,
                (p[2] + q[2]) / 2.0,
            ],
        };
        let cost = |g: &Gap| g.across + g.dh.abs();
        let slot = self.found.entry(key).or_insert(gap);
        if cost(&gap) < cost(slot) {
            *slot = gap;
        }
    }

    /// A small dungeon's block: its nodes (first, one past the last) and
    /// its meshes' border edges (both ends in global metres, and the
    /// node). The gaps among them and to the dungeons before are found;
    /// the edges are kept for the blocks added after it.
    pub fn add_dungeon(&mut self, nodes: [u32; 2], edges: &[([f32; 3], [f32; 3], u32)]) {
        self.ranges.push(nodes);
        self.add_edges(edges);
    }

    /// Another block a conversion row places (a legacy dungeon, the
    /// underground's areas, stage 50b): its meshes' steps, doorways and
    /// drops are found like a small dungeon's, but it is no dungeon (no
    /// mouth is looked for).
    pub fn add_legacy(&mut self, nodes: [u32; 2], edges: &[([f32; 3], [f32; 3], u32)]) {
        self.legacy.push(nodes);
        self.add_edges(edges);
    }

    /// The land's edges in an open world's castle (stage 50e): looked at
    /// like a legacy block's, on the land's tiles (no node range: the
    /// tile holds the land around the castle too).
    pub fn add_open(&mut self, edges: &[([f32; 3], [f32; 3], u32)]) {
        self.add_edges(edges);
    }

    fn add_edges(&mut self, edges: &[([f32; 3], [f32; 3], u32)]) {
        for &(a, b, node) in edges {
            let e = Edge { a, b, node };
            self.look(&e, REACH_M);
            let i = self.edges.len() as u32;
            for c in Self::cells_of(&e, 0.0) {
                self.cells.entry(c).or_default().push(i);
            }
            // The tiles within reach of it, for the land's edges.
            for x in cell(a[0].min(b[0]) - REACH_OUT_M, TILE_M)
                ..=cell(a[0].max(b[0]) + REACH_OUT_M, TILE_M)
            {
                for z in cell(a[2].min(b[2]) - REACH_OUT_M, TILE_M)
                    ..=cell(a[2].max(b[2]) + REACH_OUT_M, TILE_M)
                {
                    self.tiles.insert((x, z));
                }
            }
            self.edges.push(e);
        }
    }

    /// A border edge of a block added after the dungeons (the land, a
    /// legacy dungeon): the gaps between it and the dungeons' edges.
    pub fn meet(&mut self, a: [f32; 3], b: [f32; 3], node: u32) {
        if self.edges.is_empty() {
            return;
        }
        // Only where a dungeon's edge is within reach of this tile (the
        // land's edges are short: one end tells).
        if self
            .tiles
            .contains(&(cell(a[0], TILE_M), cell(a[2], TILE_M)))
            || self
                .tiles
                .contains(&(cell(b[0], TILE_M), cell(b[2], TILE_M)))
        {
            self.look(&Edge { a, b, node }, REACH_OUT_M);
        }
    }

    /// The gaps found, nearest first.
    pub fn gaps(&self) -> Vec<Gap> {
        let mut all: Vec<Gap> = self.found.values().copied().collect();
        all.sort_by(|a, b| {
            (a.across + a.dh.abs())
                .total_cmp(&(b.across + b.dh.abs()))
                .then((a.from, a.to).cmp(&(b.from, b.to)))
        });
        all
    }

    /// Joins the pieces of the graph at the gaps: steps and doorways
    /// first, both ways, then one drop from each piece down to each other
    /// piece.
    pub fn join(&mut self, g: &mut GraphBuilder) -> Joined {
        self.join_with(g, |_| true)
    }

    /// A lift's shaft can have several ledges, close enough in plan
    /// for the gap heuristic to invent a staircase down its walls.
    pub(crate) fn join_with(
        &mut self,
        g: &mut GraphBuilder,
        allow_drop: impl Fn(&Gap) -> bool,
    ) -> Joined {
        let mut out = Joined::default();
        if self.found.is_empty() {
            return out;
        }
        let n = g.node_count();
        let mut parent: Vec<u32> = (0..n as u32).collect();
        fn find(p: &mut [u32], mut a: u32) -> u32 {
            while p[a as usize] != a {
                p[a as usize] = p[p[a as usize] as usize];
                a = p[a as usize];
            }
            a
        }
        // Pieces walked both ways too: ground that only a one-way drop
        // joins to the rest still gets its steps (the way back up).
        let mut both: Vec<u32> = (0..n as u32).collect();
        let edges: HashSet<(u32, u32)> = g.edges().iter().copied().collect();
        for &(a, b) in g.edges() {
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            if ra != rb {
                parent[ra.max(rb) as usize] = ra.min(rb);
            }
            if edges.contains(&(b, a)) {
                let (ra, rb) = (find(&mut both, a), find(&mut both, b));
                if ra != rb {
                    both[ra.max(rb) as usize] = ra.min(rb);
                }
            }
        }
        let mut doors: HashMap<(i32, i32), Vec<[f32; 3]>> = HashMap::new();
        for d in &self.doorways {
            doors
                .entry((cell(d[0], CELL_M), cell(d[2], CELL_M)))
                .or_default()
                .push(*d);
        }
        let at_door = |at: &[f32; 3]| {
            let (cx, cz) = (cell(at[0], CELL_M), cell(at[2], CELL_M));
            (cx - 1..=cx + 1).any(|x| {
                (cz - 1..=cz + 1).any(|z| {
                    doors.get(&(x, z)).into_iter().flatten().any(|d| {
                        (d[0] - at[0]).hypot(d[2] - at[2]) <= DOOR_NEAR_M
                            && (d[1] - at[1]).abs() <= DOOR_NEAR_HEIGHT_M
                    })
                })
            })
        };
        let gaps = self.gaps();
        let mut links: Vec<(u32, u32, bool)> = Vec::new();
        for gap in &gaps {
            let step = gap.across <= STEP_ACROSS_M && gap.dh.abs() <= STEP_HEIGHT_M;
            let door = !step
                && gap.across <= DOOR_ACROSS_M
                && gap.dh.abs() <= DOOR_HEIGHT_M
                && at_door(&gap.at);
            if !step && !door {
                continue;
            }
            let (ra, rb) = (find(&mut both, gap.from), find(&mut both, gap.to));
            if ra == rb {
                continue;
            }
            both[ra.max(rb) as usize] = ra.min(rb);
            let (ra, rb) = (find(&mut parent, gap.from), find(&mut parent, gap.to));
            parent[ra.max(rb) as usize] = ra.min(rb);
            links.push((gap.from, gap.to, true));
            if step {
                out.steps += 1;
            } else {
                out.doorways += 1;
            }
        }
        // Mouths: a dungeon none of whose pieces holds much ground
        // outside the dungeons, at the nearest border of the largest
        // such ground within reach (a rock's top beside the mouth is
        // not the land).
        let mut outside = vec![0u32; n];
        for i in 0..n as u32 {
            if !self.is_inside(i) {
                let r = find(&mut parent, i);
                outside[r as usize] += 1;
            }
        }
        for range in self.ranges.clone() {
            let within = |i: u32| i >= range[0] && i < range[1];
            if (range[0]..range[1]).any(|i| outside[find(&mut parent, i) as usize] >= LAND_NODES) {
                continue;
            }
            let mut best: Option<(u32, f32, Gap)> = None;
            for gap in &gaps {
                if gap.across > MOUTH_ACROSS_M
                    || gap.dh.abs() > MOUTH_HEIGHT_M
                    || within(gap.from) == within(gap.to)
                {
                    continue;
                }
                let out_end = if within(gap.from) { gap.to } else { gap.from };
                if self.is_inside(out_end) {
                    continue;
                }
                let land = outside[find(&mut parent, out_end) as usize].min(LAND_NODES);
                let cost = gap.across + 3.0 * gap.dh.abs();
                if best.is_none_or(|(l, c, _)| land > l || (land == l && cost < c)) {
                    best = Some((land, cost, *gap));
                }
            }
            if let Some((_, _, gap)) = best {
                let (ra, rb) = (find(&mut parent, gap.from), find(&mut parent, gap.to));
                if ra != rb {
                    let root = ra.min(rb);
                    let sum = outside[ra as usize] + outside[rb as usize];
                    parent[ra.max(rb) as usize] = root;
                    outside[root as usize] = sum;
                    let (ra, rb) = (find(&mut both, gap.from), find(&mut both, gap.to));
                    both[ra.max(rb) as usize] = ra.min(rb);
                    links.push((gap.from, gap.to, true));
                    out.mouths += 1;
                }
            }
        }
        // Drops, between the pieces (walked both ways) as the steps left
        // them: one down from a piece to another (the nearest), and no
        // more.
        let mut dropped: HashSet<(u32, u32)> = HashSet::new();
        // Reserve the chosen pair and destination even when the
        // shaft vetoes it. A second, wider gap is no better evidence.
        let mut fed: HashSet<u32> = HashSet::new();
        // A field shaft can overlap a placed legacy dungeon or a
        // tunnel. Never suppress a drop in either of those meshes.
        let permitted = |this: &Self, gap: &Gap| {
            allow_drop(gap) || this.is_placed(gap.from) || this.is_placed(gap.to)
        };
        for gap in &gaps {
            if gap.across > DROP_ACROSS_M
                || gap.dh.abs() <= STEP_HEIGHT_M
                || gap.dh.abs() > DROP_HEIGHT_M
            {
                continue;
            }
            let (top, bottom) = if gap.dh < 0.0 {
                (gap.from, gap.to)
            } else {
                (gap.to, gap.from)
            };
            let (rt, rb) = (find(&mut both, top), find(&mut both, bottom));
            if rt != rb && dropped.insert((rt, rb)) {
                fed.insert(rb);
                if !permitted(self, gap) {
                    continue;
                }
                links.push((top, bottom, false));
                out.drops += 1;
                if codex_core::fall::classify(gap.dh.abs()) != codex_core::fall::Fall::Safe {
                    self.falls.push((top, bottom, gap.dh.abs(), gap.at, false));
                }
            }
        }
        // Long drops: onto ground (walked both ways) that nothing else
        // leads to, after all the above; the nearest one into each.
        for &(a, b) in g.edges() {
            let (ra, rb) = (find(&mut both, a), find(&mut both, b));
            if ra != rb {
                fed.insert(rb);
            }
        }
        for &(a, b, two_way) in &links {
            let (ra, rb) = (find(&mut both, a), find(&mut both, b));
            if ra != rb {
                fed.insert(rb);
                if two_way {
                    fed.insert(ra);
                }
            }
        }
        for gap in &gaps {
            let depth = gap.dh.abs();
            if depth <= STEP_HEIGHT_M || gap.across > long_drop_across(depth) {
                continue;
            }
            let (top, bottom) = if gap.dh < 0.0 {
                (gap.from, gap.to)
            } else {
                (gap.to, gap.from)
            };
            let (rt, rb) = (find(&mut both, top), find(&mut both, bottom));
            if rt != rb && fed.insert(rb) && permitted(self, gap) {
                links.push((top, bottom, false));
                out.long_drops += 1;
                if codex_core::fall::classify(depth) != codex_core::fall::Fall::Safe {
                    self.falls.push((top, bottom, depth, gap.at, true));
                }
            }
        }
        for (a, b, two_way) in links {
            g.add_edge(a, b);
            if two_way {
                g.add_edge(b, a);
            }
        }
        self.found.clear();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edge(x0: f32, z0: f32, x1: f32, z1: f32, y: f32, node: u32) -> ([f32; 3], [f32; 3], u32) {
        ([x0, y, z0], [x1, y, z1], node)
    }

    /// Nodes in a row, joined in the groups given.
    fn graph(groups: &[&[u32]]) -> GraphBuilder {
        let mut g = GraphBuilder::default();
        let n = groups.iter().flat_map(|g| g.iter()).max().unwrap() + 1;
        for i in 0..n {
            g.add_node([i as f32 * 10.0, 0.0, 0.0]);
        }
        for group in groups {
            for w in group.windows(2) {
                g.add_two_way(w[0], w[1]);
            }
        }
        g
    }

    #[test]
    fn the_nearest_points_of_two_edges() {
        let p = Edge {
            a: [0.0, 0.0, 0.0],
            b: [10.0, 0.0, 0.0],
            node: 0,
        };
        let q = Edge {
            a: [4.0, 3.0, 2.0],
            b: [4.0, 3.0, 9.0],
            node: 1,
        };
        let (s, t) = nearest(&p, &q);
        assert!((s - 0.4).abs() < 1e-5 && t == 0.0);
        // Parallel and beside each other.
        let q = Edge {
            a: [12.0, 0.0, 1.0],
            b: [20.0, 0.0, 1.0],
            node: 1,
        };
        let (s, t) = nearest(&p, &q);
        assert_eq!(along(&p, s), [10.0, 0.0, 0.0]);
        assert_eq!(along(&q, t), [12.0, 0.0, 1.0]);
    }

    #[test]
    fn a_step_joins_two_rooms_both_ways_and_a_wide_gap_does_not() {
        let mut gaps = Gaps::default();
        gaps.add_dungeon(
            [0, 3],
            &[
                // Two rooms a metre apart, the second half a metre up.
                edge(0.0, 0.0, 0.0, 4.0, 10.0, 0),
                edge(1.0, 0.0, 1.0, 4.0, 10.5, 1),
                // A third 4 m from the second: too wide without a door.
                edge(5.0, 0.0, 5.0, 4.0, 10.5, 2),
            ],
        );
        let mut g = graph(&[&[0], &[1], &[2]]);
        let joined = gaps.join(&mut g);
        assert_eq!(
            joined,
            Joined {
                steps: 1,
                ..Default::default()
            }
        );
        let mut e = g.edges().to_vec();
        e.sort_unstable();
        assert_eq!(e, vec![(0, 1), (1, 0)]);
    }

    #[test]
    fn a_step_joins_ground_a_drop_already_leads_down_to() {
        let mut gaps = Gaps::default();
        gaps.add_dungeon(
            [0, 2],
            &[
                // A landing a metre up from the floor, a metre across.
                edge(0.0, 0.0, 0.0, 4.0, 11.0, 0),
                edge(1.0, 0.0, 1.0, 4.0, 10.0, 1),
            ],
        );
        // The navmesh's own jump down from the landing: one way only.
        let mut g = graph(&[&[0], &[1]]);
        g.add_edge(0, 1);
        let joined = gaps.join(&mut g);
        assert_eq!(joined.steps, 1);
        // The way back up the step.
        assert!(g.edges().contains(&(1, 0)));
    }

    #[test]
    fn a_doorway_reaches_farther() {
        let rooms = [
            edge(0.0, 0.0, 0.0, 4.0, 10.0, 0),
            edge(5.0, 0.0, 5.0, 4.0, 11.5, 1),
        ];
        // A door on another floor is none.
        let mut gaps = Gaps::default();
        gaps.add_doorways([[2.5, 30.0, 2.0]].into_iter());
        gaps.add_dungeon([0, 2], &rooms);
        let mut other = graph(&[&[0], &[1]]);
        assert_eq!(gaps.join(&mut other), Joined::default());
        let mut gaps = Gaps::default();
        gaps.add_doorways([[3.0, 11.0, 2.0]].into_iter());
        gaps.add_dungeon([0, 2], &rooms);
        let mut g = graph(&[&[0], &[1]]);
        let joined = gaps.join(&mut g);
        assert_eq!(joined.doorways, 1);
        assert_eq!(g.edges().len(), 2);
    }

    #[test]
    fn a_shaft_cannot_move_a_drop_to_the_next_gap_or_another_mesh() {
        let edges = [
            edge(0., 0., 0., 4., 20., 0),
            edge(0., 10., 0., 14., 20., 1),
            edge(1., 0., 1., 4., 15., 2),
            edge(0.8, 10., 0.8, 14., 15., 3),
        ];
        for placed in [false, true] {
            let mut gaps = Gaps::default();
            if placed {
                gaps.add_legacy([0, 4], &edges);
            } else {
                gaps.add_open(&edges);
            }
            let mut g = graph(&[&[0, 1], &[2, 3]]);
            let joined = gaps.join_with(&mut g, |gap| gap.across > 0.9);
            assert_eq!(joined.drops, usize::from(placed));
            assert_eq!(joined.long_drops, 0);
            assert_eq!(g.edges().contains(&(1, 3)), placed);
            assert!(!g.edges().contains(&(0, 2)));
        }
    }

    #[test]
    fn a_drop_is_one_way_down_and_one_per_pair_of_pieces() {
        let mut gaps = Gaps::default();
        gaps.add_dungeon(
            [0, 4],
            &[
                // A ledge (nodes 0 and 1, joined) 5 m over a floor (2, 3).
                edge(0.0, 0.0, 0.0, 4.0, 20.0, 0),
                edge(0.0, 10.0, 0.0, 14.0, 20.0, 1),
                edge(1.0, 0.0, 1.0, 4.0, 15.0, 2),
                edge(0.8, 10.0, 0.8, 14.0, 15.0, 3),
                // A floor 15 m under another: no drop (a long drop, if
                // nothing led there; the ledge's top leads to it here).
                edge(30.0, 0.0, 30.0, 4.0, 20.0, 4),
                edge(31.0, 0.0, 31.0, 4.0, 5.0, 5),
            ],
        );
        let mut g = graph(&[&[0, 1], &[2, 3], &[4], &[5]]);
        g.add_edge(0, 5);
        let before = g.edges().len();
        let joined = gaps.join(&mut g);
        assert_eq!(
            joined,
            Joined {
                drops: 1,
                ..Default::default()
            }
        );
        // The nearer of the two gaps, from the ledge down.
        assert_eq!(g.edges().len(), before + 1);
        assert!(g.edges().contains(&(1, 3)));
    }

    #[test]
    fn a_long_drop_leads_onto_ground_nothing_else_leads_to() {
        let pieces = |deep: f32, out: f32| {
            let mut gaps = Gaps::default();
            gaps.add_dungeon(
                [0, 2],
                &[
                    // A ledge, and a floor `deep` under it, `out` out.
                    edge(0.0, 0.0, 0.0, 4.0, 30.0, 0),
                    edge(out, 0.0, out, 4.0, 30.0 - deep, 1),
                ],
            );
            let mut g = graph(&[&[0], &[1]]);
            let joined = gaps.join(&mut g);
            (joined, g.edges().to_vec())
        };
        // 15 m down, 4 m out: one way down.
        let (joined, e) = pieces(15.0, 4.0);
        assert_eq!(
            joined,
            Joined {
                long_drops: 1,
                ..Default::default()
            }
        );
        assert_eq!(e, vec![(0, 1)]);
        // Deeper than a fall the character survives: nothing.
        assert_eq!(pieces(19.0, 1.0).0, Joined::default());
        // Farther out than a fall that deep carries it: nothing (3 m
        // down reaches 3.7 m out).
        assert_eq!(pieces(3.0, 4.5).0, Joined::default());
        assert_eq!(pieces(3.0, 3.5).0.long_drops, 1);
        // Ground something already leads to keeps to that.
        let mut gaps = Gaps::default();
        gaps.add_dungeon(
            [0, 3],
            &[
                edge(0.0, 0.0, 0.0, 4.0, 30.0, 0),
                edge(1.0, 0.0, 1.0, 4.0, 15.0, 1),
                edge(20.0, 0.0, 20.0, 4.0, 15.0, 2),
            ],
        );
        let mut g = graph(&[&[0], &[1], &[2]]);
        g.add_edge(2, 1);
        g.add_edge(1, 2);
        g.add_edge(0, 2);
        assert_eq!(gaps.join(&mut g), Joined::default());
    }

    #[test]
    fn pieces_already_joined_are_left_alone() {
        let mut gaps = Gaps::default();
        gaps.add_dungeon(
            [0, 2],
            &[
                edge(0.0, 0.0, 0.0, 4.0, 10.0, 0),
                edge(1.0, 0.0, 1.0, 4.0, 10.0, 1),
            ],
        );
        // A corridor joins the two rooms: the wall between is not crossed.
        let mut g = graph(&[&[0, 1]]);
        let before = g.edges().len();
        assert_eq!(gaps.join(&mut g), Joined::default());
        assert_eq!(g.edges().len(), before);
    }

    #[test]
    fn the_land_meets_a_dungeon_at_its_mouth() {
        let mut gaps = Gaps::default();
        gaps.add_doorways([[1.5, 10.0, 2.0]].into_iter());
        gaps.add_dungeon([0, 1], &[edge(0.0, 0.0, 0.0, 4.0, 10.0, 0)]);
        assert!(gaps.is_inside(0) && !gaps.is_inside(1));
        // The land's edge 3 m off: joined where the mouth's mark stands.
        gaps.meet([3.0, 10.4, 0.0], [3.0, 10.4, 4.0], 1);
        // An edge far away is not looked at.
        gaps.meet([900.0, 10.0, 0.0], [900.0, 10.0, 4.0], 2);
        assert_eq!(gaps.gaps().len(), 1);
        let mut g = graph(&[&[0], &[1], &[2]]);
        let joined = gaps.join(&mut g);
        assert_eq!(joined.doorways, 1);
        assert!(g.edges().contains(&(0, 1)) && g.edges().contains(&(1, 0)));
    }

    #[test]
    fn a_dungeon_nothing_joins_to_the_land_is_joined_at_its_mouth() {
        let build = |land_joined: bool| {
            let mut gaps = Gaps::default();
            // Two dungeons; a rock's top lies 9 m from the first, the
            // land 11 m; the second is 30 m from any land.
            gaps.add_dungeon([0, 1], &[edge(0.0, 0.0, 0.0, 4.0, 10.0, 0)]);
            gaps.add_dungeon([1, 2], &[edge(200.0, 0.0, 200.0, 4.0, 10.0, 1)]);
            gaps.meet([9.0, 10.0, 0.0], [9.0, 10.0, 4.0], 2);
            gaps.meet([-11.0, 10.0, 0.0], [-11.0, 10.0, 4.0], 3);
            gaps.meet([230.0, 10.0, 0.0], [230.0, 10.0, 4.0], 3);
            // Node 3 is land (three nodes in the tests), node 2 a rock.
            let mut g = if land_joined {
                graph(&[&[0, 3, 4, 5], &[1], &[2]])
            } else {
                graph(&[&[0], &[1], &[2], &[3, 4, 5]])
            };
            let before = g.edges().len();
            let joined = gaps.join(&mut g);
            (joined, g.edges()[before..].to_vec())
        };
        let (joined, new) = build(false);
        assert_eq!(
            joined,
            Joined {
                mouths: 1,
                ..Default::default()
            }
        );
        // One join, both ways, to the land: not to the rock nearer by.
        assert_eq!(new.len(), 2);
        assert!(new.contains(&(0, 3)) || new.contains(&(3, 0)));
        // Joined to the land already: no mouth is made.
        assert_eq!(build(true).0, Joined::default());
    }
}
