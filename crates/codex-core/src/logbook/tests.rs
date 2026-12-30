//! The recorder from made-up streams of readings and flags.

use super::*;
use crate::coords::{Global, Layer};
use crate::tracker::{Debug, MapPoint};

const T0: u64 = 1_797_030_000_000;
const MARGIT_NPC: i32 = 21000000;

/// A made-up world: two regions, three graces, a boss with its reward,
/// an item, a cave and a questline.
fn catalog() -> Catalog {
    let places = r#"{"places": [
        {"id": "g1", "kind": "grace", "name": "Elleh Grace", "map": "overworld", "x": 3600, "y": 7200, "flags": [71001], "region": "Limgrave"},
        {"id": "g2", "kind": "grace", "name": "Hill Grace", "map": "overworld", "x": 3300, "y": 6800, "flags": [71002], "region": "Stormhill"},
        {"id": "g3", "kind": "grace", "name": "Cave Grace", "map": "overworld", "x": 3650, "y": 7050, "flags": [73103], "region": "Limgrave", "dungeon": "m31_03"},
        {"id": "g4", "kind": "grace", "name": "River Grace", "map": "underground", "x": 5000, "y": 6300, "flags": [71200], "region": "Siofra River"},
        {"id": "b60510", "kind": "boss", "name": "Margit", "map": "overworld", "x": 3312, "y": 6828, "flags": [60510], "region": "Stormhill"},
        {"id": "b31030", "kind": "boss", "name": "Cave Beast", "map": "overworld", "x": 3650, "y": 7050, "flags": [31030], "region": "Limgrave", "inner": [3591, 6959, 88]},
        {"id": "p1", "kind": "church", "name": "Church", "map": "overworld", "x": 3670, "y": 7210, "flags": [1]}
    ]}"#;
    let items = r#"{"entries": [
        {"flag": 100, "kind": "ground", "items": [{"name": "Kukri", "n": 4}], "places": [{"block": "m60_42_36", "map": "overworld", "x": 3610, "y": 7190}]},
        {"flag": 101, "kind": "chest", "items": [{"name": "Rune Arc", "n": 1}, {"name": "Smithing Stone", "n": 2}], "places": [{"block": "m31_03", "dungeon": "m31_03"}]},
        {"flag": 60510, "kind": "reward", "npc": 21000000, "items": [{"name": "Talisman Pouch", "n": 1}], "places": [{"block": "m60_42_36", "map": "overworld", "x": 3312, "y": 6828}]}
    ], "dungeons": [{"id": "m31_03", "name": "Groveside Cave", "map": "overworld", "x": 3650, "y": 7050}],
       "areas": [{"id": "m10_00", "name": "Stormveil Castle"}]}"#;
    let quests = r#"{"lines": [
        {"id": "ranni", "name": "Ranni", "steps": [
            {"text": "Meet her", "kind": "step", "done": [[500]]},
            {"text": "Take the ring", "kind": "step", "done": [[501, -502]]}
        ], "ends": [{"text": "The stars", "kind": "done", "when": [[503]]}]}
    ]}"#;
    Catalog::from_lists(
        Some(items.as_bytes()),
        Some(places.as_bytes()),
        Some(quests.as_bytes()),
    )
}

fn who() -> Character {
    Character::new(2, "Tester")
}

/// A position on a map (live), at height `h`.
fn at(t: u64, map: MapName, x: f32, y: f32, h: f32) -> Position {
    Position {
        status: Status::Tracking,
        unix_ms: t,
        block: "m60_42_36_00".into(),
        frame: "m60_42_36_00".into(),
        frame_uncertain: false,
        settling: false,
        local: [0.0; 3],
        global: Some(Global {
            grid_area: 60,
            x: 0.0,
            y: h,
            z: 0.0,
        }),
        layer: Layer::Overworld,
        map: Some(MapPoint {
            name: map,
            x,
            y,
            live: true,
        }),
        inside: None,
        apart: false,
        debug: Debug::default(),
    }
}

/// In a small dungeon: the land's last point stays, `inside` is the real
/// one.
fn inside(t: u64, block: &str, x: f32, y: f32) -> Position {
    let mut p = at(t, MapName::Overworld, 3649.0, 7047.0, 88.0);
    p.block = block.into();
    p.layer = Layer::Dungeon;
    if let Some(m) = p.map.as_mut() {
        m.live = false;
    }
    p.inside = Some(MapPoint {
        name: MapName::Overworld,
        x,
        y,
        live: true,
    });
    p
}

fn loading(t: u64) -> Position {
    Position::with_status(Status::NoPlayer, t)
}

struct Run {
    rec: Recorder,
    live: Live,
    flags: Arc<Vec<u32>>,
    t: u64,
}

impl Run {
    fn new(dir: Option<&Path>) -> Run {
        let mut rec = Recorder::new(dir);
        rec.catalog = catalog();
        rec.switch(&who(), T0);
        Run {
            rec,
            live: Live {
                level: Some(10),
                ..Default::default()
            },
            flags: Arc::new(vec![1, 71001]),
            t: T0,
        }
    }

    fn feed(&mut self, p: Position) -> Change {
        self.t = p.unix_ms;
        let flags = self.flags.clone();
        let live = self.live.clone();
        self.rec.step(&Reading {
            position: &p,
            live: Some(&live),
            flags: Some(&flags),
            routes: None,
        })
    }

    /// Walks in a straight line from (x0, y0) to (x1, y1) at `speed`
    /// metres a second, a reading every 100 ms.
    fn walk(&mut self, from: [f32; 2], to: [f32; 2], speed: f32) {
        let len = (to[0] - from[0]).hypot(to[1] - from[1]);
        let steps = (len / (speed * 0.1)).ceil() as u32;
        for i in 0..=steps {
            let f = i as f32 / steps as f32;
            let t = self.t + 100;
            self.feed(at(
                t,
                MapName::Overworld,
                from[0] + (to[0] - from[0]) * f,
                from[1] + (to[1] - from[1]) * f,
                100.0,
            ));
        }
    }

    fn set_flags(&mut self, add: &[u32]) {
        let mut f = (*self.flags).clone();
        f.extend_from_slice(add);
        f.sort_unstable();
        f.dedup();
        self.flags = Arc::new(f);
    }

    fn overview(&self) -> Overview {
        self.rec.overview(Some(&self.live), &BTreeMap::new())
    }

    fn totals(&self) -> TotalsView {
        self.overview().totals.unwrap()
    }

    fn kinds(&self) -> Vec<String> {
        let mut e = self.rec.events(&[], None, 1000).events;
        e.reverse();
        e.into_iter().map(|e| e.kind).collect()
    }

    fn last(&self, kind: &str) -> Event {
        self.rec.events(&[kind], None, 1).events.remove(0)
    }
}

/// A fresh folder next to the test binary (not in the system temp folder).
fn scratch(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let dir = exe.parent().unwrap().join("codex-logbook-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn walking_and_riding_are_counted_apart() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3700.0, 7200.0], 2.0);
    let t = r.totals();
    assert!(near(t.walked_m, 100.0, 1.5), "walked {}", t.walked_m);
    assert_eq!(t.ridden_m, 0.0);
    r.live.mounted = true;
    r.walk([3700.0, 7200.0], [3700.0, 7400.0], 15.0);
    let t = r.totals();
    assert!(near(t.walked_m, 100.0, 1.5));
    assert!(near(t.ridden_m, 200.0, 2.0), "ridden {}", t.ridden_m);
    // Standing and jitter count nothing.
    r.live.mounted = false;
    for i in 0..50 {
        let t = r.t + 100;
        let j = if i % 2 == 0 { 0.3 } else { -0.3 };
        r.feed(at(t, MapName::Overworld, 3700.0 + j, 7400.0, 100.0));
    }
    assert!(near(r.totals().walked_m, 100.0, 1.5));
    // The time in the world, by region (Elleh's grace is nearest).
    let o = r.overview();
    assert!(o.totals.as_ref().unwrap().play_seconds >= 50);
    assert_eq!(o.regions[0].region, "Limgrave");
    assert!(o.regions[0].play_seconds >= 50);
}

#[test]
fn only_time_and_metres_are_told_slowly() {
    let mut r = Run::new(None);
    r.feed(at(T0 + 100, MapName::Overworld, 3600.0, 7200.0, 100.0));
    // Time passing and metres walked: the pages may wait.
    let c = r.feed(at(T0 + 1100, MapName::Overworld, 3602.0, 7200.0, 100.0));
    assert_eq!(c, Change::Slow);
    // The game's play time moves with every reading.
    r.live.play_ms = Some(5_000);
    r.feed(at(T0 + 2100, MapName::Overworld, 3604.0, 7200.0, 100.0));
    r.live.play_ms = Some(6_000);
    let c = r.feed(at(T0 + 3100, MapName::Overworld, 3606.0, 7200.0, 100.0));
    assert_eq!(c, Change::Slow);
    // A death or a level is news.
    r.live.deaths += 1;
    let c = r.feed(at(T0 + 4100, MapName::Overworld, 3608.0, 7200.0, 100.0));
    assert_eq!(c, Change::Now);
    r.live.level = Some(11);
    let c = r.feed(at(T0 + 5100, MapName::Overworld, 3610.0, 7200.0, 100.0));
    assert_eq!(c, Change::Now);
}

#[test]
fn the_overview_tells_how_many_events_there_are() {
    let mut r = Run::new(None);
    assert_eq!(r.overview().events_count, 0);
    assert_eq!(r.overview().events_newest, None);
    r.live.deaths += 1;
    r.feed(at(T0 + 100, MapName::Overworld, 3600.0, 7200.0, 100.0));
    r.live.deaths += 1;
    r.feed(at(T0 + 2100, MapName::Overworld, 3600.0, 7200.0, 100.0));
    let all = r.rec.events(&[], None, 500);
    let o = r.overview();
    assert_eq!(o.events_count, all.events.len());
    assert!(o.events_count >= 1);
    assert_eq!(o.events_newest, Some(all.events[0].t));
}

#[test]
fn the_game_play_time_wins_when_read() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3620.0, 7200.0], 2.0);
    assert!(r.totals().play_seconds < 60);
    r.live.play_ms = Some(123_456_000);
    assert_eq!(r.totals().play_seconds, 123_456);
}

#[test]
fn the_trail_is_thinned_and_split_at_warps_and_loads() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3700.0, 7200.0], 2.0);
    let tr = r.rec.trail(MapName::Overworld, None);
    assert_eq!(tr.pieces.len(), 1);
    // A point every 5 m: about 21 over 100 m.
    let n = tr.pieces[0].len();
    assert!((19..=23).contains(&n), "{n} points");
    for w in tr.pieces[0].windows(2) {
        let d = (w[1].1 - w[0].1).hypot(w[1].2 - w[0].2);
        assert!(d >= TRAIL_STEP_M - 0.2, "{d}");
    }
    // Standing still: a point after 10 s only with a move.
    for _ in 0..150 {
        let t = r.t + 100;
        r.feed(at(t, MapName::Overworld, 3700.0, 7200.0, 100.0));
    }
    assert_eq!(r.rec.trail(MapName::Overworld, None).pieces[0].len(), n);
    let t = r.t + 100;
    r.feed(at(t, MapName::Overworld, 3701.0, 7200.0, 100.0));
    assert_eq!(r.rec.trail(MapName::Overworld, None).pieces[0].len(), n + 1);
    // A load screen and a fast travel far away: no walk, a new piece.
    let walked = r.totals().walked_m;
    for _ in 0..30 {
        let t = r.t + 100;
        r.feed(loading(t));
    }
    r.walk([3300.0, 6810.0], [3300.0, 6830.0], 2.0);
    let tr = r.rec.trail(MapName::Overworld, None);
    assert_eq!(tr.pieces.len(), 2);
    assert!(near(r.totals().walked_m, walked + 20.0, 1.5));
    // A warp in the world (a teleport, 400 m in a tenth of a second).
    let walked = r.totals().walked_m;
    r.walk([3800.0, 7300.0], [3810.0, 7300.0], 2.0);
    assert_eq!(r.rec.trail(MapName::Overworld, None).pieces.len(), 3);
    assert!(near(r.totals().walked_m, walked + 10.0, 1.5));
    // Since a time: only the points after it.
    let since = r.t - 500;
    let late = r.rec.trail(MapName::Overworld, Some(since));
    assert_eq!(late.pieces.len(), 1);
    assert!(late.pieces[0].iter().all(|p| p.0 >= since));
}

#[test]
fn travels_are_told_but_respawns_are_not() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3610.0, 7200.0], 2.0);
    for _ in 0..20 {
        let t = r.t + 100;
        r.feed(loading(t));
    }
    r.walk([3300.0, 6805.0], [3302.0, 6805.0], 2.0);
    let e = r.last("travel");
    assert_eq!(e.what.as_deref(), Some("Hill Grace"));
    assert_eq!(e.id.as_deref(), Some("g2"));
    assert_eq!(e.region.as_deref(), Some("Stormhill"));
    let from = e.from.unwrap();
    assert_eq!(from.region.as_deref(), Some("Limgrave"));
    assert!(near(f64::from(from.x.unwrap()), 3610.0, 0.5));
    // Died, then back at the grace after the load: a respawn.
    r.live.deaths += 1;
    r.feed(at(r.t + 100, MapName::Overworld, 3302.0, 6805.0, 100.0));
    for _ in 0..20 {
        let t = r.t + 100;
        r.feed(loading(t));
    }
    r.walk([3600.0, 7205.0], [3602.0, 7205.0], 2.0);
    assert_eq!(r.kinds().iter().filter(|k| *k == "travel").count(), 1);
    assert_eq!(r.kinds().last().map(String::as_str), Some("death"));
    // A quit and a reload at the same place: no travel either.
    for _ in 0..20 {
        let t = r.t + 100;
        r.feed(loading(t));
    }
    r.walk([3602.0, 7205.0], [3604.0, 7205.0], 2.0);
    assert_eq!(r.kinds().iter().filter(|k| *k == "travel").count(), 1);
}

#[test]
fn falls_are_not_walked() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3610.0, 7200.0], 2.0);
    let walked = r.totals().walked_m;
    // 3 m sideways and 20 m down in a second.
    for i in 1..=10 {
        let t = r.t + 100;
        r.feed(at(
            t,
            MapName::Overworld,
            3610.0 + 0.3 * i as f32,
            7200.0,
            100.0 - 2.0 * i as f32,
        ));
    }
    assert!(
        near(r.totals().walked_m, walked, 0.5),
        "{}",
        r.totals().walked_m
    );
}

#[test]
fn flags_become_events_after_the_baseline() {
    let mut r = Run::new(None);
    // The first flags are the save's state: no events.
    r.set_flags(&[100, 500]);
    r.walk([3600.0, 7200.0], [3605.0, 7200.0], 2.0);
    assert!(r.kinds().is_empty(), "{:?}", r.kinds());
    let t = r.totals();
    assert_eq!(t.items_picked, Some(1));
    assert_eq!(t.graces_lit, Some(1));
    assert_eq!(t.bosses_defeated, Some(0));
    assert_eq!(t.quests_done, Some(0));
    // A grace lit, an item picked up, a quest step.
    r.set_flags(&[71002, 101, 501]);
    r.walk([3605.0, 7200.0], [3606.0, 7200.0], 2.0);
    let kinds = r.kinds();
    assert!(kinds.contains(&"grace".into()));
    assert!(kinds.contains(&"pickup".into()));
    assert!(kinds.contains(&"quest".into()));
    assert_eq!(r.last("grace").what.as_deref(), Some("Hill Grace"));
    let p = r.last("pickup");
    assert_eq!(p.what.as_deref(), Some("Rune Arc, Smithing Stone ×2"));
    assert_eq!(p.id.as_deref(), Some("101"));
    let q = r.last("quest");
    assert_eq!(q.quest.as_deref(), Some("Ranni"));
    assert_eq!(q.step, Some(2));
    assert_eq!(q.what.as_deref(), Some("Take the ring"));
    // Step 1 was done before the logbook began: never told.
    assert_eq!(kinds.iter().filter(|k| *k == "quest").count(), 1);
    // A boss: its reward is told by the boss event, not as a pickup.
    let before = r.kinds().len();
    r.set_flags(&[60510]);
    r.walk([3606.0, 7200.0], [3607.0, 7200.0], 2.0);
    assert_eq!(r.kinds().len(), before + 1);
    let b = r.last("boss");
    assert_eq!(b.what.as_deref(), Some("Margit"));
    assert_eq!(b.id.as_deref(), Some("b60510"));
    // The quest done; the counts from the flags, by region.
    r.set_flags(&[503]);
    r.walk([3607.0, 7200.0], [3608.0, 7200.0], 2.0);
    let o = r.overview();
    let t = o.totals.as_ref().unwrap();
    assert_eq!(t.items_picked, Some(3));
    assert_eq!(t.graces_lit, Some(2));
    assert_eq!(t.bosses_defeated, Some(1));
    assert_eq!(t.quests_done, Some(1));
    let hill = o.regions.iter().find(|x| x.region == "Stormhill").unwrap();
    assert_eq!(
        (hill.graces_lit, hill.bosses_defeated, hill.items_picked),
        (1, 1, 1)
    );
    let lim = o.regions.iter().find(|x| x.region == "Limgrave").unwrap();
    // The cave's chest counts in its grace's region.
    assert_eq!((lim.graces_lit, lim.items_picked), (1, 2));
    // A burst of flags (a load) is state, not events.
    let before = r.kinds().len();
    let many: Vec<u32> = (10_000..10_100).chain([71200]).collect();
    r.set_flags(&many);
    r.walk([3608.0, 7200.0], [3609.0, 7200.0], 2.0);
    assert_eq!(r.kinds().len(), before);
    assert_eq!(r.totals().graces_lit, Some(3));
}

#[test]
fn boss_tries_count_deaths_at_it_and_the_win() {
    let mut r = Run::new(None);
    r.walk([3300.0, 6850.0], [3305.0, 6850.0], 2.0);
    // Died with Margit's health bar shown.
    r.live.deaths += 1;
    r.live.death_boss = Some(MARGIT_NPC);
    r.walk([3305.0, 6850.0], [3306.0, 6850.0], 2.0);
    let d = r.last("death");
    assert_eq!(d.by.as_deref(), Some("Margit"));
    assert_eq!(d.id.as_deref(), Some("b60510"));
    assert_eq!(d.region.as_deref(), Some("Stormhill"));
    // Died beside him with no bar read: a try too, without "by".
    r.live.deaths += 1;
    r.live.death_boss = None;
    r.walk([3306.0, 6840.0], [3307.0, 6840.0], 2.0);
    assert_eq!(r.last("death").by, None);
    // Died elsewhere: no try.
    r.live.deaths += 1;
    r.walk([3600.0, 7200.0], [3601.0, 7200.0], 2.0);
    let o = r.overview();
    assert_eq!(o.bosses.len(), 1);
    assert_eq!(o.bosses[0].tries, Some(2));
    assert_eq!(o.bosses[0].deaths_to_it, Some(2));
    assert_eq!(o.bosses[0].defeated_unix_ms, None);
    // The win.
    r.set_flags(&[60510]);
    r.walk([3305.0, 6850.0], [3306.0, 6850.0], 2.0);
    let o = r.overview();
    let b = &o.bosses[0];
    assert_eq!((b.tries, b.deaths_to_it), (Some(3), Some(2)));
    assert!(b.defeated_unix_ms.is_some());
    assert_eq!(b.name.as_deref(), Some("Margit"));
    let t = o.totals.as_ref().unwrap();
    assert_eq!(t.deaths, 3);
    let hill = o.regions.iter().find(|x| x.region == "Stormhill").unwrap();
    assert_eq!(hill.deaths, 2);
    // The deaths per hour.
    assert_eq!(o.series.deaths_per_hour.iter().map(|x| x.1).sum::<u32>(), 3);
}

#[test]
fn a_boss_defeated_before_is_listed_without_tries() {
    let mut r = Run::new(None);
    r.set_flags(&[31030]);
    r.walk([3600.0, 7200.0], [3601.0, 7200.0], 2.0);
    let o = r.overview();
    assert_eq!(o.bosses.len(), 1);
    assert_eq!(o.bosses[0].boss, "b31030");
    assert_eq!(o.bosses[0].tries, None);
}

#[test]
fn deaths_inside_a_cave_find_its_boss_by_its_inner_place() {
    let mut r = Run::new(None);
    for i in 0..10 {
        let t = r.t + 100;
        r.feed(inside(t, "m31_03_00_00", 3595.0, 6965.0 + i as f32 * 0.2));
    }
    r.live.deaths += 1;
    let t = r.t + 100;
    r.feed(inside(t, "m31_03_00_00", 3595.0, 6967.0));
    let d = r.last("death");
    assert_eq!(d.id.as_deref(), Some("b31030"));
    // Shown where the map shows the player: the cave's mouth.
    assert_eq!(d.region.as_deref(), Some("Limgrave"));
    assert_eq!(d.x, Some(3649.0));
}

#[test]
fn a_death_at_a_caves_mouth_is_no_try_at_its_boss() {
    // The Cave Beast's place on the map is the cave's mouth (3650, 7050):
    // dying there, outside (an invader at the entrance), is no try at it.
    let mut r = Run::new(None);
    r.walk([3640.0, 7050.0], [3645.0, 7050.0], 2.0);
    r.live.deaths += 1;
    r.walk([3645.0, 7050.0], [3646.0, 7050.0], 2.0);
    assert_eq!(r.last("death").id, None);
    assert!(r.overview().bosses.is_empty());
}

#[test]
fn levels_maps_and_dungeons() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3605.0, 7200.0], 2.0);
    r.live.level = Some(12);
    r.walk([3605.0, 7200.0], [3606.0, 7200.0], 2.0);
    let e = r.last("level");
    assert_eq!(e.level, Some(12));
    let o = r.overview();
    assert_eq!(
        o.series.level.iter().map(|x| x.1).collect::<Vec<_>>(),
        vec![10, 12]
    );
    assert_eq!(o.character.as_ref().unwrap().level, Some(12));
    // Into the cave and out: a dungeon event; walking inside counts.
    let walked = r.totals().walked_m;
    for i in 0..30 {
        let t = r.t + 100;
        r.feed(inside(t, "m31_03_00_00", 3600.0, 6960.0 + i as f32 * 0.2));
    }
    let d = r.last("dungeon");
    assert_eq!(d.what.as_deref(), Some("Groveside Cave"));
    assert_eq!(d.id.as_deref(), Some("m31_03"));
    assert!(near(r.totals().walked_m, walked + 5.8, 1.1));
    // Down to the underground (a lift: no load screen).
    let t = r.t + 100;
    r.feed(at(t, MapName::Underground, 5000.0, 6310.0, -500.0));
    let m = r.last("map");
    assert_eq!(m.what.as_deref(), Some("Underground"));
    assert_eq!(m.region.as_deref(), Some("Siofra River"));
    // A legacy dungeon the item list names.
    let mut p = at(r.t + 100, MapName::Overworld, 3100.0, 6460.0, 300.0);
    p.block = "m10_00_00_00".into();
    r.feed(p);
    assert_eq!(r.last("dungeon").what.as_deref(), Some("Stormveil Castle"));
    // A new character: no level event for its level.
    let n = r.kinds().len();
    r.rec.switch(&Character::new(3, "Other"), r.t);
    r.live.level = Some(80);
    r.walk([3600.0, 7200.0], [3601.0, 7200.0], 2.0);
    assert!(r.rec.events(&["level"], None, 10).events.is_empty());
    let _ = n;
}

#[test]
fn a_new_characters_flags_wait_for_its_own() {
    let mut r = Run::new(None);
    r.set_flags(&[100]);
    r.walk([3600.0, 7200.0], [3601.0, 7200.0], 2.0);
    // Switched: the old character's flags still come for a moment, then
    // the new one's, which differ a lot: none of that is an event.
    r.rec.switch(&Character::new(3, "Other"), r.t);
    r.walk([3601.0, 7200.0], [3602.0, 7200.0], 2.0);
    r.flags = Arc::new(vec![101, 60510, 71002]);
    r.walk([3602.0, 7200.0], [3603.0, 7200.0], 2.0);
    assert!(r.kinds().is_empty(), "{:?}", r.kinds());
    assert_eq!(r.totals().graces_lit, Some(1));
    // Then its own pickups are events.
    r.set_flags(&[100]);
    r.walk([3603.0, 7200.0], [3604.0, 7200.0], 2.0);
    assert_eq!(r.kinds(), vec!["pickup".to_string()]);
}

#[test]
fn routes_and_waypoints() {
    let mut r = Run::new(None);
    let p = at(T0 + 100, MapName::Overworld, 3600.0, 7200.0, 100.0);
    let mut marks = RouteMarks {
        routes: vec![("a".into(), "Old".into())],
        reached: vec![],
    };
    let step = |r: &mut Run, m: &RouteMarks| {
        let flags = r.flags.clone();
        r.rec.step(&Reading {
            position: &p,
            live: None,
            flags: Some(&flags),
            routes: Some(m),
        })
    };
    step(&mut r, &marks);
    assert!(r.kinds().is_empty());
    marks
        .routes
        .push(("quick-route".into(), "Quick route".into()));
    marks
        .reached
        .push(("a".into(), 3, T0 + 50, "Kukri ×4".into()));
    step(&mut r, &marks);
    let w = r.last("waypoint");
    assert_eq!(w.route.as_deref(), Some("Old"));
    assert_eq!(w.what.as_deref(), Some("Kukri ×4"));
    assert_eq!(w.t, T0 + 50);
    assert_eq!(r.last("route").what.as_deref(), Some("Quick route"));
    step(&mut r, &marks);
    assert_eq!(r.kinds().len(), 2);
}

#[test]
fn events_page_newest_first_by_kind() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3601.0, 7200.0], 2.0);
    for _ in 0..5 {
        r.live.deaths += 1;
        r.walk([3601.0, 7200.0], [3602.0, 7200.0], 2.0);
        r.live.level = r.live.level.map(|l| l + 1);
        r.walk([3602.0, 7200.0], [3601.0, 7200.0], 2.0);
    }
    let all = r.rec.events(&[], None, 4);
    assert_eq!(all.events.len(), 4);
    assert!(all.more);
    assert!(all.events.windows(2).all(|w| w[0].t >= w[1].t));
    assert_eq!(all.events[0].kind, "level");
    let next = r.rec.events(&[], Some(all.events[3].t), 100);
    assert_eq!(next.events.len(), 6);
    assert!(!next.more);
    assert!(next.events.iter().all(|e| e.t < all.events[3].t));
    let deaths = r.rec.events(&["death"], None, 100);
    assert_eq!(deaths.events.len(), 5);
    assert!(deaths.events.iter().all(|e| e.kind == "death"));
}

#[test]
fn a_part_of_events_ends_after_the_last_moment_it_reached() {
    let mut r = Run::new(None);
    r.set_flags(&[100, 500]);
    r.walk([3600.0, 7200.0], [3605.0, 7200.0], 2.0);
    // A grace, an item and a quest step in one reading: one moment.
    r.set_flags(&[71002, 101, 501]);
    r.walk([3605.0, 7200.0], [3606.0, 7200.0], 2.0);
    let total = r.rec.events(&[], None, 500).events;
    assert!(total.len() >= 3);
    let moment = total.iter().filter(|e| e.t == total[0].t).count();
    assert!(moment >= 3, "{moment} events at the newest moment");
    // Asking for one: all of its moment come.
    let first = r.rec.events(&[], None, 1);
    assert_eq!(first.events.len(), moment);
    // Parts of one, as the page asks: nothing is missing in the end.
    let mut got = Vec::new();
    let mut from = None;
    loop {
        let page = r.rec.events(&[], from, 1);
        if page.events.is_empty() {
            break;
        }
        from = page.events.last().map(|e| e.t);
        got.extend(page.events);
        if !page.more {
            break;
        }
    }
    assert_eq!(got.len(), total.len());
}

#[test]
fn record_off_records_nothing() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3610.0, 7200.0], 2.0);
    let walked = r.totals().walked_m;
    let s = r
        .rec
        .set_settings(SettingsChange {
            record: Some(false),
            ..Default::default()
        })
        .unwrap();
    assert!(!s.record && s.trail && s.journey);
    assert!(!r.rec.recording());
    r.walk([3610.0, 7200.0], [3650.0, 7200.0], 2.0);
    r.live.deaths += 1;
    r.set_flags(&[100]);
    r.walk([3650.0, 7200.0], [3651.0, 7200.0], 2.0);
    assert!(near(r.totals().walked_m, walked, 0.1));
    assert!(r.kinds().is_empty());
    assert_eq!(r.totals().deaths, 0);
    // On again: what happened meanwhile stays untold.
    r.rec
        .set_settings(SettingsChange {
            record: Some(true),
            ..Default::default()
        })
        .unwrap();
    r.walk([3651.0, 7200.0], [3661.0, 7200.0], 2.0);
    assert!(r.kinds().is_empty());
    assert!(near(r.totals().walked_m, walked + 10.0, 1.5));
}

#[test]
fn kept_on_disk_and_forgotten() {
    let dir = scratch("disk");
    let mut r = Run::new(Some(&dir));
    r.walk([3600.0, 7200.0], [3650.0, 7200.0], 2.0);
    r.live.deaths += 1;
    r.set_flags(&[100]);
    r.walk([3650.0, 7200.0], [3700.0, 7200.0], 2.0);
    r.rec
        .set_settings(SettingsChange {
            journey: Some(false),
            ..Default::default()
        })
        .unwrap();
    r.rec.flush(r.t, true);
    let book = dir.join(DIR).join(&who().key);
    assert!(book.join("events.jsonl").exists());
    assert!(book.join("trail-overworld.bin").exists());
    assert!(book.join("totals.json").exists());
    // Read again by a new recorder (the next game).
    let before = r.overview();
    let trail = r.rec.trail(MapName::Overworld, None);
    let mut again = Recorder::new(Some(&dir));
    again.catalog = catalog();
    again.switch(&who(), r.t + 1000);
    let o = again.overview(None, &BTreeMap::new());
    assert_eq!(o.since_unix_ms, before.since_unix_ms);
    let (a, b) = (o.totals.as_ref().unwrap(), before.totals.as_ref().unwrap());
    assert_eq!(a.walked_m, b.walked_m);
    assert_eq!(a.deaths, 1);
    assert!(!o.settings.journey);
    assert_eq!(o.character.as_ref().unwrap().level, Some(10));
    assert_eq!(again.events(&[], None, 100), r.rec.events(&[], None, 100));
    assert_eq!(again.trail(MapName::Overworld, None), trail);
    // Forget the trail: the journey stays.
    again.forget("trail", r.t + 2000).unwrap();
    assert!(again.trail(MapName::Overworld, None).pieces.is_empty());
    assert!(!book.join("trail-overworld.bin").exists());
    assert_eq!(again.events(&[], None, 100).events.len(), 2);
    // Forget the journey: the totals stay.
    again.forget("journey", r.t + 3000).unwrap();
    assert!(again.events(&[], None, 100).events.is_empty());
    assert!(!book.join("events.jsonl").exists());
    assert_eq!(
        again
            .overview(None, &BTreeMap::new())
            .totals
            .unwrap()
            .deaths,
        1
    );
    // Forget all: the totals start again; the settings stay.
    again.forget("all", r.t + 4000).unwrap();
    let o = again.overview(None, &BTreeMap::new());
    assert_eq!(o.since_unix_ms, Some(r.t + 4000));
    let t = o.totals.unwrap();
    assert_eq!((t.deaths, t.walked_m), (0, 0.0));
    assert!(!o.settings.journey);
    assert!(again.forget("nothing", r.t).is_err());
    // An unreadable totals file is set aside.
    std::fs::write(book.join("totals.json"), b"{broken").unwrap();
    let mut third = Recorder::new(Some(&dir));
    third.switch(&who(), r.t + 5000);
    assert!(third.overview(None, &BTreeMap::new()).problem.is_some());
    assert!(book.join("totals.json.unreadable").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Files that are there but cannot be read (a scanner holds them) are
/// never written over; when they can be read again they are taken.
#[test]
fn held_files_are_never_written_over() {
    let dir = scratch("held");
    let mut r = Run::new(Some(&dir));
    r.walk([3600.0, 7200.0], [3700.0, 7200.0], 2.0);
    r.rec.flush(r.t, true);
    let walked = r.totals().walked_m;
    let book = dir.join(DIR).join(&who().key);
    let files = ["totals.json", "events.jsonl"];
    std::fs::write(book.join("events.jsonl"), "").unwrap();
    let before: Vec<Vec<u8>> = files
        .iter()
        .map(|f| std::fs::read(book.join(f)).unwrap())
        .collect();
    if !files
        .iter()
        .all(|f| crate::kept::hold_for_test(&book.join(f)))
    {
        files
            .iter()
            .for_each(|f| crate::kept::release_for_test(&book.join(f)));
        eprintln!("skipped: files cannot be made unreadable here");
        return;
    }
    let mut again = Run::new(Some(&dir));
    let problem = again.overview().problem.unwrap_or_default();
    assert!(problem.contains("could not be read"), "{problem}");
    assert!(
        problem.contains("totals.json, events.jsonl")
            || problem.contains("events.jsonl, totals.json"),
        "{problem}"
    );
    again.walk([3700.0, 7200.0], [3700.0, 7300.0], 2.0);
    again.rec.flush(again.t, true);
    files
        .iter()
        .for_each(|f| crate::kept::release_for_test(&book.join(f)));
    for (f, b) in files.iter().zip(&before) {
        assert_eq!(
            &std::fs::read(book.join(f)).unwrap(),
            b,
            "{f} was written over"
        );
    }
    // Readable again at the next save: taken, the sentence goes.
    again.walk([3700.0, 7300.0], [3700.0, 7310.0], 2.0);
    again.rec.flush(again.t, true);
    assert!(again.overview().problem.is_none());
    assert!(again.totals().walked_m >= walked);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A crash while an event was written leaves a line cut in the middle of
/// a letter: that line is lost, the timeline is not, and the next event is
/// on a line of its own.
#[test]
fn a_cut_event_line_costs_that_line() {
    let dir = scratch("cut-line");
    let mut r = Run::new(Some(&dir));
    r.walk([3600.0, 7200.0], [3650.0, 7200.0], 2.0);
    r.live.deaths += 1;
    r.set_flags(&[100]);
    r.walk([3650.0, 7200.0], [3700.0, 7200.0], 2.0);
    r.rec.flush(r.t, true);
    let n = r.rec.events(&[], None, 100).events.len();
    assert!(n >= 2, "{n}");
    let path = dir.join(DIR).join(&who().key).join("events.jsonl");
    let mut b = std::fs::read(&path).unwrap();
    b.extend_from_slice(b"{\"t\":1,\"kind\":\"death\",\"place\":\"Caf\xc3");
    std::fs::write(&path, &b).unwrap();
    let mut again = Run::new(Some(&dir));
    assert_eq!(again.rec.events(&[], None, 100).events.len(), n);
    again.t = r.t;
    again.live.deaths = r.live.deaths;
    again.walk([3700.0, 7200.0], [3710.0, 7200.0], 2.0);
    again.live.deaths += 1;
    again.walk([3710.0, 7200.0], [3720.0, 7200.0], 2.0);
    let now = again.rec.events(&[], None, 100).events.len();
    assert!(now > n, "no new event");
    again.rec.flush(again.t, true);
    assert_eq!(
        Run::new(Some(&dir)).rec.events(&[], None, 100).events.len(),
        now
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Half a trail point at the end of the file (a full disk, a crash while
/// it was written) is cut off before points are added: the points after it
/// are not shifted into nonsense.
#[test]
fn half_a_trail_point_is_cut_back() {
    let dir = scratch("half-point");
    let mut r = Run::new(Some(&dir));
    r.walk([3600.0, 7200.0], [3650.0, 7200.0], 2.0);
    r.rec.flush(r.t, true);
    let path = dir.join(DIR).join(&who().key).join("trail-overworld.bin");
    let mut b = std::fs::read(&path).unwrap();
    b.extend_from_slice(&[7; 7]);
    std::fs::write(&path, &b).unwrap();
    let mut again = Run::new(Some(&dir));
    assert!(
        again
            .rec
            .take_log()
            .iter()
            .any(|l| l.contains("half a point (7 bytes over)")),
        "not told"
    );
    again.t = r.t;
    again.walk([3650.0, 7200.0], [3700.0, 7200.0], 2.0);
    again.rec.flush(again.t, true);
    assert_eq!(std::fs::metadata(&path).unwrap().len() % 16, 0);
    let pieces = Run::new(Some(&dir))
        .rec
        .trail(MapName::Overworld, None)
        .pieces;
    let points: Vec<_> = pieces.iter().flatten().collect();
    assert!(
        points.iter().any(|p| p.1 > 3690.0),
        "the new points are missing"
    );
    for p in points {
        assert!(
            (3599.0..3701.0).contains(&p.1) && (7199.0..7201.0).contains(&p.2),
            "{p:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_character_no_logbook() {
    let rec = Recorder::new(None);
    let o = rec.overview(None, &BTreeMap::new());
    assert!(o.character.is_none() && o.totals.is_none());
    assert!(rec.recording());
    let mut rec = rec;
    assert!(rec.forget("all", T0).is_err());
    assert!(rec.set_settings(SettingsChange::default()).is_err());
}

#[test]
fn explored_share_of_the_land() {
    let mut e = crate::explored::Explored::default();
    e.walk(MapName::Overworld, 100.0, 100.0);
    let cells = |x: &[f32]| -> Vec<u32> {
        let mut c: Vec<_> = (x.iter())
            .map(|&x| crate::explored::cell_of(x, if x < 500. { x } else { 1000. }).unwrap())
            .collect();
        c.sort_unstable();
        c
    };
    let same = |c: Vec<u32>| LandCells {
        now: c.clone(),
        before: c,
    };
    let land: BTreeMap<MapName, LandCells> = [
        (
            MapName::Overworld,
            same(cells(&[100.0, 1000.0, 2000.0, 3000.0])),
        ),
        (MapName::Dlc, same(vec![])),
    ]
    .into();
    let pct = explored_pct(&land, &e);
    assert_eq!(pct.get(&MapName::Overworld), Some(&25.0));
    assert_eq!(pct.get(&MapName::Dlc), None);
    let r = Run::new(None);
    let o = r.rec.overview(None, &pct);
    let x = o.totals.unwrap().explored_pct;
    assert_eq!((x.overworld, x.underground), (Some(25.0), None));

    // The ways go by two of the four: what is explored off them still
    // counts, and all of theirs is all there is to explore.
    let pct = |now: &[f32], before: &[f32], walked: &[f32]| {
        let mut e = crate::explored::Explored::default();
        for &x in walked {
            e.walk(MapName::Overworld, x, if x < 500. { x } else { 1000. });
        }
        let land = LandCells {
            now: cells(now),
            before: cells(before),
        };
        explored_pct(&[(MapName::Overworld, land)].into(), &e)[&MapName::Overworld]
    };
    let before = [100.0, 1000.0, 2000.0, 3000.0];
    assert_eq!(pct(&[1000.0, 2000.0], &before, &[1000.0, 2000.0]), 100.0);
    assert_eq!(pct(&[1000.0, 2000.0], &before, &[1000.0]), 50.0);
    let off = pct(&[1000.0, 2000.0], &before, &[1000.0, 100.0]);
    assert!((off - 200.0 / 3.0).abs() < 0.01, "{off}");
    // More ground than before makes nobody's share smaller.
    let more = [100.0, 1000.0, 2000.0, 3000.0, 4000.0];
    assert_eq!(pct(&more, &before, &[100.0]), 25.0);
    assert_eq!(pct(&more, &before, &more), 100.0);
}

/// The share is counted on the very ground the ways of the real maps go by.
#[test]
#[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
fn the_explored_share_counts_the_ground_in_use() {
    let dir = std::path::PathBuf::from(std::env::var_os("CODEX_CARIA_PATHS").unwrap());
    let mut graphs = crate::navigate::Graphs::default();
    graphs.set_dir(Some(dir.clone()));
    for map in MapName::ALL {
        let bytes = std::fs::read(dir.join(format!("{}.bin", map.as_str()))).unwrap();
        let mut file = crate::paths::Graph::from_bytes(&bytes).unwrap();
        file.set_inside(crate::navigate::inside_ranges(Some(&dir), map));
        let land = land_cells(&file);
        let g = graphs.raw(map, &|_| ()).unwrap();
        let used: BTreeSet<u32> = (0..g.node_count() as u32)
            .filter(|&n| !g.is_inside(n) && g.edges(n).next().is_some())
            // The Chapel and the last fight: the records know nobody in there.
            .filter(|&n| !crate::paths::beyond::apart(map, &g.position(n)))
            .filter_map(|n| crate::explored::cell_of(g.position(n)[0], g.position(n)[1]))
            .collect();
        let now: BTreeSet<u32> = land.now.iter().copied().collect();
        println!(
            "{map:?}: {} cells before, {} now, {} with a way, {} and {} apart",
            land.before.len(),
            now.len(),
            used.len(),
            now.difference(&used).count(),
            used.difference(&now).count()
        );
        assert!(now.len() < land.before.len() || map == MapName::Underground);
        // A few steps of the old ground stay beside the new.
        let apart = now.symmetric_difference(&used).count();
        assert!(apart * 100 <= used.len(), "{map:?}: {apart} cells apart");
    }
}

#[test]
fn the_overview_is_the_contracts_shape() {
    let mut r = Run::new(None);
    r.live.attributes = Some(Attributes {
        vigor: 30,
        ..Default::default()
    });
    r.live.equipment = Some(Equipment {
        right: vec![3000000],
        ..Default::default()
    });
    r.walk([3600.0, 7200.0], [3601.0, 7200.0], 2.0);
    let v = serde_json::to_value(r.overview()).unwrap();
    for k in [
        "format",
        "character",
        "since_unix_ms",
        "totals",
        "regions",
        "bosses",
        "kills",
        "series",
        "settings",
    ] {
        assert!(v.get(k).is_some(), "{k}");
    }
    assert_eq!(v["character"]["key"], who().key);
    assert_eq!(v["character"]["attributes"]["vigor"], 30);
    assert_eq!(v["character"]["equipment"]["right"][0], 3000000);
    assert!(v["character"]["runes_held"].is_null());
    for k in [
        "play_seconds",
        "walked_m",
        "ridden_m",
        "deaths",
        "bosses_defeated",
        "graces_lit",
        "items_picked",
        "quests_done",
    ] {
        assert!(v["totals"].get(k).is_some(), "{k}");
    }
    assert!(v["totals"]["explored_pct"]["dlc"].is_null());
    assert_eq!(
        v["settings"],
        serde_json::json!({"record": true, "trail": true, "journey": true, "kills": true, "critters": true, "walk": true})
    );
    assert_eq!(v["totals"]["kills"], 0);
    assert!(v["kills"].as_array().unwrap().is_empty());
    assert!(v["series"]["level"][0].is_array());
    let e =
        serde_json::to_value(Event::new(T0, "death", &r.rec.book.as_ref().unwrap().spot)).unwrap();
    for k in ["t", "kind", "what", "id", "map", "x", "y", "region"] {
        assert!(e.get(k).is_some(), "{k}");
    }
    assert!(e.get("by").is_none());
}

#[test]
fn the_preview_history_has_every_kind() {
    let dir = scratch("preview");
    let who = Character::new(0, "Preview Wayfarer");
    let n = preview::seed(&dir, &who, T0);
    assert!(n > 10, "{n} events");
    // Not twice.
    assert_eq!(preview::seed(&dir, &who, T0), 0);
    let mut rec = Recorder::new(Some(&dir));
    rec.catalog = preview::catalog();
    rec.switch(&who, T0);
    let events = rec.events(&[], None, MAX_PAGE).events;
    let kinds: BTreeSet<&str> = events.iter().map(|e| e.kind.as_str()).collect();
    for k in KINDS {
        assert!(kinds.contains(k), "no {k} in {kinds:?}");
    }
    assert!(events.iter().all(|e| e.t <= T0 && e.t >= T0 - 3 * HOUR_MS));
    for m in MapName::ALL {
        assert!(!rec.trail(m, None).pieces.is_empty(), "no trail on {m:?}");
    }
    let o = rec.overview(Some(&preview::live(14, 3_000_000, 3)), &BTreeMap::new());
    let t = o.totals.as_ref().unwrap();
    assert!(t.walked_m > 300.0 && t.ridden_m > 450.0, "{t:?}");
    assert_eq!(t.deaths, 3);
    assert!(o.regions.len() >= 4);
    let boss = o.bosses.iter().find(|b| b.boss == "b9201").unwrap();
    assert_eq!((boss.tries, boss.deaths_to_it), (Some(3), Some(2)));
    let beast = o.bosses.iter().find(|b| b.boss == "b9202").unwrap();
    assert_eq!((beast.tries, beast.defeated_unix_ms), (Some(1), None));
    assert!(o.series.level.len() >= 4);
    // Made-up kills: 26, three kinds, in two regions at least.
    assert_eq!(t.kills, 26);
    assert_eq!(o.kills.len(), 3, "{:?}", o.kills);
    assert_eq!(
        (o.kills[0].count, o.kills[0].model.as_deref()),
        (15, Some("c9900"))
    );
    assert_eq!(o.kills[0].npc_param_ids.len(), 2);
    assert!(o.kills.iter().any(|k| k.name == "Preview Brigand"));
    assert!(o.regions.iter().filter(|r| r.kills > 0).count() >= 2);
    // Two of them by the radius rule (stage 38).
    assert_eq!(t.kills_near, 2);
    assert_eq!(o.kills.iter().map(|k| k.near).sum::<u32>(), 2);
    assert_eq!(
        o.character
            .as_ref()
            .unwrap()
            .equipment_icons
            .as_ref()
            .unwrap()["1000"],
        18750
    );
    assert!(
        o.character
            .unwrap()
            .equipment_names
            .unwrap()
            .contains_key("2000000")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_lift_is_no_travel_and_a_cave_is_told_once() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3605.0, 7200.0], 2.0);
    // Down a lift to the underground, no load screen.
    r.feed(at(r.t + 100, MapName::Underground, 5000.0, 6310.0, -500.0));
    r.feed(at(r.t + 100, MapName::Underground, 5001.0, 6310.0, -500.0));
    assert!(r.kinds().contains(&"map".to_string()));
    assert!(!r.kinds().contains(&"travel".to_string()));
    // In and out of a cave's mouth and in again: one dungeon event.
    r.walk([3649.0, 7047.0], [3650.0, 7047.0], 2.0);
    for i in 0..3 {
        for j in 0..5 {
            let t = r.t + 100;
            r.feed(inside(t, "m31_03_00_00", 3600.0, 6960.0 + j as f32));
        }
        r.walk([3649.0, 7047.0 + i as f32], [3650.0, 7047.0], 2.0);
    }
    assert_eq!(r.kinds().iter().filter(|k| *k == "dungeon").count(), 1);
}

// --- normal enemy kills (stage 35) ---------------------------------------------

fn kill(npc_param: i32, model: u32, name_id: Option<i32>, name: Option<&str>) -> KillSeen {
    KillSeen {
        npc_param,
        model,
        name_id,
        name: name.map(str::to_string),
        near: false,
    }
}

impl Run {
    /// The DLL saw these kills (its counter and its last kills).
    fn killed(&mut self, ks: &[KillSeen]) {
        for k in ks {
            self.live.kills += 1;
            self.live.recent_kills.push(k.clone());
            if self.live.recent_kills.len() > RECENT_KILLS {
                self.live.recent_kills.remove(0);
            }
        }
    }

    fn kills(&self) -> Vec<KillView> {
        self.overview().kills
    }
}

#[test]
fn kills_are_counted_by_kind_and_region() {
    let mut r = Run::new(None);
    // Kills before the first reading are the game's past: not counted.
    r.killed(&[kill(10_000_010, 1000, None, None)]);
    r.walk([3600.0, 7200.0], [3602.0, 7200.0], 2.0);
    assert_eq!(r.totals().kills, 0);
    // In Limgrave: two of one model (two rows), one named.
    r.killed(&[
        kill(10_000_010, 1000, None, None),
        kill(10_000_020, 1000, None, None),
        kill(32_000_000, 3200, Some(180_000), Some("Merchant Kale")),
    ]);
    r.walk([3602.0, 7200.0], [3604.0, 7200.0], 2.0);
    assert_eq!(r.totals().kills, 3);
    // In Stormhill: another of the model, named rows of one name together.
    r.walk([3300.0, 6800.0], [3302.0, 6800.0], 2.0);
    r.killed(&[
        kill(10_000_010, 1000, None, None),
        kill(32_000_010, 3200, Some(180_000), Some("Merchant Kale")),
    ]);
    r.walk([3302.0, 6800.0], [3304.0, 6800.0], 2.0);
    let k = r.kills();
    assert_eq!(r.totals().kills, 5);
    assert_eq!(k.len(), 2, "{k:?}");
    let unknown = &k[0];
    assert_eq!(unknown.name, UNKNOWN_ENEMY);
    assert_eq!(unknown.npc_name_id, None);
    assert_eq!(unknown.model.as_deref(), Some("c1000"));
    assert_eq!(unknown.npc_param_ids, vec![10_000_010, 10_000_020]);
    assert_eq!(unknown.count, 3);
    assert_eq!(unknown.regions.get("Limgrave"), Some(&2));
    assert_eq!(unknown.regions.get("Stormhill"), Some(&1));
    let named = &k[1];
    assert_eq!(
        (named.name.as_str(), named.npc_name_id, named.count),
        ("Merchant Kale", Some(180_000), 2)
    );
    assert_eq!(named.npc_param_ids, vec![32_000_000, 32_000_010]);
    let o = r.overview();
    let region = |n: &str| o.regions.iter().find(|x| x.region == n).unwrap().kills;
    assert_eq!((region("Limgrave"), region("Stormhill")), (3, 2));
    // The shape of the contract.
    let v = serde_json::to_value(&o).unwrap();
    assert_eq!(v["totals"]["kills"], 5);
    assert_eq!(v["kills"][0]["regions"]["Limgrave"], 2);
    for f in [
        "name",
        "npc_name_id",
        "model",
        "npc_param_ids",
        "count",
        "regions",
    ] {
        assert!(v["kills"][0].get(f).is_some(), "{f}");
    }
    assert!(v["regions"][0].get("kills").is_some());
}

#[test]
fn a_kill_is_counted_once() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3602.0, 7200.0], 2.0);
    r.killed(&[kill(43_000_010, 4300, None, None)]);
    // Many readings with the same counter: one kill.
    r.walk([3602.0, 7200.0], [3610.0, 7200.0], 2.0);
    assert_eq!(r.totals().kills, 1);
}

#[test]
fn the_rule_that_counted_a_kill_is_kept() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3602.0, 7200.0], 2.0);
    let mut near = kill(43_000_010, 4300, None, None);
    near.near = true;
    r.killed(&[kill(43_000_010, 4300, None, None), near.clone(), near]);
    r.walk([3602.0, 7200.0], [3604.0, 7200.0], 2.0);
    let o = r.overview();
    assert_eq!(
        (
            o.totals.as_ref().unwrap().kills,
            o.totals.as_ref().unwrap().kills_near
        ),
        (3, 2)
    );
    assert_eq!((o.kills[0].count, o.kills[0].near), (3, 2));
    let v = serde_json::to_value(&o).unwrap();
    assert_eq!(v["totals"]["kills_near"], 2);
    assert_eq!(v["kills"][0]["near"], 2);
    // A kill as an older DLL or file tells it (no rule): attributed.
    let old: KillSeen =
        serde_json::from_str(r#"{"npc_param":1,"model":2,"name_id":null,"name":null}"#).unwrap();
    assert!(!old.near);
}

#[test]
fn bosses_are_not_counted_as_kills() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3602.0, 7200.0], 2.0);
    r.killed(&[kill(MARGIT_NPC, 2100, Some(902_130_000), Some("Margit"))]);
    r.walk([3602.0, 7200.0], [3604.0, 7200.0], 2.0);
    assert_eq!(r.totals().kills, 0);
    assert!(r.kills().is_empty());
}

#[test]
fn the_name_table_names_and_critters_are_apart() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3602.0, 7200.0], 2.0);
    // Two soldier rows of one model, a springhare, a sheep and a ram.
    // One soldier and one springhare by the radius rule (stage 38).
    let near = |mut k: KillSeen| {
        k.near = true;
        k
    };
    r.killed(&[
        near(kill(43_110_010, 4311, None, None)),
        kill(43_110_020, 4311, None, None),
        near(kill(61_000_010, 6100, None, None)),
        kill(60_600_010, 6060, None, None),
        kill(60_603_000, 6060, None, None),
    ]);
    r.walk([3602.0, 7200.0], [3604.0, 7200.0], 2.0);
    let t = r.totals();
    // The critters apart from the enemies (the ram is one).
    assert_eq!((t.kills, t.critters), (3, 2));
    // The radius rule's count is a part of the enemies' too.
    assert_eq!(t.kills_near, 1);
    let k = r.kills();
    let find = |n: &str| {
        k.iter()
            .find(|x| x.name == n)
            .unwrap_or_else(|| panic!("{n}: {k:?}"))
    };
    let soldiers = find("Godrick Soldier");
    assert_eq!((soldiers.count, soldiers.critter), (2, false));
    assert_eq!(soldiers.npc_param_ids, vec![43_110_010, 43_110_020]);
    assert_eq!(soldiers.model.as_deref(), Some("c4311"));
    assert!(find("Springhare").critter);
    assert!(find("Sheep").critter);
    // A ram attacks: an enemy, though on the sheep's model.
    assert!(!find("Ram").critter);
    let o = r.overview();
    let lim = o.regions.iter().find(|x| x.region == "Limgrave").unwrap();
    assert_eq!((lim.kills, lim.critters), (3, 2));
    assert_eq!(o.totals.as_ref().unwrap().kills, 3);
    let v = serde_json::to_value(&o).unwrap();
    assert_eq!(v["totals"]["critters"], 2);
    assert!(v["regions"][0]["critters"].is_number());
    assert!(v["kills"][0].get("critter").is_some());

    // Critters off: no critter counted meanwhile, enemies still are.
    let s = r
        .rec
        .set_settings(SettingsChange {
            critters: Some(false),
            ..Default::default()
        })
        .unwrap();
    assert!(!s.critters && s.kills);
    r.killed(&[
        kill(61_000_010, 6100, None, None),
        kill(43_110_010, 4311, None, None),
    ]);
    r.walk([3604.0, 7200.0], [3606.0, 7200.0], 2.0);
    let t = r.totals();
    assert_eq!((t.kills, t.critters), (4, 2));
    assert_eq!(
        r.kills()
            .iter()
            .find(|x| x.name == "Godrick Soldier")
            .unwrap()
            .count,
        3
    );
    // On again: the critters killed meanwhile stay uncounted.
    r.rec
        .set_settings(SettingsChange {
            critters: Some(true),
            ..Default::default()
        })
        .unwrap();
    r.walk([3606.0, 7200.0], [3608.0, 7200.0], 2.0);
    assert_eq!(r.totals().critters, 2);
    r.killed(&[kill(61_000_010, 6100, None, None)]);
    r.walk([3608.0, 7200.0], [3610.0, 7200.0], 2.0);
    assert_eq!(r.totals().critters, 3);
}

#[test]
fn kills_off_or_record_off_count_nothing() {
    let mut r = Run::new(None);
    r.walk([3600.0, 7200.0], [3602.0, 7200.0], 2.0);
    let s = r
        .rec
        .set_settings(SettingsChange {
            kills: Some(false),
            ..Default::default()
        })
        .unwrap();
    assert!(!s.kills && s.record);
    r.killed(&[kill(43_000_010, 4300, None, None)]);
    r.walk([3602.0, 7200.0], [3604.0, 7200.0], 2.0);
    assert_eq!(r.totals().kills, 0);
    // On again: what was killed meanwhile stays uncounted.
    r.rec
        .set_settings(SettingsChange {
            kills: Some(true),
            ..Default::default()
        })
        .unwrap();
    r.walk([3604.0, 7200.0], [3606.0, 7200.0], 2.0);
    assert_eq!(r.totals().kills, 0);
    r.killed(&[kill(43_000_010, 4300, None, None)]);
    r.walk([3606.0, 7200.0], [3608.0, 7200.0], 2.0);
    assert_eq!(r.totals().kills, 1);
    r.rec
        .set_settings(SettingsChange {
            record: Some(false),
            ..Default::default()
        })
        .unwrap();
    r.killed(&[kill(43_000_010, 4300, None, None)]);
    r.walk([3608.0, 7200.0], [3610.0, 7200.0], 2.0);
    assert_eq!(r.totals().kills, 1);
}

#[test]
fn kills_are_kept_on_disk_and_forgotten_with_all() {
    let dir = scratch("kills");
    {
        let mut r = Run::new(Some(&dir));
        r.walk([3600.0, 7200.0], [3602.0, 7200.0], 2.0);
        r.killed(&[
            kill(43_000_010, 4300, None, None),
            kill(43_000_010, 4300, None, None),
        ]);
        r.walk([3602.0, 7200.0], [3604.0, 7200.0], 2.0);
        r.rec.flush(r.t, true);
    }
    // An older settings.json without `kills` and `critters`: both on.
    let book = dir.join(DIR).join(who().key);
    std::fs::write(
        book.join("settings.json"),
        r#"{"record":true,"trail":true,"journey":true}"#,
    )
    .unwrap();
    let mut r = Run::new(Some(&dir));
    assert!(r.rec.settings().kills && r.rec.settings().critters);
    assert_eq!(r.totals().kills, 2);
    let k = r.kills();
    assert_eq!((k[0].count, k[0].regions.get("Limgrave")), (2, Some(&2)));
    let o = r.overview();
    assert_eq!(
        o.regions
            .iter()
            .find(|x| x.region == "Limgrave")
            .unwrap()
            .kills,
        2
    );
    // Forget the trail or the journey: the kills stay; all: gone.
    r.rec.forget("journey", r.t).unwrap();
    assert_eq!(r.totals().kills, 2);
    r.rec.forget("all", r.t).unwrap();
    assert_eq!(r.totals().kills, 0);
    assert!(r.kills().is_empty());
    let r = Run::new(Some(&dir));
    assert_eq!(r.totals().kills, 0);
}

/// In the Chapel of Anticipation, where every game begins and no map of the
/// game shows the player: the ways go on in there, the logbook as before.
#[test]
fn a_place_apart_is_written_down_as_before_the_ways_went_on_in_there() {
    let start = |apart: bool| {
        let mut r = Run::new(None);
        for i in 1..=200 {
            let t = T0 + i * 100;
            let mut p = at(t, MapName::Overworld, 2840.0 + i as f32, 6608.0, 314.7);
            p.block = "m10_01_00_00".into();
            (p.inside, p.map) = (p.map, None);
            p.apart = true;
            if !apart {
                p = p.for_records().into_owned();
                assert_eq!((p.status, p.walking()), (Status::Unmapped, None));
            }
            r.live.deaths = u32::from(i > 150);
            r.feed(p);
        }
        r.feed(loading(T0 + 21_000));
        r.t = T0 + 22_000;
        r.walk([3600.0, 7200.0], [3700.0, 7200.0], 2.0);
        let t = r.totals();
        assert!(near(t.walked_m, 100.0, 1.5), "walked {}", t.walked_m);
        (r.kinds(), serde_json::to_value(r.overview()).unwrap())
    };
    let (now, before) = (start(true), start(false));
    assert!(!now.0.iter().any(|k| k == "travel"), "{:?}", now.0);
    assert_eq!(now, before);
}

#[test]
fn the_walk_record_has_the_height_the_doors_and_the_lifts() {
    let dir = scratch("walk-record");
    let mut r = Run::new(Some(&dir));
    r.walk([3600.0, 7200.0], [3640.0, 7200.0], 5.0);
    r.rec.gate(77, GateSeen::Opened("a door"), r.t);
    // Called, not ridden: the player stays where they are.
    r.rec.gate(88, GateSeen::Moved, r.t);
    for _ in 0..250 {
        r.feed(at(r.t + 100, MapName::Overworld, 3640.0, 7200.0, 100.0));
    }
    assert!(!r.kinds().contains(&"lift".to_string()));
    // Ridden up 20 m, told once.
    r.rec.gate(88, GateSeen::Moved, r.t);
    for i in 0..250 {
        let h = 100.0 + (i as f32 * 0.2).min(20.0);
        r.feed(at(r.t + 100, MapName::Overworld, 3640.0, 7200.0, h));
    }
    let lifts: Vec<_> = r.rec.events(&["lift"], None, 9).events;
    assert_eq!(lifts.len(), 1);
    assert_eq!(
        (lifts[0].what.as_deref(), lifts[0].id.as_deref()),
        (Some("up"), Some("88"))
    );
    assert_eq!(r.last("door").what.as_deref(), Some("a door"));

    r.rec
        .way(&serde_json::json!({ "t": r.t, "way": { "found": true } }));
    let walk = r.rec.walk(MapName::Overworld, 0);
    let top = walk.iter().flatten().map(|p| p.at[2]).fold(0.0, f32::max);
    assert!(top > 119.0, "{walk:?}");
    assert_eq!(r.rec.ways(0).len(), 1);

    // What is handed on: no name, no time of day.
    let text = r.rec.record(0, "1.2.3").unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["walk"]["overworld"][0][0][0], 0.0);
    let kinds: Vec<_> = v["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e[1].clone())
        .collect();
    assert_eq!(kinds, ["door", "lift"]);
    assert_eq!(v["ways"][0]["way"]["found"], true);
    let day = (T0 / 10_000_000).to_string();
    assert!(!text.contains("Tester") && !text.contains(&day), "{text}");
    assert!(r.rec.record(r.t + 1, "1.2.3").is_none());

    // Off: nothing more comes, what there is stays. Forgotten with the trail.
    let off = |walk| SettingsChange {
        walk: Some(walk),
        ..Default::default()
    };
    r.rec.set_settings(off(false)).unwrap();
    let had = r.rec.walk(MapName::Overworld, 0);
    r.rec.gate(77, GateSeen::Opened("a door"), r.t);
    r.walk([3640.0, 7200.0], [3690.0, 7200.0], 5.0);
    assert_eq!(r.rec.walk(MapName::Overworld, 0), had);
    assert_eq!(r.rec.events(&["door"], None, 9).events.len(), 1);
    r.rec.set_settings(off(true)).unwrap();
    r.rec.forget("trail", r.t).unwrap();
    let book = dir.join(DIR).join(&who().key);
    assert!(!book.join("walk-overworld.bin").exists() && !book.join(walk::WAYS).exists());
    assert!(r.rec.walk(MapName::Overworld, 0).is_empty());
}

/// The settings and events of a version before the walk record are read, and
/// that version reads this one's: it knows no field it would refuse.
#[test]
fn an_older_logbook_goes_on() {
    let s: Settings =
        serde_json::from_str(r#"{"record":true,"trail":false,"journey":true}"#).unwrap();
    assert!(s.walk && !s.trail);
}

/// Leyndell's two states lie on one spot, their graces a step apart: the
/// one that stands names the region, the items and the travels.
#[test]
fn the_leyndell_that_stands_names_the_place() {
    let places = r#"{"places": [
        {"id": "g1", "kind": "grace", "name": "Far Grace", "map": "overworld", "x": 3600, "y": 7200, "flags": [71001], "region": "Limgrave"},
        {"id": "g110007", "kind": "grace", "name": "Bedchamber", "map": "overworld", "x": 4441.6, "y": 3627.7, "flags": [71107], "region": "Royal"},
        {"id": "g110504", "kind": "grace", "name": "Burnt Bedchamber", "map": "overworld", "x": 4442.0, "y": 3626.9, "flags": [71124], "region": "Ashen"}
    ]}"#;
    let items = r#"{"entries": [
        {"flag": 100, "kind": "ground", "items": [{"name": "Rune", "n": 1}], "places": [{"block": "m11_00", "map": "overworld", "x": 4442.0, "y": 3626.0}]},
        {"flag": 101, "kind": "ground", "items": [{"name": "Ash", "n": 1}], "places": [{"block": "m11_05", "map": "overworld", "x": 4441.0, "y": 3628.0}]}
    ]}"#;
    let c = Catalog::from_lists(Some(items.as_bytes()), Some(places.as_bytes()), None);
    assert_eq!(c.items[&100].region.as_deref(), Some("Royal"));
    assert_eq!(c.items[&101].region.as_deref(), Some("Ashen"));
    // Nearer the burnt city's grace each time.
    for (block, burnt, region, grace) in [
        ("m11_00_00_00", false, "Royal", "g110007"),
        ("m11_05_00_00", true, "Ashen", "g110504"),
        // On the land beside the city its state tells.
        ("m60_45_52_00", false, "Royal", "g110007"),
        ("m60_45_52_00", true, "Ashen", "g110504"),
    ] {
        let mut r = Run::new(None);
        r.rec.catalog = c.clone();
        if burnt {
            r.set_flags(&[ASH_FLAG]);
        }
        r.walk([3600.0, 7200.0], [3610.0, 7200.0], 2.0);
        for _ in 0..20 {
            let t = r.t + 100;
            r.feed(loading(t));
        }
        for i in 0..20 {
            let mut p = at(
                r.t + 100,
                MapName::Overworld,
                4442.0,
                3626.5 + i as f32 * 0.01,
                100.0,
            );
            p.block = block.into();
            r.feed(p);
        }
        let e = r.last("travel");
        assert_eq!(e.region.as_deref(), Some(region), "{block} {burnt}");
        assert_eq!(e.id.as_deref(), Some(grace), "{block} {burnt}");
    }
}

/// Entries from the Royal Capital that carry the burnt one's name (up to
/// 0.5.9) are put right, but only while it is certain that they are wrong.
#[test]
fn old_entries_get_the_right_leyndell() {
    let places = r#"{"places": [
        {"id": "g110007", "kind": "grace", "name": "Bedchamber", "map": "overworld", "x": 4441.6, "y": 3627.7, "flags": [71107], "region": "Royal"},
        {"id": "g110504", "kind": "grace", "name": "Burnt Bedchamber", "map": "overworld", "x": 4442.0, "y": 3626.9, "flags": [71124], "region": "Ashen"}
    ]}"#;
    let c = Catalog::from_lists(None, Some(places.as_bytes()), None);
    let old = concat!(
        r#"{"t":1000,"kind":"pickup","what":"Rune","id":"1","map":"overworld","x":4300.0,"y":3500.0,"region":"Ashen"}"#,
        "\n",
        r#"{"t":2000,"kind":"travel","what":"Burnt Bedchamber","id":"g110504","map":"overworld","x":4442.0,"y":3627.0,"region":"Ashen","from":{"map":"overworld","x":4300.0,"y":3500.0,"region":"Ashen"}}"#,
        "\nnot readable\n",
        r#"{"t":3000,"kind":"route","what":"Ashen","id":"r","map":"overworld","x":1.0,"y":1.0,"region":"Limgrave","route":"Ashen"}"#,
        "\n",
    );
    for (name, ng, burnt, right) in [
        ("whole", Some(0), false, true),
        ("burnt", Some(0), true, false),
        ("second", Some(1), false, false),
        ("unread", None, false, false),
    ] {
        let dir = scratch(&format!("city-{name}"));
        let book = dir.join(DIR).join(&who().key);
        std::fs::create_dir_all(&book).unwrap();
        std::fs::write(book.join("events.jsonl"), old).unwrap();
        let totals = r#"{"format":1,"since_unix_ms":1,"seen_ms":70,"walked_m":0.0,"ridden_m":0.0,"deaths":3,"regions":{"Ashen":{"seen_ms":50,"deaths":1,"kills":4},"Royal":{"seen_ms":20,"deaths":2,"kills":5}},"bosses":{},"level":[],"deaths_hours":{},"steps":[],"last":{"level":null,"attributes":null,"runes_held":null,"ng_cycle":null,"play_ms":null,"equipment":null},"kills":9,"kill_params":{"7":{"model":1,"name_id":null,"name":null,"count":9,"regions":{"Ashen":4,"Royal":5}}}}"#;
        std::fs::write(book.join("totals.json"), totals).unwrap();
        let mut r = Run::new(Some(&dir));
        r.rec.catalog = c.clone();
        r.live.ng_cycle = ng;
        if burnt {
            r.set_flags(&[ASH_FLAG]);
        }
        // Not at once: the readings must agree for a while.
        r.walk([4300.0, 3500.0], [4310.0, 3500.0], 2.0);
        assert!(!book.join(city::OLD_EVENTS).exists());
        r.walk([4310.0, 3500.0], [4330.0, 3500.0], 2.0);
        r.rec.flush(r.t, true);
        let now = std::fs::read_to_string(book.join("events.jsonl")).unwrap();
        let regions = &r.rec.book.as_ref().unwrap().totals.regions;
        if !right {
            assert!(now.starts_with(old), "{name}");
            assert!(!book.join(city::OLD_EVENTS).exists(), "{name}");
            assert_eq!(regions["Ashen"].kills, 4, "{name}");
            let _ = std::fs::remove_dir_all(&dir);
            continue;
        }
        assert_eq!(
            std::fs::read_to_string(book.join(city::OLD_EVENTS)).unwrap(),
            old
        );
        assert!(now.contains("\nnot readable\n"));
        // The route keeps the name it was given.
        assert!(now.contains(old.lines().last().unwrap()));
        let mut again = Recorder::new(Some(&dir));
        again.switch(&who(), r.t + 1000);
        for rec in [&r.rec, &again] {
            let e = rec.events(&[], None, 1000).events;
            assert!(e.iter().all(|e| e.region.as_deref() != Some("Ashen")));
            let e = rec.events(&["travel"], None, 1).events.remove(0);
            assert_eq!(e.id.as_deref(), Some("g110007"));
            assert_eq!(e.what.as_deref(), Some("Bedchamber"));
            assert_eq!(e.from.unwrap().region.as_deref(), Some("Royal"));
            let t = &rec.book.as_ref().unwrap().totals;
            assert!(!t.regions.contains_key("Ashen"));
            assert_eq!(
                (t.regions["Royal"].deaths, t.regions["Royal"].kills),
                (3, 9)
            );
            assert!(t.regions["Royal"].seen_ms >= 70);
            assert_eq!(
                t.kill_params[&7].regions,
                BTreeMap::from([("Royal".into(), 9)])
            );
        }
        // Forgetting the journey forgets the kept copy too.
        again.forget("journey", r.t + 2000).unwrap();
        assert!(!book.join(city::OLD_EVENTS).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
