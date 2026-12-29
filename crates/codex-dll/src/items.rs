//! Item tracking in the game: builds the item list after the maps (in the
//! map thread) and reads the picked-up flags (in the frame task).
//!
//! - The params come from the game's memory: the frame task copies them
//!   once the game has loaded them ([`PARAMS`]); the build waits for them.
//! - The names are in the game's language, which the game takes from
//!   Steam: `GetCurrentGameLanguage` of the game's own `steam_api64.dll`,
//!   found at run time (no import). English if Steam does not say.
//! - The flags of every item are read a few times a second while a
//!   character is in the world (after each load screen too, so a character
//!   switch shows at once); only changes reach the server.
//!
//! Test runs can choose the language with the flag file
//! `wayfarers_codex_lang.txt` next to the DLL (`deude`, `german`, ...).

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use codex_core::server::{Hub, ItemsState, ItemsStatus};
use codex_items::GameParams;
use eldenring::cs::CSEventFlagMan;
use fromsoftware_shared::FromStatic;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use crate::game::log;

/// The game's params for the build, copied by the frame task.
pub static PARAMS: OnceLock<GameParams> = OnceLock::new();
/// Every item's flag, once the list is built.
pub static FLAGS: OnceLock<Arc<Vec<u32>>> = OnceLock::new();

#[cfg(feature = "game-tests")]
/// The flag file that sets the language (test runs only).
pub const LANG_FLAG: &str = "wayfarers_codex_lang.txt";
/// How long the build waits for the game's params.
const PARAMS_WAIT: Duration = Duration::from_secs(600);
/// Frames between two reads of the flags (about four a second).
const READ_EVERY: u64 = 15;
/// Polls whose cost is logged once.
const COST_POLLS: usize = 40;

/// The game's language as Steam reports it (`english`, `german`, ...).
fn steam_language() -> Option<String> {
    let name: Vec<u16> = "steam_api64.dll\0".encode_utf16().collect();
    // SAFETY: looked up by name in the game's process; the functions are
    // Steam's flat API (`ISteamApps*` getter and its language query), which
    // take and return what the types below say.
    unsafe {
        let module = GetModuleHandleW(name.as_ptr());
        if module.is_null() {
            return None;
        }
        let apps = GetProcAddress(module, c"SteamAPI_SteamApps_v008".as_ptr().cast())?;
        let lang = GetProcAddress(
            module,
            c"SteamAPI_ISteamApps_GetCurrentGameLanguage"
                .as_ptr()
                .cast(),
        )?;
        let apps: unsafe extern "C" fn() -> *mut core::ffi::c_void = std::mem::transmute(apps);
        let lang: unsafe extern "C" fn(*mut core::ffi::c_void) -> *const core::ffi::c_char =
            std::mem::transmute(lang);
        let me = apps();
        if me.is_null() {
            return None;
        }
        let text = lang(me);
        if text.is_null() {
            return None;
        }
        Some(
            std::ffi::CStr::from_ptr(text)
                .to_string_lossy()
                .chars()
                .take(32)
                .collect(),
        )
    }
}

/// The game's text folder to name items in.
pub(crate) fn language(dll_dir: &Path) -> &'static str {
    #[cfg(not(feature = "game-tests"))]
    let _ = dll_dir;
    #[cfg(feature = "game-tests")]
    if let Ok(forced) = std::fs::read_to_string(dll_dir.join(LANG_FLAG)) {
        let lang = codex_items::lang_folder(&forced);
        log(&format!("items: language {lang} (test flag)"));
        return lang;
    }
    let steam = std::panic::catch_unwind(steam_language).ok().flatten();
    let lang = codex_items::lang_folder(steam.as_deref().unwrap_or("english"));
    log(&format!(
        "items: Steam language {}, names from msg/{lang}",
        steam.as_deref().unwrap_or("unknown")
    ));
    lang
}

#[cfg(feature = "game-tests")]
/// The flag file that asks for the texts' check (test runs only): the
/// names and texts from the game's memory against those of its files.
pub const TEXT_DIFF_FLAG: &str = "wayfarers_codex_textdiff.enable";

/// The game's texts from its memory, when the frame task could copy them
/// (and following mods is on).
fn game_texts() -> Option<&'static codex_items::GameTexts> {
    crate::texts::TEXTS.get().and_then(Option::as_ref)
}

/// The names and texts in the game's language: from the game's memory
/// when they were copied (what the game shows), else from its text files
/// (a mod's first).
pub(crate) fn names(
    files: &Path,
    oodle: &dyn codex_map::Decompress,
    lang: &str,
) -> Result<codex_items::Names, String> {
    names_and_archives(files, oodle, lang).map(|(names, _)| names)
}

pub(crate) type Archives = Vec<(&'static str, codex_map::archive::Archive)>;

pub(crate) fn names_and_archives(
    files: &Path,
    oodle: &dyn codex_map::Decompress,
    lang: &str,
) -> Result<(codex_items::Names, Archives), String> {
    let mods = crate::mods::files();
    let game = codex_items::GameFiles::open(files, &mods, oodle)?;
    let names = game.names_from(lang, game_texts())?.0;
    Ok((names, game.into_archives()))
}

#[cfg(feature = "game-tests")]
/// The texts' check of a test run: every name and text from the game's
/// memory against the same from its text files, in the log.
fn text_diff(files: &Path, oodle: &dyn codex_map::Decompress, lang: &str) {
    let Some(texts) = game_texts() else {
        log("texts diff: the game's texts were not read from its memory");
        return;
    };
    let mods = crate::mods::files();
    let from_files = codex_items::GameFiles::open(files, &mods, oodle).and_then(|g| g.names(lang));
    match (codex_items::Names::from_game(texts), from_files) {
        (Ok(game), Ok(file)) => {
            let (compared, lines) = game.diff(&file, 20);
            log(&format!(
                "texts diff: {compared} texts compared (game | files), {} differ{}",
                lines.len(),
                if lines.len() == 20 { " or more" } else { "" }
            ));
            for l in lines {
                log(&format!("texts diff: {l}"));
            }
        }
        (a, b) => log(&format!(
            "texts diff: not compared (game: {}, files: {})",
            a.err().unwrap_or_else(|| "read".into()),
            b.err().unwrap_or_else(|| "read".into())
        )),
    }
}

/// Builds the item list (or loads the one built before) and hands it to
/// the server and the frame task. Runs in the map thread, after the maps.
pub fn build(
    hub: &Hub,
    files: &Path,
    data_dir: &Path,
    dll_dir: &Path,
    oodle: &dyn codex_map::Decompress,
    game_version: &str,
) {
    if hub.items().state == ItemsState::Unsupported {
        return;
    }
    hub.set_items(ItemsStatus::new(ItemsState::Waiting), None);
    let waited = Instant::now();
    let params = loop {
        if let Some(p) = PARAMS.get() {
            break p;
        }
        if waited.elapsed() > PARAMS_WAIT {
            log("items: the game's params were not available; no item list");
            let mut st = ItemsStatus::new(ItemsState::Failed);
            st.error = Some("the game's item data could not be read".into());
            hub.set_items(st, None);
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    let lang = language(dll_dir);
    // The mods' files (listed once, here) and the game's texts.
    let mods = crate::mods::init(hub.items_settings().follows_mods());
    let texts = game_texts();
    match texts {
        Some(t) => log(&format!(
            "items: names and texts from the game's memory ({} text files, {} KB)",
            t.fmgs.len(),
            t.fmgs.values().map(Vec::len).sum::<usize>() / 1024
        )),
        None => log(&format!(
            "items: names and texts from msg/{lang} (the game's files)"
        )),
    }
    let sources = codex_items::Sources {
        mods: &mods,
        texts,
        lang,
    };
    let started = Instant::now();
    let mut last = Instant::now();
    let mut announced = false;
    let result = codex_items::ensure(
        files,
        data_dir,
        oodle,
        params,
        game_version,
        sources,
        &mut |done, total| {
            if !announced {
                log(&format!(
                    "items: building the item list from {total} map files"
                ));
                announced = true;
            }
            if done == total || last.elapsed() > Duration::from_millis(250) {
                last = Instant::now();
                let mut st = ItemsStatus::new(ItemsState::Building);
                (st.done, st.total) = (done, total);
                hub.set_items(st, None);
            }
        },
    );
    match result.and_then(|r| {
        let bytes =
            std::fs::read(&r.path).map_err(|e| format!("read {}: {e}", r.path.display()))?;
        Ok((r, bytes))
    }) {
        Ok((r, bytes)) => {
            let f = &r.file;
            log(&format!(
                "items ready: build {}, {} entries, {} dungeons, {} merchants, {} KB, lang {} ({}; {:.1}s)",
                f.build,
                f.entries.len(),
                f.dungeons.len(),
                f.merchants.len(),
                bytes.len() / 1024,
                f.lang,
                if r.built { "built now" } else { "built before" },
                started.elapsed().as_secs_f32()
            ));
            for file in &f.stats.left_out {
                log(&format!("items: left out {file}"));
            }
            if r.built {
                log(&format!(
                    "items stats: {}",
                    serde_json::to_string(&f.stats).unwrap_or_default()
                ));
            }
            let _ = FLAGS.set(Arc::new(f.flags()));
            // The gathered pickups the game's geometry save names (stage 45).
            let table = codex_items::geom::Table::new(&f.entries);
            log(&format!(
                "items: {} gathered pickups that do not grow back, in {} tiles, read from the game's geometry state ({} of them not at their name's instance)",
                table.len(),
                table.tiles(),
                f.stats.gathering.instance_not_suffix
            ));
            let _ = crate::geom::TABLE.set(Arc::new(table));
            let _ = crate::geom::ASSETS.set(
                f.entries
                    .iter()
                    .filter_map(|e| Some((e.asset.clone()?, e.flag)))
                    .collect(),
            );
            if f.stats.msb_from_mods + f.stats.scripts_from_mods > 0 {
                log(&format!(
                    "items: {} map layouts and {} event scripts are mods' files",
                    f.stats.msb_from_mods, f.stats.scripts_from_mods
                ));
            }
            if f.stats.texts_from_game_files > 0 {
                log(&format!(
                    "items: {} texts the mods' text files lack come from the game's own",
                    f.stats.texts_from_game_files
                ));
            }
            #[cfg(feature = "game-tests")]
            if dll_dir.join(TEXT_DIFF_FLAG).exists()
                && std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    text_diff(files, oodle, lang)
                }))
                .is_err()
            {
                log("texts diff: panic");
            }
            let mut st = ItemsStatus::new(ItemsState::Ready);
            st.build = Some(f.build.clone());
            st.lang = Some(f.lang.clone());
            st.entries = f.entries.len();
            st.texts = Some(f.texts_from.clone());
            st.mod_folders = mods.roots().len();
            st.mod_files = f.stats.msb_from_mods + f.stats.scripts_from_mods;
            hub.set_items(st, Some(Arc::new(bytes)));
            // The names of the items, for the logbook's equipment.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                names(files, oodle, lang)
            })) {
                Ok(Ok(n)) => {
                    let _ = crate::logbook::NAMES.set(n);
                }
                Ok(Err(e)) => log(&format!("logbook: no names for the equipment ({e})")),
                Err(_) => log("logbook: panic while reading the equipment's names"),
            }
            // Any single item's details and icon on the page (stage 36).
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let game_dir = crate::game::module_dir(0).unwrap_or_else(|| files.to_path_buf());
                crate::lookup::install(hub, &game_dir, files, data_dir, game_version)
            }))
            .is_err()
            {
                log("item details: panic while starting; single items are not answered");
            }
            // The list is on the page with its dots; the icons follow.
            let icons = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                build_icons(hub, files, data_dir, oodle, game_version, f)
            }));
            if icons.is_err() {
                log("icons: panic while building the item icons; the page shows dots");
                hub.set_item_icons(None, None);
            }
            // What the game says about the items and bosses (stage 19).
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::details::build(hub, files, data_dir, oodle, params, f)
            }))
            .is_err()
            {
                log("details: panic while building; popups without numbers");
                hub.set_details(None, None);
            }
            // The places stand on the item list (stage 14b).
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::places::build(hub, files, data_dir, oodle, params, f)
            }))
            .is_err()
            {
                log("places: panic while building; the page has no places");
            }
            // The quests stand on the places (stage 25).
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::quests::build(hub, files, data_dir, dll_dir, oodle, params, f)
            }))
            .is_err()
            {
                log("quests: panic while building; the page has no quests");
                hub.set_quests(codex_core::server::QuestsData {
                    state: ItemsState::Failed,
                    error: Some("the quests could not be built".into()),
                    ..Default::default()
                });
            }
        }
        Err(e) => {
            log(&format!("items failed: {e}"));
            let mut st = ItemsStatus::new(ItemsState::Failed);
            st.error = Some(e);
            hub.set_items(st, None);
        }
    }
}

/// Cuts the listed items' icons out of the game's menu atlases into the
/// data folder (or finds the set built before) and tells the server. On
/// any failure the page keeps its coloured dots.
fn build_icons(
    hub: &Hub,
    files: &Path,
    data_dir: &Path,
    oodle: &dyn codex_map::Decompress,
    game_version: &str,
    items: &codex_items::ItemsFile,
) {
    let started = Instant::now();
    let mods = crate::mods::files();
    let from_mods = codex_map::icons::mods_stamp(&mods);
    if !from_mods.is_empty() {
        log(&format!(
            "icons: a mod has menu pictures ({from_mods}); what it lacks comes from the game's, and item icons on the game's textures keep the game's places"
        ));
    }
    let stamp = &from_mods;
    let result =
        codex_items::icons::ensure(files, data_dir, game_version, items, stamp, &mut || {
            let atlases = codex_map::icons::MenuIcons::open(files, &mods, oodle)?;
            log(&format!(
                "icons: read the game's menu atlases ({} pictures, {:.1}s)",
                atlases.len(),
                started.elapsed().as_secs_f32()
            ));
            for note in &atlases.notes {
                log(&format!("icons: left out: {note}"));
            }
            Ok(Box::new(atlases))
        });
    match result {
        Ok(r) => {
            log(&format!(
                "icons ready: build {}, {} icons ({} not in the game's files), {} KB ({}; {:.1}s)",
                r.file.build,
                r.file.ids.len(),
                r.file.missing.len(),
                r.file.bytes() / 1024,
                if r.built { "built now" } else { "built before" },
                started.elapsed().as_secs_f32()
            ));
            if !from_mods.is_empty() {
                log(&format!(
                    "icons: {} from the mods' menu files, {} from the game's own (what the mods lack, or a mod's layout on the game's textures)",
                    r.file.from_mods, r.file.fell_back
                ));
            }
            hub.set_item_icons(Some(r.dir), Some(r.file.build));
        }
        Err(e) => {
            log(&format!("icons failed: {e}; the page shows dots"));
            hub.set_item_icons(None, None);
        }
    }
}

/// Reads the picked-up flags in the frame task.
#[derive(Default)]
pub struct FlagReader {
    timed: bool,
    /// The gathered pickups' state (stage 45).
    geom: crate::geom::Reader,
    geom_told: bool,
    /// The cost of the first polls (µs): the flags', the gathered
    /// pickups' (logged once, stage 45).
    costs: Vec<(u128, u128)>,
    #[cfg(feature = "game-tests")]
    /// Where the questlines stood at the last read (test runs' log).
    quests: Option<std::collections::BTreeMap<String, String>>,
}

impl FlagReader {
    /// The flags of `flags` that are set, or `None` without the flag manager.
    fn read(flags: &[u32]) -> Option<Vec<u32>> {
        let man = unsafe { CSEventFlagMan::instance() }.ok()?;
        let vf = &man.virtual_memory_flag;
        Some(flags.iter().copied().filter(|&f| vf.get_flag(f)).collect())
    }

    /// A character is loaded: nothing kept from the last one's save.
    pub fn new_load(&mut self) {
        self.geom.forget();
    }

    /// Called every frame with a character in the world.
    pub fn step(&mut self, hub: &Hub, frame: u64) {
        if !frame.is_multiple_of(READ_EVERY) {
            return;
        }
        let Some(flags) = FLAGS.get() else { return };
        let started = Instant::now();
        let Some(mut picked) = Self::read(flags) else {
            return;
        };
        // The places' flags (graces lit, bosses defeated) travel with the
        // items': the page looks both up in the same set.
        let places = crate::places::FLAGS.get().and_then(|f| Self::read(f));
        let places_read = places.is_some();
        picked.extend(places.unwrap_or_default());
        // The quests' flags too (stage 25): the Quests tab reads its
        // steps and the NPCs' places from the same set.
        if let Some(mut more) = crate::quests::FLAGS.get().and_then(|f| Self::read(f)) {
            more.sort_unstable();
            #[cfg(feature = "game-tests")]
            crate::quests::log_state(&more, &mut self.quests);
            picked.extend(more);
        }
        let flag_micros = started.elapsed().as_micros();
        // The gathered pickups that do not grow back (stage 45): their
        // keys go with the flags once every tile's state can be read.
        let geom_started = Instant::now();
        let gathered = self.geom.read();
        let gathered_read = gathered.is_some() && self.geom.complete();
        picked.extend(gathered.unwrap_or_default());
        if self.costs.len() < COST_POLLS {
            self.costs
                .push((flag_micros, geom_started.elapsed().as_micros()));
            if self.costs.len() == COST_POLLS {
                let mid = |mut v: Vec<u128>| {
                    v.sort_unstable();
                    (v[v.len() / 2], v[v.len() * 9 / 10], v[v.len() - 1])
                };
                let f = mid(self.costs.iter().map(|c| c.0).collect());
                let g = mid(self.costs.iter().map(|c| c.1).collect());
                log(&format!(
                    "items: cost of {COST_POLLS} polls (median, 90%, most): flags {} / {} / {} µs, gathered pickups {} / {} / {} µs",
                    f.0, f.1, f.2, g.0, g.1, g.2
                ));
            }
        }
        let complete = self.geom.complete();
        if complete != self.geom_told {
            self.geom_told = complete;
            hub.set_gathered_read(complete);
        }
        if !self.timed {
            self.timed = true;
            log(&format!(
                "items: read {} flags in {flag_micros} µs, {} picked up",
                flags.len(),
                picked.len()
            ));
        }
        hub.set_picked_of(picked, gathered_read, places_read);
    }

    #[cfg(feature = "game-tests")]
    /// Whether one flag is set (test runs).
    pub fn is_set(flag: u32) -> Option<bool> {
        let man = unsafe { CSEventFlagMan::instance() }.ok()?;
        Some(man.virtual_memory_flag.get_flag(flag))
    }
}
