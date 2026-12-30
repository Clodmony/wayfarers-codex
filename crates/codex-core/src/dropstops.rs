//! Stops on what an enemy carries: an area, not a point.
//!
//! The item list gives such an item the spot where its enemy waits. That
//! is often a perch 8 to 12 m over the ground, and the item lies where
//! the enemy died. So the way leads to walkable ground near the enemy,
//! and once the player is there they are also told that an enemy here
//! drops it, and look around. The stop still counts only once its item is
//! picked up.

use crate::coords::MapName;
use crate::itemgates::{Kind, Mark};
use crate::navigate::{Here, PathInfo};
use crate::paths::area::Ground;
use crate::paths::{END_HOP_M, Graph, Point, START_HEIGHT_M, World};

/// Where the ground near an enemy is looked for: metres round it, over it
/// and under it. Of the game's 362 enemy drops in the open, 330 have
/// ground within 8 m and 4 m of height, 349 within this, and only two
/// more within 25 m (2026-12-21). The player is near the enemy within the
/// same distance ([`Drop::reach`]): ground chosen is ground to look from.
const NEAR_M: (f32, f32, f32) = (15.0, 4.0, 15.0);
/// The same for an enemy with no ground at all within that: one waits 18 m
/// over the Consecrated Snowfield.
const HIGH_M: (f32, f32, f32) = (15.0, 4.0, 20.0);
/// Ground under a perch is worth the walk there only when it is well
/// under it: less is the same place.
const UNDER_M: f32 = 4.0;
/// An enemy that comes down is met on the ground under its perch when the
/// walk there is at most this share of the one up to it.
const UNDER_SHARE: f32 = 0.5;
/// The longest walk to it looked at (metres). Less than what a wall or a
/// ledge out of reach costs ([`crate::paths::LEAP_COST_M`]): ground beyond
/// one is never near.
const WALK_MAX_M: f32 = 3000.0;
/// The most spots tried through the connections between the maps.
const WORLD_TRIES: usize = 3;
/// How near its ground the player stands at the end of the way (metres):
/// near the enemy, however far that ground is from it.
const AT_GROUND_M: f32 = 4.0;
/// How far over and under its ground and its perch the player is still on
/// their floors (metres).
const LEVEL_M: f32 = 4.0;
/// The least time between two looks at the walk from the player, to enter
/// the area and to stay in it off those floors (s).
const ENTER_GAP_S: f64 = 1.0;
const STAY_GAP_S: f64 = 2.0;
/// How far over or under the player the enemy is worth telling, and how
/// much that has to change to be told anew (metres).
const CLUE_M: f32 = 5.0;
const CLUE_STEP_M: f32 = 2.0;

/// The gates of what a Teardrop Scarab carries (codex-items' table).
const SCARAB_GATES: [&str; 2] = ["scarab", "scarab-invisible"];
/// The fingercreepers' `NpcParam` rows (the hands of Caria Manor): they
/// wait on walls and ledges and come down to the player. Every other
/// enemy with lower ground beside it is a guard on a wall or a stair,
/// which stays up.
const HANDS: std::ops::Range<i32> = 42_400_000..42_410_000;

/// A stop's enemy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub map: MapName,
    /// Where it waits.
    pub at: Point,
    /// It rolls about and flees.
    pub flees: bool,
    /// It comes down from its perch.
    pub comes_down: bool,
}

impl Drop {
    /// The enemy at `at` whose items' gate is `mark`. None for a stop that
    /// waits on something else. `npc`: its `NpcParam` row, when known.
    pub fn of(mark: &Mark, map: MapName, at: Point, npc: Option<i32>) -> Option<Drop> {
        (mark.kind == Kind::Drop).then(|| Drop {
            map,
            at,
            flees: SCARAB_GATES.contains(&mark.gate.as_str()),
            comes_down: npc.is_some_and(|n| HANDS.contains(&n)),
        })
    }

    /// How near the spot the player looks around, the longest walk to its
    /// ground then, and how far from the spot they still look (metres).
    /// The owner's recordings: 13 drops were
    /// picked up within 31 m of the enemy's spot, most within 17 m, after
    /// looking up to 46 m from it. A scarab rolls a round of its own, so
    /// its area is wider.
    fn reach(&self) -> (f32, f32, f32) {
        if self.flees {
            (25.0, 50.0, 60.0)
        } else {
            (NEAR_M.0, 24.0, 45.0)
        }
    }

    /// How far round it ground is looked for on `g`.
    fn about(&self, g: &Graph) -> (f32, f32, f32) {
        let (r, up, down) = NEAR_M;
        if g.levels_about(self.at, r, up, down).is_empty() {
            HIGH_M
        } else {
            NEAR_M
        }
    }

    /// Whether `p` is where the player meets the enemy: a guard stays up,
    /// so only ground on its own level (or over it) is.
    fn meets(&self, p: Point) -> bool {
        self.comes_down || p[2] - self.at[2] >= -UNDER_M
    }

    /// Of the `grounds` a walk reaches, the one the way goes to. None: the
    /// enemy's own spot, which is ground itself. Under a guard only when
    /// no ground on its level is reached: a bow or a spell may do.
    fn choose(&self, grounds: &[Ground]) -> Option<Point> {
        let own = |g: &&Ground| g.off_m <= END_HOP_M && g.up_m.abs() <= START_HEIGHT_M;
        let cost = |g: &Ground| g.walk_m + 2.0 * g.off_m;
        let best = |fits: &dyn Fn(&Ground) -> bool| {
            grounds
                .iter()
                .filter(|g| fits(g))
                .min_by(|a, b| cost(a).total_cmp(&cost(b)))
        };
        match grounds.iter().find(own) {
            Some(up) if self.comes_down => {
                best(&|g| g.up_m < -UNDER_M).filter(|g| cost(g) <= UNDER_SHARE * up.walk_m)
            }
            Some(_) => None,
            None => best(&|g| self.meets(g.at)).or_else(|| best(&|_| true)),
        }
        .map(|g| g.at)
    }

    /// Where the way from `here` goes in place of the enemy's spot: ground
    /// near it that a walk reaches, on the player's graph or through the
    /// connections between the maps. None: to the spot itself (it is
    /// ground, or no ground near it is reached either: a real "no way").
    pub fn goal(&self, graph: Option<&Graph>, world: Option<&World>, here: Here) -> Option<Point> {
        let same = graph.filter(|_| here.map == self.map);
        // Ground under a guard, reached on foot: taken only when none on
        // its level is reached by a lift either.
        let mut under = None;
        if let Some(g) = same {
            let grounds = g.ground_about(
                here.at,
                here.have_height,
                self.at,
                self.about(g),
                WALK_MAX_M,
            );
            if !grounds.is_empty() {
                under = self.choose(&grounds);
                if under.is_none_or(|p| self.meets(p)) {
                    return under;
                }
            }
        }
        let Some(world) = world else { return under };
        let there = |p: Point| {
            world
                .find(
                    here.map,
                    here.at,
                    here.have_height,
                    self.map,
                    [p[0], p[1]],
                    Some(p[2]),
                )
                .is_ok_and(|r| r.parts.last().is_some_and(|p| !p.ends_short) && !r.no_way_in)
        };
        if there(self.at) {
            return None;
        }
        let Some(g) = world.graph_at(self.map) else {
            return under;
        };
        let (r, up, down) = self.about(g);
        let (mut levels, low): (Vec<Point>, Vec<Point>) = g
            .levels_about(self.at, r, up, down)
            .into_iter()
            .partition(|&p| self.meets(p));
        if under.is_none() {
            levels.extend(low);
        }
        let found = levels.into_iter().take(WORLD_TRIES).find(|&p| there(p));
        found.or(under)
    }

    /// What to look for, in the gate's words `says`, with how far over (+)
    /// or under the player the enemy is.
    pub fn says(says: &str, up_m: Option<i32>) -> String {
        let Some(up) = up_m else {
            return says.to_string();
        };
        let side = if up > 0 { "above" } else { "below" };
        // Before what the words add in brackets.
        let (lead, more) = match says.find(" (") {
            Some(i) => says.split_at(i),
            None => (says, ""),
        };
        format!("{lead}, {} m {side} you{more}", up.abs())
    }
}

/// The points of an order in place of `drops`' own (one per stop, none
/// for a stop that is no drop): ground near each that the start, another
/// stop or a lit grace reaches. `from`: the first two's spots on `map`;
/// `graces`: the graces' there, tried after them. The nearest to a drop
/// are tried first (a lift may part the others from it).
pub fn settle(
    graph: &Graph,
    map: MapName,
    from: &[Point],
    graces: &[Point],
    drops: &[Option<Drop>],
) -> Vec<Option<Point>> {
    /// The starts tried: each may cost a search over a whole map.
    const STARTS: usize = 6;
    const GRACES: usize = 3;
    let ground = |d: &Drop| {
        let far = |p: &Point| (p[0] - d.at[0]).hypot(p[1] - d.at[1]).hypot(p[2] - d.at[2]);
        let nearest = |of: &[Point], n: usize| {
            let mut of: Vec<Point> = of.iter().copied().filter(|p| *p != d.at).collect();
            of.sort_by(|a, b| far(a).total_cmp(&far(b)));
            of.truncate(n);
            of
        };
        let mut under = None;
        for p in nearest(from, STARTS)
            .into_iter()
            .chain(nearest(graces, GRACES))
        {
            let grounds = graph.ground_about(p, true, d.at, d.about(graph), WALK_MAX_M);
            if grounds.is_empty() {
                continue;
            }
            // Under a guard: another start may reach its level.
            let to = d.choose(&grounds);
            if to.is_none_or(|p| d.meets(p)) {
                return to;
            }
            under = under.or(to);
        }
        under
    };
    drops
        .iter()
        .map(|d| ground(d.as_ref().filter(|d| d.map == map)?))
        .collect()
}

/// The drop stop the way leads to now, kept by the path thread.
#[derive(Clone, Debug, Default)]
pub struct Looking {
    stop: Option<(String, u32)>,
    /// The ground chosen near it, once it was looked for (none in there:
    /// the way goes to the enemy's own spot).
    goal: Option<Option<Point>>,
    inside: bool,
    /// When the walk from the player was looked at last, off the floors.
    walked: Option<f64>,
    /// How far over the player the enemy was told to be (0: about level).
    up_m: f32,
}

impl Looking {
    /// Takes the stop walked to now; another one starts anew.
    pub fn follow(&mut self, stop: Option<(&str, u32)>) {
        let same = match (&self.stop, stop) {
            (Some((r, w)), Some((route, waypoint))) => r == route && *w == waypoint,
            (None, None) => true,
            _ => false,
        };
        if !same {
            *self = Looking {
                stop: stop.map(|(r, w)| (r.to_string(), w)),
                ..Looking::default()
            };
        }
    }

    pub fn goal(&self) -> Option<Point> {
        self.goal.flatten()
    }

    /// Whether the ground was looked for since the stop, or its enemy, is
    /// known: before that a way may still lead up to the perch.
    pub fn settled(&self) -> bool {
        self.goal.is_some()
    }

    pub fn set_goal(&mut self, goal: Option<Point>) {
        self.goal = Some(goal);
    }

    /// The player is elsewhere (a load, fast travel, a death): the area
    /// is entered anew, and its ground looked for from there.
    pub fn leave(&mut self) {
        let stop = self.stop.take();
        *self = Looking {
            stop,
            ..Looking::default()
        };
    }

    /// The stop whose area the player is in.
    pub fn stop(&self) -> Option<&(String, u32)> {
        self.stop.as_ref().filter(|_| self.inside)
    }

    /// Whether the player at `here` is in the area of `drop` at `now`
    /// (seconds). They enter it near the spot or at the end of the way,
    /// with no closed way on the
    /// `path` and only a short walk to its ground from where they are now
    /// (never through a wall or a floor), and stay in it until they are
    /// well away or off its floors with no short walk back: looking for
    /// what fell must not start the way again. `walk`: whether a walk of
    /// at most so many metres leads to a point from here; none where the
    /// player stands on no known ground (a jump).
    pub fn look(
        &mut self,
        drop: &Drop,
        path: Option<&PathInfo>,
        here: Here,
        now: f64,
        walk: impl FnOnce(Point, f32) -> Option<bool>,
    ) -> bool {
        let (enter, enter_walk, stay) = drop.reach();
        let ground = self.goal().unwrap_or(drop.at);
        let off = (here.at[0] - drop.at[0]).hypot(here.at[1] - drop.at[1]);
        let at_ground = (here.at[0] - ground[0]).hypot(here.at[1] - ground[1]) <= AT_GROUND_M;
        let floor = here.have_height
            && [ground[2], drop.at[2]]
                .iter()
                .any(|h| (h - here.at[2]).abs() <= LEVEL_M);
        let due =
            |last: Option<f64>, gap: f64| last.is_none_or(|t| !(0.0..gap).contains(&(now - t)));
        let was = self.inside;
        self.inside = drop.map == here.map
            && if was {
                off <= stay
                    && (floor || !due(self.walked, STAY_GAP_S) || {
                        self.walked = Some(now);
                        walk(ground, stay).unwrap_or(true)
                    })
            } else {
                (off <= enter || at_ground)
                    && floor
                    && self.settled()
                    && path.is_some_and(|p| {
                        p.found
                            && p.via.is_empty()
                            && p.blocked.is_none()
                            && !p.ends_short
                            && !p.no_way_in
                            && p.entrance.is_none()
                    })
                    && due(self.walked, ENTER_GAP_S)
                    && {
                        self.walked = Some(now);
                        walk(ground, enter_walk) == Some(true)
                    }
            };
        if self.inside != was {
            self.walked = None;
            self.up_m = 0.0;
        }
        self.inside
    }

    /// How far over (+) or under the player at `here` the enemy of `drop`
    /// is, in whole metres; none about level with them. It stays as told
    /// until it is clearly another height.
    pub fn up(&mut self, drop: &Drop, here: Here) -> Option<i32> {
        if here.have_height {
            let up = drop.at[2] - here.at[2];
            let far = up.abs() >= CLUE_M;
            if self.up_m == 0.0 || (up - self.up_m).abs() >= CLUE_STEP_M {
                self.up_m = if far { up.round() } else { 0.0 };
            }
        }
        (self.up_m != 0.0).then_some(self.up_m as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigate::{Follower, Target};
    use crate::paths::GraphBuilder;

    const MAP: MapName = MapName::Overworld;

    fn enemy(at: Point) -> Drop {
        Drop {
            map: MAP,
            at,
            flees: false,
            comes_down: false,
        }
    }

    fn here(at: Point) -> Here {
        Here {
            map: MAP,
            at,
            have_height: true,
        }
    }

    /// A yard 100 m long at height 0; a ledge at (50, 6) `up` over it,
    /// with a stair to it from the yard's far end when `stair`.
    fn yard(up: f32, stair: bool) -> Graph {
        let mut b = GraphBuilder::default();
        let floor: Vec<u32> = (0..=25)
            .map(|i| b.add_node([i as f32 * 4.0, 0.0, 0.0]))
            .collect();
        for w in floor.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        let ledge = b.add_node([50.0, 6.0, up]);
        let end = b.add_node([54.0, 6.0, up]);
        b.add_two_way(ledge, end);
        if stair {
            let mut last = floor[25];
            for i in 1..=5 {
                let n = b.add_node([100.0 - 9.0 * i as f32, 30.0, up * i as f32 / 5.0]);
                b.add_two_way(last, n);
                last = n;
            }
            b.add_two_way(last, end);
        }
        b.finish(MAP)
    }

    fn mark(gate: &str, kind: Kind) -> Mark {
        Mark {
            gate: gate.into(),
            kind,
            says: "Dropped by an enemy here".into(),
        }
    }

    #[test]
    fn only_what_an_enemy_carries_is_an_area() {
        let of = |gate, kind, npc| Drop::of(&mark(gate, kind), MAP, [1.0, 2.0, 3.0], npc);
        let hand = of("enemy-drop", Kind::Drop, Some(42_408_521)).unwrap();
        assert!(hand.comes_down && !hand.flees);
        let guard = of("enemy-drop", Kind::Drop, Some(43_000_010)).unwrap();
        assert!(!guard.comes_down && !guard.flees);
        let scarab = of("scarab", Kind::Drop, Some(41_913_020)).unwrap();
        assert!(scarab.flees && !scarab.comes_down);
        let unseen = of("scarab-invisible", Kind::Drop, Some(41_914_034)).unwrap();
        assert_eq!(unseen.reach(), scarab.reach());
        // It rolls away: its area is wider, both ways.
        assert!(scarab.reach().0 > guard.reach().0 && scarab.reach().1 > guard.reach().1);
        for kind in [Kind::Lock, Kind::Door, Kind::Boss, Kind::Night] {
            assert_eq!(of("x", kind, None), None);
        }
    }

    /// The enemies whose own spot no way reaches (a perch, a flier, an
    /// invader over a pit): from a grace near each the way ends on ground
    /// from where the player looks for it. Map, spot, `NpcParam` row,
    /// scarab, grace.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn a_way_leads_near_every_enemy_out_of_reach() {
        let rows: [(MapName, Point, Option<i32>, bool, Point); 18] = [
            (
                MapName::Overworld,
                [1925.6, 3755.0, 327.7],
                Some(42_408_821),
                false,
                [1843.7, 3748.5, 350.5],
            ),
            (
                MapName::Overworld,
                [1918.7, 3796.2, 324.1],
                Some(42_407_021),
                false,
                [1902.5, 3846.4, 316.0],
            ),
            (
                MapName::Overworld,
                [1934.1, 3804.3, 328.1],
                Some(42_407_121),
                false,
                [1902.5, 3846.4, 316.0],
            ),
            (
                MapName::Overworld,
                [1940.4, 3845.5, 322.7],
                Some(42_407_321),
                false,
                [1902.5, 3846.4, 316.0],
            ),
            (
                MapName::Overworld,
                [6276.7, 2631.1, 1756.2],
                Some(42_406_350),
                false,
                [6218.3, 2621.2, 1706.5],
            ),
            (
                MapName::Overworld,
                [5953.3, 2864.9, 1799.9],
                Some(42_405_250),
                false,
                [5957.0, 3013.5, 1802.5],
            ),
            (
                MapName::Overworld,
                [6383.5, 2774.5, 1835.1],
                Some(42_406_450),
                false,
                [6218.3, 2621.2, 1706.5],
            ),
            (
                MapName::Dlc,
                [5227.6, 4317.1, 366.5],
                Some(62_015_095),
                false,
                [5235.3, 4304.9, 344.7],
            ),
            (
                MapName::Dlc,
                [5328.3, 5374.0, 375.5],
                Some(62_015_090),
                false,
                [5333.5, 5337.6, 339.0],
            ),
            (
                MapName::Dlc,
                [5804.8, 5032.6, 426.8],
                Some(62_013_090),
                false,
                [5931.2, 4943.1, 472.0],
            ),
            (
                MapName::Underground,
                [4697.8, 6968.4, -467.4],
                Some(41_913_064),
                true,
                [4588.2, 7027.9, -482.0],
            ),
            (
                MapName::Overworld,
                [2090.0, 5241.5, 249.3],
                Some(41_912_020),
                true,
                [2057.1, 5366.5, 242.8],
            ),
            (
                MapName::Overworld,
                [6237.9, 2438.5, 1704.0],
                Some(41_912_050),
                true,
                [6314.3, 2302.1, 1667.1],
            ),
            (
                MapName::Overworld,
                [5511.9, 2035.7, 1336.5],
                Some(41_905_052),
                true,
                [5278.6, 1955.7, 1285.9],
            ),
            (
                MapName::Overworld,
                [6493.5, 2099.1, 1667.2],
                Some(1_300_000),
                false,
                [6314.3, 2302.1, 1667.1],
            ),
            (
                MapName::Overworld,
                [6377.9, 2060.0, 1681.6],
                Some(1_300_000),
                false,
                [6314.3, 2302.1, 1667.1],
            ),
            (
                MapName::Underground,
                [5886.5, 6826.2, -252.1],
                Some(523_770_068),
                false,
                [5918.7, 6917.4, -230.4],
            ),
            (
                MapName::Overworld,
                [5210.7, 2467.5, 1284.1],
                None,
                false,
                [5399.5, 2326.2, 1266.9],
            ),
        ];
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let world = graphs.world_all(&|_| {}).unwrap();
        const RIDDEN: [Point; 2] = [[4697.8, 6968.4, -467.4], [5511.9, 2035.7, 1336.5]];
        // This one is come to on foot as well.
        const ON_FOOT: Point = [4697.8, 6968.4, -467.4];
        let mut ridden = Vec::new();
        let mut lost = Vec::new();
        for (map, at, npc, scarab, grace) in rows {
            let gate = if scarab {
                SCARAB_GATES[0]
            } else {
                "enemy-drop"
            };
            let drop = Drop::of(&mark(gate, Kind::Drop), map, at, npc).unwrap();
            let g = graphs.raw(map, &|_| {}).unwrap();
            let here = Here {
                map,
                at: grace,
                have_height: true,
            };
            let to = drop.goal(Some(&g), Some(&world), here);
            // An order of stops finds it too, from the same grace.
            let order = settle(&g, map, &[grace], &[], &[Some(drop)])[0];
            println!("{at:?}: {to:?}, order {order:?}");
            let near = |p: Point| {
                let off = (p[0] - at[0]).hypot(p[1] - at[1]);
                off <= HIGH_M.0 && (-HIGH_M.2..=HIGH_M.1).contains(&(p[2] - at[2]))
            };
            // With the whistle the spot itself is reached.
            if RIDDEN.contains(&at) {
                assert_eq!(to, None, "{at:?}");
                ridden.push((map, at, drop, here));
            } else if let Some(to) = to {
                if !near(to) {
                    lost.push(at);
                }
            } else {
                // To the spot itself: that way ends on the ground below it.
                let way = world.find(map, grace, true, map, [at[0], at[1]], Some(at[2]));
                let end = way.ok().and_then(|w| {
                    let last = w.parts.last().filter(|p| !p.ends_short && !w.no_way_in)?;
                    last.points.last().copied()
                });
                println!("{at:?}: the way to the spot ends at {end:?}");
                if !end.is_some_and(near) {
                    lost.push(at);
                }
            }
        }
        // Who has no whistle is led to the ground near it as before.
        assert_eq!(ridden.len(), RIDDEN.len());
        graphs.set_state(crate::ways::WorldState::observed());
        let world = graphs.world(&|_| {}).unwrap();
        for (map, at, drop, here) in ridden {
            let g = graphs.get(map, &|_| {}).unwrap();
            let to = drop.goal(Some(&g), Some(&world), here);
            println!("{at:?} without the whistle: {to:?}");
            if at == ON_FOOT {
                assert_eq!(to, None, "{at:?}");
                continue;
            }
            let off = |p: Point| (p[0] - at[0]).hypot(p[1] - at[1]) <= HIGH_M.0;
            if !to.is_some_and(off) {
                lost.push(at);
            }
        }
        assert!(lost.is_empty(), "{lost:?}");
    }

    #[test]
    fn the_way_goes_to_the_ground_under_a_perch() {
        let from = here([0.0, 0.0, 0.0]);
        // The perch has no ground of its own, or only what no walk reaches.
        for ledge in [40.0, 10.0] {
            let g = yard(ledge, false);
            let p = enemy([50.0, 6.0, 10.0]).goal(Some(&g), None, from).unwrap();
            assert_eq!(p[2], 0.0);
            assert!((p[0] - 50.0).hypot(p[1] - 6.0) <= 8.0, "{p:?}");
        }
        // A hand and a guard alike: only what is reached can be led to.
        let g = yard(10.0, false);
        let hand = Drop {
            comes_down: true,
            ..enemy([50.0, 6.0, 10.0])
        };
        assert_eq!(hand.goal(Some(&g), None, from).unwrap()[2], 0.0);
        // Nothing walkable near it: a real "no way", the spot stays.
        let g = yard(10.0, false);
        assert_eq!(enemy([50.0, 6.0, 30.0]).goal(Some(&g), None, from), None);
        assert_eq!(enemy([50.0, 40.0, 0.0]).goal(Some(&g), None, from), None);
    }

    #[test]
    fn a_guard_stays_up_on_its_wall_and_a_hand_comes_down() {
        let g = yard(10.0, true);
        let from = here([40.0, 0.0, 0.0]);
        let guard = enemy([50.0, 6.0, 10.0]);
        assert_eq!(guard.goal(Some(&g), None, from), None);
        let hand = Drop {
            comes_down: true,
            ..guard
        };
        assert_eq!(hand.goal(Some(&g), None, from).unwrap()[2], 0.0);
        // From up there its own ledge is the nearer.
        assert_eq!(hand.goal(Some(&g), None, here([54.0, 6.0, 10.0])), None);
    }

    /// The yard, and a stair to a gallery at the guard's height but 12 m
    /// from it: the walk there is longer than the one under the guard.
    fn gallery() -> Graph {
        gallery_to(18.0)
    }

    /// ... with its edge at `edge`.
    fn gallery_to(edge: f32) -> Graph {
        let mut b = GraphBuilder::default();
        let floor: Vec<u32> = (0..=25)
            .map(|i| b.add_node([i as f32 * 4.0, 0.0, 0.0]))
            .collect();
        for w in floor.windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        let mut last = floor[25];
        for i in 1..=5 {
            let n = b.add_node([100.0 - 9.0 * i as f32, 30.0, 2.0 * i as f32]);
            b.add_two_way(last, n);
            last = n;
        }
        let end = b.add_node([50.0, edge, 10.0]);
        b.add_two_way(last, end);
        b.finish(MAP)
    }

    #[test]
    fn a_guard_that_stays_up_is_met_on_its_own_level_when_one_is_reached() {
        let g = gallery();
        let from = here([40.0, 0.0, 0.0]);
        let guard = enemy([50.0, 6.0, 10.0]);
        assert_eq!(guard.goal(Some(&g), None, from), Some([50.0, 18.0, 10.0]));
        let hand = Drop {
            comes_down: true,
            ..guard
        };
        assert_eq!(hand.goal(Some(&g), None, from).unwrap()[2], 0.0);
        // Best order leads there too, also when only another stop, up
        // there, reaches it.
        let to = |from: &[Point], g: &Graph| settle(g, MAP, from, &[], &[Some(guard)])[0];
        assert_eq!(to(&[from.at], &g), Some([50.0, 18.0, 10.0]));
        let mut b = GraphBuilder::default();
        let low: Vec<u32> = (0..5)
            .map(|i| b.add_node([44.0 + 4.0 * i as f32, 0.0, 0.0]))
            .collect();
        let up: Vec<u32> = (0..5)
            .map(|i| b.add_node([50.0, 18.0 + 4.0 * i as f32, 10.0]))
            .collect();
        for w in low.windows(2).chain(up.windows(2)) {
            b.add_two_way(w[0], w[1]);
        }
        let g = b.finish(MAP);
        assert_eq!(to(&[[44.0, 0.0, 0.0]], &g).unwrap()[2], 0.0);
        let both = [[44.0, 0.0, 0.0], [50.0, 34.0, 10.0]];
        assert_eq!(to(&both, &g), Some([50.0, 18.0, 10.0]));
    }

    /// Whatever ground is chosen, the player at the end of the way there
    /// is in the area: also up to the 15 m it is looked for in, and a
    /// step past the way's end.
    #[test]
    fn the_area_opens_at_the_end_of_its_own_way_however_far_the_enemy() {
        for (edge, off) in [(18.0, 12.0), (19.0, 13.0), (21.0, 15.0)] {
            let g = gallery_to(edge);
            let guard = enemy([50.0, 6.0, 10.0]);
            let mut l = Looking::default();
            l.follow(Some(("r", 1)));
            l.set_goal(guard.goal(Some(&g), None, here([40.0, 0.0, 0.0])));
            let end = l.goal().unwrap();
            assert_eq!((end, end[1] - 6.0), ([50.0, edge, 10.0], off));
            let path = way(&g, [40.0, 0.0, 0.0], end);
            let look = |l: &mut Looking, at: Point, now: f64| {
                l.look(&guard, Some(&path), here(at), now, |to, m| {
                    g.walks_to(at, true, to, m)
                })
            };
            // Under the gallery's edge it is the way up that counts.
            assert!(!look(&mut l, [50.0, 0.0, 0.0], 0.0));
            let mut past = l.clone();
            assert!(look(&mut l, end, 5.0), "{edge}");
            assert!(look(&mut past, [50.0, edge + 3.0, 10.0], 5.0), "{edge}");
        }
        // Near is as far as ground is looked for, also off the way's end.
        let g = yard(10.0, false);
        let drop = enemy([50.0, 6.0, 10.0]);
        let enters = |x: f32| {
            let mut l = Looking::default();
            l.follow(Some(("r", 1)));
            l.set_goal(Some([52.0, 0.0, 0.0]));
            let path = way(&g, [x, 0.0, 0.0], [52.0, 0.0, 0.0]);
            l.look(&drop, Some(&path), here([x, 0.0, 0.0]), 0.0, |to, m| {
                g.walks_to([x, 0.0, 0.0], true, to, m)
            })
        };
        assert!(enters(37.0));
        assert!(!enters(34.0));
    }

    #[test]
    fn a_lit_grace_is_a_start_for_a_drop_no_stop_leads_to() {
        let g = yard(10.0, false);
        let drops = [Some(enemy([50.0, 6.0, 10.0]))];
        // Only the drop itself on this map: its perch is no start.
        assert_eq!(
            settle(&g, MAP, &[drops[0].unwrap().at], &[], &drops),
            [None]
        );
        let grace = [[0.0, 0.0, 0.0]];
        let to = settle(&g, MAP, &[drops[0].unwrap().at], &grace, &drops);
        assert_eq!(to[0].unwrap()[2], 0.0);
    }

    #[test]
    fn an_order_takes_the_ground_the_start_or_another_stop_reaches() {
        let g = yard(10.0, false);
        let perch = enemy([50.0, 6.0, 10.0]);
        let far = enemy([50.0, 80.0, 10.0]);
        let drops = [None, Some(perch), Some(far)];
        // The first start is off the graph.
        let from = [[500.0, 500.0, 0.0], [0.0, 0.0, 0.0]];
        let out = settle(&g, MAP, &from, &[], &drops);
        assert_eq!(out[0], None);
        assert_eq!(out[1].unwrap()[2], 0.0);
        assert_eq!(out[2], None);
        assert_eq!(settle(&g, MapName::Dlc, &from, &[], &drops), [None; 3]);
    }

    /// The path to the ground `goal` near it, found from `at`.
    fn way(g: &Graph, at: Point, p: Point) -> PathInfo {
        let t = Target {
            route: "r".into(),
            waypoint: 1,
            name: String::new(),
            map: MAP,
            x: p[0],
            y: p[1],
            h: Some(p[2]),
            dungeon: None,
        };
        Follower::default()
            .find(here(at), t, Some(g), None, 1)
            .clone()
    }

    /// A long wall between two rows of ground, open at its far end only;
    /// a drop on the ground at its near end.
    #[test]
    fn the_area_opens_only_on_a_short_walk_from_where_the_player_is() {
        let mut b = GraphBuilder::default();
        let row = |b: &mut GraphBuilder, y: f32| -> Vec<u32> {
            let r: Vec<u32> = (0..=10)
                .map(|i| b.add_node([i as f32 * 4.0, y, 0.0]))
                .collect();
            for w in r.windows(2) {
                b.add_two_way(w[0], w[1]);
            }
            r
        };
        let (near, far) = (row(&mut b, 0.0), row(&mut b, 3.0));
        b.add_two_way(near[10], far[10]);
        let g = b.finish(MAP);
        let drop = enemy([0.0, 0.0, 0.0]);
        let mut l = Looking::default();
        l.follow(Some(("r", 1)));
        l.set_goal(drop.goal(Some(&g), None, here([40.0, 3.0, 0.0])));
        // The way round the wall, found from its opening; then a few steps
        // along its wrong side, 3 m from the way's end.
        let path = way(&g, [40.0, 3.0, 0.0], drop.at);
        let mut look = |at: Point, now: f64| {
            l.look(&drop, Some(&path), here(at), now, |to, m| {
                g.walks_to(at, true, to, m)
            })
        };
        assert!(!look([0.0, 3.0, 0.0], 0.0));
        // Round it: at once, once the walk is looked at again.
        assert!(!look([8.0, 0.0, 0.0], 0.5));
        assert!(look([8.0, 0.0, 0.0], 1.1));
    }

    #[test]
    fn staying_in_the_area_needs_its_floor_or_a_short_walk() {
        let g = yard(10.0, false);
        let drop = enemy([50.0, 6.0, 10.0]);
        let mut l = Looking::default();
        l.follow(Some(("r", 1)));
        l.set_goal(drop.goal(Some(&g), None, here([0.0, 0.0, 0.0])));
        let path = way(&g, [44.0, 0.0, 0.0], l.goal().unwrap());
        let asked = std::cell::Cell::new(0);
        let look = |l: &mut Looking, at: Point, now: f64, near: Option<bool>| {
            l.look(&drop, Some(&path), here(at), now, |_, _| {
                asked.set(asked.get() + 1);
                near
            })
        };
        assert!(look(&mut l, [44.0, 0.0, 0.0], 0.0, Some(true)));
        // On its floors the walk is not looked at.
        assert!(look(&mut l, [60.0, 0.0, 1.0], 1.0, Some(false)));
        assert!(look(&mut l, [50.0, 4.0, 12.0], 2.0, Some(false)));
        assert_eq!(asked.get(), 1);
        // Off them now and then; in a jump it stays.
        for (now, near) in [
            (3.0, Some(true)),
            (3.2, Some(false)),
            (4.9, Some(false)),
            (5.1, None),
        ] {
            assert!(look(&mut l, [70.0, 0.0, 18.0], now, near));
        }
        assert_eq!(asked.get(), 3);
        // No short walk back: the way again.
        assert!(!look(&mut l, [70.0, 0.0, 18.0], 7.2, Some(false)));
        // A load ends it, and the ground is looked for anew.
        assert!(look(&mut l, [44.0, 0.0, 0.0], 8.5, Some(true)));
        l.leave();
        assert_eq!((l.stop(), l.settled()), (None, false));
        assert!(!look(&mut l, [44.0, 0.0, 0.0], 10.0, Some(true)));
    }

    #[test]
    fn the_enemys_height_is_told_from_5_m_on_and_stays_for_small_steps() {
        let drop = enemy([50.0, 6.0, 12.0]);
        let mut l = Looking::default();
        let mut up = |h: f32| l.up(&drop, here([50.0, 0.0, h]));
        assert_eq!(up(7.5), None);
        assert_eq!(up(0.0), Some(12));
        // A step, a stair, a jump: as told.
        for h in [0.6, 1.4, 1.9, 0.3] {
            assert_eq!(up(h), Some(12));
        }
        assert_eq!(up(3.2), Some(9));
        assert_eq!(up(9.0), None);
        assert_eq!(up(20.4), Some(-8));
        assert_eq!(
            Drop::says("Dropped by an enemy here", None),
            "Dropped by an enemy here"
        );
        assert_eq!(
            Drop::says("Dropped by an enemy here", Some(12)),
            "Dropped by an enemy here, 12 m above you"
        );
        assert_eq!(
            Drop::says("Kill the scarab (it flees)", Some(-8)),
            "Kill the scarab, 8 m below you (it flees)"
        );
    }

    #[test]
    fn once_in_the_area_the_player_looks_around_until_well_away() {
        let g = yard(10.0, false);
        let drop = enemy([50.0, 6.0, 10.0]);
        let mut l = Looking::default();
        l.follow(Some(("r", 1)));
        let mut now = 0.0;
        let mut look = |l: &mut Looking, at: Point| {
            let goal = drop.goal(Some(&g), None, here([0.0, 0.0, 0.0]));
            l.set_goal(goal);
            let path = way(&g, at, goal.unwrap());
            now += 3.0;
            l.look(&drop, Some(&path), here(at), now, |to, m| {
                g.walks_to(at, true, to, m)
            })
        };
        assert!(!look(&mut l, [20.0, 0.0, 0.0]));
        // Under the perch, not up on it.
        assert!(look(&mut l, [44.0, 0.0, 0.0]));
        assert_eq!(l.stop(), Some(&("r".to_string(), 1)));
        // Looking up to 40 m off does not start the way again; more does.
        assert!(look(&mut l, [88.0, 0.0, 0.0]));
        assert!(look(&mut l, [12.0, 0.0, 0.0]));
        assert!(!look(&mut l, [0.0, 0.0, 0.0]));
        assert!(!look(&mut l, [12.0, 0.0, 0.0]));
        // Another stop starts anew.
        assert!(look(&mut l, [50.0, 0.0, 0.0]));
        l.follow(Some(("r", 2)));
        assert_eq!(l.stop(), None);
        // No short walk to it known (a wall between): not in the area.
        l.set_goal(None);
        assert!(!l.look(&drop, None, here([50.0, 0.0, 0.0]), 99.0, |_, _| Some(true)));
    }
}
