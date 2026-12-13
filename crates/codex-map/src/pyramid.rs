//! The zoom pyramid served to the page.
//!
//! Level 0 is the game's own L0 tile grid: 256 px tiles, one pixel per
//! metre, row 0 at the north edge. Every level below halves the scale by
//! averaging 2x2 pixels, down to a single tile (Leaflet zoom -1, -2, ...).
//! Built depth-first from the top tile, so only a few tiles are held at once
//! and each game tile is decoded once.

use crate::Result;

/// Edge length of a tile in pixels.
pub const TILE: usize = 256;
/// Behind transparent map pixels and outside the map: the page background.
pub const BACKGROUND: [u8; 3] = [0x15, 0x13, 0x0f];

/// An RGB tile, `TILE * TILE * 3` bytes.
pub type Rgb = Vec<u8>;

/// Gives a level 0 tile by (column, row), or `None` where there is none.
pub type Source<'a> = dyn FnMut(u32, u32) -> Result<Option<Rgb>> + 'a;
/// Receives a finished tile: (zoom, column, row, pixels).
pub type Sink<'a> = dyn FnMut(i32, u32, u32, &[u8]) -> Result<()> + 'a;

/// Number of zoom-out levels below level 0 until one tile holds the map.
pub fn levels(grid: u32) -> u32 {
    let mut k = 0;
    while grid.div_ceil(1 << k) > 1 {
        k += 1;
    }
    k
}

/// Tiles per row and column at zoom `-k`.
pub fn count(grid: u32, k: u32) -> u32 {
    grid.div_ceil(1 << k)
}

pub fn background() -> Rgb {
    BACKGROUND.repeat(TILE * TILE)
}

/// Flattens RGBA onto the background. The tile must be `TILE` square.
pub fn flatten(width: usize, height: usize, rgba: &[u8]) -> Result<Rgb> {
    if width != TILE || height != TILE || rgba.len() != TILE * TILE * 4 {
        return Err(format!("map tile is {width}x{height}, expected {TILE}"));
    }
    let mut out = Vec::with_capacity(TILE * TILE * 3);
    for p in rgba.as_chunks::<4>().0 {
        let a = p[3] as u32;
        for c in 0..3 {
            out.push(((p[c] as u32 * a + BACKGROUND[c] as u32 * (255 - a) + 127) / 255) as u8);
        }
    }
    Ok(out)
}

/// Builds every tile. `source(col, row)` gives a level 0 tile (row 0 =
/// north) or `None` where the game has none; `sink(z, col, row, rgb)`
/// receives each finished tile, `z` being 0 or negative.
pub fn build(grid: u32, source: &mut Source<'_>, sink: &mut Sink<'_>) -> Result<()> {
    if grid == 0 {
        return Err("empty map grid".into());
    }
    tile(grid, levels(grid), 0, 0, source, sink).map(|_| ())
}

fn tile(
    grid: u32,
    k: u32,
    col: u32,
    row: u32,
    source: &mut Source<'_>,
    sink: &mut Sink<'_>,
) -> Result<Rgb> {
    let img = if k == 0 {
        source(col, row)?.unwrap_or_else(background)
    } else {
        let n = count(grid, k - 1);
        let mut out = background();
        let half = TILE / 2;
        for dy in 0..2 {
            for dx in 0..2 {
                let (c, r) = (col * 2 + dx, row * 2 + dy);
                if c >= n || r >= n {
                    continue;
                }
                let child = tile(grid, k - 1, c, r, source, sink)?;
                for y in 0..half {
                    for x in 0..half {
                        let dst = ((dy as usize * half + y) * TILE + dx as usize * half + x) * 3;
                        for ch in 0..3 {
                            let px = |xx: usize, yy: usize| child[(yy * TILE + xx) * 3 + ch] as u32;
                            let sum = px(2 * x, 2 * y)
                                + px(2 * x + 1, 2 * y)
                                + px(2 * x, 2 * y + 1)
                                + px(2 * x + 1, 2 * y + 1);
                            out[dst + ch] = ((sum + 2) / 4) as u8;
                        }
                    }
                }
            }
        }
        out
    };
    sink(-(k as i32), col, row, &img)?;
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn levels_reach_one_tile() {
        assert_eq!(levels(1), 0);
        assert_eq!(levels(2), 1);
        assert_eq!(levels(41), 6);
        assert_eq!(
            (0..=6).map(|k| count(41, k)).collect::<Vec<_>>(),
            vec![41, 21, 11, 6, 3, 2, 1]
        );
    }

    #[test]
    fn builds_every_tile_once_and_averages() {
        // 3x3 grid: level 0 tile (c, r) is a solid grey of 10 * (c + 3r).
        let mut decoded = Vec::new();
        let mut tiles = BTreeMap::new();
        build(
            3,
            &mut |c, r| {
                decoded.push((c, r));
                if (c, r) == (2, 2) {
                    return Ok(None);
                }
                Ok(Some(vec![(10 * (c + 3 * r)) as u8; TILE * TILE * 3]))
            },
            &mut |z, c, r, rgb| {
                assert!(tiles.insert((z, c, r), rgb.to_vec()).is_none());
                Ok(())
            },
        )
        .unwrap();
        decoded.sort();
        assert_eq!(decoded.len(), 9);
        // 9 + 4 + 1 tiles.
        assert_eq!(tiles.len(), 14);
        // Missing level 0 tile is background.
        assert_eq!(&tiles[&(0, 2, 2)][..3], &BACKGROUND);
        // z -1, tile (0,0): quadrants are level 0 tiles (0,0) (1,0) (0,1) (1,1).
        let t = &tiles[&(-1, 0, 0)];
        assert_eq!(t[0], 0);
        assert_eq!(t[(TILE - 1) * 3], 10);
        assert_eq!(t[(TILE - 1) * TILE * 3], 30);
        assert_eq!(t[(TILE * TILE - 1) * 3], 40);
        // z -1, tile (1,1): only its top-left quadrant is on the map.
        let t = &tiles[&(-1, 1, 1)];
        assert_eq!(&t[..3], &BACKGROUND);
        assert_eq!(&t[(TILE * TILE - 1) * 3..], &BACKGROUND);
        // z -2: the top-left quarter is z -1 tile (0,0) shrunk: 2x2 blocks
        // of 0, 10, 30, 40.
        let t = &tiles[&(-2, 0, 0)];
        assert_eq!(t[0], 0);
        assert_eq!(t[(TILE / 2 - 1) * 3], 10);
    }

    #[test]
    fn flatten_blends_alpha_onto_background() {
        let mut rgba = vec![0u8; TILE * TILE * 4];
        rgba[0..4].copy_from_slice(&[255, 255, 255, 255]);
        rgba[4..8].copy_from_slice(&[255, 255, 255, 0]);
        let rgb = flatten(TILE, TILE, &rgba).unwrap();
        assert_eq!(&rgb[0..3], &[255, 255, 255]);
        assert_eq!(&rgb[3..6], &BACKGROUND);
        assert!(flatten(4, 4, &[0; 64]).is_err());
    }
}
