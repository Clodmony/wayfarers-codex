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
use crate::paths::beyond::{Beyond, leaves, together};
use crate::paths::decks::Deck;
use crate::paths::foes;
use crate::paths::{
    Found, Graph, InsideDungeon, Link, LinkEnd, NoPath, NoteKind, Point, Route, Via, WayNote, World,
};
use crate::server::MapState;
use crate::store::Store;
use crate::tracker::{Position, Status};
use crate::ways::actions::StepOff;
use crate::ways::{Gate, GateKind, WorldState};
use std::sync::atomic::{AtomicBool, Ordering};

/// Permissions for an already computed line. The path thread finds the
/// handful of predicates on this walk, so observing a flag never needs
/// a graph lock or a search on the game thread. Revocation is permanent,
/// even if the next sample immediately undoes the change.
#[derive(Default)]
pub(crate) struct WalkWatch {
    crossings: Vec<(Gate, Point, Point)>,
    areas: Vec<Gate>,
    links: Vec<(Link, bool)>,
    stops: Vec<Gate>,
    action: bool,
    closed: AtomicBool,
    refresh: AtomicBool,
}

impl WalkWatch {
    pub fn valid(&self) -> bool {
        !self.closed.load(Ordering::Acquire)
    }

    pub fn keep(&self) -> bool {
        self.valid() && !self.refresh.load(Ordering::Acquire)
    }

    pub fn observe(&self, old: &WorldState, new: &WorldState) {
        // Mounting changes the next instruction. Keep the approach to
        // that action while recalculating, but still test every real
        // closure (including one observed in the same sample).
        let mode_change = old.mounted != new.mounted
            && (self.action
                || !self.links.is_empty()
                || self
                    .crossings
                    .iter()
                    .any(|(g, _, _)| g.kind == GateKind::Ladder));
        let same_mode;
        let gates = if mode_change {
            same_mode = WorldState {
                mounted: old.mounted,
                ..new.clone()
            };
            &same_mode
        } else {
            new
        };
        let permits = |g: &Gate, a: &Point, b: &Point, s: &WorldState| {
            g.open_in(s) || (g.kind != GateKind::Wall && g.passable_closed(s, a, b))
        };
        if !new.known
            || !old.known
            || new.live() != old.live()
            || self
                .crossings
                .iter()
                .any(|(g, a, b)| permits(g, a, b, old) && !permits(g, a, b, gates))
            || self
                .areas
                .iter()
                .any(|g| g.open_in(old) && !g.open_in(gates))
            || self
                .links
                .iter()
                .any(|(l, back)| !l.available(*back, gates))
        {
            self.closed.store(true, Ordering::Release);
        } else if mode_change
            || self.stops.iter().any(|g| {
                g.watched_flags()
                    .any(|f| old.flags.contains(&f) != new.flags.contains(&f))
                    || g.keys().iter().any(|&id| old.count(id) != new.count(id))
            })
        {
            self.refresh.store(true, Ordering::Release);
        }
    }

    fn along(&mut self, graph: &Graph, points: &[Point]) {
        let t = graph.gates();
        if t.is_empty() {
            return;
        }
        // Graph::walk_points preserves both ends of gated edges. Compare
        // positions, including coincident nodes, not nearest-floor guesses.
        let edges: std::collections::HashSet<_> = points
            .windows(2)
            .map(|p| (p[0].map(f32::to_bits), p[1].map(f32::to_bits)))
            .collect();
        for &(a, b, i) in &t.edges {
            let (a, b) = (graph.position(a), graph.position(b));
            // The end of an onward preview can be clipped part way
            // along its final edge.
            let cut = matches!(points, [.., p, q] if *p==a && *q!=a
                && cursor(&[a,b],*q,true).is_some_and(|(_,_,d)|d<0.001));
            if cut || edges.contains(&(a.map(f32::to_bits), b.map(f32::to_bits))) {
                self.crossings.push((t.gates[i as usize].clone(), a, b));
            }
        }
        for &(first, end, i) in &t.nodes {
            if points.iter().any(|&p| {
                graph
                    .unique_node(p)
                    .is_some_and(|n| (first..end).contains(&n))
            }) {
                self.areas.push(t.gates[i as usize].clone());
            }
        }
        self.areas.extend(
            t.gates
                .iter()
                .filter(|g| g.area.is_some() && points.iter().any(|p| g.floods(p)))
                .cloned(),
        );
    }

    pub fn onward<'a>(graph: &Graph, legs: impl IntoIterator<Item = &'a Vec<Point>>) -> Self {
        let mut check = Self::default();
        for leg in legs {
            check.along(graph, leg);
        }
        check
    }

    pub fn path(graphs: &Graphs, path: &PathInfo, here: Option<Here>) -> Self {
        let mut check = Self::default();
        if let Some(graph) = graphs.raw.get(&path.map) {
            check.along(graph, &path.points);
            // A standing wall can also interrupt the hop between the
            // last node and the waypoint, or the hop onto the graph.
            for g in &graph.gates().gates {
                if let Some(here) = here
                    && g.kind == GateKind::Wall
                    && g.open_in(&graphs.state)
                    && [path.points.first(), path.points.last()]
                        .into_iter()
                        .flatten()
                        .any(|p| {
                            (g.at[0] - p[0]).hypot(g.at[1] - p[1]) < 18.
                                && (g.at[2] - p[2]).abs() < 8.
                        })
                {
                    let mut shut = graphs.state.clone();
                    for f in &g.flags {
                        shut.flags.remove(f);
                    }
                    let mut trial = path.clone();
                    stop_at_wall(&mut trial, graph, &here, &shut);
                    if trial.blocked.as_ref().is_some_and(|b| b.id == g.id) {
                        check.areas.push(g.clone());
                    }
                }
            }
        }
        for part in path.parts.iter().skip(1) {
            if let Some(graph) = graphs.raw.get(&part.map) {
                check.along(graph, &part.points);
            }
        }
        for v in &path.via {
            for l in &graphs.links {
                let back = l.to == v.from && l.from == v.to;
                if (back || (l.from == v.from && l.to == v.to)) && l.available(back, &graphs.state)
                {
                    check.links.push((l.clone(), back));
                }
            }
        }
        // The gate a place without ground stands for, open or shut.
        let to = &path.target;
        let beyond = (graphs.raw.get(&to.map)).and_then(|g| g.beyond_at([to.x, to.y], to.h));
        check.stops.extend(beyond.map(|b| b.gate().clone()));
        for b in path.blocked.iter().chain(&path.shorter_closed) {
            check.action |= b.action.is_some();
            check.stops.extend(
                graphs
                    .raw
                    .values()
                    .flat_map(|g| &g.gates().gates)
                    .chain(graphs.links.iter().filter_map(|l| l.gate.as_ref()))
                    .filter(|g| g.id == b.id)
                    .cloned(),
            );
        }
        check
    }
}

/// A same-map lift has two disjoint walks. Once aboard, only the walk
/// *from* the landing belongs to the guide. Never interpolate up the shaft
/// or treat an unavailable connection as permission to board.
pub(crate) struct LiftRide {
    from: Point,
    pub to: Point,
    motion: Motion,
    pub exit: PathInfo,
}

enum Motion {
    /// A flagged lift, and its platform's floor where that is known.
    Flag(u32, Option<Deck>),
    Hand(String),
    /// A flagged lift, left at a ledge while it moves.
    Ledge(u32, StepOff, String),
}

impl LiftRide {
    pub fn new(graphs: &Graphs, p: &PathInfo) -> Option<Self> {
        let via = p.via.first()?;
        if via.kind != "lift" || p.map != via.to.map || p.target.map != p.map {
            return None;
        }
        let motion = graphs.links.iter().find_map(|l| {
            let back = l.from == via.to && l.to == via.from;
            if !(back || (l.from == via.from && l.to == via.to))
                || !l.available(back, &graphs.state)
            {
                return None;
            }
            if l.hand_lift() {
                let name = via.name.as_deref().unwrap_or("the lift");
                // An intermediate exit is also the start of a further ride.
                let stop =
                    if graphs.links.iter().any(|next| {
                        next.hand_lift() && next.from == via.to && next.name == via.name
                    }) {
                        "ledge"
                    } else if via.dir == "up" {
                        "top"
                    } else {
                        "bottom"
                    };
                return Some(Motion::Hand(format!(
                    "Ride {name} {}. Step off at the {stop} ({} m).",
                    via.dir,
                    via.to.at[2].round()
                )));
            }
            let lift = l.gate.as_ref()?.lift.as_ref()?;
            let moving = lift.moving;
            (moving != 0).then(|| match lift.step_off {
                Some(s) => Motion::Ledge(
                    moving,
                    s,
                    format!("Ride the lift {}. {} at the ledge.", via.dir, s.verb()),
                ),
                None => Motion::Flag(moving, Deck::of(p.map, lift.platform)),
            })
        })?;
        let part = p.parts.get(1)?;
        if part.map != p.map
            || part.points.is_empty()
            || (matches!(motion, Motion::Flag(..)) && part.points.len() < 2)
        {
            return None;
        }
        let mut exit = p.clone();
        exit.points = part.points.clone();
        exit.notes = part.notes.clone();
        exit.ends_short = part.ends_short;
        exit.from = [via.to.at[0], via.to.at[1]];
        exit.parts.remove(0);
        exit.via.remove(0);
        exit.corner = None;
        exit.out = None;
        // A hidden wall on the exit walk still stops the line.
        stop_at_wall(
            &mut exit,
            graphs.raw.get(&p.map)?,
            &Here {
                at: via.to.at,
                map: p.map,
                have_height: true,
            },
            &graphs.state,
        );
        Some(Self {
            from: via.from.at,
            to: via.to.at,
            motion,
            exit,
        })
    }

    pub fn aboard(&self, h: Here) -> bool {
        let [x, y, z] = h.at;
        if let Motion::Ledge(_, s, _) = &self.motion {
            // On the platform itself, until it has passed the ledge.
            let (low, high) = if self.from[2] < self.to[2] {
                (self.from[2] - 2., self.to[2] + 6.)
            } else {
                (self.to[2] - 2., self.from[2] + 2.)
            };
            return h.map == self.exit.map
                && h.have_height
                && (low..=high).contains(&z)
                && s.carries(&h.at);
        }
        if self.hand_note().is_some() {
            // Only the first available ride on the current route can be
            // boarded. Leave the approach lit until clear of its floor,
            // then follow the platform between stops. The stops are on
            // shore: on the east ride the platform passes nearly 10 m
            // north of their line. Do not snap to a ledge we pass by.
            return h.map == self.exit.map
                && h.have_height
                && (z - self.from[2]).abs() > 1.5
                && (z - self.to[2]).abs() > 0.75
                && crate::paths::live::lift_offset(self.from, self.to, h.at)
                    .is_some_and(|d| d <= 10.);
        }
        let over = match self.motion {
            // The stop's own point is on the shore of some platforms, and
            // on a big one the far side is well away from it.
            Motion::Flag(_, Some(deck)) => deck.carries(&h.at),
            _ => (x - self.from[0]).hypot(y - self.from[1]) <= 4.,
        };
        h.map == self.exit.map
            && h.have_height
            && z >= self.from[2].min(self.to[2]) - 2.
            && z <= self.from[2].max(self.to[2]) + 2.
            && over
    }

    pub fn moving(&self, s: &WorldState) -> bool {
        matches!(self.motion, Motion::Flag(flag, _) | Motion::Ledge(flag, ..)
            if s.known && s.flags.contains(&flag))
    }

    pub fn hand_note(&self) -> Option<&str> {
        match &self.motion {
            Motion::Hand(text) | Motion::Ledge(_, _, text) => Some(text),
            Motion::Flag(..) => None,
        }
    }
}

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
/// With no walking path, a search is tried again too once the player is
/// this much higher or lower than at the last search (metres): a lift
/// ride or a drop moves the player to another floor, not across the map
/// (the waterwheel in Raya Lucaria, 2026-12-20: no path from the moving
/// lift, and none sought again at its landings).
pub const RETRY_CLIMBED_M: f32 = 4.0;

/// Going up or down faster than this, and more than sideways, the player is
/// in the air or on something that carries them (metres a second): a rising
/// trap, a fall, a lift. A ladder is climbed slower.
const AIR_MPS: f32 = 2.5;
/// Once in the air, this is enough to still be there (metres a second): at
/// the top a rising trap slows down before it sinks.
const HOVER_MPS: f32 = 0.8;
/// So long after the last such move the player stands again (seconds). A
/// recorded trap hung at its top for 0.7 s.
const LANDED_S: f64 = 1.0;
/// The least time between two heights compared (seconds): the game's
/// position is read about five times a second.
const AIR_READ_S: f64 = 0.15;
/// Heights further apart in time say nothing about the moment (seconds).
const AIR_GAP_S: f64 = 0.8;
/// A later stop of the route with items still to pick up is walked to
/// first when the walking path to it is at most this long (metres),
/// stays within [`NEARBY_FLOOR_M`] of the player's height, and is at most
/// [`NEARBY_SHARE`] of the walk to the route's next stop: an item right
/// beside the player, never one behind a wall or on another floor, and
/// never a detour when the next stop is about as near (owner, 2026-12-20,
/// findings 26 and 28).
pub const NEARBY_M: f32 = 60.0;
/// How far up or down from the player a detour's walk may go (metres).
pub const NEARBY_FLOOR_M: f32 = 6.0;
/// A new detour's walk is at most this share of the walk to the route's
/// next stop.
pub const NEARBY_SHARE: f32 = 0.5;
/// The least time between two looks for a stop beside the player (s).
pub const NEARBY_GAP_S: f64 = 1.0;

/// Whether a walk `f` to `(x, y, h)` from height `from_h` is a short walk
/// on the same floor that reaches the stop, within `limit_m`.
pub fn nearby_walk(f: &crate::paths::Found, from_h: f32, to: Point, limit_m: f32) -> bool {
    f.length_m <= limit_m
        && f.points
            .iter()
            .all(|p| (p[2] - from_h).abs() <= NEARBY_FLOOR_M)
        && f.points.last().is_some_and(|p| {
            (p[0] - to[0]).hypot(p[1] - to[1]) <= 3.0 && (p[2] - to[2]).abs() <= NEARBY_FLOOR_M
        })
}

/// Whether a walk of `walk_m` to a later stop goes before the route's
/// next stop, `next_m` on foot from the player (infinite when no walk
/// there is known: another map, no way found). Once taken the detour stays
/// ([`crate::nearby::Hold`]). The walk itself is checked with
/// [`nearby_walk`].
pub fn nearby_first(walk_m: f32, next_m: f32) -> bool {
    walk_m <= NEARBY_M && walk_m <= next_m * NEARBY_SHARE
}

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

/// How far over or under the target's height `h` a path ends, when that is
/// worth saying: not where the player stands for a marker off its floor.
fn off_floor(g: Option<&Graph>, target: &Target, h: f32, end: &crate::paths::Point) -> Option<f32> {
    let stands = g
        .filter(|g| g.map == target.map)
        .and_then(|g| g.stands_at([target.x, target.y], h));
    ((end[2] - stands.unwrap_or(h)).abs() > OFF_FLOOR_M).then_some(end[2] - h)
}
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
    /// Those of them whose calculated network does not fit the graph read
    /// from the player's game files: the older, coarser ways are in use.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub older: Vec<MapName>,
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
        let next = store.next_waypoint()?;
        let w = &next.waypoint;
        Some(Target {
            route: next.route.clone(),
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
    /// The walk stops short of the destination ([`PathInfo::ends_short`]).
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
    /// "Dismount first.": what the first connection asks of the player,
    /// said close to it ([`crate::ways::CLOSE_M`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stance: Option<&'static str>,
    /// "Step off" or "Run off": the lift is left at a ledge in its shaft,
    /// while it moves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_off: Option<&'static str>,
    pub from: LinkEnd,
    pub to: LinkEnd,
}

impl PathVia {
    /// As a search gives it, before [`say_where`].
    fn plain(&self) -> PathVia {
        PathVia {
            stance: None,
            ..self.clone()
        }
    }

    fn of(v: &Via) -> PathVia {
        let dh = v.to.at[2] - v.from.at[2];
        PathVia {
            kind: v.kind.as_str(),
            dir: match v.kind {
                crate::paths::LinkKind::Portal
                | crate::paths::LinkKind::Coffin
                | crate::paths::LinkKind::Dungeon
                | crate::paths::LinkKind::Unmapped
                | crate::paths::LinkKind::Warp
                | crate::paths::LinkKind::Ride => "across",
                _ if dh < 0.0 => "down",
                _ => "up",
            },
            needs: v.needs.clone(),
            name: v.name.clone(),
            stance: None,
            step_off: v.step_off.map(|s| s.verb()),
            from: v.from,
            to: v.to,
        }
    }
}

/// Whether the player at `here` has to go through the gate of `b` for the
/// place: not one who stands in there already.
fn leads_out(b: &Beyond, here: &Here, place: &Target) -> bool {
    let inside = b.link.to.map == here.map && b.holds(&here.at);
    b.link.to.map == place.map
        && place.h.is_some_and(|h| b.holds(&[place.x, place.y, h]))
        && !inside
}

/// The area without ground `place` lies in ([`crate::paths::beyond`]), as the
/// player's world leaves it.
fn beyond_of<'a>(
    here: &Here,
    place: &Target,
    graph: Option<&'a Graph>,
    world: Option<&'a World>,
) -> Option<&'a Beyond> {
    let g = graph
        .filter(|g| g.map == place.map)
        .or_else(|| world?.graph_at(place.map))?;
    g.beyond_at([place.x, place.y], place.h)
        .filter(|b| leads_out(b, here, place))
}

/// The place itself, or the ground before the gate it stands for.
fn at_gate(place: &Target, beyond: Option<&Beyond>) -> Target {
    let mut to = place.clone();
    if let Some(b) = beyond {
        (to.x, to.y, to.h) = (b.ground[0], b.ground[1], Some(b.ground[2]));
        to.dungeon = None;
    }
    to
}

/// The gate of such an area as the connection a way ends at.
fn through(l: &Link) -> PathVia {
    PathVia::of(&Via {
        link: 0,
        back: false,
        kind: l.kind,
        from: l.from,
        to: l.to,
        needs: None,
        name: l.name.clone(),
        step_off: None,
    })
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
    /// Unsmoothed first leg, for checking the actual link ahead.
    #[serde(skip)]
    pub walk_nodes: Arc<[u32]>,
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
    /// ([`crate::paths::END_HOP_M`]). The last point is still on the graph.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ends_short: bool,
    /// No way in to the waypoint is known from here (stage 72, finding
    /// 23): the path only leads to the nearest ground the graph reaches
    /// over or under it (`ends_short` is set as well), or to the back of
    /// a door that opens from its other side only (`blocked`). That end
    /// is no place to go to: the guide marks no stop there and says that
    /// no way in is known.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_way_in: bool,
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
    /// What the search counted beyond the metres for uncertain or harmful
    /// places on the way (0 without any, or when not found).
    #[serde(skip)]
    pub risk_m: f32,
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
        (Some(end), _) if flat2([end[0], end[1]], to) > crate::paths::END_HOP_M => false,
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
    // Not to the land over the entrance either (a mark the ground does
    // not reach). The mark can stand behind the entrance's shut door:
    // then up to the door.
    let f = g
        .find(from, have_height, [e[0], e[1]], Some(e[2]))
        .ok()
        .filter(|f| {
            !f.ends_short
                && f.points
                    .last()
                    .is_some_and(|end| (end[2] - e[2]).abs() <= OFF_FLOOR_M)
        })
        .or_else(|| g.find_beside(from, have_height, e, ENTRANCE_BESIDE_M, OFF_FLOOR_M))?;
    Some((
        f,
        Entrance {
            dungeon: d.id.clone(),
            at: e,
            name: d.name.clone(),
        },
    ))
}

/// How far from a dungeon's mark the walk to it may end (metres).
const ENTRANCE_BESIDE_M: f32 = 15.;

/// Whether a walk that ends at `end` is no way to a waypoint at height `h`
/// inside a small dungeon (finding 13): it ends outside that dungeon, on
/// ground far above or below.
fn over_dungeon(
    g: &Graph,
    dungeon: Option<&str>,
    to: [f32; 2],
    h: Option<f32>,
    end: Option<&Point>,
) -> bool {
    let (Some(h), Some(end)) = (h, end) else {
        return false;
    };
    (end[2] - h).abs() > OFF_FLOOR_M
        && dungeon_of_target(g, dungeon, to, Some(h)).is_some_and(|d| {
            g.dungeon_at([end[0], end[1]], end[2])
                .is_none_or(|e| e.id != d.id)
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
        || old.blocked.is_some()
        || old.ends_off_m.is_some()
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
    // Join only where both searches attach to the very same point.
    if end != leg[0] {
        return None;
    }
    let at = points.len() - 1;
    let first = 1;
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
/// A lift that only has to be called (or waited for) is told when it saves
/// this much, however long the rest of the way is.
const CALL_SAVES_M: f32 = 200.0;

/// What the page and the walk test ask after their search: the closed ways
/// of the player's own map, then the closed connections. `all`: the graphs
/// joined at every connection, read only when they are needed.
pub fn explain_ways(
    info: &mut PathInfo,
    raw: Option<&Graph>,
    all: impl FnOnce() -> Option<(Arc<World>, Vec<Link>)>,
    here: &Here,
    state: &crate::ways::WorldState,
) {
    info.world_state = state.known;
    // What shuts the way to the gate of a place without ground.
    let beyond = raw.and_then(|g| {
        let made = g.beyond_in(state);
        made.into_iter().find(|b| leads_out(b, here, &info.target))
    });
    let gate = at_gate(&info.target, beyond.as_ref());
    let place = std::mem::replace(&mut info.target, gate);
    explain_to(info, raw, all, here, state);
    info.target = place;
}

fn explain_to(
    info: &mut PathInfo,
    raw: Option<&Graph>,
    all: impl FnOnce() -> Option<(Arc<World>, Vec<Link>)>,
    here: &Here,
    state: &crate::ways::WorldState,
) {
    if let Some(raw) = raw {
        explain_closed(info, raw, here, state);
    }
    if state.known
        && (info.blocked.as_ref()).is_none_or(|b| b.inactive || b.leads_to.is_some())
        && let Some((all, links)) = all()
    {
        explain_closed_link(info, &all, &links, here, state);
    }
}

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
    // This is the intended end of a reachable walk. A different route
    // through a closed gate must not replace the descent instructions.
    if !state.known
        || info
            .notes
            .last()
            .is_some_and(|n| n.kind == NoteKind::Descent)
        || (raw.gates().is_empty() && state.inventory.is_none())
        || info.map != info.target.map
        || info.corner.is_some()
    {
        return;
    }
    let to = [info.target.x, info.target.y];
    let failed =
        !info.found || info.ends_short || info.ends_off_m.is_some() || info.entrance.is_some();
    if !failed && !info.via.is_empty() {
        return;
    }
    let f = if failed {
        raw.find_usable(here.at, here.have_height, to, info.target.h, state)
    } else {
        raw.find(here.at, here.have_height, to, info.target.h)
    };
    let Ok(f) = f else {
        return;
    };
    let Some((mut b, mut pts, mut notes)) = raw.blocked_prefix(&f, state) else {
        return;
    };
    if failed {
        let control = b.action.as_ref().is_some_and(|a| a.control.is_some());
        if state.live() && (control || foes::has(b.id)) {
            let filtered = raw.with_state(state);
            let graph = filtered.as_ref().unwrap_or(raw);
            if let Some(walk) = control_walk(graph, here, &mut b, state) {
                pts = walk.points;
                notes = walk.notes;
            }
        }
        // A locked local lift already ends at its boarding vertex.
        if !b.inactive {
            stop_before_shaft(&mut b, here.at, &mut pts, &mut notes);
        }
        info.parts.clear();
        info.via.clear();
        info.notes = notes;
        info.length_m = crate::paths::length(&pts);
        info.points = pts;
        info.found = true;
        info.reason = None;
        info.ends_off_m = None;
        info.ends_short = false;
        info.no_way_in = one_way_from_behind(&b);
        info.entrance = None;
        info.out = None;
        b.leads_to = f.points.last().copied();
        info.blocked = Some(b);
    } else if f.length_m <= info.length_m * SHORTER_PART
        && info.length_m - f.length_m >= SHORTER_BY_M
    {
        info.shorter_closed = Some(b);
    }
}

/// A closed way that is a door opening only from its other side, met
/// from its back (finding 23): no way round to its front is known (else
/// the search had taken it). That is no way in, not a thing to do at the
/// door. From its front the player opens it: that stays a closed way.
fn one_way_from_behind(b: &crate::ways::Blocked) -> bool {
    b.kind == crate::ways::GateKind::OneWay
        && b.action
            .as_ref()
            .is_some_and(|a| a.side == crate::ways::actions::Side::Back)
}

/// How far from a lift's lever the walk to it may end (metres).
const LIFT_LEVER_M: f32 = 8.;

/// A lever can snap to a point on the platform, and the walk to a
/// lever on the opposite bank can cross the empty shaft. Stop on the
/// approach, including while the lift moves or no control walk exists.
fn stop_before_shaft(
    b: &mut crate::ways::Blocked,
    start: Point,
    points: &mut Vec<Point>,
    notes: &mut Vec<WayNote>,
) {
    if b.kind != crate::ways::GateKind::Lift {
        return;
    }
    let Some(action) = b.action.as_ref() else {
        return;
    };
    let [x, y, h] = action.approach.at;
    // Stops mark the platform centre. Leave a half metre on the
    // approach side of the lever, or one half cell without a lever.
    let radius = action
        .control
        .map_or(4., |p| ((p[0] - x).hypot(p[1] - y) + 0.5).clamp(4., 8.));
    let mut a = start;
    for i in 0..points.len() {
        let q = points[i];
        if (q[2] - h).abs() <= 3. && distance_to_line(&[a, q], [x, y]) < radius {
            // Clip the existing segment. Never invent a final walk
            // from a graph vertex to the lever.
            let mut lo = 0.;
            let mut hi = 1.;
            let along = |t: f32| std::array::from_fn(|j| a[j] + t * (q[j] - a[j]));
            for _ in 0..12 {
                let t = (lo + hi) * 0.5;
                if distance_to_line(&[a, along(t)], [x, y]) < radius {
                    hi = t;
                } else {
                    lo = t;
                }
            }
            points.truncate(i);
            if lo > 0. || points.is_empty() {
                points.push(along(lo));
            }
            notes.retain(|n| points.contains(&n.at));
            if action.control != Some(b.at) {
                b.at = *points.last().unwrap();
            }
            return;
        }
        a = q;
    }
}

/// Only send the player to an interaction on supported, reachable
/// ground. Never manufacture a last segment to the decorative marker.
fn control_walk(
    graph: &Graph,
    here: &Here,
    b: &mut crate::ways::Blocked,
    state: &crate::ways::WorldState,
) -> Option<crate::paths::Found> {
    if foes::has(b.id) {
        return foes::walk(graph, here, b, state);
    }
    let action = b.action.as_ref()?;
    // It is opened right here, without the lever: no walk leads to that.
    if b.kind == crate::ways::GateKind::Lever && action.side == crate::ways::actions::Side::Front {
        return None;
    }
    let Some(control) = action.control else {
        // To wait for a platform: the ground by its shaft, not only the last
        // point before a long step onto it.
        let at = action.approach.at;
        let lift = b.kind == crate::ways::GateKind::Lift;
        graph
            .open_holes(&at, LIFT_LEVER_M)
            .next()
            .filter(|_| lift)?;
        let walk = graph.find(here.at, here.have_height, [at[0], at[1]], Some(at[2]));
        return walk.ok().filter(|p| {
            p.points.last().is_some_and(|q| {
                (q[0] - at[0]).hypot(q[1] - at[1]) <= LIFT_LEVER_M && (q[2] - at[2]).abs() <= 2.
            })
        });
    };
    let [x, y, h] = control;
    // Many a lift's lever stands on ground the walk data leaves out (stage
    // 67). On its floor and this near the player sees it.
    let near = if b.kind == crate::ways::GateKind::Lift {
        LIFT_LEVER_M
    } else {
        3.
    };
    let path = graph
        .find(here.at, here.have_height, [x, y], Some(h))
        .ok()
        .filter(|p| {
            p.points.last().is_some_and(|q| {
                (q[0] - x).hypot(q[1] - y) <= near
                    && (q[2] - h).abs() <= 2.
                    // The best ground by the lever can lie on the platform.
                    && (!p.ends_short
                        || b.kind == crate::ways::GateKind::Lift
                            && graph.beside_shaft(q, &control, near))
            })
        });
    if path.is_some() {
        b.at = control;
        if b.kind == crate::ways::GateKind::Flood {
            b.says = "Pull the lever to drain the Church District".into();
        }
    } else {
        b.says = match b.kind {
            crate::ways::GateKind::Flood => {
                "The Church District is flooded. No verified walk to the drain lever from here."
            }
            crate::ways::GateKind::Lever => {
                "The gate is closed. No verified walk to its lever from here."
            }
            // On a strip that only the platform joins to the rest.
            crate::ways::GateKind::Lift
                if here.have_height
                    && (here.at[0] - x).hypot(here.at[1] - y) <= near
                    && (here.at[2] - h).abs() <= 2.
                    && graph.beside_shaft(&here.at, &control, near) =>
            {
                b.at = control;
                return None;
            }
            _ => {
                b.says = b.action.as_ref()?.lift_away(h);
                return None;
            }
        }
        .into();
    }
    path
}

/// Ends the route at the first hidden wall that still stands on it
/// (stage 67): the search goes through it, so no place is lost and no
/// way round is taken, and `blocked` says to hit it. With its flag on the
/// wall is an open way and the next search leads on. Call it last, with
/// the graph of the player's map.
pub fn stop_at_wall(
    info: &mut PathInfo,
    graph: &Graph,
    here: &Here,
    state: &crate::ways::WorldState,
) {
    if !info.found || info.map != here.map {
        return;
    }
    // A waypoint right behind the wall: its own last step goes through.
    let goal = (info.parts.len() < 2
        && info.blocked.is_none()
        && info.entrance.is_none()
        && !info.ends_short
        && info.target.map == here.map)
        .then(|| Some([info.target.x, info.target.y, info.target.h?]))
        .flatten()
        .filter(|g| {
            info.points
                .last()
                .is_some_and(|p| (p[0] - g[0]).hypot(p[1] - g[1]) <= 12.)
        });
    let from = here.have_height.then_some(here.at);
    let Some((kept, stop, blocked)) = graph.standing_wall(from, &info.points, goal, state) else {
        return;
    };
    info.points.truncate(kept);
    if info.points.is_empty() {
        info.points.push(here.at);
    }
    if info.points.last() != Some(&stop) {
        info.points.push(stop);
    }
    let points = &info.points;
    info.notes.retain(|n| points.contains(&n.at));
    info.corner = info.corner.filter(|c| c.at < kept);
    info.out = info.out.filter(|&o| o < kept);
    info.length_m = crate::paths::length(points);
    info.parts.clear();
    info.via.clear();
    info.ends_off_m = None;
    info.ends_short = false;
    info.no_way_in = false;
    info.entrance = None;
    info.shorter_closed = None;
    info.blocked = Some(blocked);
}

/// Says why a path's connection is closed in the player's world (stage
/// 57b: a Grand Lift without its medallion, a lift under water), as
/// [`explain_closed`] does for the ways of one graph: when the path was
/// not found (or ends off its floor) and the graphs joined at every
/// connection (`all`) reach the waypoint through a closed one, the path
/// leads to that connection and `blocked` says what opens it; when the
/// path was found but such a way is much shorter, `shorter_closed` says
/// so. `links`: the connections `all` was made of.
pub fn explain_closed_link(
    info: &mut PathInfo,
    all: &World,
    links: &[Link],
    here: &Here,
    state: &crate::ways::WorldState,
) {
    // A way led to a lift that is not active yet: look for another one.
    let inactive = info.blocked.as_ref().is_some_and(|b| b.inactive);
    // Or to a gate: a lift to call or to wait for is less, and with its
    // platform there the way would have led over it. Or to the far stop of
    // a lift that can be called here.
    let gate = (info.blocked.as_ref()).and_then(|b| b.leads_to.filter(|_| !b.inactive));
    if !state.known
        || info
            .notes
            .last()
            .is_some_and(|n| n.kind == NoteKind::Descent)
        || (info.blocked.is_some() && !inactive && gate.is_none())
        || info.corner.is_some()
    {
        return;
    }
    let failed = info.blocked.is_some()
        || !info.found
        || info.ends_short
        || info.ends_off_m.is_some()
        || info.entrance.is_some();
    let approach = match ride_called(info, all, links, here, state) {
        Ok(ride) => Some(ride),
        Err(shut) if !failed => {
            info.shorter_closed = info.shorter_closed.take().or(shut);
            return;
        }
        Err(_) if gate.is_some() || info.shorter_closed.is_some() => return,
        Err(_) => all.approach(here, &info.target, state),
    };
    if let Some((mut r, mut b)) = approach
        && !(inactive && b.inactive)
    {
        // A lever can be on the far side of one or more open links.
        // Walk to it from the last verified arrival, on its own map.
        let start = r.via.last().map_or(*here, |v| Here {
            map: v.to.map,
            at: v.to.at,
            have_height: true,
        });
        if let Some(graph) = all.graph_at(start.map)
            && let Some(walk) = control_walk(graph, &start, &mut b, state)
        {
            let last = r.parts.last_mut().unwrap();
            last.points = walk.points;
            last.length_m = walk.length_m;
            last.notes = walk.notes;
            last.ends_short = false;
        }
        if let Some(last) = r.parts.last_mut() {
            stop_before_shaft(&mut b, start.at, &mut last.points, &mut last.notes);
            last.length_m = crate::paths::length(&last.points);
        }
        info.length_m = r.parts.iter().map(|p| p.length_m).sum();
        let first = &r.parts[0];
        info.points = first.points.clone();
        info.notes = first.notes.clone();
        info.ends_short = first.ends_short;
        info.no_way_in = one_way_from_behind(&b);
        if r.via.is_empty() {
            info.parts.clear();
            info.via.clear();
        } else {
            (info.parts, info.via) = parts_of(r);
        }
        info.found = true;
        info.reason = None;
        info.ends_off_m = None;
        info.entrance = None;
        info.out = None;
        info.shorter_closed = None;
        info.blocked = Some(b);
    }
}

/// The way that is open once working lifts are called or waited for, up to
/// the first of them: what the search itself would take with the platforms
/// there. It has to lead as near as the way known so far (`info`), and to
/// save much of it when that one is open. Err: none, or what shuts a much
/// shorter one.
#[allow(clippy::result_large_err)]
fn ride_called(
    info: &PathInfo,
    all: &World,
    links: &[Link],
    here: &Here,
    state: &crate::ways::WorldState,
) -> Result<(Route, crate::ways::Blocked), Option<crate::ways::Blocked>> {
    let to = [info.target.x, info.target.y];
    let h = info.target.h;
    let mut r = all
        .find(here.map, here.at, here.have_height, info.target.map, to, h)
        .map_err(|_| None)?;
    let last = r.parts.last().ok_or(None)?;
    let end = last.points.last().ok_or(None)?;
    let open = info.found && info.blocked.is_none() && info.entrance.is_none();
    let open = open && info.ends_off_m.is_none();
    let known = match &info.blocked {
        Some(b) => b.leads_to.as_ref(),
        None if open && info.ends_short => {
            (info.parts.last()).map_or(info.points.last(), |p| p.points.last())
        }
        None => None,
    };
    let off = |p: &Point| flat2([p[0], p[1]], to);
    // Never the hill over a small dungeon for the dungeon.
    let inside = info.entrance.is_some() || !info.found && info.target.dungeon.is_some();
    if r.no_way_in
        || known.is_some_and(|p| off(end) > off(p) + 1.)
        || h.is_some_and(|h| (end[2] - h).abs() > OFF_FLOOR_M) && !(open && !info.ends_short)
        || inside && last.ends_short
    {
        return Err(None);
    }
    let mut stops = (r.via.iter().enumerate())
        .filter_map(|(i, v)| Some((i, links.get(v.link)?.stop(v.back, state)?)));
    let (i, mut b) = stops.next().ok_or(None)?;
    // Calling a working lift (or waiting while it moves) is part of taking
    // it. Do not send the player around the entire keep.
    let works = |b: &crate::ways::Blocked| {
        state.live() && !b.inactive && b.kind == crate::ways::GateKind::Lift
    };
    let shut = if works(&b) {
        stops.map(|(_, b)| b).find(|b| !works(b))
    } else {
        Some(b.clone())
    };
    let saves_m = info.length_m - r.length_m;
    let much = r.length_m <= info.length_m * SHORTER_PART && saves_m >= SHORTER_BY_M;
    if shut.is_some() || open && !much && saves_m < CALL_SAVES_M {
        return Err(shut.filter(|_| much));
    }
    if let Some(action) = b.action.as_mut() {
        action.regions = all.link_regions(r.via[i].link, r.via[i].back);
    }
    r.parts.truncate(i + 1);
    r.via.truncate(i);
    Ok((r, b))
}

/// A gate this near a small dungeon's mark (metres, and metres of height)
/// is its entrance.
const ENTRANCE_M: f32 = 25.;
const ENTRANCE_HEIGHT_M: f32 = 12.;

/// Says where the path leads while its end is far, and what stance the
/// next action takes ([`crate::ways::Blocked::text`], [`PathVia::stance`]).
/// Call it last, with the graph of the player's map.
pub fn say_where(
    info: &mut PathInfo,
    graph: Option<&Graph>,
    here: &Here,
    state: &crate::ways::WorldState,
) {
    use crate::ways::actions::{DISMOUNT, MOUNT};
    let mounted = state.mounted.filter(|_| state.live());
    if let Some(first) = info.via.first_mut() {
        // The connection comes first. What stands closed behind it is
        // told without a stance: the next step decides that.
        first.stance = match (first.kind, mounted) {
            ("spring" | "ride", Some(false)) => Some(MOUNT),
            ("spring" | "ride" | "descent", _) => None,
            (_, Some(true)) => Some(DISMOUNT),
            _ => None,
        };
        return;
    }
    let Some(b) = &mut info.blocked else { return };
    if b.kind == GateKind::Wall || b.descent.is_some() || foes::leads(b) {
        return;
    }
    let action = b.action.as_deref();
    let stance = action.and_then(|a| a.stance(state));
    let inside = graph.and_then(|g| g.dungeon_of_start(&here.at, here.have_height));
    let entrance = graph.and_then(|g| {
        g.dungeons().iter().find(|d| {
            inside.is_none_or(|i| i.id != d.id)
                && d.entrance.is_some_and(|e| {
                    flat2([e[0], e[1]], [b.at[0], b.at[1]]) <= ENTRANCE_M
                        && (e[2] - b.at[2]).abs() <= ENTRANCE_HEIGHT_M
                })
        })
    });
    let control = action.and_then(|a| a.control) == Some(b.at);
    let place = match b.kind {
        GateKind::Lever | GateKind::Flood if control => "the lever",
        GateKind::Lift if control && action.is_some_and(|a| a.calls()) => "the lift's lever",
        _ if action.is_some_and(|a| !a.place.is_empty()) => &action.unwrap().place,
        GateKind::OneWay | GateKind::Door | GateKind::Key => "the door",
        GateKind::Lever => "the gate",
        GateKind::Flood => "the water",
        GateKind::Lift => "the lift",
        GateKind::Ladder => "the ladder",
        GateKind::Seal => "the imp statue",
        GateKind::Boss => "the boss fog",
        _ => "the closed way",
    };
    let of = entrance
        .and_then(|d| d.name.as_deref())
        .map_or_else(String::new, |n| format!(" of {n}"));
    // One mounts for a spiritspring anyway.
    let ride = mounted == Some(true) || stance == Some(MOUNT);
    let verb = if ride { "Ride" } else { "Go" };
    b.go = Some(format!("{verb} to {place}{of}."));
    b.go_only = action.is_some_and(|a| !a.informs());
    b.stance = stance.map(Into::into);
    // Who walks up to a dungeon from outside has no wrong side to be on.
    if b.kind == GateKind::OneWay && entrance.is_some() && b.go_only {
        b.says = "Open the door".into();
    }
}

/// `/api/path`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PathView {
    pub status: PathsStatus,
    /// Zero in the offline preview. Odd while the live game has no
    /// complete snapshot, even when paths may be queried.
    pub world_epoch: u64,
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
    pub(crate) walls: crate::walls::Book,
    dir: Option<PathBuf>,
    loaded: BTreeMap<MapName, Arc<Graph>>,
    /// Maps whose graph could not be read (reason), so it is not tried
    /// again every time.
    broken: BTreeMap<MapName, String>,
    /// Why the connections could not be read, until it is logged.
    links_unread: Option<String>,
    /// Maps whose calculated network was refused ([`PathsStatus::older`]).
    refused: std::collections::BTreeSet<MapName>,
    /// Counts up when the graphs change (a new build).
    pub generation: u64,
    /// The connections between the maps (from the build's manifest).
    links: Vec<Link>,
    /// The spiritsprings of the build (`springs.json`, as it is).
    springs: Option<Arc<Vec<u8>>>,
    /// The overworld and the underground joined at them, made on first
    /// use; `Some(None)`: there is nothing to join.
    world: Option<Option<Arc<World>>>,
    /// The same joined at every connection, closed ones too (stage 57b),
    /// made on first use while one is closed.
    world_all: Option<Option<Arc<World>>>,
    /// The graphs as read (every way open), by map, when the world state
    /// makes `loaded` differ (stage 57).
    raw: BTreeMap<MapName, Arc<Graph>>,
    /// The player's world as the gates read it; unknown until the current snapshot arrives.
    state: crate::ways::WorldState,
    /// The live fixes' file as last seen: its time and length.
    #[cfg(feature = "live-fixes")]
    live_seen: Option<(std::time::SystemTime, u64)>,
}

/// A new world state on its way into the graphs ([`Graphs::change_to`]).
pub struct StateChange {
    state: crate::ways::WorldState,
    /// The graphs it was made from: their generation and how many are read.
    generation: u64,
    read: usize,
    /// The maps with a way that opens or closes, as read.
    maps: Vec<(MapName, Arc<Graph>)>,
    /// The same as the state leaves them.
    built: Vec<(MapName, Arc<Graph>)>,
    changed: bool,
}

impl StateChange {
    /// Works out the maps' open ways: the slow step.
    pub fn build(&mut self) {
        for (map, raw) in self.maps.drain(..) {
            let g = raw.with_state(&self.state).map(Arc::new);
            self.built.push((map, g.unwrap_or(raw)));
        }
    }
}

impl Graphs {
    /// The graphs' folder, once built.
    pub fn dir(&self) -> Option<&std::path::Path> {
        self.dir.as_deref()
    }

    pub(crate) fn apply_walls(&mut self, map: MapName) {
        self.world = None;
        self.world_all = None;
        self.generation += 1;
        if let Some(raw) = self.raw.get_mut(&map) {
            self.loaded.remove(&map);
            Arc::make_mut(raw).set_walls(self.walls.links(map));
            self.loaded.insert(
                map,
                raw.with_state(&self.state)
                    .map_or_else(|| raw.clone(), Arc::new),
            );
        }
    }

    /// The live fixes' file, beside the paths folder.
    #[cfg(feature = "live-fixes")]
    fn live_file(&self) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.parent()?.join(crate::paths::live::FILE))
    }

    #[cfg(feature = "live-fixes")]
    fn live_text(&mut self) -> Option<String> {
        let path = self.live_file()?;
        self.live_seen = Self::stamp(&path);
        std::fs::read_to_string(path).ok()
    }

    #[cfg(feature = "live-fixes")]
    fn stamp(path: &std::path::Path) -> Option<(std::time::SystemTime, u64)> {
        let m = std::fs::metadata(path).ok()?;
        Some((m.modified().ok()?, m.len()))
    }

    /// Whether the live fixes' file changed since the graphs read it.
    #[cfg(feature = "live-fixes")]
    pub fn live_changed(&self) -> Option<PathBuf> {
        let path = self.live_file()?;
        (!self.loaded.is_empty() && Self::stamp(&path) != self.live_seen)
            .then(|| self.dir.clone())
            .flatten()
    }

    pub fn set_dir(&mut self, dir: Option<PathBuf>) {
        self.links_unread = None;
        self.links = Vec::new();
        // Without the file there are none, as in an old build.
        if let Some(file) = dir
            .as_ref()
            .map(|d| d.join(LINKS_FILE))
            .filter(|f| f.exists())
        {
            let read = patiently(|| std::fs::read(&file)).map_err(|e| e.to_string());
            match read.and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())) {
                Ok(links) => self.links = links,
                Err(e) => self.links_unread = Some(e),
            }
        }
        crate::ways::actions::deduplicate(&mut self.links);
        (self.links.iter_mut()).for_each(crate::paths::asks::whistle);
        // The spiritsprings as the build wrote them, for the page's map
        // (only a list that reads).
        self.springs = dir
            .as_ref()
            .and_then(|d| std::fs::read(d.join(crate::paths::SPRINGS_FILE)).ok())
            .filter(|b| serde_json::from_slice::<Vec<crate::paths::Spring>>(b).is_ok())
            .map(Arc::new);
        self.walls = crate::walls::Book::load(dir.as_deref());
        self.dir = dir;
        self.loaded.clear();
        self.raw.clear();
        self.broken.clear();
        self.refused.clear();
        self.world = None;
        self.world_all = None;
        self.generation += 1;
    }

    /// The maps read so far that have to do without their calculated
    /// network.
    pub fn refused(&self) -> Vec<MapName> {
        self.refused.iter().copied().collect()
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
        // The connections open in the player's world (stage 57b).
        let links = self.open_links();
        let world = (!graphs.is_empty() && !self.links.is_empty()).then(|| {
            let t = Instant::now();
            let w = World::new(graphs, &links);
            log(&format!(
                "paths: {} of {} connections between the maps placed ({:.1} ms)",
                w.placed(),
                self.links.len(),
                t.elapsed().as_secs_f32() * 1000.0
            ));
            for reason in &w.unplaced_reasons {
                log(reason);
            }
            Arc::new(w)
        });
        self.world = Some(world.clone());
        world
    }

    /// The connections that can be taken in the player's world: those
    /// without a gate, and those whose gate lets them through (stage 57b).
    fn open_links(&self) -> Vec<Link> {
        self.links
            .iter()
            .filter_map(|l| l.allowed_direction(&self.state))
            .collect()
    }

    /// Whether a connection is closed in the player's world.
    pub fn links_closed(&self) -> bool {
        self.links.iter().any(|l| {
            !l.available(false, &self.state) || (l.two_way && !l.available(true, &self.state))
        })
    }

    /// The graphs joined at every connection, closed ones too (stage
    /// 57b), for saying which closed connection a path would take. `None`
    /// when none is closed.
    pub fn world_all(&mut self, log: &dyn Fn(&str)) -> Option<Arc<World>> {
        if !self.links_closed() {
            return None;
        }
        if let Some(w) = &self.world_all {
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
        // All of them, in this order: a hop's number is looked up in
        // `links` later. One shut for good only gets no way through it.
        let w = (!graphs.is_empty()).then(|| {
            let mut w = World::new(graphs, &self.links);
            w.leave_out_shut(&self.state);
            Arc::new(w)
        });
        self.world_all = Some(w.clone());
        w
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
        let mut change = self.change_to(state);
        change.build();
        // Nothing can have come between.
        self.take_change(&mut change).unwrap_or(false)
    }

    /// The first of three steps of [`Self::set_state`]: what the new state
    /// asks for. [`StateChange::build`] then takes the time, and needs no
    /// lock on the graphs; [`Self::take_change`] swaps the result in.
    pub fn change_to(&self, state: crate::ways::WorldState) -> StateChange {
        let old = &self.state;
        let mut change = StateChange {
            generation: self.generation,
            read: self.loaded.len(),
            maps: Vec::new(),
            built: Vec::new(),
            // A connection opened or closed (stage 57b).
            changed: old.known != state.known
                || old.live() != state.live()
                || old.mounted != state.mounted
                || self.links.iter().filter_map(|l| l.gate.as_ref()).any(|g| {
                    g.watched_flags()
                        .any(|f| old.flags.contains(&f) != state.flags.contains(&f))
                        || g.keys().iter().any(|&id| old.count(id) != state.count(id))
                }),
            state,
        };
        let state = &change.state;
        if state == old {
            change.changed = false;
            return change;
        }
        for map in self.loaded.keys() {
            let Some(raw) = self.raw.get(map) else {
                continue;
            };
            let t = raw.gates();
            let flags_differ = t
                .flags()
                .iter()
                .copied()
                .chain(raw.shaft_flags())
                .any(|f| old.flags.contains(&f) != state.flags.contains(&f));
            let items_differ = t.items().iter().any(|i| {
                old.items.contains(i) != state.items.contains(i)
                    || old.inventory.as_ref().and_then(|s| s.get(i))
                        != state.inventory.as_ref().and_then(|s| s.get(i))
            });
            if old.known != state.known
                || old.inventory.is_some() != state.inventory.is_some()
                || (old.mounted != state.mounted
                    && t.gates
                        .iter()
                        .any(|g| g.kind == crate::ways::GateKind::Ladder))
                || flags_differ
                || items_differ
                || raw.beyond_in(old) != raw.beyond_in(state)
            {
                change.maps.push((*map, raw.clone()));
                change.changed = true;
            }
        }
        change
    }

    /// Puts a built change in and returns whether anything changed. `None`:
    /// the graphs are no longer the ones it was made from (a wall, a new
    /// build, a map read since), nothing is done and it has to be made
    /// again. What it replaces goes into the change, to be freed later.
    pub fn take_change(&mut self, change: &mut StateChange) -> Option<bool> {
        if (self.generation, self.loaded.len()) != (change.generation, change.read) {
            return None;
        }
        self.state = change.state.clone();
        for (map, g) in &mut change.built {
            if let Some(old) = self.loaded.get_mut(map) {
                std::mem::swap(old, g);
            }
        }
        if change.changed {
            self.world = None;
            self.world_all = None;
            self.generation += 1;
        }
        Some(change.changed)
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
            for b in g.beyond() {
                flags.extend(b.gate().watched_flags());
                items.extend(b.gate().keys());
            }
        }
        for g in self.links.iter().filter_map(|l| l.gate.as_ref()) {
            flags.extend(g.watched_flags());
            items.extend(g.keys());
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
        if let Some(e) = self.links_unread.take() {
            log(&format!("paths: the connections are unreadable: {e}"));
        }
        if self.broken.contains_key(&map) {
            return None;
        }
        let path = self.dir.as_ref()?.join(format!("{}.bin", map.as_str()));
        let t = Instant::now();
        let read = patiently(|| std::fs::read(&path))
            .map_err(|e| e.to_string())
            .and_then(|b| Ok((Graph::from_bytes(&b)?, b)));
        match read {
            Ok((mut g, bytes)) => {
                g.set_dungeons(inside_dungeons(self.dir.as_deref(), map));
                g.set_fall_ways(&read_fall_ways(self.dir.as_deref(), map));
                g.set_climbs(&read_climbs(self.dir.as_deref(), map));
                g.set_leaps(&read_leaps(self.dir.as_deref(), map));
                g.bind_link_drops(&self.links);
                match bind_drops(&mut g, self.dir.as_deref()?, &bytes) {
                    Some(Ok(said)) => log(&said),
                    Some(Err(said)) => {
                        log(&said);
                        self.refused.insert(map);
                    }
                    None => {}
                }
                g.lift_boardings(&mut self.links);
                g.step_offs(&mut self.links);
                if g.stock_doors() {
                    crate::paths::doors::before_the_button(&mut self.links);
                    crate::paths::asks::read(&mut self.links);
                }
                #[cfg(feature = "live-fixes")]
                if let Some(text) = self.live_text() {
                    match crate::paths::live::parse(&text, map) {
                        Ok(fixes) => g
                            .apply_with_links(&fixes, &mut self.links)
                            .iter()
                            .for_each(|l| log(l)),
                        Err(e) => log(&format!("live fixes: unreadable ({e}), none applied")),
                    }
                }
                if !g.surveyed() {
                    log(&format!(
                        "paths: {} graph is not the surveyed one: its measured steps are off \
                         (expected with a mod that changes the map)",
                        map.as_str()
                    ));
                }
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
                g.set_shafts(&self.links);
                // After the shafts: those go by the platforms' own middle.
                g.rides(&mut self.links);
                g.find_beyond();
                g.set_walls(self.walls.links(map));
                g.pack();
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

/// Reads a path file, again for up to two seconds when it is there but
/// cannot be read: a backup program holds a file for a moment, and one that
/// fails here costs all routes until the next start.
fn patiently(mut read: impl FnMut() -> std::io::Result<Vec<u8>>) -> std::io::Result<Vec<u8>> {
    for _ in 0..10 {
        match read() {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            done => return done,
        }
    }
    read()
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

/// The links the player can hardly take (beside the graphs): per map, a
/// list of `[from, to, cost in metres]` ([`Graph::set_leaps`]). Absent before plan 33.
pub const LEAPS_FILE: &str = "leaps.json";

/// A map's links of [`LEAPS_FILE`] (none without the file).
pub fn read_leaps(dir: Option<&std::path::Path>, map: MapName) -> Vec<(u32, u32, f32)> {
    let read = || {
        let bytes = std::fs::read(dir?.join(LEAPS_FILE)).ok()?;
        let mut v: BTreeMap<String, Vec<(u32, u32, f32)>> = serde_json::from_slice(&bytes).ok()?;
        v.remove(map.as_str())
    };
    read().unwrap_or_default()
}

/// Preserve both measured drops and hand-authored actions. The old
/// sidecar has no description or landing, and may be absent before v22.
pub fn read_fall_ways(dir: Option<&std::path::Path>, map: MapName) -> Vec<crate::fall::FallWay> {
    let read = || {
        let bytes = std::fs::read(dir?.join(FALLS_FILE)).ok()?;
        let mut v: BTreeMap<String, Vec<crate::fall::FallWay>> =
            serde_json::from_slice(&bytes).ok()?;
        v.remove(map.as_str())
    };
    read().unwrap_or_default()
}

/// Historical diagnostic API for drops that incur a health cost.
pub fn read_falls(dir: Option<&std::path::Path>, map: MapName) -> Vec<(u32, u32, f32)> {
    read_fall_ways(dir, map)
        .iter()
        .filter(|f| !f.cut && f.kind != "staged")
        .map(|f| (f.from, f.to, f.depth_m))
        .collect()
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

/// Hold old or missing collision evidence closed. The graph itself
/// remains readable for walks and other kinds of action. The answer is for
/// the log: what became of the calculated network, if there is one; an
/// error when it is not used.
pub fn bind_drops(
    graph: &mut Graph,
    dir: &std::path::Path,
    bytes: &[u8],
) -> Option<Result<String, String>> {
    let cache =
        std::fs::read(dir.join(format!("{}.drops.bin", graph.map.as_str()))).unwrap_or_default();
    graph.bind_drops(bytes, &cache);
    // Fixes walked in the game; a fix whose nodes are gone is left out.
    graph.apply_live_fixes(&crate::paths::live::hand(graph.map));
    graph.add_rings();
    graph.add_halls();
    graph.add_floors();
    // Last: where it is there, nothing of the old network stays.
    let map = graph.map.as_str();
    let said = graph.exact_routes().map(|said| match said {
        Ok(new) => Ok(format!("paths: {map}: calculated network in, {new:?}")),
        Err(why) => Err(format!(
            "paths: {map}: the calculated network is NOT used, {why}; the old network stays"
        )),
    });
    // After every check of a fall: where a mod changed an object, none holds.
    let altered = crate::paths::altered::Altered::read(dir, graph.map);
    if altered.is_empty() {
        return said;
    }
    let doubted = format!(
        "paths: {map}: a mod changes objects, {} falls beside them no longer count as checked",
        graph.doubt_altered(&altered)
    );
    Some(match said {
        Some(Ok(said)) => Ok(format!("{said}\n{doubted}")),
        Some(Err(said)) => Err(format!("{said}\n{doubted}")),
        None => Ok(doubted),
    })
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

/// Project onto a walking segment, using the floor as well as the map
/// when available. Return its start index, projection and weighted error.
pub fn cursor(points: &[Point], here: Point, height: bool) -> Option<(usize, Point, f32)> {
    points
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let b = points.get(i + 1).unwrap_or(a);
            let (x, y) = (b[0] - a[0], b[1] - a[1]);
            let t = (((here[0] - a[0]) * x + (here[1] - a[1]) * y) / (x * x + y * y).max(1e-6))
                .clamp(0., 1.);
            let q = [a[0] + t * x, a[1] + t * y, a[2] + t * (b[2] - a[2])];
            let d = (q[0] - here[0]).hypot(q[1] - here[1])
                + if height {
                    3. * (q[2] - here[2]).abs()
                } else {
                    0.
                };
            (i, q, d)
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
}

/// The metres left to walk along `points` from where `here` is on them;
/// none for a player away from them ([`crate::guide::WALK_OFF_M`]).
pub fn rest_of(points: &[Point], here: Point, height: bool) -> Option<f32> {
    let (i, q, off) = cursor(points, here, height)?;
    (off <= crate::guide::WALK_OFF_M).then(|| {
        std::iter::once(q)
            .chain(points[i + 1..].iter().copied())
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| flat2([w[0][0], w[0][1]], [w[1][0], w[1][1]]))
            .sum()
    })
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
    /// The path kept although a search found nothing ([`Self::keep_line`]).
    kept_line: Option<u64>,
    /// The player's height at the last search, when known.
    searched_h: Option<f32>,
    /// Where the player was a moment ago, and when they last were in the air
    /// ([`AIR_MPS`]).
    seen: Option<(f64, Point)>,
    in_air: Option<f64>,
    /// When the last look for a stop beside the player was.
    pub nearby_checked: Option<f64>,
    /// The stop beside the player taken first, until it is left.
    pub nearby: crate::nearby::Hold,
    /// The enemy-drop stop walked to, and whether the player is there.
    pub looking: crate::dropstops::Looking,
    /// The enemies the player has been to that open a door.
    pub met: foes::Met,
    /// The load the player was in at the last step
    /// ([`crate::server::Hub::begin_load`]).
    pub load: Option<u64>,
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
            let p = [
                a[0] + t * (b[0] - a[0]),
                a[1] + t * (b[1] - a[1]),
                a[2] + t * (b[2] - a[2]),
            ];
            if cursor(old, p, true).is_none_or(|(_, _, off)| off > SAME_WAY_M) {
                return false;
            }
            checked += 1;
        }
        along += l;
    }
    checked > 0
}

impl Follower {
    /// Reuse only the path the server actually published, including any
    /// truncation at a wall or other closed way, across a graph refilter.
    pub(crate) fn resume(&mut self, path: Option<PathInfo>, generation: u64) {
        if let Some(path) = path {
            self.last = Some((path, generation));
        } else {
            self.clear();
        }
    }

    /// Notes that path `seq` stays; true the first time.
    pub(crate) fn keep_line(&mut self, seq: u64) -> bool {
        self.kept_line.replace(seq) != Some(seq)
    }

    #[cfg(test)]
    pub(crate) fn kept_a_line(&self) -> bool {
        self.kept_line.is_some()
    }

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
        self.step_with_line(here, target, generation, now, || None)
    }

    /// The drawing is only a second way to stay on the path. Ask for
    /// it lazily, when the plan alone would start counting a departure.
    pub(crate) fn step_with_line(
        &mut self,
        here: Option<Here>,
        target: Option<&Target>,
        generation: u64,
        now: f64,
        drawing: impl FnOnce() -> Option<Vec<Point>>,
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
        let in_air = self.in_air(&here, now);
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
        // The nearest ground may be another floor's: the way shown stays
        // until the player stands.
        if last.found && in_air {
            self.leaving = None;
            return Step::Keep;
        }
        let left = if !last.found {
            // No path (a straight line, or none to another map): try
            // again once the player moved on, or up or down.
            moved > RETRY_MOVED_M
                || (here.have_height
                    && self
                        .searched_h
                        .is_some_and(|h| (here.at[2] - h).abs() >= RETRY_CLIMBED_M))
        } else {
            let mut off =
                cursor(&last.points, here.at, here.have_height).map_or(f32::INFINITY, |c| c.2);
            if off > LEAVING_M
                && let Some(line) = drawing()
                && let Some((_, _, drawn)) = cursor(&line, here.at, here.have_height)
            {
                off = off.min(drawn);
            }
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

    /// Whether the player falls, or is lifted, at this moment.
    fn in_air(&mut self, here: &Here, now: f64) -> bool {
        if !here.have_height {
            (self.seen, self.in_air) = (None, None);
            return false;
        }
        let lately = |t: Option<f64>| t.is_some_and(|t| (0.0..LANDED_S).contains(&(now - t)));
        let least = if lately(self.in_air) {
            HOVER_MPS
        } else {
            AIR_MPS
        };
        match self.seen {
            Some((t, _)) if (0.0..AIR_READ_S).contains(&(now - t)) => {}
            Some((t, p)) if now > t => {
                let up = (here.at[2] - p[2]).abs();
                let aside = (here.at[0] - p[0]).hypot(here.at[1] - p[1]);
                let apart = now - t;
                if apart <= AIR_GAP_S && up > aside && up >= least * apart as f32 {
                    self.in_air = Some(now);
                }
                self.seen = Some((now, here.at));
            }
            _ => self.seen = Some((now, here.at)),
        }
        lately(self.in_air)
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
        self.searched_h = here.have_height.then_some(here.at[2]);
        let from2 = [here.at[0], here.at[1]];
        let straight_m = flat2([target.x, target.y], from2);
        let started = Instant::now();
        let same_map = target.map == here.map;
        // A place without ground of its own: the way to its gate.
        let beyond = beyond_of(&here, &target, graph, world);
        let place = target;
        let target = at_gate(&place, beyond);
        let to = [target.x, target.y];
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
                vec![here.at, [place.x, place.y, here.at[2]]],
                None,
            )
        };
        // Where a path from inside a small dungeon reaches the land, and
        // what the guide names on it.
        let mut out = None;
        let mut notes = Vec::new();
        let mut ends_short = false;
        let mut no_way_in = false;
        let mut walk_nodes: Arc<[u32]> = Arc::default();
        let mut stopped_inside = false;
        let mut risk_m = 0f32;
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
                    Ok(f) => match world
                        .and_then(|w| w.shortcut_for(&f, here.have_height, to, target.h))
                    {
                        Some(r) => (true, None, r.parts[0].points.clone(), Some(r)),
                        None => {
                            // The route already entered the right dungeon.
                            // Falling back to its entrance would discard the
                            // warning and the safe approach to the stop.
                            stopped_inside = (f.no_way_in
                                || f.notes.last().is_some_and(|n| n.kind == NoteKind::Descent))
                                && dungeon_of_target(g, target.dungeon.as_deref(), to, target.h)
                                    .is_some_and(|d| {
                                        f.nodes().last().is_some_and(|&n| g.stands_in(d, n))
                                    });
                            walk_nodes = Arc::from(f.nodes());
                            out = f.out;
                            risk_m = f.cost_m - f.length_m;
                            notes = f.notes;
                            ends_short = f.ends_short;
                            no_way_in = f.no_way_in;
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
                                walk_nodes = Arc::from(f.nodes());
                                out = f.out;
                                notes = f.notes;
                                // A heightless retry is an approach only.
                                ends_short = true;
                                no_way_in = true;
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
            Some(g) if same_map && route.is_none() && !stopped_inside => match to_entrance(
                g,
                here.at,
                here.have_height,
                target.dungeon.as_deref(),
                to,
                target.h,
                found.then_some(points.as_slice()),
            ) {
                Some((f, e)) => {
                    walk_nodes = Arc::from(f.nodes());
                    out = f.out;
                    risk_m = f.cost_m - f.length_m;
                    notes = f.notes;
                    ends_short = f.ends_short;
                    no_way_in = false;
                    entrance = Some(e);
                    (true, None, f.points)
                }
                // Better no way than one that ends on the hill over it.
                None if found
                    && over_dungeon(g, target.dungeon.as_deref(), to, target.h, points.last()) =>
                {
                    out = None;
                    notes.clear();
                    ends_short = false;
                    no_way_in = false;
                    let (found, reason, points, _) = straight(NoPath::Unreachable.as_str());
                    (found, reason, points)
                }
                None => (found, reason, points),
            },
            _ => (found, reason, points),
        };
        if let Some(r) = &route {
            walk_nodes = Arc::from(r.parts[0].nodes.as_slice());
            risk_m = r.cost_m - r.length_m;
        }
        let length_m = match (&route, found) {
            (Some(r), _) => r.length_m,
            (None, true) => crate::paths::length(&points),
            (None, false) => straight_m,
        };
        no_way_in |= route
            .as_ref()
            .is_some_and(|r| r.no_way_in && r.via.is_empty());
        let (mut parts, mut via) = route.map(parts_of).unwrap_or_default();
        if let Some(first) = parts.first() {
            notes = first.notes.clone();
            ends_short = first.ends_short;
        }
        // Where it ends against the waypoint's height (a path through
        // connections ends on the waypoint's floor by its search, one to
        // a dungeon's entrance at the entrance).
        let end = parts.last().map_or(points.last(), |p| p.points.last());
        let descent = parts
            .last()
            .map_or(&notes, |p| &p.notes)
            .last()
            .is_some_and(|n| n.kind == NoteKind::Descent);
        let ends_off_m = match (target.h, end) {
            (Some(h), Some(end)) if found && entrance.is_none() && !descent => {
                off_floor(graph, &target, h, end)
            }
            _ => None,
        };
        // At the gate: through it, or what it asks for.
        let there = found
            && !no_way_in
            && ends_off_m.is_none()
            && !parts.last().map_or(ends_short, |p| p.ends_short);
        let mut blocked = None;
        if let Some(b) = beyond.filter(|_| there) {
            if b.open {
                if parts.is_empty() {
                    parts.push(PathPart {
                        map: here.map,
                        points: points.clone(),
                        length_m,
                        notes: notes.clone(),
                        ends_short,
                    });
                }
                via.push(through(&b.link));
            } else {
                blocked = b.shut.clone();
            }
        }
        let target = place;
        self.searches += 1;
        // The old way again (the player left it and the search leads
        // straight back onto it): the old path stays as it is.
        if let Some((old, gen_then)) = &self.last
            && found
            && old.found
            && via == old.via.iter().map(PathVia::plain).collect::<Vec<_>>()
            && notes == old.notes
            && ends_short == old.ends_short
            && no_way_in == old.no_way_in
            && ends_off_m == old.ends_off_m
            && old.blocked.is_none()
            && entrance == old.entrance
            && old.target == target
            && old.map == here.map
            && *gen_then == generation
            && let Some((_, _, off)) = cursor(&old.points, here.at, here.have_height)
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
            walk_nodes,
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
            no_way_in,
            entrance,
            out,
            length_m,
            risk_m: risk_m.max(0.),
            straight_m,
            millis: started.elapsed().as_secs_f32() * 1000.0,
            seq: self.seq,
            corner: None,
            notes,
            blocked,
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
    /// So too where a lift, a spring or a portal of `world` saves the walk,
    /// and where the leg stops short: only the search says what is shut.
    pub fn turn(
        &mut self,
        here: Here,
        target: &Target,
        reached: Option<Reached>,
        graph: Option<&Graph>,
        world: Option<&World>,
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
            // What to do at the gate of a place without ground: the search.
            || graph.beyond_at([target.x, target.y], target.h).is_some()
        {
            return None;
        }
        let started = Instant::now();
        // On from the point the old way ends at. A search from the waypoint
        // itself may set out from another one beside it.
        let (from, to) = (*old.points.last()?, [target.x, target.y]);
        let leg = graph.find(from, true, to, target.h).ok()?;
        if leg.ends_short
            || leg.no_way_in
            || world
                .and_then(|w| w.shortcut_for(&leg, true, to, target.h))
                .is_some()
        {
            return None;
        }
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
            (Some(h), Some(end)) => off_floor(Some(graph), target, h, end),
            _ => None,
        };
        self.seq += 1;
        self.searches += 1;
        self.leaving = None;
        self.searched = None;
        let info = PathInfo {
            walk_nodes: old
                .walk_nodes
                .iter()
                .chain(leg.nodes())
                .copied()
                .collect::<Vec<_>>()
                .into(),
            target: target.clone(),
            map: here.map,
            from: from2,
            found: true,
            reason: None,
            length_m: crate::paths::length(&points),
            risk_m: (leg.cost_m - leg.length_m).max(0.),
            straight_m: flat2([target.x, target.y], from2),
            points: points.clone(),
            parts: Vec::new(),
            via: Vec::new(),
            ends_off_m,
            ends_short: leg.ends_short,
            no_way_in: false,
            entrance: None,
            out,
            millis: started.elapsed().as_secs_f32() * 1000.0,
            seq: self.seq,
            corner: Some(corner),
            notes: old
                .notes
                .iter()
                .filter(|n| points.contains(&n.at))
                .cloned()
                .chain(leg.notes)
                .collect(),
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
    pub heights: Vec<f32>,
    /// The true marker, separate from the walked geometry.
    pub goal: [f32; 2],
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
    /// The walk stops short of the destination ([`PathInfo::ends_short`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ends_short: bool,
}

/// The player is this near the next waypoint (metres, flat) before the
/// legs after it are searched: what is laid along them in the game
/// starts only a few dozen metres ahead of the player.
pub const ONWARD_NEAR_M: f32 = 500.0;
/// The legs after the waypoint are searched until this many metres of
/// way past it are known (more than the golden line ever shows), and the
/// last is cut there.
pub const ONWARD_SHOWN_M: f32 = 500.0;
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
    /// What comes after the last leg when an action cut it off: the walks
    /// from there on, over as many legs and metres as without it.
    #[serde(skip)]
    pub rest: Vec<Vec<Point>>,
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
            // With one leg the rest was the way to the waypoint itself.
            rest: match self.legs.len() {
                0 | 1 => Vec::new(),
                _ => self.rest.clone(),
            },
            millis: self.millis,
        })
    }
}

/// Searches the legs after `next`'s waypoint on `graph` (its map's):
/// see [`Onward`]. Stops at a leg without a path or one that ends short
/// of its waypoint, at one too long to
/// search, and once [`ONWARD_SHOWN_M`] of way are known. Where the way goes
/// on over a lift, a spring or a portal of `world` ([`plan`]), it ends there.
pub fn onward_legs(
    graph: &Graph,
    world: Option<&World>,
    next: &crate::store::NextWaypoint,
    generation: u64,
) -> Onward {
    onward_legs_to(graph, world, next, generation, ONWARD_SHOWN_M)
}

fn onward_legs_to(
    graph: &Graph,
    world: Option<&World>,
    next: &crate::store::NextWaypoint,
    generation: u64,
    shown_m: f32,
) -> Onward {
    let started = Instant::now();
    let mut out = Onward {
        key: Onward::key_of(next, generation),
        ..Onward::default()
    };
    let mut from = &next.waypoint;
    // Where the leg before ended: the next one goes on from that very point.
    let mut end: Option<Point> = None;
    let mut known = 0.0;
    // Past the first action.
    let mut behind = false;
    for to in next.onward.iter().take(ONWARD_LEGS) {
        let same = to.map == from.map;
        if same && (to.x - from.x).hypot(to.y - from.y) > ONWARD_FAR_M {
            break;
        }
        let high = end.is_some() || from.h.is_some();
        let start = end.unwrap_or([from.x, from.y, from.h.unwrap_or(0.0)]);
        let goal = [to.x, to.y];
        let walk = same
            .then(|| graph.find(start, high, goal, to.h).ok())
            .flatten();
        let over = match &walk {
            Some(f) => world.and_then(|w| w.shortcut_for(f, high, goal, to.h)),
            None => world.and_then(|w| w.find(from.map, start, high, to.map, goal, to.h).ok()),
        };
        // Up to the connection the way takes, else on foot all along.
        let over = over.and_then(|r| r.parts.into_iter().next());
        // The gate of a place without ground is a connection too.
        let gate = (graph.map == to.map).then(|| graph.beyond_at(goal, to.h));
        let ends_there = over.is_some() || gate.flatten().is_some();
        let Some((mut points, notes, short, length_m)) = over
            .map(|p| (p.points, p.notes, p.ends_short, p.length_m))
            .or_else(|| walk.map(|f| (f.points, f.notes, f.ends_short, f.length_m)))
        else {
            break;
        };
        // The action that cuts it off, before anything else is left out.
        let act = (notes.iter().find(|n| !n.kind.words_only()))
            .and_then(|note| points.iter().position(|p| *p == note.at));
        // A leg that ends short of its waypoint ends there: what is laid
        // along it goes no farther.
        let mut ends = short || ends_there;
        if ends {
            out.cut = true;
        }
        end = points.last().copied();
        if known + length_m > shown_m {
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
                if known + s + d > shown_m && d > f32::EPSILON {
                    let t = ((shown_m - known - s) / d).clamp(0.0, 1.0);
                    kept.push([
                        last[0] + (q[0] - last[0]) * t,
                        last[1] + (q[1] - last[1]) * t,
                        last[2] + (q[2] - last[2]) * t,
                    ]);
                    out.cut = true;
                    ends = true;
                    break;
                }
                s += d;
                kept.push(*q);
            }
            points = kept;
        }
        known += length_m;
        if behind {
            out.rest.push(points);
        } else if let Some(i) = act.filter(|i| i + 1 < points.len()) {
            out.rest.push(points.split_off(i + 1));
            out.legs.push(points);
            out.cut = true;
            behind = true;
        } else {
            out.legs.push(points);
        }
        if ends || known > shown_m {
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
    plan_with_runs(graph, world, points, |_, _| {})
}

/// Like [`plan`], reporting the directed graph nodes of each chosen walk
/// before smoothing. Keep separate runs across connections, even if both
/// ends are on the same map. Failed searches emit no run.
pub fn plan_with_runs(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    points: &[PlanPoint<'_>],
    mut visit: impl FnMut(MapName, &[u32]),
) -> Vec<Leg> {
    let mut out = Vec::new();
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        'leg: {
            let from = [a.at[0], a.at[1], a.h.unwrap_or(0.0)];
            // Out of a place without ground: from its gate on.
            let from = match (a.h, b.h) {
                (Some(_), Some(h))
                    if a.map == b.map && together(a.map, &from, &[b.at[0], b.at[1], h]) =>
                {
                    from
                }
                (Some(_), _) => leaves(a.map, from),
                _ => from,
            };
            let across =
                || world.and_then(|w| w.find(a.map, from, a.h.is_some(), b.map, b.at, b.h).ok());
            let append = |out: &mut Vec<Leg>, r: Route, visit: &mut dyn FnMut(MapName, &[u32])| {
                for p in &r.parts {
                    visit(p.map, &p.nodes);
                }
                let (parts, via) = parts_of(r);
                let mut via = via.into_iter();
                for p in parts {
                    out.push(Leg {
                        map: p.map,
                        found: true,
                        reason: None,
                        points: p.points.iter().map(|q| [q[0], q[1]]).collect(),
                        length_m: p.length_m,
                        goal: via
                            .as_slice()
                            .first()
                            .map_or(b.at, |v| [v.from.at[0], v.from.at[1]]),
                        heights: p.points.iter().map(|q| q[2]).collect(),
                        then: via.next(),
                        end_h: p.points.last().map(|q| q[2]),
                        entrance: None,
                        ends_short: p.ends_short,
                    });
                }
            };

            let straight = Leg {
                map: a.map,
                found: false,
                reason: None,
                points: vec![a.at, b.at],
                heights: Vec::new(),
                goal: b.at,
                length_m: ((b.at[0] - a.at[0]).powi(2) + (b.at[1] - a.at[1]).powi(2)).sqrt(),
                then: None,
                end_h: None,
                entrance: None,
                ends_short: false,
            };
            if a.map != b.map {
                if let Some(route) = across() {
                    append(&mut out, route, &mut visit);
                } else {
                    out.push(Leg {
                        reason: Some("other_map"),
                        points: vec![a.at],
                        length_m: 0.,
                        ..straight
                    });
                }
                break 'leg;
            }
            let Some(g) = graph(a.map) else {
                out.push(Leg {
                    reason: Some("no_graph"),
                    ..straight
                });
                break 'leg;
            };
            // A waypoint inside a small dungeon no way reaches from the leg's
            // start: the leg leads to the dungeon's entrance.
            let mut entrance = |found: Option<&[Point]>| {
                to_entrance(&g, from, a.h.is_some(), b.dungeon, b.at, b.h, found).map(|(f, e)| {
                    visit(a.map, f.nodes());
                    Leg {
                        found: true,
                        points: f.points.iter().map(|p| [p[0], p[1]]).collect(),
                        heights: f.points.iter().map(|q| q[2]).collect(),
                        length_m: f.length_m,
                        end_h: f.points.last().map(|p| p[2]),
                        entrance: Some(e.dungeon),
                        goal: [e.at[0], e.at[1]],
                        ends_short: f.ends_short,
                        ..straight.clone()
                    }
                })
            };
            match g.find(from, a.h.is_some(), b.at, b.h) {
                Ok(f) => {
                    if let Some(route) =
                        world.and_then(|w| w.shortcut_for(&f, a.h.is_some(), b.at, b.h))
                    {
                        append(&mut out, route, &mut visit);
                        break 'leg;
                    }
                    out.push(entrance(Some(&f.points)).unwrap_or_else(|| {
                        visit(a.map, f.nodes());
                        Leg {
                            found: true,
                            points: f.points.iter().map(|p| [p[0], p[1]]).collect(),
                            heights: f.points.iter().map(|q| q[2]).collect(),
                            length_m: f.length_m,
                            end_h: f.points.last().map(|p| p[2]),
                            ends_short: f.ends_short,
                            ..straight.clone()
                        }
                    }));
                }
                Err(e) => {
                    if e == NoPath::Unreachable
                        && let Some(route) = across()
                    {
                        append(&mut out, route, &mut visit);
                    } else {
                        out.push(entrance(None).unwrap_or(Leg {
                            reason: Some(e.as_str()),
                            ..straight
                        }));
                    }
                }
            }
        }
        // To a place without ground: the leg ends at its gate.
        if let Some(leg) = out.last_mut().filter(|l| l.found && !l.ends_short)
            && let Some(g) = graph(b.map)
            && let Some(x) = g.beyond_at(b.at, b.h).filter(|x| x.open)
        {
            leg.goal = [x.link.from.at[0], x.link.from.at[1]];
            leg.then = Some(through(&x.link));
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

    /// The key of a gate to a place without ground, picked up: the graph is
    /// made anew, though no gate on it asks for that key.
    #[test]
    fn a_key_for_a_place_without_ground_changes_the_graph() {
        use crate::ways::WorldState;
        let mut b = crate::paths::GraphBuilder::default();
        let (a, c) = (
            b.add_node([1530., 4567.2, 359.]),
            b.add_node([1543.8, 4567.2, 359.]),
        );
        b.add_two_way(a, c);
        let mut g = b.finish(MapName::Overworld);
        g.find_beyond();
        let raw = Arc::new(g);
        let mut graphs = Graphs::default();
        graphs.raw.insert(MapName::Overworld, raw.clone());
        graphs.loaded.insert(MapName::Overworld, raw);
        let open = |g: &Graphs| g.loaded[&MapName::Overworld].beyond()[0].open;
        let mut state = WorldState::observed();
        assert!(graphs.set_state(state.clone()) && !open(&graphs));
        assert!(graphs.watched().1.contains(&8186) && graphs.watched().0.contains(&1034470610));
        state.count_item(8186, 1);
        assert!(graphs.set_state(state.clone()) && open(&graphs));
        // Used up at the gate: open for good, nothing new.
        state.count_item(8186, 0);
        state.flags.insert(1034470610);
        assert!(!graphs.set_state(state) && open(&graphs));
    }

    #[test]
    fn a_state_change_is_taken_only_by_the_graphs_it_was_made_from() {
        use crate::ways::WorldState;
        let mut graphs = Graphs::default();
        let observed = WorldState::observed();
        // A wall or a new build in between: made again, nothing lost.
        let mut change = graphs.change_to(observed.clone());
        change.build();
        graphs.apply_walls(MapName::Overworld);
        assert_eq!(graphs.take_change(&mut change), None);
        assert!(!graphs.state().known);
        let before = graphs.generation;
        let mut change = graphs.change_to(observed.clone());
        change.build();
        assert_eq!(graphs.take_change(&mut change), Some(true));
        assert!(graphs.state().known && graphs.generation == before + 1);
        // The same state again changes nothing.
        assert!(!graphs.set_state(observed));
        assert_eq!(graphs.generation, before + 1);
    }

    /// Where the body stood in the game on the rides of the Raya Lucaria
    /// Crystal Tunnel: on the platform, over 5 m from the stop's point.
    #[test]
    fn a_rider_is_aboard_all_over_the_platform_and_nowhere_else() {
        let (low, high) = ([2344.1, 4451., 207.2], [2335.2, 4457.1, 243.2]);
        for (platform, from, to, [x, y]) in [
            (32021510, low, high, [2340.5, 4453.8]),
            (32021510, high, low, [2339.8, 4454.]),
            (1, low, high, [2340.5, 4453.8]),
        ] {
            let map = MapName::Overworld;
            let here = Here {
                map,
                at: from,
                have_height: true,
            };
            let target = Target {
                map,
                x: to[0],
                y: to[1],
                h: Some(to[2]),
                route: String::new(),
                waypoint: 0,
                name: String::new(),
                dungeon: None,
            };
            let ride = LiftRide {
                from,
                to,
                motion: Motion::Flag(5, Deck::of(map, platform)),
                exit: Follower::default()
                    .find(here, target, None, None, 0)
                    .clone(),
            };
            let aboard = |x, y, h| {
                ride.aboard(Here {
                    map,
                    at: [x, y, h],
                    have_height: true,
                })
            };
            let known = platform != 1;
            for h in [207.2, 214.9, 226.2, 240.3, 243.2] {
                assert_eq!(aboard(x, y, h), known, "{from:?} {h}");
                // The far corners of the platform.
                assert_eq!(aboard(2337.5, 4456.7, h), known || from == high);
                assert_eq!(aboard(2342.7, 4451.3, h), known || from == low);
                // Beside the shaft, at any height the platform passes. Of a
                // platform not known the 4 m round the stop count.
                assert_eq!(aboard(from[0], from[1], h), !known);
                assert!(!aboard(2347., 4449.9, h) || !known);
                // Stepped off at the other stop.
                assert!(!aboard(to[0], to[1], h));
            }
            assert!(!aboard(x, y, 190.) && !aboard(x, y, 250.));
        }
    }

    #[test]
    fn an_absent_or_moving_lift_stops_the_walk_on_the_near_bank() {
        let lift: Link = serde_json::from_value(serde_json::json!({
            "kind":"lift","two_way":true,"entity":70,
            "from":{"map":"overworld","at":[0,0,40]},
            "to":{"map":"overworld","at":[0,0,0]},
            "gate":{"id":70,"kind":"lift","flags":[],"at":[0,0,40],"text":"",
              "source":"test","hand":false,
              "lift":{"platform":71,"position":72,"moving":73,
                      "upper":[0,5,40],"lower":[5,0,0]}}
        }))
        .unwrap();
        let mut state = crate::ways::WorldState::observed();
        state.flags.insert(72);
        for moving in [false, true] {
            if moving {
                state.flags.insert(73);
            }
            for end in [[0., 0., 0.], [5., 0., 0.]] {
                let mut stop = lift.stop(true, &state).unwrap();
                let mut points = vec![[-10., 0., 0.], end];
                stop_before_shaft(&mut stop, [-12., 0., 0.], &mut points, &mut vec![]);
                assert!(points.last().unwrap()[0] <= -4.);
            }
        }
    }

    /// Beside the foot of the manor lift, across its shaft: on foot a fog
    /// wall 300 m away comes first, while the platform moves.
    #[test]
    #[ignore = "requires the rebuilt field graph in CODEX_CARIA_PATHS"]
    fn the_moving_manor_lift_is_waited_for() {
        let map = MapName::Overworld;
        let log = |_: &str| {};
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        graphs.set_state(crate::ways::WorldState::observed());
        graphs.world_all(&log).unwrap();
        let mut s = crate::ways::WorldState::observed();
        for l in graphs.links().iter().filter_map(|l| l.gate.as_ref()) {
            let Some(l) = l.lift.as_ref() else { continue };
            s.flags.extend(l.activation.as_ref().map(|a| a.flag));
            s.flags.insert(l.moving);
        }
        graphs.set_state(s.clone());
        let g = graphs.get(map, &log).unwrap();
        let raw = graphs.raw(map, &log).unwrap();
        let w = graphs.world(&log).unwrap();
        let all = graphs.world_all(&log).unwrap();
        for at in [
            [2009.7, 3773.9, 406.5],
            [2016.5, 3742.5, 405.25],
            [2018.5, 3759.3, 406.55],
        ] {
            let have_height = true;
            let here = Here {
                map,
                at,
                have_height,
            };
            let target = Target {
                map,
                x: 2013.1,
                y: 3777.3,
                h: Some(359.3),
                route: String::new(),
                waypoint: 0,
                name: String::new(),
                dungeon: None,
            };
            let mut info = Follower::default()
                .find(here, target, Some(&g), Some(&w), 0)
                .clone();
            let every = || Some((all.clone(), graphs.links().to_vec()));
            explain_ways(&mut info, Some(&raw), every, &here, &s);
            let b = info.blocked.unwrap();
            assert_eq!(b.id, 1035501511, "{at:?}: {}", b.says);
            assert!(b.says.contains("Wait for the lift"), "{at:?}: {}", b.says);
            assert!(info.length_m < 60., "{at:?}: {}", info.length_m);
        }
    }

    /// As the page asked beside the head of the manor lift, its platform at
    /// the foot (game big-yel, 23 Dec 2026): the goal lies 10 m from the
    /// network, so the walk of 838 m round the manor "ends short" there.
    #[test]
    #[ignore = "requires the rebuilt field graph in CODEX_CARIA_PATHS"]
    fn the_manor_lift_is_called_for_a_goal_off_the_network() {
        let map = MapName::Overworld;
        let log = |_: &str| {};
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        graphs.set_state(crate::ways::WorldState::observed());
        graphs.world_all(&log).unwrap();
        let mut s = crate::ways::WorldState::observed();
        s.flags.insert(1035500800);
        for l in graphs.links().iter().filter_map(|l| l.gate.as_ref()) {
            let Some(l) = l.lift.as_ref() else { continue };
            s.flags.extend(l.activation.as_ref().map(|a| a.flag));
        }
        for moving in [false, true] {
            if moving {
                s.flags.insert(1035500512);
            }
            graphs.set_state(s.clone());
            let g = graphs.get(map, &log).unwrap();
            let raw = graphs.raw(map, &log).unwrap();
            let w = graphs.world(&log).unwrap();
            let all = graphs.world_all(&log).unwrap();
            for at in [
                [2013.501, 3768.002, 406.5],
                [2008.3047, 3773.627, 406.5],
                [2022.46, 3756.8604, 406.5],
            ] {
                let here = Here {
                    map,
                    at,
                    have_height: true,
                };
                let target = Target {
                    map,
                    x: 2022.,
                    y: 3772.,
                    h: Some(357.8),
                    route: String::new(),
                    waypoint: 0,
                    name: String::new(),
                    dungeon: None,
                };
                let mut info = Follower::default()
                    .find(here, target, Some(&g), Some(&w), 0)
                    .clone();
                assert!(info.via.is_empty() && info.ends_short, "{at:?}");
                let every = || Some((all.clone(), graphs.links().to_vec()));
                explain_ways(&mut info, Some(&raw), every, &here, &s);
                let b = info.blocked.expect("a word of the lift");
                assert_eq!(b.id, 1035501511, "{at:?}: {}", b.says);
                let word = if moving { "Wait for the lift" } else { "Call" };
                assert!(b.says.contains(word), "{at:?}: {}", b.says);
                assert!(info.length_m < 60., "{at:?}: {}", info.length_m);
            }
        }
    }

    /// Leyndell's lift 11001510 from its upper stop, 18.9 m over the lower
    /// one: a step to the far rim, 2 m lower, led over the open shaft.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_leyndell_lift_is_called_not_walked_over() {
        use crate::ways::WorldState;
        let map = MapName::Overworld;
        let log = |_: &str| {};
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        graphs.set_state(WorldState::observed());
        graphs.world_all(&log).unwrap();
        let gates = graphs.links().iter().filter_map(|l| l.gate.as_ref());
        let lifts: Vec<_> = gates.filter_map(|g| g.lift.clone()).collect();
        let lift = lifts.iter().find(|l| l.platform == 11001510).unwrap();
        for moving in [false, true] {
            let mut s = WorldState::observed();
            s.flags.extend(
                lifts
                    .iter()
                    .filter_map(|l| Some(l.activation.as_ref()?.flag)),
            );
            s.flags.extend(moving.then_some(lift.moving));
            graphs.set_state(s.clone());
            let g = graphs.get(map, &log).unwrap();
            let raw = graphs.raw(map, &log).unwrap();
            let w = graphs.world(&log).unwrap();
            let all = graphs.world_all(&log).unwrap();
            for at in [[4462., 3544., 1070.5], [4460.25, 3540.75, 1070.5]] {
                let here = Here {
                    map,
                    at,
                    have_height: true,
                };
                let target = Target {
                    map,
                    x: 4450.25,
                    y: 3542.25,
                    h: Some(1052.5),
                    route: String::new(),
                    waypoint: 0,
                    name: String::new(),
                    dungeon: None,
                };
                let mut info = Follower::default()
                    .find(here, target, Some(&g), Some(&w), 0)
                    .clone();
                let every = || Some((all.clone(), graphs.links().to_vec()));
                explain_ways(&mut info, Some(&raw), every, &here, &s);
                let b = info.blocked.as_ref().expect("a word of the lift");
                assert_eq!(b.id, 11001511, "{at:?}: {}", b.says);
                // The far side of the shaft begins at x 4454.
                let over = info.points.iter().any(|p| p[0] < 4459. && p[2] > 1067.);
                assert!(!over, "{at:?}: {:?}", info.points);
            }
        }
    }

    #[test]
    #[ignore = "requires the rebuilt field graph in CODEX_CARIA_PATHS"]
    fn caria_shortcuts_and_the_two_banks_of_the_manor_lift() {
        use crate::ways::WorldState;
        let map = MapName::Overworld;
        let mut graphs = Graphs::default();
        let dir = PathBuf::from(std::env::var_os("CODEX_CARIA_PATHS").unwrap());
        graphs.set_dir(Some(dir.clone()));
        let log = |_: &str| {};
        let mut state = WorldState::observed();
        state.flags.insert(1035500800);
        graphs.set_state(state.clone());
        let g = graphs.get(map, &log).unwrap();
        assert!(g.surveyed());
        // Exact plan 35 nodes, also those the Caria map network retired from
        // the index (they keep their position, not their links).
        let at = |p: Point| {
            (0..g.node_count() as u32)
                .find(|&n| {
                    let q = g.position(n);
                    (q[0] - p[0]).hypot(q[1] - p[1]) <= 0.1 && (q[2] - p[2]).abs() <= 0.1
                })
                .unwrap()
        };
        let mesh = crate::paths::caria_mesh::enabled();
        // The calculated network has other points and steps.
        let exact = g.exact_points() > 0;
        let (out, inside) = (at([1948., 3755.75, 316.75]), at([1954., 3754.25, 317.75]));
        assert!(!g.edges(out).contains(&inside));
        let raw = graphs.raw(map, &log).unwrap();
        let before = Graph::from_bytes(&std::fs::read(dir.join("overworld.bin")).unwrap()).unwrap();
        // These links are already inside the chapel base. Keep the
        // interior intact and cut both approaches and the false descent.
        for [p, q] in [
            [[1842.25, 3755., 349.], [1839., 3752.75, 349.]],
            [[1840.5, 3757.25, 349.], [1838.75, 3756., 349.]],
            [[1847.25, 3753.75, 349.], [1842.25, 3755., 349.]],
        ] {
            let (a, b) = (at(p), at(q));
            if mesh {
                // The map network has no floor in the sealed pocket: no
                // link leads into it.
                for n in (0..g.node_count() as u32).filter(|n| ![a, b].contains(n)) {
                    assert!(!raw.edges(n).contains(&a) && !raw.edges(n).contains(&b));
                }
            } else {
                assert!(raw.edges(a).contains(&b) && raw.edges(b).contains(&a));
            }
        }
        for [p, q] in [
            [[1835.5, 3752.75, 352.], [1839., 3752.75, 349.]],
            [[1854.5, 3754.5, 349.], [1847.25, 3753.75, 349.]],
            [[1852., 3761.25, 349.], [1845., 3760.25, 349.]],
            [[4011.25, 8698.25, 110.5], [4009.25, 8689.25, 109.75]],
            [[4009.25, 8689.25, 109.75], [4012.25, 8674.25, 109.75]],
        ] {
            let (a, b) = (at(p), at(q));
            assert!(
                before.edges(a).contains(&b) || before.edges(b).contains(&a),
                "{p:?}"
            );
            assert!(
                !raw.edges(a).contains(&b) && !raw.edges(b).contains(&a),
                "{p:?}"
            );
        }
        for flag in [1035500560, 1035508560] {
            let mut opened = state.clone();
            opened.flags.insert(flag);
            let opened = raw.with_state(&opened);
            let door = opened.as_ref().unwrap_or(&raw);
            let to = g.position(inside);
            let short = door
                .find(g.position(out), true, [to[0], to[1]], Some(to[2]))
                .unwrap();
            if exact {
                // Steps of its own through the doorway.
                assert!(!short.ends_short && short.length_m < 20.);
                continue;
            }
            assert!(door.edges(out).contains(&inside));
            assert_eq!(short.nodes(), &[out, inside]);
            assert_eq!(short.length_m, short.cost_m);
        }
        let walk = |p: Point, q: Point| {
            let f = g
                .find(p, true, [q[0], q[1]], Some(q[2]))
                .unwrap_or_else(|e| panic!("{p:?} -> {q:?}: {e:?}"));
            assert!(!f.ends_short, "{p:?} -> {q:?}");
            f
        };
        for (a, b) in [
            ([1883., 3590.5, 431.], [1876.5, 3583.25, 431.]),
            ([1951.75, 3631.25, 421.75], [1943., 3625.25, 427.]),
            ([1636.75, 3683.25, 466.], [1626.75, 3683.75, 467.75]),
        ] {
            if mesh && crate::paths::caria_mesh::inner(a) {
                // Map network: still a short walk both ways.
                let d = (a[0] - b[0]).hypot(a[1] - b[1]);
                for (p, q) in [(a, b), (b, a)] {
                    assert!(walk(p, q).length_m < 2. * d + 5., "{p:?}");
                }
                continue;
            }
            assert!(g.edges(at(a)).contains(&at(b)) && g.edges(at(b)).contains(&at(a)));
        }
        walk([1884., 3605., 431.], [1578.3, 3698.6, 476.1]);
        let sword = [1958.1, 3755.4, 317.8];
        let outside = walk([1930., 3775., 317.], sword);
        // Not through the door: by the ladder, or with the map network by
        // its measured safe drops from the upper yard.
        assert!(
            outside
                .notes
                .iter()
                .any(|n| n.kind == NoteKind::Ladder || (mesh && n.kind == NoteKind::Drop)),
            "{:?}",
            outside.points
        );
        assert!(!outside.nodes().windows(2).any(|w| w == [out, inside]));
        let crown = walk([1779., 4967.75, 431.5], [1770.5, 4965., 426.25]);
        let n = crown.notes.iter().find(|n| n.miss_kills()).unwrap();
        assert!(n.text.as_ref().unwrap().contains("running jump"));
        assert_eq!(n.at, [1777.1, 4967.7, 432.6]);
        assert!(
            crown
                .points
                .windows(2)
                .any(|p| p == [n.at, [1771.5, 4966.2, 427.7]])
        );
        use crate::paths::{LEAP_COST_M, OBSTRUCTION_COST_M, SHUT_COST_M};
        let penalties = read_leaps(Some(&dir), map);
        // From outside the east wall (finding 43): round by the arena, as the
        // owner walked it, not over the wall into the yard.
        // The end is on the lift's platform, so the lift stands up here.
        let mut up = state.clone();
        up.flags.insert(1035500510);
        graphs.set_state(up);
        let stands = graphs.get(map, &log).unwrap();
        let find = |g: &Graph| {
            let to = [2011.75, 3781.25];
            g.find([2070.25, 3655.25, 400.], true, to, Some(406.5))
                .unwrap()
        };
        let round = find(&stands);
        assert!(!round.ends_short);
        // With the platform away the way ends on the bank beside the shaft.
        graphs.set_state(state.clone());
        let beside = find(&graphs.get(map, &log).unwrap());
        let last = *beside.points.last().unwrap();
        assert!(
            (last[0] - 2011.75).hypot(last[1] - 3781.25) < 6. && (last[2] - 406.5).abs() < 1.,
            "{last:?}"
        );
        assert!(
            (550. ..750.).contains(&round.length_m),
            "{}",
            round.length_m
        );
        // The calculated network counts its narrow steps on top.
        let risk = if exact { 60. } else { 0. };
        assert!(round.cost_m - round.length_m <= risk, "{}", round.cost_m);
        let shelf = [1806.25, 3730.75, 357.25];
        let below_shelf = [1805.5, 3735., 352.];
        for (a, b) in [
            ([2014.25, 3653.75, 408.], [2019.75, 3645., 407.75]),
            ([2010.75, 3646., 414.5], [2010.5, 3641., 414.5]),
        ] {
            for (p, q) in [(a, b), (b, a)] {
                assert!(penalties.contains(&(at(p), at(q), OBSTRUCTION_COST_M)));
                assert!(!raw.edges(at(p)).contains(&at(q)));
                assert!(!g.edges(at(p)).contains(&at(q)));
            }
        }
        for (a, b, cost) in [
            (
                [1946.25, 3606.5, 430.],
                [1947.5, 3605.25, 421.],
                SHUT_COST_M,
            ),
            (shelf, below_shelf, OBSTRUCTION_COST_M),
            (
                [1819.75, 3731.25, 357.75],
                [1821.5, 3732.5, 351.],
                SHUT_COST_M,
            ),
            (
                [1839., 3752.75, 349.],
                [1835.5, 3752.75, 352.],
                OBSTRUCTION_COST_M,
            ),
        ] {
            let pair = [at(a), at(b)];
            assert!(penalties.contains(&(pair[0], pair[1], cost)), "{a:?}");
            if a[0] == 1839. {
                // Both directions of the false chapel descent are gone.
                assert!(before.edges(pair[0]).contains(&pair[1]));
                assert!(!raw.edges(pair[0]).contains(&pair[1]));
                assert!(!g.edges(pair[0]).contains(&pair[1]));
                continue;
            }
            if exact {
                // It goes down a way of its own, never over the wall.
                assert!(!g.edges(pair[0]).contains(&pair[1]), "{a:?}");
                continue;
            }
            let f = g.find(a, true, [b[0], b[1]], Some(b[2])).unwrap();
            if a[0] == 1946.25 {
                // The unverified drop remains possible, but a walk
                // around the cliff beats it even at more than 100 m. The
                // world network leaves it out: nobody has walked it, it goes
                // over a drop of more than 15 m, and no place needs it.
                assert_eq!(
                    g.edges(pair[0]).contains(&pair[1]),
                    std::env::var_os("CODEX_CARIA_MESH").is_some_and(|v| v == "0" || v == "caria")
                );
                assert!(!f.ends_short);
                // The map network can find a shorter walk down: any walk.
                assert!(
                    (mesh || f.length_m > cost) && f.cost_m < crate::paths::DROP_DETOUR_M,
                    "{} m, cost {} m",
                    f.length_m,
                    f.cost_m
                );
                assert!(!f.nodes().windows(2).any(|w| w == pair));
                assert_eq!(f.cost_m, f.length_m);
            } else if a == shelf {
                if mesh && !f.ends_short {
                    // The map network goes round: up the ladder and down a
                    // measured safe drop, never through the wall.
                    assert!(f.notes.iter().any(|n| n.kind == NoteKind::Drop));
                    assert!(!f.nodes().windows(2).any(|w| w == pair));
                } else {
                    assert!(f.no_way_in && f.ends_short);
                    assert_eq!(f.points.last(), Some(&shelf));
                }
            } else {
                assert!(!f.nodes().windows(2).any(|w| w == pair), "{a:?}");
            }
        }
        for start in [[2025., 3656.22, 408.], [2009.56, 3647.68, 414.52]] {
            let f = walk(start, [2018.5, 3606.5, 407.7]);
            assert!(f.cost_m < LEAP_COST_M);
        }
        for start in [shelf, [1815., 3731., 357.5]] {
            let jump = walk(start, [1830.25, 3746., 350.5]);
            let jumps = jump.notes.iter().any(|n| n.kind == NoteKind::Jump);
            assert!(exact || jumps, "{:?}", jump.notes);
            let wall = [at(shelf), at(below_shelf)];
            assert!(!jump.nodes().windows(2).any(|w| w == wall));
        }
        // The way to the graveyard crosses several uncertain drops.
        // Their combined cost can exceed a wall's without being one.
        let cliff = [1911., 3657.75, 429.75];
        for place in [
            [1926., 3687.2, 392.2],
            [1871.9, 3675.2, 390.3],
            [1895.5, 3711.7, 342.3],
            [1954.3, 3696.4, 365.9],
            [1900.1, 3675.4, 391.7],
            [1946.4, 3694.9, 365.4],
            [1944.3, 3689.9, 365.9],
            [1909.4, 3693.3, 375.1],
            [1928.3, 3676.2, 393.4],
        ] {
            if exact {
                // Its ways down from here are judged step by step.
                break;
            }
            if mesh {
                // The falls off the yard's edge killed in the game, and a
                // parapet closes the lip over the scaffold: no way is drawn.
                let f = g.find(cliff, true, [place[0], place[1]], Some(place[2]));
                assert!(f.is_err(), "{place:?}");
                continue;
            }
            assert!(!walk(cliff, place).no_way_in);
        }
        let upper = [2022.5, 3757., 406.5];
        let lower = [1995., 3800., 353.];
        for (from, to, upstairs) in [
            (upper, lower, true),
            (lower, upper, false),
            (upper, sword, true),
            (sword, upper, false),
        ] {
            for (present, moving) in [(true, false), (false, false), (false, true)] {
                let mut s = state.clone();
                if upstairs == present {
                    s.flags.insert(1035500510);
                }
                if moving {
                    s.flags.insert(1035500512);
                }
                graphs.set_state(s.clone());
                let here = Here {
                    map,
                    at: from,
                    have_height: true,
                };
                let target = Target {
                    map,
                    x: to[0],
                    y: to[1],
                    h: Some(to[2]),
                    route: String::new(),
                    waypoint: 0,
                    name: String::new(),
                    dungeon: None,
                };
                let w = graphs.world(&log).unwrap();
                let graph = graphs.get(map, &log).unwrap();
                let mut info = Follower::default()
                    .find(here, target, Some(&graph), Some(&w), 0)
                    .clone();
                explain_closed(&mut info, &raw, &here, &s);
                let all = graphs.world_all(&log).unwrap();
                explain_closed_link(&mut info, &all, graphs.links(), &here, &s);
                assert!(info.found && !info.ends_short);
                if present {
                    assert_eq!(info.via[0].kind, "lift");
                    let ride = LiftRide::new(&graphs, &info).unwrap();
                    s.flags.insert(1035500512);
                    assert!(ride.moving(&s));
                    for h in [406.4, 397.5, 389.3, 378.2, 368.8, 359.3] {
                        assert!(ride.aboard(Here {
                            at: [2008.6, 3777.6, h],
                            ..here
                        }));
                    }
                } else {
                    let b = info.blocked.unwrap();
                    assert_eq!(b.id, 1035501511);
                    let action = b.action.unwrap();
                    let [x, y, _] = action.approach.at;
                    if moving {
                        assert!(b.says.contains("Wait"));
                    } else {
                        // The lever, a few steps from the platform.
                        let [cx, cy, _] = action.control.unwrap();
                        assert!((cx - b.at[0]).hypot(cy - b.at[1]) < 6.);
                    }
                    assert!(distance_to_line(&info.points, [x, y]) >= 4.);
                    assert!(distance_to_line(&info.points, [b.at[0], b.at[1]]) <= LIFT_LEVER_M);
                }
            }
        }

        let from = [1815., 3731., 357.5];
        let here = Here {
            map,
            at: from,
            have_height: true,
        };
        let egg = Target {
            map,
            x: 1846.6,
            y: 3784.,
            h: Some(344.6),
            route: String::new(),
            waypoint: 0,
            name: String::new(),
            dungeon: None,
        };
        graphs.set_state(state.clone());
        let w = graphs.world(&log).unwrap();
        let mut info = Follower::default()
            .find(here, egg, Some(&g), Some(&w), 0)
            .clone();
        explain_closed(&mut info, &raw, &here, &state);
        explain_closed_link(
            &mut info,
            &graphs.world_all(&log).unwrap(),
            graphs.links(),
            &here,
            &state,
        );
        // The shelf itself still stops the player (checked above). The
        // ladder leads to a clear descent onto the roof. Follow its bend
        // and step off the lip above the egg, outside the chapel base.
        assert!(info.found && !info.no_way_in && !info.ends_short);
        let want = [
            // Where the body gets on, as measured (`paths::ladder_ends`).
            (NoteKind::Ladder, [1817.56, 3738.7, 357.5]),
            (NoteKind::Drop, [1817.5, 3742.5, 367.865]),
            // The map network steps off where the drop was walked unhurt.
            if mesh {
                (NoteKind::Drop, [1846.1, 3784.25, 352.])
            } else {
                (NoteKind::Drop, [1845.971, 3784.13, 352.391])
            },
        ];
        // The map network stands its points on 5 cm floor cells.
        let near = |p: Point, q: Point, r: f32| p.iter().zip(q).all(|(a, b)| (a - b).abs() <= r);
        if exact {
            let climbs = info.notes.iter().any(|n| n.kind == NoteKind::Ladder);
            let last = *info.points.last().unwrap();
            assert!(
                climbs && near(last, [1847.3, 3784.7, 344.542], 2.),
                "{last:?}"
            );
            return;
        }
        assert_eq!(info.notes.len(), want.len(), "{:?}", info.notes);
        for (n, (kind, at)) in info.notes.iter().zip(want) {
            assert_eq!(n.kind, kind);
            assert!(near(n.at, at, if mesh { 0.1 } else { 0. }), "{:?}", n.at);
        }
        let (bend, end) = ([1833.9, 3754.7, 352.], [1847.3, 3784.7, 344.542]);
        let r = if mesh { 1.5 } else { 0. };
        assert!(info.points.iter().any(|&p| near(p, bend, r)));
        assert!(near(*info.points.last().unwrap(), end, r));
    }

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
        let records = read_fall_ways(Some(&dir), MapName::Overworld);
        assert_eq!(records[2].kind, "staged");
        assert!(records[2].via.is_empty() && records[2].landing.is_none());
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
        assert_eq!(info.length_m, 296.0);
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
    fn a_later_stop_goes_first_only_at_half_the_next_ones_walk() {
        // Finding 28, the owner's case (2026-12-20): right after the
        // Stonesword Key (h 426.5) the Glintstone Firefly is ~45 m on foot
        // on the same level, 3.3 m lower; the route's next stop, up the
        // stairs, 133 m.
        let mut b = GraphBuilder::default();
        let key = b.add_node([0.0, 0.0, 426.5]);
        let mid = b.add_node([20.0, 0.0, 425.0]);
        let fly = b.add_node([40.0, -15.0, 423.2]);
        let foot = b.add_node([-60.0, 0.0, 426.5]);
        let rune = b.add_node([-60.0, 70.0, 431.4]);
        b.add_two_way(key, mid);
        b.add_two_way(mid, fly);
        b.add_two_way(key, foot);
        b.add_two_way(foot, rune);
        let g = b.finish(MapName::Overworld);
        let from = [0.0, 0.0, 426.5];
        let fly_at = [40.0, -15.0, 423.2];
        let f = g.find(from, true, [40.0, -15.0], Some(423.2)).unwrap();
        let next = g.find(from, true, [-60.0, 70.0], Some(431.4)).unwrap();
        assert!((40.0..50.0).contains(&f.length_m), "{}", f.length_m);
        assert!((125.0..140.0).contains(&next.length_m), "{}", next.length_m);
        assert!(nearby_walk(&f, 426.5, fly_at, NEARBY_M));
        assert!(nearby_first(f.length_m, next.length_m));
        // A far detour never beats a close next stop: 50 m against 80 m,
        // 30 m against 40 m. Nothing past 60 m, however far the next.
        assert!(!nearby_first(50.0, 80.0));
        assert!(!nearby_first(30.0, 40.0));
        assert!(!nearby_first(61.0, f32::INFINITY));
        // No walk to the next stop known: a short walk goes first.
        assert!(nearby_first(45.0, f32::INFINITY));
        // More than 6 m up or down: never.
        assert!(!nearby_walk(&f, 426.5 + 7.0, fly_at, NEARBY_M));
    }

    #[test]
    fn a_nearby_stop_is_a_short_walk_on_the_same_floor() {
        let mut b = GraphBuilder::default();
        let a = b.add_node([0.0, 0.0, 10.0]);
        let m = b.add_node([8.0, 0.0, 10.5]);
        let z = b.add_node([15.0, 0.0, 11.0]);
        let up = b.add_node([15.0, 3.0, 18.0]);
        b.add_two_way(a, m);
        b.add_two_way(m, z);
        b.add_two_way(z, up);
        let g = b.finish(MapName::Overworld);
        let walk = |to: Point| {
            let f = g
                .find([0.0, 0.0, 10.0], true, [to[0], to[1]], Some(to[2]))
                .unwrap();
            (nearby_walk(&f, 10.0, to, NEARBY_M), f.length_m)
        };
        assert!(walk([15.0, 0.0, 11.0]).0);
        // A floor up, though close across: never.
        assert!(!walk([15.0, 3.0, 18.0]).0);
        // Too long a walk.
        let f = g
            .find([0.0, 0.0, 10.0], true, [15.0, 0.0], Some(11.0))
            .unwrap();
        assert!(!nearby_walk(&f, 10.0, [15.0, 0.0, 11.0], 10.0));
    }

    #[test]
    fn no_path_from_a_lift_is_sought_again_at_another_height() {
        let mut f = Follower::default();
        let g = field();
        let t = target(30.0, 40.0);
        let at = |h: f32| Here {
            at: [-500.0, 0.0, h],
            ..here(0.0, 0.0)
        };
        let info = f.find(at(90.0), t.clone(), Some(&g), None, 1);
        assert_eq!(info.reason, Some("start_off_mesh"));
        // Riding down a lift: not across the map, but to another floor.
        assert_eq!(f.step(Some(at(87.0)), Some(&t), 1, 0.0), Step::Keep);
        assert!(matches!(
            f.step(Some(at(10.0)), Some(&t), 1, 0.0),
            Step::Find(..)
        ));
        f.find(at(10.0), t.clone(), Some(&g), None, 1);
        assert_eq!(f.step(Some(at(11.0)), Some(&t), 1, 3.0), Step::Keep);
        // Without a known height only moving on counts.
        let flat = Here {
            have_height: false,
            ..at(-40.0)
        };
        assert_eq!(f.step(Some(flat), Some(&t), 1, 6.0), Step::Keep);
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
    fn walking_the_drawing_is_not_a_departure_even_on_a_different_slope() {
        let (mut f, t) = following(&field());
        let plan = f.current().unwrap().points.clone();
        let mut step = |time, y, h| {
            let mut p = here(60., y);
            p.at[2] = h;
            f.step_with_line(Some(p), Some(&t), 1, time, || {
                Some(vec![[50., 9., 12.5], [70., 9., 12.5]])
            })
        };
        assert_eq!(step(0., 9., 10.), Step::Keep);
        assert_eq!(step(3., 9., 10.5), Step::Keep);
        assert_eq!(step(4., 9., 12.5), Step::Keep);
        assert_eq!(step(5., 11., 12.5), Step::Keep);
        assert!(matches!(step(6., 9., 19.), Step::Find(..)));
        assert_eq!(f.current().unwrap().points, plan);
    }

    /// A rising trap lifted the player past another floor and the way jumped
    /// to that one for two seconds (Sainted Hero's Grave, 2026-12-24).
    #[test]
    fn in_the_air_the_way_shown_stays_until_the_player_stands() {
        let g = field();
        let (mut f, t) = following(&g);
        let at = |h: f32| Here {
            map: t.map,
            at: [50.0, 0.0, 10.0 + h],
            have_height: true,
        };
        let mut now = 0.0;
        let mut step = |f: &mut Follower, h: f32| {
            now += 0.25;
            matches!(f.step(Some(at(h)), Some(&t), 1, now), Step::Find(..))
        };
        assert!(!step(&mut f, 0.0));
        // Up 24 m, slower at the top as it was recorded, and down: never.
        let top = [24.4, 24.7, 24.75, 24.8, 24.5];
        let way = (1..=24).map(|h| h as f32).chain(top);
        for h in way.chain((0..24).rev().map(|h| h as f32)) {
            assert!(!step(&mut f, h), "at {h} m");
        }
        assert!((0..8).all(|_| !step(&mut f, 0.0)));
        // Set down on the floor above: once the player stands there.
        for h in 1..=24 {
            assert!(!step(&mut f, h as f32), "at {h} m");
        }
        let found: Vec<bool> = (0..6).map(|_| step(&mut f, 24.0)).collect();
        assert_eq!(found.iter().position(|&x| x), Some(3), "{found:?}");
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
    fn planned_runs_keep_intermediate_nodes_before_smoothing() {
        let g = Arc::new(field());
        let mut runs = Vec::new();
        let pts = [at(0., 0.), at(80., 0.), at(80., 80.)];
        let legs = plan_with_runs(&mut |_| Some(g.clone()), None, &pts, |m, n| {
            assert_eq!(m, MapName::Overworld);
            runs.push(n.to_vec());
        });
        assert_eq!(legs, plan(&mut |_| Some(g.clone()), None, &pts));
        assert_eq!(
            runs,
            [
                (0..=10).collect::<Vec<_>>(),
                (0..=10).map(|y| 10 + y * 40).collect()
            ]
        );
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
        // A missing connection stays visible in the plan.
        let mut under = at(30.0, 40.0);
        under.map = MapName::Underground;
        assert_eq!(
            plan(&mut graph, None, &[at(0.0, 0.0), under])[0].reason,
            Some("other_map")
        );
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
        let turned = f
            .turn(at, &t, Some(reached), Some(&g), None, 1)
            .unwrap()
            .clone();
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
        assert!(
            f.turn(here(60.0, 0.0), &t, reached, Some(&g), None, 1)
                .is_none()
        );
        // Skipped or chosen with Go here (the store has nothing reached,
        // or another waypoint reached last): the same.
        let mut f = Follower::default();
        start(&mut f);
        assert!(
            f.turn(here(140.0, 0.0), &t, None, Some(&g), None, 1)
                .is_none()
        );
        let other = Some(Reached {
            waypoint: 7,
            radius_m: 30.0,
        });
        assert!(
            f.turn(here(140.0, 0.0), &t, other, Some(&g), None, 1)
                .is_none()
        );
        // Another build of the graphs, another map, the same waypoint (a
        // search after straying), no graph: the same.
        assert!(
            f.turn(here(140.0, 0.0), &t, reached, Some(&g), None, 2)
                .is_none()
        );
        assert!(
            f.turn(here(140.0, 0.0), &n, reached, Some(&g), None, 1)
                .is_none()
        );
        assert!(
            f.turn(here(140.0, 0.0), &t, reached, None, None, 1)
                .is_none()
        );
        let mut under = t.clone();
        under.map = MapName::Underground;
        assert!(
            f.turn(here(140.0, 0.0), &under, reached, Some(&g), None, 1)
                .is_none()
        );
        // A larger radius reaches farther.
        let wide = Some(Reached {
            waypoint: 1,
            radius_m: 100.0,
        });
        assert!(
            f.turn(here(60.0, 0.0), &t, wide, Some(&g), None, 1)
                .is_some()
        );
    }

    /// The other stock tests measure the wrong network without this one.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_calculated_network_fits_the_stock_paths() {
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for map in MapName::ALL {
            let g = graphs.raw(map, &|_| ()).unwrap();
            assert!(g.exact_points() > 0, "{map:?}");
        }
        assert!(graphs.refused().is_empty());
    }

    /// On another system the doors' directions differ in the last digit: the
    /// file is another one, the ground is not.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_calculated_network_is_bound_to_the_ground_not_to_the_doors() {
        let dir = PathBuf::from(std::env::var_os("CODEX_CARIA_PATHS").unwrap());
        for map in MapName::ALL {
            let bytes = std::fs::read(dir.join(format!("{}.bin", map.as_str()))).unwrap();
            let other = Graph::from_bytes(&bytes).unwrap().with_other_doors();
            assert_ne!(other, bytes, "{map:?}");
            let mut g = Graph::from_bytes(&other).unwrap();
            assert!(matches!(bind_drops(&mut g, &dir, &other), Some(Ok(_))));
            assert!(g.exact_points() > 0, "{map:?}");
            let moved = Graph::from_bytes(&bytes).unwrap().with_a_moved_point();
            let mut g = Graph::from_bytes(&moved).unwrap();
            assert!(matches!(bind_drops(&mut g, &dir, &moved), Some(Err(_))));
        }
    }

    #[test]
    fn a_path_file_held_for_a_moment_is_read_again() {
        use std::io::{Error, ErrorKind};
        let mut held = 2;
        let read = patiently(|| {
            held -= 1;
            match held {
                0 => Ok(vec![1]),
                _ => Err(Error::from(ErrorKind::PermissionDenied)),
            }
        });
        assert_eq!(read.unwrap(), [1]);
        // One that is not there is not waited for.
        let mut asked = 0;
        let none = patiently(|| {
            asked += 1;
            Err(Error::from(ErrorKind::NotFound))
        });
        assert!(none.is_err() && asked == 1);
    }

    #[test]
    fn damaged_connections_are_logged_once() {
        let dir = std::env::temp_dir().join(format!("codex-links-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(LINKS_FILE), b"[{").unwrap();
        let said = std::cell::RefCell::new(0);
        let log =
            |m: &str| *said.borrow_mut() += u32::from(m.contains("connections are unreadable"));
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(dir.clone()));
        for _ in 0..2 {
            assert!(graphs.get(MapName::Overworld, &log).is_none());
        }
        assert_eq!(said.take(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Another graph file than the one the calculated network was made for.
    #[test]
    fn a_map_without_its_calculated_network_is_named() {
        let dir = std::env::temp_dir().join(format!("codex-refused-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("overworld.bin"), field().to_bytes()).unwrap();
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(dir.clone()));
        assert!(graphs.refused().is_empty());
        assert!(graphs.get(MapName::Overworld, &|_| ()).is_some());
        assert_eq!(graphs.refused(), [MapName::Overworld]);
        graphs.set_dir(None);
        assert!(graphs.refused().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A lift that saves the walk, and a leg that stops short, are the
    /// search's to say: no way round the corner then.
    #[test]
    fn a_way_round_a_reached_waypoint_leaves_lifts_and_shut_ways_to_the_search() {
        let mut b = GraphBuilder::default();
        let row: Vec<u32> = (0..200)
            .map(|x| b.add_node([x as f32 * 8.0, 0.0, 10.0]))
            .collect();
        for w in row.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        let g = Arc::new(b.finish(MapName::Overworld));
        let stop = |x: f32| LinkEnd {
            map: MapName::Overworld,
            at: [x, 0.0, 10.0],
        };
        let mut lift = two_maps().2.remove(0);
        (lift.from, lift.to) = (stop(200.0), stop(1400.0));
        let world = World::new(vec![g.clone()], &[lift]);
        let reached = Some(Reached {
            waypoint: 1,
            radius_m: 30.0,
        });
        let (n, far, near) = (
            waypoint(1, 160.0, 0.0),
            waypoint(2, 1440.0, 0.0),
            waypoint(2, 400.0, 0.0),
        );
        let turn = |to: &Target, world| {
            let mut f = Follower::default();
            f.find(here(0.0, 0.0), n.clone(), Some(&g), None, 1);
            f.turn(here(140.0, 0.0), to, reached, Some(&g), world, 1)
                .is_some()
        };
        assert!(turn(&far, None), "on foot it turns");
        assert!(!turn(&far, Some(&world)), "the lift saves 1200 m");
        assert!(turn(&near, Some(&world)), "no lift on this one");
        let mut over = near.clone();
        over.h = Some(-30.0);
        assert!(!turn(&over, None), "it stops 40 m over the place");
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
            .turn(here(135.0, 0.0), &t, r(1), Some(&g), None, 1)
            .unwrap()
            .clone();
        let c1 = first.corner.unwrap();
        // On round the first corner and up to 2, reached 25 m before it:
        // round the second, still counted from waypoint 1, at the same
        // place on the ground.
        f.corner_step(Some(here(159.0, 2.0)));
        let second = f
            .turn(here(160.0, 55.0), &u, r(2), Some(&g), None, 1)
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
            items: Vec::new(),
            death: false,
            travel: None,
            needs: String::new(),
        };
        let next = |first: Waypoint, onward: Vec<Waypoint>| NextWaypoint {
            route: "r".into(),
            index: 0,
            total: 4,
            waypoint: first,
            onward,
            before: None,
        };
        let before = next(w(1, 0.0, 0.0), vec![w(2, 40.0, 0.0), w(3, 40.0, 48.0)]);
        let o = onward_legs(&g, None, &before, 3);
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
            items: Vec::new(),
            death: false,
            travel: None,
            needs: String::new(),
        };
        let next = |onward: Vec<Waypoint>| NextWaypoint {
            route: "r".into(),
            index: 0,
            total: 1 + onward.len(),
            waypoint: w(1, 0.0, 0.0),
            onward,
            before: None,
        };
        // Two short legs and a third: all of the first two (40 m and
        // 48 m), the third cut where 150 m of way are known.
        let n = next(vec![w(2, 40.0, 0.0), w(3, 40.0, 48.0), w(4, 300.0, 48.0)]);
        let onward_legs = |g: &_, n: &_, k| onward_legs_to(g, None, n, k, 150.);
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
    fn onward_stops_at_the_foot_of_a_ladder() {
        use crate::store::{NextWaypoint, Waypoint};
        let mut builder = GraphBuilder::default();
        let start = builder.add_node([0., 0., 0.]);
        let foot = builder.add_node([10., 0., 0.]);
        let top = builder.add_node([10., 0., 12.]);
        let end = builder.add_node([20., 0., 12.]);
        for (a, b) in [(start, foot), (foot, top), (top, end)] {
            builder.add_two_way(a, b);
        }
        let mut graph = builder.finish(MapName::Overworld);
        graph.set_climbs(&[(foot, top, crate::paths::NoteKind::Ladder)]);
        let w = |id, x, h| Waypoint {
            id,
            name: String::new(),
            x,
            y: 0.,
            map: MapName::Overworld,
            h: Some(h),
            dungeon: None,
            grace: None,
            note: String::new(),
            items: Vec::new(),
            death: false,
            travel: None,
            needs: String::new(),
        };
        let next = NextWaypoint {
            route: "r".into(),
            index: 0,
            total: 3,
            waypoint: w(1, 0., 0.),
            onward: vec![w(2, 20., 12.), w(3, 0., 0.)],
            before: None,
        };
        let o = onward_legs(&graph, None, &next, 1);
        assert!(o.cut);
        assert_eq!(o.legs, [vec![graph.position(start), graph.position(foot)]]);
    }

    /// What is laid behind the next stop goes to the lift the way takes,
    /// not along the long walk round, and not nowhere.
    #[test]
    fn the_legs_after_a_waypoint_lead_to_the_connection_they_take() {
        use crate::store::{NextWaypoint, Waypoint};
        let (over, under, mut links) = two_maps();
        links[0].gate = None;
        let world = World::new(vec![over.clone(), under.clone()], &links);
        let w = |id: u32, x: f32, map| Waypoint {
            id,
            name: String::new(),
            x,
            y: 160.0,
            map,
            h: None,
            dungeon: None,
            grace: None,
            note: String::new(),
            items: Vec::new(),
            death: false,
            travel: None,
            needs: String::new(),
        };
        let next = NextWaypoint {
            route: "r".into(),
            index: 0,
            total: 3,
            waypoint: w(1, 40.0, MapName::Overworld),
            onward: vec![
                w(2, 80.0, MapName::Overworld),
                w(3, 360.0, MapName::Underground),
            ],
            before: None,
        };
        let without = onward_legs(&over, None, &next, 1);
        assert_eq!((without.legs.len(), without.cut), (1, false));
        let o = onward_legs(&over, Some(&world), &next, 1);
        assert_eq!((o.legs.len(), o.cut), (2, true));
        assert_eq!(o.legs[1].first(), o.legs[0].last(), "one line");
        let lift = o.legs[1].last().unwrap();
        assert_eq!([lift[0], lift[1]], [160.0, 160.0]);
        assert!(lift[2] > 0.0, "above, not down in the shaft");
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
            [200.0, 312.0]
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
            items: Vec::new(),
            death: false,
            travel: None,
            needs: String::new(),
        };
        let next = NextWaypoint {
            route: "r".into(),
            index: 0,
            total: 3,
            waypoint: w(1, 300.0),
            onward: vec![w(2, 360.0), w(3, 200.0)],
            before: None,
        };
        let o = onward_legs(&g, None, &next, 1);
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
            gate: None,
            needs: None,
            entity: 1,
            name: None,
            doubtful: false,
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
        assert_eq!([end[0], end[1]], [160.0, 160.0]);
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
    fn a_parallel_walk_on_another_floor_is_a_different_route() {
        let upper = [[0., 0., 10.], [30., 0., 10.]];
        let lower = [[0., 0., 0.], [30., 0., 0.]];
        assert!(!same_way(&upper, &lower, 0.));
        let points = [upper[0], upper[1], lower[1], lower[0]];
        let (i, q, off) = cursor(&points, [15., 0., 0.], true).unwrap();
        assert_eq!((i, q, off), (2, [15., 0., 0.], 0.));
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
        assert!(info.ends_short && info.no_way_in);
        assert!(info.points.iter().all(|p| p[2] > 9.0));
        // Finding 23: no X over it, the end is no place to go to.
        let run = crate::guide::Run::of(&info, &info.points, None, None, (0, 0));
        assert_eq!(run.stop, Some(crate::guide::Cue::Break));
        // Without a height nothing is known about floors.
        t.h = None;
        let info = f.find(here(0.0, 0.0), t, Some(&g), None, 1).clone();
        assert!(info.found && info.ends_off_m.is_none() && !info.no_way_in);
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
        let mut runs = Vec::new();
        let legs = plan_with_runs(
            &mut graph,
            Some(&world),
            &[at(0.0, 160.0), b, at(8.0, 8.0)],
            |map, nodes| {
                assert!(!nodes.is_empty());
                runs.push(map);
            },
        );
        assert_eq!(runs, [MapName::Overworld, MapName::Underground]);
        // Down in two legs, explicit break on the way back.
        assert_eq!(legs.len(), 3);
        assert_eq!(legs[2].reason, Some("other_map"));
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
    fn a_stop_inside_the_dungeon_keeps_its_warning_from_outside() {
        let mut b = GraphBuilder::default();
        for (i, h) in [150., 150., 150., 150., 120.].into_iter().enumerate() {
            b.add_node([8. * i as f32, 40., h]);
            if i > 0 {
                b.add_edge(i as u32 - 1, i as u32);
            }
        }
        let mut g = b.finish(MapName::Overworld);
        g.set_dungeons(vec![InsideDungeon {
            id: "m32_07".into(),
            range: [1, 5],
            entrance: Some(g.position(1)),
            name: None,
        }]);
        g.bind_drops(&[], &[]);
        let mut f = Follower::default();
        let p = f.find(
            on_hill(0.),
            inside_target(32., 120., Some("m32_07")),
            Some(&g),
            None,
            1,
        );
        assert!(p.no_way_in && p.ends_short && p.entrance.is_none());
        assert_eq!(p.points.last(), Some(&g.position(2)));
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
        assert_eq!(path.points[0], GROVESIDE_PATH[1]);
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
                step_off: None,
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
        assert_eq!(via(LinkKind::Ride, 10.0, 14.0), ("ride", "across"));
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

    /// The network's ground at the top of this lift is not joined with its
    /// platform: a goal beside it ends on the platform, with the lift away
    /// as with it there.
    #[test]
    #[ignore = "needs the map data in CODEX_CARIA_PATHS"]
    fn a_goal_beside_the_precipice_lift_keeps_its_ride() {
        let log = |_: &str| {};
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        graphs.set_state(WorldState::observed());
        let map = MapName::Overworld;
        let g = graphs.get(map, &log).unwrap();
        let w = graphs.world(&log).unwrap();
        let here = Here {
            map,
            at: [2478.0771, 3626.6846, 481.2611],
            have_height: true,
        };
        let target = Target {
            map,
            x: 2470.,
            y: 3636.25,
            h: Some(516.25),
            route: String::new(),
            waypoint: 0,
            name: String::new(),
            dungeon: None,
        };
        let mut follower = Follower::default();
        let info = follower.find(here, target, Some(&g), Some(&w), 0);
        assert!(info.found && info.via.len() == 1, "{info:?}");
    }

    /// Every point over a shaft is a point of the shipped network, its lift
    /// is known by its flags, and the ground beside it stays reachable.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn shaft_points_are_in_the_network() {
        let log = |_: &str| {};
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for map in MapName::ALL {
            let g = graphs.raw(map, &log).unwrap();
            let missing = g.shafts_missing();
            assert!(missing.is_empty(), "{map:?} {missing:?}");
            for (lift, steps, points, open) in g.shafts_open_on_the_calculated() {
                println!(
                    "{map:?} {lift}: {steps} steps over the shaft, {points} points on the platform"
                );
                assert_eq!(open, 0, "{map:?} {lift}");
            }
        }
    }

    /// A lift standing at a stop can be boarded there: its link has ground at
    /// both ends in either state. Names the ones that do not.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn lifts_are_placed_at_both_stops() {
        let log = |_: &str| {};
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for up in [true, false] {
            let mut s = WorldState::observed();
            graphs.set_state(s.clone());
            graphs.world_all(&log).unwrap();
            let lift = |l: &crate::paths::Link| Some(l.gate.as_ref()?.lift.as_ref()?.clone());
            for l in graphs.links().iter().filter_map(lift) {
                s.flags.extend(l.activation.map(|a| a.flag));
                if up {
                    s.flags.insert(l.position);
                }
            }
            graphs.set_state(s);
            let w = graphs.world_all(&log).unwrap();
            let all = graphs.links().iter().filter_map(lift).count();
            let bad: Vec<_> = (w.unplaced_reasons.iter())
                .filter(|r| r.starts_with("lift") && !r.contains("duplicate"))
                .collect();
            if up {
                let rides: Vec<_> = (graphs.links().iter())
                    .filter(|l| l.from.map == l.to.map)
                    .filter_map(|l| Some((l.from.map, lift(l)?.platform, [l.from.at, l.to.at])))
                    .collect();
                let off = crate::paths::decks::decks_off(&rides);
                assert!(off.is_empty(), "{off:?}");
            }
            // The rest has no ground at a stop in the network itself.
            assert!(bad.len() <= 15, "up {up}: {} of {all}: {bad:#?}", bad.len());
        }
    }

    /// Every ledge a moving lift is left at, on the stock paths: the ride is
    /// found and told on the platform, and a way leads on from the ledge.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn step_offs_replay() {
        let map = MapName::Overworld;
        let log = |_: &str| {};
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        graphs.set_state(WorldState::observed());
        graphs.get(map, &log).unwrap();
        let rides: Vec<_> = (graphs.links().iter())
            .filter(|l| {
                (l.gate.as_ref().and_then(|g| g.lift.as_ref()))
                    .is_some_and(|l| l.step_off.is_some())
            })
            .cloned()
            .collect();
        println!("{} rides end on a ledge", rides.len());
        let target = |at: Point| Target {
            map,
            x: at[0],
            y: at[1],
            h: Some(at[2]),
            route: String::new(),
            waypoint: 0,
            name: String::new(),
            dungeon: None,
        };
        // The item by each ledge, and ground outside the shaft to go on to
        // (none by the crystals, only travel).
        let places: [(u32, Point, Option<Point>); 3] = [
            (
                30061510,
                [2985.3, 5945.3, 209.6],
                Some([2977.9, 5951.1, 204.5]),
            ),
            (
                30071515,
                [2574.7, 3033.3, 780.8],
                Some([2580.5, 3032.5, 775.8]),
            ),
            (32021510, [2352.7, 4449.9, 230.95], None),
        ];
        assert!(rides.len() >= 5);
        let mut bad = Vec::new();
        for l in &rides {
            let gate = l.gate.as_ref().unwrap();
            let lift = gate.lift.as_ref().unwrap();
            let up = l.to.at[2] > l.from.at[2];
            let mut s = WorldState::observed();
            s.flags.extend(
                gate.flags
                    .iter()
                    .chain(lift.activation.iter().map(|a| &a.flag)),
            );
            if !up {
                s.flags.insert(lift.position);
            }
            // The calculated network has ledges without an item to go to.
            let Some(&(_, item, on)) = places.iter().find(|p| p.0 == lift.platform) else {
                println!("{} has no place to try", lift.platform);
                continue;
            };
            // The ground beside the stop, not the lift's own point on it.
            let g = graphs.get(map, &log).unwrap();
            let start = g.position(g.node_near(l.from.at, 4., 3.).unwrap());
            let mut way = |from: Point, to: Point, s: &WorldState| {
                graphs.set_state(s.clone());
                let w = graphs.world(&log).unwrap();
                let graph = graphs.get(map, &log).unwrap();
                let here = Here {
                    map,
                    at: from,
                    have_height: true,
                };
                let info = Follower::default()
                    .find(here, target(to), Some(&graph), Some(&w), 0)
                    .clone();
                let ride = LiftRide::new(&graphs, &info);
                (info, ride)
            };
            let (info, ride) = way(start, item, &s);
            let told = ride.as_ref().and_then(|r| r.hand_note()).map(str::to_owned);
            let deck = lift.step_off.unwrap().deck;
            let mid = [
                (deck[0][0] + deck[1][0]) / 2.,
                (deck[0][1] + deck[1][1]) / 2.,
            ];
            let aboard = |h: f32| {
                let at = [mid[0], mid[1], h];
                ride.as_ref().is_some_and(|r| {
                    r.aboard(Here {
                        map,
                        at,
                        have_height: true,
                    })
                })
            };
            let (back, _) = way(l.to.at, on.unwrap_or(item), &s);
            println!(
                "{} up {up}: found {} short {} off {:?} via {:?} told {told:?} exit {:?} | on: found {} short {} {:.0} m via {} notes {:?}",
                lift.platform,
                info.found,
                info.ends_short,
                info.ends_off_m,
                info.via
                    .iter()
                    .map(|v| (v.dir, v.step_off))
                    .collect::<Vec<_>>(),
                ride.as_ref().map(|r| r.exit.points.len()),
                back.found,
                back.ends_short,
                back.length_m,
                back.via.len(),
                back.notes
                    .iter()
                    .map(|n| (n.kind, n.down_m))
                    .collect::<Vec<_>>(),
            );
            let ok = info.found
                && !info.ends_short
                && info.via.len() == 1
                && info.via[0].step_off.is_some()
                && told.is_some()
                && aboard(l.from.at[2])
                && aboard(l.to.at[2] + 4.)
                && !ride.as_ref().unwrap().aboard(Here {
                    map,
                    at: l.to.at,
                    have_height: true,
                })
                && back.found
                && !back.ends_short
                && back.via.is_empty();
            if !ok {
                bad.push((lift.platform, up, l.to.at));
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }

    /// From the graces round each gate a lever opens: does the running game
    /// get a walk to the lever? Prints the ones that end with "No verified
    /// walk". A report, not a check: some levers are reached from elsewhere.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS and the places in CODEX_POINTS"]
    fn levers_without_a_walk() {
        use crate::ways::{Blocked, GateKind, WorldState};
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let points: serde_json::Value = serde_json::from_slice(
            &std::fs::read(std::env::var_os("CODEX_POINTS").unwrap()).unwrap(),
        )
        .unwrap();
        let state = WorldState::observed();
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            let Some(raw) = graphs.raw(map, &|_| {}) else {
                continue;
            };
            let live = raw.with_state(&state);
            let live = live.as_ref().unwrap_or(&raw);
            let graces: Vec<(String, [f32; 3])> = (points.as_array().unwrap().iter())
                .filter(|p| p["k"] == "grace" && p["m"] == map.as_str())
                .map(|p| {
                    let at = [0, 1, 2].map(|i| p["p"][i].as_f64().unwrap() as f32);
                    (p["name"].to_string(), at)
                })
                .collect();
            for g in (raw.gates().gates.iter()).filter(|g| g.kind == GateKind::Lever) {
                let mut near: Vec<_> = graces.iter().collect();
                let far = |p: &[f32; 3]| (0..3).map(|i| (p[i] - g.at[i]).powi(2)).sum::<f32>();
                near.sort_by(|a, b| far(&a.1).total_cmp(&far(&b.1)));
                let found = near.iter().take(6).find_map(|(name, at)| {
                    let here = Here {
                        map,
                        at: *at,
                        have_height: true,
                    };
                    let mut b = Blocked::of(g, map.as_str(), &state);
                    b.action = Some(Box::new(g.action(map, *at, g.at, &state)));
                    let walk = control_walk(live, &here, &mut b, &state)?;
                    Some((name, walk.length_m, walk.notes.len()))
                });
                println!(
                    "lever {map:?} {} at {:?}, lever {:?}: {found:?}",
                    g.id, g.at, g.lever
                );
            }
        }
    }
}
