//! The questlines of review group B (stage 29b) against flag sets that
//! follow the order the game's scripts give: Thops, Latenna, Alexander,
//! Boc, Patches, Irina, Hyetta, Nepheli, Kenneth and Gideon.

use super::*;

fn real(id: &str) -> QuestLine {
    let all = build_lines(
        lines::LINES,
        &game(),
        &params(),
        &rows(),
        &places(),
        &names(),
    )
    .unwrap();
    all.lines.into_iter().find(|l| l.id == id).unwrap()
}

/// Progress, the current step and the end reached with these flags on.
fn at(line: &QuestLine, on: &[u32]) -> (Progress, Option<usize>, Option<usize>) {
    let st = line.state(&|f| on.contains(&f));
    (st.progress, st.step, st.end)
}

#[test]
fn thops_needs_the_gift_and_is_not_dead_in_the_academy() {
    let l = real("thops");
    // Heard, gift refused: met, still at the first step.
    assert_eq!(at(&l, &[1039399205]), (Progress::Active, Some(0), None));
    assert_eq!(at(&l, &[1039399205, 1039399206]).1, Some(1));
    assert_eq!(at(&l, &[1039399206, 1039399220]).1, Some(2));
    // He moved: the game sets his dead flag with the academy stage.
    let moved = [1039399206, 1039399220, 3806, 3803];
    assert_eq!(at(&l, &moved), (Progress::Active, Some(2), None));
    let looted = [1039399206, 1039399220, 3806, 3803, 400362];
    assert_eq!(at(&l, &looted), (Progress::Done, None, Some(0)));
    // Killed in the church.
    assert_eq!(
        at(&l, &[1039399206, 3805, 3803]),
        (Progress::Failed, None, Some(1))
    );
    // The scarab is its own, optional step.
    assert_eq!(l.steps[3].kind, StepKind::Optional);
    assert!(!l.state(&|f| looted.contains(&f)).done[3]);
}

#[test]
fn latenna_is_locked_when_the_left_half_comes_first() {
    let l = real("latenna");
    assert_eq!(at(&l, &[400130]), (Progress::Active, Some(1), None));
    assert_eq!(at(&l, &[400130, 1036419205]).1, Some(1));
    assert_eq!(at(&l, &[400130, 1036419209]).1, Some(2));
    // The left half after she joined: nothing is lost.
    assert_eq!(
        at(&l, &[400130, 1036419209, 1051587800]),
        (Progress::Active, Some(2), None)
    );
    assert_eq!(
        at(&l, &[400130, 1036419209, 1051587800, 1047589205]),
        (Progress::Done, None, Some(0))
    );
    // The left half first: locked, with or without a visit to the shack.
    assert_eq!(
        at(&l, &[400130, 1051587800]),
        (Progress::Locked, None, Some(1))
    );
    assert_eq!(at(&l, &[1036419215]).0, Progress::Locked);
    assert_eq!(at(&l, &[400130, 4103]), (Progress::Failed, None, Some(2)));
}

#[test]
fn alexander_moves_on_without_jarburg() {
    let l = real("alexander");
    let kinds: Vec<StepKind> = l.steps.iter().map(|s| s.kind).collect();
    use StepKind::{Optional as O, Step as S};
    assert_eq!(kinds, vec![S, O, O, S, O, S, S]);
    // Out of the hole, not yet thanked.
    assert_eq!(at(&l, &[1043399311]), (Progress::Active, Some(0), None));
    assert_eq!(at(&l, &[1043399311, 1043399307]).1, Some(3));
    // Never freed, met at the festival, spoken to after Radahn.
    let st = l.state(&|f| [1051369255, 1051369265, 1051369266].contains(&f));
    assert_eq!((st.progress, st.step), (Progress::Active, Some(5)));
    assert_eq!(st.done, vec![true, false, true, true, false, false, false]);
    // Coming near Mt. Gelmir's pool does not tick Jarburg.
    let st = l.state(&|f| [1051369266, 1035539204, 3670].contains(&f));
    assert!(!st.done[4]);
    assert_eq!(st.step, Some(5));
    assert_eq!(at(&l, &[1051369266, 1035539205]).1, Some(6));
    assert_eq!(
        at(&l, &[1035539205, 400174, 3663]),
        (Progress::Done, None, Some(0))
    );
    assert_eq!(
        at(&l, &[1043399307, 3663]),
        (Progress::Failed, None, Some(1))
    );
}

#[test]
fn boc_has_three_ends_and_needs_the_gold_needle() {
    let l = real("boc");
    assert_eq!(at(&l, &[1043379356]), (Progress::Active, Some(1), None));
    assert_eq!(at(&l, &[1043379356, 31159206]).1, Some(2));
    // Sewing at a grace; the gold needle in the bag is not the step.
    assert_eq!(at(&l, &[31159206, 1039409264, 1037467000]).1, Some(3));
    assert_eq!(at(&l, &[31159206, 1036489213, 1036489208]).1, Some(5));
    // The tear given, the area not loaded again: still open.
    assert_eq!(
        at(&l, &[1036489208, 11109808]),
        (Progress::Active, Some(5), None)
    );
    assert_eq!(
        at(&l, &[1036489208, 11109808, 1039409260]),
        (Progress::Done, None, Some(0))
    );
    assert_eq!(
        at(&l, &[1036489208, 11109808, 3948]),
        (Progress::Failed, None, Some(1))
    );
    assert_eq!(
        at(&l, &[1036489208, 11109812, 3949, 3943]),
        (Progress::Failed, None, Some(2))
    );
    // The pate early, at any grace: done.
    assert_eq!(at(&l, &[31159206, 1039409260]).0, Progress::Done);
}

#[test]
fn patches_must_be_in_the_manor_when_rykard_falls() {
    let l = real("patches");
    assert_eq!(at(&l, &[31009206]), (Progress::Active, Some(2), None));
    assert_eq!(at(&l, &[31009206, 3689]).1, Some(4));
    // Tragoth's reward is optional and not ticked by later steps.
    let st = l.state(&|f| [31009206, 3689, 400181].contains(&f));
    assert_eq!(st.step, Some(5));
    assert!(!st.done[3] && st.done[2]);
    assert_eq!(
        at(&l, &[31009206, 400181, 31009256, 3692]),
        (Progress::Done, None, Some(0))
    );
    // Rykard fell while he was elsewhere: the game marks him dead.
    assert_eq!(
        at(&l, &[31009206, 3687, 3683]),
        (Progress::Failed, None, Some(1))
    );
}

#[test]
fn irina_and_hyetta_share_a_dead_flag() {
    let irina = real("irina");
    assert_eq!(at(&irina, &[1045349205]), (Progress::Active, Some(0), None));
    assert_eq!(at(&irina, &[1045349207, 1043319206]).1, Some(2));
    assert_eq!(at(&irina, &[1043319207]).1, Some(3));
    assert_eq!(at(&irina, &[3409]).1, Some(4));
    assert_eq!(at(&irina, &[1033440180]).0, Progress::Done);
    // Killed as Irina (her first stage): failed, and Hyetta is locked.
    assert_eq!(
        at(&irina, &[1045349207, 3385, 3383]),
        (Progress::Failed, None, Some(1))
    );
    let hyetta = real("hyetta");
    assert_eq!(
        at(&hyetta, &[3385, 3383]),
        (Progress::Locked, None, Some(1))
    );
    // Killed as Hyetta: Irina's line is untouched.
    assert_eq!(at(&irina, &[3409, 3388, 3383]).0, Progress::Active);
    assert_eq!(
        at(&hyetta, &[1039409206, 3388, 3383]),
        (Progress::Failed, None, Some(2))
    );
    // The third grape: done only with the talk after the reload.
    assert_eq!(at(&hyetta, &[1038419205, 1038439206, 3390]).1, Some(2));
    assert_eq!(at(&hyetta, &[1038419205, 1038439209]).1, Some(3));
    // Her end sets the shared dead flag as well.
    assert_eq!(
        at(&hyetta, &[35009209, 3393, 3383]),
        (Progress::Done, None, Some(0))
    );
}

#[test]
fn nepheli_follows_her_talks_and_both_deadlines() {
    let l = real("nepheli");
    // A hit in Stormveil is not a meeting.
    assert_eq!(at(&l, &[10002780]).0, Progress::NotMet);
    assert_eq!(at(&l, &[10009705]), (Progress::Active, Some(1), None));
    // In the Hold, not yet spoken to.
    assert_eq!(at(&l, &[10009705, 4226]).1, Some(1));
    assert_eq!(at(&l, &[11109906, 11109909]).1, Some(2));
    // The village: her talk and the Omenkiller both.
    assert_eq!(at(&l, &[11109909, 1034429205]).1, Some(2));
    assert_eq!(at(&l, &[11109909, 1034429205, 1035420800]).1, Some(3));
    // Downstairs: the stage alone is not the talk.
    assert_eq!(at(&l, &[4228, 10009714]).1, Some(3));
    assert_eq!(at(&l, &[4228, 11109916]).1, Some(4));
    assert_eq!(at(&l, &[4228, 11109916, 11109921]).1, Some(5));
    assert_eq!(
        at(&l, &[11109921, 4229, 10009715, 400422]),
        (Progress::Done, None, Some(1))
    );
    assert_eq!(at(&l, &[11109919, 4230]), (Progress::Failed, None, Some(0)));
    // Gone at the burning of the Erdtree or at Maliketh's fall.
    assert_eq!(
        at(&l, &[11109909, 4227, 4223]),
        (Progress::Failed, None, Some(2))
    );
    // Kenneth is not asked for.
    assert!(!l.steps[5].done.0.iter().flatten().any(|lit| {
        let mut flags = BTreeSet::new();
        Cond(vec![vec![*lit]]).flags(&mut flags);
        flags.contains(&3587)
    }));
}

#[test]
fn kenneth_moves_after_the_pledge() {
    let l = real("kenneth");
    assert_eq!(l.steps.len(), 5);
    assert_eq!(at(&l, &[1045389205]), (Progress::Active, Some(1), None));
    // The dagger in hand, the pledge not given.
    assert_eq!(at(&l, &[1045389205, 400221]).1, Some(2));
    assert_eq!(at(&l, &[400221, 1045389222, 3586]).1, Some(3));
    assert_eq!(at(&l, &[1045389222, 1046369205]).1, Some(4));
    assert_eq!(at(&l, &[1046369205, 3587]), (Progress::Done, None, Some(0)));
    assert_eq!(
        at(&l, &[1045389205, 3583]),
        (Progress::Failed, None, Some(1))
    );
}

#[test]
fn gideon_at_the_table_and_in_the_study() {
    let l = real("gideon");
    // The table talk is optional; the study talk is the step.
    assert_eq!(at(&l, &[11109658]), (Progress::Active, Some(1), None));
    let st = l.state(&|f| [11109658, 11109659, 11109661].contains(&f));
    assert_eq!((st.step, st.done[0]), (Some(1), true));
    assert_eq!(at(&l, &[11109662, 11109664]).1, Some(4));
    // Ensha and the gifts are optional: three gifts of four are not all.
    let st = l.state(&|f| [11109664, 11109656, 68210, 400282, 400285].contains(&f));
    assert_eq!((st.done[2], st.done[3], st.step), (true, false, Some(4)));
    let all = [11109664, 68210, 400282, 400285, 400283];
    assert!(l.state(&|f| all.contains(&f)).done[3]);
    assert_eq!(at(&l, &[11109664, 510060]), (Progress::Done, None, Some(0)));
    // The Black Knifeprint is Rogier's, not his.
    assert!(l.steps.iter().all(|s| !s.text.contains("Knifeprint")));
}
