//! Item categories for the page's filters, from the item's type in the lot
//! and its param row: for goods `EquipParamGoods.goodsType` and
//! `sortGroupId` (and the id, for cookbooks), for weapons
//! `EquipParamWeapon.wepType`.
//!
//! Goods types as read from the game's params with the names next to them
//! (checked against the item names): 0 normal items, 1 key
//! items, 2 crafting materials, 3 remembrances, 5 sorceries, 7 and 8 spirit
//! ashes, 9 the Flask of Wondrous Physick, 10 crystal tears, 11 containers
//! (cracked pots, perfume bottles), 12 letters, paintings and notes, 14
//! upgrade materials, 15 great runes, 16 incantations, 17 and 18 buff
//! sorceries and incantations.
//!
//! Sort groups (the inventory's order; the DLC's are 5 higher):
//! - normal items: 100 the rune items (Golden Runes, Hero's Runes), 120
//!   the multiplayer fingers, 255 the notes;
//! - key items: 10 the Great Rune of the Unborn, 30 Memory Stones and
//!   Talisman Pouches, 40/45 keys, medallions and the bosses' great runes,
//!   50 quest items, 60 tools and cookbooks, 70/75 map fragments, 80/90
//!   bell bearings, 100 scrolls and prayerbooks;
//! - upgrade materials: 10/15 Golden Seeds, Sacred Tears, Scadutree
//!   Fragments and Revered Spirit Ashes, 20 smithing stones, 30 somber
//!   smithing stones, 40 gloveworts.
//!
//! Weapon types: 65, 67 and 69 are the shields, 81, 83, 85 and 86 arrows,
//! great arrows, bolts and ballista bolts.

use serde::{Deserialize, Serialize};

/// The lot's item type (`lotItemCategory`).
pub const LOT_GOODS: i32 = 1;
pub const LOT_WEAPON: i32 = 2;
pub const LOT_ARMOUR: i32 = 3;
pub const LOT_TALISMAN: i32 = 4;
pub const LOT_ASH_OF_WAR: i32 = 5;
/// A weapon with a set upgrade and ash of war (`EquipParamCustomWeapon`).
pub const LOT_CUSTOM_WEAPON: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Weapons,
    Shields,
    Ammunition,
    Armour,
    Talismans,
    Sorceries,
    Incantations,
    AshesOfWar,
    SpiritAshes,
    /// Keys, medallions and quest items.
    KeyItems,
    /// Great runes and remembrances.
    GreatRunes,
    Cookbooks,
    BellBearings,
    /// The map fragments (the items).
    Maps,
    /// Notes, letters and paintings.
    Notes,
    /// Whetblades, scrolls, prayerbooks and other tools kept for good.
    Tools,
    /// Golden Seeds, Sacred Tears, Scadutree Fragments, Revered Spirit
    /// Ashes, Memory Stones, Talisman Pouches.
    CharacterUpgrades,
    /// Crystal tears and the Flask of Wondrous Physick.
    CrystalTears,
    SmithingStones,
    SomberStones,
    Gloveworts,
    /// Cracked pots, ritual pots, perfume bottles.
    Containers,
    CraftingMaterials,
    Consumables,
    /// Multiplayer fingers and remedies.
    Multiplayer,
    Runes,
    Other,
}

/// The groups the page folds the categories into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Equipment,
    Magic,
    Key,
    Upgrades,
    Materials,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Equipment,
        Group::Magic,
        Group::Key,
        Group::Upgrades,
        Group::Materials,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Group::Equipment => "equipment",
            Group::Magic => "magic",
            Group::Key => "key",
            Group::Upgrades => "upgrades",
            Group::Materials => "materials",
        }
    }
}

impl Category {
    /// Every category, in the order the page lists them (group by group).
    pub const ALL: [Category; 27] = [
        Category::Weapons,
        Category::Shields,
        Category::Ammunition,
        Category::Armour,
        Category::Talismans,
        Category::Sorceries,
        Category::Incantations,
        Category::AshesOfWar,
        Category::SpiritAshes,
        Category::KeyItems,
        Category::GreatRunes,
        Category::Cookbooks,
        Category::BellBearings,
        Category::Maps,
        Category::Notes,
        Category::Tools,
        Category::CharacterUpgrades,
        Category::CrystalTears,
        Category::SmithingStones,
        Category::SomberStones,
        Category::Gloveworts,
        Category::Containers,
        Category::CraftingMaterials,
        Category::Consumables,
        Category::Multiplayer,
        Category::Runes,
        Category::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Weapons => "weapons",
            Category::Shields => "shields",
            Category::Ammunition => "ammunition",
            Category::Armour => "armour",
            Category::Talismans => "talismans",
            Category::Sorceries => "sorceries",
            Category::Incantations => "incantations",
            Category::AshesOfWar => "ashes_of_war",
            Category::SpiritAshes => "spirit_ashes",
            Category::KeyItems => "key_items",
            Category::GreatRunes => "great_runes",
            Category::Cookbooks => "cookbooks",
            Category::BellBearings => "bell_bearings",
            Category::Maps => "maps",
            Category::Notes => "notes",
            Category::Tools => "tools",
            Category::CharacterUpgrades => "character_upgrades",
            Category::CrystalTears => "crystal_tears",
            Category::SmithingStones => "smithing_stones",
            Category::SomberStones => "somber_stones",
            Category::Gloveworts => "gloveworts",
            Category::Containers => "containers",
            Category::CraftingMaterials => "crafting_materials",
            Category::Consumables => "consumables",
            Category::Multiplayer => "multiplayer",
            Category::Runes => "runes",
            Category::Other => "other",
        }
    }

    pub fn parse(name: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.as_str() == name)
    }

    /// The group the page lists it in.
    pub fn group(self) -> Group {
        use Category::*;
        match self {
            Weapons | Shields | Ammunition | Armour | Talismans => Group::Equipment,
            Sorceries | Incantations | AshesOfWar | SpiritAshes => Group::Magic,
            KeyItems | GreatRunes | Cookbooks | BellBearings | Maps | Notes | Tools => Group::Key,
            CharacterUpgrades | CrystalTears | SmithingStones | SomberStones | Gloveworts
            | Containers => Group::Upgrades,
            CraftingMaterials | Consumables | Multiplayer | Runes | Other => Group::Materials,
        }
    }

    /// Bulk items, hidden on the map until the player asks for them.
    pub fn hidden_at_first(self) -> bool {
        matches!(
            self,
            Category::CraftingMaterials
                | Category::Ammunition
                | Category::Multiplayer
                | Category::Runes
        )
    }
}

/// `EquipParamGoods` fields that decide a goods item's category, and its
/// icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoodsRow {
    pub goods_type: u8,
    pub sort_group: u8,
    /// `iconId`: the item's picture in the menu atlases.
    #[serde(default)]
    pub icon: u16,
}

/// `EquipParamWeapon` fields: the icon and what kind of weapon it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponRow {
    pub icon: u16,
    pub wep_type: u16,
}

/// What decides a lot slot's category besides its type in the lot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Details {
    /// The item's id (goods: cookbooks and the bosses' great runes are
    /// told by it).
    pub id: i32,
    pub goods: Option<GoodsRow>,
    pub weapon: Option<WeaponRow>,
}

/// Cookbooks among the tools of sort group 60: goods 9300 to 9499, and
/// the DLC's 2009300 to 2009499.
fn is_cookbook(id: i32) -> bool {
    (9300..9500).contains(&(id % 1_000_000))
}

/// The category of a lot slot's item.
pub fn of(lot_category: i32, d: Details) -> Category {
    match lot_category {
        LOT_WEAPON => match d.weapon.map(|w| w.wep_type) {
            Some(65 | 67 | 69) => Category::Shields,
            Some(81 | 83 | 85 | 86) => Category::Ammunition,
            _ => Category::Weapons,
        },
        LOT_ARMOUR => Category::Armour,
        LOT_TALISMAN => Category::Talismans,
        LOT_ASH_OF_WAR => Category::AshesOfWar,
        LOT_GOODS => match d.goods {
            None => Category::Other,
            Some(g) => match g.goods_type {
                0 => match g.sort_group {
                    100 => Category::Runes,
                    120 => Category::Multiplayer,
                    255 => Category::Notes,
                    _ => Category::Consumables,
                },
                1 => match g.sort_group {
                    10 => Category::GreatRunes,
                    30 => Category::CharacterUpgrades,
                    // The great runes as the bosses drop them.
                    40 if (8148..=8153).contains(&d.id) => Category::GreatRunes,
                    60 if is_cookbook(d.id) => Category::Cookbooks,
                    60 | 100 => Category::Tools,
                    70 | 75 => Category::Maps,
                    80 | 90 => Category::BellBearings,
                    _ => Category::KeyItems,
                },
                2 => Category::CraftingMaterials,
                3 | 15 => Category::GreatRunes,
                5 | 17 => Category::Sorceries,
                16 | 18 => Category::Incantations,
                7 | 8 => Category::SpiritAshes,
                9 | 10 => Category::CrystalTears,
                11 => Category::Containers,
                12 => Category::Notes,
                14 => match g.sort_group {
                    10 | 15 => Category::CharacterUpgrades,
                    20 => Category::SmithingStones,
                    30 => Category::SomberStones,
                    40 => Category::Gloveworts,
                    _ => Category::Other,
                },
                _ => Category::Other,
            },
        },
        _ => Category::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goods(id: i32, goods_type: u8, sort_group: u8) -> Details {
        Details {
            id,
            goods: Some(GoodsRow {
                goods_type,
                sort_group,
                icon: 0,
            }),
            weapon: None,
        }
    }

    fn weapon(wep_type: u16) -> Details {
        Details {
            id: 1_000_000,
            goods: None,
            weapon: Some(WeaponRow { icon: 1, wep_type }),
        }
    }

    #[test]
    fn categories_from_type_and_params() {
        use Category::*;
        let none = Details::default();
        assert_eq!(of(LOT_ARMOUR, none), Armour);
        assert_eq!(of(LOT_TALISMAN, none), Talismans);
        assert_eq!(of(LOT_ASH_OF_WAR, none), AshesOfWar);
        // A sword, the three shield types, arrows and bolts; a weapon
        // without a row is a weapon.
        assert_eq!(of(LOT_WEAPON, weapon(3)), Weapons);
        for t in [65, 67, 69] {
            assert_eq!(of(LOT_WEAPON, weapon(t)), Shields);
        }
        for t in [81, 83, 85, 86] {
            assert_eq!(of(LOT_WEAPON, weapon(t)), Ammunition);
        }
        assert_eq!(of(LOT_WEAPON, none), Weapons);
        // Goods, with the game's ids, types and sort groups.
        for (id, goods_type, sort_group, want) in [
            (10100, 14, 20, SmithingStones),      // Smithing Stone [1]
            (10160, 14, 30, SomberStones),        // Somber Smithing Stone [1]
            (10900, 14, 40, Gloveworts),          // Grave Glovewort [1]
            (10010, 14, 10, CharacterUpgrades),   // Golden Seed
            (2010000, 14, 15, CharacterUpgrades), // Scadutree Fragment
            (10030, 1, 30, CharacterUpgrades),    // Memory Stone
            (2900, 0, 100, Runes),                // Golden Rune [1]
            (100, 0, 120, Multiplayer),           // Tarnished's Furled Finger
            (1190, 0, 20, Consumables),           // Silver-Pickled Fowl Foot
            (190, 0, 10, Consumables),            // Rune Arc
            (8700, 0, 255, Notes),                // a note
            (8000, 1, 40, KeyItems),              // Stonesword Key
            (2008004, 1, 45, KeyItems),           // Well Depths Key
            (2090, 1, 50, KeyItems),              // Deathroot
            (8148, 1, 40, GreatRunes),            // Godrick's Great Rune (dropped)
            (191, 15, 10, GreatRunes),            // Godrick's Great Rune (restored)
            (10080, 1, 10, GreatRunes),           // Great Rune of the Unborn
            (2950, 3, 110, GreatRunes),           // Remembrance of the Grafted
            (9302, 1, 60, Cookbooks),             // Nomadic Warrior's Cookbook [6]
            (2009307, 1, 60, Cookbooks),          // Igon's Cookbook [2]
            (8970, 1, 60, Tools),                 // Iron Whetblade
            (2009600, 1, 60, Tools),              // Spectral Steed Regalia
            (8850, 1, 100, Tools),                // Conspectus Scroll
            (8600, 1, 70, Maps),                  // Map: Limgrave, West
            (2008600, 1, 75, Maps),               // Map: Gravesite Plain
            (8920, 1, 80, BellBearings),          // Kalé's Bell Bearing
            (8910, 1, 90, BellBearings),          // Pidia's Bell Bearing
            (15000, 2, 10, CraftingMaterials),    // Sliver of Meat
            (2020001, 2, 25, CraftingMaterials),  // Rada Fruit
            (4021, 5, 10, Sorceries),             // Comet
            (4130, 17, 10, Sorceries),            // Terra Magica
            (6410, 16, 20, Incantations),         // Wrath of Gold
            (6330, 18, 20, Incantations),         // Barrier of Gold
            (232000, 7, 10, SpiritAshes),         // Lone Wolf Ashes
            (200000, 8, 30, SpiritAshes),         // Black Knife Tiche
            (250, 9, 10, CrystalTears),           // Flask of Wondrous Physick
            (11000, 10, 20, CrystalTears),        // Crimsonspill Crystal Tear
            (9500, 11, 30, Containers),           // Cracked Pot
            (8200, 12, 10, Notes),                // "Homing Instinct" Painting
            (1, 14, 99, Other),                   // an unknown upgrade material
            (1, 200, 0, Other),                   // an unknown goods type
        ] {
            assert_eq!(
                of(LOT_GOODS, goods(id, goods_type, sort_group)),
                want,
                "goods {id}"
            );
        }
        // Unknown goods, an unknown lot type.
        assert_eq!(of(LOT_GOODS, none), Other);
        assert_eq!(of(6, none), Other);
    }

    #[test]
    fn names_are_unique_and_snake_case() {
        let names: std::collections::BTreeSet<_> =
            Category::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(names.len(), Category::ALL.len());
        for c in Category::ALL {
            assert_eq!(
                serde_json::to_string(&c).unwrap(),
                format!("\"{}\"", c.as_str())
            );
            assert_eq!(Category::parse(c.as_str()), Some(c));
        }
        assert_eq!(Category::parse("spells"), None);
    }

    #[test]
    fn groups_keep_the_page_order_and_hide_the_bulk() {
        // The categories of a group follow each other.
        let groups: Vec<Group> = Category::ALL.iter().map(|c| c.group()).collect();
        let mut seen = groups.clone();
        seen.dedup();
        assert_eq!(seen, Group::ALL);
        for g in Group::ALL {
            assert_eq!(
                serde_json::to_string(&g).unwrap(),
                format!("\"{}\"", g.as_str())
            );
        }
        let hidden: Vec<&str> = Category::ALL
            .iter()
            .filter(|c| c.hidden_at_first())
            .map(|c| c.as_str())
            .collect();
        assert_eq!(
            hidden,
            ["ammunition", "crafting_materials", "multiplayer", "runes"]
        );
    }
}
