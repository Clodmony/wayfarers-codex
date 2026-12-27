//! The walkable ground about a spot, for a stop that is an area and not
//! a point: what an enemy carries falls where the enemy dies, not where
//! it waits ([`crate::dropstops`]).

use super::{Goal, Graph, HEIGHT_WEIGHT, Point, Scratch, dist2};
use std::collections::HashMap;

/// Heights within this many metres count as one level (its best spot
/// stands for all of it).
const LEVEL_M: f32 = 3.0;
/// The most levels looked at about one spot.
const LEVELS_MAX: usize = 12;

/// Ground about a spot, and the walk there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub at: Point,
    /// Metres from the spot, on the map.
    pub off_m: f32,
    /// Metres over (+) or under (−) the spot.
    pub up_m: f32,
    pub walk_m: f32,
}

impl Graph {
    /// The ground within `r` metres of `at`, from `down` metres under it
    /// to `up` over it: the best spot of each level of each piece of the
    /// graph, the nearest first.
    pub fn levels_about(&self, at: Point, r: f32, up: f32, down: f32) -> Vec<Point> {
        let mut best: HashMap<(u32, i32), (f32, u32)> = HashMap::new();
        for n in self.near(at[0], at[1], r) {
            let q = self.pos[n as usize];
            let dh = q[2] - at[2];
            let off = dist2(&q, &at);
            if off > r || dh > up || dh < -down || self.is_inside(n) || !self.available(n) {
                continue;
            }
            let score = off + HEIGHT_WEIGHT * dh.abs();
            let e = best
                .entry((self.comp[n as usize], (dh / LEVEL_M).round() as i32))
                .or_insert((f32::INFINITY, n));
            if (score, n) < *e {
                *e = (score, n);
            }
        }
        let mut out: Vec<(f32, u32)> = best.into_values().collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out.truncate(LEVELS_MAX);
        out.into_iter().map(|(_, n)| self.position(n)).collect()
    }

    /// Whether a walk of at most `limit_m` leads from `from` to the ground
    /// `to` now. None: `from` is on no ground of the graph.
    pub fn walks_to(
        &self,
        from: Point,
        have_height: bool,
        to: Point,
        limit_m: f32,
    ) -> Option<bool> {
        let goal = Goal {
            at: [to[0], to[1]],
            h: Some(to[2]),
        };
        self.distances_from(from, have_height, &[goal], limit_m, &mut Scratch::default())
            .ok()
            .map(|w| w[0].is_some())
    }

    /// Those of [`Self::levels_about`] a walk from `from` reaches.
    pub fn ground_about(
        &self,
        from: Point,
        have_height: bool,
        at: Point,
        (r, up, down): (f32, f32, f32),
        limit_m: f32,
    ) -> Vec<Ground> {
        let spots = self.levels_about(at, r, up, down);
        let goals: Vec<Goal> = spots
            .iter()
            .map(|p| Goal {
                at: [p[0], p[1]],
                h: Some(p[2]),
            })
            .collect();
        if goals.is_empty() {
            return Vec::new();
        }
        let walks = self
            .distances_from(from, have_height, &goals, limit_m, &mut Scratch::default())
            .unwrap_or_default();
        spots
            .into_iter()
            .zip(walks)
            .filter_map(|(p, walk)| {
                Some(Ground {
                    at: p,
                    off_m: dist2(&p, &at),
                    up_m: p[2] - at[2],
                    walk_m: walk?.m,
                })
            })
            .collect()
    }
}
