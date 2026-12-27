//! The details build with rows as the game has them (version 1.16.1;
//! ids and numbers only) and made-up texts and item lists.

use super::*;
use crate::category::{Category, GoodsRow};
use crate::{EntrySource, Item, ItemEntry, ItemText, Kind as ItemKind};

fn weapon(
    wep_type: u16,
    weight: f32,
    attack: [u16; 5],
    scaling: [f32; 5],
    requires: [u8; 5],
) -> WeaponStats {
    WeaponStats {
        wep_type,
        weight,
        attack,
        scaling,
        requires,
        guard: [45.0, 30.0, 30.0, 30.0, 30.0],
        guard_boost: 30,
        skill: NO_SKILL,
        gem_mount: 2,
        max_level: 25,
        effects: [-1; 3],
        ..Default::default()
    }
}

fn detail() -> DetailParams {
    let mut d = DetailParams::default();
    // Longsword, its Heavy row, Kite Shield, Erdtree Seal, Rivers of Blood.
    let mut longsword = weapon(
        3,
        3.5,
        [110, 0, 0, 0, 0],
        [50.0, 33.0, 0.0, 0.0, 0.0],
        [10, 10, 0, 0, 0],
    );
    longsword.skill = 115;
    d.weapons.insert(2000000, longsword.clone());
    let mut heavy = longsword;
    (heavy.attack[0], heavy.scaling, heavy.reinforce) = (105, [48.0, 0.0, 0.0, 0.0, 0.0], 100);
    d.weapons.insert(2000100, heavy);
    let mut kite = weapon(
        67,
        4.5,
        [78, 0, 0, 0, 0],
        [40.0, 0.0, 0.0, 0.0, 0.0],
        [12, 0, 0, 0, 0],
    );
    (kite.guard, kite.guard_boost, kite.reinforce) = ([100.0, 47.0, 47.0, 33.0, 47.0], 56, 8100);
    d.weapons.insert(31000000, kite);
    let mut seal = weapon(
        61,
        0.0,
        [25, 0, 0, 0, 15],
        [0.0, 0.0, 0.0, 89.0, 0.0],
        [0, 0, 0, 40, 0],
    );
    (seal.guard, seal.guard_boost) = ([25.0, 15.0, 15.0, 15.0, 15.0], 15);
    (
        seal.gem_mount,
        seal.reinforce,
        seal.material_set,
        seal.max_level,
    ) = (0, 2400, 2200, 10);
    d.weapons.insert(34070000, seal);
    let mut rivers = weapon(
        13,
        6.5,
        [76, 0, 76, 0, 0],
        [10.0, 50.0, 0.0, 0.0, 33.0],
        [12, 18, 0, 0, 20],
    );
    (rivers.skill, rivers.gem_mount, rivers.reinforce) = (1177, 0, 2200);
    (rivers.material_set, rivers.max_level, rivers.effects[0]) = (2200, 10, 6501);
    d.weapons.insert(9040000, rivers);
    // Upgrade levels: the standard path at +3, Heavy at +0.
    d.reinforce.insert(0, ReinforceStats::default());
    d.reinforce.insert(
        3,
        ReinforceStats {
            attack: [1.174; 5],
            scaling: [1.06, 1.06, 1.12, 1.12, 1.12],
            guard_boost: 1.03,
            ..Default::default()
        },
    );
    d.reinforce.insert(
        100,
        ReinforceStats {
            attack: [0.95; 5],
            scaling: [1.8, 0.0, 1.0, 1.0, 1.0],
            ..Default::default()
        },
    );
    d.materials.insert(1, vec![(10100, 2)]);
    d.materials.insert(2201, vec![(10160, 1)]);
    d.skills.insert(115, [0, 6, 8]);
    d.skills.insert(100, [20, -1, -1]);
    d.skills.insert(NO_SKILL, [-1, -1, -1]);
    // Knight Helm.
    d.armour.insert(
        1500000,
        ArmourStats {
            weight: 4.6,
            cut: [0.956, 0.958, 0.952, 0.952, 0.962, 0.962, 0.966, 0.969],
            resist: [12, 22, 8, 8],
            poise: 0.008,
        },
    );
    // Crimson Amber Medallion.
    d.talismans.insert(1000, 0.3);
    // Glintstone Pebble, Lone Wolf Ashes, Mimic Tear Ashes, Rowa Fruit,
    // Rowa Raisin and its recipe, Pickled Turtle Neck's.
    d.spells.insert(
        4000,
        SpellStats {
            fp: 7,
            stamina: 20,
            slots: 1,
            requires: [10, 0, 0],
        },
    );
    let goods = |fp, hp, max_held, max_stored, consumed| GoodsStats {
        fp,
        hp,
        max_held,
        max_stored,
        consumed,
    };
    d.goods.insert(4000, goods(0, 0, 99, 600, false));
    d.goods.insert(232000, goods(55, 0, 1, 600, false));
    d.goods.insert(207000, goods(0, 660, 1, 600, false));
    d.goods.insert(20720, goods(0, 0, 999, 999, false));
    d.goods.insert(810, goods(0, 0, 99, 600, true));
    d.goods.insert(130, goods(0, 0, 1, 1, false));
    d.materials.insert(302000, vec![(20720, 1)]);
    d.materials
        .insert(304000, vec![(20720, 3), (15090, 1), (20690, 1)]);
    d.recipes = vec![(810, 302000), (1100, 304000)];
    // Ash of War: Lion's Claw.
    d.gems.insert(
        10000,
        GemStats {
            skill: 100,
            affinity: 1,
            mount_text: 63000,
        },
    );
    // Margit, the Fell Omen at Stormveil: his row and the area's scaling.
    d.npcs.insert(
        21300014,
        NpcStats {
            hp: 2521,
            cut: [1.0, 1.0, 1.1, 1.0, 1.0, 1.0, 1.0, 0.6],
            resist: [154, 154, 154, 154, 999, 999],
            effects: vec![7030],
        },
    );
    d.scales.insert(
        7030,
        ScaleStats {
            hp: 1.656,
            resist: [2.053; 6],
        },
    );
    d
}

fn names() -> Names {
    let mut n = Names::default();
    for (id, name) in [
        (10100, "Smithing Stone [1]"),
        (10160, "Somber Smithing Stone [1]"),
        (20720, "Rowa Fruit"),
        (810, "Rowa Raisin"),
        (1100, "Pickled Turtle Neck"),
    ] {
        n.goods.insert(id, name.to_string());
    }
    for (id, name) in [(115, "Square Off"), (100, "Lion's Claw"), (10, "No Skill")] {
        n.arts.insert(id, name.to_string());
    }
    n.arts_captions.insert(
        115,
        "Skill: Square Off\n\nA made-up skill that begins with a level blade.".into(),
    );
    n.arts.insert(1177, "Corpse Piler".into());
    n.weapon_effects
        .insert(6501, "Raises made-up bleeding (<?bleedATKpwr?>)".into());
    n.goods_effects
        .insert(20720, "Grows all over the made-up country".into());
    for (id, text) in [
        (60015, "Straight Sword"),
        (60145, "Medium Shield"),
        (61000, "Sorcery"),
        (62001, "Heavy"),
        (11351, "Gewicht"),
        (63000, "Made up for blades, picks, and\nclubs"),
    ] {
        n.menu.insert(id, text.to_string());
    }
    n
}

fn item(lot_category: i32, id: i32, name: &str, icon: u32) -> Item {
    Item {
        name: name.into(),
        count: 1,
        id,
        lot_category,
        cat: Category::Other,
        icon,
        p: None,
    }
}

fn entry(flag: u32, source: EntrySource, who: Option<&str>, items: Vec<Item>) -> ItemEntry {
    ItemEntry {
        flag,
        kind: ItemKind::Reward,
        source,
        who: who.map(str::to_string),
        npc: None,
        respawns: false,
        asset: None,
        instance: None,
        gates: Vec::new(),
        fight: Vec::new(),
        lot: 1,
        items,
        places: vec![],
    }
}

fn list(entries: Vec<ItemEntry>) -> ItemsFile {
    ItemsFile {
        format: crate::FORMAT,
        fingerprint: "fp".into(),
        build: "b".into(),
        lang: "engus".into(),
        texts_from: String::new(),
        build_seconds: 0.0,
        categories: vec![],
        groups: vec![],
        hidden_at_first: vec![],
        category_icons: Default::default(),
        texts: Default::default(),
        dungeons: vec![],
        graces_inside: Default::default(),
        areas: vec![],
        gates: Vec::new(),
        merchants: vec![],
        shops: vec![],
        entries,
        stats: Default::default(),
    }
}

fn params() -> GameParams {
    let mut p = GameParams::default();
    let mut goods = |id, goods_type| {
        p.goods.insert(
            id,
            GoodsRow {
                goods_type,
                ..Default::default()
            },
        );
    };
    goods(4000, 5);
    goods(232000, 7);
    goods(207000, 8);
    goods(20720, 2);
    goods(810, 0);
    goods(130, 0);
    goods(2950, 3);
    goods(10040, 1);
    // A weapon with a set Ash of War (a custom weapon): a Longsword.
    p.custom_weapons.insert(10, 2000000);
    p
}

/// Builds the details of these items (lot item type, id).
fn facts(items: &[(i32, i32)]) -> DetailsFile {
    let l = list(vec![entry(
        1,
        EntrySource::Treasure,
        None,
        items.iter().map(|&(t, id)| item(t, id, "x", 0)).collect(),
    )]);
    build(&params(), &detail(), &names(), &l)
}

#[test]
fn scaling_letters_and_negation_as_the_menu_shows_them() {
    for (value, letter) in [
        (0.0, ""),
        (10.0, "E"),
        (24.9, "E"),
        (25.0, "D"),
        (59.0, "D"),
        (60.0, "C"),
        (89.0, "C"),
        (90.0, "B"),
        (140.0, "A"),
        (175.0, "S"),
    ] {
        assert_eq!(scaling_letter(value), letter, "{value}");
    }
    assert_eq!(negation(0.956), 4.4);
    assert_eq!(negation(1.1), -10.0);
    assert_eq!(negation(0.6), 40.0);
    assert_eq!(negation(1.0), 0.0);
}

#[test]
fn a_longsword_s_attack_scaling_and_skill() {
    let f = facts(&[(2, 2000000)]);
    let w = &f.items["2:2000000"];
    assert_eq!(w.kind, "weapon");
    assert_eq!(w.type_name.as_deref(), Some("Straight Sword"));
    assert_eq!(w.wgt, Some(3.5));
    assert_eq!(w.atk, Some([110, 0, 0, 0, 0]));
    assert_eq!(w.crit, Some(100));
    assert_eq!(
        w.scl.as_ref().map(|s| s.join(",")).as_deref(),
        Some("D,D,,,")
    );
    assert_eq!(w.req, Some([10, 10, 0, 0, 0]));
    assert_eq!(w.grd, Some([45.0, 30.0, 30.0, 30.0, 30.0]));
    assert_eq!(w.boost, Some(30));
    assert_eq!((w.level, w.aff.as_deref()), (0, None));
    assert_eq!(
        w.up,
        Some(Upgrade {
            mat: "Smithing Stone [1]".into(),
            max: 25
        })
    );
    // The skill, once, with its text without the repeated name and its
    // cost: nothing to take the stance, 6 and 8 for the attacks.
    assert_eq!((w.skill, w.skill_fixed), (Some(115), false));
    let s = &f.skills[&115];
    assert_eq!(s.name, "Square Off");
    assert_eq!(
        s.text.as_deref(),
        Some("A made-up skill that begins with a level blade.")
    );
    assert_eq!(s.fp, Some([Some(0), Some(6), Some(8)]));
    assert_eq!(f.stats.by_kind["weapon"], 1);
}

#[test]
fn a_weapon_s_upgrade_level_and_affinity_come_from_its_id() {
    let f = facts(&[(2, 2000003), (2, 2000100), (2, 2000000)]);
    // Longsword +3: the level's rates on attack and scaling.
    let plus3 = &f.items["2:2000003"];
    assert_eq!(plus3.level, 3);
    assert_eq!(plus3.atk, Some([129, 0, 0, 0, 0]));
    assert_eq!(plus3.boost, Some(30));
    assert_eq!(plus3.aff, None);
    // Heavy Longsword: its own row and upgrade path, no dexterity scaling.
    let heavy = &f.items["2:2000100"];
    assert_eq!(heavy.aff.as_deref(), Some("Heavy"));
    assert_eq!(heavy.atk, Some([99, 0, 0, 0, 0]));
    assert_eq!(
        heavy.scl.as_ref().map(|s| s.join(",")).as_deref(),
        Some("C,,,,")
    );
    assert_eq!(f.skills.len(), 1);
    // A weapon that comes with a set Ash of War has its base weapon's
    // numbers, under its own key.
    let f = facts(&[(6, 10), (6, 11)]);
    assert_eq!(f.items["6:10"].atk, Some([110, 0, 0, 0, 0]));
    assert!(!f.items.contains_key("6:11"));
}

#[test]
fn a_kite_shield_s_guard() {
    let f = facts(&[(2, 31000000)]);
    let s = &f.items["2:31000000"];
    assert_eq!(s.type_name.as_deref(), Some("Medium Shield"));
    assert_eq!(s.grd, Some([100.0, 47.0, 47.0, 33.0, 47.0]));
    assert_eq!(s.boost, Some(56));
    assert_eq!(s.wgt, Some(4.5));
    assert_eq!(s.req, Some([12, 0, 0, 0, 0]));
    // No Skill is still what the menu says; an Ash of War can replace it.
    assert_eq!((s.skill, s.skill_fixed), (Some(NO_SKILL), false));
    assert_eq!(f.skills[&NO_SKILL].fp, None);
}

#[test]
fn the_erdtree_seal_s_requirements_and_somber_path() {
    let f = facts(&[(2, 34070000)]);
    let s = &f.items["2:34070000"];
    // No menu text for the type here: the English name.
    assert_eq!(s.type_name.as_deref(), Some("Sacred Seal"));
    assert_eq!(s.req, Some([0, 0, 0, 40, 0]));
    assert_eq!(
        s.scl.as_ref().map(|s| s.join(",")).as_deref(),
        Some(",,,C,")
    );
    assert_eq!(s.atk, Some([25, 0, 0, 0, 15]));
    assert_eq!(s.wgt, Some(0.0));
    assert_eq!(
        s.up,
        Some(Upgrade {
            mat: "Somber Smithing Stone [1]".into(),
            max: 10
        })
    );
}

#[test]
fn a_weapon_s_own_skill_and_passive_effect() {
    let f = facts(&[(2, 9040000)]);
    let r = &f.items["2:9040000"];
    assert_eq!((r.skill, r.skill_fixed), (Some(1177), true));
    assert_eq!(r.fx, vec!["Raises made-up bleeding".to_string()]);
    assert_eq!(r.atk, Some([76, 0, 76, 0, 0]));
    assert_eq!(
        r.scl.as_ref().map(|s| s.join(",")).as_deref(),
        Some("E,D,,,D")
    );
}

#[test]
fn armour_talismans_spells_ashes_and_goods() {
    let f = facts(&[
        (3, 1500000),
        (4, 1000),
        (1, 4000),
        (1, 232000),
        (1, 207000),
        (1, 20720),
        (1, 810),
        (1, 130),
        (5, 10000),
        (1, 999999),
    ]);
    let helm = &f.items["3:1500000"];
    assert_eq!(helm.kind, "armour");
    assert_eq!(helm.wgt, Some(4.6));
    assert_eq!(helm.neg, Some([4.4, 4.2, 4.8, 4.8, 3.8, 3.8, 3.4, 3.1]));
    assert_eq!(helm.res, Some([12, 22, 8, 8]));
    assert_eq!(helm.poise, Some(8));
    // A talisman's effect is the item list's text; its weight is here.
    let talisman = &f.items["4:1000"];
    assert_eq!(
        (talisman.kind.as_str(), talisman.wgt),
        ("talisman", Some(0.3))
    );
    let pebble = &f.items["1:4000"];
    assert_eq!(pebble.kind, "spell");
    assert_eq!(pebble.type_name.as_deref(), Some("Sorcery"));
    assert_eq!(
        (pebble.fp, pebble.st, pebble.slots),
        (Some(7), Some(20), Some(1))
    );
    assert_eq!(pebble.req, Some([0, 0, 10, 0, 0]));
    // Spirit ashes cost FP, the Mimic Tear HP.
    let wolves = &f.items["1:232000"];
    assert_eq!(
        (wolves.kind.as_str(), wolves.fp, wolves.hp),
        ("spirit", Some(55), None)
    );
    assert_eq!(f.items["1:207000"].hp, Some(660));
    // A material: where it is found and what it is crafted into.
    let rowa = &f.items["1:20720"];
    assert_eq!(rowa.kind, "goods");
    assert_eq!(
        rowa.note.as_deref(),
        Some("Grows all over the made-up country")
    );
    assert_eq!(rowa.crafts, vec!["Rowa Raisin", "Pickled Turtle Neck"]);
    assert_eq!((rowa.held, rowa.stored), (Some(999), Some(999)));
    assert_eq!(rowa.consumed, None);
    // A crafted consumable: what it is made from, and that it is used up.
    let raisin = &f.items["1:810"];
    assert_eq!(raisin.from, vec![("Rowa Fruit".to_string(), 1)]);
    assert_eq!(raisin.consumed, Some(true));
    assert_eq!(f.items["1:130"].consumed, Some(false));
    // An Ash of War: its skill, the affinity it brings, what it fits on.
    let ash = &f.items["5:10000"];
    assert_eq!(
        (ash.kind.as_str(), ash.skill, ash.aff.as_deref()),
        ("ash", Some(100), Some("Heavy"))
    );
    assert_eq!(
        ash.on.as_deref(),
        Some("Made up for blades, picks, and clubs")
    );
    assert_eq!(f.skills[&100].fp, Some([Some(20), None, None]));
    // An item the params do not know has no facts.
    assert!(!f.items.contains_key("1:999999"));
    assert_eq!(f.stats.without_facts, 1);
    assert_eq!(f.stats.by_kind["goods"], 3);
}

#[test]
fn labels_in_the_game_s_words_or_english() {
    let f = facts(&[]);
    assert_eq!(f.labels["weight"], "Gewicht");
    assert_eq!(f.labels["attack"], "Attack Power");
    assert_eq!(f.labels["incantation"], "Incantation");
    assert_eq!(f.labels.len(), LABELS.len());
    assert_eq!(f.stats.labels_from_game, 2);
}

#[test]
fn margit_s_health_absorptions_and_resistances() {
    let d = detail();
    // His row's health times the area's rate, as in the game: 4,174.
    let (hp, res) = scaled(&d.npcs[&21300014], &d.scales);
    assert_eq!(hp, 4174);
    assert_eq!(
        res,
        [Some(316), Some(316), Some(316), Some(316), None, None]
    );
    // In the file: by his reward's flag, with the picture of his reward
    // (no text of the game's tells of him).
    let mut margit = entry(
        60510,
        EntrySource::Boss,
        Some("Margit, the Fell Omen"),
        vec![item(1, 10040, "Talisman Pouch", 3073)],
    );
    margit.npc = Some(21300014);
    let mut l = list(vec![margit]);
    l.texts.insert(
        "1:10040".into(),
        ItemText {
            info: None,
            caption: Some("A pouch for holding talismans.".into()),
        },
    );
    let f = build(&params(), &d, &names(), &l);
    let b = &f.bosses[&60510];
    assert_eq!((b.npc, b.hp), (21300014, 4174));
    // Weak to slashes, strong against holy.
    assert_eq!(b.neg, [0.0, 0.0, -10.0, 0.0, 0.0, 0.0, 0.0, 40.0]);
    assert_eq!(b.res[0], Some(316));
    assert_eq!(b.res[4], None);
    assert_eq!(
        (b.about.as_deref(), b.pic, b.pic_of.as_str()),
        (None, 3073, "reward")
    );
    assert_eq!(f.stats.bosses_without_text, vec!["Margit, the Fell Omen"]);
    assert_eq!(f.stats.bosses, 1);
}

#[test]
fn a_boss_s_text_and_picture() {
    // Godrick: the remembrance among the rewards of his other flag tells
    // of him and gives the picture, for both flags.
    let mut rune = entry(
        171,
        EntrySource::Boss,
        Some("Godrick the Grafted"),
        vec![item(1, 191, "Godrick's Great Rune", 50)],
    );
    rune.npc = Some(47500014);
    let remembrance = entry(
        510010,
        EntrySource::Boss,
        Some("Godrick the Grafted"),
        vec![item(1, 2950, "Remembrance of the Grafted", 163)],
    );
    // A field boss whose reward's description names it.
    let sentinel = entry(
        530100,
        EntrySource::Boss,
        Some("Tree Sentinel"),
        vec![item(2, 18050000, "Golden Halberd", 700)],
    );
    // Not bosses: no facts.
    let npc = entry(400049, EntrySource::Npc, Some("Kalé"), vec![]);
    let mut l = list(vec![rune, remembrance, sentinel, npc]);
    l.texts.insert(
        "2:18050000".into(),
        ItemText {
            info: None,
            caption: Some("A made-up pole for the Tree Sentinels.".into()),
        },
    );
    let f = build(&params(), &detail(), &names(), &l);
    assert_eq!(f.bosses.len(), 3);
    for flag in [171, 510010] {
        let b = &f.bosses[&flag];
        assert_eq!(b.about.as_deref(), Some("1:2950"), "{flag}");
        assert_eq!((b.pic, b.pic_of.as_str()), (163, "remembrance"), "{flag}");
    }
    // Godrick's row is not among the rows: no numbers, and counted.
    assert_eq!((f.bosses[&171].npc, f.bosses[&171].hp), (0, 0));
    assert_eq!(f.stats.bosses_without_row, 3);
    let b = &f.bosses[&530100];
    assert_eq!(b.about.as_deref(), Some("2:18050000"));
    assert_eq!((b.pic, b.pic_of.as_str()), (700, "reward"));
    assert_eq!(
        f.stats.bosses_with_text,
        vec!["Godrick the Grafted", "Tree Sentinel"]
    );
    assert!(f.stats.bosses_without_text.is_empty());
}

#[test]
fn built_once_and_again_when_the_rows_change() {
    let dir = std::env::temp_dir().join(format!("codex-details-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let l = list(vec![entry(
        1,
        EntrySource::Treasure,
        None,
        vec![item(2, 2000000, "Longsword", 0)],
    )]);
    let asked = std::cell::Cell::new(0);
    let texts = || {
        asked.set(asked.get() + 1);
        Ok(names())
    };
    let mut d = detail();
    let first = ensure(&dir, &params(), &d, &l, &texts).unwrap();
    assert!(first.built);
    assert_eq!(first.file.lang, "engus");
    let again = ensure(&dir, &params(), &d, &l, &texts).unwrap();
    assert!(!again.built);
    assert_eq!(again.file, first.file);
    assert_eq!(asked.get(), 1);
    // A regulation change (a patch, a mod) builds them again.
    d.weapons.get_mut(&2000000).unwrap().attack[0] = 111;
    let changed = ensure(&dir, &params(), &d, &l, &texts).unwrap();
    assert!(changed.built);
    assert_ne!(changed.file.build, first.file.build);
    assert_eq!(changed.file.items["2:2000000"].atk, Some([111, 0, 0, 0, 0]));
    // Without rows there is nothing to build.
    assert!(ensure(&dir, &params(), &DetailParams::default(), &l, &texts).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_dlc_s_placeholder_texts_do_not_replace_the_game_s() {
    use crate::fmg::tests::build as fmg;
    use crate::tests::bnd4;
    let base = fmg(&[(10, Some("No Skill")), (115, Some("Square Off"))]);
    let dlc = fmg(&[(10, Some("DLC dummy")), (300, Some("Blind Spot"))]);
    let goods = fmg(&[(1, Some("x"))]);
    let weapons = fmg(&[(1, Some("y"))]);
    let bnd = bnd4(&[
        ("N:\\msg\\GoodsName.fmg", &goods),
        ("N:\\msg\\WeaponName.fmg", &weapons),
        ("N:\\msg\\ArtsName.fmg", &base),
        ("N:\\msg\\ArtsName_dlc02.fmg", &dlc),
    ]);
    let mut n = Names::from_msgbnd(&bnd).unwrap();
    assert_eq!(n.arts[&10], "No Skill");
    assert_eq!(n.arts[&300], "Blind Spot");
    // The menu's texts, from their own binder.
    let menu = fmg(&[(11351, Some("Weight")), (63000, Some("Usable on\nswords"))]);
    let other = fmg(&[(11351, Some("not this file"))]);
    n.add_menu(&bnd4(&[
        ("N:\\msg\\GR_LineHelp.fmg", &other),
        ("N:\\msg\\GR_MenuText.fmg", &menu),
    ]))
    .unwrap();
    assert_eq!(n.menu(11351), Some("Weight"));
    assert_eq!(n.menu(63000), Some("Usable on\nswords"));
    assert_eq!(n.menu(1), None);
}

// --- one item (stage 36) -------------------------------------------------------

/// The rows of the one-item tests: the fixture's, with the Heavy
/// Longsword's +10 and Moonveil (a somber weapon) at +3 and +10, as the
/// game has them (1.16.1).
fn one_detail() -> DetailParams {
    let mut d = detail();
    let mut moonveil = weapon(
        13,
        6.5,
        [73, 87, 0, 0, 0],
        [12.0, 50.0, 60.0, 0.0, 0.0],
        [12, 18, 23, 0, 0],
    );
    (moonveil.guard, moonveil.guard_boost) = ([31.0, 57.0, 26.0, 26.0, 26.0], 31);
    (moonveil.skill, moonveil.gem_mount, moonveil.reinforce) = (1178, 0, 2200);
    (moonveil.material_set, moonveil.max_level) = (2200, 10);
    d.weapons.insert(9060000, moonveil);
    let rates = |attack: f32, scaling: [f32; 5], guard_boost: f32| ReinforceStats {
        attack: [attack; 5],
        scaling,
        guard_boost,
        ..Default::default()
    };
    d.reinforce
        .insert(110, rates(1.51, [2.3, 0.0, 1.4, 1.4, 1.4], 1.05));
    d.reinforce.insert(2203, rates(1.435, [1.24; 5], 1.03));
    d.reinforce.insert(2210, rates(2.45, [1.8; 5], 1.1));
    d
}

fn one_names() -> Names {
    let mut n = names();
    for (id, name) in [
        (2000000, "Longsword"),
        (2000100, "Heavy Longsword"),
        (9060000, "Moonveil"),
    ] {
        n.weapons.insert(id, name.to_string());
    }
    n.armour.insert(1500000, "Knight Helm".into());
    n.talismans.insert(1000, "Crimson Amber Medallion".into());
    n.infos
        .insert((LOT_WEAPON, 2000000), "Straight sword of a knight".into());
    n.captions
        .insert((LOT_WEAPON, 2000000), "A made-up description.".into());
    n.arts.insert(1178, "Transient Moonlight".into());
    n
}

fn one_params() -> GameParams {
    let mut p = params();
    for (id, icon) in [(2000000, 10040), (9060000, 10326)] {
        p.weapons
            .insert(id, crate::category::WeaponRow { icon, wep_type: 13 });
    }
    p.armour_icons.insert(1500000, 1234);
    p.talisman_icons.insert(1000, 4000);
    p
}

fn one_item(t: &str, id: i32) -> one::OneItem {
    let t = one::lot_category(t).unwrap();
    one::one(&one_params(), &one_detail(), &one_names(), t, id).unwrap()
}

#[test]
fn a_heavy_longsword_at_plus_10() {
    let h = one_item("weapon", 2000110);
    assert_eq!(h.name.as_deref(), Some("Heavy Longsword +10"));
    // The plain weapon's texts and icon.
    assert_eq!(h.info.as_deref(), Some("Straight sword of a knight"));
    assert_eq!(h.icon, 10040);
    let f = h.facts.as_ref().unwrap();
    assert_eq!((f.kind.as_str(), f.level), ("weapon", 10));
    // 105 x 1.51; strength 48 x 2.3 = 110 (B); guard boost 30 x 1.05.
    assert_eq!(f.atk, Some([158, 0, 0, 0, 0]));
    assert_eq!(
        f.scl.as_ref().map(|s| s.join(",")).as_deref(),
        Some("B,,,,")
    );
    assert_eq!(f.boost, Some(31));
    assert_eq!(f.aff.as_deref(), Some("Heavy"));
    let u = h.upgrade.as_ref().unwrap();
    assert_eq!(
        (u.row, u.base, u.level, u.max, u.reinforce),
        (2000100, 2000000, 10, 25, 110)
    );
    assert_eq!(
        (u.affinity_id, u.affinity.as_deref()),
        (Some(1), Some("Heavy"))
    );
    // The skill travels with it.
    assert_eq!(h.skills[&115].name, "Square Off");
    // The page reads it as an entry of details.json, flattened.
    let v = serde_json::to_value(&h).unwrap();
    assert_eq!(
        (v["k"].as_str(), v["level"].as_u64()),
        (Some("weapon"), Some(10))
    );
    assert_eq!(v["atk"][0], 158);
    assert_eq!(v["upgrade"]["affinity"], "Heavy");
    let back: one::OneItem = serde_json::from_value(v).unwrap();
    assert_eq!(back, h);
}

#[test]
fn a_plain_longsword_is_standard_and_a_somber_weapon_has_no_affinity() {
    let l = one_item("2", 2000000);
    assert_eq!(l.name.as_deref(), Some("Longsword"));
    let u = l.upgrade.unwrap();
    assert_eq!((u.level, u.affinity_id, u.reinforce), (0, Some(0), 0));
    assert_eq!(u.affinity.as_deref(), Some("Standard"));
    assert_eq!(l.facts.unwrap().atk, Some([110, 0, 0, 0, 0]));
    // Moonveil +3: 73 and 87 x 1.435; dexterity 50 and intelligence 60 x
    // 1.24 (C, C), strength 12 x 1.24 (E).
    let m = one_item("weapon", 9060003);
    assert_eq!(m.name.as_deref(), Some("Moonveil +3"));
    assert_eq!(m.icon, 10326);
    let f = m.facts.as_ref().unwrap();
    assert_eq!(f.atk, Some([104, 124, 0, 0, 0]));
    assert_eq!(
        f.scl.as_ref().map(|s| s.join(",")).as_deref(),
        Some("E,C,C,,")
    );
    assert_eq!((f.level, f.boost, f.skill_fixed), (3, Some(31), true));
    let u = m.upgrade.as_ref().unwrap();
    assert_eq!((u.max, u.reinforce, u.affinity_id), (10, 2203, None));
    assert_eq!(m.skills[&1178].name, "Transient Moonlight");
    // At +10, as the game's menu shows it: 178 and 213.
    let f = one_item("weapon", 9060010).facts.unwrap();
    assert_eq!(f.atk, Some([178, 213, 0, 0, 0]));
    assert_eq!(
        f.scl.as_ref().map(|s| s.join(",")).as_deref(),
        Some("E,B,B,,")
    );
}

#[test]
fn armour_talismans_and_unknown_items() {
    let a = one_item("protector", 1500000);
    assert_eq!((a.name.as_deref(), a.icon), (Some("Knight Helm"), 1234));
    assert_eq!(a.facts.unwrap().poise, Some(8));
    assert!(a.upgrade.is_none());
    for t in ["armour", "armor", "3"] {
        assert_eq!(one::lot_category(t), Some(LOT_ARMOUR));
    }
    let t = one_item("talisman", 1000);
    assert_eq!(t.name.as_deref(), Some("Crimson Amber Medallion"));
    assert_eq!((t.icon, t.facts.unwrap().wgt), (4000, Some(0.3)));
    assert_eq!(one::lot_category("accessory"), Some(LOT_TALISMAN));
    assert_eq!(one::lot_category("goods"), Some(LOT_GOODS));
    assert_eq!(one::lot_category("spoon"), None);
    // What the game does not know at all.
    let (p, d, n) = (one_params(), one_detail(), one_names());
    assert!(one::one(&p, &d, &n, LOT_TALISMAN, 999_999).is_none());
    assert!(one::one(&p, &d, &n, LOT_WEAPON, 77_000_000).is_none());
}
