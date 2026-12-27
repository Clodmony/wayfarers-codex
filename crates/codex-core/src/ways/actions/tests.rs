use super::*;
use crate::ways::{GateTable, STONESWORD_KEY};

const MAP: MapName = MapName::Overworld;
const HI: Point = [1., 0., 40.];
const LO: Point = [-1., 0., 0.];

fn link(kind: LinkKind) -> Link {
    Link {
        kind,
        entity: 13,
        two_way: true,
        from: LinkEnd { map: MAP, at: HI },
        to: LinkEnd { map: MAP, at: LO },
        gate: None,
        name: None,
        needs: None,
        doubtful: false,
    }
}

#[test]
fn lift_call_wait_board_ride_exit_and_reverse() {
    let mut l = link(LinkKind::Lift);
    let mut g = Gate::transition(GateKind::Lift, 13, HI, "90005500".into());
    g.lift = Some(Box::new(Lift {
        platform: 12,
        position: 5,
        moving: 6,
        upper: Some([2., 0., 40.]),
        lower: Some([-2., 0., 0.]),
        activation: None,
        plate: false,
        step_off: None,
    }));
    assert_eq!(g.watched_flags().collect::<Vec<_>>(), [5, 6]);
    l.gate = Some(g);
    let mut world = WorldState::observed();
    let action = l.action(false, &world).unwrap();
    assert_eq!(action.control, Some([2., 0., 40.]));
    assert_eq!(
        action.phases.iter().map(|p| p.step).collect::<Vec<_>>(),
        [Step::Call, Step::Wait, Step::Board, Step::Ride, Step::Exit]
    );
    assert!(!l.available(false, &world));
    assert_eq!(l.allowed_direction(&world).unwrap().from, l.to);
    world.flags.extend([5, 6]);
    assert!(l.allowed_direction(&world).is_none());
    assert_eq!(l.action(false, &world).unwrap().phases[0].step, Step::Wait);
    world.flags.remove(&6);
    assert_eq!(l.action(false, &world).unwrap().phases[0].step, Step::Board);
    assert!(l.available(false, &world));
    assert!(!l.available(true, &world));
    assert_eq!(l.action(true, &world).unwrap().control, Some([-2., 0., 0.]));
    world.flags.clear();
    assert_eq!(l.action(true, &world).unwrap().phases[0].step, Step::Board);
}

#[test]
fn sealed_keys_are_consumed_only_at_activation() {
    let mut world = WorldState::observed();
    let mut g = Gate::transition(GateKind::Seal, 52, HI, "90005620".into());
    g.flags.push(2);
    g.item = Some(STONESWORD_KEY);
    g.also.push(STONESWORD_KEY);
    world.count_item(STONESWORD_KEY, 1);
    assert!(!g.items_held(&world));
    assert_eq!(
        g.action(MAP, HI, LO, &world).items,
        [Requirement {
            item: STONESWORD_KEY,
            count: 2
        }]
    );
    world.count_item(STONESWORD_KEY, 1);
    assert_eq!(g.action(MAP, HI, LO, &world).phases[0].step, Step::Open);
    assert!(!g.open_in(&world));
    let mut portal = link(LinkKind::Portal);
    g.kind = GateKind::Key;
    portal.gate = Some(g);
    assert!(!portal.available(false, &world));
    let mut after = WorldState::observed();
    after.flags.insert(2);
    assert!(portal.available(false, &after));
}

#[test]
fn movement_and_unknown_requirements_never_grant_access() {
    let mut world = WorldState::observed();
    for kind in [
        LinkKind::Dungeon,
        LinkKind::Unmapped,
        LinkKind::Warp,
        LinkKind::Descent,
        LinkKind::Coffin,
        LinkKind::Portal,
        LinkKind::Spring,
        LinkKind::Lift,
    ] {
        let mut l = link(kind);
        l.two_way = false;
        assert!(l.action(true, &world).is_none());
        assert!(!l.available(false, &WorldState::default()));
        assert_eq!(
            l.action(false, &world).unwrap().predicate,
            if kind == LinkKind::Descent {
                Truth::Yes
            } else {
                Truth::Unknown
            }
        );
        l.needs = Some("a world event".into());
        assert!(!l.available(false, &world));
        assert_eq!(
            l.stop(false, &world).unwrap().action.unwrap().phases[0].step,
            Step::Inspect
        );
    }
    let mut spring = link(LinkKind::Spring);
    world.mounted = Some(false);
    assert!(spring.available(false, &world));
    assert_eq!(
        spring.action(false, &world).unwrap().stance(&world),
        Some(MOUNT)
    );
    world.mounted = Some(true);
    assert!(spring.available(false, &world));
    assert_eq!(spring.action(false, &world).unwrap().side, Side::Upper);
    assert_eq!(spring.action(true, &world).unwrap().side, Side::Lower);
    spring.needs = Some("break the cairn".into());
    assert!(!spring.available(false, &world));
}

#[test]
fn duplicate_directions_do_not_remove_adjacent_lifts() {
    let mut guarded = link(LinkKind::Lift);
    guarded.needs = Some("the key".into());
    guarded.two_way = false;
    let mut second = link(LinkKind::Lift);
    second.entity += 1;
    let mut third = link(LinkKind::Lift);
    third.to.at[2] = -50.;
    let mut links = vec![
        link(LinkKind::Lift),
        second.clone(),
        third.clone(),
        guarded.clone(),
        guarded.clone(),
    ];
    deduplicate(&mut links);
    assert_eq!(links.len(), 4);
    assert!(links.contains(&guarded) && links.contains(&second) && links.contains(&third));
    assert_eq!(
        links
            .iter()
            .filter(|l| l.from == guarded.from && l.to == guarded.to && l.entity == guarded.entity)
            .count(),
        1
    );
    assert!(
        links
            .iter()
            .any(|l| l.from == guarded.to && l.to == guarded.from && !l.two_way)
    );
}

#[test]
fn church_district_roof_stops_at_the_lip_wet_or_dry_even_without_a_sidecar() {
    use crate::paths::GraphBuilder;
    // The 15.75 m Church District descent displaced players and cost
    // health in both water states. A damage estimate cannot certify it.
    let entry = [5705.25, 4429.75, 481.];
    let lip = [5700.25, 4429.75, 481.];
    let landing = [5694., 4420., 465.25];
    let mut builder = GraphBuilder::default();
    for p in [entry, lip, landing] {
        builder.add_node(p);
    }
    builder.add_two_way(0, 1);
    builder.add_edge(1, 2);
    let mut flood = Gate::transition(
        GateKind::Flood,
        21000500,
        [5694., 4420., 474.],
        "m21_00_00_00".into(),
    );
    flood.flags.push(21000500);
    flood.area = Some([25., 25.]);
    flood.lever = Some([5559.4, 4515.9, 483.5]);
    builder.set_gates(GateTable {
        gates: vec![flood],
        edges: vec![(1, 2, 0)],
        nodes: vec![],
    });
    let mut graph = builder.finish(MapName::Dlc);
    for sidecar in [false, true] {
        if sidecar {
            graph.set_falls(&[(1, 2, 15.75)]);
        }
        assert!(!graph.walk_edge(1, 2));
        let f = graph
            .find(entry, true, [landing[0], landing[1]], Some(landing[2]))
            .unwrap();
        let action = graph.descent_action(1, 2).unwrap();
        assert_eq!(action.predicate, Truth::Unknown);
        assert_eq!(action.phases[0].step, Step::Drop);
        assert!(action.phases[0].instruction.contains("unverified"));
        for drained in [false, true] {
            let mut s = WorldState::observed();
            if drained {
                s.flags.insert(21000500);
            }
            let filtered = graph.with_state(&s).unwrap();
            assert!(!filtered.edges(1).contains(&2));
            let (blocked, prefix, _) = graph.blocked_prefix(&f, &s).unwrap();
            assert_eq!(blocked.kind, GateKind::Descent);
            assert_eq!(prefix, [entry, lip]);
            assert_eq!(blocked.at, lip);
            assert_eq!(blocked.action.as_deref(), Some(&action));
            assert!(blocked.says.contains("unverified"));
        }
    }
}

#[test]
fn a_hand_drop_cannot_be_bypassed_by_a_shallow_graph_edge() {
    let mut b = crate::paths::GraphBuilder::default();
    let mut drop = link(LinkKind::Descent);
    drop.two_way = false;
    drop.from.at = [0., 0., 10.];
    drop.to.at = [5., 0., 0.];
    let a = b.add_node(drop.from.at);
    let c = b.add_node(drop.to.at);
    b.add_edge(a, c);
    let mut graph = b.finish(MAP);
    graph.bind_link_drops(&[drop]);
    assert!(
        !graph
            .with_state(&WorldState::observed())
            .unwrap()
            .edges(a)
            .contains(&c)
    );
}

#[test]
fn dual_ladder_sources_merge_without_erasing_a_distinct_condition() {
    let base = Gate::transition(GateKind::Ladder, 10, HI, "model".into());
    let mut alias = base.clone();
    alias.source = "registration".into();
    let mut separate = base.clone();
    separate.flags.push(42);
    let table = GateTable {
        gates: vec![base, alias, separate],
        edges: vec![(0, 1, 0), (0, 1, 1), (1, 0, 0), (0, 1, 2)],
        nodes: vec![],
    }
    .coalesce();
    assert_eq!(table.gates.len(), 2);
    assert_eq!(table.edges, [(0, 1, 0), (0, 1, 1), (1, 0, 0)]);
    assert!(table.gates[0].source.contains("registration"));
}

#[test]
fn a_raw_world_cannot_reintroduce_an_unconditional_twin() {
    use crate::paths::{GraphBuilder, World};
    let mut builder = GraphBuilder::default();
    builder.add_node(HI);
    builder.add_node(LO);
    let free = link(LinkKind::Lift);
    let mut guarded = free.clone();
    guarded.needs = Some("control".into());
    let world = World::new(
        vec![std::sync::Arc::new(builder.finish(MAP))],
        &[free, guarded],
    );
    assert!(!world.is_placed(0));
    assert!(world.is_placed(1));
    assert_eq!(world.placed(), 1);
    assert!(world.unplaced_reasons[0].contains("duplicate"));
}

#[test]
fn a_deployed_ladder_requires_dismounting() {
    let g = Gate::transition(GateKind::Ladder, 12, HI, "fixture".into());
    let mut s = WorldState::observed();
    s.mounted = Some(true);
    assert!(g.open_in(&s));
    assert_eq!(g.action(MAP, LO, HI, &s).stance(&s), Some(DISMOUNT));
    s.mounted = Some(false);
    assert!(g.open_in(&s));
    assert_eq!(g.action(MAP, LO, HI, &s).phases[0].step, Step::Climb);
}

#[test]
fn observed_ladder_and_door_require_completion_and_city_variants_exclude_each_other() {
    for kind in [
        GateKind::Door,
        GateKind::Ladder,
        GateKind::Flood,
        GateKind::Event,
        GateKind::Scripted,
        GateKind::StateOn,
        GateKind::StateOff,
    ] {
        let mut g = Gate::transition(kind, 2, HI, "fixture".into());
        g.flags.push(100);
        assert_eq!(g.predicate(&WorldState::default()), Truth::Unknown);
        let mut world = WorldState::observed();
        assert_eq!(g.open_in(&world), kind == GateKind::StateOff);
        let a = g.action(MAP, HI, LO, &world);
        assert!(!a.phases.is_empty());
        world.flags.insert(100);
        assert_eq!(g.open_in(&world), kind != GateKind::StateOff);
    }
}

#[test]
fn route_to_remote_lever_stays_on_reachable_side_until_confirmed() {
    use crate::navigate::{Follower, Here, Target, explain_closed};
    use crate::paths::GraphBuilder;
    let mut b = GraphBuilder::default();
    let start = b.add_node([0., 0., 0.]);
    let near = b.add_node([6., 0., 0.]);
    let far = b.add_node([12., 0., 0.]);
    let lever = [0., 50., 0.];
    let control = b.add_node(lever);
    b.add_two_way(start, near);
    b.add_two_way(near, far);
    b.add_two_way(start, control);
    let mut g = Gate::transition(GateKind::Lever, 3, [9., 0., 0.], "lever".into());
    g.flags = vec![42];
    g.lever = Some(lever);
    b.set_gates(GateTable {
        gates: vec![g],
        edges: vec![(near, far, 0), (far, near, 0)],
        ..Default::default()
    });
    let raw = b.finish(MAP);
    let mut world = WorldState::observed();
    let graph = raw.with_state(&world).unwrap();
    let here = Here {
        map: MAP,
        at: [0.; 3],
        have_height: true,
    };
    let target = Target {
        route: "r".into(),
        waypoint: 1,
        name: "goal".into(),
        map: MAP,
        x: 12.,
        y: 0.,
        h: Some(0.),
        dungeon: None,
    };
    let mut info = Follower::default()
        .find(here, target, Some(&graph), None, 1)
        .clone();
    explain_closed(&mut info, &raw, &here, &world);
    assert_eq!(info.points.last(), Some(&lever));
    assert_eq!(info.blocked.unwrap().at, lever);
    world.flags.insert(42);
    assert!(raw.with_state(&world).is_none());
}

#[test]
#[ignore = "set CODEX_GATE_FIXTURE to a locally built paths directory"]
fn both_sides_of_every_fog_wall() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_GATE_FIXTURE").unwrap());
    let mut total = 0;
    let mut directions = 0;
    for map in MapName::ALL {
        let graph = crate::paths::Graph::from_bytes(
            &std::fs::read(dir.join(format!("{}.bin", map.as_str()))).unwrap(),
        )
        .unwrap();
        let t = graph.gates();
        let before = WorldState::observed();
        for (k, g) in t
            .gates
            .iter()
            .enumerate()
            .filter(|(_, g)| g.kind == GateKind::Boss)
        {
            total += 1;
            let mut after = before.clone();
            after.flags.extend(&g.flags);
            assert!(g.open_in(&after));
            for &(a, b, _) in t.edges.iter().filter(|e| e.2 as usize == k) {
                let (p, q) = (graph.position(a), graph.position(b));
                for (from, to) in [(p, q), (q, p)] {
                    directions += 1;
                    let action = g.action(map, from, to, &before);
                    assert_ne!(action.predicate, Truth::Yes);
                    if action.phases[0].step == Step::Enter {
                        assert_eq!(action.side, Side::Front);
                    }
                    assert_eq!(g.action(map, from, to, &after).phases[0].step, Step::Cross);
                }
            }
        }
    }
    assert!(total > 0 && directions >= total * 2);
    println!("checked {total} fog walls and {directions} directed probes before and after defeat");
}

fn locked_lift(locked: Locked) -> Gate {
    let mut g = Gate::transition(GateKind::Lift, 13, HI, "90005500".into());
    g.lift = Some(Box::new(Lift {
        platform: 12,
        position: 5,
        moving: 6,
        upper: Some(HI),
        lower: Some(LO),
        activation: Some(Activation {
            flag: 9,
            locked,
            text: String::new(),
        }),
        plate: false,
        step_off: None,
    }));
    g
}

#[test]
fn a_lift_is_closed_from_its_locked_stop_until_its_flag_is_on() {
    // Position flag on: the lift stands at the upper stop.
    let seen = |flags: &[u32]| {
        let mut w = WorldState::observed();
        w.flags.extend(flags);
        w
    };
    for (locked, down_closed, up_closed, says) in [
        (Locked::Upper, true, false, "Open it from below."),
        (Locked::Lower, false, true, "Open it from above."),
        (Locked::Both, true, true, "not active yet."),
    ] {
        let mut l = link(LinkKind::Lift);
        l.gate = Some(locked_lift(locked));
        assert!(l.gate.as_ref().unwrap().watched_flags().any(|f| f == 9));
        // Played: the lift stands at the stop the player leaves from.
        assert_eq!(l.available(false, &seen(&[5])), !down_closed);
        assert_eq!(l.available(true, &seen(&[])), !up_closed);
        assert!(l.available(false, &seen(&[5, 9])));
        assert!(l.available(true, &seen(&[9])));
        // Away and not active: no call from the locked stop.
        for (back, closed, state) in [(false, down_closed, &[][..]), (true, up_closed, &[5][..])] {
            let b = l.stop(back, &seen(state)).unwrap();
            assert_eq!(b.inactive, closed);
            let action = b.action.unwrap();
            if closed {
                assert!(b.says.ends_with(says), "{}", b.says);
                assert_eq!(action.phases[0].completion, Signal::AnyFlag(vec![9]));
                assert!(action.control.is_none());
            } else {
                assert_eq!(action.phases[0].step, Step::Call);
            }
        }
        // A planned world: the same directions, without the platform.
        let (off, on) = (WorldState::fresh(), WorldState::read([9], []));
        assert_eq!(l.available(false, &off), !down_closed);
        assert_eq!(l.available(true, &off), !up_closed);
        assert!(l.available(false, &on) && l.available(true, &on));
        // Nothing is claimed about a world that is not known.
        assert!(!l.inactive(false, &WorldState::default()));
    }
}

#[test]
fn an_older_files_lift_reads_without_activation() {
    let l: Lift =
        serde_json::from_str(r#"{"platform":1,"position":2,"moving":3,"upper":null,"lower":null}"#)
            .unwrap();
    assert!(l.activation.is_none());
    assert!(!l.inactive(true, &WorldState::fresh()));
    assert!(!serde_json::to_string(&l).unwrap().contains("activation"));
}

#[test]
fn the_route_goes_round_a_lift_that_is_not_active() {
    use crate::navigate::{Follower, Here, Target, explain_closed};
    // A floor at 40 m, one at 0 m; a locked lift near the start, a free
    // one 60 m on.
    let build = |second: bool| {
        let mut b = crate::paths::GraphBuilder::default();
        let start = b.add_node([0., 0., 40.]);
        let top = b.add_node([4., 0., 40.]);
        let bottom = b.add_node([6., 0., 0.]);
        let goal = b.add_node([12., 0., 0.]);
        let (far_top, far_bottom) = (b.add_node([60., 0., 40.]), b.add_node([62., 0., 0.]));
        b.add_two_way(start, top);
        b.add_two_way(top, bottom);
        b.add_two_way(bottom, goal);
        let mut gates = vec![locked_lift(Locked::Upper)];
        let mut edges = vec![(top, bottom, 0), (bottom, top, 0)];
        if second {
            b.add_two_way(start, far_top);
            b.add_two_way(far_top, far_bottom);
            b.add_two_way(far_bottom, goal);
            let mut free = locked_lift(Locked::Upper);
            free.id = 99;
            free.at = [60., 0., 40.];
            free.lift.as_mut().unwrap().activation = None;
            gates.push(free);
            edges.extend([(far_top, far_bottom, 1), (far_bottom, far_top, 1)]);
        }
        b.set_gates(GateTable {
            gates,
            edges,
            ..Default::default()
        });
        b.finish(MAP)
    };
    let path = |raw: &crate::paths::Graph, at: Point, x: f32, h: f32, world: &WorldState| {
        let here = Here {
            map: MAP,
            at,
            have_height: true,
        };
        let target = Target {
            route: "r".into(),
            waypoint: 1,
            name: "goal".into(),
            map: MAP,
            x,
            y: 0.,
            h: Some(h),
            dungeon: None,
        };
        let graph = raw.with_state(world);
        let mut info = Follower::default()
            .find(here, target, Some(graph.as_ref().unwrap_or(raw)), None, 1)
            .clone();
        explain_closed(&mut info, raw, &here, world);
        info
    };
    let (top, low) = ([0., 0., 40.], [12., 0., 0.]);
    let mut world = WorldState::observed();
    // Both lifts stand above. Off: to the free one.
    world.flags.insert(5);
    let both = build(true);
    let b = path(&both, top, 12., 0., &world).blocked.unwrap();
    assert_eq!((b.id, b.inactive), (99, false));
    // The only way: to the locked lift, and from where it opens.
    let one = build(false);
    let info = path(&one, top, 12., 0., &world);
    assert_eq!(info.points.last().unwrap()[0], 4.);
    let b = info.blocked.unwrap();
    assert_eq!((b.id, b.inactive), (13, true));
    assert!(b.says.contains("from below"));
    // From below the same lift is called, not closed.
    let b = path(&one, low, 0., 40., &world).blocked.unwrap();
    assert!(!b.inactive && b.action.unwrap().phases[0].step == Step::Call);
    // On: the near lift from above too.
    world.flags.insert(9);
    let b = path(&both, top, 12., 0., &world).blocked.unwrap();
    assert_eq!((b.id, b.inactive), (13, false));
    // A planned world walks round it, and through it once it is on.
    let off = path(&both, top, 12., 0., &WorldState::fresh());
    assert!(off.blocked.is_none() && off.length_m > 100.);
    let on = path(&both, top, 12., 0., &WorldState::read([9], []));
    assert!(on.blocked.is_none() && on.length_m < 60.);
}

#[test]
fn a_platform_standing_at_the_floor_is_walked_on() {
    let g = locked_lift(Locked::Upper);
    let (a, b) = ([0., 0., 40.5], [3., 0., 40.]);
    let mut w = WorldState::observed();
    assert!(!g.inactive(&w, &a, &b));
    assert!(!g.passable_closed(&w, &a, &b), "the lift is below");
    w.flags.insert(5);
    assert!(g.passable_closed(&w, &a, &b));
    assert!(!g.passable_closed(&w, &HI, &LO), "a ride is no walk");
    w.flags.insert(6);
    assert!(!g.passable_closed(&w, &a, &b), "it moves");
}

/// A shaft has points at neither stop. What counts is the stop the player
/// stands at, not whether the step goes up or down.
#[test]
fn a_step_into_the_shaft_belongs_to_the_nearer_stop() {
    let g = locked_lift(Locked::Lower);
    let w = WorldState::observed();
    let (pit, ledge) = ([3., 0., LO[2] - 40.], [3., 0., HI[2] - 7.]);
    assert!(g.inactive(&w, &LO, &pit) && g.inactive(&w, &LO, &HI));
    assert!(!g.inactive(&w, &ledge, &HI) && !g.inactive(&w, &HI, &LO));
}

/// Every lift of the built data that something switches on: closed from
/// its locked stop with the flag off, free both ways with it on.
#[test]
#[ignore = "set CODEX_LIFT_FIXTURE to a paths directory of plan 29 or later"]
fn the_gated_lifts_of_the_game() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_LIFT_FIXTURE").unwrap());
    let links: Vec<Link> =
        serde_json::from_slice(&std::fs::read(dir.join("links.json")).unwrap()).unwrap();
    let mut seen = std::collections::BTreeMap::new();
    for l in &links {
        let Some(lift) = l.gate.as_ref().and_then(|g| g.lift.as_ref()) else {
            continue;
        };
        let Some(a) = &lift.activation else { continue };
        for back in [false, true] {
            let upper = (l.from.at[2] > l.to.at[2]) != back;
            let mut w = WorldState::observed();
            if upper {
                w.flags.insert(lift.position);
            }
            let closed = match a.locked {
                Locked::Upper => upper,
                Locked::Lower => !upper,
                Locked::Both => true,
            };
            assert_eq!(l.available(back, &w), !closed, "{} off {back}", a.flag);
            if closed {
                assert_eq!(l.stop(back, &w).unwrap().says, a.says());
            }
            w.flags.insert(a.flag);
            assert!(l.available(back, &w), "{} on {back}", a.flag);
        }
        seen.insert(a.flag, (a.locked, a.says()));
    }
    for (flag, (locked, says)) in &seen {
        println!("{flag} {locked:?} {says}");
    }
    assert_eq!(seen.len(), 11);
}

/// New gate data must not switch off the measured landings and detours.
#[test]
#[ignore = "set CODEX_LIFT_FIXTURE to a stock paths directory of plan 29 or later"]
fn newer_gates_keep_the_surveys() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_LIFT_FIXTURE").unwrap());
    for map in MapName::ALL {
        let bytes = std::fs::read(dir.join(format!("{}.bin", map.as_str()))).unwrap();
        let mut g = crate::paths::Graph::from_bytes(&bytes).unwrap();
        crate::navigate::bind_drops(&mut g, &dir, &bytes);
        assert!(g.surveyed(), "{}", map.as_str());
    }
}

fn knows(flags: &[u32]) -> WorldState {
    let mut w = WorldState::observed();
    w.flags.extend(flags);
    w
}

#[test]
fn a_free_way_is_open_once_the_world_is_known_and_an_older_file_says_nothing() {
    for kind in [GateKind::Door, GateKind::Scripted, GateKind::Ladder] {
        let mut g = Gate::transition(kind, 13, HI, "mark".into());
        let json = serde_json::to_string(&g).unwrap();
        assert!(!json.contains("free"));
        let old: Gate = serde_json::from_str(&json).unwrap();
        assert!(!old.free);
        if kind != GateKind::Ladder {
            assert_eq!(old.predicate(&knows(&[])), Truth::Unknown);
            assert!(!old.open_in(&knows(&[])));
        }
        g.free = true;
        let back: Gate = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert!(back.free);
        for w in [knows(&[]), WorldState::fresh()] {
            assert_eq!(g.predicate(&w), Truth::Yes);
            assert!(g.open_in(&w));
        }
        // Nothing is claimed about a world that is not known.
        assert_eq!(g.predicate(&WorldState::default()), Truth::Unknown);
        assert!(!g.open_in(&WorldState::default()));
        let a = g.action(MapName::Overworld, HI, LO, &knows(&[]));
        assert!(!a.instruction().contains("closed"));
    }
}

#[test]
fn only_a_scripted_way_without_a_flag_may_be_closed() {
    let mut g = Gate::transition(GateKind::Scripted, 13, HI, "fog".into());
    assert!(g.says().starts_with("This way may be closed."));
    g.flags = vec![9];
    assert_eq!(g.says(), "This way is closed.");
    assert!(!g.open_in(&knows(&[])) && g.open_in(&knows(&[9])));
    for kind in [GateKind::Door, GateKind::Ladder, GateKind::Lift] {
        assert!(
            !Gate::transition(kind, 13, HI, String::new())
                .says()
                .contains("may be")
        );
    }
}

#[test]
fn a_sending_gate_is_used_when_it_is_free_or_its_flag_is_on() {
    let mut l = link(LinkKind::Portal);
    l.two_way = false;
    // Without data it is not used, and the stop says why.
    assert!(!l.available(false, &knows(&[])));
    let b = l.stop(false, &knows(&[])).unwrap();
    assert!(b.says.starts_with("This way may be closed."), "{}", b.says);
    let mut g = Gate::transition(GateKind::Event, 13, HI, "gate".into());
    g.free = true;
    l.gate = Some(g.clone());
    assert!(l.available(false, &knows(&[])) && l.available(false, &WorldState::fresh()));
    assert!(!l.available(false, &WorldState::default()));
    g.free = false;
    g.flags = vec![9];
    g.text = "This sending gate is not active yet.".into();
    l.gate = Some(g);
    for w in [knows(&[]), WorldState::fresh()] {
        assert!(!l.available(false, &w));
        assert_eq!(
            l.stop(false, &w).unwrap().says,
            "This sending gate is not active yet."
        );
    }
    assert!(l.available(false, &knows(&[9])));
    assert!(l.available(false, &WorldState::read([9], [])));
}

#[test]
fn a_plate_lift_is_called_by_walking_up_to_it() {
    let mut l = link(LinkKind::Lift);
    let mut g = locked_lift(Locked::Both);
    let lift = g.lift.as_mut().unwrap();
    lift.activation = None;
    lift.plate = true;
    l.gate = Some(g);
    // At the top: boarded from there, called from below.
    assert!(l.available(false, &knows(&[5])) && !l.available(true, &knows(&[5])));
    let b = l.stop(true, &knows(&[5])).unwrap();
    assert_eq!(b.says, "Walk up to the lift to call it");
    let a = b.action.unwrap();
    assert_eq!(a.control, Some(LO));
    assert_eq!(
        a.lift_away(-0.2),
        "The lift is away. Walk up to it at the lower stop (0 m)."
    );
    let mut lever = l.clone();
    lever.gate.as_mut().unwrap().lift.as_mut().unwrap().plate = false;
    let a = lever.stop(false, &knows(&[])).unwrap().action.unwrap();
    assert_eq!(
        a.lift_away(243.2),
        "The lift is away. Call it with the lever at the upper stop (243 m)."
    );
    // Below: the other way round.
    assert!(!l.available(false, &knows(&[])) && l.available(true, &knows(&[])));
}

/// The doors, fog walls, portals and lifts of the built data whose state
/// was read in stage 67, each in both of its states.
#[test]
#[ignore = "set CODEX_LIFT_FIXTURE to a paths directory of plan 30 or later"]
fn the_other_closable_ways_of_the_game() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_LIFT_FIXTURE").unwrap());
    let mut gates: BTreeMap<u32, Gate> = BTreeMap::new();
    let mut ladders = [0, 0];
    for map in ["overworld", "underground", "dlc"] {
        let bytes = std::fs::read(dir.join(format!("{map}.bin"))).unwrap();
        let graph = crate::paths::Graph::from_bytes(&bytes).unwrap();
        for g in &graph.gates().gates {
            if g.kind == GateKind::Ladder && g.flags.is_empty() {
                ladders[usize::from(g.free)] += 1;
            }
            gates.insert(g.id, g.clone());
        }
    }
    // Ladders that simply stand there, and those without an entity id: one
    // of the layouts and, since plan 32, the Academy's three by hand.
    assert_eq!(ladders[0], 4);
    assert!(ladders[1] >= 179, "{ladders:?}");
    for id in [30121150, 35001150, 35001701, 40021500, 43011681, 30191695] {
        assert!(gates[&id].free && gates[&id].open_in(&knows(&[])), "{id}");
    }
    for id in [2047441580, 2047441582, 2047451580] {
        assert!(
            gates[&id].kind == GateKind::Ladder && gates[&id].free,
            "{id}"
        );
    }
    for (id, flag) in [
        (30171540, 30170540),
        (35001500, 35000500),
        (35001501, 35000500),
        (2047441500, 2047448500),
        (2051451800, 2051450800),
        (2051451801, 2051450800),
    ] {
        let g = &gates[&id];
        assert!(
            !g.open_in(&knows(&[])) && g.open_in(&knows(&[flag])),
            "{id}"
        );
        assert!(g.says().contains("closed") || g.says().contains("boss"));
    }

    let links: Vec<Link> =
        serde_json::from_slice(&std::fs::read(dir.join("links.json")).unwrap()).unwrap();
    let of = |id: u32| links.iter().filter(move |l| l.entity == id);
    for id in [
        11051680, 12021203, 12021204, 12021205, 14001660, 34101600, 1036451620, 1037421610,
        1039421610, 1040521640, 1047381610, 1047561500, 1050561510,
    ] {
        assert!(
            of(id).count() > 0 && of(id).all(|l| l.available(false, &knows(&[]))),
            "{id}"
        );
    }
    for (id, flag) in [
        (11001692, 11000600),
        (1033461610, 1033460610),
        (2047441610, 2047440610),
        (1050361610, 9410),
        (1050361612, 9410),
        (1051361600, 9410),
        (18001840, 18000800),
        (34121840, 34120800),
        (34131840, 34130800),
        (1052381690, 76422),
    ] {
        assert!(of(id).count() > 0, "{id}");
        for l in of(id) {
            assert!(!l.available(false, &knows(&[])), "{id}");
            assert!(l.available(false, &knows(&[flag])), "{id}");
        }
    }
    // The gates of the quests keep their text and no state.
    for id in [1034511620, 1048571500] {
        assert!(
            of(id).all(|l| l.gate.is_none() && l.needs.is_some()),
            "{id}"
        );
    }
    let lifts = [
        11001531, 11001536, 16001525, 16001530, 21011520, 21011525, 21011530, 34101511, 34111526,
        34121516, 34131511, 34131516, 34131521, 34141516, 34151511,
    ];
    for id in lifts {
        for l in of(id) {
            let lift = l
                .gate
                .as_ref()
                .and_then(|g| g.lift.as_ref())
                .unwrap_or_else(|| panic!("{id}"));
            let down = l.from.at[2] > l.to.at[2];
            assert!(l.available(!down, &knows(&[lift.position])), "{id} top");
            assert!(!l.available(down, &knows(&[lift.position])), "{id} top");
            assert!(l.available(down, &knows(&[])), "{id} bottom");
            assert!(!l.available(!down, &knows(&[])), "{id} bottom");
        }
    }
}

/// The hidden walls of the built data, each in both of its states.
#[test]
#[ignore = "set CODEX_LIFT_FIXTURE to a paths directory of plan 30 or later"]
fn the_hidden_walls_of_the_game() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_LIFT_FIXTURE").unwrap());
    let mut quiet = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for map in ["overworld", "underground", "dlc"] {
        let bytes = std::fs::read(dir.join(format!("{map}.bin"))).unwrap();
        let graph = crate::paths::Graph::from_bytes(&bytes).unwrap();
        let t = graph.gates();
        for (k, g) in t.gates.iter().enumerate() {
            if g.kind != GateKind::Wall {
                continue;
            }
            assert!(seen.insert(g.id), "{} has one gate", g.id);
            assert!(g.front.is_some() && g.flags.len() == 1, "{}", g.id);
            assert_eq!(g.flags[0] + 1000, g.id);
            for (a, b, _) in t.edges.iter().filter(|e| e.2 as usize == k) {
                let (a, b) = (graph.position(*a), graph.position(*b));
                // A floor above it is another way.
                assert!(a[2].min(b[2]) < g.at[2] + 4.1, "{} {a:?} {b:?}", g.id);
                let line = [a, b];
                let hit = graph.standing_wall(None, &line, None, &knows(&[]));
                let (_, stop, blocked) = hit.expect("it stands");
                assert_eq!(blocked.says, "Hit this wall to open the way.");
                assert!(stop[0].is_finite());
            }
            assert!(g.open_in(&knows(&g.flags)) && !g.open_in(&knows(&[])));
            // Whole routes from one side to the other: the ground within
            // 30 m farthest from the wall on each side. Where walls stand
            // close together another one of them can come first.
            let mine: std::collections::HashSet<_> = t
                .edges
                .iter()
                .filter(|e| e.2 as usize == k)
                .flat_map(|e| [(e.0, e.1), (e.1, e.0)])
                .collect();
            let n = g.front.unwrap();
            let side = |p: crate::paths::Point| (p[0] - g.at[0]) * n[0] + (p[1] - g.at[1]) * n[1];
            let off = |from: u32| {
                let sign = side(graph.position(from)).signum();
                let (mut seen, mut now) = (std::collections::HashSet::from([from]), vec![from]);
                let mut best = graph.position(from);
                while let Some(u) = now.pop() {
                    for v in graph.edges(u) {
                        let p = graph.position(v);
                        if mine.contains(&(u, v))
                            || (p[0] - g.at[0]).hypot(p[1] - g.at[1]) > 30.
                            || (p[2] - g.at[2]).abs() > 8.
                            || !seen.insert(v)
                        {
                            continue;
                        }
                        now.push(v);
                        if side(p) * sign > side(best) * sign {
                            best = p;
                        }
                    }
                }
                best
            };
            let told = t.edges.iter().filter(|e| e.2 as usize == k).any(|e| {
                let (p, q) = (off(e.0), off(e.1));
                graph
                    .find(p, true, [q[0], q[1]], Some(q[2]))
                    .is_ok_and(|f| {
                        let hit = graph.standing_wall(Some(p), &f.points, Some(q), &knows(&[]));
                        let open =
                            graph.standing_wall(Some(p), &f.points, Some(q), &knows(&g.flags));
                        open.is_none_or(|w| w.2.id != g.id) && hit.is_some()
                    })
            });
            if !told {
                quiet.push(g.id);
            }
            assert!(!t.gates.iter().any(|o| o.id == g.id && o.kind != g.kind));
        }
    }
    println!("{} walls: {seen:?}", seen.len());
    println!("no route told through: {quiet:?}");
    // Three have a way round that is taken.
    assert!(quiet.len() <= 3, "{quiet:?}");
    // 46 were counted by hand, by the middle of each wall alone.
    assert!(seen.len() >= 44, "{}", seen.len());
    assert!(!seen.contains(&30031575), "it is never there");
}
