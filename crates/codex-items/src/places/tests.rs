//! The places build with made-up rows, names and an item list.

use super::*;
use crate::{ConvRow, Dungeon, Item, ItemEntry, Kind as ItemKind, Place};

fn names() -> Names {
    let mut n = Names::default();
    for (id, name) in [
        (104236, "Church of Elleh"),
        (120200, "Siofra River Bank"),
        (30020, "Stormfoot Catacombs"),
        (6100300, "Church of Elleh"),
        (6800800, "Miquella's Cross"),
        (10000, "Stormveil Castle"),
        (66120700, "Nokron, Eternal City"),
    ] {
        n.places.insert(id, name.to_string());
    }
    n
}

const OVER: Shown = Shown {
    overworld: true,
    underground: false,
    dlc: false,
};
const UNDER: Shown = Shown {
    overworld: false,
    underground: true,
    dlc: false,
};
const DLC: Shown = Shown {
    overworld: false,
    underground: false,
    dlc: true,
};

fn game_params() -> GameParams {
    GameParams {
        convs: vec![
            // Stormveil, the Siofra River and a catacomb onto the grid.
            ConvRow {
                src: (10, 0, 0),
                src_pos: [0.0, 0.0, 0.0],
                dst: (60, 40, 38),
                dst_pos: [10.0, 0.0, 20.0],
            },
            ConvRow {
                src: (12, 2, 0),
                src_pos: [100.0, 0.0, 100.0],
                dst: (60, 45, 37),
                dst_pos: [0.0, 0.0, 0.0],
            },
            ConvRow {
                src: (30, 2, 0),
                src_pos: [0.0, 0.0, 0.0],
                dst: (60, 41, 37),
                dst_pos: [0.0, 0.0, 0.0],
            },
        ],
        ..GameParams::default()
    }
}

fn grace(id: u32, flag: u32, shown: Shown, block: (u8, u8, u8), pos: [f32; 3]) -> GraceParam {
    GraceParam {
        id,
        flag,
        icon: 1,
        shown,
        block,
        pos,
        text_id: id as i32,
        region: 0,
    }
}

fn point(
    id: u32,
    flag: u32,
    icon: u16,
    shown: Shown,
    block: (u8, u8, u8),
    text: i32,
) -> PointParam {
    PointParam {
        id,
        flag,
        icon,
        shown,
        block,
        pos: [16.0, 5.0, -32.0],
        text_ids: if text < 0 { vec![] } else { vec![-5, text] },
    }
}

fn place_params() -> PlaceParams {
    PlaceParams {
        graces: vec![
            grace(0, 200, OVER, (10, 0, 0), [0.0; 3]),
            grace(104236, 76101, OVER, (60, 42, 36), [-30.0, 90.0, 40.0]),
            grace(120200, 71220, UNDER, (12, 2, 0), [150.0, -600.0, 60.0]),
            grace(61454100, 76800, DLC, (61, 45, 41), [0.0, 0.0, 0.0]),
            // No flag; shown on no map; in a block with no conversion.
            grace(7, 0, OVER, (60, 42, 36), [0.0; 3]),
            grace(8, 71001, Shown::default(), (60, 42, 36), [0.0; 3]),
            grace(9, 71002, OVER, (19, 0, 0), [0.0; 3]),
        ],
        points: vec![
            point(61423600, 62010, 3, OVER, (60, 42, 36), 6100300),
            point(300200, 62020, 4, OVER, (30, 2, 0), 30020),
            point(100000, 62030, 50, OVER, (10, 0, 0), 10000),
            point(66120700, 62040, 46, UNDER, (12, 2, 0), 66120700),
            point(68464200, 62805, 208, DLC, (61, 46, 42), 6800800),
            point(96101, 78190, 85, OVER, (60, 42, 36), -1),
            // No places: a region's name, a character, the rays.
            point(62345002, 62254, 0, Shown::default(), (60, 35, 51), 1),
            point(80100000, 6001, 80, OVER, (10, 0, 0), 1),
            point(78500, 78500, 83, OVER, (60, 47, 51), -1),
            point(96100, 78190, 84, OVER, (60, 42, 36), -1),
            // A place in a block no conversion knows.
            point(190000, 62050, 5, OVER, (19, 0, 0), 1),
        ],
        regions: Default::default(),
    }
}

fn reward(flag: u32, source: EntrySource, who: Option<&str>, place: Place) -> ItemEntry {
    ItemEntry {
        flag,
        kind: ItemKind::Reward,
        source,
        who: who.map(str::to_string),
        npc: None,
        respawns: false,
        asset: None,
        instance: None,
        gates: Vec::new(),
        fight: Vec::new(),
        lot: 1,
        items: vec![Item {
            name: "Rune".into(),
            count: 1,
            id: 1,
            lot_category: 1,
            cat: crate::Category::KeyItems,
            icon: 0,
            p: None,
        }],
        places: vec![place],
    }
}

fn on_map(x: f32, y: f32) -> Place {
    Place {
        block: "m10_00".into(),
        map: Some(MapName::Overworld),
        x: Some(x),
        y: Some(y),
        h: Some(120.5),
        dungeon: None,
        inner: None,
        was: None,
    }
}

fn in_dungeon(id: &str) -> Place {
    Place {
        block: id.into(),
        map: None,
        x: None,
        y: None,
        h: None,
        dungeon: Some(id.into()),
        // Where it lies in there (a pixel of the dungeon's map, height).
        inner: Some([3470.5, 7011.0, 110.2]),
        was: None,
    }
}

fn items() -> ItemsFile {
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
        dungeons: vec![
            Dungeon {
                id: "m30_02".into(),
                name: "Stormfoot Catacombs".into(),
                map: Some(MapName::Overworld),
                x: Some(3456.0),
                y: Some(7040.0),
                h: Some(144.9),
            },
            Dungeon {
                id: "m31_99".into(),
                name: "m31_99".into(),
                map: None,
                x: None,
                y: None,
                h: None,
            },
        ],
        // The catacombs' grace stands down its stairs.
        graces_inside: [(300200, [3460.0, 7030.5, 139.8])].into(),
        areas: vec![],
        gates: Vec::new(),
        merchants: vec![],
        shops: vec![],
        entries: vec![
            // One boss with two rewards, one in a dungeon, one in a dungeon
            // without an entrance, one without a name, and an NPC's reward.
            reward(
                171,
                EntrySource::Boss,
                Some("Godrick the Grafted"),
                on_map(3095.7, 6462.0),
            ),
            reward(
                510010,
                EntrySource::Boss,
                Some("Godrick the Grafted"),
                on_map(3095.7, 6462.0),
            ),
            reward(
                520100,
                EntrySource::Boss,
                Some("Erdtree Burial Watchdog"),
                in_dungeon("m30_02"),
            ),
            reward(
                520200,
                EntrySource::Boss,
                Some("Cave Boss"),
                in_dungeon("m31_99"),
            ),
            reward(520300, EntrySource::Boss, None, on_map(1.0, 2.0)),
            reward(400049, EntrySource::Npc, Some("Kalé"), on_map(5.0, 6.0)),
        ],
        stats: crate::Stats::default(),
    }
}

fn built() -> PlacesFile {
    build(&game_params(), &place_params(), &names(), &items())
}

fn get<'a>(f: &'a PlacesFile, id: &str) -> &'a PlaceEntry {
    f.places
        .iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("no place {id}"))
}

#[test]
fn graces_on_each_map_with_name_flag_and_position() {
    let f = built();
    // Overworld: pixel x = 42·256 − 30 − (28·256 − 128), y = 64·256 + 128 − (36·256 + 40).
    let g = get(&f, "g104236");
    assert_eq!(
        (g.kind, g.map, g.x, g.y),
        (Kind::Grace, MapName::Overworld, 3682.0, 7256.0)
    );
    assert_eq!(g.name.as_deref(), Some("Church of Elleh"));
    assert_eq!((g.icon, &g.flags[..]), (1, &[76101][..]));
    // Underground: through the conversion (m12_02 + (50, −40) → m60_45_37).
    let g = get(&f, "g120200");
    assert_eq!((g.map, g.x, g.y), (MapName::Underground, 4530.0, 7080.0));
    // Realm of Shadow: its own grid with the same origin numbers.
    let g = get(&f, "g61454100");
    assert_eq!((g.map, g.x, g.y), (MapName::Dlc, 4480.0, 6016.0));
    assert_eq!(g.name, None);
    assert_eq!(f.places.iter().filter(|p| p.kind == Kind::Grace).count(), 3);
    // Two rows no map shows; they have no name either: rows the game
    // does not use (stage 24b).
    assert_eq!(
        (f.stats.graces_without_flag, f.stats.graces_unmapped),
        (1, 0)
    );
    assert_eq!(
        f.stats
            .unused_rows
            .iter()
            .filter(|r| r.starts_with('g'))
            .count(),
        2
    );
}

#[test]
fn map_points_get_kinds_from_their_symbol() {
    let f = built();
    let kinds: Vec<(&str, Kind)> = f
        .places
        .iter()
        .filter(|p| p.id.starts_with('p'))
        .map(|p| (p.id.as_str(), p.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("p61423600", Kind::Church),
            ("p300200", Kind::Catacombs),
            ("p100000", Kind::Legacy),
            ("p66120700", Kind::Landmark),
            ("p68464200", Kind::Cross),
            ("p96101", Kind::Statue),
        ]
    );
    let c = get(&f, "p61423600");
    assert_eq!(
        (c.map, c.x, c.y, c.icon),
        (MapName::Overworld, 3728.0, 7328.0, 3)
    );
    assert_eq!(c.name.as_deref(), Some("Church of Elleh"));
    // A dungeon's entrance and a legacy dungeon go through their conversions.
    let d = get(&f, "p300200");
    assert_eq!(
        (d.x, d.y, d.name.as_deref()),
        (3472.0, 7072.0, Some("Stormfoot Catacombs"))
    );
    assert_eq!(get(&f, "p100000").x, 3226.0);
    assert_eq!(get(&f, "p66120700").map, MapName::Underground);
    assert_eq!(get(&f, "p68464200").map, MapName::Dlc);
    // The statue has no name in the game.
    assert_eq!(get(&f, "p96101").name, None);
    assert_eq!(f.stats.no_place.values().sum::<usize>(), 4);
    assert_eq!(f.stats.no_place["83"], 1);
    assert_eq!(f.stats.points_unmapped, 0);
    assert_eq!(
        f.stats
            .unused_rows
            .iter()
            .filter(|r| r.starts_with('p'))
            .count(),
        1
    );
    assert_eq!(f.stats.unnamed, 2);
}

#[test]
fn kinds_of_the_games_symbols() {
    for (icon, kind) in [
        (4, Kind::Catacombs),
        (230, Kind::Catacombs),
        (13, Kind::Cave),
        (14, Kind::Tunnel),
        (16, Kind::Grave),
        (231, Kind::Gaol),
        (232, Kind::Forge),
        (9, Kind::Evergaol),
        (23, Kind::DivineTower),
        (60, Kind::Legacy),
        (213, Kind::Legacy),
        (28, Kind::Castle),
        (30, Kind::Erdtree),
        (21, Kind::Passage),
        (6, Kind::Shack),
        (17, Kind::Tower),
        (36, Kind::Village),
        (57, Kind::Landmark),
        (999, Kind::Landmark),
    ] {
        assert_eq!(kind_of_icon(icon), Some(kind), "symbol {icon}");
    }
    for icon in [0, 80, 83, 84, 87, 88] {
        assert_eq!(kind_of_icon(icon), None);
    }
}

#[test]
fn places_keep_their_height() {
    let f = built();
    // A grace: its own height in its block (the overworld's is global).
    assert_eq!(get(&f, "g104236").h, Some(90.0));
    // Underground: through the conversion row (no height offset here).
    assert_eq!(get(&f, "g120200").h, Some(-600.0));
    // Every grace and map point has one.
    assert!(
        f.places
            .iter()
            .filter(|p| p.kind != Kind::Boss)
            .all(|p| p.h.is_some())
    );
    // A boss: its reward's height, or its dungeon's entrance.
    assert_eq!(get(&f, "b171").h, Some(120.5));
    assert_eq!(get(&f, "b520100").h, Some(144.9));
    // An older file without heights still reads.
    let mut v = serde_json::to_value(&f).unwrap();
    for p in v["places"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("h");
    }
    let old: PlacesFile = serde_json::from_value(v).unwrap();
    assert!(old.places.iter().all(|p| p.h.is_none()));
}

#[test]
fn bosses_stand_where_their_rewards_are() {
    let f = built();
    let bosses: Vec<&PlaceEntry> = f.places.iter().filter(|p| p.kind == Kind::Boss).collect();
    assert_eq!(bosses.len(), 2);
    let godrick = get(&f, "b171");
    assert_eq!(godrick.name.as_deref(), Some("Godrick the Grafted"));
    assert_eq!((godrick.x, godrick.y, godrick.icon), (3095.7, 6462.0, 0));
    assert_eq!(godrick.flags, [171, 510010]);
    assert_eq!(godrick.inside, None);
    // A dungeon's boss stands at its entrance.
    let dog = get(&f, "b520100");
    assert_eq!(
        (dog.map, dog.x, dog.y),
        (MapName::Overworld, 3456.0, 7040.0)
    );
    assert_eq!(dog.inside.as_deref(), Some("Stormfoot Catacombs"));
    // Where it really is, for a walking path into the dungeon.
    assert_eq!(dog.inner, Some([3470.5, 7011.0, 110.2]));
    assert_eq!(godrick.inner, None);
    assert_eq!(f.stats.bosses_unplaced, 2);
    assert_eq!(f.stats.by_kind["boss"], 2);
    assert_eq!(f.stats.by_map["overworld"], 7);
}

#[test]
fn flags_and_symbols_to_watch_and_cut() {
    let f = built();
    let flags = f.flags();
    assert!(flags.is_sorted());
    for flag in [76101, 71220, 62010, 78190, 171, 510010, 520100] {
        assert!(flags.contains(&flag), "{flag}");
    }
    assert_eq!(f.icons(), [1, 3, 4, 46, 50, 85, 208]);
}

#[test]
fn the_file_is_cached_and_rebuilt_on_change() {
    let dir = std::env::temp_dir().join(format!("codex-places-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (gp, pp, it) = (game_params(), place_params(), items());
    let asked = std::cell::Cell::new(0);
    let names_fn = || {
        asked.set(asked.get() + 1);
        Ok(names())
    };
    assert!(ensure(&dir, &gp, &PlaceParams::default(), &it, &names_fn).is_err());
    let first = ensure(&dir, &gp, &pp, &it, &names_fn).unwrap();
    assert!(first.built && first.file.lang == "engus" && !first.file.build.is_empty());
    let again = ensure(&dir, &gp, &pp, &it, &names_fn).unwrap();
    assert!(!again.built);
    assert_eq!(again.file, first.file);
    assert_eq!(asked.get(), 1);
    // Other rows, or another item list (a game update): rebuilt.
    let mut other = pp.clone();
    other.graces[1].flag = 76999;
    assert!(ensure(&dir, &gp, &other, &it, &names_fn).unwrap().built);
    let mut it2 = it.clone();
    it2.fingerprint = "fp2".into();
    let r = ensure(&dir, &gp, &other, &it2, &names_fn).unwrap();
    assert!(r.built && r.file.build != first.file.build);
    // A names failure is an error, and leaves the file as it was.
    it2.fingerprint = "fp3".into();
    assert!(ensure(&dir, &gp, &other, &it2, &|| Err("no names".into())).is_err());
    assert!(
        !ensure(
            &dir,
            &gp,
            &other,
            &{
                let mut i = it.clone();
                i.fingerprint = "fp2".into();
                i
            },
            &names_fn
        )
        .unwrap()
        .built
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn regions_and_dungeons() {
    let mut rows = place_params();
    // The church's grace is listed under Limgrave, a grace inside the
    // catacombs under Stormhill; the Realm of Shadow's has no region.
    rows.regions.insert(61000, 241321);
    rows.regions.insert(61001, 241322);
    rows.graces
        .iter_mut()
        .find(|g| g.id == 104236)
        .unwrap()
        .region = 61000;
    let mut inside = grace(300200, 73002, OVER, (30, 2, 0), [5.0, 0.0, 5.0]);
    inside.region = 61001;
    rows.graces.push(inside);
    let mut n = names();
    n.menu.insert(241321, "Limgrave".into());
    n.menu.insert(241322, "Stormhill".into());
    let f = build(&game_params(), &rows, &n, &items());
    assert_eq!(get(&f, "g104236").region.as_deref(), Some("Limgrave"));
    assert_eq!(get(&f, "g104236").dungeon, None);
    assert_eq!(get(&f, "g61454100").region, None);
    // The dungeon's mark, its grace and its boss share the dungeon; the
    // mark and the boss take the region of the dungeon's own grace.
    for id in ["p300200", "g300200", "b520100"] {
        let p = get(&f, id);
        assert_eq!(p.dungeon.as_deref(), Some("m30_02"), "{id}");
        assert_eq!(p.region.as_deref(), Some("Stormhill"), "{id}");
    }
    // The grace inside: drawn where the game's row says, and with the
    // place it stands at (its asset in the dungeon's layout); the mark
    // of the dungeon and a grace on the land have none.
    assert_eq!(get(&f, "g300200").inner, Some([3460.0, 7030.5, 139.8]));
    assert_eq!(get(&f, "p300200").inner, None);
    assert_eq!(get(&f, "g104236").inner, None);
    // A dungeon known on another map than the grace's mark: none.
    let mut other = items();
    other.dungeons[0].map = Some(MapName::Dlc);
    let g = build(&game_params(), &rows, &n, &other);
    assert_eq!(get(&g, "g300200").inner, None);
    // Everything else: the nearest grace with a region on its map.
    assert_eq!(get(&f, "p61423600").region.as_deref(), Some("Limgrave"));
    assert_eq!(get(&f, "p61423600").dungeon, None);
    // No grace with a region on that map: none.
    assert_eq!(get(&f, "p68464200").region, None);
    assert_eq!(dungeon_of_row(310000).as_deref(), Some("m31_00"));
    assert_eq!(dungeon_of_row(61423600), None);
}

#[test]
fn a_named_row_no_map_shows_is_counted_as_unmapped() {
    // With a name it is a place of the game that could not be placed.
    let mut rows = place_params();
    let unmapped: Vec<i32> = {
        let f = built();
        f.stats
            .unused_rows
            .iter()
            .filter_map(|r| r.strip_prefix('g')?.parse().ok())
            .collect()
    };
    let mut n = names();
    let g = rows
        .graces
        .iter_mut()
        .find(|g| unmapped.contains(&(g.id as i32)))
        .unwrap();
    g.text_id = 777;
    n.places.insert(777, "Somewhere".into());
    let f = build(&game_params(), &rows, &n, &items());
    assert_eq!(f.stats.graces_unmapped, 1);
    assert_eq!(f.stats.unused_rows.len(), unmapped.len());
}

#[test]
fn a_boss_reached_from_another_block_has_that_block_s_region() {
    // The Ancestor Spirit's ground (m12_08) hangs on Siofra River (m12_02)
    // by a row of Siofra's; a palace's grace lies nearer on the map.
    let mut params = game_params();
    params.convs.push(ConvRow {
        src: (12, 2, 0),
        src_pos: [0.0; 3],
        dst: (12, 8, 0),
        dst_pos: [0.0; 3],
    });
    let mut rows = place_params();
    rows.regions.insert(61100, 241400);
    rows.regions.insert(61101, 241401);
    rows.graces
        .iter_mut()
        .find(|g| g.id == 120200)
        .unwrap()
        .region = 61100;
    let mut palace = grace(120500, 71250, UNDER, (12, 5, 0), [0.0; 3]);
    palace.region = 61101;
    rows.graces.push(palace);
    params.convs.push(ConvRow {
        src: (12, 5, 0),
        src_pos: [0.0; 3],
        dst: (60, 46, 37),
        dst_pos: [0.0; 3],
    });
    let mut n = names();
    n.menu.insert(241400, "Siofra River".into());
    n.menu.insert(241401, "Mohgwyn Palace".into());
    let mut list = items();
    let palace_at = {
        let f = build(&params, &rows, &n, &list);
        let g = get(&f, "g120500");
        (g.x, g.y)
    };
    let at = |block: &str| Place {
        block: block.into(),
        map: Some(MapName::Underground),
        x: Some(palace_at.0 + 3.0),
        y: Some(palace_at.1),
        h: Some(-1300.0),
        dungeon: None,
        inner: None,
        was: None,
    };
    list.entries = vec![
        reward(
            510320,
            EntrySource::Boss,
            Some("Ancestor Spirit"),
            at("m12_08"),
        ),
        // A boss of a block with a row of its own: the nearest grace.
        reward(510310, EntrySource::Boss, Some("Mohg"), at("m12_05")),
    ];
    let f = build(&params, &rows, &n, &list);
    assert_eq!(get(&f, "b510320").region.as_deref(), Some("Siofra River"));
    assert_eq!(get(&f, "b510310").region.as_deref(), Some("Mohgwyn Palace"));
}

#[test]
fn a_fight_of_several_foes_is_named_for_all() {
    let m = |name: &str, phase: u8, shares: bool| crate::FightMember {
        name: Some(name.into()),
        npc: 1,
        phase,
        shares,
    };
    assert_eq!(fight_name(&[m("Grafted Scion", 1, false)]), None);
    assert_eq!(
        fight_name(&[
            m("Crystalian (Staff)", 1, false),
            m("Crystalian (Spear)", 1, false)
        ])
        .as_deref(),
        Some("Crystalian (Staff, Spear)")
    );
    assert_eq!(
        fight_name(&[m("Kindred of Rot", 1, false), m("Kindred of Rot", 1, false)]).as_deref(),
        Some("Kindred of Rot ×2")
    );
    assert_eq!(
        fight_name(&[
            m("Misbegotten Warrior", 1, false),
            m("Perfumer Tricia", 1, false)
        ])
        .as_deref(),
        Some("Misbegotten Warrior and Perfumer Tricia")
    );
    // A later phase and a duo's shared bar add no name.
    assert_eq!(
        fight_name(&[
            m("Godskin Duo", 1, false),
            m("Godskin Apostle", 1, true),
            m("Hoarah Loux", 2, false)
        ]),
        None
    );
}
