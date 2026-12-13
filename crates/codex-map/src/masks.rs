//! Reveal masks: `MENU_MapTile_<layer>.mtmsk`, an XML list of
//! `<MapTileMask exists="1" id="N" mask="M"/>`. `id` is
//! `lod * 10000 + x * 100 + y`; `mask` is the code of the tile variant with
//! every map fragment found, so choosing it gives a fully revealed map.
//! Tiles without an entry use code 0.

use std::collections::HashMap;

pub struct Masks(HashMap<u32, u32>);

impl Masks {
    pub fn parse(xml: &str) -> Masks {
        let attr = |line: &str, key: &str| -> Option<u32> {
            let start = line.find(&format!(" {key}=\""))? + key.len() + 3;
            line[start..].split('"').next()?.parse().ok()
        };
        Masks(
            xml.split('<')
                .filter(|l| l.starts_with("MapTileMask ") && l.contains("exists=\"1\""))
                .filter_map(|l| Some((attr(l, "id")?, attr(l, "mask")?)))
                .collect(),
        )
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The variant code of the fully revealed tile at (`lod`, `x`, `y`).
    pub fn revealed(&self, lod: u32, x: u32, y: u32) -> u32 {
        self.0
            .get(&(lod * 10000 + x * 100 + y))
            .copied()
            .unwrap_or(0)
    }
}

/// A tile file name: `...\MENU_MapTile_M00_L0_XX_YY_CCCCCCCC.tpf.dcx`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileName {
    pub layer: String,
    pub lod: u32,
    pub x: u32,
    pub y: u32,
    pub code: u32,
}

impl TileName {
    pub fn parse(name: &str) -> Option<TileName> {
        let stem = name.rsplit('\\').next()?.strip_suffix(".tpf.dcx")?;
        let parts: Vec<&str> = stem.split('_').collect();
        if parts.len() != 7 || parts[0] != "MENU" || parts[1] != "MapTile" {
            return None;
        }
        Some(TileName {
            layer: parts[2].to_string(),
            lod: parts[3].strip_prefix('L')?.parse().ok()?,
            x: parts[4].parse().ok()?,
            y: parts[5].parse().ok()?,
            code: u32::from_str_radix(parts[6], 16).ok()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mask_xml() {
        let xml = "<?xml version=\"1.0\" ?>\n<MapTileMaskList id=\"0\">\n\t<MapTileMask exists=\"1\" id=\"0\" mask=\"16384\"/>\n\t<MapTileMask exists=\"1\" id=\"1203\" mask=\"65536\"/>\n\t<MapTileMask exists=\"0\" id=\"7\" mask=\"9\"/>\n</MapTileMaskList>";
        let m = Masks::parse(xml);
        assert_eq!(m.len(), 2);
        assert_eq!(m.revealed(0, 0, 0), 16384);
        assert_eq!(m.revealed(0, 12, 3), 65536);
        assert_eq!(m.revealed(0, 0, 7), 0);
        assert_eq!(m.revealed(1, 12, 3), 0);
    }

    #[test]
    fn parses_tile_names() {
        let t = TileName::parse("71_MapTile\\MENU_MapTile_M00_L0_12_34_0001a000.tpf.dcx").unwrap();
        assert_eq!(
            t,
            TileName {
                layer: "M00".into(),
                lod: 0,
                x: 12,
                y: 34,
                code: 0x1a000
            }
        );
        assert!(TileName::parse("MENU_MapTile_M00_L0_12_34.tpf.dcx").is_none());
        assert!(TileName::parse("other.tpf.dcx").is_none());
    }
}
