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
//!   `GET /api/items/gates`: which of the item list's gates (`gates` of
//!   `items.json`) are closed now, by id, once the game was read;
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
//!   status when it changes, `gates` with the closed gates, `picked` with the picked-up flags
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
//! - `GET /api/session`: who is asking (this PC, a paired device or not)
//!   and, with access, the mod's version.
//! - `GET /api/coop`: the co-op partners with this mod; `PUT` `{share}`;
//!   `GET /api/coop/more?key=1`: one's route, way and trail;
//!   `POST /api/coop/together` `{key, on}` or `{key, undo}`: one route
//!   followed together.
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

mod walls;

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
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
use crate::navigate::{
    Follower, Graphs, Here, LiftRide, PathInfo, PathView, PathsStatus, Step, Target, WalkWatch,
};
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
/// Long enough for a busy computer: a stream that said it is gone at once.
const CUT_OFF_GRACE: Duration = Duration::from_secs(2);
/// How often the cut-off looks whether the streams are gone.
const CUT_OFF_POLL: Duration = Duration::from_millis(20);
/// Connections served at once, open event streams among them; each has a
/// thread in the game's process. A browser opens at most six to one address,
/// so a phone, a second page and the Steam overlay together need 18.
pub const MAX_CONNECTIONS: usize = 64;
/// Connections above that which are told so at the same time (a moment
/// each); any more only get the answer, without waiting for them to take it.
const MAX_REFUSALS: usize = 8;
/// The most a request may take to arrive, and how long nothing of it may
/// come.
const REQUEST_TIME: Duration = Duration::from_secs(60);
const REQUEST_PAUSE: Duration = Duration::from_secs(5);
/// How long a client may take for each [`WRITE_PART`] bytes of an answer.
const WRITE_TIME: Duration = Duration::from_secs(10);
const WRITE_PART: usize = 64 * 1024;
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

/// `/api/coop`: the partners in the session who have the mod.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CoopView {
    pub ready: bool,
    /// The player shares their own data with them.
    pub share: bool,
    pub partners: Vec<crate::coop::Partner>,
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
    /// The enemy-drop stop (route, waypoint) whose area the player is in.
    /// ..., and how far over the player the enemy is (metres), when it is
    /// not about level with them.
    looking: Option<(String, u32, Option<i32>)>,
    path: PathView,
    lift: Option<(Arc<LiftRide>, Arc<WalkWatch>)>,
    walk: Option<Arc<WalkWatch>>,
    onward: Option<Arc<WalkWatch>>,
    drawing: Option<Arc<crate::pull::Drawing>>,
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
    /// Counts the loads of a character ([`Hub::begin_load`]), whose it is,
    /// and which one the position and the picked flags are from.
    load: u64,
    loaded: Option<String>,
    position_load: u64,
    picked_load: Option<PickedLoad>,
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
    /// The co-op partners (`/api/coop`), and whether the link works here.
    coop: CoopView,
    coop_rev: u64,
    /// Bumped (at most once a second) when the logbook's overview changed.
    logbook_rev: u64,
}

/// What the picked flags cover, and the load they were read in.
#[derive(Clone, Copy, Debug)]
struct PickedLoad {
    load: u64,
    /// The gathered pickups that do not grow back too.
    gathered: bool,
    /// The places' flags (graces lit, bosses beaten) too.
    places: bool,
}

/// The save as the progress thread sees it with a position: one character
/// in one load, never the flags of one and the position of another.
#[derive(Clone, Debug, Default)]
struct SaveLook {
    who: crate::store::Who,
    /// The position is from the character loaded now.
    current: bool,
    /// The picked flags, once read in this load.
    flags: Option<Arc<Vec<u32>>>,
    gathered: bool,
    places: bool,
}

impl HubState {
    fn save_look(&self) -> SaveLook {
        use crate::store::Who;
        let read = self.picked_load.filter(|p| p.load == self.load);
        SaveLook {
            who: match &self.loaded {
                Some(c) => Who::Character(c.clone()),
                None => Who::Load(self.load),
            },
            current: self.position_load == self.load,
            flags: self.picked.clone().filter(|_| read.is_some()),
            gathered: read.is_some_and(|p| p.gathered),
            places: read.is_some_and(|p| p.places),
        }
    }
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
    walk: Option<Arc<WalkWatch>>,
    onward: Option<Arc<WalkWatch>>,
    rounding_onward: bool,
    /// The route being followed (also when all of it is reached).
    active_route: Option<Arc<str>>,
    graces: Arc<Vec<Grace>>,
    travel_search: TravelSearch,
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

/// A place on a map, and a walk left with its risk (metres).
type On = (MapName, [f32; 2]);
type Left = (f32, f32);

/// One active waypoint. Walking a few metres or searching the player's
/// route again doesn't change the walks from the lit graces.
#[derive(Clone, Default)]
struct TravelSearch {
    stop: crate::order::Stop,
    generation: Option<u64>,
    graces: Arc<Vec<Grace>>,
    /// Where the player was, the walk from there and its risk.
    last: Option<(On, Left)>,
    planned: Option<Planned>,
}

/// What the search over all maps answered for the waypoint
/// ([`crate::order::from_graces`]).
#[derive(Clone)]
struct Planned {
    planner: Arc<crate::plan::Planner>,
    now: Arc<crate::ways::WorldState>,
    /// Where the player's own way was measured from.
    here: Option<Here>,
    found: Option<crate::order::FromGraces>,
}

/// How far the player walks before their own way is measured again, where
/// the walking path does not tell it (metres).
const MEASURE_AGAIN_M: f32 = 40.0;

impl TravelSearch {
    /// Called only by the progress thread, with no guide or state lock held.
    /// `here`: the player on any map; `from`: on the waypoint's map;
    /// `remaining`: the walk from there and its risk; `no_way`: the path
    /// search knows no way on foot.
    #[allow(clippy::too_many_arguments)]
    fn distances(
        &mut self,
        hub: &Hub,
        w: &crate::store::Waypoint,
        graces: &Arc<Vec<Grace>>,
        far_m: f32,
        here: Option<Here>,
        from: Option<[f32; 2]>,
        remaining: Option<Left>,
        no_way: bool,
    ) -> guide::TravelDistances {
        let stop = crate::order::Stop {
            map: w.map,
            x: w.x,
            y: w.y,
            h: w.h,
            dungeon: w.dungeon.clone(),
        };
        if self.stop != stop {
            *self = Self {
                stop,
                ..Default::default()
            };
        }
        // Hold the last comparison during a re-search at the same place.
        // A warp or a player well away from the old walk starts afresh.
        let on = here.map(|h| (h.map, [h.at[0], h.at[1]]));
        self.last = on.zip(remaining).or_else(|| {
            self.last.filter(|((map, at), _)| {
                !no_way
                    && on.is_some_and(|(m, p)| {
                        m == *map && (p[0] - at[0]).hypot(p[1] - at[1]) <= guide::WALK_OFF_M
                    })
            })
        });
        let known = guide::TravelDistances {
            player: self.last.map(|(_, (m, _))| m),
            risk_m: self.last.map_or(0., |(_, (_, risk))| risk),
            no_way,
            ..Default::default()
        };
        let walk = known
            .player
            .or_else(|| from.map(|p| (p[0] - w.x).hypot(p[1] - w.y)));
        // No travel can save anything on so short a walk.
        let short = |m: f32| m + guide::TRAVEL_HOLD_M <= far_m.max(crate::order::WARP_M);
        let there = crate::order::in_there(here, &self.stop);
        if there || graces.is_empty() || !no_way && walk.is_some_and(short) {
            return known;
        }
        let (graph, generation) = hub.graph(w.map);
        let same = self.generation == Some(generation) && Arc::ptr_eq(&self.graces, graces);
        self.plan(hub, graces, here, same, known.player.is_none());
        (self.generation, self.graces) = (Some(generation), graces.clone());
        match self.planned.as_ref().and_then(|p| p.found) {
            Some(f) => guide::TravelDistances {
                best: Some(f.best),
                best_shut: f.shut,
                here_cost: Some(f.here.unwrap_or(f32::INFINITY)),
                ..known
            },
            None => guide::TravelDistances {
                no_grace: graph.is_some(),
                ..known
            },
        }
    }
}

impl TravelSearch {
    /// Searches over all maps again when the world as the player can make
    /// it, the lit graces or the stop changed (`same`: neither the graphs
    /// nor the graces did), or, with `measure`, the player went on.
    fn plan(
        &mut self,
        hub: &Hub,
        graces: &Arc<Vec<Grace>>,
        here: Option<Here>,
        same: bool,
        measure: bool,
    ) {
        let near = |a: Option<Here>, b: Option<Here>| match (a, b) {
            (Some(a), Some(b)) => {
                a.map == b.map && crate::paths::dist3(&a.at, &b.at) <= MEASURE_AGAIN_M
            }
            (None, None) => true,
            _ => false,
        };
        let stands = |p: &Planned| !measure || near(p.here, here);
        if same && self.planned.as_ref().is_some_and(stands) {
            return;
        }
        let live = hub.world_state();
        let Some(planner) = hub.planner(&[self.stop.map]).filter(|_| live.known) else {
            self.planned = None;
            return;
        };
        let now = planner.now(&live);
        if let Some(p) = &self.planned
            && Arc::ptr_eq(&p.planner, &planner)
            && Arc::ptr_eq(&self.graces, graces)
            && *p.now == now
            && stands(p)
        {
            return;
        }
        let found = crate::order::from_graces(&planner, &now, &self.stop, graces, here);
        self.planned = Some(Planned {
            planner,
            now: Arc::new(now),
            here,
            found,
        });
    }
}

/// The current path's first part can be a short walk to a connection.
/// Subtract only the part walked so far from the length of the whole trip.
/// The risk stays that of the whole path: where on it it lies is not kept.
fn remaining_walk(path: &PathInfo, n: &NextWaypoint, here: Here) -> Option<Left> {
    if !path.found
        || path.ends_short
        || path.ends_off_m.is_some()
        || path.no_way_in
        || path.blocked.is_some()
        || path.entrance.is_some()
        || path.map != here.map
        || path.target.route != n.route
        || path.target.waypoint != n.waypoint.id
        || path.target.map != n.waypoint.map
        || path.target.x != n.waypoint.x
        || path.target.y != n.waypoint.y
        || path.target.h != n.waypoint.h
    {
        return None;
    }
    let (i, q, off) = crate::navigate::cursor(&path.points, here.at, here.have_height)?;
    (off <= guide::WALK_OFF_M).then(|| {
        let walked =
            crate::paths::length(&path.points[..=i]) + crate::paths::length(&[path.points[i], q]);
        ((path.length_m - walked).max(0.), path.risk_m)
    })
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

/// One immutable watch list per installed graph generation. A delayed
/// sample of the old list cannot certify the new one.
#[derive(Clone, Debug, Default)]
pub struct GateWatch {
    pub generation: u64,
    pub flags: Vec<u32>,
    pub items: Vec<u32>,
}

#[derive(Default)]
struct Observations {
    watch: Arc<GateWatch>,
    last: Option<crate::ways::WorldState>,
    pending: Option<crate::ways::WorldState>,
    // The guide may still be showing the previous path. Revoke it too.
    walks: Vec<std::sync::Weak<WalkWatch>>,
}

impl Observations {
    fn recheck(&mut self, state: &crate::ways::WorldState) {
        if let Some(old) = &self.last {
            self.walks.retain(|weak| {
                let Some(walk) = weak.upgrade() else {
                    return false;
                };
                walk.observe(old, state);
                walk.valid()
            });
        }
    }
}

/// An item list and the same by place (`None`: not readable).
type ItemStopsOf = (Arc<Vec<u8>>, Option<Arc<crate::itemstops::ItemStops>>);
/// The list of places and the same by name.
type PlaceStopsOf = (Arc<Vec<u8>>, Arc<crate::itemstops::PlaceStops>);

/// The route followed and the item flags of its stops from before stops
/// carried them, by the waypoint's id.
type OldStops = (String, std::collections::BTreeMap<u32, Vec<u32>>);

/// The items' gates (made when a list is handed over, never on the game's
/// thread) and what the game had when it was read last; `None`: not read in
/// this load, nothing is claimed.
#[derive(Default)]
struct GateFeed {
    gates: Arc<crate::itemgates::ItemGates>,
    ties: Option<Arc<crate::itemgates::QuestTies>>,
    now: Option<Arc<crate::itemgates::Observed>>,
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
    /// Connections being served, and being turned away ([`Slot`]).
    served: Arc<AtomicUsize>,
    refusing: Arc<AtomicUsize>,
    /// When the log last said that there are too many (Unix ms).
    busy_logged: AtomicU64,
    guide: Mutex<GuideState>,
    next_conn: AtomicU64,
    log: OnceLock<fn(&str)>,
    /// "Report a problem": where its parts are, and the last one shown.
    report: OnceLock<crate::report::Source>,
    reported: Mutex<Option<String>>,
    /// The path graphs, read when first needed (their own lock: reading
    /// one takes a moment).
    graphs: Mutex<Graphs>,
    walls: Mutex<walls::Monitor>,
    fixed_wall: OnceLock<Arc<walls::Fixed>>,
    /// The worlds orders are planned in, made of `graphs` (stage 71).
    planner: Mutex<Option<Arc<crate::plan::Planner>>>,
    /// The item list by place, and the file it was made of.
    item_stops: Mutex<Option<ItemStopsOf>>,
    place_stops: Mutex<Option<PlaceStopsOf>>,
    /// What blocks the items: the gates, what the game has now.
    item_gates: Mutex<GateFeed>,
    coop_link: Mutex<crate::coop::Link>,
    /// The player's world state the DLL read last (stage 57), for the path
    /// thread to take (never the game's thread: the graphs are cut anew).
    observations: Mutex<Observations>,
    /// Odd as soon as the game changes. Only publish an even generation
    /// once the path worker has finished filtering all maps together.
    world_epoch: AtomicU64,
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
    /// The gates' flags the walk record knows, of which character.
    gates_seen: Mutex<Option<(crate::explored::Character, std::collections::HashSet<u32>)>>,
    /// The way it noted last, and when.
    way_noted: Mutex<Option<(u64, Target)>>,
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
    /// How the overview changed since the pages were told.
    pending: logbook::Change,
    told_at: Option<Instant>,
    /// The cells with walkable ground of each map (from the path graphs,
    /// of this generation), for the explored share.
    land: Option<(u64, Land)>,
    /// The graphs' generation whose land is being read.
    land_reading: Option<u64>,
}

/// Each map's cells with walkable ground.
type Land = Arc<std::collections::BTreeMap<MapName, logbook::LandCells>>;

/// A gate this near the player (m) was opened by them.
const GATE_NEAR_M: f32 = 25.0;
/// The points of the walk record are up to 8 m apart: one this near is meant.
const WALK_NEAR_M: f32 = 5.0;
/// The newest suggested ways the page draws.
const SHOWN_WAYS: usize = 500;
/// More gate flags than this changed at once are a load.
const MANY_GATES: usize = 12;
/// A new way to the same goal is noted this long after the last at soonest.
const WAY_AGAIN_MS: u64 = 3_000;

/// How often the logbook tells the pages its overview changed, at most.
const LOGBOOK_TELL_EVERY: Duration = Duration::from_secs(1);
/// ... and for a change of only play time, metres or the trail.
const LOGBOOK_TELL_SLOW: Duration = Duration::from_secs(10);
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
    /// The character's file is there but could not be read: never saved
    /// over, read again every 10 s and then merged with what came since.
    held: bool,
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
    coop_rev: Option<u64>,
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
    coop: u64,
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

    /// Where "Report a problem" finds the log and saves its file.
    pub fn set_problem_report(&self, source: crate::report::Source) {
        let _ = self.report.set(source);
    }

    /// The report's text as of now, and the place in short.
    fn make_report(&self) -> Option<(String, String)> {
        let src = self.report.get()?;
        let json = |v: serde_json::Result<String>| v.unwrap_or_default();
        let position = self.latest();
        let path = self.path_view();
        let place = report_place(
            &serde_json::to_value(&position).unwrap_or_default(),
            path.path.as_ref().map(|p| p.target.name.as_str()),
        );
        let state = format!(
            "Position: {}\nPath: {}\nGuide: {}",
            json(serde_json::to_string(&position)),
            json(serde_json::to_string(&path)),
            json(serde_json::to_string(&self.guide_view())),
        );
        let text = format!(
            "Wayfarer’s Codex {} ({}), time {}\nPlace: {place}\n\n{}\n\nThe log of this session:\n{}\n",
            src.version,
            match self.platform() {
                Platform::Windows => "Windows",
                _ => "Linux (Proton)",
            },
            now_ms(),
            crate::report::clean(&state, &src.mod_dir),
            crate::report::session_log(src),
        );
        if let Ok(mut r) = self.reported.lock() {
            *r = Some(text.clone());
        }
        Some((text, place))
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
            s.position_load = s.load;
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
        // Read here, by the thread that built the list: the game's thread
        // only asks for the finished watch list.
        if let Some(bytes) = &file {
            let gates = Arc::new(crate::itemgates::ItemGates::read(bytes));
            if let Ok(mut feed) = self.item_gates.lock() {
                feed.gates = gates;
                feed.now = None;
            }
        }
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
        self.move_item_stops();
    }

    /// Puts the routes' stops on items an older list had at a wrong spot
    /// where those items are. Without the list or the routes: later.
    fn move_item_stops(&self) {
        let Some(items) = self.item_stops().filter(|s| s.any_moved()) else {
            return;
        };
        match self.with_store(|s| s.move_waypoints(|w| items.moved(w))) {
            Some(Ok(n)) if n > 0 => {
                self.log(&format!(
                    "route: {n} stops moved to their items' right place"
                ));
                self.data_changed();
            }
            Some(Err(e)) => self.log(&format!("route: stops not moved to their items: {e}")),
            _ => {}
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
        let ties = quests
            .list
            .as_ref()
            .map(|b| Arc::new(crate::itemgates::QuestTies::read(b)));
        if let Ok(mut feed) = self.item_gates.lock() {
            feed.ties = ties;
        }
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
    pub fn set_picked(&self, flags: Vec<u32>) {
        let gathered = self.items().gathered;
        self.set_picked_of(flags, gathered, true);
    }

    /// [`Hub::set_picked`] with what this read covers: the gathered
    /// pickups that do not grow back, and the places' flags.
    pub fn set_picked_of(&self, mut flags: Vec<u32>, gathered: bool, places: bool) {
        flags.sort_unstable();
        flags.dedup();
        if let Ok(mut s) = self.state.lock() {
            let load = s.load;
            let first = s.picked_load.is_none_or(|p| p.load != load);
            s.picked_load = Some(PickedLoad {
                load,
                gathered,
                places,
            });
            let same = s.picked.as_deref() == Some(&flags);
            // The same flags in a new load are news too: the items' gates
            // are known from now on.
            if same && !first {
                return;
            }
            if !same {
                s.picked = Some(Arc::new(flags));
            }
            s.items_rev += 1;
            self.changed.notify_all();
        }
    }

    /// A character is loaded (`None`: not known which, or the last one is
    /// gone). Positions and picked flags given before this belong to
    /// another load: the route's progress waits for new ones. The pages
    /// keep showing the last flags meanwhile.
    pub fn begin_load(&self, who: Option<&Character>) {
        let known = self
            .item_gates
            .lock()
            .is_ok_and(|mut f| f.now.take().is_some());
        if known {
            self.item_gates_changed();
        }
        if let Ok(mut s) = self.state.lock() {
            s.load += 1;
            s.loaded = who.map(|c| c.key.clone());
        }
    }

    /// What the items' gates need read from the game (flags, key items),
    /// for the game's thread: `None` with no gates, or while a list is
    /// being handed over.
    pub fn item_gate_watch(&self) -> Option<Arc<crate::itemgates::Watch>> {
        let watch = self.item_gates.try_lock().ok()?.gates.watch();
        (!watch.flags.is_empty() || !watch.items.is_empty()).then_some(watch)
    }

    /// What the game has of `watch` now; `None`: not known any more. What
    /// was read for another list is left out.
    pub fn observe_item_gates(
        &self,
        watch: &Arc<crate::itemgates::Watch>,
        now: Option<crate::itemgates::Observed>,
    ) {
        {
            let Ok(mut feed) = self.item_gates.lock() else {
                return;
            };
            if !Arc::ptr_eq(&feed.gates.watch(), watch) || feed.now.as_deref() == now.as_ref() {
                return;
            }
            feed.now = now.map(Arc::new);
        }
        self.item_gates_changed();
    }

    fn item_gates_changed(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.items_rev += 1;
            self.changed.notify_all();
        }
    }

    /// The gates' state for the page (`/api/items/gates`).
    pub fn item_gate_state(&self) -> crate::itemgates::State {
        self.item_gate_view().0
    }

    /// [`Hub::item_gate_state`] and the picked-up flags it goes with. Not
    /// known until both were read in the same load: one character's gates
    /// say nothing about what another one picked up.
    fn item_gate_view(&self) -> (crate::itemgates::State, Option<Arc<Vec<u32>>>) {
        let read = self.item_gates.lock().ok().and_then(|f| {
            // Both under the gates' lock, which a new load takes first.
            let s = self.state.lock().ok()?;
            let ours = s.picked_load.is_some_and(|p| p.load == s.load);
            let now = f.now.clone().filter(|_| ours);
            Some((f.gates.clone(), now, s.picked.clone()))
        });
        let Some((gates, now, picked)) = read else {
            return Default::default();
        };
        let mut state = gates.state(now.as_deref());
        if state.known
            && let Some((route, stops)) = self.old_item_stops()
        {
            state.route = Some(route);
            state.stops = stops;
        }
        (state, picked)
    }

    /// The route followed and the items of its stops that do not name them
    /// (older ones), by the waypoint's id. `None` when it has no such stop.
    fn old_item_stops(&self) -> Option<OldStops> {
        let route = self.with_store(|s| s.route(s.active()?))??;
        let mut old = route
            .waypoints
            .iter()
            .filter(|w| crate::itemstops::may_be_item(w))
            .peekable();
        old.peek()?;
        let items = self.item_stops()?;
        let stops: std::collections::BTreeMap<u32, Vec<u32>> = old
            .map(|w| (w.id, items.of(w)))
            .filter(|(_, flags)| !flags.is_empty())
            .collect();
        (!stops.is_empty()).then_some((route.id, stops))
    }

    /// What the waypoint `w` says of its items' gates, and whether what
    /// the page wrote of a quest (`needs`) still holds: a step reached in
    /// the game clears it with no page open. Without the lists or this
    /// load's flags the page's word stands and no gate is named.
    fn stop_gate(&self, w: &crate::store::Waypoint) -> (Option<crate::itemgates::Mark>, bool) {
        let (mark, _, waits) = self.gate_of(w.death, &|stops| match stops {
            Some(stops) => stops.of(w),
            None => w.items.clone(),
        });
        (mark, waits)
    }

    /// The enemy that carries the stop `w`'s items, when one does
    /// ([`crate::dropstops`]).
    fn stop_drop(&self, w: &crate::store::Waypoint) -> Option<crate::dropstops::Drop> {
        let h = w.h.filter(|_| w.dungeon.is_none())?;
        let (mark, npc, _) = self.gate_of(w.death, &|stops| match stops {
            Some(stops) => stops.of(w),
            None => w.items.clone(),
        });
        crate::dropstops::Drop::of(&mark?, w.map, [w.x, w.y, h], npc)
    }

    /// The same for a spot the page sent to be ordered.
    fn spot_drop(&self, s: &crate::order::Stop) -> Option<crate::dropstops::Drop> {
        let at = [s.x, s.y, s.h.filter(|_| s.dungeon.is_none())?];
        let (mark, npc, _) = self.gate_of(false, &|stops| {
            stops.map_or_else(Vec::new, |stops| stops.flags_at(s.map, at))
        });
        crate::dropstops::Drop::of(&mark?, s.map, at, npc)
    }

    /// `points` with each enemy's drop on the ground near it that the
    /// start, another point or a lit grace reaches: its own spot is often
    /// a perch.
    fn settle_drops(
        &self,
        graph: &mut dyn FnMut(MapName) -> Option<Arc<crate::paths::Graph>>,
        from: Option<&crate::navigate::Here>,
        points: &[crate::order::Stop],
    ) -> Vec<crate::order::Stop> {
        let mut out = points.to_vec();
        let drops: Vec<_> = points.iter().map(|s| self.spot_drop(s)).collect();
        if drops.iter().all(Option::is_none) {
            return out;
        }
        let lit: Vec<(MapName, crate::paths::Point)> = self
            .guide
            .lock()
            .map(|g| {
                let lit = g.graces.iter().filter(|g| g.discovered);
                lit.filter_map(|g| Some((g.map, [g.x, g.y, g.h?])))
                    .collect()
            })
            .unwrap_or_default();
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            if !drops.iter().flatten().any(|d| d.map == map) {
                continue;
            }
            let Some(g) = graph(map) else { continue };
            let from: Vec<crate::paths::Point> = from
                .filter(|h| h.map == map && h.have_height)
                .map(|h| h.at)
                .into_iter()
                .chain(
                    points
                        .iter()
                        .filter(|s| s.map == map && s.dungeon.is_none())
                        .filter_map(|s| Some([s.x, s.y, s.h?])),
                )
                .collect();
            let lit = lit.iter().filter(|(m, _)| *m == map);
            let lit: Vec<_> = lit.map(|(_, p)| *p).collect();
            let ground = crate::dropstops::settle(&g, map, &from, &lit, &drops);
            for (s, p) in out.iter_mut().zip(ground) {
                if let Some(p) = p {
                    (s.x, s.y, s.h) = (p[0], p[1], Some(p[2]));
                }
            }
        }
        out
    }

    /// The gate of the items `flags` finds in the item list, the enemy
    /// that carries one of them, and whether they still wait on a quest.
    fn gate_of(
        &self,
        death: bool,
        flags: &dyn Fn(Option<&crate::itemstops::ItemStops>) -> Vec<u32>,
    ) -> (Option<crate::itemgates::Mark>, Option<i32>, bool) {
        let picked = self.state.lock().ok().and_then(|s| {
            let load = s.load;
            s.picked_load.as_ref().filter(|p| p.load == load)?;
            s.picked.clone()
        });
        let Some(picked) = picked.filter(|_| !death) else {
            return (None, None, true);
        };
        let stops = self.item_stops();
        let flags = flags(stops.as_deref());
        let on = |f: u32| picked.binary_search(&f).is_ok();
        let npc = stops.and_then(|s| {
            let left: Vec<u32> = flags.iter().copied().filter(|&f| !on(f)).collect();
            s.npc(&left)
        });
        let Ok(feed) = self.item_gates.lock() else {
            return (None, npc, true);
        };
        let waits = feed.ties.as_ref().is_none_or(|t| t.waits(&flags, &on));
        (
            feed.gates.mark(&flags, &on, feed.now.as_deref()),
            npc,
            waits,
        )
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
        self.move_item_stops();
        self.data_changed();
    }

    /// Tries the store's held files again (the progress thread; the
    /// store itself keeps it to every 10 s) and tells the pages when one
    /// came back.
    fn retry_held_store(&self) {
        if self.with_store(|s| s.retry_held()) == Some(true) {
            self.data_changed();
        }
    }

    /// After a crash caught on a thread of the hub: the locks it held are
    /// usable again (what they guard may be half changed, which is better
    /// than every later use failing for the rest of the session).
    fn clear_poison(&self) {
        self.state.clear_poison();
        self.store.clear_poison();
        self.lan.clear_poison();
        self.listening.clear_poison();
        self.platform.clear_poison();
        self.conns.clear_poison();
        self.guide.clear_poison();
        self.reported.clear_poison();
        self.graphs.clear_poison();
        self.walls.clear_poison();
        self.planner.clear_poison();
        self.item_stops.clear_poison();
        self.place_stops.clear_poison();
        self.item_gates.clear_poison();
        self.observations.clear_poison();
        self.conversions.clear_poison();
        self.character.clear_poison();
        self.explored.clear_poison();
        self.logbook.clear_poison();
        self.live.clear_poison();
        self.death.clear_poison();
        self.item_lookup.clear_poison();
        self.travel.clear_poison();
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
        self.load_coop(dir);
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
            target: self.visible_target(&g),
            active_route: g.active_route.clone(),
        })
    }

    fn visible_target(&self, g: &GuideState) -> Option<Arc<GuideTarget>> {
        if g.walk
            .as_ref()
            .map_or_else(|| self.waiting_for_world(), |w| !w.valid())
        {
            return None;
        }
        let mut t = g.target.clone()?;
        if g.onward.as_ref().is_some_and(|w| !w.valid()) {
            // During a handoff the first onward leg is already part of
            // the main line. Merely removing the tail would still show it.
            if g.rounding_onward {
                return None;
            }
            let t = Arc::make_mut(&mut t);
            t.onward.clear();
            t.onward_legs.clear();
            t.onward_rest.clear();
        }
        Some(t)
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
        let dir = {
            let g = self.guide.lock().map_err(|_| "settings unavailable")?;
            g.dir.clone()
        };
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
        let epoch = self.world_epoch.load(Ordering::Acquire);
        if !epoch.is_multiple_of(2) {
            return;
        }
        let (next, active) = self
            .with_store(|s| (s.next_waypoint(), s.guide_route().map(Arc::<str>::from)))
            .unwrap_or_default();
        let (gate, waits) = next
            .as_ref()
            .map_or((None, true), |n| self.stop_gate(&n.waypoint));
        let Ok(s) = self.state.lock() else { return };
        let (rev, mut walk_watch, onward_watch) = (s.path_rev, s.walk.clone(), s.onward.clone());
        let rounding_onward = next
            .as_ref()
            .zip(s.path.path.as_ref())
            .is_some_and(|(n, p)| p.target.route == n.route && p.target.waypoint != n.waypoint.id);
        let hand_lift = s
            .lift
            .as_ref()
            .filter(|(_, check)| check.valid())
            .and_then(|(ride, _)| ride.hand_note())
            .map(str::to_owned);
        let ride = s
            .lift
            .as_ref()
            .filter(|(ride, check)| {
                check.valid()
                    && Here::of(position).is_some_and(|h| ride.aboard(h))
                    && next.as_ref().is_some_and(|n| {
                        ride.exit.target.route == n.route
                            && ride.exit.target.waypoint == n.waypoint.id
                    })
            })
            .map(|(ride, check)| {
                walk_watch = Some(check.clone());
                ride.clone()
            });
        let player_walk = next
            .as_ref()
            .and_then(|n| remaining_walk(s.path.path.as_ref()?, n, Here::of(position)?));
        drop(s);
        // The offer belongs to the waypoint, independently of the
        // current walk. Planned graces can still be undiscovered.
        let (graces, settings, mut search) = {
            let Ok(g) = self.guide.lock() else { return };
            (
                g.graces.clone(),
                g.settings.clone(),
                g.travel_search.clone(),
            )
        };
        // In the area of an enemy's drop: what to look for, and no travel.
        let look = next.as_ref().zip(gate.as_ref()).and_then(|(n, g)| {
            let s = self.state.lock().ok()?;
            let (route, waypoint, up) = s.looking.as_ref()?;
            (*route == n.route
                && *waypoint == n.waypoint.id
                && g.kind == crate::itemgates::Kind::Drop)
                .then(|| crate::dropstops::Drop::says(&g.says, *up))
        });
        // What is known of the way on foot, for the route's own travel
        // (stage 72, finding 27): it waits while the walk from the player
        // is longer than the one from its grace.
        let walk = next.as_ref().map_or_else(guide::TravelWalk::default, |n| {
            self.travel_walk(n, position)
        });
        let fast_travel = next.as_ref().filter(|_| look.is_none()).and_then(|n| {
            // To where the path goes: an enemy's drop is walked to on the
            // ground near it.
            let mut to = n.waypoint.clone();
            if let Ok(s) = self.state.lock()
                && let Some(p) = s.path.path.as_ref().map(|p| &p.target)
                && p.route == n.route
                && p.waypoint == to.id
                && p.map == to.map
            {
                (to.x, to.y, to.h) = (p.x, p.y, p.h);
            }
            let here = Here::of(position);
            guide::travel_for(n, position, &graces, &settings, walk, |from| {
                guide::TravelDistances {
                    shut_in: walk.shut_in,
                    ..search.distances(
                        self,
                        &to,
                        &graces,
                        settings.fast_travel_m,
                        here,
                        from,
                        player_walk,
                        walk.walk_m == Some(f32::INFINITY),
                    )
                }
            })
        });
        let lit = fast_travel.as_ref().is_some_and(|f| {
            f.foot_m.is_none()
                || graces
                    .iter()
                    .any(|site| site.id == f.grace && site.discovered)
        });
        let can = lit && self.travel_view().can;
        // A travel that saves little leaves the walk from here as it is.
        let travels = can && fast_travel.as_ref().is_some_and(|f| f.pauses);
        // A waypoint behind a connection (a well's lift, a sending gate):
        // the guide leads to the connection, along the path's first part.
        // A waypoint inside a small dungeon no way reaches from here
        // (stage 50): the guide leads to the dungeon's entrance, where the
        // path ends.
        // A way closed in the player's world (stage 57): the guide leads
        // to the closed door or gate, where the path ends.
        // Travel to a grace skips the walk from here:
        // while it waits, a connection or a closed way on that walk does
        // not stand in for the waypoint.
        let mut closed = None;
        let next = next.map(|n| {
            if ride.is_some() || travels {
                return (n, false, None);
            }
            match self.connection_ahead(&n) {
                Some(to) => (to, true, None),
                None => match self.entrance_ahead(&n) {
                    Some((to, dungeon)) => (to, false, Some(dungeon)),
                    None => match self.closed_ahead(&n, position) {
                        Some((to, says)) => {
                            closed = says;
                            (to, false, None)
                        }
                        None => (n, false, None),
                    },
                },
            }
        });
        let (path, heights, corner, ends_short, no_way_in, run) = next
            .as_ref()
            .and_then(|(n, behind, entrance)| {
                self.walking_path(n, !*behind && entrance.is_none(), position, ride.as_deref())
            })
            .map_or(
                (None, Vec::new(), None, false, false, guide::Run::default()),
                |w| {
                    (
                        Some(w.points),
                        w.heights,
                        w.corner,
                        w.ends_short,
                        w.no_way_in,
                        w.run,
                    )
                },
            );
        // The legs after the waypoint along their walking paths, when the
        // path thread has them (not behind a connection: the guide leads
        // to the connection, and nothing goes on from there). Those found
        // for the waypoint just reached go on from the next one.
        let onward = next.as_ref().and_then(|(n, behind, entrance)| {
            let s = self.state.lock().ok()?;
            let o = s.path.onward.as_ref()?;
            (!*behind && entrance.is_none())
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
        g.travel_search = search;
        // While a new waypoint is being searched, retain the previous
        // checked line on this route. Prefer a rounded onward leg whenever
        // it is already available. A definitive failure ends the handoff.
        if path.is_none()
            && look.is_none()
            && !no_path
            && !travels
            && let Some((n, _, _)) = &next
            && let Some(t) = g.target.as_ref()
            && !t.travel_waits()
            && t.route == n.route
            && t.path.is_some()
            && t.frame == position.frame
            && position.status == Status::Tracking
            && position.walking().is_some_and(|m| {
                m.live
                    && m.name == t.map
                    && (m.x - t.px[0]).hypot(m.y - t.px[1]) <= crate::navigate::PASSED_ON_M
            })
            && n.waypoint.travel.is_none()
        {
            return;
        }
        let target = next.map(|(n, behind, entrance)| {
            let mut t = guide::target_with_travel(
                &n,
                position,
                Some(&g.mapper),
                fast_travel,
                path,
                &heights,
            );
            t.travel_blocked = t.fast_travel.is_some() && !can;
            t.path_ends_short = ends_short;
            t.no_way_in = no_way_in;
            t.lift_exit = ride.is_some();
            // Told to look round: a jump off the known ground is no news.
            t.no_path = no_path && look.is_none();
            if let Some(o) = &onward {
                guide::lay_onward(&mut t, position, Some(&g.mapper), &o.legs, o.cut);
                guide::lay_rest(&mut t, position, &g.mapper, &o.legs, &o.rest);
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
            t.via_connection = behind;
            // A ladder or drop can end the visible run before the lift.
            if t.lift_exit || (t.via_connection && run.points.end == t.path_local.len()) {
                t.hand_lift = hand_lift;
            }
            let drawing = run.apply_drawing(&mut t, &g.mapper);
            run.apply(&mut t);
            if let Some(points) = drawing {
                t.path_local = points;
            }
            t.entrance = entrance;
            t.closed = closed.clone();
            t.needs = t.needs.filter(|_| waits);
            t.gate = gate.clone().filter(|_| t.needs.is_none());
            t.look = look.clone().filter(|_| t.needs.is_none());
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
                    t.no_way_in,
                    t.no_path,
                    t.lift_exit,
                    t.entrance.clone(),
                    t.closed.clone(),
                    (t.needs.clone(), t.gate.clone(), t.look.clone(), t.before),
                    // All the page writes of it (`foot_m`: finding 33).
                    t.fast_travel
                        .as_ref()
                        .map(|f| (f.grace, f.name.clone(), f.foot_m, f.pauses)),
                )
            })
        };
        if self.world_epoch.load(Ordering::Acquire) != epoch
            || !self.state.lock().is_ok_and(|s| s.path_rev == rev)
        {
            return;
        }
        let changed = shown(&g.target) != shown(&target);
        g.target = target;
        g.walk = walk_watch;
        g.onward = onward_watch;
        g.rounding_onward = rounding_onward && ride.is_none();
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
    /// What is known of the way on foot from the player to a waypoint, for
    /// the route's own travel (stage 72, finding 27) and the suggestion:
    /// what the guide told until now, the walk the
    /// path thread found to it (infinite when it found none, or only one
    /// to a closed way or with no way in), the player's height over it,
    /// and, while the walk is searched again, whether the travel waited
    /// for it until now.
    fn travel_walk(&self, next: &NextWaypoint, position: &Position) -> guide::TravelWalk {
        let w = &next.waypoint;
        let known = self.state.lock().ok().and_then(|s| {
            let p = s.path.path.as_ref()?;
            if p.target.route != next.route || p.target.waypoint != w.id {
                return None;
            }
            let walk_m = if p.found {
                let open = p.blocked.is_none() && !p.no_way_in;
                Some(if open { p.length_m } else { f32::INFINITY })
            } else {
                (p.reason == Some("unreachable")).then_some(f32::INFINITY)
            };
            Some((walk_m, guide::shut_in(p)))
        });
        let (walk_m, shut) = known.unzip();
        let walk_m = walk_m.flatten();
        let rise_m = position.global.zip(w.h).map(|(g, h)| g.y - h);
        // Also while the game refuses travel (finding 31).
        let before = self.guide.lock().ok().and_then(|g| {
            let t = g.target.as_ref()?;
            (t.route == next.route && t.waypoint == w.id).then(|| {
                t.fast_travel.as_ref().map(|f| guide::Told {
                    grace: f.grace,
                    planned: f.foot_m.is_some(),
                    paused: f.pauses,
                })
            })
        });
        guide::TravelWalk {
            walk_m,
            rise_m,
            // The route's own travel only: a suggestion is no answer of
            // [`guide::planned_travel`].
            waited: before.map(|told| told.is_some_and(|t| t.planned)),
            told: before.flatten(),
            // While the walk is searched again: as it was told.
            shut_in: shut
                .unwrap_or_else(|| before.flatten().is_some_and(|t| t.paused && !t.planned)),
        }
    }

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
    /// A hidden wall says nothing in the game: the light just ends there,
    /// and the page has the words (or, spoiler-free, only a hint).
    fn closed_ahead(
        &self,
        next: &NextWaypoint,
        position: &Position,
    ) -> Option<(NextWaypoint, Option<String>)> {
        let s = self.state.lock().ok()?;
        let p = s.path.path.as_ref()?;
        let w = &next.waypoint;
        let b = p.blocked.as_ref()?;
        // The door can stand on another map than the waypoint: closed
        // before the way there reaches its lift or gate down.
        (p.found && p.target.route == next.route && p.target.waypoint == w.id).then(|| {
            let mut to = next.clone();
            to.waypoint.map = p.map;
            to.waypoint.x = b.at[0];
            to.waypoint.y = b.at[1];
            to.waypoint.h = Some(b.at[2]);
            to.waypoint.dungeon = None;
            to.onward.clear();
            let rest = Here::of(position)
                .filter(|h| h.map == p.map)
                .and_then(|h| crate::navigate::rest_of(&p.points, h.at, h.have_height));
            // A door that opens from its other side only says that no
            // way in is known (finding 23), not that it is to be opened.
            let says = (b.kind != crate::ways::GateKind::Wall && !p.no_way_in)
                .then(|| guide::closed_text(b, rest));
            (to, says)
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
        ride: Option<&LiftRide>,
    ) -> Option<WalkingPath> {
        let reached = round
            .then(|| self.with_store(|s| s.just_reached()).flatten())
            .flatten();
        // Where the way shown until now began: a drop passed stays passed.
        let was = self
            .guide
            .lock()
            .ok()
            .and_then(|g| g.target.as_ref().map(|t| t.run))
            .unwrap_or_default();
        let s = self.state.lock().ok()?;
        let p = ride.map(|r| &r.exit).or(s.path.path.as_ref())?;
        let w = &next.waypoint;
        let shown = |map: MapName,
                     points: &[crate::paths::Point],
                     corner,
                     ends_short,
                     no_way_in,
                     drawing| {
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
                run: guide::Run::of(
                    p,
                    points,
                    Here::of(position).filter(|_| ride.is_none()),
                    drawing,
                    was,
                ),
                points: pts,
                heights: points.iter().map(|q| q[2]).collect(),
                corner,
                ends_short,
                no_way_in,
            }
        };
        if p.found && p.target.route == next.route && p.target.waypoint == w.id && p.map == w.map {
            let drawing = s.drawing.clone().filter(|_| ride.is_none());
            return Some(shown(
                p.map,
                &p.points,
                p.corner,
                p.ends_short,
                p.no_way_in,
                drawing,
            ));
        }
        // Never round a waypoint through an action while the new search is pending.
        if p.notes.iter().any(|n| !n.kind.words_only()) || p.blocked.is_some() || !p.via.is_empty()
        {
            return None;
        }
        let here = position.walking().filter(|m| m.name == w.map && m.live)?;
        let onward = s.path.onward.as_ref()?;
        let leg = onward.leg_to(next)?;
        // Its first leg cut short (too long, or no way to its end).
        let short = onward.cut && onward.legs.len() == 1;
        let (points, corner, _) =
            crate::navigate::round_corner(p, [here.x, here.y], reached?, leg, None)?;
        (p.target.route == next.route && p.map == w.map)
            .then(|| shown(p.map, &points, Some(corner), false, false, None))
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
            target: self.visible_target(&g).as_deref().cloned(),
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
        self.wait_look(seq, timeout).map(|(seq, p, _)| (seq, p))
    }

    /// [`Hub::wait_position`] with the save at the same moment.
    fn wait_look(&self, seq: u64, timeout: Duration) -> Option<(u64, Position, SaveLook)> {
        let guard = self.state.lock().ok()?;
        let (guard, _) = self
            .changed
            .wait_timeout_while(guard, timeout, |s| s.seq <= seq)
            .ok()?;
        if guard.seq > seq {
            let p = guard.position.clone()?;
            Some((guard.seq, p, guard.save_look()))
        } else {
            None
        }
    }

    #[cfg(test)]
    fn save_look(&self) -> SaveLook {
        self.state.lock().unwrap().save_look()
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
                    && s.coop_rev == revs.coop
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
        let coop = (guard.coop_rev != revs.coop).then_some(guard.coop_rev);
        let logbook = (guard.logbook_rev != revs.logbook).then_some(guard.logbook_rev);
        (position.is_some()
            || explored.is_some()
            || coop.is_some()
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
            coop_rev: coop,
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
                coop: s.coop_rev,
                logbook: s.logbook_rev,
            })
            .unwrap_or_default()
    }

    // --- co-op partners -------------------------------------------------------

    pub fn coop(&self) -> CoopView {
        self.state
            .lock()
            .map(|s| s.coop.clone())
            .unwrap_or_default()
    }

    fn change_coop(&self, f: impl FnOnce(&mut CoopView)) {
        if let Ok(mut s) = self.state.lock() {
            let before = s.coop.clone();
            f(&mut s.coop);
            if s.coop != before {
                s.coop_rev += 1;
                self.changed.notify_all();
            }
        }
    }

    /// Whether partners can be reached in this game at all.
    pub fn set_coop_ready(&self, ready: bool) {
        self.change_coop(|c| c.ready = ready);
    }

    pub fn set_partners(&self, partners: Vec<crate::coop::Partner>) {
        self.change_coop(|c| c.partners = partners);
    }

    /// One step of the link to the partners, over `carrier`; a few times
    /// a second, on a thread of its own.
    pub fn coop_step(
        &self,
        carrier: &mut dyn crate::coop::Carrier,
        name: &str,
        about: crate::coop::About,
        heading: Option<f32>,
        now_ms: u64,
    ) {
        use crate::coop::{Own, Place, Way};
        let Ok(mut link) = self.coop_link.lock() else {
            return;
        };
        let place = (self.latest())
            .filter(|p| p.status == Status::Tracking && !p.settling)
            .and_then(|p| p.inside.or(p.map))
            .map(|p| Place {
                map: p.name,
                x: p.x,
                y: p.y,
                live: p.live,
                heading,
            });
        let mut own = Own {
            name: name.into(),
            place,
            about,
            ..Own::default()
        };
        let trail = |map, since| {
            self.with_logbook(|r| r.trail(map, Some(since)).pieces)
                .unwrap_or_default()
        };
        if link.slow_due(now_ms) {
            own.route = self.with_store(|s| s.followed_for_partners()).flatten();
            let way = self.path_view().path.filter(|p| p.found);
            own.way = way.filter(|_| own.route.is_some()).map(|p| Way {
                map: p.map,
                points: p.points.iter().map(|q| [q[0], q[1]]).collect(),
            });
            own.trail = Some(&trail);
        }
        let moved = link.step(carrier, &own, self.coop_shares(), now_ms);
        let before = (!moved).then(|| link.partners());
        let edited = self.with_store(|s| link.together(carrier, s, now_ms)) == Some(true);
        if before.is_none_or(|b| b != link.partners()) {
            self.set_partners(link.partners());
        }
        drop(link);
        if edited {
            self.data_changed();
        }
    }

    /// `/api/coop/together`: one route with the partner `key`, or a change
    /// of theirs taken back.
    fn coop_together(&self, key: u32, on: Option<bool>, undo: Option<u32>) -> Result<(), String> {
        let Ok(mut link) = self.coop_link.lock() else {
            return Err("not now".into());
        };
        if let Some(on) = on {
            self.with_store(|s| link.switch_together(key, on, s))
                .unwrap_or_else(|| Err("the routes are not read yet".into()))?;
        }
        if undo.is_some_and(|note| !link.undo(key, note)) {
            return Err("this change can no longer be undone".into());
        }
        Ok(())
    }

    /// Whether somebody is still shown: then steps go on with nobody in
    /// the session.
    pub fn coop_met(&self) -> bool {
        self.state.lock().is_ok_and(|s| !s.coop.partners.is_empty())
    }

    /// The page preview's pretended partners: what [`Hub::coop_more`]
    /// answers for each of them.
    pub fn set_partner_more(&self, more: Option<crate::coop::More>) {
        if let Ok(mut link) = self.coop_link.lock() {
            link.pretended = more;
        }
    }

    /// `/api/coop/more?key=1`: a partner's route, way and trail.
    fn coop_more(&self, key: u32) -> Option<crate::coop::More> {
        self.coop_link.lock().ok()?.more(key).cloned()
    }

    /// Reads `[coop] share` of the data folder's `config.toml` (on unless
    /// switched off).
    fn load_coop(&self, dir: &std::path::Path) {
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap_or_default();
        // Experimental: nothing is shared until the player switches it on.
        let on = crate::config::values(&text, "coop")
            .into_iter()
            .rfind(|(k, _, _)| k == "share")
            .is_some_and(|(_, v, _)| v == "true");
        self.change_coop(|c| c.share = on);
    }

    /// Switches the sharing with partners, and saves it.
    pub fn set_coop_share(&self, share: bool) -> Result<(), String> {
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
                let text = crate::config::set(
                    &text,
                    "coop",
                    "share",
                    &share.to_string(),
                    "# Wayfarer’s Codex settings.\n",
                );
                crate::store::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
            })
            .unwrap_or_else(|| Err("settings unavailable".into()))?;
        }
        self.change_coop(|c| c.share = share);
        Ok(())
    }

    /// Whether the player shares with the partners in the session.
    pub fn coop_shares(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.coop.share)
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
                    if let Some(old) = e.character.as_ref().filter(|_| e.dirty && !e.held) {
                        e.problem = store.save(old, &e.data).err();
                    }
                    let l = store.read(&who.key, true);
                    self.log(&format!(
                        "explored map: character {} ({} cells){}",
                        who.key,
                        MapName::ALL.iter().map(|&m| l.data.count(m)).sum::<usize>(),
                        l.problem
                            .as_deref()
                            .map(|p| format!(": {p}"))
                            .unwrap_or_default()
                    ));
                    e.data = l.data;
                    e.problem = l.problem;
                    e.held = l.held;
                    e.saved_at = None;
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
                if e.held
                    && e.saved_at
                        .is_none_or(|t| t.elapsed() >= EXPLORED_SAVE_EVERY)
                    && let Some(who) = e.character.as_ref()
                {
                    e.saved_at = Some(Instant::now());
                    let l = store.read(&who.key, false);
                    if !l.held {
                        self.log(&format!("explored map: {} can be read again", who.key));
                        e.data.merge(&l.data);
                        e.held = false;
                        e.problem = l.problem;
                        e.generation += 1;
                        e.added.clear();
                        e.dirty = true;
                        e.saved_at = None;
                        changed = true;
                    }
                }
                if e.dirty
                    && !e.held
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
            if let (Some(store), Some(who), true) = (&e.store, &e.character, e.dirty && !e.held) {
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
            e.held = false;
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
                l.pending = logbook::Change::Now;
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
                    logbook::Change::None
                }
            };
            self.logbook_off.store(!rec.recording(), Ordering::Relaxed);
            self.kills_off
                .store(!rec.settings().kills, Ordering::Relaxed);
            notes.extend(rec.take_log());
            l.pending = l.pending.max(changed);
            let wait = match l.pending {
                logbook::Change::None => None,
                logbook::Change::Slow => Some(LOGBOOK_TELL_SLOW),
                logbook::Change::Now => Some(LOGBOOK_TELL_EVERY),
            };
            if wait.is_some_and(|w| l.told_at.is_none_or(|t| t.elapsed() >= w)) {
                l.pending = logbook::Change::None;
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

    /// The logbook's walk record: the gates' flags as they are, and what
    /// opened or moved beside the player.
    fn note_world(&self, state: &crate::ways::WorldState) {
        use crate::ways::GateKind;
        let who = self.character.lock().ok().and_then(|c| c.clone());
        let flags = (state.known).then(|| who.map(|w| (w, state.flags.clone())));
        let Ok(old) = self
            .gates_seen
            .lock()
            .map(|mut s| std::mem::replace(&mut *s, flags.flatten()))
        else {
            return;
        };
        let now = now_ms();
        let sorted = |mut v: Vec<u32>| {
            v.sort_unstable();
            v
        };
        let seen = self.gates_seen.lock().ok().and_then(|s| s.clone());
        let Some((who, flags)) = seen else { return };
        let Some((_, before)) = old.filter(|o| o.0 == who) else {
            let on = sorted(flags.into_iter().collect());
            self.with_logbook(|r| r.way(&serde_json::json!({ "t": now, "all": true, "on": on })));
            return;
        };
        let on = sorted(flags.difference(&before).copied().collect());
        let off = sorted(before.difference(&flags).copied().collect());
        if on.is_empty() && off.is_empty() {
            return;
        }
        self.with_logbook(|r| r.way(&serde_json::json!({ "t": now, "on": on, "off": off })));
        // More at once is a load, not what the player did.
        let here = self.latest().as_ref().and_then(Here::of);
        let Some(here) = here.filter(|_| on.len() + off.len() <= MANY_GATES) else {
            return;
        };
        let near = |p: &crate::paths::Point| {
            (p[0] - here.at[0]).hypot(p[1] - here.at[1]) <= GATE_NEAR_M
                && (!here.have_height || (p[2] - here.at[2]).abs() <= GATE_NEAR_M)
        };
        let log = |m: &str| self.log(m);
        let mut told = std::collections::BTreeMap::new();
        if let Ok(mut graphs) = self.graphs.lock() {
            let raw = graphs.raw(here.map, &log);
            let of_links = (graphs.links().iter())
                .filter(|l| [l.from.map, l.to.map].contains(&here.map))
                .filter_map(|l| l.gate.as_ref());
            for g in (raw.iter().flat_map(|r| &r.gates().gates)).chain(of_links) {
                if let Some(l) = &g.lift {
                    let moved = on.contains(&l.position) || off.contains(&l.position);
                    let stops = [l.upper, l.lower];
                    if moved && (stops.iter().flatten().any(near) || near(&g.at)) {
                        told.insert(g.id, logbook::GateSeen::Moved);
                    }
                    continue;
                }
                let what = match g.kind {
                    GateKind::OneWay | GateKind::Door => "a door",
                    GateKind::Key => "a locked door",
                    GateKind::Lever => "a gate with a lever",
                    GateKind::Seal => "a sealed doorway",
                    GateKind::Wall => "a hidden wall",
                    _ => continue,
                };
                if g.flags.iter().any(|f| on.contains(f))
                    && (near(&g.at) || g.lever.as_ref().is_some_and(near))
                {
                    told.insert(g.id, logbook::GateSeen::Opened(what));
                }
            }
        }
        if told.is_empty() {
            return;
        }
        self.with_logbook(|r| told.iter().for_each(|(&id, &seen)| r.gate(id, seen, now)));
        self.logbook_changed();
    }

    /// The logbook's walk record: the way shown, when it is a new one.
    fn note_way(&self, info: &PathInfo, here: &Here) {
        let now = now_ms();
        let Ok(mut last) = self.way_noted.lock() else {
            return;
        };
        let same = (last.as_ref())
            .is_some_and(|(t, to)| *to == info.target && now.saturating_sub(*t) < WAY_AGAIN_MS);
        if same || !self.with_logbook(|r| r.walking()).unwrap_or(false) {
            return;
        }
        *last = Some((now, info.target.clone()));
        drop(last);
        let line = |p: &[crate::paths::Point]| {
            let tenth = |v: f32| (f64::from(v) * 10.).round() / 10.;
            let p = logbook::walk::thinned(p);
            p.iter().map(|p| p.map(tenth)).collect::<Vec<_>>()
        };
        let shut = |b: &Option<crate::ways::Blocked>| {
            (b.as_ref()).map(|b| serde_json::json!([b.id, b.kind.as_str()]))
        };
        let parts: Vec<_> = if info.parts.is_empty() {
            vec![serde_json::json!([info.map, line(&info.points)])]
        } else {
            let part = |p: &crate::navigate::PathPart| serde_json::json!([p.map, line(&p.points)]);
            info.parts.iter().map(part).collect()
        };
        let t = &info.target;
        let way = serde_json::json!({ "t": now, "way": {
            "waypoint": t.waypoint, "to": [t.map.as_str(), t.x, t.y, t.h],
            "from": [here.map.as_str(), here.at[0], here.at[1], here.at[2]],
            "found": info.found, "reason": info.reason, "m": info.length_m.round(),
            "ends_short": info.ends_short, "blocked": shut(&info.blocked),
            "shorter": shut(&info.shorter_closed), "parts": parts,
        }});
        self.with_logbook(|r| r.way(&way));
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
                    l.pending = logbook::Change::Now;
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

    /// Run on the map worker before publishing readiness. Collect all
    /// dependencies up front. Lazy graph loads would let a sample of the
    /// first map appear to describe newly loaded maps too.
    pub fn set_live_paths(&self, mut status: PathsStatus, dir: PathBuf) {
        let Ok(mut graphs) = self.graphs.lock() else {
            return;
        };
        if let Ok(mut feed) = self.observations.lock() {
            self.world_epoch.fetch_or(1, Ordering::AcqRel);
            feed.recheck(&Default::default());
        } else {
            return;
        }
        graphs.set_dir(Some(dir));
        graphs.set_state(Default::default());
        let log = |m: &str| self.log(m);
        for &map in &status.maps {
            if graphs.get(map, &log).is_none() {
                status.state = MapState::Failed;
                status.error = Some(format!("cannot load the {} walking graph", map.as_str()));
                graphs.set_dir(None);
                break;
            }
        }
        status.older = graphs.refused();
        let (flags, items) = graphs.watched();
        let Ok(mut feed) = self.observations.lock() else {
            return;
        };
        let generation = feed.watch.generation + 1;
        *feed = Observations {
            watch: Arc::new(GateWatch {
                generation,
                flags,
                items,
            }),
            ..Default::default()
        };
        self.world_epoch.fetch_add(2, Ordering::AcqRel);
        drop(feed);
        self.clear_world_paths();
        drop(graphs);
        self.set_paths(status, None);
    }

    /// Reads the graphs again when the live fixes' file changed
    /// (developer builds, [`crate::paths::live`]).
    #[cfg(feature = "live-fixes")]
    fn check_live_fixes(&self) {
        let Some(dir) = self.graphs.lock().ok().and_then(|g| g.live_changed()) else {
            return;
        };
        let Some(status) = self.state.lock().ok().map(|s| s.path.status.clone()) else {
            return;
        };
        self.log("live fixes: the file changed, reading the graphs again");
        self.set_live_paths(status, dir);
    }

    fn waiting_for_world(&self) -> bool {
        !self.world_epoch.load(Ordering::Acquire).is_multiple_of(2)
    }

    fn clear_world_paths(&self) {
        if let Ok(mut guide) = self.guide.lock() {
            guide.target = None;
            guide.walk = None;
            guide.onward = None;
        }
        if let Ok(mut s) = self.state.lock() {
            s.path.world_epoch = self.world_epoch.load(Ordering::Acquire);
            s.drawing = None;
            s.walk = None;
            s.lift = None;
            s.onward = None;
            s.path.path = None;
            s.path.onward = None;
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
            .map(|mut g| {
                (
                    if self.waiting_for_world() {
                        None
                    } else {
                        g.get(map, &log)
                    },
                    g.generation,
                )
            })
            .unwrap_or((None, 0))
    }

    /// The graphs joined at the connections between the maps (made on
    /// first use), for paths from one map to another.
    pub fn world(&self) -> Option<Arc<crate::paths::World>> {
        let log = |m: &str| self.log(m);
        self.graphs.lock().ok().and_then(|mut g| {
            if self.waiting_for_world() {
                None
            } else {
                g.world(&log)
            }
        })
    }

    /// The planning worlds over the graphs as read (stage 71); `None`
    /// without graphs.
    pub fn planner(&self, maps: &[MapName]) -> Option<Arc<crate::plan::Planner>> {
        let log = |m: &str| self.log(m);
        let (raw, links) = {
            let mut g = self.graphs.lock().ok()?;
            let mut all: Vec<MapName> = g
                .links()
                .iter()
                .flat_map(|l| [l.from.map, l.to.map])
                .collect();
            all.extend(maps);
            all.sort();
            all.dedup();
            let raw: Vec<_> = all.into_iter().filter_map(|m| g.raw(m, &log)).collect();
            // Reading the graphs also places boarding floors for hand lifts.
            (raw, g.links().to_vec())
        };
        if raw.is_empty() {
            return None;
        }
        let mut kept = self.planner.lock().ok()?;
        if let Some(p) = kept.as_ref().filter(|p| p.fits(&raw)) {
            return Some(p.clone());
        }
        let made = Arc::new(crate::plan::Planner::new(raw, links));
        *kept = Some(made.clone());
        Some(made)
    }

    /// The item list by place, once the list is built.
    pub fn item_stops(&self) -> Option<Arc<crate::itemstops::ItemStops>> {
        let file = self.items_file()?;
        let mut kept = self.item_stops.lock().ok()?;
        if let Some((of, stops)) = kept.as_ref()
            && Arc::ptr_eq(of, &file)
        {
            return stops.clone();
        }
        let made = crate::itemstops::ItemStops::read(&file).map(Arc::new);
        if made.is_none() {
            self.log("items: the item list is not readable; older item stops wait");
        }
        *kept = Some((file, made.clone()));
        made
    }

    /// The named places by spot, once their list is built.
    fn place_stops(&self) -> Option<Arc<crate::itemstops::PlaceStops>> {
        let file = self.places().list?;
        let mut kept = self.place_stops.lock().ok()?;
        if let Some((of, stops)) = kept.as_ref()
            && Arc::ptr_eq(of, &file)
        {
            return Some(stops.clone());
        }
        let made = Arc::new(crate::itemstops::PlaceStops::read(&file));
        *kept = Some((file, made.clone()));
        Some(made)
    }

    /// The spiritsprings of the maps (`/api/path/springs`), once the
    /// walking graphs are built.
    pub fn springs(&self) -> Option<Arc<Vec<u8>>> {
        self.graphs.lock().ok().and_then(|g| g.springs())
    }

    /// The frame thread reads an immutable dependency list. It never
    /// waits for graph construction or state filtering.
    pub fn gate_watch(&self) -> Option<Arc<GateWatch>> {
        let feed = self.observations.try_lock().ok()?;
        (feed.watch.generation != 0).then(|| feed.watch.clone())
    }

    /// Invalidate unsafe walks synchronously. Filtering and new searches
    /// still wait for the complete snapshot on the worker.
    pub fn observe_world(&self, watch: &Arc<GateWatch>, state: crate::ways::WorldState) {
        let Ok(mut feed) = self.observations.lock() else {
            return;
        };
        if !Arc::ptr_eq(&feed.watch, watch) || feed.last.as_ref() == Some(&state) {
            return;
        }
        feed.recheck(&state);
        self.world_epoch
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                Some((n | 1).wrapping_add(2))
            })
            .ok();
        feed.last = Some(state.clone());
        feed.pending = Some(state);
    }

    pub fn take_world_state(&self) -> bool {
        let Some((epoch, state)) = self.observations.lock().ok().and_then(|mut feed| {
            Some((
                self.world_epoch.load(Ordering::Acquire),
                feed.pending.take()?,
            ))
        }) else {
            return false;
        };
        let known = state.known;
        // Working the ways out takes a moment on a big network, so the
        // graphs are free meanwhile: a page's request does not wait for it.
        // What the change replaces is freed after the lock, too.
        let mut change;
        let graphs = loop {
            {
                let Ok(graphs) = self.graphs.lock() else {
                    return false;
                };
                if self.world_epoch.load(Ordering::Acquire) != epoch {
                    return false;
                }
                change = graphs.change_to(state.clone());
            }
            change.build();
            let Ok(mut graphs) = self.graphs.lock() else {
                return false;
            };
            if graphs.take_change(&mut change).is_some() {
                break graphs;
            }
        };
        if !known {
            self.clear_world_paths();
            return true;
        }
        // Discard revoked paths before lifting the query barrier. A
        // coalesced loss and return of the player also revokes every walk.
        if let Ok(mut s) = self.state.lock() {
            if s.walk.as_ref().is_none_or(|w| !w.valid()) {
                s.path.path = None;
                s.drawing = None;
                s.walk = None;
            }
            if s.lift.as_ref().is_some_and(|(ride, w)| {
                !w.valid() || (s.walk.is_none() && !ride.moving(graphs.state()))
            }) {
                s.lift = None;
            }
            if s.onward.as_ref().is_none_or(|w| !w.valid()) {
                s.path.onward = None;
                s.onward = None;
            }
            if self
                .world_epoch
                .compare_exchange(epoch, epoch + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                s.path.world_epoch = epoch + 1;
                s.path_rev += 1;
                self.changed.notify_all();
            }
        }
        true
    }

    /// The player's world state the graphs follow.
    pub fn world_state(&self) -> crate::ways::WorldState {
        if self.waiting_for_world() {
            return Default::default();
        }
        self.graphs
            .lock()
            .map(|g| g.state().clone())
            .unwrap_or_default()
    }

    /// A map's graph as read (every way open) and the world state.
    pub fn raw_graph(
        &self,
        map: MapName,
    ) -> (Option<Arc<crate::paths::Graph>>, crate::ways::WorldState) {
        let log = |m: &str| self.log(m);
        self.graphs
            .lock()
            .map(|mut g| (g.raw(map, &log), g.state().clone()))
            .unwrap_or_default()
    }

    /// The graphs joined at every connection, closed ones too, with the
    /// connections (stage 57b); `None` while none is closed.
    pub fn world_all(&self) -> Option<(Arc<crate::paths::World>, Vec<crate::paths::Link>)> {
        let log = |m: &str| self.log(m);
        self.graphs
            .lock()
            .ok()
            .and_then(|mut g| Some((g.world_all(&log)?, g.links().to_vec())))
    }

    fn graph_generation(&self) -> u64 {
        self.graphs.lock().map(|g| g.generation).unwrap_or(0)
    }

    fn register_walk(&self, epoch: u64, watch: WalkWatch) -> Option<Arc<WalkWatch>> {
        let mut feed = self.observations.lock().ok()?;
        if epoch & 1 != 0 || self.world_epoch.load(Ordering::Acquire) != epoch {
            return None;
        }
        let watch = Arc::new(watch);
        feed.walks.retain(|w| w.strong_count() != 0);
        feed.walks.push(Arc::downgrade(&watch));
        Some(watch)
    }

    /// The path shown, when it leads to `target` and the player is near
    /// it ([`crate::navigate::rest_of`]).
    fn path_near(&self, target: &Target, here: &Here) -> Option<PathInfo> {
        let s = self.state.lock().ok()?;
        let p = s.path.path.as_ref().filter(|p| {
            p.found && p.target == *target && p.map == here.map && p.points.len() > 1
        })?;
        s.walk.as_ref().filter(|w| w.valid())?;
        crate::navigate::rest_of(&p.points, here.at, here.have_height)?;
        Some(p.clone())
    }

    /// Supply an offline preview path, or clear the current walk.
    pub fn set_path(&self, path: Option<PathInfo>) {
        let epoch = self.world_epoch.load(Ordering::Acquire);
        if epoch == 0 || path.is_none() {
            self.publish_path(epoch, path, None);
        }
    }

    /// The drop stop whose area the player is in (none: not in one).
    fn set_looking(&self, stop: Option<(String, u32, Option<i32>)>) {
        if let Ok(mut s) = self.state.lock()
            && s.looking != stop
        {
            s.looking = stop;
            s.path_rev += 1;
            self.changed.notify_all();
        }
    }

    /// The number of the load the player is in; none in a loading screen.
    fn load_now(&self) -> Option<u64> {
        let s = self.state.lock().ok()?;
        let gone = |p: &Position| p.status == Status::NoPlayer;
        (!s.position.as_ref().is_some_and(gone)).then_some(s.load)
    }

    /// No path is shown (nothing happens when none is).
    fn publish_path(&self, epoch: u64, path: Option<PathInfo>, here: Option<Here>) {
        let mut lift = None;
        let watch = if let Some(p) = &path {
            let Ok(graphs) = self.graphs.lock() else {
                return;
            };
            let check = WalkWatch::path(&graphs, p, here);
            if let Some(ride) = LiftRide::new(&graphs, p) {
                let exit_check = WalkWatch::path(
                    &graphs,
                    &ride.exit,
                    Some(Here {
                        map: p.map,
                        at: ride.to,
                        have_height: true,
                    }),
                );
                lift = self
                    .register_walk(epoch, exit_check)
                    .map(|w| (Arc::new(ride), w));
            }
            drop(graphs);
            let Some(w) = self.register_walk(epoch, check) else {
                return;
            };
            Some(w)
        } else {
            None
        };
        if let Ok(mut s) = self.state.lock()
            && epoch & 1 == 0
            && self.world_epoch.load(Ordering::Acquire) == epoch
        {
            // Passing a corner updates its flag on the very same path.
            // Keep the drawing (including any work still in flight).
            if !s
                .path
                .path
                .as_ref()
                .zip(path.as_ref())
                .is_some_and(|(a, b)| same_walk(a, b))
            {
                s.drawing = None;
            }
            s.walk = watch;
            s.lift = lift;
            s.path.path = path;
            s.path_rev += 1;
            self.changed.notify_all();
        }
    }

    /// Run on a separate archive thread. Only the latest request matters.
    /// No game, guide or graph lock is held while loading or solving.
    pub fn draw_walks(
        &self,
        mut solve: impl FnMut(
            &crate::paths::Graph,
            &crate::pull::Plan,
            Option<&crate::pull::Drawing>,
            &dyn Fn() -> bool,
        ) -> Vec<crate::pull::Piece>,
    ) {
        use crate::pull::Drawing;
        let mut last = None;
        let mut seen = None;
        loop {
            let Ok(s) = self.state.lock() else { return };
            let Ok(s) = self.changed.wait_while(s, |s| seen == Some(s.path_rev)) else {
                return;
            };
            seen = Some(s.path_rev);
            let epoch = self.world_epoch.load(Ordering::Acquire);
            let Some(path) = s.path.path.as_ref().filter(|p| {
                p.found
                    && epoch & 1 == 0
                    && (p.points.len() >= 3
                        || matches!(p.points.as_slice(), [a, b] if guide::unsupported(*a, *b)))
            }) else {
                last = None;
                continue;
            };
            if s.drawing.is_some() {
                continue;
            }
            let path = path.clone();
            drop(s);
            let (Some(graph), generation) = self.graph(path.map) else {
                continue;
            };
            let owner = (path.target.clone(), path.map, epoch, generation);
            let previous = last
                .as_ref()
                .filter(|(key, _)| *key == owner)
                .map(|(_, line): &(_, Arc<Drawing>)| line.as_ref());
            let plan = drawing_plan(&graph, &path);
            let current = |s: &HubState| {
                self.world_epoch.load(Ordering::Acquire) == epoch
                    && s.path.path.as_ref().is_some_and(|p| same_walk(p, &path))
            };
            let active = || self.state.lock().is_ok_and(|s| current(&s));
            if let Some(interim) = previous.and_then(|old| plan.interim(old))
                && let Ok(mut s) = self.state.lock()
                && current(&s)
            {
                s.drawing = Some(Arc::new(interim));
            }
            let start = Instant::now();
            // The calculated network's points lie in no navmesh tile: there
            // is nothing to smooth or judge with, and no file to read for it.
            let mut pieces = if graph.exact_points() > 0 {
                Vec::new()
            } else {
                solve(&graph, &plan, previous, &active)
            };
            if pieces.is_empty() {
                if !active() {
                    continue;
                }
                // The way as it was found. Without a drawing the light would end at the first
                // ledge.
                pieces = plan.as_found();
            }
            let pulls = pieces.iter().filter(|p| !p.tiles.is_empty()).count();
            let line = Arc::new(Drawing { plan, pieces });
            if let Ok(mut s) = self.state.lock()
                && current(&s)
            {
                s.drawing = Some(line.clone());
                drop(s);
                last = Some((owner, line));
                self.log(&format!(
                    "mist: path {} ({} points), {pulls} pulls in {:.1} ms",
                    path.seq,
                    path.points.len(),
                    start.elapsed().as_secs_f64() * 1000.
                ));
            }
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
            .map(|s| {
                let mut view = s.path.clone();
                if s.walk.as_ref().is_some_and(|w| !w.valid()) {
                    view.path = None;
                }
                if s.onward.as_ref().is_some_and(|w| !w.valid()) {
                    view.onward = None;
                }
                if let Some(b) = view.path.as_mut().and_then(|p| p.blocked.as_mut())
                    && b.descent.is_some()
                {
                    b.says = guide::closed_text(b, None);
                }
                // As long as the displayed walk is still certified it can
                // remain in the previous view while new queries are barred.
                if view.path.is_none() {
                    view.world_epoch = self.world_epoch.load(Ordering::Acquire);
                }
                view
            })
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
/// LAN device when LAN access went off. Event streams end by themselves
/// after their `bye`, so the page can tell why; only what is still open
/// after [`CUT_OFF_GRACE`] is shut from here.
fn cut_off(hub: &Arc<Hub>) {
    hub.lan_changed();
    let hub = hub.clone();
    let _ = std::thread::Builder::new()
        .name("codex-cutoff".into())
        .spawn(move || {
            let until = Instant::now() + CUT_OFF_GRACE;
            loop {
                std::thread::sleep(CUT_OFF_POLL);
                let Ok(conns) = hub.conns.lock() else { return };
                let mut left = conns
                    .iter()
                    .filter(|c| hub.revoked(c.device.as_deref()).is_some())
                    .peekable();
                if left.peek().is_none() {
                    return;
                }
                if Instant::now() >= until {
                    for c in left {
                        let _ = c.stream.shutdown(std::net::Shutdown::Both);
                    }
                    return;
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
            let mut stops = StopWatch::default();
            let mut crashes = 0u64;
            loop {
                // A crash in one step costs that step, not the session's
                // progress, explored map, logbook and guide.
                let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    progress_step(&hub, &mut seq, &mut watch, &mut stops)
                }));
                if step.is_err() {
                    crashes += 1;
                    // The locks it held go on working.
                    hub.clear_poison();
                    watch = crate::store::GraceWatch::default();
                    stops = StopWatch::default();
                    // Logged the first times, then rarely: no flood when it
                    // crashes at every step.
                    if crashes <= 3 || crashes.is_power_of_two() {
                        hub.log(&format!(
                            "progress: a step crashed (caught, {crashes} so far); \
                             the progress, explored map, logbook and guide go on"
                        ));
                    }
                    // Not at full speed when it crashes every time.
                    std::thread::sleep(CRASH_PAUSE);
                }
            }
        })?;
    Ok(())
}

/// The pause after a crash of the progress thread's step.
const CRASH_PAUSE: Duration = if cfg!(test) {
    Duration::from_millis(5)
} else {
    PROGRESS_TICK
};

/// Tests: the hub (its address) whose progress steps crash, and how many
/// times more, holding two of its locks.
#[cfg(test)]
static CRASH_PROGRESS: Mutex<Option<(usize, u32)>> = Mutex::new(None);

#[cfg(test)]
fn crash_for_test(hub: &Hub) {
    let mut c = CRASH_PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, left)) = c.as_mut()
        && *at == hub as *const Hub as usize
        && *left > 0
    {
        *left -= 1;
        drop(c);
        let _explored = hub.explored.lock();
        let _state = hub.state.lock();
        panic!("a crash of the progress step, for the test");
    }
}

/// One step of the progress thread: waits for a new position (at most
/// [`PROGRESS_TICK`]), then ticks off waypoints and records the explored
/// map, the logbook and the guide.
fn progress_step(
    hub: &Arc<Hub>,
    seq: &mut u64,
    watch: &mut crate::store::GraceWatch,
    stops: &mut StopWatch,
) {
    #[cfg(test)]
    crash_for_test(hub);
    hub.retry_held_store();
    let Some((new_seq, p, save)) = hub.wait_look(*seq, PROGRESS_TICK) else {
        hub.observe_explored(None);
        hub.observe_death();
        hub.observe_logbook(None);
        hub.read_land();
        return;
    };
    *seq = new_seq;
    hub.observe_explored(Some(&p));
    // Inside a small dungeon the waypoints on the player's
    // floor are reached too (those put on what lies in it).
    let height = height_of(&p);
    let mut changed = false;
    if let Some(m) = p.walking().filter(|_| p.status == Status::Tracking) {
        changed = observe_stops(hub, stops, &save, &p, [m.x, m.y], m.name, height);
        // A waypoint put on a Site of Grace: reached when the
        // grace is lit while it is the next one.
        changed |= observe_grace(hub, watch, &save, [m.x, m.y], m.name, p.unix_ms);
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

/// What the progress thread keeps between its looks at the route.
#[derive(Default)]
struct StopWatch {
    items: crate::store::ItemWatch,
    /// The walking searches' memory, used again at every look.
    scratch: crate::paths::Scratch,
}

/// Ticks off the waypoints reached: those put on items by their
/// picked-up flags, the others by distance, inside dungeons on foot
/// (stage 71).
fn observe_stops(
    hub: &Hub,
    watch: &mut StopWatch,
    save: &SaveLook,
    p: &Position,
    at: [f32; 2],
    map: MapName,
    height: crate::store::Height,
) -> bool {
    let Some((seen, new)) = look_at_stops(hub, watch, save, p, at, map, height) else {
        return false;
    };
    keep_stops(hub, watch, &seen, new)
}

/// The look itself, on a copy of the followed route: its searches hold up
/// nobody who wants the routes.
fn look_at_stops(
    hub: &Hub,
    watch: &mut StopWatch,
    save: &SaveLook,
    p: &Position,
    at: [f32; 2],
    map: MapName,
    height: crate::store::Height,
) -> Option<(crate::store::Followed, crate::store::Progressed)> {
    use crate::store::{GRACE_NEAR_M, ItemState, Looks, Waypoint};
    if !save.current {
        // Another character's position: the new one's is on its way.
        return None;
    }
    let seen = hub.with_store(|s| s.followed()).flatten()?;
    watch.items.of(seen.route(), &save.who);
    let stops = hub.item_stops();
    // Without the item list an older stop may be an item: it waits, unless
    // it is a place. Where no list is made at all there is nothing to wait
    // for.
    let missing = stops.is_none() && hub.items().state != ItemsState::Off;
    let places = missing.then(|| hub.place_stops()).flatten();
    let place = |w: &Waypoint| places.as_ref().is_some_and(|p| p.has(w));
    let mut states: HashMap<u32, ItemState> = HashMap::new();
    for w in seen.pending().filter(|w| !w.death) {
        let flags = match &stops {
            Some(s) => s.of(w),
            None => w.items.clone(),
        };
        if flags.is_empty() {
            let waits = missing && crate::itemstops::may_be_item(w) && !place(w);
            let state = if waits {
                ItemState::Waits
            } else {
                watch.items.plain(w.id)
            };
            states.insert(w.id, state);
            continue;
        }
        // Without the item list a gathered pickup cannot be told apart.
        let read = stops
            .as_ref()
            .is_some_and(|s| save.gathered || !flags.iter().any(|&f| s.gathered(f)));
        let on = save
            .flags
            .as_ref()
            .filter(|_| read)
            .map(|on| flags.iter().all(|f| on.binary_search(f).is_ok()));
        let near =
            w.map == map && (w.x - at[0]).powi(2) + (w.y - at[1]).powi(2) <= GRACE_NEAR_M.powi(2);
        states.insert(w.id, watch.items.step(w.id, on, near));
    }
    let items = |w: &Waypoint| states.get(&w.id).copied().unwrap_or(ItemState::NotItem);
    // Walls count where there are walls: a dungeon's blocks, not the land.
    let block = crate::coords::BlockId::parse(&p.block);
    let in_dungeon = height.inside || block.is_some_and(|b| !matches!(b.area(), 60 | 61));
    let ground = hub.graph(map).0;
    let stands = |w: &Waypoint| {
        let g = ground.as_ref().filter(|_| w.map == map)?;
        g.stands_at([w.x, w.y], w.h?)
    };
    let near = seen.near(map, at, height, &items, &stands);
    let walked: Option<HashSet<u32>> = (in_dungeon && !near.is_empty()).then(|| {
        let from = [at[0], at[1], height.h.unwrap_or(0.0)];
        let have_h = height.h.is_some();
        let walks = if hub.waiting_for_world() {
            // The graph of this moment is on its way: no guess meanwhile.
            vec![false; near.len()]
        } else if let Some(g) = hub.graph(map).0 {
            walks_to(&g, from, have_h, &near, seen.radius_m(), &mut watch.scratch)
        } else {
            let loading = hub.paths_status().state == MapState::Building;
            near.iter()
                .map(|w| !loading && right_at(w, from, have_h, AT_M))
                .collect()
        };
        near.iter()
            .zip(walks)
            .filter(|(_, walks)| *walks)
            .map(|(w, _)| w.id)
            .collect()
    });
    let walked = |w: &Waypoint| walked.as_ref().is_none_or(|on| on.contains(&w.id));
    for w in &near {
        if items(w) == ItemState::Waits && walked(w) {
            watch.items.visited(w.id);
        }
    }
    let new = seen.look(
        map,
        at,
        height,
        &Looks {
            items: &items,
            walked: &walked,
            stands: &stands,
        },
        p.unix_ms,
    )?;
    Some((seen, new))
}

/// Writes what a look found, unless the route followed is another one or
/// changed since: then the next look finds it again.
fn keep_stops(
    hub: &Hub,
    watch: &mut StopWatch,
    seen: &crate::store::Followed,
    new: crate::store::Progressed,
) -> bool {
    let done = new.done.clone();
    let kept = hub.with_store(|s| s.keep_look(seen, new)) == Some(true);
    if kept {
        watch.items.done(&done);
    }
    kept
}

/// Where the graph knows no ground, being this near a waypoint counts as
/// being there (metres).
const AT_M: f32 = 8.0;
/// Standing on it: no wall fits between.
const ON_M: f32 = 1.5;

fn right_at(w: &crate::store::Waypoint, from: crate::paths::Point, have_h: bool, m: f32) -> bool {
    (w.x - from[0]).hypot(w.y - from[1]) <= m
        && w.h.is_none_or(|h| !have_h || (h - from[2]).abs() <= 2.0)
}

/// Whether each of `stops` is within `radius` metres on foot, in one
/// search. Ground on both sides with no walk between is a wall, however
/// thin; only where the graph has no ground for one of the two does being
/// right at it count.
fn walks_to(
    g: &crate::paths::Graph,
    from: crate::paths::Point,
    have_h: bool,
    stops: &[&crate::store::Waypoint],
    radius: f32,
    scratch: &mut crate::paths::Scratch,
) -> Vec<bool> {
    let goals: Vec<crate::paths::Goal> = stops
        .iter()
        .map(|w| crate::paths::Goal {
            at: [w.x, w.y],
            h: w.h,
        })
        .collect();
    let walks = g
        .distances_from(from, have_h, &goals, radius, scratch)
        .unwrap_or_else(|_| vec![None; goals.len()]);
    let here = crate::paths::Goal {
        at: [from[0], from[1]],
        h: have_h.then_some(from[2]),
    };
    let known = !have_h || g.grounded(&here, from[2]);
    stops
        .iter()
        .zip(&goals)
        .zip(walks)
        .map(|((w, goal), walk)| {
            walk.is_some_and(|r| r.m <= radius)
                || right_at(w, from, have_h, ON_M)
                || (!(known && g.grounded(goal, from[2])) && right_at(w, from, have_h, AT_M))
        })
        .collect()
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
    save: &SaveLook,
    at: [f32; 2],
    map: MapName,
    unix_ms: u64,
) -> bool {
    let Some(flags) = save.flags.as_ref().filter(|_| save.current && save.places) else {
        return false;
    };
    watch.of(&save.who);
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

fn same_walk(a: &PathInfo, b: &PathInfo) -> bool {
    a.seq == b.seq && a.map == b.map && a.target == b.target && a.points == b.points
}

fn drawing_plan(graph: &crate::paths::Graph, path: &PathInfo) -> crate::pull::Plan {
    let mut plan = crate::pull::Plan::new(graph, &path.points);
    for (i, pair) in path.points.windows(2).enumerate() {
        // Keep the incoming points through the turn verbatim. The
        // corner index and the anchor for standing lights refer to
        // that prefix. The whole outgoing leg can still be pulled.
        plan.locked[i] |= path.corner.is_some_and(|c| i < c.at)
            || guide::unsupported(pair[0], pair[1])
            || path.notes.iter().any(|note| note.at == pair[0]);
    }
    plan
}

/// A walking path as the in-game guide follows it.
struct WalkingPath {
    run: guide::Run,
    points: Vec<MapPoint>,
    /// Each point's height (0 when unknown).
    heights: Vec<f32>,
    /// Where it turns at a waypoint just reached.
    corner: Option<crate::navigate::Corner>,
    /// It ends short of the waypoint.
    ends_short: bool,
    /// No way in to the waypoint is known ([`crate::navigate::PathInfo::no_way_in`]).
    no_way_in: bool,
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
                    hub.clear_poison();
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
    let epoch = hub.world_epoch.load(Ordering::Acquire);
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
    let world = hub.world();
    let onward = crate::navigate::onward_legs(&graph, world.as_deref(), &next, generation);
    hub.log(&format!(
        "legs after waypoint {} of {}: {} along their walking paths ({} points, {:.1} ms)",
        w.id,
        next.route,
        onward.legs.len(),
        onward.legs.iter().map(Vec::len).sum::<usize>(),
        onward.millis
    ));
    if let Some(check) = hub.register_walk(
        epoch,
        WalkWatch::onward(&graph, onward.legs.iter().chain(&onward.rest)),
    ) && let Ok(mut s) = hub.state.lock()
        && hub.world_epoch.load(Ordering::Acquire) == epoch
    {
        s.onward = Some(check);
        s.path.onward = Some(onward);
        s.path_rev += 1;
        hub.changed.notify_all();
    }
}

/// A later stop of the route with items still to pick up right beside the
/// player on foot is walked to first ([`crate::navigate::NEARBY_M`]): one
/// behind a wall or on another floor never is, nor one about as far as
/// the route's next stop ([`crate::navigate::nearby_first`]). Only the
/// route's own item stops ([`crate::store::Store::detour_candidates`]):
/// never an item off the route, never a place, and none before the place
/// of a death or a stop the player put first. The route's order is kept.
fn nearby_stop(hub: &Hub, follower: &mut Follower, here: Here, now: f64) {
    use crate::navigate::{NEARBY_FLOOR_M, NEARBY_GAP_S, NEARBY_M, nearby_first, nearby_walk};
    if follower
        .nearby_checked
        .is_some_and(|t| now - t >= 0.0 && now - t < NEARBY_GAP_S)
    {
        return;
    }
    follower.nearby_checked = Some(now);
    let [x, y, h] = here.at;
    let Some((current, mut found, route_next)) = hub.with_store(|s| {
        (
            s.detour().cloned(),
            s.detour_candidates(),
            s.route_next_waypoint(),
        )
    }) else {
        return;
    };
    // The one taken stays until it is picked up or skipped (then it is no
    // candidate any more), another stop became the route's next one (then
    // it is none taken any more), or the player has clearly moved away.
    if let Some(taken) = &current
        && let Some((_, w)) = found.iter().find(|(r, w)| *r == taken.0 && w.id == taken.1)
        && w.map == here.map
        && w.dungeon.is_none()
    {
        let at = [w.x, w.y, w.h.filter(|_| here.have_height).unwrap_or(h)];
        let near = || {
            hub.graph(here.map).0.is_some_and(|g| {
                g.find(here.at, here.have_height, [w.x, w.y], w.h)
                    .is_ok_and(|f| nearby_walk(&f, h, at, NEARBY_M))
            })
        };
        if !follower.nearby.left(taken, at, here.at, near) {
            return;
        }
    }
    found.retain(|(_, w)| {
        here.have_height
            && w.map == here.map
            && w.dungeon.is_none()
            && w.h.is_some_and(|wh| (wh - h).abs() <= NEARBY_FLOOR_M)
            && (w.x - x).hypot(w.y - y) <= NEARBY_M
    });
    found.sort_by(|a, b| {
        let d = |w: &crate::store::Waypoint| (w.x - x).hypot(w.y - y);
        d(&a.1).total_cmp(&d(&b.1))
    });
    let graph = if found.is_empty() {
        None
    } else {
        hub.graph(here.map).0
    };
    let pick = graph.and_then(|g| {
        // The walk to the route's own next stop (finding 28): a detour
        // is at most half of it. None known (another map, a dungeon, no
        // way found): any short walk beside the player goes first.
        let next_m = route_next
            .filter(|w| w.map == here.map && w.dungeon.is_none())
            .and_then(|w| {
                // An enemy's drop is walked to on the ground near it.
                let stop = hub.stop_drop(&w);
                let to = stop.and_then(|d| d.goal(Some(&g), None, here));
                let to = to.map_or((w.x, w.y, w.h), |p| (p[0], p[1], Some(p[2])));
                g.find(here.at, true, [to.0, to.1], to.2).ok()
            })
            .map_or(f32::INFINITY, |f| f.length_m);
        found.iter().take(3).find_map(|(route, w)| {
            let to = [w.x, w.y, w.h?];
            let f = g.find(here.at, true, [w.x, w.y], w.h).ok()?;
            (nearby_walk(&f, h, to, NEARBY_M) && nearby_first(f.length_m, next_m))
                .then(|| (route.clone(), w.id, w.name.clone(), f.length_m))
        })
    });
    let next = pick.as_ref().map(|(r, id, _, _)| (r.clone(), *id));
    if let Some(taken) = &next
        && let Some((_, w)) = found.iter().find(|(_, w)| w.id == taken.1)
    {
        let at = [w.x, w.y, w.h.unwrap_or(h)];
        if current.as_ref() != Some(taken) {
            follower.nearby = Default::default();
        }
        follower.nearby.left(taken, at, here.at, || true);
    }
    if hub.with_store(|s| s.set_detour(next)) == Some(true) {
        hub.log(&match &pick {
            Some((_, id, name, m)) => {
                format!(
                    "nearby stop: waypoint {id} ({name}) {m:.0} m on foot, before the route's next"
                )
            }
            None => "nearby stop: none, the route's order again".into(),
        });
        hub.changed.notify_all();
    }
}

fn path_step(hub: &Hub, follower: &mut Follower, started: Instant) {
    #[cfg(feature = "live-fixes")]
    hub.check_live_fixes();
    if hub.take_world_state() {
        let generation = hub.graph_generation();
        let kept = hub.state.lock().ok().and_then(|s| {
            s.walk
                .as_ref()?
                .keep()
                .then(|| s.path.path.clone())
                .flatten()
                .filter(|p| p.found)
        });
        follower.resume(kept, generation);
        let s = hub.world_state();
        hub.log(&format!(
            "world state: ways opened or closed ({} of the gates' flags on, {} of their keys held); {}",
            s.flags.len(),
            s.items.len(),
            if follower.current().is_some() {"walk retained"} else {"checking path"}
        ));
        hub.note_world(&s);
    }
    // Fast travel, a death or another character: what lay beside the
    // player, and the area they looked in, are not where they are now.
    let load = hub.load_now();
    if load.is_none() || follower.load != load {
        if follower.load.is_some() {
            follower.looking.leave();
            if follower.met.forget() {
                follower.clear();
            }
            follower.nearby = Default::default();
            hub.with_store(|s| s.end_detour());
            hub.set_looking(None);
        }
        follower.load = load;
    }
    hub.check_walls();
    let epoch = hub.world_epoch.load(Ordering::Acquire);
    if epoch & 1 != 0 {
        follower.clear();
        return;
    }
    let here = hub.latest().as_ref().and_then(Here::of);
    if let Some(h) = here {
        nearby_stop(hub, follower, h, started.elapsed().as_secs_f64());
        // At the enemy that opens a door: on to where it has to be lured.
        let blocked = follower.current().and_then(|p| p.blocked.clone());
        if h.have_height && follower.met.step(&h, blocked.as_ref()) {
            follower.clear();
        }
    }
    let next = hub.with_store(|s| s.next_waypoint()).flatten();
    let drop = next.as_ref().and_then(|n| hub.stop_drop(&n.waypoint));
    let stop = next.as_ref().filter(|_| drop.is_some());
    follower
        .looking
        .follow(stop.map(|n| (n.route.as_str(), n.waypoint.id)));
    // In the area of an enemy's drop the player is told what to look for.
    // The way to it stays (the owner, 2026-12-29).
    let inside = match (&drop, here) {
        (Some(d), Some(h)) => {
            let path = hub.state.lock().ok().and_then(|s| s.path.path.clone());
            let n = stop.map(|n| (n.route.as_str(), n.waypoint.id));
            let path = path.filter(|p| Some((p.target.route.as_str(), p.target.waypoint)) == n);
            let now = started.elapsed().as_secs_f64();
            follower
                .looking
                .look(d, path.as_ref(), h, now, |to, limit| {
                    let g = hub.graph(h.map).0?;
                    g.walks_to(h.at, h.have_height, to, limit)
                })
        }
        // The position is being found anew: as it was.
        (Some(_), None) => follower.looking.stop().is_some(),
        _ => false,
    };
    let up = drop
        .as_ref()
        .zip(here)
        .filter(|_| inside)
        .and_then(|(d, h)| follower.looking.up(d, h));
    let looking = follower.looking.stop().cloned();
    if !inside || here.is_some() {
        hub.set_looking(looking.map(|(route, waypoint)| (route, waypoint, up)));
    }
    // The enemy became known on the way to its spot (the gates were read
    // late): its ground is looked for at once.
    if here.is_some()
        && !follower.looking.settled()
        && let Some(n) = stop
        && follower
            .current()
            .is_some_and(|p| p.target.route == n.route && p.target.waypoint == n.waypoint.id)
    {
        follower.clear();
    }
    let ground = |t: Target, p: Option<crate::paths::Point>| match p {
        Some([x, y, h]) => Target {
            x,
            y,
            h: Some(h),
            ..t
        },
        None => t,
    };
    let stop_target = hub.with_store(|s| Target::next(s)).flatten();
    let target = stop_target
        .clone()
        .map(|t| ground(t, follower.looking.goal()));
    // Do not snap a player midway up a shaft back to a departure node.
    if let Some(h) = here
        && hub.state.lock().is_ok_and(|s| {
            s.lift.as_ref().is_some_and(|(ride, w)| {
                // A flagged lift revokes the approach as it moves. A hand
                // ride keeps the whole route (including its page marks).
                (s.path.path.is_none() || ride.hand_note().is_some())
                    && w.valid()
                    && ride.aboard(h)
                    && Some(&ride.exit.target) == target.as_ref()
            })
        })
    {
        return;
    }
    let generation = hub.graph_generation();
    let now = started.elapsed().as_secs_f64();
    let drawing = || {
        let line = hub.state.lock().ok()?.drawing.clone()?;
        line.run(0..line.plan.points.len())
    };
    match follower.step_with_line(here, target.as_ref(), generation, now, drawing) {
        Step::Keep => {
            // Round a waypoint just reached: once passed, the way goes on.
            if follower.corner_step(here)
                && let Some(info) = follower.current()
                && let Ok(mut s) = hub.state.lock()
                && hub.world_epoch.load(Ordering::Acquire) == epoch
                && let Some(p) = s.path.path.as_mut().filter(|p| same_walk(p, info))
            {
                p.corner = info.corner;
                s.path_rev += 1;
                hub.changed.notify_all();
            }
            onward_step(hub, here.as_ref());
        }
        Step::Clear => {
            follower.clear();
            hub.publish_path(epoch, None, None);
        }
        Step::Find(here, target) => {
            let (graph, generation) = hub.graph(here.map);
            // The joined graphs only when they may be needed: the waypoint
            // on another map, or (decided in the search) not reached on
            // the player's own.
            let world = hub.world();
            // An enemy's drop: ground near it, chosen anew from here.
            let target = match (&drop, stop_target) {
                (Some(d), Some(t)) => {
                    let goal = d.goal(graph.as_deref(), world.as_deref(), here);
                    follower.looking.set_goal(goal);
                    ground(t, goal)
                }
                _ => target,
            };
            let was = follower
                .current()
                .map(|p| (p.target.clone(), p.found, p.reason));
            let seq_was = follower.current().map(|p| p.seq);
            // The waypoint just reached early: the way goes on round it
            // (stage 31), else the search from the player.
            let reached = hub.with_store(|s| s.just_reached()).flatten();
            let turned = follower
                .turn(
                    here,
                    &target,
                    reached,
                    graph.as_deref(),
                    world.as_deref(),
                    generation,
                )
                .cloned();
            let mut info = match turned {
                Some(info) => info,
                None => follower
                    .find(here, target, graph.as_deref(), world.as_deref(), generation)
                    .clone(),
            };
            // A way closed in the player's world: say what opens it.
            let (raw, mut state) = hub.raw_graph(here.map);
            state.met = follower.met.gates().to_vec();
            let all = || hub.world_all();
            crate::navigate::explain_ways(&mut info, raw.as_deref(), all, &here, &state);
            if let Some(raw) = &raw {
                crate::navigate::stop_at_wall(&mut info, raw, &here, &state);
            }
            crate::navigate::say_where(&mut info, raw.as_deref(), &here, &state);
            hub.set_path_counts(follower.searches, follower.kept_same);
            // In a jump or on ground the graph does not know the search
            // finds nothing: the line shown stays while the player is near
            // it, and the search goes on.
            if !info.found
                && let Some(mut kept) = hub.path_near(&info.target, &here)
            {
                if follower.keep_line(kept.seq) {
                    hub.log(&format!(
                        "path to waypoint {}: {} here, the last path stays",
                        info.target.waypoint,
                        info.reason.unwrap_or("none")
                    ));
                }
                let shown = kept.clone();
                crate::navigate::say_where(&mut kept, raw.as_deref(), &here, &state);
                follower.resume(Some(kept.clone()), generation);
                if kept != shown {
                    hub.publish_path(epoch, Some(kept), Some(here));
                }
                return;
            }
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
            follower.resume(Some(info.clone()), generation);
            hub.note_way(&info, &here);
            hub.publish_path(epoch, Some(info), Some(here));
            onward_step(hub, Some(&here));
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
                        let Some(slot) = Slot::take(&hub.served, MAX_CONNECTIONS) else {
                            turn_away(stream, &hub);
                            continue;
                        };
                        let hub = hub.clone();
                        let _ = std::thread::Builder::new().name("codex-conn".into()).spawn(
                            move || {
                                let _slot = slot;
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

/// One of a limited number of places, given back when it is dropped: at the
/// end of its thread, when that panics, and when it could not be started.
struct Slot(Arc<AtomicUsize>);

impl Slot {
    fn take(taken: &Arc<AtomicUsize>, most: usize) -> Option<Slot> {
        let slot = Slot(taken.clone());
        // Given back at once when there was none left.
        (taken.fetch_add(1, Ordering::SeqCst) < most).then_some(slot)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Answers a connection above [`MAX_CONNECTIONS`] with a 503 and closes it.
/// Called by the accept thread, so it never waits for the client.
fn turn_away(mut stream: TcpStream, hub: &Arc<Hub>) {
    const STATUS: &str = "503 Service Unavailable";
    const WHY: &str = "too many open connections; try again in a moment";
    let (now, last) = (now_ms(), hub.busy_logged.load(Ordering::SeqCst));
    if now.saturating_sub(last) > 60_000 {
        hub.busy_logged.store(now, Ordering::SeqCst);
        hub.log(&format!(
            "{MAX_CONNECTIONS} connections are open: more are refused"
        ));
    }
    let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
    match Slot::take(&hub.refusing, MAX_REFUSALS) {
        Some(slot) => {
            let _ = std::thread::Builder::new()
                .name("codex-busy".into())
                .spawn(move || {
                    let _slot = slot;
                    let _ = refuse_and_close(stream, STATUS, WHY);
                });
        }
        None => {
            // A new connection's send buffer is empty: this does not wait.
            let _ = respond_error(&mut stream, STATUS, WHY);
        }
    }
}

impl Accept {
    /// Closes the listening socket and waits until it is closed.
    fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = self.done.recv_timeout(Duration::from_secs(2));
    }
}

/// Connections that may wait to be accepted, as many as std asks for. Not
/// `SOMAXCONN`: windows-sys has the old Winsock's, 5, and Windows refuses
/// the rest at once. A browser opens more than that for the page alone.
#[cfg(windows)]
const BACKLOG: i32 = 128;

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
        SOCKADDR, SOCKADDR_IN, SOL_SOCKET, WSA_FLAG_NO_HANDLE_INHERIT, WSA_FLAG_OVERLAPPED,
        WSADATA, WSAGetLastError, WSASocketW, WSAStartup, bind, closesocket, listen, setsockopt,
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
        if listen(s, BACKLOG) != 0 {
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
    /// The request line and the headers are longer than [`MAX_HEAD`], or
    /// more than 100 headers.
    HeadTooLarge,
    /// A request line or header that is no text.
    Bad,
}

/// The most the request line and the headers may take together: they are
/// read before the pairing check, so they must not fill the game's memory.
const MAX_HEAD: u64 = 64 * 1024;

/// Reads from a client that may hang or send a byte now and then: until
/// `until`, and no longer than `pause` without anything.
struct Patient<'a> {
    stream: &'a TcpStream,
    until: Instant,
    pause: Duration,
}

impl Read for Patient<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left.min(self.pause)))?;
        self.stream.read(buf)
    }
}

fn read_request(stream: &TcpStream, time: Duration) -> Result<Request, ReadError> {
    let mut reader = BufReader::new(Patient {
        stream,
        until: Instant::now() + time,
        pause: REQUEST_PAUSE,
    });
    let mut left = MAX_HEAD;
    let mut next_line = |reader: &mut BufReader<Patient>, out: &mut String| {
        let n = match reader.by_ref().take(left).read_line(out) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => return Err(ReadError::Bad),
            Err(e) => return Err(ReadError::Io(e)),
        };
        left -= n as u64;
        if left == 0 {
            return Err(ReadError::HeadTooLarge);
        }
        Ok(n)
    };
    let mut line = String::new();
    next_line(&mut reader, &mut line)?;
    let mut parts = line.split_whitespace();
    let mut req = Request {
        method: parts.next().unwrap_or("").to_string(),
        path: parts.next().unwrap_or("").to_string(),
        ..Default::default()
    };
    let mut chunked = false;
    let mut ended = false;
    for _ in 0..100 {
        let mut header = String::new();
        if next_line(&mut reader, &mut header)? == 0 || header.trim().is_empty() {
            ended = true;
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
    if !ended {
        return Err(ReadError::HeadTooLarge);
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
    write_in_parts(stream, body, WRITE_TIME)
}

/// Writes `body`, giving the client `time` for each [`WRITE_PART`]: one that
/// does not read must not keep the connection and its thread for good, and
/// one on a slow line gets the whole of a large answer.
fn write_in_parts(stream: &mut TcpStream, body: &[u8], time: Duration) -> std::io::Result<()> {
    for mut part in body.chunks(WRITE_PART) {
        let until = Instant::now() + time;
        while !part.is_empty() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            stream.set_write_timeout(Some(left))?;
            match stream.write(part) {
                Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
                Ok(n) => part = &part[n..],
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

fn respond_json<T: Serialize>(stream: &mut TcpStream, status: &str, v: &T) -> std::io::Result<()> {
    let body = serde_json::to_string(v).unwrap_or_default();
    respond(stream, status, "application/json", &body)
}

fn respond_error(stream: &mut TcpStream, status: &str, message: &str) -> std::io::Result<()> {
    respond_json(stream, status, &serde_json::json!({ "error": message }))
}

/// Answers a request that was not read to its end and closes the
/// connection. What the sender still sends is read for a moment and
/// dropped (at most 64 KiB and a second), so the answer is not lost to a
/// reset.
fn refuse_and_close(mut stream: TcpStream, status: &str, message: &str) -> std::io::Result<()> {
    respond_error(&mut stream, status, message)?;
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let rest = Patient {
        stream: &stream,
        until: Instant::now() + Duration::from_secs(1),
        pause: Duration::from_millis(200),
    };
    let _ = std::io::copy(&mut rest.take(64 * 1024), &mut std::io::sink());
    Ok(())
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

fn handle_coop(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    #[derive(serde::Deserialize)]
    struct Change {
        share: bool,
    }
    match req.method.as_str() {
        "GET" => respond_json(stream, "200 OK", &hub.coop()),
        "PUT" => match serde_json::from_slice::<Change>(&req.body) {
            Ok(c) => match hub.set_coop_share(c.share) {
                Ok(()) => respond_json(stream, "200 OK", &hub.coop()),
                Err(e) => respond_error(stream, "400 Bad Request", &e),
            },
            Err(e) => respond_error(stream, "400 Bad Request", &format!("bad settings: {e}")),
        },
        _ => respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            "method not allowed\n",
        ),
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
        "/api/logbook/ways" if req.method == "GET" => {
            let mut ways = hub.with_logbook(|r| r.ways(0)).unwrap_or_default();
            ways.retain(|w| w["way"].is_object());
            let over = ways.len().saturating_sub(SHOWN_WAYS);
            ways.drain(..over);
            respond_json(stream, "200 OK", &serde_json::json!({ "ways": ways }))
        }
        // The recorded point nearest to a place, with its height.
        "/api/logbook/walk" if req.method == "GET" => {
            let number = |k: &str| {
                arg(k)
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| v.is_finite())
            };
            let (Some(map), Some(x), Some(y), Some(r)) = (
                arg("map").and_then(MapName::parse),
                number("x"),
                number("y"),
                number("r"),
            ) else {
                return respond_error(stream, "400 Bad Request", "map, x, y and r are needed");
            };
            let pieces = hub.with_logbook(|l| l.walk(map, 0)).unwrap_or_default();
            let near = (pieces.iter().flatten())
                .map(|p| ((p.at[0] - x).hypot(p.at[1] - y), p))
                .filter(|(d, _)| *d <= r.max(WALK_NEAR_M))
                // The later one of two walks over the same spot.
                .min_by(|a, b| (a.0.round().total_cmp(&b.0.round())).then(b.1.t.cmp(&a.1.t)));
            let point =
                near.map(|(_, p)| serde_json::json!([p.t, p.at[0], p.at[1], p.at[2], p.marks]));
            respond_json(stream, "200 OK", &serde_json::json!({ "point": point }))
        }
        "/api/logbook/record" if matches!(req.method.as_str(), "GET" | "POST") => {
            // The last hours; none given: all of it.
            let since = match arg("hours").map(str::parse::<u32>) {
                None => 0,
                Some(Ok(h)) => now_ms().saturating_sub(u64::from(h) * 3_600_000),
                Some(Err(_)) => return respond_error(stream, "400 Bad Request", "hours: a number"),
            };
            let made = hub
                .with_logbook(|r| r.record(since, crate::profile::VERSION))
                .flatten();
            let Some(text) = made else {
                return respond_error(stream, "404 Not Found", "nothing was recorded in that time");
            };
            if req.method == "GET" {
                return respond(stream, "200 OK", "application/json", &text);
            }
            let Some(src) = hub.report.get() else {
                return respond_error(stream, "404 Not Found", "no place to save it");
            };
            match crate::report::save_walk(src, now_ms(), &text) {
                Ok(file) => respond_json(
                    stream,
                    "200 OK",
                    &serde_json::json!({ "file": file, "version": crate::profile::VERSION }),
                ),
                Err(e) => respond_error(
                    stream,
                    "500 Internal Server Error",
                    &format!("the walk could not be saved: {e}"),
                ),
            }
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
        | "/api/logbook/walk"
        | "/api/logbook/ways"
        | "/api/logbook/record"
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
    stream.set_write_timeout(Some(WRITE_TIME))?;
    let req = match read_request(&stream, REQUEST_TIME) {
        Ok(req) => req,
        Err(ReadError::Io(e)) => return Err(e),
        Err(ReadError::TooLarge) => {
            return respond_error(&mut stream, "413 Content Too Large", "request too large");
        }
        Err(ReadError::BadLength) => {
            return respond_error(&mut stream, "411 Length Required", "Content-Length needed");
        }
        Err(ReadError::HeadTooLarge) => {
            return refuse_and_close(
                stream,
                "431 Request Header Fields Too Large",
                "request line or headers too large",
            );
        }
        Err(ReadError::Bad) => {
            return refuse_and_close(stream, "400 Bad Request", "not an HTTP request");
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
    if path == "/api/report" {
        // The log is the PC's: not for phones and tablets.
        if who != Who::Pc {
            return respond_error(
                &mut stream,
                "403 Forbidden",
                "a report is made on the PC only",
            );
        }
        return handle_report(&mut stream, hub, req);
    }
    if path == "/api/walls" {
        return walls::handle(&mut stream, hub, req);
    }
    if path == "/api/guide" {
        return handle_guide(&mut stream, hub, req);
    }
    if path == "/api/coop/more" && req.method == "GET" {
        let key = (query.split('&')).find_map(|kv| kv.strip_prefix("key=")?.parse().ok());
        return match key.and_then(|k| hub.coop_more(k)) {
            Some(more) => respond_json(&mut stream, "200 OK", &more),
            None => respond_error(&mut stream, "404 Not Found", "no such partner"),
        };
    }
    if path == "/api/coop/together" && req.method == "POST" {
        #[derive(serde::Deserialize)]
        struct Ask {
            key: u32,
            on: Option<bool>,
            undo: Option<u32>,
        }
        return match serde_json::from_slice::<Ask>(&req.body) {
            Ok(a) => match hub.coop_together(a.key, a.on, a.undo) {
                Ok(()) => respond_json(&mut stream, "200 OK", &hub.coop()),
                Err(e) => respond_error(&mut stream, "409 Conflict", &e),
            },
            Err(e) => respond_error(&mut stream, "400 Bad Request", &format!("bad request: {e}")),
        };
    }
    if path == "/api/coop" {
        return handle_coop(&mut stream, hub, req);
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
    if path == "/api/logbook/record" && who != Who::Pc {
        return respond_error(
            &mut stream,
            "403 Forbidden",
            "a walk is saved on the PC only",
        );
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
        "/api/items/gates" => respond_json(&mut stream, "200 OK", &hub.item_gate_state()),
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

fn world_changed(stream: &mut TcpStream) -> std::io::Result<()> {
    respond_error(
        stream,
        "409 Conflict",
        "Waiting for the current world state. Try again once paths are ready.",
    )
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
    let Some(mut points) = arg("points")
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
    let epoch = hub.world_epoch.load(Ordering::Acquire);
    if !epoch.is_multiple_of(2) {
        return world_changed(stream);
    }
    let world = hub.world();
    let stops: Vec<crate::order::Stop> = points
        .iter()
        .map(|p| crate::order::Stop {
            map: p.map,
            x: p.at[0],
            y: p.at[1],
            h: p.h,
            dungeon: p.dungeon.map(String::from),
        })
        .collect();
    let ground = hub.settle_drops(&mut |m| hub.graph(m).0, None, &stops);
    for (p, s) in points.iter_mut().zip(ground) {
        (p.at, p.h) = ([s.x, s.y], s.h);
    }
    let legs = crate::navigate::plan(&mut |m| hub.graph(m).0, world.as_deref(), &points);
    if hub.world_epoch.load(Ordering::Acquire) != epoch {
        return world_changed(stream);
    }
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
    points: Vec<OrderPoint>,
    /// Plan with travel between lit Sites of Grace (stage 60; the page's
    /// Route setting). Absent: on foot only, as before.
    #[serde(default)]
    travel: bool,
    /// The first this many points stay first (the place of the last
    /// death).
    #[serde(default)]
    keep_first: usize,
    /// With this, no order: where this point goes among `points` (the
    /// waypoints still ahead, in their order) to add the least walking
    /// (with `travel`, the least walking and travel, stage 62).
    #[serde(default)]
    insert: Option<OrderPoint>,
}

/// A point to order: a stop, and the lit flag of the Site of Grace it
/// stands at, if any (stage 60).
#[derive(Clone, serde::Deserialize)]
struct OrderPoint {
    #[serde(flatten)]
    stop: crate::order::Stop,
    #[serde(default)]
    grace: Option<u32>,
}

/// Travel for an order (stage 60): the graces lit in the save (live flags,
/// places from `places.json`; a small dungeon's graces are not targets),
/// the graces among `points` (lit once the tour reaches them), the small
/// dungeons whose boss is alive, those whose living bosses are all among
/// `points` (stage 62: a point on a boss is one at the boss's spot in its
/// dungeon, as the page puts it there) and whether the game refuses
/// travel now.
fn order_warps(hub: &Hub, points: &[OrderPoint], from_player: bool) -> crate::order::Warps {
    use crate::order::{WarpGrace, Warps, is_small_dungeon};
    let mut w = Warps::default();
    let picked = hub.picked();
    let (Some(picked), Some(list)) = (picked, hub.places().list) else {
        return w;
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&list) else {
        return w;
    };
    let lit = |f: u64| u32::try_from(f).is_ok_and(|f| picked.binary_search(&f).is_ok());
    let places = v["places"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut alive: Vec<String> = Vec::new();
    // Per small dungeon with a living boss: the points on its living
    // bosses, None once one of them is not a point.
    type BossGroups = Vec<Vec<usize>>;
    let mut beaten: Vec<(String, Option<BossGroups>)> = Vec::new();
    for p in places {
        let flag = p["flags"][0].as_u64().unwrap_or(0);
        let dungeon = p["dungeon"].as_str();
        match p["kind"].as_str() {
            Some("boss") => {
                if let Some(d) = dungeon
                    && is_small_dungeon(d)
                    && flag != 0
                    && !lit(flag)
                {
                    if !alive.iter().any(|a| a == d) {
                        alive.push(d.to_string());
                    }
                    let on = boss_points(p, d, points).map(|group| vec![group]);
                    match beaten.iter_mut().find(|(b, _)| b == d) {
                        Some((_, at)) => {
                            *at = at.take().zip(on).map(|(mut a, b)| {
                                a.extend(b);
                                a
                            });
                        }
                        None => beaten.push((d.to_string(), on)),
                    }
                }
            }
            Some("grace") => {
                let Some(id) = p["id"]
                    .as_str()
                    .and_then(|i| i.strip_prefix('g'))
                    .and_then(|i| i.parse::<u32>().ok())
                else {
                    continue;
                };
                let at = points
                    .iter()
                    .position(|q| q.grace.is_some_and(|g| u64::from(g) == flag));
                if flag == 0 {
                    continue;
                }
                let lit_at = if lit(flag) {
                    None
                } else if at.is_some() {
                    at
                } else {
                    continue;
                };
                // A grace inside a dungeon (a small one too, its boss
                // alive or not: the game travels there, stage 62) stands
                // at its spot in there, `inner`; none known: left out.
                let (x, y, h) = if dungeon.is_some() {
                    let i = &p["inner"];
                    (i[0].as_f64(), i[1].as_f64(), i[2].as_f64())
                } else {
                    (p["x"].as_f64(), p["y"].as_f64(), p["h"].as_f64())
                };
                let (Some(x), Some(y), Ok(map)) = (x, y, serde_json::from_value(p["map"].clone()))
                else {
                    continue;
                };
                w.graces.push(WarpGrace {
                    id,
                    map,
                    x: x as f32,
                    y: y as f32,
                    h: h.map(|h| h as f32),
                    lit_at,
                });
            }
            _ => {}
        }
    }
    w.boss_alive = alive;
    w.beaten_at = beaten
        .into_iter()
        .flat_map(|(d, groups)| {
            groups
                .unwrap_or_default()
                .into_iter()
                .map(move |at| (d.clone(), at))
        })
        .collect();
    if from_player {
        w.start_no_travel = hub
            .travel
            .lock()
            .ok()
            .and_then(|t| t.now.as_ref().map(|n| n.refusal.is_some()))
            .unwrap_or(false);
    }
    w
}

/// The points standing on the boss place `p` of the small dungeon `d`:
/// in `d`, on the boss's map, at its spot in there (`inner`, which the
/// page copies into a waypoint put on the boss). None when there is none.
fn boss_points(p: &serde_json::Value, d: &str, points: &[OrderPoint]) -> Option<Vec<usize>> {
    /// How near a point is to the boss's spot to stand on it (map pixels):
    /// the page copies the spot, so only rounding is allowed for.
    const ON_BOSS_PX: f32 = 0.5;
    let (Some(x), Some(y)) = (p["inner"][0].as_f64(), p["inner"][1].as_f64()) else {
        return None;
    };
    let map: crate::order::Stop = serde_json::from_value(serde_json::json!({
        "map": p["map"], "x": x, "y": y
    }))
    .ok()?;
    let on: Vec<usize> = points
        .iter()
        .enumerate()
        .filter(|(_, q)| {
            let s = &q.stop;
            s.dungeon.as_deref() == Some(d)
                && s.map == map.map
                && (s.x - map.x).abs() <= ON_BOSS_PX
                && (s.y - map.y).abs() <= ON_BOSS_PX
        })
        .map(|(i, _)| i)
        .collect();
    (!on.is_empty()).then_some(on)
}

/// The world with everything open, and what the bosses and key items among
/// `stops` open once the route reached them (stage 71).
fn order_plan(
    hub: &Hub,
    planner: &crate::plan::Planner,
    now: &crate::ways::WorldState,
    stops: &[crate::order::Stop],
) -> (crate::ways::WorldState, Vec<crate::order::Unlock>) {
    use crate::plan::{BossStops, KeyStops, stops_at};
    let list = hub
        .places()
        .list
        .and_then(|l| serde_json::from_slice::<serde_json::Value>(&l).ok());
    let bosses: Vec<BossStops> = list
        .as_ref()
        .and_then(|v| v["places"].as_array())
        .into_iter()
        .flatten()
        .filter(|p| p["kind"] == "boss")
        .filter_map(|p| {
            let i = &p["inner"];
            let at = if i.is_array() {
                [&i[0], &i[1], &i[2]]
            } else {
                [&p["x"], &p["y"], &p["h"]]
            };
            let at = [at[0].as_f64()?, at[1].as_f64()?, at[2].as_f64()?].map(|v| v as f32);
            let map = serde_json::from_value(p["map"].clone()).ok()?;
            Some(BossStops {
                map,
                at,
                stops: stops_at(stops, map, at),
            })
        })
        .collect();
    let mut keys: Vec<KeyStops> = Vec::new();
    if let Some(items) = hub.item_stops() {
        for (i, s) in stops.iter().enumerate() {
            let Some(h) = s.h else { continue };
            for item in items.goods_at(s.map, [s.x, s.y, h]) {
                match keys.iter_mut().find(|k| k.item == item) {
                    Some(k) => k.stops.push(i),
                    None => keys.push(KeyStops {
                        item,
                        stops: vec![i],
                    }),
                }
            }
        }
        keys.sort_by_key(|k| k.item);
    }
    (planner.all(now), planner.unlocks(now, &bosses, &keys))
}

/// `POST /api/path/order`: the best order of many points over the
/// walking graphs, with the walking lengths (stage 53); or, with
/// `insert`, where one new waypoint goes ([`crate::order`]).
fn order_paths(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    use crate::order::{MAX_INSERT_POINTS, MAX_ORDER_POINTS, Stop};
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
    let stops: Vec<Stop> = r.points.iter().map(|p| p.stop.clone()).collect();
    if !stops
        .iter()
        .chain(r.insert.iter().map(|p| &p.stop))
        .all(Stop::valid)
    {
        return respond_error(
            stream,
            "400 Bad Request",
            "a point is not x, y (h, map, dungeon)",
        );
    }
    let (from, kind, start_point) = match &r.from {
        None | Some(serde_json::Value::Null) => (None, "none", None),
        Some(serde_json::Value::String(s)) if s == "player" => (
            hub.latest().as_ref().and_then(crate::navigate::Here::of),
            "player",
            None,
        ),
        Some(v) => match serde_json::from_value::<Stop>(v.clone()) {
            Ok(p) if p.valid() => (
                Some(crate::navigate::Here {
                    map: p.map,
                    at: [p.x, p.y, p.h.unwrap_or(0.0)],
                    have_height: p.h.is_some(),
                }),
                "point",
                Some(p),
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
    let epoch = hub.world_epoch.load(Ordering::Acquire);
    if !epoch.is_multiple_of(2) {
        return world_changed(stream);
    }
    // The guide's own graphs, as the live world leaves them: a leg counts
    // the way the guide walks now. For the legs it has none for, the world
    // as the player can make it: what they can open, call or ride on the
    // way counts as a way (stage 71).
    let maps: Vec<MapName> = stops
        .iter()
        .chain(r.insert.iter().map(|p| &p.stop))
        .map(|s| s.map)
        .chain(from.map(|h| h.map))
        .collect();
    let live = hub.world_state();
    let planner = hub.planner(&maps);
    let now = planner.as_ref().map(|p| p.now(&live)).unwrap_or_default();
    let world = hub.world();
    let mut graph = |m| hub.graph(m).0;
    // Walked to: an enemy's drop on the ground near it, the rest as given.
    // What lies on a stop is still looked up at its own spot.
    let mut ground: Vec<Stop> = stops.clone();
    ground.extend(r.insert.iter().map(|p| p.stop.clone()));
    let mut ground = hub.settle_drops(&mut graph, from.as_ref(), &ground);
    let new_ground = ground.split_off(stops.len()).pop();
    // Add all and offline Best order may start at a waypoint. Preserve
    // its dungeon even though the walking graph only needs a position.
    let mut warps = if !r.travel {
        Default::default()
    } else if let Some(new) = &r.insert {
        let mut all = r.points.clone();
        all.push(new.clone());
        order_warps(hub, &all, kind == "player")
    } else {
        order_warps(hub, &r.points, kind == "player")
    };
    if let Some(p) = start_point {
        warps.start_no_travel = crate::order::boss_alive_refuses(&p, &warps)
            || crate::order::no_travel_at(&p, warps.no_travel).is_some();
    }
    match &new_ground {
        Some(new) => {
            let fill = planner.as_ref().filter(|_| now.known);
            let fill = fill.map(|p| p.world_in(&now));
            let mut out = crate::order::insert_with(
                &mut graph,
                world.as_deref(),
                fill.as_deref(),
                from,
                &ground,
                r.keep_first,
                new,
                &warps,
            );
            if out.from == "player" {
                out.from = kind;
            }
            if hub.world_epoch.load(Ordering::Acquire) != epoch {
                return world_changed(stream);
            }
            respond_json(stream, "200 OK", &out)
        }
        None => {
            let plan = planner.as_ref().map(|p| order_plan(hub, p, &now, &stops));
            let in_state = |s: &crate::ways::WorldState| planner.as_ref().map(|p| p.world_in(s));
            let plan = plan.map(|(all, unlocks)| crate::order::Plan {
                world_in: &in_state,
                live: live.clone(),
                now: now.clone(),
                all,
                unlocks,
            });
            let table = crate::order::table_planned(
                &mut graph,
                world.as_deref(),
                from,
                &ground,
                &warps,
                plan.as_ref(),
            );
            let budget = crate::order::solve_budget(ground.len());
            let (mut out, walk) =
                crate::order::compare_orders(table, kind, &ground, r.keep_first, budget);
            // The points behind a way closed in the player's world: what
            // opens it (stage 57).
            let mut raw = |m| hub.raw_graph(m).0;
            crate::order::explain_closed(&mut out, &mut raw, from, &ground, &now);
            if hub.world_epoch.load(Ordering::Acquire) != epoch {
                return world_changed(stream);
            }
            let mut v = serde_json::to_value(&out).unwrap_or_default();
            if let Some(w) = &walk {
                v["walk_only_m"] = serde_json::json!(w.length_m);
                v["walk_only_unknown"] = serde_json::json!(w.unknown_legs);
                // What a travel counts as in the lengths (the page says so).
                v["travel_m"] = serde_json::json!(crate::order::WARP_M);
            }
            respond_json(stream, "200 OK", &v)
        }
    }
}

/// `GET /api/session`: who the server takes the asker for, and the
/// running mod's version (null for a stranger). Carries no data; a paired
/// device's cookie is renewed (browsers keep cookies 400 days at most).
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
        "version": (*who != Who::Stranger).then_some(crate::profile::VERSION),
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
/// "overworld 1923, 4933, height 435, block …; next waypoint: …".
fn report_place(position: &serde_json::Value, next: Option<&str>) -> String {
    let n = |v: &serde_json::Value| v.as_f64().map(|v| v.round());
    let map = &position["map"];
    let mut out = match (map["name"].as_str(), n(&map["x"]), n(&map["y"])) {
        (Some(name), Some(x), Some(y)) => format!("{name} {x}, {y}"),
        _ => "no live position".into(),
    };
    if let Some(block) = position["block"].as_str() {
        out += &format!(", {block}");
    }
    if let Some(next) = next {
        out += &format!("; next waypoint: {next}");
    }
    out
}

/// `GET /api/report` makes the report and shows it; `POST` with a `note`
/// saves the one last shown, as it was shown. Nothing is sent anywhere.
fn handle_report(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    #[derive(serde::Deserialize, Default)]
    #[serde(default)]
    struct Save {
        note: String,
    }
    match req.method.as_str() {
        "GET" => match hub.make_report() {
            Some((text, place)) => respond_json(
                stream,
                "200 OK",
                &serde_json::json!({ "text": text, "place": place, "version": crate::profile::VERSION }),
            ),
            None => respond_error(stream, "404 Not Found", "no report here"),
        },
        "POST" => {
            let save: Save = match serde_json::from_slice(&req.body) {
                Ok(s) => s,
                Err(e) => {
                    return respond_error(stream, "400 Bad Request", &format!("bad request: {e}"));
                }
            };
            let text = hub.reported.lock().ok().and_then(|r| r.clone());
            let (Some(src), Some(text)) = (hub.report.get(), text) else {
                return respond_error(stream, "404 Not Found", "no report was made yet");
            };
            let note = crate::report::note(&save.note);
            let text = if note.is_empty() {
                text
            } else {
                format!("What happened: {note}\n\n{text}")
            };
            match crate::report::save(src, now_ms(), &text) {
                Ok(file) => respond_json(stream, "200 OK", &serde_json::json!({ "file": file })),
                Err(e) => respond_error(
                    stream,
                    "500 Internal Server Error",
                    &format!("the report could not be saved: {e}"),
                ),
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

fn handle_guide(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    match req.method.as_str() {
        "GET" => respond_json(stream, "200 OK", &hub.guide_view()),
        "PUT" => {
            // A page left open across an update cannot send this setting.
            let settings: GuideSettings =
                match serde_json::from_slice::<serde_json::Value>(&req.body).and_then(|mut body| {
                    if let Some(fields) = body.as_object_mut() {
                        let saved = hub.guide_settings();
                        fields.entry("height_m").or_insert(saved.height_m.into());
                        fields
                            .entry("path_ahead_m")
                            .or_insert(saved.path_ahead_m.into());
                    }
                    serde_json::from_value(body)
                }) {
                    Ok(s) => s,
                    Err(e) => {
                        return respond_error(
                            stream,
                            "400 Bad Request",
                            &format!("bad settings: {e}"),
                        );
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
    let items = hub.item_stops();
    let result = hub.with_store(|s| -> Result<Reply, StoreError> {
        match (method, segs.as_slice()) {
            ("GET", ["api", "data"]) => Ok(Reply::Json(to_json(&s.view()))),
            ("POST", ["api", "routes"]) => {
                let mut new: NewRoute = parse(&req.body)?;
                // A route file of an older version.
                for w in &mut new.waypoints {
                    if let Some([x, y]) = items.as_ref().and_then(|i| i.moved(w)) {
                        (w.x, w.y) = (x, y);
                    }
                }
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
    let (mut gates, mut picked) = hub.item_gate_view();
    if let Some(all) = &picked {
        write_event(
            &mut stream,
            "picked",
            &serde_json::json!({ "all": &all[..] }),
        )?;
    }
    write_event(&mut stream, "gates", &gates)?;
    write_path(&mut stream, hub)?;
    let (view, mut explored_gen, mut explored_seen) = hub.explored_view();
    let mut explored_recording = view.recording;
    write_event(&mut stream, "explored", &serde_json::json!({ "all": view }))?;
    write_event(&mut stream, "logbook", &hub.logbook_view())?;
    write_event(&mut stream, "coop", &hub.coop())?;
    loop {
        match hub.wait_change(seq, revs, KEEPALIVE) {
            Some(change) => {
                if let Some(rev) = change.coop_rev {
                    revs.coop = rev;
                    write_event(&mut stream, "coop", &hub.coop())?;
                }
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
                }
                // The gates speak of the picked-up flags sent before them,
                // and of the route followed: before its change is told.
                if change.items_rev.is_some() || change.data_rev.is_some() {
                    let (closed, now) = hub.item_gate_view();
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
                    if closed != gates {
                        write_event(&mut stream, "gates", &closed)?;
                        gates = closed;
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
                // A small event, not a comment: the page sees it and knows
                // the stream is alive (an older page ignores it).
                stream.write_all(b"event: ping\ndata: {}\n\n")?;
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

    /// An item list that says where the older ones had an item wrongly:
    /// the stops put on that item move with it, wherever the list or the
    /// route comes first; nothing else of a route changes.
    #[test]
    fn a_stop_moves_with_an_item_that_stood_wrong() {
        let list = || {
            let list = serde_json::json!({"entries": [{
                "flag": 1042377070, "source": "treasure",
                "items": [{"name": "Lordsworn's Greatsword", "id": 1, "t": 2}],
                "places": [{"map": "overworld", "x": 3755.2, "y": 6936.4, "h": 105.8,
                    "was": [3883.2, 6808.4]}]
            }]});
            Some(Arc::new(serde_json::to_vec(&list).unwrap()))
        };
        let ready = || ItemsStatus {
            state: ItemsState::Ready,
            ..Default::default()
        };
        let route = || -> crate::store::NewRoute {
            serde_json::from_value(serde_json::json!({"name": "walk", "waypoints": [
                {"id": 1, "name": "Church of Elleh", "x": 3700.0, "y": 7000.0},
                {"id": 2, "name": "Lordsworn's Greatsword", "x": 3883.2, "y": 6808.4,
                    "h": 105.8, "items": [1042377070], "note": "by the carriage"},
                // As 0.5.6 wrote them, without a flag: known by the item's
                // name, and one the player renamed, which stays.
                {"id": 3, "name": "Lordsworn's Greatsword", "x": 3883.2, "y": 6808.4,
                    "h": 105.8, "note": "or this one"},
                {"id": 4, "name": "the carriage", "x": 3883.2, "y": 6808.4, "h": 105.8}
            ]}))
            .unwrap()
        };
        let name = "moved-item-stops";
        let mut stored = store(name);
        let before = stored.create_route(&route()).unwrap();
        stored.set_active(Some(&before.id)).unwrap();
        assert!(stored.reach_next(&before.id, 1, 5));
        let before = stored.route(&before.id).unwrap();
        let hub = Hub::new();
        hub.attach_store(stored);
        hub.set_items(ready(), list());
        let after = hub.with_store(|s| s.route(&before.id)).flatten().unwrap();
        assert_ne!(after.rev, before.rev, "an open page reads it anew");
        let mut want = before.waypoints.clone();
        for w in &mut want[1..3] {
            (w.x, w.y) = (3755.2, 6936.4);
        }
        assert_eq!(after.waypoints, want);
        assert_eq!(
            serde_json::to_value(&after.progress).unwrap(),
            serde_json::to_value(&before.progress).unwrap()
        );
        // Once is enough.
        hub.set_items(ready(), list());
        let again = hub.with_store(|s| s.route(&before.id)).flatten().unwrap();
        assert_eq!(again.rev, after.rev);
        // The list first, then the routes.
        let mut stored = store("moved-item-stops-later");
        let id = stored.create_route(&route()).unwrap().id;
        let hub = Hub::new();
        hub.set_items(ready(), list());
        hub.attach_store(stored);
        let after = hub.with_store(|s| s.route(&id)).flatten().unwrap();
        assert_eq!(
            after.waypoints.iter().map(|w| w.x).collect::<Vec<_>>(),
            [3700.0, 3755.2, 3755.2, 3883.2]
        );
        // A route file from an older version.
        let addr = start("127.0.0.1:0", hub, ASSETS).unwrap();
        let file = r#"{"name":"theirs","waypoints":[{"name":"Lordsworn's Greatsword",
            "x":3883.2,"y":6808.4,"h":105.8}]}"#;
        let (st, r) = call(addr, "POST", "/api/routes", file);
        assert_eq!(st, 201, "{r}");
        let x = r["waypoints"][0]["x"].as_f64().unwrap();
        assert!((x - 3755.2).abs() < 0.01, "{r}");
    }

    fn live_walk(name: &str, dir: PathBuf, points: serde_json::Value) -> Arc<Hub> {
        let hub = Hub::new();
        let mut store = store(name);
        let route = store
            .create_route(
                &serde_json::from_value(serde_json::json!({
                    "name":"walk","waypoints":points
                }))
                .unwrap(),
            )
            .unwrap();
        store.set_active(Some(&route.id)).unwrap();
        hub.attach_store(store);
        hub.set_live_paths(
            PathsStatus {
                state: MapState::Ready,
                maps: vec![MapName::Overworld],
                ..Default::default()
            },
            dir,
        );
        hub
    }

    fn walking_at([x, y, h]: crate::paths::Point) -> Position {
        let mut p = on_overworld(x, y);
        p.frame = "m60_42_36_00".into();
        p.global = Some(crate::coords::px_to_global(MapName::Overworld, [x, y], h));
        p
    }

    fn check_line(hub: &Hub, p: &Position) -> Arc<GuideTarget> {
        let t = hub.guide_frame().unwrap().target.expect("visible target");
        let player = hub
            .guide
            .lock()
            .unwrap()
            .mapper
            .to_local(
                crate::coords::BlockId::parse(&p.frame).unwrap(),
                &p.global.unwrap(),
            )
            .unwrap();
        let (line, ground) = crate::grace::way_points(&t, player).expect("visible walk");
        assert!(ground && line.len() > 1);
        t
    }

    /// A place only a sending gate leads to: the light stands at the gate with
    /// what it takes, travel goes to the grace beside it, and neither is said
    /// to a player who is in there already.
    #[test]
    fn a_place_behind_a_gate_is_led_to_by_its_gate() {
        let dir = path_graph_dir("beyond/paths");
        let mut b = crate::paths::GraphBuilder::default();
        let n: Vec<u32> = (0..=20)
            .map(|i| b.add_node([1343.8 + 10. * i as f32, 4567.2, 359.]))
            .collect();
        n.windows(2).for_each(|w| b.add_two_way(w[0], w[1]));
        let g = b.finish(MapName::Overworld);
        std::fs::write(dir.join("overworld.bin"), g.to_bytes()).unwrap();
        let hub = live_walk(
            "beyond-store",
            dir,
            serde_json::json!([{"x":2775.6,"y":6649.8,"h":322.9}]),
        );
        // What "Add all" and the Best order ask, from the ground before it.
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let left_out = || {
            let stops = serde_json::json!({
                "from": {"map":"overworld","x":1443.8,"y":4567.2,"h":359.0},
                "points": [{"x":2775.6,"y":6649.8,"h":322.9},
                    {"x":1503.8,"y":4567.2,"h":359.0}, {"x":2847.1,"y":6600.3,"h":313.7}],
            });
            let (code, o) = call(addr, "POST", "/api/path/order", &stops.to_string());
            assert_eq!(code, 200, "{o}");
            o["unreachable"].as_array().unwrap().clone()
        };
        let mut f = Follower::default();
        let mut step = |keys: u32, at| {
            let watch = hub.gate_watch().unwrap();
            let mut state = crate::ways::WorldState::observed();
            state.count_item(8186, keys);
            hub.observe_world(&watch, state);
            hub.publish(walking_at(at));
            path_step(&hub, &mut f, Instant::now());
            hub.update_guide(&walking_at(at));
            let target = hub.guide_frame().unwrap().target.unwrap();
            let path = hub.state.lock().unwrap().path.path.clone().unwrap();
            (target, path)
        };
        let gate = [1543.9, 4567.8];
        let before = [1443.8, 4567.2, 359.];
        let (t, p) = step(0, before);
        assert_eq!((t.px, t.path.is_some()), (gate, true));
        assert_eq!(p.blocked.unwrap().says, "Needs an Imbued Sword Key");
        let shut = left_out();
        assert_eq!(shut.len(), 2);
        for u in &shut {
            assert_eq!(u["reason"], "closed", "{u}");
            assert_eq!(u["closed"]["says"], "Needs an Imbued Sword Key", "{u}");
        }
        let (t, p) = step(1, before);
        assert!(left_out().is_empty());
        assert!(t.via_connection && t.path.is_some() && p.blocked.is_none());
        assert_eq!(t.px, gate);

        let grace = |id, x| Grace {
            id,
            map: MapName::Overworld,
            x,
            y: 4567.2,
            h: Some(359.),
            name: None,
            text_id: 0,
            discovered: true,
        };
        let graces = Arc::new(vec![grace(1, 1343.8), grace(2, 1513.8)]);
        let w = (hub
            .with_store(|s| s.route(&p.target.route))
            .flatten()
            .unwrap())
        .waypoints[0]
            .clone();
        let travel = |at| {
            let here = Here {
                map: MapName::Overworld,
                at,
                have_height: true,
            };
            let from = Some([at[0], at[1]]);
            TravelSearch::default().distances(&hub, &w, &graces, 0., Some(here), from, None, true)
        };
        assert_eq!(travel(before).best.unwrap().grace, 2);
        let inside = [2847.1, 6600.3, 313.7];
        assert_eq!(travel(inside).best, None);
        let (t, p) = step(1, inside);
        assert!(!p.found && p.via.is_empty() && t.path.is_none());
        assert_eq!(t.px, [2775.6, 6649.8]);
    }

    #[test]
    fn automatic_wall_needs_static_confirmation_then_reopens_off_route() {
        use crate::walls::{Check, Evidence, Sweep};
        let dir = path_graph_dir("wall-auto/paths");
        let _ = std::fs::remove_file(dir.parent().unwrap().join("walls.json"));
        let hub = live_walk(
            "wall-auto-store",
            dir,
            serde_json::json!([{"x":1040,"y":1000,"h":5}]),
        );
        let watch = hub.gate_watch().unwrap();
        hub.observe_world(&watch, crate::ways::WorldState::observed());
        hub.publish(walking_at([1000., 1000., 5.]));
        let mut f = Follower::default();
        let t = Instant::now();
        path_step(&hub, &mut f, t);
        let (tx, rx) = mpsc::channel();
        hub.set_wall_verifier(move |_, _| {
            tx.send(true).unwrap();
            crate::walls::Backing::Fixed
        });
        let report = |c: Check| {
            let reading = Sweep::measure(c.link, |a, b| {
                if a[2] != b[2] {
                    Some([a[0], a[1], if (a[1] - 1000.).abs() < 3.5 { 5. } else { 3. }])
                } else if c.reopen.is_none() && a[0] <= 1004. && b[0] >= 1004. {
                    Some([1004., a[1], a[2]])
                } else {
                    None
                }
            });
            assert_eq!(
                reading,
                if c.reopen.is_none() {
                    Evidence::Wall
                } else {
                    Evidence::Free
                }
            );
            assert!(hub.try_wall_result(c, crate::coords::BlockId::NONE, reading));
        };
        let tick = |ms| hub.check_walls_at(t + Duration::from_millis(ms));
        tick(0);
        let first = hub.try_wall_check(|_| None).unwrap();
        report(first);
        tick(100);
        assert_eq!(hub.graphs.lock().unwrap().walls.closed.len(), 0);
        assert!(rx.recv_timeout(Duration::from_secs(2)).unwrap());
        let deadline = Instant::now() + Duration::from_secs(2);
        while hub.graphs.lock().unwrap().walls.closed.is_empty() {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
            tick(1100);
        }
        assert!(hub.path_view().path.is_none());
        for ms in [1300, 2300] {
            tick(ms);
            let c = hub.try_wall_check(|_| None).unwrap();
            assert!(c.reopen.is_some());
            report(c);
            tick(ms + 100);
        }
        assert!(hub.graphs.lock().unwrap().walls.closed.is_empty());
    }

    #[test]
    fn wall_button_reroutes_once_then_undo_and_restart_restore_the_way() {
        let dir = path_graph_dir("wall-api/paths");
        let _ = std::fs::remove_file(dir.parent().unwrap().join("walls.json"));
        let hub = live_walk(
            "wall-api-store",
            dir.clone(),
            serde_json::json!([{"x":1040,"y":1000,"h":5}]),
        );
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let change = |body| call(addr, "POST", "/api/walls", body);
        let mark = || change(r#"{"here":true}"#);
        assert_eq!(mark().0, 409);
        assert_eq!(change("{}").0, 400);
        let watch = hub.gate_watch().unwrap();
        hub.observe_world(&watch, crate::ways::WorldState::observed());
        hub.publish(walking_at([1000., 1000., 5.]));
        let mut f = Follower::default();
        let step = |f: &mut Follower| {
            path_step(&hub, f, Instant::now());
            hub.path_view().path.unwrap().length_m
        };
        assert_eq!(step(&mut f), 40.);
        assert!(hub.path_view().path.unwrap().found);
        let (status, r) = mark();
        assert_eq!(status, 200, "{r}");
        assert_eq!(r["saved"], true);
        assert_eq!(r["wall"]["manual"], true);
        assert_eq!(r["wall"]["link"]["ends"][1][0], 1008.);
        assert_eq!(mark().0, 409); // stale double press
        let n = f.searches;
        assert_eq!(step(&mut f), 56.);
        assert_eq!(step(&mut f), 56.);
        assert_eq!(f.searches, n + 1);
        let mut restart = Graphs::default();
        restart.set_dir(Some(dir.clone()));
        let path = restart
            .get(MapName::Overworld, &|_| {})
            .unwrap()
            .find([1000., 1000., 5.], true, [1040., 1000.], Some(5.))
            .unwrap();
        assert_eq!(path.length_m, 56.);
        assert_eq!(call(addr, "GET", "/api/walls", "").1[0], r["wall"]);
        assert_eq!(change(r#"{"reopen":1}"#).0, 200);
        assert_eq!(change(r#"{"reopen":1}"#).0, 409);
        assert_eq!(step(&mut f), 40.);
        assert_eq!(call(addr, "GET", "/api/walls", "").1, serde_json::json!([]));
        assert!(crate::walls::Book::load(Some(&dir)).closed.is_empty());
    }

    #[test]
    fn a_door_the_player_opens_is_in_the_logbook_and_a_far_one_is_not() {
        use crate::ways::{Gate, GateKind, GateTable, WorldState};
        let dir = test_dir("logbook-doors-graph");
        let mut builder = crate::paths::GraphBuilder::default();
        for i in 0..40 {
            let n = builder.add_node([1000. + i as f32 * 5., 1000., 5.]);
            if n > 0 {
                builder.add_two_way(n - 1, n);
            }
        }
        let gate = |id: u32, kind, x| {
            let mut g = Gate::transition(kind, id, [x, 1000., 5.], String::new());
            g.flags = vec![id];
            g
        };
        builder.set_gates(GateTable {
            gates: vec![
                gate(5, GateKind::OneWay, 1010.),
                gate(6, GateKind::Door, 1100.),
                gate(7, GateKind::Boss, 1005.),
                gate(8, GateKind::Lever, 1012.),
            ],
            edges: vec![(1, 2, 2), (2, 3, 0), (3, 4, 3), (20, 21, 1)],
            nodes: vec![],
        });
        std::fs::write(
            dir.join("overworld.bin"),
            builder.finish(MapName::Overworld).to_bytes(),
        )
        .unwrap();
        let stop = serde_json::json!([{"x":1150,"y":1000,"h":5}]);
        let hub = live_walk("logbook-doors", dir.clone(), stop);
        hub.attach_logbook(&dir);
        hub.set_character(Character::new(0, "Tester"));
        let p = walking_at([1000., 1000., 5.]);
        hub.publish(p.clone());
        hub.observe_logbook(Some(&p));
        let mut f = Follower::default();
        let mut observe = |state: WorldState| {
            hub.observe_world(&hub.gate_watch().unwrap(), state);
            path_step(&hub, &mut f, Instant::now());
        };
        let with = |flags: &[u32]| {
            let mut s = WorldState::observed();
            s.flags.extend(flags);
            s
        };
        let doors = || {
            let page = hub.with_logbook(|r| r.events(&["door"], None, 9)).unwrap();
            let told = page.events.into_iter();
            told.map(|e| (e.id.unwrap(), e.what.unwrap()))
                .collect::<Vec<_>>()
        };
        // Open when the game was loaded: nothing the player did now.
        observe(with(&[8]));
        assert!(doors().is_empty());
        observe(with(&[5, 6, 7, 8]));
        assert_eq!(doors(), [("5".to_string(), "a door".to_string())]);
        // A load screen in between: the save's state again.
        observe(WorldState::default());
        observe(with(&[]));
        observe(WorldState::default());
        observe(with(&[5, 8]));
        assert_eq!(doors().len(), 1);
        // The flags and the way that was shown are in the record.
        let ways = hub.with_logbook(|r| r.ways(0)).unwrap();
        assert_eq!(ways[0]["on"], serde_json::json!([8]));
        let way = ways.iter().find(|w| w["way"].is_object()).unwrap();
        // The boss stands before the door.
        assert_eq!(way["way"]["blocked"][0], 7, "{way}");
        assert!(ways.iter().any(|w| w["on"] == serde_json::json!([5, 6, 7])));
    }

    #[test]
    fn gate_flicker_preserves_the_drawing_but_never_an_unsafe_walk() {
        use crate::ways::{Gate, GateKind, GateTable, WorldState};
        let dir = test_dir("gate-flicker-graph");
        let mut builder = crate::paths::GraphBuilder::default();
        for i in 0..12 {
            let n = builder.add_node([1000. + i as f32 * 5., 1000., 5.]);
            if n > 0 {
                builder.add_two_way(n - 1, n);
            }
        }
        let door = |i| {
            let mut g = Gate::transition(
                GateKind::Door,
                i,
                [1000. + i as f32 * 5., 1000., 5.],
                String::new(),
            );
            g.flags = vec![i];
            g
        };
        builder.set_gates(GateTable {
            edges: vec![(5, 6, 0), (6, 5, 0), (10, 11, 1), (11, 10, 1)],
            gates: vec![door(5), door(10)],
            nodes: vec![],
        });
        std::fs::write(
            dir.join("overworld.bin"),
            builder.finish(MapName::Overworld).to_bytes(),
        )
        .unwrap();
        let hub = live_walk(
            "gate-flicker",
            dir.clone(),
            serde_json::json!([{"x":1045,"y":1000,"h":5}]),
        );
        let w = hub.gate_watch().unwrap();
        let observe = |flags: &[u32]| {
            let mut s = WorldState::observed();
            s.flags.extend(flags);
            hub.observe_world(&w, s);
        };
        let mut f = Follower::default();
        let p = walking_at([1000., 1000., 5.]);
        hub.publish(p.clone());
        let start = Instant::now();
        let step = |f: &mut Follower| {
            path_step(&hub, f, start);
            hub.update_guide(&p);
        };
        observe(&[]);
        step(&mut f);
        let closed = hub.path_view().path.unwrap();
        assert_eq!(closed.blocked.as_ref().unwrap().id, 5);
        check_line(&hub, &p);
        observe(&[5]);
        assert!(hub.graph(MapName::Overworld).0.is_none());
        check_line(&hub, &p);
        assert_eq!(hub.path_view().path.as_ref(), Some(&closed));
        step(&mut f);
        let open = hub.path_view().path.unwrap();
        assert!(open.blocked.is_none() && open.seq > closed.seq);
        let graph = hub.graph(MapName::Overworld).0.unwrap();
        let plan = drawing_plan(&graph, &open);
        let pieces = (0..plan.locked.len())
            .map(|i| plan.original(i, "test"))
            .collect();
        let drawing = Arc::new(crate::pull::Drawing { plan, pieces });
        hub.state.lock().unwrap().drawing = Some(drawing.clone());
        let shown = check_line(&hub, &p);
        for flags in [&[5, 10][..], &[5], &[5, 10], &[5]] {
            observe(flags);
            assert_eq!(check_line(&hub, &p).path_local, shown.path_local);
            step(&mut f);
            assert_eq!(check_line(&hub, &p).path_local, shown.path_local);
            assert_eq!(hub.path_view().path.as_ref(), Some(&open));
            assert!(Arc::ptr_eq(
                &drawing,
                hub.state.lock().unwrap().drawing.as_ref().unwrap()
            ));
        }
        assert_eq!(f.searches, 2);
        let old = hub.path_view().world_epoch;
        observe(&[]);
        assert!(hub.guide_frame().unwrap().target.is_none() && hub.path_view().path.is_none());
        step(&mut f);
        assert_eq!(hub.path_view().path.unwrap().blocked.unwrap().id, 5);
        hub.publish_path(old, Some(open), None);
        assert!(hub.path_view().path.unwrap().blocked.is_some());
        hub.observe_world(&w, WorldState::default());
        observe(&[5]); // the player came back before the worker ran
        assert!(hub.guide_frame().unwrap().target.is_none() && hub.path_view().path.is_none());
        assert!(hub.take_world_state());
        assert!(hub.guide_frame().unwrap().target.is_none() && hub.path_view().path.is_none());
        hub.set_live_paths(
            PathsStatus {
                state: MapState::Ready,
                maps: vec![MapName::Overworld],
                ..Default::default()
            },
            dir,
        );
        observe(&[5]);
        assert!(hub.waiting_for_world() && !hub.take_world_state());
    }

    #[test]
    fn changing_stops_without_a_cached_leg_keeps_light_until_the_plain_walk_arrives() {
        let hub = live_walk(
            "next-mist",
            path_graph_dir("next-mist-graph"),
            serde_json::json!([{"x":1040,"y":1000,"h":5},{"x":1080,"y":1000,"h":5}]),
        );
        let p = walking_at([1024., 1000., 5.]);
        hub.publish(p.clone());
        hub.observe_world(
            &hub.gate_watch().unwrap(),
            crate::ways::WorldState::observed(),
        );
        let mut f = Follower::default();
        let start = Instant::now();
        path_step(&hub, &mut f, start);
        hub.state.lock().unwrap().path.onward = None;
        hub.update_guide(&p);
        let before = check_line(&hub, &p);
        assert!(
            hub.with_store(|s| s.reach_next("walk", before.waypoint, 1))
                .unwrap()
        );
        hub.update_guide(&p);
        assert_eq!(check_line(&hub, &p).path_local, before.path_local);
        path_step(&hub, &mut f, start);
        hub.update_guide(&p);
        assert_eq!(check_line(&hub, &p).waypoint, 2);
        assert!(hub.state.lock().unwrap().drawing.is_none());
    }

    /// The game is loaded, the player at the graph's corner.
    fn in_the_world(hub: &Hub) {
        hub.publish(walking_at([1000., 1000., 5.]));
        hub.observe_world(
            &hub.gate_watch().unwrap(),
            crate::ways::WorldState::observed(),
        );
        assert!(hub.take_world_state());
    }

    /// A made-up item list: an enemy's drop at each of `spots` (flags from
    /// 21 on), carried by the `NpcParam` row `npc`; read by the game.
    fn enemy_drops(hub: &Hub, spots: &[[f32; 3]], npc: i32) {
        let entries: Vec<_> = spots
            .iter()
            .zip(21..)
            .map(|([x, y, h], flag)| {
                serde_json::json!({"flag": flag, "npc": npc, "gates": ["enemy-drop"],
                    "items": [{"name": "Stone", "id": 1, "t": 1}],
                    "places": [{"map": "overworld", "x": x, "y": y, "h": h}]})
            })
            .collect();
        let list = serde_json::json!({"entries": entries, "gates": [
            {"id": "enemy-drop", "kind": "drop", "says": "Dropped by an enemy here", "how": "Kill it."},
            {"id": "key", "kind": "lock", "says": "Sealed", "how": "Sealed.", "flags": [[90]]}]});
        hub.set_items(
            ItemsStatus::new(ItemsState::Ready),
            Some(Arc::new(list.to_string().into_bytes())),
        );
        hub.observe_item_gates(&hub.item_gate_watch().unwrap(), Some(Default::default()));
        hub.set_picked(vec![1]);
    }

    #[test]
    fn a_drop_stop_leads_to_the_ground_under_it_and_says_what_to_look_for() {
        // The enemy waits 11 m over the yard, where no walk leads.
        let hub = live_walk(
            "drop-stop",
            path_graph_dir("drop-stop-graph"),
            serde_json::json!([{"name":"Stone","x":1100,"y":1000,"h":16,"items":[21]},
                {"x":1200,"y":1000,"h":5}]),
        );
        in_the_world(&hub);
        enemy_drops(&hub, &[[1100., 1000., 16.]], 1);
        let mut f = Follower::default();
        let t0 = Instant::now();
        let mut at = |x: f32, y: f32| {
            let p = walking_at([x, y, 5.]);
            hub.publish(p.clone());
            path_step(&hub, &mut f, t0);
            path_step(&hub, &mut f, t0);
            hub.update_guide(&p);
            (
                hub.path_view().path,
                hub.guide_frame().unwrap().target.unwrap(),
            )
        };
        let (path, t) = at(1024., 1000.);
        let path = path.unwrap();
        assert!(
            path.found && !path.no_way_in && !path.ends_short,
            "{path:?}"
        );
        assert_eq!(path.points.last().unwrap()[2], 5.);
        assert!(t.look.is_none() && t.path.is_some());
        // Under it: the way stays, with what to look for.
        for (x, y) in [(1096., 1000.), (1112., 1024.), (1072., 1000.)] {
            let (path, t) = at(x, y);
            assert!(path.unwrap().found && t.path.is_some(), "{x} {y}");
            let says = "Dropped by an enemy here, 11 m above you";
            assert_eq!(t.look.as_deref(), Some(says));
            assert!(!t.no_path && t.fast_travel.is_none());
            assert_eq!(crate::guide::notice::line(&t), None);
        }
        // Well away: only the way back. Near it again, it is the pickup that
        // counts.
        let (path, t) = at(1040., 1000.);
        assert!(path.is_some() && t.look.is_none());
        let (path, t) = at(1096., 1000.);
        assert!(path.is_some() && t.waypoint == 1);
        assert!(hub.with_store(|s| s.reach_next("walk", 1, 1)).unwrap());
        let (path, t) = at(1096., 1000.);
        assert_eq!((t.waypoint, t.look.clone()), (2, None));
        assert!(path.is_some());
    }

    #[test]
    fn a_gate_read_late_leaves_no_way_up_to_the_perch() {
        let hub = live_walk(
            "drop-late",
            path_graph_dir("drop-late-graph"),
            serde_json::json!([{"name":"Stone","x":1100,"y":1000,"h":16,"items":[21]}]),
        );
        in_the_world(&hub);
        let mut f = Follower::default();
        let t0 = Instant::now();
        hub.publish(walking_at([1024., 1000., 5.]));
        path_step(&hub, &mut f, t0);
        let path = hub.path_view().path.unwrap();
        assert_eq!(path.target.h, Some(16.));
        assert!(path.ends_short || path.no_way_in, "{path:?}");
        // Known on the way, the player where they were: at once.
        enemy_drops(&hub, &[[1100., 1000., 16.]], 1);
        path_step(&hub, &mut f, t0);
        let path = hub.path_view().path.unwrap();
        assert_eq!(path.target.h, Some(5.));
        assert!(path.found && !path.ends_short && !path.no_way_in);
        let p = walking_at([1096., 1000., 5.]);
        hub.publish(p.clone());
        path_step(&hub, &mut f, t0);
        hub.update_guide(&p);
        let t = hub.guide_frame().unwrap().target.unwrap();
        assert_eq!(
            t.look.as_deref(),
            Some("Dropped by an enemy here, 11 m above you")
        );
    }

    #[test]
    fn a_load_ends_the_area_and_the_nearby_stop() {
        let hub = live_walk(
            "drop-load",
            path_graph_dir("drop-load-graph"),
            serde_json::json!([{"x":1230,"y":1230,"h":5},
                {"name":"Stone","x":1100,"y":1000,"h":16,"items":[21]}]),
        );
        in_the_world(&hub);
        enemy_drops(&hub, &[[1100., 1000., 16.]], 1);
        let mut f = Follower::default();
        let t0 = Instant::now();
        let id = hub.with_store(|s| s.active().unwrap().to_string()).unwrap();
        let mut at = |p: Position| {
            hub.publish(p);
            path_step(&hub, &mut f, t0);
            path_step(&hub, &mut f, t0);
            let looking = hub.state.lock().unwrap().looking.is_some();
            let next = hub.with_store(|s| s.next_waypoint().unwrap().waypoint.id);
            (looking, next.unwrap())
        };
        let near = walking_at([1096., 1000., 5.]);
        // As a stop taken first is.
        hub.with_store(|s| s.set_detour(Some((id.clone(), 2))));
        assert_eq!(at(near.clone()), (true, 2));
        // On this floor, 28 m off: still there, unless a load was between.
        let off = walking_at([1072., 1000., 5.]);
        assert_eq!(at(off.clone()), (true, 2));
        // The loading screen was seen: fast travel, a death.
        let gone = Position::with_status(Status::NoPlayer, 0);
        assert_eq!(at(gone), (false, 1));
        hub.with_store(|s| s.set_detour(Some((id.clone(), 2))));
        assert_eq!(at(off.clone()), (false, 2));
        assert_eq!(at(near), (true, 2));
        // ... or missed: a load is counted.
        hub.begin_load(None);
        assert_eq!(at(off), (false, 1));
    }

    #[test]
    fn a_nearby_stop_gives_way_to_a_death_and_the_guide_names_what_it_goes_before() {
        let hub = live_walk(
            "nearby-death",
            path_graph_dir("nearby-death-graph"),
            serde_json::json!([{"x":1230,"y":1230,"h":5,"items":[31]},
                {"x":1048,"y":1000,"h":5,"items":[32]}]),
        );
        in_the_world(&hub);
        hub.set_picked(vec![1]);
        let mut f = Follower::default();
        let mut now = 0.;
        let mut next = |x: f32, y: f32| {
            let h = crate::navigate::Here {
                map: MapName::Overworld,
                at: [x, y, 5.],
                have_height: true,
            };
            now += 2.;
            nearby_stop(&hub, &mut f, h, now);
            let p = walking_at([x, y, 5.]);
            hub.publish(p.clone());
            hub.update_guide(&p);
            let t = hub.guide_frame().unwrap().target.unwrap();
            let id = hub.with_store(|s| s.next_waypoint().unwrap().waypoint.id);
            assert_eq!(id, Some(t.waypoint));
            (t.waypoint, t.before)
        };
        assert_eq!(next(1048., 1048.), (2, Some(1)));
        hub.with_store(|s| {
            s.set_options(crate::store::RouteOptions {
                death_waypoint: true,
                ..Default::default()
            });
            let died = crate::death::Spot {
                map: MapName::Overworld,
                x: 1048.,
                y: 1200.,
                h: Some(5.),
                dungeon: None,
                runes: true,
            };
            assert!(s.set_death_waypoint(&died).unwrap());
        });
        // The runes go first, though the other is the shorter walk by far.
        assert_eq!(next(1048., 1048.), (3, None));
        assert_eq!(next(1048., 1040.), (3, None));
        // Fetched: the nearby stop again.
        assert!(hub.with_store(|s| s.reach_next("walk", 3, 1)).unwrap());
        assert_eq!(next(1048., 1040.), (2, Some(1)));
    }

    /// Through the path thread as in the game: a nearby stop taken, a
    /// death, the loading screen, the respawn beside that stop.
    #[test]
    fn after_a_respawn_the_runes_are_walked_to_before_what_lies_beside() {
        let hub = live_walk(
            "nearby-respawn",
            path_graph_dir("nearby-respawn-graph"),
            serde_json::json!([{"x":1230,"y":1230,"h":5,"items":[31]},
                {"x":1048,"y":1000,"h":5,"items":[32]}, {"x":1064,"y":1032,"h":5,"items":[33]}]),
        );
        in_the_world(&hub);
        hub.set_picked(vec![1]);
        hub.with_store(|s| {
            s.set_options(crate::store::RouteOptions {
                death_waypoint: true,
                ..Default::default()
            })
        });
        let mut f = Follower::default();
        // Each step 2 s after the last: the nearby stop is looked for anew.
        let mut now = 0;
        let mut step = |p: &Position| {
            now += 2;
            let t0 = Instant::now().checked_sub(Duration::from_secs(now));
            hub.publish(p.clone());
            path_step(&hub, &mut f, t0.unwrap());
            hub.with_store(|s| s.next_waypoint().unwrap().waypoint.id)
                .unwrap()
        };
        let beside = walking_at([1048., 1048., 5.]);
        let died = |x: f32| {
            let spot = crate::death::Spot {
                map: MapName::Overworld,
                x,
                y: 1200.,
                h: Some(5.),
                dungeon: None,
                runes: true,
            };
            assert!(hub.try_set_death(&spot));
            hub.observe_death();
        };
        let gone = Position::with_status(Status::NoPlayer, 0);
        assert_ne!(step(&beside), 1);
        let mut runes = 0;
        // ... and a second death before the runes were fetched.
        for x in [1048., 1064.] {
            died(x);
            let id = step(&gone);
            assert!(id > 3 && id != runes, "{id}");
            runes = id;
            for _ in 0..3 {
                assert_eq!(step(&beside), runes);
            }
            // A load not seen as a screen.
            hub.begin_load(None);
            assert_eq!(step(&beside), runes);
            assert_eq!(step(&beside), runes);
        }
        // Fetched: the nearby stop again, unless the first one is chosen.
        assert!(hub.with_store(|s| s.reach_next("walk", runes, 1)).unwrap());
        assert_ne!(step(&beside), 1);
        let set = crate::store::ProgressAction::SetNext { waypoint: 1 };
        hub.with_store(|s| s.progress("walk", &set, 1).unwrap());
        for _ in 0..3 {
            assert_eq!(step(&beside), 1);
        }
        assert_eq!(step(&gone), 1);
        assert_eq!(step(&beside), 1);
        assert_eq!(step(&beside), 1);
    }

    #[test]
    fn a_lone_drop_on_another_map_finds_its_ground_from_a_lit_grace() {
        let hub = live_walk(
            "drop-lone",
            path_graph_dir("drop-lone-graph"),
            serde_json::json!([{"x":1100,"y":1000,"h":16}]),
        );
        in_the_world(&hub);
        enemy_drops(&hub, &[[1100., 1000., 16.]], 1);
        let from = crate::navigate::Here {
            map: MapName::Underground,
            at: [3000., 3000., 0.],
            have_height: true,
        };
        let stop = |map, x, y, h| crate::order::Stop {
            map,
            x,
            y,
            h: Some(h),
            dungeon: None,
        };
        let points = [
            stop(MapName::Underground, 3010., 3000., 0.),
            stop(MapName::Overworld, 1100., 1000., 16.),
        ];
        let ground = |lit: bool| {
            assert!(hub.try_set_graces(vec![crate::guide::Grace {
                id: 7,
                map: MapName::Overworld,
                x: 1024.,
                y: 1000.,
                h: Some(5.),
                name: None,
                text_id: 0,
                discovered: lit,
            }]));
            hub.settle_drops(&mut |m| hub.graph(m).0, Some(&from), &points)[1].h
        };
        assert_eq!(ground(false), Some(16.));
        assert_eq!(ground(true), Some(5.));
    }

    #[test]
    fn best_order_reaches_a_perch_by_the_ground_near_it_but_no_real_no_way() {
        let points = [[1100., 1000., 16.], [1040., 1000., 5.], [1160., 1600., 16.]];
        let hub = live_walk(
            "drop-order",
            path_graph_dir("drop-order-graph"),
            serde_json::json!([{"x":1100,"y":1000,"h":16}]),
        );
        in_the_world(&hub);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let points: Vec<_> = points
            .map(|[x, y, h]: [f32; 3]| serde_json::json!({"map":"overworld","x":x,"y":y,"h":h}))
            .into();
        let body = serde_json::json!({"from": {"map":"overworld","x":1000,"y":1000,"h":5},
            "points": points})
        .to_string();
        let lost = || -> Vec<u64> {
            let (code, o) = call(addr, "POST", "/api/path/order", &body);
            assert_eq!(code, 200, "{o}");
            let lost = o["unreachable"].as_array().unwrap();
            lost.iter().map(|u| u["index"].as_u64().unwrap()).collect()
        };
        // Not known to be drops: both are out of reach.
        assert_eq!(lost(), [0, 2]);
        enemy_drops(&hub, &[[1100., 1000., 16.], [1160., 1600., 16.]], 1);
        assert_eq!(lost(), [2]);
        // The route's legs on the page say the same.
        let plan = |to: &str| {
            let q = format!("/api/path/plan?map=overworld&points=1000,1000,5,overworld;{to}");
            call(addr, "GET", &q, "").1["legs"][0]["found"].clone()
        };
        assert_eq!(plan("1100,1000,16,overworld"), true);
        assert_eq!(plan("1160,1600,16,overworld"), false);
    }

    /// The metres of the way the guide takes from `a` to `b` now
    /// (`/api/path/plan`) and its connections; none when it does not lead
    /// all the way.
    fn guided(
        addr: SocketAddr,
        a: &serde_json::Value,
        b: &serde_json::Value,
    ) -> Option<(f64, usize)> {
        let at = |p: &serde_json::Value| {
            let map = p["map"].as_str().unwrap();
            format!("{},{},{},{map}", p["x"], p["y"], p["h"])
        };
        let q = format!("/api/path/plan?map=overworld&points={};{}", at(a), at(b));
        let (code, v) = call(addr, "GET", &q, "");
        assert_eq!(code, 200, "{v}");
        let legs = v["legs"].as_array().unwrap();
        legs.iter()
            .all(|l| l["found"] == true && l["ends_short"] != true && l["entrance"].is_null())
            .then(|| {
                let m = legs.iter().map(|l| l["length_m"].as_f64().unwrap()).sum();
                (m, legs.len() - 1)
            })
    }

    /// Best order's answer for `points` from `from`, on foot.
    fn ordered(
        addr: SocketAddr,
        from: &serde_json::Value,
        points: &[&serde_json::Value],
    ) -> serde_json::Value {
        let body = serde_json::json!({"from": from, "points": points}).to_string();
        let (code, o) = call(addr, "POST", "/api/path/order", &body);
        assert_eq!(code, 200, "{o}");
        o
    }

    /// Best order counts the way the guide walks now: no short cut through
    /// a door still shut, none down a fall nobody proved. Where there is no
    /// other way the door counts, and the leg says so; the fall never does.
    #[test]
    fn best_order_takes_no_short_cut_the_guide_refuses() {
        use crate::ways::{Gate, GateKind, GateTable};
        let dir = test_dir("order-like-guide");
        let mut b = crate::paths::GraphBuilder::default();
        // From (1000, 1000): east through a door to `east`, or round by the
        // south; north down a fall to `low`, or round by the west. Behind
        // `east` a second door, behind `low` a second fall.
        let mut node = |x: f32, y: f32, h: f32| b.add_node([x, y, h]);
        let start = node(1000., 1000., 20.);
        let east = node(1016., 1000., 20.);
        let south = [node(1000., 1200., 20.), node(1016., 1200., 20.)];
        let low = node(1000., 984., 4.);
        let west = [node(800., 1000., 20.), node(800., 984., 4.)];
        let room = node(1032., 1000., 20.);
        let pit = node(1000., 968., -12.);
        for (p, q) in [
            (start, east),
            (start, south[0]),
            (south[0], south[1]),
            (south[1], east),
            (start, west[0]),
            (west[1], low),
            (east, room),
        ] {
            b.add_two_way(p, q);
        }
        // The slope on the west: too long to fall down.
        let slope: Vec<u32> = (1..6)
            .map(|i| b.add_node([800., 1000. - 2.6 * i as f32, 20. - 2.6 * i as f32]))
            .collect();
        for w in [&[west[0]], &slope[..], &[west[1]]].concat().windows(2) {
            b.add_two_way(w[0], w[1]);
        }
        b.add_edge(start, low);
        b.add_edge(low, pit);
        let door = |id: u32, x: f32| {
            let mut g = Gate::transition(GateKind::Door, id, [x, 1000., 20.], "test".into());
            g.flags = vec![id];
            g
        };
        b.set_gates(GateTable {
            gates: vec![door(500, 1008.), door(501, 1024.)],
            edges: vec![
                (start, east, 0),
                (east, start, 0),
                (east, room, 1),
                (room, east, 1),
            ],
            nodes: vec![],
        });
        let bytes = b.finish(MapName::Overworld).to_bytes();
        std::fs::write(dir.join("overworld.bin"), bytes).unwrap();
        let hub = live_walk(
            "order-like-guide-walk",
            dir,
            serde_json::json!([{"x":1016,"y":1000,"h":20}]),
        );
        in_the_world(&hub);
        let addr = super::start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let at = |x: f32, y: f32, h: f32| serde_json::json!({"map":"overworld","x":x,"y":y,"h":h});
        let from = at(1000., 1000., 20.);
        for (to, least) in [(at(1016., 1000., 20.), 416.), (at(1000., 984., 4.), 400.)] {
            let o = ordered(addr, &from, &[&to]);
            let (m, ..) = guided(addr, &from, &to).expect("the guide's way round");
            let counted = o["steps"][0]["m"].as_f64().unwrap();
            assert!(m >= least, "{m}");
            assert!((counted - m).abs() < 0.1, "{counted} counted, {m} walked");
            assert!(o["steps"][0]["unchecked"].is_null(), "{o}");
            // The slot for one new waypoint counts the same.
            let body = serde_json::json!({"from": from, "points": [from], "insert": to});
            let (_, i) = call(addr, "POST", "/api/path/order", &body.to_string());
            assert!((i["added_m"].as_f64().unwrap() - m).abs() < 0.1, "{i}");
        }
        // Only through the door: a way still, named as not open yet.
        let room = at(1032., 1000., 20.);
        assert!(guided(addr, &from, &room).is_none());
        let o = ordered(addr, &from, &[&room]);
        assert_eq!(o["unreachable"], serde_json::json!([]), "{o}");
        assert_eq!(o["steps"][0]["unchecked"], true, "{o}");
        // Only down the fall: last, with what is there.
        let east = at(1016., 1000., 20.);
        let o = ordered(addr, &from, &[&at(1000., 968., -12.), &east]);
        assert_eq!(o["order"], serde_json::json!([1, 0]), "{o}");
        assert_eq!(o["unreachable"][0]["reason"], "closed", "{o}");
        assert!(o["steps"][1]["m"].is_null(), "{o}");
    }

    /// Every leg between some twenty real stops: Best order counts the
    /// guide's metres wherever the guide has a way now. `CODEX_ORDER_CASE`
    /// holds `paths/`, `points.json` (the stops) and, if it is there,
    /// `flags.json` (the event flags that are on) and `pairs.json` (the
    /// legs to look at, else all of them). The guide draws a few measured
    /// jumps with the landings between (the academy's bridge), up to 3 m
    /// longer for each part of a way; the table counts the graph's own line.
    #[test]
    #[ignore = "set CODEX_ORDER_CASE to a folder with paths and points"]
    fn best_order_counts_the_guides_metres_on_the_stock_maps() {
        let dir = PathBuf::from(std::env::var_os("CODEX_ORDER_CASE").unwrap());
        let json = |p: &str| -> Option<serde_json::Value> {
            serde_json::from_slice(&std::fs::read(dir.join(p)).ok()?).ok()
        };
        let points = json("points.json").unwrap();
        let points = points.as_array().unwrap();
        let hub = live_walk(
            "order-like-guide-stock",
            dir.join("paths"),
            serde_json::json!([{"x":1016,"y":1000,"h":20}]),
        );
        hub.publish(walking_at([3406., 3131., 812.3]));
        for m in MapName::ALL {
            hub.graph(m);
        }
        hub.world();
        let mut state = crate::ways::WorldState::observed();
        for f in json("flags.json")
            .iter()
            .flat_map(|v| v.as_array().unwrap())
        {
            state.flags.insert(f.as_u64().unwrap() as u32);
        }
        hub.observe_world(&hub.gate_watch().unwrap(), state);
        assert!(hub.take_world_state());
        let addr = super::start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let n = points.len();
        let pairs: Vec<(usize, usize)> = match json("pairs.json") {
            Some(v) => serde_json::from_value(v).unwrap(),
            None => (0..n)
                .flat_map(|a| (0..n).filter(move |&b| b != a).map(move |b| (a, b)))
                .collect(),
        };
        let next = std::sync::atomic::AtomicUsize::new(0);
        // Pairs, ways of the guide, through connections, not open yet, wrong.
        let sums = Mutex::new(([0usize; 4], Vec::new()));
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    while let Some(&(a, b)) = pairs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let o = ordered(addr, &points[a], &[&points[b]]);
                        let step = &o["steps"][0];
                        let m = step["m"].as_f64();
                        let open = step["unchecked"] != true && step["no_way_in"] != true;
                        let way = guided(addr, &points[a], &points[b]);
                        let mut s = sums.lock().unwrap();
                        s.0[0] += 1;
                        s.0[1] += usize::from(way.is_some());
                        s.0[2] += usize::from(way.is_some_and(|w| w.1 > 0));
                        s.0[3] += usize::from(m.is_some() && !open);
                        let same = match (way, m) {
                            (Some((w, links)), Some(m)) => {
                                open && (w - m).abs() < 3. * (links + 1) as f64
                            }
                            (None, Some(_)) => !open,
                            (None, None) => true,
                            (Some(_), None) => false,
                        };
                        if !same {
                            let name = |i: usize| points[i]["name"].to_string();
                            s.1.push(format!(
                                "{} -> {}: order {m:?} {} open {open}, guide {way:?}",
                                name(a),
                                name(b),
                                step["how"]
                            ));
                        }
                    }
                });
            }
        });
        let (counts, wrong) = sums.into_inner().unwrap();
        eprintln!("pairs, guide's ways, through connections, not open yet: {counts:?}");
        let route: Vec<&serde_json::Value> = points[1..].iter().take(150).collect();
        let o = ordered(addr, &points[0], &route);
        let names: Vec<_> = o["order"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| &route[i.as_u64().unwrap() as usize]["name"])
            .collect();
        eprintln!(
            "order {} m, table {} ms: {names:?}",
            o["length_m"], o["table_ms"]
        );
        // What the guide walks in that order: none where it has no whole way.
        let mut at = &points[0];
        let walked: Vec<Option<f64>> = o["order"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                let from = std::mem::replace(&mut at, route[i.as_u64().unwrap() as usize]);
                guided(addr, from, at).map(|w| w.0)
            })
            .collect();
        let sum: f64 = walked.iter().flatten().sum();
        eprintln!("the guide walks {sum} m: {walked:?}");
        for w in &wrong {
            eprintln!("{w}");
        }
        assert!(
            wrong.is_empty(),
            "{} of {} legs differ",
            wrong.len(),
            pairs.len()
        );
    }

    #[test]
    fn a_nearby_stop_taken_stays_when_the_walk_to_it_grows() {
        // The route's next stop is far down the yard, a later one near.
        let hub = live_walk(
            "nearby-hold",
            path_graph_dir("nearby-hold-graph"),
            serde_json::json!([{"x":1230,"y":1230,"h":5,"items":[31]},
                {"x":1048,"y":1000,"h":5,"items":[32]}]),
        );
        in_the_world(&hub);
        hub.set_picked(vec![1]);
        let mut f = Follower::default();
        let mut now = 0.;
        let mut next = |x: f32, y: f32| {
            let h = crate::navigate::Here {
                map: MapName::Overworld,
                at: [x, y, 5.],
                have_height: true,
            };
            now += 2.;
            nearby_stop(&hub, &mut f, h, now);
            hub.with_store(|s| s.next_waypoint().unwrap().waypoint.id)
                .unwrap()
        };
        assert_eq!(next(1100., 1100.), 1);
        assert_eq!(next(1048., 1048.), 2);
        // 85 m of walk, more than the 75 m it was dropped at before.
        assert_eq!(next(1088., 1045.), 2);
        assert_eq!(next(1048., 1040.), 2);
        // Clearly away: the route's order again.
        assert_eq!(next(1120., 1100.), 1);
        assert_eq!(next(1048., 1040.), 2);
        // Skipped or picked up: the route's order again.
        let done = crate::store::ProgressAction::Toggle { waypoint: 2 };
        hub.with_store(|s| s.progress("walk", &done, 1).unwrap());
        assert_eq!(next(1048., 1016.), 1);
    }

    #[test]
    fn a_changed_walk_from_the_same_grace_is_told_to_the_page() {
        let hub = live_walk(
            "guide-foot-m",
            path_graph_dir("guide-foot-m-graph"),
            serde_json::json!([{"x":1200,"y":1000,"h":5,"travel":{"grace":7,"foot_m":100,"after":0}}]),
        );
        in_the_world(&hub);
        assert!(hub.try_set_graces(vec![crate::guide::Grace {
            id: 7,
            map: MapName::Overworld,
            x: 1200.,
            y: 1080.,
            h: None,
            name: Some("Church".into()),
            text_id: 0,
            discovered: true,
        }]));
        let p = walking_at([1000., 1000., 5.]);
        hub.publish(p.clone());
        hub.update_guide(&p);
        let foot = || {
            let t = hub.guide_frame().unwrap().target.unwrap();
            let f = t.fast_travel.as_ref().expect("the route's travel");
            (f.grace, f.foot_m)
        };
        assert_eq!(foot(), (7, Some(100.)));
        let before = hub.revs().guide;
        hub.update_guide(&p);
        assert_eq!(hub.revs().guide, before, "nothing changed, nothing told");
        hub.with_store(|s| {
            let r = s.route("walk").unwrap();
            let mut waypoints = r.waypoints;
            waypoints[0].travel.as_mut().unwrap().foot_m = 180.;
            let edit = crate::store::RouteEdit {
                rev: r.rev,
                name: r.name,
                radius_m: r.radius_m,
                waypoints,
                quest: None,
                by_hand: false,
            };
            s.update_route("walk", &edit).unwrap();
        });
        hub.update_guide(&p);
        assert_eq!(foot(), (7, Some(180.)));
        assert_ne!(hub.revs().guide, before, "the page is told");
    }

    // The waterwheel's six one-way rides and four walks between them.
    // CODEX_ACADEMY_PATHS also exercises the surveyed boarding floors.
    fn wheel_graph() -> PathBuf {
        if let Some(dir) = std::env::var_os("CODEX_ACADEMY_PATHS") {
            return dir.into();
        }
        let dir = test_dir("wheel-graph");
        let mut b = crate::paths::GraphBuilder::default();
        let east = [1923.5, 4949., 266.];
        let hall = [1927.2, 4958.8, 370.2];
        let top = [1925.8, 4955.5, 398.];
        let west = [1884.8, 4958., 401.];
        let ledge = [1887.2, 4945.2, 321.];
        let bottom = [1886.5, 4950., 265.];
        for walk in [
            vec![
                bottom,
                [1903.75, 4947.25, 264.75],
                east,
                [1930., 4949.2, 289.15],
            ],
            vec![[1925.5, 4942.7, 366.8], hall],
            vec![top, [1908., 4955.75, 400.5], west],
            vec![ledge, [1884.25, 4938.75, 321.5], [1864., 4903.9, 323.1]],
        ] {
            for (i, at) in walk.into_iter().enumerate() {
                let n = b.add_node(at);
                if i > 0 {
                    b.add_two_way(n - 1, n);
                }
            }
        }
        let rides = [
            (east, hall),
            (east, top),
            (hall, top),
            (west, ledge),
            (west, bottom),
            (ledge, bottom),
        ]
        .map(|(from, to)| {
            serde_json::json!({
                "kind":"lift", "two_way":false, "name":"the waterwheel",
                "from":{"map":"overworld","at":from}, "to":{"map":"overworld","at":to},
                "gate":{"kind":"lift","source":"the waterwheel","hand":true,"free":true,
                    "id":0,"flags":[],"at":from}
            })
        });
        std::fs::write(
            dir.join("overworld.bin"),
            b.finish(MapName::Overworld).to_bytes(),
        )
        .unwrap();
        std::fs::write(dir.join("links.json"), serde_json::to_vec(&rides).unwrap()).unwrap();
        dir
    }

    #[test]
    fn waterwheel_keeps_the_exit_lit_until_the_player_steps_off() {
        let dir = wheel_graph();
        let top_walk = [1908., 4955.75, 400.5];
        let up = "Ride the waterwheel up. Step off at the top (398 m).";
        let top = [1921.9, 4955.8, 398.7];
        for (start, samples, landing, goal, note) in [
            (
                [1923.5, 4949., 266.],
                vec![
                    [1923.5, 4949., 274.],
                    [1923., 4948., 320.],
                    [1923.3, 4947.2, 369.7],
                    [1923.3, 4948., 392.],
                ],
                top,
                top_walk,
                up,
            ),
            (
                [1930., 4949.2, 289.15],
                vec![
                    [1923., 4948.1, 294.1],
                    [1924., 4949., 320.],
                    [1923.1, 4945.4, 357.8],
                    [1924.6, 4945.5, 368.6],
                    [1923.3, 4948., 391.],
                ],
                top,
                top_walk,
                up,
            ),
            (
                [1925.5, 4942.7, 366.8],
                vec![
                    [1923.3, 4947.2, 369.7],
                    [1923.3, 4947.2, 374.],
                    [1923.3, 4948., 390.],
                ],
                [1922.2, 4952.9, 400.1],
                top_walk,
                up,
            ),
            (
                [1884.5, 4958., 401.2],
                vec![
                    [1885.9, 4952.9, 397.7],
                    [1884.8, 4954.5, 366.],
                    [1884.8, 4949.3, 345.],
                    [1885.2, 4944.4, 323.],
                ],
                [1884.9, 4943.3, 321.4],
                [1864., 4903.9, 323.1],
                "Ride the waterwheel down. Step off at the ledge (321 m).",
            ),
            (
                [1884.8, 4958., 401.],
                vec![
                    [1885.9, 4952.9, 397.7],
                    [1884.8, 4949.3, 345.],
                    [1885.8, 4950.3, 318.8],
                    [1893.8, 4949.3, 276.1],
                ],
                [1886.5, 4950., 265.],
                [1903.75, 4947.25, 264.75],
                "Ride the waterwheel down. Step off at the bottom (265 m).",
            ),
        ] {
            let [x, y, h] = goal;
            let hub = live_walk(
                "wheel",
                dir.clone(),
                serde_json::json!([{"x":x,"y":y,"h":h}]),
            );
            hub.observe_world(
                &hub.gate_watch().unwrap(),
                crate::ways::WorldState::observed(),
            );
            let mut f = Follower::default();
            let mut step = |at| {
                let p = walking_at(at);
                hub.publish(p.clone());
                path_step(&hub, &mut f, Instant::now());
                hub.update_guide(&p);
                let t = hub.guide_frame().unwrap().target.unwrap();
                assert!(!t.no_path && t.path.is_some(), "{start:?} -> {at:?}: {t:?}");
                (p, t)
            };
            let (_, board) = step(start);
            let path = hub.path_view().path.unwrap();
            assert!(
                board.via_connection && !board.lift_exit,
                "{start:?}: {:?}",
                path.via
            );
            assert_eq!(path.via[0].kind, "lift");
            assert!(
                (path.via[0].from.at[2] - start[2]).abs() < 4.,
                "{start:?}: {:?}",
                path.via
            );
            assert!(path.notes.is_empty());
            let ride = hub.state.lock().unwrap().lift.as_ref().unwrap().0.clone();
            for at in [
                [
                    start[0],
                    start[1],
                    start[2] + if goal == top_walk { -7. } else { 7. },
                ],
                [start[0] + 24., start[1], (start[2] + landing[2]) / 2.],
            ] {
                assert!(!ride.aboard(Here::of(&walking_at(at)).unwrap()));
            }
            let mark = |t: &GuideTarget, at| guide::drawn(t, at, &GuideSettings::default(), true);
            assert!(mark(&board, *board.path_local.last().unwrap()).len() >= 8);
            for at in samples {
                let (p, t) = step(at);
                assert!(t.lift_exit, "{start:?} -> {at:?}: {t:?}");
                assert_eq!(t.hand_lift.as_deref(), Some(note));
                let exit = check_line(&hub, &p);
                assert!(!mark(&exit, exit.path_local[0]).is_empty());
                assert_eq!(hub.path_view().path.unwrap().seq, path.seq);
            }
            let (p, after) = step(landing);
            assert!(
                !after.lift_exit && !after.via_connection,
                "{start:?}: {after:?}"
            );
            check_line(&hub, &p);
            assert!(hub.path_view().path.unwrap().via.is_empty());
        }
    }

    /// Sainted Hero's Grave as the running mod sees it: the door opens once
    /// the shadow is dead, which has to be led to a circle first.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_way_leads_to_the_shadow_that_opens_a_door_and_on_to_its_circle() {
        use crate::ways::WorldState;
        let dir = std::env::var_os("CODEX_CARIA_PATHS").unwrap().into();
        let boss = serde_json::json!([{"x":3530.9,"y":3197.0,"h":742.4}]);
        let hub = live_walk("shadow-door", dir, boss);
        let (gate, enemy) = (30081540, [3321.4, 3182.1, 777.0]);
        let circle = [3372.6, 3265.7, 766.1];
        let observe = |flags: &[u32]| {
            let mut s = WorldState::observed();
            s.flags.extend(flags);
            hub.observe_world(&hub.gate_watch().unwrap(), s);
        };
        let mut f = Follower::default();
        let start = Instant::now();
        let mut step = |at: crate::paths::Point| {
            hub.publish(walking_at(at));
            path_step(&hub, &mut f, start);
            hub.path_view().path.expect("a path").blocked
        };
        let to = |b: Option<crate::ways::Blocked>| b.map(|b| (b.id, b.at, b.go));
        let lure = Some("Lure the enemy into the magic circle.".to_string());
        let go = Some("Go to the enemy that opens the door.".to_string());
        observe(&[30080542]);
        let (away, by) = ([3380.7, 3190.0, 772.0], [3337.0, 3188.0, 777.0]);
        assert_eq!(to(step(away)), Some((gate, enemy, go.clone())));
        // The game is asked whether the shadow has been in a circle.
        assert!(hub.gate_watch().unwrap().flags.contains(&30082412));
        assert_eq!(to(step(by)), Some((gate, circle, lure.clone())));
        // It stays so on the way back past the place where it was not.
        assert_eq!(to(step(away)), Some((gate, circle, lure.clone())));
        // Another load: the shadow stands at its place again.
        hub.begin_load(None);
        assert_eq!(to(step(away)), Some((gate, enemy, go)));
        assert_eq!(to(step(by)), Some((gate, circle, lure)));
        // Dead: the door is open, the boss's fog is next.
        observe(&[30080542, 30082412, 30080540]);
        let fog = step([3374.4, 3254.0, 766.8]).expect("the fog");
        assert_eq!(fog.id, 30081800);
    }

    /// Testu's Rise in the running mod: the message, then beast after beast,
    /// each time its flag comes on, then the tower.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_way_leads_to_the_beasts_that_open_a_tower() {
        use crate::ways::WorldState;
        let dir = std::env::var_os("CODEX_CARIA_PATHS").unwrap().into();
        let tower = serde_json::json!([{"x":1833.0,"y":4405.0,"h":259.6}]);
        let hub = live_walk("beast-door", dir, tower);
        let observe = |flags: &[u32]| {
            let mut s = WorldState::observed();
            s.flags.extend(flags);
            hub.observe_world(&hub.gate_watch().unwrap(), s);
        };
        let mut f = Follower::default();
        let start = Instant::now();
        let mut step = |at: crate::paths::Point| {
            hub.publish(walking_at(at));
            path_step(&hub, &mut f, start);
            hub.path_view().path.expect("a path").blocked
        };
        let (message, beast) = ([1813.07, 4407.06, 254.11], [1822.21, 4366.84, 258.31]);
        let says = |b: &Option<crate::ways::Blocked>| b.as_ref().map(|b| (b.id, b.at));
        observe(&[]);
        let b = step([1740.7, 4434.6, 240.1]);
        assert_eq!(says(&b), Some((1035471210, message)));
        let asked = hub.gate_watch().unwrap().flags.clone();
        for flag in [1035472211, 1035470200, 1035470201, 1035470202] {
            assert!(asked.contains(&flag), "{flag}");
        }
        observe(&[1035472211]);
        let b = step([1812.0, 4407.0, 254.0]);
        assert_eq!(says(&b), Some((1035471210, beast)));
        assert_eq!(b.unwrap().text(Some(3.0)), "Hit the wise beast here.");
        observe(&[1035472211, 1035470202]);
        let b = step([1822.0, 4369.0, 257.8]);
        assert!(says(&b).is_some_and(|b| b.0 == 1035471210 && b.1 != beast));
        observe(&[1035470200, 1035470201, 1035470202, 1035470215]);
        assert!(step([1822.0, 4369.0, 257.8]).is_none());
    }

    // Reproduce the Academy lift snapshots. Only aggregate counts, control
    // instructions and the transition times survive in the log. Reconstruct
    // the two platform bits from the instructions, padding with inert flags.
    // Run against a copy of the installed graph with CODEX_ACADEMY_PATHS.
    #[test]
    fn academy_lift_replay() {
        use crate::ways::WorldState;
        let dir=std::env::var_os("CODEX_ACADEMY_PATHS").map(PathBuf::from).unwrap_or_else(||{
            let dir=test_dir("academy-lift-graph");
            let mut b=crate::paths::GraphBuilder::default();
            for h in [321.5,360.5] {
                for n in 0..=24{
                    let i=b.add_node([1808.75,4796.75+5.*n as f32,h]);
                    if n!=0{b.add_two_way(i-1,i);}
                }
            }
            std::fs::write(dir.join("overworld.bin"),b.finish(MapName::Overworld).to_bytes()).unwrap();
            std::fs::write(dir.join("links.json"),r#"[{
                "kind":"lift","entity":14001511,"two_way":true,
                "from":{"map":"overworld","at":[1808.7051,4796.669,359.777]},
                "to":{"map":"overworld","at":[1808.7051,4796.669,320.287]},
                "gate":{"kind":"lift","source":"platform","id":14001511,"flags":[],"at":[1808.7051,4796.669,359.777],
                    "lift":{"platform":14001510,"position":14000510,"moving":14000512,
                        "upper":[1802.4785,4800.574,360.577],"lower":[1814.7129,4792.5986,321.58615]}}
            }]"#).unwrap();
            dir
        });
        let target = if std::env::var_os("CODEX_ACADEMY_PATHS").is_some() {
            serde_json::json!([{"x":1780.4,"y":4904.6,"h":372.6}])
        } else {
            serde_json::json!([{"x":1808.75,"y":4906.75,"h":360.5}])
        };
        let hub = live_walk("academy-lift", dir, target);
        let watch = hub.gate_watch().unwrap();
        let observe = |count: u32, upper: bool, moving: bool| {
            let mut s = WorldState::observed();
            if upper {
                s.flags.insert(14000510);
            }
            if moving {
                s.flags.insert(14000512);
            }
            s.flags.extend(1..=count - s.flags.len() as u32);
            assert_eq!(s.flags.len(), count as usize);
            hub.observe_world(&watch, s);
        };
        let mut f = Follower::default();
        let start = Instant::now();
        let step = |f: &mut Follower, p: &Position| {
            hub.publish(p.clone());
            path_step(&hub, f, start);
            hub.update_guide(p);
        };
        let top = walking_at([1808.7, 4796.7, 360.5]);
        let bottom = walking_at([1808.7, 4796.7, 321.5]);
        observe(56, true, false);
        step(&mut f, &top);
        let first = check_line(&hub, &top);
        for count in [58, 57] {
            observe(count, true, false);
            check_line(&hub, &top);
            step(&mut f, &top);
            assert_eq!(check_line(&hub, &top).path_local, first.path_local);
        }
        hub.observe_world(&watch, WorldState::default());
        assert!(hub.guide_frame().unwrap().target.is_none());
        path_step(&hub, &mut f, start);
        for (count, upper, moving) in [(57, true, false), (57, false, true), (56, false, false)] {
            observe(count, upper, moving);
            step(&mut f, &bottom);
            let p = hub.path_view().path.unwrap();
            if upper || moving {
                let b = p.blocked.unwrap();
                assert_eq!(b.id, 14001511);
                let t = hub.guide_frame().unwrap().target.unwrap();
                assert!(!t.lift_exit);
                let player = hub
                    .guide
                    .lock()
                    .unwrap()
                    .mapper
                    .to_local(
                        crate::coords::BlockId::parse(&bottom.frame).unwrap(),
                        &bottom.global.unwrap(),
                    )
                    .unwrap();
                let shapes = guide::drawn(&t, player, &GuideSettings::default(), true);
                if moving {
                    assert!(b.says.contains("Wait"), "{b:?}");
                    assert_eq!(t.stop, Some(guide::Cue::Break));
                    assert!(shapes.is_empty());
                } else if b.action.as_ref().and_then(|a| a.control) == Some(b.at) {
                    assert_eq!(t.stop, Some(guide::Cue::Control));
                    assert!(t.control_local.is_some() && shapes.is_empty());
                } else {
                    assert!(std::env::var_os("CODEX_ACADEMY_PATHS").is_none(), "{b:?}");
                }
            } else {
                assert_eq!(p.via[0].kind, "lift");
            }
        }
        let landing = check_line(&hub, &bottom);
        assert!(landing.lift_exit);
        observe(58, true, true);
        check_line(&hub, &bottom);
        assert!(hub.path_view().path.is_none()); // no permission to board
        // In the middle, and at the platform's far corner.
        for [x, y, h] in [
            [1808.7, 4796.7, 322.],
            [1808.7, 4796.7, 330.],
            [1802.5, 4803., 335.],
            [1802.5, 4803., 340.],
            [1814.9, 4790.6, 350.],
            [1808.7, 4796.7, 358.],
        ] {
            let p = walking_at([x, y, h]);
            step(&mut f, &p);
            assert!(hub.path_view().path.is_none(), "searched from {x} {y} {h}");
            let ride = check_line(&hub, &p);
            assert!(ride.lift_exit);
            assert!(
                guide::drawn(&ride, ride.path_local[0], &GuideSettings::default(), true).is_empty()
            );
            assert_eq!(ride.path_local, landing.path_local);
            assert!(ride.path_local[0][1] > 355.);
        }
        observe(57, true, false);
        check_line(&hub, &top);
        step(&mut f, &top);
        let after = check_line(&hub, &top);
        assert!(!after.lift_exit && after.path_local.len() >= 2);
        assert_eq!(after.path_local.last(), landing.path_local.last());
        assert!(hub.path_view().path.unwrap().via.is_empty());
    }

    /// From the Academy staircase to the Spellproof Dried Liver, above
    /// Crystal Cave. The same fog must still close the cave's own path.
    #[test]
    #[ignore = "requires the rebuilt Academy graph in CODEX_ACADEMY_PATHS"]
    fn academy_crystal_cave_fog_replay() {
        let dir = PathBuf::from(std::env::var_os("CODEX_ACADEMY_PATHS").unwrap());
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(dir.clone()));
        let graph = graphs.raw(MapName::Overworld, &|_| {}).unwrap();
        let cave = graph.dungeon("m31_06").unwrap();
        let gates = graph.gates();
        let edges: Vec<_> = gates
            .edges
            .iter()
            .filter(|&&(_, _, k)| gates.gates[k as usize].id == 31061801)
            .collect();
        assert_eq!(edges.len(), 2);
        let mut world = crate::ways::WorldState::observed();
        let closed = graph.with_state(&world).unwrap();
        for &&(a, b, _) in &edges {
            assert!((cave.range[0]..cave.range[1]).contains(&a));
            assert!(graph.edges(a).contains(&b));
            assert!(!closed.edges(a).contains(&b));
        }
        let hub = live_walk(
            "academy-fog",
            dir,
            serde_json::json!([{"x":1818.2,"y":4880.2,"h":356.}]),
        );
        let watch = hub.gate_watch().unwrap();
        let p = walking_at([1859.5, 4855., 348.5]);
        hub.publish(p);
        hub.observe_world(&watch, world.clone());
        let mut f = Follower::default();
        let start = Instant::now();
        path_step(&hub, &mut f, start);
        let path = hub.path_view().path.unwrap();
        assert!(path.found && path.blocked.is_none() && path.points.len() > 4);
        world.flags.insert(31060800);
        let cleared = graph.with_state(&world).unwrap();
        for &(a, b, _) in edges {
            assert!(cleared.edges(a).contains(&b));
        }
        hub.observe_world(&watch, world);
        path_step(&hub, &mut f, start);
        let open = hub.path_view().path.unwrap();
        assert_eq!(open.points, path.points);
    }

    /// The first leg is still reachable when a later connection is closed.
    /// The recorded mounting sample has no position, so use the start node
    /// reproducing the 25-point, 180 m approach. The bridge position is
    /// mapped from the tracker frame after the jump.
    #[test]
    #[ignore = "requires the Academy graph in CODEX_ACADEMY_PATHS"]
    fn academy_spring_then_grand_lift() {
        let dir = PathBuf::from(std::env::var_os("CODEX_ACADEMY_PATHS").unwrap());
        let hub = live_walk(
            "academy-spring",
            dir,
            serde_json::json!([{"x":3831.2,"y":3723.9,"h":802.8}]),
        );
        let w = hub.gate_watch().unwrap();
        let mut f = Follower::default();
        let start = Instant::now();
        let approach = walking_at([2301., 4460.75, 241.5]);
        let bridge = walking_at([2089.904, 4325.586, 323.454]);
        for (i, (p, mounted)) in [
            (&approach, false),
            (&approach, true),
            (&approach, false),
            (&approach, true),
            (&bridge, true),
            (&bridge, false),
        ]
        .into_iter()
        .enumerate()
        {
            hub.publish(p.clone());
            let mut s = crate::ways::WorldState::observed();
            s.mounted = Some(mounted);
            s.count_item(crate::paths::asks::WHISTLE, 1);
            hub.observe_world(&w, s);
            if i != 0 && i != 4 {
                assert!(hub.path_view().path.unwrap().found);
                check_line(&hub, p);
            }
            path_step(&hub, &mut f, start);
            hub.update_guide(p);
            let t = check_line(&hub, p);
            let walk = hub.path_view().path.unwrap();
            let b = walk.blocked.unwrap();
            if i < 4 {
                let m = crate::paths::length(&walk.points);
                assert!((170. ..190.).contains(&m), "{m}");
                if mounted {
                    assert_eq!(walk.via.len(), 1);
                    assert_eq!(walk.via[0].kind, "spring");
                    assert_eq!(walk.parts.len(), 2);
                    assert_eq!(b.id, 1038501500);
                    assert_eq!(t.stop, Some(guide::Cue::Up));
                } else {
                    assert_eq!(walk.via[0].stance, Some(crate::ways::actions::MOUNT));
                }
            } else {
                assert_eq!(b.id, 1038501500);
                // Without the medallion there is nothing to do there.
                assert!(b.stance.is_none() && !b.go_only);
            }
        }
    }

    /// Finding 13: the owner's ride to the Cemetery Shade in the Caelid
    /// Catacombs. The path leads to the door and stays there, mounted or
    /// not, until the door is open, then on to the lever inside.
    #[test]
    #[ignore = "set CODEX_SHADE_PATHS to a paths directory beside items.json"]
    fn caelid_catacombs_door_replay() {
        let dir = PathBuf::from(std::env::var_os("CODEX_SHADE_PATHS").unwrap());
        let hub = live_walk(
            "shade",
            dir,
            serde_json::json!([{"name":"Cemetery Shade","x":5373.7,"y":7038.0,"h":24.2,"dungeon":"m30_15"}]),
        );
        let w = hub.gate_watch().unwrap();
        let mut f = Follower::default();
        let start = Instant::now();
        let world = |mounted, flags: &[u32]| {
            let mut s = crate::ways::WorldState::observed();
            s.mounted = Some(mounted);
            s.flags.extend(flags);
            hub.observe_world(&w, s);
        };
        let step = |f: &mut Follower, at: [f32; 3]| {
            let p = walking_at(at);
            hub.publish(p.clone());
            path_step(&hub, f, start);
            hub.update_guide(&p);
            let path = hub.path_view().path.unwrap();
            let t = hub.guide_frame().unwrap().target.unwrap();
            (path, t.closed.clone().unwrap_or_default())
        };
        let door = [5341.5, 7229., 54.5];
        // On the ground just before it.
        let at_door = |p: &crate::navigate::PathInfo| {
            let end = p.points.last().unwrap();
            let off = (end[0] - door[0]).hypot(end[1] - door[1]);
            assert!(off < 2.5 && (end[2] - door[2]).abs() < 1., "{end:?}");
        };
        let far = "Ride to the door of Caelid Catacombs.";
        for mounted in [false, true] {
            world(mounted, &[]);
            for at in [[5340., 7225., 126.], [5354.2, 7208.6, 126.7]] {
                let (p, says) = step(&mut f, at);
                assert!(p.found && p.ends_off_m.is_none() && !p.ends_short);
                at_door(&p);
                assert_eq!(p.blocked.unwrap().id, 1048363600);
                assert_eq!(
                    says,
                    if mounted {
                        far
                    } else {
                        "Go to the door of Caelid Catacombs."
                    }
                );
            }
        }
        // Down the whole way, with a jump off every tenth point.
        let ride = hub.path_view().path.unwrap().points;
        for (i, &q) in ride.iter().enumerate() {
            let up = if i % 10 == 5 { 7. } else { 0. };
            let (p, says) = step(&mut f, [q[0], q[1], q[2] + up]);
            assert!(p.found, "{i} {q:?}");
            at_door(&p);
            let rest = crate::navigate::rest_of(&p.points, q, true).unwrap();
            let near = "Dismount first. Open the door";
            assert_eq!(says, if rest > 15. { far } else { near }, "{i} {rest}");
        }
        // Beside the line and over it: where a search finds no ground or no
        // way (119 of these spots), the line stays.
        let mut lost = 0;
        let clock = std::cell::Cell::new(start);
        for q in ride.windows(2) {
            for k in 0..4 {
                let at = |x: f32, y: f32, h: f32| -> [f32; 3] {
                    let o = [x, y, h];
                    std::array::from_fn(|i| q[0][i] + k as f32 / 4. * (q[1][i] - q[0][i]) + o[i])
                };
                // On the door itself no line is left to keep.
                let here = at(0., 0., 0.);
                if (here[0] - door[0]).hypot(here[1] - door[1]) < 3. {
                    continue;
                }
                for o in [
                    [0., 0., 6.],
                    [10., 0., 0.],
                    [-10., 0., 0.],
                    [0., 10., 0.],
                    [0., -10., 0.],
                ] {
                    // A follower of its own starts from the line.
                    let mut f = Follower::default();
                    for at in [at(0., 0., 0.), at(o[0], o[1], o[2])] {
                        clock.set(clock.get() - Duration::from_secs(10));
                        hub.publish(walking_at(at));
                        path_step(&hub, &mut f, clock.get());
                        let p = hub.path_view().path.unwrap();
                        assert!(p.found, "{at:?} {:?}", p.reason);
                    }
                    lost += usize::from(f.kept_a_line());
                }
            }
        }
        assert!(lost > 20, "{lost}");
        let (mounted, _) = step(&mut f, door);
        at_door(&mounted);
        world(false, &[]);
        let (p, says) = step(&mut f, door);
        at_door(&p);
        assert_eq!(says, "Open the door");
        // The door opens: on to the lever, not to the gate it opens.
        world(false, &[1048368600]);
        for at in [door, [5337., 7225., 54.5]] {
            let (p, says) = step(&mut f, at);
            let b = p.blocked.unwrap();
            let [x, y, h] = b.lever.unwrap();
            let end = p.points.last().unwrap();
            assert_eq!(b.id, 30151540);
            assert!((end[0] - x).hypot(end[1] - y) < 3. && (end[2] - h).abs() < 1.);
            assert_eq!(says, "Go to the lever.");
        }
        let (_, says) = step(&mut f, [5321., 7096.5, 29.25]);
        assert_eq!(says, "Pull the lever before crossing");
    }

    /// A hill at height 60 over a small dungeon at 10, whose door stands
    /// at the hill's foot (finding 13).
    #[test]
    fn a_path_stays_at_a_dungeons_shut_door_and_over_a_jump() {
        use crate::ways::{Gate, GateKind, GateTable, WorldState};
        let root = test_dir("dungeon-door-graph");
        let dir = root.join("paths");
        std::fs::create_dir_all(&dir).unwrap();
        let mut b = crate::paths::GraphBuilder::default();
        // The hill (0..=20), its slope and foot (21..=40), the dungeon.
        for i in 0..=20 {
            b.add_node([1000. + 5. * i as f32, 1000., 60.]);
        }
        for i in 1..=20 {
            b.add_node([1100., 1000. + 5. * i as f32, 60. - 2.5 * i as f32]);
        }
        for i in 0..20 {
            b.add_node([1095. - 5. * i as f32, 1100. - 5. * i as f32, 10.]);
        }
        for i in 1..61 {
            b.add_two_way(i - 1, i);
        }
        let mut door = Gate::transition(GateKind::OneWay, 7, [1097.5, 1097.5, 10.], String::new());
        door.flags = vec![7];
        door.front = Some([std::f32::consts::FRAC_1_SQRT_2; 2]);
        b.set_gates(GateTable {
            edges: vec![(40, 41, 0), (41, 40, 0)],
            gates: vec![door],
            nodes: vec![],
        });
        std::fs::write(
            dir.join("overworld.bin"),
            b.finish(MapName::Overworld).to_bytes(),
        )
        .unwrap();
        std::fs::write(
            dir.join("paths.json"),
            r#"{"maps":{"overworld":{"legacy":{"m30_15_00_00":[41,61]}}}}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("items.json"),
            r#"{"dungeons":[{"id":"m30_15","name":"Test Catacombs","map":"overworld","x":1096,"y":1096,"h":10}]}"#,
        )
        .unwrap();
        let hub = live_walk(
            "dungeon-door",
            dir,
            serde_json::json!([{"x":1000,"y":1005,"h":10,"dungeon":"m30_15"}]),
        );
        let w = hub.gate_watch().unwrap();
        let mut f = Follower::default();
        let start = Instant::now();
        let mut world = WorldState::observed();
        world.mounted = Some(true);
        hub.observe_world(&w, world.clone());
        let step = |f: &mut Follower, at: [f32; 3], s: u64| {
            let p = walking_at(at);
            hub.publish(p.clone());
            path_step(&hub, f, start - Duration::from_secs(s));
            hub.update_guide(&p);
            let path = hub.path_view().path.unwrap();
            let t = hub.guide_frame().unwrap().target;
            (path, t.and_then(|t| t.closed.clone()).unwrap_or_default())
        };
        let foot = [1100., 1100., 10.];
        let (first, says) = step(&mut f, [1050., 1000., 60.], 0);
        assert_eq!(first.points.last(), Some(&foot));
        assert_eq!(first.blocked.as_ref().unwrap().id, 7);
        assert_eq!(says, "Ride to the door of Test Catacombs.");
        // High over the hill: no ground there, yet the line stays.
        let searches = f.searches;
        let (jump, _) = step(&mut f, [1055., 1000., 67.], 10);
        assert!(f.searches > searches);
        assert_eq!(jump, first);
        // Back on the ground it is followed as before.
        assert_eq!(step(&mut f, [1060., 1000., 60.], 20).0, first);
        // Far from it the old line is no help.
        assert!(!step(&mut f, [1300., 1000., 60.], 30).0.found);
        let (_, says) = step(&mut f, [1100., 1090., 15.], 40);
        assert_eq!(says, "Dismount first. Open the door");
        world.mounted = Some(false);
        hub.observe_world(&w, world.clone());
        let (p, says) = step(&mut f, foot, 50);
        assert_eq!(
            (p.points.last(), says.as_str()),
            (Some(&foot), "Open the door")
        );
        world.flags.insert(7);
        hub.observe_world(&w, world);
        let (p, _) = step(&mut f, foot, 60);
        assert!(p.blocked.is_none() && p.entrance.is_none());
        assert_eq!(p.points.last(), Some(&[1000., 1005., 10.]));
    }

    #[test]
    fn live_paths_wait_for_a_current_snapshot_and_expire_on_player_loss() {
        use crate::ways::WorldState;
        let hub = Hub::default();
        let map = MapName::Overworld;
        let dir = path_graph_dir("world-snapshot");
        let install = || {
            hub.set_live_paths(
                PathsStatus {
                    state: MapState::Ready,
                    maps: vec![map],
                    ..Default::default()
                },
                dir.clone(),
            )
        };
        install();
        let stale = hub.gate_watch().unwrap();
        assert!(hub.graph(map).0.is_none());
        assert!(hub.world().is_none());
        assert!(hub.path_view().world_epoch % 2 == 1);
        install();
        hub.observe_world(&stale, WorldState::fresh());
        assert!(!hub.take_world_state());
        assert!(hub.graph(map).0.is_none());
        let watch = hub.gate_watch().unwrap();
        hub.observe_world(&watch, WorldState::fresh());
        assert!(hub.graph(map).0.is_none());
        assert!(hub.take_world_state());
        assert!(hub.world_state().known);
        assert!(hub.graph(map).0.is_some());
        let first = hub.path_view().world_epoch;
        hub.observe_world(&watch, WorldState::fresh());
        assert!(!hub.take_world_state());
        assert_eq!(hub.path_view().world_epoch, first);
        hub.observe_world(&watch, WorldState::default());
        assert!(hub.graph(map).0.is_none());
        assert!(!hub.world_state().known);
        assert!(hub.take_world_state());
        assert!(hub.graph(map).0.is_none());
        hub.observe_world(&watch, WorldState::read([1], []));
        hub.observe_world(&watch, WorldState::read([2], []));
        assert!(hub.take_world_state());
        assert_eq!(hub.world_state(), WorldState::read([2], []));
        assert!(hub.path_view().world_epoch > first);
        let preview = Hub::default();
        preview.set_paths(Default::default(), Some(dir.clone()));
        assert!(preview.graph(map).0.is_some());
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
    fn a_walk_is_shown_and_saved_on_the_pc() {
        let dir = test_dir("walk-record");
        let hub = Hub::new();
        hub.attach_logbook(&dir);
        hub.set_character(Character::new(0, "Tester"));
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        assert_eq!(call(addr, "GET", "/api/logbook/record", "").0, 404);
        for i in 0..40u64 {
            let mut p = walking_at([1000. + i as f32, 1000., 5. + i as f32 * 0.1]);
            p.unix_ms = now_ms() - 10_000 + i * 200;
            hub.observe_logbook(Some(&p));
        }
        let near = |at: &str| {
            call(
                addr,
                "GET",
                &format!("/api/logbook/walk?map=overworld&{at}"),
                "",
            )
        };
        let (st, v) = near("x=1000&y=1001&r=8");
        assert_eq!((st, v["point"][1].as_f64()), (200, Some(1000.)));
        assert!(near("x=1000&y=1100&r=8").1["point"].is_null());
        assert_eq!(near("x=1000&y=NaN&r=8").0, 400);
        let (st, shown) = call(addr, "GET", "/api/logbook/record?hours=3", "");
        assert_eq!((st, &shown["walk_record"]), (200, &serde_json::json!(1)));
        assert_eq!(call(addr, "GET", "/api/logbook/record?hours=x", "").0, 400);
        hub.set_problem_report(crate::report::Source {
            log: dir.join("codex.log"),
            mod_dir: dir.clone(),
            data_dir: dir.clone(),
            version: "1.2.3",
        });
        let (st, saved) = call(addr, "POST", "/api/logbook/record?hours=3", "{}");
        assert_eq!(st, 200, "{saved}");
        let text = std::fs::read_to_string(saved["file"].as_str().unwrap()).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            shown
        );
        assert!(!text.contains("Tester"));
    }

    #[test]
    fn a_report_is_shown_then_saved_as_shown() {
        let hub = Hub::new();
        hub.attach_store(store("report"));
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        assert_eq!(call(addr, "GET", "/api/report", "").0, 404);
        let dir = path_graph_dir("report-files");
        let log = dir.join("a.log");
        std::fs::write(&log, "[1] Wayfarer’s Codex 1 loaded\n[2] at /home/jo/x\n").unwrap();
        hub.set_problem_report(crate::report::Source {
            log: log.clone(),
            mod_dir: dir.clone(),
            data_dir: dir.clone(),
            version: "1.2.3",
        });
        assert_eq!(call(addr, "POST", "/api/report", "{}").0, 404);
        hub.publish(pos(5.0));
        let (st, v) = call(addr, "GET", "/api/report", "");
        let text = v["text"].as_str().unwrap();
        assert_eq!(st, 200);
        assert!(text.starts_with("Wayfarer’s Codex 1.2.3 ("), "{text}");
        assert!(
            text.contains("Position: {") && text.contains("Path: {"),
            "{text}"
        );
        assert!(text.contains("at /home/<user>/x"), "{text}");
        // Saved as it was shown, whatever happened since.
        std::fs::write(&log, "other").unwrap();
        let (st, saved) = call(addr, "POST", "/api/report", r#"{"note":" up a wall "}"#);
        assert_eq!(st, 200, "{saved}");
        let file = std::fs::read_to_string(saved["file"].as_str().unwrap()).unwrap();
        assert_eq!(file, format!("What happened: up a wall\n\n{text}"));
        let place =
            serde_json::json!({ "map": { "name": "dlc", "x": 10.4, "y": 20.6 }, "block": "m20" });
        assert_eq!(
            report_place(&place, Some("Grace")),
            "dlc 10, 21, m20; next waypoint: Grace"
        );
        assert_eq!(
            report_place(&serde_json::Value::Null, None),
            "no live position"
        );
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
        // Travel (stage 60): a lit grace at the far corner. Asked for, the
        // leg there travels and the walk-only length comes along; not
        // asked for (old pages), the answer is as before.
        hub.set_places(PlacesData {
            list: Some(Arc::new(
                br#"{"places":[{"id":"b42","kind":"boss","flags":[530042],"dungeon":"m30_42"},
                    {"id":"g42","kind":"grace","map":"overworld","x":1200,"y":1000,"flags":[71042]},
                    {"id":"g43","kind":"grace","map":"overworld","x":1000,"y":1000,"flags":[71043],"dungeon":"m30_00"}]}"#
                    .to_vec(),
            )),
            ..Default::default()
        });
        hub.set_picked(vec![71042, 71043]);
        let far = r#"{"from":{"map":"overworld","x":1000,"y":1200},"points":[{"x":1200,"y":1000}]"#;
        let (code, o) = call(
            addr,
            "POST",
            "/api/path/order",
            &format!(r#"{far},"travel":true}}"#),
        );
        assert_eq!(code, 200, "{o}");
        assert_eq!(o["steps"][0]["warp"]["grace"], 42, "{o}");
        assert!(
            o["walk_only_m"].as_f64().unwrap() > o["length_m"].as_f64().unwrap()
                && o["travel_m"].as_f64() == Some(crate::order::WARP_M as f64),
            "{o}"
        );
        let (_, o) = call(addr, "POST", "/api/path/order", &format!("{far}}}"));
        assert!(
            o["steps"][0].get("warp").is_none() && o.get("walk_only_m").is_none(),
            "{o}"
        );
        // Add all can start from a dungeon point instead of the live player.
        // A lit destination does not allow leaving while the boss lives.
        for beaten in [false, true] {
            if beaten {
                hub.set_picked(vec![71042, 71043, 530042]);
            }
            let (code, route) = call(
                addr,
                "POST",
                "/api/path/order",
                r#"{"travel":true,
                "from":{"map":"overworld","x":1000,"y":1200,"dungeon":"m30_42"},
                "points":[{"x":1200,"y":1000}]}"#,
            );
            assert_eq!(code, 200);
            assert_eq!(route["steps"][0].get("warp").is_some(), beaten, "{route}");
        }
        hub.set_picked(vec![71042, 71043]);
        // A single new waypoint (stage 62): with travel, the leg to it
        // travels too; without (old pages), the answer is as before.
        let ins = r#"{"from":{"map":"overworld","x":1000,"y":1200},"points":[{"x":1000,"y":1150}],
            "insert":{"x":1200,"y":1000}"#;
        let (code, i) = call(
            addr,
            "POST",
            "/api/path/order",
            &format!(r#"{ins},"travel":true}}"#),
        );
        assert_eq!(code, 200, "{i}");
        assert_eq!(
            (&i["at"], &i["travel_in"]["grace"]),
            (&serde_json::json!(1), &serde_json::json!(42)),
            "{i}"
        );
        let (_, plain) = call(addr, "POST", "/api/path/order", &format!("{ins}}}"));
        assert_eq!(plain["at"], 1);
        assert!(
            plain.get("travel_in").is_none() && plain["added_m"].as_f64() > i["added_m"].as_f64(),
            "{plain}"
        );
        hub.set_picked(vec![71043]);
        let (code, later) = call(
            addr,
            "POST",
            "/api/path/order",
            r#"{"travel":true,"from":{"map":"overworld","x":1200,"y":1000},
            "points":[{"x":1000,"y":1200},{"x":1200,"y":1000}],
            "insert":{"x":1200,"y":1000,"grace":71042}}"#,
        );
        assert_eq!(code, 200);
        assert_eq!(later["at"], 0, "{later}");
        assert_eq!(later["travel_later"][0][0], 1, "{later}");
        assert_eq!(later["travel_later"][0][1]["grace"], 42, "{later}");
        hub.set_picked(vec![71042, 71043]);
        // A point on a small dungeon's living boss (at its spot in there)
        // beats it: travel out of that dungeon is free after that point.
        // With a second living boss not among the points, it is not.
        hub.set_places(PlacesData {
            list: Some(Arc::new(
                br#"{"places":[{"id":"b1","kind":"boss","map":"overworld","x":10,"y":10,"flags":[530000],
                        "dungeon":"m30_00","inner":[1500.5,1500.5,3]},
                    {"id":"b2","kind":"boss","map":"overworld","x":10,"y":10,"flags":[531000],
                        "dungeon":"m31_00","inner":[1600,1600,3]},
                    {"id":"b3","kind":"boss","map":"overworld","x":10,"y":10,"flags":[531001],
                        "dungeon":"m31_00","inner":[1700,1700,3]},
                    {"id":"g300000","kind":"grace","map":"overworld","x":10,"y":10,"h":5,"flags":[73000],
                        "dungeon":"m30_00","inner":[1450,1450,2]},
                    {"id":"g310000","kind":"grace","map":"overworld","x":10,"y":10,"flags":[73100],
                        "dungeon":"m31_00"}]}"#
                    .to_vec(),
            )),
            ..Default::default()
        });
        let points: Vec<OrderPoint> = serde_json::from_str(
            r#"[{"x":1400,"y":1400,"dungeon":"m30_00"},{"x":1500.5,"y":1500.5,"h":3,"dungeon":"m30_00"},
                {"x":1500.5,"y":1500.5},{"x":1600,"y":1600,"dungeon":"m31_00"}]"#,
        )
        .unwrap();
        let w = order_warps(&hub, &points, false);
        assert_eq!(
            w.boss_alive,
            vec!["m30_00".to_string(), "m31_00".to_string()]
        );
        assert_eq!(w.beaten_at, vec![("m30_00".to_string(), vec![1])]);
        // The lit grace inside a small dungeon whose boss lives is a travel
        // target (the game travels there, stage 62), at its spot in there;
        // one without a known spot is left out.
        hub.set_picked(vec![73000, 73100]);
        let w = order_warps(&hub, &points, false);
        assert_eq!(
            w.graces,
            vec![crate::order::WarpGrace {
                id: 300000,
                map: crate::coords::MapName::Overworld,
                x: 1450.0,
                y: 1450.0,
                h: Some(2.0),
                lit_at: None,
            }]
        );
        assert_eq!(w.boss_alive.len(), 2);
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

    /// The request line and the headers are read before the pairing
    /// check: they have a cap, and past it the answer is 431 and the
    /// connection is closed. A line that is no text is a 400.
    #[test]
    fn request_heads_have_a_cap() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        // Raw bytes; the answer as far as it came (the server may close
        // before all was sent).
        let raw = |bytes: Vec<u8>| {
            let mut s = TcpStream::connect(addr).unwrap();
            s.set_read_timeout(Some(HANGS)).unwrap();
            let _ = s.write_all(&bytes);
            let mut out = Vec::new();
            let _ = s.read_to_end(&mut out);
            String::from_utf8_lossy(&out).into_owned()
        };
        let long = "a".repeat(MAX_HEAD as usize + 10);
        // A request line without its end.
        let a = raw(format!("GET /{long}").into_bytes());
        assert!(a.starts_with("HTTP/1.1 431"), "{a:.80}");
        // Headers longer than the cap all together.
        let mut h = format!("GET / HTTP/1.1\r\nHost: {host}\r\n");
        while h.len() <= MAX_HEAD as usize {
            h.push_str("X-Filler: 0123456789012345678901234567890123456789\r\n");
        }
        let b = raw(format!("{h}\r\n").into_bytes());
        assert!(b.starts_with("HTTP/1.1 431"), "{b:.80}");
        // More than 100 headers.
        let many = "X-A: b\r\n".repeat(101);
        let c = raw(format!("GET / HTTP/1.1\r\nHost: {host}\r\n{many}\r\n").into_bytes());
        assert!(c.starts_with("HTTP/1.1 431"), "{c:.80}");
        // No text.
        let d = raw(b"GET /\xff\xfe HTTP/1.1\r\n\r\n".to_vec());
        assert!(d.starts_with("HTTP/1.1 400"), "{d:.80}");
        // An ordinary request still comes through, and the body limit
        // is as it was.
        assert!(get(addr, "/api/data", &host).starts_with("HTTP/1.1 "));
        let big = send(
            addr,
            &format!(
                "POST /api/routes HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                MAX_BODY + 1
            ),
        );
        assert!(big.starts_with("HTTP/1.1 413"), "{big}");
    }

    /// Waits until `n` connections are served.
    fn wait_served(hub: &Hub, n: usize) {
        let deadline = Instant::now() + HANGS;
        while hub.served.load(Ordering::SeqCst) != n {
            assert!(Instant::now() < deadline, "{:?}, not {n}", hub.served);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Above [`MAX_CONNECTIONS`], open event streams among them, a
    /// connection gets a 503 and is closed; one that ends makes room.
    #[test]
    fn too_many_connections_are_refused_until_one_ends() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let host = format!("localhost:{}", addr.port());
        let mut open: Vec<TcpStream> = (0..MAX_CONNECTIONS)
            .map(|_| {
                let mut s = TcpStream::connect(addr).unwrap();
                write!(s, "GET /events HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
                s
            })
            .collect();
        wait_served(&hub, MAX_CONNECTIONS);
        // More than are told so at once, each answered and closed.
        for _ in 0..MAX_REFUSALS + 4 {
            let a = get(addr, "/", &host);
            assert!(a.starts_with("HTTP/1.1 503"), "{a}");
            assert!(a.contains("Connection: close"), "{a}");
        }
        assert_eq!(hub.served.load(Ordering::SeqCst), MAX_CONNECTIONS);
        // The streams still run, and one page closed makes room.
        drop(open.pop());
        let deadline = Instant::now() + HANGS;
        let mut x = 0.0;
        while hub.served.load(Ordering::SeqCst) == MAX_CONNECTIONS {
            assert!(Instant::now() < deadline, "the slot was not given back");
            x += 1.0;
            hub.publish(pos(x));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(get(addr, "/", &host).starts_with("HTTP/1.1 200"));
        wait_served(&hub, MAX_CONNECTIONS - 1);
    }

    /// A slot comes back when the connection's thread panics, and when the
    /// client sends nothing and goes.
    #[test]
    fn a_slot_is_given_back_after_a_panic_and_a_silent_client() {
        let taken = Arc::new(AtomicUsize::new(0));
        let slot = Slot::take(&taken, 1).unwrap();
        assert!(Slot::take(&taken, 1).is_none());
        let crashed = std::thread::spawn(move || {
            let _slot = slot;
            panic!("a request that crashes (this test's own)");
        });
        assert!(crashed.join().is_err());
        assert_eq!(taken.load(Ordering::SeqCst), 0);
        assert!(Slot::take(&taken, 1).is_some());

        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let silent = TcpStream::connect(addr).unwrap();
        wait_served(&hub, 1);
        drop(silent);
        wait_served(&hub, 0);
    }

    /// Two ends of a connection.
    fn pair() -> (TcpStream, TcpStream) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        (client, l.accept().unwrap().0)
    }

    /// A client that sends a byte now and then does not keep its connection:
    /// the whole request has a time.
    #[test]
    fn a_request_that_trickles_in_ends() {
        let (mut client, server) = pair();
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let trickle = std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) && client.write_all(b"G").is_ok() {
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let started = Instant::now();
        let got = read_request(&server, Duration::from_millis(300));
        assert!(matches!(got, Err(ReadError::Io(_))));
        assert!(started.elapsed() < HANGS / 2);
        stop.store(true, Ordering::SeqCst);
        trickle.join().unwrap();
    }

    /// A client that asks for something large and does not take it is left
    /// after a while; one that reads slowly gets all of it.
    #[test]
    fn an_answer_nobody_reads_ends_and_a_slow_reader_gets_all() {
        let body = vec![7u8; 32 << 20];
        let (client, mut server) = pair();
        let got = write_in_parts(&mut server, &body, Duration::from_millis(200));
        assert!(got.is_err());
        drop(client);

        let body = vec![7u8; 8 << 20];
        let (mut client, mut server) = pair();
        let reader = std::thread::spawn(move || {
            let (mut n, mut buf) = (0, vec![0; 256 * 1024]);
            loop {
                match client.read(&mut buf).unwrap() {
                    0 => return n,
                    got => n += got,
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        write_in_parts(&mut server, &body, HANGS).unwrap();
        drop(server);
        assert_eq!(reader.join().unwrap(), body.len());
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
    fn sharing_with_partners_is_saved_and_the_page_is_told() {
        let dir = test_dir("coop-share");
        std::fs::write(dir.join("config.toml"), "[items]\nhidden = \"runes\"\n").unwrap();
        let hub = Hub::new();
        hub.attach_lan(Lan::open(&dir));
        hub.attach_guide(&dir);
        hub.set_coop_ready(true);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let (st, v) = call(addr, "GET", "/api/coop", "");
        assert_eq!(
            (st, &v["share"], &v["ready"]),
            (200, &false.into(), &true.into()),
            "nothing is shared until it is switched on"
        );
        for share in [true, false] {
            let body = format!("{{\"share\":{share}}}");
            let (st, v) = call(addr, "PUT", "/api/coop", &body);
            assert_eq!((st, &v["share"]), (200, &share.into()));
            assert_eq!(hub.coop_shares(), share);
            let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
            assert!(text.contains(&format!("share = {share}")));
            assert!(text.contains("hidden = \"runes\""));
            let again = Hub::new();
            again.attach_guide(&dir);
            assert_eq!(again.coop_shares(), share);
        }
        for bad in ["", "{}", r#"{"share":"no"}"#] {
            assert_eq!(call(addr, "PUT", "/api/coop", bad).0, 400, "{bad}");
        }
        assert_eq!(call(addr, "DELETE", "/api/coop", "").0, 405);
        let _ = std::fs::remove_dir_all(dir);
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

    /// How long a test waits for what has to come before it says that it
    /// hangs. No measure of speed: a busy computer takes its time.
    const HANGS: Duration = Duration::from_secs(60);

    /// Reads `(event, data)` pairs from an event stream until `stop` says so.
    fn read_events(
        reader: &mut BufReader<TcpStream>,
        mut stop: impl FnMut(&str, &serde_json::Value) -> bool,
    ) -> Vec<(String, serde_json::Value)> {
        let mut out = Vec::new();
        let mut event = String::new();
        let deadline = Instant::now() + HANGS;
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
            let end = Instant::now() + HANGS;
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
            // The next one only once this one is in: a position that comes
            // too soon takes the place of the one before, and a gap of 2 s
            // in the walk is not counted.
            let read = || {
                let l = hub.logbook.lock().unwrap();
                l.recorder.as_ref().and_then(|r| r.last_read())
            };
            let end = Instant::now() + HANGS;
            while read() != Some(t0 + i * 100) {
                assert!(Instant::now() < end, "position {i} is not read");
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        assert!(wait("/api/logbook", &|v| v["totals"]["walked_m"]
            .as_f64()
            .is_some_and(|m| m >= 29.0)));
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
        // A part of one still holds the whole of its moment.
        let e = json("/api/logbook/events?kinds=death%2Clevel&limit=1");
        let moment = e["events"].as_array().unwrap();
        let t = moment[0]["t"].as_u64().unwrap();
        assert!(moment.iter().all(|x| x["t"].as_u64().unwrap() == t));
        assert_eq!(
            moment.len(),
            json("/api/logbook/events?kinds=death%2Clevel")["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|x| x["t"].as_u64().unwrap() == t)
                .count()
        );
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
            serde_json::json!({"record": true, "trail": false, "journey": true, "kills": true, "critters": true, "walk": true})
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

    /// The writers save under their own locks (store, explored map,
    /// logbook, settings, guide, walls): the game's frame calls never wait
    /// for them, however long a save takes.
    #[test]
    fn frame_calls_never_wait_for_the_writers() {
        let hub = Hub::new();
        hub.attach_store(Store::open(&test_dir("frame-locks")));
        let held = Arc::new(std::sync::Barrier::new(2));
        let writer = {
            let (hub, held) = (hub.clone(), held.clone());
            std::thread::spawn(move || {
                let _store = hub.store.lock().unwrap();
                let _explored = hub.explored.lock().unwrap();
                let _logbook = hub.logbook.lock().unwrap();
                let _lan = hub.lan.lock().unwrap();
                let _guide = hub.guide.lock().unwrap();
                let _graphs = hub.graphs.lock().unwrap();
                held.wait();
                // A slow save.
                std::thread::sleep(Duration::from_millis(400));
            })
        };
        held.wait();
        let t = Instant::now();
        hub.publish(at_px(MapName::Overworld, 1000.0, 1000.0));
        hub.set_character(Character::new(0, "Tester"));
        let _ = hub.try_set_live(crate::logbook::Live::default());
        let _ = hub.guide_frame();
        let took = t.elapsed();
        writer.join().unwrap();
        assert!(
            took < Duration::from_millis(200),
            "the frame waited {took:?}"
        );
    }

    /// A crash in the progress thread's step costs that step: the thread
    /// goes on, the locks it held work again, and the log is not flooded.
    #[test]
    fn progress_survives_crashes() {
        use crate::explored::cell_of;
        static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
        fn keep(m: &str) {
            if m.starts_with("progress:") {
                LOG.lock().unwrap().push(m.into());
            }
        }
        let dir = test_dir("progress-crash");
        let hub = Hub::new();
        hub.set_log(keep);
        hub.attach_explored(&dir);
        *CRASH_PROGRESS.lock().unwrap() = Some((Arc::as_ptr(&hub) as usize, 20));
        start_progress(hub.clone()).unwrap();
        let end = Instant::now() + HANGS;
        while CRASH_PROGRESS
            .lock()
            .unwrap()
            .is_some_and(|(_, left)| left > 0)
        {
            assert!(Instant::now() < end, "the crashes did not come");
            std::thread::sleep(Duration::from_millis(5));
        }
        hub.set_character(Character::new(0, "Tester"));
        let cell = cell_of(1000.0, 1000.0).unwrap();
        let mut x = 1000.0;
        while !hub
            .explored_view()
            .0
            .maps
            .get(&MapName::Overworld)
            .is_some_and(|c| c.contains(&cell))
        {
            assert!(Instant::now() < end, "the progress thread stopped");
            // A new position each time (the same one is no news).
            x += 0.01;
            hub.publish(at_px(MapName::Overworld, x, 1000.0));
            std::thread::sleep(Duration::from_millis(20));
        }
        // Told at the 1st, 2nd, 3rd, 4th, 8th and 16th crash.
        assert_eq!(LOG.lock().unwrap().len(), 6, "{:?}", LOG.lock().unwrap());
    }

    #[test]
    fn explored_map_held_is_never_saved_over() {
        use crate::explored::{ExploredStore, cell_of};
        let dir = test_dir("explored-held");
        let who = Character::new(0, "Tester");
        let file = dir.join("explored").join(format!("{}.json", who.key));
        let mut old = Explored::default();
        old.walk(MapName::Overworld, 1000.0, 1000.0);
        ExploredStore::new(&dir).save(&who, &old).unwrap();
        let before = std::fs::read(&file).unwrap();
        if !crate::kept::hold_for_test(&file) {
            crate::kept::release_for_test(&file);
            eprintln!("skipped: files cannot be made unreadable here");
            return;
        }
        let hub = Hub::new();
        hub.attach_explored(&dir);
        hub.set_character(who.clone());
        hub.observe_explored(Some(&at_px(MapName::Overworld, 3000.0, 3000.0)));
        hub.save_explored();
        let (v, ..) = hub.explored_view();
        assert!(
            v.problem
                .as_deref()
                .is_some_and(|p| p.contains("could not be read")),
            "{:?}",
            v.problem
        );
        crate::kept::release_for_test(&file);
        assert_eq!(std::fs::read(&file).unwrap(), before, "saved over");
        // Readable again (at the next try): merged with the walk meanwhile.
        hub.explored.lock().unwrap().saved_at = None;
        hub.observe_explored(None);
        let (v, ..) = hub.explored_view();
        assert!(v.problem.is_none(), "{:?}", v.problem);
        let back = ExploredStore::new(&dir).load(&who.key).0;
        for (x, y) in [(1000.0, 1000.0), (3000.0, 3000.0)] {
            assert!(
                back.has(MapName::Overworld, cell_of(x, y).unwrap()),
                "{x},{y}"
            );
        }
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
            let end = Instant::now() + HANGS;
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
    fn an_idle_stream_sends_a_ping_the_page_can_see() {
        let hub = Hub::new();
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let mut s = TcpStream::connect(addr).unwrap();
        write!(
            s,
            "GET /events HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
            addr.port()
        )
        .unwrap();
        s.set_read_timeout(Some(KEEPALIVE + Duration::from_secs(10)))
            .unwrap();
        let mut reader = BufReader::new(s);
        // Nothing changes: after the first events comes a named event (a
        // comment line would be hidden from the page).
        let mut seen = Vec::new();
        let started = Instant::now();
        let ev = read_events(&mut reader, |e, _| {
            seen.push(e.to_string());
            e == "ping"
        });
        assert_eq!(ev.last().map(|e| e.0.as_str()), Some("ping"), "{seen:?}");
        assert!(started.elapsed() >= KEEPALIVE.saturating_sub(Duration::from_secs(1)));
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

    /// The items' gates over the event stream: the older stops of the route
    /// followed come with their items' flags, by the banner's own lookup,
    /// and nothing is known of a load until its pickups are read, also
    /// when they are the same as the last character's.
    #[test]
    fn the_gates_are_told_per_load_and_name_the_older_stops_items() {
        let hub = Hub::new();
        hub.attach_store(store("gates-stream"));
        let item = |name: &str| serde_json::json!([{"name": name, "n": 1, "id": 1, "t": 1}]);
        let open = |x: f32| serde_json::json!({"map": "overworld", "x": x, "y": 200.0, "h": 5.0});
        let list = serde_json::json!({
            "gates": [{"id": "key", "kind": "lock", "says": "Sealed", "how": "Sealed.", "flags": [[90]]}],
            "entries": [
                {"flag": 1, "items": item("Memory Stone"), "places": [open(100.)], "gates": ["key"]},
                {"flag": 2, "items": item("Crystal Staff"), "gates": ["key"],
                 "places": [{"dungeon": "m31_06", "inner": [50.0, 60.0, 7.0]}]},
                {"flag": 3, "items": item("Hood"), "places": [open(300.)], "gates": ["key"]},
                {"flag": 4, "items": item("Robe"), "places": [open(300.)], "gates": ["key"]}]});
        let status = ItemsStatus::new(ItemsState::Ready);
        hub.set_items(status, Some(Arc::new(list.to_string().into_bytes())));
        let id = hub
            .with_store(|s| {
                // Unnamed (spoiler-free), in a small dungeon, one of two on
                // the spot, and one that names its item.
                let new = serde_json::from_value(serde_json::json!({"name": "Old", "waypoints": [
                    {"name": "Item", "x": 100.0, "y": 200.0, "h": 5.0},
                    {"name": "Crystal Staff", "x": 50.0, "y": 60.0, "h": 7.0},
                    {"name": "Item", "x": 300.0, "y": 200.0, "h": 5.0},
                    {"name": "Robe", "x": 300.0, "y": 200.0, "h": 5.0, "items": [4]}]}))
                .unwrap();
                let r = s.create_route(&new).unwrap();
                s.set_active(Some(&r.id)).unwrap();
                r.id
            })
            .unwrap();
        let watch = hub.item_gate_watch().unwrap();
        let read = |hub: &Hub| hub.observe_item_gates(&watch, Some(Default::default()));
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let mut s = TcpStream::connect(addr).unwrap();
        let host = format!("localhost:{}", addr.port());
        write!(s, "GET /events HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut reader = BufReader::new(s);
        let mut next = || {
            let ev = read_events(&mut reader, |e, _| e == "gates");
            let (name, told) = ev.last().unwrap();
            assert_eq!(name, "gates", "nothing told");
            told.clone()
        };
        assert_eq!(next()["known"], false);
        // The gates are read, the pickups not yet.
        read(&hub);
        assert!(!hub.item_gate_state().known);
        hub.set_picked(vec![1]);
        let told = next();
        assert_eq!(told["known"], true);
        assert_eq!(told["route"], serde_json::json!(id));
        assert_eq!(told["stops"], serde_json::json!({"1": [1], "2": [2]}));
        // Another character: unknown until its own pickups are there, and
        // told although they are the same.
        hub.begin_load(None);
        assert_eq!(next()["known"], false);
        read(&hub);
        assert!(!hub.item_gate_state().known);
        let before = hub.revs();
        hub.set_picked(vec![1]);
        assert_ne!(before.items, hub.revs().items, "the streams are woken");
        assert_eq!(next()["known"], true);
        // The route is no longer followed: its stops go.
        hub.with_store(|s| s.set_active(None)).unwrap().unwrap();
        hub.data_changed();
        assert!(next().get("stops").is_none());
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
            "/api/walls",
            "/app.js",
            "/api/position",
            "/api/data",
            "/api/map",
            "/api/selftest",
            "/api/items",
            "/api/items/list",
            "/api/items/picked",
            "/api/items/settings",
            "/api/coop",
            "/api/coop/more?key=1",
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
            ("POST", "/api/walls", r#"{"here":true}"#),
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
        assert!(s["version"].is_null(), "no version for a stranger: {s}");
        let pc = json_body(&get(local, "/api/session", "localhost"));
        assert_eq!(pc["local"], true);
        assert_eq!(pc["version"], env!("CARGO_PKG_VERSION"));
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
        assert_eq!(s["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(status(&lan_req(lan, "GET", "/api/walls", &cookie, "")), 200);
        assert_eq!(
            status(&lan_req(
                lan,
                "POST",
                "/api/walls",
                &cookie,
                r#"{"here":true}"#
            )),
            409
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

    /// As many connections as a browser opens at once wait for the accept
    /// thread; none is refused.
    #[test]
    fn a_burst_of_connections_is_not_refused() {
        let (mine, _) = bind_listener("127.0.0.1:0".parse().unwrap(), true).unwrap();
        let addr = mine.local_addr().unwrap();
        // Nothing accepts them meanwhile.
        let open: Vec<_> = (0..40)
            .map(|_| TcpStream::connect_timeout(&addr, Duration::from_secs(5)))
            .collect();
        let refused = open.iter().filter(|c| c.is_err()).count();
        assert_eq!(refused, 0, "of {}", open.len());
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
        assert!(!observe_grace(
            &hub,
            &mut watch,
            &hub.save_look(),
            at,
            MapName::Overworld,
            6
        ));
        hub.set_picked(vec![71000, 520330]);
        assert!(!observe_grace(
            &hub,
            &mut watch,
            &hub.save_look(),
            at,
            MapName::Overworld,
            7
        ));
        hub.set_picked(vec![73103, 71000, 520330]);
        // Far away (another character's save loaded elsewhere): not yet.
        assert!(!observe_grace(
            &hub,
            &mut watch,
            &hub.save_look(),
            [5000.0, 5000.0],
            MapName::Overworld,
            8
        ));
        assert_eq!(next(&hub), Some(0));
        // That look forgot the unlit sighting: seen unlit again, then lit.
        hub.set_picked(vec![71000]);
        assert!(!observe_grace(
            &hub,
            &mut watch,
            &hub.save_look(),
            at,
            MapName::Overworld,
            9
        ));
        hub.set_picked(vec![71000, 73103]);
        assert!(observe_grace(
            &hub,
            &mut watch,
            &hub.save_look(),
            at,
            MapName::Overworld,
            10
        ));
        assert_eq!(next(&hub), Some(1));
        assert!(!observe_grace(
            &hub,
            &mut watch,
            &hub.save_look(),
            at,
            MapName::Overworld,
            11
        ));
        assert_eq!(next(&hub), Some(1));
    }

    #[test]
    fn the_routes_travel_ends_on_a_short_walk_not_a_short_line() {
        // Stage 72, finding 27: the travel waits while the walk from the
        // player is longer than the grace's (100 m), however near the
        // straight line; it ends on a walk not longer; and while the walk
        // is searched again the last answer holds (no flicker).
        let hub = Hub::new();
        hub.attach_store(store("guide-travel-walk"));
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-server-tests")
            .join("guide-travel-walk");
        hub.attach_guide(&dir);
        // The game allows travel (finding 31: a refused travel walks).
        hub.set_travel(Ok(()), None);
        assert!(hub.try_set_travel_now(Now::default()));
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        assert!(hub.try_set_graces(vec![crate::guide::Grace {
            id: 7,
            map: MapName::Overworld,
            x: 3691.0,
            y: 7217.0,
            h: None,
            name: Some("Church".into()),
            text_id: 0,
            discovered: true,
        }]));
        let (code, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"Walk","waypoints":[{"x":3691,"y":7157,"travel":{"grace":7,"foot_m":100,"after":0}}]}"#,
        );
        assert_eq!(code, 201, "{r}");
        call(addr, "POST", "/api/active", r#"{"route":"walk"}"#);
        let walk = |length_m: f32| crate::navigate::PathInfo {
            walk_nodes: Default::default(),
            target: crate::navigate::Target {
                route: "walk".into(),
                waypoint: 1,
                name: String::new(),
                map: MapName::Overworld,
                x: 3691.0,
                y: 7157.0,
                h: None,
                dungeon: None,
            },
            map: MapName::Overworld,
            from: [3761.0, 7157.0],
            found: true,
            reason: None,
            points: vec![[3761.0, 7157.0, 0.0], [3691.0, 7157.0, 0.0]],
            parts: Vec::new(),
            via: Vec::new(),
            ends_off_m: None,
            ends_short: false,
            no_way_in: false,
            entrance: None,
            out: None,
            length_m,
            risk_m: 0.0,
            straight_m: 70.0,
            millis: 0.1,
            seq: 1,
            corner: None,
            notes: Vec::new(),
            blocked: None,
            shorter_closed: None,
            world_state: false,
        };
        let mut p = Position::with_status(Status::Tracking, 5);
        p.frame = "m60_42_36_00".into();
        p.global = Some(crate::coords::px_to_global(
            MapName::Overworld,
            [3761.0, 7157.0],
            90.0,
        ));
        p.map = Some(MapPoint {
            name: MapName::Overworld,
            x: 3761.0,
            y: 7157.0,
            live: true,
        });
        let waits = |path: Option<crate::navigate::PathInfo>| {
            hub.set_path(path);
            hub.update_guide(&p);
            hub.guide_frame()
                .and_then(|f| f.target)
                .unwrap()
                .travel_offered()
                .is_some()
        };
        // 70 m straight, 60 m from the grace: by the line alone it waits.
        assert!(waits(None));
        // A 90 m walk is not longer than the grace's: the walk is led, and
        // stays led while it is searched again.
        assert!(!waits(Some(walk(90.0))));
        assert!(!waits(None));
        // A 400 m walk (round through a connection): the travel waits,
        // and still does while searched again.
        assert!(waits(Some(walk(400.0))));
        assert!(!waits(Some(walk(100.0))));
        // Over, it comes back only when it is worth it anew.
        assert!(!waits(Some(walk(190.0))));
        assert!(waits(Some(walk(400.0))));
        assert!(waits(None));
        // The way on foot stays lit beside it; it pauses, and stays so
        // through a search, once the travel saves much.
        let paused = || hub.guide_frame().unwrap().target.unwrap().travel_waits();
        assert!(!paused());
        assert!(waits(Some(walk(900.0))) && paused());
        assert!(waits(None) && paused());
        assert!(waits(Some(walk(400.0))) && !paused());
        // A refusal (finding 31) walks meanwhile but keeps the route's
        // travel as the answer held through the search: allowed again, it
        // waits at once.
        assert!(hub.try_set_travel_now(Now {
            refusal: Some(Refusal::Fighting)
        }));
        assert!(!waits(None));
        assert!(hub.try_set_travel_now(Now::default()));
        assert!(waits(None));
        let mut other = walk(10.0);
        other.target.waypoint = 2;
        assert!(waits(Some(other)));
        // No way on foot (unreachable): the travel waits.
        let mut none = walk(70.0);
        none.found = false;
        none.reason = Some("unreachable");
        assert!(!waits(Some(walk(90.0))));
        assert!(waits(Some(none)));
    }

    #[test]
    fn travel_from_the_academy_uses_the_full_walk_and_waits_through_a_search() {
        let hub = Hub::new();
        let mut store = store("travel-academy");
        let route = store
            .create_route(
                &serde_json::from_value(serde_json::json!({
                    "name":"Caria Manor", "waypoints":[{"x":1957.8,"y":3803.4,"h":316.7}]
                }))
                .unwrap(),
            )
            .unwrap();
        store.set_active(Some(&route.id)).unwrap();
        let target = Target::next(&store).unwrap();
        hub.attach_store(store);
        hub.set_travel(Ok(()), None);
        assert!(hub.try_set_travel_now(Now::default()));

        let map = MapName::Overworld;
        let ravine = [2113.8, 3980.9, 237.8];
        let isle = [1740.7, 4434.6, 240.1];
        let stone = [1957.8, 3803.4, 316.7];
        let grace = |id, name: &str, [x, y, h]: [f32; 3]| Grace {
            id,
            name: Some(name.into()),
            map,
            x,
            y,
            h: Some(h),
            text_id: 0,
            discovered: true,
        };
        assert!(hub.try_set_graces(vec![
            grace(62364901, "The Ravine", ravine),
            grace(62344701, "Sorcerer's Isle", isle),
        ]));
        let start = [1887., 4837., 465.];
        let p = walking_at(start);
        let mut path = Follower::default()
            .find(Here::of(&p).unwrap(), target, None, None, 0)
            .clone();
        path.found = true;
        path.reason = None;
        path.length_m = 1962.;
        let exit = [1887., 4803., 465.];
        path.points = vec![start, exit];
        path.via.push(crate::navigate::PathVia {
            kind: "gate",
            dir: "out",
            name: None,
            stance: None,
            step_off: None,
            needs: None,
            from: crate::paths::LinkEnd { map, at: exit },
            to: crate::paths::LinkEnd {
                map,
                at: [1887., 4800., 465.],
            },
        });
        let at = |p: &Position| {
            hub.update_guide(p);
            hub.guide_frame().unwrap().target.unwrap()
        };
        // Before any graph is available use the straight estimate.
        hub.set_path(Some(path.clone()));
        let t = at(&p);
        assert!(t.travel_waits());
        let told = guide::notice::line(&t).unwrap();
        assert!(told.starts_with("Travel to The Ravine, then 240 m on foot"));
        assert!(hub.try_set_travel_now(Now {
            refusal: Some(Refusal::Fighting)
        }));
        let t = at(&p);
        assert!(t.via_connection && !t.travel_waits());
        assert_eq!(t.walk_m, Some(34.));
        check_line(&hub, &p);
        assert!(hub.try_set_travel_now(Now::default()));

        // Two directed detours with the measured lengths. Also replay
        // against the actual graph when supplied for an offline check.
        let dir = std::env::var_os("CODEX_ACADEMY_PATHS")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let dir = test_dir("travel-graces");
                let mut b = crate::paths::GraphBuilder::default();
                let goal = b.add_node(stone);
                for (a, metres) in [(ravine, 1116.), (isle, 828.)] {
                    let direct = crate::paths::length(&[a, stone]);
                    let (x, y) = (stone[0] - a[0], stone[1] - a[1]);
                    let k = (metres * metres - direct * direct).sqrt() / (2. * x.hypot(y));
                    let bend = [
                        a[0] + x / 2. - k * y,
                        a[1] + y / 2. + k * x,
                        (a[2] + stone[2]) / 2.,
                    ];
                    let src = b.add_node(a);
                    let mid = b.add_node(bend);
                    b.add_edge(src, mid);
                    b.add_edge(mid, goal);
                }
                std::fs::write(dir.join("overworld.bin"), b.finish(map).to_bytes()).unwrap();
                dir
            });
        hub.set_paths(PathsStatus::default(), Some(dir));
        hub.graphs
            .lock()
            .unwrap()
            .set_state(crate::ways::WorldState::observed());
        for pending in [false, true, false] {
            hub.set_path((!pending).then(|| path.clone()));
            let t = at(&p);
            assert!(t.travel_waits(), "{t:?}");
            let f = t.fast_travel.as_ref().unwrap();
            assert_eq!((f.grace, f.foot_m), (62344701, None));
            assert!((f.distance_m - 828.).abs() < 2., "{f:?}");
            assert!(
                guide::notice::line(&t)
                    .unwrap()
                    .starts_with("Travel to Sorcerer's Isle, then 830 m on foot")
            );
        }
        // Changing the lit graces invalidates the choice. The Ravine's
        // known walk is over half the player's, even though it looks near:
        // it is suggested, and the way on foot is led to the gate.
        let mut sites = (*hub.guide.lock().unwrap().graces).clone();
        sites[1].discovered = false;
        assert!(hub.try_set_graces(sites.clone()));
        let t = at(&p);
        let f = t.fast_travel.as_ref().unwrap();
        assert!((f.distance_m - 1116.).abs() < 2., "{f:?}");
        assert!(t.via_connection && !t.travel_waits(), "{t:?}");
        check_line(&hub, &p);
        sites[1].discovered = true;
        assert!(hub.try_set_graces(sites));
        assert!(at(&p).travel_waits());
        // The player walked far enough to lose the big saving, then all of
        // it, then arrived at the grace. All must allow light on the walk.
        path.via.clear();
        for (from, metres, offered) in [
            (start, 1600., true),
            (start, 880., false),
            (isle, 828., false),
        ] {
            path.points = vec![from, stone];
            path.length_m = metres;
            hub.set_path(Some(path.clone()));
            let p = walking_at(from);
            let t = at(&p);
            assert_eq!(t.fast_travel.is_some(), offered, "{t:?}");
            assert!(!t.travel_waits());
            check_line(&hub, &p);
        }
    }

    #[test]
    fn a_player_shut_in_is_sent_to_the_grace_with_a_way() {
        // Rauh before the sealing tree can be burnt: 100 m from the stop
        // and no way out on foot. Whatever the walk ends at, the line names
        // the grace whose walk leads there, not a closed way.
        let hub = Hub::new();
        let mut store = store("travel-shut-in");
        let [start, near, far, stone] = [
            [2000., 2000., 100.],
            [2100., 2060., 100.],
            [2100., 1900., 100.],
            [2100., 2000., 100.],
        ];
        let route = store
            .create_route(
                &serde_json::from_value(serde_json::json!({
                    "name":"Rauh", "waypoints":[{"x":2100.0,"y":2000.0,"h":100.0}]
                }))
                .unwrap(),
            )
            .unwrap();
        store.set_active(Some(&route.id)).unwrap();
        let target = Target::next(&store).unwrap();
        hub.attach_store(store);
        hub.set_travel(Ok(()), None);
        assert!(hub.try_set_travel_now(Now::default()));
        let map = MapName::Overworld;
        let grace = |id, name: &str, [x, y, h]: [f32; 3]| Grace {
            id,
            name: Some(name.into()),
            map,
            x,
            y,
            h: Some(h),
            text_id: 0,
            discovered: true,
        };
        // The nearer one has no way there either.
        let sites = vec![grace(1, "Walled In", near), grace(2, "Rauh, East", far)];
        assert!(hub.try_set_graces(sites));
        let dir = test_dir("travel-shut-in-graph");
        let mut b = crate::paths::GraphBuilder::default();
        let nodes = [start, near, far, stone].map(|p| b.add_node(p));
        b.add_edge(nodes[2], nodes[3]);
        std::fs::write(dir.join("overworld.bin"), b.finish(map).to_bytes()).unwrap();
        hub.set_paths(PathsStatus::default(), Some(dir));
        hub.graphs
            .lock()
            .unwrap()
            .set_state(crate::ways::WorldState::observed());

        let p = walking_at(start);
        let mut path = Follower::default()
            .find(Here::of(&p).unwrap(), target, None, None, 0)
            .clone();
        let gate = |kind| crate::ways::Blocked {
            named: None,
            go: None,
            go_only: false,
            stance: None,
            action: None,
            inactive: false,
            leads_to: None,
            id: 1,
            kind,
            says: "Burn the sealing tree first.".into(),
            at: [2030., 2000., 100.],
            map: "overworld".into(),
            item: None,
            item_held: None,
            needs: Vec::new(),
            lever: None,
            descent: None,
            boss: None,
        };
        path.found = true;
        path.reason = None;
        path.length_m = 30.;
        path.points = vec![start, [2030., 2000., 100.]];
        let line = |path: Option<&crate::navigate::PathInfo>| {
            hub.set_path(path.cloned());
            hub.update_guide(&p);
            guide::notice::line(&hub.guide_frame().unwrap().target.unwrap()).unwrap_or_default()
        };
        let leaves = "Travel to Rauh, East, then 100 m on foot";
        path.blocked = Some(gate(crate::ways::GateKind::Event));
        let said = line(Some(&path));
        assert!(said.starts_with(leaves), "{said}");
        // The words hold while the walk is searched again.
        let said = line(None);
        assert!(said.starts_with(leaves), "{said}");
        let said = line(Some(&path));
        assert!(said.starts_with(leaves), "{said}");
        // Only the back of a door, or no way at all.
        path.blocked = None;
        path.no_way_in = true;
        let said = line(Some(&path));
        assert!(said.starts_with(leaves), "{said}");
        path.no_way_in = false;
        path.found = false;
        path.reason = Some("unreachable");
        let said = line(Some(&path));
        assert!(said.starts_with(leaves), "{said}");
        // No lit grace has a way either: nothing to travel to.
        let sites = (*hub.guide.lock().unwrap().graces).clone();
        let mut none = sites.clone();
        none[1].discovered = false;
        assert!(hub.try_set_graces(none));
        assert_eq!(line(Some(&path)), "");
        // A lift to call is no prison: ridden, it leads on.
        assert!(hub.try_set_graces(sites));
        let dir = test_dir("travel-lift-graph");
        let mut b = crate::paths::GraphBuilder::default();
        let nodes = [start, near, far, stone].map(|p| b.add_node(p));
        b.add_edge(nodes[2], nodes[3]);
        b.add_edge(nodes[0], nodes[3]);
        std::fs::write(dir.join("overworld.bin"), b.finish(map).to_bytes()).unwrap();
        hub.set_paths(PathsStatus::default(), Some(dir));
        path.found = true;
        path.reason = None;
        path.blocked = Some(gate(crate::ways::GateKind::Lift));
        assert_eq!(line(Some(&path)), "");
        let t = hub.guide_frame().unwrap().target.clone().unwrap();
        assert!(t.closed.is_some() && t.fast_travel.is_none(), "{t:?}");
    }

    #[test]
    fn a_closed_way_does_not_hide_the_routes_travel() {
        // Stage 60: the walk from here ends at a closed gate, but the
        // route travels past it, so the guide stays on the waypoint.
        let hub = Hub::new();
        hub.attach_store(store("guide-travel-closed"));
        hub.set_travel(Ok(()), None);
        assert!(hub.try_set_travel_now(Now::default()));
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-server-tests")
            .join("guide-travel-closed");
        hub.attach_guide(&dir);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        assert!(hub.try_set_graces(vec![crate::guide::Grace {
            id: 7,
            map: MapName::Overworld,
            x: 3690.0,
            y: 7160.0,
            h: None,
            name: Some("Church".into()),
            text_id: 0,
            discovered: true,
        }]));
        let (code, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"Far","waypoints":[{"x":3691,"y":7157,"travel":{"grace":7,"foot_m":10,"after":0}}]}"#,
        );
        assert_eq!(code, 201, "{r}");
        call(addr, "POST", "/api/active", r#"{"route":"far"}"#);
        hub.set_path(Some(crate::navigate::PathInfo {
            walk_nodes: Default::default(),
            target: crate::navigate::Target {
                route: "far".into(),
                waypoint: 1,
                name: String::new(),
                map: MapName::Overworld,
                x: 3691.0,
                y: 7157.0,
                h: None,
                dungeon: None,
            },
            map: MapName::Overworld,
            from: [3771.0, 7217.0],
            found: true,
            reason: None,
            points: vec![[3771.0, 7217.0, 0.0], [3760.0, 7217.0, 0.0]],
            parts: Vec::new(),
            via: Vec::new(),
            ends_off_m: None,
            ends_short: false,
            no_way_in: false,
            entrance: None,
            out: None,
            length_m: 11.0,
            risk_m: 0.0,
            straight_m: 100.0,
            millis: 0.1,
            seq: 1,
            corner: None,
            notes: Vec::new(),
            blocked: Some(crate::ways::Blocked {
                named: None,
                go: None,
                go_only: false,
                stance: None,
                action: None,
                inactive: false,
                leads_to: None,
                id: 1,
                kind: crate::ways::GateKind::Door,
                says: "Closed".into(),
                at: [3760.0, 7217.0, 0.0],
                map: "overworld".into(),
                item: None,
                item_held: None,
                needs: Vec::new(),
                lever: None,
                descent: None,
                boss: None,
            }),
            shorter_closed: None,
            world_state: false,
        }));
        let at = |x: f32, y: f32| {
            let mut p = Position::with_status(Status::Tracking, 5);
            p.frame = "m60_42_36_00".into();
            p.global = Some(crate::coords::px_to_global(
                MapName::Overworld,
                [x, y],
                90.0,
            ));
            p.map = Some(MapPoint {
                name: MapName::Overworld,
                x,
                y,
                live: true,
            });
            p
        };
        let target = |p: &Position| {
            hub.update_guide(p);
            hub.guide_frame().and_then(|f| f.target).unwrap()
        };
        let t = target(&at(3771.0, 7217.0));
        assert!(t.travel_waits() && t.closed.is_none(), "{t:?}");
        assert_eq!(t.px, [3691.0, 7157.0]);
        assert!(hub.try_set_travel_now(Now {
            refusal: Some(Refusal::Fighting)
        }));
        let t = target(&at(3771.0, 7217.0));
        assert!(!t.travel_waits() && t.closed.is_some());
        assert!(hub.try_set_travel_now(Now::default()));
        let mut site = hub.guide.lock().unwrap().graces[0].clone();
        site.discovered = false;
        assert!(hub.try_set_graces(vec![site]));
        let t = target(&at(3771.0, 7217.0));
        assert!(!t.travel_waits() && t.closed.is_some());
        assert!(t.fast_travel.as_ref().unwrap().name.is_none());
        // At the grace: the travel is over, and the gate leads again.
        let t = target(&at(3690.0, 7190.0));
        assert!(!t.travel_waits(), "{t:?}");
        assert_eq!(
            (t.closed.as_deref(), t.px),
            (Some("Closed"), [3760.0, 7217.0])
        );
        assert_eq!(t.stop, Some(guide::Cue::Stop));
        // A hidden wall (stage 67): the guide leads there too, without
        // the closed way's colour or mark.
        let mut path = hub.path_view().path.unwrap();
        path.blocked.as_mut().unwrap().kind = crate::ways::GateKind::Wall;
        hub.set_path(Some(path));
        let t = target(&at(3690.0, 7190.0));
        assert_eq!((t.closed.as_deref(), t.px), (None, [3760.0, 7217.0]));
        assert_eq!(t.stop, None);

        // The waypoint on another map, the gate before the way there leaves
        // this one: the light leads to the gate all the same.
        let (code, r) = call(
            addr,
            "POST",
            "/api/routes",
            r#"{"name":"Down","waypoints":[{"map":"underground","x":4646,"y":3433}]}"#,
        );
        assert_eq!(code, 201, "{r}");
        call(addr, "POST", "/api/active", r#"{"route":"down"}"#);
        let mut path = hub.path_view().path.unwrap();
        path.target.route = "down".into();
        path.target.map = MapName::Underground;
        path.blocked.as_mut().unwrap().kind = crate::ways::GateKind::Boss;
        hub.set_path(Some(path));
        let t = target(&at(3771.0, 7217.0));
        assert_eq!((t.map, t.px), (MapName::Overworld, [3760.0, 7217.0]));
        assert!(t.on_player_map && t.path.is_some() && t.closed.is_some());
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
            walk_nodes: Default::default(),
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
            no_way_in: false,
            entrance: None,
            out: None,
            length_m: 100.0,
            risk_m: 0.0,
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
            rest: Vec::new(),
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

        // When the path thread catches up, the drawing may replace the
        // onward bend. East and the approach retain their exact indices.
        let original = hub.path_view().path.unwrap();
        let mut north = original.clone();
        north.seq += 1;
        north.target.waypoint = 2;
        north.target.x = 3691.;
        north.target.y = 7157.;
        north.points.extend_from_slice(&leg[1..]);
        north.corner = Some(crate::navigate::Corner {
            at: c,
            keys_from: from,
            keys_at: at,
            passed: false,
        });
        let mut graph = crate::paths::GraphBuilder::default();
        for &point in &north.points {
            let i = graph.add_node(point);
            if i > 0 {
                graph.add_two_way(i - 1, i);
            }
        }
        let plan = drawing_plan(&graph.finish(north.map), &north);
        assert!(plan.locked[..c].iter().all(|&locked| locked));
        assert_eq!(plan.locked[c..], [false, false]);
        let mut pieces: Vec<_> = (0..c).map(|i| plan.original(i, "pin")).collect();
        pieces.push(crate::pull::Piece {
            first: c,
            last: c + 2,
            reason: "pull",
            points: vec![plan.points[c], plan.points[c + 2]],
            step: None,
            tiles: vec![crate::coords::BlockId::NONE],
        });
        hub.set_path(Some(north.clone()));
        hub.state.lock().unwrap().drawing = Some(Arc::new(crate::pull::Drawing { plan, pieces }));
        for passed in [false, true] {
            north.corner.as_mut().unwrap().passed = passed;
            hub.set_path(Some(north.clone()));
            hub.update_guide(&p);
            let shown = hub.guide_frame().unwrap().target.unwrap();
            assert_eq!(shown.path_corner, Some(c));
            assert_eq!(shown.corner_passed, passed);
            assert_eq!(shown.path_local[..=c], t.path_local[..=c]);
            assert_eq!(shown.path_local.len(), c + 2);
            assert_eq!(shown.path_local.last(), t.path_local.last());
            assert_eq!(shown.path.as_ref().unwrap().len(), c + 3);
        }
        hub.set_path(Some(original));
        assert!(hub.state.lock().unwrap().drawing.is_none());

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
            walk_nodes: Default::default(),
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
            no_way_in: false,
            entrance: None,
            out: None,
            length_m: 160.0,
            risk_m: 0.0,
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
            stance: None,
            step_off: None,
            kind: "lift",
            dir: "down",
            needs: None,
            name: None,
            from: end(MapName::Overworld, 3700.0, 7260.0, 12.0),
            to: end(MapName::Underground, 3700.0, 7260.0, -400.0),
        }];
        // A gate no ground is known behind: the light stands at the gate.
        let mut gate = down.clone();
        gate.parts.truncate(1);
        gate.via[0].kind = "portal";
        gate.via[0].dir = "across";
        hub.set_path(Some(gate));
        hub.update_guide(&p);
        let t = target(&hub);
        assert!(t.via_connection && t.path.is_some());
        assert_eq!((t.map, t.px), (MapName::Overworld, [3700.0, 7260.0]));
        hub.set_path(Some(down));
        hub.update_guide(&p);
        let t = target(&hub);
        assert!(t.via_connection && t.on_player_map);
        assert_eq!(t.stop, Some(guide::Cue::Down));
        assert_eq!((t.map, t.px), (MapName::Overworld, [3700.0, 7260.0]));
        assert_eq!(t.waypoint, 1, "still the route's waypoint");
        assert_eq!(t.path.as_ref().map(Vec::len), Some(2));
        assert!(t.local.is_some() && t.onward.is_empty());
    }

    #[test]
    fn a_page_of_0_5_7_with_the_old_ribbon_fields_still_saves_the_guide() {
        let hub = Hub::new();
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-server-tests/ribbon");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.toml"),
            "[guide]\ntrail = false\nground_ribbon = true\nribbon_opacity = 50\n",
        )
        .unwrap();
        hub.attach_guide(&dir);
        let addr = start("127.0.0.1:0", hub.clone(), ASSETS).unwrap();
        let (_, g) = call(addr, "GET", "/api/guide", "");
        assert!(g.get("ribbon_supported").is_none());
        let mut s = g["settings"].clone();
        assert_eq!(s["trail"], false);
        // A page left open across the update still sends the old fields.
        s["ground_ribbon"] = true.into();
        s["ribbon_opacity"] = 75.into();
        s["arrow"] = false.into();
        let put = |s: &serde_json::Value| call(addr, "PUT", "/api/guide", &s.to_string());
        assert_eq!(put(&s).0, 200);
        let (saved, errors) = GuideSettings::load(&dir);
        assert!(errors.is_empty());
        assert!(!saved.trail && !saved.arrow);
        assert!(hub.guide_settings().enabled);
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
        // A tab left open across an update may still send this key.
        s["pillar"] = false.into();
        s["color"] = "#00ff88".into();
        s["path_ahead_m"] = 30.into();
        s["fast_travel_m"] = 800.into();
        let (code, g) = call(addr, "PUT", "/api/guide", &s.to_string());
        assert_eq!(code, 200, "{g}");
        assert!(g["settings"].get("pillar").is_none());
        assert_eq!(g["settings"]["path_ahead_m"], 30);
        s["path_ahead_m"] = 81.into();
        assert_eq!(call(addr, "PUT", "/api/guide", &s.to_string()).0, 400);
        s.as_object_mut().unwrap().remove("path_ahead_m");
        let (code, g) = call(addr, "PUT", "/api/guide", &s.to_string());
        assert_eq!(code, 200);
        assert_eq!(g["settings"]["path_ahead_m"], 30);
        assert_eq!(hub.guide_frame().unwrap().settings.color, "#00ff88");
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(
            text.starts_with("[lan]\nenabled = false\n\n[guide]\n"),
            "{text}"
        );
        assert!(!text.contains("pillar") && text.contains("fast_travel_from_m = 800"));
        assert_eq!(g["settings"]["height_m"], 1.2);
        s["height_m"] = 0.8.into();
        assert_eq!(call(addr, "PUT", "/api/guide", &s.to_string()).0, 200);
        assert_eq!(hub.guide_frame().unwrap().settings.height_m, 0.8);
        s["height_m"] = 0.9.into();
        assert_eq!(call(addr, "PUT", "/api/guide", &s.to_string()).0, 400);
        s.as_object_mut().unwrap().remove("height_m");
        // The grace light's brightness: brighter by day until chosen; a
        // page from before the choice (no such field) leaves it there.
        assert_eq!(g["settings"]["brightness"], "day");
        assert!(text.contains("brightness = \"day\""), "{text}");
        s["brightness"] = "clear".into();
        let (code, g) = call(addr, "PUT", "/api/guide", &s.to_string());
        assert_eq!((code, &g["settings"]["brightness"]), (200, &"clear".into()));
        assert_eq!(g["settings"]["height_m"], 0.8);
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
            h: None,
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
            h: None,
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

    /// Stage 71: in a dungeon the 30 m are walked, not measured through
    /// the wall.
    #[test]
    fn a_stop_behind_a_wall_is_not_reached() {
        let mut g = crate::paths::GraphBuilder::default();
        // Two rooms 10 m apart, joined 100 m to the east.
        for y in [0., 10.] {
            for i in 0..11 {
                g.add_node([10. * i as f32, y, 5.]);
            }
        }
        for i in 0..10 {
            g.add_two_way(i, i + 1);
            g.add_two_way(i + 11, i + 12);
        }
        g.add_two_way(10, 21);
        let g = g.finish(MapName::Overworld);
        let w: crate::store::Waypoint =
            serde_json::from_str(r#"{"x":0.0,"y":10.0,"h":5.0}"#).unwrap();
        let walk = |from, w: &crate::store::Waypoint| {
            walks_to(&g, from, true, &[w], 30., &mut Default::default())[0]
        };
        assert!(!walk([0., 0., 5.], &w));
        assert!(walk([20., 10., 5.], &w));
        assert!(walk([0., 9., 5.], &w), "standing on it");
        assert!(
            !walk([0., 4., 5.], &w),
            "the ground here is the other room's"
        );
        // One search for several stops says the same of each.
        let other: crate::store::Waypoint =
            serde_json::from_str(r#"{"x":20.0,"y":0.0,"h":5.0}"#).unwrap();
        assert_eq!(
            walks_to(
                &g,
                [0., 0., 5.],
                true,
                &[&w, &other],
                30.,
                &mut Default::default()
            ),
            [false, true]
        );
    }

    /// Stage 71: a wall thinner than 8 m counts like any other; only where
    /// the graph has no ground does being 8 m away do.
    #[test]
    fn a_thin_wall_is_a_wall_and_missing_ground_is_none() {
        let mut g = crate::paths::GraphBuilder::default();
        g.add_node([0., 0., 5.]);
        g.add_node([0., 7., 5.]);
        g.add_node([100., 0., 5.]);
        let g = g.finish(MapName::Overworld);
        let stop = |x: f32, y: f32| -> crate::store::Waypoint {
            serde_json::from_value(serde_json::json!({"x": x, "y": y, "h": 5.0})).unwrap()
        };
        let walk = |from, w: &crate::store::Waypoint| {
            walks_to(&g, from, true, &[w], 30., &mut Default::default())[0]
        };
        assert!(!walk([0., 0., 5.], &stop(0., 7.)));
        // 14 m and more from any ground.
        assert!(walk([100., 0., 5.], &stop(107., 0.)), "its own ground");
        assert!(walk([120., 0., 5.], &stop(127., 0.)), "no ground at all");
        assert!(!walk([120., 0., 5.], &stop(129., 0.)), "nor near");
    }

    /// A hub with one followed route, an item list with a Rune Arc (flag
    /// 7) at x 3600, and one look at the route from `x` on that line.
    struct Walked {
        hub: Arc<Hub>,
        route: String,
        watch: StopWatch,
    }

    impl Walked {
        const LIST: &'static [u8] = br#"{"entries":[{"flag":7,"source":"treasure",
            "items":[{"name":"Rune Arc","n":1,"id":190,"t":1}],
            "places":[{"map":"overworld","x":3600.0,"y":7300.0,"h":100.0}]}]}"#;

        fn new(tag: &str, waypoints: serde_json::Value) -> Walked {
            let hub = Hub::new();
            hub.attach_store(Store::open(&test_dir(tag)));
            let new =
                serde_json::from_value(serde_json::json!({"name": tag, "waypoints": waypoints}))
                    .unwrap();
            let route = hub
                .with_store(|s| {
                    let r = s.create_route(&new).unwrap();
                    s.set_active(Some(&r.id)).unwrap();
                    r.id
                })
                .unwrap();
            Walked {
                hub,
                route,
                watch: Default::default(),
            }
        }

        fn list(self) -> Walked {
            let status = ItemsStatus {
                state: ItemsState::Ready,
                ..Default::default()
            };
            self.hub
                .set_items(status, Some(Arc::new(Self::LIST.to_vec())));
            self
        }

        fn look(&mut self, x: f32) -> bool {
            let mut p = at_px(MapName::Overworld, x, 7300.);
            p.unix_ms = x as u64;
            self.hub.publish(p);
            self.look_again(x)
        }

        /// A look without a new position from the game.
        fn look_again(&mut self, x: f32) -> bool {
            let height = crate::store::Height {
                h: Some(100.),
                ..Default::default()
            };
            let (p, save) = (self.hub.latest().unwrap(), self.hub.save_look());
            let (at, map) = ([x, 7300.], MapName::Overworld);
            observe_stops(&self.hub, &mut self.watch, &save, &p, at, map, height)
        }

        /// The waypoints done, in order; a skipped one negative.
        fn done(&self) -> Vec<i32> {
            let r = self.hub.with_store(|s| s.route(&self.route).unwrap());
            let sign = |s| match s {
                crate::store::DoneState::Reached => 1,
                crate::store::DoneState::Skipped => -1,
            };
            r.unwrap()
                .progress
                .iter()
                .map(|d| sign(d.state) * d.waypoint as i32)
                .collect()
        }
    }

    fn rune_arc() -> serde_json::Value {
        serde_json::json!({"name": "Rune Arc", "x": 3600.0, "y": 7300.0, "h": 100.0, "items": [7]})
    }

    fn spot_at(x: i32) -> serde_json::Value {
        serde_json::json!({"name": "Point", "x": x, "y": 7300.0, "h": 100.0})
    }

    /// Stage 71: another character's save ticks nothing off, neither by
    /// its flags nor by what the last one had.
    #[test]
    fn another_character_does_not_finish_an_item_stop() {
        let who = |slot, name| Character::new(slot, name);
        // The first left it, the second has it and loads 100 m away.
        let mut w = Walked::new("other-has-it", serde_json::json!([rune_arc()])).list();
        w.hub.begin_load(Some(&who(0, "A")));
        w.hub.set_picked(vec![]);
        assert!(!w.look(3500.));
        w.hub.begin_load(None);
        w.hub.begin_load(Some(&who(1, "B")));
        w.hub.set_picked(vec![7]);
        assert!(!w.look_again(3500.), "still the first one's position");
        assert!(!w.look(3500.));
        assert!(w.done().is_empty());
        // At its spot what the second already has counts.
        assert!(w.look(3600.));
        assert_eq!(w.done(), [1]);

        // The first has it, the second loads at it, its flags not read yet.
        let mut w = Walked::new("other-lacks-it", serde_json::json!([rune_arc()])).list();
        w.hub.begin_load(Some(&who(0, "A")));
        w.hub.set_picked(vec![7]);
        assert!(!w.look(3200.));
        w.hub.begin_load(Some(&who(1, "B")));
        assert!(!w.look(3600.));
        w.hub.set_picked(vec![]);
        assert!(!w.look(3600.));
        assert!(w.done().is_empty());
        // The same character loads again: what was seen of it stays.
        w.hub.begin_load(Some(&who(1, "B")));
        assert!(!w.look(3600.));
        w.hub.set_picked(vec![7]);
        assert!(w.look(3650.));
        assert_eq!(w.done(), [1]);

        // A read without the gathered pickups says nothing about them.
        let mut w = Walked::new("gathered", serde_json::json!([rune_arc()])).list();
        let list = String::from_utf8(Walked::LIST.to_vec()).unwrap();
        w.hub.set_items(
            w.hub.items(),
            Some(Arc::new(list.replace("treasure", "gathering").into_bytes())),
        );
        w.hub.set_picked_of(vec![7], false, true);
        assert!(!w.look(3600.));
        w.hub.set_picked_of(vec![7], true, true);
        assert!(w.look(3600.));
    }

    /// Stage 71: picked up before the first look at the save, or just
    /// before leaving: it counts, the player need not come back.
    #[test]
    fn a_pickup_before_the_first_read_counts_after_leaving() {
        let stops = serde_json::json!([spot_at(3000), spot_at(3100), spot_at(3200), rune_arc()]);
        let mut w = Walked::new("poll-late", stops.clone()).list();
        assert!(!w.look(3600.), "not read yet");
        assert!(w.look(3000.));
        w.hub.set_picked(vec![7]);
        assert!(w.look(3100.));
        assert_eq!(w.done(), [1, 4]);
        assert!(w.look(3100.));
        assert!(w.look(3200.));
        assert_eq!(w.done(), [1, 4, 2, 3]);

        // Read as still there with the player at it, picked up when they
        // are already far away.
        let mut w = Walked::new("poll-far", stops.clone()).list();
        w.hub.set_picked(vec![]);
        assert!(!w.look(3600.));
        w.hub.set_picked(vec![7]);
        assert!(w.look(5000.));
        assert_eq!(w.done(), [4]);

        // Far away all the time: it waits until the player is near.
        let mut w = Walked::new("poll-never", stops).list();
        w.hub.set_picked(vec![]);
        assert!(!w.look(5000.));
        w.hub.set_picked(vec![7]);
        assert!(!w.look(5000.));
        assert!(!w.look(5000.));
        assert!(w.look(3500.));
        assert_eq!(w.done(), [4]);
    }

    /// Stage 71: a stop made before waypoints knew their items waits while
    /// the item list is missing or not readable; it is not ticked off for
    /// being near, and not skipped.
    #[test]
    fn an_older_stop_waits_for_the_item_list() {
        let old = serde_json::json!({"name": "Rune Arc", "x": 3600.0, "y": 7300.0, "h": 100.0});
        let boss = serde_json::json!({"name": "Boss", "x": 3700.0, "y": 7300.0, "h": 100.0});
        let click = serde_json::json!({"name": "", "x": 3800.0, "y": 7300.0});
        let stops = serde_json::json!([old, boss, click]);
        let waiting = |w: &Walked| {
            let status = ItemsStatus::new(ItemsState::Waiting);
            w.hub.set_items(status, None);
        };
        let mut w = Walked::new("list-late", stops.clone());
        waiting(&w);
        assert!(!w.look(3600.));
        assert!(!w.look(3700.));
        assert!(w.look(3800.));
        assert_eq!(w.done(), [3], "a click on the map is no item");
        let failed = ItemsStatus::new(ItemsState::Failed);
        w.hub
            .set_items(failed, Some(Arc::new(b"not a list".to_vec())));
        assert!(!w.look(3600.));
        // The list says which is which: the boss was passed, the item is
        // still there.
        let mut w = w.list();
        w.hub.set_picked(vec![]);
        assert!(w.look(3300.));
        assert!(!w.look(3600.));
        assert_eq!(w.done(), [3, 2]);
        w.hub.set_picked(vec![7]);
        assert!(w.look(3600.));
        assert_eq!(w.done(), [3, 2, 1]);

        // Picked up before the list was there: it counts from afar.
        let mut w = Walked::new("list-late-picked", stops.clone());
        waiting(&w);
        assert!(!w.look(3600.));
        let mut w = w.list();
        w.hub.set_picked(vec![7]);
        assert!(w.look(3300.));
        assert_eq!(w.done(), [1]);

        // No item list at all: what stands on a place with its name is no
        // item.
        let mut w = Walked::new("no-list", stops.clone());
        waiting(&w);
        let places = br#"{"places":[{"name":"Boss","x":3700.0,"y":7300.0,"h":100.0}]}"#;
        w.hub.set_places(PlacesData {
            list: Some(Arc::new(places.to_vec())),
            ..Default::default()
        });
        assert!(!w.look(3600.));
        assert!(w.look(3700.));
        assert_eq!(w.done(), [2]);

        // Items not followed at all: the distance rule, as ever.
        let mut w = Walked::new("items-off", stops);
        assert!(w.look(3600.));
        assert_eq!(w.done(), [1]);
    }

    /// Stage 71: an item picked up out of order does not let the next
    /// stop skip all before it.
    #[test]
    fn an_item_out_of_order_skips_nothing() {
        let mut stops: Vec<_> = [3000, 3100, 3200, 3300, 3400, 3500, 3580]
            .map(spot_at)
            .to_vec();
        stops.push(rune_arc());
        let mut w = Walked::new("skip-ahead", serde_json::json!(stops)).list();
        w.hub.set_picked(vec![]);
        assert!(!w.look(3600.));
        w.hub.set_picked(vec![7]);
        assert!(w.look(3600.));
        assert!(!w.look(3600.), "the stop 20 m away is not among the next");
        assert_eq!(w.done(), [8]);
        // The bound of one look stays: the third next, two skipped.
        assert!(w.look(3200.));
        assert_eq!(w.done(), [8, -1, -2, 3]);
    }

    /// Stage 71: another route is followed, or the route is edited, while
    /// a look at it is under way. What it found is not written to either,
    /// and the pickup is not lost.
    #[test]
    fn a_look_at_one_route_ticks_nothing_off_another() {
        let hub = Hub::new();
        hub.attach_store(Store::open(&test_dir("look-race")));
        let status = ItemsStatus {
            state: ItemsState::Ready,
            ..Default::default()
        };
        hub.set_items(status, Some(Arc::new(br#"{"entries":[]}"#.to_vec())));
        let route = |name: &str, x: f32, flag: u32| {
            let new = serde_json::from_value(serde_json::json!({"name": name, "waypoints": [
                {"name": name, "x": x, "y": 7300.0, "h": 100.0, "items": [flag]}]}))
            .unwrap();
            hub.with_store(|s| s.create_route(&new).unwrap().id)
                .unwrap()
        };
        let (a, b) = (route("a", 3600., 7), route("b", 600., 8));
        let follow = |id: &str| hub.with_store(|s| s.set_active(Some(id)).unwrap());
        let done = |id: &str| {
            hub.with_store(|s| s.route(id).unwrap().progress.len())
                .unwrap()
        };
        let mut watch = StopWatch::default();
        let p = at_px(MapName::Overworld, 3600., 7300.);
        let look = |watch: &mut StopWatch| {
            let height = crate::store::Height {
                h: Some(100.),
                ..Default::default()
            };
            look_at_stops(
                &hub,
                watch,
                &hub.save_look(),
                &p,
                [3600., 7300.],
                MapName::Overworld,
                height,
            )
        };
        follow(&a);
        hub.set_picked(vec![]);
        assert!(look(&mut watch).is_none());
        hub.set_picked(vec![7]);
        // The store is free while the look is worked out, and b is chosen.
        let (seen, new) = look(&mut watch).unwrap();
        follow(&b);
        assert!(!keep_stops(&hub, &mut watch, &seen, new));
        assert_eq!((done(&a), done(&b)), (0, 0));
        // Edited meanwhile: the same.
        follow(&a);
        let (seen, new) = look(&mut watch).unwrap();
        hub.with_store(|s| {
            let mut r = s.route(&a).unwrap();
            r.waypoints[0].name = "Other".into();
            let edit = serde_json::from_value(
                serde_json::json!({"rev": r.rev, "name": "a", "waypoints": r.waypoints}),
            )
            .unwrap();
            s.update_route(&a, &edit).unwrap();
        });
        assert!(!keep_stops(&hub, &mut watch, &seen, new));
        assert_eq!(done(&a), 0);
        let (seen, new) = look(&mut watch).unwrap();
        assert!(keep_stops(&hub, &mut watch, &seen, new));
        assert_eq!((done(&a), done(&b)), (1, 0));
    }

    /// Stage 71: a route made before waypoints knew their items. Passing
    /// an item ticks nothing off; picking it up does, with the list known
    /// and the pickup seen.
    #[test]
    fn an_older_routes_item_stop_goes_when_picked_up() {
        let hub = Hub::new();
        hub.attach_store(Store::open(&test_dir("older-item-stop")));
        let list = br#"{"entries":[{"flag":7,"source":"treasure",
            "items":[{"name":"Rune Arc","n":1,"id":190,"t":1}],
            "places":[{"map":"overworld","x":3600.0,"y":7300.0,"h":100.0}]}]}"#;
        let status = ItemsStatus {
            state: ItemsState::Ready,
            ..Default::default()
        };
        hub.set_items(status, Some(Arc::new(list.to_vec())));
        hub.with_store(|s| {
            let new = serde_json::from_value(serde_json::json!({"name": "Old", "waypoints": [
                {"name": "Rune Arc", "x": 3600.0, "y": 7300.0, "h": 100.0},
                {"name": "Spot", "x": 3605.0, "y": 7300.0}]}))
            .unwrap();
            let r = s.create_route(&new).unwrap();
            s.set_active(Some(&r.id)).unwrap();
        });
        let mut watch = StopWatch::default();
        let p = at_px(MapName::Overworld, 3600., 7300.);
        let height = crate::store::Height {
            h: Some(100.),
            ..Default::default()
        };
        let mut look = || {
            let map = MapName::Overworld;
            observe_stops(
                &hub,
                &mut watch,
                &hub.save_look(),
                &p,
                [3600., 7300.],
                map,
                height,
            )
        };
        let next = || {
            hub.with_store(|s| s.next_waypoint().map(|n| n.waypoint.id))
                .flatten()
        };
        // The save not read yet: the plain stop only.
        assert!(look());
        assert_eq!(next(), Some(1));
        hub.set_picked(vec![]);
        assert!(!look());
        hub.set_picked(vec![7]);
        assert!(look());
        assert_eq!(next(), None);
    }
}
