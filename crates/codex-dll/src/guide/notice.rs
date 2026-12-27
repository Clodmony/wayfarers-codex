//! Queue a travel worth taking in the game's own local announcement view.

use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use codex_core::guide::notice::{self, Delivery, Notice};
use codex_core::server::{GuideFrame, Hub};
use eldenring::cs::{
    CSMenuManImp, FeSystemAnnounceView, FeSystemAnnounceViewModel, GameDataMan, GameMan,
    GameSettings, HudType,
};
use fromsoftware_shared::FromStatic;

use crate::{fx, game::log, texts::readable};

// Reads the length at +38, checks the limit and appends a copy of the wide
// string to the deque at +10. Only the displacement of the append call varies.
const ENQUEUE: &str = "48 89 54 24 10 48 83 ec 28 48 8b 41 38 48 ff c0 48 83 f8 0a 73 15 \
    48 83 c1 10 48 8d 54 24 38 e8 ?? ?? ?? ?? b0 01 48 83 c4 28 c3 32 c0 48 83 c4 28 c3";
type Enqueue = unsafe extern "C" fn(*mut FeSystemAnnounceViewModel, *const u16) -> u8;

// Keep the bindings in step with the caller, queue check and view update.
const _: () = {
    assert!(std::mem::offset_of!(CSMenuManImp, system_announce_view_model) == 0x860);
    assert!(std::mem::offset_of!(FeSystemAnnounceViewModel, view) == 8);
    assert!(std::mem::offset_of!(FeSystemAnnounceViewModel, notifications) == 0x10);
    assert!(size_of::<FeSystemAnnounceViewModel>() == 0x40);
    assert!(std::mem::offset_of!(FeSystemAnnounceView, is_active) == 0xb08);
};

fn resolve() -> Result<Enqueue, String> {
    let pattern = fx::parse(ENQUEUE);
    let mut found = None;
    for section in fx::code()? {
        for i in fx::scan(section, &pattern, 2) {
            if found.replace(section[i..].as_ptr()).is_some() {
                return Err("multiple matches for the announcement function".into());
            }
        }
    }
    let address = found.ok_or("announcement function not found")?;
    // SAFETY: one full match, including the two return paths. The game's
    // caller passes CSMenuMan's view model in RCX and a wide string in RDX.
    Ok(unsafe { std::mem::transmute::<*const u8, Enqueue>(address) })
}

type Latest = Arc<Mutex<Option<Arc<Notice>>>>;

// One wakeup suffices even if the player has passed several stops. Read
// the newest snapshot here, keeping formatting and store locks off the frame.
fn prepare(hub: Arc<Hub>, latest: Latest, changes: Receiver<()>) {
    let mut previous: Option<Arc<Notice>> = None;
    while changes.recv().is_ok() {
        let Some(frame) = hub.guide_frame() else {
            continue;
        };
        if previous.as_ref().is_some_and(|n| n.matches(&frame)) {
            continue;
        }
        let on = frame.settings.enabled && frame.settings.notices;
        previous = on.then(|| Notice::prepare(&frame)).flatten().map(Arc::new);
        *latest.lock().unwrap() = previous.clone();
    }
}

pub(super) struct Banners {
    enqueue: Enqueue,
    changed: SyncSender<()>,
    latest: Latest,
    delivery: Delivery,
    #[cfg(feature = "game-tests")]
    test: bool,
}

impl Banners {
    pub(super) fn start(hub: Arc<Hub>) -> Option<Self> {
        let enqueue = match std::panic::catch_unwind(resolve)
            .unwrap_or_else(|_| Err("announcement lookup failed".into()))
        {
            Ok(f) => f,
            Err(e) => {
                log(&format!("guide: notices off ({e})"));
                return None;
            }
        };
        let latest = Latest::default();
        let output = latest.clone();
        let (changed, changes) = sync_channel(1);
        if let Err(e) = std::thread::Builder::new()
            .name("codex-notices".into())
            .spawn(move || prepare(hub, output, changes))
        {
            log(&format!("guide: notices off ({e})"));
            return None;
        }
        log("guide: the game's announcement function was found");
        Some(Self {
            enqueue,
            changed,
            latest,
            delivery: Delivery::default(),
            #[cfg(feature = "game-tests")]
            test: crate::game::dll_dir()
                .is_some_and(|d| d.join("wayfarers_codex_notice.enable").is_file()),
        })
    }

    /// The guide already requires a live player and the normal gameplay
    /// HUD. Check the HUD preference, session and the view itself here.
    pub(super) fn show(&mut self, frame: &GuideFrame) {
        let Ok(current) = self.latest.try_lock().map(|n| n.clone()) else {
            return;
        };
        let current = match current {
            Some(n) if n.matches(frame) => Some(n),
            _ => {
                if notice::due(frame) {
                    let _ = self.changed.try_send(());
                }
                None
            }
        };
        #[cfg(feature = "game-tests")]
        if self.test {
            self.send_test();
            return;
        }
        let Some(notice) = current else { return };
        let now = Instant::now();
        if !self.delivery.ready(now, &notice) || crate::travel::multiplayer() {
            return;
        }
        let Some((model, count)) = active_model() else {
            return;
        };
        self.delivery.send(now, count, &notice, |wide| {
            // SAFETY: on the frame task with the current active view. The
            // game copies the terminated string before this call returns.
            let accepted = unsafe { (self.enqueue)(model, wide.as_ptr()) } != 0;
            #[cfg(feature = "game-tests")]
            if accepted {
                log(&format!(
                    "guide notice: queued (previous count {count}) {}",
                    String::from_utf16_lossy(&wide[..wide.len() - 1])
                ));
            }
            accepted
        });
    }

    /// One line of a test game, whatever the route.
    #[cfg(feature = "game-tests")]
    fn send_test(&mut self) {
        let Some((model, count)) = active_model() else {
            return;
        };
        let line = "Codex test #1";
        let wide: Vec<u16> = line.encode_utf16().chain([0]).collect();
        // SAFETY: as in `show`.
        if count < 8 && unsafe { (self.enqueue)(model, wide.as_ptr()) } != 0 {
            self.test = false;
            log(&format!(
                "guide notice: queued (previous count {count}) {line}"
            ));
        }
    }
}

fn active_model() -> Option<(*mut FeSystemAnnounceViewModel, usize)> {
    let menu = CSMenuManImp::instance_ptr().ok()?;
    let data = GameDataMan::instance_ptr().ok()?;
    if menu.is_null() || data.is_null() || unsafe { GameMan::instance() }.ok()?.warp_requested {
        return None;
    }
    // SAFETY: read only on the game's frame task. The view pointers can
    // still be null during setup despite the bindings' NonNull fields.
    // Read the raw pointers first and retain none between calls.
    unsafe {
        let settings = (&raw const (*data).game_settings)
            .cast::<*const GameSettings>()
            .read();
        if !readable(settings as usize, size_of::<GameSettings>()) {
            return None;
        }
        let hud = (&raw const (*settings).hud_type).cast::<u8>().read();
        if hud != HudType::On as u8 && hud != HudType::Auto as u8 {
            return None;
        }
        let model = (&raw const (*menu).system_announce_view_model)
            .cast::<*mut FeSystemAnnounceViewModel>()
            .read();
        if !readable(model as usize, size_of::<FeSystemAnnounceViewModel>()) {
            return None;
        }
        let view = (&raw const (*model).view)
            .cast::<*const FeSystemAnnounceView>()
            .read();
        if !readable(view as usize, size_of::<FeSystemAnnounceView>())
            || (&raw const (*view).system_announce_view_model)
                .cast::<*mut FeSystemAnnounceViewModel>()
                .read()
                != model
            || (&raw const (*view).is_active).cast::<u8>().read() != 1
        {
            return None;
        }
        Some((model, (*model).notifications.len()))
    }
}
