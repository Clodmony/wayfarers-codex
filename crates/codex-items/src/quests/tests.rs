//! The script reader with made-up scripts, the build with made-up layouts
//! and scripts that mirror the game's ids, and the steps from flags.

use super::lines::{At, Line, end, nr, opt, s};
use super::*;
use crate::emevd::tests::{I, build as script_bytes, i};
use crate::msb::PART_ENEMY;
use crate::msb::tests::{P, build as layout};
use crate::places::{GraceParam, Shown};

// --- the script reader ----------------------------------------------------------

/// The instructions of one event.
fn event(list: Vec<I>) -> Vec<crate::emevd::Instruction> {
    let bytes = script_bytes(&[(1, list)]);
    let script = crate::emevd::parse(&bytes).unwrap();
    script::with_args(script.get(1).unwrap(), &[])
}

/// `bank:id` with bytes `head` and the number `value` at 4.
fn by_flag(id: i32, head: [u8; 4], value: u32) -> I<'static> {
    I {
        bank: 1003,
        id,
        args: [head.as_slice(), &value.to_le_bytes()].concat(),
        params: &[],
    }
}

fn switch(entity: i32, on: i32) -> I<'static> {
    i(2004, 5, &[entity, on], &[])
}

fn flag(f: u32) -> script::Literal {
    (script::Atom::Flag(f), true)
}

fn not(f: u32) -> script::Literal {
    (script::Atom::Flag(f), false)
}

#[test]
fn a_flag_shows_a_character() {
    // Off; end unless 3746 is on; on.
    let ins = event(vec![
        switch(700, 0),
        by_flag(2, [0, 0, 0, 0], 3746),
        switch(700, 1),
    ]);
    let shown = script::shown(&ins, 700).unwrap();
    assert_eq!(shown.any, vec![vec![flag(3746)]]);
    assert!(!shown.always && !shown.unsure);
    assert_eq!(script::switched(&ins), vec![700]);
}

#[test]
fn two_flags_and_a_flag_that_hides() {
    // Sellen in her cellar: gone once 1044369231 is on, there with 3465.
    let ins = event(vec![
        switch(700, 0),
        by_flag(2, [0, 1, 0, 0], 1044369231),
        by_flag(2, [0, 0, 0, 0], 3465),
        switch(700, 1),
    ]);
    let shown = script::shown(&ins, 700).unwrap();
    assert_eq!(shown.any, vec![vec![flag(3465), not(1044369231)]]);
}

#[test]
fn either_of_two_flags_by_a_label() {
    // Go to label 0 when 3747 or 3748 is on; otherwise off and end.
    let ins = event(vec![
        by_flag(101, [0, 1, 0, 0], 3747),
        by_flag(101, [0, 1, 0, 0], 3748),
        switch(700, 0),
        i(1000, 4, &[0], &[]),
        i(1014, 0, &[], &[]),
        switch(700, 1),
    ]);
    let mut any = script::shown(&ins, 700).unwrap().any;
    any.sort();
    assert_eq!(any, vec![vec![flag(3747)], vec![flag(3748)]]);
}

#[test]
fn a_character_no_flag_switches_is_always_there() {
    let ins = event(vec![switch(700, 1)]);
    let shown = script::shown(&ins, 700).unwrap();
    assert!(shown.always);
}

#[test]
fn a_missing_label_ends_the_path_and_an_unknown_jump_is_not_understood() {
    // The game has a few jumps to labels that are not there.
    let ins = event(vec![
        switch(700, 0),
        by_flag(2, [0, 0, 0, 0], 3760),
        switch(700, 1),
        i(1000, 103, &[20], &[]),
    ]);
    assert_eq!(
        script::shown(&ins, 700).unwrap().any,
        vec![vec![flag(3760)]]
    );
    // Bank 1000 with an id nobody knows.
    let ins = event(vec![switch(700, 0), i(1000, 99, &[0], &[]), switch(700, 1)]);
    assert!(script::shown(&ins, 700).is_none());
}

#[test]
fn damaged_scripts_do_not_panic() {
    let ins = event(vec![
        I {
            bank: 1003,
            id: 2,
            args: vec![0],
            params: &[],
        },
        I {
            bank: 2004,
            id: 5,
            args: vec![1, 2],
            params: &[],
        },
        I {
            bank: 3,
            id: 0,
            args: vec![],
            params: &[],
        },
        i(1000, 3, &[250], &[]),
    ]);
    let _ = script::shown(&ins, 700);
    let _ = script::switched(&ins);
}

// --- the steps from flags ---------------------------------------------------------

const TEST_LINE: Line = Line {
    id: "test",
    name: "Tester",
    npcs: &[900],
    wiki: "Tester",
    dlc: false,
    met: &[&[10]],
    dead: &[13],
    steps: &[
        opt("Say hello.", At::Npc(900), &[&[10]]),
        s("Bring the {g:1|Thing}.", At::Entity(700), &[&[20]]),
        nr("Choose.", At::None, &[&[30], &[31, -32]]),
        s("Collect.", At::Grace(5), &[&[40]]),
    ],
    ends: &[
        end(EndKind::Failed, "Chose badly.", &[&[31, -32]]),
        end(EndKind::Done, "All done.", &[&[40]]),
    ],
    sure: "Made up.",
};

fn line() -> QuestLine {
    let file = built(&[TEST_LINE]);
    file.lines.iter().find(|l| l.id == "test").unwrap().clone()
}

fn state(on: &[u32]) -> LineState {
    line().state(&|f| on.contains(&f))
}

#[test]
fn the_current_step_follows_the_flags() {
    let st = state(&[]);
    assert_eq!((st.progress, st.step), (Progress::NotMet, Some(1)));
    let st = state(&[10]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(1)));
    assert_eq!(st.done, vec![true, false, false, false]);
    let st = state(&[10, 20]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(2)));
    // A later step done ticks the earlier ones, but not an optional one.
    let st = state(&[30]);
    assert_eq!(st.done, vec![false, true, true, false]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(3)));
    let st = state(&[10, 20, 30, 40]);
    assert_eq!(
        (st.progress, st.step, st.end),
        (Progress::Done, None, Some(1))
    );
}

#[test]
fn ends_and_death() {
    // The first end that holds wins; a flag that must be off counts.
    let st = state(&[31]);
    assert_eq!((st.progress, st.end), (Progress::Failed, Some(0)));
    let st = state(&[31, 32, 40]);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(1)));
    // Dead without an end: failed, and no current step.
    let st = state(&[10, 13]);
    assert_eq!(
        (st.progress, st.step, st.dead),
        (Progress::Failed, None, true)
    );
    // Dead after the line's good end: still done.
    assert_eq!(state(&[40, 13]).progress, Progress::Done);
}

#[test]
fn step_kinds_and_texts_reach_the_file() {
    let l = line();
    assert_eq!(l.steps[0].kind, StepKind::Optional);
    assert_eq!(l.steps[2].kind, StepKind::NoReturn);
    // The game's name of goods 1 replaces the English one.
    assert_eq!(l.steps[1].text, "Bring the Ding.");
    assert_eq!(l.steps[0].npc, Some(900));
    // The entity's spot and the grace's.
    assert!(l.steps[1].at.is_some() && l.steps[3].at.is_some());
    assert_eq!(l.steps[3].near.as_deref(), Some("Church of Elleh"));
    assert_eq!(l.wiki, "Tester");
}

#[test]
fn the_flags_to_watch() {
    let file = built(&[TEST_LINE]);
    let flags = file.flags();
    for f in [10, 13, 20, 30, 31, 32, 40, 3746] {
        assert!(flags.contains(&f), "{f}");
    }
    assert!(flags.windows(2).all(|w| w[0] < w[1]));
}

// --- the build --------------------------------------------------------------------

struct Game {
    msbs: Vec<(&'static str, Vec<u8>)>,
    scripts: Vec<(&'static str, Vec<u8>)>,
}

impl Source for Game {
    fn each_msb(&self, each: &mut crate::EachMsb) -> Result<()> {
        for (n, (name, bytes)) in self.msbs.iter().enumerate() {
            each(n + 1, self.msbs.len(), name, Ok(bytes.clone()));
        }
        Ok(())
    }
    fn each_emevd(&self, each: &mut crate::EachScript) -> Result<()> {
        for (name, bytes) in &self.scripts {
            each(name, Ok(bytes.clone()));
        }
        Ok(())
    }
}

fn enemy(name: &'static str, pos: [f32; 3], entity: i32, npc: i32) -> P<'static> {
    P {
        name,
        kind: PART_ENEMY,
        pos,
        entity,
        npc,
        talk: 0,
    }
}

fn names() -> Names {
    let mut n = Names::default();
    for (id, name) in [
        (1, "Church of Elleh"),
        (2, "Ranni's Rise"),
        (3, "Mistwood Ruins"),
        (4, "Waypoint Ruins Cellar"),
        (5, "Church of Elleh"),
    ] {
        n.places.insert(id, name.to_string());
    }
    for (id, name) in [
        (110600, "Ranni the Witch"),
        (110610, "Renna"),
        (121600, "Blaidd"),
        (131600, "Sorceress Sellen"),
        (900, "Prüfer"),
    ] {
        n.npcs.insert(id, name.to_string());
    }
    n.goods.insert(1, "Ding".to_string());
    n
}

fn params() -> GameParams {
    GameParams {
        // NpcParam row -> NpcName id.
        npc_names: [
            (10600, 110600),
            (10610, 110610),
            (21600, 121600),
            (31600, 131600),
            (900, 900),
        ]
        .into_iter()
        .collect(),
        ..GameParams::default()
    }
}

fn grace(id: u32, block: (u8, u8, u8), pos: [f32; 3]) -> GraceParam {
    GraceParam {
        id,
        flag: 70000 + id,
        icon: 1,
        shown: Shown {
            overworld: true,
            underground: false,
            dlc: false,
        },
        block,
        pos,
        text_id: id as i32,
        region: 0,
    }
}

fn rows() -> PlaceParams {
    PlaceParams {
        graces: vec![
            grace(1, (60, 42, 36), [10.0, 90.0, 10.0]),
            grace(2, (60, 34, 50), [20.0, 440.0, 20.0]),
            grace(3, (60, 45, 37), [30.0, 60.0, 30.0]),
            grace(4, (60, 44, 36), [40.0, 80.0, 40.0]),
            grace(5, (60, 42, 36), [200.0, 90.0, 200.0]),
        ],
        ..PlaceParams::default()
    }
}

fn places() -> PlacesFile {
    let items = crate::ItemsFile {
        format: 1,
        fingerprint: "i".to_string(),
        build: "b".to_string(),
        lang: "engus".to_string(),
        texts_from: String::new(),
        build_seconds: 0.0,
        categories: Vec::new(),
        groups: Vec::new(),
        hidden_at_first: Vec::new(),
        category_icons: BTreeMap::new(),
        texts: BTreeMap::new(),
        dungeons: Vec::new(),
        graces_inside: Default::default(),
        entries: Vec::new(),
        areas: Vec::new(),
        gates: Vec::new(),
        merchants: Vec::new(),
        shops: Vec::new(),
        stats: crate::Stats::default(),
    };
    let mut file = crate::places::build(&params(), &rows(), &names(), &items);
    file.fingerprint = "p1".to_string();
    file.lang = "engus".to_string();
    file
}

/// The game in small: Renna at the Church of Elleh and Ranni in her
/// tower, Blaidd in the Mistwood (through a shared event with arguments),
/// Sellen in her cellar, and the tester.
fn game() -> Game {
    let shared: &[(usize, usize, usize)] = &[(0, 0, 4)];
    let shared_flag: &[(usize, usize, usize)] = &[(4, 4, 4)];
    Game {
        msbs: vec![
            (
                "m60_42_36_00",
                layout(
                    &[],
                    &[
                        enemy("c0000_9000", [12.0, 91.0, 12.0], 1042360730, 10610),
                        enemy("c0000_9001", [100.0, 91.0, 100.0], 700, 900),
                        // No name: not an NPC of a line.
                        enemy("c3000_9000", [0.0, 0.0, 0.0], 1042360300, 5),
                    ],
                ),
            ),
            (
                "m60_34_50_00",
                layout(
                    &[],
                    &[enemy("c0000_9000", [22.0, 441.0, 22.0], 1034500710, 10600)],
                ),
            ),
            (
                "m60_45_37_00",
                layout(
                    &[],
                    &[enemy("c0000_9000", [31.0, 61.0, 31.0], 1045370700, 21600)],
                ),
            ),
            (
                "m60_44_36_00",
                layout(
                    &[],
                    &[enemy("c0000_9000", [41.0, 81.0, 41.0], 1044360700, 31600)],
                ),
            ),
        ],
        scripts: vec![
            (
                "common_func",
                script_bytes(&[(
                    90005700,
                    vec![
                        i(2004, 5, &[0, 0], shared),
                        I {
                            bank: 1003,
                            id: 2,
                            args: vec![0; 8],
                            params: shared_flag,
                        },
                        i(2004, 5, &[0, 1], shared),
                    ],
                )]),
            ),
            (
                "m60_42_36_00",
                script_bytes(&[
                    (0, vec![i(2000, 0, &[0, 1042362730, 0], &[])]),
                    (
                        1042362730,
                        vec![
                            switch(1042360730, 0),
                            by_flag(2, [0, 0, 0, 0], 3746),
                            switch(1042360730, 1),
                        ],
                    ),
                ]),
            ),
            (
                "m60_34_50_00",
                script_bytes(&[
                    (0, vec![i(2000, 0, &[0, 1034502710, 0], &[])]),
                    (
                        1034502710,
                        vec![
                            by_flag(101, [0, 1, 0, 0], 3747),
                            by_flag(101, [0, 1, 0, 0], 3748),
                            switch(1034500710, 0),
                            i(1000, 4, &[0], &[]),
                            i(1014, 0, &[], &[]),
                            switch(1034500710, 1),
                        ],
                    ),
                ]),
            ),
            (
                "m60_45_37_00",
                script_bytes(&[(0, vec![i(2000, 6, &[0, 90005700, 1045370700, 3605], &[])])]),
            ),
            (
                "m60_44_36_00",
                script_bytes(&[
                    (0, vec![i(2000, 0, &[0, 1044362700, 0], &[])]),
                    (
                        1044362700,
                        vec![
                            switch(1044360700, 0),
                            by_flag(2, [0, 1, 0, 0], 1044369231),
                            by_flag(2, [0, 0, 0, 0], 3465),
                            switch(1044360700, 1),
                        ],
                    ),
                ]),
            ),
        ],
    }
}

const RANNI: Line = Line {
    id: "ranni",
    name: "Ranni the Witch",
    npcs: &[110600, 110610],
    wiki: "Ranni the Witch",
    dlc: false,
    met: &[&[1034509413]],
    dead: &[3743],
    steps: &[s("Serve her.", At::Entity(1034500710), &[&[1034509413]])],
    ends: &[],
    sure: "",
};

const BLAIDD: Line = Line {
    id: "blaidd",
    name: "Blaidd the Half-Wolf",
    npcs: &[121600],
    wiki: "Blaidd",
    dlc: false,
    met: &[&[1045379208]],
    dead: &[3603],
    steps: &[s("Find the howl.", At::Npc(121600), &[&[1045379208]])],
    ends: &[],
    sure: "",
};

const SELLEN: Line = Line {
    id: "sellen",
    name: "Sorceress Sellen",
    npcs: &[131600],
    wiki: "Sorceress Sellen",
    dlc: false,
    met: &[&[1044369202]],
    dead: &[3463],
    steps: &[s("Learn.", At::Npc(131600), &[&[1044369202]])],
    ends: &[],
    sure: "",
};

fn built(extra: &[Line]) -> QuestsFile {
    let mut lines = vec![RANNI, BLAIDD, SELLEN];
    lines.extend_from_slice(extra);
    build_lines(&lines, &game(), &params(), &rows(), &places(), &names()).unwrap()
}

/// Where the line's NPCs stand with these flags on: the places' names.
fn standing(file: &QuestsFile, id: &str, on: &[u32]) -> Vec<String> {
    let line = file.lines.iter().find(|l| l.id == id).unwrap();
    file.standing(line, &|f| on.contains(&f))
        .iter()
        .map(|&(npc, i)| file.npc(npc).unwrap().places[i].near.clone().unwrap())
        .collect()
}

#[test]
fn ranni_at_the_church_of_elleh_before_and_at_her_tower_after() {
    let file = built(&[]);
    assert_eq!(standing(&file, "ranni", &[3746]), ["Church of Elleh"]);
    assert_eq!(standing(&file, "ranni", &[3747]), ["Ranni's Rise"]);
    assert_eq!(standing(&file, "ranni", &[3748]), ["Ranni's Rise"]);
    assert!(standing(&file, "ranni", &[]).is_empty());
    // The names are the game's, the characters keep their entity.
    let renna = file.npc(110610).unwrap();
    assert_eq!(renna.name, "Renna");
    assert_eq!(renna.places[0].entity, 1042360730);
    assert_eq!(renna.places[0].block, "m60_42_36");
    assert!(renna.places[0].spot.is_some() && !renna.places[0].always);
}

#[test]
fn blaidd_in_the_mistwood_through_a_shared_event() {
    let file = built(&[]);
    assert_eq!(standing(&file, "blaidd", &[3605]), ["Mistwood Ruins"]);
    assert!(standing(&file, "blaidd", &[3606]).is_empty());
    let place = &file.npc(121600).unwrap().places[0];
    assert_eq!(place.when, Cond(vec![vec![Lit::Flag(3605)]]));
    // The height comes along for "Go here".
    assert_eq!(place.spot.as_ref().unwrap().h, 61.0);
}

#[test]
fn sellen_in_the_waypoint_ruins_cellar() {
    let file = built(&[]);
    assert_eq!(
        standing(&file, "sellen", &[3465]),
        ["Waypoint Ruins Cellar"]
    );
    assert!(standing(&file, "sellen", &[3465, 1044369231]).is_empty());
}

#[test]
fn a_block_whose_graces_no_map_shows_is_off_the_map() {
    // The Roundtable Hold: a grace that is on no map, and the tester in it.
    let mut g = game();
    g.msbs.push((
        "m11_10_00_00",
        layout(&[], &[enemy("c0000_9000", [1.0, 2.0, 3.0], 11100700, 901)]),
    ));
    let mut p = params();
    p.npc_names.insert(901, 902);
    p.convs.push(crate::ConvRow {
        src: (11, 10, 0),
        src_pos: [0.0, 0.0, 0.0],
        dst: (60, 40, 40),
        dst_pos: [0.0, 0.0, 0.0],
    });
    let mut r = rows();
    let mut hold = grace(6, (11, 10, 0), [0.0, 0.0, 0.0]);
    hold.shown.overworld = false;
    r.graces.push(hold);
    let mut n = names();
    n.places.insert(6, "Table of Lost Grace".to_string());
    n.npcs.insert(902, "Hold Keeper".to_string());
    const KEEPER: Line = Line {
        id: "keeper",
        npcs: &[902],
        steps: &[s("Talk.", At::Npc(902), &[&[60]])],
        ..TEST_LINE
    };
    let file = build_lines(&[KEEPER], &g, &p, &r, &places(), &n).unwrap();
    let place = &file.npc(902).unwrap().places[0];
    assert!(place.spot.is_none());
    assert_eq!(place.near.as_deref(), Some("Table of Lost Grace"));
    assert_eq!(file.stats.places_off_map, 1);
}

#[test]
fn of_several_places_at_once_the_sure_ones_count() {
    let mut file = built(&[]);
    let ranni = file.npcs.iter_mut().find(|n| n.id == 110600).unwrap();
    let mut second = ranni.places[0].clone();
    second.near = Some("Somewhere".to_string());
    second.unsure = true;
    ranni.places.push(second);
    assert_eq!(standing(&file, "ranni", &[3747]), ["Ranni's Rise"]);
    // Only places not sure: all of them.
    file.npcs
        .iter_mut()
        .find(|n| n.id == 110600)
        .unwrap()
        .places[0]
        .unsure = true;
    assert_eq!(standing(&file, "ranni", &[3747]).len(), 2);
}

#[test]
fn characters_kept_in_the_world_count_only_with_their_flags() {
    // Sellen's real body hangs in the Witchbane Ruins all along.
    let mut g = game();
    g.msbs.push((
        "m60_41_33_00",
        layout(
            &[],
            &[enemy("c0000_9000", [5.0, 0.0, 5.0], 1041330700, 31600)],
        ),
    ));
    g.scripts.push((
        "m60_41_33_00",
        script_bytes(&[
            (0, vec![i(2000, 0, &[0, 1041332700, 0], &[])]),
            (
                1041332700,
                vec![
                    switch(1041330700, 0),
                    by_flag(2, [0, 1, 0, 0], 1041339259),
                    switch(1041330700, 1),
                ],
            ),
        ]),
    ));
    let file = build_lines(&[SELLEN], &g, &params(), &rows(), &places(), &names()).unwrap();
    let on = |flags: &'static [u32]| {
        let line = &file.lines[0];
        file.standing(line, &|f| flags.contains(&f))
            .iter()
            .map(|&(id, i)| file.npc(id).unwrap().places[i].entity)
            .collect::<Vec<_>>()
    };
    assert_eq!(on(&[3465]), [1044360700]);
    assert_eq!(on(&[3466]), [1041330700]);
    assert!(on(&[3466, 1034509256]).is_empty());
}

#[test]
fn a_disguised_npc_counts_where_it_waits() {
    // Boc is a small tree until it is hit: the script shows him only with
    // 1043379357, but he counts as there before.
    let mut g = game();
    g.msbs.push((
        "m60_43_37_00",
        layout(
            &[],
            &[enemy("c0000_9000", [5.0, 0.0, 5.0], 1043370750, 31600)],
        ),
    ));
    g.scripts.push((
        "m60_43_37_00",
        script_bytes(&[
            (0, vec![i(2000, 0, &[0, 1043372700, 0], &[])]),
            (
                1043372700,
                vec![
                    switch(1043370750, 0),
                    by_flag(2, [0, 0, 0, 0], 1043379357),
                    switch(1043370750, 1),
                ],
            ),
        ]),
    ));
    let file = build_lines(&[SELLEN], &g, &params(), &rows(), &places(), &names()).unwrap();
    let on = |flags: &'static [u32]| {
        let line = &file.lines[0];
        file.standing(line, &|f| flags.contains(&f))
            .iter()
            .map(|&(id, i)| file.npc(id).unwrap().places[i].entity)
            .collect::<Vec<_>>()
    };
    assert!(on(&[]).contains(&1043370750));
    assert!(on(&[1043379357]).contains(&1043370750));
}

#[test]
fn the_summary_names_state_step_and_place() {
    let file = built(&[]);
    let s = summary(&file, &|f| [3746, 3605, 1045379208].contains(&f));
    assert_eq!(s["ranni"], "NotMet step 1 at [Church of Elleh]");
    assert_eq!(s["blaidd"], "Done at [Mistwood Ruins]");
    assert_eq!(s["sellen"], "NotMet step 1 at []");
}

#[test]
fn stats_tell_what_was_read() {
    let file = built(&[TEST_LINE]);
    assert_eq!(file.format, FORMAT);
    assert_eq!((file.stats.lines, file.stats.npcs), (4, 5));
    assert_eq!(file.stats.scripts, 5);
    assert_eq!(file.stats.scripts_unreadable, 0);
    // The tester's character is switched by no script.
    assert_eq!(file.stats.places_always, 1);
    assert!(file.stats.names_without_character.is_empty());
    assert!(file.stats.names_not_in_game.is_empty());
    // A name the game does not have falls back to the English one.
    const NAMELESS: Line = Line {
        id: "nameless",
        npcs: &[777],
        steps: &[s("Take the {g:99|Other Thing}.", At::Point(3), &[&[50]])],
        ..TEST_LINE
    };
    let file = built(&[NAMELESS]);
    assert_eq!(file.stats.names_without_character, vec![777]);
    assert_eq!(file.stats.names_not_in_game, vec!["g:99".to_string()]);
    let l = file.lines.iter().find(|l| l.id == "nameless").unwrap();
    assert_eq!(l.steps[0].text, "Take the Other Thing.");
    assert_eq!(l.name, "Tester");
    assert_eq!(file.stats.steps_without_place.len(), 1);
}

#[test]
fn damaged_files_do_not_stop_the_build() {
    let mut g = game();
    g.msbs.push(("m60_40_40_00", vec![1, 2, 3]));
    g.scripts.push(("m60_40_40_00", b"EVD\0garbage".to_vec()));
    g.scripts.push(("m60_41_41_00", Vec::new()));
    let file = build_lines(&[RANNI], &g, &params(), &rows(), &places(), &names()).unwrap();
    assert_eq!(file.stats.scripts_unreadable, 2);
    assert_eq!(file.npcs.len(), 2);
}

#[test]
fn the_file_is_cached_until_places_or_lines_change() {
    let dir = std::env::temp_dir().join(format!("codex-quests-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (gp, pp, pl) = (params(), rows(), places());
    let items = crate::ItemsFile {
        build: "i1".into(),
        ..Default::default()
    };
    let asked = std::cell::Cell::new(0);
    let source = || {
        asked.set(asked.get() + 1);
        Ok(Box::new(game()) as Box<dyn Source>)
    };
    let first = ensure(&dir, &gp, &pp, &pl, &items, &source, &|| Ok(names())).unwrap();
    assert!(first.built && first.file.lang == "engus" && !first.file.build.is_empty());
    assert_eq!(first.file.lines.len(), lines::LINES.len());
    let again = ensure(&dir, &gp, &pp, &pl, &items, &source, &|| Ok(names())).unwrap();
    assert!(!again.built);
    assert_eq!(again.file, first.file);
    assert_eq!(asked.get(), 1);
    // Other places: built again.
    let mut other = pl.clone();
    other.fingerprint = "p2".to_string();
    assert!(
        ensure(&dir, &gp, &pp, &other, &items, &source, &|| Ok(names()))
            .unwrap()
            .built
    );
    // A damaged file: built again.
    std::fs::write(dir.join(FILE), b"{").unwrap();
    assert!(
        ensure(&dir, &gp, &pp, &other, &items, &source, &|| Ok(names()))
            .unwrap()
            .built
    );
    // Another item list (the rewards stand on it): built again.
    let more = crate::ItemsFile {
        build: "i2".into(),
        ..Default::default()
    };
    assert!(
        ensure(&dir, &gp, &pp, &other, &more, &source, &|| Ok(names()))
            .unwrap()
            .built
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// --- the questlines ---------------------------------------------------------------

/// Review group B (stage 29b).
mod group_b;
mod missing;
/// What the lines give (stage 34).
mod rewards;

#[test]
fn the_questlines_are_well_formed() {
    let mut ids = BTreeSet::new();
    for l in lines::LINES {
        assert!(ids.insert(l.id), "{} twice", l.id);
        // The Great-Jar and Aureliette have no name of their own in the
        // game's NPC names: such a line has no NPC and goes by `name`.
        assert!(!l.steps.is_empty() && !l.name.is_empty(), "{}", l.id);
        assert!(!l.wiki.is_empty() && !l.sure.is_empty(), "{}", l.id);
        assert!(!l.met.is_empty(), "{}: nothing says the NPC was met", l.id);
        let lists = l
            .steps
            .iter()
            .map(|s| s.done)
            .chain(l.ends.iter().map(|e| e.when))
            .chain([l.met]);
        for list in lists {
            assert!(!list.is_empty(), "{}: a condition without flags", l.id);
            for all in list {
                assert!(!all.is_empty(), "{}", l.id);
                assert!(
                    all.iter().all(|&f| f != 0 && f.unsigned_abs() < 1 << 32),
                    "{}",
                    l.id
                );
            }
        }
        for text in l
            .steps
            .iter()
            .map(|s| s.text)
            .chain(l.ends.iter().map(|e| e.text))
        {
            assert!(!text.is_empty() && text.len() < 420, "{}: {text}", l.id);
            // Every placeholder closes and has an id and an English name.
            let mut rest = text;
            while let Some(at) = rest.find('{') {
                let end = rest[at..]
                    .find('}')
                    .unwrap_or_else(|| panic!("{}: {text}", l.id))
                    + at;
                let inner = &rest[at + 1..end];
                let (key, english) = inner
                    .split_once('|')
                    .unwrap_or_else(|| panic!("{}: {inner}", l.id));
                let (kind, id) = key
                    .split_once(':')
                    .unwrap_or_else(|| panic!("{}: {key}", l.id));
                assert!(
                    "gwpasnl".contains(kind) && kind.len() == 1,
                    "{}: {key}",
                    l.id
                );
                assert!(
                    id.parse::<i32>().is_ok() && !english.is_empty(),
                    "{}: {inner}",
                    l.id
                );
                rest = &rest[end + 1..];
            }
        }
        // The last step that counts must be reachable as the line's end.
        assert!(
            l.steps.iter().any(|s| s.kind != StepKind::Optional),
            "{}",
            l.id
        );
    }
    // The owner's list: the base game and the DLC.
    for id in [
        "ranni",
        "blaidd",
        "iji",
        "seluvis",
        "millicent",
        "fia",
        "rogier",
        "d",
        "d-brother",
        "sellen",
        "thops",
        "latenna",
        "alexander",
        "boc",
        "patches",
        "hyetta",
        "irina",
        "kenneth",
        "nepheli",
        "gideon",
        "rya",
        "tanith",
        "diallos",
        "yura",
        "bernahl",
        "varre",
        "dung-eater",
        "goldmask",
        "jerren",
        "ansbach",
        "freyja",
        "hornsent",
        "thiollier",
        "moore",
        "igon",
        "leda",
        "dane",
        "ymir",
    ] {
        assert!(ids.contains(id), "{id} is missing");
    }
    assert!(lines::LINES.iter().any(|l| l.dlc) && lines::LINES.iter().any(|l| !l.dlc));
}

#[test]
fn the_stamp_changes_with_the_lines() {
    let a = lines::stamp();
    assert_eq!(a, lines::stamp());
    assert!(!a.is_empty());
    assert!(fingerprint(&places(), &crate::ItemsFile::default()).contains(&a));
}

#[test]
fn every_real_line_starts_unmet_and_ends_when_its_last_end_holds() {
    let file = built(&[]);
    let _ = file;
    // The real lines against no flags at all, through the same types.
    let all = build_lines(
        lines::LINES,
        &game(),
        &params(),
        &rows(),
        &places(),
        &names(),
    )
    .unwrap();
    for (l, st) in all.lines.iter().zip(all.state(&|_| false)) {
        assert_eq!(st.progress, Progress::NotMet, "{}", l.id);
        assert!(st.step.is_some(), "{}", l.id);
        assert!(st.done.iter().all(|d| !d), "{}", l.id);
    }
    // Ranni's line with the game's flags: served, blade brought, ring worn.
    let ranni = all.lines.iter().find(|l| l.id == "ranni").unwrap();
    let st = ranni.state(&|f| f == 1034509413);
    assert_eq!(st.progress, Progress::Active);
    let after_blade = ranni.state(&|f| [1034509413, 1034509421].contains(&f));
    assert!(after_blade.step > st.step);
    assert_eq!(ranni.state(&|f| f == 1034509406).progress, Progress::Done);
    assert_eq!(ranni.state(&|f| f == 3743).progress, Progress::Failed);
}

// --- the Shadow of the Erdtree lines, as the game's scripts order them --------------

/// The real line `id` with the flags `on`.
fn dlc(id: &str, on: &[u32]) -> LineState {
    let all = build_lines(
        lines::LINES,
        &game(),
        &params(),
        &rows(),
        &places(),
        &names(),
    )
    .unwrap();
    let line = all.lines.iter().find(|l| l.id == id).unwrap();
    line.state(&|f| on.contains(&f))
}

#[test]
fn leda_hunts_in_order_and_the_rune_is_for_defending() {
    // Reaching the Land of Shadow ticks the cocoon step, nothing more.
    let st = dlc("leda", &[4446, 12059260]);
    assert_eq!((st.done[0], st.step), (true, Some(1)));
    let st = dlc("leda", &[2048459255]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(2)));
    // Her question, her second talk, then the Hornsent defended: the
    // line goes on to Enir-Ilim and nothing has failed.
    let st = dlc("leda", &[2048459255, 2048459258, 2048459261, 7624, 400594]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(6)));
    assert!(st.done[4] && !st.done[5]);
    // Messmer first: the Hornsent is passed by.
    let st = dlc("leda", &[2048459255, 2048459258, 2048459291]);
    assert_eq!(st.step, Some(6));
    let st = dlc(
        "leda",
        &[2048459255, 2048459258, 2048459261, 7623, 7621, 7625],
    );
    assert_eq!((st.progress, st.end), (Progress::Done, Some(0)));
}

#[test]
fn ansbach_fails_only_when_killed_with_leda() {
    let base = [2045429206, 2045429227, 21019314];
    let st = dlc("ansbach", &base);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(6)));
    // Defended: his longbow and Leda's Rune (400595) are no failure.
    let mut on = base.to_vec();
    on.extend([7622, 400595]);
    let st = dlc("ansbach", &on);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(6)));
    assert!(st.done[5]);
    on.push(4408);
    assert_eq!(dlc("ansbach", &on).progress, Progress::Done);
    // Killed with Leda.
    let mut on = base.to_vec();
    on.push(7621);
    let st = dlc("ansbach", &on);
    assert_eq!((st.progress, st.end), (Progress::Failed, Some(0)));
    // The letter is not needed; the scroll is.
    let st = dlc("ansbach", &[2045429206, 2045429227]);
    assert_eq!(st.step, Some(3));
    assert_eq!(
        dlc("ansbach", &[2045429206, 2045429227, 4928]).progress,
        Progress::Locked
    );
}

#[test]
fn freyja_is_in_enir_ilim_only_with_the_letter() {
    let st = dlc("freyja", &[2046429371, 21019360]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(2)));
    // Leda's Sword alone says nothing about Freyja.
    let st = dlc("freyja", &[2046429371, 21019360, 510420, 7625]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(2)));
    let st = dlc("freyja", &[2046429371, 21019360, 4891, 400600]);
    assert_eq!(st.step, Some(3));
    let st = dlc("freyja", &[2046429371, 21019360, 4891, 400600, 7625, 4427]);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(0)));
    // Without the letter she is dead once the fight begins.
    let st = dlc("freyja", &[2046429371, 21019360, 4897, 4423]);
    assert_eq!((st.progress, st.end), (Progress::Failed, Some(1)));
}

#[test]
fn the_hornsent_has_three_ways_to_end() {
    let base = [2046429210, 2048459219];
    let st = dlc("hornsent", &base);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(3)));
    // Defended on the ramparts: no failure.
    let st = dlc("hornsent", &[2046429210, 2048459219, 7624, 400594]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(3)));
    let st = dlc("hornsent", &[2046429210, 2048459219, 7623, 4363]);
    assert_eq!((st.progress, st.end), (Progress::Failed, Some(0)));
    // Called against Messmer and thanked: the invasion in Rauh.
    let st = dlc("hornsent", &[2046429210, 2048459219, 21019216, 4369]);
    assert_eq!(st.step, Some(4));
    let st = dlc("hornsent", &[2046429210, 2048459219, 21019216, 2044460180]);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(1)));
    // Not called: Enir-Ilim, and only then.
    let st = dlc("hornsent", &[2046429210, 2048459219, 21019225]);
    assert_eq!(st.step, Some(5));
    let st = dlc("hornsent", &[2046429210, 2048459219, 21019216, 7625]);
    assert_eq!(st.progress, Progress::Active);
    let st = dlc(
        "hornsent",
        &[2046429210, 2048459219, 21019225, 7625, 4892, 4370],
    );
    assert_eq!((st.progress, st.end), (Progress::Done, Some(2)));
}

#[test]
fn thiolliers_garden_steps_follow_the_drinks_and_the_invasion() {
    let st = dlc("thiollier", &[2048439206]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(2)));
    assert_eq!(
        dlc("thiollier", &[2048439206, 2048439205, 4466]).step,
        Some(3)
    );
    let mut on = vec![2048439206, 2048439205, 4466, 22009260, 22009261, 22009262];
    assert_eq!(dlc("thiollier", &on).step, Some(3));
    on.push(22009263);
    assert_eq!(dlc("thiollier", &on).step, Some(4));
    on.extend([22000496, 4467]);
    assert_eq!(dlc("thiollier", &on).step, Some(5));
    // Leda's allies fought before his last talk: locked.
    let mut late = on.clone();
    late.push(4928);
    assert_eq!(dlc("thiollier", &late).progress, Progress::Locked);
    on.extend([22009265, 4894]);
    assert_eq!(dlc("thiollier", &on).step, Some(6));
    on.extend([4928, 7625, 4468, 4469]);
    let st = dlc("thiollier", &on);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(0)));
    assert!(!st.done[7]);
}

#[test]
fn moores_two_answers() {
    let st = dlc("moore", &[2045429267]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(3)));
    // 'Put it behind you': gone from the cross (4901), on to Enir-Ilim.
    let st = dlc("moore", &[2045429267, 2045429264, 4895, 4901]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(4)));
    let st = dlc("moore", &[2045429267, 2045429264, 4895, 4901, 7625, 4387]);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(2)));
    // 'Remain sad forever'.
    let st = dlc("moore", &[2045429267, 2045429265, 2045429266, 4386]);
    assert_eq!((st.progress, st.end), (Progress::Failed, Some(0)));
    // Killed as an invader; never answered.
    let st = dlc("moore", &[2045429267, 2045429280, 4383, 4901]);
    assert_eq!((st.progress, st.end), (Progress::Failed, Some(1)));
    let st = dlc("moore", &[2045429267, 4928, 7625]);
    assert_eq!((st.progress, st.end), (Progress::Locked, Some(3)));
    // The cookbooks are a side step.
    let st = dlc(
        "moore",
        &[2045429267, 68510, 68520, 68530, 68540, 68550, 68560, 68830],
    );
    assert!(st.done[2]);
    assert_eq!(st.step, Some(3));
}

#[test]
fn igon_and_dane_end_on_their_rewards() {
    assert_eq!(dlc("igon", &[2048429219]).step, Some(1));
    assert_eq!(dlc("igon", &[2048429219, 400710]).step, Some(2));
    // Bayle without ever moving Igon: the things still wait.
    assert_eq!(dlc("igon", &[2048429219, 2054390800]).step, Some(3));
    assert_eq!(dlc("igon", &[2054390800, 400714]).progress, Progress::Done);
    assert_eq!(dlc("dane", &[400730]).step, Some(2));
    assert_eq!(dlc("dane", &[400730, 7625]).progress, Progress::Done);
    assert_eq!(dlc("dane", &[2049449205, 400732]).progress, Progress::Done);
}

#[test]
fn the_priestess_ends_three_ways() {
    let st = dlc("priestess", &[2049399728]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(2)));
    // The usual way: no concoction, heart and gavel.
    let st = dlc("priestess", &[2049399728, 2054390800, 400704]);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(1)));
    // The concoction: the incantation, then the spirit ash on top.
    let st = dlc("priestess", &[2049399728, 2049399722, 4306, 400702]);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(2)));
    assert!(!st.done[3]);
    let st = dlc("priestess", &[2049399728, 2049399722, 4306, 400702, 400700]);
    assert_eq!((st.progress, st.end), (Progress::Done, Some(0)));
}

#[test]
fn ymirs_side_steps_do_not_hold_the_line() {
    let st = dlc("ymir", &[400660, 400661, 400662]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(5)));
    // Metyr's flag no longer ticks the talk with Jolán.
    let st = dlc(
        "ymir",
        &[400660, 400661, 400662, 25000800, 2051459207, 4326],
    );
    assert_eq!(st.step, Some(6));
    assert!(!st.done[3] && !st.done[4]);
    let st = dlc("ymir", &[400660, 2051459705, 400672]);
    assert!(st.done[3] && st.done[4]);
    let st = dlc("ymir", &[400660, 400661, 400662, 25000800, 400664, 400670]);
    assert_eq!(st.progress, Progress::Done);
    assert!(st.done[7]);
}

#[test]
fn queelign_in_either_order_and_the_key_is_not_the_end() {
    // The church first.
    let st = dlc("queelign", &[2047460180, 400694]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(1)));
    assert!(st.done[0] && !st.done[1]);
    let st = dlc("queelign", &[20000180]);
    assert_eq!(st.step, Some(1));
    // Both beaten: the key, and the Prayer Room is still ahead.
    let st = dlc("queelign", &[2047460180, 20000180, 400694, 400696]);
    assert_eq!((st.progress, st.step), (Progress::Active, Some(2)));
    let st = dlc(
        "queelign",
        &[2047460180, 20000180, 400696, 21009212, 21009206, 400690],
    );
    assert_eq!((st.progress, st.end), (Progress::Done, Some(0)));
    let st = dlc(
        "queelign",
        &[2047460180, 20000180, 400696, 21009212, 21009213],
    );
    assert_eq!((st.progress, st.end), (Progress::Done, Some(1)));
}

/// The real lines of review group A (stage 29a), against flag sets that
/// follow the order the game's scripts give.
#[test]
fn group_a_lines_follow_the_corrected_order() {
    let all = build_lines(
        lines::LINES,
        &game(),
        &params(),
        &rows(),
        &places(),
        &names(),
    )
    .unwrap();
    let state = |id: &str, on: &[u32]| {
        let line = all.lines.iter().find(|l| l.id == id).unwrap();
        line.state(&|f| on.contains(&f))
    };
    let at = |id: &str, on: &[u32]| {
        let st = state(id, on);
        (st.progress, st.step)
    };
    use Progress::{Active, Done, Failed, Locked, NotMet};

    // Ranni: the cursemark is optional; Astel before the ring leaves the
    // ring as the next step; the draught makes her an enemy.
    assert_eq!(at("ranni", &[1034509410]), (Active, Some(2)));
    assert_eq!(at("ranni", &[1034509413, 1034509421]), (Active, Some(6)));
    let astel_first = state("ranni", &[1034509421, 400394, 400159, 510080]);
    assert_eq!(astel_first.step, Some(8));
    assert!(!astel_first.done[9]);
    assert_eq!(
        at("ranni", &[1034509421, 400159, 510080, 114]),
        (Active, Some(10))
    );
    assert_eq!(at("ranni", &[1034509413, 3741]).0, Failed);

    // Blaidd: the first talk in Siofra ticks the meeting, the report is
    // optional; a later stage reached through Iji ticks the festival.
    assert_eq!(at("blaidd", &[3610, 12029155]), (Active, Some(5)));
    assert!(!state("blaidd", &[3610, 12029155]).done[4]);
    assert_eq!(at("blaidd", &[3615]), (Active, Some(8)));
    assert_eq!(at("blaidd", &[3617, 3603]).0, Done);

    // Iji: meeting him is optional; the likeness, Blaidd's death, the anvil.
    assert_eq!(at("iji", &[]), (NotMet, Some(2)));
    assert_eq!(at("iji", &[1034499205, 1034509355]), (Active, Some(5)));
    assert_eq!(
        at("iji", &[1034509355, 1034499238, 1034499242]),
        (Active, Some(6))
    );
    assert_eq!(at("iji", &[1034499242, 400240]).0, Done);

    // Seluvis: the question about Nokron (1034509330) is Blaidd's errand
    // and ticks nothing; cellar, free puppet, bought puppet, scheme,
    // starlight, draught.
    let potion = [400140, 1034509313];
    assert_eq!(
        at("seluvis", &[potion[0], potion[1], 1034509330]),
        (Active, Some(3))
    );
    assert_eq!(
        at("seluvis", &[potion[0], potion[1], 400146]),
        (Active, Some(4))
    );
    assert_eq!(at("seluvis", &[1034509328]), (Active, Some(5)));
    assert_eq!(at("seluvis", &[1034509338]), (Active, Some(6)));
    assert_eq!(at("seluvis", &[1034509333]), (Active, Some(7)));
    assert_eq!(at("seluvis", &[1034509335]), (Active, Some(8)));
    assert_eq!(at("seluvis", &[400145, 3569]).0, Done);
    assert_eq!(at("seluvis", &[1034509305, 3569]).0, Locked);

    // Millicent: the needle's pickup is the last step.
    assert_eq!(at("millicent", &[4191, 7610]), (Active, Some(8)));
    assert_eq!(at("millicent", &[4191, 7610, 400321]).0, Done);
    assert_eq!(at("millicent", &[4194, 7611]).0, Done);

    // Fia: the champions, the cursemark and the dream are steps of their own.
    assert_eq!(at("fia", &[400331]), (Active, Some(1)));
    assert_eq!(at("fia", &[4127]), (Active, Some(3)));
    assert_eq!(at("fia", &[4128, 12030800]), (Active, Some(4)));
    assert_eq!(at("fia", &[4129, 12039161]), (Active, Some(5)));
    assert_eq!(at("fia", &[4131, 12030850]), (Active, Some(6)));
    assert_eq!(at("fia", &[9502]).0, Done);

    // D: both meetings in Limgrave are optional.
    assert_eq!(at("d", &[]), (NotMet, Some(2)));
    assert_eq!(at("d", &[4047]), (Active, Some(3)));
    assert_eq!(at("d", &[4048, 4043]).0, Done);

    // Rogier: the errand step by step; serving Ranni early closes it.
    assert_eq!(at("rogier", &[3907, 11109520]), (Active, Some(2)));
    assert_eq!(at("rogier", &[3907, 11109521]), (Active, Some(3)));
    assert_eq!(at("rogier", &[3907, 11109527]), (Active, Some(4)));
    assert_eq!(at("rogier", &[3907, 11109506]), (Active, Some(5)));
    assert_eq!(at("rogier", &[3907, 11109518]), (Active, Some(6)));
    assert_eq!(
        at("rogier", &[3908, 11109518, 1034509410, 11109532]),
        (Active, Some(7))
    );
    assert_eq!(at("rogier", &[3909, 3903, 11109518]).0, Done);
    assert_eq!(at("rogier", &[3907, 11109521, 1034509410]).0, Locked);
    assert_eq!(at("rogier", &[3907, 1034509431]).0, Locked);
    assert_eq!(at("rogier", &[3908, 1034509421]).0, Locked);

    // Sellen: the masters' sorceries by their own pickup flags (not their
    // attire's); Lusat is optional until her last change.
    assert_eq!(at("sellen", &[1044369202, 60817]), (Active, Some(1)));
    assert_eq!(at("sellen", &[60817, 400441]), (Active, Some(1)));
    assert_eq!(at("sellen", &[60817, 400440]), (Active, Some(2)));
    let asked = [60817, 400440, 1044369227];
    assert_eq!(at("sellen", &asked), (Active, Some(5)));
    let told = state("sellen", &[asked[0], asked[1], asked[2], 1044369222]);
    assert_eq!(told.step, Some(6));
    assert!(!told.done[3] && !told.done[4]);
    assert_eq!(at("sellen", &[1034509256]), (Active, Some(8)));
    assert_eq!(at("sellen", &[1034509256, 7609]), (Active, Some(9)));
    assert_eq!(
        at("sellen", &[1034509256, 7609, 400101]),
        (Active, Some(10))
    );
    let changed = state("sellen", &[7609, 3469, 400430, 14009263]);
    assert_eq!(changed.progress, Done);
    assert!(changed.done[3] && changed.done[4]);
    assert_eq!(at("sellen", &[7608, 3463]).0, Done);

    // Jerren: Radahn, the talk after it, the fight at the library.
    assert_eq!(at("jerren", &[]), (NotMet, Some(1)));
    assert_eq!(at("jerren", &[3367]), (Active, Some(2)));
    assert_eq!(at("jerren", &[3368, 1051369235]), (Active, Some(4)));
    assert_eq!(at("jerren", &[3369]), (Active, Some(4)));
    assert_eq!(at("jerren", &[3371, 7608]).0, Done);
    assert_eq!(at("jerren", &[3363, 7609]).0, Done);
}

mod group_c;
