// ground.rs : ground near a gate that only the shut gate leads away from; and every step at a gate that is not sure. Hooked into a copy of the source only.
use super::*;
use crate::navigate::Graphs;
use crate::ways::GateKind;
use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Csr { first: Vec<u32>, to: Vec<u32> }
fn csr(n: usize, e: &[(u32, u32)]) -> Csr {
    let mut first = vec![0u32; n + 1];
    for &(a, _) in e { first[a as usize + 1] += 1; }
    for i in 0..n { first[i + 1] += first[i]; }
    let (mut at, mut to) = (first.clone(), vec![0u32; e.len()]);
    for &(a, b) in e { to[at[a as usize] as usize] = b; at[a as usize] += 1; }
    Csr { first, to }
}
fn flood(g: &Csr, from: &[u32], shut: &dyn Fn(u32, u32) -> bool, hot: &[bool]) -> Vec<bool> {
    let mut seen = vec![false; g.first.len() - 1];
    let mut stack = Vec::new();
    for &s in from { if !seen[s as usize] { seen[s as usize] = true; stack.push(s); } }
    while let Some(n) = stack.pop() {
        for &m in &g.to[g.first[n as usize] as usize..g.first[n as usize + 1] as usize] {
            if !seen[m as usize] && !((hot[n as usize] || hot[m as usize]) && shut(n, m)) { seen[m as usize] = true; stack.push(m); }
        }
    }
    seen
}

#[test]
#[ignore = "asks"]
fn n3_gates() {
    let out = std::env::var("N3_OUT").unwrap();
    let mut f = std::io::BufWriter::new(std::fs::File::create(&out).unwrap());
    let pts: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(std::env::var("ROUTE_POINTS").unwrap()).unwrap()).unwrap();
    let mut graphs = Graphs::default();
    graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
    for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
        let raw = graphs.raw(map, &|_| {}).unwrap();
        let links = graphs.links().to_vec();
        let t = raw.gates();
        // Steps at a gate that are not sure.
        for &(a, b, k) in &t.edges {
            let x = &t.gates[k as usize];
            if !raw.unproved(a, b) { continue; }
            writeln!(f, "{}", serde_json::json!({"what": "doubt", "map": format!("{map:?}"), "gate": x.id, "kind": format!("{:?}", x.kind), "flags": x.flags, "text": x.says(), "a": raw.position(a), "b": raw.position(b), "na": a as i64 - raw.exact.points[0] as i64, "nb": b as i64 - raw.exact.points[0] as i64, "through": raw.leads_through(a, b)})).unwrap();
        }
        let all: HashSet<u32> = t.gates.iter().filter(|g| !g.kind.is_state()).flat_map(|g| g.flags.iter().copied()).filter(|&f| f != 300).collect();
        let items: Vec<u32> = t.gates.iter().flat_map(|g| g.item.into_iter().chain(g.also.iter().copied())).collect();
        for city in ["royal", "burnt"] {
            if city == "burnt" && map != MapName::Overworld { continue; }
            let mut open = all.clone();
            if city == "burnt" { open.insert(300); }
            let g = raw.with_state(&WorldState::read(open.clone(), items.iter().copied())).unwrap_or_else(|| (*raw).clone());
            let n = g.pos.len();
            let mut e: Vec<(u32, u32)> = Vec::new();
            for a in 0..n as u32 { if !g.is_off(a) { for b in g.edges(a) { if !g.is_off(b) && !g.falls.obstructed(a, b) { e.push((a, b)); } } } }
            let fw = csr(n, &e);
            for x in e.iter_mut() { *x = (x.1, x.0); }
            let bw = csr(n, &e);
            drop(e);
            let name = match map { MapName::Overworld => "overworld", MapName::Underground => "underground", MapName::Dlc => "dlc" };
            let mut graces: Vec<u32> = pts.iter().filter(|p| p["k"] == "grace" && p["m"] == name).filter_map(|p| {
                let p: Point = std::array::from_fn(|k| p["p"][k].as_f64().unwrap() as f32);
                g.start_candidates(&p, true).first().copied()
            }).collect();
            // Also a ride away from here is a way out, and its other end a way in.
            let ride = |x: &LinkEnd| (x.map == map).then(|| g.start_candidates(&x.at, true).first().copied()).flatten();
            let ins: Vec<u32> = links.iter().flat_map(|l| [ride(&l.to), l.two_way.then(|| ride(&l.from)).flatten()]).flatten().collect();
            let outs: Vec<u32> = links.iter().flat_map(|l| [ride(&l.from), l.two_way.then(|| ride(&l.to)).flatten()]).flatten().collect();
            let mut src = graces.clone(); src.extend(ins);
            graces.extend(outs);
            let none = vec![false; n];
            let base_in = flood(&fw, &src, &|_, _| false, &none);
            let base_out = flood(&bw, &graces, &|_, _| false, &none);
            writeln!(f, "{}", serde_json::json!({"what": "base", "map": name, "city": city, "points": n, "in": base_in.iter().filter(|x| **x).count(), "out": base_out.iter().filter(|x| **x).count()})).unwrap();
            // Gates by the flags that shut them together.
            let mut sets: BTreeMap<Vec<u32>, Vec<u16>> = BTreeMap::new();
            for (k, x) in t.gates.iter().enumerate() {
                if x.kind.is_state() || matches!(x.kind, GateKind::Lift | GateKind::Wall | GateKind::Door) || x.flags.is_empty() { continue; }
                sets.entry(x.flags.clone()).or_default().push(k as u16);
            }
            let mut by: BTreeMap<u16, Vec<(u32, u32)>> = BTreeMap::new();
            for &(a, b, k) in &t.edges { if !g.is_off(a) && !g.is_off(b) { by.entry(k).or_default().push((a, b)); } }
            let sets: Vec<_> = sets.into_iter().filter(|(_, ks)| ks.iter().any(|k| by.contains_key(k))).collect();
            let (next, said) = (AtomicUsize::new(0), std::sync::Mutex::new(Vec::new())); let said_all = std::sync::Mutex::new(Vec::new());
            std::thread::scope(|sc| for _ in 0..4 { sc.spawn(|| while let Some((flags, ks)) = sets.get(next.fetch_add(1, Ordering::Relaxed)) {
                let (mut shut, mut out_ok, mut hot) = (HashSet::new(), HashSet::new(), vec![false; n]);
                let empty = WorldState::read([], []);
                for k in ks { let x = &t.gates[*k as usize]; for &(a, b) in by.get(k).into_iter().flatten() {
                    shut.insert((a, b)); hot[a as usize] = true;
                    let (p, q) = (g.position(a), g.position(b));
                    if (x.kind == GateKind::OneWay && x.passable_closed(&empty, &p, &q)) || (x.kind == GateKind::Ladder && q[2] < p[2]) || x.asked(&p, &q) { out_ok.insert((a, b)); }
                } }
                let inn = flood(&fw, &src, &|a, b| shut.contains(&(a, b)), &hot);
                let out = flood(&bw, &graces, &|b, a| shut.contains(&(a, b)) && !out_ok.contains(&(a, b)), &hot);
                let mut near = HashSet::new();
                for &(a, b) in &shut { for q in [a, b] { let p = g.position(q); for m in g.near(p[0], p[1], 5.) { let r = g.position(m); if (r[2] - p[2]).abs() < 3. && dist2(&p, &r) <= 5. { near.insert(m); } } } }
                let mut row = Vec::new();
                for &m in &near {
                    if out[m as usize] || !base_out[m as usize] { continue; }
                    let p = g.position(m);
                    // Free ground beside it, which a player stands on too.
                    let mut free: Vec<(f32, u32)> = g.near(p[0], p[1], 4.).filter(|&q| q != m && inn[q as usize] && out[q as usize] && (g.position(q)[2] - p[2]).abs() < 1.5).map(|q| (dist3(&p, &g.position(q)), q)).collect();
                    free.sort_by(|a, b| a.0.total_cmp(&b.0)); free.truncate(6);
                    let own = |q: u32| q as i64 - g.exact.points[0] as i64;
                    row.push(serde_json::json!({"at": p, "n": own(m), "in": inn[m as usize], "free": free.first().map(|x| g.position(x.1)), "frees": free.iter().map(|x| serde_json::json!([own(x.1), g.position(x.1)])).collect::<Vec<_>>()}));
                }
                said_all.lock().unwrap().push(serde_json::json!({"what": "leak", "map": name, "city": city, "flags": flags, "gates": ks.iter().map(|&k| t.gates[k as usize].id).collect::<Vec<_>>(), "in": inn.iter().filter(|x| **x).count(), "out_only": (0..n).filter(|&i| out[i] && !inn[i]).count()}));
                let stuck_in = (0..n).filter(|&i| inn[i] && !out[i] && base_out[i]).count();
                let held: Vec<_> = shut.iter().take(200).map(|&(a, b)| serde_json::json!([g.position(a), g.position(b)])).collect();
                let kinds: Vec<_> = ks.iter().map(|&k| { let x = &t.gates[k as usize]; serde_json::json!([x.id, format!("{:?}", x.kind), x.at, x.says(), by.get(&k).map_or(0, |v| v.len())]) }).collect();
                if !row.is_empty() { said.lock().unwrap().push(serde_json::json!({"what": "trap", "map": name, "city": city, "flags": flags, "gates": kinds, "near": near.len(), "stuck": stuck_in, "held": held, "rows": row})); }
            }); });
            let mut said = said.into_inner().unwrap(); said.extend(said_all.into_inner().unwrap());
            said.sort_by_key(|v| v.to_string());
            for v in said { writeln!(f, "{v}").unwrap(); }
            writeln!(f, "{}", serde_json::json!({"what": "sets", "map": name, "city": city, "sets": sets.len()})).unwrap();
        }
    }
}

/// The steps a gate holds, and what is left of a gate's far side when it is shut: N3_IDS="id id".
#[test]
#[ignore = "asks"]
fn n3_held() {
    let ids: Vec<u32> = std::env::var("N3_IDS").unwrap().split_whitespace().map(|v| v.parse().unwrap()).collect();
    let mut graphs = Graphs::default();
    graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
    for map in [MapName::Overworld, MapName::Dlc] {
        let raw = graphs.raw(map, &|_| {}).unwrap();
        let t = raw.gates();
        for (k, x) in t.gates.iter().enumerate().filter(|(_, x)| ids.contains(&x.id)) {
            println!("GATE {} {:?} flags {:?} at {:?} front {:?} boss {:?} says {}", x.id, x.kind, x.flags, x.at, x.front, x.boss, x.says());
            for &(a, b, _) in t.edges.iter().filter(|e| e.2 as usize == k) { println!("   {:?} -> {:?} table {} {} unproved {}", raw.position(a), raw.position(b), a as i64 - raw.exact.points[0] as i64, b as i64 - raw.exact.points[0] as i64, raw.unproved(a, b)); }
        }
    }
}
