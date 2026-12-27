// reach.rs : how many places the mod's own network reaches. Hooked into a copy of the source only, with near.rs behind spread.rs.
use super::*;
use crate::navigate::Graphs;
use crate::ways::WorldState;
use std::sync::atomic::Ordering::Relaxed;

/// All places with everything open, before (flag 300 off) and after the fire: metres from The First Step and from the nearest grace. REACH_OUT: state, start, place, metres.
#[test]
#[ignore = "asks"]
fn reach() {
    use crate::plan::Planner;
    const M: [MapName; 3] = [MapName::Overworld, MapName::Underground, MapName::Dlc]; let mut gs = Graphs::default(); gs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
    let raw: Vec<_> = M.iter().map(|&m| gs.raw(m, &|_| {}).unwrap()).collect(); assert!(gs.refused().is_empty(), "without the calculated network: {:?}", gs.refused()); let n = Planner::new(raw, gs.links().to_vec()); let all = n.all(&n.now(&WorldState::observed()));
    let pts: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(std::env::var("ROUTE_POINTS").unwrap()).unwrap()).unwrap(); let mut text = String::new();
    for (name, burnt) in [("before", false), ("after", true)] {
        let mut s = all.clone(); if burnt { s.flags.insert(300); } else { s.flags.remove(&300); }
        let w = n.world_in(&s); let ground = w.ground(None); let closed = w.closed_in(&s);
        let ends: Vec<_> = pts.iter().map(|x| { let m = match x["m"].as_str().unwrap() { "dlc" => MapName::Dlc, "underground" => MapName::Underground, _ => MapName::Overworld }; let p: Point = std::array::from_fn(|k| x["p"][k].as_f64().unwrap() as f32); w.end_node(m, Goal { at: [p[0], p[1]], h: Some(p[2]) }) }).collect();
        let first: Vec<_> = (0..pts.len()).filter(|&i| pts[i]["name"] == "The First Step").filter_map(|i| ends[i]).map(|e| (e.0, e.1)).collect(); let graces: Vec<_> = (0..pts.len()).filter(|&i| pts[i]["k"] == "grace").filter_map(|i| ends[i]).map(|e| (e.0, e.1)).collect();
        for (from, src) in [("first", &first), ("graces", &graces)] { let r = w.route_near(&ground, Some(&closed), src, &ends); let k = r.iter().filter(|x| x.0.is_finite()).count(); println!("REACH {name} {from}: {k} of {}", pts.len()); for (i, x) in r.iter().enumerate() { if x.0.is_finite() { text += &format!("{name}\t{from}\t{i}\t{:.0}\n", x.0); } } }
    }
    std::fs::write(std::env::var("REACH_OUT").unwrap(), text).unwrap();
}

/// From each grace by itself, everything open: how many places are reached, old network against new. A grace whose ways out are missing shows here and in no count that starts at the nearest grace.
#[test]
#[ignore = "asks"]
fn graces() {
    use crate::plan::Planner;
    let dir = std::env::var_os("CODEX_CARIA_PATHS").unwrap(); const M: [MapName; 3] = [MapName::Overworld, MapName::Underground, MapName::Dlc];
    let load = |v: &str| { unsafe { std::env::set_var("CODEX_EXACT_NET", v) }; let mut gs = Graphs::default(); gs.set_dir(Some(dir.clone().into())); let raw: Vec<_> = M.iter().map(|&m| gs.raw(m, &|_| {}).unwrap()).collect(); assert!(gs.refused().is_empty(), "without the calculated network: {:?}", gs.refused()); Planner::new(raw, gs.links().to_vec()) };
    let pts: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(std::env::var("ROUTE_POINTS").unwrap()).unwrap()).unwrap();
    let threads: usize = std::env::var("TN").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let nets = [load("0"), load("1")]; let mut res: Vec<Vec<Option<(usize, usize, Vec<bool>)>>> = vec![];
    for n in &nets {
        let all = n.all(&n.now(&WorldState::observed())); let w = n.world_in(&all); let ground = w.ground(None); let closed = w.closed_in(&all);
        let ends: Vec<std::sync::OnceLock<Option<(usize, u32)>>> = (0..pts.len()).map(|_| Default::default()).collect(); let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop { let i = next.fetch_add(1, Relaxed); if i >= pts.len() { break; } let x = &pts[i]; let m = match x["m"].as_str().unwrap() { "dlc" => MapName::Dlc, "underground" => MapName::Underground, _ => MapName::Overworld }; let p: Point = std::array::from_fn(|k| x["p"][k].as_f64().unwrap() as f32); let _ = ends[i].set(w.end_node(m, Goal { at: [p[0], p[1]], h: Some(p[2]) })); }); });
        let ends: Vec<_> = ends.into_iter().map(|c| c.into_inner().unwrap()).collect(); let graces: Vec<usize> = (0..pts.len()).filter(|&i| pts[i]["k"] == "grace").collect();
        let out: Vec<std::sync::OnceLock<Option<(usize, usize, Vec<bool>)>>> = graces.iter().map(|_| Default::default()).collect(); let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop { let k = next.fetch_add(1, Relaxed); if k >= graces.len() { break; } let g = graces[k];
            let _ = out[k].set(ends[g].map(|s| { let r = w.route_near(&ground, Some(&closed), &[(s.0, s.1)], &ends); let v: Vec<bool> = r.iter().map(|x| x.0.is_finite()).collect(); (g, v.iter().filter(|x| **x).count(), v) })); }); });
        res.push(out.into_iter().map(|c| c.into_inner().unwrap()).collect());
    }
    let names: Vec<usize> = (0..pts.len()).filter(|&i| pts[i]["k"] == "grace").collect();
    for (k, g) in names.iter().enumerate() { let c = |r: &Option<(usize, usize, Vec<bool>)>| r.as_ref().map_or(-1, |x| x.1 as i64); let (a, b) = (c(&res[0][k]), c(&res[1][k]));
        let lost: Vec<usize> = match (&res[0][k], &res[1][k]) { (Some(x), Some(y)) => (0..pts.len()).filter(|&i| x.2[i] && !y.2[i]).collect(), _ => vec![] };
        println!("OUTALL\t{g}\t{}\t{}\t{a}\t{b}\t{}\t{:?}", pts[*g]["name"].as_str().unwrap(), pts[*g]["m"].as_str().unwrap(), lost.len(), &lost[..]); }
}
