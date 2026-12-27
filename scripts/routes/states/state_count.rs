//! Added by state-count/tools/build.sh, never committed: which places are reached in a state of the world, by a flood over both networks.
use super::*;
use crate::ways::{Gate, GateKind, WorldState};
use std::collections::{BTreeSet, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Mutex;

pub struct Place { pub id: String, pub map: MapName, pub p: Point, pub grace: bool }
pub struct Net { pub raw: Vec<Arc<Graph>>, pub links: Vec<Link>, made: Mutex<Vec<(usize, u64, Arc<Graph>)>>, all: Option<All> }
struct All { goal: Vec<Option<((usize, u32), bool)>> }
pub struct Seen(pub Vec<Vec<bool>>);

impl Net {
    pub fn new(raw: Vec<Arc<Graph>>, links: Vec<Link>) -> Net { Net { raw, links, made: Mutex::default(), all: None } }
    pub fn gates(&self) -> impl Iterator<Item = &Gate> { self.raw.iter().flat_map(|g| g.gates().gates.iter()).chain(self.links.iter().filter_map(|l| l.gate.as_ref())) }
    fn print(&self, g: &Graph, s: &WorldState) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for x in &g.gates().gates { (x.open_in(s), x.items_held(s), x.predicate(s) == crate::ways::actions::Truth::Yes, x.lift.as_ref().map(|l| (l.inactive(true, s), l.inactive(false, s)))).hash(&mut h); }
        g.open_shafts(s).hash(&mut h);
        for x in g.open_steps(s) { (x.0, x.1).hash(&mut h); }
        s.proven_falls_only().hash(&mut h);
        h.finish()
    }
    pub fn world(&self, s: &WorldState) -> World {
        let graphs = self.raw.iter().enumerate().map(|(i, g)| {
            let k = self.print(g, s);
            if let Some(x) = self.made.lock().unwrap().iter().find(|x| x.0 == i && x.1 == k) { return x.2.clone(); }
            let n = g.with_state(s).map_or_else(|| g.clone(), Arc::new);
            let mut m = self.made.lock().unwrap();
            // The first of each map stays: it is the open world, which most states share.
            if m.iter().filter(|x| x.0 == i).count() < 2 { m.push((i, k, n.clone())); }
            n
        }).collect();
        let links: Vec<Link> = self.links.iter().filter_map(|l| l.allowed_direction(s)).collect();
        World::new(graphs, &links)
    }
    /// Remembers where each place's way ends in this (open) world.
    pub fn learn(&mut self, w: &World, places: &[Place]) {
        self.all = Some(All { goal: places.iter().map(|p| w.goal_node(p)).collect() });
    }
    pub fn arrives(&self, w: &World, seen: &Seen, i: usize, p: &Place) -> bool {
        if let Some(Some((g, true))) = self.all.as_ref().map(|a| a.goal[i]) && seen.0[g.0][g.1 as usize] { return true; }
        w.goal_node(p).is_some_and(|(g, whole)| whole && seen.0[g.0][g.1 as usize])
    }
}

impl World {
    pub fn empty(&self) -> Seen { Seen(self.graphs.iter().map(|g| vec![false; g.pos.len()]).collect()) }
    fn goal_node(&self, p: &Place) -> Option<((usize, u32), bool)> {
        let gi = self.graph_of(p.map)?;
        let g = &self.graphs[gi];
        let n = g.goal_candidates([p.p[0], p.p[1]], Some(p.p[2])).first()?.1;
        Some(((gi, n), !g.short_of(g.position(n), [p.p[0], p.p[1]], Some(p.p[2]))))
    }
    /// Everything a walk from `from` comes to is added to `seen`. False: no ground there.
    pub fn grow(&self, seen: &mut Seen, map: MapName, from: Point) -> bool {
        let Some(gi) = self.graph_of(map) else { return false };
        let Some(&s) = self.graphs[gi].start_candidates(&from, true).first() else { return false };
        if std::mem::replace(&mut seen.0[gi][s as usize], true) { return true; }
        let mut stack = vec![(gi, s)];
        while let Some((g, n)) = stack.pop() {
            let graph = &self.graphs[g];
            for m in graph.edges(n) {
                if !seen.0[g][m as usize] && !graph.falls.obstructed(n, m) { seen.0[g][m as usize] = true; stack.push((g, m)); }
            }
            for &h in self.from_node.get(&(g, n)).into_iter().flatten() {
                let (g2, m) = self.hops[h].b;
                if !std::mem::replace(&mut seen.0[g2][m as usize], true) { stack.push((g2, m)); }
            }
        }
        true
    }
    /// How far the nearest reached ground is from a place (m, height as the search counts it).
    pub fn nearest_seen(&self, seen: &Seen, p: &Place) -> f32 {
        let Some(gi) = self.graph_of(p.map) else { return 999. };
        let g = &self.graphs[gi];
        g.near(p.p[0], p.p[1], GOAL_RADIUS_M).filter(|&n| seen.0[gi][n as usize]).map(|n| dist3(&g.position(n), &p.p)).fold(999., f32::min)
    }
    /// The mod's own search from place to place: on foot first, then over the rides. Arrived: metres, points with their map (0, 1, 2), notes.
    pub fn asked(&self, a: &Place, b: &Place) -> Result<(f32, Vec<[f32; 4]>, Vec<String>), String> {
        let code = |m: MapName| match m { MapName::Underground => 1., MapName::Dlc => 2., _ => 0. };
        let says = |n: &WayNote| format!("{:?} {} at {:.0},{:.0},{:.0}", n.kind, n.text.as_deref().unwrap_or(""), n.at[0], n.at[1], n.at[2]);
        let to = [b.p[0], b.p[1]];
        if a.map == b.map && let Some(g) = self.graph_at(a.map) && let Ok(f) = g.find(a.p, true, to, Some(b.p[2])) && !f.ends_short && !f.no_way_in {
            return Ok((f.length_m, f.nodes().iter().map(|&n| { let p = g.position(n); [p[0], p[1], p[2], code(a.map)] }).collect(), f.notes.iter().map(says).collect()));
        }
        match self.find(a.map, a.p, true, b.map, to, Some(b.p[2])) {
            Ok(f) if !f.no_way_in && f.parts.iter().all(|p| !p.ends_short) => Ok((f.length_m, f.parts.iter().flat_map(|p| { let g = self.graph_at(p.map).unwrap(); p.nodes().iter().map(move |&n| { let q = g.position(n); [q[0], q[1], q[2], code(p.map)] }) }).collect(), f.parts.iter().flat_map(|p| p.notes.iter().map(says)).collect())),
            Ok(f) => Err(if f.no_way_in { "stops at a drop".into() } else { "ends short".into() }),
            Err(e) => Err(e.as_str().into()),
        }
    }
    pub fn goal_seen(&self, seen: &Seen, p: &Place) -> bool { self.goal_node(p).is_some_and(|(g, ok)| ok && seen.0[g.0][g.1 as usize]) }
    pub fn far_from(&self, seen: &Seen, map: MapName, at: Point, m: f32) -> bool {
        let Some(gi) = self.graph_of(map) else { return true };
        let g = &self.graphs[gi];
        !g.near(at[0], at[1], m).any(|n| seen.0[gi][n as usize] && dist3(&g.position(n), &at) <= m)
    }
    pub fn touches(&self, seen: &dyn Reached, map: MapName, at: Point) -> bool {
        let Some(gi) = self.graph_of(map) else { return false };
        let g = &self.graphs[gi];
        g.near(at[0], at[1], END_HOP_M).any(|n| seen.has(gi, n) && (g.position(n)[2] - at[2]).abs() <= START_HEIGHT_M && dist2(&g.position(n), &at) <= END_HOP_M)
    }
}

/// What a player standing on `seen` can open himself now: the flags of those gates.
pub fn openable(net: &Net, w: &World, seen: &dyn Reached, s: &WorldState, deny: &HashSet<u32>, events: bool) -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    let mut add = |g: &Gate| { if !g.flags.iter().any(|f| deny.contains(f)) { out.extend(if g.every { g.flags.clone() } else { g.flags.iter().take(1).copied().collect() }); } };
    let shut = |g: &Gate| !g.kind.is_state() && !g.flags.is_empty() && !g.free && !g.open_in(s) && g.predicate(s) != crate::ways::actions::Truth::Yes;
    for raw in &net.raw {
        let gi = w.graph_of(raw.map).unwrap();
        let t = raw.gates();
        let mut done = HashSet::new();
        for &(a, b, id) in &t.edges {
            let g = &t.gates[id as usize];
            if done.contains(&id) || !shut(g) { continue; }
            let here = seen.has(gi, a);
            let ok = match g.kind {
                GateKind::Lever => g.lever.is_some_and(|l| w.touches(seen, raw.map, l)),
                GateKind::Event | GateKind::Flood => g.lever.map_or(here && events, |l| w.touches(seen, raw.map, l)),
                GateKind::Lift | GateKind::Ladder | GateKind::Door | GateKind::Scripted | GateKind::Wall => here,
                _ => here && g.passable_closed(s, &raw.position(a), &raw.position(b)),
            };
            if ok { done.insert(id); add(g); }
        }
    }
    for l in &net.links {
        let Some(g) = l.gate.as_ref().filter(|g| shut(g)) else { continue };
        if g.lift.is_some() && (w.touches(seen, l.from.map, l.from.at) || l.two_way && w.touches(seen, l.to.map, l.to.at)) { add(g); }
    }
    out.extend(switched_on(net, w, seen, s).into_iter().filter(|f| !deny.contains(f)));
    out
}

/// The flags of the lifts that stand still until a player has boarded at their other stop, where that stop is come to. A lift locked at both ends is switched on at its foot, unless a boss's flag does it: that one the boss's own gate brings.
pub fn switched_on(net: &Net, w: &World, seen: &dyn Reached, s: &WorldState) -> BTreeSet<u32> {
    use crate::ways::actions::Locked;
    let boss: HashSet<u32> = net.gates().filter(|g| g.kind == GateKind::Boss).flat_map(|g| g.flags.iter().copied()).collect();
    let mut out = BTreeSet::new();
    let mut ask = |g: &Gate, top: (MapName, Point), foot: (MapName, Point)| {
        let Some((l, a)) = g.lift.as_ref().and_then(|l| Some((l, l.activation.as_ref()?))) else { return };
        if s.flags.contains(&a.flag) || a.locked == Locked::Both && boss.contains(&a.flag) { return; }
        let (end, lever) = if a.locked == Locked::Lower { (top, l.upper) } else { (foot, l.lower) };
        if w.touches(seen, end.0, end.1) || lever.is_some_and(|p| w.touches(seen, end.0, p)) { out.insert(a.flag); }
    };
    for raw in &net.raw { for g in &raw.gates().gates { if let Some((u, l)) = g.lift.as_ref().and_then(|l| Some((l.upper?, l.lower?))) { ask(g, (raw.map, u), (raw.map, l)); } } }
    for l in &net.links { if let Some(g) = &l.gate {
        let (a, b) = ((l.from.map, l.from.at), (l.to.map, l.to.at));
        if a.1[2] > b.1[2] { ask(g, a, b) } else { ask(g, b, a) }
    } }
    out
}

/// What a first-time player who has been to `seen` has opened: only from the side the game opens it from. A ladder is let down from its top, a door with a front from there, a lever's gate where the lever stands. What an event opens is not guessed: `deeds` says for its flag where a player has to have been, all of these spots.
pub fn opened(net: &Net, w: &World, seen: &dyn Reached, s: &WorldState, deeds: &[(u32, MapName, Vec<Point>)]) -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    let done = |g: &Gate| g.flags.is_empty() || g.flags.iter().all(|f| s.flags.contains(f));
    for raw in &net.raw {
        let gi = w.graph_of(raw.map).unwrap();
        let t = raw.gates();
        let mut had = HashSet::new();
        for g in &t.gates { if !done(g) && g.lever.is_some_and(|l| w.touches(seen, raw.map, l)) { out.extend(&g.flags); } }
        for &(a, b, id) in &t.edges {
            let g = &t.gates[id as usize];
            if had.contains(&id) || done(g) || !seen.has(gi, a) { continue; }
            let (p, q) = (raw.position(a), raw.position(b));
            let ok = match g.kind {
                GateKind::Ladder => p[2] > q[2],
                GateKind::Door | GateKind::Wall => true,
                GateKind::OneWay | GateKind::Key | GateKind::Seal | GateKind::Boss => g.passable_closed(s, &p, &q),
                _ => false,
            };
            if ok { had.insert(id); out.extend(&g.flags); }
        }
    }
    for l in &net.links {
        let Some(g) = l.gate.as_ref().filter(|g| (matches!(g.kind, GateKind::Key | GateKind::Scripted) || g.lever.is_some()) && !done(g)) else { continue };
        if g.lever.map_or_else(|| w.touches(seen, l.from.map, l.from.at), |p| w.touches(seen, l.from.map, p)) { out.extend(&g.flags); }
    }
    for (f, m, at) in deeds { if at.iter().all(|p| w.touches(seen, *m, *p)) { out.insert(*f); } }
    out.extend(switched_on(net, w, seen, s));
    out.retain(|f| !s.flags.contains(f));
    out
}

pub trait Reached { fn has(&self, map: usize, node: u32) -> bool; }
impl Reached for Seen { fn has(&self, m: usize, n: u32) -> bool { self.0[m][n as usize] } }

/// A network shrunk to what matters for doors: pieces in which every point leads to every other over steps no gate holds, the one-way steps between them, and the steps and rides a gate holds.
pub struct Fast { piece: Vec<Vec<u32>>, first: Vec<u32>, to: Vec<u32>, gated: HashMap<u32, Vec<u32>>, held: Vec<Held>, pub goal: Vec<Option<u32>>, pub start: Vec<Option<u32>>, pub open: World }
struct Held { to: u32, a: Point, b: Point, map: usize, gates: Vec<u16>, link: Option<(usize, bool)> }
pub struct Pieces<'a>(pub &'a Fast, pub Vec<bool>);
impl Reached for Pieces<'_> { fn has(&self, m: usize, n: u32) -> bool { self.1[self.0.piece[m][n as usize] as usize] } }

impl Fast {
    pub fn new(net: &Net, all: &WorldState, places: &[Place]) -> Fast {
        let w = net.world(all);
        let kept: Vec<(usize, bool)> = net.links.iter().enumerate().filter(|(_, l)| l.allowed_direction(all).is_some()).map(|(i, l)| (i, !l.available(false, all))).collect();
        let off: Vec<u32> = w.graphs.iter().scan(0, |s, g| { let o = *s; *s += g.pos.len() as u32; Some(o) }).collect();
        let n: usize = w.graphs.iter().map(|g| g.pos.len()).sum();
        let mut gate: HashMap<(u32, u32), Vec<u16>> = HashMap::new();
        let mut has = vec![false; n];
        for (i, raw) in net.raw.iter().enumerate() { let gi = w.graph_of(raw.map).unwrap(); assert!(gi == i); for &(a, b, id) in &raw.gates().edges { gate.entry((a + off[gi], b + off[gi])).or_default().push(id); has[(a + off[gi]) as usize] = true; } }
        // The free steps in one list, the held ones apart.
        let (mut first, mut to, mut held) = (Vec::with_capacity(n + 1), Vec::new(), Vec::new());
        let mut hops: Vec<(u32, u32, usize, bool)> = Vec::new();
        for h in &w.hops { let (i, swapped) = kept[h.link]; hops.push((off[h.a.0] + h.a.1, off[h.b.0] + h.b.1, i, h.back != swapped)); }
        let mut free: HashMap<u32, Vec<u32>> = HashMap::new();
        for &(a, b, i, back) in &hops { if net.links[i].gate.is_none() { free.entry(a).or_default().push(b); } else { held.push((a, b, vec![], Some((i, back)))); } }
        for (gi, g) in w.graphs.iter().enumerate() {
            for a in 0..g.pos.len() as u32 {
                first.push(to.len() as u32);
                let u = a + off[gi];
                for b in g.edges(a) {
                    if g.falls.obstructed(a, b) { continue; }
                    let v = b + off[gi];
                    match has[u as usize].then(|| gate.get(&(u, v))).flatten() { Some(ids) => held.push((u, v, ids.clone(), None)), None => to.push(v) }
                }
                if let Some(l) = free.get(&u) { to.extend(l); }
            }
        }
        first.push(to.len() as u32);
        let (id, count) = pieces(&first, &to);
        // The steps between the pieces.
        let mut e: Vec<(u32, u32)> = Vec::new();
        for u in 0..n { for &v in &to[first[u] as usize..first[u + 1] as usize] { if id[u] != id[v as usize] { e.push((id[u], id[v as usize])); } } }
        e.sort_unstable(); e.dedup();
        let mut f2 = vec![0u32; count + 1];
        for x in &e { f2[x.0 as usize + 1] += 1; }
        for i in 0..count { f2[i + 1] += f2[i]; }
        let at = |u: u32| { let gi = off.partition_point(|&o| o <= u) - 1; (gi, u - off[gi]) };
        let mut gated: HashMap<u32, Vec<u32>> = HashMap::new();
        let held: Vec<Held> = held.into_iter().filter(|h| id[h.0 as usize] != id[h.1 as usize]).map(|(a, b, gates, link)| { let ((ga, na), (gb, nb)) = (at(a), at(b)); (id[a as usize], Held { to: id[b as usize], a: w.graphs[ga].pos[na as usize], b: w.graphs[gb].pos[nb as usize], map: ga, gates, link }) }).enumerate().map(|(i, (a, h))| { gated.entry(a).or_default().push(i as u32); h }).collect();
        let node = |x: (usize, u32)| id[(off[x.0] + x.1) as usize];
        let goal = places.iter().map(|p| w.goal_node(p).filter(|g| g.1).map(|g| node(g.0))).collect();
        let start = places.iter().map(|p| { let gi = w.graph_of(p.map)?; Some(node((gi, *w.graphs[gi].start_candidates(&p.p, true).first()?))) }).collect();
        let piece = w.graphs.iter().enumerate().map(|(gi, g)| id[off[gi] as usize..off[gi] as usize + g.pos.len()].to_vec()).collect();
        Fast { piece, first: f2, to: e.into_iter().map(|x| x.1).collect(), gated, held, goal, start, open: w }
    }
    pub fn size(&self) -> (usize, usize, usize) { (self.first.len() - 1, self.to.len(), self.held.len()) }
    /// Which held steps can be taken in a state.
    pub fn passes(&self, net: &Net, s: &WorldState) -> Vec<bool> {
        let open: Vec<Vec<bool>> = net.raw.iter().map(|g| g.gates().gates.iter().map(|x| x.open_in(s)).collect()).collect();
        self.held.iter().map(|h| match h.link { Some((i, back)) => net.links[i].available(back, s), None => h.gates.iter().all(|&g| open[h.map][g as usize] || net.raw[h.map].gates().gates[g as usize].passable_closed(s, &h.a, &h.b)) }).collect()
    }
    pub fn grow(&self, pass: &[bool], seen: &mut [bool], from: u32) {
        if std::mem::replace(&mut seen[from as usize], true) { return; }
        let mut stack = vec![from];
        while let Some(u) = stack.pop() {
            let free = self.to[self.first[u as usize] as usize..self.first[u as usize + 1] as usize].iter().copied();
            let kept = self.gated.get(&u).into_iter().flatten().filter(|&&h| pass[h as usize]).map(|&h| self.held[h as usize].to);
            for v in free.chain(kept) { if !std::mem::replace(&mut seen[v as usize], true) { stack.push(v); } }
        }
    }
}

/// Strongly connected pieces (Tarjan, without recursion).
fn pieces(first: &[u32], to: &[u32]) -> (Vec<u32>, usize) {
    let n = first.len() - 1;
    let (mut id, mut low, mut num) = (vec![u32::MAX; n], vec![0u32; n], vec![u32::MAX; n]);
    let (mut stack, mut work, mut t, mut c) = (Vec::new(), Vec::new(), 0u32, 0u32);
    for r in 0..n as u32 {
        if num[r as usize] != u32::MAX { continue; }
        work.push((r, first[r as usize])); num[r as usize] = t; low[r as usize] = t; t += 1; stack.push(r);
        while let Some(&mut (u, ref mut k)) = work.last_mut() {
            if *k < first[u as usize + 1] {
                let v = to[*k as usize]; *k += 1;
                if num[v as usize] == u32::MAX { num[v as usize] = t; low[v as usize] = t; t += 1; stack.push(v); work.push((v, first[v as usize])); }
                else if id[v as usize] == u32::MAX { low[u as usize] = low[u as usize].min(num[v as usize]); }
            } else {
                work.pop();
                if let Some(&(p, _)) = work.last() { low[p as usize] = low[p as usize].min(low[u as usize]); }
                if low[u as usize] == num[u as usize] { loop { let v = stack.pop().unwrap(); id[v as usize] = c; if v == u { break; } } c += 1; }
            }
        }
    }
    (id, c as usize)
}

/// Every door, fog and key door with a front, shut alone (its key held): can a player go through it from the front? Walks the ground within 14 m of the door, from the points a passable step leaves. Columns: id, kind, depth reached behind the door shut and open (m), steps held, passable from the front, those of them that end where every step on is held as well.
pub fn fronts(net: &Net, all: &WorldState) -> Vec<(u32, String, Vec<u32>, f32, f32, usize, usize, usize, Point)> {
    let mut out = vec![];
    let open = net.world(all);
    for raw in &net.raw {
        let g = &open.graphs[open.graph_of(raw.map).unwrap()];
        let t = raw.gates();
        for (k, gate) in t.gates.iter().enumerate() {
            let Some(f) = gate.front.filter(|_| matches!(gate.kind, GateKind::OneWay | GateKind::Key | GateKind::Boss) && !gate.flags.is_empty()) else { continue };
            let mut s = all.clone();
            for x in &gate.flags { s.flags.remove(x); }
            let side = |n: u32| { let p = g.position(n); (p[0] - gate.at[0]) * f[0] + (p[1] - gate.at[1]) * f[1] };
            let mine: HashMap<(u32, u32), bool> = t.edges.iter().filter(|e| e.2 as usize == k).map(|&(a, b, _)| ((a, b), gate.passable_closed(&s, &g.position(a), &g.position(b)))).collect();
            // Other doors that hang on the same flag stand in the same doorway.
            let twin: HashSet<(u32, u32)> = t.edges.iter().filter(|e| e.2 as usize != k).filter(|&&(a, b, id)| { let o = &t.gates[id as usize]; !o.open_in(&s) && o.open_in(all) && !o.passable_closed(&s, &g.position(a), &g.position(b)) }).map(|&(a, b, _)| (a, b)).collect();
            let pass = |a: u32, b: u32| mine.get(&(a, b)).copied().unwrap_or(true) && !twin.contains(&(a, b)) && !g.falls.obstructed(a, b);
            let from: Vec<u32> = mine.keys().filter(|e| side(e.0) > 0. && side(e.1) <= side(e.0)).map(|e| e.0).collect();
            let deep = |held: bool| {
                let (mut seen, mut stack, mut d): (HashSet<u32>, Vec<u32>, f32) = (from.iter().copied().collect(), from.clone(), 0.);
                while let Some(a) = stack.pop() {
                    d = d.max(-side(a));
                    for b in g.edges(a) {
                        if (!held || pass(a, b)) && dist3(&g.position(b), &gate.at) < 14. && seen.insert(b) { stack.push(b); }
                    }
                }
                d
            };
            let through: Vec<u32> = mine.iter().filter(|(_, p)| **p).map(|(e, _)| e.1).collect();
            let stuck = through.iter().filter(|&&b| !g.edges(b).any(|c| pass(b, c) && side(c) < side(b))).count();
            out.push((gate.id, format!("{:?}", gate.kind), gate.flags.clone(), deep(true), deep(false), mine.len(), through.len(), stuck, gate.at));
        }
    }
    out
}
