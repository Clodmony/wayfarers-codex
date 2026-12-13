//! DCX containers, TPF texture packs and DDS decoding to RGBA.

use crate::Result;

fn u32_be(b: &[u8], at: usize) -> Result<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_be_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("data truncated at {at:#x}"))
}
fn u32_le(b: &[u8], at: usize) -> Result<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("data truncated at {at:#x}"))
}

/// A DCX container: compression tag, uncompressed size and payload.
pub struct Dcx<'a> {
    pub kind: [u8; 4],
    pub raw_size: usize,
    pub payload: &'a [u8],
}

pub fn parse_dcx(b: &[u8]) -> Result<Dcx<'_>> {
    if b.len() < 0x2C
        || &b[0..4] != b"DCX\0"
        || &b[0x18..0x1C] != b"DCS\0"
        || &b[0x24..0x28] != b"DCP\0"
    {
        return Err("not a DCX container".into());
    }
    let raw_size = u32_be(b, 0x1C)? as usize;
    let comp_size = u32_be(b, 0x20)? as usize;
    let data_start = u32_be(b, 0x14)? as usize;
    Ok(Dcx {
        kind: b[0x28..0x2C].try_into().unwrap(),
        raw_size,
        payload: b
            .get(data_start..(data_start + comp_size).min(b.len()))
            .ok_or("DCX payload out of range")?,
    })
}

/// One texture from a TPF: its name and the DDS file bytes.
pub struct TpfTexture<'a> {
    pub name: String,
    pub dds: &'a [u8],
}

pub fn parse_tpf(b: &[u8]) -> Result<Vec<TpfTexture<'_>>> {
    if b.get(0..4) != Some(b"TPF\0") {
        return Err("not a TPF".into());
    }
    let count = u32_le(b, 0x08)? as usize;
    let utf16 = b.get(0x0E) == Some(&1);
    (0..count)
        .map(|i| {
            let e = 0x10 + i * 20;
            let off = u32_le(b, e)? as usize;
            let size = u32_le(b, e + 4)? as usize;
            let name_off = u32_le(b, e + 12)? as usize;
            let name = if utf16 {
                crate::binder::utf16_at(b, name_off)
            } else {
                b.get(name_off..)
                    .unwrap_or_default()
                    .iter()
                    .take_while(|&&c| c != 0)
                    .map(|&c| c as char)
                    .collect()
            };
            Ok(TpfTexture {
                name,
                dds: b.get(off..off + size).ok_or("TPF texture out of range")?,
            })
        })
        .collect()
}

/// Decoded image, RGBA8.
pub struct Rgba {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq)]
enum Bc {
    One,
    Three,
    Seven,
}

/// What a DDS file's header says: size, block format, where the top mip
/// level starts.
struct DdsHeader {
    width: usize,
    height: usize,
    format: Bc,
    data_start: usize,
}

impl DdsHeader {
    fn block_bytes(&self) -> usize {
        if self.format == Bc::One { 8 } else { 16 }
    }
}

fn dds_header(dds: &[u8]) -> Result<DdsHeader> {
    if dds.len() < 128 || &dds[0..4] != b"DDS " {
        return Err("not a DDS file".into());
    }
    let height = u32_le(dds, 12)? as usize;
    let width = u32_le(dds, 16)? as usize;
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(format!("unexpected texture size {width}x{height}"));
    }
    let (format, data_start) = match &dds[84..88] {
        b"DXT1" => (Bc::One, 128),
        b"DXT5" => (Bc::Three, 128),
        b"DX10" => match u32_le(dds, 128)? {
            71 | 72 => (Bc::One, 148),
            77 | 78 => (Bc::Three, 148),
            98 | 99 => (Bc::Seven, 148),
            other => return Err(format!("unsupported DXGI format {other}")),
        },
        other => return Err(format!("unsupported DDS fourcc {other:?}")),
    };
    let h = DdsHeader {
        width,
        height,
        format,
        data_start,
    };
    let needed = data_start + width.div_ceil(4) * height.div_ceil(4) * h.block_bytes();
    if dds.len() < needed {
        return Err(format!("DDS data truncated ({} < {needed})", dds.len()));
    }
    Ok(h)
}

/// The size (width, height) of a DDS file's top mip level.
pub fn dds_size(dds: &[u8]) -> Result<(usize, usize)> {
    let h = dds_header(dds)?;
    Ok((h.width, h.height))
}

/// Decodes the top mip level of a DDS file (BC1, BC3 or BC7).
pub fn decode_dds(dds: &[u8]) -> Result<Rgba> {
    let h = dds_header(dds)?;
    if h.width > 4096 || h.height > 4096 {
        return Err(format!("unexpected texture size {}x{}", h.width, h.height));
    }
    decode_region(dds, &h, 0, 0, h.width, h.height)
}

/// Decodes the rectangle `(x, y, width, height)` of a DDS file's top mip
/// level: only the blocks it touches, so one icon out of a large atlas
/// costs what the icon is worth.
pub fn decode_dds_region(
    dds: &[u8],
    x: usize,
    y: usize,
    width: usize,
    height: usize,
) -> Result<Rgba> {
    let h = dds_header(dds)?;
    let inside = |at: usize, len: usize, max: usize| at.checked_add(len).is_some_and(|e| e <= max);
    if width == 0 || height == 0 || !inside(x, width, h.width) || !inside(y, height, h.height) {
        return Err(format!(
            "rectangle {x},{y} {width}x{height} outside the {}x{} texture",
            h.width, h.height
        ));
    }
    decode_region(dds, &h, x, y, width, height)
}

fn decode_region(
    dds: &[u8],
    h: &DdsHeader,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
) -> Result<Rgba> {
    let block_bytes = h.block_bytes();
    let blocks_per_row = h.width.div_ceil(4);
    // The blocks the rectangle touches, decoded into a buffer of whole
    // blocks, then cropped.
    let (bx0, by0) = (x / 4, y / 4);
    let (bw, bh) = (
        (x + width).div_ceil(4) - bx0,
        (y + height).div_ceil(4) - by0,
    );
    let pitch = bw * 4 * 4;
    let mut padded = vec![0u8; pitch * bh * 4];
    for by in 0..bh {
        for bx in 0..bw {
            let at = h.data_start + ((by0 + by) * blocks_per_row + bx0 + bx) * block_bytes;
            let src = dds
                .get(at..at + block_bytes)
                .ok_or("DDS block out of range")?;
            let dst = &mut padded[(by * 4) * pitch + bx * 16..];
            match h.format {
                Bc::One => bcdec_rs::bc1(src, dst, pitch),
                Bc::Three => bcdec_rs::bc3(src, dst, pitch),
                Bc::Seven => bcdec_rs::bc7(src, dst, pitch),
            }
        }
    }
    let (ox, oy) = (x - bx0 * 4, y - by0 * 4);
    let mut pixels = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        let start = (oy + row) * pitch + ox * 4;
        pixels.extend_from_slice(&padded[start..start + width * 4]);
    }
    Ok(Rgba {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A DDS with `DXT1` blocks of one solid colour (RGB565 `c`).
    pub fn solid_bc1(width: u32, height: u32, c: u16) -> Vec<u8> {
        let mut d = vec![0u8; 128];
        d[0..4].copy_from_slice(b"DDS ");
        d[12..16].copy_from_slice(&height.to_le_bytes());
        d[16..20].copy_from_slice(&width.to_le_bytes());
        d[84..88].copy_from_slice(b"DXT1");
        let blocks = width.div_ceil(4) * height.div_ceil(4);
        for _ in 0..blocks {
            d.extend_from_slice(&c.to_le_bytes());
            d.extend_from_slice(&c.to_le_bytes());
            d.extend_from_slice(&[0; 4]);
        }
        d
    }

    /// A TPF holding one texture.
    pub fn tpf(name: &str, dds: &[u8]) -> Vec<u8> {
        tpf_many(&[(name, dds)])
    }

    /// A TPF holding these textures.
    pub fn tpf_many(textures: &[(&str, &[u8])]) -> Vec<u8> {
        let mut t = vec![0u8; 0x10 + 20 * textures.len()];
        t[0..4].copy_from_slice(b"TPF\0");
        t[0x08..0x0C].copy_from_slice(&(textures.len() as u32).to_le_bytes());
        t[0x0E] = 1;
        for (i, (name, dds)) in textures.iter().enumerate() {
            let e = 0x10 + i * 20;
            let name_off = t.len();
            for u in name.encode_utf16().chain([0]) {
                t.extend_from_slice(&u.to_le_bytes());
            }
            let off = t.len();
            t.extend_from_slice(dds);
            t[e..e + 4].copy_from_slice(&(off as u32).to_le_bytes());
            t[e + 4..e + 8].copy_from_slice(&(dds.len() as u32).to_le_bytes());
            t[e + 12..e + 16].copy_from_slice(&(name_off as u32).to_le_bytes());
        }
        t
    }

    /// A DCX around `payload`, tagged `kind`, claiming `raw_size`.
    pub fn dcx(kind: &[u8; 4], raw_size: usize, payload: &[u8]) -> Vec<u8> {
        let mut d = vec![0u8; 0x4C];
        d[0..4].copy_from_slice(b"DCX\0");
        d[0x14..0x18].copy_from_slice(&0x4Cu32.to_be_bytes());
        d[0x18..0x1C].copy_from_slice(b"DCS\0");
        d[0x1C..0x20].copy_from_slice(&(raw_size as u32).to_be_bytes());
        d[0x20..0x24].copy_from_slice(&(payload.len() as u32).to_be_bytes());
        d[0x24..0x28].copy_from_slice(b"DCP\0");
        d[0x28..0x2C].copy_from_slice(kind);
        d.extend_from_slice(payload);
        d
    }

    /// A `DXT1` DDS whose 4x4 blocks are each one colour: `color(bx, by)`
    /// in RGB565.
    pub fn blocks_bc1(width: u32, height: u32, color: impl Fn(u32, u32) -> u16) -> Vec<u8> {
        let mut d = solid_bc1(width, height, 0);
        d.truncate(128);
        for by in 0..height.div_ceil(4) {
            for bx in 0..width.div_ceil(4) {
                let c = color(bx, by);
                d.extend_from_slice(&c.to_le_bytes());
                d.extend_from_slice(&c.to_le_bytes());
                d.extend_from_slice(&[0; 4]);
            }
        }
        d
    }

    #[test]
    fn decodes_a_region_like_the_whole() {
        // Red where the block column is even, blue where it is odd; green
        // rows every other block row.
        let dds = blocks_bc1(32, 24, |bx, by| match (bx % 2, by % 2) {
            (_, 1) => 0x07E0,
            (0, _) => 0xF800,
            _ => 0x001F,
        });
        assert_eq!(dds_size(&dds).unwrap(), (32, 24));
        let whole = decode_dds(&dds).unwrap();
        for (x, y, w, h) in [
            (0, 0, 32, 24),
            (5, 3, 9, 7),
            (4, 4, 4, 4),
            (31, 23, 1, 1),
            (6, 0, 20, 24),
        ] {
            let part = decode_dds_region(&dds, x, y, w, h).unwrap();
            assert_eq!((part.width, part.height), (w, h));
            for row in 0..h {
                let a = ((y + row) * 32 + x) * 4;
                assert_eq!(
                    &part.pixels[row * w * 4..(row + 1) * w * 4],
                    &whole.pixels[a..a + w * 4],
                    "{x},{y} {w}x{h} row {row}"
                );
            }
        }
        assert_eq!(
            &decode_dds_region(&dds, 4, 0, 1, 1).unwrap().pixels,
            &[0, 0, 255, 255]
        );
        // Outside the texture, empty, overflowing.
        assert!(decode_dds_region(&dds, 30, 0, 3, 1).is_err());
        assert!(decode_dds_region(&dds, 0, 24, 1, 1).is_err());
        assert!(decode_dds_region(&dds, 0, 0, 0, 1).is_err());
        assert!(decode_dds_region(&dds, usize::MAX, 0, 2, 1).is_err());
    }

    #[test]
    fn decodes_solid_bc1() {
        // Pure red in RGB565, size not a multiple of 4.
        let img = decode_dds(&solid_bc1(6, 5, 0xF800)).unwrap();
        assert_eq!((img.width, img.height), (6, 5));
        assert_eq!(img.pixels.len(), 6 * 5 * 4);
        assert!(img.pixels.chunks(4).all(|p| p == [255, 0, 0, 255]));
    }

    #[test]
    fn tpf_and_dcx_round_trip() {
        let dds = solid_bc1(4, 4, 0x07E0);
        let t = tpf("tile", &dds);
        let textures = parse_tpf(&t).unwrap();
        assert_eq!(textures[0].name, "tile");
        assert_eq!(textures[0].dds, &dds[..]);
        let d = dcx(b"KRAK", 1234, b"payload");
        let parsed = parse_dcx(&d).unwrap();
        assert_eq!(&parsed.kind, b"KRAK");
        assert_eq!(parsed.raw_size, 1234);
        assert_eq!(parsed.payload, b"payload");
    }

    #[test]
    fn rejects_truncated_input() {
        assert!(decode_dds(b"DDS short").is_err());
        let mut dds = solid_bc1(8, 8, 0);
        dds.truncate(140);
        assert!(decode_dds(&dds).is_err());
        assert!(parse_tpf(b"TPF").is_err());
        assert!(parse_dcx(b"DCX\0").is_err());
    }
}
