//! The rewards of the questlines: the rules with a made-up item list, and
//! the real lines' rewards with made-up entries that carry the game's
//! flags and ids (no game data in the repo).

use super::super::rewards::{self, Ctx, Fix, How, QuestReward, Tie};
use super::*;

/// Prints every line's rewards from a real item list (a data folder of a
/// game run or of `codex-items-build`, with `params.json` beside it and a
/// `quests.json` for the NPCs' names): for looking the table over, not a
/// check. `CODEX_REWARDS_DATA=<folder> cargo test -p codex-items print_real_rewards -- --ignored --nocapture`
#[test]
#[ignore]
fn print_real_rewards() {
    let Ok(dir) = std::env::var("CODEX_REWARDS_DATA") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap();
    let items: crate::ItemsFile = serde_json::from_str(&read("items.json")).unwrap();
    let params: crate::GameParams = serde_json::from_str(&read("params.json")).unwrap();
    let old: serde_json::Value = serde_json::from_str(&read("quests.json")).unwrap();
    let npcs: BTreeMap<i32, String> = old["npcs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            (
                n["id"].as_i64().unwrap() as i32,
                n["name"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let name = |id: i32| npcs.get(&id).cloned();
    let ctx = Ctx {
        items: &items,
        npc_names: &params.npc_names,
        custom_weapons: &params.custom_weapons,
        name: &name,
    };
    let mut missing = Vec::new();
    let mut total = 0;
    for l in lines::LINES {
        let fixes = rewards::TABLE
            .iter()
            .find(|(id, _)| *id == l.id)
            .map_or(&[][..], |(_, f)| *f);
        let rs = rewards::for_line(l, fixes, &ctx, &mut missing);
        total += rs.len();
        println!(
            "== {} ({} steps, {} ends)",
            l.id,
            l.steps.len(),
            l.ends.len()
        );
        for r in rs {
            let at = match (r.step, r.end) {
                (Some(i), _) => format!("step {}", i + 1),
                (_, Some(i)) => format!(
                    "end {} locked by {:?}",
                    i + 1,
                    r.locked_by.iter().map(|j| j + 1).collect::<Vec<_>>()
                ),
                _ if r.dead => "dead".into(),
                _ => "line".into(),
            };
            let names: Vec<&str> = r.items.iter().map(|i| i.name.as_str()).collect();
            println!(
                "   {at:<24} {:?} {} {} | {}{}",
                r.how,
                r.flag,
                r.who.as_deref().unwrap_or("-"),
                names.join("; "),
                r.opens
                    .map_or(String::new(), |o| format!(" (opens {} at {})", o.n, o.by))
            );
        }
    }
    println!("{total} rewards; table flags not found: {missing:?}");
}

// --- made-up item lists with the game's flags and ids ------------------------------

use crate::merchants::{Merchant, Sells, Shop, Ware};
use crate::{Category, EntrySource as Src, Item, ItemEntry, Kind};

fn item(name: &str, t: i32, id: i32) -> Item {
    Item {
        name: name.to_string(),
        count: 1,
        id,
        lot_category: t,
        cat: Category::KeyItems,
        icon: 7,
        p: None,
    }
}

fn entry(flag: u32, source: Src, who: Option<&str>, items: Vec<Item>) -> ItemEntry {
    ItemEntry {
        flag,
        kind: Kind::Reward,
        source,
        who: who.map(str::to_string),
        npc: None,
        respawns: false,
        asset: None,
        instance: None,
        gates: Vec::new(),
        fight: Vec::new(),
        lot: 0,
        items,
        places: Vec::new(),
    }
}

const G: i32 = category::LOT_GOODS;
const W: i32 = category::LOT_WEAPON;
const A: i32 = category::LOT_TALISMAN;
const C: i32 = category::LOT_CUSTOM_WEAPON;

/// The NPCs' names as the game's English texts have them.
fn npc_name(id: i32) -> Option<String> {
    let name = match id {
        110600 => "Ranni the Witch",
        110610 => "Renna the Witch",
        121600 => "Blaidd the Half-Wolf",
        131600 => "Sorceress Sellen",
        131200 => "Witch-Hunter Jerren",
        134800 => "Millicent",
        122000 => "Alexander, Warrior Jar",
        130200 => "Gatekeeper Gostoc",
        131800 => "Yura, Hunter of Bloody Fingers",
        _ => return None,
    };
    Some(name.to_string())
}

/// The rewards of the real line `id` from `items`, with the real table.
fn rewards_of(id: &str, items: &crate::ItemsFile) -> Vec<QuestReward> {
    let npc_names = BTreeMap::from([(46000, 121600)]);
    let custom = BTreeMap::from([(5030, 9010000)]);
    let ctx = Ctx {
        items,
        npc_names: &npc_names,
        custom_weapons: &custom,
        name: &npc_name,
    };
    let line = lines::LINES.iter().find(|l| l.id == id).unwrap();
    let fixes = rewards::TABLE
        .iter()
        .find(|(l, _)| *l == id)
        .map_or(&[][..], |(_, f)| *f);
    let mut missing = Vec::new();
    rewards::for_line(line, fixes, &ctx, &mut missing)
}

fn list(entries: Vec<ItemEntry>) -> crate::ItemsFile {
    crate::ItemsFile {
        entries,
        ..Default::default()
    }
}

fn find(rs: &[QuestReward], flag: u32) -> &QuestReward {
    rs.iter()
        .find(|r| r.flag == flag)
        .unwrap_or_else(|| panic!("no reward {flag} in {rs:?}"))
}

/// The step index of the real line `id` whose done flags hold `flag`.
fn step_of(id: &str, flag: i64) -> usize {
    let line = lines::LINES.iter().find(|l| l.id == id).unwrap();
    line.steps
        .iter()
        .position(|s| s.done.iter().any(|all| all.contains(&flag)))
        .unwrap()
}

#[test]
fn ranni_gives_renna_s_gifts_her_ring_and_the_greatsword_at_the_end() {
    let items = list(vec![
        entry(
            60110,
            Src::Npc,
            Some("Renna the Witch"),
            vec![item("Spirit Calling Bell", G, 8158)],
        ),
        entry(
            400390,
            Src::Npc,
            Some("Renna the Witch"),
            vec![item("Lone Wolf Ashes", G, 232000)],
        ),
        entry(
            114,
            Src::Treasure,
            None,
            vec![item("Dark Moon Ring", A, 1150)],
        ),
        // Given at the cathedral; the item list knows no NPC for it.
        entry(
            400393,
            Src::Npc,
            None,
            vec![item("Dark Moon Greatsword", W, 3090000)],
        ),
        // Someone else's gift, and a chest of no line.
        entry(
            400150,
            Src::Npc,
            Some("Blaidd the Half-Wolf"),
            vec![item("Somber Smithing Stone [2]", G, 10161)],
        ),
        entry(
            1042367000,
            Src::Treasure,
            None,
            vec![item("Smithing Stone [1]", G, 10100)],
        ),
    ]);
    let rs = rewards_of("ranni", &items);
    assert_eq!(rs.len(), 4, "{rs:?}");
    // Renna's: the first step, by her name in the item list.
    assert_eq!(find(&rs, 60110).step, Some(0));
    assert_eq!(find(&rs, 400390).how, How::Gift);
    // The ring: the step whose flag it is (the library's chest).
    assert_eq!(find(&rs, 114).step, Some(step_of("ranni", 114)));
    assert_eq!(find(&rs, 114).how, How::Pickup);
    // The greatsword: the last step names it; its flag ends the line.
    let last = lines::LINES
        .iter()
        .find(|l| l.id == "ranni")
        .unwrap()
        .steps
        .len()
        - 1;
    assert_eq!(find(&rs, 400393).step, Some(last));
    // In the page's order: by step.
    let steps: Vec<usize> = rs.iter().filter_map(|r| r.step).collect();
    assert!(steps.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn sellen_s_two_endings_lock_each_other_s_rewards() {
    let mut items = list(vec![
        entry(
            400101,
            Src::Npc,
            Some("Sorceress Sellen"),
            vec![item("Glintstone Kris", W, 1070000)],
        ),
        entry(
            400106,
            Src::Enemy,
            Some("Sorceress Sellen"),
            vec![item("Sellen's Bell Bearing", G, 8913)],
        ),
        entry(
            400401,
            Src::Enemy,
            Some("Witch-Hunter Jerren"),
            vec![item("Eccentric's Hood", 3, 940000)],
        ),
        entry(
            400102,
            Src::Npc,
            Some("Sorceress Sellen"),
            vec![item("Sellian Sealbreaker", G, 8169)],
        ),
    ]);
    // The Twin Maiden Husks take her bell bearing.
    items.shops = vec![Shop {
        id: 100050,
        wares: (0..3)
            .map(|n| Ware {
                row: 100050 + n,
                item: item("Sorcery", G, 4000 + n),
                runes: 100,
                pay: Vec::new(),
                quantity: None,
                stock: None,
                release: None,
            })
            .collect(),
    }];
    items.merchants = vec![Merchant {
        id: "t600001110".into(),
        name: Some("Twin Maiden Husks".into()),
        places: Vec::new(),
        sells: vec![Sells {
            shop: 100050,
            title: None,
            unlock: Some(11109713),
            bell: Some(item("Sellen's Bell Bearing", G, 8913)),
        }],
    }];
    let rs = rewards_of("sellen", &items);
    // Gold sign: she sits in Rennala's place (end 1); red: she is dead.
    let kris = find(&rs, 400101);
    assert_eq!((kris.end, kris.locked_by.clone()), (Some(0), vec![1]));
    let eccentric = find(&rs, 400401);
    assert_eq!(eccentric.end, Some(0));
    let bell = find(&rs, 400106);
    assert_eq!((bell.end, bell.locked_by.clone()), (Some(1), vec![0]));
    assert_eq!(bell.how, How::Body);
    let opens = bell.opens.clone().unwrap();
    assert_eq!((opens.by.as_str(), opens.n), ("Twin Maiden Husks", 3));
    // A step's own gift stays the step's.
    assert_eq!(find(&rs, 400102).step, Some(2));
    // And Jerren's line: his attire is the gold sign's (his death).
    let rs = rewards_of("jerren", &items);
    assert_eq!(find(&rs, 400401).end, Some(1));
}

#[test]
fn millicent_s_outcomes() {
    let items = list(vec![
        entry(
            400320,
            Src::Npc,
            Some("Millicent"),
            vec![item("Prosthesis-Wearer Heirloom", A, 1070)],
        ),
        entry(
            400321,
            Src::Enemy,
            Some("Millicent"),
            vec![item("Unalloyed Gold Needle", G, 8196)],
        ),
        entry(
            400323,
            Src::Enemy,
            Some("Millicent"),
            vec![item("Millicent's Prosthesis", A, 1250)],
        ),
        entry(
            400480,
            Src::Npc,
            None,
            vec![item("Rotten Winged Sword Insignia", A, 2081)],
        ),
        entry(
            400324,
            Src::Treasure,
            None,
            vec![item("Miquella's Needle", G, 8195)],
        ),
        entry(
            1048387500,
            Src::Enemy,
            Some("Millicent"),
            vec![item("Sacramental Bud", G, 15000)],
        ),
    ]);
    let rs = rewards_of("millicent", &items);
    assert_eq!(find(&rs, 400320).step, Some(1));
    // Helped: the insignia, her needle, the flower's needle.
    for f in [400321, 400480, 400324] {
        assert_eq!(
            (find(&rs, f).end, find(&rs, f).locked_by.clone()),
            (Some(0), vec![1]),
            "{f}"
        );
    }
    // Killed as her challenger: the prosthesis.
    assert_eq!(find(&rs, 400323).end, Some(1));
    // Her own drop when killed elsewhere: on her body.
    assert!(find(&rs, 1048387500).dead);
}

#[test]
fn blaidd_s_armour_is_given_when_he_is_put_to_rest() {
    let mut drop = entry(400199, Src::Enemy, None, vec![item("Spare Tooth", G, 9999)]);
    // Known only by its NpcParam row (46000 is named Blaidd).
    drop.npc = Some(46000);
    let items = list(vec![
        entry(
            400158,
            Src::Enemy,
            Some("Blaidd the Half-Wolf"),
            vec![
                item("Royal Greatsword", W, 4060000),
                item("Blaidd's Armor", 3, 170100),
            ],
        ),
        entry(
            400150,
            Src::Npc,
            Some("Blaidd the Half-Wolf"),
            vec![item("Somber Smithing Stone [2]", G, 10161)],
        ),
        drop,
    ]);
    let rs = rewards_of("blaidd", &items);
    let line = lines::LINES.iter().find(|l| l.id == "blaidd").unwrap();
    // The last step names the greatsword: the armour comes with it.
    assert_eq!(find(&rs, 400158).step, Some(line.steps.len() - 1));
    assert_eq!(find(&rs, 400158).items.len(), 2);
    assert_eq!(find(&rs, 400150).step, Some(step_of("blaidd", 1044349255)));
    assert!(find(&rs, 400199).dead);
}

#[test]
fn alexander_s_shard_is_his_end_and_the_jar_shard_the_other() {
    let items = list(vec![
        entry(
            400174,
            Src::Enemy,
            Some("Alexander, Warrior Jar"),
            vec![
                item("Shard of Alexander", A, 1231),
                item("Alexander's Innards", G, 8199),
            ],
        ),
        entry(
            400175,
            Src::Enemy,
            Some("Alexander, Warrior Jar"),
            vec![item("Warrior Jar Shard", A, 1230)],
        ),
        entry(
            400170,
            Src::Npc,
            Some("Alexander, Warrior Jar"),
            vec![item("Exalted Flesh", G, 1210)],
        ),
    ]);
    let rs = rewards_of("alexander", &items);
    let shard = find(&rs, 400174);
    assert_eq!(
        (shard.end, shard.locked_by.clone(), shard.how),
        (Some(0), vec![1], How::Body)
    );
    assert_eq!(find(&rs, 400175).end, Some(1));
    assert_eq!(find(&rs, 400170).step, Some(0));
}

#[test]
fn a_weapon_with_an_affinity_is_named_by_its_weapon() {
    // Yura's Nagakiba: lot category 6, row 5030 of weapon 9010000.
    let items = list(vec![entry(
        400163,
        Src::Enemy,
        Some("Yura, Hunter of Bloody Fingers"),
        vec![item("Nagakiba", C, 5030)],
    )]);
    let rs = rewards_of("yura", &items);
    assert_eq!(find(&rs, 400163).step, Some(step_of("yura", 1039529205)));
}

#[test]
fn stock_the_line_unlocks_is_a_shop_reward() {
    let mut items = list(Vec::new());
    items.shops = vec![Shop {
        id: 100000,
        wares: vec![
            Ware {
                row: 100180,
                item: item("Ancient Dragon Smithing Stone", G, 10140),
                runes: 20000,
                pay: Vec::new(),
                quantity: Some(1),
                stock: Some(100180),
                release: Some(10009516),
            },
            // Sold from the start: not a reward.
            Ware {
                row: 100181,
                item: item("Torch", W, 24000000),
                runes: 200,
                pay: Vec::new(),
                quantity: None,
                stock: None,
                release: None,
            },
        ],
    }];
    items.merchants = vec![Merchant {
        id: "t302001000".into(),
        name: Some("Gatekeeper Gostoc".into()),
        places: Vec::new(),
        sells: vec![Sells {
            shop: 100000,
            title: None,
            unlock: None,
            bell: None,
        }],
    }];
    let rs = rewards_of("gostoc", &items);
    assert_eq!(rs.len(), 1, "{rs:?}");
    let r = &rs[0];
    assert_eq!(
        (r.how, r.flag, r.rel, r.runes),
        (How::Shop, 100180, Some(10009516), Some(20000))
    );
    assert_eq!(r.who.as_deref(), Some("Gatekeeper Gostoc"));
    assert_eq!(r.end, Some(0));
}

#[test]
fn the_table_is_well_formed() {
    let mut ids = BTreeSet::new();
    for (id, fixes) in rewards::TABLE {
        assert!(ids.insert(*id), "{id} twice");
        let line = lines::LINES
            .iter()
            .find(|l| l.id == *id)
            .unwrap_or_else(|| panic!("{id}: no such line"));
        let mut flags = BTreeSet::new();
        for f in *fixes {
            let (flag, tie) = match *f {
                Fix::At(g, t) | Fix::Sold(g, t) => (g, Some(t)),
                Fix::Not(g) | Fix::From(g, _) => (g, None),
            };
            // A tie and a condition go together.
            let from = matches!(*f, Fix::From(..));
            assert!(flags.insert((flag, from)), "{id}: {flag} twice");
            match tie {
                Some(Tie::Step(n)) => {
                    assert!((1..=line.steps.len()).contains(&n), "{id}: step {n}")
                }
                Some(Tie::End(n)) => assert!((1..=line.ends.len()).contains(&n), "{id}: end {n}"),
                _ => {}
            }
        }
    }
}

#[test]
fn the_rewards_reach_the_file_and_its_flags() {
    let mut file = built(&[]);
    let items = list(vec![entry(
        60110,
        Src::Npc,
        Some("Renna the Witch"),
        vec![item("Spirit Calling Bell", G, 8158)],
    )]);
    let npc_names = BTreeMap::new();
    let custom = BTreeMap::new();
    let ctx = Ctx {
        items: &items,
        npc_names: &npc_names,
        custom_weapons: &custom,
        name: &npc_name,
    };
    rewards::add(&mut file, lines::LINES, rewards::TABLE, &ctx);
    let ranni = file.lines.iter().find(|l| l.id == "ranni").unwrap();
    assert_eq!(ranni.rewards.len(), 1);
    assert_eq!(file.stats.rewards.rewards, 1);
    assert_eq!(file.stats.rewards.by_how.get("gift"), Some(&1));
    assert!(
        file.stats
            .rewards
            .lines_without
            .contains(&"blaidd".to_string())
    );
    assert!(file.flags().contains(&60110));
    // Through JSON and back, as the page and the cache read it.
    let json = serde_json::to_string(&file).unwrap();
    assert!(json.contains("\"how\":\"gift\""));
    let back: QuestsFile = serde_json::from_str(&json).unwrap();
    assert_eq!(back, file);
}

/// Stage 72: what Thops drops is tied to his death at the academy (his
/// line's first end where he dies), not to the step whose text names it;
/// his death in the church does not lock it out. His gifts stay put.
#[test]
fn thops_s_bell_bearing_waits_for_his_death() {
    let items = list(vec![
        entry(
            400360,
            Src::Enemy,
            Some("Sorcerer Thops"),
            vec![item("Thops's Bell Bearing", G, 8919)],
        ),
        entry(
            400362,
            Src::Npc,
            Some("Sorcerer Thops"),
            vec![item("Thops's Barrier", 5, 4630)],
        ),
    ]);
    let rewards = rewards_of("thops", &items);
    let bell = rewards.iter().find(|r| r.flag == 400360).unwrap();
    assert_eq!(bell.how, How::Body);
    assert_eq!((bell.step, bell.end), (None, Some(0)), "{bell:?}");
    assert!(bell.locked_by.is_empty(), "he dies at both ends: {bell:?}");
    let gift = rewards.iter().find(|r| r.flag == 400362).unwrap();
    assert_eq!(
        (gift.step, gift.end, &gift.locked_by),
        (None, Some(0), &vec![1])
    );
}

/// The ends where the NPC dies are set by hand, only where known: a body
/// reward of another line keeps its tie.
#[test]
fn only_thops_s_ends_say_he_dies() {
    let dying: Vec<&str> = lines::LINES
        .iter()
        .filter(|l| l.ends.iter().any(|e| e.dies))
        .map(|l| l.id)
        .collect();
    assert_eq!(dying, ["thops"]);
    let items = list(vec![entry(
        400051,
        Src::Enemy,
        Some("Gatekeeper Gostoc"),
        vec![item("Gostoc's Bell Bearing", G, 8941)],
    )]);
    let r = &rewards_of("gostoc", &items)[0];
    assert!(r.dead && r.end.is_none(), "{r:?}");
}

/// A reward on a body whose step is done by its own pickup only would wait
/// for good: it has a condition of its own in the table, or an end or a
/// death it is tied to. One is left waiting: the sword of D's brother.
#[test]
fn no_body_reward_waits_for_its_own_pickup() {
    let body = |flag, who| entry(flag, Src::Enemy, who, vec![item("A thing", G, 1)]);
    // Those of the game's item list (1.16.1); a gift or a chest is ready
    // before its step is done, and needs none.
    for (id, flag, who) in [
        ("thops", 540_206, None),
        ("latenna", 400_130, Some("Old Albus")),
        ("igon", 400_710, Some("Igon")),
        ("d-brother", 400_349, Some("D, Hunter of the Dead")),
        // Two spots, a condition each: none here, or both would be free.
        ("d-brother", 400_348, Some("D, Beholder of Death")),
    ] {
        let line = lines::LINES.iter().find(|l| l.id == id).unwrap();
        let rs = rewards_of(id, &list(vec![body(flag, who)]));
        let step = rs[0].step.unwrap_or_else(|| panic!("{id} {flag}: {rs:?}"));
        assert_eq!(line.steps[step].done, [[i64::from(flag)]], "{id} {flag}");
        assert_eq!(rs[0].from.is_some(), flag != 400_348, "{id} {flag}");
    }
}

/// The conditions, by the flags the scripts use: a thing is ready only
/// while it lies at its entry's own spot.
#[test]
fn a_reward_is_ready_only_at_its_own_spot() {
    let body = |flag, who| entry(flag, Src::Enemy, who, vec![item("A thing", G, 1)]);
    let from = |id: &str, flag, on: &[u32]| {
        let rs = rewards_of(id, &list(vec![body(flag, None)]));
        let from = rs[0].from.clone().unwrap();
        from.holds(&|f| on.contains(&f))
    };
    assert!(!from(
        "thops",
        540_206,
        &[1_039_399_206, 1_039_399_220, 400_362]
    ));
    assert!(from("thops", 540_206, &[3803]) && from("thops", 540_206, &[3803, 3805]));
    assert!(from("latenna", 400_130, &[]));
    // D's armour in the Hold: not while he stands there, nor when he was
    // killed in Limgrave.
    assert!(!from("d-brother", 400_349, &[4047]) && from("d-brother", 400_349, &[4048]));
    assert!(!from("d-brother", 400_349, &[4043, 4045]));
    // Igon's finger at the canyon: not while he still lies by the road.
    assert!(!from("igon", 400_710, &[]) && from("igon", 400_710, &[4267]));
    assert!(!from("igon", 400_710, &[2_048_429_219, 4265]));
    assert!(!from("igon", 400_710, &[2_048_429_219, 4263, 4267]));
    // What Igon carries when he is killed at the road: his other bow has a
    // flag of its own, and his last step is done by the ones at the canyon.
    assert!(!from("igon", 400_711, &[4265]) && from("igon", 400_711, &[4263, 4265]));
    assert!(!from("igon", 400_711, &[4263, 4267]));
    let igon = rewards_of("igon", &list(vec![body(400_711, Some("Igon"))]));
    assert!(igon[0].dead && igon[0].step.is_none(), "{igon:?}");
}

/// The condition reaches the file, and its flags are read from the game.
#[test]
fn a_reward_s_own_condition_is_watched() {
    let mut file = built(&[]);
    let on = |f: &QuestsFile| f.flags().contains(&987_654);
    let mut r = rewards_of(
        "thops",
        &list(vec![entry(540_206, Src::Enemy, None, vec![])]),
    )
    .remove(0);
    r.from = Some(Cond(vec![vec![Lit::Flag(987_654)]]));
    assert!(!on(&file));
    file.lines[0].rewards = vec![r];
    assert!(on(&file));
    let back: QuestsFile = serde_json::from_str(&serde_json::to_string(&file).unwrap()).unwrap();
    assert_eq!(back, file);
}
