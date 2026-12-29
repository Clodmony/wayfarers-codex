//! The best order of many places (stage 53): "select all, and let the mod
//! find the way through them".
//!
//! Distances are walking distances over the same graphs the guide walks
//! ([`crate::paths`]): dungeon floors, lifts, ladders, the ways listed by
//! hand; one-way drops stay one way, so the table is directed (from `a` to
//! `b` need not be from `b` to `a`). The table takes one search per point
//! to all the others ([`Graph::distances_from`]), not one per pair. A
//! partial approach to an entrance or another floor is not a completed
//! leg. Missing local legs, cross-map legs and promising shortcuts take
//! one search of the joined maps per point ([`World::spread`], stage 71).
//! A leg is the leg the guide would walk now: the same live graphs, the
//! same choice between a walk and a connection. Only a pair the guide has
//! no whole way for is asked of the world as the player can make it, where
//! lifts are called and doors opened; such a leg says so
//! ([`Step::unchecked`]). It also says so where the guide would end its
//! line at a step something is in the way of ([`Step::no_way_in`]).
//!
//! A boss or a key among the stops opens its gates once the tour reached
//! it ([`Unlock`]); the stops behind gates nothing on the route opens go
//! last, in the order they are walked with every way open.
//!
//! The order is an open tour: it starts at the player (or the route's
//! last waypoint, or anywhere when neither is given) and ends wherever is
//! best. Nearest neighbour and cheapest insertion build one each, the
//! shorter is improved by moving runs of one to three points elsewhere
//! (Or-opt, both ways round) and by turning a stretch around (2-opt, with
//! its legs walked the other way, as drops are one way), until neither
//! finds a shorter tour or [`SOLVE_BUDGET`] is spent. No chance in it:
//! the same input gives the same order. Points no walk reaches go last,
//! with the reason.
//!
//! A single new waypoint goes where it adds the least walking among the
//! waypoints still ahead ([`insert`]): cheapest insertion, with the slot
//! between the player and the next waypoint counted too.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::coords::MapName;
use crate::navigate::{Here, OFF_FLOOR_M, dungeon_of_target};
use crate::paths::beyond::{leaves, together};
use crate::paths::spread::{Arrival, Closed, Dead, Enough, SpreadScratch};
use crate::paths::{Goal, Graph, NoPath, OBSTRUCTION_COST_M, Point, Reach, Scratch, World};
use crate::ways::{Gate, WorldState};

/// The most points one order request may hold. 150 take about two seconds,
/// this many about fifteen on the open land.
pub const MAX_ORDER_POINTS: usize = 500;
/// The most waypoints a route may have for a single new one to be put in
/// its best place (a table of this many searches).
pub const MAX_INSERT_POINTS: usize = 200;
/// The solver's improvements stop after this long (they mostly end far
/// sooner, when nothing improves).
pub const SOLVE_BUDGET: Duration = Duration::from_millis(1500);

/// [`SOLVE_BUDGET`] for up to 150 points, and as much more as there are more.
pub fn solve_budget(points: usize) -> Duration {
    SOLVE_BUDGET * points.max(150) as u32 / 150
}
/// A leg no walk is known for counts this much in the solver (metres):
/// taken only when nothing else is left.
const NO_WAY_M: f64 = 1.0e7;
/// A search from a point stops at this many times the straight distance
/// to the farthest point on its map, plus [`LIMIT_EXTRA_M`].
const LIMIT_FACTOR: f32 = 3.0;
const LIMIT_EXTRA_M: f32 = 500.0;
/// The searches of a table run on at most this many threads.
const MAX_THREADS: usize = 8;
/// A way a beaten boss opens replaces the one known before only when it
/// is this much cheaper (metres, and what its bad steps add to them).
const OPENED_WORTH_M: f32 = 10.0;
/// What each shut gate counts on the walk to a stop nothing on the route
/// opens (metres): more than a dungeon is long, so the walk told is the
/// one with the fewest of them.
const SHUT_GATE_M: f32 = 5000.0;
/// Slots whose added walk differs by less than this are as good: the
/// later one is taken (nearer today's "at the end").
const SAME_SLOT_M: f64 = 0.5;

/// A place to visit: its map, pixel, height when known and the small
/// dungeon it lies in (as a waypoint has them).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Stop {
    #[serde(default)]
    pub map: MapName,
    pub x: f32,
    pub y: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dungeon: Option<String>,
}

impl Stop {
    fn point(&self) -> Point {
        [self.x, self.y, self.h.unwrap_or(0.0)]
    }

    /// Finite numbers, and a dungeon id that looks like one.
    pub fn valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.h.is_none_or(f32::is_finite)
            && self
                .dungeon
                .as_deref()
                .is_none_or(|d| d.len() == 6 && d.starts_with('m'))
    }
}

/// What one travel to a Site of Grace counts, in walking metres: for the
/// solver here and for the guide's hint alike ([`travel_shortens`]). From
/// the map opened to walking again takes about 8 s with the game's own map
/// (measured on an SSD: 2.5 to 4 s of it is the load), some 50 m of
/// running (about 6 m/s) and some 90 m of riding (about 11 m/s). The
/// higher one, rounded up: a travel then saves time on foot and on
/// Torrent.
pub const WARP_M: f32 = 100.0;
/// Without the maps joined: for each stop, the walk is searched from this
/// many lit graces nearest it on its map in a straight line (and as many
/// more of those the route lights): one search per grace, to the stops it
/// is near. The nearest in a line often have no walk to it at all (a manor's upper floor, a cliff).
const WARP_NEAREST: usize = 8;

/// The one rule for a travel, of the solver and of the guide's hint: it is
/// worth it when the travel and the walk from the grace are shorter than
/// the walk from here.
pub fn travel_shortens(walk: f64, from_grace: f64) -> bool {
    f64::from(WARP_M) + from_grace < walk
}

/// Where travel is never allowed, as a planning rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Area {
    /// A small dungeon or legacy dungeon block, by its id (`m30_02`).
    Dungeon(&'static str),
    /// Within `r` map pixels of a point on a map.
    Around {
        map: MapName,
        x: f32,
        y: f32,
        r: f32,
    },
}

/// A place where the game allows no travel, why, and where that is known
/// from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoTravel {
    pub area: Area,
    pub reason: &'static str,
    pub source: &'static str,
}

impl NoTravel {
    pub fn covers(&self, s: &Stop) -> bool {
        match self.area {
            Area::Dungeon(id) => s.dungeon.as_deref() == Some(id),
            Area::Around { map, x, y, r } => {
                s.map == map && (s.x - x).powi(2) + (s.y - y).powi(2) <= r * r
            }
        }
    }
}

/// The places where the game allows no travel at all, from which no
/// travel leg starts.
///
/// The game's rule (stage 55, the travel check at `0x7c6040`): travel is
/// refused while the character carries a special effect whose state is
/// 278. Five of the six such effects are runtime states, not places:
/// multiplayer (4271), a session transition (4272), queued for combat
/// (4288), trapped by a chest (4286), event scripts such as a boss fight
/// behind its fog (4282). These are the live check's business (the
/// caller passes [`Warps::start_no_travel`] for the player's position);
/// a boss arena is not a place without travel once its boss is beaten,
/// which is when the tour leaves it. The one rule tied to places is 4270,
/// put on the character while the field area's `IsEnableFastTravel` is
/// false. Which areas that holds for was not found (the data behind
/// `IsEnableFastTravel` is not read by the mod, and no area was confirmed
/// in a game run), so the list holds no entry yet: an entry is added only
/// with its source.
pub const NO_TRAVEL: &[NoTravel] = &[];

/// The rule of `list` that forbids travel from `s`, if any.
pub fn no_travel_at<'a>(s: &Stop, list: &'a [NoTravel]) -> Option<&'a NoTravel> {
    list.iter().find(|n| n.covers(s))
}

/// Where the small-dungeon rule comes from. Travel *to* the Site of Grace
/// inside a small dungeon whose boss is alive is allowed: seen in a
/// stage 62 game run (2026-12-15, from the overworld to Stormfoot
/// Catacombs with the Erdtree Burial Watchdog alive: the character
/// arrived at the grace inside, and travel from there was refused). So
/// such graces are travel targets; leaving the dungeon from there follows
/// [`boss_alive_refuses`] like any stop inside it.
pub const SMALL_DUNGEON_SOURCE: &str =
    "guides, stage 60 game runs (2026-12-14), stage 62 game run (2026-12-15)";

/// Small dungeons (catacombs, caves, tunnels, gaols, hero's graves) by
/// their map block: `m30` (catacombs, graves), `m31` (caves), `m32`
/// (tunnels), `m39` (gaols), and the DLC's `m40`..`m43`. Legacy dungeons
/// (`m10`..`m35`, `m45`..) are not small dungeons.
pub fn is_small_dungeon(id: &str) -> bool {
    [
        "m30_", "m31_", "m32_", "m39_", "m40_", "m41_", "m42_", "m43_",
    ]
    .iter()
    .any(|p| id.starts_with(p))
}

/// The small-dungeon rule (owner 2026-12-14, [`SMALL_DUNGEON_SOURCE`]):
/// the game refuses travel inside a small dungeon while its boss is alive,
/// also standing at the Site of Grace inside it (seen in a game run;
/// resting there was not tried, so no exemption for it either: that only
/// costs a possible saving). True when no travel may start at `s`.
pub fn boss_alive_refuses(s: &Stop, warps: &Warps) -> bool {
    s.dungeon
        .as_deref()
        .is_some_and(|d| is_small_dungeon(d) && warps.boss_alive.iter().any(|b| b == d))
}

/// A Site of Grace that travel may go to: its `BonfireWarpParam` row, its
/// place, and whether it is lit already or only once the tour reaches a
/// stop (a grace of the route itself, `lit_at` its stop index).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct WarpGrace {
    pub id: u32,
    #[serde(default)]
    pub map: MapName,
    pub x: f32,
    pub y: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lit_at: Option<usize>,
}

/// Travel for an order: the lit graces, whether the player may travel
/// from where they stand now, and the places without travel.
#[derive(Clone, Debug)]
pub struct Warps {
    pub graces: Vec<WarpGrace>,
    /// The game refuses travel at the start (stage 55's live check).
    pub start_no_travel: bool,
    pub no_travel: &'static [NoTravel],
    /// Small dungeons whose boss is alive in the save: no travel starts
    /// inside them ([`boss_alive_refuses`]).
    pub boss_alive: Vec<String>,
    /// One entry per living boss in a dungeon whose bosses are all stops
    /// of the route. Any matching stop beats that boss. Once the tour has
    /// reached every one of them, the boss is beaten and travel out of
    /// that dungeon is allowed again (from the last of them on).
    pub beaten_at: Vec<(String, Vec<usize>)>,
}

impl Default for Warps {
    fn default() -> Self {
        Warps {
            graces: Vec::new(),
            start_no_travel: false,
            no_travel: NO_TRAVEL,
            boss_alive: Vec::new(),
            beaten_at: Vec::new(),
        }
    }
}

/// A leg that travels first: to which grace, and how far on foot from
/// there.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Via {
    /// Request indices required for travel. The inserted stop follows
    /// all original points in the request, regardless of its final slot.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unlocks: Vec<usize>,
    pub grace: u32,
    pub foot_m: f32,
}

/// The travel part of a table.
struct WarpTable {
    /// Per node: a travel may start there.
    may: Vec<bool>,
    /// Per blocked node, one group of alternative stops per living boss.
    /// Reaching one stop in every group frees travel. Empty means never.
    freed_by: Vec<Vec<Vec<usize>>>,
    /// Per grace: its id, and the node that lights it (none: lit now).
    ids: Vec<u32>,
    lit_node: Vec<Option<usize>>,
    /// Per node: the graces with a walk to it, as (grace, metres, solver
    /// cost, how), cheapest first. `how` is [`How::Walk`] on the grace's
    /// own map, [`How::Across`] through connections from another map.
    into: Vec<Vec<(usize, f32, f32, How)>>,
    /// Those of `into` that are the plan's world's, as (node, grace).
    unchecked: HashSet<(usize, usize)>,
    /// Those the guide ends its line on ([`Step::no_way_in`]).
    no_way_in: HashSet<(usize, usize)>,
}

/// How a leg of the table is walked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// On foot, to the place's own floor.
    Walk,
    /// Only the entrance of the small dungeon is known.
    Entrance,
    /// To the ground over or under it: its own floor is not reached.
    OffFloor,
    /// Through the connections between the maps.
    Across,
    /// A search limit prevented resolving this pair (only without the
    /// maps joined: with them every pair is answered, stage 71).
    Budget,
    /// No way known.
    None,
}

/// The walking distances between the points (and from the start, when
/// there is one): node 0 is the start if `has_start`, then the stops in
/// their order.
pub struct Table {
    pub n: usize,
    pub has_start: bool,
    d: Vec<Option<f32>>,
    policy: Vec<f32>,
    how: Vec<How>,
    /// The leg is one of the plan's world, not of the live one: a lift is
    /// called or a door opened on it first.
    unchecked: Vec<bool>,
    /// Those the guide ends its line on ([`Step::no_way_in`]).
    no_way_in: Vec<bool>,
    /// Why a node's searches found nothing at all ("no_graph",
    /// "start_off_mesh"), per node.
    pub row_reason: Vec<Option<&'static str>>,
    /// Searches made (one per point, and across the maps).
    pub searches: usize,
    pub millis: f32,
    /// Travel between graces, when graces were given.
    warp: Option<WarpTable>,
    /// The ways that open once the tour reached a boss or a key (stage
    /// 71).
    opened: Opened,
}

/// A boss or a key among the stops, and what it opens (stage 71): once
/// any of `stops` is reached, `flags` are on and `items` are held.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unlock {
    pub stops: Vec<usize>,
    pub flags: Vec<u32>,
    pub items: Vec<u32>,
}

/// The world an order is planned in (stage 71): for the legs the live
/// world, the guide's, has no way for.
pub struct Plan<'a> {
    /// The maps joined as a state of the world leaves them.
    pub world_in: &'a dyn Fn(&WorldState) -> Option<Arc<World>>,
    /// The game's world as the guide searches it.
    pub live: WorldState,
    /// The same for planning: what the player can open, call or ride now.
    pub now: WorldState,
    /// The same with everything opened that can be.
    pub all: WorldState,
    pub unlocks: Vec<Unlock>,
}

/// A way that is there only after some unlocks (their indices).
#[derive(Clone, Debug)]
struct Alt {
    m: f32,
    cost: f32,
    how: How,
    needs: Vec<usize>,
    unchecked: bool,
    no_way_in: bool,
}

/// One leg as the order shows it.
struct Leg {
    /// Travel counted.
    m: Option<f32>,
    /// How the foot part is walked.
    how: How,
    warp: Option<Via>,
    /// [`Step::unchecked`].
    unchecked: bool,
    /// [`Step::no_way_in`].
    no_way_in: bool,
}

/// A walk with every way open: its cost, the first gate shut on it and
/// the unlocks (their indices) it needs all the same.
struct Shut {
    cost: f32,
    gate: Option<(MapName, Gate)>,
    needs: Vec<usize>,
}

#[derive(Default)]
struct Opened {
    /// Per unlock: the nodes of which any one opens it.
    by: Vec<Vec<usize>>,
    alts: HashMap<(usize, usize), Vec<Alt>>,
    /// To the stops behind ways nothing on the route opens: the walk with
    /// every way open, and the first gate shut on it.
    shut: HashMap<(usize, usize), Shut>,
    /// Every way from the start is shut, but there are some: it stays the
    /// start, and all stops come after a shut way.
    start_shut: bool,
    /// With no start: the stop to begin at that leads to the most others,
    /// and per node whether it goes into the tour begun there.
    free: Option<(usize, Vec<bool>)>,
}

impl Opened {
    /// The shortest way from `a` to `b` whose unlocks are all reached.
    fn best(&self, a: usize, b: usize, reached: &dyn Fn(usize) -> bool) -> Option<&Alt> {
        if self.alts.is_empty() {
            return None;
        }
        self.alts
            .get(&(a, b))?
            .iter()
            .filter(|alt| {
                alt.needs
                    .iter()
                    .all(|&u| self.by[u].iter().any(|&x| x == a || reached(x)))
            })
            .min_by(|x, y| x.cost.total_cmp(&y.cost))
    }
}

impl Table {
    pub fn get(&self, a: usize, b: usize) -> Option<f32> {
        if a == b {
            return Some(0.0);
        }
        self.d[a * self.n + b]
    }

    pub fn how(&self, a: usize, b: usize) -> How {
        if a == b {
            return How::Walk;
        }
        self.how[a * self.n + b]
    }

    /// The node of stop `i`.
    pub fn node(&self, i: usize) -> usize {
        i + usize::from(self.has_start)
    }

    /// The solver's cost of a leg, with the graces lit now.
    fn cost(&self, a: usize, b: usize) -> f64 {
        self.cost_lit(a, b, &|_| false)
    }

    /// The solver's cost of a walk, without travel.
    fn walk_cost(&self, a: usize, b: usize) -> f64 {
        self.get(a, b)
            .map_or(NO_WAY_M, |_| f64::from(self.policy[a * self.n + b]))
    }

    /// The cheapest travel for the leg `a` to `b`: the graces lit now and
    /// those whose lighting node `reached` says the tour has reached.
    /// The grace, the metres on foot and the solver cost of the walk from it.
    fn warp_leg(
        &self,
        a: usize,
        b: usize,
        reached: &dyn Fn(usize) -> bool,
    ) -> Option<(usize, f32, f64, How)> {
        let w = self.warp.as_ref()?;
        // At a boss stop itself its boss is beaten (`x == a`).
        let freed = || {
            !w.freed_by[a].is_empty()
                && w.freed_by[a]
                    .iter()
                    .all(|boss| boss.iter().any(|&x| x == a || reached(x)))
        };
        if a == b || !(w.may[a] || freed()) {
            return None;
        }
        w.into[b]
            .iter()
            .find(|c| w.lit_node[c.0].is_none_or(reached))
            .map(|&(g, m, cost, how)| (g, m, f64::from(cost), how))
    }

    /// The solver's cost of a leg: the walk or the travel, the cheaper.
    fn cost_lit(&self, a: usize, b: usize, reached: &dyn Fn(usize) -> bool) -> f64 {
        let mut walk = self.walk_cost(a, b);
        if let Some(alt) = self.opened.best(a, b, reached) {
            walk = walk.min(f64::from(alt.cost));
        }
        match self.warp_leg(a, b, reached) {
            Some((_, _, foot, _)) if travel_shortens(walk, foot) => f64::from(WARP_M) + foot,
            _ => walk,
        }
    }

    /// A way of any kind is known from `a` to `b` (graces lit now).
    fn known(&self, a: usize, b: usize) -> bool {
        self.get(a, b).is_some() || self.warp_leg(a, b, &|_| false).is_some()
    }

    /// A leg as the order shows it.
    fn leg(&self, a: usize, b: usize, reached: &dyn Fn(usize) -> bool) -> Leg {
        let mut walk = Leg {
            m: self.get(a, b),
            how: self.how(a, b),
            warp: None,
            unchecked: a != b && self.unchecked[a * self.n + b],
            no_way_in: a != b && self.no_way_in[a * self.n + b],
        };
        let mut walk_cost = self.walk_cost(a, b);
        if let Some(alt) = self.opened.best(a, b, reached)
            && f64::from(alt.cost) < walk_cost
        {
            walk.m = Some(alt.m);
            walk.how = alt.how;
            walk.unchecked = alt.unchecked;
            walk.no_way_in = alt.no_way_in;
            walk_cost = f64::from(alt.cost);
        }
        match self.warp_leg(a, b, reached) {
            Some((g, m, foot, how)) if travel_shortens(walk_cost, foot) => {
                let w = self.warp.as_ref().expect("warp leg has a travel table");
                let k = usize::from(self.has_start);
                let mut unlocks = Vec::new();
                if let Some(x) = w.lit_node[g] {
                    unlocks.push(x - k);
                }
                if !w.may[a] {
                    for group in &w.freed_by[a] {
                        if let Some(&x) = group.iter().find(|&&x| x == a || reached(x)) {
                            unlocks.push(x - k);
                        }
                    }
                }
                unlocks.sort_unstable();
                unlocks.dedup();
                Leg {
                    m: Some(WARP_M + m),
                    how,
                    warp: Some(Via {
                        grace: w.ids[g],
                        unlocks,
                        foot_m: m,
                    }),
                    unchecked: w.unchecked.contains(&(b, g)),
                    no_way_in: w.no_way_in.contains(&(b, g)),
                }
            }
            _ => walk,
        }
    }

    /// The solver cost of visiting `seq` (nodes) after `head` (or from
    /// anywhere), the route's graces lit as the tour reaches them.
    fn tour_cost(&self, head: Option<usize>, before: &[usize], seq: &[usize]) -> f64 {
        let mut seen = vec![false; self.n];
        for &a in before.iter().chain(head.iter()) {
            seen[a] = true;
        }
        let mut prev = head;
        let mut sum = 0.0;
        for &b in seq {
            if let Some(a) = prev {
                sum += self.cost_lit(a, b, &|x| seen[x]);
            }
            seen[b] = true;
            prev = Some(b);
        }
        sum
    }

    /// Every node the tour can come to from `head` (reached itself) over
    /// `free`, by ways known now, opened or lit on the way; with no head,
    /// every one with a known leg to or from another.
    fn reached(&self, head: Option<usize>, before: &[usize], free: &[usize]) -> Vec<bool> {
        let mut seen = vec![false; self.n];
        match head {
            Some(h) => {
                seen[h] = true;
                for &b in before {
                    seen[b] = true;
                }
            }
            None => {
                for (a, slot) in seen.iter_mut().enumerate() {
                    *slot = free
                        .iter()
                        .any(|&b| b != a && (self.known(a, b) || self.known(b, a)));
                }
            }
        }
        // Kept stops were walked past: they light and open, but the tour
        // goes on from the last of them.
        let mut from: Vec<usize> = match head {
            Some(h) => vec![h],
            None => (0..self.n).filter(|&a| seen[a]).collect(),
        };
        loop {
            let mut more = false;
            let mut i = 0;
            while i < from.len() {
                let a = from[i];
                i += 1;
                for &b in free {
                    let lit = |x: usize| seen[x];
                    if !seen[b]
                        && (self.known(a, b)
                            || self.opened.best(a, b, &lit).is_some()
                            || self.warp_leg(a, b, &lit).is_some())
                    {
                        seen[b] = true;
                        from.push(b);
                        more = true;
                    }
                }
            }
            if !more {
                return seen;
            }
        }
    }

    /// The walk with every way open to the stop `b`, from ground the tour
    /// reaches if there is one (`bad`: the stops it does not).
    fn shut_walk(&self, b: usize, bad: &[usize]) -> Option<&Shut> {
        let walks = |far: bool| {
            (0..self.n)
                .filter(|a| bad.contains(a) == far)
                .filter_map(|a| self.opened.shut.get(&(a, b)))
                .min_by(|x, y| x.cost.total_cmp(&y.cost))
        };
        walks(false).or_else(|| walks(true))
    }

    fn unconfirmed(&self, dest: usize) -> bool {
        (0..self.n).any(|a| self.how(a, dest) == How::Budget)
    }
}

/// The table for `stops`, from `from` when given. `graph` gives a map's
/// graph (with its small dungeons set), `world` the maps joined.
pub fn table(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    from: Option<Here>,
    stops: &[Stop],
) -> Table {
    table_with(graph, world, from, stops, &Warps::default())
}

/// [`table`] with travel between the graces of `warps` (stage 60): each
/// leg costs the walk or a travel to a lit grace and the walk on from
/// there, whichever is less. The walks from the graces are searched on
/// the same graphs as the walks between the stops (the player's world,
/// stage 57). Without graces, the table is [`table`]'s.
pub fn table_with(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    from: Option<Here>,
    stops: &[Stop],
    warps: &Warps,
) -> Table {
    table_filled(graph, world, None, from, stops, warps)
}

/// [`table_with`] in the world of `plan` (stage 71): with the legs only
/// that world has a way for, the ways that open once a boss or a key among
/// the stops is reached, and those behind ways nothing on the route opens
/// ([`Opened`]).
pub fn table_planned(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    from: Option<Here>,
    stops: &[Stop],
    warps: &Warps,
    plan: Option<&Plan>,
) -> Table {
    let started = Instant::now();
    let fill = plan.and_then(Plan::fill);
    let mut t = table_filled(graph, world, fill.as_deref(), from, stops, warps);
    if let Some(plan) = plan {
        open_ways(&mut t, &sources_of(from, stops), stops, plan);
    }
    t.millis = started.elapsed().as_secs_f32() * 1000.0;
    t
}

impl Plan<'_> {
    /// The world for the legs the live one has no way for; none before the
    /// game is read, or when the two are the same.
    fn fill(&self) -> Option<Arc<World>> {
        if !self.now.known || self.now == self.live {
            return None;
        }
        (self.world_in)(&self.now)
    }
}

/// Each node of a table as a start: map, point, whether its height counts.
fn sources_of(from: Option<Here>, stops: &[Stop]) -> Vec<(MapName, Point, bool)> {
    from.iter()
        .map(|h| (h.map, h.at, h.have_height))
        .chain(stops.iter().map(|s| {
            // Out of a place without ground: from its gate on.
            let at = if s.h.is_some() {
                leaves(s.map, s.point())
            } else {
                s.point()
            };
            (s.map, at, s.h.is_some())
        }))
        .collect()
}

/// The table of the live `graph`s and `world`, the guide's own: a leg the
/// guide has a way for counts exactly that way. Only where it has none,
/// `fill` is asked, the world of a plan ([`crate::plan::Planner::now`]):
/// its lifts are called and its doors opened on the way.
fn table_filled(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    fill: Option<&World>,
    from: Option<Here>,
    stops: &[Stop],
    warps: &Warps,
) -> Table {
    let started = Instant::now();
    let has_start = from.is_some();
    let k = usize::from(has_start);
    let n = stops.len() + k;
    let mut t = Table {
        n,
        has_start,
        d: vec![None; n * n],
        policy: vec![0.; n * n],
        how: vec![How::None; n * n],
        unchecked: vec![false; n * n],
        no_way_in: vec![false; n * n],
        row_reason: vec![None; n],
        searches: 0,
        millis: 0.0,
        warp: None,
        opened: Opened::default(),
    };
    let sources = sources_of(from, stops);
    let mut graphs: HashMap<MapName, Option<Arc<Graph>>> = HashMap::new();
    for &(map, _, _) in &sources {
        graphs.entry(map).or_insert_with(|| graph(map));
    }
    // The searches on the maps, side by side: each row is its own.
    let rows = search_rows(&graphs, &sources, stops, &|a: usize| {
        (0..stops.len())
            .filter(|&i| k + i != a && stops[i].map == sources[a].0)
            .collect()
    });
    for (a, row) in rows.into_iter().enumerate() {
        match row {
            Err(e) => t.row_reason[a] = Some(e),
            Ok(row) => {
                t.searches += 1;
                for (i, reach, how) in row {
                    let pair = a * n + k + i;
                    t.how[pair] = how;
                    if let Some(r) = reach {
                        t.d[pair] = Some(r.m);
                        t.policy[pair] = r.cost_m;
                    }
                }
            }
        }
    }
    if let Some(world) = world {
        resolve_world(&mut t, &sources, stops, world);
    }
    if let Some(fill) = fill {
        fill_legs(&mut t, &sources, stops, fill);
    }
    side_by_side(&mut t, &graphs, stops);
    if !warps.graces.is_empty() {
        let worlds = (world, fill);
        let made = warp_table(&mut t, &mut graphs, graph, worlds, stops, warps);
        t.warp = Some(made);
    }
    t.millis = started.elapsed().as_secs_f32() * 1000.0;
    t
}

/// Whether the player stands in the very area without ground `stop` lies in:
/// no travel to the gate they came by.
pub(crate) fn in_there(here: Option<Here>, stop: &Stop) -> bool {
    stop.h.is_some()
        && here.is_some_and(|h| h.map == stop.map && together(h.map, &h.at, &stop.point()))
}

/// The gate `stop` stands for, when `state` keeps the player out of it.
fn shut_gate<'a>(world: &'a World, stop: &Stop, state: &WorldState) -> Option<&'a Gate> {
    let g = world.graph_at(stop.map)?;
    let b = g.beyond_at([stop.x, stop.y], stop.h)?;
    (!b.passes(state)).then(|| b.gate())
}

/// Two stops in one area without ground ([`crate::paths::beyond`]).
fn beside(a: &Stop, b: &Stop) -> bool {
    a.map == b.map && a.h.is_some() && b.h.is_some() && together(a.map, &a.point(), &b.point())
}

/// What a metre between two such stops counts for the order.
const IN_THERE: f32 = 0.01;

/// The legs between stops in one area without ground: no walk is known there,
/// and both stand for the same gate. The straight line keeps them in a
/// sensible order. It counts next to nothing: out by the gate and in again
/// for the next one is never shorter.
fn side_by_side(t: &mut Table, graphs: &HashMap<MapName, Option<Arc<Graph>>>, stops: &[Stop]) {
    let k = usize::from(t.has_start);
    for (i, a) in stops.iter().enumerate() {
        let graph = graphs.get(&a.map).and_then(Option::as_ref);
        if !graph.is_some_and(|g| g.beyond_at([a.x, a.y], a.h).is_some()) {
            continue;
        }
        for (j, b) in stops.iter().enumerate() {
            if i != j && beside(a, b) {
                let pair = (k + i) * t.n + k + j;
                let m = crate::paths::dist3(&a.point(), &b.point());
                (t.d[pair], t.policy[pair], t.how[pair]) = (Some(m), m * IN_THERE, How::Walk);
                (t.unchecked[pair], t.no_way_in[pair]) = (false, false);
            }
        }
    }
}

/// The shortest walk from a lit grace to one stop, for the guide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GraceWalk {
    pub grace: u32,
    /// Metres on foot.
    pub m: f32,
    /// What the walk counts beyond its metres for uncertain or harmful
    /// places on it.
    pub risk_m: f32,
}

/// The travel to one waypoint as the player can make the way there now:
/// what is still shut on it counts [`SHUT_GATE_M`] each, from the graces
/// and from the player alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FromGraces {
    /// The lit grace with the least way on, on whichever map it stands;
    /// what is shut on that way counts as risk.
    pub best: GraceWalk,
    /// Something on the way from it is still shut.
    pub shut: bool,
    /// The cost of the way from the player, by the same measure; none when
    /// there is none, or one the travel saves more than its price on.
    pub here: Option<f32>,
}

/// One search back from `stop` over all maps to the nearest lit grace, and
/// to the player at `here`. `None` when no lit grace has any way there, or
/// the stop no ground.
pub(crate) fn from_graces(
    planner: &crate::plan::Planner,
    now: &WorldState,
    stop: &Stop,
    graces: &[crate::guide::Grace],
    here: Option<Here>,
) -> Option<FromGraces> {
    let lit: Vec<_> = graces.iter().filter(|g| g.discovered).collect();
    let mut sources: Vec<_> = lit
        .iter()
        .map(|g| (g.map, [g.x, g.y, g.h.unwrap_or_default()], g.h.is_some()))
        .collect();
    sources.extend(here.map(|h| (h.map, h.at, h.have_height)));
    let world = planner.world_in(&planner.all(now));
    let at = [stop.x, stop.y];
    let end = world.end_node(stop.map, Goal { at, h: stop.h })?;
    let mut closed = world.closed_in(now);
    closed.toll_m = SHUT_GATE_M;
    let enough = Enough {
        of: lit.len(),
        over_m: 2. * WARP_M,
    };
    let ways = world.ways_in();
    let mut found = world.gather(Some(end), &sources, Some(&closed), &ways, Some(enough));
    let here = here.and_then(|_| found.pop()?).map(|a| a.cost_m);
    let (g, a) = (lit.iter().zip(&found))
        .filter_map(|(g, a)| Some((g, a.as_ref()?)))
        .min_by(|a, b| a.1.cost_m.total_cmp(&b.1.cost_m))?;
    Some(FromGraces {
        best: GraceWalk {
            grace: g.id,
            m: a.m,
            risk_m: (a.cost_m - a.m).max(0.),
        },
        shut: !a.gates.is_empty() || shut_gate(&world, stop, now).is_some(),
        here,
    })
}

/// Per stop (of `ask`) the ways from the `sources`, the first `of` of them
/// lit now: one search back from each, over all maps, that ends at the
/// nearest of those. The graces the route lights come as far as they are
/// nearer.
fn grace_rows(
    world: &World,
    sources: &[(MapName, Point, bool)],
    of: usize,
    stops: &[Stop],
    ask: &[usize],
) -> Vec<Vec<Option<Arrival>>> {
    let ways = world.ways_in();
    let ends = end_nodes(world, stops, 0, ask.iter().copied());
    let enough = Some(Enough { of, over_m: 0. });
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, MAX_THREADS)
        .min(ask.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out = vec![Vec::new(); ask.len()];
    let done = std::sync::Mutex::new(&mut out);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(b) = ask.get(i) else { break };
                    let row = world.gather(ends[b], sources, None, &ways, enough);
                    if let Ok(mut d) = done.lock() {
                        d[i] = row;
                    }
                }
            });
        }
    });
    out
}

/// The travel part of `t`. With `world`, the maps joined: per stop the
/// nearest lit grace of all maps and the graces the route lights that are
/// nearer still ([`grace_rows`]). A stop without a whole way from a lit
/// grace there is asked of the plan's world, the second of `worlds`, as in
/// [`table_filled`]. Without a world: from each grace one search on its map
/// to the stops it is among the nearest of.
fn warp_table(
    t: &mut Table,
    graphs: &mut HashMap<MapName, Option<Arc<Graph>>>,
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    (world, fill): (Option<&World>, Option<&World>),
    stops: &[Stop],
    warps: &Warps,
) -> WarpTable {
    let k = usize::from(t.has_start);
    // A grace the route lights at a stop that is not there is never lit.
    let mut graces: Vec<&WarpGrace> = warps
        .graces
        .iter()
        .filter(|g| {
            g.x.is_finite()
                && g.y.is_finite()
                && g.h.is_none_or(f32::is_finite)
                && g.lit_at.is_none_or(|i| i < stops.len())
        })
        .collect();
    graces.sort_by_key(|g| g.lit_at.is_some());
    let lit = graces.iter().filter(|g| g.lit_at.is_none()).count();
    let sources: Vec<(MapName, Point, bool)> = graces
        .iter()
        .map(|g| (g.map, [g.x, g.y, g.h.unwrap_or(0.0)], g.h.is_some()))
        .collect();
    let mut into: Vec<Vec<(usize, f32, f32, How)>> = vec![Vec::new(); t.n];
    let mut unchecked = HashSet::new();
    let mut no_way_in = HashSet::new();
    if let Some(world) = world {
        let mut ask: Vec<usize> = (0..stops.len()).collect();
        for (world, live) in [(Some(world), true), (fill, false)] {
            let Some(world) = world else { continue };
            t.searches += ask.len();
            let rows = grace_rows(world, &sources, lit, stops, &ask);
            for (&i, row) in ask.iter().zip(rows) {
                for (j, a) in row.into_iter().enumerate() {
                    let Some(a) = a else { continue };
                    let kept = into[k + i].iter().position(|c| c.0 == j);
                    // The live way stays, unless this one goes in whole.
                    if let Some(c) = kept {
                        if a.no_way_in || !no_way_in.contains(&(k + i, j)) {
                            continue;
                        }
                        into[k + i].remove(c);
                        no_way_in.remove(&(k + i, j));
                    }
                    if a.no_way_in {
                        no_way_in.insert((k + i, j));
                    }
                    if !live {
                        unchecked.insert((k + i, j));
                    }
                    into[k + i].push((j, a.m, a.cost_m, a.how()));
                }
            }
            ask.retain(|&i| {
                let whole =
                    |c: &(usize, f32, f32, How)| c.0 < lit && !no_way_in.contains(&(k + i, c.0));
                !into[k + i].iter().any(whole)
            });
        }
    } else {
        let mut wants: Vec<Vec<usize>> = vec![Vec::new(); graces.len()];
        for (i, s) in stops.iter().enumerate() {
            for later in [false, true] {
                let mut near: Vec<(f32, usize)> = graces
                    .iter()
                    .enumerate()
                    .filter(|(_, g)| g.map == s.map && g.lit_at.is_some() == later)
                    .map(|(j, g)| ((g.x - s.x).powi(2) + (g.y - s.y).powi(2), j))
                    .collect();
                near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                for &(_, j) in near.iter().take(WARP_NEAREST) {
                    wants[j].push(i);
                }
            }
        }
        for &(map, _, _) in &sources {
            graphs.entry(map).or_insert_with(|| graph(map));
        }
        let rows = search_rows(graphs, &sources, stops, &|j: usize| wants[j].clone());
        for (j, row) in rows.into_iter().enumerate() {
            let Ok(row) = row else { continue };
            if !wants[j].is_empty() {
                t.searches += 1;
            }
            for (i, reach, how) in row {
                if let (Some(r), How::Walk) = (reach, how) {
                    into[k + i].push((j, r.m, r.cost_m, How::Walk));
                }
            }
        }
    }
    for c in &mut into {
        c.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
    }
    let mut may: Vec<bool> = Vec::with_capacity(t.n);
    if t.has_start {
        may.push(!warps.start_no_travel);
    }
    may.extend(
        stops
            .iter()
            .map(|s| no_travel_at(s, warps.no_travel).is_none() && !boss_alive_refuses(s, warps)),
    );
    WarpTable {
        may,
        freed_by: freed_by(stops, warps, k),
        ids: graces.iter().map(|g| g.id).collect(),
        lit_node: graces.iter().map(|g| g.lit_at.map(|i| k + i)).collect(),
        into,
        unchecked,
        no_way_in,
    }
}

/// Per node (`k` start nodes first): the nodes that free a stop refused
/// only for its small dungeon's living boss, the boss stops of that
/// dungeon ([`Warps::beaten_at`]); empty where nothing frees it.
fn freed_by(stops: &[Stop], warps: &Warps, k: usize) -> Vec<Vec<Vec<usize>>> {
    let mut out: Vec<Vec<Vec<usize>>> = vec![Vec::new(); k + stops.len()];
    for (i, s) in stops.iter().enumerate() {
        let Some(d) = s.dungeon.as_deref() else {
            continue;
        };
        if !boss_alive_refuses(s, warps) || no_travel_at(s, warps.no_travel).is_some() {
            continue;
        }
        for (_, at) in warps
            .beaten_at
            .iter()
            .filter(|(b, at)| b == d && !at.is_empty() && at.iter().all(|&j| j < stops.len()))
        {
            out[k + i].push(at.iter().map(|&j| k + j).collect());
        }
    }
    out
}

/// One search per source on its map to the stops `here` gives for it,
/// on up to [`MAX_THREADS`] threads; each row is its own.
fn search_rows(
    graphs: &HashMap<MapName, Option<Arc<Graph>>>,
    sources: &[(MapName, Point, bool)],
    stops: &[Stop],
    here: &(dyn Fn(usize) -> Vec<usize> + Sync),
) -> Vec<Result<Row, &'static str>> {
    let n = sources.len();
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, MAX_THREADS)
        .min(n.max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let ends: HashMap<MapName, Arc<crate::paths::KnownEnds>> =
        graphs.keys().map(|&m| (m, Arc::default())).collect();
    let mut out: Vec<Option<Result<Row, &'static str>>> = vec![None; n];
    let done = std::sync::Mutex::new(&mut out);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut scratch: HashMap<MapName, Scratch> = HashMap::new();
                loop {
                    let a = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if a >= n {
                        break;
                    }
                    let (map, p, have_h) = sources[a];
                    let here = here(a);
                    let row = match &graphs[&map] {
                        None => Err("no_graph"),
                        Some(g) => {
                            let sc = scratch.entry(map).or_default();
                            sc.ends = ends.get(&map).cloned();
                            row_on_map(g, p, have_h, stops, &here, sc).map_err(NoPath::as_str)
                        }
                    };
                    if let Ok(mut d) = done.lock() {
                        d[a] = Some(row);
                    }
                }
            });
        }
    });
    out.into_iter()
        .map(|r| r.unwrap_or(Err("no_graph")))
        .collect()
}

/// One [`World::spread`] per source `rows` gives goals (nodes) for, side
/// by side; each row in the order of its goals. The first runs alone: the
/// places it finds out of reach need no search from the ground it saw.
#[allow(clippy::too_many_arguments)]
fn spread_rows(
    world: &World,
    sources: &[(MapName, Point, bool)],
    stops: &[Stop],
    k: usize,
    rows: &[(usize, Vec<usize>)],
    base: Option<&WorldState>,
    live: Option<&WorldState>,
    toll_m: f32,
) -> (Vec<Vec<Option<Arrival>>>, usize) {
    let (mut found, runs) = spread_to_ends(world, sources, stops, k, rows, base, live, toll_m);
    // A way to a place without ground ends at its gate, so that gate is no
    // step of it: one shut in `base` is told here.
    for ((a, goals), row) in rows.iter().zip(&mut found) {
        for (&b, arrival) in goals.iter().zip(row) {
            let s = &stops[b - k];
            // Both in there: see [`side_by_side`].
            if *a >= k && beside(&stops[a - k], s) {
                *arrival = None;
                continue;
            }
            if let Some(base) = base
                && let Some(a) = arrival
                && let Some(g) = shut_gate(world, s, base)
            {
                a.gates.push(g.clone());
            }
        }
    }
    (found, runs)
}

#[allow(clippy::too_many_arguments)]
fn spread_to_ends(
    world: &World,
    sources: &[(MapName, Point, bool)],
    stops: &[Stop],
    k: usize,
    rows: &[(usize, Vec<usize>)],
    base: Option<&WorldState>,
    live: Option<&WorldState>,
    toll_m: f32,
) -> (Vec<Vec<Option<Arrival>>>, usize) {
    let mut closed = base.map(|b| world.closed_in(b));
    if let Some(live) = live {
        closed = closed.map(|c| world.and_live(c, live));
    }
    if let Some(c) = &mut closed {
        c.toll_m = toll_m;
    }
    // Few goals for many rows, as when all ask what shuts one stop off: a
    // search back from each goal answers all rows.
    let few: std::collections::BTreeSet<usize> =
        rows.iter().flat_map(|r| r.1.iter().copied()).collect();
    if !few.is_empty() && few.len() * MANY_ROWS <= rows.len() {
        return gather_rows(world, sources, stops, k, rows, closed.as_ref(), &few);
    }
    let ends = end_nodes(
        world,
        stops,
        k,
        rows.iter().flat_map(|r| r.1.iter().copied()),
    );
    let ground = world.ground(closed.as_ref());
    let dead = Dead::default();
    let run = |r: &(usize, Vec<usize>), scratch: &mut SpreadScratch| {
        let (map, p, have_h) = sources[r.0];
        let goals: Vec<_> = r.1.iter().map(|&b| (b, ends[&b])).collect();
        world
            .spread(
                map,
                p,
                have_h,
                &goals,
                closed.as_ref(),
                &ground,
                &dead,
                scratch,
            )
            .unwrap_or_else(|_| vec![None; goals.len()])
    };
    let mut first_scratch = SpreadScratch::default();
    let mut out: Vec<Vec<Option<Arrival>>> = vec![Vec::new(); rows.len()];
    let Some(first) = rows.first() else {
        return (out, 0);
    };
    out[0] = run(first, &mut first_scratch);
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, MAX_THREADS)
        .min(rows.len());
    let next = std::sync::atomic::AtomicUsize::new(1);
    let done = std::sync::Mutex::new(&mut out);
    let work = |mut scratch: SpreadScratch| loop {
        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(r) = rows.get(i) else { break };
        let row = run(r, &mut scratch);
        if let Ok(mut d) = done.lock() {
            d[i] = row;
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(|| work(SpreadScratch::default()));
        }
        work(first_scratch);
    });
    (out, dead.runs())
}

/// The nodes ([`World::end_node`]) of the stops `goals` (nodes of the table).
fn end_nodes(
    world: &World,
    stops: &[Stop],
    k: usize,
    goals: impl Iterator<Item = usize>,
) -> HashMap<usize, Option<(usize, u32)>> {
    let goals: std::collections::BTreeSet<usize> = goals.collect();
    let goals: Vec<usize> = goals.into_iter().collect();
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, MAX_THREADS);
    std::thread::scope(|scope| {
        let some = |part: &[usize]| -> Vec<_> {
            (part.iter())
                .map(|&b| {
                    let s = &stops[b - k];
                    let at = [s.x, s.y];
                    (b, world.end_node(s.map, Goal { at, h: s.h }))
                })
                .collect()
        };
        let parts = goals.chunks(goals.len().div_ceil(threads).max(8));
        let made: Vec<_> = parts.map(|p| scope.spawn(move || some(p))).collect();
        (made.into_iter())
            .flat_map(|m| m.join().unwrap_or_default())
            .collect()
    })
}

/// From how many rows for each goal [`gather_rows`] pays: a search back sees
/// more ground than one that ends at the last goal near by.
const MANY_ROWS: usize = 8;

/// [`spread_rows`] by one [`World::gather`] for each of the goals `few`.
fn gather_rows(
    world: &World,
    sources: &[(MapName, Point, bool)],
    stops: &[Stop],
    k: usize,
    rows: &[(usize, Vec<usize>)],
    closed: Option<&Closed>,
    few: &std::collections::BTreeSet<usize>,
) -> (Vec<Vec<Option<Arrival>>>, usize) {
    let ways = world.ways_in();
    let ends = end_nodes(world, stops, k, few.iter().copied());
    let from: Vec<_> = rows.iter().map(|r| sources[r.0]).collect();
    let few: Vec<usize> = few.iter().copied().collect();
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, MAX_THREADS)
        .min(few.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found: std::sync::Mutex<HashMap<usize, Vec<Option<Arrival>>>> = Default::default();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&b) = few.get(i) else { break };
                    let column = world.gather(ends[&b], &from, closed, &ways, None);
                    if let Ok(mut f) = found.lock() {
                        f.insert(b, column);
                    }
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap_or_default();
    let out = (rows.iter().enumerate())
        .map(|(r, (_, goals))| {
            let cell = |b: &usize| found.get_mut(b).and_then(|c| c[r].take());
            goals.iter().map(cell).collect()
        })
        .collect();
    (out, few.len())
}

/// The legs the searches on the maps left open, and those a connection
/// may shorten, by the guide's own rule ([`World::saves_walk`]): one search
/// of the joined maps per source answers them all (stage 71; before, one
/// per pair up to 300 a table, which 67 stops used up).
fn resolve_world(t: &mut Table, sources: &[(MapName, Point, bool)], stops: &[Stop], world: &World) {
    let k = usize::from(t.has_start);
    let rows: Vec<(usize, Vec<usize>)> = sources
        .iter()
        .enumerate()
        .filter(|&(a, _)| t.row_reason[a].is_none())
        .map(|(a, &(map, p, _))| {
            let goals = (k..t.n)
                .filter(|&b| b != a)
                .filter(|&b| {
                    let s = &stops[b - k];
                    let cost = t.policy[a * t.n + b];
                    t.get(a, b).is_none_or(|m| may_stop_guide(cost, m))
                        || (map == s.map && world.could_shorten(map, p, [s.x, s.y], cost))
                })
                .collect();
            (a, goals)
        })
        .filter(|(_, goals): &(usize, Vec<usize>)| !goals.is_empty())
        .collect();
    let (found, runs) = spread_rows(world, sources, stops, k, &rows, None, None, 0.0);
    t.searches += runs;
    for ((a, goals), row) in rows.iter().zip(found) {
        for (&b, arrival) in goals.iter().zip(row) {
            let pair = a * t.n + b;
            let Some(r) = arrival else {
                if t.how[pair] == How::Budget {
                    t.how[pair] = How::None;
                }
                continue;
            };
            if let Some(m) = t.d[pair]
                && (r.links == 0 || r.needs || !World::saves_walk(r.cost_m, t.policy[pair]))
            {
                t.no_way_in[pair] = if r.links == 0 {
                    r.no_way_in
                } else {
                    // The walk stays, and this is not it: the guide's own.
                    let (map, p, have_h) = sources[*a];
                    let s = &stops[b - k];
                    may_stop_guide(t.policy[pair], m)
                        && world
                            .graph_shared(map)
                            .and_then(|g| g.find(p, have_h, [s.x, s.y], s.h).ok())
                            .is_some_and(|f| f.no_way_in)
                };
                continue;
            }
            t.d[pair] = Some(r.m);
            t.policy[pair] = r.cost_m;
            t.how[pair] = r.how();
            t.no_way_in[pair] = r.no_way_in;
        }
    }
}

/// Whether the way of `cost` and `m` metres may take a step the guide ends
/// its line at: one costs the searches [`OBSTRUCTION_COST_M`]. A bad fall
/// may cost as much; [`Arrival::no_way_in`] tells them apart.
fn may_stop_guide(cost: f32, m: f32) -> bool {
    cost - m >= OBSTRUCTION_COST_M
}

/// The legs the live world has no whole way for, in the world of a plan:
/// what has to be called or opened on them comes with the walk.
fn fill_legs(t: &mut Table, sources: &[(MapName, Point, bool)], stops: &[Stop], world: &World) {
    let k = usize::from(t.has_start);
    let rows: Vec<(usize, Vec<usize>)> = (0..t.n)
        .filter(|&a| t.row_reason[a].is_none())
        .map(|a| {
            let open = |&b: &usize| t.get(a, b).is_none() || t.no_way_in[a * t.n + b];
            (a, (k..t.n).filter(open).collect())
        })
        .filter(|(_, goals): &(usize, Vec<usize>)| !goals.is_empty())
        .collect();
    let (found, runs) = spread_rows(world, sources, stops, k, &rows, None, None, 0.0);
    t.searches += runs;
    for ((a, goals), row) in rows.iter().zip(found) {
        for (&b, r) in goals.iter().zip(row) {
            let Some(r) = r else { continue };
            let pair = a * t.n + b;
            // A way over such a step stays unless this one goes without.
            if t.d[pair].is_some() && r.no_way_in {
                continue;
            }
            t.no_way_in[pair] = r.no_way_in;
            t.d[pair] = Some(r.m);
            t.policy[pair] = r.cost_m;
            t.how[pair] = r.how();
            t.unchecked[pair] = true;
        }
    }
}

impl Arrival {
    fn how(&self) -> How {
        if self.links == 0 {
            How::Walk
        } else {
            How::Across
        }
    }
}

/// Which of the `unlocks` that `among` takes open the gate `g`: one that
/// turns its flag on, or all that give it a key.
fn opens(g: &Gate, unlocks: &[Unlock], among: &dyn Fn(usize) -> bool) -> Vec<usize> {
    let each = || unlocks.iter().enumerate().filter(|(u, _)| among(*u));
    if let Some((u, _)) = each().find(|(_, un)| g.flags.iter().any(|f| un.flags.contains(f))) {
        return vec![u];
    }
    let keys = g.keys();
    each()
        .filter(|(_, un)| un.items.iter().any(|i| keys.contains(i)))
        .map(|(u, _)| u)
        .collect()
}

/// Adds `more` to the set `to`.
fn join(to: &mut Vec<usize>, more: Vec<usize>) {
    for u in more {
        if !to.contains(&u) {
            to.push(u);
        }
    }
}

/// `now` with what `unlocks` that `open` takes turn on and give.
fn unlocked(now: &WorldState, unlocks: &[Unlock], open: &dyn Fn(usize) -> bool) -> WorldState {
    let mut state = now.clone();
    for (_, un) in unlocks.iter().enumerate().filter(|(u, _)| open(*u)) {
        state.flags.extend(&un.flags);
        for &i in &un.items {
            state.count_item(i, 1);
        }
    }
    state
}

/// The ways of `plan` that are shut now (stage 71). In rounds: the bosses
/// and keys among the stops that can be reached open their ways, which
/// may lead to more of them, until none is new. So a way never needs
/// what lies behind it. The stops still out of reach then get their walks
/// with every way open, for their order and their reason.
///
/// With no start the tour may begin at any stop, also at a boss its own
/// fog shuts in: it begins at the one that leads to the most others.
fn open_ways(t: &mut Table, sources: &[(MapName, Point, bool)], stops: &[Stop], plan: &Plan) {
    let k = usize::from(t.has_start);
    let free: Vec<usize> = (k..t.n).collect();
    let by: Vec<Vec<usize>> = plan
        .unlocks
        .iter()
        .map(|u| {
            let known = u.stops.iter().filter(|&&i| i < stops.len());
            known.map(|&i| k + i).collect()
        })
        .collect();
    t.opened.by = by.clone();
    let ground = |t: &Table, a: usize| t.row_reason[a].is_none();
    let head = (t.has_start && free.iter().any(|&b| t.known(0, b))).then_some(0);
    if t.has_start && head.is_none() && ground(t, 0) && !free.is_empty() {
        // Nothing is reached from the start now. With every way open?
        if let Some(world) = (plan.world_in)(&plan.all) {
            let row = [(0, free.clone())];
            let base = Some(&plan.now);
            let (found, runs) =
                spread_rows(&world, sources, stops, k, &row, base, None, SHUT_GATE_M);
            t.searches += runs;
            if found.iter().flatten().any(Option::is_some) {
                t.opened.start_shut = true;
                shut_walks(t, sources, stops, plan, &plan.now, &free);
                return;
            }
        }
    }
    let rows_to = |t: &Table, goals: &[usize]| -> Vec<(usize, Vec<usize>)> {
        (0..t.n)
            .filter(|&a| ground(t, a))
            .map(|a| (a, goals.iter().copied().filter(|&b| b != a).collect()))
            .filter(|(_, g): &(usize, Vec<usize>)| !g.is_empty())
            .collect()
    };
    let mut open = vec![false; by.len()];
    // With no start: those no way known now leads to or from count as
    // well, once the others opened all they can.
    let mut anywhere = false;
    let mut reached = loop {
        let mut reached = t.reached(head, &[], &free);
        if anywhere {
            for &x in by.iter().flatten().filter(|&&x| ground(t, x)) {
                reached[x] = true;
            }
        }
        let new: Vec<usize> = (0..by.len())
            .filter(|&u| !open[u] && by[u].iter().any(|&x| reached[x]))
            .collect();
        if new.is_empty() {
            if head.is_none() && !anywhere {
                anywhere = true;
                continue;
            }
            break reached;
        }
        for &u in &new {
            open[u] = true;
        }
        let state = unlocked(&plan.now, &plan.unlocks, &|u| open[u]);
        let Some(world) = (plan.world_in)(&state) else {
            break reached;
        };
        let rows = rows_to(t, &free);
        let (now, live) = (Some(&plan.now), Some(&plan.live));
        let (found, runs) = spread_rows(&world, sources, stops, k, &rows, now, live, 0.0);
        t.searches += runs;
        for ((a, goals), row) in rows.iter().zip(found) {
            for (&b, r) in goals.iter().zip(row) {
                let Some(r) = r else { continue };
                // The guide keeps to its way as long as this one also takes
                // a lift or a door nothing on the route works.
                let pair = a * t.n + b;
                if r.unchecked && t.d[pair].is_some() && !t.unchecked[pair] {
                    continue;
                }
                // What opens each shut gate on the way; a gate none of
                // them opens is no way.
                let needs = r.gates.iter().try_fold(Vec::new(), |mut needs, g| {
                    let more = opens(g, &plan.unlocks, &|u| open[u]);
                    let some = !more.is_empty();
                    join(&mut needs, more);
                    some.then_some(needs)
                });
                let Some(needs) = needs.filter(|n| !n.is_empty()) else {
                    continue;
                };
                let all = |_: usize| true;
                let before = (t.opened.best(*a, b, &all))
                    .map_or(f64::INFINITY, |x| f64::from(x.cost))
                    .min(t.walk_cost(*a, b));
                if f64::from(r.cost_m + OPENED_WORTH_M) < before {
                    t.opened.alts.entry((*a, b)).or_default().push(Alt {
                        m: r.m,
                        cost: r.cost_m,
                        how: r.how(),
                        needs,
                        unchecked: r.unchecked,
                        no_way_in: r.no_way_in,
                    });
                }
            }
        }
    };
    // Where to begin with no start, and what is reached from there.
    let mut first = None;
    if head.is_none() {
        let mut most = 0;
        for &s in free.iter().filter(|&&s| ground(t, s)) {
            let from = t.reached(Some(s), &[], &free);
            let count = free.iter().filter(|&&b| from[b]).count();
            if count > most {
                (most, first, reached) = (count, Some(s), from);
            }
            if most == free.len() {
                break;
            }
        }
    }
    let bad: Vec<usize> = free.iter().copied().filter(|&b| !reached[b]).collect();
    if !bad.is_empty() {
        // A gate the route itself opens is not what holds the player up.
        let state = unlocked(&plan.now, &plan.unlocks, &|u| {
            by[u].iter().any(|&x| reached[x])
        });
        shut_walks(t, sources, stops, plan, &state, &bad);
    }
    if let Some(first) = first {
        // What no shut way parts from the tour lies on ground of its own:
        // it stays in, as a leg not known.
        let known = t.reached(None, &[], &free);
        let mut within = reached;
        for &b in &bad {
            let gate = |a: usize| {
                let w = t.opened.shut.get(&(a, b));
                w.is_some_and(|w| w.gate.is_some())
            };
            within[b] = known[b] && !(k..t.n).any(|a| !bad.contains(&a) && gate(a));
        }
        t.opened.free = Some((first, within));
    }
}

/// The walks to the stops `bad` with every way open; `state` is the world
/// whose shut gates count.
fn shut_walks(
    t: &mut Table,
    sources: &[(MapName, Point, bool)],
    stops: &[Stop],
    plan: &Plan,
    state: &WorldState,
    bad: &[usize],
) {
    let k = usize::from(t.has_start);
    let Some(world) = (plan.world_in)(&plan.all) else {
        return;
    };
    let rows: Vec<(usize, Vec<usize>)> = (0..t.n)
        .filter(|&a| t.row_reason[a].is_none())
        .map(|a| (a, bad.iter().copied().filter(|&b| b != a).collect()))
        .filter(|(_, g): &(usize, Vec<usize>)| !g.is_empty())
        .collect();
    let (found, runs) = spread_rows(
        &world,
        sources,
        stops,
        k,
        &rows,
        Some(state),
        None,
        SHUT_GATE_M,
    );
    t.searches += runs;
    for ((a, goals), row) in rows.iter().zip(found) {
        for (&b, r) in goals.iter().zip(row) {
            let Some(r) = r else { continue };
            let mut needs = Vec::new();
            for g in &r.gates {
                join(&mut needs, opens(g, &plan.unlocks, &|_| true));
            }
            let gate = r.gates.into_iter().next();
            let gate = gate.map(|g| (stops[b - k].map, g));
            let cost = r.cost_m;
            t.opened.shut.insert((*a, b), Shut { cost, gate, needs });
        }
    }
}

type Row = Vec<(usize, Option<Reach>, How)>;

/// One search from `p` to the stops `here` on graph `g` (all on its map).
/// A stop's goals in one search: the stop's index, its goal, its goal
/// without the height, its dungeon entrance's goal and the entrance.
type GoalSlot = (usize, usize, Option<usize>, Option<(usize, Point)>);

fn row_on_map(
    g: &Graph,
    p: Point,
    have_h: bool,
    stops: &[Stop],
    here: &[usize],
    scratch: &mut Scratch,
) -> Result<Row, NoPath> {
    let mut goals: Vec<Goal> = Vec::new();
    // Per stop: its goal, its goal without the height (the ground over or
    // under it), and its dungeon's entrance goal.
    let mut slots: Vec<GoalSlot> = Vec::new();
    let mut entrances: HashMap<String, (usize, Point)> = HashMap::new();
    let start_in = g.dungeon_of_start(&p, have_h).map(|d| d.id.clone());
    let mut far = 0f32;
    for &i in here {
        let s = &stops[i];
        far = far.max(((s.x - p[0]).powi(2) + (s.y - p[1]).powi(2)).sqrt());
        let main = goals.len();
        goals.push(Goal {
            at: [s.x, s.y],
            h: s.h,
        });
        let loose = s.h.map(|_| {
            goals.push(Goal {
                at: [s.x, s.y],
                h: None,
            });
            goals.len() - 1
        });
        let entrance = dungeon_of_target(g, s.dungeon.as_deref(), [s.x, s.y], s.h)
            .filter(|d| start_in.as_deref() != Some(d.id.as_str()))
            .and_then(|d| Some((d.id.clone(), d.entrance?)))
            .map(|(id, e)| {
                *entrances.entry(id).or_insert_with(|| {
                    goals.push(Goal {
                        at: [e[0], e[1]],
                        h: Some(e[2]),
                    });
                    (goals.len() - 1, e)
                })
            });
        slots.push((i, main, loose, entrance));
    }
    let limit = LIMIT_FACTOR * far + LIMIT_EXTRA_M;
    let found = g.distances_with_budget(
        p,
        have_h,
        &goals,
        crate::paths::Budget::Order(limit),
        scratch,
    )?;
    let mut out = Vec::with_capacity(slots.len());
    for (i, main, loose, entrance) in slots {
        let s = &stops[i];
        let on_floor =
            |r: &crate::paths::Reach| s.h.is_none_or(|h| (r.end_h - h).abs() <= OFF_FLOOR_M);
        let (reach, how) = match found[main] {
            Some(r) if on_floor(&r) => (Some(r), How::Walk),
            _ if scratch.limited[main] => (None, How::Budget),
            _ if entrance.is_some_and(|(gi, e)| {
                found[gi].is_some_and(|r| (r.end_h - e[2]).abs() <= OFF_FLOOR_M)
            }) =>
            {
                (None, How::Entrance)
            }
            r if r.or_else(|| loose.and_then(|l| found[l])).is_some() => (None, How::OffFloor),
            _ => (None, How::None),
        };
        out.push((i, reach, how));
    }
    Ok(out)
}

/// One leg of an order: to which stop, how far (none: no way known) and
/// how. A leg that travels to a grace first (stage 60) says so in `warp`;
/// its `m` is then [`WARP_M`] and the walk on from the grace, and `how`
/// that walk's.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    pub index: usize,
    pub m: Option<f32>,
    pub how: How,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warp: Option<Via>,
    /// The guide has no way through yet: a lift has to be called or a door
    /// opened on it first, so its metres are not checked in the live world.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unchecked: bool,
    /// The guide ends its line on the way, at a step something is known to
    /// be in the way of, and says "no way in is known"
    /// ([`crate::navigate::PathInfo::no_way_in`]). The metres are those of
    /// the walk over it, so they are not checked either.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_way_in: bool,
}

/// A stop no walk reaches, and why: "unreachable" (no walk between it
/// and the others), "closed" (the way is closed in the player's world,
/// stage 57: `closed` says what opens it), "no_ground" (no walkable
/// ground known near it), "no_graph" (its map's graph is not built).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Unreachable {
    pub index: usize,
    pub reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<crate::ways::Blocked>,
    /// The first gate shut on the walk with every way open (stage 71), for
    /// [`explain_closed`].
    #[serde(skip)]
    pub gate: Option<(MapName, Gate)>,
}

/// At most this many stops of an order are looked at for a closed way.
const MAX_CLOSED_CHECKS: usize = MAX_ORDER_POINTS;

/// Says which of the stops no walk reaches lie behind a way closed in the
/// player's world (stage 57): each is searched on its map's graph as read
/// (`raw`, every way open) from the start or from a stop reached on its
/// map, and when that walk goes through a closed gate, the reason is
/// "closed" and `closed` what opens it.
pub fn explain_closed(
    out: &mut Ordered,
    raw: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    from: Option<Here>,
    stops: &[Stop],
    state: &crate::ways::WorldState,
) {
    if !state.known {
        return;
    }
    // The gate the table met first on the walk with the fewest shut ones
    // (stage 71); the search below is for tables without it.
    for u in &mut out.unreachable {
        if u.reason == "unreachable"
            && let Some((map, g)) = &u.gate
        {
            u.reason = "closed";
            u.closed = Some(crate::ways::Blocked::of(g, map.as_str(), state));
        }
    }
    let bad: std::collections::HashSet<usize> = out.unreachable.iter().map(|u| u.index).collect();
    for u in out.unreachable.iter_mut().take(MAX_CLOSED_CHECKS) {
        if u.reason != "unreachable" {
            continue;
        }
        let s = &stops[u.index];
        let Some(g) = raw(s.map) else { continue };
        if g.gates().is_empty() {
            continue;
        }
        let start = from
            .filter(|h| h.map == s.map)
            .map(|h| (h.at, h.have_height))
            .or_else(|| {
                out.order
                    .iter()
                    .filter(|&&i| !bad.contains(&i) && stops[i].map == s.map)
                    .map(|&i| (stops[i].point(), stops[i].h.is_some()))
                    .next()
            });
        let Some((at, have_h)) = start else { continue };
        let Ok(f) = g.find_usable(at, have_h, [s.x, s.y], s.h, state) else {
            continue;
        };
        if let Some(b) = g.blocked_on(&f, state) {
            u.reason = "closed";
            u.closed = Some(b);
        }
    }
}

/// The answer to an order request.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Ordered {
    /// Every stop's index, in the order to visit them; those no walk
    /// reaches last.
    pub order: Vec<usize>,
    pub steps: Vec<Step>,
    pub unreachable: Vec<Unreachable>,
    /// Walking length of the order (the legs with a known way), and in
    /// the order given, and in the order a straight-line solver gives
    /// (both of these with the same stops last as the order found, so the
    /// same legs are unknown).
    pub length_m: f32,
    pub given_length_m: f32,
    pub straight_length_m: f32,
    /// Legs without a known way in the order, and in the order given
    /// (the stops no walk reaches are last in both).
    pub unknown_legs: usize,
    pub given_unknown_legs: usize,
    /// Where it starts: "player", "point" or "none" (anywhere).
    pub from: &'static str,
    /// Why the start was dropped, when it was ("start_off_mesh",
    /// "no_graph").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_reason: Option<&'static str>,
    pub searches: usize,
    pub table_ms: f32,
    pub solve_ms: f32,
}

/// The best order of `stops` from `from` (`from_kind` names it in the
/// answer); the first `keep_first` stay first, in their order (the place
/// of the last death).
pub fn order(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    from: Option<Here>,
    from_kind: &'static str,
    stops: &[Stop],
    keep_first: usize,
    budget: Duration,
) -> Ordered {
    order_with(
        graph,
        world,
        from,
        from_kind,
        stops,
        keep_first,
        budget,
        &Warps::default(),
    )
}

/// [`order`] with travel between the graces of `warps` (stage 60).
#[allow(clippy::too_many_arguments)]
pub fn order_with(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    from: Option<Here>,
    from_kind: &'static str,
    stops: &[Stop],
    keep_first: usize,
    budget: Duration,
    warps: &Warps,
) -> Ordered {
    let t = table_with(graph, world, from, stops, warps);
    let mut ordered = order_table(&t, stops, keep_first, budget);
    ordered.from = if t.has_start && ordered.from_reason.is_none() {
        from_kind
    } else {
        "none"
    };
    ordered
}

/// Solve the page's travel and walking comparison on the same complete
/// set of walks. Only the travel answer gets access to the graces.
pub(crate) fn compare_orders(
    mut table: Table,
    from_kind: &'static str,
    stops: &[Stop],
    keep_first: usize,
    budget: Duration,
) -> (Ordered, Option<Ordered>) {
    let walk = table.warp.take().map(|warp| {
        let result = order_table(&table, stops, keep_first, budget / 3);
        table.warp = Some(warp);
        result
    });
    let remaining = if walk.is_some() {
        budget * 2 / 3
    } else {
        budget
    };
    let mut result = order_table(&table, stops, keep_first, remaining);
    if table.has_start && result.from_reason.is_none() {
        result.from = from_kind;
    }
    (result, walk)
}

/// [`order`] on a table made already.
pub fn order_table(t: &Table, stops: &[Stop], keep_first: usize, budget: Duration) -> Ordered {
    let started = Instant::now();
    let k = usize::from(t.has_start);
    let n = stops.len();
    let keep = keep_first.min(n);
    // A start from which nothing at all is known is no start: the order
    // then starts anywhere.
    let mut start = t.has_start.then_some(0);
    let mut from_reason = None;
    let shut = t.opened.start_shut;
    if t.has_start && !shut && (0..n).all(|i| !t.known(0, k + i)) && n > 0 {
        start = None;
        let why = if (k..t.n).any(|a| t.how(0, a) == How::Budget) {
            "budget"
        } else {
            "unreachable"
        };
        from_reason = Some(t.row_reason[0].unwrap_or(why));
    }
    // Where the free part starts: after the kept stops.
    let head = if keep > 0 { Some(k + keep - 1) } else { start };
    let free: Vec<usize> = (keep..n).map(|i| k + i).collect();
    let before: Vec<usize> = (0..keep).map(|i| k + i).collect();
    let reached = match (&t.opened.free, head) {
        (Some((_, within)), None) => within.clone(),
        _ => t.reached(head, &before, &free),
    };
    let (good, mut bad): (Vec<usize>, Vec<usize>) = free.iter().partition(|&&a| reached[a]);
    // Keep a known entrance ahead of isolated stops without inventing
    // any metres or a connection into the chamber beyond that entrance.
    bad.sort_by_key(|&b| !(0..t.n).any(|a| reached[a] && t.how(a, b) == How::Entrance));
    let mut tour_nodes = solve(t, head, &before, &good, started, budget);
    let bad = behind(t, tour_nodes.last().copied().or(head), bad, started, budget);
    tour_nodes.extend(bad.iter().copied());
    let order: Vec<usize> = (0..keep).chain(tour_nodes.iter().map(|&a| a - k)).collect();
    let unreachable = bad
        .iter()
        .map(|&a| Unreachable {
            closed: None,
            index: a - k,
            gate: t.shut_walk(a, &bad).and_then(|w| w.gate.clone()),
            // A stop with no ground near it: none known there.
            reason: match t.row_reason[a] {
                Some("start_off_mesh") => "no_ground",
                None if t.unconfirmed(a) => "budget",
                r => r.unwrap_or("unreachable"),
            },
        })
        .collect();
    let walk = |seq: &[usize]| -> (Vec<Step>, f32, usize) {
        let mut prev = start;
        let mut steps = Vec::with_capacity(seq.len());
        let (mut len, mut unknown) = (0f32, 0usize);
        // The route's graces are lit once the tour reaches them.
        let mut seen = vec![false; t.n];
        if let Some(s) = start {
            seen[s] = true;
        }
        for &i in seq {
            let b = k + i;
            let leg = match prev {
                Some(a) => t.leg(a, b, &|x| seen[x]),
                None => Leg {
                    m: Some(0.0),
                    how: How::Walk,
                    warp: None,
                    unchecked: false,
                    no_way_in: false,
                },
            };
            let m = leg.m;
            match m {
                Some(m) => len += m,
                None => unknown += 1,
            }
            steps.push(Step {
                index: i,
                m,
                how: leg.how,
                warp: leg.warp,
                unchecked: leg.unchecked,
                no_way_in: leg.no_way_in,
            });
            seen[b] = true;
            prev = Some(b);
        }
        // The first stop with no start: nothing walked to it.
        if start.is_none()
            && let Some(s) = steps.first_mut()
        {
            s.m = None;
            s.how = How::Walk;
            s.warp = None;
        }
        (steps, len, unknown)
    };
    let (steps, length_m, unknown_legs) = walk(&order);
    // The list's order to compare with: those reached in it, then the
    // others last, as in the order found (the same legs unknown).
    let given: Vec<usize> = (0..keep)
        .chain(good.iter().map(|&a| a - k))
        .chain(bad.iter().map(|&a| a - k))
        .collect();
    let (_, given_length_m, given_unknown_legs) = walk(&given);
    // The order a straight-line solver would give, walked.
    let straight_cost = |a: usize, b: usize| -> f64 {
        let p = |x: usize| {
            if t.has_start && x == 0 {
                None
            } else {
                Some(&stops[x - k])
            }
        };
        match (p(a), p(b)) {
            (Some(s), Some(u)) => {
                let flat = f64::from(((s.x - u.x).powi(2) + (s.y - u.y).powi(2)).sqrt());
                if s.map == u.map {
                    flat
                } else {
                    flat + NO_WAY_M / 10.0
                }
            }
            // From the start: its leg as walked, or else far.
            _ => t.cost(a, b),
        }
    };
    let mut straight = tour(&straight_cost, head, &good, started, budget);
    straight = (0..keep)
        .map(|i| k + i)
        .chain(straight)
        .chain(bad.iter().copied())
        .collect();
    let straight_order: Vec<usize> = straight.iter().map(|&a| a - k).collect();
    let (_, straight_length_m, _) = walk(&straight_order);
    Ordered {
        order,
        steps,
        unreachable,
        length_m,
        given_length_m,
        straight_length_m,
        unknown_legs,
        given_unknown_legs,
        from: if start.is_some() { "point" } else { "none" },
        from_reason,
        searches: t.searches,
        table_ms: t.millis,
        solve_ms: started.elapsed().as_secs_f32() * 1000.0,
    }
}

/// The tour of `good` after `head` (the kept stops `before` it), never one
/// that costs more than `good` as it stands. With graces the route lights
/// (stage 60), first a tour with those lit now; then the costs of its legs
/// re-evaluated with each such grace lit from its stop on in that tour,
/// solved again; and from the cheapest of these on, each move weighed as
/// the route really lights them ([`timed_tour`]).
fn solve(
    t: &Table,
    head: Option<usize>,
    before: &[usize],
    good: &[usize],
    started: Instant,
    budget: Duration,
) -> Vec<usize> {
    let table = |cost: &dyn Fn(usize, usize) -> f64| -> Vec<f64> {
        (0..t.n * t.n).map(|i| cost(i / t.n, i % t.n)).collect()
    };
    let now = table(&|a, b| t.cost(a, b));
    let cost = |a: usize, b: usize| now[a * t.n + b];
    // Graces the route lights, or dungeons its boss stops free: the
    // second pass knows when the tour reaches them.
    let lit_later = t.warp.as_ref().is_some_and(|w| {
        w.lit_node.iter().flatten().any(|&n| n < t.n) || w.freed_by.iter().any(|f| !f.is_empty())
    });
    let opens = !t.opened.alts.is_empty();
    if good.len() < 2 || !lit_later && !opens {
        let found = tour(&cost, head, good, started, budget);
        let len = |seq: &[usize]| t.tour_cost(head, before, seq);
        // Without a start the first stop is the solver's to choose.
        return if head.is_some() && len(good) + 1e-6 < len(&found) {
            good.to_vec()
        } else {
            found
        };
    }
    let mut from = vec![good.to_vec()];
    if lit_later {
        let first = tour(&cost, head, good, started, budget / 3);
        // Where each node stands in the first tour: the head and kept
        // stops before it all.
        let mut pos = vec![usize::MAX; t.n];
        for &a in before.iter().chain(head.iter()) {
            pos[a] = 0;
        }
        for (p, &a) in first.iter().enumerate() {
            pos[a] = p + 1;
        }
        let lit = table(&|a, b| t.cost_lit(a, b, &|x| pos[x] <= pos[a]));
        let again = |a: usize, b: usize| lit[a * t.n + b];
        from.push(tour(&again, head, good, started, budget * 2 / 3));
        from.push(first);
    }
    timed_tour(t, head, before, good, from, started, budget)
}

/// The stops `bad` no way open now reaches, as they are walked with every
/// way open (stage 71), from `last` on: a boss or a key among them before
/// what it opens. Those without even that walk after them, in the order
/// given.
fn behind(
    t: &Table,
    last: Option<usize>,
    bad: Vec<usize>,
    started: Instant,
    budget: Duration,
) -> Vec<usize> {
    let cost = |a: usize, b: usize| {
        t.opened
            .shut
            .get(&(a, b))
            .map_or(NO_WAY_M, |w| f64::from(w.cost))
    };
    // What each needs of the bosses and keys that are behind too.
    type Needs = Vec<(usize, Vec<usize>)>;
    let (mut left, none): (Needs, Needs) = bad
        .iter()
        .map(|&b| {
            let waits = |u: &usize| {
                let by = &t.opened.by[*u];
                by.iter().all(|x| bad.contains(x)) && !by.contains(&b)
            };
            let needs = t
                .shut_walk(b, &bad)
                .map(|w| w.needs.iter().copied().filter(waits).collect());
            (b, needs)
        })
        .fold((Vec::new(), Vec::new()), |(mut some, mut none), (b, n)| {
            match n {
                Some(n) => some.push((b, n)),
                None => none.push((b, Vec::new())),
            }
            (some, none)
        });
    let mut out: Vec<usize> = Vec::new();
    let mut open = vec![false; t.opened.by.len()];
    while !left.is_empty() {
        let (mut now, later): (Vec<_>, Vec<_>) = left
            .into_iter()
            .partition(|(_, n)| n.iter().all(|&u| open[u]));
        left = later;
        if now.is_empty() {
            now = std::mem::take(&mut left);
        }
        let now: Vec<usize> = now.into_iter().map(|(b, _)| b).collect();
        // At least a little time, also when the tour took all of it.
        let budget = budget.max(started.elapsed() + Duration::from_millis(50));
        let head = out.last().copied().or(last);
        out.extend(tour(&cost, head, &now, started, budget));
        for (u, by) in t.opened.by.iter().enumerate() {
            if by.iter().any(|x| out.contains(x)) {
                open[u] = true;
            }
        }
    }
    out.extend(none.into_iter().map(|(b, _)| b));
    out
}

/// The tour when some ways open on the way (stage 71: the boss's fog, the
/// door a key fits) or graces are lit on it. What a leg costs then depends
/// on what comes before it, so each move is weighed over the whole tour; a
/// bound that takes every way as open leaves out nearly all of them first.
/// `from`: tours to start from, beside its own.
fn timed_tour(
    t: &Table,
    head: Option<usize>,
    before: &[usize],
    good: &[usize],
    mut from: Vec<Vec<usize>>,
    started: Instant,
    budget: Duration,
) -> Vec<usize> {
    const EPS: f64 = 1e-6;
    let n = t.n;
    // The least a leg can cost, whatever came before.
    let mut least = vec![0f64; n * n];
    for a in 0..n {
        for b in 0..n {
            least[a * n + b] = t.cost_lit(a, b, &|_| true);
        }
    }
    let low = |a: Option<usize>, b: Option<usize>| match (a, b) {
        (Some(a), Some(b)) => least[a * n + b],
        _ => 0.0,
    };
    let full = |seq: &[usize]| t.tour_cost(head, before, seq);
    // The nearest open each time, so the first tour keeps the rule; with
    // no start, from the stop that leads to the most.
    let begin = head.is_none().then_some(t.opened.free.as_ref()).flatten();
    let mut seen = vec![false; n];
    for &a in before.iter().chain(head.iter()) {
        seen[a] = true;
    }
    let mut left = good.to_vec();
    let mut best: Vec<usize> = Vec::with_capacity(good.len());
    let mut prev = head;
    while !left.is_empty() {
        let cost = |b: usize| match (prev, begin) {
            (Some(a), _) => t.cost_lit(a, b, &|x| seen[x]),
            (None, Some((first, _))) if b == *first => -1.0,
            _ => 0.0,
        };
        let (j, _) = left
            .iter()
            .enumerate()
            .map(|(j, &b)| (j, cost(b)))
            .fold((0, f64::INFINITY), |m, x| if x.1 < m.1 { x } else { m });
        let b = left.remove(j);
        seen[b] = true;
        best.push(b);
        prev = Some(b);
    }
    let improve = |seq: &mut Vec<usize>, len: &mut f64| {
        let at = |s: &[usize], i: usize| if i == 0 { head } else { Some(s[i - 1]) };
        loop {
            let mut changed = false;
            let m = seq.len();
            // What each leg costs as the tour stands.
            let legs = |s: &[usize]| -> Vec<f64> {
                let mut seen = vec![false; n];
                for &a in before.iter().chain(head.iter()) {
                    seen[a] = true;
                }
                let mut prev = head;
                let mut sum = vec![0.0];
                for &b in s {
                    let c = prev.map_or(0.0, |a| t.cost_lit(a, b, &|x| seen[x]));
                    sum.push(sum.last().unwrap() + c);
                    seen[b] = true;
                    prev = Some(b);
                }
                sum
            };
            let mut sum = legs(seq);
            let mut trial: Vec<usize> = Vec::with_capacity(m);
            // A stretch [i, j) moved to before p, or turned where it is.
            for i in 0..m {
                for j in i + 1..=m {
                    if started.elapsed() > budget {
                        return;
                    }
                    let (a, s0, s1, b) = (at(seq, i), seq[i], seq[j - 1], seq.get(j).copied());
                    let out = sum[i + 1] - sum[i] + b.map_or(0.0, |_| sum[j + 1] - sum[j]);
                    let mut found = false;
                    if j - i > 1 {
                        // Turned: its inner legs may cost more or less.
                        let inner: f64 = seq[i..j]
                            .windows(2)
                            .map(|w| least[w[1] * n + w[0]])
                            .sum::<f64>();
                        let add = low(a, Some(s1)) + low(Some(s0), b) + inner;
                        if add + EPS < out + sum[j] - sum[i + 1] {
                            trial.clone_from(seq);
                            trial[i..j].reverse();
                            let l = full(&trial);
                            if l + EPS < *len {
                                *len = l;
                                std::mem::swap(seq, &mut trial);
                                found = true;
                            }
                        }
                    }
                    if !found && j - i <= 3 {
                        let close = low(a, b);
                        for p in (0..=m).filter(|&p| p < i || p > j) {
                            let (x, y) = (at(seq, p), seq.get(p).copied());
                            let gap = y.map_or(0.0, |_| sum[p + 1] - sum[p]);
                            let inner = sum[j] - sum[i + 1];
                            for turned in [false, true] {
                                let (f, l, inn) = if turned {
                                    let back = seq[i..j]
                                        .windows(2)
                                        .map(|w| least[w[1] * n + w[0]])
                                        .sum::<f64>();
                                    (s1, s0, back)
                                } else {
                                    (s0, s1, 0f64.min(inner))
                                };
                                if turned && j - i == 1 {
                                    continue;
                                }
                                let add = low(x, Some(f)) + low(Some(l), y) + close + inn;
                                if add + EPS >= out + gap + inner {
                                    continue;
                                }
                                trial.clone_from(seq);
                                let mut run: Vec<usize> = trial.drain(i..j).collect();
                                if turned {
                                    run.reverse();
                                }
                                let q = if p > j { p - (j - i) } else { p };
                                trial.splice(q..q, run);
                                let c = full(&trial);
                                if c + EPS < *len {
                                    *len = c;
                                    std::mem::swap(seq, &mut trial);
                                    found = true;
                                    break;
                                }
                            }
                            if found {
                                break;
                            }
                        }
                    }
                    if found {
                        changed = true;
                        sum = legs(seq);
                    }
                }
            }
            if !changed {
                return;
            }
        }
    };
    // The cheapest first: the time may end before the others' turn.
    from.push(best);
    let mut from: Vec<(f64, Vec<usize>)> = from.into_iter().map(|s| (full(&s), s)).collect();
    from.sort_by(|a, b| a.0.total_cmp(&b.0));
    from.dedup();
    for (len, seq) in &mut from {
        improve(seq, len);
    }
    let (mut len, mut best) = from
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or_default();
    // Shaken up and improved again, as in [`heuristic`].
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as usize) % below
    };
    let m = best.len();
    for _ in 0..if m >= 8 { KICKS } else { 0 } {
        if started.elapsed() > budget {
            break;
        }
        let mut cuts = [next(m), next(m), next(m)];
        cuts.sort_unstable();
        let [p, q, r] = cuts;
        if p == q || q == r {
            continue;
        }
        let mut kicked = best[..p].to_vec();
        kicked.extend_from_slice(&best[q..r]);
        kicked.extend_from_slice(&best[p..q]);
        kicked.extend_from_slice(&best[r..]);
        let mut l = full(&kicked);
        improve(&mut kicked, &mut l);
        if l + EPS < len {
            len = l;
            best = kicked;
        }
    }
    best
}

/// Where a free start stands in a tour: every leg from it is free.
const FREE: usize = usize::MAX;

/// The shortest open tour through `nodes` from `head` (or from anywhere)
/// that the heuristics find: the nodes in order, without the head.
pub fn tour(
    cost: &dyn Fn(usize, usize) -> f64,
    head: Option<usize>,
    nodes: &[usize],
    started: Instant,
    budget: Duration,
) -> Vec<usize> {
    if nodes.len() <= EXACT_MAX {
        exact(cost, head, nodes)
    } else {
        heuristic(cost, head, nodes, started, budget)
    }
}

/// Up to this many points the best tour is worked out exactly
/// (Held-Karp: 2^n n² steps).
const EXACT_MAX: usize = 12;
/// Kicks of the iterated local search: each one shakes the tour up
/// (a double bridge at places a fixed sequence picks) and improves it
/// again; kept if shorter.
const KICKS: usize = 80;

/// The best open tour, exactly (few points).
fn exact(cost: &dyn Fn(usize, usize) -> f64, head: Option<usize>, nodes: &[usize]) -> Vec<usize> {
    let n = nodes.len();
    if n < 2 {
        return nodes.to_vec();
    }
    let full = 1usize << n;
    let mut dp = vec![f64::INFINITY; full * n];
    let mut prev = vec![u8::MAX; full * n];
    for j in 0..n {
        dp[(1 << j) * n + j] = head.map_or(0.0, |h| cost(h, nodes[j]));
    }
    for mask in 1..full {
        for last in 0..n {
            let here = dp[mask * n + last];
            if mask & (1 << last) == 0 || !here.is_finite() {
                continue;
            }
            for next in 0..n {
                if mask & (1 << next) != 0 {
                    continue;
                }
                let m2 = mask | (1 << next);
                let v = here + cost(nodes[last], nodes[next]);
                if v < dp[m2 * n + next] {
                    dp[m2 * n + next] = v;
                    prev[m2 * n + next] = last as u8;
                }
            }
        }
    }
    let mask = full - 1;
    let mut last = (0..n)
        .min_by(|&a, &b| dp[mask * n + a].total_cmp(&dp[mask * n + b]))
        .unwrap();
    let mut out = Vec::with_capacity(n);
    let mut m = mask;
    loop {
        out.push(nodes[last]);
        let p = prev[m * n + last];
        m &= !(1 << last);
        if p == u8::MAX {
            break;
        }
        last = p as usize;
    }
    out.reverse();
    out
}

/// Nearest neighbour or cheapest insertion, improved by Or-opt and
/// 2-opt, then by [`KICKS`] rounds of iterated local search.
fn heuristic(
    cost: &dyn Fn(usize, usize) -> f64,
    head: Option<usize>,
    nodes: &[usize],
    started: Instant,
    budget: Duration,
) -> Vec<usize> {
    if nodes.len() < 2 {
        return nodes.to_vec();
    }
    let c = |a: usize, b: usize| {
        if a == FREE || b == FREE {
            0.0
        } else {
            cost(a, b)
        }
    };
    let h = head.unwrap_or(FREE);
    let length = |t: &[usize]| -> f64 { t.windows(2).map(|w| c(w[0], w[1])).sum() };
    // Nearest neighbour.
    let mut nn = vec![h];
    let mut left: Vec<usize> = nodes.to_vec();
    while !left.is_empty() {
        let last = *nn.last().unwrap();
        let (j, _) = left.iter().enumerate().map(|(j, &b)| (j, c(last, b))).fold(
            (0, f64::INFINITY),
            |best, x| if x.1 < best.1 { x } else { best },
        );
        nn.push(left.remove(j));
    }
    // Cheapest insertion: each time the node and slot that add the least.
    let mut ci = vec![h];
    let mut left: Vec<usize> = nodes.to_vec();
    while !left.is_empty() {
        let mut best = (f64::INFINITY, 0, 0);
        for (j, &b) in left.iter().enumerate() {
            for p in 1..=ci.len() {
                let a = ci[p - 1];
                let add = match ci.get(p) {
                    Some(&nx) => c(a, b) + c(b, nx) - c(a, nx),
                    None => c(a, b),
                };
                if add < best.0 {
                    best = (add, j, p);
                }
            }
        }
        let b = left.remove(best.1);
        ci.insert(best.2, b);
    }
    let mut t = if length(&ci) < length(&nn) { ci } else { nn };
    improve(&mut t, &c, started, budget);
    // Iterated local search: a double bridge (three cuts, the middle
    // pieces swapped) at places a fixed sequence picks, improved again.
    let mut best_len = length(&t);
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as usize) % below
    };
    let n = t.len();
    if n >= 8 {
        for _ in 0..KICKS {
            if started.elapsed() > budget {
                break;
            }
            let mut cuts = [1 + next(n - 1), 1 + next(n - 1), 1 + next(n - 1)];
            cuts.sort_unstable();
            let [p, q, r] = cuts;
            if p == q || q == r {
                continue;
            }
            let mut k: Vec<usize> = t[..p].to_vec();
            k.extend_from_slice(&t[q..r]);
            k.extend_from_slice(&t[p..q]);
            k.extend_from_slice(&t[r..]);
            improve(&mut k, &c, started, budget);
            let l = length(&k);
            if l + 1e-6 < best_len {
                best_len = l;
                t = k;
            }
        }
    }
    t.remove(0);
    t
}

/// Or-opt and 2-opt until neither shortens the tour (`t[0]` stays first).
/// Each run and each start of a stretch takes its best move at once.
fn improve(
    t: &mut Vec<usize>,
    c: &dyn Fn(usize, usize) -> f64,
    started: Instant,
    budget: Duration,
) {
    const EPS: f64 = 1e-6;
    let n = t.len();
    loop {
        if started.elapsed() > budget {
            return;
        }
        let mut changed = false;
        // Or-opt: a run of 1 to 3 moved elsewhere, as it is or turned.
        for len in 1..=3usize {
            let mut i = 1;
            while i + len - 1 < n {
                let j = i + len - 1; // the run t[i..=j]
                let (a, s0, s1) = (t[i - 1], t[i], t[j]);
                let after = t.get(j + 1).copied();
                let inner_fwd: f64 = (i..j).map(|x| c(t[x], t[x + 1])).sum();
                let inner_back: f64 = (i..j).map(|x| c(t[x + 1], t[x])).sum();
                let removed = c(a, s0) + after.map_or(0.0, |b| c(s1, b)) + inner_fwd
                    - after.map_or(0.0, |b| c(a, b));
                let mut best = (EPS, 0, false);
                // Put it between t[p - 1] and t[p], outside the run.
                for p in 1..=n {
                    if p >= i && p <= j + 1 {
                        continue;
                    }
                    let x = t[p - 1];
                    let y = t.get(p).copied();
                    let gap = y.map_or(0.0, |y| c(x, y));
                    for turned in [false, true] {
                        if turned && len == 1 {
                            continue;
                        }
                        let (first, last, inner) = if turned {
                            (s1, s0, inner_back)
                        } else {
                            (s0, s1, inner_fwd)
                        };
                        let added = c(x, first) + inner + y.map_or(0.0, |y| c(last, y)) - gap;
                        if removed - added > best.0 {
                            best = (removed - added, p, turned);
                        }
                    }
                }
                if best.0 > EPS {
                    let (_, p, turned) = best;
                    let mut run: Vec<usize> = t.drain(i..=j).collect();
                    if turned {
                        run.reverse();
                    }
                    let at = if p > j { p - len } else { p };
                    for (o, v) in run.into_iter().enumerate() {
                        t.insert(at + o, v);
                    }
                    changed = true;
                }
                i += 1;
            }
        }
        // 2-opt: t[i..=j] turned round, its legs walked the other way.
        let mut fwd = vec![0f64; n];
        let mut back = vec![0f64; n];
        let sums = |t: &[usize], fwd: &mut [f64], back: &mut [f64]| {
            for x in 1..n {
                fwd[x] = fwd[x - 1] + c(t[x - 1], t[x]);
                back[x] = back[x - 1] + c(t[x], t[x - 1]);
            }
        };
        sums(t, &mut fwd, &mut back);
        for i in 1..n {
            let mut best = (EPS, 0);
            for j in i + 1..n {
                let a = t[i - 1];
                let after = t.get(j + 1).copied();
                let old = c(a, t[i]) + (fwd[j] - fwd[i]) + after.map_or(0.0, |b| c(t[j], b));
                let new = c(a, t[j]) + (back[j] - back[i]) + after.map_or(0.0, |b| c(t[i], b));
                if old - new > best.0 {
                    best = (old - new, j);
                }
            }
            if best.0 > EPS {
                t[i..=best.1].reverse();
                sums(t, &mut fwd, &mut back);
                changed = true;
            }
        }
        if !changed {
            return;
        }
    }
}

/// Where a new waypoint goes (cheapest insertion).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Inserted {
    /// Before which of the route's stops it goes (their count: at the
    /// end); none when the distances are not known (then at the end).
    pub at: Option<usize>,
    /// Extra metres there, clamped to zero for a net saving.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added_m: Option<f32>,
    /// What it would add at the end, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_end_m: Option<f32>,
    /// Why it was not put in its best place ("no_graph", "unreachable",
    /// "start_off_mesh").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    pub from: &'static str,
    pub millis: f32,
    /// With travel (stage 62): the leg to the new waypoint travels to a
    /// lit grace first (`travel_in`), and the leg from it to the stop
    /// after it (`travel_on`). Absent without travel, so the answer is
    /// then today's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub travel_in: Option<Via>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub travel_on: Option<Via>,
    /// Newly available travel on later legs, by original route destination index.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub travel_later: Vec<(usize, Via)>,
}

/// Where `new` adds the least walking among `route` (the waypoints still
/// ahead, in order), from `from` (the player) when given: between two of
/// them, between the player and the first, or after the last. The first
/// `keep_first` stay before it (the place of the last death).
pub fn insert(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    from: Option<Here>,
    route: &[Stop],
    keep_first: usize,
    new: &Stop,
) -> Inserted {
    insert_with(
        graph,
        world,
        None,
        from,
        route,
        keep_first,
        new,
        &Warps::default(),
    )
}

/// [`insert`] with travel between the graces of `warps` (stage 62): each
/// leg costs what it costs in [`order_with`], the walk or a travel to a
/// lit grace and the walk on, whichever is less. The new stop is stop
/// `route.len()` of `warps` (its `lit_at`, its `beaten_at`). `fill` is the
/// world of a plan, for the legs the live `world` has no way for, as in
/// [`table_planned`].
#[allow(clippy::too_many_arguments)]
pub fn insert_with(
    graph: &mut dyn FnMut(MapName) -> Option<Arc<Graph>>,
    world: Option<&World>,
    fill: Option<&World>,
    from: Option<Here>,
    route: &[Stop],
    keep_first: usize,
    new: &Stop,
    warps: &Warps,
) -> Inserted {
    let started = Instant::now();
    let mut stops = route.to_vec();
    stops.push(new.clone());
    let t = table_filled(graph, world, fill, from, &stops, warps);
    let mut out = insert_table(&t, route.len(), keep_first);
    out.millis = started.elapsed().as_secs_f32() * 1000.0;
    out
}

/// [`insert`] on a table made already: the route's stops are 0..len,
/// the new one is stop `len`. The legs cost as in [`order_table`]'s walk
/// (the walk or the travel, whichever the solver finds cheaper; travel
/// counted as [`WARP_M`]), the route's graces lit and its boss stops beaten
/// from their stop on, including later legs.
pub fn insert_table(t: &Table, len: usize, keep_first: usize) -> Inserted {
    let k = usize::from(t.has_start);
    let new = k + len;
    let from = if t.has_start { "player" } else { "none" };
    let none = |reason| Inserted {
        at: None,
        added_m: None,
        at_end_m: None,
        reason: Some(reason),
        from,
        millis: 0.0,
        travel_in: None,
        travel_on: None,
        travel_later: Vec::new(),
    };
    if len == 0 {
        return Inserted {
            at: Some(0),
            reason: None,
            ..none("")
        };
    }
    // Where each node stands, the new one between slots `p - 1` and `p`:
    // twice the route position, the new stop's odd.
    let rank = |p: usize, x: usize| -> usize {
        match x {
            x if x == new => 2 * p + 1,
            x if t.has_start && x == 0 => 0,
            x => 2 * (x - k + 1),
        }
    };
    let leg = |p: usize, a: usize, b: usize| t.leg(a, b, &|x| rank(p, x) <= rank(p, a));
    // Nothing known from or to the new point: the graph is missing, or no
    // walk reaches it. A travel to it from anywhere, the route's graces all
    // lit, counts (a travel out of it does not: nothing would reach it).
    let known_new = (0..t.n).any(|a| {
        a != new
            && (t.get(a, new).is_some()
                || t.get(new, a).is_some()
                || t.warp_leg(a, new, &|_| true).is_some())
    });
    if !known_new {
        let why = if t.unconfirmed(new) {
            "budget"
        } else {
            "unreachable"
        };
        return none(t.row_reason[new].unwrap_or(why));
    }
    let prev = |p: usize| -> Option<usize> {
        if p == 0 {
            t.has_start.then_some(0)
        } else {
            Some(k + p - 1)
        }
    };
    let cost = |p: usize, a: usize, b: usize| t.cost_lit(a, b, &|x| rank(p, x) <= rank(p, a));
    let at_end = leg(len, k + len - 1, new).m;
    // An unchanged edge i -> i+1 sees the new unlock exactly when
    // p <= i. Compare it once with and without the unlock, then sum
    // backwards. An unknown old distance supplies no measurable saving.
    let mut later = Vec::new();
    // Rank by solver cost (including unreachable and drop penalties).
    // Keep a separate distance change for the API.
    let mut delta = vec![(0.0, 0.0); len + 1];
    for i in (keep_first.min(len)..len - 1).rev() {
        let a = k + i;
        let (old, now) = (leg(len, a, a + 1), leg(0, a, a + 1));
        delta[i] = delta[i + 1];
        delta[i].0 += cost(0, a, a + 1) - cost(len, a, a + 1);
        if let Some(via) = now.warp.filter(|v| Some(v) != old.warp.as_ref()) {
            later.push((i + 1, via));
            if let (Some(old), Some(now)) = (old.m, now.m) {
                delta[i].1 += f64::from(now) - f64::from(old);
            }
        }
    }
    later.reverse();
    let mut best = None;
    for (p, (later_cost, later_m)) in delta.into_iter().enumerate().skip(keep_first.min(len)) {
        let a = prev(p);
        let b = (p < len).then_some(k + p);
        let (into, via_in) = match a {
            Some(a) => {
                let l = leg(p, a, new);
                (l.m.map(f64::from), l.warp)
            }
            None => (Some(0.0), None),
        };
        let (on, via_on) = match b {
            Some(b) => {
                let l = leg(p, new, b);
                (l.m.map(f64::from), l.warp)
            }
            None => (Some(0.0), None),
        };
        let (Some(into), Some(on)) = (into, on) else {
            continue;
        };
        // The leg it breaks, as the route has it (the new stop not there).
        let was = match (a, b) {
            (Some(a), Some(b)) => leg(len + 1, a, b).m.map_or(0.0, f64::from),
            _ => 0.0,
        };
        let score = a.map_or(0., |a| cost(p, a, new)) + b.map_or(0., |b| cost(p, new, b))
            - a.zip(b).map_or(0., |(a, b)| cost(len, a, b))
            + later_cost;
        if best
            .as_ref()
            .is_none_or(|(old, _, _, _, _)| score < old + SAME_SLOT_M)
        {
            best = Some((score, into + on - was + later_m, p, via_in, via_on));
        }
    }
    match best {
        Some((_, m, p, travel_in, travel_on)) => Inserted {
            at: Some(p),
            added_m: Some(m.max(0.0) as f32),
            at_end_m: at_end,
            reason: None,
            from,
            millis: 0.0,
            travel_in,
            travel_on,
            travel_later: later.into_iter().filter(|(dest, _)| *dest > p).collect(),
        },
        None => none("unreachable"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::GraphBuilder;

    /// A matrix as a cost function (row = from).
    fn matrix(m: &[Vec<f64>]) -> impl Fn(usize, usize) -> f64 + '_ {
        move |a, b| m[a][b]
    }

    fn length(cost: &dyn Fn(usize, usize) -> f64, head: Option<usize>, t: &[usize]) -> f64 {
        let mut prev = head;
        let mut sum = 0.0;
        for &b in t {
            if let Some(a) = prev {
                sum += cost(a, b);
            }
            prev = Some(b);
        }
        sum
    }

    /// Every open tour from `head` through `nodes` (small sets only).
    fn brute(cost: &dyn Fn(usize, usize) -> f64, head: Option<usize>, nodes: &[usize]) -> f64 {
        fn go(
            cost: &dyn Fn(usize, usize) -> f64,
            prev: Option<usize>,
            left: &mut Vec<usize>,
            sofar: f64,
            best: &mut f64,
        ) {
            if left.is_empty() {
                *best = best.min(sofar);
                return;
            }
            for i in 0..left.len() {
                let b = left.remove(i);
                let add = prev.map_or(0.0, |a| cost(a, b));
                go(cost, Some(b), left, sofar + add, best);
                left.insert(i, b);
            }
        }
        let mut best = f64::INFINITY;
        go(cost, head, &mut nodes.to_vec(), 0.0, &mut best);
        best
    }

    /// No limit in practice, also on a busy machine: what is found within
    /// a time would differ from run to run.
    fn far() -> Duration {
        Duration::from_secs(60)
    }

    #[test]
    fn points_on_a_line_are_walked_end_to_end() {
        // Start at 0, points at 5, 1, 3, 4, 2 on a line: 1, 2, 3, 4, 5.
        let pos = [0.0, 5.0, 1.0, 3.0, 4.0, 2.0];
        let m: Vec<Vec<f64>> = pos
            .iter()
            .map(|a| pos.iter().map(|b| f64::abs(a - b)).collect())
            .collect();
        let t = tour(
            &matrix(&m),
            Some(0),
            &[1, 2, 3, 4, 5],
            Instant::now(),
            far(),
        );
        assert_eq!(t, vec![2, 5, 3, 4, 1]);
    }

    #[test]
    fn small_sets_find_the_best_tour() {
        // Made-up asymmetric costs, seeded the same every run.
        let mut seed = 7u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % 1000) as f64 + 1.0
        };
        for _ in 0..30 {
            let n = 8;
            let m: Vec<Vec<f64>> = (0..n).map(|_| (0..n).map(|_| rnd()).collect()).collect();
            let cost = matrix(&m);
            let nodes: Vec<usize> = (1..n).collect();
            let t = tour(&cost, Some(0), &nodes, Instant::now(), far());
            let mut sorted = t.clone();
            sorted.sort();
            assert_eq!(sorted, nodes, "every node once");
            let best = brute(&cost, Some(0), &nodes);
            let got = length(&cost, Some(0), &t);
            // Few points: the best one, exactly.
            assert!((got - best).abs() < 1e-6, "{got} vs best {best}");
        }
    }

    #[test]
    fn the_heuristic_comes_near_the_best_on_walking_like_costs() {
        // Points on a plane; each leg its straight line, longer by a
        // made-up detour one way (drops, stairs round): asymmetric but
        // near what walking gives.
        let mut seed = 5u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % 1000) as f64
        };
        let mut worst = 1.0f64;
        for _ in 0..30 {
            let n = 11;
            let pts: Vec<(f64, f64)> = (0..n).map(|_| (rnd(), rnd())).collect();
            let m: Vec<Vec<f64>> = (0..n)
                .map(|i| {
                    (0..n)
                        .map(|j| {
                            let d = ((pts[i].0 - pts[j].0).powi(2) + (pts[i].1 - pts[j].1).powi(2))
                                .sqrt();
                            if i < j { d * (1.0 + rnd() / 2000.0) } else { d }
                        })
                        .collect()
                })
                .collect();
            let cost = matrix(&m);
            let nodes: Vec<usize> = (1..n).collect();
            let best = length(&cost, Some(0), &exact(&cost, Some(0), &nodes));
            let got = length(
                &cost,
                Some(0),
                &heuristic(&cost, Some(0), &nodes, Instant::now(), far()),
            );
            worst = worst.max(got / best);
        }
        // Within 3 % of the best on every one of them.
        assert!(worst <= 1.03, "worst {worst}");
    }

    #[test]
    fn a_one_way_drop_is_taken_down_not_up() {
        // A tower: top (1), middle (2), bottom (3). Down is a drop (10 m
        // each), up is the long stairs round (200 m each). From the top,
        // the best is down, down; the reverse order costs the stairs.
        let m = vec![
            vec![0.0, 5.0, 205.0, 405.0],
            vec![5.0, 0.0, 10.0, 20.0],
            vec![205.0, 200.0, 0.0, 10.0],
            vec![405.0, 400.0, 200.0, 0.0],
        ];
        let t = tour(&matrix(&m), Some(0), &[3, 2, 1], Instant::now(), far());
        assert_eq!(t, vec![1, 2, 3]);
    }

    #[test]
    fn a_free_start_starts_where_it_is_best() {
        // Points on a line, no start: from one end to the other.
        let pos = [3.0, 0.0, 2.0, 1.0, 4.0];
        let m: Vec<Vec<f64>> = pos
            .iter()
            .map(|a| pos.iter().map(|b| f64::abs(a - b)).collect())
            .collect();
        let t = tour(&matrix(&m), None, &[0, 1, 2, 3, 4], Instant::now(), far());
        let len = length(&matrix(&m), None, &t);
        assert_eq!(len, 4.0, "{t:?}");
    }

    #[test]
    fn the_same_input_gives_the_same_order() {
        let mut seed = 11u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % 10_000) as f64
        };
        let n = 60;
        let pts: Vec<(f64, f64)> = (0..n).map(|_| (rnd(), rnd())).collect();
        let m: Vec<Vec<f64>> = pts
            .iter()
            .map(|a| {
                pts.iter()
                    .map(|b| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt())
                    .collect()
            })
            .collect();
        let nodes: Vec<usize> = (1..n).collect();
        let a = tour(&matrix(&m), Some(0), &nodes, Instant::now(), far());
        let b = tour(&matrix(&m), Some(0), &nodes, Instant::now(), far());
        assert_eq!(a, b);
    }

    #[test]
    fn more_points_get_more_time() {
        assert_eq!(solve_budget(20), SOLVE_BUDGET);
        assert_eq!(solve_budget(150), SOLVE_BUDGET);
        assert_eq!(solve_budget(300), SOLVE_BUDGET * 2);
    }

    #[test]
    fn a_large_set_is_ordered_within_the_budget() {
        // 500 points on a 2 km square, with one-way shortcuts: well under
        // the budget, and no worse than nearest neighbour alone.
        let mut seed = 3u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % 2000) as f64
        };
        let n = MAX_ORDER_POINTS + 1;
        let pts: Vec<(f64, f64)> = (0..n).map(|_| (rnd(), rnd())).collect();
        let m: Vec<Vec<f64>> = pts
            .iter()
            .enumerate()
            .map(|(i, a)| {
                pts.iter()
                    .enumerate()
                    .map(|(j, b)| {
                        let d = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                        if (i + j) % 7 == 0 && i > j {
                            d * 0.3
                        } else {
                            d * 1.2
                        }
                    })
                    .collect()
            })
            .collect();
        let nodes: Vec<usize> = (1..n).collect();
        let started = Instant::now();
        let t = tour(&matrix(&m), Some(0), &nodes, started, solve_budget(n));
        let took = started.elapsed();
        // The budget holds.
        let most = solve_budget(n) + Duration::from_millis(300);
        assert!(took < most, "took {took:?}");
        assert_eq!(t.len(), nodes.len());
        // Nearest neighbour alone, for the comparison.
        let mut nn = vec![0];
        let mut left = nodes.clone();
        while !left.is_empty() {
            let last = *nn.last().unwrap();
            let j = (0..left.len())
                .min_by(|&x, &y| m[last][left[x]].total_cmp(&m[last][left[y]]))
                .unwrap();
            nn.push(left.remove(j));
        }
        nn.remove(0);
        let cost = matrix(&m);
        assert!(length(&cost, Some(0), &t) <= length(&cost, Some(0), &nn));
    }

    /// A made-up castle: a courtyard (open ground at height 0, 10 by 10
    /// nodes, 8 m apart), a tower floor 30 m up reached by stairs at its
    /// west end, and from its east end a drop back to the courtyard (one
    /// way). An island no walk reaches lies apart.
    fn castle() -> Graph {
        let mut b = GraphBuilder::default();
        let mut yard = vec![vec![0u32; 10]; 10];
        for (j, row) in yard.iter_mut().enumerate() {
            for (i, n) in row.iter_mut().enumerate() {
                *n = b.add_node([1000.0 + 8.0 * i as f32, 1000.0 + 8.0 * j as f32, 0.0]);
            }
        }
        for j in 0..10 {
            for i in 0..10 {
                if i + 1 < 10 {
                    b.add_two_way(yard[j][i], yard[j][i + 1]);
                }
                if j + 1 < 10 {
                    b.add_two_way(yard[j][i], yard[j + 1][i]);
                }
            }
        }
        // The tower floor: a row at height 30 over the courtyard's north
        // side, from x 1000 to 1072.
        let floor: Vec<u32> = (0..10)
            .map(|i| b.add_node([1000.0 + 8.0 * i as f32, 990.0, 30.0]))
            .collect();
        for w in floor.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        // Stairs at the west end: a ramp of 6 nodes from the courtyard's
        // corner, two way.
        let mut prev = yard[0][0];
        for s in 1..=5 {
            let n = b.add_node([
                990.0 - 4.0 * s as f32,
                1000.0 - 2.0 * s as f32,
                6.0 * s as f32,
            ]);
            b.add_two_way(prev, n);
            prev = n;
        }
        b.add_two_way(prev, floor[0]);
        // The drop at the east end: down only.
        b.add_edge(floor[9], yard[0][9]);
        // The island.
        let a = b.add_node([1500.0, 1500.0, 0.0]);
        let c = b.add_node([1508.0, 1500.0, 0.0]);
        b.add_two_way(a, c);
        b.finish(MapName::Overworld)
    }

    fn stop(x: f32, y: f32, h: f32) -> Stop {
        Stop {
            map: MapName::Overworld,
            x,
            y,
            h: Some(h),
            dungeon: None,
        }
    }

    fn here(x: f32, y: f32, h: f32) -> Here {
        Here {
            map: MapName::Overworld,
            at: [x, y, h],
            have_height: true,
        }
    }

    #[test]
    #[ignore = "set CODEX_GATE_FIXTURE to the calibrated stock paths directory"]
    fn best_order_keeps_the_world_walk_to_the_rampart() {
        use crate::paths::{Link, LinkEnd, LinkKind};
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_GATE_FIXTURE").unwrap().into()));
        let map = MapName::Overworld;
        let rampart = graphs.get(map, &|_| {}).unwrap();
        // Enter from another map so only the world search can supply this walk.
        let mut g = GraphBuilder::default();
        let at = [0., 0., 0.];
        g.add_node(at);
        let other = MapName::Underground;
        let start = Arc::new(g.finish(other));
        let world = World::new(
            vec![start.clone(), rampart.clone()],
            &[Link {
                kind: LinkKind::Lift,
                from: LinkEnd { map: other, at },
                to: LinkEnd {
                    map,
                    at: [3091., 6719.25, 372.],
                },
                two_way: false,
                entity: 12,
                needs: None,
                gate: None,
                name: None,
                doubtful: false,
            }],
        );
        let mut get = |m| {
            Some(if m == map {
                rampart.clone()
            } else {
                start.clone()
            })
        };
        let from = Here {
            map: other,
            at,
            have_height: true,
        };
        let stops = [stop(3092.5, 6715.25, 372.)];
        let t = table(&mut get, Some(&world), Some(from), &stops);
        assert_eq!(t.how(0, 1), How::Across);
        assert!(t.get(0, 1).is_some());
    }

    #[test]
    fn a_same_map_lift_counts_only_its_walk_on_each_side() {
        use crate::paths::{GraphBuilder, Link, LinkEnd, LinkKind};
        let map = MapName::Overworld;
        let mut g = GraphBuilder::default();
        let [a, b, c, d] = [[0., 0., 0.], [8., 0., 0.], [8., 0., 60.], [16., 0., 60.]];
        for p in [a, b, c, d] {
            g.add_node(p);
        }
        g.add_two_way(0, 1);
        g.add_two_way(2, 3);
        let g = Arc::new(g.finish(map));
        let world = World::new(
            vec![g.clone()],
            &[Link {
                kind: LinkKind::Lift,
                from: LinkEnd { map, at: b },
                to: LinkEnd { map, at: c },
                two_way: true,
                entity: 12,
                needs: None,
                gate: None,
                name: None,
                doubtful: false,
            }],
        );
        let stops = [stop(0., 0., 0.), stop(16., 0., 60.)];
        let mut get = |_| Some(g.clone());
        let t = table(&mut get, Some(&world), None, &stops);
        for (i, j) in [(0, 1), (1, 0)] {
            assert_eq!(t.how(i, j), How::Across);
            assert_eq!(t.get(i, j), Some(16.));
            assert!(t.cost(i, j) > 16.);
        }
        let mut limited = table(&mut get, None, None, &stops);
        let sources = [(map, a, true), (map, d, true)];
        resolve_world(&mut limited, &sources, &stops, &world);
        assert_eq!(limited.get(1, 0), Some(16.));
    }

    /// Stage 71: a boss among the stops opens its fog once it is reached;
    /// what lies behind a gate nothing opens goes last, in walking order
    /// and with the gate named.
    #[test]
    fn a_stop_behind_a_step_the_guide_refuses_keeps_its_place_and_says_so() {
        use crate::paths::GraphBuilder;
        let map = MapName::Overworld;
        let mut g = GraphBuilder::default();
        for i in 0..4 {
            g.add_node([10. * i as f32, 0., 0.]);
        }
        for i in 0..3 {
            g.add_two_way(i, i + 1);
        }
        let mut g = g.finish(map);
        g.set_leaps(&[(1, 2, OBSTRUCTION_COST_M)]);
        let g = Arc::new(g);
        let world = World::new(vec![g.clone()], &[]);
        let from = Here {
            map,
            at: [0., 0., 0.],
            have_height: true,
        };
        let stops = [stop(30., 0., 0.), stop(10., 0., 0.)];
        let mut get = |_| Some(g.clone());
        let t = table_with(
            &mut get,
            Some(&world),
            Some(from),
            &stops,
            &Warps::default(),
        );
        let o = order_table(&t, &stops, 0, SOLVE_BUDGET);
        assert_eq!(o.order, [1, 0]);
        assert!(o.unreachable.is_empty());
        let legs: Vec<_> = o.steps.iter().map(|s| (s.m, s.no_way_in)).collect();
        // The walk's own metres, not what the step costs the search.
        assert_eq!(legs, [(Some(10.), false), (Some(20.), true)]);
    }

    #[test]
    fn a_boss_stop_opens_the_way_behind_it() {
        use crate::paths::{GraphBuilder, Link};
        use crate::plan::{BossStops, Planner};
        use crate::ways::{GateKind, GateTable};
        let map = MapName::Overworld;
        let mut g = GraphBuilder::default();
        // A way along x from 0 to 190: the boss stands at 50, its fog at
        // 65 and a door for good at 125. A side way leads to y = 40.
        for i in 0..20 {
            g.add_node([10. * i as f32, 0., 0.]);
        }
        for i in 0..19 {
            g.add_two_way(i, i + 1);
        }
        let side: Vec<u32> = (1..5)
            .map(|i| g.add_node([0., 10. * i as f32, 0.]))
            .collect();
        g.add_two_way(0, side[0]);
        for w in side.windows(2) {
            g.add_two_way(w[0], w[1]);
        }
        let gate = |id, kind, x: f32, flag, boss| Gate {
            every: false,
            unless: Vec::new(),
            during: Vec::new(),
            id,
            kind,
            flags: vec![flag],
            item: None,
            also: vec![],
            at: [x, 0., 0.],
            front: None,
            lever: None,
            boss,
            area: None,
            text: String::new(),
            source: "test".into(),
            hand: false,
            free: false,
            lift: None,
        };
        g.set_gates(GateTable {
            gates: vec![
                gate(1, GateKind::Boss, 65., 500, Some([50., 0., 0.])),
                gate(2, GateKind::Event, 125., 600, None),
            ],
            edges: vec![(6, 7, 0), (7, 6, 0), (12, 13, 1), (13, 12, 1)],
            nodes: vec![],
        });
        let planner = Planner::new(vec![Arc::new(g.finish(map))], Vec::<Link>::new());
        let now = planner.now(&WorldState::observed());
        let run_from = |stops: &[Stop], boss: usize, from: Option<Here>| {
            let bosses = [BossStops {
                map,
                at: [50., 0., 0.],
                stops: vec![boss],
            }];
            let world_in = |s: &WorldState| Some(planner.world_in(s));
            let world = planner.world_in(&now);
            let plan = Plan {
                world_in: &world_in,
                live: now.clone(),
                now: now.clone(),
                all: planner.all(&now),
                unlocks: planner.unlocks(&now, &bosses, &[]),
            };
            let mut graph = |m| world.graph_shared(m);
            let t = table_planned(
                &mut graph,
                Some(&*world),
                from,
                stops,
                &Warps::default(),
                Some(&plan),
            );
            let mut o = order_table(&t, stops, 0, far());
            explain_closed(&mut o, &mut |_| None, from, stops, &now);
            o
        };
        let run = |stops: &[Stop], boss| run_from(stops, boss, Some(here(0., 0., 0.)));
        // Behind the door (far, near), behind the fog, the boss, the side.
        let stops = [
            stop(170., 0., 0.),
            stop(140., 0., 0.),
            stop(90., 0., 0.),
            stop(50., 0., 0.),
            stop(0., 40., 0.),
        ];
        let o = run(&stops, 3);
        assert_eq!(o.order, vec![4, 3, 2, 1, 0]);
        assert_eq!(o.steps[2].m, Some(40.));
        let last: Vec<_> = o
            .unreachable
            .iter()
            .map(|u| (u.index, u.reason, u.closed.as_ref().map(|c| c.id)))
            .collect();
        assert_eq!(last, vec![(1, "closed", Some(2)), (0, "closed", Some(2))]);
        // Without the boss among the stops its fog stays shut.
        let some = [&stops[..3], &stops[4..]].concat();
        let o = run(&some, 9);
        assert_eq!(o.unreachable.len(), 3);
        assert!(o.unreachable.iter().all(|u| u.reason == "closed"));
        assert_eq!(o.order, vec![3, 2, 1, 0]);

        let closed = |o: &Ordered| -> Vec<(usize, Option<u32>)> {
            o.unreachable
                .iter()
                .map(|u| (u.index, u.closed.as_ref().map(|c| c.id)))
                .collect()
        };
        // With no start the tour begins at the boss its own fog shuts in.
        let o = run_from(
            &[stop(90., 0., 0.), stop(100., 0., 0.), stop(50., 0., 0.)],
            2,
            None,
        );
        assert_eq!((o.order, o.unknown_legs), (vec![2, 0, 1], 0));
        assert!(o.unreachable.is_empty());
        // Not the boss: the side with more stops, the rest behind its gate.
        let some = [stop(90., 0., 0.), stop(0., 40., 0.), stop(10., 0., 0.)];
        let o = run_from(&some, 9, None);
        assert_eq!(closed(&o), vec![(0, Some(1))]);
        assert_eq!(o.order[2], 0);
        // Every way from the start is shut: it stays the start, and each
        // stop says what is shut.
        let some = [stop(170., 0., 0.), stop(140., 0., 0.)];
        let o = run(&some, 9);
        assert_eq!((o.from, o.from_reason, o.unknown_legs), ("point", None, 1));
        assert_eq!(closed(&o), vec![(1, Some(1)), (0, Some(1))]);
    }

    /// Stage 71: more than 64 bosses open something; the last counts too.
    /// The way behind a beaten boss is taken for its price: a little longer
    /// than the leap known before, but a clean walk.
    #[test]
    fn a_boss_opens_a_clean_way_beside_a_bad_step() {
        use crate::plan::{BossStops, Planner};
        use crate::ways::{GateKind, GateTable};
        let map = MapName::Overworld;
        let mut g = GraphBuilder::default();
        // The boss at 100, the goal at 200; round by y = 100 stands the fog.
        for [x, y] in [[0., 0.], [100., 0.], [200., 0.], [100., 100.], [200., 100.]] {
            g.add_node([x, y, 0.]);
        }
        for (a, b) in [(0, 1), (1, 2), (1, 3), (3, 4), (4, 2)] {
            g.add_two_way(a, b);
        }
        let fog = Gate {
            flags: vec![500],
            boss: Some([100., 0., 0.]),
            ..Gate::transition(GateKind::Boss, 1, [150., 100., 0.], "test".into())
        };
        g.set_gates(GateTable {
            gates: vec![fog],
            edges: vec![(3, 4, 0), (4, 3, 0)],
            nodes: vec![],
        });
        let mut raw = g.finish(map);
        raw.set_leaps(&[(1, 2, 5000.), (2, 1, 5000.)]);
        let planner = Planner::new(vec![Arc::new(raw)], vec![]);
        let now = planner.now(&WorldState::observed());
        let stops = [stop(100., 0., 0.), stop(200., 0., 0.)];
        let bosses = [BossStops {
            map,
            at: [100., 0., 0.],
            stops: vec![0],
        }];
        let world_in = |s: &WorldState| Some(planner.world_in(s));
        let plan = Plan {
            world_in: &world_in,
            live: now.clone(),
            now: now.clone(),
            all: planner.all(&now),
            unlocks: planner.unlocks(&now, &bosses, &[]),
        };
        let world = planner.world_in(&now);
        let t = table_planned(
            &mut |m| world.graph_shared(m),
            Some(&*world),
            Some(here(0., 0., 0.)),
            &stops,
            &Warps::default(),
            Some(&plan),
        );
        let o = order_table(&t, &stops, 0, far());
        assert_eq!(o.order, [0, 1]);
        assert_eq!(o.steps[1].m, Some(300.));
    }

    #[test]
    fn a_route_may_have_any_number_of_unlocks() {
        use crate::paths::{GraphBuilder, Link};
        use crate::plan::{BossStops, Planner};
        use crate::ways::{GateKind, GateTable};
        const N: usize = 70;
        let map = MapName::Overworld;
        let mut g = GraphBuilder::default();
        for i in 0..=N + 1 {
            g.add_node([20. * i as f32, 0., 0.]);
        }
        for i in 0..=N as u32 {
            g.add_two_way(i, i + 1);
        }
        // Each boss stands on the way; behind the last one its own fog.
        // The others' fogs are on no way.
        let gates = (0..N)
            .map(|i| Gate {
                every: false,
                unless: Vec::new(),
                during: Vec::new(),
                id: i as u32 + 1,
                kind: GateKind::Boss,
                flags: vec![500 + i as u32],
                item: None,
                also: vec![],
                at: [20. * i as f32 + 30., 0., 0.],
                front: None,
                lever: None,
                boss: Some([20. * i as f32 + 20., 0., 0.]),
                area: None,
                text: String::new(),
                source: "test".into(),
                hand: false,
                free: false,
                lift: None,
            })
            .collect();
        let (last, end) = (N as u32, N as u32 + 1);
        g.set_gates(GateTable {
            gates,
            edges: vec![(last, end, N as u16 - 1), (end, last, N as u16 - 1)],
            nodes: vec![],
        });
        let planner = Planner::new(vec![Arc::new(g.finish(map))], Vec::<Link>::new());
        let now = planner.now(&WorldState::observed());
        let mut stops: Vec<Stop> = (1..=N).map(|i| stop(20. * i as f32, 0., 0.)).collect();
        stops.push(stop(20. * (N + 1) as f32, 0., 0.));
        let bosses: Vec<BossStops> = (0..N)
            .map(|i| BossStops {
                map,
                at: [20. * i as f32 + 20., 0., 0.],
                stops: vec![i],
            })
            .collect();
        let world_in = |s: &WorldState| Some(planner.world_in(s));
        let world = planner.world_in(&now);
        let plan = Plan {
            world_in: &world_in,
            live: now.clone(),
            now: now.clone(),
            all: planner.all(&now),
            unlocks: planner.unlocks(&now, &bosses, &[]),
        };
        assert_eq!(plan.unlocks.len(), N);
        let from = Some(here(0., 0., 0.));
        let mut graph = |m| world.graph_shared(m);
        let warps = Warps::default();
        let t = table_planned(&mut graph, Some(&*world), from, &stops, &warps, Some(&plan));
        let o = order_table(&t, &stops, 0, Duration::ZERO);
        assert!(o.unreachable.is_empty());
        assert_eq!(o.unknown_legs, 0);
        assert_eq!(o.order.last(), Some(&N));
    }

    /// Stage 62: points no way reaches (a ledge a drop leaves) cost one
    /// world search, not one per stop: m31_11 took 14 s on the server.
    #[test]
    fn points_no_way_reaches_cost_one_world_search_not_one_per_stop() {
        use crate::paths::{GraphBuilder, Link, LinkEnd, LinkKind};
        let map = MapName::Overworld;
        let mut g = GraphBuilder::default();
        // The way: 10 stops along x; a lift at its end up to a floor
        // beside; a ledge at y = 50 that drops onto the way's start.
        for i in 0..10 {
            g.add_node([10. * i as f32, 0., 0.]);
        }
        for i in 0..9 {
            g.add_two_way(i, i + 1);
        }
        let up = [g.add_node([90., 0., 60.]), g.add_node([100., 0., 60.])];
        g.add_two_way(up[0], up[1]);
        let ledge: Vec<u32> = (0..3)
            .map(|i| g.add_node([10. * i as f32, 50., 0.]))
            .collect();
        g.add_two_way(ledge[0], ledge[1]);
        g.add_two_way(ledge[1], ledge[2]);
        g.add_edge(ledge[0], 0);
        let g = Arc::new(g.finish(map));
        let world = World::new(
            vec![g.clone()],
            &[Link {
                kind: LinkKind::Lift,
                from: LinkEnd {
                    map,
                    at: [90., 0., 0.],
                },
                to: LinkEnd {
                    map,
                    at: [90., 0., 60.],
                },
                two_way: true,
                entity: 12,
                needs: None,
                gate: None,
                name: None,
                doubtful: false,
            }],
        );
        let mut stops: Vec<Stop> = (0..10).map(|i| stop(10. * i as f32, 0., 0.)).collect();
        stops.extend((0..3).map(|i| stop(10. * i as f32, 50., 0.)));
        let mut get = |_| Some(g.clone());
        let on_maps = table(&mut get, None, None, &stops);
        let t = table(&mut get, Some(&world), None, &stops);
        // The ledge's stops reach every stop of the way (the drop) and
        // stay out of its reach.
        for x in 10..13 {
            assert!((0..10).all(|a| t.get(a, x).is_none() && t.how(a, x) == How::None));
            assert!((0..10).all(|b| t.get(x, b).is_some()));
        }
        assert_eq!(t.d, on_maps.d);
        // 10 stops x 3 ledge stops were a world search each (up to 300
        // a table); now the first answers them all.
        let world_searches = t.searches - on_maps.searches;
        assert!(world_searches <= 3, "{world_searches} world searches");
        // Deterministic.
        let again = table(&mut get, Some(&world), None, &stops);
        assert_eq!(again.d, t.d);
        assert_eq!(again.searches, t.searches);
    }

    #[test]
    fn a_lower_floor_or_exhausted_search_is_not_a_walk() {
        use crate::paths::GraphBuilder;
        let mut g = GraphBuilder::default();
        for p in [[0., 0., 0.], [0., 500., 0.], [10., 500., 0.], [10., 0., 0.]] {
            g.add_node(p);
        }
        for i in 0..3 {
            g.add_two_way(i, i + 1);
        }
        let map = MapName::Overworld;
        let g = Arc::new(g.finish(map));
        let world = World::new(vec![g.clone()], &[]);
        let mut get = |_| Some(g.clone());
        let pair = [stop(0., 0., 0.), stop(10., 0., 0.)];
        let limited = table(&mut get, None, None, &pair);
        assert_eq!(limited.get(0, 1), None);
        assert_eq!(limited.how(0, 1), How::Budget);
        let distinct = [pair[0].clone(), pair[1].clone(), stop(10., 0., 150.)];
        let mixed = table(&mut get, None, None, &distinct);
        assert_eq!(mixed.how(0, 1), How::Budget);
        assert_ne!(mixed.how(0, 2), How::Budget);
        let resolved = table(&mut get, Some(&world), None, &pair);
        assert_eq!(resolved.get(0, 1), Some(1010.));
        let high = [stop(0., 0., 0.), stop(0., 500., 25.)];
        let t = table(&mut get, Some(&world), None, &high);
        assert_eq!(t.get(0, 1), None);
        assert_eq!(t.how(0, 1), How::OffFloor);
    }

    #[test]
    fn the_table_is_walked_and_directed() {
        let g = Arc::new(castle());
        let mut get = |m: MapName| (m == MapName::Overworld).then(|| g.clone());
        // 0: the courtyard's east end under the drop; 1: the tower's east
        // end over it.
        let stops = [stop(1072.0, 1000.0, 0.0), stop(1072.0, 990.0, 30.0)];
        let t = table(&mut get, None, None, &stops);
        let up = t.get(0, 1).unwrap();
        let down = t.get(1, 0).unwrap();
        // Down is the drop (about 31 m); up goes round by the stairs.
        assert!(down < 40.0, "down {down}");
        assert!(up > 120.0, "up {up}");
        assert_eq!(t.how(0, 1), How::Walk);
        assert_eq!(t.searches, 2);
    }

    #[test]
    fn the_castle_is_toured_down_the_drop_and_the_island_goes_last() {
        let g = Arc::new(castle());
        let mut get = |m: MapName| (m == MapName::Overworld).then(|| g.clone());
        let stops = [
            stop(1072.0, 1000.0, 0.0), // 0: under the drop
            stop(1504.0, 1500.0, 0.0), // 1: the island
            stop(1072.0, 990.0, 30.0), // 2: the tower's east end
            stop(1000.0, 990.0, 30.0), // 3: the tower's west end
            stop(1072.0, 1072.0, 0.0), // 4: the courtyard's far corner
        ];
        // The player at the courtyard's west corner, by the stairs.
        let o = order(
            &mut get,
            None,
            Some(here(1000.0, 1000.0, 0.0)),
            "player",
            &stops,
            0,
            far(),
        );
        assert_eq!(o.from, "player");
        // Up the stairs, along the tower, down the drop, then the corner;
        // the island last.
        assert_eq!(o.order, vec![3, 2, 0, 4, 1]);
        assert_eq!(
            o.unreachable,
            vec![Unreachable {
                gate: None,
                index: 1,
                reason: "unreachable",
                closed: None,
            }]
        );
        assert_eq!(o.unknown_legs, 1);
        assert!(
            o.length_m < o.given_length_m,
            "{} vs {}",
            o.length_m,
            o.given_length_m
        );
        assert!(
            o.length_m <= o.straight_length_m + 0.1,
            "{} vs {}",
            o.length_m,
            o.straight_length_m
        );
        assert_eq!(o.steps[2].how, How::Walk);
        assert!(o.steps[2].m.unwrap() < 40.0, "the drop");
    }

    #[test]
    fn kept_stops_stay_first() {
        let g = Arc::new(castle());
        let mut get = |m: MapName| (m == MapName::Overworld).then(|| g.clone());
        let stops = [
            stop(1072.0, 1072.0, 0.0), // 0: kept first (the death)
            stop(1000.0, 1000.0, 0.0),
            stop(1064.0, 1072.0, 0.0),
        ];
        let o = order(
            &mut get,
            None,
            Some(here(1000.0, 1000.0, 0.0)),
            "player",
            &stops,
            1,
            far(),
        );
        assert_eq!(o.order, vec![0, 2, 1]);
    }

    #[test]
    fn no_graph_keeps_the_order_and_says_why() {
        let mut get = |_: MapName| None;
        let stops = [stop(1.0, 1.0, 0.0), stop(2.0, 2.0, 0.0)];
        let o = order(
            &mut get,
            None,
            Some(here(0.0, 0.0, 0.0)),
            "player",
            &stops,
            0,
            far(),
        );
        assert_eq!(o.order, vec![0, 1]);
        assert_eq!(o.from, "none");
        assert_eq!(o.from_reason, Some("no_graph"));
        assert!(o.unreachable.iter().all(|u| u.reason == "no_graph"));
    }

    #[test]
    fn a_new_waypoint_goes_where_it_adds_least() {
        let g = Arc::new(castle());
        let mut get = |m: MapName| (m == MapName::Overworld).then(|| g.clone());
        // The route along the courtyard's north side: west, middle, east.
        let route = [
            stop(1000.0, 1000.0, 0.0),
            stop(1040.0, 1000.0, 0.0),
            stop(1072.0, 1000.0, 0.0),
        ];
        // A point between the middle and the east end goes there.
        let i = insert(
            &mut get,
            None,
            Some(here(1000.0, 1072.0, 0.0)),
            &route,
            0,
            &stop(1056.0, 1008.0, 0.0),
        );
        assert_eq!(i.at, Some(2), "{i:?}");
        assert_eq!(i.from, "player");
        assert!(i.added_m.unwrap() < i.at_end_m.unwrap());
        // A point by the player goes first: between the player and the
        // first waypoint.
        let i = insert(
            &mut get,
            None,
            Some(here(1000.0, 1072.0, 0.0)),
            &route,
            0,
            &stop(1000.0, 1064.0, 0.0),
        );
        assert_eq!(i.at, Some(0), "{i:?}");
        // With the first kept (the place of the last death) it goes after it.
        let i = insert(
            &mut get,
            None,
            Some(here(1000.0, 1072.0, 0.0)),
            &route,
            1,
            &stop(1000.0, 1064.0, 0.0),
        );
        assert_eq!(i.at, Some(1), "{i:?}");
        // Past the end: at the end.
        let i = insert(&mut get, None, None, &route, 0, &stop(1072.0, 1072.0, 0.0));
        assert_eq!(i.at, Some(3), "{i:?}");
        assert_eq!(i.from, "none");
    }

    #[test]
    fn a_new_waypoint_takes_the_drop_into_account() {
        let g = Arc::new(castle());
        let mut get = |m: MapName| (m == MapName::Overworld).then(|| g.clone());
        // The route: the tower's west end, then the courtyard under the
        // drop. A point on the tower's east end fits between them (down
        // the drop after it), not after the courtyard (up the stairs).
        let route = [stop(1000.0, 990.0, 30.0), stop(1072.0, 1000.0, 0.0)];
        let i = insert(&mut get, None, None, &route, 0, &stop(1064.0, 990.0, 30.0));
        assert_eq!(i.at, Some(1), "{i:?}");
        // The other way round: the courtyard point fits after the tower's
        // east end, not before it.
        let route = [stop(1000.0, 990.0, 30.0), stop(1072.0, 990.0, 30.0)];
        let i = insert(&mut get, None, None, &route, 0, &stop(1072.0, 1000.0, 0.0));
        assert_eq!(i.at, Some(2), "{i:?}");
    }

    #[test]
    fn a_new_waypoint_without_distances_goes_to_the_end() {
        let route = [stop(1.0, 1.0, 0.0), stop(2.0, 2.0, 0.0)];
        let mut none = |_: MapName| None;
        let i = insert(&mut none, None, None, &route, 0, &stop(3.0, 3.0, 0.0));
        assert_eq!(i.at, None);
        assert_eq!(i.reason, Some("no_graph"));
        // On the island, no walk reaches it.
        let g = Arc::new(castle());
        let mut get = |m: MapName| (m == MapName::Overworld).then(|| g.clone());
        let route = [stop(1000.0, 1000.0, 0.0), stop(1072.0, 1000.0, 0.0)];
        let i = insert(&mut get, None, None, &route, 0, &stop(1504.0, 1500.0, 0.0));
        assert_eq!(i.at, None);
        assert_eq!(i.reason, Some("unreachable"));
    }

    // Stage 60: travel between Sites of Grace.

    /// A table from a matrix of walks (none: no walk), with travel.
    fn mtable(d: &[Vec<Option<f32>>], has_start: bool, warp: Option<WarpTable>) -> Table {
        let n = d.len();
        let flat: Vec<Option<f32>> = d.iter().flatten().copied().collect();
        Table {
            n,
            has_start,
            policy: flat.iter().map(|x| x.unwrap_or(0.0)).collect(),
            unchecked: vec![false; n * n],
            no_way_in: vec![false; n * n],
            how: flat
                .iter()
                .map(|x| if x.is_some() { How::Walk } else { How::None })
                .collect(),
            d: flat,
            row_reason: vec![None; n],
            searches: 0,
            millis: 0.0,
            warp,
            opened: Opened::default(),
        }
    }

    /// Travel to grace `id` (lit at node `lit`, or now), whose walk to
    /// each node of `into` is given; travel allowed everywhere but `no`.
    /// A grace in a test: its id, the node that lights it, its walks.
    type TestGrace<'a> = (u32, Option<usize>, &'a [(usize, f32)]);

    fn wt(n: usize, graces: &[TestGrace], no: &[usize]) -> WarpTable {
        let mut into = vec![Vec::new(); n];
        for (j, (_, _, to)) in graces.iter().enumerate() {
            for &(b, m) in *to {
                into[b].push((j, m, m, How::Walk));
            }
        }
        for c in &mut into {
            c.sort_by(|a: &(usize, f32, f32, How), b| a.2.total_cmp(&b.2));
        }
        WarpTable {
            may: (0..n).map(|a| !no.contains(&a)).collect(),
            ids: graces.iter().map(|g| g.0).collect(),
            lit_node: graces.iter().map(|g| g.1).collect(),
            freed_by: vec![Vec::new(); n],
            into,
            unchecked: Default::default(),
            no_way_in: Default::default(),
        }
    }

    fn line(n: usize) -> Vec<Vec<Option<f32>>> {
        vec![vec![None; n]; n]
    }

    fn pts(n: usize) -> Vec<Stop> {
        (0..n).map(|i| stop(i as f32, 0.0, 0.0)).collect()
    }

    #[test]
    fn sharing_walks_preserves_both_orders() {
        let d = walks(3, |a, b| Some(if a == 2 || b == 2 { 3000. } else { 100. }));
        let table = || mtable(&d, true, Some(wt(3, &[(7, None, &[(2, 50.)])], &[])));
        let stops = pts(2);
        let (travel, walk) = compare_orders(table(), "point", &stops, 1, far());
        assert_eq!(travel.from, "point");
        let walk = walk.unwrap();
        let plain = mtable(&d, true, None);
        let separate = order_table(&plain, &stops, 1, far());
        assert_eq!(walk.steps, separate.steps);
        assert_eq!(walk.length_m, separate.length_m);
        assert_eq!(travel.steps, order_table(&table(), &stops, 1, far()).steps);
        assert!(travel.length_m < walk.length_m);
        assert!(
            compare_orders(plain, "player", &stops, 1, far())
                .1
                .is_none()
        );
    }

    #[test]
    fn travel_beats_a_long_walk() {
        // The start, A 100 m away, B 3000 m from both; grace 7 (lit) is
        // 50 m from B.
        let mut d = line(3);
        for (a, b, m) in [
            (0, 1, 100.0),
            (1, 0, 100.0),
            (0, 2, 3000.0),
            (2, 0, 3000.0),
            (1, 2, 3000.0),
            (2, 1, 3000.0),
        ] {
            d[a][b] = Some(m);
        }
        let t = mtable(&d, true, Some(wt(3, &[(7, None, &[(2, 50.0)])], &[])));
        let o = order_table(&t, &pts(2), 0, far());
        assert_eq!(o.order, vec![0, 1]);
        assert_eq!(o.steps[0].warp, None);
        assert_eq!(
            o.steps[1].warp,
            Some(Via {
                unlocks: vec![],
                grace: 7,
                foot_m: 50.0
            })
        );
        assert_eq!(o.steps[1].m, Some(WARP_M + 50.0));
        assert_eq!(o.length_m, 100.0 + WARP_M + 50.0);
        // The same without graces: walked, and no travel in the answer.
        let plain = order_table(&mtable(&d, true, None), &pts(2), 0, far());
        assert_eq!(plain.length_m, 3100.0);
        let json = serde_json::to_string(&plain.steps).unwrap();
        assert!(!json.contains("warp"), "{json}");
    }

    #[test]
    fn graces_lit_on_the_way_are_weighed_in_the_whole_tour() {
        // The start and six stops thrown on a plane, the graces of two of
        // them lit once the tour is there: as good as the best of all 720
        // orders, and never worse than the order given.
        let mut seed = 7u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 40) as f32 % 1000.0
        };
        for round in 0..40 {
            let at: Vec<[f32; 2]> = (0..7).map(|_| [next(), next()]).collect();
            let far_m =
                |a: usize, b: usize| 1.5 * (at[a][0] - at[b][0]).hypot(at[a][1] - at[b][1]) + 1.0;
            let d = walks(7, |a, b| Some(far_m(a, b)));
            let into = |g: usize| (1..7).map(|b| (b, far_m(g, b))).collect::<Vec<_>>();
            let (two, five) = (into(2), into(5));
            let w = wt(7, &[(7, Some(2), &two), (8, Some(5), &five)], &[]);
            let t = mtable(&d, true, Some(w));
            let cost = |seq: &[usize]| t.tour_cost(Some(0), &[], seq);
            let good: Vec<usize> = (1..7).collect();
            let found = solve(&t, Some(0), &[], &good, Instant::now(), far());
            let mut best = f64::INFINITY;
            let mut all = vec![(Vec::new(), good.clone())];
            while let Some((seq, left)) = all.pop() {
                if left.is_empty() {
                    best = best.min(cost(&seq));
                }
                for &b in &left {
                    let seq = [&seq[..], &[b]].concat();
                    all.push((seq, left.iter().copied().filter(|&x| x != b).collect()));
                }
            }
            let len = cost(&found);
            assert!(len <= cost(&good) + 1e-6, "round {round}");
            assert!(len <= best + 0.5, "round {round}: {len}, best {best}");
        }
    }

    #[test]
    fn a_short_walk_beats_travel() {
        // B is 120 m on: travelling (WARP_M and 50 m) is longer.
        let mut d = line(3);
        for (a, b, m) in [
            (0, 1, 100.0),
            (1, 2, 120.0),
            (0, 2, 220.0),
            (2, 1, 120.0),
            (1, 0, 100.0),
            (2, 0, 220.0),
        ] {
            d[a][b] = Some(m);
        }
        let t = mtable(&d, true, Some(wt(3, &[(7, None, &[(2, 50.0)])], &[])));
        let o = order_table(&t, &pts(2), 0, far());
        assert!(o.steps.iter().all(|s| s.warp.is_none()));
        assert_eq!(o.length_m, 220.0);
    }

    #[test]
    fn a_grace_of_the_route_is_used_only_once_reached() {
        // Stop 0 (node 1) is X, no walk to it at all; stop 1 (node 2) is
        // grace 9, 300 m from the start, which lights it; from it X is
        // 10 m on foot.
        let mut d = line(3);
        d[0][2] = Some(300.0);
        d[2][0] = Some(300.0);
        let t = mtable(&d, true, Some(wt(3, &[(9, Some(2), &[(1, 10.0)])], &[])));
        let o = order_table(&t, &pts(2), 0, far());
        assert_eq!(o.order, vec![1, 0]);
        assert!(o.unreachable.is_empty());
        assert_eq!(
            o.steps[1].warp,
            Some(Via {
                unlocks: vec![1],
                grace: 9,
                foot_m: 10.0
            })
        );
        assert_eq!(o.length_m, 300.0 + WARP_M + 10.0);
        // In the order given (X first) the grace is not lit yet: X has no
        // known way, so that leg is unknown (and the leg on, unwalked).
        assert_eq!(o.given_unknown_legs, 2);
        assert_eq!(o.unknown_legs, 0);
        // Not lit before: from the start, no travel to it.
        assert!(t.warp_leg(0, 1, &|_| false).is_none());
        assert!(!t.known(0, 1));
    }

    #[test]
    fn no_travel_inside_a_small_dungeon_while_its_boss_lives() {
        let inside = Stop {
            dungeon: Some("m30_00".into()),
            ..Stop::default()
        };
        let legacy = Stop {
            dungeon: Some("m35_00".into()),
            ..Stop::default()
        };
        let mut w = Warps {
            boss_alive: vec!["m30_00".into(), "m35_00".into()],
            ..Warps::default()
        };
        assert!(boss_alive_refuses(&inside, &w));
        // A legacy dungeon is not a small dungeon; outside is free.
        assert!(!boss_alive_refuses(&legacy, &w));
        assert!(!boss_alive_refuses(&Stop::default(), &w));
        // Also at the dungeon's grace (the game refused there too).
        let grace = Stop {
            x: 3647.7,
            y: 7042.6,
            dungeon: Some("m31_03".into()),
            ..Stop::default()
        };
        w.boss_alive.push("m31_03".into());
        assert!(boss_alive_refuses(&grace, &w));
        // The boss beaten: free.
        w.boss_alive.clear();
        assert!(!boss_alive_refuses(&inside, &w));
        assert!(is_small_dungeon("m31_02") && is_small_dungeon("m32_07"));
        assert!(!is_small_dungeon("m10_00") && !is_small_dungeon("m60_00"));
    }

    #[test]
    fn no_travel_from_where_the_game_forbids_it() {
        // As "travel beats a long walk", but travel is refused at A.
        let mut d = line(3);
        for (a, b, m) in [
            (0, 1, 100.0),
            (1, 0, 100.0),
            (0, 2, 3000.0),
            (2, 0, 3000.0),
            (1, 2, 3000.0),
            (2, 1, 3000.0),
        ] {
            d[a][b] = Some(m);
        }
        let t = mtable(&d, true, Some(wt(3, &[(7, None, &[(2, 50.0)])], &[1])));
        let o = order_table(&t, &pts(2), 0, far());
        // From A no travel: A, then B walked.
        assert_eq!(o.order, vec![0, 1]);
        assert_eq!(o.steps[1].warp, None);
        assert_eq!(o.length_m, 3100.0);
        // Allowed at A: A, then B by travel.
        let t = mtable(&d, true, Some(wt(3, &[(7, None, &[(2, 50.0)])], &[])));
        assert_eq!(
            order_table(&t, &pts(2), 0, far()).length_m,
            100.0 + WARP_M + 50.0
        );
        // B alone from a start where the game refuses travel: walked;
        // allowed there: by travel.
        let d2 = vec![vec![None, Some(3000.0)], vec![Some(3000.0), None]];
        let only = [stop(1.0, 0.0, 0.0)];
        let t = mtable(&d2, true, Some(wt(2, &[(7, None, &[(1, 50.0)])], &[0])));
        let o = order_table(&t, &only, 0, far());
        assert_eq!((o.steps[0].warp.as_ref(), o.length_m), (None, 3000.0));
        let t = mtable(&d2, true, Some(wt(2, &[(7, None, &[(1, 50.0)])], &[])));
        let o = order_table(&t, &only, 0, far());
        assert_eq!(o.length_m, WARP_M + 50.0);
        // The places' rules.
        let list = [
            NoTravel {
                area: Area::Dungeon("m30_02"),
                reason: "test",
                source: "test",
            },
            NoTravel {
                area: Area::Around {
                    map: MapName::Overworld,
                    x: 100.0,
                    y: 100.0,
                    r: 10.0,
                },
                reason: "test",
                source: "test",
            },
        ];
        let mut s = stop(105.0, 100.0, 0.0);
        assert!(no_travel_at(&s, &list).is_some_and(|n| n.area == list[1].area));
        s.x = 120.0;
        assert!(no_travel_at(&s, &list).is_none());
        s.dungeon = Some("m30_02".into());
        assert!(no_travel_at(&s, &list).is_some());
        assert!(no_travel_at(&s, NO_TRAVEL).is_none());
    }

    /// The lake valley before the Sealed Tunnel is entered by one jump over
    /// the crack and left by another, 10 m beside it: a stop in the valley and
    /// one behind it are walked without a lit grace.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_lake_valley_is_walked_in_and_out() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let links = graphs.links().to_vec();
        let mut get = |m: MapName| graphs.get(m, &|_| {});
        // Joined, as the mod orders: without it a leg this dear has no answer.
        let world = World::new(vec![get(MapName::Overworld).unwrap()], &links);
        let at = |x: f32, y: f32, h: f32| Stop {
            x,
            y,
            h: Some(h),
            ..Stop::default()
        };
        let valley = at(3919.0, 3654.9, 808.4);
        let behind = at(3547.8, 3180.4, 904.3);
        let from = Some(here(3660.7, 3500.3, 850.4));
        let grace = WarpGrace {
            id: 63425100,
            map: MapName::Overworld,
            x: 3660.7,
            y: 3500.3,
            h: Some(850.4),
            lit_at: None,
        };
        for graces in [vec![], vec![grace]] {
            let warps = Warps {
                graces,
                ..Warps::default()
            };
            let stops = [valley.clone(), behind.clone()];
            let t = table_with(&mut get, Some(&world), from, &stops, &warps);
            // Nodes: the start, the valley, the stop behind it.
            for (a, b) in [(0, 1), (0, 2), (1, 2), (2, 1)] {
                assert!(t.get(a, b).is_some(), "no way {a} -> {b}");
            }
            // Kept in the given order: valley first.
            let o = order_table(&t, &stops, 2, far());
            println!("{} graces: {o:#?}", warps.graces.len());
            assert_eq!(o.unknown_legs, 0);
            if warps.graces.is_empty() {
                assert!(o.steps.iter().all(|s| s.warp.is_none()), "{o:?}");
            }
        }
        // Patches comes down from a ledge no one climbs: what his marker gives.
        let cave = Some(here(4010.5, 6986.0, 52.2));
        let stops = [at(3992.8, 6986.0, 53.0), at(4014.1, 6969.0, 45.7)];
        let t = table_with(&mut get, None, cave, &stops, &Warps::default());
        println!(
            "Patches {:?} {:?}, chest {:?} {:?}",
            t.get(0, 1),
            t.how(0, 1),
            t.get(0, 2),
            t.how(0, 2)
        );
    }

    #[test]
    fn the_castle_island_is_reached_by_travel() {
        // On a real graph: the island no walk reaches has a lit grace;
        // travel is refused in the courtyard's west half.
        let g = Arc::new(castle());
        let mut get = |m: MapName| (m == MapName::Overworld).then(|| g.clone());
        let stops = [stop(1072.0, 1072.0, 0.0), stop(1504.0, 1500.0, 0.0)];
        static WEST: [NoTravel; 1] = [NoTravel {
            area: Area::Around {
                map: MapName::Overworld,
                x: 1000.0,
                y: 1036.0,
                r: 40.0,
            },
            reason: "test",
            source: "test",
        }];
        let warps = Warps {
            graces: vec![WarpGrace {
                id: 3,
                map: MapName::Overworld,
                x: 1500.0,
                y: 1500.0,
                h: Some(0.0),
                lit_at: None,
            }],
            start_no_travel: true,
            no_travel: &WEST,
            ..Warps::default()
        };
        let from = Some(here(1000.0, 1000.0, 0.0));
        let o = order_with(&mut get, None, from, "player", &stops, 0, far(), &warps);
        assert_eq!(o.order, vec![0, 1]);
        assert!(o.unreachable.is_empty());
        let via = o.steps[1].warp.as_ref().unwrap();
        assert_eq!(via.grace, 3);
        assert!(via.foot_m <= 8.0, "{via:?}");
        // The same twice: the same answer (timings aside).
        let mut again = order_with(&mut get, None, from, "player", &stops, 0, far(), &warps);
        again.table_ms = o.table_ms;
        again.solve_ms = o.solve_ms;
        assert_eq!(again, o);
        // With the corner in the west half: no travel at all, the island
        // goes last as no walk reaches it.
        let west = [stop(1000.0, 1040.0, 0.0), stop(1504.0, 1500.0, 0.0)];
        let o = order_with(&mut get, None, from, "player", &west, 0, far(), &warps);
        assert_eq!(o.unreachable.len(), 1);
        assert_eq!(o.unreachable[0].index, 1);
        // Without graces: what `order` gives.
        let mut plain = order_with(
            &mut get,
            None,
            from,
            "player",
            &stops,
            0,
            far(),
            &Warps::default(),
        );
        let old = order(&mut get, None, from, "player", &stops, 0, far());
        plain.table_ms = old.table_ms;
        plain.solve_ms = old.solve_ms;
        assert_eq!(plain, old);
    }

    /// Two maps joined by a lift: on the overworld a start piece (x 0 to
    /// 80) and, apart from it, a far piece (x 1000 to 1080) with the
    /// lift's top at x 1000; on the underground a piece from the lift's
    /// foot (x 1000) to x 1040. No walk joins the two overworld pieces.
    fn two_maps() -> (Arc<Graph>, Arc<Graph>, World) {
        let line = |x0: f32, h: f32| {
            let mut b = GraphBuilder::default();
            let n: Vec<u32> = (0..=10)
                .map(|i| b.add_node([x0 + 8.0 * i as f32, 0.0, h]))
                .collect();
            for w in n.windows(2) {
                b.add_two_way(w[0], w[1]);
            }
            b
        };
        let mut over = line(0.0, 0.0);
        let far: Vec<u32> = (0..=10)
            .map(|i| over.add_node([1000.0 + 8.0 * i as f32, 0.0, 0.0]))
            .collect();
        for w in far.windows(2) {
            over.add_two_way(w[0], w[1]);
        }
        let over = Arc::new(over.finish(MapName::Overworld));
        let under = Arc::new(line(1000.0, -100.0).finish(MapName::Underground));
        let world = World::new(vec![over.clone(), under.clone()], &[the_lift()]);
        (over, under, world)
    }

    /// The lift between the two maps of [`two_maps`].
    fn the_lift() -> crate::paths::Link {
        use crate::paths::{Link, LinkEnd, LinkKind};
        Link {
            kind: LinkKind::Lift,
            from: LinkEnd {
                map: MapName::Overworld,
                at: [1000.0, 0.0, 0.0],
            },
            to: LinkEnd {
                map: MapName::Underground,
                at: [1000.0, 0.0, -100.0],
            },
            two_way: true,
            entity: 7,
            needs: None,
            gate: None,
            name: None,
            doubtful: false,
        }
    }

    #[test]
    fn a_stop_below_is_told_the_grace_beside_the_lift_down() {
        // The owner's walk of 26 December: from one part of the underground
        // to another, by a grace above and the lift beside it.
        let (over, under, _) = two_maps();
        let planner = crate::plan::Planner::new(vec![over, under], vec![the_lift()]);
        let grace = |id, map, x: f32, h, discovered| crate::guide::Grace {
            id,
            name: None,
            map,
            x,
            y: 0.0,
            h: Some(h),
            text_id: 0,
            discovered,
        };
        let (ow, ug) = (MapName::Overworld, MapName::Underground);
        // The one below is not lit, the first above has no way there.
        let graces = [
            grace(1, ow, 40.0, 0.0, true),
            grace(2, ow, 1016.0, 0.0, true),
            grace(3, ow, 1080.0, 0.0, true),
            grace(4, ug, 1056.0, -100.0, false),
        ];
        let to = Stop {
            map: ug,
            ..stop(1064.0, 0.0, -100.0)
        };
        let now = planner.now(&WorldState::observed());
        let from = |map, at| {
            let here = Here {
                map,
                at,
                have_height: true,
            };
            from_graces(&planner, &now, &to, &graces, Some(here))
        };
        let shut_in = from(ow, [0.0, 0.0, 0.0]).unwrap();
        assert_eq!((shut_in.best.grace, shut_in.shut), (2, false));
        assert!((80.0..100.0).contains(&shut_in.best.m), "{shut_in:?}");
        assert_eq!(shut_in.here, None);
        // The player below, nearer than any grace.
        let beside = from(ug, [1040.0, 0.0, -100.0]).unwrap();
        assert!((beside.here.unwrap() - 24.0).abs() < 1.0, "{beside:?}");
    }

    fn grace_at(id: u32, map: MapName, x: f32, h: f32) -> WarpGrace {
        WarpGrace {
            id,
            map,
            x,
            y: 0.0,
            h: Some(h),
            lit_at: None,
        }
    }

    #[test]
    fn a_grace_of_another_map_is_travelled_to_when_its_walk_wins() {
        let (over, under, world) = two_maps();
        let mut get = |m: MapName| {
            Some(if m == MapName::Overworld {
                over.clone()
            } else {
                under.clone()
            })
        };
        let from = Some(here(0.0, 0.0, 0.0));
        let stops = [stop(1080.0, 0.0, 0.0)];
        let warps = Warps {
            graces: vec![grace_at(9, MapName::Underground, 1040.0, -100.0)],
            ..Warps::default()
        };
        // Without the world no walk reaches the stop, from the grace either.
        let o = order_with(&mut get, None, from, "player", &stops, 0, far(), &warps);
        assert_eq!(o.unreachable.len(), 1, "{o:?}");
        // With it: travel underground, then up the lift and on.
        let o = order_with(
            &mut get,
            Some(&world),
            from,
            "player",
            &stops,
            0,
            far(),
            &warps,
        );
        assert!(o.unreachable.is_empty(), "{o:?}");
        let via = o.steps[0].warp.as_ref().unwrap();
        assert_eq!(via.grace, 9);
        assert!(via.foot_m >= 120.0, "{via:?}");
        assert_eq!(o.steps[0].how, How::Across);
        // The same twice (timings aside).
        let mut again = order_with(
            &mut get,
            Some(&world),
            from,
            "player",
            &stops,
            0,
            far(),
            &warps,
        );
        again.table_ms = o.table_ms;
        again.solve_ms = o.solve_ms;
        assert_eq!(again, o);
        // A lit grace of the stop's own map right there: no search across
        // the maps is worth making, the travel goes there.
        let mut both = warps.clone();
        both.graces
            .push(grace_at(10, MapName::Overworld, 1080.0, 0.0));
        let t = table_with(&mut get, Some(&world), from, &stops, &both);
        let w = t.warp.as_ref().unwrap();
        assert_eq!(w.into[1].len(), 1, "{:?}", w.into[1]);
        assert_eq!(w.ids[w.into[1][0].0], 10);
    }

    #[test]
    fn a_walk_beats_a_grace_of_another_map() {
        let (over, under, world) = two_maps();
        let mut get = |m: MapName| {
            Some(if m == MapName::Overworld {
                over.clone()
            } else {
                under.clone()
            })
        };
        let warps = Warps {
            graces: vec![grace_at(9, MapName::Underground, 1040.0, -100.0)],
            ..Warps::default()
        };
        // From the far piece's end to its other end: 80 m on foot, less
        // than any travel.
        let from = Some(here(1000.0, 0.0, 0.0));
        let stops = [stop(1080.0, 0.0, 0.0)];
        let o = order_with(
            &mut get,
            Some(&world),
            from,
            "player",
            &stops,
            0,
            far(),
            &warps,
        );
        assert!(o.steps[0].warp.is_none(), "{o:?}");
        assert_eq!(o.steps[0].how, How::Walk);
        // The grace's walk across was still found (it is the only one).
        let t = table_with(&mut get, Some(&world), from, &stops, &warps);
        let w = t.warp.as_ref().unwrap();
        assert_eq!(
            w.into[1].iter().map(|c| c.3).collect::<Vec<_>>(),
            vec![How::Across]
        );
    }

    #[test]
    fn the_nearest_grace_of_all_maps_ends_the_search() {
        let (_, _, world) = two_maps();
        // 100 stops on the far piece, 6 underground graces, of which the
        // last two are lit on the way only.
        let stops: Vec<Stop> = (0..100)
            .map(|i| stop(1000.0 + 0.8 * i as f32, 0.0, 0.0))
            .collect();
        let sources: Vec<_> = (0..6)
            .map(|i| {
                (
                    MapName::Underground,
                    [1000.0 + 8.0 * i as f32, 0.0, -100.0],
                    true,
                )
            })
            .collect();
        let ask: Vec<usize> = (0..stops.len()).collect();
        let rows = grace_rows(&world, &sources, 4, &stops, &ask);
        let ends = end_nodes(&world, &stops, 0, ask.iter().copied());
        let ways = world.ways_in();
        let mut found = 0;
        for (i, row) in rows.iter().enumerate() {
            let all = world.gather(ends[&i], &sources, None, &ways, None);
            let cost = |r: &[Option<Arrival>], j: usize| r[j].as_ref().map(|a| a.cost_m);
            let least = |r: &[Option<Arrival>]| {
                let lit = (0..4).filter_map(|j| cost(r, j));
                lit.min_by(f32::total_cmp)
            };
            assert_eq!(least(row), least(&all), "stop {i}");
            // One lit on the way is there when it is nearer, and no way is
            // told longer than it is.
            for j in 0..6 {
                if let Some(c) = cost(row, j) {
                    assert_eq!(Some(c), cost(&all, j), "stop {i}, grace {j}");
                } else if let (Some(c), Some(l)) = (cost(&all, j), least(&all)) {
                    assert!(c >= l, "stop {i}, grace {j}");
                }
            }
            found += usize::from(least(row).is_some());
        }
        assert_eq!(found, stops.len());
    }

    /// 133 points on a 2 km square with 30 graces (10 of them in the
    /// route): the travel table, the two passes and the walk.
    fn warp_set(seed0: u64) -> (Table, Vec<Stop>) {
        let mut seed = seed0;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % 2000) as f32
        };
        let n = 134;
        let p: Vec<(f32, f32)> = (0..n).map(|_| (rnd(), rnd())).collect();
        let d: Vec<Vec<Option<f32>>> = p
            .iter()
            .map(|a| {
                p.iter()
                    .map(|b| Some(1.3 * ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()))
                    .collect()
            })
            .collect();
        let gs: Vec<(f32, f32)> = (0..30).map(|_| (rnd(), rnd())).collect();
        let mut into = vec![Vec::new(); n];
        for (j, g) in gs.iter().enumerate() {
            for (b, q) in p.iter().enumerate().skip(1) {
                let m = 1.3 * ((g.0 - q.0).powi(2) + (g.1 - q.1).powi(2)).sqrt();
                if m < 400.0 {
                    into[b].push((j, m, m, How::Walk));
                }
            }
        }
        for c in &mut into {
            c.sort_by(|a: &(usize, f32, f32, How), b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        }
        let w = WarpTable {
            may: vec![true; n],
            ids: (0..30).collect(),
            // The last ten are graces of the route (stops 0 to 9).
            lit_node: (0..30usize).map(|j| (j >= 20).then(|| j - 19)).collect(),
            freed_by: vec![Vec::new(); n],
            into,
            unchecked: Default::default(),
            no_way_in: Default::default(),
        };
        let stops = (0..n - 1)
            .map(|i| stop(p[i + 1].0, p[i + 1].1, 0.0))
            .collect();
        (mtable(&d, true, Some(w)), stops)
    }

    #[test]
    fn travel_orders_are_the_same_every_time() {
        let (t, stops) = warp_set(5);
        let mut a = order_table(&t, &stops, 0, far());
        let b = order_table(&t, &stops, 0, far());
        a.solve_ms = b.solve_ms;
        assert_eq!(a, b);
        assert!(a.steps.iter().any(|s| s.warp.is_some()));
        // Travel only helps: no longer than the walk alone.
        let walked = order_table(
            &mtable(
                &{
                    let n = t.n;
                    (0..n)
                        .map(|x| (0..n).map(|y| t.get(x, y)).collect())
                        .collect::<Vec<_>>()
                },
                true,
                None,
            ),
            &stops,
            0,
            far(),
        );
        assert!(
            a.length_m <= walked.length_m + 0.5,
            "{} > {}",
            a.length_m,
            walked.length_m
        );
    }

    /// The time `f` has a processor for, where the system tells it (Linux);
    /// else what the clock says.
    fn worked<T>(f: impl FnOnce() -> T) -> (T, Duration) {
        let had = || {
            let s = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
            let ns = s.split_whitespace().next()?.parse().ok()?;
            (ns > 0).then(|| Duration::from_nanos(ns))
        };
        let (clock, before) = (Instant::now(), had());
        let out = f();
        let took = match (before, had()) {
            (Some(a), Some(b)) => b - a,
            _ => clock.elapsed(),
        };
        (out, took)
    }

    #[test]
    fn a_large_travel_set_is_ordered_within_the_budget() {
        let (t, stops) = warp_set(11);
        // Where it does not end by itself, the budget ends it.
        let (o, took) = worked(|| order_table(&t, &stops, 0, SOLVE_BUDGET));
        let late = Duration::from_millis(if cfg!(debug_assertions) { 1500 } else { 300 });
        assert!(took < SOLVE_BUDGET + late, "took {took:?}");
        // All of its work, which no budget cuts off: 2.3 to 3.7 s, measured on
        // a busy computer, alone and with four tests to a core.
        if !cfg!(debug_assertions) {
            let (_, all) = worked(|| order_table(&t, &stops, 0, SOLVE_BUDGET * 100));
            assert!(all < Duration::from_secs(6), "all of it took {all:?}");
        }
        assert_eq!(o.order.len(), stops.len());
        // A route-lit grace is never used before its stop is reached.
        let w = t.warp.as_ref().unwrap();
        let mut seen = vec![false; t.n];
        seen[0] = true;
        for s in &o.steps {
            if let Some(v) = &s.warp {
                let g = w.ids.iter().position(|&i| i == v.grace).unwrap();
                assert!(
                    w.lit_node[g].is_none_or(|nd| seen[nd]),
                    "grace {} early",
                    v.grace
                );
            }
            seen[t.node(s.index)] = true;
        }
    }

    /// A table with a start (node 0) and `n - 1` stops: every leg walks
    /// `walk(a, b)` metres, none where it gives none.
    fn walks(n: usize, walk: impl Fn(usize, usize) -> Option<f32>) -> Vec<Vec<Option<f32>>> {
        let mut d = line(n);
        for (a, row) in d.iter_mut().enumerate() {
            for (b, m) in row.iter_mut().enumerate() {
                if a != b {
                    *m = walk(a, b);
                }
            }
        }
        d
    }

    #[test]
    fn insert_travels_when_that_beats_the_walk() {
        // Start 0, route A (1) and B (2) 100 m apart; the new stop C (3)
        // is 3000 m from all, grace 7 (lit) 50 m from it.
        let d = walks(4, |a, b| {
            Some(if a == 3 || b == 3 { 3000.0 } else { 100.0 })
        });
        let t = mtable(&d, true, Some(wt(4, &[(7, None, &[(3, 50.0)])], &[])));
        let i = insert_table(&t, 2, 0);
        // At the end: one travel in, nothing after it.
        assert_eq!(i.at, Some(2));
        assert_eq!(
            i.travel_in,
            Some(Via {
                unlocks: vec![],
                grace: 7,
                foot_m: 50.0
            })
        );
        assert_eq!(i.travel_on, None);
        assert_eq!(i.added_m, Some(WARP_M + 50.0));
        assert_eq!(i.at_end_m, Some(WARP_M + 50.0));
        // The same every time.
        assert_eq!(insert_table(&t, 2, 0), i);
        // Without graces: walked, the answer as before (no travel fields).
        let plain = insert_table(&mtable(&d, true, None), 2, 0);
        assert_eq!(plain.at, Some(2));
        assert_eq!(plain.added_m, Some(3000.0));
        let json = serde_json::to_string(&plain).unwrap();
        assert!(!json.contains("travel"), "{json}");
    }

    /// Without travel too a new stop goes where it is cheapest: at the end,
    /// 300 m clean, not between two stops over a step priced 330.
    #[test]
    fn insert_keeps_off_a_bad_step_without_travel() {
        // The player, stops A and B, and the new one 1 m beside A.
        let d = [
            [0., 10., 50., 40.],
            [10., 0., 40., 1.],
            [50., 40., 0., 300.],
            [40., 1., 41., 0.],
        ];
        let flat: Vec<Vec<Option<f32>>> = d.iter().map(|r| r.map(Some).to_vec()).collect();
        let mut t = mtable(&flat, true, None);
        assert_eq!(insert_table(&t, 2, 0).at, Some(1));
        // Every way on or off the slots before B now has the bad step.
        for pair in [3, 7] {
            t.policy[pair] += 330.;
        }
        let i = insert_table(&t, 2, 0);
        assert_eq!((i.at, i.added_m), (Some(2), Some(300.)));
    }

    #[test]
    fn insert_counts_later_travel_from_a_new_grace_or_boss() {
        // Walk 0-A-B = 100 + 500. C costs 100 extra before A, just
        // 50 at the end. Visiting C first allows A-B by travel (WARP_M and 10 m) instead.
        let d = walks(4, |a, b| {
            Some(match (a, b) {
                (1, 2) => 500.,
                (2, 3) => 50.,
                (1, 3) | (3, 2) => 1000.,
                _ => 100.,
            })
        });
        for boss in [false, true] {
            let mut w = wt(
                4,
                &[(7, (!boss).then_some(3), &[(2, 10.)])],
                if boss { &[1] } else { &[] },
            );
            if boss {
                w.freed_by[1] = vec![vec![3]];
            }
            let t = mtable(&d, true, Some(w));
            let i = insert_table(&t, 2, 0);
            assert_eq!(i.at, Some(0));
            assert_eq!(
                i.travel_later,
                vec![(
                    1,
                    Via {
                        unlocks: vec![2],
                        grace: 7,
                        foot_m: 10.
                    }
                )]
            );
            assert_eq!(i.added_m, Some(0.));
            assert_eq!(i.at_end_m, Some(50.));
            assert_eq!(insert_table(&t, 2, 1).at, Some(2));
        }
    }

    #[test]
    fn a_travel_that_just_shortens_the_walk_is_taken() {
        // Measured: 8 s from the map to walking again, not the 12 s of
        // stage 60. 50 m on foot after it: worth it from 150 m on.
        assert_eq!(WARP_M, 100.);
        for (walk, travels) in [(149., false), (150., false), (151., true)] {
            let d = walks(2, |_, _| Some(walk));
            let t = mtable(&d, true, Some(wt(2, &[(7, None, &[(1, 50.)])], &[])));
            assert_eq!(t.leg(0, 1, &|_| false).warp.is_some(), travels, "{walk}");
            assert_eq!(t.cost(0, 1), f64::from(walk.min(WARP_M + 50.)));
        }
    }

    #[test]
    fn best_order_looks_past_near_graces_without_a_walk() {
        // Six graces nearer in a line stand on ledges no walk leaves; the
        // seventh has one.
        let grace = |id: u32, x: f32, y: f32, discovered| crate::guide::Grace {
            id,
            map: MapName::Overworld,
            x,
            y,
            h: Some(0.),
            name: None,
            text_id: 0,
            discovered,
        };
        let mut b = crate::paths::GraphBuilder::default();
        let goal = b.add_node([1000., 1000., 0.]);
        let mut graces = Vec::new();
        for i in 0..6 {
            let x = 1060. + 10. * i as f32;
            b.add_node([x, 1100., 0.]);
            graces.push(grace(i, x, 1100., true));
        }
        for (id, x) in [(10, 800.), (11, 790.)] {
            let n = b.add_node([x, 1000., 0.]);
            b.add_two_way(n, goal);
            // The nearer one is not lit.
            graces.push(grace(id + 10, 850., 1000., false));
            graces.push(grace(id, x, 1000., true));
        }
        let g = b.finish(MapName::Overworld);
        let s = stop(1000., 1000., 0.);
        let warps = Warps {
            graces: graces
                .iter()
                .filter(|g| g.discovered)
                .map(|g| WarpGrace {
                    id: g.id,
                    map: g.map,
                    x: g.x,
                    y: g.y,
                    h: g.h,
                    lit_at: None,
                })
                .collect(),
            ..Default::default()
        };
        let g = Arc::new(g);
        let from = here(1060., 1100., 0.);
        let t = table_with(&mut |_| Some(g.clone()), None, Some(from), &[s], &warps);
        assert_eq!(t.leg(0, 1, &|_| false).warp.map(|v| v.grace), Some(10));
    }

    #[test]
    fn travel_depends_on_both_the_grace_and_the_boss() {
        let mut w = wt(5, &[(7, Some(1), &[(4, 10.)])], &[3]);
        w.freed_by[3] = vec![vec![2]];
        let t = mtable(&walks(5, |_, _| Some(1000.)), true, Some(w));
        let o = order_table(&t, &pts(4), 4, far());
        assert_eq!(o.steps[3].warp.as_ref().unwrap().unlocks, vec![0, 1]);
        for missing in [1, 2] {
            assert!(t.leg(3, 4, &|x| x != missing).warp.is_none());
        }
    }

    #[test]
    fn insert_uses_solver_cost_for_drops_and_unreachable_legs() {
        for old in [Some(100.), None] {
            let d = walks(4, |a, b| match (a, b) {
                (1, 2) => old,
                (2, 3) => Some(50.),
                (1, 3) | (3, 2) => Some(1000.),
                _ => Some(100.),
            });
            let mut t = mtable(&d, true, Some(wt(4, &[(7, Some(3), &[(2, 10.)])], &[])));
            // A short drop costs more than a longer travel. With no walk
            // at all the same travel makes the route possible.
            t.policy[6] = 500.;
            let i = insert_table(&t, 2, 0);
            assert_eq!(i.at, Some(0));
            assert_eq!(i.travel_later[0].0, 1);
            assert_eq!(
                i.added_m,
                Some(if old.is_some() { WARP_M + 10. } else { 100. })
            );
        }
    }

    #[test]
    fn insert_after_fixed_start_changes_two_later_legs() {
        // 0 fixed, then 1, 2, 3. Insert 4 after 0 to switch from grace
        // 6 to 7 for stop 2 and replace the walk to stop 3.
        let d = walks(5, |a, b| {
            Some(match (a, b) {
                (0, 1) | (0, 4) | (4, 1) => 100.,
                (3, 4) => 50.,
                _ => 1000.,
            })
        });
        let w = wt(
            5,
            &[(6, None, &[(2, 200.)]), (7, Some(4), &[(2, 10.), (3, 20.)])],
            &[],
        );
        let i = insert_table(&mtable(&d, false, Some(w)), 4, 1);
        assert_eq!(i.at, Some(1));
        assert_eq!(
            i.travel_later,
            vec![
                (
                    2,
                    Via {
                        unlocks: vec![4],
                        grace: 7,
                        foot_m: 10.
                    }
                ),
                (
                    3,
                    Via {
                        unlocks: vec![4],
                        grace: 7,
                        foot_m: 20.
                    }
                )
            ]
        );
    }

    #[test]
    fn insert_walks_when_the_walk_is_shorter() {
        // C is 120 m from B: travelling there (WARP_M and 50 m) is longer.
        let d = walks(4, |a, b| {
            Some(match (a.min(b), a.max(b)) {
                (2, 3) => 120.0,
                (_, 3) => 3000.0,
                _ => 100.0,
            })
        });
        let t = mtable(&d, true, Some(wt(4, &[(7, None, &[(3, 50.0)])], &[])));
        let i = insert_table(&t, 2, 0);
        assert_eq!(i.at, Some(2));
        assert_eq!(i.travel_in, None);
        assert_eq!(i.added_m, Some(120.0));
        // The same as without travel.
        let plain = insert_table(&mtable(&d, true, None), 2, 0);
        assert_eq!((plain.at, plain.added_m), (i.at, i.added_m));
    }

    #[test]
    fn insert_travel_starts_nowhere_travel_is_refused_and_frees_the_next_leg() {
        let d = walks(4, |a, b| {
            Some(if a == 3 || b == 3 { 3000.0 } else { 100.0 })
        });
        // B (2) refuses travel: after it, C is walked (3000 m), which
        // beats travelling from A and walking back (200 + 3000 - 100).
        let t = mtable(&d, true, Some(wt(4, &[(7, None, &[(3, 50.0)])], &[2])));
        let i = insert_table(&t, 2, 0);
        assert_eq!(i.at, Some(2));
        assert_eq!(i.travel_in, None);
        assert_eq!(i.added_m, Some(3000.0));
        // The leg after the new stop travels when that is shorter: B (2)
        // is reached from grace 8 lit at C, 10 m on (B still refuses, so
        // the end costs 3000 m).
        let t = mtable(
            &d,
            true,
            Some(wt(
                4,
                &[(7, None, &[(3, 50.0)]), (8, Some(3), &[(2, 10.0)])],
                &[2],
            )),
        );
        let i = insert_table(&t, 2, 0);
        assert_eq!(i.at, Some(1));
        assert_eq!(i.travel_in.map(|v| v.grace), Some(7));
        assert_eq!(i.travel_on.map(|v| v.grace), Some(8));
        // The start refused travel and A is kept first: walked from A.
        let t = mtable(
            &d,
            true,
            Some(wt(4, &[(7, None, &[(3, 50.0)])], &[0, 1, 2])),
        );
        let i = insert_table(&t, 2, 1);
        assert_eq!(i.travel_in, None);
        assert_eq!(i.travel_on, None);
    }

    #[test]
    fn a_boss_stop_frees_travel_out_of_its_dungeon_after_it() {
        // Start 0 outside; X (1) and the boss B (2) in a small dungeon
        // whose boss lives; F (3) far away, 50 m from grace 7.
        let d = walks(4, |a, b| {
            Some(if a == 3 || b == 3 { 3000.0 } else { 100.0 })
        });
        let inside = |x| Stop {
            x,
            dungeon: Some("m30_00".into()),
            ..Stop::default()
        };
        let stops = vec![inside(1.0), inside(2.0), stop(3.0, 0.0, 0.0)];
        let mut warps = Warps {
            boss_alive: vec!["m30_00".into()],
            ..Warps::default()
        };
        let table = |warps: &Warps| {
            let mut w = wt(4, &[(7, None, &[(3, 50.0)])], &[1, 2]);
            w.freed_by = freed_by(&stops, warps, 1);
            mtable(&d, true, Some(w))
        };
        // The boss not a stop: nothing frees the dungeon.
        assert!(freed_by(&stops, &warps, 1).iter().all(Vec::is_empty));
        let kept = |t: &Table, order: &[Stop]| order_table(t, order, order.len(), far());
        let o = kept(&table(&warps), &stops);
        assert_eq!(o.steps[2].warp, None, "refused before the boss");
        // The boss is stop 1: X and B are freed by it.
        warps.beaten_at = vec![("m30_00".into(), vec![1])];
        assert_eq!(
            freed_by(&stops, &warps, 1),
            vec![vec![], vec![vec![2]], vec![vec![2]], vec![]]
        );
        let t = table(&warps);
        // X, B, F: travel from B (the boss beaten there).
        let o = kept(&t, &stops);
        assert_eq!(o.steps[2].warp.as_ref().map(|v| v.grace), Some(7));
        // X → F before B: refused; B after it walks on inside.
        assert_eq!(t.leg(1, 3, &|_| false).warp, None);
        assert_eq!(t.leg(1, 3, &|x| x == 2).warp.map(|v| v.grace), Some(7));
        // Duplicate visits to one boss are alternatives. Different bosses
        // must each have been visited.
        let mut dup = warps.clone();
        dup.beaten_at[0].1.push(2);
        assert!(table(&dup).leg(1, 3, &|x| x == 2).warp.is_some());
        dup.beaten_at.push(("m30_00".into(), vec![2]));
        assert!(table(&dup).leg(1, 3, &|x| x == 2).warp.is_none());
        // Best order: F last, travelled to once the boss is beaten.
        let o = order_table(&t, &stops, 0, far());
        assert_eq!(o.order[2], 2);
        assert_eq!(o.steps[2].warp.as_ref().map(|v| v.grace), Some(7));
        assert_eq!(o.length_m, 100.0 + 100.0 + WARP_M + 50.0);
        // Insert F after the route X, B: it travels out after the boss.
        let i = insert_table(&t, 2, 0);
        assert_eq!(i.at, Some(2));
        assert_eq!(i.travel_in.map(|v| v.grace), Some(7));
        // A dungeon with two living bosses, one a stop: not freed.
        warps.beaten_at.clear();
        assert!(freed_by(&stops, &warps, 1).iter().all(Vec::is_empty));
        // The boss beaten in the save: free anyway, nothing to free.
        warps.boss_alive.clear();
        warps.beaten_at = vec![("m30_00".into(), vec![1])];
        assert!(freed_by(&stops, &warps, 1).iter().all(Vec::is_empty));
    }
}
