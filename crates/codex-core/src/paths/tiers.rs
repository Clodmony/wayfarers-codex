//! What a way must cross, known before the search looks for it. A step that
//! nothing proves costs kilometres ([`LEAP_COST_M`]), and straight-line
//! distance says nothing about it: a search that needs one, or that has no
//! way at all, looks at the whole map before it gives in. The ground falls
//! into tiers instead, each walked there and back without such a step; how
//! the tiers hang together says the least a way from each still has to pay.

use std::collections::BinaryHeap;

use super::{LEAP_COST_M, World};

/// The tiers of a world, all its maps as one.
pub(super) struct Tiers {
    /// Of each node, the maps one behind the other.
    of: Vec<u32>,
    /// Where the steps into a tier begin in `into`.
    at: Vec<u32>,
    /// The tier a step comes from and the least it costs: nothing, or what
    /// a step the player can hardly take adds.
    into: Vec<(u32, f32)>,
}

impl Tiers {
    pub(super) fn new(world: &World) -> Tiers {
        let mut offset = Vec::with_capacity(world.graphs.len());
        let mut total = 0;
        for g in &world.graphs {
            offset.push(total);
            total += g.pos.len();
        }
        let hard = |g: usize, a: u32, b: u32| {
            let cost = world.graphs[g].falls.obstruction_cost(a, b);
            if cost >= LEAP_COST_M { cost } else { 0. }
        };
        // Tarjan's strongly connected pieces, with its own stack.
        const NEW: u32 = u32::MAX;
        let mut of = vec![NEW; total];
        let mut low = vec![NEW; total];
        let (mut seen, mut count) = (0u32, 0u32);
        let mut open: Vec<u32> = Vec::new();
        let mut calls = Vec::new();
        for (gi, g) in world.graphs.iter().enumerate() {
            for start in 0..g.pos.len() as u32 {
                if low[offset[gi] + start as usize] != NEW {
                    continue;
                }
                let mut enter = Some((gi, start));
                loop {
                    if let Some(n) = enter.take() {
                        let id = offset[n.0] + n.1 as usize;
                        low[id] = seen;
                        open.push(id as u32);
                        calls.push((n, seen, world.graphs[n.0].edges(n.1), 0));
                        seen += 1;
                    }
                    let Some((n, number, edges, hop)) = calls.last_mut() else {
                        break;
                    };
                    let id = offset[n.0] + n.1 as usize;
                    let next = match edges.next() {
                        Some(m) if hard(n.0, n.1, m) > 0. => continue,
                        Some(m) => Some((n.0, m)),
                        None => {
                            *hop += 1;
                            let hops = world.from_node.get(n);
                            hops.and_then(|h| h.get(*hop - 1)).map(|&k| world.hops[k].b)
                        }
                    };
                    if let Some(m) = next {
                        let to = offset[m.0] + m.1 as usize;
                        if low[to] == NEW {
                            enter = Some(m);
                        } else if of[to] == NEW {
                            low[id] = low[id].min(low[to]);
                        }
                        continue;
                    }
                    if low[id] == *number {
                        while let Some(k) = open.pop() {
                            of[k as usize] = count;
                            if k as usize == id {
                                break;
                            }
                        }
                        count += 1;
                    }
                    calls.pop();
                    if let Some((n, ..)) = calls.last() {
                        let up = offset[n.0] + n.1 as usize;
                        low[up] = low[up].min(low[id]);
                    }
                }
            }
        }
        drop(low);
        let mut steps: Vec<(u32, u32, f32)> = Vec::new();
        for (gi, g) in world.graphs.iter().enumerate() {
            for a in 0..g.pos.len() as u32 {
                let from = of[offset[gi] + a as usize];
                for b in g.edges(a) {
                    let to = of[offset[gi] + b as usize];
                    if to != from {
                        steps.push((to, from, hard(gi, a, b)));
                    }
                }
            }
        }
        for h in &world.hops {
            let [from, to] = [h.a, h.b].map(|n| of[offset[n.0] + n.1 as usize]);
            if to != from {
                steps.push((to, from, 0.));
            }
        }
        // The cheapest between two tiers stands for all of them.
        steps.sort_unstable_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
        steps.dedup_by_key(|s| (s.0, s.1));
        let mut at = vec![0; count as usize + 1];
        for s in &steps {
            at[s.0 as usize + 1] += 1;
        }
        for i in 0..count as usize {
            at[i + 1] += at[i];
        }
        let into = steps.into_iter().map(|s| (s.1, s.2)).collect();
        Tiers { of, at, into }
    }

    /// The tier of a node, by its place among all maps' nodes.
    pub(super) fn of(&self, id: usize) -> usize {
        self.of[id] as usize
    }

    /// By tier, the least that hard steps add on a way to `goal`; infinite
    /// where no way leads there.
    pub(super) fn costs_to(&self, goal: usize) -> Vec<f32> {
        let mut least = vec![f32::INFINITY; self.at.len() - 1];
        let mut open = BinaryHeap::new();
        least[goal] = 0.;
        // Costs are never negative: their bits sort like the numbers.
        open.push((std::cmp::Reverse(0f32.to_bits()), goal as u32));
        while let Some((std::cmp::Reverse(cost), tier)) = open.pop() {
            let cost = f32::from_bits(cost);
            if cost > least[tier as usize] {
                continue;
            }
            let steps = self.at[tier as usize] as usize..self.at[tier as usize + 1] as usize;
            for &(from, more) in &self.into[steps] {
                if cost + more < least[from as usize] {
                    least[from as usize] = cost + more;
                    open.push((std::cmp::Reverse((cost + more).to_bits()), from));
                }
            }
        }
        least
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::{Graph, GraphBuilder, HARD_SEARCH, LEAP_COST_M, World};
    use super::Tiers;
    use crate::coords::MapName;

    const SIDE: u32 = 200;

    /// Two fields side by side, 2 m from point to point, and the links
    /// between them: from the left one's point to the right one's, in rows.
    fn fields(across: &[(u32, bool)]) -> Graph {
        let mut b = GraphBuilder::default();
        for field in 0..2 {
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let x = x + field * (SIDE + 5);
                    b.add_node([x as f32 * 2., y as f32 * 2., 0.]);
                }
            }
        }
        for field in 0..2 {
            let at = |x, y| field * SIDE * SIDE + y * SIDE + x;
            for y in 0..SIDE {
                for x in 0..SIDE {
                    for (u, v) in [(x + 1, y), (x, y + 1)] {
                        if u < SIDE && v < SIDE {
                            b.add_edge(at(x, y), at(u, v));
                            b.add_edge(at(u, v), at(x, y));
                        }
                    }
                }
            }
        }
        for &(row, back) in across {
            let (a, c) = ends(row);
            if back {
                b.add_edge(c, a);
            } else {
                b.add_edge(a, c);
            }
        }
        b.finish(MapName::Overworld)
    }

    /// The last point of a row on the left, the first of it on the right.
    fn ends(row: u32) -> (u32, u32) {
        (row * SIDE + SIDE - 1, SIDE * SIDE + row * SIDE)
    }

    /// The search itself, from the left field's corner to the right one's:
    /// the points of the way and how many the search looked at.
    fn way(g: Graph) -> (Option<Vec<u32>>, usize) {
        assert!(g.pos.len() > 3 * HARD_SEARCH);
        let w = World::new(vec![Arc::new(g)], &[]);
        let (nodes, expanded) = w.astar((0, 0), (0, SIDE * SIDE + SIDE - 1), false);
        let nodes = nodes.map(|n| n.into_iter().map(|((_, n), _)| n).collect());
        (nodes, expanded)
    }

    #[test]
    fn a_way_over_a_hard_step_takes_the_best_one_and_looks_at_little() {
        // Two hard steps off the straight line; the cheap link leads back only.
        let mut g = fields(&[(20, false), (60, false), (0, true)]);
        let (a, b) = ends(20);
        let (c, d) = ends(60);
        g.set_leaps(&[(a, b, LEAP_COST_M), (c, d, LEAP_COST_M)]);
        let all = g.pos.len();
        let (nodes, expanded) = way(g);
        let nodes = nodes.unwrap();
        assert!(nodes.windows(2).any(|w| w == [a, b]));
        // Along both fields, down to the step's row and up again.
        assert_eq!(nodes.len() as u32, 2 * SIDE + 2 * 20);
        assert!(expanded > HARD_SEARCH && expanded < all, "{expanded}");
    }

    #[test]
    fn no_way_is_known_without_the_whole_map() {
        let (nodes, expanded) = way(fields(&[(0, true), (90, true)]));
        assert!(nodes.is_none());
        assert_eq!(expanded, HARD_SEARCH);
    }

    #[test]
    fn a_hard_step_costs_what_it_adds_and_a_one_way_link_leads_one_way() {
        let mut g = fields(&[(100, false), (0, true)]);
        let (a, b) = ends(100);
        g.set_leaps(&[(a, b, LEAP_COST_M)]);
        let w = World::new(vec![Arc::new(g)], &[]);
        let t = Tiers::new(&w);
        let (left, right) = (t.of(0), t.of((SIDE * SIDE) as usize));
        assert_eq!(t.costs_to(right)[left], LEAP_COST_M);
        assert_eq!(t.costs_to(left)[right], 0.);
        assert_eq!(t.costs_to(left)[left], 0.);
        let w = World::new(vec![Arc::new(fields(&[(0, true)]))], &[]);
        let t = Tiers::new(&w);
        assert!(t.costs_to(t.of((SIDE * SIDE) as usize))[t.of(0)].is_infinite());
    }
}
