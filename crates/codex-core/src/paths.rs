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

pub use compact::Edges;
use compact::{Changed, Pieces, Shared, Ways};
use std::cell::Cell;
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

/// Directed node pairs.
type Links = Vec<(u32, u32)>;

/// How far from the player a node may be to start a path (metres,
/// horizontal).
pub const START_RADIUS_M: f32 = 40.0;
/// Horizontal discovery radius for the nearest reachable approach.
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
/// Coarse graph attachment limit. A search radius only discovers candidates.
pub const START_HEIGHT_M: f32 = 4.0;
/// How near the player, and how level with a dead end, the point beside it
/// lies that a way starts at instead.
const BESIDE_M: f32 = 1.0;
const SAME_FLOOR_M: f32 = 0.35;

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
        g.bind_gates(self.gates);
        g
    }
}

pub mod altered;
pub mod area;
pub(crate) mod asks;
pub mod beyond;
mod caria_data;
pub(crate) mod caria_mesh;
mod carried;
mod city;
mod clearance;
mod compact;
pub(crate) mod decks;
pub(crate) mod doors;
pub mod exact;
pub(crate) mod foes;
mod hurts;
#[cfg(test)]
mod judged;
mod kept;
mod ladder_ends;
mod ladders_dlc;
mod levers;
pub mod live;
mod measured;
mod refused;
mod rides;
mod rock;
mod shafts;
pub(crate) mod shelf;
pub(crate) mod spread;
mod step_off;
mod tiers;
mod world_mesh;

pub(crate) use shafts::other_city;

/// What a surveyed or map network adds beside its one-way steps.
#[derive(Default)]
struct NewLinks {
    /// Both ways.
    walks: Links,
    /// Steps drawn as jumps.
    jumps: Links,
    /// Steps that are running jumps with words of their own.
    leaps: Vec<caria_mesh::Leap>,
    /// Drops nothing proves: [`LEAP_COST_M`] on top.
    doubtful: Links,
    /// Other steps nothing proves: the same on top, and [`UNPROVED`] there.
    unproved: Links,
}

pub const DROP_PENDING: u8 = 0;
/// Both static scans rejected a straight body opening. This flags a
/// candidate for a controller trial. It cannot close a route by itself.
pub const DROP_BLOCKED: u8 = 1;
pub const DROP_SUPPORTED: u8 = 2;
pub const DROP_TRIAL: u8 = 3;
/// The installed geometry differs from the survey's source. Neither
/// stock collision nor a previous controller run establishes support.
pub const DROP_MODIFIED: u8 = 4;

/// The stock ground of each map: the digest of its points as they lie in the
/// file, and of the whole file the tables were made for. The rest of a file
/// is no measure: which way a door faces comes from the system's own sine,
/// so the last digit there is another one on another system.
const STOCK: [(MapName, [u8; 32], [u8; 32]); 3] = [
    (
        MapName::Overworld,
        [
            0xf4, 0x49, 0xd2, 0x25, 0x4c, 0xfb, 0x47, 0x1d, 0x3c, 0xc6, 0x9e, 0x3b, 0x4c, 0xae,
            0x4d, 0x0f, 0x20, 0x69, 0x44, 0xcf, 0xae, 0x09, 0xed, 0x25, 0x04, 0xb8, 0xac, 0xf3,
            0x64, 0x8b, 0xcd, 0xa2,
        ],
        [
            0x0f, 0x3b, 0x7d, 0x53, 0xc7, 0x31, 0xd0, 0xd7, 0x10, 0x01, 0x6b, 0x7a, 0xd6, 0x0c,
            0x71, 0xdc, 0xab, 0xf0, 0x86, 0x51, 0x28, 0xc2, 0xe4, 0xf5, 0x5a, 0x24, 0xbc, 0xd6,
            0x2d, 0x68, 0xeb, 0x32,
        ],
    ),
    (
        MapName::Underground,
        [
            0xda, 0xb9, 0x4e, 0xef, 0xe3, 0x65, 0xfe, 0x28, 0xa6, 0x3f, 0x48, 0x2e, 0xfc, 0x87,
            0x1f, 0x25, 0xdb, 0x7e, 0x68, 0x44, 0xd9, 0x79, 0xf0, 0xff, 0x4f, 0x9b, 0xd6, 0xd1,
            0x78, 0x6e, 0x24, 0x11,
        ],
        [
            0x4c, 0xb7, 0x3b, 0xd2, 0xdf, 0x9d, 0x0f, 0x9f, 0x4a, 0x23, 0x33, 0x91, 0x3b, 0xc1,
            0x9e, 0x21, 0x87, 0xa3, 0x35, 0x04, 0xa7, 0x96, 0x91, 0xb7, 0x16, 0x5b, 0xd6, 0xc3,
            0xfa, 0xb0, 0x5c, 0x8b,
        ],
    ),
    (
        MapName::Dlc,
        [
            0xb3, 0x47, 0xe8, 0x80, 0x5c, 0x69, 0x4c, 0xe9, 0x8c, 0x7b, 0x9e, 0xde, 0x50, 0x11,
            0xee, 0x37, 0xcb, 0xf0, 0x06, 0x49, 0x1c, 0xcd, 0x18, 0xbe, 0x3d, 0x7e, 0xcc, 0xee,
            0xc5, 0xda, 0x27, 0x62,
        ],
        [
            0x8b, 0xe0, 0xdc, 0xfb, 0x96, 0x45, 0x09, 0x94, 0xe9, 0x6f, 0x52, 0xad, 0xcd, 0x9c,
            0xd6, 0x62, 0x09, 0xb5, 0x4b, 0xfe, 0x7c, 0xd5, 0x56, 0x95, 0x00, 0xe9, 0x86, 0x88,
            0xe1, 0x73, 0x53, 0x33,
        ],
    ),
];

/// One map's path graph, ready for searches.
#[derive(Clone)]
pub struct Graph {
    /// Digest of the exact on-disk graph, retained across world filtering.
    pub source_digest: Option<[u8; 32]>,
    /// The digest of the stock file this graph has the ground of ([`STOCK`]),
    /// else its own. What was made for the stock ground is bound to this.
    ground_digest: Option<[u8; 32]>,
    pub map: MapName,
    /// Shared with the graph as the world state leaves it
    /// ([`Graph::with_state`]).
    pos: Arc<Vec<Point>>,
    /// The edges, shared the same way but for the nodes the world changes.
    ways: Ways,
    /// Piece of the graph each node is in (edges taken both ways).
    comp: Pieces,
    index: Arc<NodeIndex>,
    /// The ways the world state opens and closes (stage 57).
    gates: Arc<GateTable>,
    /// Directed edges removed by the current world. Only the search
    /// for an explanation may look beyond one, never a walking route.
    closed: HashMap<u32, Vec<(u32, f32)>>,
    /// Nodes left out in the world state this graph was made for (a city
    /// in its other state): first and one past the last, in order.
    off: Vec<[u32; 2]>,
    /// Floor that is only there while a lift stands at it.
    shafts: Arc<shafts::Shafts>,
    /// Of these the points whose platform rests at its other stop, in
    /// order. No walk starts or ends there; the ride still arrives there.
    no_floor: Vec<u32>,
    /// The steps shut for a platform that is away, with its row: who comes
    /// with the platform may take them.
    shut: Vec<(u32, u32, usize)>,
    /// Active flooded volumes. They bar isolated nodes and link endpoints
    /// too, even when a door already owns the same directed edge.
    flooded: Vec<usize>,
    /// Distinct sides of a closed cut may quantize to the same point.
    /// Such nodes can be traversed on their own side but cannot anchor
    /// a position whose side the graph no longer distinguishes.
    ambiguous: std::collections::HashSet<u32>,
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
    falls: Shared<Falls>,
    /// The validated survey matches the graph used for movement trials.
    stock_survey: bool,
    /// The squares calculated on the game's own ground.
    exact: Arc<exact::Exact>,
    /// Areas without ground that stand for their gates ([`beyond`]).
    beyond: Vec<beyond::Beyond>,
}

/// What a link up a ledge only enemies leap costs on top of its length
/// (metres): any way round inside a dungeon is shorter, a key one does not
/// hold still costs more ([`NEED_COST_M`]).
pub const LEAP_COST_M: f32 = 5_000.0;
/// So many nodes looked at, and a search between the maps asks what stands
/// in its way ([`tiers`]). Nearly every way is found with fewer.
const HARD_SEARCH: usize = 20_000;
/// What a route says at a step that is level, rises or falls a little and
/// that nothing proves ([`NoteKind::Unproved`]).
pub const UNPROVED: &str = "This step is not checked. If it does not go on, look around.";
/// An on-foot climb above the jump limit in a castle or fort, or a
/// confirmed wall. Keep the edge to find the approach,
/// ending guidance at the last supported node.
pub const OBSTRUCTION_COST_M: f32 = 10_000.0;

/// How far a wall the player marks reaches to each side of the way (metres),
/// how far from its middle its walks are looked for, and how much higher or
/// lower they may run.
const WALL_SIDE_M: f32 = 2.0;
const WALL_SEEK_M: f32 = 8.0;
const WALL_FLOOR_M: f32 = 1.5;
/// Small drop penalty in the graph builder's `leaps.json`. Keep this
/// value stable so existing maps get the same treatment as new ones.
pub const SHUT_COST_M: f32 = 100.0;
/// What a drop costs on top that no scan has cleared: nearly any way round
/// is taken before it. A detour is acceptable, a way that ends at a wall is
/// not. The scan can also miss a real descent, so the drop stays the way
/// where nothing else leads there: cheaper than a suspect leap and well
/// below the cost that stops guidance. Measured on 304,567 ways: none lost,
/// 593 more than twice as long, 766 of 7,112 avoidable drops still used
/// (at 300 m: 215 and 2,868).
pub(crate) const DROP_DETOUR_M: f32 = 2_000.;

/// Links of the game's navmesh that lead through a wall without any
/// opening, measured on the game's own collision: never a way, in either
/// direction. The tower with the hole in its roof beside the Debate
/// Parlor (one climbs to the roof by the ladder and drops in).
const WALLED: [(MapName, Point, Point); 2] = [
    (
        MapName::Overworld,
        [1778.0, 4951.25, 414.0],
        [1778.5, 4948.25, 402.25],
    ),
    (
        MapName::Overworld,
        [1781.25, 4940.0, 406.25],
        [1782.75, 4943.75, 407.0],
    ),
];

/// The edges of a graph that are drops which hurt (stage 61): each costs
/// a path [`crate::fall::penalty_m`] more than its length, and a path
/// taking one names it ([`Found::notes`]).
#[derive(Clone, Debug, Default)]
struct Falls {
    /// The fall of each such edge (metres).
    depth: HashMap<(u32, u32), f32>,
    ways: HashMap<(u32, u32), crate::fall::FallWay>,
    // One-way ledges and staged descents. Neither is a single damaging fall.
    ledges: HashMap<(u32, u32), NoteKind>,
    pending: std::collections::HashSet<(u32, u32)>,
    /// Drops both collision scans found shut ([`DROP_BLOCKED`]): kept for
    /// the route, but no known way down (stage 72, finding 20).
    shut: std::collections::HashSet<(u32, u32)>,
    /// Steps that are no drop and that nothing proves.
    unproved: std::collections::HashSet<(u32, u32)>,
    /// Checked falls beside an object a mod changed ([`altered`]).
    altered: std::collections::HashSet<(u32, u32)>,
    /// The ladders and lifts: each edge (both ways), what it is.
    climb: HashMap<(u32, u32), NoteKind>,
    /// Bit per node: an edge out of it is such a drop or climb.
    from: Vec<u64>,
    /// The links the player can hardly take and what each costs, sorted
    /// ([`Graph::set_leaps`]), and a bit per node one starts from.
    leap: Vec<(u32, u32, f32)>,
    leap_from: Vec<u64>,
    /// Per word of `leap_from`: where its nodes' rows in `leap` begin, and at
    /// the end their number. Empty when the rows changed since.
    leap_row: Vec<u32>,
    /// Local walls share the leap index, but never replace the original cost.
    walls: Vec<(u32, u32)>,
}

impl Falls {
    /// What is known of the step `e` counts for the step `new` too.
    fn also(&mut self, e: (u32, u32), new: (u32, u32)) {
        fn copy<V: Clone>(of: &mut HashMap<(u32, u32), V>, e: (u32, u32), new: (u32, u32)) {
            if let Some(v) = of.get(&e).cloned() {
                of.insert(new, v);
            }
        }
        copy(&mut self.depth, e, new);
        copy(&mut self.ways, e, new);
        copy(&mut self.ledges, e, new);
        copy(&mut self.climb, e, new);
        for set in [&mut self.pending, &mut self.shut, &mut self.unproved] {
            if set.contains(&e) {
                set.insert(new);
            }
        }
        if self.walls.contains(&e) {
            self.walls.push(new);
        }
        if self.marked(e.0) {
            let (word, bit) = (new.0 as usize / 64, new.0 % 64);
            self.from.resize(self.from.len().max(word + 1), 0);
            self.from[word] |= 1 << bit;
        }
        let price = self.leap.iter().find(|l| (l.0, l.1) == e).map(|l| l.2);
        self.leap.extend(price.map(|m| (new.0, new.1, m)));
    }

    /// How many corrections and notes there are.
    fn notes(&self) -> usize {
        let sets = [&self.pending, &self.shut, &self.unproved];
        sets.iter().map(|s| s.len()).sum::<usize>()
            + self.depth.len()
            + self.ways.len()
            + self.ledges.len()
            + self.climb.len()
            + self.leap.len()
            + self.walls.len()
    }

    fn new(n: usize, edges: &[(u32, u32, f32)]) -> Falls {
        let mut f = Falls {
            depth: HashMap::with_capacity(edges.len()),
            ways: HashMap::new(),
            ledges: Default::default(),
            pending: Default::default(),
            shut: Default::default(),
            unproved: Default::default(),
            altered: Default::default(),
            climb: HashMap::new(),
            from: if edges.is_empty() {
                Vec::new()
            } else {
                vec![0; n.div_ceil(64)]
            },
            leap: Vec::new(),
            leap_from: Vec::new(),
            leap_row: Vec::new(),
            walls: Vec::new(),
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

    fn obstruction_cost(&self, a: u32, b: u32) -> f32 {
        let leap = self
            .leap_from
            .get(a as usize / 64)
            .is_some_and(|bits| bits & (1 << (a % 64)) != 0);
        // Keep the approach for "No way in", even if it is the only
        // connection. No route or order may guide across a reported wall.
        if leap && self.walls.binary_search(&(a, b)).is_ok() {
            return 1_000_000.;
        }
        if !leap {
            return 0.0;
        }
        let word = a as usize / 64;
        let rows = match self.leap_row.get(word..word + 2) {
            Some(r) => (self.leap.get(r[0] as usize..r[1] as usize)).unwrap_or_default(),
            None => &self.leap[..],
        };
        rows.binary_search_by_key(&(a, b), |l| (l.0, l.1))
            .map_or(0.0, |i| rows[i].2)
    }

    /// The step costs nothing on top any more.
    fn unprice(&mut self, e: (u32, u32)) {
        self.leap_row.clear();
        self.leap.retain(|&(a, b, _)| (a, b) != e);
    }

    /// Finds the rows of `leap` by their node again, after a change.
    fn index_leaps(&mut self) {
        let words = self.leap_from.len();
        let mut row = vec![0u32; words + 1];
        for &(a, ..) in &self.leap {
            row[a as usize / 64 + 1] += 1;
        }
        for i in 0..words {
            row[i + 1] += row[i];
        }
        self.leap_row = row;
    }

    fn obstructed(&self, a: u32, b: u32) -> bool {
        self.obstruction_cost(a, b) >= OBSTRUCTION_COST_M
    }

    /// What taking the edge costs on top of its length (metres).
    fn cost(&self, a: u32, b: u32) -> f32 {
        self.depth(a, b).map_or(0.0, crate::fall::penalty_m) + self.obstruction_cost(a, b)
    }
}

/// What a [`WayNote`] marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    /// A one-way drop, possibly damaging.
    Drop,
    /// A running jump, measured or checked by hand.
    Jump,
    /// The game protects this landing from fall damage.
    Scripted,
    /// The walking line ends here. Follow the instructions down in stages.
    Descent,
    /// A ladder to climb.
    Ladder,
    /// A lift to ride.
    Lift,
    /// A step on the walk that nothing proves. No drop and no danger: the
    /// line goes on over it.
    Unproved,
    /// From here the ground hurts for a while: rot or lava. The line goes on.
    Hurts,
    /// The walk leads through a thing that gives way, or over an edge at a
    /// walk. The line goes on.
    Through,
}

impl NoteKind {
    /// Words beside a walk that goes on: no action, and no line ends there.
    pub fn words_only(self) -> bool {
        matches!(
            self,
            NoteKind::Unproved | NoteKind::Hurts | NoteKind::Through
        )
    }
}

/// How far from a hidden wall's middle the player's first step (or the
/// last one to the waypoint) still goes through it (metres).
const WALL_REACH_M: f32 = 4.;
/// A route that comes back over a wall's plane within this of it only
/// walked along it (metres).
const WALL_BACK_M: f32 = 8.;

/// A place on a path the guide names (stage 61): a drop, or
/// a ladder or lift (straight up or down, not a walk). Where it starts
/// (pixel x, y and height), how far down it goes (metres; up is
/// negative), and for a drop about how much health it takes.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WayNote {
    pub kind: NoteKind,
    pub at: Point,
    pub down_m: f32,
    #[serde(skip_serializing_if = "is_zero")]
    pub hp_pct: u8,
    /// What to do there, for a jump or drop checked by hand. The page gets
    /// it without the mark that [`WayNote::miss_kills`] reads.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "spoken")]
    pub text: Option<String>,
}

fn spoken<S: serde::Serializer>(text: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
    text.as_deref().map(crate::fall::spoken).serialize(s)
}

impl WayNote {
    /// A jump or staged descent where missing the landing is fatal.
    pub fn miss_kills(&self) -> bool {
        matches!(self.kind, NoteKind::Jump | NoteKind::Descent)
            && self
                .text
                .as_ref()
                .is_some_and(|t| t.ends_with(crate::fall::MISS_KILLS))
    }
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
        Self::without(pos, |_| false)
    }

    /// The index without the nodes `skip` names: those stay in the graph
    /// but are never found near a spot.
    fn without(pos: &[Point], skip: impl Fn(usize) -> bool) -> NodeIndex {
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
        for (i, c) in cells.iter().enumerate() {
            if !skip(i) {
                start[slot(c) + 1] += 1;
            }
        }
        for i in 0..cols * rows {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut nodes = vec![0u32; start[cols * rows] as usize];
        for (i, c) in cells.iter().enumerate() {
            if skip(i) {
                continue;
            }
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
    map: MapName,
    /// Exact directed provenance, before removing redundant points.
    nodes: Vec<u32>,
    origin: Point,
    /// Walking line, including measured steering points between graph nodes.
    pub points: Vec<Point>,
    /// Along the points, in metres (height included).
    pub length_m: f32,
    /// Cost to the requested goal, before stopping at a barrier.
    pub cost_m: f32,
    pub no_way_in: bool,
    /// Graph nodes expanded (for the log).
    pub expanded: usize,
    /// A path that starts in a small dungeon and leaves it: the index in
    /// `points` of the point where it reaches the land (the first node
    /// past the mouth, or the point nearest it after smoothing).
    pub out: Option<usize>,
    /// The drops that hurt, ladders and lifts along it, in order (stage
    /// 61).
    pub notes: Vec<WayNote>,
    /// The graph search falls short of the destination. Steering corrections
    /// leave this unchanged.
    pub ends_short: bool,
}

impl Found {
    /// The exact directed route before any collinear vertices are removed.
    pub fn nodes(&self) -> &[u32] {
        &self.nodes
    }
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
    /// Search cost including risk, separate from distance walked.
    pub cost_m: f32,
    pub end_h: f32,
}

/// A search's costs per node, kept from one search to the next on a graph
/// (only the nodes touched are cleared: a map's graph has a million).
#[derive(Default)]
pub struct Scratch {
    pub(crate) limited: Vec<bool>,
    best: Vec<f32>,
    metres: Vec<f32>,
    // Only order searches have a separate budget for exploring a walk.
    detours: Vec<u8>,
    touched: Vec<u32>,
    /// The ends found so far, for many searches on one and the same graph.
    pub(crate) ends: Option<Arc<KnownEnds>>,
}

/// Where a path to a goal may end, by the goal's place and height as bits.
/// One search needs it once; many to the same places share it.
#[derive(Default)]
pub(crate) struct KnownEnds(std::sync::Mutex<HashMap<EndKey, Arc<GoalEnds>>>);
type EndKey = ([u32; 2], Option<u32>);

/// What [`Graph::goal_in`] chooses from.
enum GoalEnds {
    /// With a height: [`Graph::goal_candidates`].
    Known(Vec<(f32, u32)>),
    /// Without: the distance of the nearest ground, and per piece the nodes
    /// about as near as its nearest one, with their distance.
    Loose(f32, HashMap<u32, (f32, Vec<(f32, u32)>)>),
}

#[derive(Clone, Copy)]
pub(crate) enum Budget {
    Cost(f32),
    Order(f32),
}

impl Scratch {
    fn reset(&mut self, n: usize) {
        if self.best.len() != n {
            self.best = vec![f32::INFINITY; n];
            self.metres.resize(n, 0.0);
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

pub(crate) fn dist3(a: &Point, b: &Point) -> f32 {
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

/// Negative WALK observations apply even to pre-region caches. These are
/// vetoes only. Absence of a match never establishes support. Use world
/// positions because node numbering changes when an unrelated block changes.
fn lost_support(map: MapName, a: Point, b: Point) -> bool {
    if map == MapName::Dlc {
        // Church District roof. Both water states fell 15.7 m at this
        // point. The nav face and both asset stacks are on the floor
        // below. A successful retry on the lip does not span the gap.
        // At the lower stair the controller remained below a downward
        // face at frames 60, 75 and 89. Five rays hit 460.42 m from
        // feet at 459.90 m. Keep both endpoints and reject that chord.
        let crosses = |p: Point| {
            a[0].min(b[0]) <= p[0] + 0.5
                && a[0].max(b[0]) >= p[0] - 0.5
                && point_to_segment(&p, &a, &b) <= 0.5
        };
        return crosses([5670.7646, 4431.908, 478.7681]) || crosses([5634.193, 4453.009, 459.403]);
    }
    if map != MapName::Overworld {
        return false;
    }
    // The lower Stormhill grid layer beneath the tower bridge has a
    // continuous nav surface with no corresponding deck. A placement
    // there fell 127 m, including at the node. Keep the actual bridge
    // above and terrain below. A span skipping the layer also needs proof.
    if a[0].min(b[0]) <= 3520. && a[0].max(b[0]) >= 3310. {
        if a[1].min(b[1]) <= 6700.
            && a[1].max(b[1]) >= 6520.
            && a[2].min(b[2]) <= 273.25
            && a[2].max(b[2]) >= 272.5
        {
            return true;
        }
        // Higher false landing on the approach. No contact on either
        // attempt, even though the retry was briefly stationary.
        if point_to_segment(&[3436.21, 6633.65, 303.74], &a, &b) <= 0.5 {
            return true;
        }
    }
    // Haligtree roof chord. The first solid and the contact were 11 m
    // below the walk. Keep both sound endpoints and other floors.
    a[0].min(b[0]) <= 5663.
        && a[0].max(b[0]) >= 5661.
        && point_to_segment(&[5662.11, 1047.17, 1108.45], &a, &b) <= 0.5
}

impl Graph {
    fn new(map: MapName, pos: Vec<Point>, mut first: Vec<u32>, mut to: Vec<u32>) -> Graph {
        // Prune before computing components. Compact in place, retaining
        // node IDs for gates, climbs, regions and historical graph files.
        if matches!(map, MapName::Overworld | MapName::Dlc) {
            let mut write = 0;
            for (i, &a) in pos.iter().enumerate() {
                let range = first[i] as usize..first[i + 1] as usize;
                first[i] = write as u32;
                for j in range {
                    let other = to[j];
                    if !lost_support(map, a, pos[other as usize]) {
                        to[write] = other;
                        write += 1;
                    }
                }
            }
            first[pos.len()] = write as u32;
            to.truncate(write);
        }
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
        let ways = Ways::new(first, to);
        let comp = Pieces::new(pos.len(), &ways);
        Graph {
            map,
            pos,
            ways,
            comp,
            index,
            gates: Arc::new(GateTable::default()),
            closed: HashMap::new(),
            off: Vec::new(),
            shafts: Default::default(),
            no_floor: Vec::new(),
            shut: Vec::new(),
            flooded: Vec::new(),
            ambiguous: Default::default(),
            inside: Vec::new(),
            dungeons: Vec::new(),
            falls: Shared::default(),
            stock_survey: false,
            exact: Default::default(),
            beyond: Vec::new(),
            source_digest: None,
            ground_digest: None,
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
        let leap = std::mem::take(&mut self.falls.leap);
        let leap_from = std::mem::take(&mut self.falls.leap_from);
        let leap_row = std::mem::take(&mut self.falls.leap_row);
        self.falls = Falls::new(self.pos.len(), &held).into();
        (self.falls.leap, self.falls.leap_from) = (leap, leap_from);
        self.falls.leap_row = leap_row;
        let climb: Vec<_> = climb.into_iter().map(|((a, b), k)| (a, b, k)).collect();
        self.falls.add_climbs(self.pos.len(), &climb);
    }

    /// Preserve staged instructions and endpoints separately from the
    /// damage model. A scripted landing does not describe a single fall.
    pub fn set_fall_ways(&mut self, ways: &[crate::fall::FallWay]) {
        let drops: Vec<_> = ways
            .iter()
            .filter(|f| !f.cut && f.kind != "staged" && f.depth_m >= crate::fall::HURTS_FROM_M)
            .map(|f| (f.from, f.to, f.depth_m))
            .collect();
        self.set_falls(&drops);
        for f in ways {
            if (f.from as usize) < self.pos.len() && self.edges(f.from).contains(&f.to) {
                self.falls.ways.insert((f.from, f.to), f.clone());
                if f.kind == "staged"
                    && !f.cut
                    && !f.via.trim().is_empty()
                    && self.position(f.from)[2] - self.position(f.to)[2]
                        >= crate::fall::KILLS_FROM_M
                {
                    let kind = if self.protected_landing(f) {
                        NoteKind::Scripted
                    } else {
                        NoteKind::Descent
                    };
                    self.falls.ledges.insert((f.from, f.to), kind);
                } else if f.checked() {
                    let kind = if f.kind == crate::fall::JUMP {
                        NoteKind::Jump
                    } else {
                        NoteKind::Drop
                    };
                    self.falls.ledges.insert((f.from, f.to), kind);
                }
                if self.falls.from.is_empty() {
                    self.falls.from.resize(self.pos.len().div_ceil(64), 0);
                }
                self.falls.from[f.from as usize / 64] |= 1 << (f.from % 64);
            }
        }
    }

    /// A hand-marked one-way world drop may already have a coarse
    /// graph edge between its stops. Keep the same verification barrier
    /// there, even if the representative step is below the damage limit.
    pub fn bind_link_drops(&mut self, links: &[Link]) {
        for l in links.iter().filter(|l| {
            l.kind == LinkKind::Descent
                && !l.two_way
                && l.from.map == self.map
                && l.to.map == self.map
        }) {
            let node = |p| self.node_near(p, END_HOP_M, START_HEIGHT_M);
            let (Some(a), Some(b)) = (node(l.from.at), node(l.to.at)) else {
                continue;
            };
            if a == b || !self.edges(a).contains(&b) || self.falls.climb(a, b).is_some() {
                continue;
            }
            self.falls
                .ways
                .entry((a, b))
                .or_insert_with(|| crate::fall::FallWay {
                    from: a,
                    to: b,
                    at: l.from.at,
                    landing: Some(l.to.at),
                    depth_m: l.from.at[2] - l.to.at[2],
                    kind: "hand".into(),
                    via: l.name.clone().unwrap_or_default(),
                    block: "links".into(),
                    cut: false,
                });
            if self.falls.from.is_empty() {
                self.falls.from.resize(self.pos.len().div_ceil(64), 0);
            }
            self.falls.from[a as usize / 64] |= 1 << (a % 64);
        }
    }

    /// Only inspect one-way descents on the *original* graph. A closed
    /// gate removing a reverse edge must never turn a stair into a fall.
    pub fn drop_candidates(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        (0..self.node_count() as u32).flat_map(move |a| {
            self.edges(a).filter_map(move |b| {
                let dz = self.position(a)[2] - self.position(b)[2];
                ((3.0..=15.5).contains(&dz) && !self.edges(b).contains(&a)).then_some((a, b))
            })
        })
    }

    /// A byte per candidate in graph order. Bind both the exact graph
    /// and the decisions so an old or partial cache cannot grant a drop.
    pub fn drop_cache(bytes: &[u8], decisions: &[u8]) -> Vec<u8> {
        use sha2::{Digest, Sha256};
        let mut out = b"DRP1".to_vec();
        out.extend(
            Sha256::new()
                .chain_update(bytes)
                .chain_update(decisions)
                .finalize(),
        );
        out.extend(decisions);
        out
    }

    /// Whether the graph is the stock one the surveys were made on (after
    /// [`Self::bind_drops`]). If not, the measured steps, stops and bends
    /// stay off: normal with a mod's map, a mistake with the game's own.
    pub fn surveyed(&self) -> bool {
        self.stock_survey
    }

    /// Bind after climbs and scripted actions. Missing evidence gives a
    /// stop at the lip, never a cue to jump. A proven dead end is absent
    /// even from the diagnostic graph used to explain closed routes.
    pub fn bind_drops(&mut self, bytes: &[u8], cache: &[u8]) {
        let pairs: Vec<_> = self.drop_candidates().collect();
        let mut extra = Vec::new();
        let evidence = cache
            .get(36..)
            .filter(|d| d.len() == pairs.len() && Self::drop_cache(bytes, d) == cache)
            .unwrap_or_default();
        let mut blocked = std::collections::HashSet::new();
        // A door's lever can project onto another floor in the same
        // shaft. Opening the door cannot justify a lethal fall or a
        // vertical walk back up. Keep separate authored transitions.
        use crate::ways::GateKind;
        for &(a, b, k) in &self.gates.edges {
            if matches!(
                self.gates.gates[k as usize].kind,
                GateKind::Key | GateKind::OneWay | GateKind::Door
            ) && (self.position(a)[2] - self.position(b)[2]).abs() >= crate::fall::KILLS_FROM_M
                && self.falls.climb(a, b).is_none()
                && !self.falls.ways.contains_key(&(a, b))
                && !self.falls.ways.contains_key(&(b, a))
            {
                blocked.extend([(a, b), (b, a)]);
            }
        }
        for (_, p, q) in WALLED.iter().filter(|w| w.0 == self.map) {
            let at = |p: &Point| self.near(p[0], p[1], 1.0).find(|&n| self.position(n) == *p);
            if let (Some(a), Some(b)) = (at(p), at(q)) {
                blocked.extend([(a, b), (b, a)]);
            }
        }
        for (i, (a, b)) in pairs.into_iter().enumerate() {
            // A drop checked by hand has its verdict.
            if self.falls.climb(a, b).is_some() || self.checked(a, b).is_some() {
                continue;
            }
            // Even a legacy cache cannot offer the Prophecy painting
            // room as an approach. The controller stops at the wall.
            let dead_end = self.map == MapName::Overworld
                && self.position(a) == [3056.75, 6599.75, 341.5]
                && self.position(b) == [3054.75, 6595.75, 327.25];
            if dead_end {
                blocked.insert((a, b));
                continue;
            }
            // A static column can miss a curved way down. Keep the
            // original path without a drop cue until a controller trial
            // settles it. Two attempts at the short crypt landing missed
            // it, so that exact step remains an unverified stop. The
            // longer verified approaches are separate directed edges.
            let missed_crypt = self.map == MapName::Overworld
                && self.position(a) == [3058.75, 6641.25, 297.25]
                && self.position(b) == [3061., 6643.75, 288.];
            let scan = evidence.get(i).copied();
            let keep_route = matches!(scan, Some(DROP_PENDING | DROP_BLOCKED)) && !missed_crypt;
            let field_drop = !missed_crypt
                && scan.is_some_and(|verdict| {
                    measured::field_crossed(self.map, verdict, self.position(a), self.position(b))
                });
            if keep_route && !field_drop {
                if scan == Some(DROP_BLOCKED) {
                    self.falls.shut.insert((a, b));
                }
                // A field drop with one family shut or missing support
                // can be pending and still carry the builder's penalty.
                // At seams both scans can be shut with no penalty at all.
                // Leave doors to their gates, and preserve higher costs.
                if let Ok(i) = self
                    .falls
                    .leap
                    .binary_search_by_key(&(a, b), |l| (l.0, l.1))
                {
                    if self.falls.leap[i].2 == SHUT_COST_M {
                        self.falls.leap[i].2 = DROP_DETOUR_M;
                    }
                } else if scan == Some(DROP_BLOCKED) && self.gates.on(a, b).is_empty() {
                    extra.push((a, b, DROP_DETOUR_M));
                }
                continue;
            }
            let tested = scan == Some(DROP_TRIAL)
                && self.map == MapName::Overworld
                && measured::crossed(self.position(a), self.position(b));
            // A measured trial checks the full range of supported
            // heights, even when two rounded centres differ by 15 m.
            // Never supersede an authored drop or its damage estimate.
            let surveyed = scan == Some(DROP_SUPPORTED)
                && self.position(a)[2] - self.position(b)[2] < crate::fall::HURTS_FROM_M;
            let walked = scan == Some(DROP_TRIAL)
                && self.map == MapName::Overworld
                && self.position(a)[2] - self.position(b)[2] < crate::fall::HURTS_FROM_M
                && measured::walked(self.position(a), self.position(b));
            if (tested || field_drop || surveyed || walked)
                && !self.falls.ways.contains_key(&(a, b))
                && self.falls.depth(a, b).is_none()
                && !self
                    .gates
                    .edges
                    .iter()
                    .any(|&(u, v, _)| (u, v) == (a, b) || (u, v) == (b, a))
            {
                if walked {
                    continue;
                }
                self.falls.ledges.insert((a, b), NoteKind::Drop);
            } else if keep_route {
                // A field trial can add a cue, never replace a gate or
                // authored fall with a new diagnostic stop.
                continue;
            } else {
                self.falls.pending.insert((a, b));
            }
            if self.falls.from.is_empty() {
                self.falls.from.resize(self.pos.len().div_ceil(64), 0);
            }
            self.falls.from[a as usize / 64] |= 1 << (a % 64);
        }
        if !extra.is_empty() {
            extra.append(&mut self.falls.leap);
            self.set_leaps(&extra);
        }
        self.stock_survey = !evidence.is_empty() && shelf::matches_survey(self.map, bytes, cache);
        self.apply_survey(blocked);
        self.guard_falls();
    }

    fn apply_survey(&mut self, mut blocked: std::collections::HashSet<(u32, u32)>) {
        let mut new_steps = Vec::new();
        let mut new = NewLinks::default();
        let mut doors = Vec::new();
        if self.stock_survey {
            self.mark_ridge();
            new_steps = self.shelf_steps();
            self.cut_rock_falls(&mut blocked);
            self.morne_ladder(&mut blocked, &mut new_steps);
            new = self.caria_routes(&mut blocked, &mut new_steps);
            self.missing_climbs(&mut blocked, &mut new_steps, &new.walks);
            self.move_landings(&mut blocked, &mut new_steps, &new.walks);
            doors = self.find_doors(&mut blocked, &mut new_steps, &mut new);
        }
        self.add_survey(&blocked, &new_steps, &new.walks);
        self.doubt(&new.doubtful, &new.unproved);
        if self.stock_survey {
            self.price_hurts(hurts::Pools::of(self.map));
        }
        for e in new.jumps {
            self.falls.ledges.insert(e, NoteKind::Jump);
        }
        for (e, words) in new.leaps {
            self.walked_leap(e, words);
        }
        self.bind_doors(doors);
        self.hide_ladders();
    }

    /// Links nothing proves cost what such a step in `leaps.json` costs, by
    /// the same list: routes, orders and the searches for graces read it. A
    /// higher cost stays. The list knows only links the graph holds, so the
    /// survey's own steps have to be in. All lose the mark of a surveyed
    /// drop, and with it the words that send the player down: the 3D map
    /// did not confirm it. The `unproved` ones are no drops: they get words
    /// of their own.
    fn doubt(&mut self, drops: &[(u32, u32)], unproved: &[(u32, u32)]) {
        let links = || drops.iter().chain(unproved);
        if links().next().is_none() {
            return;
        }
        for e in links() {
            self.falls.ledges.remove(e);
        }
        let mut leaps: Vec<_> = links().map(|&(a, b)| (a, b, LEAP_COST_M)).collect();
        leaps.append(&mut self.falls.leap);
        self.set_leaps(&leaps);
        self.falls.from.resize(self.pos.len().div_ceil(64), 0);
        for &(a, b) in unproved {
            if self.edges(a).contains(&b) {
                self.falls.unproved.insert((a, b));
                self.falls.from[a as usize / 64] |= 1 << (a % 64);
            }
        }
    }

    /// Whether a link is only there because no proven one leads on.
    pub fn leg_is_doubtful(&self, a: u32, b: u32) -> bool {
        self.unproved(a, b) || self.falls.obstruction_cost(a, b) >= DROP_DETOUR_M
    }

    fn unproved(&self, a: u32, b: u32) -> bool {
        self.falls.marked(a) && self.falls.unproved.contains(&(a, b)) || self.is_altered(a, b)
    }

    fn is_altered(&self, a: u32, b: u32) -> bool {
        self.falls.marked(a) && self.falls.altered.contains(&(a, b))
    }

    /// A running jump down that was made in the game, unhurt. A slow step or
    /// another heading misses the landing: `words` say how it is made.
    fn walked_leap(&mut self, (a, b): (u32, u32), words: String) {
        let (at, landing) = (self.position(a), self.position(b));
        self.falls.ledges.insert((a, b), NoteKind::Jump);
        self.falls.ways.insert(
            (a, b),
            crate::fall::FallWay {
                from: a,
                to: b,
                at,
                landing: Some(landing),
                depth_m: at[2] - landing[2],
                kind: crate::fall::JUMP.into(),
                via: words,
                block: String::new(),
                cut: false,
            },
        );
        if self.falls.from.is_empty() {
            self.falls.from.resize(self.pos.len().div_ceil(64), 0);
        }
        self.falls.from[a as usize / 64] |= 1 << (a % 64);
    }

    fn add_survey(
        &mut self,
        blocked: &std::collections::HashSet<(u32, u32)>,
        steps: &[(u32, u32)],
        walks: &[(u32, u32)],
    ) {
        // A table can hold walks and nothing else.
        if !(blocked.is_empty() && steps.is_empty() && walks.is_empty()) {
            self.update_routes(blocked, steps, walks);
        }
    }

    /// Apply the directed floor survey before HAND, player walls and gate
    /// filtering. Node IDs are valid only on the matching stock ground.
    fn caria_routes(
        &mut self,
        blocked: &mut std::collections::HashSet<(u32, u32)>,
        steps: &mut Vec<(u32, u32)>,
    ) -> NewLinks {
        use caria_data::{BASE, CUT, DROP, POINTS, WALK};
        // Earlier surveyed maps can have the same number of nodes. Require
        // the exact plan 36 file, including the gates along these walks.
        const PLAN_36: [u8; 32] = [
            0x0f, 0x3b, 0x7d, 0x53, 0xc7, 0x31, 0xd0, 0xd7, 0x10, 0x01, 0x6b, 0x7a, 0xd6, 0x0c,
            0x71, 0xdc, 0xab, 0xf0, 0x86, 0x51, 0x28, 0xc2, 0xe4, 0xf5, 0x5a, 0x24, 0xbc, 0xd6,
            0x2d, 0x68, 0xeb, 0x32,
        ];
        if self.map != MapName::Overworld
            || self.node_count() != BASE
            || self.ground_digest != Some(PLAN_36)
        {
            // The other maps have a network of their own, or none.
            if world_mesh::enabled() {
                return self
                    .world_routes(blocked, steps, Vec::new())
                    .unwrap_or_default();
            }
            return NewLinks::default();
        }
        blocked.extend(CUT);
        self.note_file_points();
        Arc::make_mut(&mut self.pos).extend_from_slice(POINTS);
        let mut surveyed = WALK.to_vec();
        if world_mesh::enabled() {
            let mut all = steps.clone();
            all.extend(DROP);
            match self.world_routes(blocked, &mut all, surveyed) {
                Ok(new) => {
                    *steps = all;
                    return new;
                }
                Err(walks) => surveyed = walks,
            }
        }
        let pilot = caria_mesh::enabled() && !world_mesh::enabled();
        let Some(mesh) = pilot.then(caria_mesh::load) else {
            let n = self.node_count();
            self.ways.grow(n);
            self.index = Arc::new(NodeIndex::new(&self.pos));
            self.falls.from.resize(n.div_ceil(64), 0);
            // Only the flight carries a drop cue. Both approaches are walks.
            steps.extend(DROP);
            return NewLinks {
                walks: surveyed,
                ..Default::default()
            };
        };
        // The pilot: inside the box less its band, the floor network
        // replaces plan 35 and round 2, except the kept special links.
        debug_assert_eq!(mesh.base, self.node_count());
        let old = self.node_count() as u32;
        let replaced =
            |g: &Self, (a, b): (u32, u32)| mesh.replaces((a, b), g.position(a), g.position(b));
        for a in 0..BASE as u32 {
            for b in self.edges(a) {
                if replaced(self, (a, b)) {
                    blocked.insert((a, b));
                }
            }
        }
        steps.retain(|&e| !replaced(self, e));
        steps.extend(DROP.iter().copied().filter(|&e| !replaced(self, e)));
        let mut walks: Vec<(u32, u32)> = WALK
            .iter()
            .copied()
            .filter(|&e| !replaced(self, e))
            .collect();
        let kept: std::collections::HashSet<u32> =
            mesh.keep.iter().flat_map(|&(a, b)| [a, b]).collect();
        let retired = |g: &Self, n: usize| {
            n < old as usize && !kept.contains(&(n as u32)) && caria_mesh::inner(g.pos[n])
        };
        let gone: Vec<bool> = (0..self.node_count()).map(|n| retired(self, n)).collect();
        Arc::make_mut(&mut self.pos).extend_from_slice(&mesh.points);
        let n = self.node_count();
        self.ways.grow(n);
        // Plan 35 nodes that gave way stay drawn, but no place snaps there.
        self.index = Arc::new(NodeIndex::without(&self.pos, |i| {
            gone.get(i).copied().unwrap_or(false)
        }));
        self.falls.from.resize(n.div_ceil(64), 0);
        steps.extend(&mesh.drops);
        steps.extend(mesh.leaps.iter().map(|(e, _)| e));
        walks.extend(&mesh.walks);
        let jumps = if caria_mesh::jumps_enabled() {
            steps.extend(&mesh.jumps);
            mesh.jumps
        } else {
            Vec::new()
        };
        NewLinks {
            walks,
            jumps,
            leaps: mesh.leaps,
            doubtful: Vec::new(),
            unproved: Vec::new(),
        }
    }

    // Shared events 90005690 and 90005691 apply effects 4080 and 4085
    // at these landings. Match the directed crossing, not just the area:
    // the coffins and the collapsing stairs have no such guarantee.
    fn protected_landing(&self, way: &crate::fall::FallWay) -> bool {
        let (a, b) = match (self.map, way.block.as_str()) {
            // 35002507 below the breakable floor.
            (MapName::Overworld, "m35_00_00_00") => {
                ([4622.5, 3390., 705.75], [4618., 3398., 680.25])
            }
            // 41002600 below the hanging pots, away from the stairs.
            (MapName::Dlc, "m41_00_00_00") => ([4240.25, 5291.25, 135.5], [4241.5, 5290.5, 110.25]),
            // 22002601 in the shaft below the statue's head.
            (MapName::Dlc, "m22_00_00_00") => ([5474., 7290.75, -221.], [5474.25, 7293.5, -728.]),
            _ => return false,
        };
        self.position(way.from) == a
            && self.position(way.to) == b
            && way.landing.is_some_and(|p| dist3(&p, &b) < 2.)
    }

    fn staged(&self, a: u32, b: u32) -> Option<NoteKind> {
        if !self.falls.marked(a) {
            return None;
        }
        self.falls
            .ledges
            .get(&(a, b))
            .copied()
            .filter(|k| matches!(k, NoteKind::Scripted | NoteKind::Descent))
    }

    // The lowered pipe at the Lava Intake. Faces 295 and 294 of
    // n42_00_00_00_000200 share a seam and descend continuously at 30°.
    fn pipe_slope(&self, a: u32, b: u32) -> bool {
        self.stock_survey
            && self.map == MapName::Dlc
            && self.position(a) == [5147.75, 5737., 261.25]
            && self.position(b) == [5119., 5765.75, 238.]
    }

    // The short-drop survey misses tall edges, including hand joins that
    // describe several landings but contain only the first and last node.
    // Bind after the sidecars: a marked, measured drop can be shorter than
    // the distance between the two region centres. A price for a difficult
    // leap, by itself, says nothing about the landing.
    fn guard_falls(&mut self) {
        use crate::ways::GateKind;
        let mut stops = Vec::new();
        for a in 0..self.node_count() as u32 {
            let h = self.position(a)[2];
            for b in self.edges(a) {
                if h - self.position(b)[2] < crate::fall::KILLS_FROM_M
                    || self.falls.climb(a, b).is_some()
                    || self.checked(a, b).is_some()
                    || self.staged(a, b).is_some()
                    || self.pipe_slope(a, b)
                    || self
                        .falls
                        .depth(a, b)
                        .is_some_and(|d| d < crate::fall::KILLS_FROM_M)
                    || self.falls.pending.contains(&(a, b))
                    || self.gates.on(a, b).iter().any(|&(_, _, id)| {
                        let gate = &self.gates.gates[id as usize];
                        matches!(gate.kind, GateKind::Lift | GateKind::Ladder)
                            || (gate.kind == GateKind::Scripted && gate.hand)
                    })
                {
                    continue;
                }
                stops.push((a, b, OBSTRUCTION_COST_M));
            }
        }
        if !stops.is_empty() {
            stops.append(&mut self.falls.leap);
            self.set_leaps(&stops);
        }
    }

    // Unlike A*, table searches have no way to return a safe prefix.
    // Even an unlimited distance query must leave the far side unreached.
    fn reach_cost(&self, a: u32, b: u32) -> Option<f32> {
        let cost = self.falls.cost(a, b);
        if cost >= OBSTRUCTION_COST_M
            && (self.position(a)[2] - self.position(b)[2] >= crate::fall::KILLS_FROM_M
                || self.falls.walls.binary_search(&(a, b)).is_ok())
        {
            return None;
        }
        Some(cost)
    }

    // At a lethal drop even the last few steps to the lip are unsafe.
    // Keep at least the start of this walk, including after a world link.
    fn approach_len(&self, nodes: &[u32], beyond: u32) -> usize {
        let lip = self.position(*nodes.last().unwrap());
        if lip[2] - self.position(beyond)[2] < crate::fall::KILLS_FROM_M {
            return nodes.len();
        }
        nodes
            .iter()
            .rposition(|&n| dist2(&self.position(n), &lip) >= 3.)
            .map_or(1, |i| i + 1)
    }

    fn update_edges(&mut self, edges: &std::collections::HashSet<(u32, u32)>, add: &[(u32, u32)]) {
        self.update_routes(edges, add, &[]);
    }

    fn update_routes(
        &mut self,
        edges: &std::collections::HashSet<(u32, u32)>,
        add: &[(u32, u32)],
        walks: &[(u32, u32)],
    ) {
        for &(a, b) in add {
            if self.falls.climb(a, b).is_some() {
                continue;
            }
            if let Some(stop) = self.shelf_stop(a, b) {
                self.falls.pending.insert((a, b));
                self.falls.ways.insert((a, b), stop);
            } else {
                let kind = if self.map == MapName::Dlc
                    && [self.position(a), self.position(b)] == shelf::ROOF
                {
                    NoteKind::Jump
                } else {
                    NoteKind::Drop
                };
                self.falls.ledges.insert((a, b), kind);
            }
            if self.falls.from.is_empty() {
                self.falls.from.resize(self.pos.len().div_ceil(64), 0);
            }
            self.falls.from[a as usize / 64] |= 1 << (a % 64);
        }
        // The new links by their start. A table brings millions: no list of
        // pairs both ways, and none to sort.
        let nodes = self.node_count();
        let both = || {
            let back = walks.iter().map(|&(a, b)| (b, a));
            add.iter().chain(walks).copied().chain(back)
        };
        let mut from = vec![0u32; nodes + 1];
        both().for_each(|(a, _)| from[a as usize + 1] += 1);
        for a in 0..nodes {
            from[a + 1] += from[a];
        }
        let mut next = from.clone();
        let mut added = vec![0u32; from[nodes] as usize];
        for (a, b) in both() {
            let at = &mut next[a as usize];
            added[*at as usize] = b;
            *at += 1;
        }
        drop(next);
        let mut first = Vec::with_capacity(nodes + 1);
        first.push(0);
        let mut to = Vec::with_capacity(self.edge_count() + added.len());
        for a in 0..nodes as u32 {
            let start = to.len();
            to.extend(
                self.edges(a)
                    .filter(|&b| edges.is_empty() || !edges.contains(&(a, b))),
            );
            let new = &added[from[a as usize] as usize..from[a as usize + 1] as usize];
            if !new.is_empty() {
                to.extend_from_slice(new);
                to[start..].sort_unstable();
            }
            first.push(to.len() as u32);
        }
        drop((from, added));
        let g = Self::with_parts(self.map, self.pos.clone(), self.index.clone(), first, to);
        self.ways = g.ways;
        self.comp = g.comp;
    }

    /// For all-gates-open diagnostics. Keep the gate baseline intact
    /// while requiring exactly the same short-drop evidence as in play.
    pub fn open_walk(mut self) -> Self {
        if !self.falls.pending.is_empty() {
            let edges = std::mem::take(&mut self.falls.pending);
            self.update_edges(&edges, &[]);
        }
        self
    }

    /// The jump or drop from `a` to `b` that was checked by hand.
    fn checked(&self, a: u32, b: u32) -> Option<&crate::fall::FallWay> {
        if !self.falls.marked(a) {
            return None;
        }
        self.falls.ways.get(&(a, b)).filter(|w| w.checked())
    }

    /// A deep representative step may be a slope, several ledges or
    /// a scripted landing. Without verified intermediate support it is
    /// unsafe to draw as a walk. Keep explicit ladders and lifts distinct.
    fn uncertain_descent(&self, a: u32, b: u32) -> bool {
        // The body walked it: how it lands is known.
        if self.judged(a, b) {
            return false;
        }
        // Asked of every step when a world is made: most are level, and
        // nothing is known of their start.
        let deep = self.position(a)[2] - self.position(b)[2] >= crate::fall::HURTS_FROM_M;
        if !deep && !self.falls.marked(a) {
            return false;
        }
        if self.checked(a, b).is_some() || self.staged(a, b).is_some() || self.pipe_slope(a, b) {
            return false;
        }
        if self.falls.marked(a)
            && (self.falls.pending.contains(&(a, b))
                || self.falls.ways.contains_key(&(a, b))
                || self.falls.depth(a, b).is_some())
        {
            return true;
        }
        deep && self.falls.climb(a, b).is_none() && !self.falls.ledges.contains_key(&(a, b))
    }

    /// Include small one-way steps even when an older file only
    /// retained the damaging falls in its sidecar.
    pub fn descent_action(&self, a: u32, b: u32) -> Option<crate::ways::actions::Action> {
        if a as usize >= self.node_count() || !self.edges(a).contains(&b) {
            return None;
        }
        if self.is_altered(a, b) {
            return None;
        }
        if self.checked(a, b).is_some() || self.staged(a, b).is_some() {
            return self.descent_stop(a, b).action.map(|a| *a);
        }
        if !self.uncertain_descent(a, b)
            && ((self.position(a)[2] - self.position(b)[2] >= 3.
                && !self.falls.ledges.contains_key(&(a, b)))
                || self.position(a)[2] <= self.position(b)[2]
                || self.unproved(a, b)
                || (self.edges(b).contains(&a) && !self.judged(a, b))
                || self.falls.climb(a, b).is_some())
        {
            return None;
        }
        let mut action = *self.descent_stop(a, b).action?;
        if !self.uncertain_descent(a, b) {
            action.cost_m = 0.;
            let phase = &mut action.phases[0];
            phase.instruction = match self.falls.ledges.get(&(a, b)) {
                Some(NoteKind::Jump) if self.judged(a, b) => {
                    phase.step = crate::ways::actions::Step::Jump;
                    "Run straight on and jump at the edge."
                }
                Some(_) if self.judged(a, b) => "Drop down here, straight on.",
                Some(NoteKind::Jump) => {
                    phase.step = crate::ways::actions::Step::Jump;
                    "Run northwest about 8 m and jump just before the edge to the lower roof."
                }
                Some(_) => "Drop down here. Check the landing first.",
                None => "Step down to the lower ground",
            }
            .into();
        }
        Some(action)
    }

    fn descent_stop(&self, a: u32, b: u32) -> Blocked {
        let way = self
            .falls
            .ways
            .get(&(a, b))
            .cloned()
            .unwrap_or_else(|| crate::fall::FallWay {
                from: a,
                to: b,
                at: self.position(a),
                landing: Some(self.position(b)),
                depth_m: self
                    .falls
                    .depth(a, b)
                    .unwrap_or(self.position(a)[2] - self.position(b)[2]),
                kind: "graph".into(),
                via: String::new(),
                block: String::new(),
                cut: false,
            });
        let says: String = if way.kind == shelf::HAZARD {
            "Stop here. The first fall costs about 41% of maximum HP. Missing the narrow beam below can be fatal.".into()
        } else if way.kind == shelf::RIDGE {
            "Stop here. Jump forward over the ridge to continue.".into()
        } else if way.kind == "staged" {
            "Stop here. The intermediate landings or scripted fall are unverified.".into()
        } else if way.kind == crate::fall::GAP {
            "Stop here. The jump is unverified.".into()
        } else if self.falls.shut.contains(&(a, b)) {
            "Stop here. No way down is known: the collision shows no opening below.".into()
        } else if self.falls.depth(a, b).is_some() {
            "Stop here. The descent is unverified and can cost health.".into()
        } else {
            "Stop here. The descent is unverified.".into()
        };
        let mut action = crate::ways::actions::Action::descent(
            self.map,
            &way,
            self.position(a),
            self.position(b),
            &says,
        );
        if let Some(kind) = self.staged(a, b) {
            action.phases[0].instruction = Self::descent_words(kind, &way);
        }
        let says = action.phases[0].instruction.clone();
        Blocked {
            action: Some(Box::new(action)),
            inactive: false,
            leads_to: None,
            id: 0,
            kind: crate::ways::GateKind::Descent,
            says,
            named: None,
            go: None,
            go_only: false,
            stance: None,
            at: self.position(a),
            map: self.map.as_str().to_string(),
            item: None,
            item_held: None,
            needs: Vec::new(),
            lever: None,
            descent: Some(way),
            boss: None,
        }
    }

    /// Costs on top of link length from the build's `leaps.json`.
    /// Prefer detours around uncertain climbs or drops ([`LEAP_COST_M`],
    /// [`SHUT_COST_M`]). Stop before a known barrier ([`OBSTRUCTION_COST_M`]).
    /// Edges the graph does not hold are ignored.
    pub fn set_leaps(&mut self, edges: &[(u32, u32, f32)]) {
        self.take_leaps(edges.to_vec());
    }

    /// The same for a list that is not needed any more: it is not copied.
    fn take_leaps(&mut self, mut held: Vec<(u32, u32, f32)>) {
        held.retain(|&(a, b, m)| {
            m.is_finite() && m >= 0.0 && (a as usize) < self.pos.len() && self.edges(a).contains(&b)
        });
        // An older, cheaper leap must never mask a hard stop.
        held.sort_unstable_by(|a, b| {
            (a.0, a.1)
                .cmp(&(b.0, b.1))
                .then_with(|| b.2.total_cmp(&a.2))
        });
        held.dedup_by_key(|l| (l.0, l.1));
        held.shrink_to_fit();
        let mut from = vec![0; self.pos.len().div_ceil(64)];
        for &(a, ..) in &held {
            from[a as usize / 64] |= 1 << (a % 64);
        }
        (self.falls.leap, self.falls.leap_from) = (held, from);
        self.falls.index_leaps();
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

    fn descent_words(kind: NoteKind, way: &crate::fall::FallWay) -> String {
        if kind == NoteKind::Descent {
            format!(
                "{}. {}",
                way.via.trim_end_matches('.'),
                crate::fall::MISS_KILLS
            )
        } else {
            way.via.clone()
        }
    }

    fn stops_walk(&self, a: u32, b: u32) -> bool {
        self.falls.obstructed(a, b) || self.staged(a, b) == Some(NoteKind::Descent)
    }

    // The edge participates in reachability, but its intermediate
    // landings are not graph nodes. Put the cue on the last safe point.
    fn continuation(&self, a: u32, b: u32, at: Point) -> Option<WayNote> {
        if self.falls.obstructed(a, b) || self.staged(a, b) != Some(NoteKind::Descent) {
            return None;
        }
        let way = &self.falls.ways[&(a, b)];
        Some(WayNote {
            kind: NoteKind::Descent,
            at,
            down_m: way.depth_m,
            hp_pct: 0,
            text: Some(Self::descent_words(NoteKind::Descent, way)),
        })
    }

    /// Actions on the walk, in traversal order.
    fn notes_on(&self, nodes: &[u32]) -> Vec<WayNote> {
        let mut hurts = if self.stock_survey {
            self.hurts_on(hurts::Pools::of(self.map), nodes)
        } else {
            Vec::new()
        }
        .into_iter()
        .peekable();
        nodes
            .windows(2)
            .enumerate()
            .filter_map(|(i, w)| {
                // An action at the same step comes first; the words then
                // come a step later.
                self.action_on(w).or_else(|| {
                    let (_, mut note) = hurts.next_if(|(from, _)| *from <= i)?;
                    note.at = self.position(w[0]);
                    Some(note)
                })
            })
            .collect()
    }

    /// What to do or know at the step `w[0]` to `w[1]`.
    fn action_on(&self, w: &[u32]) -> Option<WayNote> {
        let mut note = self.known_action(w)?;
        if self.is_altered(w[0], w[1]) {
            // What it leads through is still there to be known.
            let through = self.leads_through(w[0], w[1]).unwrap_or_default();
            note.text = Some(format!("{through} {UNPROVED}").trim_start().into());
        }
        Some(note)
    }

    fn known_action(&self, w: &[u32]) -> Option<WayNote> {
        let [a, b] = self
            .ladder_ends(w[0], w[1])
            .or_else(|| self.morne_rungs(w[0], w[1]))
            .or_else(|| self.pit_jump(w[0], w[1]))
            .or_else(|| self.coast_line(w[0], w[1]).map(|l| [l[2], l[3]]))
            .unwrap_or([self.position(w[0]), self.position(w[1])]);
        if let Some([edge, landing]) = self.crown_jump(w[0], w[1]) {
            return Some(WayNote {
                kind: NoteKind::Jump,
                at: edge,
                down_m: edge[2] - landing[2],
                hp_pct: 0,
                text: Some(format!(
                    "Take a running jump to the lower roof. {}",
                    crate::fall::MISS_KILLS
                )),
            });
        }
        let ride = (self.gates.on(w[0], w[1]).iter())
            .find_map(|&(_, _, k)| self.gates.gates[k as usize].moves_itself());
        if let Some(what) = ride {
            let up = a[2] < b[2];
            return Some(WayNote {
                kind: NoteKind::Lift,
                at: a,
                down_m: a[2] - b[2],
                hp_pct: 0,
                text: Some(format!("Ride {what} {}", if up { "up" } else { "down" })),
            });
        }
        if let Some(d) = self.falls.depth(w[0], w[1]) {
            return Some(WayNote {
                kind: NoteKind::Drop,
                at: a,
                down_m: d,
                hp_pct: crate::fall::hp_lost_pct(d),
                text: if self.judged(w[0], w[1]) {
                    self.judged_words(NoteKind::Drop, w[0], w[1])
                } else {
                    None
                },
            });
        }
        let kind = self
            .falls
            .ledges
            .get(&(w[0], w[1]))
            .copied()
            .or_else(|| self.falls.climb(w[0], w[1]));
        let Some(kind) = kind else {
            if let Some(words) = self.leads_through(w[0], w[1]) {
                return Some(WayNote {
                    kind: if self.unproved(w[0], w[1]) {
                        NoteKind::Unproved
                    } else {
                        NoteKind::Through
                    },
                    at: a,
                    down_m: a[2] - b[2],
                    hp_pct: 0,
                    text: Some(words.into()),
                });
            }
            return self.unproved(w[0], w[1]).then(|| WayNote {
                kind: NoteKind::Unproved,
                at: a,
                down_m: a[2] - b[2],
                hp_pct: 0,
                text: Some(UNPROVED.into()),
            });
        };
        // A level step at a ladder's or lift's foot is no climb:
        // with no height its note said "down" (finding 22).
        if matches!(kind, NoteKind::Ladder | NoteKind::Lift) && (a[2] - b[2]).abs() < 1.0 {
            return None;
        }
        // A drop of the network from the height the game takes health at says
        // so. Below it none was lost, unlike the survey's drops, which are only
        // good to a metre.
        use crate::fall::{HURT_IN_GAME_M, KILLS_FROM_M, hp_lost_pct};
        let down_m = a[2] - b[2];
        let hurts = kind == NoteKind::Drop && (HURT_IN_GAME_M..KILLS_FROM_M).contains(&down_m);
        Some(WayNote {
            kind,
            at: a,
            down_m,
            hp_pct: if hurts { hp_lost_pct(down_m) } else { 0 },
            text: if self.judged(w[0], w[1]) {
                self.judged_words(kind, w[0], w[1])
            } else {
                self.falls
                    .ways
                    .get(&(w[0], w[1]))
                    .filter(|way| way.checked() || self.staged(w[0], w[1]).is_some())
                    .map(|way| Self::descent_words(kind, way))
            },
        })
    }

    /// Nodes in the index cells within `r` metres of `(x, y)`, but those
    /// the world state leaves out.
    fn near(&self, x: f32, y: f32, r: f32) -> impl Iterator<Item = u32> + '_ {
        self.index.near(x, y, r).filter(move |&n| self.available(n))
    }

    fn available(&self, n: u32) -> bool {
        self.on_map(n, false)
    }

    fn on_map(&self, n: u32, include_flooded: bool) -> bool {
        let p = self.position(n);
        !lost_support(self.map, p, p)
            && (self.off.is_empty() || !self.is_off(n))
            && (include_flooded || !self.flooded.iter().any(|&i| self.gates.gates[i].floods(&p)))
    }

    // Distinct regions can quantize to exactly the same XYZ. A parallel
    // edge between the same two positions crosses the same barrier, even
    // when an older cut names only one region. Preserve the direction,
    // floor and every predicate, both on build and on cache read.
    fn bind_gates(&mut self, gates: GateTable) {
        let mut gates = gates.coalesce();
        let mut extra = Vec::new();
        for &(a, b, k) in &gates.edges {
            let (p, q) = (self.position(a), self.position(b));
            if p == q {
                continue;
            }
            for u in self.index.near(p[0], p[1], 0.) {
                if self.position(u) != p {
                    continue;
                }
                for v in self.edges(u) {
                    if (u, v) != (a, b) && self.position(v) == q {
                        extra.push((u, v, k));
                    }
                }
            }
        }
        // Sorted also when nothing came in: `GateTable::on` needs it.
        gates.edges.extend(extra);
        gates.edges.sort_unstable();
        gates.edges.dedup();
        self.gates = Arc::new(gates);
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
    /// with all their edges. Unknown flags grant no passage.
    pub fn with_state(&self, state: &WorldState) -> Option<Graph> {
        let beyond = self.beyond_in(state);
        let g = self.with_gates(state);
        if beyond == self.beyond {
            return g;
        }
        let mut g = g.unwrap_or_else(|| {
            let mut g = self.with_ways(Changed::default());
            g.source_digest = self.source_digest;
            g.ground_digest = self.ground_digest;
            g
        });
        g.beyond = beyond;
        Some(g)
    }

    /// The graph with the ways shut that `state` shuts.
    fn with_gates(&self, state: &WorldState) -> Option<Graph> {
        if self.gates.is_empty()
            && !state.proven_falls_only()
            && self.falls.pending.is_empty()
            && !self.has_shafts()
        {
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
        // Every predicate on a shared edge must allow the traversal.
        let mut closed: std::collections::HashSet<_> = t
            .edges
            .iter()
            .filter(|&&(a, b, id)| {
                !open[id as usize]
                    && !t.gates[id as usize].passable_closed(
                        state,
                        &self.position(a),
                        &self.position(b),
                    )
            })
            .map(|&(a, b, _)| (a, b))
            .collect();
        // Shut by the missing platform alone.
        let mut shut: Vec<_> = (self.open_steps(state))
            .filter(|&(a, b, _)| !closed.contains(&(a, b)))
            .collect();
        closed.extend(shut.iter().map(|&(a, b, _)| (a, b)));
        let flooded: Vec<_> = t
            .gates
            .iter()
            .enumerate()
            .filter_map(|(i, gate)| (!open[i] && gate.area.is_some()).then_some(i))
            .collect();
        if off.is_empty()
            && closed.is_empty()
            && flooded.is_empty()
            && !state.proven_falls_only()
            && self.falls.pending.is_empty()
        {
            return None;
        }
        let other_city = |n: u32| {
            let i = off.partition_point(|r| r[1] <= n);
            off.get(i).is_some_and(|r| n >= r[0])
        };
        let wet = |n: u32| {
            flooded
                .iter()
                .any(|&i| t.gates[i].floods(&self.position(n)))
        };
        shut.retain(|&(a, b, _)| {
            ![a, b].into_iter().any(|n| other_city(n) || wet(n))
                && !self.falls.pending.contains(&(a, b))
        });
        let mut removed: HashMap<u32, Vec<_>> = HashMap::new();
        let inactive: std::collections::HashSet<_> = t
            .edges
            .iter()
            .filter(|&&(a, b, id)| {
                t.gates[id as usize].inactive(state, &self.position(a), &self.position(b))
            })
            .map(|&(a, b, _)| (a, b))
            .collect();
        let mut changed = Changed::default();
        let mut left = Vec::new();
        // Few points have a closed step: the others need no lookup.
        let mut shuts = vec![false; self.node_count()];
        for &(a, _) in &closed {
            shuts[a as usize] = true;
        }
        for a in 0..self.node_count() as u32 {
            left.clear();
            if !other_city(a) && !wet(a) {
                for b in self.edges(a) {
                    if other_city(b) {
                        continue;
                    }
                    if wet(b)
                        || (shuts[a as usize] && closed.contains(&(a, b)))
                        || (self.falls.marked(a) && self.falls.pending.contains(&(a, b)))
                        // A hard stop supplies only a safe approach, even
                        // without inventory. Keep it for the same guidance
                        // in a live world.
                        || (state.proven_falls_only() && self.uncertain_descent(a, b)
                            && !self.falls.obstructed(a,b))
                    {
                        let cost = if inactive.contains(&(a, b)) {
                            INACTIVE_COST_M
                        } else {
                            NEED_COST_M
                        };
                        removed.entry(a).or_default().push((b, cost));
                        continue;
                    }
                    left.push(b);
                }
            } else if !other_city(a) {
                // A drain opens the way through the flooded district.
                // Never restore a different version of the city.
                for b in self.edges(a) {
                    if !other_city(b) {
                        removed.entry(a).or_default().push((b, 0.));
                    }
                }
            }
            if left.len() < self.edges(a).len() {
                changed.set(a, &left);
            }
        }
        let no_floor = self.open_shafts(state);
        if off.is_empty() && flooded.is_empty() && changed.is_empty() && no_floor.is_empty() {
            return None;
        }
        let mut g = self.with_ways(changed);
        g.closed = removed;
        g.off = off;
        g.no_floor = no_floor;
        g.shut = shut;
        g.flooded = flooded;
        for &(a, b) in &closed {
            if a != b && g.position(a) == g.position(b) {
                g.ambiguous.extend([a, b]);
            }
        }
        g.source_digest = self.source_digest;
        g.ground_digest = self.ground_digest;
        Some(g)
    }

    /// The graph with other links at the nodes in `changed`. Same nodes:
    /// the gates, the drops that hurt and the climbs hold (stage 61).
    fn with_ways(&self, changed: Changed) -> Graph {
        let ways = self.ways.with(changed);
        Graph {
            source_digest: None,
            ground_digest: None,
            map: self.map,
            pos: self.pos.clone(),
            comp: self.comp.with(&ways),
            ways,
            index: self.index.clone(),
            gates: self.gates.clone(),
            closed: HashMap::new(),
            off: Vec::new(),
            shafts: self.shafts.clone(),
            no_floor: Vec::new(),
            shut: Vec::new(),
            flooded: Vec::new(),
            ambiguous: Default::default(),
            inside: self.inside.clone(),
            dungeons: self.dungeons.clone(),
            falls: self.falls.clone(),
            stock_survey: self.stock_survey,
            exact: self.exact.clone(),
            beyond: self.beyond.clone(),
        }
    }

    pub(crate) fn unique_node(&self, p: Point) -> Option<u32> {
        let mut ids = self
            .index
            .near(p[0], p[1], 0.)
            .filter(|&n| self.position(n) == p);
        let n = ids.next()?;
        (ids.next().is_none() && self.available(n)).then_some(n)
    }

    /// Only actual walking links. Check both directions even for a
    /// one-sided gate, and keep away from the activation point of gates
    /// on parallel links. Never infer a link from the smoothed line.
    pub(crate) fn wall_link(&self, a: u32, b: u32) -> Option<[Point; 2]> {
        if !self.walk_edge(a, b) {
            return None;
        }
        let p = self.position(a);
        let q = self.position(b);
        if (p[2] - q[2]).abs() > 1.0
            || dist2(&p, &q) < 0.75
            || [(a, b), (b, a)].iter().any(|&(u, v)| {
                self.falls.depth(u, v).is_some()
                    || self.falls.ledges.contains_key(&(u, v))
                    || self.falls.climb(u, v).is_some()
                    || self.crown_jump(u, v).is_some()
                    || self.falls.pending.contains(&(u, v))
                    || self.falls.ways.contains_key(&(u, v))
            })
            || !self.gates.on(b, a).is_empty()
            || self
                .gates
                .gates
                .iter()
                .any(|g| point_to_segment(&g.at, &p, &q) < 2.0)
        {
            return None;
        }
        Some([p, q])
    }

    /// Closes these links and, where a link comes with `true` (the player
    /// said it), every walk beside it through the same wall: the network has
    /// a point each half metre, and the way would else go round by the next.
    pub(crate) fn set_walls(&mut self, links: impl Iterator<Item = ([Point; 2], bool)>) {
        let mut walls = Vec::new();
        for ([p, q], wide) in links {
            if wide {
                self.across(&p, &q, &mut walls);
            }
            // Quantized positions may be shared by multiple graph nodes.
            for a in self
                .near(p[0], p[1], 0.1)
                .filter(|&n| self.position(n) == p)
            {
                for b in self.edges(a) {
                    if self.position(b) == q && self.wall_link(a, b).is_some() {
                        walls.push((a, b));
                        if self.wall_link(b, a).is_some() {
                            walls.push((b, a));
                        }
                    }
                }
            }
        }
        walls.sort_unstable();
        walls.dedup();
        // An extra set bit after reopening is harmless. Its lookup falls
        // through to the unchanged cost from the map.
        if !walls.is_empty() {
            self.falls.leap_from.resize(self.pos.len().div_ceil(64), 0);
            for &(a, _) in &walls {
                self.falls.leap_from[a as usize / 64] |= 1 << (a % 64);
            }
        }
        self.falls.walls = walls;
    }

    /// The walks through a wall square across the middle of `p` to `q`,
    /// [`WALL_SIDE_M`] to each side, on that floor.
    fn across(&self, p: &Point, q: &Point, walls: &mut Vec<(u32, u32)>) {
        let long = dist2(p, q);
        if long <= 0. {
            return;
        }
        let mid: Point = std::array::from_fn(|k| (p[k] + q[k]) * 0.5);
        let dir = [(q[0] - p[0]) / long, (q[1] - p[1]) / long];
        // Metres past the wall and along it.
        let place = |r: &Point| {
            let (x, y) = (r[0] - mid[0], r[1] - mid[1]);
            (x * dir[0] + y * dir[1], y * dir[0] - x * dir[1])
        };
        for a in self.near(mid[0], mid[1], WALL_SEEK_M) {
            let from = self.position(a);
            let (s, t) = place(&from);
            for b in self.edges(a) {
                let to = self.position(b);
                let (u, v) = place(&to);
                if (s < 0.) == (u < 0.) {
                    continue;
                }
                let k = s / (s - u);
                if (t + k * (v - t)).abs() <= WALL_SIDE_M
                    && (from[2] + k * (to[2] - from[2]) - mid[2]).abs() <= WALL_FLOOR_M
                    && self.walk_edge(a, b)
                {
                    walls.push((a, b));
                }
            }
        }
    }

    /// Only ordinary walking spans may be refined together. Preserve
    /// even an open gate as a boundary between the regions on each side.
    pub fn walk_edge(&self, a: u32, b: u32) -> bool {
        (a as usize) < self.node_count()
            && (b as usize) < self.node_count()
            && self.edges(a).contains(&b)
            && !self.uncertain_descent(a, b)
            && !self.falls.ledges.contains_key(&(a,b))
            && self.falls.climb(a, b).is_none()
            // A descent this large can require several intermediate
            // landings even when no fall sidecar names the edge.
            && self.position(a)[2] - self.position(b)[2] < crate::fall::HURTS_FROM_M
            && self.is_inside(a) == self.is_inside(b)
            && self.gates.on(a, b).is_empty()
    }

    /// Simplify only within uninterrupted walking runs. Preserve both
    /// ends of every action and the first node past a dungeon mouth.
    fn walk_points(&self, nodes: &[u32]) -> Vec<Point> {
        let mut out = Vec::new();
        let mut start = 0;
        let gates: std::collections::HashSet<_> =
            self.gates.edges.iter().map(|&(a, b, _)| (a, b)).collect();
        for (i, w) in nodes.windows(2).enumerate() {
            if self.falls.marked(w[0])
                || gates.contains(&(w[0], w[1]))
                || self.is_inside(w[0]) != self.is_inside(w[1])
            {
                out.extend(smooth(&self.walking_line(&nodes[start..=i]).0));
                if let Some(steps) = self.steering(w[0], w[1]) {
                    out.extend(steps);
                }
                start = i + 1;
            }
        }
        out.extend(smooth(&self.walking_line(&nodes[start..]).0));
        out
    }

    /// Return the first actual excluded edge and its reachable prefix.
    /// Never extend that prefix to the door's decorative map marker.
    pub fn blocked_prefix(
        &self,
        found: &Found,
        state: &WorldState,
    ) -> Option<(Blocked, Vec<Point>, Vec<WayNote>)> {
        self.blocked_walk(&found.nodes, found.origin, state)
    }

    fn blocked_walk(
        &self,
        nodes: &[u32],
        origin: Point,
        state: &WorldState,
    ) -> Option<(Blocked, Vec<Point>, Vec<WayNote>)> {
        if !state.known
            || (self.gates.is_empty()
                && !state.proven_falls_only()
                && self.falls.pending.is_empty()
                && !self.has_shafts())
        {
            return None;
        }
        let edges: HashMap<_, _> = nodes
            .windows(2)
            .enumerate()
            .map(|(i, w)| ((w[0], w[1]), i))
            .collect();
        let barrier = self
            .gates
            .edges
            .iter()
            .filter_map(|&(a, b, id)| {
                let &i = edges.get(&(a, b))?;
                let gate = &self.gates.gates[id as usize];
                (!gate.open_in(state)
                    && !gate.passable_closed(state, &self.position(a), &self.position(b)))
                .then_some((i, gate))
            })
            .chain(nodes.windows(2).enumerate().filter_map(|(i, w)| {
                let gate = self.open_shaft(w[0], w[1], state)?;
                Some((i, gate))
            }))
            // An imp seal that lets a door be opened speaks before the door.
            .min_by_key(|&(i, g)| (i, g.kind != crate::ways::GateKind::Seal));
        let descent = nodes.windows(2).position(|w| {
            self.falls.pending.contains(&(w[0], w[1]))
                || (state.proven_falls_only() && self.uncertain_descent(w[0], w[1]))
        });
        let (i, blocked) = match (barrier, descent) {
            // At a flooded drop the lever changes the water, never the
            // landing evidence. Keep the player at the lip in both states.
            (Some((i, gate)), Some(j)) if i == j && gate.kind == crate::ways::GateKind::Flood => {
                (i, self.descent_stop(nodes[i], nodes[i + 1]))
            }
            (Some((i, gate)), d) if d.is_none_or(|j| i <= j) => {
                let mut blocked = Blocked::of(gate, self.map.as_str(), state);
                let mut action = gate.action(
                    self.map,
                    self.position(nodes[i]),
                    self.position(nodes[i + 1]),
                    state,
                );
                action.regions = Some([nodes[i], nodes[i + 1]]);
                let above_door = action.side == crate::ways::actions::Side::Upper
                    && matches!(
                        gate.kind,
                        crate::ways::GateKind::Key
                            | crate::ways::GateKind::OneWay
                            | crate::ways::GateKind::Door
                    );
                let inactive = gate.inactive(state, &action.approach.at, &action.exit.at);
                // A lift's record stands at its upper stop.
                if above_door || gate.lift.is_some() {
                    blocked.at = action.approach.at;
                }
                if above_door || inactive || state.live() {
                    blocked.says = action.instruction();
                }
                blocked.inactive = inactive;
                blocked.action = Some(Box::new(action));
                if gate.area.is_some() {
                    let dry = self.position(nodes[i]);
                    if gate.floods(&dry) {
                        return None;
                    }
                    blocked.at = self.position(nodes[i + 1]);
                }
                (i, blocked)
            }
            (_, Some(i)) => (i, self.descent_stop(nodes[i], nodes[i + 1])),
            _ => return None,
        };
        let prefix = &nodes[..=i];
        // The diagnostic search ran on the unfiltered graph. Its own
        // starting attachment may already be beyond a different gate.
        if self.crosses_in(origin, self.position(prefix[0]), Some(state)) {
            return None;
        }
        if self.gates.nodes.iter().any(|&(a, b, id)| {
            !self.gates.gates[id as usize].open_in(state)
                && prefix.iter().any(|&n| (a..b).contains(&n))
        }) {
            return None;
        }
        let mut points = self.walk_points(prefix);
        let mut notes = self.notes_on(prefix);
        self.academy_bridge(&mut points, &mut notes, None);
        Some((blocked, points, notes))
    }

    /// The first hidden wall still standing on the way `from` -> `points`
    /// -> `goal` (stage 67): how many of the points lie before it, where
    /// to stop in front of it, and what it says. `from` and `goal` are the
    /// player and the waypoint themselves, when their heights are known:
    /// near a wall the node next to them can lie behind it.
    pub fn standing_wall(
        &self,
        from: Option<Point>,
        points: &[Point],
        goal: Option<Point>,
        state: &WorldState,
    ) -> Option<(usize, Point, Blocked)> {
        let walls: Vec<bool> = self
            .gates
            .gates
            .iter()
            .map(|g| g.kind == crate::ways::GateKind::Wall && !g.open_in(state))
            .collect();
        if !walls.contains(&true) {
            return None;
        }
        let bits = |p: &Point| p.map(f32::to_bits);
        let edges: HashMap<_, _> = self
            .gates
            .edges
            .iter()
            .filter(|e| walls[e.2 as usize])
            .map(|&(a, b, k)| ((bits(&self.position(a)), bits(&self.position(b))), k))
            .collect();
        let side = |g: &crate::ways::Gate, p: &Point| {
            let n = g.front.unwrap_or_default();
            (p[0] - g.at[0]) * n[0] + (p[1] - g.at[1]) * n[1]
        };
        // Where the step meets the wall's plane, as a part of the step.
        let meets = |g: &crate::ways::Gate, p: &Point, q: &Point| {
            let (u, v) = (side(g, p), side(g, q));
            (u * v < 0.).then(|| u / (u - v))
        };
        let on = |p: &Point, q: &Point, t: f32| std::array::from_fn(|i| p[i] + (q[i] - p[i]) * t);
        let hop = |p: &Point, q: &Point| {
            self.gates.gates.iter().enumerate().find_map(|(k, g)| {
                let at: Point = on(p, q, walls[k].then(|| meets(g, p, q))??);
                (dist2(&at, &g.at) <= WALL_REACH_M && (-2.5..=4.).contains(&(at[2] - g.at[2])))
                    .then_some(k as u16)
            })
        };
        // Every step through a wall: the points before it, its two ends.
        let mut steps: Vec<(usize, Point, Point, u16)> = Vec::new();
        if let Some((p, q)) = from.zip(points.first().copied()) {
            steps.extend(hop(&p, &q).map(|k| (0, p, q, k)));
        }
        steps.extend(points.windows(2).enumerate().filter_map(|(i, w)| {
            let k = *edges.get(&(bits(&w[0]), bits(&w[1])))?;
            Some((i + 1, w[0], w[1], k))
        }));
        if let Some((p, q)) = points.last().copied().zip(goal) {
            steps.extend(hop(&p, &q).map(|k| (points.len(), p, q, k)));
        }
        // A cell can reach under the wall, with its node behind it: a
        // route along the wall then steps over and back right there. Only
        // one that stays on the other side goes through.
        let mut i = 0;
        let (kept, p, q, k) = loop {
            let &(kept, p, q, k) = steps.get(i)?;
            let at = self.gates.gates[k as usize].at;
            let back = steps.get(i + 1).is_some_and(|n| {
                n.3 == k
                    && points[kept..n.0]
                        .iter()
                        .all(|p| dist2(p, &at) <= WALL_BACK_M)
            });
            if !back {
                break (kept, p, q, k);
            }
            i += 2;
        };
        let gate = &self.gates.gates[k as usize];
        let stop = meets(gate, &p, &q).map_or(p, |t| {
            on(&p, &q, (t - 0.6 / dist3(&p, &q).max(0.6)).max(t * 0.5))
        });
        let mut blocked = Blocked::of(gate, self.map.as_str(), state);
        blocked.action = Some(Box::new(gate.action(self.map, p, q, state)));
        Some((kept, stop, blocked))
    }

    /// Whether a path found here rides a lift that is not active yet
    /// (stage 67).
    pub fn rides_inactive(&self, found: &Found, state: &WorldState) -> bool {
        let edges: std::collections::HashSet<_> =
            found.nodes.windows(2).map(|w| (w[0], w[1])).collect();
        self.gates.edges.iter().any(|&(a, b, id)| {
            edges.contains(&(a, b))
                && self.gates.gates[id as usize].inactive(
                    state,
                    &self.position(a),
                    &self.position(b),
                )
        })
    }

    /// The graph with every way but the lifts that are not active yet:
    /// what is left can be opened, called or ridden by the player.
    pub fn without_inactive(&self, state: &WorldState) -> Option<Graph> {
        let closed: std::collections::HashSet<_> = self
            .gates
            .edges
            .iter()
            .filter(|&&(a, b, id)| {
                self.gates.gates[id as usize].inactive(state, &self.position(a), &self.position(b))
            })
            .map(|&(a, b, _)| (a, b))
            .collect();
        (!closed.is_empty()).then(|| self.without_edges(&closed))
    }

    fn without_edges(&self, closed: &std::collections::HashSet<(u32, u32)>) -> Graph {
        let mut changed = Changed::default();
        let ends: std::collections::BTreeSet<u32> = closed.iter().map(|e| e.0).collect();
        for a in ends {
            let all = self.edges(a);
            let left: Vec<u32> = all.clone().filter(|&b| !closed.contains(&(a, b))).collect();
            if left.len() < all.len() {
                changed.set(a, &left);
            }
        }
        let mut g = self.with_ways(changed);
        g.off = self.off.clone();
        g.no_floor = self.no_floor.clone();
        g.shut = self.shut.clone();
        g.flooded = self.flooded.clone();
        g.ambiguous = self.ambiguous.clone();
        g
    }

    /// [`Self::find`] for saying which closed way to go to (stage 67): a
    /// way over a lift that is not active yet is taken only when no other
    /// way reaches the goal.
    pub fn find_usable(
        &self,
        from: Point,
        have_height: bool,
        to: [f32; 2],
        to_h: Option<f32>,
        state: &WorldState,
    ) -> Result<Found, NoPath> {
        let found = self.find(from, have_height, to, to_h)?;
        if self.rides_inactive(&found, state)
            && let Some(g) = self.without_inactive(state)
            && let Ok(other) = g.find(from, have_height, to, to_h)
            && (found.ends_short || !other.ends_short)
            && found
                .points
                .last()
                .zip(other.points.last())
                .is_some_and(|(a, b)| dist2(a, b) <= 3. && (a[2] - b[2]).abs() <= 3.)
        {
            return Ok(other);
        }
        Ok(found)
    }

    pub fn blocked_on(&self, found: &Found, state: &WorldState) -> Option<Blocked> {
        self.blocked_prefix(found, state).map(|x| x.0)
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

    /// Whether `node` stands on dungeon `d`'s ground: one of its own nodes,
    /// or a point of the map network beside them. The network's points come
    /// after the game's in the graph, so no dungeon's range holds them.
    pub fn stands_in(&self, d: &InsideDungeon, node: u32) -> bool {
        const BESIDE_M: f32 = 8.;
        const LEVEL_M: f32 = 3.;
        if (d.range[0]..d.range[1]).contains(&node) {
            return true;
        }
        let q = self.position(node);
        self.dungeon_of(node).is_none()
            && (d.range[0]..d.range[1]).any(|n| {
                let p = self.position(n);
                dist2(&p, &q) <= BESIDE_M && (p[2] - q[2]).abs() <= LEVEL_M
            })
    }

    pub fn dungeons(&self) -> &[InsideDungeon] {
        &self.dungeons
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

    /// The walk to the ground nearest `at` that the player's own ground
    /// joins, within `r` metres and `dh` of height (stage 71): a mark on
    /// the far side of a shut door is reached up to the door.
    pub fn find_beside(
        &self,
        from: Point,
        have_height: bool,
        at: Point,
        r: f32,
        dh: f32,
    ) -> Option<Found> {
        let start = *self.start_candidates(&from, have_height).first()?;
        let comp = self.comp[start as usize];
        let mut near: Vec<(f32, u32)> = self
            .near(at[0], at[1], r)
            .filter(|&n| self.comp[n as usize] == comp && self.available(n))
            .filter(|&n| {
                let q = self.position(n);
                dist2(&q, &at) <= r && (q[2] - at[2]).abs() <= dh
            })
            .map(|n| (self.goal_score(n, [at[0], at[1]], Some(at[2])), n))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.iter().take(4).find_map(|&(_, n)| {
            let q = self.position(n);
            self.find(from, have_height, [q[0], q[1]], Some(q[2]))
                .ok()
                .filter(|f| !f.ends_short)
        })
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

    /// Lies in less memory from here on. For a graph that is ready: one
    /// that gets more links after this lies in full again.
    pub fn pack(&mut self) {
        self.ways.pack();
        // Adding a surveyed route or two had doubled the room of this list.
        Arc::make_mut(&mut self.pos).shrink_to_fit();
    }

    /// How many nodes the piece of the graph a node is in has.
    #[cfg(test)]
    pub(crate) fn piece_size(&self, node: u32) -> usize {
        let c = self.comp[node as usize];
        self.comp.iter().filter(|&x| x == c).count()
    }

    pub fn edge_count(&self) -> usize {
        self.ways.count()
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
    #[inline]
    pub fn edges(&self, node: u32) -> Edges<'_> {
        self.ways.of(node)
    }

    /// Nodes near the player, best first: horizontal distance plus height
    /// difference (weighted). Only an unknown-height tie has alternatives.
    fn start_candidates(&self, from: &Point, have_height: bool) -> Vec<u32> {
        let own = self.starts_beside(from, have_height);
        if !own.is_empty() || !have_height {
            return own;
        }
        // No ground of its own, a boss's marker over its lake say: a way on
        // from the place starts where the way to it ended.
        match self.marker_end([from[0], from[1]], Some(from[2])) {
            ([x, y], Some(up)) if [x, y, up] != *from => self.starts_beside(&[x, y, up], true),
            _ => own,
        }
    }

    fn starts_beside(&self, from: &Point, have_height: bool) -> Vec<u32> {
        let mut c: Vec<(f32, u32)> = self
            .near(from[0], from[1], START_RADIUS_M)
            .filter(|&n| (have_height || !self.is_inside(n)) && self.has_floor(n))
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
        self.pass_dead_ends(from, have_height, &mut c);
        // The closest compatible surface owns the start. A failed search
        // is not evidence for a passage to a neighbouring component.
        let Some(&(best, _)) = c.first() else {
            return Vec::new();
        };
        if c.iter()
            .take_while(|(score, _)| *score == best)
            .any(|(_, n)| self.ambiguous.contains(n))
        {
            return Vec::new();
        }
        c.iter()
            .take_while(|(score, _)| have_height || *score == best)
            .map(|&(_, n)| n)
            .filter(|&n| {
                let p = self.position(n);
                // One cell diagonal for the start. Emit no connector
                // even when the closest centre is across the cell.
                !self.ambiguous.contains(&n)
                    && dist2(&p, from) <= END_HOP_M * std::f32::consts::SQRT_2
                    && !self.crosses_cut(
                        [from[0], from[1], if have_height { from[2] } else { p[2] }],
                        p,
                    )
            })
            .take(if have_height { 1 } else { 3 })
            .collect()
    }

    /// A point of the calculated network that no step leaves is no start
    /// while the same floor has one that goes on right beside it.
    fn pass_dead_ends(&self, from: &Point, have_height: bool, c: &mut Vec<(f32, u32)>) {
        let dead = |n: u32| self.exact_node(n) && self.edges(n).is_empty();
        let Some(&(_, first)) = c.first().filter(|&&(_, n)| have_height && dead(n)) else {
            return;
        };
        let at = self.position(first);
        // A shut door may be all that makes it a dead end. What lies on the
        // way through it is behind the door, not beside the player.
        let shut: Vec<[f32; 2]> = (self.gates.edges.iter())
            .filter_map(|&(a, b, _)| match first {
                n if n == a => Some(b),
                n if n == b => Some(a),
                _ => None,
            })
            .map(|n| {
                let q = self.position(n);
                [q[0] - at[0], q[1] - at[1]]
            })
            .collect();
        let beside = c.iter().position(|&(_, n)| {
            let p = self.position(n);
            let behind = |d: &[f32; 2]| (p[0] - at[0]) * d[0] + (p[1] - at[1]) * d[1] > 0.;
            !dead(n)
                && dist2(&p, from) <= BESIDE_M
                && (p[2] - at[2]).abs() <= SAME_FLOOR_M
                && !shut.iter().any(behind)
                && (shut.is_empty() || !self.crosses_cut(*from, p))
        });
        if let Some(k) = beside {
            c.drain(..k);
        }
    }

    // Do not attach across a known directed cut, even within a cell.
    // The side plane is local to the cut, including its floor.
    fn crosses_cut(&self, from: Point, to: Point) -> bool {
        self.crosses_in(from, to, None)
    }

    fn crosses_in(&self, from: Point, to: Point, state: Option<&WorldState>) -> bool {
        let wet = |g: &crate::ways::Gate| g.floods(&from) || g.floods(&to);
        if lost_support(self.map, from, to)
            || self.flooded.iter().any(|&i| wet(&self.gates.gates[i]))
            || state.is_some_and(|s| self.gates.gates.iter().any(|g| wet(g) && !g.open_in(s)))
        {
            return true;
        }
        if from == to {
            return false;
        }
        self.gates.edges.iter().any(|&(a, b, id)| {
            let gate = &self.gates.gates[id as usize];
            // A lift closes its own shaft for walking. That is no wall
            // between its stop and the ground beside it.
            let stop = |p: &Point| dist3(&gate.at, p) < 0.5;
            if gate.lift.is_some() && (stop(&from) || stop(&to)) {
                return false;
            }
            // A state of the world has no doorway one could pass.
            if gate.area.is_some() || gate.kind.is_state() || dist3(&gate.at, &from) > 12.0 {
                return false;
            }
            let (p, q) = (self.position(a), self.position(b));
            if state.map_or_else(
                || self.edges(a).contains(&b),
                |s| gate.open_in(s) || gate.passable_closed(s, &p, &q),
            ) {
                return false;
            }
            let normal = gate.front.unwrap_or([q[0] - p[0], q[1] - p[1]]);
            let side = |v: Point| (v[0] - gate.at[0]) * normal[0] + (v[1] - gate.at[1]) * normal[1];
            let (u, v) = (side(from), side(to));
            u * v <= 0.0
                && (v - u) * (side(q) - side(p)) > 0.0
                && point_to_segment(&gate.at, &from, &to) <= 4.0
        })
    }

    fn short_of(&self, end: Point, to: [f32; 2], h: Option<f32>) -> bool {
        let (to, h) = self.end_of(to, h);
        let goal = [to[0], to[1], h.unwrap_or(end[2])];
        (!self.ambiguous.is_empty() && self.ambiguous.iter().any(|&n| self.position(n) == end))
            || dist2(&end, &goal) > END_HOP_M
            || (end[2] - goal[2]).abs() > START_HEIGHT_M
            || self.crosses_cut(end, goal)
    }

    /// Whether the graph knows the ground at a spot: some is as near as a
    /// path may end from it. Without a height of its own the spot counts
    /// as at `level`. False means the graph says nothing about the place,
    /// not that there is no way.
    pub fn grounded(&self, spot: &Goal, level: f32) -> bool {
        let (at, h) = self.end_of(spot.at, spot.h);
        let h = h.unwrap_or(level);
        self.near(at[0], at[1], END_HOP_M).any(|n| {
            let p = &self.pos[n as usize];
            dist2(p, &[at[0], at[1], h]) <= END_HOP_M && (p[2] - h).abs() <= START_HEIGHT_M
        })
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
        let (to, h) = self.end_of(to, h);
        let p = [to[0], to[1], 0.0];
        let mut best: HashMap<u32, (f32, f32, u32)> = HashMap::new();
        for n in self.near(to[0], to[1], GOAL_RADIUS_M) {
            if dist2(&self.pos[n as usize], &p) > GOAL_RADIUS_M
                || (h.is_none() && self.is_inside(n))
            {
                continue;
            }
            // Only a ride leads onto a platform that is away: it ends a path
            // where the piece has no other ground near.
            let away = if self.has_floor(n) { 0. } else { AWAY_GOAL_M };
            let score = self.goal_score(n, to, h);
            let e = best
                .entry(self.comp[n as usize])
                .or_insert((f32::INFINITY, f32::INFINITY, n));
            if score + away < e.0 {
                *e = (score + away, score, n);
            }
        }
        // Between the pieces its real distance counts.
        let mut out: Vec<(f32, u32)> = best.into_values().map(|(_, s, n)| (s, n)).collect();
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
        self.end_in(&self.goal_ends(to, to_h), comp, h)
    }

    /// The ends for [`Self::end_in`], from `known` when they are in it.
    fn known_ends(
        &self,
        to: [f32; 2],
        to_h: Option<f32>,
        known: Option<&KnownEnds>,
    ) -> Arc<GoalEnds> {
        let Some(known) = known else {
            return Arc::new(self.goal_ends(to, to_h));
        };
        let key = (to.map(f32::to_bits), to_h.map(f32::to_bits));
        if let Some(e) = known.0.lock().ok().and_then(|k| k.get(&key).cloned()) {
            return e;
        }
        let ends = Arc::new(self.goal_ends(to, to_h));
        if let Ok(mut k) = known.0.lock() {
            k.insert(key, ends.clone());
        }
        ends
    }

    fn goal_ends(&self, to: [f32; 2], to_h: Option<f32>) -> GoalEnds {
        if to_h.is_some() {
            return GoalEnds::Known(self.goal_candidates(to, to_h));
        }
        let p = [to[0], to[1], 0.0];
        let mut any = f32::INFINITY;
        let mut pieces: HashMap<u32, (f32, Vec<(f32, u32)>)> = HashMap::new();
        for n in self.near(to[0], to[1], GOAL_RADIUS_M) {
            let d = dist2(&self.pos[n as usize], &p);
            if d > GOAL_RADIUS_M || self.is_inside(n) || !self.has_floor(n) {
                continue;
            }
            any = any.min(d);
            let (mine, near) = pieces
                .entry(self.comp[n as usize])
                .or_insert((f32::INFINITY, Vec::new()));
            if d < *mine {
                *mine = d;
                near.retain(|c| c.0 <= d + 2.0);
            }
            if d <= *mine + 2.0 {
                near.push((d, n));
            }
        }
        GoalEnds::Loose(any, pieces)
    }

    /// [`Self::goal_in`] among the ends found before.
    fn end_in(&self, ends: &GoalEnds, comp: u32, h: f32) -> Option<u32> {
        let (any, pieces) = match ends {
            GoalEnds::Loose(any, pieces) => (*any, pieces),
            GoalEnds::Known(all) => {
                let any = all.first()?.0;
                if any == 0.0 {
                    return all
                        .first()
                        .filter(|(_, n)| self.comp[*n as usize] == comp)
                        .map(|&(_, n)| n);
                }
                return all
                    .iter()
                    .find(|(_, n)| self.comp[*n as usize] == comp)
                    .filter(|(mine, _)| *mine <= any + GOAL_DETOUR_M)
                    .map(|(_, n)| *n);
            }
        };
        let &(mine, ref near) = pieces.get(&comp)?;
        if (any <= END_HOP_M && mine > any) || mine > any + GOAL_DETOUR_M {
            return None;
        }
        near.iter()
            .min_by(|a, b| {
                let ha = (self.pos[a.1 as usize][2] - h).abs();
                let hb = (self.pos[b.1 as usize][2] - h).abs();
                ha.total_cmp(&hb).then(a.0.total_cmp(&b.0))
            })
            .map(|(_, n)| *n)
    }

    /// The node nearest `at` (pixel x, y and height) within `r` metres
    /// horizontally and `dh` metres of height, a metre of height counted
    /// [`HEIGHT_WEIGHT`] times: where a lift, a portal or a well stands
    /// on the graph.
    pub fn node_near(&self, at: Point, r: f32, dh: f32) -> Option<u32> {
        self.nearest(at, r, dh, false)
    }

    fn nearest(&self, at: Point, r: f32, dh: f32, include_flooded: bool) -> Option<u32> {
        self.index
            .near(at[0], at[1], r)
            .filter(|&n| self.on_map(n, include_flooded))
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
        let (to, to_h) = self.end_of(to, to_h);
        let starts = self.start_candidates(&from, have_height);
        if starts.is_empty() {
            return Err(NoPath::StartOffMesh);
        }
        let mut expanded_total = 0;
        for s in starts {
            let Some(g) = self.goal_in(self.comp[s as usize], to, to_h, from[2]) else {
                continue;
            };
            match self.astar(s, g, to, to_h) {
                (Some(mut nodes), expanded) => {
                    expanded_total += expanded;
                    // Keep the full cost for comparison with a lift, but
                    // expose only the safe prefix to steering and notes.
                    let mut cost_m = 0.;
                    let mut stop = nodes.len();
                    let mut continuation = None;
                    for (i, w) in nodes.windows(2).enumerate() {
                        let (a, b) = (w[0], w[1]);
                        cost_m += self.falls.cost(a, b);
                        if stop == nodes.len() && self.stops_walk(a, b) {
                            stop = self.approach_len(&nodes[..=i], b);
                            continuation = self.continuation(a, b, self.position(nodes[stop - 1]));
                        }
                    }
                    let no_way_in = stop < nodes.len() && continuation.is_none();
                    for w in nodes[stop - 1..].windows(2) {
                        cost_m += dist3(&self.position(w[0]), &self.position(w[1]));
                    }
                    nodes.truncate(stop);
                    let mut points = self.walk_points(&nodes);
                    self.stop_at_approach(&nodes, &mut points);
                    // Another component can supply an approach only. The
                    // closest ground is still across an unsupported gap.
                    let ends_short = nodes.last() != Some(&g)
                        || self.short_of(self.position(g), to, to_h)
                        || (to_h.is_some() && self.goal_candidates(to, to_h)[0].1 != g);
                    let mut notes = self.notes_on(&nodes);
                    self.academy_bridge(
                        &mut points,
                        &mut notes,
                        to_h.filter(|_| !ends_short).map(|h| [to[0], to[1], h]),
                    );
                    notes.extend(continuation);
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
                        map: self.map,
                        length_m: length(&points),
                        cost_m: cost_m + length(&points),
                        no_way_in,
                        points,
                        expanded: expanded_total,
                        out,
                        notes,
                        nodes,
                        origin: [
                            from[0],
                            from[1],
                            if have_height {
                                from[2]
                            } else {
                                self.position(s)[2]
                            },
                        ],
                        ends_short,
                    });
                }
                (None, expanded) => expanded_total += expanded,
            }
        }
        Err(NoPath::Unreachable)
    }

    /// A* from `s` to `g` over the directed edges, costs in metres.
    fn astar(&self, s: u32, g: u32, to: [f32; 2], to_h: Option<f32>) -> (Option<Vec<u32>>, usize) {
        let (to, to_h) = self.end_of(to, to_h);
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
                break;
            }
            expanded += 1;
            for m in self.edges(node) {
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
        // A directed gate or drop can leave the closest node out of
        // reach within one weak component. The exhausted search already
        // knows exactly which nodes it can reach. A substitute is only
        // an approach, never an arrival or a way across the cut.
        let end = if best[g as usize].is_finite() {
            g
        } else {
            let score = |n| self.goal_score(n, to, to_h);
            let Some((any, _)) = self.goal_candidates(to, to_h).first().copied() else {
                return (None, expanded);
            };
            if any == 0. && to_h.is_some() {
                return (None, expanded);
            }
            let Some(n) = self
                .near(to[0], to[1], GOAL_RADIUS_M)
                .filter(|&n| {
                    n != s
                        && best[n as usize].is_finite()
                        && (to_h.is_some() || !self.is_inside(n))
                        && dist2(&self.position(n), &[to[0], to[1], 0.]) <= GOAL_RADIUS_M
                        && score(n) <= any + GOAL_DETOUR_M
                        && dist2(&self.position(n), &[to[0], to[1], 0.])
                            <= dist2(&goal, &[to[0], to[1], 0.]) + 2.
                        && to_h.is_none_or(|h| {
                            (self.position(n)[2] - h).abs() <= (goal[2] - h).abs() + 2.
                        })
                })
                .min_by(|&a, &b| score(a).total_cmp(&score(b)).then(a.cmp(&b)))
            else {
                return (None, expanded);
            };
            n
        };
        let mut path = vec![end];
        let mut k = end;
        while prev[k as usize] != u32::MAX {
            k = prev[k as usize];
            path.push(k);
        }
        path.reverse();
        (Some(path), expanded)
    }

    /// Walking distances from `from` (pixel x, y and height; `have_height`
    /// false ignores the height) to each of `goals`, in one search
    /// (stage 53): Dijkstra over the directed edges from the start nodes
    /// [`Self::find`] takes, in the same order, to the node each goal's
    /// path would end on there ([`Self::goal_in`]). Counted as the path
    /// is, along supported nodes only, with the height of the final node.
    /// None for a goal no walk reaches, or
    /// beyond the policy cost budget `limit_m`. Risk penalties guide the
    /// search but never count toward physical metres.
    pub fn distances_from(
        &self,
        from: Point,
        have_height: bool,
        goals: &[Goal],
        limit_m: f32,
        scratch: &mut Scratch,
    ) -> Result<Vec<Option<Reach>>, NoPath> {
        self.distances_with_budget(from, have_height, goals, Budget::Cost(limit_m), scratch)
    }

    pub(crate) fn distances_with_budget(
        &self,
        from: Point,
        have_height: bool,
        goals: &[Goal],
        budget: Budget,
        scratch: &mut Scratch,
    ) -> Result<Vec<Option<Reach>>, NoPath> {
        let starts = self.start_candidates(&from, have_height);
        if starts.is_empty() {
            return Err(NoPath::StartOffMesh);
        }
        scratch.limited.clear();
        scratch.limited.resize(goals.len(), false);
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
                    let goal = goals[i];
                    let ends = self.known_ends(goal.at, goal.h, scratch.ends.as_deref());
                    let node = self.end_in(&ends, comp, from[2])?;
                    // A rejected attachment is already known before
                    // Dijkstra. Do not turn it into a budget miss.
                    if self.short_of(self.position(node), goal.at, goal.h)
                        || matches!(&*ends, GoalEnds::Known(all) if all.first()?.1 != node)
                    {
                        return None;
                    }
                    Some((i, node))
                })
                .collect();
            if ends.is_empty() {
                continue;
            }
            let mut wanted: HashMap<u32, Option<f32>> =
                ends.iter().map(|&(_, g)| (g, None)).collect();
            let limited = self.dijkstra(s, &mut wanted, budget, scratch);
            for (i, g) in ends {
                if let Some(Some(d)) = wanted.get(&g) {
                    let end = self.pos[g as usize];
                    out[i] = Some(Reach {
                        m: *d,
                        cost_m: scratch.get(g),
                        end_h: end[2],
                    });
                } else if limited {
                    // Only unsettled targets actually in this search.
                    // An unreachable component did not use the budget.
                    scratch.limited[i] = true;
                }
            }
            open_goals.retain(|&i| out[i].is_none());
        }
        Ok(out)
    }

    /// Stop once all wanted nodes are settled. Order's search radius is
    /// a work limit. A drop can cost more than that radius by itself:
    /// charge it in the priority and result, but let the search continue
    /// walking on the far side. Explicit cost queries keep their cutoff.
    fn dijkstra(
        &self,
        s: u32,
        wanted: &mut HashMap<u32, Option<f32>>,
        budget: Budget,
        scratch: &mut Scratch,
    ) -> bool {
        scratch.reset(self.pos.len());
        let order = matches!(budget, Budget::Order(_));
        let (Budget::Cost(limit_m) | Budget::Order(limit_m)) = budget;
        if order {
            scratch.detours.resize(self.pos.len(), 0);
            scratch.detours[s as usize] = 0;
        }
        let mut limited = false;
        let mut left = wanted.len();
        let mut open = BinaryHeap::new();
        scratch.set(s, 0.0);
        scratch.metres[s as usize] = 0.0;
        open.push(Open {
            f: 0f32.to_bits(),
            node: s,
        });
        while let Some(Open { f, node }) = open.pop() {
            let d = f32::from_bits(f);
            if d > scratch.get(node) {
                continue;
            }
            if let Some(slot) = wanted.get_mut(&node)
                && slot.is_none()
            {
                *slot = Some(scratch.metres[node as usize]);
                left -= 1;
                if left == 0 {
                    break;
                }
            }
            let here = self.pos[node as usize];
            for m in self.edges(node) {
                let Some(risk) = self.reach_cost(node, m) else {
                    continue;
                };
                let cost = d + dist3(&here, &self.pos[m as usize]) + risk;
                if cost < scratch.get(m) {
                    let detours = if order {
                        scratch.detours[node as usize].saturating_add(u8::from(
                            risk >= DROP_DETOUR_M
                                && self.falls.obstruction_cost(node, m) == DROP_DETOUR_M,
                        ))
                    } else {
                        0
                    };
                    if cost > limit_m + f32::from(detours) * DROP_DETOUR_M {
                        limited = true;
                        continue;
                    }
                    if order {
                        scratch.detours[m as usize] = detours;
                    }
                    scratch.set(m, cost);
                    scratch.metres[m as usize] =
                        scratch.metres[node as usize] + dist3(&here, &self.position(m));
                    open.push(Open {
                        f: cost.to_bits(),
                        node: m,
                    });
                }
            }
        }
        limited
    }

    /// The graph as a file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pos.len() * 8 + self.edge_count() * 2);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FILE_VERSION.to_le_bytes());
        let name = self.map.as_str().as_bytes();
        out.push(name.len() as u8);
        out.extend_from_slice(name);
        out.extend_from_slice(&(self.pos.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.edge_count() as u32).to_le_bytes());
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
            for b in e {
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

    /// The file as another system writes it: the doors a last digit off.
    #[cfg(test)]
    pub(crate) fn with_other_doors(mut self) -> Vec<u8> {
        for g in &mut Arc::make_mut(&mut self.gates).gates {
            g.at[0] = g.at[0].next_up();
            for f in g.front.iter_mut().flatten() {
                *f = f.next_down();
            }
        }
        self.to_bytes()
    }

    /// The file of a map that a mod has changed.
    #[cfg(test)]
    pub(crate) fn with_a_moved_point(mut self) -> Vec<u8> {
        Arc::make_mut(&mut self.pos)[0][0] += 1.;
        self.to_bytes()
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
        let points = r.at;
        for _ in 0..n {
            let mut p = [0f32; 3];
            for k in 0..3 {
                last[k] += unzigzag(r.var()?);
                p[k] = last[k] as f32 / QUANT;
            }
            pos.push(p);
        }
        let points_end = r.at;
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
        g.bind_gates(gates);
        use sha2::Digest;
        g.source_digest = Some(sha2::Sha256::digest(b).into());
        let ground: [u8; 32] = sha2::Sha256::digest(&body[points..points_end]).into();
        let stock = STOCK.iter().find(|s| s.0 == map && s.1 == ground);
        g.ground_digest = stock.map(|s| s.2).or(g.source_digest);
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
    /// A jump or a fall on the spectral steed where no way on foot leads,
    /// or only a long one. Taken by who holds his whistle, on ground where
    /// the game lets him be ridden; the link's `name` says how.
    Ride,
}

impl LinkKind {
    /// Taken on the spectral steed, and a shortcut inside a piece of a map.
    pub fn ridden(self) -> bool {
        matches!(self, LinkKind::Spring | LinkKind::Ride)
    }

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
            LinkKind::Ride => "ride",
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
    /// What opens it in the player's world (stage 57b: the key items a
    /// Grand Lift needs, the flag of the event that opens it); none: it is
    /// always open. Taken only when [`Gate::lets_through`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<crate::ways::Gate>,
    /// A jump on Torrent that lands from most take-offs only: like a
    /// narrow one on foot it costs [`LEAP_COST_M`] more, so a sure way is
    /// taken wherever there is one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub doubtful: bool,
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
                    gate: None,
                    needs: self.sealed.then(|| SPRING_SEALED_NEEDS.to_string()),
                    entity: 0,
                    name: None,
                    doubtful: false,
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
        for c in self.comp.iter() {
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
                for m in self.edges(n) {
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
                    if let Some(&j) = slot.get(&m) {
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
/// What taking a connection counts in the search (metres): a path that
/// needs none is preferred to one a little shorter with a ride.
const LINK_COST_M: f32 = 30.0;

impl Link {
    pub(crate) fn cost_without_requirements(&self) -> f32 {
        let doubt = if self.doubtful { LEAP_COST_M } else { 0. };
        doubt
            + if self.kind.ridden() {
                dist3(&self.from.at, &self.to.at).max(LINK_COST_M)
            } else {
                LINK_COST_M
            }
    }

    pub fn cost_m(&self) -> f32 {
        self.cost_without_requirements()
            + if self.needs.is_some() {
                NEED_COST_M
            } else {
                0.
            }
    }
}
/// What a connection with a need (a key, a boss, a quest step) counts on
/// top of that: more than any way on foot is long, so a way without a
/// need is taken whenever there is one, and of the ways with needs the
/// one with the fewest (then the shortest).
pub const NEED_COST_M: f32 = 100_000.0;
// Prefer a working approach over an inactive lift, and either over an
// unverified link endpoint, even when the alternative needs several keys.
const INACTIVE_COST_M: f32 = 100. * NEED_COST_M;
const UNSUPPORTED_COST_M: f32 = 10. * INACTIVE_COST_M;
/// How much farther other ground may be and still be the goal before a
/// platform that is away (m).
const AWAY_GOAL_M: f32 = 10.;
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
    /// The node where the ride lets out, when `b` lies across its platform.
    out: Option<u32>,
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
    /// It ends on a ledge in the shaft, left while the lift moves.
    pub step_off: Option<crate::ways::actions::StepOff>,
}

/// One map's part of a path across the maps.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub map: MapName,
    // Never infer this from coordinates: overlapping floors and
    // separate surfaces may share the same quantized vertex.
    pub(crate) nodes: Vec<u32>,
    pub points: Vec<Point>,
    pub length_m: f32,
    /// The drops that hurt, ladders and lifts along it, in order (stage
    /// 61).
    pub notes: Vec<WayNote>,
    /// The graph search falls short of the destination. Steering corrections
    /// leave this unchanged.
    pub ends_short: bool,
}

impl Part {
    /// The exact directed route before any collinear vertices are removed.
    pub fn nodes(&self) -> &[u32] {
        &self.nodes
    }
}

/// Directed provenance of a local route or one uninterrupted part of
/// a World route. Keep the graph and tile generation together when
/// handing a run to the geometry worker.
#[derive(Clone, Copy)]
pub struct WalkRun<'a> {
    map: MapName,
    nodes: &'a [u32],
    pub ends_short: bool,
}

impl<'a> From<&'a Found> for WalkRun<'a> {
    fn from(f: &'a Found) -> Self {
        Self {
            map: f.map,
            nodes: &f.nodes,
            ends_short: f.ends_short,
        }
    }
}

impl<'a> From<&'a Part> for WalkRun<'a> {
    fn from(p: &'a Part) -> Self {
        Self {
            map: p.map,
            nodes: &p.nodes,
            ends_short: p.ends_short,
        }
    }
}

impl<'a> WalkRun<'a> {
    /// Reject a different map, inactive endpoints and stale directed
    /// edges before trying to recover any portals.
    pub fn in_graph(self, graph: &Graph) -> Option<&'a [u32]> {
        (self.map == graph.map
            && !self.nodes.is_empty()
            && self.nodes.iter().all(|&n| {
                (n as usize) < graph.node_count()
                    && graph.available(n)
                    && !graph.ambiguous.contains(&n)
            })
            && self
                .nodes
                .windows(2)
                .all(|w| graph.edges(w[0]).contains(&w[1])))
        .then_some(self.nodes)
    }
}

/// A path across the maps: walk part 0, take connection 0, walk part 1,
/// and so on (one more part than connections).
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub parts: Vec<Part>,
    pub via: Vec<Via>,
    /// On foot, all parts together.
    pub length_m: f32,
    /// The cost used for this route, including hops and risk.
    pub cost_m: f32,
    pub no_way_in: bool,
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
    /// What stands between the parts of the ground, for searches that would
    /// look at the whole map; made when the first one asks.
    tiers: std::sync::OnceLock<tiers::Tiers>,
    /// Links whose ends found no ground on the graphs.
    pub unplaced: usize,
    pub unplaced_reasons: Vec<String>,
}

impl World {
    /// What is shut for good in this state, or not there yet, is no way the player could open:
    /// no search takes it. The numbers of the hops stay as they are.
    pub(crate) fn leave_out_shut(&mut self, state: &WorldState) {
        for h in &mut self.hops {
            let l = &self.links[h.link];
            if (l.gate.as_ref()).is_some_and(|g| g.shut_for_good(state))
                || asks::not_there_yet(l, state)
            {
                h.cost = f32::INFINITY;
            }
        }
    }

    /// Search beyond closed links and local barriers solely to locate
    /// the first obstruction. Reconstruct *only* the supported prefix.
    /// The normal search never sees these extra edges or distant stops.
    pub(crate) fn approach(
        &self,
        here: &crate::navigate::Here,
        target: &crate::navigate::Target,
        state: &WorldState,
    ) -> Option<(Route, Blocked)> {
        let gi = self.graph_of(here.map)?;
        let gj = self.graph_of(target.map)?;
        let start = *self.graphs[gi]
            .start_candidates(&here.at, here.have_height)
            .first()?;
        let goal = if let Some(height) = target.h
            && !self.graphs[gj].flooded.is_empty()
        {
            self.graphs[gj].nearest(
                [target.x, target.y, height],
                GOAL_RADIUS_M,
                f32::INFINITY,
                true,
            )?
        } else {
            self.graphs[gj]
                .goal_candidates([target.x, target.y], target.h)
                .first()?
                .1
        };
        // Rank by what is actually missing in this direction, not the
        // link's static description (which survives defeating its boss).
        let mut all = Self::join(self.graphs.clone(), &self.links, true);
        for h in &mut all.hops {
            let l = &all.links[h.link];
            h.cost = l.cost_without_requirements()
                + if self.link_regions(h.link, h.back).is_none() {
                    UNSUPPORTED_COST_M
                } else if l.inactive(h.back, state) {
                    INACTIVE_COST_M
                } else if !l.available(h.back, state) {
                    NEED_COST_M
                } else {
                    0.
                };
        }
        all.leave_out_shut(state);
        let (nodes, expanded) = all.astar((gi, start), (gj, goal), true);
        let nodes = nodes?;
        for (i, pair) in nodes.windows(2).enumerate() {
            let ((g, a), _) = pair[0];
            let ((_, b), hop) = pair[1];
            let graph = &all.graphs[g];
            let at = graph.position(a);
            let blocked = if let Some(k) = hop {
                let h = all.hops[k];
                let l = &all.links[h.link];
                let placed = self.link_regions(h.link, h.back);
                if let Some(mut stop) = l.stop(h.back, state) {
                    if placed.is_none()
                        && graph.short_of(at, [stop.at[0], stop.at[1]], Some(stop.at[2]))
                    {
                        stop.at = at;
                        stop.says = format!("Stop here. The approach is unverified. {}", stop.says);
                    }
                    if let Some(action) = stop.action.as_mut() {
                        action.regions = placed;
                    }
                    stop
                } else if placed.is_none() {
                    let gate = crate::ways::Gate::transition(
                        crate::ways::GateKind::Scripted,
                        l.entity,
                        at,
                        l.kind.as_str().into(),
                    );
                    let mut stop = Blocked::of(&gate, graph.map.as_str(), state);
                    stop.says = format!(
                        "Stop here. The ground at the {} is unverified.",
                        l.kind.as_str()
                    );
                    stop
                } else {
                    continue;
                }
            } else if graph.stops_walk(a, b) {
                // Never direct the player to a gate beyond the walking line.
                return None;
            } else if !graph.edges(a).contains(&b) {
                graph
                    .blocked_walk(&[a, b], at, state)
                    .map(|t| t.0)
                    .or_else(|| {
                        let gate = graph
                            .flooded
                            .iter()
                            .map(|&id| &graph.gates.gates[id])
                            .find(|gate| gate.floods(&graph.position(b)))?;
                        let mut stop = Blocked::of(gate, graph.map.as_str(), state);
                        stop.at = at;
                        stop.action = Some(Box::new(gate.action(
                            graph.map,
                            at,
                            graph.position(b),
                            state,
                        )));
                        Some(stop)
                    })?
            } else {
                continue;
            };
            let mut route = all.route(&nodes[..=i], [at[0], at[1]], Some(at[2]), expanded);
            for v in &mut route.via {
                if state.live() {
                    let l = &all.links[v.link];
                    v.needs =
                        (v.kind == LinkKind::Descent).then(|| l.descent_instruction(v.back).into());
                }
            }
            return Some((route, blocked));
        }
        None
    }

    pub(crate) fn graph_shared(&self, map: MapName) -> Option<Arc<Graph>> {
        self.graphs.iter().find(|g| g.map == map).cloned()
    }

    pub(crate) fn graph_at(&self, map: MapName) -> Option<&Graph> {
        self.graphs.iter().find(|g| g.map == map).map(AsRef::as_ref)
    }

    /// Joins `graphs` at `links`; a link whose end has no graph, or no
    /// ground near it, is left out.
    pub fn new(graphs: Vec<Arc<Graph>>, links: &[Link]) -> World {
        Self::join(graphs, links, false)
    }

    fn join(graphs: Vec<Arc<Graph>>, links: &[Link], explain: bool) -> World {
        let node_of = |end: &LinkEnd| -> Option<(usize, u32)> {
            let gi = graphs.iter().position(|g| g.map == end.map)?;
            // A distant portal marker does not supply a walk to or from
            // the graph. Keep the link record but leave it unplaced.
            let graph = &graphs[gi];
            // Older maps used these wider radii for markers away from
            // the mesh (e.g. the coffin to Astel). They can identify
            // the intended region, never permission to make the hop.
            let n = graph
                .node_near(end.at, END_HOP_M, START_HEIGHT_M)
                .or_else(|| {
                    if !explain {
                        return None;
                    }
                    graph
                        .nearest(end.at, 25., 12., true)
                        .or_else(|| graph.nearest(end.at, 100., 15., true))
                })?;
            let p = graph.position(n);
            if !explain
                && (graph.ambiguous.contains(&n)
                    || graph.is_off(n)
                    || graph.crosses_cut(p, end.at)
                    || graph.crosses_cut(end.at, p))
            {
                return None;
            }
            Some((gi, n))
        };
        let mut hops = Vec::new();
        let mut unplaced_reasons = Vec::new();
        let directions = crate::ways::actions::directions(links);
        for (i, l) in links.iter().enumerate() {
            let report = |reason: &str| {
                format!(
                    "{} {} {:?} -> {:?}: {reason}",
                    l.kind.as_str(),
                    l.entity,
                    l.from,
                    l.to
                )
            };
            let [forward, reverse] = directions[i];
            if !forward && !reverse {
                unplaced_reasons.push(report("duplicate directed connection"));
                continue;
            }
            let ends = (node_of(&l.from), node_of(&l.to));
            let (Some(a), Some(b)) = ends else {
                unplaced_reasons.push(report(match ends {
                    (None, None) => "both stops lack unambiguous reachable ground",
                    (None, _) => "departure lacks unambiguous reachable ground",
                    _ => "arrival lacks unambiguous reachable ground",
                }));
                continue;
            };
            // Both ends on the same ground: it joins nothing.
            if a == b {
                unplaced_reasons.push(report("both stops on the same node"));
                continue;
            }
            // A spiritspring, or a jump on the steed, counts at least its
            // own length: it is no shorter than the straight line between its ends, so one
            // inside a piece of a graph never lowers the search's bound
            // there (see `inner`).
            let ridden = l.kind.ridden();
            let across = if ridden {
                dist3(
                    &graphs[a.0].pos[a.1 as usize],
                    &graphs[b.0].pos[b.1 as usize],
                )
            } else {
                0.0
            };
            let cost = l.cost_m().max(across);
            let inner = ridden
                && a.0 == b.0
                && graphs[a.0].comp[a.1 as usize] == graphs[b.0].comp[b.1 as usize];
            if forward {
                hops.push(Hop {
                    link: i,
                    back: false,
                    a,
                    b,
                    out: None,
                    cost,
                    inner,
                });
            }
            if reverse {
                hops.push(Hop {
                    link: i,
                    back: true,
                    a: b,
                    b: a,
                    out: None,
                    cost,
                    inner,
                });
            }
            // A ride comes with its platform: it also lets out on the ground
            // that is reached across it.
            if let Some(lift) = l.gate.as_ref().and_then(|g| g.lift.as_ref()) {
                for (back, a, b) in [(false, a, b), (true, b, a)] {
                    if !(if back { reverse } else { forward }) {
                        continue;
                    }
                    let over = graphs[b.0].over_platform(lift.platform, b.1);
                    // And one that is away is called from beside its shaft.
                    let beside = graphs[a.0].beside_platform(lift.platform, a.1);
                    let mut hop = |from: (u32, f32), to: (u32, f32), out| {
                        hops.push(Hop {
                            link: i,
                            back,
                            a: (a.0, from.0),
                            b: (b.0, to.0),
                            out,
                            cost: cost + from.1 + to.1,
                            inner,
                        });
                    };
                    for &to in &over {
                        hop((a.1, 0.), to, Some(b.1));
                    }
                    for &from in &beside {
                        hop(from, (b.1, 0.), None);
                        // While it moves both stops are without it.
                        for &to in &over {
                            hop(from, to, Some(b.1));
                        }
                    }
                }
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
            tiers: std::sync::OnceLock::new(),
            unplaced: unplaced_reasons.len(),
            unplaced_reasons,
        }
    }

    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// Connections that found ground at both ends (a two-way one counts
    /// once).
    pub fn placed(&self) -> usize {
        self.links.len() - self.unplaced
    }

    /// Supported approach and exit in the link's actual direction.
    pub fn link_regions(&self, i: usize, back: bool) -> Option<[u32; 2]> {
        self.hops
            .iter()
            .find(|h| h.link == i && h.back == back)
            .map(|h| [h.a.1, h.b.1])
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
        let s = *self.graphs[gi].start_candidates(&from, true).first()?;
        // Edges against their direction, for the way back.
        let mut rev: Vec<Vec<Vec<u32>>> = if back {
            self.graphs
                .iter()
                .map(|g| {
                    let mut r = vec![Vec::new(); g.pos.len()];
                    for a in 0..g.pos.len() as u32 {
                        for b in g.edges(a) {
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
            let next: Vec<u32> = if back {
                std::mem::take(&mut rev[g][n as usize])
            } else {
                self.graphs[g].edges(n).collect()
            };
            for m in next {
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
                .filter(|g| {
                    (g.1 == goals[0].1 || (best > 0.0 && g.0 <= best + GOAL_DETOUR_M))
                        && self.joined_of((gj, g.1)) == Some(js)
                })
                .take(WORLD_GOAL_TRIES)
            {
                let (nodes, n) = self.astar((gi, s), (gj, g), false);
                expanded += n;
                if let Some(nodes) = nodes {
                    let mut route = self.route(&nodes, to, to_h, expanded);
                    if g != goals[0].1
                        && let Some(end) = route.parts.last_mut()
                    {
                        end.ends_short = true;
                    }
                    return Ok(route);
                }
            }
        }
        Err(NoPath::Unreachable)
    }

    /// A verified connection can still bypass an impassable step.
    /// Its obstruction penalty alone must not justify a detour down
    /// unverified ledges (for example back through the manor tower).
    pub(crate) fn shortcut_for(
        &self,
        walk: &Found,
        have_height: bool,
        to: [f32; 2],
        to_h: Option<f32>,
    ) -> Option<Route> {
        let r = self.shortcut(walk.map, walk.origin, have_height, to, to_h, walk.cost_m)?;
        if walk.no_way_in && r.cost_m + SPRING_WORTH_M > walk.length_m {
            for part in &r.parts {
                let g = self.graph_at(part.map)?;
                if part.ends_short
                    || part
                        .nodes
                        .windows(2)
                        .any(|w| g.falls.obstruction_cost(w[0], w[1]) > 0.)
                {
                    return None;
                }
            }
        }
        Some(r)
    }

    /// A same-map connection that saves at least [`SPRING_WORTH_M`].
    /// Compare both searches with their penalties and hop costs intact.
    pub fn shortcut(
        &self,
        map: MapName,
        from: Point,
        have_height: bool,
        to: [f32; 2],
        to_h: Option<f32>,
        walk_cost_m: f32,
    ) -> Option<Route> {
        if !self.could_shorten(map, from, to, walk_cost_m) {
            return None;
        }
        let r = self.find(map, from, have_height, map, to, to_h).ok()?;
        (!r.via.is_empty()
            && r.via.iter().all(|v| self.links[v.link].needs.is_none())
            && !r.no_way_in
            && Self::saves_walk(r.cost_m, walk_cost_m))
        .then_some(r)
    }

    /// The one rule for a way through a connection, of the guide and of
    /// Best order's table: it is taken when it saves this much of the walk
    /// around, both with what hops and risks count.
    pub(crate) fn saves_walk(cost_m: f32, walk_cost_m: f32) -> bool {
        cost_m + SPRING_WORTH_M <= walk_cost_m
    }

    /// Cheap lower bound before spending a table's point-to-point budget.
    pub(crate) fn could_shorten(
        &self,
        map: MapName,
        from: Point,
        to: [f32; 2],
        walked_m: f32,
    ) -> bool {
        let Some(gi) = self.graph_of(map) else {
            return false;
        };
        let goal = [to[0], to[1], 0.0];
        // A lift, or a gate that an event opened (the light a boss leaves
        // behind). The gates that always stand open are not looked for.
        let short = |l: &Link| match l.kind {
            LinkKind::Lift => true,
            LinkKind::Portal => l.gate.as_ref().is_some_and(|g| !g.flags.is_empty()),
            _ => false,
        };
        self.hops.iter().any(|h| {
            (h.inner || (h.b.0 == gi && short(&self.links[h.link])))
                && h.a.0 == gi
                && dist2(&from, &self.pos(h.a))
                    + h.cost
                    + dist2(&self.pos(h.b), &goal)
                    + SPRING_WORTH_M
                    < walked_m
        })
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
        explain: bool,
    ) -> (Option<Vec<((usize, u32), Option<usize>)>>, usize) {
        let mut offset = Vec::with_capacity(self.graphs.len());
        let mut total = 0usize;
        for gr in &self.graphs {
            offset.push(total);
            total += gr.pos.len();
        }
        let id = |n: (usize, u32)| offset[n.0] + n.1 as usize;
        let goal = self.pos(g);
        let rest = if explain {
            Vec::new()
        } else {
            self.rest_after_hops(g)
        };
        // A lower bound from a node to the goal.
        let goal_piece = self.graphs[g.0].comp[g.1 as usize];
        let bound = |n: (usize, u32)| -> f32 {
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
        // It is asked at every pop and relax and looks at every hop of the
        // piece, so each node's is kept for this search (NaN: not computed
        // yet). The lookup stays apart from `bound`, small enough to inline:
        // as one closure with it, the gain is about half.
        let known = vec![Cell::new(f32::NAN); total];
        // The hard steps still ahead, once the search turned out to need it.
        let dear: std::cell::OnceCell<(&tiers::Tiers, Vec<f32>)> = Default::default();
        let h = |n: (usize, u32)| -> f32 {
            // Removed edges can join pieces that the ordinary lower
            // bound considers disjoint. Use Dijkstra for explanations.
            if explain {
                return 0.;
            }
            let slot = &known[id(n)];
            if slot.get().is_nan() {
                let ahead = dear.get().map_or(0., |(t, costs)| costs[t.of(id(n))]);
                slot.set(bound(n) + ahead);
            }
            slot.get()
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
            // Not found where an ordinary way lies: it crosses a step the
            // player can hardly take, or there is none. Begin again, with
            // what each part of the ground still has to pay in the bound.
            if expanded == HARD_SEARCH && !explain {
                let tiers = self.tiers.get_or_init(|| tiers::Tiers::new(self));
                let (from, to) = (tiers.of(id(s)), tiers.of(id(g)));
                if from != to {
                    let costs = tiers.costs_to(to);
                    if !costs[from].is_finite() {
                        return (None, expanded);
                    }
                    let _ = dear.set((tiers, costs));
                    known.iter().for_each(|k| k.set(f32::NAN));
                    best.fill(f32::INFINITY);
                    prev.fill(u32::MAX);
                    by_hop.clear();
                    open.clear();
                    best[id(s)] = 0.0;
                    open.push(WorldOpen {
                        f: h(s).to_bits(),
                        graph: s.0 as u8,
                        node: s.1,
                    });
                    expanded += 1;
                    continue;
                }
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
            let g = &self.graphs[n.0];
            for m in g.edges(node) {
                let p = g.pos[m as usize];
                relax(
                    (n.0, m),
                    g_here + dist3(&here, &p) + g.falls.cost(node, m),
                    None,
                );
            }
            if explain && let Some(closed) = g.closed.get(&node) {
                for &(m, penalty) in closed {
                    relax(
                        (n.0, m),
                        g_here + dist3(&here, &g.position(m)) + penalty,
                        None,
                    );
                }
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
        to: [f32; 2],
        to_h: Option<f32>,
        expanded: usize,
    ) -> Route {
        let (to, to_h) =
            (nodes.last()).map_or((to, to_h), |&((g, _), _)| self.graphs[g].end_of(to, to_h));
        let mut cost_m: f32 = nodes
            .windows(2)
            .map(|pair| {
                let ((g, a), _) = pair[0];
                let ((_, b), hop) = pair[1];
                hop.map_or_else(
                    || {
                        let graph = &self.graphs[g];
                        dist3(&graph.position(a), &graph.position(b)) + graph.falls.cost(a, b)
                    },
                    |h| self.hops[h].cost,
                )
            })
            .sum();
        let mut parts: Vec<(usize, Vec<u32>)> = Vec::new();
        let mut notes: Vec<Vec<WayNote>> = Vec::new();
        let mut via = Vec::new();
        // The line across the platform a ride came with, by part.
        let mut decks: HashMap<usize, Vec<Point>> = HashMap::new();
        let mut no_way_in = false;
        for (i, &(n, hop)) in nodes.iter().enumerate() {
            if i > 0 && hop.is_none() {
                let (_, a) = nodes[i - 1].0;
                let graph = &self.graphs[n.0];
                if graph.stops_walk(a, n.1) {
                    let (_, run) = parts.last_mut().unwrap();
                    run.truncate(graph.approach_len(run, n.1));
                    let list = notes.last_mut().unwrap();
                    *list = graph.notes_on(run);
                    let at = graph.position(*run.last().unwrap());
                    let continuation = graph.continuation(a, n.1, at);
                    no_way_in = continuation.is_none();
                    list.extend(continuation);
                    break;
                }
            }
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
                    via.push(Via {
                        link: h.link,
                        back: h.back,
                        kind: l.kind,
                        from: a,
                        to: b,
                        needs: l.needs.clone().or_else(|| {
                            (l.kind == LinkKind::Descent)
                                .then(|| l.descent_instruction(h.back).into())
                        }),
                        name: l.name.clone(),
                        step_off: (l.gate.as_ref()).and_then(|g| g.lift.as_ref()?.step_off),
                    });
                    if let Some(out) = h.out
                        && let Some(lift) = l.gate.as_ref().and_then(|g| g.lift.as_ref())
                    {
                        let deck = self.graphs[n.0].deck_line(lift.platform, out, n.1);
                        decks.insert(parts.len(), deck);
                    }
                    parts.push((n.0, vec![n.1]));
                }
                None if i == 0 => {
                    parts.push((n.0, vec![n.1]));
                }
                None => parts.last_mut().unwrap().1.push(n.1),
            }
        }
        let last = parts.len().saturating_sub(1);
        let parts: Vec<Part> = parts
            .into_iter()
            .zip(notes)
            .enumerate()
            .map(|(i, ((gi, nodes), mut notes))| {
                let graph = &self.graphs[gi];
                let (mut points, changed) = graph.walking_line(&nodes);
                let (goal, height) = if i == last {
                    (to, to_h)
                } else {
                    let link = via[i].from.at;
                    ([link[0], link[1]], Some(link[2]))
                };
                // Never move the departure point of a world connection.
                let stopped = i == last && graph.stop_at_approach(&nodes, &mut points);
                let ends_short = (i == last && no_way_in)
                    || notes.last().is_some_and(|n| n.kind == NoteKind::Descent)
                    || graph.short_of(graph.position(*nodes.last().unwrap()), goal, height);
                let bridge = graph.academy_bridge(
                    &mut points,
                    &mut notes,
                    height
                        .filter(|_| i == last && !ends_short)
                        .map(|h| [goal[0], goal[1], h]),
                );
                let mut length_m = length(&points);
                // Replace only the walking distance, retaining risk and hop costs.
                if changed || stopped || bridge {
                    let direct: f32 = nodes
                        .windows(2)
                        .map(|w| dist3(&graph.position(w[0]), &graph.position(w[1])))
                        .sum();
                    cost_m += length_m - direct;
                }
                // The hop's cost has these metres already.
                if let Some(deck) = decks.get(&i) {
                    points.splice(0..0, deck.iter().copied());
                    length_m = length(&points);
                }
                Part {
                    map: graph.map,
                    nodes,
                    length_m,
                    points,
                    notes,
                    ends_short,
                }
            })
            .collect();
        Route {
            length_m: parts.iter().map(|p| p.length_m).sum(),
            no_way_in,
            cost_m,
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

/// Only remove a point if its two 3D segments trace exactly the same
/// directed line as their chord. Never average a bend across empty air.
pub fn smooth(points: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out.as_slice() {
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [p[0] - b[0], p[1] - b[1], p[2] - b[2]];
            if (0..3).all(|i| {
                let j = (i + 1) % 3;
                u[i] * v[j] == u[j] * v[i] && u[i] * v[i] >= 0.0
            }) {
                out.pop();
            }
        }
        out.push(p);
    }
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
                text: None,
            }]
        );
        assert!(f.length_m < 20.0);
        let distances = g
            .distances_from(
                g.position(top),
                true,
                &[Goal {
                    at: [to[0], to[1]],
                    h: Some(to[2]),
                }],
                f32::INFINITY,
                &mut Scratch::default(),
            )
            .unwrap();
        assert_eq!(distances[0].unwrap().m, f.length_m);
        assert_eq!(
            distances[0].unwrap().cost_m,
            f.length_m + crate::fall::penalty_m(17.)
        );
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
    fn a_ledge_only_enemies_leap_is_gone_round_and_only_climbed_as_the_last_way() {
        let find = |g: &Graph, a: u32, b: u32| {
            let to = g.position(b);
            g.find(g.position(a), true, [to[0], to[1]], Some(to[2]))
                .unwrap()
        };
        // Up the ledge is 8 m, round it 300 m.
        let (mut g, top, bottom) = ledge(150.0);
        g.set_leaps(&[(top, bottom, LEAP_COST_M)]);
        assert!(find(&g, top, bottom).length_m > 290.0);
        // The falls read later do not put the cost out.
        g.set_falls(&[]);
        assert!(find(&g, top, bottom).length_m > 290.0);
        // Nothing leads round: the place keeps its way, with its own length.
        let mut b = GraphBuilder::default();
        let low = b.add_node([0.0, 0.0, 0.0]);
        let high = b.add_node([4.0, 0.0, 2.6]);
        b.add_two_way(low, high);
        let mut g = b.finish(MapName::Overworld);
        g.set_leaps(&[(low, high, LEAP_COST_M)]);
        assert!(find(&g, low, high).length_m < 6.0);
        // A confirmed field obstruction leaves just the approach.
        g.set_leaps(&[(low, high, OBSTRUCTION_COST_M)]);
        let stop = find(&g, low, high);
        assert!(stop.ends_short && stop.no_way_in);
        assert_eq!(stop.nodes(), &[low]);
        assert_eq!(stop.points, [g.position(low)]);
        assert!(!find(&g, high, low).ends_short);
        let w = World::new(vec![Arc::new(g)], &[]);
        let route = w.route(
            &[((0, low), None), ((0, high), None)],
            [4., 0.],
            Some(2.6),
            2,
        );
        assert!(route.no_way_in && route.parts[0].ends_short);
        assert_eq!(route.parts[0].points, stop.points);
    }

    #[test]
    fn a_small_legacy_penalty_alone_only_buys_a_short_detour() {
        // Down the drop is 8 m, round it twice `out`.
        let down = |out: f32| {
            let (mut g, top, bottom) = ledge(out);
            g.set_leaps(&[(top, bottom, SHUT_COST_M)]);
            let to = g.position(bottom);
            g.find(g.position(top), true, [to[0], to[1]], Some(to[2]))
                .unwrap()
                .length_m
        };
        assert!(down(40.0) > 70.0);
        assert!(down(150.0) < 20.0);
    }

    /// A ledge 8 m up, with a way round of twice `detour` metres if given.
    fn surveyed_drop(verdict: u8, charge: f32, detour: Option<f32>) -> Graph {
        let mut b = GraphBuilder::default();
        let a = b.add_node([0., 0., 8.]);
        let z = b.add_node([4., 0., 0.]);
        b.add_edge(a, z);
        if let Some(m) = detour {
            let around = b.add_node([0., m, 4.]);
            b.add_two_way(a, around);
            b.add_two_way(around, z);
        }
        let mut g = b.finish(MapName::Overworld);
        let bytes = g.to_bytes();
        if charge > 0. {
            g.set_leaps(&[(a, z, charge)]);
        }
        g.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[verdict]));
        g
    }

    #[test]
    fn surveyed_drops_prefer_even_a_long_walk_around_the_wall() {
        // The field survey can leave a pending verdict and a small
        // penalty. At a map seam even a blocked verdict may have none.
        for (scan, cost) in [
            (DROP_PENDING, SHUT_COST_M),
            (DROP_BLOCKED, SHUT_COST_M),
            (DROP_BLOCKED, 0.),
        ] {
            // Longer than any way in the game's areas: down the drop.
            let g = surveyed_drop(scan, cost, Some(1100.));
            let walk = g.find(g.position(0), true, [4., 0.], Some(0.)).unwrap();
            assert_eq!(walk.nodes(), &[0, 1]);
            let g = surveyed_drop(scan, cost, Some(900.));
            let walk = g.find(g.position(0), true, [4., 0.], Some(0.)).unwrap();
            assert_eq!(walk.nodes(), &[0, 2, 1]);
            let goal = Goal {
                at: [4., 0.],
                h: Some(0.),
            };
            let row = g
                .distances_from(
                    g.position(0),
                    true,
                    &[goal],
                    f32::INFINITY,
                    &mut Scratch::default(),
                )
                .unwrap();
            assert_eq!(row[0].unwrap().m, walk.length_m);
        }
        let g = surveyed_drop(DROP_PENDING, 0., Some(140.));
        assert_eq!(
            g.find(g.position(0), true, [4., 0.], Some(0.))
                .unwrap()
                .nodes(),
            &[0, 1]
        );
    }

    #[test]
    fn surveyed_drops_keep_the_only_descent_and_its_physical_length() {
        let g = surveyed_drop(DROP_BLOCKED, SHUT_COST_M, None);
        let walk = g.find(g.position(0), true, [4., 0.], Some(0.)).unwrap();
        assert!(!walk.ends_short && !walk.no_way_in);
        assert_eq!(walk.length_m, dist3(&g.position(0), &g.position(1)));
        assert!(walk.cost_m >= walk.length_m + DROP_DETOUR_M);
        let goal = Goal {
            at: [4., 0.],
            h: Some(0.),
        };
        let mut scratch = Scratch::default();
        let row = g
            .distances_with_budget(
                g.position(0),
                true,
                &[goal],
                Budget::Order(200.),
                &mut scratch,
            )
            .unwrap();
        let reach = row[0].unwrap();
        assert_eq!((reach.m, reach.cost_m), (walk.length_m, walk.cost_m));
        for budget in [Budget::Cost(200.), Budget::Order(5.)] {
            let row = g
                .distances_with_budget(g.position(0), true, &[goal], budget, &mut scratch)
                .unwrap();
            assert!(row[0].is_none() && scratch.limited[0]);
        }
        let g = surveyed_drop(DROP_BLOCKED, LEAP_COST_M, None);
        assert_eq!(g.falls.cost(0, 1), LEAP_COST_M);
    }

    #[test]
    fn a_link_through_the_towers_wall_is_no_way() {
        for &(map, p, q) in &WALLED {
            let mut b = GraphBuilder::default();
            let (a, z) = (b.add_node(p), b.add_node(q));
            let beside = b.add_node([p[0] - 4.0, p[1], p[2]]);
            b.add_two_way(a, z);
            b.add_two_way(a, beside);
            let mut g = b.finish(map);
            let bytes = g.to_bytes();
            g.bind_drops(&bytes, &[]);
            let of = |p: Point| (0..3).find(|&n| g.position(n) == p).unwrap();
            assert!(!g.edges(of(p)).contains(&of(q)) && !g.edges(of(q)).contains(&of(p)));
            assert_eq!(g.edges(of(p)).len(), 1);
        }
    }

    #[test]
    fn painting_room_cannot_reach_the_crypt_even_with_an_old_or_incorrect_cache() {
        let mut b = GraphBuilder::default();
        let room = b.add_node([3061.25, 6606.5, 341.5]);
        let lip = b.add_node([3056.75, 6599.75, 341.5]);
        let foot = b.add_node([3054.75, 6595.75, 327.25]);
        b.add_two_way(room, lip);
        b.add_edge(lip, foot);
        let bytes = b.finish(MapName::Overworld).to_bytes();
        for cache in [vec![], Graph::drop_cache(&bytes, &[DROP_SUPPORTED])] {
            let mut g = Graph::from_bytes(&bytes).unwrap();
            g.bind_drops(&bytes, &cache);
            assert!(!g.edges(lip).contains(&foot));
            assert!(g.descent_action(lip, foot).is_none());
            assert!(
                g.find(g.position(room), true, [3054.75, 6595.75], Some(327.25))
                    .is_err()
            );
        }
    }

    #[test]
    fn only_supported_openings_get_a_drop_cue_and_trials_stop_at_the_lip() {
        let mut b = GraphBuilder::default();
        let entry = b.add_node([3240.25, 6780.25, 295.]);
        let lip = b.add_node([3240.25, 6776.25, 295.]);
        let foot = b.add_node([3241.25, 6770.25, 289.25]);
        b.add_two_way(entry, lip);
        b.add_edge(lip, foot);
        let bytes = b.finish(MapName::Overworld).to_bytes();
        let load = |cache: &[u8]| {
            let mut g = Graph::from_bytes(&bytes).unwrap();
            g.bind_drops(&bytes, cache);
            g
        };
        let cache = |v| Graph::drop_cache(&bytes, &[v]);
        let g = load(&cache(DROP_SUPPORTED));
        let found = g
            .find(g.position(entry), true, [3241.25, 6770.25], Some(289.25))
            .unwrap();
        assert_eq!(
            found.notes,
            [WayNote {
                kind: NoteKind::Drop,
                at: g.position(lip),
                down_m: 5.75,
                hp_pct: 0,
                text: None,
            }]
        );
        assert!(!g.walk_edge(lip, foot));
        assert!(
            g.descent_action(lip, foot).unwrap().phases[0]
                .instruction
                .contains("Drop down here")
        );
        for v in [DROP_BLOCKED, DROP_PENDING] {
            let plain = load(&cache(v));
            assert!(plain.edges(lip).contains(&foot));
            assert!(plain.notes_on(&[lip, foot]).is_empty());
            assert!(plain.descent_action(lip, foot).is_none());
            for state in [WorldState::observed(), WorldState::fresh()] {
                let live = plain.with_state(&state);
                assert!(live.as_ref().unwrap_or(&plain).edges(lip).contains(&foot));
            }
            assert!(plain.open_walk().edges(lip).contains(&foot));
        }
        let mut corrupt = cache(DROP_BLOCKED);
        *corrupt.last_mut().unwrap() = DROP_SUPPORTED;
        for bad in [
            vec![],
            corrupt,
            Graph::drop_cache(b"wrong graph", &[DROP_SUPPORTED]),
            cache(DROP_TRIAL),
        ] {
            let raw = load(&bad);
            let state = WorldState::observed();
            let live = raw.with_state(&state).unwrap();
            assert!(!live.edges(lip).contains(&foot));
            assert!(
                !raw.with_state(&WorldState::fresh())
                    .unwrap()
                    .edges(lip)
                    .contains(&foot)
            );
            let (stop, pts, notes) = raw.blocked_prefix(&found, &state).unwrap();
            assert_eq!(stop.at, raw.position(lip));
            assert_eq!(pts.last(), Some(&stop.at));
            assert!(notes.is_empty());
            assert!(!raw.open_walk().edges(lip).contains(&foot));
        }
        let mut ladder = Graph::from_bytes(&bytes).unwrap();
        ladder.set_climbs(&[(lip, foot, NoteKind::Ladder)]);
        ladder.bind_drops(&bytes, &cache(DROP_BLOCKED));
        assert_eq!(ladder.notes_on(&[lip, foot])[0].kind, NoteKind::Ladder);
        assert!(ladder.edges(lip).contains(&foot));
    }

    #[test]
    fn a_missed_crypt_landing_stays_a_stop_despite_the_scan_only_fallback() {
        let mut b = GraphBuilder::default();
        let a = b.add_node([3058.75, 6641.25, 297.25]);
        let z = b.add_node([3061., 6643.75, 288.]);
        b.add_edge(a, z);
        let mut g = b.finish(MapName::Overworld);
        let bytes = g.to_bytes();
        g.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[DROP_BLOCKED]));
        assert!(g.edges(a).contains(&z));
        assert!(g.notes_on(&[a, z]).is_empty());
        assert!(
            g.descent_action(a, z).unwrap().phases[0]
                .instruction
                .contains("unverified")
        );
        assert!(!g.open_walk().edges(a).contains(&z));
    }

    #[test]
    fn a_level_step_at_a_ladders_foot_gets_no_note() {
        let mut b = GraphBuilder::default();
        let foot = b.add_node([1860.75, 5004.0, 431.75]);
        let beside = b.add_node([1860.5, 5003.75, 431.75]);
        let top = b.add_node([1858.25, 5002.75, 444.75]);
        b.add_edge(foot, beside);
        b.add_edge(beside, top);
        let mut g = b.finish(MapName::Overworld);
        g.set_climbs(&[
            (foot, beside, NoteKind::Ladder),
            (beside, top, NoteKind::Ladder),
        ]);
        let notes = g.notes_on(&[foot, beside, top]);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].down_m < 0.);
    }

    #[test]
    fn a_drop_both_scans_found_shut_says_no_way_down_is_known() {
        let mut b = GraphBuilder::default();
        let a = b.add_node([1956.25, 4958., 423.25]);
        let z = b.add_node([1955.75, 4957.75, 407.75]);
        b.add_edge(a, z);
        let mut g = b.finish(MapName::Overworld);
        let bytes = g.to_bytes();
        g.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[DROP_BLOCKED]));
        assert!(g.edges(a).contains(&z));
        let says = &g.descent_action(a, z).unwrap().phases[0].instruction;
        assert!(says.contains("No way down is known"), "{says}");
        let mut b = GraphBuilder::default();
        let (a, z) = (b.add_node(g.position(a)), b.add_node(g.position(z)));
        b.add_edge(a, z);
        let mut open = b.finish(MapName::Overworld);
        open.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[DROP_PENDING]));
        let says = &open.descent_action(a, z).unwrap().phases[0].instruction;
        assert!(!says.contains("No way down is known"), "{says}");
    }

    #[test]
    fn positive_trials_only_apply_to_the_tested_direction_after_a_matching_survey() {
        let from = [3101.75, 6763.5, 337.25];
        let to = [3101., 6758.5, 325.];
        let mut b = GraphBuilder::default();
        let a = b.add_node(from);
        let z = b.add_node(to);
        b.add_edge(a, z);
        let bytes = b.finish(MapName::Overworld).to_bytes();
        assert!(measured::crossed(from, to));
        assert!(!measured::crossed(to, from));
        assert!(!measured::crossed(from, [to[0] + 0.25, to[1], to[2]]));
        for decision in [DROP_MODIFIED, DROP_PENDING, DROP_TRIAL, DROP_BLOCKED] {
            let mut g = Graph::from_bytes(&bytes).unwrap();
            g.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[decision]));
            assert_eq!(
                g.notes_on(&[a, z]).len(),
                usize::from(decision == DROP_TRIAL)
            );
            assert!(g.edges(a).contains(&z));
            if decision == DROP_MODIFIED {
                assert!(
                    !g.with_state(&WorldState::observed())
                        .unwrap()
                        .edges(a)
                        .contains(&z)
                );
            }
        }
    }

    #[test]
    fn a_field_trial_requires_the_matching_directed_step_and_survey() {
        for (map, verdict, from, to) in [
            (
                MapName::Overworld,
                DROP_BLOCKED,
                [4020.75, 6379.75, 71.],
                [4021.5, 6376.25, 67.5],
            ),
            (
                MapName::Underground,
                DROP_PENDING,
                [4477.75, 3547.5, 469.5],
                [4474., 3547.25, 462.25],
            ),
        ] {
            assert!(measured::field_crossed(map, verdict, from, to));
            assert!(!measured::field_crossed(MapName::Dlc, verdict, from, to));
            assert!(!measured::field_crossed(map, verdict, to, from));
            assert!(!measured::field_crossed(
                map,
                verdict,
                from,
                [to[0], to[1], to[2] + 0.25]
            ));
            let mut builder = GraphBuilder::default();
            let a = builder.add_node(from);
            let b = builder.add_node(to);
            builder.add_edge(a, b);
            let bytes = builder.finish(map).to_bytes();
            for decision in [DROP_BLOCKED, DROP_PENDING, DROP_TRIAL, DROP_MODIFIED] {
                let mut graph = Graph::from_bytes(&bytes).unwrap();
                graph.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[decision]));
                assert_eq!(
                    graph.notes_on(&[a, b]).len(),
                    usize::from(decision == verdict)
                );
                assert!(graph.edges(a).contains(&b));
                assert!(!graph.edges(b).contains(&a));
            }
            let mut missing = Graph::from_bytes(&bytes).unwrap();
            missing.bind_drops(&bytes, &[]);
            assert!(missing.uncertain_descent(a, b));
            assert!(missing.notes_on(&[a, b]).is_empty());
        }
    }

    #[test]
    fn a_field_trial_preserves_damage_and_gates() {
        let mut builder = GraphBuilder::default();
        let a = builder.add_node([4020.75, 6379.75, 71.]);
        let b = builder.add_node([4021.5, 6376.25, 67.5]);
        builder.add_edge(a, b);
        let bytes = builder.finish(MapName::Overworld).to_bytes();
        let mut damaged = Graph::from_bytes(&bytes).unwrap();
        damaged.set_falls(&[(a, b, 17.)]);
        damaged.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[DROP_BLOCKED]));
        assert!(!damaged.falls.ledges.contains_key(&(a, b)));
        assert!(!damaged.falls.pending.contains(&(a, b)));
        assert!(damaged.notes_on(&[a, b])[0].hp_pct > 0);

        // A successful approach in one world state does not clear a
        // boss gate, including a cut recorded in the other direction.
        for edge in [(a, b, 0), (b, a, 0)] {
            let mut gated = Graph::from_bytes(&bytes).unwrap();
            let mut table = door_field().0.gates().clone();
            table.gates[0].kind = crate::ways::GateKind::Boss;
            table.edges = vec![edge];
            gated.gates = Arc::new(table);
            gated.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[DROP_BLOCKED]));
            assert!(gated.notes_on(&[a, b]).is_empty());
            assert!(!gated.uncertain_descent(a, b));
            assert!(gated.edges(a).contains(&b));
        }
    }

    #[test]
    fn a_controller_verified_slope_needs_neither_a_stop_nor_a_drop_cue() {
        let mut b = GraphBuilder::default();
        let a = b.add_node([3179., 6668., 317.25]);
        let z = b.add_node([3172.5, 6676.25, 314.25]);
        b.add_edge(a, z);
        let bytes = b.finish(MapName::Overworld).to_bytes();
        for decision in [DROP_TRIAL, DROP_MODIFIED, DROP_BLOCKED] {
            let mut g = Graph::from_bytes(&bytes).unwrap();
            g.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[decision]));
            let live = g.with_state(&WorldState::observed()).unwrap_or(g);
            assert_eq!(live.edges(a).contains(&z), decision != DROP_MODIFIED);
            assert!(live.descent_action(a, z).is_none());
            assert!(live.notes_on(&[a, z]).is_empty());
        }
    }

    #[test]
    fn the_measured_lower_ledge_does_not_override_a_damage_record() {
        let mut b = GraphBuilder::default();
        let a = b.add_node([3046.25, 6574.75, 316.]);
        let z = b.add_node([3044., 6580.25, 301.]);
        b.add_edge(a, z);
        let bytes = b.finish(MapName::Overworld).to_bytes();
        for (decision, damaging, held) in [
            (DROP_SUPPORTED, false, true),
            (DROP_TRIAL, false, false),
            (DROP_TRIAL, true, true),
        ] {
            let mut g = Graph::from_bytes(&bytes).unwrap();
            if damaging {
                g.set_falls(&[(a, z, 15.7)]);
            }
            g.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[decision]));
            assert_eq!(g.uncertain_descent(a, z), held);
            if !held {
                assert_eq!(g.descent_action(a, z).unwrap().cost_m, 0.);
                assert_eq!(g.notes_on(&[a, z])[0].hp_pct, 0);
            }
        }
    }

    #[test]
    fn observed_paths_avoid_damage_and_unsupported_deep_steps() {
        let (mut raw, top, bottom) = ledge(150.);
        let state = WorldState::observed();
        for legacy in [false, true] {
            if legacy {
                raw.set_falls(&[]);
            }
            let live = raw.with_state(&state).unwrap();
            assert!(!live.edges(top).contains(&bottom));
            let found = live
                .find(raw.position(top), true, [8., 0.], Some(3.))
                .unwrap();
            assert!(found.notes.is_empty() && found.length_m > 290.);
        }
        raw.set_climbs(&[(top, bottom, NoteKind::Ladder)]);
        assert!(raw.with_state(&state).is_none());
    }

    #[test]
    fn morne_ladder_reaches_the_runway_not_the_roof() {
        let mut b = GraphBuilder::default();
        let foot = b.add_node([3994.25, 8673.75, 109.5]);
        let top = b.add_node([3997.75, 8676.25, 117.5]);
        let roof = b.add_node([3992.75, 8680.25, 134.25]);
        b.add_edge(top, foot);
        b.add_two_way(top, roof);
        let mut g = b.finish(MapName::Overworld);
        g.set_climbs(&[(top, roof, NoteKind::Ladder)]);
        g.set_leaps(&[(top, foot, LEAP_COST_M)]);
        g.apply_survey(Default::default());
        assert!(g.edges(top).contains(&roof));
        g.stock_survey = true;
        g.apply_survey(Default::default());
        assert!(!g.edges(top).contains(&roof) && !g.edges(roof).contains(&top));
        for (a, b) in [(foot, top), (top, foot)] {
            let [x, y, h] = g.position(b);
            let f = g.find(g.position(a), true, [x, y], Some(h)).unwrap();
            assert_eq!(f.nodes(), &[a, b]);
            assert_eq!(f.cost_m, f.length_m);
            assert_eq!(f.notes[0].kind, NoteKind::Ladder);
            assert_eq!(f.points[1], f.notes[0].at);
            assert_eq!(f.points.len(), 4);
        }
    }

    /// A ladder the build left out joins its landings both ways, and only
    /// on the surveyed ground.
    #[test]
    fn a_missing_ladder_joins_its_two_landings() {
        let mut b = GraphBuilder::default();
        let grace = b.add_node([2572.3, 3607.3, 404.9]);
        let low = b.add_node([2553.9, 3528.1, 438.45]);
        let high = b.add_node([2546.3, 3531.3, 447.5]);
        let far = b.add_node([2540.0, 3540.0, 447.5]);
        // Nearer to the landing, but nothing leads there.
        b.add_node([2546.4, 3531.3, 447.5]);
        b.add_two_way(grace, low);
        b.add_two_way(high, far);
        let mut g = b.finish(MapName::Overworld);
        g.apply_survey(Default::default());
        assert!(!g.edges(low).contains(&high));
        g.stock_survey = true;
        g.apply_survey(Default::default());
        for (from, to, up) in [(low, high, true), (high, low, false)] {
            let [x, y, h] = g.position(to);
            let f = g.find(g.position(from), true, [x, y], Some(h)).unwrap();
            assert_eq!(f.nodes(), &[from, to]);
            assert_eq!(f.notes[0].kind, NoteKind::Ladder);
            assert!(!f.ends_short);
            // The line runs to the ladder and up it, not through the air.
            let (a, b) = (f.points[1], f.points[2]);
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1.1);
            assert_eq!(b[2] > a[2], up);
            assert_eq!(f.notes[0].at, a);
        }
    }

    /// A blade or a rising floor goes up and down by itself: the way over it
    /// is open while the game is read too, and says what to ride. A real
    /// lift without its flags still stops the player.
    #[test]
    fn a_ride_that_moves_by_itself_is_an_open_way_with_its_own_words() {
        use crate::ways::{Gate, GateKind, GateTable, WorldState};
        let mut b = GraphBuilder::default();
        let low = b.add_node([2787.75, 4150.5, 406.5]);
        let high = b.add_node([2786.0, 4158.0, 411.75]);
        b.add_two_way(low, high);
        let mut g = b.finish(MapName::Overworld);
        let state = WorldState::observed();
        for (words, open) in [
            ("ride the guillotine blade", true),
            ("the lift down", false),
        ] {
            g.bind_gates(GateTable {
                gates: vec![Gate {
                    text: words.into(),
                    hand: true,
                    ..Gate::transition(GateKind::Lift, 0, g.position(low), "test".into())
                }],
                edges: vec![(low, high, 0), (high, low, 0)],
                ..Default::default()
            });
            let live = g.with_state(&state);
            let live = live.as_ref().unwrap_or(&g);
            assert_eq!(live.edges(low).contains(&high), open, "{words}");
        }
        g.gates = Default::default();
        g.bind_gates(GateTable {
            gates: vec![Gate {
                text: "ride the guillotine blade".into(),
                hand: true,
                ..Gate::transition(GateKind::Lift, 0, g.position(low), "test".into())
            }],
            edges: vec![(low, high, 0), (high, low, 0)],
            ..Default::default()
        });
        for (a, b, says) in [
            (low, high, "Ride the guillotine blade up"),
            (high, low, "Ride the guillotine blade down"),
        ] {
            let [x, y, h] = g.position(b);
            let f = g.find(g.position(a), true, [x, y], Some(h)).unwrap();
            assert_eq!(f.notes[0].kind, NoteKind::Lift);
            assert_eq!(f.notes[0].text.as_deref(), Some(says));
        }
    }

    #[test]
    fn unmarked_falls_stop_before_the_lip_even_without_inventory_or_a_survey() {
        let mut b = GraphBuilder::default();
        let start = b.add_node([0., 0., 19.]);
        let safe = b.add_node([6., 0., 19.]);
        let near = b.add_node([10., 0., 19.]);
        let lip = b.add_node([11., 0., 19.]);
        let bottom = b.add_node([18., 0., 0.]);
        b.add_two_way(start, safe);
        b.add_two_way(safe, near);
        b.add_two_way(near, lip);
        b.add_edge(lip, bottom);
        let mut raw = b.finish(MapName::Overworld);
        raw.set_leaps(&[(lip, bottom, LEAP_COST_M)]);
        raw.bind_drops(&[], &[]);
        for state in [
            WorldState::default(),
            WorldState::fresh(),
            WorldState::observed(),
        ] {
            let filtered = raw.with_state(&state);
            let g = filtered.as_ref().unwrap_or(&raw);
            let f = g
                .find(g.position(start), true, [18., 0.], Some(0.))
                .unwrap();
            assert!(f.ends_short && f.no_way_in && f.notes.is_empty());
            assert_eq!(f.nodes(), &[start, safe]);
            assert_eq!(f.length_m, 6.);
            assert!(f.cost_m >= OBSTRUCTION_COST_M + 30.);
        }
        let mut cave = GraphBuilder::default();
        let origin = [0., 0., -50.];
        cave.add_node(origin);
        let link = Link {
            kind: LinkKind::Portal,
            entity: 1,
            two_way: false,
            gate: None,
            name: None,
            needs: None,
            from: LinkEnd {
                map: MapName::Underground,
                at: origin,
            },
            to: LinkEnd {
                map: raw.map,
                at: raw.position(start),
            },
            doubtful: false,
        };
        let world = World::new(
            vec![Arc::new(raw), Arc::new(cave.finish(MapName::Underground))],
            &[link],
        );
        let route = world
            .find(
                MapName::Underground,
                origin,
                true,
                MapName::Overworld,
                [18., 0.],
                Some(0.),
            )
            .unwrap();
        assert!(route.no_way_in && route.parts[1].ends_short);
        assert_eq!(route.parts[1].nodes, [start, safe]);
        assert_eq!(route.length_m, 6.);
    }

    #[test]
    fn unmarked_falls_do_not_count_as_reaching_a_place_in_distance_tables() {
        let mut b = GraphBuilder::default();
        let start = [0., 0., 22.];
        b.add_node(start);
        b.add_node([6., 0., 0.]);
        b.add_edge(0, 1);
        let mut g = b.finish(MapName::Overworld);
        g.bind_drops(&[], &[]);
        let goal = Goal {
            at: [6., 0.],
            h: Some(0.),
        };
        let reach = g
            .distances_from(start, true, &[goal], f32::INFINITY, &mut Scratch::default())
            .unwrap();
        let map = g.map;
        let world = World::new(vec![Arc::new(g)], &[]);
        let arrivals = world
            .spread(
                map,
                start,
                true,
                &[(0, world.end_node(map, goal))],
                None,
                &world.ground(None),
                &Default::default(),
                &mut Default::default(),
            )
            .unwrap();
        assert!(reach[0].is_none());
        assert!(arrivals[0].is_none());
    }

    #[test]
    fn unmarked_falls_yield_to_a_detour_but_a_ladder_still_works() {
        for ladder in [false, true] {
            let mut b = GraphBuilder::default();
            let high = b.add_node([0., 0., 21.]);
            let low = b.add_node([8., 0., 0.]);
            let via = b.add_node([0., 80., 10.]);
            b.add_two_way(high, low);
            b.add_two_way(high, via);
            b.add_two_way(via, low);
            let mut g = b.finish(MapName::Overworld);
            if ladder {
                g.set_climbs(&[(low, high, NoteKind::Ladder)]);
            }
            g.bind_drops(&[], &[]);
            let f = g.find(g.position(high), true, [8., 0.], Some(0.)).unwrap();
            assert!(!f.ends_short);
            assert_eq!(f.nodes().contains(&via), !ladder);
            assert_eq!(
                f.notes.first().map(|n| n.kind),
                ladder.then_some(NoteKind::Ladder)
            );
        }
    }

    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn unmarked_falls_on_stock_maps_and_the_auriza_planks() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for state in [WorldState::fresh(), WorldState::observed()] {
            graphs.set_state(state);
            for map in [MapName::Overworld, MapName::Dlc, MapName::Underground] {
                let g = graphs.get(map, &|_| {}).unwrap();
                if map == MapName::Overworld {
                    use caria_data::{BASE, CUT, DROP, POINTS, WALK};
                    // The world network, or the pilot where that is off.
                    let world = world_mesh::in_use(map);
                    let mesh = (world.is_none() && caria_mesh::enabled()).then(caria_mesh::load);
                    let extra = match &world {
                        Some(t) => t.points.len(),
                        None => mesh.as_ref().map_or(0, |m| m.points.len()),
                    };
                    let exact = g.exact_points() as usize;
                    assert_eq!(g.node_count() - exact, BASE + POINTS.len() + extra);
                    let raw = graphs.raw(map, &|_| {}).unwrap();
                    // Well inside its area the map network replaces round 2,
                    // except the plan 35 links it keeps.
                    let replaced = |(a, b): (u32, u32)| {
                        let (p, q) = (g.position(a), g.position(b));
                        // The calculated network brings its own steps.
                        (exact > 0 && !raw.edges(a).contains(&b))
                            || world.as_ref().is_some_and(|t| t.replaces((a, b), p, q))
                            || mesh.as_ref().is_some_and(|m| m.replaces((a, b), p, q))
                    };
                    for &(a, b) in CUT {
                        assert!(!g.edges(a).contains(&b));
                    }
                    let mesh_drops = match &world {
                        Some(t) => &t.drops[..],
                        None => mesh.as_ref().map_or(&[][..], |m| &m.drops[..]),
                    };
                    let cuts = raw.hand_cuts();
                    let gated: std::collections::HashSet<_> =
                        (raw.gates.edges.iter().map(|&(a, b, _)| (a, b))).collect();
                    let halls = |&(a, b): &(u32, u32)| {
                        !doors::between_halls(&g.position(a), &g.position(b))
                    };
                    let shut = |a, b| g.shut.iter().any(|s| (s.0, s.1) == (a, b));
                    let drops = DROP.iter().chain(mesh_drops).filter(|&&e| !replaced(e));
                    for &(a, b) in drops.filter(|e| halls(e)) {
                        let ends = (g.position(a), g.position(b));
                        // Out where no link may lead.
                        if !raw.edges(a).contains(&b) {
                            assert!(g.never_links(ends.0, ends.1), "{a} {b} {ends:?}");
                            continue;
                        }
                        // Over a lift's shaft while its platform is away.
                        if shut(a, b) {
                            continue;
                        }
                        // The Study Hall's other state is behind its gate.
                        let there = if gated.contains(&(a, b)) { &raw } else { &g };
                        assert!(there.edges(a).contains(&b), "{a} {b} {ends:?}");
                        // A measured ladder takes the place of a fall there.
                        if g.falls.climb(a, b) == Some(NoteKind::Ladder) {
                            assert!(!g.falls.ledges.contains_key(&(a, b)), "{a} {b} {ends:?}");
                            continue;
                        }
                        assert!(!g.edges(b).contains(&a), "{a} {b} {ends:?}");
                        // The 3D map did not confirm a doubtful one: it
                        // costs, and nothing sends the player down.
                        let doubted = world.as_ref().is_some_and(|t| t.doubts((a, b)));
                        let kind = (!doubted).then_some(&NoteKind::Drop);
                        assert_eq!(g.falls.ledges.get(&(a, b)), kind, "{a} {b} {ends:?}");
                        assert!(!g.falls.pending.contains(&(a, b)));
                    }
                    let mesh_walks = match &world {
                        Some(t) => &t.walks[..],
                        None => mesh.as_ref().map_or(&[][..], |m| &m.walks[..]),
                    };
                    let walks = WALK.iter().chain(mesh_walks).filter(|&&e| !replaced(e));
                    for &(a, b) in walks.filter(|e| halls(e)) {
                        let (p, q) = (g.position(a), g.position(b));
                        let both = |g: &Graph| g.edges(a).contains(&b) && g.edges(b).contains(&a);
                        let good = if !raw.edges(a).contains(&b) && !raw.edges(b).contains(&a) {
                            cuts.contains(&(a, b)) || g.never_links(p, q)
                        } else if gated.contains(&(a, b)) || gated.contains(&(b, a)) {
                            // A shut gate takes it out of `g` only.
                            both(&raw)
                        } else if g.is_inside(a) != g.is_inside(b) {
                            // A dungeon's mouth: no plain walk, but a link.
                            both(&g)
                        } else {
                            g.walk_edge(a, b) && g.walk_edge(b, a)
                        };
                        // Ground of one state of a city beside that of the other:
                        // both are there, never at the same time.
                        let city = |n: u32| {
                            let mut held = raw.gates.nodes.iter();
                            held.any(|&(first, end, _)| (first..end).contains(&n))
                        };
                        let good = good || ((city(a) || city(b)) && both(&raw));
                        // Over a lift's shaft: there while the platform is.
                        let good = good || ((shut(a, b) || shut(b, a)) && both(&raw));
                        assert!(good, "{a} {p:?} {b} {q:?}");
                    }
                    if let Some(m) = mesh.as_ref().filter(|_| !caria_mesh::jumps_enabled()) {
                        // Jumps stay off by default.
                        let other: std::collections::HashSet<(u32, u32)> = m
                            .walks
                            .iter()
                            .flat_map(|&(a, b)| [(a, b), (b, a)])
                            .chain(
                                m.drops
                                    .iter()
                                    .chain(m.leaps.iter().map(|(e, _)| e))
                                    .copied(),
                            )
                            .collect();
                        for e in m.jumps.iter().filter(|e| !other.contains(e)) {
                            assert!(!g.edges(e.0).contains(&e.1));
                        }
                    }
                    let (foot, top) = ([3994.25, 8673.75, 109.5], [3997.75, 8676.25, 117.5]);
                    if exact > 0 {
                        // Points of its own, on the same ladder.
                        for (p, q) in [(foot, top), (top, foot)] {
                            let f = g.find(p, true, [q[0], q[1]], Some(q[2])).unwrap();
                            let ladder = f.notes.iter().any(|n| n.kind == NoteKind::Ladder);
                            assert!(ladder && !f.ends_short, "{p:?} {:?}", f.notes);
                        }
                    } else {
                        let (foot, top) = (g.exact_anchor(foot), g.exact_anchor(top));
                        let (foot, top) = (foot.unwrap(), top.unwrap());
                        // The map network has no way onto the roof: its point
                        // is out of the index then, and keeps its place.
                        let at = |p: Point| {
                            (0..g.node_count() as u32).find(|&n| dist3(&g.position(n), &p) < 0.1)
                        };
                        let roof = at([3992.75, 8680.25, 134.25]).unwrap();
                        assert!(!g.edges(top).contains(&roof));
                        let beside = at([3998., 8683.25, 109.75]).unwrap();
                        assert!(!g.edges(foot).contains(&beside));
                        for (a, b) in [(foot, top), (top, foot)] {
                            assert!(g.edges(a).contains(&b));
                            assert_eq!(g.falls.climb(a, b), Some(NoteKind::Ladder));
                            assert_eq!(g.falls.cost(a, b), 0.);
                        }
                    }
                    for (to, h) in [
                        ([4402.3, 3243.5], 751.8),
                        ([4363.8, 3245.6], 759.0),
                        ([4386.5, 3242.8], 781.8),
                        ([4398.6, 3250.6], 751.8),
                    ] {
                        let f = g.find([4543.8, 3359.4, 835.5], true, to, Some(h)).unwrap();
                        if exact > 0 {
                            // Its judged drops end above the planks or on them.
                            assert!(!f.no_way_in, "{to:?} {:?}", f.notes);
                            continue;
                        }
                        assert!(f.ends_short && !f.no_way_in);
                        assert!(
                            f.notes
                                .last()
                                .unwrap()
                                .text
                                .as_deref()
                                .unwrap()
                                .contains("drop onto the planks")
                        );
                        assert!(
                            f.points
                                .iter()
                                .all(|p| dist2(p, &[4367.5, 3251.5, 776.5]) >= 3.)
                        );
                    }
                    if exact == 0 && !graphs.state().live() {
                        use crate::navigate::{Follower, Here, Target};
                        let mut follower = Follower::default();
                        let route = follower.find(
                            Here {
                                map,
                                at: [4442., 3255.3, 1028.4],
                                have_height: true,
                            },
                            Target {
                                route: String::new(),
                                waypoint: 1,
                                name: "Vulgar Militia Ashes".into(),
                                map,
                                x: 4402.3,
                                y: 3243.5,
                                h: Some(751.8),
                                dungeon: Some("m30_10".into()),
                            },
                            Some(&g),
                            None,
                            1,
                        );
                        assert!(!route.no_way_in && route.ends_short && route.entrance.is_none());
                        assert!(
                            route.ends_off_m.is_none() && route.notes.last().unwrap().miss_kills()
                        );
                    }
                }
                let ways: &[(u32, u32, NoteKind)] = match map {
                    MapName::Overworld => &[
                        (2883, 3092, NoteKind::Descent),
                        (17863, 18203, NoteKind::Scripted),
                    ],
                    MapName::Dlc => &[
                        (2350, 2639, NoteKind::Scripted),
                        (2711, 2535, NoteKind::Descent),
                        (3245, 3243, NoteKind::Descent),
                        (15696, 15860, NoteKind::Descent),
                        (249782, 250476, NoteKind::Descent),
                        (17504, 17748, NoteKind::Scripted),
                    ],
                    MapName::Underground => &[],
                };
                for &(a, b, kind) in ways {
                    // The calculated network goes its own way round.
                    if g.exact_points() > 0 {
                        break;
                    }
                    let [x, y, h] = g.position(b);
                    let walk = g.find(g.position(a), true, [x, y], Some(h)).unwrap();
                    assert!(!walk.no_way_in);
                    assert_eq!(walk.ends_short, kind == NoteKind::Descent);
                    let n = walk.notes.last().unwrap();
                    assert_eq!(n.kind, kind);
                    assert!(
                        n.text
                            .as_ref()
                            .unwrap()
                            .contains(&g.falls.ways[&(a, b)].via)
                    );
                    assert_eq!(n.miss_kills(), walk.ends_short);
                }
                if map == MapName::Dlc && g.exact_points() == 0 {
                    assert!(g.edges(3944).contains(&3943) && !g.falls.obstructed(3944, 3943));
                    for (a, b) in [(4617, 4656), (4619, 4631)] {
                        let [x, y, h] = g.position(b);
                        let f = g.find(g.position(a), true, [x, y], Some(h)).unwrap();
                        assert!(!f.ends_short && f.nodes().len() > 2);
                    }
                }
                for a in 0..g.node_count() as u32 {
                    for b in g.edges(a) {
                        if g.position(a)[2] - g.position(b)[2] >= crate::fall::KILLS_FROM_M
                            && !g.pipe_slope(a, b)
                            && !g.falls.obstructed(a, b)
                            && g.notes_on(&[a, b]).is_empty()
                        {
                            assert!(
                                g.gates.edges.iter().any(|&(u, v, id)| (a, b) == (u, v)
                                    && matches!(
                                        g.gates.gates[id as usize].kind,
                                        crate::ways::GateKind::Lift
                                            | crate::ways::GateKind::Ladder
                                            | crate::ways::GateKind::Scripted
                                    )),
                                "{map:?} {a} -> {b}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn staged_descents_keep_the_words_and_stop_back_from_the_lip() {
        for words in ["down the coffins, ledge by ledge", ""] {
            let mut b = GraphBuilder::default();
            let start = [0., 0., 46.];
            let safe = [5., 0., 46.];
            let lip = [9., 0., 46.];
            let landing = [11., 0., 0.];
            for p in [start, safe, lip, landing] {
                b.add_node(p);
            }
            b.add_two_way(0, 1);
            b.add_two_way(1, 2);
            b.add_edge(2, 3);
            let mut raw = b.finish(MapName::Dlc);
            raw.set_fall_ways(&[crate::fall::FallWay {
                from: 2,
                to: 3,
                at: lip,
                depth_m: 46.,
                block: "m22_00_00_00".into(),
                cut: false,
                kind: "staged".into(),
                via: words.into(),
                landing: Some(landing),
            }]);
            raw.bind_drops(&[], &[]);
            let raw = Arc::new(raw);
            for state in [
                WorldState::default(),
                WorldState::fresh(),
                WorldState::observed(),
            ] {
                let g = raw
                    .with_state(&state)
                    .map(Arc::new)
                    .unwrap_or_else(|| raw.clone());
                let f = g.find(start, true, [11., 0.], Some(0.)).unwrap();
                assert_eq!(f.points, [start, safe]);
                assert_eq!(f.no_way_in, words.is_empty());
                assert!(f.ends_short && !g.walk_edge(2, 3));
                assert_eq!(g.reach_cost(2, 3).is_none(), words.is_empty());
                if !words.is_empty() {
                    let note = f.notes.last().unwrap();
                    assert_eq!(note.at, safe);
                    assert!(note.text.as_ref().unwrap().contains(words));
                    assert!(note.miss_kills());
                    let page = serde_json::to_value(note).unwrap();
                    let said = page["text"].as_str().unwrap();
                    assert!(said.contains(words) && !said.contains("deadly"), "{said}");
                }
                let mut cave = GraphBuilder::default();
                cave.add_node(start);
                let link = Link {
                    kind: LinkKind::Portal,
                    entity: 1,
                    two_way: false,
                    gate: None,
                    name: None,
                    needs: None,
                    from: LinkEnd {
                        map: MapName::Underground,
                        at: start,
                    },
                    to: LinkEnd {
                        map: raw.map,
                        at: start,
                    },
                    doubtful: false,
                };
                let world = World::new(
                    vec![g, Arc::new(cave.finish(MapName::Underground))],
                    &[link],
                );
                let route = world
                    .find(
                        MapName::Underground,
                        start,
                        true,
                        raw.map,
                        [11., 0.],
                        Some(0.),
                    )
                    .unwrap();
                assert_eq!(route.no_way_in, f.no_way_in);
                assert_eq!(route.parts[1].points, f.points);
                assert_eq!(route.parts[1].notes, f.notes);
            }
        }
    }

    #[test]
    fn protected_landings_need_the_matching_way() {
        for matched in [true, false] {
            let mut b = GraphBuilder::default();
            let lip = [5474., 7290.75, -221.];
            let landing = [5474.25, 7293.5, if matched { -728. } else { -748. }];
            b.add_node(lip);
            b.add_node(landing);
            b.add_edge(0, 1);
            let mut raw = b.finish(MapName::Dlc);
            let words = "jump off the statue's head";
            raw.set_fall_ways(&[crate::fall::FallWay {
                from: 0,
                to: 1,
                at: [5473.7, 7292., -221.3],
                depth_m: 505.9,
                block: "m22_00_00_00".into(),
                cut: false,
                kind: "staged".into(),
                via: words.into(),
                landing: Some([5474.7, 7292.1, -727.2]),
            }]);
            raw.bind_drops(&[], &[]);
            let live = raw.with_state(&WorldState::observed());
            let g = live.as_ref().unwrap_or(&raw);
            let f = g
                .find(lip, true, [landing[0], landing[1]], Some(landing[2]))
                .unwrap();
            assert_eq!(f.ends_short, !matched);
            assert_eq!(f.notes[0].miss_kills(), !matched);
            if matched {
                assert_eq!(f.points.last(), Some(&landing));
                assert_eq!(f.notes[0].text.as_deref(), Some(words));
                assert_eq!(g.descent_action(0, 1).unwrap().phases[0].instruction, words);
            }
        }
    }

    #[test]
    fn a_way_checked_by_hand_is_taken_and_says_what_to_do() {
        use crate::fall::{FallWay, GAP, JUMP, LEDGE};
        let at = [
            [0., 0., 20.],
            [9., 0., 22.5],
            [18., 0., 22.5],
            [20., 0., 10.5],
            [29., 0., 10.5],
        ];
        // A jump up onto a stair, a walk, a drop of 12 m, a walk.
        let build = |jump: &str, ledge: &str, depth: f32| {
            let mut b = GraphBuilder::default();
            for p in at {
                b.add_node(p);
            }
            b.add_edge(0, 1);
            b.add_two_way(1, 2);
            b.add_edge(2, 3);
            b.add_two_way(3, 4);
            let mut g = b.finish(MapName::Overworld);
            let way = |from: u32, to: u32, depth_m, kind: &str, via: &str| FallWay {
                from,
                to,
                at: at[from as usize],
                landing: Some(at[to as usize]),
                depth_m,
                kind: kind.into(),
                via: via.into(),
                block: "test".into(),
                cut: false,
            };
            g.set_fall_ways(&[
                way(0, 1, -2.5, jump, "Jump over the railing."),
                way(2, 3, depth, ledge, "Drop through the hole."),
            ]);
            // The survey's own verdict on the drop does not count.
            let bytes = g.to_bytes();
            g.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[DROP_MODIFIED]));
            g
        };
        let to = |g: &Graph| g.find(at[0], true, [29., 0.], Some(10.5));
        // `None`: the world state takes nothing out.
        let live = |g: Graph| g.with_state(&WorldState::observed()).unwrap_or(g);
        let g = live(build(JUMP, LEDGE, 12.));
        let found = to(&g).unwrap();
        let says = |n: &WayNote| n.text.clone().unwrap();
        assert_eq!(
            found
                .notes
                .iter()
                .map(|n| (n.kind, n.hp_pct, says(n)))
                .collect::<Vec<_>>(),
            [
                (NoteKind::Jump, 0, "Jump over the railing.".into()),
                (NoteKind::Drop, 0, "Drop through the hole.".into())
            ]
        );
        for ((a, b), step, says) in [
            (
                (0, 1),
                crate::ways::actions::Step::Jump,
                "Jump over the railing.",
            ),
            (
                (2, 3),
                crate::ways::actions::Step::Drop,
                "Drop through the hole.",
            ),
        ] {
            assert!(!g.walk_edge(a, b));
            let action = g.descent_action(a, b).unwrap();
            assert_eq!(action.phases[0].step, step);
            assert_eq!(action.phases[0].instruction, says);
            assert_eq!(action.cost_m, 0.);
        }
        // Where a mod changes the collision, where nothing confirms it or
        // where the fall would hurt, the route stops before it.
        for (jump, ledge, depth) in [(GAP, LEDGE, 12.), (JUMP, "hand", 12.), (JUMP, LEDGE, 16.)] {
            let g = build(jump, ledge, depth);
            assert!(to(&live(g)).is_err(), "{jump} {ledge} {depth}");
        }
        let gap = build(GAP, LEDGE, 12.).descent_action(0, 1).unwrap();
        assert_eq!(gap.phases[0].step, crate::ways::actions::Step::Jump);
        assert_eq!(
            gap.phases[0].instruction,
            "Stop here. The jump is unverified. Jump over the railing."
        );
        let changed = |kind: &str| {
            let g = build(kind, kind, 12.);
            g.falls.ways[&(2, 3)].clone().unverified()
        };
        assert_eq!(
            (changed(JUMP).kind, changed(LEDGE).kind),
            (GAP.into(), "hand".into())
        );
        assert!(!changed(JUMP).checked() && !changed(LEDGE).checked());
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
        // A start below both layers cannot snap into either.
        assert_eq!(
            g.find([0.0, 0.0, 20.0], true, [72.0, 0.0], None),
            Err(NoPath::StartOffMesh)
        );
        let f = g.find([0.0, 0.0, 30.0], true, [72.0, 0.0], None).unwrap();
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
            .find([0.0, 0.0, 30.0], true, [72.0, 0.0], None)
            .unwrap();
        assert_eq!(f.points.last().unwrap()[2], 30.0);
    }

    #[test]
    #[ignore = "set CODEX_GATE_FIXTURE to a locally built paths directory"]
    fn fresh_gate_directions() {
        gate_directions(WorldState::fresh());
    }

    #[test]
    #[ignore = "set CODEX_GATE_FIXTURE to a locally built paths directory"]
    fn observed_gate_directions() {
        gate_directions(WorldState::observed());
    }

    fn gate_directions(state: WorldState) {
        use std::collections::HashSet;
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_GATE_FIXTURE").unwrap());
        use crate::navigate::{Follower, Graphs, Here, explain_closed};
        let mut maps = Graphs::default();
        maps.set_dir(Some(dir.clone()));
        maps.set_state(state.clone());
        let world = maps.world(&|_| {}).unwrap();
        let mut cases = 0;
        let mut detours = 0;
        let mut direct = Vec::new();
        let mut open = Vec::new();
        for map in MapName::ALL {
            // The gates where the mod has them: some stand elsewhere than the
            // file says, at the fog instead of beside its statue.
            let raw = maps.raw(map, &|_| {}).unwrap();
            let fresh = raw.with_state(&state).unwrap();
            let mut seen = HashSet::new();
            let mut list = Vec::new();
            for &(a, b, gate) in &raw.gates().edges {
                // A link the table took out still stands in the gate's list.
                let gone = !raw.edges(a).contains(&b) && !raw.edges(b).contains(&a);
                if gone
                    || fresh.is_off(a)
                    || fresh.is_off(b)
                    || fresh.edges(a).contains(&b)
                    || !seen.insert((a, b))
                {
                    continue;
                }
                list.push((a, b, gate));
            }
            cases += list.len();
            // Eight at a time: one after the other it takes minutes.
            let next = std::sync::atomic::AtomicUsize::new(0);
            let ask = || {
                let (mut open, mut direct, mut detours) = (Vec::new(), Vec::new(), 0);
                while let Some(&(a, b, gate)) =
                    list.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    for (s, g) in [(a, b), (b, a)] {
                        let p = fresh.position(s);
                        let q = fresh.position(g);
                        let here = Here {
                            at: p,
                            map,
                            have_height: true,
                        };
                        let target = crate::navigate::Target {
                            map,
                            x: q[0],
                            y: q[1],
                            h: Some(q[2]),
                            ..target_clone()
                        };
                        let mut info = Follower::default()
                            .find(here, target, Some(&fresh), Some(&world), 0)
                            .clone();
                        explain_closed(&mut info, &raw, &here, &state);
                        if !fresh.edges(s).contains(&g)
                            && info.found
                            && info.via.is_empty()
                            && !info.ends_short
                            && info.blocked.is_none()
                            && info.ends_off_m.is_none()
                            && info.points.len() <= 2
                            // Ground of the world's other state beside the
                            // player is no door one walks through.
                            && !raw.gates().gates[gate as usize].kind.is_state()
                        {
                            open.push((map, gate, p, q, info.points.clone()));
                        }
                        if let Ok(f) = fresh.find(p, true, [q[0], q[1]], Some(q[2])) {
                            assert!(
                                f.nodes
                                    .windows(2)
                                    .all(|w| fresh.edges(w[0]).contains(&w[1]))
                            );
                            let state = raw.gates().gates[gate as usize].kind.is_state();
                            if !fresh.edges(s).contains(&g) && !f.ends_short && !state {
                                if f.points.len() <= 2 {
                                    direct.push((map, s, g));
                                } else {
                                    detours += 1;
                                }
                            }
                        }
                    }
                }
                (open, direct, detours)
            };
            std::thread::scope(|s| {
                let ask = &ask;
                let all: Vec<_> = (0..8).map(|_| s.spawn(ask)).collect();
                for one in all {
                    let (o, d, n) = one.join().unwrap();
                    open.extend(o);
                    direct.extend(d);
                    detours += n;
                }
            });
        }
        println!(
            "{cases} removed directions tested both ways, {detours} detours (live inventory {})",
            state.inventory.is_some()
        );
        if state.inventory.is_none()
            && let Ok(n) = std::env::var("CODEX_GATE_COUNT")
        {
            assert_eq!(cases, n.parse::<usize>().unwrap());
        }
        for o in &open {
            println!("OPEN {o:?}");
        }
        assert!(open.is_empty(), "{}", open.len());
        assert!(cases > 0 && direct.is_empty(), "{direct:?}");
    }

    #[test]
    fn live_opening_requires_confirmation_before_both_searches_cross() {
        let (raw, _) = door_field_walled(11);
        let state = WorldState::observed();
        let closed = Arc::new(raw.with_state(&state).unwrap());
        let here = [40., 0., 0.];
        let goal = [32., 0.];
        let through = raw.find(here, true, goal, Some(0.)).unwrap();
        let (why, prefix, _) = raw.blocked_prefix(&through, &state).unwrap();
        assert_eq!(why.says, "Open the door from this side");
        assert_eq!(prefix, vec![here]);
        assert!(closed.find(here, true, goal, Some(0.)).is_err());
        let map = raw.map;
        let w = World::new(vec![closed], &[]);
        assert!(w.find(map, here, true, map, goal, Some(0.)).is_err());
        let mut opened = state;
        opened.flags.insert(10000560);
        assert!(raw.with_state(&opened).is_none());
        assert!(raw.blocked_prefix(&through, &opened).is_none());
    }

    #[test]
    #[ignore = "set CODEX_GATE_FIXTURE to a locally built paths directory"]
    fn state_change_snapshots() {
        use crate::ways::GateKind;
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_GATE_FIXTURE").unwrap());
        let mut checked = 0;
        for map in MapName::ALL {
            let raw = Graph::from_bytes(
                &std::fs::read(dir.join(format!("{}.bin", map.as_str()))).unwrap(),
            )
            .unwrap();
            let table = raw.gates();
            let fresh = raw.with_state(&WorldState::fresh());
            let base = fresh.as_ref().unwrap_or(&raw);
            for kind in [
                GateKind::Key,
                GateKind::Seal,
                GateKind::Lever,
                GateKind::Boss,
                GateKind::StateOn,
                GateKind::Flood,
            ] {
                let mut changed = false;
                for (id, g) in table
                    .gates
                    .iter()
                    .enumerate()
                    .filter(|(_, g)| g.kind == kind)
                {
                    let state = match kind {
                        GateKind::Key | GateKind::Seal => WorldState::read([], g.keys()),
                        _ => WorldState::read(g.flags.iter().take(1).copied(), []),
                    };
                    let exists = table.edges.iter().any(|&(a, b, i)| {
                        i as usize == id
                            && !base.edges(a).contains(&b)
                            && (g.open_in(&state)
                                || g.passable_closed(&state, &raw.position(a), &raw.position(b)))
                    });
                    if !exists && kind != GateKind::StateOn {
                        continue;
                    }
                    let after = raw.with_state(&state);
                    let graph = after.as_ref().unwrap_or(&raw);
                    let count = table
                        .edges
                        .iter()
                        .filter(|&&(a, b, i)| {
                            i as usize == id
                                && !base.edges(a).contains(&b)
                                && graph.edges(a).contains(&b)
                        })
                        .count();
                    let mut nodes = 0;
                    for &(a, b, i) in &table.nodes {
                        let gate = &table.gates[i as usize];
                        if gate.open_in(&state) == gate.open_in(&WorldState::fresh()) {
                            continue;
                        }
                        for n in a..b {
                            assert_ne!(base.is_off(n), graph.is_off(n));
                            assert_eq!(graph.is_off(n), !gate.open_in(&state));
                            nodes += 1;
                        }
                    }
                    if count + nodes == 0 {
                        continue;
                    }
                    println!(
                        "snapshot {map:?} {kind:?} id {} flags {:?} items {:?} edges {count} nodes {nodes}",
                        g.id, state.flags, state.items
                    );
                    checked += 1;
                    changed = true;
                    break;
                }
                if table.gates.iter().any(|g| g.kind == kind) {
                    assert!(
                        changed,
                        "{map:?} {kind:?} never changes any directed edge or node"
                    );
                }
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn isolated_start_cannot_switch_floor_or_cross_a_thin_wall() {
        for (from, other, end) in [
            ([0., 0., 40.], [0., 0., 0.], [60., 0., 0.]),
            ([0., 0., 0.], [2., 0., 0.], [4., 0., 0.]),
        ] {
            let mut b = GraphBuilder::default();
            for p in [from, other, end] {
                b.add_node(p);
            }
            b.add_two_way(1, 2);
            let g = Arc::new(b.finish(MapName::Overworld));
            let world = World::new(vec![g.clone()], &[]);
            for q in [other, end] {
                let xy = [q[0], q[1]];
                assert!(g.find(from, true, xy, Some(q[2])).is_err());
                assert!(
                    world
                        .find(g.map, from, true, g.map, xy, Some(q[2]))
                        .is_err()
                );
            }
        }
        let turn = [[0., 0., 0.], [8., 0., 0.], [8., 8., 0.]];
        assert_eq!(smooth(&turn), turn);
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
    fn a_waypoint_off_the_mesh_stops_at_the_last_node() {
        let (g, _) = grid(5, 5, 8.0, &[]);
        let f = g
            .find([0.0, 0.0, 0.0], true, [32.0 + 50.0, 0.0], None)
            .unwrap();
        assert_eq!(*f.points.last().unwrap(), [32.0, 0.0, 0.0]);
        assert!((f.length_m - 32.0).abs() < 0.5);
        // Far off: the walking path ends on the ground, the last point of
        // it not pulled toward the waypoint.
        assert!(f.ends_short);
        assert_eq!(f.points.len(), 2);
        // A few metres off the ground counts as reached.
        let near = g
            .find([0.0, 0.0, 0.0], true, [32.0 + 6.0, 0.0], None)
            .unwrap();
        assert!(!near.ends_short);
    }

    #[test]
    fn caria_adds_only_local_walks_and_one_way_safe_drops() {
        use caria_data::{BASE, CUT, DROP, POINTS, WALK};
        let mut links = std::collections::HashSet::new();
        for &[x, y, _] in POINTS {
            assert!((1664. ..=2176.).contains(&x) && (3456. ..=3968.).contains(&y));
            assert!((x - 2008.3).hypot(y - 3778.7) > 4.);
        }
        for &(a, b) in CUT {
            assert!((a as usize) < BASE && (b as usize) < BASE);
            assert!(links.insert((a, b)));
        }
        for &(a, b) in WALK {
            assert!(a < b && (b as usize) >= BASE && (b as usize) < BASE + POINTS.len());
            assert!(links.insert((a, b)) && links.insert((b, a)));
        }
        for &(a, b) in DROP {
            let fall = POINTS[a as usize - BASE][2] - POINTS[b as usize - BASE][2];
            assert!(fall > 0. && fall < 16.);
            assert!(links.insert((a, b)) && !links.contains(&(b, a)));
        }
    }

    #[test]
    fn a_directed_retry_stops_on_the_reachable_side() {
        let mut b = GraphBuilder::default();
        let from = b.add_node([0., 0., 0.]);
        let near = b.add_node([8., 0., 0.]);
        let far = b.add_node([10., 0., 0.]);
        b.add_two_way(from, near);
        b.add_edge(far, near);
        let g = b.finish(MapName::Overworld);
        let f = g.find([0.; 3], true, [10.1, 0.], Some(0.)).unwrap();
        assert!(f.ends_short);
        assert_eq!(f.nodes, [from, near]);
        assert_eq!(f.length_m, 8.);
        assert_eq!(
            g.find([0.; 3], true, [10., 0.], Some(0.)),
            Err(NoPath::Unreachable)
        );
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
    fn a_goal_reached_only_one_way_gives_way_to_one_beside_it() {
        // The start's piece holds the node nearest the waypoint, but only
        // a way from it (a gate open from the other side); one a metre
        // beside it is reached.
        let mut b = GraphBuilder::default();
        let s = b.add_node([0.0, 0.0, 0.0]);
        let mid = b.add_node([10.0, 0.0, 0.0]);
        let beside = b.add_node([20.0, 1.0, 0.0]);
        let nearest = b.add_node([20.0, 0.0, 0.0]);
        b.add_two_way(s, mid);
        b.add_two_way(mid, beside);
        b.add_edge(nearest, mid);
        let g = b.finish(MapName::Overworld);
        let f = g.find([0.0, 0.0, 0.0], true, [20.0, 0.0], None).unwrap();
        let end = f.points.last().unwrap();
        assert!((end[0] - 20.0).hypot(end[1]) <= 1.01, "{end:?}");
        assert!(f.length_m < 22.0, "{}", f.length_m);
        // Still none when the reached ground is far from the waypoint.
        let mut b = GraphBuilder::default();
        let s = b.add_node([0.0, 0.0, 0.0]);
        let far = b.add_node([10.0, 0.0, 0.0]);
        let nearest = b.add_node([20.0, 0.0, 0.0]);
        b.add_two_way(s, far);
        b.add_edge(nearest, far);
        let g = b.finish(MapName::Overworld);
        assert_eq!(
            g.find([0.0, 0.0, 0.0], true, [20.0, 0.0], None),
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
        // Without a height, only an ambiguous *equal* start can be tried.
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
        assert_eq!(*f.points.last().unwrap(), [40.0, 4.0, 0.0]);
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
                gate: None,
                needs: None,
                entity: 10,
                name: None,
                doubtful: false,
            },
            Link {
                kind: LinkKind::Portal,
                from: end(MapName::Underground, 152.0, -300.0),
                to: end(MapName::Underground, 1000.0, -300.0),
                two_way: false,
                gate: None,
                needs: Some("a key".into()),
                entity: 11,
                name: None,
                doubtful: false,
            },
            // No ground near it: left out.
            Link {
                kind: LinkKind::Lift,
                from: end(MapName::Overworld, 5000.0, 100.0),
                to: end(MapName::Underground, 8.0, -300.0),
                two_way: true,
                gate: None,
                needs: None,
                entity: 12,
                name: None,
                doubtful: false,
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
        for part in &r.parts {
            let run = WalkRun::from(part);
            for graph in &w.graphs {
                if graph.map == part.map {
                    let positions: Vec<_> = run
                        .in_graph(graph)
                        .unwrap()
                        .iter()
                        .map(|&n| graph.position(n))
                        .collect();
                    assert_eq!(positions, part.points);
                } else {
                    assert!(run.in_graph(graph).is_none());
                }
            }
        }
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

    /// The light a boss leaves behind is taken where it saves a long walk
    /// back; a way on foot of about its length stays.
    #[test]
    fn a_boss_light_saves_the_walk_back() {
        const O: MapName = MapName::Overworld;
        let mut b = GraphBuilder::default();
        let arena = spring_row(&mut b, 0.0, 0.0, 0.0, 30);
        let way_in = spring_row(&mut b, 0.0, 16.0, 0.0, 30);
        b.add_two_way(arena[29], way_in[29]);
        let g = Arc::new(b.finish(O));
        let light = |at: f32| {
            let end = |y| LinkEnd {
                map: O,
                at: [at, y, 0.],
            };
            let mut gate = crate::ways::Gate::transition(
                crate::ways::GateKind::Event,
                1,
                [at, 0., 0.],
                "test".into(),
            );
            gate.flags = vec![7];
            let link = Link {
                kind: LinkKind::Portal,
                entity: 1,
                two_way: false,
                gate: Some(gate),
                name: None,
                needs: None,
                from: end(0.),
                to: end(16.),
                doubtful: false,
            };
            let w = World::new(vec![g.clone()], &[link]);
            assert!(w.unplaced_reasons.is_empty());
            let walk = g.find([at, 0., 0.], true, [at, 16.], Some(0.)).unwrap();
            w.shortcut_for(&walk, true, [at, 16.], Some(0.))
        };
        assert_eq!(light(40.).unwrap().via.len(), 1);
        assert!(light(216.).is_none());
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
                gate: None,
                needs: needs.map(str::to_string),
                entity: 0,
                name: needs.map(|_| "the grand lift".to_string()),
                doubtful: false,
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
    fn a_connection_needs_ground_at_both_ends() {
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
            gate: None,
            needs: None,
            entity,
            name: None,
            doubtful: false,
        };
        let links = vec![
            // 90 m from the cave floor, 8 m above it: left out.
            link(1000.0, -92.0, 1),
            link(1089.0, -100.0, 5),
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
                gate: None,
                needs: None,
                entity: 4,
                name: None,
                doubtful: false,
            },
        ];
        let w = World::new(
            vec![
                Arc::new(top.finish(MapName::Overworld)),
                Arc::new(cave.finish(MapName::Underground)),
            ],
            &links,
        );
        assert_eq!((w.placed(), w.unplaced), (1, 4));
        assert!(!w.is_placed(0) && w.is_placed(1));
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
        // Keep the true exit marker separate from the supported way.
        assert_eq!(r.via[0].to.at, [1089.0, 0.0, -100.0]);
        assert_eq!(r.parts[1].points[0], [1090.0, 0.0, -100.0]);
        assert!((r.parts[1].length_m - 72.0).abs() < 3.0, "{:?}", r.parts[1]);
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
    fn a_closed_door_below_a_ladder_stops_at_the_top() {
        let mut b = GraphBuilder::default();
        let p = [3080.25, 6721., 372.];
        let q = [3081., 6720.5, 332.75];
        let top = b.add_node(p);
        let foot = b.add_node(q);
        b.add_two_way(top, foot);
        let mut t = door_field().0.gates().clone();
        t.gates[0].at = q;
        t.gates[0].kind = crate::ways::GateKind::Key;
        t.gates[0].item = Some(8010);
        t.edges = vec![(top, foot, 0), (foot, top, 0)];
        b.set_gates(t);
        let mut g = b.finish(MapName::Overworld);
        g.set_climbs(&[(foot, top, NoteKind::Ladder)]);
        let found = g.find(p, true, [q[0], q[1]], Some(q[2])).unwrap();
        let stop = g.blocked_on(&found, &WorldState::observed()).unwrap();
        assert_eq!(stop.at, p);
        assert!(stop.says.contains("below"));
        assert_eq!(
            stop.action.unwrap().phases[0].step,
            crate::ways::actions::Step::Inspect
        );
        assert!(
            g.blocked_on(&found, &WorldState::read([10000560], []))
                .is_none()
        );
    }

    #[test]
    fn an_open_door_cannot_connect_a_floor_over_thirty_metres_below_it() {
        use crate::ways::GateKind;
        for kind in [
            GateKind::Key,
            GateKind::OneWay,
            GateKind::Door,
            GateKind::Lift,
        ] {
            let mut b = GraphBuilder::default();
            let a = b.add_node([3046.25, 6567., 345.25]);
            let floor = b.add_node([3044.25, 6568.25, 345.25]);
            let pit = b.add_node([3045.25, 6569., 313.75]);
            b.add_two_way(a, floor);
            b.add_two_way(a, pit);
            let mut t = door_field().0.gates().clone();
            t.gates[0].kind = kind;
            t.edges = vec![(a, floor, 0), (a, pit, 0)];
            b.set_gates(t);
            let blank = b.finish(MapName::Overworld).to_bytes();
            for climb in [false, true] {
                let mut g = Graph::from_bytes(&blank).unwrap();
                if climb {
                    g.set_climbs(&[(a, pit, NoteKind::Ladder)]);
                }
                g.bind_drops(&blank, &[]);
                assert!(g.edges(a).contains(&floor));
                let permitted = climb || kind == GateKind::Lift;
                assert_eq!(g.edges(a).contains(&pit), permitted);
                assert_eq!(g.edges(pit).contains(&a), permitted);
            }
        }
    }

    #[test]
    fn a_parallel_edge_to_a_coincident_node_cannot_bypass_the_cut() {
        let mut b = GraphBuilder::default();
        let a = b.add_node([3531., 6981.75, 95.25]);
        let q = [3530.75, 6983.75, 95.];
        let goal = b.add_node(q);
        let alias = b.add_node(q);
        let lower = b.add_node([q[0], q[1], q[2] - 6.]);
        for n in [goal, alias, lower] {
            b.add_two_way(a, n);
        }
        b.add_two_way(alias, goal);
        let mut t = door_field().0.gates().clone();
        t.gates[0].kind = crate::ways::GateKind::Boss;
        t.gates[0].front = None;
        t.edges = vec![(a, goal, 0)];
        b.set_gates(t.clone());
        let mut raw = b.finish(MapName::Overworld);
        assert!(raw.gates().edges.contains(&(a, alias, 0)));
        // An old graph containing only the original cut.
        raw.gates = Arc::new(t);
        let loaded = Graph::from_bytes(&raw.to_bytes()).unwrap();
        let closed = loaded.with_state(&WorldState::observed()).unwrap();
        assert_eq!(closed.edges(a), &[lower]);
        assert!(closed.edges(alias).contains(&a));
        assert!(closed.edges(goal).contains(&a));
        assert!(loaded.edges(a).contains(&alias));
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
        assert_eq!(length(&s), length(&pts));
        assert_eq!(s, [pts[0], pts[2], pts[4]]);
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
            every: false,
            unless: Vec::new(),
            during: Vec::new(),
            id: 10001560,
            kind: crate::ways::GateKind::OneWay,
            flags: vec![10000560, 10008560],
            item: None,
            at: [36.0, 0.0, 0.0],
            front: Some([1.0, 0.0]),
            lever: None,
            boss: None,
            area: None,
            also: Vec::new(),
            text: String::new(),
            source: "test".into(),
            hand: false,
            free: false,
            lift: None,
        });
        table.edges = vec![(a, b, 0), (b, a, 0)];
        let mut g = Graph::from_bytes(&g.to_bytes()).unwrap();
        g.gates = Arc::new(table);
        (Graph::from_bytes(&g.to_bytes()).unwrap(), id)
    }

    /// A hidden wall (stage 67): the search goes through it in every
    /// state, the player's route stops at it with the line until its flag
    /// is on, and no place behind it is lost.
    #[test]
    fn a_hidden_wall_stops_the_route_and_loses_no_place() {
        use crate::navigate::{Follower, Here, PlanPoint, Target, plan, stop_at_wall};
        let (mut g, _) = door_field_walled(11);
        let mut table = (*g.gates).clone();
        table.gates[0].kind = crate::ways::GateKind::Wall;
        table.gates[0].flags = vec![77];
        g.gates = Arc::new(table);
        let bytes = g.to_bytes();
        let again = || Graph::from_bytes(&bytes).unwrap();
        let standing = WorldState::observed();
        let mut gone = WorldState::observed();
        gone.flags.insert(77);
        let route = |state: &WorldState, x: f32, h: bool, to: f32| {
            let g = g.with_state(state).unwrap_or_else(again);
            let here = Here {
                map: MapName::Overworld,
                at: [x, 0., 0.],
                have_height: h,
            };
            let target = Target {
                route: "r".into(),
                waypoint: 1,
                name: "w".into(),
                map: MapName::Overworld,
                x: to,
                y: 0.,
                h: Some(0.),
                dungeon: None,
            };
            let mut info = Follower::default()
                .find(here, target, Some(&g), None, 1)
                .clone();
            stop_at_wall(&mut info, &g, &here, state);
            assert!(info.found && info.points.len() > 1, "{info:?}");
            info
        };
        // From both sides, from far and from right in front of it (the
        // node next to the player lies behind it), and to a waypoint just
        // behind it.
        for (from, to) in [
            (0., 80.),
            (80., 0.),
            (35.5, 80.),
            (36.5, 0.),
            (0., 37.),
            (35.9, 36.1),
        ] {
            // Also before the game is read.
            for state in [&standing, &WorldState::default()] {
                let info = route(state, from, true, to);
                let b = info.blocked.expect("the wall stands");
                assert_eq!(b.kind, crate::ways::GateKind::Wall);
                assert_eq!(b.says, "Hit this wall to open the way.");
                let end = info.points.last().unwrap()[0];
                assert!((end - 36.) * (from - 36.) > 0., "{from} -> {to}: {end}");
                assert!((end - 36.).abs() <= 0.7, "{from} -> {to}: {end}");
            }
            let open = route(&gone, from, true, to);
            assert!(open.blocked.is_none());
            assert!((open.points.last().unwrap()[0] - to).abs() <= 4.);
        }
        // Not on the way: no line. Without a height the player's own step
        // is not judged, the path still is.
        assert!(route(&standing, 0., true, 24.).blocked.is_none());
        assert!(route(&standing, 48., true, 80.).blocked.is_none());
        assert!(route(&standing, 0., false, 80.).blocked.is_some());
        // A cell that reaches under the wall: over its plane and back is a
        // walk along it, over it three times is a way through.
        let (a, b) = ([32., 0., 0.], [40., 0., 0.]);
        let says = |line: &[Point]| g.standing_wall(None, line, None, &standing).map(|w| w.0);
        assert_eq!(says(&[a, b, a]), None);
        assert_eq!(says(&[a, b, a, b]), Some(3));
        assert_eq!(says(&[a, b, [80., 0., 0.], b, a]), Some(1));
        // Planned legs and the best order use the same graph.
        let points = [0., 80.].map(|x| PlanPoint {
            map: MapName::Overworld,
            at: [x, 0.],
            h: Some(0.),
            dungeon: None,
        });
        for state in [
            &standing,
            &gone,
            &WorldState::fresh(),
            &WorldState::default(),
        ] {
            let g = Arc::new(g.with_state(state).unwrap_or_else(again));
            let legs = plan(&mut |_| Some(g.clone()), None, &points);
            assert!(legs.len() == 1 && legs[0].found);
            assert!(legs[0].points.last().unwrap()[0] > 76.);
        }
    }

    fn walk(g: &Graph, from: [f32; 2], to: [f32; 2]) -> f32 {
        g.find([from[0], from[1], 0.0], true, to, Some(0.0))
            .unwrap()
            .length_m
    }

    #[test]
    fn failed_walk_stacks_and_roof_chords_never_supply_walks() {
        let mut b = GraphBuilder::default();
        let top = b.add_node([3379.5, 6596.25, 281.75]);
        let missing = b.add_node([3384.25, 6614.75, 272.75]);
        let lower = b.add_node([3388.25, 6622.25, 261.25]);
        let roof = b.add_node([5657.75, 1049.75, 1112.]);
        let lip = b.add_node([5664.5, 1045.75, 1106.5]);
        let bridge = b.add_node([3384.25, 6614.75, 281.75]);
        b.add_two_way(top, missing);
        b.add_two_way(missing, lower);
        b.add_two_way(top, lower);
        b.add_two_way(top, bridge);
        b.add_two_way(roof, lip);
        let g = Graph::from_bytes(&b.finish(MapName::Overworld).to_bytes()).unwrap();
        assert_eq!(g.edges(top), &[bridge]);
        for n in [missing, lower, roof, lip] {
            assert!(g.edges(n).is_empty());
        }
        assert_eq!(g.node_near(g.position(missing), 8., 2.), None);
        assert!(g.start_candidates(&g.position(missing), true).is_empty());
        assert!(g.crosses_cut(g.position(roof), g.position(lip)));
        assert!(!lost_support(
            MapName::Underground,
            g.position(top),
            g.position(lower)
        ));
        assert!(lost_support(
            MapName::Overworld,
            [3442.5, 6630.75, 303.5],
            [3436., 6633.75, 303.75]
        ));
        assert!(!lost_support(
            MapName::Overworld,
            [5657.75, 1049.75, 1097.],
            [5664.5, 1045.75, 1097.]
        ));
    }

    #[test]
    fn church_roof_retry_on_the_lip_does_not_validate_the_gap() {
        let mut b = GraphBuilder::default();
        let bank = b.add_node([5672.75, 4433., 481.25]);
        let roof = b.add_node([5667.75, 4430.25, 475.]);
        let inside = b.add_node([5676.25, 4427., 481.]);
        let floor = b.add_node([5672.75, 4433., 463.]);
        let lower = b.add_node([5667.75, 4430.25, 463.]);
        b.add_two_way(bank, roof);
        b.add_two_way(bank, inside);
        b.add_two_way(floor, lower);
        let other_bank = b.add_node([5700.25, 4429.75, 481.]);
        let other_floor = b.add_node([5694., 4420., 465.25]);
        b.add_edge(other_bank, other_floor);
        // Read the historical edge from a graph made without this veto.
        let mut g = b.finish(MapName::Overworld);
        assert_eq!(g.edges(bank).len(), 2);
        g.map = MapName::Dlc;
        let g = Graph::from_bytes(&g.to_bytes()).unwrap();
        assert_eq!(g.edges(bank), &[inside]);
        assert!(g.edges(roof).is_empty());
        assert_eq!(g.edges(floor), &[lower]);
        assert!(!g.walk_edge(other_bank, other_floor));
        assert!(g.walk_edge(bank, inside));
        let tread = [5636.25, 4451.5, 460.5];
        let ground = [5632.5, 4454.25, 458.5];
        assert!(g.crosses_cut(tread, ground));
        assert!(g.crosses_cut(ground, tread));
        assert!(!g.crosses_cut(tread, tread));
        assert!(!g.crosses_cut(ground, ground));
        assert!(g.crosses_cut(g.position(bank), g.position(roof)));
        assert!(!g.crosses_cut(g.position(floor), g.position(lower)));
    }

    /// The platform stands at the top. The shaft stays closed for walking,
    /// but the ride down starts from ground on either side of the stop.
    #[test]
    fn a_lifts_shaft_is_no_wall_before_its_own_stop() {
        for x in [98., 102.] {
            let mut b = GraphBuilder::default();
            let top = b.add_node([x, 100., 50.]);
            let foot = b.add_node([100. + (100. - x) * 2., 100., 10.]);
            b.add_edge(top, foot);
            let links: Vec<Link> = serde_json::from_str(
                r#"[{"kind":"lift","entity":7,"two_way":true,
                "from":{"map":"overworld","at":[100,100,50]},
                "to":{"map":"overworld","at":[104,100,10]},
                "gate":{"kind":"lift","source":"","id":7,"flags":[],"at":[100,100,50],
                    "lift":{"platform":6,"position":5,"moving":4,
                        "upper":[100,100,50],"lower":[104,100,10]}}}]"#,
            )
            .unwrap();
            let gate = links[0].gate.clone().unwrap();
            b.set_gates(GateTable {
                gates: vec![gate],
                edges: vec![(top, foot, 0)],
                nodes: vec![],
            });
            let mut state = WorldState::observed();
            state.flags.insert(5);
            let g = b.finish(MapName::Overworld).with_state(&state).unwrap();
            assert!(!g.edges(top).contains(&foot), "{x}");
            assert!(!g.short_of(g.position(top), [100., 100.], Some(50.)), "{x}");
            let mut links = links;
            links[0].to.at = g.position(foot);
            let w = World::new(vec![Arc::new(g)], &links);
            assert!(
                w.unplaced_reasons.is_empty(),
                "{x}: {:?}",
                w.unplaced_reasons
            );
        }
    }

    #[test]
    fn flood_stops_at_the_dry_bank_until_drained() {
        let (door, _) = door_field();
        let mut b = GraphBuilder::default();
        let start = b.add_node([0., 0., 0.]);
        let bank = b.add_node([4., 0., 0.]);
        let water = b.add_node([6., 0., 0.]);
        let far = b.add_node([12., 0., 0.]);
        b.add_two_way(start, bank);
        b.add_two_way(bank, water);
        b.add_two_way(water, far);
        let mut table = door.gates().clone();
        table.gates[0] = crate::ways::Gate {
            kind: crate::ways::GateKind::Flood,
            at: [52., 0., 5.],
            area: Some([47., 10.]),
            flags: vec![21000500],
            front: None,
            ..table.gates[0].clone()
        };
        // The far edge is untagged, as can happen with overlapping gates.
        table.edges = vec![(bank, water, 0), (water, bank, 0)];
        b.set_gates(table);
        let raw = Graph::from_bytes(&b.finish(MapName::Dlc).to_bytes()).unwrap();
        let state = WorldState::fresh();
        let fresh = raw.with_state(&state).unwrap();
        assert!(fresh.edges(far).is_empty());
        assert!(
            fresh
                .find(raw.position(water), true, [0., 0.], Some(0.))
                .is_err()
        );
        assert!(
            !fresh
                .find([0.; 3], true, [5.1, 0.], Some(0.))
                .is_ok_and(|f| !f.ends_short)
        );
        let open = raw.find([0.; 3], true, [12., 0.], Some(0.)).unwrap();
        let (closed, points, _) = raw.blocked_prefix(&open, &state).unwrap();
        assert!(WalkRun::from(&open).in_graph(&raw).is_some());
        assert!(WalkRun::from(&open).in_graph(&fresh).is_none());
        assert_eq!(closed.at, raw.position(water));
        assert_eq!(points.last(), Some(&raw.position(bank)));
        assert!(raw.with_state(&WorldState::read([21000500], [])).is_none());
    }

    #[test]
    fn coincident_sides_of_a_closed_gate_are_not_safe_anchors() {
        let (door, _) = door_field();
        let mut b = GraphBuilder::default();
        let a = b.add_node([36., 0., 0.]);
        let far = b.add_node([36.01, 0., 0.]);
        let end = b.add_node([40., 0., 0.]);
        b.add_two_way(a, far);
        b.add_two_way(far, end);
        let mut gates = door.gates().clone();
        gates.edges = vec![(a, far, 0), (far, a, 0)];
        b.set_gates(gates);
        let g = Graph::from_bytes(&b.finish(MapName::Overworld).to_bytes()).unwrap();
        let fresh = g.with_state(&WorldState::fresh()).unwrap();
        assert_eq!(
            fresh.find([36., 0., 0.], true, [40., 0.], Some(0.)),
            Err(NoPath::StartOffMesh)
        );
        assert!(
            !fresh
                .find([40., 0., 0.], true, [36., 0.], Some(0.))
                .is_ok_and(|p| !p.ends_short)
        );
    }

    fn underground_target(at: Point) -> crate::navigate::Target {
        crate::navigate::Target {
            route: "route".into(),
            waypoint: 1,
            name: "destination".into(),
            map: MapName::Underground,
            x: at[0],
            y: at[1],
            h: Some(at[2]),
            dungeon: None,
        }
    }

    #[test]
    fn a_route_stops_at_the_first_obstruction_even_on_a_later_map() {
        use crate::navigate::{Follower, Here, explain_closed_link};
        use crate::ways::{Gate, GateKind};
        use MapName::{Overworld as O, Underground as U};

        let mut surface = GraphBuilder::default();
        let mut cave = GraphBuilder::default();
        let row = |b: &mut GraphBuilder, x: f32, z| {
            let a = b.add_node([x, 0., z]);
            let b1 = b.add_node([x + 8., 0., z]);
            b.add_two_way(a, b1);
            (a, b1)
        };
        row(&mut surface, 0., 50.);
        row(&mut surface, 40., 70.);
        let (_, lip) = row(&mut cave, 80., 0.);
        let (inside, _) = row(&mut cave, 96., 0.);
        cave.add_two_way(lip, inside);
        let mut fog = Gate::transition(GateKind::Boss, 12, [92., 0., 0.], "fog".into());
        fog.flags.push(13);
        cave.set_gates(GateTable {
            gates: vec![fog],
            edges: vec![(lip, inside, 0)],
            nodes: vec![],
        });
        let surface = Arc::new(surface.finish(O));
        let cave = Arc::new(cave.finish(U));
        let spring = Link {
            kind: LinkKind::Spring,
            entity: 1,
            from: LinkEnd {
                map: O,
                at: [8., 0., 50.],
            },
            to: LinkEnd {
                map: O,
                at: [40., 0., 70.],
            },
            name: None,
            needs: None,
            gate: None,
            two_way: false,
            doubtful: false,
        };
        let mut crater = Gate::transition(GateKind::Boss, 2, [48., 0., 70.], "crater".into());
        crater.flags.push(3);
        let down = Link {
            kind: LinkKind::Descent,
            entity: 2,
            from: LinkEnd {
                map: O,
                at: crater.at,
            },
            to: LinkEnd {
                map: U,
                at: [80., 0., 0.],
            },
            gate: Some(crater),
            needs: Some("defeat the boss".into()),
            ..spring.clone()
        };
        let here = Here {
            map: O,
            at: [0., 0., 50.],
            have_height: true,
        };
        let target = underground_target([104., 0., 0.]);
        let search = |links: &[Link], flags: &[u32], mounted| {
            let mut s = WorldState::observed();
            s.flags.extend(flags);
            s.mounted = Some(mounted);
            let g = cave.with_state(&s).map_or_else(|| cave.clone(), Arc::new);
            let maps = vec![surface.clone(), g];
            let open = World::new(
                maps.clone(),
                &links
                    .iter()
                    .filter_map(|l| l.allowed_direction(&s))
                    .collect::<Vec<_>>(),
            );
            let all = World::new(maps, links);
            let mut info = Follower::default()
                .find(here, target.clone(), Some(&surface), Some(&open), 0)
                .clone();
            explain_closed_link(&mut info, &all, links, &here, &s);
            crate::navigate::say_where(&mut info, Some(&surface), &here, &s);
            info
        };
        let links = [spring.clone(), down.clone()];
        for mounted in [false, true] {
            let at_crater = search(&links, &[], mounted);
            let stop = at_crater.blocked.unwrap();
            assert_eq!(stop.id, 2);
            // The spring comes first, and it needs the steed.
            assert!(!stop.says.contains("Dismount"), "{}", stop.says);
            assert!(!stop.says.contains("Mount") && stop.stance.is_none());
            let mount = (!mounted).then_some(crate::ways::actions::MOUNT);
            assert_eq!(at_crater.via[0].stance, mount);
            assert_eq!(at_crater.via.len(), 1);
            assert_eq!(at_crater.parts[1].points.last(), Some(&down.from.at));

            let at_fog = search(&links, &[3], mounted);
            assert!(at_fog.found);
            assert_eq!(at_fog.blocked.unwrap().id, 12);
            assert_eq!(at_fog.via.len(), 2);
            assert!(at_fog.via[1].needs.as_ref().unwrap().contains("unverified"));
            assert_eq!(at_fog.parts[2].points.last(), Some(&cave.position(lip)));

            let through = search(&links, &[3, 13], mounted);
            assert!(through.found && through.blocked.is_none());
            assert_eq!(through.via.len(), 2);
            assert_eq!(
                through.parts.last().unwrap().points.last(),
                Some(&[104., 0., 0.])
            );
        }

        // A single missing requirement beats the shortcut missing two.
        let side = Link {
            gate: None,
            entity: 5,
            needs: None,
            ..down.clone()
        };
        let shortcut = Link {
            from: spring.from,
            ..down.clone()
        };
        let other = search(&[spring, side, shortcut], &[], false);
        assert_eq!(other.blocked.unwrap().id, 12);
        assert_eq!(other.via.len(), 2);

        // The marker beyond the map edge explains the destination but
        // cannot turn the unknown landing into an open connection.
        let remote = Link {
            to: LinkEnd {
                map: U,
                at: [10., 0., 0.],
            },
            ..down
        };
        let unsupported = search(&[links[0].clone(), remote], &[3, 13], false);
        assert!(unsupported.blocked.unwrap().says.contains("unverified"));
        assert_eq!(unsupported.via.len(), 1);
    }

    #[test]
    fn a_hurting_graph_drop_after_an_open_link_stops_at_the_lip() {
        use crate::navigate::Here;
        use MapName::{Overworld as O, Underground as U};
        let mut land = GraphBuilder::default();
        let mut cave = GraphBuilder::default();
        let here = Here {
            map: O,
            at: [0., 0., 30.],
            have_height: true,
        };
        land.add_node(here.at);
        let top = cave.add_node([20., 0., 0.]);
        let lip = cave.add_node([28., 0., 0.]);
        let foot = cave.add_node([30., 0., -16.]);
        cave.add_two_way(top, lip);
        cave.add_edge(lip, foot);
        let mut graph = cave.finish(U);
        graph.set_falls(&[(lip, foot, 16.)]);
        let target = underground_target(graph.position(foot));
        let mut state = WorldState::observed();
        state.mounted = Some(false);
        let passage = Link {
            kind: LinkKind::Descent,
            entity: 0,
            two_way: false,
            gate: None,
            name: None,
            needs: None,
            from: LinkEnd {
                map: O,
                at: here.at,
            },
            to: LinkEnd {
                map: U,
                at: graph.position(top),
            },
            doubtful: false,
        };
        let world = World::new(
            vec![
                Arc::new(land.finish(O)),
                Arc::new(graph.with_state(&state).unwrap()),
            ],
            &[passage],
        );
        assert!(
            world
                .find(O, here.at, true, U, [target.x, target.y], target.h)
                .is_err()
        );
        let (route, stop) = world.approach(&here, &target, &state).unwrap();
        assert_eq!(stop.kind, crate::ways::GateKind::Descent);
        assert!(stop.says.contains("health"));
        assert_eq!(route.via.len(), 1);
        assert_eq!(
            route.parts[1].points,
            [graph.position(top), graph.position(lip)]
        );
    }

    /// Finding 14: from the Red Wolf, just beaten, the jumps and ladders
    /// listed by hand lead to what lies behind the doors that only open
    /// from their other side.
    #[test]
    #[ignore = "requires the rebuilt Academy graph in CODEX_ACADEMY_PATHS"]
    fn academy_places_behind_the_one_way_doors_have_a_way() {
        use crate::navigate::{
            Follower, Graphs, Here, explain_closed, explain_closed_link, stop_at_wall,
        };
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_ACADEMY_PATHS").unwrap());
        // Name, place, what stops the way in a live world where only the
        // Red Wolf is beaten. First what lies behind 14001562.
        let fence = [
            ("Eccentric's Hood", [1887.1, 4836.9, 464.7], Some(14001800)),
            ("Glintstone Crown", [1857.6, 4807.5, 464.6], Some(14001800)),
            (
                "Sellen's Bell Bearing",
                [1849.8, 4821.5, 464.8],
                Some(14001800),
            ),
            ("Dark Moon Ring", [1846.4, 4809.0, 464.6], Some(14001800)),
            ("Grand Library", [1840.8, 4818.1, 464.7], Some(14001800)),
            ("Rennala", [1878.6, 4821.0, -528.2], Some(14001800)),
            // Round door 14001550: a jump over the rail, then the ladder.
            ("Glintstone Scarab", [1956.2, 4852.3, 449.0], None),
            ("Knight's Shield", [1926.6, 4853.1, 439.7], None),
            ("Crystal Dart x8", [1986.8, 4908.9, 424.9], None),
            ("Smithing Stone [5]", [1982.5, 4941.5, 417.2], None),
        ];
        let others = [
            ("Imbued Sword Key", [1801.1, 4956.1, 406.0], None),
            ("Smithing Stone [3]", [1812.4, 4937.4, 405.6], None),
            ("Lazuli Crown", [1783.5, 4943.6, 407.0], None),
            ("Somber Stone [4]", [1776.3, 4946.4, 385.8], None),
            ("Crystal Dart x5", [1823.6, 4999.4, 442.7], None),
            ("Radagon Icon", [1951.6, 5010.6, 436.1], None),
            ("Graven-School", [1927.5, 5032.3, 410.7], None),
            // Up the tower from the Crystal Cave, behind its seal.
            ("Terra Magica", [1867.5, 4882.2, 595.3], Some(1034451570)),
        ];
        // Only over the roof gap, which nothing confirms.
        let gap = [
            ("Full Moon Crossbow", [1804.0, 4994.4, 455.8]),
            ("Smithing Stone [4]", [1783.7, 4974.9, 443.5]),
        ];
        let (o, wolf) = (MapName::Overworld, [1957.2, 5020.6, 420.8]);
        let here = Here {
            map: o,
            at: wolf,
            have_height: true,
        };
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(dir));
        let exact = graphs.raw(o, &|_| ()).unwrap().exact_points() > 0;
        let mut walk = |state: &WorldState, at: Point| {
            graphs.set_state(state.clone());
            let world = graphs.world(&|_| ()).unwrap();
            let all = graphs.world_all(&|_| ()).unwrap();
            let raw = graphs.raw(o, &|_| ()).unwrap();
            let target = crate::navigate::Target {
                map: o,
                ..underground_target(at)
            };
            let mut info = Follower::default()
                .find(here, target, world.graph_at(o), Some(&world), 0)
                .clone();
            explain_closed(&mut info, &raw, &here, state);
            explain_closed_link(&mut info, &all, graphs.links(), &here, state);
            stop_at_wall(&mut info, &raw, &here, state);
            info
        };
        for mut state in [WorldState::fresh(), WorldState::observed()] {
            state.flags.insert(14000850);
            let live = state.live();
            state.mounted = live.then_some(false);
            for (i, &(name, at, stop)) in fence.iter().chain(&others).enumerate() {
                let info = walk(&state, at);
                let id = info.blocked.as_ref().map(|b| b.id);
                assert!(info.found && !info.ends_short, "{name} {live}");
                // The order of a fresh world walks through a boss.
                let stop = stop.filter(|&s| live || s != 14001800);
                assert_eq!(id, stop, "{name} {live}");
                if i < fence.len() {
                    let says = info.notes[0].text.as_deref().unwrap_or_default();
                    assert!(says.contains("strut"), "{name} {live}");
                }
            }
            for (name, at) in gap {
                let info = walk(&state, at);
                assert!(info.found, "{name} {live}");
                if exact {
                    // Its own way there needs no gap.
                    assert!(info.blocked.is_none() && !info.ends_short, "{name} {live}");
                    continue;
                }
                assert_eq!(info.blocked.is_some(), live, "{name} {live}");
            }
        }
        if exact {
            return;
        }
        // With the door in between open, the way leads to the gap and
        // stops there with a warning.
        let mut state = WorldState::observed();
        state.mounted = Some(false);
        state.flags.extend([14000850, 14000560]);
        let stop = walk(&state, gap[0].1).blocked.unwrap();
        assert_eq!(stop.at, [1755.75, 4968.0, 425.25]);
        assert!(stop.says.contains("unverified") && stop.says.contains("deadly"));
    }

    /// Night's Sacred Ground is reached over Nokron's roofs, step by step, and
    /// the seal before the Mimic Tear Ashes says what it takes.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_roofs_lead_to_the_mimic_tear_ashes_seal() {
        use crate::navigate::{Follower, Graphs, Here, explain_closed, stop_at_wall};
        let u = MapName::Underground;
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let raw = graphs.raw(u, &|_| ()).unwrap();
        // The boss's marker lies 29 m under its arena.
        let boss = raw.stands_at([4871.3, 7021.1], -222.9);
        assert!(boss.is_some_and(|h| (h + 193.5).abs() < 1.0), "{boss:?}");
        for keys in [0, 1] {
            let mut state = WorldState::observed();
            state.flags.insert(12020850);
            state.mounted = Some(false);
            if keys > 0 {
                state.flags.insert(12020575);
            }
            graphs.set_state(state.clone());
            let world = graphs.world(&|_| ()).unwrap();
            for from in [[4858.1, 6732.2, -187.0], [4793.3, 6901.3, -252.9]] {
                let here = Here {
                    map: u,
                    at: from,
                    have_height: true,
                };
                let target = crate::navigate::Target {
                    map: u,
                    ..underground_target([4915.0, 6861.6, -228.8])
                };
                let mut info = Follower::default()
                    .find(here, target, world.graph_at(u), Some(&world), 0)
                    .clone();
                explain_closed(&mut info, &raw, &here, &state);
                stop_at_wall(&mut info, &raw, &here, &state);
                println!(
                    "{keys} {from:?}: {:?} {} m, {:?}",
                    info.reason, info.length_m, info.blocked
                );
                assert!(info.found && info.via.is_empty(), "{keys} {from:?}");
                let shut = info.blocked.as_ref().map(|b| b.id);
                assert_eq!(shut, (keys == 0).then_some(12021575), "{keys} {from:?}");
            }
        }
    }

    /// From the front of door 14001550, which opens from its other side only,
    /// the way goes down the steps and up the ladder beside it. The gate once
    /// held a step 2 m before the door too, and the way stopped there.
    #[test]
    #[ignore = "requires the rebuilt Academy graph in CODEX_ACADEMY_PATHS"]
    fn a_shut_one_way_door_leaves_the_ladder_beside_it_open() {
        use crate::navigate::{Follower, Graphs, Here, explain_closed, stop_at_wall};
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_ACADEMY_PATHS").unwrap());
        let o = MapName::Overworld;
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(dir));
        if graphs.raw(o, &|_| ()).unwrap().exact_points() == 0 {
            return;
        }
        let mut state = WorldState::observed();
        state.flags.insert(14000850);
        state.mounted = Some(false);
        graphs.set_state(state.clone());
        let world = graphs.world(&|_| ()).unwrap();
        let raw = graphs.raw(o, &|_| ()).unwrap();
        let here = Here {
            map: o,
            at: [1954.91, 4871.43, 438.64],
            have_height: true,
        };
        for (name, to) in [
            ("ladder", [1947.59, 4882.09, 436.64]),
            ("Glintstone Scarab", [1956.2, 4852.3, 449.0]),
        ] {
            let target = crate::navigate::Target {
                map: o,
                ..underground_target(to)
            };
            let mut info = Follower::default()
                .find(here, target, world.graph_at(o), Some(&world), 0)
                .clone();
            explain_closed(&mut info, &raw, &here, &state);
            stop_at_wall(&mut info, &raw, &here, &state);
            assert!(info.found && !info.ends_short, "{name}: {:?}", info.reason);
            assert!(info.blocked.is_none(), "{name}: {:?}", info.blocked);
            assert!(info.length_m < 80.0, "{name}: {} m", info.length_m);
        }
    }

    /// Through the mouths of graves and tunnels no words warn: the sheets and
    /// thin fogs that stand there have no number, so nothing ever shuts them,
    /// and the stone door opens by a button.
    #[test]
    #[ignore = "requires the rebuilt Academy graph in CODEX_ACADEMY_PATHS"]
    fn the_mouth_of_a_grave_is_no_obstacle() {
        use crate::navigate::{Follower, Graphs, Here};
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_ACADEMY_PATHS").unwrap());
        let o = MapName::Overworld;
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(dir));
        if graphs.raw(o, &|_| ()).unwrap().exact_points() == 0 {
            return;
        }
        graphs.set_state(WorldState::observed());
        let world = graphs.world(&|_| ()).unwrap();
        for (name, a, b) in [
            // Walked on 24 December, in and out.
            (
                "Sainted Hero's Grave",
                [3249.75, 3191.75, 884.15],
                [3246.25, 3191.25, 884.0],
            ),
            (
                "the grave at 2534, 2927",
                [2534.25, 2927.25, 902.59],
                [2537.75, 2928.75, 902.54],
            ),
        ] {
            for (from, to) in [(a, b), (b, a)] {
                let here = Here {
                    map: o,
                    at: from,
                    have_height: true,
                };
                let target = crate::navigate::Target {
                    map: o,
                    ..underground_target(to)
                };
                let info = Follower::default()
                    .find(here, target, world.graph_at(o), Some(&world), 0)
                    .clone();
                assert!(info.found && !info.ends_short, "{name}: {:?}", info.reason);
                assert!(info.length_m < 12.0, "{name}: {} m", info.length_m);
                let said = |n: &WayNote| n.kind == NoteKind::Unproved;
                assert!(!info.notes.iter().any(said), "{name}: {:?}", info.notes);
            }
        }
    }

    /// Finding 23 (stage 72): on the owner's route through the Academy,
    /// three stops no way onto whose floor is known from the Academy's
    /// lifts and halls come out so (no goal at a wall), and a stop the
    /// guide does reach does not.
    #[test]
    #[ignore = "requires an Academy paths directory (plan 34) in CODEX_NO_WAY_IN_PATHS"]
    fn academy_stops_without_a_way_in_say_so() {
        use crate::navigate::{
            Follower, Graphs, Here, explain_closed, explain_closed_link, stop_at_wall,
        };
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_NO_WAY_IN_PATHS").unwrap());
        let o = MapName::Overworld;
        // Round door 14001550, which opens from the other side only: over the
        // rail west of it and up the ladder, as the owner went. The old
        // network has no such way and says so.
        let round = [
            ("Golden Rune [7]", [1964.1, 4848.0, 444.8]),
            ("Glintstone Scarab", [1956.2, 4852.3, 449.0]),
        ];
        // Its only known way goes through a seal or a boss far off (the
        // world's state decides which): a way, not "no way in". Printed.
        let far_way = ("Terra Magica", [1867.5, 4882.2, 595.3]);
        let reached = ("Olivinus Glintstone Crown", [1941.1, 4959.8, 403.9]);
        let starts: Vec<Point> = std::env::var("CODEX_NO_WAY_IN_FROM")
            .ok()
            .map(|v| {
                v.split(';')
                    .map(|p| {
                        let n: Vec<f32> = p.split(',').map(|x| x.trim().parse().unwrap()).collect();
                        [n[0], n[1], n[2]]
                    })
                    .collect()
            })
            .unwrap_or_else(|| {
                // The Red Wolf's arena, the waterwheel's top, the hall
                // west of it.
                vec![
                    [1957.2, 5020.6, 420.8],
                    [1925.8, 4955.5, 398.0],
                    [1852.25, 5004.0, 444.75],
                ]
            });
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(dir));
        let mut state = WorldState::observed();
        state.flags.insert(14000850);
        state.mounted = Some(false);
        graphs.set_state(state.clone());
        let world = graphs.world(&|_| ()).unwrap();
        let all = graphs.world_all(&|_| ()).unwrap();
        let raw = graphs.raw(o, &|_| ()).unwrap();
        let exact = raw.exact_points() > 0;
        let mut failed = Vec::new();
        for at in starts {
            let here = Here {
                map: o,
                at,
                have_height: true,
            };
            for (name, to) in round.iter().chain([&reached, &far_way]) {
                let target = crate::navigate::Target {
                    map: o,
                    ..underground_target(*to)
                };
                let mut info = Follower::default()
                    .find(here, target, world.graph_at(o), Some(&world), 0)
                    .clone();
                explain_closed(&mut info, &raw, &here, &state);
                explain_closed_link(&mut info, &all, graphs.links(), &here, &state);
                stop_at_wall(&mut info, &raw, &here, &state);
                eprintln!(
                    "{at:?} -> {name}: found {} reason {:?} short {} no_way_in {} off {:?} blocked {:?} end {:?} {:.0} m",
                    info.found,
                    info.reason,
                    info.ends_short,
                    info.no_way_in,
                    info.ends_off_m,
                    info.blocked.as_ref().map(|b| (b.id, b.kind)),
                    info.points.last(),
                    info.length_m,
                );
                let ok = if *name == reached.0 {
                    info.found && !info.ends_short && !info.no_way_in
                } else if *name == far_way.0 {
                    true
                } else if exact {
                    info.found && !info.ends_short && !info.no_way_in && info.blocked.is_none()
                } else {
                    info.found && info.no_way_in
                };
                if !ok {
                    failed.push(format!("{name} from {at:?}"));
                }
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }

    #[test]
    #[ignore = "set CODEX_UNDERGROUND_PATHS to a paths directory beside places.json"]
    fn underground_graces_and_ashes_have_a_route_or_a_verified_approach() {
        use crate::navigate::{Follower, Graphs, Here, explain_closed_link, stop_at_wall};
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_UNDERGROUND_PATHS").unwrap());
        let data: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.with_file_name("places.json")).unwrap())
                .unwrap();
        let mut stops: Vec<_> = data["places"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["kind"] == "grace" && p["map"] == "underground")
            .map(|p| {
                (
                    p["id"].as_str().unwrap(),
                    ["x", "y", "h"].map(|k| p[k].as_f64().unwrap() as f32),
                )
            })
            .collect();
        stops.push(("ashes", [4915., 6861.6, -228.8]));
        assert_eq!(stops.len(), 31);
        let here = Here {
            map: MapName::Overworld,
            at: [2088.7, 4323.7, 0.],
            have_height: false,
        };
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(dir));
        let mut foot = Vec::new();
        for (mode, radahn) in [
            (Some(false), false),
            (Some(true), false),
            (None, false),
            (Some(false), true),
        ] {
            let mut state = if mode.is_some() {
                WorldState::observed()
            } else {
                WorldState::fresh()
            };
            // Godrick is beaten: the castle's door on the way to the crater is
            // no wall of its own.
            state.flags.extend([10000800, 10000850]);
            state.mounted = mode;
            if radahn {
                state
                    .flags
                    .extend([1252380800, crate::paths::doors::STAR_FELL]);
            }
            graphs.set_state(state.clone());
            let world = graphs.world(&|_| ()).unwrap();
            let all = graphs.world_all(&|_| ()).unwrap();
            let raw = graphs.raw(here.map, &|_| ()).unwrap();
            let mut reached = 0;
            for (i, &(id, at)) in stops.iter().enumerate() {
                let mut info = Follower::default()
                    .find(
                        here,
                        underground_target(at),
                        world.graph_at(here.map),
                        Some(&world),
                        0,
                    )
                    .clone();
                explain_closed_link(&mut info, &all, graphs.links(), &here, &state);
                stop_at_wall(&mut info, &raw, &here, &state);
                assert!(
                    info.found && !info.points.is_empty(),
                    "{id} {mode:?} {radahn}"
                );
                if let Some(b) = &info.blocked {
                    assert!(!b.says.is_empty(), "{id}");
                } else {
                    assert!(
                        !info.via.is_empty() && !info.ends_short && info.ends_off_m.is_none(),
                        "{id}"
                    );
                    reached += 1;
                }
                if id == "g120701" && mode.is_some() {
                    assert_eq!(
                        info.blocked.as_ref().map(|b| b.id),
                        (!radahn).then_some(crate::paths::doors::CRATER_WAY)
                    );
                }
                let way = (
                    info.parts,
                    info.via.iter().map(|v| (v.from, v.to)).collect::<Vec<_>>(),
                    info.blocked.map(|b| b.id),
                );
                if mode == Some(true) {
                    assert!(foot[i] == way, "different way on Torrent to {id}");
                } else if mode == Some(false) && !radahn {
                    foot.push(way);
                }
            }
            assert!(
                reached
                    >= if mode.is_none() {
                        // The other 23 wait for the crater, a medallion, a
                        // medal or a boss's fog.
                        8
                    } else {
                        usize::from(radahn)
                    }
            );
        }
    }

    #[test]
    fn a_closed_grand_lift_leads_to_the_lift_and_says_what_it_needs() {
        use crate::coords::MapName;
        use crate::navigate::{Follower, Here, Target, explain_closed_link};
        use crate::ways::{Gate, GateKind};
        // Two rows of ground that do not touch: the low one at height 0,
        // the high one at 300, 1 km north. A Grand Lift joins them.
        let mut b = GraphBuilder::default();
        for (y, h) in [(0.0, 0.0), (-1000.0, 300.0)] {
            let ids: Vec<u32> = (0..26)
                .map(|i| b.add_node([i as f32 * 8.0, y, h]))
                .collect();
            for w in ids.windows(2) {
                b.add_two_way(w[0], w[1]);
            }
        }
        let g = Arc::new(b.finish(MapName::Overworld));
        let lift = Link {
            kind: LinkKind::Lift,
            from: LinkEnd {
                map: MapName::Overworld,
                at: [200.0, 0.0, 0.0],
            },
            to: LinkEnd {
                map: MapName::Overworld,
                at: [0.0, -1000.0, 300.0],
            },
            two_way: true,
            gate: Some(Gate {
                every: false,
                unless: Vec::new(),
                during: Vec::new(),
                id: 1038501500,
                kind: GateKind::Key,
                flags: Vec::new(),
                item: Some(8105),
                also: vec![8106],
                at: [200.0, 0.0, 0.0],
                front: None,
                lever: None,
                boss: None,
                area: None,
                text: "The Grand Lift of Dectus: needs both halves of the Dectus Medallion".into(),
                source: "test".into(),
                hand: true,
                free: false,
                lift: None,
            }),
            needs: Some("the Dectus Medallion (both halves)".into()),
            entity: 1038501500,
            name: None,
            doubtful: false,
        };
        let links = vec![lift];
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
            x: 160.0,
            y: -1000.0,
            h: Some(300.0),
            dungeon: None,
        };
        let all = World::new(vec![g.clone()], &links);
        let path = |state: &WorldState| {
            let open: Vec<Link> = links
                .iter()
                .filter(|l| l.gate.as_ref().is_none_or(|g| g.lets_through(state)))
                .cloned()
                .collect();
            let w = World::new(vec![g.clone()], &open);
            let mut info = Follower::default()
                .find(here, target.clone(), Some(&g), Some(&w), 1)
                .clone();
            explain_closed_link(&mut info, &all, &links, &here, state);
            info
        };
        // One half held: the path leads to the lift and says so.
        let info = path(&WorldState::read([], [8105]));
        let b = info.blocked.as_ref().expect("the closed lift is named");
        assert_eq!(b.id, 1038501500);
        assert!(b.says.contains("Dectus"));
        assert_eq!((b.item, b.item_held), (Some(8106), Some(false)));
        assert!(info.found);
        assert_eq!(info.points.last().unwrap()[0], 200.0);
        assert!(info.via.is_empty());
        // Both halves: the lift is taken.
        let info = path(&WorldState::read([], [8105, 8106]));
        assert!(info.blocked.is_none());
        assert_eq!(info.via.len(), 1);
        // No observation cannot supply the medallion.
        let info = path(&WorldState::default());
        assert!(info.blocked.is_none());
        assert!(info.via.is_empty());
    }

    #[test]
    fn a_closed_one_way_door_is_walked_from_its_open_side_only() {
        let (g, _) = door_field();
        assert_eq!(g.gates().gates.len(), 1, "the gates are kept in the file");
        // Only the raw diagnostic graph is open without state.
        assert!(g.with_state(&WorldState::default()).is_some());
        assert!(walk(&g, [0.0, 0.0], [80.0, 0.0]) < 85.0);
        let open = g.find([0.; 3], true, [80., 0.], Some(0.)).unwrap();
        assert!(
            open.points
                .windows(2)
                .any(|w| w == [[32., 0., 0.], [40., 0., 0.]])
        );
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
        assert_eq!(*info.points.last().unwrap(), [32.0, 0.0, 0.0]);
        assert_eq!(b.at, [36.0, 0.0, 0.0]);
        assert!(info.length_m < 45.0, "{}", info.length_m);
        // Finding 23: no way round to its front is known, so no way in:
        // the guide puts no X at the door's back.
        assert!(info.no_way_in && !info.ends_short);
        let run = crate::guide::Run::of(&info, &info.points, None, None, (0, 0));
        assert_eq!(run.stop, Some(crate::guide::Cue::Break));
        // From the east it opens: no word of it.
        let info = find([80.0, 0.0, 0.0], [0.0, 0.0]);
        assert!(info.blocked.is_none() && info.shorter_closed.is_none());
        assert!(!info.no_way_in);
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
        let b = g.blocked_on(&through, &fresh).unwrap();
        assert_eq!(b.id, 10001560);
        assert_eq!(b.says, "Opens from the other side");
        // Walked from the side it opens from: nothing closed.
        let back = g
            .find([80.0, 0.0, 0.0], true, [0.0, 0.0], Some(0.0))
            .unwrap();
        assert!(g.blocked_on(&back, &fresh).is_none());
        // Open: nothing closed.
        assert!(
            g.blocked_on(&through, &WorldState::read([10000560], []))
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
            every: false,
            unless: Vec::new(),
            during: Vec::new(),
            id: 1,
            kind,
            flags: vec![118],
            item: None,
            at: [100.0, 0.0, 0.0],
            front: None,
            lever: None,
            boss: None,
            area: None,
            also: Vec::new(),
            text: String::new(),
            source: "test".into(),
            hand: false,
            free: false,
            lift: None,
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
