use super::*;

const LIST: &str = r#"{"gates":[
 {"id":"far","kind":"lock","says":"Far away","how":"Far away.","flags":[[1,2]],"far":true},
 {"id":"key","kind":"lock","says":"Sealed: needs a key","how":"x","flags":[[10],[11]],"items":[[8109,1]]},
 {"id":"seal","kind":"lock","says":"Sealed: a quest opens it","says_named":"Sealed: serve Ranni","how":"x","met":[20],"flags":[[21]]},
 {"id":"two","kind":"lock","says":"Sealed: two keys","how":"x","items":[[8000,2]]},
 {"id":"drop","kind":"drop","says":"Dropped by an enemy here","how":"x"},
 {"id":"odd","kind":"something new","says":"?","how":"?"}],
 "entries":[
 {"flag":100},
 {"flag":101,"gates":["far","key","seal"]},
 {"flag":102,"gates":["drop"]},
 {"flag":103,"gates":["key","drop"]},
 {"flag":104,"gates":["far"]},
 {"flag":105,"gates":["two"]},
 {"flag":106,"gates":["odd"]},
 {"flag":107,"gates":["no such gate"]}]}"#;

fn now(flags: &[u32], items: &[(u32, u32)]) -> Observed {
    Observed {
        flags: flags.iter().copied().collect(),
        items: items.iter().copied().collect(),
    }
}

fn gate(g: &ItemGates, stop: &[u32], picked: &[u32], o: &Observed) -> Option<String> {
    g.mark(stop, &|f| picked.contains(&f), Some(o))
        .map(|m| m.gate)
}

#[test]
fn a_closed_gate_marks_the_stop_and_an_open_one_does_not() {
    let g = ItemGates::read(LIST.as_bytes());
    assert_eq!(
        *g.watch(),
        Watch {
            flags: vec![1, 2, 10, 11, 20, 21],
            items: vec![8000, 8109],
        }
    );
    let shut = now(&[], &[]);
    let m = g.mark(&[103], &|_| false, Some(&shut)).unwrap();
    assert_eq!((m.gate.as_str(), m.kind), ("key", Kind::Lock));
    // Any of its flags, or the key held, opens it; what is behind shows.
    for open in [now(&[10], &[]), now(&[11], &[]), now(&[], &[(8109, 1)])] {
        assert_eq!(gate(&g, &[103], &[], &open).as_deref(), Some("drop"));
    }
    // Two keys: one is not enough.
    assert_eq!(
        gate(&g, &[105], &[], &now(&[], &[(8000, 1)])).as_deref(),
        Some("two")
    );
    assert_eq!(gate(&g, &[105], &[], &now(&[], &[(8000, 2)])), None);
}

#[test]
fn the_first_gate_still_closed_is_shown_and_a_far_area_never() {
    let g = ItemGates::read(LIST.as_bytes());
    assert_eq!(
        gate(&g, &[101], &[], &now(&[], &[])).as_deref(),
        Some("key")
    );
    assert_eq!(
        gate(&g, &[101], &[], &now(&[10], &[])).as_deref(),
        Some("seal")
    );
    assert_eq!(gate(&g, &[101], &[], &now(&[10, 21], &[])), None);
    assert_eq!(gate(&g, &[104], &[], &now(&[], &[])), None);
    // The details still name the far area, until all its flags are on.
    assert!(
        g.state(Some(&now(&[1], &[])))
            .closed
            .contains(&"far".into())
    );
    assert!(
        !g.state(Some(&now(&[1, 2], &[])))
            .closed
            .contains(&"far".into())
    );
}

#[test]
fn an_unread_state_claims_nothing() {
    let g = ItemGates::read(LIST.as_bytes());
    assert_eq!(g.mark(&[101], &|_| false, None), None);
    assert_eq!(g.state(None), State::default());
    assert!(!g.state(None).known);
    assert!(g.state(Some(&now(&[], &[]))).known);
}

#[test]
fn one_item_worth_the_walk_frees_the_stop() {
    let g = ItemGates::read(LIST.as_bytes());
    let o = now(&[], &[]);
    // With an item no gate is known for; until that one is picked up.
    assert_eq!(gate(&g, &[101, 100], &[], &o), None);
    assert_eq!(gate(&g, &[101, 100], &[100], &o).as_deref(), Some("key"));
    // A drop beside a locked one: the walk is worth it, and says drop.
    assert_eq!(gate(&g, &[101, 102], &[], &o).as_deref(), Some("drop"));
    // Picked up: nothing to say.
    assert_eq!(gate(&g, &[102], &[102], &o), None);
    assert_eq!(gate(&g, &[], &[], &o), None);
}

#[test]
fn names_only_once_met() {
    let g = ItemGates::read(LIST.as_bytes());
    let says = |o: &Observed| g.mark(&[101], &|_| false, Some(o)).unwrap().says;
    assert_eq!(says(&now(&[10], &[])), "Sealed: a quest opens it");
    assert_eq!(says(&now(&[10, 20], &[])), "Sealed: serve Ranni");
}

#[test]
fn an_older_list_and_newer_kinds_say_nothing() {
    let o = now(&[], &[]);
    // items.json before the gates (format 18).
    let old = ItemGates::read(br#"{"format":18,"entries":[{"flag":101,"kind":"chest"}]}"#);
    assert_eq!(gate(&old, &[101], &[], &o), None);
    assert!(old.watch().flags.is_empty() && old.watch().items.is_empty());
    assert_eq!(gate(&ItemGates::read(b"no list"), &[101], &[], &o), None);
    let g = ItemGates::read(LIST.as_bytes());
    assert_eq!(gate(&g, &[106], &[], &o), None);
    assert_eq!(gate(&g, &[107], &[], &o), None);
}

/// The page's rule (web/quests.js `rewardReady`), so that a mark goes
/// without a page exactly when the page would take it away.
#[test]
fn a_quest_s_stop_waits_until_its_tie_is_reached() {
    let q = QuestTies::read(
        br#"{"lines":[{"id":"w","met":[[1]],"dead":[9],
        "steps":[{"kind":"step","done":[[2]]},{"kind":"optional","done":[[3]]},
                 {"kind":"step","done":[[4]]},{"kind":"step","done":[[5]]}],
        "ends":[{"kind":"done","when":[[6]]},{"kind":"failed","when":[[7]]}],
        "rewards":[{"how":"gift","flag":50,"step":2},{"how":"body","flag":51,"step":2},
          {"how":"gift","flag":52,"end":0,"locked_by":[1]},{"how":"body","flag":53,"dead":true},
          {"how":"gift","flag":54},{"how":"shop","flag":55,"step":0}]}]}"#,
    );
    let waits = |stop: &[u32], on: &[u32]| q.waits(stop, &|f| on.contains(&f));
    // A gift is ready once the steps before are done (optional ones aside).
    assert!(waits(&[50], &[1]) && !waits(&[50], &[2]) && !waits(&[50], &[5]));
    // What lies on a body: once the step itself is done.
    assert!(waits(&[51], &[2]) && !waits(&[51], &[4]));
    // The line failed: out of reach, unless that step was done.
    assert!(waits(&[50], &[2, 7]) && !waits(&[50], &[4, 7]) && waits(&[50], &[2, 9]));
    assert!(waits(&[52], &[5]) && !waits(&[52], &[6]) && waits(&[52], &[7]));
    assert!(waits(&[53], &[]) && !waits(&[53], &[9]));
    assert!(waits(&[54], &[]) && !waits(&[54], &[1]));
    // Shop stock, other items, all picked up: no wait.
    assert!(!waits(&[55], &[]) && !waits(&[60], &[]) && !waits(&[50, 60], &[]));
    assert!(!waits(&[50], &[50]) && !waits(&[], &[]));
}

/// A step done by nothing but the pickup itself never says when the thing
/// is there: such a reward has a condition of its own (Thops's Barrier,
/// once he has left the church, whatever became of his line).
#[test]
fn a_reward_with_its_own_condition_waits_for_that_only() {
    let q = QuestTies::read(
        br#"{"lines":[{"id":"t","met":[[1]],"dead":[],
        "steps":[{"kind":"step","done":[[2]]},{"kind":"optional","done":[[50]]}],
        "ends":[{"kind":"done","when":[[6]]},{"kind":"failed","when":[[3,5]]}],
        "rewards":[{"how":"body","flag":50,"step":1,"from":[[3]]},
          {"how":"body","flag":51,"step":1,"from":[[]]},
          {"how":"body","flag":52,"step":1}]}]}"#,
    );
    let waits = |stop: u32, on: &[u32]| q.waits(&[stop], &|f| on.contains(&f));
    assert!(waits(50, &[]) && waits(50, &[1, 2, 6]), "still there");
    assert!(!waits(50, &[3]) && !waits(50, &[1, 2, 3, 6]));
    assert!(!waits(50, &[3, 5]), "also when the line failed");
    assert!(!waits(51, &[]), "there from the start");
    assert!(waits(52, &[1, 2, 3, 6]), "without one: never");
}
