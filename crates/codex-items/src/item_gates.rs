//! What blocks the items (the item gates): a reviewed table and three
//! rules over the list, written into `items.json` (`gates`, and the gate
//! ids of each entry, the first to pass first). `codex_core::itemgates`
//! reads them against the game; a quest's reward is not here, as its quest
//! already says what it waits on (`quests.json`).
//!
//! Only gates that are well confirmed are listed. An entry without one is
//! "none found", which is not "free": nothing is said of it.

use codex_core::itemgates::{Gate, Kind as How};

use crate::{EntrySource, ItemEntry, Kind, Place};

/// The game's teardrop scarabs (`NpcParam` rows).
const SCARABS: std::ops::Range<i32> = 41_900_000..42_000_000;
/// What the scarabs nobody sees carry: their place in the map gives them
/// `SpEffectSetParam` 41900040 or 41900041, whose effect 12630 hides them
/// until they are hit (read from the game's maps, 2026-12-30).
const UNSEEN: [u32; 10] = [
    540_120,
    540_204,
    540_304,
    540_314,
    540_334,
    540_370,
    540_410,
    540_416,
    540_510,
    1_049_577_720,
];
/// Flags of what the characters hand over or drop: with them, not at a
/// place, so no gate of a place holds for it.
const OF_CHARACTERS: std::ops::Range<u32> = 400_000..401_000;

#[derive(Clone, Copy)]
struct Row {
    id: &'static str,
    kind: How,
    says: &'static str,
    says_named: Option<&'static str>,
    how: &'static str,
    how_named: Option<&'static str>,
    met: &'static [u32],
    flags: &'static [&'static [u32]],
    items: &'static [[u32; 2]],
    far: bool,
    tag_only: bool,
}

const ROW: Row = Row {
    id: "",
    kind: How::Lock,
    says: "",
    says_named: None,
    how: "",
    how_named: None,
    met: &[],
    flags: &[],
    items: &[],
    far: false,
    tag_only: false,
};

/// In the order they are passed on the way to an item.
const ROWS: &[Row] = &[
    // Radahn's and Mohg's defeat.
    // https://news.xbox.com/en-us/2024/06/20/elden-ring-shadow-of-the-erdtree-dlc-how-to-access/
    Row {
        id: "dlc",
        says: "In the Realm of Shadow, not open yet",
        how: "In the Realm of Shadow, which opens once two great bosses of the Lands Between are beaten.",
        how_named: Some(
            "In the Realm of Shadow: beat Starscourge Radahn and Mohg, Lord of Blood, then touch the withered arm.",
        ),
        flags: &[&[1_252_380_800, 12_050_800]],
        far: true,
        ..ROW
    },
    // common.emevd, event 900: the capital's change.
    Row {
        id: "ashen-capital",
        says: "Only there late in the story",
        how: "Only there late in the story, once the Royal Capital has changed.",
        how_named: Some(
            "In the Ashen Capital: Leyndell turns to ash once Maliketh, the Black Blade is beaten.",
        ),
        flags: &[&[300]],
        far: true,
        ..ROW
    },
    // The seals' own flags (m60_35_46, goods 8109), or a grace lit inside:
    // the key can be given away.
    // https://gamesradar.com/uk/elden-ring-raya-lucaria-academy-glintstone-key
    Row {
        id: "academy-key",
        says: "Sealed: needs an Academy Glintstone Key",
        how: "The Academy of Raya Lucaria is sealed: an Academy Glintstone Key opens it.",
        flags: &[
            &[1_035_450_605],
            &[1_036_470_605],
            &[71_400],
            &[71_401],
            &[71_402],
            &[71_403],
        ],
        items: &[[8109, 1]],
        ..ROW
    },
    // The fight's flag, or its reward's.
    // https://eldenring.wiki.fextralife.com/Pidia
    Row {
        id: "three-sisters-loretta",
        says: "Locked: beat the boss of Caria Manor first",
        says_named: Some("Locked: beat Royal Knight Loretta in Caria Manor"),
        how: "The Three Sisters lie behind the boss at the end of Caria Manor.",
        how_named: Some(
            "The Three Sisters lie behind Royal Knight Loretta, the boss at the end of Caria Manor.",
        ),
        flags: &[&[1_035_500_800], &[510_810]],
        ..ROW
    },
    // m60_34_50, common_func 900055278; met: Ranni's line.
    // https://eldenring.wiki.fextralife.com/Seluvis's+Rise
    Row {
        id: "seluvis-rise",
        says: "Sealed: a quest in the middle tower nearby opens it",
        says_named: Some("Sealed: serve Ranni, see all downstairs, then Ranni again"),
        how: "The tower is sealed. A quest that starts in the middle one of the Three Sisters opens it.",
        how_named: Some(
            "The tower is sealed. In Ranni's Rise: serve Ranni, talk to everyone downstairs, then to Ranni again.",
        ),
        met: &[1_042_369_407, 1_034_509_413, 1_034_509_411],
        flags: &[&[1_034_500_739]],
        ..ROW
    },
    // The statue's own flag (m60_34_45, common_func 90005620).
    // https://segmentnext.com/elden-ring/dungeons/academy-crystal-cave
    Row {
        id: "crystal-cave-seal",
        says: "Sealed: needs two Stonesword Keys",
        how: "Academy Crystal Cave is sealed: the statue at its mouth takes two Stonesword Keys.",
        flags: &[&[1_034_450_570]],
        items: &[[8000, 2]],
        ..ROW
    },
    // The fight's flag, or its reward's.
    Row {
        id: "crystal-cave-boss",
        says: "Locked: beat the boss of Academy Crystal Cave first",
        how: "The way up to it starts behind the boss of Academy Crystal Cave.",
        flags: &[&[31_060_800], &[520_380]],
        ..ROW
    },
    // The chest's own flag (ObjAct 14003606).
    Row {
        id: "palace-key-chest",
        says: "Locked: needs the Discarded Palace Key",
        how: "The chest takes the Discarded Palace Key, which comes late in a quest.",
        how_named: Some(
            "The chest takes the Discarded Palace Key, which comes late in Ranni the Witch's quest.",
        ),
        met: &[1_042_369_407, 1_034_509_413, 1_034_509_411],
        flags: &[&[14_000_676]],
        items: &[[8199, 1]],
        ..ROW
    },
    // The door's own flags (m60_35_50, ObjAct 1035503560).
    Row {
        id: "night-and-flame-door",
        kind: How::Door,
        says: "The door opens from inside: come in from the roof",
        how: "The door of this room opens only from inside: come in from above, over the walkway and the roof.",
        flags: &[&[1_035_500_560], &[1_035_508_560]],
        ..ROW
    },
    // The bells' events (m61_50_40, m61_53_46) ask for goods 2008008 before
    // they let the player ring, and hand the talisman over themselves.
    Row {
        id: "finger-ruins-bell",
        says: "Hangs on a bell: ring it with the Hole-Laden Necklace",
        how: "It hangs on the great bell of the finger ruins. The bell can be rung with the Hole-Laden Necklace, which comes with a quest in the Cathedral of Manus Metyr.",
        items: &[[2_008_008, 1]],
        ..ROW
    },
    // What carries it. Open once picked up, which every list knows.
    Row {
        id: "scarab-invisible",
        kind: How::Drop,
        says: "Kill the invisible Teardrop Scarab (find its footprints)",
        how: "Carried by an invisible Teardrop Scarab. It leaves glowing footprints: wait on them and strike when it comes round. One hit is enough. It comes back after a rest.",
        ..ROW
    },
    Row {
        id: "scarab",
        kind: How::Drop,
        says: "Kill the Teardrop Scarab (it flees, back after a rest)",
        how: "Carried by a Teardrop Scarab: kill it. It rolls about and flees, and comes back after a rest.",
        ..ROW
    },
    Row {
        id: "enemy-drop",
        kind: How::Drop,
        says: "Dropped by an enemy here",
        how: "Dropped by an enemy here: kill it.",
        tag_only: true,
        ..ROW
    },
    Row {
        id: "boss-reward",
        kind: How::Boss,
        says: "Reward for beating the boss here",
        how: "Reward for beating the boss here.",
        tag_only: true,
        ..ROW
    },
];

/// The table, as the list carries it.
pub fn table() -> Vec<Gate> {
    ROWS.iter()
        .map(|r| Gate {
            id: r.id.into(),
            kind: r.kind,
            says: r.says.into(),
            says_named: r.says_named.map(Into::into),
            how: r.how.into(),
            how_named: r.how_named.map(Into::into),
            met: r.met.to_vec(),
            flags: r.flags.iter().map(|f| f.to_vec()).collect(),
            items: r.items.to_vec(),
            far: r.far,
            tag_only: r.tag_only,
        })
        .collect()
}

fn in_dlc(p: &Place) -> bool {
    let b = p.block.as_bytes();
    b.starts_with(b"m61")
        || b.starts_with(b"m4")
        || (b.starts_with(b"m2") && (b'0'..=b'8').contains(&b[2]))
}

fn blocked_by(id: &str, e: &ItemEntry) -> bool {
    // An item the game puts in one of several places: only what blocks
    // all of them.
    let all = |f: &dyn Fn(&Place) -> bool| !e.places.is_empty() && e.places.iter().all(f);
    let placed = !OF_CHARACTERS.contains(&e.flag) && e.source != EntrySource::Npc;
    let scarab = e.npc.is_some_and(|n| SCARABS.contains(&n));
    let boss = e.source == EntrySource::Boss;
    match id {
        "dlc" => all(&in_dlc),
        "ashen-capital" => placed && all(&|p| p.block.starts_with("m11_05")),
        // Terra Magica's chest is reached over the roof only.
        "academy-key" => placed && e.flag != 14_007_920 && all(&|p| p.block.starts_with("m14_00")),
        "three-sisters-loretta" => {
            [60_430, 60_102, 540_200, 1_034_507_090, 1_034_517_900].contains(&e.flag)
        }
        "seluvis-rise" => e.flag == 60_430,
        "crystal-cave-seal" => {
            e.flag == 14_007_920 || (placed && all(&|p| p.block.starts_with("m31_06")))
        }
        "crystal-cave-boss" => e.flag == 14_007_920,
        "palace-key-chest" => e.flag == 114,
        "night-and-flame-door" => e.flag == 1_035_507_900,
        "finger-ruins-bell" => [2_050_407_000, 2_053_467_600].contains(&e.flag),
        "scarab-invisible" => e.kind == Kind::Enemy && scarab && UNSEEN.contains(&e.flag),
        "scarab" => e.kind == Kind::Enemy && scarab && !UNSEEN.contains(&e.flag),
        // A named one is a character or an invader: not reviewed yet, but
        // for the three Nameless White Masks: invaders, whose spot is on no
        // floor a way leads to.
        "enemy-drop" => {
            e.kind == Kind::Enemy && !scarab && (e.who.is_none() || e.flag == 12_057_950)
        }
        "boss-reward" => boss,
        _ => false,
    }
}

/// The ids of the gates before an entry, the first to pass first.
pub fn of(e: &ItemEntry) -> Vec<String> {
    if e.kind == Kind::Gathered {
        return Vec::new();
    }
    ROWS.iter()
        .filter(|r| blocked_by(r.id, e))
        .map(|r| r.id.to_string())
        .collect()
}

#[cfg(test)]
mod tests;
