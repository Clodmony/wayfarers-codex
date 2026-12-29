//! Gates the plan 35 file misses or binds to the wrong place, put in when a
//! graph is read: doorways on the stock graphs, and barriers round boss
//! arenas ([`Ring`]) on any graph of their map. The file stays as it is.
//!
//! Every link through a doorway belongs to the doorway's gate, whichever
//! network drew it. Doorways are bound by position, so a new table needs no
//! new list. All of it is read from the game's own files: layouts, event
//! scripts, talk scripts, `ObjActParam`, `EventTextForMap`.
//!
//! **An ObjAct whose param row is -1 uses the row with its model's number**
//! (`AEG027_041` is row 27041). Not written down anywhere, but in all four
//! places where a script names the row of such an action it is the model's
//! (30093540 row 27041 and 30073543 row 27002 among them), and all 99
//! actions of this kind have a model with a row of that number.

use std::collections::HashSet;
use std::sync::Arc;

use super::{Graph, Links, NewLinks, Point, dist2, dist3, point_to_segment};
use crate::coords::MapName;
use crate::ways::{Gate, GateKind, STONESWORD_KEY};

const FIRE_GIANT: Point = [6387.3, 3109.7, 1775.5];
const GIANT_SOURCE: &str = "m60_52_52_00 event 1052522849: common_func 9005800, 9005811 (boss flag 1252520800, fog raised by 1252520804)";

/// A gate the file does not have, or has without its rule. A scripted one
/// without a flag is always open.
struct Rule {
    id: u32,
    kind: GateKind,
    flags: &'static [u32],
    /// What a character is asked to bring.
    item: Option<u32>,
    /// Where the lever is. A boss's fog: where the boss stands.
    lever: Option<Point>,
    /// What the player is told, without names and short enough for the bar;
    /// empty: the kind's own words.
    says: &'static str,
    source: &'static str,
}

/// Redmane Castle's four doors that are locked while the Radahn Festival runs
/// (9410 on, 9413 not yet): the Red-Hot Whetblade lies behind the first.
const FESTIVAL_DOORS: [u32; 4] = [1051361562, 1051361564, 1051361566, 1051361568];
const FESTIVAL: u32 = 9410;
const FESTIVAL_OVER: u32 = 9413;
const FESTIVAL_SAYS: &str = "Locked while this castle's festival runs.";
const FESTIVAL_SOURCE: &str = "m60_51_36_00 event 1051362560: animation 2 while 9410 is on and 9413 is not, else 0. Animation 2 is the shut door: a player stood before 1051361562 with 9410 on (25 Dec), and the guides say the same";

const fn festival(id: u32) -> Rule {
    Rule {
        id,
        kind: GateKind::Event,
        flags: &[FESTIVAL_OVER],
        item: None,
        lever: None,
        says: FESTIVAL_SAYS,
        source: FESTIVAL_SOURCE,
    }
}

const SEAL_SOURCE: &str = "m11_10_00_00: common_func 90005620 (flag, statue) and 90005621 (flag, fog 11101573 and 11101578)";
/// Seals that take two Stonesword Keys: their statue has a second hole.
const TWO_KEYS: &[u32] = &[11101575];

/// An imp statue's seal: the kind has its own words.
const fn seal(id: u32, flags: &'static [u32]) -> Rule {
    Rule {
        id,
        kind: GateKind::Seal,
        flags,
        item: None,
        lever: None,
        says: "",
        source: SEAL_SOURCE,
    }
}

const fn chapel_fog(id: u32) -> Rule {
    Rule {
        id,
        kind: GateKind::Boss,
        flags: &[10010800],
        item: None,
        lever: Some([2775.6, 6649.8, 322.9]),
        says: "",
        source: "m10_01_00_00 event 10012849: common_func 9005800, 9005801, 9005811 (boss flag 10010800, fogs 10011800 and 10011801)",
    }
}

const RULES: &[Rule] = &[
    // The two seals of the Roundtable, which the file does not have.
    seal(11101570, &[11100570]),
    seal(11101575, &[11100575]),
    // The door behind the boss of Stormveil, on the way out to the cliffs.
    Rule {
        id: 10001540,
        kind: GateKind::Event,
        flags: &[10000800],
        item: None,
        lever: None,
        says: "Locked until the lord of this castle is beaten.",
        source: "m10_00_00_00 event 10002810: its action (row 219001) is off while 10000800 is; event 10002800 turns it on once the boss is dead",
    },
    // The Chapel of Anticipation: both fogs of its boss, who is there on a
    // later visit too when he was not beaten at the start, and the door of
    // the room a new character wakes in.
    chapel_fog(10011800),
    chapel_fog(10011801),
    Rule {
        id: 10011540,
        kind: GateKind::Event,
        flags: &[60210, 10018540],
        item: None,
        lever: None,
        says: "Opens once you have taken the finger beside it.",
        source: "m10_01_00_00 event 10012504: its action is off until 60210, the flag of item lot 10010000 in the same room",
    },
    festival(FESTIVAL_DOORS[0]),
    festival(FESTIVAL_DOORS[1]),
    festival(FESTIVAL_DOORS[2]),
    festival(FESTIVAL_DOORS[3]),
    // Two doors of the Table of Lost Grace.
    Rule {
        id: 11101560,
        kind: GateKind::Event,
        flags: &[3063],
        item: None,
        lever: None,
        says: "Opens once you have reached the high plateau.",
        source: "m11_10_00_00 event 11102605: animation 2 once 3063 is on. Common event 3044 sets it with the first grace of 76300 to 76399 (Altus Plateau, Mt. Gelmir)",
    },
    Rule {
        id: 11101750,
        kind: GateKind::Event,
        flags: &[11109358, 3966, 3967],
        item: None,
        lever: None,
        says: "Opens later, as the talks here go on.",
        source: "m11_10_00_00 event 11102606: animation 2 with 11109358, with 11109659 and 3966, or with 110 and 3967. Common event 3979 sets 3966 only with 11109659 and 3967 only with 110",
    },
    // The Fire Giant's two fogs. They stand from the first fight on until he
    // is beaten, and let in from outside.
    Rule {
        id: 1052531800,
        kind: GateKind::Boss,
        flags: &[1252520800],
        item: None,
        lever: Some(FIRE_GIANT),
        says: "",
        source: GIANT_SOURCE,
    },
    Rule {
        id: 1052531801,
        kind: GateKind::Boss,
        flags: &[1252520800],
        item: None,
        lever: Some(FIRE_GIANT),
        says: "",
        source: GIANT_SOURCE,
    },
    // The burnt throne's fog. The file has the one behind the boss alone.
    Rule {
        id: 11051800,
        kind: GateKind::Boss,
        flags: &[11050800],
        item: None,
        lever: Some([4528.5, 3729.8, 1152.5]),
        says: "",
        source: "m11_05_00_00 event 11052849: common_func 9005800, 9005801, 9005811 (boss flag 11050800, fog 11051800)",
    },
    Rule {
        id: 11001544,
        kind: GateKind::Scripted,
        flags: &[],
        item: None,
        lever: None,
        says: "",
        source: "m11_00_00_00 event 50: sets the door's flag 11008544 each time the map loads, so the door is never shut",
    },
    Rule {
        id: 31211604,
        kind: GateKind::Scripted,
        flags: &[],
        item: None,
        lever: None,
        says: "",
        source: "m31_21_00_00: AEG027_144_1002 hangs 2.1 m above the floor from the start, so the cell under the breaking floor 31211500 is open; the lever 31211601 moves it like the others",
    },
    // Its boss stands beside the fog's own line, so where he stands does not
    // say which side is the way in. The spot the player is turned to does.
    Rule {
        id: 2050481800,
        kind: GateKind::Boss,
        flags: &[2050480800],
        item: None,
        lever: Some([5684.06, 4204.83, 190.13]),
        says: "",
        source: "m61_50_48_00 event 2050482849: common_func 9005800, 9005801 (region 2050482800 behind the fog 2050481800)",
    },
    Rule {
        id: 10001710,
        kind: GateKind::Scripted,
        flags: &[],
        item: None,
        lever: None,
        says: "",
        source: "m10_00_00_00 event 10003738: the fog is raised for guests only (it is skipped for the host). It stands in the doorway of door 10001562, the only way into the room whose trap would take it away",
    },
    Rule {
        id: 16001622,
        kind: GateKind::Wall,
        flags: &[16000622],
        item: None,
        lever: None,
        says: "",
        source: "m16_00_00_00 event 16002620 (flag 16000622, wall AEG277_011_0501): as common_func 90005525, but the map's own, so the file missed it",
    },
    Rule {
        id: 16001624,
        kind: GateKind::Wall,
        flags: &[16000624],
        item: None,
        lever: None,
        says: "",
        source: "m16_00_00_00 event 16002620 (flag 16000624, wall AEG277_011_0503): as common_func 90005525, but the map's own, so the file missed it",
    },
    // The statue in the Shadow Keep that turns away: the region's name in the
    // map file is "moving statue, gesture range".
    Rule {
        id: 21011576,
        kind: GateKind::Event,
        flags: &[21010576],
        item: None,
        lever: None,
        says: "Use the gesture O Mother at this statue.",
        source: "m21_01_00_00 event 21012576: in region 21012576 with effect 102334 the statue AEG427_020_0500 turns and flag 21010576 goes on",
    },
    // Hidden walls the file dropped: the graph it was built on had no way
    // through them, the network has.
    Rule {
        id: 21001570,
        kind: GateKind::Wall,
        flags: &[21000570],
        item: None,
        lever: None,
        says: "",
        source: "m21_00_00_00: common_func 90005525 (flag 21000570, wall AEG427_021_0501)",
    },
    Rule {
        id: 30181570,
        kind: GateKind::Wall,
        flags: &[30180570],
        item: None,
        lever: None,
        says: "",
        source: "m30_18_00_00: common_func 90005525 (flag 30180570, wall AEG027_157_1000)",
    },
    Rule {
        id: 30151571,
        kind: GateKind::Wall,
        flags: &[30150571],
        item: None,
        lever: None,
        says: "",
        source: "m30_15_00_00: common_func 90005525 (flag 30150571, wall AEG027_157_0501)",
    },
    Rule {
        id: 31191604,
        kind: GateKind::Wall,
        flags: &[31190604],
        item: None,
        lever: None,
        says: "",
        source: "m31_19_00_00: common_func 90005525 (flag 31190604, wall AEG027_069_1004)",
    },
    Rule {
        id: TREE_SEAL,
        kind: GateKind::Event,
        flags: &[TREE_BURNT],
        item: Some(KINDLING),
        lever: None,
        says: "Sealed by shadow. Burn the sealing tree first.",
        source: TREE_SOURCE,
    },
    Rule {
        id: 30091540,
        kind: GateKind::OneWay,
        flags: &[30090540, 30098540],
        item: None,
        lever: None,
        says: "",
        source: "m30_09_00_00: ObjAct 30093540 on AEG027_041_0500 (param -1, so the model's row 27041, \"Cannot open from this side\"); event 30090100 names that row and sets 30090540",
    },
    Rule {
        id: 30081540,
        kind: GateKind::Event,
        flags: &[30080540],
        item: None,
        lever: None,
        says: "Kill the enemy 100 m west of this door.",
        source: "m30_08_00_00: common_func 90005652 (flag 30080540, door 30081540) waits on 30080400, which event 30082401 sets when character 30080450 is dead",
    },
    Rule {
        id: 30071542,
        kind: GateKind::Lever,
        flags: &[30070542],
        item: None,
        lever: Some([2648.22, 3123.69, 765.85]),
        says: "",
        source: "m30_07_00_00: common_func 90005513 (flag 30070542, door 30071542, lever 30071543 with ObjAct 30073543, param -1, so the model's row 27002, which the call names)",
    },
    Rule {
        id: 1034501739,
        kind: GateKind::Event,
        flags: &[1034500739],
        item: None,
        lever: None,
        says: SELUVIS,
        source: SELUVIS_SOURCE,
    },
    Rule {
        id: 1034501701,
        kind: GateKind::Event,
        flags: &[1034500739],
        item: None,
        lever: None,
        says: SELUVIS,
        source: SELUVIS_SOURCE,
    },
    Rule {
        id: 1034501702,
        kind: GateKind::Event,
        flags: &[1034500739],
        item: None,
        lever: None,
        says: SELUVIS,
        source: SELUVIS_SOURCE,
    },
    Rule {
        id: 1034511739,
        kind: GateKind::Event,
        flags: &[1034510739],
        item: Some(8159),
        lever: None,
        says: "Bring the witch the treasure of Nokron.",
        source: "m60_34_51_00: 900055278 (flag 1034510739, barrier 1034511739), set by common 3759 on 1034509421: talk t106016000 (Ranni) sets it with lines 106171000 and 106175000, after it takes goods 8159",
    },
    Rule {
        id: 1035471210,
        kind: GateKind::Event,
        flags: &[1035470215],
        item: None,
        lever: None,
        says: "Hit the three wise beasts around this tower.",
        source: "m60_35_47_00: event 1035472220 waits on 1035470200, 201 and 202, each set when that character is hit (1035472205, 1035472206); message 60011 \"Seek three wise beasts\"",
    },
    Rule {
        id: 1033401610,
        kind: GateKind::Event,
        flags: &[1033400615],
        item: None,
        lever: None,
        says: "Hit the three great wise beasts in this area.",
        source: "m60_33_40_00: event 1033402610 waits on 1033400610, 1033420610 and 1035410610, then sets 1033400615; message 60026 \"Seek three great wise beasts\"",
    },
    Rule {
        id: 1039481610,
        kind: GateKind::Event,
        flags: &[1039480610],
        item: None,
        lever: None,
        says: "Use Erudition with a glintstone crown on.",
        // The script asks for the effect only. That it takes the gesture is
        // known from play, not read.
        source: "m60_39_48_00: event 1039482610, in region 1039480610 with effect 485 or 486, the resident effects of the glintstone crowns",
    },
    // Outside Liurnia.
    // The file has it with the wrong side for its front.
    Rule {
        id: 32071560,
        kind: GateKind::OneWay,
        flags: &[32070560, 32078560],
        item: None,
        lever: None,
        says: "",
        source: "m32_07_00_00: ObjAct on AEG027_043_0500 (row 27043, \"Cannot open from this side\"); tried in the game: the key opens it from inside the tunnel only, from the rear grace the shut door stops the player",
    },
    // The same: its button's point lies on the sewers' side.
    Rule {
        id: 11001554,
        kind: GateKind::OneWay,
        flags: &[11008554],
        item: None,
        lever: None,
        says: "",
        source: "m11_00_00_00: ObjAct 11003554 on AEG227_032_0500 (row 227032), named by no event; tried in the game: the key opens it from the foot of the well's ladder",
    },
    // Doors the file has as plain ones or not at all: their action names no
    // row (param -1), or their part did not resolve. Two more it has with the
    // wrong side. Where a door asks for effect 4150, the region that gives it
    // says the side.
    Rule {
        id: 11051560,
        kind: GateKind::OneWay,
        flags: &[11050560, 11058560],
        item: None,
        lever: None,
        says: "",
        source: "m11_05_00_00: common_func 90005511 (flag 11050560, door 11051560, ObjAct 11053560, row 227010, \"Cannot open from this side\"); common_func 90005512 gives the effect 4150 the door asks for in region 11052560 only",
    },
    Rule {
        id: 11051699,
        kind: GateKind::OneWay,
        flags: &[11058556],
        item: None,
        lever: None,
        says: "",
        source: "m11_05_00_00: ObjAct 11053550 (row 227030, \"Cannot open from this side\"), the burnt city's copy of 11001699; m11_00's event 11002604 sets its flag 11058556 too",
    },
    Rule {
        id: 32111550,
        kind: GateKind::OneWay,
        flags: &[32110560, 32118560],
        item: None,
        lever: None,
        says: "",
        source: "m32_11_00_00: ObjAct 32113560 (row 257013, \"Cannot open from this side\"); common_func 90005512 gives the effect 4150 the door asks for in region 32112550 only, on the boss's side",
    },
    Rule {
        id: 1051361560,
        kind: GateKind::OneWay,
        flags: &[1051360560, 1051368560],
        item: None,
        lever: None,
        says: "",
        source: "m60_51_36_00: ObjAct 1051363560 (row 99020, \"Cannot open from this side\"); common_func 90005512 gives the effect 4150 the door asks for in region 1051362560 only, on the west side",
    },
    Rule {
        id: 1049381560,
        kind: GateKind::OneWay,
        flags: &[1049380560, 1049388560],
        item: None,
        lever: None,
        says: "",
        source: "m60_49_38_00: ObjAct 1049383560 (row 99020, \"Cannot open from this side\"); common_func 90005512 gives the effect 4150 the door asks for in region 1049382560 only",
    },
    Rule {
        id: 30101540,
        kind: GateKind::OneWay,
        flags: &[30100540, 30108540],
        item: None,
        lever: None,
        says: "",
        source: "m30_10_00_00: ObjAct 30103540 on AEG027_041_0500 (param -1, so the model's row 27041); event 30100100 names that row and sets 30100540",
    },
    Rule {
        id: 30171540,
        kind: GateKind::Event,
        flags: &[30170540],
        item: None,
        lever: None,
        says: "Kill the enemy 11 m west of this door.",
        source: "m30_17_00_00: common_func 90005652 (flag 30170540, door 30171540) waits on 30170400, which event 30172600 sets when character 30170400 is dead",
    },
    Rule {
        id: 1048571350,
        kind: GateKind::Event,
        flags: &[1048570350],
        item: None,
        lever: None,
        says: "Light the four flames in the evergaol here.",
        source: "m60_48_57_00: event 1048572350 waits on 1048570370 to 373, each set by event 1048572370 at a button \"Light flame\"; message 30023 \"Held shut by a seal\"",
    },
    Rule {
        id: 1052571210,
        kind: GateKind::Event,
        flags: &[1052570210],
        item: None,
        lever: None,
        says: "Opens once you are on the tower's balcony.",
        source: "m60_52_57_00: event 1052572210 sets 1052570210 once the player stands in region 1052572210; message 20200 \"You must solve the puzzle to enter\"",
    },
    Rule {
        id: 1051561500,
        kind: GateKind::Event,
        flags: &[1051569206],
        item: Some(JELLYFISH_ASHES),
        lever: None,
        says: "Summon Spirit Jellyfish Ashes by the jellyfish.",
        source: "m60_51_56_00: event 1051562500 waits on 1051569206; event 1051563701 sets it once a summoned spirit (35000) with effects 14201 and 297000 is within 7 m of the jellyfish 1051560700: BuddyParam 23600000 (goods 236000) summons NpcParam 141800000, which has both. The ashes: talk t320006000 (Roderika) gives item lot 101900. Guides: the cellar of the Stargazers' Ruins, the ashes from Roderika at the Stormhill Shack",
    },
    Rule {
        id: 1045331620,
        kind: GateKind::Event,
        flags: &[1045330205],
        item: None,
        lever: None,
        says: "Hit the three wise beasts around this tower.",
        source: "m60_45_33_00: event 1045332250 waits on 1045330200, 201 and 202, each set when that character is hit (1045332251)",
    },
    // The realm of shadow.
    Rule {
        id: 41021560,
        kind: GateKind::Key,
        flags: &[41028560],
        item: Some(2008005),
        lever: None,
        says: "Needs the Gaol Upper Level Key.",
        source: "m41_02_00_00: common_func 90005510 (flag 41028560, door 41021560), ObjActParam 449008 asks for goods 2008005",
    },
    Rule {
        id: 41021562,
        kind: GateKind::Key,
        flags: &[41028562],
        item: Some(2008006),
        lever: None,
        says: "Needs the Gaol Lower Level Key.",
        source: "m41_02_00_00: common_func 90005510 (flag 41028562, door 41021562), ObjActParam 1449008 asks for goods 2008006",
    },
    Rule {
        id: 41021564,
        kind: GateKind::Key,
        flags: &[41028564],
        item: Some(2008006),
        lever: None,
        says: "Needs the Gaol Lower Level Key.",
        source: "m41_02_00_00: common_func 90005510 (flag 41028564, door 41021564), ObjActParam 1449008 asks for goods 2008006",
    },
    Rule {
        id: 20001564,
        kind: GateKind::Key,
        flags: &[20008564],
        item: Some(2008013),
        lever: None,
        says: "Needs the Storeroom Key.",
        source: "m20_00_00_00: common_func 90005510 (flag 20008564, door 20001564), ObjActParam 1417014 asks for goods 2008013",
    },
    Rule {
        id: 21011540,
        kind: GateKind::OneWay,
        flags: &[21018540],
        item: None,
        lever: None,
        says: "",
        source: "m21_01_00_00: ObjAct 21013540 on AEG427_029 (param -1, so the model's row 427029, \"Cannot open from this side\"), flag 21018540",
    },
    Rule {
        id: 21011542,
        kind: GateKind::OneWay,
        flags: &[21018542],
        item: None,
        lever: None,
        says: "",
        source: "m21_01_00_00: ObjAct 21013542 on AEG427_031 (param -1, so the model's row 427031, \"Cannot open from this side\"), flag 21018542",
    },
    Rule {
        id: 21001540,
        kind: GateKind::OneWay,
        flags: &[21008540],
        item: None,
        lever: None,
        says: "",
        source: "m21_00_00_00: ObjAct 21003540 on AEG427_031 (param -1, so the model's row 427031, \"Cannot open from this side\"), flag 21008540",
    },
    Rule {
        id: 21001542,
        kind: GateKind::OneWay,
        flags: &[21008542],
        item: None,
        lever: None,
        says: "",
        source: "m21_00_00_00: ObjAct 21003542 on AEG427_030 (param -1, so the model's row 427030, \"Cannot open from this side\")",
    },
    Rule {
        id: 21001560,
        kind: GateKind::OneWay,
        flags: &[21000560, 21008560],
        item: None,
        lever: None,
        says: "",
        source: "m21_00_00_00: common_func 90005511 (flag 21000560, door 21001560, ObjAct 21003560, row 427027, \"Cannot open from this side\"); common_func 90005512 gives the effect 4150 the door asks for in region 21002560 only",
    },
    Rule {
        id: 21021560,
        kind: GateKind::OneWay,
        flags: &[21020560, 21028560],
        item: None,
        lever: None,
        says: "",
        source: "m21_02_00_00: common_func 90005511 (flag 21020560, door 21021560, ObjAct 21023560, row 427036, \"Cannot open from this side\")",
    },
    Rule {
        id: 20001562,
        kind: GateKind::Key,
        flags: &[20000562, 20008562],
        item: Some(2008004),
        lever: None,
        says: "Needs the Well Depths Key.",
        source: "m20_00_00_00: event 20002562 (flag 20008562, door 20001562), ObjActParam 417007 asks for goods 2008004",
    },
    Rule {
        id: 21001562,
        kind: GateKind::Key,
        flags: &[21008562],
        item: Some(2008036),
        lever: None,
        says: "Needs the Prayer Room Key.",
        source: "m21_00_00_00: common_func 90005510 (flag 21008562, door 21001562), ObjActParam 1427027 asks for goods 2008036",
    },
    Rule {
        id: 28001500,
        kind: GateKind::Lever,
        flags: &[28008500],
        item: None,
        lever: Some([5410.95, 6173.9, -548.0]),
        says: "",
        source: "m28_00_00_00: common_func 90005540 (flag 28008500, door 28001500, lever 28001501 with ObjAct 28003500)",
    },
    Rule {
        id: 28001502,
        kind: GateKind::Lever,
        flags: &[28008502],
        item: None,
        lever: Some([5531.98, 6242.16, -568.4]),
        says: "",
        source: "m28_00_00_00: common_func 90005540 (flag 28008502, door 28001502, lever 28001503 with ObjAct 28003502)",
    },
    Rule {
        id: 2047441500,
        kind: GateKind::Lever,
        flags: &[2047448500],
        item: None,
        lever: Some([5073.63, 5210.98, 360.0]),
        says: "",
        source: "m61_47_44_00: event 2047442500 (flag 2047448500, door 2047441500, lever 2047441501 with ObjAct 2047443500)",
    },
    Rule {
        id: 2047351500,
        kind: GateKind::Event,
        flags: &[2047350500, 4927],
        item: None,
        lever: None,
        says: "Sealed until a great rune breaks in the north.",
        source: "m61_47_35_00: event 2047351500 takes the barrier away at a touch once 4927 is on; event 2048462490 sets that in region 2048462490, 31 m from the grace Shadow Keep Main Gate, and common 4852 says \"Somewhere, a great rune has broken...\"",
    },
    Rule {
        id: 1049391650,
        kind: GateKind::Event,
        flags: &[1049390200],
        item: None,
        lever: None,
        says: SELLIA_SW,
        source: SELLIA_SOURCE,
    },
    Rule {
        id: 1050391650,
        kind: GateKind::Event,
        flags: &[1050390200],
        item: None,
        lever: None,
        says: SELLIA_SW,
        source: SELLIA_SOURCE,
    },
    Rule {
        id: 1050391651,
        kind: GateKind::Event,
        flags: &[1050390200],
        item: None,
        lever: None,
        says: SELLIA_SW,
        source: SELLIA_SOURCE,
    },
    Rule {
        id: 1049391651,
        kind: GateKind::Event,
        flags: &[1049390201],
        item: None,
        lever: None,
        says: SELLIA_N,
        source: SELLIA_SOURCE,
    },
    Rule {
        id: 1050391652,
        kind: GateKind::Event,
        flags: &[1050390201],
        item: None,
        lever: None,
        says: SELLIA_SE,
        source: SELLIA_SOURCE,
    },
    Rule {
        id: 1050561250,
        kind: GateKind::Event,
        flags: &[1050560250],
        item: None,
        lever: None,
        says: IMPS,
        source: IMPS_SOURCE,
    },
    Rule {
        id: 1050561251,
        kind: GateKind::Event,
        flags: &[1050560250],
        item: None,
        lever: None,
        says: IMPS,
        source: IMPS_SOURCE,
    },
    Rule {
        id: 1050561252,
        kind: GateKind::Event,
        flags: &[1050560250],
        item: None,
        lever: None,
        says: IMPS,
        source: IMPS_SOURCE,
    },
    Rule {
        id: 1047381540,
        kind: GateKind::Lever,
        flags: &[1047380540],
        item: None,
        lever: Some([4852.08, 6804.8, 174.74]),
        says: "",
        source: "m60_47_38_00: common_func 90005513 (flag 1047380540, gate 1047381540, lever 1047381541 with ObjAct 1047383541 and row 99026, \"Pull lever\")",
    },
    Rule {
        id: 35001504,
        kind: GateKind::Event,
        flags: &[400001, 35000504],
        item: None,
        lever: None,
        says: MORGOTT,
        source: MORGOTT_SOURCE,
    },
    Rule {
        id: 34141550,
        kind: GateKind::Event,
        flags: &[400001, 34140550],
        item: None,
        lever: None,
        says: MORGOTT,
        source: MORGOTT_SOURCE,
    },
    Rule {
        id: 35001500,
        kind: GateKind::Event,
        flags: &[35000500],
        item: None,
        lever: None,
        says: "Take off all your armour to open this door.",
        source: "m35_00_00_00 event 35002500: button 9640 at the door counts only while each armour slot holds the bare rows 10000, 10100, 10200 and 10300; it sets 35000500 and the ending's flag 108",
    },
    Rule {
        id: 1051361520,
        kind: GateKind::Event,
        flags: &[9411, 1051360230],
        item: None,
        lever: None,
        says: "Opens when this castle's festival begins.",
        source: "m60_51_36_00: event 1051362220 plays the door open at 9411, which common event 3040 sets when the festival begins; after it (9412) event 1051362230 opens it for good with 1051360230, once 1051360800 is on",
    },
    Rule {
        id: 1047381570,
        kind: GateKind::Seal,
        flags: &[1047380570],
        item: None,
        lever: None,
        says: "",
        source: "m60_47_38_00: common_func 90005620 (flag 1047380570, statue 1047381570); m31_21_00_00: 90005621 (the same flag, fog 31211578)",
    },
];

/// Raya Lucaria's two outer seals. Each is a button before a shut gate that
/// never opens: with the key in hand the game carries the player to the seal
/// at the other end (`links.json` has the four ways). So no walk leads
/// through, key or not, and the flag the plan 35 file took for "open" is on
/// only while the player is carried.
const SEALS: &[(u32, &str)] = &[
    (
        1035451611,
        "m60_35_45_00: AEG099_260_2000 at button 1035451600; event 1035452600 checks goods 8109 and carries the player to region 1035462610",
    ),
    (
        1036471601,
        "m60_36_47_00: AEG099_260_2000 at button 1036471600; event 1036472600 checks goods 8109 and carries the player to region 1035462611",
    ),
];
/// Academy Glintstone Key.
const ACADEMY_KEY: u32 = 8109;
/// Spirit Jellyfish Ashes; the upgraded ones count as these
/// ([`crate::ways::held_as`]).
const JELLYFISH_ASHES: u32 = 236000;

/// Where the player stands to press a warp's button, for buttons whose
/// nearest floor lies behind the barrier: the button's asset, and a place
/// 2.5 m before it.
const BUTTONS: &[(u32, Point)] = &[(1036471600, [2096.61, 4353.63, 321.38])];

/// Boss fog nobody ever meets: the event that would show it is started
/// nowhere (it is for each of the 156 fogs with a boss), and no character
/// with the boss's number stands in the map. The way is free.
const NO_BOSS: &[u32] = &[34101800, 34151800, 1041331800, 20011850];

/// Sellia's five barriers. A flame on a tower's top takes away its own ones
/// only: the south-west tower three, the other two one each.
const SELLIA_SW: &str = "Light the flame on the south-west tower.";
const SELLIA_N: &str = "Light the flame on the north tower.";
const SELLIA_SE: &str = "Light the flame on the south-east tower.";
const SELLIA_SOURCE: &str = "m60_49_39_00 and m60_50_39_00: button 9520 at the flame 1049391600 (event 1049392303) sets 1049390200 and 1050390200, at 1049391601 (1049392302) 1049390201, at 1050391600 (1050392303) 1050390201; events 1049392300, 1049392301, 1050392300 and 1050392301 take each barrier away at its flag; message 30000 \"A seal was broken in town somewhere\"";

/// Albinauric Rise: one seal on its three doorways.
const IMPS: &str = "Make the two imps at this tower fight.";
const IMPS_SOURCE: &str = "m60_50_56_00 event 1050562250: imp 1050560250 or 1050560251, or a summoned spirit (35000), dies with effect 17170 or 17171 on it; that sets 1050560250 and takes the group 1050566250 away, message 20210. How: guides (Fextralife, Shacknews): Fanged Imp Ashes or a Bewitching Branch";

const MORGOTT: &str = "Sealed until you hold the Rold Medallion.";
const MORGOTT_SOURCE: &str = "events 35002504 (m35_00_00_00) and 34142550 (m34_14_00_00): the seal goes at flag 400001, message 20005 \"Sealed by Morgott the Grace-Given\"; 400001 is the flag of item lot 100010, goods 8107, given in talk t000003000";

const SELUVIS: &str = "Serve the witch, then meet her three followers.";
const SELUVIS_SOURCE: &str = "m60_34_50_00: 900055278 (flag 1034500739), set by event 1034500733 on 1034509416: talk t106016000 (Ranni) sets it with line 106140000 \"I shall soon enter my slumber\", or the event itself after talks t216016000 (Blaidd), t307306000 (Seluvis) and t224206000 (Iji)";

/// The same with the names of people and places, for a player who does not
/// play spoiler-free.
pub(crate) fn named(id: u32) -> Option<&'static str> {
    Some(match id {
        10001540 => "Stormveil Castle: locked until Godrick the Grafted is beaten.",
        1034501739 | 1034501701 | 1034501702 => {
            "Seluvis's Rise: serve Ranni in Ranni's Rise, then talk to Blaidd, Iji and Seluvis below it."
        }
        1034511739 => "Renna's Rise: give Ranni the Fingerslayer Blade.",
        1035471210 => "Testu's Rise: hit the three wise beasts around the tower.",
        1033401610 => "Chelona's Rise: hit the three great wise beasts in this area.",
        1035451611 | 1036471601 => "Raya Lucaria's seal: needs an Academy Glintstone Key.",
        1049391650 | 1050391650 | 1050391651 => {
            "Sellia, Town of Sorcery: light the blue flame on top of the south-west tower."
        }
        1049391651 => "Sellia, Town of Sorcery: light the blue flame on top of the north tower.",
        1050391652 => {
            "Sellia, Town of Sorcery: light the blue flame on top of the south-east tower."
        }
        1050561250..=1050561252 => {
            "Albinauric Rise: make its two imps fight, with the Fanged Imp Ashes or a Bewitching Branch."
        }
        1051561500 => {
            "Stargazers' Ruins: summon the Spirit Jellyfish Ashes beside the jellyfish. Roderika gives them at the Stormhill Shack."
        }
        TREE_SEAL | TREE_FLOORS => {
            "The way to Enir-Ilim: burn the sealing tree in the Ancient Ruins of Rauh with Messmer's Kindling."
        }
        35001504 | 34141550 => {
            "Sealed by Morgott: beat him in Leyndell. The seal goes when you get the Rold Medallion."
        }
        35001500 => {
            "Frenzied Flame Proscription: take off all your armour. Beware: opening the door binds you to the Frenzied Flame."
        }
        1051361520 => "Redmane Castle: opens when the Radahn Festival begins.",
        1051361562 | 1051361564 | 1051361566 | 1051361568 => {
            "Redmane Castle: locked during the Radahn Festival. Beat Radahn, then talk to Jerren in the chapel."
        }
        11101560 => {
            "Table of Lost Grace: opens once you touch a grace on the Altus Plateau or Mt. Gelmir."
        }
        MIRAGE_RISE => "Mirage Rise: touch the three phantom crests around it.",
        2047351500 => "Miquella's seal: go to Shadow Keep's main gate, where a great rune breaks.",
        TURNED_HALL | STATUE_PEDESTAL => {
            "Carian Study Hall: put the Carian Inverted Statue on the pedestal. Ranni gives it for the Fingerslayer Blade."
        }
        1039481610 => {
            "Converted Fringe Tower: use the Erudition gesture with a glintstone crown on."
        }
        _ => return None,
    })
}

/// What a doorway does with the links through it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Way {
    /// They are the gate's too, beside those it has.
    Also,
    /// They are the gate's only ones: the file bound others, beside an imp
    /// statue (the fog stands elsewhere) or along a wall instead of through
    /// it.
    Only,
    /// The same, but not the drops from a roof above: they land before it.
    Walk,
    /// As [`Way::Only`], and where the network has no link through in a direction it
    /// gets one: its floor was cut against the closed door.
    Join,
    /// Nothing opens it: no way through.
    Never,
}

#[derive(Clone, Copy)]
pub(super) struct Doorway {
    pub(super) gate: u32,
    /// The middle of its foot, on the map.
    pub(super) at: Point,
    /// Degrees; the way through runs along (sin, -cos) on the map.
    pub(super) yaw: f32,
    /// Half its width in metres.
    pub(super) half: f32,
    pub(super) way: Way,
}

/// A hidden wall that lies flat: false floor over the stair of a cellar
/// (model AEG004_983). The file bound the links across its yaw, on the
/// ground beside it; the way through goes down.
pub(super) struct Lid {
    pub(super) gate: u32,
    /// Its middle, at the height of its upper face.
    pub(super) at: Point,
    yaw: f32,
    /// Half its size along and across the yaw's direction.
    half: [f32; 2],
}

/// All five of the three maps, measured from their faces.
const LIDS: &[Lid] = &[
    lid(1034421650, [1688.75, 5758.4, 403.92], 66.5),
    lid(1034481611, [1726.13, 4112.46, 264.47], 25.0),
    lid(1034501620, [1680.08, 3623.84, 456.41], 95.25),
    lid(1035411612, [1886.12, 5915.17, 351.97], 130.0),
    lid(1035411611, [2038.17, 5927.46, 340.01], 40.0),
];

/// How far under a lid's face a step passes it, and how far beside it.
const LID_M: f32 = 0.3;
const HIT_FLOOR: &str = "Hit the floor here to open the way.";

const fn lid(gate: u32, at: Point, yaw: f32) -> Lid {
    Lid {
        gate,
        at,
        yaw,
        half: [1.5, 2.71],
    }
}

impl Lid {
    /// Whether the link from `p` to `q` goes down or up through it.
    pub(super) fn binds(&self, p: &Point, q: &Point) -> bool {
        let level = self.at[2] - LID_M;
        if (p[2] >= level) == (q[2] >= level) {
            return false;
        }
        let t = (p[2] - level) / (p[2] - q[2]);
        let d = [0, 1].map(|i| p[i] + (q[i] - p[i]) * t - self.at[i]);
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        (d[0] * cos + d[1] * sin).abs() <= self.half[0] + LID_M
            && (d[1] * cos - d[0] * sin).abs() <= self.half[1] + LID_M
    }
}

const fn door(gate: u32, at: Point, yaw: f32, half: f32, way: Way) -> Doorway {
    Doorway {
        gate,
        at,
        yaw,
        half,
        way,
    }
}

const DOORWAYS: &[Doorway] = &[
    // The Carian Study Hall's door to the Liurnia Tower Bridge. The piece in
    // it (AEG022_202_2000) stands in both states of the hall, without an id,
    // an action or a script: the player only comes out here, set down in
    // front of it by the door at the foot of the turned hall (34111160).
    door(0, [2951.6, 5203.7, 399.5], 80.0, 3.0, Way::Never),
    // The fog of imp seals (common_func 90005621: flag, fog).
    door(10001570, [3096.66, 6692.75, 340.9], 63.9, 3.0, Way::Only),
    door(10001570, [3082.21, 6682.93, 337.73], 154.69, 3.0, Way::Only),
    door(10001575, [3137.66, 6746.06, 326.08], 154.52, 3.0, Way::Only),
    door(10001575, [3121.81, 6715.15, 329.89], -26.82, 3.0, Way::Only),
    door(11101570, [2877.72, 7608.46, 53.55], 62.12, 3.0, Way::Only),
    door(11101575, [2878.07, 7616.89, 53.55], -27.78, 3.0, Way::Only),
    door(16001565, [2182.49, 2869.41, 1025.01], 89.92, 3.0, Way::Join),
    door(30051575, [2816.26, 4131.27, 406.51], -90.14, 3.0, Way::Only),
    door(30081575, [3220.16, 3231.06, 801.63], 4.61, 3.0, Way::Only),
    door(
        1034451570,
        [1731.56, 4871.47, 237.75],
        -87.52,
        7.5,
        Way::Only,
    ),
    door(
        1037541570,
        [2427.47, 2808.41, 801.5],
        142.44,
        7.5,
        Way::Only,
    ),
    door(
        1038531570,
        [2776.55, 3048.56, 730.31],
        106.87,
        3.0,
        Way::Only,
    ),
    door(16001575, [2013.84, 2987.14, 950.43], 111.86, 3.0, Way::Only),
    // On the stairs down to a cellar.
    door(
        1035411570,
        [1884.23, 5913.4, 345.98],
        130.58,
        3.0,
        Way::Only,
    ),
    door(30061570, [2897.15, 6061.22, 198.44], 86.22, 3.0, Way::Only),
    door(30071570, [2579.25, 3108.9, 775.82], 92.52, 3.0, Way::Only),
    // Two fogs with an event of their own: 18002569 (fog 18001573) and
    // 30082564 (fog 30081568, 15 m high, its foot 12 m under the floor).
    door(18001570, [3741.01, 7380.09, 30.01], 153.54, 7.5, Way::Only),
    door(30081565, [3348.56, 3249.86, 776.8], 9.83, 4.0, Way::Only),
    // The same outside Liurnia.
    door(13001570, [5241.08, 2482.35, 1168.08], 14.41, 3.0, Way::Only),
    door(15001570, [5710.57, 920.69, 853.74], 29.97, 3.0, Way::Only),
    door(15001575, [5722.96, 935.52, 820.83], -149.08, 3.0, Way::Only),
    door(30001570, [3872.42, 8001.7, 56.22], 0.82, 3.0, Way::Only),
    door(30101570, [4547.89, 3378.6, 834.53], -1.74, 3.0, Way::Only),
    door(30171560, [5623.69, 2820.58, 1511.49], 89.7, 3.0, Way::Only),
    door(
        30171565,
        [5563.97, 2921.97, 1506.58],
        -177.86,
        3.0,
        Way::Only,
    ),
    door(
        1045391570,
        [4501.89, 6507.58, 89.63],
        -118.38,
        3.0,
        Way::Only,
    ),
    door(1047401570, [4887.29, 6355.55, 140.26], 0.67, 3.0, Way::Only),
    door(
        1050561570,
        [5703.33, 2135.64, 1255.94],
        -169.65,
        3.0,
        Way::Only,
    ),
    door(
        1053561570,
        [6489.07, 2060.46, 1626.4],
        -9.35,
        3.0,
        Way::Only,
    ),
    // No fog: this statue lets the door beside it be opened.
    door(1036511570, [2136.53, 3353.69, 653.6], 10.0, 1.25, Way::Only),
    // The gates of `RULES`.
    door(10001540, [3061.4, 6419.9, 354.7], -40.0, 3.0, Way::Only),
    door(
        11051800,
        [4502.03, 3694.74, 1152.48],
        -37.54,
        3.0,
        Way::Only,
    ),
    door(10011800, [2782.96, 6693.49, 323.09], -9.5, 2.5, Way::Only),
    door(10011801, [2794.71, 6646.94, 323.05], -99.0, 2.5, Way::Only),
    door(10011540, [2801.04, 6780.09, 340.68], 60.3, 1.25, Way::Only),
    door(30091540, [2297.25, 2965.45, 666.2], 174.5, 1.25, Way::Join),
    door(32071560, [4716.88, 6406.06, 90.8], 70.0, 1.25, Way::Only),
    door(11001554, [4254.86, 3473.44, 1013.97], 225.0, 1.5, Way::Only),
    door(30081540, [3427.4, 3172.76, 762.66], -84.0, 1.25, Way::Only),
    door(30071542, [2641.04, 3120.94, 765.69], 180.0, 1.05, Way::Only),
    door(
        1034501739,
        [1733.95, 3794.25, 416.48],
        15.23,
        2.0,
        Way::Only,
    ),
    door(
        1034501701,
        [1730.44, 3806.93, 428.6],
        -164.77,
        2.0,
        Way::Only,
    ),
    door(1034501702, [1733.21, 3796.98, 438.0], 15.03, 2.0, Way::Only),
    door(
        1034511739,
        [1762.64, 3519.64, 457.95],
        120.0,
        2.0,
        Way::Only,
    ),
    door(
        1035471210,
        [1825.91, 4406.92, 259.61],
        -105.92,
        2.0,
        Way::Join,
    ),
    door(1033401610, [1410.0, 6238.76, 239.74], 35.0, 2.0, Way::Join),
    // `SEALS`.
    door(1035451611, [2030.69, 5029.53, 271.15], 0.0, 7.0, Way::Only),
    door(
        1036471601,
        [2095.33, 4355.84, 321.33],
        -147.0,
        7.0,
        Way::Only,
    ),
    door(
        1039481610,
        [2923.81, 4178.98, 466.25],
        -35.53,
        2.0,
        Way::Join,
    ),
    // Hidden walls. The model of 1034501621 is wide along its local z, so
    // the file took its links along the wall for the ones through it.
    door(1034501621, [1661.61, 3658.61, 444.15], 5.34, 3.3, Way::Only),
    door(1034481610, [1706.17, 4048.38, 271.65], 25.0, 3.5, Way::Also),
    door(14001610, [1900.13, 5015.77, 421.07], -4.0, 1.4, Way::Also),
    door(14001611, [1971.68, 4999.12, 405.44], 86.0, 1.4, Way::Also),
    door(14001612, [1765.55, 4888.74, 372.58], -95.0, 3.05, Way::Also),
    door(30051570, [2736.38, 4207.27, 411.62], -90.0, 2.3, Way::Also),
    // Gates with a rule: they never stand in the way.
    door(11001544, [4204.88, 3566.49, 1054.88], -30.0, 2.9, Way::Also),
    door(31211604, [4949.3, 6616.7, 58.1], 45.0, 1.3, Way::Also),
    // Doors that open from one side, and the manor's key door.
    door(10001566, [3135.47, 6716.04, 349.13], 153.65, 0.7, Way::Also),
    door(16001542, [2129.79, 2955.01, 969.68], -35.0, 2.0, Way::Also),
    door(
        16001546,
        [2060.53, 3032.73, 935.29],
        -110.95,
        2.0,
        Way::Also,
    ),
    door(16001548, [2199.55, 2869.97, 1017.97], -90.0, 1.8, Way::Also),
    door(16001552, [2207.32, 2895.85, 983.0], 146.0, 1.8, Way::Also),
    door(16001556, [2205.97, 2870.56, 983.94], -124.0, 1.8, Way::Also),
    // The manor's hidden walls, and two walls that look like them and never
    // open: event 16002625 makes 16001625 and 16001626 (the painting) proof
    // against every hit, and no event waits for one.
    door(16001622, [2202.89, 2883.83, 983.0], -34.0, 1.3, Way::Join),
    door(16001624, [2220.78, 2910.39, 983.0], 146.0, 1.3, Way::Join),
    door(0, [2187.62, 2895.94, 983.0], -124.0, 1.3, Way::Never),
    door(0, [2200.79, 2923.86, 983.0], 146.0, 1.3, Way::Never),
    // Hidden walls of `RULES`, as wide as their faces. The foot of the second
    // is set 2.3 m lower: a floor passes over it.
    door(30181570, [5756.98, 2730.28, 1392.7], 90.0, 2.3, Way::Only),
    door(30151571, [5308.43, 7147.02, 32.0], 40.0, 2.3, Way::Only),
    door(31191604, [2578.0, 3308.2, 631.0], -33.6, 2.5, Way::Only),
    door(1033433600, [1397.38, 5528.08, 223.8], 90.0, 1.25, Way::Also),
    door(
        1039411540,
        [3020.59, 5946.17, 239.6],
        -95.0,
        1.25,
        Way::Also,
    ),
    // Outside Liurnia.
    door(
        30101540,
        [4378.36, 3210.84, 781.83],
        176.62,
        1.25,
        Way::Only,
    ),
    door(30171540, [5646.65, 2980.0, 1472.1], -91.41, 1.25, Way::Only),
    door(
        1048571350,
        [5339.33, 1857.51, 1310.61],
        -154.31,
        2.0,
        Way::Only,
    ),
    door(
        1052571210,
        [6381.5, 1982.44, 1680.98],
        96.74,
        2.0,
        Way::Only,
    ),
    door(
        1051561500,
        [6028.2, 2117.24, 1648.44],
        67.11,
        2.0,
        Way::Only,
    ),
    door(1045331620, [4413.79, 8115.26, 94.74], 0.0, 2.0, Way::Only),
    // Albinauric Rise: at the ground and on two balconies.
    door(
        1050561250,
        [5646.46, 2262.27, 1326.89],
        -110.2,
        2.0,
        Way::Only,
    ),
    door(
        1050561251,
        [5658.87, 2257.79, 1338.82],
        70.0,
        2.0,
        Way::Only,
    ),
    door(
        1050561252,
        [5649.14, 2261.27, 1348.22],
        -110.2,
        2.0,
        Way::Only,
    ),
    // Fort Gael's gate.
    door(
        1047381540,
        [4854.39, 6802.81, 161.76],
        -45.0,
        1.7,
        Way::Only,
    ),
    // Gaol Cave: the fog inside the seal at Fort Gael's foot. The one beside
    // the statue (1047381573) has no link through it.
    door(1047381570, [4806.83, 6737.71, 7.79], 55.81, 3.0, Way::Only),
    // Known, with a link beside it that had no gate.
    door(32111550, [5042.03, 2377.8, 1210.8], 0.0, 1.2, Way::Only),
    door(11051560, [4433.14, 3403.75, 1088.49], -50.0, 0.8, Way::Only),
    door(11051699, [4152.04, 3723.32, 1116.05], 9.24, 3.4, Way::Only),
    door(
        1049381560,
        [5558.27, 6732.95, 146.25],
        155.0,
        0.7,
        Way::Only,
    ),
    door(1051361560, [6044.3, 7435.78, 91.95], -90.0, 1.0, Way::Only),
    // Sellia, Town of Sorcery. Three barriers stand at the porch of a house,
    // where the street's nodes touch them: their lines lie 0.6 m inside.
    door(1049391650, [5620.2, 6550.29, 78.7], -80.0, 2.0, Way::Walk),
    door(1050391650, [5683.49, 6562.64, 83.17], 100.0, 2.0, Way::Walk),
    door(1050391651, [5637.32, 6578.85, 78.7], -80.0, 2.0, Way::Walk),
    door(1049391651, [5600.45, 6478.4, 83.5], 180.0, 2.0, Way::Only),
    door(1050391652, [5645.48, 6501.38, 92.78], 180.0, 2.0, Way::Only),
    // Morgott's two seals: behind the cathedral's altar under Leyndell, and
    // in the Divine Tower of East Altus.
    door(35001504, [4611.35, 3385.05, 783.22], 151.88, 7.5, Way::Only),
    door(34141550, [4706.51, 3520.56, 1112.02], 90.97, 7.5, Way::Only),
    door(35001500, [4660.34, 3372.83, 678.97], 60.0, 3.0, Way::Only),
    // The sewers' gate with the lever 35001531: known, a link beside it was
    // free.
    door(35001530, [4312.48, 3545.96, 988.97], 45.0, 4.0, Way::Also),
    // Redmane Castle: the door between the plaza and the chapel, and the
    // boss's fog at the plaza's other end.
    door(
        1051361520,
        [6067.91, 7189.68, 100.47],
        -30.0,
        1.5,
        Way::Only,
    ),
    door(1051361800, [6097.37, 7309.37, 91.76], 0.0, 4.0, Way::Also),
    door(11101560, [2867.86, 7570.15, 63.54], -120.0, 1.0, Way::Only),
    door(11101750, [2842.87, 7581.11, 64.62], 150.0, 1.0, Way::Only),
    // The four doors its festival locks, as the one beside them (1051361560).
    door(1051361562, [6033.56, 7316.06, 90.73], -45.0, 1.0, Way::Only),
    door(1051361564, [6010.12, 7345.65, 87.5], -45.0, 1.0, Way::Only),
    door(
        1051361566,
        [6021.75, 7378.25, 85.75],
        -180.0,
        1.0,
        Way::Only,
    ),
    door(1051361568, [6104.0, 7408.0, 93.99], 135.0, 1.0, Way::Only),
    // Boss fogs and a door the old network's few scattered links gave no
    // line for (place and rotation from the layouts).
    door(1052401800, [6309.84, 6157.34, 5.06], 180.0, 3.0, Way::Also),
    door(32051800, [3512.05, 3216.88, 777.8], 180.0, 3.0, Way::Also),
    door(32051540, [3512.11, 3217.22, 778.15], 180.0, 2.0, Way::Also),
    door(32071800, [4722.52, 6396.82, 90.76], -19.77, 3.0, Way::Also),
    door(11001931, [4200.18, 3598.47, 1055.0], -26.87, 3.0, Way::Also),
    door(11001932, [4230.4, 3610.6, 1055.0], 140.96, 3.0, Way::Only),
    door(31121800, [5734.46, 2080.21, 1194.25], 18.6, 3.0, Way::Also),
    // The Fire Giant's two fogs and the one of a dark room in Stormveil.
    door(
        1052531800,
        [6291.13, 2960.15, 1809.44],
        // Turned round: the fight's region lies behind the asset's front.
        -47.57,
        4.0,
        Way::Also,
    ),
    door(
        1052531801,
        [6252.59, 3035.89, 1819.29],
        -85.05,
        3.0,
        Way::Also,
    ),
    door(10001710, [3098.47, 6741.17, 340.6], -117.07, 3.0, Way::Also),
    // Volcano Manor, 16001558: message 4080, "The door is shut tight". Its
    // row asks for an effect nothing in the manor gives; no script names it.
    door(0, [2211.26, 2901.69, 983.0], -34.0, 1.8, Way::Never),
];

const UNDERGROUND: &[Doorway] = &[
    // Siofra River: one seal, two pieces of fog (event 12012569).
    door(12011570, [2281.74, 4412.78, 138.96], -94.93, 7.5, Way::Only),
    door(12011570, [2315.31, 4409.97, 139.1], 85.09, 7.5, Way::Only),
    // Event 12022568. The third seal, 12021570, closes no way: it starts the
    // lift of Deep Siofra Well, which says so itself.
    door(12021575, [4904.18, 6855.38, -228.8], -59.11, 7.5, Way::Only),
];

/// A door without an entity id has its flag's number here
/// ([`Graph::bind_doors`]). Where a door's button lies on the back of its
/// model, the yaw is turned round.
const DLC: &[Doorway] = &[
    // The fog before the Scadutree Avatar, let in from the grace before it.
    door(
        2050481800,
        [5683.02, 4206.82, 190.49],
        -158.61,
        3.0,
        Way::Also,
    ),
    // The shadow behind the Theatre of the Divine Beast and another patch of
    // it lower down in Belurat: pieces of group 20006660, gone once the
    // sealing tree is burnt.
    door(
        TREE_SEAL,
        [4291.97, 5194.54, 627.02],
        120.28,
        6.0,
        Way::Only,
    ),
    door(TREE_SEAL, [4201.9, 5463.5, 455.8], 196.6, 2.0, Way::Only),
    door(41021560, [4870.3, 6317.92, 61.16], 9.56, 1.9, Way::Only),
    door(41021562, [4870.11, 6251.96, 41.31], 99.56, 1.9, Way::Only),
    door(41021564, [4951.2, 6270.95, 46.26], 9.56, 1.9, Way::Only),
    door(20001564, [4309.05, 5476.86, 493.07], -65.0, 1.05, Way::Only),
    door(21011540, [5430.1, 4302.72, 769.0], 120.0, 3.3, Way::Only),
    // The frame's breakable piece counts with it: a step passes there.
    door(21011542, [5394.82, 4312.88, 782.75], 165.0, 2.6, Way::Only),
    // The boss's fog behind that door: once it is open, the way in leads
    // through the opening beside the fog's middle.
    door(21011800, [5394.7, 4311.3, 782.8], 165.0, 5.0, Way::Also),
    door(21001540, [5394.17, 4512.86, 588.0], 120.0, 2.3, Way::Only),
    door(28001500, [5383.91, 6148.81, -568.0], -83.0, 4.3, Way::Only),
    door(28001502, [5551.46, 6233.97, -568.5], 97.0, 2.2, Way::Only),
    door(2047441500, [5073.23, 5196.45, 359.8], -65.0, 2.4, Way::Only),
    door(
        2047351500,
        [5048.33, 7431.44, -108.47],
        95.33,
        7.5,
        Way::Only,
    ),
    door(20001562, [4230.94, 5446.12, 459.03], 120.0, 0.65, Way::Only),
    door(21001542, [5600.42, 4355.81, 461.0], -150.0, 1.4, Way::Only),
    door(21011576, [5576.7, 4293.9, 584.5], 120.0, 2.2, Way::Only),
    // A hidden wall of `RULES`.
    door(21001570, [5475.6, 4502.8, 568.0], -150.0, 1.65, Way::Only),
    door(21001560, [5337.98, 4406.37, 610.5], 30.0, 0.7, Way::Only),
    door(21001562, [5592.6, 4445.35, 473.0], -150.0, 0.7, Way::Only),
    door(21021560, [5277.46, 4371.42, 563.0], 80.0, 0.7, Way::Only),
    // Known doors with a link beside them.
    door(20001540, [4238.59, 5403.7, 476.62], 25.0, 3.6, Way::Also),
    door(20001542, [4308.72, 5570.92, 437.69], 135.0, 5.0, Way::Also),
    door(20001546, [4341.25, 5310.06, 570.32], -71.0, 5.0, Way::Also),
    door(20001560, [4203.7, 5394.28, 476.62], 115.0, 1.05, Way::Also),
    door(20011540, [4071.52, 5155.89, 710.77], -68.0, 3.6, Way::Also),
    door(43011540, [5287.28, 6023.69, 94.0], -8.0, 1.6, Way::Also),
    door(
        2046471540,
        [4646.29, 4394.67, 616.0],
        -137.5,
        3.5,
        Way::Also,
    ),
    door(28008540, [5472.01, 6127.9, -571.0], 7.0, 2.05, Way::Also),
    door(2047448540, [5083.88, 5335.87, 386.0], -5.0, 3.4, Way::Also),
    door(
        2047418540,
        [4936.85, 5985.91, 329.68],
        180.0,
        1.15,
        Way::Also,
    ),
];

pub(super) fn lids(map: MapName) -> &'static [Lid] {
    match map {
        MapName::Overworld => LIDS,
        _ => &[],
    }
}

pub(super) fn doorways(map: MapName) -> &'static [Doorway] {
    match map {
        MapName::Overworld => DOORWAYS,
        MapName::Underground => UNDERGROUND,
        MapName::Dlc => DLC,
    }
}

/// Imp seals no link goes through: they open an evergaol, which no one walks
/// into, and the ground beside the statue is open.
const OPENS_EVERGAOL: &[u32] = &[1039501570, 1042331570];

/// Barriers with a house behind them in which the network has no floor: no
/// link goes through yet. With a floor there the gate is bound by itself.
#[cfg(test)]
const NO_FLOOR_YET: &[u32] = &[1050391650, 1050391651];

/// Doors the network has ground on one side of: in the burnt capital a step
/// leads off this one's threshold and lands 13 m lower. It is the gate's, but
/// passes under the doorway.
#[cfg(test)]
const NO_LEVEL_STEP: &[u32] = &[11051560];

/// Levers the file took for doors that open from one side, since their row
/// says "Cannot open from this side" too: the ground beside a lever is free.
/// By their row's button (8301, 8401, 8403): eleven of the spiked ceilings
/// and two more of lifts (common_func 90005500), four in the forges (events
/// 42002630, 42022600, 42032630 to 42032632), and those of the doors
/// 28001500, 28001502 and 2047441500, which have a rule here.
const LEVERS: &[u32] = &[
    40001511, 40001512, 40001516, 40001517, 40001521, 40001522, 40011512, 40011516, 40011517,
    40011521, 40011522, 2048441511, 2048441512, 42001631, 42021600, 42031631, 42031632, 28001501,
    28001503, 2047441501,
];

/// The count's chair in the Cathedral of Manus Metyr and the two fogs beside
/// it. The chair opens a way down that the network does not have, its floor
/// is free. The fogs stand only while 2051452424 is on, in the fight the
/// player starts at the chair (events 2051450706 and 2051452844).
const CHAIR: &[u32] = &[2051451500, 2051451800, 2051451801];

/// Pieces in another gate's doorway: the mark on the door 35001500 has the
/// door's own flag, and 1051361690 is a fog that stands only during the
/// festival (event 1051362220), where the boss's fog 1051361800 stands. The
/// file has it without a flag, so it never opened.
const DOUBLES: &[u32] = &[35001501, 1051361690];

/// The two seals at the Main Academy Gate stand in the open and stop nobody
/// (the outer two are in [`SEALS`]). Their model AEG099_261 has no collision
/// file; event 1035462600 only turns the player towards them before it
/// carries a key holder off; and nothing else stands in the gap, 12 m wide,
/// where a wall fills each of the outer gates.
const INNER_SEALS: &[u32] = &[1035461602, 1035461603];

/// A chest with a key of its own (row 199630, goods 8199), not a door.
const CHESTS: &[u32] = &[14001606];

/// The door of the walking mausoleum in Deeproot Depths. No step leads in, and
/// the ground beside it is open.
const MAUSOLEUM: &[u32] = &[12031410];

/// Gates that keep no link.
pub(super) fn free(id: u32) -> bool {
    [
        OPENS_EVERGAOL,
        NO_BOSS,
        LEVERS,
        CHAIR,
        DOUBLES,
        INNER_SEALS,
        CHESTS,
        MAUSOLEUM,
    ]
    .iter()
    .any(|l| l.contains(&id))
}

/// How far beside the doorway a link still goes through it (a body's
/// width), and how far below and above its foot: links cross a sill or the
/// lip of a stair, and fog stands in the ground.
const SIDE_M: f32 = 0.5;
const BELOW_M: f32 = 2.0;
const ABOVE_M: f32 = 5.5;
/// Links longer than this are not looked for at a doorway.
const REACH_M: f32 = 40.0;
/// From how far off a doorway a new link starts, and how high its ends may
/// lie over or under the foot.
const JOIN_M: f32 = 9.0;
const JOIN_UP_M: f32 = 1.5;

impl Doorway {
    fn across(&self) -> [f32; 2] {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        [sin, -cos]
    }

    /// How far before the doorway `p` lies (behind: negative), and how far
    /// to the side.
    fn from(&self, p: &Point) -> [f32; 2] {
        let n = self.across();
        let d = [p[0] - self.at[0], p[1] - self.at[1]];
        [d[0] * n[0] + d[1] * n[1], d[1] * n[0] - d[0] * n[1]]
    }

    fn crossed(&self, p: &Point, q: &Point) -> bool {
        let ([dp, sp], [dq, sq]) = (self.from(p), self.from(q));
        if (dp < 0.0) == (dq < 0.0) {
            return false;
        }
        let t = dp / (dp - dq);
        let up = p[2] + (q[2] - p[2]) * t - self.at[2];
        (sp + (sq - sp) * t).abs() <= self.half + SIDE_M && (-BELOW_M..=ABOVE_M).contains(&up)
    }

    /// Whether `p` lies before the doorway, on the side its yaw faces.
    pub(super) fn before(&self, p: &Point) -> bool {
        self.from(p)[0] >= 0.0
    }

    /// Whether the link from `p` to `q` is the gate's.
    pub(super) fn binds(&self, p: &Point, q: &Point) -> bool {
        self.crossed(p, q) && (self.way != Way::Walk || (p[2] - q[2]).abs() <= dist2(p, q))
    }

    /// The nearest nodes on both sides that a level link can join.
    pub(super) fn sides(&self, nodes: &[(u32, Point)]) -> Option<[(u32, Point); 2]> {
        let nearest = |before: bool| {
            nodes
                .iter()
                .filter(|(_, p)| {
                    let [d, side] = self.from(p);
                    (d >= 0.0) == before
                        && side.abs() <= self.half
                        && (p[2] - self.at[2]).abs() <= JOIN_UP_M
                })
                .map(|&(n, p)| (dist2(&p, &self.at), n, p))
                .filter(|&(d, ..)| d <= JOIN_M)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, n, p)| (n, p))
        };
        Some([nearest(true)?, nearest(false)?])
    }
}

/// Links by the gate they belong to.
pub(super) type Bound = Vec<(u32, Links)>;

impl Graph {
    /// Whether no link may lead from `p` to `q` here: through a doorway that
    /// is none, or between the two states of the Study Hall.
    #[cfg(test)]
    pub(super) fn never_links(&self, p: Point, q: Point) -> bool {
        let shut = |d: &&Doorway| d.way == Way::Never && d.crossed(&p, &q);
        let halls = self.map == MapName::Overworld;
        doorways(self.map).iter().any(|d| shut(&d))
            || halls && matches!((hall_turned(&p), hall_turned(&q)), (Some(p), Some(q)) if p != q)
    }

    /// Finds the links through the doorways, in the graph and among the
    /// ones about to come in, and adds or takes out what is wrong there.
    pub(super) fn find_doors(
        &self,
        blocked: &mut HashSet<(u32, u32)>,
        steps: &mut Links,
        new: &mut NewLinks,
    ) -> Bound {
        let doorways = doorways(self.map);
        let mut near = vec![false; self.node_count()];
        let places = doorways.iter().map(|d| d.at);
        for at in places.chain(lids(self.map).iter().map(|l| l.at)) {
            for n in self.index.near(at[0], at[1], REACH_M) {
                near[n as usize] = true;
            }
        }
        let here = |&(a, b): &(u32, u32)| near[a as usize] && near[b as usize];
        let mut links: Links = (0..near.len() as u32)
            .filter(|&a| near[a as usize])
            .flat_map(|a| self.edges(a).map(move |b| (a, b)))
            .filter(|e| here(e) && !blocked.contains(e))
            .collect();
        links.extend(steps.iter().filter(|e| here(e)));
        for &(a, b) in new.walks.iter().filter(|e| here(e)) {
            links.extend([(a, b), (b, a)]);
        }
        links.sort_unstable();
        links.dedup();
        let mut shut = HashSet::new();
        let mut out = Vec::new();
        for d in doorways {
            let mut through: Links = links
                .iter()
                .copied()
                .filter(|&(a, b)| d.binds(&self.position(a), &self.position(b)))
                .collect();
            if d.way == Way::Never {
                shut.extend(through);
                continue;
            }
            if d.way == Way::Join {
                let before = |n: u32| d.before(&self.position(n));
                let way = |from: bool| through.iter().any(|&(a, _)| before(a) == from);
                if !(way(true) && way(false)) {
                    let mut nodes: Vec<u32> = links.iter().flat_map(|&(a, b)| [a, b]).collect();
                    nodes.sort_unstable();
                    nodes.dedup();
                    let nodes: Vec<_> = nodes.iter().map(|&n| (n, self.position(n))).collect();
                    if let Some([(a, _), (b, _)]) = d.sides(&nodes) {
                        // A walk goes both ways: it takes the place of a
                        // link between the two that went one way.
                        let one = |&e: &(u32, u32)| e == (a, b) || e == (b, a);
                        steps.retain(|e| !one(e));
                        new.walks.retain(|e| !one(e));
                        blocked.extend([(a, b), (b, a)]);
                        new.walks.push((a, b));
                        through.extend([(a, b), (b, a)]);
                        through.sort_unstable();
                        through.dedup();
                    }
                }
            }
            out.push((d.gate, through));
        }
        for l in lids(self.map) {
            let through = |&(a, b): &(u32, u32)| l.binds(&self.position(a), &self.position(b));
            out.push((l.gate, links.iter().copied().filter(through).collect()));
        }
        if self.map == MapName::Overworld {
            let c = HALL_CENTRE;
            let mixed = |&(a, b): &(u32, u32)| between_halls(&self.position(a), &self.position(b));
            shut.extend(
                (self.index.near(c[0], c[1], HALL_NEAR_M))
                    .flat_map(|a| self.edges(a).map(move |b| (a, b)))
                    .chain(steps.iter().copied())
                    .chain(new.walks.iter().copied())
                    .filter(mixed),
            );
        }
        if !shut.is_empty() {
            let open = |&(a, b): &(u32, u32)| !shut.contains(&(a, b)) && !shut.contains(&(b, a));
            steps.retain(open);
            new.walks.retain(open);
            blocked.extend(shut);
        }
        out
    }

    /// Whether the doors here are the stock map's.
    pub(crate) fn stock_doors(&self) -> bool {
        self.stock_survey && self.map == MapName::Overworld
    }

    /// Puts the gates in and gives them their links.
    pub(super) fn bind_doors(&mut self, bound: Bound) {
        if !self.stock_survey {
            return;
        }
        let doorways = doorways(self.map);
        let table = Arc::make_mut(&mut self.gates);
        // Doors without an entity id stand in the file twice: once with
        // their flag, once as a plain door that no flag ever opens.
        let mut plain = HashSet::new();
        for i in 0..table.gates.len() {
            let g = &mut table.gates[i];
            if let (0, &[flag]) = (g.id, &g.flags[..])
                && doorways.iter().any(|d| d.gate == flag)
            {
                g.id = flag;
                let at = g.at;
                plain.extend(table.gates.iter().enumerate().filter_map(|(k, t)| {
                    (t.id == 0 && t.kind == GateKind::Door && t.flags.is_empty() && t.at == at)
                        .then_some(k)
                }));
            }
        }
        for d in doorways {
            let Some(&(id, source)) = SEALS.iter().find(|s| s.0 == d.gate) else {
                continue;
            };
            // An event, not a key door: a key in the hand opens those.
            let gate = Gate {
                item: Some(ACADEMY_KEY),
                front: Some(d.across()),
                text: "Needs an Academy Glintstone Key.".into(),
                hand: true,
                ..Gate::transition(GateKind::Event, id, d.at, source.into())
            };
            match table.gates.iter_mut().find(|g| g.id == id) {
                Some(g) => *g = gate,
                None => table.gates.push(gate),
            }
        }
        for r in RULES {
            let d = doorways.iter().find(|d| d.gate == r.id);
            let Some(d) = d else { continue };
            let gate = Gate {
                flags: r.flags.to_vec(),
                during: (FESTIVAL_DOORS.contains(&r.id))
                    .then_some(FESTIVAL)
                    .into_iter()
                    .collect(),
                item: r.item,
                also: (TWO_KEYS.contains(&r.id))
                    .then_some(STONESWORD_KEY)
                    .into_iter()
                    .collect(),
                front: matches!(r.kind, GateKind::OneWay | GateKind::Key | GateKind::Boss)
                    .then(|| d.across()),
                lever: r.lever.filter(|_| r.kind != GateKind::Boss),
                boss: r.lever.filter(|_| r.kind == GateKind::Boss),
                free: r.kind == GateKind::Scripted && r.flags.is_empty(),
                text: r.says.into(),
                hand: true,
                ..Gate::transition(r.kind, r.id, d.at, r.source.into())
            };
            match table.gates.iter_mut().find(|g| g.id == r.id) {
                Some(g) => *g = gate,
                None => table.gates.push(gate),
            }
        }
        let lid = |id: u32| lids(self.map).iter().any(|l| l.gate == id);
        for g in table.gates.iter_mut().filter(|g| lid(g.id)) {
            g.front = None;
            g.text = HIT_FLOOR.into();
        }
        let of = |id: u32| doorways.iter().find(|d| d.gate == id && id != 0);
        let only: Vec<bool> = table
            .gates
            .iter()
            .enumerate()
            .map(|(k, g)| {
                plain.contains(&k)
                    || free(g.id)
                    || lid(g.id)
                    || of(g.id).is_some_and(|d| d.way != Way::Also)
            })
            .collect();
        table.edges.retain(|&(_, _, k)| !only[k as usize]);
        for (id, links) in bound {
            let Some(k) = table.gates.iter().position(|g| g.id == id) else {
                continue;
            };
            if let Some(d) = of(id).filter(|_| table.gates[k].kind == GateKind::Wall) {
                table.gates[k].front = Some(d.across());
            }
            table
                .edges
                .extend(links.into_iter().map(|(a, b)| (a, b, k as u16)));
        }
        table.edges.sort_unstable();
        table.edges.dedup();
    }
}

/// The Carian Study Hall (m34_11) is two halls one above the other, and only
/// one of them is there. Event 34112150: goods 8111 put on the pedestal
/// 34111150 sets [`HALL_FLAG`], the statue taken off again clears it. The
/// pieces of group 34116150 (the hall as found) stand while it is off, those
/// of 34116160 (turned over) while it is on. Read from the layout and matched
/// with the floors by height; both ids are the groups'.
const HALL_FLAG: u32 = 370;
const HALL: u32 = 34116150;
const TURNED_HALL: u32 = 34116160;
const STATUE_PEDESTAL: u32 = 34111150;
/// "Open door" at the foot of the turned hall (event 34112151).
const HALL_FOOT_DOOR: u32 = 34111160;
const STATUE: u32 = 8111;
const PEDESTAL_AT: Point = [2906.88, 5149.95, 243.64];
const HALL_CENTRE: Point = [2917.4, 5209.7, 242.5];
/// Every link of the hall starts this near to its centre.
const HALL_NEAR_M: f32 = 60.0;
const PUT_STATUE: &str = "Put the Carian Inverted Statue on the pedestal.";
const TAKE_STATUE: &str = "The hall is turned over. Take the statue off the pedestal.";
const HALL_SOURCE: &str = "m34_11_00_00 event 34112150: goods 8111 on asset 34111150 sets flag 370, taking it off clears it; it swaps the asset groups 34116150 and 34116160. The statue: talk t106016000 gives item lot 103910";

/// Which of the two halls the floor at `p` belongs to: the turned one, the
/// other, or none of them (the way in, the bridge, the ground outside).
fn hall_turned(p: &Point) -> Option<bool> {
    let [x, y, z] = *p;
    let within = |x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32| {
        (x0..x1).contains(&x) && (y0..y1).contains(&y) && (z0..z1).contains(&z)
    };
    let round = |r: f32| dist2(p, &HALL_CENTRE) <= r;
    let inside = round(36.0) && (76.0..415.0).contains(&z) && !(x > 2950.9 && z > 380.0)
        // The ledge round the middle, the room of the lift at the entrance
        // and the side with the second lift.
        || round(41.0) && (243.4..254.0).contains(&z) && y >= 5166.0
        || within(2902.0, 2917.0, 5166.0, 5182.0, 76.0, 300.0)
        || within(2922.0, 2940.0, 5240.0, 5254.0, 178.0, 295.0);
    if !inside {
        return None;
    }
    // Under the lifts of the hall as found, and its stair at the entrance:
    // the only floors that lie among those of the other one.
    if within(2908.0, 2913.0, 5167.5, 5172.5, 213.5, 214.8)
        || within(2923.5, 2928.5, 5245.5, 5250.5, 230.0, 231.5)
        || within(2910.2, 2913.8, 5173.5, 5177.1, 251.0, 253.4)
    {
        return Some(false);
    }
    Some(z < 241.0 || (248.3..253.4).contains(&z))
}

/// Whether a link would lead from the floor of one hall to one of the other:
/// they are never there together, so there is none.
pub(super) fn between_halls(p: &Point, q: &Point) -> bool {
    matches!((hall_turned(p), hall_turned(q)), (Some(a), Some(b)) if a != b)
}

/// The sealing tree of the Ancient Ruins of Rauh (2044451500). `common`
/// event 916 burns it with [`KINDLING`] and sets the flag; nothing clears
/// it. Belurat's event 20002150 then takes the shadow away (asset group
/// 20006660) and leaves the stairs and floors of the tower to Enir-Ilim
/// (group 20006650, floors 20004650 to 20004653 and 20004655), which are
/// not there before.
const TREE_BURNT: u32 = 330;
/// Messmer's Kindling.
const KINDLING: u32 = 2008021;
/// "Sealed and obscured by shadow" (event 20002500, message 2020002).
const TREE_SEAL: u32 = 20001500;
const TREE_FLOORS: u32 = 20006650;
const TREE_WORDS: &str = "No floor here yet. Burn the sealing tree first.";
const TREE_SOURCE: &str = "m20_00_00_00 event 20002150: flag 330 swaps the asset groups 20006650 and 20006660 and the floors 20004650 to 20004655; common event 916 sets it at the sealing tree 2044451500 with goods 2008021; messages 2020002, 2030001";

/// Mirage Rise in Altus (m60_39_53) is not there until three phantom crests
/// are touched (1039531650, 1039521650, 1040531650).
const MIRAGE_RISE: u32 = 1039536400;
const MIRAGE_WORDS: &str = "No tower yet: touch the three phantom crests.";

/// Ruins that rise out of the Lake of Rot when their plate is stepped on.
const RUIN_WORDS: &str = "Step on the plate that raises these ruins.";
const RUIN_SOURCE: &str = "m12_01_00_00 events 12012590, 12012591, 12012593, 12012594 and 12012595: a step into the region of the same number sets 12010590 and so on, then the ruins 12011590 to 12011595 rise for good";

/// Floors that a flag brings, by position: no walk over them before.
struct Floors {
    map: MapName,
    /// The group of pieces that comes with the flag.
    id: u32,
    flag: u32,
    /// The flag takes the floors away instead of bringing them.
    gone: bool,
    /// Its foot.
    at: Point,
    /// Boxes round the floors, lowest and highest corner.
    boxes: &'static [[Point; 2]],
    says: &'static str,
    source: &'static str,
}

/// What floated in the Church District, once it is drained.
const DRAINED_WORDS: &str = "The water is gone, and the beams that floated on it.";

const FLOORS: &[Floors] = &[
    // The tower between Belurat and Enir-Ilim: the stair, its upper rooms
    // and the foot. Three patches at 666 m are left out: they lie on
    // Enir-Ilim's own floor, which no one reaches before the tree burns.
    Floors {
        map: MapName::Dlc,
        id: TREE_FLOORS,
        flag: TREE_BURNT,
        gone: false,
        at: [4134.0, 5426.0, 465.8],
        boxes: &[
            [[4193.4, 5341.0, 544.3], [4239.0, 5417.0, 567.0]],
            [[4205.0, 5311.5, 565.0], [4236.0, 5346.0, 612.0]],
            [[4202.0, 5306.5, 595.0], [4236.0, 5346.0, 612.0]],
            [[4126.0, 5418.5, 465.0], [4141.0, 5435.0, 467.0]],
        ],
        says: TREE_WORDS,
        source: TREE_SOURCE,
    },
    // The steps at the door, the hall, the floors above.
    Floors {
        map: MapName::Overworld,
        id: MIRAGE_RISE,
        flag: 1039530510,
        gone: false,
        at: [3048.1, 3014.1, 757.0],
        boxes: &[
            [[3046.5, 3013.5, 756.3], [3049.2, 3016.5, 758.5]],
            [[3026.5, 3009.5, 757.95], [3049.2, 3027.5, 762.0]],
            [[3026.5, 3009.5, 766.0], [3046.0, 3027.5, 812.0]],
        ],
        says: MIRAGE_WORDS,
        source: "m60_39_53_00 event 1039532400: flags 1039530655, 1039520655 and 1040530655, one for each crest (events 1039532660, 1039522660, 1040532660), set 1039530510, which brings group 1039536400; message 60031 \"Touch three phantom crests\"",
    },
    // Five groups of ruins in the Lake of Rot. No boxes: the lake's own ground
    // lies right beside them, so the calculated network names its steps.
    Floors {
        map: MapName::Underground,
        id: 12011590,
        flag: 12010590,
        gone: false,
        at: [2055.7, 4670.0, -47.9],
        boxes: &[],
        says: RUIN_WORDS,
        source: RUIN_SOURCE,
    },
    Floors {
        map: MapName::Underground,
        id: 12011591,
        flag: 12010591,
        gone: false,
        at: [2015.5, 4748.1, -47.9],
        boxes: &[],
        says: RUIN_WORDS,
        source: RUIN_SOURCE,
    },
    Floors {
        map: MapName::Underground,
        id: 12011593,
        flag: 12010593,
        gone: false,
        at: [2063.6, 4847.1, -47.8],
        boxes: &[],
        says: RUIN_WORDS,
        source: RUIN_SOURCE,
    },
    Floors {
        map: MapName::Underground,
        id: 12011594,
        flag: 12010594,
        gone: false,
        at: [2021.8, 4937.1, -48.2],
        boxes: &[],
        says: RUIN_WORDS,
        source: RUIN_SOURCE,
    },
    Floors {
        map: MapName::Underground,
        id: 12011595,
        flag: 12010595,
        gone: false,
        at: [2218.8, 4840.0, -47.9],
        boxes: &[],
        says: RUIN_WORDS,
        source: RUIN_SOURCE,
    },
    // The Church District while it stands under water: what floats there. The
    // walls' own ledges stay as they are.
    Floors {
        map: MapName::Dlc,
        id: 21007500,
        flag: 21000500,
        gone: true,
        at: [5640.8, 4440.8, 473.0],
        boxes: &[[[5604.0, 4437.5, 472.9], [5643.0, 4482.0, 473.2]]],
        says: DRAINED_WORDS,
        source: "m21_00_00_00 event 21002500: after the lever's ObjAct 21003500 flag 21000500 is set and the water with all that floats on it is gone",
    },
];

impl Floors {
    fn holds(&self, p: &Point) -> bool {
        (self.boxes.iter()).any(|[lo, hi]| (0..3).all(|i| (lo[i]..=hi[i]).contains(&p[i])))
    }
}

impl Graph {
    /// Binds every link on [`FLOORS`], and onto them, to the flag that
    /// brings them or takes them away. Runs after the last change to the links.
    pub(crate) fn add_floors(&mut self) {
        if !self.stock_survey {
            return;
        }
        for f in FLOORS.iter().filter(|f| f.map == self.map) {
            let mut table = (*self.gates).clone();
            // There already: only the links that came since are bound.
            let there = table.gates.iter().position(|g| g.id == f.id);
            let k = there.unwrap_or(table.gates.len()) as u16;
            let on: Vec<bool> = (0..self.node_count() as u32)
                .map(|n| f.holds(&self.position(n)))
                .collect();
            table.edges.extend(
                (0..on.len() as u32)
                    .flat_map(|a| self.edges(a).map(move |b| (a, b, k)))
                    .filter(|&(a, b, _)| on[a as usize] || on[b as usize]),
            );
            if there.is_none() {
                let gate = |kind| Gate {
                    text: f.says.into(),
                    hand: true,
                    ..Gate::transition(kind, f.id, f.at, f.source.into())
                };
                table.gates.push(match f.gone {
                    // No state of its own: a plan never sets a state's flag,
                    // and this one opens the basin below.
                    true => Gate {
                        free: true,
                        unless: vec![f.flag],
                        ..gate(GateKind::Event)
                    },
                    false => Gate {
                        flags: vec![f.flag],
                        ..gate(GateKind::StateOn)
                    },
                });
            }
            table.edges.sort_unstable();
            table.edges.dedup();
            self.gates = Arc::new(table);
        }
    }

    /// Binds every link on the floors of both halls, and onto them, to the
    /// flag. Not the floors as places, as a city's state is bound: a place
    /// that is gone cannot say why, and the way down the turned hall ends on
    /// one.
    /// Runs after the last change to the links.
    pub(crate) fn add_halls(&mut self) {
        if !self.stock_doors() {
            return;
        }
        let gate = |id, kind, item, text: &str| Gate {
            flags: vec![HALL_FLAG],
            item,
            text: text.into(),
            hand: true,
            ..Gate::transition(kind, id, PEDESTAL_AT, HALL_SOURCE.into())
        };
        let mut table = (*self.gates).clone();
        // There already: only the links that came since are bound.
        let there = table.gates.iter().position(|g| g.id == HALL);
        let first = there.unwrap_or(table.gates.len()) as u16;
        if there.is_none() {
            table.gates.extend([
                gate(HALL, GateKind::StateOff, None, TAKE_STATUE),
                gate(TURNED_HALL, GateKind::StateOn, Some(STATUE), PUT_STATUE),
            ]);
        }
        let c = HALL_CENTRE;
        let mut nodes: Vec<u32> = self.index.near(c[0], c[1], HALL_NEAR_M).collect();
        nodes.sort_unstable();
        nodes.dedup();
        let of = |n: u32| hall_turned(&self.position(n)).map(|t| first + u16::from(t));
        for &a in &nodes {
            for b in self.edges(a) {
                let k = [of(a), of(b)];
                table
                    .edges
                    .extend(k.into_iter().flatten().map(|k| (a, b, k)));
            }
        }
        table.edges.sort_unstable();
        table.edges.dedup();
        self.gates = Arc::new(table);
    }
}

/// Radahn's star opens the ground: common event 910 plays its fall, sets this
/// flag and has the area loaded again, with the second state of its tiles.
pub(crate) const STAR_FELL: u32 = 310;
/// The ground over the hole, and the way down that is there instead.
const CRATER_COVER: u32 = 1_045_360_310;
pub(crate) const CRATER_WAY: u32 = 1_045_360_311;
const CRATER_AT: Point = [4442.0, 7182.0, 23.1];
const CRATER_WORDS: &str = "The crater of the fallen star: open once Starscourge Radahn is beaten";
const COVER_WORDS: &str = "The ground here fell with the star. No way on foot is known.";
const CRATER_SOURCE: &str = "common event 910: flag 310 after the fall of the star, then the area is loaded again; the ground of m60_45_36 in its states 00 and 10";
/// `cover` or `way`, x, y, height: the points of the calculated network that
/// have ground only before the star fell, and only since. With a second place
/// behind it a step between two points that stay, over ground that goes.
const CRATER: &str = include_str!("crater.tsv");

impl Graph {
    /// Binds every link over the crater, and every link in it, to the state
    /// of the ground it stands on. Runs after the last change to the links.
    pub(crate) fn add_crater(&mut self) {
        if !self.stock_survey || self.map != MapName::Overworld {
            return;
        }
        let gate = |id, kind, words: &str| Gate {
            flags: vec![STAR_FELL],
            text: words.into(),
            hand: true,
            ..Gate::transition(kind, id, CRATER_AT, CRATER_SOURCE.into())
        };
        let mut table = (*self.gates).clone();
        // There already: only the links that came since are bound.
        let there = table.gates.iter().position(|g| g.id == CRATER_COVER);
        let first = there.unwrap_or(table.gates.len()) as u16;
        let mut of = std::collections::HashMap::new();
        let mut steps = Vec::new();
        for line in CRATER.lines() {
            let mut cells = line.split('\t');
            let k = first + u16::from(cells.next() == Some("way"));
            let at: Vec<f32> = cells.filter_map(|v| v.parse().ok()).collect();
            let nodes = |p: &[f32]| -> Vec<u32> {
                let p = [p[0], p[1], p[2]];
                (self.index.near(p[0], p[1], 0.1))
                    .filter(|&n| dist3(&self.position(n), &p) < 0.05)
                    .collect()
            };
            match at.len() {
                3 => of.extend(nodes(&at).into_iter().map(|n| (n, k))),
                6 => {
                    let ends = nodes(&at[3..]);
                    for a in nodes(&at[..3]) {
                        let to = self.edges(a).filter(|b| ends.contains(b));
                        steps.extend(to.map(|b| (a, b, k)));
                    }
                }
                _ => {}
            }
        }
        if of.is_empty() {
            return;
        }
        if there.is_none() {
            table.gates.extend([
                gate(CRATER_COVER, GateKind::StateOff, COVER_WORDS),
                gate(CRATER_WAY, GateKind::StateOn, CRATER_WORDS),
            ]);
        }
        table.edges.extend(steps);
        for a in 0..self.node_count() as u32 {
            let own = of.get(&a).copied();
            for b in self.edges(a) {
                let ends = [own, of.get(&b).copied()];
                (table.edges).extend(ends.into_iter().flatten().map(|k| (a, b, k)));
            }
        }
        table.edges.sort_unstable();
        table.edges.dedup();
        self.gates = Arc::new(table);
    }
}

/// Moves the departures of [`BUTTONS`] to where the player stands, and lets
/// the turned Study Hall's connections ask for the statue. Called each time
/// a graph is read; twice is as good as once.
pub(crate) fn before_the_button(links: &mut [crate::paths::Link]) {
    for l in links {
        // Put on the pedestal the statue is no longer held: the flag says
        // so. The way down the turned hall had no condition at all.
        let down = l.kind == crate::paths::LinkKind::Descent
            && l.entity == 0
            && dist2(&l.from.at, &PEDESTAL_AT) < 5.0
            && (l.from.at[2] - PEDESTAL_AT[2]).abs() < 5.0;
        // The door at the foot sets the player down on the bridge. Its event
        // waits for the button and nothing else.
        if l.entity == HALL_FOOT_DOOR {
            l.kind = crate::paths::LinkKind::Warp;
            l.gate = Some(Gate {
                free: true,
                hand: true,
                ..Gate::transition(
                    GateKind::Scripted,
                    HALL_FOOT_DOOR,
                    l.from.at,
                    "m34_11_00_00 event 34112151: action 9730 \"Open door\", then region 34112160"
                        .into(),
                )
            });
        }
        if l.entity == STATUE_PEDESTAL || down {
            l.gate = Some(Gate {
                flags: vec![HALL_FLAG],
                item: Some(STATUE),
                text: PUT_STATUE.into(),
                hand: true,
                ..Gate::transition(
                    GateKind::Key,
                    STATUE_PEDESTAL,
                    PEDESTAL_AT,
                    HALL_SOURCE.into(),
                )
            });
        }
        if let Some((_, at)) = BUTTONS.iter().find(|b| b.0 == l.entity) {
            l.from.at = *at;
        }
    }
}

/// A barrier round a boss arena that stands in the open and is no fog wall
/// with a name of its own in the map files, so the graph build finds no
/// gate there.
struct Ring {
    map: MapName,
    /// The barrier's entity id.
    id: u32,
    /// Set once the boss is beaten: the barrier is gone for good.
    beaten: u32,
    centre: Point,
    radius: f32,
    /// Where the way in meets the barrier.
    at: Point,
    boss: Point,
    source: &'static str,
}

const RINGS: &[Ring] = &[
    // Deeproot Depths, the arena in front of Prince of Death's Throne.
    // Walked in the game: with the boss alive the fight starts and the
    // player stops at the barrier, with the flag set the way is free.
    Ring {
        map: MapName::Underground,
        id: 12_031_810,
        beaten: 12_030_800,
        centre: [4458.55, 3124.2, 546.8],
        radius: 29.95,
        at: [4433.6, 3142.2, 546.75],
        boss: [4461.2, 3119.5, 546.8],
        source: "m12_03_00_00: AEG099_120_9000, event 12032800",
    },
];

/// A barrier reaches this far below and above the arena's floor.
const RING_BELOW_M: f32 = 10.;
const RING_ABOVE_M: f32 = 30.;

impl Ring {
    /// Whether a step from `p` to `q` goes through the barrier.
    fn crossed(&self, p: &Point, q: &Point) -> bool {
        let level = |p: &Point| (-RING_BELOW_M..=RING_ABOVE_M).contains(&(p[2] - self.centre[2]));
        let within = |p: &Point| dist2(p, &self.centre) < self.radius;
        level(p)
            && level(q)
            && match (within(p), within(q)) {
                (true, true) => false,
                (false, false) => {
                    let flat = |p: &Point| [p[0], p[1], 0.];
                    point_to_segment(&flat(&self.centre), &flat(p), &flat(q)) < self.radius
                }
                _ => true,
            }
    }

    fn gate(&self) -> Gate {
        Gate {
            flags: vec![self.beaten],
            boss: Some(self.boss),
            hand: true,
            ..Gate::transition(GateKind::Boss, self.id, self.at, self.source.into())
        }
    }
}

impl Graph {
    /// Adds the barriers of this map to the gates, with every link that
    /// goes through one. Runs after the last change to the links.
    pub(crate) fn add_rings(&mut self) {
        for r in RINGS.iter().filter(|r| r.map == self.map) {
            let mut table = (*self.gates).clone();
            if table.gates.iter().any(|g| g.id == r.id) {
                continue;
            }
            let k = table.gates.len() as u16;
            // The longest links are far shorter than this.
            let near = self.near(r.centre[0], r.centre[1], r.radius + 50.);
            let through: Vec<_> = near
                .flat_map(|a| self.edges(a).map(move |b| (a, b, k)))
                .filter(|&(a, b, _)| r.crossed(&self.position(a), &self.position(b)))
                .collect();
            if through.is_empty() {
                continue;
            }
            table.gates.push(r.gate());
            table.edges.extend(through);
            table.edges.sort_unstable();
            table.edges.dedup();
            self.gates = Arc::new(table);
        }
    }
}

#[cfg(test)]
mod kinds;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ways::WorldState;

    #[test]
    fn a_festival_door_is_shut_while_the_festival_runs_only() {
        let of = |flags: &[u32]| {
            WorldState::read(
                flags.iter().copied().collect::<HashSet<u32>>(),
                std::iter::empty(),
            )
        };
        for id in FESTIVAL_DOORS {
            let r = RULES.iter().find(|r| r.id == id).unwrap();
            let g = Gate {
                flags: r.flags.to_vec(),
                during: vec![FESTIVAL],
                ..Gate::transition(r.kind, id, [0.; 3], r.source.into())
            };
            assert!(g.open_in(&of(&[])));
            assert!(!g.open_in(&of(&[FESTIVAL])));
            // Beaten, but nobody has ended it yet.
            assert!(!g.open_in(&of(&[FESTIVAL, 9411, 9412])));
            assert!(g.open_in(&of(&[FESTIVAL, 9411, 9412, FESTIVAL_OVER])));
            assert!(!g.open_in(&WorldState::default()));
            assert!(g.watched_flags().any(|f| f == FESTIVAL));
            assert!(named(id).is_some_and(|n| n.contains("festival") || n.contains("Festival")));
        }
    }

    #[test]
    fn a_ring_is_crossed_from_outside_only() {
        let r = &RINGS[0];
        let [x, y, z] = r.centre;
        assert!(r.crossed(&[x - 40., y, z], &[x - 25., y, z]));
        assert!(r.crossed(&[x + 25., y, z], &[x + 40., y, z]));
        assert!(r.crossed(&[x - 40., y, z], &[x + 40., y, z]));
        assert!(!r.crossed(&[x - 5., y, z], &[x + 5., y, z]));
        assert!(!r.crossed(&[x - 40., y, z], &[x - 40., y + 9., z]));
        assert!(!r.crossed(&[x - 40., y, z - 60.], &[x - 25., y, z - 60.]));
    }

    #[test]
    fn only_the_beaten_boss_opens_it_in_the_running_game() {
        let g = RINGS[0].gate();
        let (out, inside) = ([4425.25, 3147.5, 546.75], [4435., 3141.25, 546.75]);
        let mut live = WorldState::observed();
        assert!(!g.open_in(&live));
        assert!(!g.passable_closed(&live, &out, &inside));
        assert!(!g.passable_closed(&live, &inside, &out));
        live.flags.insert(12_030_800);
        assert!(g.open_in(&live));
    }

    #[test]
    fn a_link_goes_through_a_doorway_on_its_floor_and_within_its_width() {
        // Yaw 0: the way through runs along the map's y.
        let d = door(1, [100.0, 200.0, 10.0], 0.0, 1.0, Way::Only);
        let from = |x: f32, h: f32| ([x, 197.0, h], [x, 203.0, h]);
        for (x, h, through) in [
            (100.0, 10.0, true),
            (101.4, 10.0, true),
            (101.6, 10.0, false),
            (100.0, 15.4, true),
            (100.0, 15.6, false),
            (100.0, 7.9, false),
        ] {
            let (p, q) = from(x, h);
            assert_eq!(d.crossed(&p, &q), through, "{x} {h}");
            assert_eq!(d.crossed(&q, &p), through, "{x} {h}");
        }
        // Along the door, and up to it, is not through it.
        assert!(!d.crossed(&[95.0, 199.9, 10.0], &[105.0, 199.9, 10.0]));
        assert!(!d.crossed(&[100.0, 190.0, 10.0], &[100.0, 199.9, 10.0]));
    }

    #[test]
    fn the_nearest_level_floor_on_each_side_is_joined() {
        let d = door(1, [100.0, 200.0, 10.0], 0.0, 2.0, Way::Join);
        let nodes = [
            (1, [100.0, 196.0, 10.0]),
            (2, [100.0, 198.0, 13.0]),
            (3, [101.0, 203.0, 10.5]),
            (4, [100.0, 207.0, 10.0]),
        ];
        let [a, b] = d.sides(&nodes).unwrap();
        assert_eq!((a.0, b.0), (1, 3));
        assert!(d.sides(&nodes[..2]).is_none());
    }

    #[test]
    fn every_seal_has_a_doorway_and_a_name() {
        for s in SEALS {
            assert!(DOORWAYS.iter().any(|d| d.gate == s.0));
            assert!(named(s.0).is_some() && !s.1.is_empty());
        }
    }

    #[test]
    fn every_rule_has_a_doorway_a_flag_and_words_without_names() {
        for r in RULES {
            assert!(
                [DOORWAYS, UNDERGROUND, DLC]
                    .concat()
                    .iter()
                    // The file has these gates, only not what opens them.
                    .any(|d| d.gate == r.id
                        && (d.way != Way::Also
                            || matches!(r.kind, GateKind::Boss | GateKind::Scripted)))
            );
            assert!(!r.flags.is_empty() || r.kind == GateKind::Scripted);
            assert!(!r.source.is_empty());
            // The game's bar: "Way closed · " and 60 characters in all.
            assert!(r.says.chars().count() <= 47, "{}", r.says);
            for name in [
                "Ranni", "Renna", "Seluvis", "Blaidd", "Iji", "Rise", "Miquella", "Morgott",
                "Radahn",
            ] {
                assert!(!r.says.contains(name), "{}", r.says);
            }
        }
    }

    /// The doors on the stock maps with the networks as they ship, and
    /// what a new character and one with the flag on are told.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_doors_on_the_stock_maps() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            the_doors_of(&graphs.raw(map, &|_| {}).unwrap());
        }
    }

    /// Gates that can be walked round with all the others open: a seal that
    /// only starts a lift, and the two key doors of one room in the manor,
    /// each of them a way round the other.
    const WALKED_ROUND: &[u32] = &[12021570, 16001560, 16001562];
    /// How long a way round may be to count as one.
    const ROUND_M: f32 = 45.0;

    /// Whether `b` is reached from `a` in less than `max` metres without the
    /// `shut` links.
    fn walked_round(g: &Graph, a: u32, b: u32, max: f32, shut: &HashSet<(u32, u32)>) -> bool {
        use std::cmp::Reverse;
        let mut best = std::collections::HashMap::from([(a, 0.0)]);
        let mut next = std::collections::BinaryHeap::from([(Reverse(0), a)]);
        while let Some((Reverse(d), n)) = next.pop() {
            if n == b {
                return true;
            }
            // The order of positive floats is that of their bits.
            let d = f32::from_bits(d);
            if d > best[&n] {
                continue;
            }
            for m in g.edges(n).filter(|&m| !shut.contains(&(n, m))) {
                let far = d + dist3(&g.position(n), &g.position(m));
                if far <= max && best.get(&m).is_none_or(|&x| far < x) {
                    best.insert(m, far);
                    next.push((Reverse(far.to_bits()), m));
                }
            }
        }
        false
    }

    /// Every door, seal and fog shut by itself parts its two sides, with all
    /// the others open: in a world where all are shut one hides the hole
    /// beside the next.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn each_shut_door_alone_parts_its_sides() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let mut round = Vec::new();
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            let g = graphs.raw(map, &|_| {}).unwrap();
            let table = g.gates();
            let other = |k: GateKind| {
                k.is_state() || matches!(k, GateKind::Wall | GateKind::Lift | GateKind::Flood)
            };
            let mut looked = 0;
            for (k, x) in table.gates.iter().enumerate() {
                let on: Links = (table.edges.iter().filter(|e| e.2 as usize == k))
                    .map(|e| (e.0, e.1))
                    .collect();
                if x.free || x.flags.is_empty() || other(x.kind) || on.is_empty() {
                    continue;
                }
                looked += 1;
                // Those that open with it are shut with it.
                let with = |y: &Gate| {
                    y.kind != GateKind::Wall && y.flags.iter().any(|f| x.flags.contains(f))
                };
                let shut: HashSet<(u32, u32)> = (table.edges.iter())
                    .filter(|e| with(&table.gates[e.2 as usize]))
                    .map(|e| (e.0, e.1))
                    .collect();
                let mut some = on.iter().step_by(on.len().div_ceil(16));
                if some.all(|&(a, b)| walked_round(&g, a, b, ROUND_M, &shut)) {
                    println!("{} {:?} at {:?} is walked round", x.id, x.kind, x.at);
                    round.push(x.id);
                }
            }
            println!("{map:?}: {looked} gates");
            assert!(looked > 0);
        }
        round.sort_unstable();
        assert_eq!(round, WALKED_ROUND);
    }

    /// Fogs that a step once led through unheld: a seal's second fog, seals
    /// without a gate or on a stair, and a boss's fog below the capital. Every
    /// step through each of their doorways is held, and shut, the gate parts
    /// the two sides.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn every_fog_of_these_gates_is_shut() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let g = graphs.raw(MapName::Overworld, &|_| {}).unwrap();
        let table = g.gates();
        for id in [10001575, 11101570, 11101575, 1035411570, 11001932] {
            let k = table.gates.iter().position(|x| x.id == id);
            let k = k.unwrap_or_else(|| panic!("no gate {id}"));
            let mine: HashSet<(u32, u32)> = (table.edges.iter())
                .filter(|e| e.2 as usize == k)
                .map(|e| (e.0, e.1))
                .collect();
            for d in DOORWAYS.iter().filter(|d| d.gate == id) {
                let through: Links = (g.index.near(d.at[0], d.at[1], REACH_M))
                    .flat_map(|a| g.edges(a).map(move |b| (a, b)))
                    .filter(|&(a, b)| d.binds(&g.position(a), &g.position(b)))
                    .collect();
                assert!(!through.is_empty(), "no step through {id} at {:?}", d.at);
                for (a, b) in through {
                    assert!(mine.contains(&(a, b)), "{id}: {a} {b} is not held");
                    let round = walked_round(&g, a, b, ROUND_M, &mine);
                    assert!(!round, "{id}: a way round {a} {b}");
                }
            }
        }
        // Two keys for the second one, as its statue has two holes.
        let gate = |id: u32| table.gates.iter().find(|x| x.id == id).unwrap();
        assert_eq!(gate(11101570).keys(), [STONESWORD_KEY]);
        assert_eq!(gate(11101575).keys(), [STONESWORD_KEY; 2]);
    }

    /// Every imp seal has its fog in the table, or closes no way.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn no_seal_without_a_fog_of_its_own() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            let g = graphs.raw(map, &|_| {}).unwrap();
            let seals = g.gates().gates.iter().filter(|x| x.kind == GateKind::Seal);
            let without: Vec<u32> = seals
                .map(|x| x.id)
                .filter(|&id| !free(id) && !doorways(map).iter().any(|d| d.gate == id))
                .collect();
            // Known: one is cut at the head of the stairs its fog stands on,
            // the other only starts a lift.
            let known: &[u32] = match map {
                MapName::Overworld => &[1038521570],
                MapName::Underground => &[12021570],
                MapName::Dlc => &[],
            };
            assert_eq!(without, known);
        }
    }

    /// The step up to the Roundtable's first seal has a step back, so the one
    /// who stands before the shut fog is led away from it.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn one_gets_back_from_the_roundtables_shut_seal() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let g = graphs.raw(MapName::Overworld, &|_| {}).unwrap();
        let table = g.gates();
        let k = (table.gates.iter().position(|x| x.id == 11101570)).unwrap();
        let shut: HashSet<(u32, u32)> = (table.edges.iter())
            .filter(|e| e.2 as usize == k)
            .map(|e| (e.0, e.1))
            .collect();
        for at in [[2878.25, 7607.75, 53.63], [2879.25, 7607.25, 53.56]] {
            let from = (g.index.near(at[0], at[1], 0.2))
                .find(|&n| g.exact_node(n) && dist3(&g.position(n), &at) < 0.2)
                .unwrap();
            let (mut seen, mut open) = (HashSet::from([from]), vec![from]);
            while let Some(a) = open.pop().filter(|_| seen.len() < 500) {
                open.extend(
                    g.edges(a)
                        .filter(|&b| !shut.contains(&(a, b)) && seen.insert(b)),
                );
            }
            assert!(seen.len() >= 500, "{at:?} leads to {} points", seen.len());
        }
    }

    /// The room behind Stormveil's second seal lies between its two fogs: the
    /// fogs are held, the floor between them is not.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_floor_between_two_fogs_is_free() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let g = graphs.raw(MapName::Overworld, &|_| {}).unwrap();
        let table = g.gates();
        let k = (table.gates.iter().position(|x| x.id == 10001575)).unwrap();
        let on = |n: u32| {
            let p = g.position(n);
            (3122.0..3134.0).contains(&p[0]) && (6721.0..6736.0).contains(&p[1])
        };
        let mut held = table.edges.iter().filter(|e| e.2 as usize == k);
        let between = held.find(|e| on(e.0) && on(e.1) && g.position(e.0)[2] < 327.5);
        assert_eq!(between, None);
    }

    /// The ground beside a chest, an evergaol's statue and a mausoleum's door
    /// belongs to no gate.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn what_is_no_door_holds_no_step() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for (map, id) in [
            (MapName::Overworld, 14001606),
            (MapName::Overworld, 1042331570),
            (MapName::Underground, 12031410),
        ] {
            let g = graphs.raw(map, &|_| {}).unwrap();
            let table = g.gates();
            let k = table.gates.iter().position(|x| x.id == id).unwrap();
            assert!(table.edges.iter().all(|e| e.2 as usize != k), "{id}");
        }
    }

    fn the_doors_of(g: &Graph) {
        let doorways = doorways(g.map);
        let table = g.gates();
        let mut all: Links = (0..g.node_count() as u32)
            .flat_map(|a| g.edges(a).map(move |b| (a, b)))
            .collect();
        all.sort_unstable();
        // The gates of a link are searched for in the sorted table.
        assert!(table.edges.is_sorted());
        let gated: HashSet<(u32, u32)> = table.edges.iter().map(|e| (e.0, e.1)).collect();
        assert!((all.iter()).all(|e| gated.contains(e) != table.on(e.0, e.1).is_empty()));
        assert!(all.windows(2).all(|w| w[0] != w[1]), "a link twice");
        let closed = g.with_state(&WorldState::fresh()).unwrap();
        let mut open = WorldState::fresh();
        let doors = || {
            table
                .gates
                .iter()
                .filter(|x| doorways.iter().any(|d| d.gate == x.id))
        };
        open.flags.extend(doors().flat_map(|x| &x.flags));
        // One stands in the Church District, under water at first.
        let water = table.gates.iter().filter(|x| x.kind == GateKind::Flood);
        let dry: Vec<u32> = water.flat_map(|x| x.flags.clone()).collect();
        open.flags.extend(&dry);
        let opened = g.with_state(&open).unwrap();
        // The capital stands twice in the table, before and after the fire.
        open.flags.insert(300);
        let burnt = g.with_state(&open).unwrap();
        open.flags.remove(&300);
        // The gates that keep no link: each stands on one of the maps.
        // A bridge a lever tilts has a gate of its own under the lever's id.
        let made = |x: &Gate| matches!(x.kind, GateKind::StateOn | GateKind::StateOff);
        let none = |x: &Gate| free(x.id) && !made(x);
        for (k, x) in table.gates.iter().enumerate().filter(|(_, x)| none(x)) {
            println!("{} keeps no link", x.id);
            assert!(table.edges.iter().all(|e| e.2 as usize != k), "{}", x.id);
        }
        for d in doorways {
            // The city's other state has no door here, or one of its own.
            let k = table.gates.iter().position(|x| x.id == d.gate);
            let other = k.map_or(Vec::new(), |k| super::super::city::other_state(table, k));
            let here = |n| !super::super::city::among(&other, n);
            let through: Links = all
                .iter()
                .copied()
                .filter(|&(a, b)| d.binds(&g.position(a), &g.position(b)))
                .filter(|&(a, b)| here(a) && here(b))
                .collect();
            if through.is_empty() && NO_FLOOR_YET.contains(&d.gate) {
                println!("{} has no floor behind it", d.gate);
                continue;
            }
            // Until the rows of its ground are in the table (`beyond`).
            if through.is_empty() && g.beyond_at([d.at[0], d.at[1]], Some(d.at[2])).is_some() {
                println!("{} has no ground yet", d.gate);
                continue;
            }
            if through.is_empty() && NO_LEVEL_STEP.contains(&d.gate) {
                assert!(table.edges.iter().any(|e| Some(e.2 as usize) == k));
                continue;
            }
            let excused = super::super::carried::NO_STEP.iter().any(|n| n.0 == d.gate);
            if through.is_empty() && excused && g.exact_points() > 0 {
                println!("{} has no step", d.gate);
                continue;
            }
            if d.way == Way::Never {
                assert!(through.is_empty(), "{:?} {through:?}", d.at);
                continue;
            }
            let k = table.gates.iter().position(|x| x.id == d.gate).unwrap();
            let gate = &table.gates[k];
            let mine: HashSet<(u32, u32)> = table
                .edges
                .iter()
                .filter(|e| e.2 as usize == k)
                .map(|&(a, b, _)| (a, b))
                .collect();
            println!("{} {:?}: {} links", gate.id, gate.kind, through.len());
            assert!(!through.is_empty(), "{} {:?}", d.gate, d.at);
            assert!(through.iter().all(|e| mine.contains(e)), "{}", d.gate);
            if d.way == Way::Join {
                let back = through.iter().any(|&(a, b)| through.contains(&(b, a)));
                assert!(back, "{} {:?}", d.gate, d.at);
            }
            if gate.free {
                continue;
            }
            // What a player in the running game is told on the way through.
            // From its front a fog lets the player in.
            let shut = |&(a, b): &(u32, u32)| {
                let (p, q) = (g.position(a), g.position(b));
                !gate.passable_closed(&WorldState::observed(), &p, &q)
            };
            let shut: Links = (through.iter())
                .filter(|e| gate.kind != GateKind::Wall && shut(e))
                .copied()
                .collect();
            if !shut.is_empty() {
                // Not every step says it: some are of the burnt city.
                let said = shut.iter().find_map(|&(a, b)| {
                    // A boss's fog may hang in the same doorway: beaten here.
                    let mut state = WorldState::observed();
                    state.flags.extend(&dry);
                    state.flags.extend(&gate.during);
                    // The burnt capital's own doors (m11_05).
                    state.flags.extend((d.gate / 10_000 == 1105).then_some(300));
                    for &(u, v, i) in &table.edges {
                        if (u, v) == (a, b) && i as usize != k {
                            state.flags.extend(&table.gates[i as usize].flags);
                        }
                    }
                    g.blocked_walk(&[a, b], g.position(a), &state)
                });
                let (why, ..) = said.expect("no step says what the door asks for");
                println!("  {} | {:?}", why.says, why.named);
                assert_eq!(why.id, d.gate, "{:?}", d.at);
                assert_eq!(why.named.as_deref(), named(d.gate));
                let rule = RULES.iter().find(|r| r.id == d.gate && !r.says.is_empty());
                assert!(rule.is_none_or(|r| why.says == r.says), "{}", why.says);
            }
            // A barrier that never goes away, for a key holder neither.
            if SEALS.iter().any(|s| s.0 == d.gate) {
                let mut held = open.clone();
                held.items.insert(ACADEMY_KEY);
                let held = g.with_state(&held).unwrap();
                assert!(through.iter().all(|&(a, b)| !held.edges(a).contains(&b)));
                continue;
            }
            for &(a, b) in &through {
                let others = table
                    .edges
                    .iter()
                    .any(|&(u, v, i)| (u, v) == (a, b) && i as usize != k);
                // A drop whose landing is not proven stays shut anyway.
                let shut = others || g.falls.pending.contains(&(a, b));
                let open = [&opened, &burnt].iter().any(|g| g.edges(a).contains(&b));
                assert!(shut || open, "{} {a} {b}", d.gate);
                if matches!(
                    gate.kind,
                    GateKind::Event | GateKind::Lever | GateKind::Seal | GateKind::Key
                ) {
                    // A lever's gate may open by hand from one side.
                    let by_hand = gate.asked(&g.position(a), &g.position(b));
                    // One shut for a while only stands open before that.
                    let free = by_hand || !gate.during.is_empty();
                    assert_eq!(closed.edges(a).contains(&b), free, "{} {a} {b}", d.gate);
                }
                if !gate.during.is_empty() {
                    let mut state = WorldState::fresh();
                    state.flags.extend(&gate.during);
                    let now = g.with_state(&state).unwrap();
                    assert!(!now.edges(a).contains(&b), "{} {a} {b}", d.gate);
                }
                if gate.kind == GateKind::OneWay && d.way == Way::Join {
                    let front = d.from(&g.position(a))[0] > 0.0;
                    assert_eq!(closed.edges(a).contains(&b), front, "{} {a} {b}", d.gate);
                }
            }
        }
    }

    /// Each of these opens at either of its two flags: the seals when the
    /// medallion is there or once they are gone, the door during the
    /// festival or after it.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn either_flag_opens_the_seals_and_the_festival_door() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let g = graphs.raw(MapName::Overworld, &|_| {}).unwrap();
        let table = g.gates();
        let shut = g.with_state(&WorldState::fresh()).unwrap();
        for id in [35001504, 34141550, 1051361520] {
            let k = table.gates.iter().position(|x| x.id == id).unwrap();
            assert_eq!(table.gates[k].flags.len(), 2);
            let mine: Links = (table.edges.iter())
                .filter(|e| e.2 as usize == k && table.on(e.0, e.1).len() == 1)
                .map(|e| (e.0, e.1))
                .collect();
            assert!(!mine.is_empty(), "{id}");
            assert!(mine.iter().all(|&(a, b)| !shut.edges(a).contains(&b)));
            for &flag in &table.gates[k].flags {
                let mut state = WorldState::fresh();
                state.flags.insert(flag);
                let open = g.with_state(&state).unwrap();
                assert!(
                    mine.iter().all(|&(a, b)| open.edges(a).contains(&b)),
                    "{id} {flag}"
                );
            }
        }
    }

    /// The false floor over five cellars: every step down through it is the
    /// gate's and no other, and the way stops there and says what to do.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_lids_over_cellars_stop_the_way_down() {
        use crate::navigate::{Follower, Here, Target, stop_at_wall};
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let map = MapName::Overworld;
        let raw = graphs.raw(map, &|_| {}).unwrap();
        for l in LIDS {
            let table = raw.gates();
            let k = table.gates.iter().position(|g| g.id == l.gate).unwrap();
            let gate = &table.gates[k];
            assert_eq!(gate.kind, GateKind::Wall);
            let mut mine: Links = (table.edges.iter())
                .filter(|e| e.2 as usize == k)
                .map(|&(a, b, _)| (a, b))
                .collect();
            mine.sort_unstable();
            let mut through: Links = (0..raw.node_count() as u32)
                .flat_map(|a| raw.edges(a).map(move |b| (a, b)))
                .filter(|&(a, b)| l.binds(&raw.position(a), &raw.position(b)))
                .collect();
            through.sort_unstable();
            if raw.exact_points() > 0 {
                // The judge names the lid on a step over it, too.
                assert!(through.iter().all(|e| mine.contains(e)), "{}", l.gate);
            } else {
                assert_eq!(mine, through, "{}", l.gate);
            }
            assert!(!through.is_empty(), "{}", l.gate);
            // From the ground to the stair under it.
            let &(a, b) = (through.iter())
                .find(|&&(a, b)| raw.position(a)[2] > raw.position(b)[2])
                .unwrap();
            let (at, to) = (raw.position(a), raw.position(b));
            for lifted in [false, true] {
                let mut state = WorldState::observed();
                if lifted {
                    state.flags.extend(&gate.flags);
                }
                let g = raw.with_state(&state).unwrap();
                let here = Here {
                    map,
                    at,
                    have_height: true,
                };
                let target = Target {
                    route: String::new(),
                    waypoint: 0,
                    name: String::new(),
                    map,
                    x: to[0],
                    y: to[1],
                    h: Some(to[2]),
                    dungeon: None,
                };
                let mut p = (Follower::default().find(here, target, Some(&g), None, 0)).clone();
                stop_at_wall(&mut p, &g, &here, &state);
                assert!(p.found, "{}", l.gate);
                let says = p.blocked.map(|b| (b.id, b.says));
                let want = (!lifted).then(|| (l.gate, HIT_FLOOR.into()));
                assert_eq!(says, want, "{} {lifted}", l.gate);
            }
        }
    }

    /// The barrier on the stock underground with the network as it ships:
    /// every link through it is its own, and it opens with the boss's flag.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_arena_barrier_on_the_stock_underground() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let g = graphs.raw(MapName::Underground, &|_| {}).unwrap();
        for r in RINGS {
            let through: Links = (0..g.node_count() as u32)
                .flat_map(|a| g.edges(a).map(move |b| (a, b)))
                .filter(|&(a, b)| r.crossed(&g.position(a), &g.position(b)))
                .collect();
            println!("{}: {} links", r.id, through.len());
            assert!(!through.is_empty());
            let table = g.gates();
            let k = table.gates.iter().position(|x| x.id == r.id).unwrap();
            let shut = g.with_state(&WorldState::observed()).unwrap();
            let mut state = WorldState::observed();
            state.flags.insert(r.beaten);
            let open = g.with_state(&state).unwrap();
            for (a, b) in through {
                assert!(table.edges.contains(&(a, b, k as u16)), "{a} {b}");
                assert!(!shut.edges(a).contains(&b), "{a} {b}");
                assert!(open.edges(a).contains(&b), "{a} {b}");
            }
        }
    }

    /// The way from one place to another as the page shows it: whether it
    /// is found and open, what closes it, and its points.
    #[allow(clippy::type_complexity)]
    fn way_told(
        graphs: &mut crate::navigate::Graphs,
        map: MapName,
        state: &WorldState,
        at: Point,
        to: Point,
    ) -> (bool, Option<(u32, String)>, Vec<Point>) {
        use crate::navigate::{Follower, Here, Target, explain_closed, explain_closed_link};
        graphs.set_state(state.clone());
        let g = graphs.get(map, &|_| {}).unwrap();
        let world = graphs.world(&|_| {}).unwrap();
        let raw = graphs.raw(map, &|_| {}).unwrap();
        let here = Here {
            map,
            at,
            have_height: true,
        };
        let target = Target {
            route: String::new(),
            waypoint: 0,
            name: String::new(),
            map,
            x: to[0],
            y: to[1],
            h: Some(to[2]),
            dungeon: None,
        };
        let mut p = Follower::default()
            .find(here, target, Some(&g), Some(&world), 0)
            .clone();
        explain_closed(&mut p, &raw, &here, state);
        let all = graphs.world_all(&|_| {}).unwrap();
        explain_closed_link(&mut p, &all, graphs.links(), &here, state);
        let points: Vec<Point> = (p.parts.iter().flat_map(|q| &q.points))
            .chain(&p.points)
            .copied()
            .collect();
        let says = p.blocked.as_ref().map(|b| (b.id, b.says.clone()));
        println!(
            "{at:?} -> {to:?}: {} m, via {}, {says:?}, {} points",
            p.length_m,
            p.via.len(),
            points.len()
        );
        (
            p.found && p.blocked.is_none() && !p.ends_short,
            says,
            points,
        )
    }

    /// Belurat before and after the sealing tree burns: the shadow behind
    /// the theatre and the tower's floors.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_sealing_tree_opens_the_way_to_enir_ilim() {
        let map = MapName::Dlc;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let before = WorldState::observed();
        let mut burnt = WorldState::observed();
        burnt.flags.insert(TREE_BURNT);
        // The stair under the shadow, the lift behind it.
        let (stair, lift) = ([4307.2, 5211.2, 623.2], [4279.0, 5187.0, 626.5]);
        let (ok, says, _) = way_told(&mut graphs, map, &before, stair, lift);
        let seal = "Sealed by shadow. Burn the sealing tree first.";
        assert!(!ok);
        assert_eq!(says, Some((TREE_SEAL, seal.into())));
        assert!(way_told(&mut graphs, map, &burnt, stair, lift).0);
        // The tower's stair, from the landing of its lift to its room.
        let (landing, room) = ([4193.0, 5416.0, 544.5], [4216.0, 5325.0, 567.5]);
        let (ok, says, _) = way_told(&mut graphs, map, &before, landing, room);
        assert!(!ok);
        assert_eq!(says, Some((TREE_FLOORS, TREE_WORDS.into())));
        assert!(way_told(&mut graphs, map, &burnt, landing, room).0);
        assert!(seal.len() <= 47);
        // The door at the tower's foot opens from one side: unlocked here.
        burnt.flags.insert(20000548);
        floors_come(&graphs.raw(map, &|_| {}).unwrap(), &before, &burnt, 300);
    }

    /// Every link on a map's switched floors is closed before the flag and
    /// open with it, and the words fit the game's bar.
    fn floors_come(raw: &Graph, before: &WorldState, after: &WorldState, least: usize) {
        let (shut, open) = (raw.with_state(before), raw.with_state(after));
        let (shut, open) = (shut.unwrap(), open.unwrap());
        for f in FLOORS.iter().filter(|f| f.map == raw.map && !f.gone) {
            let on = |n: u32| f.holds(&raw.position(n));
            let links: Links = (0..raw.node_count() as u32)
                .flat_map(|a| raw.edges(a).map(move |b| (a, b)))
                .filter(|&(a, b)| on(a) || on(b))
                .collect();
            assert!(links.len() >= least, "{} {}", f.id, links.len());
            for (a, b) in links {
                assert!(!shut.edges(a).contains(&b), "{} {a} {b}", f.id);
                assert!(open.edges(a).contains(&b), "{} {a} {b}", f.id);
            }
            assert!(f.says.len() <= 47, "{}", f.says);
        }
    }

    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn mirage_rise_comes_with_its_three_crests() {
        let map = MapName::Overworld;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let before = WorldState::observed();
        let mut there = WorldState::observed();
        there.flags.insert(1039530510);
        let (ground, hall) = ([3055.7, 3010.9, 754.2], [3036.0, 3018.0, 758.4]);
        let (ok, says, _) = way_told(&mut graphs, map, &before, ground, hall);
        assert!(!ok);
        assert_eq!(says, Some((MIRAGE_RISE, MIRAGE_WORDS.into())));
        assert!(way_told(&mut graphs, map, &there, ground, hall).0);
        floors_come(&graphs.raw(map, &|_| {}).unwrap(), &before, &there, 100);
    }

    /// Taylew's Ruined Forge: the room with the ladder to the altar is come
    /// to over the bridge, once a lever has tilted it.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_forges_altar_is_reached_over_the_tilted_bridge() {
        let map = MapName::Dlc;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let entrance = [5296.75, 4310.75, 337.6];
        for item in [
            [5281.7, 4340.9, 337.6],
            [5285.1, 4343.8, 337.6],
            [5266.5, 4330.5, 347.2],
        ] {
            let mut state = WorldState::observed();
            let (ok, says, _) = way_told(&mut graphs, map, &state, entrance, item);
            assert!(!ok, "{item:?}");
            let lever = "Pull the lever at the bridge's upper end first.";
            assert_eq!(says, Some((42031632, lever.into())));
            state.flags.insert(42030632);
            assert!(way_told(&mut graphs, map, &state, entrance, item).0);
        }
    }

    /// The roof of the Lake of Rot's ruins with 924 and the Alabaster Lord's
    /// sword stands 24 m over the lake once its plate is stepped on; the
    /// pillar of the fourth plate lifts the player up to it.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_lake_of_rots_roof_is_reached_by_the_pillar_that_rises() {
        let map = MapName::Underground;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let lake = [2023.75, 4935.75, -48.92];
        for (item, plate, flag) in [
            ([2036.5, 4828.7, -24.7], 12011593, 12010593),
            ([2011.0, 4845.0, -24.7], 12011591, 12010591),
        ] {
            let mut up = WorldState::observed();
            up.flags.extend([12010591, 12010593, 12010594]);
            assert!(way_told(&mut graphs, map, &up, lake, item).0, "{item:?}");
            up.flags.remove(&flag);
            let (ok, says, _) = way_told(&mut graphs, map, &up, lake, item);
            assert!(!ok, "{item:?}");
            assert_eq!(says, Some((plate, RUIN_WORDS.into())));
        }
    }

    /// The Church District under water: beams float to a corpse on a ledge.
    /// Once it is drained they are gone, and what lay there is on the floor.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_drowned_districts_beams_are_gone_with_the_water() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let (walls, ledge) = ([5641.75, 4438.25, 473.99], [5632.8, 4493.3, 474.1]);
        let basin = [5627.75, 4493.25, 459.34];
        let wet = WorldState::observed();
        let mut dry = WorldState::observed();
        dry.flags.insert(21000500);
        let mut told = |s: &WorldState, a, b| way_told(&mut graphs, MapName::Dlc, s, a, b);
        assert!(told(&wet, walls, ledge).0);
        assert!(told(&wet, ledge, walls).0);
        let (ok, _, way) = told(&dry, walls, ledge);
        let beams = FLOORS.iter().find(|f| f.gone).unwrap();
        assert!(!ok || !way.iter().any(|p| beams.holds(p)), "{way:?}");
        assert!(told(&dry, basin, ledge).0);
        assert!(!told(&wet, basin, ledge).0);
        // A plan counts on both: the beams and the drained basin.
        let raw = graphs.raw(MapName::Dlc, &|_| {}).unwrap();
        let planner = crate::plan::Planner::new(vec![raw.clone()], graphs.links().to_vec());
        let all = planner.all(&planner.now(&wet));
        assert!(all.flags.contains(&21000500));
        let gate = raw.gates().gates.iter().find(|g| g.id == beams.id);
        assert!(gate.unwrap().open_in(&all));
    }

    /// Ledges only Torrent reaches, there and back. Without the whistle the
    /// way says what is missing.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn torrent_jumps_to_ledges_nobody_can_walk_to() {
        use MapName::{Overworld, Underground};
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let mut rider = WorldState::observed();
        rider.count_item(crate::paths::asks::WHISTLE, 1);
        let root = [6052.25, 6280.75, 160.14];
        for (map, ground, item, back) in [
            (
                Underground,
                [5223.25, 6455.25, -363.16],
                [5236.3, 6464.8, -365.6],
                true,
            ),
            (
                Overworld,
                [5650.25, 2327.75, 1367.79],
                [5640.4, 2345.7, 1390.6],
                true,
            ),
            (
                Overworld,
                [5670.25, 2307.25, 1366.0],
                [5675.1, 2309.3, 1383.0],
                true,
            ),
            (Overworld, root, [6056.9, 6317.4, 112.5], false),
            (Overworld, root, [6025.6, 6327.1, 113.6], false),
        ] {
            assert!(
                way_told(&mut graphs, map, &rider, ground, item).0,
                "{item:?}"
            );
            let walker = WorldState::observed();
            assert!(
                !way_told(&mut graphs, map, &walker, ground, item).0,
                "{item:?}"
            );
            assert!(
                !back || way_told(&mut graphs, map, &rider, item, ground).0,
                "{item:?}"
            );
        }
    }

    /// The Storehouse's body between the shafts: from the roof of a cage, and
    /// down again by a jump to the floor beside it.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn a_cages_roof_leads_to_the_body_between_the_shafts() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let (floor, body) = ([5504.75, 4301.75, 808.95], [5534.93, 4309.71, 813.98]);
        let state = WorldState::observed();
        for (a, b) in [(floor, body), (body, floor)] {
            assert!(way_told(&mut graphs, MapName::Dlc, &state, a, b).0, "{a:?}");
        }
    }

    /// The ruins of the Lake of Rot: the calculated network's steps on them
    /// are closed until their plate is stepped on, each group by its own.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_ruins_of_the_lake_of_rot_rise_with_their_plates() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let raw = graphs.raw(MapName::Underground, &|_| {}).unwrap();
        let shut = raw.with_state(&WorldState::observed()).unwrap();
        let ruins = FLOORS.iter().filter(|f| f.map == MapName::Underground);
        for f in ruins {
            let of = |id: u32| raw.gates().gates.iter().position(|g| g.id == id);
            let k = of(f.id).unwrap() as u16;
            let links: Vec<_> = (raw.gates().edges.iter()).filter(|e| e.2 == k).collect();
            assert!(links.len() >= 20, "{} {}", f.id, links.len());
            let mut up = WorldState::observed();
            up.flags.insert(f.flag);
            let open = raw.with_state(&up).unwrap();
            for &&(a, b, _) in &links {
                assert!(!shut.edges(a).contains(&b), "{} {a} {b}", f.id);
                let others = raw
                    .gates()
                    .edges
                    .iter()
                    .any(|e| (e.0, e.1) == (a, b) && e.2 != k);
                assert!(others || open.edges(a).contains(&b), "{} {a} {b}", f.id);
            }
            assert!(f.says.len() <= 47, "{}", f.says);
        }
    }

    /// Sellia: each flame takes away its own barriers and no other, and the
    /// words name its tower.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn each_flame_of_sellia_opens_its_own_barriers() {
        let map = MapName::Overworld;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let lit = |flags: &[u32]| {
            let mut s = WorldState::observed();
            s.flags.extend(flags);
            s
        };
        let (sw, n, se) = ([1049390200, 1050390200], 1049390201, 1050390201);
        // From the street into the crypt, up to its boss.
        let (street, crypt) = ([5604.0, 6482.8, 82.2], [5600.3, 6468.5, 83.3]);
        let other = lit(&[sw[0], sw[1], se]);
        for state in [&lit(&[]), &other] {
            let (ok, says, _) = way_told(&mut graphs, map, state, street, crypt);
            assert!(!ok);
            assert_eq!(says, Some((1049391651, SELLIA_N.into())));
        }
        assert!(way_told(&mut graphs, map, &lit(&[n]), street, crypt).0);
        // Along the street, past the porches: open without a flame.
        for (at, to) in [
            ([5618.8, 6556.0, 78.8], [5619.8, 6548.5, 78.8]),
            ([5684.0, 6554.8, 83.5], [5684.0, 6562.8, 83.2]),
            ([5636.0, 6571.5, 78.8], [5636.5, 6580.5, 78.8]),
        ] {
            let (ok, _, points) = way_told(&mut graphs, map, &lit(&[]), at, to);
            // These lie half a metre before a barrier: up to it is enough.
            let there = points.last().is_some_and(|p| dist2(p, &to) < 1.5);
            assert!(ok || there, "{to:?}");
        }
        let raw = graphs.raw(map, &|_| {}).unwrap();
        for (id, flags) in [
            (1049391650, &sw[..]),
            (1049391651, &[n]),
            (1050391652, &[se]),
        ] {
            let table = raw.gates();
            let k = table.gates.iter().position(|g| g.id == id).unwrap();
            let own = raw.with_state(&lit(flags)).unwrap();
            let rest: Vec<u32> = [sw[0], sw[1], n, se]
                .into_iter()
                .filter(|f| !flags.contains(f))
                .collect();
            let rest = raw.with_state(&lit(&rest)).unwrap();
            let mut links = 0;
            for &(a, b, _) in table.edges.iter().filter(|e| e.2 as usize == k) {
                assert!(own.edges(a).contains(&b), "{id} {a} {b}");
                assert!(!rest.edges(a).contains(&b), "{id} {a} {b}");
                links += 1;
            }
            assert!(links >= 2, "{id} {links}");
        }
    }

    /// Six places the mod once knew no way to: the flames on Sellia's three
    /// towers up their ladders, a torch behind a bookcase and a glovewort
    /// each behind a lever, and a pickup beside a ruin that is still down.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn six_places_once_without_a_way() {
        let (o, u, d) = (MapName::Overworld, MapName::Underground, MapName::Dlc);
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let on = |flags: &[u32]| {
            let mut s = WorldState::observed();
            s.flags.extend(flags);
            s
        };
        let backstreets = [5632.5, 6473.0, 99.4];
        for tower in [
            [5610.2, 6615.3, 97.9],
            [5619.3, 6527.1, 103.7],
            [5670.9, 6591.8, 105.1],
        ] {
            let up = way_told(&mut graphs, o, &on(&[]), backstreets, tower);
            assert!(up.0, "{tower:?} {:?}", up.1);
            let end = up.2.last().unwrap();
            assert!((end[2] - tower[2]).abs() < 1.0, "{tower:?} {end:?}");
            assert!(way_told(&mut graphs, o, &on(&[]), tower, backstreets).0);
        }
        // Rot Grease lies on the lake floor; the ruin beside it is down.
        let (shore, grease) = ([2067.8, 4603.2, -39.9], [2036.2, 4658.4, -48.3]);
        let way = way_told(&mut graphs, u, &on(&[]), shore, grease);
        assert!(way.0, "{:?}", way.1);
        assert!((way.2.last().unwrap()[2] + 48.92).abs() < 0.1);
        // Each lever is reached first, and the place only once it is pulled.
        for (from, lever, flag, id, place) in [
            (
                [5450.5, 6184.4, -555.0],
                [5410.95, 6173.9, -548.0],
                28008500,
                28001501,
                [5387.0, 6192.9, -550.6],
            ),
            (
                [6142.5, 5286.0, -340.0],
                [6193.02, 5226.86, -340.0],
                40020460,
                40021400,
                [6185.1, 5296.1, -335.0],
            ),
            // And on over it: the ashes at the end of the way behind.
            (
                [6142.5, 5286.0, -340.0],
                [6193.02, 5226.86, -340.0],
                40020460,
                40021400,
                [6179.3, 5325.3, -344.9],
            ),
        ] {
            assert!(way_told(&mut graphs, d, &on(&[]), from, lever).0, "{id}");
            let (ok, says, _) = way_told(&mut graphs, d, &on(&[]), from, place);
            assert!(!ok, "{id}");
            assert_eq!(says.map(|s| s.0), Some(id));
            assert!(
                way_told(&mut graphs, d, &on(&[flag]), from, place).0,
                "{id}"
            );
        }
    }

    /// Ladders the lists once lacked: Leyndell's kicked down one, by the flag
    /// of the city's own state; the one a gesture makes appear; and the two
    /// up to the fourth flame of Ordina.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn ladders_the_lists_once_lacked() {
        let map = MapName::Overworld;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let on = |flags: &[u32]| {
            let mut s = WorldState::observed();
            s.flags.extend(flags);
            s
        };
        let climbs = |points: &[Point], x: f32| {
            let on = |p: &Point| dist2(p, &[x, 3725.57, 0.0]) < 0.6;
            points
                .windows(2)
                .any(|w| on(&w[0]) && w[1][2] - w[0][2] > 9.0)
        };
        let (below, above) = ([4321.75, 3726.25, 1117.52], [4330.75, 3722.75, 1127.52]);
        for (flags, up) in [
            (&[][..], false),
            (&[11000578], true),
            (&[300], false),
            (&[300, 11000578], false),
            (&[300, 11050578], true),
        ] {
            let way = way_told(&mut graphs, map, &on(flags), below, above);
            assert_eq!(climbs(&way.2, 4327.05), up, "{flags:?}");
            assert_eq!(way.0 && dist2(&way.2[0], &below) < 2.0, way.0);
        }
        let (tower, stone) = ([1572.5, 5602.7, 263.5], [1577.8, 5577.2, 291.2]);
        let (ok, says, _) = way_told(&mut graphs, map, &on(&[]), tower, stone);
        assert!(!ok);
        let words = "Use Erudition with a glintstone crown on.";
        assert_eq!(says, Some((1034431580, words.into())));
        assert!(way_told(&mut graphs, map, &on(&[1034430580]), tower, stone).0);
        let (grace, flame) = ([5278.6, 1955.7, 1285.9], [5319.9, 1903.9, 1316.3]);
        let way = way_told(&mut graphs, map, &on(&[]), grace, flame);
        assert!(way.0, "{:?}", way.1);
        assert!((way.2.last().unwrap()[2] - flame[2]).abs() < 0.5);
        assert!(way_told(&mut graphs, map, &on(&[]), flame, grace).0);
    }

    /// The Study Hall as found and turned over: the floors of one are there
    /// at a time, the bridge and the Divine Tower are reached through the
    /// turned one, and each asks for what makes it appear.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_study_hall_turns_over() {
        let map = MapName::Overworld;
        let entrance = [2905.2, 5140.4, 242.6];
        let bridge = [2970.5, 5194.7, 395.6];
        let tower = [3345.3, 5134.2, 685.9];
        let second_lift = [2931.2, 5250.0, 276.8];
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let mut way = |state: &WorldState, at: Point, to: Point| {
            let (ok, says, points) = way_told(&mut graphs, map, state, at, to);
            let halls: HashSet<bool> = points.iter().filter_map(hall_turned).collect();
            (ok, says, halls)
        };
        let found = WorldState::observed();
        let mut turned = WorldState::observed();
        turned.flags.insert(HALL_FLAG);
        for to in [bridge, tower] {
            let (ok, says, halls) = way(&found, entrance, to);
            assert!(!ok && !halls.contains(&true));
            assert_eq!(says, Some((STATUE_PEDESTAL, PUT_STATUE.into())));
            let (ok, says, halls) = way(&turned, entrance, to);
            // On to the tower a plain door may ask to be opened.
            let door = to == tower && says.is_some_and(|s| s.0 == 34111540);
            assert!((ok || door) && !halls.contains(&false));
        }
        // As found: to the call of the hall's own first lift.
        let (_, says, halls) = way(&found, entrance, second_lift);
        // (Platform 34111510; its link asks first and names the gate.)
        assert_eq!(says.map(|s| s.0), Some(34111511));
        // Its foot lies at the hall's edge, the line ends short of it.
        assert!(!halls.contains(&true));
        let (ok, says, _) = way(&turned, entrance, second_lift);
        assert!(!ok);
        assert_eq!(says, Some((HALL, TAKE_STATUE.into())));

        let raw = graphs.raw(map, &|_| {}).unwrap();
        // A plan that holds the statue may use either.
        let mut plan = WorldState::fresh();
        plan.count_item(STATUE, 1);
        for (state, gone) in [(&found, Some(true)), (&turned, Some(false)), (&plan, None)] {
            let g = raw.with_state(state).unwrap();
            let mut n = [0, 0];
            for a in 0..g.node_count() as u32 {
                let of = |n: u32| hall_turned(&g.position(n));
                for b in raw.edges(a) {
                    let (p, q) = (of(a), of(b));
                    assert!(p == q || p.is_none() || q.is_none(), "{a} {b}");
                    let Some(t) = p.or(q) else { continue };
                    n[usize::from(t)] += 1;
                    if Some(t) == gone {
                        assert!(!g.edges(a).contains(&b), "{a} {b}");
                    }
                }
            }
            assert!(n[0] > 1000 && n[1] > 1000, "{n:?}");
        }
        for t in [PUT_STATUE, TAKE_STATUE] {
            assert!(t.len() <= crate::itemgates::SAYS_MAX, "{t}");
        }
    }

    /// A new character is led to the lord of Stormveil through the castle,
    /// not round it to the door behind him that he keeps locked. Beaten, he
    /// opens it.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_door_behind_stormveils_lord_opens_with_his_death() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let map = MapName::Overworld;
        let first_step = [3699.2, 7350.5, 92.0];
        let secluded_cell = [3141.4, 6496.9, 355.5];
        let lord = [3095.74, 6462.04, 347.36];
        let d = DOORWAYS.iter().find(|d| d.gate == 10001540).unwrap();
        let through = |points: &[Point]| points.windows(2).any(|w| d.crossed(&w[0], &w[1]));
        let mut state = WorldState::observed();
        for (from, fog) in [(first_step, 10001850), (secluded_cell, 10001800)] {
            let (_, says, points) = way_told(&mut graphs, map, &state, from, lord);
            assert!(!through(&points));
            assert_eq!(says.map(|s| s.0), Some(fog));
            state.flags.insert(10000850);
        }
        let g = graphs.raw(map, &|_| {}).unwrap();
        let table = g.gates();
        let k = table.gates.iter().position(|x| x.id == d.gate).unwrap();
        let mine: Vec<_> = table.edges.iter().filter(|e| e.2 as usize == k).collect();
        assert!(!mine.is_empty());
        let shut = g.with_state(&state).unwrap();
        state.flags.insert(10000800);
        let open = g.with_state(&state).unwrap();
        for &&(a, b, _) in &mine {
            assert!(!shut.edges(a).contains(&b), "{a} {b}");
            assert!(open.edges(a).contains(&b), "{a} {b}");
        }
    }

    /// No step of any network passes a measured doorway without its gate.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn no_step_passes_a_doorway_unheld() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            let g = graphs.raw(map, &|_| {}).unwrap();
            let table = g.gates();
            for d in doorways(map).iter().filter(|d| !free(d.gate)) {
                // The city's other state has no such door, or one of its own.
                let k = table.gates.iter().position(|x| x.id == d.gate);
                let other = k.map_or(Vec::new(), |k| super::super::city::other_state(table, k));
                let there = |n: &u32| !super::super::city::among(&other, *n);
                let near = g.index.near(d.at[0], d.at[1], REACH_M);
                for a in near.into_iter().filter(there) {
                    for b in g.edges(a) {
                        let (p, q) = (g.position(a), g.position(b));
                        let mut on = table.on(a, b).iter();
                        let held = on.any(|e| table.gates[e.2 as usize].id == d.gate);
                        let held = held && d.way != Way::Never;
                        assert!(held || !d.binds(&p, &q), "{} {p:?} -> {q:?}", d.gate);
                    }
                }
            }
        }
        // The two sealed houses of Sellia: the way stops and says why.
        let state = WorldState::observed();
        let from = [5660.0, 6570.0, 79.0];
        for (to, gate) in [
            ([5639.4, 6579.2, 78.9], 1050391651),
            ([5681.5, 6562.2, 83.3], 1050391650),
        ] {
            let (ok, says, _) = way_told(&mut graphs, MapName::Overworld, &state, from, to);
            println!("{to:?} {ok} {says:?}");
            if graphs
                .raw(MapName::Overworld, &|_| {})
                .unwrap()
                .exact_points()
                > 0
            {
                assert!(!ok && says.is_some_and(|s| s.0 == gate), "{to:?}");
            }
        }
    }

    /// From Volcano Manor to Prison Town the way leads through the drawing
    /// room's hidden wall and says so, never through the painting.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_manor_leads_through_its_hidden_wall() {
        let map = MapName::Overworld;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let (manor, church) = ([2228.8, 2894.4, 983.9], [2124.9, 2947.8, 969.7]);
        let painting = DOORWAYS.iter().find(|d| d.at == [2187.62, 2895.94, 983.0]);
        let mut state = WorldState::observed();
        // The drawing room is open.
        state.flags.extend([16000552, 16008552]);
        for hit in [false, true] {
            if hit {
                state.flags.insert(16000622);
            }
            let (ok, _, points) = way_told(&mut graphs, map, &state, manor, church);
            assert!(ok);
            assert!(
                !points
                    .windows(2)
                    .any(|w| painting.unwrap().crossed(&w[0], &w[1]))
            );
            // The line ends in front of the wall until a hit has opened it.
            let raw = graphs.raw(map, &|_| {}).unwrap();
            let stop = raw.standing_wall(None, &points, None, &state);
            println!("{hit} {:?} of {points:?}", stop.as_ref().map(|s| s.0));
            assert_eq!(stop.map(|s| s.2.id), (!hit).then_some(16001622));
        }
    }

    /// The hidden walls the file dropped: the way behind each ends in front of
    /// it and names it until a hit has opened it. The floor over the wall in
    /// the Caelid catacombs stays open.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn walls_the_file_dropped_stop_the_way() {
        let (land, dlc) = (MapName::Overworld, MapName::Dlc);
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for (map, gate, flag, from, to) in [
            (
                dlc,
                21001570,
                21000570,
                [5476.25, 4502.25, 568.0],
                [5466.75, 4510.25, 568.0],
            ),
            (
                land,
                30181570,
                30180570,
                [5756.25, 2729.25, 1392.78],
                [5759.6, 2729.2, 1392.9],
            ),
            (
                land,
                30151571,
                30150571,
                [5309.25, 7146.75, 34.3],
                [5308.1, 7149.9, 34.4],
            ),
            (
                land,
                31191604,
                31190604,
                [2578.75, 3308.75, 631.36],
                [2577.1, 3307.2, 631.1],
            ),
        ] {
            for hit in [false, true] {
                let mut state = WorldState::observed();
                if hit {
                    state.flags.insert(flag);
                }
                let (ok, _, points) = way_told(&mut graphs, map, &state, from, to);
                assert!(ok, "{gate}");
                let raw = graphs.raw(map, &|_| {}).unwrap();
                let stop = raw.standing_wall(None, &points, None, &state);
                assert_eq!(stop.map(|s| s.2.id), (!hit).then_some(gate), "{gate}");
            }
        }
        // The judge names the wall on a step over it, too: the floor above
        // still leads across with the wall shut.
        let (from, to) = ([5303.25, 7146.25, 38.38], [5308.25, 7146.75, 39.31]);
        let state = WorldState::observed();
        for (from, to) in [(from, to), (to, from)] {
            let (ok, _, points) = way_told(&mut graphs, land, &state, from, to);
            assert!(ok);
            let raw = graphs.raw(land, &|_| {}).unwrap();
            assert!(raw.standing_wall(None, &points, None, &state).is_none());
            assert!(dist2(&from, &to) + 12. > points.windows(2).map(|w| dist2(&w[0], &w[1])).sum());
        }
    }

    /// The statue in the Shadow Keep: no way past it before the gesture, and
    /// the words name the gesture.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_statue_asks_for_its_gesture() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let raw = graphs.raw(MapName::Dlc, &|_| {}).unwrap();
        let table = raw.gates();
        let k = (table.gates.iter()).position(|g| g.id == 21011576).unwrap();
        assert!(table.gates[k].text.contains("O Mother"));
        let mine: Links = (table.edges.iter())
            .filter(|e| e.2 as usize == k)
            .map(|e| (e.0, e.1))
            .collect();
        assert!(!mine.is_empty());
        for (flags, open) in [(&[][..], false), (&[21010576][..], true)] {
            let mut state = WorldState::observed();
            state.flags.extend(flags);
            let g = raw.with_state(&state).unwrap();
            let on = |&(a, b): &(u32, u32)| g.edges(a).contains(&b);
            assert!(mine.iter().all(|e| on(e) == open), "{open}");
        }
    }

    /// A door of the surface that opens from the side of `front` only: shut
    /// and open, from both sides.
    fn opens_from_the_front_only(gate: u32, front: Point, back: Point) {
        let map = MapName::Overworld;
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let raw = graphs.raw(map, &|_| {}).unwrap();
        let d = (DOORWAYS.iter()).find(|d| d.gate == gate).unwrap();
        assert!(d.from(&back)[0] < 0.0 && d.from(&front)[0] > 0.0);
        let table = raw.gates();
        let k = (table.gates.iter()).position(|g| g.id == d.gate).unwrap();
        let mine: Links = (table.edges.iter())
            .filter(|e| e.2 as usize == k)
            .map(|&(a, b, _)| (a, b))
            .collect();
        let shut = raw.with_state(&WorldState::fresh()).unwrap();
        for before in [false, true] {
            let from = |&&(a, _): &&(u32, u32)| (d.from(&raw.position(a))[0] > 0.0) == before;
            let &(a, b) = mine.iter().find(from).unwrap();
            assert_eq!(shut.edges(a).contains(&b), before);
            let live = WorldState::observed();
            let (why, ..) = raw.blocked_walk(&[a, b], raw.position(a), &live).unwrap();
            let says = ["Opens from the other side", "Open the door from this side"];
            assert_eq!((why.id, &why.says[..]), (d.gate, says[before as usize]));
        }
        let mut way = |flag: Option<u32>, at, to| {
            let mut state = WorldState::observed();
            state.flags.extend(flag);
            let (open, says, points) = way_told(&mut graphs, map, &state, at, to);
            let through = points.windows(2).any(|w| d.crossed(&w[0], &w[1]));
            (open, says.map(|s| s.0), through)
        };
        // Shut: from the back never through it, from the front up to it.
        assert!(!way(None, back, front).2);
        assert_eq!(way(None, front, back), (false, Some(d.gate), false));
        let rule = RULES.iter().find(|r| r.id == gate).unwrap();
        for &flag in rule.flags {
            assert_eq!(way(Some(flag), back, front), (true, None, true));
            assert_eq!(way(Some(flag), front, back), (true, None, true));
        }
    }

    /// Gael Tunnel's rear door opens from inside the tunnel only (tried in
    /// the game); the file has it the other way round.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn gael_tunnels_rear_door_opens_from_inside() {
        opens_from_the_front_only(32071560, [4794.9, 6437.7, 106.8], [4701.8, 6404.9, 90.6]);
    }

    /// The gate between the two ladders of Leyndell's well opens from the
    /// foot of the upper one (tried in the game), not from the sewers.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_wells_gate_opens_on_the_way_down() {
        opens_from_the_front_only(
            11001554,
            [4248.0, 3472.75, 1014.25],
            [4261.3, 3468.3, 1014.0],
        );
    }

    /// The two seals at the Main Academy Gate stop nobody: past each of them
    /// a walk leads on without the key, there and back.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_inner_academy_seals_are_free_to_walk_past() {
        let seals = [
            ([1845.5, 4779.4, 321.3], [1852.9, 4784.4, 321.0]),
            ([1840.1, 4749.4, 321.3], [1843.7, 4741.8, 321.3]),
        ];
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let raw = graphs.raw(MapName::Overworld, &|_| {}).unwrap();
        let gates = &raw.gates().gates;
        // The stock file has both as key doors.
        for id in INNER_SEALS {
            let k = gates.iter().position(|g| g.id == *id);
            let edges = &raw.gates().edges;
            assert!(k.is_none_or(|k| edges.iter().all(|e| e.2 as usize != k)));
        }
        let state = WorldState::observed();
        for (inside, outside) in seals {
            for (a, b) in [(inside, outside), (outside, inside)] {
                let (open, says, points) = way_told(&mut graphs, MapName::Overworld, &state, a, b);
                assert!(open && says.is_none(), "{a:?} {b:?} {says:?}");
                let length: f32 = (points.windows(2))
                    .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                    .sum();
                assert!(length < 40.0, "{a:?} {b:?} {length} m");
            }
        }
    }

    /// Raya Lucaria's seals: with the key the way goes on at the other end
    /// of the seal, both ways at both gates; without it the way ends there
    /// and asks for the key.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_academy_seals_carry_a_key_holder_across() {
        use crate::navigate::{Follower, Graphs, Here, Target, explain_ways};
        let (main, map) = ([1828.2, 4767.4, 321.7], MapName::Overworld);
        let gates = [
            ([2026.5, 5054.9, 268.1], [1035451611, 1035461600]),
            ([2088.8, 4322.5, 321.0], [1036471601, 1035461601]),
        ];
        for key in [false, true] {
            let mut state = WorldState::observed();
            if key {
                state.count_item(ACADEMY_KEY, 1);
            }
            let mut graphs = Graphs::default();
            graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
            graphs.set_state(state.clone());
            let g = graphs.get(map, &|_| {}).unwrap();
            let world = graphs.world(&|_| {}).unwrap();
            let raw = graphs.raw(map, &|_| {}).unwrap();
            let all = graphs.world_all(&|_| {}).unwrap();
            let links = graphs.links().to_vec();
            for (gate, ids) in gates {
                for (at, to, id) in [(gate, main, ids[0]), (main, gate, ids[1])] {
                    let have_height = true;
                    let here = Here {
                        map,
                        at,
                        have_height,
                    };
                    let target = Target {
                        route: String::new(),
                        waypoint: 0,
                        name: String::new(),
                        map,
                        x: to[0],
                        y: to[1],
                        h: Some(to[2]),
                        dungeon: None,
                    };
                    let mut p = Follower::default()
                        .find(here, target, Some(&g), Some(&world), 0)
                        .clone();
                    let every = || Some((all.clone(), links.clone()));
                    explain_ways(&mut p, Some(&raw), every, &here, &state);
                    if key {
                        assert!(p.found && p.blocked.is_none(), "{id}");
                        assert!(p.via.len() == 1 && p.length_m < 120., "{id} {}", p.length_m);
                    } else if let Some(b) = &p.blocked {
                        // Beyond the east seal the bridge is broken: no walk
                        // leads on, so the south seal is named there too.
                        // Where no step crosses the seal, its button says it.
                        let button = [1035451600, 1036471600, 1035461600, 1035461601];
                        let seal = SEALS.iter().any(|s| s.0 == b.id) || button.contains(&b.id);
                        assert!(seal, "{id}: {}", b.id);
                        assert_eq!(b.item, Some(ACADEMY_KEY));
                        let says = b.says.to_lowercase();
                        assert!(says.contains("needs an academy glintstone key"), "{says}");
                    } else {
                        // Out of the Academy another way is open.
                        assert!(p.found && at == main, "{id} {} {:?}", p.found, p.ends_off_m);
                    }
                }
            }
        }
    }

    #[test]
    fn the_crater_list_reads_and_keeps_its_two_grounds_apart() {
        let mut seen = std::collections::HashMap::new();
        let mut steps = 0;
        for line in CRATER.lines() {
            let (kind, at) = line.split_once('\t').unwrap();
            assert!(kind == "cover" || kind == "way", "{line}");
            let at: Vec<f32> = at.split('\t').map(|v| v.parse().unwrap()).collect();
            match at.len() {
                3 => assert!(
                    seen.insert(line.split_once('\t').unwrap().1, kind)
                        .is_none()
                ),
                6 => steps += 1,
                n => panic!("{n} numbers: {line}"),
            }
        }
        let count = |k| seen.values().filter(|v| **v == k).count();
        assert!(count("cover") > 1500 && count("way") > 40 && steps > 1000);
        // The way ends at the doorway where the connection begins.
        assert_eq!(seen.get("4442.03\t7213.60\t-67.40"), Some(&"way"));
    }

    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_crater_is_crossed_before_the_star_and_gone_into_after_it() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let rim = [4450.35, 7181.83, 23.08];
        for fell in [false, true] {
            let flags = if fell {
                vec![1252380800, STAR_FELL]
            } else {
                vec![]
            };
            graphs.set_state(crate::ways::WorldState::read(flags, []));
            let w = graphs.world(&|_| ()).unwrap();
            let over = MapName::Overworld;
            let down = w.find(
                over,
                rim,
                true,
                MapName::Underground,
                [4442.03, 7213.6],
                Some(-67.4),
            );
            assert_eq!(down.is_ok(), fell);
            if let Ok(r) = down {
                assert!(r.length_m < 260. && r.via.len() == 1, "{}", r.length_m);
            }
            // Straight over the ground of before, or not at all: round the hole.
            let across = w.find(
                over,
                [4560., 7290., 16.5],
                true,
                over,
                [4340., 7250.],
                Some(20.),
            );
            assert_eq!(across.is_ok_and(|r| r.length_m < 300.), !fell);
        }
    }
}
