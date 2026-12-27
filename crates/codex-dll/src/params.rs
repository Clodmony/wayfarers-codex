//! Copies what the item build needs out of the game's params
//! (`codex_items::GameParams`). The rows are the game's own, read live
//! from `SoloParamRepository` once the game has loaded them, so no
//! `regulation.bin` is decrypted and regulation mods are taken into account.

use std::collections::BTreeMap;

use codex_items::{
    AssetPickup, ConvRow, GameParams, GoodsRow, LotRow, LotSlot, MapPointRow, ShopRow, WeaponRow,
};
use eldenring::cs::{
    AssetEnvironmentGeometryParam, EquipMtrlSetParam, EquipParamAccessory, EquipParamCustomWeapon,
    EquipParamGem, EquipParamGoods, EquipParamProtector, EquipParamWeapon, ItemLotParam_enemy,
    ItemLotParam_map, NpcParam, ShopLineupParam, SoloParamRepository, WorldMapLegacyConvParam,
    WorldMapPieceParam, WorldMapPointParam,
};
use eldenring::param::{
    ASSET_GEOMETORY_PARAM_ST, EQUIP_MTRL_SET_PARAM_ST, EQUIP_PARAM_ACCESSORY_ST,
    EQUIP_PARAM_CUSTOM_WEAPON_ST, EQUIP_PARAM_GEM_ST, EQUIP_PARAM_GOODS_ST,
    EQUIP_PARAM_PROTECTOR_ST, EQUIP_PARAM_WEAPON_ST, ITEMLOT_PARAM_ST, NPC_PARAM_ST,
    SHOP_LINEUP_PARAM, WORLD_MAP_LEGACY_CONV_PARAM_ST, WORLD_MAP_PIECE_PARAM_ST,
    WORLD_MAP_POINT_PARAM_ST,
};
use fromsoftware_shared::FromStatic;

pub fn lot_row(r: &ITEMLOT_PARAM_ST) -> LotRow {
    let ids = [
        r.lot_item_id01(),
        r.lot_item_id02(),
        r.lot_item_id03(),
        r.lot_item_id04(),
        r.lot_item_id05(),
        r.lot_item_id06(),
        r.lot_item_id07(),
        r.lot_item_id08(),
    ];
    let categories = [
        r.lot_item_category01(),
        r.lot_item_category02(),
        r.lot_item_category03(),
        r.lot_item_category04(),
        r.lot_item_category05(),
        r.lot_item_category06(),
        r.lot_item_category07(),
        r.lot_item_category08(),
    ];
    let counts = [
        r.lot_item_num01(),
        r.lot_item_num02(),
        r.lot_item_num03(),
        r.lot_item_num04(),
        r.lot_item_num05(),
        r.lot_item_num06(),
        r.lot_item_num07(),
        r.lot_item_num08(),
    ];
    let weights = [
        r.lot_item_base_point01(),
        r.lot_item_base_point02(),
        r.lot_item_base_point03(),
        r.lot_item_base_point04(),
        r.lot_item_base_point05(),
        r.lot_item_base_point06(),
        r.lot_item_base_point07(),
        r.lot_item_base_point08(),
    ];
    let slots = (0..8)
        .filter(|&k| ids[k] != 0 && categories[k] != 0)
        .map(|k| LotSlot {
            id: ids[k],
            category: categories[k],
            count: counts[k],
            weight: weights[k],
        })
        .collect();
    LotRow {
        flag: r.get_item_flag_id(),
        slots,
        total_weight: weights.iter().map(|&w| w as u32).sum(),
    }
}

pub fn goods_row(r: &EQUIP_PARAM_GOODS_ST) -> GoodsRow {
    GoodsRow {
        goods_type: r.goods_type(),
        sort_group: r.sort_group_id(),
        icon: r.icon_id(),
    }
}

/// The world map points of the small dungeons: row ids `AABB00` of areas
/// 30 to 45.
pub fn map_point(id: u32, r: &WORLD_MAP_POINT_PARAM_ST) -> Option<MapPointRow> {
    (300_000..460_000).contains(&id).then(|| MapPointRow {
        id: id as i32,
        block: (r.area_no(), r.grid_x_no(), r.grid_z_no()),
        pos: [r.pos_x(), r.pos_y(), r.pos_z()],
        text_id: r.text_id1(),
    })
}

pub fn conv_row(r: &WORLD_MAP_LEGACY_CONV_PARAM_ST) -> ConvRow {
    ConvRow {
        src: (r.src_area_no(), r.src_grid_x_no(), r.src_grid_z_no()),
        src_pos: [r.src_pos_x(), r.src_pos_y(), r.src_pos_z()],
        dst: (r.dst_area_no(), r.dst_grid_x_no(), r.dst_grid_z_no()),
        dst_pos: [r.dst_pos_x(), r.dst_pos_y(), r.dst_pos_z()],
    }
}

/// Builds [`GameParams`] from param rows (`(row id, row)`).
pub fn from_rows<'a>(
    lots: impl Iterator<Item = (u32, &'a ITEMLOT_PARAM_ST)>,
    npcs: impl Iterator<Item = (u32, &'a NPC_PARAM_ST)>,
    goods: impl Iterator<Item = (u32, &'a EQUIP_PARAM_GOODS_ST)>,
    custom_weapons: impl Iterator<Item = (u32, &'a EQUIP_PARAM_CUSTOM_WEAPON_ST)>,
    points: impl Iterator<Item = (u32, &'a WORLD_MAP_POINT_PARAM_ST)>,
    convs: impl Iterator<Item = (u32, &'a WORLD_MAP_LEGACY_CONV_PARAM_ST)>,
    pieces: impl Iterator<Item = (u32, &'a WORLD_MAP_PIECE_PARAM_ST)>,
) -> GameParams {
    let npcs: Vec<(u32, &NPC_PARAM_ST)> = npcs.collect();
    GameParams {
        lots: lots.map(|(id, r)| (id as i32, lot_row(r))).collect(),
        npc_map_lots: npcs
            .iter()
            .filter(|(_, r)| r.item_lot_id_map() > 0)
            .map(|(id, r)| (*id as i32, r.item_lot_id_map()))
            .collect(),
        npc_names: npcs
            .iter()
            .filter(|(_, r)| r.name_id() > 0)
            .map(|(id, r)| (*id as i32, r.name_id()))
            .collect(),
        map_piece_flags: pieces
            .map(|(_, r)| r.open_event_flag_id())
            .filter(|&f| f != 0)
            .collect(),
        goods: goods.map(|(id, r)| (id as i32, goods_row(r))).collect(),
        custom_weapons: custom_weapons
            .map(|(id, r)| (id as i32, r.base_wep_id()))
            .collect(),
        map_points: points.filter_map(|(id, r)| map_point(id, r)).collect(),
        convs: convs.map(|(_, r)| conv_row(r)).collect(),
        ..Default::default()
    }
}

/// Adds the equipment's icons (and the weapons' types) to `p`.
pub fn add_equipment<'a>(
    p: &mut GameParams,
    weapons: impl Iterator<Item = (u32, &'a EQUIP_PARAM_WEAPON_ST)>,
    armour: impl Iterator<Item = (u32, &'a EQUIP_PARAM_PROTECTOR_ST)>,
    talismans: impl Iterator<Item = (u32, &'a EQUIP_PARAM_ACCESSORY_ST)>,
    gems: impl Iterator<Item = (u32, &'a EQUIP_PARAM_GEM_ST)>,
) {
    p.weapons = weapons
        .map(|(id, r)| {
            (
                id as i32,
                WeaponRow {
                    icon: r.icon_id(),
                    wep_type: r.wep_type(),
                },
            )
        })
        .collect();
    p.armour_icons = armour.map(|(id, r)| (id as i32, r.icon_id_m())).collect();
    p.talisman_icons = talismans.map(|(id, r)| (id as i32, r.icon_id())).collect();
    p.gem_icons = gems.map(|(id, r)| (id as i32, r.icon_id())).collect();
}

/// A shop row; `materials` are the goods of its material set.
pub fn shop_row(r: &SHOP_LINEUP_PARAM, materials: Vec<(i32, u8)>) -> ShopRow {
    ShopRow {
        item: r.equip_id(),
        kind: r.equip_type(),
        price: r.value(),
        cost: r.cost_type(),
        materials,
        stock: r.event_flag_for_stock(),
        release: r.event_flag_for_release(),
        quantity: r.sell_quantity(),
        set: r.set_num(),
    }
}

/// Adds the merchants' shop rows to `p`, each with the goods of its
/// material set (a remembrance).
pub fn add_shops<'a>(
    p: &mut GameParams,
    shops: impl Iterator<Item = (u32, &'a SHOP_LINEUP_PARAM)>,
    materials: impl Iterator<Item = (u32, &'a EQUIP_MTRL_SET_PARAM_ST)>,
) {
    let materials: BTreeMap<i32, Vec<(i32, u8)>> = materials
        .map(|(id, r)| (id as i32, crate::details::material_row(r)))
        .filter(|(_, m)| !m.is_empty())
        .collect();
    p.shops = shops
        .map(|(id, r)| {
            let set = materials.get(&r.mtrl_id()).cloned().unwrap_or_default();
            (id as i32, shop_row(r, set))
        })
        .collect();
}

/// The assets that give an item when picked (stage 43), by model number.
pub fn asset_pickups<'a>(
    rows: impl Iterator<Item = (u32, &'a ASSET_GEOMETORY_PARAM_ST)>,
) -> BTreeMap<i32, AssetPickup> {
    rows.filter(|(_, r)| r.pick_up_item_lot_param_id() > 0)
        .map(|(id, r)| {
            (
                id as i32,
                AssetPickup {
                    lot: r.pick_up_item_lot_param_id(),
                    limited: r.is_enable_repick(),
                },
            )
        })
        .collect()
}

/// The enemy lot table's chains (rows `id`, `id + 1`, ... without a gap;
/// the game rolls each row of an enemy's chain) that hold a row with a
/// flag of their own, and the `NpcParam` rows whose lot starts in such a
/// chain before or at such a row (stage 43).
pub fn enemy_lots(
    lots: BTreeMap<i32, LotRow>,
    npc_lots: impl Iterator<Item = (i32, i32)>,
) -> (BTreeMap<i32, LotRow>, BTreeMap<i32, i32>) {
    let mut keep = BTreeMap::new();
    let mut run: Vec<(i32, &LotRow)> = Vec::new();
    let mut flush = |run: &mut Vec<(i32, &LotRow)>| {
        if run.iter().any(|(_, r)| r.flag != 0) {
            keep.extend(run.iter().map(|(id, r)| (*id, (*r).clone())));
        }
        run.clear();
    };
    for (&id, row) in &lots {
        if run
            .last()
            .is_some_and(|(last, _)| last.checked_add(1) != Some(id))
        {
            flush(&mut run);
        }
        run.push((id, row));
    }
    flush(&mut run);
    let npcs = npc_lots
        .filter(|(_, lot)| !codex_items::enemy_lot_flags(&keep, *lot).is_empty())
        .collect();
    (keep, npcs)
}

// Only model classifications leave the game thread, never row pointers.
// Unknown collision kinds must still be corroborated by player input.
static WALL_ASSETS: std::sync::OnceLock<BTreeMap<i32, codex_core::walls::Backing>> =
    std::sync::OnceLock::new();

pub fn wall_asset(model: &str) -> codex_core::walls::Backing {
    codex_items::model_number(&model.to_ascii_uppercase())
        .and_then(|id| WALL_ASSETS.get()?.get(&id).copied())
        .unwrap_or(codex_core::walls::Backing::Uncertain)
}

fn wall_kind(r: &ASSET_GEOMETORY_PARAM_ST) -> codex_core::walls::Backing {
    use codex_core::walls::Backing;
    if r.hp() > 0
        || r.is_move_obj()
        || r.is_ladder()
        || r.is_anim_break()
        || r.is_break_by_player_collide()
        || r.is_break_by_enemy_collide()
        || r.is_break_by_chr_ride()
        || r.is_break_by_hugeenemy_collide()
        || r.is_break_on_pick_up()
        || r.is_enabled_break_sync()
        || r.is_burn()
        || r.pick_up_item_lot_param_id() > 0
        || r.is_create_multi_play_only()
    {
        Backing::Absent
    } else if r.hp() < 0
        && r.collision_type() == 0
        && r.behavior_type() == 0
        && r.anim_break_id_max() == 0
    {
        Backing::Fixed
    } else {
        Backing::Uncertain
    }
}

/// The params from the game's memory, once it has loaded them all.
pub fn snapshot() -> Option<GameParams> {
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let mut p = from_rows(
        repo.rows::<ItemLotParam_map>(),
        repo.rows::<NpcParam>(),
        repo.rows::<EquipParamGoods>(),
        repo.rows::<EquipParamCustomWeapon>(),
        repo.rows::<WorldMapPointParam>(),
        repo.rows::<WorldMapLegacyConvParam>(),
        repo.rows::<WorldMapPieceParam>(),
    );
    add_equipment(
        &mut p,
        repo.rows::<EquipParamWeapon>(),
        repo.rows::<EquipParamProtector>(),
        repo.rows::<EquipParamAccessory>(),
        repo.rows::<EquipParamGem>(),
    );
    add_shops(
        &mut p,
        repo.rows::<ShopLineupParam>(),
        repo.rows::<EquipMtrlSetParam>(),
    );
    if WALL_ASSETS.get().is_none() {
        let assets: BTreeMap<_, _> = repo
            .rows::<AssetEnvironmentGeometryParam>()
            .map(|(id, r)| (id as i32, wall_kind(r)))
            .collect();
        if !assets.is_empty() {
            let _ = WALL_ASSETS.set(assets);
        }
    }
    p.asset_pickups = asset_pickups(repo.rows::<AssetEnvironmentGeometryParam>());
    let enemy: BTreeMap<i32, LotRow> = repo
        .rows::<ItemLotParam_enemy>()
        .map(|(id, r)| (id as i32, lot_row(r)))
        .collect();
    let npcs = repo
        .rows::<NpcParam>()
        .filter(|(_, r)| r.item_lot_id_enemy() > 0)
        .map(|(id, r)| (id as i32, r.item_lot_id_enemy()));
    (p.enemy_lots, p.npc_enemy_lots) = enemy_lots(enemy, npcs);
    (p.is_complete() && !p.npc_map_lots.is_empty() && !p.map_points.is_empty()).then_some(p)
}
