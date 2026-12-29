//! Floor that is only there while a lift stands at it.
//!
//! The network was read with every platform drawn at one of its stops, and
//! joins the ground on both sides across it. With the platform at the other
//! stop there is an open shaft. These points count only while the platform
//! is seen standing there; the lift's own ride is not touched.
//!
//! Each point was compared with the game's shapes: no fixed floor within
//! 3 m below it. A plan (no running game) and a world not read yet keep
//! them all.

use super::{Graph, Link, MapName, Point};
use crate::ways::{Gate, WorldState};
use std::collections::HashMap;

/// Map, platform, whether it is the upper stop, the open shaft (from x, to x,
/// from y, to y: a part with no fixed floor anywhere), the points over it.
type Row = (MapName, u32, bool, [f32; 4], &'static [Point]);

/// A point of the table and the network's are the same within this (m).
const SAME_M: f32 = 0.3;

fn same(a: &Point, b: &Point) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= SAME_M)
}

/// A step this near the stop's height stays on its floor (m).
const LEVEL_M: f32 = 1.5;

/// No floor was found this far below an open shaft's stop, so a step from the
/// stop's floor to one less far below it on the other side needs the platform (m).
const RIM_M: f32 = 3.;

/// Whether the line `p` -> `q`, seen from above, passes over the hole.
fn crosses(hole: &[f32; 4], p: &Point, q: &Point) -> bool {
    let (mut from, mut to) = (0f32, 1f32);
    for i in 0..2 {
        let (d, lo, hi) = (q[i] - p[i], hole[2 * i] - p[i], hole[2 * i + 1] - p[i]);
        if d == 0. {
            if lo >= 0. || hi <= 0. {
                return false;
            }
            continue;
        }
        let (a, b) = (lo / d, hi / d);
        (from, to) = (from.max(a.min(b)), to.min(a.max(b)));
    }
    from < to
}

/// How far from where a ride lets out its platform is walked across (m).
const AROUND_M: f32 = 25.;

/// No step of the network onto a platform is longer (m).
const STEP_M: f32 = 40.;

/// Set once the Erdtree burns: the Royal Capital's lifts (m11_00) are gone,
/// the Ashen Capital's (m11_05) are there.
const ERDTREE_BURNT: u32 = 300;

/// Whether `platform` is a lift of the Leyndell the world is not in.
pub(crate) fn other_city(platform: u32, state: &WorldState) -> bool {
    match platform / 10_000 {
        1100 => state.flags.contains(&ERDTREE_BURNT),
        1105 => !state.flags.contains(&ERDTREE_BURNT),
        _ => false,
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Shafts {
    lifts: Vec<Gate>,
    /// The stop each row is about.
    stops: Vec<Point>,
    /// The open shaft of each row.
    holes: Vec<[f32; 4]>,
    /// Point of the network -> its lift.
    nodes: HashMap<u32, usize>,
    /// The steps onto them from beside the platform.
    onto: Vec<(u32, u32, usize)>,
}

/// The shortest walk to a point across a platform that has just arrived.
struct DeckWalk {
    before: u32,
    m: f32,
    /// A step onto it is shut while the platform is away.
    shut: bool,
}

impl Graph {
    /// Finds the points of [`ROWS`] in this map's network, with the lifts
    /// of `links` whose platform the game's flags tell.
    pub(crate) fn set_shafts(&mut self, links: &[Link]) {
        self.join_shafts(ROWS, links);
    }

    pub(super) fn join_shafts(&mut self, rows: &[Row], links: &[Link]) {
        let mut shafts = Shafts::default();
        let mut holes = Vec::new();
        for &(_, platform, upper, hole, at) in rows.iter().filter(|r| r.0 == self.map) {
            let stop = |g: &Gate| {
                let l = g.lift.as_ref()?;
                // Without its flags or a stop nothing is known of it.
                let known = l.platform == platform && l.position != 0 && l.moving != 0;
                let (upper_at, lower_at) = (l.upper.filter(|_| known)?, l.lower?);
                Some(if upper { upper_at } else { lower_at })
                    .filter(|s| at.iter().all(|p| l.level(s, p)))
            };
            let mut gates = links.iter().filter_map(|l| l.gate.as_ref());
            let gate = gates.find(|g| stop(g).is_some());
            let Some(gate) = gate else { continue };
            let i = shafts.lifts.len();
            shafts.lifts.push(gate.clone());
            shafts.stops.extend(stop(gate));
            holes.push((hole, stop(gate).map_or(0., |p| p[2])));
            for p in at {
                // `near` looks into whole cells.
                let at = self.near(p[0], p[1], SAME_M);
                shafts
                    .nodes
                    .extend(at.filter(|&n| same(&self.position(n), p)).map(|n| (n, i)));
            }
            // The calculated network has points of its own on the platform.
            let h = stop(gate).map_or(0., |p| p[2]);
            let mid = [(hole[0] + hole[1]) / 2., (hole[2] + hole[3]) / 2.];
            let half = (hole[1] - hole[0]).max(hole[3] - hole[2]);
            let over = |p: Point| {
                (hole[0]..=hole[1]).contains(&p[0])
                    && (hole[2]..=hole[3]).contains(&p[1])
                    && (p[2] - h).abs() < LEVEL_M
            };
            let own = self.near(mid[0], mid[1], half);
            let own = own.filter(|&n| self.exact_node(n) && over(self.position(n)));
            shafts.nodes.extend(own.map(|n| (n, i)));
        }
        for (i, &(hole, h)) in holes.iter().enumerate() {
            let mid = [(hole[0] + hole[1]) / 2., (hole[2] + hole[3]) / 2.];
            // Who stands on the platform has it under their feet.
            let beside = |a: &u32| shafts.nodes.get(a) != Some(&i);
            for a in self.near(mid[0], mid[1], STEP_M).filter(beside) {
                let p = self.position(a);
                for b in self.edges(a) {
                    let q = self.position(b);
                    // A step without a point on the platform crosses it.
                    let (dp, dq) = ((p[2] - h).abs(), (q[2] - h).abs());
                    let level = dp.min(dq) < LEVEL_M && dp.max(dq) < RIM_M;
                    if shafts.nodes.get(&b) == Some(&i) || (level && crosses(&hole, &p, &q)) {
                        shafts.onto.push((a, b, i));
                    }
                }
            }
        }
        shafts.holes = holes.iter().map(|h| h.0).collect();
        shafts.onto.sort_unstable();
        self.shafts = std::sync::Arc::new(shafts);
    }

    /// The flags that tell where the platforms of this map stand.
    pub(crate) fn shaft_flags(&self) -> impl Iterator<Item = u32> + '_ {
        (self.shafts.lifts.iter())
            .filter_map(|g| g.lift.as_ref())
            .flat_map(|l| [l.position, l.moving])
    }

    /// The rows of the table this network does not hold in full.
    #[cfg(test)]
    pub(crate) fn shafts_missing(&self) -> Vec<(u32, Point)> {
        let held = |p: &Point| (self.shafts.nodes.keys()).any(|&n| same(&self.position(n), p));
        let rows = ROWS.iter().filter(|r| r.0 == self.map);
        // Where the calculated network stands, its points are found by the hole.
        let new = |p: &Point| {
            (self.near(p[0], p[1], 6.))
                .any(|n| self.exact_node(n) && (self.position(n)[2] - p[2]).abs() < LEVEL_M)
        };
        rows.flat_map(|r| {
            r.4.iter()
                .filter(|p| !held(p) && !new(p))
                .map(|p| (r.1, *p))
        })
        .collect()
    }

    /// Each platform with steps of the calculated network over its open shaft:
    /// how many there are, how many points on it, and the steps that stay open
    /// while it is away.
    #[cfg(test)]
    pub(crate) fn shafts_open_on_the_calculated(&self) -> Vec<(u32, usize, usize, usize)> {
        let mut all = Vec::new();
        for (i, hole) in self.shafts.holes.iter().enumerate() {
            let h = self.shafts.stops[i][2];
            let mid = [(hole[0] + hole[1]) / 2., (hole[2] + hole[3]) / 2.];
            let on = |n: u32| self.shafts.nodes.get(&n) == Some(&i);
            let (mut steps, mut left) = (0, 0);
            for a in self
                .near(mid[0], mid[1], STEP_M)
                .filter(|&a| self.exact_node(a) && !on(a))
            {
                for b in self.edges(a) {
                    let (p, q) = (self.position(a), self.position(b));
                    let level = (p[2] - h).abs() < LEVEL_M && (q[2] - h).abs() < LEVEL_M;
                    if level && crosses(hole, &p, &q) {
                        steps += 1;
                        left += usize::from(self.shafts.onto.binary_search(&(a, b, i)).is_err());
                    }
                }
            }
            let points =
                (self.shafts.nodes.iter()).filter(|&(&n, &k)| k == i && self.exact_node(n));
            all.push((self.shafts.lifts[i].id, steps, points.count(), left));
        }
        all
    }

    pub(super) fn has_shafts(&self) -> bool {
        !self.shafts.lifts.is_empty()
    }

    /// The steps that lead onto or over a platform not seen standing there.
    pub(super) fn open_steps(&self, state: &WorldState) -> impl Iterator<Item = (u32, u32, usize)> {
        let away: Vec<bool> = (self.shafts.lifts.iter().enumerate())
            .map(|(i, _)| state.live() && !self.stands(i, state))
            .collect();
        (self.shafts.onto.iter())
            .copied()
            .filter(move |s| away[s.2])
    }

    /// The ground reached from `from`, where a ride of `platform` lets out,
    /// by the steps that are shut while it is away, and how far it is (m).
    pub(super) fn over_platform(&self, platform: u32, from: u32) -> Vec<(u32, f32)> {
        let mut over: Vec<_> = (self.deck_walks(platform, from).into_iter())
            .filter(|(_, w)| w.shut)
            .map(|(n, w)| (n, w.m))
            .collect();
        over.sort_unstable_by_key(|o| o.0);
        over
    }

    /// The ground from which a step that is shut while `platform` is away
    /// leads to `to`, where it is boarded, and how far that is (m). Who
    /// calls the lift goes there, not onto the missing platform.
    pub(super) fn beside_platform(&self, platform: u32, to: u32) -> Vec<(u32, f32)> {
        let steps = self.shut_steps(platform, to);
        if steps.is_empty() {
            return Vec::new();
        }
        let at = self.position(to);
        let mut into: HashMap<u32, Vec<u32>> = HashMap::new();
        for a in self.near(at[0], at[1], AROUND_M) {
            for b in self.edges(a) {
                into.entry(b).or_default().push(a);
            }
        }
        for &(a, b) in &steps {
            into.entry(b).or_default().push(a);
        }
        let mut walks = HashMap::from([(to, 0f32)]);
        let mut next = vec![to];
        while let Some(b) = next.pop() {
            let q = self.position(b);
            for &a in into.get(&b).into_iter().flatten() {
                let m = walks[&b] + crate::paths::dist3(&self.position(a), &q);
                if m <= AROUND_M && walks.get(&a).is_none_or(|&w| w > m) {
                    walks.insert(a, m);
                    next.push(a);
                }
            }
        }
        let mut beside: Vec<_> = (steps.iter())
            .map(|s| s.0)
            .filter(|a| !self.shafts.nodes.contains_key(a))
            .filter_map(|a| Some((a, *walks.get(&a)?)))
            .collect();
        beside.sort_unstable_by_key(|b| b.0);
        beside.dedup_by_key(|b| b.0);
        beside
    }

    /// The steps shut at the stop of `platform` on the floor of `node`.
    fn shut_steps(&self, platform: u32, node: u32) -> Vec<(u32, u32)> {
        let s = &self.shafts;
        let at = self.position(node);
        (self.shut.iter())
            .filter(|&&(_, _, i)| {
                (s.lifts[i].lift.as_ref())
                    .is_some_and(|l| l.platform == platform && l.level(&s.stops[i], &at))
            })
            .map(|&(a, b, _)| (a, b))
            .collect()
    }

    /// Whether `at` is reached from `end` although the best ground by it is
    /// not: a platform is away there, steps within `r` of `at` on its floor
    /// are shut for it, and `at` is not across the open shaft.
    pub(crate) fn beside_shaft(&self, end: &Point, at: &Point, r: f32) -> bool {
        let mut shut = self.open_holes(at, r).peekable();
        // Round a corner of the shaft is still beside it.
        let across = |[x0, x1, y0, y1]: [f32; 4]| {
            let (x, y) = (((x1 - x0) / 4.).min(1.), ((y1 - y0) / 4.).min(1.));
            crosses(&[x0 + x, x1 - x, y0 + y, y1 - y], end, at)
        };
        shut.peek().is_some() && !shut.any(across)
    }

    /// The shafts whose missing platform shuts a step within `r` of `at`, on
    /// its floor.
    pub(crate) fn open_holes(&self, at: &Point, r: f32) -> impl Iterator<Item = [f32; 4]> + '_ {
        let at = *at;
        let by = move |n: u32| {
            let p = self.position(n);
            (p[0] - at[0]).hypot(p[1] - at[1]) <= r && (p[2] - at[2]).abs() <= LEVEL_M
        };
        (self.shut.iter())
            .filter(move |&&(a, b, _)| by(a) || by(b))
            .map(|s| self.shafts.holes[s.2])
    }

    /// The points of that walk, from `from` to the last one before `to`.
    pub(super) fn deck_line(&self, platform: u32, from: u32, to: u32) -> Vec<Point> {
        let walks = self.deck_walks(platform, from);
        let mut line = Vec::new();
        let mut n = to;
        while n != from {
            let Some(w) = walks.get(&n) else {
                return Vec::new();
            };
            n = w.before;
            line.push(self.position(n));
        }
        line.reverse();
        line
    }

    fn deck_walks(&self, platform: u32, from: u32) -> HashMap<u32, DeckWalk> {
        let steps = self.shut_steps(platform, from);
        if steps.is_empty() {
            return HashMap::new();
        }
        let start = DeckWalk {
            before: from,
            m: 0.,
            shut: false,
        };
        let mut walks = HashMap::from([(from, start)]);
        let mut next = vec![from];
        while let Some(a) = next.pop() {
            let p = self.position(a);
            let shut = steps.iter().filter(|s| s.0 == a).map(|s| (s.1, true));
            for (b, shut) in self.edges(a).map(|b| (b, false)).chain(shut) {
                let q = self.position(b);
                let m = walks[&a].m + crate::paths::dist3(&p, &q);
                if m > AROUND_M || walks.get(&b).is_some_and(|w| w.m <= m) {
                    continue;
                }
                // A shorter walk found later may come by an open step.
                let shut = shut || walks.get(&b).is_some_and(|w| w.shut);
                walks.insert(b, DeckWalk { before: a, m, shut });
                next.push(b);
            }
        }
        walks
    }

    /// The lift missing under the step `a` -> `b`, see [`Self::open_steps`].
    pub(super) fn open_shaft(&self, a: u32, b: u32, state: &WorldState) -> Option<&Gate> {
        let onto = &self.shafts.onto;
        let first = onto.partition_point(|s| (s.0, s.1) < (a, b));
        // Two lifts share a shaft in Leyndell, one before and one after the fire.
        let mut over = onto[first..].iter().take_while(|s| (s.0, s.1) == (a, b));
        let &(_, _, i) = over.find(|s| state.live() && !self.stands(s.2, state))?;
        Some(&self.shafts.lifts[i])
    }

    /// Whether the platform is seen at the stop the row is about, or belongs
    /// to the state of Leyndell the world is not in: then its flags tell
    /// nothing, and it opens no shaft.
    fn stands(&self, i: usize, state: &WorldState) -> bool {
        let s = &self.shafts;
        (s.lifts[i].lift.as_ref())
            .is_some_and(|l| other_city(l.platform, state) || l.stands_at(&s.stops[i], state))
    }

    pub(super) fn has_floor(&self, node: u32) -> bool {
        self.no_floor.is_empty() || self.no_floor.binary_search(&node).is_err()
    }

    /// The points over a shaft whose platform rests at its other stop. While
    /// it moves they stay: the player may be on it.
    pub(super) fn open_shafts(&self, state: &WorldState) -> Vec<u32> {
        let mut out: Vec<u32> = (self.shafts.nodes.iter())
            .filter(|&(_, &i)| {
                state.live()
                    && !self.stands(i, state)
                    && (self.shafts.lifts[i].lift.as_ref())
                        .is_some_and(|l| !state.flags.contains(&l.moving))
            })
            .map(|(&n, _)| n)
            .collect();
        out.sort_unstable();
        out
    }
}

#[rustfmt::skip]
const ROWS: &[Row] = &[
    (MapName::Overworld, 11001510, false, [4454.5, 4459., 3539., 3544.], &[]),
    (MapName::Overworld, 11001510, true, [4454., 4459., 3539., 3544.], &[]),
    (MapName::Overworld, 11001525, false, [4294., 4296.5, 3679., 3682.], &[]),
    (MapName::Overworld, 11001525, true, [4295., 4296.5, 3679., 3682.5], &[]),
    (MapName::Overworld, 11001610, true, [4447.5, 4450., 3293.5, 3296.], &[]),
    (MapName::Overworld, 11051525, false, [4294., 4296.5, 3679., 3682.], &[]),
    (MapName::Overworld, 11051525, true, [4295., 4296.5, 3679., 3682.5], &[]),
    (MapName::Overworld, 11051610, true, [4447.5, 4450., 3293.5, 3296.], &[]),
    (MapName::Overworld, 16001530, true, [2149., 2154., 3057., 3059.], &[]),
    (MapName::Overworld, 30101515, false, [4397., 4400.5, 3335.5, 3338.5], &[]),
    (MapName::Overworld, 32001510, false, [4001.5, 4006.5, 8140., 8144.5], &[[4005., 8140.25, -8.]]),
    (MapName::Overworld, 32011510, false, [3823.5, 3827.5, 7027.5, 7031.], &[[3824.5, 7031.1, 33.35], [3827.5, 7028.3, 33.35]]),
    (MapName::Overworld, 32011510, true, [3823.5, 3827., 7026.5, 7031.], &[[3823.7, 7027.3, 69.3], [3825.7, 7028.9, 69.3], [3825.75, 7029., 69.5]]),
    (MapName::Overworld, 32011515, false, [3810.5, 3814., 6939., 6942.5], &[[3810.25, 6939.5, -6.75], [3810.3, 6939.5, -6.75], [3812.5, 6938.5, -6.75]]),
    (MapName::Overworld, 32011515, true, [3810., 3814., 6938., 6942.], &[[3809.7, 6939.7, 29.4], [3813.25, 6940.75, 29.5], [3813.3, 6940.7, 29.4]]),
    (MapName::Overworld, 32011520, false, [3784.5, 3788.5, 7003.5, 7007.], &[[3786.9, 7004.3, -29.75], [3787., 7004.25, -29.75]]),
    (MapName::Overworld, 32011520, true, [3783., 3787., 7004.5, 7008.5], &[[3783.3, 7004.7, 6.35], [3783.9, 7005.1, 6.35], [3784.5, 7006.1, 6.35], [3784.5, 7006.5, 6.35], [3784.9, 7004.5, 6.35], [3785.5, 7007.5, 6.35], [3785.5, 7007.9, 6.35], [3786.1, 7008.5, 6.35], [3787.7, 7005.3, 6.35], [3787.75, 7005.25, 6.25]]),
    (MapName::Overworld, 32021510, false, [2338., 2342.5, 4451.5, 4456.5], &[[2341., 4451.75, 207.25]]),
    (MapName::Overworld, 32021510, true, [2337.5, 2342.5, 4451.5, 4456.5], &[[2339., 4455.25, 243.25]]),
    (MapName::Overworld, 32021515, false, [2441.5, 2446.5, 4485.5, 4490.5], &[[2443.25, 4488., 155.25]]),
    (MapName::Overworld, 32021520, true, [2484.5, 2489.5, 4481.5, 4486.5], &[[2485.5, 4484.75, 189.5]]),
    (MapName::Overworld, 32041510, false, [2752., 2756.5, 3040.5, 3044.5], &[[2753.75, 3043.75, 696.5]]),
    (MapName::Overworld, 32051510, false, [3401., 3406., 3173., 3178.], &[[3404.25, 3173.25, 778.]]),
    (MapName::Overworld, 32111510, true, [5035.5, 5040.5, 2453.5, 2458.], &[]),
    (MapName::Overworld, 34111515, false, [2924.5, 2928., 5247., 5250.5], &[]),
    (MapName::Overworld, 35001510, false, [4431., 4434.5, 3480., 3484.], &[[4434.25, 3481.25, 809.25]]),
    (MapName::Overworld, 35001515, false, [4365., 4368., 3587., 3589.], &[]),
    (MapName::Overworld, 35001515, true, [4365., 4369., 3585.5, 3589.], &[]),
    (MapName::Overworld, 39201510, true, [2574., 2578.5, 3596., 3601.], &[[2574.5, 3600.5, 426.25], [2577., 3600.5, 426.25]]),
    (MapName::Overworld, 39201515, false, [2472.5, 2478., 3630.5, 3635.], &[[2476.5, 3633., 481.5]]),
    (MapName::Overworld, 39201515, true, [2474.5, 2478.5, 3629., 3633.], &[[2473.75, 3632.75, 516.25], [2477.25, 3631.25, 516.25]]),
    (MapName::Overworld, 39201520, false, [2341.5, 2348.5, 3555.5, 3562.5], &[[2343.5, 3556.5, 523.75], [2344., 3555.75, 523.75], [2346.75, 3561.75, 523.75], [2348.25, 3557.75, 523.75]]),
    (MapName::Overworld, 39201525, false, [2648.5, 2653.5, 3640.5, 3645.5], &[[2650., 3645., 282.5]]),
    (MapName::Overworld, 1035501510, false, [2005., 2011.5, 3775., 3782.], &[[2005.5, 3775.7, 359.3], [2005.7, 3781.1, 359.25], [2006.9, 3781.9, 359.25], [2007.5, 3781.9, 359.3], [2009.5, 3774.9, 359.3], [2010.9, 3781.7, 359.3], [2011.1, 3780.3, 359.3]]),
    (MapName::Overworld, 1035501510, true, [2005., 2011.5, 3775., 3782.], &[[2005.7, 3781.3, 406.5], [2009.7, 3774.9, 406.5], [2011.5, 3780.9, 406.5]]),
    (MapName::Overworld, 1043311510, false, [4052.5, 4059.5, 8588., 8595.], &[[4057.1, 8587.7, 14.45], [4058.1, 8588.5, 14.25]]),
    (MapName::Overworld, 1043311510, true, [4053., 4057.5, 8588., 8595.], &[[4052.3, 8590.1, 92.55], [4054.3, 8588.5, 92.65]]),
    (MapName::Overworld, 1051361510, false, [6071.5, 6078.5, 7166., 7173.], &[[6078.75, 7168.5, 15.25]]),
    (MapName::Overworld, 1051361510, true, [6071.5, 6078.5, 7166., 7173.], &[[6072.5, 7168.25, 100.5], [6074., 7166.25, 100.5]]),
    (MapName::Overworld, 1051571510, false, [6095., 6101.5, 1762., 1768.5], &[]),
    (MapName::Overworld, 1051571510, true, [6095., 6101.5, 1762.5, 1768.5], &[[6095.5, 1762.75, 1626.]]),
    (MapName::Overworld, 1051581510, false, [6091., 6097.5, 1662., 1668.5], &[[6093.5, 1668.5, 1636.], [6095.3, 1668.3, 1636.05]]),
    (MapName::Overworld, 1051581510, true, [6091., 6097.5, 1662., 1668.5], &[]),
    (MapName::Underground, 12071525, false, [4574., 4578., 7025.5, 7029.5], &[]),
    (MapName::Dlc, 20001510, false, [4246., 4249.5, 5382.5, 5386.], &[[4248.25, 5386.5, 476.75], [4250., 5383.5, 476.75]]),
    (MapName::Dlc, 20001510, true, [4246., 4249., 5382.5, 5386.], &[[4248., 5384.25, 501.75], [4248.5, 5386.75, 502.]]),
    (MapName::Dlc, 20001520, false, [4215., 4225., 5323., 5334.], &[[4215.25, 5323.25, 567.59], [4212.75, 5326.75, 567.59], [4214.75, 5324.75, 567.59], [4214.75, 5326.75, 567.59], [4218.75, 5321.25, 567.59], [4218.75, 5322.75, 567.59], [4216.75, 5324.75, 567.59], [4216.75, 5326.75, 567.59], [4218.75, 5324.75, 567.59], [4218.75, 5326.75, 567.59], [4220.75, 5324.75, 567.59], [4222.75, 5326.75, 567.59], [4212.75, 5328.75, 567.59], [4214.75, 5329.25, 567.59], [4214.75, 5330.75, 567.59], [4214.75, 5332.75, 567.59], [4215.75, 5334.25, 567.59], [4216.75, 5328.75, 567.59], [4216.75, 5330.75, 567.59], [4218.75, 5328.75, 567.59], [4218.75, 5330.75, 567.59], [4216.75, 5332.75, 567.59], [4216.75, 5334.75, 567.59], [4218.75, 5332.75, 567.59], [4218.75, 5335.75, 567.59], [4220.75, 5328.75, 567.59], [4220.75, 5330.75, 567.59], [4222.75, 5328.75, 567.59], [4222.75, 5330.75, 567.59], [4220.75, 5332.75, 567.59], [4220.75, 5334.75, 567.59], [4222.75, 5332.75, 567.59], [4222.75, 5334.75, 567.59], [4223.25, 5336.25, 567.59], [4224.75, 5324.75, 567.59], [4224.75, 5326.75, 567.59], [4226.75, 5326.75, 567.59], [4224.25, 5328.75, 567.59], [4224.75, 5330.75, 567.59], [4226.75, 5328.75, 567.59], [4226.75, 5330.75, 567.59], [4224.75, 5332.75, 567.59], [4226.25, 5332.75, 567.59]]),
    (MapName::Dlc, 20011510, false, [4275.5, 4282.5, 5183.5, 5190.5], &[[4279.75, 5192.75, 627.5], [4281.75, 5188.75, 627.5]]),
    (MapName::Dlc, 20011510, true, [4275.5, 4282.5, 5184., 5190.5], &[[4277., 5188.5, 661.75], [4282.5, 5185.5, 662.]]),
    (MapName::Dlc, 20011515, false, [4053.5, 4058., 5143.5, 5148.], &[[4054.75, 5143., 735.5], [4055.25, 5147., 735.5], [4056.5, 5143.75, 735.5], [4057.5, 5146.5, 735.5]]),
    (MapName::Dlc, 20011515, true, [4053.5, 4058., 5143.5, 5148.], &[[4053.25, 5146.5, 779.25], [4056., 5144., 779.25], [4056.5, 5143.75, 779.25], [4057.5, 5147.25, 779.25]]),
    (MapName::Dlc, 20011520, false, [4180.5, 4188.5, 5338.5, 5346.], &[[4184., 5342., 830.75], [4185.5, 5346.5, 830.75], [4187.75, 5340.25, 831.]]),
    (MapName::Dlc, 20011535, false, [4218., 4221.5, 5263.5, 5267.], &[[4219.25, 5263.75, 604.], [4219.5, 5266.75, 603.75]]),
    (MapName::Dlc, 21001510, true, [5346.5, 5356., 4536.5, 4546.], &[[5349., 4546., 588.5], [5349.75, 4542., 588.25], [5352., 4544.25, 588.5], [5352.75, 4547., 588.75], [5355.75, 4538.25, 588.25]]),
    (MapName::Dlc, 21001515, false, [5471., 5480., 4397., 4406.5], &[[5476., 4403.5, 614.], [5476.5, 4395.25, 614.]]),
    (MapName::Dlc, 21001515, true, [5468.5, 5482., 4395., 4408.5], &[]),
    (MapName::Dlc, 21001520, false, [5572., 5574.5, 4427.5, 4430.], &[]),
    (MapName::Dlc, 21001530, true, [5671.5, 5676.5, 4453., 4457.], &[[5671.75, 4456., 479.75]]),
    (MapName::Dlc, 21001535, false, [5548., 5555., 4369.5, 4376.5], &[]),
    (MapName::Dlc, 21001535, true, [5546.5, 5556.5, 4368., 4377.5], &[[5554.25, 4367.75, 709.], [5554.5, 4377.75, 709.]]),
    (MapName::Dlc, 21011525, true, [5516., 5523., 4376., 4379.], &[]),
    (MapName::Dlc, 21021510, false, [4898., 4903., 4417.5, 4422.5], &[[4898.75, 4420.75, 575.5], [4900.5, 4424.25, 575.5], [4900.75, 4420.5, 575.], [4904.25, 4420.5, 575.5]]),
    (MapName::Dlc, 21021510, true, [4898., 4903., 4417.5, 4422.5], &[[4897.75, 4418., 635.25], [4899., 4419.5, 635.5], [4900.5, 4421.25, 635.25]]),
    (MapName::Dlc, 40001510, false, [4742., 4745., 4674.5, 4677.5], &[]),
    (MapName::Dlc, 40001520, false, [4898.5, 4901.5, 4774., 4777.], &[]),
    (MapName::Dlc, 40011510, false, [4323., 4325.5, 4740., 4742.5], &[]),
    (MapName::Dlc, 40021515, false, [6031., 6034., 5312., 5315.], &[]),
    (MapName::Dlc, 40021520, false, [6087., 6090., 5277.5, 5280.5], &[]),
    (MapName::Dlc, 2044451515, false, [4275., 4283., 4965.5, 4974.], &[]),
    (MapName::Dlc, 2044461510, false, [4220.5, 4229., 4690., 4698.], &[[4221.75, 4693., 584.]]),
    (MapName::Dlc, 2044461510, true, [4220.5, 4229., 4690., 4698.], &[[4220., 4692., 604.], [4228.75, 4690.25, 604.]]),
    (MapName::Dlc, 2044471510, false, [4236., 4244., 4588.5, 4597.], &[]),
    (MapName::Dlc, 2047471510, false, [4944., 4952., 4558.5, 4566.5], &[]),
    (MapName::Dlc, 2047471510, true, [4944., 4952., 4558.5, 4566.5], &[]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::decks::Deck;
    use crate::paths::{GraphBuilder, World};

    #[test]
    fn an_open_shaft_lies_under_its_platform() {
        for &(map, platform, _, hole, _) in ROWS {
            // These outlines were not read in full.
            let Some(deck) = Deck::of(map, platform) else {
                assert!([11051525, 11051610, 12071525, 16001530, 20001520].contains(&platform));
                continue;
            };
            assert!(deck.carries(&[hole[0], hole[2], 0.]), "{platform}");
            assert!(deck.carries(&[hole[1], hole[3], 0.]), "{platform}");
        }
    }

    const DECK: Point = [100., 100., 50.];
    const HOLE: [f32; 4] = [98., 102., 98., 102.];

    /// Ground on both sides of a platform at its upper stop, a way round it
    /// when `round`, and the lift to the floor below.
    fn shaft(round: bool) -> (Graph, Vec<Link>, [u32; 3]) {
        let mut b = GraphBuilder::default();
        let west = b.add_node([95., 100., 50.]);
        let deck = b.add_node(DECK);
        let east = b.add_node([105., 100., 50.]);
        let foot = b.add_node([104., 104., 10.]);
        let far = b.add_node([110., 104., 10.]);
        for (p, q) in [(west, deck), (deck, east), (foot, far)] {
            b.add_edge(p, q);
            b.add_edge(q, p);
        }
        if round {
            let south = b.add_node([100., 120., 50.]);
            for (p, q) in [(west, south), (south, east)] {
                b.add_edge(p, q);
                b.add_edge(q, p);
            }
        }
        let links: Vec<Link> = serde_json::from_str(
            r#"[{"kind":"lift","entity":7,"two_way":true,
            "from":{"map":"overworld","at":[97,100,50]},
            "to":{"map":"overworld","at":[104,104,10]},
            "gate":{"kind":"lift","source":"","id":7,"flags":[],"at":[97,100,50],
                "lift":{"platform":6,"position":5,"moving":4,
                    "upper":[97,100,50],"lower":[104,104,10]}}}]"#,
        )
        .unwrap();
        let mut g = b.finish(MapName::Overworld);
        g.join_shafts(&[(MapName::Overworld, 6, true, HOLE, &[DECK])], &links);
        (g, links, [west, deck, east])
    }

    fn state(flags: &[u32]) -> WorldState {
        let mut s = WorldState::observed();
        s.flags.extend(flags);
        s
    }

    fn walk(g: &Graph) -> Option<Vec<Point>> {
        let f = g
            .find([95., 100., 50.], true, [105., 100.], Some(50.))
            .ok()?;
        (!f.ends_short).then_some(f.points)
    }

    #[test]
    fn a_platform_that_is_away_is_walked_round() {
        let (g, _, [_, deck, _]) = shaft(true);
        let there = g.with_state(&state(&[5]));
        let there = there.as_ref().unwrap_or(&g);
        assert!(walk(there).unwrap().iter().all(|p| p[1] < 101.));
        let away = g.with_state(&state(&[])).unwrap();
        assert!(walk(&away).unwrap().iter().any(|p| p[1] > 119.));
        // Only the platform's own point, none beside it.
        assert_eq!(g.shafts.nodes.len(), 1);
        assert!(!away.has_floor(deck) && there.has_floor(deck));
    }

    #[test]
    fn without_a_way_round_the_lift_is_called() {
        let (g, _, [west, ..]) = shaft(false);
        let s = state(&[]);
        assert!(walk(&g.with_state(&s).unwrap()).is_none());
        let f = g
            .find([95., 100., 50.], true, [105., 100.], Some(50.))
            .unwrap();
        let (b, points, _) = g.blocked_prefix(&f, &s).unwrap();
        assert_eq!((b.kind, b.id), (crate::ways::GateKind::Lift, 7));
        assert_eq!(points.last(), Some(&g.position(west)));
        assert!(b.says.to_lowercase().contains("lift"), "{}", b.says);
    }

    #[test]
    fn a_step_across_without_a_point_on_the_platform_is_shut_too() {
        let mut b = GraphBuilder::default();
        let ids = [
            [95., 100., 50.],
            [105., 101., 50.],
            [95., 110., 50.],
            [105., 110., 50.],
        ];
        let [west, east, west2, east2] = ids.map(|p| b.add_node(p));
        b.add_edge(west, east);
        b.add_edge(west2, east2);
        let (_, links, _) = shaft(false);
        let mut g = b.finish(MapName::Overworld);
        g.join_shafts(&[(MapName::Overworld, 6, true, HOLE, &[])], &links);
        let away = g.with_state(&state(&[])).unwrap();
        assert!(!away.edges(west).contains(&east) && away.edges(west2).contains(&east2));
        // A lever beside the shaft is reached from its own side only.
        let lever = [96., 100., 50.];
        assert!(away.beside_shaft(&[95., 100., 50.], &lever, 8.));
        assert!(!away.beside_shaft(&[105., 101., 50.], &lever, 8.));
        assert!(!away.beside_shaft(&[95., 100., 50.], &[96., 100., 10.], 8.));
        assert!(!g.beside_shaft(&[95., 100., 50.], &lever, 8.));
        // Round a corner of the shaft too.
        assert!(away.beside_shaft(&[101., 103., 50.], &[96., 100.5, 50.], 8.));
        let there = state(&[5]);
        assert!(g.open_steps(&there).next().is_none());
    }

    /// The far rim lies 2 m lower at the Leyndell lift 11001510: the platform
    /// is needed all the same. The ride itself and a way 10 m below are not
    /// steps of this floor.
    #[test]
    fn a_step_across_to_a_lower_rim_is_shut_too() {
        let mut b = GraphBuilder::default();
        let ids = [
            [95., 100., 50.],
            [105., 100., 48.],
            [105., 100., 40.],
            [95., 100., 40.],
        ];
        let [west, rim, foot, under] = ids.map(|p| b.add_node(p));
        for (p, q) in [(west, rim), (rim, west), (west, foot), (under, foot)] {
            b.add_edge(p, q);
        }
        let (_, links, _) = shaft(false);
        let mut g = b.finish(MapName::Overworld);
        g.join_shafts(&[(MapName::Overworld, 6, true, HOLE, &[])], &links);
        let away = g.with_state(&state(&[])).unwrap();
        assert!(!away.edges(west).contains(&rim) && !away.edges(rim).contains(&west));
        assert!(away.edges(west).contains(&foot) && away.edges(under).contains(&foot));
        assert!(g.open_steps(&state(&[5])).next().is_none());
    }

    /// Leyndell's lifts before and after the fire share a shaft: only the
    /// one that is there opens it, whatever the flags of the other say.
    #[test]
    fn a_shaft_of_leyndell_belongs_to_the_lift_that_is_there() {
        let mut b = GraphBuilder::default();
        let west = b.add_node([95., 100., 50.]);
        let east = b.add_node([105., 100., 50.]);
        b.add_edge(west, east);
        let (_, links, _) = shaft(false);
        let twin = |platform: u32, position: u32| {
            let mut l = links[0].clone();
            let g = l.gate.as_mut().unwrap();
            g.id = platform + 1;
            let lift = g.lift.as_mut().unwrap();
            (lift.platform, lift.position) = (platform, position);
            l
        };
        let links = [twin(11001610, 7), twin(11051610, 8)];
        let mut g = b.finish(MapName::Overworld);
        let rows = [11001610, 11051610].map(|p| (MapName::Overworld, p, true, HOLE, &[][..]));
        g.join_shafts(&rows, &links);
        // The flags set, and whose shaft is open then.
        for (flags, open) in [
            (&[7][..], None),
            (&[8], Some(11001611)),
            (&[300, 8], None),
            (&[300, 7], Some(11051611)),
        ] {
            let s = state(flags);
            let id = g.open_shaft(west, east, &s).map(|g| g.id);
            assert_eq!(id, open, "{flags:?}");
            let own = g.with_state(&s);
            let shut = own.is_some_and(|g| !g.edges(west).contains(&east));
            assert_eq!(shut, open.is_some(), "{flags:?}");
        }
    }

    /// Stops whose shaft a step still crossed with the platform away. With it
    /// there the same step is open.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn more_stops_are_shut_while_their_platform_is_away() {
        const STEPS: [(MapName, u32, bool, Point, Point); 7] = [
            (
                MapName::Overworld,
                34111515,
                false,
                [2928.8, 5247.8, 276.8],
                [2924.8, 5248.8, 276.8],
            ),
            (
                MapName::Overworld,
                1051571510,
                false,
                [6090.8, 1767.2, 1608.4],
                [6096.2, 1767.8, 1608.8],
            ),
            (
                MapName::Overworld,
                1051581510,
                true,
                [6096.8, 1668.8, 1658.5],
                [6095.2, 1667.8, 1658.5],
            ),
            (
                MapName::Dlc,
                2044471510,
                false,
                [4240.8, 4586.8, 532.9],
                [4240.8, 4596.8, 532.9],
            ),
            // Belurat's large lift, from the rim to its middle.
            (
                MapName::Dlc,
                20001520,
                false,
                [4226.75, 5335.75, 566.7],
                [4222.75, 5326.75, 567.59],
            ),
            // Leyndell, before and after the fire.
            (
                MapName::Overworld,
                11001525,
                true,
                [4289.75, 3685.75, 1108.53],
                [4297.75, 3681.25, 1108.07],
            ),
            (
                MapName::Overworld,
                11051525,
                true,
                [4289.75, 3685.75, 1108.53],
                [4297.75, 3681.25, 1108.07],
            ),
        ];
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for (map, platform, upper, p, q) in STEPS {
            let g = graphs.raw(map, &|_| {}).unwrap();
            let g = &*g;
            // Two of the network's points can lie at one spot.
            let nodes = |p: Point| {
                (g.near(p[0], p[1], 1.))
                    .filter(move |&n| g.exact_node(n) && same(&g.position(n), &p))
            };
            let (a, b) = nodes(p)
                .flat_map(|a| nodes(q).map(move |b| (a, b)))
                .find(|&(a, b)| g.edges(a).any(|x| x == b))
                .unwrap_or_else(|| panic!("{platform}: no step"));
            let mut lifts = g.shafts.lifts.iter().filter_map(|l| l.lift.as_ref());
            let lift = lifts.find(|l| l.platform == platform).unwrap();
            for there in [true, false] {
                let mut s = WorldState::observed();
                if platform / 10_000 == 1105 {
                    s.flags.insert(ERDTREE_BURNT);
                }
                // The flag is on while the platform stands at the upper stop.
                if upper == there {
                    s.flags.insert(lift.position);
                }
                let shut = g.open_steps(&s).any(|e| (e.0, e.1) == (a, b));
                assert_eq!(shut, !there, "{platform}, platform there: {there}");
            }
        }
    }

    /// Under way it is nobody's floor to walk onto, but it stays the floor
    /// of the player who rides it.
    #[test]
    fn a_moving_platform_is_not_entered_and_not_taken_from_its_rider() {
        let (g, _, [west, deck, east]) = shaft(true);
        for flags in [&[4][..], &[4, 5]] {
            let g = g.with_state(&state(flags)).unwrap();
            assert!(!g.edges(west).contains(&deck));
            assert!(g.edges(deck).contains(&east) && g.has_floor(deck));
        }
    }

    #[test]
    fn a_plan_and_an_unread_world_keep_the_floor() {
        let (g, links, _) = shaft(true);
        for s in [WorldState::default(), WorldState::fresh()] {
            assert!(!s.live());
            let own = g.with_state(&s);
            assert_eq!(walk(own.as_ref().unwrap_or(&g)), walk(&g));
        }
        // Without a flag for its place nothing is known of a platform.
        let mut dumb = links;
        let gate = dumb[0].gate.as_mut().unwrap();
        gate.lift.as_mut().unwrap().position = 0;
        let mut g = g;
        g.join_shafts(&[(MapName::Overworld, 6, true, HOLE, &[DECK])], &dumb);
        assert!(!g.has_shafts() && g.shaft_flags().next().is_none());
    }

    /// Who rides up has the platform there, whatever is seen before the ride.
    #[test]
    fn a_ride_lets_out_on_both_sides_of_its_platform() {
        let (g, links, [west, deck, _]) = shaft(false);
        let ridden = |g: Graph| {
            let w = World::new(vec![std::sync::Arc::new(g)], &links);
            [[95., 100.], [105., 100.]].map(|to| {
                let map = MapName::Overworld;
                w.find(map, [110., 104., 10.], true, map, to, Some(50.))
                    .ok()
                    .filter(|r| r.via.len() == 1 && !r.no_way_in)
                    .map(|r| (r.length_m, r.parts[1].points[0]))
            })
        };
        let away = g.with_state(&state(&[])).unwrap();
        assert!(!away.edges(west).contains(&deck));
        // The line starts where the ride lets out, its metres with it.
        let there = ridden(g);
        assert!(there.iter().all(|r| r.is_some_and(|r| r.0 < 40.)));
        assert_eq!(ridden(away), there);
    }

    /// With the platform away the search over all rides, which finds the
    /// lift to call, still starts one from the ground beside its shaft.
    #[test]
    fn a_ride_to_be_called_starts_beside_the_shaft() {
        let (g, mut links, [west, deck, _]) = shaft(false);
        links[0].from.at = DECK;
        let away = g.with_state(&state(&[])).unwrap();
        assert!(!away.edges(west).contains(&deck));
        let map = MapName::Overworld;
        let w = World::new(vec![std::sync::Arc::new(away)], &links);
        let r = w.find(map, [90., 100., 50.], true, map, [110., 104.], Some(10.));
        let r = r.unwrap();
        assert_eq!(r.via.len(), 1);
        let deck = [DECK[0], DECK[1]];
        let last = r.parts[0].points.last().unwrap();
        assert!(
            (last[0] - deck[0]).hypot(last[1] - deck[1]) > 2.,
            "{last:?}"
        );
    }

    /// While it moves neither stop has its platform.
    #[test]
    fn a_ride_to_wait_for_leads_from_shaft_to_shaft() {
        let mut b = GraphBuilder::default();
        let foot = [100., 100., 10.];
        let ids = [
            [95., 100., 50.],
            DECK,
            [95., 100., 10.],
            foot,
            [105., 100., 10.],
        ];
        let [west, deck, near, low, far] = ids.map(|p| b.add_node(p));
        for (p, q) in [(west, deck), (near, low), (low, far)] {
            b.add_edge(p, q);
            b.add_edge(q, p);
        }
        let (_, mut links, _) = shaft(false);
        (links[0].from.at, links[0].to.at) = (DECK, foot);
        let lift = links[0].gate.as_mut().unwrap().lift.as_mut().unwrap();
        (lift.upper, lift.lower) = (Some(DECK), Some(foot));
        let mut g = b.finish(MapName::Overworld);
        let map = MapName::Overworld;
        const FOOT: &[Point] = &[[100., 100., 10.]];
        let rows = [
            (map, 6, true, HOLE, &[DECK] as &[Point]),
            (map, 6, false, HOLE, FOOT),
        ];
        g.join_shafts(&rows, &links);
        for (flags, there) in [(&[4][..], false), (&[5], true), (&[], false)] {
            let g = g.with_state(&state(flags)).unwrap();
            assert_eq!(g.edges(west).contains(&deck), there);
            let w = World::new(vec![std::sync::Arc::new(g)], &links);
            for to in [[95., 100.], [105., 100.]] {
                let r = w.find(map, [90., 100., 50.], true, map, to, Some(10.));
                assert!(r.is_ok_and(|r| r.via.len() == 1), "{flags:?} {to:?}");
            }
        }
    }

    /// The goal lies across the open shaft at the foot, and the walk round
    /// meets a fog wall before that shaft: the lift is what to wait for.
    #[test]
    fn a_gate_before_an_open_shaft_does_not_hide_the_lift() {
        use crate::navigate::*;
        use crate::ways::{GateKind, GateTable};
        let mut b = GraphBuilder::default();
        let ids = [
            [95., 100., 50.],
            DECK,
            [80., 100., 50.],
            [70., 100., 50.],
            [20., 100., 10.],
            [95., 100., 10.],
            [100., 100., 10.],
            [105., 100., 10.],
        ];
        let [west, deck, out, fog, ramp, near, low, far] = ids.map(|p| b.add_node(p));
        for (p, q) in [
            (west, deck),
            (west, out),
            (out, fog),
            (fog, ramp),
            (ramp, near),
            (near, low),
            (low, far),
        ] {
            b.add_edge(p, q);
            b.add_edge(q, p);
        }
        let (_, mut links, _) = shaft(false);
        (links[0].from.at, links[0].to.at) = (DECK, [100., 100., 10.]);
        let gate = links[0].gate.as_mut().unwrap();
        let lift = gate.lift.as_mut().unwrap();
        (lift.upper, lift.lower) = (Some(DECK), Some([100., 100., 10.]));
        let wall = Gate {
            kind: GateKind::Boss,
            id: 9,
            flags: vec![90],
            at: [75., 100., 50.],
            lift: None,
            ..gate.clone()
        };
        b.set_gates(GateTable {
            gates: vec![wall],
            edges: vec![(out, fog, 0), (fog, out, 0)],
            nodes: vec![],
        });
        let mut raw = b.finish(MapName::Overworld);
        let map = MapName::Overworld;
        const FOOT: &[Point] = &[[100., 100., 10.]];
        let rows = [
            (map, 6, true, HOLE, &[DECK] as &[Point]),
            (map, 6, false, HOLE, FOOT),
        ];
        raw.join_shafts(&rows, &links);
        let s = state(&[4]);
        let g = std::sync::Arc::new(raw.with_state(&s).unwrap());
        // A moving lift is no way to take.
        let open = World::new(vec![g.clone()], &[]);
        // With the ride left out nothing is known of a lift to wait for.
        for (links, id) in [(&links[..], 7), (&[], 9)] {
            let all = World::new(vec![g.clone()], links);
            let here = Here {
                map,
                at: [95., 100., 50.],
                have_height: true,
            };
            let target = Target {
                map,
                x: 105.,
                y: 100.,
                h: Some(10.),
                route: String::new(),
                waypoint: 0,
                name: String::new(),
                dungeon: None,
            };
            let mut info = Follower::default()
                .find(here, target, Some(&g), Some(&open), 0)
                .clone();
            explain_closed(&mut info, &raw, &here, &s);
            assert_eq!(info.blocked.as_ref().map(|b| b.id), Some(9));
            explain_closed_link(&mut info, &all, links, &here, &s);
            let b = info.blocked.unwrap();
            assert_eq!(b.id, id, "{}", b.says);
            assert_eq!(b.says.contains("Wait for the lift"), id == 7, "{}", b.says);
        }
    }

    /// A stop whose only ground is the platform is still a goal by the lift.
    #[test]
    fn a_stop_with_no_other_ground_is_reached_by_its_lift() {
        let mut b = GraphBuilder::default();
        let _ = b.add_node(DECK);
        let (foot, far) = (b.add_node([104., 104., 10.]), b.add_node([110., 104., 10.]));
        b.add_edge(foot, far);
        b.add_edge(far, foot);
        let (_, links, _) = shaft(false);
        let mut g = b.finish(MapName::Overworld);
        g.join_shafts(&[(MapName::Overworld, 6, true, HOLE, &[DECK])], &links);
        let g = g.with_state(&state(&[])).unwrap();
        let w = World::new(vec![std::sync::Arc::new(g)], &links);
        let map = MapName::Overworld;
        let r = w.find(map, [110., 104., 10.], true, map, [97., 101.], Some(50.));
        assert_eq!(r.unwrap().via.len(), 1);
    }

    /// The ride itself is placed in both states.
    #[test]
    fn the_ride_is_placed_with_the_platform_there_or_away() {
        for flags in [&[][..], &[5]] {
            let (g, links, _) = shaft(true);
            let s = state(flags);
            let g = g.with_state(&s).unwrap_or(g);
            let w = World::new(vec![std::sync::Arc::new(g)], &links);
            assert!(w.unplaced_reasons.is_empty(), "{:?}", w.unplaced_reasons);
        }
    }
}
