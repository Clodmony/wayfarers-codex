//! The loose files of the mods the game runs with
//! (`codex_map::mods::ModFiles`): the folders are taken from the mod
//! loader's own configuration, which the loader's launcher hands to the
//! game's process in the environment.
//!
//! - **me3** writes the launch's attach configuration (every
//!   `[[packages]]` of the profile, resolved to full paths) to a file and
//!   names it in `ME3_LAUNCHER_HOST_CONFIG_PATH`.
//! - **Mod Engine 2** names its `config_eldenring.toml` in
//!   `MODENGINE_CONFIG` (`mods = [ { path = "mod" } ]`, the first folder
//!   first; relative to the file).
//!
//! Only files are read here, nothing of the game: the game's own file
//! loading is not called (it would need game functions found by pattern;
//! a miss there could stop the game). Without a loader's configuration,
//! or with the setting off, there are no mods' files and every reader
//! takes the game's archives as before.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use codex_map::mods::{ModFiles, me3_packages, modengine2_mods};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapFree};

use crate::game::log;

const ME3_ENV: &str = "ME3_LAUNCHER_HOST_CONFIG_PATH";
const MODENGINE2_ENV: &str = "MODENGINE_CONFIG";
/// Largest loader configuration read.
const MAX_CONFIG: u64 = 4 << 20;

static FILES: OnceLock<Arc<ModFiles>> = OnceLock::new();

/// A Unix path as the Windows path Wine reaches it by (`Z:\home\...`);
/// `None` on Windows, or when Wine has no such path.
fn wine_dos_path(unix: &str) -> Option<PathBuf> {
    let name: Vec<u16> = "kernel32.dll\0".encode_utf16().collect();
    let mut bytes = unix.as_bytes().to_vec();
    bytes.push(0);
    // SAFETY: `wine_get_dos_file_name` is Wine's own export of kernel32
    // (absent on Windows): it takes a NUL-terminated Unix path and returns
    // a NUL-terminated wide string on the process heap, or null.
    unsafe {
        let module = GetModuleHandleW(name.as_ptr());
        if module.is_null() {
            return None;
        }
        let f = GetProcAddress(module, c"wine_get_dos_file_name".as_ptr().cast())?;
        let f: unsafe extern "C" fn(*const u8) -> *mut u16 = std::mem::transmute(f);
        let wide = f(bytes.as_ptr());
        if wide.is_null() {
            return None;
        }
        let len = (0..1024).find(|&i| *wide.add(i) == 0);
        let path = len.map(|n| String::from_utf16_lossy(std::slice::from_raw_parts(wide, n)));
        HeapFree(GetProcessHeap(), 0, wide.cast());
        path.filter(|p| !p.is_empty()).map(PathBuf::from)
    }
}

/// A path from a loader's configuration as one this process can open: a
/// Unix path (me3 on Linux writes those) through Wine's own conversion.
fn local(path: &str) -> PathBuf {
    if path.starts_with('/')
        && let Some(dos) = std::panic::catch_unwind(|| wine_dos_path(path))
            .ok()
            .flatten()
    {
        return dos;
    }
    PathBuf::from(path)
}

fn read_config(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    (meta.len() <= MAX_CONFIG)
        .then(|| std::fs::read_to_string(path).ok())
        .flatten()
}

/// The mod folders in load order (a later folder's file wins), and where
/// they were found.
fn folders() -> (Vec<PathBuf>, &'static str) {
    if let Ok(value) = std::env::var(ME3_ENV) {
        // me3 writes its variables as JSON: a quoted string.
        let path = serde_json::from_str::<String>(&value).unwrap_or(value);
        return match read_config(&local(&path)) {
            Some(config) => (
                me3_packages(&config).iter().map(|p| local(p)).collect(),
                "me3's packages",
            ),
            None => (Vec::new(), "me3 (its launch configuration is gone)"),
        };
    }
    if let Ok(path) = std::env::var(MODENGINE2_ENV) {
        let path = local(&path);
        let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
        return match read_config(&path) {
            Some(config) => {
                // Mod Engine 2 takes the first folder that has the file.
                let mut list: Vec<PathBuf> = modengine2_mods(&config)
                    .iter()
                    .map(|p| base.join(local(p)))
                    .collect();
                list.reverse();
                (list, "Mod Engine 2's mods")
            }
            None => (
                Vec::new(),
                "Mod Engine 2 (its configuration cannot be read)",
            ),
        };
    }
    (Vec::new(), "no mod loader's configuration")
}

/// Lists the mods' files once (in the map thread, before the item list).
/// `follow`: the page's setting; off means no mods' files.
pub fn init(follow: bool) -> Arc<ModFiles> {
    FILES
        .get_or_init(|| {
            if !follow {
                log("mods: following mods is switched off; the game's own files are read");
                return Arc::new(ModFiles::none());
            }
            let started = Instant::now();
            let (list, how) = folders();
            let files = ModFiles::scan(&list);
            log(&format!(
                "mods: {} folders ({how}), {} files of the kinds read (map layouts {}, scripts {}, talk scripts {}, texts {}, menu {}, objects' shapes {}; {:.2}s)",
                list.len(),
                files.len(),
                files.below("/map/mapstudio").count(),
                files.below("/event").count(),
                files.below("/script/talk").count(),
                files.below("/msg").count(),
                files.below("/menu").count(),
                files.below("/asset").count(),
                started.elapsed().as_secs_f32()
            ));
            Arc::new(files)
        })
        .clone()
}

/// The mods' files ([`init`] first; none before).
pub fn files() -> Arc<ModFiles> {
    FILES
        .get()
        .cloned()
        .unwrap_or_else(|| Arc::new(ModFiles::none()))
}
