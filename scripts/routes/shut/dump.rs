// dump.rs : the mod's own graph with every gate, written out for gates.cpp. Hooked into a copy of the source only.
use super::*;
use crate::navigate::Graphs;
use crate::ways::GateKind;
use std::io::Write;

#[test]
#[ignore = "asks"]
fn t2_dump() {
    let out = std::path::PathBuf::from(std::env::var("T2_OUT").unwrap());
    let pts: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(std::env::var("ROUTE_POINTS").unwrap()).unwrap()).unwrap();
    let mut graphs = Graphs::default();
    graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
    let empty = WorldState::read([], []);
    // "burnt": the overworld once the capital has burnt (flag 300), against that city's own net.
    for (map, name) in [(MapName::Overworld, "overworld"), (MapName::Underground, "underground"), (MapName::Dlc, "dlc"), (MapName::Overworld, "burnt")] {
        let raw = graphs.raw(map, &|_| {}).unwrap();
        let links = graphs.links().to_vec();
        let t = raw.gates();
        let mut flags: std::collections::HashSet<u32> = t.gates.iter().filter(|g| !g.kind.is_state()).flat_map(|g| g.flags.iter().copied()).filter(|&f| f != 300).collect();
        if name == "burnt" { flags.insert(300); }
        let items: Vec<u32> = t.gates.iter().flat_map(|g| g.item.into_iter().chain(g.also.iter().copied())).collect();
        let g = raw.with_state(&WorldState::read(flags, items)).unwrap_or_else(|| (*raw).clone());
        let d = out.join(name); std::fs::create_dir_all(&d).unwrap();
        let w = |f: &str| std::io::BufWriter::new(std::fs::File::create(d.join(f)).unwrap());
        let n = g.pos.len();
        let mut f = w("nodes.f4"); for p in g.pos.iter() { for v in p { f.write_all(&v.to_le_bytes()).unwrap(); } }
        let mut f = w("marks.u1"); for i in 0..n as u32 { f.write_all(&[u8::from(g.is_off(i)) | u8::from(raw.exact_node(i)) << 1]).unwrap(); }
        // a b cost marks: 1 sure in the mod, 2 obstructed
        let mut f = w("edges.bin"); let mut m = 0;
        for a in 0..n as u32 { if g.is_off(a) { continue; } for b in g.edges(a) { if g.is_off(b) { continue; } m += 1;
            f.write_all(&a.to_le_bytes()).unwrap(); f.write_all(&b.to_le_bytes()).unwrap(); f.write_all(&g.falls.cost(a, b).to_le_bytes()).unwrap();
            f.write_all(&(u32::from(!raw.unproved(a, b)) | u32::from(g.falls.obstructed(a, b)) << 1).to_le_bytes()).unwrap(); } }
        let mut f = w("held.tsv");
        for &(a, b, k) in &t.edges { let x = &t.gates[k as usize]; let (p, q) = (raw.position(a), raw.position(b));
            let pass = (matches!(x.kind, GateKind::OneWay | GateKind::Boss) && x.passable_closed(&empty, &p, &q)) || (x.kind == GateKind::Ladder && q[2] < p[2]) || x.asked(&p, &q);
            writeln!(f, "{a}\t{b}\t{k}\t{}", u8::from(pass)).unwrap(); }
        let mut f = w("gates.jsonl");
        for (k, x) in t.gates.iter().enumerate() { writeln!(f, "{}", serde_json::json!({"k": k, "id": x.id, "kind": x.kind.as_str(), "flags": x.flags, "every": x.every, "unless": x.unless, "item": x.item, "at": x.at, "front": x.front, "lever": x.lever, "area": x.area, "boss": x.boss, "free": x.free, "hand": x.hand, "open_fresh": x.open_in(&empty), "says": x.says()})).unwrap(); }
        let mut f = w("starts.tsv");
        for p in pts.iter().filter(|p| p["m"] == if name == "burnt" { "overworld" } else { name }) { let q: Point = std::array::from_fn(|k| p["p"][k].as_f64().unwrap() as f32);
            writeln!(f, "{}\t{}\t{}\t{}\t{}\t{}\t{}", p["k"].as_str().unwrap(), p["i"], g.start_candidates(&q, true).first().map_or(-1, |&n| n as i64), q[0], q[1], q[2], p["name"].as_str().unwrap_or("")).unwrap(); }
        for l in &links { for (e, inn) in [(&l.to, true), (&l.from, l.two_way)] { if e.map == map && inn { writeln!(f, "ride\t-1\t{}\t{}\t{}\t{}\t", g.start_candidates(&e.at, true).first().map_or(-1, |&n| n as i64), e.at[0], e.at[1], e.at[2]).unwrap(); } } }
        // rides inside this map: the mod keeps them beside the graph
        let mut f = w("links.jsonl");
        for l in &links { if l.from.map != map || l.to.map != map { continue; } let c = |p: &Point| g.start_candidates(p, true).first().map_or(-1, |&n| n as i64);
            writeln!(f, "{}", serde_json::json!({"kind": format!("{:?}", l.kind), "entity": l.entity, "a": c(&l.from.at), "b": c(&l.to.at), "from": l.from.at, "to": l.to.at, "two": l.two_way, "name": l.name, "gate": l.gate.as_ref().map(|x| serde_json::json!({"id": x.id, "flags": x.flags, "free": x.free, "through": x.lets_through(&empty)}))})).unwrap(); }
        println!("STEP {name} {n} points {m} steps {} held {} gates", t.edges.len(), t.gates.len());
    }
}
