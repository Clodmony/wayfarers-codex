//! The Realm of Shadow's ways: what joins the pieces of its walking graph
//! and what leads into it, read with the passages and connections of
//! [`crate::links`] when the graphs are built.
//!
//! The DLC's doors, levers, lifts and ladders are models no list names,
//! so most of this is read from what the event scripts do with them, by
//! entity id:
//!
//! - **Lifts.** A block's script starts the shared lift event
//!   ([`LIFT`]) once per lift with the platform, the two levers and the
//!   two points the platform stops at; a lift worked by a plate on its
//!   floor ([`LIFT_PLATE`]) with the platform and its stops. The stops
//!   are the connection's ends: a lift is travelled both ways.
//! - **Ladders that are kicked down** (shortcuts, [`LADDER`]): the
//!   script names the ladder; it joins the floors of its shaft like a
//!   lift's passage (its model's foot is at the top as often as at the
//!   bottom).
//! - **Spiritsprings** are not read here: the layouts hold them as
//!   points of their own kind, in the Realm of Shadow as in the Lands
//!   Between ([`crate::springs`]). (Stage 23b took the shared event
//!   90005639 for an open spring. It is not one: the event waits for a
//!   hit on an object hung high over the spot, lets it fall and puts a
//!   treasure on the ground under it; no layout has a jump there.)
//! - **Warps.** The cocoon's withered arm in the Mohgwyn Palace (into the
//!   Realm of Shadow, one way: the way back is fast travel only), the
//!   sending gate, the coffin under the Shadow Keep, the sealing tree at
//!   the Church of the Bud: the warps [`crate::links::warps_of`] finds,
//!   kept here when an end lies on the DLC's map.
//! - **Doors and gates** ([`DOORS`]): the models the layouts' action
//!   events and the scripts' door events act on. They are passages: the
//!   graph's pieces around one are joined.
//! - **Ways by hand** ([`STEPS`], [`WAYS`]): what the files do not tell
//!   (ledges to drop off, stairs the navmeshes leave open, caves walked
//!   through from one door to another), by coordinates.

use codex_core::coords::{Layer, MapName, WorldMapper};
use codex_core::paths::{Link, LinkEnd, LinkKind};
use codex_map::pathgraph::{Join, Passage, PassageKind};

use crate::emevd::{Emevd, arg_i32};
use crate::links::{Found, Warp};
use crate::{msb, parse_block, to_level0};

/// The shared lift event: its arguments (i32 each) are two flags, a
/// zero, the platform, the upper lever, an effect, the lower lever, an
/// effect, the point the platform stops at above, the one below.
pub const LIFT: i32 = 90005500;
/// What switches a lift on (stage 67). The flag, a lever and a region:
/// while the flag is off that lever is switched off (and answers "it
/// does not move"), and the flag goes on once a living player stands in
/// the region, the boarding plate of the other stop. The second one only
/// adds the check that the player lives.
pub const LIFT_ACTIVATION: [i32; 2] = [90005502, 90015502];
/// The lifts' flags that something else turns on, with the line for the
/// player. Without their flag these move from neither stop, and no call
/// switches a lever off.
pub const LIFT_WAITS: &[(u32, &str)] = &[
    // Night's Sacred Ground: m12_02 event 12022569 turns it on with
    // the imp statue's flag 12020570, at the lift's foot.
    (
        12020524,
        "This lift is not active yet. Open the seal at its lower end.",
    ),
    // Volcano Manor: the defeat flag of the boss between its stops.
    (
        16000850,
        "This lift is not active yet. Beat the boss here first.",
    ),
];
/// The same for the divine towers' great lifts (stage 50b): the same
/// arguments.
pub const LIFT_TOWER: i32 = 90005507;
/// A lift worked by a plate on its floor: two flags, a zero, the
/// platform, then the stops above and below.
pub const LIFT_PLATE: i32 = 90005503;
/// Leyndell's: levers, but no stop points (it checks who has boarded).
pub const LIFT_LEYNDELL: i32 = 90005505;

/// Where the arguments of a lift event are, counted after the event's id.
/// All four set their flags in the same order (stage 67): the first is on
/// while the platform stands at the top, `moving` during the ride. The
/// platform is always the fourth.
struct LiftArgs {
    event: i32,
    /// What calls it above and below: levers, or for a plate lift the
    /// regions the player walks into.
    controls: [usize; 2],
    stops: Option<[usize; 2]>,
    moving: usize,
    activation: usize,
    plate: bool,
}

const LIFT_PLATFORM: usize = 3;

const LIFT_EVENTS: [LiftArgs; 4] = [
    LiftArgs {
        event: LIFT,
        controls: [4, 6],
        stops: Some([8, 9]),
        moving: 10,
        activation: 12,
        plate: false,
    },
    LiftArgs {
        event: LIFT_TOWER,
        controls: [4, 6],
        stops: Some([8, 9]),
        moving: 10,
        activation: 12,
        plate: false,
    },
    LiftArgs {
        event: LIFT_LEYNDELL,
        controls: [4, 6],
        stops: None,
        moving: 8,
        activation: 10,
        plate: false,
    },
    LiftArgs {
        event: LIFT_PLATE,
        controls: [6, 7],
        stops: Some([4, 5]),
        moving: 8,
        activation: 10,
        plate: true,
    },
];

/// Only 90005520 registers a ladder (2009:00). The other two shared
/// events act on keyed and one-way doors. Treating them as shafts joins
/// the door to unrelated floors as much as 40 m away.
const LADDER: i32 = 90005520;
const DOOR_EVENTS: [i32; 2] = [90005510, 90005511];

/// What the scripts start the shared events with, by entity id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calls {
    /// Lifts: what the player uses, the stop above, the stop below.
    pub lifts: Vec<(i32, i32, i32)>,
    /// Ladders kicked down.
    pub ladders: Vec<i32>,
    pub doors: Vec<i32>,
    pub activation_flags: std::collections::BTreeMap<i32, u32>,
    pub controls: Vec<LiftCall>,
    /// The calls that switch a lift on: flag, the switched-off lever.
    pub activators: Vec<(u32, i32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiftCall {
    pub event: i32,
    /// What a connection names it by: the upper lever, for a plate lift
    /// the platform.
    pub used: i32,
    pub platform: i32,
    pub upper: i32,
    pub lower: i32,
    pub stops: [i32; 2],
    pub position: u32,
    pub moving: u32,
    /// The flag it moves with; 0 for a free lift.
    pub activation: u32,
    /// Called by walking up to it, not by a lever.
    pub plate: bool,
}

impl Calls {
    /// Adds the shared events one script starts (`2000:6`: slot, event,
    /// then the event's arguments).
    pub fn add(&mut self, script: &Emevd) {
        for i in crate::gates::initializers(script) {
            if !i.is(2000, 6) {
                continue;
            }
            let arg = |k: usize| arg_i32(&i.args, 8 + 4 * k);
            let event = arg_i32(&i.args, 4);
            if let Some(l) = LIFT_EVENTS.iter().find(|l| l.event == event) {
                let platform = arg(LIFT_PLATFORM);
                let [upper, lower] = l.controls.map(arg);
                let used = if l.plate { platform } else { upper };
                if let Some([top, bottom]) = l.stops {
                    push(&mut self.lifts, (used, arg(top), arg(bottom)));
                }
                if i.args.len() >= 8 + 4 * (l.moving + 1) && arg(0) > 0 && arg(l.moving) > 0 {
                    push(
                        &mut self.controls,
                        LiftCall {
                            event,
                            used,
                            platform,
                            upper,
                            lower,
                            stops: l.stops.map_or([0; 2], |s| s.map(arg)),
                            position: arg(0) as u32,
                            moving: arg(l.moving) as u32,
                            // A short call has none.
                            activation: arg(l.activation).max(0) as u32,
                            plate: l.plate,
                        },
                    );
                }
            }
            if LIFT_ACTIVATION.contains(&event) && arg(0) > 0 {
                push(&mut self.activators, (arg(0) as u32, arg(1)));
            }
            if event == LADDER || DOOR_EVENTS.contains(&event) {
                let asset = arg(1);
                if event == LADDER {
                    push(&mut self.ladders, asset);
                } else {
                    push(&mut self.doors, asset);
                }
                if arg(0) > 0 {
                    self.activation_flags.insert(asset, arg(0) as u32);
                }
            }
        }
    }

    /// What a lift waits for (stage 67): `None` for a free lift, and for
    /// one whose flag nothing here explains (it stays as it was).
    pub fn activation(&self, c: &LiftCall) -> Option<codex_core::ways::actions::Activation> {
        use codex_core::ways::actions::{Activation, Locked};
        let made = |flag, locked, text: &str| Activation {
            flag,
            locked,
            text: text.into(),
        };
        // A lift without the 13th argument can still have its lever
        // switched off (Ruin-Strewn Precipice): then it can only be away
        // from that stop, and nothing there calls it.
        let lever = self.activators.iter().find(|a| {
            (a.1 == c.upper || a.1 == c.lower) && (c.activation == 0 || a.0 == c.activation)
        });
        match lever {
            Some(&(f, l)) if l == c.upper => Some(made(f, Locked::Upper, "")),
            Some(&(f, _)) => Some(made(f, Locked::Lower, "")),
            None if self.activators.iter().any(|a| a.0 == c.activation) => None,
            None => LIFT_WAITS
                .iter()
                .find(|w| w.0 == c.activation)
                .map(|w| made(w.0, Locked::Both, w.1)),
        }
    }

    /// The entities whose places the connections need.
    pub fn wanted(&self) -> impl Iterator<Item = i32> + '_ {
        self.lifts.iter().flat_map(|l| [l.1, l.2]).chain(
            self.controls
                .iter()
                .flat_map(|l| [l.upper, l.lower, l.platform]),
        )
    }
}

fn push<T: PartialEq>(list: &mut Vec<T>, v: T) {
    if !list.contains(&v) {
        list.push(v);
    }
}

/// The DLC's doors and gates, by model: the assets the layouts' action
/// events act on (a door opened by hand), those the scripts' door events
/// name (opened from one side only, by a lever, by a key), and the gates
/// of the forts. Levers and lifts are not among them.
/// Some stand without an entity id (nothing in the scripts moves them:
/// they open by hand).
pub const DOORS: &[&str] = &[
    "AEG417_007",
    "AEG417_011",
    "AEG417_012",
    "AEG417_013",
    "AEG427_015",
    "AEG427_019",
    "AEG427_021",
    "AEG427_022",
    "AEG427_024",
    "AEG427_029",
    "AEG427_030",
    "AEG427_031",
    "AEG464_000",
    "AEG464_001",
    "AEG464_002",
    "AEG464_003",
    "AEG464_004",
    "AEG464_005",
    "AEG464_010",
    "AEG464_013",
    "AEG464_014",
    "AEG464_015",
    "AEG464_016",
    "AEG464_023",
    "AEG464_024",
    "AEG464_031",
    "AEG464_032",
    "AEG464_035",
    "AEG464_044",
    "AEG464_060",
    "AEG052_267",
    "AEG052_407",
];

/// Ladders the scripts do not name (they are not kicked down), by model.
pub const LADDER_MODELS: &[&str] = &[
    "AEG464_040",
    "AEG464_048",
    "AEG464_049",
    "AEG464_051",
    "AEG464_071",
];

/// The coffin that carries the player on (the Shadow Keep's, down to the
/// Castle Watering Hole), and the sending gate's model.
const COFFINS: [&str; 1] = ["AEG427_016"];
const SENDING_GATE: &str = "AEG099_510";

/// What some of the DLC's connections ask for, by the entity id of the
/// asset the player uses.
pub const NEEDS: &[(u32, &str)] = &[
    // The cocoon's withered arm in the Mohgwyn Palace.
    (
        12051500,
        "Mohg, Lord of Blood and Starscourge Radahn defeated (touch the withered arm)",
    ),
    // The sealing tree at the Church of the Bud, into Enir-Ilim.
    (
        2044451500,
        "Messmer's Kindling (Messmer the Impaler defeated): burn the sealing tree",
    ),
    // The lift down to the Tree-Worship Passage stands under water.
    (
        21001526,
        "the Church District drained (the lever on its rooftops)",
    ),
];

/// How a warp that is neither gate nor coffin is taken, by the entity id
/// of the asset the player uses.
pub const WARP_NAMES: &[(u32, &str)] = &[
    (12051500, "touch the withered arm in the cocoon"),
    (2044451500, "burn the sealing tree"),
];

const fn step(from: [f32; 3], to: [f32; 3], two_way: bool) -> Join {
    Join::plain(MapName::Dlc, from, to, two_way)
}

/// A way down deeper than a fall that hurts, gone down ledge by ledge or
/// landed by the game (stage 61): `via` says how; it is kept, not cut as
/// a deadly fall.
const fn staged(from: [f32; 3], to: [f32; 3], via: &'static str) -> Join {
    Join {
        via,
        ..Join::plain(MapName::Dlc, from, to, false)
    }
}

/// Ways on foot the DLC's navmeshes leave open (map pixel x, y and height
/// of both ends, each on a node of the graph): a doorway, a stair or a
/// ladder between two floors, a stretch of road under a bridge; one way
/// where it is a drop. They become edges of the DLC's graph. They were
/// found by walking the graph from the Gravesite Plain's first grace and
/// looking where it ends closest to the ground of the next grace; the
/// game's files do not name them.
pub const STEPS: &[Join] = &[
    // Storehouse: a ladder between the floors.
    step([5509.0, 4382.7, 723.0], [5509.5, 4381.6, 729.1], true),
    // Storehouse: a ladder between the floors.
    step([5473.6, 4339.8, 759.2], [5473.3, 4340.6, 769.1], true),
    // Storehouse: the step into the back section.
    step([5519.8, 4372.0, 706.0], [5521.4, 4374.5, 709.1], true),
    // Moorth Highway under the bridge.
    step([5520.0, 5457.0, 390.8], [5520.0, 5491.0, 384.5], true),
    // Viaduct from the Minor Tower to Rauh.
    step([4719.6, 4511.0, 559.0], [4700.8, 4514.6, 560.9], true),
    // Moorth Ruins: the hole down to the cave of Bonny Village.
    step([5553.4, 5200.1, 328.1], [5550.8, 5196.9, 310.8], false),
    // Ellac River: down the falls.
    step([5021.0, 5640.6, 164.4], [5029.8, 5644.8, 156.6], false),
    // Church of the Bud: into Romina's hall.
    step([4175.9, 4818.6, 625.3], [4175.9, 4820.5, 625.3], true),
    // Tree-Worship Passage: on to the Scadutree's base.
    step([5627.2, 4318.3, 211.0], [5628.3, 4317.4, 210.0], true),
    // Ellac River's mouth onto the Cerulean Coast.
    step([5165.2, 6522.5, 48.8], [5150.7, 6560.4, 52.4], true),
    // Storehouse: up to the loft.
    step([5547.2, 4344.5, 749.2], [5552.9, 4353.9, 759.0], true),
    // Recluses' River: down the falls.
    step([5691.9, 4971.5, 256.9], [5671.2, 5037.7, 244.7], false),
    // Recluses' River Downstream: down to the spring's basin (guides:
    // down the gravestone ledges to the river, left of the waterfall).
    staged(
        [5813.0, 5214.1, 215.9],
        [5809.5, 5218.5, 176.0],
        "down the gravestone ledges",
    ),
    // Cerulean Coast: up the slope to Charo's Hidden Grave.
    step([5392.6, 6583.5, 25.9], [5394.5, 6572.8, 39.7], true),
    // The Fissure: down into the Stone Coffin Fissure.
    step([5098.3, 7420.6, -125.8], [5097.2, 7421.1, -127.9], false),
    // Stone Coffin Fissure: down the coffins (guides: down the rocky
    // platforms and the coffins, ledge by ledge).
    staged(
        [5131.3, 7472.5, -151.6],
        [5136.9, 7479.9, -196.7],
        "down the coffins, ledge by ledge",
    ),
    // Darklight Catacombs: the way in.
    step([5909.8, 5450.0, 81.8], [5910.8, 5450.2, 67.2], true),
    // Church of the Bud: out of Romina's hall to the sealing tree.
    step([4163.1, 4887.8, 625.3], [4163.3, 4888.2, 625.3], true),
    // Church District Highroad: the road's gap.
    step([5895.2, 4508.2, 445.0], [5894.6, 4505.5, 445.1], true),
    // Rauh: the ladder below the ruins' west.
    step([4539.2, 4639.5, 544.4], [4540.1, 4641.5, 556.7], true),
    // Enir-Ilim: the Spiral Rise's doorway.
    step([4007.2, 5152.5, 736.3], [4005.2, 5152.0, 736.7], true),
    // Dragon's Pit Terminus: out of the cave.
    step([5351.6, 6074.2, 98.6], [5352.2, 6073.6, 98.7], true),
    // Dragon's Pit: the way in.
    step([5132.8, 6004.2, 364.3], [5136.9, 6001.5, 364.5], true),
    // Rivermouth Cave: the way in.
    step([4648.6, 5123.1, 168.7], [4648.0, 5123.4, 168.7], true),
    // Belurat Gaol: the way in.
    step([4383.9, 5356.9, 261.0], [4384.0, 5357.9, 260.9], true),
    // Fissure Depths: the drop to the Garden of Deep Purple (guides: off
    // the statue's head past the Fissure Depths grace; the jump does not
    // kill).
    staged(
        [5473.7, 7292.0, -221.3],
        [5474.7, 7292.1, -727.2],
        "jump off the statue's head",
    ),
    // Midra's Manse: into the library.
    step([5446.9, 6176.5, -553.7], [5443.8, 6173.9, -550.8], true),
    // Rauh: the Grand Stairway's foot.
    step([4275.3, 4938.9, 582.5], [4270.5, 4939.4, 581.9], true),
    // Fort of Reprimand: the back door.
    step([5577.0, 5606.1, 396.5], [5578.7, 5608.6, 396.1], true),
    // Enir-Ilim: out into Belurat.
    step([4287.4, 5194.6, 627.0], [4289.2, 5195.9, 627.0], false),
];

/// A connection on the DLC's map the files do not tell.
pub struct Way {
    pub kind: LinkKind,
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub two_way: bool,
    pub needs: Option<&'static str>,
    /// What the page calls it.
    pub name: &'static str,
}

/// The connections listed by hand (map pixel x, y and height of both
/// ends): stretches the graph does not hold. The DLC's small dungeons
/// have no graph of their own, two of them are the only way on (the
/// Darklight Catacombs into the Abyssal Woods, the Dragon's Pit to the
/// Jagged Peak); the Shadow Keep's lower halls, the Jagged Peak's climb
/// and two passages of the Stone Coffin Fissure have no walk mesh. The
/// route shows such a stretch as a connection: it ends where the stretch
/// begins and goes on where it ends.
pub const WAYS: &[Way] = &[
    // Shadow Keep: through the lower halls to the coffin.
    Way {
        kind: LinkKind::Unmapped,
        from: [5412.7, 4526.9, 588.0],
        to: [5451.3, 4555.6, 553.3],
        two_way: true,
        needs: None,
        name: "the Shadow Keep's lower halls",
    },
    // Jagged Peak: from the lake up to the mountain's foot.
    Way {
        kind: LinkKind::Unmapped,
        from: [6031.5, 6045.9, 167.9],
        to: [6016.2, 6056.0, 233.1],
        two_way: true,
        needs: None,
        name: "the trail up to the Jagged Peak's foot",
    },
    // Stone Coffin Fissure: on to the Fissure Waypoint.
    Way {
        kind: LinkKind::Unmapped,
        from: [5268.0, 7322.9, -270.0],
        to: [5316.9, 7212.7, -263.0],
        two_way: true,
        needs: None,
        name: "the Stone Coffin Fissure's passage",
    },
    // Jagged Peak: up to the mountainside.
    Way {
        kind: LinkKind::Unmapped,
        from: [6360.7, 6362.2, 320.3],
        to: [6408.4, 6383.0, 427.3],
        two_way: true,
        needs: None,
        name: "the Jagged Peak's trail",
    },
    // Fissure Waypoint on to the Fissure Depths (grace to grace).
    Way {
        kind: LinkKind::Unmapped,
        from: [5314.0, 7184.0, -259.0],
        to: [5492.0, 7210.0, -217.0],
        two_way: true,
        needs: None,
        name: "the Stone Coffin Fissure's passage",
    },
    // Darklight Catacombs through to the Abyssal Woods.
    Way {
        kind: LinkKind::Dungeon,
        from: [5970.0, 5392.0, 80.0],
        to: [5875.0, 5725.0, -552.0],
        two_way: true,
        needs: Some("Jori, Elder Inquisitor defeated"),
        name: "the Darklight Catacombs",
    },
    // Dragon's Pit through to its terminus.
    Way {
        kind: LinkKind::Dungeon,
        from: [5148.0, 6000.0, 361.0],
        to: [5320.0, 6064.0, 96.0],
        two_way: false,
        needs: Some("Ancient Dragon-Man defeated"),
        name: "the Dragon's Pit",
    },
    // Jagged Peak: the climb to the summit.
    Way {
        kind: LinkKind::Unmapped,
        from: [6781.6, 6410.7, 574.1],
        to: [6800.5, 6422.0, 950.1],
        two_way: true,
        needs: None,
        name: "the Jagged Peak's trail",
    },
];

/// The Gravesite Plain's first Site of Grace (map pixel x, y, height):
/// where the reach report of the checks starts.
pub const GRAVESITE_PLAIN: [f32; 3] = [4797.6, 6237.9, 340.9];

/// Known paths for `codex-paths-build check-links`: name, the start's
/// map and place, the goal's.
pub type Check = (&'static str, MapName, [f32; 3], MapName, [f32; 3]);

const COCOON: [f32; 3] = [5549.4, 6790.8, -131.0];
/// Church of Elleh, grace g61423600. Use the same floor and position
/// as the page when checking cross-map paths and nearby springs.
pub const ELLEH: [f32; 3] = [3671.3, 7216.7, 91.0];

pub const CHECKS: &[Check] = &[
    (
        "Cocoon of the Empyrean -> Gravesite Plain",
        MapName::Underground,
        COCOON,
        MapName::Dlc,
        GRAVESITE_PLAIN,
    ),
    (
        "Elleh -> Gravesite Plain",
        MapName::Overworld,
        ELLEH,
        MapName::Dlc,
        GRAVESITE_PLAIN,
    ),
    (
        "Cocoon of the Empyrean -> Shadow Keep Main Gate",
        MapName::Underground,
        COCOON,
        MapName::Dlc,
        [5359.6, 4526.5, 588.1],
    ),
    (
        "Gravesite Plain -> Belurat, Tower Settlement",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [4228.8, 5404.4, 476.6],
    ),
    (
        "Gravesite Plain -> Moorth Highway, South",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [5486.0, 5503.0, 386.0],
    ),
    (
        "Gravesite Plain -> Castle Watering Hole",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [5554.8, 4583.9, 260.1],
    ),
    (
        "Gravesite Plain -> Abyssal Woods",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [5874.8, 5725.2, -551.5],
    ),
    (
        "Gravesite Plain -> Gate of Divinity",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [4123.6, 5241.8, 944.0],
    ),
    (
        "Gravesite Plain -> Rauh Ancient Ruins, East",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [4641.8, 4581.4, 563.0],
    ),
    (
        "Gravesite Plain -> Jagged Peak Summit",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [6827.5, 6428.2, 954.2],
    ),
    (
        "Gravesite Plain -> Scadutree Base",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [5719.7, 4111.5, 190.1],
    ),
    (
        "Gravesite Plain -> Garden of Deep Purple",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [5388.8, 7369.2, -729.1],
    ),
    (
        "Gravesite Plain -> Bonny Village",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [5623.4, 5250.4, 321.1],
    ),
    (
        "Gravesite Plain -> Hinterland",
        MapName::Dlc,
        GRAVESITE_PLAIN,
        MapName::Dlc,
        [5640.5, 4305.3, 565.2],
    ),
    (
        "Shadow Keep Main Gate -> Gravesite Plain",
        MapName::Dlc,
        [5359.6, 4526.5, 588.1],
        MapName::Dlc,
        GRAVESITE_PLAIN,
    ),
    (
        "Bonny Village -> Gravesite Plain",
        MapName::Dlc,
        [5623.4, 5250.4, 321.1],
        MapName::Dlc,
        GRAVESITE_PLAIN,
    ),
    (
        "Hinterland -> Gravesite Plain",
        MapName::Dlc,
        [5640.5, 4305.3, 565.2],
        MapName::Dlc,
        GRAVESITE_PLAIN,
    ),
];

fn needs(entity: i32) -> Option<String> {
    NEEDS
        .iter()
        .find(|n| n.0 == entity as u32)
        .map(|n| n.1.to_string())
}

/// The DLC's passages of one layout: its doors by model, and the ladders
/// the scripts name.
pub fn passages_of_block(
    block: &str,
    layout: &msb::Msb,
    mapper: &WorldMapper,
    calls: &Calls,
    ladders: &std::collections::HashSet<i32>,
) -> Vec<Passage> {
    let Some(block) = parse_block(block) else {
        return Vec::new();
    };
    layout
        .parts
        .iter()
        .filter(|p| p.kind == msb::PART_ASSET)
        .filter_map(|p| {
            // A ladder joins the floors of its shaft like a lift.
            let named = p.entity != 0 && calls.ladders.contains(&p.entity);
            let door = p.entity != 0 && calls.doors.contains(&p.entity);
            let ladder = named || LADDER_MODELS.contains(&p.model());
            let kind = if ladder {
                PassageKind::ScriptLadder
            } else if (door || DOORS.contains(&p.model())) && !ladders.contains(&p.entity) {
                PassageKind::Door
            } else {
                return None;
            };
            let (b, pos) = to_level0(block, p.pos);
            let g = mapper.to_global(b, pos)?;
            let map = MapName::of(Layer::of(b, Some(&g)), &g)?;
            // The models are the Realm of Shadow's. An event can name
            // a passage anywhere unless `passages` knows its model already.
            let base = (named || door) && crate::passages::kind(p.model()).is_none();

            (map == MapName::Dlc || base).then_some(Passage {
                entity: p.entity.max(0) as u32,
                activation_flag: calls.activation_flags.get(&p.entity).copied(),
                map,
                kind,
                at: [g.x, g.y, g.z],
                free: false,
                hand: crate::passages::HAND
                    .iter()
                    .find(|h| h.entity as i32 == p.entity),
            })
        })
        .collect()
}

/// The connections with an end on the DLC's map: the lifts
/// of `calls`, the `warps`, and the ways listed by hand. `found` holds
/// the places of the entities they name.
pub fn links(calls: &Calls, warps: &[Warp], found: &Found) -> Vec<Link> {
    let at = |e: i32| found.entities.get(&e).copied();
    let dlc = |e: &LinkEnd| e.map == MapName::Dlc;
    let mut out: Vec<Link> = Vec::new();
    let mut add = |l: Link| {
        if !out.contains(&l) {
            out.push(l);
        }
    };
    for &(used, top, bottom) in &calls.lifts {
        let (Some(from), Some(to)) = (at(top), at(bottom)) else {
            continue;
        };
        if dlc(&from) && dlc(&to) {
            add(Link {
                kind: LinkKind::Lift,
                from,
                to,
                two_way: true,
                gate: None,
                needs: needs(used),
                name: None,
                entity: used as u32,
                doubtful: false,
            });
        }
    }
    for w in warps {
        let (Some(from), Some(to)) = (at(w.button), at(w.point)) else {
            continue;
        };
        if !dlc(&from) && !dlc(&to) {
            continue;
        }
        let model = found.models.get(&w.button).map_or("", String::as_str);
        let kind = if model.contains(SENDING_GATE) {
            LinkKind::Portal
        } else if COFFINS.iter().any(|c| model.contains(c)) {
            LinkKind::Coffin
        } else {
            LinkKind::Warp
        };
        let gate = crate::links::warp_gate(w, kind, from, needs(w.button).as_deref());
        add(Link {
            kind,
            from,
            to,
            two_way: false,
            gate,
            needs: needs(w.button),
            name: WARP_NAMES
                .iter()
                .find(|n| n.0 == w.button as u32)
                .map(|n| n.1.to_string()),
            entity: w.button as u32,
            doubtful: false,
        });
    }
    for w in WAYS {
        add(Link {
            kind: w.kind,
            from: LinkEnd {
                map: MapName::Dlc,
                at: w.from,
            },
            to: LinkEnd {
                map: MapName::Dlc,
                at: w.to,
            },
            two_way: w.two_way,
            gate: None,
            needs: w.needs.map(str::to_string),
            name: Some(w.name.to_string()),
            entity: 0,
            doubtful: false,
        });
    }
    out.sort_by(|a, b| {
        (a.kind.as_str(), a.entity, a.from.at[0].to_bits()).cmp(&(
            b.kind.as_str(),
            b.entity,
            b.from.at[0].to_bits(),
        ))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::tests::script;

    /// The arguments of `2000:6`: a slot, the event, its own arguments.
    fn call(event: i32, args: &[i32]) -> (i32, i32, Vec<u8>) {
        let mut b = Vec::new();
        for v in [0, event].iter().chain(args) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        (2000, 6, b)
    }

    fn calls() -> Calls {
        let s = script(&[(
            0,
            vec![
                // A lift: flags, 0, platform, upper lever, sfx, lower
                // lever, sfx, the top stop, the bottom stop.
                call(LIFT, &[1, 2, 0, 500, 21001526, 9, 512, 9, 601, 602]),
                // The same lift started twice is one.
                call(LIFT, &[1, 2, 0, 500, 21001526, 9, 512, 9, 601, 602]),
                // A divine tower's lift.
                call(LIFT_TOWER, &[1, 2, 0, 600, 34101511, 9, 612, 9, 611, 612]),
                // A plate lift: flags, 0, platform, top, bottom.
                call(LIFT_PLATE, &[1, 2, 0, 700, 701, 702]),
                // Two doors, a ladder and other events (90005639 is no spring's:
                // see the top of this file).
                call(90005639, &[1, 220, 221, 2045411502, 2]),
                call(90005510, &[1, 800]),
                call(90005511, &[1, 801]),
                call(90005520, &[1, 802, 3, 4]),
                call(90005300, &[1, 2, 3, 4]),
                // Not a shared event's start.
                (2003, 14, vec![0; 16]),
            ],
            Vec::new(),
        )]);
        let mut c = Calls::default();
        c.add(&s);
        c
    }

    fn end(map: MapName, at: [f32; 3]) -> LinkEnd {
        LinkEnd { map, at }
    }

    #[test]
    fn the_shared_events_name_lifts_and_ladders() {
        let c = calls();
        assert_eq!(
            c.lifts,
            vec![(21001526, 601, 602), (34101511, 611, 612), (700, 701, 702)]
        );
        assert_eq!(c.doors, vec![800, 801]);
        assert_eq!(c.ladders, vec![802]);
        let mut wanted: Vec<i32> = c.wanted().collect();
        wanted.sort_unstable();
        assert_eq!(wanted, vec![601, 602, 611, 612, 701, 702]);
    }

    #[test]
    fn the_four_lift_events_keep_their_flags_in_their_own_places() {
        // Every argument its own number: flag 100, then 101, 102, ...
        let args: Vec<i32> = (100..114).collect();
        for (event, used, upper, lower, stops, moving, activation) in [
            (LIFT, 104, 104, 106, [108, 109], 110, 112),
            (LIFT_TOWER, 104, 104, 106, [108, 109], 110, 112),
            (LIFT_LEYNDELL, 104, 104, 106, [0, 0], 108, 110),
            (LIFT_PLATE, 103, 106, 107, [104, 105], 108, 110),
        ] {
            let mut c = Calls::default();
            c.add(&script(&[(0, vec![call(event, &args)], Vec::new())]));
            assert_eq!(
                c.controls,
                vec![LiftCall {
                    event,
                    used,
                    platform: 103,
                    upper,
                    lower,
                    stops,
                    position: 100,
                    moving,
                    activation,
                    plate: event == LIFT_PLATE,
                }]
            );
            // Leyndell's name no stop points, so no connection comes of them.
            assert_eq!(c.lifts.len(), usize::from(event != LIFT_LEYNDELL));
            assert!(c.activation(&c.controls[0]).is_none());
        }
    }

    #[test]
    fn links_join_what_the_events_name_on_the_dlc_map() {
        let c = calls();
        let mut found = Found::default();
        let d = MapName::Dlc;
        for (e, map, at) in [
            (601, d, [10.0, 20.0, 460.0]),
            (602, d, [10.0, 20.0, 220.0]),
            // The plate lift stands in the base game: not this module's.
            (701, MapName::Overworld, [1.0, 2.0, 30.0]),
            (702, MapName::Overworld, [1.0, 2.0, 3.0]),
            // The cocoon and where it lets out; a coffin; a sending
            // gate; a warp of the base game.
            (12051500, MapName::Underground, [5538.0, 6785.0, -130.7]),
            (2046402020, d, [4757.0, 6301.0, 347.4]),
            (21001576, d, [5476.0, 4542.0, 558.0]),
            (901, d, [5515.0, 4563.0, 260.0]),
            (2047441610, d, [5096.0, 5145.0, 406.0]),
            (902, d, [4645.0, 4640.0, 520.0]),
            (903, MapName::Overworld, [1.0, 1.0, 1.0]),
            (904, MapName::Overworld, [2.0, 2.0, 2.0]),
        ] {
            found.entities.insert(e, end(map, at));
        }
        found.models.insert(21001576, "AEG427_016".into());
        found.models.insert(2047441610, "AEG099_510".into());
        found.models.insert(12051500, "AEG099_090".into());
        let warp = |button, point| Warp {
            button,
            block: (61, 0, 0),
            point,
            ride: false,
            waits: None,
        };
        let warps = [
            warp(12051500, 2046402020),
            warp(21001576, 901),
            warp(2047441610, 902),
            warp(903, 904),
            // An end the layouts did not place.
            warp(905, 906),
        ];
        let l = links(&c, &warps, &found);
        let read: Vec<&Link> = l.iter().filter(|l| l.entity != 0).collect();
        assert_eq!(read.len(), 4);
        let of = |e: u32| *read.iter().find(|l| l.entity == e).unwrap();
        let lift = of(21001526);
        assert_eq!(lift.kind, LinkKind::Lift);
        assert!(lift.two_way);
        assert_eq!(lift.from.at[2], 460.0);
        assert_eq!(lift.to.at[2], 220.0);
        assert!(lift.needs.as_deref().unwrap().contains("drained"));
        let cocoon = of(12051500);
        assert_eq!(cocoon.kind, LinkKind::Warp);
        assert_eq!(cocoon.from.map, MapName::Underground);
        assert_eq!(cocoon.to.map, MapName::Dlc);
        assert!(!cocoon.two_way);
        assert!(cocoon.needs.as_deref().unwrap().contains("Mohg"));
        assert_eq!(of(21001576).kind, LinkKind::Coffin);
        assert_eq!(of(2047441610).kind, LinkKind::Portal);
        // The ways listed by hand come with them.
        assert_eq!(l.len(), read.len() + WAYS.len());
        assert_eq!(
            cocoon.name.as_deref(),
            Some("touch the withered arm in the cocoon")
        );
        assert!(lift.name.is_none());
        assert!(l.iter().all(|l| l.kind != LinkKind::Spring));
        assert!(l.iter().any(|l| l.kind == LinkKind::Unmapped
            && l.name.as_deref() == Some("the Shadow Keep's lower halls")));
        assert!(l.iter().any(|l| l.kind == LinkKind::Dungeon
            && l.name.as_deref() == Some("the Darklight Catacombs")
            && l.needs.as_deref() == Some("Jori, Elder Inquisitor defeated")));
    }

    fn part(name: &str, entity: i32) -> msb::Part {
        msb::Part {
            name: name.into(),
            kind: msb::PART_ASSET,
            pos: [1.0, 2.0, 3.0],
            entity,
            instance: 0,
            npc_param: -1,
            talk: 0,
        }
    }

    #[test]
    fn doors_and_ladders_of_the_dlc_are_passages() {
        let layout = msb::Msb {
            parts: vec![
                // A door the scripts move, one opened by hand.
                part("AEG464_004_1000", 2049431582),
                part("AEG427_031_4000", 0),
                // A ladder by its model, a scripted door and ladder.
                part("AEG464_051_1000", 2049441580),
                part("AEG417_014_1000", 800),
                part("AEG999_001_1000", 802),
                // Scenery, and an enemy named like a door.
                part("AEG427_144_4023", 0),
                msb::Part {
                    kind: msb::PART_ASSET + 1,
                    ..part("AEG464_004_1001", 5)
                },
            ],
            treasures: Vec::new(),
            regions: Vec::new(),
            jumps: Vec::new(),
            yaws: Vec::new(),
            scales: Vec::new(),
            objacts: Vec::new(),
        };
        let mapper = WorldMapper::new(Vec::new());
        let p = passages_of_block(
            "m61_48_44_00",
            &layout,
            &mapper,
            &calls(),
            &Default::default(),
        );
        let kinds: Vec<PassageKind> = p.iter().map(|p| p.kind).collect();
        use PassageKind::{Door, ScriptLadder};
        assert_eq!(kinds, vec![Door, Door, ScriptLadder, Door, ScriptLadder]);
        assert!(p.iter().all(|p| p.map == MapName::Dlc));
        assert_eq!(p[0].at, [48.0 * 256.0 + 1.0, 2.0, 44.0 * 256.0 + 3.0]);
        // Both script events supply passages on the other maps too.
        let p = passages_of_block(
            "m60_42_36_00",
            &layout,
            &mapper,
            &calls(),
            &Default::default(),
        );
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].kind, Door);
        assert_eq!(
            (p[1].kind, p[1].map),
            (PassageKind::ScriptLadder, MapName::Overworld)
        );
        let known = msb::Msb {
            parts: vec![part("AEG027_000_1000", 800)],
            treasures: Vec::new(),
            regions: Vec::new(),
            jumps: Vec::new(),
            yaws: Vec::new(),
            scales: Vec::new(),
            objacts: Vec::new(),
        };
        assert!(
            passages_of_block(
                "m60_42_36_00",
                &known,
                &mapper,
                &calls(),
                &Default::default()
            )
            .is_empty()
        );
        assert!(
            passages_of_block("nonsense", &layout, &mapper, &calls(), &Default::default())
                .is_empty()
        );
    }

    #[test]
    fn the_tables_are_sound() {
        let unique = |mut v: Vec<i64>| {
            let n = v.len();
            v.sort_unstable();
            v.dedup();
            v.len() == n
        };
        let mut models: Vec<&str> = DOORS.iter().chain(LADDER_MODELS).copied().collect();
        let n = models.len();
        models.sort_unstable();
        models.dedup();
        assert_eq!(models.len(), n, "a model is listed twice");
        assert!(unique(NEEDS.iter().map(|t| t.0 as i64).collect()));
        for j in STEPS {
            assert_eq!(j.map, MapName::Dlc);
            assert_ne!(j.from, j.to);
            // A drop goes down.
            assert!(j.two_way || j.to[2] <= j.from[2], "{j:?}");
        }
        for w in WAYS {
            assert_ne!(w.from, w.to);
            assert!(w.needs.is_none_or(|n| !n.is_empty()));
            assert!(!w.name.is_empty());
            assert!(matches!(w.kind, LinkKind::Dungeon | LinkKind::Unmapped));
        }
        for c in CHECKS {
            assert!(c.1 == MapName::Dlc || c.3 == MapName::Dlc, "{}", c.0);
        }
    }

    #[test]
    fn a_lifts_activation_names_its_locked_stop() {
        let lift = |flag: i32, at: i32| {
            let mut a = vec![
                0,
                LIFT,
                at,
                at + 1,
                0,
                at + 2,
                at + 3,
                0,
                at + 4,
                0,
                at + 5,
                at + 6,
            ];
            a.extend([at + 7, 0, flag]);
            (2000, 6, crate::emevd::tests::ints(&a))
        };
        let on = |func: i32, flag: i32, lever: i32| {
            (
                2000,
                6,
                crate::emevd::tests::ints(&[0, func, flag, lever, 1]),
            )
        };
        let script = crate::links::tests::script(&[
            // Started from an event of its own, as in the tunnels.
            (
                77,
                vec![lift(901, 100), lift(902, 200), lift(903, 300)],
                vec![],
            ),
            (78, vec![lift(0, 400), lift(16000850, 500)], vec![]),
            (
                0,
                vec![
                    on(LIFT_ACTIVATION[0], 901, 103),
                    on(LIFT_ACTIVATION[1], 902, 204),
                    // The lift call itself carries no flag.
                    on(LIFT_ACTIVATION[0], 904, 403),
                ],
                vec![],
            ),
        ]);
        let mut calls = Calls::default();
        calls.add(&script);
        calls.controls.sort_by_key(|c| c.platform);
        use codex_core::ways::actions::Locked;
        let got: Vec<_> = calls
            .controls
            .iter()
            .map(|c| calls.activation(c).map(|a| (a.flag, a.locked)))
            .collect();
        assert_eq!(
            got,
            [
                Some((901, Locked::Upper)),
                Some((902, Locked::Lower)),
                // A flag nothing explains: the lift stays as it was.
                None,
                Some((904, Locked::Upper)),
                Some((16000850, Locked::Both)),
            ]
        );
    }
}
