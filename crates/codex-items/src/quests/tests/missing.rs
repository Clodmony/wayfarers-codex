//! The questlines the review found missing (stage 29e) against flag sets
//! that follow the order the game's scripts give: Melina, Boggart, Gostoc,
//! the Great-Jar, Aureliette, the Hornsent Grandam, Pidia and Gowry.

use super::*;

fn real(id: &str, on: &[u32]) -> (LineState, usize) {
    let all = build_lines(
        lines::LINES,
        &game(),
        &params(),
        &rows(),
        &places(),
        &names(),
    )
    .unwrap();
    let l = all.lines.iter().find(|l| l.id == id).unwrap();
    (l.state(&|f| on.contains(&f)), l.steps.len())
}

#[test]
fn melina_from_the_accord_to_the_forge() {
    // Offered, not yet accepted: met, at the accord.
    let (st, _) = real("melina", &[4681]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(0)));
    // Accord, Roundtable Hold: next is the farewell in Leyndell.
    let (st, _) = real("melina", &[4681, 4680, 10009655]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(5)));
    // The Rold Medallion ticks the farewell too; the forge is next.
    let (st, n) = real("melina", &[4680, 10009655, 400001]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(n - 1)));
    assert!(st.done[5] && !st.done[3]);
    // The Erdtree burns: done.
    let (st, _) = real("melina", &[4680, 10009655, 11009260, 400001, 110]);
    assert_eq!(st.progress, Progress::Done);
    // The Frenzied Flame before the forge locks the line, also once the
    // player has lit the forge alone.
    let (st, _) = real("melina", &[4680, 10009655, 400001, 108, 109]);
    assert_eq!(st.progress, Progress::Locked);
    let (st, _) = real("melina", &[4680, 10009655, 400001, 108, 109, 110]);
    assert_eq!(st.progress, Progress::Locked);
    // The flame after the forge (108 without 109) changes nothing.
    let (st, _) = real("melina", &[4680, 400001, 110, 108]);
    assert_eq!(st.progress, Progress::Done);
}

#[test]
fn boggart_dies_or_lives_by_the_order_of_the_dung_eaters_invasion() {
    let (st, _) = real("boggart", &[1036439206]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(0)));
    // Necklace and prawn bought: he is due in the moat.
    let (st, _) = real("boggart", &[1036439206, 1036439210, 1036439213, 4145]);
    assert_eq!(st.step, Some(3));
    // In the moat: the warning is next.
    let (st, _) = real("boggart", &[1036439210, 1036439213, 4146]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(4)));
    // Warned, dying: the curse is next; taken: done.
    let warned = [1036439210, 1036439213, 4147, 1044529259];
    assert_eq!(real("boggart", &warned).0.step, Some(5));
    let (st, _) = real(
        "boggart",
        &[1036439210, 1036439213, 4147, 1044529259, 400308],
    );
    assert_eq!((st.progress, st.end), (Progress::Done, Some(0)));
    // The invasion beaten before any warning: he lives, the other end.
    let (st, _) = real("boggart", &[1036439210, 1036439213, 4146, 1045520180]);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(1)));
    // Killed at the shack: failed.
    assert_eq!(
        real("boggart", &[1036439206, 4143]).0.progress,
        Progress::Failed
    );
}

#[test]
fn gostoc_from_the_gate_to_the_new_lord() {
    let (st, _) = real("gostoc", &[10009351]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(0)));
    // The choice made; the mimic and the key are optional.
    let (st, _) = real("gostoc", &[10009351, 10009352]);
    assert_eq!(st.step, Some(3));
    let (st, _) = real("gostoc", &[10009351, 10009352, 10009353, 3269]);
    assert_eq!(st.step, Some(4));
    let (st, _) = real("gostoc", &[10009352, 10009353, 10009399, 3270]);
    assert_eq!(st.step, Some(5));
    assert_eq!(
        real("gostoc", &[10009352, 10009353, 10009399, 3270, 10009516])
            .0
            .progress,
        Progress::Done
    );
    assert_eq!(
        real("gostoc", &[10009351, 3263]).0.progress,
        Progress::Failed
    );
}

#[test]
fn the_great_jar_and_aureliette_have_no_npc_and_follow_their_flags() {
    for id in ["great-jar", "aureliette"] {
        let l = lines::LINES.iter().find(|l| l.id == id).unwrap();
        assert!(l.npcs.is_empty());
    }
    assert_eq!(real("great-jar", &[1047419200]).0.step, Some(1));
    assert_eq!(real("great-jar", &[1047419200, 1047419201]).0.step, Some(2));
    assert_eq!(
        real("great-jar", &[1047419200, 1047419201, 400470])
            .0
            .progress,
        Progress::Done
    );
    // The ashes alone start Aureliette's line; the chest ends it.
    let (st, _) = real("aureliette", &[400190]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(1)));
    assert_eq!(real("aureliette", &[400190, 1051569206]).0.step, Some(2));
    assert_eq!(
        real("aureliette", &[400190, 1051569206, 1051567900])
            .0
            .progress,
        Progress::Done
    );
}

#[test]
fn the_grandam_pidia_and_gowry() {
    // The Grandam: key, lion, the head's talk, then Messmer.
    assert_eq!(real("grandam", &[20007480]).0.step, Some(1));
    assert_eq!(real("grandam", &[20007480, 20000800]).0.step, Some(2));
    let (st, _) = real("grandam", &[20007480, 20000800, 20009263]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(4)));
    assert_eq!(
        real("grandam", &[20000800, 20009263, 21010800, 20009272])
            .0
            .progress,
        Progress::Done
    );
    assert_eq!(
        real("grandam", &[20009256, 4483]).0.progress,
        Progress::Failed
    );
    // Pidia: met, then the loot of his body once Seluvis is dead.
    let (st, _) = real("pidia", &[1035509205, 3566]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(1)));
    assert_eq!(
        real("pidia", &[1035509205, 3569, 1035509215]).0.step,
        Some(1)
    );
    assert_eq!(
        real("pidia", &[1035509205, 3569, 400149]).0.progress,
        Progress::Done
    );
    // Gowry: the needle, Millicent's steps, and the two ends.
    assert_eq!(real("gowry", &[1050389205]).0.step, Some(0));
    assert_eq!(
        real("gowry", &[1050389205, 1050389207, 4166]).0.step,
        Some(1)
    );
    assert_eq!(
        real("gowry", &[1050389207, 400310, 1050389255, 4167])
            .0
            .step,
        Some(5)
    );
    let helped = [1050389207, 400310, 1050389255, 1050389227, 4169, 1050389230];
    let (st, _) = real("gowry", &helped);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(1)));
    let killed = [
        1050389207, 400310, 1050389255, 1050389227, 4171, 4163, 400312,
    ];
    let (st, _) = real("gowry", &killed);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(0)));
    // Dead by the challenger's deed, loot not yet taken: failed until taken.
    assert_eq!(
        real("gowry", &[1050389207, 4171]).0.progress,
        Progress::Failed
    );
}
