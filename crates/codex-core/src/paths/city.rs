//! A city that exists in two states: Leyndell, royal until the Erdtree
//! burns, ashen after. The calculated network holds the ground of one state
//! only. Its points on that ground are there while the city is in that state;
//! the ground of the other state stays as the old network has it, and is tied
//! to the calculated one where it leaves the city. A table can hold the other
//! state as well, as a group of points that names its gate: then nothing of
//! the old ground is needed.
//!
//! Ground that no state claims (the land outside the walls, the sewers) is
//! there in both, and there the calculated network counts in both.

use super::{Graph, Point, dist2};
use crate::ways::{Gate, GateKind, GateTable};
use std::collections::{HashMap, HashSet};

/// So near to ground of the old network a point counts as standing on it:
/// metres across, a metre of height counts as three.
const STANDS_M: f32 = 8.;
/// The old network's points without a state of their own that have floor of
/// the burnt city under them, measured in the game's shapes: a check over
/// their places, then their numbers as steps, 7 bits a byte. The others were
/// made on the royal floor, which the ash covers, and go with it.
const ASHEN_GROUND: &[u8] = include_bytes!("ashen_ground.bin");
/// How far a step out of the other city may be moved to end on a point of
/// the calculated network.
const TIE_M: f32 = 3.;
/// How far round the city its ways out are looked for.
const ROUND_M: f32 = 32.;
/// Edge of a cell for the search of what is near (metres).
const CELL_M: f32 = 4.;

/// How a table names the points of a state: this mark, then the number of the
/// gate they stand behind.
const STATE_MARK: char = '@';

/// Whether these points belong to a state, and to which gate's.
fn state_of(name: &str) -> Option<u32> {
    name.strip_prefix(STATE_MARK)?.parse().ok()
}

/// Points by cell, for the nearest one.
#[derive(Debug, Default)]
pub(super) struct Cells(HashMap<(i32, i32), Vec<(u32, Point)>>);

impl Cells {
    pub(super) fn of(points: impl Iterator<Item = (u32, Point)>) -> Cells {
        let mut cells: HashMap<_, Vec<_>> = HashMap::new();
        for (n, p) in points {
            cells.entry(Self::cell(&p)).or_default().push((n, p));
        }
        Cells(cells)
    }

    pub(super) fn cell(p: &Point) -> (i32, i32) {
        (
            (p[0] / CELL_M).floor() as i32,
            (p[1] / CELL_M).floor() as i32,
        )
    }

    /// The cells within `reach` metres of these points.
    pub(super) fn round(points: impl Iterator<Item = Point>, reach: f32) -> HashSet<(i32, i32)> {
        let r = (reach / CELL_M).ceil() as i32;
        points
            .map(|p| Self::cell(&p))
            .flat_map(|(x, y)| {
                (x - r..=x + r).flat_map(move |i| (y - r..=y + r).map(move |j| (i, j)))
            })
            .collect()
    }

    /// The nearest point within `reach` metres.
    pub(super) fn nearest(&self, p: &Point, reach: f32) -> Option<u32> {
        let (x, y) = Self::cell(p);
        let r = (reach / CELL_M).ceil() as i32;
        (x - r..=x + r)
            .flat_map(|i| (y - r..=y + r).map(move |j| (i, j)))
            .filter_map(|c| self.0.get(&c))
            .flatten()
            .map(|(n, q)| (dist2(p, q) + 3. * (p[2] - q[2]).abs(), *n))
            .filter(|&(d, _)| d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, n)| n)
    }
}

/// How the calculated network and the city's other state live together.
#[derive(Debug, Default)]
pub(super) struct City {
    /// Old points of the state the table does not hold: they stay.
    pub(super) kept: HashSet<u32>,
    /// Points of the table, by their place in it, that stand on the ground of
    /// the state it holds, and that state's gate.
    pub(super) held: Vec<(u32, u16)>,
    /// Old points without a state among `kept`, with the gate that says
    /// when they are there.
    beside: Vec<(u32, u16)>,
    /// The old ground of either state, and the gate of the state the table
    /// holds.
    ground: Option<(Cells, u16)>,
    /// Steps between the kept ground and the calculated network: the old
    /// step, and the table's point that takes the place of its end outside.
    pub(super) ties: Vec<((u32, u32), u32)>,
}

impl Graph {
    /// Works out the city's two states before the old points go. `gone`:
    /// the old points in the table's squares; `points`: the table's own, in
    /// `groups` of a name and a count.
    pub(super) fn city<'a>(
        &self,
        gone: &[bool],
        points: &[Point],
        groups: impl Iterator<Item = (&'a str, u32)>,
    ) -> City {
        let mut city = City::default();
        let gates = &self.gates;
        let ranges = |kind: GateKind| {
            (gates.nodes.iter())
                .filter(move |r| gates.gates[r.2 as usize].kind == kind)
                .flat_map(|&(a, b, k)| (a..b).map(move |n| (n, k)))
                .filter(|&(n, _)| gone[n as usize])
        };
        // The table holds the state that is there while the flag is off.
        let held: HashMap<u32, u16> = ranges(GateKind::StateOff).collect();
        let other: HashMap<u32, u16> = ranges(GateKind::StateOn).collect();
        if other.is_empty() {
            return city;
        }
        // The points the table holds for the other state, by their gate.
        let mut own = HashSet::new();
        let mut from = 0;
        for (name, count) in groups {
            let range = from..from + count;
            from = range.end;
            let gate = state_of(name).and_then(|id| gates.gates.iter().position(|g| g.id == id));
            if let Some(k) = gate {
                own.extend(range.clone());
                city.held.extend(range.map(|i| (i, k as u16)));
            }
        }
        let at = |n: u32| (n, self.pos[n as usize]);
        // Only the graph file says which ground belongs to a state. The
        // points added since say nothing.
        let file = self.exact.file_points(self.pos.len());
        let span = Cells::span(
            other
                .keys()
                .chain(held.keys())
                .map(|&n| self.pos[n as usize]),
        );
        let here = |p: &Point| (0..2).all(|i| (span[0][i]..=span[1][i]).contains(&p[i]));
        let ground = Cells::of((0..file).map(at).filter(|(_, p)| here(p)));

        if own.is_empty() {
            city.kept = other.keys().copied().collect();
        }
        let free = |n: u32| !held.contains_key(&n) && !other.contains_key(&n);
        if let Some(&burnt) = other.values().next().filter(|_| own.is_empty()) {
            let listed = ground_of(ASHEN_GROUND, &self.pos).unwrap_or_default();
            for n in listed.into_iter().filter(|&n| gone[n as usize] && free(n)) {
                city.kept.insert(n);
                city.beside.push((n, burnt));
            }
        }

        // The table's points: whose ground they stand on.
        let any = held.values().next().copied();
        city.ground = any.map(|k| {
            (
                Cells::of(held.keys().chain(other.keys()).map(|&n| at(n))),
                k,
            )
        });
        let stands = |p: &Point| {
            let n = ground.nearest(p, STANDS_M)?;
            // Where the two cities lie on each other the nearest ground can
            // be the other's: the table still means its own.
            held.get(&n).copied().or(other.get(&n).and(any))
        };
        let mut shared = Vec::new();
        let shows = |i: &u32| !own.contains(i);
        for (i, p) in (0u32..).zip(points).filter(|(i, p)| shows(i) && here(p)) {
            match stands(p) {
                Some(k) => city.held.push((i, k)),
                None => shared.push((i, *p)),
            }
        }

        // The way out of the other city: its steps to ground both share.
        let shared = Cells::of(shared.into_iter());
        let mut kept: Vec<u32> = city.kept.iter().copied().collect();
        kept.sort_unstable();
        let mut ends: HashMap<u32, Option<u32>> = HashMap::new();
        let mut tie = |out: u32| {
            *ends.entry(out).or_insert_with(|| {
                let p = &self.pos[out as usize];
                let common = gone[out as usize]
                    && !held.contains_key(&out)
                    && ground.nearest(p, STANDS_M).is_some_and(free);
                shared.nearest(p, TIE_M).filter(|_| common)
            })
        };
        let inward = self.steps_onto(&city.kept);
        for &a in &kept {
            for b in self.edges(a).filter(|b| !city.kept.contains(b)) {
                city.ties.extend(tie(b).map(|t| ((a, b), t)));
            }
        }
        for (a, b) in inward {
            city.ties.extend(tie(a).map(|t| ((a, b), t)));
        }
        city
    }

    /// The steps from other ground onto `kept`.
    fn steps_onto(&self, kept: &HashSet<u32>) -> Vec<(u32, u32)> {
        (0..self.pos.len() as u32)
            .filter(|a| !kept.contains(a))
            .flat_map(|a| self.edges(a).map(move |b| (a, b)))
            .filter(|(_, b)| kept.contains(b))
            .collect()
    }
}

/// The points such a list names. `None` where it was made for another
/// network.
fn ground_of(list: &[u8], pos: &[Point]) -> Option<Vec<u32>> {
    let (sum, steps) = list.split_first_chunk::<4>()?;
    let (mut out, mut at, mut step, mut shift) = (Vec::new(), 0u32, 0u32, 0);
    let mut check = 0x811c_9dc5_u32;
    for &b in steps {
        step |= u32::from(b & 127).checked_shl(shift)?;
        shift += 7;
        if b < 128 {
            at = at.checked_add(step)?;
            for v in pos.get(at as usize)? {
                for b in ((v * 100.).round() as i32).to_le_bytes() {
                    check = (check ^ u32::from(b)).wrapping_mul(0x0100_0193);
                }
            }
            out.push(at);
            (step, shift) = (0, 0);
        }
    }
    (check == u32::from_le_bytes(*sum)).then_some(out)
}

impl City {
    /// Which old point stays though its square is replaced.
    pub(super) fn keeps(&self, n: usize) -> bool {
        self.kept.contains(&(n as u32))
    }

    /// Old points that stay for a step walked in the game. One without a
    /// state, in the city, stands on the floor of the state the table holds:
    /// had it floor of the other, it would be among `kept`.
    pub(super) fn claim(&mut self, nodes: impl Iterator<Item = (u32, Point)>) {
        let Some((ground, gate)) = &self.ground else {
            return;
        };
        let inside = nodes.filter(|(n, p)| {
            !self.kept.contains(n) && ground.nearest(p, STANDS_M).is_some_and(|by| by != *n)
        });
        self.beside.extend(inside.map(|(n, _)| (n, *gate)));
    }

    /// Binds the points of both states to their gates. `at`: the number in
    /// the graph of each of the table's points.
    pub(super) fn bind(&self, at: &[u32], gates: &mut GateTable) {
        let new = self.held.iter().map(|&(i, k)| (at[i as usize], k));
        let mut all: Vec<(u32, u16)> = new.chain(self.beside.iter().copied()).collect();
        all.sort_unstable();
        for (n, k) in all {
            match gates.nodes.last_mut() {
                Some(r) if r.1 == n && r.2 == k => r.1 = n + 1,
                _ => gates.nodes.push((n, n + 1, k)),
            }
        }
        gates.nodes.sort_unstable();
    }
}

impl Cells {
    /// The box round these points, [`ROUND_M`] wider.
    fn span(points: impl Iterator<Item = Point>) -> [Point; 2] {
        let mut b = [[f32::MAX; 3], [f32::MIN; 3]];
        for p in points {
            for i in 0..3 {
                b[0][i] = b[0][i].min(p[i] - ROUND_M);
                b[1][i] = b[1][i].max(p[i] + ROUND_M);
            }
        }
        b
    }
}

/// The points of the city's other state, first and one past the last, as seen
/// from gate `k`; none for a gate outside such a city. The two states are maps
/// of their own that are never there together: a door or a fog of the one
/// holds no step of the other. A gate's id begins with its map's number, and
/// so does the id of the state's own gate.
pub(super) fn other_state(gates: &GateTable, k: usize) -> Vec<(u32, u32)> {
    const MAP: u32 = 10_000;
    let gate = &gates.gates[k];
    let map = |g: &&Gate| g.kind.is_state() && g.id / MAP == gate.id / MAP;
    let own = gates.gates.iter().find(map);
    let Some(own) = own.filter(|_| !gate.kind.is_state()) else {
        return Vec::new();
    };
    let other = |s: u16| {
        let s = &gates.gates[s as usize];
        s.flags == own.flags && s.kind != own.kind
    };
    let ranges = gates.nodes.iter().filter(|r| other(r.2));
    ranges.map(|&(a, b, _)| (a, b)).collect()
}

/// Whether `n` is in one of these ranges of points.
pub(super) fn among(ranges: &[(u32, u32)], n: u32) -> bool {
    ranges.iter().any(|&(a, b)| (a..b).contains(&n))
}

/// Takes the steps from the gates of the city's other state.
pub(super) fn apart(gates: &mut GateTable) {
    let others: Vec<_> = (0..gates.gates.len())
        .map(|k| other_state(gates, k))
        .collect();
    gates.edges.retain(|&(a, b, k)| {
        let other = &others[k as usize];
        !among(other, a) && !among(other, b)
    });
}

#[cfg(test)]
mod tests {
    use super::super::exact::tests::{two_state_table, walk_legs, with_state_group};
    use super::super::{GraphBuilder, NoteKind};
    use super::*;
    use crate::store::MapName;
    use crate::ways::WorldState;

    const BURNT: u32 = 300;

    /// Along x at y 10, in square 1/0 of the table: the royal street (0 to 3)
    /// at height 5, the ash over it (4 to 7) at height 9 with a fall down its
    /// end, and the road outside (8 to 11) that both reach at x 300.
    fn old() -> Graph {
        let mut b = GraphBuilder::default();
        for z in [5., 9.] {
            for x in [270., 278., 286., 294.] {
                b.add_node([x, 10., z]);
            }
        }
        for x in [306., 314., 322., 330.] {
            b.add_node([x, 10., 7.]);
        }
        for (a, c) in [(0, 1), (1, 2), (2, 3), (3, 8), (4, 5), (5, 6), (6, 7)] {
            b.add_two_way(a, c);
        }
        for (a, c) in [(7, 8), (8, 9), (9, 10), (10, 11)] {
            b.add_two_way(a, c);
        }
        let gate = |id, kind| Gate {
            flags: vec![BURNT],
            ..Gate::transition(kind, id, [280., 10., 5.], "test".into())
        };
        b.set_gates(GateTable {
            gates: vec![
                gate(11_000_000, GateKind::StateOff),
                gate(11_050_000, GateKind::StateOn),
            ],
            edges: vec![],
            nodes: vec![(0, 4, 0), (4, 8, 1)],
        });
        let mut g = b.finish(MapName::Overworld);
        g.falls.ledges.insert((7, 8), NoteKind::Drop);
        g
    }

    /// The table: the royal street and the road, a little off the old points.
    fn both() -> Graph {
        let mut g = old();
        let street = [270.5, 278.5, 286.5, 294.5].map(|x| [x, 10., 5.]);
        let road = [306.5, 314.5, 322.5, 330.5].map(|x| [x, 10., 7.]);
        let points = street.into_iter().chain(road).collect();
        g.replace_with(two_state_table(points, walk_legs(8)));
        g
    }

    fn way(g: &Graph, from: Point, to: Point) -> Option<Vec<Point>> {
        let f = g.find(from, true, [to[0], to[1]], Some(to[2])).ok()?;
        (!f.ends_short && !f.no_way_in).then(|| f.nodes().iter().map(|&n| g.position(n)).collect())
    }

    #[test]
    fn each_state_of_a_city_has_its_own_ground_and_both_the_road() {
        let raw = both();
        let royal = raw.with_state(&WorldState::fresh()).unwrap();
        let burnt = raw.with_state(&WorldState::read([BURNT], [])).unwrap();
        let (street, ash, road) = ([270., 10., 5.], [270., 10., 9.], [330., 10., 7.]);
        for (g, on, off, height) in [(&royal, street, ash, 5.), (&burnt, ash, street, 9.)] {
            for (a, b) in [(on, road), (road, on)] {
                let w = way(g, a, b).expect("the city's own ground leads to the road");
                let city: Vec<_> = w.iter().filter(|p| p[0] < 300.).collect();
                assert!(
                    city.len() >= 3 && city.iter().all(|p| p[2] == height),
                    "{w:?}"
                );
                // The road is the table's, whichever city stands.
                assert!(
                    w.iter()
                        .filter(|p| p[0] > 300.)
                        .all(|p| p[0].fract() == 0.5)
                );
            }
            // The other city's ground is no ground to start or to end on.
            let near = |p: Point| g.index.near(p[0], p[1], 3.).collect::<Vec<_>>();
            assert!(!near(off).is_empty());
            let stands = near(off).into_iter().filter(|&n| !g.is_off(n));
            assert!(stands.clone().count() > 0);
            assert!(stands.into_iter().all(|n| g.position(n)[2] == height));
        }
    }

    #[test]
    fn a_kept_point_on_the_city_floor_goes_with_its_state() {
        let ground = Cells::of([(0, [270., 10., 5.]), (1, [278., 10., 9.])].into_iter());
        let mut city = City {
            ground: Some((ground, 3)),
            ..City::default()
        };
        // One with a state of its own, one beside it, one out on the land.
        let nodes = [
            (0, [270., 10., 5.]),
            (7, [272., 10., 5.]),
            (8, [330., 10., 7.]),
        ];
        city.claim(nodes.into_iter());
        assert_eq!(city.beside, [(7, 3)]);
    }

    #[test]
    fn a_table_that_holds_both_states_needs_no_old_ground() {
        let mut g = old();
        let line = |xs: [f32; 4], z| xs.map(|x| [x, 10., z]);
        let street = line([270.5, 278.5, 286.5, 294.5], 5.);
        let road = line([306.5, 314.5, 322.5, 330.5], 7.);
        let ash = line([295.5, 287.5, 279.5, 271.5], 9.);
        // 0 to 3 the street, 4 to 7 the road, 8 to 11 the ash.
        let points: Vec<_> = street.into_iter().chain(road).chain(ash).collect();
        let table = two_state_table(points, walk_legs(12));
        g.replace_with(with_state_group(table, 8, 4, "@11050000"));
        for (flags, on, height) in [(vec![], 270., 5.), (vec![BURNT], 271., 9.)] {
            let g = g.with_state(&WorldState::read(flags, [])).unwrap();
            let (a, b) = ([on, 10., height], [330., 10., 7.]);
            for (a, b) in [(a, b), (b, a)] {
                let w = way(&g, a, b).expect("the state's own ground leads to the road");
                assert!(w.iter().all(|p| p[0].fract() == 0.5), "old ground: {w:?}");
                let city: Vec<_> = w.iter().filter(|p| p[0] < 300.).collect();
                assert!(city.len() >= 3 && city.iter().all(|p| p[2] == height));
            }
        }
        // The old ground of both is gone.
        assert!((0..8).all(|n| g.edges(n).next().is_none()));
    }

    #[test]
    fn what_is_known_of_a_step_out_of_the_city_goes_with_it() {
        let g = both();
        let at = |p: Point| (0..g.node_count() as u32).rfind(|&n| g.position(n) == p);
        let (edge, road) = (7, at([306.5, 10., 7.]).unwrap());
        assert!(g.edges(edge).contains(&road) && g.edges(road).contains(&edge));
        assert_eq!(g.falls.ledges.get(&(edge, road)), Some(&NoteKind::Drop));
        assert!(!g.falls.ledges.contains_key(&(road, edge)));
    }

    #[test]
    fn a_list_of_ground_made_for_other_points_is_not_used() {
        let pos = [[1., 2., 3.], [4., 5., 6.]];
        assert_eq!(ground_of(&[0, 0, 0, 0, 1], &pos), None);
        assert_eq!(ground_of(ASHEN_GROUND, &pos), None);
    }

    /// 34 places on the royal city's ground, asked from its avenue.
    const ROYAL_FROM: Point = [4202.75, 3610.75, 1054.9];
    #[rustfmt::skip]
    const ROYAL: [Point; 34] = [
        [4278.75, 3536.75, 1022.99], [4278.25, 3535.75, 1022.98], [4206.75, 3634.75, 1064.9], [4174.75, 3627.75, 1066.96],
        [4214.25, 3646.25, 1066.44], [4309., 3487., 1028.69], [4328.25, 3446.25, 1014.02], [4289.25, 3598.75, 1067.52],
        [4200.75, 3638.25, 1054.9], [4328.25, 3588.25, 1052.52], [4225.25, 3555.25, 1057.73], [4428.75, 3418.75, 1039.12],
        [4444.75, 3580.75, 1048.26], [4297.25, 3664.75, 1051.36], [4315.75, 3589.75, 1052.52], [4480.25, 3475.75, 1083.96],
        [4285.75, 3559.25, 1047.73], [4283.25, 3568.25, 1050.87], [4264.75, 3564.75, 1075.57], [4293.25, 3644.25, 1071.48],
        [4208.75, 3634.75, 1064.9], [4155.25, 3716.75, 1114.99], [4467.75, 3316.25, 1088.52], [4496.75, 3311.75, 1089.12],
        [4280.75, 3486.75, 1014.18], [4469.25, 3476.75, 1075.67], [4470.75, 3520.75, 1075.54], [4468.75, 3546.75, 1070.52],
        [4421.25, 3531.75, 1052.52], [4235.75, 3516.75, 1014.4], [4446.75, 3558.75, 1057.02], [4440.75, 3555.25, 1046.52],
        [4388.75, 3538.75, 1046.67], [4430.25, 3536.75, 1046.52],
    ];
    /// Places in the burnt city, asked from beside its first grace.
    const ASHEN_FROM: Point = [4365.5, 3451.75, 1056.25];
    const ASHEN: [Point; 5] = [
        [4240.4, 3588.8, 1061.7],
        [4304.6, 3574., 1059.2],
        [4351.7, 3615.7, 1080.],
        [4507., 3560.6, 1046.2],
        [4333.8, 3591.9, 1064.4],
    ];

    /// The grace Underground Roadside.
    const SEWERS: Point = [4349.2, 3486.5, 989.0];

    /// Leyndell on the real network, royal and burnt; and a route made
    /// before the fire, asked again after it.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn leyndell_leads_over_the_ground_of_the_state_it_is_in() {
        use crate::navigate::{Follower, Graphs, Here, Step, Target};
        let map = MapName::Overworld;
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let raw = graphs.raw(map, &|_| {}).unwrap();
        // Every door open, so that only the fire makes a difference.
        let opened = || {
            let all = raw.gates.gates.iter().flat_map(|g| g.flags.iter().copied());
            all.filter(|&f| f != BURNT)
        };
        let state = |s: WorldState| raw.with_state(&s).unwrap();
        let before = state(WorldState::read(opened(), []));
        let after = state(WorldState::read(opened().chain([BURNT]), []));
        let count = |g: &Graph, from, to: &[Point]| {
            to.iter().filter(|&&p| way(g, from, p).is_some()).count()
        };
        assert_eq!(count(&after, ROYAL_FROM, &ROYAL), 0);
        assert_eq!(count(&before, ASHEN_FROM, &ASHEN), 0);
        // Not every table holds the capital.
        if !(raw.gates.nodes.iter()).any(|r| raw.exact_node(r.0)) {
            println!("the capital is not calculated in this build");
            return;
        }
        println!(
            "royal {}, ashen {}",
            count(&before, ROYAL_FROM, &ROYAL),
            count(&after, ASHEN_FROM, &ASHEN)
        );
        // Six of them need a lift, which this search on foot does not take.
        assert_eq!(count(&before, ROYAL_FROM, &ROYAL), ROYAL.len() - 6);
        // All but the last by the bridge, which nothing on foot leads to.
        assert!(count(&after, ASHEN_FROM, &ASHEN) >= 4);
        // The fall down the pipe, past the sheet that closes it by sight.
        assert!(way(&after, ASHEN_FROM, SEWERS).is_some());
        // The table's own ashen ground, all of it bound to the state.
        let ashen = |r: &&(u32, u32, u16)| {
            raw.gates.gates[r.2 as usize].kind == GateKind::StateOn && raw.exact_node(r.0)
        };
        let bound: u32 = raw
            .gates
            .nodes
            .iter()
            .filter(ashen)
            .map(|r| r.1 - r.0)
            .sum();
        println!("points of the burnt city {bound}");
        assert!(bound > 10_000);

        let here = Here {
            map,
            at: ASHEN_FROM,
            have_height: true,
        };
        let target = Target {
            route: String::new(),
            waypoint: 0,
            name: String::new(),
            map,
            x: ASHEN[2][0],
            y: ASHEN[2][1],
            h: Some(ASHEN[2][2]),
            dungeon: None,
        };
        let mut walk = Follower::default();
        walk.find(here, target.clone(), Some(&before), None, 0);
        let step = walk.step(Some(here), Some(&target), 1, 0.);
        assert!(
            matches!(step, Step::Find(..)),
            "the fire asks for the way again"
        );
        let path = walk.find(here, target, Some(&after), None, 1).clone();
        assert!(path.found && !path.points.is_empty());
        let mut royal = HashSet::new();
        for &(a, b, k) in &raw.gates.nodes {
            if raw.gates.gates[k as usize].kind == GateKind::StateOff {
                royal.extend((a..b).map(|n| raw.position(n).map(f32::to_bits)));
            }
        }
        assert!(
            path.points
                .iter()
                .all(|p| !royal.contains(&p.map(f32::to_bits)))
        );
    }

    /// A door of the royal city holds the royal street only, though the
    /// burnt one's lies in the same doorway; one of neither map holds both.
    #[test]
    fn a_door_holds_no_step_of_the_other_city() {
        let gate = |id, kind, flags: &[u32]| Gate {
            flags: flags.to_vec(),
            ..Gate::transition(kind, id, [280., 10., 5.], "test".into())
        };
        let mut t = GateTable {
            gates: vec![
                gate(11_000_000, GateKind::StateOff, &[BURNT]),
                gate(11_050_000, GateKind::StateOn, &[BURNT]),
                gate(11_001_560, GateKind::OneWay, &[1]),
                gate(11_051_560, GateKind::OneWay, &[2]),
                gate(35_001_560, GateKind::OneWay, &[3]),
            ],
            edges: (2..5)
                .flat_map(|k| [(0, 1, k), (4, 5, k), (8, 9, k)])
                .collect(),
            nodes: vec![(0, 4, 0), (4, 8, 1)],
        };
        apart(&mut t);
        let of = |k| t.edges.iter().filter(|e| e.2 == k).map(|e| e.0).collect();
        let [royal, burnt, sewer]: [Vec<u32>; 3] = [2, 3, 4].map(of);
        assert_eq!(royal, [0, 8]);
        assert_eq!(burnt, [4, 8]);
        assert_eq!(sewer, [0, 4, 8]);
    }
}
