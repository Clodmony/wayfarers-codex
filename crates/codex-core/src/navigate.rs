//! Walking paths to the next waypoint, kept up to date beside the game.
//!
//! The DLL builds the path graphs after the maps (`codex_map::pathgraph`)
//! and tells the hub where they are ([`PathsStatus`]). A background thread
//! ([`crate::server::start_paths`]) then follows the live position: it
//! finds the walking path from the player to the active route's next
//! waypoint on the same map with A* ([`crate::paths`]), and finds it again
//! when the waypoint changes, when the player changes maps, and when the
//! player leaves it: more than [`STRAY_M`] off it, or more than
//! [`LEAVING_M`] off and not coming back for [`LEAVING_S`] seconds (a
//! parallel way, a turn the path did not take; not a step around a tree).
//! Leaving it starts a search every [`SEARCH_GAP_S`] seconds at most, and
//! a new path that is the old way again is dropped, so the drawn line
//! does not move for nothing. Never on the game thread. With no path (no ground known there, or not reachable on foot:
//! a lift, a cave, another island) the page gets a straight line and the
//! reason.
//!
//! The graphs are read from the data folder when first needed and kept.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;

use crate::coords::MapName;
use crate::paths::{
    Found, Graph, InsideDungeon, Link, LinkEnd, NoPath, NoteKind, Point, Route, Via, WayNote, World,
};
use crate::server::MapState;
use crate::store::Store;
use crate::tracker::{Position, Status};

/// How far the player may stray from the path before it is found again
/// (metres).
pub const STRAY_M: f32 = 15.0;
/// Farther off the path than this (metres) for [`LEAVING_S`] seconds
/// without coming back towards it, and by then at least
/// [`LEAVING_MORE_M`] farther off than at first: the player has left the
/// path, and it is found again.
pub const LEAVING_M: f32 = 7.0;
pub const LEAVING_S: f64 = 2.5;
pub const LEAVING_MORE_M: f32 = 2.0;
/// Coming back towards the path by this much (metres) starts the count
/// again: a step around an enemy, a tree or a corner.
const COMING_BACK_M: f32 = 1.5;
/// The least time between two searches started by leaving the path
/// (seconds).
pub const SEARCH_GAP_S: f64 = 2.0;
/// With no walking path (a straight line), a search is tried again after
/// the player moved this far (metres).
pub const RETRY_MOVED_M: f32 = 30.0;
/// A new path is the old way again when it leads straight back onto the
/// old one: past its first stretch ([`SAME_WAY_BACK`] times as long as
/// the player is off the old path, [`SAME_WAY_AFTER_M`] at least) it
/// stays within [`SAME_WAY_M`] of it. The old one is then kept, unless
/// the player is more than [`SAME_WAY_REACH_M`] from it. A path that
/// runs beside the old one for a while (open ground) is a new way.
const SAME_WAY_M: f32 = 4.0;
const SAME_WAY_BACK: f32 = 1.5;
const SAME_WAY_AFTER_M: f32 = 10.0;
const SAME_WAY_REACH_M: f32 = 30.0;
/// A path that ends farther than this above or below its waypoint's
/// height did not reach the waypoint's floor (metres). Graces inside a
/// cave's mouth lie up to a few metres under the ground the path ends on.
pub const OFF_FLOOR_M: f32 = 8.0;
/// The most waypoints a route-planning request may join.
pub const MAX_PLAN_POINTS: usize = 200;

/// Whether the path graphs are there (`/api/path`, `status`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PathsStatus {
    /// `off` (not started: an unsupported game version, or no data
    /// folder), `building`, `ready`, `failed`.
    pub state: MapState,
    /// Blocks read and in all, while building.
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
    /// Waiting for the game's conversion rows before building.
    pub waiting: bool,
    /// The maps with a graph.
    pub maps: Vec<MapName>,
}

/// The waypoint a path leads to.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Target {
    pub route: String,
    pub waypoint: u32,
    pub name: String,
    pub map: MapName,
    pub x: f32,
    pub y: f32,
    /// The waypoint's height, when it has one (a place, an item).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f32>,
    /// The small dungeon it lies in (`m32_07`), when it was put on a
    /// grace, a boss or an item in there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dungeon: Option<String>,
}

impl Target {
    /// The active route's next waypoint, if any.
    pub fn next(store: &Store) -> Option<Target> {
        let id = store.active()?;
        let route = store.route(id)?;
        let w = route.waypoints.get(route.next?)?;
        Some(Target {
            route: route.id.clone(),
            waypoint: w.id,
            name: w.name.clone(),
            map: w.map,
            x: w.x,
            y: w.y,
            h: w.h,
            dungeon: w.dungeon.clone(),
        })
    }
}

/// One map's part of a path that goes across maps.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PathPart {
    pub map: MapName,
    /// Pixel x, pixel y and height of each point.
    pub points: Vec<Point>,
    pub length_m: f32,
    /// The drops along it that hurt, its ladders and lifts (stage 61).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<WayNote>,
    /// The last point is no walking way ([`PathInfo::ends_short`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ends_short: bool,
}

/// A connection on a path: the lift, well, sending gate or coffin between
/// two of its parts.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PathVia {
    /// `lift`, `portal`, `coffin`, `descent`, `dungeon` (a walk through a
    /// dungeon without a graph), `warp` (the game carries the player),
    /// `spring` (a spiritspring), `unmapped` (a stretch on foot the
    /// graphs do not hold).
    pub kind: &'static str,
    /// Where it leads in height: `down`, `up`, or `across` (a sending
    /// gate has no direction).
    pub dir: &'static str,
    /// What the game asks for before it can be taken, if anything.
    pub needs: Option<String>,
    /// What it is called (a dungeon's name, how a warp is taken), when
    /// it has a name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub from: LinkEnd,
    pub to: LinkEnd,
}

impl PathVia {
    fn of(v: &Via) -> PathVia {
        let dh = v.to.at[2] - v.from.at[2];
        PathVia {
            kind: v.kind.as_str(),
            dir: match v.kind {
                crate::paths::LinkKind::Portal
                | crate::paths::LinkKind::Coffin
                | crate::paths::LinkKind::Dungeon
                | crate::paths::LinkKind::Unmapped
                | crate::paths::LinkKind::Warp => "across",
                _ if dh < 0.0 => "down",
                _ => "up",
            },
            needs: v.needs.clone(),
            name: v.name.clone(),
            from: v.from,
            to: v.to,
        }
    }
}

fn parts_of(r: Route) -> (Vec<PathPart>, Vec<PathVia>) {
    let via = r.via.iter().map(PathVia::of).collect();
    let parts = r
        .parts
        .into_iter()
        .map(|p| PathPart {
            map: p.map,
            points: p.points,
            length_m: p.length_m,
            notes: p.notes,
            ends_short: p.ends_short,
        })
        .collect();
    (parts, via)
}

/// The path to the next waypoint, as the page and the in-game trail get
/// it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PathInfo {
    pub target: Target,
    /// The map the path is on (the player's).
    pub map: MapName,
    /// Where the player was when it was found (pixel).
    pub from: [f32; 2],
    /// A walking path; false: a straight line, for `reason`.
    pub found: bool,
    /// Why there is no walking path: `unreachable`, `start_off_mesh`,
    /// `no_graph` (none for this map, or not built yet), `other_map` (the
    /// waypoint is on another map and no connection leads there: no line
    /// at all).
    pub reason: Option<&'static str>,
    /// Pixel x, pixel y and height (metres; 0 when unknown) of each point,
    /// from the player to the waypoint; of a path through connections
    /// (`via`), to the first of them: the part on the player's map.
    pub points: Vec<Point>,
    /// A path through connections (a well's lift down to the underground,
    /// a sending gate): each map's part in order, the first one `points`.
    /// Empty for a path that needs none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PathPart>,
    /// The connections between the parts, one fewer than parts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<PathVia>,
    /// The path ends this far above (+) or below (−) the waypoint's own
    /// height, in metres: no way to the waypoint's floor is known from
    /// here, so the path ends on the nearest ground over or under it (the
    /// top of a wall with the door at its foot). None when it ends on the
    /// waypoint's floor, or the waypoint has no height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_off_m: Option<f32>,
    /// The walking path ends short of the waypoint
    /// ([`crate::paths::END_HOP_M`]): the last of `points` is the waypoint,
    /// straight across ground no walking path covers. The page draws that
    /// hop as the crow flies and the game not at all.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ends_short: bool,
    /// The waypoint lies inside a small dungeon and no way to it is known
    /// from where the player is (outside that dungeon): the path leads to
    /// the dungeon's entrance instead, and the rest of the way is inside
    /// (stage 50). The path is found, ends there, and `ends_off_m` is
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrance: Option<Entrance>,
    /// A path that starts inside a small dungeon and leaves it: the index
    /// in `points` of its first point on the land, past the mouth. None
    /// for a path from the land, or one that ends inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out: Option<usize>,
    /// On foot along all parts; the straight distance when not found.
    pub length_m: f32,
    pub straight_m: f32,
    /// Time the search took.
    pub millis: f32,
    /// Counts up with every new path.
    pub seq: u64,
    /// The path goes round a waypoint just reached (stage 31): see
    /// [`Corner`]. None for a path searched from the player.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<Corner>,
    /// What the guide names along `points` (stage 61): the drops that
    /// hurt (the ledge, how deep, about how much health; a deadly drop
    /// is never on a path), the ladders and the lifts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<WayNote>,
    /// The way to the waypoint is closed in the player's world (stage
    /// 57): the path leads to the closed door or gate and ends there, and
    /// this says what opens it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<crate::ways::Blocked>,
    /// A much shorter way than the path is closed (stage 57): what opens
    /// it. The path itself goes round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shorter_closed: Option<crate::ways::Blocked>,
    /// Whether the player's world state was read (stage 57): false, every
    /// way counts as open (a page without the game, an old save).
    #[serde(default)]
    pub world_state: bool,
}

/// The entrance a path leads to in place of a waypoint inside a small
/// dungeon ([`PathInfo::entrance`]): the dungeon (`m32_07`), its mark
/// on the map (pixel x, y and height) and its name.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entrance {
    pub dungeon: String,
    pub at: Point,
    /// The dungeon's name, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The small dungeon a waypoint lies in on graph `g`: the one it was put
/// in (`dungeon`), or else the one whose ground at its height `h` is the
/// nearest. None for a waypoint without a height or on the land.
pub fn dungeon_of_target<'a>(
    g: &'a Graph,
    dungeon: Option<&str>,
    to: [f32; 2],
    h: Option<f32>,
) -> Option<&'a InsideDungeon> {
    match dungeon {
        Some(id) => g.dungeon(id),
        None => g.dungeon_at(to, h?),
    }
}

/// The fallback for a waypoint inside a small dungeon (stage 50): when the
/// search from `from` found no way to the waypoint's floor (`found` is
/// none, or it ends more than [`OFF_FLOOR_M`] above or below `h`) and the
/// player is not in that dungeon, the walking path to the dungeon's
/// entrance (its mark on the map), not to the land over the waypoint.
/// None when the waypoint is not inside one, the player is in it, it has
/// no entrance, or no way to the entrance is known either.
pub fn to_entrance(
    g: &Graph,
    from: Point,
    have_height: bool,
    dungeon: Option<&str>,
    to: [f32; 2],
    h: Option<f32>,
    found: Option<&[Point]>,
) -> Option<(Found, Entrance)> {
    let d = dungeon_of_target(g, dungeon, to, h)?;
    let reached = match (found.and_then(|p| p.last()), h) {
        (Some(end), Some(h)) => (end[2] - h).abs() <= OFF_FLOOR_M,
        (Some(_), None) => true,
        (None, _) => false,
    };
    if reached
        || g.dungeon_of_start(&from, have_height)
            .is_some_and(|x| x.id == d.id)
    {
        return None;
    }
    let e = d.entrance?;
    let f = g.find(from, have_height, [e[0], e[1]], Some(e[2])).ok()?;
    // Not to the land over the entrance either (a mark the ground does
    // not reach).
    let end = *f.points.last()?;
    ((end[2] - e[2]).abs() <= OFF_FLOOR_M).then(|| {
        (
            f,
            Entrance {
                dungeon: d.id.clone(),
                at: e,
                name: d.name.clone(),
            },
        )
    })
}

/// A waypoint the route ticked off last (reached, not skipped), and the
/// route's reach radius: what the way to the next waypoint may still go
/// round ([`Follower::turn`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reached {
    pub waypoint: u32,
    pub radius_m: f32,
}

/// Where a path turns at a waypoint reached early (stage 31): within the
/// route's reach radius the waypoint is ticked off before the player
/// stands on it, and the way to the next one goes on round it as it was
/// laid (the rest of the path to it, then the leg from it to the next),
/// not across the corner from where the player happens to be.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Corner {
    /// The index in the path's points of the reached waypoint's point.
    /// The way leads there until the player has passed it
    /// ([`corner_passed`]).
    pub at: usize,
    /// The waypoint the golden line's lights are counted from, and where
    /// it lies along the points (metres on the ground plane from the
    /// first point; below zero when it is cut off behind them): the
    /// waypoint the way first turned at, so the lights that stand keep
    /// their numbers through the hand-over (`line::Line::spots`).
    pub keys_from: u32,
    pub keys_at: f32,
    /// The player has passed it (the path thread saw it so once): the
    /// way goes on from it, also when the player turns back towards it.
    #[serde(default)]
    pub passed: bool,
}

/// A reached waypoint is passed once the player is this near it
/// (metres), beyond it along the way, or this much nearer the way on
/// from it ([`PASSED_ON_M`] of it) than the way up to it.
pub const PASSED_M: f32 = 4.0;
pub const PASSED_BY_M: f32 = 2.0;
pub const PASSED_ON_M: f32 = 60.0;
/// The way goes round a reached waypoint only while the player is within
/// the route's reach radius of it and this much more (metres): the path
/// thread looks five times a second, a player on Torrent covers a few
/// metres meanwhile. A waypoint ticked off from farther (by hand on the
/// page) is not gone round.
pub const CORNER_SLACK_M: f32 = 15.0;

fn flat2(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The segment of `points` nearest `p` (index of its first point) and
/// how far along it the nearest point lies, unclamped (below 0: before
/// it, above 1: beyond it).
fn nearest_segment(points: &[[f32; 2]], p: [f32; 2]) -> Option<(usize, f32)> {
    let mut best: Option<(f32, usize, f32)> = None;
    for i in 0..points.len().saturating_sub(1) {
        let (a, b) = (points[i], points[i + 1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 < 1e-6 {
            0.0
        } else {
            ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2
        };
        let c = t.clamp(0.0, 1.0);
        let d = flat2([a[0] + c * dx, a[1] + c * dy], p);
        if best.is_none_or(|(bd, ..)| d < bd) {
            best = Some((d, i, t));
        }
    }
    best.map(|(_, i, t)| (i, t))
}

/// Distance from `p` to the polyline `points` (flat).
fn off_line(points: &[[f32; 2]], p: [f32; 2]) -> f32 {
    nearest_segment(points, p).map_or(f32::INFINITY, |(i, t)| {
        let (a, b) = (points[i], points[(i + 1).min(points.len() - 1)]);
        let t = t.clamp(0.0, 1.0);
        flat2([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])], p)
    })
}

/// Whether a player at `p` has passed the corner at `points[at]`: nearer
/// to it than [`PASSED_M`]; beyond it (the nearest point of the way up to
/// it is the corner itself, and the player stands past the end of the way
/// there); or on the way on: [`PASSED_BY_M`] nearer its first
/// [`PASSED_ON_M`] than the way up to the corner (a sharp corner cut
/// short). The page does the same (`web/paths.js`, `cornerPassed`).
pub fn corner_passed(points: &[[f32; 2]], at: usize, p: [f32; 2]) -> bool {
    let Some(corner) = points.get(at) else {
        return true;
    };
    if at == 0 || flat2(*corner, p) < PASSED_M {
        return true;
    }
    if matches!(nearest_segment(&points[..=at], p), Some((i, t)) if i + 1 == at && t >= 1.0) {
        return true;
    }
    let mut end = at + 1;
    let mut s = 0.0;
    while end < points.len() && s < PASSED_ON_M {
        s += flat2(points[end - 1], points[end]);
        end += 1;
    }
    end > at + 1 && off_line(&points[at..end], p) + PASSED_BY_M < off_line(&points[..=at], p)
}

/// Whether a player at `p` is still short of the corner at `points[at]`:
/// within [`PASSED_M`] of it, and not beyond the end of the way up to it.
/// Passed or not, the way then still leads through the corner's point:
/// round a sharp corner the point after it can be nearer than the corner
/// itself, and the way would cut it.
pub fn corner_short_of(points: &[[f32; 2]], at: usize, p: [f32; 2]) -> bool {
    let Some(corner) = points.get(at) else {
        return false;
    };
    at > 0
        && flat2(*corner, p) < PASSED_M
        && !matches!(nearest_segment(&points[..=at], p), Some((i, t)) if i + 1 == at && t >= 1.0)
}

/// Flat metres along `points` from the first to each.
fn along(points: &[Point]) -> Vec<f32> {
    let mut s = 0.0;
    let mut out = Vec::with_capacity(points.len());
    for (i, q) in points.iter().enumerate() {
        if i > 0 {
            s += (q[0] - points[i - 1][0]).hypot(q[1] - points[i - 1][1]);
        }
        out.push(s);
    }
    out
}

/// The way on to the next waypoint round the one just reached
/// ([`Corner`]): the rest of `old` (the path to the reached waypoint),
/// the waypoint's own point, then `leg` (the walking path from it to the
/// next one, as [`onward_legs`] finds it). `here`: the player's pixel.
/// None when `old` is not a walking path to that waypoint, or the player
/// is farther from it than the reach radius allows. Also where the way
/// reaches the land out of a small dungeon ([`PathInfo::out`]): `old`'s,
/// or else the leg's (`leg_out`, an index in `leg`).
pub fn round_corner(
    old: &PathInfo,
    here: [f32; 2],
    reached: Reached,
    leg: &[Point],
    leg_out: Option<usize>,
) -> Option<(Vec<Point>, Corner, Option<usize>)> {
    let t = &old.target;
    let near = flat2([t.x, t.y], here) <= reached.radius_m + CORNER_SLACK_M;
    if !old.found
        || old.ends_short
        || !old.via.is_empty()
        || t.waypoint != reached.waypoint
        || old.points.is_empty()
        || leg.is_empty()
        || !near
    {
        return None;
    }
    // From the point before the one nearest the player (behind the
    // corner the old path had, if it had one).
    let flat: Vec<[f32; 2]> = old.points.iter().map(|q| [q[0], q[1]]).collect();
    let up_to = old
        .corner
        .filter(|c| !c.passed && !corner_passed(&flat, c.at, here))
        .map_or(flat.len(), |c| c.at + 1);
    let nearest = (0..up_to)
        .min_by(|&i, &j| flat2(flat[i], here).total_cmp(&flat2(flat[j], here)))
        .unwrap_or(0);
    let start = nearest.saturating_sub(1);
    let cut = along(&old.points)[start];
    let mut points: Vec<Point> = old.points[start..].to_vec();
    let end = *points.last()?;
    // The waypoint's point, at the height the path arrived at (as the
    // line lays it: waypoints have none of their own).
    let corner_point = [t.x, t.y, end[2]];
    if flat2([end[0], end[1]], [t.x, t.y]) > 0.01 {
        points.push(corner_point);
    }
    let at = points.len() - 1;
    let first = usize::from(flat2([leg[0][0], leg[0][1]], [t.x, t.y]) <= 0.01);
    let leg_at = points.len();
    points.extend_from_slice(&leg[first..]);
    let out = match old.out {
        Some(o) if o >= start => Some(o - start),
        _ => leg_out
            .filter(|o| *o >= first && *o < leg.len())
            .map(|o| leg_at + o - first),
    };
    let (keys_from, keys_at) = match old.corner {
        Some(c) => (c.keys_from, c.keys_at - cut),
        None => (t.waypoint, along(&points)[at]),
    };
    Some((
        points,
        Corner {
            at,
            keys_from,
            keys_at,
            passed: false,
        },
        out,
    ))
}

/// How much shorter a closed way must be than the open path to be told
/// (`shorter_closed`): the closed one at most this part of it, and at
/// least [`SHORTER_BY_M`] shorter.
const SHORTER_PART: f32 = 0.6;
const SHORTER_BY_M: f32 = 100.0;

/// Says why a path's way is closed in the player's world (stage 57): when
/// the search on the graph as the world leaves it (`info`) found no way to
/// the waypoint's floor, the search on the graph as read (`raw`, every way
/// open) is tried; if that way goes through a closed gate, the path leads
/// to the gate and `blocked` says what opens it. When the path was found
/// but a much shorter way is closed, `shorter_closed` says so.
pub fn explain_closed(
    info: &mut PathInfo,
    raw: &Graph,
    here: &Here,
    state: &crate::ways::WorldState,
) {
    info.world_state = state.known;
    if !state.known
        || raw.gates().is_empty()
        || info.map != info.target.map
        || info.corner.is_some()
    {
        return;
    }
    let to = [info.target.x, info.target.y];
    let failed = !info.found || info.ends_off_m.is_some() || info.entrance.is_some();
    if !failed && !info.via.is_empty() {
        return;
    }
    let Ok(f) = raw.find(here.at, here.have_height, to, info.target.h) else {
        return;
    };
    let Some(b) = raw.blocked_on(&f.points, state) else {
        return;
    };
    if failed {
        // Up to the closed way and no farther.
        let mut pts: Vec<Point> = Vec::new();
        for w in f.points.windows(2) {
            pts.push(w[0]);
            let d = |p: &Point| (p[0] - b.at[0]).hypot(p[1] - b.at[1]);
            if d(&w[1]) < 6.0 || d(&w[0]) < 6.0 {
                break;
            }
        }
        pts.push(b.at);
        info.length_m = crate::paths::length(&pts);
        info.points = pts;
        info.found = true;
        info.reason = None;
        info.ends_off_m = None;
        info.ends_short = false;
        info.entrance = None;
        info.out = None;
        info.blocked = Some(b);
    } else if f.length_m <= info.length_m * SHORTER_PART
        && info.length_m - f.length_m >= SHORTER_BY_M
    {
        info.shorter_closed = Some(b);
    }
}

/// `/api/path`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PathView {
    pub status: PathsStatus,
    pub path: Option<PathInfo>,
    /// Path searches made so far, and those whose path was the old way
    /// again and dropped (for the tests).
    pub searches: u64,
    pub kept_same: u64,
    /// The legs after the next waypoint, once the player is near it
    /// (see [`Onward`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub onward: Option<Onward>,
}

/// The graphs: where they are, and those read so far.
#[derive(Default)]
pub struct Graphs {
    dir: Option<PathBuf>,
    loaded: BTreeMap<MapName, Arc<Graph>>,
    /// Maps whose graph could not be read (reason), so it is not tried
    /// again every time.
    broken: BTreeMap<MapName, String>,
    /// Counts up when the graphs change (a new build).
    pub generation: u64,
    /// The connections between the maps (from the build's manifest).
    links: Vec<Link>,
    /// The spiritsprings of the build (`springs.json`, as it is).
    springs: Option<Arc<Vec<u8>>>,
    /// The overworld and the underground joined at them, made on first
    /// use; `Some(None)`: there is nothing to join.
    world: Option<Option<Arc<World>>>,
    /// The graphs as read (every way open), by map, when the world state
    /// makes `loaded` differ (stage 57).
    raw: BTreeMap<MapName, Arc<Graph>>,
    /// The player's world as the gates read it; not known: every way open.
    state: crate::ways::WorldState,
}

impl Graphs {
    /// The graphs' folder, once built.
    pub fn dir(&self) -> Option<&std::path::Path> {
        self.dir.as_deref()
    }

    pub fn set_dir(&mut self, dir: Option<PathBuf>) {
        self.links = dir
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join(LINKS_FILE)).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        // The spiritsprings as the build wrote them, for the page's map
        // (only a list that reads).
        self.springs = dir
            .as_ref()
            .and_then(|d| std::fs::read(d.join(crate::paths::SPRINGS_FILE)).ok())
            .filter(|b| serde_json::from_slice::<Vec<crate::paths::Spring>>(b).is_ok())
            .map(Arc::new);
        self.dir = dir;
        self.loaded.clear();
        self.raw.clear();
        self.broken.clear();
        self.world = None;
        self.generation += 1;
    }

    /// The spiritsprings read with the graphs (`springs.json`).
    pub fn springs(&self) -> Option<Arc<Vec<u8>>> {
        self.springs.clone()
    }

    /// The connections read with the graphs.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// The graphs joined at their connections (the maps the connections
    /// touch: the overworld and the underground), for paths from one map
    /// to another. `None` without connections or graphs.
    pub fn world(&mut self, log: &dyn Fn(&str)) -> Option<Arc<World>> {
        if let Some(w) = &self.world {
            return w.clone();
        }
        let mut maps: Vec<MapName> = self
            .links
            .iter()
            .flat_map(|l| [l.from.map, l.to.map])
            .collect();
        maps.sort();
        maps.dedup();
        let graphs: Vec<Arc<Graph>> = maps.into_iter().filter_map(|m| self.get(m, log)).collect();
        let world = (!graphs.is_empty() && !self.links.is_empty()).then(|| {
            let t = Instant::now();
            let w = World::new(graphs, &self.links);
            log(&format!(
                "paths: {} of {} connections between the maps placed ({:.1} ms)",
                w.placed(),
                self.links.len(),
                t.elapsed().as_secs_f32() * 1000.0
            ));
            Arc::new(w)
        });
        self.world = Some(world.clone());
        world
    }

    /// The player's world as the gates read it.
    pub fn state(&self) -> &crate::ways::WorldState {
        &self.state
    }

    /// Takes the player's world state (stage 57): when it opens or closes
    /// a way of a graph read so far, the graphs are taken again as it
    /// leaves them and the generation counts up (the paths are found
    /// again). Returns whether anything changed.
    pub fn set_state(&mut self, state: crate::ways::WorldState) -> bool {
        if state == self.state {
            return false;
        }
        let before: Vec<(MapName, bool)> = self.loaded.keys().map(|&m| (m, true)).collect();
        let old = std::mem::replace(&mut self.state, state);
        let mut changed = old.known != self.state.known;
        for (map, _) in before {
            let Some(raw) = self.raw.get(&map).cloned() else {
                continue;
            };
            let t = raw.gates();
            if t.is_empty() {
                continue;
            }
            let flags_differ = t
                .flags()
                .iter()
                .any(|f| old.flags.contains(f) != self.state.flags.contains(f));
            let items_differ = t
                .items()
                .iter()
                .any(|i| old.items.contains(i) != self.state.items.contains(i));
            if changed || flags_differ || items_differ {
                let g = raw
                    .with_state(&self.state)
                    .map_or_else(|| raw.clone(), Arc::new);
                self.loaded.insert(map, g);
                changed = true;
            }
        }
        if changed {
            self.world = None;
            self.generation += 1;
        }
        changed
    }

    /// A map's graph as read, every way open (for saying which closed way
    /// a route would take).
    pub fn raw(&mut self, map: MapName, log: &dyn Fn(&str)) -> Option<Arc<Graph>> {
        self.get(map, log)?;
        self.raw.get(&map).cloned()
    }

    /// The event flags and key items the gates of the graphs read so far
    /// read.
    pub fn watched(&self) -> (Vec<u32>, Vec<u32>) {
        let (mut flags, mut items) = (Vec::new(), Vec::new());
        for g in self.raw.values() {
            flags.extend(g.gates().flags());
            items.extend(g.gates().items());
        }
        flags.sort_unstable();
        flags.dedup();
        items.sort_unstable();
        items.dedup();
        (flags, items)
    }

    /// A map's graph, read on first use, as the player's world leaves it.
    /// `None`: no graph for it.
    pub fn get(&mut self, map: MapName, log: &dyn Fn(&str)) -> Option<Arc<Graph>> {
        if let Some(g) = self.loaded.get(&map) {
            return Some(g.clone());
        }
        if self.broken.contains_key(&map) {
            return None;
        }
        let path = self.dir.as_ref()?.join(format!("{}.bin", map.as_str()));
        let t = Instant::now();
        let read = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| Graph::from_bytes(&b));
        match read {
            Ok(mut g) => {
                g.set_dungeons(inside_dungeons(self.dir.as_deref(), map));
                g.set_falls(&read_falls(self.dir.as_deref(), map));
                g.set_climbs(&read_climbs(self.dir.as_deref(), map));
                log(&format!(
                    "paths: {} graph read: {} nodes, {} edges ({:.0} ms)",
                    map.as_str(),
                    g.node_count(),
                    g.edge_count(),
                    t.elapsed().as_secs_f32() * 1000.0
                ));
                if !g.gates().is_empty() {
                    log(&format!(
                        "paths: {} graph: {} ways the world state opens or closes",
                        map.as_str(),
                        g.gates().gates.len()
                    ));
                }
                let g = Arc::new(g);
                self.raw.insert(map, g.clone());
                let g = g.with_state(&self.state).map_or(g, Arc::new);
                self.loaded.insert(map, g.clone());
                Some(g)
            }
            Err(e) => {
                // A map without a graph (no file) is normal: the DLC's
                // when it is not installed.
                if path.exists() {
                    log(&format!("paths: {} graph unreadable: {e}", map.as_str()));
                }
                self.broken.insert(map, e);
                None
            }
        }
    }
}

/// The connections' file beside the graphs (a list of [`Link`]).
pub const LINKS_FILE: &str = "links.json";

/// The ways down a build weighed by their fall (stage 61, beside the
/// graphs): per map, a list of `{from, to, depth_m, at, kind, block,
/// cut}` (`codex_map::pathgraph::FallWay`). The hurting ones cost a path
/// more ([`Graph::set_falls`]); the deadly ones are no edges.
pub const FALLS_FILE: &str = "falls.json";
/// The ladders and lifts of a build's graphs (stage 61, beside them):
/// per map, a list of `{from, to, kind, at}`
/// (`codex_map::pathgraph::ClimbWay`), named on a path that takes them
/// ([`Graph::set_climbs`]).
pub const CLIMBS_FILE: &str = "climbs.json";

/// The hurting drops of a map's graph, from a build's [`FALLS_FILE`], as
/// [`Graph::set_falls`] takes them (none without the file: a build from
/// before stage 61).
pub fn read_falls(dir: Option<&std::path::Path>, map: MapName) -> Vec<(u32, u32, f32)> {
    let read = || -> Option<Vec<(u32, u32, f32)>> {
        let bytes = std::fs::read(dir?.join(FALLS_FILE)).ok()?;
        let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        Some(
            v.get(map.as_str())?
                .as_array()?
                .iter()
                .filter(|f| f.get("cut").and_then(|c| c.as_bool()) == Some(false))
                // A way listed by hand that is gone down ledge by ledge
                // (or a fall the game lands) is no drop that hurts.
                .filter(|f| f.get("kind").and_then(|k| k.as_str()) != Some("staged"))
                .filter_map(|f| {
                    Some((
                        f.get("from")?.as_u64()? as u32,
                        f.get("to")?.as_u64()? as u32,
                        f.get("depth_m")?.as_f64()? as f32,
                    ))
                })
                .collect(),
        )
    };
    read().unwrap_or_default()
}

/// The ladders and lifts of a map's graph, from a build's
/// [`CLIMBS_FILE`], as [`Graph::set_climbs`] takes them (none without the
/// file).
pub fn read_climbs(dir: Option<&std::path::Path>, map: MapName) -> Vec<(u32, u32, NoteKind)> {
    let read = || -> Option<Vec<(u32, u32, NoteKind)>> {
        let bytes = std::fs::read(dir?.join(CLIMBS_FILE)).ok()?;
        let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        Some(
            v.get(map.as_str())?
                .as_array()?
                .iter()
                .filter_map(|f| {
                    Some((
                        f.get("from")?.as_u64()? as u32,
                        f.get("to")?.as_u64()? as u32,
                        serde_json::from_value(f.get("kind")?.clone()).ok()?,
                    ))
                })
                .collect(),
        )
    };
    read().unwrap_or_default()
}

/// The node ranges of a map's small dungeons, from the build's manifest
/// (`paths.json`: each block placed by a conversion row with its nodes;
/// the small dungeons are told by their area). None when the manifest
/// cannot be read: the graph then has no dungeons marked.
pub fn inside_ranges(dir: Option<&std::path::Path>, map: MapName) -> Vec<[u32; 2]> {
    let read = || -> Option<Vec<[u32; 2]>> {
        let text = std::fs::read_to_string(dir?.join("paths.json")).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        let blocks = v
            .get("maps")?
            .get(map.as_str())?
            .get("legacy")?
            .as_object()?;
        Some(
            blocks
                .iter()
                .filter(|(name, _)| {
                    crate::coords::BlockId::parse(name).is_some_and(|b| {
                        crate::coords::Layer::of(b, None) == crate::coords::Layer::Dungeon
                    })
                })
                .filter_map(|(_, r)| {
                    let r = r.as_array()?;
                    Some([r.first()?.as_u64()? as u32, r.get(1)?.as_u64()? as u32])
                })
                .collect(),
        )
    };
    read().unwrap_or_default()
}

/// The small dungeons of a map's graph by name (from the build's
/// manifest, as [`inside_ranges`]), each with its entrance: its mark on
/// the map from the item list beside the graphs' folder (`items.json`'s
/// `dungeons`, the marks the floor plans start from). Without the item
/// list the dungeons have no entrance.
pub fn inside_dungeons(dir: Option<&std::path::Path>, map: MapName) -> Vec<InsideDungeon> {
    let Some(dir) = dir else {
        return Vec::new();
    };
    let read = || -> Option<Vec<(String, [u32; 2])>> {
        let text = std::fs::read_to_string(dir.join("paths.json")).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        let blocks = v
            .get("maps")?
            .get(map.as_str())?
            .get("legacy")?
            .as_object()?;
        Some(
            blocks
                .iter()
                .filter(|(name, _)| {
                    crate::coords::BlockId::parse(name).is_some_and(|b| {
                        crate::coords::Layer::of(b, None) == crate::coords::Layer::Dungeon
                    })
                })
                .filter_map(|(name, r)| {
                    let r = r.as_array()?;
                    Some((
                        name.chars().take(6).collect(),
                        [r.first()?.as_u64()? as u32, r.get(1)?.as_u64()? as u32],
                    ))
                })
                .collect(),
        )
    };
    #[derive(serde::Deserialize)]
    struct Mark {
        id: String,
        name: Option<String>,
        map: Option<MapName>,
        x: Option<f32>,
        y: Option<f32>,
        h: Option<f32>,
    }
    #[derive(serde::Deserialize)]
    struct Marks {
        #[serde(default)]
        dungeons: Vec<Mark>,
    }
    let marks: BTreeMap<String, (Point, Option<String>)> = dir
        .parent()
        .and_then(|d| std::fs::read(d.join("items.json")).ok())
        .and_then(|b| serde_json::from_slice::<Marks>(&b).ok())
        .map(|m| {
            m.dungeons
                .into_iter()
                .filter(|d| d.map == Some(map))
                .filter_map(|d| Some((d.id, ([d.x?, d.y?, d.h?], d.name))))
                .collect()
        })
        .unwrap_or_default();
    read()
        .unwrap_or_default()
        .into_iter()
        .map(|(id, range)| InsideDungeon {
            entrance: marks.get(&id).map(|m| m.0),
            name: marks.get(&id).and_then(|m| m.1.clone()),
            id,
            range,
        })
        .collect()
}

/// Where the player is, for a path: their map, pixel and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Here {
    pub map: MapName,
    pub at: Point,
    pub have_height: bool,
}

impl Here {
    /// A live position on a map or inside a small dungeon (on the map of
    /// its grid), none while loading or where no map reaches.
    pub fn of(p: &Position) -> Option<Here> {
        let m = p.walking().filter(|_| p.status == Status::Tracking)?;
        let h = p.global.map(|g| g.y);
        Some(Here {
            map: m.name,
            at: [m.x, m.y, h.unwrap_or(0.0)],
            have_height: h.is_some(),
        })
    }
}

/// Distance from `p` to the polyline (horizontal).
pub fn distance_to_line(points: &[Point], p: [f32; 2]) -> f32 {
    let seg = |a: &Point, b: &Point| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 < 1e-6 {
            0.0
        } else {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        };
        ((a[0] + t * dx - p[0]).powi(2) + (a[1] + t * dy - p[1]).powi(2)).sqrt()
    };
    match points {
        [] => f32::INFINITY,
        [a] => seg(a, a),
        _ => points
            .windows(2)
            .map(|w| seg(&w[0], &w[1]))
            .fold(f32::INFINITY, f32::min),
    }
}

/// What the path thread does with a new position.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Keep the current path.
    Keep,
    /// No waypoint (or no route): no path.
    Clear,
    /// Find the path again.
    Find(Here, Target),
}

/// Decides when to find the path again.
#[derive(Default)]
pub struct Follower {
    /// The last path found (or straight line), and the graph generation.
    last: Option<(PathInfo, u64)>,
    seq: u64,
    /// Since when the player is more than [`LEAVING_M`] off the path:
    /// the time, how far off then, and the farthest since.
    leaving: Option<(f64, f32, f32)>,
    /// When the last search started by leaving the path was.
    searched: Option<f64>,
    /// Searches made, and those whose path was the old way again.
    pub searches: u64,
    pub kept_same: u64,
}

/// Whether `new` is the way of `old` again: past its first `after`
/// metres it lies on the old one (looked at every few metres, its points
/// can lie far apart).
fn same_way(old: &[Point], new: &[Point], after: f32) -> bool {
    let mut along = 0.0;
    let mut checked = 0;
    for w in new.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let steps = (l / 4.0).ceil().max(1.0) as usize;
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            if along + t * l < after {
                continue;
            }
            let p = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
            if distance_to_line(old, p) > SAME_WAY_M {
                return false;
            }
            checked += 1;
        }
        along += l;
    }
    checked > 0
}

impl Follower {
    pub fn current(&self) -> Option<&PathInfo> {
        self.last.as_ref().map(|l| &l.0)
    }

    /// What to do for this position, target and graph generation, at the
    /// time `now` (seconds on any steady clock).
    pub fn step(
        &mut self,
        here: Option<Here>,
        target: Option<&Target>,
        generation: u64,
        now: f64,
    ) -> Step {
        let Some(target) = target else {
            return if self.last.is_some() {
                Step::Clear
            } else {
                Step::Keep
            };
        };
        // Loading, or where no map reaches: keep what there is.
        let Some(here) = here else {
            return Step::Keep;
        };
        let Some((last, gen_then)) = &self.last else {
            return Step::Find(here, target.clone());
        };
        let moved =
            ((here.at[0] - last.from[0]).powi(2) + (here.at[1] - last.from[1]).powi(2)).sqrt();
        // Another waypoint, map or build of the graphs: at once.
        if last.target != *target || last.map != here.map || *gen_then != generation {
            self.leaving = None;
            self.searched = None;
            return Step::Find(here, target.clone());
        }
        let left = if !last.found {
            // No path (a straight line, or none to another map): try
            // again once the player moved on.
            moved > RETRY_MOVED_M
        } else {
            let off = distance_to_line(&last.points, [here.at[0], here.at[1]]);
            if off <= LEAVING_M {
                self.leaving = None;
            } else {
                self.leaving = Some(match self.leaving {
                    // Coming back: count again from here.
                    Some((_, _, far)) if off < far - COMING_BACK_M => (now, off, off),
                    Some((t, first, far)) => (t, first, far.max(off)),
                    None => (now, off, off),
                });
            }
            off > STRAY_M
                || self.leaving.is_some_and(|(t, first, _)| {
                    now - t >= LEAVING_S && off >= first + LEAVING_MORE_M
                })
        };
        if left && self.searched.is_none_or(|t| now - t >= SEARCH_GAP_S) {
            self.searched = Some(now);
            self.leaving = None;
            Step::Find(here, target.clone())
        } else {
            Step::Keep
        }
    }

    pub fn clear(&mut self) {
        self.last = None;
        self.leaving = None;
        self.searched = None;
    }

    /// Round a waypoint just reached: marks the corner passed once the
    /// player at `here` has passed it ([`corner_passed`]), so the way goes
    /// on from it from then on. True when it was marked now (the path is
    /// to be handed on again).
    pub fn corner_step(&mut self, here: Option<Here>) -> bool {
        let (Some(here), Some((info, _))) = (here, self.last.as_mut()) else {
            return false;
        };
        let Some(c) = info.corner.as_mut().filter(|c| !c.passed) else {
            return false;
        };
        if info.map != here.map {
            return false;
        }
        let flat: Vec<[f32; 2]> = info.points.iter().map(|q| [q[0], q[1]]).collect();
        c.passed = corner_passed(&flat, c.at, [here.at[0], here.at[1]]);
        c.passed
    }

    /// Finds the path from `here` to `target` and keeps it: on `graph`
    /// (the player's map's, if there is one) when the waypoint is on the
    /// player's map and the graph joins the two; else through the
    /// connections of `world` (a waypoint on another map, or behind a
    /// sending gate).
    pub fn find(
        &mut self,
        here: Here,
        target: Target,
        graph: Option<&Graph>,
        world: Option<&World>,
        generation: u64,
    ) -> &PathInfo {
        self.seq += 1;
        let to = [target.x, target.y];
        let from2 = [here.at[0], here.at[1]];
        let straight_m = ((to[0] - from2[0]).powi(2) + (to[1] - from2[1]).powi(2)).sqrt();
        let started = Instant::now();
        let same_map = target.map == here.map;
        let across = || {
            world.and_then(|w| {
                w.find(
                    here.map,
                    here.at,
                    here.have_height,
                    target.map,
                    to,
                    target.h,
                )
                .ok()
            })
        };
        let straight = |reason: &'static str| {
            (
                false,
                Some(reason),
                vec![here.at, [to[0], to[1], here.at[2]]],
                None,
            )
        };
        // Where a path from inside a small dungeon reaches the land, and
        // what the guide names on it.
        let mut out = None;
        let mut notes = Vec::new();
        let mut ends_short = false;
        let (found, reason, points, route) = if !same_map {
            match across() {
                Some(r) => (true, None, r.parts[0].points.clone(), Some(r)),
                None => (false, Some("other_map"), Vec::new(), None),
            }
        } else {
            match graph {
                None => straight("no_graph"),
                Some(g) => match g.find(here.at, here.have_height, to, target.h) {
                    // A spiritspring on the way saves a walk around.
                    Ok(f) => match world.and_then(|w| {
                        w.shortcut(
                            here.map,
                            here.at,
                            here.have_height,
                            to,
                            target.h,
                            f.length_m,
                        )
                    }) {
                        Some(r) => (true, None, r.parts[0].points.clone(), Some(r)),
                        None => {
                            out = f.out;
                            notes = f.notes;
                            ends_short = f.ends_short;
                            (true, None, f.points, None)
                        }
                    },
                    Err(NoPath::StartOffMesh) => straight(NoPath::StartOffMesh.as_str()),
                    Err(NoPath::Unreachable) => match across() {
                        Some(r) => (true, None, r.parts[0].points.clone(), Some(r)),
                        // No way to the waypoint's floor: the nearest
                        // ground over or under it, as for a waypoint
                        // without a height (and said so, `ends_off_m`).
                        None => match target
                            .h
                            .and_then(|_| g.find(here.at, here.have_height, to, None).ok())
                        {
                            Some(f) => {
                                out = f.out;
                                notes = f.notes;
                                ends_short = f.ends_short;
                                (true, None, f.points, None)
                            }
                            None => straight(NoPath::Unreachable.as_str()),
                        },
                    },
                },
            }
        };
        // A waypoint inside a small dungeon no way reaches from here: the
        // way to the dungeon's entrance, not to the land over it.
        let mut entrance = None;
        let (found, reason, points) = match graph {
            Some(g) if same_map && route.is_none() => match to_entrance(
                g,
                here.at,
                here.have_height,
                target.dungeon.as_deref(),
                to,
                target.h,
                found.then_some(points.as_slice()),
            ) {
                Some((f, e)) => {
                    out = f.out;
                    notes = f.notes;
                    ends_short = f.ends_short;
                    entrance = Some(e);
                    (true, None, f.points)
                }
                None => (found, reason, points),
            },
            _ => (found, reason, points),
        };
        let length_m = match (&route, found) {
            (Some(r), _) => r.length_m,
            (None, true) => crate::paths::length(&points),
            (None, false) => straight_m,
        };
        let (parts, via) = route.map(parts_of).unwrap_or_default();
        if let Some(first) = parts.first() {
            notes = first.notes.clone();
            ends_short = first.ends_short;
        }
        // Where it ends against the waypoint's height (a path through
        // connections ends on the waypoint's floor by its search, one to
        // a dungeon's entrance at the entrance).
        let ends_off_m = match (target.h, points.last()) {
            (Some(h), Some(end)) if found && parts.is_empty() && entrance.is_none() => {
                Some(end[2] - h).filter(|d| d.abs() > OFF_FLOOR_M)
            }
            _ => None,
        };
        self.searches += 1;
        // The old way again (the player left it and the search leads
        // straight back onto it): the old path stays as it is.
        if let Some((old, gen_then)) = &self.last
            && found
            && old.found
            && via.is_empty() == old.via.is_empty()
            && entrance == old.entrance
            && old.target == target
            && old.map == here.map
            && *gen_then == generation
            && let off = distance_to_line(&old.points, from2)
            && off <= SAME_WAY_REACH_M
            && same_way(
                &old.points,
                &points,
                (SAME_WAY_BACK * off).max(SAME_WAY_AFTER_M),
            )
        {
            self.seq -= 1;
            self.kept_same += 1;
            return &self.last.as_ref().unwrap().0;
        }
        let info = PathInfo {
            target,
            map: here.map,
            from: from2,
            found,
            reason,
            points,
            parts,
            via,
            ends_off_m,
            ends_short,
            entrance,
            out,
            length_m,
            straight_m,
            millis: started.elapsed().as_secs_f32() * 1000.0,
            seq: self.seq,
            corner: None,
            notes,
            blocked: None,
            shorter_closed: None,
            world_state: false,
        };
        self.last = Some((info, generation));
        &self.last.as_ref().unwrap().0
    }

    /// The way to `target` round the waypoint just reached (`reached`),
    /// in place of a search from the player ([`Corner`]): when the last
    /// path led to that waypoint on this map and the leg from it to
    /// `target` is found on `graph` (the same search as
    /// [`onward_legs`]'s, so the way is the one the golden line already
    /// showed past the waypoint). None otherwise: then [`Follower::find`].
    pub fn turn(
        &mut self,
        here: Here,
        target: &Target,
        reached: Option<Reached>,
        graph: Option<&Graph>,
        generation: u64,
    ) -> Option<&PathInfo> {
        let reached = reached?;
        let graph = graph?;
        let (old, gen_then) = self.last.as_ref()?;
        let w = &old.target;
        if *gen_then != generation
            || w.route != target.route
            || w.waypoint == target.waypoint
            || old.map != here.map
            || target.map != here.map
        {
            return None;
        }
        let started = Instant::now();
        let leg = graph
            .find(
                [w.x, w.y, w.h.unwrap_or(0.0)],
                w.h.is_some(),
                [target.x, target.y],
                target.h,
            )
            .ok()?;
        // A waypoint inside a small dungeon the leg does not reach (it
        // ends over or under it): the search from the player leads to the
        // dungeon's entrance instead ([`to_entrance`]).
        if let (Some(h), Some(end)) = (target.h, leg.points.last())
            && (end[2] - h).abs() > OFF_FLOOR_M
            && dungeon_of_target(
                graph,
                target.dungeon.as_deref(),
                [target.x, target.y],
                target.h,
            )
            .is_some()
        {
            return None;
        }
        let from2 = [here.at[0], here.at[1]];
        let (points, corner, out) = round_corner(old, from2, reached, &leg.points, leg.out)?;
        let ends_off_m = match (target.h, points.last()) {
            (Some(h), Some(end)) => Some(end[2] - h).filter(|d| d.abs() > OFF_FLOOR_M),
            _ => None,
        };
        self.seq += 1;
        self.searches += 1;
        self.leaving = None;
        self.searched = None;
        let info = PathInfo {
            target: target.clone(),
            map: here.map,
            from: from2,
            found: true,
            reason: None,
            length_m: crate::paths::length(&points),
            straight_m: flat2([target.x, target.y], from2),
            points,
            parts: Vec::new(),
            via: Vec::new(),
            ends_off_m,
            ends_short: leg.ends_short,
            entrance: None,
            out,
            millis: started.elapsed().as_secs_f32() * 1000.0,
            seq: self.seq,
            corner: Some(corner),
            notes: leg.notes,
            blocked: None,
            shorter_closed: None,
            world_state: false,
        };
        self.last = Some((info, generation));
        Some(&self.last.as_ref().unwrap().0)
    }
}

/// One leg of a planned route: between two consecutive waypoints, on one
/// map. Two waypoints a connection lies between give a leg per map.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Leg {
    pub map: MapName,
    pub found: bool,
    pub reason: Option<&'static str>,
    pub points: Vec<[f32; 2]>,
    pub length_m: f32,
    /// The connection this leg ends at (the next leg starts where it lets
    /// out).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub then: Option<PathVia>,
    /// The height the leg ends at (metres), when found: a waypoint with
    /// a height is reached on its floor, in a dungeon under the land or
    /// on the land over it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_h: Option<f32>,
    /// The leg leads to this small dungeon's entrance (`m32_07`) in
    /// place of its waypoint inside it, which no way reaches from the
    /// leg's start ([`to_entrance`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entrance: Option<String>,
    /// The last point is no walking way ([`PathInfo::ends_short`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ends_short: bool,
}

/// The player is this near the next waypoint (metres, flat) before the
/// legs after it are searched: what is laid along them in the game
/// starts only a few dozen metres ahead of the player.
pub const ONWARD_NEAR_M: f32 = 250.0;
/// The legs after the waypoint are searched until this many metres of
/// way past it are known (more than the golden line ever shows), and the
/// last is cut there.
pub const ONWARD_SHOWN_M: f32 = 150.0;
/// A leg whose waypoints are further apart than this is not searched
/// (it stays a straight line): a search across the map for a line a few
/// dozen metres long.
pub const ONWARD_FAR_M: f32 = 3000.0;
/// At most this many legs after the waypoint.
pub const ONWARD_LEGS: usize = 3;

/// The walking paths of a route's legs after its next waypoint, for
/// what the game lays along the way (the golden line): from the
/// waypoint to the one after it, from there to the next... on the
/// waypoint's map, as the page draws the route's planned legs.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Onward {
    /// What they were found for: the route, the waypoints (id, pixel,
    /// height) from the next one on, and the graphs' generation.
    #[serde(skip)]
    pub key: OnwardKey,
    /// One leg for each waypoint after the next, from the first: pixel
    /// x, pixel y and height of each point. Ends before the first leg
    /// without a path.
    pub legs: Vec<Vec<Point>>,
    /// Whether the last leg is cut off ([`ONWARD_SHOWN_M`]).
    pub cut: bool,
    /// What the searches took.
    pub millis: f32,
}

/// See [`Onward::key`].
pub type OnwardKey = (String, Vec<(u32, [u32; 2], Option<u32>)>, u64);

impl Onward {
    pub fn key_of(next: &crate::store::NextWaypoint, generation: u64) -> OnwardKey {
        let point = |w: &crate::store::Waypoint| {
            (w.id, [w.x.to_bits(), w.y.to_bits()], w.h.map(f32::to_bits))
        };
        (
            next.route.clone(),
            std::iter::once(&next.waypoint)
                .chain(next.onward.iter().take(ONWARD_LEGS))
                .map(point)
                .collect(),
            generation,
        )
    }

    /// Whether these are the legs after `next`.
    pub fn is_for(&self, next: &crate::store::NextWaypoint) -> bool {
        self.key.0 == next.route && self.key.1 == Onward::key_of(next, 0).1
    }

    /// Whether these were found for the waypoint before `next`'s (the
    /// one just reached): their first leg leads to `next`'s waypoint and
    /// the rest go on from it as `next`'s would.
    fn was_before(&self, next: &crate::store::NextWaypoint) -> bool {
        let now = Onward::key_of(next, 0).1;
        let then = &self.key.1;
        self.key.0 == next.route
            && then.len() >= 2
            && then[1..] == now[..(then.len() - 1).min(now.len())]
    }

    /// The leg from the waypoint just reached to `next`'s, when these
    /// were found for it (stage 31: the way goes on round it until the
    /// path thread has the same leg itself).
    pub fn leg_to(&self, next: &crate::store::NextWaypoint) -> Option<&[Point]> {
        self.was_before(next)
            .then(|| self.legs.first().map(Vec::as_slice))
            .flatten()
    }

    /// The legs after `next`'s waypoint: these, when they are for it;
    /// those after their first, when they were found for the waypoint
    /// before it (just reached), until they are searched for `next`.
    pub fn for_next(&self, next: &crate::store::NextWaypoint) -> Option<Onward> {
        if self.is_for(next) {
            return Some(self.clone());
        }
        self.was_before(next).then(|| Onward {
            key: Onward::key_of(next, self.key.2),
            legs: self.legs.iter().skip(1).cloned().collect(),
            cut: self.cut && self.legs.len() > 1,
            millis: self.millis,
        })
    }
}

/// Searches the legs after `next`'s waypoint on `graph` (its map's):
/// see [`Onward`]. Stops at a leg without a path or one that ends short
/// of its waypoint, at one too long to
/// search, and once [`ONWARD_SHOWN_M`] of way are known.
pub fn onward_legs(graph: &Graph, next: &crate::store::NextWaypoint, generation: u64) -> Onward {
    let started = Instant::now();
    let mut out = Onward {
        key: Onward::key_of(next, generation),
        ..Onward::default()
    };
    let mut from = &next.waypoint;
    let mut known = 0.0;
    for to in next.onward.iter().take(ONWARD_LEGS) {
        if to.map != from.map || (to.x - from.x).hypot(to.y - from.y) > ONWARD_FAR_M {
            break;
        }
        let start = [from.x, from.y, from.h.unwrap_or(0.0)];
        let Ok(found) = graph.find(start, from.h.is_some(), [to.x, to.y], to.h) else {
            break;
        };
        let mut points = found.points;
        // A leg that ends short of its waypoint ends there: what is laid
        // along it goes no farther.
        if found.ends_short {
            points.pop();
            out.cut = true;
        }
        if known + found.length_m > ONWARD_SHOWN_M {
            // Keep what is of use: up to the limit along the leg (the
            // smoothed path may have few points: the end is put where
            // the limit falls).
            let mut s = 0.0;
            let mut kept: Vec<Point> = Vec::new();
            for q in &points {
                let Some(last) = kept.last().copied() else {
                    kept.push(*q);
                    continue;
                };
                let d = (q[0] - last[0]).hypot(q[1] - last[1]);
                if known + s + d > ONWARD_SHOWN_M && d > f32::EPSILON {
                    let t = ((ONWARD_SHOWN_M - known - s) / d).clamp(0.0, 1.0);
                    kept.push([
                        last[0] + (q[0] - last[0]) * t,
                        last[1] + (q[1] - last[1]) * t,
                        last[2] + (q[2] - last[2]) * t,
                    ]);
                    out.cut = true;
                    break;
                }
                s += d;
                kept.push(*q);
            }
            points = kept;
        }
        known += found.length_m;
        out.legs.push(points);
        if out.cut || known > ONWARD_SHOWN_M {
            break;
        }
        from = to;
    }
    out.millis = started.elapsed().as_secs_f32() * 1000.0;
    out
}

/// A waypoint of a route to plan: its map, pixel and height if it has one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanPoint<'a> {
    pub map: MapName,
    pub at: [f32; 2],
    pub h: Option<f32>,
    /// The small dungeon it was put in (`m32_07`), when known.
    pub dungeon: Option<&'a str>,
}

/// Paths between consecutive points of a route (route planning). A leg
/// starts on the ground nearest its first point, at the point's height
/// when it has one. Two points on different maps are joined through the
/// connections of `world`, or not at all (no leg).
pub fn plan(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    points: &[PlanPoint<'_>],
) -> Vec<Leg> {
    let mut out = Vec::new();
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let from = [a.at[0], a.at[1], a.h.unwrap_or(0.0)];
        let across = |out: &mut Vec<Leg>| -> bool {
            let Some(r) =
                world.and_then(|w| w.find(a.map, from, a.h.is_some(), b.map, b.at, b.h).ok())
            else {
                return false;
            };
            let (parts, via) = parts_of(r);
            let mut via = via.into_iter();
            for p in parts {
                out.push(Leg {
                    map: p.map,
                    found: true,
                    reason: None,
                    points: p.points.iter().map(|q| [q[0], q[1]]).collect(),
                    length_m: p.length_m,
                    then: via.next(),
                    end_h: p.points.last().map(|q| q[2]),
                    entrance: None,
                    ends_short: p.ends_short,
                });
            }
            true
        };
        if a.map != b.map {
            across(&mut out);
            continue;
        }
        let straight = Leg {
            map: a.map,
            found: false,
            reason: None,
            points: vec![a.at, b.at],
            length_m: ((b.at[0] - a.at[0]).powi(2) + (b.at[1] - a.at[1]).powi(2)).sqrt(),
            then: None,
            end_h: None,
            entrance: None,
            ends_short: false,
        };
        let Some(g) = graph(a.map) else {
            out.push(Leg {
                reason: Some("no_graph"),
                ..straight
            });
            continue;
        };
        // A waypoint inside a small dungeon no way reaches from the leg's
        // start: the leg leads to the dungeon's entrance.
        let entrance = |found: Option<&[Point]>| {
            to_entrance(&g, from, a.h.is_some(), b.dungeon, b.at, b.h, found).map(|(f, e)| Leg {
                found: true,
                points: f.points.iter().map(|p| [p[0], p[1]]).collect(),
                length_m: f.length_m,
                end_h: f.points.last().map(|p| p[2]),
                entrance: Some(e.dungeon),
                ends_short: f.ends_short,
                ..straight.clone()
            })
        };
        match g.find(from, a.h.is_some(), b.at, b.h) {
            // A spiritspring on the way saves a walk around.
            Ok(f)
                if world
                    .and_then(|w| w.shortcut(a.map, from, a.h.is_some(), b.at, b.h, f.length_m))
                    .is_some() =>
            {
                across(&mut out);
            }
            Ok(f) => out.push(entrance(Some(&f.points)).unwrap_or_else(|| Leg {
                found: true,
                points: f.points.iter().map(|p| [p[0], p[1]]).collect(),
                length_m: f.length_m,
                end_h: f.points.last().map(|p| p[2]),
                ends_short: f.ends_short,
                ..straight.clone()
            })),
            Err(e) => {
                if !(e == NoPath::Unreachable && across(&mut out)) {
                    out.push(entrance(None).unwrap_or(Leg {
                        reason: Some(e.as_str()),
                        ..straight
                    }));
                }
            }
        }
    }
    out
}

/// Reads `x,y;x,y;...` (at most [`MAX_PLAN_POINTS`]) on `map`. A point
/// may go on with its height and its map: `x,y,h`, `x,y,h,map`,
/// `x,y,,map` (no height).
pub fn parse_points(text: &str, map: MapName) -> Option<Vec<PlanPoint<'static>>> {
    let pts: Option<Vec<PlanPoint>> = text
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|p| {
            let mut f = p.split(',').map(str::trim);
            let (x, y) = (
                f.next()?.parse::<f32>().ok()?,
                f.next()?.parse::<f32>().ok()?,
            );
            let h = match f.next() {
                None | Some("") => None,
                Some(h) => Some(h.parse::<f32>().ok().filter(|h| h.is_finite())?),
            };
            let map = match f.next() {
                None | Some("") => map,
                Some(m) => MapName::parse(m)?,
            };
            (x.is_finite() && y.is_finite() && f.next().is_none()).then_some(PlanPoint {
                map,
                at: [x, y],
                h,
                dungeon: None,
            })
        })
        .collect();
    pts.filter(|p| p.len() >= 2 && p.len() <= MAX_PLAN_POINTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_falls_and_climbs_files_give_the_hurting_drops_and_the_ladders() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-navigate-tests")
            .join("falls");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // None without the files (a build from before stage 61).
        assert!(read_falls(Some(&dir), MapName::Overworld).is_empty());
        assert!(read_climbs(Some(&dir), MapName::Overworld).is_empty());
        std::fs::write(
            dir.join(FALLS_FILE),
            r#"{"overworld": [
                {"from": 1, "to": 2, "depth_m": 16.5, "at": [0, 0, 0], "kind": "navmesh", "cut": false},
                {"from": 3, "to": 4, "depth_m": 30.0, "at": [0, 0, 0], "kind": "hand", "cut": true},
                {"from": 5, "to": 6, "depth_m": 25.0, "at": [0, 0, 0], "kind": "staged", "cut": false}
            ]}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join(CLIMBS_FILE),
            r#"{"overworld": [{"from": 7, "to": 8, "kind": "ladder", "at": [0, 0, 0]},
                {"from": 9, "to": 10, "kind": "lift", "at": [0, 0, 0]}]}"#,
        )
        .unwrap();
        // The deadly one is no edge, the staged one no single fall.
        assert_eq!(
            read_falls(Some(&dir), MapName::Overworld),
            vec![(1, 2, 16.5)]
        );
        assert!(read_falls(Some(&dir), MapName::Dlc).is_empty());
        assert_eq!(
            read_climbs(Some(&dir), MapName::Overworld),
            vec![(7, 8, NoteKind::Ladder), (9, 10, NoteKind::Lift)]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
    use crate::paths::GraphBuilder;

    /// Open ground: a 40 × 40 grid of nodes 8 m apart, from pixel (0, 0).
    fn field() -> Graph {
        let mut b = GraphBuilder::default();
        let n = 40;
        let id = |x: usize, y: usize| (y * n + x) as u32;
        for y in 0..n {
            for x in 0..n {
                b.add_node([x as f32 * 8.0, y as f32 * 8.0, 10.0]);
            }
        }
        for y in 0..n {
            for x in 0..n {
                if x + 1 < n {
                    b.add_two_way(id(x, y), id(x + 1, y));
                }
                if y + 1 < n {
                    b.add_two_way(id(x, y), id(x, y + 1));
                }
            }
        }
        b.finish(MapName::Overworld)
    }

    fn target(x: f32, y: f32) -> Target {
        Target {
            route: "r".into(),
            waypoint: 1,
            name: "w".into(),
            map: MapName::Overworld,
            x,
            y,
            h: None,
            dungeon: None,
        }
    }

    fn here(x: f32, y: f32) -> Here {
        Here {
            map: MapName::Overworld,
            at: [x, y, 10.0],
            have_height: true,
        }
    }

    #[test]
    fn finds_again_only_when_needed() {
        let g = field();
        let mut f = Follower::default();
        let t = target(300.0, 0.0);
        assert_eq!(f.step(None, None, 1, 0.0), Step::Keep);
        let Step::Find(h, tt) = f.step(Some(here(0.0, 0.0)), Some(&t), 1, 0.0) else {
            panic!()
        };
        let info = f.find(h, tt, Some(&g), None, 1).clone();
        assert!(info.found);
        assert!((info.length_m - 300.0).abs() < 1.0);
        // Walking along it: kept.
        assert_eq!(f.step(Some(here(100.0, 5.0)), Some(&t), 1, 0.0), Step::Keep);
        // In a dungeon: kept.
        assert_eq!(f.step(None, Some(&t), 1, 0.0), Step::Keep);
        // Strayed: found again.
        assert!(matches!(
            f.step(Some(here(100.0, 60.0)), Some(&t), 1, 0.0),
            Step::Find(..)
        ));
        // Another waypoint, another graph build, another map: found again.
        assert!(matches!(
            f.step(Some(here(0.0, 0.0)), Some(&target(0.0, 300.0)), 1, 0.0),
            Step::Find(..)
        ));
        assert!(matches!(
            f.step(Some(here(0.0, 0.0)), Some(&t), 2, 0.0),
            Step::Find(..)
        ));
        let mut under = here(0.0, 0.0);
        under.map = MapName::Underground;
        assert!(matches!(
            f.step(Some(under), Some(&t), 1, 0.0),
            Step::Find(..)
        ));
        // The route is done: cleared once.
        assert_eq!(f.step(Some(here(0.0, 0.0)), None, 1, 0.0), Step::Clear);
        f.clear();
        assert_eq!(f.step(Some(here(0.0, 0.0)), None, 1, 0.0), Step::Keep);
    }

    #[test]
    fn straight_line_when_no_path_and_nothing_on_another_map() {
        let mut f = Follower::default();
        // No graph for the map.
        let info = f
            .find(here(0.0, 0.0), target(30.0, 40.0), None, None, 1)
            .clone();
        assert!(!info.found);
        assert_eq!(info.reason, Some("no_graph"));
        assert_eq!(info.points.len(), 2);
        assert_eq!(info.length_m, 50.0);
        // Tried again only after moving on.
        assert_eq!(
            f.step(Some(here(10.0, 0.0)), Some(&target(30.0, 40.0)), 1, 0.0),
            Step::Keep
        );
        assert!(matches!(
            f.step(Some(here(40.0, 0.0)), Some(&target(30.0, 40.0)), 1, 0.0),
            Step::Find(..)
        ));
        // Off the graph.
        let g = field();
        let info = f.find(here(-500.0, 0.0), target(30.0, 40.0), Some(&g), None, 1);
        assert_eq!(info.reason, Some("start_off_mesh"));
        // The waypoint on another map and no connection: no line; tried
        // again only after moving on.
        let mut t = target(30.0, 40.0);
        t.map = MapName::Dlc;
        let info = f.find(here(0.0, 0.0), t.clone(), Some(&g), None, 1);
        assert_eq!(info.reason, Some("other_map"));
        assert!(info.points.is_empty());
        assert_eq!(f.step(Some(here(20.0, 0.0)), Some(&t), 1, 0.0), Step::Keep);
        assert!(matches!(
            f.step(Some(here(200.0, 0.0)), Some(&t), 1, 10.0),
            Step::Find(..)
        ));
    }

    /// Follows a path east along y = 0 over the open field: the steps'
    /// answers for positions `(time, x, y)`.
    fn walk(f: &mut Follower, t: &Target, steps: &[(f64, f32, f32)]) -> Vec<bool> {
        steps
            .iter()
            .map(|&(now, x, y)| matches!(f.step(Some(here(x, y)), Some(t), 1, now), Step::Find(..)))
            .collect()
    }

    fn following(g: &Graph) -> (Follower, Target) {
        let mut f = Follower::default();
        let t = target(300.0, 0.0);
        f.find(here(0.0, 0.0), t.clone(), Some(g), None, 1);
        (f, t)
    }

    #[test]
    fn leaving_the_path_finds_it_again_sooner_than_straying_far() {
        let g = field();
        // Walking along it, a few metres to either side: never.
        let (mut f, t) = following(&g);
        let along: Vec<(f64, f32, f32)> = (0..100)
            .map(|i| (i as f64 * 0.2, i as f32 * 1.2, [0.0, 3.0, 5.0, -4.0][i % 4]))
            .collect();
        assert!(walk(&mut f, &t, &along).iter().all(|&x| !x));
        assert_eq!(f.searches, 1);
        // Far off at once (a jump down a cliff): at the next look.
        let (mut f, t) = following(&g);
        assert_eq!(
            walk(&mut f, &t, &[(0.2, 50.0, 4.0), (0.4, 52.0, 16.0)]),
            [false, true]
        );
        // Onto a parallel way 10 m beside it, and on along that: found
        // again 2.5 s after going more than 7 m off, not at 15 m.
        let (mut f, t) = following(&g);
        let mut steps = vec![(0.0, 50.0, 0.0), (0.2, 51.0, 4.0), (0.4, 52.0, 7.5)];
        steps.extend((0..15).map(|i| (0.6 + i as f64 * 0.2, 53.0 + i as f32, 10.0)));
        let found = walk(&mut f, &t, &steps);
        let first = found.iter().position(|&x| x).unwrap();
        assert!((steps[first].0 - 2.9).abs() < 0.11, "{}", steps[first].0);
        // Around a tree: 9 m off and back within the time: never.
        let (mut f, t) = following(&g);
        let around: Vec<(f64, f32, f32)> = (0..30)
            .map(|i| {
                let k = i as f32;
                (
                    i as f64 * 0.2,
                    50.0 + k,
                    if i < 10 { k } else { (19.0 - k).max(0.0) },
                )
            })
            .collect();
        assert!(walk(&mut f, &t, &around).iter().all(|&x| !x));
        // Standing 9 m beside it (a fight): never; neither when stepping
        // 9 m off, a little back, and staying.
        let (mut f, t) = following(&g);
        let stand: Vec<(f64, f32, f32)> = (0..40).map(|i| (i as f64 * 0.2, 50.0, 9.0)).collect();
        assert!(walk(&mut f, &t, &stand).iter().all(|&x| !x));
        let (mut f, t) = following(&g);
        let back: Vec<(f64, f32, f32)> = (0..40)
            .map(|i| {
                (
                    i as f64 * 0.2,
                    50.0,
                    if i < 3 { 4.0 * i as f32 } else { 9.5 },
                )
            })
            .collect();
        assert!(walk(&mut f, &t, &back).iter().all(|&x| !x));
    }

    #[test]
    fn searches_wait_for_each_other_and_the_old_way_again_is_kept() {
        let g = field();
        let (mut f, t) = following(&g);
        let seq = f.current().unwrap().seq;
        // 20 m off and staying there: one search, the next not before
        // 2 s later however often it is asked.
        let steps: Vec<(f64, f32, f32)> = (0..21).map(|i| (i as f64 * 0.2, 60.0, 20.0)).collect();
        let found = walk(&mut f, &t, &steps);
        let times: Vec<f64> = found
            .iter()
            .zip(&steps)
            .filter(|(x, _)| **x)
            .map(|(_, s)| s.0)
            .collect();
        assert_eq!(times.len(), 3, "{times:?}");
        assert!(times.windows(2).all(|w| w[1] - w[0] >= 2.0 - 1e-9));
        // On open ground the search from there is a way of its own.
        let open = f
            .find(here(60.0, 20.0), t.clone(), Some(&g), None, 1)
            .clone();
        assert_eq!((open.seq, f.kept_same), (seq + 1, 0));
        // A road with a side track: the search from the track leads
        // straight back onto the road, the old way: the old path stays,
        // with its number.
        let mut b = GraphBuilder::default();
        let road: Vec<u32> = (0..40)
            .map(|i| b.add_node([i as f32 * 8.0, 0.0, 10.0]))
            .collect();
        let track: Vec<u32> = (1..9)
            .map(|i| b.add_node([64.0, i as f32 * 8.0, 10.0]))
            .collect();
        for w in road.windows(2).chain(track.windows(2)) {
            b.add_two_way(w[0], w[1]);
        }
        b.add_two_way(road[8], track[0]);
        let g = b.finish(MapName::Overworld);
        let (mut f, t) = following(&g);
        let old = f.current().unwrap().clone();
        let seq = old.seq;
        let again = f
            .find(here(64.0, 20.0), t.clone(), Some(&g), None, 1)
            .clone();
        assert_eq!(again, old);
        assert_eq!((again.seq, f.kept_same, f.searches), (seq, 1, 2));
        // From 60 m up the track the way back is the new path.
        let far = f
            .find(here(64.0, 60.0), t.clone(), Some(&g), None, 1)
            .clone();
        assert_eq!(far.seq, seq + 1);
        assert_eq!(far.from, [64.0, 60.0]);
        // Another waypoint is searched at once, whatever was searched
        // just before.
        let t2 = target(0.0, 300.0);
        assert!(matches!(
            f.step(Some(here(64.0, 60.0)), Some(&t2), 1, 4.1),
            Step::Find(..)
        ));
        // A path to somewhere else from the same spot is taken.
        let other = f.find(here(64.0, 60.0), t2, Some(&g), None, 1).clone();
        assert_eq!(other.seq, seq + 2);
    }

    fn at(x: f32, y: f32) -> PlanPoint<'static> {
        PlanPoint {
            map: MapName::Overworld,
            at: [x, y],
            h: None,
            dungeon: None,
        }
    }

    #[test]
    fn plans_legs_between_waypoints() {
        let g = Arc::new(field());
        let mut graph = |_| Some(g.clone());
        let legs = plan(
            &mut graph,
            None,
            &[at(0.0, 0.0), at(80.0, 0.0), at(80.0, 80.0)],
        );
        assert_eq!(legs.len(), 2);
        assert!(
            legs.iter()
                .all(|l| l.found && (l.length_m - 80.0).abs() < 1.0)
        );
        let legs = plan(&mut |_| None, None, &[at(0.0, 0.0), at(30.0, 40.0)]);
        assert_eq!(legs[0].reason, Some("no_graph"));
        assert_eq!(legs[0].length_m, 50.0);
        // Two maps and nothing between them: no leg.
        let mut under = at(30.0, 40.0);
        under.map = MapName::Underground;
        assert!(plan(&mut graph, None, &[at(0.0, 0.0), under]).is_empty());
    }

    /// Stage 31: a waypoint `id` at pixel `(x, y)` of route "r".
    fn waypoint(id: u32, x: f32, y: f32) -> Target {
        Target {
            waypoint: id,
            ..target(x, y)
        }
    }

    #[test]
    fn a_waypoint_reached_early_keeps_the_way_round_it() {
        let g = field();
        let mut f = Follower::default();
        // Walking east to waypoint 1 at (160, 0); the next one, 2, lies
        // back to the south-west round a sharp corner, at (104, 56).
        let n = waypoint(1, 160.0, 0.0);
        let t = waypoint(2, 104.0, 56.0);
        let to_n = f.find(here(0.0, 0.0), n.clone(), Some(&g), None, 1).clone();
        assert!(to_n.found && to_n.corner.is_none());
        // Ticked off 28 m before it (radius 30): the way to 2 goes on to
        // the waypoint's point and round it, along the leg from it.
        let reached = Reached {
            waypoint: 1,
            radius_m: 30.0,
        };
        let at = here(132.0, 0.0);
        assert!(matches!(f.step(Some(at), Some(&t), 1, 1.0), Step::Find(..)));
        let turned = f.turn(at, &t, Some(reached), Some(&g), 1).unwrap().clone();
        let c = turned.corner.expect("a corner");
        assert!(turned.found && turned.target == t && !c.passed);
        assert_eq!(
            [turned.points[c.at][0], turned.points[c.at][1]],
            [160.0, 0.0]
        );
        // Up to it: the old path east (from the point before the player).
        assert!(
            turned.points[..c.at]
                .iter()
                .all(|q| q[1] == 0.0 && q[0] <= 160.0)
        );
        assert!(turned.points[0][0] <= 132.0);
        // From it: the leg the golden line showed past it, the same search.
        let leg = g
            .find([160.0, 0.0, 0.0], false, [104.0, 56.0], None)
            .unwrap();
        assert_eq!(&turned.points[c.at + 1..], &leg.points[1..]);
        // Not across the corner from the player, as a search from here
        // would go.
        let mut fresh = Follower::default();
        let across = fresh.find(at, t.clone(), Some(&g), None, 1).clone();
        assert!(across.length_m + 20.0 < turned.length_m, "{across:?}");
        // The lights are still counted from waypoint 1, where it lies on
        // the way: they keep their numbers.
        assert_eq!(c.keys_from, 1);
        let along = along(&turned.points);
        assert!((c.keys_at - along[c.at]).abs() < 1e-3);
        // The path thread keeps it while the player walks on to the
        // corner: not passed yet.
        for x in [136.0, 144.0, 150.0] {
            assert_eq!(f.step(Some(here(x, 1.0)), Some(&t), 1, 2.0), Step::Keep);
            assert!(!f.corner_step(Some(here(x, 1.0))));
        }
        // Within a few metres of it: passed, once.
        assert!(f.corner_step(Some(here(157.0, 1.0))));
        assert!(f.current().unwrap().corner.unwrap().passed);
        assert!(!f.corner_step(Some(here(150.0, 1.0))));
        // Then down the leg: kept, no new search.
        let mid = leg.points[leg.points.len() / 2];
        assert_eq!(
            f.step(Some(here(mid[0], mid[1])), Some(&t), 1, 3.0),
            Step::Keep
        );
        assert_eq!(f.current().unwrap().seq, turned.seq);
    }

    #[test]
    fn the_way_goes_round_only_a_waypoint_reached_near_it() {
        let g = field();
        let n = waypoint(1, 160.0, 0.0);
        let t = waypoint(2, 104.0, 56.0);
        let reached = Some(Reached {
            waypoint: 1,
            radius_m: 30.0,
        });
        let start = |f: &mut Follower| {
            f.find(here(0.0, 0.0), n.clone(), Some(&g), None, 1);
        };
        // Ticked off by hand from 100 m away: a search from the player.
        let mut f = Follower::default();
        start(&mut f);
        assert!(f.turn(here(60.0, 0.0), &t, reached, Some(&g), 1).is_none());
        // Skipped or chosen with Go here (the store has nothing reached,
        // or another waypoint reached last): the same.
        let mut f = Follower::default();
        start(&mut f);
        assert!(f.turn(here(140.0, 0.0), &t, None, Some(&g), 1).is_none());
        let other = Some(Reached {
            waypoint: 7,
            radius_m: 30.0,
        });
        assert!(f.turn(here(140.0, 0.0), &t, other, Some(&g), 1).is_none());
        // Another build of the graphs, another map, the same waypoint (a
        // search after straying), no graph: the same.
        assert!(f.turn(here(140.0, 0.0), &t, reached, Some(&g), 2).is_none());
        assert!(f.turn(here(140.0, 0.0), &n, reached, Some(&g), 1).is_none());
        assert!(f.turn(here(140.0, 0.0), &t, reached, None, 1).is_none());
        let mut under = t.clone();
        under.map = MapName::Underground;
        assert!(
            f.turn(here(140.0, 0.0), &under, reached, Some(&g), 1)
                .is_none()
        );
        // A larger radius reaches farther.
        let wide = Some(Reached {
            waypoint: 1,
            radius_m: 100.0,
        });
        assert!(f.turn(here(60.0, 0.0), &t, wide, Some(&g), 1).is_some());
    }

    #[test]
    fn a_second_waypoint_reached_early_keeps_counting_from_the_first() {
        let g = field();
        let mut f = Follower::default();
        let (n, t, u) = (
            waypoint(1, 160.0, 0.0),
            waypoint(2, 160.0, 80.0),
            waypoint(3, 80.0, 80.0),
        );
        f.find(here(0.0, 0.0), n, Some(&g), None, 1);
        let r = |w| {
            Some(Reached {
                waypoint: w,
                radius_m: 30.0,
            })
        };
        let first = f
            .turn(here(135.0, 0.0), &t, r(1), Some(&g), 1)
            .unwrap()
            .clone();
        let c1 = first.corner.unwrap();
        // On round the first corner and up to 2, reached 25 m before it:
        // round the second, still counted from waypoint 1, at the same
        // place on the ground.
        f.corner_step(Some(here(159.0, 2.0)));
        let second = f
            .turn(here(160.0, 55.0), &u, r(2), Some(&g), 1)
            .unwrap()
            .clone();
        let c2 = second.corner.unwrap();
        assert_eq!(c2.keys_from, 1);
        assert_eq!(
            [second.points[c2.at][0], second.points[c2.at][1]],
            [160.0, 80.0]
        );
        // Waypoint 1 lies keys_at metres along the first path, and as
        // far before the second corner along the second path as the leg
        // from 1 to 2 is long (80 m): the same point of the ground, also
        // where it is cut off behind the path's first point.
        assert!((along(&first.points)[c1.at] - c1.keys_at).abs() < 1e-3);
        let to_corner2 = along(&second.points)[c2.at];
        let leg_12 = 80.0;
        assert!(
            (to_corner2 - c2.keys_at - leg_12).abs() < 1.0,
            "{to_corner2} - {} vs {leg_12}",
            c2.keys_at
        );
    }

    #[test]
    fn a_corner_is_passed_near_it_beyond_it_or_on_the_way_on() {
        // A hairpin: north 40 m to the corner, back south 6 m to the east.
        let p: Vec<[f32; 2]> = vec![
            [0.0, 0.0],
            [0.0, -20.0],
            [0.0, -40.0],
            [6.0, -40.0],
            [6.0, -20.0],
            [6.0, 0.0],
        ];
        // Walking up to it, also nearer to the way back than to the
        // corner itself: not passed.
        assert!(!corner_passed(&p, 2, [0.5, -10.0]));
        assert!(!corner_passed(&p, 2, [1.0, -30.0]));
        assert!(!corner_passed(&p, 2, [2.5, -20.0]));
        // Near it, or beyond the end of the way up to it: passed.
        assert!(corner_passed(&p, 2, [1.0, -38.0]));
        assert!(corner_passed(&p, 2, [0.0, -45.0]));
        // Turned short of it onto the way back: passed.
        assert!(corner_passed(&p, 2, [6.0, -30.0]));
        assert!(corner_passed(&p, 2, [5.5, -15.0]));
        // A corner at either end is no corner.
        assert!(corner_passed(&p, 0, [0.0, 0.0]));
        assert!(corner_passed(&p, 9, [0.0, 0.0]));
    }

    #[test]
    fn the_legs_found_for_the_waypoint_reached_serve_the_next_one() {
        use crate::store::{NextWaypoint, Waypoint};
        let g = field();
        let w = |id: u32, x: f32, y: f32| Waypoint {
            id,
            name: String::new(),
            x,
            y,
            map: MapName::Overworld,
            h: None,
            dungeon: None,
            grace: None,
            note: String::new(),
            death: false,
        };
        let next = |first: Waypoint, onward: Vec<Waypoint>| NextWaypoint {
            route: "r".into(),
            index: 0,
            total: 4,
            waypoint: first,
            onward,
        };
        let before = next(w(1, 0.0, 0.0), vec![w(2, 40.0, 0.0), w(3, 40.0, 48.0)]);
        let o = onward_legs(&g, &before, 3);
        assert_eq!(o.legs.len(), 2);
        // Waypoint 1 reached: 2 is next. Its leg is the first, the legs
        // after it the rest.
        let now = next(w(2, 40.0, 0.0), vec![w(3, 40.0, 48.0)]);
        assert!(!o.is_for(&now));
        assert_eq!(o.leg_to(&now), Some(o.legs[0].as_slice()));
        let after = o.for_next(&now).unwrap();
        assert_eq!(after.legs, vec![o.legs[1].clone()]);
        assert!(after.is_for(&now) && !after.cut);
        // For themselves they are what they are; for another next
        // waypoint, or once a waypoint after it moved, nothing.
        assert_eq!(o.for_next(&before).unwrap(), o);
        assert!(o.leg_to(&before).is_none());
        let moved = next(w(2, 40.0, 0.0), vec![w(3, 48.0, 48.0)]);
        assert!(o.leg_to(&moved).is_none() && o.for_next(&moved).is_none());
        let other = next(w(5, 40.0, 0.0), vec![w(3, 40.0, 48.0)]);
        assert!(o.for_next(&other).is_none());
    }

    #[test]
    fn the_legs_after_the_next_waypoint_are_found_as_far_as_they_are_of_use() {
        use crate::store::{NextWaypoint, Waypoint};
        let g = field();
        let w = |id: u32, x: f32, y: f32| Waypoint {
            id,
            name: String::new(),
            x,
            y,
            map: MapName::Overworld,
            h: None,
            dungeon: None,
            grace: None,
            note: String::new(),
            death: false,
        };
        let next = |onward: Vec<Waypoint>| NextWaypoint {
            route: "r".into(),
            index: 0,
            total: 1 + onward.len(),
            waypoint: w(1, 0.0, 0.0),
            onward,
        };
        // Two short legs and a third: all of the first two (40 m and
        // 48 m), the third cut where 150 m of way are known.
        let n = next(vec![w(2, 40.0, 0.0), w(3, 40.0, 48.0), w(4, 300.0, 48.0)]);
        let o = onward_legs(&g, &n, 7);
        assert_eq!(o.legs.len(), 3);
        assert!(o.cut);
        assert_eq!(o.legs[0].first().map(|p| [p[0], p[1]]), Some([0.0, 0.0]));
        assert_eq!(o.legs[0].last().map(|p| [p[0], p[1]]), Some([40.0, 0.0]));
        assert_eq!(o.legs[1].last().map(|p| [p[0], p[1]]), Some([40.0, 48.0]));
        let end = o.legs[2].last().unwrap();
        assert!((end[0] - 102.0).abs() < 1.0 && end[1] == 48.0, "{end:?}");
        // The graph's heights come with the points.
        assert!(o.legs.iter().flatten().all(|p| p[2] == 10.0));
        assert!(o.is_for(&n));
        assert_eq!(o.key, Onward::key_of(&n, 7));
        // A waypoint moved, or another next waypoint: not these legs.
        let moved = next(vec![w(2, 48.0, 0.0), w(3, 40.0, 48.0), w(4, 300.0, 48.0)]);
        assert!(!o.is_for(&moved));
        let mut other = n.clone();
        other.waypoint.id = 9;
        assert!(!o.is_for(&other));
        // New graphs: searched again.
        assert_ne!(o.key, Onward::key_of(&n, 8));
        // One long leg: only its first 150 m.
        let o = onward_legs(&g, &next(vec![w(2, 300.0, 0.0), w(3, 300.0, 8.0)]), 7);
        assert_eq!(o.legs.len(), 1);
        assert!(o.cut);
        let end = o.legs[0].last().unwrap();
        assert!((end[0] - 150.0).abs() < 0.5, "{end:?}");
        // A leg off the graph or on another map: nothing from there on
        // (the line is straight there, as before).
        let o = onward_legs(&g, &next(vec![w(2, 40.0, 0.0), w(3, 9000.0, 0.0)]), 7);
        assert_eq!((o.legs.len(), o.cut), (1, false));
        let mut under = w(2, 40.0, 0.0);
        under.map = MapName::Underground;
        assert!(onward_legs(&g, &next(vec![under]), 7).legs.is_empty());
        // A leg across the map is not searched.
        let far = next(vec![w(2, 0.0, ONWARD_FAR_M + 10.0)]);
        assert!(onward_legs(&g, &far, 7).legs.is_empty());
    }

    #[test]
    fn a_way_that_ends_short_of_its_waypoint_says_so() {
        use crate::store::{NextWaypoint, Waypoint};
        let g = Arc::new(field());
        // The field ends at x = 312: the waypoint lies 48 m past it.
        let mut f = Follower::default();
        let info = f
            .find(here(200.0, 0.0), target(360.0, 0.0), Some(&g), None, 1)
            .clone();
        assert!(info.found && info.ends_short);
        let n = info.points.len();
        assert_eq!(
            [info.points[n - 2][0], info.points[n - 1][0]],
            [312.0, 360.0]
        );
        let legs = plan(
            &mut |_| Some(g.clone()),
            None,
            &[at(200.0, 0.0), at(360.0, 0.0), at(200.0, 0.0)],
        );
        assert!(legs[0].ends_short && !legs[1].ends_short);
        // What is laid past a waypoint ends where the walking path does.
        let w = |id: u32, x: f32| Waypoint {
            id,
            name: String::new(),
            x,
            y: 0.0,
            map: MapName::Overworld,
            h: None,
            dungeon: None,
            grace: None,
            note: String::new(),
            death: false,
        };
        let next = NextWaypoint {
            route: "r".into(),
            index: 0,
            total: 3,
            waypoint: w(1, 300.0),
            onward: vec![w(2, 360.0), w(3, 200.0)],
        };
        let o = onward_legs(&g, &next, 1);
        assert_eq!((o.legs.len(), o.cut), (1, true));
        assert_eq!(o.legs[0].last().map(|p| p[0]), Some(312.0));
    }

    #[test]
    fn plan_points_are_checked() {
        let o = MapName::Overworld;
        assert_eq!(
            parse_points("1,2;3.5,4", o),
            Some(vec![at(1.0, 2.0), at(3.5, 4.0)])
        );
        // A height and a map of its own.
        let p = parse_points("1,2,30.5;3,4,,underground;5,6,-7,underground", o).unwrap();
        assert_eq!(p[0].h, Some(30.5));
        assert_eq!((p[1].h, p[1].map), (None, MapName::Underground));
        assert_eq!((p[2].h, p[2].map), (Some(-7.0), MapName::Underground));
        assert_eq!(parse_points("1,2", o), None);
        assert_eq!(parse_points("1,2;x,4", o), None);
        assert_eq!(parse_points("1,2;NaN,4", o), None);
        assert_eq!(parse_points("1,2;3,4,x", o), None);
        assert_eq!(parse_points("1,2;3,4,,moon", o), None);
        assert_eq!(parse_points("1,2;3,4,5,overworld,6", o), None);
        let many = vec!["1,1"; MAX_PLAN_POINTS + 1].join(";");
        assert_eq!(parse_points(&many, o), None);
    }

    /// The surface (a field at height 10) and a cave under it (a row of
    /// nodes at height -200, on the underground map), joined by a lift
    /// at pixel (160, 160).
    fn two_maps() -> (Arc<Graph>, Arc<Graph>, Vec<Link>) {
        let mut b = GraphBuilder::default();
        let nodes: Vec<u32> = (0..30)
            .map(|i| b.add_node([160.0 + i as f32 * 8.0, 160.0, -200.0]))
            .collect();
        for w in nodes.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        let lift = Link {
            kind: crate::paths::LinkKind::Lift,
            from: LinkEnd {
                map: MapName::Overworld,
                at: [161.0, 161.0, 10.0],
            },
            to: LinkEnd {
                map: MapName::Underground,
                at: [161.0, 161.0, -200.0],
            },
            two_way: true,
            needs: None,
            entity: 1,
            name: None,
        };
        (
            Arc::new(field()),
            Arc::new(b.finish(MapName::Underground)),
            vec![lift],
        )
    }

    #[test]
    fn a_waypoint_on_the_other_map_is_reached_through_a_connection() {
        let (over, under, links) = two_maps();
        let world = World::new(vec![over.clone(), under.clone()], &links);
        assert_eq!((world.placed(), world.unplaced), (1, 0));
        let mut f = Follower::default();
        let mut t = target(360.0, 160.0);
        t.map = MapName::Underground;
        let info = f
            .find(here(0.0, 160.0), t.clone(), Some(&over), Some(&world), 1)
            .clone();
        assert!(info.found, "{:?}", info.reason);
        assert_eq!(info.map, MapName::Overworld);
        // Two parts: to the lift on the surface, on below.
        assert_eq!(info.parts.len(), 2);
        assert_eq!(info.via.len(), 1);
        assert_eq!((info.via[0].kind, info.via[0].dir), ("lift", "down"));
        assert_eq!(info.parts[0].map, MapName::Overworld);
        assert_eq!(info.parts[1].map, MapName::Underground);
        // The first part is the path on the player's map, to the lift.
        assert_eq!(info.points, info.parts[0].points);
        let end = info.points.last().unwrap();
        assert_eq!([end[0], end[1]], [161.0, 161.0]);
        assert!((info.parts[0].length_m - 161.0).abs() < 3.0);
        assert!((info.parts[1].length_m - 199.0).abs() < 3.0);
        assert!((info.length_m - 360.0).abs() < 5.0, "{}", info.length_m);
        let last = info.parts[1].points.last().unwrap();
        assert_eq!([last[0], last[1]], [360.0, 160.0]);
        // Walking along the first part: kept; strayed: found again.
        assert_eq!(
            f.step(Some(here(80.0, 160.0)), Some(&t), 1, 0.0),
            Step::Keep
        );
        assert!(matches!(
            f.step(Some(here(80.0, 260.0)), Some(&t), 1, 0.0),
            Step::Find(..)
        ));
        // Down the lift: the player's map changed, found again from there.
        let below = Here {
            map: MapName::Underground,
            at: [161.0, 161.0, -200.0],
            have_height: true,
        };
        let Step::Find(h, tt) = f.step(Some(below), Some(&t), 1, 0.0) else {
            panic!()
        };
        let info = f.find(h, tt, Some(&under), Some(&world), 1).clone();
        assert!(info.found && info.parts.is_empty() && info.via.is_empty());
        assert!((info.length_m - 199.0).abs() < 3.0);
        // And back up: from below to a waypoint on the surface.
        let up = f
            .find(below, target(0.0, 160.0), Some(&under), Some(&world), 1)
            .clone();
        assert!(up.found);
        assert_eq!(up.via[0].dir, "up");
        assert_eq!(up.parts[1].map, MapName::Overworld);
        // Without connections: no line, as before.
        let none = f.find(here(0.0, 160.0), t, Some(&over), None, 1);
        assert_eq!(none.reason, Some("other_map"));
    }

    #[test]
    fn a_floor_out_of_reach_ends_over_it_and_says_so() {
        // Two floors with no way between them: the field at height 10
        // and, far from the player, a cellar row under it at -30.
        let mut b = GraphBuilder::default();
        let n = 12;
        let top: Vec<u32> = (0..n)
            .map(|i| b.add_node([i as f32 * 40.0, 0.0, 10.0]))
            .collect();
        let cellar: Vec<u32> = (0..n)
            .map(|i| b.add_node([360.0 + i as f32 * 8.0, 0.0, -30.0]))
            .collect();
        for i in 0..n - 1 {
            b.add_two_way(top[i], top[i + 1]);
            b.add_two_way(cellar[i], cellar[i + 1]);
        }
        let g = b.finish(MapName::Overworld);
        let mut f = Follower::default();
        let mut t = target(400.0, 0.0);
        // On the waypoint's floor: nothing to say.
        t.h = Some(10.5);
        let info = f.find(here(0.0, 0.0), t.clone(), Some(&g), None, 1).clone();
        assert!(info.found && info.ends_off_m.is_none());
        // The waypoint in the cellar: the path ends over it, 40 m too high.
        t.h = Some(-30.0);
        let info = f.find(here(0.0, 0.0), t.clone(), Some(&g), None, 1).clone();
        assert!(info.found);
        assert_eq!(info.ends_off_m, Some(40.0));
        assert!(info.points.iter().all(|p| p[2] > 9.0));
        // Without a height nothing is known about floors.
        t.h = None;
        let info = f.find(here(0.0, 0.0), t, Some(&g), None, 1).clone();
        assert!(info.found && info.ends_off_m.is_none());
    }

    #[test]
    fn a_one_way_connection_is_not_taken_back_and_route_plans_cross_maps() {
        let (over, under, mut links) = two_maps();
        links[0].two_way = false;
        links[0].kind = crate::paths::LinkKind::Portal;
        links[0].needs = Some("a key".into());
        let world = World::new(vec![over.clone(), under.clone()], &links);
        let mut f = Follower::default();
        let below = Here {
            map: MapName::Underground,
            at: [161.0, 161.0, -200.0],
            have_height: true,
        };
        let up = f.find(below, target(0.0, 160.0), Some(&under), Some(&world), 1);
        assert_eq!(up.reason, Some("other_map"));
        // Route planning: surface waypoint, then one below.
        let mut graph = |m| {
            Some(if m == MapName::Overworld {
                over.clone()
            } else {
                under.clone()
            })
        };
        let mut b = at(360.0, 160.0);
        b.map = MapName::Underground;
        let legs = plan(&mut graph, Some(&world), &[at(0.0, 160.0), b, at(8.0, 8.0)]);
        // Down in two legs; no way back up.
        assert_eq!(legs.len(), 2);
        assert_eq!(legs[0].map, MapName::Overworld);
        let then = legs[0].then.as_ref().unwrap();
        assert_eq!((then.kind, then.dir), ("portal", "across"));
        assert_eq!(then.needs.as_deref(), Some("a key"));
        assert_eq!(legs[1].map, MapName::Underground);
        assert!(legs[1].then.is_none() && legs[1].found);
    }

    #[test]
    fn the_small_dungeons_node_ranges_come_from_the_manifest() {
        let dir = std::env::temp_dir().join(format!(
            "codex-inside-ranges-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("paths.json"),
            r#"{"maps": {"overworld": {"legacy": {
                "m30_02_00_00": [0, 184], "m10_00_00_00": [184, 9000],
                "m31_03_00_00": [9000, 9098], "m35_00_00_00": [9098, 9100]}},
              "dlc": {"legacy": {"m20_00_00_00": [0, 50], "m41_00_00_00": [50, 90]}},
              "underground": {}}}"#,
        )
        .unwrap();
        let mut ow = inside_ranges(Some(&dir), MapName::Overworld);
        ow.sort_unstable();
        // The catacomb, the cave and the sewers; not Stormveil.
        assert_eq!(ow, vec![[0, 184], [9000, 9098], [9098, 9100]]);
        assert_eq!(inside_ranges(Some(&dir), MapName::Dlc), vec![[50, 90]]);
        assert!(inside_ranges(Some(&dir), MapName::Underground).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
        // No manifest, no folder: none marked.
        assert!(inside_ranges(Some(&dir), MapName::Overworld).is_empty());
        assert!(inside_ranges(None, MapName::Overworld).is_empty());
    }

    /// A hill over a tunnel (stage 50): the land along y = 40 at 150 m;
    /// the tunnel `m32_07` (nodes from 21 on): its mouth at the land's
    /// east end, a corridor going down to 130 m, and a floor at 107 m
    /// right under the land. With `joined`, stairs lead from the
    /// corridor's end down to the floor; without, nothing does (the way
    /// is a drop the graph does not know).
    fn hill_over_tunnel(joined: bool) -> Graph {
        let mut b = GraphBuilder::default();
        let land: Vec<u32> = (0..=20)
            .map(|i| b.add_node([i as f32 * 8.0, 40.0, 150.0]))
            .collect();
        for w in land.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        let corridor: Vec<u32> = (0..5)
            .map(|i| b.add_node([160.0, 48.0 + i as f32 * 8.0, 150.0 - i as f32 * 5.0]))
            .collect();
        for w in corridor.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        b.add_two_way(land[20], corridor[0]);
        let floor: Vec<u32> = (0..=7)
            .map(|i| b.add_node([80.0 + i as f32 * 8.0, 40.0, 107.0]))
            .collect();
        for w in floor.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        if joined {
            let mid = b.add_node([150.0, 60.0, 118.0]);
            b.add_two_way(corridor[4], mid);
            b.add_two_way(mid, floor[7]);
        }
        let n = b.node_count() as u32;
        let mut g = b.finish(MapName::Overworld);
        g.set_dungeons(vec![InsideDungeon {
            id: "m32_07".into(),
            range: [land.len() as u32, n],
            entrance: Some([160.0, 48.0, 150.0]),
            name: Some("Gael Tunnel".into()),
        }]);
        g
    }

    fn inside_target(x: f32, h: f32, dungeon: Option<&str>) -> Target {
        Target {
            h: Some(h),
            dungeon: dungeon.map(String::from),
            ..target(x, 40.0)
        }
    }

    fn on_hill(x: f32) -> Here {
        Here {
            map: MapName::Overworld,
            at: [x, 40.0, 150.0],
            have_height: true,
        }
    }

    #[test]
    fn a_waypoint_inside_a_dungeon_no_way_reaches_leads_to_its_entrance() {
        let g = hill_over_tunnel(false);
        // Put on the grace inside (with its dungeon), or only at its
        // height: either way the path leads to the tunnel's mouth, not to
        // the hill over the grace.
        for dungeon in [Some("m32_07"), None] {
            let mut f = Follower::default();
            let info = f
                .find(
                    on_hill(0.0),
                    inside_target(104.0, 107.0, dungeon),
                    Some(&g),
                    None,
                    1,
                )
                .clone();
            assert!(info.found, "{dungeon:?}");
            assert_eq!(info.reason, None);
            assert_eq!(
                info.entrance,
                Some(Entrance {
                    dungeon: "m32_07".into(),
                    at: [160.0, 48.0, 150.0],
                    name: Some("Gael Tunnel".into()),
                })
            );
            assert_eq!(info.ends_off_m, None);
            let end = *info.points.last().unwrap();
            assert!(
                (end[0] - 160.0).abs() < 1.0 && (end[1] - 48.0).abs() < 1.0,
                "{end:?}"
            );
            // Along the hill to its east end and into the mouth (the
            // corner smoothed).
            assert!(
                info.length_m > 160.0 && info.length_m < 169.0,
                "{}",
                info.length_m
            );
            // Followed: kept while the player walks it, found again once
            // they stray (still to the entrance).
            assert_eq!(
                f.step(Some(on_hill(80.0)), Some(&info.target), 1, 0.0),
                Step::Keep
            );
        }
        // The route's planned legs say the same.
        let mut graph = |_| Some(Arc::new(hill_over_tunnel(false)));
        let legs = plan(
            &mut graph,
            None,
            &[
                PlanPoint {
                    h: Some(150.0),
                    ..at(0.0, 40.0)
                },
                PlanPoint {
                    h: Some(107.0),
                    dungeon: Some("m32_07"),
                    ..at(104.0, 40.0)
                },
            ],
        );
        assert_eq!(legs.len(), 1);
        assert!(legs[0].found && legs[0].reason.is_none());
        assert_eq!(legs[0].entrance.as_deref(), Some("m32_07"));
        assert_eq!(legs[0].end_h, Some(150.0));
    }

    #[test]
    fn a_waypoint_on_the_land_over_a_dungeon_keeps_ending_on_the_land() {
        let g = hill_over_tunnel(false);
        let mut f = Follower::default();
        // On the hill at its own height: the hill.
        let info = f
            .find(
                on_hill(0.0),
                inside_target(104.0, 150.0, None),
                Some(&g),
                None,
                1,
            )
            .clone();
        assert!(info.found && info.entrance.is_none() && info.ends_off_m.is_none());
        let end = *info.points.last().unwrap();
        assert!(
            (end[0] - 104.0).abs() < 1.0 && (end[2] - 150.0).abs() < 1.0,
            "{end:?}"
        );
        // Without a height (a click on the map): the hill too.
        let info = f
            .find(on_hill(0.0), target(104.0, 40.0), Some(&g), None, 1)
            .clone();
        assert!(info.found && info.entrance.is_none());
        assert!((info.points.last().unwrap()[2] - 150.0).abs() < 1.0);
    }

    #[test]
    fn a_waypoint_inside_a_dungeon_a_way_reaches_is_walked_to() {
        let g = hill_over_tunnel(true);
        let mut f = Follower::default();
        let info = f
            .find(
                on_hill(0.0),
                inside_target(104.0, 107.0, Some("m32_07")),
                Some(&g),
                None,
                1,
            )
            .clone();
        assert!(info.found && info.entrance.is_none() && info.ends_off_m.is_none());
        let end = *info.points.last().unwrap();
        assert!(
            (end[0] - 104.0).abs() < 1.0 && (end[2] - 107.0).abs() < 1.0,
            "{end:?}"
        );
        // Through the mouth and down the corridor, not along the hill.
        assert!(info.points.iter().any(|p| p[1] > 70.0));
    }

    #[test]
    fn inside_the_dungeon_the_search_goes_on_from_there() {
        // The player already stands in the tunnel's corridor: no way to the
        // grace's floor from there either, and the path does not lead back
        // out to the mouth (the plan and the path inside take over).
        let g = hill_over_tunnel(false);
        let mut f = Follower::default();
        let here = Here {
            map: MapName::Overworld,
            at: [160.0, 80.0, 130.0],
            have_height: true,
        };
        let info = f
            .find(
                here,
                inside_target(104.0, 107.0, Some("m32_07")),
                Some(&g),
                None,
                1,
            )
            .clone();
        assert!(info.entrance.is_none());
        assert_eq!(
            g.dungeon_of_start(&here.at, true).map(|d| d.id.as_str()),
            Some("m32_07")
        );
        assert_eq!(g.dungeon_of_start(&on_hill(0.0).at, true), None);
        assert_eq!(
            g.dungeon_at([104.0, 40.0], 107.0).map(|d| d.id.as_str()),
            Some("m32_07")
        );
        assert_eq!(g.dungeon_at([104.0, 40.0], 150.0), None);
    }

    #[test]
    fn the_dungeons_entrances_are_read_beside_the_graphs() {
        let dir = std::env::temp_dir().join(format!(
            "codex-inside-dungeons-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let paths = dir.join("paths");
        std::fs::create_dir_all(&paths).unwrap();
        std::fs::write(
            paths.join("paths.json"),
            r#"{"maps": {"overworld": {"legacy": {
                "m32_07_00_00": [12344, 12880], "m10_00_00_00": [0, 9000],
                "m31_03_00_00": [9000, 9098]}}}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("items.json"),
            r#"{"format": 1, "dungeons": [
                {"id": "m32_07", "name": "Gael Tunnel", "map": "overworld",
                 "x": 4798.1, "y": 6479.3, "h": 150.6},
                {"id": "m31_03", "name": "Groveside Cave"}]}"#,
        )
        .unwrap();
        let mut d = inside_dungeons(Some(&paths), MapName::Overworld);
        d.sort_by_key(|d| d.range);
        assert_eq!(
            d,
            vec![
                InsideDungeon {
                    id: "m31_03".into(),
                    range: [9000, 9098],
                    entrance: None,
                    name: None,
                },
                InsideDungeon {
                    id: "m32_07".into(),
                    range: [12344, 12880],
                    entrance: Some([4798.1, 6479.3, 150.6]),
                    name: Some("Gael Tunnel".into()),
                },
            ]
        );
        assert!(inside_dungeons(Some(&paths), MapName::Dlc).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(inside_dungeons(Some(&paths), MapName::Overworld).is_empty());
    }

    #[test]
    fn the_path_goes_on_inside_a_small_dungeon() {
        use crate::coords::{BlockId, LegacyConv, WorldMapper};
        use crate::tracker::{RawSample, Tracker};
        // A cave whose frame is the frame of grid block (60, 42, 37).
        let mapper = WorldMapper::new(vec![LegacyConv {
            src: (31, 3, 0),
            src_pos: [0.0; 3],
            dst: (60, 42, 37),
            dst_pos: [0.0; 3],
        }]);
        let sample = |block: BlockId, ptr, at: [f32; 3]| RawSample {
            unix_ms: 1,
            player_ptr: ptr,
            block: block.0,
            previous_block: -1,
            havok: at,
            chunk: [0.0; 3],
            debug_blocks: [-1, -1],
            game: None,
        };
        let mut t = Tracker::new();
        let land = t.update(
            &sample(BlockId::from_parts(60, 42, 37, 0), 1, [0.0, 90.0, 0.0]),
            &mapper,
        );
        let outside = Here::of(&land).unwrap();
        let cave = t.update(
            &sample(BlockId::from_parts(31, 3, 0, 0), 2, [40.0, 70.0, 0.0]),
            &mapper,
        );
        // Inside: the true place on the overworld's pixels, with the
        // height, 40 m east of where the player was outside.
        let inside = Here::of(&cave).expect("a place inside");
        assert_eq!(inside.map, MapName::Overworld);
        assert!(inside.have_height && inside.at[2] == 70.0);
        assert!((inside.at[0] - (outside.at[0] + 40.0)).abs() < 0.01);
        assert_eq!(inside.at[1], outside.at[1]);
        // The follower finds a path from there (it kept the old one
        // while the player was inside before).
        let mut f = Follower::default();
        let target = target(inside.at[0] + 100.0, inside.at[1]);
        assert_eq!(
            f.step(Some(inside), Some(&target), 1, 0.0),
            Step::Find(inside, target.clone())
        );
    }

    /// The walking path recorded in a live game from Groveside Cave's
    /// boss room out to an item on the land (stage 30): pixel, pixel,
    /// height. The first 16 points lie in the cave (`m31_03`), the mouth
    /// is at the 16th, the rest on the land.
    const GROVESIDE_PATH: [[f32; 3]; 24] = [
        [3596.4336, 6964.5186, 87.96],
        [3599.7407, 6967.663, 88.28],
        [3604.7458, 6970.454, 88.83],
        [3616.0156, 6974.5625, 89.98],
        [3617.7188, 6976.6406, 90.44],
        [3619.2812, 6980.75, 91.48],
        [3619.2188, 6986.625, 93.0],
        [3617.3438, 6992.172, 94.41],
        [3613.2344, 6999.6406, 95.94],
        [3613.2812, 7011.3906, 98.33],
        [3616.6406, 7025.922, 102.05],
        [3618.8125, 7029.6875, 102.73],
        [3622.7188, 7033.828, 103.95],
        [3632.2656, 7040.2188, 107.5],
        [3643.1719, 7043.8438, 110.13],
        [3648.9062, 7046.8125, 111.13],
        [3661.0781, 7059.297, 112.55],
        [3668.4844, 7064.203, 112.41],
        [3681.8281, 7067.2344, 111.16],
        [3687.2969, 7070.1875, 110.06],
        [3699.7969, 7079.5938, 107.3],
        [3708.2031, 7082.953, 106.34],
        [3722.0469, 7085.5596, 105.55],
        [3726.5, 7085.7, 105.5],
    ];

    #[test]
    fn from_groveside_caves_boss_room_the_path_starts_inside_and_leads_out_through_the_mouth() {
        use crate::coords::{BlockId, LegacyConv, WorldMapper};
        use crate::paths::GraphBuilder;
        use crate::tracker::{RawSample, Tracker};
        let mut b = GraphBuilder::default();
        let nodes: Vec<u32> = GROVESIDE_PATH.iter().map(|p| b.add_node(*p)).collect();
        for w in nodes.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        let mut g = b.finish(MapName::Overworld);
        g.set_inside(vec![[nodes[0], nodes[15] + 1]]);

        // The position as recorded: the block m31_03, the game's own
        // metres in it; the cave's frame is that of grid block (42, 37).
        let mapper = WorldMapper::new(vec![LegacyConv {
            src: (31, 3, 0),
            src_pos: [0.0; 3],
            dst: (60, 42, 37),
            dst_pos: [0.0; 3],
        }]);
        let p = Tracker::new().update(
            &RawSample {
                unix_ms: 1,
                player_ptr: 1,
                block: BlockId::from_parts(31, 3, 0, 0).0,
                previous_block: BlockId::from_parts(60, 42, 37, 0).0,
                havok: [-113.31476, 88.03759, 69.10056],
                chunk: [0.0; 3],
                debug_blocks: [-1, -1],
                game: None,
            },
            &mapper,
        );
        // No live point on the map (none was seen before), the true
        // place inside as the page showed it: (3598.7, 6970.9).
        assert!(p.map.is_none());
        let here = Here::of(&p).expect("a place inside");
        assert!((here.at[0] - 3598.745).abs() < 0.2 && (here.at[1] - 6970.885).abs() < 0.2);
        assert!(here.have_height && (here.at[2] - 88.04).abs() < 0.01);

        let kukri = Target {
            h: Some(105.2),
            ..target(3726.5, 7085.7)
        };
        let mut f = Follower::default();
        let path = f.find(here, kukri, Some(&g), None, 0).clone();
        assert!(path.found && path.ends_off_m.is_none(), "{path:?}");
        // It starts at the player, goes on in the cave beside them (not
        // on the land 22 m over their head) ...
        assert_eq!(path.points[0], here.at);
        let d = |a: &[f32; 3], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        assert!(d(&path.points[1], [here.at[0], here.at[1]]) < 10.0 && path.points[1][2] < 90.0);
        // ... climbs out through the mouth ...
        let out = path.out.expect("the way out");
        assert!(
            d(&path.points[out], [3661.1, 7059.3]) < 8.0,
            "{:?}",
            path.points[out]
        );
        assert!(
            path.points[..out]
                .iter()
                .any(|q| d(q, [3648.9, 7046.8]) < 4.0)
        );
        assert!(path.points[out][2] > 110.0);
        assert!(
            path.points[..out]
                .windows(2)
                .all(|w| w[1][2] >= w[0][2] - 0.5)
        );
        // ... and is as long as the way walked, not the 172 m straight.
        assert!((path.length_m - 208.0).abs() < 12.0, "{}", path.length_m);
        assert!((path.straight_m - 171.7).abs() < 1.0, "{}", path.straight_m);

        // To the grace inside (10 m in from the mouth): the path ends in
        // the cave and has no way out; from the land to it neither.
        let grace = Target {
            h: Some(110.2),
            ..target(3647.7, 7042.6)
        };
        let inside = f.find(here, grace.clone(), Some(&g), None, 0).clone();
        assert!(inside.found && inside.out.is_none(), "{inside:?}");
        assert!(d(inside.points.last().unwrap(), [3647.7, 7042.6]) < 5.0);
        let land = Here {
            map: MapName::Overworld,
            at: [3706.8, 7083.2, 106.2],
            have_height: true,
        };
        let from_land = Follower::default()
            .find(land, grace, Some(&g), None, 0)
            .clone();
        assert!(from_land.found && from_land.out.is_none(), "{from_land:?}");
        assert!(d(from_land.points.last().unwrap(), [3647.7, 7042.6]) < 5.0);
    }

    #[test]
    fn a_connection_says_its_kind_and_direction() {
        use crate::paths::{LinkEnd, LinkKind, Via};
        let via = |kind, from_h: f32, to_h: f32| {
            let end = |h| LinkEnd {
                map: MapName::Dlc,
                at: [1.0, 2.0, h],
            };
            let v = PathVia::of(&Via {
                link: 0,
                back: false,
                kind,
                needs: None,
                name: None,
                from: end(from_h),
                to: end(to_h),
            });
            (v.kind, v.dir)
        };
        // A spiritspring is ridden up or fallen into; a stretch the
        // graphs do not hold and a warp lead across, whatever the
        // heights.
        assert_eq!(via(LinkKind::Spring, 10.0, 90.0), ("spring", "up"));
        assert_eq!(via(LinkKind::Spring, 90.0, 10.0), ("spring", "down"));
        assert_eq!(
            via(LinkKind::Unmapped, 80.0, -552.0),
            ("unmapped", "across")
        );
        assert_eq!(via(LinkKind::Warp, -130.0, 347.0), ("warp", "across"));
        assert_eq!(via(LinkKind::Descent, 20.0, 5.0), ("descent", "down"));
        // The names are the ones the links file holds.
        for k in [LinkKind::Spring, LinkKind::Unmapped, LinkKind::Dungeon] {
            let json = serde_json::to_string(&k).unwrap();
            assert_eq!(json, format!("\"{}\"", k.as_str()));
            assert_eq!(serde_json::from_str::<LinkKind>(&json).unwrap(), k);
        }
    }

    #[test]
    fn distance_to_a_polyline() {
        let pts = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]];
        assert_eq!(distance_to_line(&pts, [5.0, 3.0]), 3.0);
        assert_eq!(distance_to_line(&pts, [13.0, 5.0]), 3.0);
        assert_eq!(distance_to_line(&pts, [-4.0, 3.0]), 5.0);
    }
}
