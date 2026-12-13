//! Game-side glue: DLL entry, per-frame reading of the player, self-test.

use std::fs::OpenOptions;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use codex_core::coords::{LegacyConv, MapName, WorldMapper};
use codex_core::lan::{Lan, Platform};
use codex_core::paths::Point;
use codex_core::selftest::{Action, SelfTest};
use codex_core::server::{self, Hub};
use codex_core::store::Store;
use codex_core::tour::{self, Place, Tour};
use codex_core::tracker::{GamePos, Position, RawSample, Status, Tracker};
use codex_core::walktest::{self, WalkTest};
use eldenring::cs::{
    CSTaskGroupIndex, CSTaskImp, SoloParamRepository, WorldChrMan, WorldMapLegacyConvParam,
};
use eldenring::fd4::FD4TaskData;
use fromsoftware_shared::{FromStatic, InstanceError, SharedTaskImpExt};

pub(crate) static DLL_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Frames without `WorldChrMan` before the game counts as unsupported.
const UNSUPPORTED_AFTER_FRAMES: u32 = 600;

/// How often the server tries again while its port is taken.
const SERVE_RETRY: Duration = Duration::from_secs(5);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The DLL's folder, once known.
pub(crate) fn dll_dir() -> Option<&'static PathBuf> {
    DLL_DIR.get()
}

/// One writer at a time: under Wine an append is a seek and a write, so
/// two threads logging at once lost a line.
static LOG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(crate) fn log(msg: &str) {
    let Some(dir) = DLL_DIR.get() else { return };
    let line = format!("[{}] {msg}\n", now_ms());
    let _held = LOG_LOCK.lock();
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("wayfarers_codex.log"))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// The folder of a loaded module; 0 is the game's executable.
pub(crate) fn module_dir(hmodule: usize) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let len = unsafe {
        windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(
            hmodule as _,
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    // As the system gives it: any user or folder name, unchanged.
    use std::os::windows::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_wide(&buf[..len]))
        .parent()
        .map(|p| p.to_path_buf())
}

/// Windows itself, or Wine/Proton (whose ntdll has `wine_get_version`).
fn platform() -> Platform {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    let name: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
    // SAFETY: ntdll is loaded in every process; the name is NUL-terminated.
    let wine = unsafe {
        let ntdll = GetModuleHandleW(name.as_ptr());
        !ntdll.is_null() && GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some()
    };
    if wine {
        Platform::Wine
    } else {
        Platform::Windows
    }
}

/// Opens the web server; if the port is taken, says so and tries again
/// every few seconds for as long as the game runs.
fn serve(hub: Arc<Hub>) {
    let flag = DLL_DIR
        .get()
        .and_then(|d| std::fs::read_to_string(d.join(crate::PORT_FLAG)).ok());
    let port = crate::port_from_flag(flag.as_deref());
    if port != crate::PORT {
        log(&format!("test flag: serving on port {port}"));
    }
    let addr = format!("127.0.0.1:{port}");
    let err = match server::start(&addr, hub.clone(), crate::ASSETS) {
        Ok(a) => {
            log(&format!("serving http://{a}/"));
            return;
        }
        Err(e) => e,
    };
    let why = if err.kind() == std::io::ErrorKind::AddrInUse {
        "another program uses this port, so the map page cannot open until it is free; \
         close that program (Windows: netstat -ano | findstr :47811 shows its process id; \
         Linux: ss -ltnp | grep 47811)"
    } else {
        "the map page cannot open"
    };
    // Wine has no text for Winsock errors ("OS Error 10048
    // (FormatMessageW() returned error 317)"): plain words for this one.
    let err = if err.kind() == std::io::ErrorKind::AddrInUse {
        format!("the port is in use ({err})")
    } else {
        err.to_string()
    };
    log(&format!(
        "could not start the server on port {port}: {err}; {why}. Trying again every {} seconds.",
        SERVE_RETRY.as_secs()
    ));
    let spawned = std::thread::Builder::new()
        .name("codex-serve-retry".into())
        .spawn(move || {
            loop {
                std::thread::sleep(SERVE_RETRY);
                if let Ok(a) = server::start(&addr, hub.clone(), crate::ASSETS) {
                    log(&format!("serving http://{a}/ (the port is free now)"));
                    return;
                }
            }
        });
    if let Err(e) = spawned {
        log(&format!("could not start the server retry thread: {e}"));
    }
}

/// Reads `WorldMapLegacyConvParam` once the param repository is loaded.
fn load_mapper() -> Option<WorldMapper> {
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let convs: Vec<LegacyConv> = repo
        .rows::<WorldMapLegacyConvParam>()
        .map(|(_, r)| LegacyConv {
            src: (r.src_area_no(), r.src_grid_x_no(), r.src_grid_z_no()),
            src_pos: [r.src_pos_x(), r.src_pos_y(), r.src_pos_z()],
            dst: (r.dst_area_no(), r.dst_grid_x_no(), r.dst_grid_z_no()),
            dst_pos: [r.dst_pos_x(), r.dst_pos_y(), r.dst_pos_z()],
        })
        .collect();
    (!convs.is_empty()).then(|| WorldMapper::new(convs))
}

/// The `ObjActParam` rows the path build's gates need (stage 57), read
/// with the conversion rows.
pub static OBJACT_ROWS: OnceLock<codex_items::gates::ObjActRows> = OnceLock::new();

fn load_objact_rows() -> Option<codex_items::gates::ObjActRows> {
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let rows: codex_items::gates::ObjActRows = repo
        .rows::<eldenring::cs::ObjActParam>()
        .map(|(id, r)| {
            let item = match r.sp_qualified_id_new() {
                n if n > 0 => n as u32,
                _ => r.sp_qualified_id_old() as u32,
            };
            (
                id as i32,
                codex_items::gates::ObjActRow {
                    failed_msg: r.action_failed_msg_id(),
                    dummy: r.obj_dummy_id() as u16,
                    item_type: r.sp_qualified_type(),
                    item,
                },
            )
        })
        .collect();
    (!rows.is_empty()).then_some(rows)
}

/// A walk test case as read: label, grace, target pixel, floor height.
type WalkCase = (String, u32, [f32; 2], Option<f32>, Vec<(u32, bool)>);

/// A walk test path: map, start, and the path (points, length) or why none.
type WalkPath = (
    MapName,
    Point,
    Result<(Vec<Point>, f32, Vec<walktest::Target>), String>,
);

struct FrameState {
    hub: Arc<Hub>,
    tracker: Tracker,
    mapper: Option<WorldMapper>,
    selftest: Option<SelfTest>,
    warp: Option<crate::warp::Warp>,
    selftest_written: bool,
    /// Grace rows to visit, from the tour flag file (test runs only).
    tour_graces: Option<Vec<u32>>,
    tour: Option<Tour>,
    tour_written: bool,
    /// Walk test cases (label, grace, target pixel), from its flag file.
    walk_cases: Option<Vec<WalkCase>>,
    walk: Option<WalkTest>,
    walk_stray: bool,
    started: std::time::Instant,
    walk_written: bool,
    /// A path asked for by the walk test, found on its own thread.
    walk_path: Arc<Mutex<Option<WalkPath>>>,
    frames_without_world: u32,
    frame_count: u64,
    guide: crate::guide::Guide,
    /// Test runs only: guide checks and spikes from the flag file.
    guide_test: Option<crate::guide_test::GuideTest>,
    flags: crate::items::FlagReader,
    /// The item pickup check (test runs only).
    pickup: Option<crate::pickup::Pickup>,
    /// The gathered pickup check (test runs only, stage 45).
    gather_test: Option<crate::gather_test::GatherTest>,
    /// A boss's flags set for the page's defeated state (test runs only).
    defeat_test: Option<crate::defeat_test::DefeatTest>,
    /// The player object the character was last read for.
    character_ptr: usize,
    /// The logbook's readings of the character (stage 33).
    logbook: crate::logbook::Reader,
    logbook_panics: u32,
    /// The character dies once after the self-test (test runs only).
    death_test: Option<crate::logbook::DeathTest>,
    /// The logbook's kill watch (stage 35).
    kills: crate::kills::KillWatch,
    kills_panics: u32,
    /// The deaths and where to lead back to (stage 51).
    death: crate::death::Reader,
    death_panics: u32,
    /// Enemies near the player die (test runs only).
    kill_test: Option<crate::kill_test::KillTest>,
    /// Moves of the physics origin (test runs only).
    frame_test: Option<crate::frame_test::FrameTest>,
    /// Travel to a grace, asked for on the page (stage 55).
    travel: crate::travel::Travel,
    travel_panics: u32,
    /// The world state the paths follow (stage 57).
    world: crate::world::Watch,
    world_panics: u32,
}

impl FrameState {
    /// The walk test (test runs only): its moves, and its paths found on a
    /// thread of their own, never on the game's.
    fn walk_step(&mut self, position: &Position, chr: &mut eldenring::cs::ChrIns) {
        if self.walk.is_none()
            && position.status == Status::Tracking
            && let Some(cases) = self.walk_cases.take()
        {
            let cases: Vec<walktest::Case> = cases
                .into_iter()
                .filter_map(|(label, grace, to, h, flags)| {
                    crate::warp::grace_row(grace).map(|(block, _, pos)| walktest::Case {
                        label,
                        grace,
                        block,
                        pos,
                        to,
                        h,
                        flags,
                    })
                })
                .collect();
            log(&format!("walk test: {} cases", cases.len()));
            let w = WalkTest::new(cases);
            self.walk = Some(if self.walk_stray { w.with_stray() } else { w });
        }
        let Some(w) = self.walk.as_mut() else { return };
        if let Some((map, from, to, h)) = w.wants_path(position) {
            let hub = self.hub.clone();
            let slot = self.walk_path.clone();
            std::thread::spawn(move || {
                // The graphs may still be building (after a game update or
                // a change of the build plan): wait for them.
                let waited = std::time::Instant::now();
                while matches!(
                    hub.paths_status().state,
                    codex_core::server::MapState::Off | codex_core::server::MapState::Building
                ) && waited.elapsed() < std::time::Duration::from_secs(300)
                {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                // And for the player's world state (stage 57): read a
                // moment after the graphs, a case's flags count from then.
                let waited = std::time::Instant::now();
                while !hub.world_state().known
                    && waited.elapsed() < std::time::Duration::from_secs(20)
                {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                let found = match hub.graph(map).0 {
                    None => Err("no graph for this map".to_string()),
                    Some(g) => g
                        .find(from, true, to, h)
                        .map(|f| {
                            let t = walktest::targets(&f.points, to, |p, h| {
                                g.ground_near(p, h, walktest::GROUND_NEAR_M)
                            });
                            (f.points, f.length_m, t)
                        })
                        .map_err(|e| e.as_str().to_string()),
                };
                if let Ok(mut s) = slot.lock() {
                    *s = Some((map, from, found));
                }
            });
        }
        if let Some((map, from, found)) = self.walk_path.lock().ok().and_then(|mut s| s.take()) {
            w.give_path(map, from, found);
        }
        if w.wants_follow() {
            // The path to the route's waypoint, as the page gets it.
            let view = self.hub.path_view();
            let path = view.path.as_ref().filter(|p| p.found);
            let at = position.walking();
            w.note_follow(walktest::Follow {
                seq: path.map(|p| p.seq),
                off_m: path
                    .zip(at)
                    .filter(|(p, m)| p.map == m.name)
                    .map(|(p, m)| codex_core::navigate::distance_to_line(&p.points, [m.x, m.y])),
                searches: view.searches,
                kept_same: view.kept_same,
                now_s: self.started.elapsed().as_secs_f64(),
            });
        }
        let data = &mut chr.modules.data;
        w.note_hp(data.hp, data.max_hp);
        let action = w.step(position);
        if w.refill() {
            data.hp = data.max_hp;
        }
        match action {
            tour::Action::Warp(grace) => {
                // The case's world (stage 57): its flags before the warp,
                // so the paths follow them by the time it lands.
                let flags = w.case_flags();
                if !flags.is_empty()
                    && let Ok(man) = unsafe { eldenring::cs::CSEventFlagMan::instance_mut() }
                {
                    for &(id, on) in flags {
                        man.virtual_memory_flag.set_flag(id, on);
                    }
                    log(&format!("walk test: flags {flags:?} set before the warp"));
                }
                crate::warp::request(grace, 0);
            }
            tour::Action::MoveBy(d) => {
                let physics = &mut chr.modules.physics;
                physics.position.0 += d[0];
                physics.position.1 += d[1];
                physics.position.2 += d[2];
                physics.chr_proxy_pos_update_requested = true;
            }
            tour::Action::Nothing => {}
        }
        let finished = w.is_done() && !self.walk_written;
        if self.frame_count.is_multiple_of(30) || finished {
            let json = serde_json::to_string_pretty(w.report()).unwrap_or_default();
            self.hub.set_report("walk", json.clone());
            if finished {
                self.walk_written = true;
                if let Some(dir) = DLL_DIR.get() {
                    let _ = std::fs::write(dir.join("wayfarers_codex_walk.json"), json);
                }
                log(&format!(
                    "walk test finished: {} points checked, {} failed",
                    w.report().checked,
                    w.report().failed
                ));
            }
        }
    }

    fn frame(&mut self) {
        self.frame_count += 1;
        if self.mapper.is_none() {
            self.mapper = load_mapper();
            if let Some(m) = &self.mapper {
                log(&format!("loaded {} legacy map conversions", m.conv_count()));
                // Before the conversions: the path build starts on them.
                if let Some(rows) = load_objact_rows() {
                    log(&format!(
                        "loaded {} ObjAct rows for the paths' gates",
                        rows.len()
                    ));
                    let _ = OBJACT_ROWS.set(rows);
                }
                // For the walking-path graphs (built in the map thread).
                self.hub.set_conversions(m.rows().to_vec());
            }
        }
        if crate::items::PARAMS.get().is_none() && self.frame_count.is_multiple_of(30) {
            let started = std::time::Instant::now();
            if let Some(p) = crate::params::snapshot() {
                log(&format!(
                    "params for the item list: {} item lots, {} one-time drops, {} goods, {} shop rows, \
                     {} assets to pick from, {} enemy lot rows ({} enemies) ({} µs)",
                    p.lots.len(),
                    p.npc_map_lots.len(),
                    p.goods.len(),
                    p.shops.len(),
                    p.asset_pickups.len(),
                    p.enemy_lots.len(),
                    p.npc_enemy_lots.len(),
                    started.elapsed().as_micros()
                ));
                // The places' rows first: the item build starts the
                // places' build as soon as it has its own params.
                if let Some(rows) = crate::places::snapshot() {
                    log(&format!(
                        "params for the places: {} graces, {} map points",
                        rows.graces.len(),
                        rows.points.len()
                    ));
                    let _ = crate::places::PARAMS.set(rows);
                }
                // And the details' rows (the numbers of the popups).
                let started = std::time::Instant::now();
                if let Some(rows) = crate::details::snapshot() {
                    log(&format!(
                        "params for the details: {} weapons, {} armour pieces, {} enemies, {} scaling effects ({} µs)",
                        rows.weapons.len(),
                        rows.armour.len(),
                        rows.npcs.len(),
                        rows.scales.len(),
                        started.elapsed().as_micros()
                    ));
                    let _ = crate::details::PARAMS.set(rows);
                }
                // The game's texts, before the params start the build.
                let texts = if self.hub.items_settings().follows_mods() {
                    let started = std::time::Instant::now();
                    match crate::texts::snapshot() {
                        Ok(t) => {
                            log(&format!(
                                "texts from the game's memory: {} text files, {} KB ({} µs)",
                                t.fmgs.len(),
                                t.fmgs.values().map(Vec::len).sum::<usize>() / 1024,
                                started.elapsed().as_micros()
                            ));
                            Some(t)
                        }
                        Err(e) => {
                            log(&format!(
                                "texts: not read from the game's memory ({e}); the game's text files are used"
                            ));
                            None
                        }
                    }
                } else {
                    None
                };
                let _ = crate::texts::TEXTS.set(texts);
                let _ = crate::items::PARAMS.set(p);
            }
        }
        let empty = WorldMapper::default();
        let mapper = self.mapper.as_ref().unwrap_or(&empty);

        let world = match unsafe { WorldChrMan::instance_mut() } {
            Ok(world) => world,
            // Exists but not created yet: title screen or early boot.
            Err(InstanceError::Null(_)) => {
                self.frames_without_world = 0;
                if let Some(t) = self.frame_test.as_mut() {
                    t.no_player(now_ms(), self.frame_count);
                }
                self.travel.no_player(&self.hub, self.frame_count);
                let p = self.tracker.no_player(now_ms());
                self.hub.publish(p);
                return;
            }
            // Not locatable in this executable: most likely a game patch
            // changed it.
            Err(InstanceError::NotFound(e)) => {
                self.frames_without_world += 1;
                if self.frames_without_world == UNSUPPORTED_AFTER_FRAMES {
                    log(&format!(
                        "WorldChrMan not found ({e}): unsupported game version?"
                    ));
                }
                if self.frames_without_world >= UNSUPPORTED_AFTER_FRAMES {
                    self.hub
                        .publish(Position::with_status(Status::Unsupported, now_ms()));
                }
                return;
            }
        };
        self.frames_without_world = 0;

        if world.main_player.is_some() {
            self.flags.step(&self.hub, self.frame_count);
        }

        // The logbook's kill watch: the characters around the player, a
        // few times a second; never again after a few panics.
        if self.kills_panics < 3 && self.hub.kills_watching() && world.main_player.is_some() {
            let (kw, frame) = (&mut self.kills, self.frame_count);
            let w: &WorldChrMan = world;
            match catch_unwind(AssertUnwindSafe(|| kw.frame(w, frame, now_ms()))) {
                Ok(true) => self.logbook.set_kills(self.kills.kills, &self.kills.recent),
                Ok(false) => {}
                Err(_) => {
                    self.kills_panics += 1;
                    log("kills: the watch crashed (caught)");
                }
            }
        }
        if let Some(t) = self.kill_test.as_mut()
            && world.main_player.is_some()
        {
            let ready = self.selftest.as_ref().is_none_or(|t| t.is_done());
            t.frame(&self.hub, world, &self.kills, ready, self.frame_count);
        }

        // Two unnamed block IDs right after `sinner_hunter` (offsets 0x1e518 and
        // 0x1e51c in fromsoftware-rs). Shown in the debug output to find out
        // whether one of them is the physics frame block.
        let debug_blocks = unsafe {
            let base = (&world.sinner_hunter as *const _ as *const u8).add(8) as *const i32;
            [base.read_unaligned(), base.add(1).read_unaligned()]
        };

        let Some(player) = world.main_player.as_mut() else {
            if let Some(t) = self.frame_test.as_mut() {
                t.no_player(now_ms(), self.frame_count);
            }
            self.travel.no_player(&self.hub, self.frame_count);
            let p = self.tracker.no_player(now_ms());
            self.hub.publish(p);
            return;
        };
        let player_ptr = &**player as *const _ as usize;
        // The character, for the explored map and the logbook: after
        // every load (a new player object) and every few seconds while
        // either records, before this frame's position is published.
        let recording = self.hub.explored_recording() || self.hub.logbook_reading();
        if player_ptr != self.character_ptr || (recording && self.frame_count.is_multiple_of(120)) {
            self.character_ptr = player_ptr;
            let ins: &eldenring::cs::PlayerIns = player;
            if let Some(c) = crate::character::read(ins) {
                self.hub.set_character(c);
            }
        }
        // The logbook's readings of the character (level, deaths, on
        // Torrent): never again after a few panics.
        if self.logbook_panics < 3 {
            let ins: &eldenring::cs::PlayerIns = player;
            let (hub, reader, frame) = (&self.hub, &mut self.logbook, self.frame_count);
            if catch_unwind(AssertUnwindSafe(|| {
                reader.frame(hub, ins, player_ptr, frame)
            }))
            .is_err()
            {
                self.logbook_panics += 1;
                log("logbook: reading the character crashed (caught)");
            }
        }
        // The flags and keys the paths' gates read (stage 57): never
        // again after a few panics.
        if self.world_panics < 3 {
            let ins: &eldenring::cs::PlayerIns = player;
            let (hub, watch, frame) = (&self.hub, &mut self.world, self.frame_count);
            if catch_unwind(AssertUnwindSafe(|| watch.frame(hub, ins, frame))).is_err() {
                self.world_panics += 1;
                log("world state: reading the flags crashed (caught)");
            }
        }
        // The game's own position of the player: a block and the metres
        // within it, whatever the physics origin is.
        let game = GamePos {
            block: player.current_block_id.into(),
            local: [
                player.block_position.x,
                player.block_position.y,
                player.block_position.z,
            ],
        };
        let chr = &mut player.chr_ins;
        let havok = chr.modules.physics.position;
        let chunk = chr.chunk_position;
        let sample = RawSample {
            unix_ms: now_ms(),
            player_ptr,
            block: chr.block_id.into(),
            previous_block: chr.block_origin.into(),
            havok: [havok.0, havok.1, havok.2],
            chunk: [chunk.0, chunk.1, chunk.2],
            debug_blocks,
            game: game.local.iter().all(|v| v.is_finite()).then_some(game),
        };
        let position = self.tracker.update(&sample, mapper);
        for note in self.tracker.take_notes() {
            log(&note);
        }

        if self.tour.is_none()
            && position.status == Status::Tracking
            && let Some(graces) = self.tour_graces.take()
        {
            let places: Vec<Place> = graces
                .iter()
                .filter_map(|&grace| {
                    crate::warp::grace_row(grace).map(|(block, _, pos)| Place { grace, block, pos })
                })
                .collect();
            log(&format!(
                "tour: {} of {} graces found",
                places.len(),
                graces.len()
            ));
            self.tour = Some(Tour::new(places));
        }
        if let Some(t) = self.tour.as_mut() {
            // A warp that does not land: what the game holds, every 10 s.
            if t.report().phase == "warp" && self.frame_count.is_multiple_of(600) {
                crate::warp::log_state();
            }
            match t.step(&position, mapper) {
                tour::Action::Warp(grace) => {
                    crate::warp::request(grace, 0);
                }
                tour::Action::MoveBy(d) => {
                    let physics = &mut chr.modules.physics;
                    physics.position.0 += d[0];
                    physics.position.1 += d[1];
                    physics.position.2 += d[2];
                    physics.chr_proxy_pos_update_requested = true;
                }
                tour::Action::Nothing => {}
            }
            let finished = t.is_done() && !self.tour_written;
            if self.frame_count.is_multiple_of(30) || finished {
                let json = serde_json::to_string_pretty(t.report()).unwrap_or_default();
                self.hub.set_report("tour", json.clone());
                if finished {
                    self.tour_written = true;
                    if let Some(dir) = DLL_DIR.get() {
                        let _ = std::fs::write(dir.join("wayfarers_codex_tour.json"), json);
                    }
                    log(&format!("tour finished: passed={}", t.report().passed));
                }
            }
        }

        self.walk_step(&position, chr);

        let warp_done = self.warp.as_mut().is_none_or(|w| w.step(&position));
        if let Some(test) = self.selftest.as_mut().filter(|_| warp_done) {
            if let Action::MoveBy(d) = test.step(&position) {
                let physics = &mut chr.modules.physics;
                physics.position.0 += d[0];
                physics.position.1 += d[1];
                physics.position.2 += d[2];
                physics.chr_proxy_pos_update_requested = true;
            }
            if self.frame_count.is_multiple_of(30) || (test.is_done() && !self.selftest_written) {
                let json = serde_json::to_string_pretty(test.report()).unwrap_or_default();
                self.hub.set_selftest(json.clone());
                if test.is_done() && !self.selftest_written {
                    self.selftest_written = true;
                    if let Some(dir) = DLL_DIR.get() {
                        let _ = std::fs::write(dir.join("wayfarers_codex_selftest.json"), json);
                    }
                    log(&format!(
                        "self-test finished: passed={}",
                        test.report().passed
                    ));
                }
            }
        }
        if let Some(p) = self.pickup.as_mut() {
            let ready = self.selftest.as_ref().is_none_or(|t| t.is_done()) && warp_done;
            if let Some(d) = p.step(&position, ready, self.frame_count) {
                let physics = &mut chr.modules.physics;
                physics.position.0 += d[0];
                physics.position.1 += d[1];
                physics.position.2 += d[2];
                physics.chr_proxy_pos_update_requested = true;
            }
            if self.frame_count.is_multiple_of(30) || p.is_done() {
                let json = serde_json::to_string_pretty(p.report()).unwrap_or_default();
                self.hub.set_report("pickup", json.clone());
                if p.is_done() && !p.written {
                    p.written = true;
                    if let Some(dir) = DLL_DIR.get() {
                        let _ = std::fs::write(dir.join("wayfarers_codex_pickup.json"), json);
                    }
                }
            }
        }
        if let Some(t) = self.gather_test.as_mut() {
            let ready = self.selftest.as_ref().is_none_or(|t| t.is_done())
                && self.pickup.as_ref().is_none_or(|p| p.is_done())
                && warp_done;
            if let Some(d) = t.step(&position, ready) {
                let physics = &mut chr.modules.physics;
                physics.position.0 += d[0];
                physics.position.1 += d[1];
                physics.position.2 += d[2];
                physics.chr_proxy_pos_update_requested = true;
            }
            if self.frame_count.is_multiple_of(30) || t.is_done() {
                let json = serde_json::to_string_pretty(t.report()).unwrap_or_default();
                self.hub.set_report("gathertest", json.clone());
                if t.is_done() && !t.written {
                    t.written = true;
                    if let Some(dir) = DLL_DIR.get() {
                        let _ = std::fs::write(dir.join("wayfarers_codex_gather.json"), json);
                    }
                }
            }
        }
        if let Some(t) = self.defeat_test.as_mut() {
            let ready = self.selftest.as_ref().is_none_or(|t| t.is_done())
                && self.pickup.as_ref().is_none_or(|p| p.is_done())
                && warp_done;
            t.step(ready, DLL_DIR.get().map(|d| d.as_path()));
        }
        // Deaths, for the waypoint back (stage 51): never again after a
        // few panics.
        if self.death_panics < 3
            && let Some(mapper) = self.mapper.as_ref()
        {
            let ins: &eldenring::cs::PlayerIns = player;
            let (hub, reader) = (&self.hub, &mut self.death);
            if catch_unwind(AssertUnwindSafe(|| {
                reader.frame(hub, mapper, ins, player_ptr, &position)
            }))
            .is_err()
            {
                self.death_panics += 1;
                log("death: reading the game crashed (caught)");
            }
        }
        if let Some(t) = self.death_test.as_mut() {
            let ready = self.selftest.as_ref().is_none_or(|t| t.is_done()) && warp_done;
            t.frame(player, &position, ready);
        }
        if self.guide_test.is_some() {
            // Test runs only: enemies near the test spot must not end the
            // run (in memory only; the save does not keep it).
            player.chr_ins.debug_flags.set_disabled_hit(true);
        }
        if let Some(t) = self.frame_test.as_mut() {
            t.frame(
                &self.hub,
                &mut self.tracker,
                &sample,
                &position,
                player,
                self.frame_count,
                warp_done,
            );
        }
        // The in-game guide, and its test-run checks.
        let dead = player.chr_ins.modules.data.hp <= 0;
        let ins: &eldenring::cs::PlayerIns = player;
        self.guide.frame(
            &self.hub,
            self.mapper.as_ref(),
            &position,
            ins,
            // The physics position of the frame's origin: the game's chunk
            // offset, less the tracker's own offset when the frame was
            // anchored on the game's position.
            [
                sample.havok[0] - position.local[0],
                sample.havok[1] - position.local[1],
                sample.havok[2] - position.local[2],
            ],
            self.frame_count,
            dead,
        );
        let guide_move = self.guide_test.as_mut().and_then(|t| {
            t.frame(
                &self.hub,
                &position,
                ins,
                sample.havok,
                &mut self.guide,
                self.frame_count,
            )
        });
        if let Some(m) = guide_move {
            let physics = &mut player.chr_ins.modules.physics;
            physics.position.0 += m.by[0];
            physics.position.1 += m.by[1];
            physics.position.2 += m.by[2];
            physics.chr_proxy_pos_update_requested = true;
            if let Some(yaw) = m.face {
                // Test walks: the character faces along the way and the
                // camera goes behind it.
                // (The character's forward is the other way round from
                // the map's north at no turn.)
                let (s, c) = ((yaw + std::f32::consts::PI) / 2.0).sin_cos();
                physics.orientation = eldenring::rotation::Quaternion(0.0, s, 0.0, c);
                physics.interpolated_orientation = eldenring::rotation::Quaternion(0.0, s, 0.0, c);
                if let Some(mut cam) = world.chr_cam {
                    // SAFETY: the game's own camera, on its frame thread.
                    unsafe { cam.as_mut() }.request_camera_reset = true;
                }
            }
        }
        // Travel to a grace asked for on the page: the checks and the
        // call, in the game's frame; never again after a few panics.
        if self.travel_panics < 3 {
            let ins: &eldenring::cs::PlayerIns = player;
            let (hub, travel, frame) = (&self.hub, &mut self.travel, self.frame_count);
            let normal_play = crate::guide::hud_state() == Some(crate::guide::HUD_DEFAULT);
            if catch_unwind(AssertUnwindSafe(|| {
                travel.frame(hub, &position, ins, normal_play, frame)
            }))
            .is_err()
            {
                self.travel_panics += 1;
                log("travel: the frame's step crashed (caught)");
            }
        }
        self.hub.publish(position);
    }
}

/// The mods the player added to our me3 profiles next to the DLL: an
/// unpacked zip replaces the profiles, so a copy is kept in the data folder
/// and put back when one comes back without them (`codex_core::profile`).
/// Returns `/api/profiles`: what was put back, for the page's notice.
fn keep_profiles(dir: &Path) -> String {
    use codex_core::profile;
    let (report, lines) = profile::on_start(dir, &dir.join(crate::map::DATA_DIR), profile::VERSION);
    for line in &lines {
        log(line);
    }
    report
}

fn start(hmodule: usize) {
    if let Some(dir) = module_dir(hmodule) {
        let _ = DLL_DIR.set(dir);
    }
    log(&format!(
        "Wayfarer’s Codex {} loaded",
        env!("CARGO_PKG_VERSION")
    ));
    let hub = Hub::new();
    hub.set_log(log);
    let platform = platform();
    hub.set_platform(platform);
    log(&format!(
        "running on {} from {}",
        match platform {
            Platform::Wine => "Wine/Proton",
            _ => "Windows",
        },
        DLL_DIR
            .get()
            .map_or("an unknown folder".into(), |d| d.display().to_string())
    ));
    hub.publish(Position::with_status(Status::Starting, now_ms()));
    // The game's version, before anything touches the game: fromsoftware-rs
    // uses fixed addresses per version, which a new patch moves.
    let version = crate::version::check(DLL_DIR.get().map(PathBuf::as_path));
    hub.set_game(&version);
    log(&format!(
        "game version {}{}: {}",
        version.found,
        if version.simulated {
            " (simulated by the test flag)"
        } else {
            ""
        },
        if version.supported {
            "supported".to_string()
        } else {
            format!(
                "not supported ({}); supported: {}",
                version.reason.as_deref().unwrap_or("unknown reason"),
                version.supported_versions.join(", ")
            )
        }
    ));
    // LAN access setting and paired devices, before the server opens its
    // socket: loopback only unless the player switched LAN access on.
    if let Some(dir) = DLL_DIR.get() {
        let lan = Lan::open(&dir.join(crate::map::DATA_DIR));
        log(&format!(
            "lan: access {}, {} paired devices",
            if lan.enabled() { "on" } else { "off" },
            lan.device_count()
        ));
        hub.attach_lan(lan);
        // Before the page can ask (/api/profiles).
        hub.set_report("profiles", keep_profiles(dir));
    }
    serve(hub.clone());
    if let Some(dir) = DLL_DIR.get() {
        // The path graphs need a live game (its conversion rows), so only
        // on a supported version, as the item list.
        crate::map::start(
            hub.clone(),
            dir,
            version.supported.then(|| version.found.clone()),
        );
        // Routes, markers and progress, kept in the data folder.
        let data_dir = dir.join(crate::map::DATA_DIR);
        let store = Store::open(&data_dir);
        let view = store.view();
        log(&format!(
            "data: {} routes, {} markers, active {:?}",
            view.routes.len(),
            view.markers.len(),
            view.active
        ));
        for problem in &view.problems {
            log(&format!("data problem: {problem}"));
        }
        if let Some(e) = store.folder_error() {
            log(&format!(
                "the data folder {} cannot be written ({e}): routes, markers and settings \
                 cannot be saved and the map cannot be built; the page says so",
                data_dir.display()
            ));
        }
        hub.attach_store(store);
        hub.attach_guide(&data_dir);
        hub.attach_explored(&data_dir);
        hub.attach_travel(&data_dir);
        hub.attach_logbook(&data_dir);
        if let Err(e) = server::start_progress(hub.clone()) {
            log(&format!("could not start the route progress thread: {e}"));
        }
        if let Err(e) = server::start_paths(hub.clone()) {
            log(&format!("could not start the path thread: {e}"));
        }
    }
    if version.supported {
        // The grace light needs three of the game's effect functions; the
        // page offers it only when they were found.
        let found = crate::fx::resolve();
        match &found {
            Ok(()) => log("guide: the game's effect functions were found (grace light offered)"),
            Err(e) => log(&format!("guide: no grace light ({e})")),
        }
        hub.set_grace_light(found.map_err(|e| {
            format!("the game's effect functions were not found in this game version ({e})")
        }));
    }
    if !version.supported {
        hub.set_grace_light(Err("this game version is not supported".into()));
        hub.set_travel(Err("this game version is not supported".into()), None);
        // Passive: the server, the map and the routes keep working, but
        // nothing reads or hooks the game, so the game runs as without us.
        hub.publish(Position::with_status(Status::Unsupported, now_ms()));
        log("unsupported game version: staying passive (no frame task, no reads of the game)");
        return;
    }
    let selftest_enabled = DLL_DIR
        .get()
        .is_some_and(|d| d.join("wayfarers_codex_selftest.enable").exists());
    if selftest_enabled {
        log("self-test enabled by flag file");
    }
    if let Some(dir) = DLL_DIR
        .get()
        .filter(|d| d.join("wayfarers_codex_autoload.enable").exists())
    {
        crate::autoload::start(hub.clone(), dir.join("wayfarers_codex_autoload.hold"));
    }

    let task = match CSTaskImp::wait_for_instance(Duration::from_secs(300)) {
        Ok(task) => task,
        Err(e) => {
            log(&format!("game task system not found: {e:?}"));
            hub.publish(Position::with_status(Status::Unsupported, now_ms()));
            return;
        }
    };
    // The game's travel function, for the page's "Travel here".
    let travel = crate::travel::Travel::start(&hub);
    let mut state = FrameState {
        travel,
        travel_panics: 0,
        hub,
        tracker: Tracker::new(),
        mapper: None,
        selftest: selftest_enabled.then(SelfTest::new),
        selftest_written: false,
        warp: DLL_DIR
            .get()
            .and_then(|d| crate::warp::Warp::from_flag_file(d)),
        tour_graces: DLL_DIR.get().and_then(|d| {
            let text = std::fs::read_to_string(d.join("wayfarers_codex_tour.txt")).ok()?;
            let graces: Vec<u32> = text
                .split_whitespace()
                .filter_map(|w| w.parse().ok())
                .collect();
            log(&format!("tour enabled: {} graces", graces.len()));
            Some(graces)
        }),
        tour: None,
        tour_written: false,
        walk_cases: DLL_DIR.get().and_then(|d| {
            let text = std::fs::read_to_string(d.join("wayfarers_codex_walk.txt")).ok()?;
            // One case a line: label grace x y (the target pixel) and,
            // if the path is to end on the floor at that height, h; then
            // `flags=+id,-id` (stage 57: set or cleared before the warp)
            // and other `key=value` words the script reads.
            let cases: Vec<WalkCase> = text
                .lines()
                .filter_map(|l| {
                    let all: Vec<&str> = l.split_whitespace().collect();
                    let w: Vec<&str> = all.iter().copied().filter(|t| !t.contains('=')).collect();
                    let flags = all
                        .iter()
                        .filter_map(|t| t.strip_prefix("flags="))
                        .flat_map(|f| f.split(','))
                        .filter_map(|f| {
                            let on = !f.starts_with('-');
                            f.trim_start_matches(['+', '-'])
                                .parse()
                                .ok()
                                .map(|id| (id, on))
                        })
                        .collect();
                    Some((
                        w.first()?.to_string(),
                        w.get(1)?.parse().ok()?,
                        [w.get(2)?.parse().ok()?, w.get(3)?.parse().ok()?],
                        w.get(4).and_then(|h| h.parse().ok()),
                        flags,
                    ))
                })
                .collect();
            log(&format!("walk test enabled: {} cases", cases.len()));
            Some(cases)
        }),
        // A line `stray`: the stray measurement before the first case.
        walk_stray: DLL_DIR.get().is_some_and(|d| {
            std::fs::read_to_string(d.join("wayfarers_codex_walk.txt"))
                .is_ok_and(|t| t.lines().any(|l| l.trim() == "stray"))
        }),
        started: std::time::Instant::now(),
        walk: None,
        walk_written: false,
        walk_path: Arc::new(Mutex::new(None)),
        frames_without_world: 0,
        frame_count: 0,
        guide: Default::default(),
        guide_test: DLL_DIR
            .get()
            .and_then(|d| crate::guide_test::GuideTest::from_flag_file(d)),
        flags: Default::default(),
        pickup: DLL_DIR
            .get()
            .and_then(|d| crate::pickup::Pickup::from_flag_file(d)),
        gather_test: DLL_DIR
            .get()
            .and_then(|d| crate::gather_test::GatherTest::from_flag_file(d)),
        defeat_test: DLL_DIR
            .get()
            .and_then(|d| crate::defeat_test::DefeatTest::from_flag_file(d)),
        character_ptr: 0,
        logbook: Default::default(),
        logbook_panics: 0,
        death_test: DLL_DIR
            .get()
            .and_then(|d| crate::logbook::DeathTest::from_flag_file(d)),
        kills: Default::default(),
        kills_panics: 0,
        world: Default::default(),
        world_panics: 0,
        death: Default::default(),
        death_panics: 0,
        kill_test: DLL_DIR
            .get()
            .and_then(|d| crate::kill_test::KillTest::from_flag_file(d)),
        frame_test: DLL_DIR
            .get()
            .and_then(|d| crate::frame_test::FrameTest::from_flag_file(d)),
    };
    let mut panics = 0u32;
    let handle = task.run_recurring(
        move |_: &FD4TaskData| {
            if catch_unwind(AssertUnwindSafe(|| state.frame())).is_err() {
                panics += 1;
                if panics <= 5 {
                    log("panic in frame task (caught)");
                }
            }
        },
        CSTaskGroupIndex::ChrIns_PostPhysics,
    );
    // Keep the task registered for the life of the game.
    std::mem::forget(handle);
    log("frame task registered");
}

#[unsafe(no_mangle)]
/// # Safety
///
/// Called by the Windows loader. Do not call this yourself.
pub unsafe extern "system" fn DllMain(hmodule: usize, reason: u32, _reserved: usize) -> i32 {
    if reason == 1 {
        std::thread::spawn(move || {
            let _ = catch_unwind(|| start(hmodule));
        });
    }
    1
}
