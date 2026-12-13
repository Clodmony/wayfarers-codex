//! The Windows calls the installer needs: the registry, the player's own
//! folders, the console, me3's version.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Console::GetConsoleProcessList;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath};

pub use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER as HKCU;

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain([0]).collect()
}

/// A string value from the registry (read only), e.g. Steam's `SteamPath`.
pub fn reg_string(root: HKEY, key: &str, value: &str) -> Option<String> {
    let (key, value) = (wide(key), wide(value));
    let mut buf = vec![0u16; 2048];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: the buffer and its size in bytes; RegGetValueW NUL-terminates.
    let rc = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if rc != 0 {
        return None;
    }
    let len = (bytes as usize / 2).min(buf.len());
    let s = OsString::from_wide(&buf[..len]);
    let s = s.to_string_lossy().trim_end_matches('\0').to_string();
    (!s.is_empty()).then_some(s)
}

/// Steam's folder: the current user's `SteamPath`, else where it was
/// installed for the machine.
pub fn steam_dir() -> Option<PathBuf> {
    [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ]
    .into_iter()
    .find_map(|(root, key, value)| reg_string(root, key, value))
    .map(|p| PathBuf::from(crate::steam::windows_path(&p)))
}

/// `%LOCALAPPDATA%`: the player's own, never roaming, never OneDrive.
pub fn local_app_data() -> Option<PathBuf> {
    let mut p = std::ptr::null_mut();
    // SAFETY: the path is freed with CoTaskMemFree as documented.
    let known = unsafe {
        if SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, std::ptr::null_mut(), &mut p) == 0 {
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            let s = OsString::from_wide(std::slice::from_raw_parts(p, len));
            CoTaskMemFree(p.cast());
            Some(PathBuf::from(s))
        } else {
            CoTaskMemFree(p.cast());
            None
        }
    };
    known.or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
}

/// True when this console was opened for the installer alone (a double
/// click in Explorer): then the window would close at once at the end.
pub fn own_console() -> bool {
    let mut ids = [0u32; 4];
    // SAFETY: a buffer of 4 process ids.
    let n = unsafe { GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) };
    n == 1
}

/// Runs `me3 --version` without a window and returns what it printed.
pub fn run_version(exe: &Path) -> Option<String> {
    let mut child = Command::new(exe)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_secs(20) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    Some(out)
}
