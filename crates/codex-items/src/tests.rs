//! The build with made-up map layouts, params and names (no game files).

use super::*;
use crate::msb::tests::{P, build as msb};
use crate::msb::{PART_ASSET, PART_ENEMY};

/// Map layouts by block name, as [`Source`].
pub(crate) struct Fake(pub(crate) Vec<(&'static str, Vec<u8>)>);

impl Source for Fake {
    fn each_msb(&self, each: &mut crate::EachMsb) -> Result<()> {
        for (i, (name, bytes)) in self.0.iter().enumerate() {
            each(i + 1, self.0.len(), name, Ok(bytes.clone()));
        }
        Ok(())
    }
}

/// A BND4 with inline data, in the layout `codex_map::binder::parse` reads.
pub(crate) fn bnd4(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = vec![0u8; 0x40 + files.len() * 0x24];
    out[0..4].copy_from_slice(b"BND4");
    out[0x0C..0x10].copy_from_slice(&(files.len() as u32).to_le_bytes());
    out[0x20..0x28].copy_from_slice(&0x24u64.to_le_bytes());
    out[0x30] = 1;
    for (i, (name, _)) in files.iter().enumerate() {
        let at = out.len();
        let e = 0x40 + i * 0x24;
        out[e + 0x20..e + 0x24].copy_from_slice(&(at as u32).to_le_bytes());
        for u in name.encode_utf16().chain([0]) {
            out.extend_from_slice(&u.to_le_bytes());
        }
    }
    for (i, (_, data)) in files.iter().enumerate() {
        let e = 0x40 + i * 0x24;
        let at = out.len();
        out[e + 0x08..e + 0x10].copy_from_slice(&(data.len() as u64).to_le_bytes());
        out[e + 0x18..e + 0x1C].copy_from_slice(&(at as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    out
}

pub(crate) fn slot(id: i32, category: i32, count: u8) -> LotSlot {
    LotSlot {
        id,
        category,
        count,
        weight: 1000,
    }
}

pub(crate) fn row(flag: u32, slots: Vec<LotSlot>) -> LotRow {
    let total_weight = slots.iter().map(|s| s.weight as u32).sum();
    LotRow {
        flag,
        slots,
        total_weight,
    }
}

fn asset(name: &'static str, pos: [f32; 3]) -> P<'static> {
    P {
        name,
        kind: PART_ASSET,
        pos,
        entity: 0,
        npc: 0,
        talk: 0,
    }
}

fn params() -> GameParams {
    let mut p = GameParams::default();
    // Church of Elleh (docs/item-tracking-research.md).
    p.lots
        .insert(1042360060, row(1042367060, vec![slot(10100, 1, 1)]));
    p.lots
        .insert(1042360010, row(1042367010, vec![slot(1190, 1, 2)]));
    p.lots.insert(110410, row(400049, vec![slot(8920, 1, 1)]));
    // A random drop (flag 0), a chained lot, a weapon with its upgrade level.
    p.lots.insert(420000010, row(0, vec![slot(2900, 1, 1)]));
    p.lots
        .insert(1042360100, row(1042367100, vec![slot(18050000, 2, 1)]));
    p.lots.insert(1042360101, row(0, vec![slot(2901, 1, 3)]));
    p.lots
        .insert(1042360102, row(1042367102, vec![slot(10101, 1, 1)]));
    // One of two items.
    let mut pick = row(30007000, vec![slot(10100, 1, 1), slot(2900, 1, 1)]);
    pick.slots[1].weight = 3000;
    pick.total_weight = 4000;
    p.lots.insert(30000000, pick);
    // Alternate places of one flag; a lot in an unmapped block.
    p.lots
        .insert(11000500, row(11007500, vec![slot(2902, 1, 1)]));
    p.lots
        .insert(10010000, row(10017000, vec![slot(2902, 1, 1)]));
    // A custom weapon (a halberd with a set ash of war) and a lot without
    // items.
    p.lots
        .insert(1042360200, row(1042367200, vec![slot(5000, 6, 1)]));
    p.custom_weapons.insert(5000, 18050000);
    // The halberd's row is its base weapon's: the lot's id has the level.
    p.weapons.insert(
        18050000,
        WeaponRow {
            icon: 700,
            wep_type: 25,
        },
    );
    p.lots.insert(1042360300, row(1042367300, vec![]));
    p.npc_map_lots.insert(32000010, 110410);
    p.npc_map_lots.insert(42000000, 420000010);
    p.goods.insert(
        10100,
        GoodsRow {
            goods_type: 14,
            sort_group: 20,
            icon: 300,
        },
    );
    p.goods.insert(
        10101,
        GoodsRow {
            goods_type: 14,
            sort_group: 20,
            icon: 301,
        },
    );
    p.goods.insert(
        1190,
        GoodsRow {
            goods_type: 0,
            sort_group: 20,
            icon: 120,
        },
    );
    p.goods.insert(
        8920,
        GoodsRow {
            goods_type: 1,
            sort_group: 80,
            icon: 400,
        },
    );
    p.goods.insert(
        2900,
        GoodsRow {
            goods_type: 0,
            sort_group: 100,
            icon: 50,
        },
    );
    p.goods.insert(
        2901,
        GoodsRow {
            goods_type: 0,
            sort_group: 100,
            icon: 51,
        },
    );
    p.goods.insert(
        2902,
        GoodsRow {
            goods_type: 0,
            sort_group: 100,
            icon: 52,
        },
    );
    // Tombsward Catacombs' map point, in its own block, and its conversion.
    p.map_points.push(MapPointRow {
        id: 300000,
        block: (30, 0, 0),
        pos: [-96.0, 0.0, 107.0],
        text_id: 30000,
    });
    p.convs.push(ConvRow {
        src: (30, 0, 0),
        src_pos: [0.0, 0.0, 0.0],
        dst: (60, 43, 33),
        dst_pos: [10.0, 0.0, 20.0],
    });
    // Leyndell (m11_00) and the Ashen Capital (m11_05) on the overworld.
    for b in [0, 5] {
        p.convs.push(ConvRow {
            src: (11, b, 0),
            src_pos: [0.0, 0.0, 0.0],
            dst: (60, 45, 52),
            dst_pos: [0.0, 0.0, 0.0],
        });
    }
    p
}

pub(crate) fn names() -> Names {
    let fmg = |t: &[(i32, Option<&str>)]| crate::fmg::tests::build(t);
    let goods = fmg(&[
        (10100, Some("Smithing Stone [1]")),
        (10101, Some("Smithing Stone [2]")),
        (1190, Some("Silver-Pickled Fowl Foot")),
        (8920, Some("Kalé's Bell Bearing")),
        (2900, Some("Golden Rune [1]")),
        (2901, Some("Golden Rune [2]")),
    ]);
    let goods_dlc = fmg(&[(2902, Some("[ERROR]Golden Rune [3]"))]);
    let goods_info = fmg(&[
        (10100, Some("Strengthens armaments to +3")),
        (2900, Some("Use to gain runes")),
        (1190, Some("%null%")),
    ]);
    let goods_caption = fmg(&[
        (10100, Some("A made-up pebble.\r\nFor made-up forging.")),
        (8920, Some("[ERROR]")),
        // An item no pickup gives: not in the list.
        (9999, Some("Never listed")),
    ]);
    let weapon_caption = fmg(&[(18050000, Some("Halberd of the Tree Sentinels."))]);
    let weapons = fmg(&[(18050000, Some("Golden Halberd"))]);
    let places = fmg(&[(30000, Some("Tombsward Catacombs"))]);
    let npcs = fmg(&[
        (904750000, Some("Godrick the Grafted")),
        (132510000, Some("Tree Sentinel")),
        (133600, Some("Finger Maiden")),
    ]);
    let bnd = bnd4(&[
        (
            "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\GoodsName.fmg",
            &goods,
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\GoodsName_dlc02.fmg",
            &goods_dlc,
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\WeaponName.fmg",
            &weapons,
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\PlaceName.fmg",
            &places,
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\GoodsCaption.fmg",
            &goods_caption,
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\GoodsInfo.fmg",
            &goods_info,
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\WeaponCaption_dlc01.fmg",
            &weapon_caption,
        ),
        // A damaged description file costs only its descriptions.
        (
            "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\GemCaption.fmg",
            b"not an fmg",
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\NpcName.fmg",
            &npcs,
        ),
    ]);
    Names::from_msgbnd(&bnd).unwrap()
}

fn source() -> Fake {
    Fake(vec![
        (
            "m10_01_00_00",
            msb(
                &[("宝死体", 0, 10010000)],
                &[asset("AEG099_610_9000", [0.0; 3])],
            ),
        ),
        (
            "m11_00_00_00",
            msb(
                &[("宝死体", 0, 11000500)],
                &[asset("AEG099_610_9000", [5.0, 0.0, 5.0])],
            ),
        ),
        (
            "m11_05_00_00",
            msb(
                &[("宝死体", 0, 11000500)],
                &[asset("AEG099_610_9001", [50.0, 0.0, 5.0])],
            ),
        ),
        (
            "m30_00_00_00",
            msb(
                &[("宝箱", 0, 30000000)],
                &[asset("AEG099_630_9000", [1.0, 2.0, 3.0])],
            ),
        ),
        (
            "m60_42_36_00",
            msb(
                &[
                    ("OBJ用宝箱情報 アイテム光 教会内鍛冶場台上", 0, 1042360060),
                    ("宝死体001：大滝そば 隠し宝", 1, 1042360010),
                    ("dead", 0, 1042360000),
                    ("no part", 9, 1042360060),
                    ("chained", 0, 1042360100),
                    ("custom weapon", 0, 1042360200),
                    ("empty", 0, 1042360300),
                ],
                &[
                    asset("AEG099_090_9016", [-62.0, 92.9, 87.4]),
                    asset("AEG099_610_9000", [35.1, 79.7, -126.4]),
                    P {
                        name: "c3200_9000",
                        kind: PART_ENEMY,
                        pos: [-57.0, 92.3, 91.6],
                        entity: 1042360700,
                        npc: 32000010,
                        talk: 0,
                    },
                    P {
                        name: "c4200_9002",
                        kind: PART_ENEMY,
                        pos: [0.0; 3],
                        entity: 0,
                        npc: 42000000,
                        talk: 0,
                    },
                    P {
                        name: "c4200_9003",
                        kind: PART_ENEMY,
                        pos: [0.0; 3],
                        entity: 0,
                        npc: 99,
                        talk: 0,
                    },
                    // For the rewards: the Tree Sentinel, Renna's spot (an
                    // asset) and a Finger Maiden.
                    P {
                        name: "c3251_9000",
                        kind: PART_ENEMY,
                        pos: [-12.1, 89.0, 46.8],
                        entity: 1042360800,
                        npc: 32510000,
                        talk: 0,
                    },
                    P {
                        name: "AEG099_090_9017",
                        kind: PART_ASSET,
                        pos: [-34.5, 92.4, 85.1],
                        entity: 1042361710,
                        npc: 0,
                        talk: 0,
                    },
                    P {
                        name: "c0000_9001",
                        kind: PART_ENEMY,
                        pos: [1.0, 90.0, 1.0],
                        entity: 1042360701,
                        npc: 523360012,
                        talk: 0,
                    },
                ],
            ),
        ),
    ])
}

fn built() -> ItemsFile {
    let mut seen = 0;
    let f = build(&source(), &params(), &names(), &mut |done, total| {
        assert_eq!(total, 5);
        seen = done;
    })
    .unwrap();
    assert_eq!(seen, 5);
    f
}

fn entry(f: &ItemsFile, flag: u32) -> &ItemEntry {
    f.entries.iter().find(|e| e.flag == flag).unwrap()
}

#[test]
fn church_of_elleh_places_names_and_flags() {
    let f = built();
    // The smithing stone on the church's table (research: pixel 3650, 7209).
    let e = entry(&f, 1042367060);
    assert_eq!(e.kind, Kind::Ground);
    assert_eq!(e.lot, 1042360060);
    assert_eq!(
        e.places,
        vec![Place {
            block: "m60_42_36".into(),
            map: Some(MapName::Overworld),
            x: Some(3650.0),
            y: Some(7208.6),
            h: Some(92.9),
            dungeon: None,
            inner: None,
            was: None,
        }]
    );
    assert_eq!(e.items.len(), 1);
    let i = &e.items[0];
    assert_eq!(
        (i.name.as_str(), i.count, i.id),
        ("Smithing Stone [1]", 1, 10100)
    );
    assert_eq!(
        (i.lot_category, i.cat, i.p),
        (1, Category::SmithingStones, None)
    );
    // The waterfall corpse: two fowl feet.
    let e = entry(&f, 1042367010);
    assert_eq!(e.kind, Kind::Corpse);
    assert_eq!(e.items[0].name, "Silver-Pickled Fowl Foot");
    assert_eq!(e.items[0].count, 2);
    assert_eq!((e.places[0].x, e.places[0].y), (Some(3747.1), Some(7422.4)));
    // Kalé's one-time drop; the crab's random drop (flag 0) is left out.
    let e = entry(&f, 400049);
    assert_eq!(e.kind, Kind::Enemy);
    assert_eq!(e.items[0].name, "Kalé's Bell Bearing");
    assert_eq!(e.items[0].cat, Category::BellBearings);
    assert_eq!((e.places[0].x, e.places[0].y), (Some(3655.0), Some(7204.4)));
    assert_eq!(f.stats.enemy_drops, 2);
    assert_eq!(f.stats.enemy_drops_flag_0, 1);
}

#[test]
fn dead_lots_missing_parts_and_chains() {
    let f = built();
    assert_eq!(f.stats.treasures, 11);
    let e = entry(&f, 1042367200);
    assert_eq!(
        (e.items[0].name.as_str(), e.items[0].cat),
        ("Golden Halberd", Category::Weapons)
    );
    assert_eq!((e.items[0].id, e.items[0].lot_category), (5000, 6));
    assert!(!f.entries.iter().any(|e| e.flag == 1042367300));
    assert_eq!(f.stats.treasures_without_items, 1);
    assert_eq!(f.stats.entries_without_items, 0);
    assert_eq!(f.stats.treasures_without_lot_row, 1);
    assert_eq!(f.stats.treasures_without_part, 1);
    // A weapon, then the chained row without its own flag; the row after
    // it has its own flag and is another pickup at the same spot.
    let e = entry(&f, 1042367100);
    let got: Vec<_> = e
        .items
        .iter()
        .map(|i| (i.name.as_str(), i.count, i.cat))
        .collect();
    assert_eq!(
        got,
        [
            ("Golden Halberd", 1, Category::Weapons),
            ("Golden Rune [2]", 3, Category::Runes)
        ]
    );
    assert_eq!((f.stats.lot_chains, f.stats.lot_chains_own_flag), (2, 1));
    let other = entry(&f, 1042367102);
    assert_eq!(other.lot, 1042360102);
    assert_eq!(other.items.len(), 1);
    assert_eq!(other.items[0].id, 10101);
    assert_eq!(
        (other.kind, other.source, &other.places),
        (e.kind, e.source, &e.places)
    );
    assert_eq!(f.stats.chained_pickups, 1);
    // After everything listed before it: an older list's order stays.
    assert_eq!(f.entries.last().unwrap().flag, 1042367102);
}

#[test]
fn a_treasure_of_a_cut_item_does_not_take_the_flag_of_the_real_one() {
    let mut p = params();
    // One flag: goods without a row and a name, then a real item.
    p.lots
        .insert(942360400, row(1042367400, vec![slot(401, 1, 1)]));
    p.lots
        .insert(1042360400, row(1042367400, vec![slot(1190, 1, 1)]));
    let f = build(
        &Fake(vec![(
            "m60_42_36_00",
            msb(
                &[("宝死体", 0, 942360400), ("宝死体", 1, 1042360400)],
                &[
                    asset("AEG003_336_9000", [0.0; 3]),
                    asset("AEG099_620_9001", [40.0, 0.0, 40.0]),
                ],
            ),
        )]),
        &p,
        &names(),
        &mut |_, _| {},
    )
    .unwrap();
    let e = entry(&f, 1042367400);
    assert_eq!((e.lot, e.items[0].id), (1042360400, 1190));
    assert_eq!(e.places.len(), 1);
    assert_eq!(f.stats.treasures_without_items, 1);
}

#[test]
fn alternates_unmapped_blocks_and_dungeons() {
    let f = built();
    // One flag in Leyndell and in the Ashen Capital: one entry, two places.
    let e = entry(&f, 11007500);
    assert_eq!(e.places.len(), 2);
    assert_eq!(e.places[0].block, "m11_00");
    assert_eq!(e.places[1].block, "m11_05");
    assert_eq!(
        e.items[0].name, "Golden Rune [3]",
        "developer marker removed"
    );
    assert_eq!(f.stats.entries_with_alternates, 1);
    // The Chapel of Anticipation (m10_01) has no conversion: left out.
    assert!(!f.entries.iter().any(|e| e.flag == 10017000));
    assert_eq!(f.stats.unmapped_entries, 1);
    assert_eq!(f.stats.unmapped_places.get("m10_01"), Some(&1));
    // A chest in Tombsward Catacombs: the dungeon, not a map position.
    let e = entry(&f, 30007000);
    assert_eq!(e.kind, Kind::Chest);
    assert_eq!(e.places[0].dungeon.as_deref(), Some("m30_00"));
    assert_eq!(e.places[0].map, None);
    // Where it lies in there: the catacombs' frame is a place under the
    // land (its conversion: m60_43_33 moved by (10, 20)), the chest at
    // (1, 2, 3) in it.
    assert_eq!(
        e.places[0].inner,
        Some([
            43.0 * 256.0 + 10.0 + 1.0 - (28.0 * 256.0 - 128.0),
            (64.0 * 256.0 + 128.0) - (33.0 * 256.0 + 20.0 + 3.0),
            2.0
        ])
    );
    let chances: Vec<_> = e.items.iter().map(|i| i.p).collect();
    assert_eq!(chances, [Some(25), Some(75)]);
    // Its entrance: the map point (-96, 107) converted through m60_43_33.
    let d = &f.dungeons[0];
    assert_eq!(d.id, "m30_00");
    assert_eq!(d.name, "Tombsward Catacombs");
    assert_eq!(d.map, Some(MapName::Overworld));
    let gx = 43.0 * 256.0 + 10.0 - 96.0;
    let gz = 33.0 * 256.0 + 20.0 + 107.0;
    assert_eq!(d.x, Some(gx - (28.0 * 256.0 - 128.0)));
    assert_eq!(d.y, Some((64.0 * 256.0 + 128.0) - gz));
    assert_eq!(e.home(&f.dungeons), Some(MapName::Overworld));
}

#[test]
fn counts_by_map_kind_and_category() {
    let f = built();
    assert_eq!(f.stats.entries, f.entries.len());
    assert_eq!(f.entries.len(), 8);
    assert_eq!(f.stats.by_map.get("overworld"), Some(&7));
    assert_eq!(f.stats.by_map.get("overworld_dungeons"), Some(&1));
    assert_eq!(f.stats.by_kind.get("enemy"), Some(&1));
    assert_eq!(f.stats.by_kind.get("chest"), Some(&1));
    assert_eq!(f.stats.by_category.get("runes"), Some(&3));
    assert_eq!(f.flags().len(), 8);
    assert_eq!(f.categories.len(), Category::ALL.len());
}

#[test]
fn a_dungeon_without_a_map_point_uses_its_conversion() {
    let mut p = params();
    p.map_points.clear();
    let f = build(&source(), &p, &names(), &mut |_, _| {}).unwrap();
    let d = &f.dungeons[0];
    assert_eq!(d.name, "m30_00");
    assert_eq!(d.map, Some(MapName::Overworld));
    assert_eq!(d.x, Some(43.0 * 256.0 + 10.0 - (28.0 * 256.0 - 128.0)));
    // No conversion either: no entrance, still listed.
    p.convs.retain(|c| c.src.0 != 30);
    let f = build(&source(), &p, &names(), &mut |_, _| {}).unwrap();
    assert_eq!((f.dungeons[0].map, f.dungeons[0].x), (None, None));
    assert_eq!(f.stats.by_map.get("dungeons"), Some(&1));
}

#[test]
fn unreadable_layouts_fail_only_in_numbers() {
    // One broken file among many is left out.
    let mut s = source();
    let empty: &'static [(&str, i32, i32)] = &[];
    for x in 0..20 {
        let name: &'static str = Box::leak(format!("m60_50_{x:02}_00").into_boxed_str());
        s.0.push((name, msb(empty, &[])));
    }
    s.0.push(("m60_43_36_00", b"MSB broken".to_vec()));
    let f = build(&s, &params(), &names(), &mut |_, _| {}).unwrap();
    assert_eq!(f.stats.msb_files, 26);
    assert_eq!(f.entries.len(), 8);
    let all_bad = Fake(vec![("m60_42_36_00", b"nope".to_vec())]);
    let err = build(&all_bad, &params(), &names(), &mut |_, _| {}).unwrap_err();
    assert!(err.contains("could not be read"), "{err}");
}

#[test]
fn a_mod_text_file_that_lacks_texts_is_completed_from_the_game() {
    let fmg = |t: &[(i32, Option<&str>)]| crate::fmg::tests::build(t);
    // A mod's copy made from an older game: a renamed item, the newer
    // items and their descriptions missing, no weapon names at all.
    let goods = fmg(&[(10100, Some("Modded Stone"))]);
    let bnd = bnd4(&[("N:\\msg\\engUS\\GoodsName.fmg", &goods)]);
    assert!(Names::from_msgbnd(&bnd).is_err());
    let mut older = Names::read_msgbnd(&bnd).unwrap();
    let game = names();
    let added = older.fill_missing(&game);
    assert!(added > 10, "{added}");
    let n = older.checked().unwrap();
    // The mod's text stays; what it lacks is the game's.
    assert_eq!(n.item(1, 10100), Some("Modded Stone"));
    assert_eq!(n.item(1, 10101), Some("Smithing Stone [2]"));
    assert_eq!(n.item(2, 18050000), Some("Golden Halberd"));
    assert_eq!(n.place(30000), Some("Tombsward Catacombs"));
    assert_eq!(
        n.text(1, 10100).and_then(|t| t.caption).as_deref(),
        Some("A made-up pebble.\nFor made-up forging.")
    );
    // Nothing left to add the second time; a whole copy adds nothing.
    let mut again = n.clone();
    assert_eq!(again.fill_missing(&game), 0);
    let mut whole = names();
    assert_eq!(whole.fill_missing(&game), 0);
}

#[test]
fn names_need_the_item_texts() {
    let bnd = bnd4(&[("x\\Other.fmg", &crate::fmg::tests::build(&[]))]);
    assert!(Names::from_msgbnd(&bnd).is_err());
    let n = names();
    // Weapons by base id when the id carries a level or infusion.
    assert_eq!(n.item(2, 18050005), Some("Golden Halberd"));
    assert_eq!(n.item(2, 18050000 + 600 + 3), Some("Golden Halberd"));
    assert_eq!(n.item(1, 18050000), None);
    assert_eq!(n.item(9, 1), None);
}

#[test]
fn kinds_from_asset_and_name() {
    assert_eq!(kind_of("宝箱", "AEG099_630"), Kind::Chest);
    assert_eq!(kind_of("other", "AEG099_631"), Kind::Chest);
    assert_eq!(kind_of("宝死体001：大滝そば", "AEG099_610"), Kind::Corpse);
    assert_eq!(
        kind_of("OBJ用宝箱情報 磔死体 最初の教会", "AEG099_090"),
        Kind::Corpse
    );
    assert_eq!(
        kind_of("OBJ用宝箱情報 アイテム光", "AEG099_090"),
        Kind::Ground
    );
    assert_eq!(kind_of("", "AEG099_990"), Kind::Ground);
    assert_eq!(kind_of("m60_42_37_00-馬車宝001", "AEG100_101"), Kind::Chest);
}

#[test]
fn languages_from_steam() {
    assert_eq!(lang_folder("english"), "engus");
    assert_eq!(lang_folder("German"), "deude");
    assert_eq!(lang_folder("schinese"), "zhocn");
    assert_eq!(lang_folder("latam"), "spaar");
    assert_eq!(lang_folder("deude"), "deude");
    assert_eq!(lang_folder("klingon"), "engus");
    assert_eq!(lang_folder(""), "engus");
}

#[test]
fn msb_candidates_cover_the_found_blocks() {
    let c = msb_candidates();
    for b in [
        "m60_42_36_00",
        "m61_45_41_00",
        "m10_00_00_00",
        "m12_02_00_00",
        "m45_02_00_00",
        "m60_21_18_01",
        "m60_10_09_02",
    ] {
        assert!(c.iter().any(|x| x == b), "{b}");
    }
    assert!(!c.iter().any(|x| x == "m10_00_00_01"));
    assert_eq!(
        parse_block("m60_42_36_00"),
        Some(BlockId::from_parts(60, 42, 36, 0))
    );
    assert_eq!(parse_block("m6x_42_36_00"), None);
    assert_eq!(short_block(BlockId::from_parts(31, 15, 0, 0)), "m31_15");
}

#[test]
fn the_file_round_trips_and_is_rebuilt_on_change() {
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("codex-items-tests")
        .join("file");
    let _ = std::fs::remove_dir_all(&dir);
    let mut f = built();
    f.fingerprint = "fp-a".into();
    write_file(&dir, &f).unwrap();
    assert_eq!(load_ready(&dir, "fp-a"), Some(f.clone()));
    assert_eq!(load_ready(&dir, "fp-b"), None);
    assert!(!dir.join(format!("{FILE}.partial")).exists());
    // Params change the hash.
    let mut p = params();
    let h = p.hash();
    p.lots.get_mut(&110410).unwrap().flag = 1;
    assert_ne!(p.hash(), h);
    assert!(!GameParams::default().is_complete());
    assert!(params().is_complete());
}

#[test]
fn items_carry_their_icons_and_the_games_texts() {
    let f = built();
    // Goods by their row, a weapon (with its level in the id) and a
    // custom weapon by the base weapon's row.
    let stone = &entry(&f, 1042367060).items[0];
    assert_eq!(stone.icon, 300);
    let chain = entry(&f, 1042367100);
    assert_eq!(
        chain.items.iter().map(|i| i.icon).collect::<Vec<_>>(),
        vec![700, 51]
    );
    assert_eq!(entry(&f, 1042367200).items[0].icon, 700);
    assert_eq!(f.icon_ids(), vec![50, 51, 52, 120, 300, 301, 400, 700]);
    // An item without a row has no icon, and the file leaves it out.
    let mut p = params();
    p.goods.remove(&10100);
    let g = build(&source(), &p, &names(), &mut |_, _| {}).unwrap();
    let no_icon = &entry(&g, 1042367060).items[0];
    assert_eq!((no_icon.icon, no_icon.cat), (0, Category::Other));
    assert!(!serde_json::to_string(no_icon).unwrap().contains("\"ic\""));
    assert!(serde_json::to_string(stone).unwrap().contains("\"ic\":300"));
    // The game's texts, once per item: the line under the name and the
    // description; placeholders and developer markers are no text.
    assert_eq!(
        f.texts.get("1:10100"),
        Some(&ItemText {
            info: Some("Strengthens armaments to +3".into()),
            caption: Some("A made-up pebble.\nFor made-up forging.".into()),
        })
    );
    assert_eq!(
        f.texts.get("1:2900"),
        Some(&ItemText {
            info: Some("Use to gain runes".into()),
            caption: None,
        })
    );
    assert_eq!(f.texts.get("1:1190"), None);
    assert_eq!(f.texts.get("1:8920"), None);
    assert_eq!(f.texts.get("1:9999"), None);
    // The halberd's lot id carries its level; the custom weapon is
    // described as its base weapon.
    let halberd = Some("Halberd of the Tree Sentinels.".to_string());
    assert_eq!(f.texts[&text_key(2, chain.items[0].id)].caption, halberd);
    assert_eq!(f.texts["6:5000"].caption, halberd);
    assert_eq!(f.texts.len(), 4);
    // Long descriptions are cut.
    let long = "x".repeat(5000);
    assert_eq!(clean_text(&long).chars().count(), MAX_CAPTION + 1);
}

#[test]
fn categories_come_in_groups_with_an_icon_each() {
    let f = built();
    assert_eq!(f.groups.len(), 5);
    let all: Vec<Category> = f.groups.iter().flat_map(|g| g.categories.clone()).collect();
    assert_eq!(all, f.categories);
    assert_eq!(f.groups[3].id, Group::Upgrades);
    assert!(f.groups[3].categories.contains(&Category::SmithingStones));
    assert_eq!(
        f.hidden_at_first,
        vec![
            Category::Ammunition,
            Category::CraftingMaterials,
            Category::Multiplayer,
        ]
    );
    // The icon most of a category's items have (the lowest id among
    // equals).
    assert_eq!(f.category_icons.get(&Category::SmithingStones), Some(&300));
    assert_eq!(f.category_icons.get(&Category::Runes), Some(&50));
    assert_eq!(f.category_icons.get(&Category::Weapons), Some(&700));
    assert_eq!(f.category_icons.get(&Category::BellBearings), Some(&400));
    assert_eq!(f.category_icons.get(&Category::Armour), None);
    assert_eq!(f.stats.by_category.get("smithing_stones"), Some(&3));
}

/// Icons of one colour each: the red value is the icon id.
struct FakeIcons {
    size: usize,
    lost: Vec<u32>,
}

/// [`FakeIcons`] with a mod's menu files that have only the icons `own`.
struct FakeModIcons(FakeIcons, Vec<u32>);

impl icons::IconSource for FakeModIcons {
    fn item_icon(&self, id: u32) -> Result<codex_map::texture::Rgba> {
        icons::IconSource::item_icon(&self.0, id)
    }

    fn origin(&self, id: u32) -> codex_map::icons::Origin {
        if self.1.contains(&id) {
            codex_map::icons::Origin::Mod
        } else {
            codex_map::icons::Origin::Fallback
        }
    }
}

impl icons::IconSource for FakeIcons {
    fn item_icon(&self, id: u32) -> Result<codex_map::texture::Rgba> {
        if self.lost.contains(&id) {
            return Err(format!("no picture for {id}"));
        }
        Ok(codex_map::texture::Rgba {
            width: self.size,
            height: self.size,
            pixels: [(id % 251) as u8, 7, 9, 255].repeat(self.size * self.size),
        })
    }
}

#[test]
fn the_icon_set_holds_the_listed_items_icons() {
    let f = built();
    let ids = f.icon_ids();
    let src = FakeIcons {
        size: 160,
        lost: vec![],
    };
    let (set, pngs) = icons::build(&src, &ids).unwrap();
    assert_eq!(set.ids, ids);
    assert_eq!(set.cols, 3);
    assert!(set.missing.is_empty());
    assert_eq!((set.from_mods, set.fell_back), (0, 0));
    assert_eq!(
        set.sheets
            .iter()
            .map(|s| (s.file.as_str(), s.cell))
            .collect::<Vec<_>>(),
        vec![("items-64.png", 64), ("items-32.png", 32)]
    );
    for (sheet, png) in set.sheets.iter().zip(&pngs) {
        assert_eq!(sheet.bytes as usize, png.len());
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        // 8 icons, 3 a row: 3 x 3 cells.
        let size = (sheet.cell as u32 * 3).to_be_bytes();
        assert_eq!(&png[16..20], &size);
        assert_eq!(&png[20..24], &size);
    }
    assert_eq!(
        set.bytes(),
        pngs.iter().map(|p| p.len() as u64).sum::<u64>()
    );
    // An icon the game's files do not have is left out and named; too
    // many missing (the files are not understood) is an error, as are an
    // odd shape and no icons at all.
    let one_lost = FakeIcons {
        size: 80,
        lost: vec![301],
    };
    let more: Vec<u32> = (1..=20).chain([301]).collect();
    let (set, _) = icons::build(&one_lost, &more).unwrap();
    assert_eq!(set.missing, vec![301]);
    assert_eq!(set.ids.len(), 20);
    assert!(!set.ids.contains(&301));
    let lost = FakeIcons {
        size: 80,
        lost: vec![50, 51],
    };
    let e = icons::build(&lost, &ids).unwrap_err();
    assert!(
        e.contains("2 of 8") && e.contains("no picture for 50"),
        "{e}"
    );
    assert!(icons::build(&src, &[]).is_err());
    // With a mod's older menu files: counted by where each icon came
    // from; the lost one counts nowhere.
    let modded = FakeModIcons(one_lost, vec![1, 2, 3, 301]);
    let (set, _) = icons::build(&modded, &more).unwrap();
    assert_eq!(
        (set.from_mods, set.fell_back, set.missing.len()),
        (3, 17, 1)
    );
}

#[test]
fn the_icon_set_is_built_once_and_again_after_a_change() {
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("codex-items-tests")
        .join("icons");
    let _ = std::fs::remove_dir_all(&dir);
    let game = dir.join("game");
    let data = dir.join("data");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::write(game.join("Data0.bhd"), b"index").unwrap();
    std::fs::write(game.join("Data0.bdt"), b"data").unwrap();
    let f = built();
    let opened = std::cell::Cell::new(0);
    let mut open = || -> Result<Box<dyn icons::IconSource>> {
        opened.set(opened.get() + 1);
        Ok(Box::new(FakeIcons {
            size: 160,
            lost: vec![],
        }))
    };
    let first = icons::ensure(&game, &data, "1.16.1", &f, "", &mut open).unwrap();
    assert!(first.built);
    assert_eq!(first.dir, data.join("icons"));
    assert_eq!(first.file.ids, f.icon_ids());
    assert_eq!(first.file.build.len(), 12);
    for s in &first.file.sheets {
        assert_eq!(
            std::fs::metadata(first.dir.join(&s.file)).unwrap().len(),
            s.bytes
        );
    }
    assert!(first.dir.join("items.json").exists());
    assert!(!first.dir.join("items.partial").exists());
    // Again: nothing is read or written.
    let again = icons::ensure(&game, &data, "1.16.1", &f, "", &mut open).unwrap();
    assert!(!again.built);
    assert_eq!(again.file, first.file);
    // A game update, another set of icons or a lost sheet build it anew.
    let updated = icons::ensure(&game, &data, "1.17", &f, "", &mut open).unwrap();
    assert!(updated.built);
    assert_ne!(updated.file.build, first.file.build);
    let mut fewer = f.clone();
    fewer.entries.truncate(2);
    assert!(
        icons::ensure(&game, &data, "1.17", &fewer, "", &mut open)
            .unwrap()
            .built
    );
    std::fs::remove_file(data.join("icons").join("items-32.png")).unwrap();
    assert!(
        icons::ensure(&game, &data, "1.17", &fewer, "", &mut open)
            .unwrap()
            .built
    );
    assert_eq!(opened.get(), 4);
    // Atlases that cannot be read: an error, and no set is left behind
    // that looks whole.
    let e = icons::ensure(&game, &data, "1.18", &f, "", &mut || {
        Err("no atlases".into())
    });
    assert_eq!(e.err(), Some("no atlases".to_string()));
    assert!(
        icons::load_ready(
            &data,
            &icons::stamp(&game, "1.18", &f.icon_ids(), "").unwrap()
        )
        .is_none()
    );
    // Without the game's archive there is no stamp.
    assert!(icons::ensure(&dir.join("nowhere"), &data, "1.18", &f, "", &mut open).is_err());
}

#[test]
fn large_grid_blocks_to_small_ones() {
    // The carriage chest by the Church of Elleh, placed in the 1 km block.
    let (b, p) = to_level0(BlockId::from_parts(60, 10, 9, 2), [171.22, 105.83, -24.41]);
    assert_eq!(b, BlockId::from_parts(60, 42, 37, 0));
    assert!(
        (p[0] - 43.22).abs() < 0.01 && (p[2] - 103.59).abs() < 0.01,
        "{p:?}"
    );
    // A 512 m block: its origin is the corner of four small ones.
    let (b, p) = to_level0(BlockId::from_parts(60, 21, 18, 1), [-112.0, 0.0, -100.0]);
    assert_eq!(b, BlockId::from_parts(60, 42, 36, 0));
    assert!(
        (p[0] - 16.0).abs() < 0.01 && (p[2] - 28.0).abs() < 0.01,
        "{p:?}"
    );
    // Small blocks and other areas stay.
    let small = BlockId::from_parts(60, 42, 36, 0);
    assert_eq!(to_level0(small, [1.0, 2.0, 3.0]), (small, [1.0, 2.0, 3.0]));
    let dungeon = BlockId::from_parts(30, 0, 0, 0);
    assert_eq!(to_level0(dungeon, [1.0, 2.0, 3.0]).0, dungeon);
}

/// Where things of the large blocks stand on the map. The positions are the
/// layouts' own, the places those where the game's collision has its floor
/// (0.5 m under the chest, at the ladder's foot, 0.1 m over Radahn's feet):
/// 128 m farther east and north, where they stood before format 20, it has
/// none.
#[test]
fn large_grid_blocks_stand_on_the_ground() {
    let mapper = codex_core::coords::WorldMapper::new(vec![]);
    for (what, block, pos, floor) in [
        // m60_10_09_02, m60_42_37_00-AEG100_101_1000.
        (
            "the carriage chest by the Church of Elleh",
            (10, 9, 2),
            [171.2236, 105.8295, -24.4069],
            [3755.2, 6936.4],
        ),
        // m60_24_20_01, m60_49_41_00-AEG005_100_1000, ladder 1049411580.
        (
            "a ladder in Caelid",
            (24, 20, 1),
            [190.8732, 231.3, 131.2923],
            [5566.9, 6012.7],
        ),
        // m60_13_09_02, m60_52_38_00-c4730_9002.
        (
            "Starscourge Radahn",
            (13, 9, 2),
            [-433.688, 34.595, 106.308],
            [6222.3, 6805.7],
        ),
    ] {
        let (b, p) = to_level0(BlockId::from_parts(60, block.0, block.1, block.2), pos);
        assert!(p[0].abs() <= 128.0 && p[2].abs() <= 128.0, "{what}: {p:?}");
        let [x, y] = map_px(MapName::Overworld, &mapper.to_global(b, p).unwrap()).unwrap();
        assert!(
            (x - floor[0]).abs() < 0.1 && (y - floor[1]).abs() < 0.1,
            "{what}: {x} {y}"
        );
        assert_eq!(p[1], pos[1]);
    }
}

// --- rewards (phase B) ---------------------------------------------------------

use crate::emevd::tests::{build as emevd, i};

/// Map layouts and event scripts.
pub(crate) struct WithScripts {
    pub(crate) msbs: Fake,
    pub(crate) scripts: Vec<(&'static str, Vec<u8>)>,
}

impl Source for WithScripts {
    fn each_msb(&self, each: &mut crate::EachMsb) -> Result<()> {
        self.msbs.each_msb(each)
    }
    fn each_emevd(&self, each: &mut crate::EachScript) -> Result<()> {
        for (name, bytes) in &self.scripts {
            each(name, Ok(bytes.clone()));
        }
        Ok(())
    }
}

pub(crate) fn enemy(name: &'static str, pos: [f32; 3], entity: i32, npc: i32) -> P<'static> {
    P {
        name,
        kind: PART_ENEMY,
        pos,
        entity,
        npc,
        talk: 0,
    }
}

pub(crate) fn reward_params() -> GameParams {
    let mut p = params();
    // Golden Halberd (Tree Sentinel), Spirit Calling Bell (Renna),
    // Godrick's Great Rune and remembrance (one lot, chained rows), a lot
    // a treasure has (the church's smithing stone), a reward without a
    // place (a quest), Kalé's dying gift (flag 0).
    p.lots
        .insert(30100, row(530100, vec![slot(18050000, 2, 1)]));
    p.lots.insert(103900, row(60110, vec![slot(8920, 1, 1)]));
    p.lots.insert(10010, row(171, vec![slot(2900, 1, 1)]));
    p.lots.insert(10011, row(510010, vec![slot(2901, 1, 1)]));
    p.lots
        .insert(11001985, row(11007985, vec![slot(2901, 1, 1)]));
    p.lots.insert(110420, row(0, vec![slot(2901, 1, 1)]));
    // An empty row (a slot the game does not use).
    p.lots.insert(110430, row(510020, vec![]));
    p.npc_names.insert(32510000, 132510000);
    p.npc_names.insert(523360012, 133600);
    // The waterfall corpse's flag is a map fragment's.
    p.map_piece_flags.insert(1042367010);
    // Stormveil (m10_00) on the overworld.
    p.convs.push(ConvRow {
        src: (10, 0, 0),
        src_pos: [0.0, 0.0, 0.0],
        dst: (60, 41, 37),
        dst_pos: [0.0, 0.0, 0.0],
    });
    p
}

pub(crate) fn reward_source() -> WithScripts {
    let mut msbs = source();
    msbs.0.push((
        "m10_00_00_00",
        msb(
            &[],
            &[enemy(
                "c4750_9000",
                [-235.6, 73.8, 348.3],
                10000800,
                47500014,
            )],
        ),
    ));
    let common_func = emevd(&[
        // 90005860: X8 the boss, X16 the lot.
        (
            90005860,
            vec![
                i(4, 0, &[0, 0, 1], &[(4, 8, 4)]),
                i(2003, 36, &[0], &[(0, 16, 4)]),
            ],
        ),
        // 90005750: X0 the entity with the action button, X8 the lot.
        (
            90005750,
            vec![
                i(3, 24, &[0, 4350, 0], &[(8, 0, 4)]),
                i(2003, 36, &[0], &[(0, 8, 4)]),
            ],
        ),
        // 90005774: a quest's lot, no place.
        (
            90005774,
            vec![
                i(3, 0, &[0, 0], &[(4, 0, 4)]),
                i(2003, 36, &[0], &[(0, 4, 4)]),
            ],
        ),
    ]);
    let common = emevd(&[
        (0, vec![i(2000, 0, &[0, 1100, 9101, 10010, 0, 510010], &[])]),
        (
            1100,
            vec![
                i(3, 0, &[0, 0], &[(4, 0, 4)]),
                i(2003, 36, &[0], &[(0, 4, 4)]),
                i(2003, 36, &[0], &[(0, 8, 4)]),
            ],
        ),
    ]);
    let elleh_events = emevd(&[
        (
            0,
            vec![
                i(
                    2000,
                    6,
                    &[0, 90005860, 1042360800, 0, 1042360800, 0, 30100, 0],
                    &[],
                ),
                i(
                    2000,
                    6,
                    &[0, 90005750, 1042361710, 4350, 103900, 0, 0, 0, 0],
                    &[],
                ),
                i(2000, 6, &[0, 90005774, 7605, 11001985, 11001985], &[]),
                // The smithing stone's lot again, at the Finger Maiden's button,
                // and Kalé's flagless gift.
                i(2000, 0, &[0, 1042362700], &[]),
            ],
        ),
        (
            1042362700,
            vec![
                i(3, 24, &[0, 4350, 1042360701], &[]),
                i(2003, 36, &[1042360060], &[]),
                i(2003, 36, &[110420], &[]),
                i(2003, 36, &[110430], &[]),
            ],
        ),
    ]);
    let stormveil = emevd(&[(
        10002800,
        vec![
            i(2003, 11, &[1, 10000800, 0, 904750000], &[]),
            i(2003, 12, &[10000800, 16], &[]),
            i(2003, 66, &[0, 9101, 1], &[]),
        ],
    )]);
    WithScripts {
        msbs,
        scripts: vec![
            ("common_func", common_func),
            ("common", common),
            ("m10_00_00_00", stormveil),
            ("m60_42_36_00", elleh_events),
        ],
    }
}

fn built_rewards() -> ItemsFile {
    build(&reward_source(), &reward_params(), &names(), &mut |_, _| {}).unwrap()
}

#[test]
fn boss_npc_and_flag_rewards_are_placed_and_named() {
    let f = built_rewards();
    // The Tree Sentinel's Golden Halberd on the boss (research: 3700, 7249).
    let e = entry(&f, 530100);
    assert_eq!((e.source, e.kind), (EntrySource::Boss, Kind::Reward));
    assert_eq!(e.who.as_deref(), Some("Tree Sentinel"));
    assert_eq!(e.items[0].name, "Golden Halberd");
    assert_eq!((e.places[0].x, e.places[0].y), (Some(3699.9), Some(7249.2)));
    // Renna's bell at her spot by the church: an NPC gift, no name.
    let e = entry(&f, 60110);
    assert_eq!(
        (e.source, e.kind, e.who.as_deref()),
        (EntrySource::Npc, Kind::Reward, None)
    );
    assert_eq!((e.places[0].x, e.places[0].y), (Some(3677.5), Some(7210.9)));
    // Godrick by his defeated flag: his health bar's name, and both rows of
    // his lot as their own pickups at the boss.
    let rune = entry(&f, 171);
    let remembrance = entry(&f, 510010);
    for e in [rune, remembrance] {
        assert_eq!(e.source, EntrySource::Boss);
        assert_eq!(e.who.as_deref(), Some("Godrick the Grafted"));
        assert_eq!(e.places[0].block, "m10_00");
        assert_eq!(e.places[0].map, Some(MapName::Overworld));
        // His row in the game's params, for the details.
        assert_eq!(e.npc, Some(47500014));
    }
    assert_eq!((rune.lot, remembrance.lot), (10010, 10011));
    assert_eq!(rune.items.len(), 1, "the chained row is its own pickup");
}

#[test]
fn rewards_keep_treasures_and_count_what_is_left_out() {
    let f = built_rewards();
    let r = &f.stats.rewards;
    assert_eq!(r.script_files, 4);
    assert_eq!(r.scripts_unreadable, 0);
    assert!(r.table_mismatched.is_empty());
    assert_eq!(r.calls.get("90005860"), Some(&1));
    assert_eq!(r.calls.get("1100"), Some(&1));
    // Awards: halberd, bell, quest lot, Godrick's two lot arguments (the
    // second is 0), the smithing stone again, Kalé's gift, an empty row.
    assert_eq!(r.awards, 8);
    assert_eq!(r.awards_without_lot, 1);
    assert_eq!(r.pickups_flag_0, 1);
    assert_eq!(r.pickups_without_items, 1);
    assert!(!f.entries.iter().any(|e| e.flag == 510020));
    // The church's smithing stone stays a treasure.
    assert_eq!(r.pickups_in_phase_a, 1);
    let e = entry(&f, 1042367060);
    assert_eq!((e.source, e.kind), (EntrySource::Treasure, Kind::Ground));
    assert_eq!(e.places.len(), 1);
    // The quest's lot has no place: listed without a position, on the map
    // of the block whose script gives it.
    assert_eq!(r.unplaced_flags.get("the event names no place"), None);
    assert_eq!(r.listed_without_place, vec![11007985]);
    let e = entry(&f, 11007985);
    assert_eq!((e.source, e.kind), (EntrySource::Npc, Kind::Reward));
    assert_eq!(e.items[0].name, "Golden Rune [2]");
    assert_eq!(e.places.len(), 1);
    let p = &e.places[0];
    assert_eq!(
        (p.block.as_str(), p.map, p.x, p.y, p.dungeon.as_deref()),
        ("m60_42_36", Some(MapName::Overworld), None, None, None)
    );
    assert!(!e.has_position());
    assert_eq!(e.home(&f.dungeons), Some(MapName::Overworld));
    assert_eq!(f.stats.by_map.get("overworld_without_place"), Some(&1));
    assert_eq!(r.new_entries, 4);
    assert_eq!(f.stats.by_source.get("boss"), Some(&3));
    assert_eq!(f.stats.by_source.get("npc"), Some(&2));
    // The waterfall corpse's flag is a map fragment's.
    assert_eq!(entry(&f, 1042367010).source, EntrySource::MapFragment);
    assert_eq!(f.stats.by_source.get("map_fragment"), Some(&1));
    // Phase A is unchanged by the scripts.
    let a = built();
    for e in &a.entries {
        let b = entry(&f, e.flag);
        assert_eq!((&b.items, &b.places), (&e.items, &e.places), "{}", e.flag);
    }
    assert_eq!(f.entries.len(), a.entries.len() + 5);
}

#[test]
fn a_shared_events_reward_without_place_has_no_map() {
    // A quest's lot given by a shared event (`common`), and one whose event
    // names no place but a later award places it.
    let mut s = reward_source();
    s.scripts.push((
        "common",
        emevd(&[(
            0,
            vec![
                i(2000, 6, &[0, 90005774, 7606, 11001986, 11001986], &[]),
                i(2000, 6, &[0, 90005774, 7607, 103900, 103900], &[]),
            ],
        )]),
    ));
    let mut p = reward_params();
    p.lots
        .insert(11001986, row(11007986, vec![slot(2900, 1, 1)]));
    let f = build(&s, &p, &names(), &mut |_, _| {}).unwrap();
    let e = entry(&f, 11007986);
    assert_eq!(e.places[0].block, "common");
    assert_eq!((e.places[0].map, e.home(&f.dungeons)), (None, None));
    assert!(!e.has_position());
    assert_eq!(f.stats.by_map.get("without_place"), Some(&1));
    // Renna's bell keeps its place by the church.
    let e = entry(&f, 60110);
    assert!(e.has_position());
    assert_eq!(e.places.len(), 1);
    assert_eq!(
        f.stats.rewards.listed_without_place,
        vec![11007985, 11007986]
    );
}

#[test]
fn enemy_drops_name_their_enemy_and_unreadable_scripts_are_counted() {
    let mut s = reward_source();
    s.scripts.push(("m60_43_36_00", b"EVD\0broken".to_vec()));
    let f = build(&s, &reward_params(), &names(), &mut |_, _| {}).unwrap();
    assert_eq!(f.stats.rewards.scripts_unreadable, 1);
    assert_eq!(f.stats.rewards.new_entries, 4);
    // Kalé's one-time drop has no name in this list's texts; the source of
    // phase A drops is "enemy".
    let e = entry(&f, 400049);
    assert_eq!((e.source, e.who.as_deref()), (EntrySource::Enemy, None));
    // A list without scripts still builds (phase A only).
    let f = build(&source(), &reward_params(), &names(), &mut |_, _| {}).unwrap();
    assert_eq!(f.stats.rewards.script_files, 0);
    assert_eq!(f.stats.by_source.get("boss"), None);
}

// --- stage 22: texts from the game's memory, mods' files -------------------

/// The text files of [`names`] as the game holds them: by category.
fn game_texts() -> crate::GameTexts {
    let fmg = |t: &[(i32, Option<&str>)]| crate::fmg::tests::build(t);
    let mut t = crate::GameTexts::default();
    let mut put = |id: u32, bytes: Vec<u8>| {
        t.fmgs.insert(id, bytes);
    };
    put(
        10,
        fmg(&[
            (10100, Some("Smithing Stone [1]")),
            (10101, Some("Smithing Stone [2]")),
            (1190, Some("Silver-Pickled Fowl Foot")),
            (8920, Some("Kalé's Bell Bearing")),
            (2900, Some("Golden Rune [1]")),
            (2901, Some("Golden Rune [2]")),
        ]),
    );
    put(419, fmg(&[(2902, Some("[ERROR]Golden Rune [3]"))]));
    put(
        20,
        fmg(&[
            (10100, Some("Strengthens armaments to +3")),
            (2900, Some("Use to gain runes")),
            (1190, Some("%null%")),
        ]),
    );
    put(
        24,
        fmg(&[
            (10100, Some("A made-up pebble.\r\nFor made-up forging.")),
            (8920, Some("[ERROR]")),
            (9999, Some("Never listed")),
        ]),
    );
    put(
        312,
        fmg(&[(18050000, Some("Halberd of the Tree Sentinels."))]),
    );
    put(11, fmg(&[(18050000, Some("Golden Halberd"))]));
    put(19, fmg(&[(30000, Some("Tombsward Catacombs"))]));
    put(
        18,
        fmg(&[
            (904750000, Some("Godrick the Grafted")),
            (132510000, Some("Tree Sentinel")),
            (133600, Some("Finger Maiden")),
        ]),
    );
    // A damaged description file costs only its descriptions.
    put(37, b"not an fmg".to_vec());
    // A category the item list does not use is ignored.
    put(1, fmg(&[(1, Some("Talk"))]));
    t
}

#[test]
fn texts_from_the_games_memory_equal_the_files() {
    let texts = game_texts();
    assert!(texts.is_complete());
    let game = Names::from_game(&texts).unwrap();
    let files = names();
    let (compared, differ) = game.diff(&files, 20);
    assert!(compared >= 15, "{compared}");
    assert_eq!(differ, Vec::<String>::new());
    // A mod's text in the game's memory is what the list shows.
    let mut modded = texts.clone();
    modded.fmgs.insert(
        10,
        crate::fmg::tests::build(&[(10100, Some("Mod Stone")), (310, Some("Mod Item"))]),
    );
    let game = Names::from_game(&modded).unwrap();
    assert_eq!(
        game.goods.get(&10100).map(String::as_str),
        Some("Mod Stone")
    );
    assert_eq!(game.goods.get(&310).map(String::as_str), Some("Mod Item"));
    let (_, differ) = game.diff(&files, 3);
    assert_eq!(differ.len(), 3, "{differ:?}");
    assert!(
        differ[0].starts_with("GoodsName 310: Mod Item | (none)"),
        "{differ:?}"
    );
    assert_ne!(texts.hash(), modded.hash());
    assert_eq!(texts.hash(), game_texts().hash());
}

#[test]
fn texts_not_understood_fall_back_to_the_files() {
    // Without the item names the memory's texts are not used.
    let mut texts = game_texts();
    texts.fmgs.remove(&19);
    assert!(!texts.is_complete());
    let mut broken = game_texts();
    broken.fmgs.insert(10, b"not an fmg".to_vec());
    assert!(Names::from_game(&broken).is_err());
    let mut none = game_texts();
    none.fmgs.remove(&10);
    none.fmgs.remove(&11);
    assert!(Names::from_game(&none).is_err());
}

#[test]
fn the_fingerprint_follows_the_texts_and_the_mods_files() {
    use codex_map::mods::ModFiles;
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("codex-items-tests")
        .join("fingerprint");
    let _ = std::fs::remove_dir_all(&dir);
    let game = dir.join("game");
    std::fs::create_dir_all(&game).unwrap();
    for name in ["Data0", "Data2"] {
        for ext in ["bhd", "bdt"] {
            std::fs::write(game.join(format!("{name}.{ext}")), b"x").unwrap();
        }
    }
    let p = params();
    let fp = |sources: Sources| fingerprint(&game, &p, "1.16.1", sources).unwrap();
    let plain = fp(Sources::archives("engus"));
    // No mod folders, or folders without files of the kinds read: as
    // without mods (a list built before stays good).
    let empty = dir.join("mod-empty");
    std::fs::create_dir_all(empty.join("parts")).unwrap();
    std::fs::write(empty.join("parts/wp_a_0100.partsbnd.dcx"), b"model").unwrap();
    let none = ModFiles::scan(std::slice::from_ref(&empty));
    let with = |mods: &ModFiles, texts: Option<&crate::GameTexts>| {
        fp(Sources {
            mods,
            texts,
            lang: "engus",
        })
    };
    assert_eq!(with(&none, None), plain);
    // A map layout of a mod's changes it; so does a change of that file.
    let a = dir.join("mod-a");
    std::fs::create_dir_all(a.join("map/MapStudio")).unwrap();
    std::fs::write(a.join("map/MapStudio/m60_42_36_00.msb.dcx"), b"one").unwrap();
    let mods_a = ModFiles::scan(std::slice::from_ref(&a));
    let fp_a = with(&mods_a, None);
    assert_ne!(fp_a, plain);
    std::fs::write(a.join("map/MapStudio/m60_42_36_00.msb.dcx"), b"three").unwrap();
    assert_ne!(with(&ModFiles::scan(std::slice::from_ref(&a)), None), fp_a);
    // The texts from the game's memory: their content counts.
    let texts = game_texts();
    let fp_t = with(&none, Some(&texts));
    assert_ne!(fp_t, plain);
    let mut other = game_texts();
    other
        .fmgs
        .insert(10, crate::fmg::tests::build(&[(10100, Some("Mod Stone"))]));
    assert_ne!(with(&none, Some(&other)), fp_t);
    // A mod's text file counts when the files are read, and beside the
    // memory's texts too: what it lacks comes from the game's own files.
    let m = dir.join("mod-msg");
    std::fs::create_dir_all(m.join("msg/engus")).unwrap();
    std::fs::write(m.join("msg/engus/item_dlc02.msgbnd.dcx"), b"texts").unwrap();
    let mods_m = ModFiles::scan(&[m]);
    assert_ne!(with(&mods_m, None), plain);
    assert_ne!(with(&mods_m, Some(&texts)), fp_t);
    // Another language's text files do not count.
    assert_eq!(
        fingerprint(
            &game,
            &p,
            "1.16.1",
            Sources {
                mods: &mods_m,
                texts: None,
                lang: "deude"
            }
        )
        .unwrap(),
        fingerprint(&game, &p, "1.16.1", Sources::archives("deude")).unwrap()
    );
}

// --- fights and blocks tied to the map from the other side (stage 24b) ------

/// Raya Lucaria with Rennala's two forms (two characters, two rows) and a
/// boss with a helper that has no bar; the Godskin Duo's one bar with the
/// two that share it.
fn fight_source() -> WithScripts {
    let mut s = reward_source();
    s.msbs.0.push((
        "m14_00_00_00",
        msb(
            &[],
            &[
                enemy("c2030_9000", [0.0; 3], 14000801, 20300024),
                enemy("c2031_9000", [10.0, 0.0, 10.0], 14000800, 20310024),
            ],
        ),
    ));
    s.msbs.0.push((
        "m13_00_00_00",
        msb(
            &[],
            &[
                enemy("c3560_9000", [0.0; 3], 13000850, 35600972),
                enemy("c3560_9001", [1.0, 0.0, 1.0], 13000851, 35600172),
                enemy("c3570_9000", [2.0, 0.0, 2.0], 13000852, 35700172),
            ],
        ),
    ));
    let common = emevd(&[
        (
            0,
            vec![
                i(2000, 0, &[0, 1100, 9101, 10010, 0, 510010], &[]),
                i(2000, 0, &[1, 1100, 9118, 10020, 0, 0], &[]),
                i(2000, 0, &[2, 1100, 9116, 10030, 0, 0], &[]),
            ],
        ),
        (
            1100,
            vec![
                i(3, 0, &[0, 0], &[(4, 0, 4)]),
                i(2003, 36, &[0], &[(0, 4, 4)]),
                i(2003, 36, &[0], &[(0, 8, 4)]),
            ],
        ),
    ]);
    let raya = emevd(&[
        (
            14002810,
            vec![
                i(1003, 2, &[0, 14000800], &[]),
                i(2003, 11, &[1, 14000801, 0, 902030000], &[]),
            ],
        ),
        (
            14002811,
            vec![
                i(1003, 2, &[0, 14000800], &[]),
                i(2003, 11, &[1, 14000800, 0, 902030000], &[]),
            ],
        ),
        (
            14002800,
            vec![
                i(2003, 12, &[14000800, 16], &[]),
                i(2003, 69, &[0, 14000800, 1], &[]),
                i(2003, 66, &[0, 9118, 1], &[]),
            ],
        ),
    ]);
    let azula = emevd(&[
        (
            13002860,
            vec![
                i(1003, 2, &[0, 13000850], &[]),
                i(2003, 11, &[1, 13000850, 0, 903575000], &[]),
            ],
        ),
        (
            13002850,
            vec![
                i(2004, 4, &[13000851, 0], &[]),
                i(2004, 4, &[13000852, 0], &[]),
                i(2003, 12, &[13000850, 16], &[]),
                i(2003, 66, &[0, 13000850, 1], &[]),
                i(2003, 66, &[0, 9116, 1], &[]),
            ],
        ),
    ]);
    s.scripts.retain(|x| x.0 != "common");
    s.scripts.push(("common", common));
    s.scripts.push(("m14_00_00_00", raya));
    s.scripts.push(("m13_00_00_00", azula));
    s
}

fn fight_params() -> GameParams {
    let mut p = reward_params();
    p.lots.insert(10020, row(197, vec![slot(2900, 1, 1)]));
    p.lots.insert(10030, row(510160, vec![slot(2901, 1, 1)]));
    // The second form's row has the name; the duo's bar row has the
    // duo's, the two that share it are named by their kind.
    p.npc_names.insert(20310024, 902030000);
    p.npc_names.insert(35600972, 903575000);
    for block in [14, 13] {
        p.convs.push(ConvRow {
            src: (block, 0, 0),
            src_pos: [0.0, 0.0, 0.0],
            dst: (60, 40, 40),
            dst_pos: [0.0, 0.0, 0.0],
        });
    }
    p
}

fn fight_names() -> Names {
    let mut n = names();
    for (id, name) in [
        (902030000, "Rennala, Queen of the Full Moon"),
        (903575000, "Godskin Duo"),
        (903570000, "Godskin Noble"),
        // The Apostle's kind has a placeholder here: no name.
        (903560000, "DLC dummy"),
    ] {
        n.npcs.insert(id, name.to_string());
    }
    n
}

#[test]
fn a_boss_s_fight_lists_each_form_and_who_shares_its_bar() {
    let f = build(
        &fight_source(),
        &fight_params(),
        &fight_names(),
        &mut |_, _| {},
    )
    .unwrap();
    // Rennala: two characters under one name, one after the other.
    let e = entry(&f, 197);
    assert_eq!(e.who.as_deref(), Some("Rennala, Queen of the Full Moon"));
    assert_eq!(e.npc, Some(20310024));
    assert_eq!(
        e.fight
            .iter()
            .map(|m| (m.name.as_deref(), m.npc, m.phase, m.shares))
            .collect::<Vec<_>>(),
        vec![
            (Some("Rennala, Queen of the Full Moon"), 20300024, 1, false),
            (Some("Rennala, Queen of the Full Moon"), 20310024, 2, false),
        ]
    );
    // The duo: the bar, and the two killed with it, named by their kind
    // where the game has a name for it.
    let e = entry(&f, 510160);
    assert_eq!(
        e.fight
            .iter()
            .map(|m| (m.name.as_deref(), m.npc, m.phase, m.shares))
            .collect::<Vec<_>>(),
        vec![
            (Some("Godskin Duo"), 35600972, 1, false),
            (None, 35600172, 1, true),
            (Some("Godskin Noble"), 35700172, 1, true),
        ]
    );
    // A fight of one has no list; in the file the field is left out.
    let e = entry(&f, 510010);
    assert!(e.fight.is_empty());
    let json = serde_json::to_string(e).unwrap();
    assert!(!json.contains("fight"), "{json}");
}

#[test]
fn a_block_tied_to_the_map_only_from_the_other_side_follows_that_row_back() {
    // Stormveil is on the map; a row of Stormveil leads to the chapel
    // (m10_01), none leads from it.
    let mut p = reward_params();
    p.convs.push(ConvRow {
        src: (10, 0, 0),
        src_pos: [100.0, 0.0, 50.0],
        dst: (10, 1, 0),
        dst_pos: [20.0, 0.0, 30.0],
    });
    let at = |p: &GameParams, block: u8, pos: [f32; 3]| {
        let g = p
            .mapper()
            .to_global(BlockId::from_parts(10, block, 0, 0), pos)
            .unwrap();
        (g.grid_area, g.x, g.z)
    };
    let stormveil = at(&p, 0, [100.0, 0.0, 50.0]);
    let chapel = at(&p, 1, [20.0, 0.0, 30.0]);
    assert_eq!(chapel, stormveil);
    // 10 m east of that point in the chapel is 10 m east on the map.
    let east = at(&p, 1, [30.0, 0.0, 30.0]);
    assert_eq!(east, (60, chapel.1 + 10.0, chapel.2));
    // A block with a row of its own keeps it; rows to the open world are
    // not turned round.
    let before = p.convs.len();
    p.convs.push(ConvRow {
        src: (10, 1, 0),
        src_pos: [0.0; 3],
        dst: (60, 41, 37),
        dst_pos: [5.0, 0.0, 5.0],
    });
    assert_eq!(
        at(&p, 1, [0.0; 3]),
        (60, 41.0 * 256.0 + 5.0, 37.0 * 256.0 + 5.0)
    );
    assert_eq!(p.convs.len(), before + 1);
}

#[test]
fn a_boss_without_a_name_of_its_own_takes_its_health_bar_s() {
    // The Mountaintops' two Erdtree Avatars: the reward's entity has a row
    // without a name, and the bar is shown for another entity by an event
    // that checks no flag of the fight.
    let mut s = fight_source();
    s.msbs.0.push((
        "m60_52_56_00",
        msb(&[], &[enemy("c4810_9000", [0.0; 3], 1052560800, 48100150)]),
    ));
    let common = emevd(&[
        (0, vec![i(2000, 0, &[0, 1100, 9130, 10040, 0, 0], &[])]),
        (
            1100,
            vec![
                i(3, 0, &[0, 0], &[(4, 0, 4)]),
                i(2003, 36, &[0], &[(0, 4, 4)]),
                i(2003, 36, &[0], &[(0, 8, 4)]),
            ],
        ),
    ]);
    let avatars = emevd(&[
        (
            1052562815,
            vec![i(2003, 11, &[1, 1052560803, 0, 904810601], &[])],
        ),
        (
            1052562800,
            vec![
                i(2003, 12, &[1052560800, 16], &[]),
                i(2003, 66, &[0, 9130, 1], &[]),
            ],
        ),
    ]);
    s.scripts.retain(|x| x.0 != "common");
    s.scripts.push(("common", common));
    s.scripts.push(("m60_52_56_00", avatars));
    let mut p = fight_params();
    p.lots.insert(10040, row(65050, vec![slot(2900, 1, 1)]));
    let mut n = fight_names();
    n.npcs.insert(904810601, "Erdtree Avatar".to_string());
    let f = build(&s, &p, &n, &mut |_, _| {}).unwrap();
    let e = entry(&f, 65050);
    assert_eq!(e.source, EntrySource::Boss);
    assert_eq!(e.who.as_deref(), Some("Erdtree Avatar"));
    assert_eq!(e.npc, Some(48100150));
    // Two names in the block: none is taken.
    let mut fights = crate::fights::Fights::default();
    for (name, block) in [(1, "a"), (1, "a"), (2, "b"), (3, "b"), (0, "c")] {
        fights.bars.push(crate::fights::Bar {
            block: block.into(),
            name,
            ..Default::default()
        });
    }
    assert_eq!(fights.only_name("a"), Some(1));
    assert_eq!(fights.only_name("b"), None);
    assert_eq!(fights.only_name("c"), None);
}

#[test]
fn a_boss_reward_that_names_no_boss_is_the_one_boss_s_of_its_block() {
    // A second defeat event of the block gives a lot for an entity no
    // layout has (the second reward of Auriza Hero's Grave).
    let mut s = fight_source();
    let more = emevd(&[(
        14002890,
        vec![
            i(2003, 12, &[14000899, 16], &[]),
            i(2003, 36, &[10050], &[]),
        ],
    )]);
    s.scripts.push(("m14_00_00_00", more));
    let mut p = fight_params();
    p.lots.insert(10050, row(14007100, vec![slot(2900, 1, 1)]));
    let f = build(&s, &p, &fight_names(), &mut |_, _| {}).unwrap();
    let boss = entry(&f, 197);
    let e = entry(&f, 14007100);
    assert_eq!(e.source, EntrySource::Boss);
    assert_eq!(e.who.as_deref(), Some("Rennala, Queen of the Full Moon"));
    assert_eq!(e.places, boss.places);
    // Placed with its boss: not among those listed without a marker.
    assert!(!f.stats.rewards.listed_without_place.contains(&14007100));
    assert!(
        e.places
            .iter()
            .any(|p| p.x.is_some() || p.dungeon.is_some())
    );
}

#[test]
fn single_icons_are_cut_once_and_again_after_a_change() {
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("codex-items-tests")
        .join("one-icons");
    let _ = std::fs::remove_dir_all(&dir);
    let game = dir.join("game");
    let data = dir.join("data");
    std::fs::create_dir_all(&game).unwrap();
    std::fs::write(game.join("Data0.bhd"), b"index").unwrap();
    std::fs::write(game.join("Data0.bdt"), b"data").unwrap();
    let stamp = icons::one_stamp(&game, "1.16.1", "").unwrap();
    let cache = icons::OneIcons::open(&data, &stamp).unwrap();
    let src = FakeIcons {
        size: 160,
        lost: vec![77],
    };
    assert!(cache.cached(10040).is_none());
    let png = cache.cut(&src, 10040).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    // 128 px a side.
    assert_eq!(&png[16..20], &128u32.to_be_bytes());
    assert_eq!(cache.cached(10040), Some(png.clone()));
    let file = data.join("icons").join("one").join("10040.png");
    assert!(file.exists());
    // What the game does not have, and what no icon id can be.
    assert!(cache.cut(&src, 77).is_err());
    assert!(cache.cut(&src, 0).is_err());
    assert!(cache.cut(&src, 70_000).is_err());
    let odd = FakeIcons {
        size: 0,
        lost: vec![],
    };
    assert!(cache.cut(&odd, 5).is_err());
    // The same game: kept; a game update or a mod's menu files: cut anew.
    let again = icons::OneIcons::open(&data, &stamp).unwrap();
    assert_eq!(again.cached(10040), Some(png));
    let modded = icons::one_stamp(&game, "1.16.1", "menu:1:2").unwrap();
    assert_ne!(modded, stamp);
    let updated = icons::OneIcons::open(&data, &modded).unwrap();
    assert!(updated.cached(10040).is_none());
    assert!(!file.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// --- gathered and mined pickups, the enemy table, altar forms (stage 43) ----

fn gather_params() -> GameParams {
    let mut p = params();
    // A plant that grows back, a glovewort (limited), an asset whose lot
    // has no row.
    p.asset_pickups.insert(
        99651,
        AssetPickup {
            lot: 997000,
            limited: false,
        },
    );
    p.asset_pickups.insert(
        99920,
        AssetPickup {
            lot: 997010,
            limited: true,
        },
    );
    p.asset_pickups.insert(
        99999,
        AssetPickup {
            lot: 997020,
            limited: true,
        },
    );
    p.lots.insert(997000, row(0, vec![slot(2900, 1, 1)]));
    p.lots.insert(997010, row(0, vec![slot(10101, 1, 1)]));
    // The next row is not the asset's: an asset gives its own row only.
    p.lots.insert(997011, row(0, vec![slot(2901, 1, 1)]));
    // The enemy table: a chain whose second row has a flag (the drop the
    // game gives once), its first a random drop.
    p.enemy_lots.insert(500, row(0, vec![slot(2900, 1, 1)]));
    p.enemy_lots
        .insert(501, row(12347000, vec![slot(10100, 1, 1)]));
    p.npc_enemy_lots.insert(77000000, 500);
    p
}

fn gather_source() -> Fake {
    Fake(vec![
        (
            "m30_00_00_00",
            msb(&[], &[asset("AEG099_920_9001", [1.0, 2.0, 3.0])]),
        ),
        (
            "m60_42_36_00",
            msb(
                &[],
                &[
                    asset("AEG099_651_9000", [10.0, 90.0, 10.0]),
                    asset("AEG099_651_9001", [20.0, 90.0, 10.0]),
                    asset("AEG099_920_9000", [30.0, 90.0, 10.0]),
                    asset("AEG099_999_9000", [40.0, 90.0, 10.0]),
                    // Not a pickup: no row of its model.
                    asset("AEG099_610_9000", [35.1, 79.7, -126.4]),
                    enemy("c1000_9000", [50.0, 90.0, 10.0], 0, 77000000),
                ],
            ),
        ),
    ])
}

#[test]
fn gathered_pickups_are_listed_once_each_or_per_block_when_they_grow_back() {
    assert_eq!(model_number("AEG099_651"), Some(99651));
    assert_eq!(model_number("AEG463_810"), Some(463810));
    assert_eq!(model_number("c1000"), None);
    let f = build(&gather_source(), &gather_params(), &names(), &mut |_, _| {}).unwrap();
    let gathered: Vec<&ItemEntry> = f
        .entries
        .iter()
        .filter(|e| e.source == EntrySource::Gathering)
        .collect();
    // The glovewort outside and in the catacomb, the plants' one entry.
    assert_eq!(gathered.len(), 3, "{gathered:?}");
    assert!(
        gathered
            .iter()
            .all(|e| is_gathered_key(e.flag) && e.kind == Kind::Gathered)
    );
    let glove: Vec<&&ItemEntry> = gathered.iter().filter(|e| e.lot == 997010).collect();
    assert_eq!(glove.len(), 2);
    for e in &glove {
        assert!(!e.respawns);
        assert_eq!(e.places.len(), 1);
        // Its own row only, not the next one.
        assert_eq!(e.items.len(), 1);
        assert_eq!(e.items[0].name, "Smithing Stone [2]");
    }
    assert!(glove.iter().any(
        |e| e.asset.as_deref() == Some("m60_42_36_00/AEG099_920_9000") && e.places[0].x.is_some()
    ));
    assert!(
        glove.iter().any(
            |e| e.places[0].dungeon.as_deref() == Some("m30_00") && e.places[0].inner.is_some()
        )
    );
    let plants = gathered.iter().find(|e| e.lot == 997000).unwrap();
    assert!(plants.respawns);
    assert_eq!(plants.places.len(), 2);
    assert_eq!(plants.asset, None);
    // Their keys are no game flags: the DLL never reads them.
    assert!(f.flags().iter().all(|&k| !is_gathered_key(k)));
    let g = &f.stats.gathering;
    assert_eq!(
        (
            g.assets,
            g.without_lot_row,
            g.limited,
            g.respawning,
            g.respawning_entries
        ),
        (5, 1, 2, 2, 1)
    );
    assert_eq!(g.limited_by_item.get("Smithing Stone [2]"), Some(&2));
    // The file reads back.
    let back: ItemsFile = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert_eq!(back.entries.len(), f.entries.len());
    assert_eq!(f.format, FORMAT);
}

#[test]
fn pickups_that_grow_back_inside_a_dungeon_are_listed_each_at_its_spot() {
    // Two plants of one kind in the catacomb (the forges' Gas Stones, the
    // gaols' Frozen Maggots): an entry each, with its own spot inside.
    let mut source = gather_source();
    source.0[0].1 = msb(
        &[],
        &[
            asset("AEG099_920_9001", [1.0, 2.0, 3.0]),
            asset("AEG099_651_9000", [5.0, 2.0, 3.0]),
            asset("AEG099_651_9001", [25.0, 2.0, 30.0]),
        ],
    );
    let f = build(&source, &gather_params(), &names(), &mut |_, _| {}).unwrap();
    let inside: Vec<&ItemEntry> = f
        .entries
        .iter()
        .filter(|e| {
            e.lot == 997000
                && e.places
                    .iter()
                    .any(|p| p.dungeon.as_deref() == Some("m30_00"))
        })
        .collect();
    assert_eq!(inside.len(), 2, "{inside:?}");
    for e in &inside {
        assert!(e.respawns && is_gathered_key(e.flag) && e.kind == Kind::Gathered);
        assert_eq!(e.places.len(), 1);
        assert!(e.places[0].inner.is_some());
        // Never read: no asset, no instance for the geometry reader.
        assert_eq!((e.asset.as_deref(), e.instance), (None, None));
    }
    assert_ne!(inside[0].places[0].inner, inside[1].places[0].inner);
    assert_ne!(inside[0].flag, inside[1].flag);
    // Outside, the block's two plants stay one entry.
    let outside: Vec<&ItemEntry> = f
        .entries
        .iter()
        .filter(|e| e.lot == 997000 && e.places.iter().all(|p| p.dungeon.is_none()))
        .collect();
    assert_eq!(outside.len(), 1);
    assert_eq!(outside[0].places.len(), 2);
    let g = &f.stats.gathering;
    assert_eq!(
        (g.respawning, g.respawning_entries, g.respawning_inside),
        (4, 3, 2)
    );
    assert_eq!(g.respawning_inside_by_item.get("Torch"), None);
    assert_eq!(g.respawning_inside_by_item.values().sum::<usize>(), 2);
    // The geometry reader's table holds the limited ones only.
    let t = crate::geom::Table::new(&f.entries);
    assert_eq!(t.len(), 2);
}

/// Plants inside a rock are no spot of their group; the keys stay.
#[test]
fn plants_nobody_can_pick_are_left_out() {
    let mut p = gather_params();
    let row = p.asset_pickups[&99651];
    p.asset_pickups.insert(99720, row);
    let list = |inside: &'static str| {
        let parts = [
            asset("AEG099_720_9001", [10.0, 90.0, 10.0]),
            asset(inside, [20.0, 90.0, 10.0]),
            asset("AEG099_920_9000", [30.0, 90.0, 10.0]),
        ];
        let source = Fake(vec![("m60_43_34_00", msb(&[], &parts))]);
        build(&source, &p, &names(), &mut |_, _| {}).unwrap()
    };
    let (all, without) = (list("AEG099_720_9002"), list("AEG099_720_9088"));
    let of = |f: &ItemsFile| -> Vec<(u32, usize)> {
        let gathered = f.entries.iter().filter(|e| e.kind == Kind::Gathered);
        gathered.map(|e| (e.flag, e.places.len())).collect()
    };
    let (a, b) = (of(&all), of(&without));
    assert_eq!(a.len(), 2);
    for ((key, places), (kept, left)) in a.iter().zip(&b) {
        assert_eq!(key, kept);
        assert!(*left == if *places == 2 { 1 } else { *places });
    }
    assert_eq!(without.stats.gathering.out_of_reach, 1);
    assert_eq!(all.stats.gathering.out_of_reach, 0);
}

/// The first plant of a group and one with an entry of its own can be left
/// out too: no key moves, and no entry is without a place.
#[test]
fn plants_left_out_take_their_keys_with_them() {
    let mut p = gather_params();
    let row = p.asset_pickups[&99651];
    for id in [99720, 99780] {
        p.asset_pickups.insert(id, row);
    }
    let list = |plant: &'static str, crystal: &'static str| {
        let first = [
            asset(plant, [10.0, 90.0, 10.0]),
            asset("AEG099_720_9001", [20.0, 90.0, 10.0]),
        ];
        let tunnel = [
            asset(crystal, [5.0, 2.0, 3.0]),
            asset("AEG099_780_9001", [25.0, 2.0, 30.0]),
        ];
        let source = Fake(vec![
            ("m60_43_34_00", msb(&[], &first)),
            ("m32_02_00_00", msb(&[], &tunnel)),
        ]);
        let f = build(&source, &p, &names(), &mut |_, _| {}).unwrap();
        let gathered = f.entries.iter().filter(|e| e.kind == Kind::Gathered);
        let of: Vec<_> = gathered
            .map(|e| (e.flag, e.places.len(), e.respawns))
            .collect();
        (of, f.stats.gathering)
    };
    let (all, a) = list("AEG099_720_9002", "AEG099_780_9007");
    let (left, b) = list("AEG099_720_9088", "AEG099_780_9075");
    let [group, crystal, other] = all[..] else {
        panic!("{all:?}");
    };
    assert_eq!((group.1, crystal.1, other.1), (2, 1, 1));
    assert_eq!(left, [(group.0, 1, group.2), other]);
    assert_eq!((a.out_of_reach, b.out_of_reach), (0, 2));
    assert_eq!((a.respawning_entries, b.respawning_entries), (3, 2));
}

#[test]
fn limited_gathered_pickups_keep_their_layout_instance() {
    // The catacomb's glovewort has InstanceID 9003 though its name ends
    // in 9001 (some layouts number them apart).
    let mut source = gather_source();
    crate::msb::tests::set_instance(&mut source.0[0].1, 0, 9003);
    let f = build(&source, &gather_params(), &names(), &mut |_, _| {}).unwrap();
    let by_asset = |a: &str| {
        f.entries
            .iter()
            .find(|e| e.asset.as_deref() == Some(a))
            .unwrap()
    };
    let outside = by_asset("m60_42_36_00/AEG099_920_9000");
    let inside = by_asset("m30_00_00_00/AEG099_920_9001");
    assert_eq!(
        (outside.instance, inside.instance),
        (Some(9000), Some(9003))
    );
    // Plants that grow back have none.
    let plants = f.entries.iter().find(|e| e.lot == 997000).unwrap();
    assert_eq!(plants.instance, None);
    let g = &f.stats.gathering;
    assert_eq!(g.instance_not_suffix, 1);
    assert_eq!(g.instance_examples, ["m30_00_00_00/AEG099_920_9001 9003"]);
    // The geometry save's records name them by tile, model and instance.
    let t = crate::geom::Table::new(&f.entries);
    assert_eq!((t.len(), t.tiles()), (2, 2));
    assert_eq!(t.key(0x3C2A_2400, 10_099_920, 9000), Some(outside.flag));
    assert_eq!(t.key(0x1E00_0000, 10_099_920, 9003), Some(inside.flag));
    assert_eq!(t.key(0x1E00_0000, 10_099_920, 9001), None);
    assert_eq!(t.key(0x3C2A_2400, 10_099_651, 9000), None);
    assert!(t.has_tile(0x1E00_0000) && !t.has_tile(0x2000_0000));
    assert!(t.has_model(10_099_920) && !t.has_model(10_099_651));
}

#[test]
fn an_enemy_tables_drop_with_a_flag_is_listed_where_its_enemy_stands() {
    let f = build(&gather_source(), &gather_params(), &names(), &mut |_, _| {}).unwrap();
    let e = entry(&f, 12347000);
    assert_eq!((e.kind, e.source), (Kind::Enemy, EntrySource::Enemy));
    assert_eq!(e.lot, 501);
    assert_eq!(e.npc, Some(77000000));
    // The flagged row's item, not the random first row's.
    assert_eq!(e.items.len(), 1);
    assert_eq!(e.items[0].name, "Smithing Stone [1]");
    assert_eq!(e.places.len(), 1);
    assert_eq!(e.places[0].block, "m60_42_36");
    assert_eq!(f.stats.enemy_table_drops, 1);
    assert_eq!(f.stats.enemy_table_drops_known, 0);
    assert_eq!(
        enemy_lot_flags(&gather_params().enemy_lots, 500),
        vec![(501, 12347000)]
    );
    assert!(enemy_lot_flags(&gather_params().enemy_lots, 501).len() == 1);
    assert!(enemy_lot_flags(&gather_params().enemy_lots, 9).is_empty());
}

#[test]
fn an_altars_forms_of_one_weapon_are_left_out() {
    let mut src = reward_source();
    // The altar's button (Renna's asset here) hands out one weapon at
    // three levels, and something else.
    src.scripts.push((
        "m60_42_36_00",
        emevd(&[
            (0, vec![i(2000, 0, &[0, 1042362710], &[])]),
            (
                1042362710,
                vec![
                    i(3, 24, &[0, 4350, 1042361710], &[]),
                    i(2003, 36, &[1042360400], &[]),
                    i(2003, 36, &[1042360410], &[]),
                    i(2003, 36, &[1042360420], &[]),
                    i(2003, 36, &[1042360430], &[]),
                ],
            ),
        ]),
    ));
    let mut p = reward_params();
    for (n, lot) in [1042360400, 1042360410, 1042360420].into_iter().enumerate() {
        p.lots.insert(
            lot,
            row(
                1042367400 + 10 * n as u32,
                vec![slot(18050000 + n as i32, 2, 1)],
            ),
        );
    }
    p.lots
        .insert(1042360430, row(1042367430, vec![slot(10101, 1, 1)]));
    let f = build(&src, &p, &names(), &mut |_, _| {}).unwrap();
    for flag in [1042367400, 1042367410, 1042367420] {
        assert!(f.entries.iter().all(|e| e.flag != flag), "{flag}");
        assert!(f.stats.rewards.altar_forms.contains(&flag));
    }
    let kept = entry(&f, 1042367430);
    assert_eq!(kept.items[0].name, "Smithing Stone [2]");
    assert_eq!(f.stats.rewards.altar_forms.len(), 3);
}

#[test]
fn a_boss_the_events_move_in_stands_at_their_point() {
    // Hoarah Loux: his part hides under the arena; the point his event
    // moves him to is where he is fought (stage 50c).
    let msb = msb::Msb {
        parts: Vec::new(),
        treasures: Vec::new(),
        regions: vec![
            msb::Region {
                entity: 11052814,
                pos: [0.0, 0.0, 0.0],
            },
            msb::Region {
                entity: 11052815,
                pos: [1.0, 2.0, 3.0],
            },
        ],
        jumps: Vec::new(),
        yaws: Vec::new(),
        scales: Vec::new(),
        objacts: Vec::new(),
    };
    assert_eq!(stands_at(11050800, &msb), Some([1.0, 2.0, 3.0]));
    // Any other enemy keeps its own place; a layout without the point too.
    assert_eq!(stands_at(11050801, &msb), None);
    let empty = msb::Msb {
        regions: Vec::new(),
        ..msb
    };
    assert_eq!(stands_at(11050800, &empty), None);
    // The Crucible Knight of Redmane's plaza: fought on the arena's
    // floor, not on the wall he waits on (stage 50e).
    let redmane = msb::Msb {
        regions: vec![msb::Region {
            entity: 1051362299,
            pos: [4.0, 5.0, 6.0],
        }],
        ..empty
    };
    assert_eq!(stands_at(1051360800, &redmane), Some([4.0, 5.0, 6.0]));
}

// --- files that cannot be read ----------------------------------------------

/// A source whose event script `common` cannot be read, or is not
/// understood.
struct WithBadScript {
    inner: WithScripts,
    unread: bool,
}

impl Source for WithBadScript {
    fn each_msb(&self, each: &mut crate::EachMsb) -> Result<()> {
        self.inner.each_msb(each)
    }
    fn each_emevd(&self, each: &mut crate::EachScript) -> Result<()> {
        if self.unread {
            each("common", Err("in use".into()));
        } else {
            each("common", Ok(b"another format".to_vec()));
        }
        self.inner.each_emevd(each)
    }
    fn unread(&self) -> Vec<String> {
        self.unread
            .then(|| "common.emevd".to_string())
            .into_iter()
            .collect()
    }
}

/// A list built without a file that could not be read serves this evening
/// and is built again at the next start; a file that is only not understood
/// does not make every start build again. Both are named.
#[test]
fn a_list_built_without_a_file_is_built_again() {
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("codex-items-tests")
        .join("unread");
    let _ = std::fs::remove_dir_all(&dir);
    let (params, names) = (reward_params(), names());
    let mut builds = Vec::new();
    for unread in [true, false] {
        let source = WithBadScript {
            inner: reward_source(),
            unread,
        };
        let mut file = build(&source, &params, &names, &mut |_, _| {}).unwrap();
        keep(&dir, &mut file, "fp", &source).unwrap();
        assert!(!file.entries.is_empty());
        let left_out = &file.stats.left_out;
        assert_eq!(left_out.len(), 1, "{left_out:?}");
        assert!(left_out[0].starts_with("event script common: "));
        assert_eq!(load_ready(&dir, "fp").is_some(), !unread);
        builds.push(file.build);
    }
    // The page fetches the complete list anew.
    assert_ne!(builds[0], builds[1]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The game's files: one that cannot be read is noted by its name, without
/// the player's folders; one that is read and not understood is not.
#[test]
fn files_that_cannot_be_read_are_noted() {
    struct NoOodle;
    impl Decompress for NoOodle {
        fn kraken(&self, _: &[u8], _: usize) -> Result<Vec<u8>> {
            Err("no oodle".into())
        }
    }
    let dir = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("codex-items-tests")
        .join("held");
    let _ = std::fs::remove_dir_all(&dir);
    // A folder in the file's place cannot be read.
    std::fs::create_dir_all(dir.join("event/common.emevd.dcx")).unwrap();
    std::fs::write(dir.join("event/common_func.emevd.dcx"), "no script").unwrap();
    let mods = ModFiles::scan(std::slice::from_ref(&dir));
    let at = |name: &str| {
        FileAt::Mod(codex_map::mods::ModFile {
            path: dir.join(format!("event/{name}.emevd.dcx")),
            size: 1,
            mtime: 0,
        })
    };
    let files = GameFiles {
        archives: Default::default(),
        msbs: Vec::new(),
        emevds: ["common", "common_func"]
            .map(|n| (n.to_string(), at(n)))
            .into(),
        talks: Vec::new(),
        duplicates: 0,
        unread: Default::default(),
        mods: &mods,
        oodle: &NoOodle,
    };
    let mut errors = Vec::new();
    files
        .each_emevd(&mut |_, bytes| errors.push(bytes.unwrap_err()))
        .unwrap();
    assert_eq!(errors.len(), 2);
    assert!(errors[0].starts_with("read the mod's file: "), "{errors:?}");
    assert_eq!(files.unread(), ["common.emevd"]);
    let _ = std::fs::remove_dir_all(&dir);
}
