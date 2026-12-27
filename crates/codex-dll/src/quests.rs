//! The quests in the game: builds the NPCs' places and the questlines
//! after the places (in the map thread) and gives their flags to the flag
//! reader, so the page's Quests tab follows the save as it changes.
//!
//! Nothing here can stop the game: the build runs under `catch_unwind`
//! in the map thread, behind the version gate like the item list (no
//! places, no quests), it only reads files, and a failure leaves the page
//! without the Quests tab's content.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use codex_core::server::{Hub, ItemsState, QuestsData};
use codex_items::places::PlacesFile;
use codex_items::quests;
#[cfg(feature = "game-tests")]
use codex_items::quests::QuestsFile;
use codex_items::{GameFiles, GameParams, ItemsFile, Source};

use crate::game::log;

/// Every flag the quests read, once the list is built.
pub static FLAGS: OnceLock<Arc<Vec<u32>>> = OnceLock::new();
#[cfg(feature = "game-tests")]
/// The list, for the test runs' log line.
static FILE: OnceLock<Arc<QuestsFile>> = OnceLock::new();

#[cfg(feature = "game-tests")]
/// Next to the DLL (test runs only): log where every questline stands
/// when the flags are first read and whenever that changes.
const LOG_FLAG: &str = "wayfarers_codex_quests_log.enable";
#[cfg(feature = "game-tests")]
static LOGGING: OnceLock<bool> = OnceLock::new();

fn failed(hub: &Hub, error: String) {
    log(&format!("quests failed: {error}"));
    hub.set_quests(QuestsData {
        state: ItemsState::Failed,
        error: Some(error),
        ..Default::default()
    });
}

/// Builds the quests (or loads those built before) and hands them to the
/// server and the flag reader. Called by the item build once the places
/// are ready; the questlines' rewards come from the item list `items`.
pub fn build(
    hub: &Hub,
    files: &Path,
    data_dir: &Path,
    dll_dir: &Path,
    oodle: &dyn codex_map::Decompress,
    params: &GameParams,
    items: &ItemsFile,
) {
    #[cfg(not(feature = "game-tests"))]
    let _ = dll_dir;
    // The places as the page has them, and the rows they were built from.
    let places = hub.places();
    let (Some(list), Some(rows)) = (places.list, crate::places::PARAMS.get()) else {
        return failed(hub, "the places are not built".into());
    };
    let places: PlacesFile = match serde_json::from_slice(&list) {
        Ok(p) => p,
        Err(e) => return failed(hub, format!("places.json: {e}")),
    };
    let places = &places;
    let started = Instant::now();
    hub.set_quests(QuestsData {
        state: ItemsState::Building,
        ..Default::default()
    });
    let mods = crate::mods::files();
    let source =
        || GameFiles::open(files, &mods, oodle).map(|g| Box::new(g) as Box<dyn Source + '_>);
    let names = || crate::items::names(files, oodle, &places.lang);
    let ready =
        quests::ensure(data_dir, params, rows, places, items, &source, &names).and_then(|r| {
            let bytes =
                std::fs::read(&r.path).map_err(|e| format!("read {}: {e}", r.path.display()))?;
            Ok((r, bytes))
        });
    let (r, bytes) = match ready {
        Ok(ok) => ok,
        Err(e) => return failed(hub, e),
    };
    let f = r.file;
    let flags = f.flags();
    log(&format!(
        "quests ready: build {}, {} lines, {} NPCs, {} rewards, {} flags ({}; {:.1}s)",
        f.build,
        f.lines.len(),
        f.npcs.len(),
        f.stats.rewards.rewards,
        flags.len(),
        if r.built { "built now" } else { "built before" },
        started.elapsed().as_secs_f32()
    ));
    if r.built {
        log(&format!(
            "quests stats: {}",
            serde_json::to_string(&f.stats).unwrap_or_default()
        ));
    }
    #[cfg(feature = "game-tests")]
    let _ = LOGGING.set(dll_dir.join(LOG_FLAG).exists());
    let _ = FLAGS.set(Arc::new(flags));
    hub.set_quests(QuestsData {
        state: ItemsState::Ready,
        build: Some(f.build.clone()),
        count: f.lines.len(),
        list: Some(Arc::new(bytes)),
        ..Default::default()
    });
    #[cfg(feature = "game-tests")]
    let _ = FILE.set(Arc::new(f));
}

#[cfg(feature = "game-tests")]
/// Logs where the questlines stand with the quest flags `on` (test runs):
/// every line the first time, then the lines that changed.
pub fn log_state(on: &[u32], last: &mut Option<std::collections::BTreeMap<String, String>>) {
    if LOGGING.get() != Some(&true) {
        return;
    }
    let Some(file) = FILE.get() else { return };
    let now = quests::summary(file, &|f| on.binary_search(&f).is_ok());
    match last {
        None => {
            for (id, text) in &now {
                log(&format!("quest {id}: {text}"));
            }
            log(&format!("quests: {} lines listed", now.len()));
        }
        Some(before) => {
            for (id, text) in &now {
                if before.get(id) != Some(text) {
                    log(&format!("quest {id} now: {text}"));
                }
            }
        }
    }
    *last = Some(now);
}
