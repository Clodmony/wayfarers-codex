//! Parts of a dungeon that a lever puts into another place for good: a bridge
//! that tilts, a pipe or a platform that comes down. The calculated network
//! holds the steps on them in both places. Here each step gets the lever's
//! flag, so a way leads over the part only while it lies there, and says
//! which lever to pull when it does not.
//!
//! Counts only for the calculated network; the old one has its own list.

use super::{Graph, Point, point_to_segment};
use crate::store::MapName;
use crate::ways::{Gate, GateKind};
use std::sync::Arc;

struct Part {
    map: MapName,
    /// The lever that brings the part here. Also the id of the gate.
    id: u32,
    lever: Point,
    flag: u32,
    /// Here while the flag is on, or while it is off.
    on: bool,
    /// The middle of its walkway, straight pieces with half their width.
    runs: &'static [(Point, Point, f32)],
    says: &'static str,
    source: &'static str,
}

const FORGE_WORDS: &str = "Pull the lever at the bridge's upper end first.";
const FORGE_SOURCE: &str = "m42_03_00_00 events 42032631 and 42032632: the levers 42031631 and 42031632 tilt the bridge 42031630, flag 42030632 is on while its west end is up";

const PARTS: &[Part] = &[
    // The bridge of Taylew's Ruined Forge as it is found: its east end up.
    Part {
        map: MapName::Dlc,
        id: 42031631,
        lever: [5275.75, 4330.36, 345.75],
        flag: 42030632,
        on: false,
        runs: &[([5283.0, 4318.4, 296.8], [5363.5, 4347.9, 346.4], 1.7)],
        says: FORGE_WORDS,
        source: FORGE_SOURCE,
    },
    // The same bridge tilted, from its middle to the west end.
    Part {
        map: MapName::Dlc,
        id: 42031632,
        lever: [5376.54, 4356.93, 355.2],
        flag: 42030632,
        on: true,
        runs: &[
            ([5326.24, 4333.73, 321.05], [5291.8, 4321.8, 342.1], 1.2),
            ([5291.8, 4321.8, 342.1], [5289.0, 4322.5, 343.3], 0.3),
            // Where the jumps from the ledges in the middle land.
            ([5326.24, 4333.73, 321.05], [5327.52, 4334.09, 320.35], 0.3),
        ],
        says: FORGE_WORDS,
        source: FORGE_SOURCE,
    },
    // The great pipe of the Ruined Forge Lava Intake.
    Part {
        map: MapName::Dlc,
        id: 42001631,
        lever: [5102.54, 5800.97, 236.25],
        flag: 42000630,
        on: true,
        runs: &[
            ([5102.9, 5783.64, 224.5], [5159.47, 5727.07, 270.69], 1.),
            ([5101.84, 5781.17, 223.5], [5103.61, 5780.1, 225.], 0.3),
        ],
        says: "Pull the lever that lowers the pipe first.",
        source: "m42_00_00_00 event 42002630: the lever 42001631 lowers the pipe 42001630 and sets 42000630",
    },
    // The platform in m40_02 that comes down 6 m.
    Part {
        map: MapName::Dlc,
        id: 40021400,
        lever: [6193.02, 5226.86, -340.],
        flag: 40020460,
        on: true,
        runs: &[([6185., 5294., -340.], [6185.1, 5296.1, -340.], 0.5)],
        says: "Pull the lever that lowers the platform first.",
        source: "m40_02_00_00 events 40022460 and 40022461: the lever 40021400 lowers the platform 40021460 and sets 40020460",
    },
    // The bridge of the Volcano Manor.
    Part {
        map: MapName::Overworld,
        id: 16001501,
        lever: [2188.05, 2995.91, 982.05],
        flag: 16000500,
        on: true,
        runs: &[([2167.9, 2956.4, 982.3], [2179.6, 2975.1, 982.4], 1.)],
        says: "Pull the lever that raises the bridge first.",
        source: "m16_00_00_00 event 16002500: the lever 16001501 raises the bridge 16001500 and sets 16000500",
    },
    // The bookcase of Midra's Library: opened, its top closes the gap in the
    // upper walkway.
    Part {
        map: MapName::Dlc,
        id: 28001501,
        lever: [5410.95, 6173.9, -548.0],
        flag: 28008500,
        on: true,
        runs: &[
            ([5393.25, 6146.25, -551.3], [5390.25, 6146.75, -551.3], 0.5),
            ([5390.25, 6146.75, -551.3], [5389.75, 6148.5, -551.3], 0.5),
        ],
        says: "Pull the lever that moves the bookcase first.",
        source: "m28_00_00_00: common_func 90005540 (flag 28008500, bookcase 28001500, lever 28001501); clip 12 of AEG464_000 slides it 8.1 m",
    },
];

impl Part {
    fn holds(&self, p: &Point) -> bool {
        (self.runs.iter()).any(|(a, b, r)| point_to_segment(p, a, b) < *r)
    }

    fn gate(&self) -> Gate {
        let kind = match self.on {
            true => GateKind::StateOn,
            false => GateKind::StateOff,
        };
        Gate {
            flags: vec![self.flag],
            lever: Some(self.lever),
            text: self.says.into(),
            hand: true,
            ..Gate::transition(kind, self.id, self.lever, self.source.into())
        }
    }
}

impl Graph {
    /// Binds every step on a part of [`PARTS`], onto it and off it to the
    /// lever's flag. Runs once the calculated network is in.
    pub(super) fn add_levers(&mut self) {
        let mut table = (*self.gates).clone();
        for part in PARTS.iter().filter(|p| p.map == self.map) {
            let on: Vec<bool> = (0..self.node_count() as u32)
                .map(|n| self.exact_node(n) && part.holds(&self.position(n)))
                .collect();
            let k = table.gates.len() as u16;
            let before = table.edges.len();
            table.edges.extend(
                (0..on.len() as u32)
                    .flat_map(|a| self.edges(a).map(move |b| (a, b, k)))
                    .filter(|&(a, b, _)| on[a as usize] || on[b as usize]),
            );
            if table.edges.len() > before {
                table.gates.push(part.gate());
            }
        }
        table.edges.sort_unstable();
        table.edges.dedup();
        self.gates = Arc::new(table);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ways::WorldState;

    fn part(id: u32) -> &'static Part {
        PARTS.iter().find(|p| p.id == id).unwrap()
    }

    fn with(flags: &[u32]) -> WorldState {
        let mut s = WorldState::observed();
        s.flags.extend(flags);
        s
    }

    #[test]
    fn a_part_is_there_only_as_its_lever_left_it() {
        for p in PARTS {
            let g = p.gate();
            assert_eq!(g.open_in(&with(&[])), !p.on, "{}", p.id);
            assert_eq!(g.open_in(&with(&[p.flag])), p.on, "{}", p.id);
            assert_eq!(g.says(), p.says);
            assert!(p.says.len() <= 47, "{}", p.says);
        }
    }

    #[test]
    fn the_two_places_of_the_bridge_share_no_step() {
        let (found, tilted) = (part(42031631), part(42031632));
        let ends = |p: &Part| p.runs.iter().flat_map(|r| [r.0, r.1]).collect::<Vec<_>>();
        assert!(
            ends(tilted)
                .iter()
                .all(|p| tilted.holds(p) && !found.holds(p))
        );
        assert!(
            ends(found)
                .iter()
                .all(|p| found.holds(p) && !tilted.holds(p))
        );
        // The ledge beside the middle belongs to neither.
        let ledge = [5320.25, 4339.0, 319.9];
        assert!(!found.holds(&ledge) && !tilted.holds(&ledge));
    }
}
