//! Additional one-way steps with no existing directed edge. Unlike
//! surveyed edges, these must match the complete calibrated stock graph
//! and both collision families' verdicts, including the mod vetoes.
use super::{Graph, MapName, Point, point_to_segment};

/// What the surveys measured: the walking ground and the verdicts on its
/// drops, without the gates (stage 67). The gates are read anew when the
/// scripts' reader learns more, and stay enforced on their own.
fn ground(bytes: &[u8], decisions: &[u8]) -> Option<[u8; 32]> {
    use sha2::{Digest, Sha256};
    const GATES: &[u8] = b"{\"gates\":";
    let end = bytes.len().checked_sub(8)?;
    let at = (4..end).find(|&i| {
        bytes[i..].starts_with(GATES) && bytes[i - 4..i] == ((end - i) as u32).to_le_bytes()
    })?;
    Some(
        Sha256::new()
            .chain_update(&bytes[..at - 4])
            .chain_update(decisions)
            .finalize()
            .into(),
    )
}

/// Whether the graph is the surveyed stock one: the complete file as it
/// was surveyed, or the same ground and verdicts under newer gates.
pub(super) fn matches_survey(map: MapName, bytes: &[u8], cache: &[u8]) -> bool {
    const OVERWORLD: &[[u8; 32]] = &[
        [
            0x09, 0xd0, 0x4e, 0x48, 0x62, 0xc4, 0x4e, 0xcd, 0x72, 0xfc, 0x35, 0xe0, 0xe3, 0x23,
            0x4b, 0xa3, 0x56, 0x3f, 0x35, 0x8c, 0xcb, 0x8c, 0x30, 0xf1, 0xf8, 0x49, 0x75, 0x87,
            0xfe, 0xe4, 0xc9, 0x14,
        ],
        // Plan 32: doors and fogs bound to the floor at their threshold
        // and the Academy's steps by hand. No step that stayed has another
        // verdict, and every measured place is found at its two spots but
        // the one of `MERGED` (tests).
        [
            0x60, 0x02, 0xe3, 0xbc, 0xea, 0x86, 0x91, 0x78, 0x49, 0xef, 0x12, 0x0d, 0x83, 0x22,
            0x68, 0x1f, 0xbb, 0x5b, 0x9f, 0x06, 0x76, 0x77, 0xb3, 0x1a, 0x0a, 0x00, 0xea, 0xf9,
            0xb6, 0xa4, 0xc3, 0xf3,
        ],
        // Plan 33: the same ground, steps and verdicts with one step more,
        // the drop by the Academy's bridge (compared edge by edge).
        [
            0xa7, 0x43, 0x82, 0x22, 0x2c, 0xf2, 0xbb, 0xd2, 0x45, 0x4d, 0x62, 0x54, 0x76, 0x82,
            0x2a, 0xb3, 0x44, 0x46, 0x97, 0x87, 0x74, 0x35, 0x99, 0xb7, 0x3d, 0x78, 0xdb, 0xbd,
            0xdf, 0xe5, 0xf3, 0x30,
        ],
        // Plan 34 (stage 72): the same nodes, gates and verdicts, with the
        // ways found in the collision added; the drops of last resort to
        // the floors they now reach are gone (compared edge by edge).
        [
            0x55, 0xce, 0xc5, 0x83, 0x7a, 0xa4, 0x4f, 0xee, 0xd8, 0x1c, 0x81, 0x92, 0xd2, 0x83,
            0x74, 0x91, 0x42, 0x8d, 0x84, 0x33, 0x85, 0x5b, 0x7c, 0xd7, 0x72, 0x17, 0x3f, 0x96,
            0xb1, 0xa0, 0x43, 0xe1,
        ],
        // Plan 35 retains the surveyed ground except for inferred shaft drops.
        [
            0xbd, 0x8b, 0x25, 0x5e, 0x47, 0x38, 0xc9, 0xd9, 0x01, 0x2e, 0x80, 0xc2, 0xaf, 0xf1,
            0x0e, 0x18, 0x87, 0x7a, 0xfe, 0x49, 0xdb, 0xaf, 0xd9, 0xab, 0x20, 0x1e, 0x05, 0x7e,
            0x72, 0x61, 0x6c, 0xef,
        ],
        // Plan 36: the same nodes and verdicts. The ladders of the 512 m and
        // 1 km blocks stand at their true places: 106 links more there, 19
        // drops and joins of last resort less (compared link by link).
        [
            0x9e, 0x1b, 0xe5, 0xaa, 0x5f, 0x15, 0x71, 0x29, 0xd5, 0x16, 0xe0, 0x08, 0x9f, 0x37,
            0xd5, 0x50, 0x2c, 0x83, 0xdc, 0xb5, 0xb8, 0x65, 0xc8, 0x98, 0x41, 0x2c, 0xa2, 0x7c,
            0x33, 0x58, 0x66, 0x16,
        ],
    ];
    const DLC: &[[u8; 32]] = &[
        [
            0x9f, 0x75, 0xd6, 0xf1, 0x05, 0xdb, 0x56, 0x44, 0x86, 0x95, 0x65, 0xb6, 0xe2, 0x60,
            0xbc, 0x92, 0x70, 0x2e, 0x2c, 0x0a, 0xbb, 0xc2, 0xde, 0xe8, 0x3d, 0x13, 0xd9, 0x00,
            0x39, 0x06, 0xe2, 0x48,
        ],
        // Plan 30: every point and every verdict is the surveyed one.
        // Only three joints on level ground moved, where a ladder was
        // taken for a door.
        [
            0x8c, 0x5c, 0xa5, 0xa2, 0x48, 0xfb, 0xbb, 0x3b, 0x64, 0x81, 0x21, 0xb3, 0xe8, 0xaf,
            0x84, 0x68, 0x26, 0x79, 0x4a, 0x8e, 0x51, 0xda, 0x5b, 0x04, 0x2a, 0xf7, 0x06, 0x6b,
            0x58, 0x24, 0xfc, 0x06,
        ],
        // Plan 31: the thresholds as above, none near the roof jump.
        [
            0x1c, 0xb3, 0x55, 0x33, 0x07, 0xe0, 0x1c, 0xf1, 0x74, 0x12, 0x37, 0x8d, 0xf6, 0xd9,
            0x32, 0xbe, 0xca, 0x46, 0xe4, 0xdc, 0xbc, 0x3d, 0x53, 0x15, 0x8d, 0xa5, 0x74, 0x46,
            0xca, 0x4a, 0x2d, 0x56,
        ],
        // Plan 34 (stage 72): the same nodes, gates and verdicts, with the
        // ways found in the collision added; the drops of last resort to
        // the floors they now reach are gone (compared edge by edge).
        [
            0xb6, 0xb0, 0x11, 0xc0, 0xd7, 0xe2, 0x65, 0x39, 0x00, 0x97, 0x4e, 0xe9, 0xfe, 0xdc,
            0xbb, 0x5f, 0xe8, 0x62, 0x2f, 0x60, 0x95, 0x90, 0x8b, 0x20, 0x2d, 0x1c, 0xc5, 0x4b,
            0x08, 0xbd, 0x1c, 0x09,
        ],
        // Plan 35 retains the surveyed ground except for inferred shaft drops.
        [
            0x05, 0x45, 0xd5, 0x54, 0xb9, 0x3d, 0x0f, 0x0d, 0x27, 0x97, 0x27, 0xc4, 0x6e, 0x83,
            0x11, 0x1c, 0xf1, 0x92, 0xff, 0x8e, 0xcc, 0xda, 0xf8, 0x98, 0x54, 0x04, 0xd7, 0x76,
            0x08, 0xba, 0xce, 0x6f,
        ],
    ];
    const UNDERGROUND: &[[u8; 32]] = &[
        [
            0x90, 0x99, 0x85, 0x47, 0xf9, 0x05, 0x39, 0x1a, 0x82, 0x9a, 0xdb, 0xf4, 0xb5, 0xae,
            0xf5, 0xf3, 0x6f, 0x59, 0xde, 0x56, 0x87, 0x75, 0x57, 0xcd, 0xa3, 0x65, 0x6d, 0xdf,
            0x87, 0x58, 0x7b, 0x3a,
        ],
        // Plan 34 (stage 72): the same nodes, gates and verdicts, with the
        // ways found in the collision added; the drops of last resort to
        // the floors they now reach are gone (compared edge by edge).
        [
            0x13, 0xa8, 0xaf, 0xed, 0x15, 0x1b, 0x65, 0x64, 0x7f, 0x55, 0x2d, 0x20, 0x34, 0x52,
            0x32, 0x86, 0xbe, 0x86, 0x7f, 0x69, 0x2f, 0x12, 0xb2, 0xdd, 0x89, 0xb1, 0xa1, 0x99,
            0xad, 0xb2, 0x81, 0xe5,
        ],
    ];
    let pins = match map {
        MapName::Overworld => OVERWORLD,
        MapName::Dlc => DLC,
        MapName::Underground => UNDERGROUND,
    };
    matches_file(map, cache)
        || cache
            .get(36..)
            .and_then(|d| ground(bytes, d))
            .is_some_and(|g| pins.contains(&g))
}

fn matches_file(map: MapName, cache: &[u8]) -> bool {
    // DRP1 hashes the graph and all verdicts. The caller verifies the
    // digest before consulting this pin. Never use a nearby anchor.
    const STOCK: [u8; 32] = [
        0x59, 0xc9, 0x1b, 0x78, 0x70, 0x4d, 0xa4, 0x1d, 0x1f, 0xd2, 0x5d, 0x69, 0x5b, 0xd1, 0x4b,
        0x9, 0x2a, 0x9a, 0xf6, 0xb5, 0xf9, 0x67, 0x36, 0xb7, 0x27, 0xae, 0x64, 0x40, 0x2e, 0x70,
        0x35, 0xf0,
    ];
    const DLC: [u8; 32] = [
        0xe4, 0x73, 0x31, 0x21, 0x5a, 0x42, 0xae, 0x64, 0x6f, 0xf1, 0x67, 0xf9, 0x95, 0x70, 0x6a,
        0xfc, 0x37, 0x64, 0x39, 0xa4, 0x73, 0x43, 0x40, 0xbf, 0xb8, 0xd2, 0xb6, 0xd9, 0x1f, 0xb4,
        0xa6, 0xa2,
    ];
    const UNDERGROUND: [u8; 32] = [
        0xae, 0xc3, 0xc5, 0x8f, 0x1a, 0x5e, 0x92, 0x19, 0xe2, 0xd7, 0x6e, 0x4a, 0xc0, 0x25, 0xf0,
        0x5e, 0x07, 0xae, 0xf9, 0xe8, 0x99, 0xe2, 0xcb, 0xe1, 0x5e, 0x00, 0x13, 0x1e, 0x30, 0x13,
        0x56, 0xf6,
    ];
    let expected = match map {
        MapName::Overworld => &STOCK,
        MapName::Dlc => &DLC,
        MapName::Underground => &UNDERGROUND,
    };
    cache.get(4..36) == Some(expected)
}

// Two protected chains reached the lower platform using all three
// intermediate points. From the shelf a direct line missed the beam
// twice. This sequence exists only to explain where to stop, never as
// a walkable edge or as a single 24 m drop.
const YARD: Point = [3058.75, 6578.75, 345.25];
const LIP: Point = [3058.5, 6582., 345.25];
const SHELF: Point = [3052., 6582., 327.25];
const ALIGN: Point = [3053., 6581.5, 327.25];
const BEAM: Point = [3047., 6581.75, 321.25];
pub(crate) const HAZARD: &str = "measured_shelf";
pub(crate) const RIDGE: &str = "measured_jump";
const HALL: Point = [3050.5, 6617.75, 298.25];
const FAR: Point = [3050.5, 6622.25, 298.25];

// Church District entrance to the lower roof. In each water state both
// 7.70 and 7.95 m run-ups from rest crossed without damage. Walking
// from the old southern lip instead fell 18.23 m to the floor below.
pub(super) const ROOF: [Point; 2] = [[5684.5, 4428.75, 481.], [5673.25, 4420., 475.]];

const STEPS: &[[Point; 2]] = &[
    // Stormveil beam to the intermediate platform. Both the isolated
    // leg and the approach via the shelf reached the platform on foot.
    [[3047., 6581.75, 321.25], [3047.25, 6578.5, 316.]],
    // Both crypt approaches reached the same supported floor beyond
    // the missed short landing. Do not mark that short chord as verified.
    [[3058.75, 6641.25, 297.25], [3066.25, 6649., 287.5]],
    [[3062.5, 6640., 297.25], [3066.25, 6649., 287.5]],
    [YARD, BEAM],
];

/// The steps of this list, all reached on foot in the game.
pub(super) fn walked(map: MapName) -> Vec<[Point; 2]> {
    match map {
        MapName::Overworld => STEPS.to_vec(),
        MapName::Dlc => vec![ROOF],
        MapName::Underground => vec![],
    }
}

/// Steps proven once in the game and left out of the network on purpose,
/// because later walks missed them. One that is back comes off the list.
pub(super) const OUT: &[[Point; 2]] = &[
    // Near Worshippers' Woods: of two walks one slid off the wall it
    // lands on and died. Back when four of five walks land.
    [[5117.75, 6640.25, -303.75], [5122.5, 6635.5, -312.75]],
];

impl Graph {
    pub(super) fn shelf_stop(&self, a: u32, b: u32) -> Option<crate::fall::FallWay> {
        if self.position(a) != YARD || self.position(b) != BEAM {
            return None;
        }
        Some(crate::fall::FallWay {
            from: a,
            to: b,
            at: YARD,
            landing: Some(BEAM),
            depth_m: LIP[2] - SHELF[2],
            kind: HAZARD.into(),
            cut: false,
            block: "m10_00_00_00".into(),
            via: String::new(),
        })
    }

    pub(super) fn exact_anchor(&self, p: Point) -> Option<u32> {
        let mut found = self
            .index
            .near(p[0], p[1], 0.)
            .filter(|&i| self.position(i) == p);
        let first = found.next()?;
        found.next().is_none().then_some(first)
    }

    // Walking stalled at y6619.6 on repeated approaches. Three jump
    // timings cleared the ridge. Keep the jump as a stop in the
    // diagnostic graph so no guide draws ordinary steps across it.
    pub(super) fn mark_ridge(&mut self) {
        let (Some(a), Some(b)) = (self.exact_anchor(HALL), self.exact_anchor(FAR)) else {
            return;
        };
        if self.map != MapName::Overworld
            || !self.edges(a).contains(&b)
            || self.falls.climb(a, b).is_some()
            || self.falls.ways.contains_key(&(a, b))
            || self
                .gates
                .edges
                .iter()
                .any(|&(u, v, _)| (u, v) == (a, b) || (u, v) == (b, a))
        {
            return;
        }
        self.falls.pending.insert((a, b));
        self.falls.ways.insert(
            (a, b),
            crate::fall::FallWay {
                from: a,
                to: b,
                at: HALL,
                landing: Some(FAR),
                depth_m: 0.,
                kind: RIDGE.into(),
                cut: false,
                block: "m10_00_00_00".into(),
                via: String::new(),
            },
        );
        if self.falls.from.is_empty() {
            self.falls.from.resize(self.pos.len().div_ceil(64), 0);
        }
        self.falls.from[a as usize / 64] |= 1 << (a % 64);
    }

    pub(super) fn shelf_steps(&self) -> Vec<(u32, u32)> {
        let steps = match self.map {
            MapName::Overworld => STEPS,
            MapName::Dlc => &[ROOF][..],
            MapName::Underground => return Vec::new(),
        };
        steps
            .iter()
            .filter_map(|&[p, q]| {
                let (a, b) = (self.exact_anchor(p)?, self.exact_anchor(q)?);
                let route: &[Point] = if p == YARD {
                    &[YARD, LIP, SHELF, ALIGN, BEAM]
                } else {
                    &[p, q]
                };
                if self.edges(a).contains(&b)
                    || self.edges(b).contains(&a)
                    || self.falls.climb(a, b).is_some()
                    || self.falls.depth(a, b).is_some()
                    || self.falls.ways.contains_key(&(a, b))
                    || self.gates.gates.iter().any(|g| {
                        route.iter().any(|pt| g.floods(pt))
                            || route
                                .windows(2)
                                .any(|w| point_to_segment(&g.at, &w[0], &w[1]) <= 4.)
                    })
                {
                    return None;
                }
                Some((a, b))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::GraphBuilder;

    #[test]
    fn church_jump_is_directed_and_requires_the_stock_dlc_survey() {
        let mut builder = GraphBuilder::default();
        let a = builder.add_node(ROOF[0]);
        let b = builder.add_node(ROOF[1]);
        let mut g = builder.finish(MapName::Dlc);
        let bytes = g.to_bytes();
        g.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[]));
        assert!(g.edges(a).is_empty());
        let add = g.shelf_steps();
        assert_eq!(add, [(a, b)]);
        g.update_edges(&Default::default(), &add);
        let g = g.open_walk();
        assert_eq!(g.edges(a), [b]);
        assert!(g.edges(b).is_empty());
        assert!(!g.walk_edge(a, b));
        assert_eq!(g.notes_on(&[a, b])[0].kind, crate::paths::NoteKind::Jump);
        let action = g.descent_action(a, b).unwrap();
        assert_eq!(action.phases[0].step, crate::ways::actions::Step::Jump);
        assert!(action.phases[0].instruction.contains("northwest"));
        assert_eq!(action.exit.at, ROOF[1]);
        assert_eq!(action.cost_m, 0.);
    }

    // Since plan 31 the lip is one node with the next one, [5323.75,
    // 2566.75, 1226.5], whose own measured descent leads to the same
    // landing.
    const MERGED: [Point; 2] = [[5322.5, 2563.25, 1226.75], [5324., 2560.5, 1223.25]];

    /// How much longer than the measured step the way between its ends may
    /// be where the world network stands in for plan 35.
    const DETOUR_M: f32 = 60.;
    /// How far from an end of the step the network's own point may lie:
    /// sideways, and in height, so that it is on the same floor.
    const NEAR_M: [f32; 2] = [6., 2.];

    /// How much longer the way from `p` to `q` is than the step itself, or
    /// why there is none that would do.
    fn detour(g: &Graph, [p, q]: [Point; 2]) -> Result<f32, String> {
        let f = g
            .find(p, true, [q[0], q[1]], Some(q[2]))
            .map_err(|e| format!("{e:?}"))?;
        let ends = [f.nodes().first(), f.nodes().last()].map(|n| g.position(*n.unwrap()));
        for (end, node, is) in [(p, ends[0], "start"), (q, ends[1], "landing")] {
            let off = [
                (end[0] - node[0]).hypot(end[1] - node[1]),
                (end[2] - node[2]).abs(),
            ];
            if off[0] > NEAR_M[0] || off[1] > NEAR_M[1] {
                let [side, high] = off;
                return Err(format!(
                    "the {is} is {side:.1} m off, {high:.1} m in height"
                ));
            }
        }
        let more = f.length_m - crate::paths::dist3(&p, &q);
        if f.ends_short || f.no_way_in {
            Err("the way ends short".into())
        } else if f.cost_m >= crate::paths::OBSTRUCTION_COST_M {
            Err("the way goes down a fall nobody proved".into())
        } else if more > DETOUR_M {
            Err(format!("the way is {more:.0} m longer"))
        } else {
            Ok(more)
        }
    }

    const LOST: &str = include_str!("shelf-lost.txt");

    /// Everything measured in the game is found again in the stock
    /// graphs, by the place of its two ends, and is switched on. The points of
    /// the calculated network and of the world network are others: there a
    /// step may also be a way between the same two places ([`detour`]).
    #[test]
    #[ignore = "set CODEX_ACADEMY_PATHS to a stock paths directory of this plan"]
    fn the_stock_graphs_hold_everything_measured() {
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_ACADEMY_PATHS").unwrap());
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(dir));
        let mut missed = Vec::new();
        let mut lost = std::collections::BTreeSet::new();
        for map in MapName::ALL {
            let g = graphs.raw(map, &|_| ()).unwrap();
            if !g.surveyed() {
                missed.push(format!("{}: not the surveyed graph", map.as_str()));
            }
            let both = |[p, q]: [Point; 2]| {
                let (a, b) = (g.exact_anchor(p)?, g.exact_anchor(q)?);
                g.edges(a).contains(&b).then_some((a, b))
            };
            let steps: Vec<_> = match map {
                MapName::Overworld => [STEPS, &[[HALL, FAR]]].concat(),
                MapName::Dlc => vec![ROOF],
                MapName::Underground => vec![],
            };
            let on = |&s: &[Point; 2]| {
                both(s).is_some_and(|e| {
                    g.falls.ledges.contains_key(&e) || g.falls.pending.contains(&e)
                })
            };
            let mut walks = crate::paths::measured::all(map);
            walks.retain(|(_, w)| *w != MERGED);
            let all: Vec<_> = (steps.iter().map(|s| ("STEPS", *s, on(s))))
                .chain(walks.iter().map(|&(l, w)| (l, w, both(w).is_some())))
                .chain(crate::paths::clearance::bends_found(&g))
                .collect();
            let world = crate::paths::world_mesh::in_use(map);
            let inner = |&p: &Point| world.as_ref().is_some_and(|t| t.inner(p));
            let (mut links, mut ways, mut longest) = (0, 0, 0f32);
            for &(list, [p, q], held) in &all {
                if held {
                    if world.is_some() && OUT.contains(&[p, q]) {
                        missed.push(format!("{p:?} -> {q:?}: is back, but left out"));
                    }
                    links += 1;
                    continue;
                }
                let new = [p, q].iter().any(inner) || g.exact_points() > 0;
                let why = if new {
                    match detour(&g, [p, q]) {
                        Ok(more) => {
                            (ways, longest) = (ways + 1, longest.max(more));
                            continue;
                        }
                        Err(why) => why,
                    }
                } else {
                    "no longer in the graph".into()
                };
                let step = format!("{}: {p:?} -> {q:?}", map.as_str());
                if OUT.contains(&[p, q]) {
                    println!("left out: {step} ({list}): {why}");
                } else if LOST.lines().any(|l| l == step) {
                    lost.insert(step);
                } else {
                    missed.push(format!("{step} ({list}): {why}"));
                }
            }
            println!(
                "{}: of {} measured, {links} are links, {ways} have a way at most {longest:.0} m longer",
                map.as_str(),
                all.len(),
            );
        }
        assert!(missed.is_empty(), "{}: {missed:#?}", missed.len());
        let steps = LOST.lines().filter(|l| !l.starts_with('#'));
        let held: Vec<_> = steps.filter(|l| !lost.contains(*l)).collect();
        assert!(held.is_empty(), "held again, take them out: {held:#?}");
    }

    #[test]
    fn ridge_requires_a_jump_on_the_tested_approach_only() {
        let mut b = GraphBuilder::default();
        let a = b.add_node(HALL);
        let z = b.add_node(FAR);
        b.add_two_way(a, z);
        let mut g = b.finish(MapName::Overworld);
        g.mark_ridge();
        assert!(!g.walk_edge(a, z));
        assert!(g.walk_edge(z, a));
        assert!(g.notes_on(&[a, z]).is_empty());
        let act = g.descent_action(a, z).unwrap();
        assert_eq!(act.phases[0].step, crate::ways::actions::Step::Jump);
        assert_eq!(act.exit.at, FAR);
        assert!(g.open_walk().edges(a).is_empty());
    }

    #[test]
    fn risky_chain_explains_a_stop_but_never_offers_a_drop_or_a_walk() {
        let mut b = GraphBuilder::default();
        let a = b.add_node(YARD);
        let z = b.add_node(BEAM);
        let mut g = b.finish(MapName::Overworld);
        let add = g.shelf_steps();
        g.update_edges(&Default::default(), &add);
        assert!(g.edges(a).contains(&z));
        assert!(g.notes_on(&[a, z]).is_empty());
        assert!(!g.walk_edge(a, z));
        assert!(
            g.descent_action(a, z).unwrap().phases[0]
                .instruction
                .contains("fatal")
        );
        assert_eq!(
            g.descent_action(a, z).unwrap().phases[0].step,
            crate::ways::actions::Step::Inspect
        );
        for state in [
            crate::ways::WorldState::observed(),
            crate::ways::WorldState::fresh(),
            Default::default(),
        ] {
            assert!(g.with_state(&state).unwrap().edges(a).is_empty());
        }
        assert!(g.open_walk().edges(a).is_empty());
    }

    #[test]
    fn crypt_landings_skip_the_missed_node_and_do_not_connect_back_up() {
        let mut b = GraphBuilder::default();
        let west = b.add_node(STEPS[1][0]);
        let east = b.add_node(STEPS[2][0]);
        let short = b.add_node([3061., 6643.75, 288.]);
        let exit = b.add_node(STEPS[1][1]);
        b.add_edge(west, short);
        let mut graph = b.finish(MapName::Overworld);
        let add = graph.shelf_steps();
        graph.update_edges(&[(west, short)].into(), &add);
        for start in [west, east] {
            assert_eq!(graph.edges(start), [exit]);
            assert!(!graph.walk_edge(start, exit));
            assert_eq!(graph.notes_on(&[start, exit])[0].hp_pct, 0);
        }
        assert!(graph.edges(exit).is_empty());
        assert!(graph.edges(short).is_empty());
    }

    #[test]
    fn beam_is_directed_and_needs_a_matching_survey_and_unambiguous_points() {
        let [p, q] = STEPS[0];
        let build = |duplicate, reverse| {
            let mut g = GraphBuilder::default();
            let a = g.add_node(p);
            let b = g.add_node(q);
            if duplicate {
                g.add_node(p);
            }
            if reverse {
                g.add_edge(b, a);
            }
            g.finish(MapName::Overworld)
        };
        assert!(build(true, false).shelf_steps().is_empty());
        assert!(build(false, true).shelf_steps().is_empty());
        let mut g = build(false, false);
        let bytes = g.to_bytes();
        g.bind_drops(&bytes, &Graph::drop_cache(&bytes, &[]));
        assert!(g.edges(0).is_empty());
        let add = g.shelf_steps();
        assert_eq!(add, [(0, 1)]);
        g.update_edges(&Default::default(), &add);
        assert_eq!(g.edges(0), [1]);
        assert!(g.edges(1).is_empty());
        assert!(!g.walk_edge(0, 1));
        assert_eq!(g.notes_on(&[0, 1]).len(), 1);
        assert!(g.shelf_steps().is_empty());
    }
}
