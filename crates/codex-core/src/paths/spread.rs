//! One search over the joined maps from a point to many (stage 71).
//!
//! [`World::find`] answers one pair with A*. A table of many places asks
//! for every pair: one Dijkstra per place answers its whole row, however
//! many places there are, so no pair is ever left out for want of
//! searches. Start and goal nodes are those [`World::find`] takes. Where many
//! places ask for the way to a few, [`World::gather`] searches back from those.

use std::collections::{BinaryHeap, HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Goal, NoPath, OBSTRUCTION_COST_M, World, dist3};
use crate::coords::MapName;
use crate::paths::Point;
use crate::ways::{Gate, WorldState};

/// Keep at most this many "reaches none of these" records.
const MAX_DEAD: usize = 64;

/// How one search came to a place.
#[derive(Clone, Debug)]
pub(crate) struct Arrival {
    pub m: f32,
    /// With hops and risk, as the search weighs it.
    pub cost_m: f32,
    /// Connections taken.
    pub links: usize,
    /// One of them needs something ([`super::Link::needs`]).
    pub needs: bool,
    /// The gates on the way that [`Closed`] holds, in walking order.
    pub gates: Vec<Gate>,
    /// The way takes a lift, a door or another crossing the live world
    /// does not let through yet, beside those `gates`
    /// ([`Closed::and_live`]).
    pub unchecked: bool,
    /// The guide ends its line on the way ([`super::Found::no_way_in`]).
    pub no_way_in: bool,
}

/// The crossings shut in a given state of the world.
pub(crate) struct Closed<'w> {
    edges: Vec<HashMap<(u32, u32), Vec<&'w Gate>>>,
    /// What crossing one of them costs on top (metres).
    pub toll_m: f32,
    /// Per node: an edge from it is shut, in that state or in the live one.
    from: Vec<Vec<bool>>,
    /// Per hop: shut in that state.
    hops: Vec<Option<&'w Gate>>,
    /// What the live world shuts.
    live: Option<Shut>,
}

impl Closed<'_> {
    /// Whether the edge `e` of graph `gi` is shut and costs the toll on top,
    /// and whether the way over it is to be told.
    fn edge(&self, gi: usize, e: (u32, u32)) -> (bool, bool) {
        let shut = self.edges[gi].contains_key(&e);
        let live = || self.live.as_ref().is_some_and(|l| l.edges[gi].contains(&e));
        (shut, shut || live())
    }
}

/// The edges per graph and the hops a state does not let through.
struct Shut {
    edges: Vec<HashSet<(u32, u32)>>,
    hops: Vec<bool>,
}

/// What the rows of one table share: places found to be out of reach of
/// all the ground one search saw.
#[derive(Default)]
pub(crate) struct Dead {
    found: Mutex<Vec<(Vec<u64>, Vec<usize>)>>,
    runs: AtomicUsize,
}

impl Dead {
    fn covers(&self, node: usize, goal: usize) -> bool {
        self.found.lock().is_ok_and(|d| {
            d.iter().any(|(seen, goals)| {
                seen[node / 64] & (1 << (node % 64)) != 0 && goals.contains(&goal)
            })
        })
    }

    /// Searches really made.
    pub fn runs(&self) -> usize {
        self.runs.load(Ordering::Relaxed)
    }

    fn full(&self) -> bool {
        self.found.lock().is_ok_and(|d| d.len() >= MAX_DEAD)
    }
}

/// The ground of a [`World`] for one state ([`World::ground`]). Points of all
/// maps are numbered through; a map's begin at its `offset`.
pub(crate) struct Ground {
    offset: Vec<usize>,
    total: usize,
    /// Per 2^[`PART`] points: where each one's steps begin, and the steps.
    parts: Vec<(Vec<u32>, Vec<Step>)>,
    /// Bit per point: a connection begins there.
    hops: Vec<u64>,
}

const PART: usize = 15;

struct Step {
    /// The point it leads to, with [`SHUT`] and [`TOLD`].
    to: u32,
    len: f32,
    /// What it costs beyond its length.
    risk: f32,
}

/// A step the state shuts: it costs the toll on top.
const SHUT: u32 = 1 << 31;
/// A step [`World::arrival`] has something to say of.
const TOLD: u32 = 1 << 30;

impl Ground {
    fn steps(&self, i: usize) -> &[Step] {
        let (first, steps) = &self.parts[i >> PART];
        let k = i & ((1 << PART) - 1);
        &steps[first[k] as usize..first[k + 1] as usize]
    }
}

/// The steps of a [`World`] turned round ([`World::ways_in`]). Points of all
/// maps are numbered through; a map's begin at its `offset`.
pub(crate) struct WaysIn {
    offset: Vec<usize>,
    /// Per point: where its row in `from` begins.
    first: Vec<u32>,
    from: Vec<u32>,
    /// The connections that lead to a point.
    hops: HashMap<usize, Vec<usize>>,
}

/// What a search knows of a point it came to. Together, because a search
/// jumps about in millions of them.
#[derive(Clone, Copy)]
struct Seen {
    cost: f32,
    metres: f32,
    prev: u32,
    hop: u32,
    /// The last node on the way here, itself counted, that a connection, a
    /// shut crossing or a step the guide ends at led to: what
    /// [`World::arrival`] goes back over.
    last: u32,
}

const UNSEEN: Seen = Seen {
    cost: f32::INFINITY,
    metres: 0.,
    prev: u32::MAX,
    hop: u32::MAX,
    last: u32::MAX,
};

/// Buffers one thread uses again and again.
#[derive(Default)]
pub(crate) struct SpreadScratch {
    at: Vec<Seen>,
    touched: Vec<u32>,
}

impl SpreadScratch {
    fn reset(&mut self, n: usize) {
        if self.at.len() != n {
            self.at = vec![UNSEEN; n];
        } else {
            for &i in &self.touched {
                self.at[i as usize] = UNSEEN;
            }
        }
        self.touched.clear();
    }

    fn set(&mut self, i: usize, to: Seen) {
        if self.at[i].cost == f32::INFINITY {
            self.touched.push(i as u32);
        }
        self.at[i] = to;
    }
}

/// When [`World::gather`] may end before it has seen every source: once the
/// nearest of the first `of` is found, and all others that are at most
/// `over_m` farther. Those beyond come back as `None`.
#[derive(Clone, Copy)]
pub(crate) struct Enough {
    pub of: usize,
    pub over_m: f32,
}

impl World {
    /// The crossings of this world that `base` shuts.
    pub(crate) fn closed_in(&self, base: &WorldState) -> Closed<'_> {
        let edges: Vec<HashMap<(u32, u32), Vec<&Gate>>> = self
            .graphs
            .iter()
            .map(|g| {
                let mut m: HashMap<(u32, u32), Vec<&Gate>> = HashMap::new();
                for &(a, b, id) in &g.gates.edges {
                    let gate = &g.gates.gates[id as usize];
                    if !gate.open_in(base)
                        && !gate.passable_closed(base, &g.position(a), &g.position(b))
                    {
                        m.entry((a, b)).or_default().push(gate);
                    }
                }
                m
            })
            .collect();
        let hops = self
            .hops
            .iter()
            .map(|h| {
                let l = &self.links[h.link];
                l.gate.as_ref().filter(|_| !l.available(h.back, base))
            })
            .collect();
        Closed {
            toll_m: 0.0,
            from: edges
                .iter()
                .zip(&self.graphs)
                .map(|(m, g)| {
                    let mut from = vec![false; g.node_count()];
                    for e in m.keys() {
                        from[e.0 as usize] = true;
                    }
                    from
                })
                .collect(),
            edges,
            hops,
            live: None,
        }
    }

    /// `closed`, and what the live world shuts of this one, for
    /// [`Arrival::unchecked`].
    pub(crate) fn and_live<'w>(&'w self, closed: Closed<'w>, live: &WorldState) -> Closed<'w> {
        let Closed {
            edges,
            from: live_from,
            ..
        } = self.closed_in(live);
        let mut from = closed.from;
        for (from, live) in from.iter_mut().zip(live_from) {
            for (f, l) in from.iter_mut().zip(live) {
                *f |= l;
            }
        }
        Closed {
            from,
            live: Some(Shut {
                edges: edges.iter().map(|m| m.keys().copied().collect()).collect(),
                hops: self
                    .hops
                    .iter()
                    .map(|h| !self.links[h.link].available(h.back, live))
                    .collect(),
            }),
            ..closed
        }
    }

    /// The ways from `from` to each of `goals`, in one search; `None` for
    /// a goal no way reaches on its own floor.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spread(
        &self,
        map: MapName,
        from: Point,
        have_height: bool,
        goals: &[(usize, Option<(usize, u32)>)],
        closed: Option<&Closed>,
        ground: &Ground,
        dead: &Dead,
        scratch: &mut SpreadScratch,
    ) -> Result<Vec<Option<Arrival>>, NoPath> {
        let gi = self.graph_of(map).ok_or(NoPath::Unreachable)?;
        let starts = self.graphs[gi].start_candidates(&from, have_height);
        if starts.is_empty() {
            return Err(NoPath::StartOffMesh);
        }
        let (offset, total) = (&ground.offset, ground.total);
        let id = |n: (usize, u32)| offset[n.0] + n.1 as usize;
        let mut out: Vec<Option<Arrival>> = vec![None; goals.len()];
        let mut open: Vec<(usize, (usize, u32))> = goals
            .iter()
            .enumerate()
            .filter_map(|(i, &(_, node))| Some((i, node?)))
            .collect();
        for s in starts {
            let s = (gi, s);
            let piece = self.graphs[gi].comp[s.1 as usize];
            let joined = self.joined_of(s);
            let here: Vec<(usize, (usize, u32))> = open
                .iter()
                .copied()
                .filter(|&(i, g)| {
                    ((g.0 == gi && self.graphs[gi].comp[g.1 as usize] == piece)
                        || (joined.is_some() && self.joined_of(g) == joined))
                        && !dead.covers(id(s), goals[i].0)
                })
                .collect();
            if here.is_empty() {
                continue;
            }
            let mut wanted: HashMap<usize, bool> =
                here.iter().map(|&(_, g)| (id(g), false)).collect();
            dead.runs.fetch_add(1, Ordering::Relaxed);
            let ended = self.settle(id(s), &mut wanted, ground, closed, scratch);
            let mut missed = Vec::new();
            for &(i, g) in &here {
                if wanted[&id(g)] {
                    out[i] = Some(self.arrival(id(g), offset, closed, scratch));
                } else {
                    missed.push(goals[i].0);
                }
            }
            if ended && !missed.is_empty() && !dead.full() {
                let mut seen = vec![0u64; total.div_ceil(64)];
                for &n in &scratch.touched {
                    seen[n as usize / 64] |= 1 << (n % 64);
                }
                if let Ok(mut d) = dead.found.lock() {
                    d.push((seen, missed));
                }
            }
            open.retain(|&(i, _)| out[i].is_none());
            if open.is_empty() {
                break;
            }
        }
        Ok(out)
    }

    /// The ground of all maps as the searches walk it, with what `closed`
    /// shuts. Made once for the rows of a table: each step's price is looked
    /// up here, not at every search that comes by.
    pub(crate) fn ground(&self, closed: Option<&Closed>) -> Ground {
        let mut offset = Vec::with_capacity(self.graphs.len());
        let mut total = 0usize;
        for g in &self.graphs {
            offset.push(total);
            total += g.node_count();
        }
        let part = |k: usize| {
            let nodes = k << PART..((k + 1) << PART).min(total);
            let mut first = Vec::with_capacity(nodes.len() + 1);
            let mut steps = Vec::with_capacity(2 * nodes.len());
            for i in nodes {
                first.push(steps.len() as u32);
                let gi = offset.partition_point(|&o| o <= i) - 1;
                let (g, a) = (&self.graphs[gi], (i - offset[gi]) as u32);
                let gated = closed.filter(|c| c.from[gi][a as usize]);
                for b in g.edges(a) {
                    let Some(risk) = g.reach_cost(a, b) else {
                        continue;
                    };
                    let (shut, told) = gated.map_or((false, false), |c| c.edge(gi, (a, b)));
                    let stops = risk >= OBSTRUCTION_COST_M && g.falls.obstructed(a, b);
                    steps.push(Step {
                        to: (offset[gi] + b as usize) as u32
                            | if shut { SHUT } else { 0 }
                            | if told || stops { TOLD } else { 0 },
                        len: dist3(&g.position(a), &g.position(b)),
                        risk,
                    });
                }
            }
            first.push(steps.len() as u32);
            (first, steps)
        };
        let n = total.div_ceil(1 << PART);
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, 8);
        let next = AtomicUsize::new(0);
        let work = || {
            let mut made = Vec::new();
            loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                if k >= n {
                    return made;
                }
                made.push((k, part(k)));
            }
        };
        let mut parts: Vec<_> = std::thread::scope(|scope| {
            let all: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
            let done = all.into_iter().flat_map(|t| match t.join() {
                Ok(made) => made,
                Err(e) => std::panic::resume_unwind(e),
            });
            done.collect()
        });
        parts.sort_unstable_by_key(|p| p.0);
        let mut hops = vec![0u64; total.div_ceil(64)];
        for h in &self.hops {
            let a = offset[h.a.0] + h.a.1 as usize;
            hops[a / 64] |= 1 << (a % 64);
        }
        Ground {
            offset,
            total,
            parts: parts.into_iter().map(|p| p.1).collect(),
            hops,
        }
    }

    /// Dijkstra from `s` until every node of `wanted` is settled; true
    /// when it ran out of ground first.
    fn settle(
        &self,
        s: usize,
        wanted: &mut HashMap<usize, bool>,
        ground: &Ground,
        closed: Option<&Closed>,
        scratch: &mut SpreadScratch,
    ) -> bool {
        scratch.reset(ground.total);
        let toll = closed.map_or(0., |c| c.toll_m);
        let mut left = wanted.len();
        // Points with more to them than steps: a goal, or a connection.
        let mut more = ground.hops.clone();
        for &g in wanted.keys() {
            more[g / 64] |= 1 << (g % 64);
        }
        let mut open = BinaryHeap::new();
        // The least cost first. Costs are never negative: their bits sort
        // like the numbers.
        let key = |cost: f32, i: usize| u64::from(!cost.to_bits()) << 32 | i as u64;
        scratch.set(s, Seen { cost: 0., ..UNSEEN });
        open.push(key(0., s));
        while let Some(top) = open.pop() {
            let (d, i) = (f32::from_bits(!((top >> 32) as u32)), top as u32 as usize);
            let Seen {
                cost, metres, last, ..
            } = scratch.at[i];
            if d > cost {
                continue;
            }
            let more = more[i / 64] & (1 << (i % 64)) != 0;
            if more
                && let Some(done) = wanted.get_mut(&i)
                && !*done
            {
                *done = true;
                left -= 1;
                if left == 0 {
                    return false;
                }
            }
            for step in ground.steps(i) {
                let shut = if step.to & SHUT != 0 { toll } else { 0. };
                let cost = d + step.len + step.risk + shut;
                let j = (step.to & !(SHUT | TOLD)) as usize;
                if cost < scratch.at[j].cost {
                    let told = step.to & TOLD != 0;
                    let to = Seen {
                        cost,
                        metres: metres + step.len,
                        prev: i as u32,
                        hop: u32::MAX,
                        last: if told { j as u32 } else { last },
                    };
                    scratch.set(j, to);
                    open.push(key(cost, j));
                }
            }
            if !more {
                continue;
            }
            let gi = ground.offset.partition_point(|&o| o <= i) - 1;
            let node = (gi, (i - ground.offset[gi]) as u32);
            for &k in self.from_node.get(&node).into_iter().flatten() {
                let h = &self.hops[k];
                let j = ground.offset[h.b.0] + h.b.1 as usize;
                let shut = closed
                    .filter(|c| c.hops[k].is_some())
                    .map_or(0.0, |c| c.toll_m);
                let cost = d + h.cost + shut;
                if cost < scratch.at[j].cost {
                    let to = Seen {
                        cost,
                        metres,
                        prev: i as u32,
                        hop: k as u32,
                        last: j as u32,
                    };
                    scratch.set(j, to);
                    open.push(key(cost, j));
                }
            }
        }
        true
    }

    /// Every step of the joined maps by where it leads.
    pub(crate) fn ways_in(&self) -> WaysIn {
        let mut offset = Vec::with_capacity(self.graphs.len());
        let mut total = 0usize;
        for g in &self.graphs {
            offset.push(total);
            total += g.node_count();
        }
        let steps = |f: &mut dyn FnMut(usize, usize)| {
            for (g, &o) in self.graphs.iter().zip(&offset) {
                for a in 0..g.node_count() as u32 {
                    g.edges(a).for_each(|b| f(o + a as usize, o + b as usize));
                }
            }
        };
        let mut first = vec![0u32; total + 1];
        steps(&mut |_, b| first[b + 1] += 1);
        for i in 0..total {
            first[i + 1] += first[i];
        }
        let mut next = first.clone();
        let mut from = vec![0u32; first[total] as usize];
        steps(&mut |a, b| {
            from[next[b] as usize] = a as u32;
            next[b] += 1;
        });
        let mut hops: HashMap<usize, Vec<usize>> = HashMap::new();
        for (k, h) in self.hops.iter().enumerate() {
            let to = offset[h.b.0] + h.b.1 as usize;
            hops.entry(to).or_default().push(k);
        }
        WaysIn {
            offset,
            first,
            from,
            hops,
        }
    }

    /// The node a way to `goal` ends on, for [`World::spread`]: the first one
    /// [`World::find`] would take.
    pub(crate) fn end_node(&self, map: MapName, goal: Goal) -> Option<(usize, u32)> {
        let gi = self.graph_of(map)?;
        let g = &self.graphs[gi];
        let node = g.goal_candidates(goal.at, goal.h).first()?.1;
        (!g.short_of(g.position(node), goal.at, goal.h)).then_some((gi, node))
    }

    /// What [`World::spread`] finds from each of `sources` to one goal, in one
    /// search back from it. For few goals and many sources; `enough` ends it
    /// early.
    pub(crate) fn gather(
        &self,
        goal: Option<(usize, u32)>,
        sources: &[(MapName, Point, bool)],
        closed: Option<&Closed>,
        ways: &WaysIn,
        enough: Option<Enough>,
    ) -> Vec<Option<Arrival>> {
        let offset = &ways.offset;
        let starts: Vec<Vec<usize>> = (sources.iter())
            .map(|&(map, p, have_height)| {
                let Some(gi) = self.graph_of(map) else {
                    return Vec::new();
                };
                let starts = self.graphs[gi].start_candidates(&p, have_height);
                starts.iter().map(|&n| offset[gi] + n as usize).collect()
            })
            .collect();
        let Some((gi, node)) = goal else {
            return vec![None; sources.len()];
        };
        let end = offset[gi] + node as usize;
        // From each point on: what is left to the goal, the next point and the
        // connection taken there.
        let total = ways.first.len() - 1;
        let mut left = vec![f32::INFINITY; total];
        let mut next = vec![(u32::MAX, u32::MAX); total];
        let mut wanted: HashSet<usize> = starts.iter().flatten().copied().collect();
        let nearest: HashSet<usize> = enough.map_or_else(HashSet::new, |e| {
            let first = starts[..e.of].iter().filter_map(|s| s.first());
            first.copied().collect()
        });
        let mut until = f32::INFINITY;
        let mut open = BinaryHeap::new();
        left[end] = 0.;
        // Costs are never negative: their bits sort like the numbers.
        open.push((std::cmp::Reverse(0f32.to_bits()), end as u32));
        while let Some((std::cmp::Reverse(d), at)) = open.pop() {
            let (d, i) = (f32::from_bits(d), at as usize);
            if d > left[i] {
                continue;
            }
            if d > until {
                break;
            }
            if until.is_infinite() && nearest.contains(&i) {
                until = d + enough.map_or(0., |e| e.over_m);
            }
            if wanted.remove(&i) && wanted.is_empty() {
                break;
            }
            let gi = offset.partition_point(|&o| o <= i) - 1;
            let (g, o) = (&self.graphs[gi], offset[gi]);
            let here = g.position((i - o) as u32);
            let steps = ways.first[i] as usize..ways.first[i + 1] as usize;
            for &from in &ways.from[steps] {
                let e = (from - o as u32, (i - o) as u32);
                let Some(risk) = g.reach_cost(e.0, e.1) else {
                    continue;
                };
                let shut = (closed.filter(|c| c.from[gi][e.0 as usize]))
                    .map_or(0., |c| if c.edge(gi, e).0 { c.toll_m } else { 0. });
                let cost = d + dist3(&g.position(e.0), &here) + risk + shut;
                if cost < left[from as usize] {
                    left[from as usize] = cost;
                    next[from as usize] = (at, u32::MAX);
                    open.push((std::cmp::Reverse(cost.to_bits()), from));
                }
            }
            for &k in ways.hops.get(&i).into_iter().flatten() {
                let h = &self.hops[k];
                let from = offset[h.a.0] + h.a.1 as usize;
                let shut = closed
                    .filter(|c| c.hops[k].is_some())
                    .map_or(0., |c| c.toll_m);
                let cost = d + h.cost + shut;
                if cost < left[from] {
                    left[from] = cost;
                    next[from] = (at, k as u32);
                    open.push((std::cmp::Reverse(cost.to_bits()), from as u32));
                }
            }
        }
        (starts.iter())
            .map(|s| (s.iter()).find(|&&s| left[s].is_finite() && left[s] <= until))
            .map(|s| s.map(|&s| self.walked(s, end, &next, offset, closed)))
            .collect()
    }

    /// The way `next` tells from `at` to `end`, added up in walking order.
    fn walked(
        &self,
        mut at: usize,
        end: usize,
        next: &[(u32, u32)],
        offset: &[usize],
        closed: Option<&Closed>,
    ) -> Arrival {
        let mut a = Arrival {
            m: 0.,
            cost_m: 0.,
            links: 0,
            needs: false,
            gates: Vec::new(),
            unchecked: false,
            no_way_in: false,
        };
        let live = closed.and_then(|c| c.live.as_ref());
        while at != end {
            let (to, hop) = next[at];
            if hop != u32::MAX {
                let k = hop as usize;
                let gate = closed.and_then(|c| c.hops[k]);
                let shut = gate.and(closed).map_or(0., |c| c.toll_m);
                a.cost_m = a.cost_m + self.hops[k].cost + shut;
                a.links += 1;
                a.needs |= self.links[self.hops[k].link].needs.is_some();
                a.unchecked |= gate.is_none() && live.is_some_and(|l| l.hops[k]);
                a.gates.extend(gate.into_iter().cloned());
            } else {
                let gi = offset.partition_point(|&o| o <= at) - 1;
                let (g, o) = (&self.graphs[gi], offset[gi]);
                let e = ((at - o) as u32, (to as usize - o) as u32);
                let len = dist3(&g.position(e.0), &g.position(e.1));
                let risk = g.reach_cost(e.0, e.1).unwrap_or_default();
                let shut = closed.map_or(0., |c| if c.edge(gi, e).0 { c.toll_m } else { 0. });
                a.m += len;
                a.cost_m = a.cost_m + len + risk + shut;
                a.no_way_in |= g.falls.obstructed(e.0, e.1);
                if let Some(c) = closed {
                    let gates = c.edges[gi].get(&e);
                    a.unchecked |=
                        gates.is_none() && live.is_some_and(|l| l.edges[gi].contains(&e));
                    // In the order `arrival` has them.
                    let gates = gates.into_iter().flatten().rev();
                    a.gates.extend(gates.map(|&g| g.clone()));
                }
            }
            at = to as usize;
        }
        a
    }

    fn arrival(
        &self,
        end: usize,
        offset: &[usize],
        closed: Option<&Closed>,
        scratch: &SpreadScratch,
    ) -> Arrival {
        let mut a = Arrival {
            m: scratch.at[end].metres,
            cost_m: scratch.at[end].cost,
            links: 0,
            needs: false,
            gates: Vec::new(),
            unchecked: false,
            no_way_in: false,
        };
        let live = closed.and_then(|c| c.live.as_ref());
        let mut at = scratch.at[end].last;
        while at != u32::MAX {
            let i = at as usize;
            let p = scratch.at[i].prev as usize;
            if scratch.at[i].hop != u32::MAX {
                let k = scratch.at[i].hop as usize;
                a.links += 1;
                a.needs |= self.links[self.hops[k].link].needs.is_some();
                let gate = closed.and_then(|c| c.hops[k]);
                a.unchecked |= gate.is_none() && live.is_some_and(|l| l.hops[k]);
                a.gates.extend(gate.into_iter().cloned());
            } else {
                let gi = offset.partition_point(|&o| o <= i) - 1;
                let e = ((p - offset[gi]) as u32, (i - offset[gi]) as u32);
                a.no_way_in |= self.graphs[gi].falls.obstructed(e.0, e.1);
                if let Some(c) = closed {
                    let gates = c.edges[gi].get(&e);
                    a.unchecked |=
                        gates.is_none() && live.is_some_and(|l| l.edges[gi].contains(&e));
                    a.gates
                        .extend(gates.into_iter().flatten().map(|&g| g.clone()));
                }
            }
            at = scratch.at[p].last;
        }
        a.gates.reverse();
        a
    }
}

#[cfg(test)]
mod tests {
    use super::super::{GraphBuilder, LEAP_COST_M, Link, LinkEnd, LinkKind};
    use super::*;
    use crate::ways::{GateKind, GateTable};
    use std::sync::Arc;

    const SIDE: u32 = 30;

    /// A field with no two ways of one length, some steps one way only. A
    /// wall with one door parts it, and a corner has a way out but none in.
    fn field(map: MapName) -> super::super::Graph {
        let mut b = GraphBuilder::default();
        for i in 0..SIDE * SIDE {
            let (x, y) = ((i % SIDE) as f32, (i / SIDE) as f32);
            let off = (i * 37 % 101) as f32 / 101.;
            b.add_node([x * 4. + off, y * 4. - off, off]);
        }
        let mut door = vec![];
        for i in 0..SIDE * SIDE {
            let (x, y) = (i % SIDE, i / SIDE);
            for j in [
                (x + 1 < SIDE).then_some(i + 1),
                (y + 1 < SIDE).then_some(i + SIDE),
            ] {
                let Some(j) = j else { continue };
                // The wall between columns 14 and 15.
                if x == 14 && j == i + 1 {
                    if y == 20 {
                        door = vec![(i, j, 0), (j, i, 0)];
                    } else {
                        continue;
                    }
                }
                if j != SIDE * SIDE - 1 && i % 7 != 3 {
                    b.add_edge(i, j);
                }
                b.add_edge(j, i);
            }
        }
        b.set_gates(GateTable {
            gates: vec![Gate {
                flags: vec![7],
                ..Gate::transition(GateKind::Event, 5, [58., 80., 0.], "test".into())
            }],
            edges: door,
            nodes: vec![],
        });
        let mut g = b.finish(map);
        g.set_leaps(&[(40, 41, LEAP_COST_M), (41, 40, LEAP_COST_M)]);
        g
    }

    #[test]
    fn a_search_back_from_a_goal_finds_what_the_searches_to_it_find() {
        let fields = [MapName::Overworld, MapName::Dlc].map(|m| Arc::new(field(m)));
        let end = |map, n: u32| LinkEnd {
            map,
            at: fields[0].position(n),
        };
        let link = Link {
            kind: LinkKind::Portal,
            from: end(MapName::Overworld, 5),
            to: end(MapName::Dlc, 500),
            two_way: false,
            needs: Some("a key".into()),
            entity: 1,
            name: None,
            gate: None,
            doubtful: false,
        };
        let world = World::new(fields.to_vec(), &[link]);
        let mut closed = world.closed_in(&WorldState::fresh());
        closed.toll_m = 300.;
        let ways = world.ways_in();
        let at = |m, n: u32| (m, fields[0].position(n), true);
        let sources: Vec<_> = (0..SIDE * SIDE)
            .step_by(13)
            .flat_map(|n| [at(MapName::Overworld, n), at(MapName::Dlc, n)])
            .collect();
        let (mut met, mut none, mut gated, mut linked) = (0, 0, 0, 0);
        // The last is the corner no step leads into.
        for goal in [0, 317, 610, 871, SIDE * SIDE - 1] {
            for map in [MapName::Overworld, MapName::Dlc] {
                for closed in [None, Some(&closed)] {
                    let g = Goal {
                        at: [fields[0].position(goal)[0], fields[0].position(goal)[1]],
                        h: Some(fields[0].position(goal)[2]),
                    };
                    let node = world.end_node(map, g);
                    let ground = world.ground(closed);
                    let back = world.gather(node, &sources, closed, &ways, None);
                    for (s, b) in sources.iter().zip(back) {
                        let mut scratch = SpreadScratch::default();
                        let goals = [(0, node)];
                        let dead = Dead::default();
                        let there = world
                            .spread(s.0, s.1, true, &goals, closed, &ground, &dead, &mut scratch)
                            .unwrap();
                        let (a, b) = match (&there[0], &b) {
                            (Some(a), Some(b)) => (a, b),
                            (a, b) => {
                                assert!(a.is_none() && b.is_none(), "{s:?} {goal} {map:?}");
                                none += 1;
                                continue;
                            }
                        };
                        assert!((a.cost_m - b.cost_m).abs() < 0.01, "{a:?} {b:?}");
                        assert!((a.m - b.m).abs() < 0.01, "{a:?} {b:?}");
                        let rest = |a: &Arrival| {
                            (a.links, a.needs, a.gates.clone(), a.unchecked, a.no_way_in)
                        };
                        assert_eq!(rest(a), rest(b));
                        met += 1;
                        gated += a.gates.len();
                        linked += a.links;
                    }
                }
            }
        }
        assert!(met > 500 && none > 100 && gated > 50 && linked > 50);
    }
}
