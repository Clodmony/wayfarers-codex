//! A made-up history for the page preview (`PREVIEW_LOGBOOK=1`): a few
//! hours of play fed through the real recorder, so the page and its test
//! have a journey, a trail on every map, totals, regions and boss tries
//! without the game. Made-up names and flags only (not the game's).

use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::coords::{Global, Layer};
use crate::tracker::{Debug, MapPoint};

/// The made-up places: five graces (one per region the preview walks),
/// a boss, a cave; two pickups; a questline.
const PLACES: &str = r#"{"places": [
    {"id": "g9101", "kind": "grace", "name": "Preview grace Elleh", "map": "overworld", "x": 3671, "y": 7217, "flags": [9101], "region": "Preview Limgrave"},
    {"id": "g9102", "kind": "grace", "name": "Preview grace castle", "map": "overworld", "x": 3303, "y": 6829, "flags": [9102], "region": "Preview Stormhill"},
    {"id": "g9103", "kind": "grace", "name": "Preview grace south", "map": "overworld", "x": 4072, "y": 8579, "flags": [9103], "region": "Preview Peninsula"},
    {"id": "g9104", "kind": "grace", "name": "Preview grace river", "map": "underground", "x": 5026, "y": 6285, "flags": [9104], "region": "Preview River"},
    {"id": "g9105", "kind": "grace", "name": "Preview grace shadow", "map": "dlc", "x": 4472, "y": 5960, "flags": [9105], "region": "Preview Shadow"},
    {"id": "g9106", "kind": "grace", "name": "Preview grace cave", "map": "overworld", "x": 3650, "y": 7050, "flags": [9106], "region": "Preview Limgrave", "dungeon": "m31_03"},
    {"id": "b9201", "kind": "boss", "name": "Preview Fell Omen", "map": "overworld", "x": 3340, "y": 6880, "flags": [9201], "region": "Preview Stormhill"},
    {"id": "b9202", "kind": "boss", "name": "Preview Cave Beast", "map": "overworld", "x": 3650, "y": 7050, "flags": [9202], "region": "Preview Limgrave", "inner": [3600, 6960, 88]}
]}"#;

const ITEMS: &str = r#"{"entries": [
    {"flag": 9001, "kind": "ground", "items": [{"name": "Preview Kukri", "n": 4}], "places": [{"block": "m60_42_36", "map": "overworld", "x": 3700, "y": 7150}]},
    {"flag": 9002, "kind": "chest", "items": [{"name": "Preview Rune Arc", "n": 1}], "places": [{"block": "m60_44_31", "map": "overworld", "x": 4090, "y": 8560}]},
    {"flag": 9003, "kind": "corpse", "items": [{"name": "Preview Smithing Stone", "n": 2}], "places": [{"block": "m31_03", "dungeon": "m31_03"}]},
    {"flag": 9201, "kind": "reward", "npc": 9201000, "items": [{"name": "Preview Talisman Pouch", "n": 1}], "places": [{"block": "m60_42_36", "map": "overworld", "x": 3340, "y": 6880}]}
], "dungeons": [{"id": "m31_03", "name": "Preview Cave", "map": "overworld", "x": 3650, "y": 7050}]}"#;

const QUESTS: &str = r#"{"lines": [
    {"id": "preview-witch", "name": "Preview Witch", "steps": [
        {"text": "Meet the witch at the preview church", "kind": "step", "done": [[9301]]},
        {"text": "Bring her the preview ring", "kind": "step", "done": [[9302]]}
    ], "ends": [{"text": "The preview stars", "kind": "done", "when": [[9303]]}]}
]}"#;

/// The made-up lists as a catalog.
pub fn catalog() -> Catalog {
    Catalog::from_lists(
        Some(ITEMS.as_bytes()),
        Some(PLACES.as_bytes()),
        Some(QUESTS.as_bytes()),
    )
}

/// The made-up character's readings at a level.
pub fn live(level: u32, play_ms: u64, deaths: u32) -> Live {
    let mut names = BTreeMap::new();
    names.insert("2000000".into(), "Preview Longsword".into());
    names.insert("31000000".into(), "Preview Shield".into());
    names.insert("40100".into(), "Preview Helm".into());
    names.insert("1000".into(), "Preview Talisman".into());
    Live {
        level: Some(level),
        attributes: Some(Attributes {
            vigor: 10 + level / 3,
            mind: 10,
            endurance: 11,
            strength: 14,
            dexterity: 13,
            intelligence: 9,
            faith: 9,
            arcane: 7,
        }),
        runes_held: Some(1234 * level),
        ng_cycle: Some(0),
        play_ms: Some(play_ms),
        equipment: Some(Equipment {
            right: vec![2000000],
            left: vec![31000000],
            armour: vec![40100],
            talismans: vec![1000],
            armour_slots: Some([Some(40100), None, None, None]),
            held_right: Some(2000000),
            held_left: Some(31000000),
        }),
        equipment_names: Some(names),
        // The page test's made-up icon sheet's ids (stage 36).
        equipment_icons: Some(
            [
                ("2000000", 700),
                ("31000000", 701),
                ("40100", 228),
                ("1000", 18750),
            ]
            .into_iter()
            .map(|(id, icon)| (id.to_string(), icon))
            .collect(),
        ),
        mounted: false,
        deaths,
        death_boss: None,
        game_deaths: Some(deaths),
        kills: 0,
        recent_kills: Vec::new(),
    }
}

/// A position for the preview: on a map (live), or inside the cave.
fn place(t: u64, map: MapName, x: f32, y: f32, inside: Option<[f32; 2]>) -> Position {
    let mut p = Position::with_status(Status::Tracking, t);
    p.block = match (map, inside) {
        (_, Some(_)) => "m31_03_00_00",
        (MapName::Underground, _) => "m12_02_00_00",
        (MapName::Dlc, _) => "m61_45_41_00",
        _ => "m60_42_36_00",
    }
    .into();
    p.layer = match (map, inside) {
        (_, Some(_)) => Layer::Dungeon,
        (MapName::Underground, _) => Layer::Underground,
        (MapName::Dlc, _) => Layer::Dlc,
        _ => Layer::Overworld,
    };
    p.global = Some(Global {
        grid_area: 60,
        x: 0.0,
        y: 100.0,
        z: 0.0,
    });
    p.map = Some(MapPoint {
        name: map,
        x,
        y,
        live: inside.is_none(),
    });
    p.inside = inside.map(|[x, y]| MapPoint {
        name: map,
        x,
        y,
        live: true,
    });
    p.debug = Debug::default();
    p
}

struct Seed {
    rec: Recorder,
    t: u64,
    play: u64,
    level: u32,
    deaths: u32,
    mounted: bool,
    death_boss: Option<i32>,
    flags: Vec<u32>,
    routes: Option<RouteMarks>,
    at: (MapName, f32, f32),
    h: f32,
    /// The normal enemies killed so far.
    kills: Vec<KillSeen>,
}

impl Seed {
    /// `n` normal enemies of a made-up kind killed, then a reading.
    fn kill(&mut self, n: usize, npc_param: i32, model: u32, name: Option<(i32, &str)>) {
        for i in 0..n {
            self.kills.push(KillSeen {
                npc_param,
                model,
                name_id: name.map(|x| x.0),
                name: name.map(|x| x.1.to_string()),
                // One of a kind in the preview by the radius rule.
                near: i == 0 && n >= 6,
            });
        }
        self.stay(1);
    }

    fn feed(&mut self, mut p: Position) {
        if let Some(g) = p.global.as_mut() {
            g.y = self.h;
        }
        let mut l = live(self.level, self.play, self.deaths);
        l.kills = self.kills.len() as u32;
        l.recent_kills = self.kills[self.kills.len().saturating_sub(RECENT_KILLS)..].to_vec();
        l.mounted = self.mounted;
        l.death_boss = self.death_boss;
        let flags = Arc::new(self.flags.clone());
        let routes = self.routes.take();
        self.rec.step(&Reading {
            position: &p,
            live: Some(&l),
            flags: Some(&flags),
            routes: routes.as_ref(),
        });
    }

    fn tick(&mut self, ms: u64) {
        self.t += ms;
        self.play += ms;
    }

    /// Walks (or rides) on the current map to (x, y) at `speed` m/s.
    fn go(&mut self, x: f32, y: f32, speed: f32) {
        let (map, x0, y0) = self.at;
        let len = (x - x0).hypot(y - y0);
        let steps = (len / (speed * 0.5)).ceil().max(1.0) as u32;
        for i in 1..=steps {
            let f = i as f32 / steps as f32;
            // A gentle bend, so the trail is no ruler line.
            let bend = (f * std::f32::consts::PI).sin() * len * 0.08;
            self.tick(500);
            let p = place(
                self.t,
                map,
                x0 + (x - x0) * f - bend * 0.3,
                y0 + (y - y0) * f + bend,
                None,
            );
            self.feed(p);
        }
        self.at = (map, x, y);
    }

    /// Stands for a while (time passes, nothing moves).
    fn stay(&mut self, secs: u32) {
        let (map, x, y) = self.at;
        for _ in 0..secs {
            self.tick(1000);
            self.feed(place(self.t, map, x, y, None));
        }
    }

    /// A load screen, then the player at (x, y) on `map`.
    fn load_to(&mut self, map: MapName, x: f32, y: f32) {
        for _ in 0..8 {
            self.tick(500);
            self.feed(Position::with_status(Status::NoPlayer, self.t));
        }
        self.at = (map, x, y);
        self.stay(2);
    }

    fn set(&mut self, flag: u32) {
        self.flags.push(flag);
        self.flags.sort_unstable();
        self.flags.dedup();
        self.stay(1);
    }

    fn die(&mut self, boss: Option<i32>) {
        self.death_boss = boss;
        self.deaths += 1;
        self.stay(3);
        self.death_boss = None;
    }
}

/// Feeds the made-up history of the preview character into the logbook
/// in `data_dir`: two hours of it, from three hours before `now`. Nothing when that character's logbook
/// exists already. Returns how many events it holds.
pub fn seed(data_dir: &Path, who: &Character, now: u64) -> usize {
    if data_dir.join(DIR).join(&who.key).exists() {
        return 0;
    }
    let start = now.saturating_sub(3 * HOUR_MS);
    let mut rec = Recorder::new(Some(data_dir));
    rec.catalog = catalog();
    rec.switch(who, start);
    let mut s = Seed {
        rec,
        t: start,
        play: 40 * 60 * 1000,
        level: 9,
        deaths: 0,
        mounted: false,
        death_boss: None,
        // The save's state when the logbook began: one grace lit.
        flags: vec![9101],
        routes: Some(RouteMarks {
            routes: vec![("preview-route".into(), "Preview route".into())],
            reached: vec![],
        }),
        at: (MapName::Overworld, 3671.0, 7217.0),
        h: 100.0,
        kills: Vec::new(),
    };
    s.stay(3);
    // Normal enemies killed on the way (made-up kinds: two unnamed
    // models, one with two rows, and one named).
    s.kill(7, 99_000_010, 9900, None);
    s.kill(3, 99_000_020, 9900, None);
    s.kill(4, 99_100_000, 9910, None);
    // Limgrave on foot: an item, then a quick route made.
    s.go(3700.0, 7150.0, 1.6);
    s.set(9001);
    s.routes = Some(RouteMarks {
        routes: vec![
            ("preview-route".into(), "Preview route".into()),
            ("quick-route".into(), "Quick route".into()),
        ],
        reached: vec![],
    });
    s.stay(1);
    // On Torrent up to Stormhill; the castle grace lit, a waypoint.
    s.mounted = true;
    s.go(3500.0, 7000.0, 14.0);
    s.go(3310.0, 6840.0, 14.0);
    s.mounted = false;
    s.kill(5, 99_000_010, 9900, None);
    s.kill(1, 99_200_000, 9920, Some((9_920_000, "Preview Brigand")));
    s.set(9102);
    s.routes = Some(RouteMarks {
        routes: vec![
            ("preview-route".into(), "Preview route".into()),
            ("quick-route".into(), "Quick route".into()),
        ],
        reached: vec![("quick-route".into(), 1, s.t, "Preview grace castle".into())],
    });
    s.stay(1);
    // The boss: two deaths with its health bar shown, levels between.
    for _ in 0..2 {
        s.go(3335.0, 6875.0, 2.0);
        s.stay(240);
        s.die(Some(9201000));
        s.load_to(MapName::Overworld, 3303.0, 6829.0);
        s.level += 2;
        s.stay(5);
    }
    s.go(3335.0, 6875.0, 2.0);
    s.stay(30);
    s.set(9201);
    s.level += 1;
    s.stay(2);
    // Fast travel south: a chest.
    s.load_to(MapName::Overworld, 4072.0, 8579.0);
    s.set(9103);
    s.rec.gate(9_401, GateSeen::Opened("a door"), s.t);
    s.go(4090.0, 8560.0, 1.8);
    s.rec.way(&serde_json::json!({ "t": s.t, "way": {
        "waypoint": 1, "to": ["overworld", 4120., 8600., 100.],
        "from": ["overworld", 4090., 8560., 100.], "found": true, "reason": null, "m": 62.,
        "ends_short": false, "blocked": null, "shorter": null,
        "parts": [["overworld", [[4090., 8560., 100.], [4094., 8590., 100.], [4120., 8600., 100.]]]],
    }}));
    s.set(9002);
    s.kill(6, 99_100_000, 9910, None);
    s.stay(1500);
    // Back north, into the cave: its grace, a death to its beast, a
    // corpse.
    s.load_to(MapName::Overworld, 3671.0, 7217.0);
    s.go(3649.0, 7047.0, 1.8);
    let mut y = 7040.0;
    for _ in 0..40 {
        s.tick(500);
        y -= 1.0;
        s.feed(place(
            s.t,
            MapName::Overworld,
            3649.0,
            7047.0,
            Some([3605.0, y]),
        ));
    }
    s.flags.push(9106);
    s.flags.sort_unstable();
    for _ in 0..4 {
        s.tick(500);
        s.feed(place(
            s.t,
            MapName::Overworld,
            3649.0,
            7047.0,
            Some([3601.0, 6962.0]),
        ));
    }
    s.deaths += 1;
    for _ in 0..4 {
        s.tick(500);
        s.feed(place(
            s.t,
            MapName::Overworld,
            3649.0,
            7047.0,
            Some([3601.0, 6962.0]),
        ));
    }
    s.load_to(MapName::Overworld, 3671.0, 7217.0);
    s.flags.push(9003);
    s.flags.sort_unstable();
    s.stay(1);
    // Down to the river (a lift: no load screen), a quest step there.
    s.rec.gate(9_402, GateSeen::Moved, s.t);
    s.h = 40.0;
    s.at = (MapName::Underground, 5026.0, 6285.0);
    s.stay(5);
    s.h = 100.0;
    s.set(9104);
    s.go(5100.0, 6350.0, 1.8);
    s.set(9301);
    s.stay(1800);
    // Into the Realm of Shadow, a grace, a walk.
    s.load_to(MapName::Dlc, 4472.0, 5960.0);
    s.set(9105);
    s.go(4550.0, 6020.0, 1.8);
    s.level += 1;
    s.stay(1800);
    // Home to Elleh, where the live walk goes on.
    s.load_to(MapName::Overworld, 3671.0, 7217.0);
    s.stay(5);
    s.rec.flush(s.t, true);
    s.rec.events(&[], None, MAX_PAGE).events.len()
}
