//! The game's menu icons, cut from the player's own game files.
//!
//! The menu's small pictures (item icons, map symbols, status icons) are
//! packed into texture atlases: `menu/low/01_common.tpf.dcx` holds the
//! atlases (`SB_Icon_00`, `SB_MapCursor`, ...; BC7) and
//! `menu/low/01_common.sblytbnd.dcx` one layout file per atlas, which
//! names every picture's rectangle:
//!
//! ```xml
//! <TextureAtlas imagePath="SB_Icon_00.png">
//!   <SubTexture name="MENU_ItemIcon_00001.png" x="1476" y="1804" width="160" height="160" half="0"/>
//! ```
//!
//! An item's icon is `MENU_ItemIcon_<iconId, five digits>` (the `iconId` of
//! its `EquipParam*` row), 160 px a side. The rectangles are in the
//! atlas's own pixels; `half="1"` marks a picture stored at half its
//! `menu/hi` size (the rectangle is the stored one all the same). The
//! `low` files are used: their item icons are the same 160 px as
//! `menu/hi`'s and the file is smaller.
//!
//! [`MenuIcons::open`] reads both files once (about 175 MB unpacked, held
//! until dropped); [`MenuIcons::get`] decodes only the blocks of the
//! picture asked for. [`resize`], [`Sheet`] and [`encode_png`] turn the
//! pictures into what the page loads. Nothing of the game ships with the
//! mod: the results go to the data folder.
//!
//! A mod's layout or texture file can be an older or partial copy (a
//! button-prompt mod made from an earlier game lacks the newer items'
//! icons): every picture the mod's files do not have is cut from the
//! game's own layout and textures, everything else from the mod's
//! ([`MenuIcons::with_mod`], [`Origin`]). Item icons and map symbols on
//! the game's own textures always take the game's rectangle ([`DRAWN`]):
//! such a copy points them at places the game has since repacked.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;

use crate::archive::{Archive, find_pem_keys};
use crate::game::decompress_dcx;
use crate::mods::ModFiles;
use crate::texture::{Rgba, dds_size, decode_dds_region, parse_tpf};
use crate::{Decompress, Result, binder};

/// The layout files and the atlases they describe, in the game's archives.
pub const LAYOUTS: &str = "/menu/low/01_common.sblytbnd.dcx";
pub const TEXTURES: &str = "/menu/low/01_common.tpf.dcx";
/// The same pair at full size: read when a mod replaces only these.
pub const LAYOUTS_HI: &str = "/menu/hi/01_common.sblytbnd.dcx";
pub const TEXTURES_HI: &str = "/menu/hi/01_common.tpf.dcx";

/// The layout and texture files to read with these mods.
pub fn paths(mods: &ModFiles) -> (&'static str, &'static str) {
    let has = |a: &str, b: &str| mods.find(a).is_some() || mods.find(b).is_some();
    if !has(LAYOUTS, TEXTURES) && has(LAYOUTS_HI, TEXTURES_HI) {
        (LAYOUTS_HI, TEXTURES_HI)
    } else {
        (LAYOUTS, TEXTURES)
    }
}

/// Identifies the mods' menu pictures (empty without any), for the stamps
/// of what is cut from them.
pub fn mods_stamp(mods: &ModFiles) -> String {
    let (layouts, textures) = paths(mods);
    [layouts, textures]
        .into_iter()
        .filter_map(|p| mods.find(p).map(|f| format!("{p}:{}:{}", f.size, f.mtime)))
        .collect::<Vec<_>>()
        .join(";")
}

const MAX_ATLASES: usize = 1024;
const MAX_PICTURES: usize = 100_000;
/// Largest picture cut out (px a side).
const MAX_PICTURE: u32 = 2048;

/// A picture's rectangle in its atlas, as the layout file gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sub {
    /// The atlas texture's name (`SB_Icon_00`).
    pub atlas: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// `half="1"`: stored at half the size it has in `menu/hi`.
    pub half: bool,
}

/// The value of `name="..."` in an XML tag.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    loop {
        let at = rest.find(name)?;
        let before_ok = rest[..at]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_whitespace());
        let after = &rest[at + name.len()..];
        if before_ok && let Some(v) = after.strip_prefix("=\"") {
            return v.split('"').next();
        }
        rest = after;
    }
}

fn stem(name: &str) -> &str {
    name.strip_suffix(".png").unwrap_or(name)
}

/// Reads one layout file: the atlas it describes and its pictures (name
/// without `.png`). `None` if it is no texture atlas.
pub fn parse_layout(xml: &str) -> Option<(String, Vec<(String, Sub)>)> {
    let head = xml.find("<TextureAtlas")?;
    let head_end = head + xml[head..].find('>')?;
    let atlas = stem(attr(&xml[head..head_end], "imagePath")?).to_string();
    let mut subs = Vec::new();
    let mut rest = &xml[head_end..];
    while let Some(at) = rest.find("<SubTexture") {
        let Some(end) = rest[at..].find('>') else {
            break;
        };
        let tag = &rest[at..at + end];
        rest = &rest[at + end..];
        let num = |n: &str| attr(tag, n).and_then(|v| v.trim().parse::<u32>().ok());
        let (Some(name), Some(x), Some(y), Some(width), Some(height)) = (
            attr(tag, "name"),
            num("x"),
            num("y"),
            num("width"),
            num("height"),
        ) else {
            continue;
        };
        subs.push((
            stem(name).to_string(),
            Sub {
                atlas: atlas.clone(),
                x,
                y,
                width,
                height,
                half: attr(tag, "half") == Some("1"),
            },
        ));
        if subs.len() > MAX_PICTURES {
            break;
        }
    }
    Some((atlas, subs))
}

/// Every picture of a layout binder (`*.sblytbnd`, unpacked) by name. A
/// name in more than one atlas keeps its first place.
pub fn parse_layouts(bnd: &[u8]) -> Result<HashMap<String, Sub>> {
    let mut out = HashMap::new();
    let files = binder::parse(bnd)?;
    if files.len() > MAX_ATLASES {
        return Err(format!("{} layout files", files.len()));
    }
    for f in files {
        if !f.name.ends_with(".layout") {
            continue;
        }
        let bytes = usize::try_from(f.offset)
            .ok()
            .and_then(|o| Some(o..o.checked_add(usize::try_from(f.size).ok()?)?))
            .and_then(|r| bnd.get(r))
            .ok_or_else(|| format!("{} outside the binder", f.name))?;
        let Some((_, subs)) = parse_layout(&String::from_utf8_lossy(bytes)) else {
            continue;
        };
        for (name, sub) in subs {
            if out.len() >= MAX_PICTURES {
                return Err("too many pictures in the layout files".into());
            }
            out.entry(name).or_insert(sub);
        }
    }
    if out.is_empty() {
        return Err("no pictures in the layout files".into());
    }
    Ok(out)
}

/// The name of an item's icon in the layouts.
pub fn item_icon_name(icon_id: u32) -> String {
    format!("MENU_ItemIcon_{icon_id:05}")
}

/// Where a picture is cut from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The game's own files; no mod has menu files.
    Game,
    /// A mod's layout or texture file (the mod's version of the picture).
    Mod,
    /// The game's own layout and texture, though a mod has menu files: the
    /// mod's layout lacks the picture (an older or partial copy), the
    /// mod's textures lack its atlas, or (item icons, map symbols) the
    /// mod has a layout but no textures of its own for it.
    Fallback,
}

/// The pictures that are drawn for their look: item icons and map
/// symbols. A mod's layout alone cannot repaint them, only point them at
/// another place of the game's textures, and a copy made from an older
/// game points at what the game has since moved there (the DLC icons'
/// atlas was repacked in a later patch); so on the game's own textures
/// they always take the game's rectangle. A mod's own textures still win.
pub const DRAWN: [&str; 2] = ["MENU_ItemIcon_", "MENU_MAP_"];

fn is_drawn(name: &str) -> bool {
    DRAWN.iter().any(|p| name.starts_with(p))
}

/// How many pictures of a set came from where.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Origins {
    /// From a mod's layout or textures.
    pub from_mods: usize,
    /// From the game's own files while a mod has menu files.
    pub fell_back: usize,
}

impl Origins {
    pub fn add(&mut self, origin: Origin) {
        match origin {
            Origin::Game => {}
            Origin::Mod => self.from_mods += 1,
            Origin::Fallback => self.fell_back += 1,
        }
    }
}

/// A texture pack's atlases: name → its DDS file in `tpf`.
struct Textures {
    tpf: Vec<u8>,
    atlases: HashMap<String, Range<usize>>,
}

impl Textures {
    fn new(tpf: Vec<u8>) -> Result<Self> {
        let base = tpf.as_ptr() as usize;
        let atlases = parse_tpf(&tpf)?
            .into_iter()
            .map(|t| {
                let start = t.dds.as_ptr() as usize - base;
                (t.name, start..start + t.dds.len())
            })
            .collect();
        Ok(Self { tpf, atlases })
    }

    /// Only the atlases `keep`, copied out; the rest is let go.
    fn only(self, keep: &HashSet<String>) -> Self {
        let mut tpf = Vec::new();
        let mut atlases = HashMap::new();
        for (name, range) in self.atlases {
            if keep.contains(&name)
                && let Some(dds) = self.tpf.get(range)
            {
                let start = tpf.len();
                tpf.extend_from_slice(dds);
                atlases.insert(name, start..tpf.len());
            }
        }
        Self { tpf, atlases }
    }

    /// Whether a picture's atlas is here and its rectangle inside it (a
    /// layout made for an older game can point past a newer atlas).
    fn fits(&self, sub: &Sub) -> bool {
        self.dds(&sub.atlas)
            .and_then(|dds| dds_size(dds).ok())
            .is_some_and(|(w, h)| {
                u64::from(sub.x) + u64::from(sub.width) <= w as u64
                    && u64::from(sub.y) + u64::from(sub.height) <= h as u64
            })
    }

    fn dds(&self, atlas: &str) -> Option<&[u8]> {
        self.atlases
            .get(atlas)
            .and_then(|r| self.tpf.get(r.clone()))
    }
}

/// One way to the pictures: a layout and the textures its rectangles are
/// in (indexes into [`MenuIcons`]' lists).
struct Layer {
    layout: usize,
    textures: usize,
    origin: Origin,
}

/// The game's menu pictures: the layouts and the atlases, read once.
///
/// With a mod's menu files there are two layers, tried in order: the
/// mod's (its layout, or the game's when it has only textures; its
/// textures, or the game's when it has only a layout, as the game itself
/// pairs them) and the game's own. A picture the mod's layout does not
/// name, or whose atlas the mod's textures do not have, is cut from the
/// game's layout and textures; everywhere else the mod's version wins,
/// except for the [`DRAWN`] pictures on the game's own textures.
pub struct MenuIcons {
    layouts: Vec<HashMap<String, Sub>>,
    textures: Vec<Textures>,
    layers: Vec<Layer>,
    /// Which of `textures` is the game's own (when read).
    game_textures: Option<usize>,
    /// A mod's file that could not be read (its part is left out).
    pub notes: Vec<String>,
}

impl MenuIcons {
    /// Reads the layouts and atlases the game runs with: the mods' files
    /// first, the game's archives for every picture they lack. The
    /// `menu/low` pair as before, unless the mods replace only the
    /// `menu/hi` pair (its item icons have the same size).
    pub fn open(game_dir: &Path, mods: &ModFiles, oodle: &dyn Decompress) -> Result<Self> {
        let (layouts, textures) = paths(mods);
        let mut archive = None;
        let mut from_archive = |path: &str| -> Result<Vec<u8>> {
            if archive.is_none() {
                let exe = std::fs::read(game_dir.join("eldenring.exe"))
                    .map_err(|e| format!("read eldenring.exe: {e}"))?;
                let keys = find_pem_keys(&exe);
                archive = Some(Archive::open(game_dir, "Data0", &keys)?);
            }
            let packed = archive.as_mut().expect("just opened").read(path)?;
            decompress_dcx(oodle, &packed).map_err(|e| format!("{path}: {e}"))
        };
        let from_mod = |path: &str| {
            mods.read(path).map(|packed| {
                packed.and_then(|b| decompress_dcx(oodle, &b).map_err(|e| format!("{path}: {e}")))
            })
        };
        let game_layouts = from_archive(layouts)?;
        Self::with_mod(
            &game_layouts,
            &mut || from_archive(textures),
            from_mod(layouts),
            from_mod(textures),
        )
    }

    /// From an unpacked layout binder and texture pack (no mod).
    pub fn from_parts(layout_bnd: &[u8], tpf: Vec<u8>) -> Result<Self> {
        let mut tpf = Some(tpf);
        Self::with_mod(
            layout_bnd,
            &mut || tpf.take().ok_or_else(|| "textures read twice".to_string()),
            None,
            None,
        )
    }

    /// From the game's unpacked layout binder, its texture pack (`game_tpf`
    /// is called only when a picture needs it) and a mod's unpacked layout
    /// binder and texture pack (`None`: the mod has no such file; an
    /// error: it has one that cannot be read, and its part is left out,
    /// with a note).
    pub fn with_mod(
        game_layouts: &[u8],
        game_tpf: &mut dyn FnMut() -> Result<Vec<u8>>,
        mod_layouts: Option<Result<Vec<u8>>>,
        mod_tpf: Option<Result<Vec<u8>>>,
    ) -> Result<Self> {
        let has_mod = mod_layouts.is_some() || mod_tpf.is_some();
        let mut notes = Vec::new();
        let mut layouts = vec![parse_layouts(game_layouts)?];
        let mod_layout = match mod_layouts.map(|r| r.and_then(|b| parse_layouts(&b))) {
            None => None,
            Some(Ok(subs)) => {
                layouts.push(subs);
                Some(1)
            }
            Some(Err(e)) => {
                notes.push(format!("the mod's menu layouts: {e}"));
                None
            }
        };
        let mod_textures = match mod_tpf.map(|r| r.and_then(Textures::new)) {
            None => None,
            Some(Ok(t)) => Some(t),
            Some(Err(e)) => {
                notes.push(format!("the mod's menu textures: {e}"));
                None
            }
        };
        let game_origin = if has_mod {
            Origin::Fallback
        } else {
            Origin::Game
        };
        let mut textures = Vec::new();
        let mut layers = Vec::new();
        let mut game_textures = Some(0);
        match (mod_layout, mod_textures) {
            (None, None) => {
                textures.push(Textures::new(game_tpf()?)?);
                layers.push(Layer {
                    layout: 0,
                    textures: 0,
                    origin: game_origin,
                });
            }
            // The mod's layout on the game's textures, then the game's.
            (Some(layout), None) => {
                textures.push(Textures::new(game_tpf()?)?);
                for (layout, origin) in [(layout, Origin::Mod), (0, game_origin)] {
                    layers.push(Layer {
                        layout,
                        textures: 0,
                        origin,
                    });
                }
            }
            // The mod's textures (on its layout or the game's); the
            // game's textures only for the atlases of the pictures they
            // cannot give.
            (layout, Some(own)) => {
                let layout = layout.unwrap_or(0);
                let needed: HashSet<String> = layouts[0]
                    .iter()
                    .filter(|(name, _)| layouts[layout].get(*name).is_none_or(|sub| !own.fits(sub)))
                    .map(|(_, sub)| sub.atlas.clone())
                    .collect();
                textures.push(own);
                game_textures = None;
                layers.push(Layer {
                    layout,
                    textures: 0,
                    origin: Origin::Mod,
                });
                if !needed.is_empty() {
                    match game_tpf().and_then(Textures::new) {
                        Ok(game) => {
                            textures.push(game.only(&needed));
                            game_textures = Some(1);
                            layers.push(Layer {
                                layout: 0,
                                textures: 1,
                                origin: game_origin,
                            });
                        }
                        Err(e) => notes.push(format!("the game's menu textures: {e}")),
                    }
                }
            }
        }
        Ok(Self {
            layouts,
            textures,
            layers,
            game_textures,
            notes,
        })
    }

    /// The layer a picture is cut from and its rectangle there: the first
    /// layer whose layout names it and whose textures have its atlas with
    /// the rectangle inside (or, if none has, the first that names it);
    /// a mod's layout is passed over for the drawn pictures on the game's
    /// textures.
    fn locate(&self, name: &str) -> Option<(&Layer, &Sub)> {
        let mut named = None;
        for layer in &self.layers {
            // A mod's layout on the game's textures: item icons and map
            // symbols the game names take the game's rectangle ([`DRAWN`]).
            if layer.layout != 0
                && Some(layer.textures) == self.game_textures
                && is_drawn(name)
                && self.layouts[0].contains_key(name)
            {
                continue;
            }
            if let Some(sub) = self.layouts[layer.layout].get(name) {
                if self.textures[layer.textures].fits(sub) {
                    return Some((layer, sub));
                }
                named.get_or_insert((layer, sub));
            }
        }
        named
    }

    /// How many pictures the layouts name.
    pub fn len(&self) -> usize {
        self.names().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every picture's name (`MENU_ItemIcon_00001`, `MENU_MAP_...`), once.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let mut seen = HashSet::new();
        self.layers
            .iter()
            .flat_map(|l| self.layouts[l.layout].keys())
            .map(String::as_str)
            .filter(move |n| seen.insert(*n))
    }

    /// A picture's rectangle as the layout it is cut from gives it.
    pub fn sub(&self, name: &str) -> Option<&Sub> {
        self.locate(name).map(|(_, sub)| sub)
    }

    /// Where a picture is cut from.
    pub fn origin(&self, name: &str) -> Option<Origin> {
        self.locate(name).map(|(layer, _)| layer.origin)
    }

    /// Whether a mod's menu files are part of these pictures.
    pub fn has_mod(&self) -> bool {
        self.layers.iter().any(|l| l.origin != Origin::Game)
    }

    /// A picture's rectangle in its atlas: `(x, y, width, height)`.
    pub fn rect(&self, name: &str) -> Option<(u32, u32, u32, u32)> {
        let s = self.sub(name)?;
        Some((s.x, s.y, s.width, s.height))
    }

    /// Cuts a picture out of its atlas.
    pub fn get(&self, name: &str) -> Result<Rgba> {
        let (layer, sub) = self
            .locate(name)
            .ok_or_else(|| format!("no picture {name} in the layouts"))?;
        let (x, y, w, h) = (sub.x, sub.y, sub.width, sub.height);
        if w == 0 || h == 0 || w > MAX_PICTURE || h > MAX_PICTURE {
            return Err(format!("{name}: unexpected size {w}x{h}"));
        }
        let dds = self.textures[layer.textures]
            .dds(&sub.atlas)
            .ok_or_else(|| format!("{name}: no atlas {}", sub.atlas))?;
        decode_dds_region(dds, x as usize, y as usize, w as usize, h as usize)
            .map_err(|e| format!("{name} in {}: {e}", sub.atlas))
    }

    /// An item's icon by its `iconId`.
    pub fn item_icon(&self, icon_id: u32) -> Result<Rgba> {
        self.get(&item_icon_name(icon_id))
    }

    /// The size of an atlas texture (the first textures that have it).
    pub fn atlas_size(&self, atlas: &str) -> Result<(usize, usize)> {
        let dds = self
            .textures
            .iter()
            .find_map(|t| t.dds(atlas))
            .ok_or_else(|| format!("no atlas {atlas}"))?;
        dds_size(dds)
    }
}

/// Scales a picture to `width` x `height`, averaging the source pixels
/// each new pixel covers (weighted by their opacity, so transparent
/// pixels do not darken the edges).
pub fn resize(src: &Rgba, width: usize, height: usize) -> Rgba {
    let mut pixels = vec![0u8; width * height * 4];
    if src.width == 0 || src.height == 0 || src.pixels.len() < src.width * src.height * 4 {
        return Rgba {
            width,
            height,
            pixels,
        };
    }
    // Each new pixel covers [lo, hi) of the source axis; the weights of
    // the source pixels it touches.
    let spans = |from: usize, to: usize| -> Vec<Vec<(usize, f32)>> {
        let scale = from as f32 / to as f32;
        (0..to)
            .map(|i| {
                let (lo, hi) = (i as f32 * scale, (i + 1) as f32 * scale);
                let first = lo.floor() as usize;
                let last = (hi.ceil() as usize).clamp(first + 1, from);
                (first.min(from - 1)..last)
                    .map(|s| {
                        let cover = (hi.min(s as f32 + 1.0) - lo.max(s as f32)).max(0.0);
                        (s, if scale < 1.0 { 1.0 } else { cover })
                    })
                    .filter(|w| w.1 > 0.0)
                    .collect()
            })
            .collect()
    };
    let (xs, ys) = (spans(src.width, width), spans(src.height, height));
    for (y, rows) in ys.iter().enumerate() {
        for (x, cols) in xs.iter().enumerate() {
            let (mut rgb, mut alpha, mut total) = ([0f32; 3], 0f32, 0f32);
            for &(sy, wy) in rows {
                for &(sx, wx) in cols {
                    let p = &src.pixels[(sy * src.width + sx) * 4..][..4];
                    let w = wx * wy;
                    let a = p[3] as f32 * w;
                    for c in 0..3 {
                        rgb[c] += p[c] as f32 * a;
                    }
                    alpha += a;
                    total += w;
                }
            }
            let out = &mut pixels[(y * width + x) * 4..][..4];
            if alpha > 0.0 && total > 0.0 {
                for c in 0..3 {
                    out[c] = (rgb[c] / alpha).round().clamp(0.0, 255.0) as u8;
                }
                out[3] = (alpha / total).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Rgba {
        width,
        height,
        pixels,
    }
}

/// A sprite sheet: square cells of `cell` px, `cols` a row, filled in
/// order. The page finds picture `i` at column `i % cols`, row `i / cols`.
pub struct Sheet {
    pub cell: usize,
    pub cols: usize,
    count: usize,
    pixels: Vec<u8>,
}

impl Sheet {
    pub fn new(cell: usize, cols: usize) -> Self {
        Self {
            cell: cell.max(1),
            cols: cols.max(1),
            count: 0,
            pixels: Vec::new(),
        }
    }

    /// Columns that make a sheet of `count` pictures about square.
    pub fn cols_for(count: usize) -> usize {
        ((count as f64).sqrt().ceil() as usize).clamp(1, 64)
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Adds a picture (scaled to the cell if it is another size) and
    /// returns its index.
    pub fn push(&mut self, picture: &Rgba) -> usize {
        let scaled;
        let p = if picture.width == self.cell && picture.height == self.cell {
            picture
        } else {
            scaled = resize(picture, self.cell, self.cell);
            &scaled
        };
        let index = self.count;
        let (col, row) = (index % self.cols, index / self.cols);
        let pitch = self.cols * self.cell * 4;
        self.pixels.resize(pitch * self.cell * (row + 1), 0);
        for y in 0..self.cell {
            let at = (row * self.cell + y) * pitch + col * self.cell * 4;
            self.pixels[at..at + self.cell * 4]
                .copy_from_slice(&p.pixels[y * self.cell * 4..(y + 1) * self.cell * 4]);
        }
        self.count += 1;
        index
    }

    /// The sheet as one picture.
    pub fn finish(self) -> Rgba {
        let width = if self.count == 0 {
            0
        } else {
            self.cols * self.cell
        };
        Rgba {
            width,
            height: self.pixels.len() / (width * 4).max(1),
            pixels: self.pixels,
        }
    }
}

/// Encodes a picture as a PNG file (RGBA, 8 bit).
pub fn encode_png(image: &Rgba) -> Result<Vec<u8>> {
    if image.width == 0 || image.height == 0 || image.pixels.len() != image.width * image.height * 4
    {
        return Err("empty or damaged picture".into());
    }
    let mut out = Vec::with_capacity(image.pixels.len() / 4);
    let mut enc = png::Encoder::new(&mut out, image.width as u32, image.height as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Default);
    enc.set_adaptive_filter(png::AdaptiveFilterType::Adaptive);
    let mut writer = enc.write_header().map_err(|e| format!("png: {e}"))?;
    writer
        .write_image_data(&image.pixels)
        .map_err(|e| format!("png: {e}"))?;
    writer.finish().map_err(|e| format!("png: {e}"))?;
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::texture::tests::{blocks_bc1, solid_bc1, tpf, tpf_many};

    /// A layout file for `atlas` with the pictures `(name, x, y, w, h, half)`.
    pub fn layout(atlas: &str, subs: &[(&str, u32, u32, u32, u32, bool)]) -> String {
        let mut s = format!("<TextureAtlas imagePath=\"{atlas}.png\">\r\n");
        for (name, x, y, w, h, half) in subs {
            s.push_str(&format!(
                "\t<SubTexture name=\"{name}.png\" x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" half=\"{}\"/>\r\n",
                *half as u8
            ));
        }
        s.push_str("</TextureAtlas>\r\n");
        s
    }

    /// A made-up atlas, 64 x 32: every 8 x 8 cell one colour (red where
    /// the cell column is even, blue where it is odd; green in the
    /// second cell row), with three item icons and a map symbol in its
    /// layout.
    pub fn made_up() -> MenuIcons {
        let dds = blocks_bc1(64, 32, |bx, by| match ((bx / 2) % 2, (by / 2) % 2) {
            (_, 1) => 0x07E0,
            (0, _) => 0xF800,
            _ => 0x001F,
        });
        let xml = layout(
            "SB_Icon_00",
            &[
                ("MENU_ItemIcon_00001", 0, 0, 8, 8, false),
                ("MENU_ItemIcon_00002", 8, 0, 8, 8, false),
                ("MENU_ItemIcon_00650", 16, 8, 8, 8, false),
                ("MENU_MAP_Test", 8, 8, 8, 8, true),
                ("MENU_ItemIcon_09999", 60, 0, 8, 8, false),
            ],
        );
        let other = layout("SB_Missing", &[("MENU_Lost", 0, 0, 8, 8, false)]);
        let bnd = crate::binder::tests::bnd4(&[
            ("N:\\GR\\Low\\SB_Icon_00.layout", xml.as_bytes()),
            ("N:\\GR\\Low\\SB_Missing.layout", other.as_bytes()),
            ("N:\\GR\\Low\\readme.txt", b"no layout"),
        ]);
        MenuIcons::from_parts(&bnd, tpf("SB_Icon_00", &dds)).unwrap()
    }

    fn all(p: &Rgba, c: [u8; 4]) -> bool {
        p.pixels.chunks(4).all(|x| x == c)
    }

    #[test]
    fn reads_layouts() {
        let xml = layout(
            "SB_Icon_07_dlc",
            &[("MENU_ItemIcon_20001", 1476, 1804, 160, 160, false)],
        );
        let (atlas, subs) = parse_layout(&xml).unwrap();
        assert_eq!(atlas, "SB_Icon_07_dlc");
        assert_eq!(
            subs,
            vec![(
                "MENU_ItemIcon_20001".to_string(),
                Sub {
                    atlas: "SB_Icon_07_dlc".into(),
                    x: 1476,
                    y: 1804,
                    width: 160,
                    height: 160,
                    half: false
                }
            )]
        );
        assert!(parse_layout("<Other/>").is_none());
        // Damaged tags are left out, never a panic.
        let bad = "<TextureAtlas imagePath=\"A.png\"><SubTexture name=\"x.png\" x=\"1\"/><SubTexture name=\"y.png\" x=\"a\" y=\"1\" width=\"2\" height=\"2\"/><SubTexture";
        assert_eq!(parse_layout(bad).unwrap().1.len(), 0);
        for cut in 0..xml.len() {
            if xml.is_char_boundary(cut) {
                let _ = parse_layout(&xml[..cut]);
            }
        }
        assert_eq!(item_icon_name(1), "MENU_ItemIcon_00001");
        assert_eq!(item_icon_name(20650), "MENU_ItemIcon_20650");
    }

    #[test]
    fn cuts_icons_from_an_atlas() {
        let icons = made_up();
        assert_eq!(icons.len(), 6);
        assert_eq!(icons.atlas_size("SB_Icon_00").unwrap(), (64, 32));
        assert_eq!(icons.rect("MENU_ItemIcon_00002"), Some((8, 0, 8, 8)));
        let red = icons.item_icon(1).unwrap();
        assert_eq!((red.width, red.height), (8, 8));
        assert!(all(&red, [255, 0, 0, 255]));
        assert!(all(&icons.item_icon(2).unwrap(), [0, 0, 255, 255]));
        assert!(all(&icons.item_icon(650).unwrap(), [0, 255, 0, 255]));
        assert!(icons.sub("MENU_MAP_Test").unwrap().half);
        assert_eq!(icons.rect("MENU_MAP_Test"), Some((8, 8, 8, 8)));
        assert!(all(&icons.get("MENU_MAP_Test").unwrap(), [0, 255, 0, 255]));
        // Not in the layouts, outside its atlas, an atlas that is not there.
        assert!(icons.item_icon(3).is_err());
        assert!(icons.item_icon(9999).is_err());
        assert!(icons.get("MENU_Lost").is_err());
    }

    #[test]
    fn damaged_files_give_errors() {
        assert!(MenuIcons::from_parts(b"", Vec::new()).is_err());
        let bnd =
            crate::binder::tests::bnd4(&[("a.layout", b"<TextureAtlas imagePath=\"A.png\">")]);
        assert!(MenuIcons::from_parts(&bnd, b"TPF".to_vec()).is_err());
        let xml = layout("A", &[("p", 0, 0, 8, 8, true)]);
        let bnd = crate::binder::tests::bnd4(&[("a.layout", xml.as_bytes())]);
        assert!(MenuIcons::from_parts(&bnd, b"TPF".to_vec()).is_err());
        let mut dds = blocks_bc1(8, 8, |_, _| 0xF800);
        dds.truncate(130);
        let icons = MenuIcons::from_parts(&bnd, tpf("A", &dds)).unwrap();
        assert!(icons.get("p").is_err());
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    /// The game's files of [`made_up`] with a second, newer atlas
    /// (`SB_Icon_07_dlc`, all blue) and a newer item's icon in it.
    fn game_files() -> (Vec<u8>, Vec<u8>) {
        let icons = blocks_bc1(64, 32, |bx, by| match ((bx / 2) % 2, (by / 2) % 2) {
            (_, 1) => 0x07E0,
            (0, _) => 0xF800,
            _ => 0x001F,
        });
        let dlc = solid_bc1(16, 16, 0x001F);
        let base = layout(
            "SB_Icon_00",
            &[
                ("MENU_ItemIcon_00001", 0, 0, 8, 8, false),
                ("MENU_ItemIcon_00002", 8, 0, 8, 8, false),
                ("MENU_ItemIcon_00650", 16, 8, 8, 8, false),
                ("MENU_KeyIcon_A", 0, 0, 8, 8, false),
            ],
        );
        let newer = layout(
            "SB_Icon_07_dlc",
            &[("MENU_ItemIcon_15700", 0, 0, 8, 8, false)],
        );
        let bnd = crate::binder::tests::bnd4(&[
            ("SB_Icon_00.layout", base.as_bytes()),
            ("SB_Icon_07_dlc.layout", newer.as_bytes()),
        ]);
        let tpf = tpf_many(&[("SB_Icon_00", &icons), ("SB_Icon_07_dlc", &dlc)]);
        (bnd, tpf)
    }

    /// A mod's layout made from an older game: no `SB_Icon_07_dlc`, icon
    /// 650 where the newer atlas ends, icon 2 where the game now has
    /// another, the button prompt moved to a green cell, and pictures of
    /// its own.
    fn older_mod_layout() -> Vec<u8> {
        let xml = layout(
            "SB_Icon_00",
            &[
                ("MENU_ItemIcon_00001", 0, 0, 8, 8, false),
                ("MENU_KeyIcon_A", 0, 8, 8, 8, false),
                ("MENU_KeyIcon_PS", 8, 8, 8, 8, false),
                // Past the newer game's atlas: the game's rectangle.
                ("MENU_ItemIcon_00650", 60, 40, 8, 8, false),
                // Where the game has since put another icon.
                ("MENU_ItemIcon_00002", 0, 8, 8, 8, false),
                // An icon of its own.
                ("MENU_ItemIcon_00777", 8, 8, 8, 8, false),
            ],
        );
        crate::binder::tests::bnd4(&[("SB_Icon_00.layout", xml.as_bytes())])
    }

    fn cut(icons: &MenuIcons, name: &str) -> (Option<Origin>, Option<[u8; 4]>) {
        let colour = icons.get(name).ok().map(|p| {
            let c: [u8; 4] = p.pixels[..4].try_into().unwrap();
            assert!(all(&p, c), "{name} is one colour");
            c
        });
        (icons.origin(name), colour)
    }

    #[test]
    fn an_older_mod_layout_is_completed_from_the_game() {
        let (bnd, tpf) = game_files();
        let mut reads = 0;
        let icons = MenuIcons::with_mod(
            &bnd,
            &mut || {
                reads += 1;
                Ok(tpf.clone())
            },
            Some(Ok(older_mod_layout())),
            None,
        )
        .unwrap();
        assert_eq!(reads, 1);
        assert!(icons.notes.is_empty());
        assert!(icons.has_mod());
        // The mod's versions win, on the game's textures.
        assert_eq!(
            cut(&icons, "MENU_KeyIcon_A"),
            (Some(Origin::Mod), Some(GREEN))
        );
        assert_eq!(
            cut(&icons, "MENU_KeyIcon_PS"),
            (Some(Origin::Mod), Some(GREEN))
        );
        // Item icons the game names keep the game's rectangle on its own
        // textures (the mod's may point at what the game moved there);
        // one only the mod names is the mod's.
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_00001"),
            (Some(Origin::Fallback), Some(RED))
        );
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_00002"),
            (Some(Origin::Fallback), Some(BLUE))
        );
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_00777"),
            (Some(Origin::Mod), Some(GREEN))
        );
        // What it lacks comes from the game's layout.
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_00650"),
            (Some(Origin::Fallback), Some(GREEN))
        );
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_15700"),
            (Some(Origin::Fallback), Some(BLUE))
        );
        assert_eq!(icons.rect("MENU_KeyIcon_A"), Some((0, 8, 8, 8)));
        assert_eq!(icons.origin("MENU_ItemIcon_00003"), None);
        assert_eq!(icons.len(), 7);
        assert_eq!(icons.atlas_size("SB_Icon_07_dlc").unwrap(), (16, 16));
        // Without the mod: the game's own.
        let plain = MenuIcons::from_parts(&bnd, tpf.clone()).unwrap();
        assert!(!plain.has_mod());
        assert_eq!(
            cut(&plain, "MENU_KeyIcon_A"),
            (Some(Origin::Game), Some(RED))
        );
        assert_eq!(plain.len(), 5);
    }

    #[test]
    fn a_mod_texture_without_an_atlas_falls_back() {
        let (bnd, tpf) = game_files();
        // Repainted icons: the base atlas all green, no DLC atlas.
        let own = tpf_many(&[("SB_Icon_00", &solid_bc1(64, 32, 0x07E0))]);
        let mut reads = 0;
        let icons = MenuIcons::with_mod(
            &bnd,
            &mut || {
                reads += 1;
                Ok(tpf.clone())
            },
            None,
            Some(Ok(own.clone())),
        )
        .unwrap();
        assert_eq!(reads, 1);
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_00001"),
            (Some(Origin::Mod), Some(GREEN))
        );
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_15700"),
            (Some(Origin::Fallback), Some(BLUE))
        );
        // Only the atlas needed is kept of the game's textures.
        assert_eq!(icons.textures[1].atlases.len(), 1);
        // Both of the mod's, its layout older: the game's layout and
        // textures for what it lacks.
        let icons = MenuIcons::with_mod(
            &bnd,
            &mut || Ok(tpf.clone()),
            Some(Ok(older_mod_layout())),
            Some(Ok(own.clone())),
        )
        .unwrap();
        assert_eq!(
            cut(&icons, "MENU_KeyIcon_A"),
            (Some(Origin::Mod), Some(GREEN))
        );
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_00002"),
            (Some(Origin::Mod), Some(GREEN))
        );
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_00650"),
            (Some(Origin::Fallback), Some(GREEN))
        );
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_15700"),
            (Some(Origin::Fallback), Some(BLUE))
        );
        // A mod with every atlas: the game's textures are not read.
        let full = tpf_many(&[
            ("SB_Icon_00", &solid_bc1(64, 32, 0x07E0)),
            ("SB_Icon_07_dlc", &solid_bc1(16, 16, 0xF800)),
        ]);
        let icons = MenuIcons::with_mod(
            &bnd,
            &mut || Err("not to be read".into()),
            None,
            Some(Ok(full)),
        )
        .unwrap();
        assert_eq!(
            cut(&icons, "MENU_ItemIcon_15700"),
            (Some(Origin::Mod), Some(RED))
        );
        assert!(icons.notes.is_empty());
    }

    #[test]
    fn a_damaged_mod_file_leaves_the_game_s() {
        let (bnd, tpf) = game_files();
        let icons = MenuIcons::with_mod(
            &bnd,
            &mut || Ok(tpf.clone()),
            Some(Ok(b"damaged".to_vec())),
            Some(Err("unreadable".into())),
        )
        .unwrap();
        assert_eq!(icons.notes.len(), 2);
        assert_eq!(
            cut(&icons, "MENU_KeyIcon_A"),
            (Some(Origin::Fallback), Some(RED))
        );
        assert_eq!(icons.len(), 5);
        // The game's own layout must be readable.
        assert!(MenuIcons::with_mod(b"", &mut || Ok(tpf.clone()), None, None).is_err());
    }

    #[test]
    fn resizes_by_averaging() {
        // 4 x 2: left half red, right half blue, the last column clear.
        let mut src = Rgba {
            width: 4,
            height: 2,
            pixels: Vec::new(),
        };
        for _ in 0..2 {
            src.pixels
                .extend_from_slice(&[255, 0, 0, 255, 255, 0, 0, 255]);
            src.pixels.extend_from_slice(&[0, 0, 255, 255, 0, 0, 0, 0]);
        }
        let half = resize(&src, 2, 1);
        assert_eq!(half.pixels, vec![255, 0, 0, 255, 0, 0, 255, 128]);
        let same = resize(&src, 4, 2);
        assert_eq!(same.pixels, src.pixels);
        let one = resize(&src, 1, 1);
        assert_eq!(one.pixels[3], 191);
        assert!(one.pixels[0] > one.pixels[2]);
        // Larger: every new pixel is the one it lies in.
        let big = resize(&src, 8, 4);
        assert_eq!(&big.pixels[0..4], &[255, 0, 0, 255]);
        assert_eq!(&big.pixels[4 * 4..4 * 4 + 4], &[0, 0, 255, 255]);
        // A damaged picture gives an empty one.
        let bad = Rgba {
            width: 9,
            height: 9,
            pixels: vec![1, 2, 3],
        };
        assert!(resize(&bad, 2, 2).pixels.iter().all(|&b| b == 0));
    }

    #[test]
    fn sheets_and_png() {
        let icons = made_up();
        let mut sheet = Sheet::new(4, 2);
        assert_eq!(sheet.push(&icons.item_icon(1).unwrap()), 0);
        assert_eq!(sheet.push(&icons.item_icon(2).unwrap()), 1);
        assert_eq!(sheet.push(&icons.item_icon(650).unwrap()), 2);
        assert_eq!(sheet.len(), 3);
        let image = sheet.finish();
        assert_eq!((image.width, image.height), (8, 8));
        let at = |x: usize, y: usize| &image.pixels[(y * 8 + x) * 4..][..4];
        assert_eq!(at(0, 0), [255, 0, 0, 255]);
        assert_eq!(at(4, 3), [0, 0, 255, 255]);
        assert_eq!(at(3, 4), [0, 255, 0, 255]);
        assert_eq!(at(4, 4), [0, 0, 0, 0]);
        let png = encode_png(&image).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..24], &[0, 0, 0, 8, 0, 0, 0, 8]);
        let empty = Rgba {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
        assert!(encode_png(&empty).is_err());
        assert_eq!(Sheet::cols_for(0), 1);
        assert_eq!(Sheet::cols_for(1477), 39);
        assert_eq!(Sheet::cols_for(1_000_000), 64);
    }
}
