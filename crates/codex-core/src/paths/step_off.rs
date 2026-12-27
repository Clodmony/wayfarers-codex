//! Ledges in a lift's shaft that are reached by stepping off while the
//! platform moves. The mod's own link of the lift joins its two stops; each
//! row here adds a ride, one way, from a stop to the ledge. It keeps the
//! lift's gate, so a lift that is away, locked or not active closes it too.
//!
//! The platform's floor, its speed and the gap come from the game's shapes
//! and the lift's own animation. A row stays only when the ride was walked
//! in the game, and only when a way leads on from the ledge: nobody there
//! can call the lift back.

use super::{Graph, Link, LinkEnd, LinkKind, MapName, Point};
use crate::ways::actions::StepOff;

struct Row {
    map: MapName,
    platform: u32,
    /// Ridden up from the lower stop, or down from the upper one.
    up: bool,
    /// The ground stepped onto.
    ledge: Point,
    /// The player runs off: the gap is wider than a step, or the ride was only
    /// walked at a run.
    run: bool,
    /// The platform's floor on the map: middle, and half its size.
    deck: [f32; 4],
    /// Nothing leads on from the ledge on foot, and the game lets the
    /// player travel from there only once this flag is on (the boss's).
    leaves: Option<u32>,
}

/// The rides that stood three walks out of three in the game, the landing
/// and the way on included.
#[rustfmt::skip]
const ROWS: &[Row] = &[
    // Grave Glovewort [2], down and up; off the ledge's far end it is 5 m down.
    ride(30061510, false, [2985.5, 5949.3, 209.65], [2981.25, 5949.62, 2.13, 2.]),
    ride(30061510, true, [2985.5, 5949.3, 209.65], [2981.25, 5949.62, 2.13, 2.]),
    // Grave Glovewort [5], the same.
    ride(30071515, false, [2574.7, 3028.9, 780.8], [2577.5, 3028.95, 1.88, 1.88]),
    ride(30071515, true, [2574.7, 3028.9, 780.8], [2577.5, 3028.95, 1.88, 1.88]),
    // Three Cracked Crystals in the Raya Lucaria Crystal Tunnel, up only.
    // The flag is the one its boss's fog wall goes by.
    Row { leaves: Some(32020800), ..ride(32021510, true, [2345.1, 4450.1, 231.15], [2340.12, 4454., 2.75, 2.88]) },
];

const fn ride(platform: u32, up: bool, ledge: Point, deck: [f32; 4]) -> Row {
    Row {
        map: MapName::Overworld,
        platform,
        up,
        ledge,
        run: true,
        deck,
        leaves: None,
    }
}

/// Whether a ride ends at this very point.
pub(super) fn is_ledge(map: MapName, p: Point) -> bool {
    ROWS.iter().any(|r| r.map == map && r.ledge == p)
}

impl Graph {
    /// Adds the rides to the ledges of this map beside the lifts' own links.
    pub(crate) fn step_offs(&self, links: &mut Vec<Link>) {
        add(ROWS, self.map, links);
    }
}

/// The ride of a lift the build has, from the stop below or above, to a ledge
/// the calculated network stands on. `floor` is the platform's: from x, to x,
/// from y, to y.
pub(super) fn ledge(
    map: MapName,
    platform: u32,
    up: bool,
    ledge: Point,
    floor: [f32; 4],
    links: &[Link],
) -> Option<Link> {
    let [x0, x1, y0, y1] = floor;
    let out = |v: f32, lo: f32, hi: f32| (lo - v).max(v - hi).max(0.);
    let gap = out(ledge[0], x0, x1).hypot(out(ledge[1], y0, y1));
    Row {
        map,
        platform,
        up,
        ledge,
        run: gap > STEP_M,
        deck: [
            (x0 + x1) / 2.,
            (y0 + y1) / 2.,
            (x1 - x0) / 2.,
            (y1 - y0) / 2.,
        ],
        leaves: None,
    }
    .link(links)
}

/// A wider gap than this is not stepped over (m).
const STEP_M: f32 = 0.6;

fn add(rows: &[Row], map: MapName, links: &mut Vec<Link>) {
    let added: Vec<Link> = (rows.iter())
        .filter(|r| r.map == map)
        .filter_map(|r| r.link(links))
        .collect();
    for l in added {
        if !links.iter().any(|r| r.from == l.from && r.to == l.to) {
            links.push(l);
        }
    }
}

impl Row {
    fn link(&self, links: &[Link]) -> Option<Link> {
        let l = links.iter().find(|l| {
            l.kind == LinkKind::Lift
                && (l.from.map, l.to.map) == (self.map, self.map)
                && (l.gate.as_ref().and_then(|g| g.lift.as_ref()))
                    .is_some_and(|s| s.platform == self.platform && s.step_off.is_none())
        })?;
        let (upper, lower) = if l.from.at[2] > l.to.at[2] {
            (l.from, l.to)
        } else {
            (l.to, l.from)
        };
        let from = if self.up { lower } else { upper };
        let mut gate = l.gate.clone()?;
        gate.at = from.at;
        let [x, y, w, h] = self.deck;
        gate.lift.as_mut()?.step_off = Some(StepOff {
            run: self.run,
            deck: [[x - w, y - h], [x + w, y + h]],
        });
        if let Some(flag) = self.leaves {
            gate.flags = vec![flag];
            gate.text = "There is no way back from this ledge until the boss here is beaten".into();
        }
        Some(Link {
            from,
            to: LinkEnd {
                map: self.map,
                at: self.ledge,
            },
            two_way: false,
            gate: Some(gate),
            ..l.clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ways::WorldState;
    use crate::ways::actions::{Step, Truth};

    const fn row(up: bool, ledge: Point) -> Row {
        Row {
            map: MapName::Overworld,
            platform: 32011520,
            up,
            ledge,
            run: true,
            deck: [3786.62, 7005.38, 3.75, 3.75],
            leaves: None,
        }
    }

    /// Two ledges in the shaft of the Limgrave Tunnels' second lift.
    const TUNNELS: &[Row] = &[
        row(false, [3780.25, 7003.25, -14.25]),
        row(true, [3780.25, 7003.25, -14.25]),
        row(false, [3786.5, 6999.25, -22.]),
        row(true, [3786.5, 6999.25, -22.]),
    ];

    fn tunnels() -> Vec<Link> {
        serde_json::from_str(
            r#"[{"kind":"lift","entity":32011521,"two_way":true,
            "from":{"map":"overworld","at":[3788.9,6999.8,6.2]},
            "to":{"map":"overworld","at":[3785.2,7010.0,-29.8]},
            "gate":{"kind":"lift","source":"","id":32011521,"flags":[],"at":[3788.9,6999.8,6.2],
                "lift":{"platform":32011520,"position":5,"moving":6,
                    "upper":[3788.9,6999.8,6.2],"lower":[3785.2,7010.0,-29.8]}}}]"#,
        )
        .unwrap()
    }

    #[test]
    fn a_ledge_is_ridden_to_one_way_under_the_lifts_own_gate() {
        let mut links = tunnels();
        add(TUNNELS, MapName::Overworld, &mut links);
        assert_eq!(links.len(), 1 + TUNNELS.len());
        add(TUNNELS, MapName::Overworld, &mut links);
        assert_eq!(links.len(), 1 + TUNNELS.len(), "read twice");
        let mut top = WorldState::observed();
        top.flags.insert(5);
        let mut moving = top.clone();
        moving.flags.insert(6);
        let away = WorldState::observed();
        for l in &links[1..] {
            let up = l.to.at[2] > l.from.at[2];
            let (here, gone) = if up { (&away, &top) } else { (&top, &away) };
            assert!(!l.two_way && !l.hand_lift());
            assert!(l.available(false, here) && !l.available(true, here));
            assert!(!l.available(false, gone) && !l.available(false, &moving));
            assert!(!l.available(false, &WorldState::default()));
            let a = l.action(false, here).unwrap();
            assert_eq!(a.predicate, Truth::Yes);
            let last = a.phases.last().unwrap();
            assert_eq!(last.step, Step::Exit);
            assert!(last.instruction.ends_with("off at the ledge"));
            let s = l.gate.as_ref().unwrap().lift.as_ref().unwrap().step_off;
            // The ledge lies beside the platform, never on it.
            assert!(!s.unwrap().carries(&l.to.at));
        }
    }

    /// The lifts of [`ROWS`]: platform, upper stop, lower stop.
    const LIFTS: &[(u32, Point, Point)] = &[
        (30061510, [2985.8, 5945., 229.6], [2978., 5953.5, 204.6]),
        (30071515, [2572.7, 3033., 825.8], [2581.2, 3024.6, 775.8]),
        (32021510, [2335.2, 4457.1, 243.2], [2344.1, 4451., 207.2]),
    ];

    #[test]
    fn every_proven_ride_leaves_its_own_platform_between_its_stops() {
        for r in ROWS {
            let &(platform, upper, lower) = LIFTS.iter().find(|l| l.0 == r.platform).unwrap();
            let mut l = tunnels().remove(0);
            (l.from.at, l.to.at) = (upper, lower);
            let g = l.gate.as_mut().unwrap();
            let lift = g.lift.as_mut().unwrap();
            (lift.platform, lift.upper, lift.lower) = (platform, Some(upper), Some(lower));
            let ride = r.link(&[l]).unwrap();
            assert_eq!(ride.from.at, if r.up { lower } else { upper });
            assert!((lower[2]..upper[2]).contains(&r.ledge[2]), "{platform}");
            let floor = crate::paths::decks::Deck::of(r.map, platform).unwrap();
            let [x, y, w, h] = r.deck;
            assert!(!floor.carries(&r.ledge), "{platform}");
            for (sx, sy) in [(-1., -1.), (1., 1.)] {
                let corner = [x + sx * w, y + sy * h, 0.];
                let inner = [x + sx * (w - 0.5), y + sy * (h - 0.5), 0.];
                assert!(floor.carries(&corner) && floor.carries(&inner));
            }
            let mut s = WorldState::observed();
            if !r.up {
                s.flags.insert(5);
            }
            // Only the crystals' ledge has no way on, so its boss comes first.
            assert_eq!(r.leaves.is_some(), platform == 32021510);
            assert_eq!(ride.available(false, &s), r.leaves.is_none());
            s.flags.extend(r.leaves);
            assert!(ride.available(false, &s) && !ride.available(true, &s));
            let a = ride.action(false, &s).unwrap();
            let last = &a.phases.last().unwrap().instruction;
            assert_eq!(last, "Run off at the ledge");
        }
    }

    #[test]
    fn without_the_lift_there_is_no_ride_to_its_ledge() {
        let mut links = tunnels();
        links[0]
            .gate
            .as_mut()
            .unwrap()
            .lift
            .as_mut()
            .unwrap()
            .platform = 1;
        add(TUNNELS, MapName::Overworld, &mut links);
        assert_eq!(links.len(), 1);
        let mut links = tunnels();
        add(TUNNELS, MapName::Dlc, &mut links);
        assert_eq!(links.len(), 1);
    }

    /// The boss's flag closes a ledge the player could not leave.
    #[test]
    fn a_ledge_without_a_way_on_waits_for_its_boss() {
        let mut r = row(false, [3780., 7004., -14.]);
        r.leaves = Some(9);
        let l = r.link(&tunnels()).unwrap();
        let mut s = WorldState::observed();
        s.flags.insert(5);
        assert!(!l.available(false, &s));
        assert!(l.stop(false, &s).unwrap().says.contains("no way back"));
        s.flags.insert(9);
        assert!(l.available(false, &s));
    }
}
