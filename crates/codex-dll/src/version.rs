//! Reads the game's version before anything else touches the game.
//!
//! The version resource of `eldenring.exe` (the module the DLL was loaded
//! into) is part of its PE image and readable at any time; it is the same
//! number fromsoftware-rs picks its fixed addresses by. See
//! `codex_core::game_version` for what happens with the answer.
//!
//! Test runs can pretend the game has another version with the flag file
//! `wayfarers_codex_fake_version.txt` next to the DLL (never in a player
//! install): it holds the version to report, e.g. `9.9.9.9`.

use std::path::Path;

use codex_core::game_version::{self, ExeInfo, VersionCheck};
use pelite::pe64::{Pe, PeView};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

#[cfg(feature = "game-tests")]
/// The flag file that replaces the version read (test runs only).
pub const FAKE_VERSION_FLAG: &str = "wayfarers_codex_fake_version.txt";

/// The game executable's version resource.
fn read_exe() -> Result<ExeInfo, String> {
    let base = unsafe { GetModuleHandleW(std::ptr::null()) };
    if base.is_null() {
        return Err("the game's module was not found".into());
    }
    // SAFETY: the main module is mapped for the life of the process.
    let view = unsafe { PeView::module(base as *const u8) };
    let resources = view.resources().map_err(|e| format!("no resources: {e}"))?;
    let info = resources
        .version_info()
        .map_err(|e| format!("no version resource: {e}"))?;
    let v = info
        .fixed()
        .ok_or("no fixed version information")?
        .dwProductVersion;
    let language = *info
        .translation()
        .first()
        .ok_or("no language in the version resource")?;
    let mut product = String::new();
    info.strings(language, |k, v| {
        if k == "ProductName" {
            product = v.to_string();
        }
    });
    Ok(ExeInfo {
        product,
        version: format!("{}.{}.{}.{}", v.Major, v.Minor, v.Patch, v.Build),
        language: language.lang_id & 0x03FF,
    })
}

/// Checks the game's version; `dll_dir` is where the test flag would be.
pub fn check(dll_dir: Option<&Path>) -> VersionCheck {
    #[cfg(not(feature = "game-tests"))]
    let fake = {
        let _ = dll_dir;
        None::<String>
    };
    #[cfg(feature = "game-tests")]
    let fake = dll_dir.and_then(|d| std::fs::read_to_string(d.join(FAKE_VERSION_FLAG)).ok());
    let read = std::panic::catch_unwind(read_exe)
        .unwrap_or_else(|_| Err("reading the version resource failed".into()));
    game_version::check(read, fake.as_deref())
}

/// True if the program that loaded the DLL is Elden Ring: by its version
/// resource, or by its file name where the resource cannot be read.
pub fn host_is_game() -> bool {
    let product = std::panic::catch_unwind(read_exe)
        .ok()
        .and_then(Result::ok)
        .map(|exe| exe.product);
    let file = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()));
    game_version::is_game(product.as_deref(), file.as_deref())
}
