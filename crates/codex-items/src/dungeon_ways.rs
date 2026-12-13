//! Ways inside the small dungeons that their navmeshes and layouts do not
//! hold, listed by hand (stage 47): a lowered pipe, a raising statue, a
//! trap chest's warp, stairs that collapse under the player, a drop too
//! deep or too far out for the plan's own drops, a seam between two
//! meshes. The dungeon plans (`codex_map::floorplan`) draw them as ways
//! between floors and follow them in their check of the ground no way
//! leads to; the walking paths join their ends like the other ways on
//! foot ([`crate::links::STEPS`]).
//!
//! Each entry says what backs it ([`Basis`]): the game's own files (the
//! navmesh's two pieces, an asset at the spot, the block's event) or only
//! a public guide's description of the route. The ends are map pixels and
//! heights on the dungeon's map, each on the ground of the piece it
//! joins (taken from a plan built from the game files).

use codex_core::coords::MapName;
use codex_map::pathgraph::Join;

/// What an entry is based on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// The game's files show it: the navmesh, an asset or an event there.
    Files,
    /// Only a public guide's description of the route backs it.
    Guide,
}

/// A way inside a small dungeon, listed by hand.
#[derive(Clone, Copy, Debug)]
pub struct DungeonWay {
    /// The dungeon's short block name (`m41_00`).
    pub dungeon: &'static str,
    /// As the plans draw it: `stairs` (walked both ways), `drop` (one
    /// way), `lift`, `ladder`, `warp` (either: a pair of trap chests send
    /// the player to each other).
    pub kind: &'static str,
    /// Map pixel x, y and height of both ends.
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub two_way: bool,
    /// What the player uses there, as the plan's page names it (empty for
    /// a plain way on foot).
    pub via: &'static str,
    pub basis: Basis,
    /// Why, in one line: what in the files (or the guide) shows the way.
    pub why: &'static str,
}

impl DungeonWay {
    /// The dungeon's map: the Realm of Shadow's dungeons (areas 40 to 43)
    /// lie on the DLC's map, the others on the overworld's.
    pub fn map(&self) -> MapName {
        match self.dungeon.get(1..3).and_then(|a| a.parse::<u8>().ok()) {
            Some(40..=43) => MapName::Dlc,
            _ => MapName::Overworld,
        }
    }

    /// As a way of the walking graphs and the plans.
    pub fn join(&self) -> Join {
        Join {
            map: self.map(),
            from: self.from,
            to: self.to,
            two_way: self.two_way,
            kind: self.kind,
            via: self.via,
        }
    }
}

use Basis::{Files, Guide};

/// The ways, by dungeon.
pub const WAYS: &[DungeonWay] = &[
    // --- m30_00 Tombsward Catacombs ---
    DungeonWay {
        dungeon: "m30_00",
        kind: "lift",
        from: [3948.3, 8099.9, 46.2],
        to: [3948.3, 8099.9, 51.0],
        two_way: true,
        via: "ride the fire statue up",
        basis: Files,
        why: "the fire-breathing statue AEG027_155 (30001500) stands under the upper level's \
              floor, 4.8 m below it; shared event 90005680 raises (animation 20) and lowers \
              it; review B, guides: ride the lowered statue up",
    },
    // --- m30_01 Impaler's Catacombs ---
    DungeonWay {
        dungeon: "m30_01",
        kind: "lift",
        from: [4470.5, 7910.8, 16.2],
        to: [4482.0, 7906.5, 31.5],
        two_way: true,
        via: "ride the rising floor",
        basis: Files,
        why: "the rising floor AEG027_004 (30011500) has its stops marked by regions 30012500 \
              to 30012502 (20.8, 31.4, 34.4 m); the Grave Violet's ledge is at 31.5 m beside \
              it (navmesh); stage 50d, guides: run across the raising floor to the pocket",
    },
    // --- m30_05 Black Knife Catacombs ---
    DungeonWay {
        dungeon: "m30_05",
        kind: "lift",
        from: [2786.4, 4152.0, 406.5],
        to: [2786.4, 4158.8, 411.5],
        two_way: true,
        via: "ride the guillotine blade",
        basis: Files,
        why: "three guillotine blades (AEG027_013, 30051500/02/04, each run by shared event \
              90005675) hang over the trap room beside the upper corridor's end, 5 m up; \
              review B, guides: ride the blade up to the upper wing",
    },
    // --- m30_07 Wyndham Catacombs ---
    DungeonWay {
        dungeon: "m30_07",
        kind: "lift",
        from: [2584.0, 3123.2, 776.0],
        to: [2584.8, 3121.2, 780.8],
        two_way: true,
        via: "ride the rising floor",
        basis: Files,
        why: "the rising floor AEG027_004 (30071510) has its stops marked by regions 30072510 \
              to 30072512 (775.8, 780.9, 783.6 m); the Grave Violet's alcove is at 780.8 m at \
              its edge (navmesh); stage 50d, guides: step off into the alcove as it rises",
    },
    // --- m30_08 Sainted Hero's Grave ---
    DungeonWay {
        dungeon: "m30_08",
        kind: "lift",
        from: [3379.0, 3216.0, 762.1],
        to: [3371.5, 3219.5, 767.0],
        two_way: true,
        via: "ride the guillotine blade",
        basis: Files,
        why: "three guillotine blades (AEG027_013, 30081500 to 30081502, shared event \
              90005675) hang at 774 m over the hall, beside the landing's edge 5 m up \
              (navmesh); review B, guides: ride the blade up to the higher landing",
    },
    // --- m30_09 Gelmir Hero's Grave ---
    DungeonWay {
        dungeon: "m30_09",
        kind: "stairs",
        from: [2356.0, 2973.0, 704.2],
        to: [2346.5, 2969.2, 703.0],
        two_way: true,
        via: "",
        basis: Files,
        why: "two meshes 2.8 m apart at the same height (navmesh): the main slope and the lava \
              corridor to the Ringed Finger; review B, guides: down the lava corridor from the \
              main slope (stage 50d: the ends on the two meshes' nodes, both had snapped to the \
              corridor's)",
    },
    // --- m30_10 Auriza Hero's Grave ---
    DungeonWay {
        dungeon: "m30_10",
        kind: "drop",
        from: [4367.5, 3251.5, 776.5],
        to: [4367.5, 3243.8, 756.2],
        two_way: false,
        via: "drop onto the planks",
        basis: Guide,
        why: "the long plank's ground lies 20.3 m under the chariot crossroads' ledge \
              (navmesh), the short plank between them has none; stage 50d, guides (Fextralife, \
              Auriza Hero's Grave): drop down the first short plank, then onto the lower longer one",
    },
    // --- m30_13 Auriza Side Tomb ---
    DungeonWay {
        dungeon: "m30_13",
        kind: "warp",
        from: [4559.8, 3094.5, 949.7],
        to: [4580.8, 3136.0, 949.6],
        two_way: true,
        via: "open the trap chest",
        basis: Files,
        why: "the trap chests at the marks 30131200 and 30131201 (AEG099_290) send the player \
              to each other: event 30132200 warps to the partner's mark (2004:74); review B, \
              guides: the chests are the only route",
    },
    DungeonWay {
        dungeon: "m30_13",
        kind: "warp",
        from: [4465.8, 3121.1, 936.6],
        to: [4498.8, 3165.2, 934.9],
        two_way: true,
        via: "open the trap chest",
        basis: Files,
        why: "the trap chests at the marks 30131202 and 30131203 (AEG099_290) send the player \
              to each other: event 30132200 warps to the partner's mark (2004:74); review B, \
              guides: the chests are the only route",
    },
    DungeonWay {
        dungeon: "m30_13",
        kind: "warp",
        from: [4467.7, 3161.1, 930.6],
        to: [4479.7, 3150.6, 925.8],
        two_way: true,
        via: "open the trap chest",
        basis: Files,
        why: "the trap chests at the marks 30131204 and 30131205 (AEG099_290) send the player \
              to each other: event 30132200 warps to the partner's mark (2004:74); review B, \
              guides: the chests are the only route",
    },
    DungeonWay {
        dungeon: "m30_13",
        kind: "warp",
        from: [4477.4, 3168.5, 921.6],
        to: [4522.2, 3137.3, 919.9],
        two_way: true,
        via: "open the trap chest",
        basis: Files,
        why: "the trap chests at the marks 30131206 and 30131207 (AEG099_290) send the player \
              to each other: event 30132200 warps to the partner's mark (2004:74); review B, \
              guides: the chests are the only route",
    },
    DungeonWay {
        dungeon: "m30_13",
        kind: "warp",
        from: [4520.6, 3167.2, 915.5],
        to: [4483.7, 3121.4, 940.8],
        two_way: true,
        via: "open the trap chest",
        basis: Files,
        why: "the trap chests at the marks 30131208 and 30131209 (AEG099_290) send the player \
              to each other: event 30132200 warps to the partner's mark (2004:74); review B, \
              guides: the chests are the only route",
    },
    DungeonWay {
        dungeon: "m30_13",
        kind: "warp",
        from: [4520.4, 3114.2, 959.6],
        to: [4451.1, 3073.6, 934.6],
        two_way: true,
        via: "open the trap chest",
        basis: Files,
        why: "the trap chests at the marks 30131220 and 30131221 (AEG099_290) send the player \
              to each other: event 30132200 warps to the partner's mark (2004:74); review B, \
              guides: the chests are the only route",
    },
    // --- m30_16 War-Dead Catacombs ---
    DungeonWay {
        dungeon: "m30_16",
        kind: "stairs",
        from: [6277.5, 6088.0, -10.0],
        to: [6273.5, 6089.5, -9.8],
        two_way: true,
        via: "through the window",
        basis: Files,
        why: "the balcony's mesh ends 0.7 m from the room's at the same height (navmesh); \
              review B, guides: jump through a window onto the balcony",
    },
    // --- m30_19 Consecrated Snowfield Catacombs ---
    DungeonWay {
        dungeon: "m30_19",
        kind: "lift",
        from: [5758.0, 2636.0, 1384.8],
        to: [5758.0, 2636.0, 1395.0],
        two_way: true,
        via: "ride the frost statue up",
        basis: Files,
        why: "the frost-breathing statue AEG027_215 (30191500) stands under the top level's \
              ledge, 10 m below it; event 30192500 and shared 90005680 raise and lower it; \
              review B, guides: ride the pillar to the top level",
    },
    DungeonWay {
        dungeon: "m30_19",
        kind: "lift",
        from: [5747.2, 2583.3, 1380.0],
        to: [5747.2, 2583.3, 1384.8],
        two_way: true,
        via: "ride the frost statue up",
        basis: Files,
        why: "the frost-breathing statue AEG027_156 (30191505) stands under the ledge with the \
              Rejuvenating Boluses, 4.8 m below it (shared event 90005680); review B, guides: \
              ride the pillar to the Boluses' ledge",
    },
    // --- m31_00 Murkwater Cave ---
    DungeonWay {
        dungeon: "m31_00",
        kind: "stairs",
        from: [4010.0, 6983.1, 53.1],
        to: [4007.7, 6979.5, 54.4],
        two_way: true,
        via: "through the mist",
        basis: Guide,
        why: "the back room where Patches waits lies 4.3 m from the cave's floor and 1.3 m up, \
              with no navmesh between (navmesh; its only edges lead down to the water); \
              guides: turn right at the fork and walk through the mist to the back room",
    },
    // --- m31_04 Stillwater Cave ---
    DungeonWay {
        dungeon: "m31_04",
        kind: "stairs",
        from: [2935.1, 6388.5, 218.9],
        to: [2937.9, 6389.8, 219.0],
        two_way: true,
        via: "",
        basis: Files,
        why: "two meshes 3.1 m apart at the same height (navmesh): the cave's west passage and \
              its rooms (items, the Sage set)",
    },
    // --- m31_07 Seethewater Cave ---
    DungeonWay {
        dungeon: "m31_07",
        kind: "drop",
        from: [2381.3, 2741.9, 782.5],
        to: [2381.5, 2742.6, 765.2],
        two_way: false,
        via: "drop off the ledge",
        basis: Files,
        why: "the way in's corridor ends 17 m right over the cave's first hall (navmesh, 0.7 m \
              across); guides: drop down the ledge after the grace",
    },
    DungeonWay {
        dungeon: "m31_07",
        kind: "stairs",
        from: [2306.5, 2767.8, 769.5],
        to: [2311.0, 2765.5, 771.5],
        two_way: true,
        via: "",
        basis: Files,
        why: "the poison hall's mesh and the ledges with the Mushroom Head and the Golden Rune \
              end 5.1 m apart and 2 m in height at the rock archway AEG020_005 (navmesh, layout); \
              stage 50d, guides (Fextralife, Seethewater Cave): the loot on the cliff, the side room",
    },
    // --- m31_11 Sellia Hideaway ---
    // (Stage 50e: the stairs 0.9 m apart, 1.2 m up, to the Somber
    // Smithing Stone [4] are gone: both their ends found the one node,
    // 7947, which the step rule of stage 50b already joins to the floors
    // above and below.)
    DungeonWay {
        dungeon: "m31_11",
        kind: "drop",
        from: [5794.3, 6391.6, 173.5],
        to: [5792.3, 6390.5, 171.3],
        two_way: false,
        via: "",
        basis: Files,
        why: "a 2.2 m step down 2.3 m across between two meshes (navmesh): the Glowstones' \
              passage",
    },
    // --- m31_17 Highroad Cave ---
    DungeonWay {
        dungeon: "m31_17",
        kind: "drop",
        from: [4009.4, 6408.1, 88.7],
        to: [4009.4, 6407.7, 71.1],
        two_way: false,
        via: "drop to the ledge below",
        basis: Files,
        why: "the way in's corridor ends 17.5 m right over the first ledge (navmesh, 0.4 m \
              across); review A, guides: drop from platform to platform",
    },
    // --- m31_20 Abandoned Cave ---
    DungeonWay {
        dungeon: "m31_20",
        kind: "stairs",
        from: [5386.5, 6452.0, 88.9],
        to: [5385.0, 6454.0, 90.5],
        two_way: true,
        via: "",
        basis: Files,
        why: "the ledge with the Venomous Fang lies 2 m across and 1 to 1.6 m up from the \
              cave's floor (navmesh)",
    },
    // --- m32_07 Gael Tunnel ---
    DungeonWay {
        dungeon: "m32_07",
        kind: "drop",
        from: [4795.5, 6433.8, 130.8],
        to: [4804.0, 6434.8, 122.2],
        two_way: false,
        via: "drop to the next ledge round the pit",
        basis: Guide,
        why: "the shaft below the mouth has no lift or ladder; its ledges (navmesh: 142.8, 135, \
              130.8 m on the south and west, 122.2 and 114.5 m on the east, the grace's floor \
              at 107 m) are joined only one way down, and the 122.2 m ledge has no way in at \
              all; the guides: no lift, platform down the ledges round the pit clockwise; the \
              Somber Smithing Stone [2] room by the second ledge (the 130.8 m one) is reached \
              today",
    },
    // --- m32_11 Yelough Anix Tunnel ---
    DungeonWay {
        dungeon: "m32_11",
        kind: "drop",
        from: [5094.1, 2380.6, 1209.7],
        to: [5093.1, 2384.2, 1207.6],
        two_way: false,
        via: "",
        basis: Files,
        why: "the top of the ladders AEG027_008/009 (32111584/32111582, registered by the \
              block's event) lies 2 m below the tunnel floor, 1.8 m across (navmesh); the \
              ladders go on down to the Explosive Stones' room",
    },
    DungeonWay {
        dungeon: "m32_11",
        kind: "stairs",
        from: [5039.4, 2399.2, 1214.6],
        to: [5042.6, 2393.1, 1214.8],
        two_way: true,
        via: "off the frozen lift",
        basis: Files,
        why: "the frozen lift's car (a 5 by 4 m piece of navmesh at 1214.6 m in the shaft of \
              the levers AEG027_080 at 1231 and 1195 m) lies 0.5 m from the passage to Astel's \
              cavern; guides: the frozen lift past the grace",
    },
    // --- m35_00 Subterranean Shunning-Grounds ---
    DungeonWay {
        dungeon: "m35_00",
        kind: "drop",
        from: [4394.9, 3568.2, 998.0],
        to: [4400.4, 3563.0, 989.0],
        two_way: false,
        via: "",
        basis: Files,
        why: "the walkway's edge lies 9 m over the ledge with the Golden Rune [10], 7.5 m out \
              (navmesh): a drop the plan's own drops (to 7 m out) miss",
    },
    DungeonWay {
        dungeon: "m35_00",
        kind: "drop",
        from: [4618.3, 3397.1, 704.0],
        to: [4618.1, 3397.2, 679.0],
        two_way: false,
        via: "the floor breaks, then a fall",
        basis: Files,
        why: "event 35002506 breaks the floor AEG027_050 (35001506, 704 m) when the player \
              steps into region 35002506 on it; region 35002507 at the bottom (678 m) runs \
              the shared events 90005690/90005691 (the landing of a long fall); guides: from \
              the Cathedral of the Forsaken drop to the floor below, it breaks, the \
              Frenzied Flame Proscription is at the bottom",
    },
    // --- m40_00 Fog Rift Catacombs ---
    DungeonWay {
        dungeon: "m40_00",
        kind: "lift",
        from: [4780.0, 4676.0, 198.9],
        to: [4766.5, 4676.0, 224.0],
        two_way: true,
        via: "ride the spiked ceiling up",
        basis: Guide,
        why: "the spiked ceiling AEG449_022 (40001610, event 40002600) comes down onto the \
              floor and rises again; the walkway with the Knot Resin lies at its edge, 10 m \
              from its centre, at the height it stops; guides: jump on the lowered ceiling and \
              ride it up to the walkway with the Knot Resin",
    },
    DungeonWay {
        dungeon: "m40_00",
        kind: "lift",
        from: [4780.0, 4676.0, 198.9],
        to: [4780.0, 4688.0, 224.2],
        two_way: true,
        via: "ride the spiked ceiling up",
        basis: Guide,
        why: "the spiked ceiling AEG449_022 (40001610, event 40002600) comes down onto the \
              floor and rises again; the hall with the Great Ghost Glovewort lies at its edge, \
              10 m from its centre, at the height it stops; guides: ride the ceiling up",
    },
    DungeonWay {
        dungeon: "m40_00",
        kind: "lift",
        from: [4868.0, 4736.0, 218.8],
        to: [4880.0, 4736.0, 243.9],
        two_way: true,
        via: "ride the spiked ceiling up",
        basis: Guide,
        why: "the spiked ceiling AEG449_022 (40001600, event 40002600) comes down onto the \
              floor and rises again; the ledge over the Glovewort hall lies at its edge, 10 m \
              from its centre, at the height it stops; guides: on top of the second spike \
              trap, then the passage to the Great Ghost Glovewort",
    },
    DungeonWay {
        dungeon: "m40_00",
        kind: "lift",
        from: [4688.0, 4772.0, 148.9],
        to: [4688.0, 4784.0, 174.0],
        two_way: true,
        via: "ride the spiked ceiling up",
        basis: Guide,
        why: "the spiked ceiling AEG449_022 (40001622, event 40002600) comes down onto the \
              floor and rises again; the platform with the Blinkbolt chest lies at its edge, \
              10 m from its centre, at the height it stops; guides: ride the spike trap up, \
              get off where it stops, the chest with Ash of War: Blinkbolt",
    },
    DungeonWay {
        dungeon: "m40_00",
        kind: "lift",
        from: [4688.0, 4752.0, 148.8],
        to: [4700.0, 4747.0, 174.0],
        two_way: true,
        via: "ride the spiked ceiling up",
        basis: Files,
        why: "the spiked ceiling AEG449_022 (40001620, event 40002600) is the same block as \
              the Blinkbolt one beside it (40001622) at the same height; the sword altar's \
              ledge lies at its edge, 11 m from its centre, at 174 m",
    },
    // --- m40_01 Scorpion River Catacombs ---
    DungeonWay {
        dungeon: "m40_01",
        kind: "lift",
        from: [4264.7, 4707.3, 224.9],
        to: [4271.5, 4697.5, 250.0],
        two_way: true,
        via: "ride the spiked ceiling up",
        basis: Files,
        why: "the spiked ceiling AEG449_022 (40011500) hangs at 247 m over the hall (225 m), \
              the same trap the guides ride in Fog Rift Catacombs; the ledge with the Ghost \
              Glovewort [9] lies at its edge, 10.4 m from its centre, at 250 m",
    },
    DungeonWay {
        dungeon: "m40_01",
        kind: "lift",
        from: [4311.0, 4694.3, 224.8],
        to: [4302.5, 4686.0, 250.0],
        two_way: true,
        via: "ride the spiked ceiling up",
        basis: Files,
        why: "the spiked ceiling AEG449_022 (40011501) hangs at 247 m over the hall (225 m), \
              the same trap the guides ride in Fog Rift Catacombs; the ledge with the Imp Head \
              (Lion) lies at its edge, 10.4 m from its centre, at 250 m",
    },
    DungeonWay {
        dungeon: "m40_01",
        kind: "stairs",
        from: [4325.3, 4661.4, 232.5],
        to: [4336.6, 4670.4, 235.0],
        two_way: true,
        via: "across the bridge",
        basis: Guide,
        why: "the hall and the corridor to the lift down (levers AEG447_054) lie 14 m apart at \
              the same height with no navmesh between; guides: cross the bridge, turn right \
              and take the lift down to the boss",
    },
    DungeonWay {
        dungeon: "m40_01",
        kind: "lift",
        from: [4363.0, 4818.5, 185.0],
        to: [4363.0, 4818.5, 155.0],
        two_way: true,
        via: "the lift down",
        basis: Files,
        why: "the shared lift events 90005500/90005501 (event 40012510) move the lift \
              AEG447_053 (40011515) between region 40012516 (184 m) and region 40012517 \
              (154 m), with the levers 40011516 and 40011517 at both stops; the guides' lift \
              down to the Death Knight",
    },
    // --- m40_02 Darklight Catacombs ---
    DungeonWay {
        dungeon: "m40_02",
        kind: "drop",
        from: [6180.5, 5290.5, -340.0],
        to: [6182.0, 5301.0, -344.9],
        two_way: false,
        via: "lower the imp's platform, then drop",
        basis: Files,
        why: "the platform AEG449_025 (40021460) between the hall (-340 m) and the bridge to \
              the Bigmouth Imp Ashes (-345 m) is lowered by event 40022461 (animation 1); \
              guides: lower the platform the giant imp stands on, drop onto the small bridge, \
              the chest is ahead",
    },
    // --- m41_00 Belurat Gaol ---
    DungeonWay {
        dungeon: "m41_00",
        kind: "stairs",
        from: [4251.6, 5365.1, 102.1],
        to: [4252.6, 5366.4, 102.0],
        two_way: true,
        via: "",
        basis: Files,
        why: "two meshes 1.6 m apart at the same height (navmesh): the hall before the \
              collapsing stairs",
    },
    DungeonWay {
        dungeon: "m41_00",
        kind: "stairs",
        from: [4207.9, 5319.9, 110.8],
        to: [4205.8, 5322.0, 110.7],
        two_way: true,
        via: "",
        basis: Files,
        why: "two meshes 3 m apart at the same height (navmesh): the cells' west hall",
    },
    DungeonWay {
        dungeon: "m41_00",
        kind: "drop",
        from: [4246.0, 5372.0, 102.0],
        to: [4281.4, 5397.4, 79.4],
        two_way: false,
        via: "the stairs collapse, then a jump down",
        basis: Files,
        why: "event 41002610 plays the collapse of the stairs (asset AEG449_014, 41001610) \
              when the player steps into region 41002610 at their foot; guides: the stairs \
              break, then jump down to the boss's fog gate",
    },
    DungeonWay {
        dungeon: "m41_00",
        kind: "drop",
        from: [4361.2, 5274.2, 181.8],
        to: [4365.8, 5273.8, 173.0],
        two_way: false,
        via: "jump to the hanging pot",
        basis: Guide,
        why: "below the walkway's end (181.8 m) small pieces of navmesh stand free over the \
              hall at 173, 170 and 162 m, joined one way down to each other; the first lies \
              4.6 m out and 8.8 m down (navmesh); guides: jump to the hanging pot, then to \
              the pillars, then fall",
    },
    DungeonWay {
        dungeon: "m41_00",
        kind: "drop",
        from: [4372.0, 5278.2, 162.2],
        to: [4368.5, 5278.8, 148.5],
        two_way: false,
        via: "fall from the pillar",
        basis: Guide,
        why: "the last of those pieces (162.2 m) lies 3.6 m across and 13.7 m over a spot of \
              the hall's floor that no way leads into, only out of (navmesh): a landing; \
              guides: jump to the hanging pot, then to the pillars, then fall",
    },
    DungeonWay {
        dungeon: "m41_00",
        kind: "drop",
        from: [4240.2, 5291.2, 135.5],
        to: [4241.5, 5290.5, 110.2],
        two_way: false,
        via: "jump down by the hanging pots",
        basis: Guide,
        why: "the ledge at 135.5 m lies 25 m over the floor before Onze's fog gate (navmesh, \
              1.5 m across); event 41000500 acts on the asset AEG449_021 (41001501) when the \
              player steps into region 41002501 at the ledge, and region 41002600 at the \
              bottom runs the shared events 90005690/90005691 (the landing of a long fall); \
              guides: jump to the hanging pot, then to the pillars, then fall to the boss",
    },
    // --- m41_01 Bonny Gaol ---
    DungeonWay {
        dungeon: "m41_01",
        kind: "drop",
        from: [5653.0, 5504.5, 233.8],
        to: [5653.2, 5505.2, 212.0],
        two_way: false,
        via: "the stairs collapse",
        basis: Files,
        why: "event 41012612 plays the collapse of the stairs (AEG449_014, 41011602, with \
              AEG449_024, 41011603) when the player steps into region 41012602 at their top \
              (232 m), down to region 41012603 at Curseblade Labirith's floor (211 m): the \
              same assets and event as Belurat Gaol's collapsing stairs",
    },
    // --- m42_00 Ruined Forge Lava Intake ---
    DungeonWay {
        dungeon: "m42_00",
        kind: "stairs",
        from: [5096.0, 5787.0, 220.8],
        to: [5106.0, 5779.0, 227.0],
        two_way: true,
        via: "up the lowered pipe",
        basis: Files,
        why: "the great pipe is a strip of navmesh rising from the lava hall (223 m) to the \
              altar (273 m); its pivot AEG449_001 (42001630) is lowered by event 42002630, \
              which the lever AEG449_011 (42001631) beside it starts; review C, guides: lower \
              the pipe with the lever and cross on it",
    },
    DungeonWay {
        dungeon: "m42_00",
        kind: "ladder",
        from: [5106.1, 5799.6, 221.0],
        to: [5106.1, 5799.6, 236.1],
        two_way: true,
        via: "",
        basis: Files,
        why: "the ladder AEG449_003 (42001582, registered by the block's event) stands on the \
              hall's floor (221 m) right under the ledge with the Glass Shard (236 m); the \
              plan's own rule joins it only to the nearer ground at 231 m",
    },
    DungeonWay {
        dungeon: "m42_00",
        kind: "stairs",
        from: [5162.0, 5725.5, 272.1],
        to: [5166.5, 5728.5, 271.0],
        two_way: true,
        via: "off the pipe onto the altar",
        basis: Files,
        why: "the lowered pipe's top end meets the altar's floor 1.3 m across and 1.3 m down \
              (navmesh): the altar with the Anvil Hammer",
    },
    // --- m42_02 Ruined Forge of Starfall Past ---
    DungeonWay {
        dungeon: "m42_02",
        kind: "lift",
        from: [5384.5, 5342.0, 334.5],
        to: [5388.0, 5335.0, 339.0],
        two_way: true,
        via: "ride the iron door up",
        basis: Guide,
        why: "the lever 42021601 raises the iron doors 42021600 and 42021605 (event 42022600, \
              AEG449_011); the platform with the greatsword's room lies 4.5 m over the door's \
              floor (navmesh); stage 50d, guides (Fextralife, Ruined Forge of Starfall Past): \
              pull the lever, jump on the iron door, ride it up, go to the platform on the right",
    },
    // --- m42_03 Taylew's Ruined Forge ---
    DungeonWay {
        dungeon: "m42_03",
        kind: "stairs",
        from: [5284.3, 4316.5, 295.6],
        to: [5363.8, 4350.6, 345.5],
        two_way: true,
        via: "up the tilting bridge",
        basis: Files,
        why: "the 87 m bridge pivots on AEG449_017 (42031630) in the hall's middle; its \
              navmesh holds both poses, each with one end on the hall (297 m) and the other up \
              at 347 m, the east one 0.2 m from the landing; the levers 42031631/42031632 tilt \
              it (events 42032631/42032632)",
    },
    DungeonWay {
        dungeon: "m42_03",
        kind: "stairs",
        from: [5364.0, 4350.7, 295.6],
        to: [5282.6, 4321.1, 347.3],
        two_way: true,
        via: "up the tilting bridge",
        basis: Files,
        why: "the same bridge in its other pose: the east end on the hall, the west end up at \
              347 m over the altar's ledges (navmesh of both poses; levers 42031631/42031632, \
              events 42032631/42032632)",
    },
    DungeonWay {
        dungeon: "m42_03",
        kind: "drop",
        from: [5282.6, 4321.1, 347.3],
        to: [5282.5, 4325.8, 338.5],
        two_way: false,
        via: "drop off the bridge's end",
        basis: Guide,
        why: "the raised bridge's west end lies 4.7 m across and 8.8 m over the ledge with the \
              ladder 42031582 to the altar (navmesh); guides: run to the far end of the raised \
              section, drop to the platform on the left, climb the ladder to the altar",
    },
    DungeonWay {
        dungeon: "m42_03",
        kind: "drop",
        from: [5365.7, 4346.2, 347.3],
        to: [5365.9, 4341.9, 338.4],
        two_way: false,
        via: "drop off the bridge's end",
        basis: Guide,
        why: "the raised bridge's east end lies 4.2 m across and 8.9 m over the ledge with the \
              Ancient Dragon Smithing Stone (navmesh), the same drop as at the west end; \
              guides: drop off the side after running up the structure",
    },
    // --- m43_00 Rivermouth Cave ---
    DungeonWay {
        dungeon: "m43_00",
        kind: "drop",
        from: [4769.2, 5069.0, 146.5],
        to: [4770.0, 5069.0, 131.2],
        two_way: false,
        via: "drop into the blood pool",
        basis: Guide,
        why: "the ledge lies 15 m over the cavern before the Chief Bloodfiend (navmesh, 0.8 m \
              across); event 43002500 acts on the asset AEG440_151 (43001500) when the player \
              steps into region 43002500 at its edge, the same event as at Belurat Gaol's \
              drop; guides: the Chief Bloodfiend is reached by going down into the pool of blood",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ways_are_sound() {
        for w in WAYS {
            let name = w.dungeon.as_bytes();
            assert!(
                name.len() == 6 && name[0] == b'm' && name[3] == b'_',
                "{}",
                w.dungeon
            );
            assert!(
                ["stairs", "drop", "lift", "ladder", "warp"].contains(&w.kind),
                "{}: {}",
                w.dungeon,
                w.kind
            );
            assert!(w.from != w.to, "{}: ends differ", w.dungeon);
            assert!(!w.why.is_empty(), "{}: a reason", w.dungeon);
            // A drop goes down; a warp either way; stairs, lifts and ladders
            // both ways.
            match w.kind {
                "drop" => assert!(!w.two_way && w.to[2] < w.from[2], "{}", w.why),
                "warp" => {}
                _ => assert!(w.two_way, "{}", w.why),
            }
            if w.basis == Guide {
                assert!(w.why.contains("guide"), "{}", w.why);
            }
        }
    }

    #[test]
    fn the_realm_of_shadows_dungeons_lie_on_its_map() {
        let w = |d| DungeonWay {
            dungeon: d,
            ..WAYS[0]
        };
        assert_eq!(w("m41_00").map(), MapName::Dlc);
        assert_eq!(w("m43_01").map(), MapName::Dlc);
        assert_eq!(w("m31_07").map(), MapName::Overworld);
        assert_eq!(w("m35_00").map(), MapName::Overworld);
        let j = w("m42_00").join();
        assert_eq!((j.map, j.kind), (MapName::Dlc, WAYS[0].kind));
    }
}
