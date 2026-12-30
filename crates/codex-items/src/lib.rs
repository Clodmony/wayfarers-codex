//! Item pickups from the player's own Elden Ring install: map treasures
//! and one-time enemy drops (phase A), boss, NPC and other event rewards
//! and map fragments (phase B, [`rewards`]).
//!
//! On first start, after the maps, the mod reads every map layout (MSB) in
//! the game's archives, takes its treasures (corpses, chests, items on the
//! ground) and the enemies with a one-time drop, looks their items up in
//! the game's params (`ItemLotParam_map`, `NpcParam`, `EquipParamGoods`,
//! read live from the game by the DLL: [`GameParams`]) and names them in
//! the player's language from the game's text files. The result is
//! `items.json` in the data folder: one entry per pickup flag (the event
//! flag the game sets when the item is picked up), with its places on the
//! maps. Nothing of the game ships with the mod.
//!
//! Rules (docs/item-tracking-research.md):
//! - one entry per flag; a flag placed more than once (alternate places,
//!   Leyndell and the Ashen Capital) keeps every place;
//! - treasures whose lot has no row, or whose flag is 0, are skipped and
//!   counted;
//! - small dungeons (caves, catacombs, tunnels, gaols) have no map: their
//!   items carry the dungeon, which has one marker at its entrance;
//! - places in blocks with no conversion to a map (`m10_01`, `m12_06`) are
//!   left out and counted;
//! - rewards come from the event scripts (EMEVD): the lot an event awards
//!   and the entity (boss, NPC, asset) it names, placed at that entity's
//!   part in the map layouts; a flag a treasure already has stays the
//!   treasure's;
//! - a reward whose event names no place (most quest rewards an NPC gives
//!   after a talk) is listed without a position: its place has the map of
//!   the block whose script gives it, or none (`common`), and no `x`/`y`.

pub mod altered;
pub mod bosses;
pub mod bytes;
pub mod category;
pub mod details;
pub mod dungeon_ways;
pub mod emevd;
pub mod esd;
pub mod fights;
pub mod fmg;
pub mod found_ways;
pub mod gates;
pub mod geom;
pub mod icons;
pub mod inside;
pub mod item_gates;
pub mod legacy_areas;
pub mod links;
pub mod merchants;
pub mod msb;
pub mod passages;
pub mod places;
pub mod quests;
pub mod regions;
pub mod rewards;
pub mod shadow;
pub mod springs;
pub mod symbols;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use codex_core::coords::{
    BlockId, Global, Layer, LegacyConv, MapName, TILE_SIZE, WorldMapper, map_px,
};
use codex_core::kept::Unread;
use codex_map::archive::{Archive, Entry as ArchiveEntry, find_pem_keys, path_hash};
use codex_map::mods::ModFiles;
use codex_map::{Decompress, binder, game::decompress_dcx};
use serde::{Deserialize, Serialize};

pub use category::{Category, GoodsRow, Group, WeaponRow};
pub use merchants::{Merchant, Shop, ShopRow};
pub use rewards::Source as EntrySource;

pub type Result<T> = std::result::Result<T, String>;

/// Bumped when the file's layout or its contents' rules change. (20: what
/// the 512 m and 1 km blocks place stood 128 m too far east and north. 21: the
/// plants of [`OUT_OF_REACH`] are left out; 22: 15 more of them. 23: a list up
/// to 0.5.7 may lack what a file that could not be read holds, without saying
/// so.)
pub const FORMAT: u32 = 24;
/// [`ItemsFile::texts_from`]: the names come from the game's memory, or from
/// its text files.
pub const TEXTS_GAME: &str = "game";
pub const TEXTS_FILES: &str = "files";
/// The items file in the data folder.
pub const FILE: &str = "items.json";

// --- params, read live from the game by the DLL ---------------------------

/// One item of an `ItemLotParam` row.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LotSlot {
    pub id: i32,
    /// `lotItemCategory`: 1 goods, 2 weapon, 3 armour, 4 talisman, 5 ash of war.
    pub category: i32,
    pub count: u8,
    pub weight: u16,
}

/// An `ItemLotParam_map` row: the flag set when it is picked up, and its
/// items (empty slots left out; `total_weight` counts them too).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LotRow {
    pub flag: u32,
    pub slots: Vec<LotSlot>,
    pub total_weight: u32,
}

/// A `WorldMapPointParam` row of a small dungeon (row id `AABB00`): where
/// the game's world map shows it and its name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapPointRow {
    pub id: i32,
    /// The block the position is in: `(area, grid x, grid z)`.
    pub block: (u8, u8, u8),
    pub pos: [f32; 3],
    /// `PlaceName` text.
    pub text_id: i32,
}

/// A `WorldMapLegacyConvParam` row.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConvRow {
    pub src: (u8, u8, u8),
    pub src_pos: [f32; 3],
    pub dst: (u8, u8, u8),
    pub dst_pos: [f32; 3],
}

/// An `AssetEnvironmentGeometryParam` row that gives an item when the
/// player picks the asset (a plant, a glovewort, a smithing stone in a
/// wall or on the ground): the row id is the model number
/// (`AEG099_651` → 99651).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetPickup {
    /// `pickUpItemLotParamId`: an `ItemLotParam_map` row (flag 0: the lot
    /// tells nothing about whether this asset was picked).
    pub lot: i32,
    /// `isEnableRepick`. In the game's files it is set on exactly the
    /// limited kinds (smithing stones, gloveworts, rare materials such
    /// as the Golden Centipede) and clear on the common plants that grow
    /// back after a rest (Herba, Mushroom, Rowa...).
    pub limited: bool,
}

/// What the build needs from the game's params. The DLL copies it from
/// the game's memory once the game has loaded them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GameParams {
    /// `ItemLotParam_map` by row id.
    pub lots: BTreeMap<i32, LotRow>,
    /// `NpcParam` rows with a one-time drop: row → `itemLotId_map`.
    pub npc_map_lots: BTreeMap<i32, i32>,
    /// `EquipParamGoods` by row id.
    pub goods: BTreeMap<i32, GoodsRow>,
    /// `EquipParamCustomWeapon` (lot item type 6: a weapon with a set
    /// upgrade and ash of war): row → base weapon.
    #[serde(default)]
    pub custom_weapons: BTreeMap<i32, i32>,
    /// The small dungeons' `WorldMapPointParam` rows.
    pub map_points: Vec<MapPointRow>,
    pub convs: Vec<ConvRow>,
    /// `NpcParam` rows with a name: row → `nameId` (`NpcName` text).
    #[serde(default)]
    pub npc_names: BTreeMap<i32, i32>,
    /// `WorldMapPieceParam.openEventFlagId` of every map fragment: the flag
    /// its lot sets when picked up.
    #[serde(default)]
    pub map_piece_flags: BTreeSet<u32>,
    /// `EquipParamWeapon` by row id: the icon and the weapon type.
    #[serde(default)]
    pub weapons: BTreeMap<i32, WeaponRow>,
    /// `EquipParamProtector.iconIdM`, `EquipParamAccessory.iconId` and
    /// `EquipParamGem.iconId` by row id.
    #[serde(default)]
    pub armour_icons: BTreeMap<i32, u16>,
    #[serde(default)]
    pub talisman_icons: BTreeMap<i32, u16>,
    #[serde(default)]
    pub gem_icons: BTreeMap<i32, u16>,
    /// `ShopLineupParam` by row id: what the merchants sell.
    #[serde(default)]
    pub shops: BTreeMap<i32, ShopRow>,
    /// The assets that give an item when picked up, by model number.
    #[serde(default)]
    pub asset_pickups: BTreeMap<i32, AssetPickup>,
    /// `ItemLotParam_enemy`'s chains (rows `id`, `id + 1`, ... without a
    /// gap; the game rolls each row of an enemy's chain) that hold a row
    /// with a flag of its own: a drop the game gives once.
    #[serde(default)]
    pub enemy_lots: BTreeMap<i32, LotRow>,
    /// `NpcParam` rows whose `itemLotId_enemy` starts a chain of
    /// [`Self::enemy_lots`] with such a row: row → lot.
    #[serde(default)]
    pub npc_enemy_lots: BTreeMap<i32, i32>,
}

impl GameParams {
    /// Short hash of the params, part of the build's fingerprint: a game
    /// update or a regulation mod changes it.
    pub fn hash(&self) -> String {
        short_hash(&serde_json::to_string(self).unwrap_or_default())
    }

    pub fn is_complete(&self) -> bool {
        !self.lots.is_empty() && !self.goods.is_empty() && !self.convs.is_empty()
    }

    /// A weapon's row: lot ids carry the upgrade level and the infusion,
    /// so the base weapon's row is the fallback (as for its name).
    pub fn weapon(&self, id: i32) -> Option<WeaponRow> {
        [id, id - id % 100, id - id % 10000]
            .into_iter()
            .find_map(|i| self.weapons.get(&i))
            .copied()
    }

    /// The `iconId` of a lot slot's item (`lotItemCategory`, id), 0 if
    /// the params do not tell.
    pub fn icon(&self, lot_category: i32, id: i32) -> u32 {
        let icon = match lot_category {
            category::LOT_GOODS => self.goods.get(&id).map(|g| g.icon),
            category::LOT_WEAPON => self.weapon(id).map(|w| w.icon),
            category::LOT_ARMOUR => self.armour_icons.get(&id).copied(),
            category::LOT_TALISMAN => self.talisman_icons.get(&id).copied(),
            category::LOT_ASH_OF_WAR => self.gem_icons.get(&id).copied(),
            _ => None,
        };
        icon.unwrap_or(0) as u32
    }

    fn mapper(&self) -> WorldMapper {
        let mut convs: Vec<LegacyConv> = self
            .convs
            .iter()
            .map(|c| LegacyConv {
                src: c.src,
                src_pos: c.src_pos,
                dst: c.dst,
                dst_pos: c.dst_pos,
            })
            .collect();
        // A block the game ties to the world only from the other side
        // follows that row backwards: a row of Stormveil Castle leads to
        // the Chapel of Anticipation, one of the Ashen Capital to the
        // Stone Platform, two of Nokron to the Ancestor Spirits' grounds,
        // and none leads from them.
        let known: HashSet<(u8, u8, u8)> = convs.iter().map(|c| c.src).collect();
        let back: Vec<LegacyConv> = convs
            .iter()
            .filter(|c| !matches!(c.dst.0, 60 | 61) && !known.contains(&c.dst))
            .map(|c| LegacyConv {
                src: c.dst,
                src_pos: c.dst_pos,
                dst: c.src,
                dst_pos: c.src_pos,
            })
            .collect();
        for b in back {
            if !convs.iter().any(|c| c.src == b.src) {
                convs.push(b);
            }
        }
        WorldMapper::new(convs)
    }
}

// --- names ----------------------------------------------------------------

/// The game's languages: Steam's name and the game's text folder.
pub const LANGUAGES: [(&str, &str); 15] = [
    ("english", "engus"),
    ("japanese", "jpnjp"),
    ("german", "deude"),
    ("french", "frafr"),
    ("italian", "itait"),
    ("spanish", "spaes"),
    ("latam", "spaar"),
    ("brazilian", "porbr"),
    ("polish", "polpl"),
    ("russian", "rusru"),
    ("koreana", "korkr"),
    ("schinese", "zhocn"),
    ("tchinese", "zhotw"),
    ("thai", "thath"),
    ("arabic", "araae"),
];

/// The text folder for a Steam language name, English if unknown.
pub fn lang_folder(steam_language: &str) -> &'static str {
    let l = steam_language.trim().to_ascii_lowercase();
    LANGUAGES
        .iter()
        .find(|(steam, folder)| *steam == l || *folder == l)
        .map_or("engus", |(_, folder)| folder)
}

/// The text files the names and details come from, by their category in
/// the game's message repository (which is their id in the game's text
/// binders): the base game's, the first DLC's and the second's.
pub const TEXT_CATEGORIES: [([Option<u32>; 3], &str); 23] = [
    ([Some(10), Some(319), Some(419)], "GoodsName"),
    ([Some(11), Some(310), Some(410)], "WeaponName"),
    ([Some(12), Some(313), Some(413)], "ProtectorName"),
    ([Some(13), Some(316), Some(416)], "AccessoryName"),
    ([Some(18), Some(328), Some(428)], "NpcName"),
    ([Some(19), Some(329), Some(429)], "PlaceName"),
    ([Some(20), Some(320), Some(420)], "GoodsInfo"),
    ([Some(21), Some(311), Some(411)], "WeaponInfo"),
    ([Some(22), Some(314), Some(414)], "ProtectorInfo"),
    ([Some(23), Some(317), Some(417)], "AccessoryInfo"),
    ([Some(24), Some(321), Some(421)], "GoodsCaption"),
    ([Some(25), Some(312), Some(412)], "WeaponCaption"),
    ([Some(26), Some(315), Some(415)], "ProtectorCaption"),
    ([Some(27), Some(318), Some(418)], "AccessoryCaption"),
    ([Some(33), Some(366), Some(466)], "EventTextForTalk"),
    ([Some(35), Some(322), Some(422)], "GemName"),
    ([Some(36), Some(323), Some(423)], "GemInfo"),
    ([Some(37), Some(324), Some(424)], "GemCaption"),
    ([Some(42), Some(331), Some(431)], "ArtsName"),
    ([Some(43), Some(332), Some(432)], "ArtsCaption"),
    ([Some(44), Some(333), Some(433)], "WeaponEffect"),
    ([Some(46), Some(335), Some(435)], "GoodsInfo2"),
    ([Some(200), Some(368), Some(468)], "GR_MenuText"),
];

/// Every category of [`TEXT_CATEGORIES`].
pub fn text_category_ids() -> impl Iterator<Item = u32> {
    TEXT_CATEGORIES
        .iter()
        .flat_map(|(ids, _)| ids.iter().flatten().copied())
}

/// The game's texts as it holds them in memory: the text files (FMG, in
/// their file layout) by category. The DLL copies them out of the game's
/// message repository, so they are the texts the game shows, in its
/// language and with any mod's changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameTexts {
    pub fmgs: BTreeMap<u32, Vec<u8>>,
}

impl GameTexts {
    /// Short hash of the texts, part of the build's fingerprint: another
    /// language or a mod's texts change it.
    pub fn hash(&self) -> String {
        // FNV-1a, 64 bit, over the files in category order.
        let mut h: u64 = 0xcbf29ce484222325;
        for (id, bytes) in &self.fmgs {
            for b in id.to_le_bytes().iter().chain(bytes.iter()) {
                h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
            }
        }
        format!("{:012x}", h >> 16)
    }

    /// Whether the files the item names are in are there.
    pub fn is_complete(&self) -> bool {
        [10, 11, 19].iter().all(|id| self.fmgs.contains_key(id))
    }
}

/// Item and place names in one language.
#[derive(Clone, Debug, Default)]
pub struct Names {
    goods: HashMap<i32, String>,
    weapons: HashMap<i32, String>,
    armour: HashMap<i32, String>,
    talismans: HashMap<i32, String>,
    gems: HashMap<i32, String>,
    places: HashMap<i32, String>,
    npcs: HashMap<i32, String>,
    /// The items' one-line summaries (`*Info`) and descriptions
    /// (`*Caption`), by lot item type.
    infos: HashMap<(i32, i32), String>,
    captions: HashMap<(i32, i32), String>,
    /// The skills' names and texts (`ArtsName`, `ArtsCaption`), the
    /// weapons' passive effects (`WeaponEffect`) and the goods' second
    /// line (`GoodsInfo2`), for the details.
    arts: HashMap<i32, String>,
    arts_captions: HashMap<i32, String>,
    weapon_effects: HashMap<i32, String>,
    goods_effects: HashMap<i32, String>,
    /// The menu's texts (`GR_MenuText`): the labels of the numbers, the
    /// weapon types, the regions of the Sites of Grace.
    menu: HashMap<i32, String>,
    /// The lines of the talks' menus (`EventTextForTalk`): the names of
    /// the Twin Maiden Husks' bell bearing shops.
    talk: HashMap<i32, String>,
    /// Goods whose name carries the developers' marker of an unused item.
    unused_goods: HashSet<i32>,
}

/// What the game says about an item: the line under its name in the
/// inventory and its description.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemText {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub info: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub caption: Option<String>,
}

/// Longest description kept (characters).
const MAX_CAPTION: usize = 1500;

impl Names {
    /// Reads the names from an unpacked `item*.msgbnd`.
    pub fn from_msgbnd(bnd: &[u8]) -> Result<Names> {
        Self::read_msgbnd(bnd)?.checked()
    }

    /// The names an unpacked `item*.msgbnd` has, without asking for the
    /// item names (a mod's partial copy may lack them).
    fn read_msgbnd(bnd: &[u8]) -> Result<Names> {
        let mut names = Names::default();
        for f in binder::parse(bnd)? {
            let file = f.name.rsplit(['\\', '/']).next().unwrap_or("");
            let Some(stem) = file.strip_suffix(".fmg") else {
                continue;
            };
            names.add_fmg(stem, file_bytes(bnd, &f))?;
        }
        Ok(names)
    }

    /// Adds every text of `base` that `self` does not have (a mod's text
    /// file made from an older game lacks the newer items' texts: they
    /// come from the game's own files); the texts `self` has stay.
    /// Returns how many were added.
    pub fn fill_missing(&mut self, base: &Names) -> usize {
        fn fill<K: Copy + Eq + std::hash::Hash>(
            to: &mut HashMap<K, String>,
            from: &HashMap<K, String>,
        ) -> usize {
            let mut added = 0;
            for (k, v) in from {
                if !to.contains_key(k) {
                    to.insert(*k, v.clone());
                    added += 1;
                }
            }
            added
        }
        for &id in &base.unused_goods {
            if !self.goods.contains_key(&id) {
                self.unused_goods.insert(id);
            }
        }
        fill(&mut self.goods, &base.goods)
            + fill(&mut self.weapons, &base.weapons)
            + fill(&mut self.armour, &base.armour)
            + fill(&mut self.talismans, &base.talismans)
            + fill(&mut self.gems, &base.gems)
            + fill(&mut self.places, &base.places)
            + fill(&mut self.npcs, &base.npcs)
            + fill(&mut self.infos, &base.infos)
            + fill(&mut self.captions, &base.captions)
            + fill(&mut self.arts, &base.arts)
            + fill(&mut self.arts_captions, &base.arts_captions)
            + fill(&mut self.weapon_effects, &base.weapon_effects)
            + fill(&mut self.goods_effects, &base.goods_effects)
            + fill(&mut self.menu, &base.menu)
            + fill(&mut self.talk, &base.talk)
    }

    /// The names the game holds in memory ([`GameTexts`]): the texts it
    /// shows, a mod's included. The base game's files first, then the
    /// DLCs', as in the game's text binders.
    pub fn from_game(texts: &GameTexts) -> Result<Names> {
        let mut names = Names::default();
        for (suffix, base) in [("", 0), ("_dlc01", 1), ("_dlc02", 2)] {
            for &(ids, stem) in &TEXT_CATEGORIES {
                let Some(id) = ids[base] else { continue };
                if let Some(bytes) = texts.fmgs.get(&id) {
                    let stem = format!("{stem}{suffix}");
                    names
                        .add_fmg(&stem, Some(bytes))
                        .map_err(|e| format!("the game's texts: {e}"))?;
                }
            }
        }
        names.checked()
    }

    fn checked(self) -> Result<Names> {
        if self.goods.is_empty() || self.weapons.is_empty() {
            return Err("no item names in the game's text files".into());
        }
        Ok(self)
    }

    /// Adds one text file (`GoodsName`, `WeaponCaption_dlc01`, ...; other
    /// files are skipped). A later file's text replaces an earlier one's.
    fn add_fmg(&mut self, stem: &str, bytes: Option<&[u8]>) -> Result<()> {
        let base = stem
            .strip_suffix("_dlc01")
            .or_else(|| stem.strip_suffix("_dlc02"))
            .unwrap_or(stem);
        let text_of = |kind: &str| match kind {
            "Goods" => Some(category::LOT_GOODS),
            "Weapon" => Some(category::LOT_WEAPON),
            "Protector" => Some(category::LOT_ARMOUR),
            "Accessory" => Some(category::LOT_TALISMAN),
            "Gem" => Some(category::LOT_ASH_OF_WAR),
            _ => None,
        };
        let info = base.strip_suffix("Info").and_then(text_of);
        let caption = base.strip_suffix("Caption").and_then(text_of);
        if let Some(t) = info.or(caption) {
            let Some(bytes) = bytes else {
                return Ok(());
            };
            // A damaged description file costs the descriptions only.
            for (id, text) in fmg::parse(bytes).unwrap_or_default() {
                let text = clean_text(&text);
                if !text.is_empty() {
                    let table = if info.is_some() {
                        &mut self.infos
                    } else {
                        &mut self.captions
                    };
                    table.insert((t, id), text);
                }
            }
            return Ok(());
        }
        let extra = match base {
            "ArtsName" => Some(&mut self.arts),
            "ArtsCaption" => Some(&mut self.arts_captions),
            "WeaponEffect" => Some(&mut self.weapon_effects),
            "GoodsInfo2" => Some(&mut self.goods_effects),
            "EventTextForTalk" => Some(&mut self.talk),
            _ => None,
        };
        if let Some(table) = extra {
            // A damaged file costs these texts only.
            let texts = bytes.and_then(|b| fmg::parse(b).ok());
            for (id, text) in texts.unwrap_or_default() {
                let text = clean_text(&text);
                if !text.is_empty() && !is_dummy(&text) {
                    table.insert(id, text);
                }
            }
            return Ok(());
        }
        if base == "GR_MenuText" {
            let bytes = bytes.ok_or_else(|| format!("{stem} outside the binder"))?;
            for (id, text) in fmg::parse(bytes).map_err(|e| format!("{stem}: {e}"))? {
                let text = clean_text(&text);
                if !text.is_empty() && !is_dummy(&text) {
                    self.menu.insert(id, text);
                }
            }
            return Ok(());
        }
        let table = match base {
            "GoodsName" => &mut self.goods,
            "WeaponName" => &mut self.weapons,
            "ProtectorName" => &mut self.armour,
            "AccessoryName" => &mut self.talismans,
            "GemName" => &mut self.gems,
            "PlaceName" => &mut self.places,
            "NpcName" => &mut self.npcs,
            _ => return Ok(()),
        };
        let bytes = bytes.ok_or_else(|| format!("{stem} outside the binder"))?;
        let mut unused = Vec::new();
        for (id, text) in fmg::parse(bytes).map_err(|e| format!("{stem}: {e}"))? {
            let marked = text.starts_with(UNUSED_MARK);
            let text = clean_name(&text);
            if !text.is_empty() {
                // The DLC's files come after the base game's and win.
                table.insert(id, text);
                unused.push((id, marked));
            }
        }
        if base == "GoodsName" {
            for (id, marked) in unused {
                if marked {
                    self.unused_goods.insert(id);
                } else {
                    self.unused_goods.remove(&id);
                }
            }
        }
        Ok(())
    }

    /// Every text that differs between `self` and `other`, as lines
    /// `<table> <id>: <here> | <there>` (at most `max`), and how many
    /// texts were compared. For the check that the game's memory and its
    /// files say the same.
    pub fn diff(&self, other: &Names, max: usize) -> (usize, Vec<String>) {
        fn one<K: std::fmt::Debug + Ord + std::hash::Hash + Copy>(
            name: &str,
            a: &HashMap<K, String>,
            b: &HashMap<K, String>,
            compared: &mut usize,
            out: &mut Vec<String>,
            max: usize,
        ) {
            let keys: BTreeSet<K> = a.keys().chain(b.keys()).copied().collect();
            *compared += keys.len();
            for k in keys {
                if a.get(&k) != b.get(&k) && out.len() < max {
                    let show = |t: Option<&String>| {
                        t.map_or("(none)".to_string(), |t| t.chars().take(60).collect())
                    };
                    out.push(format!(
                        "{name} {k:?}: {} | {}",
                        show(a.get(&k)),
                        show(b.get(&k))
                    ));
                }
            }
        }
        let (mut n, mut out) = (0, Vec::new());
        one(
            "GoodsName",
            &self.goods,
            &other.goods,
            &mut n,
            &mut out,
            max,
        );
        one(
            "WeaponName",
            &self.weapons,
            &other.weapons,
            &mut n,
            &mut out,
            max,
        );
        one(
            "ProtectorName",
            &self.armour,
            &other.armour,
            &mut n,
            &mut out,
            max,
        );
        one(
            "AccessoryName",
            &self.talismans,
            &other.talismans,
            &mut n,
            &mut out,
            max,
        );
        one("GemName", &self.gems, &other.gems, &mut n, &mut out, max);
        one(
            "PlaceName",
            &self.places,
            &other.places,
            &mut n,
            &mut out,
            max,
        );
        one("NpcName", &self.npcs, &other.npcs, &mut n, &mut out, max);
        one("Info", &self.infos, &other.infos, &mut n, &mut out, max);
        one(
            "Caption",
            &self.captions,
            &other.captions,
            &mut n,
            &mut out,
            max,
        );
        one("ArtsName", &self.arts, &other.arts, &mut n, &mut out, max);
        one(
            "ArtsCaption",
            &self.arts_captions,
            &other.arts_captions,
            &mut n,
            &mut out,
            max,
        );
        one(
            "WeaponEffect",
            &self.weapon_effects,
            &other.weapon_effects,
            &mut n,
            &mut out,
            max,
        );
        one(
            "GoodsInfo2",
            &self.goods_effects,
            &other.goods_effects,
            &mut n,
            &mut out,
            max,
        );
        one(
            "GR_MenuText",
            &self.menu,
            &other.menu,
            &mut n,
            &mut out,
            max,
        );
        one(
            "EventTextForTalk",
            &self.talk,
            &other.talk,
            &mut n,
            &mut out,
            max,
        );
        (n, out)
    }

    /// An item's name; weapons carry their upgrade level and infusion in
    /// the id, so the base weapon's name is the fallback.
    pub fn item(&self, lot_category: i32, id: i32) -> Option<&str> {
        let table = match lot_category {
            category::LOT_GOODS => &self.goods,
            category::LOT_WEAPON => &self.weapons,
            category::LOT_ARMOUR => &self.armour,
            category::LOT_TALISMAN => &self.talismans,
            category::LOT_ASH_OF_WAR => &self.gems,
            _ => return None,
        };
        let mut ids = vec![id];
        if lot_category == category::LOT_WEAPON {
            ids.extend([id - id % 100, id - id % 10000]);
        }
        ids.into_iter()
            .find_map(|i| table.get(&i))
            .map(String::as_str)
    }

    /// What the game says about an item, if anything. Weapons fall back
    /// to their base weapon, as for the name.
    pub fn text(&self, lot_category: i32, id: i32) -> Option<ItemText> {
        let mut ids = vec![id];
        if lot_category == category::LOT_WEAPON {
            ids.extend([id - id % 100, id - id % 10000]);
        }
        let find = |table: &HashMap<(i32, i32), String>| {
            ids.iter()
                .find_map(|i| table.get(&(lot_category, *i)))
                .cloned()
        };
        let text = ItemText {
            info: find(&self.infos),
            caption: find(&self.captions),
        };
        (text != ItemText::default()).then_some(text)
    }

    /// Every item the game has a description of: its lot item type, id,
    /// name and description (for the texts that tell of a boss).
    pub fn described(&self) -> impl Iterator<Item = (i32, i32, &str, &str)> {
        self.captions
            .iter()
            .filter_map(|(&(cat, id), text)| Some((cat, id, self.item(cat, id)?, text.as_str())))
    }

    /// Adds the menu's texts from an unpacked `menu*.msgbnd`.
    pub fn add_menu(&mut self, bnd: &[u8]) -> Result<()> {
        for f in binder::parse(bnd)? {
            let file = f.name.rsplit(['\\', '/']).next().unwrap_or("");
            if !matches!(
                file,
                "GR_MenuText.fmg"
                    | "GR_MenuText_dlc01.fmg"
                    | "GR_MenuText_dlc02.fmg"
                    | "EventTextForTalk.fmg"
                    | "EventTextForTalk_dlc01.fmg"
                    | "EventTextForTalk_dlc02.fmg"
            ) {
                continue;
            }
            self.add_fmg(file.trim_end_matches(".fmg"), file_bytes(bnd, &f))?;
        }
        Ok(())
    }

    /// A text of the game's menus (`GR_MenuText`).
    pub fn menu(&self, id: i32) -> Option<&str> {
        self.menu.get(&id).map(String::as_str)
    }

    /// A line of a talk's menu (`EventTextForTalk`).
    pub fn talk_text(&self, id: i32) -> Option<&str> {
        self.talk.get(&id).map(String::as_str)
    }

    /// Whether the game's text marks a goods item as unused.
    pub fn is_unused_goods(&self, id: i32) -> bool {
        self.unused_goods.contains(&id)
    }

    /// The goods item with this name, if exactly one has it.
    pub fn goods_named(&self, name: &str) -> Option<i32> {
        let mut ids = self.goods.iter().filter(|g| g.1 == name).map(|g| *g.0);
        let first = ids.next()?;
        ids.next().is_none().then_some(first)
    }

    pub fn place(&self, id: i32) -> Option<&str> {
        self.places.get(&id).map(String::as_str)
    }

    /// Every place name (`PlaceName` text id, name): the in-game guide
    /// names the Sites of Grace with them.
    pub fn places(&self) -> impl Iterator<Item = (i32, &str)> {
        self.places.iter().map(|(id, name)| (*id, name.as_str()))
    }

    /// A character's name (`NpcName`), for bosses and NPCs.
    pub fn npc(&self, id: i32) -> Option<&str> {
        self.npcs.get(&id).map(String::as_str)
    }
}

/// Texts of unused items carry a developer marker; it is not part of the name.
const UNUSED_MARK: &str = "[ERROR]";

fn clean_name(text: &str) -> String {
    text.trim_start_matches(UNUSED_MARK).trim().to_string()
}

/// The DLC's text files fill ids they do not use with a placeholder; it
/// must not replace the base game's text.
fn is_dummy(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("dlc dummy") || t.contains("ダミー")
}

/// A description as the page shows it: no developer markers, no empty
/// placeholder, line ends as `\n`, not longer than [`MAX_CAPTION`].
fn clean_text(text: &str) -> String {
    let t = text.trim_start_matches("[ERROR]").trim();
    if t.is_empty() || t == "%null%" || t.eq_ignore_ascii_case("no text") {
        return String::new();
    }
    let t = t.replace("\r\n", "\n").replace('\r', "\n");
    match t.char_indices().nth(MAX_CAPTION) {
        Some((at, _)) => format!("{}…", t[..at].trim_end()),
        None => t,
    }
}

/// A binder file's bytes.
fn file_bytes<'a>(bnd: &'a [u8], f: &binder::BinderFile) -> Option<&'a [u8]> {
    usize::try_from(f.offset)
        .ok()
        .and_then(|o| Some(o..o.checked_add(usize::try_from(f.size).ok()?)?))
        .and_then(|r| bnd.get(r))
}

// --- the items file ---------------------------------------------------------

/// How the item lies in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Chest,
    Corpse,
    Ground,
    /// Dropped once by an enemy.
    Enemy,
    /// Given by an event: a boss's defeat, an NPC.
    Reward,
    /// Picked from an asset placed in the map (stage 43): a plant, a
    /// glovewort, a smithing stone in a wall or lying loose.
    Gathered,
}

/// One item a pickup gives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    #[serde(rename = "n")]
    pub count: u32,
    pub id: i32,
    /// `lotItemCategory`.
    #[serde(rename = "t")]
    pub lot_category: i32,
    pub cat: Category,
    /// The item's `iconId` (its picture in the game's menu atlases), 0
    /// when the params do not tell.
    #[serde(rename = "ic", skip_serializing_if = "is_zero", default)]
    pub icon: u32,
    /// Chance in percent, when the lot picks one of several items.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub p: Option<u8>,
}

pub(crate) fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// The key of an item in [`ItemsFile::texts`]: its lot item type and id.
pub fn text_key(lot_category: i32, id: i32) -> String {
    format!("{lot_category}:{id}")
}

/// A group of categories, as the page folds them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CategoryGroup {
    pub id: Group,
    pub categories: Vec<Category>,
}

/// The groups with their categories, in the page's order.
pub fn category_groups() -> Vec<CategoryGroup> {
    Group::ALL
        .into_iter()
        .map(|id| CategoryGroup {
            id,
            categories: Category::ALL
                .into_iter()
                .filter(|c| c.group() == id)
                .collect(),
        })
        .collect()
}

/// Where a pickup lies: on a map, or in a small dungeon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// The block it is placed in (`m60_42_36`).
    pub block: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub map: Option<MapName>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub y: Option<f32>,
    /// Its height in the game's metres, with a position on a map: a
    /// waypoint made from it ends on its floor.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub h: Option<f32>,
    /// The small dungeon (`m30_00`), see [`Dungeon`].
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub dungeon: Option<String>,
    /// In a small dungeon: where it really lies, as a pixel of the
    /// dungeon's map and its height in metres (the dungeon is a place
    /// under the land; no map shows it). A walking path leads there.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub inner: Option<[f32; 3]>,
    /// The map pixel the lists before format 20 gave for it, when that was
    /// wrong (a 512 m or 1 km block's): a route stop saved there belongs
    /// here.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub was: Option<[f32; 2]>,
}

/// How far too far east and north those lists had it, in metres.
const WAS_OFF: f32 = TILE_SIZE / 2.0;

/// One pickup: its flag, items and places (the first is the main one).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemEntry {
    pub flag: u32,
    pub kind: Kind,
    /// Treasure, enemy drop, boss, NPC or map fragment.
    pub source: EntrySource,
    /// The boss or NPC (or enemy) that gives it, from the game's texts.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub who: Option<String>,
    /// The `NpcParam` row of the boss or enemy that gives it, when the
    /// event names one that stands in a map layout.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub npc: Option<i32>,
    /// A boss's fight, when the scripts show more than the one the reward
    /// names: every health bar in the order the game shows it (stage 24b).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub fight: Vec<FightMember>,
    pub lot: i32,
    pub items: Vec<Item>,
    pub places: Vec<Place>,
    /// A gathered pickup that grows back after a rest (common plants and
    /// materials): shown, never counted as picked up.
    #[serde(skip_serializing_if = "is_false", default)]
    pub respawns: bool,
    /// A gathered pickup: its asset in the map layout
    /// (`m60_42_36_00/AEG099_651_9000`). Its [`ItemEntry::flag`] is then
    /// no event flag but a key of the list's own (from
    /// [`GATHERED_KEYS`]): the game keeps no flag for such a pickup.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub asset: Option<String>,
    /// A limited gathered pickup: its asset's `InstanceID` in the map
    /// layout, which the game's geometry save names it by (stage 45,
    /// [`geom`]).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub instance: Option<i32>,
    /// What blocks it, by id ([`ItemsFile::gates`]), the first to pass
    /// first. Empty: none found, which does not mean free.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub gates: Vec<String>,
}

/// The keys of gathered pickups ([`ItemEntry::asset`]): above every event
/// flag the game uses (the Realm of Shadow's reach 2.1 billion).
pub const GATHERED_KEYS: u32 = 4_000_000_000;

/// The rows with a flag of their own in the enemy lot chain that starts
/// at `lot` (`id`, `id + 1`, ... while rows follow): `(row id, flag)`.
pub fn enemy_lot_flags(lots: &BTreeMap<i32, LotRow>, lot: i32) -> Vec<(i32, u32)> {
    let mut out = Vec::new();
    let mut id = lot;
    while let Some(row) = lots.get(&id) {
        if row.flag != 0 {
            out.push((id, row.flag));
        }
        if id == i32::MAX || id - lot >= 64 {
            break;
        }
        id += 1;
    }
    out
}

/// Plants nobody can pick, as map layout and part. No route leads there;
/// each group has other plants, and every key stays as it was. Each stands
/// where its map file puts it, and no event moves it.
const OUT_OF_REACH: &[(&str, &str)] = &[
    // Two inside a rock, one under a fallen slab.
    ("m60_43_34_00", "AEG099_720_9088"),
    ("m60_43_34_00", "AEG099_720_9089"),
    ("m60_50_40_00", "AEG099_660_9023"),
    // Under the ground, 4 to 90 m, with no floor near them.
    ("m60_46_36_00", "AEG099_720_9018"),
    ("m60_46_36_00", "AEG099_720_9020"),
    ("m60_44_35_00", "AEG099_720_9025"),
    ("m60_44_35_00", "AEG099_720_9026"),
    ("m60_35_50_00", "AEG099_730_9042"),
    // In the air, 139 m over the sea bed; and far below the whole river.
    ("m60_42_35_00", "AEG099_680_9010"),
    ("m12_01_00_00", "AEG099_710_9000"),
    // Eight crystals in the rock behind the boss's hall of Raya Lucaria
    // Crystal Tunnel: no wall, no floor and nothing drawn within 10 m, while
    // the tunnel's other crystals sit on a wall.
    ("m32_02_00_00", "AEG099_780_9075"),
    ("m32_02_00_00", "AEG099_780_9076"),
    ("m32_02_00_00", "AEG099_780_9077"),
    ("m32_02_00_00", "AEG099_780_9078"),
    ("m32_02_00_00", "AEG099_780_9079"),
    ("m32_02_00_00", "AEG099_780_9080"),
    ("m32_02_00_00", "AEG099_780_9081"),
    ("m32_02_00_00", "AEG099_780_9082"),
];

fn out_of_reach(layout: &str, part: &str) -> bool {
    OUT_OF_REACH.contains(&(layout, part))
}

/// Whether a key is a gathered pickup's, not an event flag.
pub fn is_gathered_key(flag: u32) -> bool {
    flag >= GATHERED_KEYS
}

/// One of a boss's fight: a health bar the game shows, or a character
/// that shares the fight's one bar. See [`fights`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FightMember {
    /// The name on its health bar, else its `NpcParam` row's.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub name: Option<String>,
    /// Its `NpcParam` row (0: its part is in no map layout).
    pub npc: i32,
    /// 1 for those the fight starts with, 2 for the next the game shows.
    pub phase: u8,
    /// Shares the fight's health bar (the members of a duo with one bar).
    #[serde(skip_serializing_if = "is_false", default)]
    pub shares: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl ItemEntry {
    /// Whether it has a marker: a place with a position, or a dungeon.
    /// Rewards whose event names no place have neither.
    pub fn has_position(&self) -> bool {
        self.places
            .iter()
            .any(|p| p.x.is_some() || p.dungeon.is_some())
    }

    /// The map it is counted on: its first place's, or its dungeon's.
    pub fn home(&self, dungeons: &[Dungeon]) -> Option<MapName> {
        let p = self.places.first()?;
        p.map.or_else(|| {
            let d = p.dungeon.as_deref()?;
            dungeons.iter().find(|x| x.id == d).and_then(|x| x.map)
        })
    }
}

/// A small dungeon with items: its name and entrance on a map, if found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dungeon {
    /// `m30_00`.
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub map: Option<MapName>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub y: Option<f32>,
    /// The entrance's height in the game's metres.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub h: Option<f32>,
}

/// What the build found and left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub msb_files: usize,
    /// The map layouts, event scripts and talk scripts left out, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
    /// Blocks found in more than one archive (the DLC's copy is used).
    pub msb_in_two_archives: usize,
    /// Map layouts and event scripts read from mods' files instead of
    /// the archives.
    #[serde(default)]
    pub msb_from_mods: usize,
    #[serde(default)]
    pub scripts_from_mods: usize,
    /// Texts a mod's text files lack (made from an older game, or
    /// partial), read from the game's own text files.
    #[serde(default)]
    pub texts_from_game_files: usize,
    pub treasures: usize,
    pub treasures_without_part: usize,
    pub treasures_without_lot_row: usize,
    pub treasures_flag_0: usize,
    /// Treasures whose lot gives nothing, or only goods the game does not
    /// have.
    #[serde(default)]
    pub treasures_without_items: usize,
    /// Pickups in the rows after a treasure's or an enemy's lot, with a
    /// flag of their own.
    #[serde(default)]
    pub chained_pickups: usize,
    pub enemy_drops: usize,
    pub enemy_drops_without_lot_row: usize,
    pub enemy_drops_flag_0: usize,
    /// Places in blocks no map shows, by block.
    pub unmapped_places: BTreeMap<String, usize>,
    /// Entries left out because none of their places is on a map.
    pub unmapped_entries: usize,
    /// Entries left out because their lot gives no item.
    pub entries_without_items: usize,
    pub entries: usize,
    /// Entries whose flag has more than one place.
    pub entries_with_alternates: usize,
    /// Entries by map and kind; those in small dungeons count as
    /// `<map>_dungeons` (`dungeons` without an entrance found).
    pub by_map: BTreeMap<String, usize>,
    pub by_kind: BTreeMap<String, usize>,
    /// Entries by category (an entry counts once per category of its items).
    pub by_category: BTreeMap<String, usize>,
    /// Lot rows chained to the next row id, and those with their own flag.
    pub lot_chains: usize,
    pub lot_chains_own_flag: usize,
    /// Items with no name in the game's text files.
    pub unnamed_items: usize,
    /// Entries by source (treasure, enemy, boss, npc, map_fragment).
    pub by_source: BTreeMap<String, usize>,
    pub rewards: RewardStats,
    /// Goods the lots name that the game does not have (no param row and
    /// no name): left out of their entries.
    #[serde(default)]
    pub goods_not_in_game: BTreeSet<i32>,
    #[serde(default)]
    pub merchants: merchants::Stats,
    /// One-time drops of `ItemLotParam_enemy` (stage 43): enemies whose
    /// `itemLotId_enemy` has a flag of its own, those whose flag another
    /// entry has, and those left out (flag 0, no row).
    #[serde(default)]
    pub enemy_table_drops: usize,
    #[serde(default)]
    pub enemy_table_drops_known: usize,
    #[serde(default)]
    pub gathering: GatherStats,
}

/// The gathered pickups (stage 43).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GatherStats {
    /// Assets placed in the layouts whose model gives an item.
    pub assets: usize,
    /// Left out: their lot has no row, gives nothing the game has, or
    /// their place is on no map.
    pub without_lot_row: usize,
    pub without_items: usize,
    pub unmapped: usize,
    /// Listed: limited ones (an entry each) and nodes that grow back
    /// (shown only; one entry per block and lot, `respawning_entries`).
    pub limited: usize,
    pub respawning: usize,
    #[serde(default)]
    pub respawning_entries: usize,
    /// Of those that grow back, the ones inside a small dungeon: an entry
    /// each with its spot (stage 46), and their count by item.
    #[serde(default)]
    pub respawning_inside: usize,
    #[serde(default)]
    pub respawning_inside_by_item: BTreeMap<String, usize>,
    /// Listed, by the model's item (`<item>: <count>`), limited ones only.
    pub limited_by_item: BTreeMap<String, usize>,
    /// Limited ones whose layout `InstanceID` is not their name's suffix
    /// (stage 45), and the first few of them (`<asset> <instance>`).
    #[serde(default)]
    pub instance_not_suffix: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instance_examples: Vec<String>,
    /// Plants nobody can pick, left out of their group.
    #[serde(default)]
    pub out_of_reach: usize,
}

/// What the event scripts gave (phase B).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RewardStats {
    pub script_files: usize,
    pub scripts_unreadable: usize,
    /// Event calls followed.
    pub invocations: usize,
    /// Table rows that no longer match the game's events (not used).
    pub table_mismatched: Vec<u32>,
    /// Calls per table row, and of other shared events that award a lot.
    pub calls: BTreeMap<String, usize>,
    /// Awards found (one per lot argument of a call).
    pub awards: usize,
    /// Awards whose lot argument is 0 in the call (an unused second lot).
    pub awards_without_lot: usize,
    /// Awards of a lot with no `ItemLotParam_map` row.
    pub awards_lot_without_row: usize,
    /// Pickups the awarded lots give (a lot and the rows chained after it
    /// with flags of their own).
    pub pickups: usize,
    /// Pickups with flag 0 (given every time, not tracked).
    pub pickups_flag_0: usize,
    /// Pickups whose flag a treasure or enemy drop of phase A has (the
    /// phase A entry stays).
    pub pickups_in_phase_a: usize,
    /// Pickups whose lot row gives no item.
    pub pickups_without_items: usize,
    /// New entries (flags) and places added to them by later awards.
    pub new_entries: usize,
    pub more_places: usize,
    /// Flags no award could place for another reason than that the event
    /// names no place, by reason.
    pub unplaced_flags: BTreeMap<String, Vec<u32>>,
    /// Flags listed without a position: those whose event names no place
    /// (and no talk script or other event tells one), and those of
    /// [`RewardStats::unplaced_flags`].
    #[serde(default)]
    pub listed_without_place: Vec<u32>,
    /// Awards by how their place was found.
    pub by_how: BTreeMap<String, usize>,
    /// Flags whose event names no place, placed at the character whose
    /// talk script sets the flag the event waits for, or at the character
    /// or asset of the event that sets it.
    #[serde(default)]
    pub placed_by_talk: Vec<u32>,
    #[serde(default)]
    pub placed_by_event: Vec<u32>,
    /// Talk scripts that hand out a lot themselves, the lots, and the new
    /// entries they gave.
    #[serde(default)]
    pub talk_lots: usize,
    #[serde(default)]
    pub talk_entries: usize,
    /// Lots an altar hands out as the forms of one weapon (every upgrade
    /// level of the Sword of Darkness where the Stone-Sheathed Sword is
    /// laid down): not pickups, left out (their flags).
    #[serde(default)]
    pub altar_forms: Vec<u32>,
    /// NPC gifts whose character stands in more than one place and the
    /// game's files do not tell where it gives them: listed without a
    /// marker.
    #[serde(default)]
    pub npc_place_unknown: Vec<u32>,
    /// Gifts of such a character that an event hands over, or leaves, at
    /// one spot: listed there.
    #[serde(default)]
    pub npc_place_given: Vec<u32>,
    /// Entries that name the item of another reward with the same flag too.
    #[serde(default)]
    pub other_items: Vec<u32>,
}

/// `items.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemsFile {
    pub format: u32,
    pub fingerprint: String,
    /// Short id of the build, for the page's cache.
    pub build: String,
    /// The game's text folder the names come from (`engus`, `deude`, ...).
    pub lang: String,
    /// Where the names and texts were read: [`TEXTS_GAME`] (the running
    /// game's memory: what it shows, a mod's texts included) or
    /// [`TEXTS_FILES`] (the text files, a mod's first).
    #[serde(default)]
    pub texts_from: String,
    pub build_seconds: f32,
    pub categories: Vec<Category>,
    /// The categories in the groups the page folds them into.
    #[serde(default)]
    pub groups: Vec<CategoryGroup>,
    /// Categories of bulk items, hidden until the player shows them.
    #[serde(default)]
    pub hidden_at_first: Vec<Category>,
    /// Per category the icon of its most common item, for the filter list.
    #[serde(default)]
    pub category_icons: BTreeMap<Category, u32>,
    /// What the game says about each item (`<lot item type>:<id>`, see
    /// [`text_key`]): once per item, however often it lies around.
    #[serde(default)]
    pub texts: BTreeMap<String, ItemText>,
    pub dungeons: Vec<Dungeon>,
    /// The Sites of Grace inside small dungeons, by their row
    /// (`BonfireWarpParam`): where each really stands, as a pixel of its
    /// dungeon's map and its height (see [`Place::inner`]). The game's
    /// own row holds where its mark is drawn.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub graces_inside: BTreeMap<u32, [f32; 3]>,
    /// The areas with a layout of their own that a map shows (legacy
    /// dungeons, the underground's regions, the divine towers), by the
    /// block the entries' places name.
    #[serde(default)]
    pub areas: Vec<Area>,
    pub entries: Vec<ItemEntry>,
    /// What blocks items ([`item_gates`]): read by the server against the
    /// game, shown by the page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gates: Vec<codex_core::itemgates::Gate>,
    /// The merchants and the shops they open (a shop can be opened by
    /// several: its own merchant and the Twin Maiden Husks).
    #[serde(default)]
    pub merchants: Vec<Merchant>,
    #[serde(default)]
    pub shops: Vec<Shop>,
    pub stats: Stats,
}

/// A block with a layout of its own whose items lie on a map, and the
/// game's name for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Area {
    /// `m10_00`.
    pub id: String,
    pub name: String,
}

impl ItemsFile {
    /// Every flag to watch: the pickups', then the merchants' (a shop
    /// opened, a ware sold out or offered) that no pickup has.
    pub fn flags(&self) -> Vec<u32> {
        let mut out: Vec<u32> = self
            .entries
            .iter()
            .map(|e| e.flag)
            .filter(|&f| !is_gathered_key(f))
            .collect();
        let mut seen: HashSet<u32> = out.iter().copied().collect();
        let shops = self.shops.iter().flat_map(|s| s.flags());
        for f in self.merchants.iter().flat_map(|m| m.flags()).chain(shops) {
            if seen.insert(f) {
                out.push(f);
            }
        }
        out
    }

    /// Every item listed: the pickups', the merchants' wares and the bell
    /// bearings that open their shops.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        let wares = self.shops.iter().flat_map(|s| &s.wares).map(|w| &w.item);
        let bells = self
            .merchants
            .iter()
            .flat_map(|m| &m.sells)
            .filter_map(|s| s.bell.as_ref());
        self.entries
            .iter()
            .flat_map(|e| &e.items)
            .chain(wares)
            .chain(bells)
    }

    /// Every icon the listed items have (what a ware is paid with too),
    /// sorted.
    pub fn icon_ids(&self) -> Vec<u32> {
        let pay = self
            .shops
            .iter()
            .flat_map(|s| &s.wares)
            .flat_map(|w| w.pay.iter().map(|p| p.icon));
        let ids: BTreeSet<u32> = self
            .items()
            .map(|i| i.icon)
            .chain(pay)
            .filter(|&i| i != 0)
            .collect();
        ids.into_iter().collect()
    }
}

/// A short hash of `text` (for stamps and build ids).
pub fn hash_of(text: &str) -> String {
    short_hash(text)
}

fn short_hash(text: &str) -> String {
    // FNV-1a, 64 bit.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("{:012x}", h >> 16)
}

fn file_stamp(path: &Path) -> Result<String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Ok(format!("{}-{}", meta.len(), mtime))
}

/// The archives the items are read from (the DLC's only when installed).
fn archive_names(game_dir: &Path) -> Vec<&'static str> {
    let mut names = vec!["Data0", "Data2"];
    if codex_map::dlc_installed(game_dir) {
        names.push("DLC");
    }
    names
}

/// What the build reads besides the game's archives: the mods' loose
/// files, which go first, and the game's texts from its memory (`None`:
/// the texts come from the text files).
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    pub mods: &'a ModFiles,
    pub texts: Option<&'a GameTexts>,
    /// The game's text folder (`engus`): the language of the text files,
    /// and of the texts in memory.
    pub lang: &'a str,
}

impl Sources<'_> {
    /// The archives alone, as without any mod.
    pub fn archives(lang: &str) -> Sources<'_> {
        static NONE: std::sync::OnceLock<ModFiles> = std::sync::OnceLock::new();
        Sources {
            mods: NONE.get_or_init(ModFiles::none),
            texts: None,
            lang,
        }
    }
}

/// The game folders the item build takes files from.
const MAP_FOLDERS: [&str; 3] = ["/map/mapstudio", "/event", "/script/talk"];

/// Identifies what a build is made from: the archives (sizes and change
/// times), the game version, the params, the language, the game's texts
/// when they come from its memory, and the mods' files the build reads
/// (nothing for a game without such files).
pub fn fingerprint(
    game_dir: &Path,
    params: &GameParams,
    game_version: &str,
    sources: Sources,
) -> Result<String> {
    let lang = sources.lang;
    let mut parts = vec![format!("i{FORMAT}"), game_version.to_string()];
    for name in archive_names(game_dir) {
        for ext in ["bhd", "bdt"] {
            parts.push(file_stamp(&game_dir.join(format!("{name}.{ext}")))?);
        }
    }
    parts.push(params.hash());
    parts.push(lang.to_string());
    let msg = format!("/msg/{lang}");
    let mut folders = MAP_FOLDERS.to_vec();
    if let Some(texts) = sources.texts {
        parts.push(format!("t{}", texts.hash()));
    }
    // The mods' text files: read, or (texts from the game's memory) the
    // reason the game's own text files complete them.
    folders.push(&msg);
    let mods = sources.mods.stamp(&folders);
    if !mods.is_empty() {
        parts.push(mods);
    }
    Ok(parts.join("_"))
}

/// The items file in `data_dir` if it was built from these files.
pub fn load_ready(data_dir: &Path, fingerprint: &str) -> Option<ItemsFile> {
    let text = std::fs::read_to_string(data_dir.join(FILE)).ok()?;
    let f: ItemsFile = serde_json::from_str(&text).ok()?;
    (f.format == FORMAT && f.fingerprint == fingerprint).then_some(f)
}

/// What [`ensure`] did.
pub struct Ready {
    pub file: ItemsFile,
    pub path: PathBuf,
    /// Built now (false: an earlier build was still good).
    pub built: bool,
}

/// Makes sure `items.json` in `data_dir` is built from these game files,
/// params, language, texts and mods' files, building it if not. `progress(done, total)` counts
/// map files while building.
pub fn ensure(
    game_dir: &Path,
    data_dir: &Path,
    oodle: &dyn Decompress,
    params: &GameParams,
    game_version: &str,
    sources: Sources,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Ready> {
    let lang = sources.lang;
    if !params.is_complete() {
        return Err("the game's params were not read".into());
    }
    let fp = fingerprint(game_dir, params, game_version, sources)?;
    let path = data_dir.join(FILE);
    if let Some(file) = load_ready(data_dir, &fp) {
        return Ok(Ready {
            file,
            path,
            built: false,
        });
    }
    let started = Instant::now();
    let source = GameFiles::open(game_dir, sources.mods, oodle)?;
    let (names, texts_from, filled) = source.names_from(lang, sources.texts)?;
    let mut file = build(&source, params, &names, progress)?;
    file.texts_from = texts_from.to_string();
    file.stats.texts_from_game_files = filled;
    file.lang = lang.to_string();
    file.build_seconds = started.elapsed().as_secs_f32();
    keep(data_dir, &mut file, &fp, &source)?;
    Ok(Ready {
        file,
        path,
        built: true,
    })
}

/// Writes a list built from `source`: under the fingerprint `fp`, or, if a
/// file could not be read, under one the next start does not take, so that
/// it is built again then.
fn keep(data_dir: &Path, file: &mut ItemsFile, fp: &str, source: &dyn Source) -> Result<()> {
    file.fingerprint = Unread::mark(&source.unread(), fp);
    file.build = short_hash(&file.fingerprint);
    write_file(data_dir, file)
}

fn write_file(data_dir: &Path, file: &ItemsFile) -> Result<()> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("{}: {e}", data_dir.display()))?;
    let json = serde_json::to_string(file).map_err(|e| e.to_string())?;
    let partial = data_dir.join(format!("{FILE}.partial"));
    std::fs::write(&partial, json).map_err(|e| format!("write {}: {e}", partial.display()))?;
    std::fs::rename(&partial, data_dir.join(FILE)).map_err(|e| format!("rename {FILE}: {e}"))
}

// --- reading the game's files -----------------------------------------------

/// The game's map layouts and texts.
/// Called with (files done, files in all, block name, the file).
pub type EachMsb<'a> = dyn FnMut(usize, usize, &str, Result<Vec<u8>>) + 'a;
/// Called with (script name, the unpacked script).
pub type EachScript<'a> = dyn FnMut(&str, Result<Vec<u8>>) + 'a;

pub trait Source {
    /// Every map layout: block name (`m60_42_36_00`) and its unpacked MSB,
    /// in block order. `each(done, total, block, bytes)`.
    fn each_msb(&self, each: &mut EachMsb) -> Result<()>;
    /// Every event script: `common_func`, `common` and the blocks'
    /// (`m60_42_36_00`). None by default.
    fn each_emevd(&self, _each: &mut EachScript) -> Result<()> {
        Ok(())
    }
    /// Every binder of talk scripts: its block's name (`m11_10_00_00`;
    /// `m60_00_00_00` holds the whole overworld's) and the unpacked binder.
    /// None by default.
    fn each_talk(&self, _each: &mut EachScript) -> Result<()> {
        Ok(())
    }
    /// Any other game file by its archive path (`/asset/aeg/aeg219/aeg219_000.geombnd.dcx`),
    /// unpacked: a mod's copy first. None when it is not there (or by
    /// default).
    fn read_file(&self, _path: &str) -> Option<Vec<u8>> {
        None
    }
    /// How many blocks were found in two archives.
    fn duplicates(&self) -> usize {
        0
    }
    /// How many map layouts and scripts are mods' files.
    fn mod_file_counts(&self) -> (usize, usize) {
        (0, 0)
    }
    /// The files that could not be read so far (not those read and not
    /// understood): what is built without them is not complete.
    fn unread(&self) -> Vec<String> {
        Vec::new()
    }
}

/// The archives of a game install.
pub struct GameFiles<'a> {
    archives: std::cell::RefCell<Vec<(&'static str, Archive)>>,
    /// Block name → where its file is: a mod's first, then the DLC's
    /// archive, then the base game's.
    msbs: Vec<(String, FileAt)>,
    /// Script name → where its file is, in the same order.
    emevds: Vec<(String, FileAt)>,
    /// Block name → where its binder of talk scripts is.
    talks: Vec<(String, FileAt)>,
    duplicates: usize,
    unread: std::cell::RefCell<Unread>,
    mods: &'a ModFiles,
    oodle: &'a dyn Decompress,
}

/// Where a game file is read from.
#[derive(Clone, Debug)]
enum FileAt {
    /// A mod's loose file.
    Mod(codex_map::mods::ModFile),
    /// An archive (its index in [`GameFiles::archives`]) and the entry.
    Archive(usize, ArchiveEntry),
}

/// `m60_42_36_00` from `/map/mapstudio/m60_42_36_00.msb.dcx`.
fn stem_of<'p>(game_path: &'p str, ext: &str) -> Option<&'p str> {
    game_path.rsplit('/').next()?.strip_suffix(ext)
}

/// Map layout files the game may have: the 256 m grid blocks of the
/// overworld (`m60`) and the DLC (`m61`), and the dungeons and legacy
/// dungeons of every other area.
pub fn msb_candidates() -> Vec<String> {
    let mut out = Vec::new();
    // The open-world grid at its three levels: 256 m blocks (`_00`) and the
    // 512 m and 1024 m ones (`_01`, `_02`), which hold a few treasures too
    // (the carriages' chests).
    for area in [60, 61] {
        for level in 0..3 {
            for x in 0..100 {
                for z in 0..100 {
                    out.push(format!("m{area}_{x:02}_{z:02}_{level:02}"));
                }
            }
        }
    }
    for area in (10..100).filter(|a| !matches!(a, 60 | 61)) {
        for b in 0..100 {
            out.push(format!("m{area}_{b:02}_00_00"));
        }
    }
    out
}

fn msb_path(block: &str) -> String {
    format!("/map/mapstudio/{block}.msb.dcx")
}

fn emevd_path(name: &str) -> String {
    format!("/event/{name}.emevd.dcx")
}

fn talk_path(block: &str) -> String {
    format!("/script/talk/{block}.talkesdbnd.dcx")
}

/// The binders that hold the talk scripts of a whole open world.
const WORLD_TALKS: [&str; 2] = ["m60_00_00_00", "m61_00_00_00"];
/// The binder of the talk scripts tied to no map: the graces' menu, and
/// Melina, who comes to whichever grace the player rests at.
const GRACE_TALKS: &str = "m00_00_00_00";
/// Melina's talk script and her `NpcParam` row: the game puts her at a
/// grace itself, so no map layout ties the two.
const GRACE_TALKERS: [(i32, i32); 1] = [(3000, 21_800_000)];

impl<'a> GameFiles<'a> {
    /// Opens the archives of `game_dir`; a file `mods` has replaces the
    /// archives' (and a map layout or script only a mod has is read too).
    pub fn open(game_dir: &Path, mods: &'a ModFiles, oodle: &'a dyn Decompress) -> Result<Self> {
        let exe = std::fs::read(game_dir.join("eldenring.exe"))
            .map_err(|e| format!("read eldenring.exe: {e}"))?;
        let keys = find_pem_keys(&exe);
        drop(exe);
        let mut archives = Vec::new();
        // Data1 holds the assets' models (stage 57: the doors' shapes);
        // not in the fingerprint, which stays as it was.
        let mut names = archive_names(game_dir);
        names.insert(1, "Data1");
        for name in names {
            archives.push((name, Archive::open(game_dir, name, &keys)?));
        }
        // The DLC's archive first: its copy of a block wins.
        let order: Vec<usize> = (0..archives.len()).rev().collect();
        let mut msbs: Vec<(String, FileAt)> = Vec::new();
        let mut duplicates = 0;
        let indexes: Vec<HashMap<u64, &ArchiveEntry>> = archives
            .iter()
            .map(|(_, a)| a.entries.iter().map(|e| (e.hash, e)).collect())
            .collect();
        for block in msb_candidates() {
            let path = msb_path(&block);
            let h = path_hash(&path);
            let mut found = order
                .iter()
                .filter_map(|&i| indexes[i].get(&h).map(|e| (i, *e)));
            let first = found.next();
            duplicates += found.count();
            if let Some(f) = mods.find(&path) {
                msbs.push((block, FileAt::Mod(f.clone())));
            } else if let Some((i, e)) = first {
                msbs.push((block, FileAt::Archive(i, e.clone())));
            }
        }
        // Map layouts only a mod has (a new block).
        let known: HashSet<String> = msbs.iter().map(|m| m.0.clone()).collect();
        for (path, f) in mods.below("/map/mapstudio") {
            if let Some(block) = stem_of(path, ".msb.dcx")
                && parse_block(block).is_some()
                && !known.contains(block)
            {
                msbs.push((block.to_string(), FileAt::Mod(f.clone())));
            }
        }
        if msbs.is_empty() {
            return Err("no map layout files (MSB) found in the game's archives".into());
        }
        msbs.sort_by(|a, b| a.0.cmp(&b.0));
        let mut emevds = Vec::new();
        let scripts = ["common_func", "common"]
            .into_iter()
            .map(str::to_string)
            .chain(msbs.iter().map(|m| m.0.clone()));
        for name in scripts {
            let path = emevd_path(&name);
            let h = path_hash(&path);
            if let Some(f) = mods.find(&path) {
                emevds.push((name, FileAt::Mod(f.clone())));
            } else if let Some((i, e)) = order
                .iter()
                .find_map(|&i| indexes[i].get(&h).map(|e| (i, *e)))
            {
                emevds.push((name, FileAt::Archive(i, e.clone())));
            }
        }
        // The talk scripts: a binder per block with a layout of its own, one
        // for each open world, and any other a mod has.
        let mut talks: Vec<(String, FileAt)> = Vec::new();
        let blocks = msbs
            .iter()
            .map(|m| m.0.clone())
            .filter(|b| !b.starts_with("m60") && !b.starts_with("m61"))
            .chain(WORLD_TALKS.map(str::to_string))
            .chain([GRACE_TALKS.to_string()]);
        for name in blocks {
            let path = talk_path(&name);
            let h = path_hash(&path);
            if let Some(f) = mods.find(&path) {
                talks.push((name, FileAt::Mod(f.clone())));
            } else if let Some((i, e)) = order
                .iter()
                .find_map(|&i| indexes[i].get(&h).map(|e| (i, *e)))
            {
                talks.push((name, FileAt::Archive(i, e.clone())));
            }
        }
        for (path, f) in mods.below("/script/talk") {
            if let Some(block) = stem_of(path, ".talkesdbnd.dcx")
                && !talks.iter().any(|t| t.0 == block)
            {
                talks.push((block.to_string(), FileAt::Mod(f.clone())));
            }
        }
        talks.sort_by(|a, b| a.0.cmp(&b.0));
        drop(indexes);
        Ok(Self {
            archives: std::cell::RefCell::new(archives),
            msbs,
            emevds,
            talks,
            duplicates,
            unread: Default::default(),
            mods,
            oodle,
        })
    }

    /// Pass the opened game archives on to another reader on this thread.
    /// These are the stock files only, without loose mod overrides.
    pub fn into_archives(self) -> Vec<(&'static str, Archive)> {
        self.archives.into_inner()
    }

    /// A packed file: the mods' if they have it (and `mods`), else Data0's.
    fn packed(&self, path: &str, mods: bool) -> Option<Result<Vec<u8>>> {
        let mut unread = self.unread.borrow_mut();
        if mods && let Some(f) = self.mods.find(path) {
            return Some(unread.read(path, || read_mod(f)));
        }
        let mut archives = self.archives.borrow_mut();
        let data0 = &mut archives.iter_mut().find(|(n, _)| *n == "Data0")?.1;
        data0.find(path)?;
        Some(unread.read(path, || data0.read(path)))
    }

    /// The first of `<base>_dlc02`, `<base>_dlc01` and `<base>` the game
    /// has in its text folder `lang` (it loads the newest), unpacked: the
    /// mods' copy of that file first (with `mods`).
    fn msgbnd(&self, lang: &str, base: &str, mods: bool) -> Option<Result<(String, Vec<u8>)>> {
        ["_dlc02", "_dlc01", ""].into_iter().find_map(|dlc| {
            let path = format!("/msg/{lang}/{base}{dlc}.msgbnd.dcx");
            let packed = self.packed(&path, mods)?;
            Some(
                packed
                    .and_then(|b| decompress_dcx(self.oodle, &b))
                    .map_err(|e| format!("{path}: {e}"))
                    .map(|bnd| (path, bnd)),
            )
        })
    }

    /// The item and place names in the game's language folder `lang`,
    /// from the text files (a mod's first; what it lacks from the game's).
    pub fn names(&self, lang: &str) -> Result<Names> {
        Ok(self.names_counted(lang)?.0)
    }

    /// The names of the text files (`mods`: a mod's first), not checked
    /// for item names, and whether a mod's file was read.
    fn text_files(&self, lang: &str, mods: bool) -> Result<(Names, bool)> {
        let (path, bnd) = self.msgbnd(lang, "item", mods).ok_or_else(|| {
            format!("no item names for the language {lang} in the game's files")
        })??;
        let mut from_mod = mods && self.mods.find(&path).is_some();
        let mut names = Names::read_msgbnd(&bnd).map_err(|e| format!("{path}: {e}"))?;
        // The menu's texts label the details; without them the labels
        // are English.
        if let Some(Ok((path, bnd))) = self.msgbnd(lang, "menu", mods) {
            from_mod |= mods && self.mods.find(&path).is_some();
            let _ = names.add_menu(&bnd);
        }
        Ok((names, from_mod))
    }

    /// Whether the mods have text files in the text folder `lang`.
    fn mods_have_texts(&self, lang: &str) -> bool {
        self.mods.below(&format!("/msg/{lang}")).next().is_some()
    }

    /// [`Self::names`], and how many texts came from the game's own files
    /// because a mod's text file lacks them.
    fn names_counted(&self, lang: &str) -> Result<(Names, usize)> {
        let (mut names, from_mod) = self.text_files(lang, true)?;
        let mut filled = 0;
        if from_mod && let Ok((base, _)) = self.text_files(lang, false) {
            filled = names.fill_missing(&base);
        }
        Ok((names.checked()?, filled))
    }

    /// The names from the game's memory when `texts` has them (the texts
    /// the game shows), else from the text files; which it was
    /// ([`TEXTS_GAME`] or [`TEXTS_FILES`]); and how many texts came from
    /// the game's own text files because a mod's text files lack them
    /// (with texts from the memory: only when a mod has text files).
    pub fn names_from(
        &self,
        lang: &str,
        texts: Option<&GameTexts>,
    ) -> Result<(Names, &'static str, usize)> {
        if let Some(mut names) = texts.and_then(|t| Names::from_game(t).ok()) {
            let mut filled = 0;
            if self.mods_have_texts(lang)
                && let Ok((base, _)) = self.text_files(lang, false)
            {
                filled = names.fill_missing(&base);
            }
            return Ok((names, TEXTS_GAME, filled));
        }
        let (names, filled) = self.names_counted(lang)?;
        Ok((names, TEXTS_FILES, filled))
    }

    /// How many map layouts and scripts come from mods' files.
    pub fn mod_file_counts(&self) -> (usize, usize) {
        let count = |list: &[(String, FileAt)]| {
            list.iter()
                .filter(|(_, at)| matches!(at, FileAt::Mod(_)))
                .count()
        };
        (count(&self.msbs), count(&self.emevds))
    }

    /// Reads and unpacks a file; `name` is what it is noted under if it
    /// cannot be read.
    fn read(&self, name: &str, at: &FileAt) -> Result<Vec<u8>> {
        self.unread
            .borrow_mut()
            .read(name, || match at {
                FileAt::Mod(f) => read_mod(f),
                FileAt::Archive(i, entry) => self.archives.borrow_mut()[*i].1.read_entry(entry),
            })
            .and_then(|b| decompress_dcx(self.oodle, &b))
    }
}

/// A mod's file; its folder stays out of the reason, which is kept with the
/// built list.
fn read_mod(f: &codex_map::mods::ModFile) -> Result<Vec<u8>> {
    codex_map::mods::read_file(f)
        .map_err(|e| e.replace(&f.path.display().to_string(), "the mod's file"))
}

impl Source for GameFiles<'_> {
    fn each_msb(&self, each: &mut EachMsb) -> Result<()> {
        let total = self.msbs.len();
        for (done, (block, at)) in self.msbs.iter().enumerate() {
            each(
                done + 1,
                total,
                block,
                self.read(&format!("{block}.msb"), at),
            );
        }
        Ok(())
    }

    fn each_emevd(&self, each: &mut EachScript) -> Result<()> {
        for (name, at) in &self.emevds {
            each(name, self.read(&format!("{name}.emevd"), at));
        }
        Ok(())
    }

    fn each_talk(&self, each: &mut EachScript) -> Result<()> {
        for (name, at) in &self.talks {
            each(name, self.read(&format!("{name}.talkesdbnd"), at));
        }
        Ok(())
    }

    fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        if let Some(f) = self.mods.find(path) {
            return self.read(path, &FileAt::Mod(f.clone())).ok();
        }
        let h = path_hash(path);
        let found = {
            let archives = self.archives.borrow();
            (0..archives.len()).rev().find_map(|i| {
                archives[i]
                    .1
                    .entries
                    .iter()
                    .find(|e| e.hash == h)
                    .map(|e| (i, e.clone()))
            })
        };
        let (i, e) = found?;
        self.read(path, &FileAt::Archive(i, e)).ok()
    }

    fn duplicates(&self) -> usize {
        self.duplicates
    }

    fn mod_file_counts(&self) -> (usize, usize) {
        GameFiles::mod_file_counts(self)
    }

    fn unread(&self) -> Vec<String> {
        self.unread.borrow().files().to_vec()
    }
}

// --- the build ------------------------------------------------------------------

/// `m60_42_36_00` → its block id.
pub fn parse_block(name: &str) -> Option<BlockId> {
    let p: Vec<u8> = name
        .strip_prefix('m')?
        .split('_')
        .map(|s| s.parse().ok())
        .collect::<Option<_>>()?;
    let [a, b, c, d] = p[..] else { return None };
    Some(BlockId::from_parts(a, b, c, d))
}

/// `m60_42_36` (a grid block) or `m30_00` (a dungeon): the block name the
/// page shows.
fn short_block(b: BlockId) -> String {
    if matches!(b.area(), 60 | 61) {
        format!("m{}_{:02}_{:02}", b.area(), b.block(), b.region())
    } else {
        format!("m{}_{:02}", b.area(), b.block())
    }
}

/// The chest assets (the models treasures in chests are placed on), and
/// the carriage whose chest is opened like one.
const CHEST_MODELS: [&str; 7] = [
    "AEG099_630",
    "AEG099_631",
    "AEG099_632",
    "AEG099_633",
    "AEG099_070",
    "AEG099_013",
    "AEG100_101",
];

/// How a treasure lies: in a chest (its asset is a chest), on a corpse, or
/// on the ground. The developers' event names in the MSBs say "死体"
/// (corpse) or "宝箱" (chest); "OBJ用宝箱情報" (treasure of an object) is
/// any treasure.
pub fn kind_of(event_name: &str, model: &str) -> Kind {
    let named_chest = event_name.contains("宝箱") && !event_name.contains("OBJ用宝箱情報");
    if CHEST_MODELS.contains(&model) || named_chest {
        Kind::Chest
    } else if event_name.contains("死体") {
        Kind::Corpse
    } else {
        Kind::Ground
    }
}

/// An asset model's number, the row of its `AssetEnvironmentGeometryParam`
/// (`AEG099_651` → 99651).
pub fn model_number(model: &str) -> Option<i32> {
    let (a, b) = model.strip_prefix("AEG")?.split_once('_')?;
    if a.len() != 3 || b.len() != 3 {
        return None;
    }
    Some(a.parse::<i32>().ok()? * 1000 + b.parse::<i32>().ok()?)
}

/// A position in a 512 m or 1 km grid block (`m60_21_18_01`,
/// `m60_10_09_02`) as one in the 256 m block it lies in. Such a block's
/// origin is the middle of the 2×2 or 4×4 small blocks it covers: its
/// parts' names say which small block they belong to
/// (`m60_42_37_00-AEG100_101_1000`), and that holds for them all but a few
/// large assets reaching over a block's edge.
///
/// Like every position in a 256 m block, the result counts from that
/// block's middle ([`WorldMapper::to_global`]): from -128 m to 128 m.
pub fn to_level0(block: BlockId, pos: [f32; 3]) -> (BlockId, [f32; 3]) {
    let level = block.index();
    if !matches!(block.area(), 60 | 61) || level == 0 || level > 3 {
        return (block, pos);
    }
    let n = 1u32 << level;
    // From the middle of the grid's first small block.
    let middle = |k: u8| (k as u32 * n) as f32 * TILE_SIZE + (n - 1) as f32 * TILE_SIZE / 2.0;
    let (gx, gz) = (
        middle(block.block()) + pos[0],
        middle(block.region()) + pos[2],
    );
    let small = |g: f32| (g / TILE_SIZE + 0.5).floor();
    let (bx, bz) = (small(gx), small(gz));
    if !(0.0..=99.0).contains(&bx) || !(0.0..=99.0).contains(&bz) {
        return (block, pos);
    }
    (
        BlockId::from_parts(block.area(), bx as u8, bz as u8, 0),
        [gx - bx * TILE_SIZE, pos[1], gz - bz * TILE_SIZE],
    )
}

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

struct Builder<'a> {
    params: &'a GameParams,
    names: &'a Names,
    mapper: WorldMapper,
    stats: Stats,
    /// Flag → entry, in the order first seen.
    entries: BTreeMap<u32, ItemEntry>,
    order: Vec<u32>,
    dungeons: BTreeMap<String, ()>,
    /// The small dungeons' Sites of Grace, where they stand.
    bonfires: BTreeMap<u32, [f32; 3]>,
    /// The entities the rewards name, and their parts in the layouts.
    wanted: HashSet<i32>,
    parts: HashMap<i32, Vec<(BlockId, String, msb::Part)>>,
    /// Lots treasures and rewards start with: a reward's chain of lot
    /// rows ends before one of them.
    started: HashSet<i32>,
    /// Reward flags not placed (yet), with the reason.
    unplaced: BTreeMap<u32, &'static str>,
    /// Reward flags not placed (yet): what to list them with if their
    /// event names no place (first row, source, who, script block, map).
    unplaced_awards: BTreeMap<u32, UnplacedAward>,
    /// The flags of the treasures and enemy drops (phase A).
    phase_a: HashSet<u32>,
    /// The descriptions of the items listed.
    texts: BTreeMap<String, ItemText>,
    /// The talk scripts the build uses, and the characters that carry
    /// them in the layouts, by talk id.
    wanted_talks: HashSet<i32>,
    talkers: HashMap<i32, Vec<(BlockId, String, msb::Part)>>,
    /// Flag → the talk scripts that set it.
    flag_talks: HashMap<u32, BTreeSet<i32>>,
    /// Gathered pickups listed so far (their keys, see [`GATHERED_KEYS`]).
    gathered_count: u32,
    /// The entry of the nodes that grow back, by block and lot.
    gathered_groups: HashMap<(String, i32), u32>,
    /// The treasures and enemies whose lot may go on with other pickups.
    chains: Vec<Chain>,
    /// Flag → every place an event that names one gives its item.
    given_at: BTreeMap<u32, Vec<Place>>,
    /// The flag and row of every reward, for [`Builder::other_items`].
    same_flag: Vec<(u32, i32)>,
}

/// Bosses the layout keeps out of the world until their event moves them
/// in, and where it moves them: the enemy's entity id, the point's (a
/// region of the same layout). Their part's own position is a hiding
/// place under or beside the arena, where no path leads (stage 50c).
///
/// - Hoarah Loux (11050800, Godfrey's second form, Leyndell, Ashen
///   Capital): stands 59 m under Elden Throne's arena; event 11052811 moves
///   him with `WarpCharacterAndCopyFloor` (2004:42) to the point 11052815
///   when Godfrey's first form falls. Other bosses the events move this
///   way (Morgott, Maliketh, Messmer, Midra) stand in their arenas already,
///   so no general rule.
/// - The Crucible Knight (1051360800, model c2500, with the Misbegotten
///   Warrior, Redmane Castle's plaza; stage 50e): waits on the plaza's
///   wall 14 m above the arena. The fight starts with the Misbegotten
///   Warrior (1051360801, c3460) on the arena's floor; event 1051362810
///   then plays the knight's leap down (animation 20011), gives him his
///   health bar and sets his home, the point his AI keeps to, at the
///   region 1051362299 on the arena's floor (2004:13 Set Character Home).
///   His part names the reward, so the fight was placed on the wall,
///   where no path leads.
pub const BOSS_STANDS_AT: &[(i32, i32)] = &[(11050800, 11052815), (1051360800, 1051362299)];

/// Where a boss of [`BOSS_STANDS_AT`] stands in this layout, if it is one
/// and the layout has its point.
fn stands_at(entity: i32, msb: &msb::Msb) -> Option<[f32; 3]> {
    let (_, region) = BOSS_STANDS_AT.iter().find(|(e, _)| *e == entity)?;
    msb.regions
        .iter()
        .find(|r| r.entity == *region)
        .map(|r| r.pos)
}

/// A flag set by more talk scripts than this tells no single character.
const MAX_TALKS_PER_FLAG: usize = 4;

/// A reward not placed (yet): what it is listed with if no award places it.
struct UnplacedAward {
    row: i32,
    source: EntrySource,
    who: Option<String>,
    /// The block whose script gives it (`m60_35_46`), `common` if shared.
    block: String,
    map: Option<MapName>,
}

/// Why a reward is listed without a position rather than left out.
const NAMES_NO_PLACE: &str = "the event names no place";
/// An NPC's gift whose character stands in several places: where it is
/// given is not known (stage 43).
const NPC_PLACE_UNKNOWN: &str = "the NPC stands in several places";

/// A treasure's or an enemy's lot, and where it is
/// ([`Builder::chained_pickups`]).
struct Chain {
    lot: i32,
    kind: Kind,
    source: EntrySource,
    who: Option<String>,
    place: Place,
}

/// Whether places lie apart: in blocks that are not the same or
/// neighbours (a character that moves with its quest).
fn spread(places: &[Place]) -> bool {
    // A place's block is short (`m60_42_36`, `m31_00`).
    let at = |p: &Place| -> Option<(u8, u8, u8)> {
        let n: Vec<u8> = p
            .block
            .strip_prefix('m')?
            .split('_')
            .map(|s| s.parse().ok())
            .collect::<Option<_>>()?;
        Some((*n.first()?, *n.get(1)?, n.get(2).copied().unwrap_or(0)))
    };
    places.iter().enumerate().any(|(i, a)| {
        places[i + 1..].iter().any(|b| match (at(a), at(b)) {
            // The overworld's tiles: neighbours are one place; elsewhere
            // one area (a legacy dungeon's blocks) is.
            (Some(x), Some(y)) if x.0 >= 60 && x.0 == y.0 => {
                x.1.abs_diff(y.1) > 1 || x.2.abs_diff(y.2) > 1
            }
            (Some(x), Some(y)) => x.0 != y.0 || (x.0 >= 30 && x.0 < 60 && x.1 != y.1),
            _ => a.block != b.block,
        })
    })
}

/// The lots an altar hands out as forms of one weapon: in the awards of
/// one event at one entity, a weapon (by its base id) given at three or
/// more upgrade levels, one lot each (stage 43).
fn altar_forms(scan: &rewards::Scan, lots: &BTreeMap<i32, LotRow>) -> HashSet<i32> {
    let mut groups: BTreeMap<(u64, i32), BTreeSet<i32>> = BTreeMap::new();
    for r in &scan.rewards {
        if let rewards::Where::Entity(e) = r.at
            && r.lot > 0
        {
            groups.entry((r.event, e)).or_default().insert(r.lot);
        }
    }
    let mut out = HashSet::new();
    for group in groups.values() {
        let mut by_base: BTreeMap<i32, BTreeMap<i32, i32>> = BTreeMap::new();
        for &lot in group {
            if let Some(row) = lots.get(&lot)
                && let [slot] = &row.slots[..]
                && slot.category == category::LOT_WEAPON
            {
                by_base
                    .entry(slot.id - slot.id % 100)
                    .or_default()
                    .insert(slot.id % 100, lot);
            }
        }
        for levels in by_base.values().filter(|l| l.len() >= 3) {
            out.extend(levels.values().copied());
        }
    }
    out
}

impl Builder<'_> {
    /// The items of a lot and the rows chained after it (`id + 1`, ...)
    /// that the game hands out with it.
    fn items(&mut self, lot: i32) -> Vec<Item> {
        let params = self.params;
        self.items_in(&params.lots, lot, true)
    }

    /// [`Builder::items`] from a lot table (`ItemLotParam_map` or
    /// `_enemy`); without `chain` only the row itself.
    fn items_in(&mut self, table: &BTreeMap<i32, LotRow>, lot: i32, chain: bool) -> Vec<Item> {
        let mut out = Vec::new();
        let mut id = lot;
        let first_flag = table.get(&lot).map_or(0, |r| r.flag);
        while let Some(row) = table.get(&id) {
            if id != lot && !chain {
                break;
            }
            if id != lot {
                self.stats.lot_chains += 1;
                if row.flag != 0 && row.flag != first_flag {
                    // Its own pickup: not part of this one.
                    self.stats.lot_chains_own_flag += 1;
                    break;
                }
            }
            for s in &row.slots {
                let p = (row.total_weight > 0 && (s.weight as u32) < row.total_weight).then(|| {
                    ((s.weight as u32 * 100 + row.total_weight / 2) / row.total_weight) as u8
                });
                out.extend(self.item(s.category, s.id, s.count.max(1) as u32, p));
            }
            if id == i32::MAX {
                break;
            }
            id += 1;
        }
        out
    }

    /// A new entry with its items given (the enemy table's drops, the
    /// gathered pickups); false if the flag has one already.
    #[allow(clippy::too_many_arguments)]
    fn add_new(
        &mut self,
        flag: u32,
        kind: Kind,
        source: EntrySource,
        who: Option<String>,
        lot: i32,
        items: Vec<Item>,
        place: Place,
    ) -> bool {
        if self.entries.contains_key(&flag) {
            return false;
        }
        self.order.push(flag);
        self.entries.insert(
            flag,
            ItemEntry {
                flag,
                kind,
                source,
                who,
                npc: None,
                fight: Vec::new(),
                lot,
                items,
                places: vec![place],
                respawns: false,
                asset: None,
                instance: None,
                gates: Vec::new(),
            },
        );
        true
    }

    /// An item as the list has it: named in the game's language, with its
    /// category and icon; its texts are kept for the file. None for goods
    /// the game does not have (no param row and no name: a lot left over
    /// from an item cut from the game), which are counted.
    fn item(&mut self, lot_category: i32, id: i32, count: u32, p: Option<u8>) -> Option<Item> {
        // A custom weapon is named and counted as its base weapon.
        let (cat, item_id) = match self.params.custom_weapons.get(&id) {
            Some(&base) if lot_category == category::LOT_CUSTOM_WEAPON => {
                (category::LOT_WEAPON, base)
            }
            _ => (lot_category, id),
        };
        let name = self.names.item(cat, item_id).map(str::to_string);
        let goods = (cat == category::LOT_GOODS)
            .then(|| self.params.goods.get(&item_id).copied())
            .flatten();
        if name.is_none() {
            if cat == category::LOT_GOODS && goods.is_none() {
                self.stats.goods_not_in_game.insert(id);
                return None;
            }
            self.stats.unnamed_items += 1;
        }
        let details = category::Details {
            id: item_id,
            goods,
            weapon: (cat == category::LOT_WEAPON)
                .then(|| self.params.weapon(item_id))
                .flatten(),
        };
        if let Some(text) = self.names.text(cat, item_id) {
            self.texts.entry(text_key(lot_category, id)).or_insert(text);
        }
        Some(Item {
            name: name.unwrap_or_else(|| format!("Item {id}")),
            count,
            id,
            lot_category,
            cat: category::of(cat, details),
            icon: self.params.icon(cat, item_id),
            p,
        })
    }

    /// Whether `items(lot)` gives an item the game has (without counting).
    fn gives_real_item(&self, lot: i32) -> bool {
        let lots = &self.params.lots;
        let first_flag = lots.get(&lot).map_or(0, |r| r.flag);
        (lot..=i32::MAX)
            .map_while(|id| Some((id, lots.get(&id)?)))
            .take_while(|(id, r)| *id == lot || r.flag == 0 || r.flag == first_flag)
            .flat_map(|(_, r)| &r.slots)
            .any(|s| {
                s.category != category::LOT_GOODS
                    || self.params.goods.contains_key(&s.id)
                    || self.names.item(s.category, s.id).is_some()
            })
    }

    /// Notes a treasure or an enemy whose lot the rows after it may go on
    /// with under flags of their own, for [`Self::chained_pickups`].
    fn chained(
        &mut self,
        lot: i32,
        kind: Kind,
        source: EntrySource,
        who: Option<String>,
        place: Option<&Place>,
    ) {
        if let Some(place) = place {
            self.chains.push(Chain {
                lot,
                kind,
                source,
                who,
                place: place.clone(),
            });
        }
    }

    /// The pickups a treasure or an enemy gives besides its first: the rows
    /// after its lot with a flag of their own (the chest of the sewing
    /// needle has the tailoring tools too). Only flags nothing else gives:
    /// what is listed already stays as it is.
    fn chained_pickups(&mut self) {
        let mut new: BTreeSet<u32> = BTreeSet::new();
        for c in std::mem::take(&mut self.chains) {
            for (flag, row) in self.pickups(c.lot).into_iter().skip(1) {
                if self.entries.contains_key(&flag) && !new.contains(&flag)
                    || !self.gives_real_item(row)
                {
                    continue;
                }
                new.insert(flag);
                self.add(
                    flag,
                    c.kind,
                    c.source,
                    c.who.clone(),
                    row,
                    Some(c.place.clone()),
                );
                self.unplaced.remove(&flag);
                self.unplaced_awards.remove(&flag);
            }
        }
        self.stats.chained_pickups = new.len();
    }

    /// The items of rewards that share a listed pickup's flag but give
    /// something else (Hyetta's seal, and the stone she drops when killed):
    /// the player gets one or the other, and the entry names both.
    fn other_items(&mut self) {
        for (flag, row) in std::mem::take(&mut self.same_flag) {
            if self.entries.get(&flag).is_none_or(|e| e.lot == row) || self.gives_only_unused(row) {
                continue;
            }
            let items = self.items(row);
            let Some(e) = self.entries.get_mut(&flag) else {
                continue;
            };
            for i in items {
                if !e.items.iter().any(|x| x.name == i.name) {
                    e.items.push(i);
                    self.stats.rewards.other_items.push(flag);
                }
            }
        }
    }

    /// Whether `items(lot)` gives anything (without counting).
    fn has_items(&self, lot: i32) -> bool {
        let first_flag = self.params.lots.get(&lot).map_or(0, |r| r.flag);
        let mut id = lot;
        while let Some(row) = self.params.lots.get(&id) {
            if id != lot && row.flag != 0 && row.flag != first_flag {
                break;
            }
            if !row.slots.is_empty() {
                return true;
            }
            if id == i32::MAX {
                break;
            }
            id += 1;
        }
        false
    }

    fn place(&mut self, block: BlockId, pos: [f32; 3]) -> Option<Place> {
        let (placed_in, (block, pos)) = (block, to_level0(block, pos));
        let short = short_block(block);
        let global = self.mapper.to_global(block, pos);
        let layer = Layer::of(block, global.as_ref());
        if layer == Layer::Dungeon {
            self.dungeons.insert(short.clone(), ());
            return Some(Place {
                block: short.clone(),
                map: None,
                x: None,
                y: None,
                h: None,
                dungeon: Some(short),
                inner: global.as_ref().and_then(inside::inner),
                was: None,
            });
        }
        let placed = global.and_then(|g| {
            let map = MapName::of(layer, &g)?;
            let px = map_px(map, &g)?;
            Some((map, px, g.y))
        });
        match placed {
            Some((map, [x, y], h)) => Some(Place {
                block: short,
                map: Some(map),
                x: Some(round1(x)),
                y: Some(round1(y)),
                h: Some(round1(h)),
                dungeon: None,
                inner: None,
                was: (block != placed_in).then(|| [round1(x + WAS_OFF), round1(y - WAS_OFF)]),
            }),
            None => {
                *self.stats.unmapped_places.entry(short).or_default() += 1;
                None
            }
        }
    }

    /// Adds a pickup, or another place of one seen before; returns whether
    /// a place was added.
    fn add(
        &mut self,
        flag: u32,
        kind: Kind,
        source: EntrySource,
        who: Option<String>,
        lot: i32,
        place: Option<Place>,
    ) -> bool {
        if let Some(e) = self.entries.get_mut(&flag) {
            if let Some(p) = place {
                let same = e.places.iter().any(|q| {
                    q.dungeon.is_some() && q.dungeon == p.dungeon
                        || (q.map == p.map
                            && q.map.is_some()
                            && (q.x.unwrap_or(0.0) - p.x.unwrap_or(0.0)).abs() < 1.0
                            && (q.y.unwrap_or(0.0) - p.y.unwrap_or(0.0)).abs() < 1.0)
                });
                if !same {
                    e.places.push(p);
                    return true;
                }
            }
            return false;
        }
        let items = self.items(lot);
        self.order.push(flag);
        let added = place.is_some();
        self.entries.insert(
            flag,
            ItemEntry {
                flag,
                kind,
                source,
                who,
                npc: None,
                fight: Vec::new(),
                lot,
                items,
                places: place.into_iter().collect(),
                respawns: false,
                asset: None,
                instance: None,
                gates: Vec::new(),
            },
        );
        added
    }

    /// A character's name: its `NpcParam` row's text.
    fn who(&self, npc_param: i32) -> Option<String> {
        let id = *self.params.npc_names.get(&npc_param)?;
        self.names.npc(id).map(str::to_string)
    }

    fn block(&mut self, name: &str, msb: &msb::Msb) {
        let Some(block) = parse_block(name) else {
            return;
        };
        self.bonfires
            .extend(inside::bonfires(block, msb, &self.mapper));
        for t in &msb.treasures {
            self.stats.treasures += 1;
            let Some(part) = msb.part(t.part) else {
                self.stats.treasures_without_part += 1;
                continue;
            };
            let Some(row) = self.params.lots.get(&t.lot) else {
                self.stats.treasures_without_lot_row += 1;
                continue;
            };
            if row.flag == 0 {
                self.stats.treasures_flag_0 += 1;
                continue;
            }
            let flag = row.flag;
            // A treasure left over from the development, with nothing or an
            // item the game does not have: it must not take the flag from
            // the real one (the Meteorite Staff's).
            if !self.gives_real_item(t.lot) {
                self.stats.treasures_without_items += 1;
                continue;
            }
            let place = self.place(block, part.pos);
            let kind = kind_of(&t.name, part.model());
            self.chained(t.lot, kind, EntrySource::Treasure, None, place.as_ref());
            self.add(flag, kind, EntrySource::Treasure, None, t.lot, place);
        }
        for part in msb.parts.iter().filter(|p| p.kind == msb::PART_ENEMY) {
            let Some(&lot) = self.params.npc_map_lots.get(&part.npc_param) else {
                continue;
            };
            if lot <= 0 {
                continue;
            }
            self.stats.enemy_drops += 1;
            let Some(row) = self.params.lots.get(&lot) else {
                self.stats.enemy_drops_without_lot_row += 1;
                continue;
            };
            if row.flag == 0 {
                self.stats.enemy_drops_flag_0 += 1;
                continue;
            }
            let flag = row.flag;
            let place = self.place(block, part.pos);
            let who = self.who(part.npc_param);
            self.chained(
                lot,
                Kind::Enemy,
                EntrySource::Enemy,
                who.clone(),
                place.as_ref(),
            );
            self.add(flag, Kind::Enemy, EntrySource::Enemy, who, lot, place);
        }
        // One-time drops of the enemy table: rows with a flag of their own
        // in the chain an enemy's `itemLotId_enemy` starts (the Alabaster
        // Lord's sword, an Omen's bairn).
        let params = self.params;
        for part in msb.parts.iter().filter(|p| p.kind == msb::PART_ENEMY) {
            let Some(&lot) = params.npc_enemy_lots.get(&part.npc_param) else {
                continue;
            };
            for (row, flag) in enemy_lot_flags(&params.enemy_lots, lot) {
                self.stats.enemy_table_drops += 1;
                let Some(place) = self.place(block, part.pos) else {
                    continue;
                };
                if self.entries.contains_key(&flag) {
                    self.stats.enemy_table_drops_known += 1;
                    self.add(
                        flag,
                        Kind::Enemy,
                        EntrySource::Enemy,
                        None,
                        row,
                        Some(place),
                    );
                    continue;
                }
                let items = self.items_in(&params.enemy_lots, row, false);
                let who = self.who(part.npc_param);
                self.add_new(
                    flag,
                    Kind::Enemy,
                    EntrySource::Enemy,
                    who,
                    row,
                    items,
                    place,
                );
                if let Some(e) = self.entries.get_mut(&flag) {
                    e.npc = Some(part.npc_param);
                }
            }
        }
        self.gathered(block, name, msb);
        for part in &msb.parts {
            if rewards::is_entity(part.entity) && self.wanted.contains(&part.entity) {
                let mut part = part.clone();
                if let Some(at) = stands_at(part.entity, msb) {
                    part.pos = at;
                }
                self.parts
                    .entry(part.entity)
                    .or_default()
                    .push((block, name.to_string(), part));
            }
            if part.talk > 0 && self.wanted_talks.contains(&part.talk) {
                self.talkers.entry(part.talk).or_default().push((
                    block,
                    name.to_string(),
                    part.clone(),
                ));
            }
        }
    }

    /// The assets of a layout the player picks an item from (stage 43):
    /// one entry each, keyed from [`GATHERED_KEYS`] (the game sets no
    /// event flag for them).
    fn gathered(&mut self, block: BlockId, name: &str, msb: &msb::Msb) {
        let params = self.params;
        for part in msb.parts.iter().filter(|p| p.kind == msb::PART_ASSET) {
            let Some(model) = model_number(part.model()) else {
                continue;
            };
            let Some(ap) = params.asset_pickups.get(&model).filter(|a| a.lot > 0) else {
                continue;
            };
            let g = &mut self.stats.gathering;
            g.assets += 1;
            if !params.lots.contains_key(&ap.lot) {
                g.without_lot_row += 1;
                continue;
            }
            let items = self.items_in(&params.lots, ap.lot, false);
            if items.is_empty() {
                self.stats.gathering.without_items += 1;
                continue;
            }
            let Some(place) = self.place(block, part.pos) else {
                self.stats.gathering.unmapped += 1;
                continue;
            };
            // Nodes that grow back: outside the small dungeons one entry per
            // block and lot, with all their places (shown, never counted).
            // Inside one (stage 46) an entry each: an entry keeps one place
            // per dungeon, so a group would show one spot of many (the
            // forges' Gas Stones, the gaols' Frozen Maggots).
            let grouped = !ap.limited && place.dungeon.is_none();
            let left_out = out_of_reach(name, &part.name);
            let g = &mut self.stats.gathering;
            g.out_of_reach += usize::from(left_out);
            if ap.limited {
                g.limited += 1;
                for i in &items {
                    *g.limited_by_item.entry(i.name.clone()).or_default() += 1;
                }
            } else {
                g.respawning += 1;
                if !grouped && left_out {
                    // No entry; its key stays taken below.
                } else if !grouped {
                    g.respawning_entries += 1;
                    g.respawning_inside += 1;
                    for i in &items {
                        *g.respawning_inside_by_item
                            .entry(i.name.clone())
                            .or_default() += 1;
                    }
                } else if !self
                    .gathered_groups
                    .contains_key(&(place.block.clone(), ap.lot))
                {
                    g.respawning_entries += 1;
                }
            }
            let group = grouped.then(|| (place.block.clone(), ap.lot));
            let known = (group.as_ref()).and_then(|g| self.gathered_groups.get(g).copied());
            // A plant left out takes its key all the same: the others keep
            // theirs, and what players marked with them.
            let key = known.unwrap_or_else(|| {
                let key = GATHERED_KEYS.saturating_add(self.gathered_count);
                self.gathered_count += 1;
                if let Some(g) = group {
                    self.gathered_groups.insert(g, key);
                }
                key
            });
            if left_out {
                continue;
            }
            if known.is_some() && self.entries.contains_key(&key) {
                self.add(
                    key,
                    Kind::Gathered,
                    EntrySource::Gathering,
                    None,
                    ap.lot,
                    Some(place),
                );
                continue;
            }
            self.add_new(
                key,
                Kind::Gathered,
                EntrySource::Gathering,
                None,
                ap.lot,
                items,
                place,
            );
            if let Some(e) = self.entries.get_mut(&key) {
                e.respawns = !ap.limited;
                e.asset = ap.limited.then(|| format!("{name}/{}", part.name));
                e.instance = ap.limited.then_some(part.instance);
            }
            let suffix = part
                .name
                .rsplit_once('_')
                .and_then(|(_, n)| n.parse::<i32>().ok());
            if ap.limited && suffix != Some(part.instance) {
                let g = &mut self.stats.gathering;
                g.instance_not_suffix += 1;
                if g.instance_examples.len() < 20 {
                    g.instance_examples
                        .push(format!("{name}/{} {}", part.name, part.instance));
                }
            }
        }
    }

    /// The characters (or assets) that make a reward's event give it,
    /// when the event itself names no place: those whose talk script sets
    /// a flag the event waits for, else those of the block event that
    /// sets it; in the block whose script gives the reward, if any is
    /// there. The second value says the talk scripts told.
    fn setters(
        &self,
        waits: &[u32],
        script_block: &str,
        scan: &rewards::Scan,
    ) -> (Vec<(BlockId, msb::Part)>, bool) {
        let here = |parts: Vec<(BlockId, String, msb::Part)>| -> Vec<(BlockId, msb::Part)> {
            let near = parts.iter().any(|p| p.1 == script_block);
            parts
                .into_iter()
                .filter(|p| !near || p.1 == script_block)
                .map(|p| (p.0, p.2))
                .collect()
        };
        let by_talk: Vec<_> = waits
            .iter()
            .filter_map(|f| self.flag_talks.get(f))
            .filter(|talks| talks.len() <= MAX_TALKS_PER_FLAG)
            .flatten()
            .filter_map(|t| self.talkers.get(t))
            .flatten()
            .cloned()
            .collect();
        if !by_talk.is_empty() {
            return (here(by_talk), true);
        }
        let by_event: Vec<_> = waits
            .iter()
            .filter_map(|f| scan.flag_entities.get(f))
            .flatten()
            .filter_map(|(e, block)| {
                let parts = self.parts.get(e)?;
                let own: Vec<_> = parts.iter().filter(|p| &p.1 == block).cloned().collect();
                Some(if own.is_empty() { parts.clone() } else { own })
            })
            .flatten()
            .collect();
        (here(by_event), false)
    }

    /// The name the characters share; none when they are named
    /// differently (one talk script for two characters).
    fn one_name<'p>(&self, parts: impl Iterator<Item = &'p msb::Part>) -> Option<String> {
        let names: BTreeSet<String> = parts
            .filter(|p| p.kind == msb::PART_ENEMY)
            .filter_map(|p| self.who(p.npc_param))
            .collect();
        (names.len() == 1)
            .then(|| names.into_iter().next())
            .flatten()
    }

    /// Whether a lot row gives nothing but goods the game's texts mark as
    /// unused (a gift of a state the talk never reaches).
    fn gives_only_unused(&self, row: i32) -> bool {
        self.params.lots.get(&row).is_some_and(|r| {
            r.slots
                .iter()
                .all(|s| s.category == category::LOT_GOODS && self.names.is_unused_goods(s.id))
        })
    }

    /// The lots the talk scripts hand out themselves: an entry at the
    /// character, for every pickup no treasure, enemy drop or event
    /// reward has.
    fn talk_lots(&mut self, talks: &[merchants::Talk]) {
        for talk in talks.iter().filter(|t| !t.lots.is_empty()) {
            let Some(parts) = self.talkers.get(&talk.id).cloned() else {
                self.grace_lots(talk);
                continue;
            };
            let mut places = Vec::new();
            for (block, _, part) in &parts {
                places.extend(self.place(*block, part.pos));
            }
            if places.is_empty() {
                continue;
            }
            let who = self.one_name(parts.iter().map(|p| &p.2));
            for &lot in &talk.lots {
                self.stats.rewards.talk_lots += 1;
                for (flag, row) in self.pickups(lot) {
                    if flag == 0
                        || self.phase_a.contains(&flag)
                        || !self.has_items(row)
                        || self.gives_only_unused(row)
                    {
                        continue;
                    }
                    let new = !self.entries.contains_key(&flag);
                    for p in &places {
                        self.add(
                            flag,
                            Kind::Reward,
                            EntrySource::Npc,
                            who.clone(),
                            row,
                            Some(p.clone()),
                        );
                    }
                    if new {
                        self.stats.rewards.talk_entries += 1;
                        self.unplaced.remove(&flag);
                        self.unplaced_awards.remove(&flag);
                    } else if let Some(e) = self.entries.get_mut(&flag)
                        && e.source == EntrySource::Npc
                        && e.who.is_none()
                    {
                        // A gift an event hands over where the character
                        // sits: the talk script tells who it is.
                        e.who = who.clone();
                    }
                }
            }
        }
    }

    /// What someone gives at whichever grace the player rests (Melina's
    /// whistle and medallion): listed without a place.
    fn grace_lots(&mut self, talk: &merchants::Talk) {
        let Some(&(_, npc)) = GRACE_TALKERS.iter().find(|g| g.0 == talk.id) else {
            return;
        };
        let who = self.who(npc);
        for &lot in &talk.lots {
            for (flag, row) in self.pickups(lot) {
                if flag == 0 || self.entries.contains_key(&flag) || !self.gives_real_item(row) {
                    continue;
                }
                self.unplaced.entry(flag).or_insert(NAMES_NO_PLACE);
                self.unplaced_awards
                    .entry(flag)
                    .or_insert_with(|| UnplacedAward {
                        row,
                        source: EntrySource::Npc,
                        who: who.clone(),
                        block: "common".to_string(),
                        map: None,
                    });
            }
        }
    }

    /// The wares of a shop: the rows of its range the game has.
    fn shop(&mut self, shop: &merchants::ShopUse) -> Shop {
        let params = self.params;
        let mut wares = Vec::new();
        for (&id, row) in params.shops.range(shop.first..=shop.last) {
            let item = merchants::lot_category(row.kind)
                .and_then(|cat| self.item(cat, row.item, row.set.max(1) as u32, None))
                .filter(|i| !i.name.starts_with("Item "));
            let Some(item) = item else {
                self.stats.merchants.rows_without_item += 1;
                continue;
            };
            let mut pay = Vec::new();
            let mut pay_with = |b: &mut Self, goods: i32, n: u32| {
                if let Some(i) = b.item(category::LOT_GOODS, goods, n, None) {
                    pay.push(merchants::Pay {
                        name: i.name,
                        id: goods,
                        n,
                        icon: i.icon,
                    });
                }
            };
            let price = row.price.max(0) as u32;
            let mut runes = 0;
            match merchants::CURRENCIES.iter().find(|c| c.0 == row.cost) {
                // A remembrance is traded for the item alone.
                _ if shop.command == esd::SHOP_REMEMBRANCE => {}
                _ if row.cost == 0 => runes = price,
                Some(&(_, goods)) => pay_with(self, goods, price),
                None => self.stats.merchants.rows_unknown_cost += 1,
            }
            for &(goods, n) in &row.materials {
                pay_with(self, goods, n as u32);
            }
            let limited = row.quantity >= 0;
            wares.push(merchants::Ware {
                row: id,
                item,
                runes,
                pay,
                quantity: limited.then_some(row.quantity as u16),
                stock: (limited && row.stock != 0).then_some(row.stock),
                release: (row.release != 0).then_some(row.release),
            });
        }
        Shop {
            id: shop.first,
            wares,
        }
    }

    /// The merchants: the characters of the layouts whose talk script
    /// opens a shop, and the shops.
    fn merchants(&mut self, talks: &[merchants::Talk]) -> (Vec<Merchant>, Vec<Shop>) {
        // The scripts a character of the layouts carries, with its places.
        let mut placed: Vec<(&merchants::Talk, Vec<Place>, Option<String>)> = Vec::new();
        for talk in talks.iter().filter(|t| !t.shops.is_empty()) {
            self.stats.merchants.talks_with_shops += 1;
            let Some(parts) = self.talkers.get(&talk.id).cloned() else {
                self.stats.merchants.talks_without_character += 1;
                continue;
            };
            let mut places: Vec<Place> = Vec::new();
            let mut name = None;
            for (block, _, part) in &parts {
                name = name.or_else(|| self.who(part.npc_param));
                if let Some(p) = self.place(*block, part.pos)
                    && !places.contains(&p)
                {
                    places.push(p);
                }
            }
            if places.is_empty() {
                self.stats.merchants.characters_unmapped += 1;
                continue;
            }
            placed.push((talk, places, name));
        }
        let owned = merchants::owned_shops(&placed.iter().map(|p| p.0).collect::<Vec<_>>());
        let mut shops: BTreeMap<i32, Shop> = BTreeMap::new();
        // (the character, the merchant)
        let mut out: Vec<(i32, Merchant)> = Vec::new();
        for (talk, places, name) in placed {
            let mut sells = Vec::new();
            for use_ in &talk.shops {
                if !owned.contains(&(talk.id, use_.first)) {
                    continue;
                }
                if let std::collections::btree_map::Entry::Vacant(v) = shops.entry(use_.first) {
                    let shop = self.shop(use_);
                    if shop.wares.is_empty() {
                        self.stats.merchants.shops_without_rows += 1;
                        continue;
                    }
                    v.insert(shop);
                }
                let title = use_.title.and_then(|t| self.names.talk_text(t));
                // The bell bearing: the item the menu line counts, else
                // the goods item named like the line.
                let bell = use_
                    .bell
                    .or_else(|| title.and_then(|t| self.names.goods_named(t)))
                    .and_then(|g| self.item(category::LOT_GOODS, g, 1, None));
                sells.push(merchants::Sells {
                    shop: use_.first,
                    title: title.map(str::to_string),
                    unlock: use_.unlock,
                    bell,
                });
            }
            if sells.is_empty() {
                continue;
            }
            // The same character elsewhere (another step of its quest):
            // one merchant with every place and shop.
            let same = out.iter_mut().find(|(c, m)| {
                *c == talk.character()
                    && m.sells
                        .iter()
                        .any(|a| sells.iter().any(|b| a.shop == b.shop))
            });
            match same {
                Some((_, m)) => {
                    for p in places {
                        if !m.places.contains(&p) {
                            m.places.push(p);
                        }
                    }
                    for s in sells {
                        if !m.sells.iter().any(|a| a.shop == s.shop) {
                            m.sells.push(s);
                        }
                    }
                    m.name = m.name.take().or(name);
                }
                None => out.push((
                    talk.character(),
                    Merchant {
                        id: format!("t{}", talk.id),
                        name,
                        places,
                        sells,
                    },
                )),
            }
        }
        let out: Vec<Merchant> = out.into_iter().map(|m| m.1).collect();
        // Only the shops a listed merchant opens.
        let used: BTreeSet<i32> = out.iter().flat_map(|m| &m.sells).map(|s| s.shop).collect();
        shops.retain(|id, _| used.contains(id));
        let st = &mut self.stats.merchants;
        st.merchants = out.len();
        st.merchants_unnamed = out.iter().filter(|m| m.name.is_none()).count();
        st.shops = shops.len();
        st.wares = shops.values().map(|s| s.wares.len()).sum();
        (out, shops.into_values().collect())
    }

    /// The game's name for a block with a layout of its own (`m10_00`:
    /// `PlaceName` 10000, Stormveil Castle).
    fn area_name(&self, id: &str) -> Option<String> {
        let b = parse_block(&format!("{id}_00_00"))?;
        self.names
            .place(b.area() as i32 * 1000 + b.block() as i32 * 10)
            .map(str::to_string)
    }

    /// The pickups a reward's lot gives: its row, and the rows after it
    /// with a flag of their own (Godrick's lot gives his Great Rune and
    /// his remembrance), up to a row another treasure or reward starts
    /// with. `(flag, first row)`.
    fn pickups(&self, lot: i32) -> Vec<(u32, i32)> {
        let mut out: Vec<(u32, i32)> = Vec::new();
        let mut id = lot;
        while let Some(row) = self.params.lots.get(&id) {
            if id == lot {
                out.push((row.flag, id));
            } else if self.started.contains(&id) || out.len() >= 16 {
                break;
            } else if row.flag != 0 && Some(row.flag) != out.last().map(|x| x.0) {
                out.push((row.flag, id));
            }
            if id == i32::MAX {
                break;
            }
            id += 1;
        }
        out
    }

    fn not_placed(&mut self, flag: u32, why: &'static str) {
        if !self.entries.contains_key(&flag) {
            self.unplaced.entry(flag).or_insert(why);
        }
    }

    /// The map a script's block is on (`m60_35_46_00` the overworld,
    /// `m11_00_00_00` Leyndell's), none for `common` or a block no map
    /// shows. A small dungeon's block counts on its entrance's map.
    fn map_of_block(&self, script_block: &str) -> Option<MapName> {
        let block = parse_block(script_block)?;
        let (block, pos) = to_level0(block, [0.0; 3]);
        let global = self.mapper.to_global(block, pos);
        match Layer::of(block, global.as_ref()) {
            Layer::Dungeon => self.dungeon(&short_block(block)).map,
            layer => MapName::of(layer, &global?),
        }
    }

    /// Lists the rewards no award could place, without a position: those
    /// whose event names no place, and those whose boss or enemy stands in
    /// no layout or in a block no map shows (their reason stays in the
    /// statistics).
    /// An NPC's gift, or an NPC's own one-time drop, at every place the
    /// character ever stands (their quest moves them): where it is given
    /// is not known, so it is listed without a marker, on the map all its
    /// places share, if one (stage 43).
    fn npc_places_unknown(&mut self) {
        let talkers: HashSet<String> = self
            .talkers
            .values()
            .flatten()
            .filter_map(|(_, _, part)| self.who(part.npc_param))
            .collect();
        let flags: Vec<u32> = self.order.clone();
        for flag in flags {
            let Some(e) = self.entries.get(&flag) else {
                continue;
            };
            let npcs = match e.source {
                EntrySource::Npc => true,
                EntrySource::Enemy => e.who.as_ref().is_some_and(|w| talkers.contains(w)),
                _ => false,
            };
            let placed: Vec<Place> = e
                .places
                .iter()
                .filter(|p| p.x.is_some() || p.dungeon.is_some())
                .cloned()
                .collect();
            if !npcs {
                continue;
            }
            // Where the events hand it over or leave it, when they name one
            // spot (Thops's body in the Academy, not where he stands before).
            let given = self.given_at.get(&flag).filter(|g| !g.is_empty());
            let all: Vec<Place> = placed
                .iter()
                .chain(given.into_iter().flatten())
                .cloned()
                .collect();
            if !spread(&all) {
                continue;
            }
            if let Some(given) = given
                && !spread(given)
            {
                let given = given.clone();
                if let Some(e) = self.entries.get_mut(&flag) {
                    e.places = given;
                }
                self.stats.rewards.npc_place_given.push(flag);
                continue;
            }
            if !spread(&placed) {
                continue;
            }
            let maps: BTreeSet<Option<MapName>> = placed
                .iter()
                .map(|p| {
                    p.map
                        .or_else(|| p.dungeon.as_deref().and_then(|d| self.dungeon(d).map))
                })
                .collect();
            let map = match maps.into_iter().collect::<Vec<_>>()[..] {
                [m] => m,
                _ => None,
            };
            let block = if map.is_some() {
                placed[0].block.clone()
            } else {
                "common".to_string()
            };
            if let Some(e) = self.entries.get_mut(&flag) {
                e.places = vec![Place {
                    block,
                    map,
                    x: None,
                    y: None,
                    h: None,
                    dungeon: None,
                    inner: None,
                    was: None,
                }];
            }
            self.stats.rewards.npc_place_unknown.push(flag);
            self.unplaced.insert(flag, NPC_PLACE_UNKNOWN);
        }
    }

    fn list_without_place(&mut self) {
        let flags: Vec<u32> = self.unplaced.keys().copied().collect();
        for flag in flags {
            let Some(a) = self.unplaced_awards.remove(&flag) else {
                continue;
            };
            let mut place = Place {
                block: a.block,
                map: a.map,
                x: None,
                y: None,
                h: None,
                dungeon: None,
                inner: None,
                was: None,
            };
            let mut who = a.who;
            // A boss's reward whose event names no boss, in a block with
            // one boss: that boss's, where it is (the second reward of
            // Auriza Hero's Grave).
            if a.source == EntrySource::Boss && who.is_none() {
                let mut there = self
                    .entries
                    .values()
                    .filter(|e| e.source == EntrySource::Boss && e.who.is_some())
                    .filter_map(|e| {
                        Some((
                            e.who.clone()?,
                            e.places.iter().find(|p| p.block == place.block)?,
                        ))
                    });
                if let Some((name, at)) = there.next()
                    && there.all(|(n, _)| n == name)
                {
                    who = Some(name);
                    place = at.clone();
                }
            }
            // With its boss's place it has a marker like any other.
            let marked = place.x.is_some() || place.dungeon.is_some();
            self.add(flag, Kind::Reward, a.source, who, a.row, Some(place));
            if marked || self.unplaced.get(&flag) == Some(&NAMES_NO_PLACE) {
                self.unplaced.remove(&flag);
            }
            if !marked {
                self.stats.rewards.listed_without_place.push(flag);
            }
        }
    }

    /// Places the rewards the scripts give at their entities' parts.
    fn rewards(&mut self, scan: &rewards::Scan) {
        use rewards::{How, Where};
        let forms = altar_forms(scan, &self.params.lots);
        for r in &scan.rewards {
            self.stats.rewards.awards += 1;
            let how = match r.how {
                How::Row(e) => format!("row {e}"),
                How::BlockBoss => "block event: its boss".into(),
                How::BlockDeath => "block event: a death".into(),
                How::BlockButton => "block event: an action button".into(),
                How::BlockFlags => "block event: a boss by flag".into(),
                How::Other => "other shared event".into(),
            };
            *self.stats.rewards.by_how.entry(how).or_default() += 1;
            if r.lot <= 0 {
                self.stats.rewards.awards_without_lot += 1;
                continue;
            }
            let pickups = self.pickups(r.lot);
            if pickups.is_empty() {
                self.stats.rewards.awards_lot_without_row += 1;
                continue;
            }
            if forms.contains(&r.lot) {
                let flags = &mut self.stats.rewards.altar_forms;
                for (flag, _) in &pickups {
                    if !flags.contains(flag) {
                        flags.push(*flag);
                    }
                }
                continue;
            }
            let mut source = r.source;
            let entities: Vec<i32> = match &r.at {
                Where::Entity(e) => vec![*e],
                Where::BossFlags(f) => {
                    let bosses: Vec<i32> = scan.bosses(f).into_iter().map(|b| b.0).collect();
                    if bosses.is_empty() {
                        // No boss: the enemies whose death sets the flag
                        // the event waits for, else the character or
                        // asset the event handles.
                        let setters = f.iter().filter_map(|f| scan.flag_entities.get(f));
                        let enemies: Vec<i32> = setters.flatten().map(|x| x.0).collect();
                        match (enemies.is_empty(), r.else_at) {
                            (false, _) => {
                                source = EntrySource::Enemy;
                                enemies
                            }
                            (true, Some((e, s))) => {
                                source = s;
                                vec![e]
                            }
                            (true, None) => enemies,
                        }
                    } else {
                        bosses
                    }
                }
                Where::Nowhere => Vec::new(),
            };
            let mut places = Vec::new();
            let mut who = None;
            let mut npc = None;
            let mut on_asset = false;
            if source == EntrySource::Boss {
                who = entities
                    .iter()
                    .find_map(|e| scan.boss_names.get(e))
                    .and_then(|&n| self.names.npc(n))
                    .map(str::to_string);
            }
            let mut found = false;
            for e in entities.iter().copied().filter(|&e| rewards::is_entity(e)) {
                let Some(parts) = self.parts.get(&e).cloned() else {
                    continue;
                };
                found = true;
                // The part in the block whose script names it, if there.
                let here: Vec<_> = parts.iter().filter(|p| p.1 == r.block).cloned().collect();
                let use_parts = if here.is_empty() { parts } else { here };
                for (block, _, part) in use_parts {
                    if let Some(p) = self.place(block, part.pos) {
                        places.push(p);
                    }
                    if part.kind == msb::PART_ENEMY {
                        npc = npc.or((part.npc_param > 0).then_some(part.npc_param));
                        who = who.or_else(|| self.who(part.npc_param));
                    } else {
                        on_asset = true;
                    }
                }
            }
            // An event that names no place: the character whose talk (or
            // whose death, or the asset whose button) makes it give.
            let mut told = None;
            if places.is_empty() && r.at == Where::Nowhere {
                let (parts, by_talk) = self.setters(&r.waits, &r.block, scan);
                who = self.one_name(parts.iter().map(|p| &p.1));
                for (block, part) in parts {
                    if let Some(p) = self.place(block, part.pos)
                        && !places.contains(&p)
                    {
                        places.push(p);
                        told = Some(by_talk);
                    }
                    if part.kind == msb::PART_ENEMY && who.is_some() {
                        npc = npc.or((part.npc_param > 0).then_some(part.npc_param));
                    }
                }
            }
            let why = match (&r.at, entities.is_empty(), found) {
                (Where::Nowhere, _, _) => NAMES_NO_PLACE,
                (Where::BossFlags(_), true, _) => "no boss found for its flag",
                (_, _, false) => "entity not in a map layout",
                _ => "its place is on no map",
            };
            // A block event's item taken at an asset (not a character) lies
            // there.
            let source = match source {
                EntrySource::Npc if r.how == How::BlockButton && on_asset && who.is_none() => {
                    EntrySource::Treasure
                }
                s => s,
            };
            let kind = match source {
                EntrySource::Enemy => Kind::Enemy,
                EntrySource::Treasure => Kind::Ground,
                _ => Kind::Reward,
            };
            let by_event = r.at != Where::Nowhere;
            for (flag, row) in pickups {
                self.stats.rewards.pickups += 1;
                if flag == 0 {
                    self.stats.rewards.pickups_flag_0 += 1;
                    continue;
                }
                self.same_flag.push((flag, row));
                if by_event {
                    let at = self.given_at.entry(flag).or_default();
                    for p in &places {
                        if !at.contains(p) {
                            at.push(p.clone());
                        }
                    }
                }
                if self.phase_a.contains(&flag) {
                    // The treasure or enemy drop stays.
                    self.stats.rewards.pickups_in_phase_a += 1;
                    continue;
                }
                if !self.has_items(row) {
                    // An empty row (a slot the game does not use).
                    self.stats.rewards.pickups_without_items += 1;
                    continue;
                }
                if places.is_empty() {
                    self.not_placed(flag, why);
                    let short = parse_block(&r.block).map_or_else(|| r.block.clone(), short_block);
                    let map = self.map_of_block(&r.block);
                    match self.unplaced_awards.get_mut(&flag) {
                        // Another award's block may tell the map.
                        Some(a) => a.map = a.map.or(map),
                        None => {
                            self.unplaced_awards.insert(
                                flag,
                                UnplacedAward {
                                    row,
                                    source,
                                    who: who.clone(),
                                    block: short,
                                    map,
                                },
                            );
                        }
                    }
                    continue;
                }
                let new = !self.entries.contains_key(&flag);
                // A boss whose own entity and row have no name: the name
                // of its fight's health bars (the Scadutree Avatar).
                if source == EntrySource::Boss && who.is_none() {
                    who = self.fight_name(scan, &entities, &r.block);
                }
                for p in &places {
                    if self.add(flag, kind, source, who.clone(), row, Some(p.clone())) && !new {
                        self.stats.rewards.more_places += 1;
                    }
                }
                if new {
                    self.stats.rewards.new_entries += 1;
                    self.unplaced.remove(&flag);
                    self.unplaced_awards.remove(&flag);
                    let fight = if source == EntrySource::Boss {
                        self.fight(scan, &entities, &r.block)
                    } else {
                        Vec::new()
                    };
                    if let Some(e) = self.entries.get_mut(&flag) {
                        e.npc = npc;
                        e.fight = fight;
                    }
                    match told {
                        Some(true) => self.stats.rewards.placed_by_talk.push(flag),
                        Some(false) => self.stats.rewards.placed_by_event.push(flag),
                        None => {}
                    }
                }
            }
        }
    }

    /// The name on the health bars of a boss's fight: the last shown (the
    /// form that gives the reward), else the one name of the block's bars.
    fn fight_name(&self, scan: &rewards::Scan, entities: &[i32], block: &str) -> Option<String> {
        let named = |id: i32| self.names.npc(id).filter(|n| !is_dummy(n));
        scan.fights
            .of(entities)
            .iter()
            .rev()
            .find_map(|m| named(m.name))
            .or_else(|| {
                // The boss's own block (a shared event's block tells none).
                let own = entities
                    .iter()
                    .find_map(|e| self.parts.get(e)?.first().map(|x| x.1.as_str()));
                named(scan.fights.only_name(own.unwrap_or(block))?)
            })
            .map(str::to_string)
    }

    /// The fight of the boss a reward names: each health bar the scripts
    /// show with its name and row. Empty for a fight of one. A reward
    /// that two bosses give (Margit's and Morgott's Talisman Pouch) has
    /// the fight of the first, as it has its name and row.
    fn fight(&self, scan: &rewards::Scan, entities: &[i32], block: &str) -> Vec<FightMember> {
        let enemy = |e: i32| {
            let parts = self.parts.get(&e)?;
            parts
                .iter()
                .find(|x| x.1 == block && x.2.kind == msb::PART_ENEMY)
                .or_else(|| parts.iter().find(|x| x.2.kind == msb::PART_ENEMY))
                .map(|x| x.2.npc_param)
                .filter(|&n| n > 0)
        };
        let Some(&boss) = entities.iter().find(|&&e| enemy(e).is_some()) else {
            return Vec::new();
        };
        let named = |id: i32| self.names.npc(id).filter(|n| !is_dummy(n));
        // A character's kind: the rows of one character model share the
        // first digits.
        let kind = |npc: i32| npc / 10_000;
        let mut out: Vec<FightMember> = Vec::new();
        for m in scan.fights.of(&[boss]) {
            let npc = enemy(m.entity).unwrap_or(0);
            let name = named(m.name)
                .or_else(|| named(*self.params.npc_names.get(&npc)?))
                // The name the game gives the character's kind: boss
                // names are `90<character>000` ("Godskin Noble").
                .or_else(|| named(900_000_000 + kind(npc) * 1000).filter(|_| npc > 0))
                .map(str::to_string);
            // Someone without a bar must be a character with a row; a
            // bar without a row and without a name says nothing.
            if npc == 0 && (m.shares || name.is_none()) {
                continue;
            }
            // The same character under the same name again is no news.
            if out.iter().any(|o| o.npc == npc && o.name == name) {
                continue;
            }
            out.push(FightMember {
                name,
                npc,
                phase: m.phase,
                shares: m.shares,
            });
        }
        // Two that share a bar are two different characters (the Godskin
        // Apostle and the Godskin Noble); the boss's own kind killed with
        // it are its copies.
        let bar = out.first().map_or(0, |o| kind(o.npc));
        if !out.iter().any(|o| o.shares && kind(o.npc) != bar) {
            out.retain(|o| !o.shares);
        }
        // The phases count from 1 without gaps.
        let mut phases: Vec<u8> = out.iter().map(|o| o.phase).collect();
        phases.dedup();
        for o in &mut out {
            o.phase = phases.iter().position(|&p| p == o.phase).unwrap_or(0) as u8 + 1;
        }
        if out.len() < 2 { Vec::new() } else { out }
    }

    /// A dungeon's name and entrance, from its `WorldMapPointParam` row
    /// (`AABB00`), converted to a map like any position; without one, the
    /// point its conversion row ties to the map.
    fn dungeon(&self, id: &str) -> Dungeon {
        let block = parse_block(&format!("{id}_00_00"));
        let (area, num) = block.map_or((0, 0), |b| (b.area() as i32, b.block() as i32));
        let row = self
            .params
            .map_points
            .iter()
            .find(|r| r.id == area * 10000 + num * 100);
        let name = row
            .and_then(|r| self.names.place(r.text_id))
            .map(str::to_string)
            .unwrap_or_else(|| id.to_string());
        let global: Option<Global> = match row {
            Some(r) => self.mapper.to_global(
                BlockId::from_parts(r.block.0, r.block.1, r.block.2, 0),
                r.pos,
            ),
            None => block.and_then(|b| {
                let conv = self
                    .params
                    .convs
                    .iter()
                    .find(|c| c.src == (b.area(), b.block(), b.region()))?;
                self.mapper.to_global(b, conv.src_pos)
            }),
        };
        let at = global.and_then(|g| {
            let map = match g.grid_area {
                60 => MapName::Overworld,
                61 => MapName::Dlc,
                _ => return None,
            };
            Some((map, map_px(map, &g)?, g.y))
        });
        Dungeon {
            id: id.to_string(),
            name,
            map: at.map(|a| a.0),
            x: at.map(|a| round1(a.1[0])),
            y: at.map(|a| round1(a.1[1])),
            h: at.map(|a| round1(a.2)),
        }
    }
}

/// Builds the items from the game's map layouts, params and names.
pub fn build(
    source: &dyn Source,
    params: &GameParams,
    names: &Names,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<ItemsFile> {
    let mut b = Builder {
        params,
        names,
        mapper: params.mapper(),
        stats: Stats::default(),
        entries: BTreeMap::new(),
        order: Vec::new(),
        dungeons: BTreeMap::new(),
        bonfires: BTreeMap::new(),
        wanted: HashSet::new(),
        parts: HashMap::new(),
        started: HashSet::new(),
        unplaced: BTreeMap::new(),
        unplaced_awards: BTreeMap::new(),
        phase_a: HashSet::new(),
        texts: BTreeMap::new(),
        wanted_talks: HashSet::new(),
        talkers: HashMap::new(),
        flag_talks: HashMap::new(),
        gathered_count: 0,
        gathered_groups: HashMap::new(),
        chains: Vec::new(),
        given_at: BTreeMap::new(),
        same_flag: Vec::new(),
    };
    // The event scripts first: the rewards say which entities to keep
    // from the map layouts.
    let mut scripts = Vec::new();
    source.each_emevd(&mut |name, bytes| {
        b.stats.rewards.script_files += 1;
        match bytes.and_then(|bytes| emevd::parse(&bytes)) {
            Ok(emevd) => scripts.push(rewards::Script {
                name: name.to_string(),
                emevd,
            }),
            Err(e) => {
                b.stats.rewards.scripts_unreadable += 1;
                b.stats.left_out.push(format!("event script {name}: {e}"));
            }
        }
    })?;
    let scan = rewards::scan(&scripts);
    drop(scripts);
    for r in &scan.rewards {
        b.started.insert(r.lot);
        match &r.at {
            rewards::Where::Entity(e) => {
                b.wanted.insert(*e);
            }
            rewards::Where::BossFlags(f) => {
                b.wanted.extend(scan.bosses(f).iter().map(|x| x.0));
                let setters = f.iter().filter_map(|f| scan.flag_entities.get(f));
                b.wanted.extend(setters.flatten().map(|x| x.0));
                b.wanted.extend(r.else_at.map(|x| x.0));
            }
            rewards::Where::Nowhere => {
                let setters = r.waits.iter().filter_map(|f| scan.flag_entities.get(f));
                b.wanted.extend(setters.flatten().map(|x| x.0));
            }
        }
    }
    // The talk scripts: the shops they open, the flags they set and the
    // lots they hand out say which characters to keep from the layouts.
    let mut talks: Vec<merchants::Talk> = Vec::new();
    source.each_talk(&mut |name, bytes| {
        let left_out = &mut b.stats.left_out;
        let st = &mut b.stats.merchants;
        st.talk_binders += 1;
        let read = bytes.and_then(|bnd| Ok((binder::parse(&bnd)?, bnd)));
        let (files, bnd) = match read {
            Ok(r) => r,
            Err(e) => {
                st.talk_binders_unreadable += 1;
                left_out.push(format!("talk scripts {name}: {e}"));
                return;
            }
        };
        for f in files {
            let file = f.name.rsplit(['\\', '/']).next().unwrap_or("");
            let id = file
                .strip_prefix('t')
                .and_then(|n| n.strip_suffix(".esd"))
                .and_then(|n| n.parse::<i32>().ok());
            let Some(id) = id else { continue };
            st.talk_scripts += 1;
            match file_bytes(&bnd, &f).map(esd::parse) {
                Some(Ok(esd)) => {
                    let talk = merchants::read_talk(id, &esd);
                    if !talk.is_empty() && !talks.iter().any(|t| t.id == id) {
                        talks.push(talk);
                    }
                }
                Some(Err(e)) => {
                    st.talk_scripts_unreadable += 1;
                    left_out.push(format!("talk script {name}/{file}: {e}"));
                }
                None => {
                    st.talk_scripts_unreadable += 1;
                    left_out.push(format!("talk script {name}/{file}: past the file's end"));
                }
            }
        }
    })?;
    for t in &talks {
        b.wanted_talks.insert(t.id);
        b.started.extend(&t.lots);
        for &f in &t.sets {
            b.flag_talks.entry(f).or_default().insert(t.id);
        }
    }
    // Everyone a boss's fight can name, for their rows.
    b.wanted.extend(scan.fights.entities());
    let mut failed: Vec<String> = Vec::new();
    source.each_msb(&mut |done, total, block, bytes| {
        progress(done, total);
        b.stats.msb_files += 1;
        match bytes.and_then(|bytes| msb::parse(&bytes)) {
            Ok(m) => {
                b.started.extend(m.treasures.iter().map(|t| t.lot));
                b.block(block, &m)
            }
            Err(e) => failed.push(format!("{block}: {e}")),
        }
    })?;
    // A few unreadable files are left out; many mean the format changed.
    if failed.len() > b.stats.msb_files / 20 {
        return Err(format!(
            "{} of {} map layout files could not be read (first: {})",
            failed.len(),
            b.stats.msb_files,
            failed[0]
        ));
    }
    let failed = failed.into_iter().map(|f| format!("map layout {f}"));
    b.stats.left_out.extend(failed);
    b.stats.msb_in_two_archives = source.duplicates();
    (b.stats.msb_from_mods, b.stats.scripts_from_mods) = source.mod_file_counts();
    b.phase_a = b.entries.keys().copied().collect();
    b.rewards(&scan);
    b.talk_lots(&talks);
    b.chained_pickups();
    b.list_without_place();
    b.other_items();
    b.npc_places_unknown();
    let (merchants, shops) = b.merchants(&talks);
    drop(talks);
    let r = &mut b.stats.rewards;
    r.invocations = scan.invocations;
    r.table_mismatched = scan.mismatched.clone();
    r.calls = scan.calls.clone();
    for (flag, why) in std::mem::take(&mut b.unplaced) {
        r.unplaced_flags
            .entry(why.to_string())
            .or_default()
            .push(flag);
    }
    for e in b.entries.values_mut() {
        if params.map_piece_flags.contains(&e.flag) {
            e.source = EntrySource::MapFragment;
        }
    }
    let dungeons: Vec<Dungeon> = b.dungeons.keys().map(|d| b.dungeon(d)).collect();
    for m in &merchants {
        let home = m.places.first().and_then(|p| {
            p.map.or_else(|| {
                let d = p.dungeon.as_deref()?;
                dungeons.iter().find(|x| x.id == d).and_then(|x| x.map)
            })
        });
        let key = home.map_or("dungeons", |h| h.as_str()).to_string();
        *b.stats.merchants.by_map.entry(key).or_default() += 1;
    }
    let mut entries = Vec::new();
    for flag in std::mem::take(&mut b.order) {
        let e = b.entries.remove(&flag).expect("entry of a flag in order");
        if e.places.is_empty() {
            b.stats.unmapped_entries += 1;
            continue;
        }
        if e.items.is_empty() {
            b.stats.entries_without_items += 1;
            continue;
        }
        let mut e = e;
        e.gates = item_gates::of(&e);
        entries.push(e);
    }
    // The areas: blocks with a layout of their own whose entries lie on a
    // map (a small dungeon's lie at its entrance).
    let area_ids: BTreeSet<&str> = entries
        .iter()
        .flat_map(|e| &e.places)
        .filter(|p| p.x.is_some() && !p.block.starts_with("m60") && !p.block.starts_with("m61"))
        .map(|p| p.block.as_str())
        .collect();
    let areas: Vec<Area> = area_ids
        .into_iter()
        .filter_map(|id| {
            Some(Area {
                id: id.to_string(),
                name: b.area_name(id)?,
            })
        })
        .collect();
    let s = &mut b.stats;
    s.entries = entries.len();
    for e in &entries {
        if e.places.len() > 1 {
            s.entries_with_alternates += 1;
        }
        let in_dungeon = e.places[0].dungeon.is_some();
        let home = match (e.home(&dungeons), in_dungeon, e.has_position()) {
            (Some(m), _, false) => format!("{}_without_place", m.as_str()),
            (None, _, false) => "without_place".to_string(),
            (Some(m), false, _) => m.as_str().to_string(),
            (Some(m), true, _) => format!("{}_dungeons", m.as_str()),
            (None, _, _) => "dungeons".to_string(),
        };
        *s.by_map.entry(home).or_default() += 1;
        *s.by_kind
            .entry(format!("{:?}", e.kind).to_lowercase())
            .or_default() += 1;
        *s.by_source
            .entry(e.source.as_str().to_string())
            .or_default() += 1;
        let cats: std::collections::BTreeSet<Category> = e.items.iter().map(|i| i.cat).collect();
        for c in cats {
            *s.by_category.entry(c.as_str().to_string()).or_default() += 1;
        }
    }
    // Only the descriptions of items that stay listed; per category the
    // icon most of its items lying around have.
    let wares = shops.iter().flat_map(|s| &s.wares).map(|w| &w.item);
    let bells = merchants
        .iter()
        .flat_map(|m| &m.sells)
        .filter_map(|s| s.bell.as_ref());
    let listed: HashSet<String> = entries
        .iter()
        .flat_map(|e| &e.items)
        .chain(wares)
        .chain(bells)
        .map(|i| text_key(i.lot_category, i.id))
        .collect();
    b.texts.retain(|k, _| listed.contains(k));
    let mut icon_counts: BTreeMap<Category, BTreeMap<u32, usize>> = BTreeMap::new();
    for i in entries
        .iter()
        .flat_map(|e| &e.items)
        .filter(|i| i.icon != 0)
    {
        *icon_counts
            .entry(i.cat)
            .or_default()
            .entry(i.icon)
            .or_default() += 1;
    }
    let category_icons = icon_counts
        .into_iter()
        .filter_map(|(cat, icons)| {
            // The most common; the lowest id among equals.
            let best = icons
                .into_iter()
                .max_by_key(|&(id, n)| (n, u32::MAX - id))?;
            Some((cat, best.0))
        })
        .collect();
    Ok(ItemsFile {
        format: FORMAT,
        fingerprint: String::new(),
        build: String::new(),
        lang: String::new(),
        texts_from: String::new(),
        build_seconds: 0.0,
        categories: Category::ALL.to_vec(),
        groups: category_groups(),
        hidden_at_first: Category::ALL
            .into_iter()
            .filter(|c| c.hidden_at_first())
            .collect(),
        category_icons,
        texts: std::mem::take(&mut b.texts),
        dungeons,
        graces_inside: std::mem::take(&mut b.bonfires),
        areas,
        entries,
        gates: item_gates::table(),
        merchants,
        shops,
        stats: b.stats,
    })
}

#[cfg(test)]
mod talk_tests;
#[cfg(test)]
mod tests;
