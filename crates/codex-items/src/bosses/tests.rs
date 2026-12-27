//! A boss's fight, text and picture, with made-up texts and item lists.

use super::*;
use crate::category::{Category, GoodsRow};
use crate::details::{NpcStats, ScaleStats};
use crate::{FightMember, ItemEntry, ItemText, Kind as ItemKind};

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

fn boss(flag: u32, who: &str, items: Vec<Item>) -> ItemEntry {
    ItemEntry {
        flag,
        kind: ItemKind::Reward,
        source: EntrySource::Boss,
        who: Some(who.into()),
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

/// Goods with a name and a description; `listed` ones are in the list's
/// texts too.
fn texts(l: &mut ItemsFile, n: &mut Names, goods: &[(i32, &str, &str, bool)]) {
    for &(id, name, caption, listed) in goods {
        n.goods.insert(id, name.to_string());
        n.captions.insert((LOT_GOODS, id), caption.to_string());
        if listed {
            l.texts.insert(
                text_key(LOT_GOODS, id),
                ItemText {
                    info: None,
                    caption: Some(caption.to_string()),
                },
            );
        }
    }
}

fn params() -> GameParams {
    let mut p = GameParams::default();
    // A remembrance (type 3), spirit ashes (type 7), plain goods.
    for (id, goods_type) in [(2950, 3), (200000, 7), (200100, 7)] {
        p.goods.insert(
            id,
            GoodsRow {
                goods_type,
                ..Default::default()
            },
        );
    }
    p
}

fn build_with(l: &ItemsFile, n: &Names, d: &DetailParams) -> (BTreeMap<u32, BossFacts>, Stats) {
    let mut stats = Stats::default();
    let b = build(&params(), d, n, l, &mut stats);
    (b, stats)
}

#[test]
fn mentions_whole_words_plurals_and_possessives() {
    assert_eq!(
        mentions("weapon of the cemetery shade.", "cemetery shade"),
        1
    );
    assert_eq!(
        mentions("the crucible knights of old", "crucible knight"),
        1
    );
    assert_eq!(mentions("margit's shackle binds margit", "margit"), 2);
    // Not inside another word, not another word's start.
    assert_eq!(mentions("omenkiller", "omen"), 0);
    assert_eq!(mentions("the misbegotten", "begotten"), 0);
    assert_eq!(mentions("knightly", "knight"), 0);
    assert_eq!(mentions("anything", ""), 0);
}

#[test]
fn the_text_and_picture_by_what_tells_of_the_boss() {
    let mut n = Names::default();
    let mut l = list(vec![
        // A remembrance among the rewards wins.
        boss(
            171,
            "Godrick the Grafted",
            vec![item(1, 191, "Godrick's Great Rune", 50)],
        ),
        boss(
            510010,
            "Godrick the Grafted",
            vec![item(1, 2950, "Remembrance of the Grafted", 163)],
        ),
        // A reward whose text names the boss.
        boss(
            530100,
            "Tree Sentinel",
            vec![item(1, 300, "Golden Halberd", 700)],
        ),
        // Its spirit ashes, in the list: the text and the picture.
        boss(
            520000,
            "Crystalian (Ringblade)",
            vec![item(1, 400, "Smithing-Stone Miner's Bell Bearing", 12)],
        ),
        // An item named after it that is not in the list: the text only,
        // the picture is the reward's.
        boss(
            60510,
            "Margit, the Fell Omen",
            vec![item(1, 10040, "Talisman Pouch", 3073)],
        ),
        // The rare part of the name on an item ("Agheel"), not the part
        // other dragons share ("Flying Dragon").
        boss(
            530110,
            "Flying Dragon Agheel",
            vec![item(1, 10060, "Dragon Heart", 90)],
        ),
        boss(
            530120,
            "Flying Dragon Greyll",
            vec![item(1, 10060, "Dragon Heart", 90)],
        ),
        // Only mentioned in a text.
        boss(
            520100,
            "Cemetery Shade",
            vec![item(1, 401, "Lhutel the Headless", 13)],
        ),
        // A word several bosses begin with says nothing.
        boss(
            530130,
            "Putrid Avatar",
            vec![item(1, 402, "Greenburst Crystal Tear", 14)],
        ),
        boss(
            530140,
            "Putrid Tree Spirit",
            vec![item(1, 403, "Golden Seed", 15)],
        ),
        // Nothing in the game tells of it.
        boss(
            530150,
            "Wormface",
            vec![item(1, 404, "Speckled Hardtear", 16)],
        ),
    ]);
    // The ashes are in the list (someone's pickup), so their icon is cut.
    l.entries.push(ItemEntry {
        source: EntrySource::Treasure,
        who: None,
        ..boss(1000, "", vec![item(1, 200000, "Crystalian Ashes", 777)])
    });
    texts(
        &mut l,
        &mut n,
        &[
            (
                191,
                "Godrick's Great Rune",
                "A made-up rune that Godrick left behind.",
                true,
            ),
            (
                2950,
                "Remembrance of the Grafted",
                "A made-up memory of Godrick the Grafted.",
                true,
            ),
            (
                300,
                "Golden Halberd",
                "A made-up pole for the Tree Sentinels.",
                true,
            ),
            (
                400,
                "Smithing-Stone Miner's Bell Bearing",
                "A bell bearing.",
                true,
            ),
            (
                200000,
                "Crystalian Ashes",
                "Ashen remains of a Crystalian.",
                true,
            ),
            (
                200001,
                "Crystalian Ashes +1",
                "Ashen remains of a Crystalian.",
                false,
            ),
            (
                10040,
                "Talisman Pouch",
                "A pouch for holding talismans.",
                true,
            ),
            (
                8000,
                "Margit's Shackle",
                "A shackle made up to hold the Fell Omen.",
                false,
            ),
            (10060, "Dragon Heart", "Heart of a dragon.", true),
            (
                6000,
                "Agheel's Flame",
                "Made-up fire of the Flying Dragon Agheel.",
                false,
            ),
            (6001, "Dragonfire", "Breath of a flying dragon.", false),
            (401, "Lhutel the Headless", "A headless knight.", true),
            (
                7000,
                "Mantis Blade",
                "Weapon of the Cemetery Shades.",
                false,
            ),
            (402, "Greenburst Crystal Tear", "A crystal tear.", true),
            (
                200100,
                "Putrid Corpse Ashes",
                "Ashes of putrid corpses.",
                true,
            ),
            (
                7001,
                "Staff of the Avatar",
                "Staff of the Erdtree Avatars.",
                true,
            ),
            (403, "Golden Seed", "A seed.", true),
            (404, "Speckled Hardtear", "A tear.", true),
        ],
    );
    let (b, stats) = build_with(&l, &n, &DetailParams::default());
    let got = |flag: u32| {
        let f = &b[&flag];
        (f.how.as_str(), f.from.as_deref(), f.pic, f.pic_of.as_str())
    };
    // Godrick: his remembrance for both of his flags.
    for flag in [171, 510010] {
        assert_eq!(
            got(flag),
            (
                "remembrance",
                Some("Remembrance of the Grafted"),
                163,
                "remembrance"
            )
        );
        assert_eq!(b[&flag].about.as_deref(), Some("1:2950"));
    }
    assert_eq!(
        got(530100),
        ("reward", Some("Golden Halberd"), 700, "reward")
    );
    // The ashes themselves, not their upgrade level.
    assert_eq!(
        got(520000),
        ("ashes", Some("Crystalian Ashes"), 777, "ashes")
    );
    assert_eq!(b[&520000].pic_name.as_deref(), Some("Crystalian Ashes"));
    assert_eq!(
        (b[&520000].about.as_deref(), &b[&520000].text),
        (Some("1:200000"), &None)
    );
    // Margit: the shackle's text travels in the details (not listed); the
    // picture stays his reward's.
    assert_eq!(
        got(60510),
        ("named", Some("Margit's Shackle"), 3073, "reward")
    );
    assert_eq!(b[&60510].about, None);
    assert_eq!(
        b[&60510].text.as_deref(),
        Some("A shackle made up to hold the Fell Omen.")
    );
    // Agheel by his name; Greyll has nothing ("Flying Dragon" is not his).
    assert_eq!(
        got(530110),
        ("mention", Some("Agheel's Flame"), 90, "reward")
    );
    assert_eq!(got(530120), ("", None, 90, "reward"));
    assert_eq!(got(520100), ("mention", Some("Mantis Blade"), 13, "reward"));
    // "Avatar" is the avatar's word, "Putrid" nobody's.
    assert_eq!(got(530130).1, Some("Staff of the Avatar"));
    assert_eq!(got(530140), ("", None, 15, "reward"));
    assert_eq!(got(530150), ("", None, 16, "reward"));
    assert_eq!(
        stats.bosses_without_text,
        vec!["Flying Dragon Greyll", "Putrid Tree Spirit", "Wormface"]
    );
    assert_eq!(stats.bosses_with_text.len(), 7);
    assert_eq!(stats.texts_by["mention"], 3);
    assert_eq!(
        (stats.pictures_by["ashes"], stats.pictures_by["remembrance"]),
        (1, 2)
    );
    assert_eq!(stats.bosses, 11);
}

#[test]
fn every_health_bar_of_a_fight_has_its_own_numbers() {
    let mut d = DetailParams::default();
    let row = |hp, fire: f32| NpcStats {
        hp,
        cut: [1.1, 1.0, 1.1, 1.1, 0.2, fire, 0.8, 0.8],
        resist: [159, 159, 159, 159, 999, 999],
        effects: vec![7040],
    };
    d.npcs.insert(20300024, row(1500, 0.8));
    d.npcs.insert(20310024, row(2000, 0.6));
    d.scales.insert(
        7040,
        ScaleStats {
            hp: 2.0,
            resist: [2.0; 6],
        },
    );
    let member = |name: &str, npc, phase, shares| FightMember {
        name: Some(name.into()),
        npc,
        phase,
        shares,
    };
    let mut rennala = boss(197, "Rennala, Queen of the Full Moon", vec![]);
    rennala.npc = Some(20310024);
    rennala.fight = vec![
        member("Rennala, Queen of the Full Moon", 20300024, 1, false),
        member("Rennala, Queen of the Full Moon", 20310024, 2, false),
        // A new name on the same row, a member without a row, and one
        // that shares the bar.
        member("Rennala, Unbound", 20310024, 3, false),
        member("A Sweeting", 0, 3, false),
        member("A Partner", 20300024, 3, true),
    ];
    let alone = boss(60510, "Margit, the Fell Omen", vec![]);
    let (b, stats) = build_with(&list(vec![rennala, alone]), &Names::default(), &d);
    let f = &b[&197];
    // The boss's own numbers are the reward's entity's.
    assert_eq!((f.npc, f.hp), (20310024, 4000));
    assert_eq!(f.fight.len(), 5);
    let m = &f.fight[0];
    assert_eq!((m.npc, m.hp, m.ph, m.same), (20300024, 3000, 1, false));
    assert_eq!(m.neg, [-10.0, 0.0, -10.0, -10.0, 80.0, 20.0, 20.0, 20.0]);
    assert_eq!(
        m.res,
        [Some(318), Some(318), Some(318), Some(318), None, None]
    );
    let m = &f.fight[1];
    assert_eq!((m.hp, m.ph, m.neg[5], m.same), (4000, 2, 40.0, false));
    assert!(f.fight[2].same, "the same row again");
    assert!(f.fight[3].same, "no row");
    assert!(f.fight[4].shares);
    assert!(b[&60510].fight.is_empty());
    assert_eq!(stats.fights, vec!["Rennala, Queen of the Full Moon: 5"]);
    // In the file only what is set.
    let json = serde_json::to_string(&b[&60510]).unwrap();
    assert!(!json.contains("fight") && !json.contains("from"), "{json}");
}
