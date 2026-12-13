//! Walking paths: a coarse graph over the game's navmeshes per map, and
//! A* over it.
//!
//! The graph is built on first start from the player's own game files
//! (`codex_map::pathgraph`): every navmesh face is put in a cell of a few
//! metres, the faces of one cell that touch form a node, and nodes are
//! joined where their faces touch, where the navmesh has a user edge (a
//! slope, ledge or drop; one-way ones in their own direction) and where
//! two meshes meet (block borders, pieces of a legacy dungeon). A node
//! sits on the centre of one of its faces, so it is on walkable ground.
//!
//! Positions are on the map's image (level 0 pixels, one per metre, x
//! east, y south) with the height in metres, so paths draw on the page
//! as they are.
//!
//! The file format ([`Graph::to_bytes`]) is small: positions in quarter
//! metres and edge targets, both as variable-length differences.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::coords::MapName;
use crate::ways::{Blocked, GateTable, WorldState};

/// A point on a map: pixel x, pixel y, height in metres.
pub type Point = [f32; 3];

const MAGIC: &[u8; 4] = b"TAPG";
/// Bumped when the file layout changes. 2 (stage 57): the gates follow
/// the edges ([`GateTable`] as JSON, its length first); files of version
/// 1 are still read (no gates).
pub const FILE_VERSION: u32 = 2;
/// Positions are stored in quarter metres.
const QUANT: f32 = 4.0;
/// Edge of the cells of the nearest-node index, in metres.
const INDEX_CELL: f32 = 32.0;

/// How far from the player a node may be to start a path (metres,
/// horizontal).
pub const START_RADIUS_M: f32 = 40.0;
/// How far from the waypoint the path may end (metres, horizontal); the
/// rest is a straight line.
pub const GOAL_RADIUS_M: f32 = 80.0;
/// Ground this near the waypoint counts as reaching it (metres, one cell
/// of the graph). A path ending farther off ends short of it: the last
/// hop is no way to walk, and nothing draws it as one.
pub const END_HOP_M: f32 = 8.0;
/// How much farther than the nearest ground the path's piece of the
/// graph may end from the waypoint (metres).
const GOAL_DETOUR_M: f32 = 10.0;
/// Height counts this much more than horizontal distance when picking the
/// node under the player (bridges, floors of a castle).
const HEIGHT_WEIGHT: f32 = 3.0;
/// The player's start nodes tried, in different pieces of the graph.
const START_TRIES: usize = 3;
/// With the player's height known, how far above or below it a start
/// node may lie (metres): ground farther off is no floor of the place
/// the player stands in (stage 50b: a path from the academy's church
/// started on Rennala's arena, 900 m under it, when the church's floor
/// led nowhere). Nearer floors stay a fallback start, as for a chamber
/// no way leaves 80 m under the land (stage 53's best order).
pub const START_HEIGHT_M: f32 = 100.0;

/// A graph being built: nodes and directed edges.
#[derive(Default)]
pub struct GraphBuilder {
    pos: Vec<Point>,
    edges: Vec<(u32, u32)>,
    gates: GateTable,
}

impl GraphBuilder {
    pub fn add_node(&mut self, p: Point) -> u32 {
        self.pos.push(p);
        (self.pos.len() - 1) as u32
    }

    pub fn node_count(&self) -> usize {
        self.pos.len()
    }

    /// The nodes' positions so far.
    pub fn positions(&self) -> &[Point] {
        &self.pos
    }

    /// The edges so far (from, to), in no order.
    pub fn edges(&self) -> &[(u32, u32)] {
        &self.edges
    }

    /// A one-way edge; self loops are dropped.
    pub fn add_edge(&mut self, from: u32, to: u32) {
        if from != to {
            self.edges.push((from, to));
        }
    }

    pub fn add_two_way(&mut self, a: u32, b: u32) {
        self.add_edge(a, b);
        self.add_edge(b, a);
    }

    /// The gates of the graph being built (stage 57).
    pub fn set_gates(&mut self, gates: GateTable) {
        self.gates = gates;
    }

    pub fn finish(mut self, map: MapName) -> Graph {
        self.edges.sort_unstable();
        self.edges.dedup();
        let n = self.pos.len();
        let mut first = vec![0u32; n + 1];
        for &(a, _) in &self.edges {
            first[a as usize + 1] += 1;
        }
        for i in 0..n {
            first[i + 1] += first[i];
        }
        let to = self.edges.iter().map(|&(_, b)| b).collect();
        let mut g = Graph::new(map, self.pos, first, to);
        g.gates = Arc::new(self.gates);
        g
    }
}

/// One map's path graph, ready for searches.
pub struct Graph {
    pub map: MapName,
    /// Shared with the graph as the world state leaves it
    /// ([`Graph::with_state`]).
    pos: Arc<Vec<Point>>,
    /// Edges of node `i`: `to[first[i]..first[i + 1]]`.
    first: Vec<u32>,
    to: Vec<u32>,
    /// Piece of the graph each node is in (edges taken both ways).
    comp: Vec<u32>,
    index: Arc<NodeIndex>,
    /// The ways the world state opens and closes (stage 57).
    gates: Arc<GateTable>,
    /// Nodes left out in the world state this graph was made for (a city
    /// in its other state): first and one past the last, in order.
    off: Vec<[u32; 2]>,
    /// The nodes of the small dungeons (caves, catacombs: under the
    /// land, drawn on no map), as ranges: first and one past the last,
    /// in order. A start or a waypoint without a height never takes
    /// one: a click on a hill means the hill, not the cave under it.
    inside: Vec<[u32; 2]>,
    /// The same dungeons by name, with their entrances (stage 50), when
    /// known ([`Graph::set_dungeons`]).
    dungeons: Vec<InsideDungeon>,
    /// The drops that hurt, ladders and lifts (stage 61,
    /// [`Graph::set_falls`], [`Graph::set_climbs`]).
    falls: Falls,
}

/// The edges of a graph that are drops which hurt (stage 61): each costs
/// a path [`crate::fall::penalty_m`] more than its length, and a path
/// taking one names it ([`Found::notes`]).
#[derive(Clone, Debug, Default)]
struct Falls {
    /// The fall of each such edge (metres).
    depth: HashMap<(u32, u32), f32>,
    /// The ladders and lifts: each edge (both ways), what it is.
    climb: HashMap<(u32, u32), NoteKind>,
    /// Bit per node: an edge out of it is such a drop or climb.
    from: Vec<u64>,
}

impl Falls {
    fn new(n: usize, edges: &[(u32, u32, f32)]) -> Falls {
        let mut f = Falls {
            depth: HashMap::with_capacity(edges.len()),
            climb: HashMap::new(),
            from: if edges.is_empty() {
                Vec::new()
            } else {
                vec![0; n.div_ceil(64)]
            },
        };
        for &(a, b, d) in edges {
            if (a as usize) < n && (b as usize) < n {
                f.depth.insert((a, b), d);
                f.from[a as usize / 64] |= 1 << (a % 64);
            }
        }
        f
    }

    fn marked(&self, a: u32) -> bool {
        self.from
            .get(a as usize / 64)
            .is_some_and(|bits| bits & (1 << (a % 64)) != 0)
    }

    fn depth(&self, a: u32, b: u32) -> Option<f32> {
        if !self.marked(a) {
            return None;
        }
        self.depth.get(&(a, b)).copied()
    }

    fn climb(&self, a: u32, b: u32) -> Option<NoteKind> {
        if !self.marked(a) {
            return None;
        }
        self.climb.get(&(a, b)).copied()
    }

    fn add_climbs(&mut self, n: usize, edges: &[(u32, u32, NoteKind)]) {
        if self.from.is_empty() && !edges.is_empty() {
            self.from = vec![0; n.div_ceil(64)];
        }
        for &(a, b, k) in edges {
            for (a, b) in [(a, b), (b, a)] {
                self.climb.insert((a, b), k);
                self.from[a as usize / 64] |= 1 << (a % 64);
            }
        }
    }

    /// What taking the edge costs on top of its length (metres).
    fn cost(&self, a: u32, b: u32) -> f32 {
        self.depth(a, b).map_or(0.0, crate::fall::penalty_m)
    }
}

/// What a [`WayNote`] marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    /// A drop that hurts.
    Drop,
    /// A ladder to climb.
    Ladder,
    /// A lift to ride.
    Lift,
}

/// A place on a path the guide names (stage 61): a drop that hurts, or
/// a ladder or lift (straight up or down, not a walk). Where it starts
/// (pixel x, y and height), how far down it goes (metres; up is
/// negative), and for a drop about how much health it takes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct WayNote {
    pub kind: NoteKind,
    pub at: Point,
    pub down_m: f32,
    #[serde(skip_serializing_if = "is_zero")]
    pub hp_pct: u8,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

/// A small dungeon in a graph: its id (`m32_07`), its nodes (first and
/// one past the last) and its entrance, when known: its mark on the map
/// (pixel x, y and height), where the floor plans start too; and its
/// name.
#[derive(Clone, Debug, PartialEq)]
pub struct InsideDungeon {
    pub id: String,
    pub range: [u32; 2],
    pub entrance: Option<Point>,
    /// Its name, when known.
    pub name: Option<String>,
}

/// Nearest-node lookup: nodes by cell of [`INDEX_CELL`] metres.
struct NodeIndex {
    min: [i32; 2],
    cols: usize,
    rows: usize,
    start: Vec<u32>,
    nodes: Vec<u32>,
}

impl NodeIndex {
    fn cell_of(p: &Point) -> [i32; 2] {
        [
            (p[0] / INDEX_CELL).floor() as i32,
            (p[1] / INDEX_CELL).floor() as i32,
        ]
    }

    fn new(pos: &[Point]) -> NodeIndex {
        let cells: Vec<[i32; 2]> = pos.iter().map(Self::cell_of).collect();
        let min = [
            cells.iter().map(|c| c[0]).min().unwrap_or(0),
            cells.iter().map(|c| c[1]).min().unwrap_or(0),
        ];
        let max = [
            cells.iter().map(|c| c[0]).max().unwrap_or(0),
            cells.iter().map(|c| c[1]).max().unwrap_or(0),
        ];
        let cols = (max[0] - min[0] + 1) as usize;
        let rows = (max[1] - min[1] + 1) as usize;
        let slot = |c: &[i32; 2]| (c[1] - min[1]) as usize * cols + (c[0] - min[0]) as usize;
        let mut start = vec![0u32; cols * rows + 1];
        for c in &cells {
            start[slot(c) + 1] += 1;
        }
        for i in 0..cols * rows {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut nodes = vec![0u32; pos.len()];
        for (i, c) in cells.iter().enumerate() {
            let s = slot(c);
            nodes[fill[s] as usize] = i as u32;
            fill[s] += 1;
        }
        NodeIndex {
            min,
            cols,
            rows,
            start,
            nodes,
        }
    }

    /// Nodes in the cells within `r` metres of `(x, y)`.
    fn near(&self, x: f32, y: f32, r: f32) -> impl Iterator<Item = u32> + '_ {
        let lo = Self::cell_of(&[x - r, y - r, 0.0]);
        let hi = Self::cell_of(&[x + r, y + r, 0.0]);
        let c0 = (lo[0] - self.min[0]).max(0);
        let c1 = (hi[0] - self.min[0]).min(self.cols as i32 - 1);
        let r0 = (lo[1] - self.min[1]).max(0);
        let r1 = (hi[1] - self.min[1]).min(self.rows as i32 - 1);
        (r0..=r1).flat_map(move |row| {
            (c0..=c1).flat_map(move |col| {
                let s = row as usize * self.cols + col as usize;
                self.nodes[self.start[s] as usize..self.start[s + 1] as usize]
                    .iter()
                    .copied()
            })
        })
    }
}

/// Why no path was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPath {
    /// No walkable ground known near the player.
    StartOffMesh,
    /// The waypoint is not reachable on foot from where the player is
    /// (another island, a lift, a cave).
    Unreachable,
}

impl NoPath {
    pub fn as_str(self) -> &'static str {
        match self {
            NoPath::StartOffMesh => "start_off_mesh",
            NoPath::Unreachable => "unreachable",
        }
    }
}

/// A path found.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// From the player to the waypoint, smoothed.
    pub points: Vec<Point>,
    /// Along the points, in metres (height included).
    pub length_m: f32,
    /// Graph nodes expanded (for the log).
    pub expanded: usize,
    /// A path that starts in a small dungeon and leaves it: the index in
    /// `points` of the point where it reaches the land (the first node
    /// past the mouth, or the point nearest it after smoothing).
    pub out: Option<usize>,
    /// The drops that hurt, ladders and lifts along it, in order (stage
    /// 61).
    pub notes: Vec<WayNote>,
    /// The walking path ends more than [`END_HOP_M`] short of the goal:
    /// the last point is the goal itself, straight across ground no
    /// walking path covers.
    pub ends_short: bool,
}

/// A point a one-to-many search goes to ([`Graph::distances_from`]):
/// pixel x, y and its height when it has one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    pub at: [f32; 2],
    pub h: Option<f32>,
}

/// How far a walk to a [`Goal`] is (metres), and the height of the
/// ground it ends on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub m: f32,
    pub end_h: f32,
}

/// A search's costs per node, kept from one search to the next on a graph
/// (only the nodes touched are cleared: a map's graph has a million).
#[derive(Default)]
pub struct Scratch {
    best: Vec<f32>,
    touched: Vec<u32>,
}

impl Scratch {
    fn reset(&mut self, n: usize) {
        if self.best.len() != n {
            self.best = vec![f32::INFINITY; n];
            self.touched.clear();
        }
        for &t in &self.touched {
            self.best[t as usize] = f32::INFINITY;
        }
        self.touched.clear();
    }

    fn get(&self, node: u32) -> f32 {
        self.best[node as usize]
    }

    fn set(&mut self, node: u32, v: f32) {
        if self.best[node as usize].is_infinite() {
            self.touched.push(node);
        }
        self.best[node as usize] = v;
    }
}

/// Non-negative floats order like their bits.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Open {
    f: u32,
    node: u32,
}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.cmp(&self.f).then(other.node.cmp(&self.node))
    }
}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn dist3(a: &Point, b: &Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Distance from `p` to the segment `a`–`b` (metres, height counted).
fn point_to_segment(p: &Point, a: &Point, b: &Point) -> f32 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / len2)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist3(p, &[a[0] + t * d[0], a[1] + t * d[1], a[2] + t * d[2]])
}

fn dist2(a: &Point, b: &Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Length of a polyline, height included.
pub fn length(points: &[Point]) -> f32 {
    points.windows(2).map(|w| dist3(&w[0], &w[1])).sum()
}

impl Graph {
    fn new(map: MapName, pos: Vec<Point>, first: Vec<u32>, to: Vec<u32>) -> Graph {
        let index = Arc::new(NodeIndex::new(&pos));
        Graph::with_parts(map, Arc::new(pos), index, first, to)
    }

    fn with_parts(
        map: MapName,
        pos: Arc<Vec<Point>>,
        index: Arc<NodeIndex>,
        first: Vec<u32>,
        to: Vec<u32>,
    ) -> Graph {
        let n = pos.len();
        // Pieces: union of both directions.
        let mut parent: Vec<u32> = (0..n as u32).collect();
        fn find(p: &mut [u32], mut a: u32) -> u32 {
            while p[a as usize] != a {
                p[a as usize] = p[p[a as usize] as usize];
                a = p[a as usize];
            }
            a
        }
        for a in 0..n {
            for &b in &to[first[a] as usize..first[a + 1] as usize] {
                let (ra, rb) = (find(&mut parent, a as u32), find(&mut parent, b));
                if ra != rb {
                    parent[ra.max(rb) as usize] = ra.min(rb);
                }
            }
        }
        let comp = (0..n as u32).map(|a| find(&mut parent, a)).collect();
        Graph {
            map,
            pos,
            first,
            to,
            comp,
            index,
            gates: Arc::new(GateTable::default()),
            off: Vec::new(),
            inside: Vec::new(),
            dungeons: Vec::new(),
            falls: Falls::default(),
        }
    }

    /// The edges that are drops which hurt, with their fall in metres
    /// (stage 61; the build's `falls.json`). Edges the graph does not
    /// hold are ignored.
    pub fn set_falls(&mut self, edges: &[(u32, u32, f32)]) {
        let held: Vec<(u32, u32, f32)> = edges
            .iter()
            .copied()
            .filter(|&(a, b, _)| (a as usize) < self.pos.len() && self.edges(a).contains(&b))
            .collect();
        let climb = std::mem::take(&mut self.falls.climb);
        self.falls = Falls::new(self.pos.len(), &held);
        let climb: Vec<_> = climb.into_iter().map(|((a, b), k)| (a, b, k)).collect();
        self.falls.add_climbs(self.pos.len(), &climb);
    }

    /// The edges that are ladders or lifts (stage 61; the build's
    /// `climbs.json`), named on a path that takes them. Edges the graph
    /// does not hold are ignored.
    pub fn set_climbs(&mut self, edges: &[(u32, u32, NoteKind)]) {
        let held: Vec<_> = edges
            .iter()
            .copied()
            .filter(|&(a, b, _)| (a as usize) < self.pos.len() && self.edges(a).contains(&b))
            .collect();
        self.falls.climb.clear();
        self.falls.add_climbs(self.pos.len(), &held);
    }

    /// The hurting drops, ladders and lifts along a path of nodes.
    fn notes_on(&self, nodes: &[u32]) -> Vec<WayNote> {
        nodes
            .windows(2)
            .filter_map(|w| {
                let (a, b) = (self.pos[w[0] as usize], self.pos[w[1] as usize]);
                if let Some(d) = self.falls.depth(w[0], w[1]) {
                    return Some(WayNote {
                        kind: NoteKind::Drop,
                        at: a,
                        down_m: d,
                        hp_pct: crate::fall::hp_lost_pct(d),
                    });
                }
                let kind = self.falls.climb(w[0], w[1])?;
                Some(WayNote {
                    kind,
                    at: a,
                    down_m: a[2] - b[2],
                    hp_pct: 0,
                })
            })
            .collect()
    }

    /// Nodes in the index cells within `r` metres of `(x, y)`, but those
    /// the world state leaves out.
    fn near(&self, x: f32, y: f32, r: f32) -> impl Iterator<Item = u32> + '_ {
        self.index
            .near(x, y, r)
            .filter(move |&n| self.off.is_empty() || !self.is_off(n))
    }

    /// The ways the world state opens and closes.
    pub fn gates(&self) -> &GateTable {
        &self.gates
    }

    /// Whether a node is left out in the world state this graph was made
    /// for.
    pub fn is_off(&self, node: u32) -> bool {
        let i = self.off.partition_point(|r| r[1] <= node);
        self.off.get(i).is_some_and(|r| node >= r[0])
    }

    /// The graph as the player's world leaves it (stage 57): the edges
    /// through closed gates left out (a closed one-way door's kept from
    /// the side it opens from), and the nodes of a city's other state
    /// with all their edges. `None` when the state closes nothing (or is
    /// not known): the graph serves as it is.
    pub fn with_state(&self, state: &WorldState) -> Option<Graph> {
        if !state.known || self.gates.is_empty() {
            return None;
        }
        let t = &self.gates;
        let open: Vec<bool> = t.gates.iter().map(|g| g.open_in(state)).collect();
        let mut off: Vec<[u32; 2]> = t
            .nodes
            .iter()
            .filter(|(_, _, g)| !open[*g as usize])
            .map(|&(a, b, _)| [a, b])
            .collect();
        off.sort_unstable();
        let closed: HashMap<(u32, u32), u16> = t
            .edges
            .iter()
            .filter(|(_, _, g)| !open[*g as usize])
            .map(|&(a, b, g)| ((a, b), g))
            .collect();
        if off.is_empty() && closed.is_empty() {
            return None;
        }
        let is_off = |n: u32| {
            let i = off.partition_point(|r| r[1] <= n);
            off.get(i).is_some_and(|r| n >= r[0])
        };
        let n = self.pos.len();
        let mut first = Vec::with_capacity(n + 1);
        let mut to = Vec::with_capacity(self.to.len());
        first.push(0u32);
        for a in 0..n as u32 {
            if !is_off(a) {
                for &b in self.edges(a) {
                    if is_off(b) {
                        continue;
                    }
                    if let Some(&g) = closed.get(&(a, b)) {
                        let gate = &t.gates[g as usize];
                        if !gate.passable_closed(
                            state,
                            &self.pos[a as usize],
                            &self.pos[b as usize],
                        ) {
                            continue;
                        }
                    }
                    to.push(b);
                }
            }
            first.push(to.len() as u32);
        }
        let mut g = Graph::with_parts(self.map, self.pos.clone(), self.index.clone(), first, to);
        g.gates = self.gates.clone();
        g.off = off;
        g.inside = self.inside.clone();
        g.dungeons = self.dungeons.clone();
        // Same nodes: the drops that hurt and the climbs hold (stage 61).
        g.falls = self.falls.clone();
        Some(g)
    }

    /// The first gate closed in `state` that the walk along `points`
    /// passes (within a few metres of the door), for saying why a route's
    /// way is closed. A city's other state is told when the walk crosses
    /// its nodes.
    pub fn blocked_on(&self, points: &[Point], state: &WorldState) -> Option<Blocked> {
        if !state.known || self.gates.is_empty() {
            return None;
        }
        const NEAR_M: f32 = 6.0;
        let mut best: Option<(usize, &crate::ways::Gate)> = None;
        for g in &self.gates.gates {
            if g.kind.is_state() || g.open_in(state) {
                continue;
            }
            let hit = points.windows(2).position(|w| {
                let d = point_to_segment(&g.at, &w[0], &w[1]);
                d <= NEAR_M
            });
            if let Some(i) = hit {
                // Passed the way it lets the player through: not closed.
                let w = &points[i..(i + 2).min(points.len())];
                if w.len() == 2 && g.passable_closed(state, &w[0], &w[1]) {
                    continue;
                }
                if best.is_none_or(|(j, _)| i < j) {
                    best = Some((i, g));
                }
            }
        }
        best.map(|(_, g)| Blocked::of(g, self.map.as_str(), state))
    }

    /// Says which nodes are which small dungeon's, and where each one's
    /// entrance is; also marks them inside ([`Self::set_inside`]).
    pub fn set_dungeons(&mut self, mut dungeons: Vec<InsideDungeon>) {
        dungeons.retain(|d| d.range[0] < d.range[1]);
        dungeons.sort_unstable_by_key(|d| d.range);
        self.set_inside(dungeons.iter().map(|d| d.range).collect());
        self.dungeons = dungeons;
    }

    /// The small dungeon a node is in, when it is in a named one.
    pub fn dungeon_of(&self, node: u32) -> Option<&InsideDungeon> {
        let i = self.dungeons.partition_point(|d| d.range[1] <= node);
        self.dungeons.get(i).filter(|d| node >= d.range[0])
    }

    /// A small dungeon by its id (`m32_07`).
    pub fn dungeon(&self, id: &str) -> Option<&InsideDungeon> {
        self.dungeons.iter().find(|d| d.id == id)
    }

    /// The small dungeon a waypoint at `to` and height `h` lies in: the
    /// one whose ground at that height is the nearest (a waypoint on the
    /// land over a cave lies on the land).
    pub fn dungeon_at(&self, to: [f32; 2], h: f32) -> Option<&InsideDungeon> {
        let (_, n) = *self.goal_candidates(to, Some(h)).first()?;
        self.dungeon_of(n)
    }

    /// The small dungeon a player at `from` is in, as a search from there
    /// starts: none without the player's height (a start then never takes
    /// a dungeon's ground).
    pub fn dungeon_of_start(&self, from: &Point, have_height: bool) -> Option<&InsideDungeon> {
        let n = *self.start_candidates(from, have_height).first()?;
        self.dungeon_of(n)
    }

    /// Says which nodes are the small dungeons' (from the build's
    /// manifest): ranges of first and one past the last.
    pub fn set_inside(&mut self, mut ranges: Vec<[u32; 2]>) {
        ranges.retain(|r| r[0] < r[1]);
        ranges.sort_unstable();
        self.inside = ranges;
    }

    /// Whether a node is a small dungeon's.
    pub fn is_inside(&self, node: u32) -> bool {
        let i = self.inside.partition_point(|r| r[1] <= node);
        self.inside.get(i).is_some_and(|r| node >= r[0])
    }

    pub fn node_count(&self) -> usize {
        self.pos.len()
    }

    pub fn edge_count(&self) -> usize {
        self.to.len()
    }

    pub fn position(&self, node: u32) -> Point {
        self.pos[node as usize]
    }

    /// The node nearest `at` within `r` metres, counting a metre of
    /// height from `h` as three (the ground there, not a bridge over it or
    /// a cave under it).
    pub fn ground_near(&self, at: [f32; 2], h: f32, r: f32) -> Option<Point> {
        let p = [at[0], at[1], h];
        self.near(at[0], at[1], r)
            .map(|n| self.pos[n as usize])
            .filter(|q| dist2(q, &p) <= r)
            .min_by(|a, b| {
                let k = |q: &Point| dist2(q, &p) + HEIGHT_WEIGHT * (q[2] - h).abs();
                k(a).total_cmp(&k(b))
            })
    }

    /// The nodes an edge leads to from `node` (one way).
    pub fn edges(&self, node: u32) -> &[u32] {
        &self.to[self.first[node as usize] as usize..self.first[node as usize + 1] as usize]
    }

    /// Nodes near the player, best first: horizontal distance plus height
    /// difference (weighted), one per piece of the graph.
    fn start_candidates(&self, from: &Point, have_height: bool) -> Vec<u32> {
        let mut c: Vec<(f32, u32)> = self
            .near(from[0], from[1], START_RADIUS_M)
            .filter(|&n| have_height || !self.is_inside(n))
            .filter_map(|n| {
                let p = &self.pos[n as usize];
                let h = dist2(p, from);
                let near_h = !have_height || (p[2] - from[2]).abs() <= START_HEIGHT_M;
                (h <= START_RADIUS_M && near_h).then(|| {
                    let dy = if have_height {
                        (p[2] - from[2]).abs()
                    } else {
                        0.0
                    };
                    (h + HEIGHT_WEIGHT * dy, n)
                })
            })
            .collect();
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<u32> = Vec::new();
        for (_, n) in c {
            if out.len() == START_TRIES {
                break;
            }
            if !out
                .iter()
                .any(|&o| self.comp[o as usize] == self.comp[n as usize])
            {
                out.push(n);
            }
        }
        out
    }

    /// How far a node is from the waypoint `to` as the end of a path:
    /// its horizontal distance, and when the waypoint's height is known
    /// (`h`), its height difference counted [`HEIGHT_WEIGHT`] times: the
    /// floor at the waypoint's height wins over one above or below it.
    fn goal_score(&self, n: u32, to: [f32; 2], h: Option<f32>) -> f32 {
        let q = &self.pos[n as usize];
        dist2(q, &[to[0], to[1], 0.0]) + h.map_or(0.0, |h| HEIGHT_WEIGHT * (q[2] - h).abs())
    }

    /// The nodes that may end a path to `to`, the best of each piece of
    /// the graph, best first (score, node): those within
    /// [`GOAL_RADIUS_M`], by [`Self::goal_score`].
    fn goal_candidates(&self, to: [f32; 2], h: Option<f32>) -> Vec<(f32, u32)> {
        let p = [to[0], to[1], 0.0];
        let mut best: HashMap<u32, (f32, u32)> = HashMap::new();
        for n in self.near(to[0], to[1], GOAL_RADIUS_M) {
            if dist2(&self.pos[n as usize], &p) > GOAL_RADIUS_M
                || (h.is_none() && self.is_inside(n))
            {
                continue;
            }
            let score = self.goal_score(n, to, h);
            let e = best
                .entry(self.comp[n as usize])
                .or_insert((f32::INFINITY, n));
            if score < e.0 {
                *e = (score, n);
            }
        }
        let mut out: Vec<(f32, u32)> = best.into_values().collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out
    }

    /// The node of piece `comp` that ends the path to `to`: the nearest
    /// one, unless the piece only comes near the waypoint much farther
    /// away than other ground does (a wall or a cliff between: then
    /// none). With the waypoint's own height (`to_h`: a place, an item)
    /// nearest counts the height too, so the path ends on the waypoint's
    /// floor wherever the player stands. Without one, among the nodes
    /// about as near horizontally, the one nearest the player's height
    /// `h` (a waypoint on a bridge or under it).
    fn goal_in(&self, comp: u32, to: [f32; 2], to_h: Option<f32>, h: f32) -> Option<u32> {
        if to_h.is_some() {
            let all = self.goal_candidates(to, to_h);
            let any = all.first()?.0;
            return all
                .iter()
                .find(|(_, n)| self.comp[*n as usize] == comp)
                .filter(|(mine, _)| *mine <= any + GOAL_DETOUR_M)
                .map(|(_, n)| *n);
        }
        let p = [to[0], to[1], 0.0];
        let near: Vec<(f32, u32)> = self
            .near(to[0], to[1], GOAL_RADIUS_M)
            .filter(|&n| !self.is_inside(n))
            .map(|n| (dist2(&self.pos[n as usize], &p), n))
            .filter(|(d, _)| *d <= GOAL_RADIUS_M)
            .collect();
        let any = near.iter().map(|c| c.0).min_by(f32::total_cmp)?;
        let mine = near
            .iter()
            .filter(|(_, n)| self.comp[*n as usize] == comp)
            .map(|c| c.0)
            .min_by(f32::total_cmp)?;
        if mine > any + GOAL_DETOUR_M {
            return None;
        }
        near.iter()
            .filter(|(d, n)| self.comp[*n as usize] == comp && *d <= mine + 2.0)
            .min_by(|a, b| {
                let ha = (self.pos[a.1 as usize][2] - h).abs();
                let hb = (self.pos[b.1 as usize][2] - h).abs();
                ha.total_cmp(&hb)
            })
            .map(|(_, n)| *n)
    }

    /// The node nearest `at` (pixel x, y and height) within `r` metres
    /// horizontally and `dh` metres of height, a metre of height counted
    /// [`HEIGHT_WEIGHT`] times: where a lift, a portal or a well stands
    /// on the graph.
    pub fn node_near(&self, at: Point, r: f32, dh: f32) -> Option<u32> {
        self.near(at[0], at[1], r)
            .filter(|&n| {
                let q = &self.pos[n as usize];
                dist2(q, &at) <= r && (q[2] - at[2]).abs() <= dh
            })
            .min_by(|&a, &b| {
                let k = |n: u32| {
                    let q = &self.pos[n as usize];
                    dist2(q, &at) + HEIGHT_WEIGHT * (q[2] - at[2]).abs()
                };
                k(a).total_cmp(&k(b))
            })
    }

    /// The walking path from `from` (the player: pixel x, y and height;
    /// `have_height` false ignores the height) to the waypoint `to`, at
    /// the height `to_h` when the waypoint has one.
    pub fn find(
        &self,
        from: Point,
        have_height: bool,
        to: [f32; 2],
        to_h: Option<f32>,
    ) -> Result<Found, NoPath> {
        let starts = self.start_candidates(&from, have_height);
        if starts.is_empty() {
            return Err(NoPath::StartOffMesh);
        }
        let mut expanded_total = 0;
        for s in starts {
            let Some(g) = self.goal_in(self.comp[s as usize], to, to_h, from[2]) else {
                continue;
            };
            match self.astar(s, g) {
                (Some(nodes), expanded) => {
                    expanded_total += expanded;
                    let mut pts: Vec<Point> = Vec::with_capacity(nodes.len() + 2);
                    pts.push(from);
                    pts.extend(nodes.iter().map(|&n| self.pos[n as usize]));
                    if !have_height {
                        pts[0][2] = pts.get(1).map_or(0.0, |p| p[2]);
                    }
                    let (points, ends_short) = to_goal(pts, to);
                    // Where it leaves the dungeon it starts in, if it does.
                    let out = nodes
                        .first()
                        .filter(|&&n| self.is_inside(n))
                        .and_then(|_| nodes.iter().find(|&&n| !self.is_inside(n)))
                        .and_then(|&n| {
                            let at = self.pos[n as usize];
                            (1..points.len()).min_by(|&i, &j| {
                                dist3(&points[i], &at).total_cmp(&dist3(&points[j], &at))
                            })
                        });
                    return Ok(Found {
                        length_m: length(&points),
                        points,
                        expanded: expanded_total,
                        out,
                        notes: self.notes_on(&nodes),
                        ends_short,
                    });
                }
                (None, expanded) => expanded_total += expanded,
            }
        }
        Err(NoPath::Unreachable)
    }

    /// A* from `s` to `g` over the directed edges, costs in metres.
    fn astar(&self, s: u32, g: u32) -> (Option<Vec<u32>>, usize) {
        let n = self.pos.len();
        let goal = self.pos[g as usize];
        let mut best = vec![f32::INFINITY; n];
        let mut prev = vec![u32::MAX; n];
        let mut open = BinaryHeap::new();
        best[s as usize] = 0.0;
        open.push(Open {
            f: dist3(&self.pos[s as usize], &goal).to_bits(),
            node: s,
        });
        let mut expanded = 0;
        while let Some(Open { f, node }) = open.pop() {
            let here = self.pos[node as usize];
            let g_here = best[node as usize];
            // A stale entry: the node was reached more cheaply since.
            if f32::from_bits(f) > g_here + dist3(&here, &goal) + 1e-3 {
                continue;
            }
            if node == g {
                let mut path = vec![g];
                let mut k = g;
                while prev[k as usize] != u32::MAX {
                    k = prev[k as usize];
                    path.push(k);
                }
                path.reverse();
                return (Some(path), expanded);
            }
            expanded += 1;
            for &m in self.edges(node) {
                let p = self.pos[m as usize];
                let cost = g_here + dist3(&here, &p) + self.falls.cost(node, m);
                if cost < best[m as usize] {
                    best[m as usize] = cost;
                    prev[m as usize] = node;
                    open.push(Open {
                        f: (cost + dist3(&p, &goal)).to_bits(),
                        node: m,
                    });
                }
            }
        }
        (None, expanded)
    }

    /// Walking distances from `from` (pixel x, y and height; `have_height`
    /// false ignores the height) to each of `goals`, in one search
    /// (stage 53): Dijkstra over the directed edges from the start nodes
    /// [`Self::find`] takes, in the same order, to the node each goal's
    /// path would end on there ([`Self::goal_in`]). Counted as the path
    /// is: from the player to the first node, along the nodes, then
    /// straight on to the goal; with the height of the node it ends on.
    /// None for a goal no walk reaches, or
    /// farther than `limit_m` (the search stops there). The length is
    /// that of the nodes, before smoothing: a little longer than the
    /// path drawn.
    pub fn distances_from(
        &self,
        from: Point,
        have_height: bool,
        goals: &[Goal],
        limit_m: f32,
        scratch: &mut Scratch,
    ) -> Result<Vec<Option<Reach>>, NoPath> {
        let starts = self.start_candidates(&from, have_height);
        if starts.is_empty() {
            return Err(NoPath::StartOffMesh);
        }
        let mut out: Vec<Option<Reach>> = vec![None; goals.len()];
        let mut open_goals: Vec<usize> = (0..goals.len()).collect();
        for s in starts {
            if open_goals.is_empty() {
                break;
            }
            let comp = self.comp[s as usize];
            // The goal's end node on this start's piece, if it has one.
            let ends: Vec<(usize, u32)> = open_goals
                .iter()
                .filter_map(|&i| {
                    self.goal_in(comp, goals[i].at, goals[i].h, from[2])
                        .map(|g| (i, g))
                })
                .collect();
            if ends.is_empty() {
                continue;
            }
            let lead = if have_height {
                dist3(&from, &self.pos[s as usize])
            } else {
                dist2(&from, &self.pos[s as usize])
            };
            let mut wanted: HashMap<u32, Option<f32>> =
                ends.iter().map(|&(_, g)| (g, None)).collect();
            self.dijkstra(s, &mut wanted, limit_m - lead, scratch);
            for (i, g) in ends {
                if let Some(Some(d)) = wanted.get(&g) {
                    let end = self.pos[g as usize];
                    let rest = dist2(&end, &[goals[i].at[0], goals[i].at[1], 0.0]);
                    out[i] = Some(Reach {
                        m: lead + d + rest,
                        end_h: end[2],
                    });
                }
            }
            open_goals.retain(|&i| out[i].is_none());
        }
        Ok(out)
    }

    /// Dijkstra from `s`: the cost to each node of `wanted` it settles
    /// within `limit_m`; stops once all are settled.
    fn dijkstra(
        &self,
        s: u32,
        wanted: &mut HashMap<u32, Option<f32>>,
        limit_m: f32,
        scratch: &mut Scratch,
    ) {
        scratch.reset(self.pos.len());
        let mut left = wanted.len();
        let mut open = BinaryHeap::new();
        scratch.set(s, 0.0);
        open.push(Open {
            f: 0f32.to_bits(),
            node: s,
        });
        while let Some(Open { f, node }) = open.pop() {
            let d = f32::from_bits(f);
            if d > scratch.get(node) || d > limit_m {
                if d > limit_m {
                    break;
                }
                continue;
            }
            if let Some(slot) = wanted.get_mut(&node)
                && slot.is_none()
            {
                *slot = Some(d);
                left -= 1;
                if left == 0 {
                    break;
                }
            }
            let here = self.pos[node as usize];
            for &m in self.edges(node) {
                let cost = d + dist3(&here, &self.pos[m as usize]) + self.falls.cost(node, m);
                if cost < scratch.get(m) {
                    scratch.set(m, cost);
                    open.push(Open {
                        f: cost.to_bits(),
                        node: m,
                    });
                }
            }
        }
    }

    /// The graph as a file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pos.len() * 8 + self.to.len() * 2);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FILE_VERSION.to_le_bytes());
        let name = self.map.as_str().as_bytes();
        out.push(name.len() as u8);
        out.extend_from_slice(name);
        out.extend_from_slice(&(self.pos.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.to.len() as u32).to_le_bytes());
        let mut last = [0i64; 3];
        for p in self.pos.iter() {
            for k in 0..3 {
                let q = (p[k] * QUANT).round() as i64;
                put_var(&mut out, zigzag(q - last[k]));
                last[k] = q;
            }
        }
        for a in 0..self.pos.len() {
            let e = self.edges(a as u32);
            put_var(&mut out, e.len() as u64);
            let mut prev = a as i64;
            for &b in e {
                put_var(&mut out, zigzag(b as i64 - prev));
                prev = b as i64;
            }
        }
        // Version 2: the gates, as JSON after their length.
        let gates = serde_json::to_vec(&*self.gates).unwrap_or_default();
        out.extend_from_slice(&(gates.len() as u32).to_le_bytes());
        out.extend_from_slice(&gates);
        let sum = fnv(&out);
        out.extend_from_slice(&sum.to_le_bytes());
        out
    }

    /// Reads a graph written by [`Graph::to_bytes`].
    pub fn from_bytes(b: &[u8]) -> Result<Graph, String> {
        if b.len() < 4 + 4 + 1 + 8 + 8 || &b[0..4] != MAGIC {
            return Err("not a path graph".into());
        }
        let (body, sum) = b.split_at(b.len() - 8);
        if fnv(body).to_le_bytes() != sum {
            return Err("path graph damaged (checksum)".into());
        }
        let version = u32::from_le_bytes(b[4..8].try_into().unwrap());
        if version != FILE_VERSION && version != 1 {
            return Err(format!(
                "path graph version {version}, expected {FILE_VERSION}"
            ));
        }
        let name_len = b[8] as usize;
        let name = std::str::from_utf8(body.get(9..9 + name_len).ok_or("truncated")?)
            .map_err(|_| "bad map name")?;
        let map = MapName::parse(name).ok_or_else(|| format!("unknown map {name}"))?;
        let mut r = Reader {
            b: body,
            at: 9 + name_len,
        };
        let n = r.u32()? as usize;
        let ne = r.u32()? as usize;
        // Every node and edge takes at least one byte.
        if n + ne > body.len() {
            return Err("path graph counts do not fit the file".into());
        }
        let mut pos = Vec::with_capacity(n);
        let mut last = [0i64; 3];
        for _ in 0..n {
            let mut p = [0f32; 3];
            for k in 0..3 {
                last[k] += unzigzag(r.var()?);
                p[k] = last[k] as f32 / QUANT;
            }
            pos.push(p);
        }
        let mut first = Vec::with_capacity(n + 1);
        let mut to = Vec::with_capacity(ne);
        first.push(0u32);
        for a in 0..n {
            let count = r.var()? as usize;
            let mut prev = a as i64;
            for _ in 0..count {
                prev += unzigzag(r.var()?);
                if prev < 0 || prev as usize >= n {
                    return Err("path graph edge out of range".into());
                }
                to.push(prev as u32);
            }
            if to.len() > ne {
                return Err("path graph has more edges than it says".into());
            }
            first.push(to.len() as u32);
        }
        if to.len() != ne {
            return Err("path graph sizes do not match".into());
        }
        let gates: GateTable = if version >= 2 {
            let len = r.u32()? as usize;
            let json = body
                .get(r.at..r.at + len)
                .ok_or("path graph gates truncated")?;
            r.at += len;
            serde_json::from_slice(json).map_err(|e| format!("path graph gates: {e}"))?
        } else {
            GateTable::default()
        };
        if r.at != body.len() {
            return Err("path graph sizes do not match".into());
        }
        if gates
            .edges
            .iter()
            .any(|&(a, b, g)| a as usize >= n || b as usize >= n || g as usize >= gates.gates.len())
            || gates
                .nodes
                .iter()
                .any(|&(a, b, g)| a > b || b as usize > n || g as usize >= gates.gates.len())
        {
            return Err("path graph gates out of range".into());
        }
        let mut g = Graph::new(map, pos, first, to);
        g.gates = Arc::new(gates);
        Ok(g)
    }
}

// --- across the maps: lifts, wells, portals ------------------------------------

/// How a connection between two places of the graphs is travelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// A lift (the wells down to the rivers).
    Lift,
    /// A sending gate.
    Portal,
    /// A stone coffin that carries the player on.
    Coffin,
    /// A way on foot that the navmeshes do not join: a drop off a ledge
    /// (one way), or stairs (both ways).
    Descent,
    /// A walk through a dungeon that has no graph (the Hidden Path to
    /// the Haligtree between the Grand Lift of Rold and the Consecrated
    /// Snowfield); the link's `name` is the dungeon's.
    Dungeon,
    /// A spiritspring: the jump up its wind on the spectral steed (and
    /// the safe fall back down into it).
    Spring,
    /// A stretch on foot the graphs do not hold and that is no dungeon
    /// of its own: halls or a mountain trail without a navmesh; the
    /// link's `name` says where it leads.
    Unmapped,
    /// The game carries the player: a cutscene (the Forge of the Giants
    /// to Crumbling Farum Azula), an abduction, an item's teleport. One
    /// way; the link's `name` says how it is taken.
    Warp,
}

impl LinkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LinkKind::Lift => "lift",
            LinkKind::Portal => "portal",
            LinkKind::Coffin => "coffin",
            LinkKind::Descent => "descent",
            LinkKind::Dungeon => "dungeon",
            LinkKind::Spring => "spring",
            LinkKind::Unmapped => "unmapped",
            LinkKind::Warp => "warp",
        }
    }
}

/// One end of a connection: its map, and pixel x, y and height there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkEnd {
    pub map: MapName,
    pub at: Point,
}

/// A connection the walking graphs do not hold: between two maps (a well's
/// lift from the surface to the underground) or between two places of one
/// (a sending gate). Read from the game's files when the graphs are built
/// and kept in their manifest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub kind: LinkKind,
    pub from: LinkEnd,
    pub to: LinkEnd,
    /// Also travelled from `to` to `from` (a lift; not a sending gate).
    pub two_way: bool,
    /// What the game asks for before it can be taken (a key, a quest
    /// step, a boss), in words; none when it is always open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<String>,
    /// The entity id of the asset the player uses (the lever, the gate,
    /// the coffin); 0 for a way on foot.
    #[serde(default)]
    pub entity: u32,
    /// What it is called, for the page's words: a dungeon's name, how a
    /// warp is taken, the name of a way listed by hand. None for the
    /// lifts, gates and coffins read from the game's files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

// --- spiritsprings ----------------------------------------------------------

/// The spiritsprings' file beside the graphs (a list of [`Spring`]): what
/// the page draws on the maps.
pub const SPRINGS_FILE: &str = "springs.json";
/// What a sealed spiritspring asks for.
pub const SPRING_SEALED_NEEDS: &str = "the spring's stone cairn broken";

/// How far from the wind's foot the steed can come down (metres on the
/// map): the ledges the game's springs lead to lie within it.
const SPRING_REACH_M: f32 = 30.0;
/// How far over the jump height the layouts name the ground reached may
/// lie (metres). The steed's own jump comes on top of the wind's throw:
/// the lower spring of the Stranded Graveyard's cliff names 20 m and
/// lands 39.4 m up, at the foot of the upper one.
const SPRING_OVER_M: f32 = 20.0;
/// Ground less than this over the foot, or than this part of the jump
/// height, is not a ledge the spring is there for.
const SPRING_MIN_UP_M: f32 = 6.0;
const SPRING_MIN_UP_PART: f32 = 0.4;
/// How far beside the space in which a fall is safe a ledge may lie: a
/// leap off it carries into the wind. (That space is about as tall as
/// the jump height, so a ledge may lie as far over its top as over the
/// jump height.)
const SPRING_LEAP_M: f32 = 10.0;
/// Ground the walk from the foot reaches within this many edges is the
/// slope the spring stands on, not a ledge above.
const SPRING_WALK_EDGES: usize = 12;
/// A piece of the graph with fewer nodes is a crumb of navmesh on a rock
/// or a roof (unless another spring stands on it).
const SPRING_MIN_PIECE: u32 = 8;
/// Two ledges of one piece of the graph nearer in height than this are
/// one stretch of ground: the nearer one is kept.
const SPRING_SAME_LEDGE_M: f32 = 12.0;
/// The ledges kept per spring, nearest first.
const SPRING_TOPS_MAX: usize = 4;

/// The space over a spiritspring in which a fall does no harm: an
/// upright cylinder.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpringFall {
    /// Its axis on the map (pixel x, y).
    pub at: [f32; 2],
    pub radius: f32,
    /// The height of its top.
    pub top: f32,
}

/// Ground above a spiritspring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpringTop {
    pub at: Point,
    /// The jump reaches it.
    pub up: bool,
    /// A drop from it into the wind is safe.
    pub down: bool,
}

/// A spiritspring: the wind that throws the spectral steed up, as the
/// game's map layouts place it, and the ground above it on the walking
/// graph ([`Graph::place_springs`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spring {
    pub map: MapName,
    /// The wind's foot: pixel x, y and height.
    pub at: Point,
    /// The jump height the layout names, in metres.
    pub rise: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fall: Option<SpringFall>,
    /// Sealed by a stone cairn (the Realm of Shadow's).
    #[serde(default)]
    pub sealed: bool,
    /// The ledges above, nearest first; none when the graph has no
    /// ground there (the spring is then no connection, only a mark).
    #[serde(default)]
    pub tops: Vec<SpringTop>,
}

impl Spring {
    /// The connections of a placed spring: one per ledge, both ways
    /// where the jump reaches it and the fall back is safe.
    pub fn links(&self) -> Vec<Link> {
        let foot = LinkEnd {
            map: self.map,
            at: self.at,
        };
        self.tops
            .iter()
            .filter(|t| t.up || t.down)
            .map(|t| {
                let top = LinkEnd {
                    map: self.map,
                    at: t.at,
                };
                // One way only: in its own direction.
                let (from, to) = if t.up { (foot, top) } else { (top, foot) };
                Link {
                    kind: LinkKind::Spring,
                    from,
                    to,
                    two_way: t.up && t.down,
                    needs: self.sealed.then(|| SPRING_SEALED_NEEDS.to_string()),
                    entity: 0,
                    name: None,
                }
            })
            .collect()
    }
}

impl Graph {
    /// Finds the ground above each of this map's `springs`: the pieces of
    /// the graph within the jump's reach that a short walk from the foot
    /// does not lead to. A ledge within the jump height is reached by the
    /// jump; one beside the space in which a fall is safe can be dropped
    /// from (so a high wall over a spring is a way down even where the
    /// jump does not reach it).
    pub fn place_springs(&self, springs: &mut [Spring]) {
        let mut size: HashMap<u32, u32> = HashMap::new();
        for &c in &self.comp {
            *size.entry(c).or_default() += 1;
        }
        let feet: Vec<Option<u32>> = springs
            .iter()
            .map(|s| {
                (s.map == self.map)
                    .then(|| self.open_node_near(s.at, LINK_SNAP_M, LINK_SNAP_HEIGHT_M))
                    .flatten()
            })
            .collect();
        let stood_on: Vec<u32> = feet
            .iter()
            .flatten()
            .map(|&n| self.comp[n as usize])
            .collect();
        for (s, foot) in springs.iter_mut().zip(&feet) {
            if s.map != self.map {
                continue;
            }
            s.tops.clear();
            let Some(foot) = *foot else {
                continue;
            };
            // The slope the spring stands on.
            let mut walked: HashMap<u32, usize> = HashMap::from([(foot, 0)]);
            let mut queue = std::collections::VecDeque::from([foot]);
            while let Some(n) = queue.pop_front() {
                let d = walked[&n];
                if d == SPRING_WALK_EDGES {
                    continue;
                }
                for &m in self.edges(n) {
                    if let std::collections::hash_map::Entry::Vacant(e) = walked.entry(m) {
                        e.insert(d + 1);
                        queue.push_back(m);
                    }
                }
            }
            let reach = s.fall.map_or(SPRING_REACH_M, |f| {
                SPRING_REACH_M
                    .max(f.radius + SPRING_LEAP_M + dist2(&[f.at[0], f.at[1], 0.0], &s.at))
            });
            let low = SPRING_MIN_UP_M.max(SPRING_MIN_UP_PART * s.rise);
            // (node, the jump reaches it, a drop from it is safe)
            let mut found: Vec<(u32, bool, bool)> = Vec::new();
            for n in self.near(s.at[0], s.at[1], reach) {
                let q = &self.pos[n as usize];
                let dh = q[2] - s.at[2];
                if dh < low || walked.contains_key(&n) || self.is_inside(n) {
                    continue;
                }
                let piece = self.comp[n as usize];
                if size[&piece] < SPRING_MIN_PIECE && !stood_on.contains(&piece) {
                    continue;
                }
                let up = dist2(q, &s.at) <= SPRING_REACH_M && dh <= s.rise + SPRING_OVER_M;
                let down = s.fall.is_some_and(|f| {
                    dist2(q, &[f.at[0], f.at[1], 0.0]) <= f.radius + SPRING_LEAP_M
                        && q[2] <= f.top + SPRING_OVER_M
                });
                if up || down {
                    found.push((n, up, down));
                }
            }
            // Ledges: the nodes found that an edge joins are one.
            let slot: HashMap<u32, usize> =
                found.iter().enumerate().map(|(i, f)| (f.0, i)).collect();
            let mut group: Vec<usize> = (0..found.len()).collect();
            fn root(g: &mut [usize], mut a: usize) -> usize {
                while g[a] != a {
                    g[a] = g[g[a]];
                    a = g[a];
                }
                a
            }
            for (i, f) in found.iter().enumerate() {
                for m in self.edges(f.0) {
                    if let Some(&j) = slot.get(m) {
                        let (a, b) = (root(&mut group, i), root(&mut group, j));
                        group[a.max(b)] = a.min(b);
                    }
                }
            }
            let mut ledges: HashMap<usize, SpringTop> = HashMap::new();
            let mut near: HashMap<usize, (bool, f32)> = HashMap::new();
            for (i, &(n, up, down)) in found.iter().enumerate() {
                let g = root(&mut group, i);
                let q = self.pos[n as usize];
                let t = ledges.entry(g).or_insert(SpringTop {
                    at: q,
                    up: false,
                    down: false,
                });
                t.up |= up;
                t.down |= down;
                // Where it is entered: the nearest ground the jump
                // reaches, else the nearest of all.
                let key = (!up, dist2(&q, &s.at));
                let best = near.entry(g).or_insert((true, f32::INFINITY));
                if (!key.0 && best.0) || (key.0 == best.0 && key.1 < best.1) {
                    *best = key;
                    t.at = q;
                }
            }
            // (the ledge, its piece of the graph)
            let mut tops: Vec<(SpringTop, u32)> = ledges
                .into_iter()
                .map(|(g, t)| (t, self.comp[found[g].0 as usize]))
                .collect();
            tops.sort_by(|a, b| {
                dist2(&a.0.at, &s.at)
                    .total_cmp(&dist2(&b.0.at, &s.at))
                    .then(a.0.at[2].total_cmp(&b.0.at[2]))
                    .then(a.0.at[0].total_cmp(&b.0.at[0]))
            });
            let mut kept: Vec<(SpringTop, u32)> = Vec::new();
            for (t, piece) in tops {
                // The same stretch of ground again, farther off: what the
                // nearer ledge lacks (a way up, a safe drop) is its too.
                if let Some(k) = kept
                    .iter_mut()
                    .find(|k| k.1 == piece && (k.0.at[2] - t.at[2]).abs() < SPRING_SAME_LEDGE_M)
                {
                    k.0.up |= t.up;
                    k.0.down |= t.down;
                } else if kept.len() < SPRING_TOPS_MAX {
                    kept.push((t, piece));
                }
            }
            s.tops = kept.into_iter().map(|k| k.0).collect();
        }
    }

    /// The node nearest `at` that is no small dungeon's (a cave under a
    /// cliff is not the ground a spring stands on).
    fn open_node_near(&self, at: Point, r: f32, dh: f32) -> Option<u32> {
        self.near(at[0], at[1], r)
            .filter(|&n| {
                let q = &self.pos[n as usize];
                !self.is_inside(n) && dist2(q, &at) <= r && (q[2] - at[2]).abs() <= dh
            })
            .min_by(|&a, &b| {
                let k = |n: u32| {
                    let q = &self.pos[n as usize];
                    dist2(q, &at) + HEIGHT_WEIGHT * (q[2] - at[2]).abs()
                };
                k(a).total_cmp(&k(b))
            })
    }
}

/// A way through a spiritspring is taken where it saves this much
/// against the walk around (metres).
const SPRING_WORTH_M: f32 = 40.0;

/// How far from a connection's end the graph's ground may be (metres,
/// horizontal and in height).
const LINK_SNAP_M: f32 = 25.0;
const LINK_SNAP_HEIGHT_M: f32 = 12.0;
/// Where no ground is that near (a lift or a coffin lets out in a cave
/// the navmeshes do not cover: Astel's cave under the Deep Ainsel Well),
/// the nearest ground this far off is taken; the path runs straight
/// between the two.
const LINK_FAR_SNAP_M: f32 = 100.0;
const LINK_FAR_SNAP_HEIGHT_M: f32 = 15.0;
/// What taking a connection counts in the search (metres): a path that
/// needs none is preferred to one a little shorter with a ride.
const LINK_COST_M: f32 = 30.0;
/// What a connection with a need (a key, a boss, a quest step) counts on
/// top of that: more than any way on foot is long, so a way without a
/// need is taken whenever there is one, and of the ways with needs the
/// one with the fewest (then the shortest).
pub const NEED_COST_M: f32 = 100_000.0;
/// Start and goal nodes tried across the maps.
const WORLD_GOAL_TRIES: usize = 3;

/// A connection in one direction, between two nodes.
#[derive(Clone, Copy, Debug)]
struct Hop {
    link: usize,
    /// Travelled from the link's `to` to its `from`.
    back: bool,
    /// Graph and node at both ends.
    a: (usize, u32),
    b: (usize, u32),
    /// What taking it counts in the search (metres).
    cost: f32,
    /// A spiritspring between two places of one piece of a graph. The
    /// search takes it like any other, but its lower bound leaves it
    /// out: it counts at least the straight line between its ends, so no
    /// way through it is shorter than the bound without it. (There are
    /// dozens of them in the overworld's one large piece, and the bound
    /// is asked for every node.)
    inner: bool,
}

/// A connection taken on a path.
#[derive(Clone, Debug, PartialEq)]
pub struct Via {
    /// Index into the links the [`World`] was made of.
    pub link: usize,
    /// Travelled against the link's direction (a lift up).
    pub back: bool,
    pub kind: LinkKind,
    /// Where it is entered and where it lets out.
    pub from: LinkEnd,
    pub to: LinkEnd,
    pub needs: Option<String>,
    pub name: Option<String>,
}

/// One map's part of a path across the maps.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub map: MapName,
    pub points: Vec<Point>,
    pub length_m: f32,
    /// The drops that hurt, ladders and lifts along it, in order (stage
    /// 61).
    pub notes: Vec<WayNote>,
    /// The walking path ends more than [`END_HOP_M`] short of the goal:
    /// the last point is the goal itself, straight across ground no
    /// walking path covers.
    pub ends_short: bool,
}

/// A path across the maps: walk part 0, take connection 0, walk part 1,
/// and so on (one more part than connections).
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub parts: Vec<Part>,
    pub via: Vec<Via>,
    /// On foot, all parts together.
    pub length_m: f32,
    pub expanded: usize,
}

/// Several maps' graphs joined at their connections, for paths that go
/// from one map to another (or between two pieces of one map that only a
/// sending gate joins).
pub struct World {
    graphs: Vec<Arc<Graph>>,
    links: Vec<Link>,
    hops: Vec<Hop>,
    /// Hops leaving each node.
    from_node: HashMap<(usize, u32), Vec<usize>>,
    /// Hops leaving each piece of a graph (graph, piece): the only ones
    /// a walk on that piece can come to. Without the springs inside a
    /// piece ([`Hop::inner`]): this is what the search's bound looks at.
    from_piece: HashMap<(usize, u32), Vec<usize>>,
    /// Pieces of the graphs that connections join: (graph, piece) to a
    /// common id.
    joined: HashMap<(usize, u32), u32>,
    /// Links whose ends found no ground on the graphs.
    pub unplaced: usize,
}

impl World {
    /// Joins `graphs` at `links`; a link whose end has no graph, or no
    /// ground near it, is left out.
    pub fn new(graphs: Vec<Arc<Graph>>, links: &[Link]) -> World {
        let node_of = |end: &LinkEnd| -> Option<(usize, u32)> {
            let gi = graphs.iter().position(|g| g.map == end.map)?;
            let n = graphs[gi]
                .node_near(end.at, LINK_SNAP_M, LINK_SNAP_HEIGHT_M)
                .or_else(|| {
                    graphs[gi].node_near(end.at, LINK_FAR_SNAP_M, LINK_FAR_SNAP_HEIGHT_M)
                })?;
            Some((gi, n))
        };
        let mut hops = Vec::new();
        let mut unplaced = 0;
        for (i, l) in links.iter().enumerate() {
            let (Some(a), Some(b)) = (node_of(&l.from), node_of(&l.to)) else {
                unplaced += 1;
                continue;
            };
            // Both ends on the same ground: it joins nothing.
            if a == b {
                unplaced += 1;
                continue;
            }
            // A spiritspring counts at least its own length: it is no
            // shorter than the straight line between its ends, so one
            // inside a piece of a graph never lowers the search's bound
            // there (see `inner`).
            let spring = l.kind == LinkKind::Spring;
            let across = if spring {
                dist3(
                    &graphs[a.0].pos[a.1 as usize],
                    &graphs[b.0].pos[b.1 as usize],
                )
            } else {
                0.0
            };
            let cost = LINK_COST_M.max(across) + if l.needs.is_some() { NEED_COST_M } else { 0.0 };
            let inner = spring
                && a.0 == b.0
                && graphs[a.0].comp[a.1 as usize] == graphs[b.0].comp[b.1 as usize];
            hops.push(Hop {
                link: i,
                back: false,
                a,
                b,
                cost,
                inner,
            });
            if l.two_way {
                hops.push(Hop {
                    link: i,
                    back: true,
                    a: b,
                    b: a,
                    cost,
                    inner,
                });
            }
        }
        let mut from_node: HashMap<(usize, u32), Vec<usize>> = HashMap::new();
        let piece = |n: (usize, u32)| (n.0, graphs[n.0].comp[n.1 as usize]);
        let mut from_piece: HashMap<(usize, u32), Vec<usize>> = HashMap::new();
        for (i, h) in hops.iter().enumerate() {
            from_node.entry(h.a).or_default().push(i);
            if !h.inner {
                from_piece.entry(piece(h.a)).or_default().push(i);
            }
        }
        // Pieces joined by hops (either way), by a small union-find.
        let mut ids: HashMap<(usize, u32), u32> = HashMap::new();
        let mut parent: Vec<u32> = Vec::new();
        fn root(p: &mut [u32], mut a: u32) -> u32 {
            while p[a as usize] != a {
                p[a as usize] = p[p[a as usize] as usize];
                a = p[a as usize];
            }
            a
        }
        for h in &hops {
            let mut id = |k: (usize, u32), parent: &mut Vec<u32>| {
                *ids.entry(k).or_insert_with(|| {
                    parent.push(parent.len() as u32);
                    parent.len() as u32 - 1
                })
            };
            let (a, b) = (id(piece(h.a), &mut parent), id(piece(h.b), &mut parent));
            let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
            parent[ra.max(rb) as usize] = ra.min(rb);
        }
        let joined = ids
            .into_iter()
            .map(|(k, v)| (k, root(&mut parent, v)))
            .collect();
        World {
            graphs,
            links: links.to_vec(),
            hops,
            from_node,
            from_piece,
            joined,
            unplaced,
        }
    }

    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// Connections that found ground at both ends (a two-way one counts
    /// once).
    pub fn placed(&self) -> usize {
        self.hops.iter().filter(|h| !h.back).count()
    }

    /// Whether link `i` found ground at both ends.
    pub fn is_placed(&self, i: usize) -> bool {
        self.hops.iter().any(|h| h.link == i)
    }

    /// Every node a walk from `from` (on `map`, pixel x, y and height)
    /// can end at, through the connections too; with `back`, every node a
    /// walk to it can start from. One list per graph, in the order the
    /// graphs were given; `None` without ground there. For checks: it
    /// walks the whole of the graphs.
    pub fn reach(&self, map: MapName, from: Point, back: bool) -> Option<Vec<Vec<bool>>> {
        let gi = self.graph_of(map)?;
        let s = self.graphs[gi].node_near(from, START_RADIUS_M, f32::INFINITY)?;
        // Edges against their direction, for the way back.
        let rev: Vec<Vec<Vec<u32>>> = if back {
            self.graphs
                .iter()
                .map(|g| {
                    let mut r = vec![Vec::new(); g.pos.len()];
                    for a in 0..g.pos.len() as u32 {
                        for &b in g.edges(a) {
                            r[b as usize].push(a);
                        }
                    }
                    r
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut hops: HashMap<(usize, u32), Vec<(usize, u32)>> = HashMap::new();
        for h in &self.hops {
            let (a, b) = if back { (h.b, h.a) } else { (h.a, h.b) };
            hops.entry(a).or_default().push(b);
        }
        let mut seen: Vec<Vec<bool>> = self
            .graphs
            .iter()
            .map(|g| vec![false; g.pos.len()])
            .collect();
        let mut stack = vec![(gi, s)];
        seen[gi][s as usize] = true;
        while let Some((g, n)) = stack.pop() {
            let next: &[u32] = if back {
                &rev[g][n as usize]
            } else {
                self.graphs[g].edges(n)
            };
            for &m in next {
                if !seen[g][m as usize] {
                    seen[g][m as usize] = true;
                    stack.push((g, m));
                }
            }
            for &(g2, m) in hops.get(&(g, n)).into_iter().flatten() {
                if !seen[g2][m as usize] {
                    seen[g2][m as usize] = true;
                    stack.push((g2, m));
                }
            }
        }
        Some(seen)
    }

    /// The graph (its place in the list given) and node nearest a point.
    pub fn node_at(&self, map: MapName, at: Point, r: f32) -> Option<(usize, u32)> {
        let gi = self.graph_of(map)?;
        Some((gi, self.graphs[gi].node_near(at, r, f32::INFINITY)?))
    }

    fn graph_of(&self, map: MapName) -> Option<usize> {
        self.graphs.iter().position(|g| g.map == map)
    }

    /// The pieces a node's piece is joined with: equal for two nodes when
    /// connections may lead from one to the other. `None`: its piece has
    /// no connection.
    fn joined_of(&self, n: (usize, u32)) -> Option<u32> {
        self.joined
            .get(&(n.0, self.graphs[n.0].comp[n.1 as usize]))
            .copied()
    }

    fn pos(&self, n: (usize, u32)) -> Point {
        self.graphs[n.0].pos[n.1 as usize]
    }

    /// The hops a walk from `n` can come to: those leaving its piece.
    fn hops_from(&self, n: (usize, u32)) -> &[usize] {
        self.from_piece
            .get(&(n.0, self.graphs[n.0].comp[n.1 as usize]))
            .map_or(&[], Vec::as_slice)
    }

    /// The path from `from` on map `from_map` (the player: pixel x, y and
    /// height) to the waypoint `to` on `to_map`, through the connections
    /// it needs. For two points one graph joins, [`Graph::find`] is the
    /// one to ask first: this search always goes through a connection or
    /// fails.
    pub fn find(
        &self,
        from_map: MapName,
        from: Point,
        have_height: bool,
        to_map: MapName,
        to: [f32; 2],
        to_h: Option<f32>,
    ) -> Result<Route, NoPath> {
        let (Some(gi), Some(gj)) = (self.graph_of(from_map), self.graph_of(to_map)) else {
            return Err(NoPath::Unreachable);
        };
        let starts = self.graphs[gi].start_candidates(&from, have_height);
        if starts.is_empty() {
            return Err(NoPath::StartOffMesh);
        }
        // Without the waypoint's height, on its own map the player's
        // height says nothing: the nearest ground horizontally.
        let goals = self.graphs[gj].goal_candidates(to, to_h);
        let Some(best) = goals.first().map(|g| g.0) else {
            return Err(NoPath::Unreachable);
        };
        let mut expanded = 0;
        for s in starts {
            let Some(js) = self.joined_of((gi, s)) else {
                continue;
            };
            for &(_, g) in goals
                .iter()
                .filter(|g| g.0 <= best + GOAL_DETOUR_M && self.joined_of((gj, g.1)) == Some(js))
                .take(WORLD_GOAL_TRIES)
            {
                let (nodes, n) = self.astar((gi, s), (gj, g));
                expanded += n;
                if let Some(nodes) = nodes {
                    return Ok(self.route(&nodes, from, have_height, to, expanded));
                }
            }
        }
        Err(NoPath::Unreachable)
    }

    /// A way on one map through a spiritspring, where it is shorter by
    /// [`SPRING_WORTH_M`] than the `walked_m` metres the map's own graph
    /// found on foot (a spring mostly joins two places a walk joins too:
    /// the foot of a cliff and its top). The search runs only when some
    /// spring lies so that it can be shorter at all.
    pub fn shortcut(
        &self,
        map: MapName,
        from: Point,
        have_height: bool,
        to: [f32; 2],
        to_h: Option<f32>,
        walked_m: f32,
    ) -> Option<Route> {
        let gi = self.graph_of(map)?;
        let goal = [to[0], to[1], 0.0];
        let worth = self.hops.iter().any(|h| {
            h.inner
                && h.a.0 == gi
                && dist2(&from, &self.pos(h.a))
                    + h.cost
                    + dist2(&self.pos(h.b), &goal)
                    + SPRING_WORTH_M
                    < walked_m
        });
        if !worth {
            return None;
        }
        let r = self.find(map, from, have_height, map, to, to_h).ok()?;
        (!r.via.is_empty()
            && r.via.iter().all(|v| v.needs.is_none())
            && r.length_m + LINK_COST_M * r.via.len() as f32 + SPRING_WORTH_M <= walked_m)
            .then_some(r)
    }

    /// A lower bound on the way from each hop's far end to the goal:
    /// straight lines between the connections of a piece of a map, and
    /// each connection's cost (with what a need counts, so the bound
    /// knows the fewest needs a way can have and the search stays as
    /// narrow as without them).
    fn rest_after_hops(&self, goal: (usize, u32)) -> Vec<f32> {
        let gp = self.pos(goal);
        let piece = |n: (usize, u32)| (n.0, self.graphs[n.0].comp[n.1 as usize]);
        let goal_piece = piece(goal);
        let mut rest: Vec<f32> = self
            .hops
            .iter()
            .map(|h| {
                if piece(h.b) == goal_piece {
                    dist3(&self.pos(h.b), &gp)
                } else {
                    f32::INFINITY
                }
            })
            .collect();
        for _ in 0..self.hops.len() {
            let mut changed = false;
            for i in 0..self.hops.len() {
                let b = self.hops[i].b;
                let pb = self.pos(b);
                for &k in self.hops_from(b) {
                    let v = dist3(&pb, &self.pos(self.hops[k].a)) + self.hops[k].cost + rest[k];
                    if v + 1e-3 < rest[i] {
                        rest[i] = v;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        rest
    }

    /// A* over the graphs and the hops; the nodes of the path with the
    /// hop each was reached by.
    #[allow(clippy::type_complexity)]
    fn astar(
        &self,
        s: (usize, u32),
        g: (usize, u32),
    ) -> (Option<Vec<((usize, u32), Option<usize>)>>, usize) {
        let mut offset = Vec::with_capacity(self.graphs.len());
        let mut total = 0usize;
        for gr in &self.graphs {
            offset.push(total);
            total += gr.pos.len();
        }
        let id = |n: (usize, u32)| offset[n.0] + n.1 as usize;
        let goal = self.pos(g);
        let rest = self.rest_after_hops(g);
        // A lower bound from a node to the goal.
        let goal_piece = self.graphs[g.0].comp[g.1 as usize];
        let h = |n: (usize, u32)| -> f32 {
            let p = self.pos(n);
            let mut best = if n.0 == g.0 && self.graphs[n.0].comp[n.1 as usize] == goal_piece {
                dist3(&p, &goal)
            } else {
                f32::INFINITY
            };
            for &k in self.hops_from(n) {
                let v = dist3(&p, &self.pos(self.hops[k].a)) + self.hops[k].cost + rest[k];
                if v < best {
                    best = v;
                }
            }
            best
        };
        let mut best = vec![f32::INFINITY; total];
        // The node before (graph, node) and the hop taken to get here.
        let mut prev: Vec<u32> = vec![u32::MAX; total];
        let mut prev_graph: Vec<u8> = vec![0; total];
        let mut by_hop: HashMap<usize, usize> = HashMap::new();
        let mut open = BinaryHeap::new();
        let h0 = h(s);
        if !h0.is_finite() {
            return (None, 0);
        }
        best[id(s)] = 0.0;
        open.push(WorldOpen {
            f: h0.to_bits(),
            graph: s.0 as u8,
            node: s.1,
        });
        let mut expanded = 0;
        while let Some(WorldOpen { f, graph, node }) = open.pop() {
            let n = (graph as usize, node);
            let here = self.pos(n);
            let g_here = best[id(n)];
            if f32::from_bits(f) > g_here + h(n) + 1e-3 {
                continue;
            }
            if n == g {
                let mut path = vec![(g, by_hop.get(&id(g)).copied())];
                let mut k = g;
                while prev[id(k)] != u32::MAX {
                    k = (prev_graph[id(k)] as usize, prev[id(k)]);
                    path.push((k, by_hop.get(&id(k)).copied()));
                }
                path.reverse();
                return (Some(path), expanded);
            }
            expanded += 1;
            let mut relax = |m: (usize, u32), cost: f32, hop: Option<usize>| {
                if cost < best[id(m)] {
                    let hm = h(m);
                    if !hm.is_finite() {
                        return;
                    }
                    best[id(m)] = cost;
                    prev[id(m)] = n.1;
                    prev_graph[id(m)] = n.0 as u8;
                    match hop {
                        Some(k) => {
                            by_hop.insert(id(m), k);
                        }
                        None => {
                            by_hop.remove(&id(m));
                        }
                    }
                    open.push(WorldOpen {
                        f: (cost + hm).to_bits(),
                        graph: m.0 as u8,
                        node: m.1,
                    });
                }
            };
            for &m in self.graphs[n.0].edges(node) {
                let g = &self.graphs[n.0];
                let p = g.pos[m as usize];
                relax(
                    (n.0, m),
                    g_here + dist3(&here, &p) + g.falls.cost(node, m),
                    None,
                );
            }
            if let Some(hops) = self.from_node.get(&n) {
                for &k in hops {
                    relax(self.hops[k].b, g_here + self.hops[k].cost, Some(k));
                }
            }
        }
        (None, expanded)
    }

    /// The parts and connections of a path of nodes.
    fn route(
        &self,
        nodes: &[((usize, u32), Option<usize>)],
        from: Point,
        have_height: bool,
        to: [f32; 2],
        expanded: usize,
    ) -> Route {
        let mut parts: Vec<(MapName, Vec<Point>)> = Vec::new();
        let mut notes: Vec<Vec<WayNote>> = Vec::new();
        let mut via = Vec::new();
        for (i, &(n, hop)) in nodes.iter().enumerate() {
            let map = self.graphs[n.0].map;
            // A hurting drop, a ladder or a lift from the node before, on
            // the same graph.
            if hop.is_none()
                && let Some(&(p, _)) = i.checked_sub(1).and_then(|j| nodes.get(j))
                && p.0 == n.0
                && let Some(d) = self.graphs[n.0].notes_on(&[p.1, n.1]).pop()
                && let Some(list) = notes.last_mut()
            {
                list.push(d);
            }
            if hop.is_some() || i == 0 {
                notes.push(Vec::new());
            }
            match hop {
                Some(k) => {
                    let h = self.hops[k];
                    let l = &self.links[h.link];
                    let (a, b) = if h.back {
                        (l.to, l.from)
                    } else {
                        (l.from, l.to)
                    };
                    // The part before ends at the connection itself, the
                    // next one starts where it lets out.
                    if let Some(last) = parts.last_mut() {
                        last.1.push(a.at);
                    }
                    via.push(Via {
                        link: h.link,
                        back: h.back,
                        kind: l.kind,
                        from: a,
                        to: b,
                        needs: l.needs.clone(),
                        name: l.name.clone(),
                    });
                    parts.push((map, vec![b.at, self.pos(n)]));
                }
                None if i == 0 => {
                    let mut start = from;
                    if !have_height {
                        start[2] = self.pos(n)[2];
                    }
                    parts.push((map, vec![start, self.pos(n)]));
                }
                None => parts.last_mut().unwrap().1.push(self.pos(n)),
            }
        }
        let last = parts.len().saturating_sub(1);
        let parts: Vec<Part> = parts
            .into_iter()
            .zip(notes)
            .enumerate()
            .map(|(i, ((map, pts), notes))| {
                let (points, ends_short) = match i == last {
                    true => to_goal(pts, to),
                    false => (smooth(&pts), false),
                };
                Part {
                    map,
                    length_m: length(&points),
                    points,
                    notes,
                    ends_short,
                }
            })
            .collect();
        Route {
            length_m: parts.iter().map(|p| p.length_m).sum(),
            parts,
            via,
            expanded,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct WorldOpen {
    f: u32,
    graph: u8,
    node: u32,
}

impl Ord for WorldOpen {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .cmp(&self.f)
            .then(other.graph.cmp(&self.graph))
            .then(other.node.cmp(&self.node))
    }
}

impl PartialOrd for WorldOpen {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The path along `walked` to the goal `to`, smoothed, and whether the
/// walking path ends short of it ([`END_HOP_M`]). A goal that far off is
/// kept out of the smoothing, which would pull the walked points off
/// their ground toward it.
fn to_goal(mut walked: Vec<Point>, to: [f32; 2]) -> (Vec<Point>, bool) {
    let Some(end) = walked.last().copied() else {
        return (walked, false);
    };
    let off = dist2(&end, &[to[0], to[1], 0.0]);
    let goal = [to[0], to[1], end[2]];
    if off > END_HOP_M {
        let mut points = smooth(&walked);
        points.push(goal);
        return (points, true);
    }
    if off > 1.0 {
        walked.push(goal);
    }
    (smooth(&walked), false)
}

/// Takes the corners off the node-to-node zigzag: twice a light moving
/// average over the inner points, then drops points that lie within half
/// a metre of the line through their neighbours. The ends stay.
pub fn smooth(points: &[Point]) -> Vec<Point> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut p = points.to_vec();
    for _ in 0..2 {
        let q = p.clone();
        for i in 1..p.len() - 1 {
            for k in 0..3 {
                p[i][k] = 0.25 * q[i - 1][k] + 0.5 * q[i][k] + 0.25 * q[i + 1][k];
            }
        }
    }
    let mut out = vec![p[0]];
    for i in 1..p.len() - 1 {
        let a = *out.last().unwrap();
        let (b, c) = (p[i], p[i + 1]);
        // Distance of b from the line a-c (horizontal) and its height.
        let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        let off = if len < 1e-3 {
            dist2(&a, &b)
        } else {
            ((b[0] - a[0]) * dy - (b[1] - a[1]) * dx).abs() / len
        };
        let t = if len < 1e-3 {
            0.0
        } else {
            (((b[0] - a[0]) * dx + (b[1] - a[1]) * dy) / (len * len)).clamp(0.0, 1.0)
        };
        let h = a[2] + t * (c[2] - a[2]);
        if off > 0.5 || (b[2] - h).abs() > 1.0 {
            out.push(b);
        }
    }
    out.push(*p.last().unwrap());
    out
}

fn zigzag(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

fn unzigzag(v: u64) -> i64 {
    (v >> 1) as i64 ^ -((v & 1) as i64)
}

fn put_var(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn fnv(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &c in b {
        h = (h ^ c as u64).wrapping_mul(0x100000001b3);
    }
    h
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn u32(&mut self) -> Result<u32, String> {
        let v = self
            .b
            .get(self.at..self.at + 4)
            .ok_or("path graph truncated")?;
        self.at += 4;
        Ok(u32::from_le_bytes(v.try_into().unwrap()))
    }

    fn var(&mut self) -> Result<u64, String> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let c = *self.b.get(self.at).ok_or("path graph truncated")?;
            self.at += 1;
            v |= ((c & 0x7F) as u64) << shift;
            if c & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err("path graph number too long".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid of nodes `step` metres apart, `w` by `h`, joined to their
    /// four neighbours, with the cells in `walls` left out.
    fn grid(w: usize, h: usize, step: f32, walls: &[(usize, usize)]) -> (Graph, Vec<Option<u32>>) {
        let mut b = GraphBuilder::default();
        let mut id = vec![None; w * h];
        for y in 0..h {
            for x in 0..w {
                if !walls.contains(&(x, y)) {
                    id[y * w + x] = Some(b.add_node([x as f32 * step, y as f32 * step, 0.0]));
                }
            }
        }
        for y in 0..h {
            for x in 0..w {
                let Some(a) = id[y * w + x] else { continue };
                if x + 1 < w
                    && let Some(c) = id[y * w + x + 1]
                {
                    b.add_two_way(a, c);
                }
                if y + 1 < h
                    && let Some(c) = id[(y + 1) * w + x]
                {
                    b.add_two_way(a, c);
                }
            }
        }
        (b.finish(MapName::Overworld), id)
    }

    /// A ledge 20 m high and the ground 17 m under it, 8 m out: a drop
    /// that hurts (about 35 %). Beside it a ramp down from the ledge to
    /// the ground, out `out` metres and back, in steps of 4 m.
    fn ledge(out: f32) -> (Graph, u32, u32) {
        let mut b = GraphBuilder::default();
        let top = b.add_node([0.0, 0.0, 20.0]);
        let bottom = b.add_node([8.0, 0.0, 3.0]);
        b.add_edge(top, bottom);
        let turn = [0.0, out];
        let legs = [([0.0, 0.0], turn), (turn, [8.0, 0.0])];
        let len: f32 = legs
            .iter()
            .map(|(a, c)| (c[0] - a[0]).hypot(c[1] - a[1]))
            .sum();
        let mut prev = top;
        let mut walked = 0.0;
        for (a, c) in legs {
            let l = (c[0] - a[0]).hypot(c[1] - a[1]);
            let n = (l / 4.0).ceil() as usize;
            for k in 1..=n {
                let t = k as f32 / n as f32;
                walked += l / n as f32;
                let h = 20.0 - 17.0 * walked / len;
                let node = if (t - 1.0).abs() < 1e-6 && c == [8.0, 0.0] {
                    bottom
                } else {
                    b.add_node([a[0] + t * (c[0] - a[0]), a[1] + t * (c[1] - a[1]), h])
                };
                b.add_two_way(prev, node);
                prev = node;
            }
        }
        let mut g = b.finish(MapName::Overworld);
        g.set_falls(&[(top, bottom, 17.0)]);
        (g, top, bottom)
    }

    #[test]
    fn a_safe_way_round_wins_over_a_drop_that_hurts_when_not_much_longer() {
        // 60 m round against 8 m and 35 % of health: round.
        let (g, top, bottom) = ledge(30.0);
        let to = g.position(bottom);
        let f = g
            .find(g.position(top), true, [to[0], to[1]], Some(to[2]))
            .unwrap();
        assert!(f.notes.is_empty(), "{:?}", f.notes);
        assert!(f.length_m > 50.0);
        // 300 m round: the drop, named with its fall and its cost.
        let (g, top, _) = ledge(150.0);
        let f = g
            .find(g.position(top), true, [to[0], to[1]], Some(to[2]))
            .unwrap();
        assert_eq!(
            f.notes,
            vec![WayNote {
                kind: NoteKind::Drop,
                at: g.position(top),
                down_m: 17.0,
                hp_pct: 35,
            }]
        );
        assert!(f.length_m < 20.0);
        // Without the fall noted (a build from before stage 61) the drop
        // is a way like any other.
        let (mut g, top, _) = ledge(30.0);
        g.set_falls(&[]);
        let f = g
            .find(g.position(top), true, [to[0], to[1]], Some(to[2]))
            .unwrap();
        assert!(f.notes.is_empty() && f.length_m < 20.0);
    }

    #[test]
    fn a_ladder_on_a_path_is_named_up_or_down() {
        let mut b = GraphBuilder::default();
        let foot = b.add_node([0.0, 0.0, 0.0]);
        let top = b.add_node([1.0, 0.0, 30.0]);
        let edge = b.add_node([9.0, 0.0, 30.0]);
        b.add_two_way(foot, top);
        b.add_two_way(top, edge);
        let mut g = b.finish(MapName::Overworld);
        g.set_climbs(&[(foot, top, NoteKind::Ladder)]);
        // Kept when the falls are set after it.
        g.set_falls(&[]);
        let up = g
            .find(g.position(foot), true, [9.0, 0.0], Some(30.0))
            .unwrap();
        assert_eq!(up.notes.len(), 1);
        assert_eq!(up.notes[0].kind, NoteKind::Ladder);
        assert_eq!(up.notes[0].down_m, -30.0);
        assert_eq!(up.notes[0].hp_pct, 0);
        let down = g
            .find(g.position(edge), true, [0.0, 0.0], Some(0.0))
            .unwrap();
        assert_eq!(down.notes[0].down_m, 30.0);
        // An edge the graph does not hold is no ladder.
        g.set_climbs(&[(foot, edge, NoteKind::Ladder)]);
        let up = g
            .find(g.position(foot), true, [9.0, 0.0], Some(30.0))
            .unwrap();
        assert!(up.notes.is_empty());
    }

    /// A hill and a cave under it: a row of land nodes 8 m apart at
    /// height 50 (nodes 0..10), a row of cave nodes right under them at
    /// height 30 (nodes 10..20), joined at the west end (the mouth).
    fn hill_and_cave() -> Graph {
        let mut b = GraphBuilder::default();
        for h in [50.0, 30.0] {
            for x in 0..10 {
                b.add_node([x as f32 * 8.0, 0.0, h]);
            }
        }
        for row in [0u32, 10] {
            for x in 0..9 {
                b.add_two_way(row + x, row + x + 1);
            }
        }
        b.add_two_way(0, 10);
        let mut g = b.finish(MapName::Overworld);
        g.set_inside(vec![[10, 20]]);
        g
    }

    #[test]
    fn a_waypoint_without_a_height_never_ends_in_a_dungeon() {
        let g = hill_and_cave();
        assert!(g.is_inside(10) && g.is_inside(19) && !g.is_inside(9) && !g.is_inside(20));
        // From the land, a click on the hill's far end: the hill, though
        // the player stands lower than the cave (the old rule took the
        // floor nearest the player's height).
        let f = g.find([0.0, 0.0, 20.0], true, [72.0, 0.0], None).unwrap();
        assert_eq!(f.points.last().unwrap()[2], 50.0);
        // The same place with the cave's height (an item in it): the
        // cave, through its mouth.
        let f = g
            .find([40.0, 0.0, 50.0], true, [72.0, 0.0], Some(30.0))
            .unwrap();
        assert_eq!(f.points.last().unwrap()[2], 30.0);
        // Back to the mouth, down and along the cave (the corners are
        // smoothed): far more than the 20 m straight down.
        assert!(f.length_m > 100.0, "{}", f.length_m);
        // From inside (the player's height says so) out to a click on
        // the hill.
        let f = g.find([72.0, 0.0, 30.0], true, [40.0, 0.0], None).unwrap();
        assert_eq!(f.points.last().unwrap()[2], 50.0);
        assert!(f.length_m > 100.0, "{}", f.length_m);
        // A start without a height (a route's waypoint clicked on the
        // map) is on the land too.
        let f = g.find([72.0, 0.0, 0.0], false, [0.0, 0.0], None).unwrap();
        assert!(f.points.iter().all(|p| p[2] == 50.0), "{:?}", f.points);
        // Without the dungeons marked, the cave is ground like any other.
        let mut plain = hill_and_cave();
        plain.set_inside(Vec::new());
        let f = plain
            .find([0.0, 0.0, 20.0], true, [72.0, 0.0], None)
            .unwrap();
        assert_eq!(f.points.last().unwrap()[2], 30.0);
    }

    #[test]
    fn straight_on_open_ground() {
        let (g, _) = grid(20, 20, 8.0, &[]);
        let f = g.find([0.0, 0.0, 0.0], true, [152.0, 0.0], None).unwrap();
        assert!((f.length_m - 152.0).abs() < 0.5, "{}", f.length_m);
        // Smoothing keeps only the ends of a straight line.
        assert_eq!(f.points.len(), 2);
    }

    #[test]
    fn goes_around_a_wall() {
        // A wall across x = 5 except at the bottom row.
        let walls: Vec<(usize, usize)> = (0..9).map(|y| (5, y)).collect();
        let (g, _) = grid(10, 10, 8.0, &walls);
        let f = g.find([0.0, 0.0, 0.0], true, [72.0, 0.0], None).unwrap();
        // Down to row 9, across and back up: at least 72 + 2·72 m.
        assert!(f.length_m > 180.0, "{}", f.length_m);
        assert!(f.points.iter().any(|p| p[1] > 60.0));
        // No point inside the wall's column above the gap.
        assert!(
            !f.points
                .iter()
                .any(|p| (p[0] - 40.0).abs() < 2.0 && p[1] < 60.0)
        );
    }

    #[test]
    fn unreachable_and_off_mesh() {
        // A full wall: two pieces.
        let walls: Vec<(usize, usize)> = (0..10).map(|y| (5, y)).collect();
        let (g, _) = grid(10, 10, 8.0, &walls);
        assert_eq!(
            g.find([0.0, 0.0, 0.0], true, [72.0, 0.0], None),
            Err(NoPath::Unreachable)
        );
        assert_eq!(
            g.find([1000.0, 1000.0, 0.0], true, [0.0, 0.0], None),
            Err(NoPath::StartOffMesh)
        );
    }

    #[test]
    fn a_waypoint_off_the_mesh_ends_in_a_straight_line() {
        let (g, _) = grid(5, 5, 8.0, &[]);
        let f = g
            .find([0.0, 0.0, 0.0], true, [32.0 + 50.0, 0.0], None)
            .unwrap();
        assert_eq!(*f.points.last().unwrap(), [82.0, 0.0, 0.0]);
        assert!((f.length_m - 82.0).abs() < 0.5);
        // Far off: the walking path ends on the ground, the last point of
        // it not pulled toward the waypoint.
        assert!(f.ends_short);
        assert_eq!(f.points[f.points.len() - 2], [32.0, 0.0, 0.0]);
        // A few metres off the ground counts as reached.
        let near = g
            .find([0.0, 0.0, 0.0], true, [32.0 + 6.0, 0.0], None)
            .unwrap();
        assert!(!near.ends_short);
    }

    #[test]
    fn one_way_edges_are_kept() {
        // A ledge: 0 -> 1 only.
        let mut b = GraphBuilder::default();
        let n0 = b.add_node([0.0, 0.0, 10.0]);
        let n1 = b.add_node([10.0, 0.0, 0.0]);
        b.add_edge(n0, n1);
        let g = b.finish(MapName::Overworld);
        assert!(g.find([0.0, 0.0, 10.0], true, [10.0, 0.0], None).is_ok());
        assert_eq!(
            g.find([10.0, 0.0, 0.0], true, [0.0, 0.0], None),
            Err(NoPath::Unreachable)
        );
    }

    #[test]
    fn the_player_starts_on_the_floor_at_their_height() {
        // Two floors at the same place: 0 m and 20 m, joined far away.
        let mut b = GraphBuilder::default();
        let low: Vec<u32> = (0..10)
            .map(|i| b.add_node([i as f32 * 8.0, 0.0, 0.0]))
            .collect();
        let high: Vec<u32> = (0..10)
            .map(|i| b.add_node([i as f32 * 8.0, 0.0, 20.0]))
            .collect();
        for i in 0..9 {
            b.add_two_way(low[i], low[i + 1]);
            b.add_two_way(high[i], high[i + 1]);
        }
        let stair = b.add_node([80.0, 8.0, 10.0]);
        b.add_two_way(low[9], stair);
        b.add_two_way(high[9], stair);
        let g = b.finish(MapName::Overworld);
        // From the upper floor at x = 0 to x = 8 on... the same floor: short.
        let up = g.find([0.0, 0.0, 20.0], true, [8.0, 0.0], None).unwrap();
        assert!(up.length_m < 10.0, "{}", up.length_m);
        assert!(up.points.iter().all(|p| p[2] > 19.0));
    }

    #[test]
    fn a_floor_far_under_the_player_is_no_start() {
        // A hall at 400 m with no way out, and an arena 900 m under it.
        let mut b = GraphBuilder::default();
        let hall: Vec<u32> = (0..5)
            .map(|i| b.add_node([i as f32 * 8.0, 0.0, 400.0]))
            .collect();
        let arena: Vec<u32> = (0..10)
            .map(|i| b.add_node([i as f32 * 8.0, 0.0, -500.0]))
            .collect();
        for w in hall.windows(2).chain(arena.windows(2)) {
            b.add_two_way(w[0], w[1]);
        }
        let g = b.finish(MapName::Overworld);
        // From the hall the arena is out of reach: no start down there.
        let r = g.find([0.0, 0.0, 400.0], true, [72.0, 0.0], Some(-500.0));
        assert_eq!(r.err(), Some(NoPath::Unreachable));
        // Without the player's height the nearest ground is still taken.
        assert!(
            g.find([0.0, 0.0, 0.0], false, [72.0, 0.0], Some(-500.0))
                .is_ok()
        );
    }

    /// A wall 40 m high along y = 0: the land on top (height 40, y < 0)
    /// and at its foot (height 0, y > 0), joined by a slope far to the
    /// east. A door in the wall's foot at pixel (40, 1).
    fn wall() -> Graph {
        let mut b = GraphBuilder::default();
        let (w, rows) = (40usize, 6usize);
        let mut id = vec![vec![0u32; w]; rows * 2];
        for (r, row) in id.iter_mut().enumerate() {
            // Rows 0..6 on top (y = -44 .. -4), rows 6..12 below (y = 4 .. 44).
            let (y, h) = if r < rows {
                (-44.0 + r as f32 * 8.0, 40.0)
            } else {
                (4.0 + (r - rows) as f32 * 8.0, 0.0)
            };
            for (x, n) in row.iter_mut().enumerate() {
                *n = b.add_node([x as f32 * 8.0, y, h]);
            }
        }
        for r in 0..rows * 2 {
            for x in 0..w {
                if x + 1 < w {
                    b.add_two_way(id[r][x], id[r][x + 1]);
                }
                // Not across the wall, except at the east end (the slope).
                if r + 1 < rows * 2 && (r + 1 != rows || x == w - 1) {
                    b.add_two_way(id[r][x], id[r + 1][x]);
                }
            }
        }
        b.finish(MapName::Overworld)
    }

    #[test]
    fn a_waypoint_with_a_height_ends_on_its_floor_from_above_and_below() {
        let g = wall();
        let door = [40.0, 1.0];
        // Standing on top of the wall right above the door. Without the
        // door's height the path ends on top, a few metres away...
        let top = [40.0, -4.0, 40.0];
        let f = g.find(top, true, door, None).unwrap();
        assert!(f.length_m < 10.0, "{}", f.length_m);
        assert!(f.points.iter().all(|p| p[2] > 39.0));
        // ...with it, it goes around by the slope and ends at the foot.
        let f = g.find(top, true, door, Some(0.5)).unwrap();
        assert!(f.length_m > 500.0, "{}", f.length_m);
        let end = f.points[f.points.len() - 2];
        assert!(end[2] < 1.0 && end[1] > 0.0, "{end:?}");
        assert_eq!(*f.points.last().unwrap(), [40.0, 1.0, 0.0]);
        // From the foot: short, and it stays below, with or without.
        let foot = [80.0, 12.0, 0.0];
        for h in [None, Some(0.5)] {
            let f = g.find(foot, true, door, h).unwrap();
            assert!(f.length_m < 60.0, "{}", f.length_m);
            assert!(f.points.iter().all(|p| p[2] < 1.0));
        }
        // A waypoint on top, asked for from the foot: up the slope.
        let f = g.find(foot, true, [40.0, -2.0], Some(40.0)).unwrap();
        assert!(f.length_m > 400.0 && f.points[f.points.len() - 2][2] > 39.0);
        // A height between the floors takes the nearer floor; a height
        // far below everything still ends on the lowest ground there.
        let f = g.find(foot, true, door, Some(-30.0)).unwrap();
        assert!(f.points.iter().all(|p| p[2] < 1.0));
    }

    #[test]
    fn a_floor_cut_off_from_the_player_is_not_swapped_for_another() {
        // Two floors with no way between them: a waypoint on the upper
        // one is not reachable from the lower one, and the path does not
        // end under it instead.
        let mut b = GraphBuilder::default();
        let low: Vec<u32> = (0..10)
            .map(|i| b.add_node([i as f32 * 8.0, 0.0, 0.0]))
            .collect();
        let high: Vec<u32> = (0..10)
            .map(|i| b.add_node([i as f32 * 8.0, 0.0, 30.0]))
            .collect();
        for i in 0..9 {
            b.add_two_way(low[i], low[i + 1]);
            b.add_two_way(high[i], high[i + 1]);
        }
        let g = b.finish(MapName::Overworld);
        let (lower, upper) = (g.comp[low[0] as usize], g.comp[high[0] as usize]);
        assert_eq!(g.goal_in(lower, [40.0, 0.0], Some(30.0), 0.0), None);
        assert_eq!(
            g.goal_in(upper, [40.0, 0.0], Some(30.0), 0.0),
            Some(high[5])
        );
        assert_eq!(g.goal_in(lower, [40.0, 0.0], Some(1.0), 0.0), Some(low[5]));
        // Without a height each floor ends under or over the point.
        assert_eq!(g.goal_in(lower, [40.0, 0.0], None, 0.0), Some(low[5]));
        assert_eq!(g.goal_in(upper, [40.0, 0.0], None, 0.0), Some(high[5]));
    }

    #[test]
    fn graphs_are_joined_at_their_connections() {
        // The surface: a row at height 100. Below: two rows at -300 that
        // do not touch (two caves). A lift joins the surface and cave A,
        // a one-way gate cave A and cave B.
        let row = |map, x0: f32, h: f32, n: usize| {
            let mut b = GraphBuilder::default();
            let ids: Vec<u32> = (0..n)
                .map(|i| b.add_node([x0 + i as f32 * 8.0, 0.0, h]))
                .collect();
            for w in ids.windows(2) {
                b.add_two_way(w[0], w[1]);
            }
            (b, map)
        };
        let (surface, _) = row(MapName::Overworld, 0.0, 100.0, 50);
        let (mut caves, _) = row(MapName::Underground, 0.0, -300.0, 20);
        let far: Vec<u32> = (0..20)
            .map(|i| caves.add_node([1000.0 + i as f32 * 8.0, 0.0, -300.0]))
            .collect();
        for w in far.windows(2) {
            caves.add_two_way(w[0], w[1]);
        }
        let end = |map, x: f32, h: f32| LinkEnd {
            map,
            at: [x, 0.0, h],
        };
        let links = vec![
            Link {
                kind: LinkKind::Lift,
                from: end(MapName::Overworld, 200.0, 101.0),
                to: end(MapName::Underground, 8.0, -300.0),
                two_way: true,
                needs: None,
                entity: 10,
                name: None,
            },
            Link {
                kind: LinkKind::Portal,
                from: end(MapName::Underground, 152.0, -300.0),
                to: end(MapName::Underground, 1000.0, -300.0),
                two_way: false,
                needs: Some("a key".into()),
                entity: 11,
                name: None,
            },
            // No ground near it: left out.
            Link {
                kind: LinkKind::Lift,
                from: end(MapName::Overworld, 5000.0, 100.0),
                to: end(MapName::Underground, 8.0, -300.0),
                two_way: true,
                needs: None,
                entity: 12,
                name: None,
            },
        ];
        let w = World::new(
            vec![
                Arc::new(surface.finish(MapName::Overworld)),
                Arc::new(caves.finish(MapName::Underground)),
            ],
            &links,
        );
        assert_eq!((w.placed(), w.unplaced), (2, 1));
        // Surface to cave B: lift, then the gate.
        let r = w
            .find(
                MapName::Overworld,
                [0.0, 0.0, 100.0],
                true,
                MapName::Underground,
                [1080.0, 0.0],
                Some(-300.0),
            )
            .unwrap();
        assert_eq!(r.parts.len(), 3);
        assert_eq!(
            r.via.iter().map(|v| v.kind).collect::<Vec<_>>(),
            [LinkKind::Lift, LinkKind::Portal]
        );
        assert_eq!(r.via[1].needs.as_deref(), Some("a key"));
        assert_eq!(
            r.parts.iter().map(|p| p.map).collect::<Vec<_>>(),
            [
                MapName::Overworld,
                MapName::Underground,
                MapName::Underground
            ]
        );
        // 200 to the lift, 144 through cave A, 80 in cave B.
        assert!((r.length_m - 424.0).abs() < 6.0, "{}", r.length_m);
        assert_eq!(r.parts[0].points.last().unwrap()[0], 200.0);
        assert_eq!(r.parts[1].points[0], [8.0, 0.0, -300.0]);
        // Cave B back to the surface: the gate is one-way.
        assert_eq!(
            w.find(
                MapName::Underground,
                [1040.0, 0.0, -300.0],
                true,
                MapName::Overworld,
                [0.0, 0.0],
                None
            ),
            Err(NoPath::Unreachable)
        );
        // Cave A to the surface: the lift up.
        let r = w
            .find(
                MapName::Underground,
                [80.0, 0.0, -300.0],
                true,
                MapName::Overworld,
                [0.0, 0.0],
                None,
            )
            .unwrap();
        assert!(r.via[0].back);
        assert!((r.length_m - 272.0).abs() < 6.0, "{}", r.length_m);
        // No ground under the player.
        assert_eq!(
            w.find(
                MapName::Overworld,
                [9000.0, 0.0, 0.0],
                true,
                MapName::Underground,
                [0.0, 0.0],
                None
            ),
            Err(NoPath::StartOffMesh)
        );
    }

    /// A row of nodes 8 m apart along x, joined both ways.
    fn spring_row(b: &mut GraphBuilder, x0: f32, y: f32, h: f32, n: usize) -> Vec<u32> {
        let ids: Vec<u32> = (0..n)
            .map(|i| b.add_node([x0 + i as f32 * 8.0, y, h]))
            .collect();
        for w in ids.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        ids
    }

    /// The ground with a spring at its west end, a ledge 30 m up beside
    /// it, a wall 70 m up on the other side, and what is no ledge: a
    /// bump, a scrap of ground, the slope the spring stands on.
    fn spring_cliff() -> (Graph, Spring) {
        let mut b = GraphBuilder::default();
        let ground = spring_row(&mut b, 0.0, 0.0, 0.0, 26);
        spring_row(&mut b, 0.0, 16.0, 30.0, 8);
        spring_row(&mut b, 0.0, -16.0, 70.0, 8);
        spring_row(&mut b, 0.0, 8.0, 4.0, 8);
        spring_row(&mut b, 0.0, 24.0, 25.0, 3);
        // The slope: joined to the ground beside the foot.
        let slope = spring_row(&mut b, 8.0, -8.0, 14.0, 8);
        b.add_two_way(ground[1], slope[0]);
        let spring = Spring {
            map: MapName::Overworld,
            at: [0.0, 0.0, 0.0],
            rise: 20.0,
            fall: Some(SpringFall {
                at: [0.0, 0.0],
                radius: 10.0,
                top: 75.0,
            }),
            sealed: false,
            tops: Vec::new(),
        };
        (b.finish(MapName::Overworld), spring)
    }

    #[test]
    fn a_spring_finds_the_ledges_above_it() {
        let (g, spring) = spring_cliff();
        let mut springs = vec![
            spring.clone(),
            // Another map's: left as it is.
            Spring {
                map: MapName::Underground,
                ..spring.clone()
            },
            // No ground under it.
            Spring {
                at: [5000.0, 0.0, 0.0],
                ..spring.clone()
            },
        ];
        g.place_springs(&mut springs);
        // The ledge the jump reaches (and a fall from is safe), then the
        // wall too high for the jump, beside the safe fall: down only.
        assert_eq!(
            springs[0].tops,
            [
                SpringTop {
                    at: [0.0, 16.0, 30.0],
                    up: true,
                    down: true
                },
                SpringTop {
                    at: [0.0, -16.0, 70.0],
                    up: false,
                    down: true
                },
            ]
        );
        assert!(springs[1].tops.is_empty() && springs[2].tops.is_empty());
        let links = springs[0].links();
        assert_eq!(links.len(), 2);
        assert!(links.iter().all(|l| l.kind == LinkKind::Spring));
        assert!(links[0].two_way && links[0].from.at == [0.0, 0.0, 0.0]);
        // One way: from the wall into the wind.
        assert!(!links[1].two_way);
        assert_eq!(
            (links[1].from.at, links[1].to.at),
            ([0.0, -16.0, 70.0], [0.0, 0.0, 0.0])
        );
        assert!(links.iter().all(|l| l.needs.is_none()));
        // Without the space of the safe fall: the way up only.
        let mut up_only = vec![Spring {
            fall: None,
            ..spring.clone()
        }];
        g.place_springs(&mut up_only);
        assert_eq!(
            up_only[0].tops,
            [SpringTop {
                at: [0.0, 16.0, 30.0],
                up: true,
                down: false
            }]
        );
        assert!(!up_only[0].links()[0].two_way);
        // A small dungeon's ground under the land is no ledge.
        let (mut g, spring) = spring_cliff();
        g.set_inside(vec![[26, 34]]);
        let mut springs = vec![spring];
        g.place_springs(&mut springs);
        assert_eq!(springs[0].tops.len(), 1);
        assert_eq!(springs[0].tops[0].at, [0.0, -16.0, 70.0]);
    }

    #[test]
    fn a_route_takes_a_spring_up_and_down() {
        use MapName::Overworld as O;
        let (g, spring) = spring_cliff();
        let mut springs = vec![spring];
        g.place_springs(&mut springs);
        let g = Arc::new(g);
        let w = World::new(vec![g.clone()], &springs[0].links());
        assert_eq!((w.placed(), w.unplaced), (2, 0));
        let kinds = |r: &Route| r.via.iter().map(|v| (v.kind, v.back)).collect::<Vec<_>>();
        // Up to the ledge: there is no walk.
        assert!(
            g.find([96.0, 0.0, 0.0], true, [40.0, 16.0], Some(30.0))
                .is_err()
        );
        let up = w
            .find(O, [96.0, 0.0, 0.0], true, O, [40.0, 16.0], Some(30.0))
            .unwrap();
        assert_eq!(kinds(&up), [(LinkKind::Spring, false)]);
        assert!(up.via[0].needs.is_none());
        assert!((up.length_m - 136.0).abs() < 4.0, "{}", up.length_m);
        // Down from it: the same spring, the other way.
        let down = w
            .find(O, [40.0, 16.0, 30.0], true, O, [96.0, 0.0], Some(0.0))
            .unwrap();
        assert_eq!(kinds(&down), [(LinkKind::Spring, true)]);
        // Off the high wall into the wind; never up to it.
        let off = w
            .find(O, [40.0, -16.0, 70.0], true, O, [96.0, 0.0], Some(0.0))
            .unwrap();
        assert_eq!(kinds(&off), [(LinkKind::Spring, false)]);
        assert_eq!(off.via[0].from.at, [0.0, -16.0, 70.0]);
        assert_eq!(
            w.find(O, [96.0, 0.0, 0.0], true, O, [40.0, -16.0], Some(70.0)),
            Err(NoPath::Unreachable)
        );
        // A sealed one: the same ways, each needing its cairn broken.
        springs[0].sealed = true;
        let w = World::new(vec![g.clone()], &springs[0].links());
        for (from, to) in [
            ([96.0, 0.0, 0.0], [40.0, 16.0, 30.0]),
            ([40.0, 16.0, 30.0], [96.0, 0.0, 0.0]),
            ([40.0, -16.0, 70.0], [96.0, 0.0, 0.0]),
        ] {
            let r = w
                .find(O, from, true, O, [to[0], to[1]], Some(to[2]))
                .unwrap();
            assert_eq!(r.via.len(), 1);
            assert_eq!(r.via[0].needs.as_deref(), Some(SPRING_SEALED_NEEDS));
        }
    }

    #[test]
    fn a_spring_is_taken_where_it_saves_the_walk_around() {
        use MapName::Overworld as O;
        // A plateau over the ground, joined to it 800 m east: the walk
        // up is 1.5 km around, the spring at the west end is at hand.
        let mut b = GraphBuilder::default();
        let ground = spring_row(&mut b, 0.0, 0.0, 0.0, 100);
        let plateau = spring_row(&mut b, 0.0, 16.0, 30.0, 100);
        b.add_two_way(ground[99], plateau[99]);
        let g = Arc::new(b.finish(O));
        let mut springs = vec![Spring {
            map: O,
            at: [0.0, 0.0, 0.0],
            rise: 30.0,
            fall: Some(SpringFall {
                at: [0.0, 0.0],
                radius: 10.0,
                top: 32.0,
            }),
            sealed: false,
            tops: Vec::new(),
        }];
        g.place_springs(&mut springs);
        assert_eq!(springs[0].tops.len(), 1);
        assert!(springs[0].tops[0].up && springs[0].tops[0].down);
        let w = World::new(vec![g.clone()], &springs[0].links());
        let walk = |from: Point, to: Point| {
            g.find(from, true, [to[0], to[1]], Some(to[2]))
                .unwrap()
                .length_m
        };
        let cut = |w: &World, from: Point, to: Point| {
            w.shortcut(O, from, true, [to[0], to[1]], Some(to[2]), walk(from, to))
        };
        // Up beside the spring, and down.
        let (low, high) = ([40.0, 0.0, 0.0], [40.0, 16.0, 30.0]);
        assert!(walk(low, high) > 1400.0);
        let up = cut(&w, low, high).unwrap();
        assert_eq!(up.via.len(), 1);
        assert_eq!((up.via[0].kind, up.via[0].back), (LinkKind::Spring, false));
        assert!((up.length_m - 80.0).abs() < 6.0, "{}", up.length_m);
        let down = cut(&w, high, low).unwrap();
        assert!(down.via[0].back);
        // Near the join the walk is the way: no search, no spring.
        assert!(cut(&w, [760.0, 0.0, 0.0], [760.0, 16.0, 30.0]).is_none());
        let r = w
            .find(O, [760.0, 0.0, 0.0], true, O, [760.0, 16.0], Some(30.0))
            .unwrap();
        assert!(r.via.is_empty());
        // A sealed spring is no short cut: the walk needs nothing.
        springs[0].sealed = true;
        let w = World::new(vec![g.clone()], &springs[0].links());
        assert!(cut(&w, low, high).is_none());
    }

    #[test]
    fn a_way_without_a_need_is_taken_before_a_shorter_one_with_a_need() {
        // The surface in two parts that do not touch (a plateau behind a
        // cliff), and a long cave below. Up the cliff: a lift that needs
        // a medallion (short), or down a well, through the cave and up a
        // free lift (long).
        let row = |b: &mut GraphBuilder, x0: f32, h: f32, n: usize| {
            let ids: Vec<u32> = (0..n)
                .map(|i| b.add_node([x0 + i as f32 * 8.0, 0.0, h]))
                .collect();
            for w in ids.windows(2) {
                b.add_two_way(w[0], w[1]);
            }
        };
        let world = |links: &[Link]| {
            let mut surface = GraphBuilder::default();
            row(&mut surface, 0.0, 100.0, 26);
            row(&mut surface, 1000.0, 300.0, 26);
            let mut cave = GraphBuilder::default();
            row(&mut cave, 0.0, -300.0, 200);
            World::new(
                vec![
                    Arc::new(surface.finish(MapName::Overworld)),
                    Arc::new(cave.finish(MapName::Underground)),
                ],
                links,
            )
        };
        let link =
            |kind, from: (MapName, f32, f32), to: (MapName, f32, f32), needs: Option<&str>| Link {
                kind,
                from: LinkEnd {
                    map: from.0,
                    at: [from.1, 0.0, from.2],
                },
                to: LinkEnd {
                    map: to.0,
                    at: [to.1, 0.0, to.2],
                },
                two_way: true,
                needs: needs.map(str::to_string),
                entity: 0,
                name: needs.map(|_| "the grand lift".to_string()),
            };
        use MapName::{Overworld as O, Underground as U};
        let grand = link(
            LinkKind::Lift,
            (O, 1000.0, 300.0),
            (O, 200.0, 100.0),
            Some("a medallion"),
        );
        let well = link(LinkKind::Lift, (O, 0.0, 100.0), (U, 0.0, -300.0), None);
        let up = link(
            LinkKind::Lift,
            (O, 1200.0, 300.0),
            (U, 1592.0, -300.0),
            None,
        );
        let find = |w: &World| {
            w.find(O, [100.0, 0.0, 100.0], true, O, [1100.0, 0.0], Some(300.0))
                .unwrap()
        };
        // Both ways open: the free one, though it is 1.8 km for 200 m.
        let w = world(&[grand.clone(), well.clone(), up.clone()]);
        let r = find(&w);
        assert!(r.via.iter().all(|v| v.needs.is_none()), "{:?}", r.via);
        assert_eq!(r.parts.iter().map(|p| p.map).collect::<Vec<_>>(), [O, U, O]);
        assert!((r.length_m - 1792.0).abs() < 10.0, "{}", r.length_m);
        // The way back the same.
        let back = w
            .find(O, [1100.0, 0.0, 300.0], true, O, [100.0, 0.0], Some(100.0))
            .unwrap();
        assert!(back.via.iter().all(|v| v.needs.is_none()));
        // Only the lift with the need: it is taken, and says what it
        // needs and what it is called; its need is not part of the
        // path's length.
        let w = world(&[grand.clone(), well.clone()]);
        let r = find(&w);
        assert_eq!(r.via.len(), 1);
        assert_eq!(r.via[0].needs.as_deref(), Some("a medallion"));
        assert_eq!(r.via[0].name.as_deref(), Some("the grand lift"));
        assert!((r.length_m - 200.0).abs() < 10.0, "{}", r.length_m);
        // Two ways that both need something: the one with fewer needs,
        // though it is longer. (The cave's lift now needs a key, the
        // well too: two needs against the grand lift's one.)
        let mut well2 = well.clone();
        well2.needs = Some("a key".into());
        let mut up2 = up.clone();
        up2.needs = Some("a key".into());
        let mut grand_far = grand.clone();
        // The grand lift's foot far off: walked to, 200 m against 100.
        grand_far.to.at[0] = 0.0;
        let w = world(&[grand_far, well2, up2]);
        let r = find(&w);
        assert_eq!(r.via.len(), 1);
        assert_eq!(r.via[0].needs.as_deref(), Some("a medallion"));
    }

    #[test]
    fn a_connection_into_ground_no_navmesh_covers_takes_the_nearest_ground() {
        // Below, a cave floor 90 m from where the coffin lets out (the
        // tunnel between has no navmesh), and a second floor 300 m off.
        let mut top = GraphBuilder::default();
        let a: Vec<u32> = (0..10)
            .map(|i| top.add_node([i as f32 * 8.0, 0.0, 0.0]))
            .collect();
        for w in a.windows(2) {
            top.add_two_way(w[0], w[1]);
        }
        let mut cave = GraphBuilder::default();
        let b: Vec<u32> = (0..10)
            .map(|i| cave.add_node([1090.0 + i as f32 * 8.0, 0.0, -100.0]))
            .collect();
        for w in b.windows(2) {
            cave.add_two_way(w[0], w[1]);
        }
        let end = |map, x: f32, h: f32| LinkEnd {
            map,
            at: [x, 0.0, h],
        };
        let link = |to_x: f32, to_h: f32, entity| Link {
            kind: LinkKind::Coffin,
            from: end(MapName::Overworld, 72.0, 0.0),
            to: end(MapName::Underground, to_x, to_h),
            two_way: false,
            needs: None,
            entity,
            name: None,
        };
        let links = vec![
            // 90 m from the cave floor, 8 m above it: taken.
            link(1000.0, -92.0, 1),
            // 300 m from any ground: left out.
            link(700.0, -100.0, 2),
            // Near enough, but 40 m above the floor: left out.
            link(1080.0, -60.0, 3),
            // Both ends on the same ground: joins nothing.
            Link {
                kind: LinkKind::Portal,
                from: end(MapName::Overworld, 40.0, 0.0),
                to: end(MapName::Overworld, 41.0, 0.0),
                two_way: false,
                needs: None,
                entity: 4,
                name: None,
            },
        ];
        let w = World::new(
            vec![
                Arc::new(top.finish(MapName::Overworld)),
                Arc::new(cave.finish(MapName::Underground)),
            ],
            &links,
        );
        assert_eq!((w.placed(), w.unplaced), (1, 3));
        assert!(w.is_placed(0) && !w.is_placed(3));
        let r = w
            .find(
                MapName::Overworld,
                [0.0, 0.0, 0.0],
                true,
                MapName::Underground,
                [1160.0, 0.0],
                Some(-100.0),
            )
            .unwrap();
        // The part below starts where the coffin lets out and runs
        // straight to the first ground.
        assert_eq!(r.parts[1].points[0], [1000.0, 0.0, -92.0]);
        assert!(
            (r.parts[1].length_m - 160.5).abs() < 3.0,
            "{:?}",
            r.parts[1]
        );
        // What a walk from the start reaches, and from where one leads
        // back: the coffin is one way.
        let there = w.reach(MapName::Overworld, [0.0, 0.0, 0.0], false).unwrap();
        assert!(there[0].iter().all(|&x| x) && there[1].iter().all(|&x| x));
        let back = w.reach(MapName::Overworld, [0.0, 0.0, 0.0], true).unwrap();
        assert!(back[0].iter().all(|&x| x) && back[1].iter().all(|&x| !x));
        assert_eq!(
            w.node_at(MapName::Underground, [1090.0, 3.0, -100.0], 40.0),
            Some((1, 0))
        );
        assert!(
            w.reach(MapName::Overworld, [9000.0, 0.0, 0.0], false)
                .is_none()
        );
    }

    #[test]
    fn file_round_trip_and_damage() {
        let walls = [(3, 3), (4, 4)];
        let (g, _) = grid(12, 9, 7.3, &walls);
        let bytes = g.to_bytes();
        let h = Graph::from_bytes(&bytes).unwrap();
        assert_eq!(h.map, MapName::Overworld);
        assert_eq!(
            (h.node_count(), h.edge_count()),
            (g.node_count(), g.edge_count())
        );
        for i in 0..g.node_count() as u32 {
            let (a, b) = (g.position(i), h.position(i));
            assert!(dist3(&a, &b) < 0.2);
            assert_eq!(g.edges(i), h.edges(i));
        }
        // Small: about a byte per coordinate and edge.
        assert!(bytes.len() < g.node_count() * 6 + g.edge_count() * 2 + 64);
        let mut bad = bytes.clone();
        bad[30] ^= 1;
        assert!(Graph::from_bytes(&bad).err().unwrap().contains("checksum"));
        assert!(Graph::from_bytes(&bytes[..bytes.len() - 3]).is_err());
        assert!(Graph::from_bytes(b"nope").is_err());
    }

    #[test]
    fn smoothing_keeps_ends_and_corners() {
        let pts = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 10.0, 0.0],
            [20.0, 20.0, 0.0],
        ];
        let s = smooth(&pts);
        assert_eq!(s[0], pts[0]);
        assert_eq!(*s.last().unwrap(), pts[4]);
        assert!(s.len() >= 3 && s.len() <= 5);
        assert!(length(&s) < length(&pts));
        assert!(length(&s) > 28.0);
    }

    // --- stage 57: the world state's gates ---------------------------------

    /// A field 11 by 11 nodes, 8 m apart, with a wall down x = 5 but at
    /// its two ends: the north end (y = 0) is a door between x = 4 and 5
    /// that opens from the east; the south end (y = 10) is open.
    fn door_field() -> (Graph, Vec<Option<u32>>) {
        door_field_walled(10)
    }

    /// The door field with the wall from row 1 up to `wall_to` (10: no
    /// way round, the door is the only one).
    fn door_field_walled(wall_to: usize) -> (Graph, Vec<Option<u32>>) {
        let walls: Vec<(usize, usize)> = (1..wall_to).map(|y| (5, y)).collect();
        let (g, id) = grid(11, 11, 8.0, &walls);
        let (a, b) = (id[4].unwrap(), id[5].unwrap());
        let mut table = GateTable::default();
        table.gates.push(crate::ways::Gate {
            id: 10001560,
            kind: crate::ways::GateKind::OneWay,
            flags: vec![10000560, 10008560],
            item: None,
            at: [36.0, 0.0, 0.0],
            front: Some([1.0, 0.0]),
            lever: None,
            text: String::new(),
            source: "test".into(),
            hand: false,
        });
        table.edges = vec![(a, b, 0), (b, a, 0)];
        let mut g = Graph::from_bytes(&g.to_bytes()).unwrap();
        g.gates = Arc::new(table);
        (Graph::from_bytes(&g.to_bytes()).unwrap(), id)
    }

    fn walk(g: &Graph, from: [f32; 2], to: [f32; 2]) -> f32 {
        g.find([from[0], from[1], 0.0], true, to, Some(0.0))
            .unwrap()
            .length_m
    }

    #[test]
    fn a_closed_one_way_door_is_walked_from_its_open_side_only() {
        let (g, _) = door_field();
        assert_eq!(g.gates().gates.len(), 1, "the gates are kept in the file");
        // No world state: every way open, the graph as it is.
        assert!(g.with_state(&WorldState::default()).is_none());
        assert!(walk(&g, [0.0, 0.0], [80.0, 0.0]) < 85.0);
        let fresh = g.with_state(&WorldState::fresh()).unwrap();
        // From the west the door does not open: round by the south end.
        assert!(walk(&fresh, [0.0, 0.0], [80.0, 0.0]) > 200.0);
        // From the east it does: straight through.
        assert!(walk(&fresh, [80.0, 0.0], [0.0, 0.0]) < 85.0);
        // Opened (its flag on): both ways.
        let open = WorldState::read([10008560], []);
        assert!(g.with_state(&open).is_none());
    }

    #[test]
    fn a_waypoint_behind_a_closed_door_leads_to_the_door_and_says_so() {
        use crate::coords::MapName;
        use crate::navigate::{Follower, Here, Target, explain_closed};
        let (g, _) = door_field_walled(11);
        let fresh = WorldState {
            known: true,
            ..WorldState::fresh()
        };
        let applied = g.with_state(&fresh).unwrap();
        let find = |from: [f32; 3], to: [f32; 2]| {
            let here = Here {
                map: MapName::Overworld,
                at: from,
                have_height: true,
            };
            let target = Target {
                route: "r".into(),
                waypoint: 1,
                name: "w".into(),
                map: MapName::Overworld,
                x: to[0],
                y: to[1],
                h: Some(0.0),
                dungeon: None,
            };
            let mut info = Follower::default()
                .find(here, target, Some(&applied), None, 1)
                .clone();
            explain_closed(&mut info, &g, &here, &fresh);
            info
        };
        // From the west the door does not open, and there is no way
        // round: the path leads to the door and says what opens it.
        let info = find([0.0, 0.0, 0.0], [80.0, 0.0]);
        assert!(info.world_state);
        let b = info.blocked.as_ref().expect("the closed door is named");
        assert_eq!(b.id, 10001560);
        assert_eq!(b.says, "Opens from the other side");
        assert!(info.found);
        assert_eq!(*info.points.last().unwrap(), b.at);
        assert!(info.length_m < 45.0, "{}", info.length_m);
        // From the east it opens: no word of it.
        let info = find([80.0, 0.0, 0.0], [0.0, 0.0]);
        assert!(info.blocked.is_none() && info.shorter_closed.is_none());
        assert!(info.length_m < 85.0);
        // With a way round, much longer: the path goes round, and the
        // shorter way's door is named.
        let (g2, _) = door_field_walled(10);
        let round = g2.with_state(&fresh).unwrap();
        let here = Here {
            map: MapName::Overworld,
            at: [0.0, 0.0, 0.0],
            have_height: true,
        };
        let target = Target {
            route: "r".into(),
            waypoint: 1,
            name: "w".into(),
            map: MapName::Overworld,
            x: 80.0,
            y: 0.0,
            h: Some(0.0),
            dungeon: None,
        };
        let mut info = Follower::default()
            .find(here, target, Some(&round), None, 1)
            .clone();
        explain_closed(&mut info, &g2, &here, &fresh);
        assert!(info.blocked.is_none());
        assert_eq!(info.shorter_closed.as_ref().map(|b| b.id), Some(10001560));
        // No world state known: nothing said, every way open.
        let mut info = Follower::default()
            .find(here, target_clone(), Some(&g2), None, 1)
            .clone();
        explain_closed(&mut info, &g2, &here, &WorldState::default());
        assert!(!info.world_state && info.blocked.is_none() && info.shorter_closed.is_none());
    }

    fn target_clone() -> crate::navigate::Target {
        crate::navigate::Target {
            route: "r".into(),
            waypoint: 1,
            name: "w".into(),
            map: crate::coords::MapName::Overworld,
            x: 80.0,
            y: 0.0,
            h: Some(0.0),
            dungeon: None,
        }
    }

    #[test]
    fn a_flag_that_changes_changes_the_path() {
        let (g, _) = door_field();
        let mut state = WorldState::fresh();
        let before = walk(&g.with_state(&state).unwrap(), [0.0, 0.0], [80.0, 0.0]);
        state.flags.insert(10000560);
        let after = g.with_state(&state).map_or_else(
            || walk(&g, [0.0, 0.0], [80.0, 0.0]),
            |s| walk(&s, [0.0, 0.0], [80.0, 0.0]),
        );
        assert!(before > 200.0 && after < 85.0, "{before} then {after}");
    }

    #[test]
    fn the_closed_way_is_named_on_the_path_through_it() {
        let (g, _) = door_field();
        let fresh = WorldState::fresh();
        let through = g
            .find([0.0, 0.0, 0.0], true, [80.0, 0.0], Some(0.0))
            .unwrap();
        let b = g.blocked_on(&through.points, &fresh).unwrap();
        assert_eq!(b.id, 10001560);
        assert_eq!(b.says, "Opens from the other side");
        // Walked from the side it opens from: nothing closed.
        let back = g
            .find([80.0, 0.0, 0.0], true, [0.0, 0.0], Some(0.0))
            .unwrap();
        assert!(g.blocked_on(&back.points, &fresh).is_none());
        // Open: nothing closed.
        assert!(
            g.blocked_on(&through.points, &WorldState::read([10000560], []))
                .is_none()
        );
    }

    #[test]
    fn a_city_in_two_states_takes_the_nodes_of_the_state_it_is_in() {
        // Two copies of one street at the same place: the royal city
        // (nodes 0..10) and the ashen one (10..20), each joined to a
        // road west of it (20..25) at its first node.
        let mut b = GraphBuilder::default();
        for _ in 0..2 {
            for x in 0..10 {
                b.add_node([100.0 + x as f32 * 8.0, 0.0, 0.0]);
            }
        }
        for row in [0u32, 10] {
            for x in 0..9 {
                b.add_two_way(row + x, row + x + 1);
            }
        }
        for x in 0..5 {
            b.add_node([60.0 + x as f32 * 8.0, 0.0, 0.0]);
        }
        for x in 20..24 {
            b.add_two_way(x, x + 1);
        }
        b.add_two_way(24, 0);
        b.add_two_way(24, 10);
        let gate = |kind| crate::ways::Gate {
            id: 1,
            kind,
            flags: vec![118],
            item: None,
            at: [100.0, 0.0, 0.0],
            front: None,
            lever: None,
            text: String::new(),
            source: "test".into(),
            hand: false,
        };
        b.set_gates(GateTable {
            gates: vec![
                gate(crate::ways::GateKind::StateOff),
                gate(crate::ways::GateKind::StateOn),
            ],
            edges: Vec::new(),
            nodes: vec![(0, 10, 0), (10, 20, 1)],
        });
        let g = Graph::from_bytes(&b.finish(MapName::Overworld).to_bytes()).unwrap();
        let royal = g.with_state(&WorldState::fresh()).unwrap();
        let ashen = g.with_state(&WorldState::read([118], [])).unwrap();
        for (city, on, off) in [(&royal, 0..10, 10..20), (&ashen, 10..20, 0..10)] {
            for n in off {
                assert!(city.is_off(n) && city.edges(n).is_empty());
            }
            for n in on.clone() {
                assert!(!city.is_off(n));
            }
            // A walk into the city ends on the nodes of its state.
            let f = city
                .find([60.0, 0.0, 0.0], true, [156.0, 0.0], Some(0.0))
                .unwrap();
            assert!(f.length_m < 110.0);
            let end = city
                .near(156.0, 0.0, 1.0)
                .filter(|&n| dist2(&city.position(n), &[156.0, 0.0, 0.0]) < 1.0)
                .collect::<Vec<_>>();
            assert_eq!(end.len(), 1);
            assert!(on.contains(&end[0]));
        }
    }

    #[test]
    fn a_graph_file_of_version_1_reads_without_gates() {
        let (g, _) = grid(4, 4, 8.0, &[]);
        let mut b = g.to_bytes();
        // Make it a version-1 file: no gates after the edges.
        b.truncate(b.len() - 8);
        let gates = serde_json::to_vec(&GateTable::default()).unwrap();
        b.truncate(b.len() - gates.len() - 4);
        b[4..8].copy_from_slice(&1u32.to_le_bytes());
        let sum = fnv(&b);
        b.extend_from_slice(&sum.to_le_bytes());
        let h = Graph::from_bytes(&b).unwrap();
        assert!(h.gates().is_empty());
        assert_eq!(h.edge_count(), g.edge_count());
    }
}
