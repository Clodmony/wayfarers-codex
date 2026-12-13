//! The game's own map symbols: which picture a symbol id stands for, and
//! where that picture is in the menu's texture atlases.
//!
//! - A symbol id (`WorldMapPointParam.iconId`, `BonfireWarpParam.iconId`)
//!   is a frame of one clip in the world map's menu file
//!   (`menu/02_120_worldmap.gfx`, a Scaleform file: SWF tags): frame 1 is
//!   the Site of Grace, 4 the catacombs, and so on. Each frame places one
//!   picture by name (`MENU_MAP_04`), scaled, with its anchor (the point
//!   that stands on the place) moved to the clip's origin. Some frames add
//!   a second picture on top (a mark for "cannot travel here"); only the
//!   first is used.
//! - The pictures are parts of three atlases in the common menu textures
//!   (`SB_MapCursor`, `SB_MapCursor_02`, `SB_MapCursor_03_dlc`), cut with
//!   `codex_map::icons` like the item icons. The clip's numbers are for
//!   the full-size pictures; a picture the atlas stores at half size is
//!   drawn twice as large.
//! - [`ensure`] cuts the symbols the places use into `symbols/` in the
//!   data folder, stamped with the places' build, so a game update cuts
//!   them again.
//!
//! Everything is read with bounds checks: a changed file gives an error or
//! fewer symbols, never a panic; a place whose symbol is not found gets a
//! simple shape on the page.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use codex_map::icons::{MenuIcons, Origins, encode_png, resize};
use serde::{Deserialize, Serialize};

use crate::Result;

/// The world map's menu file in the game's archives.
pub const GFX_PATH: &str = "/menu/02_120_worldmap.gfx";

const TAG_END: u16 = 0;
const TAG_SHOW_FRAME: u16 = 1;
const TAG_PLACE_2: u16 = 26;
const TAG_REMOVE_2: u16 = 28;
const TAG_SPRITE: u16 = 39;
const TAG_PLACE_3: u16 = 70;
/// Scaleform's "image from a file" tag.
const TAG_EXTERNAL_IMAGE: u16 = 1009;
const MAX_TAGS: usize = 200_000;
const MAX_FRAMES: usize = 4096;

/// The picture a frame shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The picture's name in the atlases (`MENU_MAP_04`).
    pub image: String,
    /// The picture is drawn this much smaller ...
    pub scale: f32,
    /// ... with its top left corner here from the place (clip pixels).
    pub dx: f32,
    pub dy: f32,
}

fn bytes(b: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    at.checked_add(len)
        .and_then(|end| b.get(at..end))
        .ok_or_else(|| format!("menu file truncated at {at:#x}"))
}

fn u16_at(b: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(bytes(b, at, 2)?.try_into().unwrap()))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(bytes(b, at, 4)?.try_into().unwrap()))
}

/// The tags from `at` to `end`: `(code, start of body, length)`.
fn tags(b: &[u8], mut at: usize, end: usize) -> Result<Vec<(u16, usize, usize)>> {
    let mut out = Vec::new();
    while at < end {
        if out.len() == MAX_TAGS {
            return Err("too many tags in the menu file".into());
        }
        let head = u16_at(b, at)?;
        at += 2;
        let (code, mut len) = (head >> 6, (head & 63) as usize);
        if len == 63 {
            len = u32_at(b, at)? as usize;
            at += 4;
        }
        bytes(b, at, len)?;
        out.push((code, at, len));
        at += len;
        if code == TAG_END {
            break;
        }
    }
    Ok(out)
}

/// Reads bits, most significant first.
struct Bits<'a> {
    b: &'a [u8],
    bit: usize,
}

impl Bits<'_> {
    fn unsigned(&mut self, n: u32) -> Result<u32> {
        let mut v = 0;
        for _ in 0..n {
            let byte = *self
                .b
                .get(self.bit >> 3)
                .ok_or("menu file truncated in a matrix")?;
            v = (v << 1) | ((byte >> (7 - (self.bit & 7))) & 1) as u32;
            self.bit += 1;
        }
        Ok(v)
    }

    fn signed(&mut self, n: u32) -> Result<i32> {
        let v = self.unsigned(n)? as i64;
        Ok(if n > 0 && n < 32 && v >> (n - 1) != 0 {
            (v - (1i64 << n)) as i32
        } else {
            v as i32
        })
    }
}

/// A placement's matrix: scale, whether it is turned or sheared, and the
/// translation in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Matrix {
    sx: f32,
    sy: f32,
    turned: bool,
    tx: f32,
    ty: f32,
}

fn matrix(b: &[u8], at: usize) -> Result<Matrix> {
    let mut r = Bits { b, bit: at * 8 };
    let mut m = Matrix {
        sx: 1.0,
        sy: 1.0,
        turned: false,
        tx: 0.0,
        ty: 0.0,
    };
    if r.unsigned(1)? == 1 {
        let n = r.unsigned(5)?;
        m.sx = r.signed(n)? as f32 / 65536.0;
        m.sy = r.signed(n)? as f32 / 65536.0;
    }
    if r.unsigned(1)? == 1 {
        let n = r.unsigned(5)?;
        let (a, c) = (r.signed(n)?, r.signed(n)?);
        m.turned = a.abs() > 64 || c.abs() > 64;
    }
    let n = r.unsigned(5)?;
    m.tx = r.signed(n)? as f32 / 20.0;
    m.ty = r.signed(n)? as f32 / 20.0;
    Ok(m)
}

/// A string with its length in front.
fn short_string(b: &[u8], at: usize) -> Result<(String, usize)> {
    let n = *b.get(at).ok_or("menu file truncated in a name")? as usize;
    let s = bytes(b, at + 1, n)?;
    Ok((String::from_utf8_lossy(s).into_owned(), at + 1 + n))
}

/// What a placement tag says: the depth, and the character and matrix it
/// sets (either may be left as it was).
fn placement(b: &[u8], code: u16, at: usize) -> Result<(u16, Option<u16>, Option<Matrix>)> {
    let flags = *b.get(at).ok_or("menu file truncated in a placement")?;
    let mut q = at + 1;
    let mut flags2 = 0;
    if code == TAG_PLACE_3 {
        flags2 = *b.get(q).ok_or("menu file truncated in a placement")?;
        q += 1;
    }
    let depth = u16_at(b, q)?;
    q += 2;
    if flags2 & 0x08 != 0 {
        // A class name, NUL-terminated.
        while *b.get(q).ok_or("menu file truncated in a class name")? != 0 {
            q += 1;
        }
        q += 1;
    }
    let mut character = None;
    if flags & 0x02 != 0 {
        character = Some(u16_at(b, q)?);
        q += 2;
    }
    let m = if flags & 0x04 != 0 {
        Some(matrix(b, q)?)
    } else {
        None
    };
    Ok((depth, character, m))
}

/// The frames of one clip that show a picture: frame number → picture.
fn clip_frames(
    b: &[u8],
    body: usize,
    len: usize,
    images: &HashMap<u16, String>,
) -> Result<BTreeMap<u16, Frame>> {
    let mut out = BTreeMap::new();
    // depth → (character, matrix)
    let mut shown: BTreeMap<u16, (Option<u16>, Option<Matrix>)> = BTreeMap::new();
    let mut frame = 1usize;
    for (code, at, _) in tags(b, body + 4, body + len)? {
        match code {
            TAG_PLACE_2 | TAG_PLACE_3 => {
                let (depth, character, m) = placement(b, code, at)?;
                let e = shown.entry(depth).or_default();
                if character.is_some() {
                    *e = (character, m.or(e.1));
                } else if m.is_some() {
                    e.1 = m;
                }
            }
            TAG_REMOVE_2 => {
                shown.remove(&u16_at(b, at)?);
            }
            TAG_SHOW_FRAME => {
                if frame > MAX_FRAMES {
                    return Err("too many frames in a clip of the menu file".into());
                }
                // The lowest picture of the frame.
                let first = shown.values().find_map(|(c, m)| {
                    let name = images.get(&(*c)?)?;
                    Some((
                        name,
                        m.unwrap_or(Matrix {
                            sx: 1.0,
                            sy: 1.0,
                            turned: false,
                            tx: 0.0,
                            ty: 0.0,
                        }),
                    ))
                });
                if let Some((name, m)) = first
                    && !m.turned
                    && m.sx > 0.01
                    && (m.sx - m.sy).abs() < 0.01
                {
                    out.insert(
                        frame as u16,
                        Frame {
                            image: name.clone(),
                            scale: m.sx,
                            dx: m.tx,
                            dy: m.ty,
                        },
                    );
                }
                frame += 1;
            }
            _ => {}
        }
    }
    Ok(out)
}

/// The symbol clip of the world map's menu file: symbol id → picture. The
/// clip is the one with the most frames that show a picture.
pub fn parse_gfx(b: &[u8]) -> Result<BTreeMap<u16, Frame>> {
    if !matches!(b.get(0..3), Some(b"GFX" | b"FWS")) {
        return Err("not an uncompressed menu (GFX) file".into());
    }
    // The stage rectangle's size in bits is in the first five bits.
    let nbits = (*b.get(8).ok_or("menu file too short")? >> 3) as usize;
    let top = tags(b, 8 + (5 + 4 * nbits).div_ceil(8) + 4, b.len())?;
    let mut images = HashMap::new();
    for &(code, at, _) in &top {
        if code == TAG_EXTERNAL_IMAGE {
            // Character id (32 bits, the low 16 are used), format, size,
            // then the name.
            let id = u32_at(b, at)? as u16;
            let (name, _) = short_string(b, at + 10)?;
            images.insert(id, name);
        }
    }
    let mut best = BTreeMap::new();
    for &(code, at, len) in &top {
        if code == TAG_SPRITE && len >= 4 {
            let frames = clip_frames(b, at, len, &images)?;
            if frames.len() > best.len() {
                best = frames;
            }
        }
    }
    if best.len() < 8 {
        return Err("no symbol clip found in the world map's menu file".into());
    }
    Ok(best)
}

/// A symbol as the page draws it. Its picture is `<icon>.png` in the
/// symbols folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Symbol {
    /// The symbol id.
    pub icon: u16,
    /// The size it is drawn at on the game's map, and the point of it that
    /// stands on the place (pixels from its top left corner).
    pub w: f32,
    pub h: f32,
    pub ax: f32,
    pub ay: f32,
}

/// `symbols/symbols.json` in the data folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymbolsFile {
    pub format: u32,
    /// What it was cut from (the places' build) and for which symbols.
    pub stamp: String,
    pub symbols: Vec<Symbol>,
    /// Pictures cut from a mod's menu files, and from the game's own
    /// while a mod has menu files (the mod's copy lacks them).
    #[serde(default)]
    pub from_mods: usize,
    #[serde(default)]
    pub fell_back: usize,
}

/// Bumped when the pictures or the file change.
/// Bumped when what the symbols are cut from changes (2: a picture a
/// mod's menu files lack comes from the game's).
pub const FORMAT: u32 = 2;
/// The folder in the data folder, and its list.
pub const DIR: &str = "symbols";
pub const FILE: &str = "symbols.json";
/// The pictures are stored this much larger than the game draws them (for
/// sharp screens and zooming in), at most at the atlas's own size.
const STORED_SCALE: f32 = 2.0;

/// The file name of a symbol's picture.
pub fn picture_name(icon: u16) -> String {
    format!("{icon}.png")
}

fn stamp_for(stamp: &str, wanted: &[u16]) -> String {
    let list: Vec<String> = wanted.iter().map(u16::to_string).collect();
    format!("s{FORMAT}_{stamp}_{}", crate::short_hash(&list.join(",")))
}

/// The symbols in `data_dir` if they were cut for this stamp and list.
pub fn load_ready(data_dir: &Path, stamp: &str, wanted: &[u16]) -> Option<SymbolsFile> {
    let text = std::fs::read_to_string(data_dir.join(DIR).join(FILE)).ok()?;
    let f: SymbolsFile = serde_json::from_str(&text).ok()?;
    (f.format == FORMAT && f.stamp == stamp_for(stamp, wanted)).then_some(f)
}

/// One symbol's picture and how to draw it: the frame's picture cut from
/// the atlases, stored at [`STORED_SCALE`] times its drawn size.
fn cut(icons: &MenuIcons, icon: u16, frame: &Frame) -> Result<(Symbol, Vec<u8>)> {
    let sub = icons
        .sub(&frame.image)
        .ok_or_else(|| format!("no picture {} in the layouts", frame.image))?;
    // The clip's numbers are for the full-size picture.
    let full = if sub.half { 2.0 } else { 1.0 };
    let (w, h) = (
        sub.width as f32 * full * frame.scale,
        sub.height as f32 * full * frame.scale,
    );
    if !(1.0..=1024.0).contains(&w) || !(1.0..=1024.0).contains(&h) {
        return Err(format!("{}: unexpected size {w}x{h}", frame.image));
    }
    let picture = icons.get(&frame.image)?;
    let tw = ((w * STORED_SCALE).round() as usize).clamp(1, picture.width);
    let th = ((h * STORED_SCALE).round() as usize).clamp(1, picture.height);
    let picture = if (tw, th) == (picture.width, picture.height) {
        picture
    } else {
        resize(&picture, tw, th)
    };
    let round = |v: f32| (v * 10.0).round() / 10.0;
    Ok((
        Symbol {
            icon,
            w: round(w),
            h: round(h),
            ax: round(-frame.dx),
            ay: round(-frame.dy),
        },
        encode_png(&picture)?,
    ))
}

/// Makes sure the pictures of the symbols `wanted` are in `data_dir`, cut
/// for `stamp` (a game update changes it). `gfx` gives the world map's
/// menu file and `icons` the menu's pictures; both are asked for only
/// when the symbols are cut. A symbol the files do not have is left out
/// (the page draws a shape); its reason is in the second list.
pub fn ensure(
    data_dir: &Path,
    stamp: &str,
    wanted: &[u16],
    gfx: &dyn Fn() -> Result<Vec<u8>>,
    icons: &dyn Fn() -> Result<MenuIcons>,
) -> Result<(SymbolsFile, Vec<String>, bool)> {
    if let Some(f) = load_ready(data_dir, stamp, wanted) {
        return Ok((f, Vec::new(), false));
    }
    let frames = parse_gfx(&gfx()?)?;
    let icons = icons()?;
    let dir = data_dir.join(DIR);
    let partial = data_dir.join(format!("{DIR}.partial"));
    let io = |e: std::io::Error, what: &Path| format!("{}: {e}", what.display());
    if partial.exists() {
        std::fs::remove_dir_all(&partial).map_err(|e| io(e, &partial))?;
    }
    std::fs::create_dir_all(&partial).map_err(|e| io(e, &partial))?;
    let mut symbols = Vec::new();
    let mut missing = Vec::new();
    let mut origins = Origins::default();
    for &icon in wanted {
        let made = frames
            .get(&icon)
            .ok_or_else(|| "no frame in the symbol clip".to_string())
            .and_then(|f| Ok((cut(&icons, icon, f)?, icons.origin(&f.image))));
        match made {
            Ok(((symbol, png), origin)) => {
                let path = partial.join(picture_name(icon));
                std::fs::write(&path, png).map_err(|e| io(e, &path))?;
                symbols.push(symbol);
                if let Some(origin) = origin {
                    origins.add(origin);
                }
            }
            Err(e) => missing.push(format!("{icon}: {e}")),
        }
    }
    if symbols.is_empty() {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(format!(
            "none of the map symbols could be cut ({})",
            missing.first().map_or("none wanted", String::as_str)
        ));
    }
    let file = SymbolsFile {
        format: FORMAT,
        stamp: stamp_for(stamp, wanted),
        symbols,
        from_mods: origins.from_mods,
        fell_back: origins.fell_back,
    };
    let json = serde_json::to_string(&file).map_err(|e| e.to_string())?;
    std::fs::write(partial.join(FILE), json).map_err(|e| io(e, &partial))?;
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| io(e, &dir))?;
    }
    std::fs::rename(&partial, &dir).map_err(|e| io(e, &dir))?;
    Ok((file, missing, true))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn tag(code: u16, body: &[u8]) -> Vec<u8> {
        let mut out = ((code << 6) | 63).to_le_bytes().to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
        out
    }

    /// Writes bits, most significant first.
    #[derive(Default)]
    struct Out(Vec<u8>, usize);
    impl Out {
        fn put(&mut self, v: i32, n: u32) {
            for i in (0..n).rev() {
                if self.1.is_multiple_of(8) {
                    self.0.push(0);
                }
                let bit = ((v >> i) & 1) as u8;
                *self.0.last_mut().unwrap() |= bit << (7 - (self.1 % 8));
                self.1 += 1;
            }
        }
    }

    fn matrix_bytes(scale: f32, tx: f32, ty: f32) -> Vec<u8> {
        let mut o = Out::default();
        o.put(1, 1);
        o.put(20, 5);
        o.put((scale * 65536.0) as i32, 20);
        o.put((scale * 65536.0) as i32, 20);
        o.put(0, 1);
        o.put(16, 5);
        o.put((tx * 20.0) as i32, 16);
        o.put((ty * 20.0) as i32, 16);
        o.0
    }

    fn image(id: u16, name: &str) -> Vec<u8> {
        let mut b = (id as u32).to_le_bytes().to_vec();
        b.extend_from_slice(&[13, 0, 64, 0, 64, 0]);
        for s in [name.to_string(), format!("{name}.tga")] {
            b.push(s.len() as u8);
            b.extend_from_slice(s.as_bytes());
        }
        tag(TAG_EXTERNAL_IMAGE, &b)
    }

    fn place(image: u16, depth: u16, scale: f32, tx: f32, ty: f32) -> Vec<u8> {
        // Flags: character and matrix; "has image".
        let mut b = vec![0x06, 0x10];
        b.extend_from_slice(&depth.to_le_bytes());
        b.extend_from_slice(&image.to_le_bytes());
        b.extend_from_slice(&matrix_bytes(scale, tx, ty));
        tag(TAG_PLACE_3, &b)
    }

    /// A menu file whose symbol clip shows `frames` (frame, image id,
    /// scale, dx, dy), with empty frames between, and a mark on top of
    /// frame 2.
    pub fn gfx(images: &[(u16, &str)], frames: &[(u16, u16, f32, f32, f32)]) -> Vec<u8> {
        let mut clip = vec![200, 0, 0, 0];
        let last = frames.iter().map(|f| f.0).max().unwrap_or(0);
        for n in 1..=last {
            clip.extend(tag(TAG_REMOVE_2, &1u16.to_le_bytes()));
            clip.extend(tag(TAG_REMOVE_2, &2u16.to_le_bytes()));
            if let Some(f) = frames.iter().find(|f| f.0 == n) {
                clip.extend(place(f.1, 1, f.2, f.3, f.4));
            }
            if n == 2 {
                clip.extend(place(images[0].0, 2, 1.0, 0.0, 0.0));
            }
            clip.extend(tag(TAG_SHOW_FRAME, &[]));
        }
        clip.extend(tag(TAG_END, &[]));
        // A decoy clip with one picture.
        let mut decoy = vec![201, 0, 0, 0];
        decoy.extend(place(images[0].0, 1, 1.0, 0.0, 0.0));
        decoy.extend(tag(TAG_SHOW_FRAME, &[]));
        decoy.extend(tag(TAG_END, &[]));
        // Header: signature, version, length, a stage rectangle of 5 bits
        // a side (4 bytes), frame rate and count.
        let mut out = b"GFX\x0b\0\0\0\0".to_vec();
        out.extend_from_slice(&[5 << 3, 0, 0, 0]);
        out.extend_from_slice(&[0, 30, 1, 0]);
        for (id, name) in images {
            out.extend(image(*id, name));
        }
        out.extend(tag(TAG_SPRITE, &decoy));
        out.extend(tag(TAG_SPRITE, &clip));
        out.extend(tag(TAG_END, &[]));
        out
    }

    pub const IMAGES: [(u16, &str); 4] = [
        (169, "MENU_MAP_01_Bonfire"),
        (168, "MENU_MAP_Church"),
        (167, "MENU_MAP_04"),
        (103, "MENU_MAP_208"),
    ];

    pub fn sample_gfx() -> Vec<u8> {
        let mut frames = vec![
            (1, 169, 0.5, -39.0, -39.0),
            (2, 169, 0.5, -39.0, -39.0),
            (3, 168, 0.54, -39.55, -60.7),
            (4, 167, 0.52, -50.05, -46.7),
            (208, 103, 0.5, -35.0, -95.0),
        ];
        // Enough frames to be the symbol clip.
        frames.extend((5..12).map(|n| (n, 167, 0.5, -10.0, -10.0)));
        gfx(&IMAGES, &frames)
    }

    /// A BC1 texture of one colour in a DDS file.
    fn dds(width: u32, height: u32, rgb565: u16) -> Vec<u8> {
        let mut d = vec![0u8; 128];
        d[0..4].copy_from_slice(b"DDS ");
        d[12..16].copy_from_slice(&height.to_le_bytes());
        d[16..20].copy_from_slice(&width.to_le_bytes());
        d[84..88].copy_from_slice(b"DXT1");
        for _ in 0..width.div_ceil(4) * height.div_ceil(4) {
            d.extend_from_slice(&rgb565.to_le_bytes());
            d.extend_from_slice(&rgb565.to_le_bytes());
            d.extend_from_slice(&[0; 4]);
        }
        d
    }

    /// A texture pack with one texture.
    fn tpf(name: &str, dds: &[u8]) -> Vec<u8> {
        let mut t = vec![0u8; 0x10 + 20];
        t[0..4].copy_from_slice(b"TPF\0");
        t[8..12].copy_from_slice(&1u32.to_le_bytes());
        t[0x0E] = 1;
        let name_at = t.len() as u32;
        for u in name.encode_utf16().chain([0]) {
            t.extend_from_slice(&u.to_le_bytes());
        }
        let at = t.len() as u32;
        t[0x10..0x14].copy_from_slice(&at.to_le_bytes());
        t[0x14..0x18].copy_from_slice(&(dds.len() as u32).to_le_bytes());
        t[0x1C..0x20].copy_from_slice(&name_at.to_le_bytes());
        t.extend_from_slice(dds);
        t
    }

    /// The menu pictures of the sample: the grace and the catacombs at
    /// full size, the church at half size; 208's picture is missing.
    pub fn sample_icons() -> MenuIcons {
        let layout = r#"<TextureAtlas imagePath="SB_MapCursor.png">
	<SubTexture name="MENU_MAP_04.png" x="0" y="0" width="194" height="178" half="0"/>
	<SubTexture name="MENU_MAP_Church.png" x="200" y="0" width="70" height="94" half="1"/>
	<SubTexture name="MENU_MAP_01_Bonfire.png" x="0" y="200" width="156" height="156" half="0"/>
</TextureAtlas>"#;
        let bnd = crate::tests::bnd4(&[("N:\\menu\\SB_MapCursor.layout", layout.as_bytes())]);
        MenuIcons::from_parts(&bnd, tpf("SB_MapCursor", &dds(512, 512, 0xF800))).unwrap()
    }

    /// The sample's pictures with a mod's older layout that lacks the
    /// grace's picture and has the church's elsewhere.
    fn sample_icons_with_mod() -> MenuIcons {
        let game = r#"<TextureAtlas imagePath="SB_MapCursor.png">
	<SubTexture name="MENU_MAP_04.png" x="0" y="0" width="194" height="178" half="0"/>
	<SubTexture name="MENU_MAP_Church.png" x="200" y="0" width="70" height="94" half="1"/>
	<SubTexture name="MENU_MAP_01_Bonfire.png" x="0" y="200" width="156" height="156" half="0"/>
</TextureAtlas>"#;
        let older = r#"<TextureAtlas imagePath="SB_MapCursor.png">
	<SubTexture name="MENU_MAP_04.png" x="0" y="0" width="194" height="178" half="0"/>
	<SubTexture name="MENU_MAP_Church.png" x="300" y="300" width="70" height="94" half="1"/>
</TextureAtlas>"#;
        let bnd =
            |xml: &str| crate::tests::bnd4(&[("N:\\menu\\SB_MapCursor.layout", xml.as_bytes())]);
        MenuIcons::with_mod(
            &bnd(game),
            &mut || Ok(tpf("SB_MapCursor", &dds(512, 512, 0xF800))),
            Some(Ok(bnd(older))),
            None,
        )
        .unwrap()
    }

    #[test]
    fn symbols_a_mod_lacks_come_from_the_game() {
        let dir = std::env::temp_dir().join(format!("codex-symbols-mod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let gfx = || Ok(sample_gfx());
        let (f, missing, _) = ensure(
            &dir,
            "b1",
            &[1, 3, 4],
            &gfx,
            &|| Ok(sample_icons_with_mod()),
        )
        .unwrap();
        assert!(missing.is_empty(), "{missing:?}");
        assert_eq!(f.symbols.len(), 3);
        // The grace's picture is not in the mod's layout, and the mod has
        // no textures of its own: every symbol takes the game's rectangle.
        assert_eq!((f.from_mods, f.fell_back), (0, 3));
        let (plain, _, _) = ensure(&dir, "b2", &[1, 3, 4], &gfx, &|| Ok(sample_icons())).unwrap();
        assert_eq!((plain.from_mods, plain.fell_back), (0, 0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn png_size(path: &Path) -> (u32, u32) {
        let b = std::fs::read(path).unwrap();
        assert_eq!(&b[1..4], b"PNG");
        let n = |at: usize| u32::from_be_bytes(b[at..at + 4].try_into().unwrap());
        (n(16), n(20))
    }

    #[test]
    fn symbols_are_cut_cached_and_cut_again_for_a_new_stamp() {
        let dir = std::env::temp_dir().join(format!("codex-symbols-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let opened = std::cell::Cell::new(0);
        let gfx = || Ok(sample_gfx());
        let icons = || {
            opened.set(opened.get() + 1);
            Ok(sample_icons())
        };
        let (f, missing, built) = ensure(&dir, "b1", &[1, 3, 4, 99, 208], &gfx, &icons).unwrap();
        assert!(built);
        assert_eq!(
            f.symbols.iter().map(|s| s.icon).collect::<Vec<_>>(),
            [1, 3, 4]
        );
        // 99 is no frame, 208's picture is in no layout.
        assert_eq!(missing.len(), 2);
        assert!(missing[0].starts_with("99:") && missing[1].starts_with("208:"));
        let grace = &f.symbols[0];
        assert_eq!(
            (grace.w, grace.h, grace.ax, grace.ay),
            (78.0, 78.0, 39.0, 39.0)
        );
        // Stored twice as large as drawn: here the atlas's own size.
        let sym = dir.join(DIR);
        assert_eq!(png_size(&sym.join("1.png")), (156, 156));
        // The church is stored at half size: drawn from the full size's
        // numbers, kept as large as the atlas has it.
        let church = &f.symbols[1];
        assert!((church.w - 75.6).abs() < 0.11 && (church.h - 101.5).abs() < 0.11);
        assert_eq!(png_size(&sym.join("3.png")), (70, 94));
        assert!((f.symbols[2].w - 100.9).abs() < 0.11 && (f.symbols[2].ax - 50.1).abs() < 0.11);
        assert_eq!(png_size(&sym.join("4.png")), (194, 178));
        assert!(!sym.join("208.png").exists());
        // Cached: the game's files are not opened again.
        let (again, _, built) = ensure(&dir, "b1", &[1, 3, 4, 99, 208], &gfx, &icons).unwrap();
        assert!(!built && again == f && opened.get() == 1);
        // A new stamp (a game update) or another list: cut again.
        assert!(
            ensure(&dir, "b2", &[1, 3, 4, 99, 208], &gfx, &icons)
                .unwrap()
                .2
        );
        let (fewer, _, built) = ensure(&dir, "b2", &[1], &gfx, &icons).unwrap();
        assert!(built && fewer.symbols.len() == 1 && !sym.join("4.png").exists());
        // Files that are not understood: an error, the old pictures stay.
        assert!(ensure(&dir, "b3", &[1], &|| Ok(b"junk".to_vec()), &icons).is_err());
        assert!(ensure(&dir, "b3", &[1], &gfx, &|| Err("no atlases".into())).is_err());
        assert!(ensure(&dir, "b3", &[208], &gfx, &icons).is_err());
        assert!(sym.join("1.png").exists() && load_ready(&dir, "b2", &[1]).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn damaged_menu_files_are_errors() {
        assert!(parse_gfx(b"").is_err());
        assert!(parse_gfx(b"CFX\x0b\0\0\0\0\0\0\0\0").is_err());
        let good = sample_gfx();
        for cut in [9, 20, 60, good.len() / 2, good.len() - 3] {
            // Cut short: an error or fewer symbols, never a panic.
            let _ = parse_gfx(&good[..cut]);
        }
        let mut junk = good.clone();
        for i in (40..junk.len()).step_by(7) {
            junk[i] ^= 0xA5;
        }
        let _ = parse_gfx(&junk);
        // A file without a symbol clip.
        assert!(parse_gfx(&gfx(&IMAGES, &[(1, 169, 0.5, 0.0, 0.0)])).is_err());
    }
}
