//! The best order of many places (stage 53): "select all, and let the mod
//! find the way through them".
//!
//! Distances are walking distances over the same graphs the guide walks
//! ([`crate::paths`]): dungeon floors, lifts, ladders, the ways listed by
//! hand; one-way drops stay one way, so the table is directed (from `a` to
//! `b` need not be from `b` to `a`). The table takes one search per point
//! to all the others ([`Graph::distances_from`]), not one per pair. A
//! point inside a small dungeon that no walk reaches from where the leg
//! starts counts as the walk to the dungeon's entrance and the straight
//! line on from there (stage 50's lead through the entrance); a point
//! whose own floor no walk reaches, as the walk to the ground over or
//! under it. A point on another map is joined through the connections
//! between the maps ([`World::find`], point to point; there are few).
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

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::coords::MapName;
use crate::navigate::{Here, OFF_FLOOR_M, dungeon_of_target};
use crate::paths::{Goal, Graph, NoPath, Point, Scratch, World};

/// The most points one order request may hold: what the table and the
/// solver do in well under two seconds.
pub const MAX_ORDER_POINTS: usize = 150;
/// The most waypoints a route may have for a single new one to be put in
/// its best place (a table of this many searches).
pub const MAX_INSERT_POINTS: usize = 200;
/// The solver's improvements stop after this long (they mostly end far
/// sooner, when nothing improves).
pub const SOLVE_BUDGET: Duration = Duration::from_millis(1500);
/// A leg no walk is known for counts this much in the solver (metres):
/// taken only when nothing else is left.
const NO_WAY_M: f64 = 1.0e7;
/// A search from a point stops at this many times the straight distance
/// to the farthest point on its map, plus [`LIMIT_EXTRA_M`].
const LIMIT_FACTOR: f32 = 3.0;
const LIMIT_EXTRA_M: f32 = 500.0;
/// The searches of a table run on at most this many threads.
const MAX_THREADS: usize = 8;
/// At most this many searches across the maps per table (point to point).
const MAX_ACROSS: usize = 300;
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

/// How a leg of the table is walked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// On foot, to the place's own floor.
    Walk,
    /// To the entrance of the small dungeon it lies in; the rest is
    /// inside (counted straight).
    Entrance,
    /// To the ground over or under it: its own floor is not reached.
    OffFloor,
    /// Through the connections between the maps.
    Across,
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
    how: Vec<How>,
    /// Why a node's searches found nothing at all ("no_graph",
    /// "start_off_mesh"), per node.
    pub row_reason: Vec<Option<&'static str>>,
    /// Searches made (one per point, and across the maps).
    pub searches: usize,
    pub millis: f32,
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

    /// The solver's cost of a leg.
    fn cost(&self, a: usize, b: usize) -> f64 {
        self.get(a, b).map_or(NO_WAY_M, f64::from)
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
    let started = Instant::now();
    let has_start = from.is_some();
    let k = usize::from(has_start);
    let n = stops.len() + k;
    let mut t = Table {
        n,
        has_start,
        d: vec![None; n * n],
        how: vec![How::None; n * n],
        row_reason: vec![None; n],
        searches: 0,
        millis: 0.0,
    };
    // Each node as a start: map, point, whether its height counts.
    let mut sources: Vec<(MapName, Point, bool)> = Vec::with_capacity(n);
    if let Some(h) = from {
        sources.push((h.map, h.at, h.have_height));
    }
    sources.extend(stops.iter().map(|s| (s.map, s.point(), s.h.is_some())));
    let mut graphs: HashMap<MapName, Option<Arc<Graph>>> = HashMap::new();
    for &(map, _, _) in &sources {
        graphs.entry(map).or_insert_with(|| graph(map));
    }
    // The searches on the maps, side by side: each row is its own.
    let rows: Vec<Result<Row, &'static str>> = {
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, MAX_THREADS)
            .min(n.max(1));
        let next = std::sync::atomic::AtomicUsize::new(0);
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
                        let here: Vec<usize> = (0..stops.len())
                            .filter(|&i| k + i != a && stops[i].map == map)
                            .collect();
                        let row = match &graphs[&map] {
                            None => Err("no_graph"),
                            Some(g) => {
                                let sc = scratch.entry(map).or_default();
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
    };
    let mut across = 0usize;
    for (a, row) in rows.into_iter().enumerate() {
        match row {
            Err(e) => t.row_reason[a] = Some(e),
            Ok(row) => {
                t.searches += 1;
                for (i, v) in row {
                    if let Some((m, how)) = v {
                        t.d[a * n + k + i] = Some(m);
                        t.how[a * n + k + i] = how;
                    }
                }
            }
        }
        // Across the maps, point to point (few: one at a time).
        let (map, p, have_h) = sources[a];
        if let Some(w) = world {
            for i in (0..stops.len()).filter(|&i| k + i != a && stops[i].map != map) {
                if across == MAX_ACROSS {
                    break;
                }
                across += 1;
                t.searches += 1;
                let s = &stops[i];
                if let Ok(r) = w.find(map, p, have_h, s.map, [s.x, s.y], s.h) {
                    t.d[a * n + k + i] = Some(r.length_m);
                    t.how[a * n + k + i] = How::Across;
                }
            }
        }
    }
    t.millis = started.elapsed().as_secs_f32() * 1000.0;
    t
}

type Row = Vec<(usize, Option<(f32, How)>)>;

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
    let found = g.distances_from(p, have_h, &goals, limit, scratch)?;
    let mut out = Vec::with_capacity(slots.len());
    for (i, main, loose, entrance) in slots {
        let s = &stops[i];
        let on_floor =
            |r: &crate::paths::Reach| s.h.is_none_or(|h| (r.end_h - h).abs() <= OFF_FLOOR_M);
        let via_entrance = entrance.and_then(|(gi, e)| {
            let r = found[gi]?;
            ((r.end_h - e[2]).abs() <= OFF_FLOOR_M).then(|| {
                let inside = ((s.x - e[0]).powi(2)
                    + (s.y - e[1]).powi(2)
                    + (s.h.unwrap_or(e[2]) - e[2]).powi(2))
                .sqrt();
                (r.m + inside, How::Entrance)
            })
        });
        let v = match found[main] {
            Some(r) if on_floor(&r) => Some((r.m, How::Walk)),
            r => via_entrance.or_else(|| {
                r.or_else(|| loose.and_then(|l| found[l]))
                    .map(|r| (r.m, How::OffFloor))
            }),
        };
        out.push((i, v));
    }
    Ok(out)
}

/// One leg of an order: to which stop, how far (none: no way known) and
/// how.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    pub index: usize,
    pub m: Option<f32>,
    pub how: How,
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
}

/// At most this many stops of an order are looked at for a closed way.
const MAX_CLOSED_CHECKS: usize = 30;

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
        let Ok(f) = g.find(at, have_h, [s.x, s.y], s.h) else {
            continue;
        };
        if let Some(b) = g.blocked_on(&f.points, state) {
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
    let t = table(graph, world, from, stops);
    let mut ordered = order_table(&t, stops, keep_first, budget);
    ordered.from = if t.has_start && ordered.from_reason.is_none() {
        from_kind
    } else {
        "none"
    };
    ordered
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
    if t.has_start && (0..n).all(|i| t.get(0, k + i).is_none()) && n > 0 {
        start = None;
        from_reason = Some(t.row_reason[0].unwrap_or("unreachable"));
    }
    // Where the free part starts: after the kept stops.
    let head = if keep > 0 { Some(k + keep - 1) } else { start };
    let free: Vec<usize> = (keep..n).map(|i| k + i).collect();
    // Reached at all: from the head through known legs; with no head,
    // every stop with any known leg to or from another.
    let reached: Vec<bool> = match head {
        Some(h) => {
            let mut seen = vec![false; t.n];
            seen[h] = true;
            let mut stack = vec![h];
            while let Some(a) = stack.pop() {
                for &b in &free {
                    if !seen[b] && t.get(a, b).is_some() {
                        seen[b] = true;
                        stack.push(b);
                    }
                }
            }
            seen
        }
        None => (0..t.n)
            .map(|a| {
                free.iter()
                    .any(|&b| b != a && (t.get(a, b).is_some() || t.get(b, a).is_some()))
            })
            .collect(),
    };
    let (good, bad): (Vec<usize>, Vec<usize>) = free.iter().partition(|&&a| reached[a]);
    let cost = |a: usize, b: usize| t.cost(a, b);
    let mut tour_nodes = tour(&cost, head, &good, started, budget);
    tour_nodes.extend(bad.iter().copied());
    let order: Vec<usize> = (0..keep).chain(tour_nodes.iter().map(|&a| a - k)).collect();
    let unreachable = bad
        .iter()
        .map(|&a| Unreachable {
            closed: None,
            index: a - k,
            // A stop with no ground near it: none known there.
            reason: match t.row_reason[a] {
                Some("start_off_mesh") => "no_ground",
                r => r.unwrap_or("unreachable"),
            },
        })
        .collect();
    let walk = |seq: &[usize]| -> (Vec<Step>, f32, usize) {
        let mut prev = start;
        let mut steps = Vec::with_capacity(seq.len());
        let (mut len, mut unknown) = (0f32, 0usize);
        for &i in seq {
            let b = k + i;
            let (m, how) = match prev {
                Some(a) => (t.get(a, b), t.how(a, b)),
                None => (Some(0.0), How::Walk),
            };
            match m {
                Some(m) => len += m,
                None => unknown += 1,
            }
            steps.push(Step { index: i, m, how });
            prev = Some(b);
        }
        // The first stop with no start: nothing walked to it.
        if start.is_none()
            && let Some(s) = steps.first_mut()
        {
            s.m = None;
            s.how = How::Walk;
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
    /// What it adds to the walk there (metres).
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
    let started = Instant::now();
    let mut stops = route.to_vec();
    stops.push(new.clone());
    let t = table(graph, world, from, &stops);
    let mut out = insert_table(&t, route.len(), keep_first);
    out.millis = started.elapsed().as_secs_f32() * 1000.0;
    out
}

/// [`insert`] on a table made already: the route's stops are 0..len,
/// the new one is stop `len`.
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
    };
    if len == 0 {
        return Inserted {
            at: Some(0),
            reason: None,
            ..none("")
        };
    }
    // Nothing known from or to the new point: the graph is missing, or no
    // walk reaches it.
    let known_new =
        (0..t.n).any(|a| a != new && (t.get(a, new).is_some() || t.get(new, a).is_some()));
    if !known_new {
        return none(t.row_reason[new].unwrap_or("unreachable"));
    }
    let prev = |p: usize| -> Option<usize> {
        if p == 0 {
            t.has_start.then_some(0)
        } else {
            Some(k + p - 1)
        }
    };
    let at_end = t.get(k + len - 1, new);
    let mut best: Option<(f64, usize)> = None;
    for p in keep_first.min(len)..=len {
        let a = prev(p);
        let b = (p < len).then_some(k + p);
        let into = match a {
            Some(a) => t.get(a, new).map(f64::from),
            None => Some(0.0),
        };
        let on = match b {
            Some(b) => t.get(new, b).map(f64::from),
            None => Some(0.0),
        };
        let (Some(into), Some(on)) = (into, on) else {
            continue;
        };
        let was = match (a, b) {
            (Some(a), Some(b)) => t.get(a, b).map_or(0.0, f64::from),
            _ => 0.0,
        };
        let added = into + on - was;
        if best.is_none_or(|(m, _)| added < m + SAME_SLOT_M) {
            best = Some((added, p));
        }
    }
    match best {
        Some((m, p)) => Inserted {
            at: Some(p),
            added_m: Some(m.max(0.0) as f32),
            at_end_m: at_end,
            reason: None,
            from,
            millis: 0.0,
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

    fn far() -> Duration {
        Duration::from_secs(5)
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
    fn a_large_set_is_ordered_within_the_budget() {
        // 150 points on a 2 km square, with one-way shortcuts: well under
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
        let t = tour(&matrix(&m), Some(0), &nodes, started, SOLVE_BUDGET);
        let took = started.elapsed();
        // The budget holds; an optimised build (the game's) needs a
        // fraction of it (0.2 s here).
        let most = if cfg!(debug_assertions) {
            SOLVE_BUDGET + Duration::from_millis(300)
        } else {
            Duration::from_millis(1000)
        };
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
}
