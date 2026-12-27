use super::*;
use crate::navigate::{Follower, Graphs, PathInfo, Target, explain_ways, say_where, stop_at_wall};
use crate::ways::GateKind;

const SAINTED: u32 = 30081540;
const GIANT: u32 = 30171540;

fn with(flags: &[u32], met: &[u32]) -> WorldState {
    let mut s = WorldState::observed();
    s.flags.extend(flags);
    s.met = met.to_vec();
    s
}

#[test]
fn the_words_fit_the_bar() {
    let own = [TO_ENEMY, LURE, KILL, KILL_HERE, TO_LIFT, SEND_LIFT];
    for s in own.into_iter().chain(deeds::words()) {
        assert!(s.len() <= 47 && !s.contains("lever"), "{s}");
    }
}

#[test]
fn a_shadow_is_met_then_lured_then_killed() {
    let says = |gate, flags: &[u32], met: &[u32]| {
        let l = of(gate).unwrap().leg(&with(flags, met));
        (l.to, l.go, l.says)
    };
    let sainted = of(SAINTED).unwrap();
    let (enemy, first) = (sainted.enemy, sainted.circle);
    let solid = sainted.solid;
    assert_eq!(says(SAINTED, &[], &[]), (enemy, TO_ENEMY, LURE));
    assert_eq!(says(SAINTED, &[], &[SAINTED]), (first, LURE, KILL_HERE));
    assert_eq!(
        says(SAINTED, &[solid], &[SAINTED]),
        (first, KILL, KILL_HERE)
    );
    // Back at its place after a rest, and still solid.
    assert_eq!(says(SAINTED, &[solid], &[]), (enemy, TO_ENEMY, KILL));
    // The other grave's circle is not there until the lift is up.
    let giant = of(GIANT).unwrap();
    let (enemy, lift, circle) = (giant.enemy, giant.lift.unwrap().1, giant.lift.unwrap().0);
    for met in [&[][..], &[GIANT]] {
        assert_eq!(says(GIANT, &[], met), (lift, TO_LIFT, SEND_LIFT));
    }
    assert_eq!(says(GIANT, &[circle], &[]), (enemy, TO_ENEMY, LURE));
    let led = (giant.circle, LURE, KILL_HERE);
    assert_eq!(says(GIANT, &[circle], &[GIANT]), led);
}

/// A route followed as the running mod does it.
struct Run {
    graphs: Graphs,
    map: MapName,
    met: Met,
    to: Point,
    state: WorldState,
}

impl Run {
    fn to(to: Point, flags: &[u32]) -> Run {
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let state = with(flags, &[]);
        graphs.set_state(state.clone());
        let met = Met::default();
        Run {
            graphs,
            map: MapName::Overworld,
            met,
            to,
            state,
        }
    }

    fn set(&mut self, flags: &[u32]) {
        self.state = with(flags, &[]);
        self.graphs.set_state(self.state.clone());
    }

    fn find(&mut self, at: Point) -> PathInfo {
        let (map, g) = (self.map, &mut self.graphs);
        let here = Here {
            map,
            at,
            have_height: true,
        };
        let target = Target {
            route: String::new(),
            waypoint: 0,
            name: String::new(),
            map,
            x: self.to[0],
            y: self.to[1],
            h: Some(self.to[2]),
            dungeon: None,
        };
        let graph = g.get(map, &|_| {}).unwrap();
        let world = g.world(&|_| {}).unwrap();
        let mut state = self.state.clone();
        state.met = self.met.gates().to_vec();
        let mut p = Follower::default()
            .find(here, target, Some(&graph), Some(&world), 0)
            .clone();
        let raw = g.raw(map, &|_| {}).unwrap();
        let all = g.world_all(&|_| {}).map(|w| (w, g.links().to_vec()));
        explain_ways(&mut p, Some(&raw), || all, &here, &state);
        stop_at_wall(&mut p, &raw, &here, &state);
        say_where(&mut p, Some(&raw), &here, &state);
        p
    }

    /// The way from here, looked for again when the enemy is met or lost.
    fn at(&mut self, at: Point) -> PathInfo {
        let p = self.find(at);
        let here = Here {
            map: self.map,
            at,
            have_height: true,
        };
        if self.met.step(&here, p.blocked.as_ref()) {
            return self.find(at);
        }
        p
    }
}

fn end(p: &PathInfo) -> Point {
    let last = p.parts.last().map_or(&p.points, |q| &q.points);
    *last.last().unwrap()
}

#[track_caller]
fn leads_to(p: &PathInfo, gate: u32, to: Point, go: &str, says: &str) {
    let b = p.blocked.as_ref().unwrap_or_else(|| panic!("open: {p:?}"));
    assert_eq!((b.id, b.at), (gate, to), "{}", b.says);
    assert_eq!(
        (b.text(Some(50.)), b.text(Some(5.))),
        (go.into(), says.into())
    );
    let e = end(p);
    assert!(
        apart(&e, &to) <= NEAR_M && (e[2] - to[2]).abs() <= 2.0,
        "{e:?}"
    );
}

/// The door is behind the player: only the boss's own fog is left.
#[track_caller]
fn at_the_fog(p: &PathInfo) {
    let b = p.blocked.as_ref().map(|b| (b.id, b.kind));
    assert_eq!(b, Some((30081800, GateKind::Boss)));
    let e = end(p);
    assert!(apart(&e, &[3502.75, 3182.75, 742.5]) <= 5.0, "{e:?}");
}

const SAINTED_GRACE: Point = [3226.0, 3212.5, 801.8];
const SAINTED_BOSS: Point = [3530.9, 3197.0, 742.4];
/// The lever gate in the middle of the grave, open once the player is by it.
const SAINTED_GATE: u32 = 30080542;

#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_shadow_of_sainted_heros_grave() {
    let d = of(SAINTED).unwrap();
    let (enemy, circle) = (d.enemy, d.circle);
    let mut run = Run::to(SAINTED_BOSS, &[SAINTED_GATE]);
    leads_to(&run.at(SAINTED_GRACE), SAINTED, enemy, TO_ENEMY, LURE);
    assert!(run.met.gates().is_empty());
    leads_to(&run.at(enemy), SAINTED, circle, LURE, KILL_HERE);
    // The whole way to the circle, and not back in the middle of it.
    let way = run.find(enemy).points;
    for p in way {
        leads_to(&run.at(p), SAINTED, circle, LURE, KILL_HERE);
    }
    run.set(&[SAINTED_GATE, d.solid]);
    leads_to(&run.at(circle), SAINTED, circle, KILL, KILL_HERE);
    // Dead: on through the door.
    run.set(&[SAINTED_GATE, d.solid, 30080540]);
    for from in [circle, SAINTED_GRACE] {
        let p = run.at(from);
        at_the_fog(&p);
    }
    // Back at the grace the enemy is where it was.
    run.set(&[SAINTED_GATE]);
    leads_to(&run.at(SAINTED_GRACE), SAINTED, enemy, TO_ENEMY, LURE);
}

/// A player's own way through the grave (24 Dec): to the shadow, to the
/// circle it was killed in, through the door.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn a_walk_from_the_shadow_to_its_circle() {
    let d = of(SAINTED).unwrap();
    let (enemy, circle) = (d.enemy, d.circle);
    let mut run = Run::to(SAINTED_BOSS, &[SAINTED_GATE]);
    for at in [
        [3418.5, 3193.2, 772.0],
        [3399.0, 3190.6, 772.0],
        [3380.7, 3190.0, 772.0],
        [3363.4, 3186.7, 777.1],
        [3344.9, 3187.3, 777.1],
    ] {
        leads_to(&run.at(at), SAINTED, enemy, TO_ENEMY, LURE);
    }
    for at in [
        [3337.0, 3188.0, 777.0],
        [3354.2, 3186.4, 777.0],
        [3373.2, 3188.4, 772.8],
        [3384.4, 3180.9, 772.2],
        [3386.3, 3169.8, 762.1],
        [3382.1, 3187.6, 762.1],
        [3379.9, 3217.0, 763.0],
        [3377.0, 3244.7, 766.9],
        [3371.9, 3263.6, 766.8],
    ] {
        leads_to(&run.at(at), SAINTED, circle, LURE, KILL_HERE);
    }
    run.set(&[SAINTED_GATE, d.solid, 30080540]);
    for at in [
        [3374.4, 3254.0, 766.8],
        [3380.8, 3208.7, 762.1],
        [3399.6, 3171.3, 762.1],
        [3427.9, 3172.9, 762.5],
        [3481.9, 3180.2, 746.8],
    ] {
        at_the_fog(&run.at(at));
    }
}

#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_troll_of_giant_conquering_heros_grave() {
    // Lift 30171515 is up with the first; the second opens the lever gate
    // between it and the troll.
    const UP: u32 = 30170515;
    const GATE: u32 = 30170542;
    let d = of(GIANT).unwrap();
    let (enemy, (there, lift)) = (d.enemy, d.lift.unwrap());
    let grace = [5641.4, 2824.0, 1511.8];
    let mut run = Run::to([5725.0, 2980.0, 1452.1], &[GATE, UP, there]);
    leads_to(&run.at(grace), GIANT, enemy, TO_ENEMY, LURE);
    // Ridden down, the lift takes the circle away.
    run.set(&[GATE, 30170522]);
    let below = [5562.9, 2971.2, 1476.9];
    leads_to(&run.at(below), GIANT, lift, TO_LIFT, SEND_LIFT);
    run.set(&[GATE, UP, there]);
    leads_to(&run.at(below), GIANT, enemy, TO_ENEMY, LURE);
    leads_to(&run.at(enemy), GIANT, d.circle, LURE, KILL_HERE);
    for p in run.find(enemy).points {
        leads_to(&run.at(p), GIANT, d.circle, LURE, KILL_HERE);
    }
    run.set(&[GATE, UP, there, d.solid, 30170540]);
    let p = run.at(d.circle);
    assert!(p.found && p.blocked.is_none(), "{:?}", p.blocked);
}

/// The door of a tower opens for a player on its balcony (event 1052572210).
/// The way in leads over the bridge to that balcony while the door is shut.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_way_into_a_tower_passes_the_spot_that_opens_it() {
    let spot = [6340.1, 1968.4, 1683.8];
    let (outside, inside) = ([6382.75, 1982.75, 1680.95], [6380.25, 1982.75, 1680.97]);
    let mut run = Run::to(inside, &[]);
    let p = run.at(outside);
    assert!(p.found && p.blocked.is_none(), "{:?}", p.blocked);
    let near = p.points.iter().map(|q| apart(q, &spot)).fold(99., f32::min);
    assert!(near <= 3.0, "{near}");
    assert_eq!(p.shorter_closed.map(|b| b.id), Some(1052571210));
    run.set(&[1052570210]);
    assert!(run.at(outside).length_m < 5.0);
}

/// From `from` to `to`, everything on the way done one after the other: the
/// way leads to each spot, never twice, and with the door's flag on through
/// the door. The order the flags come in, and the ways' lengths.
fn done_in_turn(map: MapName, from: Point, to: Point, gate: u32, open: u32) -> Vec<(u32, f32)> {
    let mut run = Run::to(to, &[]);
    run.map = map;
    let (mut at, mut flags, mut order) = (from, vec![], vec![]);
    loop {
        let p = run.at(at);
        let b = p.blocked.as_ref().unwrap_or_else(|| panic!("open: {p:?}"));
        assert_eq!(b.id, gate, "{}", b.says);
        let Some(flag) = deeds::flag_at(gate, &b.at) else {
            break;
        };
        assert!(!flags.contains(&flag), "{flag} again");
        assert!(b.named.is_none() && b.text(Some(50.)) != b.text(Some(5.)));
        at = end(&p);
        assert!(apart(&at, &b.at) <= 4.0 && (at[2] - b.at[2]).abs() <= 2.0);
        flags.push(flag);
        order.push((flag, p.length_m));
        if flag == open {
            break;
        }
        run.set(&flags);
    }
    flags.push(open);
    run.set(&flags);
    let p = run.at(at);
    assert_ne!(p.blocked.as_ref().map(|b| b.id), Some(gate));
    println!("{gate}: {order:?}, then {:.0} m", p.length_m);
    order
}

/// The way from a grace to a tower: how many things it leads to, the first
/// ones in their order. A better network may add to them.
#[track_caller]
fn tower(from: Point, to: Point, gate: u32, open: u32, count: usize, first: &[u32]) {
    let o = done_in_turn(MapName::Overworld, from, to, gate, open);
    let flags: Vec<u32> = o.iter().map(|f| f.0).collect();
    assert_eq!(flags.len(), count);
    assert!(flags.starts_with(first), "{flags:?}");
}

/// The message, then three beasts.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_beasts_of_testus_rise() {
    let from = [1740.7, 4434.6, 240.1];
    tower(from, TESTU, 1035471210, 1035470215, 4, &[1035472211]);
}

#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_beasts_of_the_rise_on_the_peninsula() {
    let from = [4413.9, 8004.5, 72.4];
    tower(from, LENNE, 1045331620, 1045330205, 4, &[1045332621]);
}

/// The message and the one beast a way is known to.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn a_great_beast_of_chelonas_rise() {
    let from = [1437.0, 6221.7, 236.0];
    tower(from, CHELONA, 1033401610, 1033400615, 2, &[1034432616]);
}

#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_imps_of_albinauric_rise() {
    let from = [5399.5, 2326.2, 1266.9];
    tower(from, IMP_RISE, 1050561250, 1050560250, 1, &[]);
}

/// The message, the evergaol, and its four flames.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_flames_of_ordina() {
    let from = [5278.6, 1955.7, 1285.9];
    let first = [1048570310, 1048572309];
    tower(from, ORDINA, 1048571350, 1048570350, 6, &first);
}

const TESTU: Point = [1833.0, 4405.0, 259.6];
const LENNE: Point = [4413.8, 8120.0, 94.8];
const CHELONA: Point = [1407.0, 6243.0, 239.8];
const IMP_RISE: Point = [5652.0, 2260.0, 1326.9];
const ORDINA: Point = [5341.5, 1853.0, 1310.7];

/// The remains carry the player on once every pillar near them is lit.
#[track_caller]
fn pillars(from: Point, to: Point, gate: u32, open: u32, count: usize) {
    let o = done_in_turn(MapName::Underground, from, to, gate, open);
    assert_eq!(o.len(), count);
}

#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_eight_fire_pillars_of_siofra_river() {
    let (from, to) = ([4939.9, 6928.3, -405.0], [5244.54, 7135.3, -1316.89]);
    pillars(from, to, 12021609, 12020609, 8);
}

#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_six_fire_pillars_of_the_ancestral_woods() {
    let (from, to) = ([4858.1, 6732.2, -187.0], [5060.82, 6409.56, -1119.5]);
    pillars(from, to, 12021629, 12020629, 6);
}

/// Without the ashes the door's own words say what is missing.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_jellyfish_is_led_to_with_the_ashes_in_hand() {
    let mut run = Run::to([6032.5, 2115.4, 1648.5], &[]);
    let from = [6137.4, 1959.4, 1670.8];
    let b = run.at(from).blocked.expect("shut");
    assert!(b.id == 1051561500 && !foes_leads(&b), "{}", b.says);
    for ashes in [236000, 236010] {
        run.state.inventory = Some(std::iter::once((ashes, 1)).collect());
        run.graphs.set_state(run.state.clone());
        let b = run.at(from).blocked.expect("shut");
        assert!(b.id == 1051561500 && foes_leads(&b), "{}", b.says);
    }
}

fn foes_leads(b: &Blocked) -> bool {
    super::leads(b)
}
