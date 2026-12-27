//! The build with made-up talk scripts (stage 24a): merchants and their
//! shops, the gifts a talk hands out, the rewards a talk's flag places,
//! the areas, and goods the game does not have.

use super::*;
use crate::emevd::tests::{build as emevd, i};
use crate::esd::tests::{A, build as esd, flag_is_set, holds_goods, merchant};
use crate::esd::{BANK_COMMAND, BANK_CONDITIONAL};
use crate::msb::tests::{P, build as msb};
use crate::tests::{WithScripts, bnd4, enemy, names, reward_params, reward_source, row, slot};

/// The reward tests' layouts and event scripts, and talk script binders.
struct WithTalks {
    inner: WithScripts,
    talks: Vec<(&'static str, Result<Vec<u8>>)>,
}

impl Source for WithTalks {
    fn each_msb(&self, each: &mut crate::EachMsb) -> Result<()> {
        self.inner.each_msb(each)
    }
    fn each_emevd(&self, each: &mut crate::EachScript) -> Result<()> {
        self.inner.each_emevd(each)
    }
    fn each_talk(&self, each: &mut crate::EachScript) -> Result<()> {
        for (name, bytes) in &self.talks {
            each(
                name,
                match bytes {
                    Ok(b) => Ok(b.clone()),
                    Err(e) => Err(e.clone()),
                },
            );
        }
        Ok(())
    }
}

const KALE: i32 = 800_026_000;
const HUSKS: i32 = 600_001_110;
const QUEST: i32 = 302_001_000;

/// A character with a talk script.
fn talker(name: &'static str, pos: [f32; 3], npc: i32, talk: i32) -> P<'static> {
    P {
        talk,
        ..enemy(name, pos, 0, npc)
    }
}

fn shop_row(item: i32, kind: u8, price: i32, quantity: i16, stock: u32) -> ShopRow {
    ShopRow {
        item,
        kind,
        price,
        cost: 0,
        materials: vec![],
        stock,
        release: 0,
        quantity,
        set: 1,
    }
}

fn talk_params() -> GameParams {
    let mut p = reward_params();
    // Kalé's rows: a limited ware, a weapon without limit, one traded for
    // an item and offered later, one whose item the game does not have;
    // then a row of the next shop.
    p.shops.insert(100_500, shop_row(1190, 3, 500, 3, 100_500));
    p.shops
        .insert(100_501, shop_row(18_050_000, 0, 4000, -1, 0));
    p.shops.insert(
        100_502,
        ShopRow {
            materials: vec![(2900, 1)],
            release: 7700,
            ..shop_row(8920, 3, 0, 1, 100_502)
        },
    );
    p.shops.insert(100_510, shop_row(9999, 3, 10, -1, 0));
    p.shops.insert(100_525, shop_row(2901, 3, 77, -1, 0));
    // Paid in dragon hearts (cost type 1), ten per purchase.
    p.shops.insert(
        101_800,
        ShopRow {
            cost: 1,
            set: 10,
            ..shop_row(2900, 3, 2, -1, 0)
        },
    );
    p.goods.insert(
        10_060,
        GoodsRow {
            icon: 77,
            ..Default::default()
        },
    );
    // What the merchant's script hands out itself, and a gift of goods
    // the game's texts mark as unused.
    p.lots.insert(100_330, row(400_033, vec![slot(1190, 1, 1)]));
    p.lots.insert(100_340, row(400_034, vec![slot(2902, 1, 1)]));
    // A lot of goods without a param row and without a name (cut).
    p.lots.insert(100_350, row(400_035, vec![slot(310, 1, 1)]));
    p.npc_names.insert(523_000_010, 133_600);
    p.npc_names.insert(523_000_020, 132_510_000);
    p
}

fn talk_names() -> Names {
    let mut n = names();
    let fmg = |t: &[(i32, Option<&str>)]| crate::fmg::tests::build(t);
    n.add_menu(&bnd4(&[(
        "N:\\GR\\data\\INTERROOT_win64\\msg\\engUS\\EventTextForTalk.fmg",
        &fmg(&[
            (26_000_020, Some("Kalé's Bell Bearing")),
            (26_000_021, Some("A line no item is named like")),
        ]),
    )]))
    .unwrap();
    n.add_fmg(
        "PlaceName",
        Some(&fmg(&[(10_000, Some("Stormveil Castle"))])),
    )
    .unwrap();
    n
}

fn menu_line(index: i32, text: i32, flag: u32, goods: Option<i32>) -> (i32, i32, Vec<A>) {
    let mut args = vec![
        A::Expr(flag_is_set(flag)),
        A::Int(index),
        A::Int(text),
        A::Int(-1),
    ];
    match goods {
        Some(g) => {
            args.extend([A::Expr(holds_goods(g)), A::Int(0)]);
            (BANK_CONDITIONAL, esd::MENU_LINE_ITEM, args)
        }
        None => (BANK_CONDITIONAL, esd::MENU_LINE, args),
    }
}

fn opens(first: i32) -> (i32, i32, Vec<A>) {
    (
        BANK_COMMAND,
        esd::SHOP,
        vec![A::Int(first), A::Int(first + 24)],
    )
}

/// The Husks: their own stock, then Kalé's behind his bell bearing and
/// another shop behind a line no item is named like.
fn husks() -> Vec<u8> {
    esd(&[(
        1,
        vec![
            (
                BANK_COMMAND,
                esd::MENU_LINE,
                vec![A::Int(1), A::Int(26_000_010), A::Int(-1)],
            ),
            opens(101_800),
            (BANK_COMMAND, 20, vec![]),
            menu_line(1, 26_000_020, 11_109_713, None),
            menu_line(2, 26_000_021, 11_109_714, None),
            opens(100_500),
            opens(100_525),
        ],
    )])
}

/// A quest's talk: sets the flag the reward event 90005774 waits for, and
/// hands out two lots (one of an unused item, one of a cut one).
fn quest() -> Vec<u8> {
    esd(&[(
        1,
        vec![
            (BANK_COMMAND, esd::SET_FLAG, vec![A::Int(7605), A::Int(1)]),
            (BANK_COMMAND, esd::AWARD_LOT, vec![A::Int(100_340)]),
            (BANK_COMMAND, esd::AWARD_LOT, vec![A::Int(100_350)]),
        ],
    )])
}

fn talk_source() -> WithTalks {
    let mut inner = reward_source();
    inner.msbs.0.push((
        "m60_43_36_00",
        msb(
            &[],
            &[
                talker("c0000_9000", [10.0, 0.0, 10.0], 523_000_010, KALE),
                talker("c0000_9001", [50.0, 0.0, 50.0], 523_000_020, HUSKS),
                // The quest's character stands in two places.
                talker("c0000_9002", [-50.0, 0.0, 20.0], 523_000_010, QUEST),
                talker("c0000_9003", [-90.0, 0.0, 20.0], 523_000_010, QUEST),
            ],
        ),
    ));
    let world = bnd4(&[
        (
            "N:\\GR\\data\\INTERROOT_win64\\script\\talk\\m60_00_00_00\\t800026000.esd",
            &merchant(100_500, 100_524),
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\script\\talk\\m60_00_00_00\\t600001110.esd",
            &husks(),
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\script\\talk\\m60_00_00_00\\t302001000.esd",
            &quest(),
        ),
        // A script no character carries, a damaged one, another file.
        (
            "N:\\GR\\data\\INTERROOT_win64\\script\\talk\\m60_00_00_00\\t111111111.esd",
            &merchant(100_525, 100_549),
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\script\\talk\\m60_00_00_00\\t222222222.esd",
            b"not a script",
        ),
        (
            "N:\\GR\\data\\INTERROOT_win64\\script\\talk\\m60_00_00_00\\notes.txt",
            b"x",
        ),
    ]);
    WithTalks {
        inner,
        talks: vec![
            ("m60_00_00_00", Ok(world)),
            ("m10_00_00_00", Err("unreadable".to_string())),
            ("m11_00_00_00", Ok(b"no binder".to_vec())),
        ],
    }
}

fn built_talks() -> ItemsFile {
    build(
        &talk_source(),
        &talk_params(),
        &talk_names(),
        &mut |_, _| {},
    )
    .unwrap()
}

#[test]
fn merchants_stand_where_their_character_does_and_sell_their_shops_rows() {
    let f = built_talks();
    assert_eq!(f.format, crate::FORMAT);
    let names: Vec<_> = f
        .merchants
        .iter()
        .map(|m| (m.id.as_str(), m.name.as_deref()))
        .collect();
    assert_eq!(
        names,
        [
            ("t800026000", Some("Finger Maiden")),
            ("t600001110", Some("Tree Sentinel")),
        ]
    );
    let kale = &f.merchants[0];
    assert_eq!(kale.places.len(), 1);
    assert_eq!(kale.places[0].block, "m60_43_36");
    assert_eq!(kale.places[0].map, Some(MapName::Overworld));
    assert!(kale.places[0].x.is_some());
    assert_eq!(
        kale.sells,
        [merchants::Sells {
            shop: 100_500,
            title: None,
            unlock: None,
            bell: None
        }]
    );
    let shop = f.shops.iter().find(|s| s.id == 100_500).unwrap();
    let wares: Vec<_> = shop
        .wares
        .iter()
        .map(|w| {
            (
                w.row,
                w.item.name.as_str(),
                w.runes,
                w.quantity,
                w.stock,
                w.release,
            )
        })
        .collect();
    assert_eq!(
        wares,
        [
            (
                100_500,
                "Silver-Pickled Fowl Foot",
                500,
                Some(3),
                Some(100_500),
                None
            ),
            (100_501, "Golden Halberd", 4000, None, None, None),
            (
                100_502,
                "Kalé's Bell Bearing",
                0,
                Some(1),
                Some(100_502),
                Some(7700)
            ),
        ]
    );
    // Traded for an item of its material set.
    assert_eq!(shop.wares[2].pay.len(), 1);
    assert_eq!(
        (
            shop.wares[2].pay[0].name.as_str(),
            shop.wares[2].pay[0].id,
            shop.wares[2].pay[0].n
        ),
        ("Golden Rune [1]", 2900, 1)
    );
    assert!(shop.wares[0].pay.is_empty());
    // The wares are items as the entries': category, lot type, icon.
    assert_eq!(shop.wares[1].item.lot_category, category::LOT_WEAPON);
    assert_eq!(shop.wares[1].item.cat, Category::Weapons);
    let st = &f.stats.merchants;
    assert_eq!(
        (
            st.talk_binders,
            st.talk_binders_unreadable,
            st.talk_scripts,
            st.talk_scripts_unreadable
        ),
        (3, 2, 5, 1)
    );
    assert_eq!((st.talks_with_shops, st.talks_without_character), (3, 1));
    assert_eq!(
        (st.merchants, st.merchants_unnamed, st.shops, st.wares),
        (2, 0, 3, 5)
    );
    // The row whose item the game does not have.
    assert_eq!(st.rows_without_item, 1);
    assert_eq!(st.by_map.get("overworld"), Some(&2));
}

#[test]
fn a_menu_line_names_a_shop_its_flag_unlocks_it_and_its_item_is_the_bell_bearing() {
    let f = built_talks();
    let husks = &f.merchants[1];
    assert_eq!(husks.sells.len(), 3);
    assert_eq!(
        (
            husks.sells[0].shop,
            husks.sells[0].title.as_deref(),
            husks.sells[0].unlock
        ),
        (101_800, None, None)
    );
    let bell = &husks.sells[1];
    assert_eq!(
        (bell.shop, bell.title.as_deref(), bell.unlock),
        (100_500, Some("Kalé's Bell Bearing"), Some(11_109_713))
    );
    // No item in the line: the goods item of the same name.
    assert_eq!(
        bell.bell.as_ref().map(|i| (i.id, i.name.as_str())),
        Some((8920, "Kalé's Bell Bearing"))
    );
    // A line no item is named like: a title and its flag, no bell bearing.
    let other = &husks.sells[2];
    assert_eq!(
        (
            other.shop,
            other.title.as_deref(),
            other.unlock,
            &other.bell
        ),
        (
            100_525,
            Some("A line no item is named like"),
            Some(11_109_714),
            &None
        )
    );
    // Kalé's shop is listed once, for both.
    assert_eq!(f.shops.iter().filter(|s| s.id == 100_500).count(), 1);
    // Paid in dragon hearts, ten per purchase.
    let own = f.shops.iter().find(|s| s.id == 101_800).unwrap();
    assert_eq!(own.wares.len(), 1);
    assert_eq!((own.wares[0].runes, own.wares[0].item.count), (0, 10));
    assert_eq!(
        (
            own.wares[0].pay[0].id,
            own.wares[0].pay[0].n,
            own.wares[0].pay[0].icon
        ),
        (10_060, 2, 77)
    );
}

#[test]
fn the_flags_and_icons_of_wares_travel_with_the_items() {
    let f = built_talks();
    let flags = f.flags();
    for flag in [100_500, 100_502, 7700, 11_109_713] {
        assert!(flags.contains(&flag), "{flag}");
    }
    // Once each, and the entries' flags as before.
    assert_eq!(flags.iter().filter(|&&x| x == 100_500).count(), 1);
    assert!(flags.contains(&400_033));
    // The pay's icon (the dragon heart) and the wares' are in the icon set.
    let icons = f.icon_ids();
    assert!(icons.contains(&77));
    let halberd = f.shops[0].wares[1].item.icon;
    assert!(halberd == 0 || icons.contains(&halberd));
    // The wares are among the items the details are built for.
    assert!(f.items().any(|i| i.id == 18_050_000));
    assert!(f.items().any(|i| i.id == 8920));
}

#[test]
fn a_lot_a_talk_hands_out_is_an_npc_gift_where_the_character_stands() {
    let f = built_talks();
    let e = f.entries.iter().find(|e| e.flag == 400_033).unwrap();
    assert_eq!(e.source, EntrySource::Npc);
    assert_eq!(e.who.as_deref(), Some("Finger Maiden"));
    assert_eq!(e.items[0].name, "Silver-Pickled Fowl Foot");
    assert_eq!(e.places.len(), 1);
    assert_eq!(e.places[0].block, "m60_43_36");
    // A gift of an item the game's texts mark as unused is left out, and
    // so is one of goods the game does not have.
    assert!(
        f.entries
            .iter()
            .all(|e| e.flag != 400_034 && e.flag != 400_035)
    );
    assert!(f.stats.goods_not_in_game.contains(&310));
}

#[test]
fn a_reward_without_place_is_placed_where_a_talk_sets_the_flag_it_waits_for() {
    let f = built_talks();
    let r = &f.stats.rewards;
    assert_eq!(r.placed_by_talk, [11_007_985]);
    assert!(!r.listed_without_place.contains(&11_007_985));
    let e = f.entries.iter().find(|e| e.flag == 11_007_985).unwrap();
    assert_eq!(e.source, EntrySource::Npc);
    assert_eq!(e.who.as_deref(), Some("Finger Maiden"));
    // Both places of the character, each on the map.
    assert_eq!(e.places.len(), 2);
    assert!(
        e.places
            .iter()
            .all(|p| p.x.is_some() && p.block == "m60_43_36")
    );
    // Without the talk scripts it is listed without a place, as before.
    let plain = build(&reward_source(), &reward_params(), &names(), &mut |_, _| {}).unwrap();
    assert_eq!(plain.stats.rewards.listed_without_place, [11_007_985]);
    assert!(plain.stats.rewards.placed_by_talk.is_empty());
    assert!(plain.merchants.is_empty() && plain.shops.is_empty());
}

#[test]
fn areas_are_the_blocks_with_a_layout_of_their_own_and_a_name() {
    let f = built_talks();
    let stormveil: Vec<_> = f.areas.iter().filter(|a| a.id == "m10_00").collect();
    assert_eq!(stormveil.len(), 1);
    assert_eq!(stormveil[0].name, "Stormveil Castle");
    // Godrick's reward lies in it, on the overworld.
    assert!(f.entries.iter().any(|e| {
        e.places
            .iter()
            .any(|p| p.block == "m10_00" && p.x.is_some())
    }));
    // Open-world tiles and small dungeons are no areas.
    assert!(
        f.areas
            .iter()
            .all(|a| !a.id.starts_with("m60") && a.id != "m30_00")
    );
}

#[test]
fn the_list_with_merchants_round_trips() {
    let f = built_talks();
    let json = serde_json::to_string(&f).unwrap();
    let back: ItemsFile = serde_json::from_str(&json).unwrap();
    assert_eq!(back, f);
    // A list of format 8 (no areas, merchants, shops) still reads.
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    for k in ["areas", "merchants", "shops"] {
        v.as_object_mut().unwrap().remove(k);
    }
    let old: ItemsFile = serde_json::from_value(v).unwrap();
    assert!(old.merchants.is_empty() && old.areas.is_empty());
}

/// Block events that give a lot once a flag is set and name no boss, no
/// death and no action button.
fn flag_reward_source() -> WithScripts {
    use crate::emevd::tests::{I, build as emevd, i};
    let mut s = reward_source();
    let asset = P {
        name: "AEG099_090_9000",
        kind: crate::msb::PART_ASSET,
        pos: [30.0, 0.0, 30.0],
        entity: 1_043_370_420,
        npc: 0,
        talk: 0,
    };
    s.msbs.0.push((
        "m60_43_37_00",
        msb(
            &[],
            &[
                enemy("c2000_9000", [10.0, 0.0, 10.0], 1_043_370_400, 0),
                enemy("c2000_9001", [20.0, 0.0, 20.0], 1_043_370_410, 0),
                asset,
            ],
        ),
    ));
    fn waits(flag: i32, lot: i32, more: Vec<I<'static>>) -> Vec<I<'static>> {
        let mut v = vec![i(3, 0, &[0, flag], &[])];
        v.extend(more);
        v.push(i(2003, 36, &[lot], &[]));
        v
    }
    let events = emevd(&[
        (
            0,
            (0..5)
                .map(|n| i(2000, 0, &[0, 1_043_372_700 + 10 * n], &[]))
                .collect(),
        ),
        // The flag is set by the event below, where an enemy is dead.
        (1_043_372_700, waits(1_043_370_500, 100_360, vec![])),
        (
            1_043_372_710,
            vec![
                i(4, 15, &[0, 1_043_370_400, 0, 0], &[]),
                i(2003, 66, &[0, 1_043_370_500, 1], &[]),
            ],
        ),
        // The event handles a character, an asset, nothing.
        (
            1_043_372_720,
            waits(
                1_043_370_501,
                100_370,
                vec![i(2004, 12, &[1_043_370_410, 0], &[])],
            ),
        ),
        (
            1_043_372_730,
            waits(
                1_043_370_502,
                100_380,
                vec![i(2005, 3, &[1_043_370_420, 0], &[])],
            ),
        ),
        (1_043_372_740, waits(1_043_370_503, 100_390, vec![])),
    ]);
    s.scripts.push(("m60_43_37_00", events));
    s
}

#[test]
fn a_flag_events_reward_lies_where_its_flag_is_set_or_at_what_the_event_handles() {
    let mut p = reward_params();
    for (n, lot) in [100_360, 100_370, 100_380, 100_390].into_iter().enumerate() {
        p.lots.insert(
            lot,
            row(1_043_377_900 + 10 * n as u32, vec![slot(2900, 1, 1)]),
        );
    }
    let f = build(&flag_reward_source(), &p, &names(), &mut |_, _| {}).unwrap();
    let e = |flag: u32| f.entries.iter().find(|e| e.flag == flag).unwrap();
    // The enemy whose death sets the flag the event waits for.
    let by_death = e(1_043_377_900);
    assert_eq!(by_death.source, EntrySource::Enemy);
    assert_eq!(by_death.places.len(), 1);
    assert_eq!(by_death.places[0].block, "m60_43_37");
    assert!(by_death.places[0].x.is_some());
    // The character the event handles, then the asset.
    let by_char = e(1_043_377_910);
    assert_eq!(by_char.source, EntrySource::Enemy);
    assert!(by_char.places[0].x.is_some());
    assert_ne!(by_char.places[0].x, by_death.places[0].x);
    let by_asset = e(1_043_377_920);
    assert_eq!(by_asset.source, EntrySource::Treasure);
    assert!(by_asset.places[0].x.is_some());
    // Nothing to go by: listed without a position, with the reason.
    let nowhere = e(1_043_377_930);
    assert_eq!(nowhere.places.len(), 1);
    assert_eq!(nowhere.places[0].x, None);
    assert_eq!(nowhere.places[0].map, Some(MapName::Overworld));
    let r = &f.stats.rewards;
    assert!(r.listed_without_place.contains(&1_043_377_930));
    assert_eq!(
        r.unplaced_flags.get("no boss found for its flag"),
        Some(&vec![1_043_377_930])
    );
    for placed in [1_043_377_900, 1_043_377_910, 1_043_377_920] {
        assert!(!r.listed_without_place.contains(&placed), "{placed}");
    }
}

#[test]
fn an_npcs_gift_where_the_character_stands_in_several_places_has_no_marker() {
    let mut src = talk_source();
    // Kalé also stands in a catacomb (another area): where he gives is not
    // known.
    src.inner.msbs.0.push((
        "m30_00_00_00",
        msb(
            &[],
            &[talker("c0000_9010", [1.0, 2.0, 3.0], 523_000_010, KALE)],
        ),
    ));
    let f = build(&src, &talk_params(), &talk_names(), &mut |_, _| {}).unwrap();
    let e = f.entries.iter().find(|e| e.flag == 400_033).unwrap();
    assert_eq!(e.source, EntrySource::Npc);
    assert_eq!(e.places.len(), 1);
    assert!(
        e.places[0].x.is_none() && e.places[0].dungeon.is_none(),
        "{:?}",
        e.places
    );
    assert!(f.stats.rewards.npc_place_unknown.contains(&400_033));
    assert!(f.stats.rewards.unplaced_flags["the NPC stands in several places"].contains(&400_033));
    // In one place (two spots in one block) the gift keeps its marker.
    let g = built_talks();
    let e = g.entries.iter().find(|e| e.flag == 400_033).unwrap();
    assert!(e.places[0].x.is_some());
    assert!(g.stats.rewards.npc_place_unknown.is_empty());
}

#[test]
fn a_gift_lies_where_the_one_event_that_gives_it_says() {
    let mut src = talk_source();
    let mut p = talk_params();
    // Kalé stands in two areas and drops his gift when killed; an event
    // leaves another item under the same flag at one of them.
    p.npc_map_lots.insert(523_000_010, 100_330);
    p.lots.insert(100_360, row(400_033, vec![slot(8920, 1, 1)]));
    src.inner.msbs.0.push((
        "m30_00_00_00",
        msb(
            &[],
            &[P {
                entity: 30_000_700,
                ..talker("c0000_9010", [1.0, 2.0, 3.0], 523_000_010, KALE)
            }],
        ),
    ));
    let without = build(&src, &p, &talk_names(), &mut |_, _| {}).unwrap();
    let e = without.entries.iter().find(|e| e.flag == 400_033).unwrap();
    assert!(!e.has_position());
    src.inner.scripts.push((
        "m30_00_00_00",
        emevd(&[(
            0,
            vec![i(2000, 6, &[0, 90005750, 30_000_700, 4350, 100_360], &[])],
        )]),
    ));
    let f = build(&src, &p, &talk_names(), &mut |_, _| {}).unwrap();
    let e = f.entries.iter().find(|e| e.flag == 400_033).unwrap();
    assert_eq!(e.source, EntrySource::Enemy);
    assert_eq!(e.places.len(), 1);
    assert_eq!(e.places[0].dungeon.as_deref(), Some("m30_00"));
    assert_eq!(f.stats.rewards.npc_place_given, vec![400_033]);
    assert!(f.stats.rewards.npc_place_unknown.is_empty());
    // Both items: the player gets one or the other.
    assert_eq!(
        e.items.iter().map(|i| i.id).collect::<Vec<_>>(),
        vec![1190, 8920]
    );
    assert_eq!(f.stats.rewards.other_items, vec![400_033]);
}

#[test]
fn melinas_gifts_at_a_grace_are_listed_without_a_place() {
    let mut src = talk_source();
    let mut p = talk_params();
    p.lots.insert(100_000, row(60_100, vec![slot(1190, 1, 1)]));
    p.lots.insert(100_370, row(400_036, vec![slot(8920, 1, 1)]));
    p.npc_names.insert(21_800_000, 133_600);
    let gives = esd(&[(
        1,
        vec![(BANK_COMMAND, esd::AWARD_LOT, vec![A::Int(100_000)])],
    )]);
    src.talks.push((
        "m00_00_00_00",
        Ok(bnd4(&[
            ("t000003000.esd", &gives),
            // Another script no character carries: not listed.
            (
                "t000003001.esd",
                &esd(&[(
                    1,
                    vec![(BANK_COMMAND, esd::AWARD_LOT, vec![A::Int(100_370)])],
                )]),
            ),
        ])),
    ));
    let f = build(&src, &p, &talk_names(), &mut |_, _| {}).unwrap();
    let e = f.entries.iter().find(|e| e.flag == 60_100).unwrap();
    assert_eq!(e.source, EntrySource::Npc);
    assert!(e.who.is_some() && !e.has_position());
    assert!(f.stats.rewards.listed_without_place.contains(&60_100));
    assert!(!f.entries.iter().any(|e| e.flag == 400_036));
}
