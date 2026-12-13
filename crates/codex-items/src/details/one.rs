//! The details of one item, whatever the item list says (stage 36): the
//! page asks for an item the details file does not know (starting gear,
//! things bought or crafted, an upgraded or infused weapon) and gets the
//! same facts as an entry of `details.json`, with the item's name, texts
//! and icon id, from the game's params and texts in memory.
//!
//! A weapon's id is its row's plus the upgrade level (`2000110` is the
//! Heavy Longsword, row `2000100`, at +10); its numbers are the row's
//! times the rates of its `ReinforceParamWeapon` row
//! (`reinforceTypeId + level`), as the game's menu shows them without a
//! character's attributes ([`super::Builder`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Builder, DetailParams, ItemFacts, Skill};
use crate::category::{
    LOT_ARMOUR, LOT_ASH_OF_WAR, LOT_CUSTOM_WEAPON, LOT_GOODS, LOT_TALISMAN, LOT_WEAPON,
};
use crate::{GameParams, Names};

/// The lot item type of the page's `t`: the names the page and the
/// logbook use, or the number itself (`2`).
pub fn lot_category(t: &str) -> Option<i32> {
    match t.trim().to_ascii_lowercase().as_str() {
        "goods" | "1" => Some(LOT_GOODS),
        // Arrows and bolts are weapons.
        "weapon" | "weapons" | "right" | "left" | "2" => Some(LOT_WEAPON),
        "protector" | "armour" | "armor" | "3" => Some(LOT_ARMOUR),
        "accessory" | "talisman" | "talismans" | "4" => Some(LOT_TALISMAN),
        "gem" | "ash" | "5" => Some(LOT_ASH_OF_WAR),
        "custom" | "6" => Some(LOT_CUSTOM_WEAPON),
        _ => None,
    }
}

/// Which upgrade of its weapon an id is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WeaponUpgrade {
    /// The weapon's `EquipParamWeapon` row (the affinity's).
    pub row: i32,
    /// The plain weapon's row (the affinity's thousands cut off).
    pub base: i32,
    /// The upgrade level the id carries (0 to 25).
    pub level: u8,
    /// The highest level (25, 10, or 0 when it cannot be upgraded).
    pub max: u8,
    /// The affinity, by the hundreds of the row (0: standard, 1: heavy,
    /// ...), and its name in the game's words; `None` for a weapon that
    /// takes none (its row has no plain weapon beside it).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub affinity_id: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub affinity: Option<String>,
    /// `ReinforceParamWeapon` row used.
    pub reinforce: i32,
}

/// `GET /api/details/item`: one item's facts as an entry of
/// `details.json` (flattened), its name, texts and icon.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OneItem {
    /// The lot item type and id asked for.
    pub t: i32,
    pub id: i32,
    /// The name the game's menu shows ("Heavy Longsword +10").
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub info: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub caption: Option<String>,
    /// `iconId` (0: none).
    pub icon: u32,
    #[serde(flatten, default)]
    pub facts: Option<ItemFacts>,
    /// The skill the facts name, by its key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub skills: BTreeMap<i32, Skill>,
    /// A weapon's level and affinity.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub upgrade: Option<WeaponUpgrade>,
}

/// A weapon id's upgrade: its row, level and affinity.
pub fn weapon_upgrade(detail: &DetailParams, names: &Names, id: i32) -> Option<WeaponUpgrade> {
    let (row, w, level) = detail.weapon(id)?;
    let base = row - row.rem_euclid(10000);
    // A weapon takes affinities when its plain row has others beside it.
    let infusable = detail.weapons.contains_key(&base)
        && (row != base || detail.weapons.contains_key(&(base + 100)));
    let affinity_id = infusable.then_some((row - base) / 100);
    let affinity = affinity_id.and_then(|a| {
        let (text, english) = *super::AFFINITIES.get(usize::try_from(a).ok()?)?;
        Some(super::menu(names, text, english))
    });
    Some(WeaponUpgrade {
        row,
        base,
        level,
        max: w.max_level,
        affinity_id,
        affinity,
        reinforce: w.reinforce + level as i32,
    })
}

/// The name the game's menu shows for an item: a weapon's row's name (an
/// infused weapon has its own: "Heavy Longsword") with the upgrade level
/// `level` (0: none).
pub fn item_name(names: &Names, lot_category: i32, id: i32, level: u8) -> Option<String> {
    let name = names.item(lot_category, id)?;
    Some(if level > 0 && lot_category == LOT_WEAPON {
        format!("{name} +{level}")
    } else {
        name.to_string()
    })
}

/// One item's details, or `None` when the game knows nothing of it (no
/// name, no facts, no icon).
pub fn one(
    params: &GameParams,
    detail: &DetailParams,
    names: &Names,
    lot_category: i32,
    id: i32,
) -> Option<OneItem> {
    let mut b = Builder {
        params,
        detail,
        names,
        skills: BTreeMap::new(),
    };
    let facts = b.item(lot_category, id);
    let (name_cat, name_id) = match lot_category {
        LOT_CUSTOM_WEAPON => (LOT_WEAPON, *params.custom_weapons.get(&id)?),
        _ => (lot_category, id),
    };
    let upgrade = (name_cat == LOT_WEAPON)
        .then(|| weapon_upgrade(detail, names, name_id))
        .flatten();
    let level = upgrade.as_ref().map_or(0, |u| u.level);
    let name = item_name(names, name_cat, name_id, level);
    let text = names.text(name_cat, name_id).unwrap_or_default();
    let icon = params.icon(name_cat, name_id);
    if name.is_none() && facts.is_none() && icon == 0 {
        return None;
    }
    Some(OneItem {
        t: lot_category,
        id,
        name,
        info: text.info,
        caption: text.caption,
        icon,
        facts,
        skills: b.skills,
        upgrade,
    })
}
