//! Passages for the walking paths (`codex_map::pathgraph::Passage`): the
//! fog gates, seals, doors, ladders and lifts the map layouts (MSB) place,
//! read with [`crate::msb`] from the same files as the item list.
//!
//! Only assets with an entity id count: the game's events act on those
//! (a fog gate that goes once its boss is beaten, a door that opens, a
//! lift that moves). The same models placed without one are scenery.
//!
//! The models are the game's asset ids; what each one is was identified
//! with the help of Smithbox's asset name list (facts only, nothing
//! copied). Ladders are also read from the events (stage 47): an asset the
//! scripts register as a ladder (`2009:00`, RegisterLadder) is one
//! whatever its model (the Realm of Shadow's catacombs and forges have
//! ladder models of their own the list did not name).

use std::collections::HashSet;

use codex_core::coords::{Layer, MapName, WorldMapper};
use codex_core::ways::GateKind;
use codex_map::pathgraph::{HandState, Passage, PassageKind};

use crate::{Result, Source, msb, parse_block, to_level0};

use PassageKind::{Door, Fog, Imp, Ladder, Lift, Seal};

/// The models that are passages.
pub const MODELS: &[(&str, PassageKind)] = &[
    // Fog gates: invisible collision with the fog effect, and mist walls.
    ("AEG099_001", Fog),
    ("AEG099_002", Fog),
    ("AEG099_003", Fog),
    ("AEG099_017", Fog),
    ("AEG099_019", Fog),
    ("AEG099_024", Fog),
    ("AEG099_028", Fog),
    ("AEG099_029", Fog),
    ("AEG099_239", Fog),
    ("AEG099_251", Fog),
    // Seals: Raya Lucaria's (large and small) and the illusory one.
    ("AEG099_260", Seal),
    ("AEG099_261", Seal),
    ("AEG099_264", Seal),
    // The imp statue a Stonesword Key opens (its seal, `AEG027_216`,
    // stands at the same spot).
    ("AEG027_079", Imp),
    // Doors and gates.
    ("AEG027_006", Door),
    ("AEG027_019", Door),
    ("AEG027_030", Door),
    ("AEG027_031", Door),
    ("AEG027_039", Door),
    ("AEG027_041", Door),
    ("AEG027_043", Door),
    ("AEG027_063", Door),
    ("AEG027_072", Door),
    ("AEG027_143", Door),
    ("AEG027_144", Door),
    ("AEG027_170", Door),
    ("AEG027_201", Door),
    ("AEG030_000", Door),
    ("AEG030_605", Door),
    ("AEG110_156", Door),
    ("AEG239_000", Door),
    ("AEG239_001", Door),
    ("AEG277_009", Door),
    ("AEG277_010", Door),
    ("AEG277_013", Door),
    ("AEG277_014", Door),
    ("AEG277_016", Door),
    ("AEG300_004", Door),
    ("AEG400_042", Door),
    ("AEG400_043", Door),
    // Ladders.
    ("AEG027_000", Ladder),
    ("AEG027_005", Ladder),
    ("AEG027_007", Ladder),
    ("AEG027_014", Ladder),
    ("AEG027_032", Ladder),
    ("AEG027_034", Ladder),
    ("AEG027_035", Ladder),
    ("AEG027_040", Ladder),
    ("AEG027_045", Ladder),
    ("AEG027_046", Ladder),
    ("AEG027_047", Ladder),
    ("AEG027_048", Ladder),
    ("AEG027_049", Ladder),
    ("AEG027_064", Ladder),
    ("AEG027_071", Ladder),
    ("AEG027_200", Ladder),
    ("AEG027_209", Ladder),
    ("AEG027_210", Ladder),
    ("AEG027_211", Ladder),
    ("AEG027_212", Ladder),
    ("AEG030_001", Ladder),
    ("AEG030_003", Ladder),
    ("AEG030_015", Ladder),
    ("AEG030_016", Ladder),
    ("AEG030_017", Ladder),
    ("AEG030_608", Ladder),
    ("AEG030_860", Ladder),
    ("AEG030_902", Ladder),
    ("AEG110_119", Ladder),
    ("AEG219_061", Ladder),
    ("AEG239_040", Ladder),
    ("AEG239_042", Ladder),
    ("AEG239_043", Ladder),
    ("AEG239_044", Ladder),
    ("AEG267_019", Ladder),
    ("AEG277_001", Ladder),
    ("AEG277_002", Ladder),
    ("AEG277_006", Ladder),
    ("AEG277_007", Ladder),
    ("AEG277_008", Ladder),
    // Lifts.
    ("AEG027_001", Lift),
    ("AEG027_010", Lift),
    ("AEG027_011", Lift),
    ("AEG027_012", Lift),
    ("AEG027_016", Lift),
    ("AEG027_017", Lift),
    ("AEG027_033", Lift),
    ("AEG027_036", Lift),
    ("AEG027_038", Lift),
    ("AEG027_054", Lift),
    ("AEG027_058", Lift),
    ("AEG027_061", Lift),
    ("AEG027_065", Lift),
    ("AEG027_070", Lift),
    ("AEG027_099", Lift),
    ("AEG030_095", Lift),
    ("AEG267_026", Lift),
    ("AEG267_027", Lift),
    ("AEG277_003", Lift),
    ("AEG277_005", Lift),
    ("AEG400_044", Lift),
];

/// The mark at a small dungeon's mouth and at its inner thresholds (where
/// the game changes blocks or starts an event): the land's mesh and the
/// dungeon's end short of each other there. It stands all over the land
/// too, where it is no doorway: it counts in a small dungeon's own
/// layout only.
pub const DUNGEON_MARK: &str = "AEG099_090";

/// Passages nothing closes for a player alone, with what was read.
pub const FREE: &[(i32, &str)] = &[
    // Common 91005600 shows this fog only with other players there.
    (30191695, "91005600"),
];

const NEEDS_SOMETHING: &str = "This way is closed. Something is needed here to open it.";
/// The line of every boss's fog wall: the page adds the boss's name to it.
const BOSS_FOG: &str = "A boss's fog wall: open once the boss is beaten";

const fn by_hand(
    entity: u32,
    kind: GateKind,
    flag: u32,
    text: &'static str,
    source: &'static str,
) -> HandState {
    HandState {
        entity,
        kind,
        flag,
        text,
        source,
    }
}

/// Passages whose flag the readers do not find, read from the scripts by
/// hand (stage 67). The lines do not give away what a secret way asks for.
pub const HAND: &[HandState] = &[
    by_hand(
        30171540,
        GateKind::Door,
        30170540,
        NEEDS_SOMETHING,
        "common 90005652",
    ),
    by_hand(
        35001500,
        GateKind::Door,
        35000500,
        NEEDS_SOMETHING,
        "event 35002500",
    ),
    // The dungeon's mark in that doorway, 4 cm beside the door: as long as
    // the door is closed there is no way through the mark either.
    by_hand(
        35001501,
        GateKind::Door,
        35000500,
        NEEDS_SOMETHING,
        "event 35002500, the mark in the doorway of 35001500",
    ),
    by_hand(
        2047441500,
        GateKind::Door,
        2047448500,
        "This door is closed. A lever opens it.",
        "event 2047442500",
    ),
    by_hand(
        2051451800,
        GateKind::Boss,
        2051450800,
        BOSS_FOG,
        "events 2051452841, 2051452844",
    ),
    by_hand(
        2051451801,
        GateKind::Boss,
        2051450800,
        BOSS_FOG,
        "events 2051452841, 2051452844",
    ),
];

/// What a model is, if it is a passage.
pub fn kind(model: &str) -> Option<PassageKind> {
    MODELS.iter().find(|(m, _)| *m == model).map(|(_, k)| *k)
}

/// The entities the scripts register as ladders (`2009:00`: the flags
/// of its top and foot, then the asset's entity id).
pub fn ladders_of(script: &crate::emevd::Emevd) -> HashSet<i32> {
    script
        .events
        .iter()
        .flat_map(|e| &e.instructions)
        .filter(|i| i.is(2009, 0) && i.args.len() >= 12)
        .map(|i| crate::emevd::arg_i32(&i.args, 8))
        .filter(|&e| e > 0)
        .collect()
}

/// The passages of one map layout.
pub fn of_block(block: &str, layout: &msb::Msb, mapper: &WorldMapper) -> Vec<Passage> {
    of_block_with(block, layout, mapper, &HashSet::new())
}

/// The passages of one map layout, with the entities the scripts register
/// as ladders ([`ladders_of`]).
pub fn of_block_with(
    block: &str,
    layout: &msb::Msb,
    mapper: &WorldMapper,
    ladders: &HashSet<i32>,
) -> Vec<Passage> {
    let Some(block) = parse_block(block) else {
        return Vec::new();
    };
    layout
        .parts
        .iter()
        .filter(|p| p.kind == msb::PART_ASSET && p.entity != 0)
        .filter_map(|p| {
            // An asset the scripts register as a ladder is one, whatever
            // its model (stage 67).
            let known = if ladders.contains(&p.entity) {
                Some(Ladder)
            } else {
                kind(p.model())
            };
            let mark =
                known.is_none() && p.model() == DUNGEON_MARK && crate::inside::is_small(block);
            let kind = known.or(mark.then_some(Door))?;
            let (b, pos) = to_level0(block, p.pos);
            let g = mapper.to_global(b, pos)?;
            let map = MapName::walking(Layer::of(b, Some(&g)), &g)?;
            Some(Passage {
                entity: p.entity.max(0) as u32,
                activation_flag: None,
                map,
                kind,
                at: [g.x, g.y, g.z],
                free: mark || FREE.iter().any(|f| f.0 == p.entity),
                hand: HAND.iter().find(|h| h.entity as i32 == p.entity),
            })
        })
        .collect()
}

/// Every passage of the game's map layouts. A layout that cannot be read
/// is skipped (its passages are missing, the rest is kept).
pub fn read(src: &dyn Source, mapper: &WorldMapper) -> Result<Vec<Passage>> {
    let mut out = Vec::new();
    src.each_msb(&mut |_, _, block, bytes| {
        if let Ok(layout) = bytes.and_then(|b| msb::parse(&b)) {
            out.extend(of_block(block, &layout, mapper));
        }
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use codex_core::coords::LegacyConv;

    fn part(name: &str, entity: i32, pos: [f32; 3]) -> msb::Part {
        msb::Part {
            name: name.into(),
            kind: msb::PART_ASSET,
            pos,
            entity,
            instance: 0,
            npc_param: -1,
            talk: 0,
        }
    }

    #[test]
    fn only_passage_models_with_an_entity_id_count() {
        let layout = msb::Msb {
            parts: vec![
                part("AEG099_001_9000", 10001800, [1.0, 2.0, 3.0]),
                // The same model as scenery, and another model.
                part("AEG099_001_9001", 0, [1.0, 2.0, 3.0]),
                part("AEG210_171_2000", 10001801, [1.0, 2.0, 3.0]),
                part("AEG027_070_1000", 1043311500, [-10.0, 50.0, 20.0]),
            ],
            treasures: Vec::new(),
            regions: Vec::new(),
            jumps: Vec::new(),
            yaws: Vec::new(),
            scales: Vec::new(),
            objacts: Vec::new(),
        };
        let mapper = WorldMapper::new(Vec::new());
        let p = of_block("m60_42_36_00", &layout, &mapper);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].kind, PassageKind::Fog);
        assert_eq!(p[0].map, MapName::Overworld);
        assert_eq!(p[0].at, [42.0 * 256.0 + 1.0, 2.0, 36.0 * 256.0 + 3.0]);
        assert_eq!(p[1].kind, PassageKind::Lift);
        // A large block's part lands in its small block: the middle of
        // m60_21_18_01 is the corner where 42, 43 and 36, 37 meet, half a
        // block from the middle of m60_42_36_00 (true places of such parts:
        // `large_grid_blocks_stand_on_the_ground`).
        let p = of_block("m60_21_18_01", &layout, &mapper);
        assert_eq!(
            p[0].at,
            [42.0 * 256.0 + 128.0 + 1.0, 2.0, 36.0 * 256.0 + 128.0 + 3.0]
        );
    }

    #[test]
    fn an_asset_the_scripts_register_as_a_ladder_is_one() {
        use crate::emevd::tests::{build, i};
        let script = crate::emevd::parse(&build(&[(
            41002580,
            vec![
                i(2009, 0, &[41000580, 41000581, 41001580], &[]),
                // Another instruction naming an entity: not a ladder.
                i(2003, 18, &[41001590, 10, 0, 0], &[]),
            ],
        )]))
        .unwrap();
        let ladders = ladders_of(&script);
        assert_eq!(ladders, HashSet::from([41001580]));
        let layout = msb::Msb {
            parts: vec![
                part("AEG449_018_0500", 41001580, [1.0, 2.0, 3.0]),
                part("AEG449_017_0500", 41001590, [1.0, 2.0, 3.0]),
            ],
            treasures: Vec::new(),
            regions: Vec::new(),
            jumps: Vec::new(),
            yaws: Vec::new(),
            scales: Vec::new(),
            objacts: Vec::new(),
        };
        let mapper = WorldMapper::new(Vec::new());
        assert!(of_block("m60_42_36_00", &layout, &mapper).is_empty());
        let p = of_block_with("m60_42_36_00", &layout, &mapper, &ladders);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].kind, PassageKind::Ladder);
    }

    #[test]
    fn marks_are_free_and_a_registered_ladder_is_no_door() {
        let door = MODELS.iter().find(|m| m.1 == Door).unwrap().0;
        let layout = msb::Msb {
            parts: vec![
                part(&format!("{DUNGEON_MARK}_9000"), 30121150, [1.0, 2.0, 3.0]),
                part(&format!("{door}_0500"), 30121500, [1.0, 2.0, 3.0]),
                part(&format!("{door}_0501"), 30121580, [1.0, 2.0, 3.0]),
                part("AEG099_001_9000", 30191695, [1.0, 2.0, 3.0]),
                part(&format!("{door}_0502"), 30171540, [1.0, 2.0, 3.0]),
            ],
            treasures: Vec::new(),
            regions: Vec::new(),
            jumps: Vec::new(),
            yaws: Vec::new(),
            scales: Vec::new(),
            objacts: Vec::new(),
        };
        let mapper = WorldMapper::new(vec![LegacyConv {
            src: (30, 12, 0),
            src_pos: [0.0, 0.0, 0.0],
            dst: (60, 35, 47),
            dst_pos: [10.0, 300.0, 20.0],
        }]);
        let p = of_block_with("m30_12_00_00", &layout, &mapper, &HashSet::from([30121580]));
        let got: Vec<_> = p
            .iter()
            .map(|p| (p.kind, p.free, p.hand.is_some()))
            .collect();
        assert_eq!(
            got,
            [
                (Door, true, false),
                (Door, false, false),
                (Ladder, false, false),
                (Fog, true, false),
                (Door, false, true),
            ]
        );
        // A mark on the open land is no passage at all.
        assert!(
            of_block("m60_42_36_00", &layout, &WorldMapper::new(Vec::new()))
                .iter()
                .all(|p| p.entity != 30121150)
        );
    }

    #[test]
    fn the_hand_table_names_each_passage_once_with_a_flag_and_a_line() {
        let ids: HashSet<u32> = HAND.iter().map(|h| h.entity).collect();
        assert_eq!(ids.len(), HAND.len());
        assert!(HAND.iter().all(|h| h.flag > 0 && !h.text.is_empty()));
        assert!(FREE.iter().all(|f| !ids.contains(&(f.0 as u32))));
    }

    #[test]
    fn a_legacy_dungeon_is_placed_by_its_conversion_row() {
        let layout = msb::Msb {
            parts: vec![part("AEG099_260_1000", 14001500, [5.0, 1.0, -5.0])],
            treasures: Vec::new(),
            regions: Vec::new(),
            jumps: Vec::new(),
            yaws: Vec::new(),
            scales: Vec::new(),
            objacts: Vec::new(),
        };
        let none = WorldMapper::new(Vec::new());
        assert!(of_block("m14_00_00_00", &layout, &none).is_empty());
        let mapper = WorldMapper::new(vec![LegacyConv {
            src: (14, 0, 0),
            src_pos: [0.0, 0.0, 0.0],
            dst: (60, 35, 47),
            dst_pos: [10.0, 300.0, 20.0],
        }]);
        let p = of_block("m14_00_00_00", &layout, &mapper);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].kind, PassageKind::Seal);
        assert_eq!(p[0].at, [35.0 * 256.0 + 15.0, 301.0, 47.0 * 256.0 + 15.0]);
    }

    #[test]
    fn every_model_is_listed_once() {
        let mut models: Vec<&str> = MODELS.iter().map(|(m, _)| *m).collect();
        models.sort_unstable();
        let n = models.len();
        models.dedup();
        assert_eq!(models.len(), n);
    }
}
