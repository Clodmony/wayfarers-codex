//! The icons of the listed items, cut from the player's own game files
//! (`codex_map::icons`) into sprite sheets in the data folder:
//!
//! - `icons/items-64.png`, `icons/items-32.png`: every icon once, 64 and
//!   32 px a side, in the order of the manifest's `ids`;
//! - `icons/items.json`: the manifest ([`IconsFile`]): which icon is where,
//!   and a stamp of what the sheets were built from, so a game update or
//!   a changed item list rebuilds them.
//!
//! Only the icons of listed items are cut (about 1,500 of the game's
//! 3,000). Built after the item list; when the game's files are not
//! understood the build fails and the page shows its coloured dots.

use std::path::{Path, PathBuf};
use std::time::Instant;

use codex_map::icons::{MenuIcons, Origin, Origins, Sheet, encode_png, resize};
use codex_map::texture::Rgba;
use serde::{Deserialize, Serialize};

use crate::{ItemsFile, Result, file_stamp, short_hash};

/// Bumped when the sheets' layout changes, or what they are cut from
/// (2: a picture a mod's menu files lack comes from the game's).
pub const FORMAT: u32 = 2;
/// The folder in the data folder (shared with other icon sets).
pub const DIR: &str = "icons";
pub const MANIFEST: &str = "items.json";
/// The sheets' icon sizes (px), the largest first.
pub const SIZES: [usize; 2] = [64, 32];
/// More icons than this missing from the game's files: not understood.
const MAX_MISSING_PERCENT: usize = 10;

/// Where the icons come from (the game's atlases; made up in tests).
pub trait IconSource {
    fn item_icon(&self, icon_id: u32) -> Result<Rgba>;
    /// Where an icon is cut from (a mod's files or the game's).
    fn origin(&self, _icon_id: u32) -> Origin {
        Origin::Game
    }
}

impl IconSource for MenuIcons {
    fn item_icon(&self, icon_id: u32) -> Result<Rgba> {
        MenuIcons::item_icon(self, icon_id)
    }

    fn origin(&self, icon_id: u32) -> Origin {
        MenuIcons::origin(self, &codex_map::icons::item_icon_name(icon_id)).unwrap_or(Origin::Game)
    }
}

/// One sprite sheet of the set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetFile {
    /// The file in the icons folder (`items-64.png`).
    pub file: String,
    /// An icon's side (px).
    pub cell: usize,
    pub bytes: u64,
}

/// `icons/items.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IconsFile {
    pub format: u32,
    /// What the sheets were built from.
    pub stamp: String,
    /// Short id of the build, for the page's cache.
    pub build: String,
    /// Icons a row; icon `i` of `ids` is at column `i % cols`, row
    /// `i / cols` of every sheet.
    pub cols: usize,
    pub sheets: Vec<SheetFile>,
    /// The icon ids (`iconId`) in sheet order.
    pub ids: Vec<u32>,
    /// Icons of listed items the game's files do not have (drawn as dots).
    pub missing: Vec<u32>,
    /// Icons cut from a mod's menu files (its layout or textures) ...
    #[serde(default)]
    pub from_mods: usize,
    /// ... and from the game's own while a mod has menu files: the mod's
    /// copy lacks them (made from an older game, or partial).
    #[serde(default)]
    pub fell_back: usize,
    pub build_seconds: f32,
}

impl IconsFile {
    pub fn bytes(&self) -> u64 {
        self.sheets.iter().map(|s| s.bytes).sum()
    }
}

/// The file name of the sheet with icons of `cell` px.
pub fn sheet_name(cell: usize) -> String {
    format!("items-{cell}.png")
}

/// Identifies what a set is built from: the archive the atlases are in,
/// the game version, the icons wanted and the mods' menu pictures (`mods`:
/// `codex_map::icons::mods_stamp`, empty without any).
pub fn stamp(game_dir: &Path, game_version: &str, ids: &[u32], mods: &str) -> Result<String> {
    let mut parts = vec![format!("c{FORMAT}"), game_version.to_string()];
    for ext in ["bhd", "bdt"] {
        parts.push(file_stamp(&game_dir.join(format!("Data0.{ext}")))?);
    }
    parts.push(format!("{SIZES:?}"));
    parts.push(short_hash(&format!("{ids:?}")));
    if !mods.is_empty() {
        parts.push(short_hash(mods));
    }
    Ok(parts.join("_"))
}

/// The set in `data_dir` if it was built from this and its sheets are there.
pub fn load_ready(data_dir: &Path, stamp: &str) -> Option<IconsFile> {
    let dir = data_dir.join(DIR);
    let text = std::fs::read_to_string(dir.join(MANIFEST)).ok()?;
    let f: IconsFile = serde_json::from_str(&text).ok()?;
    let whole = f.format == FORMAT
        && f.stamp == stamp
        && !f.sheets.is_empty()
        && f.sheets.iter().all(|s| {
            std::fs::metadata(dir.join(&s.file)).is_ok_and(|m| m.len() == s.bytes && s.bytes > 0)
        });
    whole.then_some(f)
}

/// Cuts the icons `ids` and packs them: the manifest (without stamp and
/// build id) and each sheet's PNG file.
pub fn build(source: &dyn IconSource, ids: &[u32]) -> Result<(IconsFile, Vec<Vec<u8>>)> {
    if ids.is_empty() {
        return Err("the item list names no icons".into());
    }
    let cols = Sheet::cols_for(ids.len());
    let mut sheets: Vec<Sheet> = SIZES.iter().map(|&cell| Sheet::new(cell, cols)).collect();
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    let mut origins = Origins::default();
    let mut first_error = String::new();
    for &id in ids {
        match source.item_icon(id) {
            Ok(icon) if icon.width == icon.height && icon.width > 0 => {
                for sheet in &mut sheets {
                    sheet.push(&resize(&icon, sheet.cell, sheet.cell));
                }
                found.push(id);
                origins.add(source.origin(id));
            }
            Ok(icon) => {
                if first_error.is_empty() {
                    first_error = format!("icon {id} is {}x{}", icon.width, icon.height);
                }
                missing.push(id);
            }
            Err(e) => {
                if first_error.is_empty() {
                    first_error = e;
                }
                missing.push(id);
            }
        }
    }
    if found.is_empty() || missing.len() * 100 > ids.len() * MAX_MISSING_PERCENT {
        return Err(format!(
            "{} of {} item icons not found in the game's files (first: {first_error})",
            missing.len(),
            ids.len()
        ));
    }
    let mut files = Vec::new();
    let mut pngs = Vec::new();
    for sheet in sheets {
        let cell = sheet.cell;
        let png = encode_png(&sheet.finish())?;
        files.push(SheetFile {
            file: sheet_name(cell),
            cell,
            bytes: png.len() as u64,
        });
        pngs.push(png);
    }
    Ok((
        IconsFile {
            format: FORMAT,
            stamp: String::new(),
            build: String::new(),
            cols,
            sheets: files,
            ids: found,
            missing,
            from_mods: origins.from_mods,
            fell_back: origins.fell_back,
            build_seconds: 0.0,
        },
        pngs,
    ))
}

/// What [`ensure`] did.
pub struct Ready {
    pub file: IconsFile,
    /// The icons folder.
    pub dir: PathBuf,
    /// Built now (false: an earlier build was still good).
    pub built: bool,
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let partial = path.with_extension("partial");
    std::fs::write(&partial, bytes).map_err(|e| format!("write {}: {e}", partial.display()))?;
    std::fs::rename(&partial, path).map_err(|e| format!("rename {}: {e}", path.display()))
}

/// Makes sure the icon set in `data_dir` holds the icons of `items`,
/// building it if not. `open` gives the game's atlases; it is called only
/// when the set has to be built (reading them takes time and memory).
/// `mods` identifies the mods' menu pictures (see [`stamp`]).
pub fn ensure(
    game_dir: &Path,
    data_dir: &Path,
    game_version: &str,
    items: &ItemsFile,
    mods: &str,
    open: &mut dyn FnMut() -> Result<Box<dyn IconSource>>,
) -> Result<Ready> {
    let ids = items.icon_ids();
    let stamp = stamp(game_dir, game_version, &ids, mods)?;
    let dir = data_dir.join(DIR);
    if let Some(file) = load_ready(data_dir, &stamp) {
        return Ok(Ready {
            file,
            dir,
            built: false,
        });
    }
    let started = Instant::now();
    let source = open()?;
    let (mut file, pngs) = build(source.as_ref(), &ids)?;
    drop(source);
    file.build = short_hash(&stamp);
    file.stamp = stamp;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // The manifest last: a set without it is not used.
    let _ = std::fs::remove_file(dir.join(MANIFEST));
    for (sheet, png) in file.sheets.iter().zip(&pngs) {
        write(&dir.join(&sheet.file), png)?;
    }
    file.build_seconds = started.elapsed().as_secs_f32();
    let json = serde_json::to_string(&file).map_err(|e| e.to_string())?;
    write(&dir.join(MANIFEST), json.as_bytes())?;
    Ok(Ready {
        file,
        dir,
        built: true,
    })
}

// --- one icon at a time (stage 36) ----------------------------------------------

/// The folder under [`DIR`] with the icons cut one at a time, for the
/// items the sheets do not hold (`/api/icon?id=`).
pub const ONE_DIR: &str = "one";
/// Their size (px a side): the popups show them large.
pub const ONE_SIZE: usize = 128;
/// The file in [`ONE_DIR`] that says what its icons were cut from.
const ONE_STAMP: &str = "stamp.txt";
/// The highest `iconId` (the params hold it in 16 bits).
pub const MAX_ICON_ID: u32 = u16::MAX as u32;

/// Identifies what single icons are cut from: as [`stamp`], without the
/// list of ids.
pub fn one_stamp(game_dir: &Path, game_version: &str, mods: &str) -> Result<String> {
    let mut parts = vec![format!("o{FORMAT}"), game_version.to_string()];
    for ext in ["bhd", "bdt"] {
        parts.push(file_stamp(&game_dir.join(format!("Data0.{ext}")))?);
    }
    parts.push(ONE_SIZE.to_string());
    if !mods.is_empty() {
        parts.push(short_hash(mods));
    }
    Ok(parts.join("_"))
}

/// The cache of single icons in the data folder: one PNG per icon id,
/// cut once. Another game version or other mods' menu files empty it.
pub struct OneIcons {
    dir: PathBuf,
}

impl OneIcons {
    /// The cache in `data_dir` for icons cut from `stamp` ([`one_stamp`]).
    pub fn open(data_dir: &Path, stamp: &str) -> Result<Self> {
        let dir = data_dir.join(DIR).join(ONE_DIR);
        let stamp_file = dir.join(ONE_STAMP);
        if std::fs::read_to_string(&stamp_file).ok().as_deref() != Some(stamp) {
            // Cut from something else: the old pictures go.
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().is_some_and(|x| x == "png" || x == "partial") {
                        let _ = std::fs::remove_file(p);
                    }
                }
            }
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            write(&stamp_file, stamp.as_bytes())?;
        }
        Ok(Self { dir })
    }

    fn path(&self, icon_id: u32) -> PathBuf {
        self.dir.join(format!("{icon_id}.png"))
    }

    /// An icon cut before, if any.
    pub fn cached(&self, icon_id: u32) -> Option<Vec<u8>> {
        std::fs::read(self.path(icon_id))
            .ok()
            .filter(|b| b.starts_with(b"\x89PNG"))
    }

    /// Cuts an icon out of `source` as the sheets do (square, resized to
    /// [`ONE_SIZE`]), keeps it and gives its PNG.
    pub fn cut(&self, source: &dyn IconSource, icon_id: u32) -> Result<Vec<u8>> {
        if icon_id == 0 || icon_id > MAX_ICON_ID {
            return Err(format!("no icon {icon_id}"));
        }
        let icon = source.item_icon(icon_id)?;
        if icon.width != icon.height || icon.width == 0 {
            return Err(format!("icon {icon_id} is {}x{}", icon.width, icon.height));
        }
        let png = encode_png(&resize(&icon, ONE_SIZE, ONE_SIZE))?;
        write(&self.path(icon_id), &png)?;
        Ok(png)
    }
}
