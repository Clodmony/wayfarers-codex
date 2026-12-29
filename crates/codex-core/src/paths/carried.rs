//! Doors on the calculated network. It was judged with every door open, and a
//! door the judge had taken out has no name on the steps through it. Here
//! each gate that lost links of the old network gets the steps that take
//! their place: through its doorway where one is measured, else across the
//! line the old links crossed, and for ground (a flooded district, an arena)
//! the steps that lie where the old links lay.

use super::doors::{Doorway, Way, doorways, free, lids};
use super::{Graph, Point, dist2, point_to_segment};
use crate::ways::GateKind;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// A link of the old network that went away: its gate and its ends.
pub(super) type Gone = (u16, Point, Point);

/// From so many links on a gate is ground and no doorway.
const GROUND: usize = 40;
/// How near a step lies to the old links of such ground.
const GROUND_M: f32 = 1.0;
/// How far from a doorway a step through it can start.
const REACH_M: f32 = 25.0;
/// Steeper than its length and higher than this, an old link was a ride.
const STEP_M: f32 = 1.5;
/// The width of a doorway known from its links alone, half of it.
const HALF_M: [f32; 2] = [1.6, 4.0];
/// It is this much wider than its links on each side.
const WIDER_M: f32 = 0.8;
/// The door's own place counts for the line when it is so near to it.
const NEAR_M: f32 = 1.5;
/// A door further from its old links than this is not where they led through.
const OWN_M: f32 = 6.0;

/// Gates of the old network without a step on the calculated one, each with
/// the reason: by id, those without one by the start of their source. Every
/// other one has to have a step.
#[cfg(test)]
pub(super) const NO_STEP: &[(u32, &str, &str)] = &[
    (1035451611, "", SEAL),
    (1036471601, "", SEAL),
    (
        30191695,
        "",
        "a fog that never stands for a single player; the gate is free",
    ),
    (
        1052531800,
        "",
        "no step leads through this fog of the Fire Giant's; the way in is the other one, 1052531801",
    ),
    (0, "hand join 62 warp", CHEST),
    (0, "hand join 63 warp", CHEST),
    (0, "hand join 64 warp", CHEST),
    (0, "hand join 65 warp", CHEST),
    (0, "hand join 66 warp", CHEST),
    (0, "hand join 67 warp", CHEST),
];
#[cfg(test)]
const SEAL: &str = "the barrier never opens: its button carries a key holder across, and that ride asks for the key";
#[cfg(test)]
const CHEST: &str = "a trap chest, a ride of its own (30131200 to 30131209, 30131220, 30131221)";

/// The doorway the links lead through, as far as they tell.
fn doorway(gate: u32, at: &Point, links: &[(Point, Point)]) -> Option<Doorway> {
    let mut n = [0.0_f32; 2];
    for (p, q) in links {
        let d = [q[0] - p[0], q[1] - p[1]];
        let len = d[0].hypot(d[1]);
        if len > 0.01 {
            let same = if d[0] * n[0] + d[1] * n[1] < 0.0 {
                -1.0
            } else {
                1.0
            };
            n = [0, 1].map(|i| n[i] + same * d[i] / len);
        }
    }
    let len = n[0].hypot(n[1]);
    if len < 0.01 {
        return None;
    }
    let n = n.map(|v| v / len);
    let many = links.len() as f32;
    let mid = |i: usize| links.iter().map(|(p, q)| (p[i] + q[i]) / 2.0).sum::<f32>() / many;
    let mut c = [mid(0), mid(1), mid(2)];
    let off = (at[0] - c[0]) * n[0] + (at[1] - c[1]) * n[1];
    if off.abs() < NEAR_M {
        c = [c[0] + off * n[0], c[1] + off * n[1], c[2]];
    }
    let side = |(p, q): &(Point, Point)| {
        let m = [(p[0] + q[0]) / 2.0 - c[0], (p[1] + q[1]) / 2.0 - c[1]];
        (m[1] * n[0] - m[0] * n[1]).abs()
    };
    let half = links.iter().map(side).fold(0.0, f32::max) + WIDER_M;
    Some(Doorway {
        gate,
        at: c,
        // The way through runs along (sin, -cos).
        yaw: n[0].atan2(-n[1]).to_degrees(),
        half: half.clamp(HALF_M[0], HALF_M[1]),
        way: Way::Also,
    })
}

impl Graph {
    /// Runs once the calculated network is in. Returns how many of its steps
    /// were bound.
    pub(super) fn carry_doors(&mut self, gone: &[Gone]) -> usize {
        let mut by_gate: HashMap<u16, Vec<(Point, Point)>> = HashMap::new();
        for &(k, p, q) in gone {
            // A ride a lever calls is no way through a door.
            if (p[2] - q[2]).abs() <= dist2(&p, &q).max(STEP_M) {
                by_gate.entry(k).or_default().push((p, q));
            }
        }
        let mut table = (*self.gates).clone();
        // Gates the table names itself.
        let named: HashSet<u16> = (table.edges.iter())
            .filter(|e| self.exact_node(e.0) || self.exact_node(e.1))
            .map(|e| e.2)
            .collect();
        let named_ids: HashSet<u32> = (named.iter())
            .map(|&k| table.gates[k as usize].id)
            .filter(|&id| id != 0)
            .collect();
        let steps = |at: &Point, reach: f32| -> Vec<(u32, u32, Point, Point)> {
            let mut nodes: Vec<u32> = self.index.near(at[0], at[1], reach).collect();
            nodes.sort_unstable();
            nodes.dedup();
            (nodes.into_iter())
                .flat_map(|a| self.edges(a).map(move |b| (a, b)))
                .filter(|&(a, b)| self.exact_node(a) || self.exact_node(b))
                .map(|(a, b)| (a, b, self.position(a), self.position(b)))
                .collect()
        };
        // A doorway the old network had no way through may have one now, and
        // steps beside the old ones.
        for (k, g) in table.gates.iter().enumerate() {
            let known = |d: &Doorway| d.gate == g.id && d.way != Way::Never;
            if g.id != 0 && !free(g.id) && doorways(self.map).iter().any(known) {
                by_gate.entry(k as u16).or_default();
            }
        }
        let before = table.edges.len();
        let mut keys: Vec<_> = by_gate.keys().copied().collect();
        keys.sort_unstable();
        for k in keys {
            let (gate, links) = (&table.gates[k as usize], &by_gate[&k]);
            let id = gate.id;
            let known: Vec<&Doorway> = (doorways(self.map).iter())
                .filter(|d| id != 0 && d.gate == id && d.way != Way::Never)
                .collect();
            use GateKind::*;
            // A scripted fog stands in a doorway only where one is measured.
            let fog = gate.kind == Scripted && !known.is_empty();
            if !fog
                && matches!(
                    gate.kind,
                    Lift | Ladder | Scripted | Descent | StateOn | StateOff
                )
            {
                continue;
            }
            let flat: Vec<_> = lids(self.map).iter().filter(|l| l.gate == id).collect();
            let mut through: Vec<(u32, u32)> = Vec::new();
            for l in flat {
                let on = steps(&l.at, REACH_M).into_iter();
                through.extend(on.filter(|s| l.binds(&s.2, &s.3)).map(|s| (s.0, s.1)));
            }
            // Its own links count beside the measured doorway, and beside the
            // name a table gives: that holds for the steps on which the judge
            // met the door itself. Not for a hidden wall with a measured
            // doorway: the old link's height would shut a floor over it. Nor
            // for a door that is shut for a while only: the old links lie on
            // the stairs before it, and those are walked while it is shut.
            let whole = (gate.kind == Wall || !gate.during.is_empty()) && !known.is_empty();
            // Between two measured doorways lies no third: the line is that of
            // the links which go through neither.
            let rest: Vec<_> = (links.iter().copied())
                .filter(|(p, q)| known.len() < 2 || !known.iter().any(|d| d.binds(p, q)))
                .collect();
            let mut lines = if !whole && (1..GROUND).contains(&rest.len()) && through.is_empty() {
                doorway(id, &gate.at, &rest)
            } else {
                None
            };
            // Where the judge met the door itself, the line goes through the
            // door's own place: the old links can lie metres before it, and a
            // line there shuts the ground in front of the door.
            let met = gate.kind != Wall && (named.contains(&k) || named_ids.contains(&id));
            if let (Some(d), Some(n), true) = (&mut lines, gate.front, met)
                && dist2(&d.at, &gate.at) < OWN_M
            {
                (d.at, d.yaw) = (gate.at, n[0].atan2(-n[1]).to_degrees());
            }
            for d in known.into_iter().chain(&lines) {
                let on = steps(&d.at, REACH_M).into_iter();
                through.extend(on.filter(|s| d.binds(&s.2, &s.3)).map(|s| (s.0, s.1)));
            }
            if links.len() >= GROUND && !named.contains(&k) && !named_ids.contains(&id) {
                through.extend(self.on_ground(links));
            }
            table
                .edges
                .extend(through.into_iter().map(|(a, b)| (a, b, k)));
        }
        table.edges.sort_unstable();
        table.edges.dedup();
        let bound = table.edges.len() - before;
        self.gates = Arc::new(table);
        bound
    }

    /// Takes the new steps out that lead through a doorway which is none (a
    /// painting, a door nothing opens), and joins both sides of a doorway the
    /// new steps lead through one way only.
    pub(super) fn mend_doorways(&mut self) {
        let mut gates = (*self.gates).clone();
        let (mut out, mut walks) = (HashSet::new(), Vec::new());
        for d in doorways(self.map) {
            let mut nodes: Vec<u32> = (self.index.near(d.at[0], d.at[1], REACH_M))
                .filter(|&n| self.edges(n).next().is_some())
                .collect();
            nodes.sort_unstable();
            nodes.dedup();
            let through: Vec<(u32, u32)> = (nodes.iter())
                .flat_map(|&a| self.edges(a).map(move |b| (a, b)))
                .filter(|&(a, b)| d.binds(&self.position(a), &self.position(b)))
                .collect();
            if d.way == Way::Never {
                out.extend(through);
                continue;
            }
            let of = |g: &crate::ways::Gate| g.id == d.gate && g.id != 0;
            let Some(k) = gates.gates.iter().position(of) else {
                continue;
            };
            let from = |side: bool| (through.iter()).any(|e| d.before(&self.position(e.0)) == side);
            if d.way != Way::Join || from(true) == from(false) {
                continue;
            }
            // Only a point the ground goes on from and comes back to.
            let side = |n: u32| d.before(&self.position(n));
            let on = |n: u32| {
                self.edges(n)
                    .any(|m| side(m) == side(n) && self.edges(m).contains(&n))
            };
            let nodes = nodes.into_iter().filter(|&n| on(n));
            let nodes: Vec<_> = nodes.map(|n| (n, self.position(n))).collect();
            if let Some([(a, _), (b, _)]) = d.sides(&nodes) {
                // A walk goes both ways and takes the place of the one step.
                out.extend([(a, b), (b, a)]);
                walks.push((a, b));
                gates.edges.extend([(a, b, k as u16), (b, a, k as u16)]);
            }
        }
        if !out.is_empty() {
            self.update_routes(&out, &[], &walks);
            gates.edges.sort_unstable();
            gates.edges.dedup();
            self.gates = Arc::new(gates);
        }
    }

    /// The new steps whose middle lies on one of the old links.
    fn on_ground(&self, links: &[(Point, Point)]) -> Vec<(u32, u32)> {
        let cell = |x: f32, y: f32| ((x / 4.0).floor() as i32, (y / 4.0).floor() as i32);
        let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, (p, q)) in links.iter().enumerate() {
            let parts = (dist2(p, q) / 2.0).ceil().max(1.0) as usize;
            for s in 0..=parts {
                let t = s as f32 / parts as f32;
                let (x, y) = cell(p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t);
                for c in [-1, 0, 1]
                    .iter()
                    .flat_map(|i| [-1, 0, 1].map(|j| (x + i, y + j)))
                {
                    let at = cells.entry(c).or_default();
                    if at.last() != Some(&i) {
                        at.push(i);
                    }
                }
            }
        }
        (0..self.node_count() as u32)
            .filter(|&a| self.exact_node(a))
            .flat_map(|a| self.edges(a).map(move |b| (a, b)))
            .filter(|&(a, b)| {
                let (p, q) = (self.position(a), self.position(b));
                let m = [0, 1, 2].map(|i| (p[i] + q[i]) / 2.0);
                cells.get(&cell(m[0], m[1])).is_some_and(|c| {
                    (c.iter()).any(|&i| point_to_segment(&m, &links[i].0, &links[i].1) < GROUND_M)
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_tell_the_doorway_they_lead_through() {
        // Two links north and one back, through a door 0.4 m beside them.
        let links = [
            ([10., 4., 0.], [10., 6., 0.]),
            ([11., 4., 0.], [11., 6., 0.]),
            ([10., 6., 0.], [10., 4., 0.]),
        ];
        let d = doorway(7, &[10.5, 5.4, 0.], &links).unwrap();
        assert!((d.at[1] - 5.4).abs() < 0.01 && d.half >= HALF_M[0]);
        assert!(d.binds(&[10.2, 2., 0.], &[10.8, 9., 0.]));
        assert!(d.binds(&[10.8, 9., 0.], &[10.2, 2., 0.]));
        // Beside it, before it, and on another floor.
        assert!(!d.binds(&[14., 2., 0.], &[14., 9., 0.]));
        assert!(!d.binds(&[10., 2., 0.], &[11., 5., 0.]));
        assert!(!d.binds(&[10., 2., -9.], &[10., 9., -9.]));
    }

    /// Places the game has in two states (a flag turns a hall over, floods a
    /// district, lowers a bridge): each switch holds ground or steps, so no
    /// way leads over the ground of the other state.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn every_switch_of_a_place_with_two_states_holds_something() {
        use crate::store::MapName;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        // The capital (royal, ashen), the Study Hall (upright, turned),
        // Mirage Rise and the bridge of Volcano Manor; five floors of m12_01;
        // the Church District, the tower to Enir-Ilim and three levers.
        let switches: [(MapName, &[u32]); 3] = [
            (
                MapName::Overworld,
                &[11000000, 11050000, 34116150, 34116160, 1039536400, 16001501],
            ),
            (
                MapName::Underground,
                &[12011590, 12011591, 12011593, 12011594, 12011595],
            ),
            (
                MapName::Dlc,
                &[21000500, 20006650, 42031631, 42001631, 40021400],
            ),
        ];
        for (map, ids) in switches {
            let g = graphs.raw(map, &|_| {}).unwrap();
            assert!(g.exact_points() > 0, "{map:?} without its table");
            let t = g.gates();
            for id in ids {
                let is = |k: u16| t.gates[k as usize].id == *id;
                assert!(
                    t.edges.iter().any(|e| is(e.2)) || t.nodes.iter().any(|n| is(n.2)),
                    "{map:?}: nothing hangs on the switch {id}"
                );
            }
        }
    }

    /// Each gate, seal, key door, lever and boss door of the old network has
    /// its step on the calculated one, or stands in the list with a reason.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn no_gate_is_lost_on_the_calculated_network() {
        use crate::store::MapName;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let mut missing = Vec::new();
        let mut named = HashSet::new();
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            let g = graphs.raw(map, &|_| {}).unwrap();
            assert!(g.exact_points() > 0, "{map:?} without its table");
            // Ladders are legs of the table itself, lifts are rides.
            let own = |k| matches!(k, GateKind::Ladder | GateKind::Lift);
            for gate in g.lost_gates().filter(|g| !own(g.kind)) {
                let names = |n: &&(u32, &str, &str)| {
                    n.0 == gate.id && (gate.id != 0 || gate.source.starts_with(n.1))
                };
                match NO_STEP.iter().find(names) {
                    Some(n) => {
                        named.insert((n.0, n.1));
                    }
                    None => missing.push((map, gate.id, gate.kind, gate.at)),
                }
            }
        }
        assert!(missing.is_empty(), "gates without a step: {missing:?}");
        // A gate that has its step again leaves the list.
        assert_eq!(named.len(), NO_STEP.len(), "{named:?}");
    }

    #[test]
    fn a_door_without_a_direction_binds_nothing() {
        let up = [([1., 1., 0.], [1., 1., 3.])];
        assert!(doorway(7, &[1., 1., 0.], &up).is_none());
    }
}
