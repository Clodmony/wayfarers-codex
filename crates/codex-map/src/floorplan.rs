//! Floor plans of the small dungeons (caves, catacombs, tunnels, hero's
//! graves, gaols, forges), drawn from their navmeshes: the game has no map
//! of them.
//!
//! - **The floor.** Every navmesh face of the dungeon's block, seen from
//!   above, on the pixel grid of its map (one pixel per metre, x east, y
//!   south) with its height, like the walking-path graph places it.
//! - **Floors.** Where parts of a dungeon lie over each other (a catacomb's
//!   hall under the corridor it is reached from, a tunnel winding down
//!   under itself), they are split into floors, so that nothing on one
//!   floor hides anything else on it ([`split`]):
//!   1. the faces are laid on a grid of [`CELL_M`]; in each cell the
//!      heights of the faces there fall into layers more than
//!      [`CLEAR_M`] apart. A cell with two layers or more is *stacked*:
//!      its lowest layer's faces must go below the others;
//!   2. if more than [`MIN_STACK_M2`] is stacked, the faces are cut in two
//!      along the shortest border between the lower and the upper ones (a
//!      minimum cut of the faces' graph, its edges weighted by how long
//!      the faces' shared border is): the cut falls in the narrowest place
//!      between them, a stair or a doorway, never through a hall;
//!   3. each half is split again while it still has stacks, and floors
//!      that no longer stack are put together again ([`merge`]).
//!
//!   A dungeon with nothing stacked is one floor, whatever its heights.
//!   Floors are numbered from the top (0 is the highest).
//! - **Ways between floors**: where faces of two floors touch (a stair), a
//!   ledge's drop from one floor onto another, and the lifts and ladders
//!   the layouts place ([`FloorLink`]).
//! - **Pictures** ([`render`]): one per floor, the same bounds for all
//!   floors of a dungeon. The floor coloured by height (deep blue low,
//!   sand high) with a light from the north-west, the walls as a light
//!   line, the other floors faintly beneath. Transparent elsewhere: the
//!   page draws them over a plain background and its own markers on top.
//! - **Which floor a point is on** ([`FloorGrid`]): per floor, the floor's
//!   height in cells of [`GRID_M`]; a point is on the floor whose ground
//!   lies nearest under its feet.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

use codex_core::coords::{BlockId, MapName, WorldMapper};
use codex_core::kept::Unread;
use codex_core::paths::LinkKind;
use serde::{Deserialize, Serialize};

use crate::mods::ModFiles;
use crate::navmesh::NavMesh;
use crate::pathgraph::{Join, Layouts, Navmeshes, Placement, ReadPassages, to_point};
use crate::{Decompress, Result};

/// Bumped when the files change meaning, to force a rebuild.
pub const PLANS_FORMAT: u32 = 1;
/// What is drawn and how the floors are split: a new one rebuilds the
/// plans even when the file format is the same. (Stage 47, the
/// dungeons' hand-made ways and their marks: 4. Stage 50, more of those
/// ways: 5. Stage 50b, the shared events' lifts and ladders on every
/// map: 6. Stage 50c, a block's quarter meshes read too: 7. Stage 61, no
/// deadly falls: 8. Plans up to 0.5.7 may lack the doors and lifts of a
/// layout that could not be read, without saying so: 9.)
pub const PLANS_PLAN: u32 = 9;
/// The plans' folder in the data folder.
pub const PLANS_DIR: &str = "dungeons";
/// Its index.
pub const PLANS_INDEX: &str = "plans.json";

/// The grid the stacks are looked for in (metres).
pub const CELL_M: f32 = 1.0;
/// Two faces over each other with more than this between them are on
/// different floors (metres: more than a character's height and a step).
pub const CLEAR_M: f32 = 3.0;
/// Stacked less than this (m²), the dungeon is not split: a bridge over a
/// corridor, a ledge over a passage, a beam.
pub const MIN_STACK_M2: f32 = 60.0;
/// How often a part is split again at most.
const MAX_DEPTH: u32 = 5;
/// Two meshes' border edges this close (across, and in height) are a step
/// between their faces: one floor goes on over them.
const STEP_ACROSS_M: f32 = 2.0;
const STEP_HEIGHT_M: f32 = 1.2;
/// Within one mesh, pieces whose borders lie this near (and within
/// [`STEP_HEIGHT_M`]) are joined too: a mesh's own cut, a seam the
/// player steps over.
const SAME_MESH_STEP_M: f32 = 0.5;
/// A ledge's drop onto a lower floor: how far out, how far down.
const DROP_ACROSS_M: f32 = 2.2;
const DROP_MIN_M: f32 = 1.2;
const DROP_MAX_M: f32 = 12.0;
/// Longer falls (a chasm, a shaft), and falls landing farther out than a
/// drop, are ways only where nothing else leads to the ground below
/// ([`Ways`]); up to this deep (metres): a metre short of a deadly fall
/// (stage 61, `codex_core::fall`; it was 400 m).
const LONG_DROP_MAX_M: f32 = codex_core::fall::KILLS_FROM_M - 1.0;
/// How far out from the ledge such a fall may land (metres).
const LONG_DROP_ACROSS_M: f32 = 7.0;
/// Marks of one kind between the same two floors closer than this are one.
const LINK_MERGE_M: f32 = 10.0;
/// The cells of a floor's height grid (metres).
pub const GRID_M: f32 = 2.0;
/// A point is on a floor whose ground lies at most this far under its feet,
/// or this far over them (a step up, the grid's coarseness).
pub const ON_FLOOR_BELOW_M: f32 = 4.0;
pub const ON_FLOOR_ABOVE_M: f32 = 2.0;
/// The pictures: metres per pixel, and the longest side.
pub const RES_M: f32 = 0.25;
pub const MAX_PX: usize = 2048;
/// Gaps between the meshes of a dungeon closed in the picture (metres).
const CLOSE_M: f32 = 0.75;
/// The walls' width in the picture (metres).
const WALL_M: f32 = 0.35;
/// Room around the floors in the picture (metres).
const MARGIN_M: f32 = 6.0;

/// One face of a dungeon's navmesh, on its map: pixel x, pixel y, height
/// per corner.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanFace {
    pub pts: Vec<[f32; 3]>,
}

impl PlanFace {
    fn centre(&self) -> [f32; 3] {
        let n = self.pts.len().max(1) as f32;
        let mut c = [0.0; 3];
        for p in &self.pts {
            for k in 0..3 {
                c[k] += p[k];
            }
        }
        [c[0] / n, c[1] / n, c[2] / n]
    }

    /// Area seen from above (m²).
    fn area(&self) -> f32 {
        let mut a = 0.0;
        for i in 0..self.pts.len() {
            let (p, q) = (self.pts[i], self.pts[(i + 1) % self.pts.len()]);
            a += p[0] * q[1] - q[0] * p[1];
        }
        a.abs() / 2.0
    }

    fn bbox(&self) -> [f32; 4] {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in &self.pts {
            b[0] = b[0].min(p[0]);
            b[1] = b[1].min(p[1]);
            b[2] = b[2].max(p[0]);
            b[3] = b[3].max(p[1]);
        }
        b
    }

    /// The face's plane: height = `h0 + gx·(x − x0) + gy·(y − y0)`.
    fn plane(&self) -> [f32; 5] {
        let c = self.centre();
        // Newell's normal.
        let mut n = [0.0f32; 3];
        for i in 0..self.pts.len() {
            let (p, q) = (self.pts[i], self.pts[(i + 1) % self.pts.len()]);
            n[0] += (p[1] - q[1]) * (p[2] + q[2]);
            n[1] += (p[2] - q[2]) * (p[0] + q[0]);
            n[2] += (p[0] - q[0]) * (p[1] + q[1]);
        }
        if n[2].abs() < 1e-6 {
            return [c[0], c[1], c[2], 0.0, 0.0];
        }
        // The gradient, kept within a steep stair's (a face standing
        // nearly upright gives no sensible plane).
        let gx = (-n[0] / n[2]).clamp(-3.0, 3.0);
        let gy = (-n[1] / n[2]).clamp(-3.0, 3.0);
        [c[0], c[1], c[2], gx, gy]
    }

    fn contains(&self, x: f32, y: f32) -> bool {
        let mut inside = false;
        let n = self.pts.len();
        let mut j = n - 1;
        for i in 0..n {
            let (a, b) = (self.pts[i], self.pts[j]);
            if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
                inside = !inside;
            }
            j = i;
        }
        inside
    }
}

fn plane_at(pl: &[f32; 5], x: f32, y: f32) -> f32 {
    pl[2] + pl[3] * (x - pl[0]) + pl[4] * (y - pl[1])
}

/// A dungeon's faces and how they join.
#[derive(Clone, Debug, Default)]
pub struct DungeonMesh {
    pub faces: Vec<PlanFace>,
    /// Faces that join (a shared edge, or a step between two meshes), with
    /// how long their shared border is (metres).
    pub adj: Vec<(u32, u32, f32)>,
    /// A ledge's edge over a lower face: from, to, where (pixel, height).
    pub drops: Vec<(u32, u32, [f32; 3])>,
    /// The same, falls deeper than [`DROP_MAX_M`]: not for splitting.
    pub long_drops: Vec<(u32, u32, [f32; 3])>,
}

/// A border edge: its face, its ends.
#[derive(Clone, Copy)]
struct Border {
    face: u32,
    mesh: u32,
    a: [f32; 3],
    b: [f32; 3],
}

impl DungeonMesh {
    /// The faces of a dungeon's navmeshes, placed where the graph places
    /// its block.
    pub fn of_block(at: &Placement, meshes: &[NavMesh]) -> DungeonMesh {
        let mut faces = Vec::new();
        let mut adj = Vec::new();
        let mut borders = Vec::new();
        for (mi, m) in meshes.iter().enumerate() {
            let base = faces.len() as u32;
            let point = |v: [f32; 3]| {
                to_point([
                    v[0] + at.offset[0],
                    v[1] + at.offset[1],
                    v[2] + at.offset[2],
                ])
            };
            for f in 0..m.faces.len() {
                let edges = m.face_edges(f);
                let pts: Vec<[f32; 3]> = edges
                    .iter()
                    .filter_map(|e| m.vertices.get(e.a as usize).map(|v| point(*v)))
                    .collect();
                for e in edges {
                    let (Some(a), Some(b)) =
                        (m.vertices.get(e.a as usize), m.vertices.get(e.b as usize))
                    else {
                        continue;
                    };
                    match e.opposite() {
                        Some(o) if (o as usize) < m.faces.len() => {
                            if (o as usize) > f {
                                let (a, b) = (point(*a), point(*b));
                                let len = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
                                adj.push((base + f as u32, base + o, len.max(0.05)));
                            }
                        }
                        _ => borders.push(Border {
                            face: base + f as u32,
                            mesh: mi as u32,
                            a: point(*a),
                            b: point(*b),
                        }),
                    }
                }
                faces.push(PlanFace { pts });
            }
        }
        let mut mesh = DungeonMesh {
            faces,
            adj,
            drops: Vec::new(),
            long_drops: Vec::new(),
        };
        mesh.join_borders(&borders);
        mesh
    }

    /// Steps between meshes (and across a mesh's own cuts), and drops off
    /// ledges.
    fn join_borders(&mut self, borders: &[Border]) {
        const C: f32 = 4.0;
        let cell = |x: f32, y: f32| ((x / C).floor() as i32, (y / C).floor() as i32);
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, b) in borders.iter().enumerate() {
            let m = mid(b.a, b.b);
            grid.entry(cell(m[0], m[1])).or_default().push(i as u32);
        }
        let mut best: HashMap<(u32, u32), f32> = HashMap::new();
        for (i, p) in borders.iter().enumerate() {
            let m = mid(p.a, p.b);
            let (cx, cy) = cell(m[0], m[1]);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for &j in grid.get(&(cx + dx, cy + dy)).map_or(&[][..], |v| v) {
                        let q = &borders[j as usize];
                        if j as usize <= i || q.face == p.face {
                            continue;
                        }
                        // The same mesh: only across a cut or a seam
                        // (its two sides lie on or right by each other).
                        let reach = if q.mesh == p.mesh {
                            SAME_MESH_STEP_M
                        } else {
                            STEP_ACROSS_M
                        };
                        let (d, dh) = seg_gap(p, q);
                        if d <= reach && dh.abs() <= STEP_HEIGHT_M {
                            let len = seg_len(p).min(seg_len(q)).max(0.05);
                            let key = (p.face.min(q.face), p.face.max(q.face));
                            let w = best.entry(key).or_insert(0.0);
                            *w = w.max(len);
                        }
                    }
                }
            }
        }
        let mut extra: Vec<(u32, u32, f32)> =
            best.into_iter().map(|((a, b), w)| (a, b, w)).collect();
        extra.sort_by_key(|a| (a.0, a.1));
        self.adj.extend(extra);
        // Drops: a point just beyond a border edge, over a lower face.
        let index = FaceIndex::new(&self.faces);
        let mut seen: HashMap<(u32, u32), ()> = HashMap::new();
        let mut seen_long: HashMap<(u32, u32), ()> = HashMap::new();
        for p in borders {
            let c = self.faces[p.face as usize].centre();
            let m = mid(p.a, p.b);
            let (ex, ey) = (p.b[0] - p.a[0], p.b[1] - p.a[1]);
            let len = (ex * ex + ey * ey).sqrt();
            if len < 0.3 {
                continue;
            }
            // The normal pointing away from the face.
            let (mut nx, mut ny) = (ey / len, -ex / len);
            if nx * (c[0] - m[0]) + ny * (c[1] - m[1]) > 0.0 {
                nx = -nx;
                ny = -ny;
            }
            let mut long = None;
            let mut short = false;
            for d in [0.6, 1.3, DROP_ACROSS_M, 3.5, 5.0, LONG_DROP_ACROSS_M] {
                // Only falls land this far out (a run off the ledge).
                let far = d > DROP_ACROSS_M;
                if far && (short || long.is_some()) {
                    break;
                }
                let (x, y) = (m[0] + nx * d, m[1] + ny * d);
                let under = index.faces_at(&self.faces, x, y);
                let below = under.iter().copied().find(|&(f, h)| {
                    let drop = m[2] - h;
                    f != p.face && (DROP_MIN_M..=DROP_MAX_M).contains(&drop)
                });
                if let Some((f, h)) = below.filter(|_| !far) {
                    if seen.insert((p.face, f), ()).is_none() {
                        self.drops.push((p.face, f, [x, y, (m[2] + h) / 2.0]));
                    }
                    short = true;
                    break;
                }
                // The highest ground deeper down (farther out, any
                // drop), where the ground does not go on at the ledge's
                // height.
                let level = under
                    .iter()
                    .any(|&(f, h)| f != p.face && (m[2] - h).abs() < DROP_MIN_M);
                let least = if far { DROP_MIN_M } else { DROP_MAX_M };
                if long.is_none() && !level {
                    long = under
                        .iter()
                        .copied()
                        .filter(|&(f, h)| {
                            f != p.face && (least..=LONG_DROP_MAX_M).contains(&(m[2] - h))
                        })
                        .max_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(f, _)| (f, x, y));
                }
            }
            if let (false, Some((f, x, y))) = (short, long)
                && seen_long.insert((p.face, f), ()).is_none()
            {
                self.long_drops.push((p.face, f, [x, y, m[2]]));
            }
        }
    }
}

fn mid(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        (a[0] + b[0]) / 2.0,
        (a[1] + b[1]) / 2.0,
        (a[2] + b[2]) / 2.0,
    ]
}

fn seg_len(p: &Border) -> f32 {
    ((p.b[0] - p.a[0]).powi(2) + (p.b[1] - p.a[1]).powi(2)).sqrt()
}

/// How far apart two border edges are seen from above (at their nearest
/// of a few points) and the height between them there.
fn seg_gap(p: &Border, q: &Border) -> (f32, f32) {
    let mut best = (f32::MAX, 0.0);
    for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let a = lerp3(p.a, p.b, t);
        let (d, h) = point_seg(a, q.a, q.b);
        if d < best.0 {
            best = (d, h - a[2]);
        }
        let b = lerp3(q.a, q.b, t);
        let (d, h) = point_seg(b, p.a, p.b);
        if d < best.0 {
            best = (d, b[2] - h);
        }
    }
    best
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Distance from `p` to the segment seen from above, and the segment's
/// height at the nearest point.
fn point_seg(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> (f32, f32) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l < 1e-9 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0)
    };
    let q = lerp3(a, b, t);
    (((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt(), q[2])
}

/// Faces by the cells they cover, to find those under a point.
struct FaceIndex {
    cells: HashMap<(i32, i32), Vec<u32>>,
}

const INDEX_M: f32 = 4.0;

impl FaceIndex {
    fn new(faces: &[PlanFace]) -> Self {
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, f) in faces.iter().enumerate() {
            if f.pts.len() < 3 {
                continue;
            }
            let b = f.bbox();
            for cx in (b[0] / INDEX_M).floor() as i32..=(b[2] / INDEX_M).floor() as i32 {
                for cy in (b[1] / INDEX_M).floor() as i32..=(b[3] / INDEX_M).floor() as i32 {
                    cells.entry((cx, cy)).or_default().push(i as u32);
                }
            }
        }
        FaceIndex { cells }
    }

    /// The faces under (or over) a point, with their height there.
    fn faces_at(&self, faces: &[PlanFace], x: f32, y: f32) -> Vec<(u32, f32)> {
        let key = ((x / INDEX_M).floor() as i32, (y / INDEX_M).floor() as i32);
        self.cells
            .get(&key)
            .map_or(&[][..], |v| v)
            .iter()
            .filter(|&&f| faces[f as usize].contains(x, y))
            .map(|&f| (f, plane_at(&faces[f as usize].plane(), x, y)))
            .collect()
    }
}

/// The cells a face covers, with its height in each.
fn face_cells(f: &PlanFace) -> Vec<((i32, i32), f32)> {
    if f.pts.len() < 3 {
        return Vec::new();
    }
    let pl = f.plane();
    let b = f.bbox();
    let mut out = Vec::new();
    for cx in (b[0] / CELL_M).floor() as i32..=(b[2] / CELL_M).floor() as i32 {
        for cy in (b[1] / CELL_M).floor() as i32..=(b[3] / CELL_M).floor() as i32 {
            let (x, y) = ((cx as f32 + 0.5) * CELL_M, (cy as f32 + 0.5) * CELL_M);
            if f.contains(x, y) {
                out.push(((cx, cy), plane_at(&pl, x, y)));
            }
        }
    }
    if out.is_empty() {
        let c = f.centre();
        out.push((
            (
                (c[0] / CELL_M).floor() as i32,
                (c[1] / CELL_M).floor() as i32,
            ),
            c[2],
        ));
    }
    out
}

/// Which faces of `part` must go below others: per face, how many of its
/// cells it lies under (−) or over (+) something; and how many cells are
/// stacked.
fn stacks(part: &[u32], cells: &[Vec<((i32, i32), f32)>]) -> (HashMap<u32, i32>, usize) {
    let mut by_cell: HashMap<(i32, i32), Vec<(f32, u32)>> = HashMap::new();
    for &f in part {
        for &(c, h) in &cells[f as usize] {
            by_cell.entry(c).or_default().push((h, f));
        }
    }
    let mut votes: HashMap<u32, i32> = HashMap::new();
    let mut stacked = 0;
    for list in by_cell.values_mut() {
        if list.len() < 2 {
            continue;
        }
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The lowest layer: up to the first gap wider than the clearance.
        let mut end = 1;
        while end < list.len() && list[end].0 - list[end - 1].0 <= CLEAR_M {
            end += 1;
        }
        if end == list.len() {
            continue;
        }
        stacked += 1;
        for (i, &(_, f)) in list.iter().enumerate() {
            *votes.entry(f).or_default() += if i < end { -1 } else { 1 };
        }
    }
    (votes, stacked)
}

/// The floor of a face left out of the plan ([`split`]).
pub const NO_FLOOR: u16 = u16::MAX;

/// Pieces of navmesh joined to nothing else (no shared edge, step or
/// drop) smaller than this (m²) are left out of the plan: a lift's car, a
/// scrap on a crate.
const ISLAND_M2: f32 = 30.0;
/// So are pieces smaller than this joined to the rest by drops only (no
/// shared edge or step): the top of a doorframe, a beam.
const SPECK_M2: f32 = 25.0;
/// A floor's piece (faces joined within the floor, by edges, steps or
/// drops) whose heights lie farther than this (metres) from those of the
/// floor's largest piece goes to a floor whose heights fit it: a floor is
/// not made of rooms at unlike heights. If none fits, a large one
/// ([`OWN_PIECE_M2`]) farther than [`NEAR_H_M`] becomes a floor of its
/// own.
const UNLIKE_M: f32 = 6.0;

/// The floor of each face (0 the highest; [`NO_FLOOR`] for faces left
/// out), and how many floors there are.
pub fn split(mesh: &DungeonMesh) -> (Vec<u16>, usize) {
    let cells: Vec<Vec<((i32, i32), f32)>> = mesh.faces.iter().map(face_cells).collect();
    let mut adj: Vec<Vec<(u32, f32)>> = vec![Vec::new(); mesh.faces.len()];
    for &(a, b, w) in &mesh.adj {
        adj[a as usize].push((b, w));
        adj[b as usize].push((a, w));
    }
    // For merging floors and moving pieces, a drop joins too.
    let mut joined = adj.clone();
    for &(a, b, _) in &mesh.drops {
        joined[a as usize].push((b, 1.0));
        joined[b as usize].push((a, 1.0));
    }
    let keep = islands(&joined, &adj, &mesh.faces);
    let all: Vec<u32> = (0..mesh.faces.len() as u32)
        .filter(|&f| keep[f as usize])
        .collect();
    let mut parts = Vec::new();
    bisect(all, &cells, &adj, &mesh.faces, 0, &mut parts);
    let parts = pieces(parts, &joined, &mesh.faces);
    let parts = merge(parts, &cells, &joined);
    let parts = absorb(parts, &cells, &joined, &mesh.faces);
    let parts = regroup(parts, &cells, &joined, &mesh.faces);
    // Highest first.
    let mut order: Vec<(f32, Vec<u32>)> = parts
        .into_iter()
        .map(|p| (mean_height(&p, &mesh.faces), p))
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut floor = vec![NO_FLOOR; mesh.faces.len()];
    for (i, (_, p)) in order.iter().enumerate() {
        for &f in p {
            floor[f as usize] = i as u16;
        }
    }
    (floor, order.len().max(1))
}

/// The faces to keep: those of pieces of the whole mesh of at least
/// [`ISLAND_M2`] (joined by edges, steps and drops) and [`SPECK_M2`]
/// (joined by edges and steps). All if nothing is that large.
fn islands(joined: &[Vec<(u32, f32)>], adj: &[Vec<(u32, f32)>], faces: &[PlanFace]) -> Vec<bool> {
    let n = faces.len();
    let comps = |by: &[Vec<(u32, f32)>], min: f32| {
        let mut big = vec![false; n];
        let mut seen = vec![false; n];
        for start in 0..n {
            if seen[start] || faces[start].pts.len() < 3 {
                continue;
            }
            seen[start] = true;
            let mut comp = vec![start as u32];
            let mut k = 0;
            while k < comp.len() {
                let f = comp[k];
                k += 1;
                for &(g, _) in &by[f as usize] {
                    if !seen[g as usize] && faces[g as usize].pts.len() >= 3 {
                        seen[g as usize] = true;
                        comp.push(g);
                    }
                }
            }
            let area: f32 = comp.iter().map(|&f| faces[f as usize].area()).sum();
            if area >= min {
                for f in comp {
                    big[f as usize] = true;
                }
            }
        }
        big
    };
    let (a, b) = (comps(joined, ISLAND_M2), comps(adj, SPECK_M2));
    let keep: Vec<bool> = (0..n).map(|f| a[f] && b[f]).collect();
    if !keep.contains(&true) {
        return faces.iter().map(|f| f.pts.len() >= 3).collect();
    }
    keep
}

/// The pieces of a part: its faces joined to each other within it.
fn part_pieces(part: &[u32], adj: &[Vec<(u32, f32)>], part_of: &[usize]) -> Vec<Vec<u32>> {
    let mut seen: std::collections::HashSet<u32> = Default::default();
    let mut out = Vec::new();
    for &start in part {
        if !seen.insert(start) {
            continue;
        }
        let me = part_of[start as usize];
        let mut piece = vec![start];
        let mut k = 0;
        while k < piece.len() {
            let f = piece[k];
            k += 1;
            for &(g, _) in &adj[f as usize] {
                if part_of[g as usize] == me && seen.insert(g) {
                    piece.push(g);
                }
            }
        }
        out.push(piece);
    }
    out
}

/// The lowest and highest ground of some faces.
fn span_of(faces_of: &[u32], faces: &[PlanFace]) -> (f32, f32) {
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for &f in faces_of {
        for p in &faces[f as usize].pts {
            lo = lo.min(p[2]);
            hi = hi.max(p[2]);
        }
    }
    (lo, hi)
}

/// How far apart two spans of heights are (0 where they overlap).
fn span_gap(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.1).max(b.0 - a.1).max(0.0)
}

/// Tidies the floors after the split: a piece at unlike heights
/// ([`UNLIKE_M`]) goes to the floor whose largest piece's heights lie
/// nearest it, where it stacks with nothing, else becomes a floor of its
/// own if it is large and far ([`OWN_PIECE_M2`], [`NEAR_H_M`]).
fn regroup(
    parts: Vec<Vec<u32>>,
    cells: &[Vec<((i32, i32), f32)>],
    adj: &[Vec<(u32, f32)>],
    faces: &[PlanFace],
) -> Vec<Vec<u32>> {
    let mut part_of = vec![usize::MAX; faces.len()];
    for (i, p) in parts.iter().enumerate() {
        for &f in p {
            part_of[f as usize] = i;
        }
    }
    let area = |p: &[u32]| -> f32 { p.iter().map(|&f| faces[f as usize].area()).sum() };
    // Each floor's pieces, largest first.
    let mut floors: Vec<Vec<Vec<u32>>> = parts
        .iter()
        .map(|p| {
            let mut ps = part_pieces(p, adj, &part_of);
            ps.sort_by(|a, b| area(b).total_cmp(&area(a)));
            ps
        })
        .collect();
    let mains: Vec<(f32, f32)> = floors
        .iter()
        .map(|ps| ps.first().map_or((0.0, 0.0), |m| span_of(m, faces)))
        .collect();
    let mut by_cell: Vec<HashMap<(i32, i32), Vec<f32>>> = floors
        .iter()
        .map(|ps| {
            let mut m: HashMap<(i32, i32), Vec<f32>> = HashMap::new();
            for &f in ps.iter().flatten() {
                for &(c, h) in &cells[f as usize] {
                    m.entry(c).or_default().push(h);
                }
            }
            m
        })
        .collect();
    let mut moved: Vec<(usize, Vec<u32>)> = Vec::new();
    let mut own: Vec<Vec<u32>> = Vec::new();
    for i in 0..floors.len() {
        let mut k = 1;
        while k < floors[i].len() {
            let span = span_of(&floors[i][k], faces);
            let here = span_gap(span, mains[i]);
            if here <= UNLIKE_M {
                k += 1;
                continue;
            }
            let piece = floors[i].remove(k);
            let stacks_with = |to: &HashMap<(i32, i32), Vec<f32>>| {
                let n = piece
                    .iter()
                    .flat_map(|&f| cells[f as usize].iter())
                    .filter(|(c, h)| {
                        to.get(c)
                            .is_some_and(|hs| hs.iter().any(|g| (g - h).abs() > CLEAR_M))
                    })
                    .count();
                (n as f32) * CELL_M * CELL_M > PIECE_STACK_M2
            };
            let to = (0..floors.len())
                .filter(|&j| j != i && span_gap(span, mains[j]) < here)
                .filter(|&j| !stacks_with(&by_cell[j]))
                .min_by(|&a, &b| span_gap(span, mains[a]).total_cmp(&span_gap(span, mains[b])));
            match to {
                Some(j) => {
                    for &f in &piece {
                        for &(c, h) in &cells[f as usize] {
                            by_cell[j].entry(c).or_default().push(h);
                        }
                    }
                    moved.push((j, piece));
                }
                None if area(&piece) >= OWN_PIECE_M2 && here > NEAR_H_M => own.push(piece),
                None => {
                    floors[i].insert(k, piece);
                    k += 1;
                }
            }
        }
    }
    let mut out: Vec<Vec<u32>> = floors.into_iter().map(|ps| ps.concat()).collect();
    for (j, piece) in moved {
        out[j].extend(piece);
    }
    out.extend(own);
    out.retain(|p| !p.is_empty());
    out
}

/// How much of a piece may lie over or under the floor it goes to (m²).
const PIECE_STACK_M2: f32 = 6.0;

/// Moves the pieces of each floor (a sliver of a hall the cut left on the
/// wrong side, a pit, a landing) to another floor where they lie over or
/// under nothing of it: to the floor they join most (by their shared
/// border, a drop counting a metre), or a piece that joins no other floor
/// to the one nearest in height. Smallest pieces first.
fn absorb(
    mut parts: Vec<Vec<u32>>,
    cells: &[Vec<((i32, i32), f32)>],
    adj: &[Vec<(u32, f32)>],
    faces: &[PlanFace],
) -> Vec<Vec<u32>> {
    for _ in 0..12 {
        if parts.len() < 2 {
            break;
        }
        let mut part_of = vec![usize::MAX; faces.len()];
        for (i, p) in parts.iter().enumerate() {
            for &f in p {
                part_of[f as usize] = i;
            }
        }
        let heights: Vec<f32> = parts.iter().map(|p| mean_height(p, faces)).collect();
        // Each floor's heights by cell.
        let by_cell: Vec<HashMap<(i32, i32), Vec<f32>>> = parts
            .iter()
            .map(|p| {
                let mut m: HashMap<(i32, i32), Vec<f32>> = HashMap::new();
                for &f in p {
                    for &(c, h) in &cells[f as usize] {
                        m.entry(c).or_default().push(h);
                    }
                }
                m
            })
            .collect();
        let stacks_with = |piece: &[u32], to: usize| {
            let mut stacked = 0usize;
            for &f in piece {
                for &(c, h) in &cells[f as usize] {
                    if by_cell[to]
                        .get(&c)
                        .is_some_and(|hs| hs.iter().any(|g| (g - h).abs() > CLEAR_M))
                    {
                        stacked += 1;
                    }
                }
            }
            (stacked as f32) * CELL_M * CELL_M > PIECE_STACK_M2
        };
        let mut seen = vec![false; faces.len()];
        let mut moves: Vec<(f32, Vec<u32>, usize)> = Vec::new();
        for (pi, p) in parts.iter().enumerate() {
            for &start in p {
                if seen[start as usize] {
                    continue;
                }
                // The piece: faces of this floor joined to `start`.
                let mut piece = vec![start];
                seen[start as usize] = true;
                let mut k = 0;
                let mut border: HashMap<usize, f32> = HashMap::new();
                while k < piece.len() {
                    let f = piece[k];
                    k += 1;
                    for &(g, w) in &adj[f as usize] {
                        let gp = part_of[g as usize];
                        if gp == pi {
                            if !seen[g as usize] {
                                seen[g as usize] = true;
                                piece.push(g);
                            }
                        } else if gp != usize::MAX {
                            *border.entry(gp).or_default() += w;
                        }
                    }
                }
                if piece.len() == p.len() && border.is_empty() {
                    // A whole floor on its own: `merge` had its chance.
                    continue;
                }
                let area: f32 = piece.iter().map(|&f| faces[f as usize].area()).sum();
                let mut options: Vec<(usize, f32)> = border.into_iter().collect();
                if options.is_empty() {
                    let h = mean_height(&piece, faces);
                    options = (0..parts.len())
                        .filter(|&j| j != pi && (heights[j] - h).abs() <= NEAR_H_M)
                        .map(|j| (j, -(heights[j] - h).abs()))
                        .collect();
                }
                options.sort_by(|a, b| b.1.total_cmp(&a.1));
                if let Some((to, _)) = options
                    .into_iter()
                    .find(|&(to, _)| !stacks_with(&piece, to))
                {
                    moves.push((area, piece, to));
                }
            }
        }
        if moves.is_empty() {
            break;
        }
        moves.sort_by(|a, b| a.0.total_cmp(&b.0));
        // A floor pieces leave takes none in the same round (two pieces
        // going into each other's floor could stack); pieces of one floor
        // never stack with each other.
        let (mut sources, mut targets) = (Vec::new(), Vec::new());
        for (_, piece, to) in moves {
            let from = part_of[piece[0] as usize];
            if targets.contains(&from) || sources.contains(&to) {
                continue;
            }
            sources.push(from);
            targets.push(to);
            let gone: std::collections::HashSet<u32> = piece.iter().copied().collect();
            parts[from].retain(|f| !gone.contains(f));
            parts[to].extend(piece);
        }
        parts.retain(|p| !p.is_empty());
    }
    parts
}

fn mean_height(part: &[u32], faces: &[PlanFace]) -> f32 {
    let (mut s, mut w) = (0.0f64, 0.0f64);
    for &f in part {
        let a = faces[f as usize].area().max(0.01) as f64;
        s += faces[f as usize].centre()[2] as f64 * a;
        w += a;
    }
    if w > 0.0 { (s / w) as f32 } else { 0.0 }
}

fn bisect(
    part: Vec<u32>,
    cells: &[Vec<((i32, i32), f32)>],
    adj: &[Vec<(u32, f32)>],
    faces: &[PlanFace],
    depth: u32,
    out: &mut Vec<Vec<u32>>,
) {
    let (votes, stacked) = stacks(&part, cells);
    if depth >= MAX_DEPTH || (stacked as f32) * CELL_M * CELL_M < MIN_STACK_M2 {
        out.push(part);
        return;
    }
    let (low, high) = cut(&part, &votes, adj, faces);
    if low.is_empty() || high.is_empty() {
        out.push(part);
        return;
    }
    bisect(low, cells, adj, faces, depth + 1, out);
    bisect(high, cells, adj, faces, depth + 1, out);
}

/// Cuts a part in two: the faces that must lie low on one side, those that
/// must lie high on the other, along the shortest border between them.
fn cut(
    part: &[u32],
    votes: &HashMap<u32, i32>,
    adj: &[Vec<(u32, f32)>],
    faces: &[PlanFace],
) -> (Vec<u32>, Vec<u32>) {
    let local: HashMap<u32, usize> = part.iter().enumerate().map(|(i, &f)| (f, i)).collect();
    let n = part.len();
    let (s, t) = (n, n + 1);
    let mut flow = Flow::new(n + 2);
    for (i, &f) in part.iter().enumerate() {
        for &(g, w) in &adj[f as usize] {
            if let Some(&j) = local.get(&g)
                && i < j
            {
                flow.edge(i, j, w);
            }
        }
        match votes.get(&f) {
            Some(&v) if v < 0 => flow.edge_one(s, i, f32::INFINITY),
            Some(&v) if v > 0 => flow.edge_one(i, t, f32::INFINITY),
            _ => {}
        }
    }
    flow.max_flow(s, t);
    let from_s = flow.reachable(s);
    // Pieces joined to neither side go by their height.
    let mut comp = vec![usize::MAX; n];
    let mut low_h = (0.0, 0.0);
    let mut high_h = (0.0, 0.0);
    for &f in part {
        let h = faces[f as usize].centre()[2];
        match votes.get(&f) {
            Some(&v) if v < 0 => low_h = (low_h.0 + h, low_h.1 + 1.0),
            Some(&v) if v > 0 => high_h = (high_h.0 + h, high_h.1 + 1.0),
            _ => {}
        }
    }
    let split_h = if low_h.1 > 0.0 && high_h.1 > 0.0 {
        (low_h.0 / low_h.1 + high_h.0 / high_h.1) / 2.0
    } else {
        f32::MAX
    };
    let mut side = vec![false; n]; // true: high
    let mut c = 0;
    for start in 0..n {
        if comp[start] != usize::MAX {
            continue;
        }
        let mut members = vec![start];
        comp[start] = c;
        let mut k = 0;
        let mut terminal = false;
        while k < members.len() {
            let i = members[k];
            k += 1;
            terminal |= votes.get(&part[i]).is_some_and(|&v| v != 0);
            for &(g, _) in &adj[part[i] as usize] {
                if let Some(&j) = local.get(&g)
                    && comp[j] == usize::MAX
                {
                    comp[j] = c;
                    members.push(j);
                }
            }
        }
        if terminal {
            for &i in &members {
                side[i] = !from_s[i];
            }
        } else {
            let h = mean_height(&members.iter().map(|&i| part[i]).collect::<Vec<_>>(), faces);
            for &i in &members {
                side[i] = h > split_h;
            }
        }
        c += 1;
    }
    let mut low = Vec::new();
    let mut high = Vec::new();
    for (i, &f) in part.iter().enumerate() {
        if side[i] { high.push(f) } else { low.push(f) }
    }
    (low, high)
}

/// Puts floors together again where they no longer stack: those nearest in
/// height first.
/// A part's pieces that join nothing else of it and are at least this
/// large (m²) become parts of their own before [`merge`]: an entrance hall
/// reached by a lift is not one floor with the rooms the cut put beside it.
const OWN_PIECE_M2: f32 = 100.0;

fn pieces(parts: Vec<Vec<u32>>, adj: &[Vec<(u32, f32)>], faces: &[PlanFace]) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    let mut part_of = vec![usize::MAX; faces.len()];
    for (i, p) in parts.iter().enumerate() {
        for &f in p {
            part_of[f as usize] = i;
        }
    }
    let mut seen = vec![false; faces.len()];
    for (pi, p) in parts.iter().enumerate() {
        let mut rest = Vec::new();
        for &start in p {
            if seen[start as usize] {
                continue;
            }
            seen[start as usize] = true;
            let mut piece = vec![start];
            let mut k = 0;
            while k < piece.len() {
                let f = piece[k];
                k += 1;
                for &(g, _) in &adj[f as usize] {
                    if part_of[g as usize] == pi && !seen[g as usize] {
                        seen[g as usize] = true;
                        piece.push(g);
                    }
                }
            }
            let area: f32 = piece.iter().map(|&f| faces[f as usize].area()).sum();
            if area >= OWN_PIECE_M2 {
                out.push(piece);
            } else {
                rest.extend(piece);
            }
        }
        if !rest.is_empty() {
            out.push(rest);
        }
    }
    out
}

/// Floors that neither touch nor lie within this of each other in height
/// (metres, their mean ground) stay apart even where they do not stack: an
/// entrance hall high over the rooms a lift leads to.
const NEAR_H_M: f32 = 20.0;

fn merge(
    mut parts: Vec<Vec<u32>>,
    cells: &[Vec<((i32, i32), f32)>],
    adj: &[Vec<(u32, f32)>],
) -> Vec<Vec<u32>> {
    loop {
        let mut part_of = vec![usize::MAX; cells.len()];
        for (i, p) in parts.iter().enumerate() {
            for &f in p {
                part_of[f as usize] = i;
            }
        }
        let mut touch: std::collections::HashSet<(usize, usize)> = Default::default();
        for (f, list) in adj.iter().enumerate() {
            for &(g, _) in list {
                let (a, b) = (part_of[f], part_of[g as usize]);
                if a != b && a != usize::MAX && b != usize::MAX {
                    touch.insert((a.min(b), a.max(b)));
                }
            }
        }
        let mut best: Option<(usize, usize, f32)> = None;
        let heights: Vec<f32> = parts
            .iter()
            .map(|p| {
                let (s, n) = p
                    .iter()
                    .flat_map(|&f| cells[f as usize].iter())
                    .fold((0.0f32, 0usize), |(s, n), &(_, h)| (s + h, n + 1));
                if n > 0 { s / n as f32 } else { 0.0 }
            })
            .collect();
        for i in 0..parts.len() {
            for j in i + 1..parts.len() {
                if !touch.contains(&(i, j)) && (heights[i] - heights[j]).abs() > NEAR_H_M {
                    continue;
                }
                let mut both = parts[i].clone();
                both.extend_from_slice(&parts[j]);
                let (_, stacked) = stacks(&both, cells);
                if (stacked as f32) * CELL_M * CELL_M < MIN_STACK_M2 {
                    let d = (heights[i] - heights[j]).abs();
                    if best.is_none_or(|b| d < b.2) {
                        best = Some((i, j, d));
                    }
                }
            }
        }
        match best {
            Some((i, j, _)) => {
                let p = parts.remove(j);
                parts[i].extend(p);
            }
            None => return parts,
        }
    }
}

/// A maximum flow (Dinic's), for the cut between the floors.
struct Flow {
    head: Vec<usize>,
    to: Vec<usize>,
    cap: Vec<f32>,
    next: Vec<usize>,
}

impl Flow {
    fn new(n: usize) -> Self {
        Flow {
            head: vec![usize::MAX; n],
            to: Vec::new(),
            cap: Vec::new(),
            next: Vec::new(),
        }
    }

    fn add(&mut self, a: usize, b: usize, c: f32) {
        self.to.push(b);
        self.cap.push(c);
        self.next.push(self.head[a]);
        self.head[a] = self.to.len() - 1;
    }

    /// Both ways.
    fn edge(&mut self, a: usize, b: usize, c: f32) {
        self.add(a, b, c);
        self.add(b, a, c);
    }

    fn edge_one(&mut self, a: usize, b: usize, c: f32) {
        self.add(a, b, c);
        self.add(b, a, 0.0);
    }

    fn levels(&self, s: usize) -> Vec<u32> {
        let mut level = vec![u32::MAX; self.head.len()];
        level[s] = 0;
        let mut queue = std::collections::VecDeque::from([s]);
        while let Some(u) = queue.pop_front() {
            let mut e = self.head[u];
            while e != usize::MAX {
                let v = self.to[e];
                if self.cap[e] > 1e-6 && level[v] == u32::MAX {
                    level[v] = level[u] + 1;
                    queue.push_back(v);
                }
                e = self.next[e];
            }
        }
        level
    }

    fn max_flow(&mut self, s: usize, t: usize) -> f32 {
        let mut total = 0.0;
        loop {
            let level = self.levels(s);
            if level[t] == u32::MAX {
                return total;
            }
            let mut it = self.head.clone();
            loop {
                let f = self.push(s, t, f32::INFINITY, &level, &mut it);
                if f <= 1e-6 {
                    break;
                }
                total += f;
            }
        }
    }

    /// One augmenting path of the level graph (iterative: a dungeon's
    /// paths are long).
    fn push(&mut self, s: usize, t: usize, limit: f32, level: &[u32], it: &mut [usize]) -> f32 {
        let mut path: Vec<usize> = Vec::new();
        let mut u = s;
        loop {
            if u == t {
                let mut f = limit;
                for &e in &path {
                    f = f.min(self.cap[e]);
                }
                for &e in &path {
                    self.cap[e] -= f;
                    self.cap[e ^ 1] += f;
                }
                return f;
            }
            let mut advanced = false;
            while it[u] != usize::MAX {
                let e = it[u];
                let v = self.to[e];
                if self.cap[e] > 1e-6 && level[v] == level[u] + 1 {
                    path.push(e);
                    u = v;
                    advanced = true;
                    break;
                }
                it[u] = self.next[e];
            }
            if !advanced {
                // Dead end: retreat.
                match path.pop() {
                    Some(e) => {
                        u = self.to[e ^ 1];
                        it[u] = self.next[it[u]];
                    }
                    None => return 0.0,
                }
            }
        }
    }

    fn reachable(&self, s: usize) -> Vec<bool> {
        self.levels(s).iter().map(|&l| l != u32::MAX).collect()
    }
}

/// A way between two floors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FloorLink {
    /// `stairs` (faces of both floors touch), `drop` (off a ledge, one
    /// way), `lift`, `ladder`.
    pub kind: String,
    pub from: u16,
    pub to: u16,
    /// Pixel and height.
    pub at: [f32; 3],
    /// Where it arrives, for a lift or a ladder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<[f32; 3]>,
    /// How much higher the other floor's ground is there (metres): a way
    /// up or down, whatever the floors' order.
    pub dh: f32,
    /// What the player uses there, for a way listed by hand (a lowered
    /// pipe, a raising statue).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

/// A floor's ground height in cells of [`GRID_M`]: `0` nothing, else one
/// plus the metres above the floor's lowest ground (`base`), two bytes
/// each (little-endian), so a floor may span any height.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FloorGrid {
    /// The grid's top left corner (pixel) and its size in cells.
    pub x: f32,
    pub y: f32,
    pub w: usize,
    pub h: usize,
    /// The height a cell's value `1` stands for.
    pub base: f32,
    #[serde(with = "b64")]
    pub cells: Vec<u16>,
}

mod b64 {
    use base64::Engine;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[u16], s: S) -> Result<S::Ok, S::Error> {
        let bytes: Vec<u8> = v.iter().flat_map(|c| c.to_le_bytes()).collect();
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u16>, D::Error> {
        let s = String::deserialize(d)?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(s)
            .map_err(serde::de::Error::custom)?;
        if bytes.len() % 2 != 0 {
            return Err(serde::de::Error::custom("odd length"));
        }
        Ok(bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect())
    }
}

impl FloorGrid {
    /// The ground's height at a pixel, if the floor has ground there.
    pub fn height(&self, x: f32, y: f32) -> Option<f32> {
        let cx = ((x - self.x) / GRID_M).floor();
        let cy = ((y - self.y) / GRID_M).floor();
        if cx < 0.0 || cy < 0.0 || cx as usize >= self.w || cy as usize >= self.h {
            return None;
        }
        let v = self.cells[cy as usize * self.w + cx as usize];
        (v != 0).then(|| self.base + (v - 1) as f32)
    }
}

/// One floor of a dungeon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FloorInfo {
    /// Lowest and highest ground (metres).
    pub low: f32,
    pub high: f32,
    /// Its ground seen from above (m²).
    pub area: f32,
    /// The picture's file name in the plans' folder.
    pub image: String,
    pub grid: FloorGrid,
}

/// A dungeon's floor plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub block: String,
    pub map: String,
    /// The pictures' bounds on the map: left, top, right, bottom (pixels).
    pub bounds: [f32; 4],
    /// Metres per pixel of the pictures, and their size.
    pub res: f32,
    pub width: usize,
    pub height: usize,
    /// The dungeon's lowest and highest ground.
    pub low: f32,
    pub high: f32,
    /// Highest first.
    pub floors: Vec<FloorInfo>,
    pub links: Vec<FloorLink>,
    /// Doors, fog walls, seals, ladders and lifts the layouts place on its
    /// floors.
    #[serde(default)]
    pub marks: Vec<Mark>,
    /// The way in: the ground nearest the dungeon's mark on the map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrance: Option<Mark>,
    /// Ground no way of the plan leads to from the way in ([`Ways`]): a
    /// check, not drawn by the page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unreached: Vec<Unreached>,
}

/// A piece of a floor no way of the plan leads to from the way in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unreached {
    pub floor: u16,
    /// Its ground seen from above (m²).
    pub area: f32,
    /// A spot on it (pixel and height).
    pub at: [f32; 3],
}

/// Something on a floor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub kind: String,
    pub floor: u16,
    /// Pixel and height.
    pub at: [f32; 3],
    /// For a way listed by hand within one floor (`way`): what the player
    /// uses there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

/// What a dungeon's plan shows besides its ground: its lifts' and
/// ladders' two ends, its doors and fog walls (kind and place), the
/// dungeon's mark on the map (all pixels and heights).
#[derive(Clone, Debug, Default)]
pub struct PlanInput {
    pub shafts: Vec<Shaft>,
    pub marks: Vec<(&'static str, [f32; 3])>,
    pub entrance: Option<[f32; 3]>,
    /// Ways listed by hand (`pathgraph::Join`): the walking paths' ways
    /// on foot and the dungeons' own (a lowered pipe, a raising statue).
    pub joins: Vec<Join>,
}

/// The short name of a small dungeon's block, as the item list names it
/// (`m31_00`).
pub fn short_name(block: BlockId) -> String {
    format!("m{:02}_{:02}", block.area(), block.block())
}

impl Plan {
    /// The floor a point stands on: the one whose ground lies nearest
    /// under its feet (within [`ON_FLOOR_BELOW_M`] under and
    /// [`ON_FLOOR_ABOVE_M`] over), if any.
    ///
    /// The spot's own cell first, on every floor; only where no floor has
    /// ground there its neighbours (a point at a wall's foot).
    pub fn floor_at(&self, p: [f32; 3]) -> Option<usize> {
        let pick = |cells: &[(f32, f32)]| {
            let mut best: Option<(usize, f32)> = None;
            for (i, f) in self.floors.iter().enumerate() {
                for &(dx, dy) in cells {
                    if let Some(h) = f.grid.height(p[0] + dx * GRID_M, p[1] + dy * GRID_M) {
                        let d = p[2] - h;
                        if (-ON_FLOOR_ABOVE_M..=ON_FLOOR_BELOW_M).contains(&d)
                            && best.is_none_or(|b| d.abs() < b.1)
                        {
                            best = Some((i, d.abs()));
                        }
                    }
                }
            }
            best.map(|b| b.0)
        };
        pick(&[(0.0, 0.0)]).or_else(|| pick(&[(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)]))
    }

    /// The floor to put a thing on: the one it stands on, else the one
    /// with ground near it (within two cells) nearest in height, else the
    /// one whose heights lie nearest.
    pub fn floor_near(&self, p: [f32; 3]) -> Option<usize> {
        self.floor_close(p, f32::INFINITY).or_else(|| {
            self.floors
                .iter()
                .enumerate()
                .map(|(i, f)| (i, span_gap((p[2], p[2]), (f.low, f.high))))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|b| b.0)
        })
    }

    /// The floor a spot stands on, else the one with ground within two
    /// cells and `max_dh` metres up or down of it, nearest in height.
    pub fn floor_close(&self, p: [f32; 3], max_dh: f32) -> Option<usize> {
        if let Some(f) = self.floor_at(p) {
            return Some(f);
        }
        let mut best: Option<(usize, f32)> = None;
        for (i, f) in self.floors.iter().enumerate() {
            for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    let (x, y) = (p[0] + dx as f32 * GRID_M, p[1] + dy as f32 * GRID_M);
                    if let Some(h) = f.grid.height(x, y).filter(|h| (p[2] - h).abs() <= max_dh) {
                        let d = (p[2] - h).abs() + (dx as f32).hypot(dy as f32) * GRID_M / 2.0;
                        if best.is_none_or(|b| d < b.1) {
                            best = Some((i, d));
                        }
                    }
                }
            }
        }
        best.map(|b| b.0)
    }
}

/// An RGBA picture.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Lifts and ladders of the dungeon, to mark on its floors: kind, one end,
/// the other end (pixel and height).
pub type Shaft = (&'static str, [f32; 3], [f32; 3]);

/// Builds a dungeon's plan and its floors' pictures.
pub fn build_plan(
    block: BlockId,
    map: MapName,
    mesh: &DungeonMesh,
    input: &PlanInput,
) -> Option<(Plan, Vec<Picture>)> {
    let (floor, n) = split(mesh);
    let faces: Vec<usize> = (0..mesh.faces.len())
        .filter(|&f| mesh.faces[f].pts.len() >= 3 && floor[f] != NO_FLOOR)
        .collect();
    if faces.is_empty() {
        return None;
    }
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for &f in &faces {
        let b = mesh.faces[f].bbox();
        bounds = [
            bounds[0].min(b[0]),
            bounds[1].min(b[1]),
            bounds[2].max(b[2]),
            bounds[3].max(b[3]),
        ];
        for p in &mesh.faces[f].pts {
            low = low.min(p[2]);
            high = high.max(p[2]);
        }
    }
    bounds = [
        (bounds[0] - MARGIN_M).floor(),
        (bounds[1] - MARGIN_M).floor(),
        (bounds[2] + MARGIN_M).ceil(),
        (bounds[3] + MARGIN_M).ceil(),
    ];
    let span = (bounds[2] - bounds[0]).max(bounds[3] - bounds[1]);
    let res = RES_M.max(span / MAX_PX as f32);
    let width = ((bounds[2] - bounds[0]) / res).ceil() as usize;
    let height = ((bounds[3] - bounds[1]) / res).ceil() as usize;
    // Each floor's heights, pixel by pixel.
    let mut zbuf = vec![vec![f32::NAN; width * height]; n];
    for &f in &faces {
        let face = &mesh.faces[f];
        let fl = floor[f] as usize;
        let pl = face.plane();
        let b = face.bbox();
        let x0 = (((b[0] - bounds[0]) / res).floor() as isize).max(0) as usize;
        let y0 = (((b[1] - bounds[1]) / res).floor() as isize).max(0) as usize;
        let x1 = (((b[2] - bounds[0]) / res).ceil() as usize).min(width);
        let y1 = (((b[3] - bounds[1]) / res).ceil() as usize).min(height);
        for py in y0..y1 {
            let y = bounds[1] + (py as f32 + 0.5) * res;
            for px in x0..x1 {
                let x = bounds[0] + (px as f32 + 0.5) * res;
                if face.contains(x, y) {
                    let h = plane_at(&pl, x, y);
                    let z = &mut zbuf[fl][py * width + px];
                    if z.is_nan() || h > *z {
                        *z = h;
                    }
                }
            }
        }
    }
    for z in zbuf.iter_mut() {
        close_gaps(z, width, height, (CLOSE_M / res).ceil() as usize);
    }
    let mut floors = Vec::new();
    let mut pictures = Vec::new();
    for (i, z) in zbuf.iter().enumerate() {
        let (mut fl, mut fh, mut area) = (f32::MAX, f32::MIN, 0.0);
        for &f in &faces {
            if floor[f] as usize == i {
                area += mesh.faces[f].area();
                for p in &mesh.faces[f].pts {
                    fl = fl.min(p[2]);
                    fh = fh.max(p[2]);
                }
            }
        }
        let others: Vec<&Vec<f32>> = zbuf
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, z)| z)
            .collect();
        pictures.push(render(z, &others, width, height, res, low, high));
        floors.push(FloorInfo {
            low: round1(fl),
            high: round1(fh),
            area: area.round(),
            image: format!("{}_{i}.png", short_name(block)),
            grid: grid_of(z, width, height, res, bounds, fl),
        });
    }
    let mut plan = Plan {
        block: short_name(block),
        map: map.as_str().to_string(),
        bounds,
        res,
        width,
        height,
        low: round1(low),
        high: round1(high),
        floors,
        links: Vec::new(),
        marks: Vec::new(),
        entrance: None,
        unreached: Vec::new(),
    };
    // The way in: the face nearest the dungeon's mark.
    let mut entrance_face = None;
    if let Some(m) = input.entrance {
        let nearest = faces
            .iter()
            .map(|&f| (f, mesh.faces[f].centre()))
            .min_by(|a, b| dist3(a.1, m).total_cmp(&dist3(b.1, m)));
        if let Some((f, c)) = nearest {
            entrance_face = Some(f as u32);
            plan.entrance = Some(Mark {
                kind: "entrance".into(),
                floor: floor[f],
                at: [round1(c[0]), round1(c[1]), round1(c[2])],
                via: None,
            });
        }
    }
    let (links, unreached) = Ways::new(mesh, &floor, &plan).build(input, entrance_face);
    plan.links = links;
    plan.unreached = unreached;
    for &(kind, at) in &input.marks {
        let inside =
            at[0] >= bounds[0] && at[0] <= bounds[2] && at[1] >= bounds[1] && at[1] <= bounds[3];
        // A lift's or ladder's foot where its way is marked already.
        let shown = (kind == "lift" || kind == "ladder")
            && plan.links.iter().any(|l| {
                l.kind == kind
                    && [Some(l.at), l.end]
                        .into_iter()
                        .flatten()
                        .any(|e| (e[0] - at[0]).hypot(e[1] - at[1]) < SHAFT_SHOWN_M)
            });
        // A mark on no floor's ground goes on the floor with ground near
        // it (not one of another block over or under the dungeon).
        if let Some(f) = (inside && !shown)
            .then(|| plan.floor_close(at, MARK_NEAR_M))
            .flatten()
        {
            plan.marks.push(Mark {
                kind: kind.to_string(),
                floor: f as u16,
                at: [round1(at[0]), round1(at[1]), round1(at[2])],
                via: None,
            });
        }
    }
    // A way listed by hand within one floor (a pipe across, a jump): no
    // way to another floor shows it, so it gets a mark of its own.
    for j in input.joins.iter().filter(|j| !j.via.is_empty()) {
        let (Some(fa), Some(fb)) = (plan.floor_near(j.from), plan.floor_near(j.to)) else {
            continue;
        };
        if fa == fb {
            plan.marks.push(Mark {
                kind: "way".into(),
                floor: fa as u16,
                at: [round1(j.from[0]), round1(j.from[1]), round1(j.from[2])],
                via: Some(j.via.to_string()),
            });
        }
    }
    Some((plan, pictures))
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

/// Closes the gaps between a dungeon's meshes (a metre between rooms):
/// grows the floor by `r` pixels and shrinks it back; the pixels filled
/// take the highest height around them.
fn close_gaps(z: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 {
        return;
    }
    // Grow: the highest height within r (a square), in two passes.
    let grow = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![f32::NAN; src.len()];
        for y in 0..h {
            for x in 0..w {
                let mut best = f32::NAN;
                let (lo, hi, at) = if horizontal {
                    (x.saturating_sub(r), (x + r).min(w - 1), y)
                } else {
                    (y.saturating_sub(r), (y + r).min(h - 1), x)
                };
                for k in lo..=hi {
                    let v = if horizontal {
                        src[at * w + k]
                    } else {
                        src[k * w + at]
                    };
                    if !v.is_nan() && (best.is_nan() || v > best) {
                        best = v;
                    }
                }
                out[y * w + x] = best;
            }
        }
        out
    };
    let grown = grow(&grow(z, true), false);
    // Shrink the mask back: a pixel stays if all within r are grown.
    let mask: Vec<bool> = grown.iter().map(|v| !v.is_nan()).collect();
    let shrink = |src: &[bool], horizontal: bool| -> Vec<bool> {
        let mut out = vec![false; src.len()];
        for y in 0..h {
            for x in 0..w {
                let (lo, hi, at) = if horizontal {
                    (x.saturating_sub(r), (x + r).min(w - 1), y)
                } else {
                    (y.saturating_sub(r), (y + r).min(h - 1), x)
                };
                let edge = if horizontal {
                    x < r || x + r >= w
                } else {
                    y < r || y + r >= h
                };
                out[y * w + x] = !edge
                    && (lo..=hi).all(|k| {
                        if horizontal {
                            src[at * w + k]
                        } else {
                            src[k * w + at]
                        }
                    });
            }
        }
        out
    };
    let kept = shrink(&shrink(&mask, true), false);
    for i in 0..z.len() {
        if z[i].is_nan() && kept[i] {
            z[i] = grown[i];
        }
    }
}

/// The colours: deep blue low, teal grey between, sand high.
const RAMP: [[f32; 3]; 3] = [
    [35.0, 56.0, 74.0],
    [79.0, 107.0, 106.0],
    [200.0, 181.0, 138.0],
];
const WALL: [u8; 3] = [238, 232, 218];

fn ramp(t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0) * 2.0;
    let (a, b, u) = if t < 1.0 {
        (RAMP[0], RAMP[1], t)
    } else {
        (RAMP[1], RAMP[2], t - 1.0)
    };
    [
        a[0] + (b[0] - a[0]) * u,
        a[1] + (b[1] - a[1]) * u,
        a[2] + (b[2] - a[2]) * u,
    ]
}

/// A floor's picture.
fn render(
    z: &[f32],
    others: &[&Vec<f32>],
    w: usize,
    h: usize,
    res: f32,
    low: f32,
    high: f32,
) -> Picture {
    let mut rgba = vec![0u8; w * h * 4];
    let span = (high - low).max(1.0);
    let wall = (WALL_M / res).ceil().max(1.0) as isize;
    let at = |x: isize, y: isize| -> f32 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            f32::NAN
        } else {
            z[y as usize * w + x as usize]
        }
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let o = i * 4;
            let v = z[i];
            if v.is_nan() {
                // The other floors, faintly.
                if others.iter().any(|z| !z[i].is_nan()) {
                    rgba[o..o + 4].copy_from_slice(&[150, 156, 170, 26]);
                }
                continue;
            }
            let (xi, yi) = (x as isize, y as isize);
            let is_wall = (-wall..=wall).any(|d| {
                at(xi + d, yi).is_nan()
                    || at(xi, yi + d).is_nan()
                    || at(xi + d, yi + d).is_nan()
                    || at(xi + d, yi - d).is_nan()
            });
            if is_wall {
                rgba[o..o + 4].copy_from_slice(&[WALL[0], WALL[1], WALL[2], 255]);
                continue;
            }
            // Light from the north-west: the slope seen along it.
            let gx = {
                let (a, b) = (at(xi - 1, yi), at(xi + 1, yi));
                if a.is_nan() || b.is_nan() {
                    0.0
                } else {
                    (b - a) / (2.0 * res)
                }
            };
            let gy = {
                let (a, b) = (at(xi, yi - 1), at(xi, yi + 1));
                if a.is_nan() || b.is_nan() {
                    0.0
                } else {
                    (b - a) / (2.0 * res)
                }
            };
            // Rising towards the north-west (−x, −y) faces the light.
            let lit = (1.0 - 0.45 * (gx + gy) / 1.414).clamp(0.55, 1.35);
            let c = ramp((v - low) / span);
            for k in 0..3 {
                rgba[o + k] = (c[k] * lit).clamp(0.0, 255.0) as u8;
            }
            rgba[o + 3] = 255;
        }
    }
    Picture {
        width: w,
        height: h,
        rgba,
    }
}

fn grid_of(z: &[f32], w: usize, h: usize, res: f32, bounds: [f32; 4], low: f32) -> FloorGrid {
    let gw = ((w as f32 * res) / GRID_M).ceil() as usize;
    let gh = ((h as f32 * res) / GRID_M).ceil() as usize;
    let mut cells = vec![0u16; gw * gh];
    // A cell's pixels: exactly GRID_M square, whatever the pictures' scale
    // (a big dungeon's are coarser).
    let px = |g: usize, n: usize| (((g as f32 * GRID_M) / res).round() as usize).min(n);
    let base = low.floor();
    let (mut x0, mut y0, mut x1, mut y1) = (gw, gh, 0, 0);
    for gy in 0..gh {
        for gx in 0..gw {
            // The cell's middle height: the median of its pixels.
            let mut hs: Vec<f32> = Vec::new();
            for y in px(gy, h)..px(gy + 1, h) {
                for x in px(gx, w)..px(gx + 1, w) {
                    let v = z[y * w + x];
                    if !v.is_nan() {
                        hs.push(v);
                    }
                }
            }
            if hs.is_empty() {
                continue;
            }
            hs.sort_by(f32::total_cmp);
            let m = hs[hs.len() / 2];
            cells[gy * gw + gx] = (1.0 + (m - base).round()).clamp(1.0, u16::MAX as f32) as u16;
            (x0, y0, x1, y1) = (x0.min(gx), y0.min(gy), x1.max(gx + 1), y1.max(gy + 1));
        }
    }
    // Only the floor's own ground: most of a dungeon's square is empty on
    // any one floor.
    if x0 >= x1 {
        (x0, y0, x1, y1) = (0, 0, 0, 0);
    }
    let mut own = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for gy in y0..y1 {
        own.extend_from_slice(&cells[gy * gw + x0..gy * gw + x1]);
    }
    FloorGrid {
        x: bounds[0] + x0 as f32 * GRID_M,
        y: bounds[1] + y0 as f32 * GRID_M,
        w: x1 - x0,
        h: y1 - y0,
        base,
        cells: own,
    }
}

/// A door, fog wall or seal standing on no floor's ground is put on the
/// floor with ground this near in height (metres), within two cells.
const MARK_NEAR_M: f32 = 8.0;
/// A lift's or ladder's mark is left out where its way is marked this near
/// (metres).
const SHAFT_SHOWN_M: f32 = 10.0;
/// Drops of one floor onto another nearer than this are one way (metres):
/// a walkway's edge is one drop, not twenty.
const DROP_MERGE_M: f32 = 20.0;
/// How far around a lift's or ladder's foot the floors it joins lie
/// (metres), as the walking paths take it (`pathgraph`): a ladder reaches
/// up from a little under its foot, a lift up and down.
const SHAFT_R_M: f32 = 4.0;
const LADDER_BELOW_M: f32 = 2.0;
const LADDER_UP_M: f32 = 40.0;
const LIFT_RANGE_M: f32 = 150.0;
/// A doorway's mark (door, fog wall, seal) joins the pieces of ground
/// around it this far across, and from this far under to this far over
/// it (metres), as the walking paths take it: the navmesh often stops at
/// a door.
const DOORWAY_R_M: f32 = 6.0;
const DOORWAY_BELOW_M: f32 = 2.0;
const DOORWAY_ABOVE_M: f32 = 2.5;
/// How far over or under the ground a way listed by hand may put its end
/// (metres).
const UNDER_M: f32 = 1.5;
/// Ground in a shaft nearer in height than this is one stop (metres).
const STOP_M: f32 = 2.5;
/// Pieces of a floor with at least this much ground (m²) are checked for
/// a way to them from the way in.
const REACH_M2: f32 = 40.0;

/// The ways between floors ([`FloorLink`]): stairs where faces of two
/// floors touch, drops off ledges, the ways on foot listed by hand, the
/// lifts the layouts' events name, and the floors in the shaft of each
/// lift and ladder the layouts place. Then the check: from the way in,
/// following the ways (a drop one way only), which pieces of the floors
/// (faces joined within a floor) are reached. Into a piece not reached, a
/// fall deeper than [`DROP_MAX_M`] from a piece that is becomes a way
/// (the shallowest first, one at a time); what is still not reached is
/// listed ([`Unreached`]).
struct Ways<'a> {
    mesh: &'a DungeonMesh,
    floor: &'a [u16],
    plan: &'a Plan,
    index: FaceIndex,
    /// Each face's piece (`u32::MAX`: none).
    piece: Vec<u32>,
    links: Vec<FloorLink>,
    /// Piece to piece, one way.
    edges: Vec<Vec<u32>>,
}

impl<'a> Ways<'a> {
    fn new(mesh: &'a DungeonMesh, floor: &'a [u16], plan: &'a Plan) -> Self {
        let n = mesh.faces.len();
        let mut adj: Vec<Vec<u32>> = vec![Vec::new(); n];
        for &(a, b, _) in &mesh.adj {
            if floor[a as usize] == floor[b as usize] && floor[a as usize] != NO_FLOOR {
                adj[a as usize].push(b);
                adj[b as usize].push(a);
            }
        }
        let mut piece = vec![u32::MAX; n];
        let mut count = 0u32;
        for start in 0..n {
            if piece[start] != u32::MAX
                || floor[start] == NO_FLOOR
                || mesh.faces[start].pts.len() < 3
            {
                continue;
            }
            piece[start] = count;
            let mut list = vec![start as u32];
            let mut k = 0;
            while k < list.len() {
                let f = list[k];
                k += 1;
                for &g in &adj[f as usize] {
                    if piece[g as usize] == u32::MAX {
                        piece[g as usize] = count;
                        list.push(g);
                    }
                }
            }
            count += 1;
        }
        Ways {
            mesh,
            floor,
            plan,
            index: FaceIndex::new(&mesh.faces),
            piece,
            links: Vec::new(),
            edges: vec![Vec::new(); count as usize],
        }
    }

    fn add(
        &mut self,
        kind: &str,
        from: u16,
        to: u16,
        at: [f32; 3],
        end: Option<[f32; 3]>,
        dh: f32,
    ) {
        self.add_via(kind, from, to, at, end, dh, "");
    }

    /// [`Self::add`], with what the player uses there (merged only with a
    /// way of the same).
    #[allow(clippy::too_many_arguments)]
    fn add_via(
        &mut self,
        kind: &str,
        from: u16,
        to: u16,
        at: [f32; 3],
        end: Option<[f32; 3]>,
        dh: f32,
        via: &str,
    ) {
        if from == to || from == NO_FLOOR || to == NO_FLOOR {
            return;
        }
        let merge = if kind == "drop" {
            DROP_MERGE_M
        } else {
            LINK_MERGE_M
        };
        let near = self.links.iter().any(|l| {
            l.kind == kind
                && l.via.as_deref().unwrap_or("") == via
                && (l.from, l.to) == (from, to)
                && (l.at[0] - at[0]).hypot(l.at[1] - at[1]) < merge
        });
        if !near {
            self.links.push(FloorLink {
                kind: kind.to_string(),
                from,
                to,
                at: [round1(at[0]), round1(at[1]), round1(at[2])],
                end: end.map(|e| [round1(e[0]), round1(e[1]), round1(e[2])]),
                dh: round1(dh),
                via: (!via.is_empty()).then(|| via.to_string()),
            });
        }
    }

    fn edge(&mut self, a: u32, b: u32) {
        if a != u32::MAX && b != u32::MAX && a != b {
            self.edges[a as usize].push(b);
        }
    }

    /// The face of floor `fl` nearest a spot (within a few metres).
    fn face_near(&self, fl: u16, p: [f32; 3]) -> Option<u32> {
        let mut best: Option<(u32, f32)> = None;
        for (dx, dy) in [
            (0.0, 0.0),
            (-2.0, 0.0),
            (2.0, 0.0),
            (0.0, -2.0),
            (0.0, 2.0),
            (-2.0, -2.0),
            (2.0, -2.0),
            (-2.0, 2.0),
            (2.0, 2.0),
            (-4.0, 0.0),
            (4.0, 0.0),
            (0.0, -4.0),
            (0.0, 4.0),
        ] {
            let faces = self.index.faces_at(&self.mesh.faces, p[0] + dx, p[1] + dy);
            for (f, h) in faces {
                if self.floor[f as usize] == fl {
                    let d = (h - p[2]).abs() + f32::hypot(dx, dy);
                    if best.is_none_or(|b| d < b.1) {
                        best = Some((f, d));
                    }
                }
            }
        }
        best.map(|b| b.0)
    }

    /// The face of any floor right under or over a spot (within
    /// [`UNDER_M`] in height), the nearest in height.
    fn face_under(&self, p: [f32; 3]) -> Option<u32> {
        self.index
            .faces_at(&self.mesh.faces, p[0], p[1])
            .into_iter()
            .filter(|&(f, h)| self.floor[f as usize] != NO_FLOOR && (h - p[2]).abs() <= UNDER_M)
            .min_by(|a, b| (a.1 - p[2]).abs().total_cmp(&(b.1 - p[2]).abs()))
            .map(|(f, _)| f)
    }

    fn piece_near(&self, fl: u16, p: [f32; 3]) -> u32 {
        self.face_near(fl, p)
            .map_or(u32::MAX, |f| self.piece[f as usize])
    }

    fn build(
        mut self,
        input: &PlanInput,
        entrance: Option<u32>,
    ) -> (Vec<FloorLink>, Vec<Unreached>) {
        let mesh = self.mesh;
        // Each way both ways: each floor shows its own end.
        for &(a, b, _) in &mesh.adj {
            let (fa, fb) = (self.floor[a as usize], self.floor[b as usize]);
            if fa == NO_FLOOR || fb == NO_FLOOR {
                continue;
            }
            if fa != fb {
                let (ca, cb) = (
                    mesh.faces[a as usize].centre(),
                    mesh.faces[b as usize].centre(),
                );
                self.add("stairs", fa, fb, ca, None, cb[2] - ca[2]);
                self.add("stairs", fb, fa, cb, None, ca[2] - cb[2]);
            }
            let (pa, pb) = (self.piece[a as usize], self.piece[b as usize]);
            self.edge(pa, pb);
            self.edge(pb, pa);
        }
        for &(a, b, at) in &mesh.drops {
            let (fa, fb) = (self.floor[a as usize], self.floor[b as usize]);
            let (ha, hb) = (
                mesh.faces[a as usize].centre()[2],
                mesh.faces[b as usize].centre()[2],
            );
            self.add("drop", fa, fb, at, None, hb - ha);
            let (pa, pb) = (self.piece[a as usize], self.piece[b as usize]);
            self.edge(pa, pb);
        }
        let plan = self.plan;
        let near = |p: [f32; 3]| plan.floor_near(p).map(|f| f as u16);
        // Ways listed by hand, the lifts the events name.
        // Kind, from, to, both ways, what the player uses there.
        type Pair<'s> = (&'s str, [f32; 3], [f32; 3], bool, &'s str);
        let mut pairs: Vec<Pair> = Vec::new();
        for j in &input.joins {
            let kind = match (j.kind, j.two_way) {
                ("", true) => "stairs",
                ("", false) => "drop",
                (codex_core::fall::JUMP | codex_core::fall::LEDGE | codex_core::fall::GAP, _) => {
                    "drop"
                }
                (k, _) => k,
            };
            pairs.push((kind, j.from, j.to, j.two_way, j.via));
        }
        for &(kind, p, q) in &input.shafts {
            pairs.push((kind, p, q, true, ""));
        }
        for (kind, p, q, two_way, via) in pairs {
            // The face right under each end (on any floor) if there is
            // one, else the floor the spot is nearest.
            let end_of = |p: [f32; 3]| -> Option<(u16, u32)> {
                if let Some(f) = self.face_under(p) {
                    return Some((self.floor[f as usize], self.piece[f as usize]));
                }
                let fl = near(p)?;
                Some((fl, self.piece_near(fl, p)))
            };
            let (Some((fa, pa)), Some((fb, pb))) = (end_of(p), end_of(q)) else {
                continue;
            };
            if fa == fb && pa == pb {
                continue;
            }
            let end = (kind != "stairs" && kind != "drop").then_some(q);
            self.add_via(kind, fa, fb, p, end, q[2] - p[2], via);
            self.edge(pa, pb);
            if two_way {
                self.add_via(kind, fb, fa, q, end.map(|_| p), p[2] - q[2], via);
                self.edge(pb, pa);
            }
        }
        // The lifts and ladders the layouts place (a lift the events name
        // has its way already); the doorways.
        for &(kind, at) in &input.marks {
            let named = input.shafts.iter().any(|s| {
                [s.1, s.2]
                    .iter()
                    .any(|e| (e[0] - at[0]).hypot(e[1] - at[1]) < LINK_MERGE_M + SHAFT_R_M)
            });
            if kind == "ladder" || (kind == "lift" && !named) {
                self.shaft(kind, at);
            } else if kind != "lift" {
                self.doorway(at);
            }
        }
        let unreached = self.reach(entrance);
        (self.links, unreached)
    }

    /// A lift's or ladder's ways: the ground in its shaft, by stops; a
    /// ladder joins the stop at its foot to the next one up, a lift the
    /// stop its platform rests at to the nearest stop on another floor
    /// above and below it.
    fn shaft(&mut self, kind: &'static str, at: [f32; 3]) {
        let (below, above) = if kind == "ladder" {
            (LADDER_BELOW_M, LADDER_UP_M)
        } else {
            (LIFT_RANGE_M, LIFT_RANGE_M)
        };
        let mut ground: Vec<(f32, u16, u32)> = Vec::new();
        let r = SHAFT_R_M;
        for dy in [-r, -r / 2.0, 0.0, r / 2.0, r] {
            for dx in [-r, -r / 2.0, 0.0, r / 2.0, r] {
                if dx.hypot(dy) > r {
                    continue;
                }
                for (f, h) in self
                    .index
                    .faces_at(&self.mesh.faces, at[0] + dx, at[1] + dy)
                {
                    let fl = self.floor[f as usize];
                    if fl != NO_FLOOR && h >= at[2] - below && h <= at[2] + above {
                        ground.push((h, fl, f));
                    }
                }
            }
        }
        ground.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut stops: Vec<(f32, u16, u32)> = Vec::new();
        for g in ground {
            if stops.last().is_none_or(|s| g.0 - s.0 > STOP_M) {
                stops.push(g);
            }
        }
        if stops.len() < 2 {
            return;
        }
        let foot = (0..stops.len())
            .min_by(|&a, &b| {
                (stops[a].0 - at[2])
                    .abs()
                    .total_cmp(&(stops[b].0 - at[2]).abs())
            })
            .unwrap_or(0);
        let pairs: Vec<(usize, usize)> = if kind == "ladder" {
            if foot + 1 < stops.len() {
                vec![(foot, foot + 1)]
            } else {
                Vec::new()
            }
        } else {
            let other = |i: &usize| stops[*i].1 != stops[foot].1;
            let up = (foot + 1..stops.len()).find(other);
            let down = (0..foot).rev().find(other);
            [up, down]
                .into_iter()
                .flatten()
                .map(|j| (foot, j))
                .collect()
        };
        for (i, j) in pairs {
            let ((hi, fi, ai), (hj, fj, aj)) = (stops[i], stops[j]);
            let (pi, pj) = ([at[0], at[1], hi], [at[0], at[1], hj]);
            self.add(kind, fi, fj, pi, Some(pj), hj - hi);
            self.add(kind, fj, fi, pj, Some(pi), hi - hj);
            let (qi, qj) = (self.piece[ai as usize], self.piece[aj as usize]);
            self.edge(qi, qj);
            self.edge(qj, qi);
        }
    }

    /// Joins the pieces around a doorway (for the check only: a door
    /// leads along a floor).
    fn doorway(&mut self, at: [f32; 3]) {
        let mut around: Vec<u32> = Vec::new();
        let r = DOORWAY_R_M;
        for dy in [-r, -r / 2.0, 0.0, r / 2.0, r] {
            for dx in [-r, -r / 2.0, 0.0, r / 2.0, r] {
                if dx.hypot(dy) > r {
                    continue;
                }
                for (f, h) in self
                    .index
                    .faces_at(&self.mesh.faces, at[0] + dx, at[1] + dy)
                {
                    let p = self.piece[f as usize];
                    if p != u32::MAX
                        && h >= at[2] - DOORWAY_BELOW_M
                        && h <= at[2] + DOORWAY_ABOVE_M
                        && !around.contains(&p)
                    {
                        around.push(p);
                    }
                }
            }
        }
        for &a in &around {
            for &b in &around {
                self.edge(a, b);
            }
        }
    }

    fn reached(&self, start: u32) -> Vec<bool> {
        let mut seen = vec![false; self.edges.len()];
        seen[start as usize] = true;
        let mut list = vec![start];
        while let Some(p) = list.pop() {
            for &q in &self.edges[p as usize] {
                if !seen[q as usize] {
                    seen[q as usize] = true;
                    list.push(q);
                }
            }
        }
        seen
    }

    fn reach(&mut self, entrance: Option<u32>) -> Vec<Unreached> {
        let Some(start) = entrance.map(|f| self.piece[f as usize]) else {
            return Vec::new();
        };
        if start == u32::MAX {
            return Vec::new();
        }
        let mesh = self.mesh;
        let n = self.edges.len();
        let mut area = vec![0.0f32; n];
        let mut floor_of = vec![NO_FLOOR; n];
        let mut largest: Vec<Option<(u32, f32)>> = vec![None; n];
        for (f, &p) in self.piece.iter().enumerate() {
            if p == u32::MAX {
                continue;
            }
            let a = mesh.faces[f].area();
            area[p as usize] += a;
            floor_of[p as usize] = self.floor[f];
            if largest[p as usize].is_none_or(|l| a > l.1) {
                largest[p as usize] = Some((f as u32, a));
            }
        }
        // Falls deeper than a drop: from, to, where, the ground below.
        let falls: Vec<(u32, u32, [f32; 3], f32)> = mesh
            .long_drops
            .iter()
            .filter_map(|&(a, b, at)| {
                let (pa, pb) = (self.piece[a as usize], self.piece[b as usize]);
                if pa == u32::MAX || pb == u32::MAX || pa == pb {
                    return None;
                }
                let h = plane_at(&mesh.faces[b as usize].plane(), at[0], at[1]);
                Some((pa, pb, at, h))
            })
            .collect();
        loop {
            let seen = self.reached(start);
            let best = falls
                .iter()
                .filter(|f| {
                    seen[f.0 as usize] && !seen[f.1 as usize] && area[f.1 as usize] >= REACH_M2
                })
                .min_by(|a, b| (a.2[2] - a.3).total_cmp(&(b.2[2] - b.3)));
            let Some(&(pa, pb, at, h)) = best else {
                break;
            };
            self.add(
                "drop",
                floor_of[pa as usize],
                floor_of[pb as usize],
                at,
                None,
                h - at[2],
            );
            self.edge(pa, pb);
        }
        let seen = self.reached(start);
        (0..n)
            .filter(|&p| !seen[p] && area[p] >= REACH_M2)
            .filter_map(|p| {
                let (f, _) = largest[p]?;
                let c = mesh.faces[f as usize].centre();
                Some(Unreached {
                    floor: floor_of[p],
                    area: area[p].round(),
                    at: [round1(c[0]), round1(c[1]), round1(c[2])],
                })
            })
            .collect()
    }
}

/// Encodes a picture as a PNG file.
pub fn encode_png(p: &Picture) -> crate::Result<Vec<u8>> {
    crate::icons::encode_png(&crate::texture::Rgba {
        width: p.width,
        height: p.height,
        pixels: p.rgba.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid of square faces (`size` m) at height `h(x, y)`, joined by
    /// their edges, from `(x0, y0)`, `nx` by `ny`.
    fn sheet(
        mesh: &mut DungeonMesh,
        x0: f32,
        y0: f32,
        nx: usize,
        ny: usize,
        size: f32,
        h: impl Fn(f32, f32) -> f32,
    ) -> Vec<u32> {
        let base = mesh.faces.len() as u32;
        let mut ids = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = (x0 + i as f32 * size, y0 + j as f32 * size);
                let pt = |x: f32, y: f32| [x, y, h(x, y)];
                mesh.faces.push(PlanFace {
                    pts: vec![
                        pt(x, y),
                        pt(x + size, y),
                        pt(x + size, y + size),
                        pt(x, y + size),
                    ],
                });
                let id = base + (j * nx + i) as u32;
                ids.push(id);
                if i > 0 {
                    mesh.adj.push((id - 1, id, size));
                }
                if j > 0 {
                    mesh.adj.push((id - nx as u32, id, size));
                }
            }
        }
        ids
    }

    /// Two halls of 20 × 20 m, one 8 m over the other, and a ramp 4 m
    /// wide joining the lower hall's east side to the upper's.
    fn two_floors() -> (DungeonMesh, Vec<u32>, Vec<u32>, Vec<u32>) {
        let mut m = DungeonMesh::default();
        let lower = sheet(&mut m, 0.0, 0.0, 10, 10, 2.0, |_, _| 0.0);
        let upper = sheet(&mut m, 0.0, 0.0, 10, 10, 2.0, |_, _| 8.0);
        // The ramp: east of both halls, going up from x 20 to x 40 along
        // its length (a corridor out and back in a hairpin is the same
        // problem): faces 2 × 2, height rising 8 m over 20 m.
        let ramp = sheet(&mut m, 20.0, 0.0, 10, 2, 2.0, |x, _| (x - 20.0) * 0.4);
        // Joins: the lower hall's east edge (x = 20, rows 0 and 1) to the
        // ramp's west end; the ramp's east end to … the upper hall needs
        // a way back: a corridor at 8 m from the ramp's top back west, on
        // y 4..8, joined to the upper hall's east edge.
        for r in 0..2 {
            m.adj.push((lower[r * 10 + 9], ramp[r * 10], 2.0));
        }
        let back = sheet(&mut m, 20.0, 4.0, 10, 2, 2.0, |_, _| 8.0);
        for r in 0..2 {
            m.adj.push((ramp[r * 10 + 9], back[9], 2.0));
            m.adj.push((upper[(r + 2) * 10 + 9], back[r * 10], 2.0));
        }
        let mut upper_all = upper.clone();
        upper_all.extend(&back);
        (m, lower, upper_all, ramp)
    }

    #[test]
    fn one_floor_when_nothing_stacks() {
        let mut m = DungeonMesh::default();
        // A cave sloping 15 m down: heights differ, nothing lies over
        // anything.
        sheet(&mut m, 0.0, 0.0, 20, 5, 2.0, |x, _| -x * 0.4);
        let (floor, n) = split(&m);
        assert_eq!(n, 1);
        assert!(floor.iter().all(|&f| f == 0));
    }

    #[test]
    fn two_halls_over_each_other_are_two_floors() {
        let (m, lower, upper, ramp) = two_floors();
        let (floor, n) = split(&m);
        assert_eq!(n, 2);
        // The upper hall is floor 0 (highest first), the lower 1; each hall
        // whole on its floor.
        assert!(upper.iter().all(|&f| floor[f as usize] == 0));
        assert!(lower.iter().all(|&f| floor[f as usize] == 1));
        // The ramp is cut once, at its narrow width (two faces wide), not
        // through a hall: its faces are on one floor or the other, the
        // lower end with the lower hall.
        assert_eq!(floor[ramp[19] as usize], 0);
        let changes = (1..10)
            .filter(|&i| floor[ramp[i] as usize] != floor[ramp[i - 1] as usize])
            .count();
        assert!(changes <= 1);
    }

    #[test]
    fn a_small_overhang_is_no_second_floor() {
        let mut m = DungeonMesh::default();
        sheet(&mut m, 0.0, 0.0, 10, 10, 2.0, |_, _| 0.0);
        // A bridge 2 m wide and 10 m long, 6 m up (20 m²).
        sheet(&mut m, 4.0, 4.0, 5, 1, 2.0, |_, _| 6.0);
        let (_, n) = split(&m);
        assert_eq!(n, 1);
    }

    fn plan_of(m: &DungeonMesh, shafts: &[Shaft]) -> Plan {
        let input = PlanInput {
            shafts: shafts.to_vec(),
            ..Default::default()
        };
        build_plan(
            BlockId::from_parts(30, 2, 0, 0),
            MapName::Overworld,
            m,
            &input,
        )
        .unwrap()
        .0
    }

    #[test]
    fn points_inside_land_on_their_floor() {
        let (m, _, _, _) = two_floors();
        let plan = plan_of(&m, &[]);
        assert_eq!(plan.floors.len(), 2);
        // Standing in the lower hall, in the upper hall right over it, a
        // little in the air over the upper one (a jump), on the ramp's top.
        assert_eq!(plan.floor_at([10.0, 10.0, 0.0]), Some(1));
        assert_eq!(plan.floor_at([10.0, 10.0, 8.0]), Some(0));
        assert_eq!(plan.floor_at([10.0, 10.0, 9.5]), Some(0));
        assert_eq!(plan.floor_at([10.0, 10.0, 1.2]), Some(1));
        assert_eq!(plan.floor_at([38.5, 3.0, 8.0]), Some(0));
        // Far outside, or deep under everything: none.
        assert_eq!(plan.floor_at([200.0, 10.0, 0.0]), None);
        assert_eq!(plan.floor_at([10.0, 10.0, -30.0]), None);
    }

    #[test]
    fn floors_get_ways_between_them_and_pictures() {
        let (m, _, _, _) = two_floors();
        // A lift from the lower hall's corner to the upper's.
        let input = PlanInput {
            shafts: vec![("lift", [2.0, 18.0, 0.0], [2.0, 18.0, 8.0])],
            // A fog wall in the upper hall, a door nowhere near, the
            // dungeon's mark over the ramp's foot.
            marks: vec![("fog", [10.0, 2.0, 8.0]), ("door", [300.0, 2.0, 0.0])],
            entrance: Some([21.0, 1.0, 20.0]),
            joins: Vec::new(),
        };
        let (plan, pics) = build_plan(
            BlockId::from_parts(30, 2, 0, 0),
            MapName::Overworld,
            &m,
            &input,
        )
        .unwrap();
        assert_eq!(plan.block, "m30_02");
        assert_eq!(plan.marks.len(), 1);
        assert_eq!(
            (plan.marks[0].kind.as_str(), plan.marks[0].floor),
            ("fog", 0)
        );
        assert!(plan.entrance.is_some());
        assert_eq!(pics.len(), 2);
        assert_eq!(pics[0].width, plan.width);
        assert!(plan.width <= MAX_PX && plan.height <= MAX_PX);
        // The stair, from each floor, going up from the lower.
        let stairs: Vec<_> = plan.links.iter().filter(|l| l.kind == "stairs").collect();
        assert_eq!(stairs.len(), 2, "{:?}", plan.links);
        assert!(stairs.iter().all(|l| (l.from == 1) == (l.dh > 0.0)));
        let lifts: Vec<_> = plan.links.iter().filter(|l| l.kind == "lift").collect();
        assert_eq!(lifts.len(), 2);
        assert!(lifts.iter().any(|l| l.from == 1 && l.to == 0));
        // The pictures: floor where the hall is, nothing far outside it
        // except the other floor's faint ground.
        let px = |p: &Picture, x: f32, y: f32| {
            let i = (((y - plan.bounds[1]) / plan.res) as usize * p.width
                + ((x - plan.bounds[0]) / plan.res) as usize)
                * 4;
            p.rgba[i + 3]
        };
        assert_eq!(px(&pics[1], 10.0, 10.0), 255);
        assert_eq!(px(&pics[0], 10.0, 10.0), 255);
        // The ramp's top end is on the upper floor only: faint on the lower.
        assert!(px(&pics[1], 39.0, 1.0) < 255);
    }

    #[test]
    fn a_floor_may_span_any_height() {
        // A shaft-like ramp 320 m high on one floor: the height grid keeps
        // every metre (one byte per cell stopped at 254 m), and survives
        // the JSON.
        let mut m = DungeonMesh::default();
        sheet(&mut m, 0.0, 0.0, 100, 5, 2.0, |x, _| x * 1.6);
        let plan = plan_of(&m, &[]);
        assert_eq!(plan.floors.len(), 1);
        let back: Plan = serde_json::from_str(&serde_json::to_string(&plan).unwrap()).unwrap();
        for x in [1.0f32, 101.0, 199.0] {
            let h = x * 1.6;
            assert_eq!(back.floor_at([x, 5.0, h]), Some(0), "at {x}");
            let g = back.floors[0].grid.height(x, 5.0).unwrap();
            assert!((g - h).abs() <= 2.0, "{g} for {h}");
        }
    }

    /// A plan of made-up height grids (one 2 m cell each), to try
    /// `floor_at`.
    fn grids(floors: &[&[(usize, usize, f32)]]) -> Plan {
        let floors = floors
            .iter()
            .enumerate()
            .map(|(i, cells)| {
                let mut v = vec![0u16; 25];
                for &(cx, cy, h) in cells.iter() {
                    v[cy * 5 + cx] = 1 + h as u16;
                }
                FloorInfo {
                    low: 0.0,
                    high: 20.0,
                    area: 1.0,
                    image: format!("x_{i}.png"),
                    grid: FloorGrid {
                        x: 0.0,
                        y: 0.0,
                        w: 5,
                        h: 5,
                        base: 0.0,
                        cells: v,
                    },
                }
            })
            .collect();
        Plan {
            block: "m30_02".into(),
            map: "overworld".into(),
            bounds: [0.0, 0.0, 10.0, 10.0],
            res: 1.0,
            width: 10,
            height: 10,
            low: 0.0,
            high: 20.0,
            floors,
            links: Vec::new(),
            marks: Vec::new(),
            entrance: None,
            unreached: Vec::new(),
        }
    }

    #[test]
    fn the_own_cell_wins_over_a_neighbour() {
        // Floor 0 has ground only next to the spot, floor 1 right under
        // it, both at the spot's height: floor 1.
        let plan = grids(&[&[(1, 2, 10.0)], &[(2, 2, 10.0)]]);
        assert_eq!(plan.floor_at([5.0, 5.0, 10.0]), Some(1));
        // Where no floor has ground in the own cell, a neighbour counts.
        assert_eq!(plan.floor_at([7.0, 5.0, 10.0]), Some(1));
        // Nothing near: floor_at says none, floor_near the nearest.
        let plan = grids(&[&[(0, 0, 10.0)], &[(4, 4, 15.0)]]);
        assert_eq!(plan.floor_at([5.0, 5.0, 14.0]), None);
        assert_eq!(plan.floor_near([5.0, 5.0, 14.0]), Some(1));
    }

    #[test]
    fn specks_and_islands_are_left_out() {
        let mut m = DungeonMesh::default();
        let hall = sheet(&mut m, 0.0, 0.0, 10, 10, 2.0, |_, _| 0.0);
        // A lift's car far off, joined to nothing (4 m²); the top of a
        // doorframe over the hall, joined to it by a drop only (8 m²).
        let car = sheet(&mut m, 60.0, 0.0, 1, 1, 2.0, |_, _| 30.0);
        let frame = sheet(&mut m, 8.0, 8.0, 2, 1, 2.0, |_, _| 4.0);
        m.drops.push((frame[0], hall[44], [9.0, 9.0, 2.0]));
        let (floor, n) = split(&m);
        assert_eq!(n, 1);
        assert!(hall.iter().all(|&f| floor[f as usize] == 0));
        assert!(
            car.iter()
                .chain(&frame)
                .all(|&f| floor[f as usize] == NO_FLOOR)
        );
        // Their ground is not drawn: no picture pixel at the car.
        let plan = plan_of(&m, &[]);
        assert!(plan.bounds[2] < 60.0);
    }

    #[test]
    fn a_floor_is_not_made_of_rooms_at_unlike_heights() {
        // Floor A: a hall at 0 m and, apart from it, a room at 30 m; floor
        // B: a hall at 30 m elsewhere. The room goes to B.
        let mut m = DungeonMesh::default();
        let hall = sheet(&mut m, 0.0, 0.0, 10, 10, 2.0, |_, _| 0.0);
        let room = sheet(&mut m, 40.0, 0.0, 5, 5, 2.0, |_, _| 30.0);
        let other = sheet(&mut m, 0.0, 40.0, 10, 10, 2.0, |_, _| 31.0);
        let cells: Vec<_> = m.faces.iter().map(face_cells).collect();
        let mut adj: Vec<Vec<(u32, f32)>> = vec![Vec::new(); m.faces.len()];
        for &(a, b, w) in &m.adj {
            adj[a as usize].push((b, w));
            adj[b as usize].push((a, w));
        }
        let mut a = hall.clone();
        a.extend(&room);
        let parts = regroup(vec![a, other.clone()], &cells, &adj, &m.faces);
        assert_eq!(parts.len(), 2);
        let with_room = parts.iter().find(|p| p.contains(&room[0])).unwrap();
        assert!(with_room.contains(&other[0]) && !with_room.contains(&hall[0]));
    }

    /// Two halls of 20 × 20 m, one 30 m over the other, nothing between.
    fn far_apart() -> (DungeonMesh, Vec<u32>, Vec<u32>) {
        let mut m = DungeonMesh::default();
        let lower = sheet(&mut m, 0.0, 0.0, 10, 10, 2.0, |_, _| 0.0);
        let upper = sheet(&mut m, 0.0, 0.0, 10, 10, 2.0, |_, _| 30.0);
        (m, lower, upper)
    }

    fn plan_in(m: &DungeonMesh, input: PlanInput) -> Plan {
        build_plan(
            BlockId::from_parts(30, 2, 0, 0),
            MapName::Overworld,
            m,
            &input,
        )
        .unwrap()
        .0
    }

    #[test]
    fn a_long_fall_is_a_way_only_where_nothing_else_leads() {
        let (mut m, lower, upper) = far_apart();
        let input = || PlanInput {
            entrance: Some([1.0, 1.0, 30.0]),
            ..Default::default()
        };
        // No way down: the lower hall is listed as not reached.
        let plan = plan_in(&m, input());
        assert_eq!(plan.floors.len(), 2);
        assert_eq!(plan.unreached.len(), 1);
        assert_eq!(plan.unreached[0].floor, 1);
        // A fall off the upper hall's edge: a drop, and all reached.
        m.long_drops.push((upper[9], lower[9], [20.5, 1.0, 30.0]));
        let plan = plan_in(&m, input());
        assert!(plan.unreached.is_empty(), "{:?}", plan.unreached);
        let drops: Vec<_> = plan.links.iter().filter(|l| l.kind == "drop").collect();
        assert_eq!(drops.len(), 1);
        assert_eq!((drops[0].from, drops[0].to), (0, 1));
        // With a ladder between them, the fall is not needed.
        let mut with_ladder = input();
        with_ladder.marks.push(("ladder", [5.0, 5.0, 0.0]));
        let plan = plan_in(&m, with_ladder);
        assert!(plan.unreached.is_empty());
        assert!(plan.links.iter().all(|l| l.kind != "drop"));
    }

    #[test]
    fn ladders_and_lifts_join_the_floors_in_their_shaft() {
        let (m, _, _) = far_apart();
        // A ladder at the lower hall reaches the upper (30 m up); a lift
        // standing at the upper hall goes down to the lower; a lift the
        // events name already has its way and gets no second one.
        let input = PlanInput {
            marks: vec![
                ("ladder", [3.0, 3.0, 0.0]),
                ("lift", [18.0, 2.0, 30.0]),
                ("lift", [3.0, 15.0, 30.0]),
            ],
            shafts: vec![("lift", [4.0, 16.0, 30.0], [4.0, 16.0, 0.0])],
            entrance: Some([1.0, 1.0, 30.0]),
            ..Default::default()
        };
        let plan = plan_in(&m, input);
        let of = |kind: &str| -> Vec<(u16, u16)> {
            plan.links
                .iter()
                .filter(|l| l.kind == kind)
                .map(|l| (l.from, l.to))
                .collect()
        };
        assert_eq!(of("ladder"), vec![(1, 0), (0, 1)]);
        assert_eq!(of("lift").len(), 4, "{:?}", plan.links);
        // Each end shows on its floor; the lifts' and ladder's own marks
        // are left out where their ways are marked.
        assert!(plan.links.iter().all(|l| l.end.is_some()));
        assert!(
            plan.marks
                .iter()
                .all(|mk| mk.kind != "ladder" && mk.kind != "lift")
        );
        assert!(plan.unreached.is_empty());
    }

    #[test]
    fn a_way_listed_by_hand_joins_two_pieces() {
        let (m, _, _) = far_apart();
        let statue = Join {
            map: MapName::Overworld,
            from: [5.0, 5.0, 0.0],
            to: [5.0, 5.0, 30.0],
            two_way: true,
            kind: "lift",
            via: "ride the statue up",
        };
        // Entering at the lower hall, nothing leads up: the upper hall is
        // not reached.
        let input = || PlanInput {
            entrance: Some([1.0, 1.0, 0.0]),
            ..Default::default()
        };
        let plan = plan_in(&m, input());
        assert_eq!(plan.unreached.len(), 1);
        // The statue joins them: drawn as a lift both ways, with what the
        // player uses there, and nothing is left unreached.
        let mut with = input();
        with.joins.push(statue);
        let plan = plan_in(&m, with);
        assert!(plan.unreached.is_empty(), "{:?}", plan.unreached);
        let lifts: Vec<_> = plan.links.iter().filter(|l| l.kind == "lift").collect();
        assert_eq!(lifts.len(), 2, "{:?}", plan.links);
        assert!(
            lifts
                .iter()
                .all(|l| l.via.as_deref() == Some("ride the statue up") && l.end.is_some())
        );
        // A drop joins one way only: entering below, the hall above stays
        // unreached.
        let drop = Join {
            kind: "drop",
            two_way: false,
            from: [5.0, 5.0, 30.0],
            to: [5.0, 5.0, 0.0],
            ..statue
        };
        let plan = plan_in(
            &m,
            PlanInput {
                joins: vec![drop],
                ..input()
            },
        );
        assert_eq!(plan.unreached.len(), 1);
        assert_eq!(plan.unreached[0].floor, 0);
    }

    #[test]
    fn a_way_within_one_floor_gets_a_mark() {
        // A hall and, 30 m east at the same height, a room nothing joins:
        // one floor, two pieces.
        let mut m = DungeonMesh::default();
        sheet(&mut m, 0.0, 0.0, 10, 10, 2.0, |_, _| 0.0);
        sheet(&mut m, 50.0, 0.0, 5, 5, 2.0, |_, _| 0.5);
        let input = || PlanInput {
            entrance: Some([1.0, 1.0, 0.0]),
            ..Default::default()
        };
        let plan = plan_in(&m, input());
        assert_eq!(plan.floors.len(), 1);
        assert_eq!(plan.unreached.len(), 1);
        let mut with = input();
        with.joins.push(Join {
            map: MapName::Overworld,
            from: [19.0, 5.0, 0.0],
            to: [51.0, 5.0, 0.5],
            two_way: true,
            kind: "stairs",
            via: "across the bridge",
        });
        let plan = plan_in(&m, with);
        assert!(plan.unreached.is_empty(), "{:?}", plan.unreached);
        let ways: Vec<_> = plan.marks.iter().filter(|mk| mk.kind == "way").collect();
        assert_eq!(ways.len(), 1);
        assert_eq!(ways[0].via.as_deref(), Some("across the bridge"));
    }

    #[test]
    fn the_cache_rebuilds_on_a_new_plan_or_format() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-floorplan-tests");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let marks: BTreeMap<String, [f32; 3]> = [("m30_02".to_string(), [1.0, 2.0, 3.0])].into();
        let fp = fingerprint_of(PLANS_PLAN, "p1_v12_files", &marks);
        let manifest = PlansManifest {
            format: PLANS_FORMAT,
            fingerprint: fp.clone(),
            dungeons: [(
                "m30_02".to_string(),
                PlanSummary {
                    map: "overworld".into(),
                    floors: 2,
                    bounds: [0.0; 4],
                    faces: 10,
                    links: 0,
                    marks: 0,
                },
            )]
            .into(),
            skipped: Vec::new(),
            layout_error: None,
            build_seconds: 1.0,
        };
        let write = |m: &PlansManifest| {
            std::fs::write(dir.join(PLANS_INDEX), serde_json::to_string(m).unwrap()).unwrap()
        };
        write(&manifest);
        // A plan's file missing: built again.
        assert!(load_ready(&dir, &fp).is_none());
        std::fs::write(plan_path(&dir, "m30_02"), "{}").unwrap();
        assert_eq!(load_ready(&dir, &fp), Some(manifest.clone()));
        // A new plan number, other game files, other dungeon marks: built
        // again.
        assert!(
            load_ready(
                &dir,
                &fingerprint_of(PLANS_PLAN + 1, "p1_v12_files", &marks)
            )
            .is_none()
        );
        assert!(load_ready(&dir, &fingerprint_of(PLANS_PLAN, "p1_v13_files", &marks)).is_none());
        assert!(
            load_ready(
                &dir,
                &fingerprint_of(PLANS_PLAN, "p1_v12_files", &BTreeMap::new())
            )
            .is_none()
        );
        // Another file format.
        write(&PlansManifest {
            format: PLANS_FORMAT + 1,
            ..manifest
        });
        assert!(load_ready(&dir, &fp).is_none());
        assert_ne!(
            build_id(&fp),
            build_id(&fingerprint_of(PLANS_PLAN + 1, "p1_v12_files", &marks))
        );
    }

    /// A build that could not read a file is shown this evening, under an
    /// address of its own, and never taken as complete at the next start.
    #[test]
    fn plans_built_without_a_file_are_built_again() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-floorplan-unread-tests");
        let _ = std::fs::remove_dir_all(&dir);
        let none = |unread: &[&str]| Layouts {
            unread: unread.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let fp = fingerprint_of(PLANS_PLAN, "p1_v12_files", &BTreeMap::new());
        let keep = |unread: &[String], layouts: &ReadPassages| {
            let partial = dir.join("partial");
            std::fs::create_dir_all(&partial).unwrap();
            let layout_error = read_layouts(layouts).1;
            let m = PlansManifest {
                format: PLANS_FORMAT,
                fingerprint: kept_as(&fp, unread, layout_error.as_deref()),
                dungeons: BTreeMap::new(),
                skipped: vec!["m30_09: no ground".into()],
                layout_error,
                build_seconds: 1.0,
            };
            publish(&partial, &dir.join("plans"), &m).unwrap();
            (load_ready(&dir.join("plans"), &fp).is_some(), m)
        };
        // Everything read: kept, "no ground" or not.
        let (kept, whole) = keep(&[], &|| Ok(none(&[])));
        assert!(kept);
        // The layouts not opened, one layout or one navmesh not read.
        for (unread, layouts) in [
            (vec![], Err("open Data2.bdt: in use".to_string())),
            (vec![], Ok(none(&["m31_00_00_00"]))),
            (vec!["navmesh 3".to_string()], Ok(none(&[]))),
        ] {
            let (kept, m) = keep(&unread, &|| layouts.clone());
            assert!(!kept, "{m:?}");
            assert_ne!(build_id(&m.fingerprint), build_id(&whole.fingerprint));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_mods_layouts_are_part_of_the_plans_fingerprint() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-floorplan-mod-tests");
        let _ = std::fs::remove_dir_all(&dir);
        let stamped = || with_mods("fp".into(), &ModFiles::scan(std::slice::from_ref(&dir)));
        std::fs::create_dir_all(dir.join("menu")).unwrap();
        std::fs::write(dir.join("menu/icons.tpf.dcx"), "icons").unwrap();
        assert_eq!(stamped(), "fp", "no layouts: nobody builds again");
        std::fs::create_dir_all(dir.join("map/mapstudio")).unwrap();
        std::fs::write(dir.join("map/mapstudio/m31_00_00_00.msb.dcx"), "a").unwrap();
        let with = stamped();
        assert_ne!(with, "fp");
        std::fs::write(dir.join("map/mapstudio/m31_00_00_00.msb.dcx"), "ab").unwrap();
        assert_ne!(stamped(), with);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plans_read_back() {
        let (m, _, _, _) = two_floors();
        let plan = plan_of(&m, &[]);
        let json = serde_json::to_string(&plan).unwrap();
        let back: Plan = serde_json::from_str(&json).unwrap();
        assert_eq!(back, plan);
    }

    #[test]
    fn gaps_between_meshes_close_in_the_picture() {
        // Two rooms whose meshes end a metre short of each other.
        let mut m = DungeonMesh::default();
        sheet(&mut m, 0.0, 0.0, 5, 5, 2.0, |_, _| 0.0);
        sheet(&mut m, 11.0, 0.0, 5, 5, 2.0, |_, _| 0.0);
        let (plan, pics) = build_plan(
            BlockId::from_parts(31, 0, 0, 0),
            MapName::Overworld,
            &m,
            &PlanInput::default(),
        )
        .unwrap();
        let p = &pics[0];
        let i = (((5.0 - plan.bounds[1]) / plan.res) as usize * p.width
            + ((10.5 - plan.bounds[0]) / plan.res) as usize)
            * 4;
        assert_eq!(p.rgba[i + 3], 255, "the gap is drawn as floor");
    }
}

/// A dungeon in the plans' index.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanSummary {
    pub map: String,
    pub floors: usize,
    pub bounds: [f32; 4],
    pub faces: usize,
    pub links: usize,
    pub marks: usize,
}

/// The plans' index (`dungeons/plans.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlansManifest {
    pub format: u32,
    /// The game files, conversion rows and dungeon marks they were built
    /// from.
    pub fingerprint: String,
    pub dungeons: BTreeMap<String, PlanSummary>,
    /// Dungeons that could not be read, with the reason.
    pub skipped: Vec<String>,
    /// Why the map layouts could not be read (the plans then have no doors
    /// or lifts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_error: Option<String>,
    pub build_seconds: f32,
}

/// Writes a plan and its floors' pictures into a plans folder; returns
/// its line of the index.
pub fn write_plan(
    dir: &Path,
    plan: &Plan,
    pictures: &[Picture],
    faces: usize,
) -> Result<PlanSummary> {
    for (f, pic) in plan.floors.iter().zip(pictures) {
        std::fs::write(dir.join(&f.image), encode_png(pic)?)
            .map_err(|e| format!("write {}: {e}", f.image))?;
    }
    let json = serde_json::to_string(plan).map_err(|e| e.to_string())?;
    std::fs::write(plan_path(dir, &plan.block), json)
        .map_err(|e| format!("write {}: {e}", plan.block))?;
    Ok(PlanSummary {
        map: plan.map.clone(),
        floors: plan.floors.len(),
        bounds: plan.bounds,
        faces,
        links: plan.links.len(),
        marks: plan.marks.len(),
    })
}

/// What happens while [`ensure_plans`] works.
#[derive(Clone, Debug, PartialEq)]
pub enum PlanEvent {
    /// Dungeons done and in all.
    Building(usize, usize),
    Ready(PlansManifest),
    Failed(String),
}

/// Identifies what the plans are built from: the plans' format and plan,
/// the game's archives and conversion rows (as the paths do), the
/// dungeons' marks and the mods' layouts and scripts (nothing without
/// such files).
pub fn fingerprint(
    game_dir: &Path,
    mapper: &WorldMapper,
    entrances: &BTreeMap<String, [f32; 3]>,
    mods: &ModFiles,
) -> Result<String> {
    let paths = crate::pathgraph::fingerprint(game_dir, mapper)?;
    let fp = fingerprint_of(PLANS_PLAN, &paths, entrances);
    Ok(with_mods(fp, mods))
}

/// `fingerprint` with the mods' files the passages are read from.
fn with_mods(fingerprint: String, mods: &ModFiles) -> String {
    match mods.stamp(&["/map/mapstudio", "/event"]) {
        s if s.is_empty() => fingerprint,
        s => format!("{fingerprint}_{s}"),
    }
}

/// The fingerprint for a plan number, the paths' fingerprint (game files,
/// conversion rows) and the dungeons' marks.
fn fingerprint_of(plan: u32, paths: &str, entrances: &BTreeMap<String, [f32; 3]>) -> String {
    let marks = serde_json::to_string(entrances).unwrap_or_default();
    format!(
        "f{PLANS_FORMAT}_v{plan}_{paths}_{:016x}",
        crate::fnv64(marks.as_bytes())
    )
}

/// A short id of a build, for the files' URLs.
pub fn build_id(fingerprint: &str) -> String {
    format!("{:012x}", crate::fnv64(fingerprint.as_bytes()) >> 16)
}

/// The plans in `dir` if they were built from these files.
pub fn load_ready(dir: &Path, fingerprint: &str) -> Option<PlansManifest> {
    let text = std::fs::read_to_string(dir.join(PLANS_INDEX)).ok()?;
    let m: PlansManifest = serde_json::from_str(&text).ok()?;
    let all_there = m.dungeons.keys().all(|b| plan_path(dir, b).is_file());
    (m.format == PLANS_FORMAT && m.fingerprint == fingerprint && all_there).then_some(m)
}

/// A dungeon's plan file.
pub fn plan_path(dir: &Path, block: &str) -> PathBuf {
    dir.join(format!("{block}.json"))
}

/// Makes sure the floor plans in `<data_dir>/dungeons` were built from
/// these game files, building them if not. `entrances`: each dungeon's
/// mark on the map (short block name: pixel and height); `layouts`: the
/// passages and connections (doors, fog walls, lifts) of the game with the
/// files of `mods`, read only when the plans are built.
#[allow(clippy::too_many_arguments)]
pub fn ensure_plans(
    game_dir: &Path,
    data_dir: &Path,
    oodle: &dyn Decompress,
    mapper: &WorldMapper,
    entrances: &BTreeMap<String, [f32; 3]>,
    mods: &ModFiles,
    layouts: &ReadPassages,
    on: &mut dyn FnMut(PlanEvent),
) {
    let result = (|| -> Result<PlansManifest> {
        let fp = fingerprint(game_dir, mapper, entrances, mods)?;
        let dir = data_dir.join(PLANS_DIR);
        if let Some(m) = load_ready(&dir, &fp) {
            return Ok(m);
        }
        build_all(
            game_dir,
            &dir,
            oodle,
            mapper,
            entrances,
            layouts,
            &fp,
            &mut |d, t| on(PlanEvent::Building(d, t)),
        )
    })();
    on(match result {
        Ok(m) => PlanEvent::Ready(m),
        Err(e) => PlanEvent::Failed(e),
    });
}

/// What a dungeon's plan shows besides its ground, from the layouts: the
/// lifts with both ends in `bounds` (pixels, grown by a few metres), the
/// passages there.
fn input_of(
    map: MapName,
    bounds: [f32; 4],
    layouts: &crate::pathgraph::Layouts,
    entrance: Option<[f32; 3]>,
) -> PlanInput {
    const ROOM: f32 = 4.0;
    let inside = |p: &[f32; 3]| {
        p[0] >= bounds[0] - ROOM
            && p[0] <= bounds[2] + ROOM
            && p[1] >= bounds[1] - ROOM
            && p[1] <= bounds[3] + ROOM
    };
    let mut input = PlanInput {
        entrance,
        ..Default::default()
    };
    for l in &layouts.links {
        if l.kind == LinkKind::Lift
            && l.from.map == map
            && l.to.map == map
            && inside(&l.from.at)
            && inside(&l.to.at)
        {
            input.shafts.push(("lift", l.from.at, l.to.at));
        }
    }
    for p in &layouts.passages {
        let at = to_point(p.at);
        if p.map == map && inside(&at) {
            input.marks.push((p.kind.as_str(), at));
        }
    }
    for j in &layouts.joins {
        if j.map == map && inside(&j.from) && inside(&j.to) {
            input.joins.push(*j);
        }
    }
    input
}

#[allow(clippy::too_many_arguments)]
fn build_all(
    game_dir: &Path,
    dir: &Path,
    oodle: &dyn Decompress,
    mapper: &WorldMapper,
    entrances: &BTreeMap<String, [f32; 3]>,
    layouts: &ReadPassages,
    fp: &str,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<PlansManifest> {
    let started = Instant::now();
    let dlc = crate::dlc_installed(game_dir);
    let plan: Vec<_> = crate::pathgraph::plan(mapper, dlc)
        .into_iter()
        .filter(|p| crate::inside::is_small(p.2.block))
        .collect();
    let paths: Vec<String> = plan.iter().map(|p| p.1.clone()).collect();
    let mut source = Navmeshes::open(game_dir, &paths, dlc)?;
    if source.found() == 0 {
        return Err("no dungeon navmeshes found in the game files".into());
    }
    let total = source.found();
    progress(0, total);
    let (layouts, layout_error) = read_layouts(layouts);
    let partial = dir.with_file_name(format!("{PLANS_DIR}.partial"));
    if partial.exists() {
        std::fs::remove_dir_all(&partial)
            .map_err(|e| format!("clear {}: {e}", partial.display()))?;
    }
    std::fs::create_dir_all(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
    let mut dungeons = BTreeMap::new();
    let mut skipped = Vec::new();
    let mut done = 0;
    for (i, (map, _, at)) in plan.iter().enumerate() {
        let Some(meshes) = source.read(i, oodle) else {
            continue;
        };
        let name = short_name(at.block);
        match meshes {
            Ok(meshes) => {
                let mesh = DungeonMesh::of_block(at, &meshes);
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for f in &mesh.faces {
                    let fb = f.bbox();
                    b = [
                        b[0].min(fb[0]),
                        b[1].min(fb[1]),
                        b[2].max(fb[2]),
                        b[3].max(fb[3]),
                    ];
                }
                let input = input_of(*map, b, &layouts, entrances.get(&name).copied());
                match build_plan(at.block, *map, &mesh, &input) {
                    Some((p, pictures)) => {
                        let summary = write_plan(&partial, &p, &pictures, mesh.faces.len())?;
                        dungeons.insert(name, summary);
                    }
                    None => skipped.push(format!("{name}: no ground")),
                }
            }
            Err(e) => skipped.push(format!("{name}: {e}")),
        }
        done += 1;
        progress(done, total);
    }
    let manifest = PlansManifest {
        format: PLANS_FORMAT,
        fingerprint: kept_as(fp, source.unread(), layout_error.as_deref()),
        dungeons,
        skipped,
        layout_error,
        build_seconds: started.elapsed().as_secs_f32(),
    };
    drop(source);
    publish(&partial, dir, &manifest)?;
    Ok(manifest)
}

/// The passages and connections, and why they are missing or not complete.
fn read_layouts(read: &ReadPassages) -> (Layouts, Option<String>) {
    match read() {
        Ok(l) => {
            let error =
                (!l.unread.is_empty()).then(|| format!("could not read {}", l.unread.join(", ")));
            (l, error)
        }
        Err(e) => (Layouts::default(), Some(e)),
    }
}

/// The fingerprint a build is kept under: `fp`, unless a file could not be
/// read. Such plans are shown, and built again at the next start.
fn kept_as(fp: &str, unread: &[String], layout_error: Option<&str>) -> String {
    let mut unread = unread.to_vec();
    unread.extend(layout_error.map(str::to_string));
    Unread::mark(&unread, fp)
}

/// Writes the index of a finished build and puts it in the place of the one
/// before.
fn publish(partial: &Path, dir: &Path, manifest: &PlansManifest) -> Result<()> {
    let json = serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?;
    std::fs::write(partial.join(PLANS_INDEX), json).map_err(|e| format!("write index: {e}"))?;
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| format!("replace {}: {e}", dir.display()))?;
    }
    std::fs::rename(partial, dir).map_err(|e| format!("rename plans folder: {e}"))
}
