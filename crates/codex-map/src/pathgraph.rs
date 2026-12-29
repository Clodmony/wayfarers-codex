//! Builds the walking-path graphs (`codex_core::paths`) from the game's
//! navmeshes ([`crate::navmesh`]), on first start, after the maps.
//!
//! Per map (the overworld, the underground, the Realm of Shadow):
//!
//! - **Blocks.** The grid blocks (`m60_XX_ZZ_00`, `m61_…`) lie at
//!   `XX·256, ZZ·256`; the legacy dungeons and the underground (`m10` to
//!   `m28`, `m34`, `m39`) are placed with the game's
//!   `WorldMapLegacyConvParam` rows, the same conversion the live position
//!   uses (`codex_core::coords::WorldMapper`), so a path and the player's
//!   dot agree. Caves, catacombs and other small dungeons have no map and
//!   no graph. The `_10` grid variants (blocks the game swaps in after
//!   events) are left out: the tracker places no position in them either.
//! - **Nodes.** Each face goes into a cell of [`CELL_M`] metres by its
//!   centre; faces of one cell joined by their edges become one node, at
//!   the face nearest the group's middle (so on the ground).
//! - **Edges.** Where faces of two nodes touch; along user edges (in their
//!   allowed direction only); and across seams: two border edges of
//!   different meshes that lie on each other (block borders, the pieces of
//!   a legacy dungeon, a legacy dungeon and the land around it).
//! - **Passages.** Where the map layouts (MSB, read by `codex_items`)
//!   place a fog gate, a seal, a door, a ladder or a lift the game's events
//!   act on (an asset with an entity id), the graph's pieces around it are
//!   joined ([`Passage`], [`MapGraphBuilder::add_passages`]): the navmesh
//!   leaves those places open or cut, as the gate may be closed.
//!
//! - **Connections.** The ways between the maps that no navmesh holds
//!   (the wells' lifts down to the underground, sending gates, coffins)
//!   are not edges of a graph: they are read with the passages
//!   ([`Layouts`]) and written beside the graphs (`links.json`); the path
//!   search joins the graphs at them (`codex_core::paths::World`).
//!
//! The graphs go into `paths/<map>.bin` in the data folder with a
//! manifest (`paths/paths.json`) naming the game files and conversion
//! rows they were built from, so they are rebuilt only after a game
//! update.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use codex_core::coords::{
    BlockId, DUNGEON_AREAS, Layer, LegacyConv, MAP_ORIGIN_TILE, MapName, TILE_SIZE, WorldMapper,
};
use codex_core::fall::{self, Fall};
use codex_core::kept::Unread;
use codex_core::navigate::{CLIMBS_FILE, FALLS_FILE, LEAPS_FILE, LINKS_FILE};
use codex_core::paths::{Graph, GraphBuilder, Link, SPRINGS_FILE, Spring};
use codex_core::ways::{Gate, GateKind, GateTable};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::archive::{Archive, Entry, find_pem_keys, path_hash};
use crate::game::decompress_dcx;
use crate::navmesh::{NavMesh, USER_EDGE_BLOCKED, read_binder};
use crate::{Decompress, Result};

/// Bumped when the graph changes meaning, to force a rebuild.
pub const PATHS_FORMAT: u32 = 1;
/// What is built from the navmeshes (blocks placed, cells, seams): a new
/// one rebuilds the graphs even when the file format is the same.
/// (Stage 23a took 10: stages 23b and 23c, built beside it, both took 7,
/// and a test slot's graphs built by one would be read by the other.
/// Stage 23b: 11. Stage 23c, merged last: 12. Stage 39, the
/// spiritsprings from the layouts: 13. Stage 42's review: the imp
/// statues' seals and the tunnels' lifts: 14. Stage 47: the ladders the
/// scripts register, the dungeons' hand-made ways: 15. Stage 50: ladders
/// and the dungeons' steps between ground a one-way drop joins, and more
/// hand-made ways: 16. Stage 50b: the shared lift and ladder events on
/// every map, the gaps of every block a conversion row places: 17.
/// Stage 50c: a tile's quarter meshes, Castle Sol's: 18. Stage 50d: long
/// drops onto ground nothing else leads to: 19. Stage 50e: the gap rules
/// in the open world's castles: 20. Stage 57: the world state's gates
/// and the Ashen Capital: 21. Stage 61: no deadly drops, the hurting ones
/// in `falls.json`, the ladders and lifts in `climbs.json`: 22. Stage
/// 57b: the bosses' fog walls, the flooded ground, the connections'
/// gates: 23.)
// Directed interactions, paired collision surveys and overlapping well stops.
// Stage 67: the small dungeons' lifts and what switches a lift on: 29.
// Stage 71: bind gate crossings to the floor at the threshold: 31. The
// jumps and ladders of the Academy of Raya Lucaria, by hand: 32. The
// links up a ledge only enemies leap and the drops found shut, at a cost,
// in `leaps.json`: 33.
// Stage 72: ways between floors found in the stock collision: 34.
// Field ledges, walls, shortcut doors and lift shafts: 35.
// The ladders, doors and fog walls of the 512 m and 1 km blocks, which
// stood 128 m too far east and north: 36.
pub const PATHS_PLAN: u32 = 36;
pub use codex_core::fall::FallWay;

/// A ladder or lift the graph climbs (stage 61): the guide names it on a
/// path that takes it, in place of a sheer line up or down.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClimbWay {
    /// The nodes it joins (bottom, top; it is taken both ways).
    pub from: u32,
    pub to: u32,
    pub kind: codex_core::paths::NoteKind,
    /// The passage: map pixel x, y and height.
    pub at: [f32; 3],
}

/// The highest ledge a user edge leads up for a player on foot, in metres.
/// The navmesh links higher ones for enemies that leap. (The game's jump
/// was measured at about 1.15 m; the rest is what a step up onto the
/// ledge and the mesh's own error give.)
pub const MAX_CLIMB_M: f32 = 1.5;

/// Allow for a mounted double jump on open land. This is a generous
/// estimate, not a measured limit. Castles use the on-foot limit.
const MOUNTED_CLIMB_M: f32 = 5.5;

/// Edge of a node's cell in metres.
pub const CELL_M: f32 = 8.0;
/// The graphs' folder in the data folder.
pub const PATHS_DIR: &str = "paths";
const MANIFEST: &str = "paths.json";

/// How close two border edges must lie to be one seam (metres).
const SEAM_TOLERANCE: f32 = 0.3;
const SEAM_HEIGHT: f32 = 1.0;
const SEAM_CELL: f32 = 4.0;
/// Cuts: one mesh's border edges within this of each other's line and
/// height (metres).
const CUT_TOLERANCE: f32 = 0.05;
const CUT_HEIGHT: f32 = 0.5;
/// A grid block's border edges lie on its edge, ±128 m from its centre.
const BORDER: f32 = TILE_SIZE / 2.0;
const BORDER_TOLERANCE: f32 = 0.25;

/// The archive files of a block's navmeshes.
pub fn navmesh_path(area: u8, x: u8, z: u8, index: u8) -> String {
    let name = format!("m{area:02}_{x:02}_{z:02}_{index:02}");
    format!("/map/m{area:02}/{name}/{name}.nvmhktbnd.dcx")
}

/// A pixel of the map image and the height, for a global position.
pub fn to_point(g: [f32; 3]) -> [f32; 3] {
    let (ox, oz) = (MAP_ORIGIN_TILE.0 as f32, MAP_ORIGIN_TILE.1 as f32);
    [
        g[0] - (ox * TILE_SIZE - TILE_SIZE / 2.0),
        (oz * TILE_SIZE + TILE_SIZE / 2.0) - g[2],
        g[1],
    ]
}

/// The global position of a map pixel and height ([`to_point`]'s
/// inverse).
pub fn from_point(p: &[f32; 3]) -> [f32; 3] {
    let (ox, oz) = (MAP_ORIGIN_TILE.0 as f32, MAP_ORIGIN_TILE.1 as f32);
    [
        p[0] + (ox * TILE_SIZE - TILE_SIZE / 2.0),
        p[2],
        (oz * TILE_SIZE + TILE_SIZE / 2.0) - p[1],
    ]
}

/// A border edge of a mesh, in global metres.
#[derive(Clone, Copy, Debug)]
struct Seg {
    a: [f32; 3],
    b: [f32; 3],
    node: u32,
    owner: u32,
}

/// Whether two border edges lie on each other: parallel, within
/// [`SEAM_TOLERANCE`] of each other's line, overlapping, at the same
/// height.
fn seam(p: &Seg, q: &Seg) -> bool {
    lie_on_each_other(p, q, SEAM_TOLERANCE, SEAM_HEIGHT)
}

/// Whether two border edges of one mesh lie on each other: a cut the game
/// left in the mesh (a door, a gate, a barricade). Stricter than a seam:
/// the two sides of a thin wall are not one.
fn cut(p: &Seg, q: &Seg) -> bool {
    lie_on_each_other(p, q, CUT_TOLERANCE, CUT_HEIGHT)
}

fn lie_on_each_other(p: &Seg, q: &Seg, tolerance: f32, height: f32) -> bool {
    let (dx, dz) = (p.b[0] - p.a[0], p.b[2] - p.a[2]);
    let len = (dx * dx + dz * dz).sqrt();
    let (qx, qz) = (q.b[0] - q.a[0], q.b[2] - q.a[2]);
    let qlen = (qx * qx + qz * qz).sqrt();
    if len < 0.05 || qlen < 0.05 {
        return false;
    }
    let (ux, uz) = (dx / len, dz / len);
    let along = |v: &[f32; 3]| (v[0] - p.a[0]) * ux + (v[2] - p.a[2]) * uz;
    let across = |v: &[f32; 3]| ((v[0] - p.a[0]) * uz - (v[2] - p.a[2]) * ux).abs();
    if across(&q.a) > tolerance || across(&q.b) > tolerance {
        return false;
    }
    let (t0, t1) = (along(&q.a), along(&q.b));
    let lo = t0.min(t1).max(0.0);
    let hi = t0.max(t1).min(len);
    if hi - lo < (0.5 * len.min(qlen)).min(0.3) {
        return false;
    }
    let tm = (lo + hi) / 2.0;
    let yp = p.a[1] + (p.b[1] - p.a[1]) * tm / len;
    let s = ((tm - t0) / (t1 - t0)).clamp(0.0, 1.0);
    let yq = q.a[1] + (q.b[1] - q.a[1]) * s;
    (yp - yq).abs() < height
}

/// Border edges by cell, to find seams.
#[derive(Default)]
struct SeamIndex {
    cells: HashMap<(i32, i32), Vec<u32>>,
    segs: Vec<Seg>,
}

impl SeamIndex {
    fn cells_of(s: &Seg) -> impl Iterator<Item = (i32, i32)> {
        let r = SEAM_TOLERANCE;
        let c = |v: f32| (v / SEAM_CELL).floor() as i32;
        let (x0, x1) = (c(s.a[0].min(s.b[0]) - r), c(s.a[0].max(s.b[0]) + r));
        let (z0, z1) = (c(s.a[2].min(s.b[2]) - r), c(s.a[2].max(s.b[2]) + r));
        (x0..=x1).flat_map(move |x| (z0..=z1).map(move |z| (x, z)))
    }

    fn insert(&mut self, s: Seg) {
        let i = self.segs.len() as u32;
        for c in Self::cells_of(&s) {
            self.cells.entry(c).or_default().push(i);
        }
        self.segs.push(s);
    }

    /// The nodes of other owners' edges lying on `s`.
    fn matches(&self, s: &Seg, out: &mut Vec<u32>) {
        self.matches_by(s, seam, out)
    }

    fn matches_by(&self, s: &Seg, test: fn(&Seg, &Seg) -> bool, out: &mut Vec<u32>) {
        for c in Self::cells_of(s) {
            let Some(list) = self.cells.get(&c) else {
                continue;
            };
            for &i in list {
                let t = &self.segs[i as usize];
                if t.owner != s.owner && test(s, t) && !out.contains(&t.node) {
                    out.push(t.node);
                }
            }
        }
    }
}

/// How far apart two faces' heights may be to be the same ground where
/// they cover each other (metres), and the index's cell.
const OVERLAP_HEIGHT: f32 = 0.75;
const OVERLAP_CELL: f32 = 2.0;
/// Coarse tiles telling where the overlap index has anything.
const OVERLAP_TILE: f32 = 64.0;

/// A legacy face's centre, for finding faces of other meshes lying on it.
#[derive(Clone, Copy)]
struct FacePoint {
    at: [f32; 3],
    node: u32,
    /// Block and mesh: points of the same mesh are never matched.
    owner: u32,
}

/// The legacy blocks' face centres by cell: where a face of another mesh
/// covers one at the same height, both are the same ground. Legacy
/// dungeons lie over the land (Raya Lucaria's base, the land's own copy of
/// it) instead of meeting it at a border, so seams alone miss them.
#[derive(Default)]
struct OverlapIndex {
    cells: HashMap<(i32, i32), Vec<FacePoint>>,
    tiles: std::collections::HashSet<(i32, i32)>,
}

impl OverlapIndex {
    fn insert(&mut self, p: FacePoint) {
        let c = |v: f32, s: f32| (v / s).floor() as i32;
        self.cells
            .entry((c(p.at[0], OVERLAP_CELL), c(p.at[2], OVERLAP_CELL)))
            .or_default()
            .push(p);
        self.tiles
            .insert((c(p.at[0], OVERLAP_TILE), c(p.at[2], OVERLAP_TILE)));
    }

    /// The nodes of other meshes' face centres that the polygon `poly`
    /// (a face, global metres) covers at its own height.
    fn covered(&self, poly: &[[f32; 3]], owner: u32, out: &mut Vec<u32>) {
        if self.cells.is_empty() || poly.len() < 3 {
            return;
        }
        let (mut x0, mut x1, mut z0, mut z1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for v in poly {
            x0 = x0.min(v[0]);
            x1 = x1.max(v[0]);
            z0 = z0.min(v[2]);
            z1 = z1.max(v[2]);
        }
        let c = |v: f32, s: f32| (v / s).floor() as i32;
        let any_tile = (c(x0, OVERLAP_TILE)..=c(x1, OVERLAP_TILE)).any(|x| {
            (c(z0, OVERLAP_TILE)..=c(z1, OVERLAP_TILE)).any(|z| self.tiles.contains(&(x, z)))
        });
        if !any_tile {
            return;
        }
        for x in c(x0, OVERLAP_CELL)..=c(x1, OVERLAP_CELL) {
            for z in c(z0, OVERLAP_CELL)..=c(z1, OVERLAP_CELL) {
                let Some(list) = self.cells.get(&(x, z)) else {
                    continue;
                };
                for p in list {
                    if p.owner != owner
                        && height_at(poly, p.at[0], p.at[2])
                            .is_some_and(|h| (h - p.at[1]).abs() <= OVERLAP_HEIGHT)
                        && !out.contains(&p.node)
                    {
                        out.push(p.node);
                    }
                }
            }
        }
    }
}

/// The height of a convex polygon (seen from above) at `(x, z)`, if the
/// point lies in it: by the triangle of its fan holding the point.
fn height_at(poly: &[[f32; 3]], x: f32, z: f32) -> Option<f32> {
    let a = poly[0];
    for w in poly[1..].windows(2) {
        let (b, c) = (w[0], w[1]);
        let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
        if det.abs() < 1e-9 {
            continue;
        }
        let l1 = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / det;
        let l2 = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / det;
        let l3 = 1.0 - l1 - l2;
        const E: f32 = -1e-4;
        if l1 >= E && l2 >= E && l3 >= E {
            return Some(l1 * a[1] + l2 * b[1] + l3 * c[1]);
        }
    }
    None
}

/// Counts for the manifest and the log.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapStats {
    pub blocks: usize,
    pub meshes: usize,
    pub faces: usize,
    pub nodes: usize,
    pub edges: usize,
    /// Links across seams (block borders, dungeon pieces).
    pub seams: usize,
    /// Links where faces of two meshes cover each other.
    #[serde(default)]
    pub overlaps: usize,
    /// Cuts: places where one mesh's faces meet with no link (doors,
    /// gates, barricades), as node pairs; joined only when asked.
    #[serde(default)]
    pub cuts: usize,
    /// Passages (fog gates, seals, doors, ladders, lifts) that joined
    /// something, by kind.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub passages: BTreeMap<String, usize>,
    /// Ways listed by hand that found ground at both ends.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub joins: usize,
    /// Ways listed by hand whose end found its node far from where the
    /// list places it (more than [`JOIN_OFF_M`]), or none, or both ends
    /// the same node: their ends need placing again (stage 50d).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joins_off: Vec<String>,
    /// Of those, the ways that join nothing: both ends the same node, or
    /// an end with no node (stage 50e; the census fails on any).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joins_dead: Vec<String>,
    /// Gaps of the small dungeons' meshes joined: steps and doorways
    /// (both ways), and drops (one way down).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub steps: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub drops: usize,
    /// Ways down weighed by their fall (stage 61): those that hurt (kept,
    /// at a cost) and those that kill (left out), in `falls.json`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub falls_hurt: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub falls_cut: usize,
    /// Ways down listed by hand deeper than a fall that hurts, which say
    /// how they are gone down (`Join::via`: ledge by ledge, or a fall the
    /// game's scripts land): kept, in `falls.json` as `staged`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub falls_staged: usize,
    /// Links that only lead up a ledge the player cannot climb
    /// ([`MAX_CLIMB_M`]): kept at a cost, in `leaps.json`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub leaps: usize,
    /// The game's navmesh links walked both ways that span a deadly
    /// height (kept: a way the game's own AI climbs, not a fall).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub deep_two_way: usize,
    /// Gates of the world state placed (stage 57), the edges through
    /// them, and the gates that found no edge.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gates: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gate_edges: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gates_unplaced: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unplaced_actions: Vec<String>,
    /// Size of the graph file.
    pub bytes: usize,
    /// The nodes of each legacy block (first, one past the last), by
    /// block name: for looking into how the dungeons join the land.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub legacy: BTreeMap<String, [u32; 2]>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Where a block's frame lies.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub block: BlockId,
    /// The block frame's origin in global metres.
    pub offset: [f32; 3],
    /// A grid block (borders at ±128 m).
    pub grid: bool,
}

/// What a passage is, by the model the map layout places there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassageKind {
    /// A fog gate or mist wall (gone once its boss is beaten or always
    /// passable).
    Fog,
    /// A seal that a key or an item opens (Raya Lucaria's), an illusory
    /// wall.
    Seal,
    /// An imp statue's seal: a Stonesword Key opens it.
    Imp,
    /// A door or gate.
    Door,
    /// A ladder: joins what lies above and below it.
    Ladder,
    /// A lift: joins the floors of its shaft.
    Lift,
    /// A ladder the scripts name whose model gives no shaft (stage 50b:
    /// the base game's, in castles): its asset may stand at its top or
    /// its foot, so it joins up and down, but only as far as a ladder
    /// reaches. (As a lift, Raya Lucaria's by the Church of the Cuckoo
    /// joined ground 118 m under the church.)
    ScriptLadder,
}

impl PassageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PassageKind::Fog => "fog",
            PassageKind::Seal => "seal",
            PassageKind::Imp => "imp",
            PassageKind::Door => "door",
            PassageKind::Ladder => "ladder",
            // Drawn on the plans as before (as a lift's shaft).
            PassageKind::Lift | PassageKind::ScriptLadder => "lift",
        }
    }

    /// Joins up and down a shaft, not across a doorway.
    fn vertical(self) -> bool {
        matches!(
            self,
            PassageKind::Ladder | PassageKind::Lift | PassageKind::ScriptLadder
        )
    }
}

/// A passage the map layouts place: its map and its position in global
/// metres (x east, y up, z north).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passage {
    pub entity: u32,
    pub activation_flag: Option<u32>,
    pub map: MapName,
    pub kind: PassageKind,
    pub at: [f32; 3],
    /// Nothing ever closes it (stage 67).
    pub free: bool,
    /// What a hand table knows of it, where the readers find nothing.
    pub hand: Option<&'static HandState>,
}

/// The state of a passage, read from the scripts by hand (stage 67).
#[derive(Debug, PartialEq)]
pub struct HandState {
    pub entity: u32,
    pub kind: GateKind,
    /// Open once it is on.
    pub flag: u32,
    /// The line for the player.
    pub text: &'static str,
    /// Where it was read.
    pub source: &'static str,
}

/// A way on foot inside one map that the navmeshes leave open, listed by
/// hand (`codex_items::links::STEPS`): stairs behind a door, a seam of a
/// few metres between two meshes, a ledge to step off. Its ends are map
/// pixels and heights; the graph's nodes nearest them are joined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Join {
    pub map: MapName,
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// Walked both ways; else only from `from` to `to` (a drop).
    pub two_way: bool,
    /// What the dungeon plans draw it as (`stairs`, `drop`, `lift`,
    /// `ladder`, `warp`); empty: stairs both ways, else a drop. A way
    /// down or across that needs a word of its own (`via`) is one of
    /// [`codex_core::fall::JUMP`], [`codex_core::fall::LEDGE`] (checked)
    /// and [`codex_core::fall::GAP`] (not checked), drawn as a drop.
    pub kind: &'static str,
    /// What the player uses there, for the plans (a lowered pipe, a
    /// raising statue); empty for a plain way on foot.
    pub via: &'static str,
}

impl Join {
    /// A plain way on foot: stairs both ways, else a drop.
    pub const fn plain(map: MapName, from: [f32; 3], to: [f32; 3], two_way: bool) -> Join {
        Join {
            map,
            from,
            to,
            two_way,
            kind: "",
            via: "",
        }
    }
}

/// How far from a join's end its node may be (metres, horizontal and in
/// height).
const JOIN_SNAP_M: f32 = 12.0;
const JOIN_SNAP_HEIGHT_M: f32 = 4.0;
/// A way listed by hand whose end lands farther than this from its node
/// is reported ([`MapStats::joins_off`]).
pub const JOIN_OFF_M: f32 = 2.5;
/// With faces noted ([`MapGraphBuilder::passages_by_face`]): how far from
/// an end of a way listed by hand a face may lie.
const JOIN_FACE_M: f32 = 3.0;
const JOIN_FACE_HEIGHT_M: f32 = 2.0;

/// How far from a doorway's passage (fog gate, seal, door) the pieces are
/// joined, horizontally (metres).
const PASSAGE_R: f32 = 6.0;
/// The height window around a doorway's passage (its model stands on the
/// floor).
const PASSAGE_BELOW: f32 = 2.0;
const PASSAGE_ABOVE: f32 = 2.5;
/// How far from a ladder's or lift's foot the floors it joins lie,
/// horizontally (metres).
const SHAFT_R: f32 = 4.0;
/// How far a ladder reaches up, and a lift up or down (metres).
const LADDER_UP: f32 = 40.0;
const LIFT_RANGE: f32 = 150.0;
/// Pieces of the graph smaller than this are left out of passages
/// (furniture tops, ledges).
const PASSAGE_MIN_PIECE: u32 = 20;

/// The cell the passages are kept by, to find those near a face: wider
/// than any passage reaches across.
const PASSAGE_CELL: f32 = 8.0;

fn passage_cell(x: f32, y: f32) -> (i32, i32) {
    (
        (x / PASSAGE_CELL).floor() as i32,
        (y / PASSAGE_CELL).floor() as i32,
    )
}

/// How far a passage reaches: across, below and above its position.
fn reach_of(kind: PassageKind) -> (f32, f32, f32) {
    match kind {
        PassageKind::Ladder => (SHAFT_R, PASSAGE_BELOW, LADDER_UP),
        PassageKind::Lift => (SHAFT_R, LIFT_RANGE, LIFT_RANGE),
        PassageKind::ScriptLadder => (SHAFT_R, LADDER_UP, LADDER_UP),
        _ => (PASSAGE_R, PASSAGE_BELOW, PASSAGE_ABOVE),
    }
}

/// What a passage joined (for looking into them).
#[derive(Clone, Debug, Serialize)]
pub struct PassageLinks {
    pub kind: PassageKind,
    /// Map pixel and height.
    pub at: [f32; 3],
    /// Cuts joined.
    pub cuts: usize,
    /// Links between pieces of the graph.
    pub links: usize,
}

/// One map's graph while it is built.
pub struct MapGraphBuilder {
    pub map: MapName,
    cell: f32,
    g: GraphBuilder,
    seams: SeamIndex,
    seam_links: usize,
    overlap: OverlapIndex,
    overlap_links: usize,
    /// Join the cuts (for looking into what they would open).
    join_cuts: bool,
    cuts: Vec<Cut>,
    passages: Vec<Passage>,
    /// Join at a passage the pieces with a face within its reach, not
    /// only those whose node is ([`Self::passages_by_face`]).
    by_face: bool,
    /// Per passage, the faces within its reach: (node, how far, height).
    passage_faces: Vec<Vec<(u32, f32, f32)>>,
    /// The passages by cell of [`PASSAGE_CELL`] metres (map pixels).
    passage_cells: HashMap<(i32, i32), Vec<u32>>,
    /// With `by_face`: per end of a way listed by hand (two per way, in
    /// their order) the node of the face nearest to it, and the cells
    /// the ends are looked up by.
    join_faces: Vec<Option<(f32, u32)>>,
    join_cells: HashMap<(i32, i32), Vec<u32>>,
    passage_links: Vec<PassageLinks>,
    joins: Vec<Join>,
    joins_placed: usize,
    /// The world state's gates on this map (stage 57), by cell of
    /// [`GATE_CELL`] metres (map pixels), and the face pairs found going
    /// through one (node pairs: gate) or beside one.
    gates: Vec<GateSpec>,
    gate_cells: HashMap<(i32, i32), Vec<u16>>,
    gate_crossing: HashMap<(u32, u32), u16>,
    gate_free: std::collections::HashSet<(u32, u32)>,
    /// The open land's areas whose meshes get the dungeons' gap rules.
    areas: Vec<OpenArea>,
    /// The small dungeons' border edges and the gaps at them.
    gaps: crate::inside::Gaps,
    /// Every face's node and middle, and every border edge's node and
    /// ends (map pixels and height), when asked for
    /// ([`Self::keep_faces`]): for looking into gaps.
    keep_faces: bool,
    regions: crate::regions::Index,
    faces: Vec<(u32, [f32; 3])>,
    borders: Vec<(u32, [f32; 3], [f32; 3])>,
    blocks: u32,
    stats: MapStats,
    /// The ways down that hurt or kill (stage 61).
    falls: Vec<FallWay>,
    /// The ladders and lifts joined (stage 61).
    climbs: Vec<ClimbWay>,
    /// The links up a ledge only enemies leap (`leaps.json`).
    leaps: Vec<(u32, u32)>,
    /// Grid climbs whose actual takeoff lies in a fort or castle.
    castle_climbs: HashSet<(u32, u32)>,
    /// Discontinuous navmesh links and inferred steps, never normal
    /// walkable face adjacency. Survey them alongside the drops.
    field_links: Vec<(u32, u32)>,
    lift_shafts: Vec<[[f32; 3]; 2]>,
    transitions: Vec<(u32, u32, Gate, bool)>,
    lift_gates: HashMap<u32, Gate>,
}

/// A cut in a mesh: the nodes on its two sides, and where it is (map
/// pixel and height), with its length.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Cut {
    pub a: u32,
    pub b: u32,
    pub at: [f32; 3],
    pub length_m: f32,
}

fn find(p: &mut [u32], mut a: u32) -> u32 {
    while p[a as usize] != a {
        p[a as usize] = p[p[a as usize] as usize];
        a = p[a as usize];
    }
    a
}

impl MapGraphBuilder {
    pub fn new(map: MapName, cell: f32) -> Self {
        Self {
            map,
            cell,
            g: GraphBuilder::default(),
            seams: SeamIndex::default(),
            seam_links: 0,
            overlap: OverlapIndex::default(),
            overlap_links: 0,
            join_cuts: false,
            cuts: Vec::new(),
            passages: Vec::new(),
            by_face: false,
            passage_faces: Vec::new(),
            passage_cells: HashMap::new(),
            join_faces: Vec::new(),
            join_cells: HashMap::new(),
            passage_links: Vec::new(),
            joins: Vec::new(),
            joins_placed: 0,
            gates: Vec::new(),
            gate_cells: HashMap::new(),
            gate_crossing: HashMap::new(),
            gate_free: std::collections::HashSet::new(),
            areas: Vec::new(),
            gaps: crate::inside::Gaps::default(),
            keep_faces: false,
            regions: Default::default(),
            faces: Vec::new(),
            borders: Vec::new(),
            blocks: 0,
            stats: MapStats::default(),
            falls: Vec::new(),
            climbs: Vec::new(),
            leaps: Vec::new(),
            castle_climbs: HashSet::new(),
            field_links: Vec::new(),
            lift_shafts: Vec::new(),
            transitions: vec![],
            lift_gates: HashMap::new(),
        }
    }

    /// The ways down weighed so far (after [`Self::finish`]: all).
    pub fn falls(&self) -> &[FallWay] {
        &self.falls
    }

    /// The links up a ledge only enemies leap.
    pub fn leaps(&self) -> &[(u32, u32)] {
        &self.leaps
    }

    /// The ladders and lifts joined (after [`Self::join_passages`]).
    pub fn climbs(&self) -> &[ClimbWay] {
        &self.climbs
    }

    /// Joins the cuts too (doors, gates, barricades: some never open, so
    /// only for looking into what they would join).
    pub fn join_cuts(&mut self, yes: bool) {
        self.join_cuts = yes;
    }

    /// Keeps every face's node and middle and every border edge (much
    /// memory: only for looking into gaps, never in the game).
    pub fn keep_faces(&mut self, yes: bool) {
        self.keep_faces = yes;
    }

    /// The faces kept (node, map pixel and height) and the border edges
    /// (node, both ends), as little-endian numbers: 16 and 28 bytes each.
    pub fn faces_bytes(&self) -> (Vec<u8>, Vec<u8>) {
        let mut f = Vec::with_capacity(self.faces.len() * 16);
        for (n, at) in &self.faces {
            f.extend_from_slice(&n.to_le_bytes());
            at.iter()
                .for_each(|v| f.extend_from_slice(&v.to_le_bytes()));
        }
        let mut b = Vec::with_capacity(self.borders.len() * 28);
        for (n, p, q) in &self.borders {
            b.extend_from_slice(&n.to_le_bytes());
            p.iter()
                .chain(q)
                .for_each(|v| b.extend_from_slice(&v.to_le_bytes()));
        }
        (f, b)
    }

    /// The cuts found so far.
    pub fn cuts(&self) -> &[Cut] {
        &self.cuts
    }

    /// The world state's gates (stage 57; those of other maps are left
    /// out). Before the blocks are added: a cell's faces are not made one
    /// node across a door.
    pub fn add_gates(&mut self, all: &[GateSpec]) {
        self.gates = all.iter().filter(|g| g.map == self.map).cloned().collect();
        self.gate_cells.clear();
        for (i, g) in self.gates.iter().enumerate() {
            if g.block.is_some() || g.zone.is_some() {
                continue;
            }
            let r = g.half_width + GATE_SIDE_M + self.cell;
            let p = to_point(g.centre);
            let (lo, hi) = (gate_cell(p[0] - r, p[1] - r), gate_cell(p[0] + r, p[1] + r));
            for x in lo.0..=hi.0 {
                for y in lo.1..=hi.1 {
                    self.gate_cells.entry((x, y)).or_default().push(i as u16);
                }
            }
        }
    }

    /// The gate the straight way between two map points goes through, if
    /// any; `Err(())` when it passes near a gate without going through.
    /// `Ok(None)` when no gate is near.
    fn gate_between(&self, p: &[f32; 3], q: &[f32; 3]) -> std::result::Result<Option<u16>, ()> {
        if self.gate_cells.is_empty() {
            return Ok(None);
        }
        let mut near = false;
        for at in [p, q] {
            if let Some(list) = self.gate_cells.get(&gate_cell(at[0], at[1])) {
                near = true;
                for &i in list {
                    if self.gates[i as usize].crosses_map(p, q) {
                        return Ok(Some(i));
                    }
                }
            }
        }
        if near { Err(()) } else { Ok(None) }
    }

    /// The passages to join when the graph is finished (those of other
    /// maps are left out). Before the blocks are added.
    pub fn add_passages(&mut self, all: &[Passage]) {
        // Before the blocks: a small dungeon's wide gaps are only kept
        // at its doorways.
        self.gaps.add_doorways(
            all.iter()
                .filter(|p| p.map == self.map && !p.kind.vertical())
                .map(|p| p.at),
        );
        for p in all.iter().filter(|p| p.map == self.map) {
            let at = to_point(p.at);
            let c = passage_cell(at[0], at[1]);
            let i = self.passages.len() as u32;
            for x in c.0 - 1..=c.0 + 1 {
                for y in c.1 - 1..=c.1 + 1 {
                    self.passage_cells.entry((x, y)).or_default().push(i);
                }
            }
            self.passages.push(*p);
            self.passage_faces.push(Vec::new());
        }
    }

    /// Joins at a passage every piece with a face within its reach. A
    /// node stands for the faces of its 8 m cell, so in a wide hall the
    /// node of the ground right at a gate can lie farther from the gate
    /// than the passage reaches; with this the faces themselves are
    /// looked at (the passages must be added before the blocks).
    pub fn passages_by_face(&mut self, yes: bool) {
        self.by_face = yes;
    }

    /// Notes the faces of a block that lie within reach of a passage.
    fn note_passage_faces(&mut self, centre: &[[f32; 3]], node: &[u32], small: bool) {
        // A small dungeon's rooms are tight: a node there stands for
        // ground that can lie past a ladder's reach too (its passages'
        // faces are noted; the ways listed by hand keep their nodes).
        if !(self.by_face || small) || (self.passages.is_empty() && self.joins.is_empty()) {
            return;
        }
        for (f, c) in centre.iter().enumerate() {
            let at = to_point(*c);
            let cell = passage_cell(at[0], at[1]);
            // The ways listed by hand keep their nodes outside the Realm
            // of Shadow (their ends were placed by them).
            let joins = if self.by_face {
                self.join_cells.get(&cell)
            } else {
                None
            };
            for &e in joins.into_iter().flatten() {
                let j = &self.joins[e as usize / 2];
                let q = if e % 2 == 0 { j.from } else { j.to };
                let d = (q[0] - at[0]).hypot(q[1] - at[1]);
                let dh = (at[2] - q[2]).abs();
                let k = d + 3.0 * dh;
                let best = &mut self.join_faces[e as usize];
                if d <= JOIN_FACE_M && dh <= JOIN_FACE_HEIGHT_M && best.is_none_or(|b| k < b.0) {
                    *best = Some((k, node[f]));
                }
            }
            let Some(list) = self.passage_cells.get(&cell) else {
                continue;
            };
            for &i in list {
                let p = &self.passages[i as usize];
                let q = to_point(p.at);
                let (r, below, above) = reach_of(p.kind);
                let d = (q[0] - at[0]).hypot(q[1] - at[1]);
                let dh = at[2] - q[2];
                if d < r && dh > -below && dh < above {
                    self.passage_faces[i as usize].push((node[f], d, at[2]));
                }
            }
        }
    }

    /// The open land's areas whose meshes get the dungeons' gap rules
    /// (those of other maps are left out). Give them before the blocks.
    pub fn add_open_areas(&mut self, all: &[OpenArea]) {
        self.areas
            .extend(all.iter().filter(|a| a.map == self.map).copied());
    }

    /// Whether a point (global metres) lies in one of the open areas.
    fn in_open_area(&self, g: &[f32; 3]) -> bool {
        !self.areas.is_empty() && self.in_open_area_at(&to_point(*g))
    }

    /// Whether a point (map pixel x, y and height) lies in one of the open
    /// areas.
    fn in_open_area_at(&self, p: &[f32; 3]) -> bool {
        self.areas.iter().any(|area| area.contains(p))
    }

    /// The ways listed by hand to join when the graph is finished (those
    /// of other maps are left out).
    pub fn add_joins(&mut self, all: &[Join]) {
        for j in all.iter().filter(|j| j.map == self.map) {
            for q in [j.from, j.to] {
                let c = passage_cell(q[0], q[1]);
                let e = self.join_faces.len() as u32;
                for x in c.0 - 1..=c.0 + 1 {
                    for y in c.1 - 1..=c.1 + 1 {
                        self.join_cells.entry((x, y)).or_default().push(e);
                    }
                }
                self.join_faces.push(None);
            }
            self.joins.push(*j);
        }
    }

    /// Joins the nodes nearest the ends of the ways listed by hand; one
    /// without ground at both ends is left out.
    fn join_by_hand(&mut self) {
        let joins = std::mem::take(&mut self.joins);
        if joins.is_empty() {
            return;
        }
        let pos = self.g.positions();
        let near = |at: &[f32; 3]| -> Option<u32> {
            let mut best: Option<(f32, u32)> = None;
            for (i, q) in pos.iter().enumerate() {
                let d = (q[0] - at[0]).hypot(q[1] - at[1]);
                let dh = (q[2] - at[2]).abs();
                if d <= JOIN_SNAP_M && dh <= JOIN_SNAP_HEIGHT_M {
                    let k = d + 3.0 * dh;
                    if best.is_none_or(|b| k < b.0) {
                        best = Some((k, i as u32));
                    }
                }
            }
            best.map(|b| b.1)
        };
        // With `by_face` an end is where a face lies, which need not be
        // the nearest node: the node of that face, else the nearest.
        let faces = std::mem::take(&mut self.join_faces);
        self.join_cells.clear();
        let face = |e: usize| faces.get(e).copied().flatten().map(|f| f.1);
        let mut off = Vec::new();
        let mut dead = Vec::new();
        let found: Vec<(u32, u32, bool, usize)> = joins
            .iter()
            .enumerate()
            .filter_map(|(i, j)| {
                // An end on a noted face is where the list places it;
                // one snapped to the nearest node may be far from it.
                let (fa, fb) = (face(2 * i), face(2 * i + 1));
                let a = fa.or_else(|| near(&j.from));
                let b = fb.or_else(|| near(&j.to));
                let far = |on_face: bool, n: Option<u32>, q: &[f32; 3]| {
                    !on_face
                        && n.is_none_or(|n| {
                            let p = pos[n as usize];
                            (p[0] - q[0]).hypot(p[1] - q[1]) > JOIN_OFF_M
                        })
                };
                if a == b || far(fa.is_some(), a, &j.from) || far(fb.is_some(), b, &j.to) {
                    let at = |n: Option<u32>| match n {
                        Some(n) => {
                            let p = pos[n as usize];
                            format!("{n} ({:.1}, {:.1}, {:.1})", p[0], p[1], p[2])
                        }
                        None => "no node".to_string(),
                    };
                    let line = format!("{:?} -> {:?}: {} -> {}", j.from, j.to, at(a), at(b));
                    if a == b || a.is_none() || b.is_none() {
                        dead.push(line.clone());
                    }
                    off.push(line);
                }
                Some((a?, b?, j.two_way, i))
            })
            .filter(|(a, b, _, _)| a != b)
            .collect();
        self.stats.joins_off = off;
        self.stats.joins_dead = dead;
        for (a, b, two_way, i) in found {
            // A drop listed by hand is weighed like the others (stage 61);
            // lifts, ladders and warps are no falls. One that says how it
            // is gone down (`via`: the hanging pots, the coffins, stairs
            // that collapse onto ground where the game's shared events
            // 90005690/90005691 land the fall) is no single fall: kept,
            // and listed.
            let j = &joins[i];
            let depth = j.from[2] - j.to[2];
            let class = fall::classify(depth);
            let single = matches!(j.kind, fall::JUMP | fall::LEDGE | fall::GAP);
            if !two_way && (single || matches!(j.kind, "" | "drop")) && class != Fall::Safe {
                let block = self.block_of(a);
                if !j.via.is_empty() && !single {
                    self.stats.falls_staged += 1;
                    self.falls.push(FallWay {
                        from: a,
                        to: b,
                        depth_m: depth,
                        at: j.from,
                        kind: "staged".into(),
                        via: j.via.to_owned(),
                        landing: Some(j.to),
                        block,
                        cut: false,
                    });
                } else {
                    let cut = class == Fall::Deadly;
                    self.note_fall(a, b, depth, j.from, "hand", block, cut);
                    if cut {
                        continue;
                    }
                }
            }
            if matches!(j.kind, "ladder" | "lift" | "warp") {
                let kind = match j.kind {
                    "ladder" => GateKind::Ladder,
                    "lift" => GateKind::Lift,
                    _ => GateKind::Scripted,
                };
                let mut gate = Gate::transition(
                    kind,
                    0,
                    j.from,
                    format!("hand join {i} {} {:?}", j.kind, j.from),
                );
                gate.text = j.via.to_string();
                gate.hand = true;
                self.transitions.push((a, b, gate, two_way));
                // Named on a path, and no fall however tall it is.
                if j.kind == "ladder" {
                    let (from, to) = if depth > 0. { (b, a) } else { (a, b) };
                    self.climbs.push(ClimbWay {
                        from,
                        to,
                        kind: codex_core::paths::NoteKind::Ladder,
                        at: j.from,
                    });
                }
            } else if !two_way && class == Fall::Safe {
                self.falls.push(FallWay {
                    from: a,
                    to: b,
                    depth_m: depth,
                    at: j.from,
                    kind: match j.kind {
                        own @ (fall::JUMP | fall::LEDGE | fall::GAP) => own,
                        _ => "hand",
                    }
                    .into(),
                    via: j.via.into(),
                    landing: Some(j.to),
                    block: self.block_of(a),
                    cut: false,
                });
            }
            self.g.add_edge(a, b);
            if two_way {
                self.g.add_edge(b, a);
            }
            self.joins_placed += 1;
        }
    }

    /// What each passage joined (after [`Self::join_passages`]).
    pub fn passage_links(&self) -> &[PassageLinks] {
        &self.passage_links
    }

    /// Joins the pieces of the graph at the passages: at a doorway the
    /// cuts near it and the nearest node of each piece around it, to the
    /// nearest of all; along a shaft the pieces above each other, one to
    /// the next.
    /// Done once: [`Self::finish`] calls it too.
    pub fn join_passages(&mut self) {
        self.join_by_hand();
        let passages = std::mem::take(&mut self.passages);
        let faces = std::mem::take(&mut self.passage_faces);
        self.passage_cells.clear();
        self.join_at(&passages, &faces);
        // The dungeons' gaps last: only between pieces still apart.
        let first = self.g.edges().len();
        let joined = self.gaps.join_with(&mut self.g, |gap| {
            let p = to_point(gap.at);
            !self.lift_shafts.iter().any(|&[a, b]| {
                // The gap midpoint can be on an outer wall, a full
                // navmesh cell beyond the platform's edge.
                p[2] > a[2].min(b[2])
                    && p[2] < a[2].max(b[2])
                    && (p[0] - a[0]).hypot(p[1] - a[1]) < 12.
            })
        });
        self.field_links.extend_from_slice(&self.g.edges()[first..]);
        self.stats.steps += joined.steps + joined.doorways + joined.mouths;
        self.stats.drops += joined.drops + joined.long_drops;
        // The gaps' drops that hurt (stage 61; none of them kills).
        for (a, b, depth, at, long) in std::mem::take(&mut self.gaps.falls) {
            let block = self.block_of(a);
            let kind = if long { "long_drop" } else { "drop" };
            self.note_fall(a, b, depth, to_point(at), kind, block, false);
        }
    }

    fn join_at(&mut self, passages: &[Passage], faces: &[Vec<(u32, f32, f32)>]) {
        if passages.is_empty() {
            return;
        }
        let pos = self.g.positions();
        let n = pos.len();
        let mut parent: Vec<u32> = (0..n as u32).collect();
        // Pieces walked both ways: ground that only a one-way drop joins
        // to the floor below (the jump down beside a ladder) is a piece of
        // its own, so the ladder still leads up to it.
        let mut both: Vec<u32> = (0..n as u32).collect();
        let one_way: std::collections::HashSet<(u32, u32)> =
            self.g.edges().iter().copied().collect();
        for &(a, b) in self.g.edges() {
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            if ra != rb {
                parent[ra.max(rb) as usize] = ra.min(rb);
            }
            if one_way.contains(&(b, a)) {
                let (ra, rb) = (find(&mut both, a), find(&mut both, b));
                if ra != rb {
                    both[ra.max(rb) as usize] = ra.min(rb);
                }
            }
        }
        let whole: Vec<u32> = (0..n as u32).map(|a| find(&mut parent, a)).collect();
        let mut size = vec![0u32; n];
        for &p in &whole {
            size[p as usize] += 1;
        }
        // How big a piece counts (furniture tops left out) by the ground
        // it joins either way; which piece a node is in by the ways both.
        let size: Vec<u32> = (0..n).map(|i| size[whole[i] as usize]).collect();
        let piece: Vec<u32> = (0..n as u32).map(|a| find(&mut both, a)).collect();
        const CELL: f32 = 8.0;
        let cell = |x: f32, y: f32| ((x / CELL).floor() as i32, (y / CELL).floor() as i32);
        let mut nodes: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, p) in pos.iter().enumerate() {
            // A dungeon's rooms are small: all of its pieces count (a
            // legacy dungeon's too, since stage 50b: the ledge at a
            // ladder's top; an open world's castle's since stage 50e:
            // Fog Rift Fort's tower top with the talisman's chest).
            if size[i] >= PASSAGE_MIN_PIECE
                || self.gaps.is_placed(i as u32)
                || self.in_open_area_at(p)
            {
                nodes.entry(cell(p[0], p[1])).or_default().push(i as u32);
            }
        }
        let mut cuts: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, c) in self.cuts.iter().enumerate() {
            cuts.entry(cell(c.at[0], c.at[1])).or_default().push(i);
        }
        let around = |at: &[f32; 3], r: f32| {
            let (cx, cy) = cell(at[0], at[1]);
            let k = (r / CELL).ceil() as i32;
            (cx - k..=cx + k).flat_map(move |x| (cy - k..=cy + k).map(move |y| (x, y)))
        };
        let mut links = Vec::new();
        let mut report = Vec::new();
        let mut climbed = std::collections::HashSet::new();
        for (pi, p) in passages.iter().enumerate() {
            let at = to_point(p.at);
            let first = links.len();
            let mut joined_cuts = 0;
            // The nearest ground of each piece around it: piece to
            // (distance, node, height).
            let mut best: HashMap<u32, (f32, u32, f32)> = HashMap::new();
            let (r, below, above) = reach_of(p.kind);
            for c in around(&at, r) {
                for &i in nodes.get(&c).into_iter().flatten() {
                    let q = pos[i as usize];
                    let d = (q[0] - at[0]).hypot(q[1] - at[1]);
                    let dh = q[2] - at[2];
                    if d < r && dh > -below && dh < above {
                        let e = best
                            .entry(piece[i as usize])
                            .or_insert((f32::INFINITY, i, q[2]));
                        if d < e.0 {
                            *e = (d, i, q[2]);
                        }
                    }
                }
            }
            // The faces noted within its reach (their node may lie
            // farther off).
            for &(i, d, h) in faces.get(pi).into_iter().flatten() {
                if size[i as usize] < PASSAGE_MIN_PIECE
                    && !self.gaps.is_placed(i)
                    && !self.in_open_area_at(&pos[i as usize])
                {
                    continue;
                }
                let e = best
                    .entry(piece[i as usize])
                    .or_insert((f32::INFINITY, i, h));
                if d < e.0 {
                    *e = (d, i, h);
                }
            }
            let mut found: Vec<(f32, u32, f32)> = best.into_values().collect();
            if p.kind.vertical() {
                // Bottom to top, each floor to the next.
                found.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.1.cmp(&b.1)));
                let kind = if p.kind == PassageKind::Lift {
                    codex_core::paths::NoteKind::Lift
                } else {
                    codex_core::paths::NoteKind::Ladder
                };
                for w in found.windows(2) {
                    links.push((w[0].1, w[1].1));
                    if climbed.insert((w[0].1, w[1].1)) {
                        self.climbs.push(ClimbWay {
                            from: w[0].1,
                            to: w[1].1,
                            kind,
                            at,
                        });
                    }
                }
            } else {
                found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                if let Some((_, hub, _)) = found.first() {
                    for (_, o, _) in &found[1..] {
                        links.push((*hub, *o));
                    }
                }
                for c in around(&at, PASSAGE_R) {
                    for &i in cuts.get(&c).into_iter().flatten() {
                        let cut = &self.cuts[i];
                        let d = (cut.at[0] - at[0]).hypot(cut.at[1] - at[1]);
                        let dh = cut.at[2] - at[2];
                        if d < PASSAGE_R && dh > -PASSAGE_BELOW && dh < PASSAGE_ABOVE {
                            links.push((cut.a, cut.b));
                            joined_cuts += 1;
                        }
                    }
                }
            }
            if links.len() == first {
                self.stats.unplaced_actions.push(format!(
                    "{} {} at {at:?}: no distinct pieces or cuts in reach",
                    p.kind.as_str(),
                    p.entity
                ));
            }
            let source = format!("{} asset {} at {at:?}", p.kind.as_str(), p.entity);
            let existing = self
                .gates
                .iter()
                .find(|g| g.gate.id == p.entity && p.entity != 0);
            for &(a, b) in &links[first..] {
                let mut gate = if let Some(g) = existing {
                    g.gate.clone()
                } else {
                    let kind = match p.kind {
                        PassageKind::Lift if p.activation_flag.is_none() => GateKind::Lift,
                        PassageKind::Ladder | PassageKind::Lift | PassageKind::ScriptLadder => {
                            GateKind::Ladder
                        }
                        PassageKind::Door => GateKind::Door,
                        _ => GateKind::Scripted,
                    };
                    Gate::transition(kind, p.entity, at, source.clone())
                };
                if matches!(gate.kind, GateKind::Ladder | GateKind::Door) {
                    gate.flags.extend(p.activation_flag);
                }
                if existing.is_none() && gate.flags.is_empty() {
                    if let Some(h) = p.hand {
                        gate.kind = h.kind;
                        gate.flags = vec![h.flag];
                        gate.text = h.text.into();
                        gate.source = format!("{source}: {}", h.source);
                        gate.hand = true;
                    } else {
                        gate.free = p.free && gate.kind != GateKind::Lift;
                    }
                }
                if gate.kind == GateKind::Lift
                    && let Some(g) = self.lift_gates.get(&p.entity)
                {
                    gate = g.clone();
                }
                self.transitions.push((a, b, gate, true));
            }
            report.push(PassageLinks {
                kind: p.kind,
                at,
                cuts: joined_cuts,
                links: links.len() - first - joined_cuts,
            });
        }
        for (a, b) in links {
            self.g.add_two_way(a, b);
        }
        for r in &report {
            if r.links + r.cuts > 0 {
                *self
                    .stats
                    .passages
                    .entry(r.kind.as_str().to_string())
                    .or_default() += 1;
            }
        }
        self.passage_links = report;
    }

    /// Adds a block's navmeshes. Add legacy dungeons before the grid
    /// blocks: all their border edges are kept to find seams, of grid
    /// blocks only those on the block's edge.
    pub fn add_block(&mut self, at: &Placement, meshes: &[NavMesh]) {
        let first = self.g.node_count() as u32;
        let nodes = self.add_block_nodes(at, meshes);
        self.regions
            .record(at, meshes, [first, self.g.node_count() as u32], &nodes);
        if !at.grid {
            let last = self.g.node_count() as u32;
            self.stats.legacy.insert(at.block.name(), [first, last]);
        }
    }

    fn add_block_nodes(&mut self, at: &Placement, meshes: &[NavMesh]) -> Vec<u32> {
        self.blocks += 1;
        let owner = self.blocks;
        let first_node = self.g.node_count() as u32;
        self.stats.blocks += 1;
        self.stats.meshes += meshes.len();
        let global = |v: &[f32; 3]| {
            [
                v[0] + at.offset[0],
                v[1] + at.offset[1],
                v[2] + at.offset[2],
            ]
        };
        // Faces of all meshes, numbered one after the other.
        let mut base = Vec::with_capacity(meshes.len());
        let mut total = 0u32;
        for m in meshes {
            base.push(total);
            total += m.faces.len() as u32;
        }
        self.stats.faces += total as usize;
        let mut centre = Vec::with_capacity(total as usize);
        let mut area = Vec::with_capacity(total as usize);
        for m in meshes {
            for f in 0..m.faces.len() {
                let (c, a) = m.face_centre(f);
                centre.push(global(&c));
                area.push(a.max(0.01));
            }
        }
        let cell_of = |c: &[f32; 3]| {
            (
                (c[0] / self.cell).floor() as i32,
                (c[2] / self.cell).floor() as i32,
            )
        };
        // Faces of one cell joined by their edges: one group.
        let mut parent: Vec<u32> = (0..total).collect();
        for (mi, m) in meshes.iter().enumerate() {
            for f in 0..m.faces.len() {
                let a = base[mi] + f as u32;
                for e in m.face_edges(f) {
                    if let Some(o) = e.opposite() {
                        let b = base[mi] + o;
                        if cell_of(&centre[a as usize]) == cell_of(&centre[b as usize])
                            && !matches!(
                                self.gate_between(
                                    &to_point(centre[a as usize]),
                                    &to_point(centre[b as usize])
                                ),
                                // A hidden wall lets every search through,
                                // so it needs no ground of its own: without
                                // it the ground stays the surveyed one
                                // (stage 67).
                                Ok(Some(g)) if self.gates[g as usize].gate.kind != GateKind::Wall
                            )
                        {
                            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                            if ra != rb {
                                parent[ra.max(rb) as usize] = ra.min(rb);
                            }
                        }
                    }
                }
            }
        }
        // Each group's area-weighted middle, then the face nearest to it.
        let mut groups: HashMap<u32, (f32, f32, f32)> = HashMap::new();
        for f in 0..total {
            let r = find(&mut parent, f);
            let g = groups.entry(r).or_default();
            let c = centre[f as usize];
            let w = area[f as usize];
            g.0 += c[0] * w;
            g.1 += c[2] * w;
            g.2 += w;
        }
        let mut rep: HashMap<u32, (f32, u32)> = HashMap::new();
        for f in 0..total {
            let r = find(&mut parent, f);
            let (sx, sz, w) = groups[&r];
            let c = centre[f as usize];
            let d = (c[0] - sx / w).powi(2) + (c[2] - sz / w).powi(2);
            let e = rep.entry(r).or_insert((f32::INFINITY, f));
            if d < e.0 {
                *e = (d, f);
            }
        }
        let mut roots: Vec<u32> = rep.keys().copied().collect();
        roots.sort_unstable();
        let mut node_of_root = HashMap::with_capacity(roots.len());
        for r in roots {
            let face = rep[&r].1;
            let id = self.g.add_node(to_point(centre[face as usize]));
            node_of_root.insert(r, id);
        }
        let node: Vec<u32> = (0..total)
            .map(|f| node_of_root[&find(&mut parent, f)])
            .collect();
        let small_first = [first_node, self.g.node_count() as u32];
        if self.keep_faces {
            self.faces
                .extend((0..total as usize).map(|f| (node[f], to_point(centre[f]))));
        }
        self.note_passage_faces(&centre, &node, crate::inside::is_small(at.block));
        // Edges: faces that touch, and user edges in their direction.
        let mut edges: Vec<(u32, u32)> = Vec::new();
        // User edges down that hurt or kill: the shallowest per pair of
        // nodes, and where it starts (stage 61).
        let mut falls_here: HashMap<(u32, u32), (f32, [f32; 3])> = HashMap::new();
        let mut deep_two_way = 0;
        let mut leaps = Vec::new();
        let mut field = Vec::new();
        let mut segs: Vec<Seg> = Vec::new();
        let mut cut_index = SeamIndex::default();
        let mut cut_found = Vec::new();
        let mut cut_pairs = std::collections::HashSet::new();
        for (mi, m) in meshes.iter().enumerate() {
            cut_index.cells.clear();
            cut_index.segs.clear();
            for f in 0..m.faces.len() {
                let a = node[(base[mi] + f as u32) as usize];
                for e in m.face_edges(f) {
                    match e.opposite() {
                        Some(o) => {
                            let fo = (base[mi] + o) as usize;
                            let b = node[fo];
                            edges.push((a, b));
                            if a != b {
                                let fa = (base[mi] + f as u32) as usize;
                                match self
                                    .gate_between(&to_point(centre[fa]), &to_point(centre[fo]))
                                {
                                    Ok(Some(gi)) => {
                                        self.gate_crossing.insert((a, b), gi);
                                    }
                                    Err(()) => {
                                        self.gate_free.insert((a, b));
                                    }
                                    Ok(None) => {}
                                }
                            }
                        }
                        None => {
                            let s = Seg {
                                a: global(&m.vertices[e.a as usize]),
                                b: global(&m.vertices[e.b as usize]),
                                node: a,
                                owner: mi as u32,
                            };
                            segs.push(s);
                            if self.keep_faces {
                                self.borders.push((a, to_point(s.a), to_point(s.b)));
                            }
                            // Cuts: this mesh's border edges on each other
                            // (owners are faces here).
                            let s = Seg {
                                owner: f as u32,
                                ..s
                            };
                            cut_found.clear();
                            cut_index.matches_by(&s, cut, &mut cut_found);
                            for &n in &cut_found {
                                if n != a && cut_pairs.insert((a.min(n), a.max(n))) {
                                    let mid = [
                                        (s.a[0] + s.b[0]) / 2.0,
                                        (s.a[1] + s.b[1]) / 2.0,
                                        (s.a[2] + s.b[2]) / 2.0,
                                    ];
                                    self.cuts.push(Cut {
                                        a,
                                        b: n,
                                        at: to_point(mid),
                                        length_m: (s.b[0] - s.a[0]).hypot(s.b[2] - s.a[2]),
                                    });
                                    if self.join_cuts {
                                        edges.push((a, n));
                                        edges.push((n, a));
                                    }
                                }
                            }
                            cut_index.insert(s);
                        }
                    }
                }
                for e in m.user_edges(f) {
                    if let Some(o) = e.opposite()
                        && e.flags & USER_EDGE_BLOCKED == 0
                    {
                        let fo = (base[mi] + o) as usize;
                        let b = node[fo];
                        if a == b {
                            continue;
                        }
                        // The representatives of two cells can miss the door
                        // by metres. Its two linked faces cross the threshold.
                        let fa = (base[mi] + f as u32) as usize;
                        if let Ok(Some(gi)) =
                            self.gate_between(&to_point(centre[fa]), &to_point(centre[fo]))
                            && self.gates[gi as usize].gate.kind == GateKind::OneWay
                        {
                            self.gate_crossing.insert((a, b), gi);
                        }
                        // Stage 61: a one-way link down that hurts or
                        // kills is weighed below, once the block's other
                        // edges are known.
                        match m.user_edge_fall(f, e) {
                            Some(u) if -u.depth > MAX_CLIMB_M => {
                                let p = to_point(global(&u.start));
                                let built = at.grid && self.in_open_area_at(&p);
                                if !at.grid || built || -u.depth > MOUNTED_CLIMB_M {
                                    // A ruin can allow riding. Only enforce
                                    // the foot limit inside a castle or fort.
                                    let castle = built
                                        && self
                                            .areas
                                            .iter()
                                            .any(|area| !area.ruin && area.contains(&p));
                                    leaps.push(((a, b), castle));
                                } else {
                                    field.push((a, b));
                                }
                            }
                            Some(u) if !u.two_way && fall::classify(u.depth) != Fall::Safe => {
                                let slot = falls_here
                                    .entry((a, b))
                                    .or_insert((u.depth, global(&u.start)));
                                if u.depth < slot.0 {
                                    *slot = (u.depth, global(&u.start));
                                }
                            }
                            Some(u) if u.two_way && fall::classify(u.depth) == Fall::Deadly => {
                                deep_two_way += 1;
                                edges.push((a, b));
                            }
                            _ if at.grid => field.push((a, b)),
                            _ => edges.push((a, b)),
                        }
                    }
                }
            }
        }
        // Faces lying on another mesh's faces (legacy meshes before, and
        // earlier meshes of this block): the same ground. Then this
        // block's own face centres, if it is a legacy block, mesh by mesh.
        let mut covered = Vec::new();
        let mut pairs = std::collections::HashSet::new();
        let mut poly = Vec::new();
        for (mi, m) in meshes.iter().enumerate() {
            let mesh_owner = (owner << 12) | (mi as u32 & 0xFFF);
            for f in 0..m.faces.len() {
                let a = node[(base[mi] + f as u32) as usize];
                poly.clear();
                poly.extend(
                    m.face_edges(f)
                        .iter()
                        .map(|e| global(&m.vertices[e.a as usize])),
                );
                covered.clear();
                self.overlap.covered(&poly, mesh_owner, &mut covered);
                for &n in &covered {
                    if n != a && pairs.insert((a.min(n), a.max(n))) {
                        edges.push((a, n));
                        edges.push((n, a));
                    }
                }
            }
            if !at.grid {
                for f in 0..m.faces.len() {
                    let (c, _) = m.face_centre(f);
                    self.overlap.insert(FacePoint {
                        at: global(&c),
                        node: node[(base[mi] + f as u32) as usize],
                        owner: mesh_owner,
                    });
                }
            }
        }
        self.overlap_links += pairs.len();
        // Seams between the block's own meshes.
        let mut found = Vec::new();
        if meshes.len() > 1 {
            let mut local = SeamIndex::default();
            for s in &segs {
                found.clear();
                local.matches(s, &mut found);
                for &n in &found {
                    edges.push((s.node, n));
                    edges.push((n, s.node));
                    self.seam_links += 1;
                }
                local.insert(*s);
            }
        }
        // Seams with blocks added before; then keep this block's edges
        // that later blocks may meet.
        let on_border = |v: &[f32; 3]| {
            let l = [v[0] - at.offset[0], v[2] - at.offset[2]];
            l.iter()
                .any(|c| (c.abs() - BORDER).abs() < BORDER_TOLERANCE)
        };
        // The small dungeons' gaps, and since stage 50b the legacy
        // dungeons' and the underground's too: every block a conversion
        // row places is made of many meshes whose borders do not meet.
        if !at.grid {
            let edges: Vec<([f32; 3], [f32; 3], u32)> =
                segs.iter().map(|s| (s.a, s.b, s.node)).collect();
            if crate::inside::is_small(at.block) {
                self.gaps.add_dungeon(small_first, &edges);
            } else {
                self.gaps.add_legacy(small_first, &edges);
            }
        } else {
            for s in &segs {
                self.gaps.meet(s.a, s.b, s.node);
            }
            // The open world's castles (stage 50e): built of courtyards,
            // ledges, cellars and gaols like a legacy dungeon, on the
            // land's tiles; their meshes' gaps are joined the same way.
            let open: Vec<([f32; 3], [f32; 3], u32)> = segs
                .iter()
                .filter(|s| self.in_open_area(&s.a) || self.in_open_area(&s.b))
                .map(|s| (s.a, s.b, s.node))
                .collect();
            if !open.is_empty() {
                self.gaps.add_open(&open);
            }
        }

        for s in &mut segs {
            s.owner = owner;
            found.clear();
            self.seams.matches(s, &mut found);
            for &n in &found {
                edges.push((s.node, n));
                edges.push((n, s.node));
                self.seam_links += 1;
            }
            if !at.grid || (on_border(&s.a) && on_border(&s.b)) {
                self.seams.insert(*s);
            }
        }
        edges.sort_unstable();
        edges.dedup();
        // A continuous walk sharing a coarse pair wins over a possible
        // obstruction on a user link, just as it does for a leap.
        field.sort_unstable();
        field.dedup();
        field.retain(|l| edges.binary_search(l).is_err());
        self.field_links.extend_from_slice(&field);
        edges.extend(field);
        edges.sort_unstable();
        // The falls of the navmesh's one-way links (stage 61): none where
        // the two nodes are joined anyway; a deadly one is no edge, one
        // that hurts is kept and noted.
        let mut falls_here: Vec<_> = falls_here.into_iter().collect();
        falls_here.sort_unstable_by_key(|f| f.0);
        let mut more = Vec::new();
        for ((a, b), (depth, start)) in falls_here {
            if a == b || edges.binary_search(&(a, b)).is_ok() {
                continue;
            }
            let cut = fall::classify(depth) == Fall::Deadly;
            if !cut {
                more.push((a, b));
            }
            self.note_fall(
                a,
                b,
                depth,
                to_point(start),
                "navmesh",
                at.block.name(),
                cut,
            );
        }
        self.stats.deep_two_way += deep_two_way;
        // A ledge only where nothing else joins the two nodes. Where
        // several jumps share a pair, keep the least restrictive one.
        leaps.sort_unstable();
        leaps.dedup_by_key(|l| l.0);
        leaps.retain(|(l, _)| edges.binary_search(l).is_err() && !more.contains(l));
        self.stats.leaps += leaps.len();
        for (a, b) in edges.into_iter().chain(more) {
            self.g.add_edge(a, b);
        }
        for ((a, b), castle) in leaps {
            self.g.add_edge(a, b);
            self.leaps.push((a, b));
            if castle {
                self.castle_climbs.insert((a, b));
            }
        }
        node
    }

    /// A way down that hurts or kills (stage 61).
    #[allow(clippy::too_many_arguments)]
    fn note_fall(
        &mut self,
        from: u32,
        to: u32,
        depth_m: f32,
        at: [f32; 3],
        kind: &str,
        block: String,
        cut: bool,
    ) {
        if cut {
            self.stats.falls_cut += 1;
        } else {
            self.stats.falls_hurt += 1;
        }
        self.falls.push(FallWay {
            from,
            to,
            depth_m,
            at,
            kind: kind.to_string(),
            via: String::new(),
            landing: None,
            block,
            cut,
        });
    }

    /// The block whose nodes hold `node`, if it is a placed (not a grid)
    /// block.
    fn block_of(&self, node: u32) -> String {
        self.stats
            .legacy
            .iter()
            .find(|(_, r)| node >= r[0] && node < r[1])
            .map(|(name, _)| name.clone())
            .unwrap_or_default()
    }

    /// Finish with the face membership index for a single local rebuild.
    pub fn finish_indexed(mut self) -> (Graph, MapStats, crate::regions::Index) {
        let regions = std::mem::take(&mut self.regions);
        let (graph, stats) = self.finish();
        (graph, stats, regions)
    }

    pub fn finish(mut self) -> (Graph, MapStats) {
        self.join_passages();
        let table = self.gate_table();
        self.stats.gates = table.gates.len();
        self.stats.gate_edges = table.edges.len();
        for spec in &self.gates {
            if !table.gates.contains(&spec.gate) {
                self.stats.gates_unplaced += 1;
                self.stats.unplaced_actions.push(format!(
                    "gate {} ({}): {}",
                    spec.gate.id,
                    spec.gate.source,
                    if spec.block.is_some() {
                        "empty block range"
                    } else {
                        "no directed crossing in the gate footprint"
                    }
                ));
            }
        }
        self.g.set_gates(table);
        let mut stats = self.stats;
        let graph = self.g.finish(self.map);
        stats.nodes = graph.node_count();
        stats.edges = graph.edge_count();
        stats.seams = self.seam_links;
        stats.overlaps = self.overlap_links;
        stats.cuts = self.cuts.len();
        stats.joins = self.joins_placed;
        (graph, stats)
    }
}

impl MapGraphBuilder {
    /// The gates as the graph keeps them: each one's edges (those through
    /// its door that no other way between the same nodes joins) and a city
    /// state's nodes; a gate with neither is left out.
    fn gate_table(&self) -> GateTable {
        let mut per: Vec<Vec<(u32, u32)>> = vec![Vec::new(); self.gates.len()];
        let pos = self.g.positions();
        let floods: Vec<u16> = (0..self.gates.len())
            .filter(|&i| self.gates[i].zone.is_some())
            .map(|i| i as u16)
            .collect();
        for &(a, b) in self.g.edges() {
            let gi = match self.gate_crossing.get(&(a, b)) {
                // A free alternative sharing a coarse pair cannot
                // erase evidence of a crossing.
                Some(&gi) => Some(gi),
                // A hidden wall's two sides can share a cell, whose steps
                // then all look free. Its steps are marked by where the
                // nodes lie; whether a route gets to the other side is
                // judged on the whole route (`Graph::standing_wall`).
                None => self
                    .gate_between(&pos[a as usize], &pos[b as usize])
                    .ok()
                    .flatten()
                    .filter(|&i| {
                        self.gates[i as usize].gate.kind == GateKind::Wall
                            || !self.gate_free.contains(&(a, b))
                    }),
            };
            // Flooded ground: every edge to or from it.
            let gi = gi.or_else(|| {
                floods.iter().copied().find(|&i| {
                    let g = &self.gates[i as usize];
                    g.floods_map(&pos[a as usize]) || g.floods_map(&pos[b as usize])
                })
            });
            if let Some(gi) = gi {
                per[gi as usize].push((a, b));
            }
        }
        let mut t = GateTable::default();
        for (i, g) in self.gates.iter().enumerate() {
            let nodes = g
                .block
                .and_then(|b| self.stats.legacy.get(&b.name()))
                .filter(|r| r[0] < r[1]);
            if per[i].is_empty() && nodes.is_none() {
                continue;
            }
            let k = t.gates.len() as u16;
            t.gates.push(g.gate.clone());
            t.edges.extend(per[i].iter().map(|&(a, b)| (a, b, k)));
            if let Some(r) = nodes {
                t.nodes.push((r[0], r[1], k));
            }
        }
        for (a, b, gate, both) in &self.transitions {
            if a == b {
                continue;
            }
            let k = t.gates.iter().position(|g| g == gate).unwrap_or_else(|| {
                t.gates.push(gate.clone());
                t.gates.len() - 1
            }) as u16;
            t.edges.push((*a, *b, k));
            if *both {
                t.edges.push((*b, *a, k));
            }
        }
        t.edges.sort_unstable();
        t.edges.dedup();
        t
    }
}

/// The cell of [`GATE_CELL`] metres a map point is in.
fn gate_cell(x: f32, y: f32) -> (i32, i32) {
    (
        (x / GATE_CELL).floor() as i32,
        (y / GATE_CELL).floor() as i32,
    )
}

/// Edge of the cells the gates are looked up by (metres).
const GATE_CELL: f32 = 16.0;

/// Describes a finished build (`paths/paths.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathManifest {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unplaced: Vec<String>,
    pub format: u32,
    /// The game files and conversion rows the graphs were built from.
    pub fingerprint: String,
    pub cell_m: f32,
    /// Per map built.
    pub maps: BTreeMap<String, MapStats>,
    /// The conversion rows used (numbers from the game's parameters).
    pub conversions: Vec<LegacyConv>,
    /// Blocks that could not be read, with the reason.
    pub skipped: Vec<String>,
    /// Passages read from the map layouts.
    #[serde(default)]
    pub passages: usize,
    /// Why the map layouts could not be read (the graphs are then built
    /// without passages).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passage_error: Option<String>,
    /// Connections between the maps written to `links.json`, by kind.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<String, usize>,
    pub build_seconds: f32,
}

/// What happens while [`ensure_paths`] works.
#[derive(Clone, Debug, PartialEq)]
pub enum PathEvent {
    /// Blocks read and in all.
    Building(usize, usize),
    Ready(PathManifest),
    Failed(String),
}

/// Identifies the game's archives (sizes and change times), the
/// conversion rows, the graph format and the plan.
/// For looking into the cuts (`codex-paths-build … check cuts`): write
/// each map's cuts next to its graph (1), and join them too (2), and what the
/// drop survey finds (`<map>.survey.bin`). Never set in the game.
pub static LOOK_INTO_CUTS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn look_into_cuts() -> u8 {
    LOOK_INTO_CUTS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn fingerprint(game_dir: &Path, mapper: &WorldMapper) -> Result<String> {
    let mut parts = vec![
        format!("p{PATHS_FORMAT}"),
        format!("v{PATHS_PLAN}"),
        format!("c{CELL_M}"),
        "r1_d1".to_string(),
    ];
    if look_into_cuts() > 0 {
        parts.push(format!("cuts{}", look_into_cuts()));
    }
    for name in [
        "Data0.bhd",
        "Data1.bhd",
        "Data2.bhd",
        "Data3.bhd",
        "DLC.bhd",
        "Data0.bdt",
        "Data1.bdt",
        "Data2.bdt",
        "Data3.bdt",
        "DLC.bdt",
    ] {
        match std::fs::metadata(game_dir.join(name)) {
            Ok(meta) => {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                parts.push(format!("{}-{}", meta.len(), mtime));
            }
            Err(_) if name.starts_with("DLC.") => parts.push("nodlc".into()),
            Err(e) => return Err(format!("{name}: {e}")),
        }
    }
    let rows = serde_json::to_string(mapper.rows()).unwrap_or_default();
    parts.push(format!("{:016x}", crate::fnv64(rows.as_bytes())));
    Ok(parts.join("_"))
}

/// The graph file of a map.
pub fn graph_path(dir: &Path, map: MapName) -> PathBuf {
    dir.join(format!("{}.bin", map.as_str()))
}

const GENERATION: &str = "paths.sha256";

/// The manifest and every file that can change a route belong to a
/// single generation. Read only expected names, never paths from disk.
fn generation(
    dir: &Path,
    text: &[u8],
    maps: &BTreeMap<String, MapStats>,
    fingerprint: &str,
) -> Result<[u8; 32]> {
    if maps.is_empty() {
        return Err("no walking maps built".into());
    }
    let mut h = Sha256::new();
    h.update(Sha256::digest(text));
    let mut include = |path: PathBuf| -> Result<()> {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        h.update(Sha256::digest(bytes));
        Ok(())
    };
    for name in maps.keys() {
        let map = MapName::parse(name).ok_or("invalid path map")?;
        include(graph_path(dir, map))?;
        include(dir.join(format!("{}.regions.bin", map.as_str())))?;
        if fingerprint.split('_').any(|p| p == "d1") {
            include(dir.join(format!("{}.drops.bin", map.as_str())))?;
        }
    }
    for name in [
        LINKS_FILE,
        SPRINGS_FILE,
        FALLS_FILE,
        CLIMBS_FILE,
        LEAPS_FILE,
    ] {
        include(dir.join(name))?;
    }
    Ok(h.finalize().into())
}

/// An old fingerprint can still read a pre-region cache. A current
/// fingerprint must never downgrade to that reader on a missing file.
pub fn load_ready(dir: &Path, fingerprint: &str) -> Option<PathManifest> {
    let text = std::fs::read(dir.join(MANIFEST)).ok()?;
    let m: PathManifest = serde_json::from_slice(&text).ok()?;
    if m.format != PATHS_FORMAT || m.fingerprint != fingerprint {
        return None;
    }
    if fingerprint.split('_').any(|part| part == "r1") {
        if !m.skipped.is_empty()
            || m.passage_error.is_some()
            || std::fs::read(dir.join(GENERATION)).ok()?
                != generation(dir, &text, &m.maps, fingerprint).ok()?
        {
            return None;
        }
    } else if !dir.join(LINKS_FILE).is_file()
        || !m
            .maps
            .keys()
            .all(|name| MapName::parse(name).is_some_and(|map| graph_path(dir, map).is_file()))
    {
        return None;
    }
    Some(m)
}

fn previous_dir(dir: &Path) -> PathBuf {
    dir.with_file_name(format!("{PATHS_DIR}.previous"))
}

/// A crash between the two renames leaves the previous generation
/// recoverable on the next start. Never delete the only valid cache.
fn recover(dir: &Path) -> Result<()> {
    let previous = previous_dir(dir);
    if !dir.exists() && previous.join(MANIFEST).is_file() {
        std::fs::rename(previous, dir).map_err(|e| format!("restore paths: {e}"))?;
    }
    Ok(())
}

fn publish(partial: &Path, dir: &Path, fp: &str) -> Result<()> {
    load_ready(partial, fp).ok_or("new walking graphs did not verify")?;
    let previous = previous_dir(dir);
    if dir.exists() {
        if previous.join(MANIFEST).is_file() {
            std::fs::remove_dir_all(&previous).map_err(|e| format!("retire old paths: {e}"))?;
        }
        std::fs::rename(dir, &previous).map_err(|e| format!("keep old paths: {e}"))?;
    }
    if let Err(e) = std::fs::rename(partial, dir) {
        recover(dir)?;
        return Err(format!("publish paths: {e}"));
    }
    Ok(())
}

/// Blocks left out although the game places them: the Roundtable Hold
/// (m11_10, reached only by being carried there). Ashen Leyndell (m11_05,
/// in the Royal Capital's place) was left out until stage 57: now both
/// states are built, each one's nodes there only in its state
/// (`codex_items::gates::city_states`).
pub const LEFT_OUT: &[(u8, u8)] = &[(11, 10)];

/// The blocks of each map, in build order (legacy dungeons first), with
/// their archive paths.
pub fn plan(mapper: &WorldMapper, dlc: bool) -> Vec<(MapName, String, Placement)> {
    let mut legacy = Vec::new();
    // The small dungeons first: the blocks after them look for the gaps
    // at their mouths.
    let areas = DUNGEON_AREAS.into_iter().chain(10u8..=28).chain([34, 39]);
    for area in areas {
        for b in 0..100u8 {
            if LEFT_OUT.contains(&(area, b)) {
                continue;
            }
            let block = BlockId::from_parts(area, b, 0, 0);
            let Some(g) = mapper.to_global(block, [0.0; 3]) else {
                continue;
            };
            let Some(map) = MapName::walking(Layer::of(block, Some(&g)), &g) else {
                continue;
            };
            if map == MapName::Dlc && !dlc {
                continue;
            }
            legacy.push((
                map,
                navmesh_path(area, b, 0, 0),
                Placement {
                    block,
                    offset: [g.x, g.y, g.z],
                    grid: false,
                },
            ));
        }
    }
    let mut out = Vec::new();
    for map in MapName::ALL {
        if map == MapName::Dlc && !dlc {
            continue;
        }
        out.extend(legacy.iter().filter(|l| l.0 == map).cloned());
        if map == MapName::Underground {
            continue;
        }
        let area = map.grid_area();
        for x in 0..100u8 {
            for z in 0..100u8 {
                out.push((
                    map,
                    navmesh_path(area, x, z, 0),
                    Placement {
                        block: BlockId::from_parts(area, x, z, 0),
                        offset: [x as f32 * TILE_SIZE, 0.0, z as f32 * TILE_SIZE],
                        grid: true,
                    },
                ));
            }
        }
    }
    out
}

/// What the build reads from the map layouts and event scripts: the
/// passages its graphs are joined at, and the connections between the
/// maps that go beside them.
/// An area of the open land built like a legacy dungeon (an open
/// world's castle): its meshes' steps, doorways and drops are joined as
/// a legacy block's ([`crate::inside`]). Map pixel x, y and height of
/// its middle, how far it reaches on the map and in height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenArea {
    pub map: MapName,
    pub at: [f32; 3],
    pub radius_m: f32,
    pub height_m: f32,
    /// Ruins get the same gap rules as castles, but can allow riding.
    pub ruin: bool,
}

impl OpenArea {
    fn contains(&self, p: &[f32; 3]) -> bool {
        (p[0] - self.at[0]).hypot(p[1] - self.at[1]) <= self.radius_m
            && (p[2] - self.at[2]).abs() <= self.height_m
    }
}

/// A way the world state opens and closes, as the build places it
/// (stage 57; found by `codex_items::gates`): the gate the graph keeps,
/// and the door's plane in global metres to find the edges through it.
#[derive(Clone, Debug, PartialEq)]
pub struct GateSpec {
    pub map: MapName,
    /// As the graph keeps it (`at`, `front`, `lever` in map pixels).
    pub gate: Gate,
    /// The door's foot (global metres: x, height, z), the unit normal of
    /// its plane (global x, z), and half its width.
    pub centre: [f32; 3],
    pub normal: [f32; 2],
    pub half_width: f32,
    /// Model height, which can be infinite for invisible fog assets.
    /// This is not the range of floors the gate can close.
    pub height: f32,
    /// A city state: the legacy block whose nodes are there only in it.
    pub block: Option<BlockId>,
    /// Flooded ground (stage 57b): the gate holds every edge with an end
    /// in this box under the water, not the edges through a plane.
    pub zone: Option<Zone>,
}

/// Ground under water (stage 57b): a box turned like the gate
/// ([`GateSpec::normal`] is its local z), `half` its half extents along
/// local x and z (metres), `top` the water's surface (global height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub half: [f32; 2],
    pub top: f32,
}

/// How deep ground may lie under water and still be walked (metres), and
/// how far under the surface the flooded ground is looked for.
const WADE_M: f32 = 1.0;
const FLOOD_DEPTH_M: f32 = 30.0;

/// How far beside a door's edge, and above and below it, a way through
/// still counts as through the door (metres): the nodes stand on cells of
/// [`CELL_M`].
const GATE_SIDE_M: f32 = 1.5;
const GATE_BELOW_M: f32 = 2.5;
// The same floor allowance as hidden walls (2 m plus 2 m of slack).
// A tall asset can extend through several unrelated storeys.
const GATE_ABOVE_M: f32 = 4.0;

impl GateSpec {
    /// [`Self::crosses`] for map points (pixel x, y, height).
    pub fn crosses_map(&self, p: &[f32; 3], q: &[f32; 3]) -> bool {
        self.crosses(&from_point(p), &from_point(q))
    }

    /// Whether a map point (pixel x, y, height) is ground under the water
    /// of a flooded zone.
    pub fn floods_map(&self, p: &[f32; 3]) -> bool {
        let Some(z) = self.zone else {
            return false;
        };
        let v = from_point(p);
        let (dx, dz) = (v[0] - self.centre[0], v[2] - self.centre[2]);
        // Local z along the normal, local x across it.
        let along = dx * self.normal[0] + dz * self.normal[1];
        let across = dx * self.normal[1] - dz * self.normal[0];
        across.abs() <= z.half[0]
            && along.abs() <= z.half[1]
            && v[1] < z.top - WADE_M
            && v[1] > z.top - FLOOD_DEPTH_M
    }

    /// Whether the straight way from `p` to `q` (global metres) passes
    /// through the door: its ends on the two sides of the door's plane,
    /// where it crosses within the door's width on the threshold floor.
    pub fn crosses(&self, p: &[f32; 3], q: &[f32; 3]) -> bool {
        if self.block.is_some() || self.zone.is_some() {
            return false;
        }
        let side = |v: &[f32; 3]| {
            (v[0] - self.centre[0]) * self.normal[0] + (v[2] - self.centre[2]) * self.normal[1]
        };
        let (dp, dq) = (side(p), side(q));
        if dp * dq >= 0.0 || (dp - dq).abs() < 1e-4 {
            return false;
        }
        let t = dp / (dp - dq);
        let at = [
            p[0] + (q[0] - p[0]) * t,
            p[1] + (q[1] - p[1]) * t,
            p[2] + (q[2] - p[2]) * t,
        ];
        let along =
            (at[0] - self.centre[0]) * self.normal[1] - (at[2] - self.centre[2]) * self.normal[0];
        along.abs() <= self.half_width + GATE_SIDE_M
            && at[1] >= self.centre[1] - GATE_BELOW_M
            && at[1] <= self.centre[1] + GATE_ABOVE_M
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layouts {
    pub unplaced: Vec<String>,
    /// The layouts and scripts that could not be read: what they hold is
    /// missing here.
    pub unread: Vec<String>,
    pub passages: Vec<Passage>,
    pub links: Vec<Link>,
    /// The lifts the scripts name, for the graphs' own lift edges (stage
    /// 67).
    pub lifts: Vec<(MapName, Gate)>,
    /// Ways on foot inside a map, listed by hand.
    pub joins: Vec<Join>,
    /// The spiritsprings of the layouts; the build finds the ground above
    /// each on its map's graph and adds their connections to `links`.
    pub springs: Vec<Spring>,
    /// The open land's areas whose meshes get the gap rules.
    pub areas: Vec<OpenArea>,
    /// The ways the world state opens and closes (stage 57).
    pub gates: Vec<GateSpec>,
}

/// Reads the passages and connections from the game's files (only when
/// the graphs are built).
pub type ReadPassages<'a> = dyn Fn() -> Result<Layouts> + 'a;

/// Inputs used by both the layout reader and the graph builder.
/// Keep the effective loose-file lookup and the sampled parameters
/// fixed for the duration of one build.
pub struct PathInputs<'a> {
    pub mapper: &'a WorldMapper,
    pub mods: &'a crate::mods::ModFiles,
    pub actions: &'a [u8],
}

impl PathInputs<'_> {
    fn fingerprint(&self, game_dir: &Path) -> Result<String> {
        let mut fp = fingerprint(game_dir, self.mapper)?;
        if !self.actions.is_empty() || !self.mods.is_empty() {
            fp.push('_');
            fp.push_str(&self.effective_stamp()?);
        }
        Ok(fp)
    }

    fn effective_stamp(&self) -> Result<String> {
        let mut h = Sha256::new();
        h.update(Sha256::digest(self.actions));
        for folder in ["/map", "/event"] {
            for (name, file) in self.mods.below(folder) {
                if ![
                    ".msb.dcx",
                    ".emevd.dcx",
                    ".nvmhktbnd.dcx",
                    ".hkxbhd",
                    ".hkxbdt",
                ]
                .iter()
                .any(|ext| name.ends_with(ext))
                {
                    continue;
                }
                h.update(Sha256::digest(name.as_bytes()));
                h.update(Sha256::digest(crate::mods::read_file(file)?));
            }
        }
        let bytes: [u8; 32] = h.finalize().into();
        Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }
}

/// Makes sure the path graphs in `<data_dir>/paths` were built from these
/// game files and conversion rows, building them if not, with the
/// passages `passages` reads.
pub fn ensure_paths(
    game_dir: &Path,
    data_dir: &Path,
    oodle: &dyn Decompress,
    mapper: &WorldMapper,
    passages: &ReadPassages,
    on: &mut dyn FnMut(PathEvent),
) {
    ensure_paths_from(
        game_dir,
        data_dir,
        oodle,
        PathInputs {
            mapper,
            mods: &crate::mods::ModFiles::none(),
            actions: &[],
        },
        passages,
        on,
    )
}

/// Build or reuse a generation for the actual mod and parameter inputs.
pub fn ensure_paths_from(
    game_dir: &Path,
    data_dir: &Path,
    oodle: &dyn Decompress,
    inputs: PathInputs<'_>,
    passages: &ReadPassages,
    on: &mut dyn FnMut(PathEvent),
) {
    let result = (|| -> Result<PathManifest> {
        let fp = inputs.fingerprint(game_dir)?;
        let dir = data_dir.join(PATHS_DIR);
        recover(&dir)?;
        if let Some(m) = load_ready(&dir, &fp) {
            return Ok(m);
        }
        build(
            game_dir,
            &dir,
            oodle,
            &inputs,
            passages,
            &fp,
            &mut |d, t| on(PathEvent::Building(d, t)),
        )
    })();
    on(match result {
        Ok(m) => PathEvent::Ready(m),
        Err(e) => PathEvent::Failed(e),
    });
}

/// The navmesh binders of some blocks in the game's archives.
pub struct Navmeshes {
    archives: Vec<Archive>,
    /// By the index of the path asked for: its archive and entry.
    found: HashMap<usize, (usize, Entry)>,
    loose: HashMap<usize, crate::mods::ModFile>,
    /// The blocks whose file could not be read.
    unread: Unread,
}

impl Navmeshes {
    /// Looks up `paths` (archive paths, [`navmesh_path`]) in the game's
    /// archives (the DLC's too when it is installed).
    pub fn open(game_dir: &Path, paths: &[String], dlc: bool) -> Result<Navmeshes> {
        let exe = std::fs::read(game_dir.join("eldenring.exe"))
            .map_err(|e| format!("read eldenring.exe: {e}"))?;
        let keys = find_pem_keys(&exe);
        drop(exe);
        let wanted: HashMap<u64, usize> = paths
            .iter()
            .enumerate()
            .map(|(i, p)| (path_hash(p), i))
            .collect();
        let mut archives: Vec<Archive> = Vec::new();
        let mut found: HashMap<usize, (usize, Entry)> = HashMap::new();
        let names: &[&str] = if dlc {
            &["Data2", "Data3", "Data1", "Data0", "DLC"]
        } else {
            &["Data2", "Data3", "Data1", "Data0"]
        };
        for name in names {
            let ar = Archive::open(game_dir, name, &keys)?;
            for e in &ar.entries {
                if let Some(&i) = wanted.get(&e.hash) {
                    found.entry(i).or_insert((archives.len(), e.clone()));
                }
            }
            archives.push(ar);
        }
        Ok(Navmeshes {
            archives,
            found,
            loose: HashMap::new(),
            unread: Unread::default(),
        })
    }

    /// A failed override read must not fall back to a different stock mesh.
    pub fn with_mods(mut self, paths: &[String], mods: &crate::mods::ModFiles) -> Self {
        for (i, path) in paths.iter().enumerate() {
            if let Some(file) = mods.find(path) {
                self.found.remove(&i);
                self.loose.insert(i, file.clone());
            }
        }
        self
    }

    /// How many of the paths were found.
    pub fn found(&self) -> usize {
        self.found.len() + self.loose.len()
    }

    /// The files that could not be read so far (not those read and not
    /// understood).
    pub fn unread(&self) -> &[String] {
        self.unread.files()
    }

    /// The navmeshes of the `i`th path asked for, if it was found.
    pub fn read(&mut self, i: usize, oodle: &dyn Decompress) -> Option<Result<Vec<NavMesh>>> {
        let name = format!("navmesh {i}");
        let data = if let Some(file) = self.loose.get(&i) {
            self.unread.read(&name, || crate::mods::read_file(file))
        } else {
            let (ai, entry) = self.found.get(&i)?.clone();
            let archive = &mut self.archives[ai];
            self.unread
                .read(&name, || archive.read_at(&entry, 0, entry.size as usize))
        };
        Some(
            data.and_then(|b| decompress_dcx(oodle, &b))
                .and_then(|bnd| read_binder(&bnd))
                .map(|m| m.into_iter().map(|(_, m)| m).collect()),
        )
    }
}

fn build(
    game_dir: &Path,
    dir: &Path,
    oodle: &dyn Decompress,
    inputs: &PathInputs<'_>,
    passages: &ReadPassages,
    fp: &str,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<PathManifest> {
    let started = Instant::now();
    let dlc = crate::dlc_installed(game_dir);
    // Every block that has a navmesh, and the archive holding it.
    let mapper = inputs.mapper;
    let plan = plan(mapper, dlc);
    let paths: Vec<String> = plan.iter().map(|p| p.1.clone()).collect();
    let mut source = Navmeshes::open(game_dir, &paths, dlc)?.with_mods(&paths, inputs.mods);
    if source.found() == 0 {
        return Err("no navmeshes found in the game files".into());
    }
    // One pass over navmeshes and at most one over their collision blocks.
    let total = source.found() * 2;
    let mut done = 0;
    progress(0, total);
    let Layouts {
        mut unplaced,
        unread,
        passages,
        mut links,
        lifts,
        joins,
        mut springs,
        areas,
        gates,
    } = passages().map_err(|e| format!("read walking passages: {e}"))?;
    if !unread.is_empty() {
        // As with an unreadable navmesh: never a graph without its doors.
        return Err(format!(
            "read walking passages: {} could not be read",
            unread.join(", ")
        ));
    }
    let mut builders: Vec<MapGraphBuilder> = Vec::new();
    let mut skipped = Vec::new();
    for (i, (map, _, at)) in plan.iter().enumerate() {
        let Some(meshes) = source.read(i, oodle) else {
            continue;
        };
        if builders.last().is_none_or(|b| b.map != *map) {
            builders.push(MapGraphBuilder::new(*map, CELL_M));
            let b = builders.last_mut().unwrap();
            b.join_cuts(look_into_cuts() == 2);
            b.keep_faces(look_into_cuts() > 0);
            // The Realm of Shadow's halls are wide: see `passages_by_face`.
            b.passages_by_face(*map == MapName::Dlc);
            for g in links
                .iter()
                .filter(|l| l.from.map == *map)
                .filter_map(|l| l.gate.as_ref())
            {
                if let Some(l) = &g.lift {
                    b.lift_gates.insert(l.platform, g.clone());
                    b.lift_gates.insert(g.id, g.clone());
                }
            }
            for (_, g) in lifts.iter().filter(|(m, _)| m == map) {
                if let Some(l) = &g.lift {
                    b.lift_gates.entry(l.platform).or_insert_with(|| g.clone());
                    b.lift_gates.entry(g.id).or_insert_with(|| g.clone());
                }
            }
            b.add_gates(&gates);
            b.add_passages(&passages);
            b.add_joins(&joins);
            b.add_open_areas(&areas);
            b.lift_shafts.extend(
                links
                    .iter()
                    .filter(|l| {
                        l.from.map == *map
                            && l.to.map == *map
                            && l.kind == codex_core::paths::LinkKind::Lift
                            && l.gate.as_ref().is_some_and(|g| g.lift.is_some())
                            && (l.from.at[2] - l.to.at[2]).abs() > 20.
                            && (l.from.at[0] - l.to.at[0]).hypot(l.from.at[1] - l.to.at[1]) < 2.
                    })
                    .map(|l| [l.from.at, l.to.at]),
            );
        }
        match meshes {
            Ok(meshes) => {
                builders.last_mut().unwrap().add_block(at, &meshes);
            }
            Err(e) => skipped.push(format!("{}: {e}", at.block.name())),
        }
        done += 1;
        progress(done, total);
    }
    drop(source);
    if !skipped.is_empty() {
        return Err(format!(
            "{} unreadable navigation blocks, first failure {}",
            skipped.len(),
            skipped[0]
        ));
    }
    // Write next to the old graphs, then swap.
    let partial = dir.with_file_name(format!("{PATHS_DIR}.partial"));
    if partial.exists() {
        std::fs::remove_dir_all(&partial)
            .map_err(|e| format!("clear {}: {e}", partial.display()))?;
    }
    std::fs::create_dir_all(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
    let mut maps = BTreeMap::new();
    let mut falls = BTreeMap::new();
    let mut climbs = BTreeMap::new();
    let mut leaps = BTreeMap::new();
    // The collision reader currently decodes stock archives only. Never
    // issue stock cues for an installation overriding the geometry.
    // Changed objects are no matter of the build: they count only where they
    // stand (`codex_core::paths::altered`).
    let loose_geometry = inputs.mods.below("/map").any(|(name, _)| {
        [".msb.dcx", ".nvmhktbnd.dcx", ".hkxbhd", ".hkxbdt"]
            .iter()
            .any(|ext| name.ends_with(ext))
    });
    let mut catalog = crate::collision::Catalog::open(game_dir, oodle)?;
    for b in builders {
        let mut b = b;
        let map = b.map;
        b.join_passages();
        let mut ways = b.falls().to_vec();
        if loose_geometry {
            ways = ways.into_iter().map(FallWay::unverified).collect();
        }
        falls.insert(map.as_str().to_string(), ways);
        climbs.insert(map.as_str().to_string(), b.climbs().to_vec());
        use codex_core::paths::{LEAP_COST_M, OBSTRUCTION_COST_M, SHUT_COST_M};
        let mut penalties: Vec<_> = b
            .leaps()
            .iter()
            .map(|&(from, to)| {
                let cost = if b.castle_climbs.contains(&(from, to)) {
                    OBSTRUCTION_COST_M
                } else {
                    LEAP_COST_M
                };
                (from, to, cost)
            })
            .collect();
        if look_into_cuts() > 0 {
            let json = serde_json::to_string(b.cuts()).map_err(|e| e.to_string())?;
            std::fs::write(partial.join(format!("{}.cuts.json", map.as_str())), json)
                .map_err(|e| format!("write cuts: {e}"))?;
            let json = serde_json::to_string(b.passage_links()).map_err(|e| e.to_string())?;
            std::fs::write(
                partial.join(format!("{}.passages.json", map.as_str())),
                json,
            )
            .map_err(|e| format!("write passages: {e}"))?;
            {
                let (faces, borders) = b.faces_bytes();
                std::fs::write(partial.join(format!("{}.faces.bin", map.as_str())), faces)
                    .and_then(|_| {
                        std::fs::write(
                            partial.join(format!("{}.borders.bin", map.as_str())),
                            borders,
                        )
                    })
                    .map_err(|e| format!("write faces: {e}"))?;
            }
        }
        let field = if loose_geometry {
            Vec::new()
        } else {
            std::mem::take(&mut b.field_links)
        };
        let (graph, mut stats, regions) = b.finish_indexed();
        let bytes = graph.to_bytes();
        let region_bytes = regions.finish(&bytes);
        std::fs::write(
            partial.join(format!("{}.regions.bin", map.as_str())),
            &region_bytes,
        )
        .map_err(|e| format!("write {} regions: {e}", map.as_str()))?;
        stats.bytes = bytes.len();
        std::fs::write(graph_path(&partial, map), &bytes)
            .map_err(|e| format!("write {} graph: {e}", map.as_str()))?;
        // The ground above the spiritsprings, on the graph as it is read
        // back (its positions are rounded in the file), and not a cave's
        // under the land.
        let mut graph = Graph::from_bytes(&bytes)?;
        let regions =
            crate::regions::Regions::read(&region_bytes, &bytes, graph.node_count() as u32)
                .ok_or("invalid drop region index")?;
        use crate::collision::drops::{Evidence, survey_links};
        use crate::collision::known;
        // With a mod's maps, or for the shipped answer itself: a full survey.
        let known = (!loose_geometry && look_into_cuts() == 0)
            .then(|| known::answer(&catalog, &graph, &regions, &field))
            .flatten();
        let found = match known {
            Some(known) => {
                let blocks = known.rows.iter().flat_map(|r| r.blocks);
                done += blocks.map(|b| b.0).collect::<HashSet<_>>().len();
                progress(done, total);
                known
            }
            None => {
                let mut walls = Vec::new();
                let rows = survey_links(
                    &mut catalog,
                    mapper,
                    &graph,
                    &regions,
                    &field,
                    |a, b| walls.push((a, b)),
                    || {
                        done += 1;
                        progress(done, total);
                    },
                )?;
                known::Answer { rows, walls }
            }
        };
        if look_into_cuts() > 0 {
            let part = known::pack(&catalog, &graph, &regions, &field, &found);
            std::fs::write(partial.join(format!("{}.survey.bin", map.as_str())), part)
                .map_err(|e| format!("write survey: {e}"))?;
        }
        let known::Answer { rows, walls } = found;
        // The segment between cell centres can cut a corner
        // even when the way around it is open.
        penalties.extend(walls.into_iter().map(|(a, b)| (a, b, LEAP_COST_M)));
        for row in &rows {
            let [a, b] = row.nodes;
            let shut = row.families.contains(&Evidence::Blocked);
            let supported = row.families.contains(&Evidence::Supported);
            if row.blocks.iter().all(|id| id.is_grid()) {
                if loose_geometry || supported {
                    continue;
                }
                let p = graph.position(a);
                let built = areas
                    .iter()
                    .any(|area| area.map == map && area.contains(&p));
                // Even in a fort a cliff slope can look shut. Prefer
                // another way, but never stop on this evidence alone.
                if shut || built {
                    penalties.push((
                        a,
                        b,
                        if shut && built {
                            LEAP_COST_M
                        } else {
                            SHUT_COST_M
                        },
                    ));
                }
            } else if row.decision() == codex_core::paths::DROP_BLOCKED
                && row.blocks.iter().all(|id| !id.is_grid())
            {
                penalties.push((a, b, SHUT_COST_M));
            }
        }
        // Confirmed walls at Caria Manor. Match the surveyed cells
        // exactly so a changed mesh cannot close a neighbouring walk.
        if map == MapName::Overworld && !loose_geometry {
            for (p, q) in [
                ([2014.25, 3653.75, 408.], [2019.75, 3645., 407.75]),
                ([2010.75, 3646., 414.5], [2010.5, 3641., 414.5]),
                // The bookshelves in the crystal room are a confirmed
                // wall too. Here the false link is one way, down.
                ([1806.25, 3730.75, 357.25], [1805.5, 3735., 352.]),
            ] {
                if let [Some(a), Some(b)] = [p, q].map(|p| graph.node_near(p, 0.1, 0.1)) {
                    for (from, to) in [(a, b), (b, a)] {
                        if graph.edges(from).contains(&to) {
                            penalties.push((from, to, OBSTRUCTION_COST_M));
                        }
                    }
                }
            }
        }
        // The collision includes closed doors. The gate table, including
        // its opening side, is authoritative for these crossings.
        let gates = graph.gates();
        let doors: HashSet<_> = gates
            .edges
            .iter()
            .filter(|&&(_, _, i)| gates.gates[i as usize].kind == GateKind::OneWay)
            .map(|&(a, b, _)| (a, b))
            .collect();
        penalties.retain(|&(a, b, _)| !doors.contains(&(a, b)));
        penalties.sort_unstable_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(b.2.total_cmp(&a.2)));
        penalties.dedup_by_key(|p| (p.0, p.1));
        leaps.insert(map.as_str().to_string(), penalties);
        let decisions: Vec<_> = rows
            .iter()
            .map(|row| {
                let result = row.decision();
                if loose_geometry
                    && matches!(
                        result,
                        codex_core::paths::DROP_SUPPORTED | codex_core::paths::DROP_TRIAL
                    )
                {
                    codex_core::paths::DROP_MODIFIED
                } else {
                    result
                }
            })
            .collect();
        std::fs::write(
            partial.join(format!("{}.drops.bin", map.as_str())),
            Graph::drop_cache(&bytes, &decisions),
        )
        .map_err(|e| format!("write {} drops: {e}", map.as_str()))?;
        graph.set_inside(
            stats
                .legacy
                .iter()
                .filter(|(name, _)| {
                    BlockId::parse(name).is_some_and(|b| Layer::of(b, None) == Layer::Dungeon)
                })
                .map(|(_, r)| *r)
                .collect(),
        );
        graph.place_springs(&mut springs);
        maps.insert(map.as_str().to_string(), stats);
    }
    for s in &springs {
        if s.tops.is_empty() {
            unplaced.push(format!(
                "spiritspring {} at {:?}: no landing",
                s.map.as_str(),
                s.at
            ));
        }
    }
    links.extend(springs.iter().flat_map(Spring::links));
    codex_core::ways::actions::deduplicate(&mut links);
    let json = serde_json::to_string_pretty(&links).map_err(|e| e.to_string())?;
    std::fs::write(partial.join(LINKS_FILE), json).map_err(|e| format!("write links: {e}"))?;
    let json = serde_json::to_string(&springs).map_err(|e| e.to_string())?;
    std::fs::write(partial.join(SPRINGS_FILE), json).map_err(|e| format!("write springs: {e}"))?;
    let json = serde_json::to_string(&falls).map_err(|e| e.to_string())?;
    std::fs::write(partial.join(FALLS_FILE), json).map_err(|e| format!("write falls: {e}"))?;
    let json = serde_json::to_string(&climbs).map_err(|e| e.to_string())?;
    std::fs::write(partial.join(CLIMBS_FILE), json).map_err(|e| format!("write climbs: {e}"))?;
    let json = serde_json::to_string(&leaps).map_err(|e| e.to_string())?;
    std::fs::write(partial.join(LEAPS_FILE), json).map_err(|e| format!("write leaps: {e}"))?;
    let mut link_kinds = BTreeMap::new();
    for l in &links {
        *link_kinds.entry(l.kind.as_str().to_string()).or_default() += 1;
    }
    progress(total, total);
    let manifest = PathManifest {
        unplaced,
        format: PATHS_FORMAT,
        fingerprint: fp.to_string(),
        cell_m: CELL_M,
        maps,
        conversions: mapper.rows().to_vec(),
        skipped,
        passages: passages.len(),
        passage_error: None,
        links: link_kinds,
        build_seconds: started.elapsed().as_secs_f32(),
    };
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    let digest = generation(&partial, json.as_bytes(), &manifest.maps, fp)?;
    std::fs::write(partial.join(MANIFEST), json).map_err(|e| format!("write manifest: {e}"))?;
    std::fs::write(partial.join(GENERATION), digest)
        .map_err(|e| format!("write path checksum: {e}"))?;
    if inputs.fingerprint(game_dir)? != fp {
        return Err("walking inputs changed during build".into());
    }
    publish(&partial, dir, fp)?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {

    #[test]
    fn flooded_ground_is_the_boxes_ground_under_the_water() {
        // A box 40 m across (local x) and 20 m deep (local z), turned a
        // quarter (local z runs east), its surface at 474.
        let centre = [12600.0, 460.0, 12000.0];
        let g = GateSpec {
            map: MapName::Dlc,
            gate: Gate {
                every: false,
                unless: Vec::new(),
                during: Vec::new(),
                id: 1,
                kind: codex_core::ways::GateKind::Flood,
                flags: vec![21000500],
                item: None,
                also: Vec::new(),
                at: to_point(centre),
                front: None,
                lever: None,
                boss: None,
                area: None,
                text: String::new(),
                source: "test".into(),
                hand: true,
                free: false,
                lift: None,
            },
            centre,
            normal: [1.0, 0.0],
            half_width: 2.0,
            height: 3.0,
            block: None,
            zone: Some(Zone {
                half: [20.0, 10.0],
                top: 474.0,
            }),
        };
        let at = |x: f32, z: f32, h: f32| g.floods_map(&to_point([x, h, z]));
        assert!(at(12600.0, 12000.0, 458.5));
        // 9 m east (local z: inside), 18 m north (local x: inside).
        assert!(at(12609.0, 12018.0, 460.0));
        // 12 m east: outside the box's depth.
        assert!(!at(12612.0, 12000.0, 460.0));
        // Just under the surface: waded; far under it: another floor.
        assert!(!at(12600.0, 12000.0, 473.5));
        assert!(!at(12600.0, 12000.0, 420.0));
        // Not a plane: no way crosses it.
        assert!(!g.crosses(&[12590.0, 460.0, 12000.0], &[12610.0, 460.0, 12000.0]));
    }
    use super::*;
    use crate::navmesh::tests::{TestFace, navmesh_hkx, two_squares};

    #[test]
    fn effective_inputs_follow_the_winning_override_and_its_contents() {
        use std::fs;
        let root = crate::tests::test_dir("path-overrides");
        let file = "map/m10/fixture.nvmhktbnd.dcx";
        let first = root.join("first");
        let last = root.join("last");
        for dir in [&first, &last] {
            fs::create_dir_all(dir.join("map/m10")).unwrap();
            fs::write(dir.join(file), b"abc").unwrap();
        }
        let mods = crate::mods::ModFiles::scan(&[first.clone(), last.clone()]);
        let mapper = WorldMapper::new(vec![]);
        let stamp = |actions: &[u8]| {
            PathInputs {
                mapper: &mapper,
                mods: &mods,
                actions,
            }
            .effective_stamp()
        };
        let before = stamp(&[0]).unwrap();
        assert_ne!(before, stamp(&[1]).unwrap());
        fs::write(first.join(file), b"xyz").unwrap();
        assert_eq!(before, stamp(&[0]).unwrap());
        fs::write(last.join(file), b"xyz").unwrap();
        assert_ne!(before, stamp(&[0]).unwrap());
        // Objects are compared on their own: no new paths for them.
        let now = stamp(&[0]).unwrap();
        let object = last.join("asset/aeg/aeg001");
        fs::create_dir_all(&object).unwrap();
        for name in ["aeg001_001.geombnd.dcx", "aeg001_001_l.geomhkxbnd.dcx"] {
            fs::write(object.join(name), b"abc").unwrap();
        }
        let more = crate::mods::ModFiles::scan(&[first.clone(), last.clone()]);
        assert_eq!(more.len(), mods.len() + 1);
        let inputs = PathInputs {
            mapper: &mapper,
            mods: &more,
            actions: &[0],
        };
        assert_eq!(inputs.effective_stamp().unwrap(), now);
        let mut source = Navmeshes {
            archives: vec![],
            found: HashMap::new(),
            loose: HashMap::new(),
            unread: Unread::default(),
        }
        .with_mods(&[file.to_string()], &mods);
        assert_eq!(source.found(), 1);
        fs::remove_file(last.join(file)).unwrap();
        assert!(stamp(&[0]).is_err());
        assert!(source.read(0, &crate::tests::NoOodle).unwrap().is_err());
    }

    #[test]
    fn cache_rejects_mixed_generations_and_recovers_interrupted_swap() {
        use std::fs;
        let root = crate::tests::test_dir("path-generation");
        let dir = root.join(PATHS_DIR);
        let partial = root.join("paths.partial");
        let map = MapName::Overworld;
        let fp = "p1_v26_c8_r1_d1_files";
        let save = |path: &Path, id: u8| {
            fs::create_dir_all(path).unwrap();
            let mut b = GraphBuilder::default();
            b.add_node([0., 0., id as f32]);
            let graph = b.finish(map).to_bytes();
            fs::write(graph_path(path, map), &graph).unwrap();
            fs::write(
                path.join("overworld.drops.bin"),
                Graph::drop_cache(&graph, &[]),
            )
            .unwrap();
            fs::write(
                path.join("overworld.regions.bin"),
                crate::regions::Index::default().finish(&graph),
            )
            .unwrap();
            for name in [
                LINKS_FILE,
                SPRINGS_FILE,
                FALLS_FILE,
                CLIMBS_FILE,
                LEAPS_FILE,
            ] {
                fs::write(path.join(name), b"[]").unwrap();
            }
            let maps = BTreeMap::from([(map.as_str().to_owned(), MapStats::default())]);
            let text = serde_json::to_vec(&serde_json::json!({
                "fingerprint":fp,"format":PATHS_FORMAT,"cell_m":8.,"maps":maps,
                "skipped":[],"conversions":[],"build_seconds":id
            }))
            .unwrap();
            fs::write(path.join(MANIFEST), &text).unwrap();
            fs::write(
                path.join(GENERATION),
                generation(path, &text, &maps, fp).unwrap(),
            )
            .unwrap();
        };
        save(&dir, 1);
        assert_eq!(load_ready(&dir, fp).unwrap().build_seconds, 1.);
        for name in [
            "overworld.bin",
            "overworld.regions.bin",
            "overworld.drops.bin",
            LINKS_FILE,
            SPRINGS_FILE,
            FALLS_FILE,
            CLIMBS_FILE,
            LEAPS_FILE,
            GENERATION,
            MANIFEST,
        ] {
            save(&partial, 2);
            fs::write(partial.join(name), b"{}").unwrap();
            assert!(publish(&partial, &dir, fp).is_err(), "{name}");
            assert_eq!(load_ready(&dir, fp).unwrap().build_seconds, 1.);
        }
        save(&partial, 2);
        fs::remove_file(partial.join(GENERATION)).unwrap();
        assert!(load_ready(&partial, fp).is_none());
        fs::rename(&dir, previous_dir(&dir)).unwrap();
        recover(&dir).unwrap();
        assert_eq!(load_ready(&dir, fp).unwrap().build_seconds, 1.);
        save(&partial, 2);
        publish(&partial, &dir, fp).unwrap();
        assert_eq!(load_ready(&dir, fp).unwrap().build_seconds, 2.);
        assert_eq!(
            load_ready(&previous_dir(&dir), fp).unwrap().build_seconds,
            1.
        );
        let old = fs::read_to_string(dir.join(MANIFEST))
            .unwrap()
            .replace(fp, "p1_v21_files");
        fs::write(dir.join(MANIFEST), old).unwrap();
        fs::remove_file(dir.join(GENERATION)).unwrap();
        fs::remove_file(dir.join("overworld.regions.bin")).unwrap();
        assert!(load_ready(&dir, "p1_v21_files").is_some());
        assert!(load_ready(&dir, fp).is_none());
    }

    fn mesh(hkx: &[u8]) -> NavMesh {
        NavMesh::read(hkx).unwrap()
    }

    /// A strip of `n` squares of `size` metres along x from `x0`, at
    /// height `y`, in block-local metres.
    fn strip(x0: f32, z0: f32, n: usize, size: f32, y: f32) -> NavMesh {
        let mut verts = Vec::new();
        for i in 0..=n {
            let x = x0 + i as f32 * size;
            verts.push([x, y, z0]);
            verts.push([x, y, z0 + size]);
        }
        let faces: Vec<TestFace> = (0..n)
            .map(|i| {
                let v = (2 * i) as u32;
                TestFace {
                    // Counter-clockwise seen from above: (x,z) (x+s,z) (x+s,z+s) (x,z+s).
                    verts: vec![v, v + 2, v + 3, v + 1],
                    across: vec![
                        None,
                        (i + 1 < n).then_some(i as u32 + 1),
                        None,
                        i.checked_sub(1).map(|j| j as u32),
                    ],
                    user: vec![],
                }
            })
            .collect();
        mesh(&navmesh_hkx(&verts, &faces))
    }

    fn grid_block(x: u8, z: u8) -> Placement {
        Placement {
            block: BlockId::from_parts(60, x, z, 0),
            offset: [x as f32 * 256.0, 0.0, z as f32 * 256.0],
            grid: true,
        }
    }

    #[test]
    fn gate_cuts_only_its_own_floor_even_with_unbounded_model_height() {
        let block = grid_block(42, 36);
        let centre = [block.offset[0] + 2., 217., block.offset[2] + 1.];
        let gate = GateSpec {
            map: MapName::Overworld,
            gate: Gate::transition(GateKind::Boss, 1, to_point(centre), "fog".into()),
            centre,
            normal: [1., 0.],
            half_width: 2.,
            height: f32::INFINITY,
            block: None,
            zone: None,
        };
        // Judge a sloping path where it passes the threshold.
        let at = |x: f32, h: f32| [centre[0] + x, h, centre[2]];
        assert!(gate.crosses(&at(-1., 215.), &at(2., 224.)));
        assert!(!gate.crosses(&at(-1., 224.), &at(2., 217.)));
        assert!(!gate.crosses(&at(-1., 212.), &at(1., 212.)));
        // With small cells the upstairs edges still exist and must be
        // free. With large cells the fog must not split that floor at all.
        for cell in [1., 8.] {
            let mut b = MapGraphBuilder::new(MapName::Overworld, cell);
            b.add_gates(std::slice::from_ref(&gate));
            b.add_block(
                &block,
                &[strip(0., 0., 2, 2., 218.), strip(0., 0., 2, 2., 340.)],
            );
            let (g, _) = b.finish();
            assert_eq!(g.node_count(), if cell == 1. { 4 } else { 3 });
            assert_eq!(g.gates().edges, [(0, 1, 0), (1, 0, 0)]);
        }
    }

    #[test]
    fn an_open_castles_ledges_join_like_a_legacy_blocks() {
        // The land's strip and, 1 m past its end and 1.5 m lower, a
        // castle's ledge on the same tile: no seam, no passage.
        let build = |areas: &[OpenArea]| {
            let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
            b.add_open_areas(areas);
            b.add_block(
                &grid_block(40, 40),
                &[
                    strip(-48.0, 0.0, 8, 8.0, 50.0),
                    strip(17.0, 0.0, 2, 8.0, 48.5),
                ],
            );
            b.finish()
        };
        let reaches = |(g, _): &(Graph, MapStats)| {
            let (mut west, mut east) = (g.position(0), g.position(0));
            for n in 0..g.node_count() as u32 {
                let p = g.position(n);
                if p[0] < west[0] {
                    west = p;
                }
                if p[0] > east[0] {
                    east = p;
                }
            }
            g.find(west, true, [east[0], east[1]], Some(east[2]))
                .is_ok_and(|f| (f.points.last().unwrap()[0] - east[0]).abs() < 1.0)
        };
        let castle = |radius_m: f32| OpenArea {
            map: MapName::Overworld,
            at: to_point([40.0 * 256.0, 50.0, 40.0 * 256.0]),
            radius_m,
            height_m: 80.0,
            ruin: false,
        };
        // Outside any castle the land's gaps are not looked at.
        assert!(!reaches(&build(&[])));
        // Far from the ledge: still not.
        let far = OpenArea {
            at: to_point([40.0 * 256.0 + 500.0, 50.0, 40.0 * 256.0]),
            ..castle(100.0)
        };
        assert!(!reaches(&build(&[far])));
        // In the castle's area: the drop onto the ledge is joined.
        let built = build(&[castle(200.0)]);
        assert!(reaches(&built));
        assert!(built.1.drops + built.1.steps >= 1);
        // Another map's castle does not count.
        let dlc = OpenArea {
            map: MapName::Dlc,
            ..castle(200.0)
        };
        assert!(!reaches(&build(&[dlc])));
    }

    #[test]
    fn ways_listed_by_hand_join_the_nodes_nearest_their_ends() {
        // Two strips 3 m apart at the same height (a seam the meshes
        // leave), a third 10 m lower (a drop), a fourth far away.
        let build = |joins: &[Join]| {
            let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
            b.add_block(
                &grid_block(40, 40),
                &[
                    strip(-48.0, 0.0, 8, 8.0, 50.0),
                    strip(19.0, 0.0, 2, 8.0, 50.0),
                    strip(38.0, 0.0, 2, 8.0, 40.0),
                ],
            );
            b.add_joins(joins);
            b.finish()
        };
        let (plain, stats) = build(&[]);
        assert_eq!(stats.joins, 0);
        let px = |x: f32, h: f32| {
            let g = [40.0 * 256.0 + x, h, 40.0 * 256.0 + 4.0];
            to_point(g)
        };
        // The start: only the first strip within reach.
        let from = px(-44.0, 50.0);
        let to = px(50.0, 40.0);
        assert!(plain.find(from, true, [to[0], to[1]], Some(40.0)).is_err());
        let joins = [
            Join::plain(MapName::Overworld, px(15.0, 50.0), px(20.0, 50.0), true),
            Join::plain(MapName::Overworld, px(34.0, 50.0), px(39.0, 40.0), false),
            // No ground at its far end: left out.
            Join::plain(MapName::Overworld, px(34.0, 50.0), px(120.0, 50.0), true),
            // Another map's.
            Join::plain(MapName::Underground, px(15.0, 50.0), px(39.0, 40.0), true),
        ];
        let (g, stats) = build(&joins);
        assert_eq!(stats.joins, 2);
        assert_eq!(g.edge_count(), plain.edge_count() + 3);
        // Across the seam and down the drop (the seam is two edges, the
        // drop one: it is not climbed).
        let there = g.find(from, true, [to[0], to[1]], Some(40.0)).unwrap();
        assert!((there.points.last().unwrap()[2] - 40.0).abs() < 0.1);
    }

    #[test]
    fn a_way_listed_by_hand_is_cut_where_its_fall_kills_unless_it_says_how() {
        // A ledge at 50 m and ground 17 m (hurts), 25 m (kills) and 25 m
        // again under it, each strip off on its own.
        let build = |joins: &[Join]| {
            let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
            b.add_block(
                &grid_block(40, 40),
                &[
                    strip(-48.0, 0.0, 4, 8.0, 50.0),
                    strip(-48.0, 40.0, 2, 8.0, 33.0),
                    strip(-48.0, 80.0, 2, 8.0, 25.0),
                    strip(-48.0, 120.0, 2, 8.0, 25.0),
                ],
            );
            b.add_joins(joins);
            b.join_passages();
            let falls = b.falls().to_vec();
            let (g, stats) = b.finish();
            (g, stats, falls)
        };
        let px = |x: f32, z: f32, h: f32| to_point([40.0 * 256.0 + x, h, 40.0 * 256.0 + z]);
        let top = px(-44.0, 4.0, 50.0);
        let (plain, _, _) = build(&[]);
        let joins = [
            Join::plain(MapName::Overworld, top, px(-44.0, 44.0, 33.0), false),
            Join::plain(MapName::Overworld, top, px(-44.0, 84.0, 25.0), false),
            Join {
                via: "by the hanging pots",
                ..Join::plain(MapName::Overworld, top, px(-44.0, 124.0, 25.0), false)
            },
        ];
        let (g, stats, falls) = build(&joins);
        assert_eq!(falls[2].via, joins[2].via);
        assert_eq!(falls[2].landing, Some(joins[2].to));
        // The hurting one and the staged one are edges, the deadly one not.
        assert_eq!(g.edge_count(), plain.edge_count() + 2);
        assert_eq!(
            (stats.falls_hurt, stats.falls_cut, stats.falls_staged),
            (1, 1, 1)
        );
        let kinds: Vec<(&str, bool, i32)> = falls
            .iter()
            .map(|f| (f.kind.as_str(), f.cut, f.depth_m.round() as i32))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("hand", false, 17),
                ("hand", true, 25),
                ("staged", false, 25)
            ]
        );
        let to = |z: f32, h: f32| {
            let p = px(-44.0, z, h);
            g.find(top, true, [p[0], p[1]], Some(h))
        };
        assert!(to(44.0, 33.0).is_ok());
        assert!(to(84.0, 25.0).is_err());
        assert!(to(124.0, 25.0).is_ok());
    }

    #[test]
    fn a_jump_listed_by_hand_keeps_its_kind_and_a_tall_ladder_is_no_fall() {
        let px = |x: f32, z: f32, h: f32| to_point([40.0 * 256.0 + x, h, 40.0 * 256.0 + z]);
        let top = px(-44.0, 4.0, 50.0);
        let by = |kind, to, two_way| Join {
            kind,
            via: "over the rail",
            ..Join::plain(MapName::Overworld, top, to, two_way)
        };
        let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
        b.add_block(
            &grid_block(40, 40),
            &[
                strip(-48.0, 0.0, 4, 8.0, 50.0),
                strip(-48.0, 40.0, 2, 8.0, 44.0),
                strip(-48.0, 80.0, 2, 8.0, 25.0),
                strip(-48.0, 120.0, 2, 8.0, 5.0),
            ],
        );
        b.add_joins(&[
            by(fall::JUMP, px(-44.0, 44.0, 44.0), false),
            by(fall::LEDGE, px(-44.0, 84.0, 25.0), false),
            by("ladder", px(-44.0, 124.0, 5.0), true),
        ]);
        b.join_passages();
        // A deadly one is cut whatever it says.
        let falls: Vec<_> = b.falls().iter().map(|f| (f.kind.clone(), f.cut)).collect();
        assert_eq!(falls, [("jump".to_string(), false), ("hand".into(), true)]);
        assert!(b.falls()[0].checked() && !b.falls()[1].checked());
        let (foot, head) = (b.climbs()[0].from, b.climbs()[0].to);
        let g = b.finish().0;
        assert_eq!((g.position(foot)[2], g.position(head)[2]), (5.0, 50.0));
        assert!(g.edges(foot).contains(&head) && g.edges(head).contains(&foot));
    }

    #[test]
    fn faces_of_a_cell_make_one_node() {
        let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
        // 16 squares of 2 m: 32 m, four cells of 8 m.
        b.add_block(&grid_block(42, 36), &[strip(0.0, 0.0, 16, 2.0, 5.0)]);
        let (g, stats) = b.finish();
        assert_eq!(stats.faces, 16);
        assert_eq!(g.node_count(), 4);
        // A chain: 3 links, both ways.
        assert_eq!(g.edge_count(), 6);
        // Nodes lie on face centres, on the map image (block 42, 36: its
        // centre is pixel (14·256 + 128, 28·256 + 128)).
        let p = g.position(0);
        assert!((p[2] - 5.0).abs() < 1e-3);
        assert!((p[0] - (14.0 * 256.0 + 128.0 + 3.0)).abs() < 1.01, "{p:?}");
    }

    #[test]
    fn user_edges_one_way_and_the_blocked_direction_dropped() {
        let mut b = MapGraphBuilder::new(MapName::Overworld, 1.0);
        b.add_block(&grid_block(42, 36), &[mesh(&two_squares())]);
        let (g, _) = b.finish();
        // Cells of 1 m: each square its own node; joined both ways by the
        // shared edge anyway. The user edge back (blocked) adds nothing.
        assert_eq!(g.node_count(), 2);
        assert_eq!(g.edge_count(), 2);
        let f = g.find(
            g.position(0),
            true,
            [g.position(1)[0], g.position(1)[1]],
            None,
        );
        assert!(f.is_ok());
    }

    #[test]
    fn a_ledge_only_enemies_leap_is_told_from_a_step() {
        // Two squares `rise` metres apart in height, joined by user edges
        // both ways.
        let edges = |rise: f32, grid: bool, castle: bool, ruin: bool| {
            let square = |x: f32, y: f32| {
                [
                    [x, y, 0.0],
                    [x + 4.0, y, 0.0],
                    [x + 4.0, y, 4.0],
                    [x, y, 4.0],
                ]
            };
            let verts = [square(0.0, 0.0), square(5.0, rise)].concat();
            let face = |v: u32, to: u32| TestFace {
                verts: vec![v, v + 1, v + 2, v + 3],
                across: vec![None; 4],
                user: vec![(to, 4)],
            };
            let m = mesh(&navmesh_hkx(&verts, &[face(0, 1), face(4, 0)]));
            let at = Placement {
                grid,
                ..grid_block(42, 36)
            };
            let mut b = MapGraphBuilder::new(MapName::Overworld, 1.0);
            if castle || ruin {
                b.add_open_areas(&[OpenArea {
                    map: MapName::Overworld,
                    at: to_point(at.offset),
                    radius_m: 30.,
                    height_m: 30.,
                    ruin,
                }]);
            }
            b.add_block(&at, &[m]);
            let leaps = b.leaps().to_vec();
            let built = b.castle_climbs.clone();
            let (g, _) = b.finish();
            let high = (0..2).find(|&n| g.position(n)[2] > 0.5).unwrap();
            let low = 1 - high;
            if grid && castle && rise > MAX_CLIMB_M {
                assert_eq!(built, HashSet::from([(low, high)]));
            } else {
                assert!(built.is_empty());
            }
            (
                g.edges(low).contains(&high),
                g.edges(high).contains(&low),
                leaps == [(low, high)],
            )
        };
        assert_eq!(edges(1.0, false, false, false), (true, true, false));
        assert_eq!(edges(2.6, false, false, false), (true, true, true));
        assert_eq!(edges(2.6, true, false, false), (true, true, false));
        assert_eq!(edges(6.0, true, false, false), (true, true, true));
        assert_eq!(edges(3.0, true, true, false), (true, true, true));
        assert_eq!(edges(6.0, true, true, false), (true, true, true));
        assert_eq!(edges(3.0, true, false, true), (true, true, true));
    }

    #[test]
    fn blocks_are_stitched_at_their_borders() {
        let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
        // Block 42 ends at its east border (+128); block 43 starts at its
        // west border (−128), with a slightly different subdivision.
        b.add_block(&grid_block(42, 36), &[strip(96.0, 0.0, 8, 4.0, 0.0)]);
        b.add_block(&grid_block(43, 36), &[strip(-128.0, 0.0, 10, 3.2, 0.3)]);
        let (g, stats) = b.finish();
        assert!(stats.seams >= 1, "{stats:?}");
        let from = g.position(0);
        let last = g.position(g.node_count() as u32 - 1);
        let f = g.find(from, true, [last[0], last[1]], None).unwrap();
        assert!(f.length_m > 50.0);
        // Not at another height: no seam.
        let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
        b.add_block(&grid_block(42, 36), &[strip(96.0, 0.0, 8, 4.0, 0.0)]);
        b.add_block(&grid_block(43, 36), &[strip(-128.0, 0.0, 10, 3.2, 5.0)]);
        assert_eq!(b.finish().1.seams, 0);
        // Not on the border: blocks never meet.
        let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
        b.add_block(&grid_block(42, 36), &[strip(0.0, 0.0, 8, 4.0, 0.0)]);
        b.add_block(&grid_block(43, 36), &[strip(-128.0, 0.0, 10, 3.2, 0.0)]);
        assert_eq!(b.finish().1.seams, 0);
    }

    #[test]
    fn a_legacy_dungeon_lying_on_the_land_joins_it_where_their_faces_overlap() {
        // The land: block 42, local x −124..−24 (a strip of 2 m squares,
        // its west end out of the path start's reach of the dungeon).
        // The dungeon's frame puts its strip over the land's last 10 m
        // (no shared border edge), 0.4 m higher; then 20 m beyond it.
        let dungeon = |dy: f32| Placement {
            block: BlockId::from_parts(10, 0, 0, 0),
            offset: [42.0 * 256.0 - 34.0, dy, 36.0 * 256.0 + 0.5],
            grid: false,
        };
        let build = |dy: f32| {
            let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
            b.add_block(&dungeon(dy), &[strip(0.0, 0.0, 15, 2.0, 0.0)]);
            b.add_block(&grid_block(42, 36), &[strip(-124.0, 0.0, 50, 2.0, 0.0)]);
            b.finish()
        };
        let (g, stats) = build(0.4);
        assert!(stats.overlaps >= 1, "{stats:?}");
        assert_eq!(stats.seams, 0, "{stats:?}");
        let west = (0..g.node_count() as u32)
            .map(|n| g.position(n))
            .min_by(|a, b| a[0].total_cmp(&b[0]))
            .unwrap();
        let east = (0..g.node_count() as u32)
            .map(|n| g.position(n))
            .max_by(|a, b| a[0].total_cmp(&b[0]))
            .unwrap();
        let f = g.find(west, true, [east[0], east[1]], None).unwrap();
        assert!(f.length_m > 110.0, "{}", f.length_m);
        // A floor 3 m above the land (a bridge, a storey): not the same ground.
        let (g, stats) = build(3.0);
        assert_eq!(stats.overlaps, 0, "{stats:?}");
        // The path ends on the land, short of the dungeon's far end.
        if let Ok(f) = g.find(west, true, [east[0], east[1]], None) {
            let end = f.points.last().unwrap();
            assert!(east[0] - end[0] > 10.0, "{end:?} {east:?}");
        }
    }

    #[test]
    fn passages_join_the_pieces_around_them() {
        // Two strips of twenty 2 m squares (cells of 1 m: a node each),
        // 4 m apart along x; `upper` lifts the second one.
        let at = |x: f32, y: f32| [42.0 * 256.0 + x, y, 36.0 * 256.0 + 1.0];
        let build = |upper: f32, second: usize, passages: &[Passage]| {
            let mut b = MapGraphBuilder::new(MapName::Overworld, 1.0);
            b.add_block(
                &grid_block(42, 36),
                &[
                    strip(0.0, 0.0, 20, 2.0, 0.0),
                    strip(44.0, 0.0, second, 2.0, upper),
                ],
            );
            b.add_passages(passages);
            b.finish()
        };
        let reaches = |(g, _): &(Graph, MapStats)| {
            let east = (0..g.node_count() as u32)
                .map(|n| g.position(n))
                .max_by(|a, b| a[0].total_cmp(&b[0]))
                .unwrap();
            g.find(g.position(0), true, [east[0], east[1]], None)
                .is_ok_and(|f| (f.points.last().unwrap()[0] - east[0]).abs() < 1.0)
        };
        let fog = |x: f32, y: f32| Passage {
            entity: 0,
            activation_flag: None,
            map: MapName::Overworld,
            kind: PassageKind::Fog,
            at: at(x, y),
            free: false,
            hand: None,
        };
        assert!(!reaches(&build(0.0, 20, &[])));
        // A fog gate in the gap joins them, once.
        let built = build(0.0, 20, &[fog(42.0, 0.0)]);
        assert!(reaches(&built));
        assert_eq!(built.1.passages.get("fog"), Some(&1));
        // Not one of another map, nor one 5 m above the floor, nor one
        // 10 m away.
        let dlc = Passage {
            map: MapName::Dlc,
            ..fog(42.0, 0.0)
        };
        assert!(!reaches(&build(0.0, 20, &[dlc])));
        assert!(!reaches(&build(0.0, 20, &[fog(42.0, 5.0)])));
        assert!(!reaches(&build(0.0, 20, &[fog(52.0 + 10.0, 0.0)])));
        // A piece of a few nodes (a table top) is left out.
        assert!(!reaches(&build(0.0, 5, &[fog(42.0, 0.0)])));
        // A ladder joins the floor 10 m up; a doorway's passage would not.
        let ladder = Passage {
            kind: PassageKind::Ladder,
            ..fog(42.0, 0.0)
        };
        assert!(reaches(&build(10.0, 20, &[ladder])));
        assert!(!reaches(&build(10.0, 20, &[fog(42.0, 0.0)])));
        // What is known of a passage goes into its gate (stage 67).
        static KNOWN: HandState = HandState {
            entity: 7,
            kind: GateKind::Boss,
            flag: 70,
            text: "closed",
            source: "event 1",
        };
        let gate = |p: Passage| build(0.0, 20, &[p]).0.gates().gates[0].clone();
        let plain = gate(fog(42.0, 0.0));
        assert!(!plain.free && plain.flags.is_empty() && plain.kind == GateKind::Scripted);
        assert!(
            gate(Passage {
                free: true,
                ..fog(42.0, 0.0)
            })
            .free
        );
        let hand = gate(Passage {
            hand: Some(&KNOWN),
            ..fog(42.0, 0.0)
        });
        assert!(hand.hand && !hand.free && hand.kind == GateKind::Boss);
        assert_eq!(
            (hand.flags.as_slice(), hand.text.as_str()),
            (&[70][..], "closed")
        );
        // A flag found by the readers goes before "always open".
        let door = gate(Passage {
            kind: PassageKind::Door,
            activation_flag: Some(9),
            free: true,
            ..fog(42.0, 0.0)
        });
        assert!(!door.free && door.flags == [9]);
        // A ladder up to a ledge of a few nodes (a tower's top): left out
        // on the land, kept in an open world's castle (stage 50e).
        let ladder = [ladder];
        let castle = |x: f32| {
            let mut b = MapGraphBuilder::new(MapName::Overworld, 1.0);
            b.add_open_areas(&[OpenArea {
                map: MapName::Overworld,
                at: to_point(at(x, 0.0)),
                radius_m: 60.0,
                height_m: 80.0,
                ruin: false,
            }]);
            b.add_block(
                &grid_block(42, 36),
                &[
                    strip(0.0, 0.0, 20, 2.0, 0.0),
                    strip(44.0, 0.0, 3, 2.0, 10.0),
                ],
            );
            b.add_passages(&ladder);
            b.finish()
        };
        let up = |(g, _): &(Graph, MapStats)| {
            let ends = |east: bool| {
                (0..g.node_count() as u32)
                    .map(|n| g.position(n))
                    .max_by(|a, b| {
                        let o = a[0].total_cmp(&b[0]);
                        if east { o } else { o.reverse() }
                    })
                    .unwrap()
            };
            let (west, east) = (ends(false), ends(true));
            g.find(west, true, [east[0], east[1]], Some(east[2]))
                .is_ok_and(|f| (f.points.last().unwrap()[0] - east[0]).abs() < 1.0)
        };
        assert!(!up(&build(10.0, 3, &ladder)));
        assert!(up(&castle(40.0)));
        assert!(!up(&castle(400.0)));
    }

    #[test]
    fn by_face_a_passage_and_a_way_join_the_ground_at_them_in_wide_cells() {
        // Two strips of 2 m squares with 4 m between them at x 30..34, in
        // cells of 16 m: the nodes of the cells at the gap lie 9 m from
        // its middle, their faces 3 m.
        let at = |x: f32| [42.0 * 256.0 + x, 0.0, 36.0 * 256.0 + 1.0];
        let build = |by_face: bool, passages: &[Passage], joins: &[Join]| {
            let mut b = MapGraphBuilder::new(MapName::Dlc, 16.0);
            b.passages_by_face(by_face);
            b.add_passages(passages);
            b.add_joins(joins);
            b.add_block(
                &grid_block(42, 36),
                &[
                    strip(-370.0, 0.0, 200, 2.0, 0.0),
                    strip(34.0, 0.0, 200, 2.0, 0.0),
                ],
            );
            b.finish()
        };
        let reaches = |(g, _): &(Graph, MapStats)| {
            let (mut west, mut east) = (g.position(0), g.position(0));
            for n in 0..g.node_count() as u32 {
                let p = g.position(n);
                if p[0] < west[0] {
                    west = p;
                }
                if p[0] > east[0] {
                    east = p;
                }
            }
            g.find(west, true, [east[0], east[1]], None)
                .is_ok_and(|f| (f.points.last().unwrap()[0] - east[0]).abs() < 1.0)
        };
        let fog = [Passage {
            entity: 0,
            activation_flag: None,
            map: MapName::Dlc,
            kind: PassageKind::Fog,
            at: at(32.0),
            free: false,
            hand: None,
        }];
        assert!(!reaches(&build(true, &[], &[])));
        assert!(!reaches(&build(false, &fog, &[])));
        let built = build(true, &fog, &[]);
        assert!(reaches(&built));
        assert_eq!(built.1.passages.get("fog"), Some(&1));
        // A way listed by hand with its ends on the two last faces: by
        // node both ends are nearest the same node or none (left out),
        // by face each end has the node of its face.
        let way = [Join::plain(
            MapName::Dlc,
            to_point(at(29.0)),
            to_point(at(35.0)),
            true,
        )];
        let built = build(true, &[], &way);
        assert_eq!(built.1.joins, 1);
        assert!(reaches(&built));
        assert!(built.1.joins_off.is_empty());
        assert!(built.1.joins_dead.is_empty());
        // By node the ends land on the nodes 9 m from them: reported.
        let built = build(false, &[], &way);
        assert_eq!(built.1.joins_off.len(), 1, "{:?}", built.1.joins_off);
        // A way whose two ends find the same node joins nothing.
        let same = [Join::plain(
            MapName::Dlc,
            to_point(at(35.0)),
            to_point(at(35.5)),
            true,
        )];
        let built = build(true, &[], &same);
        assert_eq!(built.1.joins_dead.len(), 1, "{:?}", built.1.joins_dead);
    }

    #[test]
    fn a_legacy_dungeon_joins_the_land_around_it_and_its_pieces_join() {
        let mut b = MapGraphBuilder::new(MapName::Overworld, 8.0);
        // The dungeon's frame is 1000 m east of block 42's; two pieces
        // that meet at local x = 10, the second running on to x = 30.
        let dungeon = Placement {
            block: BlockId::from_parts(10, 0, 0, 0),
            offset: [42.0 * 256.0 + 1000.0, 0.0, 36.0 * 256.0],
            grid: false,
        };
        b.add_block(
            &dungeon,
            &[strip(0.0, 0.0, 5, 2.0, 0.0), strip(10.0, 0.0, 10, 2.0, 0.0)],
        );
        // The land: in block 46 (offset 46·256 = 42·256 + 1024), from local
        // x = −24 (global 42·256 + 1000 + 0) westward... it ends where the
        // dungeon starts: global x 42·256 + 1000 is local −24 of block 46.
        b.add_block(&grid_block(46, 36), &[strip(-64.0, 0.0, 20, 2.0, 0.0)]);
        let (g, stats) = b.finish();
        assert!(stats.seams >= 2, "{stats:?}");
        // From the land's west end to the dungeon's far end.
        let land_start = (0..g.node_count() as u32)
            .map(|n| g.position(n))
            .min_by(|a, b| a[0].total_cmp(&b[0]))
            .unwrap();
        let far = (0..g.node_count() as u32)
            .map(|n| g.position(n))
            .max_by(|a, b| a[0].total_cmp(&b[0]))
            .unwrap();
        let f = g.find(land_start, true, [far[0], far[1]], None).unwrap();
        assert!(f.length_m > 60.0 && f.length_m < 80.0, "{}", f.length_m);
    }

    #[test]
    fn a_legacy_dungeons_meshes_join_at_steps_and_drops_between_them() {
        // Stage 50b: three meshes of a castle whose borders do not meet:
        // a hall (x 0..20, 5 m up), a room a step up beyond a 1 m gap
        // (x 21..41, 5.6 m), and a yard 5 m under the hall's west end
        // beyond a 1 m gap (x −21..−1, 0 m).
        let mut b = MapGraphBuilder::new(MapName::Overworld, 2.0);
        let castle = Placement {
            block: BlockId::from_parts(10, 0, 0, 0),
            offset: [42.0 * 256.0, 0.0, 36.0 * 256.0],
            grid: false,
        };
        b.add_block(
            &castle,
            &[
                strip(0.0, 0.0, 10, 2.0, 5.0),
                strip(21.0, 0.0, 10, 2.0, 5.6),
                strip(-21.0, 0.0, 10, 2.0, 0.0),
            ],
        );
        let (g, stats) = b.finish();
        assert!(stats.steps >= 1 && stats.drops >= 1, "{stats:?}");
        let at = |x: f32| {
            let n = (0..g.node_count() as u32)
                .min_by(|&a, &b| {
                    let d = |n: u32| (g.position(n)[0] - (42.0 * 256.0 + x)).abs();
                    d(a).total_cmp(&d(b))
                })
                .unwrap();
            g.position(n)
        };
        let (hall, room, yard) = (at(10.0), at(31.0), at(-11.0));
        let go = |a: [f32; 3], b: [f32; 3]| g.find(a, true, [b[0], b[1]], Some(b[2]));
        // The step: both ways.
        assert!(go(hall, room).is_ok() && go(room, hall).is_ok());
        // The drop: down only (an edge from the hall to the yard, none
        // back up).
        assert!(go(hall, yard).is_ok());
        let up = |a: u32, b: u32| g.position(a)[2] < 1.0 && g.position(b)[2] > 4.0;
        let edges = |up_: &dyn Fn(u32, u32) -> bool| {
            (0..g.node_count() as u32).any(|a| g.edges(a).any(|b| up_(a, b)))
        };
        assert!(edges(&|a, b| up(b, a)));
        assert!(!edges(&up));
    }

    #[test]
    fn a_ladder_the_scripts_name_reaches_as_far_as_a_ladder() {
        // A floor at 0 m with the ladder's asset on it, a ledge 30 m
        // below it and ground 100 m below it, all under the asset.
        assert_eq!(
            reach_of(PassageKind::ScriptLadder),
            (SHAFT_R, LADDER_UP, LADDER_UP)
        );
        let build = |kind: PassageKind| {
            let mut b = MapGraphBuilder::new(MapName::Overworld, 1.0);
            b.add_block(
                &grid_block(42, 36),
                &[
                    strip(0.0, 0.0, 30, 2.0, 0.0),
                    strip(0.0, 0.0, 30, 2.0, -30.0),
                    strip(0.0, 0.0, 30, 2.0, -100.0),
                ],
            );
            b.add_passages(&[Passage {
                entity: 0,
                activation_flag: None,
                map: MapName::Overworld,
                kind,
                at: [42.0 * 256.0 + 1.0, 0.0, 36.0 * 256.0 + 1.0],
                free: false,
                hand: None,
            }]);
            b.finish().0
        };
        let joined = |g: &Graph, low: f32| {
            (0..g.node_count() as u32).any(|a| {
                g.position(a)[2] > -1.0 && g.edges(a).any(|b| (g.position(b)[2] - low).abs() < 1.0)
            })
        };
        let g = build(PassageKind::ScriptLadder);
        assert!(joined(&g, -30.0));
        assert!(!joined(&g, -100.0));
        // A lift reaches the ground far below.
        let g = build(PassageKind::Lift);
        assert!(joined(&g, -100.0) || joined(&g, -30.0));
    }

    #[test]
    fn the_plan_places_grid_blocks_and_converted_dungeons() {
        let mapper = WorldMapper::new(vec![LegacyConv {
            src: (10, 0, 0),
            src_pos: [0.0, 0.0, 0.0],
            dst: (60, 39, 39),
            dst_pos: [387.383, 273.608, -282.331],
        }]);
        let p = plan(&mapper, false);
        assert!(p.iter().all(|p| p.0 != MapName::Dlc));
        // Both states of the capital are placed (stage 57): the world
        // state picks one, flag 300.
        let leyndell = |b: u8| LegacyConv {
            src: (11, b, 0),
            src_pos: [0.0; 3],
            dst: (60, 45, 52),
            dst_pos: [0.0; 3],
        };
        let both = WorldMapper::new(vec![leyndell(0), leyndell(5)]);
        let names: Vec<String> = plan(&both, false)
            .into_iter()
            .filter(|p| !p.2.grid)
            .map(|p| p.1)
            .collect();
        assert_eq!(
            names,
            [
                "/map/m11/m11_00_00_00/m11_00_00_00.nvmhktbnd.dcx",
                "/map/m11/m11_05_00_00/m11_05_00_00.nvmhktbnd.dcx"
            ]
        );
        // Stormveil first (legacy before grid), then 100 × 100 candidates.
        assert_eq!(p[0].1, "/map/m10/m10_00_00_00/m10_00_00_00.nvmhktbnd.dcx");
        assert!((p[0].2.offset[0] - (39.0 * 256.0 + 387.383)).abs() < 1e-2);
        assert_eq!(p.len(), 1 + 100 * 100);
        assert_eq!(plan(&mapper, true).len(), 1 + 2 * 100 * 100);
    }

    #[test]
    fn seams_need_parallel_overlapping_edges() {
        let s = |a: [f32; 3], b: [f32; 3]| Seg {
            a,
            b,
            node: 0,
            owner: 0,
        };
        let p = s([0.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        assert!(seam(&p, &s([1.0, 0.1, 0.1], [3.0, 0.0, 0.1])));
        assert!(seam(&p, &s([3.0, 0.0, 0.0], [5.0, 0.0, 0.0])));
        assert!(!seam(&p, &s([4.0, 0.0, 0.0], [6.0, 0.0, 0.0])));
        assert!(!seam(&p, &s([1.0, 0.0, 1.0], [3.0, 0.0, 1.0])));
        assert!(!seam(&p, &s([2.0, 0.0, -1.0], [2.0, 0.0, 1.0])));
        assert!(!seam(&p, &s([1.0, 2.0, 0.0], [3.0, 2.0, 0.0])));
    }

    /// Research D's proof (docs/navigation-research.md): from the Church of
    /// Elleh grace, 309 m north up the road (277 m straight) and 426 m east
    /// into the Mistwood (372 m straight), over the full face graph. The
    /// coarse graph must come close. Needs the five extracted binders in
    /// `CODEX_NAVMESH_DIR` (scratch only, never in the repo).
    #[test]
    fn elleh_proof_if_given() {
        let Some(dir) = std::env::var_os("CODEX_NAVMESH_DIR") else {
            return;
        };
        let dir = PathBuf::from(dir);
        let started = Instant::now();
        let cell = std::env::var("CODEX_CELL_M")
            .ok()
            .and_then(|c| c.parse().ok())
            .unwrap_or(CELL_M);
        let mut b = MapGraphBuilder::new(MapName::Overworld, cell);
        for (x, z) in [(42, 36), (43, 36), (41, 36), (42, 37), (42, 35)] {
            let name = format!("m60_{x}_{z}_00");
            let bnd = std::fs::read(dir.join(format!("m60/{name}/{name}.nvmhktbnd.dcx"))).unwrap();
            let meshes: Vec<NavMesh> = read_binder(&bnd)
                .unwrap()
                .into_iter()
                .map(|m| m.1)
                .collect();
            b.add_block(&grid_block(x, z), &meshes);
        }
        let (g, stats) = b.finish();
        let built = started.elapsed();
        let px = |gx: f32, gz: f32| [gx - (28.0 * 256.0 - 128.0), (64.0 * 256.0 + 128.0) - gz];
        let start = px(42.0 * 256.0 - 41.0, 36.0 * 256.0 + 79.0);
        let east = px(43.0 * 256.0 + 60.0, 36.0 * 256.0 - 20.0);
        let north = px(42.0 * 256.0 + 20.0, 37.0 * 256.0 + 90.0);
        let from = [start[0], start[1], 120.0];
        let t = Instant::now();
        let e = g.find(from, true, east, None).unwrap();
        let n = g.find(from, true, north, None).unwrap();
        let searched = t.elapsed();
        let bytes = g.to_bytes().len();
        eprintln!(
            "elleh: {stats:?}, {bytes} bytes, built in {built:?}; east {:.0} m ({} points), \
             north {:.0} m ({} points), both in {searched:?}",
            e.length_m,
            e.points.len(),
            n.length_m,
            n.points.len()
        );
        if let Some(out) = std::env::var_os("CODEX_PATH_DUMP") {
            let json = serde_json::json!({"east": e.points, "north": n.points});
            std::fs::write(out, json.to_string()).unwrap();
        }
        assert!(stats.seams > 50, "{stats:?}");
        assert!(
            (e.length_m - 426.0).abs() < 0.12 * 426.0,
            "east {}",
            e.length_m
        );
        assert!(
            (n.length_m - 309.0).abs() < 0.12 * 309.0,
            "north {}",
            n.length_m
        );
    }
}
