//! The world a route's order is planned in (stage 71).
//!
//! The running game's graphs shut every lift, ladder and door the player
//! has not worked yet: live guidance stops there and says what to do. An
//! order looks further: what the player can open, call or ride on the way
//! is a way, and so is what a boss or a key among the stops opens once it
//! is reached. The graphs here are the same ones as read, filtered by a
//! state without a live inventory. A leg the guide has a way for now is
//! never taken from here ([`crate::order`]).

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};

use crate::coords::MapName;
use crate::order::{Stop, Unlock};
use crate::paths::beyond::Beyond;
use crate::paths::doors::{CRATER_WAY, STAR_FELL};
use crate::paths::{Graph, Link, World};
use crate::ways::{Gate, GateKind, STONESWORD_KEY, WorldState};

/// Worlds kept, newest last.
const KEEP: usize = 6;
/// A fog wall's boss is the boss place nearest to it, within this
/// (metres).
const BOSS_NEAR_M: f32 = 60.0;

/// The graphs as read and their connections, and the worlds made of them.
pub struct Planner {
    raw: Vec<Arc<Graph>>,
    links: Vec<Link>,
    made: Mutex<Vec<(WorldState, Arc<World>)>>,
}

/// A boss of the places list: its spot and the stops standing on it.
pub struct BossStops {
    pub map: MapName,
    pub at: [f32; 3],
    pub stops: Vec<usize>,
}

/// A key item (goods id) and the stops it lies at.
pub struct KeyStops {
    pub item: u32,
    pub stops: Vec<usize>,
}

impl Planner {
    pub fn new(raw: Vec<Arc<Graph>>, links: Vec<Link>) -> Planner {
        Planner {
            raw,
            links,
            made: Mutex::default(),
        }
    }

    /// Made of these very graphs.
    pub fn fits(&self, raw: &[Arc<Graph>]) -> bool {
        self.raw.len() == raw.len() && self.raw.iter().zip(raw).all(|(a, b)| Arc::ptr_eq(a, b))
    }

    fn gates(&self) -> impl Iterator<Item = &Gate> {
        self.raw
            .iter()
            .flat_map(|g| g.gates().gates.iter())
            .chain(self.links.iter().filter_map(|l| l.gate.as_ref()))
            .chain(self.raw.iter().flat_map(|g| g.beyond()).map(Beyond::gate))
    }

    /// The flags by which the gates to places without ground are done with.
    fn over(&self) -> impl Iterator<Item = u32> + '_ {
        let gates = self.raw.iter().flat_map(|g| g.beyond()).map(Beyond::gate);
        gates.flat_map(|g| g.unless.iter().copied())
    }

    /// The flags that say which state a city is in: never turned on here,
    /// since that takes its other half away.
    fn state_flags(&self) -> HashSet<u32> {
        self.gates()
            .filter(|g| g.kind.is_state())
            .flat_map(|g| g.flags.iter().copied())
            .collect()
    }

    /// The player's world for planning: on foot, with what they hold, and
    /// where a lift stands right now left out. A fall nobody proved is no
    /// way here either.
    pub fn now(&self, live: &WorldState) -> WorldState {
        let mut used: HashSet<u32> = HashSet::new();
        let mut counts = BTreeMap::new();
        for g in self.gates() {
            used.extend(g.flags.iter().chain(&g.during).chain(&g.unless));
            for r in g.requirements() {
                counts.insert(r.item, live.count(r.item).unwrap_or_default());
            }
            if let Some(a) = g.lift.as_ref().and_then(|l| l.activation.as_ref()) {
                used.insert(a.flag);
            }
        }
        used.extend(self.over());
        WorldState {
            known: live.known,
            flags: live.flags.intersection(&used).copied().collect(),
            items: live.items.clone(),
            inventory: None,
            counts: Some(counts),
            mounted: None,
            proven_falls: live.proven_falls_only(),
            met: Vec::new(),
            opens_only: Vec::new(),
        }
    }

    /// `now` with every gate open but the cities' states, and what a flag
    /// would shut still as it is now. Radahn's star has fallen: Nokron opens
    /// by it, and all it takes is the ground it hit.
    pub fn all(&self, now: &WorldState) -> WorldState {
        let keep = self.state_flags();
        let mut all = now.clone();
        if self.gates().any(|g| g.id == CRATER_WAY) {
            all.flags.insert(STAR_FELL);
        }
        let shut_by = self.gates().flat_map(|g| g.unless.iter().copied());
        all.opens_only = shut_by.filter(|f| !now.flags.contains(f)).collect();
        all.opens_only.sort_unstable();
        all.opens_only.dedup();
        for g in self.gates().filter(|g| !g.kind.is_state()) {
            all.flags
                .extend(g.watched_flags().filter(|f| !keep.contains(f)));
            for r in g.requirements() {
                let held = all.count(r.item).unwrap_or_default();
                all.count_item(r.item, r.count.saturating_sub(held));
            }
        }
        // That a gate leads nowhere any more opens nothing.
        for f in self.over().filter(|f| !now.flags.contains(f)) {
            all.flags.remove(&f);
        }
        all
    }

    /// The maps joined as `state` leaves them.
    pub fn world_in(&self, state: &WorldState) -> Arc<World> {
        if let Ok(made) = self.made.lock()
            && let Some((_, w)) = made.iter().find(|(s, _)| s == state)
        {
            return w.clone();
        }
        let graphs = std::thread::scope(|scope| {
            let each: Vec<_> = self
                .raw
                .iter()
                .map(|g| scope.spawn(|| g.with_state(state).map_or_else(|| g.clone(), Arc::new)))
                .collect();
            each.into_iter()
                .zip(&self.raw)
                .map(|(t, raw)| t.join().unwrap_or_else(|_| raw.clone()))
                .collect()
        });
        let links: Vec<Link> = self
            .links
            .iter()
            .filter_map(|l| l.allowed_direction(state))
            .collect();
        let world = Arc::new(World::new(graphs, &links));
        if let Ok(mut made) = self.made.lock() {
            if made.len() >= KEEP {
                made.remove(0);
            }
            made.push((state.clone(), world.clone()));
        }
        world
    }

    /// What the bosses and keys among the stops open of the gates shut
    /// `now`. A Stonesword Key is used up by one seal and opens none here.
    pub fn unlocks(
        &self,
        now: &WorldState,
        bosses: &[BossStops],
        keys: &[KeyStops],
    ) -> Vec<Unlock> {
        let keep = self.state_flags();
        let mut out: Vec<Unlock> = Vec::new();
        for (map, g) in self
            .raw
            .iter()
            .flat_map(|r| r.gates().gates.iter().map(|g| (r.map, g)))
        {
            let Some(b) = g.boss.filter(|_| g.kind == GateKind::Boss) else {
                continue;
            };
            if g.open_in(now) || g.flags.iter().any(|f| keep.contains(f)) {
                continue;
            }
            let d = |p: &[f32; 3]| {
                ((p[0] - b[0]).powi(2) + (p[1] - b[1]).powi(2) + (p[2] - b[2]).powi(2)).sqrt()
            };
            let Some(boss) = bosses
                .iter()
                .filter(|x| x.map == map && d(&x.at) <= BOSS_NEAR_M)
                .min_by(|x, y| d(&x.at).total_cmp(&d(&y.at)))
                .filter(|x| !x.stops.is_empty())
            else {
                continue;
            };
            let new = Unlock {
                stops: boss.stops.clone(),
                flags: g.flags.clone(),
                items: Vec::new(),
            };
            if !out.contains(&new) {
                out.push(new);
            }
        }
        let wanted: HashSet<u32> = self
            .gates()
            .filter(|g| !g.open_in(now))
            .flat_map(|g| g.keys())
            .filter(|&i| i != STONESWORD_KEY && !now.items.contains(&i))
            .collect();
        for k in keys.iter().filter(|k| wanted.contains(&k.item)) {
            out.push(Unlock {
                stops: k.stops.clone(),
                flags: Vec::new(),
                items: vec![k.item],
            });
        }
        out
    }
}

/// The stops standing on a spot (map pixel, height): the page copies the
/// spot into the waypoint, so only rounding is allowed for.
pub fn stops_at(stops: &[Stop], map: MapName, at: [f32; 3]) -> Vec<usize> {
    stops
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            s.map == map
                && (s.x - at[0]).abs() <= 0.5
                && (s.y - at[1]).abs() <= 0.5
                && s.h.is_none_or(|h| (h - at[2]).abs() <= 1.0)
        })
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stage 71: what is held counts as often as it is held, and mounting
    /// makes no other world to plan in.
    #[test]
    fn a_plan_counts_the_keys_held() {
        use crate::paths::GraphBuilder;
        use crate::ways::GateTable;
        let mut g = GraphBuilder::default();
        let a = g.add_node([0., 0., 0.]);
        let b = g.add_node([10., 0., 0.]);
        g.add_two_way(a, b);
        let seal = Gate {
            every: false,
            unless: Vec::new(),
            during: Vec::new(),
            id: 1,
            kind: GateKind::Seal,
            flags: vec![500],
            item: None,
            also: vec![STONESWORD_KEY],
            at: [5., 0., 0.],
            front: None,
            lever: None,
            boss: None,
            area: None,
            text: String::new(),
            source: "test".into(),
            hand: false,
            free: false,
            lift: None,
        };
        g.set_gates(GateTable {
            gates: vec![seal.clone()],
            edges: vec![(a, b, 0), (b, a, 0)],
            nodes: vec![],
        });
        let planner = Planner::new(vec![Arc::new(g.finish(MapName::Overworld))], vec![]);
        for held in 0..3 {
            let mut live = WorldState::observed();
            live.count_item(STONESWORD_KEY, held);
            let now = planner.now(&live);
            assert_eq!(now.count(STONESWORD_KEY), Some(held));
            assert_eq!(seal.items_held(&now), seal.items_held(&live));
            assert_eq!(seal.items_held(&now), held == 2, "{held} held");
            assert!(seal.items_held(&planner.all(&now)));
            live.mounted = Some(true);
            assert_eq!(planner.now(&live), now);
        }
    }
    /// With everything open, a connection its boss's death shuts stays as it
    /// is now, beside the fog the same flag opens.
    #[test]
    fn everything_open_shuts_nothing() {
        let gate = |flags: &[u32], unless: &[u32]| Gate {
            flags: flags.to_vec(),
            unless: unless.to_vec(),
            free: flags.is_empty(),
            ..Gate::transition(GateKind::Event, 1, [0.; 3], "test".into())
        };
        let (fog, into) = (gate(&[500], &[]), gate(&[], &[500]));
        let link = |gate: &Gate| {
            serde_json::from_value::<Link>(serde_json::json!({
                "from": {"map": "overworld", "at": [0., 0., 0.]},
                "to": {"map": "overworld", "at": [9., 0., 0.]},
                "kind": "portal", "two_way": false, "entity": 1, "source": "test", "gate": gate,
            }))
            .unwrap()
        };
        let planner = Planner::new(vec![], vec![link(&fog), link(&into)]);
        let mut live = WorldState::observed();
        let now = planner.now(&live);
        assert!(!fog.open_in(&now) && into.open_in(&now));
        let all = planner.all(&now);
        assert!(fog.open_in(&all) && into.open_in(&all));
        // Once he is dead it is gone, in the plan and with everything open.
        live.flags.insert(500);
        let now = planner.now(&live);
        assert!(!into.open_in(&now) && !into.open_in(&planner.all(&now)));
    }

    /// From a grace each, before they are beaten: the ways the travel hint
    /// looks for, with every door open.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn graces_lead_to_bosses_a_scene_carries_the_player_to() {
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let raw: Vec<_> = (MapName::ALL.into_iter())
            .filter_map(|m| graphs.raw(m, &|_| {}))
            .collect();
        let planner = Planner::new(raw, graphs.links().to_vec());
        let now = planner.now(&WorldState::observed());
        let world = planner.world_in(&planner.all(&now));
        for l in planner
            .links
            .iter()
            .filter(|l| l.gate.as_ref().is_some_and(|g| !g.unless.is_empty()))
        {
            let open = |s: &WorldState| l.available(false, s);
            assert!(
                !open(&now) || open(&planner.all(&now)),
                "{} {:?}",
                l.entity,
                l.name
            );
        }
        for id in [14000800, 34140850] {
            let shuts = |l: &&Link| l.gate.as_ref().is_some_and(|g| g.unless.contains(&id));
            let l = planner.links.iter().find(shuts).unwrap();
            // The First Step, to where the scene sets the player down.
            let r = world.find(
                MapName::Overworld,
                [3699.2, 7350.5, 92.0],
                true,
                l.to.map,
                [l.to.at[0], l.to.at[1]],
                Some(l.to.at[2]),
            );
            println!("{id} {:?}: {:?}", l.name, r.as_ref().map(|r| r.length_m));
            assert!(r.is_ok(), "{id}");
        }
    }

    use crate::navigate::{Graphs, Here};
    use crate::order::{Plan, Warps, order_table, table_planned};

    /// The owner's route through the academy (67 stops) and 150 stops of
    /// two big dungeons, on a built path folder. `CODEX_ROUTE_CASE` holds
    /// `paths/`, `data/items.json` and `quick-route-4.json`.
    #[test]
    #[ignore = "set CODEX_ROUTE_CASE to a folder with paths, items and the route"]
    fn the_academy_route_is_ordered_whole() {
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_ROUTE_CASE").unwrap());
        let json = |p: &str| -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(dir.join(p)).unwrap()).unwrap()
        };
        let mut graphs = Graphs::default();
        graphs.set_dir(Some(dir.join("paths")));
        let links = graphs.links().to_vec();
        let raw: Vec<_> = MapName::ALL
            .into_iter()
            .filter_map(|m| graphs.raw(m, &|_| {}))
            .collect();
        let planner = Planner::new(raw, links);
        // As the server asks: the guide's graphs first, the plan's after.
        let live = WorldState::observed();
        graphs.set_state(live.clone());
        let world = graphs.world(&|_| {});
        let now = planner.now(&live);
        // Kept from one question to the next, like the live world.
        planner.world_in(&now);
        let mut slowest = 0f32;
        let route: Vec<serde_json::Value> = json("quick-route-4.json")["waypoints"]
            .as_array()
            .unwrap()
            .clone();
        let academy: Vec<Stop> = route
            .iter()
            .map(|w| serde_json::from_value(w.clone()).unwrap())
            .collect();
        let many: Vec<Stop> = json("data/items.json")["entries"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|e| e["places"].as_array().unwrap())
            .filter(|p| p["block"] == "m14_00" || p["block"] == "m10_00")
            .filter_map(|p| serde_json::from_value(p.clone()).ok())
            .take(150)
            .collect();
        assert_eq!((academy.len(), many.len()), (67, 150));
        let wolf: Vec<usize> = (0..67)
            .filter(|&i| {
                route[i]["name"] == "Red Wolf of Radagon" || route[i]["name"] == "Memory Stone"
            })
            .collect();
        for (stops, wolf) in [(&academy, &wolf[..]), (&many, &[])] {
            let s = &stops[0];
            let from = Some(Here {
                map: s.map,
                at: [s.x, s.y, s.h.unwrap()],
                have_height: true,
            });
            let bosses: Vec<BossStops> = wolf
                .iter()
                .take(1)
                .map(|&i| BossStops {
                    map: stops[i].map,
                    at: [stops[i].x, stops[i].y, stops[i].h.unwrap()],
                    stops: wolf.to_vec(),
                })
                .collect();
            let world_in = |s: &WorldState| Some(planner.world_in(s));
            let plan = Plan {
                world_in: &world_in,
                live: live.clone(),
                now: now.clone(),
                all: planner.all(&now),
                unlocks: planner.unlocks(&now, &bosses, &[]),
            };
            let mut graph = |m| graphs.get(m, &|_| {});
            let warps = Warps::default();
            let t = table_planned(
                &mut graph,
                world.as_deref(),
                from,
                stops,
                &warps,
                Some(&plan),
            );
            let o = order_table(&t, stops, 0, crate::order::SOLVE_BUDGET);
            if !wolf.is_empty() {
                slowest = t.millis;
            }
            eprintln!(
                "{} stops: table {:.0} ms, solve {:.0} ms, {} searches, {} last, {:.0} m",
                stops.len(),
                t.millis,
                o.solve_ms,
                t.searches,
                o.unreachable.len(),
                o.length_m
            );
            assert_eq!(o.order.len(), stops.len());
            if !wolf.is_empty() {
                let mut o = o.clone();
                let raw = &mut |m| planner.raw.iter().find(|g| g.map == m).cloned();
                crate::order::explain_closed(&mut o, raw, from, stops, &now);
                for u in &o.unreachable {
                    let says = u.closed.as_ref().map(|c| (&c.says, c.at));
                    let w = &route[u.index];
                    eprintln!("last: {} {} {} {says:?}", w["id"], w["name"], u.reason);
                }
            }
            assert!(o.unreachable.iter().all(|u| u.reason != "budget"));
            if wolf.is_empty() {
                continue;
            }
            // Five stops only the wolf's fog holds back come after it.
            let at = |id: u64| {
                let i = route.iter().position(|w| w["id"] == id).unwrap();
                o.order.iter().position(|&x| x == i).unwrap()
            };
            let last = o.order.len() - o.unreachable.len();
            let fought = wolf
                .iter()
                .map(|&i| o.order.iter().position(|&x| x == i).unwrap())
                .min();
            for id in [54, 5, 26, 28, 1] {
                assert!(Some(at(id)) > fought && at(id) < last, "waypoint {id}");
            }
            // The crown (waypoint 9): up the lift and over the ledges. The
            // measured graph alone had no way to it, the calculated one has.
            assert!(at(9) < last);
            // The five of the stage's finding 3: what ground is near them.
            for id in [48u64, 39, 41, 44, 32] {
                let w = route.iter().find(|w| w["id"] == id).unwrap();
                let p: Stop = serde_json::from_value(w.clone()).unwrap();
                let open = planner.world_in(&plan.all);
                let g = open.graph_shared(p.map).unwrap();
                let near = [3.0f32, 8., 15., 30.].map(|r| {
                    g.node_near([p.x, p.y, p.h.unwrap()], r, 4.0)
                        .map(|n| (g.position(n), g.piece_size(n)))
                });
                eprintln!("{id} {} {:?}: {near:?}", w["name"], (p.x, p.y, p.h));
            }
        }
        // (Last: a busy PC fails this one, and the order counts too.)
        assert!(slowest < 2000., "{slowest:.0} ms");
    }
}
