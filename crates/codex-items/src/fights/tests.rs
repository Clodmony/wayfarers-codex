//! Fights from made-up event scripts shaped like the game's (ids only).

use super::*;
use crate::emevd::parse;
use crate::emevd::tests::{I, build, i};
use crate::rewards::{Script, scan};

fn script(name: &str, events: &[(u64, Vec<I>)]) -> Script {
    Script {
        name: name.into(),
        emevd: parse(&build(events)).unwrap(),
    }
}

/// A bar event: ends when `flag` is set, then shows `bars` (entity, slot,
/// name).
fn bars(event: u64, flag: i32, bars: &[(i32, i32, i32)]) -> (u64, Vec<I<'static>>) {
    let mut v = vec![i(1003, 2, &[0, flag], &[])];
    for &(entity, slot, name) in bars {
        v.push(i(2003, 11, &[1, entity, slot, name], &[]));
    }
    (event, v)
}

/// A defeat event: the boss dies, its flag is set, `kills` die with it.
fn defeat(event: u64, boss: i32, flags: &[(i32, i32)], kills: &[i32]) -> (u64, Vec<I<'static>>) {
    let mut v = vec![i(4, 0, &[0, boss, 1, 0], &[])];
    v.extend(kills.iter().map(|&k| i(2004, 4, &[k, 0], &[])));
    v.push(i(2003, 12, &[boss, 15], &[]));
    v.extend(
        flags
            .iter()
            .map(|&(id, flag)| i(2003, id, &[0, flag, 1], &[])),
    );
    (event, v)
}

fn fights(files: &[Script]) -> Fights {
    scan(files).fights
}

#[test]
fn a_second_form_with_its_own_entity_is_a_later_phase() {
    // Raya Lucaria: the first bar is entity 801's, the second 800's; the
    // defeat sets the fight's flag with the network instruction. The
    // other boss of the block has its own flag and stays out.
    let f = fights(&[script(
        "m14_00_00_00",
        &[
            bars(14002810, 14000800, &[(14000801, 0, 902030000)]),
            bars(14002811, 14000800, &[(14000800, 0, 902030001)]),
            defeat(14002800, 14000800, &[(69, 14000800), (66, 9118)], &[]),
            bars(14002860, 14000850, &[(14000850, 0, 903181000)]),
            defeat(14002850, 14000850, &[(66, 14000850), (66, 9118)], &[]),
        ],
    )]);
    let m = f.of(&[14000800]);
    assert_eq!(m.len(), 2);
    assert_eq!(
        (m[0].entity, m[0].name, m[0].phase),
        (14000801, 902030000, 1)
    );
    assert_eq!(
        (m[1].entity, m[1].name, m[1].phase),
        (14000800, 902030001, 2)
    );
    assert!(m.iter().all(|x| !x.shares));
    // The other boss: itself alone.
    let m = f.of(&[14000850]);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].entity, 14000850);
    // Both are kept from the layouts.
    assert!(f.entities().contains(&14000801));
}

#[test]
fn a_new_name_on_the_same_character_and_bars_shown_again() {
    // The Elden Throne: one entity, two names; the first bar is shown
    // again by a later event (no news).
    let f = fights(&[script(
        "m11_05_00_00",
        &[
            bars(11052810, 11050800, &[(11050800, 0, 904720000)]),
            bars(11052811, 11050800, &[(11050800, 0, 904720001)]),
            bars(11052816, 11050800, &[(11050800, 0, 904720000)]),
            defeat(11052800, 11050800, &[(66, 11050800)], &[]),
        ],
    )]);
    let m = f.of(&[11050800]);
    assert_eq!(
        m.iter().map(|x| (x.name, x.phase)).collect::<Vec<_>>(),
        vec![(904720000, 1), (904720001, 2)]
    );
}

#[test]
fn partners_of_one_event_stand_together_the_reward_s_boss_first() {
    // Redmane Castle: the Misbegotten Warrior has the first slot, the
    // Crucible Knight is the one the reward names.
    let f = fights(&[script(
        "m60_51_36_00",
        &[
            bars(
                1051362810,
                1051360800,
                &[(1051360801, 0, 903460501), (1051360800, 1, 902500500)],
            ),
            defeat(1051362800, 1051360800, &[(66, 1051360800)], &[]),
        ],
    )]);
    let m = f.of(&[1051360800]);
    assert_eq!(
        m.iter().map(|x| (x.entity, x.phase)).collect::<Vec<_>>(),
        vec![(1051360800, 1), (1051360801, 1)]
    );
}

#[test]
fn several_in_a_row_then_three_at_once() {
    // Deeproot Depths: one champion, then one, then three together.
    let f = fights(&[script(
        "m12_03_00_00",
        &[
            bars(12032810, 12030800, &[(12030800, 0, 136100)]),
            bars(12032811, 12030800, &[(12030810, 0, 132500)]),
            bars(
                12032812,
                12030800,
                &[
                    (12030811, 0, 132900),
                    (12030813, 1, 137000),
                    (12030812, 2, 137100),
                ],
            ),
            defeat(12032800, 12030800, &[(66, 12030800)], &[]),
        ],
    )]);
    let m = f.of(&[12030800]);
    assert_eq!(
        m.iter().map(|x| x.phase).collect::<Vec<_>>(),
        vec![1, 2, 3, 3, 3]
    );
    assert_eq!(m[4].entity, 12030812);
}

#[test]
fn two_that_share_one_bar_are_the_ones_killed_with_it() {
    // Farum Azula: one bar (the duo's), two characters killed at its end.
    let f = fights(&[script(
        "m13_00_00_00",
        &[
            bars(13002860, 13000850, &[(13000850, 0, 903575000)]),
            defeat(13002850, 13000850, &[(66, 13000850)], &[13000851, 13000852]),
        ],
    )]);
    let m = f.of(&[13000850]);
    assert_eq!(m.len(), 3);
    assert!(!m[0].shares);
    assert_eq!(
        m[1..]
            .iter()
            .map(|x| (x.entity, x.shares))
            .collect::<Vec<_>>(),
        vec![(13000851, true), (13000852, true)]
    );
    // A boss with bars of its own partners kills its helpers: no members.
    let f = fights(&[script(
        "m14_00_00_00",
        &[
            bars(14002810, 14000800, &[(14000801, 0, 1), (14000800, 1, 2)]),
            defeat(14002800, 14000800, &[(66, 14000800)], &[14000810, 14000811]),
        ],
    )]);
    assert!(f.of(&[14000800]).iter().all(|x| !x.shares));
    // Many killed with it: its helpers.
    let f = fights(&[script(
        "m14_00_00_00",
        &[
            bars(14002810, 14000800, &[(14000800, 0, 1)]),
            defeat(
                14002800,
                14000800,
                &[(66, 14000800)],
                &[1, 2, 3, 4].map(|k| 14000810 + k),
            ),
        ],
    )]);
    assert_eq!(f.of(&[14000800]).len(), 1);
}

#[test]
fn flags_of_any_boss_and_other_blocks_tie_nothing() {
    // "A boss was defeated" (9000 here) is set by three bosses and checked
    // by every bar event; another block's event checks this boss's flag.
    let f = fights(&[
        script(
            "m10_00_00_00",
            &[
                (
                    10002810,
                    vec![
                        i(3, 0, &[0, 9000], &[]),
                        i(2003, 11, &[1, 10000800, 0, 904750000], &[]),
                    ],
                ),
                defeat(10002800, 10000800, &[(66, 10000800), (66, 9000)], &[]),
                (
                    10002860,
                    vec![
                        i(3, 0, &[0, 9000], &[]),
                        i(2003, 11, &[1, 10000850, 0, 902130000], &[]),
                    ],
                ),
                defeat(10002850, 10000850, &[(66, 10000850), (66, 9000)], &[]),
            ],
        ),
        script(
            "m11_00_00_00",
            &[
                bars(11002860, 10000850, &[(11000850, 0, 904720002)]),
                defeat(11002800, 11000800, &[(66, 11000800), (66, 9000)], &[]),
            ],
        ),
    ]);
    let m = f.of(&[10000850]);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].entity, 10000850);
    // A boss the scripts show no bar for: nothing.
    assert!(f.of(&[11000800]).is_empty());
    // A bar that is turned off (the first argument 0) is none.
    let f = fights(&[script(
        "m10_00_00_00",
        &[(10002810, vec![i(2003, 11, &[0, 10000800, 0, 1], &[])])],
    )]);
    assert!(f.bars.is_empty());
}

#[test]
fn a_shared_event_s_bar_takes_the_caller_s_entity() {
    // Field bosses: the shared event shows the bar of its argument.
    let f = fights(&[
        script(
            "common_func",
            &[(
                90005870,
                vec![i(2003, 11, &[1, 0, 0, 0], &[(4, 0, 4), (12, 4, 4)])],
            )],
        ),
        script(
            "m60_42_36_00",
            &[(
                0,
                vec![i(2000, 6, &[0, 90005870, 1042360800, 903251600, 18], &[])],
            )],
        ),
    ]);
    let m = f.of(&[1042360800]);
    assert_eq!(m.len(), 1);
    assert_eq!((m[0].name, m[0].phase), (903251600, 1));
    assert_eq!(f.bars[0].block, "m60_42_36_00");
}
