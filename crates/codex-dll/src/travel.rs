//! Travel to a lit Site of Grace, asked for on the page.
//!
//! The game's map, when a grace is chosen and confirmed, calls one small
//! function of the Lua event manager with the grace's entity id
//! (`BonfireWarpParam.bonfireEntityId`): it runs the game's own
//! `Lua_Warp`, which fades out, sets the map move and the place to
//! arrive at, and saves as any travel does. This module calls the same
//! function with the same argument, on the game's frame thread, after
//! the same checks:
//!
//! - the grace is lit (its event flag, as the map asks);
//! - the game's "can travel" check: no special effect with state 278 on
//!   the character (the map's own check; the game puts such effects on
//!   the character where travel is forbidden, in multiplayer and while
//!   enemies fight it);
//! - and the mod's own, stricter than the game: a character in the
//!   world, alive, the game's normal HUD, a rest at a grace or the
//!   game's map open (no other menu, no cutscene), nobody else in the
//!   world or the session.
//!
//! The function is found by its code bytes once at the start, behind
//! the version gate; if it is not there exactly once, nothing is ever
//! called and the page shows no button. Requests come from the server's
//! threads and wait for the frame task's answer.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use codex_core::server::Hub;
use codex_core::tracker::{Position, Status};
use codex_core::travel::{
    Facts, GameBlock, GraceFacts, Now, Refusal, Started, Traveller, decide, grace_entity,
};
use eldenring::cs::{
    BonfireWarpParam, CSEventFlagMan, CSFeManImp, CSLuaEventManImp, CSMenuManImp, CSSessionManager,
    EventWorldType, GameMan, LobbyState, PlayerIns, SoloParamRepository, SpEffectParam,
};
use fromsoftware_shared::FromStatic;
use serde::Serialize;

use crate::game::log;

/// The state a special effect gives the character when it forbids
/// travel: what the game's map asks for.
const STATE_NO_TRAVEL: u16 = 278;
/// An effect entry with one of these bits is not counted (the game's
/// own walk over the list skips them: being removed, not yet applied).
const ENTRY_SKIP: u32 = 0x800c_0003;
/// Where an effect entry keeps those bits.
const ENTRY_FLAGS: usize = 0x60;

/// The start of the function the map's confirmation calls: `(Lua event
/// manager, &grace entity)`. The compiler made the same start for its
/// sister functions (other Lua events), so the pattern runs on to the
/// place where this one names its event, and the name is checked.
const LUA_WARP: &str = "40 55 56 57 41 56 41 57 48 8d ac 24 30 fb ff ff 48 81 ec d0 05 00 00 \
                        48 c7 44 24 20 fe ff ff ff 48 89 9c 24 10 06 00 00 48 8b 05 ?? ?? ?? ?? \
                        48 33 c4 48 89 85 c0 04 00 00 4c 8b f2 48 8b d9 48 83 79 08 00 0f 84 \
                        ?? ?? ?? ?? 48 8b 05 ?? ?? ?? ?? 48 85 c0 75 2e 48 8d 0d ?? ?? ?? ?? e8 \
                        ?? ?? ?? ?? 4c 8b c8 4c 8d 05 ?? ?? ?? ?? ba b4 00 00 00 48 8d 0d ?? ?? \
                        ?? ?? e8 ?? ?? ?? ?? 48 8b 05 ?? ?? ?? ?? 48 8b 78 10 48 8b 70 18 48 8b \
                        43 08 48 8d 15 ?? ?? ?? ?? 48 8b 48 08 e8";
/// Where the event name's relative address is in the pattern, and where
/// the instruction after it begins.
const NAME_REL: usize = 0x93;
const NAME_NEXT: usize = 0x97;
const EVENT_NAME: &[u8] = b"Lua_Warp\0";

type LuaWarpFn = unsafe extern "C" fn(*mut CSLuaEventManImp, *const i32);

static LUA_WARP_FN: OnceLock<Result<usize, String>> = OnceLock::new();

/// Finds the function among the pattern's matches: the one that names
/// the event `Lua_Warp`.
fn find() -> Result<usize, String> {
    let pattern = crate::fx::parse(LUA_WARP);
    let mut found = Vec::new();
    for s in crate::fx::code()? {
        for i in crate::fx::scan(s, &pattern, 64) {
            let at = &s[i..];
            let Some(d) = at
                .get(NAME_REL..NAME_REL + 4)
                .map(|b| i32::from_le_bytes(b.try_into().unwrap_or_default()))
            else {
                continue;
            };
            let Some(name) = (at.as_ptr() as usize + NAME_NEXT).checked_add_signed(d as isize)
            else {
                continue;
            };
            if !crate::texts::readable(name, EVENT_NAME.len()) {
                continue;
            }
            // SAFETY: just found readable.
            let bytes = unsafe { std::slice::from_raw_parts(name as *const u8, EVENT_NAME.len()) };
            if bytes == EVENT_NAME {
                found.push(at.as_ptr() as usize);
            }
        }
    }
    match found.as_slice() {
        [f] => Ok(*f),
        [] => Err("the travel function: not found".into()),
        more => Err(format!("the travel function: found {} times", more.len())),
    }
}

/// Looks for the game's travel function (once; about 0.1 s, so not on
/// the game's thread). Says whether it was found.
pub fn resolve() -> Result<(), String> {
    LUA_WARP_FN
        .get_or_init(|| {
            catch_unwind(find)
                .unwrap_or_else(|_| Err("looking for the travel function failed".into()))
        })
        .as_ref()
        .map(|_| ())
        .map_err(String::clone)
}

/// The text file with the menus' sentences (the map's among them).
const MENU_TEXTS: u32 = 204;

/// The game's sentences against travel, by text id (`None` inside: not
/// looked for yet or not found; the mod's own words are used then).
static TEXTS: OnceLock<HashMap<i32, String>> = OnceLock::new();

/// Reads the game's sentences on a thread of its own (every text file
/// is looked through once) and logs them.
fn read_texts() {
    std::thread::spawn(|| {
        let ids: Vec<i32> = (211001..=211010).collect();
        let found = catch_unwind(|| crate::texts::find(&ids))
            .unwrap_or_else(|_| Err("reading the texts failed".into()));
        let mut map = HashMap::new();
        match found {
            Ok(texts) => {
                // Other text files use the same numbers for other things
                // (item names): only the menu's file counts.
                for (_, id, text) in texts.into_iter().filter(|t| t.0 == MENU_TEXTS) {
                    log(&format!("travel: the game's text {id}: {text:?}"));
                    if !text.trim().is_empty() {
                        map.insert(id, text);
                    }
                }
            }
            Err(e) => log(&format!("travel: the game's texts were not read ({e})")),
        }
        let _ = TEXTS.set(map);
    });
}

fn game_text(effect: i32) -> Option<String> {
    TEXTS.get()?.get(&GameBlock::text_id(effect)).cloned()
}

struct Job {
    grace: u32,
    reply: mpsc::Sender<Result<Started, Refusal>>,
}

/// Where the server's threads leave a request for the frame task.
#[derive(Default)]
pub struct Port {
    job: Mutex<Option<Job>>,
}

/// How long a request waits for the game's frame (a frame is 16 ms; a
/// loading screen still runs the frame task).
const ANSWER_WAIT: Duration = Duration::from_secs(3);

impl Traveller for Port {
    fn travel(&self, grace_flag: u32) -> Result<Started, Refusal> {
        let (tx, rx) = mpsc::channel();
        match self.job.lock() {
            Ok(mut j) => {
                // One at a time: a second request while the first waits
                // for its frame is told so.
                if j.is_some() {
                    return Err(Refusal::Travelling);
                }
                *j = Some(Job {
                    grace: grace_flag,
                    reply: tx,
                });
            }
            Err(_) => return Err(Refusal::NoAnswer),
        }
        match rx.recv_timeout(ANSWER_WAIT) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                // Not picked up: take it back, so it is not done later
                // when nobody waits for it any more.
                if let Ok(mut j) = self.job.lock() {
                    *j = None;
                }
                Err(Refusal::NoAnswer)
            }
        }
    }
}

/// A travel the game was asked for, until the character has arrived.
struct Under {
    started: Started,
    frames: u32,
    /// The character has left the world (the loading screen).
    left: bool,
}

/// The last travel, for the test runs (`/api/traveltest`).
#[derive(Clone, Debug, Default, Serialize)]
struct Report {
    asked: u32,
    refused: u32,
    grace: Option<u32>,
    entity: Option<u32>,
    /// `asked`, `loading`, `arrived`, `not started` (the game did not
    /// leave the world), `not arrived`.
    state: &'static str,
    frames: u32,
    /// Test runs only: what the game shows right now.
    #[cfg(feature = "game-tests")]
    #[serde(skip_serializing_if = "Option::is_none")]
    seen: Option<Seen>,
}

/// Test runs only (`TEST_FLAG`): the states the travel checks read.
#[cfg(feature = "game-tests")]
#[derive(Clone, Debug, Default, Serialize)]
struct Seen {
    frame: u64,
    hud: Option<u8>,
    resting: bool,
    lua_flags: u32,
    /// A menu window is open.
    popup: bool,
    /// The game's map is open.
    map: bool,
    /// The game's flag "the map may be shown".
    map_allowed: bool,
}

#[cfg(feature = "game-tests")]
/// Test runs only: with this file next to the DLL the frame task takes
/// commands from `TEST_COMMANDS` (one a line: `interact`, `escape`,
/// `light <flag>`: lights a grace in the run's copy of the test save,
/// `warp <grace row>`: the debug warp there, which rests nowhere) and
/// reports what it sees.
pub const TEST_FLAG: &str = "wayfarers_codex_travel_test.enable";
#[cfg(feature = "game-tests")]
const TEST_COMMANDS: &str = "wayfarers_codex_travel_cmd.txt";

/// Frames a travel may take to leave the world, and to arrive.
const LEAVE_FRAMES: u32 = 60 * 20;
const ARRIVE_FRAMES: u32 = 60 * 120;
/// The general "can travel now" is read this often (frames).
const NOW_EVERY: u64 = 20;

/// The frame task's side.
pub struct Travel {
    port: Arc<Port>,
    under: Option<Under>,
    report: Report,
    told: bool,
    #[cfg(feature = "game-tests")]
    /// Test runs only: the folder of the command file.
    test: Option<std::path::PathBuf>,
    #[cfg(feature = "game-tests")]
    /// Test runs only: a `face` command not yet carried out.
    face: Option<f32>,
    /// The last general answer given to the hub (logged when it changes).
    last_now: Option<Option<&'static str>>,
}

impl Travel {
    /// Looks for the game's function and tells the hub whether travel is
    /// offered. Called once at the start, past the version gate.
    pub fn start(hub: &Hub) -> Travel {
        let port = Arc::new(Port::default());
        let found = resolve();
        match &found {
            Ok(()) => log("travel: the game's travel function was found (Travel here offered)"),
            Err(e) => log(&format!("travel: not offered ({e})")),
        }
        hub.set_travel(
            found.map_err(|e| format!("not found in this game version ({e})")),
            Some(port.clone()),
        );
        Travel {
            port,
            under: None,
            report: Report::default(),
            told: false,
            #[cfg(feature = "game-tests")]
            test: crate::game::dll_dir()
                .filter(|d| d.join(TEST_FLAG).exists())
                .cloned(),
            #[cfg(feature = "game-tests")]
            face: None,
            last_now: None,
        }
    }

    #[cfg(feature = "game-tests")]
    /// Test runs only: the way a `face` command asks the character (and
    /// the camera behind it) to look, in radians clockwise from north.
    pub fn take_face(&mut self) -> Option<f32> {
        self.face.take()
    }

    #[cfg(feature = "walk-trial-guard")]
    pub fn set_face(&mut self, yaw: f32) {
        self.face = Some(yaw);
    }

    fn take_job(&self) -> Option<Job> {
        self.port.job.try_lock().ok()?.take()
    }

    /// A frame without a character in the world (title, loading).
    pub fn no_player(&mut self, hub: &Hub, frame: u64) {
        if let Some(job) = self.take_job() {
            self.report.refused += 1;
            let _ = job.reply.send(Err(Refusal::NotInWorld));
        }
        self.track(hub, false);
        if frame.is_multiple_of(NOW_EVERY) {
            self.tell_now(hub, Some(Refusal::NotInWorld));
        }
    }

    /// A frame with the character in the world.
    pub fn frame(
        &mut self,
        hub: &Hub,
        position: &Position,
        player: &PlayerIns,
        normal_play: bool,
        frame: u64,
    ) {
        let in_world = matches!(position.status, Status::Tracking | Status::Unmapped);
        self.track(hub, in_world);
        if !self.told {
            self.told = true;
            read_texts();
            log_tables();
        }
        #[cfg(feature = "game-tests")]
        if self.test.is_some() && frame.is_multiple_of(15) {
            self.test_step(hub, frame);
        }
        let job = self.take_job();
        // At once after a loading screen or a travel, so the page's
        // button is not left disabled for a third of a second.
        let stale = matches!(self.last_now, Some(Some("not_in_world" | "travelling")));
        let tell = stale || frame.is_multiple_of(NOW_EVERY);
        if job.is_none() && !tell {
            return;
        }
        let mut facts = Facts {
            in_world,
            dead: player.chr_ins.modules.data.hp <= 0,
            travelling: self.under.is_some(),
            normal_play,
            resting: resting(),
            map_open: !normal_play && map_open(),
            multiplayer: multiplayer(),
            fighting: fighting(),
            grace: None,
            blocking: blocking(player),
        };
        if tell {
            self.tell_now(hub, decide(&facts, game_text).err());
        }
        let Some(job) = job else { return };
        self.report.asked += 1;
        let entity = grace_row(job.grace);
        facts.grace = Some(GraceFacts {
            known: entity.is_some(),
            lit: lit(job.grace),
        });
        let answer = decide(&facts, game_text).and_then(|()| {
            let entity = entity.ok_or(Refusal::UnknownGrace)?;
            call(entity)?;
            Ok(Started {
                grace: job.grace,
                entity,
            })
        });
        match &answer {
            Ok(s) => {
                log(&format!(
                    "travel: asked the game for the grace {} (entity {}) from {} at {:?}",
                    s.grace, s.entity, position.frame, position.local
                ));
                self.under = Some(Under {
                    started: *s,
                    frames: 0,
                    left: false,
                });
                self.report.grace = Some(s.grace);
                self.report.entity = Some(s.entity);
                self.report.state = "asked";
                self.report.frames = 0;
            }
            Err(r) => {
                self.report.refused += 1;
                log(&format!(
                    "travel: to the grace {} refused: {} (effects {:?})",
                    job.grace,
                    r.message(),
                    facts.blocking
                ));
            }
        }
        self.publish(hub);
        let _ = job.reply.send(answer);
    }

    /// Follows a travel under way: the loading screen, the arrival.
    fn track(&mut self, hub: &Hub, in_world: bool) {
        let Some(u) = self.under.as_mut() else { return };
        u.frames += 1;
        let before = self.report.state;
        if !in_world && !u.left {
            u.left = true;
            self.report.state = "loading";
        }
        let end = if u.left && in_world {
            Some("arrived")
        } else if !u.left && u.frames >= LEAVE_FRAMES {
            Some("not started")
        } else if u.frames >= ARRIVE_FRAMES {
            Some("not arrived")
        } else {
            None
        };
        self.report.frames = u.frames;
        if let Some(state) = end {
            log(&format!(
                "travel: to the grace {} (entity {}): {state} after {} frames",
                u.started.grace, u.started.entity, u.frames
            ));
            self.report.state = state;
            self.under = None;
        }
        if self.report.state != before {
            self.publish(hub);
        }
    }

    #[cfg(feature = "game-tests")]
    /// Test runs only: the commands, and what the game shows.
    fn test_step(&mut self, hub: &Hub, frame: u64) {
        let Some(dir) = self.test.clone() else { return };
        let file = dir.join(TEST_COMMANDS);
        if let Ok(text) = std::fs::read_to_string(&file) {
            let _ = std::fs::remove_file(&file);
            for line in text.lines() {
                let mut w = line.split_whitespace();
                match (w.next(), w.next().and_then(|n| n.parse::<u32>().ok())) {
                    (Some("interact"), _) => {
                        std::thread::spawn(crate::autoload::press_interact);
                    }
                    // A key held for a while (`hold <vk> <ms>`): turns
                    // the character round to a grace behind it (stage 60).
                    (Some("hold"), Some(vk)) => {
                        let ms = w.next().and_then(|n| n.parse().ok()).unwrap_or(250);
                        std::thread::spawn(move || crate::autoload::hold(vk as u16, ms));
                    }
                    // The camera for a screenshot, or a grace to sit
                    // at (`face <degrees>`, clockwise from north).
                    (Some("face"), Some(deg)) => {
                        self.face = Some((deg as f32).to_radians());
                    }
                    // Day or night for a screenshot (`time <hour>`; in
                    // memory: the run's save is a copy).
                    (Some("time"), Some(h)) if h < 24 => {
                        if let Ok(t) = unsafe { eldenring::cs::WorldAreaTime::instance_mut() } {
                            t.clock.date.set_hours(h as u8);
                            t.clock.date.set_minutes(0);
                        }
                    }
                    (Some("escape"), _) => {
                        std::thread::spawn(|| crate::autoload::press(crate::autoload::VK_ESCAPE));
                    }
                    // The debug warp to a grace's block (stage 50c): in
                    // a dungeon without resting, so the respawn stays at
                    // the last grace (the death test's respawn outside).
                    (Some("warp"), Some(row)) => {
                        crate::warp::request(row, 0);
                    }
                    (Some("light"), Some(flag)) => {
                        if let Ok(m) = unsafe { CSEventFlagMan::instance_mut() } {
                            m.virtual_memory_flag.set_flag(flag, true);
                        }
                    }
                    _ => {}
                }
                log(&format!("travel test: {line}"));
            }
        }
        let seen = Seen {
            frame,
            hud: crate::guide::hud_state(),
            resting: resting(),
            lua_flags: unsafe { CSLuaEventManImp::instance() }.map_or(0, |m| unsafe {
                (&m.lua_event_proxy.control_flags as *const _ as *const u32).read()
            }),
            popup: unsafe { eldenring::cs::CSMenuManImp::instance() }
                .is_ok_and(|m| m.popup_menu.is_some()),
            map: map_open(),
            map_allowed: lit(62000),
        };
        self.report.seen = Some(seen);
        self.publish(hub);
    }

    /// The report of a test run; a release makes none.
    #[cfg(not(feature = "game-tests"))]
    fn publish(&self, _hub: &Hub) {}

    #[cfg(feature = "game-tests")]
    fn publish(&self, hub: &Hub) {
        hub.set_report(
            "traveltest",
            serde_json::to_string_pretty(&self.report).unwrap_or_default(),
        );
    }

    fn tell_now(&mut self, hub: &Hub, refusal: Option<Refusal>) {
        let code = refusal.as_ref().map(Refusal::code);
        if hub.try_set_travel_now(Now {
            refusal: refusal.clone(),
        }) && self.last_now != Some(code)
        {
            self.last_now = Some(code);
            log(&match &refusal {
                None => "travel: possible now".to_string(),
                Some(r) => format!("travel: not possible now: {}", r.message()),
            });
        }
    }
}

/// The entity of the grace with this lit flag, from the game's table.
fn grace_row(flag: u32) -> Option<u32> {
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    grace_entity(
        repo.rows::<BonfireWarpParam>()
            .map(|(_, r)| (r.eventflag_id(), r.bonfire_entity_id())),
        flag,
    )
}

fn lit(flag: u32) -> bool {
    unsafe { CSEventFlagMan::instance() }.is_ok_and(|m| m.virtual_memory_flag.get_flag(flag))
}

/// Whether Seamless Co-op is loaded: its players ride in company too.
pub(crate) fn seamless() -> bool {
    let name: Vec<u16> = "ersc.dll\0".encode_utf16().collect();
    // SAFETY: a name that ends in zero; the module is only looked up.
    !unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(name.as_ptr()) }.is_null()
}

/// Others in the world or the session: a co-op partner, an invader, an
/// NPC summon, another player's world, a session being made or joined
/// (Seamless Co-op's too). When it cannot be told: yes.
pub(crate) fn multiplayer() -> bool {
    let Ok(game) = (unsafe { GameMan::instance() }) else {
        return true;
    };
    if game.event_world_type == EventWorldType::Remote
        || game.party_member_info.all_players_count > 1
    {
        return true;
    }
    match unsafe { CSSessionManager::instance() } {
        // Read raw: the game may hold a value the enum lacks.
        Ok(s) => {
            let state = unsafe { (&s.lobby_state as *const LobbyState as *const u32).read() };
            state != LobbyState::None as u32
        }
        Err(_) => true,
    }
}

/// The character sits at a Site of Grace: the game's own flag, set
/// while the sitting animation loops (the grace's menu is open then).
/// Travel is asked for as from the normal HUD: the game's travel ends
/// the rest and the loading screen the grace's menu, and the character
/// arrives standing (tried in the game). The map's confirmation also
/// sets a "close" flag in the menus' data; that flag is the open map's
/// to take, and without the map open it stays set after the travel, so
/// the mod leaves it alone.
fn resting() -> bool {
    unsafe { CSLuaEventManImp::instance() }.is_ok_and(|m| {
        m.lua_event_proxy
            .control_flags
            .bonfire_sitting_loop_active()
    })
}

/// Where the menus keep the map's data, and where that data names the
/// open map screen: the screen enters itself there when it is made and
/// takes itself out when it is closed (game version 2.7.2).
const MENU_MAP_DATA: usize = 0x250;
const MAP_DATA_SCREEN: usize = 0x8;
/// The map screen's class, as the game's type information names it.
const MAP_SCREEN: &[u8] = b".?AVWorldMapDialog@CS@@\0";

/// The game's own map is open. Travel is asked for as from the normal
/// HUD: the map's confirmation makes the same call while the map is
/// still open. False when anything is not as expected, so another menu
/// is never taken for the map.
fn map_open() -> bool {
    let menu = unsafe { CSMenuManImp::instance() }
        .ok()
        .and_then(|m| m.popup_menu);
    menu.is_some_and(|m| {
        pointer(m.as_ptr() as usize + MENU_MAP_DATA)
            .and_then(|data| pointer(data + MAP_DATA_SCREEN))
            .is_some_and(|screen| is_class(screen, MAP_SCREEN))
    })
}

/// The pointer at `at`; `None` when it cannot be read or is null.
fn pointer(at: usize) -> Option<usize> {
    // SAFETY: just found readable.
    (at.is_multiple_of(8) && crate::texts::readable(at, 8))
        .then(|| unsafe { (at as *const usize).read() })
        .filter(|&p| p != 0)
}

/// Whether the object at `at` is of the class `name`, by the type
/// information the compiler leaves in front of a class's function table.
fn is_class(at: usize, name: &[u8]) -> bool {
    let u32_at = |p: usize| {
        // SAFETY: just found readable.
        crate::texts::readable(p, 4).then(|| unsafe { (p as *const u32).read_unaligned() } as usize)
    };
    let found = || {
        let info = pointer(pointer(at)?.checked_sub(8)?)?;
        // The record knows its own place in the program, and so the
        // program's start.
        let base = info.checked_sub(u32_at(info + 0x14)?)?;
        let text = base + u32_at(info + 0xc)? + 0x10;
        // SAFETY: just found readable.
        crate::texts::readable(text, name.len())
            .then(|| unsafe { std::slice::from_raw_parts(text as *const u8, name.len()) } == name)
    };
    found().unwrap_or(false)
}

/// An enemy's or a boss's health bar is on the screen (the HUD's own
/// values; a bar shows for a while after a hit, and on a locked-on
/// target). Stands in for the game's "enemies fight you", which closes
/// its map and which the mod cannot read.
fn fighting() -> bool {
    let Ok(fe) = (unsafe { CSFeManImp::instance() }) else {
        return false;
    };
    let v = &fe.frontend_values;
    v.enemy_chr_tag_data
        .iter()
        .chain(v.boss_list_tag_data.iter())
        .any(|t| t.is_visible && !t.field_ins_handle.is_empty())
}

/// The character's special effects that forbid travel, by their ids.
fn blocking(player: &PlayerIns) -> Vec<i32> {
    effects(player, STATE_NO_TRAVEL).collect()
}

/// The character's special effects that give `state`, by their ids: the
/// game's own walk over the list (`has an effect with state`), which leaves
/// out those on their way in or out.
pub(crate) fn effects(player: &PlayerIns, state: u16) -> impl Iterator<Item = i32> {
    let entries = player.chr_ins.special_effect.entries().take(4096);
    entries
        .filter(move |&e| {
            // SAFETY: the entry is the game's, 0x78 bytes long.
            let flags = unsafe {
                (e as *const _ as *const u8)
                    .add(ENTRY_FLAGS)
                    .cast::<u32>()
                    .read_unaligned()
            };
            // SAFETY: the game's param row, kept while the params are.
            let info = (e.param_data).map_or(0, |p| unsafe { p.as_ref() }.state_info());
            counts(flags, info, state)
        })
        .map(|e| e.param_id)
}

/// Whether an entry with these flags and this state gives `wanted`.
fn counts(flags: u32, state: u16, wanted: u16) -> bool {
    flags & ENTRY_SKIP == 0 && state == wanted
}

/// Asks the game for the travel, as its map does.
fn call(entity: u32) -> Result<(), Refusal> {
    let not_offered = |why: &str| Refusal::NotOffered(why.to_string());
    let f = match LUA_WARP_FN.get() {
        Some(Ok(f)) => *f,
        Some(Err(e)) => return Err(Refusal::NotOffered(e.clone())),
        None => return Err(not_offered("the travel function was not looked for")),
    };
    let man = unsafe { CSLuaEventManImp::instance_mut() }
        .map_err(|_| not_offered("the game's event manager is not there"))?;
    let id = i32::try_from(entity).map_err(|_| Refusal::UnknownGrace)?;
    // SAFETY: the call the map's confirmation makes, with its arguments,
    // on the game's frame thread; the function was found by its bytes
    // and the event name it uses.
    unsafe {
        let f = std::mem::transmute::<usize, LuaWarpFn>(f);
        f(man, &id);
    }
    Ok(())
}

/// Logs what the game's tables say about travel (once a run): the
/// graces and their entities, the effects that forbid travel.
fn log_tables() {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Ok(repo) = (unsafe { SoloParamRepository::instance() }) else {
            return;
        };
        let rows: Vec<(u32, u32, u32)> = repo
            .rows::<BonfireWarpParam>()
            .map(|(id, r)| (id, r.eventflag_id(), r.bonfire_entity_id()))
            .collect();
        let no_entity = rows.iter().filter(|r| r.2 == 0 || r.2 == u32::MAX).count();
        let no_flag = rows.iter().filter(|r| r.1 == 0).count();
        let mut flags: Vec<u32> = rows.iter().map(|r| r.1).filter(|&f| f != 0).collect();
        flags.sort_unstable();
        let all = flags.len();
        flags.dedup();
        let lit_now = flags.iter().filter(|&&f| lit(f)).count();
        log(&format!(
            "travel: {} graces in the game's table, {no_entity} without an entity, {no_flag} without a flag, \
             {} flags used twice, {lit_now} lit",
            rows.len(),
            all - flags.len()
        ));
        let effects: Vec<u32> = repo
            .rows::<SpEffectParam>()
            .filter(|(_, r)| r.state_info() == STATE_NO_TRAVEL)
            .map(|(id, _)| id)
            .collect();
        log(&format!(
            "travel: special effects that forbid travel (state {STATE_NO_TRAVEL}): {effects:?}"
        ));
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_is_known_by_its_type_information() {
        // A made-up program: the type's name at 0x40 + 0x10, the record at
        // 0x80, the function table at 0xc0 with the record in front of it.
        let mut image = vec![0u64; 0x40];
        let base = image.as_mut_ptr() as usize;
        let put = |at: usize, bytes: &[u8]| {
            assert!(at + bytes.len() <= 0x200);
            // SAFETY: inside `image`.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), (base + at) as *mut u8, bytes.len())
            };
        };
        put(0x50, MAP_SCREEN);
        put(0x80 + 0xc, &0x40u32.to_le_bytes());
        put(0x80 + 0x14, &0x80u32.to_le_bytes());
        put(0xb8, &(base + 0x80).to_le_bytes());
        // The object: its first field is the function table.
        put(0x100, &(base + 0xc0).to_le_bytes());
        assert!(is_class(base + 0x100, MAP_SCREEN));
        assert!(!is_class(base + 0x100, b".?AVWorldMapFeatureDialog@CS@@\0"));
        // Nothing there, or nothing that can be read.
        assert!(!is_class(base + 0x140, MAP_SCREEN));
        assert!(!is_class(0x10, MAP_SCREEN));
        put(0xb8, &0x10usize.to_le_bytes());
        assert!(!is_class(base + 0x100, MAP_SCREEN));
        std::hint::black_box(&image);
    }

    #[test]
    fn an_effect_on_its_way_in_or_out_does_not_count() {
        assert!(counts(0, STATE_NO_TRAVEL, STATE_NO_TRAVEL));
        assert!(!counts(0, 0, STATE_NO_TRAVEL));
        for bit in [1, 2, 0x4_0000, 0x8_0000, 0x8000_0000] {
            assert!(!counts(bit, STATE_NO_TRAVEL, STATE_NO_TRAVEL));
        }
    }
}
