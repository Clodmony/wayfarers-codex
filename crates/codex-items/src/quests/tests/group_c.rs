//! The lines of review group C (stage 29c) with flag sets that follow the
//! order the game's scripts give: Rya, Tanith, Diallos, Yura, Bernahl,
//! Varré, the Dung Eater, Goldmask, Roderika, Gurranq, D's brother and
//! Jar-Bairn.

use super::*;

fn real() -> QuestsFile {
    build_lines(
        lines::LINES,
        &game(),
        &params(),
        &rows(),
        &places(),
        &names(),
    )
    .unwrap()
}

/// The state of the line `id` with the flags `on`.
fn at(file: &QuestsFile, id: &str, on: &[u32]) -> LineState {
    let line = file.lines.iter().find(|l| l.id == id).unwrap();
    line.state(&|f| on.contains(&f))
}

/// Progress, current step (from 1) and end reached (from 1).
fn summary(file: &QuestsFile, id: &str, on: &[u32]) -> (Progress, Option<usize>, Option<usize>) {
    let s = at(file, id, on);
    (s.progress, s.step.map(|i| i + 1), s.end.map(|i| i + 1))
}

use Progress::{Active, Done, Failed, Locked};

#[test]
fn rya_through_the_manor_and_her_three_ways_out() {
    let f = real();
    let rya = |on: &[u32]| summary(&f, "rya", on);
    assert_eq!(rya(&[1037429210]), (Active, Some(2), None));
    // In the manor: the serpent form after the first hunt.
    assert_eq!(rya(&[3427, 1038519205]), (Active, Some(3), None));
    assert_eq!(rya(&[3427, 16009306]), (Active, Some(4), None));
    // The second hunt: told of the Prison Town, then the Amnion.
    assert_eq!(rya(&[3428, 16009306, 16009318]), (Active, Some(5), None));
    assert_eq!(rya(&[3429, 16009318, 16009319]), (Active, Some(6), None));
    // The tonic: she is back in the drawing room, then the talisman.
    let tonic = [3430, 16009319, 16009327];
    assert_eq!(rya(&tonic), (Active, Some(7), None));
    assert_eq!(
        rya(&[3431, 16009319, 16009327, 16009335]),
        (Done, None, Some(2))
    );
    // Spared, and talked to again after Rykard.
    assert_eq!(rya(&[3431, 16009319, 16009328]), (Done, None, Some(3)));
    // Killed in the hidden room, as she asked; killed earlier is a failure.
    assert_eq!(rya(&[3423, 3429, 16009319]), (Done, None, Some(4)));
    assert_eq!(rya(&[3423, 3427]).0, Failed);
    // Rykard dead before the Amnion was hers.
    assert_eq!(rya(&[3431, 16009306]), (Failed, None, Some(1)));
    // The talisman without a way told apart still ends the line.
    assert_eq!(rya(&[400091]).0, Done);
}

#[test]
fn tanith_hunts_in_order_and_the_talk_after_rykard() {
    let f = real();
    let tanith = |on: &[u32]| summary(&f, "tanith", on);
    assert_eq!(tanith(&[400073]), (Active, Some(2), None));
    assert_eq!(tanith(&[400073, 400076]), (Active, Some(3), None));
    assert_eq!(tanith(&[400073, 400076, 400077]), (Active, Some(5), None));
    assert_eq!(
        tanith(&[400073, 400076, 400077, 400078]),
        (Active, Some(6), None)
    );
    let s = at(&f, "tanith", &[400073, 510220]);
    assert_eq!(s.progress, Done);
    // The talk in the manor comes before she sits in Rykard's hall.
    assert!(!s.done[6] && !s.done[7]);
    let s = at(&f, "tanith", &[400073, 510220, 16009246, 3109]);
    assert!(s.done[6] && !s.done[7]);
    assert!(at(&f, "tanith", &[510220, 3110]).done[7]);
    // Every hunt has a place of its own.
    let line = lines::LINES.iter().find(|l| l.id == "tanith").unwrap();
    for i in [1, 2, 4] {
        assert!(matches!(line.steps[i].at, lines::At::Entity(_)), "hunt {i}");
    }
}

#[test]
fn diallos_leaves_the_manor_and_needs_jar_bairn() {
    let f = real();
    let diallos = |on: &[u32]| summary(&f, "diallos", on);
    assert_eq!(diallos(&[11109406]), (Active, Some(2), None));
    assert_eq!(diallos(&[1037449205, 3447]), (Active, Some(3), None));
    // In the manor: his first talks do not finish the step.
    assert_eq!(
        diallos(&[11109430, 3448, 16009405, 16009406]),
        (Active, Some(4), None)
    );
    assert_eq!(diallos(&[3449, 16009416]), (Active, Some(5), None));
    assert_eq!(diallos(&[3456]), (Active, Some(5), None));
    // In Jarburg, then the raid.
    assert_eq!(diallos(&[3450, 1039449305]), (Active, Some(6), None));
    assert_eq!(diallos(&[3451, 3443, 1039449315]), (Done, None, Some(1)));
    // Rykard dead before he reached the manor; Jarburg hostile.
    assert_eq!(diallos(&[3457, 3443]), (Failed, None, Some(2)));
    assert_eq!(diallos(&[3450, 3442]), (Failed, None, Some(3)));
}

#[test]
fn jar_bairn_poachers_raid_and_innards() {
    let f = real();
    let jar = |on: &[u32]| summary(&f, "jar-bairn", on);
    assert_eq!(jar(&[1039449258, 3826]), (Active, Some(2), None));
    assert_eq!(
        jar(&[1039449258, 3826, 1039449263]),
        (Active, Some(3), None)
    );
    assert_eq!(jar(&[3827, 1039449278]), (Active, Some(4), None));
    assert_eq!(jar(&[3828, 1039449270]), (Active, Some(5), None));
    assert_eq!(jar(&[3829, 1039449291]), (Done, None, Some(1)));
    // The innards without the raid: the steps before are ticked by it.
    let s = at(&f, "jar-bairn", &[3826, 1039449258, 1039449291]);
    assert!(s.done.iter().all(|&d| d));
    assert_eq!(jar(&[3826, 3822]), (Failed, None, Some(2)));
}

#[test]
fn yura_ends_at_the_church_or_is_locked_at_the_mountaintops() {
    let f = real();
    let yura = |on: &[u32]| summary(&f, "yura", on);
    assert_eq!(yura(&[1043359255, 3626]), (Active, Some(2), None));
    assert_eq!(
        yura(&[1044389206, 1044389208, 3625]),
        (Active, Some(3), None)
    );
    // The fight at the gate alone does not finish the step: the talk does.
    assert_eq!(yura(&[3627, 7607]), (Active, Some(2), None));
    assert_eq!(yura(&[3630, 1035469207]), (Active, Some(4), None));
    assert_eq!(yura(&[3631, 1039529205]), (Active, Some(5), None));
    assert_eq!(yura(&[3631, 1039529205, 1039520180]), (Done, None, Some(1)));
    // Later at the Zamor Ruins the line stays done.
    assert_eq!(
        yura(&[3631, 1039529205, 1039520180, 1049539210]),
        (Done, None, Some(1))
    );
    // The Mountaintops reached with Yura still at the gate: the event
    // also sets the flag of the place he left.
    assert_eq!(
        yura(&[3631, 1049539210, 1035469209]),
        (Locked, None, Some(2))
    );
    // With him dead at the church and Eleonora still to fight, she
    // stays the current step after the lock.
    assert_eq!(
        yura(&[3631, 1039529205, 1049539210]),
        (Active, Some(5), None)
    );
}

#[test]
fn bernahl_request_farewell_and_the_manor_never_joined() {
    let f = real();
    let bernahl = |on: &[u32]| summary(&f, "bernahl", on);
    assert_eq!(bernahl(&[3886, 16009455]), (Active, Some(2), None));
    assert_eq!(bernahl(&[3886, 400290]), (Active, Some(3), None));
    assert_eq!(bernahl(&[3886, 400290, 400291]), (Active, Some(5), None));
    let s = at(&f, "bernahl", &[3887, 16009460, 400290, 400291]);
    assert!(s.done[3]);
    assert_eq!(s.step, Some(4));
    assert_eq!(bernahl(&[3887, 400292]), (Done, None, Some(1)));
    // Rykard dead before joining: his flags say dead, the line is locked,
    // and the invasion still ends it.
    assert_eq!(bernahl(&[3888, 3883]), (Locked, None, Some(2)));
    assert_eq!(bernahl(&[3888, 3883, 400292]), (Done, None, Some(1)));
    assert_eq!(bernahl(&[3885, 3883, 1042382711]).0, Failed);
}

#[test]
fn varre_invasions_or_magnus_then_the_cloth() {
    let f = real();
    let varre = |on: &[u32]| summary(&f, "varre", on);
    assert_eq!(varre(&[3188, 1035449205]), (Active, Some(2), None));
    assert_eq!(varre(&[3188, 1035449207]), (Active, Some(4), None));
    // Magnus is its own optional step and leaves the talk to do.
    let s = at(&f, "varre", &[3189, 1035449207, 7612]);
    assert!(s.done[2] && !s.done[3]);
    assert_eq!(s.step, Some(3));
    assert_eq!(varre(&[3190, 400033]), (Active, Some(5), None));
    assert_eq!(varre(&[3192, 400033, 1035449226]), (Done, None, Some(2)));
    assert_eq!(varre(&[3193, 3183, 12059166]), (Done, None, Some(1)));
    let line = lines::LINES.iter().find(|l| l.id == "varre").unwrap();
    assert_eq!(line.wiki, "White-Faced Varré");
    assert!(line.steps.iter().all(|s| s.kind != StepKind::NoReturn));
}

#[test]
fn dung_eater_boggart_before_the_invasion_and_the_potion() {
    let f = real();
    let de = |on: &[u32]| summary(&f, "dung-eater", on);
    assert_eq!(de(&[4246, 11109957]), (Active, Some(2), None));
    assert_eq!(de(&[4247, 35009306]), (Active, Some(4), None));
    let s = at(&f, "dung-eater", &[4247, 35009306, 400308]);
    assert!(s.done[2]);
    assert_eq!(s.step, Some(3));
    assert_eq!(de(&[4248, 1045520180]), (Active, Some(5), None));
    assert_eq!(de(&[4249, 11109959]), (Active, Some(6), None));
    assert_eq!(de(&[4249, 9504]), (Done, None, Some(1)));
    assert_eq!(de(&[4251, 11109959]), (Locked, None, Some(2)));
    assert_eq!(de(&[4247, 4243]).0, Failed);
}

#[test]
fn goldmask_riddle_flag_tonic_and_corhyn() {
    let f = real();
    let gm = |on: &[u32]| summary(&f, "goldmask", on);
    assert_eq!(gm(&[4206]), (Active, Some(2), None));
    assert_eq!(gm(&[4207, 1040529256]), (Active, Some(4), None));
    // Arriving in Leyndell sets 11009554: the riddle is still to solve.
    assert_eq!(gm(&[4208, 11009554]), (Active, Some(4), None));
    assert_eq!(gm(&[4209, 11009554, 11009555]), (Active, Some(5), None));
    assert_eq!(gm(&[4209, 11009555, 1051569355]), (Active, Some(7), None));
    // The tonic is optional and tells nothing about the other steps.
    let s = at(&f, "goldmask", &[4209, 11009555, 1051569361]);
    assert!(s.done[5] && !s.done[4]);
    assert_eq!(gm(&[4210, 11009555, 9500]), (Done, None, Some(1)));
    assert!(at(&f, "goldmask", &[4210, 9500, 11059207]).done[7]);
    assert!(at(&f, "goldmask", &[4211, 9500, 1051569362]).done[7]);
    assert_eq!(gm(&[4207, 4217, 4203]), (Failed, None, Some(2)));
}

#[test]
fn roderika_gurranq_and_ds_brother() {
    let f = real();
    let roderika = |on: &[u32]| summary(&f, "roderika", on);
    assert_eq!(roderika(&[1041389409]), (Active, Some(1), None));
    assert_eq!(roderika(&[400190]), (Active, Some(2), None));
    // A grace in Liurnia moves her without the ashes taken.
    assert_eq!(roderika(&[3707]), (Active, Some(3), None));
    assert_eq!(roderika(&[3708, 400190]), (Done, None, Some(1)));
    let gurranq = |on: &[u32]| summary(&f, "gurranq", on);
    assert_eq!(gurranq(&[1051439205]), (Active, Some(1), None));
    assert_eq!(gurranq(&[400238, 3645]), (Active, Some(2), None));
    // The fourth root (3646, then 3647 when he has calmed down).
    assert_eq!(gurranq(&[400238, 3647]), (Active, Some(2), None));
    assert_eq!(gurranq(&[400238, 3648]), (Done, None, Some(1)));
    let brother = |on: &[u32]| summary(&f, "d-brother", on);
    // The brother's own drop is not D's armour.
    assert_eq!(brother(&[400349]), (Active, Some(2), None));
    assert_eq!(brother(&[400349, 12029016, 4077]), (Active, Some(3), None));
    assert_eq!(
        brother(&[4066, 12029016, 12039005, 4067]),
        (Done, None, Some(1))
    );
    let s = at(&f, "d-brother", &[12029016, 12039005, 4067, 400348]);
    assert!(s.done.iter().all(|&d| d));
    // Armour from a D you killed: his brother turns hostile and dies.
    assert_eq!(brother(&[12029016, 4062, 4063]).0, Failed);
}
