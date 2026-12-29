//! Connections between the walking graphs (`codex_core::paths::Link`):
//! the ways from the surface to the underground and between its parts
//! that the navmeshes do not hold, read from the player's own game files
//! when the graphs are built.
//!
//! - **The lifts of the wells and of the underground.** Such a lift has
//!   a lever at each floor it stops at (assets `AEG239_020`, `_021`,
//!   `_023`, with an entity id) around its platform (`AEG239_010`,
//!   `_013`). A well's top lever is in its overworld block and the lever
//!   at the bottom in the underground's block, right under it on the
//!   map. Levers and platforms within [`LIFT_PAIR_M`] of each other on
//!   the map are one lift; it joins its floors, each to the next, both
//!   ways. (The platform's own height says nothing: it is where the
//!   model's foot is.)
//! - **Sending gates and coffins.** An event that waits for the action
//!   button on an asset and then warps the player (`2003:14`, or with a
//!   cutscene `2002:11`: the stone coffins) names the asset and the point
//!   the player comes out at by their entity ids; the map layouts place
//!   both. Most are started from the blocks' scripts through a shared
//!   event with the ids as arguments. One way only.
//! - **The descent into Nokron** is no asset and no event: after
//!   Radahn the star's crater opens in Limgrave (a block the game swaps
//!   in), and the way down its ledges is a row of drops. It is listed by
//!   hand ([`DESCENTS`]), by its coordinates.
//! - **The ways on between the underground's areas.** The underground's
//!   navmeshes fall into one piece per area: where the game's way from
//!   one to the next is a drop off a ledge or stairs no navmesh covers,
//!   the graph has a gap of a few metres. The gaps on the game's main way
//!   (the stairs from the Siofra well's second lift to the river, the
//!   drops from Nokron's roofs to the Ancestral Woods, into the aqueduct,
//!   from the Great Waterfall Crest into the Deeproot Depths, and off the
//!   ledge the Mohgwyn gate lets out on) are listed by hand too, by the
//!   two nearest points of the pieces.
//!
//! - **The lifts of Leyndell and of the Divine Towers** have levers and
//!   platforms of their own models; they are grouped like the wells'.
//! - **The Grand Lifts** are warps with a cutscene, like the coffins: the
//!   Grand Lift of Dectus both ways and the Grand Lift of Rold down come
//!   from the events; the way up the Grand Lift of Rold starts from the
//!   lift's own dialogue (no action button in the events), so it is
//!   listed by its entity ids ([`HAND_WARPS`]).
//! - **Ways on foot inside one map** that the navmeshes leave open (the
//!   stairs behind Godrick's hall, the seam at Highroad Cave's pit) are
//!   listed by hand as well ([`STEPS`]) and become edges of the graph.
//!
//! - **Spiritsprings** are points of the layouts ([`crate::springs`]);
//!   their connections are made when the graphs are built.
//!
//! - **The regions no lift or gate of the files reaches** (the
//!   Consecrated Snowfield, Mohgwyn Palace, Crumbling Farum Azula, the
//!   Haligtree, Volcano Manor) have their ways in [`crate::regions`].
//!
//! Kept are the connections of the overworld and the underground, the
//! sending gates between two places of the overworld too; an evergaol's
//! warp (into its own copy of the place) and the Roundtable Hold are left
//! out. The Realm of Shadow's ways, and the way into it, are read by
//! [`crate::shadow`].
//!
//! What a connection asks for (a key, a quest step, a boss) is not in the
//! files in a form this reads: the few that need something are named by
//! the entity id of their asset ([`NEEDS`]).

use std::collections::HashMap;

use codex_core::coords::{BlockId, Layer, MapName, WorldMapper, map_px};
use codex_core::fall::{GAP, JUMP, LEDGE};
use codex_core::paths::{Link, LinkEnd, LinkKind};
use codex_map::pathgraph::{Join, Layouts};

use crate::emevd::{Emevd, Event, arg_i32};
use crate::{Result, Source, msb, parse_block, passages, to_level0};

/// The levers at a lift's floors, and the lifts' platforms: the wells and
/// the underground (`AEG239`), Leyndell (`AEG227`), the Divine Towers'
/// bridges (`AEG027`).
const LEVERS: [&str; 7] = [
    "AEG239_020",
    "AEG239_021",
    "AEG239_023",
    "AEG227_050",
    "AEG227_051",
    "AEG227_052",
    "AEG027_002",
];
const PLATFORMS: [&str; 9] = [
    "AEG239_010",
    "AEG239_013",
    "AEG227_000",
    "AEG227_001",
    "AEG227_002",
    "AEG227_003",
    "AEG227_090",
    "AEG027_033",
    "AEG027_070",
];
/// An evergaol's entrance: its warp leads into the gaol's own copy of
/// the place, not to another place of the map.
const EVERGAOLS: [&str; 2] = ["AEG099_170", "AEG099_171"];
/// A stone coffin.
const COFFIN: &str = "AEG237_018";
/// The Roundtable Hold: placed on the map by the game's rows, reached
/// only by being carried there.
const ROUNDTABLE: (u8, u8) = (11, 10);
/// A warp with a cutscene between two points over each other, at least
/// this far apart in height, is a lift's ride (the Grand Lifts).
const RIDE_UP_M: f32 = 100.0;
const RIDE_ACROSS_M: f32 = 60.0;
/// How far apart on the map the levers and the platform of one lift may
/// be (metres). Two levers of a lift are 10 to 13.5 m apart, a lever and
/// its platform up to 14.5 m; different lifts are hundreds of metres
/// apart.
pub const LIFT_PAIR_M: f32 = 16.0;
/// Levers of one lift nearer in height than this are one floor (a lever
/// placed in two overlapping blocks).
const LIFT_FLOOR_M: f32 = 15.0;
/// Leyndell's small lifts stop at floors nearer than that.
const LIFT_FLOOR_SMALL_M: f32 = 6.0;

/// A way on foot the game's files do not tell.
pub struct Descent {
    pub from: (MapName, [f32; 3]),
    pub to: (MapName, [f32; 3]),
    /// Stairs, walked both ways; a drop goes down only.
    pub two_way: bool,
    pub needs: Option<&'static str>,
}

const fn below(from: [f32; 3], to: [f32; 3], two_way: bool) -> Descent {
    Descent {
        from: (MapName::Underground, from),
        to: (MapName::Underground, to),
        two_way,
        needs: None,
    }
}

/// The ways on foot listed by hand: map, pixel x, y and height of both
/// ends.
pub const DESCENTS: &[Descent] = &[
    // The crater of the fallen star west of Fort Haight, down its ledges
    // to the grace "Nokron, Eternal City".
    Descent {
        from: (MapName::Overworld, [4462.0, 7140.0, 23.5]),
        to: (MapName::Underground, [4550.0, 6958.0, -150.0]),
        two_way: false,
        needs: Some("Starscourge Radahn defeated (the fallen star opens the crater)"),
    },
    // The hall the Siofra well's second lift ends in, and the river bank
    // at its foot.
    below([4784.0, 6916.0, -414.5], [4784.0, 6919.0, -425.2], true),
    // Nokron's roofs down to the Mimic Tear's bridge and the Ancestral
    // Woods.
    below([4761.0, 7006.0, -186.8], [4766.0, 7002.0, -198.2], false),
    // The Aqueduct-Facing Cliffs down into the aqueduct (the Great
    // Waterfall Basin and its coffin).
    below([5026.0, 6441.0, -193.0], [5032.0, 6448.0, -212.5], false),
    // The cliff beside the Ancestral Woods grace, down Nokron's roofs to
    // Night's Sacred Ground.
    below([4852.6, 6738.1, -188.7], [4853.3, 6738.7, -244.6], false),
    // The Grand Cloister's ledges down the waterfall of rot to the stone
    // coffin.
    below([1925.0, 5056.0, -72.5], [1922.0, 5054.0, -105.2], false),
    // The Great Waterfall Crest down into the Deeproot Depths.
    below([4476.0, 3543.0, 467.0], [4474.0, 3547.0, 462.2], false),
    // The ledge the Consecrated Snowfield's gate lets out on, down to
    // the Mohgwyn Palace's approach.
    below([5975.0, 6913.0, -205.0], [5974.0, 6912.0, -211.8], false),
];

const fn step(from: [f32; 3], to: [f32; 3], two_way: bool) -> Join {
    Join::plain(MapName::Overworld, from, to, two_way)
}

/// A way that is no plain walk: `kind` as in [`Join::kind`], `via` what
/// the player does there.
const fn by(
    kind: &'static str,
    from: [f32; 3],
    to: [f32; 3],
    two_way: bool,
    via: &'static str,
) -> Join {
    Join {
        kind,
        via,
        ..Join::plain(MapName::Overworld, from, to, two_way)
    }
}

/// Ways on foot inside one map that its navmesh leaves open: map pixel x,
/// y and height of both ends. They become edges of the graph.
pub const STEPS: &[Join] = &[
    // The stairs from the hall behind Godrick's arena down to the door
    // that lets out on the Lake-Facing Cliffs (the navmesh has only the
    // drop down).
    step([3028.0, 6379.0, 347.0], [3026.0, 6374.0, 337.8], true),
    // The floor of Highroad Cave's pit and the slope that leads into it:
    // two meshes 2.7 m apart at the same height.
    step([4051.2, 6422.4, 101.7], [4048.6, 6421.9, 102.0], true),
    // The Academy of Raya Lucaria (stage 71). The navmesh leaves out what
    // is only jumped, and the ladders whose top has no ground within the
    // passages' reach. "Clear": a body of 0.3 m by 1.8 m passes in the
    // stock collision.
    // From the courtyard behind the Red Wolf onto a fallen strut 2.7 m
    // below its edge, up the strut, over the stairs' railing (1 to 1.6 m
    // above the strut's end). Clear; walkthroughs name it as the way on.
    // Nothing to stand on lies under it: at 409 m and 399 m are the two
    // planes every dungeon has under its pits (hit filters 13 and 15,
    // taken for the death camera and the kill plane).
    by(
        JUMP,
        [1974.25, 4912.75, 422.5],
        [1991.0, 4915.5, 425.0],
        false,
        "Drop onto the fallen strut below the edge, walk up it and jump over the railing onto the stairs. A miss is deadly.",
    ),
    // From the broken stairs by the graveyard's bridge down to the yard,
    // 2.75 m (walked in the game).
    by(
        LEDGE,
        [1869.25, 4856.0, 354.5],
        [1868.5, 4859.25, 351.75],
        false,
        "Drop from the broken stairs into the yard.",
    ),
    // Over the parapet of the landing above the courtyard, 6.3 m down to
    // the stairs outside. Clear from 1.2 m up; guides name it.
    by(
        JUMP,
        [1911.5, 4935.75, 435.0],
        [1908.75, 4935.0, 428.75],
        false,
        "Jump over the parapet onto the stairs below.",
    ),
    // The ladder 14001532 to the broken window of the Radagon Icon's
    // room.
    by(
        "ladder",
        [1979.75, 5008.25, 420.25],
        [1980.5, 5013.25, 435.25],
        true,
        "",
    ),
    // The hole in the broken floor above the Graven-School Talisman,
    // 12 m. Guides name it.
    by(
        LEDGE,
        [1926.75, 5011.0, 422.0],
        [1923.5, 5011.0, 410.0],
        false,
        "Drop through the hole in the floor.",
    ),
    // The ladder 14001542 above the tower's lift (Terra Magica).
    by(
        "ladder",
        [1866.25, 4897.0, 587.25],
        [1863.5, 4896.0, 595.25],
        true,
        "",
    ),
    // Between two roofs 4.5 m apart at one height. Clear, but no source
    // names it: the route stops there. The same planes lie 24 m below.
    by(
        GAP,
        [1755.75, 4968.0, 425.25],
        [1760.25, 4968.75, 425.5],
        false,
        "The next roof is across the gap. A miss is deadly.",
    ),
    // The ladder 14001538 from the cage's foot through the hole in the
    // floor above, 45 m (Full Moon Crossbow).
    by(
        "ladder",
        [1797.5, 4996.25, 410.75],
        [1801.25, 4991.25, 455.75],
        true,
        "",
    ),
];

/// Warps the events do not start from an action button: the asset the
/// player uses and the point they come out at, by entity id.
pub const HAND_WARPS: &[Warp] = &[
    // The Grand Lift of Rold, from the Forbidden Lands up to the
    // Mountaintops of the Giants (the lift's dialogue sets a flag; the
    // event then plays the ride).
    Warp {
        button: 1049531500,
        block: (60, 49, 53),
        point: 1049532500,
        ride: true,
        waits: None,
    },
];

/// What some connections ask for, by the entity id of the asset the
/// player uses.
pub const NEEDS: &[(u32, &str)] = &[
    // The Grand Lift of Dectus, up and down.
    (1038501500, "the Dectus Medallion (both halves)"),
    (1038501502, "the Dectus Medallion (both halves)"),
    // The Grand Lift of Rold, up, down, and down from the hidden path.
    (1049531500, "the Rold Medallion"),
    (1049531502, "the Rold Medallion"),
    (1049531506, "the Haligtree Secret Medallion (both halves)"),
    // Raya Lucaria's sealed gates.
    (1035451600, "an Academy Glintstone Key"),
    (1035461600, "an Academy Glintstone Key"),
    (1035461601, "an Academy Glintstone Key"),
    (1036471600, "an Academy Glintstone Key"),
    // The Carian Study Hall turned upside down.
    (34111150, "the Carian Inverted Statue"),
    // The Four Belfries' gate to Nokron.
    (1033471610, "an Imbued Sword Key"),
    // The gate in Renna's Rise to the Ainsel River.
    (1034511620, "Ranni's quest (Renna's Rise opened)"),
    // The gate at the Prince of Death's Throne to Leyndell.
    (12031500, "Fia's Champions defeated"),
];

/// What opens some connections in the player's world (stage 57b), by the
/// entity id of the asset the player uses: key items held (all of them),
/// or flags (any one on). Checked by hand against the scripts: the Grand
/// Lifts' `common` event 930 checks both medallion halves (`3:4`) each
/// time before the ride; Raya Lucaria's seals check the key (stage 57's
/// notes); the lift under the Church District's water is taken once
/// `m21_00_00_00` event 21002500 has drained it (flag 21000500). The
/// ones a key opens for good (the Imbued Sword Key is used up) or a quest
/// step opens need separate activation evidence.
pub const LINK_GATES: &[(u32, &[u32], &[u32], &str)] = &[
    // m60_33_47 event 1033472610 checks goods 8186, sets this
    // flag and consumes the key. The waygate reads the same flag.
    (
        1033471610,
        &[8186],
        &[1033470610],
        "Activate the Four Belfries waygate with an Imbued Sword Key",
    ),
    (
        1038501500,
        &[8105, 8106],
        &[],
        "The Grand Lift of Dectus: needs both halves of the Dectus Medallion",
    ),
    (
        1038501502,
        &[8105, 8106],
        &[],
        "The Grand Lift of Dectus: needs both halves of the Dectus Medallion",
    ),
    (
        1049531500,
        &[8107],
        &[],
        "The Grand Lift of Rold: needs the Rold Medallion",
    ),
    (
        1049531502,
        &[8107],
        &[],
        "The Grand Lift of Rold: needs the Rold Medallion",
    ),
    (
        1049531506,
        &[8175, 8176],
        &[],
        "The Grand Lift of Rold's hidden stop: needs both halves of the Haligtree Secret Medallion",
    ),
    (
        1035451600,
        &[8109],
        &[],
        "Raya Lucaria's seal: needs an Academy Glintstone Key",
    ),
    (
        1035461600,
        &[8109],
        &[],
        "Raya Lucaria's seal: needs an Academy Glintstone Key",
    ),
    (
        1035461601,
        &[8109],
        &[],
        "Raya Lucaria's seal: needs an Academy Glintstone Key",
    ),
    (
        1036471600,
        &[8109],
        &[],
        "Raya Lucaria's seal: needs an Academy Glintstone Key",
    ),
    (
        34111150,
        &[8111],
        &[],
        "The Carian Study Hall: needs the Carian Inverted Statue",
    ),
    (
        21001526,
        &[],
        &[21000500],
        "The lift down to the Tree-Worship Passage stands under water until the Church District is drained (the lever on its walls south of the cathedral)",
    ),
];

/// Ways listed by hand that wait for a boss (stage 57b): the [`DESCENTS`]
/// entry of this need, the gate's id, the boss's defeat flag, where the
/// boss stands (map pixel, for naming it on the page) and what the way is.
/// The crater of the fallen star: Starscourge Radahn's defeat flag, as
/// his own block (m60_52_38_00) and `common`'s great-boss events read it;
/// the star falls right after the fight.
pub const BOSS_WAYS: &[(&str, u32, u32, [f32; 3], &str)] = &[(
    "Starscourge Radahn defeated (the fallen star opens the crater)",
    1252380801,
    1252380800,
    [6222.3, 6805.7, 34.6],
    "The crater of the fallen star",
)];

/// Gives the connections of [`LINK_GATES`] and [`BOSS_WAYS`] their gate.
pub fn gate_links(links: &mut [Link]) {
    use codex_core::ways::{Gate, GateKind};
    for l in links.iter_mut() {
        if let Some(&(_, id, flag, boss, text)) = BOSS_WAYS
            .iter()
            .find(|b| l.entity == 0 && l.needs.as_deref() == Some(b.0))
        {
            l.gate = Some(Gate {
                every: false,
                unless: Vec::new(),
                during: Vec::new(),
                id,
                kind: GateKind::Boss,
                flags: vec![flag],
                item: None,
                also: Vec::new(),
                at: l.from.at,
                front: None,
                lever: None,
                boss: Some(boss),
                area: None,
                text: format!("{text}: open once its boss is beaten"),
                source: "links::BOSS_WAYS".into(),
                hand: true,
                free: false,
                lift: None,
            });
            continue;
        }
        let Some(&(id, items, flags, text)) = LINK_GATES.iter().find(|g| g.0 == l.entity) else {
            continue;
        };
        l.gate = Some(Gate {
            every: false,
            unless: Vec::new(),
            during: Vec::new(),
            id,
            kind: if items.is_empty() {
                GateKind::Event
            } else {
                GateKind::Key
            },
            flags: flags.to_vec(),
            item: items.first().copied(),
            also: items.iter().skip(1).copied().collect(),
            at: l.from.at,
            front: None,
            lever: None,
            boss: None,
            area: None,
            text: text.into(),
            source: format!("links::LINK_GATES (asset {id})"),
            hand: true,
            free: false,
            lift: None,
        });
    }
}

/// A warp the player starts at an asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Warp {
    /// The asset whose action button starts it.
    pub button: i32,
    /// The block the player comes out in (area, block, region) and the
    /// point there (a region or a part of its layout).
    pub block: (u8, u8, u8),
    pub point: i32,
    /// With a cutscene: a coffin's ride.
    pub ride: bool,
    /// The flag a sending gate waits for, 0 when it waits for none (stage
    /// 67); `None` for an event whose lock was not read.
    pub waits: Option<u32>,
}

/// The common events of the sending gates, and which of their arguments
/// is the flag the gate waits for before it shows and takes a press.
const GATE_WAITS: [(u32, usize); 2] = [(90005605, 7), (90005646, 0)];

/// The warp of an event started with `args`, if it waits for an action
/// button and then warps.
fn warp_of(e: &Event, args: &[u8]) -> Option<Warp> {
    let mut button = 0;
    let mut out = None;
    for (k, i) in e.instructions.iter().enumerate() {
        if i.is(3, 24) {
            let a = e.args_of(k, args);
            if button == 0 {
                button = arg_i32(&a, 8);
            }
        } else if i.is(2003, 14) {
            let a = e.args_of(k, args);
            if a.len() >= 8 {
                out = Some(((a[0], a[1], a[2]), arg_i32(&a, 4), false));
            }
        } else if i.is(2002, 11) {
            let a = e.args_of(k, args);
            let map = arg_i32(&a, 12);
            if a.len() >= 16 && map > 0 {
                let block = (
                    (map / 1_000_000) as u8,
                    (map / 10_000 % 100) as u8,
                    (map / 100 % 100) as u8,
                );
                out = Some((block, arg_i32(&a, 8), true));
            }
        }
    }
    let (block, point, ride) = out?;
    (button > 0 && point > 0).then_some(Warp {
        button,
        block,
        point,
        ride,
        waits: None,
    })
}

fn has_warp(e: &Event) -> bool {
    e.instructions
        .iter()
        .any(|i| i.is(2003, 14) || i.is(2002, 11))
}

/// The lock of a sending gate, as far as its event tells. One whose place
/// asks for something (`needs`) keeps that text: the gate itself has no
/// lock there, the way to it has.
pub(crate) fn warp_gate(
    w: &Warp,
    kind: LinkKind,
    at: LinkEnd,
    needs: Option<&str>,
) -> Option<codex_core::ways::Gate> {
    let flag = w.waits?;
    if kind != LinkKind::Portal || needs.is_some() {
        return None;
    }
    let mut g = codex_core::ways::Gate::transition(
        codex_core::ways::GateKind::Event,
        w.button as u32,
        at.at,
        format!("sending gate {}, waits for flag {flag}", w.button),
    );
    if flag == 0 {
        g.free = true;
    } else {
        g.flags = vec![flag];
        g.text = "This sending gate is not active yet.".into();
    }
    Some(g)
}

/// Every warp the scripts start: the events of `script` and of
/// `common_func` that it starts (`2000:0`, `2000:6`) with their
/// arguments.
pub fn warps_of(script: &Emevd, common: Option<&Emevd>) -> Vec<Warp> {
    let mut out = Vec::new();
    for i in crate::gates::initializers(script) {
        let target = if i.is(2000, 0) {
            Some(script)
        } else if i.is(2000, 6) {
            common
        } else {
            None
        };
        let Some(t) = target.and_then(|s| s.get(arg_i32(&i.args, 4) as u32 as u64)) else {
            continue;
        };
        if !has_warp(t) {
            continue;
        }
        let args = i.args.get(8..).unwrap_or(&[]);
        if let Some(mut w) = warp_of(t, args) {
            w.waits = GATE_WAITS
                .iter()
                .find(|g| i.is(2000, 6) && g.0 == arg_i32(&i.args, 4) as u32)
                .filter(|g| args.len() >= 4 * (g.1 + 1))
                .and_then(|g| u32::try_from(arg_i32(args, 4 * g.1)).ok());
            if !out.contains(&w) {
                out.push(w);
            }
        }
    }
    out
}

/// What the map layouts give for the connections: the lifts' levers, and
/// where the entities the warps name are.
#[derive(Default)]
pub struct Found {
    /// The lifts' levers and platforms: (lever?, entity, where).
    levers: Vec<(bool, u32, LinkEnd)>,
    /// Entity id to its place, for the ids asked for.
    pub(crate) entities: HashMap<i32, LinkEnd>,
    /// The same for the small dungeons, which have no place on the maps
    /// of their own: under the grid they belong to (stage 67).
    pub(crate) inside: HashMap<i32, LinkEnd>,
    /// The model of each asset asked for.
    pub(crate) models: HashMap<i32, String>,
}

/// A position of a block's layout on its map; none in a small dungeon or
/// a block without a place.
pub fn place(block: BlockId, pos: [f32; 3], mapper: &WorldMapper) -> Option<LinkEnd> {
    let (b, pos) = to_level0(block, pos);
    let g = mapper.to_global(b, pos)?;
    let map = MapName::of(Layer::of(b, Some(&g)), &g)?;
    let [x, y] = map_px(map, &g)?;
    Some(LinkEnd {
        map,
        at: [x, y, g.y],
    })
}

impl Found {
    /// Adds what one layout holds; `wanted` are the entity ids to place.
    pub fn add_block(
        &mut self,
        block: &str,
        layout: &msb::Msb,
        mapper: &WorldMapper,
        wanted: &dyn Fn(i32) -> bool,
    ) {
        let Some(block) = parse_block(block) else {
            return;
        };
        if (block.area(), block.block()) == ROUNDTABLE {
            return;
        }
        let parts = layout.parts.iter().map(|p| (p.entity, p.pos));
        let regions = layout.regions.iter().map(|r| (r.entity, r.pos));
        for (entity, pos) in parts.chain(regions) {
            if entity > 0
                && wanted(entity)
                && let Some(at) = crate::inside::place(block, pos, mapper)
            {
                self.inside.entry(entity).or_insert(at);
            }
        }
        for p in layout.parts.iter().filter(|p| p.entity > 0) {
            let asset = p.kind == msb::PART_ASSET;
            let lever = asset && LEVERS.contains(&p.model());
            let lift = lever || (asset && PLATFORMS.contains(&p.model()));
            if !lift && !wanted(p.entity) {
                continue;
            }
            let Some(at) = place(block, p.pos, mapper) else {
                continue;
            };
            if lift && at.map != MapName::Dlc {
                self.levers.push((lever, p.entity as u32, at));
            }
            if wanted(p.entity) {
                self.entities.entry(p.entity).or_insert(at);
                self.models
                    .entry(p.entity)
                    .or_insert_with(|| p.name.clone());
            }
        }
        for r in layout.regions.iter().filter(|r| wanted(r.entity)) {
            if let Some(at) = place(block, r.pos, mapper) {
                self.entities.entry(r.entity).or_insert(at);
            }
        }
    }

    /// The connections: the lifts, the warps whose two ends were found,
    /// and the ways listed by hand.
    pub fn links(&self, warps: &[Warp]) -> Vec<Link> {
        let base = |m: MapName| matches!(m, MapName::Overworld | MapName::Underground);
        let needs = |entity: u32| {
            NEEDS
                .iter()
                .chain(crate::regions::NEEDS)
                .find(|n| n.0 == entity)
                .map(|n| n.1.to_string())
        };
        let mut out: Vec<Link> = Vec::new();
        // Lifts: levers and platforms near each other on the map are one
        // lift (the overworld and the underground share the map's grid).
        let n = self.levers.len();
        let mut group: Vec<usize> = (0..n).collect();
        for i in 0..n {
            for j in 0..i {
                let (a, b) = (self.levers[i].2.at, self.levers[j].2.at);
                if (a[0] - b[0]).hypot(a[1] - b[1]) <= LIFT_PAIR_M {
                    let (gi, gj) = (group[i], group[j]);
                    for g in group.iter_mut().filter(|g| **g == gi) {
                        *g = gj;
                    }
                }
            }
        }
        let mut lifts: Vec<usize> = group.clone();
        lifts.sort_unstable();
        lifts.dedup();
        for g in lifts {
            // Its floors, bottom to top.
            let mut stops: Vec<&(bool, u32, LinkEnd)> = (0..n)
                .filter(|&i| group[i] == g && self.levers[i].0)
                .map(|i| &self.levers[i])
                .collect();
            stops.sort_by(|a, b| a.2.at[2].total_cmp(&b.2.at[2]).then(a.1.cmp(&b.1)));
            // A lever placed in two overlapping blocks is one floor; a
            // lift of two levers only has two floors however near.
            let apart = if stops.len() == 2 {
                LIFT_FLOOR_SMALL_M
            } else {
                LIFT_FLOOR_M
            };
            let mut floors: Vec<&(bool, u32, LinkEnd)> = Vec::new();
            for s in stops {
                if floors.last().is_none_or(|f| s.2.at[2] - f.2.at[2] >= apart) {
                    floors.push(s);
                }
            }
            // One lever only (the lift is sent for from one floor): the
            // other floor is where the platform rests.
            let platform = (0..n)
                .filter(|&i| group[i] == g && !self.levers[i].0)
                .map(|i| &self.levers[i])
                .next();
            if let ([only], Some(p)) = (floors.as_slice(), platform)
                && (p.2.at[2] - only.2.at[2]).abs() >= LIFT_FLOOR_M
            {
                let only = *only;
                floors = if p.2.at[2] < only.2.at[2] {
                    vec![p, only]
                } else {
                    vec![only, p]
                };
            }
            for w in floors.windows(2) {
                let (bottom, top) = (w[0], w[1]);
                out.push(Link {
                    kind: LinkKind::Lift,
                    from: top.2,
                    to: bottom.2,
                    two_way: true,
                    gate: None,
                    needs: needs(top.1),
                    entity: top.1,
                    name: None,
                    doubtful: false,
                });
            }
        }
        for w in warps.iter().chain(HAND_WARPS) {
            if (w.block.0, w.block.1) == ROUNDTABLE {
                continue;
            }
            let model = self.models.get(&w.button).map_or("", String::as_str);
            if EVERGAOLS.iter().any(|g| model.contains(g)) {
                continue;
            }
            let (Some(from), Some(to)) =
                (self.entities.get(&w.button), self.entities.get(&w.point))
            else {
                continue;
            };
            // With an end below, and not into the Realm of Shadow.
            if !base(from.map) || !base(to.map) {
                continue;
            }
            let across = (from.at[0] - to.at[0]).hypot(from.at[1] - to.at[1]);
            let up = (from.at[2] - to.at[2]).abs();
            let link = Link {
                kind: if w.ride && model.contains(COFFIN) {
                    LinkKind::Coffin
                } else if w.ride && up >= RIDE_UP_M && across <= RIDE_ACROSS_M {
                    LinkKind::Lift
                } else {
                    LinkKind::Portal
                },
                from: *from,
                to: *to,
                two_way: false,
                gate: None,
                needs: needs(w.button as u32),
                entity: w.button as u32,
                name: None,
                doubtful: false,
            };
            let gate = warp_gate(w, link.kind, link.from, link.needs.as_deref());
            let link = Link { gate, ..link };
            if !out.contains(&link) {
                out.push(link);
            }
        }
        for d in DESCENTS {
            out.push(Link {
                kind: LinkKind::Descent,
                from: LinkEnd {
                    map: d.from.0,
                    at: d.from.1,
                },
                to: LinkEnd {
                    map: d.to.0,
                    at: d.to.1,
                },
                two_way: d.two_way,
                gate: None,
                needs: d.needs.map(str::to_string),
                entity: 0,
                name: None,
                doubtful: false,
            });
        }
        // The regions' ways (stage 23a), listed by hand too.
        out.extend(crate::regions::links());
        out.sort_by(|a, b| {
            (a.kind.as_str(), a.entity, a.from.at[0].to_bits()).cmp(&(
                b.kind.as_str(),
                b.entity,
                b.from.at[0].to_bits(),
            ))
        });
        out
    }
}

/// A shared upper control can occur in two overlapping layouts. At
/// Siofra Well the lower lever with the smallest Z belongs to a script
/// whose lower stop is absent. Resolve the duplicate by the two named
/// stops, never by widening the graph's floor tolerance.
fn resolve_well(link: &mut Link, calls: &crate::shadow::Calls, found: &Found) -> bool {
    if link.kind != LinkKind::Lift || link.from.map == link.to.map {
        return true;
    }
    let matching = calls
        .controls
        .iter()
        .filter(|c| c.upper as u32 == link.entity);
    if matching.clone().nth(1).is_none() {
        return true;
    }
    let near = |a: LinkEnd, b: LinkEnd, height: f32| {
        a.map == b.map
            && (a.at[2] - b.at[2]).abs() < height
            && (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]) <= LIFT_PAIR_M
    };
    let mut candidates = matching.filter_map(|c| {
        let lower = *found.entities.get(&c.lower)?;
        let top = *found.entities.get(&c.stops[0])?;
        let bottom = *found.entities.get(&c.stops[1])?;
        (found.entities.get(&c.upper) == Some(&link.from)
            && near(lower, link.to, LIFT_FLOOR_M)
            && near(top, link.from, LIFT_FLOOR_SMALL_M)
            && near(bottom, lower, LIFT_FLOOR_SMALL_M))
        .then_some(lower)
    });
    let Some(lower) = candidates.next() else {
        return false;
    };
    if candidates.next().is_some() {
        return false;
    }
    link.to = lower;
    true
}

/// The lifts of the overworld's and the underground's maps that the
/// shared lift events name ([`crate::shadow::Calls`]: the platform's
/// stops, by the regions the script gives it), stage 50b: the castles',
/// the academy's, Farum Azula's, the Haligtree's and Volcano Manor's lifts
/// have levers and platforms of models of their own. Require the
/// same entity and the same pair of stops, respecting direction.
pub fn event_lifts(calls: &crate::shadow::Calls, found: &Found, have: &[Link]) -> Vec<Link> {
    let near = |a: &LinkEnd, b: &LinkEnd| {
        a.map == b.map
            && (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]) <= LIFT_PAIR_M
            && (a.at[2] - b.at[2]).abs() <= LIFT_FLOOR_SMALL_M
    };
    let mut out: Vec<Link> = Vec::new();
    for &(used, top, bottom) in &calls.lifts {
        let (Some(&from), Some(&to)) = (found.entities.get(&top), found.entities.get(&bottom))
        else {
            continue;
        };
        if from.map != to.map || from.map == MapName::Dlc {
            continue;
        }
        let known = have
            .iter()
            .chain(&out)
            .filter(|l| l.kind == LinkKind::Lift && l.entity == used as u32)
            .any(|l| {
                l.two_way
                    && ((near(&l.from, &from) && near(&l.to, &to))
                        || (near(&l.from, &to) && near(&l.to, &from)))
            });
        if known {
            continue;
        }
        out.push(Link {
            kind: LinkKind::Lift,
            from,
            to,
            two_way: true,
            gate: None,
            needs: NEEDS
                .iter()
                .chain(crate::regions::NEEDS)
                .find(|n| n.0 == used as u32)
                .map(|n| n.1.to_string()),
            entity: used as u32,
            name: None,
            doubtful: false,
        });
    }
    out
}

/// The passages and the connections of the game's files. A file that
/// cannot be read is skipped (what it holds is missing, the rest is
/// kept) and named in [`Layouts::unread`].
pub fn read(src: &dyn Source, mapper: &WorldMapper) -> Result<Layouts> {
    // The scripts first: they say which entities to look for.
    let mut scripts: Vec<Emevd> = Vec::new();
    let mut common: Option<Emevd> = None;
    src.each_emevd(&mut |name, bytes| {
        if let Ok(e) = bytes.and_then(|b| crate::emevd::parse(&b)) {
            if name == "common_func" {
                common = Some(e);
            } else {
                scripts.push(e);
            }
        }
    })?;
    let mut warps: Vec<Warp> = Vec::new();
    for s in &scripts {
        for w in warps_of(s, common.as_ref()) {
            if !warps.contains(&w) {
                warps.push(w);
            }
        }
    }
    // What the Realm of Shadow's scripts name (`crate::shadow`), and the
    // ladders the scripts register.
    let mut shadow = crate::shadow::Calls::default();
    scripts.iter().for_each(|s| shadow.add(s));
    let ladders: std::collections::HashSet<i32> =
        scripts.iter().flat_map(passages::ladders_of).collect();
    drop(scripts);
    let wanted: std::collections::HashSet<i32> = warps
        .iter()
        .chain(HAND_WARPS)
        .flat_map(|w| [w.button, w.point])
        .chain(shadow.wanted())
        .collect();
    let mut found = Found::default();
    let mut inside = crate::inside::Lifts::default();
    let mut springs = crate::springs::Found::default();
    let mut out = Layouts::default();
    src.each_msb(&mut |_, _, block, bytes| {
        if let Ok(layout) = bytes.and_then(|b| msb::parse(&b)) {
            let first = out.passages.len();
            out.passages
                .extend(passages::of_block_with(block, &layout, mapper, &ladders));
            out.passages.extend(crate::shadow::passages_of_block(
                block, &layout, mapper, &shadow, &ladders,
            ));
            for p in &mut out.passages[first..] {
                if p.kind == codex_map::pathgraph::PassageKind::Door && p.entity != 0 {
                    p.activation_flag = layout
                        .objacts
                        .iter()
                        .find_map(|o| {
                            let asset = layout.parts.get(usize::try_from(o.part).ok()?)?;
                            (o.flag > 0 && asset.entity as u32 == p.entity).then_some(o.flag as u32)
                        })
                        .or(p.activation_flag);
                }
            }
            found.add_block(block, &layout, mapper, &|e| wanted.contains(&e));
            inside.add_block(block, &layout, mapper);
            springs.add_block(block, &layout, mapper);
        }
    })?;
    // The spiritsprings: the build makes their connections once it has
    // the graphs (where a jump lands is not in the files).
    out.springs = springs.springs();
    out.links = found.links(&warps);
    out.links.retain_mut(|l| resolve_well(l, &shadow, &found));
    // The small dungeons' own lifts, after the maps' connections.
    out.links.extend(inside.links());
    out.links
        .extend(crate::shadow::links(&shadow, &warps, &found));
    let lifts = event_lifts(&shadow, &found, &out.links);
    out.links.extend(lifts);
    gate_links(&mut out.links);
    for p in &mut out.passages {
        use codex_map::pathgraph::PassageKind;
        if p.kind != PassageKind::Door {
            p.activation_flag = shadow.activation_flags.get(&(p.entity as i32)).copied();
        }
        // A ladder no script lets down simply stands there (stage 67).
        if matches!(p.kind, PassageKind::Ladder | PassageKind::ScriptLadder) {
            p.free = p.entity != 0 && !shadow.ladders.contains(&(p.entity as i32));
        }
    }
    for c in &shadow.controls {
        let end = |id| found.entities.get(&id).or_else(|| found.inside.get(&id));
        let point = |id| end(id).map(|end| end.at);
        let lift = codex_core::ways::actions::Lift {
            platform: c.platform as u32,
            position: c.position,
            moving: c.moving,
            // A plate lift's stops, where its call region has no place.
            upper: point(c.upper).or_else(|| c.plate.then(|| point(c.stops[0]))?),
            lower: point(c.lower).or_else(|| c.plate.then(|| point(c.stops[1]))?),
            activation: shadow.activation(c),
            plate: c.plate,
            step_off: None,
        };
        let source = format!("{} platform {}, stops {:?}", c.event, c.platform, c.stops);
        // The lift's own edges of a graph take the record by platform,
        // whether a connection was found for it or not.
        if let Some(top) = end(c.upper).or_else(|| end(c.stops[0])) {
            let mut g = codex_core::ways::Gate::transition(
                codex_core::ways::GateKind::Lift,
                c.used as u32,
                top.at,
                source.clone(),
            );
            g.lift = Some(Box::new(lift.clone()));
            out.lifts.push((top.map, g));
        }
        for link in out
            .links
            .iter_mut()
            .filter(|l| l.kind == LinkKind::Lift && l.entity == c.used as u32)
        {
            // A well's top region may belong to the underground
            // layout even with the lever on the surface. Its XYZ uses
            // the shared grid. Keep the original call signal there.
            // Leyndell's lifts name no stops: there the levers decide.
            let stops = c.stops.map(point);
            if c.stops != [0; 2] && stops.contains(&None) {
                continue;
            }
            let near = |p: [f32; 3], q: [f32; 3]| {
                (p[2] - q[2]).abs() <= LIFT_FLOOR_SMALL_M
                    && (p[0] - q[0]).hypot(p[1] - q[1]) <= LIFT_PAIR_M
            };
            // A small dungeon's ends are the levers themselves.
            let at = |stop: Option<[f32; 3]>, lever: Option<[f32; 3]>, q| {
                stop.into_iter().chain(lever).any(|p| near(p, q))
            };
            if !at(stops[0], lift.upper, link.from.at) || !at(stops[1], lift.lower, link.to.at) {
                continue;
            }
            let g = link.gate.get_or_insert_with(|| {
                codex_core::ways::Gate::transition(
                    codex_core::ways::GateKind::Lift,
                    link.entity,
                    link.from.at,
                    source.clone(),
                )
            });
            g.lift = Some(Box::new(lift.clone()));
        }
    }
    for &(entity, a, b) in &shadow.lifts {
        if !out
            .links
            .iter()
            .any(|l| l.kind == LinkKind::Lift && l.entity == entity as u32)
        {
            out.unplaced.push(format!(
                "lift {entity} stops {a}/{b}: missing stop region or no shared map placement"
            ));
        }
    }
    for w in &warps {
        if !out
            .links
            .iter()
            .any(|l| l.entity == w.button as u32 && found.entities.get(&w.point) == Some(&l.to))
        {
            out.unplaced.push(format!(
                "warp {} arrival {}: {}",
                w.button,
                w.point,
                if !found.entities.contains_key(&w.button) {
                    "no mapped button"
                } else if !found.entities.contains_key(&w.point) {
                    "no mapped destination"
                } else {
                    "excluded instance or unsupported map pair"
                }
            ));
        }
    }
    out.unread = src.unread();
    codex_core::ways::actions::deduplicate(&mut out.links);
    // The open world's castles and ruins: their meshes get the dungeons'
    // gap rules (stage 50e).
    out.areas = crate::legacy_areas::OPEN_CASTLES
        .iter()
        .map(|c| c.area())
        .chain(crate::legacy_areas::OPEN_RUINS.iter().map(|r| r.area()))
        .collect();
    out.joins = STEPS
        .iter()
        .chain(crate::regions::STEPS)
        .chain(crate::shadow::STEPS)
        .chain(crate::found_ways::WAYS)
        .copied()
        .chain(crate::dungeon_ways::WAYS.iter().map(|w| w.join()))
        .collect();
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::bytes::tests::Writer;
    use codex_core::coords::LegacyConv;

    /// An event script with the events `(id, instructions (bank, id,
    /// args), parameters (instruction, target, source, len))`.
    #[allow(clippy::type_complexity)]
    pub(crate) fn script(
        events: &[(u64, Vec<(i32, i32, Vec<u8>)>, Vec<(u64, u64, u64, u32)>)],
    ) -> Emevd {
        let n_instr: usize = events.iter().map(|e| e.1.len()).sum();
        let n_params: usize = events.iter().map(|e| e.2.len()).sum();
        let mut w = Writer::default();
        w.0.extend_from_slice(b"EVD\0");
        w.0.extend_from_slice(&[0, 0xFF, 1, 0xFF]);
        w.zeros(0x78);
        let events_at = w.len();
        w.zeros(0x30 * events.len());
        let instr_at = w.len();
        w.zeros(0x20 * n_instr);
        let params_at = w.len();
        w.zeros(0x20 * n_params);
        let args_at = w.len();
        let (mut ki, mut kp) = (0usize, 0usize);
        let mut args: Vec<u8> = Vec::new();
        for (e, (id, instr, params)) in events.iter().enumerate() {
            let at = events_at + e * 0x30;
            w.put_u64(at, *id);
            w.put_u64(at + 8, instr.len() as u64);
            w.put_u64(at + 0x10, (ki * 0x20) as u64);
            w.put_u64(at + 0x18, params.len() as u64);
            w.put_u64(at + 0x20, (kp * 0x20) as u64);
            for (bank, iid, a) in instr {
                let o = instr_at + ki * 0x20;
                w.put_i32(o, *bank);
                w.put_i32(o + 4, *iid);
                w.put_u64(o + 8, a.len() as u64);
                w.put_u64(o + 0x10, args.len() as u64);
                args.extend_from_slice(a);
                ki += 1;
            }
            for (i, target, source, len) in params {
                let o = params_at + kp * 0x20;
                w.put_u64(o, *i);
                w.put_u64(o + 8, *target);
                w.put_u64(o + 0x10, *source);
                w.put_i32(o + 0x18, *len as i32);
                kp += 1;
            }
        }
        w.0.extend_from_slice(&args);
        w.put_u64(0x10, events.len() as u64);
        w.put_u64(0x18, events_at as u64);
        w.put_u64(0x20, n_instr as u64);
        w.put_u64(0x28, instr_at as u64);
        w.put_u64(0x50, n_params as u64);
        w.put_u64(0x58, params_at as u64);
        w.put_u64(0x70, args.len() as u64);
        w.put_u64(0x78, args_at as u64);
        crate::emevd::parse(&w.0).unwrap()
    }

    /// An event of a made-up script: id, instructions (bank, id, arguments)
    /// and parameters (instruction, target, source, length).
    type TestEvent = (u64, Vec<(i32, i32, Vec<u8>)>, Vec<(u64, u64, u64, u32)>);

    fn i32s(v: &[i32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    /// The shared sending-gate event: its arguments are the asset, the
    /// block (four bytes) and the point.
    fn gate_event(id: u64) -> TestEvent {
        (
            id,
            vec![(3, 24, i32s(&[1, 9140, 0])), (2003, 14, i32s(&[0, 0, 0]))],
            vec![(0, 8, 0, 4), (1, 0, 4, 4), (1, 4, 8, 4)],
        )
    }

    #[test]
    fn steps_listed_by_hand_are_sound() {
        for s in STEPS {
            let depth = s.from[2] - s.to[2];
            match s.kind {
                // Said to be checked: never one that hurts, and with the
                // words for the player.
                JUMP | LEDGE | GAP => {
                    assert!(!s.two_way && s.via.ends_with('.'), "{s:?}");
                    assert!(depth < codex_core::fall::HURTS_FROM_M, "{s:?}");
                    assert!(s.kind != LEDGE || depth > 0.0, "{s:?}");
                    // The guide's warning sign goes by these very words.
                    assert_eq!(
                        s.via.contains("deadly"),
                        s.via.ends_with(codex_core::fall::MISS_KILLS)
                    );
                }
                "ladder" => assert!(s.two_way && depth < 0.0, "{s:?}"),
                kind => assert!(kind.is_empty(), "{s:?}"),
            }
        }
    }

    /// Every jump and ladder listed by hand finds ground at both ends in
    /// the built graph and is an edge there. (The older plain steps snap
    /// farther; the build lists those that join nothing.)
    #[test]
    #[ignore = "requires the rebuilt graphs in CODEX_ACADEMY_PATHS"]
    fn steps_listed_by_hand_are_in_the_graph() {
        let dir = std::path::PathBuf::from(std::env::var_os("CODEX_ACADEMY_PATHS").unwrap());
        let g = std::fs::read(dir.join("overworld.bin")).unwrap();
        let g = codex_core::paths::Graph::from_bytes(&g).unwrap();
        for s in STEPS.iter().filter(|s| !s.kind.is_empty()) {
            let off = codex_map::pathgraph::JOIN_OFF_M;
            let end = |p| {
                g.node_near(p, off, 1.0)
                    .unwrap_or_else(|| panic!("no ground: {s:?}"))
            };
            let (a, b) = (end(s.from), end(s.to));
            assert!(g.edges(a).contains(&b), "{s:?}");
            assert!(!s.two_way || g.edges(b).contains(&a), "{s:?}");
        }
    }

    #[test]
    fn warps_come_from_the_events_a_script_starts() {
        let common = script(&[gate_event(90005605)]);
        let mut start = i32s(&[0, 90005605u32 as i32, 1047561500]);
        start.extend_from_slice(&[12, 5, 0, 0]);
        start.extend_from_slice(&i32s(&[12052020]));
        // A coffin of the block's own: a cutscene and a warp, no arguments.
        let coffin = (
            12022502u64,
            vec![
                (3, 24, i32s(&[1, 9520, 12021502])),
                (
                    2002,
                    11,
                    i32s(&[12020000, 0, 12032502, 12030000, 10000, 0, 0]),
                ),
            ],
            vec![],
        );
        // An event that warps without a button (a boss's defeat): no link.
        let boss = (
            12032850u64,
            vec![(
                2002,
                11,
                i32s(&[12030021, 0, 12032858, 12030000, 10000, 0, 1]),
            )],
            vec![],
        );
        let s = script(&[
            (
                0,
                vec![
                    (2000, 6, start),
                    (2000, 0, i32s(&[0, 12022502])),
                    (2000, 0, i32s(&[0, 12032850])),
                    // Twice the same: once.
                    (2000, 0, i32s(&[0, 12022502])),
                ],
                vec![],
            ),
            coffin,
            boss,
        ]);
        assert_eq!(
            warps_of(&s, Some(&common)),
            [
                Warp {
                    button: 1047561500,
                    block: (12, 5, 0),
                    point: 12052020,
                    ride: false,
                    waits: None,
                },
                Warp {
                    button: 12021502,
                    block: (12, 3, 0),
                    point: 12032502,
                    ride: true,
                    waits: None,
                },
            ]
        );
        // Without the shared events only the block's own.
        assert_eq!(warps_of(&s, None).len(), 1);
    }

    #[test]
    fn a_sending_gate_says_what_it_waits_for() {
        let common = script(&[gate_event(90005605), gate_event(90005646), gate_event(7)]);
        let call = |event: u32, args: &[i32]| {
            let mut a = i32s(&[0, event as i32, 77]);
            a.extend_from_slice(&[12, 5, 0, 0]);
            a.extend_from_slice(&i32s(args));
            let s = script(&[(0, vec![(2000, 6, a)], vec![])]);
            warps_of(&s, Some(&common))[0].waits
        };
        // The eighth argument of the one event, the first of the other.
        assert_eq!(call(90005605, &[5, 1, 2, 3, 4, 0, 0]), Some(0));
        assert_eq!(call(90005605, &[5, 1, 2, 3, 4, 9410, 0]), Some(9410));
        assert_eq!(call(90005646, &[5]), Some(77));
        // Too short a call, and an event nobody read: nothing is claimed.
        assert_eq!(call(90005605, &[5, 1]), None);
        assert_eq!(call(7, &[5, 1, 2, 3, 4, 9410, 0]), None);

        let at = LinkEnd {
            map: MapName::Overworld,
            at: [1., 2., 3.],
        };
        let warp = |waits| Warp {
            button: 77,
            block: (12, 5, 0),
            point: 5,
            ride: false,
            waits,
        };
        let gate = |waits, needs| warp_gate(&warp(waits), LinkKind::Portal, at, needs);
        assert!(gate(Some(0), None).unwrap().free);
        let g = gate(Some(9410), None).unwrap();
        assert!(!g.free && g.flags == [9410] && !g.text.is_empty());
        // No lock of its own, but its place asks for something; a warp
        // whose event was not read; a coffin.
        assert!(gate(Some(0), Some("a quest")).is_none());
        assert!(gate(None, None).is_none());
        assert!(warp_gate(&warp(Some(0)), LinkKind::Coffin, at, None).is_none());
    }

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
    fn lifts_gates_and_coffins_become_links() {
        // The underground block m12_02 lies 500 m under block m60_45_37.
        let mapper = WorldMapper::new(vec![LegacyConv {
            src: (12, 2, 0),
            src_pos: [0.0, 0.0, 0.0],
            dst: (60, 45, 37),
            dst_pos: [0.0, -500.0, 0.0],
        }]);
        let warps = [
            // A gate on the surface to a point below.
            Warp {
                button: 1033471610,
                block: (12, 2, 0),
                point: 12022210,
                ride: false,
                waits: None,
            },
            // A gate between two places of the surface.
            Warp {
                button: 1045371600,
                block: (60, 45, 37),
                point: 1045372600,
                ride: false,
                waits: None,
            },
            // An evergaol: into its own copy of the place, left out.
            Warp {
                button: 1045371805,
                block: (60, 45, 37),
                point: 1045372600,
                ride: false,
                waits: None,
            },
            // A grand lift: a warp with a cutscene, straight up.
            Warp {
                button: 1045371500,
                block: (60, 45, 37),
                point: 1045372500,
                ride: true,
                waits: None,
            },
            // Into the Roundtable Hold: left out.
            Warp {
                button: 1045371600,
                block: (11, 10, 0),
                point: 1045372600,
                ride: false,
                waits: None,
            },
            // A coffin below; its point is a part, not a region.
            Warp {
                button: 12021502,
                block: (12, 2, 0),
                point: 12022502,
                ride: true,
                waits: None,
            },
            // A point no layout places: left out.
            Warp {
                button: 12021999,
                block: (12, 2, 0),
                point: 1,
                ride: false,
                waits: None,
            },
        ];
        let wanted: Vec<i32> = warps.iter().flat_map(|w| [w.button, w.point]).collect();
        let wanted = |e: i32| wanted.contains(&e);
        let mut found = Found::default();
        let over = msb::Msb {
            parts: vec![
                part("AEG239_020_2000", 1045371526, [10.0, 27.0, 20.0]),
                // A top lever with no bottom lever under it.
                part("AEG239_020_2001", 1045371527, [-100.0, 27.0, 20.0]),
                // The same model without an entity id: scenery.
                part("AEG239_020_2002", 0, [10.0, 27.0, 20.0]),
                part("AEG099_510_9000", 1033471610, [50.0, 30.0, 60.0]),
                part("AEG099_510_9001", 1045371600, [70.0, 30.0, 60.0]),
                part(
                    "m60_45_37_00-AEG099_170_1000",
                    1045371805,
                    [75.0, 30.0, 60.0],
                ),
                part("AEG099_090_9000", 1045371500, [-60.0, 30.0, 60.0]),
                // A lift of the capital with one lever: its other floor
                // is where the platform rests.
                part("AEG227_050_0507", 1045371611, [-50.0, 90.0, -50.0]),
                part("AEG227_001_0501", 1045371610, [-54.0, 33.0, -50.0]),
                // A small lift of the capital: two levers 8.5 m apart in
                // height are two floors.
                part("AEG227_050_0504", 1045371521, [50.0, 39.5, -90.0]),
                part("AEG227_050_0505", 1045371522, [45.0, 31.0, -81.0]),
                part("AEG227_002_0500", 1045371520, [47.0, 31.0, -85.0]),
            ],
            regions: vec![
                msb::Region {
                    entity: 1045372600,
                    pos: [90.0, 30.0, 60.0],
                },
                msb::Region {
                    entity: 1045372500,
                    pos: [-60.0, 430.0, 62.0],
                },
            ],
            ..Default::default()
        };
        let under = msb::Msb {
            parts: vec![
                part("AEG239_021_0500", 12021527, [18.0, 8.0, 26.0]),
                // The same lever again in an overlapping block's layout,
                // a little lower: one floor.
                part("AEG239_021_0502", 12021528, [19.0, -3.0, 27.0]),
                // A lift inside the underground: two levers too far apart
                // for one lift but for the platform between them.
                part("AEG239_021_0501", 12021522, [100.0, 8.0, 26.0]),
                part("AEG239_013_0500", 12021510, [113.0, -40.0, 26.0]),
                part("AEG239_023_0500", 12021512, [126.0, -60.0, 26.0]),
                part("AEG237_018_9000", 12021502, [-40.0, 10.0, -40.0]),
                part("c0000_9000", 12022502, [-80.0, 12.0, -40.0]),
                part("AEG099_510_9005", 12021999, [0.0, 0.0, 0.0]),
            ],
            regions: vec![msb::Region {
                entity: 12022210,
                pos: [60.0, 5.0, 70.0],
            }],
            ..Default::default()
        };
        found.add_block("m60_45_37_00", &over, &mapper, &wanted);
        found.add_block("m12_02_00_00", &under, &mapper, &wanted);
        // A small dungeon has no map: nothing of it is placed.
        found.add_block("m30_02_00_00", &under, &mapper, &wanted);
        let links = found.links(&warps);
        // The ways listed by hand come with them; of those only the
        // crater is looked at here.
        let regions = crate::regions::links();
        let hand = DESCENTS.len() + regions.len();
        assert_eq!(links.iter().filter(|l| l.entity == 0).count(), hand);
        let links: Vec<Link> = links
            .into_iter()
            .filter(|l| (l.entity != 0 || l.needs.is_some()) && !regions.contains(l))
            .collect();
        let kinds: Vec<(&str, u32)> = links.iter().map(|l| (l.kind.as_str(), l.entity)).collect();
        assert_eq!(
            kinds,
            [
                ("coffin", 12021502),
                ("descent", 0),
                ("lift", 12021522),
                ("lift", 1045371500),
                ("lift", 1045371521),
                ("lift", 1045371526),
                ("lift", 1045371611),
                ("portal", 1033471610),
                ("portal", 1045371600)
            ]
        );
        // The grand lift: one way (the way back is a warp of its own).
        let grand = &links[3];
        assert!(!grand.two_way);
        assert_eq!((grand.from.at[2], grand.to.at[2]), (30.0, 430.0));
        // The capital's small lift and the one with a single lever.
        let small = &links[4];
        assert!(small.two_way);
        assert_eq!((small.from.at[2], small.to.at[2]), (39.5, 31.0));
        let single = &links[6];
        assert_eq!((single.from.at[2], single.to.at[2]), (90.0, 33.0));
        // The gate between two places of the surface.
        let over = &links[8];
        assert_eq!(
            (over.from.map, over.to.map),
            (MapName::Overworld, MapName::Overworld)
        );
        // The lift below: from its upper lever to the lower one.
        let inner = &links[2];
        assert_eq!(
            (inner.from.map, inner.to.map),
            (MapName::Underground, MapName::Underground)
        );
        assert_eq!((inner.from.at[2], inner.to.at[2]), (-492.0, -560.0));
        let lift = &links[5];
        assert!(lift.two_way && lift.needs.is_none());
        assert_eq!(lift.from.map, MapName::Overworld);
        assert_eq!(lift.to.map, MapName::Underground);
        // Block m60_45_37 starts at global (11520, 9472): pixel
        // x = 11520 + 10 - 7040, y = 16512 - (9472 + 20).
        assert_eq!(lift.from.at, [4490.0, 7020.0, 27.0]);
        assert_eq!(lift.to.at, [4499.0, 7013.0, -503.0]);
        let gate = &links[7];
        assert!(!gate.two_way);
        assert_eq!(gate.needs.as_deref(), Some("an Imbued Sword Key"));
        assert_eq!(gate.to.at, [4540.0, 6970.0, -495.0]);
        let coffin = &links[0];
        assert_eq!(
            (coffin.from.map, coffin.to.map),
            (MapName::Underground, MapName::Underground)
        );
        assert_eq!(coffin.to.at, [4400.0, 7080.0, -488.0]);
        assert!(links[1].needs.as_deref().unwrap().contains("Radahn"));
    }

    #[test]
    fn only_the_well_lever_with_both_matching_stops_can_be_used() {
        let upper = LinkEnd {
            map: MapName::Overworld,
            at: [10., 20., 27.],
        };
        let lower = |h| LinkEnd {
            map: MapName::Underground,
            at: [15., 20., h],
        };
        let mut found = Found::default();
        found.entities.extend([
            (1, upper),
            (2, lower(-492.)),
            (3, lower(-481.)),
            (4, upper),
            (6, lower(-482.)),
        ]);
        let mut calls = crate::shadow::Calls::default();
        for (lower, stop) in [(2, 5), (3, 6)] {
            calls.controls.push(crate::shadow::LiftCall {
                event: crate::shadow::LIFT,
                used: 1,
                plate: false,
                upper: 1,
                lower,
                stops: [4, stop],
                platform: lower + 10,
                position: 17,
                moving: 18,
                activation: 0,
            });
        }
        let mut link = Link {
            kind: LinkKind::Lift,
            entity: 1,
            from: upper,
            to: lower(-492.),
            two_way: true,
            gate: None,
            name: None,
            needs: None,
            doubtful: false,
        };
        assert!(resolve_well(&mut link, &calls, &found));
        assert_eq!(link.to, lower(-481.));
        calls.controls.reverse();
        found.entities.insert(5, lower(-492.));
        assert!(!resolve_well(&mut link, &calls, &found));
        found.entities.remove(&5);
        found.entities.get_mut(&6).unwrap().map = MapName::Overworld;
        assert!(!resolve_well(&mut link, &calls, &found));
        found.entities.insert(6, lower(-472.));
        assert!(!resolve_well(&mut link, &calls, &found));
    }

    #[test]
    fn the_shared_lift_events_lifts_join_the_base_games_floors() {
        let end = |map, at| LinkEnd { map, at };
        let o = MapName::Overworld;
        // Raya Lucaria's lift by its stops; a well's lift the levers
        // already made; one with a stop the layouts lack; the DLC's.
        let calls = crate::shadow::Calls {
            lifts: vec![
                (14001516, 14002516, 14002517),
                (12011511, 12012511, 12012512),
                (14001521, 14002521, 99),
                (21001511, 21002511, 21002512),
            ],
            ..Default::default()
        };
        let mut found = Found::default();
        for (e, at) in [
            (14002516, end(o, [1913.7, 4848.0, 463.8])),
            (14002517, end(o, [1913.7, 4848.0, 440.2])),
            (12012511, end(MapName::Underground, [2566.2, 4726.6, 97.1])),
            (12012512, end(MapName::Underground, [2566.2, 4726.6, 67.0])),
            (14002521, end(o, [1867.8, 4888.2, 582.1])),
            (21002511, end(MapName::Dlc, [5351.2, 4541.2, 587.0])),
            (21002512, end(MapName::Dlc, [5351.2, 4541.2, 437.1])),
        ] {
            found.entities.insert(e, at);
        }
        let well = Link {
            kind: LinkKind::Lift,
            from: end(MapName::Underground, [2572.5, 4724.5, 97.2]),
            to: end(MapName::Underground, [2559.8, 4728.7, 67.1]),
            two_way: true,
            gate: None,
            needs: None,
            entity: 12011511,
            name: None,
            doubtful: false,
        };
        let l = event_lifts(&calls, &found, std::slice::from_ref(&well));
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].entity, 14001516);
        assert_eq!((l[0].from.at[2], l[0].to.at[2]), (463.8, 440.2));
        assert!(l[0].two_way && l[0].kind == LinkKind::Lift);
        let mut more = calls;
        more.lifts.extend([
            (12011511, 12012511, 12012513),
            (12011512, 12012511, 12012512),
            (12011511, 12012512, 12012511),
        ]);
        found
            .entities
            .insert(12012513, end(MapName::Underground, [2566.2, 4726.6, 27.0]));
        let links = event_lifts(&more, &found, &[well]);
        assert_eq!(links.len(), 3);
        assert!(
            links
                .iter()
                .any(|l| l.entity == 12011511 && l.to.at[2] == 27.)
        );
        assert!(links.iter().any(|l| l.entity == 12011512));
    }
}
