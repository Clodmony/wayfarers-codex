//! How the game names a map asset in its geometry save (stage 45): the
//! picked-up state of gathered pickups ([`crate::Kind::Gathered`]).
//!
//! The game keeps no event flag for a picked plant, glovewort or ore vein.
//! It keeps, per map tile, the assets that are gone: in the save's `GEOF`
//! section of a tile, in its memory's `GeomFlagSaveDataManager` while the
//! tile is unloaded, and in the asset's live instance while it is loaded.
//! Each is one 8-byte record (little-endian u64):
//!
//! - bits 0-7: a type byte (1 in `GEOF`);
//! - bits 15-31: the asset's `InstanceID` in the map layout (the save's
//!   "geom index" times two plus the flag bit 0x80 of byte 1);
//! - bits 32-63: the asset's model id, 10,000,000 + group × 1000 +
//!   number (`AEG099_870` → 10,099,870).
//!
//! A tile is `area << 24 | x << 16 | z << 8 | index` (`m32_00_00_00` →
//! 0x20000000). The layout's `InstanceID` is usually the part name's
//! suffix (`AEG099_870_9000` → 9000) but not on every layout, so the item
//! list keeps it ([`crate::ItemEntry::instance`]).
//!
//! The layout was taken from a save before and after one pickup and from
//! the notes of the MapForGoblins DLL (facts about the game's data only).

use std::collections::{BTreeSet, HashMap};

use crate::{ItemEntry, model_number};

/// Model ids of assets: this plus the model's number (`AEG099_870` is
/// 99870).
pub const MODEL_BASE: u32 = 10_000_000;

/// The tile id of a map layout's name (`m32_00_00_00` → 0x20000000).
pub fn tile_id(block: &str) -> Option<u32> {
    let mut parts = block.strip_prefix('m')?.split('_');
    let mut id = 0u32;
    for _ in 0..4 {
        let p = parts.next()?;
        if p.len() != 2 {
            return None;
        }
        id = id << 8 | p.parse::<u8>().ok()? as u32;
    }
    parts.next().is_none().then_some(id)
}

/// A tile id as its layout's name (0x20000000 → `m32_00_00_00`).
pub fn tile_name(tile: u32) -> String {
    format!(
        "m{:02}_{:02}_{:02}_{:02}",
        tile >> 24,
        (tile >> 16) & 0xff,
        (tile >> 8) & 0xff,
        tile & 0xff
    )
}

/// The model id of an asset model (`AEG099_870` → 10,099,870).
pub fn model_id(model: &str) -> Option<u32> {
    model_number(model)
        .and_then(|n| u32::try_from(n).ok())
        .and_then(|n| n.checked_add(MODEL_BASE))
}

/// One record of the geometry save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub kind: u8,
    pub instance: u32,
    pub model: u32,
}

impl Record {
    pub fn from_raw(raw: u64) -> Record {
        Record {
            kind: raw as u8,
            instance: ((raw >> 15) & 0x1_ffff) as u32,
            model: (raw >> 32) as u32,
        }
    }
}

/// The limited gathered pickups of an item list by tile, model and
/// instance: what a record names.
#[derive(Clone, Debug, Default)]
pub struct Table {
    keys: HashMap<(u32, u32, u32), u32>,
    tiles: BTreeSet<u32>,
    models: BTreeSet<u32>,
}

impl Table {
    /// From the list's entries: the gathered ones that do not grow back,
    /// with their asset and instance.
    pub fn new<'a>(entries: impl IntoIterator<Item = &'a ItemEntry>) -> Table {
        let mut t = Table::default();
        for e in entries {
            if e.respawns {
                continue;
            }
            let (Some(asset), Some(instance)) = (e.asset.as_deref(), e.instance) else {
                continue;
            };
            let Some((tile, model)) = asset_ids(asset) else {
                continue;
            };
            let Ok(instance) = u32::try_from(instance) else {
                continue;
            };
            t.keys.insert((tile, model, instance), e.flag);
            t.tiles.insert(tile);
            t.models.insert(model);
        }
        t
    }

    /// The entry's key of an asset of `tile`, if it is listed.
    pub fn key(&self, tile: u32, model: u32, instance: u32) -> Option<u32> {
        self.keys.get(&(tile, model, instance)).copied()
    }

    /// Whether any listed asset lies in `tile`.
    pub fn has_tile(&self, tile: u32) -> bool {
        self.tiles.contains(&tile)
    }

    /// Whether any listed asset has model `model` (a quick test before
    /// the lookup).
    pub fn has_model(&self, model: u32) -> bool {
        self.models.contains(&model)
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn tiles(&self) -> usize {
        self.tiles.len()
    }
}

/// The tile and model id of an entry's asset
/// (`m32_00_00_00/AEG099_870_9000` → 0x20000000, 10,099,870).
pub fn asset_ids(asset: &str) -> Option<(u32, u32)> {
    let (block, part) = asset.split_once('/')?;
    let part = part.rsplit_once('-').map_or(part, |(_, p)| p);
    let (model, _) = part.rsplit_once('_')?;
    Some((tile_id(block)?, model_id(model)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_and_models() {
        assert_eq!(tile_id("m32_00_00_00"), Some(0x2000_0000));
        assert_eq!(tile_id("m60_33_44_00"), Some(0x3C21_2C00));
        assert_eq!(tile_id("m60_42_36_02"), Some(0x3C2A_2402));
        assert_eq!(tile_id("m60_42_36"), None);
        assert_eq!(tile_id("m60_42_36_00_00"), None);
        assert_eq!(tile_id("x60_42_36_00"), None);
        assert_eq!(tile_name(0x3C21_2C00), "m60_33_44_00");
        assert_eq!(model_id("AEG099_870"), Some(10_099_870));
        assert_eq!(model_id("AEG463_810"), Some(10_463_810));
        assert_eq!(model_id("c1000"), None);
        assert_eq!(
            asset_ids("m32_00_00_00/AEG099_870_9000"),
            Some((0x2000_0000, 10_099_870))
        );
        assert_eq!(
            asset_ids("m60_42_36_00/m60_42_37_00-AEG099_651_9001"),
            Some((0x3C2A_2400, 10_099_651))
        );
        assert_eq!(asset_ids("AEG099_870_9000"), None);
    }

    #[test]
    fn records_as_the_save_has_them() {
        // The save's records of Morne Tunnel (m32_00_00_00): Smithing
        // Stone [1] veins and the Somber Smithing Stone [1] picked last.
        let rec = |hex: &str| {
            let mut b = [0u8; 8];
            for (i, v) in b.iter_mut().enumerate() {
                *v = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
            }
            Record::from_raw(u64::from_le_bytes(b))
        };
        assert_eq!(
            rec("010094119e1c9a00"),
            Record {
                kind: 1,
                instance: 9000,
                model: 10_099_870
            }
        );
        assert_eq!(rec("01809411941c9a00").instance, 9001);
        assert_eq!(rec("01009511941c9a00").instance, 9002);
        assert_eq!(rec("01009811941c9a00").instance, 9008);
        assert_eq!(rec("01009811941c9a00").model, 10_099_860);
    }
}
