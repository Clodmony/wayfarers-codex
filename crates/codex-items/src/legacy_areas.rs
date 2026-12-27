//! The legacy dungeons and the other areas with a layout of their own
//! (the item list's `areas`: the castles and cities of areas 10 to 28,
//! the underground's regions, the divine towers, the Ruin-Strewn
//! Precipice), and where the player comes into each: for the census of
//! the walking paths inside them (`codex-paths-build check-inside`,
//! stage 50b).
//!
//! Unlike a small dungeon, such an area has no plan of its own and no
//! mark that is its door: its navmesh is part of the overworld's, the
//! underground's or the Realm of Shadow's walking graph, joined to the
//! land around it where their faces meet. Its way in is therefore named
//! here by hand, as the Site of Grace the player first reaches inside
//! (some areas have more than one way in), with how that grace is
//! reached from the open world. A place inside counts as reached when a
//! planned walk from one of its entrances ends on it.
//!
//! The areas are those of the item list and the places: a grace's row
//! `AABBnn` names its block `mAA_BB` ([`block_of_grace`]); an item's place
//! names its block; a boss's block is its reward's place's.

use codex_core::coords::MapName;

/// An area and its ways in.
#[derive(Clone, Copy, Debug)]
pub struct LegacyArea {
    /// The block (`m10_00`).
    pub block: &'static str,
    /// The places' ids of the graces the player comes in at (`g100002`),
    /// first the main one. Empty for an area the walking graphs do not
    /// hold (see `outside`).
    pub entrances: &'static [&'static str],
    /// How each entrance is reached from the open world, in one line.
    pub how: &'static str,
    /// Why the area is outside the census, when it is.
    pub outside: Option<&'static str>,
}

const fn area(
    block: &'static str,
    entrances: &'static [&'static str],
    how: &'static str,
) -> LegacyArea {
    LegacyArea {
        block,
        entrances,
        how,
        outside: None,
    }
}

const fn left_out(block: &'static str, why: &'static str) -> LegacyArea {
    LegacyArea {
        block,
        entrances: &[],
        how: "",
        outside: Some(why),
    }
}

/// The areas, by block.
pub const AREAS: &[LegacyArea] = &[
    area(
        "m10_00",
        &["g100002"],
        "on foot from Stormhill: the Castleward Tunnel, Margit's arena, then the main gate or the \
         cliffside path",
    ),
    left_out(
        "m10_01",
        "the Chapel of Anticipation: the game's start, never entered again; no conversion row \
         places its navmesh on a map",
    ),
    area(
        "m11_00",
        &["g110003"],
        "on foot from the Capital Outskirts, through the main gate to the Lower Capital Church",
    ),
    area(
        "m11_05",
        &["g110503"],
        "the warp after Maliketh; the graphs hold the Royal Capital's navmesh in its place \
         (`pathgraph::LEFT_OUT`), so its places are walked on that",
    ),
    left_out(
        "m11_10",
        "the Roundtable Hold: reached only by being carried there (`pathgraph::LEFT_OUT`)",
    ),
    area(
        "m12_01",
        &["g120101"],
        "the Ainsel River Well's lift from Liurnia",
    ),
    area(
        "m12_02",
        &["g120203", "g120701"],
        "Siofra River Bank from the Siofra River Well's lifts (Limgrave); Nokron from its grace \
         at the foot of the descent into the star's crater (after Radahn)",
    ),
    area(
        "m12_03",
        &["g120302"],
        "on foot from Nokron's Siofra Aqueduct to the Great Waterfall Crest",
    ),
    area(
        "m12_04",
        &["g120108"],
        "on foot from the Lake of Rot's Grand Cloister to Astel's arena",
    ),
    area(
        "m12_05",
        &["g120501"],
        "the Pureblood Knight's Medal's warp or the sending gate on the Consecrated Snowfield",
    ),
    area(
        "m12_07",
        &["g120700", "g120701"],
        "the Siofra River Well's lift from Limgrave; Nokron's grace at the foot of the descent \
         into the star's crater (after Radahn)",
    ),
    left_out(
        "m12_08",
        "the Ancestor Spirit's arena: a block no conversion row places (the game loads it from \
         the Hallowhorn Grounds)",
    ),
    left_out(
        "m12_09",
        "the Regal Ancestor Spirit's arena: a block no conversion row places (the game loads it \
         from Nokron's Hallowhorn Grounds)",
    ),
    area(
        "m13_00",
        &["g130003"],
        "the warp from the Forge of the Giants after the Fire Giant",
    ),
    area(
        "m14_00",
        &["g140002"],
        "on foot from Liurnia through the Main Academy Gate (the Glintstone Key)",
    ),
    area(
        "m15_00",
        &["g150006"],
        "the sending gate from Ordina, Liturgical Town (the Haligtree Secret Medallion's way)",
    ),
    area(
        "m16_00",
        &["g160002"],
        "Rya's invitation or the Abductor Virgin carry the player in; on foot from Mt. Gelmir \
         by the Temple of Eiglay",
    ),
    area(
        "m18_00",
        &["g180001"],
        "the game's start; on foot back from Limgrave's coast",
    ),
    left_out(
        "m19_00",
        "the Stone Platform: the Elden Beast's arena after Radagon, a block no conversion row \
         places",
    ),
    area("m20_00", &["g200001"], "on foot from the Gravesite Plain"),
    area(
        "m20_01",
        &["g200102"],
        "on foot from Belurat's top once the Scadutree's way is open",
    ),
    area(
        "m21_00",
        &["g210002"],
        "on foot from Scadu Altus over the moat bridge (after the Golden Hippopotamus)",
    ),
    area(
        "m21_01",
        &["g210101"],
        "on foot from Shadow Keep's main hall",
    ),
    area(
        "m21_02",
        &["g210201"],
        "on foot from the Specimen Storehouse",
    ),
    area("m22_00", &["g220001"], "the coffin from the Cerulean Coast"),
    area(
        "m25_00",
        &["g250000"],
        "on foot from the Cathedral of Manus Metyr",
    ),
    area(
        "m28_00",
        &["g280001"],
        "on foot from the Abyssal Woods through the manse's front door",
    ),
    area(
        "m34_10",
        &["g341000"],
        "on foot from Stormveil's Rampart Tower over the bridge",
    ),
    area("m34_11", &["g341100"], "on foot from Liurnia"),
    area(
        "m34_12",
        &["g341201"],
        "on foot from the Capital Outskirts through the Sealed Tunnel",
    ),
    area(
        "m34_13",
        &["g341301"],
        "on foot from the Dragonbarrow at the tower's foot",
    ),
    area("m34_14", &["g341400"], "on foot from the Forbidden Lands"),
    area(
        "m34_15",
        &["g341500"],
        "the sending gate in the Divine Tower of Caelid",
    ),
    area(
        "m39_20",
        &["g390001"],
        "on foot from Liurnia's north up the precipice",
    ),
];

/// The block a grace's row (`BonfireWarpParam`, `AABBnn`) names, among
/// `blocks`: `mAA_BB`, or the only block of area `AA` there (the
/// Ruin-Strewn Precipice's graces are rows `3900nn` in block `m39_20`).
/// `None` for the open world's rows and the small dungeons' (`300000` and
/// up, except areas 34 and 39).
pub fn block_of_grace(id: u32, blocks: &[&str]) -> Option<String> {
    let area = id / 10000;
    if !(10..30).contains(&area) && area != 34 && area != 39 || id >= 1_000_000 {
        return None;
    }
    let own = format!("m{area:02}_{:02}", id / 100 % 100);
    if blocks.contains(&own.as_str()) {
        return Some(own);
    }
    let prefix = format!("m{area:02}_");
    let mut of_area = blocks.iter().filter(|b| b.starts_with(&prefix));
    match (of_area.next(), of_area.next()) {
        (Some(b), None) => Some(b.to_string()),
        _ => None,
    }
}

/// A castle or fort of the open world: no block of its own, so its
/// places are those of the land (blocks m60/m61) around its mark on the
/// map. The game groups them no other way: its items name no place, and
/// the places' `region` is the whole region's. (For "a castle with many
/// items: select all, best order".)
#[derive(Clone, Copy, Debug)]
pub struct OpenCastle {
    /// The castle's place id (its mark on the map, kind `castle`).
    pub place: &'static str,
    /// How far from the mark its walls reach (metres, on the map), read
    /// off the map: the castle's courtyards, towers and cellars, not the
    /// land around it.
    pub radius_m: f32,
    /// The graces the player comes in from, in order, as `g` + row.
    pub entrances: &'static [&'static str],
    /// The mark's map, pixel x, y and height, as the game's world map
    /// places it (`WorldMapPointParam`, the places' list): the middle of
    /// the castle's area of gap rules in the walking graphs (stage 50e).
    /// The census checks it against the places' list.
    pub map: MapName,
    pub mark: [f32; 3],
}

impl OpenCastle {
    /// The castle as an area of the open land whose meshes get the
    /// dungeons' gap rules ([`codex_map::pathgraph::OpenArea`]): twice its
    /// places' band in height, for the floors above its places that drop
    /// into it (Caria Manor's mark is at its gate, 320 m; its cliffside
    /// graveyard, 392 m, is reached down wooden platforms from the
    /// Royal Moongazing Grounds' level, 430 m).
    pub fn area(&self) -> codex_map::pathgraph::OpenArea {
        codex_map::pathgraph::OpenArea {
            map: self.map,
            at: self.mark,
            radius_m: self.radius_m,
            height_m: 2.0 * CASTLE_HEIGHT_M,
            ruin: false,
        }
    }
}

/// How far above or below its mark a castle's places may lie (metres):
/// its towers and cellars, not a cliff's foot under it.
pub const CASTLE_HEIGHT_M: f32 = 80.0;
/// A ruin of the open world (place kind `ruins`): its places are those
/// within this of its mark (metres) and [`RUINS_HEIGHT_M`] of its height,
/// walked to from the grace nearest its mark.
pub const RUINS_RADIUS_M: f32 = 60.0;
pub const RUINS_HEIGHT_M: f32 = 30.0;

/// A ruin of the open world: its mark (map, pixel x, y and height) as
/// the game's world map places it (`WorldMapPointParam`, the places'
/// list), the middle of its area of gap rules in the walking graphs
/// (stage 50e). The census checks the list against the places'.
#[derive(Clone, Copy, Debug)]
pub struct OpenRuin {
    pub place: &'static str,
    pub map: MapName,
    pub mark: [f32; 3],
}

impl OpenRuin {
    /// The ruin as an area of the open land whose meshes get the
    /// dungeons' gap rules: its places' reach, twice their band in height
    /// (the stairs, upper floors and rooftops of Scorched Ruins and
    /// Temple Town Ruins stand on meshes of their own, 5 to 30 m over
    /// the ground around them).
    pub fn area(&self) -> codex_map::pathgraph::OpenArea {
        codex_map::pathgraph::OpenArea {
            map: self.map,
            at: self.mark,
            radius_m: RUINS_RADIUS_M,
            height_m: 2.0 * RUINS_HEIGHT_M,
            ruin: true,
        }
    }
}

/// The open world's ruins (every place of kind `ruins`).
pub const OPEN_RUINS: &[OpenRuin] = &[
    OpenRuin {
        place: "p61413301", // Witchbane Ruins
        map: MapName::Overworld,
        mark: [3504.3, 8066.6, 9.0],
    },
    OpenRuin {
        place: "p61423400", // Tombsward Ruins
        map: MapName::Overworld,
        mark: [3704.6, 7919.9, 24.8],
    },
    OpenRuin {
        place: "p61423700", // Gatefront Ruins
        map: MapName::Overworld,
        mark: [3785.8, 6963.0, 93.2],
    },
    OpenRuin {
        place: "p61433401", // Demi-Human Forest Ruins
        map: MapName::Overworld,
        mark: [3990.7, 7872.4, 1.9],
    },
    OpenRuin {
        place: "p61433600", // Dragon-Burnt Ruins
        map: MapName::Overworld,
        mark: [3962.8, 7372.3, 63.7],
    },
    OpenRuin {
        place: "p61443600", // Waypoint Ruins
        map: MapName::Overworld,
        mark: [4231.2, 7228.9, 90.8],
    },
    OpenRuin {
        place: "p61453701", // Mistwood Ruins
        map: MapName::Overworld,
        mark: [4415.2, 7148.8, 22.4],
    },
    OpenRuin {
        place: "p61453900", // Summonwater Village
        map: MapName::Overworld,
        mark: [4461.2, 6492.4, 90.2],
    },
    OpenRuin {
        place: "p62344200", // Moonfolk Ruins
        map: MapName::Overworld,
        mark: [1673.1, 5785.2, 397.5],
    },
    OpenRuin {
        place: "p62344800", // Kingsrealm Ruins
        map: MapName::Overworld,
        mark: [1716.2, 4130.7, 262.4],
    },
    OpenRuin {
        place: "p62354100", // Lunar Estate Ruins
        map: MapName::Overworld,
        mark: [1942.5, 5939.3, 342.6],
    },
    OpenRuin {
        place: "p62374200", // Laskyar Ruins
        map: MapName::Overworld,
        mark: [2540.1, 5876.3, 237.4],
    },
    OpenRuin {
        place: "p62394100", // Purified Ruins
        map: MapName::Overworld,
        mark: [2856.2, 5929.0, 255.3],
    },
    OpenRuin {
        place: "p63365100", // Perfumer's Ruins
        map: MapName::Overworld,
        mark: [2154.9, 3330.5, 672.0],
    },
    OpenRuin {
        place: "p63385100", // Lux Ruins
        map: MapName::Overworld,
        mark: [2658.3, 3450.3, 789.0],
    },
    OpenRuin {
        place: "p63385200", // Wyndham Ruins
        map: MapName::Overworld,
        mark: [2634.7, 3184.5, 801.1],
    },
    OpenRuin {
        place: "p63405300", // Writheblood Ruins
        map: MapName::Overworld,
        mark: [3134.3, 2871.3, 814.4],
    },
    OpenRuin {
        place: "p63415300", // Woodfolk Ruins
        map: MapName::Overworld,
        mark: [3475.4, 2922.9, 788.2],
    },
    OpenRuin {
        place: "p64473800", // Caelid Waypoint Ruins
        map: MapName::Overworld,
        mark: [5042.3, 6880.1, 98.4],
    },
    OpenRuin {
        place: "p64474000", // Forsaken Ruins
        map: MapName::Overworld,
        mark: [4890.9, 6374.2, 146.3],
    },
    OpenRuin {
        place: "p64474002", // Caelem Ruins
        map: MapName::Overworld,
        mark: [5113.0, 6375.5, 150.9],
    },
    OpenRuin {
        place: "p64483800", // Street of Sages Ruins
        map: MapName::Overworld,
        mark: [5285.4, 6666.8, 64.0],
    },
    OpenRuin {
        place: "p65475500", // Yelough Anix Ruins
        map: MapName::Overworld,
        mark: [5059.9, 2413.2, 1277.9],
    },
    OpenRuin {
        place: "p65495300", // Zamor Ruins
        map: MapName::Overworld,
        mark: [5606.4, 3003.5, 1578.2],
    },
    OpenRuin {
        place: "p65515600", // Stargazers' Ruins
        map: MapName::Overworld,
        mark: [5964.0, 2143.1, 1657.7],
    },
    OpenRuin {
        place: "p68464201", // Scorched Ruins
        map: MapName::Dlc,
        mark: [4911.2, 6012.7, 300.9],
    },
    OpenRuin {
        place: "p68504000", // Finger Ruins of Rhia
        map: MapName::Dlc,
        mark: [5846.9, 6294.5, -76.8],
    },
    OpenRuin {
        place: "p69464500", // Temple Town Ruins
        map: MapName::Dlc,
        mark: [4626.3, 4988.5, 308.8],
    },
    OpenRuin {
        place: "p69494500", // Moorth Ruins
        map: MapName::Dlc,
        mark: [5544.1, 5174.0, 345.1],
    },
    OpenRuin {
        place: "p69504600", // Ruins of Unte
        map: MapName::Dlc,
        mark: [5718.1, 4623.1, 260.7],
    },
    OpenRuin {
        place: "p69514601", // Finger Ruins of Miyr
        map: MapName::Dlc,
        mark: [5911.8, 4841.9, 447.6],
    },
    OpenRuin {
        place: "p69534600", // Finger Ruins of Dheo
        map: MapName::Dlc,
        mark: [6593.6, 4758.3, 321.3],
    },
];

/// The open world's castles and forts (every place of kind `castle`).
pub const OPEN_CASTLES: &[OpenCastle] = &[
    // Castle Morne: from its lift's foot; the rampart grace on the way.
    OpenCastle {
        place: "p61433100",
        radius_m: 220.0,
        entrances: &["g61433100", "g61443300"],
        map: MapName::Overworld,
        mark: [4099.1, 8552.0, 11.0],
    },
    OpenCastle {
        place: "p61463600", // Fort Haight
        radius_m: 80.0,
        entrances: &["g61453600"],
        map: MapName::Overworld,
        mark: [4710.7, 7316.3, 31.3],
    },
    OpenCastle {
        place: "p62355000", // Caria Manor, from its main gate
        radius_m: 180.0,
        entrances: &["g62355003"],
        map: MapName::Overworld,
        mark: [1924.4, 3724.2, 319.9],
    },
    OpenCastle {
        place: "p63355400", // Fort Laiedd, from Seethewater Terminus
        radius_m: 80.0,
        entrances: &["g63355300"],
        map: MapName::Overworld,
        mark: [1905.4, 2822.3, 829.2],
    },
    OpenCastle {
        place: "p63395400", // The Shaded Castle, from its ramparts
        radius_m: 150.0,
        entrances: &["g63395400"],
        map: MapName::Overworld,
        mark: [2918.3, 2674.9, 723.8],
    },
    OpenCastle {
        place: "p64473801", // Fort Gael
        radius_m: 100.0,
        entrances: &["g64473900"],
        map: MapName::Overworld,
        mark: [4872.4, 6812.1, 165.1],
    },
    // Redmane Castle: from the chamber outside the plaza, or the
    // Impassable Greatbridge's side.
    OpenCastle {
        place: "p64513600",
        radius_m: 200.0,
        entrances: &["g64513601", "g64503600"],
        map: MapName::Overworld,
        mark: [6057.0, 7352.6, 89.6],
    },
    OpenCastle {
        place: "p64513900", // Fort Faroth
        radius_m: 80.0,
        entrances: &["g64513900"],
        map: MapName::Overworld,
        mark: [5960.8, 6422.2, 267.1],
    },
    OpenCastle {
        place: "p65515700", // Castle Sol, from its main gate
        radius_m: 200.0,
        entrances: &["g65515701"],
        map: MapName::Overworld,
        mark: [6027.9, 1842.0, 1599.1],
    },
    OpenCastle {
        place: "p65525500", // Guardians' Garrison, from Whiteridge Road
        radius_m: 80.0,
        entrances: &["g65525600"],
        map: MapName::Overworld,
        mark: [6218.7, 2355.3, 1694.1],
    },
    // Castle Ensis: from the Castle Front, or its checkpoint.
    OpenCastle {
        place: "p68474400",
        radius_m: 150.0,
        entrances: &["g61474400", "g61474401"],
        map: MapName::Dlc,
        mark: [5103.4, 5210.3, 365.9],
    },
    OpenCastle {
        place: "p69474500", // Fog Rift Fort
        radius_m: 100.0,
        entrances: &["g69474500"],
        map: MapName::Dlc,
        mark: [4941.7, 5095.2, 330.0],
    },
    OpenCastle {
        place: "p69494301", // Fort of Reprimand
        radius_m: 80.0,
        entrances: &["g69494301"],
        map: MapName::Dlc,
        mark: [5560.0, 5576.2, 396.5],
    },
];

/// The area of `block`, if it is listed.
pub fn area_of(block: &str) -> Option<&'static LegacyArea> {
    AREAS.iter().find(|a| a.block == block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_are_sound() {
        for (i, a) in AREAS.iter().enumerate() {
            let b = a.block.as_bytes();
            assert!(b.len() == 6 && b[0] == b'm' && b[3] == b'_', "{}", a.block);
            assert!(
                AREAS[..i].iter().all(|o| o.block != a.block),
                "{} twice",
                a.block
            );
            // An area is either walked from its entrances or says why not.
            assert_eq!(a.entrances.is_empty(), a.outside.is_some(), "{}", a.block);
            assert_eq!(a.how.is_empty(), a.outside.is_some(), "{}", a.block);
            for e in a.entrances {
                let id: u32 = e
                    .strip_prefix('g')
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| panic!("{}: {e} is no grace", a.block));
                // The entrance lies in the area's own region of the game
                // (its area number), most in the block itself.
                assert_eq!(id / 10000, a.block[1..3].parse::<u32>().unwrap(), "{e}");
            }
        }
    }

    #[test]
    fn open_castles_are_sound() {
        for (i, c) in OPEN_CASTLES.iter().enumerate() {
            assert!(c.place.starts_with('p'), "{}", c.place);
            assert!(OPEN_CASTLES[..i].iter().all(|o| o.place != c.place));
            assert!(c.radius_m >= 50.0 && c.radius_m <= 250.0, "{}", c.place);
            assert!(!c.entrances.is_empty(), "{}", c.place);
            assert!(c.entrances.iter().all(|e| e.starts_with('g')));
        }
    }

    #[test]
    fn a_graces_row_names_its_block() {
        let blocks = ["m10_00", "m11_00", "m11_05", "m39_20", "m34_10", "m30_02"];
        assert_eq!(block_of_grace(100002, &blocks).as_deref(), Some("m10_00"));
        assert_eq!(block_of_grace(110503, &blocks).as_deref(), Some("m11_05"));
        // Area 39's only block takes its graces.
        assert_eq!(block_of_grace(390001, &blocks).as_deref(), Some("m39_20"));
        assert_eq!(block_of_grace(341000, &blocks).as_deref(), Some("m34_10"));
        // A small dungeon's grace and the open world's are not an area's.
        assert_eq!(block_of_grace(300200, &blocks), None);
        assert_eq!(block_of_grace(76100000, &blocks), None);
        // Area 11 has two blocks: a row of neither is no area's.
        assert_eq!(block_of_grace(111000, &blocks), None);
        assert!(area_of("m10_00").is_some() && area_of("m30_02").is_none());
    }
}
