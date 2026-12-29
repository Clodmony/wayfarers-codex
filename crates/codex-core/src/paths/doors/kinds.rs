//! Every door a player opens at the door itself, against what the game's
//! files say of it (`game.tsv`): what opens it, from which side, with which
//! key and which flag. A door the mod has no gate for may not have a step
//! through it either.

use super::*;
use crate::ways::WorldState;

struct Row {
    map: MapName,
    id: u32,
    kind: GateKind,
    /// It is never shut: its map opens it or takes it away when it loads.
    open: bool,
    goods: Option<u32>,
    /// The side it opens from, before a doorway of this yaw.
    yaw: Option<f32>,
    at: Point,
    flags: Vec<u32>,
    /// Half its width in metres.
    half: f32,
}

/// Opened by something else than an action of their own: the drawing room's
/// chest asks for its key with another button, a script checks the key of a
/// seal, and [`DOUBLES`].
const NO_ACTION: &[u32] = &[14001606, 31111700, 35001501];

/// The most its side may be off: some of the mod's doorways are measured.
const SAME_SIDE: f32 = 0.9;

fn rows() -> Vec<Row> {
    let lines = include_str!("game.tsv").lines();
    lines
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let n = |i: usize| c[i].parse::<f32>().unwrap();
            let (kind, goods) = match c[2].split_once(':') {
                Some((_, goods)) => (GateKind::Key, goods.parse().ok()),
                None if c[2] == "one_way" => (GateKind::OneWay, None),
                None if c[2] == "event" => (GateKind::Event, None),
                None => (GateKind::Door, None),
            };
            Row {
                map: match c[0] {
                    "overworld" => MapName::Overworld,
                    "underground" => MapName::Underground,
                    _ => MapName::Dlc,
                },
                id: c[1].parse().unwrap(),
                kind,
                open: c[2] == "open",
                goods,
                yaw: c[3].parse().ok(),
                at: [n(4), n(5), n(6)],
                flags: c[7].split(',').filter_map(|f| f.parse().ok()).collect(),
                half: n(9),
            }
        })
        .collect()
}

/// What is wrong with the gate the mod has for a door.
fn wrong(row: &Row, gate: &Gate) -> Vec<String> {
    let mut out = Vec::new();
    // A lever may open it too: then its own action is its front.
    let front = match gate.kind {
        GateKind::Lever => super::super::asks::front(gate),
        _ => gate.front,
    };
    let by_lever = gate.kind == GateKind::Lever && row.kind == GateKind::OneWay && front.is_some();
    if gate.kind != row.kind && !by_lever {
        out.push(format!("is {:?}, not {:?}", gate.kind, row.kind));
    }
    if row.kind == GateKind::Key && gate.item != row.goods {
        out.push(format!("asks for {:?}, not {:?}", gate.item, row.goods));
    }
    // One a script locks opens from both sides once it lets go of it.
    if let Some(yaw) = row.yaw.filter(|_| row.kind != GateKind::Event) {
        let side = door(0, row.at, yaw, 1.0, Way::Also).across();
        let same = front.map(|f| f[0] * side[0] + f[1] * side[1]);
        if same.is_none_or(|s| s < SAME_SIDE) {
            out.push(format!("opens from {front:?}, not {side:?}"));
        }
    }
    if !row.flags.is_empty() && !gate.flags.iter().any(|f| row.flags.contains(f)) {
        out.push(format!("has flags {:?}, not {:?}", gate.flags, row.flags));
    }
    out
}

#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn every_door_is_what_the_games_files_say() {
    let mut graphs = crate::navigate::Graphs::default();
    graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
    let rows = rows();
    let (mut bad, mut held) = (Vec::new(), 0);
    for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
        let g = graphs.raw(map, &|_| {}).unwrap();
        let table = g.gates();
        let shut = g.with_state(&WorldState::fresh()).unwrap();
        let mut known: HashSet<u32> = NO_ACTION.iter().copied().collect();
        for row in rows.iter().filter(|r| r.map == map) {
            let by_id = |x: &&Gate| x.id == row.id && x.id != 0;
            if row.open {
                let shut = table
                    .gates
                    .iter()
                    .filter(by_id)
                    .filter(|x| !x.open_in(&WorldState::fresh()));
                bad.extend(shut.map(|x| format!("{} is never shut, but a gate", x.id)));
                continue;
            }
            let by_flag = |x: &&Gate| x.flags.iter().any(|f| row.flags.contains(f));
            let mut gates: Vec<&Gate> = table.gates.iter().filter(by_id).collect();
            if gates.is_empty() {
                gates = table.gates.iter().filter(by_flag).collect();
            }
            known.extend(gates.iter().map(|x| x.id));
            let wrongs = gates.iter().flat_map(|x| wrong(row, x));
            bad.extend(wrongs.map(|w| format!("{} at {:?} {w}", row.id, row.at)));
            held += usize::from(!gates.is_empty());
            let Some(yaw) = row.yaw else { continue };
            let d = door(row.id, row.at, yaw, row.half, Way::Also);
            // The city's other state has no such door, or one of its own.
            let own = table.gates.iter().position(|x| by_id(&x));
            let other = own.map_or(Vec::new(), |k| super::super::city::other_state(table, k));
            let there = |n: &u32| !super::super::city::among(&other, *n);
            let near = g.index.near(row.at[0], row.at[1], REACH_M);
            for a in near.into_iter().filter(there) {
                let p = g.position(a);
                for b in g.edges(a).filter(|&b| d.crossed(&p, &g.position(b))) {
                    let on = table.on(a, b);
                    if on.is_empty() {
                        bad.push(format!("{}: a free step at {p:?}", row.id));
                    }
                    let own = on.iter().all(|e| by_id(&&table.gates[e.2 as usize]));
                    if row.kind == GateKind::OneWay && own && !d.before(&p) {
                        let through = shut.edges(a).any(|n| n == b);
                        if through {
                            bad.push(format!("{}: shut, passed from behind at {p:?}", row.id));
                        }
                    }
                }
            }
        }
        let own = |x: &&Gate| match x.kind {
            GateKind::OneWay | GateKind::Key => !free(x.id),
            GateKind::Door => !x.flags.is_empty(),
            _ => false,
        };
        let lost = table.gates.iter().filter(own);
        bad.extend(
            lost.filter(|x| !known.contains(&x.id))
                .map(|x| format!("{} {:?} at {:?} is not in the list", x.id, x.kind, x.at)),
        );
    }
    println!("{} doors, {held} with a gate", rows.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
