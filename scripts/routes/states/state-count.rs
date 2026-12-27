// state-count dump <paths folder> <out>                          : every gate of both networks
// state-count fronts <paths folder> <points.json> <out.tsv> : can every door with a front be passed from there while it is shut
// state-count fast <paths folder> <points.json> <spec.jsonl> <out.jsonl> [threads] : the same over the shrunk networks, milliseconds a state; what it finds is asked again with run.
// state-count run <paths folder> <points.json> <spec.jsonl> <out.jsonl> [threads] : the places reached per state, old and new network side by side. The spec's fields: see state() below. ONLY=old|new uses one network for both sides (aad584e has one only).
// state-count first <paths folder> <points.json> <out.tsv> [first-deeds.tsv] : the network as a first-time player finds it: every lift that has to be switched on from its other stop stands still until that stop is come to, again and again until nothing new is reached. Everything else is open. Once with all these lifts, once with each alone, and once with every gate shut and opened only from the side the game opens it from. WHY=1: no count, but which gate holds back most, again and again. SEEN=<file> with it: map, x, y, height, 1 come to + 2 come to with all open, as f32.
use codex_core::{navigate::Graphs, paths::{World, state_count::*}, plan::Planner, store::MapName, ways::WorldState};
use std::{collections::*, sync::{Mutex, atomic::{AtomicUsize, Ordering::Relaxed}}, time::Instant};
const M: [MapName; 3] = [MapName::Overworld, MapName::Underground, MapName::Dlc];
fn map(s: &str) -> MapName { match s { "dlc" => MapName::Dlc, "underground" => MapName::Underground, _ => MapName::Overworld } }
fn net(dir: &str, exact: bool) -> (Net, Planner) {
    unsafe { std::env::set_var("CODEX_EXACT_NET", if exact { "1" } else { "0" }); }
    let mut gs = Graphs::default();
    gs.set_dir(Some(dir.into()));
    let raw: Vec<_> = M.iter().map(|&m| gs.raw(m, &|_| {}).unwrap()).collect();
    let links = gs.links().to_vec();
    #[cfg(not(old_only))]
    assert!(raw.iter().all(|g| (g.exact_points() > 0) == exact), "wrong network");
    eprintln!("{} network: {:?} points, {} links", if exact { "new" } else { "old" }, raw.iter().map(|g| g.node_count()).collect::<Vec<_>>(), links.len());
    (Net::new(raw.clone(), links.clone()), Planner::new(raw, links))
}
fn list(v: &serde_json::Value, k: &str) -> Vec<u32> { v[k].as_array().into_iter().flatten().map(|x| x.as_u64().unwrap() as u32).collect() }
/// base "all": every gate open but the cities' states, else nothing open. on, off: flags; items: held; lose: not held.
fn state(v: &serde_json::Value, all: &WorldState, none: &WorldState) -> WorldState {
    let mut s = if v["base"] == "all" { all.clone() } else { none.clone() };
    s.flags.extend(list(v, "on"));
    for f in list(v, "off") { s.flags.remove(&f); }
    for i in list(v, "items") { if s.count(i).unwrap_or(0) == 0 { s.count_item(i, 1); } }
    if let Some(m) = v["counts"].as_object() { for (k, n) in m { s.count_item(k.parse().unwrap(), n.as_u64().unwrap() as u32); } }
    for i in list(v, "lose") { s.items.remove(&i); if let Some(c) = s.counts.as_mut() { c.insert(i, 0); } }
    s
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = Instant::now();
    let only = std::env::var("ONLY").ok();
    if a[1] == "first" { return first_time(&a, t); }
    let (mut old, po) = net(&a[2], only.as_deref() == Some("new"));
    let (mut new, pn) = net(&a[2], only.as_deref() != Some("old"));
    if a[1] == "dump" {
        let mut o = String::from("net\tmap\tid\tkind\tflags\tevery\tkeys\tx\ty\th\tlever\tlink\tedges\ttext\tsource\n");
        for (n, net) in [("old", &old), ("new", &new)] {
            let mut row = |m: &str, g: &codex_core::ways::Gate, link: &str, e: usize| o += &format!("{n}\t{m}\t{}\t{:?}\t{}\t{}\t{}\t{:.1}\t{:.1}\t{:.1}\t{}\t{link}\t{e}\t{}\t{}\n", g.id, g.kind, g.watched_flags().filter(|f| !g.during.contains(f)).map(|f| f.to_string()).collect::<Vec<_>>().join(","), g.every as u8, g.requirements().iter().map(|r| format!("{}x{}", r.item, r.count)).collect::<Vec<_>>().join(","), g.at[0], g.at[1], g.at[2], g.lever.map_or(String::new(), |l| format!("{:.1},{:.1},{:.1}", l[0], l[1], l[2])), g.text.replace(['\t', '\n'], " "), g.source.replace(['\t', '\n'], " "));
            for g in &net.raw { let mut c = HashMap::new(); for e in &g.gates().edges { *c.entry(e.2).or_insert(0) += 1; } for (i, x) in g.gates().gates.iter().enumerate() { row(g.map.as_str(), x, "", c.get(&(i as u16)).copied().unwrap_or(0)); } }
            for l in &net.links { if let Some(g) = &l.gate { row(l.from.map.as_str(), g, l.kind.as_str(), 0); } }
        }
        std::fs::write(&a[3], o).unwrap();
        return;
    }
    let pts: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&a[3]).unwrap()).unwrap();
    let places: Vec<Place> = pts.iter().map(|x| Place { id: format!("p{}", x["i"]), map: map(x["m"].as_str().unwrap()), p: std::array::from_fn(|i| x["p"][i].as_f64().unwrap() as f32), grace: x["k"] == "grace" }).collect();
    let first = pts.iter().position(|x| x["name"] == "The First Step").unwrap();
    // One player's world for both networks: the gates of both are asked.
    let see = |p: &Planner| p.now(&WorldState::observed());
    let join = |mut a: WorldState, b: WorldState| { a.flags.extend(b.flags); a.items.extend(b.items); for (k, n) in b.counts.into_iter().flatten() { let e = a.counts.as_mut().unwrap().entry(k).or_default(); *e = (*e).max(n); } a };
    let none = join(see(&po), see(&pn));
    let all = join(po.all(&none), pn.all(&none));
    if a[1] == "fronts" {
        let mut o = String::from("net\tid\tkind\tflags\tshut\topen\theld\tpassable\tstuck\tx\ty\th\n");
        for (n, net) in [("old", &old), ("new", &new)] { for r in fronts(net, &all) { o += &format!("{n}\t{}\t{}\t{}\t{:.1}\t{:.1}\t{}\t{}\t{}\t{:.1}\t{:.1}\t{:.1}\n", r.0, r.1, r.2.iter().map(|f| f.to_string()).collect::<Vec<_>>().join(","), r.3, r.4, r.5, r.6, r.7, r.8[0], r.8[1], r.8[2]); } }
        std::fs::write(&a[4], o).unwrap();
        return;
    }
    for n in [&mut old, &mut new] { let w = n.world(&all); n.learn(&w, &places); }
    let spec: Vec<serde_json::Value> = std::fs::read_to_string(&a[4]).unwrap().lines().filter(|l| !l.is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect();
    eprintln!("ready in {:.1} s, {} states", t.elapsed().as_secs_f32(), spec.len());
    if a[1] == "fast" {
        let f = [&old, &new].map(|n| Fast::new(n, &all, &places));
        eprintln!("shrunk in {:.1} s to {:?} and {:?} (pieces, steps between them, held steps)", t.elapsed().as_secs_f32(), f[0].size(), f[1].size());
        let nets = [&old, &new];
        let out = Mutex::new(vec![String::new(); spec.len()]);
        let at = AtomicUsize::new(0);
        let grace: Vec<usize> = (0..places.len()).filter(|&i| places[i].grace).collect();
        std::thread::scope(|sc| for _ in 0..a.get(6).map_or(1, |v| v.parse().unwrap()) { sc.spawn(|| loop {
            let n = at.fetch_add(1, Relaxed);
            let Some(v) = spec.get(n) else { break };
            let s0 = state(v, &all, &none);
            let deny: HashSet<u32> = list(v, "deny").into_iter().collect();
            let pick: Vec<(usize, u32)> = v["pick"].as_object().into_iter().flatten().map(|(k, g)| (places.iter().position(|p| p.id == *k).unwrap(), g.as_u64().unwrap() as u32)).collect();
            let solve = |ks: &[usize]| {
                let (mut s, mut opened) = (s0.clone(), vec![]);
                for round in 1.. {
                    let pass: Vec<Vec<bool>> = ks.iter().map(|&k| f[k].passes(nets[k], &s)).collect();
                    let mut seen: Vec<Vec<bool>> = ks.iter().map(|&k| vec![false; f[k].size().0]).collect();
                    let mut starts: BTreeSet<usize> = BTreeSet::new();
                    let mut fresh: Vec<usize> = match v["starts"].as_array() { Some(l) => l.iter().map(|x| places.iter().position(|p| p.id == x.as_str().unwrap()).unwrap()).collect(), None => vec![first] };
                    while !fresh.is_empty() {
                        for &i in &fresh { starts.insert(i); for (j, &k) in ks.iter().enumerate() { if let Some(p) = f[k].start[i] { f[k].grow(&pass[j], &mut seen[j], p); } } }
                        fresh = if v["rest"] != false { grace.iter().copied().filter(|i| !starts.contains(i) && ks.iter().enumerate().any(|(j, &k)| f[k].goal[*i].is_some_and(|g| seen[j][g as usize]))).collect() } else { vec![] };
                    }
                    let seen: Vec<Pieces> = seen.into_iter().zip(ks).map(|(x, &k)| Pieces(&f[k], x)).collect();
                    if v["play"] != true || round > 60 { return (seen, starts, s, opened); }
                    let more: BTreeSet<u32> = ks.iter().enumerate().flat_map(|(j, &k)| openable(nets[k], &f[k].open, &seen[j], &s, &deny, v["events"] == true)).filter(|x| !s.flags.contains(x)).collect();
                    let keys: Vec<u32> = pick.iter().filter(|(i, g)| s.count(*g).unwrap_or(0) == 0 && ks.iter().enumerate().any(|(j, &k)| f[k].goal[*i].is_some_and(|x| seen[j].1[x as usize]))).map(|x| x.1).collect();
                    if more.is_empty() && keys.is_empty() { return (seen, starts, s, opened); }
                    for &g in &keys { s.count_item(g, 4); }
                    s.flags.extend(&more);
                    opened.extend(more);
                }
                unreachable!()
            };
            let (seen, starts, s, opened) = if v["own"] == true { let (x, y) = (solve(&[0]), solve(&[1])); (x.0.into_iter().chain(y.0).collect::<Vec<_>>(), &x.1 | &y.1, [x.2, y.2], y.3) } else { let x = solve(&[0, 1]); (x.0, x.1, [x.2.clone(), x.2], x.3) };
            let ok: Vec<[bool; 2]> = (0..places.len()).map(|i| std::array::from_fn(|k| f[k].goal[i].is_some_and(|g| seen[k].1[g as usize]))).collect();
            let off = list(v, "off");
            let can: Vec<Vec<u32>> = (0..2).map(|k| { let o = openable(nets[k], &f[k].open, &seen[k], &s[k], &HashSet::new(), false); off.iter().copied().filter(|x| o.contains(x)).collect() }).collect();
            let lost: Vec<_> = (0..places.len()).filter(|&i| ok[i][0] && !ok[i][1]).map(|i| (&places[i].id, 0.)).collect();
            let won: Vec<_> = (0..places.len()).filter(|&i| !ok[i][0] && ok[i][1]).map(|i| &places[i].id).collect();
            let count = |k: usize| M.map(|m| (0..places.len()).filter(|&i| places[i].map == m && ok[i][k]).count());
            let r = serde_json::json!({"name": v["name"], "old": count(0), "new": count(1), "graces": starts.len(), "lost": lost, "won": won, "opened": opened, "can": can}).to_string();
            out.lock().unwrap()[n] = r;
        }); });
        std::fs::write(&a[5], out.into_inner().unwrap().join("\n") + "\n").unwrap();
        eprintln!("done in {:.1} s", t.elapsed().as_secs_f32());
        return;
    }
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(&a[5]).unwrap()));
    let at = AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..a.get(6).map_or(1, |v| v.parse().unwrap()) { sc.spawn(|| loop {
        let Some(v) = spec.get(at.fetch_add(1, Relaxed)) else { break };
        let s0 = state(v, &all, &none);
        let deny: HashSet<u32> = list(v, "deny").into_iter().collect();
        let nets = [&old, &new];
        let pick: Vec<(usize, u32)> = v["pick"].as_object().into_iter().flatten().map(|(k, g)| (places.iter().position(|p| p.id == *k).unwrap(), g.as_u64().unwrap() as u32)).collect();
        // own: each network is followed by its own player, who has only the graces it leads to and opens only what it leads to. Else one player for both.
        let solve = |ks: &[usize]| {
            let (mut s, mut opened, mut rounds) = (s0.clone(), vec![], 0);
            loop {
                let w: Vec<World> = ks.iter().map(|&k| nets[k].world(&s)).collect();
                let mut seen: Vec<Seen> = w.iter().map(|w| w.empty()).collect();
                // The First Step and what the spec names; then every grace that is come to.
                let mut starts: BTreeSet<usize> = BTreeSet::new();
                let mut fresh: Vec<usize> = match v["starts"].as_array() { Some(l) => l.iter().map(|x| places.iter().position(|p| p.id == x.as_str().unwrap()).unwrap()).collect(), None => vec![first] };
                while !fresh.is_empty() {
                    for &i in &fresh { starts.insert(i); for j in 0..ks.len() { w[j].grow(&mut seen[j], places[i].map, places[i].p); } }
                    fresh = if v["rest"] != false { (0..places.len()).filter(|i| places[*i].grace && !starts.contains(i) && (0..ks.len()).any(|j| nets[ks[j]].arrives(&w[j], &seen[j], *i, &places[*i]))).collect() } else { vec![] };
                }
                rounds += 1;
                if v["play"] != true || rounds > 60 { return (w, seen, starts, s, opened, rounds); }
                let more: BTreeSet<u32> = (0..ks.len()).flat_map(|j| openable(nets[ks[j]], &w[j], &seen[j], &s, &deny, v["events"] == true)).filter(|f| !s.flags.contains(f)).collect();
                let keys: Vec<u32> = pick.iter().filter(|(i, g)| s.count(*g).unwrap_or(0) == 0 && (0..ks.len()).any(|j| nets[ks[j]].arrives(&w[j], &seen[j], *i, &places[*i]))).map(|x| x.1).collect();
                if more.is_empty() && keys.is_empty() { return (w, seen, starts, s, opened, rounds); }
                for &g in &keys { s.count_item(g, 4); }
                s.flags.extend(&more);
                opened.extend(more);
            }
        };
        let (w, seen, starts, own_starts, s, opened, rounds) = if v["own"] == true {
            let (a, b) = (solve(&[0]), solve(&[1]));
            (a.0.into_iter().chain(b.0).collect::<Vec<_>>(), a.1.into_iter().chain(b.1).collect::<Vec<_>>(), &a.2 | &b.2, [a.2, b.2], a.3, b.4, a.5.max(b.5))
        } else { let x = solve(&[0, 1]); (x.0, x.1, x.2.clone(), [x.2.clone(), x.2], x.3, x.4, x.5) };
        let t3 = Instant::now();
        let ok: Vec<[bool; 2]> = places.iter().enumerate().map(|(i, p)| std::array::from_fn(|k| nets[k].arrives(&w[k], &seen[k], i, p))).collect();
        // CHECK: the mod's own search for the places the spec names, from the nearest graces of this state, in both networks.
        if let Some(l) = v["places"].as_array() {
            let rows: Vec<_> = l.iter().map(|x| {
                let i = places.iter().position(|p| p.id == x.as_str().unwrap()).unwrap();
                let p = &places[i];
                let mut sides = vec![];
                let mut old_way: Option<Vec<[f32; 4]>> = None;
                for k in 0..2 {
                    let mut best: Option<(f32, usize, Vec<[f32; 4]>, Vec<String>)> = None;
                    let mut near: Vec<usize> = own_starts[k].iter().copied().filter(|&s| s != i && own_starts[1].contains(&s) && w[1].goal_seen(&seen[1], &places[s])).collect();
                    let d = |s: usize| (places[s].map != p.map) as u32 as f32 * 1e6 + (0..3).map(|k| (places[s].p[k] - p.p[k]).powi(2)).sum::<f32>().sqrt();
                    near.sort_by(|&a, &b| d(a).total_cmp(&d(b)));
                    near.truncate(3);
                    if !near.contains(&first) { near.push(first); }
                    let mut tried = 0;
                    let mut said = String::from("nothing asked");
                    for &g in &near {
                        tried += 1;
                        match w[k].asked(&places[g], p) {
                            Ok(a) => { if best.as_ref().is_none_or(|b| a.0 < b.0) { best = Some((a.0, g, a.1, a.2)); } if tried >= 3 && best.is_some() { break; } }
                            Err(e) => { if best.is_none() { said = e; } }
                        }
                    }
                    sides.push(match &best { Some(b) => serde_json::json!({"way": true, "m": b.0.round(), "from": places[b.1].id, "notes": b.3}), None => serde_json::json!({"way": false, "says": said, "tried": tried}) });
                    if k == 0 { old_way = best.map(|b| b.2); }
                }
                // Where today's way leaves the ground the new network comes to: the first point more than 3 m from it that never comes back.
                let cut = old_way.as_ref().and_then(|o| { let far: Vec<bool> = o.iter().map(|q| w[1].far_from(&seen[1], M[q[3] as usize], [q[0], q[1], q[2]], 3.)).collect(); let last = far.iter().rposition(|f| !f); let k = last.map_or(0, |x| x + 1); (k < o.len()).then(|| serde_json::json!({"from": o[k.saturating_sub(1)], "to": o[k], "points": o.len(), "at": k, "tail": &o[k.saturating_sub(1)..]})) });
                serde_json::json!({"id": p.id, "old": sides[0], "new": sides[1], "cut": cut, "near": w[1].nearest_seen(&seen[1], p)})
            }).collect();
            use std::io::Write;
            let mut o = out.lock().unwrap(); writeln!(o, "{}", serde_json::json!({"name": v["name"], "check": rows})).unwrap(); o.flush().unwrap();
            continue;
        }
        let t2 = Instant::now();
        let lost: Vec<_> = (0..places.len()).filter(|&i| ok[i][0] && !ok[i][1]).map(|i| serde_json::json!([places[i].id, (w[1].nearest_seen(&seen[1], &places[i]) * 10.).round() / 10.])).collect();
        let won: Vec<_> = (0..places.len()).filter(|&i| !ok[i][0] && ok[i][1]).map(|i| &places[i].id).collect();
        // Which of the flags this state has off a player could turn on himself, per network: a door that nobody can open is a dead end for good.
        let off = list(v, "off");
        let can: Vec<Vec<u32>> = (0..2).map(|k| { let o = openable(nets[k], &w[k], &seen[k], &s, &HashSet::new(), false); off.iter().copied().filter(|f| o.contains(f)).collect() }).collect();
        let count = |k: usize| M.map(|m| (0..places.len()).filter(|&i| places[i].map == m && ok[i][k]).count());
        let mut r = serde_json::json!({"name": v["name"], "old": count(0), "new": count(1), "graces": starts.len(), "rounds": rounds, "lost": lost, "won": won, "opened": opened, "can": can});
        if v["full"] == true { r["neither"] = (0..places.len()).filter(|&i| !ok[i][0] && !ok[i][1]).map(|i| places[i].id.clone()).collect::<Vec<_>>().into(); r["starts"] = starts.iter().map(|&i| places[i].id.clone()).collect::<Vec<_>>().into(); }
        if std::env::var_os("TIMES").is_some() { eprintln!("places {:?}, rest {:?}, rounds {rounds}", t2 - t3, t2.elapsed()); }
        use std::io::Write;
        let mut o = out.lock().unwrap(); writeln!(o, "{r}").unwrap(); o.flush().unwrap();
    }); });
    eprintln!("done in {:.0} s", t.elapsed().as_secs_f32());
}

fn first_time(a: &[String], t: Instant) {
    let (net, plan) = net(&a[2], true);
    let pts: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(&a[3]).unwrap()).unwrap();
    let places: Vec<Place> = pts.iter().map(|x| Place { id: format!("p{}", x["i"]), map: map(x["m"].as_str().unwrap()), p: std::array::from_fn(|i| x["p"][i].as_f64().unwrap() as f32), grace: x["k"] == "grace" }).collect();
    let start = pts.iter().position(|x| x["name"] == "The First Step").unwrap();
    let all = plan.all(&plan.now(&WorldState::observed()));
    let lifts: BTreeMap<u32, BTreeSet<u32>> = net.gates().filter_map(|g| Some((g.lift.as_ref()?.activation.as_ref()?.flag, g.id))).fold(BTreeMap::new(), |mut m, (f, id)| { m.entry(f).or_insert_with(BTreeSet::new).insert(id); m });
    let f = Fast::new(&net, &all, &places);
    eprintln!("ready in {:.1} s, {} lifts", t.elapsed().as_secs_f32(), lifts.len());
    let graces: Vec<usize> = (0..places.len()).filter(|&i| places[i].grace).collect();
    let deeds: Vec<(u32, MapName, Vec<[f32; 3]>)> = std::fs::read_to_string(a.get(5).map_or("", |v| v)).unwrap_or_default().lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        (c[0].parse().unwrap(), map(c[1]), c[2].split(' ').map(|p| { let v: Vec<f32> = p.split(',').map(|x| x.parse().unwrap()).collect(); [v[0], v[1], v[2]] }).collect())
    }).collect();
    // What is come to from The First Step and every grace on the way, with these lifts off at the start; and those still off at the end.
    let walk = |off: &[u32]| {
        let mut s = all.clone();
        for x in off { s.flags.remove(x); }
        loop {
            let pass = f.passes(&net, &s);
            let mut seen = vec![false; f.size().0];
            let (mut done, mut fresh) = (HashSet::new(), vec![start]);
            while !fresh.is_empty() {
                for &i in &fresh { done.insert(i); if let Some(p) = f.start[i] { f.grow(&pass, &mut seen, p); } }
                fresh = graces.iter().copied().filter(|i| !done.contains(i) && f.goal[*i].is_some_and(|g| seen[g as usize])).collect();
            }
            let more: Vec<u32> = { let p = Pieces(&f, seen.clone()); opened(&net, &f.open, &p, &s, &deeds).into_iter().filter(|x| off.contains(x)).collect() };
            if more.is_empty() { return (seen, off.iter().copied().filter(|x| !s.flags.contains(x)).collect::<Vec<_>>()); }
            s.flags.extend(more);
        }
    };
    let at = |seen: &[bool], i: usize| f.goal[i].is_some_and(|g| seen[g as usize]);
    let open = walk(&[]).0;
    let every: Vec<u32> = lifts.keys().copied().collect();
    let mut text = String::new();
    // And nothing opened at all: every gate shut but the cities' states, its key in hand; each is opened where a player who has come to it can open it.
    let cities = [11000000, 11050000, 34116150, 34116160];
    let shut: Vec<u32> = net.gates().filter(|g| !cities.contains(&g.id) && g.id != 42031631 && g.id != 42031632).flat_map(|g| g.flags.iter().copied()).filter(|f| ![300, 370].contains(f)).chain(every.iter().copied()).collect::<BTreeSet<_>>().into_iter().collect();
    if std::env::var_os("WHY").is_some() {
        // Which shut gate holds back most, again and again: opened for nothing, named, and on from there.
        let (mut off, mut given) = (shut.clone(), Vec::<u32>::new());
        for x in &shut { let g: Vec<_> = net.gates().filter(|g| g.flags.contains(x)).map(|g| format!("{:?}", g.kind)).collect(); if g.iter().all(|k| k == "Event" || k == "Flood" || k.starts_with("State")) && !deeds.iter().any(|d| d.0 == *x) { println!("NODEED\t{x}\t{}", g.join(" ")); } }
        loop {
            let (seen, still) = walk(&off);
            let n = (0..places.len()).filter(|&i| at(&seen, i)).count();
            let next = AtomicUsize::new(0);
            let best = std::thread::scope(|sc| { let w: Vec<_> = (0..3).map(|_| sc.spawn(|| { let mut b = None; while let Some(&x) = still.get(next.fetch_add(1, Relaxed)) { let o: Vec<u32> = off.iter().copied().filter(|&y| y != x).collect(); let (q, _) = walk(&o); b = b.max(Some(((0..places.len()).filter(|&i| at(&q, i)).count(), x))); } b })).collect(); w.into_iter().filter_map(|h| h.join().unwrap()).max() });
            println!("NOW\t{n}\tshut {}\tgiven {:?}", still.len(), given);
            if given.is_empty() {
                let p = Pieces(&f, seen.clone());
                if let Some(o) = std::env::var_os("SEEN") { let (open, mut b) = (walk(&[]).0, Vec::<u8>::new()); let q = Pieces(&f, open); for (gi, raw) in net.raw.iter().enumerate() { for n in 0..raw.node_count() as u32 { let c = raw.position(n); b.extend((gi as f32).to_le_bytes()); for v in c { b.extend(v.to_le_bytes()); } b.extend(((p.has(gi, n) as u8 + 2 * q.has(gi, n) as u8) as f32).to_le_bytes()); } } std::fs::write(o, b).unwrap(); return; }
                for d in &deeds { for q in &d.2 { if still.contains(&d.0) && !f.open.touches(&p, d.1, *q) { println!("FAR\t{}\t{q:?}", d.0); } } }
                for (gi, raw) in net.raw.iter().enumerate() { let t = raw.gates(); for (k, g) in t.gates.iter().enumerate() { if g.flags.iter().any(|x| still.contains(x)) {
                    let e: Vec<_> = t.edges.iter().filter(|e| e.2 as usize == k).collect();
                    let on: BTreeSet<u32> = e.iter().map(|e| e.0).filter(|&a| p.has(gi, a)).collect();
                    println!("SIDE\t{}\t{:?}\t{} steps from {} points, {} of them come to: {:?}; lever {:?} come to {:?}", g.id, g.kind, e.len(), e.iter().map(|e| e.0).collect::<BTreeSet<_>>().len(), on.len(), on.iter().take(4).map(|&n| raw.position(n)).collect::<Vec<_>>(), g.lever, g.lever.map(|l| f.open.touches(&p, raw.map, l)));
                } } }
            }
            let Some((m, x)) = best.filter(|b| b.0 > n) else {
                for i in (0..places.len()).filter(|&i| at(&open, i) && !at(&seen, i)) { println!("REST\t{}", places[i].id); }
                break
            };
            let g: Vec<String> = net.gates().filter(|g| g.watched_flags().any(|f| f == x)).map(|g| format!("{} {:?} {:?} {} {:?} front {:?} lever {:?} at {:?}", g.id, g.kind, g.flags, g.every, g.text, g.front, g.lever, g.at)).take(3).collect();
            println!("GIVE\t{x}\t+{}\t{}", m - n, g.join(" || "));
            given.push(x); off.retain(|&y| y != x);
        }
        return;
    }
    let mut runs = vec![("all".to_string(), every), ("shut".to_string(), shut)];
    runs.extend(lifts.iter().map(|(f, id)| (id.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("+"), vec![*f])));
    for (name, off) in runs {
        let (seen, still) = walk(&off);
        text += &format!("RUN\t{name}\t{}\t{}\t{}\n", (0..places.len()).filter(|&i| at(&open, i)).count(), (0..places.len()).filter(|&i| at(&seen, i)).count(), still.iter().map(|f| lifts.get(f).map_or_else(|| f.to_string(), |l| l.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("+"))).collect::<Vec<_>>().join(","));
        for i in (0..places.len()).filter(|&i| at(&open, i) && !at(&seen, i)) { text += &format!("LOST\t{name}\t{}\n", places[i].id); }
    }
    std::fs::write(&a[4], text).unwrap();
    eprintln!("done in {:.1} s", t.elapsed().as_secs_f32());
}
