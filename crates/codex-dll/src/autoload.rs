//! Test-only: gets from the title screen into the world without a person.
//!
//! Enabled only by the flag file `wayfarers_codex_autoload.enable` next to the
//! DLL (scripted test runs). While no player is in the world it presses the
//! menu confirm key in the game's own window every few seconds: that skips the
//! logos and the "press any button" screen and picks "Continue" (the first
//! title menu entry), which loads the last save. It stops for good as soon as
//! a player is in the world, or after `GIVE_UP`.
//!
//! Input goes through `SendInput` to the game's window inside the game's own
//! process, so in a scripted run it only reaches the hidden display the game
//! runs in.
//!
//! While `wayfarers_codex_autoload.hold` exists next to the DLL, it presses
//! only as many times in all as the number in that file (none if empty).
//! The game opens its save after the first press ("press any button"); the
//! test script allows one press at a time and removes the file only once
//! the game has opened the test save, so a run never continues a player's
//! own save.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use codex_core::server::Hub;
use codex_core::tracker::Status;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE,
    MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible,
    SetForegroundWindow,
};

use crate::game::log;

const PRESS_EVERY: Duration = Duration::from_millis(2500);
const GIVE_UP: Duration = Duration::from_secs(240);
/// Keyboard "E": confirm in Elden Ring's menus with the default key binding.
const VK_E: VIRTUAL_KEY = 0x45;
/// Escape: opens and closes the game's menu (guide test).
pub const VK_ESCAPE: VIRTUAL_KEY = 0x1B;

unsafe extern "system" fn find_own_window(hwnd: HWND, out: LPARAM) -> BOOL {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == GetCurrentProcessId() && IsWindowVisible(hwnd) != 0 {
            *(out as *mut HWND) = hwnd;
            return 0;
        }
    }
    1
}

fn game_window() -> Option<HWND> {
    let mut hwnd: HWND = std::ptr::null_mut();
    unsafe { EnumWindows(Some(find_own_window), &mut hwnd as *mut HWND as LPARAM) };
    (!hwnd.is_null()).then_some(hwnd)
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: KEYEVENTF_SCANCODE | if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Only used by explicitly enabled hidden WALK trials. A lost player or
/// window releases all directions. Never switch focus for a trial.
#[derive(Default)]
pub struct Movement {
    held: [bool; 6],
    jump_on_f: bool,
}

impl Movement {
    #[cfg(feature = "walk-trial-guard")]
    pub fn jump_on_f(&mut self) {
        self.jump_on_f = true;
    }

    pub fn set(&mut self, keys: [i8; 2]) -> bool {
        self.set_trial(keys, false, false)
    }
    pub fn set_trial(&mut self, [f, r]: [i8; 2], jump: bool, sprint: bool) -> bool {
        let mut want = [f > 0, f < 0, r > 0, r < 0, jump, sprint];
        let mut ok = true;
        if want.contains(&true)
            && !game_window().is_some_and(|w| unsafe { GetForegroundWindow() } == w)
        {
            want = [false; 6];
            ok = false;
        }
        // The last one is Shift, the game's key to sprint.
        let keys = if self.jump_on_f {
            *b"WSDAF\x10"
        } else {
            *b"WSDA \x10"
        };
        for ((held, down), vk) in self.held.iter_mut().zip(want).zip(keys) {
            if down != *held {
                let sent = unsafe {
                    SendInput(
                        1,
                        &key(vk as u16, !down),
                        std::mem::size_of::<INPUT>() as i32,
                    )
                };
                if sent == 1 {
                    *held = down;
                } else {
                    ok = false;
                }
            }
        }
        ok
    }
}

impl Drop for Movement {
    fn drop(&mut self) {
        self.set([0, 0]);
    }
}

pub(crate) fn press(vk: VIRTUAL_KEY) {
    hold(vk, 80);
}

/// Holds the key down for `ms` milliseconds. Test runs only.
pub(crate) fn hold(vk: VIRTUAL_KEY, ms: u64) {
    if let Some(hwnd) = game_window() {
        unsafe { SetForegroundWindow(hwnd) };
    }
    let size = std::mem::size_of::<INPUT>() as i32;
    unsafe {
        SendInput(1, &key(vk, false), size);
    }
    std::thread::sleep(Duration::from_millis(ms));
    unsafe {
        SendInput(1, &key(vk, true), size);
    }
}

/// Presses the interact key once (E, the default binding: pick up, talk,
/// open). Test runs only (the pickup check).
pub fn press_interact() {
    press(VK_E);
}

pub fn start(hub: Arc<Hub>, hold: PathBuf) {
    std::thread::spawn(move || {
        log("autoload: pressing confirm until a player is in the world");
        let mut started = Instant::now();
        let mut presses = 0u32;
        let mut held = false;
        loop {
            std::thread::sleep(PRESS_EVERY);
            if let Ok(text) = std::fs::read_to_string(&hold) {
                if !held {
                    log("autoload: holding until the test script releases it");
                    held = true;
                }
                started = Instant::now();
                let allowed: u32 = text.trim().parse().unwrap_or(0);
                if presses < allowed {
                    press(VK_E);
                    presses += 1;
                    log(&format!("autoload: press {presses} (allowed while held)"));
                }
                continue;
            }
            if held {
                log("autoload: released");
                held = false;
            }
            let status = hub.latest().map(|p| p.status);
            if matches!(status, Some(Status::Tracking | Status::Unmapped)) {
                log(&format!(
                    "autoload: player in the world after {presses} presses, {:.0}s",
                    started.elapsed().as_secs_f32()
                ));
                return;
            }
            if matches!(status, Some(Status::Unsupported)) || started.elapsed() > GIVE_UP {
                log(&format!(
                    "autoload: giving up (status {status:?}, {presses} presses)"
                ));
                return;
            }
            press(VK_E);
            presses += 1;
        }
    });
}
