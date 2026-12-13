//! The details of the items and bosses in the game: copies the rows the
//! game's menus show (weapons, armour, talismans, goods, spells, Ashes of
//! War, skills, upgrade materials, recipes) and the bosses' rows out of
//! the game's params, and builds `details.json` after the item list (in
//! the map thread).
//!
//! Nothing here can stop the game: the copy runs in the frame task under
//! its `catch_unwind`, the build under its own in the map thread, behind
//! the version gate like the item list (no item list, no details); a
//! failure only leaves the page's popups without the numbers.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use codex_core::server::Hub;
use codex_items::details::{
    ArmourStats, DetailParams, GemStats, GoodsStats, NpcStats, ReinforceStats, ScaleStats,
    SpellStats, WeaponStats,
};
use codex_items::{GameParams, ItemsFile};
use eldenring::cs::{
    EquipMtrlSetParam, EquipParamAccessory, EquipParamGem, EquipParamGoods, EquipParamProtector,
    EquipParamWeapon, Magic, NpcParam, ReinforceParamWeapon, ShopLineupParam_Recipe,
    SoloParamRepository, SpEffectParam, SwordArtsParam,
};
use eldenring::param::{
    EQUIP_MTRL_SET_PARAM_ST, EQUIP_PARAM_GOODS_ST, EQUIP_PARAM_PROTECTOR_ST, EQUIP_PARAM_WEAPON_ST,
    MAGIC_PARAM_ST, NPC_PARAM_ST, REINFORCE_PARAM_WEAPON_ST, SP_EFFECT_PARAM_ST,
};
use fromsoftware_shared::FromStatic;

use crate::game::log;

/// The details' rows, copied by the frame task.
pub static PARAMS: OnceLock<DetailParams> = OnceLock::new();

/// `materialCate` of a material that is a goods item.
const MATERIAL_GOODS: u8 = 4;
/// `equipType` of a recipe that makes a goods item.
const RECIPE_GOODS: u8 = 3;

pub fn weapon_row(r: &EQUIP_PARAM_WEAPON_ST) -> WeaponStats {
    WeaponStats {
        wep_type: r.wep_type(),
        weight: r.weight(),
        attack: [
            r.attack_base_physics(),
            r.attack_base_magic(),
            r.attack_base_fire(),
            r.attack_base_thunder(),
            r.attack_base_dark(),
        ],
        crit: r.throw_atk_rate(),
        scaling: [
            r.correct_strength(),
            r.correct_agility(),
            r.correct_magic(),
            r.correct_faith(),
            r.correct_luck(),
        ],
        requires: [
            r.proper_strength(),
            r.proper_agility(),
            r.proper_magic(),
            r.proper_faith(),
            r.proper_luck(),
        ],
        guard: [
            r.phys_guard_cut_rate(),
            r.mag_guard_cut_rate(),
            r.fire_guard_cut_rate(),
            r.thun_guard_cut_rate(),
            r.dark_guard_cut_rate(),
        ],
        guard_boost: r.stamina_guard_def(),
        skill: r.sword_arts_param_id(),
        gem_mount: r.gem_mount_type(),
        reinforce: r.reinforce_type_id() as i32,
        material_set: r.material_set_id(),
        // The row names its weapon at every level it can reach.
        max_level: if r.origin_equip_wep25() > 0 {
            25
        } else if r.origin_equip_wep10() > 0 {
            10
        } else {
            0
        },
        effects: [
            r.sp_effect_msg_id0(),
            r.sp_effect_msg_id1(),
            r.sp_effect_msg_id2(),
        ],
    }
}

pub fn reinforce_row(r: &REINFORCE_PARAM_WEAPON_ST) -> ReinforceStats {
    ReinforceStats {
        attack: [
            r.physics_atk_rate(),
            r.magic_atk_rate(),
            r.fire_atk_rate(),
            r.thunder_atk_rate(),
            r.dark_atk_rate(),
        ],
        scaling: [
            r.correct_strength_rate(),
            r.correct_agility_rate(),
            r.correct_magic_rate(),
            r.correct_faith_rate(),
            r.correct_luck_rate(),
        ],
        guard: [
            r.physics_guard_cut_rate(),
            r.magic_guard_cut_rate(),
            r.fire_guard_cut_rate(),
            r.thunder_guard_cut_rate(),
            r.dark_guard_cut_rate(),
        ],
        guard_boost: r.stamina_guard_def_rate(),
    }
}

pub fn armour_row(r: &EQUIP_PARAM_PROTECTOR_ST) -> ArmourStats {
    ArmourStats {
        weight: r.weight(),
        // The menu's order: physical, strike, slash, pierce, then the rest.
        cut: [
            r.neutral_damage_cut_rate(),
            r.blow_damage_cut_rate(),
            r.slash_damage_cut_rate(),
            r.thrust_damage_cut_rate(),
            r.magic_damage_cut_rate(),
            r.fire_damage_cut_rate(),
            r.thunder_damage_cut_rate(),
            r.dark_damage_cut_rate(),
        ],
        resist: [
            r.resist_poison(),
            r.resist_blood(),
            r.resist_sleep(),
            r.resist_curse(),
        ],
        poise: r.toughness_correct_rate(),
    }
}

pub fn goods_row(r: &EQUIP_PARAM_GOODS_ST) -> GoodsStats {
    GoodsStats {
        fp: r.consume_mp(),
        hp: r.consume_hp(),
        max_held: r.max_num(),
        max_stored: r.max_repository_num(),
        consumed: r.is_consume(),
    }
}

pub fn spell_row(r: &MAGIC_PARAM_ST) -> SpellStats {
    SpellStats {
        fp: r.mp(),
        stamina: r.stamina(),
        slots: r.slot_length(),
        requires: [
            r.requirement_intellect(),
            r.requirement_faith(),
            r.requirement_luck(),
        ],
    }
}

/// The goods a material set asks for.
pub fn material_row(r: &EQUIP_MTRL_SET_PARAM_ST) -> Vec<(i32, u8)> {
    [
        (r.material_id01(), r.item_num01(), r.material_cate01()),
        (r.material_id02(), r.item_num02(), r.material_cate02()),
        (r.material_id03(), r.item_num03(), r.material_cate03()),
        (r.material_id04(), r.item_num04(), r.material_cate04()),
        (r.material_id05(), r.item_num05(), r.material_cate05()),
        (r.material_id06(), r.item_num06(), r.material_cate06()),
    ]
    .into_iter()
    .filter(|&(id, n, cate)| id > 0 && n > 0 && cate == MATERIAL_GOODS)
    .map(|(id, n, _)| (id, n as u8))
    .collect()
}

fn npc_effects(r: &NPC_PARAM_ST) -> [i32; 32] {
    [
        r.sp_effect_id0(),
        r.sp_effect_id1(),
        r.sp_effect_id2(),
        r.sp_effect_id3(),
        r.sp_effect_id4(),
        r.sp_effect_id5(),
        r.sp_effect_id6(),
        r.sp_effect_id7(),
        r.sp_effect_id8(),
        r.sp_effect_id9(),
        r.sp_effect_id10(),
        r.sp_effect_id11(),
        r.sp_effect_id12(),
        r.sp_effect_id13(),
        r.sp_effect_id14(),
        r.sp_effect_id15(),
        r.sp_effect_id16(),
        r.sp_effect_id17(),
        r.sp_effect_id18(),
        r.sp_effect_id19(),
        r.sp_effect_id20(),
        r.sp_effect_id21(),
        r.sp_effect_id22(),
        r.sp_effect_id23(),
        r.sp_effect_id24(),
        r.sp_effect_id25(),
        r.sp_effect_id26(),
        r.sp_effect_id27(),
        r.sp_effect_id28(),
        r.sp_effect_id29(),
        r.sp_effect_id30(),
        r.sp_effect_id31(),
    ]
}

/// An enemy's row; `effects` keeps every effect id for now ([`snapshot`]
/// drops those that scale nothing).
pub fn npc_row(r: &NPC_PARAM_ST) -> NpcStats {
    NpcStats {
        hp: r.hp(),
        cut: [
            r.neutral_damage_cut_rate(),
            r.blow_damage_cut_rate(),
            r.slash_damage_cut_rate(),
            r.thrust_damage_cut_rate(),
            r.magic_damage_cut_rate(),
            r.fire_damage_cut_rate(),
            r.thunder_damage_cut_rate(),
            r.dark_damage_cut_rate(),
        ],
        resist: [
            r.resist_poison(),
            r.resist_desease(),
            r.resist_blood(),
            r.resist_freeze(),
            r.resist_sleep(),
            r.resist_madness(),
        ],
        effects: npc_effects(r).into_iter().filter(|&e| e > 0).collect(),
    }
}

/// An effect's rates, if it scales health or a resistance at all.
pub fn scale_row(r: &SP_EFFECT_PARAM_ST) -> Option<ScaleStats> {
    let s = ScaleStats {
        hp: r.max_hp_rate(),
        resist: [
            r.regist_poizon_change_rate(),
            r.regist_disease_change_rate(),
            r.regist_blood_change_rate(),
            r.regist_freeze_change_rate(),
            r.regist_sleep_change_rate(),
            r.regist_madness_change_rate(),
        ],
    };
    (s.hp != 1.0 || s.resist.iter().any(|&r| r != 1.0)).then_some(s)
}

/// The rows from the game's memory, once it has loaded them.
pub fn snapshot() -> Option<DetailParams> {
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let mut npcs: std::collections::BTreeMap<i32, NpcStats> = repo
        .rows::<NpcParam>()
        .map(|(id, r)| (id as i32, npc_row(r)))
        .collect();
    // Only the effects the enemies carry, and of those the ones that
    // scale something (a handful of the game's many thousand effects).
    let carried: BTreeSet<i32> = npcs.values().flat_map(|n| n.effects.clone()).collect();
    let scales: std::collections::BTreeMap<i32, ScaleStats> = repo
        .rows::<SpEffectParam>()
        .filter(|(id, _)| carried.contains(&(*id as i32)))
        .filter_map(|(id, r)| Some((id as i32, scale_row(r)?)))
        .collect();
    for n in npcs.values_mut() {
        n.effects.retain(|e| scales.contains_key(e));
    }
    let p = DetailParams {
        weapons: repo
            .rows::<EquipParamWeapon>()
            .map(|(id, r)| (id as i32, weapon_row(r)))
            .collect(),
        reinforce: repo
            .rows::<ReinforceParamWeapon>()
            .map(|(id, r)| (id as i32, reinforce_row(r)))
            .collect(),
        armour: repo
            .rows::<EquipParamProtector>()
            .map(|(id, r)| (id as i32, armour_row(r)))
            .collect(),
        talismans: repo
            .rows::<EquipParamAccessory>()
            .map(|(id, r)| (id as i32, r.weight()))
            .collect(),
        goods: repo
            .rows::<EquipParamGoods>()
            .map(|(id, r)| (id as i32, goods_row(r)))
            .collect(),
        spells: repo
            .rows::<Magic>()
            .map(|(id, r)| (id as i32, spell_row(r)))
            .collect(),
        gems: repo
            .rows::<EquipParamGem>()
            .map(|(id, r)| {
                (
                    id as i32,
                    GemStats {
                        skill: r.sword_arts_param_id(),
                        affinity: r.default_wep_attr(),
                        mount_text: r.mount_wep_text_id(),
                    },
                )
            })
            .collect(),
        skills: repo
            .rows::<SwordArtsParam>()
            .map(|(id, r)| {
                (
                    id as i32,
                    [
                        r.use_magic_point_l2(),
                        r.use_magic_point_r1(),
                        r.use_magic_point_r2(),
                    ],
                )
            })
            .collect(),
        materials: repo
            .rows::<EquipMtrlSetParam>()
            .map(|(id, r)| (id as i32, material_row(r)))
            .filter(|(_, m)| !m.is_empty())
            .collect(),
        recipes: repo
            .rows::<ShopLineupParam_Recipe>()
            .filter(|(_, r)| r.equip_type() == RECIPE_GOODS && r.mtrl_id() > 0)
            .map(|(_, r)| (r.equip_id(), r.mtrl_id()))
            .collect(),
        npcs,
        scales,
    };
    p.is_complete().then_some(p)
}

/// Builds the details (or loads those built before) and hands them to
/// the server. Called by the item build once the item list is ready.
pub fn build(
    hub: &Hub,
    files: &Path,
    data_dir: &Path,
    oodle: &dyn codex_map::Decompress,
    params: &GameParams,
    items: &ItemsFile,
) {
    let started = Instant::now();
    let Some(rows) = PARAMS.get() else {
        log("details: the game's item and enemy rows could not be read; popups without numbers");
        return;
    };
    let names = || crate::items::names(files, oodle, &items.lang);
    let ready = codex_items::details::ensure(data_dir, params, rows, items, &names).and_then(|r| {
        let bytes =
            std::fs::read(&r.path).map_err(|e| format!("read {}: {e}", r.path.display()))?;
        Ok((r, bytes))
    });
    match ready {
        Ok((r, bytes)) => {
            let f = &r.file;
            log(&format!(
                "details ready: build {}, {} items, {} skills, {} bosses, {} KB ({}; {:.1}s)",
                f.build,
                f.items.len(),
                f.skills.len(),
                f.bosses.len(),
                bytes.len() / 1024,
                if r.built { "built now" } else { "built before" },
                started.elapsed().as_secs_f32()
            ));
            if r.built {
                log(&format!(
                    "details stats: {}",
                    serde_json::to_string(&f.stats).unwrap_or_default()
                ));
            }
            hub.set_details(Some(Arc::new(bytes)), Some(f.build.clone()));
        }
        Err(e) => {
            log(&format!("details failed: {e}; popups without numbers"));
            hub.set_details(None, None);
        }
    }
}
