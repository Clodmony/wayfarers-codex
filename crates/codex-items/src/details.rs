//! What the game itself says about the listed items and bosses: the
//! numbers of its menus (attack, scaling, requirements, guard, negation,
//! costs), the skills, and a boss's health, absorptions and resistances.
//!
//! Everything comes from the running game: the DLL copies the rows it
//! needs out of the game's params ([`DetailParams`]), the texts and the
//! labels of the numbers come from the game's text files in the player's
//! language ([`Names`], with English labels where the game has none). The
//! result is `details.json` in the data folder, keyed like the item
//! list's texts; nothing of the game ships with the mod.
//!
//! Rules:
//! - a weapon's numbers are its row's at the upgrade level its id carries
//!   (`ReinforceParamWeapon`), as the game's menu shows them without a
//!   character's attributes: base attack, scaling letters, requirements;
//! - armour shows the menu's negations (`100 * (1 - rate)`), the four
//!   resistances and poise;
//! - a boss's health and resistances are its `NpcParam` row's times the
//!   rates of the row's own effects (the game scales every area's enemies
//!   with one), in the first playthrough; an absorption below zero means
//!   it takes more damage of that kind; a resistance of 999 is immunity;
//! - a boss's fight, text and picture: see [`crate::bosses`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::category::{
    LOT_ARMOUR, LOT_ASH_OF_WAR, LOT_CUSTOM_WEAPON, LOT_GOODS, LOT_TALISMAN, LOT_WEAPON,
};
use crate::{GameParams, ItemsFile, Names, Result, short_hash, text_key};

pub mod one;

/// Bumped when the file's layout or its contents' rules change.
pub const FORMAT: u32 = 2;
/// The details file in the data folder.
pub const FILE: &str = "details.json";

/// A resistance from which nothing builds up.
pub const IMMUNE: u16 = 999;
/// The skill id of a weapon without a skill.
pub const NO_SKILL: i32 = 10;

// --- params, read live from the game by the DLL ---------------------------

/// An `EquipParamWeapon` row. Attack and guard are in the menu's order:
/// physical, magic, fire, lightning, holy; scaling and requirements:
/// strength, dexterity, intelligence, faith, arcane.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WeaponStats {
    pub wep_type: u16,
    pub weight: f32,
    pub attack: [u16; 5],
    /// `throwAtkRate`: the critical value above 100.
    pub crit: i16,
    pub scaling: [f32; 5],
    pub requires: [u8; 5],
    pub guard: [f32; 5],
    pub guard_boost: i16,
    /// `swordArtsParamId`.
    pub skill: i32,
    /// `gemMountType`: 2 when an Ash of War can replace the skill.
    pub gem_mount: u8,
    /// `reinforceTypeId`: the first row of its upgrade levels.
    pub reinforce: i32,
    /// `materialSetId` (-1: cannot be upgraded).
    pub material_set: i32,
    /// The highest upgrade level (25, 10 or 0).
    pub max_level: u8,
    /// `spEffectMsgId0..2`: the passive effects' texts.
    pub effects: [i32; 3],
}

/// A `ReinforceParamWeapon` row: what an upgrade level multiplies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReinforceStats {
    pub attack: [f32; 5],
    pub scaling: [f32; 5],
    pub guard: [f32; 5],
    pub guard_boost: f32,
}

impl Default for ReinforceStats {
    fn default() -> Self {
        ReinforceStats {
            attack: [1.0; 5],
            scaling: [1.0; 5],
            guard: [1.0; 5],
            guard_boost: 1.0,
        }
    }
}

/// An `EquipParamProtector` row. `cut` are the damage rates in the menu's
/// order: physical, strike, slash, pierce, magic, fire, lightning, holy;
/// `resist`: immunity, robustness, focus, vitality.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArmourStats {
    pub weight: f32,
    pub cut: [f32; 8],
    pub resist: [u16; 4],
    /// `toughnessCorrectRate`: poise / 1000.
    pub poise: f32,
}

/// What an `EquipParamGoods` row costs and how many can be carried.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GoodsStats {
    pub fp: i16,
    pub hp: i16,
    pub max_held: i16,
    pub max_stored: i16,
    /// Used up when used.
    pub consumed: bool,
}

/// A `Magic` row (a sorcery or incantation, by its goods id). `requires`:
/// intelligence, faith, arcane.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpellStats {
    pub fp: i16,
    pub stamina: i16,
    pub slots: u8,
    pub requires: [u8; 3],
}

/// An `EquipParamGem` row: an Ash of War.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GemStats {
    pub skill: i32,
    /// `defaultWepAttr`: the affinity it gives at first.
    pub affinity: u8,
    /// `mountWepTextId`: the menu text that says what it fits on.
    pub mount_text: i32,
}

/// An `NpcParam` row. `cut` as [`ArmourStats::cut`]; `resist`: poison,
/// scarlet rot, blood loss, frost, sleep, madness.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NpcStats {
    pub hp: u32,
    pub cut: [f32; 8],
    pub resist: [u16; 6],
    /// The row's effects (`spEffectID*`) that scale it: keys of
    /// [`DetailParams::scales`].
    pub effects: Vec<i32>,
}

/// An `SpEffectParam` row that scales an enemy: its health and its
/// resistances (in [`NpcStats::resist`]'s order).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScaleStats {
    pub hp: f32,
    pub resist: [f32; 6],
}

/// What the details need from the game's params.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DetailParams {
    pub weapons: BTreeMap<i32, WeaponStats>,
    pub reinforce: BTreeMap<i32, ReinforceStats>,
    pub armour: BTreeMap<i32, ArmourStats>,
    /// `EquipParamAccessory.weight`.
    pub talismans: BTreeMap<i32, f32>,
    pub goods: BTreeMap<i32, GoodsStats>,
    pub spells: BTreeMap<i32, SpellStats>,
    pub gems: BTreeMap<i32, GemStats>,
    /// `SwordArtsParam`: a skill's FP cost (`useMagicPoint_L2`, `_R1`,
    /// `_R2`; below zero: none).
    pub skills: BTreeMap<i32, [i16; 3]>,
    /// `EquipMtrlSetParam`: the goods a row asks for, with their numbers.
    pub materials: BTreeMap<i32, Vec<(i32, u8)>>,
    /// `ShopLineupParam_Recipe`: (goods made, material set).
    pub recipes: Vec<(i32, i32)>,
    pub npcs: BTreeMap<i32, NpcStats>,
    pub scales: BTreeMap<i32, ScaleStats>,
}

impl DetailParams {
    pub fn hash(&self) -> String {
        short_hash(&serde_json::to_string(self).unwrap_or_default())
    }

    pub fn is_complete(&self) -> bool {
        !self.weapons.is_empty() && !self.armour.is_empty() && !self.npcs.is_empty()
    }

    /// A weapon's row and the upgrade level the id carries: lot ids are
    /// the base weapon's plus the affinity (hundreds) plus the level.
    pub fn weapon(&self, id: i32) -> Option<(i32, &WeaponStats, u8)> {
        if let Some(w) = self.weapons.get(&id) {
            return Some((id, w, 0));
        }
        let level = id.rem_euclid(100);
        if let Some(w) = self.weapons.get(&(id - level)) {
            return Some((id - level, w, level as u8));
        }
        let base = id - id.rem_euclid(10000);
        self.weapons.get(&base).map(|w| (base, w, 0))
    }
}

// --- the numbers as the menu shows them -----------------------------------------

/// The letter of a scaling value, as the game's menu shows it ("" for
/// none).
pub fn scaling_letter(value: f32) -> &'static str {
    match value {
        v if v >= 175.0 => "S",
        v if v >= 140.0 => "A",
        v if v >= 90.0 => "B",
        v if v >= 60.0 => "C",
        v if v >= 25.0 => "D",
        v if v > 0.0 => "E",
        _ => "",
    }
}

/// A damage rate as the menu's negation: 0.956 is 4.4, 1.1 is -10.
pub fn negation(rate: f32) -> f32 {
    ((1.0 - rate) * 1000.0).round() / 10.0
}

/// An enemy's health and resistances with its own effects' rates applied,
/// as the game does when it puts the enemy into the world.
pub fn scaled(npc: &NpcStats, scales: &BTreeMap<i32, ScaleStats>) -> (u32, [Option<u32>; 6]) {
    let mut hp = npc.hp as f32;
    let mut rates = [1.0f32; 6];
    for s in npc.effects.iter().filter_map(|e| scales.get(e)) {
        hp *= s.hp;
        for (r, m) in rates.iter_mut().zip(s.resist) {
            *r *= m;
        }
    }
    let mut resist = [None; 6];
    for k in 0..6 {
        if npc.resist[k] < IMMUNE {
            resist[k] = Some((npc.resist[k] as f32 * rates[k]) as u32);
        }
    }
    (hp as u32, resist)
}

/// The menu text ids of the weapon types (`wepType`), with the English
/// name for a game without that text.
const WEAPON_TYPES: [(u16, i32, &str); 46] = [
    (1, 60010, "Dagger"),
    (3, 60015, "Straight Sword"),
    (5, 60020, "Greatsword"),
    (7, 60025, "Colossal Sword"),
    (9, 60030, "Curved Sword"),
    (11, 60035, "Curved Greatsword"),
    (13, 60040, "Katana"),
    (14, 60043, "Twinblade"),
    (15, 60045, "Thrusting Sword"),
    (16, 60046, "Heavy Thrusting Sword"),
    (17, 60050, "Axe"),
    (19, 60055, "Greataxe"),
    (21, 60060, "Hammer"),
    (23, 60065, "Great Hammer"),
    (24, 60067, "Flail"),
    (25, 60070, "Spear"),
    (28, 60077, "Great Spear"),
    (29, 60080, "Halberd"),
    (31, 60085, "Reaper"),
    (35, 60090, "Fist"),
    (37, 60100, "Claw"),
    (39, 60155, "Whip"),
    (41, 60102, "Colossal Weapon"),
    (50, 60104, "Light Bow"),
    (51, 60105, "Bow"),
    (53, 60110, "Greatbow"),
    (55, 60115, "Crossbow"),
    (56, 60117, "Ballista"),
    (57, 60120, "Glintstone Staff"),
    (61, 60130, "Sacred Seal"),
    (65, 60140, "Small Shield"),
    (67, 60145, "Medium Shield"),
    (69, 60150, "Greatshield"),
    (81, 60160, "Arrow"),
    (83, 60165, "Greatarrow"),
    (85, 60170, "Bolt"),
    (86, 60171, "Greatbolt"),
    (87, 60175, "Torch"),
    (88, 60180, "Hand-to-Hand"),
    (89, 60181, "Perfume Bottle"),
    (90, 60182, "Thrusting Shield"),
    (91, 60183, "Throwing Blade"),
    (92, 60184, "Backhand Blade"),
    (93, 60185, "Light Greatsword"),
    (94, 60186, "Great Katana"),
    (95, 60187, "Beast Claw"),
];

/// The menu text ids of the affinities, by the hundreds of a weapon's id
/// (and `defaultWepAttr`).
const AFFINITIES: [(i32, &str); 13] = [
    (62000, "Standard"),
    (62001, "Heavy"),
    (62002, "Keen"),
    (62003, "Quality"),
    (62004, "Fire"),
    (62005, "Flame Art"),
    (62006, "Lightning"),
    (62007, "Sacred"),
    (62008, "Magic"),
    (62010, "Cold"),
    (62011, "Poison"),
    (62012, "Blood"),
    (62009, "Occult"),
];

/// The labels the page shows next to the numbers: key, the game's menu
/// text, and English for a game without it.
pub const LABELS: [(&str, i32, &str); 45] = [
    ("weight", 11351, "Weight"),
    ("type", 11001, "Armament Type"),
    ("spell_type", 11002, "Spell Type"),
    ("affinity", 11003, "Attack Affinity"),
    ("skill", 11006, "Skill"),
    ("attack", 20000, "Attack Power"),
    ("guard", 20001, "Guarded Damage Negation"),
    ("requires", 20002, "Attributes Required"),
    ("scaling", 20003, "Attribute Scaling"),
    ("passive", 20004, "Passive Effects"),
    ("effect", 20006, "Item Effect"),
    ("negation", 20012, "Damage Negation"),
    ("resistance", 20017, "Resistance"),
    ("physical", 11010, "Physical"),
    ("magic", 11011, "Magic"),
    ("fire", 11012, "Fire"),
    ("lightning", 11013, "Lightning"),
    ("holy", 11014, "Holy"),
    ("strike", 11181, "VS Strike"),
    ("slash", 11182, "VS Slash"),
    ("pierce", 11183, "VS Pierce"),
    ("critical", 11030, "Critical"),
    ("guard_boost", 11031, "Guard Boost"),
    ("fp_cost", 11034, "FP Cost"),
    ("hp_cost", 11043, "HP Cost"),
    ("slots", 11040, "Slots Used"),
    ("str", 11300, "Str"),
    ("dex", 11301, "Dex"),
    ("int", 11302, "Int"),
    ("fai", 11303, "Fai"),
    ("arc", 11304, "Arc"),
    ("immunity", 11190, "Immunity"),
    ("robustness", 11191, "Robustness"),
    ("focus", 11192, "Focus"),
    ("vitality", 11193, "Vitality"),
    ("poise", 11200, "Poise"),
    ("held", 11004, "No. Held"),
    ("stored", 11005, "Stored"),
    ("consumable", 11330, "Consumable"),
    ("reusable", 11331, "Reusable"),
    ("item_type", 11360, "Item Type"),
    ("hp", 10500, "HP"),
    ("stamina", 10502, "Stamina"),
    ("sorcery", 61000, "Sorcery"),
    ("incantation", 61002, "Incantation"),
];

/// A label in the game's words.
fn label(names: &Names, key: &str) -> String {
    LABELS
        .iter()
        .find(|l| l.0 == key)
        .map_or_else(|| key.to_string(), |l| menu(names, l.1, l.2))
}

fn menu(names: &Names, id: i32, english: &str) -> String {
    names
        .menu(id)
        .map(|t| t.replace('\n', " "))
        .unwrap_or_else(|| english.to_string())
}

// --- the file -------------------------------------------------------------------

/// A weapon's way up: the first material the game asks for and the
/// highest level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Upgrade {
    /// The material's name ("Smithing Stone [1]").
    pub mat: String,
    pub max: u8,
}

/// What the game's menus say about one item. Only what applies to the
/// item is set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemFacts {
    /// `weapon`, `armour`, `talisman`, `spell`, `spirit`, `ash`, `goods`.
    #[serde(rename = "k")]
    pub kind: String,
    /// The weapon's or spell's type, in the game's words.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none", default)]
    pub type_name: Option<String>,
    /// The upgrade level the item comes with.
    #[serde(skip_serializing_if = "is_zero", default)]
    pub level: u8,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub wgt: Option<f32>,
    /// Attack: physical, magic, fire, lightning, holy.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub atk: Option<[u16; 5]>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub crit: Option<i16>,
    /// Scaling letters: strength, dexterity, intelligence, faith, arcane.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub scl: Option<[String; 5]>,
    /// Requirements, in the same order.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub req: Option<[u8; 5]>,
    /// Guarded damage negation, in the attack's order.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub grd: Option<[f32; 5]>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub boost: Option<i16>,
    /// The skill: a key of [`DetailsFile::skills`].
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub skill: Option<i32>,
    /// The skill cannot be replaced by an Ash of War.
    #[serde(skip_serializing_if = "is_false", default)]
    pub skill_fixed: bool,
    /// The affinity the item comes with.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub aff: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub up: Option<Upgrade>,
    /// Passive effects, in the game's words.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub fx: Vec<String>,
    /// Damage negation: physical, strike, slash, pierce, magic, fire,
    /// lightning, holy.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub neg: Option<[f32; 8]>,
    /// Immunity, robustness, focus, vitality.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub res: Option<[u16; 4]>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub poise: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub fp: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub hp: Option<i16>,
    /// Stamina a spell takes.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub st: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub slots: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub held: Option<i16>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub stored: Option<i16>,
    /// Used up when used (true) or kept (false); for things that are used.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub consumed: Option<bool>,
    /// What an Ash of War fits on, in the game's words.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub on: Option<String>,
    /// The game's second line about a thing (where a material is found).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub note: Option<String>,
    /// What a material is crafted into.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub crafts: Vec<String>,
    /// What a craftable thing is made from, with the numbers.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub from: Vec<(String, u8)>,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// A weapon's skill.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    /// The game's text about it.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub text: Option<String>,
    /// FP for the skill itself and for its two follow-up attacks (none
    /// where the game has none).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub fp: Option<[Option<i16>; 3]>,
}

/// What the game's params say about a boss.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BossFacts {
    /// Its `NpcParam` row.
    pub npc: i32,
    /// Health in the first playthrough.
    pub hp: u32,
    /// Absorption in percent: physical, strike, slash, pierce, magic,
    /// fire, lightning, holy. Below zero: it takes more.
    pub neg: [f32; 8],
    /// Resistances: poison, scarlet rot, blood loss, frost, sleep,
    /// madness; `null` is immune.
    pub res: [Option<u32>; 6],
    /// The item whose description tells of the boss: a key of the item
    /// list's texts.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub about: Option<String>,
    /// The item the text is from, by name, and how it tells of the boss:
    /// `remembrance`, `reward` (a reward that names it), `ashes` (its
    /// spirit ashes), `named` (an item named after it) or `mention`.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub how: String,
    /// The text itself, when the item is not in the item list.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub text: Option<String>,
    /// The icon the page shows for the boss, what it is the icon of
    /// (`remembrance`, `reward`, `ashes`, `named`) and the item's name.
    #[serde(skip_serializing_if = "is_zero32", default)]
    pub pic: u32,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub pic_of: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub pic_name: Option<String>,
    /// The fight, when it has more than the one above: every health bar
    /// in the order the game shows it.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub fight: Vec<MemberFacts>,
}

/// One health bar of a boss's fight (or a character that shares one).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MemberFacts {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub name: Option<String>,
    pub npc: i32,
    /// As [`BossFacts`]' numbers.
    pub hp: u32,
    pub neg: [f32; 8],
    pub res: [Option<u32>; 6],
    /// 1 for those the fight starts with, 2 for the next shown, ...
    pub ph: u8,
    /// Shares the fight's health bar: its health is not its own.
    #[serde(skip_serializing_if = "is_false", default)]
    pub shares: bool,
    /// The same character as one before (a new name on the same row), or
    /// no row: the numbers say nothing new.
    #[serde(skip_serializing_if = "is_false", default)]
    pub same: bool,
}

fn is_zero32(v: &u32) -> bool {
    *v == 0
}

/// What the build found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    /// Items with facts, by kind.
    pub by_kind: BTreeMap<String, usize>,
    /// Listed items the params say nothing about.
    pub without_facts: usize,
    pub skills: usize,
    /// Labels in the game's own words (the rest are English).
    pub labels_from_game: usize,
    pub bosses: usize,
    /// Boss rewards whose boss has no `NpcParam` row in the layouts.
    pub bosses_without_row: usize,
    /// The bosses with a text of the game's own, and those without.
    pub bosses_with_text: Vec<String>,
    pub bosses_without_text: Vec<String>,
    /// Bosses with a text, by how it tells of them, and boss entries by
    /// what their picture is of.
    #[serde(default)]
    pub texts_by: BTreeMap<String, usize>,
    #[serde(default)]
    pub pictures_by: BTreeMap<String, usize>,
    /// Bosses whose fight has more than one health bar or member
    /// ("name: how many").
    #[serde(default)]
    pub fights: Vec<String>,
}

/// `details.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DetailsFile {
    pub format: u32,
    pub fingerprint: String,
    /// Short id of the build, for the page's cache.
    pub build: String,
    pub lang: String,
    /// The labels of the numbers, by [`LABELS`]' keys.
    pub labels: BTreeMap<String, String>,
    pub skills: BTreeMap<i32, Skill>,
    /// By the item list's text key (`<lot item type>:<id>`).
    pub items: BTreeMap<String, ItemFacts>,
    /// By the flag of a boss's reward.
    pub bosses: BTreeMap<u32, BossFacts>,
    pub stats: Stats,
}

// --- the build ------------------------------------------------------------------

/// The game's placeholders (`<?bleedATKpwr?>`) stand for numbers the menu
/// fills in for a character: they are left out.
fn without_placeholders(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find("<?") {
        out.push_str(&rest[..a]);
        match rest[a..].find("?>") {
            Some(b) => rest = &rest[a + b + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out.replace("()", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

struct Builder<'a> {
    params: &'a GameParams,
    detail: &'a DetailParams,
    names: &'a Names,
    skills: BTreeMap<i32, Skill>,
}

impl Builder<'_> {
    fn affinity(&self, index: i32) -> Option<String> {
        let (id, english) = *AFFINITIES.get(usize::try_from(index).ok()?)?;
        Some(menu(self.names, id, english))
    }

    /// Notes the skill (once) and gives its key.
    fn skill(&mut self, id: i32) -> Option<i32> {
        if id <= 0 {
            return None;
        }
        if !self.skills.contains_key(&id) {
            let name = self.names.arts.get(&id)?.clone();
            // The text starts with the name again ("Skill: Square Off").
            let text = self
                .names
                .arts_captions
                .get(&id)
                .map(|t| match t.split_once("\n\n") {
                    Some((first, rest)) if first.contains(&name) => rest.to_string(),
                    _ => t.clone(),
                });
            let fp = self
                .detail
                .skills
                .get(&id)
                .map(|f| f.map(|v| (v >= 0).then_some(v)))
                .filter(|f| f.iter().any(|v| v.is_some_and(|v| v > 0)));
            self.skills.insert(id, Skill { name, text, fp });
        }
        Some(id)
    }

    fn weapon(&mut self, id: i32) -> Option<ItemFacts> {
        let (row_id, w, level) = self.detail.weapon(id)?;
        let w = w.clone();
        let up = self
            .detail
            .reinforce
            .get(&(w.reinforce + level as i32))
            .cloned()
            .unwrap_or_default();
        let has = |v: &[bool]| v.iter().any(|&b| b);
        let attack: [u16; 5] = std::array::from_fn(|k| (w.attack[k] as f32 * up.attack[k]) as u16);
        let scaling: [String; 5] =
            std::array::from_fn(|k| scaling_letter(w.scaling[k] * up.scaling[k]).to_string());
        let guard: [f32; 5] =
            std::array::from_fn(|k| (w.guard[k] * up.guard[k] * 10.0).round() / 10.0);
        // The hundreds of the id are the affinity, when the plain weapon
        // has a row of its own too.
        let base = row_id - row_id.rem_euclid(10000);
        let affinity = (row_id - base) / 100;
        let aff = (affinity > 0 && self.detail.weapons.contains_key(&base))
            .then(|| self.affinity(affinity))
            .flatten();
        let mat = (w.material_set >= 0 && w.max_level > 0)
            .then(|| self.detail.materials.get(&(w.material_set + 1)))
            .flatten()
            .and_then(|m| m.first())
            .and_then(|(goods, _)| self.names.item(LOT_GOODS, *goods));
        let type_name = WEAPON_TYPES
            .iter()
            .find(|t| t.0 == w.wep_type)
            .map(|t| menu(self.names, t.1, t.2));
        let skill = self.skill(w.skill);
        Some(ItemFacts {
            kind: "weapon".into(),
            type_name,
            level,
            wgt: Some(w.weight),
            atk: has(&attack.map(|a| a > 0)).then_some(attack),
            crit: has(&attack.map(|a| a > 0)).then_some(100 + w.crit),
            scl: has(&scaling.clone().map(|s| !s.is_empty())).then_some(scaling),
            req: has(&w.requires.map(|r| r > 0)).then_some(w.requires),
            grd: has(&guard.map(|g| g > 0.0)).then_some(guard),
            boost: (w.guard_boost > 0).then_some((w.guard_boost as f32 * up.guard_boost) as i16),
            skill,
            skill_fixed: skill.is_some() && w.skill != NO_SKILL && w.gem_mount != 2,
            aff,
            up: mat.map(|mat| Upgrade {
                mat: mat.to_string(),
                max: w.max_level,
            }),
            fx: w
                .effects
                .iter()
                .filter_map(|e| self.names.weapon_effects.get(e))
                .map(|t| without_placeholders(t))
                .filter(|t| !t.is_empty())
                .collect(),
            ..Default::default()
        })
    }

    fn armour(&self, id: i32) -> Option<ItemFacts> {
        let a = self.detail.armour.get(&id)?;
        Some(ItemFacts {
            kind: "armour".into(),
            wgt: Some(a.weight),
            neg: Some(a.cut.map(negation)),
            res: Some(a.resist),
            poise: Some((a.poise * 1000.0).round() as u16),
            ..Default::default()
        })
    }

    fn goods(&self, id: i32) -> Option<ItemFacts> {
        let goods_type = self.params.goods.get(&id).map(|g| g.goods_type);
        let g = self.detail.goods.get(&id);
        let positive = |v: i16| (v > 0).then_some(v);
        let note = self.names.goods_effects.get(&id).cloned();
        if let (Some(5 | 16 | 17 | 18), Some(s)) = (goods_type, self.detail.spells.get(&id)) {
            let kind = match goods_type {
                Some(5 | 17) => "sorcery",
                _ => "incantation",
            };
            return Some(ItemFacts {
                kind: "spell".into(),
                type_name: Some(label(self.names, kind)),
                fp: Some(s.fp),
                st: positive(s.stamina),
                slots: Some(s.slots),
                req: Some([0, 0, s.requires[0], s.requires[1], s.requires[2]]),
                ..Default::default()
            });
        }
        let g = g?;
        if let Some(7 | 8) = goods_type {
            return Some(ItemFacts {
                kind: "spirit".into(),
                fp: positive(g.fp),
                hp: positive(g.hp),
                ..Default::default()
            });
        }
        // What it is crafted into, and from.
        let sets_with: BTreeSet<i32> = self
            .detail
            .materials
            .iter()
            .filter(|(_, m)| m.iter().any(|(goods, _)| *goods == id))
            .map(|(set, _)| *set)
            .collect();
        let mut crafts: Vec<String> = Vec::new();
        for (made, set) in &self.detail.recipes {
            if sets_with.contains(set)
                && let Some(name) = self.names.item(LOT_GOODS, *made)
                && !crafts.iter().any(|c| c == name)
            {
                crafts.push(name.to_string());
            }
        }
        let from: Vec<(String, u8)> = self
            .detail
            .recipes
            .iter()
            .find(|(made, _)| *made == id)
            .and_then(|(_, set)| self.detail.materials.get(set))
            .map(|m| {
                m.iter()
                    .filter_map(|(goods, n)| {
                        Some((self.names.item(LOT_GOODS, *goods)?.to_string(), *n))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(ItemFacts {
            kind: "goods".into(),
            fp: positive(g.fp),
            hp: positive(g.hp),
            held: positive(g.max_held),
            stored: positive(g.max_stored),
            // Only things that are used say whether they are used up.
            consumed: (goods_type == Some(0)).then_some(g.consumed),
            note,
            crafts,
            from,
            ..Default::default()
        })
    }

    fn ash(&mut self, id: i32) -> Option<ItemFacts> {
        let g = self.detail.gems.get(&id)?.clone();
        Some(ItemFacts {
            kind: "ash".into(),
            skill: self.skill(g.skill),
            aff: self.affinity(g.affinity as i32),
            on: self.names.menu(g.mount_text).map(|t| t.replace('\n', " ")),
            ..Default::default()
        })
    }

    fn item(&mut self, lot_category: i32, id: i32) -> Option<ItemFacts> {
        match lot_category {
            LOT_WEAPON => self.weapon(id),
            // A weapon with a set upgrade and Ash of War: its base weapon's
            // numbers.
            LOT_CUSTOM_WEAPON => {
                let base = *self.params.custom_weapons.get(&id)?;
                self.weapon(base)
            }
            LOT_ARMOUR => self.armour(id),
            LOT_TALISMAN => self.detail.talismans.get(&id).map(|&w| ItemFacts {
                kind: "talisman".into(),
                wgt: Some(w),
                ..Default::default()
            }),
            LOT_GOODS => self.goods(id),
            LOT_ASH_OF_WAR => self.ash(id),
            _ => None,
        }
    }
}

/// Builds the details of the listed items and bosses.
pub fn build(
    params: &GameParams,
    detail: &DetailParams,
    names: &Names,
    items: &ItemsFile,
) -> DetailsFile {
    let mut stats = Stats::default();
    let mut b = Builder {
        params,
        detail,
        names,
        skills: BTreeMap::new(),
    };
    let mut out = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for item in items.items() {
        if !seen.insert((item.lot_category, item.id)) {
            continue;
        }
        match b.item(item.lot_category, item.id) {
            Some(f) => {
                *stats.by_kind.entry(f.kind.clone()).or_default() += 1;
                out.insert(text_key(item.lot_category, item.id), f);
            }
            None => stats.without_facts += 1,
        }
    }
    // Bosses: every reward's flag leads to the boss's numbers, its
    // fight, its text and its picture.
    let bosses = crate::bosses::build(params, detail, names, items, &mut stats);
    stats.skills = b.skills.len();
    let labels: BTreeMap<String, String> = LABELS
        .iter()
        .map(|(key, id, english)| {
            stats.labels_from_game += usize::from(names.menu(*id).is_some());
            (key.to_string(), menu(names, *id, english))
        })
        .collect();
    DetailsFile {
        format: FORMAT,
        fingerprint: String::new(),
        build: String::new(),
        lang: String::new(),
        labels,
        skills: b.skills,
        items: out,
        bosses,
        stats,
    }
}

/// Identifies what a build is made from: the item list it stands on (the
/// game's files, version, params and language) and the details' rows.
pub fn fingerprint(items: &ItemsFile, detail: &DetailParams) -> String {
    format!("d{FORMAT}_{}_{}", items.fingerprint, detail.hash())
}

/// The details file in `data_dir` if it was built from these.
pub fn load_ready(data_dir: &Path, fingerprint: &str) -> Option<DetailsFile> {
    let text = std::fs::read_to_string(data_dir.join(FILE)).ok()?;
    let f: DetailsFile = serde_json::from_str(&text).ok()?;
    (f.format == FORMAT && f.fingerprint == fingerprint).then_some(f)
}

/// What [`ensure`] did.
pub struct Ready {
    pub file: DetailsFile,
    pub path: PathBuf,
    pub built: bool,
}

/// Makes sure `details.json` in `data_dir` is built from this item list
/// and these rows, building it if not; `names` is asked for only then.
pub fn ensure(
    data_dir: &Path,
    params: &GameParams,
    detail: &DetailParams,
    items: &ItemsFile,
    names: &dyn Fn() -> Result<Names>,
) -> Result<Ready> {
    if !detail.is_complete() {
        return Err("the game's item and enemy rows were not read".into());
    }
    let fp = fingerprint(items, detail);
    let path = data_dir.join(FILE);
    if let Some(file) = load_ready(data_dir, &fp) {
        return Ok(Ready {
            file,
            path,
            built: false,
        });
    }
    let mut file = build(params, detail, &names()?, items);
    file.build = short_hash(&fp);
    file.fingerprint = fp;
    file.lang = items.lang.clone();
    std::fs::create_dir_all(data_dir).map_err(|e| format!("{}: {e}", data_dir.display()))?;
    let json = serde_json::to_string(&file).map_err(|e| e.to_string())?;
    let partial = data_dir.join(format!("{FILE}.partial"));
    std::fs::write(&partial, json).map_err(|e| format!("write {}: {e}", partial.display()))?;
    std::fs::rename(&partial, &path).map_err(|e| format!("rename {FILE}: {e}"))?;
    Ok(Ready {
        file,
        path,
        built: true,
    })
}

#[cfg(test)]
mod tests;
