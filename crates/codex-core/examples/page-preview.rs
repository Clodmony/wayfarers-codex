//! Serves the page with a map folder and a made-up walk, to look at the page
//! without the game:
//!
//!   cargo run -p codex-core --example page-preview -- <map folder> <data folder> [port]
//!
//! The data folder holds routes, markers, the LAN setting and paired
//! devices, as the DLL's `wayfarers_codex/` folder does; use a scratch
//! folder, never a player's. With `[lan] enabled = true` in its
//! `config.toml` (or switched on the page's Devices tab) the preview is
//! reachable from the LAN as the game's server is.
//!
//! `PREVIEW_PLATFORM=windows` makes the server behave as on Windows (the
//! firewall hint on the Devices tab; the listeners side by side, which
//! Linux refuses for 0.0.0.0, so keep LAN access off then).
//!
//! The map folder is the overworld's (`map`); the underground's and the
//! DLC's are taken from beside it (`map-underground`, `map-dlc`) when they
//! are there. `PREVIEW_NO_DLC=1` shows the DLC's map as not installed.
//!
//! The walk circles the Church of Elleh (a 60 m circle, once every 10.5 s),
//! steps into a cave (Groveside Cave, m31_03) every third 10 s and comes
//! back out. If the file named by `PREVIEW_PLACE_FILE` exists, it says
//! where to walk instead: `overworld` (the walk above), `underground` (a
//! circle at the Siofra River grace, reached as by the lift: no load
//! screen) or `dlc` (a circle at the Gravesite Plain grace, after a load
//! screen), so a test can move the player between maps.
//! While the file named by `PREVIEW_HOLD_FILE` exists, the walk stands still.
//! `PREVIEW_NO_CAVE=1` leaves out the cave: the walk stays on the circle
//! and live, so a test of what the page shows from the live position does
//! not depend on when it runs.
//!
//! `PREVIEW_REAL_PATHS=<folder>` serves the walking paths of a folder as
//! the DLL builds it (`overworld.bin` ..., `paths.json`, `links.json`), to
//! time `/api/path/order` on the real graphs (stage 62); the dungeons'
//! marks come from the data folder's `items.json`, if there.
//!
//! With it the flags of `PREVIEW_GATES_FILE` are the world the doors and
//! lifts of the paths are read against too, read again every step, and the
//! place `at <x> <y> <height>` stands on that point of the overworld's map
//! (reached by a load screen when it is over 400 m away).
//!
//! `PREVIEW_REPORTS=<folder>` answers `/api/guidetest` with that folder's
//! `guidetest.json`, read again every step, and writes the lines of the
//! game's banner into its `banner.txt`: a game script's dry run.
//!
//! `PREVIEW_PATHS=1` gives the overworld a made-up walking-path graph
//! (written into the data folder's `paths/`): open ground from pixel
//! (3400, 7000) to (4000, 7500) around the walk, cut by a wall at x = 3795
//! that ends at y = 7400, and a separate island at (4100..4200,
//! 7100..7200) that cannot be reached; and the underground open ground from
//! (3400, 7200) to (3700, 7400) at height -500, with a lift down to it
//! from the overworld at (3500, 7300) (`links.json`). Under the walk lies
//! a made-up cave (the block `m31_07`, marked as a small dungeon in the
//! folder's `paths.json`): a passage at height 60 from its mouth at
//! (3640, 7248) east to (3760, 7248), and a chamber no way reaches, 80 m
//! under the field at (3700..3740, 7300) (the cave's mark, its entrance,
//! is in the folder's `items.json`); the place `cave` puts the player
//! into the passage, at (3700, 7248). North of the field lies a ledge 40 m up
//! ((3600..3680, 6900..6980) at height 140) that two spiritsprings at
//! its foot reach, at (3632, 7000) and, sealed by a cairn, at (3664,
//! 7000); a third stands in the Realm of Shadow at (4480, 6000)
//! (`springs.json`).
//!
//! `PREVIEW_DUNGEONS=<folder>` serves that folder's floor plans of the
//! small dungeons (`plans.json` and the plans' files, as the DLL writes
//! them into `dungeons/`; stage 42); the place `cave-low` puts the player
//! 30 m east of `cave` and 20 m lower.
//!
//! The in-game guide's settings are read from and saved in the data
//! folder's `config.toml`; a few made-up Sites of Grace stand in for the
//! game's (all discovered but one), so the page offers fast travel.
//! `PREVIEW_GRACE=1` offers the grace light styles; any other text is the
//! reason they are not offered (without it: the game is not running).
//! `PREVIEW_ITEMS=<items.json>` serves that item list (use a made-up one or
//! one built in scratch); the flags in the file `PREVIEW_PICKED_FILE` (one
//! number per line or separated by spaces, read again every step) are the
//! items picked up; while the file `PREVIEW_GATHERED_FILE` exists, the
//! gathered pickups' state counts as read (stage 45); while the file
//! `PREVIEW_GATES_FILE` exists, it is what the items' gates are read
//! against: flags that are on, and key items held as `<id>x<count>`. `PREVIEW_ICONS=<icons folder>` serves that folder's
//! icon set (`items.json` and its sheets) for the list; without it the
//! page shows dots. `PREVIEW_DETAILS=<details.json>` serves that file as
//! the items' and bosses' details. `PREVIEW_PLACES=<folder>` serves the places of that
//! folder (`places.json`, and the symbols in `symbols/` if it is there);
//! their flags are in the same file as the items'. `PREVIEW_QUESTS=<quests.json>`
//! serves that file as the quests (their flags are in that file too).
//! `PREVIEW_LOOKUP=<folder>` answers `/api/details/item` and `/api/icon`
//! from that folder (stage 36): `items.json` maps `"<t>:<id>"` to an
//! item's answer (`t` as a number, the page's names as the DLL takes
//! them), and `<icon id>.png` are the icons; the requests are counted in
//! `asked.txt` there.
//! `PREVIEW_TRAVEL=<folder>` offers travel to a grace (stage 55) with a
//! made-up game: the word in `refuse.txt` there (read every step) is why
//! the game says no (`fighting`, `menu`, or any sentence as the game's
//! own; empty or no file: travel is possible); the graces travelled to
//! are noted in `asked.txt`.
//!
//! The explored map is kept in the data folder's `explored/` for a made-up
//! character in save slot 0 ("Preview Wayfarer", or the name in
//! `PREVIEW_CHARACTER`).
//!
//! The logbook is kept in the data folder's `logbook/` and records the
//! walk as the game's would. `PREVIEW_LOGBOOK=1` gives that character a
//! made-up history first (three hours ending now: every kind of event, a
//! trail on every map, boss tries, made-up names; only when its logbook
//! does not exist yet) and made-up readings of its level, attributes,
//! equipment and play time; the number in the file named by
//! `PREVIEW_DEATHS_FILE` (read every step) is its deaths: raise it to die.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use codex_core::coords::{BlockId, MapName, WorldMapper};
use codex_core::guide::Grace;
use codex_core::lan::{Lan, Platform};
use codex_core::navigate::PathsStatus;
use codex_core::paths::GraphBuilder;
use codex_core::server::{self, Hub, ItemsState, ItemsStatus, MapState, MapStatus};
use codex_core::store::Store;
use codex_core::tracker::{RawSample, Tracker};

/// Two previews as co-op partners: each message is a file.
struct FileMail {
    folder: PathBuf,
    me: u64,
    them: u64,
    n: u64,
}

impl codex_core::coop::Carrier for FileMail {
    fn peers(&mut self) -> Vec<codex_core::coop::Peer> {
        vec![codex_core::coop::Peer {
            id: self.them,
            friend: true,
        }]
    }

    fn send(&mut self, to: u64, bytes: &[u8], _sure: bool) {
        self.n += 1;
        let to = self.folder.join(to.to_string());
        let new = to.join(format!("{:09}.new", self.n));
        let _ = std::fs::create_dir_all(&to);
        if std::fs::write(&new, bytes).is_ok() {
            let _ = std::fs::rename(&new, new.with_extension("msg"));
        }
    }

    fn receive(&mut self) -> Vec<(u64, Vec<u8>)> {
        let Ok(dir) = std::fs::read_dir(self.folder.join(self.me.to_string())) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = (dir.flatten().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "msg"))
            .collect();
        files.sort();
        (files.iter())
            .filter_map(|f| {
                let bytes = std::fs::read(f).ok()?;
                std::fs::remove_file(f).ok()?;
                Some((self.them, bytes))
            })
            .collect()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let map_dir = PathBuf::from(
        args.get(1)
            .expect("usage: page-preview <map folder> <data folder> [port]"),
    );
    let data_dir = PathBuf::from(
        args.get(2)
            .expect("usage: page-preview <map folder> <data folder> [port]"),
    );
    let port = args.get(3).map_or("47812", String::as_str);
    let hub = Hub::new();
    let no_dlc = std::env::var("PREVIEW_NO_DLC").as_deref() == Ok("1");
    for (name, dir) in [
        (MapName::Overworld, map_dir.clone()),
        (
            MapName::Underground,
            map_dir.with_file_name("map-underground"),
        ),
        (MapName::Dlc, map_dir.with_file_name("map-dlc")),
    ] {
        if name == MapName::Dlc && no_dlc {
            hub.set_map(name, MapStatus::new(MapState::Absent), None);
            continue;
        }
        let Ok(text) = std::fs::read_to_string(dir.join("map.json")) else {
            assert!(name != MapName::Overworld, "map.json in the map folder");
            let mut status = MapStatus::new(MapState::Failed);
            status.error = Some(format!("no map in {}", dir.display()));
            hub.set_map(name, status, None);
            continue;
        };
        let manifest: serde_json::Value = serde_json::from_str(&text).expect("valid map.json");
        let mut status = MapStatus::new(MapState::Ready);
        status.build = manifest["build"].as_str().map(String::from);
        status.image_px = manifest["image_px"].as_u64().unwrap_or(0) as u32;
        status.tile_px = manifest["tile_px"].as_u64().unwrap_or(256) as u32;
        status.min_zoom = manifest["min_zoom"].as_i64().unwrap_or(0) as i32;
        hub.set_map(name, status, Some(dir));
    }
    if std::env::var("PREVIEW_PLATFORM").as_deref() == Ok("windows") {
        hub.set_platform(Platform::Windows);
    }
    // Our me3 profiles as the DLL keeps them on a start: PREVIEW_PROFILES is
    // a folder with the profiles and their data folder (wayfarers_codex).
    if let Some(dir) = std::env::var_os("PREVIEW_PROFILES").map(PathBuf::from) {
        let (report, lines) = codex_core::profile::on_start(
            &dir,
            &dir.join("wayfarers_codex"),
            codex_core::profile::VERSION,
        );
        for line in lines {
            println!("{line}");
        }
        hub.set_report("profiles", report);
    }
    let store = Store::open(&data_dir);
    for problem in store.view().problems {
        println!("data problem: {problem}");
    }
    if let Some(e) = store.folder_error() {
        println!("data folder cannot be written: {e}");
    }
    hub.attach_store(store);
    if let Some(path) = std::env::var_os("PREVIEW_ITEMS") {
        let bytes = std::fs::read(&path).expect("the PREVIEW_ITEMS file");
        let file: serde_json::Value = serde_json::from_slice(&bytes).expect("a valid item list");
        let mut status = ItemsStatus::new(ItemsState::Ready);
        status.build = file["build"].as_str().map(String::from);
        status.lang = file["lang"].as_str().map(String::from);
        status.entries = file["entries"].as_array().map_or(0, Vec::len);
        hub.set_items(status, Some(std::sync::Arc::new(bytes)));
    }
    if let Some(dir) = std::env::var_os("PREVIEW_ICONS").map(PathBuf::from) {
        let text =
            std::fs::read_to_string(dir.join("items.json")).expect("items.json in PREVIEW_ICONS");
        let manifest: serde_json::Value =
            serde_json::from_str(&text).expect("a valid icon manifest");
        hub.set_item_icons(Some(dir), manifest["build"].as_str().map(String::from));
    }
    hub.attach_travel(&data_dir);
    let travel =
        std::env::var_os("PREVIEW_TRAVEL").map(|d| std::sync::Arc::new(FolderTravel(d.into())));
    if let Some(t) = &travel {
        hub.set_travel(Ok(()), Some(t.clone()));
    }
    if let Some(dir) = std::env::var_os("PREVIEW_LOOKUP").map(PathBuf::from) {
        hub.set_item_lookup(Some(std::sync::Arc::new(FolderLookup(dir))));
    }
    if let Some(path) = std::env::var_os("PREVIEW_DETAILS") {
        let bytes = std::fs::read(&path).expect("the PREVIEW_DETAILS file");
        let file: serde_json::Value = serde_json::from_slice(&bytes).expect("valid details");
        hub.set_details(
            Some(std::sync::Arc::new(bytes)),
            file["build"].as_str().map(String::from),
        );
    }
    if let Some(dir) = std::env::var_os("PREVIEW_PLACES").map(PathBuf::from) {
        let bytes = std::fs::read(dir.join("places.json")).expect("places.json in PREVIEW_PLACES");
        let file: serde_json::Value = serde_json::from_slice(&bytes).expect("a valid places list");
        let symbols = std::fs::read(dir.join("symbols").join("symbols.json")).ok();
        hub.set_places(server::PlacesData {
            state: ItemsState::Ready,
            build: file["build"].as_str().map(String::from),
            count: file["places"].as_array().map_or(0, Vec::len),
            list: Some(std::sync::Arc::new(bytes)),
            symbols_dir: symbols.is_some().then(|| dir.join("symbols")),
            symbols: symbols.map(std::sync::Arc::new),
            ..Default::default()
        });
    }
    if let Some(path) = std::env::var_os("PREVIEW_QUESTS").map(PathBuf::from) {
        let bytes = std::fs::read(&path).expect("the file in PREVIEW_QUESTS");
        let file: serde_json::Value = serde_json::from_slice(&bytes).expect("a valid quests list");
        hub.set_quests(server::QuestsData {
            state: ItemsState::Ready,
            build: file["build"].as_str().map(String::from),
            count: file["lines"].as_array().map_or(0, Vec::len),
            list: Some(std::sync::Arc::new(bytes)),
            ..Default::default()
        });
    }
    let picked_file = std::env::var_os("PREVIEW_PICKED_FILE").map(PathBuf::from);
    let gathered_file = std::env::var_os("PREVIEW_GATHERED_FILE").map(PathBuf::from);
    let gates_file = std::env::var_os("PREVIEW_GATES_FILE").map(PathBuf::from);
    // LAN access as in the DLL: `config.toml` and `devices.json` in the
    // data folder, switched on the page's Devices tab.
    hub.set_log(|m| println!("{m}"));
    hub.attach_lan(Lan::open(&data_dir));
    // A made-up log for "Report a problem".
    let log = data_dir.join("preview.log");
    let _ = std::fs::write(
        &log,
        "[1] Wayfarer’s Codex 0 loaded\n[2] running from C:\\Users\\Preview\\codex\n[3] listening on 192.168.1.70\n",
    );
    hub.set_problem_report(codex_core::report::Source {
        log,
        mod_dir: data_dir.clone(),
        data_dir: data_dir.clone(),
        version: codex_core::profile::VERSION,
    });
    hub.attach_guide(&data_dir);
    hub.attach_explored(&data_dir);
    hub.attach_logbook(&data_dir);
    let logbook = std::env::var("PREVIEW_LOGBOOK").as_deref() == Ok("1");
    let deaths_file = std::env::var_os("PREVIEW_DEATHS_FILE").map(PathBuf::from);
    let who = std::env::var("PREVIEW_CHARACTER").unwrap_or_else(|_| "Preview Wayfarer".into());
    if logbook {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let n = codex_core::logbook::preview::seed(
            &data_dir,
            &codex_core::explored::Character::new(0, &who),
            now,
        );
        println!("logbook: made-up history with {n} events");
    }
    let started = std::time::Instant::now();
    // Made-up graces at places of the stage 2 and 7 tours (not the game's
    // names).
    let grace = |id, map, x, y, name: &str, discovered| Grace {
        id,
        map,
        x,
        y,
        h: None,
        name: Some(name.to_string()),
        text_id: 0,
        discovered,
    };
    hub.try_set_graces(vec![
        grace(
            61423600,
            MapName::Overworld,
            3671.0,
            7217.0,
            "Preview grace Elleh",
            true,
        ),
        grace(
            100001,
            MapName::Overworld,
            3303.0,
            6829.0,
            "Preview grace castle",
            true,
        ),
        grace(
            61433100,
            MapName::Overworld,
            4072.0,
            8579.0,
            "Preview grace south",
            true,
        ),
        grace(
            62374400,
            MapName::Overworld,
            2402.0,
            5346.0,
            "Preview grace lake",
            false,
        ),
        grace(
            120200,
            MapName::Underground,
            5026.0,
            6285.0,
            "Preview grace river",
            true,
        ),
        grace(
            61454100,
            MapName::Dlc,
            4472.0,
            5960.0,
            "Preview grace shadow",
            true,
        ),
    ]);
    match std::env::var("PREVIEW_GRACE").as_deref() {
        Ok("1") => hub.set_grace_light(Ok(())),
        Ok(reason) if !reason.is_empty() => hub.set_grace_light(Err(reason.into())),
        _ => {}
    }
    server::start_progress(hub.clone()).unwrap();
    let preview_paths = std::env::var("PREVIEW_PATHS").as_deref() == Ok("1");
    if preview_paths {
        let dir = data_dir.join("paths");
        std::fs::create_dir_all(&dir).unwrap();
        let (graph, cave) = made_up_graph();
        std::fs::write(dir.join("overworld.bin"), graph.to_bytes()).unwrap();
        // The build's manifest, as far as the page's server reads it:
        // the cave's nodes.
        std::fs::write(
            dir.join("paths.json"),
            serde_json::json!({"maps": {"overworld": {"legacy": {"m31_07_00_00": cave}}}})
                .to_string(),
        )
        .unwrap();
        // The cave's mark on the map (its entrance), where the item list
        // beside the graphs has the dungeons' marks.
        if !data_dir.join("items.json").exists() {
            std::fs::write(
                data_dir.join("items.json"),
                serde_json::json!({"dungeons": [{"id": "m31_07", "name": "Test Hollow",
                    "map": "overworld", "x": 3640.0, "y": 7248.0, "h": 100.0}]})
                .to_string(),
            )
            .unwrap();
        }
        let mut below = GraphBuilder::default();
        add_field(
            &mut below,
            [3400.0, 3700.0, 7200.0, 7400.0],
            -500.0,
            &|_, _| false,
        );
        // A cave by itself, where only the game carries the player.
        add_field(
            &mut below,
            [3800.0, 3900.0, 7200.0, 7300.0],
            -500.0,
            &|_, _| false,
        );
        std::fs::write(
            dir.join("underground.bin"),
            below.finish(MapName::Underground).to_bytes(),
        )
        .unwrap();
        let end = |map, at| codex_core::paths::LinkEnd { map, at };
        let lift = codex_core::paths::Link {
            kind: codex_core::paths::LinkKind::Lift,
            from: end(MapName::Overworld, [3500.0, 7300.0, 100.0]),
            to: end(MapName::Underground, [3504.0, 7300.0, -500.0]),
            two_way: true,
            needs: None,
            entity: 1,
            name: None,
            gate: None,
            doubtful: false,
        };
        use codex_core::paths::{Link, LinkKind};
        // Stage 23a: a way with a need that is much shorter than the
        // lift (it must not be taken while the lift is free), a dungeon
        // without a graph that needs a medallion (the only way onto the
        // plateau), and a warp (the only way into the far cave).
        let shortcut = Link {
            kind: LinkKind::Portal,
            from: end(MapName::Overworld, [3740.0, 7260.0, 100.0]),
            to: end(MapName::Underground, [3600.0, 7340.0, -500.0]),
            two_way: false,
            needs: Some("a key nobody has".into()),
            entity: 2,
            name: None,
            gate: None,
            doubtful: false,
        };
        let hidden = Link {
            kind: LinkKind::Dungeon,
            from: end(MapName::Overworld, [3990.0, 7350.0, 100.0]),
            to: end(MapName::Overworld, [4104.0, 7350.0, 100.0]),
            two_way: true,
            needs: Some("the Secret Medallion (both halves)".into()),
            entity: 0,
            name: Some("the Hidden Path".into()),
            gate: None,
            doubtful: false,
        };
        let forge = Link {
            kind: LinkKind::Warp,
            from: end(MapName::Overworld, [3700.0, 7100.0, 100.0]),
            to: end(MapName::Underground, [3850.0, 7250.0, -500.0]),
            two_way: false,
            needs: None,
            entity: 0,
            name: Some("rest at the forge and talk to the maiden".into()),
            gate: None,
            doubtful: false,
        };
        // Stage 39: two spiritsprings under the ledge north of the
        // field (the second sealed by a cairn), placed on the graph as
        // the build does it, and one in the Realm of Shadow, whose map
        // has no graph here.
        use codex_core::paths::{Spring, SpringFall, SpringTop};
        let spring = |x: f32, sealed| Spring {
            map: MapName::Overworld,
            at: [x, 7000.0, 100.0],
            rise: 30.0,
            fall: Some(SpringFall {
                at: [x, 7000.0],
                radius: 15.0,
                top: 142.0,
            }),
            sealed,
            tops: Vec::new(),
        };
        let mut springs = vec![spring(3632.0, false), spring(3664.0, true)];
        graph.place_springs(&mut springs);
        let mut links = vec![lift, shortcut, hidden, forge];
        links.extend(springs.iter().flat_map(Spring::links));
        springs.push(Spring {
            map: MapName::Dlc,
            at: [4480.0, 6000.0, 50.0],
            rise: 20.0,
            fall: None,
            sealed: false,
            tops: vec![SpringTop {
                at: [4490.0, 6000.0, 72.0],
                up: true,
                down: false,
            }],
        });
        std::fs::write(
            dir.join(codex_core::paths::SPRINGS_FILE),
            serde_json::to_string(&springs).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join(codex_core::navigate::LINKS_FILE),
            serde_json::to_string(&links).unwrap(),
        )
        .unwrap();
        hub.set_live_paths(
            PathsStatus {
                state: MapState::Ready,
                maps: vec![MapName::Overworld, MapName::Underground],
                ..Default::default()
            },
            dir,
        );
        // The preview simulates its own working lift and spiritsprings.
        // Supply that state explicitly, as the game supplies a snapshot; the
        // springs lift the steed only, so his whistle (goods 130) is held.
        let watch = hub.gate_watch().expect("preview path watch");
        let mut world = codex_core::ways::WorldState::fresh();
        world.count_item(130, 1);
        hub.observe_world(&watch, world);
        assert!(hub.take_world_state());
    }
    if let Some(dir) = std::env::var_os("PREVIEW_REAL_PATHS").map(PathBuf::from) {
        hub.set_live_paths(
            PathsStatus {
                state: MapState::Ready,
                maps: MapName::ALL.to_vec(),
                ..Default::default()
            },
            dir,
        );
        if let Some(watch) = hub.gate_watch() {
            hub.observe_world(&watch, codex_core::ways::WorldState::fresh());
            hub.take_world_state();
        }
    }
    // A folder of floor plans as the DLL builds them (stage 42): its
    // `plans.json` and the plans' files.
    if let Some(dir) = std::env::var_os("PREVIEW_DUNGEONS").map(PathBuf::from) {
        let index: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("plans.json")).unwrap()).unwrap();
        hub.set_dungeons(
            server::DungeonsStatus {
                state: MapState::Ready,
                build: index["fingerprint"]
                    .as_str()
                    .unwrap_or("preview")
                    .to_string(),
                dungeons: index["dungeons"].clone(),
                ..Default::default()
            },
            Some(dir),
        );
    }
    server::start_paths(hub.clone()).unwrap();
    let addr = server::start(
        &format!("127.0.0.1:{port}"),
        hub.clone(),
        codex_core::web::PAGE,
    )
    .unwrap();
    println!("http://{addr}/");

    // The made-up cave of `PREVIEW_PATHS` lies under the Elleh tile, in
    // its frame; the cave the walk visits by itself (m31_03) is placed
    // nowhere, as a dungeon the game gives no conversion for.
    let mapper = WorldMapper::new(vec![codex_core::coords::LegacyConv {
        src: (31, 7, 0),
        src_pos: [0.0; 3],
        dst: (60, 42, 36),
        dst_pos: [0.0; 3],
    }]);
    let made_up_cave = BlockId::from_parts(31, 7, 0, 0).0;
    let mut tracker = Tracker::new();
    let tile = BlockId::from_parts(60, 42, 36, 0).0;
    let cave = BlockId::from_parts(31, 3, 0, 0).0;
    // Siofra River is under the overworld's grid: walked in the Elleh
    // tile's frame, as after the lift. The DLC has its own grid.
    let siofra = BlockId::from_parts(12, 2, 0, 0).0;
    let gravesite = BlockId::from_parts(61, 45, 41, 0).0;
    let place_file = std::env::var_os("PREVIEW_PLACE_FILE").map(PathBuf::from);
    let hold_file = std::env::var_os("PREVIEW_HOLD_FILE").map(PathBuf::from);
    let mut banner = String::new();
    let reports = std::env::var_os("PREVIEW_REPORTS").map(PathBuf::from);
    let real_paths = std::env::var_os("PREVIEW_REAL_PATHS").is_some();
    // Pretended co-op partners: a JSON list as `/api/coop` has it.
    let partners_file = std::env::var_os("PREVIEW_PARTNERS_FILE").map(PathBuf::from);
    if partners_file.is_some() {
        hub.set_coop_ready(true);
    }
    // Or a real partner: another preview, over files in a folder both know.
    // PREVIEW_COOP_MAIL=<folder>:<my number>:<theirs>:<my name>.
    if let Ok(mail) = std::env::var("PREVIEW_COOP_MAIL") {
        let part: Vec<&str> = mail.rsplitn(4, ':').collect();
        let [name, theirs, mine, folder] = part[..] else {
            panic!("PREVIEW_COOP_MAIL=<folder>:<me>:<them>:<name>");
        };
        let mut post = FileMail {
            folder: folder.into(),
            me: mine.parse().expect("my number"),
            them: theirs.parse().expect("their number"),
            n: 0,
        };
        let (hub, name) = (hub.clone(), name.to_string());
        hub.set_coop_ready(true);
        std::thread::spawn(move || {
            let begun = std::time::Instant::now();
            loop {
                let about = codex_core::coop::About {
                    level: Some(50),
                    health: Some(100),
                };
                hub.coop_step(
                    &mut post,
                    &name,
                    about,
                    Some(90.0),
                    begun.elapsed().as_millis() as u64,
                );
                std::thread::sleep(std::time::Duration::from_millis(125));
            }
        });
    }
    let no_cave = std::env::var("PREVIEW_NO_CAVE").as_deref() == Ok("1");
    let mut place = String::from("overworld");
    let mut player_ptr = 1usize;
    // Runs until stopped (Ctrl+C).
    let mut step = 0u64;
    loop {
        if step < 2 || !hold_file.as_ref().is_some_and(|f| f.exists()) {
            step += 1;
        }
        if let Some(t) = &travel {
            hub.try_set_travel_now(codex_core::travel::Now {
                refusal: t.refusal(),
            });
        }
        let t = step as f32 / 20.0 * 0.6;
        let want = place_file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map_or("overworld".to_string(), |s| s.trim().to_string());
        // Into or out of the DLC: a load screen (a new player object).
        let load = step == 1
            || (want != place && (want == "dlc" || place == "dlc"))
            || far_apart(&place, &want);
        if load {
            player_ptr += 1;
        }
        place = want;
        let circle = |cx: f32, y: f32, cz: f32| [cx + 40.0 * t.cos(), y, cz + 40.0 * t.sin()];
        // `at <x> <y> <height>`: standing on a point of the overworld's map
        // (the chunk's origin, 8 m, is taken off below).
        let at: Vec<f32> = place
            .strip_prefix("at ")
            .map(|p| {
                p.split_whitespace()
                    .filter_map(|w| w.parse().ok())
                    .collect()
            })
            .unwrap_or_default();
        let (block, local) = match place.as_str() {
            _ if at.len() == 3 => {
                let (col, row) = ((at[0] / 256.0).floor(), (at[1] / 256.0).floor());
                (
                    BlockId::from_parts(60, 28 + col as u8, 64 - row as u8, 0).0,
                    [
                        at[0] - col * 256.0 - 120.0,
                        at[2],
                        row * 256.0 + 136.0 - at[1],
                    ],
                )
            }
            // After a load the frame is the block loaded into: the Elleh
            // tile, then down to Siofra.
            "underground" if load => (tile, circle(1314.0, -600.0, 1011.0)),
            "underground" => (siofra, circle(1314.0, -600.0, 1011.0)),
            "dlc" => (gravesite, circle(-8.0, 393.0, 56.0)),
            // Pixel (3700, 7248) at height 60 (the chunk's origin is
            // taken off below).
            "cave" => (made_up_cave, [-12.0 + 8.0, 60.0, 48.0 + 8.0]),
            // 30 m east, 20 m lower: the made-up plan's lower floor.
            "cave-low" => (made_up_cave, [-12.0 + 38.0, 40.0, 48.0 + 8.0]),
            _ if !no_cave && (step / 200) % 3 == 2 => (cave, [-65.0, 100.0, 250.0]),
            _ => (tile, [-40.7 + 60.0 * t.cos(), 91.0, 79.3 + 60.0 * t.sin()]),
        };
        // Keep the simulated player on the fixture graph's actual floor.
        let mut local = local;
        if preview_paths && place == "overworld" && block == tile {
            local[1] = 100.0;
        }
        let sample = RawSample {
            unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
            player_ptr,
            block,
            previous_block: -1,
            havok: local,
            chunk: [8.0, 0.0, 8.0],
            debug_blocks: [-1, -1],
            game: None,
        };
        hub.set_character(codex_core::explored::Character::new(0, &who));
        if logbook {
            let deaths = deaths_file
                .as_ref()
                .and_then(|f| std::fs::read_to_string(f).ok())
                .and_then(|t| t.trim().parse().ok())
                .unwrap_or(0);
            let play = 40 * 60 * 1000 + 3 * 3_600_000 + started.elapsed().as_millis() as u64;
            hub.try_set_live(codex_core::logbook::preview::live(14, play, deaths));
        }
        hub.publish(tracker.update(&sample, &mapper));
        if let Some(file) = &partners_file {
            let list = std::fs::read(file).ok().filter(|_| hub.coop_shares());
            let list = list.and_then(|t| serde_json::from_slice(&t).ok());
            hub.set_partners(list.unwrap_or_default());
            let more = std::fs::read(file.with_extension("more")).ok();
            hub.set_partner_more(more.and_then(|t| serde_json::from_slice(&t).ok()));
        }
        if let Some(json) = reports
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join("guidetest.json")).ok())
        {
            hub.set_report("guidetest", json);
        }
        // The line of the game's banner, each time it is another one.
        if let Some(dir) = &reports
            && let Some(t) = hub.guide_frame().and_then(|f| f.target)
        {
            let line = codex_core::guide::notice::line(&t).unwrap_or_default();
            if line != banner {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(dir.join("banner.txt"))
                {
                    let _ = writeln!(f, "{line}");
                }
                banner = line;
            }
        }
        if let Some(text) = picked_file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
        {
            hub.set_picked(
                text.split_whitespace()
                    .filter_map(|w| w.parse().ok())
                    .collect(),
            );
        }
        // The world of the real paths' doors and lifts.
        if real_paths
            && let Some(watch) = hub.gate_watch()
            && let Some(text) = gates_file
                .as_ref()
                .and_then(|f| std::fs::read_to_string(f).ok())
        {
            let flags = text.split_whitespace().filter_map(|w| w.parse().ok());
            hub.observe_world(&watch, codex_core::ways::WorldState::read(flags, []));
        }
        // The items' gates: without the file their state is not known.
        if let Some(watch) = hub.item_gate_watch()
            && let Some(f) = &gates_file
        {
            let now = std::fs::read_to_string(f).ok().map(|text| {
                let mut now = codex_core::itemgates::Observed::default();
                for w in text.split_whitespace() {
                    if let Some((id, n)) = w.split_once('x') {
                        if let (Ok(id), Ok(n)) = (id.parse(), n.parse()) {
                            now.items.insert(id, n);
                        }
                    } else if let Ok(f) = w.parse() {
                        now.flags.insert(f);
                    }
                }
                now
            });
            hub.observe_item_gates(&watch, now);
        }
        if let Some(f) = &gathered_file {
            hub.set_gathered_read(f.exists());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Two `at` places a load screen apart (over 400 m on the map).
fn far_apart(a: &str, b: &str) -> bool {
    let xy = |p: &str| -> Option<[f32; 2]> {
        let mut w = p.strip_prefix("at ")?.split_whitespace();
        Some([w.next()?.parse().ok()?, w.next()?.parse().ok()?])
    };
    match (xy(a), xy(b)) {
        (Some(a), Some(b)) => (a[0] - b[0]).hypot(a[1] - b[1]) > 400.0,
        _ => a.starts_with("at ") != b.starts_with("at "),
    }
}

/// Open ground around the walk with a wall and an island (see above).
/// A field of nodes every 8 px at one height, joined to their neighbours.
fn add_field(
    b: &mut GraphBuilder,
    [x0, x1, y0, y1]: [f32; 4],
    h: f32,
    skip: &dyn Fn(f32, f32) -> bool,
) -> Vec<Option<u32>> {
    let (cols, rows) = (
        ((x1 - x0) / 8.0) as usize + 1,
        ((y1 - y0) / 8.0) as usize + 1,
    );
    let mut id = vec![None; cols * rows];
    for r in 0..rows {
        for c in 0..cols {
            let (x, y) = (x0 + c as f32 * 8.0, y0 + r as f32 * 8.0);
            if !skip(x, y) {
                id[r * cols + c] = Some(b.add_node([x, y, h]));
            }
        }
    }
    for r in 0..rows {
        for c in 0..cols {
            let Some(a) = id[r * cols + c] else { continue };
            if c + 1 < cols
                && let Some(n) = id[r * cols + c + 1]
            {
                b.add_two_way(a, n);
            }
            if r + 1 < rows
                && let Some(n) = id[(r + 1) * cols + c]
            {
                b.add_two_way(a, n);
            }
        }
    }
    id
}

/// The overworld's graph, and the node range of its cave.
fn made_up_graph() -> (codex_core::paths::Graph, [u32; 2]) {
    let mut b = GraphBuilder::default();
    // 76 nodes in a row.
    let land = add_field(&mut b, [3400.0, 4000.0, 7000.0, 7500.0], 100.0, &|x, y| {
        (x - 3795.0).abs() < 6.0 && y < 7400.0
    });
    add_field(&mut b, [4100.0, 4200.0, 7100.0, 7200.0], 100.0, &|_, _| {
        false
    });
    // A plateau that only a way with a need reaches (stage 23a).
    add_field(&mut b, [4100.0, 4200.0, 7300.0, 7400.0], 100.0, &|_, _| {
        false
    });
    // A ledge 40 m over the field's north edge that only the
    // spiritsprings at its foot reach (stage 39).
    add_field(&mut b, [3600.0, 3680.0, 6900.0, 6980.0], 140.0, &|_, _| {
        false
    });
    // The cave: a passage under the field, from the field's node at
    // its mouth.
    let mouth = land[31 * 76 + 30].expect("the field's node at (3640, 7248)");
    let mut prev = mouth;
    let mut range = [0, 0];
    // Split each 20 m descent in half, keeping the mouth and passage.
    for i in 1..=17 {
        let x = if i <= 4 { 4 * i } else { 8 * (i - 2) };
        let h = (100.0 - 10.0 * i as f32).max(60.0);
        let n = b.add_node([3640.0 + x as f32, 7248.0, h]);
        if i == 1 {
            range[0] = n;
        }
        b.add_two_way(prev, n);
        range[1] = n + 1;
        prev = n;
    }
    // A chamber of the cave 80 m under the field, south of the passage,
    // that no way reaches (stage 50: a waypoint in it leads to the
    // cave's entrance).
    let mut last = None;
    for i in 0..6 {
        let n = b.add_node([3700.0 + 8.0 * i as f32, 7300.0, 20.0]);
        if let Some(p) = last {
            b.add_two_way(p, n);
        }
        last = Some(n);
        range[1] = n + 1;
    }
    (b.finish(MapName::Overworld), range)
}

/// The page preview's made-up game for travel (`PREVIEW_TRAVEL`).
struct FolderTravel(PathBuf);

impl FolderTravel {
    /// Why the made-up game says no right now (`refuse.txt`).
    fn refusal(&self) -> Option<codex_core::travel::Refusal> {
        use codex_core::travel::{GameBlock, Refusal};
        let word = std::fs::read_to_string(self.0.join("refuse.txt")).unwrap_or_default();
        match word.trim() {
            "" => None,
            "fighting" => Some(Refusal::Fighting),
            "menu" => Some(Refusal::Menu),
            text => Some(Refusal::Game {
                why: GameBlock::Other(4282),
                text: Some(text.to_string()),
            }),
        }
    }
}

impl codex_core::travel::Traveller for FolderTravel {
    fn travel(
        &self,
        grace: u32,
    ) -> Result<codex_core::travel::Started, codex_core::travel::Refusal> {
        use std::io::Write;
        if let Some(r) = self.refusal() {
            return Err(r);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.0.join("asked.txt"))
        {
            let _ = f.write_all(format!("{grace}\n").as_bytes());
        }
        Ok(codex_core::travel::Started {
            grace,
            entity: grace,
        })
    }
}

/// The page preview's answers for single items (`PREVIEW_LOOKUP`).
struct FolderLookup(PathBuf);

impl FolderLookup {
    /// Notes a request in `asked.txt` (the page test reads it).
    fn note(&self, what: &str) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.0.join("asked.txt"))
        {
            // One write: the server's threads append side by side.
            let _ = f.write_all(format!("{what}\n").as_bytes());
        }
    }
}

impl server::ItemLookup for FolderLookup {
    fn item(&self, t: &str, id: i32) -> server::Lookup {
        self.note(&format!("item {t} {id}"));
        let t = match t {
            "goods" => "1",
            "weapon" => "2",
            "protector" | "armour" | "armor" => "3",
            "accessory" | "talisman" => "4",
            t if t.parse::<u8>().is_ok() => t,
            _ => return server::Lookup::Bad(format!("no item type {t}")),
        };
        let file: serde_json::Value = std::fs::read(self.0.join("items.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        match file.get(format!("{t}:{id}")) {
            Some(v) => server::Lookup::Found(v.to_string().into_bytes()),
            None => server::Lookup::Unknown("no such item".into()),
        }
    }

    fn icon(&self, icon_id: u32) -> server::Lookup {
        self.note(&format!("icon {icon_id}"));
        match std::fs::read(self.0.join(format!("{icon_id}.png"))) {
            Ok(png) => server::Lookup::Found(png),
            Err(_) => server::Lookup::Unknown("no such icon".into()),
        }
    }
}
