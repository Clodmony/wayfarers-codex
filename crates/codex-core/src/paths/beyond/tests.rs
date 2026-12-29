use std::sync::Arc;
use std::time::Duration;

use super::*;
use crate::guide::Grace;
use crate::navigate::{Follower, Graphs, Here, PathInfo, PlanPoint, Target, explain_ways, plan};
use crate::order::{Plan, Stop, Warps, from_graces, in_there, order_table, table_planned};
use crate::paths::{GraphBuilder, World};
use crate::plan::{KeyStops, Planner};

const OVER: MapName = MapName::Overworld;
const KEY: u32 = 8186;
const USED: u32 = 1034470610;
const WON: u32 = 19000800;
/// The Grafted Scion and a flower in the Chapel, and the Elden Beast.
const SCION: Point = [2775.6, 6649.8, 322.9];
const FLOWER: Point = [2847.1, 6600.3, 313.7];
const BEAST: Point = [4710.5, 4007.3, 367.5];

/// A walk of 100 m to the ground before each gate, and no way between them.
fn ground() -> Graph {
    let mut b = GraphBuilder::default();
    for a in AREAS {
        let n: Vec<u32> = (0..=10)
            .map(|i| b.add_node([a.ground[0] - 10. * i as f32, a.ground[1], a.ground[2]]))
            .collect();
        n.windows(2).for_each(|w| b.add_two_way(w[0], w[1]));
    }
    let mut g = b.finish(OVER);
    g.find_beyond();
    g
}

/// So far before gate `k`.
fn before(k: usize, m: f32) -> Point {
    let g = AREAS[k].ground;
    [g[0] - m, g[1], g[2]]
}

fn world(flags: &[u32], keys: u32) -> WorldState {
    let mut s = WorldState::observed();
    s.flags.extend(flags);
    s.count_item(KEY, keys);
    s
}

fn here(at: Point) -> Here {
    Here {
        map: OVER,
        at,
        have_height: true,
    }
}

fn target([x, y, h]: Point) -> Target {
    Target {
        map: OVER,
        x,
        y,
        h: Some(h),
        route: "r".into(),
        waypoint: 1,
        name: String::new(),
        dungeon: None,
    }
}

fn stop([x, y, h]: Point) -> Stop {
    Stop {
        map: OVER,
        x,
        y,
        h: Some(h),
        dungeon: None,
    }
}

/// The guide's way, with what the page asks after its search.
fn guide(raw: &Graph, from: Point, to: Point, state: &WorldState) -> PathInfo {
    let g = Arc::new(raw.with_state(state).unwrap_or_else(ground));
    let w = World::new(vec![g.clone()], &[]);
    let mut p = Follower::default()
        .find(here(from), target(to), Some(&g), Some(&w), 0)
        .clone();
    explain_ways(&mut p, Some(raw), || None, &here(from), state);
    p
}

fn ends_at(p: &PathInfo, k: usize) -> bool {
    let end = p.points.last();
    p.found && !p.ends_short && end.is_some_and(|e| dist3(e, &AREAS[k].ground) < 2.)
}

#[test]
fn the_way_to_the_chapel_ends_at_its_gate_and_says_what_it_takes() {
    let g = ground();
    for to in [SCION, FLOWER] {
        let p = guide(&g, before(0, 100.), to, &world(&[], 0));
        assert!(ends_at(&p, 0) && p.via.is_empty());
        assert!((p.length_m - 100.).abs() < 1.);
        let b = p.blocked.unwrap();
        assert_eq!(
            (b.id, b.says.as_str()),
            (1034471610, "Needs an Imbued Sword Key")
        );
        assert_eq!((b.item, b.item_held), (Some(KEY), Some(false)));
        assert_eq!(b.at, AREAS[0].gate);
        // The place itself is still what is asked for.
        assert_eq!([p.target.x, p.target.y], [to[0], to[1]]);
        assert!(p.ends_off_m.is_none() && p.entrance.is_none());
        // The key in hand, or used up here before.
        for state in [world(&[], 1), world(&[USED], 0)] {
            let p = guide(&g, before(0, 100.), to, &state);
            assert!(ends_at(&p, 0) && p.blocked.is_none() && !p.no_way_in);
            assert_eq!(p.via.len(), 1);
            let said = p.via[0].name.as_deref();
            assert_eq!(
                (p.via[0].kind, said),
                ("portal", Some("Use the sending gate."))
            );
            assert_eq!(p.via[0].from.at, AREAS[0].gate);
        }
    }
}

#[test]
fn the_way_to_the_last_fight_is_there_until_it_is_won() {
    let g = ground();
    for to in [BEAST, [4677.8, 3927.6, 1189.9]] {
        let p = guide(&g, before(1, 60.), to, &world(&[], 0));
        assert!(ends_at(&p, 1) && p.blocked.is_none());
        assert_eq!((p.via[0].kind, p.via[0].from.at), ("warp", AREAS[1].gate));
        let p = guide(&g, before(1, 60.), to, &world(&[WON], 0));
        assert!(!p.found && p.via.is_empty() && p.blocked.is_none());
    }
}

#[test]
fn who_stands_in_there_is_led_nowhere_else() {
    let g = ground();
    for state in [world(&[], 0), world(&[], 1), world(&[USED], 0)] {
        for to in [FLOWER, before(0, 50.)] {
            let p = guide(&g, SCION, to, &state);
            assert!(!p.found && p.via.is_empty() && p.blocked.is_none(), "{p:?}");
        }
        assert!(!guide(&g, [4679., 3939., 1189.8], BEAST, &state).found);
    }
    // Nor to a grace beside the gate.
    assert!(in_there(Some(here(SCION)), &stop(FLOWER)));
    assert!(!in_there(Some(here(before(0, 9.))), &stop(FLOWER)));
    assert!(!in_there(Some(here(SCION)), &stop(BEAST)));
}

#[test]
fn ground_in_there_or_none_before_the_gate_leaves_it_alone() {
    let made = |more: Point, gate: bool| {
        let mut b = GraphBuilder::default();
        let a = b.add_node(more);
        let c = b.add_node(if gate { AREAS[0].ground } else { [0.; 3] });
        b.add_two_way(a, c);
        let mut g = b.finish(OVER);
        g.find_beyond();
        g.beyond().len()
    };
    assert_eq!(made([1500., 4567., 359.], true), 1);
    assert_eq!(made(SCION, true), 0);
    assert_eq!(made([1500., 4567., 359.], false), 0);
}

#[test]
fn a_planned_leg_ends_at_the_gate_and_the_next_one_starts_there() {
    let g = Arc::new(ground().with_state(&world(&[USED], 0)).unwrap());
    let point = |p: Point| PlanPoint {
        map: OVER,
        at: [p[0], p[1]],
        h: Some(p[2]),
        dungeon: None,
    };
    let stops = [before(0, 80.), SCION, FLOWER, before(0, 30.)].map(point);
    let legs = plan(&mut |_| Some(g.clone()), None, &stops);
    assert_eq!(legs.len(), 3);
    assert!(legs[0].found && !legs[0].ends_short);
    assert_eq!(legs[0].then.as_ref().unwrap().kind, "portal");
    assert_eq!(legs[0].goal, [AREAS[0].gate[0], AREAS[0].gate[1]]);
    // In there nothing is known, as before.
    assert!(!legs[1].found && legs[1].then.is_none());
    assert!(legs[2].found && (legs[2].length_m - 30.).abs() < 1.);
}

/// The order of `stops` in `live`, as the page asks for it.
fn ordered(stops: &[Stop], live: WorldState, key_at: Option<usize>) -> crate::order::Ordered {
    let raw = Arc::new(ground());
    let planner = Planner::new(vec![raw.clone()], vec![]);
    let g = Arc::new(raw.with_state(&live).unwrap());
    let w = World::new(vec![g.clone()], &[]);
    let now = planner.now(&live);
    let keys: Vec<KeyStops> = (key_at.into_iter())
        .map(|i| KeyStops {
            item: KEY,
            stops: vec![i],
        })
        .collect();
    let world_in = |s: &WorldState| Some(planner.world_in(s));
    let plan = Plan {
        world_in: &world_in,
        all: planner.all(&now),
        unlocks: planner.unlocks(&now, &[], &keys),
        now: now.clone(),
        live,
    };
    let from = Some(here(before(0, 100.)));
    let mut get = |_| Some(g.clone());
    let t = table_planned(
        &mut get,
        Some(&w),
        from,
        stops,
        &Warps::default(),
        Some(&plan),
    );
    let mut o = order_table(&t, stops, 0, Duration::from_secs(5));
    crate::order::explain_closed(&mut o, &mut |_| Some(raw.clone()), from, stops, &now);
    o
}

#[test]
fn the_best_order_takes_the_chapel_like_any_place() {
    let stops = [SCION, before(0, 60.), FLOWER, before(0, 20.)].map(stop);
    for live in [world(&[USED], 0), world(&[], 1)] {
        let o = ordered(&stops, live, None);
        assert!(o.unreachable.is_empty(), "{o:?}");
        assert_eq!(o.unknown_legs, 0);
        // Both places of the Chapel in one go, not from each other by the gate.
        let at = |i| o.order.iter().position(|&x| x == i).unwrap();
        assert_eq!(at(0).abs_diff(at(2)), 1, "{o:?}");
        assert_eq!(o.order[0], 1);
    }
    // Shut: last, with what it takes.
    let o = ordered(&stops, world(&[], 0), None);
    assert_eq!(o.unreachable.len(), 2);
    for u in &o.unreachable {
        assert_eq!(u.reason, "closed");
        assert_eq!(u.closed.as_ref().unwrap().says, "Needs an Imbued Sword Key");
    }
    // The key is one of the stops: after it.
    let o = ordered(&stops, world(&[], 0), Some(3));
    assert!(o.unreachable.is_empty(), "{o:?}");
    let at = |i| o.order.iter().position(|&x| x == i).unwrap();
    assert!(at(0) > at(3) && at(2) > at(3), "{o:?}");
    // The last fight, won.
    let won = ordered(&[before(0, 60.), BEAST].map(stop), world(&[WON], 0), None);
    assert_eq!(won.unreachable.len(), 1);
    assert_ne!(won.unreachable[0].reason, "closed");
}

#[test]
fn travel_goes_to_the_grace_nearest_the_gate() {
    let planner = Planner::new(vec![Arc::new(ground())], vec![]);
    let grace = |id, [x, y, h]: Point| Grace {
        id,
        name: None,
        map: OVER,
        x,
        y,
        h: Some(h),
        text_id: 0,
        discovered: true,
    };
    let graces = [
        grace(1, before(0, 90.)),
        grace(2, before(0, 40.)),
        grace(3, before(1, 70.)),
    ];
    let to = |state: &WorldState, p| {
        let now = planner.now(state);
        from_graces(&planner, &now, &stop(p), &graces, None)
    };
    for (state, shut) in [
        (world(&[], 0), true),
        (world(&[], 1), false),
        (world(&[USED], 0), false),
    ] {
        let f = to(&state, SCION).unwrap();
        assert_eq!((f.best.grace, f.shut), (2, shut));
        assert!((f.best.m - 40.).abs() < 1.);
        assert_eq!(to(&state, BEAST).unwrap().best.grace, 3);
    }
    assert!(to(&world(&[WON], 0), BEAST).is_none());
}

/// The ten places on the stock maps, from the graces before their gates, and
/// the seven other boss places, which this rule must leave alone.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_ten_places_lead_to_their_gates_on_the_stock_map() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_CARIA_PATHS").unwrap());
    let mut graphs = Graphs::default();
    graphs.set_dir(Some(dir));
    let raw = graphs.raw(OVER, &|_| ()).unwrap();
    // With their ground in the table the rides lead on from the same gates.
    let ground = raw.beyond().is_empty();
    assert!(ground || raw.beyond().len() == AREAS.len());
    let chapel = [
        SCION,
        [2795.8, 6788.8, 340.9],
        [2776.6, 6769.7, 345.1],
        [2777.0, 6788.1, 347.1],
        FLOWER,
        [2812.9, 6644.3, 319.4],
    ];
    let mut walk = |state: &WorldState, from: Point, to: Point| {
        graphs.set_state(state.clone());
        let w = graphs.world(&|_| ()).unwrap();
        let all = graphs
            .world_all(&|_| ())
            .map(|w| (w, graphs.links().to_vec()));
        let mut p = Follower::default()
            .find(here(from), target(to), w.graph_at(OVER), Some(&w), 0)
            .clone();
        explain_ways(&mut p, Some(&raw), || all, &here(from), state);
        p
    };
    let belfries = [1471.3, 4582.0, 378.5];
    for to in chapel {
        let p = walk(&world(&[], 0), belfries, to);
        assert!(ends_at(&p, 0), "{to:?} {p:?}");
        assert_eq!(p.blocked.unwrap().says, "Needs an Imbued Sword Key");
        assert!((60. ..200.).contains(&p.length_m));
        if ground {
            // As at the other waygates of the place.
            let p = walk(&world(&[], 1), belfries, to);
            let says = p.blocked.as_ref().map(|b| b.says.as_str());
            assert!(ends_at(&p, 0));
            assert_eq!(says, Some("Use the key to activate the waygate"));
            // Behind the gate his own fog holds the way to him while he lives.
            if to == SCION {
                let p = walk(&world(&[USED], 0), belfries, to);
                assert_eq!(p.blocked.map(|b| b.id), Some(10011801));
            }
        }
        let used = world(&[USED, 60210, 10010800], 0);
        for state in &[world(&[], 1), used][usize::from(ground)..] {
            let p = walk(state, belfries, to);
            let through = ends_at(&p, 0) && p.blocked.is_none() && p.via.len() == 1;
            assert!(
                through,
                "{to:?} {:?} {:?} {:?}",
                p.points.last(),
                p.blocked,
                p.via
            );
        }
    }
    // The throne room is there in the capital of ash only, and its own boss
    // comes first.
    let throne = [4533.9, 3736.6, 1152.6];
    let (ash, beaten) = (300, 11050800);
    for to in [BEAST, [4677.8, 3927.6, 1189.9]] {
        let p = walk(&world(&[ash], 0), throne, to);
        // Of his two fogs the one on the way out to the last fight, once the
        // way goes on behind it.
        let fog = if ground { 11051801 } else { 11051800 };
        assert_eq!(p.blocked.map(|b| b.id), Some(fog));
        let p = walk(&world(&[ash, beaten], 0), throne, to);
        eprintln!("throne: {} m, {:?} {:?}", p.length_m, p.blocked, p.via);
        // The second arena comes after the first fight.
        let on = (ground && to == BEAST).then_some(19002812);
        assert!(p.found && p.via.len() == 1 && p.blocked.map(|b| b.id) == on);
        let end = p.points.last().unwrap();
        assert!(dist3(end, &AREAS[1].ground) < 2. || dist3(end, &AREAS[1].gate) < 2.);
        assert!(!walk(&world(&[ash, beaten, WON], 0), throne, to).found);
    }
    for at in [
        [1878.6, 4821.0, -528.2],
        [5081.1, 3647.4, 712.0],
        [5046.5, 3677.7, 712.2],
    ] {
        assert!(raw.beyond_at([at[0], at[1]], Some(at[2])).is_none());
    }
}

/// Inside both places the ways go on, on the ground job I2 handed over as rows
/// (`overworld-058i2.legs`). Fails on a table without them.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_ways_go_on_inside_the_chapel_and_the_last_fight() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_CARIA_PATHS").unwrap());
    let mut graphs = Graphs::default();
    graphs.set_dir(Some(dir));
    let raw = graphs.raw(OVER, &|_| ()).unwrap();
    assert!(raw.beyond().is_empty(), "the rows are not in the table");
    let mut walk = |flags: &[u32], from: Point, to: Point| {
        graphs.set_state(world(flags, 0));
        let w = graphs.world(&|_| ()).unwrap();
        Follower::default()
            .find(here(from), target(to), w.graph_at(OVER), Some(&w), 0)
            .clone()
    };
    let arrives = |p: &PathInfo, to: Point| {
        let end = p.points.last().is_some_and(|e| dist3(e, &to) < 2.);
        p.found && !p.ends_short && p.via.is_empty() && end
    };
    // The Chapel, from where its gate lets out: every place, the building
    // behind its two doors too, and back.
    let landing = AREAS[0].lands;
    let beaten = [60210, 10010800];
    let places = [
        SCION,
        [2795.8, 6788.8, 340.9],
        [2776.6, 6769.7, 345.1],
        [2777.0, 6788.1, 347.1],
        FLOWER,
        [2812.9, 6644.3, 319.4],
    ];
    for to in places {
        let p = walk(&beaten, landing, to);
        assert!(arrives(&p, to), "{to:?} {:?}", p.points.last());
        assert!(
            arrives(&walk(&beaten, to, landing), landing),
            "back from {to:?}"
        );
    }
    // His fog holds the way while he lives, and the flower before it is free.
    assert!(!walk(&[60210], landing, SCION).found && walk(&[], landing, FLOWER).found);
    // Nothing leads out on foot: only travel does.
    assert!(!walk(&[USED], landing, [1471.3, 4582.0, 378.5]).found);
    // The last fight: to its grace, on to the second arena, and up again.
    let (first, second) = (AREAS[1].lands, [4702.6, 3991.2, 367.5]);
    let grace = [4677.8, 3927.6, 1189.9];
    assert!(arrives(&walk(&[], first, grace), grace));
    assert!(!walk(&[], first, BEAST).found);
    let on = walk(&[19000802], first, BEAST);
    assert_eq!((on.found, on.via.len(), on.via[0].kind), (true, 1, "warp"));
    assert!(arrives(&walk(&[19000802], second, BEAST), BEAST));
    assert!(!walk(&[19000802, WON], first, BEAST).found);
    assert!(walk(&[19000802, WON], second, grace).found);
}

/// Bosses whose marker stands where nobody can: the Dragonkin Soldier of
/// Nokstella's holds only his health bar, Messmer's lies inside the altar.
/// Needs the moved ends of `ends-058i2.tsv`.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_ways_to_two_bosses_end_on_the_ground_they_are_fought_on() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_CARIA_PATHS").unwrap());
    let mut graphs = Graphs::default();
    graphs.set_dir(Some(dir));
    let mut walk = |map: MapName, flags: &[u32], from: Point, to: Point| {
        let raw = graphs.raw(map, &|_| ()).unwrap();
        let state = world(flags, 0);
        graphs.set_state(state.clone());
        let w = graphs.world(&|_| ()).unwrap();
        let all = graphs
            .world_all(&|_| ())
            .map(|w| (w, graphs.links().to_vec()));
        let at = Here { map, ..here(from) };
        let to = Target { map, ..target(to) };
        let mut p = Follower::default()
            .find(at, to, w.graph_at(map), Some(&w), 0)
            .clone();
        explain_ways(&mut p, Some(&raw), || all, &at, &state);
        p
    };
    let ends = |p: &PathInfo, at: Point| {
        let end = p.points.last().unwrap();
        assert!(p.found && !p.ends_short && dist3(end, &at) < 1., "{end:?}");
    };
    let (under, dragonkin) = (MapName::Underground, [2326.5, 4452.3, 43.9]);
    // From the waterfall basin: through his fog, and to him once he is dead.
    let basin = [2132.7, 4383.6, -12.1];
    let p = walk(under, &[], basin, dragonkin);
    assert_eq!(p.blocked.map(|b| b.id), Some(12011800));
    assert!(walk(under, &[12010800], basin, dragonkin).blocked.is_none());
    let fog = [2286.75, 4487.25, 43.89];
    ends(
        &walk(under, &[12010800], fog, dragonkin),
        [2230.75, 4422.75, 43.66],
    );
    // From the grace in Messmer's own hall.
    let (hall, messmer) = ([5384.2, 4270.8, 782.8], [5375.8, 4239.8, 782.8]);
    let p = walk(MapName::Dlc, &[], hall, messmer);
    ends(&p, [5383.25, 4251.25, 783.01]);
}

/// Best order and the travel hint take these places as before, with their
/// ground in the table too.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn travel_and_order_know_the_way_in_on_the_joined_table() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_CARIA_PATHS").unwrap());
    let mut graphs = Graphs::default();
    graphs.set_dir(Some(dir));
    let raw = graphs.raw(OVER, &|_| ()).unwrap();
    assert!(raw.beyond().is_empty(), "the rows are not in the table");
    let planner = Planner::new(vec![raw.clone()], graphs.links().to_vec());
    let grace = |id, [x, y, h]: Point| Grace {
        id,
        name: None,
        map: OVER,
        x,
        y,
        h: Some(h),
        text_id: 0,
        discovered: true,
    };
    let (belfries, throne) = ([1471.3, 4582.0, 378.5], [4533.9, 3736.6, 1152.6]);
    let graces = [grace(1, belfries), grace(2, throne)];
    let ash = [300, 11050800];
    let won = [300, 11050800, WON];
    for (state, to, want) in [
        (world(&[], 0), SCION, Some((1, true))),
        // As at the other waygates: shut until the key in hand is used.
        (world(&[], 1), SCION, Some((1, true))),
        // Then his own fog, as at every boss.
        (world(&[USED], 0), SCION, Some((1, true))),
        (world(&[USED], 0), FLOWER, Some((1, false))),
        (world(&[USED, 10010800], 0), SCION, Some((1, false))),
        (
            world(&[USED, 60210, 10010800], 0),
            [2777.0, 6788.1, 347.1],
            Some((1, false)),
        ),
        (world(&ash, 0), BEAST, Some((2, false))),
        (world(&won, 0), BEAST, None),
    ] {
        let now = planner.now(&state);
        let f = from_graces(&planner, &now, &stop(to), &graces, None);
        assert_eq!(f.map(|f| (f.best.grace, f.shut)), want, "{to:?}");
    }
}
