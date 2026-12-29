//! The co-op link's way out: the partners in the session, and Steam's
//! messages to them (`ISteamNetworkingMessages`, the functions of the
//! game's own `steam_api64.dll`). What is sent and what is made of what
//! comes in is `codex_core::coop`'s business.
//!
//! Seamless Co-op keeps its players in the game's own session, and talks
//! through the same Steam interface: this module uses a channel of its own
//! and never closes a session with anyone.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use codex_core::coop::{About, Carrier, MESSAGE_MAX, Peer};
use codex_core::server::Hub;
use core::ffi::{CStr, c_void};
use eldenring::cs::{CSCamExt, CSCamera, CSSessionManager, GameDataMan, PlayerGameData, PlayerIns};
use fromsoftware_shared::FromStatic;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

use crate::game::log;

/// Frames between two looks at the session (about four a second).
const READ_EVERY: u64 = 15;
/// Between two steps of the link's thread.
const STEP: Duration = Duration::from_millis(125);
/// Ours alone among those who use Steam's messages in the game.
const CHANNEL: i32 = 0x5743;
/// `k_nSteamNetworkingSend_Reliable`.
const SURE: i32 = 8;
/// `k_nSteamNetworkingSend_AutoRestartBrokenSession`.
const RESTART: i32 = 32;
/// Messages fetched at once, and the most fetched in one step.
const FETCH: usize = 32;
const FETCHES: usize = 8;

/// Steam's `SteamNetworkingIdentity`: 136 bytes, filled by Steam's own
/// functions.
#[repr(C, align(8))]
struct Identity([u8; 136]);

/// The head of Steam's `SteamNetworkingMessage_t`; Steam makes and frees it.
#[repr(C)]
struct Message {
    data: *const u8,
    size: i32,
    connection: u32,
    from: Identity,
}

/// What `GetProcAddress` returns.
type Found = unsafe extern "system" fn() -> isize;
type Get = unsafe extern "C" fn() -> *mut c_void;
type SetId = unsafe extern "C" fn(*mut Identity, u64);
type GetId = unsafe extern "C" fn(*const Identity) -> u64;
type Send = unsafe extern "C" fn(*mut c_void, *const Identity, *const c_void, u32, i32, i32) -> i32;
type Receive = unsafe extern "C" fn(*mut c_void, i32, *mut *mut Message, i32) -> i32;
type Release = unsafe extern "C" fn(*mut Message);

struct Steam {
    get: Get,
    set_id: SetId,
    get_id: GetId,
    send: Send,
    receive: Receive,
    release: Release,
}

impl Steam {
    fn find() -> Result<Steam, &'static str> {
        let name: Vec<u16> = "steam_api64.dll\0".encode_utf16().collect();
        // SAFETY: a name that ends in zero; the module is only looked up.
        let module = unsafe { GetModuleHandleW(name.as_ptr()) };
        if module.is_null() {
            return Err("Steam's functions are not in the game");
        }
        let find = |name: &CStr| {
            // SAFETY: a loaded module and a name that ends in zero.
            unsafe { GetProcAddress(module, name.as_ptr().cast()) }
                .ok_or("this Steam version has no messages between players")
        };
        // SAFETY: Steam's flat functions, which take and return what the
        // types above say (steam_api_flat.h).
        unsafe {
            Ok(Steam {
                get: std::mem::transmute::<Found, Get>(find(
                    c"SteamAPI_SteamNetworkingMessages_SteamAPI_v002",
                )?),
                set_id: std::mem::transmute::<Found, SetId>(find(
                    c"SteamAPI_SteamNetworkingIdentity_SetSteamID64",
                )?),
                get_id: std::mem::transmute::<Found, GetId>(find(
                    c"SteamAPI_SteamNetworkingIdentity_GetSteamID64",
                )?),
                send: std::mem::transmute::<Found, Send>(find(
                    c"SteamAPI_ISteamNetworkingMessages_SendMessageToUser",
                )?),
                receive: std::mem::transmute::<Found, Receive>(find(
                    c"SteamAPI_ISteamNetworkingMessages_ReceiveMessagesOnChannel",
                )?),
                release: std::mem::transmute::<Found, Release>(find(
                    c"SteamAPI_SteamNetworkingMessage_t_Release",
                )?),
            })
        }
    }

    /// The interface; none while Steam is not ready.
    fn messages(&self) -> Option<*mut c_void> {
        // SAFETY: takes nothing, returns the interface or null.
        Some(unsafe { (self.get)() }).filter(|p| !p.is_null())
    }
}

/// One step's carrier: Steam, and who is in the session.
struct Post<'a>(&'a Steam, &'a [Peer]);

impl Carrier for Post<'_> {
    fn peers(&mut self) -> Vec<Peer> {
        self.1.to_vec()
    }

    fn send(&mut self, to: u64, bytes: &[u8], sure: bool) {
        let Some(me) = self.0.messages() else {
            return;
        };
        let mut id = Identity([0; 136]);
        // SAFETY: an identity of Steam's size, filled by Steam; the bytes
        // are copied before the call returns. Sending to someone also
        // accepts what they send.
        unsafe {
            (self.0.set_id)(&mut id, to);
            let how = RESTART | if sure { SURE } else { 0 };
            (self.0.send)(
                me,
                &id,
                bytes.as_ptr().cast(),
                bytes.len() as u32,
                how,
                CHANNEL,
            );
        }
    }

    fn receive(&mut self) -> Vec<(u64, Vec<u8>)> {
        let mut came = Vec::new();
        let Some(me) = self.0.messages() else {
            return came;
        };
        for _ in 0..FETCHES {
            let mut list = [std::ptr::null_mut::<Message>(); FETCH];
            // SAFETY: room for as many pointers as asked for.
            let n = unsafe { (self.0.receive)(me, CHANNEL, list.as_mut_ptr(), FETCH as i32) };
            let n = n.clamp(0, FETCH as i32) as usize;
            for &m in list[..n].iter().filter(|m| !m.is_null()) {
                // SAFETY: Steam's message, ours until released; `size`
                // bytes at `data`.
                unsafe {
                    let (data, size) = ((*m).data, (*m).size);
                    if !data.is_null() && (1..=MESSAGE_MAX as i32).contains(&size) {
                        let bytes = std::slice::from_raw_parts(data, size as usize).to_vec();
                        came.push(((self.0.get_id)(&(*m).from), bytes));
                    }
                    (self.0.release)(m);
                }
            }
            if n < FETCH {
                break;
            }
        }
        came
    }
}

/// A character of the player's own side: the host or a summoned helper.
/// Read raw: the game may hold a value the enums lack, and only what is
/// surely a partner counts.
fn own_side(data: &PlayerGameData) -> bool {
    // SAFETY: plain numbers of the sizes the enums are declared with.
    let (kind, role) = unsafe {
        (
            (&raw const data.chr_type).cast::<i32>().read(),
            (&raw const data.multiplay_role).cast::<u8>().read(),
        )
    };
    matches!(kind, 0 | 1) && matches!(role, 0 | 1)
}

/// The others in the session. Empty without one, and when the player is
/// the invader.
fn peers() -> Vec<Peer> {
    // SAFETY: the game's own objects, read on its frame thread.
    let (Ok(session), Ok(data)) = (unsafe { CSSessionManager::instance() }, unsafe {
        GameDataMan::instance()
    }) else {
        return Vec::new();
    };
    let own = own_side(&data.main_player_game_data);
    (session.players.iter())
        .filter(|p| !p.is_local_player && p.base.steam_id != 0)
        .map(|p| Peer {
            id: p.base.steam_id,
            friend: own
                && match usize::try_from(p.game_data_index) {
                    Ok(n) => data.player_game_data_list.get(n).is_some_and(own_side),
                    Err(_) => p.is_host,
                },
        })
        .collect()
}

/// What the frame task saw last, for the link's thread.
#[derive(Default)]
struct Seen {
    peers: Vec<Peer>,
    name: String,
    about: About,
    /// Where the player looks: degrees from north, east 90.
    heading: Option<f32>,
}

/// The camera's direction on the ground, as degrees on the map.
fn heading() -> Option<f32> {
    // SAFETY: on the game's own frame task.
    let f = unsafe { CSCamera::instance() }.ok()?.pers_cam_1.forward();
    let deg = f.0.atan2(f.2).to_degrees();
    (deg.is_finite() && f.0.hypot(f.2) > 0.01).then(|| deg.round())
}

pub struct Coop {
    seen: Option<Arc<Mutex<Seen>>>,
    /// (others, partners among them), when last logged.
    logged: (usize, usize),
}

impl Coop {
    pub fn new(hub: &Arc<Hub>) -> Self {
        let seen = match Steam::find() {
            Ok(steam) => Self::start(hub.clone(), steam),
            Err(e) => Err(e.to_string()),
        };
        match &seen {
            Ok(_) => log("coop: Steam's messages between players found"),
            Err(e) => log(&format!("coop: {e}: partners are not shown")),
        }
        hub.set_coop_ready(seen.is_ok());
        Coop {
            seen: seen.ok(),
            logged: (0, 0),
        }
    }

    /// The link's own thread: routes and trails are read and sent there,
    /// never on the game's frame.
    fn start(hub: Arc<Hub>, steam: Steam) -> Result<Arc<Mutex<Seen>>, String> {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let shared = seen.clone();
        std::thread::Builder::new()
            .name("codex-coop".into())
            .spawn(move || {
                let mut panics = 0;
                while panics < 3 {
                    std::thread::sleep(STEP);
                    let Ok((peers, name, about, heading)) = (shared.lock())
                        .map(|s| (s.peers.clone(), s.name.clone(), s.about, s.heading))
                    else {
                        return;
                    };
                    if peers.is_empty() && !hub.coop_met() {
                        continue;
                    }
                    let step = || {
                        let mut post = Post(&steam, &peers);
                        hub.coop_step(&mut post, &name, about, heading, crate::game::now_ms());
                    };
                    if catch_unwind(AssertUnwindSafe(step)).is_err() {
                        panics += 1;
                        log("coop: a step crashed (caught)");
                    }
                }
            })
            .map_err(|e| format!("no thread for it ({e})"))?;
        Ok(seen)
    }

    /// Once a frame while the player is in the world.
    pub fn frame(&mut self, player: &PlayerIns, frame: u64) {
        if frame.is_multiple_of(READ_EVERY) {
            // SAFETY: as in `character::name`.
            let level = unsafe { player.player_game_data.as_ref() }.level;
            let data = &player.chr_ins.modules.data;
            let health =
                (data.max_hp > 0).then(|| (data.hp.max(0) * 100 / data.max_hp).min(100) as u8);
            let name = crate::character::name(player).unwrap_or_default();
            let about = About {
                level: Some(level),
                health,
            };
            self.saw(peers(), name, about);
        }
    }

    fn saw(&mut self, peers: Vec<Peer>, name: String, about: About) {
        let now = (peers.len(), peers.iter().filter(|p| p.friend).count());
        if now != self.logged {
            self.logged = now;
            log(&format!(
                "coop: {} others in the session, {} partners",
                now.0, now.1
            ));
        }
        if let Some(Ok(mut s)) = self.seen.as_ref().map(|s| s.try_lock()) {
            *s = Seen {
                peers,
                name,
                about,
                heading: heading(),
            };
        }
    }
}
