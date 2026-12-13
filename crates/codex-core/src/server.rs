//! The web server: serves the page, streams positions, stores routes and
//! markers, and lets paired phones and tablets in over the LAN.
//!
//! Routes:
//! - `GET /`, `/app.js`, ...: the page (`Asset` list).
//! - `GET /api/position`: the latest position as JSON.
//! - `GET /api/selftest`, `/api/tour`: the latest test report, if any (test
//!   runs only).
//! - `GET /api/game`: the game version check (`game_version::VersionCheck`).
//! - `GET /api/map`: whether the overworld map is built, building or
//!   failed, and the same for every map under `maps` (`overworld`,
//!   `underground`, `dlc`; the DLC's is `absent` without the DLC).
//! - `GET /map/<z>/<x>_<y>.jpg`: overworld map tiles from its folder;
//!   `GET /map/<map>/<z>/<x>_<y>.jpg`: tiles of the map named.
//! - `GET /api/path`: the walking path to the active route's next waypoint
//!   and whether the path graphs are built (`navigate::PathView`);
//!   `GET /api/path/plan?map=<map>&points=x,y;x,y;...`: paths between
//!   consecutive points (route planning).
//! - `GET /api/pickup`: the item pickup check's report (test runs).
//! - `GET /api/items`: whether the item list is built (`ItemsStatus`);
//!   `GET /api/items/list`: the list (`items.json` as the DLL built it);
//!   `GET /icons/<file>`: the icon sheets and their manifests from the
//!   data folder's `icons` folder (`items.json`, `items-64.png`), once
//!   built; `GET`/`PUT /api/items/settings`: the categories hidden on the
//!   map (`[items] hidden` in `config.toml`; `null` until chosen);
//!   `GET /api/items/picked`: the flags of the items picked up, once the
//!   game was read (`{"known": bool, "flags": [...]}`).
//! - `GET /api/details/item?t=<type>&id=<id>`: one item's details, name,
//!   texts and icon id, for any item (stage 36; [`ItemLookup`]);
//!   `GET /api/icon?id=<icon id>`: one item icon as a PNG.
//! - `GET /api/data`: routes, markers and the active route.
//! - `POST /api/routes` (new or imported route), `PUT /api/routes/<id>`,
//!   `DELETE /api/routes/<id>`, `GET /api/routes/<id>/export`,
//!   `POST /api/routes/<id>/progress`, `POST /api/active`.
//! - `POST /api/markers`, `PUT /api/markers/<id>`, `DELETE /api/markers/<id>`.
//! - `GET /events`: Server-Sent Events: `position` per update, at most
//!   `MAX_RATE_HZ` per second, `data` whenever routes, markers or progress
//!   change (the page then reloads `/api/data`), `path` with the new
//!   `/api/path` whenever the path or the graphs' status change, `lan` when
//!   the LAN state changed (this PC only), `items` with the item list's
//!   status when it changes, `picked` with the picked-up flags
//!   (`{"all": [...]}` first, then `{"add": [...], "remove": [...]}`),
//!   `guide` when the in-game guide's settings or suggestion change,
//!   `explored` with the explored map (`{"all": <as /api/explored>}`
//!   first and after a character switch, then `{"add": {map: [cells]}}`),
//!   and `bye` before a device is cut off.
//! - `GET /api/explored`: the explored map of the character in the game
//!   (`explored`), `PUT /api/explored` `{"record": bool}` switches its
//!   recording (`[explored] record` in `config.toml`), `DELETE` forgets it.
//! - The logbook (`docs/logbook-api.md`, [`crate::logbook`]): `GET
//!   /api/logbook` (the overview of the character in the game, also sent
//!   on the event stream as `logbook` when it changes, at most once a
//!   second), `GET /api/logbook/events?kinds=&from=&limit=`, `GET
//!   /api/logbook/trail?map=&since=`, `POST /api/logbook/settings`
//!   `{record, trail, journey}` and `POST /api/logbook/forget` `{what}`.
//! - `GET /api/travel`: whether travel to a Site of Grace is offered (the
//!   game's travel function was found), shown (`[travel] button` in
//!   `config.toml`) and possible right now, with the reason if not
//!   (`travel::TravelView`); `POST /api/travel` `{"grace": <lit flag>}`
//!   asks the game for the travel (`travel::TravelAnswer`; 409 with the
//!   reason when the game says no); `PUT /api/travel` `{"button": bool}`.
//! - `GET /api/guide`: the in-game guide's settings, the next waypoint as
//!   the guide sees it (with the grace to fast travel to, if any) and how
//!   many graces are known; `PUT /api/guide`: new settings (saved in
//!   `config.toml`).
//! - `GET /api/session`: who is asking (this PC, a paired device or not).
//! - `POST /api/pair` (other devices): pair with the code shown on the PC.
//! - This PC only: `GET /api/lan`, `POST /api/lan` (on/off),
//!   `POST /api/lan/code` (new code), `DELETE /api/lan/devices[/<id>]`,
//!   `GET /api/lan/qr.svg?addr=<ip>`.
//!
//! Who is asking is decided by the connection's peer address, never by a
//! header: a loopback peer is this PC, anything else is a LAN device.
//!
//! - LAN access off (the default): the server listens on 127.0.0.1 only,
//!   so other devices cannot connect at all.
//! - LAN access on: a listener on all interfaces (0.0.0.0) as well. On
//!   Windows it opens next to the loopback listener, which stays open for
//!   the whole session; on Linux (and Wine, which uses Linux sockets) the
//!   two cannot listen on one port at once, so one replaces the other.
//!   Switching works in both directions while the game runs.
//! - On Windows the loopback listener is opened with `SO_EXCLUSIVEADDRUSE`:
//!   no other program can bind 127.0.0.1 or a more specific address to the
//!   port while the game runs, so none can take this PC's connections over,
//!   during a LAN switch neither (the loopback listener is never closed
//!   there). The all-interfaces listener cannot be exclusive next to it
//!   (Winsock refuses that pair), so while LAN access is on, a program of
//!   the same Windows user could bind the port on one LAN address; a
//!   program of the same user can read the data folder anyway.
//!
//! This PC's requests need a loopback `Host` (`localhost`, `127.0.0.1`), so
//! a web page elsewhere cannot read the position through DNS rebinding.
//! A LAN device's requests need an IP literal with this server's port as
//! `Host`, for the same reason. Without a paired device's token (cookie
//! `codex_device`) a LAN device gets only the pairing screen and
//! `/api/pair`: no page, tiles, data, events or position. With one it gets
//! what this PC gets except the LAN admin. Removing a device or switching
//! LAN off ends its open event streams (after a `bye` event) and requests
//! at once.
//!
//! Requests that change data must carry a JSON body type and, if they have
//! an `Origin`, come from this server's own origin, so another web page
//! cannot send them (a cross-site JSON request needs a CORS preflight,
//! which this server never grants).
//!
//! Plain HTTP, no TLS: someone who can listen on the home network can copy
//! a paired device's token and use it until the device is removed.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::coords::{LegacyConv, MAP_ORIGIN_TILE, MapName, WorldMapper};
use crate::death::Spot;
use crate::explored::{Character, Explored, ExploredStore};
use crate::guide::{self, Grace, GuideSettings, GuideTarget};
use crate::lan::{self, Lan, PairError, Platform};
use crate::logbook::{self, Live, Recorder, RouteMarks, SettingsChange};
use crate::navigate::{Follower, Graphs, Here, PathInfo, PathView, PathsStatus, Step, Target};
use crate::store::{
    Marker, NewRoute, NextWaypoint, ProgressAction, RouteEdit, Store, StoreError, valid_id,
};
use crate::tracker::{MapPoint, Position, Status};
use crate::travel::{Now, Refusal, TravelAnswer, TravelView, Traveller};

pub const MAX_RATE_HZ: u64 = 20;
const KEEPALIVE: Duration = Duration::from_secs(15);
/// Largest request body (a route of 1 000 waypoints is about 120 KB).
pub const MAX_BODY: usize = 1 << 20;
/// Page files a LAN device may load before it is paired.
pub const PAIRING_ASSETS: &[&str] = &["/pair.html", "/pair.js", "/style.css"];
/// How long a cut-off stream has to say `bye` before its socket is shut.
const CUT_OFF_GRACE: Duration = Duration::from_millis(300);
/// How often an idle accept thread looks whether it should stop.
const ACCEPT_POLL: Duration = Duration::from_millis(10);

/// A static file of the page.
#[derive(Clone, Copy, Debug)]
pub struct Asset {
    pub path: &'static str,
    pub content_type: &'static str,
    pub body: &'static str,
}

pub type Assets = &'static [Asset];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MapState {
    /// Not started (yet).
    #[default]
    Off,
    Building,
    Ready,
    Failed,
    /// Not installed (the DLC's map for a player without it): no map, and
    /// no error either.
    Absent,
}

/// What the page needs to know about the map (`/api/map`).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MapStatus {
    pub state: MapState,
    /// Level 0 tiles done and in all, while building.
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
    /// Build id, added to tile URLs so browsers never mix two builds.
    pub build: Option<String>,
    pub image_px: u32,
    pub tile_px: u32,
    pub min_zoom: i32,
    /// The overworld block of tile column 0 (x) and row 0 (z).
    pub origin_tile: [u8; 2],
}

impl MapStatus {
    pub fn new(state: MapState) -> Self {
        MapStatus {
            state,
            origin_tile: [MAP_ORIGIN_TILE.0, MAP_ORIGIN_TILE.1],
            ..Default::default()
        }
    }
}

/// How far the item list is (`/api/items`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemsState {
    /// Not started (yet).
    #[default]
    Off,
    /// Waiting for the game to load its params (and for the maps).
    Waiting,
    Building,
    Ready,
    Failed,
    /// The game version is not supported: no params, no flags.
    Unsupported,
}

/// The places of the maps (`/api/places`): their list (`places.json` as
/// the DLL built it), and the game's map symbols cut for them (the list
/// `symbols.json` and the folder with one picture per symbol).
#[derive(Clone, Debug, Default)]
pub struct PlacesData {
    pub state: ItemsState,
    pub error: Option<String>,
    /// Build id of the list, to keep browser caches apart.
    pub build: Option<String>,
    pub count: usize,
    pub list: Option<Arc<Vec<u8>>>,
    pub symbols: Option<Arc<Vec<u8>>>,
    pub symbols_dir: Option<PathBuf>,
}

/// The quests (`/api/quests`): the NPCs' places and the questlines
/// (`quests.json` as the DLL built it).
#[derive(Clone, Debug, Default)]
pub struct QuestsData {
    pub state: ItemsState,
    pub error: Option<String>,
    /// Build id of the list, to keep browser caches apart.
    pub build: Option<String>,
    /// How many questlines the list has.
    pub count: usize,
    pub list: Option<Arc<Vec<u8>>>,
}

/// What the page needs to know about the item list.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ItemsStatus {
    pub state: ItemsState,
    /// Map files read and in all, while building.
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
    /// Build id of the list, to keep browser caches apart.
    pub build: Option<String>,
    /// The game's text folder the names are in (`engus`, `deude`, ...).
    pub lang: Option<String>,
    pub entries: usize,
    /// Build id of the items' icon set, once it is there (the page shows
    /// coloured dots without it).
    pub icons: Option<String>,
    /// Build id of the details (`/api/details`: what the game says about
    /// the items and bosses), once they are there.
    pub details: Option<String>,
    /// Bumped when the items' settings (`/api/items/settings`) change.
    pub settings_rev: u64,
    /// Where the names and texts were read: `game` (the running game's
    /// memory) or `files` (the game's text files).
    pub texts: Option<String>,
    /// Mod folders the game runs with, and how many of the list's map
    /// and script files came from them.
    pub mod_folders: usize,
    pub mod_files: usize,
    /// Whether the picked-up state of gathered and mined pickups that do
    /// not grow back is read from the game (stage 45): their keys then
    /// come with the picked flags. False with an older DLL, or when the
    /// game's structures were not found: the page then says it is not
    /// read.
    pub gathered: bool,
}

/// The items' settings shared by every page (`/api/items/settings`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, serde::Deserialize)]
pub struct ItemsSettings {
    /// The categories hidden on the map; `None` until the player chose
    /// (the page then hides the bulk categories the item list names).
    pub hidden: Option<Vec<String>>,
    /// Whether the item list follows mods: names and texts from the
    /// running game's memory and the mods' loose files before the game's
    /// archives. `None` is on (the default); `false` reads the game's own
    /// files only, as before stage 22. A `PUT` without it keeps it. Takes
    /// effect at the next start of the game.
    #[serde(default)]
    pub follow_mods: Option<bool>,
}

/// Longest category name and most categories a setting may name.
const MAX_CATEGORY_NAME: usize = 40;
const MAX_CATEGORIES: usize = 100;

impl ItemsSettings {
    fn check(&self) -> Result<(), String> {
        let Some(hidden) = &self.hidden else {
            return Ok(());
        };
        let name_ok = |n: &String| {
            !n.is_empty()
                && n.len() <= MAX_CATEGORY_NAME
                && n.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        };
        if hidden.len() > MAX_CATEGORIES || !hidden.iter().all(name_ok) {
            return Err("hidden must be a list of category names".into());
        }
        Ok(())
    }

    /// `[items] hidden = "runes,crafting_materials"` of a `config.toml`;
    /// anything else there reads as "not chosen".
    pub fn from_config(text: &str) -> ItemsSettings {
        let hidden = crate::config::values(text, "items")
            .into_iter()
            .rfind(|(k, _, _)| k == "hidden")
            .and_then(|(_, v, _)| {
                let names: Vec<String> = crate::config::unquote(&v)?
                    .split(',')
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect();
                Some(names)
            });
        let follow_mods = crate::config::values(text, "items")
            .into_iter()
            .rfind(|(k, _, _)| k == "follow_mods")
            .and_then(|(_, v, _)| match v.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            });
        let settings = ItemsSettings {
            hidden,
            follow_mods,
        };
        if settings.check().is_ok() {
            settings
        } else {
            ItemsSettings::default()
        }
    }

    /// Whether the item list follows mods (on unless switched off).
    pub fn follows_mods(&self) -> bool {
        self.follow_mods != Some(false)
    }

    /// `text` with the settings in its `[items]` section.
    pub fn write_into(&self, text: &str) -> String {
        const HEADER: &str = "# Wayfarer’s Codex settings.\n";
        let text = match &self.hidden {
            Some(hidden) => crate::config::set(
                text,
                "items",
                "hidden",
                &format!("\"{}\"", hidden.join(",")),
                HEADER,
            ),
            None => crate::config::remove(text, "items", "hidden"),
        };
        match self.follow_mods {
            Some(on) => crate::config::set(&text, "items", "follow_mods", &on.to_string(), HEADER),
            None => crate::config::remove(&text, "items", "follow_mods"),
        }
    }
}

impl ItemsStatus {
    pub fn new(state: ItemsState) -> Self {
        ItemsStatus {
            state,
            ..Default::default()
        }
    }
}

#[derive(Default)]
struct HubState {
    seq: u64,
    position: Option<Position>,
    /// Bumped whenever routes, markers or progress change.
    data_rev: u64,
    /// Bumped whenever the LAN setting, the code or the devices change.
    lan_rev: u64,
    /// Bumped whenever the path or the path graphs' status change.
    path_rev: u64,
    path: PathView,
    /// Bumped whenever the guide's settings or what the page shows of it
    /// (the next waypoint, the grace to fast travel to) change.
    guide_rev: u64,
    /// Test reports by name (`selftest`, `tour`), as JSON.
    reports: std::collections::BTreeMap<&'static str, String>,
    /// Each map's status and, once built, its folder.
    maps: std::collections::BTreeMap<MapName, (MapStatus, Option<PathBuf>)>,
    /// Bumped whenever the item list's status or the picked flags change.
    items_rev: u64,
    items: ItemsStatus,
    /// The item list (`items.json`), once built.
    items_file: Option<Arc<Vec<u8>>>,
    /// Flags of the items picked up, sorted; `None` until the game was read.
    picked: Option<Arc<Vec<u32>>>,
    /// The data folder's `icons` folder, once an icon set is built.
    icons_dir: Option<PathBuf>,
    /// The details (`details.json`), once built.
    details_file: Option<Arc<Vec<u8>>>,
    items_settings: ItemsSettings,
    /// The places and their symbols (stage 14b).
    places: PlacesData,
    /// The quests (stage 25).
    quests: QuestsData,
    /// The small dungeons' floor plans (stage 42) and, once built, their
    /// folder.
    dungeons: DungeonsStatus,
    dungeons_dir: Option<PathBuf>,
    /// Bumped whenever the explored map grows, is forgotten, its character
    /// changes or recording is switched.
    explored_rev: u64,
    /// Bumped (at most once a second) when the logbook's overview changed.
    logbook_rev: u64,
}

/// `/api/dungeons`: the small dungeons' floor plans (built by the DLL from
/// the navmeshes after the walking paths; files in `dungeons/`).
#[derive(Clone, Debug, Default, Serialize)]
pub struct DungeonsStatus {
    /// `off`, `building`, `ready`, `failed`.
    pub state: MapState,
    /// Dungeons drawn and in all, while building.
    pub done: usize,
    pub total: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Changes with each build (the files' URLs carry it).
    pub build: String,
    /// The plans' index once ready: per dungeon (`m30_02`) its map,
    /// floors and bounds.
    pub dungeons: serde_json::Value,
}

/// `/api/map`: the overworld's status at the top (as before stage 7) and
/// every map's by name.
#[derive(Serialize)]
struct MapsView {
    #[serde(flatten)]
    overworld: MapStatus,
    maps: std::collections::BTreeMap<&'static str, MapStatus>,
}

/// The in-game guide's state, behind its own lock: the game thread only
/// `try_lock`s it.
#[derive(Default)]
struct GuideState {
    settings: Arc<GuideSettings>,
    target: Option<Arc<GuideTarget>>,
    /// The route being followed (also when all of it is reached).
    active_route: Option<Arc<str>>,
    graces: Arc<Vec<Grace>>,
    mapper: Arc<WorldMapper>,
    /// The game's place names in the player's language (`PlaceName` text
    /// id → name), for the graces.
    place_names: Arc<HashMap<i32, String>>,
    /// Whether this game offers the grace light, or why not.
    grace: GraceLight,
    /// Where `config.toml` is.
    dir: Option<PathBuf>,
    problems: Vec<String>,
}

/// Gives each grace its place name, by its text id.
fn name_graces(graces: &mut [Grace], names: &HashMap<i32, String>) {
    for grace in graces {
        if let Some(name) = names.get(&grace.text_id) {
            grace.name = Some(name.clone());
        }
    }
}

/// The grace light on this game: offered, or why not (the page says so
/// and the drawn guide stands in).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GraceLight {
    pub available: bool,
    pub reason: Option<String>,
}

impl Default for GraceLight {
    fn default() -> Self {
        GraceLight {
            available: false,
            reason: Some("the game is not running yet".into()),
        }
    }
}

impl From<Result<(), String>> for GraceLight {
    fn from(r: Result<(), String>) -> Self {
        GraceLight {
            available: r.is_ok(),
            reason: r.err(),
        }
    }
}

/// What the game thread reads of the guide each frame.
#[derive(Clone, Debug)]
pub struct GuideFrame {
    pub settings: Arc<GuideSettings>,
    pub target: Option<Arc<GuideTarget>>,
    /// The route being followed, also when it has no next waypoint (all
    /// reached): what tells a finished route from one switched off.
    pub active_route: Option<Arc<str>>,
}

/// `/api/guide`.
#[derive(Serialize)]
struct GuideView {
    settings: GuideSettings,
    grace: GraceLight,
    target: Option<GuideTarget>,
    graces: GraceCount,
    problems: Vec<String>,
}

#[derive(Serialize)]
struct GraceCount {
    known: usize,
    discovered: usize,
    /// With their name in the game's text (read after the item list).
    named: usize,
}

/// A listening socket's accept thread.
struct Accept {
    stop: Arc<AtomicBool>,
    done: mpsc::Receiver<()>,
}

struct Listening {
    port: u16,
    assets: Assets,
    /// The loopback listener (this PC).
    local: Option<Accept>,
    /// The all-interfaces listener (LAN access on).
    all: Option<Accept>,
    /// The address "all interfaces" means: 0.0.0.0, or in tests a second
    /// loopback address.
    all_ip: Ipv4Addr,
}

/// A LAN device's open connection, kept to cut it off.
struct OpenConn {
    id: u64,
    /// The paired device, `None` on the pairing screen.
    device: Option<String>,
    stream: TcpStream,
}

/// Shared between the game thread (publisher) and the server threads.
///
/// The store and the LAN state have their own locks: they write files while
/// holding them, and the game thread must never wait for the disk.
#[derive(Default)]
pub struct Hub {
    state: Mutex<HubState>,
    changed: Condvar,
    store: Mutex<Option<Store>>,
    lan: Mutex<Lan>,
    listening: Mutex<Option<Listening>>,
    platform: Mutex<Platform>,
    conns: Mutex<Vec<OpenConn>>,
    guide: Mutex<GuideState>,
    next_conn: AtomicU64,
    log: OnceLock<fn(&str)>,
    /// The path graphs, read when first needed (their own lock: reading
    /// one takes a moment).
    graphs: Mutex<Graphs>,
    /// The player's world state the DLL read last (stage 57), for the path
    /// thread to take (never the game's thread: the graphs are cut anew).
    world_pending: Mutex<Option<crate::ways::WorldState>>,
    /// The event flags and key items the gates of the graphs read so far.
    gate_watch: Mutex<(Vec<u32>, Vec<u32>)>,
    /// The game's `WorldMapLegacyConvParam` rows, once the DLL read them.
    conversions: Mutex<Option<Vec<LegacyConv>>>,
    /// The character in the game, as the DLL last read it (its own small
    /// lock: the game thread only `try_lock`s it).
    character: Mutex<Option<Character>>,
    /// Where the character has been (the progress thread writes it).
    explored: Mutex<ExploredLive>,
    /// Recording the explored map is switched off on the page.
    explored_off: AtomicBool,
    /// The logbook of the character in the game (the progress thread
    /// writes it).
    logbook: Mutex<LogbookLive>,
    /// The DLL's latest readings of the character (its own small lock:
    /// the game thread only `try_lock`s it).
    live: Mutex<Option<Arc<Live>>>,
    /// The place of a death the DLL told, until the progress thread makes
    /// it a waypoint (its own small lock: the game thread only
    /// `try_lock`s it).
    death: Mutex<Option<Spot>>,
    /// The character in the game is recorded (the game thread reads its
    /// stats only then).
    logbook_off: AtomicBool,
    /// The logbook's kill count is switched off (the game thread watches
    /// the characters around the player only while it is on).
    kills_off: AtomicBool,
    /// The data revision the logbook last read the routes at.
    logbook_data_rev: AtomicU64,
    /// Answers for single items and icons (stage 36), once the DLL has
    /// what they need.
    item_lookup: Mutex<Option<Arc<dyn ItemLookup>>>,
    /// Travel to a grace from the page (stage 55): whether it is offered,
    /// the setting, the DLL's side and what the game says right now.
    travel: Mutex<TravelState>,
}

/// What the hub keeps for the travel to a grace (stage 55).
#[derive(Default)]
struct TravelState {
    /// The data folder (`config.toml` holds `[travel] button`).
    dir: Option<PathBuf>,
    /// The "Travel here" button is hidden on the page.
    button_off: bool,
    /// Whether the game's travel function was found (`None`: not looked
    /// for yet).
    offered: Option<Result<(), String>>,
    traveller: Option<Arc<dyn Traveller>>,
    /// Whether travel is possible right now, as the DLL last read it.
    now: Option<Now>,
}

/// What [`ItemLookup`] answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup {
    /// The answer's body (JSON for an item, PNG for an icon).
    Found(Vec<u8>),
    /// The game knows no such item or icon (404).
    Unknown(String),
    /// Not yet, or not at all: the game's data was not read (503).
    NotReady(String),
    /// The question makes no sense (400).
    Bad(String),
}

/// The DLL's answers for single items (stage 36): any item the game has,
/// not only those of the item list, from the params and texts it copied
/// out of the game, and any item icon cut from the game's menu atlas.
pub trait ItemLookup: Send + Sync {
    /// `GET /api/details/item?t=&id=`: the item as JSON.
    fn item(&self, t: &str, id: i32) -> Lookup;
    /// `GET /api/icon?id=`: the icon as a PNG.
    fn icon(&self, icon_id: u32) -> Lookup;
}

/// The logbook's recorder and what the hub keeps beside it.
#[derive(Default)]
struct LogbookLive {
    recorder: Option<Recorder>,
    /// The overview changed since the pages were told.
    pending: bool,
    told_at: Option<Instant>,
    /// The cells with walkable ground of each map (from the path graphs,
    /// of this generation), for the explored share.
    land: Option<(u64, Land)>,
    /// The graphs' generation whose land is being read.
    land_reading: Option<u64>,
}

/// Each map's cells with walkable ground.
type Land = Arc<std::collections::BTreeMap<MapName, Vec<u32>>>;

/// How often the logbook tells the pages its overview changed, at most.
const LOGBOOK_TELL_EVERY: Duration = Duration::from_secs(1);
/// The progress thread looks at least this often, with no new position
/// (the logbook's pushes and saves).
const PROGRESS_TICK: Duration = Duration::from_secs(1);

/// The explored map of the character in the game, and what the pages
/// were sent of it.
#[derive(Default)]
struct ExploredLive {
    store: Option<ExploredStore>,
    /// Where `config.toml` is.
    dir: Option<PathBuf>,
    /// Whose explored map `data` is.
    character: Option<Character>,
    data: Explored,
    /// Bumped when `data` is replaced (another character, forgotten): the
    /// pages are then sent all of it again.
    generation: u64,
    /// The cells added since the generation began, in order: the pages
    /// are sent the ones they have not seen.
    added: Vec<(MapName, u32)>,
    dirty: bool,
    saved_at: Option<Instant>,
    problem: Option<String>,
}

/// How often a growing explored map is written to disk.
const EXPLORED_SAVE_EVERY: Duration = Duration::from_secs(10);

/// `GET /api/explored` and the `explored` event's first message.
#[derive(Serialize)]
struct ExploredView {
    recording: bool,
    /// The character whose map it is, `null` before one was loaded.
    character: Option<String>,
    cell_m: f32,
    grid: u32,
    /// Every map's explored cells (`row * grid + column`).
    maps: std::collections::BTreeMap<MapName, Vec<u32>>,
    problem: Option<String>,
}

/// What changed since a stream last looked.
struct Change {
    position: Option<(u64, Position)>,
    data_rev: Option<u64>,
    lan_rev: Option<u64>,
    path_rev: Option<u64>,
    items_rev: Option<u64>,
    guide_rev: Option<u64>,
    explored_rev: Option<u64>,
    logbook_rev: Option<u64>,
}

/// The revisions a stream has seen.
#[derive(Clone, Copy, Default)]
struct Revs {
    data: u64,
    lan: u64,
    items: u64,
    path: u64,
    guide: u64,
    explored: u64,
    logbook: u64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Hub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Where the server writes what it does (LAN switches, pairings).
    pub fn set_log(&self, f: fn(&str)) {
        let _ = self.log.set(f);
    }

    /// What the game runs on: decides how the listeners switch and which
    /// firewall hint the page shows. Set it before [`start`].
    pub fn set_platform(&self, platform: Platform) {
        if let Ok(mut p) = self.platform.lock() {
            *p = platform;
        }
    }

    fn platform(&self) -> Platform {
        self.platform.lock().map(|p| *p).unwrap_or_default()
    }

    fn log(&self, msg: &str) {
        if let Some(f) = self.log.get() {
            f(msg);
        }
    }

    /// Publishes a new position. Cheap: called every game frame.
    pub fn publish(&self, position: Position) {
        if let Ok(mut s) = self.state.lock() {
            if s.position.as_ref() == Some(&position) {
                return;
            }
            s.position = Some(position);
            s.seq += 1;
            self.changed.notify_all();
        }
    }

    /// Stores a test report served at `/api/<name>`.
    pub fn set_report(&self, name: &'static str, json: String) {
        if let Ok(mut s) = self.state.lock() {
            s.reports.insert(name, json);
        }
    }

    pub fn set_selftest(&self, report: String) {
        self.set_report("selftest", report);
    }

    /// The game version check, served at `/api/game`.
    pub fn set_game(&self, check: &crate::game_version::VersionCheck) {
        self.set_report("game", serde_json::to_string(check).unwrap_or_default());
    }

    /// Sets a map's status; its tiles are served from `dir` once given.
    pub fn set_map(&self, name: MapName, status: MapStatus, dir: Option<PathBuf>) {
        if let Ok(mut s) = self.state.lock() {
            s.maps.insert(name, (status, dir));
        }
    }

    /// A map's status (`off` until the DLL says otherwise).
    pub fn map(&self, name: MapName) -> MapStatus {
        self.state
            .lock()
            .ok()
            .and_then(|s| s.maps.get(&name).map(|m| m.0.clone()))
            .unwrap_or_else(|| MapStatus::new(MapState::Off))
    }

    fn maps_view(&self) -> MapsView {
        MapsView {
            overworld: self.map(MapName::Overworld),
            maps: MapName::ALL
                .into_iter()
                .map(|m| (m.as_str(), self.map(m)))
                .collect(),
        }
    }

    fn map_dir(&self, name: MapName) -> Option<PathBuf> {
        self.state
            .lock()
            .ok()
            .and_then(|s| s.maps.get(&name).and_then(|m| m.1.clone()))
    }

    pub fn latest(&self) -> Option<Position> {
        self.state.lock().ok().and_then(|s| s.position.clone())
    }

    /// Sets the item list's status; its list is served once given.
    pub fn set_items(&self, status: ItemsStatus, file: Option<Arc<Vec<u8>>>) {
        if let Ok(mut s) = self.state.lock() {
            // The icon set and the settings are set on their own.
            let mut status = status;
            status.settings_rev = s.items.settings_rev;
            if status.icons.is_none() && status.state == ItemsState::Ready {
                status.icons = s.items.icons.clone();
            }
            if status.details.is_none() && status.state == ItemsState::Ready {
                status.details = s.items.details.clone();
            }
            if status.state == ItemsState::Ready {
                status.gathered |= s.items.gathered;
            }
            if s.items == status && file.is_none() {
                return;
            }
            s.items = status;
            if file.is_some() {
                s.items_file = file;
            }
            s.items_rev += 1;
            self.changed.notify_all();
        }
    }

    /// The items' icon set is built: `dir` is the icons folder (served at
    /// `/icons/`), `build` its id. `None` takes the icons away (the page
    /// shows dots).
    pub fn set_item_icons(&self, dir: Option<PathBuf>, build: Option<String>) {
        if let Ok(mut s) = self.state.lock() {
            if dir.is_some() {
                s.icons_dir = dir;
            }
            if s.items.icons != build {
                s.items.icons = build;
                s.items_rev += 1;
                self.changed.notify_all();
            }
        }
    }

    /// Whether the picked-up state of gathered pickups is read
    /// ([`ItemsStatus::gathered`]).
    pub fn set_gathered_read(&self, read: bool) {
        if let Ok(mut s) = self.state.lock()
            && s.items.gathered != read
        {
            s.items.gathered = read;
            s.items_rev += 1;
            self.changed.notify_all();
        }
    }

    /// The details are built: `file` is `details.json` (served at
    /// `/api/details`), `build` its id. `None` takes them away (the
    /// popups show no numbers).
    pub fn set_details(&self, file: Option<Arc<Vec<u8>>>, build: Option<String>) {
        if let Ok(mut s) = self.state.lock() {
            s.details_file = file;
            if s.items.details != build {
                s.items.details = build;
                s.items_rev += 1;
                self.changed.notify_all();
            }
        }
    }

    /// The dungeons' floor plans: their status and, once built, their
    /// folder (served at `/dungeons/`).
    pub fn set_dungeons(&self, status: DungeonsStatus, dir: Option<PathBuf>) {
        if let Ok(mut s) = self.state.lock() {
            if dir.is_some() {
                s.dungeons_dir = dir;
            }
            s.dungeons = status;
        }
    }

    pub fn dungeons(&self) -> DungeonsStatus {
        self.state
            .lock()
            .map(|s| s.dungeons.clone())
            .unwrap_or_default()
    }

    fn dungeons_dir(&self) -> Option<PathBuf> {
        self.state.lock().ok().and_then(|s| s.dungeons_dir.clone())
    }

    fn details_file(&self) -> Option<Arc<Vec<u8>>> {
        self.state.lock().ok().and_then(|s| s.details_file.clone())
    }

    /// The answers for single items and icons (stage 36); `None` takes
    /// them away.
    pub fn set_item_lookup(&self, lookup: Option<Arc<dyn ItemLookup>>) {
        if let Ok(mut l) = self.item_lookup.lock() {
            *l = lookup;
        }
    }

    fn item_lookup(&self) -> Option<Arc<dyn ItemLookup>> {
        self.item_lookup.lock().ok().and_then(|l| l.clone())
    }

    fn icons_dir(&self) -> Option<PathBuf> {
        self.state.lock().ok().and_then(|s| s.icons_dir.clone())
    }

    pub fn items_settings(&self) -> ItemsSettings {
        self.state
            .lock()
            .map(|s| s.items_settings.clone())
            .unwrap_or_default()
    }

    /// Reads the items' settings from the data folder's `config.toml`
    /// (with [`Hub::attach_guide`], which knows the folder).
    fn load_items_settings(&self, dir: &std::path::Path) {
        let Ok(text) = std::fs::read_to_string(dir.join("config.toml")) else {
            return;
        };
        if let Ok(mut s) = self.state.lock() {
            s.items_settings = ItemsSettings::from_config(&text);
        }
    }

    /// Changes the items' settings, saves them in `config.toml` and tells
    /// the pages.
    pub fn set_items_settings(&self, mut settings: ItemsSettings) -> Result<(), String> {
        settings.check()?;
        // A page that only knows the hidden categories keeps the rest.
        if settings.follow_mods.is_none() {
            settings.follow_mods = self.items_settings().follow_mods;
        }
        let dir = self.guide.lock().ok().and_then(|g| g.dir.clone());
        if let Some(dir) = dir {
            // Under the LAN lock: the LAN switch writes config.toml too.
            self.with_lan(|_| {
                let path = dir.join("config.toml");
                let text = match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                    Err(e) => return Err(format!("config.toml: {e}")),
                };
                crate::store::write_atomic(&path, settings.write_into(&text).as_bytes())
                    .map_err(|e| e.to_string())
            })
            .unwrap_or_else(|| Err("settings unavailable".into()))?;
        }
        if let Ok(mut s) = self.state.lock()
            && s.items_settings != settings
        {
            s.items_settings = settings;
            s.items.settings_rev += 1;
            s.items_rev += 1;
            self.changed.notify_all();
        }
        Ok(())
    }

    pub fn items(&self) -> ItemsStatus {
        self.state
            .lock()
            .map(|s| s.items.clone())
            .unwrap_or_default()
    }

    /// Sets the places: their status and, once built, the list and symbols.
    pub fn set_places(&self, places: PlacesData) {
        if let Ok(mut s) = self.state.lock() {
            s.places = places;
        }
    }

    pub fn places(&self) -> PlacesData {
        self.state
            .lock()
            .map(|s| s.places.clone())
            .unwrap_or_default()
    }

    /// Sets the quests: their status and, once built, the list.
    pub fn set_quests(&self, quests: QuestsData) {
        if let Ok(mut s) = self.state.lock() {
            s.quests = quests;
        }
    }

    pub fn quests(&self) -> QuestsData {
        self.state
            .lock()
            .map(|s| s.quests.clone())
            .unwrap_or_default()
    }

    fn items_file(&self) -> Option<Arc<Vec<u8>>> {
        self.state.lock().ok().and_then(|s| s.items_file.clone())
    }

    /// The flags of the items picked up, as read from the game (any order).
    /// Cheap when nothing changed: called a few times a second.
    pub fn set_picked(&self, mut flags: Vec<u32>) {
        flags.sort_unstable();
        flags.dedup();
        if let Ok(mut s) = self.state.lock() {
            if s.picked.as_deref() == Some(&flags) {
                return;
            }
            s.picked = Some(Arc::new(flags));
            s.items_rev += 1;
            self.changed.notify_all();
        }
    }

    /// The picked-up flags, `None` before the game was read.
    pub fn picked(&self) -> Option<Arc<Vec<u32>>> {
        self.state.lock().ok().and_then(|s| s.picked.clone())
    }

    /// Gives the hub its routes and markers; without a store the data
    /// routes answer 503.
    pub fn attach_store(&self, store: Store) {
        if let Ok(mut s) = self.store.lock() {
            *s = Some(store);
        }
        self.data_changed();
    }

    /// Runs `f` on the store. `None` when there is no store.
    pub fn with_store<R>(&self, f: impl FnOnce(&mut Store) -> R) -> Option<R> {
        let mut guard = self.store.lock().ok()?;
        guard.as_mut().map(f)
    }

    /// Gives the hub its LAN setting and paired devices (from the data
    /// folder) and makes the listener follow the setting. Without it, LAN
    /// access is off.
    pub fn attach_lan(self: &Arc<Self>, lan: Lan) {
        for problem in lan.problems() {
            self.log(&format!("lan: {problem}"));
        }
        if let Ok(mut l) = self.lan.lock() {
            let port = l.port;
            *l = lan;
            l.port = port;
        }
        apply_listener(self);
        self.lan_changed();
    }

    /// Runs `f` on the LAN state.
    pub fn with_lan<R>(&self, f: impl FnOnce(&mut Lan) -> R) -> Option<R> {
        self.lan.lock().ok().map(|mut l| f(&mut l))
    }

    fn lan_enabled(&self) -> bool {
        self.with_lan(|l| l.enabled()).unwrap_or(false)
    }

    /// Reads the guide's settings from `dir/config.toml` (the data folder)
    /// and saves changes there.
    pub fn attach_guide(&self, dir: &std::path::Path) {
        self.load_items_settings(dir);
        let (settings, problems) = GuideSettings::load(dir);
        for p in &problems {
            self.log(&format!("guide: {p}"));
        }
        if let Ok(mut g) = self.guide.lock() {
            g.settings = Arc::new(settings);
            g.dir = Some(dir.to_path_buf());
            g.problems = problems;
        }
        self.guide_changed();
        self.apply_route_options();
    }

    /// Gives the store what the settings say about the routes.
    fn apply_route_options(&self) {
        let Some(options) = self.guide.lock().ok().map(|g| g.settings.route_options()) else {
            return;
        };
        if self.with_store(|s| s.set_options(options)) == Some(true) {
            self.data_changed();
        }
    }

    /// The place to lead back to after a death (game thread: never waits;
    /// false if the lock was busy, try again next frame).
    pub fn try_set_death(&self, spot: &Spot) -> bool {
        let Ok(mut d) = self.death.try_lock() else {
            return false;
        };
        *d = Some(spot.clone());
        true
    }

    /// The progress thread's step for a death: its place becomes the next
    /// waypoint (unless the setting is off).
    pub fn observe_death(&self) {
        let Some(spot) = self.death.lock().ok().and_then(|mut d| d.take()) else {
            return;
        };
        let what = if spot.runes {
            "the runes dropped"
        } else {
            "the place of death"
        };
        match self.with_store(|s| s.set_death_waypoint(&spot)) {
            Some(Ok(true)) => {
                self.log(&format!(
                    "route: {what} is the next waypoint ({} {:.1}, {:.1})",
                    spot.map.as_str(),
                    spot.x,
                    spot.y
                ));
                self.data_changed();
            }
            Some(Ok(false)) | None => {}
            Some(Err(e)) => self.log(&format!("route: no waypoint at {what}: {e}")),
        }
    }

    /// The guide's settings and target for this frame, if its lock is free
    /// (game thread: never waits).
    pub fn guide_frame(&self) -> Option<GuideFrame> {
        let g = self.guide.try_lock().ok()?;
        Some(GuideFrame {
            settings: g.settings.clone(),
            target: g.target.clone(),
            active_route: g.active_route.clone(),
        })
    }

    /// The game's Sites of Grace with their discovered state. False if the
    /// lock was busy (game thread: try again later).
    pub fn try_set_graces(&self, graces: Vec<Grace>) -> bool {
        let Ok(mut g) = self.guide.try_lock() else {
            return false;
        };
        let mut graces = graces;
        name_graces(&mut graces, &g.place_names);
        g.graces = Arc::new(graces);
        true
    }

    /// The game's place names (read from its text files), which name the
    /// graces. Returns how many of the known graces have a name.
    pub fn set_place_names(&self, names: HashMap<i32, String>) -> usize {
        let named = {
            let Ok(mut g) = self.guide.lock() else {
                return 0;
            };
            let mut graces = (*g.graces).clone();
            name_graces(&mut graces, &names);
            g.place_names = Arc::new(names);
            let named = graces.iter().filter(|x| x.name.is_some()).count();
            g.graces = Arc::new(graces);
            named
        };
        self.guide_changed();
        named
    }

    /// The game's map conversions, for the guide's frame positions. False
    /// if the lock was busy.
    pub fn try_set_mapper(&self, mapper: WorldMapper) -> bool {
        let Ok(mut g) = self.guide.try_lock() else {
            return false;
        };
        g.mapper = Arc::new(mapper);
        true
    }

    /// Whether the grace light can be offered on the page (`Ok`), or why
    /// not.
    pub fn set_grace_light(&self, state: Result<(), String>) {
        if let Ok(mut g) = self.guide.lock() {
            g.grace = state.into();
        }
        self.guide_changed();
    }

    /// The same from the game thread, which never waits: false if the
    /// lock was busy (try again later).
    pub fn try_set_grace_light(&self, state: Result<(), String>) -> bool {
        let Ok(mut g) = self.guide.try_lock() else {
            return false;
        };
        g.grace = state.into();
        drop(g);
        self.guide_changed();
        true
    }

    pub fn guide_settings(&self) -> GuideSettings {
        self.guide
            .lock()
            .map(|g| (*g.settings).clone())
            .unwrap_or_default()
    }

    /// Checks, saves and applies new guide settings.
    pub fn set_guide_settings(&self, settings: GuideSettings) -> Result<(), String> {
        settings.check()?;
        let dir = self.guide.lock().ok().and_then(|g| g.dir.clone());
        if let Some(dir) = dir {
            // Under the LAN lock: the LAN switch writes config.toml too.
            self.with_lan(|_| settings.save(&dir))
                .unwrap_or_else(|| Err("settings unavailable".into()))?;
        }
        if let Ok(mut g) = self.guide.lock() {
            g.settings = Arc::new(settings);
        }
        self.guide_changed();
        self.apply_route_options();
        Ok(())
    }

    /// Works out the guide target for the active route's next waypoint
    /// from `position` (progress thread, beside the game). Tells the pages
    /// when the next waypoint or the grace to fast travel to changed.
    pub fn update_guide(&self, position: &Position) {
        let (next, active) = self
            .with_store(|s| (s.next_waypoint(), s.guide_route().map(Arc::<str>::from)))
            .unwrap_or_default();
        // A waypoint behind a connection (a well's lift, a sending gate):
        // the guide leads to the connection, along the path's first part.
        // A waypoint inside a small dungeon no way reaches from here
        // (stage 50): the guide leads to the dungeon's entrance, where the
        // path ends.
        // A way closed in the player's world (stage 57): the guide leads
        // to the closed door or gate, where the path ends.
        let mut closed = None;
        let next = next.map(|n| match self.connection_ahead(&n) {
            Some(to) => (to, Some(n), None),
            None => match self.entrance_ahead(&n) {
                Some((to, dungeon)) => (to, None, Some(dungeon)),
                None => match self.closed_ahead(&n) {
                    Some((to, says)) => {
                        closed = Some(says);
                        (to, None, None)
                    }
                    None => (n, None, None),
                },
            },
        });
        let (path, heights, corner, ends_short) = next
            .as_ref()
            .and_then(|(n, behind, entrance)| {
                self.walking_path(n, behind.is_none() && entrance.is_none(), position)
            })
            .map_or((None, Vec::new(), None, false), |w| {
                (Some(w.points), w.heights, w.corner, w.ends_short)
            });
        // The legs after the waypoint along their walking paths, when the
        // path thread has them (not behind a connection: the guide leads
        // to the connection, and nothing goes on from there). Those found
        // for the waypoint just reached go on from the next one.
        let onward = next.as_ref().and_then(|(n, behind, entrance)| {
            let s = self.state.lock().ok()?;
            let o = s.path.onward.as_ref()?;
            (behind.is_none() && entrance.is_none())
                .then(|| o.for_next(n))
                .flatten()
        });
        // The search has answered for this waypoint: no way to walk.
        let no_path = next.as_ref().is_some_and(|(n, ..)| {
            self.state.lock().is_ok_and(|s| {
                s.path.path.as_ref().is_some_and(|p| {
                    !p.found && p.target.route == n.route && p.target.waypoint == n.waypoint.id
                })
            })
        });
        let Ok(mut g) = self.guide.lock() else { return };
        let target = next.map(|(n, behind, entrance)| {
            let mut t = guide::target(
                &n,
                position,
                Some(&g.mapper),
                &g.graces,
                &g.settings,
                path,
                &heights,
            );
            t.path_ends_short = ends_short;
            t.no_path = no_path;
            if let Some(o) = &onward {
                guide::lay_onward(&mut t, position, Some(&g.mapper), &o.legs, o.cut);
            }
            // Round the waypoint just reached (stage 31): where the way
            // turns, and where its lights are counted from.
            if let Some(c) = corner
                && t.path_local.len() == t.path.as_ref().map_or(0, Vec::len)
                && c.at < t.path_local.len()
            {
                t.path_corner = Some(c.at);
                t.corner_passed = c.passed;
                t.keys_from = Some((c.keys_from, c.keys_at));
            }
            if let Some(w) = behind {
                // Fast travel is still about the waypoint itself.
                let from = position
                    .walking()
                    .or(position.map)
                    .filter(|m| m.name == w.waypoint.map)
                    .map(|m| [m.x, m.y]);
                t.fast_travel = guide::fast_travel(
                    &g.graces,
                    w.waypoint.map,
                    [w.waypoint.x, w.waypoint.y],
                    from,
                    g.settings.fast_travel_m,
                );
                t.via_connection = true;
            }
            t.entrance = entrance;
            t.closed = closed.clone();
            Arc::new(t)
        });
        let shown = |t: &Option<Arc<GuideTarget>>| {
            t.as_ref().map(|t| {
                (
                    t.route.clone(),
                    t.waypoint,
                    t.on_player_map,
                    t.path.is_some(),
                    t.path_ends_short,
                    t.no_path,
                    t.entrance.clone(),
                    t.closed.clone(),
                    t.fast_travel.as_ref().map(|f| (f.grace, f.name.clone())),
                )
            })
        };
        let changed = shown(&g.target) != shown(&target);
        g.target = target;
        g.active_route = active;
        drop(g);
        if changed {
            self.guide_changed();
        }
    }

    /// When the path thread's path to this waypoint goes through a
    /// connection: the waypoint with the connection's place on the
    /// player's map in its stead (same id and name, nothing after it), for
    /// the in-game guide to lead there.
    fn connection_ahead(&self, next: &NextWaypoint) -> Option<NextWaypoint> {
        let s = self.state.lock().ok()?;
        let p = s.path.path.as_ref()?;
        let w = &next.waypoint;
        let via = p.via.first()?;
        (p.found && p.target.route == next.route && p.target.waypoint == w.id).then(|| {
            let mut to = next.clone();
            to.waypoint.map = via.from.map;
            to.waypoint.x = via.from.at[0];
            to.waypoint.y = via.from.at[1];
            to.waypoint.h = Some(via.from.at[2]);
            to.onward.clear();
            to
        })
    }

    /// When the path thread's path to this waypoint leads to a small
    /// dungeon's entrance in its stead ([`crate::navigate::Entrance`]):
    /// the waypoint with the entrance's place (same id and name, nothing
    /// after it) and the dungeon, for the in-game guide to lead there.
    /// The closed door or gate the path to `next` ends at (stage 57),
    /// as a waypoint for the guide to lead to, and what opens it.
    fn closed_ahead(&self, next: &NextWaypoint) -> Option<(NextWaypoint, String)> {
        let s = self.state.lock().ok()?;
        let p = s.path.path.as_ref()?;
        let w = &next.waypoint;
        let b = p.blocked.as_ref()?;
        (p.found && p.target.route == next.route && p.target.waypoint == w.id && p.map == w.map)
            .then(|| {
                let mut to = next.clone();
                to.waypoint.x = b.at[0];
                to.waypoint.y = b.at[1];
                to.waypoint.h = Some(b.at[2]);
                to.waypoint.dungeon = None;
                to.onward.clear();
                (to, b.says.clone())
            })
    }

    fn entrance_ahead(&self, next: &NextWaypoint) -> Option<(NextWaypoint, String)> {
        let s = self.state.lock().ok()?;
        let p = s.path.path.as_ref()?;
        let w = &next.waypoint;
        let e = p.entrance.as_ref()?;
        (p.found && p.target.route == next.route && p.target.waypoint == w.id && p.map == w.map)
            .then(|| {
                let mut to = next.clone();
                to.waypoint.x = e.at[0];
                to.waypoint.y = e.at[1];
                to.waypoint.h = Some(e.at[2]);
                to.waypoint.dungeon = None;
                to.onward.clear();
                (to, e.dungeon.clone())
            })
    }

    /// The walking path to `next`'s waypoint as the path thread has it:
    /// its points, their heights and where it turns at a waypoint just
    /// reached ([`crate::navigate::Corner`]). Right after a waypoint was
    /// reached early, until the path thread has the way on (a fraction
    /// of a second), the same way made here from the path to it and the
    /// leg after it (`round`: the waypoint is not behind a connection):
    /// the line round the corner does not flick away. `None` while there
    /// is no walking path: the guide then draws no way. Only walked ground
    /// is given: of a path that ends short of the waypoint not the
    /// straight hop to it, and the flag says so.
    fn walking_path(
        &self,
        next: &NextWaypoint,
        round: bool,
        position: &Position,
    ) -> Option<WalkingPath> {
        let reached = round
            .then(|| self.with_store(|s| s.just_reached()).flatten())
            .flatten();
        let s = self.state.lock().ok()?;
        let p = s.path.path.as_ref()?;
        let w = &next.waypoint;
        let shown = |map: MapName, points: &[crate::paths::Point], corner, ends_short| {
            let points = &points[..points.len() - usize::from(ends_short).min(points.len())];
            let pts = points
                .iter()
                .map(|q| MapPoint {
                    name: map,
                    x: q[0],
                    y: q[1],
                    live: true,
                })
                .collect();
            WalkingPath {
                points: pts,
                heights: points.iter().map(|q| q[2]).collect(),
                corner,
                ends_short,
            }
        };
        if p.found && p.target.route == next.route && p.target.waypoint == w.id && p.map == w.map {
            return Some(shown(p.map, &p.points, p.corner, p.ends_short));
        }
        let here = position.walking().filter(|m| m.name == w.map && m.live)?;
        let onward = s.path.onward.as_ref()?;
        let leg = onward.leg_to(next)?;
        // Its first leg cut short (too long, or no way to its end).
        let short = onward.cut && onward.legs.len() == 1;
        let (points, corner, _) =
            crate::navigate::round_corner(p, [here.x, here.y], reached?, leg, None)?;
        (p.target.route == next.route && p.map == w.map)
            .then(|| shown(p.map, &points, Some(corner), false))
            .map(|w| WalkingPath {
                ends_short: short,
                ..w
            })
    }

    fn guide_view(&self) -> Option<GuideView> {
        let g = self.guide.lock().ok()?;
        Some(GuideView {
            settings: (*g.settings).clone(),
            grace: g.grace.clone(),
            target: g.target.as_deref().cloned(),
            graces: GraceCount {
                known: g.graces.len(),
                discovered: g.graces.iter().filter(|x| x.discovered).count(),
                named: g.graces.iter().filter(|x| x.name.is_some()).count(),
            },
            problems: g.problems.clone(),
        })
    }

    fn guide_changed(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.guide_rev += 1;
            self.changed.notify_all();
        }
    }

    /// Tells every open page to reload the data.
    pub fn data_changed(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.data_rev += 1;
            self.changed.notify_all();
        }
    }

    /// Wakes every event stream to look at the LAN state: this PC's pages
    /// reload it, cut-off devices say goodbye.
    fn lan_changed(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.lan_rev += 1;
            self.changed.notify_all();
        }
    }

    /// Waits until a position newer than `seq` exists or `timeout` passes.
    pub fn wait_position(&self, seq: u64, timeout: Duration) -> Option<(u64, Position)> {
        let guard = self.state.lock().ok()?;
        let (guard, _) = self
            .changed
            .wait_timeout_while(guard, timeout, |s| s.seq <= seq)
            .ok()?;
        if guard.seq > seq {
            guard.position.clone().map(|p| (guard.seq, p))
        } else {
            None
        }
    }

    /// Waits until the position, the data, the LAN state, the items, the
    /// walking path or the guide changed.
    fn wait_change(&self, seq: u64, revs: Revs, timeout: Duration) -> Option<Change> {
        let guard = self.state.lock().ok()?;
        let (guard, _) = self
            .changed
            .wait_timeout_while(guard, timeout, |s| {
                s.seq <= seq
                    && s.data_rev == revs.data
                    && s.lan_rev == revs.lan
                    && s.items_rev == revs.items
                    && s.path_rev == revs.path
                    && s.guide_rev == revs.guide
                    && s.explored_rev == revs.explored
                    && s.logbook_rev == revs.logbook
            })
            .ok()?;
        let position = (guard.seq > seq)
            .then(|| guard.position.clone().map(|p| (guard.seq, p)))
            .flatten();
        let data = (guard.data_rev != revs.data).then_some(guard.data_rev);
        let lan = (guard.lan_rev != revs.lan).then_some(guard.lan_rev);
        let items = (guard.items_rev != revs.items).then_some(guard.items_rev);
        let path = (guard.path_rev != revs.path).then_some(guard.path_rev);
        let guide = (guard.guide_rev != revs.guide).then_some(guard.guide_rev);
        let explored = (guard.explored_rev != revs.explored).then_some(guard.explored_rev);
        let logbook = (guard.logbook_rev != revs.logbook).then_some(guard.logbook_rev);
        (position.is_some()
            || explored.is_some()
            || logbook.is_some()
            || data.is_some()
            || lan.is_some()
            || items.is_some()
            || path.is_some()
            || guide.is_some())
        .then_some(Change {
            position,
            data_rev: data,
            lan_rev: lan,
            path_rev: path,
            guide_rev: guide,
            items_rev: items,
            explored_rev: explored,
            logbook_rev: logbook,
        })
    }

    fn revs(&self) -> Revs {
        self.state
            .lock()
            .map(|s| Revs {
                data: s.data_rev,
                lan: s.lan_rev,
                items: s.items_rev,
                path: s.path_rev,
                guide: s.guide_rev,
                explored: s.explored_rev,
                logbook: s.logbook_rev,
            })
            .unwrap_or_default()
    }

    // --- travel to a grace -----------------------------------------------------

    /// Gives the hub the data folder and reads whether the page shows the
    /// "Travel here" button (`[travel] button` in `config.toml`, on
    /// unless set to `false`).
    pub fn attach_travel(&self, dir: &std::path::Path) {
        let off = std::fs::read_to_string(dir.join("config.toml"))
            .ok()
            .and_then(|t| {
                crate::config::values(&t, "travel")
                    .into_iter()
                    .rfind(|(k, _, _)| k == "button")
            })
            .is_some_and(|(_, v, _)| v.trim() == "false");
        if let Ok(mut t) = self.travel.lock() {
            t.dir = Some(dir.to_path_buf());
            t.button_off = off;
        }
    }

    /// Whether travel can be offered on the page (`Ok`: the DLL found the
    /// game's travel function and answers through `traveller`), or why not.
    pub fn set_travel(&self, offered: Result<(), String>, traveller: Option<Arc<dyn Traveller>>) {
        if let Ok(mut t) = self.travel.lock() {
            t.traveller = traveller.filter(|_| offered.is_ok());
            t.offered = Some(offered);
        }
    }

    /// What the game says about travel right now, from the game thread,
    /// which never waits: false if the lock was busy (try again later).
    pub fn try_set_travel_now(&self, now: Now) -> bool {
        let Ok(mut t) = self.travel.try_lock() else {
            return false;
        };
        t.now = Some(now);
        true
    }

    /// `GET /api/travel`.
    pub fn travel_view(&self) -> TravelView {
        let not_yet = || Err("the game is not read yet".to_string());
        match self.travel.lock() {
            Ok(t) => TravelView::new(
                &t.offered.clone().unwrap_or_else(not_yet),
                !t.button_off,
                t.now.as_ref(),
            ),
            Err(_) => TravelView::new(&not_yet(), true, None),
        }
    }

    /// Shows or hides the page's "Travel here" button and saves it in
    /// `config.toml`.
    pub fn set_travel_button(&self, on: bool) -> Result<(), String> {
        let dir = self.travel.lock().ok().and_then(|t| t.dir.clone());
        if let Some(dir) = dir {
            // Under the LAN lock: the LAN switch writes config.toml too.
            self.with_lan(|_| {
                let path = dir.join("config.toml");
                let text = match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                    Err(e) => return Err(format!("config.toml: {e}")),
                };
                let text = crate::config::set(
                    &text,
                    "travel",
                    "button",
                    if on { "true" } else { "false" },
                    "# Wayfarer’s Codex settings.\n",
                );
                crate::store::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
            })
            .unwrap_or_else(|| Err("settings unavailable".into()))?;
        }
        if let Ok(mut t) = self.travel.lock() {
            t.button_off = !on;
        }
        Ok(())
    }

    /// `POST /api/travel`: asks the DLL, which asks the game. The lock is
    /// not held while the DLL waits for the game's frame.
    pub fn travel(&self, grace: u32) -> Result<crate::travel::Started, Refusal> {
        let (offered, traveller) = match self.travel.lock() {
            Ok(t) => (t.offered.clone(), t.traveller.clone()),
            Err(_) => (None, None),
        };
        match (offered, traveller) {
            (Some(Err(why)), _) => Err(Refusal::NotOffered(why)),
            (Some(Ok(())), Some(t)) => {
                let result = t.travel(grace);
                self.log(&match &result {
                    Ok(s) => format!(
                        "travel: to the grace {grace} (entity {}) from the page",
                        s.entity
                    ),
                    Err(r) => format!("travel: to the grace {grace} refused ({})", r.code()),
                });
                result
            }
            _ => Err(Refusal::NotOffered("the game is not read yet".into())),
        }
    }

    // --- the explored map ------------------------------------------------------

    /// Gives the hub the data folder for the explored maps (`explored/`)
    /// and reads whether recording is on (`[explored] record` in
    /// `config.toml`, on unless set to `false`).
    pub fn attach_explored(&self, dir: &std::path::Path) {
        let off = std::fs::read_to_string(dir.join("config.toml"))
            .ok()
            .and_then(|t| {
                crate::config::values(&t, "explored")
                    .into_iter()
                    .rfind(|(k, _, _)| k == "record")
            })
            .is_some_and(|(_, v, _)| v.trim() == "false");
        self.explored_off.store(off, Ordering::Relaxed);
        if let Ok(mut e) = self.explored.lock() {
            e.store = Some(ExploredStore::new(dir));
            e.dir = Some(dir.to_path_buf());
        }
        self.explored_changed();
    }

    /// Whether the explored map is recorded (the DLL reads the character
    /// only then).
    pub fn explored_recording(&self) -> bool {
        !self.explored_off.load(Ordering::Relaxed)
    }

    /// The character in the game (called by the game thread: never waits;
    /// a busy lock skips the call, the next one sets it). Its explored map
    /// is read on the progress thread.
    pub fn set_character(&self, character: Character) {
        if let Ok(mut c) = self.character.try_lock()
            && c.as_ref() != Some(&character)
        {
            *c = Some(character);
        }
    }

    fn explored_changed(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.explored_rev += 1;
            self.changed.notify_all();
        }
    }

    /// The progress thread's step for the explored map: follows the
    /// character in the game (saving the last one's, reading the new
    /// one's), counts the cells around the position and saves now and
    /// then. `p` is `None` when no new position came.
    pub fn observe_explored(&self, p: Option<&Position>) {
        let character = self.character.lock().ok().and_then(|c| c.clone());
        let recording = self.explored_recording();
        let mut changed = false;
        if let Ok(mut e) = self.explored.lock() {
            let e = &mut *e;
            if let Some(store) = e.store.as_ref() {
                if let Some(who) = character.filter(|c| e.character.as_ref() != Some(c)) {
                    if let Some(old) = e.character.as_ref().filter(|_| e.dirty) {
                        e.problem = store.save(old, &e.data).err();
                    }
                    let (data, problem) = store.load(&who.key);
                    self.log(&format!(
                        "explored map: character {} ({} cells)",
                        who.key,
                        MapName::ALL.iter().map(|&m| data.count(m)).sum::<usize>()
                    ));
                    e.data = data;
                    e.problem = problem;
                    e.character = Some(who);
                    e.generation += 1;
                    e.added.clear();
                    e.dirty = false;
                    changed = true;
                }
                match p {
                    Some(p) if e.character.is_some() => {
                        match p.map.filter(|m| m.live && p.status == Status::Tracking) {
                            Some(m) if recording => {
                                let new = e.data.walk(m.name, m.x, m.y);
                                if !new.is_empty() {
                                    e.added.extend(new.into_iter().map(|c| (m.name, c)));
                                    e.dirty = true;
                                    changed = true;
                                }
                            }
                            _ => e.data.break_way(),
                        }
                    }
                    _ => {}
                }
                if e.dirty
                    && e.saved_at
                        .is_none_or(|t| t.elapsed() >= EXPLORED_SAVE_EVERY)
                    && let Some(who) = e.character.as_ref()
                {
                    e.problem = store.save(who, &e.data).err();
                    e.dirty = false;
                    e.saved_at = Some(Instant::now());
                }
            }
        }
        if changed {
            self.explored_changed();
        }
    }

    /// Writes the explored map now, if it changed (tests, the game's end).
    pub fn save_explored(&self) {
        if let Ok(mut e) = self.explored.lock() {
            let e = &mut *e;
            if let (Some(store), Some(who), true) = (&e.store, &e.character, e.dirty) {
                e.problem = store.save(who, &e.data).err();
                e.dirty = false;
                e.saved_at = Some(Instant::now());
            }
        }
    }

    /// Forgets the explored map of the character in the game.
    pub fn forget_explored(&self) -> Result<(), String> {
        {
            let mut e = self
                .explored
                .lock()
                .map_err(|_| "unavailable".to_string())?;
            let e = &mut *e;
            let store = e.store.as_ref().ok_or("the explored map is not stored")?;
            let who = e.character.as_ref().ok_or("no character loaded yet")?;
            store.forget(&who.key)?;
            self.log(&format!("explored map: forgot {}", who.key));
            e.data = Explored::default();
            e.generation += 1;
            e.added.clear();
            e.dirty = false;
            e.problem = None;
        }
        self.explored_changed();
        Ok(())
    }

    /// Switches recording on or off and saves it in `config.toml`.
    pub fn set_explored_recording(&self, on: bool) -> Result<(), String> {
        let dir = self.explored.lock().ok().and_then(|e| e.dir.clone());
        if let Some(dir) = dir {
            // Under the LAN lock: the LAN switch writes config.toml too.
            self.with_lan(|_| {
                let path = dir.join("config.toml");
                let text = match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                    Err(e) => return Err(format!("config.toml: {e}")),
                };
                let text = crate::config::set(
                    &text,
                    "explored",
                    "record",
                    if on { "true" } else { "false" },
                    "# Wayfarer’s Codex settings.\n",
                );
                crate::store::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
            })
            .unwrap_or_else(|| Err("settings unavailable".into()))?;
        }
        self.explored_off.store(!on, Ordering::Relaxed);
        if let Ok(mut e) = self.explored.lock() {
            e.data.break_way();
        }
        self.explored_changed();
        Ok(())
    }

    fn explored_view(&self) -> (ExploredView, u64, usize) {
        let recording = self.explored_recording();
        let e = self.explored.lock();
        let (character, maps, problem, generation, seen) = match e.as_ref() {
            Ok(e) => (
                e.character.as_ref().map(|c| c.name.clone()),
                e.data.all(),
                e.problem.clone(),
                e.generation,
                e.added.len(),
            ),
            Err(_) => (None, Default::default(), None, 0, 0),
        };
        (
            ExploredView {
                recording,
                character,
                cell_m: crate::explored::CELL_M,
                grid: crate::explored::GRID,
                maps,
                problem,
            },
            generation,
            seen,
        )
    }

    /// For an event stream that has seen `seen` cells of `generation`:
    /// the cells added since (by map), or `None` when the generation
    /// changed (send all of it again).
    fn explored_added(
        &self,
        generation: u64,
        seen: usize,
    ) -> Option<(std::collections::BTreeMap<MapName, Vec<u32>>, usize)> {
        let e = self.explored.lock().ok()?;
        if e.generation != generation {
            return None;
        }
        let mut out: std::collections::BTreeMap<MapName, Vec<u32>> = Default::default();
        for &(m, c) in e.added.get(seen..).unwrap_or(&[]) {
            out.entry(m).or_default().push(c);
        }
        Some((out, e.added.len()))
    }

    // --- the logbook ---------------------------------------------------------------

    /// Gives the hub the data folder for the logbook (`logbook/`).
    pub fn attach_logbook(&self, dir: &std::path::Path) {
        if let Ok(mut l) = self.logbook.lock() {
            l.recorder = Some(Recorder::new(Some(dir)));
        }
    }

    /// The DLL's latest readings of the character (game thread: never
    /// waits; false if the lock was busy, try again next frame).
    pub fn try_set_live(&self, live: Live) -> bool {
        let Ok(mut l) = self.live.try_lock() else {
            return false;
        };
        if l.as_deref() != Some(&live) {
            *l = Some(Arc::new(live));
        }
        true
    }

    fn live(&self) -> Option<Arc<Live>> {
        self.live.lock().ok().and_then(|l| l.clone())
    }

    /// Whether the DLL should read the character's stats: the character
    /// in the game is recorded (or none is known yet).
    pub fn logbook_reading(&self) -> bool {
        !self.logbook_off.load(Ordering::Relaxed)
    }

    /// Whether the DLL should watch the characters around the player for
    /// the logbook's kill count: recorded, and the count switched on.
    pub fn kills_watching(&self) -> bool {
        self.logbook_reading() && !self.kills_off.load(Ordering::Relaxed)
    }

    fn logbook_changed(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.logbook_rev += 1;
            self.changed.notify_all();
        }
    }

    /// The progress thread's step for the logbook: follows the character
    /// in the game, gives the recorder the reading (`p`, `None` when no new
    /// position came), and tells the pages at most once a second.
    pub fn observe_logbook(&self, p: Option<&Position>) {
        let who = self.character.lock().ok().and_then(|c| c.clone());
        let live = self.live();
        let flags = self.picked();
        let data_rev = self.state.lock().map(|s| s.data_rev).unwrap_or(0);
        let routes = (self.logbook_data_rev.swap(data_rev, Ordering::Relaxed) != data_rev)
            .then(|| self.with_store(|s| RouteMarks::from_routes(&s.view().routes)))
            .flatten();
        let builds = [self.items().build, self.places().build, self.quests().build];
        let mut tell = false;
        let mut notes = Vec::new();
        if let Ok(mut l) = self.logbook.lock() {
            let l = &mut *l;
            let Some(rec) = l.recorder.as_mut() else {
                return;
            };
            if rec.catalog.builds != builds {
                let items = self.items_file();
                let places = self.places().list;
                let quests = self.quests().list;
                rec.catalog = logbook::Catalog::from_lists(
                    items.as_deref().map(Vec::as_slice),
                    places.as_deref().map(Vec::as_slice),
                    quests.as_deref().map(Vec::as_slice),
                );
                rec.catalog.builds = builds;
                notes.push(format!(
                    "logbook: {} items, {} graces and bosses, {} questlines known",
                    rec.catalog.items.len(),
                    rec.catalog.places.len(),
                    rec.catalog.lines.len()
                ));
            }
            let now = p.map_or_else(now_ms, |p| p.unix_ms);
            if let Some(who) = &who
                && rec.character() != Some(who)
            {
                rec.switch(who, now);
                l.pending = true;
            }
            let changed = match p {
                Some(p) => rec.step(&logbook::Reading {
                    position: p,
                    live: live.as_deref(),
                    flags: flags.as_ref(),
                    routes: routes.as_ref(),
                }),
                None => {
                    rec.flush(now, false);
                    false
                }
            };
            self.logbook_off.store(!rec.recording(), Ordering::Relaxed);
            self.kills_off
                .store(!rec.settings().kills, Ordering::Relaxed);
            notes.extend(rec.take_log());
            l.pending |= changed;
            if l.pending && l.told_at.is_none_or(|t| t.elapsed() >= LOGBOOK_TELL_EVERY) {
                l.pending = false;
                l.told_at = Some(Instant::now());
                tell = true;
            }
        }
        for n in notes {
            self.log(&n);
        }
        if tell {
            self.logbook_changed();
        }
    }

    /// Writes the logbook now (tests, the game's end).
    pub fn save_logbook(&self) {
        if let Ok(mut l) = self.logbook.lock()
            && let Some(rec) = l.recorder.as_mut()
        {
            rec.flush(now_ms(), true);
        }
    }

    /// The cells with walkable ground, read from the path graphs on a
    /// thread of its own once they are built (for the explored share).
    fn read_land(self: &Arc<Self>) {
        if self.paths_status().state != MapState::Ready {
            return;
        }
        let generation = self.graph_generation();
        let Some(dir) = self
            .graphs
            .lock()
            .ok()
            .and_then(|g| g.dir().map(|d| d.to_path_buf()))
        else {
            return;
        };
        {
            let Ok(mut l) = self.logbook.lock() else {
                return;
            };
            if l.recorder.is_none()
                || l.land.as_ref().is_some_and(|(g, _)| *g == generation)
                || l.land_reading == Some(generation)
            {
                return;
            }
            l.land_reading = Some(generation);
        }
        let hub = self.clone();
        let _ = std::thread::Builder::new()
            .name("codex-land".into())
            .spawn(move || {
                let started = Instant::now();
                let mut land = std::collections::BTreeMap::new();
                for m in MapName::ALL {
                    let read = std::panic::catch_unwind(|| {
                        let bytes = std::fs::read(dir.join(format!("{}.bin", m.as_str()))).ok()?;
                        let mut g = crate::paths::Graph::from_bytes(&bytes).ok()?;
                        g.set_inside(crate::navigate::inside_ranges(Some(&dir), m));
                        Some(logbook::land_cells(&g))
                    });
                    if let Ok(Some(cells)) = read {
                        land.insert(m, cells);
                    }
                }
                hub.log(&format!(
                    "logbook: walkable ground of {} maps read for the explored share ({:.1}s)",
                    land.len(),
                    started.elapsed().as_secs_f32()
                ));
                if let Ok(mut l) = hub.logbook.lock() {
                    l.land = Some((generation, Arc::new(land)));
                    l.land_reading = None;
                    l.pending = true;
                }
            });
    }

    /// `GET /api/logbook`.
    pub fn logbook_view(&self) -> logbook::Overview {
        let live = self.live();
        let (land, who) = match self.logbook.lock() {
            Ok(l) => (
                l.land.as_ref().map(|(_, c)| c.clone()),
                l.recorder.as_ref().and_then(|r| r.character().cloned()),
            ),
            Err(_) => (None, None),
        };
        let explored = match (&land, &who) {
            (Some(land), Some(who)) => self
                .explored
                .lock()
                .ok()
                .filter(|e| e.character.as_ref() == Some(who))
                .map(|e| logbook::explored_pct(land, &e.data))
                .unwrap_or_default(),
            _ => Default::default(),
        };
        match self.logbook.lock() {
            Ok(l) => match l.recorder.as_ref() {
                Some(r) => r.overview(live.as_deref(), &explored),
                None => Recorder::default().overview(None, &explored),
            },
            Err(_) => Recorder::default().overview(None, &explored),
        }
    }

    fn with_logbook<R>(&self, f: impl FnOnce(&mut Recorder) -> R) -> Option<R> {
        let mut l = self.logbook.lock().ok()?;
        l.recorder.as_mut().map(f)
    }

    /// Changes the logbook's settings of the character in the game.
    pub fn set_logbook_settings(
        &self,
        change: SettingsChange,
    ) -> Result<logbook::Settings, String> {
        let s = self
            .with_logbook(|r| r.set_settings(change))
            .unwrap_or_else(|| Err("the logbook is not kept".into()))?;
        self.logbook_off.store(!s.record, Ordering::Relaxed);
        self.kills_off.store(!s.kills, Ordering::Relaxed);
        self.logbook_changed();
        Ok(s)
    }

    /// Forgets the trail, the journey or all of the character's logbook.
    pub fn forget_logbook(&self, what: &str) -> Result<(), String> {
        self.with_logbook(|r| {
            let out = r.forget(what, now_ms());
            (out, r.take_log())
        })
        .map(|(out, notes)| {
            for n in notes {
                self.log(&n);
            }
            out
        })
        .unwrap_or_else(|| Err("the logbook is not kept".into()))?;
        self.logbook_changed();
        Ok(())
    }

    /// The path graphs' status; once ready, `dir` is their folder.
    pub fn set_paths(&self, status: PathsStatus, dir: Option<PathBuf>) {
        if let Some(dir) = dir
            && let Ok(mut g) = self.graphs.lock()
        {
            g.set_dir(Some(dir));
        }
        if let Ok(mut s) = self.state.lock() {
            s.path.status = status;
            s.path_rev += 1;
            self.changed.notify_all();
        }
    }

    pub fn paths_status(&self) -> PathsStatus {
        self.state
            .lock()
            .map(|s| s.path.status.clone())
            .unwrap_or_default()
    }

    /// A map's path graph (read on first use) and the graphs' generation.
    pub fn graph(&self, map: MapName) -> (Option<Arc<crate::paths::Graph>>, u64) {
        let log = |m: &str| self.log(m);
        self.graphs
            .lock()
            .map(|mut g| (g.get(map, &log), g.generation))
            .unwrap_or((None, 0))
    }

    /// The graphs joined at the connections between the maps (made on
    /// first use), for paths from one map to another.
    pub fn world(&self) -> Option<Arc<crate::paths::World>> {
        let log = |m: &str| self.log(m);
        self.graphs.lock().ok().and_then(|mut g| g.world(&log))
    }

    /// The spiritsprings of the maps (`/api/path/springs`), once the
    /// walking graphs are built.
    pub fn springs(&self) -> Option<Arc<Vec<u8>>> {
        self.graphs.lock().ok().and_then(|g| g.springs())
    }

    /// The event flags and key items the gates of the graphs read so far
    /// read (stage 57), for the DLL's world-state watch. Never waits for
    /// a graph to be read.
    pub fn gate_watch(&self) -> (Vec<u32>, Vec<u32>) {
        self.gate_watch
            .lock()
            .map(|w| w.clone())
            .unwrap_or_default()
    }

    /// The player's world state as the DLL read it (stage 57), taken by
    /// the path thread: when it opens or closes a way, the graphs follow
    /// and the paths are found again.
    pub fn set_world_state(&self, state: crate::ways::WorldState) {
        if let Ok(mut w) = self.world_pending.lock() {
            *w = Some(state);
        }
    }

    /// Takes the world state the DLL read last into the graphs (the path
    /// thread). Returns whether a way opened or closed.
    pub fn take_world_state(&self) -> bool {
        let pending = self.world_pending.lock().ok().and_then(|mut w| w.take());
        let (changed, watch) = match self.graphs.lock() {
            Ok(mut g) => {
                let changed = pending.is_some_and(|s| g.set_state(s));
                (changed, g.watched())
            }
            Err(_) => return false,
        };
        if let Ok(mut w) = self.gate_watch.lock()
            && *w != watch
        {
            *w = watch;
        }
        changed
    }

    /// The player's world state the graphs follow.
    pub fn world_state(&self) -> crate::ways::WorldState {
        self.graphs
            .lock()
            .map(|g| g.state().clone())
            .unwrap_or_default()
    }

    /// A map's graph as read (every way open) and the world state.
    fn raw_graph(
        &self,
        map: MapName,
    ) -> (Option<Arc<crate::paths::Graph>>, crate::ways::WorldState) {
        let log = |m: &str| self.log(m);
        self.graphs
            .lock()
            .map(|mut g| (g.raw(map, &log), g.state().clone()))
            .unwrap_or_default()
    }

    fn graph_generation(&self) -> u64 {
        self.graphs.lock().map(|g| g.generation).unwrap_or(0)
    }

    /// The current path to the next waypoint.
    pub fn set_path(&self, path: Option<PathInfo>) {
        if let Ok(mut s) = self.state.lock() {
            s.path.path = path;
            s.path_rev += 1;
            self.changed.notify_all();
        }
    }

    /// The path thread's counters (no event: they change nothing shown).
    fn set_path_counts(&self, searches: u64, kept_same: u64) {
        if let Ok(mut s) = self.state.lock() {
            s.path.searches = searches;
            s.path.kept_same = kept_same;
        }
    }

    pub fn path_view(&self) -> PathView {
        self.state
            .lock()
            .map(|s| s.path.clone())
            .unwrap_or_default()
    }

    /// The game's map conversion rows (the DLL, once it read them).
    pub fn set_conversions(&self, rows: Vec<LegacyConv>) {
        if let Ok(mut c) = self.conversions.lock() {
            *c = Some(rows);
        }
    }

    pub fn conversions(&self) -> Option<Vec<LegacyConv>> {
        self.conversions.lock().ok().and_then(|c| c.clone())
    }

    /// Why a LAN connection may no longer be served, if it may not.
    fn revoked(&self, device: Option<&str>) -> Option<&'static str> {
        self.with_lan(|l| {
            if !l.enabled() {
                Some("lan_off")
            } else if device.is_some_and(|id| !l.has_device(id)) {
                Some("removed")
            } else {
                None
            }
        })
        .unwrap_or(Some("lan_off"))
    }

    /// Keeps a LAN connection's socket until the guard is dropped.
    fn register(&self, stream: &TcpStream, device: Option<&str>) -> ConnGuard<'_> {
        let id = self.next_conn.fetch_add(1, Ordering::Relaxed);
        if let (Ok(mut conns), Ok(stream)) = (self.conns.lock(), stream.try_clone()) {
            conns.push(OpenConn {
                id,
                device: device.map(String::from),
                stream,
            });
        }
        ConnGuard { hub: self, id }
    }
}

struct ConnGuard<'a> {
    hub: &'a Hub,
    id: u64,
}

impl Drop for ConnGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut conns) = self.hub.conns.lock() {
            conns.retain(|c| c.id != self.id);
        }
    }
}

/// Ends the open connections of devices that were removed, or of every
/// LAN device when LAN access went off. Event streams first get a moment
/// to send `bye`, so the page can tell why.
fn cut_off(hub: &Arc<Hub>) {
    hub.lan_changed();
    let hub = hub.clone();
    let _ = std::thread::Builder::new()
        .name("codex-cutoff".into())
        .spawn(move || {
            std::thread::sleep(CUT_OFF_GRACE);
            let Ok(conns) = hub.conns.lock() else { return };
            for c in conns.iter() {
                if hub.revoked(c.device.as_deref()).is_some() {
                    let _ = c.stream.shutdown(std::net::Shutdown::Both);
                }
            }
        });
}

/// Starts the thread that ticks off waypoints of the active route as the
/// player reaches them, from the live position on the player's map. It runs beside
/// the game, so progress counts with no page open.
pub fn start_progress(hub: Arc<Hub>) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("codex-progress".into())
        .spawn(move || {
            let mut seq = 0;
            let mut watch = crate::store::GraceWatch::default();
            loop {
                let Some((new_seq, p)) = hub.wait_position(seq, PROGRESS_TICK) else {
                    hub.observe_explored(None);
                    hub.observe_death();
                    hub.observe_logbook(None);
                    hub.read_land();
                    continue;
                };
                seq = new_seq;
                hub.observe_explored(Some(&p));
                // Inside a small dungeon the waypoints on the player's
                // floor are reached too (those put on what lies in it).
                let height = height_of(&p);
                let mut changed = false;
                if let Some(m) = p.walking().filter(|_| p.status == Status::Tracking) {
                    changed = hub.with_store(|s| s.observe_at(m.name, m.x, m.y, height, p.unix_ms))
                        == Some(true);
                    // A waypoint put on a Site of Grace: reached when the
                    // grace is lit while it is the next one.
                    changed |= observe_grace(&hub, &mut watch, [m.x, m.y], m.name, p.unix_ms);
                }
                if changed {
                    hub.data_changed();
                }
                // After the progress: a death is told from where the
                // player is after the respawn.
                hub.observe_death();
                // After the progress: a waypoint reached now is in the
                // journey at once.
                hub.observe_logbook(Some(&p));
                hub.update_guide(&p);
            }
        })?;
    Ok(())
}

/// The player's height and small dungeon, for the reach rule.
pub fn height_of(p: &Position) -> crate::store::Height {
    let inside = p.map.is_none_or(|m| !m.live);
    let block = crate::coords::BlockId::parse(&p.block)
        .filter(|b| inside && crate::coords::DUNGEON_AREAS.contains(&b.area()));
    crate::store::Height {
        h: p.global.as_ref().map(|g| g.y),
        inside,
        dungeon: block.map(|b| (b.area(), b.block())),
    }
}

/// Ticks off the next waypoint when the grace it was put on was lit while
/// it was the next one, with the player at `at` on `map`, near it. Nothing
/// before the save's flags were read.
fn observe_grace(
    hub: &Hub,
    watch: &mut crate::store::GraceWatch,
    at: [f32; 2],
    map: MapName,
    unix_ms: u64,
) -> bool {
    let Some(flags) = hub.picked() else {
        return false;
    };
    let near = |s: &mut Store| {
        let next = s.next_waypoint()?;
        let w = next.waypoint;
        let d2 = (w.x - at[0]).powi(2) + (w.y - at[1]).powi(2);
        (w.map == map && d2 <= crate::store::GRACE_NEAR_M.powi(2))
            .then(|| s.next_grace())
            .flatten()
    };
    let next = hub.with_store(near).flatten();
    if !watch.step(next.as_ref(), |f| flags.binary_search(&f).is_ok()) {
        return false;
    }
    let Some((route, waypoint, _)) = next else {
        return false;
    };
    hub.with_store(|s| s.reach_next(&route, waypoint, unix_ms)) == Some(true)
}

/// How often the path thread looks at the position.
const PATH_TICK: Duration = Duration::from_millis(200);

/// A walking path as the in-game guide follows it.
struct WalkingPath {
    points: Vec<MapPoint>,
    /// Each point's height (0 when unknown).
    heights: Vec<f32>,
    /// Where it turns at a waypoint just reached.
    corner: Option<crate::navigate::Corner>,
    /// It ends short of the waypoint.
    ends_short: bool,
}

/// Starts the thread that keeps the walking path to the active route's
/// next waypoint up to date (`navigate`), beside the game: it reads the
/// latest position five times a second and searches only when needed.
pub fn start_paths(hub: Arc<Hub>) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("codex-paths".into())
        .spawn(move || {
            let mut follower = Follower::default();
            let started = Instant::now();
            let mut panics = 0;
            loop {
                std::thread::sleep(PATH_TICK);
                let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    path_step(&hub, &mut follower, started)
                }));
                if step.is_err() {
                    // Never again after a few: the page keeps the straight
                    // distance it has.
                    panics += 1;
                    hub.log("paths: the path search crashed (caught)");
                    follower = Follower::default();
                    if panics >= 3 {
                        hub.set_path(None);
                        hub.log("paths: stopped after repeated crashes");
                        return;
                    }
                }
            }
        })?;
    Ok(())
}

/// Keeps the walking paths of the legs after the next waypoint
/// (`navigate::Onward`) for the golden line: searched once the player
/// is near the waypoint, and again only when the route's waypoints
/// there or the graphs change.
fn onward_step(hub: &Hub, here: Option<&Here>) {
    use crate::navigate::{ONWARD_NEAR_M, Onward};
    let Some(next) = hub.with_store(|s| s.next_waypoint()).flatten() else {
        return;
    };
    let w = &next.waypoint;
    let near = here
        .is_some_and(|h| h.map == w.map && (h.at[0] - w.x).hypot(h.at[1] - w.y) <= ONWARD_NEAR_M);
    if !near || next.onward.is_empty() {
        return;
    }
    let (graph, generation) = hub.graph(w.map);
    let Some(graph) = graph else { return };
    let key = Onward::key_of(&next, generation);
    let have = hub
        .state
        .lock()
        .ok()
        .and_then(|s| s.path.onward.as_ref().map(|o| o.key == key));
    if have == Some(true) {
        return;
    }
    let onward = crate::navigate::onward_legs(&graph, &next, generation);
    hub.log(&format!(
        "legs after waypoint {} of {}: {} along their walking paths ({} points, {:.1} ms)",
        w.id,
        next.route,
        onward.legs.len(),
        onward.legs.iter().map(Vec::len).sum::<usize>(),
        onward.millis
    ));
    if let Ok(mut s) = hub.state.lock() {
        s.path.onward = Some(onward);
    }
}

fn path_step(hub: &Hub, follower: &mut Follower, started: Instant) {
    if hub.take_world_state() {
        let s = hub.world_state();
        hub.log(&format!(
            "world state: ways opened or closed ({} of the gates' flags on, {} of their keys held); paths found again",
            s.flags.len(),
            s.items.len()
        ));
    }
    let here = hub.latest().as_ref().and_then(Here::of);
    onward_step(hub, here.as_ref());
    let target = hub.with_store(|s| Target::next(s)).flatten();
    let generation = hub.graph_generation();
    let now = started.elapsed().as_secs_f64();
    match follower.step(here, target.as_ref(), generation, now) {
        Step::Keep => {
            // Round a waypoint just reached: once passed, the way goes on.
            if follower.corner_step(here) {
                hub.set_path(follower.current().cloned());
            }
        }
        Step::Clear => {
            follower.clear();
            hub.set_path(None);
        }
        Step::Find(here, target) => {
            let (graph, generation) = hub.graph(here.map);
            // The joined graphs only when they may be needed: the waypoint
            // on another map, or (decided in the search) not reached on
            // the player's own.
            let world = hub.world();
            let was = follower
                .current()
                .map(|p| (p.target.clone(), p.found, p.reason));
            let seq_was = follower.current().map(|p| p.seq);
            // The waypoint just reached early: the way goes on round it
            // (stage 31), else the search from the player.
            let reached = hub.with_store(|s| s.just_reached()).flatten();
            let turned = follower
                .turn(here, &target, reached, graph.as_deref(), generation)
                .cloned();
            let mut info = match turned {
                Some(info) => info,
                None => follower
                    .find(here, target, graph.as_deref(), world.as_deref(), generation)
                    .clone(),
            };
            // A way closed in the player's world: say what opens it.
            let (raw, state) = hub.raw_graph(here.map);
            info.world_state = state.known;
            if let Some(raw) = raw {
                crate::navigate::explain_closed(&mut info, &raw, &here, &state);
            }
            hub.set_path_counts(follower.searches, follower.kept_same);
            // The old way again: nothing changes for the page or the guide.
            if seq_was == Some(info.seq) {
                return;
            }
            if was != Some((info.target.clone(), info.found, info.reason)) {
                hub.log(&format!(
                    "path to waypoint {} of {} on the {} map: {} ({:.0} m, straight {:.0} m, \
                     {} points, {:.1} ms)",
                    info.target.waypoint,
                    info.target.route,
                    info.map.as_str(),
                    if !info.via.is_empty() {
                        "walking path through a connection"
                    } else if info.corner.is_some() {
                        "walking path on round the waypoint reached"
                    } else if info.found {
                        "walking path"
                    } else {
                        info.reason.unwrap_or("none")
                    },
                    info.length_m,
                    info.straight_m,
                    info.points.len(),
                    info.millis
                ));
            }
            if let Some(b) = info.blocked.as_ref().or(info.shorter_closed.as_ref()) {
                hub.log(&format!(
                    "path to waypoint {}: {} way closed at gate {} ({}): {}",
                    info.target.waypoint,
                    if info.blocked.is_some() {
                        "the"
                    } else {
                        "a shorter"
                    },
                    b.id,
                    b.kind.as_str(),
                    b.says
                ));
            }
            hub.set_path(Some(info));
        }
    }
}

/// Starts the server on `addr` (a loopback address) in a background thread
/// and returns the bound address (useful with port 0 in tests). With LAN
/// access on, it then listens on all interfaces on the same port too.
///
/// Fails if the port is taken (another program, or a second copy of the
/// mod); the caller may try again later.
pub fn start(addr: &str, hub: Arc<Hub>, assets: Assets) -> std::io::Result<SocketAddr> {
    start_with(addr, hub, assets, Ipv4Addr::UNSPECIFIED)
}

fn start_with(
    addr: &str,
    hub: Arc<Hub>,
    assets: Assets,
    all_ip: Ipv4Addr,
) -> std::io::Result<SocketAddr> {
    let addr: SocketAddr = addr
        .parse()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let (listener, exclusive) = bind_listener(addr, true)?;
    let local = listener.local_addr()?;
    let accept = spawn_accept(listener, hub.clone(), assets, local.port())?;
    hub.log(&format!(
        "listening on {local}{}",
        if exclusive { " (exclusive)" } else { "" }
    ));
    if let Ok(mut l) = hub.lan.lock() {
        l.port = local.port();
    }
    if let Ok(mut l) = hub.listening.lock() {
        let unspecified = local.ip().is_unspecified();
        *l = Some(Listening {
            port: local.port(),
            assets,
            local: None,
            all: None,
            all_ip,
        });
        if let Some(l) = l.as_mut() {
            if unspecified {
                l.all = Some(accept);
            } else {
                l.local = Some(accept);
            }
        }
    }
    apply_listener(&hub);
    Ok(local)
}

fn spawn_accept(
    listener: TcpListener,
    hub: Arc<Hub>,
    assets: Assets,
    port: u16,
) -> std::io::Result<Accept> {
    // Non-blocking, looked at every few milliseconds: a blocked `accept`
    // could only be woken by a connection to this very listener, and next
    // to the loopback listener (Windows) a connection to 127.0.0.1 would
    // reach the other one.
    listener.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let (done_tx, done) = mpsc::channel();
    let stopping = stop.clone();
    std::thread::Builder::new()
        .name("codex-server".into())
        .spawn(move || {
            while !stopping.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, peer)) => {
                        // Accepted sockets inherit non-blocking on Windows.
                        if stream.set_nonblocking(false).is_err() {
                            continue;
                        }
                        let hub = hub.clone();
                        let _ = std::thread::Builder::new().name("codex-conn".into()).spawn(
                            move || {
                                let _ = handle(stream, peer, &hub, assets, port);
                            },
                        );
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(ACCEPT_POLL)
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
            drop(listener);
            let _ = done_tx.send(());
        })?;
    Ok(Accept { stop, done })
}

impl Accept {
    /// Closes the listening socket and waits until it is closed.
    fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.done.recv_timeout(Duration::from_secs(2));
    }
}

/// Binds and listens. `exclusive` asks Windows for `SO_EXCLUSIVEADDRUSE`
/// (no other socket may bind the port on this address or a more specific
/// one while it is open); the answer says whether it was set. Elsewhere
/// it is a plain bind: Linux never lets another program bind a port that
/// is listening.
#[cfg(not(windows))]
fn bind_listener(addr: SocketAddr, _exclusive: bool) -> std::io::Result<(TcpListener, bool)> {
    Ok((TcpListener::bind(addr)?, false))
}

#[cfg(windows)]
fn bind_listener(addr: SocketAddr, exclusive: bool) -> std::io::Result<(TcpListener, bool)> {
    use std::os::windows::io::FromRawSocket;
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, IN_ADDR, IN_ADDR_0, INVALID_SOCKET, IPPROTO_TCP, SO_EXCLUSIVEADDRUSE, SOCK_STREAM,
        SOCKADDR, SOCKADDR_IN, SOL_SOCKET, SOMAXCONN, WSA_FLAG_NO_HANDLE_INHERIT,
        WSA_FLAG_OVERLAPPED, WSADATA, WSAGetLastError, WSASocketW, WSAStartup, bind, closesocket,
        listen, setsockopt,
    };
    let SocketAddr::V4(v4) = addr else {
        // Only IPv4 is used; std does the rest.
        return Ok((TcpListener::bind(addr)?, false));
    };
    let last_error = || std::io::Error::from_raw_os_error(unsafe { WSAGetLastError() });
    // SAFETY: plain Winsock calls on a socket owned here until it is handed
    // to `TcpListener`, which then closes it.
    unsafe {
        // Winsock counts start-ups; std makes its own on first use.
        let mut data: WSADATA = std::mem::zeroed();
        if WSAStartup(0x0202, &mut data) != 0 {
            return Err(last_error());
        }
        let s = WSASocketW(
            AF_INET as i32,
            SOCK_STREAM,
            IPPROTO_TCP,
            std::ptr::null(),
            0,
            WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT,
        );
        if s == INVALID_SOCKET {
            return Err(last_error());
        }
        let fail = |s| {
            let e = last_error();
            closesocket(s);
            Err(e)
        };
        let on: i32 = 1;
        let excl = exclusive
            && setsockopt(
                s,
                SOL_SOCKET,
                SO_EXCLUSIVEADDRUSE,
                &on as *const i32 as *const u8,
                std::mem::size_of::<i32>() as i32,
            ) == 0;
        let sa = SOCKADDR_IN {
            sin_family: AF_INET,
            sin_port: v4.port().to_be(),
            sin_addr: IN_ADDR {
                S_un: IN_ADDR_0 {
                    S_addr: u32::from_ne_bytes(v4.ip().octets()),
                },
            },
            sin_zero: [0; 8],
        };
        if bind(
            s,
            &sa as *const SOCKADDR_IN as *const SOCKADDR,
            std::mem::size_of::<SOCKADDR_IN>() as i32,
        ) != 0
        {
            return fail(s);
        }
        if listen(s, SOMAXCONN as i32) != 0 {
            return fail(s);
        }
        Ok((TcpListener::from_raw_socket(s as u64), excl))
    }
}

/// Binds, retrying for a moment while the port is still being released.
fn bind_retry(addr: SocketAddr, exclusive: bool) -> std::io::Result<(TcpListener, bool)> {
    let mut tries = 0;
    loop {
        match bind_listener(addr, exclusive) {
            Ok(l) => return Ok(l),
            Err(e) if tries >= 20 => return Err(e),
            Err(_) => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// Makes the listeners follow the LAN setting: loopback only when off,
/// all interfaces too when on. On Windows the all-interfaces listener
/// opens next to the loopback one, which stays. Linux (and so Wine)
/// refuses 0.0.0.0:p while 127.0.0.1:p listens, so there one replaces the
/// other. If all interfaces cannot be had, the loopback listener stays or
/// comes back and the error is shown on the page.
fn apply_listener(hub: &Arc<Hub>) {
    let want_lan = hub.lan_enabled();
    let side_by_side = hub.platform() == Platform::Windows;
    let Ok(mut guard) = hub.listening.lock() else {
        return;
    };
    let Some(l) = guard.as_mut() else {
        return; // Not started yet; `start` applies the setting.
    };
    let open = |l: &Listening, ip: Ipv4Addr, exclusive: bool| {
        bind_retry(SocketAddr::from((ip, l.port)), exclusive).and_then(|(listener, excl)| {
            Ok((spawn_accept(listener, hub.clone(), l.assets, l.port)?, excl))
        })
    };
    let mut errors = Vec::new();
    let mut changed = false;
    if want_lan && l.all.is_none() {
        if !side_by_side && let Some(a) = l.local.take() {
            a.stop();
        }
        changed = true;
        match open(l, l.all_ip, false) {
            Ok((a, _)) => l.all = Some(a),
            Err(e) => errors.push(format!("could not listen on {}:{}: {e}", l.all_ip, l.port)),
        }
    } else if !want_lan && let Some(a) = l.all.take() {
        a.stop();
        changed = true;
    }
    if l.local.is_none() && (side_by_side || l.all.is_none()) {
        changed = true;
        match open(l, Ipv4Addr::LOCALHOST, true) {
            Ok((a, excl)) => {
                l.local = Some(a);
                if excl {
                    hub.log(&format!("listening on 127.0.0.1:{} (exclusive)", l.port));
                }
            }
            Err(e) => errors.push(format!(
                "the page is not served: could not listen on 127.0.0.1:{}: {e}",
                l.port
            )),
        }
    }
    if changed {
        let on: Vec<String> = [
            l.local.as_ref().map(|_| "127.0.0.1".to_string()),
            l.all.as_ref().map(|_| l.all_ip.to_string()),
        ]
        .into_iter()
        .flatten()
        .collect();
        hub.log(&format!(
            "listening on {} port {}",
            on.join(" and "),
            l.port
        ));
    }
    let error = (!errors.is_empty()).then(|| errors.join("; "));
    if let Some(e) = &error {
        hub.log(e);
    }
    let _ = hub.with_lan(|lan| lan.listen_error = error);
}

/// Switches LAN access (PC page), cutting LAN devices off when it goes off.
fn set_lan(hub: &Arc<Hub>, on: bool) -> Result<(), String> {
    hub.with_lan(|l| l.set_enabled(on, now_ms()))
        .unwrap_or_else(|| Err("LAN state unavailable".into()))?;
    hub.log(if on {
        "LAN access switched on"
    } else {
        "LAN access switched off"
    });
    apply_listener(hub);
    cut_off(hub);
    Ok(())
}

#[derive(Default)]
struct Request {
    method: String,
    path: String,
    host: Option<String>,
    origin: Option<String>,
    content_type: Option<String>,
    content_length: Option<usize>,
    cookies: Vec<String>,
    body: Vec<u8>,
}

impl Request {
    /// The device token from the `codex_device` cookie(s).
    fn device_tokens(&self) -> impl Iterator<Item = &str> {
        self.cookies
            .iter()
            .flat_map(|h| h.split(';'))
            .filter_map(|c| c.trim().split_once('='))
            .filter(|(name, _)| *name == lan::COOKIE)
            .map(|(_, value)| value.trim())
    }
}

enum ReadError {
    Io(std::io::Error),
    TooLarge,
    BadLength,
}

fn read_request(stream: &TcpStream) -> Result<Request, ReadError> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(ReadError::Io)?;
    let mut reader = BufReader::new(stream.try_clone().map_err(ReadError::Io)?);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(ReadError::Io)?;
    let mut parts = line.split_whitespace();
    let mut req = Request {
        method: parts.next().unwrap_or("").to_string(),
        path: parts.next().unwrap_or("").to_string(),
        ..Default::default()
    };
    let mut chunked = false;
    for _ in 0..100 {
        let mut header = String::new();
        if reader.read_line(&mut header).map_err(ReadError::Io)? == 0 || header.trim().is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        let value = value.trim().to_string();
        match name.trim().to_ascii_lowercase().as_str() {
            "host" => req.host = Some(value),
            "origin" => req.origin = Some(value),
            "content-type" => req.content_type = Some(value.to_ascii_lowercase()),
            "content-length" => {
                req.content_length = Some(value.parse().map_err(|_| ReadError::BadLength)?)
            }
            "transfer-encoding" => chunked = true,
            "cookie" => req.cookies.push(value),
            _ => {}
        }
    }
    if chunked {
        return Err(ReadError::BadLength);
    }
    let len = req.content_length.unwrap_or(0);
    if len > MAX_BODY {
        return Err(ReadError::TooLarge);
    }
    req.body = vec![0; len];
    reader.read_exact(&mut req.body).map_err(ReadError::Io)?;
    Ok(req)
}

/// This PC: the connection comes from a loopback address.
fn is_local(peer: IpAddr) -> bool {
    peer.to_canonical().is_loopback()
}

fn host_allowed(host: Option<&str>, port: u16) -> bool {
    let Some(host) = host else { return false };
    let name = host
        .strip_suffix(&format!(":{port}"))
        .unwrap_or(host)
        .to_ascii_lowercase();
    matches!(name.as_str(), "localhost" | "127.0.0.1" | "[::1]")
}

/// A LAN device must name this server by IP address and port: a DNS name
/// (rebinding) or a loopback name is refused.
fn lan_host_allowed(host: Option<&str>, port: u16) -> bool {
    host.and_then(|h| h.parse::<SocketAddr>().ok())
        .is_some_and(|a| a.port() == port)
}

/// May this request change data? Only from the page itself.
fn write_allowed(req: &Request) -> Result<(), &'static str> {
    if let Some(origin) = &req.origin {
        let own = req.host.as_deref().map(|h| format!("http://{h}"));
        if own.as_deref().map(str::to_ascii_lowercase) != Some(origin.to_ascii_lowercase()) {
            return Err("cross-origin request refused");
        }
    }
    if req.method != "DELETE"
        && !req
            .content_type
            .as_deref()
            .is_some_and(|t| t.starts_with("application/json"))
    {
        return Err("a JSON body is required");
    }
    Ok(())
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    respond_bytes(
        stream,
        status,
        content_type,
        body.as_bytes(),
        "no-store",
        "",
    )
}

fn respond_bytes(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    cache: &str,
    extra_headers: &str,
) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nX-Content-Type-Options: nosniff\r\n{extra_headers}Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn respond_json<T: Serialize>(stream: &mut TcpStream, status: &str, v: &T) -> std::io::Result<()> {
    let body = serde_json::to_string(v).unwrap_or_default();
    respond(stream, status, "application/json", &body)
}

fn respond_error(stream: &mut TcpStream, status: &str, message: &str) -> std::io::Result<()> {
    respond_json(stream, status, &serde_json::json!({ "error": message }))
}

fn device_cookie(token: &str) -> String {
    format!(
        "Set-Cookie: {}={token}; Max-Age={}; Path=/; HttpOnly; SameSite=Strict\r\n",
        lan::COOKIE,
        lan::COOKIE_MAX_AGE_S
    )
}

/// Parses `/map/[<map>/]<z>/<x>_<y>.jpg` into the map and the numbers,
/// refusing anything else. Without a map name it is the overworld.
fn tile_request(path: &str) -> Option<(MapName, i32, u32, u32)> {
    let rest = path.strip_prefix("/map/")?;
    let (first, after) = rest.split_once('/')?;
    let (map, rest) = match MapName::parse(first) {
        Some(m) => (m, after),
        None => (MapName::Overworld, rest),
    };
    let (z, file) = rest.split_once('/')?;
    let (x, y) = file.strip_suffix(".jpg")?.split_once('_')?;
    let num = |s: &str| {
        (!s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let z_abs = num(z.strip_prefix('-').unwrap_or(z))?;
    if z_abs > 16 || (z_abs != 0 && !z.starts_with('-')) {
        return None;
    }
    Some((map, -(z_abs as i32), num(x)?, num(y)?))
}

/// The file `/dungeons/<name>` asks for: a plan (`m30_02.json`) or a
/// floor's picture (`m30_02_1.png`), nothing else.
fn dungeon_request(path: &str) -> Option<(&str, &'static str)> {
    let name = path.strip_prefix("/dungeons/")?;
    let (stem, ext) = name.rsplit_once('.')?;
    let b = stem.as_bytes();
    let block = b.len() >= 6
        && b[0] == b'm'
        && b[1..3].iter().all(u8::is_ascii_digit)
        && b[3] == b'_'
        && b[4..6].iter().all(u8::is_ascii_digit);
    let floor = &stem[6.min(stem.len())..];
    match ext {
        "json" if block && floor.is_empty() => Some((name, "application/json")),
        "png"
            if block
                && floor.len() >= 2
                && floor.len() <= 3
                && floor.starts_with('_')
                && floor[1..].bytes().all(|c| c.is_ascii_digit()) =>
        {
            Some((name, "image/png"))
        }
        _ => None,
    }
}

fn serve_dungeon(stream: &mut TcpStream, hub: &Hub, path: &str) -> std::io::Result<()> {
    let file = dungeon_request(path).and_then(|(name, content_type)| {
        let bytes = std::fs::read(hub.dungeons_dir()?.join(name)).ok()?;
        Some((bytes, content_type))
    });
    match file {
        // The page asks with the build's id: a file never changes.
        Some((bytes, content_type)) => respond_bytes(
            stream,
            "200 OK",
            content_type,
            &bytes,
            "public, max-age=604800, immutable",
            "",
        ),
        None => respond(stream, "404 Not Found", "text/plain", "no such plan\n"),
    }
}

/// The file `/icons/<name>` asks for: a sheet (`items-64.png`) or a
/// manifest (`items.json`) by its plain name, nothing else.
fn icon_request(path: &str) -> Option<(&str, &'static str)> {
    let name = path.strip_prefix("/icons/")?;
    let (stem, ext) = name.rsplit_once('.')?;
    let plain = !stem.is_empty()
        && stem.len() <= 40
        && stem
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let content_type = match ext {
        "png" => "image/png",
        "json" => "application/json",
        _ => return None,
    };
    plain.then_some((name, content_type))
}

fn serve_icon(stream: &mut TcpStream, hub: &Hub, path: &str) -> std::io::Result<()> {
    let file = icon_request(path).and_then(|(name, content_type)| {
        let bytes = std::fs::read(hub.icons_dir()?.join(name)).ok()?;
        Some((bytes, content_type))
    });
    match file {
        // A sheet's URL carries its build id, so it never changes.
        Some((bytes, "image/png")) => respond_bytes(
            stream,
            "200 OK",
            "image/png",
            &bytes,
            "public, max-age=604800, immutable",
            "",
        ),
        Some((bytes, content_type)) => {
            respond_bytes(stream, "200 OK", content_type, &bytes, "no-store", "")
        }
        None => respond(stream, "404 Not Found", "text/plain", "no such icon file\n"),
    }
}

/// `GET /api/details/item?t=<type>&id=<id>` and `GET /api/icon?id=<id>`:
/// asked of the DLL's [`ItemLookup`].
fn serve_lookup(stream: &mut TcpStream, hub: &Hub, path: &str, query: &str) -> std::io::Result<()> {
    let arg = |name: &str| {
        query
            .split('&')
            .find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))
    };
    let icon = path == "/api/icon";
    let id = arg("id").and_then(|v| v.parse::<i64>().ok());
    let answer = match (hub.item_lookup(), id) {
        (_, None) => Lookup::Bad("id: a number".into()),
        (None, _) => Lookup::NotReady("the game's item data is not read yet".into()),
        (Some(l), Some(id)) if icon => match u32::try_from(id) {
            Ok(id) if id > 0 => l.icon(id),
            _ => Lookup::Bad("id: an icon id".into()),
        },
        (Some(l), Some(id)) => match (arg("t"), i32::try_from(id)) {
            (Some(t), Ok(id)) if !t.is_empty() && t.len() <= 20 => l.item(t, id),
            _ => Lookup::Bad("t: an item type, id: an item id".into()),
        },
    };
    match answer {
        // An icon id's picture changes only with the game or a mod.
        Lookup::Found(png) if icon => respond_bytes(
            stream,
            "200 OK",
            "image/png",
            &png,
            "public, max-age=3600",
            "",
        ),
        Lookup::Found(json) => {
            respond_bytes(stream, "200 OK", "application/json", &json, "no-store", "")
        }
        Lookup::Unknown(e) => respond_error(stream, "404 Not Found", &e),
        Lookup::NotReady(e) => respond_error(stream, "503 Service Unavailable", &e),
        Lookup::Bad(e) => respond_error(stream, "400 Bad Request", &e),
    }
}

fn handle_items_settings(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    match req.method.as_str() {
        "GET" => respond_json(stream, "200 OK", &hub.items_settings()),
        "PUT" => {
            let settings: ItemsSettings = match serde_json::from_slice(&req.body) {
                Ok(s) => s,
                Err(e) => {
                    return respond_error(stream, "400 Bad Request", &format!("bad settings: {e}"));
                }
            };
            match hub.set_items_settings(settings) {
                Ok(()) => respond_json(stream, "200 OK", &hub.items_settings()),
                Err(e) => respond_error(stream, "400 Bad Request", &e),
            }
        }
        _ => respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            "method not allowed\n",
        ),
    }
}

#[derive(serde::Deserialize)]
struct ExploredSwitch {
    record: bool,
}

/// `GET /api/explored`: the explored map of the character in the game;
/// `PUT` `{"record": bool}` switches recording; `DELETE` forgets the
/// character's explored map.
fn handle_explored(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    let view = |stream: &mut TcpStream| respond_json(stream, "200 OK", &hub.explored_view().0);
    match req.method.as_str() {
        "GET" => view(stream),
        "PUT" => match serde_json::from_slice::<ExploredSwitch>(&req.body) {
            Ok(s) => match hub.set_explored_recording(s.record) {
                Ok(()) => view(stream),
                Err(e) => respond_error(stream, "500 Internal Server Error", &e),
            },
            Err(e) => respond_error(stream, "400 Bad Request", &format!("bad setting: {e}")),
        },
        "DELETE" => match hub.forget_explored() {
            Ok(()) => view(stream),
            Err(e) => respond_error(stream, "409 Conflict", &e),
        },
        _ => respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            "method not allowed\n",
        ),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TravelRequest {
    /// The lit flag of the Site of Grace to travel to.
    grace: u32,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TravelSwitch {
    button: bool,
}

/// `GET /api/travel`: whether travel to a grace is offered, shown and
/// possible right now ([`TravelView`]); `POST` `{"grace": <lit flag>}`
/// asks the game for the travel ([`TravelAnswer`]; 409 with the reason
/// when it says no); `PUT` `{"button": bool}` shows or hides the page's
/// button.
fn handle_travel(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    match req.method.as_str() {
        "GET" => respond_json(stream, "200 OK", &hub.travel_view()),
        "POST" => match serde_json::from_slice::<TravelRequest>(&req.body) {
            Ok(t) => {
                let result = hub.travel(t.grace);
                let status = result.as_ref().err().map_or("200 OK", Refusal::status);
                respond_json(stream, status, &TravelAnswer::of(t.grace, &result))
            }
            Err(e) => respond_error(stream, "400 Bad Request", &format!("bad request: {e}")),
        },
        "PUT" => match serde_json::from_slice::<TravelSwitch>(&req.body) {
            Ok(s) => match hub.set_travel_button(s.button) {
                Ok(()) => respond_json(stream, "200 OK", &hub.travel_view()),
                Err(e) => respond_error(stream, "500 Internal Server Error", &e),
            },
            Err(e) => respond_error(stream, "400 Bad Request", &format!("bad setting: {e}")),
        },
        _ => respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            "method not allowed\n",
        ),
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ForgetRequest {
    what: String,
}

/// The logbook (`docs/logbook-api.md`): `GET /api/logbook` (the
/// overview), `GET /api/logbook/events?kinds=&from=&limit=` (the journey,
/// newest first), `GET /api/logbook/trail?map=&since=` (the walked trail),
/// `POST /api/logbook/settings` and `POST /api/logbook/forget`.
fn handle_logbook(
    stream: &mut TcpStream,
    hub: &Hub,
    req: &Request,
    path: &str,
    query: &str,
) -> std::io::Result<()> {
    let arg = |name: &str| {
        query
            .split('&')
            .find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))
            .filter(|v| !v.is_empty())
    };
    let not_allowed = |stream: &mut TcpStream| {
        respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            "method not allowed\n",
        )
    };
    match path {
        "/api/logbook" if req.method == "GET" => {
            respond_json(stream, "200 OK", &hub.logbook_view())
        }
        "/api/logbook/events" if req.method == "GET" => {
            let kinds_text = arg("kinds").map(|k| k.replace("%2C", ",").replace("%2c", ","));
            let kinds: Vec<&str> = kinds_text
                .as_deref()
                .map(|k| k.split(',').filter(|k| !k.is_empty()).collect())
                .unwrap_or_default();
            if let Some(bad) = kinds.iter().find(|k| !logbook::KINDS.contains(k)) {
                return respond_error(stream, "400 Bad Request", &format!("unknown kind {bad:?}"));
            }
            let from = match arg("from").map(str::parse::<u64>) {
                None => None,
                Some(Ok(v)) => Some(v),
                Some(Err(_)) => {
                    return respond_error(stream, "400 Bad Request", "from: a time in ms");
                }
            };
            let limit = match arg("limit").map(str::parse::<usize>) {
                None => 200,
                Some(Ok(v)) if (1..=logbook::MAX_PAGE).contains(&v) => v,
                _ => {
                    return respond_error(
                        stream,
                        "400 Bad Request",
                        &format!("limit: 1 to {}", logbook::MAX_PAGE),
                    );
                }
            };
            let page = hub
                .with_logbook(|r| r.events(&kinds, from, limit))
                .unwrap_or(logbook::EventsPage {
                    events: Vec::new(),
                    more: false,
                });
            respond_json(stream, "200 OK", &page)
        }
        "/api/logbook/trail" if req.method == "GET" => {
            let Some(map) = arg("map").and_then(MapName::parse) else {
                return respond_error(stream, "400 Bad Request", "unknown map");
            };
            let since = match arg("since").map(str::parse::<u64>) {
                None => None,
                Some(Ok(v)) => Some(v),
                Some(Err(_)) => {
                    return respond_error(stream, "400 Bad Request", "since: a time in ms");
                }
            };
            let view = hub
                .with_logbook(|r| r.trail(map, since))
                .unwrap_or(logbook::TrailView {
                    map,
                    pieces: Vec::new(),
                });
            respond_json(stream, "200 OK", &view)
        }
        "/api/logbook/settings" if req.method == "POST" => {
            match serde_json::from_slice::<SettingsChange>(&req.body) {
                Ok(change) => match hub.set_logbook_settings(change) {
                    Ok(s) => respond_json(stream, "200 OK", &s),
                    Err(e) => respond_error(stream, "409 Conflict", &e),
                },
                Err(e) => respond_error(stream, "400 Bad Request", &format!("bad settings: {e}")),
            }
        }
        "/api/logbook/forget" if req.method == "POST" => {
            match serde_json::from_slice::<ForgetRequest>(&req.body) {
                Ok(f) if matches!(f.what.as_str(), "trail" | "journey" | "all") => {
                    match hub.forget_logbook(&f.what) {
                        Ok(()) => respond_json(stream, "200 OK", &hub.logbook_view()),
                        Err(e) => respond_error(stream, "409 Conflict", &e),
                    }
                }
                Ok(_) => respond_error(stream, "400 Bad Request", "what: trail, journey or all"),
                Err(e) => respond_error(stream, "400 Bad Request", &format!("bad request: {e}")),
            }
        }
        "/api/logbook"
        | "/api/logbook/events"
        | "/api/logbook/trail"
        | "/api/logbook/settings"
        | "/api/logbook/forget" => not_allowed(stream),
        _ => respond(stream, "404 Not Found", "text/plain", "not found\n"),
    }
}

fn serve_tile(stream: &mut TcpStream, hub: &Hub, path: &str) -> std::io::Result<()> {
    let file = tile_request(path).and_then(|(map, z, x, y)| {
        let dir = hub.map_dir(map)?;
        std::fs::read(dir.join(z.to_string()).join(format!("{x}_{y}.jpg"))).ok()
    });
    match file {
        // The URL carries the build id, so a tile never changes.
        Some(bytes) => respond_bytes(
            stream,
            "200 OK",
            "image/jpeg",
            &bytes,
            "public, max-age=604800, immutable",
            "",
        ),
        None => respond(stream, "404 Not Found", "text/plain", "no such tile\n"),
    }
}

/// The symbol id of `/places/symbol/<id>.png`, refusing anything else.
fn symbol_request(path: &str) -> Option<u16> {
    let id = path.strip_prefix("/places/symbol/")?.strip_suffix(".png")?;
    (!id.is_empty() && id.len() <= 5 && id.bytes().all(|b| b.is_ascii_digit()))
        .then(|| id.parse().ok())
        .flatten()
}

/// `/api/quests` (the status) and `/api/quests/list`.
fn serve_quests(stream: &mut TcpStream, hub: &Hub, path: &str) -> std::io::Result<()> {
    let q = hub.quests();
    match path {
        "/api/quests" => respond_json(
            stream,
            "200 OK",
            &serde_json::json!({
                "state": q.state,
                "error": q.error,
                "build": q.build,
                "count": q.count,
            }),
        ),
        _ => match q.list {
            Some(b) => respond_bytes(stream, "200 OK", "application/json", &b, "no-store", ""),
            None => respond_error(stream, "404 Not Found", "the quests are not built"),
        },
    }
}

/// `/api/places` (the status), `/api/places/list`, `/api/places/symbols`
/// and `/places/symbol/<id>.png`.
fn serve_places(stream: &mut TcpStream, hub: &Hub, path: &str) -> std::io::Result<()> {
    let p = hub.places();
    let json = |stream: &mut TcpStream, bytes: Option<Arc<Vec<u8>>>, what: &str| match bytes {
        Some(b) => respond_bytes(stream, "200 OK", "application/json", &b, "no-store", ""),
        None => respond_error(stream, "404 Not Found", what),
    };
    match path {
        "/api/places" => respond_json(
            stream,
            "200 OK",
            &serde_json::json!({
                "state": p.state,
                "error": p.error,
                "build": p.build,
                "count": p.count,
                "symbols": p.symbols.is_some(),
            }),
        ),
        "/api/places/list" => json(stream, p.list, "the places are not built"),
        "/api/places/symbols" => json(stream, p.symbols, "the map symbols are not cut"),
        _ => {
            let file = symbol_request(path)
                .and_then(|id| std::fs::read(p.symbols_dir?.join(format!("{id}.png"))).ok());
            match file {
                // The URL carries the build id, so a picture never changes.
                Some(bytes) => respond_bytes(
                    stream,
                    "200 OK",
                    "image/png",
                    &bytes,
                    "public, max-age=604800, immutable",
                    "",
                ),
                None => respond(stream, "404 Not Found", "text/plain", "no such symbol\n"),
            }
        }
    }
}

/// Who sent a request.
#[derive(Clone, Debug, PartialEq)]
enum Who {
    /// A loopback peer: the PC the game runs on.
    Pc,
    /// A paired LAN device, by id.
    Device(String),
    /// A LAN device that is not paired.
    Stranger,
}

fn handle(
    mut stream: TcpStream,
    peer: SocketAddr,
    hub: &Arc<Hub>,
    assets: Assets,
    port: u16,
) -> std::io::Result<()> {
    let local = is_local(peer.ip());
    // Accepted just before LAN access went off: drop it unanswered.
    if !local && !hub.lan_enabled() {
        return Ok(());
    }
    let req = match read_request(&stream) {
        Ok(req) => req,
        Err(ReadError::Io(e)) => return Err(e),
        Err(ReadError::TooLarge) => {
            return respond_error(&mut stream, "413 Content Too Large", "request too large");
        }
        Err(ReadError::BadLength) => {
            return respond_error(&mut stream, "411 Length Required", "Content-Length needed");
        }
    };
    if local {
        if !host_allowed(req.host.as_deref(), port) {
            return respond(
                &mut stream,
                "403 Forbidden",
                "text/plain",
                "host not allowed\n",
            );
        }
        return route(stream, hub, assets, &req, Who::Pc, peer);
    }
    if !lan_host_allowed(req.host.as_deref(), port) {
        return respond(
            &mut stream,
            "403 Forbidden",
            "text/plain",
            "host not allowed\n",
        );
    }
    let now = now_ms();
    let device = hub
        .with_lan(|l| req.device_tokens().find_map(|t| l.check_token(t, now)))
        .flatten();
    let _conn = hub.register(&stream, device.as_deref());
    // Removed or switched off while this request was read.
    if hub.revoked(device.as_deref()).is_some() {
        return Ok(());
    }
    let who = device.map_or(Who::Stranger, Who::Device);
    route(stream, hub, assets, &req, who, peer)
}

fn find_asset(assets: Assets, path: &str) -> Option<&'static Asset> {
    assets
        .iter()
        .find(|a| a.path == path || (path == "/index.html" && a.path == "/"))
}

fn route(
    mut stream: TcpStream,
    hub: &Arc<Hub>,
    assets: Assets,
    req: &Request,
    who: Who,
    peer: SocketAddr,
) -> std::io::Result<()> {
    let path = req.path.split('?').next().unwrap_or("").to_string();
    let query = req.path.split_once('?').map_or("", |(_, q)| q);
    if req.method != "GET" {
        if !matches!(req.method.as_str(), "POST" | "PUT" | "DELETE") {
            return respond(
                &mut stream,
                "405 Method Not Allowed",
                "text/plain",
                "method not allowed\n",
            );
        }
        if let Err(why) = write_allowed(req) {
            return respond_error(&mut stream, "403 Forbidden", why);
        }
    }
    if path == "/api/session" && req.method == "GET" {
        return session(&mut stream, hub, req, &who, peer);
    }
    if who == Who::Stranger {
        return match (req.method.as_str(), path.as_str()) {
            ("GET", "/" | "/index.html") => match find_asset(assets, "/pair.html") {
                Some(a) => respond(&mut stream, "200 OK", a.content_type, a.body),
                None => respond(&mut stream, "404 Not Found", "text/plain", "not found\n"),
            },
            ("GET", p) if PAIRING_ASSETS.contains(&p) => match find_asset(assets, p) {
                Some(a) => respond(&mut stream, "200 OK", a.content_type, a.body),
                None => respond(&mut stream, "404 Not Found", "text/plain", "not found\n"),
            },
            ("POST", "/api/pair") => pair(&mut stream, hub, req, peer),
            _ => respond_error(&mut stream, "403 Forbidden", "this device is not paired"),
        };
    }
    if path == "/api/pair" {
        return respond_error(
            &mut stream,
            "400 Bad Request",
            "this device has access already",
        );
    }
    if path == "/api/lan" || path.starts_with("/api/lan/") {
        if who != Who::Pc {
            return respond_error(
                &mut stream,
                "403 Forbidden",
                "LAN access is managed on the PC only",
            );
        }
        return handle_lan(&mut stream, hub, req, &path, query);
    }
    if path == "/api/guide" {
        return handle_guide(&mut stream, hub, req);
    }
    if path == "/api/items/settings" {
        return handle_items_settings(&mut stream, hub, req);
    }
    if path == "/api/explored" {
        return handle_explored(&mut stream, hub, req);
    }
    if path == "/api/travel" {
        return handle_travel(&mut stream, hub, req);
    }
    if path == "/api/logbook" || path.starts_with("/api/logbook/") {
        return handle_logbook(&mut stream, hub, req, &path, query);
    }
    if path == "/api/path/order" {
        return order_paths(&mut stream, hub, req);
    }
    if req.method != "GET" {
        return handle_data(&mut stream, hub, req, &path);
    }
    if let Some(a) = find_asset(assets, &path) {
        return respond(&mut stream, "200 OK", a.content_type, a.body);
    }
    match path.as_str() {
        "/api/map" => respond_json(&mut stream, "200 OK", &hub.maps_view()),
        "/api/path" => respond_json(&mut stream, "200 OK", &hub.path_view()),
        "/api/path/plan" => plan_paths(&mut stream, hub, query),
        "/api/path/springs" => match hub.springs() {
            Some(b) => respond_bytes(
                &mut stream,
                "200 OK",
                "application/json",
                &b,
                "no-store",
                "",
            ),
            None => respond_error(&mut stream, "404 Not Found", "the paths are not built"),
        },
        "/api/items" => respond_json(&mut stream, "200 OK", &hub.items()),
        "/api/items/list" => match hub.items_file() {
            Some(bytes) => respond_bytes(
                &mut stream,
                "200 OK",
                "application/json",
                &bytes,
                "no-store",
                "",
            ),
            None => respond_error(&mut stream, "404 Not Found", "the item list is not built"),
        },
        "/api/items/picked" => {
            let picked = hub.picked();
            respond_json(
                &mut stream,
                "200 OK",
                &serde_json::json!({
                    "known": picked.is_some(),
                    "flags": picked.as_deref().map_or(&[][..], |v| &v[..]),
                }),
            )
        }
        "/api/position" => {
            let p = hub
                .latest()
                .unwrap_or_else(|| Position::with_status(Status::Starting, 0));
            respond_json(&mut stream, "200 OK", &p)
        }
        "/api/selftest" | "/api/tour" | "/api/walk" | "/api/game" | "/api/pickup"
        | "/api/guidetest" | "/api/frametest" | "/api/killtest" | "/api/gathertest"
        | "/api/traveltest" | "/api/profiles" => {
            let name = &path["/api/".len()..];
            let body = hub
                .state
                .lock()
                .ok()
                .and_then(|s| s.reports.get(name).cloned())
                .unwrap_or_else(|| "null".into());
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        "/api/details/item" | "/api/icon" => serve_lookup(&mut stream, hub, &path, query),
        "/api/details" => match hub.details_file() {
            Some(b) => respond_bytes(
                &mut stream,
                "200 OK",
                "application/json",
                &b,
                "no-store",
                "",
            ),
            None => respond_error(&mut stream, "404 Not Found", "the details are not built"),
        },
        "/events" => stream_events(stream, hub, &who),
        _ if path.starts_with("/map/") => serve_tile(&mut stream, hub, &path),
        _ if path.starts_with("/icons/") => serve_icon(&mut stream, hub, &path),
        "/api/dungeons" => respond_json(&mut stream, "200 OK", &hub.dungeons()),
        _ if path.starts_with("/dungeons/") => serve_dungeon(&mut stream, hub, &path),
        _ if path == "/api/places"
            || path.starts_with("/api/places/")
            || path.starts_with("/places/symbol/") =>
        {
            serve_places(&mut stream, hub, &path)
        }
        "/api/quests" | "/api/quests/list" => serve_quests(&mut stream, hub, &path),
        _ if path.starts_with("/api/") => handle_data(&mut stream, hub, req, &path),
        _ => respond(&mut stream, "404 Not Found", "text/plain", "not found\n"),
    }
}

/// `GET /api/path/plan?map=<map>&points=x,y;x,y;...`: walking paths
/// between consecutive points. A point may carry its height and a map of
/// its own (`x,y,h,map`, see [`crate::navigate::parse_points`]); two
/// points on different maps are joined through the connections between
/// the maps.
fn plan_paths(stream: &mut TcpStream, hub: &Hub, query: &str) -> std::io::Result<()> {
    let arg = |name: &str| {
        query
            .split('&')
            .find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))
    };
    let Some(map) = arg("map").and_then(MapName::parse) else {
        return respond_error(stream, "400 Bad Request", "unknown map");
    };
    let Some(points) = arg("points")
        .map(|p| {
            p.replace("%3B", ";")
                .replace("%3b", ";")
                .replace("%2C", ",")
        })
        .and_then(|p| crate::navigate::parse_points(&p, map))
    else {
        return respond_error(
            stream,
            "400 Bad Request",
            "points: 2 to 200 points x,y (or x,y,h,map) separated by ;",
        );
    };
    // The joined graphs: for a route that changes maps, and on one map
    // for the spiritsprings that save a walk around.
    let world = hub.world();
    let legs = crate::navigate::plan(&mut |m| hub.graph(m).0, world.as_deref(), &points);
    respond_json(
        stream,
        "200 OK",
        &serde_json::json!({ "map": map, "legs": legs }),
    )
}

/// What `POST /api/path/order` takes (stage 53).
#[derive(serde::Deserialize)]
struct OrderRequest {
    /// Where the order starts: `"player"` (the live position), a point
    /// (`{map, x, y, h}`: a route's last waypoint) or none (anywhere).
    #[serde(default)]
    from: Option<serde_json::Value>,
    points: Vec<crate::order::Stop>,
    /// The first this many points stay first (the place of the last
    /// death).
    #[serde(default)]
    keep_first: usize,
    /// With this, no order: where this point goes among `points` (the
    /// waypoints still ahead, in their order) to add the least walking.
    #[serde(default)]
    insert: Option<crate::order::Stop>,
}

/// `POST /api/path/order`: the best order of many points over the
/// walking graphs, with the walking lengths (stage 53); or, with
/// `insert`, where one new waypoint goes ([`crate::order`]).
fn order_paths(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    use crate::order::{MAX_INSERT_POINTS, MAX_ORDER_POINTS, SOLVE_BUDGET, Stop};
    if req.method != "POST" {
        return respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            "method not allowed\n",
        );
    }
    let r: OrderRequest = match serde_json::from_slice(&req.body) {
        Ok(r) => r,
        Err(e) => return respond_error(stream, "400 Bad Request", &format!("bad request: {e}")),
    };
    let most = if r.insert.is_some() {
        MAX_INSERT_POINTS
    } else {
        MAX_ORDER_POINTS
    };
    if r.points.len() > most {
        return respond_error(
            stream,
            "400 Bad Request",
            &format!("at most {most} points can be ordered at once"),
        );
    }
    if !r.points.iter().chain(r.insert.iter()).all(Stop::valid) {
        return respond_error(
            stream,
            "400 Bad Request",
            "a point is not x, y (h, map, dungeon)",
        );
    }
    let (from, kind) = match &r.from {
        None | Some(serde_json::Value::Null) => (None, "none"),
        Some(serde_json::Value::String(s)) if s == "player" => (
            hub.latest().as_ref().and_then(crate::navigate::Here::of),
            "player",
        ),
        Some(v) => match serde_json::from_value::<Stop>(v.clone()) {
            Ok(p) if p.valid() => (
                Some(crate::navigate::Here {
                    map: p.map,
                    at: [p.x, p.y, p.h.unwrap_or(0.0)],
                    have_height: p.h.is_some(),
                }),
                "point",
            ),
            _ => {
                return respond_error(
                    stream,
                    "400 Bad Request",
                    "from: \"player\", a point or null",
                );
            }
        },
    };
    let world = hub.world();
    let mut graph = |m| hub.graph(m).0;
    match &r.insert {
        Some(new) => {
            let mut out = crate::order::insert(
                &mut graph,
                world.as_deref(),
                from,
                &r.points,
                r.keep_first,
                new,
            );
            if out.from == "player" {
                out.from = kind;
            }
            respond_json(stream, "200 OK", &out)
        }
        None => {
            let mut out = crate::order::order(
                &mut graph,
                world.as_deref(),
                from,
                kind,
                &r.points,
                r.keep_first,
                SOLVE_BUDGET,
            );
            // The points behind a way closed in the player's world: what
            // opens it (stage 57).
            let state = hub.world_state();
            let mut raw = |m| hub.raw_graph(m).0;
            crate::order::explain_closed(&mut out, &mut raw, from, &r.points, &state);
            respond_json(stream, "200 OK", &out)
        }
    }
}

/// `GET /api/session`: who the server takes the asker for. Carries no
/// data; a paired device's cookie is renewed (browsers keep cookies 400
/// days at most).
fn session(
    stream: &mut TcpStream,
    hub: &Hub,
    req: &Request,
    who: &Who,
    peer: SocketAddr,
) -> std::io::Result<()> {
    let now = now_ms();
    let (lan_on, pairing, device) = hub
        .with_lan(|l| {
            let device = match who {
                Who::Device(id) => l.device_name(id).map(String::from),
                _ => None,
            };
            (l.enabled(), l.pairing_open(now), device)
        })
        .unwrap_or((false, false, None));
    let body = serde_json::json!({
        "local": *who == Who::Pc,
        "access": *who != Who::Stranger,
        "device": device,
        "lan": lan_on,
        "pairing": pairing,
        "peer": peer.ip().to_string(),
    });
    let cookie = match who {
        Who::Device(_) => req
            .device_tokens()
            .find(|t| hub.with_lan(|l| l.check_token(t, now)).flatten().is_some())
            .map(device_cookie)
            .unwrap_or_default(),
        _ => String::new(),
    };
    respond_bytes(
        stream,
        "200 OK",
        "application/json",
        body.to_string().as_bytes(),
        "no-store",
        &cookie,
    )
}

#[derive(serde::Deserialize)]
struct PairRequest {
    code: String,
    name: String,
}

/// `POST /api/pair` from a LAN device that is not paired.
fn pair(
    stream: &mut TcpStream,
    hub: &Arc<Hub>,
    req: &Request,
    peer: SocketAddr,
) -> std::io::Result<()> {
    let Ok(p) = serde_json::from_slice::<PairRequest>(&req.body) else {
        return respond_error(
            stream,
            "400 Bad Request",
            "bad request: code and name needed",
        );
    };
    let result = hub
        .with_lan(|l| l.pair(&p.code, &p.name, now_ms()))
        .unwrap_or(Err(PairError::Off));
    hub.lan_changed();
    match result {
        Ok(token) => {
            let name = lan::clean_device_name(&p.name).unwrap_or_default();
            hub.log(&format!("paired a device ({name}) from {}", peer.ip()));
            respond_bytes(
                stream,
                "200 OK",
                "application/json",
                serde_json::json!({ "device": name }).to_string().as_bytes(),
                "no-store",
                &device_cookie(&token),
            )
        }
        Err(e) => {
            let status = match e {
                PairError::BadName(_) => "400 Bad Request",
                PairError::TooManyDevices => "409 Conflict",
                PairError::Io(_) => "500 Internal Server Error",
                PairError::Off | PairError::Paused(_) | PairError::WrongCode(_) => "403 Forbidden",
            };
            if e == PairError::WrongCode(0) {
                hub.log(&format!(
                    "pairing paused after {} wrong codes (last from {})",
                    lan::MAX_TRIES,
                    peer.ip()
                ));
            }
            let paused = matches!(e, PairError::Paused(_) | PairError::WrongCode(0));
            respond_json(
                stream,
                status,
                &serde_json::json!({ "error": e.to_string(), "paused": paused }),
            )
        }
    }
}

#[derive(serde::Deserialize)]
struct LanSwitch {
    enabled: bool,
}

/// The LAN admin, for this PC only.
fn handle_lan(
    stream: &mut TcpStream,
    hub: &Arc<Hub>,
    req: &Request,
    path: &str,
    query: &str,
) -> std::io::Result<()> {
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let view = |stream: &mut TcpStream| {
        let v = hub.with_lan(|l| l.view(now_ms())).map(|mut v| {
            v.platform = hub.platform();
            v
        });
        respond_json(stream, "200 OK", &v)
    };
    match (req.method.as_str(), segs.as_slice()) {
        ("GET", ["api", "lan"]) => view(stream),
        ("POST", ["api", "lan"]) => {
            let Ok(s) = serde_json::from_slice::<LanSwitch>(&req.body) else {
                return respond_error(stream, "400 Bad Request", "bad request: enabled needed");
            };
            match set_lan(hub, s.enabled) {
                Ok(()) => view(stream),
                Err(e) => respond_error(stream, "500 Internal Server Error", &e),
            }
        }
        ("POST", ["api", "lan", "code"]) => {
            let _ = hub.with_lan(|l| l.new_code(now_ms()));
            hub.lan_changed();
            view(stream)
        }
        ("DELETE", ["api", "lan", "devices"]) => {
            match hub.with_lan(|l| l.remove_all()).unwrap_or(Ok(0)) {
                Ok(n) => {
                    hub.log(&format!("removed all {n} paired devices"));
                    cut_off(hub);
                    view(stream)
                }
                Err(e) => respond_error(stream, "500 Internal Server Error", &e),
            }
        }
        ("DELETE", ["api", "lan", "devices", id]) => {
            match hub.with_lan(|l| l.remove(id)).unwrap_or(Ok(false)) {
                Ok(true) => {
                    hub.log("removed a paired device");
                    cut_off(hub);
                    view(stream)
                }
                Ok(false) => respond_error(stream, "404 Not Found", "no such device"),
                Err(e) => respond_error(stream, "500 Internal Server Error", &e),
            }
        }
        ("GET", ["api", "lan", "qr.svg"]) => {
            let now = now_ms();
            let addr = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("addr="))
                .and_then(|a| a.parse::<IpAddr>().ok())
                .or_else(|| lan::lan_addresses().first().copied());
            let svg = hub
                .with_lan(|l| l.code(now).map(|(code, _)| (code, l.port)))
                .flatten()
                .zip(addr)
                .and_then(|((code, port), addr)| {
                    let host = SocketAddr::new(addr, port);
                    lan::qr_svg(&format!("http://{host}/#code={code}"))
                });
            match svg {
                Some(svg) => respond(stream, "200 OK", "image/svg+xml", &svg),
                None => respond_error(stream, "404 Not Found", "no code to show"),
            }
        }
        _ => respond_error(stream, "404 Not Found", "not found"),
    }
}

/// `GET`/`PUT /api/guide`.
fn handle_guide(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    match req.method.as_str() {
        "GET" => respond_json(stream, "200 OK", &hub.guide_view()),
        "PUT" => {
            let settings: GuideSettings = match serde_json::from_slice(&req.body) {
                Ok(s) => s,
                Err(e) => {
                    return respond_error(stream, "400 Bad Request", &format!("bad settings: {e}"));
                }
            };
            match hub.set_guide_settings(settings) {
                Ok(()) => respond_json(stream, "200 OK", &hub.guide_view()),
                Err(e) => respond_error(stream, "400 Bad Request", &e),
            }
        }
        _ => respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            "method not allowed\n",
        ),
    }
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, StoreError> {
    serde_json::from_slice(body).map_err(|e| StoreError::Invalid(format!("bad request: {e}")))
}

fn store_status(e: &StoreError) -> &'static str {
    match e {
        StoreError::NotFound => "404 Not Found",
        StoreError::Conflict => "409 Conflict",
        StoreError::Invalid(_) => "400 Bad Request",
        StoreError::Io(_) => "500 Internal Server Error",
    }
}

/// What a data request answers with (JSON as text: straight from the
/// structs, so `f32` coordinates keep their short form).
enum Reply {
    Json(String),
    Created(String),
    Download(String, Vec<u8>),
    NoContent,
}

#[derive(serde::Deserialize)]
struct ActiveRequest {
    route: Option<String>,
}

/// The routes and markers API.
fn handle_data(
    stream: &mut TcpStream,
    hub: &Hub,
    req: &Request,
    path: &str,
) -> std::io::Result<()> {
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let method = req.method.as_str();
    let result = hub.with_store(|s| -> Result<Reply, StoreError> {
        match (method, segs.as_slice()) {
            ("GET", ["api", "data"]) => Ok(Reply::Json(to_json(&s.view()))),
            ("POST", ["api", "routes"]) => {
                let new: NewRoute = parse(&req.body)?;
                Ok(Reply::Created(to_json(&s.create_route(&new)?)))
            }
            ("PUT", ["api", "routes", id]) if valid_id(id) => {
                let edit: RouteEdit = parse(&req.body)?;
                Ok(Reply::Json(to_json(&s.update_route(id, &edit)?)))
            }
            ("DELETE", ["api", "routes", id]) if valid_id(id) => {
                s.delete_route(id)?;
                Ok(Reply::NoContent)
            }
            ("GET", ["api", "routes", id, "export"]) if valid_id(id) => {
                let bytes = s.export_route(id)?;
                Ok(Reply::Download(s.export_file_name(id)?, bytes))
            }
            ("POST", ["api", "routes", id, "progress"]) if valid_id(id) => {
                let action: ProgressAction = parse(&req.body)?;
                Ok(Reply::Json(to_json(&s.progress(id, &action, now_ms())?)))
            }
            ("POST", ["api", "active"]) => {
                let a: ActiveRequest = parse(&req.body)?;
                s.set_active(a.route.as_deref())?;
                Ok(Reply::Json(to_json(
                    &serde_json::json!({ "active": a.route }),
                )))
            }
            ("POST", ["api", "markers"]) => {
                let m: Marker = parse(&req.body)?;
                Ok(Reply::Created(to_json(&s.add_marker(&m)?)))
            }
            ("PUT", ["api", "markers", id]) => {
                let id: u32 = id.parse().map_err(|_| StoreError::NotFound)?;
                let m: Marker = parse(&req.body)?;
                Ok(Reply::Json(to_json(&s.update_marker(id, &m)?)))
            }
            ("DELETE", ["api", "markers", id]) => {
                let id: u32 = id.parse().map_err(|_| StoreError::NotFound)?;
                s.delete_marker(id)?;
                Ok(Reply::NoContent)
            }
            _ => Err(StoreError::NotFound),
        }
    });
    let Some(result) = result else {
        return respond_error(stream, "503 Service Unavailable", "no data folder");
    };
    if method != "GET" && result.is_ok() {
        hub.data_changed();
    }
    match result {
        Ok(Reply::Json(v)) => respond(stream, "200 OK", "application/json", &v),
        Ok(Reply::Created(v)) => respond(stream, "201 Created", "application/json", &v),
        Ok(Reply::NoContent) => respond(stream, "204 No Content", "text/plain", ""),
        Ok(Reply::Download(name, bytes)) => respond_bytes(
            stream,
            "200 OK",
            "application/json",
            &bytes,
            "no-store",
            &format!("Content-Disposition: attachment; filename=\"{name}\"\r\n"),
        ),
        Err(e) => respond_error(stream, store_status(&e), &e.to_string()),
    }
}

fn to_json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

fn stream_events(mut stream: TcpStream, hub: &Hub, who: &Who) -> std::io::Result<()> {
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: keep-alive\r\n\r\nretry: 1000\n\n",
    )?;
    let min_gap = Duration::from_millis(1000 / MAX_RATE_HZ);
    let mut seq = 0;
    let mut revs = hub.revs();
    let mut last_write = Instant::now();
    // Send the current position, items and path straight away.
    if let Some(p) = hub.latest() {
        write_position(&mut stream, &p)?;
    }
    let mut items = hub.items();
    write_event(&mut stream, "items", &items)?;
    let mut picked = hub.picked();
    if let Some(all) = &picked {
        write_event(
            &mut stream,
            "picked",
            &serde_json::json!({ "all": &all[..] }),
        )?;
    }
    write_path(&mut stream, hub)?;
    let (view, mut explored_gen, mut explored_seen) = hub.explored_view();
    let mut explored_recording = view.recording;
    write_event(&mut stream, "explored", &serde_json::json!({ "all": view }))?;
    write_event(&mut stream, "logbook", &hub.logbook_view())?;
    loop {
        match hub.wait_change(seq, revs, KEEPALIVE) {
            Some(change) => {
                if let Some(rev) = change.logbook_rev {
                    revs.logbook = rev;
                    write_event(&mut stream, "logbook", &hub.logbook_view())?;
                }
                if let Some(rev) = change.explored_rev {
                    revs.explored = rev;
                    let added = hub
                        .explored_added(explored_gen, explored_seen)
                        .filter(|_| explored_recording == hub.explored_recording());
                    match added {
                        Some((add, seen)) => {
                            if !add.is_empty() {
                                write_event(
                                    &mut stream,
                                    "explored",
                                    &serde_json::json!({ "add": add }),
                                )?;
                            }
                            explored_seen = seen;
                        }
                        None => {
                            let (view, g, seen) = hub.explored_view();
                            explored_recording = view.recording;
                            write_event(
                                &mut stream,
                                "explored",
                                &serde_json::json!({ "all": view }),
                            )?;
                            explored_gen = g;
                            explored_seen = seen;
                        }
                    }
                }
                if let Some(rev) = change.items_rev {
                    revs.items = rev;
                    let now = hub.items();
                    if now != items {
                        write_event(&mut stream, "items", &now)?;
                        items = now;
                    }
                    let now = hub.picked();
                    if let Some(new) = now.as_ref().filter(|n| Some(*n) != picked.as_ref()) {
                        let body = match &picked {
                            None => serde_json::json!({ "all": &new[..] }),
                            Some(old) => {
                                let (add, remove) = diff(old, new);
                                serde_json::json!({ "add": add, "remove": remove })
                            }
                        };
                        write_event(&mut stream, "picked", &body)?;
                        picked = now;
                    }
                }
                if let Some(rev) = change.lan_rev {
                    revs.lan = rev;
                    match who {
                        Who::Pc => {
                            stream.write_all(b"event: lan\ndata: {}\n\n")?;
                            stream.flush()?;
                        }
                        Who::Device(id) => {
                            if let Some(reason) = hub.revoked(Some(id)) {
                                write!(
                                    stream,
                                    "event: bye\ndata: {{\"reason\":\"{reason}\"}}\n\n"
                                )?;
                                stream.flush()?;
                                return Ok(());
                            }
                        }
                        Who::Stranger => return Ok(()),
                    }
                }
                if let Some(rev) = change.data_rev {
                    revs.data = rev;
                    write!(stream, "event: data\ndata: {{\"rev\":{rev}}}\n\n")?;
                    stream.flush()?;
                }
                if let Some(rev) = change.path_rev {
                    revs.path = rev;
                    write_path(&mut stream, hub)?;
                }
                if let Some(rev) = change.guide_rev {
                    revs.guide = rev;
                    write!(stream, "event: guide\ndata: {{\"rev\":{rev}}}\n\n")?;
                    stream.flush()?;
                }
                if let Some((new_seq, p)) = change.position {
                    seq = new_seq;
                    let since = last_write.elapsed();
                    if since < min_gap {
                        std::thread::sleep(min_gap - since);
                    }
                    // Send the newest position after the pause, not the stale one.
                    let p = hub.latest().unwrap_or(p);
                    write_position(&mut stream, &p)?;
                    last_write = Instant::now();
                }
            }
            None => {
                stream.write_all(b": keepalive\n\n")?;
                last_write = Instant::now();
            }
        }
    }
}

fn write_path(stream: &mut TcpStream, hub: &Hub) -> std::io::Result<()> {
    let json = serde_json::to_string(&hub.path_view()).unwrap_or_default();
    write!(stream, "event: path\ndata: {json}\n\n")?;
    stream.flush()
}

/// Flags in `new` and not in `old`, and the other way round (both sorted).
fn diff(old: &[u32], new: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let add = new
        .iter()
        .filter(|f| old.binary_search(f).is_err())
        .copied()
        .collect();
    let remove = old
        .iter()
        .filter(|f| new.binary_search(f).is_err())
        .copied()
        .collect();
    (add, remove)
}

fn write_event<T: Serialize>(stream: &mut TcpStream, name: &str, v: &T) -> std::io::Result<()> {
    let json = serde_json::to_string(v).unwrap_or_default();
    write!(stream, "event: {name}\ndata: {json}\n\n")?;
    stream.flush()
}

fn write_position(stream: &mut TcpStream, p: &Position) -> std::io::Result<()> {
    let json = serde_json::to_string(p).unwrap_or_default();
    write!(stream, "event: position\ndata: {json}\n\n")?;
    stream.flush()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracker::MapPoint;

    const ASSETS: Assets = &[
        Asset {
            path: "/",
            content_type: "text/html; charset=utf-8",
            body: "<html>codex</html>",
        },
        Asset {
            path: "/app.js",
            content_type: "text/javascript; charset=utf-8",
            body: "// js",
        },
        Asset {
            path: "/pair.html",
            content_type: "text/html; charset=utf-8",
            body: "<html>pairing</html>",
        },
        Asset {
            path: "/pair.js",
            content_type: "text/javascript; charset=utf-8",
            body: "// pairing",
        },
    ];

    /// Sends a raw request and returns the whole response.
    fn send(addr: SocketAddr, request: &str) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    fn get(addr: SocketAddr, path: &str, host: &str) -> String {
        send(
            addr,
            &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n"),
        )
    }

    #[test]
    fn a_death_becomes_a_waypoint_and_the_settings_rule_it() {
        let hub = Hub::new();
        let dir = test_dir("death-waypoint");
        hub.attach_store(store("death-waypoint-store"));
        hub.attach_guide(&dir);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let spot = Spot {
            map: MapName::Overworld,
            x: 3000.0,
            y: 3000.0,
            h: None,
            dungeon: None,
            runes: true,
        };
        assert!(hub.try_set_death(&spot));
        hub.observe_death();
        let (_, d) = call(addr, "GET", "/api/data", "");
        assert_eq!(d["routes"][0]["waypoints"][0]["death"], true, "{d}");
        assert_eq!(d["routes"][0]["waypoints"][0]["name"], "Your runes");
        assert_eq!(d["active"], d["routes"][0]["id"]);
        assert_eq!(d["finished"], serde_json::Value::Null);
        // Told once.
        hub.observe_death();

        let (_, g) = call(addr, "GET", "/api/guide", "");
        assert_eq!(g["settings"]["death_waypoint"], true);
        assert_eq!(g["settings"]["hide_passed"], true);
        let mut s = g["settings"].clone();
        s["death_waypoint"] = false.into();
        s["hide_passed"] = false.into();
        assert_eq!(g["settings"]["insert_best"], true);
        s["insert_best"] = false.into();
        assert_eq!(call(addr, "PUT", "/api/guide", &s.to_string()).0, 200);
        let (_, d) = call(addr, "GET", "/api/data", "");
        assert_eq!(d["routes"], serde_json::json!([]), "{d}");
        assert!(hub.try_set_death(&spot));
        hub.observe_death();
        let (_, d) = call(addr, "GET", "/api/data", "");
        assert_eq!(d["routes"], serde_json::json!([]));
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(
            text.contains("death_waypoint = false")
                && text.contains("hide_passed = false")
                && text.contains("insert_best = false"),
            "{text}"
        );
    }

    /// A same-origin JSON request, as the page sends it.
    fn call(addr: SocketAddr, method: &str, path: &str, body: &str) -> (u16, serde_json::Value) {
        let host = format!("localhost:{}", addr.port());
        let out = send(
            addr,
            &format!(
                "{method} {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        let status = out[9..12].parse().unwrap();
        let body = out.split_once("\r\n\r\n").map_or("", |(_, b)| b);
        (status, serde_json::from_str(body).unwrap_or_default())
    }

    fn pos(x: f32) -> Position {
        let mut p = Position::with_status(Status::Tracking, 1);
        p.local = [x, 0.0, 0.0];
        p
    }

    /// A store in a fresh folder next to the test binary.
    fn store(name: &str) -> Store {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join("codex-server-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        Store::open(&dir)
    }

    /// A fresh, empty folder for a test.
    fn test_dir(name: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join("codex-server-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Open ground of 30 × 30 nodes 8 m apart from pixel (1000, 1000),
    /// written as the overworld's graph into a fresh folder.
    fn path_graph_dir(name: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join("codex-server-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut b = crate::paths::GraphBuilder::default();
        let n = 30;
        for y in 0..n {
            for x in 0..n {
                b.add_node([1000.0 + 8.0 * x as f32, 1000.0 + 8.0 * y as f32, 5.0]);
            }
        }
        for y in 0..n {
            for x in 0..n {
                let a = (y * n + x) as u32;
                if x + 1 < n {
                    b.add_two_way(a, a + 1);
                }
                if y + 1 < n {
                    b.add_two_way(a, a + n as u32);
                }
            }
        }
        let g = b.finish(MapName::Overworld);
        std::fs::write(dir.join("overworld.bin"), g.to_bytes()).unwrap();
        dir
    }

    fn on_overworld(x: f32, y: f32) -> Position {
        let mut p = Position::with_status(Status::Tracking, 1);
        p.map = Some(MapPoint {
            name: MapName::Overworld,
            x,
            y,
            live: true,
        });
        p
    }

    #[test]
    fn the_legs_after_the_waypoint_are_kept_for_the_guide_once_the_player_is_near() {
        let hub = Hub::new();
        hub.attach_store(store("onward"));
        let dir = test_dir("onward-guide");
        hub.attach_guide(&dir);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        hub.set_paths(
            PathsStatus {
                state: MapState::Ready,
                maps: vec![MapName::Overworld],
                ..Default::default()
            },
            Some(path_graph_dir("onward-graph")),
        );
        // Three waypoints on the open ground: the leg after the first
        // turns a corner.
        let (code, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"r","waypoints":[{"x":1080,"y":1000},{"x":1080,"y":1048},{"x":1128,"y":1048}]}"#,
        );
        assert_eq!(code, 201, "{r}");
        call(
            addr,
            "POST",
            "/api/active",
            &format!(r#"{{"route":"{}"}}"#, r["id"].as_str().unwrap()),
        );
        let at = |x: f32, y: f32| {
            let mut p = on_overworld(x, y);
            p.frame = "m60_42_36_00".into();
            p.global = Some(crate::coords::px_to_global(MapName::Overworld, [x, y], 5.0));
            p
        };
        // Far from the waypoint: nothing is searched.
        let far = at(1080.0, 1000.0 + crate::navigate::ONWARD_NEAR_M + 20.0);
        onward_step(&hub, Here::of(&far).as_ref());
        assert!(hub.path_view().onward.is_none());
        hub.update_guide(&far);
        let target = |hub: &Hub| hub.guide_frame().and_then(|f| f.target).unwrap();
        assert_eq!(target(&hub).onward.len(), 2);
        assert!(target(&hub).onward_legs.is_empty());
        // Near it: both legs, with the graph's heights.
        let near = at(1040.0, 1000.0);
        onward_step(&hub, Here::of(&near).as_ref());
        let o = hub.path_view().onward.expect("the legs after the waypoint");
        assert_eq!((o.legs.len(), o.cut), (2, false));
        assert_eq!(o.legs[0].first(), Some(&[1080.0, 1000.0, 5.0]));
        assert_eq!(o.legs[1].last(), Some(&[1128.0, 1048.0, 5.0]));
        hub.update_guide(&near);
        let t = target(&hub);
        assert_eq!(t.onward_legs.len(), 2);
        assert!(t.onward_legs.iter().all(|l| l.heights && l.whole));
        // The first leg ends where the second waypoint is.
        let (end, w) = (t.onward_legs[0].points.last().unwrap(), t.onward[0].1);
        assert!((end[0] - w[0]).abs() < 0.01 && (end[2] - w[2]).abs() < 0.01);
        // The same again: not searched twice (the same legs are kept).
        onward_step(&hub, Here::of(&near).as_ref());
        assert_eq!(hub.path_view().onward.as_ref(), Some(&o));
        // The page's API carries them.
        let (_, v) = call(addr, "GET", "/api/path", "");
        assert_eq!(v["onward"]["legs"].as_array().map(Vec::len), Some(2));
        // Another route followed: these are not its legs.
        let (_, r2) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"other","waypoints":[{"x":1080,"y":1000},{"x":1160,"y":1000}]}"#,
        );
        call(
            addr,
            "POST",
            "/api/active",
            &format!(r#"{{"route":"{}"}}"#, r2["id"].as_str().unwrap()),
        );
        hub.update_guide(&near);
        let t = target(&hub);
        assert_eq!(t.onward.len(), 1);
        assert!(t.onward_legs.is_empty());
        onward_step(&hub, Here::of(&near).as_ref());
        hub.update_guide(&near);
        assert_eq!(target(&hub).onward_legs.len(), 1);
    }

    #[test]
    fn the_path_thread_follows_the_next_waypoint() {
        let hub = Hub::new();
        hub.attach_store(store("paths"));
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        start_paths(hub.clone()).unwrap();
        start_progress(hub.clone()).unwrap();
        // No graphs yet: off, and no path without a route.
        let v: serde_json::Value = serde_json::from_str(
            get(addr, "/api/path", &host)
                .split_once("\r\n\r\n")
                .unwrap()
                .1,
        )
        .unwrap();
        assert_eq!(v["status"]["state"], "off");
        assert!(v["path"].is_null());
        assert!(get(addr, "/api/path/springs", &host).starts_with("HTTP/1.1 404"));
        let dir = path_graph_dir("paths-graph");
        std::fs::write(
            dir.join(crate::paths::SPRINGS_FILE),
            r#"[{"map":"overworld","at":[1000.0,1000.0,0.0],"rise":20.0,"sealed":true,
                "tops":[{"at":[1010.0,1000.0,25.0],"up":true,"down":false}]}]"#,
        )
        .unwrap();
        hub.set_paths(
            PathsStatus {
                state: MapState::Ready,
                maps: vec![MapName::Overworld],
                ..Default::default()
            },
            Some(dir),
        );
        // The spiritsprings of the build, for the page's map.
        let springs: serde_json::Value = serde_json::from_str(
            get(addr, "/api/path/springs", &host)
                .split_once("\r\n\r\n")
                .unwrap()
                .1,
        )
        .unwrap();
        assert_eq!(springs[0]["tops"][0]["at"][2], 25.0);
        assert_eq!(springs[0]["sealed"], true);
        let (_, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"r","waypoints":[{"x":1200,"y":1000},{"x":1000,"y":1200}]}"#,
        );
        call(
            addr,
            "POST",
            "/api/active",
            &format!(r#"{{"route":"{}"}}"#, r["id"].as_str().unwrap()),
        );
        hub.publish(on_overworld(1000.0, 1000.0));
        let wait = |pred: &dyn Fn(&PathView) -> bool| {
            let end = Instant::now() + Duration::from_secs(5);
            while Instant::now() < end {
                let v = hub.path_view();
                if pred(&v) {
                    return v;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("no such path: {:?}", hub.path_view());
        };
        let v = wait(&|v| v.path.as_ref().is_some_and(|p| p.found));
        let p = v.path.unwrap();
        assert_eq!(p.target.waypoint, 1);
        assert!((p.length_m - 200.0).abs() < 1.0, "{}", p.length_m);
        // The first waypoint reached: the path leads to the second.
        hub.publish(on_overworld(1200.0, 1000.0));
        let v = wait(&|v| v.path.as_ref().is_some_and(|p| p.target.waypoint == 2));
        assert!(v.path.unwrap().found);
        // Route planning over the same graph.
        let out = get(
            addr,
            "/api/path/plan?map=overworld&points=1000,1000;1100,1000;5000,5000",
            &host,
        );
        let plan: serde_json::Value =
            serde_json::from_str(out.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(plan["legs"][0]["found"], true);
        assert_eq!(plan["legs"][1]["found"], false);
        assert_eq!(plan["legs"][1]["reason"], "unreachable");
        assert!(
            get(addr, "/api/path/plan?map=moon&points=1,1;2,2", &host).starts_with("HTTP/1.1 400")
        );
        assert!(
            get(addr, "/api/path/plan?map=overworld&points=1,1", &host).starts_with("HTTP/1.1 400")
        );
        // The best order (stage 53), from the player at (1200, 1000):
        // the near corner first, then along the edge, then across.
        let (code, o) = call(
            addr,
            "POST",
            "/api/path/order",
            r#"{"from":"player","points":[{"x":1000,"y":1200},{"x":1200,"y":1000},
                {"x":1100,"y":1000},{"x":5000,"y":5000}]}"#,
        );
        assert_eq!(code, 200, "{o}");
        assert_eq!(o["from"], "player");
        assert_eq!(o["order"], serde_json::json!([1, 2, 0, 3]));
        assert_eq!(o["unreachable"][0]["index"], 3);
        assert_eq!(o["unreachable"][0]["reason"], "no_ground");
        assert!(o["length_m"].as_f64().unwrap() < o["given_length_m"].as_f64().unwrap() + 1.0);
        // From a point, and from nowhere (the order starts anywhere).
        let (_, o) = call(
            addr,
            "POST",
            "/api/path/order",
            r#"{"from":{"map":"overworld","x":1000,"y":1200},
                "points":[{"x":1200,"y":1000},{"x":1000,"y":1150}]}"#,
        );
        assert_eq!(
            (o["from"].as_str(), &o["order"]),
            (Some("point"), &serde_json::json!([1, 0]))
        );
        let (_, o) = call(
            addr,
            "POST",
            "/api/path/order",
            r#"{"points":[{"x":1000,"y":1000},{"x":1200,"y":1000},{"x":1100,"y":1000}]}"#,
        );
        assert_eq!(o["from"], "none");
        // 200 m along the edge (the middle point lies between two nodes:
        // 4 m off the line each way).
        let len = o["length_m"].as_f64().unwrap();
        assert!((200.0..=210.0).contains(&len), "{len}");
        // One new waypoint: where it adds the least, after the first two.
        let (code, i) = call(
            addr,
            "POST",
            "/api/path/order",
            r#"{"from":"player","points":[{"x":1200,"y":1000},{"x":1000,"y":1000},{"x":1000,"y":1200}],
                "insert":{"x":1000,"y":1100}}"#,
        );
        assert_eq!(code, 200, "{i}");
        assert_eq!(i["at"], 2);
        assert_eq!(i["from"], "player");
        // Too many, bad points, the wrong method.
        let many: Vec<String> = (0..=crate::order::MAX_ORDER_POINTS)
            .map(|k| format!(r#"{{"x":{},"y":1000}}"#, 1000 + k))
            .collect();
        let body = format!(r#"{{"points":[{}]}}"#, many.join(","));
        assert_eq!(call(addr, "POST", "/api/path/order", &body).0, 400);
        assert_eq!(
            call(
                addr,
                "POST",
                "/api/path/order",
                r#"{"points":[{"x":1,"y":2,"dungeon":"../x"}]}"#
            )
            .0,
            400
        );
        assert!(get(addr, "/api/path/order", &host).starts_with("HTTP/1.1 405"));
    }

    #[test]
    fn serves_page_and_position() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("127.0.0.1:{}", addr.port());
        assert!(get(addr, "/", &host).ends_with("<html>codex</html>"));
        assert!(get(addr, "/index.html", &host).ends_with("<html>codex</html>"));
        assert!(get(addr, "/app.js", &host).contains("text/javascript"));
        assert!(get(addr, "/api/position", &host).contains("\"status\":\"starting\""));
        hub.publish(pos(12.5));
        assert!(get(addr, "/api/position", &host).contains("12.5"));
        assert!(get(addr, "/nope", &host).starts_with("HTTP/1.1 404"));
        // No store attached.
        assert!(get(addr, "/api/data", &host).starts_with("HTTP/1.1 503"));
    }

    #[test]
    fn serves_the_game_version_check() {
        use crate::game_version::{ExeInfo, LANG_EN, check};
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("127.0.0.1:{}", addr.port());
        assert!(get(addr, "/api/game", &host).ends_with("null"));
        let exe = ExeInfo {
            product: "ELDEN RING".into(),
            version: "2.7.2.0".into(),
            language: LANG_EN,
        };
        hub.set_game(&check(Ok(exe), Some("9.9.9.9")));
        hub.publish(Position::with_status(Status::Unsupported, 1));
        let body = get(addr, "/api/game", &host);
        assert!(body.contains("\"supported\":false"), "{body}");
        assert!(body.contains("\"found\":\"9.9.9.9 (worldwide)\""), "{body}");
        assert!(get(addr, "/api/position", &host).contains("\"status\":\"unsupported\""));
        // The page and the data API stay up.
        assert!(get(addr, "/", &host).ends_with("<html>codex</html>"));
    }

    #[test]
    fn tile_paths_parse_strictly() {
        let ow = MapName::Overworld;
        assert_eq!(tile_request("/map/0/12_3.jpg"), Some((ow, 0, 12, 3)));
        assert_eq!(tile_request("/map/-6/0_0.jpg"), Some((ow, -6, 0, 0)));
        assert_eq!(
            tile_request("/map/underground/-2/1_3.jpg"),
            Some((MapName::Underground, -2, 1, 3))
        );
        assert_eq!(
            tile_request("/map/dlc/0/40_40.jpg"),
            Some((MapName::Dlc, 0, 40, 40))
        );
        assert_eq!(
            tile_request("/map/overworld/0/1_1.jpg"),
            Some((ow, 0, 1, 1))
        );
        for bad in [
            "/map/1/0_0.jpg",
            "/map/-0x1/0_0.jpg",
            "/map/0/../0_0.jpg",
            "/map/0/1_2.png",
            "/map/0/1_2_3.jpg",
            "/map/0/_2.jpg",
            "/map/-99/1_2.jpg",
            "/map/0/+1_2.jpg",
            "/map/0/1/2.jpg",
            "/map/moon/0/1_2.jpg",
            "/map/dlc/dlc/0/1_2.jpg",
            "/map/dlc/0_0.jpg",
            "/map/../map/0/1_2.jpg",
            "/map/DLC/0/1_2.jpg",
        ] {
            assert_eq!(tile_request(bad), None, "{bad}");
        }
    }

    #[test]
    fn serves_map_status_and_tiles() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("127.0.0.1:{}", addr.port());
        assert!(get(addr, "/api/map", &host).contains("\"state\":\"off\""));
        assert!(get(addr, "/map/0/0_0.jpg", &host).starts_with("HTTP/1.1 404"));
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("map");
        let mut status = MapStatus::new(MapState::Ready);
        status.build = Some("abc".into());
        hub.set_map(MapName::Overworld, status, Some(dir.clone()));
        assert!(get(addr, "/api/map", &host).contains("\"origin_tile\":[28,64]"));
        let tile = get(addr, "/map/-1/0_0.jpg?v=abc", &host);
        assert!(tile.starts_with("HTTP/1.1 200"), "{tile}");
        assert!(tile.contains("Content-Type: image/jpeg"));
        assert!(tile.ends_with("not really a jpeg\n"));
        assert!(get(addr, "/map/0/9_9.jpg", &host).starts_with("HTTP/1.1 404"));
        // The other maps: their own folders and states.
        assert!(get(addr, "/map/underground/-1/0_0.jpg", &host).starts_with("HTTP/1.1 404"));
        hub.set_map(
            MapName::Underground,
            MapStatus::new(MapState::Ready),
            Some(dir),
        );
        hub.set_map(MapName::Dlc, MapStatus::new(MapState::Absent), None);
        assert!(get(addr, "/map/underground/-1/0_0.jpg", &host).starts_with("HTTP/1.1 200"));
        assert!(get(addr, "/map/dlc/-1/0_0.jpg", &host).starts_with("HTTP/1.1 404"));
        let body = get(addr, "/api/map", &host);
        let json: serde_json::Value =
            serde_json::from_str(body.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(json["state"], "ready");
        assert_eq!(json["build"], "abc");
        assert_eq!(json["maps"]["overworld"]["state"], "ready");
        assert_eq!(json["maps"]["underground"]["state"], "ready");
        assert_eq!(json["maps"]["dlc"]["state"], "absent");
    }

    #[test]
    fn dungeon_plan_paths_parse_strictly() {
        assert_eq!(
            dungeon_request("/dungeons/m30_02.json"),
            Some(("m30_02.json", "application/json"))
        );
        assert_eq!(
            dungeon_request("/dungeons/m35_00_11.png"),
            Some(("m35_00_11.png", "image/png"))
        );
        for bad in [
            "/dungeons/plans.json",
            "/dungeons/m30_02.png",
            "/dungeons/m30_02_.png",
            "/dungeons/m30_02_123.png",
            "/dungeons/m30_02_1.json",
            "/dungeons/../m30_02.json",
            "/dungeons/m3a_02.json",
            "/dungeons/m30-02.json",
            "/dungeons/m30_02_x.png",
            "/dungeons/",
        ] {
            assert_eq!(dungeon_request(bad), None, "{bad}");
        }
    }

    #[test]
    fn serves_dungeon_plans() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("127.0.0.1:{}", addr.port());
        assert!(get(addr, "/api/dungeons", &host).contains("\"state\":\"off\""));
        assert!(get(addr, "/dungeons/m30_02.json", &host).starts_with("HTTP/1.1 404"));
        let dir = test_dir("dungeons");
        std::fs::write(dir.join("m30_02.json"), "{\"floors\":[]}").unwrap();
        std::fs::write(dir.join("m30_02_0.png"), "not really a png").unwrap();
        hub.set_dungeons(
            DungeonsStatus {
                state: MapState::Ready,
                build: "b1".into(),
                dungeons: serde_json::json!({"m30_02": {"floors": 1}}),
                ..Default::default()
            },
            Some(dir),
        );
        let api = get(addr, "/api/dungeons", &host);
        assert!(
            api.contains("\"build\":\"b1\"") && api.contains("\"m30_02\""),
            "{api}"
        );
        let plan = get(addr, "/dungeons/m30_02.json?v=b1", &host);
        assert!(
            plan.starts_with("HTTP/1.1 200") && plan.ends_with("{\"floors\":[]}"),
            "{plan}"
        );
        let png = get(addr, "/dungeons/m30_02_0.png?v=b1", &host);
        assert!(png.contains("Content-Type: image/png"), "{png}");
        assert!(get(addr, "/dungeons/m30_02_1.png", &host).starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn refuses_foreign_host_header() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub, ASSETS).unwrap();
        assert!(get(addr, "/api/position", "evil.example:80").starts_with("HTTP/1.1 403"));
        assert!(
            get(addr, "/api/position", &format!("localhost:{}", addr.port()))
                .starts_with("HTTP/1.1 200")
        );
    }

    #[test]
    fn routes_and_markers_api() {
        let hub = Hub::new();
        hub.attach_store(store("api"));
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();

        let (st, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"Limgrave run","waypoints":[{"name":"Elleh","x":3671,"y":7217},{"x":3303,"y":6829}]}"#,
        );
        assert_eq!(st, 201, "{r}");
        assert_eq!(r["id"], "limgrave-run");
        assert_eq!(r["waypoints"][1]["id"], 2);
        let rev = r["rev"].as_u64().unwrap();

        let edit = format!(
            r#"{{"rev":{rev},"name":"Limgrave","waypoints":[{{"id":2,"x":3303,"y":6829}},{{"id":1,"name":"Elleh","x":3671,"y":7217}}]}}"#
        );
        let (st, e) = call(addr, "PUT", "/api/routes/limgrave-run", &edit);
        assert_eq!(st, 200, "{e}");
        assert_eq!(e["waypoints"][0]["id"], 2);
        // The same edit again is stale.
        assert_eq!(call(addr, "PUT", "/api/routes/limgrave-run", &edit).0, 409);
        assert_eq!(call(addr, "PUT", "/api/routes/nope", &edit).0, 404);
        assert_eq!(call(addr, "PUT", "/api/routes/..%2fx", &edit).0, 404);
        assert_eq!(call(addr, "POST", "/api/routes", "{not json").0, 400);
        let bad = r#"{"name":"x","waypoints":[{"x":1e9,"y":0}]}"#;
        assert_eq!(call(addr, "POST", "/api/routes", bad).0, 400);

        // Export, then import the export: same content.
        let host = format!("localhost:{}", addr.port());
        let ex = get(addr, "/api/routes/limgrave-run/export", &host);
        // Named after the route (renamed to "Limgrave"), not its id.
        assert!(ex.contains("Content-Disposition: attachment; filename=\"limgrave.route.json\""));
        // Coordinates in their short form, not widened to f64.
        assert!(!get(addr, "/api/data", &host).contains("000000"));
        let ex_body = ex.split_once("\r\n\r\n").unwrap().1;
        let (st, imp) = call(addr, "POST", "/api/routes", ex_body);
        assert_eq!(st, 201);
        assert_eq!(imp["id"], "limgrave");
        assert_eq!(imp["waypoints"], e["waypoints"]);

        // Active route and live progress through the progress thread.
        assert_eq!(
            call(addr, "POST", "/api/active", r#"{"route":"limgrave-run"}"#).0,
            200
        );
        assert_eq!(
            call(addr, "POST", "/api/active", r#"{"route":"nope"}"#).0,
            404
        );
        start_progress(hub.clone()).unwrap();
        let mut p = pos(0.0);
        p.map = Some(MapPoint {
            name: crate::coords::MapName::Overworld,
            x: 3300.0,
            y: 6830.0,
            live: true,
        });
        hub.publish(p);
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut next = serde_json::Value::Null;
        while Instant::now() < deadline {
            let (_, d) = call(addr, "GET", "/api/data", "");
            next = d["routes"][1]["next"].clone();
            if next == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(next, 1, "the first waypoint was reached");
        let (st, pr) = call(
            addr,
            "POST",
            "/api/routes/limgrave-run/progress",
            r#"{"action":"reset"}"#,
        );
        assert_eq!((st, pr["next"].as_u64()), (200, Some(0)));

        // Markers.
        let (st, m) = call(
            addr,
            "POST",
            "/api/markers",
            r#"{"label":"Golden seed","x":100,"y":200,"color":"green"}"#,
        );
        assert_eq!((st, m["id"].as_u64()), (201, Some(1)));
        let (st, m) = call(
            addr,
            "PUT",
            "/api/markers/1",
            r#"{"label":"Seed","x":101,"y":201,"color":"red"}"#,
        );
        assert_eq!((st, m["label"].as_str()), (200, Some("Seed")));
        assert_eq!(call(addr, "PUT", "/api/markers/x", "{}").0, 404);
        assert_eq!(call(addr, "DELETE", "/api/markers/1", "").0, 204);
        assert_eq!(call(addr, "DELETE", "/api/markers/1", "").0, 404);
        assert_eq!(call(addr, "DELETE", "/api/routes/limgrave", "").0, 204);
        let (_, d) = call(addr, "GET", "/api/data", "");
        assert_eq!(d["routes"].as_array().unwrap().len(), 1);
        assert_eq!(d["active"], "limgrave-run");
        assert_eq!(d["markers"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn refuses_cross_site_writes() {
        let hub = Hub::new();
        hub.attach_store(store("csrf"));
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let body = r#"{"name":"x"}"#;
        let req = |headers: &str| {
            send(
                addr,
                &format!(
                    "POST /api/routes HTTP/1.1\r\nHost: {host}\r\n{headers}Content-Length: {}\r\n\r\n{body}",
                    body.len()
                ),
            )
        };
        // A form post from another site: text/plain and a foreign origin.
        assert!(
            req("Origin: http://evil.example\r\nContent-Type: text/plain\r\n")
                .starts_with("HTTP/1.1 403")
        );
        assert!(
            req("Origin: http://evil.example\r\nContent-Type: application/json\r\n")
                .starts_with("HTTP/1.1 403")
        );
        assert!(
            req("Origin: null\r\nContent-Type: application/json\r\n").starts_with("HTTP/1.1 403")
        );
        assert!(req("Content-Type: text/plain\r\n").starts_with("HTTP/1.1 403"));
        // A DELETE from another site.
        let del = send(
            addr,
            &format!(
                "DELETE /api/markers/1 HTTP/1.1\r\nHost: {host}\r\nOrigin: http://evil.example\r\n\r\n"
            ),
        );
        assert!(del.starts_with("HTTP/1.1 403"));
        assert!(hub.with_store(|s| s.view().routes.is_empty()).unwrap());
        // Tools without an Origin (curl) may write with a JSON body.
        assert!(req("Content-Type: application/json\r\n").starts_with("HTTP/1.1 201"));
        // Too large a body is refused before it is read.
        let big = send(
            addr,
            &format!(
                "POST /api/routes HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                MAX_BODY + 1
            ),
        );
        assert!(big.starts_with("HTTP/1.1 413"), "{big}");
        let patch = send(
            addr,
            &format!("PATCH /api/routes/x HTTP/1.1\r\nHost: {host}\r\n\r\n"),
        );
        assert!(patch.starts_with("HTTP/1.1 405"));
    }

    #[test]
    fn event_stream_delivers_updates_and_data_changes() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let mut s = TcpStream::connect(addr).unwrap();
        write!(
            s,
            "GET /events HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            addr.port()
        )
        .unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        hub.publish(pos(1.0));
        hub.publish(pos(2.0));
        let mut reader = BufReader::new(s);
        let mut seen = Vec::new();
        let mut data_events = 0;
        let mut path_events = 0;
        let mut event = String::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            if let Some(name) = line.strip_prefix("event: ") {
                event = name.trim().to_string();
            }
            if let Some(data) = line.strip_prefix("data: ") {
                let v: serde_json::Value = serde_json::from_str(data).unwrap();
                if event == "data" {
                    data_events += 1;
                    break;
                }
                if event == "path" {
                    // The path and the graphs' status, first thing.
                    path_events += 1;
                    assert_eq!(v["status"]["state"], "off");
                    assert!(v["path"].is_null());
                    continue;
                }
                if event != "position" {
                    continue;
                }
                seen.push(v["local"][0].as_f64().unwrap());
                if seen.last() == Some(&2.0) {
                    hub.data_changed();
                }
            }
        }
        assert_eq!(seen.last(), Some(&2.0), "events seen: {seen:?}");
        assert_eq!(data_events, 1);
        assert_eq!(path_events, 1);
    }

    #[test]
    fn items_status_list_and_picked_flags() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let json = |path: &str| json_body(&get(addr, path, &host));
        assert_eq!(json("/api/items")["state"], "off");
        assert_eq!(status(&get(addr, "/api/items/list", &host)), 404);
        assert_eq!(json("/api/items/picked")["known"], false);
        let mut st = ItemsStatus::new(ItemsState::Ready);
        st.build = Some("b1".into());
        st.entries = 2;
        hub.set_items(st, Some(Arc::new(br#"{"entries":[1,2]}"#.to_vec())));
        assert_eq!(json("/api/items")["state"], "ready");
        assert_eq!(json("/api/items")["build"], "b1");
        assert_eq!(json("/api/items/list")["entries"][1], 2);
        hub.set_picked(vec![7, 3, 7]);
        let p = json("/api/items/picked");
        assert_eq!(
            (p["known"].clone(), p["flags"].clone()),
            (true.into(), serde_json::json!([3, 7]))
        );
        // The gathered pickups' state (stage 45): told once read, and
        // kept when the list's status is set again.
        assert_eq!(json("/api/items")["gathered"], false);
        hub.set_gathered_read(true);
        assert_eq!(json("/api/items")["gathered"], true);
        hub.set_items(ItemsStatus::new(ItemsState::Ready), None);
        assert_eq!(json("/api/items")["gathered"], true);
    }

    #[test]
    fn details_are_served_once_built() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let json = |path: &str| json_body(&get(addr, path, &host));
        assert!(json("/api/items")["details"].is_null());
        assert_eq!(status(&get(addr, "/api/details", &host)), 404);
        let mut st = ItemsStatus::new(ItemsState::Ready);
        st.build = Some("b1".into());
        hub.set_items(st.clone(), Some(Arc::new(b"{}".to_vec())));
        hub.set_details(
            Some(Arc::new(
                br#"{"items":{"2:2000000":{"k":"weapon"}}}"#.to_vec(),
            )),
            Some("d1".into()),
        );
        assert_eq!(json("/api/items")["details"], "d1");
        assert_eq!(json("/api/details")["items"]["2:2000000"]["k"], "weapon");
        // The list's status set again keeps them.
        hub.set_items(st, None);
        assert_eq!(json("/api/items")["details"], "d1");
        // A failed build takes them away.
        hub.set_details(None, None);
        assert!(json("/api/items")["details"].is_null());
        assert_eq!(status(&get(addr, "/api/details", &host)), 404);
    }

    /// A made-up DLL: one known item and icon.
    struct FakeLookup;

    impl ItemLookup for FakeLookup {
        fn item(&self, t: &str, id: i32) -> Lookup {
            match (t, id) {
                ("weapon", 2000110) => Lookup::Found(
                    br#"{"t":2,"id":2000110,"name":"Heavy Longsword +10","icon":10040,"k":"weapon"}"#
                        .to_vec(),
                ),
                ("spoon", _) => Lookup::Bad("unknown type".into()),
                _ => Lookup::Unknown("no such item".into()),
            }
        }

        fn icon(&self, icon_id: u32) -> Lookup {
            match icon_id {
                10040 => Lookup::Found(b"PNG icon".to_vec()),
                7 => Lookup::NotReady("atlases".into()),
                _ => Lookup::Unknown("no such icon".into()),
            }
        }
    }

    #[test]
    fn single_items_and_icons_are_asked_of_the_dll() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let code = |path: &str| status(&get(addr, path, &host));
        // Before the DLL has its data.
        assert_eq!(code("/api/details/item?t=weapon&id=2000110"), 503);
        assert_eq!(code("/api/icon?id=10040"), 503);
        hub.set_item_lookup(Some(Arc::new(FakeLookup)));
        let v = json_body(&get(addr, "/api/details/item?t=weapon&id=2000110", &host));
        assert_eq!(v["name"], "Heavy Longsword +10");
        assert_eq!(v["icon"], 10040);
        let png = get(addr, "/api/icon?id=10040", &host);
        assert_eq!(status(&png), 200);
        assert!(png.contains("Content-Type: image/png"));
        assert!(png.ends_with("PNG icon"));
        for (path, want) in [
            ("/api/details/item?t=weapon&id=1", 404),
            ("/api/details/item?t=spoon&id=1", 400),
            ("/api/details/item?id=1", 400),
            ("/api/details/item?t=weapon", 400),
            ("/api/details/item?t=weapon&id=x", 400),
            ("/api/details/item?t=weapon&id=99999999999", 400),
            ("/api/icon?id=7", 503),
            ("/api/icon?id=8", 404),
            ("/api/icon?id=0", 400),
            ("/api/icon?id=-3", 400),
            ("/api/icon", 400),
        ] {
            assert_eq!(code(path), want, "{path}");
        }
        // The plain details file is still its own route.
        assert_eq!(code("/api/details"), 404);
        hub.set_item_lookup(None);
        assert_eq!(code("/api/icon?id=10040"), 503);
    }

    /// A made-up DLL for travel: the graces 76101 (lit) and 76102 (not
    /// lit); 76103 is lit but enemies are near; counts the travels.
    struct FakeTraveller(std::sync::atomic::AtomicU32);

    impl Traveller for FakeTraveller {
        fn travel(&self, grace: u32) -> Result<crate::travel::Started, Refusal> {
            match grace {
                76101 => {
                    self.0.fetch_add(1, Ordering::Relaxed);
                    Ok(crate::travel::Started {
                        grace,
                        entity: 1042361950,
                    })
                }
                76102 => Err(Refusal::NotLit),
                76103 => Err(Refusal::Game {
                    why: crate::travel::GameBlock::Other(4286),
                    text: Some("Cannot travel now".into()),
                }),
                _ => Err(Refusal::UnknownGrace),
            }
        }
    }

    #[test]
    fn travel_is_asked_of_the_dll_and_refused_in_plain_words() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let view = || json_body(&get(addr, "/api/travel", &host));
        // Before the DLL looked for the game's function: not offered.
        let v = view();
        assert_eq!(v["offered"], false);
        assert_eq!(v["can"], false);
        assert_eq!(v["button"], true);
        assert_eq!(v["code"], "not_offered");
        let (code, a) = call(addr, "POST", "/api/travel", r#"{"grace":76101}"#);
        assert_eq!(code, 503);
        assert_eq!(a["ok"], false);
        assert_eq!(a["code"], "not_offered");
        // The function was not found: the reason is told, nothing is asked.
        let dll = Arc::new(FakeTraveller(Default::default()));
        hub.set_travel(
            Err("not found in this game version".into()),
            Some(dll.clone()),
        );
        let v = view();
        assert_eq!(v["offered"], false);
        assert_eq!(v["why"], "not found in this game version");
        assert_eq!(
            call(addr, "POST", "/api/travel", r#"{"grace":76101}"#).0,
            503
        );
        assert_eq!(dll.0.load(Ordering::Relaxed), 0);
        // Found: offered, but nothing read of the game yet.
        hub.set_travel(Ok(()), Some(dll.clone()));
        let v = view();
        assert_eq!(v["offered"], true);
        assert_eq!(v["can"], false);
        assert_eq!(v["code"], "not_in_world");
        // What the game says right now.
        assert!(hub.try_set_travel_now(Now {
            refusal: Some(Refusal::Menu)
        }));
        let v = view();
        assert_eq!(v["can"], false);
        assert_eq!(v["code"], "menu");
        assert!(hub.try_set_travel_now(Now { refusal: None }));
        let v = view();
        assert_eq!(v["can"], true);
        assert!(v["code"].is_null() && v["reason"].is_null());
        // A lit grace: done.
        let (code, a) = call(addr, "POST", "/api/travel", r#"{"grace":76101}"#);
        assert_eq!(code, 200);
        assert_eq!(a["ok"], true);
        assert_eq!(a["grace"], 76101);
        assert!(a["reason"].is_null() && a.get("error").is_none());
        assert_eq!(dll.0.load(Ordering::Relaxed), 1);
        // The refusals, each with its status, word and sentence.
        for (grace, status, word, reason) in [
            (76102, 409, "not_lit", "This grace is not lit yet"),
            (
                76103,
                409,
                "game",
                "Cannot travel now (The game does not allow travel right now)",
            ),
            (
                5,
                404,
                "unknown_grace",
                "The game knows no such Site of Grace",
            ),
        ] {
            let (code, a) = call(
                addr,
                "POST",
                "/api/travel",
                &format!(r#"{{"grace":{grace}}}"#),
            );
            assert_eq!(code, status, "{grace}");
            assert_eq!(a["ok"], false);
            assert_eq!(a["code"], word);
            assert_eq!(a["reason"], reason);
            assert_eq!(a["error"], reason);
        }
        assert_eq!(dll.0.load(Ordering::Relaxed), 1);
        // Bad requests never reach the DLL.
        for body in [
            r#"{"grace":"x"}"#,
            r#"{"grace":-1}"#,
            r#"{}"#,
            r#"{"grace":76101,"x":1}"#,
            "x",
        ] {
            assert_eq!(call(addr, "POST", "/api/travel", body).0, 400, "{body}");
        }
        assert_eq!(call(addr, "PATCH", "/api/travel", "{}").0, 405);
        // From another page: refused before anything is asked.
        let out = send(
            addr,
            &format!(
                "POST /api/travel HTTP/1.1\r\nHost: {host}\r\nOrigin: http://evil.example\r\nContent-Type: application/json\r\nContent-Length: 15\r\n\r\n{{\"grace\":76101}}"
            ),
        );
        assert_eq!(status(&out), 403);
        // Without a JSON content type (a plain form post): refused too.
        let out = send(
            addr,
            &format!(
                "POST /api/travel HTTP/1.1\r\nHost: {host}\r\nContent-Type: text/plain\r\nContent-Length: 15\r\n\r\n{{\"grace\":76101}}"
            ),
        );
        assert_eq!(status(&out), 403);
        assert_eq!(dll.0.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn the_travel_button_setting_is_kept_in_the_config() {
        let exe = std::env::current_exe().unwrap();
        let dir = exe
            .parent()
            .unwrap()
            .join("codex-server-tests")
            .join("travel-setting");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.toml"), "[lan]\nenabled = false\n").unwrap();
        let hub = Hub::new();
        hub.attach_travel(&dir);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        // On by default.
        assert_eq!(json_body(&get(addr, "/api/travel", &host))["button"], true);
        let (code, v) = call(addr, "PUT", "/api/travel", r#"{"button":false}"#);
        assert_eq!(code, 200);
        assert_eq!(v["button"], false);
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert_eq!(text, "[lan]\nenabled = false\n\n[travel]\nbutton = false\n");
        // Read again at the next start.
        let again = Hub::new();
        again.attach_travel(&dir);
        assert!(!again.travel_view().button);
        let (code, v) = call(addr, "PUT", "/api/travel", r#"{"button":true}"#);
        assert_eq!((code, v["button"].as_bool()), (200, Some(true)));
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert_eq!(text, "[lan]\nenabled = false\n\n[travel]\nbutton = true\n");
        assert_eq!(call(addr, "PUT", "/api/travel", r#"{"button":1}"#).0, 400);
    }

    #[test]
    fn item_icons_are_served_from_their_folder_once_built() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let json = |path: &str| json_body(&get(addr, path, &host));
        assert!(json("/api/items")["icons"].is_null());
        assert_eq!(status(&get(addr, "/icons/items.json", &host)), 404);
        let dir = test_dir("item-icons").join("icons");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("items.json"), br#"{"ids":[1,2]}"#).unwrap();
        std::fs::write(dir.join("items-64.png"), b"PNG sheet").unwrap();
        std::fs::write(dir.join("secret.txt"), b"no").unwrap();
        std::fs::write(dir.with_file_name("config.toml"), b"[lan]\n").unwrap();
        let mut st = ItemsStatus::new(ItemsState::Ready);
        st.build = Some("b1".into());
        hub.set_items(st.clone(), Some(Arc::new(b"{}".to_vec())));
        hub.set_item_icons(Some(dir.clone()), Some("i1".into()));
        assert_eq!(json("/api/items")["icons"], "i1");
        // The list's status set again keeps the icons.
        hub.set_items(st, None);
        assert_eq!(json("/api/items")["icons"], "i1");
        assert_eq!(json("/icons/items.json")["ids"][1], 2);
        let sheet = get(addr, "/icons/items-64.png?b=i1", &host);
        assert!(sheet.contains("Content-Type: image/png"));
        assert!(sheet.contains("immutable"));
        assert!(sheet.ends_with("PNG sheet"));
        // Only plain sheet and manifest names, only from that folder.
        for path in [
            "/icons/secret.txt",
            "/icons/../config.toml",
            "/icons/..%2fconfig.toml",
            "/icons/x/items.json",
            "/icons/Items.json",
            "/icons/.json",
            "/icons/",
            "/icons/nope.png",
        ] {
            assert_eq!(status(&get(addr, path, &host)), 404, "{path}");
        }
        // While the list is rebuilt there are no icons; a failed icon
        // build takes them away.
        hub.set_items(ItemsStatus::new(ItemsState::Building), None);
        assert!(json("/api/items")["icons"].is_null());
        hub.set_item_icons(None, None);
        assert!(json("/api/items")["icons"].is_null());
    }

    #[test]
    fn items_settings_are_saved_in_config_toml() {
        let dir = test_dir("items-settings");
        std::fs::write(
            dir.join("config.toml"),
            "# mine\n[lan]\nenabled = false\n\n[guide]\narrow = true\n",
        )
        .unwrap();
        let hub = Hub::new();
        hub.attach_lan(Lan::open(&dir));
        hub.attach_guide(&dir);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        // Not chosen yet.
        let (st, v) = call(addr, "GET", "/api/items/settings", "");
        assert_eq!((st, v["hidden"].is_null()), (200, true));
        let rev = call(addr, "GET", "/api/items", "").1["settings_rev"].clone();
        let (st, v) = call(
            addr,
            "PUT",
            "/api/items/settings",
            r#"{"hidden":["runes","crafting_materials"]}"#,
        );
        assert_eq!(st, 200);
        assert_eq!(
            v["hidden"],
            serde_json::json!(["runes", "crafting_materials"])
        );
        assert_ne!(call(addr, "GET", "/api/items", "").1["settings_rev"], rev);
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert_eq!(
            text,
            "# mine\n[lan]\nenabled = false\n\n[guide]\narrow = true\n\n[items]\nhidden = \"runes,crafting_materials\"\n"
        );
        // Nothing hidden is a choice too, and it is read back on a start.
        assert_eq!(
            call(addr, "PUT", "/api/items/settings", r#"{"hidden":[]}"#).0,
            200
        );
        let again = Hub::new();
        again.attach_guide(&dir);
        assert_eq!(again.items_settings().hidden, Some(vec![]));
        assert!(
            std::fs::read_to_string(dir.join("config.toml"))
                .unwrap()
                .contains("[guide]\narrow = true\n")
        );
        // Bad names, too many, not JSON: refused, nothing changed.
        for bad in [
            r#"{"hidden":["Runes"]}"#,
            r#"{"hidden":["a\"b"]}"#,
            r#"{"hidden":[""]}"#,
            r#"{"hidden":"runes"}"#,
            "{not json",
        ] {
            assert_eq!(
                call(addr, "PUT", "/api/items/settings", bad).0,
                400,
                "{bad}"
            );
        }
        let many: Vec<String> = (0..101).map(|_| "runes".to_string()).collect();
        let body = serde_json::json!({ "hidden": many }).to_string();
        assert_eq!(call(addr, "PUT", "/api/items/settings", &body).0, 400);
        assert_eq!(hub.items_settings().hidden, Some(vec![]));
        assert_eq!(call(addr, "DELETE", "/api/items/settings", "").0, 405);
        // Following mods: on until switched off, kept by a PUT that does
        // not name it, read back on a start.
        assert!(hub.items_settings().follows_mods());
        let (st, v) = call(
            addr,
            "PUT",
            "/api/items/settings",
            r#"{"hidden":[],"follow_mods":false}"#,
        );
        assert_eq!((st, v["follow_mods"] == false), (200, true));
        assert_eq!(
            call(
                addr,
                "PUT",
                "/api/items/settings",
                r#"{"hidden":["runes"]}"#
            )
            .1["follow_mods"],
            false
        );
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(
            text.contains("[items]\nhidden = \"runes\"\nfollow_mods = false\n"),
            "{text}"
        );
        let again = Hub::new();
        again.attach_guide(&dir);
        assert!(!again.items_settings().follows_mods());
        assert_eq!(
            call(
                addr,
                "PUT",
                "/api/items/settings",
                r#"{"hidden":[],"follow_mods":true}"#
            )
            .0,
            200
        );
        assert!(hub.items_settings().follows_mods());
        assert_eq!(
            call(
                addr,
                "PUT",
                "/api/items/settings",
                r#"{"follow_mods":"yes"}"#
            )
            .0,
            400
        );
        assert!(ItemsSettings::from_config("[items]\nfollow_mods = maybe\n").follows_mods());
        // A config written by hand: an odd value reads as not chosen.
        for (text, want) in [
            (
                "[items]\nhidden = \"runes, other\"\n",
                Some(vec!["runes".to_string(), "other".to_string()]),
            ),
            ("[items]\nhidden = \"\"\n", Some(vec![])),
            ("[items]\nhidden = true\n", None),
            ("[items]\nhidden = \"Bad Name\"\n", None),
            ("[guide]\nhidden = \"runes\"\n", None),
        ] {
            assert_eq!(ItemsSettings::from_config(text).hidden, want, "{text}");
        }
    }

    /// Reads `(event, data)` pairs from an event stream until `stop` says so.
    fn read_events(
        reader: &mut BufReader<TcpStream>,
        mut stop: impl FnMut(&str, &serde_json::Value) -> bool,
    ) -> Vec<(String, serde_json::Value)> {
        let mut out = Vec::new();
        let mut event = String::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            if let Some(name) = line.strip_prefix("event: ") {
                event = name.trim().to_string();
            }
            if let Some(data) = line.strip_prefix("data: ") {
                let v: serde_json::Value = serde_json::from_str(data).unwrap();
                let done = stop(&event, &v);
                out.push((event.clone(), v));
                if done {
                    break;
                }
            }
        }
        out
    }

    #[test]
    fn quests_status_and_list() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let json = |path: &str| json_body(&get(addr, path, &host));
        assert_eq!(json("/api/quests")["state"], "off");
        assert_eq!(status(&get(addr, "/api/quests/list", &host)), 404);
        hub.set_quests(QuestsData {
            state: ItemsState::Building,
            ..Default::default()
        });
        assert_eq!(json("/api/quests")["state"], "building");
        hub.set_quests(QuestsData {
            state: ItemsState::Ready,
            build: Some("q1".into()),
            count: 2,
            list: Some(Arc::new(br#"{"lines":[1,2]}"#.to_vec())),
            ..Default::default()
        });
        let st = json("/api/quests");
        assert_eq!(
            (&st["state"], &st["build"], &st["count"]),
            (&"ready".into(), &"q1".into(), &2.into())
        );
        let list = get(addr, "/api/quests/list", &host);
        assert!(list.contains("no-store"));
        assert_eq!(json_body(&list)["lines"][1], 2);
        // Nothing else lives under the name.
        assert_ne!(status(&get(addr, "/api/quests/other", &host)), 200);
        hub.set_quests(QuestsData {
            state: ItemsState::Failed,
            error: Some("no scripts".into()),
            ..Default::default()
        });
        assert_eq!(json("/api/quests")["error"], "no scripts");
        assert_eq!(status(&get(addr, "/api/quests/list", &host)), 404);
    }

    #[test]
    fn places_status_list_and_symbols() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let json = |path: &str| json_body(&get(addr, path, &host));
        assert_eq!(json("/api/places")["state"], "off");
        assert_eq!(status(&get(addr, "/api/places/list", &host)), 404);
        assert_eq!(status(&get(addr, "/api/places/symbols", &host)), 404);
        assert_eq!(status(&get(addr, "/places/symbol/1.png", &host)), 404);
        let dir = std::env::temp_dir().join(format!("codex-places-api-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("1.png"), b"PNG-one").unwrap();
        std::fs::write(dir.join("symbols.json"), b"{}").unwrap();
        hub.set_places(PlacesData {
            state: ItemsState::Ready,
            build: Some("p1".into()),
            count: 2,
            list: Some(Arc::new(br#"{"places":[1,2]}"#.to_vec())),
            symbols: Some(Arc::new(br#"{"symbols":[{"icon":1}]}"#.to_vec())),
            symbols_dir: Some(dir.clone()),
            ..Default::default()
        });
        let st = json("/api/places");
        assert_eq!(st["state"], "ready");
        assert_eq!(st["build"], "p1");
        assert_eq!(st["count"], 2);
        assert_eq!(st["symbols"], true);
        assert_eq!(json("/api/places/list")["places"][1], 2);
        assert_eq!(json("/api/places/symbols")["symbols"][0]["icon"], 1);
        let png = get(addr, "/places/symbol/1.png?v=p1", &host);
        assert_eq!(status(&png), 200);
        assert!(png.contains("image/png") && png.contains("immutable") && png.ends_with("PNG-one"));
        // Only a symbol's number names a file.
        for path in [
            "/places/symbol/2.png",
            "/places/symbol/symbols.json",
            "/places/symbol/../1.png",
            "/places/symbol/%2e%2e/1.png",
            "/places/symbol/1.png/",
            "/places/symbol/123456.png",
            "/places/symbol/-1.png",
            "/places/symbol/.png",
        ] {
            assert_eq!(status(&get(addr, path, &host)), 404, "{path}");
        }
        // Without the cut symbols the list still serves.
        hub.set_places(PlacesData {
            state: ItemsState::Ready,
            list: Some(Arc::new(b"{}".to_vec())),
            ..Default::default()
        });
        assert_eq!(json("/api/places")["symbols"], false);
        assert_eq!(status(&get(addr, "/places/symbol/1.png", &host)), 404);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A live position on `map` at pixel (x, y).
    fn at_px(map: MapName, x: f32, y: f32) -> Position {
        let mut p = Position::with_status(Status::Tracking, 1);
        p.map = Some(MapPoint {
            name: map,
            x,
            y,
            live: true,
        });
        p
    }

    #[test]
    fn logbook_routes_record_live_and_forget() {
        let dir = test_dir("logbook");
        let hub = Hub::new();
        hub.attach_explored(&dir);
        hub.attach_logbook(&dir);
        start_progress(hub.clone()).unwrap();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let json = |path: &str| json_body(&get(addr, path, &host));
        let wait = |path: &str, f: &dyn Fn(&serde_json::Value) -> bool| {
            let end = Instant::now() + Duration::from_secs(4);
            while Instant::now() < end {
                if f(&json(path)) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        // No character yet.
        let v = json("/api/logbook");
        assert_eq!(v["format"], 1);
        assert!(v["character"].is_null() && v["totals"].is_null());
        assert_eq!(
            call(addr, "POST", "/api/logbook/settings", r#"{"record":false}"#).0,
            409
        );
        assert_eq!(
            call(addr, "POST", "/api/logbook/forget", r#"{"what":"all"}"#).0,
            409
        );

        let mut s = TcpStream::connect(addr).unwrap();
        write!(s, "GET /events HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut reader = BufReader::new(s);
        let first = read_events(&mut reader, |e, _| e == "logbook");
        assert!(first.last().unwrap().1["character"].is_null());

        // A character walks 30 m east, with its level read.
        let who = Character::new(0, "Tester");
        hub.set_character(who.clone());
        hub.try_set_live(Live {
            level: Some(9),
            deaths: 0,
            ..Default::default()
        });
        let t0 = 1_797_030_000_000u64;
        for i in 0..=60 {
            let mut p = at_px(MapName::Overworld, 1000.0 + i as f32 * 0.5, 1000.0);
            p.unix_ms = t0 + i * 100;
            hub.publish(p);
            std::thread::sleep(Duration::from_millis(3));
        }
        assert!(wait("/api/logbook", &|v| v["totals"]["walked_m"]
            .as_f64()
            .is_some_and(|m| m >= 25.0)));
        let v = json("/api/logbook");
        assert_eq!(v["character"]["key"], who.key.as_str());
        assert_eq!(v["character"]["name"], "Tester");
        assert_eq!(v["character"]["level"], 9);
        let got = read_events(&mut reader, |e, v| {
            e == "logbook" && v["character"]["name"] == "Tester"
        });
        assert_eq!(got.last().unwrap().0, "logbook");
        let trail = json("/api/logbook/trail?map=overworld");
        assert_eq!(trail["map"], "overworld");
        assert!(trail["pieces"][0].as_array().unwrap().len() >= 4, "{trail}");
        assert!(
            json("/api/logbook/trail?map=dlc")["pieces"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            status(&get(addr, "/api/logbook/trail?map=moon", &host)),
            400
        );

        // A death and a level up: events, newest first, by kind.
        // And two normal enemies killed (stage 35): counted, no events.
        hub.try_set_live(Live {
            level: Some(10),
            deaths: 1,
            kills: 2,
            recent_kills: vec![
                crate::logbook::KillSeen {
                    npc_param: 43_000_010,
                    model: 4300,
                    name_id: None,
                    name: None,
                    near: false,
                };
                2
            ],
            ..Default::default()
        });
        let mut p = at_px(MapName::Overworld, 1030.0, 1000.0);
        p.unix_ms = t0 + 7000;
        hub.publish(p);
        assert!(wait("/api/logbook/events", &|v| v["events"]
            .as_array()
            .is_some_and(|e| e.len() == 2)));
        assert!(wait("/api/logbook", &|v| v["totals"]["kills"] == 2));
        let v = json("/api/logbook");
        assert_eq!(v["kills"][0]["name"], "Wandering Noble");
        assert_eq!(v["kills"][0]["model"], "c4300");
        assert_eq!(v["kills"][0]["critter"], false);
        assert_eq!(v["kills"][0]["count"], 2);
        let e = json("/api/logbook/events?kinds=death");
        assert_eq!(e["events"][0]["kind"], "death");
        assert_eq!(e["events"].as_array().unwrap().len(), 1);
        assert_eq!(e["more"], false);
        let e = json("/api/logbook/events?kinds=death%2Clevel&limit=1");
        assert_eq!(e["events"].as_array().unwrap().len(), 1);
        assert_eq!(e["more"], true);
        let t = e["events"][0]["t"].as_u64().unwrap();
        let older = json(&format!("/api/logbook/events?from={t}"));
        assert!(
            older["events"]
                .as_array()
                .unwrap()
                .iter()
                .all(|x| x["t"].as_u64().unwrap() < t)
        );
        assert_eq!(
            status(&get(addr, "/api/logbook/events?kinds=dance", &host)),
            400
        );
        assert_eq!(
            status(&get(addr, "/api/logbook/events?limit=0", &host)),
            400
        );
        assert_eq!(status(&get(addr, "/api/logbook/events?from=x", &host)), 400);

        // Settings, per character, kept.
        let (st, v) = call(addr, "POST", "/api/logbook/settings", r#"{"trail":false}"#);
        assert_eq!(st, 200);
        assert_eq!(
            v,
            serde_json::json!({"record": true, "trail": false, "journey": true, "kills": true, "critters": true})
        );
        assert_eq!(json("/api/logbook")["settings"]["trail"], false);
        assert!(
            dir.join("logbook")
                .join(&who.key)
                .join("settings.json")
                .exists()
        );
        assert_eq!(
            call(addr, "POST", "/api/logbook/settings", r#"{"trail":1}"#).0,
            400
        );
        assert_eq!(
            call(addr, "POST", "/api/logbook/settings", r#"{"other":true}"#).0,
            400
        );
        let (_, v) = call(addr, "POST", "/api/logbook/settings", r#"{"record":false}"#);
        assert_eq!(v["record"], false);
        assert!(!hub.logbook_reading());
        call(addr, "POST", "/api/logbook/settings", r#"{"record":true}"#);
        assert!(hub.logbook_reading());
        assert!(hub.kills_watching());
        let (_, v) = call(addr, "POST", "/api/logbook/settings", r#"{"kills":false}"#);
        assert_eq!(v["kills"], false);
        assert!(hub.logbook_reading() && !hub.kills_watching());
        call(addr, "POST", "/api/logbook/settings", r#"{"kills":true}"#);
        assert!(hub.kills_watching());
        // Critters off (stage 37): the watch goes on, for the enemies.
        let (_, v) = call(
            addr,
            "POST",
            "/api/logbook/settings",
            r#"{"critters":false}"#,
        );
        assert_eq!(
            (v["critters"].clone(), v["kills"].clone()),
            (false.into(), true.into())
        );
        assert!(hub.kills_watching());
        call(
            addr,
            "POST",
            "/api/logbook/settings",
            r#"{"critters":true}"#,
        );

        // Forget.
        assert_eq!(
            call(addr, "POST", "/api/logbook/forget", r#"{"what":"nothing"}"#).0,
            400
        );
        assert_eq!(call(addr, "GET", "/api/logbook/forget", "").0, 405);
        let (st, _) = call(addr, "POST", "/api/logbook/forget", r#"{"what":"journey"}"#);
        assert_eq!(st, 200);
        assert!(
            json("/api/logbook/events")["events"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let (st, v) = call(addr, "POST", "/api/logbook/forget", r#"{"what":"all"}"#);
        assert_eq!(st, 200);
        assert_eq!(v["totals"]["deaths"], 0);
        assert_eq!(v["totals"]["kills"], 0);
        assert!(v["kills"].as_array().unwrap().is_empty());
        assert!(
            json("/api/logbook/trail?map=overworld")["pieces"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        hub.save_logbook();
        assert!(
            dir.join("logbook")
                .join(&who.key)
                .join("totals.json")
                .exists()
        );
        assert_eq!(status(&get(addr, "/api/logbook/other", &host)), 404);
    }

    #[test]
    fn explored_map_per_character_live_and_kept() {
        use crate::explored::{CELL_M, GRID, cell_of};
        let dir = test_dir("explored");
        let hub = Hub::new();
        hub.attach_explored(&dir);
        start_progress(hub.clone()).unwrap();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let view = || json_body(&get(addr, "/api/explored", &host));
        let wait = |f: &dyn Fn(&serde_json::Value) -> bool| {
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                if f(&view()) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        let v = view();
        assert_eq!(v["recording"], true);
        assert_eq!(v["character"], serde_json::Value::Null);
        assert_eq!(v["cell_m"], CELL_M as f64);
        assert_eq!(v["grid"], GRID);
        // Nothing is counted before a character is known.
        hub.publish(at_px(MapName::Overworld, 1000.0, 1000.0));
        std::thread::sleep(Duration::from_millis(100));
        assert!(view()["maps"].as_object().unwrap().is_empty());
        assert_eq!(call(addr, "DELETE", "/api/explored", "").0, 409);

        let mut s = TcpStream::connect(addr).unwrap();
        write!(s, "GET /events HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut reader = BufReader::new(s);
        let first = read_events(&mut reader, |e, _| e == "explored");
        assert_eq!(
            first.last().unwrap().1["all"]["character"],
            serde_json::Value::Null
        );

        let a = Character::new(0, "Tester");
        hub.set_character(a.clone());
        hub.publish(at_px(MapName::Overworld, 1001.0, 1000.0));
        let cell = cell_of(1001.0, 1000.0).unwrap();
        assert!(wait(&|v| v["maps"]["overworld"]
            .as_array()
            .is_some_and(|c| c.contains(&cell.into()))));
        assert_eq!(view()["character"], "Tester");
        let got = read_events(&mut reader, |e, v| {
            e == "explored" && v["all"]["character"] == "Tester"
        });
        assert!(
            got.last().unwrap().1["all"]["maps"]["overworld"]
                .as_array()
                .unwrap()
                .contains(&cell.into())
        );
        // A walk on: only the new cells come.
        hub.publish(at_px(MapName::Overworld, 1001.0, 1300.0));
        let far = cell_of(1001.0, 1300.0).unwrap();
        let got = read_events(&mut reader, |e, v| {
            e == "explored" && v.get("add").is_some()
        });
        let add = &got.last().unwrap().1["add"]["overworld"];
        assert!(add.as_array().unwrap().contains(&far.into()), "{add}");
        assert!(!add.as_array().unwrap().contains(&cell.into()));
        // Another map, in a dungeon (not live) and while not tracking:
        // only the live position counts.
        hub.publish(at_px(MapName::Underground, 500.0, 500.0));
        assert!(wait(&|v| v["maps"]["underground"].is_array()));
        let mut dungeon = at_px(MapName::Overworld, 5000.0, 5000.0);
        dungeon.map.as_mut().unwrap().live = false;
        hub.publish(dungeon);
        std::thread::sleep(Duration::from_millis(150));
        assert!(
            !view()["maps"]["overworld"]
                .as_array()
                .unwrap()
                .contains(&cell_of(5000.0, 5000.0).unwrap().into())
        );

        // Another character starts empty; the first one's is saved.
        let b = Character::new(1, "Second");
        hub.set_character(b.clone());
        hub.publish(at_px(MapName::Dlc, 2000.0, 2000.0));
        assert!(wait(&|v| v["character"] == "Second"));
        let v = view();
        assert!(v["maps"]["overworld"].is_null(), "{v}");
        assert!(
            dir.join("explored")
                .join(format!("{}.json", a.key))
                .exists()
        );
        let got = read_events(&mut reader, |e, v| {
            e == "explored" && v["all"]["character"] == "Second"
        });
        assert!(got.last().unwrap().1["all"]["maps"]["overworld"].is_null());

        // Recording off: nothing counts, and the choice is in config.toml.
        assert_eq!(
            call(addr, "PUT", "/api/explored", r#"{"record":false}"#).0,
            200
        );
        assert_eq!(view()["recording"], false);
        let before = view()["maps"].clone();
        hub.publish(at_px(MapName::Dlc, 3000.0, 3000.0));
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(view()["maps"], before);
        assert!(
            std::fs::read_to_string(dir.join("config.toml"))
                .unwrap()
                .contains("record = false")
        );
        assert_eq!(
            call(addr, "PUT", "/api/explored", r#"{"record":"x"}"#).0,
            400
        );
        assert_eq!(
            call(addr, "PUT", "/api/explored", r#"{"record":true}"#).0,
            200
        );

        // Back to the first: its map is read back.
        hub.set_character(a.clone());
        hub.publish(at_px(MapName::Overworld, 9000.0, 9000.0));
        assert!(wait(&|v| v["character"] == "Tester"
            && v["maps"]["overworld"]
                .as_array()
                .is_some_and(|c| c.contains(&far.into()))));
        // Kept over a restart.
        hub.save_explored();
        let again = Hub::new();
        again.attach_explored(&dir);
        again.set_character(a.clone());
        again.observe_explored(None);
        assert!(again.explored_view().0.maps[&MapName::Overworld].contains(&far));
        // Forget: the character's map is empty and its file gone.
        let (st, v) = call(addr, "DELETE", "/api/explored", "");
        assert_eq!(st, 200);
        assert!(v["maps"].as_object().unwrap().is_empty());
        assert!(
            !dir.join("explored")
                .join(format!("{}.json", a.key))
                .exists()
        );
        assert!(
            dir.join("explored")
                .join(format!("{}.json", b.key))
                .exists()
        );
    }

    #[test]
    fn event_stream_sends_items_and_picked_changes() {
        let hub = Hub::new();
        hub.set_picked(vec![5, 1]);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let mut s = TcpStream::connect(addr).unwrap();
        write!(
            s,
            "GET /events HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            addr.port()
        )
        .unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut reader = BufReader::new(s);
        // On connect: the items' status and every picked flag.
        let first = read_events(&mut reader, |e, _| e == "picked");
        assert_eq!(first[0].0, "items");
        assert_eq!(first[0].1["state"], "off");
        assert_eq!(first[1].1, serde_json::json!({"all": [1, 5]}));
        // A pickup, then a character with other flags.
        hub.set_picked(vec![1, 5, 9]);
        let ev = read_events(&mut reader, |e, _| e == "picked");
        assert_eq!(
            ev.last().unwrap().1,
            serde_json::json!({"add": [9], "remove": []})
        );
        hub.set_picked(vec![9, 2]);
        let ev = read_events(&mut reader, |e, _| e == "picked");
        assert_eq!(
            ev.last().unwrap().1,
            serde_json::json!({"add": [2], "remove": [1, 5]})
        );
        // The same flags again: nothing sent; the list's status: sent.
        hub.set_picked(vec![2, 9]);
        hub.set_items(ItemsStatus::new(ItemsState::Building), None);
        let ev = read_events(&mut reader, |e, _| e == "items" || e == "picked");
        assert_eq!(ev.last().unwrap().0, "items");
        assert_eq!(ev.last().unwrap().1["state"], "building");
        assert_eq!(diff(&[1, 2, 3], &[2, 4]), (vec![4], vec![1, 3]));
    }

    // --- LAN access ------------------------------------------------------------

    /// This machine's LAN address: connections to it come from a
    /// non-loopback peer, as a phone's would. `None` without a network.
    fn lan_ip() -> Option<IpAddr> {
        let ip = lan::lan_addresses().first().copied();
        if ip.is_none() {
            eprintln!("no LAN address: LAN test skipped");
        }
        ip
    }

    /// A server with LAN access on, its loopback and its LAN address.
    fn lan_server(name: &str) -> Option<(Arc<Hub>, SocketAddr, SocketAddr)> {
        let ip = lan_ip()?;
        let hub = Hub::new();
        hub.attach_store(store(name));
        let mut l = Lan::default();
        l.set_enabled(true, now_ms()).unwrap();
        hub.attach_lan(l);
        let local = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        Some((hub, local, SocketAddr::new(ip, local.port())))
    }

    /// A request from a LAN device: IP literal `Host`, the device's cookie.
    fn lan_req(addr: SocketAddr, method: &str, path: &str, cookie: &str, body: &str) -> String {
        let cookie = if cookie.is_empty() {
            String::new()
        } else {
            format!("Cookie: {cookie}\r\n")
        };
        send(
            addr,
            &format!(
                "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\n{cookie}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    }

    fn status(out: &str) -> u16 {
        out.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0)
    }

    fn json_body(out: &str) -> serde_json::Value {
        let body = out.split_once("\r\n\r\n").map_or("", |(_, b)| b);
        serde_json::from_str(body).unwrap_or_default()
    }

    fn code(local: SocketAddr) -> String {
        let (st, v) = call(local, "GET", "/api/lan", "");
        assert_eq!(st, 200, "{v}");
        v["code"].as_str().expect("a code").to_string()
    }

    /// Pairs as a LAN device and returns its cookie (`codex_device=...`).
    fn pair_device(local: SocketAddr, lan: SocketAddr, name: &str) -> String {
        let body = format!(r#"{{"code":"{}","name":"{name}"}}"#, code(local));
        let out = lan_req(lan, "POST", "/api/pair", "", &body);
        assert_eq!(status(&out), 200, "{out}");
        let line = out
            .lines()
            .find(|l| l.starts_with("Set-Cookie: "))
            .expect("a cookie");
        line["Set-Cookie: ".len()..]
            .split(';')
            .next()
            .unwrap()
            .to_string()
    }

    fn wait_until(what: &str, mut f: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if f() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out waiting for {what}");
    }

    #[test]
    fn peer_decides_not_host() {
        assert!(is_local("127.0.0.1".parse().unwrap()));
        assert!(is_local("127.4.5.6".parse().unwrap()));
        assert!(is_local("::1".parse().unwrap()));
        assert!(is_local("::ffff:127.0.0.1".parse().unwrap()));
        assert!(!is_local("192.0.2.7".parse().unwrap()));
        assert!(!is_local("::ffff:192.0.2.7".parse().unwrap()));
        assert!(lan_host_allowed(Some("192.0.2.7:47811"), 47811));
        assert!(lan_host_allowed(Some("[2001:db8::1]:47811"), 47811));
        for bad in [
            "localhost:47811",
            "127.0.0.1.evil.example:47811",
            "evil.example:47811",
            "192.0.2.7",
            "192.0.2.7:80",
            "",
        ] {
            assert!(!lan_host_allowed(Some(bad), 47811), "{bad}");
        }
        assert!(!lan_host_allowed(None, 47811));
    }

    #[test]
    fn lan_off_refuses_connections() {
        let Some(ip) = lan_ip() else { return };
        let hub = Hub::new();
        let local = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let lan = SocketAddr::new(ip, local.port());
        assert!(TcpStream::connect_timeout(&lan, Duration::from_secs(1)).is_err());
        // On from this PC's page: the LAN address answers (pairing screen).
        let (st, v) = call(local, "POST", "/api/lan", r#"{"enabled":true}"#);
        assert_eq!((st, &v["enabled"]), (200, &serde_json::json!(true)), "{v}");
        assert_eq!(v["listen_error"], serde_json::Value::Null);
        assert!(lan_req(lan, "GET", "/", "", "").ends_with("<html>pairing</html>"));
        assert_eq!(status(&get(local, "/api/position", "localhost")), 200);
        // Off again: refused on the LAN address, loopback still served.
        let (st, _) = call(local, "POST", "/api/lan", r#"{"enabled":false}"#);
        assert_eq!(st, 200);
        assert!(TcpStream::connect_timeout(&lan, Duration::from_secs(1)).is_err());
        assert_eq!(status(&get(local, "/api/position", "localhost")), 200);
    }

    #[test]
    fn unpaired_lan_device_gets_only_the_pairing_screen() {
        let Some((hub, local, lan)) = lan_server("lan-unpaired") else {
            return;
        };
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("map");
        hub.set_map(
            MapName::Overworld,
            MapStatus::new(MapState::Ready),
            Some(dir.clone()),
        );
        hub.set_map(MapName::Dlc, MapStatus::new(MapState::Ready), Some(dir));
        hub.publish(pos(12.5));
        call(local, "POST", "/api/routes", r#"{"name":"Secret run"}"#);
        // The page address shows the pairing screen and its own files.
        assert!(lan_req(lan, "GET", "/", "", "").ends_with("<html>pairing</html>"));
        assert!(lan_req(lan, "GET", "/index.html", "", "").ends_with("<html>pairing</html>"));
        assert!(lan_req(lan, "GET", "/pair.js", "", "").ends_with("// pairing"));
        // Nothing else: no page, position, data, events, tiles or export.
        for path in [
            "/app.js",
            "/api/position",
            "/api/data",
            "/api/map",
            "/api/selftest",
            "/api/items",
            "/api/items/list",
            "/api/items/picked",
            "/api/items/settings",
            "/icons/items.json",
            "/icons/items-64.png",
            "/api/details",
            "/api/places",
            "/api/places/list",
            "/api/places/symbols",
            "/places/symbol/1.png",
            "/api/path/springs",
            "/api/quests",
            "/api/quests/list",
            "/api/logbook",
            "/api/logbook/events",
            "/api/logbook/trail?map=overworld",
            "/events",
            "/map/-1/0_0.jpg",
            "/map/dlc/-1/0_0.jpg",
            "/api/routes/secret-run/export",
            "/api/lan",
            "/api/lan/qr.svg",
        ] {
            let out = lan_req(lan, "GET", path, "", "");
            assert_eq!(status(&out), 403, "{path}: {out}");
            assert!(!out.contains("12.5") && !out.contains("Secret"), "{path}");
        }
        for (method, path, body) in [
            ("POST", "/api/routes", r#"{"name":"x"}"#),
            ("DELETE", "/api/routes/secret-run", ""),
            ("POST", "/api/lan", r#"{"enabled":false}"#),
            ("DELETE", "/api/lan/devices", ""),
        ] {
            assert_eq!(status(&lan_req(lan, method, path, "", body)), 403, "{path}");
        }
        // A made-up token is no token.
        let fake = format!("{}={}", lan::COOKIE, "ab".repeat(32));
        assert_eq!(
            status(&lan_req(lan, "GET", "/api/position", &fake, "")),
            403
        );
        // `Host: localhost` from a LAN peer is refused, as is a DNS name.
        for host in [format!("localhost:{}", lan.port()), "evil.example".into()] {
            let out = get(lan, "/", &host);
            assert!(
                out.starts_with("HTTP/1.1 403") && out.contains("host not allowed"),
                "{host}"
            );
        }
        // The session says who it is: not paired, no data.
        let s = json_body(&lan_req(lan, "GET", "/api/session", "", ""));
        assert_eq!(
            (&s["local"], &s["access"], &s["pairing"]),
            (&false.into(), &false.into(), &true.into())
        );
        assert_eq!(s["peer"], lan.ip().to_string());
        assert_eq!(
            json_body(&get(local, "/api/session", "localhost"))["local"],
            true
        );
        assert_eq!(hub.with_store(|s| s.view().routes.len()), Some(1));
    }

    #[test]
    fn pairing_gives_the_same_page_and_data_but_no_admin() {
        let Some((hub, local, lan)) = lan_server("lan-pairing") else {
            return;
        };
        hub.publish(pos(12.5));
        call(local, "POST", "/api/routes", r#"{"name":"Shared run"}"#);
        // A wrong code is refused and counted.
        let right = code(local);
        let wrong = format!("{:06}", (right.parse::<u32>().unwrap() + 1) % 1_000_000);
        let out = lan_req(
            lan,
            "POST",
            "/api/pair",
            "",
            &format!(r#"{{"code":"{wrong}","name":"Phone"}}"#),
        );
        assert_eq!(status(&out), 403);
        assert!(!out.contains("Set-Cookie"));
        assert!(
            json_body(&out)["error"]
                .as_str()
                .unwrap()
                .contains("4 tries left")
        );
        assert_eq!(call(local, "GET", "/api/lan", "").1["wrong_tries"], 1);

        // The right code: a cookie with the token, as asked.
        let out = lan_req(
            lan,
            "POST",
            "/api/pair",
            "",
            &format!(r#"{{"code":"{right}","name":"Android phone"}}"#),
        );
        assert_eq!(status(&out), 200, "{out}");
        let set = out.lines().find(|l| l.starts_with("Set-Cookie: ")).unwrap();
        for attr in [
            "; HttpOnly",
            "; SameSite=Strict",
            "; Path=/",
            "; Max-Age=34560000",
        ] {
            assert!(set.contains(attr), "{set}");
        }
        let cookie = set["Set-Cookie: ".len()..]
            .split(';')
            .next()
            .unwrap()
            .to_string();
        assert_eq!(cookie.len(), lan::COOKIE.len() + 1 + 64);
        // The code is renewed after a pairing.
        let (_, v) = call(local, "GET", "/api/lan", "");
        assert_ne!(v["code"], right.as_str());
        assert_eq!(v["devices"][0]["name"], "Android phone");
        assert!(
            !v.to_string().contains("token"),
            "no token hash in the view"
        );

        // The page and the data, as on the PC.
        assert!(lan_req(lan, "GET", "/", &cookie, "").ends_with("<html>codex</html>"));
        assert!(lan_req(lan, "GET", "/api/position", &cookie, "").contains("12.5"));
        let data = json_body(&lan_req(lan, "GET", "/api/data", &cookie, ""));
        assert_eq!(data["routes"][0]["name"], "Shared run");
        let out = lan_req(
            lan,
            "POST",
            "/api/markers",
            &cookie,
            r#"{"label":"From the phone","x":1,"y":2}"#,
        );
        assert_eq!(status(&out), 201, "{out}");
        assert_eq!(
            call(local, "GET", "/api/data", "").1["markers"][0]["label"],
            "From the phone"
        );
        let s = json_body(&lan_req(lan, "GET", "/api/session", &cookie, ""));
        assert_eq!(
            (&s["access"], &s["local"], &s["device"]),
            (&true.into(), &false.into(), &"Android phone".into())
        );
        // A cross-site write is still refused for a paired device.
        let out = send(
            lan,
            &format!(
                "POST /api/markers HTTP/1.1\r\nHost: {lan}\r\nOrigin: http://evil.example\r\nCookie: {cookie}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
            ),
        );
        assert_eq!(status(&out), 403);

        // The LAN admin stays on the PC, token or not.
        for (method, path, body) in [
            ("GET", "/api/lan", ""),
            ("GET", "/api/lan/qr.svg", ""),
            ("POST", "/api/lan", r#"{"enabled":false}"#),
            ("POST", "/api/lan/code", "{}"),
            ("DELETE", "/api/lan/devices", ""),
        ] {
            let out = lan_req(lan, method, path, &cookie, body);
            assert_eq!(status(&out), 403, "{method} {path}: {out}");
        }
        let id = call(local, "GET", "/api/lan", "").1["devices"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let out = lan_req(
            lan,
            "DELETE",
            &format!("/api/lan/devices/{id}"),
            &cookie,
            "",
        );
        assert_eq!(status(&out), 403);
        assert!(hub.lan_enabled());
        assert_eq!(
            call(local, "GET", "/api/lan", "").1["devices"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // The QR code on the PC.
        let qr = get(
            local,
            &format!("/api/lan/qr.svg?addr={}", lan.ip()),
            "localhost",
        );
        assert!(
            qr.contains("Content-Type: image/svg+xml") && qr.ends_with("</svg>"),
            "{qr}"
        );
    }

    #[test]
    fn five_wrong_codes_pause_pairing() {
        let Some((_hub, local, lan)) = lan_server("lan-lockout") else {
            return;
        };
        let right = code(local);
        let wrong = format!("{:06}", (right.parse::<u32>().unwrap() + 7) % 1_000_000);
        for _ in 0..lan::MAX_TRIES {
            let out = lan_req(
                lan,
                "POST",
                "/api/pair",
                "",
                &format!(r#"{{"code":"{wrong}","name":"x"}}"#),
            );
            assert_eq!(status(&out), 403);
        }
        let out = lan_req(
            lan,
            "POST",
            "/api/pair",
            "",
            &format!(r#"{{"code":"{right}","name":"x"}}"#),
        );
        assert_eq!(status(&out), 403);
        assert_eq!(json_body(&out)["paused"], true, "{out}");
        let (_, v) = call(local, "GET", "/api/lan", "");
        assert_eq!(
            (&v["paused"], &v["code"]),
            (&"wrong_codes".into(), &serde_json::Value::Null)
        );
        assert_eq!(
            json_body(&lan_req(lan, "GET", "/api/session", "", ""))["pairing"],
            false
        );
        // The player asks for a new code: pairing works again.
        let (st, v) = call(local, "POST", "/api/lan/code", "{}");
        assert_eq!((st, &v["paused"]), (200, &serde_json::Value::Null));
        pair_device(local, lan, "Tablet");
    }

    /// Opens `/events` as a device and reads until `want` appears.
    fn read_events_until(reader: &mut BufReader<TcpStream>, want: &str) -> String {
        let mut seen = String::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            seen.push_str(&line);
            if seen.contains(want) {
                break;
            }
        }
        seen
    }

    fn open_events(lan: SocketAddr, cookie: &str) -> BufReader<TcpStream> {
        let mut s = TcpStream::connect(lan).unwrap();
        write!(
            s,
            "GET /events HTTP/1.1\r\nHost: {lan}\r\nCookie: {cookie}\r\n\r\n"
        )
        .unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        BufReader::new(s)
    }

    /// Reads to the end: the server closed the stream.
    fn closed(mut reader: BufReader<TcpStream>) -> bool {
        let mut rest = String::new();
        reader.read_to_string(&mut rest).is_ok()
    }

    #[test]
    fn removal_cuts_an_open_event_stream() {
        let Some((hub, local, lan)) = lan_server("lan-cutoff") else {
            return;
        };
        let phone = pair_device(local, lan, "Phone");
        let tablet = pair_device(local, lan, "Tablet");
        let mut phone_events = open_events(lan, &phone);
        let mut tablet_events = open_events(lan, &tablet);
        hub.publish(pos(3.0));
        assert!(read_events_until(&mut phone_events, "event: position").contains("200 OK"));
        assert!(read_events_until(&mut tablet_events, "event: position").contains("200 OK"));

        // Remove the phone: its stream says why and ends; the tablet stays.
        let (_, v) = call(local, "GET", "/api/lan", "");
        let phone_id = v["devices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["name"] == "Phone")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (st, _) = call(local, "DELETE", &format!("/api/lan/devices/{phone_id}"), "");
        assert_eq!(st, 200);
        let bye = read_events_until(&mut phone_events, "reason\":\"removed\"}\n\n");
        assert!(
            bye.contains("event: bye\ndata: {\"reason\":\"removed\"}"),
            "{bye}"
        );
        assert!(closed(phone_events));
        // Back to the pairing screen, no data.
        assert!(lan_req(lan, "GET", "/", &phone, "").ends_with("<html>pairing</html>"));
        assert_eq!(
            status(&lan_req(lan, "GET", "/api/position", &phone, "")),
            403
        );
        hub.publish(pos(4.0));
        assert!(read_events_until(&mut tablet_events, "\"local\":[4.0").contains("[4.0"));
        assert_eq!(status(&lan_req(lan, "GET", "/api/data", &tablet, "")), 200);

        // Remove all: the tablet is cut off too.
        let (st, v) = call(local, "DELETE", "/api/lan/devices", "");
        assert_eq!((st, v["devices"].as_array().unwrap().len()), (200, 0));
        let bye = read_events_until(&mut tablet_events, "reason");
        assert!(bye.contains("\"removed\""), "{bye}");
        assert!(closed(tablet_events));
        assert_eq!(status(&lan_req(lan, "GET", "/api/data", &tablet, "")), 403);
    }

    #[test]
    fn lan_off_cuts_devices_and_keeps_their_pairing() {
        let Some((hub, local, lan)) = lan_server("lan-off-cut") else {
            return;
        };
        let phone = pair_device(local, lan, "Phone");
        let mut events = open_events(lan, &phone);
        hub.publish(pos(5.0));
        assert!(read_events_until(&mut events, "event: position").contains("200 OK"));
        wait_until("the stream to be registered", || {
            hub.conns.lock().unwrap().len() == 1
        });
        let (st, _) = call(local, "POST", "/api/lan", r#"{"enabled":false}"#);
        assert_eq!(st, 200);
        let bye = read_events_until(&mut events, "reason");
        assert!(bye.contains("\"lan_off\""), "{bye}");
        assert!(closed(events));
        wait_until("the stream to be gone", || {
            hub.conns.lock().unwrap().is_empty()
        });
        assert!(TcpStream::connect_timeout(&lan, Duration::from_secs(1)).is_err());
        // Back on: still paired.
        call(local, "POST", "/api/lan", r#"{"enabled":true}"#);
        assert!(lan_req(lan, "GET", "/api/position", &phone, "").contains("5"));
    }

    #[test]
    fn pc_page_hears_lan_changes() {
        let Some((_hub, local, lan)) = lan_server("lan-events") else {
            return;
        };
        let mut s = TcpStream::connect(local).unwrap();
        write!(
            s,
            "GET /events HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            local.port()
        )
        .unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut reader = BufReader::new(s);
        std::thread::sleep(Duration::from_millis(100));
        pair_device(local, lan, "Phone");
        assert!(read_events_until(&mut reader, "event: lan").contains("event: lan"));
    }

    /// Windows: the all-interfaces listener opens and closes next to the
    /// loopback one, which stays, so this PC's open event stream outlives
    /// both switches. (A second loopback address stands in for 0.0.0.0:
    /// Linux refuses 0.0.0.0:p next to 127.0.0.1:p, Windows does not.)
    #[test]
    fn side_by_side_listeners_keep_this_pcs_connections() {
        let hub = Hub::new();
        hub.set_platform(Platform::Windows);
        let other = Ipv4Addr::new(127, 0, 0, 2);
        let local = start_with("127.0.0.1:0", hub.clone(), ASSETS, other).unwrap();
        let all = SocketAddr::from((other, local.port()));
        let connects =
            |a: SocketAddr| TcpStream::connect_timeout(&a, Duration::from_secs(1)).is_ok();
        assert!(
            !connects(all),
            "all-interfaces listener open while LAN access is off"
        );
        let mut events = open_events(local, "");
        hub.publish(pos(1.0));
        assert!(read_events_until(&mut events, "event: position").contains("event: position"));

        let (st, v) = call(local, "POST", "/api/lan", r#"{"enabled":true}"#);
        assert_eq!(
            (st, &v["listen_error"]),
            (200, &serde_json::Value::Null),
            "{v}"
        );
        assert_eq!(v["platform"], "windows");
        assert!(
            connects(all),
            "all-interfaces listener not open with LAN access on"
        );
        hub.publish(pos(2.0));
        assert!(read_events_until(&mut events, "[2.0").contains("[2.0"));

        let (st, _) = call(local, "POST", "/api/lan", r#"{"enabled":false}"#);
        assert_eq!(st, 200);
        assert!(
            !connects(all),
            "all-interfaces listener still open with LAN access off"
        );
        hub.publish(pos(3.0));
        assert!(read_events_until(&mut events, "[3.0").contains("[3.0"));
        assert_eq!(status(&get(local, "/api/position", "localhost")), 200);
        // And on again: the port is free for the all-interfaces listener.
        let (st, v) = call(local, "POST", "/api/lan", r#"{"enabled":true}"#);
        assert_eq!(
            (st, &v["listen_error"]),
            (200, &serde_json::Value::Null),
            "{v}"
        );
        assert!(connects(all));
    }

    /// The port taken by another program: `start` fails (the DLL tries again
    /// later), nothing panics.
    #[test]
    fn port_in_use_is_an_error() {
        let other = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = other.local_addr().unwrap().port();
        let hub = Hub::new();
        let e = start(&format!("127.0.0.1:{port}"), hub.clone(), ASSETS).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AddrInUse);
        drop(other);
        assert!(start(&format!("127.0.0.1:{port}"), hub, ASSETS).is_ok());
    }

    /// Windows: the loopback listener is exclusive, so another program
    /// cannot bind the same address and port, even with `SO_REUSEADDR`.
    #[cfg(windows)]
    #[test]
    fn loopback_listener_is_exclusive() {
        use windows_sys::Win32::Networking::WinSock::{
            AF_INET, IN_ADDR, IN_ADDR_0, IPPROTO_TCP, SO_REUSEADDR, SOCK_STREAM, SOCKADDR,
            SOCKADDR_IN, SOL_SOCKET, bind, closesocket, setsockopt, socket,
        };
        let (mine, exclusive) = bind_listener("127.0.0.1:0".parse().unwrap(), true).unwrap();
        assert!(exclusive, "SO_EXCLUSIVEADDRUSE was not set");
        let port = mine.local_addr().unwrap().port();
        // SAFETY: a socket made, bound and closed here.
        let bound = unsafe {
            let s = socket(AF_INET as i32, SOCK_STREAM, IPPROTO_TCP);
            let on: i32 = 1;
            setsockopt(
                s,
                SOL_SOCKET,
                SO_REUSEADDR,
                &on as *const i32 as *const u8,
                4,
            );
            let sa = SOCKADDR_IN {
                sin_family: AF_INET,
                sin_port: port.to_be(),
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes([127, 0, 0, 1]),
                    },
                },
                sin_zero: [0; 8],
            };
            let r = bind(
                s,
                &sa as *const SOCKADDR_IN as *const SOCKADDR,
                std::mem::size_of::<SOCKADDR_IN>() as i32,
            );
            closesocket(s);
            r == 0
        };
        assert!(
            !bound,
            "a second socket with SO_REUSEADDR could bind port {port}"
        );
    }

    #[test]
    fn a_grace_waypoint_ticks_on_its_flag_and_only_inside_its_cave() {
        let hub = Hub::new();
        hub.attach_store(store("grace-flag"));
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        // As the page makes it from the grace in Groveside Cave.
        let (code, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"Cave","waypoints":[
                {"name":"Groveside Cave","x":3647.7,"y":7042.6,"h":110.2,"dungeon":"m31_03","grace":73103},
                {"name":"Kukri","x":3726.5,"y":7085.7,"h":105.2}]}"#,
        );
        assert_eq!(code, 201, "{r}");
        let w = &r["waypoints"][0];
        assert_eq!(
            (w["dungeon"].as_str(), w["grace"].as_u64()),
            (Some("m31_03"), Some(73103)),
            "{r}"
        );
        call(addr, "POST", "/api/active", r#"{"route":"cave"}"#);
        let (code, bad) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"Bad","waypoints":[{"name":"x","x":1,"y":2,"dungeon":"m60_42"}]}"#,
        );
        assert_eq!(code, 400, "{bad}");

        // The position as recorded in the cave's boss room, and the last
        // point on the land before the mouth.
        let mut p = Position::with_status(Status::Tracking, 5);
        p.block = "m31_03_00_00".into();
        p.global = Some(crate::coords::px_to_global(
            MapName::Overworld,
            [3598.745, 6970.885],
            88.08,
        ));
        p.map = Some(MapPoint {
            name: MapName::Overworld,
            x: 3653.18,
            y: 7050.65,
            live: false,
        });
        p.inside = Some(MapPoint {
            name: MapName::Overworld,
            x: 3598.745,
            y: 6970.885,
            live: true,
        });
        let h = height_of(&p);
        assert_eq!((h.inside, h.dungeon), (true, Some((31, 3))));
        assert!((h.h.unwrap() - 88.08).abs() < 0.01);
        let mut land = p.clone();
        land.block = "m60_42_37_00".into();
        land.map.as_mut().unwrap().live = true;
        land.inside = None;
        let hl = height_of(&land);
        assert_eq!((hl.inside, hl.dungeon), (false, None));
        // The guide says where the player is and what the waypoint is in.
        hub.attach_guide(&test_dir("grace-flag-guide"));
        hub.update_guide(&p);
        let t = hub.guide_frame().and_then(|f| f.target).unwrap();
        assert_eq!(t.inside.as_deref(), Some("m31_03"));
        assert_eq!(t.dungeon.as_deref(), Some("m31_03"));
        hub.update_guide(&land);
        let t = hub.guide_frame().and_then(|f| f.target).unwrap();
        assert_eq!(
            (t.inside.as_deref(), t.dungeon.as_deref()),
            (None, Some("m31_03"))
        );

        // Before the save's flags were read: nothing. Then the grace
        // unlit, seen from the cave; lit: the waypoint is reached.
        let mut watch = crate::store::GraceWatch::default();
        let at = [3598.745, 6970.885];
        let next = |hub: &Hub| hub.with_store(|s| s.route("cave").unwrap().next).unwrap();
        assert!(!observe_grace(&hub, &mut watch, at, MapName::Overworld, 6));
        hub.set_picked(vec![71000, 520330]);
        assert!(!observe_grace(&hub, &mut watch, at, MapName::Overworld, 7));
        hub.set_picked(vec![73103, 71000, 520330]);
        // Far away (another character's save loaded elsewhere): not yet.
        assert!(!observe_grace(
            &hub,
            &mut watch,
            [5000.0, 5000.0],
            MapName::Overworld,
            8
        ));
        assert_eq!(next(&hub), Some(0));
        // That look forgot the unlit sighting: seen unlit again, then lit.
        hub.set_picked(vec![71000]);
        assert!(!observe_grace(&hub, &mut watch, at, MapName::Overworld, 9));
        hub.set_picked(vec![71000, 73103]);
        assert!(observe_grace(&hub, &mut watch, at, MapName::Overworld, 10));
        assert_eq!(next(&hub), Some(1));
        assert!(!observe_grace(&hub, &mut watch, at, MapName::Overworld, 11));
        assert_eq!(next(&hub), Some(1));
    }

    #[test]
    fn a_waypoint_reached_early_hands_on_the_way_round_it_at_once() {
        // Stage 31: East reached 26 m before it; until the path thread
        // has the way to North, the guide has it already, round East
        // (the path to East and the leg after it), counted from East.
        let hub = Hub::new();
        hub.attach_store(store("guide-corner"));
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-server-tests")
            .join("guide-corner");
        hub.attach_guide(&dir);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let (code, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"Corner","waypoints":[{"name":"East","x":3771,"y":7217},{"name":"North","x":3691,"y":7157}]}"#,
        );
        assert_eq!(code, 201, "{r}");
        call(addr, "POST", "/api/active", r#"{"route":"corner"}"#);
        let player = |x: f32| {
            let mut p = Position::with_status(Status::Tracking, 5);
            p.frame = "m60_42_36_00".into();
            p.global = Some(crate::coords::px_to_global(
                MapName::Overworld,
                [x, 7217.0],
                90.0,
            ));
            p.map = Some(MapPoint {
                name: MapName::Overworld,
                x,
                y: 7217.0,
                live: true,
            });
            p
        };
        let before = hub.with_store(|s| s.next_waypoint()).flatten().unwrap();
        let to_east = crate::navigate::PathInfo {
            target: crate::navigate::Target {
                route: "corner".into(),
                waypoint: 1,
                name: String::new(),
                map: MapName::Overworld,
                x: 3771.0,
                y: 7217.0,
                h: None,
                dungeon: None,
            },
            map: MapName::Overworld,
            from: [3671.0, 7217.0],
            found: true,
            reason: None,
            points: vec![
                [3671.0, 7217.0, 0.0],
                [3720.0, 7217.0, 0.0],
                [3771.0, 7217.0, 0.0],
            ],
            parts: Vec::new(),
            via: Vec::new(),
            ends_off_m: None,
            ends_short: false,
            entrance: None,
            out: None,
            length_m: 100.0,
            straight_m: 100.0,
            millis: 0.1,
            seq: 1,
            corner: None,
            notes: Vec::new(),
            blocked: None,
            shorter_closed: None,
            world_state: false,
        };
        hub.set_path(Some(to_east));
        let leg = vec![
            [3771.0, 7217.0, 0.0],
            [3731.0, 7187.0, 0.0],
            [3691.0, 7157.0, 0.0],
        ];
        hub.state.lock().unwrap().path.onward = Some(crate::navigate::Onward {
            key: crate::navigate::Onward::key_of(&before, 0),
            legs: vec![leg.clone()],
            cut: false,
            millis: 0.1,
        });
        let p = player(3745.0);
        hub.update_guide(&p);
        let t = hub.guide_frame().and_then(|f| f.target).unwrap();
        assert_eq!(t.waypoint, 1);
        assert_eq!(t.onward_legs.len(), 1);
        assert!(t.path_corner.is_none() && t.keys_from.is_none());

        // Reached: North is next.
        let reached = hub.with_store(|s| {
            s.observe_at(
                MapName::Overworld,
                3745.0,
                7217.0,
                crate::store::Height::default(),
                9,
            )
        });
        assert_eq!(reached, Some(true));
        hub.update_guide(&p);
        let t = hub.guide_frame().and_then(|f| f.target).unwrap();
        assert_eq!(t.waypoint, 2);
        let pts = t.path.as_ref().expect("the way round East");
        let c = t.path_corner.expect("its corner");
        assert_eq!((pts[c].x, pts[c].y), (3771.0, 7217.0));
        assert_eq!((pts[c + 1].x, pts[c + 1].y), (3731.0, 7187.0));
        assert_eq!(
            (pts.last().unwrap().x, pts.last().unwrap().y),
            (3691.0, 7157.0)
        );
        let (from, at) = t.keys_from.expect("counted from East");
        assert_eq!(from, 1);
        let along: f32 = pts[..=c]
            .windows(2)
            .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
            .sum();
        assert!((at - along).abs() < 1e-3);
        // The legs after North: none known yet (the one found was to it).
        assert!(t.onward_legs.is_empty());
        // The line leads to East first, from where the player stands
        // (25 m of the 51 back from East on the path's last stretch).
        let (a, b) = (t.path_local[c - 1], t.path_local[c]);
        let k = 26.0 / 51.0;
        let here = [b[0] + (a[0] - b[0]) * k, b[1], b[2] + (a[2] - b[2]) * k];
        let way = crate::line::line(
            &t,
            here,
            &crate::guide::GuideSettings::default(),
            &crate::line::Look::CLEAR,
        )
        .unwrap();
        let east = t.path_local[c];
        assert!(way.curve.nearest(east).1 < 0.1);
        assert_eq!(way.keys.1, 1);
        assert!((way.count_from - 26.0).abs() < 0.5, "{}", way.count_from);

        // Ticked off by hand from far away (the player 120 m back): no
        // way round it, the straight line until the path thread has one.
        hub.with_store(|s| {
            s.progress(
                "corner",
                &crate::store::ProgressAction::Toggle { waypoint: 1 },
                10,
            )
        });
        hub.update_guide(&player(3651.0));
        hub.with_store(|s| {
            s.progress(
                "corner",
                &crate::store::ProgressAction::Toggle { waypoint: 1 },
                11,
            )
        });
        hub.update_guide(&player(3651.0));
        let t = hub.guide_frame().and_then(|f| f.target).unwrap();
        assert_eq!(t.waypoint, 2);
        assert!(t.path.is_none() && t.path_corner.is_none());
    }

    #[test]
    fn guide_follows_the_walking_path_to_its_waypoint() {
        let hub = Hub::new();
        hub.attach_store(store("guide-path"));
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-server-tests")
            .join("guide-path");
        hub.attach_guide(&dir);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let (code, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"Walk","waypoints":[{"name":"East","x":3771,"y":7217},{"name":"North","x":3671,"y":7117}]}"#,
        );
        assert_eq!(code, 201, "{r}");
        call(addr, "POST", "/api/active", r#"{"route":"walk"}"#);
        let mut p = Position::with_status(Status::Tracking, 5);
        p.frame = "m60_42_36_00".into();
        p.global = Some(crate::coords::px_to_global(
            MapName::Overworld,
            [3671.0, 7217.0],
            90.0,
        ));
        p.map = Some(MapPoint {
            name: MapName::Overworld,
            x: 3671.0,
            y: 7217.0,
            live: true,
        });
        let target = |hub: &Hub| hub.guide_frame().and_then(|f| f.target).unwrap();
        hub.update_guide(&p);
        let t = target(&hub);
        assert_eq!((t.route.as_str(), t.waypoint), ("walk", 1));
        assert!(t.path.is_none() && t.path_local.is_empty(), "no path yet");

        let path = |waypoint, found| crate::navigate::PathInfo {
            target: crate::navigate::Target {
                route: "walk".into(),
                waypoint,
                name: String::new(),
                map: MapName::Overworld,
                x: 3771.0,
                y: 7217.0,
                h: None,
                dungeon: None,
            },
            map: MapName::Overworld,
            from: [3671.0, 7217.0],
            found,
            reason: None,
            points: vec![
                [3671.0, 7217.0, 0.0],
                [3700.0, 7260.0, 0.0],
                [3771.0, 7217.0, 0.0],
            ],
            parts: Vec::new(),
            via: Vec::new(),
            ends_off_m: None,
            ends_short: false,
            entrance: None,
            out: None,
            length_m: 160.0,
            straight_m: 100.0,
            millis: 0.1,
            seq: 1,
            corner: None,
            notes: Vec::new(),
            blocked: None,
            shorter_closed: None,
            world_state: false,
        };
        hub.set_path(Some(path(1, true)));
        hub.update_guide(&p);
        let t = target(&hub);
        let pts = t.path.as_ref().expect("the walking path");
        assert_eq!(pts.len(), 3);
        assert_eq!(
            (pts[1].name, pts[1].x, pts[1].y),
            (MapName::Overworld, 3700.0, 7260.0)
        );
        assert_eq!(t.path_local.len(), 3, "the path in the player's frame");

        // A straight line, or a path to another waypoint: none.
        hub.set_path(Some(path(1, false)));
        hub.update_guide(&p);
        assert!(target(&hub).path.is_none());
        hub.set_path(Some(path(2, true)));
        hub.update_guide(&p);
        assert!(target(&hub).path.is_none());

        // A path through a connection (a well's lift at (3700, 7260), the
        // waypoint somewhere below): the guide leads to the lift along
        // the path's first part.
        let end = |map, x: f32, y: f32, h: f32| crate::paths::LinkEnd { map, at: [x, y, h] };
        let mut down = path(1, true);
        down.points.truncate(2);
        down.parts = vec![
            crate::navigate::PathPart {
                map: MapName::Overworld,
                points: down.points.clone(),
                length_m: 52.0,
                notes: Vec::new(),
                ends_short: false,
            },
            crate::navigate::PathPart {
                map: MapName::Underground,
                points: vec![[3700.0, 7260.0, -400.0], [3771.0, 7217.0, -400.0]],
                length_m: 83.0,
                notes: Vec::new(),
                ends_short: false,
            },
        ];
        down.via = vec![crate::navigate::PathVia {
            kind: "lift",
            dir: "down",
            needs: None,
            name: None,
            from: end(MapName::Overworld, 3700.0, 7260.0, 12.0),
            to: end(MapName::Underground, 3700.0, 7260.0, -400.0),
        }];
        hub.set_path(Some(down));
        hub.update_guide(&p);
        let t = target(&hub);
        assert!(t.via_connection && t.on_player_map);
        assert_eq!((t.map, t.px), (MapName::Overworld, [3700.0, 7260.0]));
        assert_eq!(t.waypoint, 1, "still the route's waypoint");
        assert_eq!(t.path.as_ref().map(Vec::len), Some(2));
        assert!(t.local.is_some() && t.onward.is_empty());
    }

    #[test]
    fn guide_api_settings_target_and_fast_travel() {
        let hub = Hub::new();
        let st = store("guide");
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-server-tests")
            .join("guide");
        std::fs::write(dir.join("config.toml"), "[lan]\nenabled = false\n").unwrap();
        hub.attach_store(st);
        hub.attach_guide(&dir);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();

        // Events: a guide event follows a settings change.
        let mut ev = TcpStream::connect(addr).unwrap();
        write!(
            ev,
            "GET /events HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            addr.port()
        )
        .unwrap();
        ev.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        std::thread::sleep(Duration::from_millis(100));

        let (code, g) = call(addr, "GET", "/api/guide", "");
        assert_eq!(code, 200);
        assert_eq!(g["settings"]["enabled"], true);
        assert_eq!(g["settings"]["color"], guide::DEFAULT_COLOR);
        assert_eq!(g["target"], serde_json::Value::Null);
        let mut s = g["settings"].clone();
        s["pillar"] = false.into();
        s["color"] = "#00ff88".into();
        s["fast_travel_m"] = 800.into();
        let (code, g) = call(addr, "PUT", "/api/guide", &s.to_string());
        assert_eq!(code, 200, "{g}");
        assert_eq!(g["settings"]["pillar"], false);
        assert_eq!(hub.guide_frame().unwrap().settings.color, "#00ff88");
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(
            text.starts_with("[lan]\nenabled = false\n\n[guide]\n"),
            "{text}"
        );
        assert!(text.contains("pillar = false") && text.contains("fast_travel_m = 800"));
        // The grace light's brightness: brighter by day until chosen; a
        // page from before the choice (no such field) leaves it there.
        assert_eq!(g["settings"]["brightness"], "day");
        assert!(text.contains("brightness = \"day\""), "{text}");
        s["brightness"] = "clear".into();
        let (code, g) = call(addr, "PUT", "/api/guide", &s.to_string());
        assert_eq!((code, &g["settings"]["brightness"]), (200, &"clear".into()));
        assert_eq!(
            hub.guide_frame().unwrap().settings.brightness,
            guide::GraceBrightness::Clear
        );
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(text.contains("brightness = \"clear\""), "{text}");
        let mut unknown = s.clone();
        unknown["brightness"] = "blinding".into();
        assert_eq!(call(addr, "PUT", "/api/guide", &unknown.to_string()).0, 400);
        let mut bad = s.clone();
        bad["color"] = "gold".into();
        assert_eq!(call(addr, "PUT", "/api/guide", &bad.to_string()).0, 400);
        assert_eq!(call(addr, "PUT", "/api/guide", "{}").0, 400);
        assert_eq!(
            hub.guide_settings().color,
            "#00ff88",
            "a bad change keeps the old"
        );
        let mut reader = BufReader::new(ev);
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut guide_events = 0;
        while Instant::now() < deadline && guide_events == 0 {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            guide_events += (line.trim() == "event: guide") as u32;
        }
        assert!(guide_events > 0, "no guide event");

        // A route far away; graces known, one discovered near the waypoint.
        let (code, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"Far","waypoints":[{"name":"Castle Morne","x":4072,"y":8579}]}"#,
        );
        assert_eq!(code, 201, "{r}");
        call(addr, "POST", "/api/active", r#"{"route":"far"}"#);
        let grace = |id, x, y, discovered| Grace {
            id,
            map: MapName::Overworld,
            x,
            y,
            name: Some(format!("Grace {id}")),
            text_id: 0,
            discovered,
        };
        assert!(hub.try_set_graces(vec![
            grace(1, 4000.0, 8600.0, true),
            grace(2, 4072.0, 8580.0, false),
            grace(3, 3671.0, 7217.0, true),
        ]));
        start_progress(hub.clone()).unwrap();
        let mut p = Position::with_status(Status::Tracking, 5);
        p.frame = "m60_42_36_00".into();
        p.global = Some(crate::coords::px_to_global(
            MapName::Overworld,
            [3671.0, 7217.0],
            90.0,
        ));
        p.map = Some(MapPoint {
            name: MapName::Overworld,
            x: 3671.0,
            y: 7217.0,
            live: true,
        });
        hub.publish(p);
        let deadline = Instant::now() + Duration::from_secs(3);
        let target = loop {
            if let Some(t) = hub.guide_frame().and_then(|f| f.target) {
                break t;
            }
            assert!(Instant::now() < deadline, "no guide target");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(target.on_player_map);
        assert!(target.local.is_some());
        assert!(
            (target.distance_m.unwrap() - 1420.0).abs() < 5.0,
            "{target:?}"
        );
        let ft = target.fast_travel.as_ref().unwrap();
        assert_eq!(ft.grace, 1, "the nearest discovered one");
        assert!((ft.distance_m - 74.7).abs() < 0.5, "{ft:?}");
        let (_, g) = call(addr, "GET", "/api/guide", "");
        assert_eq!(g["target"]["fast_travel"]["name"], "Grace 1");
        assert_eq!(g["graces"]["known"], 3);
        assert_eq!(g["graces"]["discovered"], 2);
    }

    #[test]
    fn graces_are_named_from_the_place_names_in_either_order() {
        let grace = |id: u32, text_id: i32| Grace {
            id,
            map: MapName::Overworld,
            x: 0.0,
            y: 0.0,
            name: None,
            text_id,
            discovered: true,
        };
        let names = || HashMap::from([(10, "Stormhill Shack".to_string())]);
        // Graces first, then the names.
        let hub = Hub::new();
        assert!(hub.try_set_graces(vec![grace(1, 10), grace(2, 99)]));
        assert_eq!(hub.set_place_names(names()), 1);
        let g = hub.guide.lock().unwrap().graces.clone();
        assert_eq!(g[0].name.as_deref(), Some("Stormhill Shack"));
        assert_eq!(g[1].name, None, "no text for it: the page shows its number");
        // Names first, then the graces (read again later).
        let hub = Hub::new();
        assert_eq!(hub.set_place_names(names()), 0);
        assert!(hub.try_set_graces(vec![grace(1, 10)]));
        let g = hub.guide.lock().unwrap().graces.clone();
        assert_eq!(g[0].name.as_deref(), Some("Stormhill Shack"));
    }
}
