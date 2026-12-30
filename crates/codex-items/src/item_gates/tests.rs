use codex_core::itemgates::{ItemGates, Observed, SAYS_MAX};

use super::*;

fn entry(flag: u32, kind: &str, source: &str, blocks: &[&str]) -> ItemEntry {
    let places: Vec<_> = blocks
        .iter()
        .map(|b| serde_json::json!({ "block": b }))
        .collect();
    serde_json::from_value(serde_json::json!({
        "flag": flag, "kind": kind, "source": source, "lot": 1, "items": [], "places": places,
    }))
    .unwrap()
}

#[test]
fn the_table_is_sound() {
    let t = table();
    let mut ids: Vec<_> = t.iter().map(|g| &g.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), t.len());
    for g in &t {
        for says in [Some(&g.says), g.says_named.as_ref()].into_iter().flatten() {
            assert!(
                !says.is_empty() && says.chars().count() <= SAYS_MAX,
                "{says}"
            );
        }
        assert!(!g.how.is_empty());
        // Only what can be read clears; a lock always can.
        assert!(
            !g.kind.locks() || !g.flags.is_empty() || !g.items.is_empty(),
            "{}",
            g.id
        );
        // The plain texts name no one.
        for name in [
            "Ranni", "Loretta", "Radahn", "Mohg", "Maliketh", "Blaidd", "Iji", "Seluvis",
        ] {
            assert!(
                !g.says.contains(name) && !g.how.contains(name),
                "{}: {name}",
                g.id
            );
        }
    }
}

/// Where the page's tag says it all, no line repeats it; a line tells what
/// opens it, or how to get it. The tower's text sends no one to a person
/// who may be away.
#[test]
fn generic_ones_are_a_tag_only_and_the_tower_names_who_is_there() {
    let t = table();
    let tag_only: Vec<_> = t.iter().filter(|g| g.tag_only).map(|g| &*g.id).collect();
    assert_eq!(tag_only, ["enemy-drop", "boss-reward"]);
    let tower = t.iter().find(|g| g.id == "seluvis-rise").unwrap();
    let how = tower.how_named.as_ref().unwrap();
    assert!(how.contains("talk to everyone downstairs, then to Ranni again"));
    let says = tower.says_named.as_ref().unwrap();
    assert!(!how.contains("three downstairs") && !says.contains("three"));
}

#[test]
fn entries_get_their_gates_in_the_order_they_are_passed() {
    let of = |e: &ItemEntry| super::of(e).join(" ");
    assert_eq!(
        of(&entry(14_007_390, "corpse", "treasure", &["m14_00"])),
        "academy-key"
    );
    assert_eq!(
        of(&entry(114, "chest", "treasure", &["m14_00"])),
        "academy-key palace-key-chest"
    );
    assert_eq!(
        of(&entry(14_007_920, "chest", "treasure", &["m14_00"])),
        "crystal-cave-seal crystal-cave-boss"
    );
    assert_eq!(
        of(&entry(60_430, "chest", "treasure", &["m60_34_50"])),
        "three-sisters-loretta seluvis-rise"
    );
    assert_eq!(
        of(&entry(1_035_507_900, "chest", "treasure", &["m60_35_50"])),
        "night-and-flame-door"
    );
    let mut e = entry(540_272, "enemy", "enemy", &["m14_00"]);
    e.npc = Some(41_914_012);
    assert_eq!(of(&e), "academy-key scarab");
    let mut unseen = entry(540_370, "enemy", "enemy", &["m11_00"]);
    unseen.npc = Some(41_914_034);
    assert_eq!(of(&unseen), "scarab-invisible");
    e.npc = Some(36_000_024);
    assert_eq!(of(&e), "academy-key enemy-drop");
    // The Nameless White Masks invade: what they drop is looked for near them.
    let mut mask = entry(12_057_950, "enemy", "enemy", &["m12_05"]);
    mask.who = Some("Nameless White Mask".into());
    assert_eq!(of(&mask), "enemy-drop");
    // What a character carries is not tied to a place, nor one of several
    // places to what blocks only one of them.
    e.flag = 400_106;
    e.who = Some("Sorceress Sellen".into());
    assert_eq!(of(&e), "");
    assert_eq!(
        of(&entry(
            11_007_850,
            "corpse",
            "treasure",
            &["m11_00", "m11_05"]
        )),
        ""
    );
    assert_eq!(
        of(&entry(11_057_000, "corpse", "treasure", &["m11_05"])),
        "ashen-capital"
    );
    assert_eq!(
        of(&entry(520_810, "reward", "boss", &["m43_01"])),
        "dlc boss-reward"
    );
    // The two talismans that hang on a bell.
    for (flag, block) in [(2_050_407_000, "m61_50_40"), (2_053_467_600, "m61_53_46")] {
        assert_eq!(
            of(&entry(flag, "ground", "treasure", &[block])),
            "dlc finger-ruins-bell"
        );
    }
    assert_eq!(of(&entry(1, "gathered", "treasure", &["m14_00"])), "");
    assert_eq!(of(&entry(2, "corpse", "treasure", &["m60_42_36"])), "");
}

/// The memory stone's way: Loretta, then the tower's seal, then nothing.
#[test]
fn the_shipped_gates_clear_by_the_game_s_flags() {
    let mut e = entry(60_430, "chest", "treasure", &["m60_34_50"]);
    e.gates = super::of(&e);
    let file = serde_json::json!({ "gates": table(), "entries": [e] }).to_string();
    let g = ItemGates::read(file.as_bytes());
    let says = |flags: &[u32]| {
        let now = Observed {
            flags: flags.iter().copied().collect(),
            ..Default::default()
        };
        g.mark(&[60_430], &|_| false, Some(&now)).map(|m| m.says)
    };
    assert_eq!(
        says(&[]).unwrap(),
        "Locked: beat the boss of Caria Manor first"
    );
    assert_eq!(
        says(&[1_035_500_800]).unwrap(),
        "Sealed: a quest in the middle tower nearby opens it"
    );
    assert!(
        says(&[1_035_500_800, 1_034_509_413])
            .unwrap()
            .contains("serve Ranni")
    );
    assert_eq!(says(&[1_035_500_800, 1_034_500_739]), None);
}
