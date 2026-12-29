//! Builds the world maps from the player's game files on first start, in a
//! background thread at the lowest priority, and hands them to the server:
//! the overworld first, then the underground and Shadow of the Erdtree (if
//! installed), then the item list (`crate::items`, `items.json`), which
//! also needs the game's params and so a supported game version, then the
//! walking-path graphs (`codex_map::pathgraph`), once the game's map
//! conversion rows are read (supported game versions only: without a live
//! position there is no path to show).
//!
//! The maps live in `wayfarers_codex/map/`, `map-underground/` and
//! `map-dlc/` next to the DLL; they are rebuilt only when the game's
//! archives change (a game update). Any failure is reported on the page,
//! per map; the game keeps running. The build reads the game's files only,
//! never its memory, so it also runs on an unsupported game version.
//!
//! Test runs can point the build at another folder of game files (a broken
//! archive) with the flag file `wayfarers_codex_map_source.txt` next to the
//! DLL, holding a folder relative to the DLL's; Oodle still comes from the
//! game. Never in a player install.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use codex_core::coords::{MapName, WorldMapper};
use codex_core::navigate::PathsStatus;
use codex_core::server::{DungeonsStatus, Hub, ItemsState, ItemsStatus, MapState, MapStatus};
use codex_map::pathgraph::{PATHS_DIR, PathEvent};
use codex_map::{Event, Manifest};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
};

use crate::game::{log, module_dir};

/// The data folder next to the DLL.
pub const DATA_DIR: &str = "wayfarers_codex";

#[cfg(feature = "game-tests")]
/// The flag file that redirects the archive reading (test runs only).
pub const MAP_SOURCE_FLAG: &str = "wayfarers_codex_map_source.txt";

/// `game_version`: the version found, `None` when it is not supported
/// (then there is no item list, its params are read from the game, and no
/// walking paths).
pub fn start(hub: Arc<Hub>, dll_dir: &Path, game_version: Option<String>) {
    let data_dir = dll_dir.join(DATA_DIR);
    let dll_dir = dll_dir.to_path_buf();
    #[cfg(not(feature = "game-tests"))]
    let source = None::<std::path::PathBuf>;
    #[cfg(feature = "game-tests")]
    let source = std::fs::read_to_string(dll_dir.join(MAP_SOURCE_FLAG))
        .ok()
        .map(|s| dll_dir.join(s.trim()));
    #[cfg(feature = "game-tests")]
    if let Some(s) = &source {
        log(&format!(
            "map: reading game files from {} (test flag)",
            s.display()
        ));
    }
    for name in MapName::ALL {
        hub.set_map(name, MapStatus::new(MapState::Building), None);
    }
    hub.set_items(
        ItemsStatus::new(if game_version.is_some() {
            ItemsState::Waiting
        } else {
            ItemsState::Unsupported
        }),
        None,
    );
    if game_version.is_some() {
        hub.set_paths(
            PathsStatus {
                state: MapState::Building,
                ..Default::default()
            },
            None,
        );
    }
    let spawned = std::thread::Builder::new()
        .name("codex-map".into())
        .spawn(move || {
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
            let result = catch_unwind(AssertUnwindSafe(|| {
                build(
                    &hub,
                    &data_dir,
                    &dll_dir,
                    source.as_deref(),
                    game_version.as_deref(),
                )
            }));
            if let Err(e) =
                result.unwrap_or_else(|_| Err("the map builder crashed (caught)".into()))
            {
                // Every map not finished yet fails with the reason.
                log(&format!("map failed: {e}"));
                for name in MapName::ALL {
                    if matches!(hub.map(name).state, MapState::Building | MapState::Off) {
                        let mut status = MapStatus::new(MapState::Failed);
                        status.error = Some(e.clone());
                        hub.set_map(name, status, None);
                    }
                }
                if hub.paths_status().state == MapState::Building {
                    hub.set_paths(
                        PathsStatus {
                            state: MapState::Failed,
                            error: Some(e.clone()),
                            ..Default::default()
                        },
                        None,
                    );
                }
                if matches!(
                    hub.items().state,
                    ItemsState::Off | ItemsState::Waiting | ItemsState::Building
                ) {
                    let mut status = ItemsStatus::new(ItemsState::Failed);
                    status.error = Some(e.clone());
                    hub.set_items(status, None);
                }
            }
        });
    if let Err(e) = spawned {
        log(&format!("could not start the map thread: {e}"));
    }
}

fn ready(m: &Manifest) -> MapStatus {
    MapStatus {
        build: Some(m.build.clone()),
        image_px: m.image_px,
        tile_px: m.tile_px,
        min_zoom: m.min_zoom,
        done: m.game_tiles,
        total: m.game_tiles,
        ..MapStatus::new(MapState::Ready)
    }
}

fn build(
    hub: &Hub,
    data_dir: &Path,
    dll_dir: &Path,
    source: Option<&Path>,
    game_version: Option<&str>,
) -> Result<(), String> {
    // The game's own folder: where eldenring.exe and its archives are.
    let game_dir = module_dir(0).ok_or("game folder not found")?;
    let oodle = codex_map::oodle::Oodle::load(&game_dir)?;
    let files = source.unwrap_or(&game_dir);
    let mut last = Instant::now();
    let mut started = Instant::now();
    // The map the events are about, and whether its build was announced.
    let mut current: Option<(&str, bool)> = None;
    codex_map::ensure_maps(files, data_dir, &oodle, &mut |layer, event| {
        let Some(name) = MapName::parse(layer.name) else {
            return;
        };
        if current.is_none_or(|(n, _)| n != layer.name) {
            current = Some((layer.name, false));
            started = Instant::now();
        }
        match event {
            Event::Building(done, total) => {
                if let Some((_, announced @ false)) = &mut current {
                    log(&format!(
                        "building the {} map from the game files ({total} tiles)",
                        layer.name
                    ));
                    *announced = true;
                }
                if done == total || last.elapsed() > Duration::from_millis(250) {
                    last = Instant::now();
                    let mut status = MapStatus::new(MapState::Building);
                    (status.done, status.total) = (done, total);
                    hub.set_map(name, status, None);
                }
            }
            Event::Ready(m) => {
                log(&format!(
                    "{} map ready: build {}, {} tiles from {} game tiles ({:.1}s; built in {:.1}s)",
                    layer.name,
                    m.build,
                    m.tiles,
                    m.game_tiles,
                    started.elapsed().as_secs_f32(),
                    m.build_seconds
                ));
                hub.set_map(name, ready(&m), Some(data_dir.join(layer.folder)));
            }
            Event::Failed(e) => {
                log(&format!("{} map failed: {e}", layer.name));
                let mut status = MapStatus::new(MapState::Failed);
                status.error = Some(e);
                hub.set_map(name, status, None);
            }
            Event::NotInstalled => {
                log(&format!(
                    "{} map: Shadow of the Erdtree is not installed, no map",
                    layer.name
                ));
                hub.set_map(name, MapStatus::new(MapState::Absent), None);
            }
        }
    });
    let mut archives = Vec::new();
    if let Some(version) = game_version {
        crate::items::build(hub, files, data_dir, dll_dir, &oodle, version);
        // The graces' names for the guide's fast travel suggestion.
        archives = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::guide::read_names(hub, files, dll_dir, &oodle)
        }))
        .unwrap_or_else(|_| {
            log("guide: panic while reading the place names; graces are shown by number");
            Vec::new()
        });
    }
    if game_version.is_some() {
        build_paths(hub, data_dir, files, &oodle);
        // The dungeons' floor plans, after the paths (the conversion rows
        // are there then); a failure is theirs alone.
        if catch_unwind(AssertUnwindSafe(|| {
            build_plans(hub, data_dir, files, &oodle)
        }))
        .is_err()
        {
            log("dungeon plans: panic while building (caught)");
            hub.set_dungeons(
                DungeonsStatus {
                    state: MapState::Failed,
                    error: Some("the dungeon plans' builder crashed (caught)".into()),
                    ..Default::default()
                },
                None,
            );
        }
    }
    if game_version.is_some() && hub.paths_status().state == MapState::Ready {
        // Reuse this low-priority background thread after map builds.
        // The guide remains usable even if optional scenery fails.
        if catch_unwind(AssertUnwindSafe(|| {
            mist(hub, data_dir, files, &oodle, archives)
        }))
        .is_err()
        {
            log("mist: optional display worker stopped (caught)");
        }
    }
    Ok(())
}

fn mist(
    hub: &Hub,
    data_dir: &Path,
    files: &Path,
    oodle: &dyn codex_map::Decompress,
    archives: crate::items::Archives,
) {
    use codex_map::mist::{Cache, Reader};
    let Some(rows) = hub.conversions() else {
        return;
    };
    let mapper = WorldMapper::new(rows);
    let mods = crate::mods::files();
    let paths = data_dir.join(PATHS_DIR);
    let mut archives = Some(archives);
    let mut reader = None;
    let mut cache = Cache::default();
    hub.draw_walks(|graph, plan, old, active| {
        if let Some(archives) = archives.take() {
            let started = Instant::now();
            let reused = archives.len();
            let catalog = match codex_map::collision::Catalog::open_reusing(files, oodle, archives)
            {
                Ok(catalog) => catalog,
                Err(e) => {
                    log(&format!(
                        "mist: cannot open catalog, keeping original paths: {e}"
                    ));
                    return Vec::new();
                }
            };
            log(&format!(
                "mist: catalog ready in {:.1} ms, {reused} archives reused",
                started.elapsed().as_secs_f32() * 1000.
            ));
            reader = Some(Reader {
                catalog,
                mods: &mods,
                mapper: &mapper,
                paths: &paths,
            });
        }
        let Some(reader) = reader.as_mut() else {
            return Vec::new();
        };
        let pieces = cache.route(reader, graph, plan, old, active);
        log(&format!("mist: {} bytes cached", cache.resident_bytes()));
        pieces
    })
}

/// The small dungeons' floor plans (`codex_map::floorplan`, stage 42):
/// read from their navmeshes, their entrances from the item list's
/// dungeons, doors and lifts from the map layouts (only when built).
fn build_plans(hub: &Hub, data_dir: &Path, files: &Path, oodle: &dyn codex_map::Decompress) {
    use codex_map::floorplan::{PLANS_DIR, PlanEvent, ensure_plans};
    let Some(rows) = hub.conversions() else {
        log("dungeon plans: no conversion rows, not built");
        return;
    };
    let mapper = WorldMapper::new(rows);
    // Each dungeon's mark on the map, for its way in.
    #[derive(serde::Deserialize)]
    struct Marks {
        dungeons: Vec<codex_items::Dungeon>,
    }
    let entrances: std::collections::BTreeMap<String, [f32; 3]> =
        std::fs::read(data_dir.join(codex_items::FILE))
            .ok()
            .and_then(|b| serde_json::from_slice::<Marks>(&b).ok())
            .map(|m| {
                m.dungeons
                    .into_iter()
                    .filter_map(|d| Some((d.id, [d.x?, d.y?, d.h?])))
                    .collect()
            })
            .unwrap_or_default();
    let mods = crate::mods::files();
    let layouts = || {
        let layouts = codex_items::GameFiles::open(files, &mods, oodle)?;
        codex_items::links::read(&layouts, &mapper)
    };
    let mut last = Instant::now();
    let mut announced = false;
    ensure_plans(
        files,
        data_dir,
        oodle,
        &mapper,
        &entrances,
        &mods,
        &layouts,
        &mut |ev| match ev {
            PlanEvent::Building(done, total) => {
                if !announced {
                    log(&format!(
                        "building the floor plans of {total} small dungeons"
                    ));
                    announced = true;
                }
                if done == total || last.elapsed() > Duration::from_millis(250) {
                    last = Instant::now();
                    hub.set_dungeons(
                        DungeonsStatus {
                            state: MapState::Building,
                            done,
                            total,
                            ..Default::default()
                        },
                        None,
                    );
                }
            }
            PlanEvent::Ready(m) => {
                for skip in &m.skipped {
                    log(&format!("dungeon plans: skipped {skip}"));
                }
                if let Some(e) = &m.layout_error {
                    log(&format!(
                        "dungeon plans: doors or lifts are missing, built again at the next start (map layouts: {e})"
                    ));
                }
                let floors: usize = m.dungeons.values().map(|d| d.floors).sum();
                log(&format!(
                    "dungeon plans ready: {} dungeons, {floors} floors (built in {:.1}s)",
                    m.dungeons.len(),
                    m.build_seconds
                ));
                let total = m.dungeons.len();
                hub.set_dungeons(
                    DungeonsStatus {
                        state: MapState::Ready,
                        done: total,
                        total,
                        error: None,
                        build: codex_map::floorplan::build_id(&m.fingerprint),
                        dungeons: serde_json::to_value(&m.dungeons).unwrap_or_default(),
                    },
                    Some(data_dir.join(PLANS_DIR)),
                );
            }
            PlanEvent::Failed(e) => {
                log(&format!("dungeon plans failed: {e}"));
                hub.set_dungeons(
                    DungeonsStatus {
                        state: MapState::Failed,
                        error: Some(e),
                        ..Default::default()
                    },
                    None,
                );
            }
        },
    );
}

/// How often the path build looks whether the game's conversion rows are
/// there.
const ROWS_POLL: Duration = Duration::from_secs(1);

/// The walking-path graphs, after the maps. They place the legacy
/// dungeons and the underground with the game's conversion rows, which the
/// frame task reads once the game has loaded its parameters.
fn build_paths(hub: &Hub, data_dir: &Path, files: &Path, oodle: &dyn codex_map::Decompress) {
    let mut waited = false;
    let (conversions, rows) = loop {
        if let Some(rows) = crate::game::OBJACT_ROWS.get()
            && let Some(conversions) = hub.conversions()
        {
            break (conversions, rows);
        }
        if !waited {
            log("paths: waiting for the game's map conversion and action rows");
            hub.set_paths(
                PathsStatus {
                    state: MapState::Building,
                    waiting: true,
                    ..Default::default()
                },
                None,
            );
            waited = true;
        }
        std::thread::sleep(ROWS_POLL);
    };
    let mapper = WorldMapper::new(conversions);
    // Live hits do not name their owners. Run the same body search on
    // placed collision, excluding known moving and breakable assets.
    if let Some(decoder) = module_dir(0).and_then(|d| codex_map::oodle::Oodle::load(&d).ok()) {
        let root = files.to_owned();
        let coordinates = mapper.clone();
        hub.set_wall_verifier(move |id, link| {
            // SAFETY: only sets the calling verification thread's priority.
            unsafe {
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
            }
            codex_map::collision::Catalog::open(&root, &decoder)
                .map(|mut c| c.wall_backing(id, link, &coordinates, crate::params::wall_asset))
                .unwrap_or(codex_core::walls::Backing::Absent)
        });
    }
    let mut last = Instant::now();
    let mut announced = false;
    // The passages (fog gates, doors, ladders, lifts): the map layouts,
    // read with the item list's reader; only when the graphs are built.
    let mods = crate::mods::files();
    let passages = || {
        let layouts = codex_items::GameFiles::open(files, &mods, oodle)?;
        let mut l = codex_items::links::read(&layouts, &mapper)?;
        // The ways the world state opens and closes (stage 57).
        l.gates = codex_items::gates::read(&layouts, &mapper, rows)?;
        l.unread = codex_items::Source::unread(&layouts);
        log(&format!(
            "paths: {} gates of the world state read",
            l.gates.len()
        ));
        Ok(l)
    };
    let inputs = codex_map::pathgraph::PathInputs {
        mapper: &mapper,
        mods: &mods,
        actions: &codex_items::gates::action_inputs(rows),
    };
    codex_map::pathgraph::ensure_paths_from(files, data_dir, oodle, inputs, &passages, &mut |ev| {
        match ev {
            PathEvent::Building(done, total) => {
                if !announced {
                    log(&format!(
                        "building the walking-path graphs from the game's navmeshes ({total} blocks)"
                    ));
                    announced = true;
                }
                if done == total || last.elapsed() > Duration::from_millis(250) {
                    last = Instant::now();
                    hub.set_paths(
                        PathsStatus {
                            state: MapState::Building,
                            done,
                            total,
                            ..Default::default()
                        },
                        None,
                    );
                }
            }
            PathEvent::Ready(m) => {
                let maps: Vec<MapName> = m.maps.keys().filter_map(|n| MapName::parse(n)).collect();
                for (name, s) in &m.maps {
                    log(&format!(
                        "paths: {name}: {} blocks, {} faces -> {} nodes, {} edges, {} seams, {} overlaps, passages {:?}, {} KB",
                        s.blocks,
                        s.faces,
                        s.nodes,
                        s.edges,
                        s.seams,
                        s.overlaps,
                        s.passages,
                        s.bytes / 1024
                    ));
                }
                for skip in &m.skipped {
                    log(&format!("paths: skipped {skip}"));
                }
                match &m.passage_error {
                    Some(e) => log(&format!("paths: no passages (map layouts: {e})")),
                    None => log(&format!("paths: {} passages read", m.passages)),
                }
                log(&format!(
                    "paths ready ({} conversion rows; built in {:.1}s)",
                    m.conversions.len(),
                    m.build_seconds
                ));
                // Before the routes read the graphs.
                match codex_items::altered::ensure(
                    files,
                    &data_dir.join(PATHS_DIR),
                    &mods,
                    &mapper,
                    oodle,
                    &m.fingerprint,
                ) {
                    Ok(None) => {}
                    Ok(Some(said)) => log(&format!("paths: {said}")),
                    Err(e) => log(&format!("paths: the mods' objects are not compared: {e}")),
                }
                let total: usize = m.maps.values().map(|s| s.blocks).sum();
                hub.set_live_paths(
                    PathsStatus {
                        state: MapState::Ready,
                        done: total,
                        total,
                        maps,
                        ..Default::default()
                    },
                    data_dir.join(PATHS_DIR),
                );
            }
            PathEvent::Failed(e) => {
                log(&format!("paths failed: {e}"));
                hub.set_paths(
                    PathsStatus {
                        state: MapState::Failed,
                        error: Some(e),
                        ..Default::default()
                    },
                    None,
                );
            }
        }
    });
}
