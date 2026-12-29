//! Files of mods that replace the game's own.
//!
//! A mod loader (me3, Mod Engine 2) gives the game loose files from the
//! mods' folders in place of the files in its archives: a folder holds
//! them in the archives' layout (`map/mapstudio/m60_42_36_00.msb.dcx`,
//! `msg/engus/item_dlc02.msgbnd.dcx`, `menu/low/01_common.tpf.dcx`). The
//! readers look here first and in the archives after, so they see the file
//! the game got.
//!
//! [`ModFiles`] is that lookup: the folders are listed once, names are
//! compared without case (as the loaders and Windows do), and of two
//! folders with the same file the later one wins (me3's rule: a later
//! package replaces an earlier one's file). Only the kinds of file the
//! readers use are kept ([`USED`]), so a mod's models and sounds cost
//! nothing, and [`ModFiles::stamp`] changes only when such a file is
//! added, removed or changed: it is part of the built lists' fingerprints.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::Result;

/// The top folders the readers take files from: map layouts, event scripts,
/// texts, the menu's pictures, the talk scripts (`script/talk`) and the
/// objects' shapes ([`SHAPE`]).
pub const USED: [&str; 6] = ["map", "event", "msg", "menu", "script", OBJECTS];
const OBJECTS: &str = "asset";
/// Of an object only what one bumps into and stands on is kept: its looks
/// are most of a big mod's files and change no way.
pub const SHAPE: &str = ".geomhkxbnd.dcx";
/// Files kept at most; a mod has a few thousand of these kinds.
const MAX_FILES: usize = 200_000;
/// Folders followed at most below a mod's folder.
const MAX_DEPTH: usize = 8;
/// Largest loose file read whole.
const MAX_READ: u64 = 512 << 20;

/// One loose file of a mod.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModFile {
    pub path: PathBuf,
    pub size: u64,
    /// Change time, seconds.
    pub mtime: u64,
}

/// The loose files of the mods the game runs with.
#[derive(Clone, Debug, Default)]
pub struct ModFiles {
    /// The mods' folders, in load order.
    roots: Vec<PathBuf>,
    /// `/map/mapstudio/m60_42_36_00.msb.dcx` (lower case) → the file.
    files: BTreeMap<String, ModFile>,
}

/// A game path as the key of the lookup: lower case, `/` between the
/// parts, one `/` in front.
pub fn key(game_path: &str) -> String {
    let mut k = String::with_capacity(game_path.len() + 1);
    for part in game_path.split(['/', '\\']).filter(|p| !p.is_empty()) {
        k.push('/');
        k.push_str(&part.to_lowercase());
    }
    k
}

fn scan(dir: &Path, prefix: &str, depth: usize, out: &mut BTreeMap<String, ModFile>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        // Only the top folders the readers use.
        if depth == 0 && !USED.contains(&name.as_str()) {
            continue;
        }
        let k = format!("{prefix}/{name}");
        let object = depth > 0 && k.starts_with("/asset/") && name.ends_with(".dcx");
        if object && !name.ends_with(SHAPE) {
            continue;
        }
        // A big mod has thousands of shapes, and opening each file for its
        // size is what costs: the folder's own entry has it too. (Not of a
        // link, which has a size of its own.)
        let listed = object && e.file_type().is_ok_and(|t| t.is_file());
        let meta = if listed {
            e.metadata()
        } else {
            std::fs::metadata(e.path())
        };
        let Ok(meta) = meta else {
            continue;
        };
        if meta.is_dir() {
            scan(&e.path(), &k, depth + 1, out);
        } else if depth > 0 && out.len() < MAX_FILES {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            out.insert(
                k,
                ModFile {
                    path: e.path(),
                    size: meta.len(),
                    mtime,
                },
            );
        }
    }
}

impl ModFiles {
    /// No mods: every file comes from the archives.
    pub fn none() -> Self {
        Self::default()
    }

    /// Lists the folders `roots` (in load order; a later folder's file
    /// replaces an earlier one's). A folder that cannot be read counts as
    /// empty.
    pub fn scan(roots: &[PathBuf]) -> Self {
        let mut files = BTreeMap::new();
        for root in roots {
            scan(root, "", 0, &mut files);
        }
        Self {
            roots: roots.to_vec(),
            files,
        }
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// How many files of the kinds the readers use the mods bring.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The mods' file for a game path (`/map/mapstudio/x.msb.dcx`).
    pub fn find(&self, game_path: &str) -> Option<&ModFile> {
        if self.files.is_empty() {
            return None;
        }
        self.files.get(&key(game_path))
    }

    /// Reads the mods' file for a game path; `None` when no mod has it.
    pub fn read(&self, game_path: &str) -> Option<Result<Vec<u8>>> {
        let f = self.find(game_path)?;
        Some(read_file(f))
    }

    /// The mods' files below a game folder (`/map/mapstudio/`), as
    /// `(game path in lower case, file)`.
    pub fn below<'a>(&'a self, folder: &str) -> impl Iterator<Item = (&'a str, &'a ModFile)> {
        let mut prefix = key(folder);
        prefix.push('/');
        self.files
            .range(prefix.clone()..)
            .take_while(move |(k, _)| k.starts_with(&prefix))
            .map(|(k, f)| (k.as_str(), f))
    }

    /// Identifies the mods' files below the game folders `folders` (their
    /// names, sizes and change times): empty when the mods have none, so
    /// what is built without mods keeps its fingerprint.
    pub fn stamp(&self, folders: &[&str]) -> String {
        let mut text = String::new();
        let mut count = 0;
        for folder in folders {
            for (k, f) in self.below(folder) {
                text.push_str(&format!("{k}:{}:{};", f.size, f.mtime));
                count += 1;
            }
        }
        if count == 0 {
            return String::new();
        }
        // FNV-1a, 64 bit.
        let mut h: u64 = 0xcbf29ce484222325;
        for b in text.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
        format!("m{count}-{:012x}", h >> 16)
    }
}

/// Reads a loose file whole.
pub fn read_file(f: &ModFile) -> Result<Vec<u8>> {
    if f.size > MAX_READ {
        return Err(format!(
            "{}: too large ({} bytes)",
            f.path.display(),
            f.size
        ));
    }
    std::fs::read(&f.path).map_err(|e| format!("read {}: {e}", f.path.display()))
}

// --- the mod loaders' configuration ------------------------------------------

/// A TOML string at the start of `v` (`"basic"` with escapes or
/// `'literal'`), and what follows it.
fn toml_string(v: &str) -> Option<(String, &str)> {
    let v = v.trim_start();
    if let Some(rest) = v.strip_prefix('\'') {
        let end = rest.find('\'')?;
        return Some((rest[..end].to_string(), &rest[end + 1..]));
    }
    let rest = v.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &rest[i + 1..])),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'u' | 'U' => {
                    let hex: String = chars.by_ref().take(4).map(|(_, h)| h).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// `line` without its `#` comment (a `#` in a string is kept).
fn uncomment(line: &str) -> &str {
    let mut quote = None;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (None, '#') => return &line[..i],
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            _ => {}
        }
    }
    line
}

/// One `{ key = value, ... }` or the lines of one `[[table]]`: whether it
/// is enabled and its `path` (or `source`).
#[derive(Default)]
struct Entry {
    disabled: bool,
    path: Option<String>,
}

impl Entry {
    fn set(&mut self, key: &str, value: &str) {
        match key.trim() {
            "enabled" => self.disabled = value.trim().starts_with("false"),
            "path" | "source" => self.path = toml_string(value).map(|(s, _)| s),
            _ => {}
        }
    }

    fn folder(self) -> Option<String> {
        self.path.filter(|p| !self.disabled && !p.is_empty())
    }
}

/// The inline tables of `key = [ { ... }, { ... } ]` in `text`.
fn inline_tables(text: &str, key: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut lines = text.lines().map(uncomment);
    let Some(start) = lines.by_ref().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key && v.trim_start().starts_with('[')).then(|| v.to_string())
    }) else {
        return out;
    };
    let mut rest = start;
    loop {
        let mut body = rest.as_str();
        while let Some(open) = body.find('{') {
            let Some(len) = body[open..].find('}') else {
                break;
            };
            let mut entry = Entry::default();
            let mut inner = &body[open + 1..open + len];
            while let Some((k, v)) = inner.split_once('=') {
                entry.set(k.trim_matches([',', ' ', '\t']), v);
                // Past this value: a string may hold commas.
                inner = match toml_string(v) {
                    Some((_, after)) => after,
                    None => v.split_once(',').map_or("", |(_, after)| after),
                };
            }
            out.push(entry);
            body = &body[open + len + 1..];
        }
        if body.contains(']') && !body.contains('{') {
            break;
        }
        match lines.next() {
            Some(l) => rest = l.to_string(),
            None => break,
        }
    }
    out
}

/// The tables `[[name]]` of `text`.
fn table_arrays(text: &str, name: &str) -> Vec<Entry> {
    let header = format!("[[{name}]]");
    let mut out: Vec<Entry> = Vec::new();
    let mut inside = false;
    for line in text.lines().map(uncomment) {
        let t = line.trim();
        if t.starts_with('[') {
            inside = t == header;
            if inside {
                out.push(Entry::default());
            }
        } else if inside
            && let Some((k, v)) = t.split_once('=')
            && let Some(entry) = out.last_mut()
        {
            entry.set(k, v);
        }
    }
    out
}

/// The folders of the packages in me3's attach configuration (the TOML
/// file me3 writes for a launch, with every `[[packages]]` of the profile
/// resolved to a full path), in load order: a later package's file
/// replaces an earlier one's.
pub fn me3_packages(config: &str) -> Vec<String> {
    let mut entries = table_arrays(config, "packages");
    if entries.is_empty() {
        entries = inline_tables(config, "packages");
    }
    entries.into_iter().filter_map(Entry::folder).collect()
}

/// The mod folders of a Mod Engine 2 configuration
/// (`config_eldenring.toml`: `mods = [ { enabled = true, name = "default",
/// path = "mod" } ]`), as written there: the first has the highest
/// priority, and a path without a drive is relative to the file's folder.
pub fn modengine2_mods(config: &str) -> Vec<String> {
    inline_tables(config, "mods")
        .into_iter()
        .filter_map(Entry::folder)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "codex-mods-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    #[test]
    fn keys_ignore_case_and_slashes() {
        assert_eq!(
            key("\\Map\\MapStudio/M60_42_36_00.msb.dcx"),
            "/map/mapstudio/m60_42_36_00.msb.dcx"
        );
        assert_eq!(key("menu//low/x.tpf.dcx"), "/menu/low/x.tpf.dcx");
    }

    #[test]
    fn the_later_folder_wins_and_other_kinds_are_left_out() {
        let dir = temp("order");
        let (a, b) = (dir.join("a"), dir.join("b"));
        put(&a, "map/MapStudio/m60_42_36_00.msb.dcx", b"first");
        put(&a, "msg/engus/item.msgbnd.dcx", b"texts");
        put(&a, "chr/c0000.chrbnd.dcx", b"a model");
        put(&a, "regulation.bin", b"params");
        put(&b, "Map/mapstudio/M60_42_36_00.MSB.DCX", b"second");
        let mods = ModFiles::scan(&[a.clone(), b.clone()]);
        assert_eq!(mods.len(), 2);
        assert_eq!(
            mods.read("/map/mapstudio/m60_42_36_00.msb.dcx")
                .unwrap()
                .unwrap(),
            b"second"
        );
        assert_eq!(
            mods.read("/msg/engus/item.msgbnd.dcx").unwrap().unwrap(),
            b"texts"
        );
        assert!(mods.find("/chr/c0000.chrbnd.dcx").is_none());
        assert!(mods.find("/regulation.bin").is_none());
        assert!(mods.read("/map/mapstudio/m60_42_37_00.msb.dcx").is_none());
        // The other way round, the other file.
        let mods = ModFiles::scan(&[b, a]);
        assert_eq!(
            mods.read("/map/mapstudio/m60_42_36_00.msb.dcx")
                .unwrap()
                .unwrap(),
            b"first"
        );
        let below: Vec<&str> = mods.below("/map/mapstudio").map(|(k, _)| k).collect();
        assert_eq!(below, ["/map/mapstudio/m60_42_36_00.msb.dcx"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Every folder the item list asks for is one the scan keeps.
    #[test]
    fn a_mods_talk_scripts_are_found() {
        let dir = temp("talk");
        put(&dir, "script/talk/m60_00_00_00.talkesdbnd.dcx", b"talk");
        put(&dir, "asset/aeg/aeg219/aeg219_000.geombnd.dcx", b"model");
        let mods = ModFiles::scan(std::slice::from_ref(&dir));
        assert_eq!(
            mods.read("/script/talk/m60_00_00_00.talkesdbnd.dcx")
                .unwrap()
                .unwrap(),
            b"talk"
        );
        assert_eq!(mods.below("/script/talk").count(), 1);
        assert!(mods.stamp(&["/script/talk"]).starts_with("m1-"));
        assert_eq!(mods.len(), 1, "models are still left out");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Of an object only the shape is kept, by name, size and time.
    #[test]
    fn a_mods_shapes_of_objects_are_found_and_its_looks_are_not() {
        let dir = temp("shapes");
        put(&dir, "asset/aeg/aeg219/aeg219_000.geombnd.dcx", b"model");
        put(&dir, "asset/aeg/aeg219/aeg219_000.tpf.dcx", b"picture");
        assert!(ModFiles::scan(std::slice::from_ref(&dir)).is_empty());
        let shape = "Asset/aeg/AEG219/AEG219_000_l.geomhkxbnd.dcx";
        put(&dir, shape, b"shape");
        let mods = ModFiles::scan(std::slice::from_ref(&dir));
        assert_eq!(mods.len(), 1);
        let f = mods.find("/asset/aeg/aeg219/aeg219_000_l.geomhkxbnd.dcx");
        let f = f.unwrap();
        assert_eq!(f.size, 5);
        // The folder's entry says what the file itself says.
        let own = std::fs::metadata(&f.path).unwrap().modified().unwrap();
        assert_eq!(f.mtime, own.duration_since(UNIX_EPOCH).unwrap().as_secs());
        let before = mods.stamp(&["/asset/aeg"]);
        put(&dir, shape, b"another");
        let after = ModFiles::scan(std::slice::from_ref(&dir));
        assert_ne!(before, after.stamp(&["/asset/aeg"]));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Mod managers on Linux put links into the folder.
    #[cfg(unix)]
    #[test]
    fn a_linked_shape_has_the_size_of_its_file() {
        let dir = temp("linked");
        put(&dir, "store/shape", b"a shape of the store");
        let to = dir.join("mod/asset/aeg/aeg219");
        std::fs::create_dir_all(&to).unwrap();
        let link = to.join("aeg219_000_h.geomhkxbnd.dcx");
        std::os::unix::fs::symlink(dir.join("store/shape"), link).unwrap();
        let mods = ModFiles::scan(&[dir.join("mod")]);
        let sizes: Vec<_> = mods.below("/asset").map(|(_, f)| f.size).collect();
        assert_eq!(sizes, [20]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn no_mods_and_missing_folders_find_nothing() {
        let none = ModFiles::none();
        assert!(none.is_empty());
        assert!(none.find("/map/mapstudio/x.msb.dcx").is_none());
        assert_eq!(none.stamp(&["/map", "/msg"]), "");
        let dir = temp("missing");
        let mods = ModFiles::scan(&[dir.join("not there")]);
        assert!(mods.is_empty());
        assert_eq!(mods.roots().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_stamp_follows_the_files_of_the_folders_asked() {
        let dir = temp("stamp");
        put(&dir, "map/mapstudio/m10_00_00_00.msb.dcx", b"one");
        put(&dir, "menu/low/01_common.tpf.dcx", b"icons");
        let before = ModFiles::scan(std::slice::from_ref(&dir));
        let maps = before.stamp(&["/map/mapstudio"]);
        assert!(maps.starts_with("m1-"), "{maps}");
        assert_eq!(before.stamp(&["/event"]), "");
        assert_ne!(before.stamp(&["/menu"]), maps);
        // A changed size, another stamp; other folders' stamps stay.
        put(&dir, "map/mapstudio/m10_00_00_00.msb.dcx", b"other size");
        let after = ModFiles::scan(std::slice::from_ref(&dir));
        assert_ne!(after.stamp(&["/map/mapstudio"]), maps);
        assert_eq!(after.stamp(&["/menu"]), before.stamp(&["/menu"]));
        // A new file, another stamp.
        put(&dir, "map/mapstudio/m10_01_00_00.msb.dcx", b"two");
        let more = ModFiles::scan(std::slice::from_ref(&dir));
        assert!(more.stamp(&["/map/mapstudio"]).starts_with("m2-"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn me3_attach_config_packages() {
        let config = r#"
game = "eldenring"
savefile = "CodexTest.sl2"
boot_boost = true

[[natives]]
path = "/games/mods/wayfarers_codex.dll"
enabled = true

[[packages]]
id = "overhaul"
enabled = true
path = "/games/mods/overhaul # 2"   # a comment
load_after = []

[[packages]]
enabled = false
path = "/games/mods/off"

[[packages]]
path = 'C:\Mods\Icons "HD"'

[property_overrides]
path = "not a package"
"#;
        assert_eq!(
            me3_packages(config),
            ["/games/mods/overhaul # 2", r#"C:\Mods\Icons "HD""#]
        );
        assert_eq!(
            me3_packages(
                r#"packages = [{ path = "C:\\a\\b", enabled = true }, { source = "c, d" }]"#
            ),
            [r"C:\a\b", "c, d"]
        );
        assert!(me3_packages("").is_empty());
        assert!(me3_packages("[[packages]]\npath = 7\n[[packages]]\npath = \"cut").is_empty());
    }

    #[test]
    fn modengine2_config_mods() {
        let config = r#"
[modengine]
debug = false
# external_dlls = [ "coolmod.dll" ]
external_dlls = []

[extension.mod_loader]
enabled = true
loose_params = false
# mods = [
#    { enabled = true, name = "coolmod", path = "mod1" },
# ]
mods = [
    { enabled = true, name = "first", path = "mod" },
    { enabled = false, name = "off", path = "off" },
    { enabled = true, name = "abs, olute", path = "E:\\cool stuff\\mod" }
]

[extension.scylla_hide]
enabled = false
"#;
        assert_eq!(modengine2_mods(config), ["mod", r"E:\cool stuff\mod"]);
        assert_eq!(
            modengine2_mods(r#"mods = [ { enabled = true, name = "default", path = "mod" } ]"#),
            ["mod"]
        );
        assert!(modengine2_mods("mods = []\n[other]\nx = { path = \"no\" }").is_empty());
        assert!(modengine2_mods("mods = [ { path = ").is_empty());
    }
}
