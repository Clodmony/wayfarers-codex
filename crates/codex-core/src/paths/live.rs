//! Fixes to the walking graphs by hand. [`HAND`] holds the ones walked in
//! the game and kept; every reading of the graphs applies them
//! ([`crate::navigate::bind_drops`]).
//!
//! Live fixes (developer builds only, feature `live-fixes`): a file of
//! changes that the running mod applies when it reads the graphs, and again
//! within a second of each change to the file, so a wrong or missing way can
//! be tried in the game without a restart. A fix that holds is then moved
//! into [`HAND`]; the file is never part of a release.
//!
//! `live-fixes.json`, beside the `paths` folder, by map:
//!
//! ```json
//! {"overworld": [
//!   {"cut": [[1786.0, 4941.0, 406.25], [1785.0, 4941.25, 420.75]]},
//!   {"cut": [[x, y, h], [x, y, h]], "one_way": true},
//!   {"add": "walk", "from": [x, y, h], "to": [x, y, h]},
//!   {"add": "board", "from": [1930.0, 4949.2, 289.15], "to": [1925.8, 4955.5, 398.0]},
//!   {"add": "drop", "from": [x, y, h], "to": [x, y, h]}
//! ]}
//! ```
//!
//! `cut` takes the link out both ways (`one_way`: only from the first point
//! to the second). `add` is `walk` (both ways), `ladder` (both ways, named
//! as a ladder), `drop` or `jump` (one way, from the first point). Points
//! are map pixels and height, as the page and `/api/position` give them;
//! each is taken to the nearest node within 3 m across and 2 m up or down.
//! `board` (also `lift`) adds a boarding floor for a hand lift. Give its
//! existing landing as `to`. The lift keeps its name and direction.

use super::{Graph, Link, LinkKind, MapName, NoteKind, Point, dist2, point_to_segment};
use serde::Deserialize;
use std::collections::HashSet;

/// The file's name, beside the paths folder.
pub const FILE: &str = "live-fixes.json";

/// How a hand fix changes the graph.
#[derive(Clone, Copy)]
enum Hand {
    /// Takes the link out both ways.
    Cut,
    /// A link both ways, no note.
    Walk,
    /// A jump over a barrier, one way from the first point.
    Jump,
    /// A deep fall the game catches, one way from the first point.
    Caught,
    /// A fall that costs no health, one way from the first point.
    Drop,
}

/// Dragon's Pit: the network's points outside the cave mouth and behind it.
const MOUTH: [Point; 2] = [[5128.75, 6004.75, 364.0], [5147.5, 6000.5, 361.0]];

/// Dragon's Pit: the network's points on the rim and on the pit's floor.
const PIT: [Point; 2] = [[5276.0, 5955.25, 294.75], [5278.5, 5956.5, 96.5]];

/// The drop from the plateau at Charo's Hidden Grave to the Cerulean Coast:
/// the network's points above and below.
const COAST: [Point; 2] = [[5399.5, 6584.0, 41.0], [5397.75, 6581.5, 23.5]];

const CROWN_ROOFS: [Point; 2] = [[1779., 4967.75, 431.5], [1770.5, 4965., 426.25]];

impl Graph {
    /// The roof cells are several metres back from the actual edges.
    /// Keep both graph anchors and steer the running jump between them.
    pub(super) fn crown_jump(&self, a: u32, b: u32) -> Option<[Point; 2]> {
        (self.map == MapName::Overworld
            && self.position(a) == CROWN_ROOFS[0]
            && self.position(b) == CROWN_ROOFS[1]
            && self.falls.ledges.get(&(a, b)) == Some(&NoteKind::Jump))
        .then_some([[1777.1, 4967.7, 432.6], [1771.5, 4966.2, 427.7]])
    }

    /// The drop to the Cerulean Coast as it was walked, six of six without
    /// loss of health: along the ledge to its west tip and off to the west.
    /// Seven metres further west a body missed the floor below and died.
    pub(super) fn coast_line(&self, a: u32, b: u32) -> Option<[Point; 6]> {
        (self.map == MapName::Dlc && self.position(a) == COAST[0] && self.position(b) == COAST[1])
            .then_some([
                [5401.3, 6583.5, 41.6],
                [5400.3, 6584.75, 41.4],
                [5399.2, 6585.0, 41.1],
                [5397.0, 6585.0, 25.2],
                [5397.3, 6583.25, 24.1],
                COAST[1],
            ])
    }

    /// The cave mouth of Dragon's Pit is open on its north side only; rocks
    /// fill the rest. As a body went through it in the game.
    pub(super) fn mouth_line(&self, a: u32, b: u32) -> Option<Vec<Point>> {
        let ends = [self.position(a), self.position(b)];
        let mut line = vec![
            MOUTH[0],
            [5134.5, 6005.0, 364.3],
            [5137.0, 6004.6, 364.0],
            [5139.4, 6003.6, 363.6],
            [5141.0, 6003.8, 363.3],
            [5142.7, 6003.4, 362.8],
            [5143.2, 6002.4, 362.5],
            [5144.2, 6000.8, 362.0],
            [5145.1, 6000.5, 361.7],
            MOUTH[1],
        ];
        if ends == [MOUTH[1], MOUTH[0]] {
            line.reverse();
        } else if ends != MOUTH {
            return None;
        }
        (self.map == MapName::Dlc).then_some(line)
    }

    /// Dragon's Pit: the rim's edge and the landing under it. Region 43012500
    /// ("fall death disabled", 40 by 21 m over the floor) runs the shared
    /// events 90005690 and 90005691 there.
    pub(super) fn pit_jump(&self, a: u32, b: u32) -> Option<[Point; 2]> {
        (self.map == MapName::Dlc && self.position(a) == PIT[0] && self.position(b) == PIT[1])
            .then_some([[5277.5, 5960.5, 294.5], [5277.5, 5963.0, 96.0]])
    }
}

/// The steps of [`HAND`] the player walked, both ways where it is a walk.
pub(super) fn walked(map: MapName) -> Vec<[Point; 2]> {
    let steps = HAND.iter().filter(|h| h.0 == map);
    steps
        .flat_map(|&(_, kind, p, q)| match kind {
            Hand::Cut => vec![],
            Hand::Walk => vec![[p, q], [q, p]],
            Hand::Jump | Hand::Caught | Hand::Drop => vec![[p, q]],
        })
        .collect()
}

/// Fixes walked in the game and kept, in the live file's terms.
///
/// The roof way to the Lazuli Glintstone Crown in Raya Lucaria (owner's
/// walk, 2026-12-20, finding 21): the ladder beside the crab ends at 406 m,
/// the builder joined it to the floor 14.5 m above; the real way goes over
/// the roofs, jumping to the lower roof and following it to the crown.
const HAND: &[(MapName, Hand, Point, Point)] = &[
    // Dragon's Pit, the way to Charo's Hidden Grave and the Jagged Peak. Two
    // sheets of fog across the cave mouth stood as walls in the build.
    (MapName::Dlc, Hand::Walk, MOUTH[0], MOUTH[1]),
    (MapName::Dlc, Hand::Caught, PIT[0], PIT[1]),
    (MapName::Dlc, Hand::Drop, COAST[0], COAST[1]),
    // Caria chapel. The mesh continues through the masonry onto a
    // floor at 349 inside the base, below the grace room at 350.5.
    // Cut the two entrances from outside, leaving the room accessible.
    (
        MapName::Overworld,
        Hand::Cut,
        [1854.5, 3754.5, 349.],
        [1847.25, 3753.75, 349.],
    ),
    (
        MapName::Overworld,
        Hand::Cut,
        [1852., 3761.25, 349.],
        [1845., 3760.25, 349.],
    ),
    // The cliff path past Stormveil, from Liurnia: a masonry wall under the
    // broken bridge. The drop beside it, down from Limgrave, stays.
    (
        MapName::Overworld,
        Hand::Cut,
        [3281.75, 6462.75, 237.5],
        [3283.25, 6460., 242.75],
    ),
    // The wall north of Behind the Castle.
    (
        MapName::Overworld,
        Hand::Cut,
        [4011.25, 8698.25, 110.5],
        [4009.25, 8689.25, 109.75],
    ),
    (
        MapName::Overworld,
        Hand::Cut,
        [4009.25, 8689.25, 109.75],
        [4012.25, 8674.25, 109.75],
    ),
    (
        MapName::Overworld,
        Hand::Cut,
        [1786.0, 4941.0, 406.25],
        [1785.0, 4941.25, 420.75],
    ),
    (
        MapName::Overworld,
        Hand::Jump,
        CROWN_ROOFS[0],
        CROWN_ROOFS[1],
    ),
    (
        MapName::Overworld,
        Hand::Walk,
        [1764.0, 4965.0, 427.25],
        [1754.25, 4965.0, 426.5],
    ),
    // Caria Manor. The doorway out of the Royal Moongazing Grounds
    // straddles two tiles.
    (
        MapName::Overworld,
        Hand::Walk,
        [1883., 3590.5, 431.],
        [1876.5, 3583.25, 431.],
    ),
    // From the crystal room, jump the railing to the lower floor.
    (
        MapName::Overworld,
        Hand::Jump,
        [1825., 3741.25, 357.75],
        [1830.25, 3746., 350.5],
    ),
    // The sloping approach to Ranni's Rise. It clips the corner of a low
    // block; the walk in the game stepped over it both ways.
    (
        MapName::Overworld,
        Hand::Walk,
        [1636.75, 3683.25, 466.],
        [1626.75, 3683.75, 467.75],
    ),
    // Falls that killed the player in the game. Southwest of Caria Manor:
    // a runner flies past the ledge.
    (
        MapName::Overworld,
        Hand::Cut,
        [1747.25, 3980.75, 271.75],
        [1747., 3983.75, 263.],
    ),
    // The broken bridge near Seethewater Cave: past the platform, and a
    // wall on the way back up.
    (
        MapName::Overworld,
        Hand::Cut,
        [2490.5, 2708.5, 834.5],
        [2497.5, 2713.25, 820.25],
    ),
    // The boulder above The Ravine turns the player off the edge.
    (
        MapName::Overworld,
        Hand::Cut,
        [2165.75, 3932.25, 300.25],
        [2171.75, 3930.25, 301.25],
    ),
    // Deeproot Depths: a hole between two roots near Across the Roots, and a
    // gap in the ledge near Great Waterfall Crest.
    (
        MapName::Underground,
        Hand::Cut,
        [4299.25, 3292.5, 526.],
        [4302.25, 3284.5, 526.5],
    ),
    (
        MapName::Underground,
        Hand::Cut,
        [4464., 3481.75, 473.75],
        [4460., 3484.75, 473.5],
    ),
    // Ancestral Woods towards Night's Sacred Ground: a walker falls past both
    // landings, and the way on ends at a building.
    (
        MapName::Underground,
        Hand::Cut,
        [4852., 6737.5, -188.25],
        [4848.75, 6739.5, -195.],
    ),
    (
        MapName::Underground,
        Hand::Cut,
        [4839.5, 6752.5, -194.75],
        [4836.75, 6757., -198.5],
    ),
];

/// Caria Manor's east wall (finding 43, seen by the owner from outside):
/// the invented drops from the rocks before it into the yard behind.
/// Thirteen have a small field penalty and a pending verdict. One
/// crossing is too shallow for the drop scan, so costs alone miss it.
const CARIA_EAST_WALL: [[Point; 2]; 14] = [
    [[2028.0, 3650.0, 407.75], [2032.0, 3654.5, 403.75]],
    [[2028.0, 3650.0, 407.75], [2029.5, 3652.25, 397.25]],
    [[2047.0, 3658.5, 403.25], [2044.75, 3661.25, 397.25]],
    [[2031.75, 3649.75, 407.5], [2032.25, 3653.75, 397.25]],
    [[2025.5, 3652.5, 407.75], [2029.75, 3655.5, 397.25]],
    [[2041.5, 3654.75, 406.5], [2044.75, 3661.25, 397.25]],
    [[2041.5, 3654.75, 406.5], [2040.0, 3658.5, 397.25]],
    [[2036.0, 3657.0, 403.5], [2034.25, 3661.0, 397.25]],
    [[2053.25, 3662.25, 402.0], [2059.75, 3668.75, 397.25]],
    [[2068.75, 3669.75, 401.25], [2068.0, 3673.75, 397.25]],
    [[2068.75, 3669.75, 401.25], [2065.75, 3671.5, 397.25]],
    [[2061.5, 3666.0, 403.5], [2059.75, 3668.75, 397.25]],
    [[2072.75, 3673.0, 399.5], [2068.0, 3673.75, 397.25]],
    [[2057.0, 3663.5, 402.25], [2059.75, 3668.75, 397.25]],
];

/// The hand fixes of one map.
pub fn hand(map: MapName) -> Vec<Fix> {
    let wall = CARIA_EAST_WALL.map(|[p, q]| (MapName::Overworld, Hand::Cut, p, q));
    use super::ladders_dlc::{DEADLY, FALSE_FALLS, SHAFTS, WRONG_ENDS};
    let dlc = (WRONG_ENDS
        .iter()
        .chain(FALSE_FALLS)
        .chain(DEADLY)
        .chain(SHAFTS)
        .chain(super::refused::DLC))
    .map(|&[p, q]| (MapName::Dlc, Hand::Cut, p, q));
    let under = (super::refused::UNDERGROUND.iter())
        .chain(super::refused::UNDERGROUND_DEADLY)
        .map(|&[p, q]| (MapName::Underground, Hand::Cut, p, q));
    HAND.iter()
        .copied()
        .chain(wall)
        .chain(dlc)
        .chain(under)
        .filter(|h| h.0 == map)
        .map(|(_, kind, p, q)| match kind {
            Hand::Cut => Fix {
                cut: Some([p, q]),
                exact: true,
                one_way: false,
                add: None,
                from: None,
                to: None,
            },
            Hand::Walk | Hand::Jump | Hand::Caught | Hand::Drop => Fix {
                cut: None,
                exact: false,
                one_way: false,
                add: Some(
                    match kind {
                        Hand::Walk => "walk",
                        Hand::Jump => "jump",
                        Hand::Caught => "caught",
                        Hand::Drop => "drop",
                        Hand::Cut => unreachable!(),
                    }
                    .into(),
                ),
                from: Some(p),
                to: Some(q),
            },
        })
        .collect()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fix {
    #[serde(default)]
    cut: Option<[Point; 2]>,
    /// The ends are the very places of plan 35's nodes. Where the world
    /// network replaced them, the point next to one is another place, and
    /// cutting there takes out a good walk.
    #[serde(skip)]
    exact: bool,
    #[serde(default)]
    one_way: bool,
    #[serde(default)]
    add: Option<String>,
    #[serde(default)]
    from: Option<Point>,
    #[serde(default)]
    to: Option<Point>,
}

/// The fixes of one map from the file's text.
pub fn parse(text: &str, map: MapName) -> Result<Vec<Fix>, String> {
    let mut all: std::collections::BTreeMap<String, Vec<Fix>> =
        serde_json::from_str(text).map_err(|e| e.to_string())?;
    Ok(all.remove(map.as_str()).unwrap_or_default())
}

const ACROSS_M: f32 = 3.0;
const UP_DOWN_M: f32 = 2.0;

/// The stops mark the banks, not the centre of the moving platform.
/// The wheel runs vertically, so use the footprint between those marks
/// at every height in the span, including beside an intermediate ledge.
pub(crate) fn lift_offset(from: Point, to: Point, at: Point) -> Option<f32> {
    let z = at[2];
    (from[2].min(to[2])..=from[2].max(to[2]))
        .contains(&z)
        .then(|| point_to_segment(&at, &[from[0], from[1], z], &[to[0], to[1], z]))
}

impl Link {
    /// Only the always-open, one-way rides listed by hand. Never infer
    /// boarding on a scripted lift, even if its movement flag is missing.
    pub(crate) fn hand_lift(&self) -> bool {
        self.kind == LinkKind::Lift
            && !self.two_way
            && self.from.map == self.to.map
            && self.needs.is_none()
            && self.gate.as_ref().map_or_else(
                || self.name.as_deref() == Some(crate::ways::actions::ROTATING_LIFT),
                |g| g.hand && g.free && g.lift.is_none(),
            )
    }

    fn board_at(&self, at: Point) -> Self {
        let mut ride = self.clone();
        ride.from.at = at;
        if let Some(g) = &mut ride.gate {
            g.at = at;
        }
        ride
    }
}

impl Graph {
    /// Add connections from walkable floor beside each ride, only towards
    /// its listed exit. The east boarding floor at 289 m is just over 6 m
    /// from the line. Keep a metre clear of the landing itself. Only use
    /// the original spans so a row of floors cannot extend a ride sideways.
    pub(crate) fn lift_boardings(&self, links: &mut Vec<Link>) {
        const BOARD_M: f32 = 7.;
        let mut added = Vec::new();
        for l in links
            .iter()
            .filter(|l| l.from.map == self.map && l.hand_lift())
        {
            let (a, b) = (l.from.at, l.to.at);
            for n in self.near(a[0], a[1], dist2(&a, &b) + BOARD_M) {
                let p = self.position(n);
                if (p[2] - b[2]).abs() >= 1.
                    && lift_offset(a, b, p).is_some_and(|d| d <= BOARD_M)
                    && !self.ambiguous.contains(&n)
                    && !self.edges(n).is_empty()
                    && !links
                        .iter()
                        .chain(&added)
                        .any(|r| r.from.at == p && r.to == l.to)
                {
                    added.push(l.board_at(p));
                }
            }
        }
        links.extend(added);
    }

    /// The node nearest a point, within reach, or `None`.
    fn live_node(&self, p: Point) -> Option<u32> {
        self.near(p[0], p[1], ACROSS_M)
            .map(|n| (n, self.position(n)))
            .filter(|(_, q)| (q[2] - p[2]).abs() <= UP_DOWN_M)
            .map(|(n, q)| (n, (q[0] - p[0]).hypot(q[1] - p[1]) + (q[2] - p[2]).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(n, _)| n)
    }

    /// The links the hand fixes cut in this graph, both ways.
    #[cfg(test)]
    pub(super) fn hand_cuts(&self) -> HashSet<(u32, u32)> {
        let ends = |[p, q]: [Point; 2]| Some((self.exact_anchor(p)?, self.exact_anchor(q)?));
        hand(self.map)
            .iter()
            .filter_map(|f| f.cut.and_then(ends))
            .flat_map(|(a, b)| [(a, b), (b, a)])
            .collect()
    }

    /// Applies the fixes; one line per fix, for the log.
    pub fn apply_live_fixes(&mut self, fixes: &[Fix]) -> Vec<String> {
        self.apply_with_links(fixes, &mut Vec::new())
    }

    pub(crate) fn apply_with_links(&mut self, fixes: &[Fix], links: &mut Vec<Link>) -> Vec<String> {
        let mut said = Vec::new();
        let mut cut = HashSet::new();
        let mut add = Vec::new();
        let mut kinds = Vec::new();
        for (i, f) in fixes.iter().enumerate() {
            let (p, q, what) = match (&f.cut, &f.add, f.from, f.to) {
                (Some([p, q]), None, None, None) => (*p, *q, None),
                (None, Some(k), Some(p), Some(q))
                    if matches!(
                        k.as_str(),
                        "walk" | "ladder" | "drop" | "jump" | "caught" | "board" | "lift"
                    ) =>
                {
                    (p, q, Some(k.as_str()))
                }
                _ => {
                    said.push(format!("live fix {i}: not understood, left out"));
                    continue;
                }
            };
            let node = |p| {
                if f.exact {
                    self.exact_anchor(p)
                } else {
                    self.live_node(p)
                }
            };
            let (Some(a), Some(b)) = (node(p), node(q)) else {
                said.push(format!(
                    "live fix {i}: no node near {p:?} or {q:?}, left out"
                ));
                continue;
            };
            if matches!(what, Some("board" | "lift")) {
                let at = self.position(a);
                let Some(l) = links.iter().find(|l| {
                    l.from.map == self.map
                        && l.hand_lift()
                        && self.live_node(l.to.at) == Some(b)
                        && lift_offset(l.from.at, l.to.at, at).is_some()
                        && (at[2] - l.to.at[2]).abs() >= 1.
                }) else {
                    said.push(format!(
                        "live fix {i}: no hand lift to {q:?} from this height, left out"
                    ));
                    continue;
                };
                let ride = l.board_at(at);
                said.push(format!("live fix {i}: board {at:?} -> {:?}", ride.to.at));
                if !links.iter().any(|r| r.from == ride.from && r.to == ride.to) {
                    links.push(ride);
                }
                continue;
            }
            let both = match what {
                None => !f.one_way,
                Some(k) => matches!(k, "walk" | "ladder"),
            };
            let pairs = if both {
                vec![(a, b), (b, a)]
            } else {
                vec![(a, b)]
            };
            match what {
                None => {
                    let had = pairs
                        .iter()
                        .filter(|&&(u, v)| self.edges(u).contains(&v))
                        .count();
                    cut.extend(pairs);
                    said.push(format!(
                        "live fix {i}: cut {:?} - {:?} ({had} of the links were there)",
                        self.position(a),
                        self.position(b)
                    ));
                }
                Some(k) => {
                    for &(u, v) in &pairs {
                        cut.remove(&(u, v));
                        if !self.edges(u).contains(&v) {
                            add.push((u, v));
                        }
                        kinds.push((u, v, k));
                    }
                    said.push(format!(
                        "live fix {i}: {k} {:?} -> {:?}",
                        self.position(a),
                        self.position(b)
                    ));
                }
            }
        }
        if cut.is_empty() && add.is_empty() {
            return said;
        }
        self.update_edges(&cut, &add);
        // `update_edges` names every link it adds as a drop.
        for &(u, v) in &cut {
            self.falls.ledges.remove(&(u, v));
            self.falls.pending.remove(&(u, v));
            self.falls.climb.remove(&(u, v));
            self.falls.unproved.remove(&(u, v));
        }
        for (u, v, k) in kinds {
            self.falls.pending.remove(&(u, v));
            // Checked now: neither its words nor its price stay.
            if self.falls.unproved.remove(&(u, v)) {
                self.falls.unprice((u, v));
            }
            match k {
                "walk" => {
                    self.falls.ledges.remove(&(u, v));
                }
                "ladder" => {
                    self.falls.ledges.remove(&(u, v));
                    self.falls.climb.insert((u, v), NoteKind::Ladder);
                }
                "jump" => {
                    self.falls.ledges.insert((u, v), NoteKind::Jump);
                }
                "caught" => {
                    let (at, landing) = (self.position(u), self.position(v));
                    let way = crate::fall::FallWay {
                        from: u,
                        to: v,
                        depth_m: at[2] - landing[2],
                        at,
                        kind: "staged".into(),
                        via: "jump into the pit".into(),
                        landing: Some(landing),
                        block: "m43_01_00_00".into(),
                        cut: false,
                    };
                    self.falls.ways.insert((u, v), way);
                    self.falls.ledges.insert((u, v), NoteKind::Scripted);
                }
                _ => {
                    self.falls.ledges.insert((u, v), NoteKind::Drop);
                }
            }
            if self.falls.from.is_empty() {
                self.falls.from.resize(self.pos.len().div_ceil(64), 0);
            }
            self.falls.from[u as usize / 64] |= 1 << (u % 64);
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::GraphBuilder;

    #[test]
    fn boarding_adds_only_a_forward_connection_and_keeps_the_ride_name() {
        let mut b = GraphBuilder::default();
        let end = b.add_node([10., 10., 80.]);
        let side = b.add_node([15., 10., 40.]);
        let far = b.add_node([22., 10., 40.]);
        let above = b.add_node([11., 10., 85.]);
        let below = b.add_node([11., 10., 10.]);
        b.add_two_way(side, far);
        b.add_two_way(above, below);
        let mut g = b.finish(MapName::Overworld);
        let mut links: Vec<Link> = serde_json::from_str(
            r#"[{
            "kind":"lift","two_way":false,"name":"the waterwheel",
            "from":{"map":"overworld","at":[10,10,20]},
            "to":{"map":"overworld","at":[10,10,80]}
        }]"#,
        )
        .unwrap();
        g.lift_boardings(&mut links);
        assert_eq!(links.len(), 2);
        assert_eq!(links[1].from.at, g.position(side));
        for kind in ["board", "lift"] {
            let mut trial = links.clone();
            let fixes = parse(
                &format!(
                    r#"{{"overworld":[
                {{"add":"{kind}","from":[22,10,40],"to":[10,10,80]}},
                {{"add":"{kind}","from":[11,10,85],"to":[10,10,80]}}
            ]}}"#
                ),
                MapName::Overworld,
            )
            .unwrap();
            let log = g.apply_with_links(&fixes, &mut trial);
            assert!(log[1].contains("left out"));
            assert_eq!(trial.len(), 3);
            let ride = &trial[2];
            assert_eq!(ride.from.at, g.position(far));
            assert_eq!(ride.to, links[0].to);
            assert_eq!(ride.name, links[0].name);
            assert!(!ride.two_way);
            assert!(!g.edges(far).contains(&end));
            assert!(g.notes_on(&[far, end]).is_empty());
        }
    }

    #[test]
    fn a_cut_ladder_step_is_gone_and_an_added_walk_joins_both_ways() {
        let mut b = GraphBuilder::default();
        let low = b.add_node([1786.0, 4941.0, 406.25]);
        let high = b.add_node([1785.0, 4941.25, 420.75]);
        let crab = b.add_node([1782.75, 4943.75, 407.0]);
        b.add_two_way(low, high);
        let mut g = b.finish(MapName::Overworld);
        g.set_climbs(&[(low, high, NoteKind::Ladder), (high, low, NoteKind::Ladder)]);
        let text = r#"{"overworld": [
            {"cut": [[1786.2, 4941.1, 406.0], [1785.0, 4941.0, 420.5]]},
            {"add": "walk", "from": [1786.0, 4941.0, 406.25], "to": [1782.75, 4943.75, 407.0]},
            {"add": "flight", "from": [0, 0, 0], "to": [1, 1, 1]}
        ], "dlc": []}"#;
        let fixes = parse(text, MapName::Overworld).unwrap();
        let said = g.apply_live_fixes(&fixes);
        assert_eq!(said.len(), 3, "{said:?}");
        assert!(said[2].contains("not understood"));
        assert!(!g.edges(low).contains(&high) && !g.edges(high).contains(&low));
        assert!(g.notes_on(&[low, high]).is_empty());
        assert!(g.edges(low).contains(&crab) && g.edges(crab).contains(&low));
        assert!(g.notes_on(&[low, crab]).is_empty());
        assert!(parse(text, MapName::Dlc).unwrap().is_empty());
    }

    /// The world network has other points beside the ones a hand cut names.
    #[test]
    fn a_hand_cut_takes_only_the_very_link_it_names() {
        for (off, there) in [(0.0, false), (0.5, true)] {
            let mut b = GraphBuilder::default();
            let a = b.add_node([1854.5, 3754.5 + off, 349.0]);
            let z = b.add_node([1847.25, 3753.75 + off, 349.0]);
            b.add_two_way(a, z);
            let mut g = b.finish(MapName::Overworld);
            g.apply_live_fixes(&hand(MapName::Overworld));
            assert_eq!(g.edges(a).contains(&z), there, "{off}");
            assert_eq!(g.edges(z).contains(&a), there, "{off}");
        }
    }

    #[test]
    fn an_added_drop_is_one_way_and_named() {
        let mut b = GraphBuilder::default();
        let top = b.add_node([10.0, 10.0, 20.0]);
        let foot = b.add_node([12.0, 10.0, 12.0]);
        let mut g = b.finish(MapName::Overworld);
        let fixes = parse(
            r#"{"overworld": [{"add": "drop", "from": [10, 10, 20], "to": [12, 10, 12]}]}"#,
            MapName::Overworld,
        )
        .unwrap();
        g.apply_live_fixes(&fixes);
        assert!(g.edges(top).contains(&foot) && !g.edges(foot).contains(&top));
        assert_eq!(g.notes_on(&[top, foot])[0].kind, NoteKind::Drop);
    }
}
