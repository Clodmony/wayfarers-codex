//! Steps walked in the game that the calculated network has no way for: a
//! jump over a gap, a drop through a window. The old network has them. They
//! stay when its ground goes, with the little of the old ground that lies
//! between them and the new. What the player did in the game counts more than
//! what the calculation says of it.
//!
//! Every step of the measured lists stays by itself where the new network
//! leads no equal way beside it. `kept.tsv` names the others: known to the
//! build's own list of descents, not measured by us.

use super::city::Cells;
use super::{Graph, MapName, Point, dist3};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

/// How much longer than the step an equal way of the new network may be.
const EQUAL_M: f32 = 15.;

/// Map, start, end and what the step is, a row each.
const LIST: &str = include_str!("kept.tsv");
/// How far from a step's end the old ground may be followed to the new.
const CHAIN_M: f32 = 12.;
/// How near a point of the calculated network lies to be the same floor: a
/// metre of height counts as three across.
const TIE_M: f32 = 1.25;
/// The same where nothing lies as near all along the old ground.
const WIDE_M: f32 = 4.;

/// What stays, and where it is tied to the calculated network.
#[derive(Debug, Default)]
pub(super) struct Kept {
    pub(super) nodes: HashSet<u32>,
    /// An old point, and the point of the table beside it.
    pub(super) ties: Vec<(u32, u32)>,
    /// How many steps of the list are in.
    pub(super) steps: usize,
}

/// Calls back with both ends of every leg of a table, and whether it is sure
/// and leads through nothing that can be shut.
pub(super) type Legs<'a> = &'a dyn Fn(&mut dyn FnMut(u32, u32, bool));

/// The steps of a map walked in the game.
fn walked(map: MapName) -> impl Iterator<Item = [Point; 2]> {
    (super::measured::all(map).into_iter().map(|w| w.1))
        .chain(super::shelf::walked(map))
        .chain(super::live::walked(map))
        .filter(|s| !super::shelf::OUT.contains(s))
}

/// The listed steps of a map.
pub(super) fn listed(map: MapName) -> impl Iterator<Item = [Point; 2]> {
    let point = |s: &str| -> Option<Point> {
        let mut v = s.split(' ').map(|n| n.parse().ok());
        Some([v.next()??, v.next()??, v.next()??])
    };
    LIST.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(move |l| {
            let mut c = l.split('\t');
            (c.next()? == map.as_str()).then_some(())?;
            Some([point(c.next()?)?, point(c.next()?)?])
        })
}

impl Graph {
    /// Finds what of the old ground stays for the listed steps. `gone`: the
    /// old points the table replaces; `points`: the table's own; `legs`: hands
    /// out every leg of it by its two ends.
    pub(super) fn kept_steps(&self, gone: &[bool], points: &[Point], legs: Legs) -> Kept {
        self.keep(walked(self.map), listed(self.map), gone, points, legs)
    }

    pub(super) fn keep(
        &self,
        walked: impl Iterator<Item = [Point; 2]>,
        list: impl Iterator<Item = [Point; 2]>,
        gone: &[bool],
        points: &[Point],
        legs: Legs,
    ) -> Kept {
        let mut kept = Kept::default();
        // Whether it stays whatever the new network has.
        let all = walked.map(|s| (s, false)).chain(list.map(|s| (s, true)));
        let mut steps: Vec<(u32, u32, bool)> = all
            .filter_map(|([p, q], named)| {
                Some((self.exact_anchor(p)?, self.exact_anchor(q)?, named))
            })
            .chain(self.leaps_made())
            .filter(|&(a, b, _)| self.edges(a).contains(&b))
            .filter(|&(a, b, _)| gone[a as usize] || gone[b as usize])
            .collect();
        steps.sort_unstable();
        steps.dedup();
        if steps.is_empty() {
            return kept;
        }
        let ends = steps.iter().flat_map(|&(a, b, _)| [a, b]);
        let round = Cells::round(ends.map(|n| self.position(n)), CHAIN_M + EQUAL_M);
        let mut near: HashSet<u32> = (points.iter().enumerate())
            .filter(|(_, p)| round.contains(&Cells::cell(p)))
            .map(|(i, _)| i as u32)
            .collect();
        // Only ground one gets to and away from again: a ledge below an edge
        // or a corner nothing leads out of is no place to tie a step to.
        let mut there = HashSet::new();
        let mut sure: HashMap<u32, Vec<u32>> = HashMap::new();
        legs(&mut |a, b, free| {
            if near.contains(&a) || near.contains(&b) {
                there.insert((a, b));
                if free {
                    sure.entry(a).or_default().push(b);
                }
            }
        });
        let both: HashSet<u32> = (there.iter())
            .filter(|&&(a, b)| there.contains(&(b, a)))
            .map(|e| e.0)
            .collect();
        near.retain(|n| both.contains(n));
        let ground = Cells::of(near.into_iter().map(|i| (i, points[i as usize])));
        for (a, b, named) in steps {
            let Some((from, to)) =
                (self.to_new(a, gone, &ground)).zip(self.to_new(b, gone, &ground))
            else {
                continue;
            };
            let ends = [&from, &to].map(|e| e.1.map(|t| t.1));
            if let ([Some(p), Some(q)], false) = (ends, named) {
                let far = dist3(&self.position(a), &self.position(b)) + EQUAL_M;
                if leads(&sure, points, p, q, far) {
                    continue;
                }
            }
            for (chain, tie) in [from, to] {
                kept.nodes
                    .extend(chain.iter().filter(|&&n| gone[n as usize]));
                kept.ties.extend(tie);
            }
            kept.steps += 1;
        }
        kept.ties.sort_unstable();
        kept.ties.dedup();
        kept
    }

    /// The running jumps made in the game ([`Graph::walked_leap`]): they
    /// have words, and no block of the build's own list.
    fn leaps_made(&self) -> impl Iterator<Item = (u32, u32, bool)> {
        (self.falls.ways.iter())
            .filter(|(_, w)| w.kind == crate::fall::JUMP && w.block.is_empty() && !w.via.is_empty())
            .map(|(&(a, b), _)| (a, b, false))
    }

    /// The shortest walk over the old ground from `n` to where the new
    /// begins, and the tie there; no tie where the old ground stays.
    #[allow(clippy::type_complexity)]
    fn to_new(
        &self,
        n: u32,
        gone: &[bool],
        ground: &Cells,
    ) -> Option<(Vec<u32>, Option<(u32, u32)>)> {
        [TIE_M, WIDE_M]
            .into_iter()
            .find_map(|tie_m| self.follow(n, gone, ground, tie_m))
    }

    #[allow(clippy::type_complexity)]
    fn follow(
        &self,
        n: u32,
        gone: &[bool],
        ground: &Cells,
        tie_m: f32,
    ) -> Option<(Vec<u32>, Option<(u32, u32)>)> {
        let mut best: HashMap<u32, (f32, u32)> = [(n, (0., n))].into();
        let mut open = BinaryHeap::from([Reverse((0f32.to_bits(), n))]);
        while let Some(Reverse((d, at))) = open.pop() {
            let far = f32::from_bits(d);
            if far > best[&at].0 {
                continue;
            }
            let tie = ground.nearest(&self.position(at), tie_m).map(|p| (at, p));
            if tie.is_some() || !gone[at as usize] {
                let mut chain = vec![at];
                while let Some(&(_, before)) = chain.last().and_then(|n| best.get(n))
                    && chain.last() != Some(&before)
                {
                    chain.push(before);
                }
                return Some((chain, tie.filter(|_| gone[at as usize])));
            }
            for next in self.edges(at) {
                let on = far + dist3(&self.position(at), &self.position(next));
                if on <= CHAIN_M
                    && best.get(&next).is_none_or(|b| on < b.0)
                    && self.walk_edge(at, next)
                    && self.walk_edge(next, at)
                {
                    best.insert(next, (on, at));
                    open.push(Reverse((on.to_bits(), next)));
                }
            }
        }
        None
    }
}

/// Whether the table's sure steps lead from `p` to `q` within `far` metres.
fn leads(sure: &HashMap<u32, Vec<u32>>, points: &[Point], p: u32, q: u32, far: f32) -> bool {
    let mut best: HashMap<u32, f32> = [(p, 0.)].into();
    let mut open = BinaryHeap::from([Reverse((0f32.to_bits(), p))]);
    while let Some(Reverse((d, at))) = open.pop() {
        if at == q {
            return true;
        }
        let here = f32::from_bits(d);
        if here > best[&at] {
            continue;
        }
        for &next in sure.get(&at).into_iter().flatten() {
            // The last points lie outside the table's squares.
            let Some(there) = points.get(next as usize) else {
                continue;
            };
            let on = here + dist3(&points[at as usize], there);
            if on <= far && best.get(&next).is_none_or(|b| on < *b) {
                best.insert(next, on);
                open.push(Reverse((on.to_bits(), next)));
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::GraphBuilder;
    use super::*;
    use crate::navigate::{
        Follower, Graphs, Here, Target, explain_closed, explain_closed_link, stop_at_wall,
    };
    use crate::ways::WorldState;

    #[test]
    fn a_kept_step_brings_the_old_ground_up_to_where_the_new_begins() {
        // A walk to an edge, a jump, a walk on: 0-1, 1 to 2, 2-3.
        let mut b = GraphBuilder::default();
        for p in [
            [270., 10., 5.],
            [276., 10., 5.],
            [284., 10., 2.],
            [290., 10., 2.],
        ] {
            b.add_node(p);
        }
        b.add_two_way(0, 1);
        b.add_edge(1, 2);
        b.add_two_way(2, 3);
        let g = b.finish(MapName::Overworld);
        let step = [g.position(1), g.position(2)];
        // The new ground lies half a metre beside the outer two points, and
        // a ledge nobody gets away from beside the edge itself.
        let new = [
            [270.5, 10., 5.],
            [266., 10., 5.],
            [290.5, 10., 2.],
            [295., 10., 2.],
            [276., 10.2, 5.],
        ];
        let legs = |both: bool| {
            move |f: &mut dyn FnMut(u32, u32, bool)| {
                f(0, 1, true);
                f(2, 3, true);
                f(0, 4, true);
                if both {
                    f(1, 0, true);
                    f(3, 2, true);
                }
            }
        };
        let kept = g.keep(
            [step].into_iter(),
            [].into_iter(),
            &[true; 4],
            &new,
            &legs(true),
        );
        assert_eq!((kept.steps, kept.nodes.len()), (1, 4));
        assert_eq!(kept.ties, [(0, 0), (3, 2)]);
        // An equal way of the new network takes the step's place, one through
        // a door does not. A step named by hand stays.
        for (free, named, steps) in [(true, false, 0), (false, false, 1), (true, true, 1)] {
            let way = |f: &mut dyn FnMut(u32, u32, bool)| {
                legs(true)(f);
                f(0, 2, free);
            };
            let list = |on: bool| on.then_some(step).into_iter();
            let kept = g.keep(list(!named), list(named), &[true; 4], &new, &way);
            assert_eq!(kept.steps, steps, "{free} {named}");
        }
        // Without ground to stand on at both ends the step goes.
        let none = g.keep(
            [step].into_iter(),
            [].into_iter(),
            &[true; 4],
            &new,
            &legs(false),
        );
        assert!(none.steps == 0 && none.nodes.is_empty() && none.ties.is_empty());
    }

    #[test]
    fn every_row_of_the_list_reads() {
        let rows = LIST.lines().filter(|l| !l.starts_with('#')).count();
        assert_eq!(
            MapName::ALL
                .map(|m| listed(m).count())
                .iter()
                .sum::<usize>(),
            rows
        );
        assert!(
            LIST.lines()
                .all(|l| l.starts_with('#') || l.split('\t').count() == 4)
        );
    }

    /// After the Red Wolf two doors still open from behind only. The rest of
    /// the Academy is reached past them, over measured jumps.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_academy_is_open_past_its_one_way_doors() {
        let map = MapName::Overworld;
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for m in MapName::ALL {
            let g = graphs.raw(m, &|_| {}).unwrap();
            for [p, q] in listed(m) {
                let step = g.exact_anchor(p).zip(g.exact_anchor(q));
                assert!(step.is_some_and(|(a, b)| g.edges(a).contains(&b)), "{p:?}");
            }
        }
        let mut state = WorldState::observed();
        state.flags.insert(14000850);
        state.mounted = Some(false);
        graphs.set_state(state.clone());
        let g = graphs.get(map, &|_| {}).unwrap();
        let world = graphs.world(&|_| {}).unwrap();
        let raw = graphs.raw(map, &|_| {}).unwrap();
        let all = graphs.world_all(&|_| {}).unwrap();
        let here = Here {
            map,
            at: [1957.2, 5020.6, 420.8],
            have_height: true,
        };
        // Place, and the boss's fog the way ends at.
        for (at, fog) in [
            ([1887.1, 4836.9, 464.7], Some(14001800)),
            ([1840.8, 4818.1, 464.7], Some(14001800)),
            ([1926.6, 4853.1, 439.7], None),
            ([1986.8, 4908.9, 424.9], None),
            ([1982.5, 4941.5, 417.2], None),
            ([1804.0, 4994.4, 455.8], None),
            ([1823.6, 4999.4, 442.7], None),
            ([1927.5, 5032.3, 410.7], None),
        ] {
            let target = Target {
                route: String::new(),
                waypoint: 0,
                name: String::new(),
                map,
                x: at[0],
                y: at[1],
                h: Some(at[2]),
                dungeon: None,
            };
            let mut p = Follower::default()
                .find(here, target, Some(&g), Some(&world), 0)
                .clone();
            explain_closed(&mut p, &raw, &here, &state);
            explain_closed_link(&mut p, &all, graphs.links(), &here, &state);
            stop_at_wall(&mut p, &raw, &here, &state);
            assert!(p.found && !p.ends_short && !p.no_way_in, "{at:?}");
            assert_eq!(p.blocked.map(|b| b.id), fog, "{at:?}");
        }
    }
}
