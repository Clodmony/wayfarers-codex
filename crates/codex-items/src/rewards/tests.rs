//! The reward table and the call walk, on made-up event scripts. Each row
//! has a test with the arguments of one of its calls in the game's
//! scripts (ids only).

use super::*;
use crate::emevd::tests::{I, build, i};
use crate::emevd::{Event, Instruction, Param, parse};

fn script(name: &str, events: &[(u64, Vec<I>)]) -> Script {
    Script {
        name: name.into(),
        emevd: parse(&build(events)).unwrap(),
    }
}

/// A shared event shaped as `r` says: each lot argument reaches an award,
/// the entity argument a character check, the flag argument a flag check.
fn shared_event(r: &Row) -> (u64, Vec<I<'static>>) {
    let mut v = Vec::new();
    match r.at {
        At::Entity(a) => {
            let p: &'static [(usize, usize, usize)] = Box::leak(vec![(4, a, 4)].into_boxed_slice());
            v.push(i(4, 0, &[0, 0, 1], p));
        }
        At::BossFlag(a) => {
            let p: &'static [(usize, usize, usize)] = Box::leak(vec![(4, a, 4)].into_boxed_slice());
            v.push(i(3, 0, &[0, 0], p));
        }
        At::Nowhere => {}
    }
    for &l in r.lots {
        let p: &'static [(usize, usize, usize)] = Box::leak(vec![(0, l, 4)].into_boxed_slice());
        v.push(i(2003, 36, &[0], p));
    }
    (r.event as u64, v)
}

/// The rewards one call of `event` with `args` gives, in a block script.
fn call(event: u32, args: &[i32]) -> Scan {
    let r = TABLE.iter().find(|r| r.event == event).unwrap();
    let mut call = vec![0, event as i32];
    call.extend_from_slice(args);
    let (shared, block) = match r.file {
        File::CommonFunc => (
            script("common_func", &[shared_event(r)]),
            script("m60_42_36_00", &[(0, vec![i(2000, 6, &call, &[])])]),
        ),
        File::Common => (
            script(
                "common",
                &[shared_event(r), (0, vec![i(2000, 0, &call, &[])])],
            ),
            script("m60_42_36_00", &[]),
        ),
    };
    let files = [shared, block];
    let s = scan(&files);
    assert!(s.mismatched.is_empty(), "{:?}", s.mismatched);
    assert_eq!(s.calls.get(&event.to_string()), Some(&1));
    s
}

fn one(s: &Scan) -> &Reward {
    assert_eq!(s.rewards.len(), 1, "{:?}", s.rewards);
    &s.rewards[0]
}

fn row_of(event: u32) -> &'static Row {
    TABLE.iter().find(|r| r.event == event).unwrap()
}

#[test]
fn row_90005110_great_rune_at_its_tower() {
    let s = call(
        90005110,
        &[191, 9101, 34101650, 34100500, 8148, 806934, 9080, 60522, 0],
    );
    let r = one(&s);
    assert_eq!(
        (r.lot, &r.at, r.source),
        (34100500, &Where::Entity(34101650), Source::Treasure)
    );
}

#[test]
fn row_90005300_enemy_drop() {
    let r = one(&call(90005300, &[10000280, 10000280, 0, 0, 0])).clone();
    // Stormveil: the lot argument is 0 in this call (nothing awarded).
    assert_eq!(
        (r.lot, r.at, r.source),
        (0, Where::Entity(10000280), Source::Enemy)
    );
}

#[test]
fn row_90005301_enemy_drop_variant() {
    let r = one(&call(90005301, &[20000410, 20000410, 20001991, 0, 0])).clone();
    assert_eq!(
        (r.lot, r.at, r.source),
        (20001991, Where::Entity(20000410), Source::Enemy)
    );
}

#[test]
fn dlc_entity_ids_above_i32_max() {
    // A Furnace Golem: its entity 2246390200 reads as a negative i32.
    let golem = 2246390200u32 as i32;
    let r = one(&call(
        90005301,
        &[2046390200, golem, 2046390060, 1082130432, 0],
    ))
    .clone();
    assert_eq!((r.lot, r.at), (2046390060, Where::Entity(golem)));
    assert!(golem < 0 && is_entity(golem));
    assert!(!is_entity(0) && !is_entity(-1));
}

#[test]
fn row_90005390_enemy_in_an_area() {
    let r = one(&call(
        90005390,
        &[
            1035430220, 1035432220, 1035430220, 1035430230, 1, 1035430100,
        ],
    ))
    .clone();
    assert_eq!((r.lot, r.at), (1035430100, Where::Entity(1035430230)));
}

#[test]
fn row_90005555_item_at_a_button() {
    let r = one(&call(90005555, &[42007000, 42000000, 42001610])).clone();
    assert_eq!((r.lot, r.at), (42000000, Where::Entity(42001610)));
}

#[test]
fn row_90005632_painting_reward() {
    let r = one(&call(90005632, &[580040, 10001681, 80040])).clone();
    assert_eq!(
        (r.lot, r.at, r.source),
        (80040, Where::Entity(10001681), Source::Treasure)
    );
}

#[test]
fn row_90005724_drop_when_killed() {
    let r = one(&call(
        90005724,
        &[1041320290, 1041320290, 70000, 0, 1, 1041325291],
    ))
    .clone();
    assert_eq!(
        (r.lot, r.at, r.source),
        (70000, Where::Entity(1041320290), Source::Enemy)
    );
}

#[test]
fn row_90005750_npc_gift() {
    let r = one(&call(
        90005750,
        &[11051700, 6450, 4900, 9500, 9500, 11059206, 806780],
    ))
    .clone();
    assert_eq!(
        (r.lot, r.at, r.source),
        (4900, Where::Entity(11051700), Source::Npc)
    );
}

#[test]
fn row_90005768_two_lots_no_place() {
    let s = call(90005768, &[20000180, 106920, 400694, 106930, 400696, 4860]);
    let got: Vec<_> = s.rewards.iter().map(|r| (r.lot, r.at.clone())).collect();
    assert_eq!(got, [(106920, Where::Nowhere), (106930, Where::Nowhere)]);
}

#[test]
fn row_90005774_quest_lot_no_place() {
    let r = one(&call(90005774, &[7605, 11001985, 11001985])).clone();
    assert_eq!((r.lot, r.at), (11001985, Where::Nowhere));
}

#[test]
fn row_90005776_lot_no_place() {
    let r = one(&call(90005776, &[400614, 7623, 116100])).clone();
    assert_eq!((r.lot, r.at), (116100, Where::Nowhere));
}

#[test]
fn row_90005792_invader_drop() {
    let r = one(&call(
        90005792,
        &[11000180, 11002181, 11002182, 11000180, 11001952, 0],
    ))
    .clone();
    assert_eq!(
        (r.lot, r.at, r.source),
        (11001952, Where::Entity(11000180), Source::Enemy)
    );
}

#[test]
fn row_90005860_field_boss_tree_sentinel() {
    // The Tree Sentinel by the Church of Elleh and the Golden Halberd.
    let r = one(&call(90005860, &[1042360800, 0, 1042360800, 0, 30100, 0])).clone();
    assert_eq!(
        (r.lot, r.at, r.source, r.how),
        (
            30100,
            Where::Entity(1042360800),
            Source::Boss,
            How::Row(90005860)
        )
    );
    assert_eq!(r.block, "m60_42_36_00");
}

#[test]
fn row_90005861_field_boss_variant() {
    let r = one(&call(
        90005861,
        &[1034450800, 0, 1034450800, 1, 30210, 30061, 0],
    ))
    .clone();
    assert_eq!((r.lot, r.at), (30210, Where::Entity(1034450800)));
}

#[test]
fn row_90005880_evergaol() {
    let r = one(&call(
        90005880,
        &[
            1033420800, 1033420805, 1033422800, 1033420800, 30265, 2761020, 1033422805,
        ],
    ))
    .clone();
    assert_eq!(
        (r.lot, r.at, r.source),
        (30265, Where::Entity(1033420800), Source::Boss)
    );
}

#[test]
fn row_1100_remembrance_by_flag() {
    // Godrick: his defeated flag 9101 and the lot 10010.
    let s = call(1100, &[9101, 10010, 0, 510010]);
    let got: Vec<_> = s.rewards.iter().map(|r| (r.lot, r.at.clone())).collect();
    assert_eq!(
        got,
        [
            (10010, Where::BossFlags(vec![9101])),
            (0, Where::BossFlags(vec![9101]))
        ]
    );
    assert_eq!(s.rewards[0].block, "common");
}

#[test]
fn row_1200_boss_reward_by_flag() {
    let s = call(1200, &[9201, 20010, 0, 520010]);
    assert_eq!(s.rewards[0].lot, 20010);
    assert_eq!(s.rewards[0].at, Where::BossFlags(vec![9201]));
    assert_eq!(s.rewards[0].source, Source::Boss);
}

#[test]
fn every_row_has_a_test_and_a_unique_event() {
    let src = include_str!("tests.rs");
    let events: BTreeSet<u32> = TABLE.iter().map(|r| r.event).collect();
    assert_eq!(events.len(), TABLE.len());
    for r in &TABLE {
        assert!(
            src.contains(&format!("fn row_{}_", r.event)),
            "row {} has no test",
            r.event
        );
        // The row matches the event built from it.
        let (_, ins) = shared_event(r);
        let emevd = parse(&build(&[(r.event as u64, ins)])).unwrap();
        assert!(r.matches(emevd.get(r.event as u64).unwrap()), "{}", r.event);
    }
}

#[test]
fn derivation_from_the_event_parameters() {
    // 90005860 as the game has it (trimmed): X0 the flag, X8 the boss
    // (`2003:12`, `4:0`, `2004:5`), X16 the lot (`2003:36`).
    let ev = Event {
        id: 90005860,
        instructions: vec![
            Instruction {
                bank: 1003,
                id: 101,
                args: vec![0; 8],
            },
            Instruction {
                bank: 2004,
                id: 5,
                args: vec![0; 8],
            },
            Instruction {
                bank: 4,
                id: 0,
                args: vec![0; 16],
            },
            Instruction {
                bank: 2003,
                id: 36,
                args: vec![0; 4],
            },
            Instruction {
                bank: 2003,
                id: 12,
                args: vec![0; 8],
            },
        ],
        params: vec![
            Param {
                instruction: 0,
                target: 4,
                source: 0,
                len: 4,
            },
            Param {
                instruction: 1,
                target: 0,
                source: 8,
                len: 4,
            },
            Param {
                instruction: 2,
                target: 4,
                source: 8,
                len: 4,
            },
            Param {
                instruction: 3,
                target: 0,
                source: 16,
                len: 4,
            },
            Param {
                instruction: 4,
                target: 0,
                source: 8,
                len: 4,
            },
        ],
    };
    let d = derive(&ev);
    assert_eq!(d.lots, BTreeSet::from([16]));
    assert_eq!(d.entities, BTreeSet::from([8]));
    assert!(d.flags.is_empty());
    assert!(row_of(90005860).matches(&ev));
    // The lot moved to another argument (a game update): the row is off.
    let mut moved = ev.clone();
    moved.params[3].source = 20;
    assert!(!row_of(90005860).matches(&moved));
    // The boss moved away from the entity instructions.
    let mut no_boss = ev;
    for p in &mut no_boss.params {
        if p.source == 8 {
            p.source = 24;
        }
    }
    assert!(!row_of(90005860).matches(&no_boss));
}

#[test]
fn a_mismatched_row_is_not_used() {
    // common_func's 90005860 awards X12 instead of X16.
    let shared = script(
        "common_func",
        &[(
            90005860,
            vec![
                i(4, 0, &[0, 0, 1], &[(4, 8, 4)]),
                i(2003, 36, &[0], &[(0, 12, 4)]),
            ],
        )],
    );
    let block = script(
        "m60_42_36_00",
        &[(
            0,
            vec![i(
                2000,
                6,
                &[0, 90005860, 1042360800, 0, 1042360800, 0, 30100, 0],
                &[],
            )],
        )],
    );
    let s = scan(&[shared, block]);
    assert_eq!(s.mismatched, [90005860]);
    assert!(s.rewards.is_empty());
}

#[test]
fn block_events_find_their_entity() {
    let block = script(
        "m31_03_00_00",
        &[
            // A dungeon boss: its defeat and the reward in one event.
            (
                31032800,
                vec![
                    i(2003, 11, &[1, 31030800, 0, 904750000], &[]),
                    i(4, 0, &[2, 31030800, 1], &[]),
                    i(2003, 12, &[31030800, 0], &[]),
                    i(2003, 66, &[0, 9233, 1], &[]),
                    i(2003, 36, &[20330], &[]),
                ],
            ),
            // A death without a boss banner.
            (
                31030100,
                vec![
                    i(4, 0, &[0, 31030300, 1], &[]),
                    i(2003, 4, &[31030700], &[]),
                ],
            ),
            // An action button.
            (
                31030200,
                vec![
                    i(3, 24, &[0, 4350, 31031700], &[]),
                    i(2003, 36, &[31030710], &[]),
                ],
            ),
            // Only a flag: the boss whose defeat sets it.
            (
                31030300,
                vec![i(3, 0, &[0, 9233], &[]), i(2003, 36, &[31030720], &[])],
            ),
        ],
    );
    let s = scan(&[block]);
    let got: Vec<_> = s
        .rewards
        .iter()
        .map(|r| (r.lot, r.at.clone(), r.source, r.how))
        .collect();
    assert_eq!(
        got,
        [
            (20330, Where::Entity(31030800), Source::Boss, How::BlockBoss),
            (
                31030700,
                Where::Entity(31030300),
                Source::Enemy,
                How::BlockDeath
            ),
            (
                31030710,
                Where::Entity(31031700),
                Source::Npc,
                How::BlockButton
            ),
            (
                31030720,
                Where::BossFlags(vec![9233]),
                Source::Boss,
                How::BlockFlags
            ),
        ]
    );
    assert_eq!(s.bosses(&[9233]), [(31030800, "m31_03_00_00".to_string())]);
    // The boss's name: its health bar's text.
    assert_eq!(s.boss_names.get(&31030800), Some(&904750000));
}

#[test]
fn boss_flags_through_caller_arguments_and_shared_flags() {
    // A block's local event with parameters, started twice by event 0:
    // each sets its flag and handles its boss's defeat.
    let local = vec![
        i(2003, 12, &[0, 0], &[(0, 0, 4)]),
        i(2003, 66, &[0, 0, 1], &[(4, 4, 4)]),
    ];
    let mut events = vec![(
        0,
        vec![
            i(2000, 0, &[0, 7000, 1042330800, 9295], &[]),
            i(2000, 0, &[1, 7000, 1042370800, 9295], &[]),
            i(2000, 0, &[2, 7000, 1042380800, 9296], &[]),
            i(2000, 0, &[3, 7000, 1042390800, 9295], &[]),
        ],
    )];
    events.push((7000, local));
    let s = scan(&[script("m60_42_33_00", &events)]);
    assert_eq!(
        s.bosses(&[9296]),
        [(1042380800, "m60_42_33_00".to_string())]
    );
    // 9295 is set by three bosses: shared, not used.
    assert_eq!(s.boss_flags[&9295].len(), 3);
    assert!(s.bosses(&[9295]).is_empty());
    assert!(s.bosses(&[1]).is_empty());
}

#[test]
fn calls_pass_arguments_down() {
    // A block event with parameters starts the field boss's shared event
    // with its own arguments; event 0 starts it with the values.
    let r = row_of(90005860);
    let shared = script("common_func", &[shared_event(r)]);
    let block = script(
        "m60_42_36_00",
        &[
            (
                0,
                vec![i(2000, 0, &[0, 1042362000, 1042360800, 30100], &[])],
            ),
            (
                1042362000,
                vec![i(
                    2000,
                    6,
                    &[0, 90005860, 0, 0, 0, 0, 0, 0],
                    &[(16, 0, 4), (24, 4, 4)],
                )],
            ),
        ],
    );
    let s = scan(&[shared, block]);
    let r = one(&s);
    assert_eq!((r.lot, &r.at), (30100, &Where::Entity(1042360800)));
}

#[test]
fn a_block_starts_its_own_event_as_a_shared_one() {
    // 2000:6 with an event the shared file does not have: the block's own
    // (the Night's Cavalry of the Forbidden Lands).
    let shared = script("common_func", &[shared_event(row_of(90005860))]);
    let block = script(
        "m60_48_51_00",
        &[
            (
                0,
                vec![i(2000, 6, &[0, 1048512800, 1048510800, 1048510700], &[])],
            ),
            (
                1048512800,
                vec![
                    i(4, 0, &[0, 0, 1], &[(4, 0, 4)]),
                    i(2003, 12, &[0, 18], &[(0, 0, 4)]),
                    i(2003, 36, &[0], &[(0, 4, 4)]),
                ],
            ),
        ],
    );
    let s = scan(&[shared, block]);
    let r = one(&s);
    assert_eq!((r.lot, &r.at), (1048510700, &Where::Entity(1048510800)));
    assert_eq!((r.source, r.how), (Source::Boss, How::BlockBoss));
}

#[test]
fn awards_in_shared_events_outside_the_table_are_counted() {
    let shared = script(
        "common_func",
        &[(90009999, vec![i(2003, 36, &[0], &[(0, 0, 4)])])],
    );
    let block = script(
        "m60_42_36_00",
        &[(0, vec![i(2000, 6, &[0, 90009999, 5000], &[])])],
    );
    let s = scan(&[shared, block]);
    assert_eq!(s.calls.get("other 90009999"), Some(&1));
    assert_eq!(one(&s).at, Where::Nowhere);
    assert_eq!(one(&s).how, How::Other);
}

#[test]
fn loops_and_unknown_events_end() {
    // Event 1 starts itself and event 2, which does not exist.
    let s = scan(&[script(
        "m60_42_36_00",
        &[(1, vec![i(2000, 0, &[0, 1], &[]), i(2000, 0, &[0, 2], &[])])],
    )]);
    assert!(s.rewards.is_empty());
    assert!(!s.truncated);
}
