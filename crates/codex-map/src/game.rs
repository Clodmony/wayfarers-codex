//! The world map tiles in the player's own game install.
//!
//! `Data0` holds the tiles of every map, the DLC's included (the DLC's own
//! archive has none): `/menu/71_maptile.tpfbhd` (the tile index),
//! `/menu/71_maptile.tpfbdt` (the tiles) and `/menu/71_maptile.mtmskbnd.dcx`
//! (reveal masks). Each tile and the mask binder are DCX/Kraken compressed;
//! decompression goes through the game's own Oodle library ([`Decompress`]).

use std::collections::HashMap;
use std::path::Path;

use crate::archive::{Archive, Entry, find_pem_keys};
use crate::binder::{self, BinderFile};
use crate::masks::{Masks, TileName};
use crate::texture::{Rgba, decode_dds, parse_dcx, parse_tpf};
use crate::{Decompress, Result};

const TILE_INDEX: &str = "/menu/71_maptile.tpfbhd";
const TILE_DATA: &str = "/menu/71_maptile.tpfbdt";
const MASKS: &str = "/menu/71_maptile.mtmskbnd.dcx";

/// Unwraps a DCX: Kraken (most files, through the game's Oodle library),
/// Zstandard (most event scripts) or Deflate (files of mods saved by
/// older tools).
pub fn decompress_dcx(oodle: &dyn Decompress, bytes: &[u8]) -> Result<Vec<u8>> {
    let dcx = parse_dcx(bytes)?;
    match &dcx.kind {
        b"KRAK" => oodle.kraken(dcx.payload, dcx.raw_size),
        b"ZSTD" => zstd(dcx.payload, dcx.raw_size),
        b"DFLT" => deflate(dcx.payload, dcx.raw_size),
        k => Err(format!("unexpected DCX compression {k:?}")),
    }
}

/// Largest file unpacked from Zstandard.
const MAX_ZSTD: usize = 256 << 20;

/// Unpacks a Zstandard frame that must give exactly `raw_size` bytes.
pub fn zstd(comp: &[u8], raw_size: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    if raw_size > MAX_ZSTD {
        return Err(format!("Zstandard file too large: {raw_size} bytes"));
    }
    let dec = ruzstd::StreamingDecoder::new(comp).map_err(|e| format!("Zstandard: {e}"))?;
    let mut out = Vec::with_capacity(raw_size);
    dec.take(raw_size as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("Zstandard: {e}"))?;
    if out.len() != raw_size {
        return Err(format!(
            "Zstandard gave {} bytes, expected {raw_size}",
            out.len()
        ));
    }
    Ok(out)
}

/// Unpacks a zlib stream that must give exactly `raw_size` bytes.
pub fn deflate(comp: &[u8], raw_size: usize) -> Result<Vec<u8>> {
    if raw_size > MAX_ZSTD {
        return Err(format!("Deflate file too large: {raw_size} bytes"));
    }
    let out = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(comp, raw_size)
        .map_err(|e| format!("Deflate: {e}"))?;
    if out.len() != raw_size {
        return Err(format!(
            "Deflate gave {} bytes, expected {raw_size}",
            out.len()
        ));
    }
    Ok(out)
}

/// The game's map tile archive, opened once for every map.
pub struct GameTiles<'a> {
    archive: Archive,
    data: Entry,
    /// Every file in the tile index.
    index: Vec<BinderFile>,
    /// The reveal mask binder, decompressed.
    masks_bnd: Vec<u8>,
    oodle: &'a dyn Decompress,
}

/// One map layer's level 0 tiles: the fully revealed variant per cell.
pub struct LayerTiles {
    /// Game cell (x east, y north) to its tile file.
    cells: HashMap<(u32, u32), BinderFile>,
    /// Cells per row and column.
    pub grid: u32,
}

impl LayerTiles {
    pub fn tile_count(&self) -> usize {
        self.cells.len()
    }
}

impl<'a> GameTiles<'a> {
    pub fn open(game_dir: &Path, oodle: &'a dyn Decompress) -> Result<Self> {
        let exe = std::fs::read(game_dir.join("eldenring.exe"))
            .map_err(|e| format!("read eldenring.exe: {e}"))?;
        let keys = find_pem_keys(&exe);
        drop(exe);
        let mut archive = Archive::open(game_dir, "Data0", &keys)?;
        let index = binder::parse(&archive.read(TILE_INDEX)?)?;
        let masks_bnd = decompress_dcx(oodle, &archive.read(MASKS)?)?;
        let data = archive
            .find(TILE_DATA)
            .ok_or(format!("{TILE_DATA} not in archive"))?
            .clone();
        Ok(Self {
            archive,
            data,
            index,
            masks_bnd,
            oodle,
        })
    }

    /// The level 0 tiles of `layer` (`M00` overworld, `M01` underground,
    /// `M10` Shadow of the Erdtree), each the fully revealed variant its
    /// mask names.
    pub fn layer(&self, layer: &str) -> Result<LayerTiles> {
        let mask_name = format!("MENU_MapTile_{layer}.mtmsk");
        let mask_file = binder::parse(&self.masks_bnd)?
            .into_iter()
            .find(|f| f.name.ends_with(&mask_name))
            .ok_or_else(|| format!("{mask_name} not in the mask binder"))?;
        let masks = Masks::parse(&String::from_utf8_lossy(
            self.masks_bnd
                .get(mask_file.offset as usize..(mask_file.offset + mask_file.size) as usize)
                .ok_or("mask file out of range")?,
        ));
        if masks.is_empty() {
            return Err(format!("{mask_name} has no entries"));
        }
        let mut cells = HashMap::new();
        for f in &self.index {
            let Some(t) = TileName::parse(&f.name) else {
                continue;
            };
            if t.layer == layer && t.lod == 0 && t.code == masks.revealed(0, t.x, t.y) {
                cells.insert((t.x, t.y), f.clone());
            }
        }
        let grid = cells.keys().map(|&(x, y)| x.max(y) + 1).max().unwrap_or(0);
        if cells.len() < 100 {
            return Err(format!(
                "only {} map tiles of layer {layer} found in the game files",
                cells.len()
            ));
        }
        Ok(LayerTiles { cells, grid })
    }

    /// The tile at game cell (`x` east, `y` north) of a layer, or `None` if
    /// absent.
    pub fn tile(&mut self, layer: &LayerTiles, x: u32, y: u32) -> Result<Option<Rgba>> {
        let Some(f) = layer.cells.get(&(x, y)) else {
            return Ok(None);
        };
        let what = |e: String| format!("{}: {e}", f.name);
        let bytes = self
            .archive
            .read_at(&self.data, f.offset, f.size as usize)
            .map_err(what)?;
        let tpf = decompress_dcx(self.oodle, &bytes).map_err(what)?;
        let textures = parse_tpf(&tpf).map_err(what)?;
        let tex = textures.first().ok_or_else(|| what("empty TPF".into()))?;
        decode_dds(tex.dds).map(Some).map_err(what)
    }
}

#[cfg(test)]
mod zstd_tests {
    use super::*;

    /// "Wayfarer's Codex event script " eight times, packed with the zstd tool.
    const SAMPLE: [u8; 47] = [
        0x28, 0xb5, 0x2f, 0xfd, 0x20, 0xf0, 0x35, 0x01, 0x00, 0xf8, 0x57, 0x61, 0x79, 0x66, 0x61,
        0x72, 0x65, 0x72, 0x27, 0x73, 0x20, 0x43, 0x6f, 0x64, 0x65, 0x78, 0x20, 0x65, 0x76, 0x65,
        0x6e, 0x74, 0x20, 0x73, 0x63, 0x72, 0x69, 0x70, 0x74, 0x20, 0x57, 0x01, 0x00, 0x3b, 0x03,
        0xa5, 0x9c,
    ];

    #[test]
    fn unpacks_zstandard_and_checks_the_size() {
        let out = zstd(&SAMPLE, 240).unwrap();
        assert_eq!(out, "Wayfarer's Codex event script ".repeat(8).as_bytes());
        assert!(zstd(&SAMPLE, 239).is_err());
        assert!(zstd(&SAMPLE, 300).is_err());
        assert!(zstd(&SAMPLE, MAX_ZSTD + 1).is_err());
        assert!(zstd(b"not zstd at all", 10).is_err());
        // Damaged: an error or the wrong size, never a panic.
        for cut in 0..SAMPLE.len() {
            assert!(zstd(&SAMPLE[..cut], 240).is_err());
        }
        for i in 4..SAMPLE.len() {
            let mut b = SAMPLE;
            b[i] ^= 0x5A;
            let _ = zstd(&b, 240);
        }
    }

    struct NoOodle;
    impl Decompress for NoOodle {
        fn kraken(&self, _: &[u8], _: usize) -> Result<Vec<u8>> {
            Err("no oodle".into())
        }
    }

    #[test]
    fn dcx_with_zstandard() {
        let mut dcx = vec![0u8; 0x4C];
        dcx[0..4].copy_from_slice(b"DCX\0");
        dcx[0x14..0x18].copy_from_slice(&0x4Cu32.to_be_bytes());
        dcx[0x18..0x1C].copy_from_slice(b"DCS\0");
        dcx[0x1C..0x20].copy_from_slice(&240u32.to_be_bytes());
        dcx[0x20..0x24].copy_from_slice(&(SAMPLE.len() as u32).to_be_bytes());
        dcx[0x24..0x28].copy_from_slice(b"DCP\0");
        dcx[0x28..0x2C].copy_from_slice(b"ZSTD");
        dcx.extend_from_slice(&SAMPLE);
        assert_eq!(decompress_dcx(&NoOodle, &dcx).unwrap().len(), 240);
        dcx[0x28..0x2C].copy_from_slice(b"KRAK");
        assert_eq!(decompress_dcx(&NoOodle, &dcx).unwrap_err(), "no oodle");
        // Deflate, as older modding tools write it: "Codex " 40 times.
        let raw = "Codex ".repeat(40);
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(raw.as_bytes(), 6);
        dcx.truncate(0x4C);
        dcx[0x1C..0x20].copy_from_slice(&(raw.len() as u32).to_be_bytes());
        dcx[0x20..0x24].copy_from_slice(&(packed.len() as u32).to_be_bytes());
        dcx[0x28..0x2C].copy_from_slice(b"DFLT");
        dcx.extend_from_slice(&packed);
        assert_eq!(decompress_dcx(&NoOodle, &dcx).unwrap(), raw.as_bytes());
        dcx[0x1C..0x20].copy_from_slice(&(raw.len() as u32 + 1).to_be_bytes());
        assert!(decompress_dcx(&NoOodle, &dcx).is_err());
        dcx[0x28..0x2C].copy_from_slice(b"EDGE");
        assert!(decompress_dcx(&NoOodle, &dcx).is_err());
    }
}
