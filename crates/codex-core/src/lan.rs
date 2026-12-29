//! LAN access: the on/off setting, pairing codes, paired devices, the PC's
//! LAN addresses and the pairing QR code.
//!
//! Files in the data folder (`wayfarers_codex/`):
//!
//! - `config.toml`: `[lan] enabled = true|false`, changed from the PC's
//!   page. Only that line is rewritten; anything else in the file stays.
//! - `devices.json`: paired devices: id, name, paired-at, last-seen and the
//!   SHA-256 of the device's token. The token itself is never stored.
//!   Written through a `.tmp` file and a rename; an unreadable file is set
//!   aside (`devices.json.unreadable`), never overwritten, and reported.
//!
//! Pairing: a 6-digit code from the OS random source, shown on the PC's
//! page. It is renewed after each successful pairing and every 10 minutes.
//! Wrong codes are counted until the player acts on the PC (new code, LAN
//! switched on, a pairing): after 5 the code is void and pairing pauses
//! until the player asks for a new code. So a guesser gets at most 5 tries
//! (out of a million codes) per action of the player. A paired device gets
//! a random 256-bit token (its cookie) and stays paired until removed.
//!
//! This module holds no locks and opens no sockets except the address
//! probe; the server keeps a `Lan` behind its own mutex.

use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::store::write_atomic;

/// How long a pairing code is valid.
pub const CODE_LIFETIME_MS: u64 = 10 * 60 * 1000;
/// Wrong codes before pairing pauses.
pub const MAX_TRIES: u32 = 5;
pub const MAX_DEVICES: usize = 32;
pub const MAX_DEVICE_NAME_CHARS: usize = 40;
/// The cookie that carries a device's token.
pub const COOKIE: &str = "codex_device";
/// Browsers keep a cookie for at most 400 days; the page renews it on
/// every visit (`/api/session`).
pub const COOKIE_MAX_AGE_S: u64 = 400 * 24 * 3600;
pub const DEVICES_FORMAT: &str = "wayfarers-codex-devices";
/// `last_seen` is written to disk at most this often per device.
const LAST_SEEN_SAVE_MS: u64 = 60 * 1000;

/// A paired phone or tablet, as stored in `devices.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub token_sha256: String,
    pub paired_ms: u64,
    pub last_seen_ms: u64,
}

/// A paired device as the PC's page sees it (no token hash).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub paired_ms: u64,
    pub last_seen_ms: u64,
}

#[derive(Serialize, Deserialize)]
struct DevicesFile {
    format: String,
    version: u32,
    devices: Vec<Device>,
}

/// Why pairing does not take codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Paused {
    /// 5 wrong codes were entered.
    WrongCodes,
    /// The OS random source failed.
    NoRandom,
    /// `devices.json` could not be read and is left alone.
    DevicesFile,
}

/// What the game runs on, for the firewall hint on the Devices tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    /// Windows itself: Winsock rules and Windows Defender Firewall, which
    /// asks the player once when the game first listens on the network.
    Windows,
    /// Wine or Proton on Linux: Linux sockets and the Linux firewall.
    Wine,
    /// Linux itself (the tests).
    #[default]
    Linux,
}

/// The LAN state for the PC's page (`GET /api/lan`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LanView {
    pub enabled: bool,
    pub port: u16,
    /// Where the game runs, so the page gives the right firewall hint.
    pub platform: Platform,
    /// Addresses to type on the phone, most likely first.
    pub addresses: Vec<String>,
    /// The listener could not be switched (port in use, ...).
    pub listen_error: Option<String>,
    pub code: Option<String>,
    pub code_expires_ms: Option<u64>,
    pub now_ms: u64,
    pub paused: Option<Paused>,
    pub wrong_tries: u32,
    pub max_tries: u32,
    pub devices: Vec<DeviceView>,
    pub problems: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum PairError {
    Off,
    Paused(Paused),
    /// Wrong or expired code; tries left before pairing pauses.
    WrongCode(u32),
    BadName(String),
    TooManyDevices,
    Io(String),
}

impl std::fmt::Display for PairError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PairError::Off => write!(f, "LAN access is off on the PC"),
            PairError::Paused(Paused::WrongCodes) => write!(
                f,
                "pairing is paused after {MAX_TRIES} wrong codes: press “New code” on the PC (Devices tab)"
            ),
            PairError::Paused(Paused::NoRandom) => {
                write!(f, "pairing is off: no random source on the PC")
            }
            PairError::Paused(Paused::DevicesFile) => write!(
                f,
                "pairing is off: devices.json on the PC could not be read (see the Devices tab)"
            ),
            PairError::WrongCode(0) => write!(f, "wrong or expired code; pairing is now paused"),
            PairError::WrongCode(1) => write!(f, "wrong or expired code (1 try left)"),
            PairError::WrongCode(n) => write!(f, "wrong or expired code ({n} tries left)"),
            PairError::BadName(m) => write!(f, "{m}"),
            PairError::TooManyDevices => write!(
                f,
                "{MAX_DEVICES} devices are paired already; remove one on the PC first"
            ),
            PairError::Io(m) => write!(f, "could not save the device: {m}"),
        }
    }
}

struct Code {
    digits: [u8; 6],
    expires_ms: u64,
}

/// LAN setting, pairing and devices.
pub struct Lan {
    /// `None`: nothing is written (tests, no data folder).
    dir: Option<PathBuf>,
    enabled: bool,
    devices: Vec<Device>,
    /// `last_seen_ms` per device as last written to disk.
    saved_seen: Vec<(String, u64)>,
    devices_readable: bool,
    code: Option<Code>,
    wrong_tries: u32,
    paused: Option<Paused>,
    problems: Vec<String>,
    pub(crate) port: u16,
    pub(crate) listen_error: Option<String>,
}

impl Default for Lan {
    fn default() -> Self {
        Lan {
            dir: None,
            enabled: false,
            devices: Vec::new(),
            saved_seen: Vec::new(),
            devices_readable: true,
            code: None,
            wrong_tries: 0,
            paused: None,
            problems: Vec::new(),
            port: 0,
            listen_error: None,
        }
    }
}

// --- helpers ------------------------------------------------------------------

/// Random bytes from the OS (`ProcessPrng` on Windows, `getrandom` on
/// Linux). Never a weaker fallback.
pub(crate) fn random<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).ok()?;
    Some(b)
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Equal in time that depends only on the lengths.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// A uniform 6-digit code.
fn new_digits() -> Option<[u8; 6]> {
    // 4 294 000 000 is the largest multiple of 10^6 below 2^32.
    let n = loop {
        let n = u32::from_le_bytes(random::<4>()?);
        if n < 4_294_000_000 {
            break n % 1_000_000;
        }
    };
    let mut d = [0u8; 6];
    for (i, c) in format!("{n:06}").bytes().enumerate() {
        d[i] = c;
    }
    Some(d)
}

/// Checks a device name from the pairing screen.
pub fn clean_device_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("give this device a name".into());
    }
    if name.chars().count() > MAX_DEVICE_NAME_CHARS {
        return Err(format!(
            "the device name is longer than {MAX_DEVICE_NAME_CHARS} characters"
        ));
    }
    if name.chars().any(char::is_control) {
        return Err("the device name has control characters".into());
    }
    Ok(name.to_string())
}

fn check_device(d: &Device) -> Result<(), String> {
    if !is_hex(&d.id, 16) {
        return Err(format!("bad device id {:?}", d.id));
    }
    if !is_hex(&d.token_sha256, 64) {
        return Err(format!("bad token hash for device {}", d.id));
    }
    clean_device_name(&d.name).map(|_| ())
}

/// The `[lan] enabled` value of a `config.toml`.
fn parse_config(text: &str) -> Result<bool, String> {
    let mut section = String::new();
    let mut enabled = false;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[') {
            section = name.trim_end_matches(']').trim().to_string();
        } else if section == "lan"
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "enabled"
        {
            enabled = match value.trim() {
                "true" => true,
                "false" => false,
                other => {
                    return Err(format!(
                        "config.toml line {}: [lan] enabled must be true or false, not {other}",
                        n + 1
                    ));
                }
            };
        }
    }
    Ok(enabled)
}

const NEW_CONFIG: &str = "# Wayfarer’s Codex settings.\n\n[lan]\n# Phones and tablets on the home network may open the page after pairing.\n# Switched on and off on this PC's page (Devices tab).\n";

/// `text` with `[lan] enabled` set; every other line stays as it was.
fn update_config(text: &str, enabled: bool) -> String {
    let setting = format!("enabled = {enabled}");
    let is_enabled = |line: &str| {
        line.split('#')
            .next()
            .unwrap_or("")
            .split_once('=')
            .is_some_and(|(k, _)| k.trim() == "enabled")
    };
    let mut out: Vec<String> = Vec::new();
    let mut section = String::new();
    let mut done = false;
    for line in text.lines() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix('[') {
            if section == "lan" && !done {
                out.push(setting.clone());
                done = true;
            }
            section = name
                .split('#')
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(']')
                .trim()
                .to_string();
        } else if section == "lan" && is_enabled(t) {
            if !done {
                out.push(setting.clone());
                done = true;
            }
            continue;
        }
        out.push(line.to_string());
    }
    if !done {
        if section != "lan" {
            if out.is_empty() {
                out.extend(NEW_CONFIG.lines().map(String::from));
            } else {
                out.push(String::new());
                out.push("[lan]".into());
            }
        }
        out.push(setting);
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// A name for a file set aside that does not replace an earlier one.
fn aside_path(path: &Path) -> PathBuf {
    let base = path.as_os_str().to_owned();
    (1..100)
        .map(|n| {
            let mut p = base.clone();
            p.push(if n == 1 {
                ".unreadable".to_string()
            } else {
                format!(".unreadable-{n}")
            });
            PathBuf::from(p)
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| {
            let mut p = base;
            p.push(".unreadable");
            PathBuf::from(p)
        })
}

// --- the state ------------------------------------------------------------------

impl Lan {
    /// Reads `config.toml` and `devices.json` from the data folder. Never
    /// fails: problems are reported in the view and LAN stays off on a bad
    /// setting.
    pub fn open(dir: &Path) -> Lan {
        let mut lan = Lan {
            dir: Some(dir.to_path_buf()),
            ..Lan::default()
        };
        match std::fs::read_to_string(dir.join("config.toml")) {
            Ok(text) => match parse_config(&text) {
                Ok(on) => lan.enabled = on,
                Err(e) => lan.problems.push(format!("{e}; LAN access stays off")),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => lan
                .problems
                .push(format!("config.toml: {e}; LAN access stays off")),
        }
        lan.load_devices(dir);
        lan
    }

    fn load_devices(&mut self, dir: &Path) {
        let path = dir.join("devices.json");
        let text = match std::fs::read(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => {
                // Not readable, so not replaceable either.
                self.devices_readable = false;
                self.problems.push(format!(
                    "devices.json: {e}; left as it is, pairing is off until it is fixed"
                ));
                return;
            }
        };
        let parsed = serde_json::from_slice::<DevicesFile>(&text)
            .map_err(|e| e.to_string())
            .and_then(|f| {
                if f.format != DEVICES_FORMAT {
                    return Err(format!("not a devices file (format {:?})", f.format));
                }
                if f.version > 1 {
                    return Err(format!("made by a newer version (version {})", f.version));
                }
                for d in &f.devices {
                    check_device(d)?;
                }
                Ok(f.devices)
            });
        match parsed {
            Ok(devices) => {
                self.saved_seen = devices
                    .iter()
                    .map(|d| (d.id.clone(), d.last_seen_ms))
                    .collect();
                self.devices = devices;
            }
            Err(e) => {
                let aside = aside_path(&path);
                match std::fs::rename(&path, &aside) {
                    Ok(()) => self.problems.push(format!(
                        "devices.json: {e} (kept as {}); devices need pairing again",
                        aside.file_name().unwrap_or_default().to_string_lossy()
                    )),
                    Err(re) => {
                        self.devices_readable = false;
                        self.problems.push(format!(
                            "devices.json: {e}; could not set it aside ({re}): left as it is, pairing is off until it is fixed"
                        ));
                    }
                }
            }
        }
    }

    fn save_devices(&mut self) -> Result<(), String> {
        if !self.devices_readable {
            return Err("devices.json could not be read and is left alone".into());
        }
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        let file = DevicesFile {
            format: DEVICES_FORMAT.into(),
            version: 1,
            devices: self.devices.clone(),
        };
        let mut bytes = serde_json::to_vec_pretty(&file).unwrap_or_default();
        bytes.push(b'\n');
        write_atomic(&dir.join("devices.json"), &bytes).map_err(|e| e.to_string())?;
        self.saved_seen = self
            .devices
            .iter()
            .map(|d| (d.id.clone(), d.last_seen_ms))
            .collect();
        Ok(())
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Switches LAN access and saves it in `config.toml`. Switching on is an
    /// action of the player: a fresh code, and wrong codes forgotten.
    pub fn set_enabled(&mut self, on: bool, now_ms: u64) -> Result<(), String> {
        if let Some(dir) = &self.dir {
            let path = dir.join("config.toml");
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(e) => return Err(format!("config.toml: {e}")),
            };
            write_atomic(&path, update_config(&text, on).as_bytes()).map_err(|e| e.to_string())?;
        }
        if on && !self.enabled {
            self.new_code(now_ms);
        }
        self.enabled = on;
        if !on {
            self.code = None;
        }
        Ok(())
    }

    /// A new code on the player's request; ends a pause for wrong codes.
    pub fn new_code(&mut self, now_ms: u64) {
        self.wrong_tries = 0;
        if self.paused == Some(Paused::WrongCodes) || self.paused == Some(Paused::NoRandom) {
            self.paused = None;
        }
        self.code = None;
        self.renew(now_ms);
    }

    /// Makes a code if there is none or it expired (not while paused).
    fn renew(&mut self, now_ms: u64) {
        if !self.devices_readable {
            self.paused = Some(Paused::DevicesFile);
        }
        if self.paused.is_some() {
            self.code = None;
            return;
        }
        if self.code.as_ref().is_some_and(|c| c.expires_ms > now_ms) {
            return;
        }
        match new_digits() {
            Some(digits) => {
                self.code = Some(Code {
                    digits,
                    expires_ms: now_ms + CODE_LIFETIME_MS,
                })
            }
            None => {
                self.code = None;
                self.paused = Some(Paused::NoRandom);
            }
        }
    }

    /// The current code and its expiry (renewed if it expired); `None`
    /// when LAN access is off or pairing is paused.
    pub fn code(&mut self, now_ms: u64) -> Option<(String, u64)> {
        if !self.enabled {
            return None;
        }
        self.renew(now_ms);
        self.code.as_ref().map(|c| {
            (
                String::from_utf8_lossy(&c.digits).into_owned(),
                c.expires_ms,
            )
        })
    }

    /// Whether pairing takes codes, for the pairing screen.
    pub fn pairing_open(&mut self, now_ms: u64) -> bool {
        self.code(now_ms).is_some()
    }

    /// Pairs a device with `code`. Returns the new device's token, which is
    /// sent once as its cookie and kept nowhere.
    pub fn pair(&mut self, code: &str, name: &str, now_ms: u64) -> Result<String, PairError> {
        if !self.enabled {
            return Err(PairError::Off);
        }
        self.renew(now_ms);
        if let Some(p) = self.paused {
            return Err(PairError::Paused(p));
        }
        let expected = self.code.as_ref().map(|c| c.digits);
        let typed: Vec<u8> = code.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        let right = expected.is_some_and(|e| ct_eq(&e, &typed));
        if !right {
            self.wrong_tries += 1;
            if self.wrong_tries >= MAX_TRIES {
                self.paused = Some(Paused::WrongCodes);
                self.code = None;
            }
            return Err(PairError::WrongCode(
                MAX_TRIES.saturating_sub(self.wrong_tries),
            ));
        }
        let name = clean_device_name(name).map_err(PairError::BadName)?;
        if self.devices.len() >= MAX_DEVICES {
            return Err(PairError::TooManyDevices);
        }
        let (Some(token), Some(id)) = (random::<32>(), random::<8>()) else {
            self.paused = Some(Paused::NoRandom);
            return Err(PairError::Paused(Paused::NoRandom));
        };
        let token = hex(&token);
        self.devices.push(Device {
            id: hex(&id),
            name,
            token_sha256: token_hash(&token),
            paired_ms: now_ms,
            last_seen_ms: now_ms,
        });
        if let Err(e) = self.save_devices() {
            self.devices.pop();
            return Err(PairError::Io(e));
        }
        // A used code is void; the next one starts with a clean count.
        self.code = None;
        self.wrong_tries = 0;
        self.renew(now_ms);
        Ok(token)
    }

    /// The device holding `token`, if it is paired; notes it as seen.
    pub fn check_token(&mut self, token: &str, now_ms: u64) -> Option<String> {
        if !is_hex(token, 64) {
            return None;
        }
        let hash = token_hash(token);
        // Look at every device, so the time taken does not tell which.
        let mut found = None;
        for (i, d) in self.devices.iter().enumerate() {
            if ct_eq(d.token_sha256.as_bytes(), hash.as_bytes()) {
                found = Some(i);
            }
        }
        let i = found?;
        let d = &mut self.devices[i];
        d.last_seen_ms = d.last_seen_ms.max(now_ms);
        let id = d.id.clone();
        let saved = self
            .saved_seen
            .iter()
            .find(|(s, _)| *s == id)
            .map_or(0, |(_, t)| *t);
        if now_ms.saturating_sub(saved) >= LAST_SEEN_SAVE_MS {
            let _ = self.save_devices();
        }
        Some(id)
    }

    pub fn device_name(&self, id: &str) -> Option<&str> {
        self.devices
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.name.as_str())
    }

    pub fn device_count(&self) -> usize {
        self.devices.len()
    }

    pub fn has_device(&self, id: &str) -> bool {
        self.devices.iter().any(|d| d.id == id)
    }

    /// Removes one device; `Ok(false)` if there is none with that id.
    pub fn remove(&mut self, id: &str) -> Result<bool, String> {
        let before = self.devices.clone();
        self.devices.retain(|d| d.id != id);
        if self.devices.len() == before.len() {
            return Ok(false);
        }
        self.save_devices().inspect_err(|_| self.devices = before)?;
        Ok(true)
    }

    /// Removes every device; returns how many there were.
    pub fn remove_all(&mut self) -> Result<usize, String> {
        let before = std::mem::take(&mut self.devices);
        self.save_devices()
            .inspect_err(|_| self.devices = before.clone())?;
        Ok(before.len())
    }

    pub fn view(&mut self, now_ms: u64) -> LanView {
        let code = self.code(now_ms);
        LanView {
            enabled: self.enabled,
            port: self.port,
            platform: Platform::default(),
            addresses: lan_addresses().iter().map(IpAddr::to_string).collect(),
            listen_error: self.listen_error.clone(),
            code_expires_ms: code.as_ref().map(|c| c.1),
            code: code.map(|c| c.0),
            now_ms,
            paused: if self.enabled { self.paused } else { None },
            wrong_tries: self.wrong_tries,
            max_tries: MAX_TRIES,
            devices: self
                .devices
                .iter()
                .map(|d| DeviceView {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    paired_ms: d.paired_ms,
                    last_seen_ms: d.last_seen_ms,
                })
                .collect(),
            problems: self.problems.clone(),
        }
    }

    pub fn problems(&self) -> &[String] {
        &self.problems
    }
}

// --- addresses and QR code ------------------------------------------------------------

/// This PC's addresses on the local network, most likely first.
///
/// A UDP socket "connected" to an address only picks the interface the
/// system would send from; no packet is sent and nothing outside is
/// contacted. The first probe is a documentation address (192.0.2.1,
/// never in use) that follows the default route; the others find
/// interfaces of the private ranges that have their own route.
pub fn lan_addresses() -> Vec<IpAddr> {
    let probes = [
        Ipv4Addr::new(192, 0, 2, 1),
        Ipv4Addr::new(192, 168, 0, 1),
        Ipv4Addr::new(192, 168, 1, 1),
        Ipv4Addr::new(10, 0, 0, 1),
        Ipv4Addr::new(172, 16, 0, 1),
    ];
    let mut found: Vec<IpAddr> = Vec::new();
    for probe in probes {
        let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
            continue;
        };
        if sock.connect(SocketAddr::from((probe, 9))).is_err() {
            continue;
        }
        if let Ok(local) = sock.local_addr()
            && let IpAddr::V4(ip) = local.ip()
            && !ip.is_loopback()
            && !ip.is_unspecified()
            && !ip.is_link_local()
            && !found.contains(&local.ip())
        {
            found.push(local.ip());
        }
    }
    found
}

/// `text` as a QR code in SVG (black on white, 4 modules of border).
pub fn qr_svg(text: &str) -> Option<String> {
    let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    let border = 4;
    let size = qr.size();
    let dim = size + 2 * border;
    let mut path = String::new();
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                let _ = write!(path, "M{},{}h1v1h-1z", x + border, y + border);
            }
        }
    }
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {dim} {dim}\" shape-rendering=\"crispEdges\"><rect width=\"{dim}\" height=\"{dim}\" fill=\"#fff\"/><path d=\"{path}\" fill=\"#000\"/></svg>"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join("codex-lan-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn on() -> Lan {
        let mut lan = Lan::default();
        lan.set_enabled(true, 1000).unwrap();
        lan
    }

    fn wrong(code: &str) -> String {
        let n: u32 = code.parse().unwrap();
        format!("{:06}", (n + 1) % 1_000_000)
    }

    #[test]
    fn codes_are_six_digits_and_random() {
        let codes: Vec<String> = (0..50)
            .map(|_| String::from_utf8(new_digits().unwrap().to_vec()).unwrap())
            .collect();
        assert!(
            codes
                .iter()
                .all(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_digit()))
        );
        let distinct: std::collections::BTreeSet<_> = codes.iter().collect();
        assert!(distinct.len() > 45, "{codes:?}");
    }

    #[test]
    fn no_code_while_off() {
        let mut lan = Lan::default();
        assert_eq!(lan.code(0), None);
        assert_eq!(lan.pair("123456", "Phone", 0), Err(PairError::Off));
    }

    #[test]
    fn right_code_pairs_and_renews() {
        let mut lan = on();
        let (code, expires) = lan.code(2000).unwrap();
        assert_eq!(expires, 1000 + CODE_LIFETIME_MS);
        let token = lan.pair(&code, "  Android phone ", 3000).unwrap();
        assert!(is_hex(&token, 64));
        let id = lan.check_token(&token, 4000).unwrap();
        assert_eq!(lan.device_name(&id), Some("Android phone"));
        // The code is renewed: the used one no longer pairs.
        let (next, _) = lan.code(4000).unwrap();
        assert_ne!(next, code);
        assert_eq!(lan.pair(&code, "Again", 5000), Err(PairError::WrongCode(4)));
        // Typed with a space in the middle.
        let (c, _) = lan.code(5000).unwrap();
        let spaced = format!("{} {}", &c[..3], &c[3..]);
        assert!(lan.pair(&spaced, "Tablet", 5000).is_ok());
        assert_eq!(lan.view(6000).devices.len(), 2);
    }

    #[test]
    fn wrong_codes_pause_pairing_until_a_new_code() {
        let mut lan = on();
        let (code, _) = lan.code(1000).unwrap();
        for left in (1..MAX_TRIES).rev() {
            assert_eq!(
                lan.pair(&wrong(&code), "x", 1000),
                Err(PairError::WrongCode(left))
            );
        }
        assert_eq!(lan.pair("", "x", 1000), Err(PairError::WrongCode(0)));
        let v = lan.view(1000);
        assert_eq!((v.code, v.paused), (None, Some(Paused::WrongCodes)));
        // The old code is void, even the right one.
        assert_eq!(
            lan.pair(&code, "x", 1000),
            Err(PairError::Paused(Paused::WrongCodes))
        );
        // Expiry does not lift the pause; only the player does.
        assert_eq!(lan.code(1000 + 2 * CODE_LIFETIME_MS), None);
        lan.new_code(2000);
        let (c, _) = lan.code(2000).unwrap();
        assert_eq!(lan.view(2000).wrong_tries, 0);
        assert!(lan.pair(&c, "Phone", 2000).is_ok());
    }

    #[test]
    fn wrong_tries_count_across_expiry() {
        let mut lan = on();
        let (code, expires) = lan.code(1000).unwrap();
        for _ in 0..3 {
            let _ = lan.pair(&wrong(&code), "x", 1000);
        }
        // After 10 minutes a fresh code, but the count goes on.
        let (later, _) = lan.code(expires).unwrap();
        assert_ne!(later, code);
        assert_eq!(lan.pair(&code, "x", expires), Err(PairError::WrongCode(1)));
        assert_eq!(
            lan.pair(&wrong(&later), "x", expires),
            Err(PairError::WrongCode(0))
        );
        assert_eq!(lan.view(expires).paused, Some(Paused::WrongCodes));
    }

    #[test]
    fn expired_code_is_refused() {
        let mut lan = on();
        let (code, expires) = lan.code(1000).unwrap();
        assert!(matches!(
            lan.pair(&code, "x", expires),
            Err(PairError::WrongCode(_))
        ));
        let (fresh, _) = lan.code(expires).unwrap();
        assert!(lan.pair(&fresh, "x", expires + 1).is_ok());
    }

    #[test]
    fn device_names_are_checked() {
        let mut lan = on();
        let (code, _) = lan.code(1000).unwrap();
        assert!(matches!(
            lan.pair(&code, "   ", 1000),
            Err(PairError::BadName(_))
        ));
        assert!(matches!(
            lan.pair(&code, "a\u{7}b", 1000),
            Err(PairError::BadName(_))
        ));
        let long = "x".repeat(MAX_DEVICE_NAME_CHARS + 1);
        assert!(matches!(
            lan.pair(&code, &long, 1000),
            Err(PairError::BadName(_))
        ));
        assert!(lan.pair(&code, "<b>Phone</b>", 1000).is_ok());
    }

    #[test]
    fn tokens_are_checked() {
        let mut lan = on();
        let (code, _) = lan.code(1000).unwrap();
        let token = lan.pair(&code, "Phone", 1000).unwrap();
        assert!(lan.check_token(&token, 1000).is_some());
        assert!(lan.check_token(&token.to_uppercase(), 1000).is_none());
        assert!(lan.check_token(&wrong_token(&token), 1000).is_none());
        assert!(lan.check_token("", 1000).is_none());
        assert!(lan.check_token(&token[..63], 1000).is_none());
        // The stored hash is not a token.
        let hash = lan.devices[0].token_sha256.clone();
        assert!(lan.check_token(&hash, 1000).is_none());
    }

    fn wrong_token(t: &str) -> String {
        let mut b = t.as_bytes().to_vec();
        b[10] = if b[10] == b'0' { b'1' } else { b'0' };
        String::from_utf8(b).unwrap()
    }

    #[test]
    fn devices_reload_and_removal() {
        let dir = temp_dir("reload");
        let mut lan = Lan::open(&dir);
        assert!(!lan.enabled());
        lan.set_enabled(true, 1000).unwrap();
        let (c, _) = lan.code(1000).unwrap();
        let t1 = lan.pair(&c, "Phone", 1000).unwrap();
        let (c, _) = lan.code(1000).unwrap();
        let t2 = lan.pair(&c, "Tablet", 1000).unwrap();
        let text = std::fs::read_to_string(dir.join("devices.json")).unwrap();
        assert!(
            !text.contains(&t1) && !text.contains(&t2),
            "tokens are never stored"
        );
        assert!(!dir.join("devices.json.tmp").exists());

        // A restart: setting and devices come back, no code carried over.
        let mut again = Lan::open(&dir);
        assert!(again.enabled());
        assert!(again.problems().is_empty(), "{:?}", again.problems());
        let id1 = again.check_token(&t1, 2000).unwrap();
        assert!(again.check_token(&t2, 2000).is_some());

        // Last seen is saved, at most once a minute.
        again.check_token(&t1, 2000 + LAST_SEEN_SAVE_MS).unwrap();
        let reread = Lan::open(&dir);
        let d1 = reread.devices.iter().find(|d| d.id == id1).unwrap();
        assert_eq!(d1.last_seen_ms, 2000 + LAST_SEEN_SAVE_MS);

        // LAN off keeps the pairings.
        again.set_enabled(false, 3000).unwrap();
        assert_eq!(Lan::open(&dir).devices.len(), 2);
        assert!(again.remove(&id1).unwrap());
        assert!(!again.remove(&id1).unwrap());
        assert!(again.check_token(&t1, 4000).is_none());
        assert_eq!(Lan::open(&dir).devices.len(), 1);
        assert_eq!(again.remove_all().unwrap(), 1);
        assert!(again.check_token(&t2, 4000).is_none());
        assert!(Lan::open(&dir).devices.is_empty());
    }

    #[test]
    fn unreadable_devices_file_is_kept() {
        let dir = temp_dir("unreadable");
        std::fs::write(dir.join("devices.json"), "{ not json").unwrap();
        std::fs::write(dir.join("devices.json.unreadable"), "older").unwrap();
        let mut lan = Lan::open(&dir);
        assert_eq!(lan.problems().len(), 1, "{:?}", lan.problems());
        assert!(lan.problems()[0].contains("devices.json.unreadable-2"));
        assert_eq!(
            std::fs::read_to_string(dir.join("devices.json.unreadable-2")).unwrap(),
            "{ not json"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("devices.json.unreadable")).unwrap(),
            "older"
        );
        // Pairing works again and writes a new file.
        lan.set_enabled(true, 1000).unwrap();
        let (c, _) = lan.code(1000).unwrap();
        assert!(lan.pair(&c, "Phone", 1000).is_ok());

        // A file with a bad entry is set aside too, not half used.
        let dir = temp_dir("bad-entry");
        std::fs::write(
            dir.join("devices.json"),
            r#"{"format":"wayfarers-codex-devices","version":1,"devices":[{"id":"zz","name":"x","token_sha256":"00","paired_ms":0,"last_seen_ms":0}]}"#,
        )
        .unwrap();
        let lan = Lan::open(&dir);
        assert!(lan.devices.is_empty());
        assert!(dir.join("devices.json.unreadable").exists());
    }

    #[test]
    fn config_toml_is_read_and_updated_in_place() {
        assert_eq!(parse_config(""), Ok(false));
        assert_eq!(parse_config("[lan]\nenabled = true\n"), Ok(true));
        assert_eq!(parse_config("[lan]\nenabled=true # on\n"), Ok(true));
        assert_eq!(parse_config("[other]\nenabled = true\n"), Ok(false));
        assert!(parse_config("[lan]\nenabled = yes\n").is_err());

        let fresh = update_config("", true);
        assert!(fresh.starts_with("# Wayfarer’s Codex settings."));
        assert_eq!(parse_config(&fresh), Ok(true));
        let off = update_config(&fresh, false);
        assert_eq!(off, fresh.replace("enabled = true", "enabled = false"));

        let other = "[map]\nquality = 3\n\n[lan]\nenabled = false # hm\nport = 1\n\n[x]\ny = 2\n";
        let on = update_config(other, true);
        assert_eq!(on, other.replace("enabled = false # hm", "enabled = true"));
        let without = "[map]\nquality = 3\n";
        assert_eq!(
            update_config(without, true),
            "[map]\nquality = 3\n\n[lan]\nenabled = true\n"
        );
        let empty_lan = "[lan]\n[x]\n";
        assert_eq!(
            update_config(empty_lan, true),
            "[lan]\nenabled = true\n[x]\n"
        );

        let dir = temp_dir("config");
        std::fs::write(dir.join("config.toml"), "[lan]\nenabled = maybe\n").unwrap();
        let mut lan = Lan::open(&dir);
        assert!(!lan.enabled());
        assert_eq!(lan.problems().len(), 1);
        lan.set_enabled(true, 0).unwrap();
        assert!(Lan::open(&dir).enabled());
    }

    #[test]
    fn qr_code_is_svg() {
        let svg = qr_svg("http://192.0.2.7:47811/#code=123456").unwrap();
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 37 37\""));
        assert!(svg.ends_with("</svg>"));
        assert!(svg.matches('M').count() > 100);
    }

    #[test]
    fn lan_addresses_are_not_loopback() {
        for ip in lan_addresses() {
            assert!(!ip.is_loopback() && !ip.is_unspecified(), "{ip}");
        }
    }
}
