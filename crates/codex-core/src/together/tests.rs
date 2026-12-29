use super::*;
use crate::coords::MapName;

fn wp(name: &str, x: f32) -> Waypoint {
    let text = format!(r#"{{"name":"{name}","x":{x},"y":50.0,"map":"overworld"}}"#);
    serde_json::from_str(&text).unwrap()
}

struct Side {
    pair: Pair,
    store: Store,
    told: BTreeMap<Stamp, (Stamp, Stamp)>,
    inbox: Vec<Stop>,
    dir: PathBuf,
}

impl Side {
    fn new(name: &str) -> Side {
        let dir =
            std::env::temp_dir().join(format!("codex-together-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Side {
            pair: Pair::open(&dir.join("coop"), 7_001).unwrap(),
            store: Store::open(&dir),
            told: BTreeMap::new(),
            inbox: Vec::new(),
            dir,
        }
    }

    fn step(&mut self, now: u64) -> Vec<Stop> {
        let came = std::mem::take(&mut self.inbox);
        for s in &came {
            self.told.insert(s.id, (s.at, s.moved));
        }
        self.pair.sync(&mut self.store, "Ada", came, now);
        self.pair.news(&mut self.told).concat()
    }

    fn edit(&mut self, f: impl FnOnce(&mut Vec<Waypoint>)) {
        let id = self.pair.route().unwrap().to_string();
        let (_, mut file) = self.store.route_file(&id).unwrap();
        f(&mut file.waypoints);
        self.store.put_waypoints(&id, file.waypoints).unwrap();
    }

    fn names(&self) -> Vec<String> {
        let (_, f) = self.store.route_file(self.pair.route().unwrap()).unwrap();
        f.waypoints.iter().map(|w| w.name.clone()).collect()
    }
}

/// Both step until nothing is left to tell.
fn settle(a: &mut Side, b: &mut Side, now: u64) {
    for _ in 0..4 {
        let (from_a, from_b) = (a.step(now), b.step(now));
        b.inbox.extend(from_a);
        a.inbox.extend(from_b);
    }
    assert!(a.inbox.is_empty() && b.inbox.is_empty(), "still talking");
    assert_eq!(a.pair.sum(), b.pair.sum());
    assert_eq!(a.names(), b.names());
}

fn both(name: &str, first: &[&str]) -> (Side, Side) {
    let (mut a, mut b) = (
        Side::new(&format!("{name}-a")),
        Side::new(&format!("{name}-b")),
    );
    let mut own = NewRoute::named("My own");
    own.waypoints = first
        .iter()
        .zip(1..)
        .map(|(n, x)| wp(n, x as f32))
        .collect();
    let route = a.store.create_route(&own).unwrap();
    a.store.set_active(Some(&route.id)).unwrap();
    a.pair.switch(true, false, &a.store).unwrap();
    b.pair.switch(true, true, &b.store).unwrap();
    settle(&mut a, &mut b, 0);
    (a, b)
}

#[test]
fn who_begins_brings_the_route_and_both_follow_it() {
    let (a, b) = both("begin", &["One", "Two", "Three"]);
    assert_eq!(b.names(), ["One", "Two", "Three"]);
    // Followed at once on both sides, and the own route is untouched.
    assert_eq!(a.store.active_id(), a.pair.route());
    assert_eq!(b.store.active_id(), b.pair.route());
    assert_eq!(a.store.route_file("my-own").unwrap().1.waypoints.len(), 3);
}

#[test]
fn edits_at_the_same_time_both_stay() {
    let (mut a, mut b) = both("same-time", &["One", "Two", "Three"]);
    a.edit(|w| w.insert(1, wp("From A", 10.0)));
    b.edit(|w| {
        w.remove(0);
        w.push(wp("From B", 20.0));
        w.push(wp("B again", 21.0));
    });
    settle(&mut a, &mut b, 100);
    assert_eq!(a.names(), ["From A", "Two", "Three", "From B", "B again"]);
    // The same waypoint at once: one of the two names, the same for both.
    a.edit(|w| w[1].name = "Named by A".into());
    b.edit(|w| w[1].name = "Named by B".into());
    settle(&mut a, &mut b, 200);
    assert!(a.names()[1].starts_with("Named by"));
}

#[test]
fn a_move_and_a_rename_both_count_and_a_removed_one_stays_away() {
    let (mut a, mut b) = both("move", &["One", "Two", "Three", "Four"]);
    a.edit(|w| w.rotate_right(1)); // Four first
    b.edit(|w| w[3].name = "Last".into());
    settle(&mut a, &mut b, 100);
    assert_eq!(b.names(), ["Last", "One", "Two", "Three"]);
    a.edit(|w| w.swap(1, 2));
    b.edit(|w| {
        w.remove(1);
    });
    settle(&mut a, &mut b, 200);
    assert_eq!(a.names(), ["Last", "Two", "Three"]);
}

#[test]
fn a_lost_link_is_made_up_for() {
    let (mut a, mut b) = both("lost", &["One", "Two"]);
    a.edit(|w| w.push(wp("While away A", 30.0)));
    b.edit(|w| {
        w.remove(0);
    });
    // Both sent into nothing, and both games started anew.
    a.step(100);
    b.step(100);
    for s in [&mut a, &mut b] {
        s.told.clear();
        s.pair = Pair::open(&s.dir.join("coop"), 7_001).unwrap();
        s.store = Store::open(&s.dir);
        assert!(s.pair.on(), "remembered for this partner");
    }
    assert_ne!(a.pair.sum(), b.pair.sum());
    settle(&mut a, &mut b, 200);
    assert_eq!(a.names(), ["Two", "While away A"]);
}

#[test]
fn undo_takes_back_the_partners_change_only() {
    let (mut a, mut b) = both("undo", &["One", "Two", "Three"]);
    a.edit(|w| {
        w.remove(0);
        w.push(wp("New", 40.0));
        w[0].name = "Changed".into();
    });
    settle(&mut a, &mut b, 10_000);
    let note = b.pair.shown(true, &[]).notes.pop().unwrap();
    assert_eq!((note.added, note.removed, note.edited), (1, 1, 1));
    b.edit(|w| w.push(wp("Mine", 41.0)));
    settle(&mut a, &mut b, 20_000);
    // Changed again by A since: that one is not put back.
    a.edit(|w| w[0].name = "Changed twice".into());
    settle(&mut a, &mut b, 30_000);
    assert!(b.pair.ask_undo(note.id));
    settle(&mut a, &mut b, 40_000);
    assert_eq!(a.names(), ["One", "Changed twice", "Three", "Mine"]);
    assert!(!b.pair.ask_undo(note.id), "undone once");
}

#[test]
fn best_order_on_five_hundred() {
    let names: Vec<String> = (0..500).map(|i| format!("Stop {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let (mut a, mut b) = both("many", &refs);
    a.edit(|w| w.sort_by_key(|w| (w.x as u32 * 7_919) % 503));
    b.edit(|w| w.insert(250, wp("In between", 9.0)));
    settle(&mut a, &mut b, 100);
    assert_eq!(a.names().len(), 501);
    // One moved stop is one stop told, not five hundred.
    a.edit(|w| {
        let x = w.remove(400);
        w.insert(3, x);
    });
    assert_eq!(a.step(200).len(), 1);
}

#[test]
fn many_put_in_at_one_spot_keep_their_order() {
    let (mut a, mut b) = both("spot", &["One", "Two"]);
    for i in 0..80 {
        a.edit(|w| w.insert(1, wp(&format!("In {i}"), i as f32)));
        a.step(100 + i);
    }
    a.told.clear();
    settle(&mut a, &mut b, 1_000);
    let want: Vec<String> = (0..80).rev().map(|i| format!("In {i}")).collect();
    assert_eq!(b.names()[1..81], want);
}

#[test]
fn what_is_ones_own_stays_and_reached_is_told_by_stop() {
    let (mut a, mut b) = both("own", &["One", "Two", "Three"]);
    let id = b.pair.route().unwrap().to_string();
    let (_, f) = b.store.route_file(&id).unwrap();
    assert!(b.store.reach_next(&id, f.waypoints[0].id, 5));
    b.edit(|w| {
        let mut death = wp("Your runes", 77.0);
        (death.id, death.death) = (90, true);
        w.insert(1, death);
    });
    a.edit(|w| {
        w.remove(2);
    });
    settle_names(&mut a, &mut b);
    assert_eq!(a.names(), ["One", "Two"], "a death is told to nobody");
    assert_eq!(b.names(), ["One", "Your runes", "Two"]);
    let reached = b.pair.reached(&b.store);
    let ticks = a.pair.shown(true, &reached).reached;
    let (_, f) = a.store.route_file(a.pair.route().unwrap()).unwrap();
    assert_eq!(ticks, [f.waypoints[0].id]);
    assert!(f.progress.is_empty(), "reached is each player's own");
}

fn settle_names(a: &mut Side, b: &mut Side) {
    for _ in 0..4 {
        let (from_a, from_b) = (a.step(50), b.step(50));
        b.inbox.extend(from_a);
        a.inbox.extend(from_b);
    }
    assert_eq!(a.pair.sum(), b.pair.sum());
}

#[test]
fn deleting_the_route_ends_it_here_only() {
    let (mut a, mut b) = both("delete", &["One", "Two"]);
    let id = b.pair.route().unwrap().to_string();
    b.store.delete_route(&id).unwrap();
    assert!(b.step(100).is_empty());
    assert!(!b.pair.on());
    a.step(100);
    assert_eq!(a.names(), ["One", "Two"]);
    // On again: what the partner still has comes back.
    b.pair.switch(true, true, &b.store).unwrap();
    b.told.clear();
    a.told.clear();
    settle(&mut a, &mut b, 200);
    assert_eq!(b.names(), ["One", "Two"]);
}

#[test]
fn foreign_stops_are_checked_and_a_newer_file_is_left_alone() {
    let (mut a, _) = both("foreign", &["One"]);
    let sum = a.pair.sum();
    let ok = Stop {
        id: Stamp(900, 5),
        w: Some(wp("Fine", 5.0)),
        at: Stamp(900, 5),
        pos: 4.0,
        moved: Stamp(900, 5),
    };
    let bad = |f: &dyn Fn(&mut Stop)| {
        let mut s = ok.clone();
        f(&mut s);
        s
    };
    a.inbox = vec![
        bad(&|s| s.pos = f64::NAN),
        bad(&|s| s.at = Stamp(u64::MAX, 5)),
        bad(&|s| s.w = Some(wp("Off the map", 1e9))),
        bad(&|s| s.w.as_mut().unwrap().h = Some(1e20)),
    ];
    a.step(100);
    assert_eq!(a.pair.sum(), sum);
    // Never a death or a quest of the partner's.
    a.inbox = vec![bad(&|s| {
        let w = s.w.as_mut().unwrap();
        (w.death, w.needs, w.map) = (true, "x".into(), MapName::Dlc);
    })];
    a.step(200);
    let (_, f) = a.store.route_file(a.pair.route().unwrap()).unwrap();
    assert!(f.waypoints.iter().all(|w| !w.death && w.needs.is_empty()));
    assert_eq!(f.waypoints.len(), 2);

    let path = a.pair.path.clone();
    let newer = std::fs::read_to_string(&path)
        .unwrap()
        .replace("\"version\":1", "\"version\":2");
    std::fs::write(&path, &newer).unwrap();
    let mut p = Pair::open(path.parent().unwrap(), 7_001).unwrap();
    assert!(!p.on() && p.switch(true, false, &a.store).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), newer);
}
