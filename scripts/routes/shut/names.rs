// names.rs : every gate shut alone, from both of its sides: does the mod show the way that is open, however long, and never stop at the shut gate? Hooked into a copy of the source only.
use super::*;
use crate::navigate::{Follower, Graphs, Here, Target, explain_closed};
use crate::ways::GateKind;
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
#[ignore = "asks"]
fn t3_names() {
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(std::env::var("T3_OUT").unwrap()).unwrap()));
    let part: Vec<usize> = std::env::var("T3_PART").unwrap_or("0/1".into()).split('/').map(|x| x.parse().unwrap()).collect();
    let pts: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(std::env::var("ROUTE_POINTS").unwrap()).unwrap()).unwrap();
    let mut graphs = Graphs::default();
    graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
    let (asked, wrong) = (AtomicUsize::new(0), AtomicUsize::new(0));
    for (map, name) in [(MapName::Overworld, "overworld"), (MapName::Underground, "underground"), (MapName::Dlc, "dlc")] {
        let raw = graphs.raw(map, &|_| {}).unwrap();
        let t = raw.gates();
        let all: std::collections::HashSet<u32> = t.gates.iter().filter(|g| !g.kind.is_state()).flat_map(|g| g.flags.iter().copied()).filter(|&f| f != 300).collect();
        let items: Vec<u32> = t.gates.iter().flat_map(|g| g.item.into_iter().chain(g.also.iter().copied())).collect();
        let places: Vec<(Point, String)> = pts.iter().filter(|p| p["m"] == name && p["k"] != "grace").map(|p| (std::array::from_fn(|k| p["p"][k].as_f64().unwrap() as f32), p["name"].as_str().unwrap_or("").to_string())).collect();
        let ks: Vec<usize> = (0..t.gates.len()).filter(|&k| !t.gates[k].flags.is_empty() && matches!(t.gates[k].kind, GateKind::OneWay | GateKind::Key | GateKind::Lever | GateKind::Seal | GateKind::Event)).collect();
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| { for _ in 0..2 { s.spawn(|| loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(&k) = ks.get(i) else { break };
            if i % part[1] != part[0] { continue; }
            let x = &t.gates[k];
            let mut open = all.clone(); for f in &x.flags { open.remove(f); } open.extend(&x.during);
            let has: Vec<u32> = items.iter().copied().filter(|i| x.item != Some(*i) && !x.also.contains(i)).collect();
            let state = WorldState::read(open, has);
            let Some(g) = raw.with_state(&state) else { continue };
            // one spot a side: the nearest end of a held step on either side
            let mut d = x.front.map(|f| [f[0], f[1]]);
            let held: Vec<_> = t.edges.iter().filter(|e| e.2 as usize == k).collect();
            if d.is_none() { d = held.iter().map(|e| { let (p, q) = (raw.position(e.0), raw.position(e.1)); [q[0] - p[0], q[1] - p[1]] }).max_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1]))); }
            let Some(d) = d else { continue };
            for side in [1f32, -1.] {
                let spot = held.iter().flat_map(|e| [e.0, e.1]).filter(|&n| !g.is_off(n)).map(|n| (n, raw.position(n))).filter(|(_, p)| ((p[0] - x.at[0]) * d[0] + (p[1] - x.at[1]) * d[1]) * side > 0. && (p[2] - x.at[2]).abs() < 3.)
                    .min_by(|a, b| (a.1[0] - x.at[0]).hypot(a.1[1] - x.at[1]).total_cmp(&(b.1[0] - x.at[0]).hypot(b.1[1] - x.at[1])));
                let Some((n0, at)) = spot else { continue };
                let mut seen = vec![false; g.pos.len()]; seen[n0 as usize] = true; let mut q = vec![n0];
                while let Some(a) = q.pop() { for b in g.edges(a) { if !seen[b as usize] && !g.is_off(b) && !g.falls.obstructed(a, b) { seen[b as usize] = true; q.push(b); } } }
                // places near the gate that the shut world still reaches: the ones across the gate first
                let mut near: Vec<_> = places.iter().filter(|(p, _)| (p[0] - x.at[0]).hypot(p[1] - x.at[1]) < 70. && (p[2] - x.at[2]).abs() < 25.)
                    .filter(|(p, _)| g.start_candidates(p, true).first().is_some_and(|&n| seen[n as usize] && { let q = g.position(n); (q[0] - p[0]).hypot(q[1] - p[1]) < 3. && (q[2] - p[2]).abs() < 2. })).collect();
                near.sort_by(|a, b| { let f = |p: &Point| { let s = ((p[0] - x.at[0]) * d[0] + (p[1] - x.at[1]) * d[1]) * side; (s > 0., (p[0] - x.at[0]).hypot(p[1] - x.at[1])) }; let (a, b) = (f(&a.0), f(&b.0)); a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)) });
                for (p, what) in near.into_iter().take(3) {
                    let here = Here { map, at, have_height: true };
                    let target = Target { route: "route".into(), waypoint: 1, name: what.clone(), map, x: p[0], y: p[1], h: Some(p[2]), dungeon: None };
                    let mut info = Follower::default().find(here, target, Some(&g), None, 0).clone();
                    explain_closed(&mut info, &raw, &here, &state);
                    asked.fetch_add(1, Ordering::Relaxed);
                    let ok = info.found && !info.no_way_in && info.blocked.is_none() && !info.ends_short && info.ends_off_m.is_none();
                    if !ok { wrong.fetch_add(1, Ordering::Relaxed); }
                    writeln!(out.lock().unwrap(), "{}", serde_json::json!({"ok": ok, "map": name, "gate": x.id, "kind": x.kind.as_str(), "side": side, "at": at, "to": p, "name": what, "found": info.found, "no_way_in": info.no_way_in, "short": info.ends_short, "off": info.ends_off_m, "blocked": info.blocked.as_ref().map(|b| b.id), "length_m": info.length_m, "straight_m": info.straight_m, "shorter": info.shorter_closed.as_ref().map(|b| b.id)})).unwrap();
                }
            }
        }); } });
    }
    println!("STEP asked {} not the open way {}", asked.load(Ordering::Relaxed), wrong.load(Ordering::Relaxed));
}
