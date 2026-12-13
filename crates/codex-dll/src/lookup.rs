//! Details and icons of any single item (stage 36): `/api/details/item`
//! and `/api/icon` ([`codex_core::server::ItemLookup`]).
//!
//! - An item's details come from what the DLL copied out of the game
//!   before: the params of the item list and the details
//!   ([`crate::items::PARAMS`], [`crate::details::PARAMS`]) and the
//!   names and texts the item list was built with
//!   ([`crate::logbook::NAMES`]). Nothing of the game's memory is read at
//!   request time.
//! - An icon is cut from the game's menu atlas the way the icon sheets
//!   are (a mod's menu files first), once, into the data folder
//!   (`icons/one/<icon id>.png`). The atlases are read by a thread of
//!   their own when an icon is not there yet, and let go after a minute
//!   without questions (they take about 175 MB).
//!
//! Installed by the item build once the item list is ready, so only past
//! the version gate; every answer is made under `catch_unwind`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use codex_core::server::{Hub, ItemLookup, Lookup};
use codex_items::details::DetailParams;
use codex_items::details::one::{lot_category, one};
use codex_items::icons::{MAX_ICON_ID, OneIcons, one_stamp};
use codex_map::icons::MenuIcons;

use crate::game::log;

/// How long the atlases stay read after the last icon was cut.
const ATLASES_IDLE: Duration = Duration::from_secs(60);
/// How long a request waits for its icon (the atlases' first read takes
/// a few seconds).
const ICON_WAIT: Duration = Duration::from_secs(30);

struct IconJob {
    id: u32,
    reply: mpsc::Sender<Lookup>,
}

/// The DLL's answers for single items.
struct Answers {
    /// The icons cut before (`None`: the cache could not be made; every
    /// icon is then a 503).
    cache: Option<Arc<OneIcons>>,
    cache_error: String,
    jobs: Mutex<mpsc::Sender<IconJob>>,
}

impl ItemLookup for Answers {
    fn item(&self, t: &str, id: i32) -> Lookup {
        let Some(category) = lot_category(t) else {
            return Lookup::Bad(format!("t: no item type {t:?}"));
        };
        catch_unwind(|| {
            let (Some(params), Some(names)) =
                (crate::items::PARAMS.get(), crate::logbook::NAMES.get())
            else {
                return Lookup::NotReady("the game's item names are not read yet".into());
            };
            // Without the details' rows: the name, texts and icon alone.
            let empty = DetailParams::default();
            let detail = crate::details::PARAMS.get().unwrap_or(&empty);
            match one(params, detail, names, category, id) {
                Some(item) => match serde_json::to_vec(&item) {
                    Ok(json) => Lookup::Found(json),
                    Err(e) => Lookup::NotReady(e.to_string()),
                },
                None => Lookup::Unknown(format!("the game has no item {t} {id}")),
            }
        })
        .unwrap_or_else(|_| {
            log(&format!("item details: panic for {t} {id}"));
            Lookup::NotReady("the item could not be read".into())
        })
    }

    fn icon(&self, icon_id: u32) -> Lookup {
        if icon_id == 0 || icon_id > MAX_ICON_ID {
            return Lookup::Bad(format!("id: no icon {icon_id}"));
        }
        let Some(cache) = &self.cache else {
            return Lookup::NotReady(self.cache_error.clone());
        };
        if let Some(png) = cache.cached(icon_id) {
            return Lookup::Found(png);
        }
        let (reply, answer) = mpsc::channel();
        let sent = self
            .jobs
            .lock()
            .ok()
            .is_some_and(|j| j.send(IconJob { id: icon_id, reply }).is_ok());
        if !sent {
            return Lookup::NotReady("the icons are not cut any more".into());
        }
        answer
            .recv_timeout(ICON_WAIT)
            .unwrap_or_else(|_| Lookup::NotReady("the icon is still being cut".into()))
    }
}

/// Cuts the icons asked for, reading the atlases when needed and letting
/// them go when no one asks.
fn cut_icons(
    jobs: mpsc::Receiver<IconJob>,
    cache: Arc<OneIcons>,
    game_dir: PathBuf,
    files: PathBuf,
) {
    let mut atlases: Option<MenuIcons> = None;
    loop {
        let job = match jobs.recv_timeout(ATLASES_IDLE) {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => {
                if atlases.take().is_some() {
                    log("item icons: the menu atlases are let go");
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let answer = catch_unwind(AssertUnwindSafe(|| {
            // Asked twice while it was cut: there now.
            if let Some(png) = cache.cached(job.id) {
                return Lookup::Found(png);
            }
            if atlases.is_none() {
                let started = Instant::now();
                let opened = codex_map::oodle::Oodle::load(&game_dir)
                    .and_then(|oodle| MenuIcons::open(&files, &crate::mods::files(), &oodle));
                match opened {
                    Ok(a) => {
                        log(&format!(
                            "item icons: read the menu atlases for single icons ({:.1}s)",
                            started.elapsed().as_secs_f32()
                        ));
                        atlases = Some(a);
                    }
                    Err(e) => {
                        log(&format!("item icons: the menu atlases: {e}"));
                        return Lookup::NotReady(format!("the game's menu atlases: {e}"));
                    }
                }
            }
            let source = atlases.as_ref().expect("just read");
            match cache.cut(source, job.id) {
                Ok(png) => Lookup::Found(png),
                Err(e) if e.starts_with("no picture") => Lookup::Unknown(e),
                Err(e) => {
                    log(&format!("item icons: icon {}: {e}", job.id));
                    Lookup::Unknown(e)
                }
            }
        }))
        .unwrap_or_else(|_| {
            log(&format!("item icons: panic while cutting icon {}", job.id));
            atlases = None;
            Lookup::NotReady("the icon could not be cut".into())
        });
        let _ = job.reply.send(answer);
    }
}

/// Hands the answers to the server. `files` is where the game's
/// archives are read from, `game_dir` the game's own folder (its Oodle).
pub fn install(hub: &Hub, game_dir: &Path, files: &Path, data_dir: &Path, game_version: &str) {
    let mods = codex_map::icons::mods_stamp(&crate::mods::files());
    let cache = one_stamp(files, game_version, &mods).and_then(|s| OneIcons::open(data_dir, &s));
    let (cache, cache_error) = match cache {
        Ok(c) => (Some(Arc::new(c)), String::new()),
        Err(e) => {
            log(&format!("item icons: no single icons ({e})"));
            (None, format!("the icons cannot be kept: {e}"))
        }
    };
    let (jobs, queue) = mpsc::channel();
    if let Some(cache) = &cache {
        let (cache, game_dir, files) = (cache.clone(), game_dir.to_path_buf(), files.to_path_buf());
        let spawned = std::thread::Builder::new()
            .name("codex-item-icons".into())
            .spawn(move || cut_icons(queue, cache, game_dir, files));
        if let Err(e) = spawned {
            log(&format!("item icons: could not start their thread: {e}"));
        }
    }
    hub.set_item_lookup(Some(Arc::new(Answers {
        cache,
        cache_error,
        jobs: Mutex::new(jobs),
    })));
    log("item details: single items and icons are answered (/api/details/item, /api/icon)");
}
