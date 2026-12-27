//! The ways into and through the regions of the Lands Between that the
//! navmeshes and the events' sending gates leave out (stage 23a): the
//! Consecrated Snowfield, Mohgwyn Palace, Crumbling Farum Azula, the
//! Haligtree, Volcano Manor with Mt. Gelmir, the east of the Mountaintops
//! of the Giants, and the broken bridge on the way round Stormveil.
//!
//! All of it is listed by hand, by coordinates only (map pixel x, y and
//! height), found by looking at the graphs built from the game's files:
//! where two pieces of a graph end next to each other on the game's main
//! way, which assets stand there, and what the event scripts do. Two
//! kinds of entry:
//!
//! - [`STEPS`]: short ways on foot inside one map (a ledge, stairs, a
//!   ladder, two meshes that meet at a corner). They become edges of the
//!   graph, like `links::STEPS`.
//! - [`WAYS`]: connections (`codex_core::paths::Link`) the path search
//!   joins the graphs at: a lift, a long stretch no navmesh covers (the
//!   path shows its two ends), a walk through a dungeon without a graph,
//!   and warps the game makes itself (a cutscene, an abduction, an
//!   item). They can name what they need.
//!
//! What a sending gate of these regions needs is in [`NEEDS`], by the
//! entity id of its asset.

use codex_core::coords::MapName;
use codex_core::paths::{Link, LinkEnd, LinkKind};
use codex_core::ways::actions::ROTATING_LIFT;
use codex_core::ways::{Gate, GateKind};
use codex_map::pathgraph::Join;

const fn step(from: [f32; 3], to: [f32; 3], two_way: bool) -> Join {
    Join::plain(MapName::Overworld, from, to, two_way)
}

/// Short ways on foot the overworld's navmesh leaves open.
pub const STEPS: &[Join] = &[
    // --- The way round Stormveil ---
    // The broken bridge's rubble: the navmesh has the last ledge (5.3 m)
    // as a drop only; everything above and below it is walked both ways.
    step([3281.8, 6462.8, 237.5], [3283.2, 6460.0, 242.8], true),
    // --- Nokron and Siofra River ---
    // Down to the Dragonkin Soldier's lake (stage 50d): two drops from the
    // cliffs below the Ancestral Woods, each landing farther out than the
    // drop rule's 2.2 m. The first is 13.3 m down and 7.3 m out; the
    // second, off the lower ledges' foot, is 6.3 m down and 5.6 m out.
    // Nothing else leads to the lake. The guides go the same way: start
    // at the Ancestral Woods grace and climb down to the boss with care
    // (Fextralife, Dragonkin Soldier).
    Join::plain(
        MapName::Underground,
        [5064.0, 6681.5, -225.5],
        [5068.8, 6676.0, -238.8],
        false,
    ),
    Join::plain(
        MapName::Underground,
        [5113.5, 6643.8, -297.5],
        [5117.8, 6640.2, -303.8],
        false,
    ),
    // --- Mountaintops of the Giants ---
    // The frozen lake between the Ancient Snow Valley Ruins and the
    // Freezing Lake: its ice lies in two blocks that touch only at their
    // corner, so no border edge joins them.
    step([6140.0, 2052.0, 1602.0], [6148.0, 2044.0, 1602.0], true),
    // The foot of the great chain to the Fire Giant's field: the ground
    // at the Foot of the Forge and the chain's anchor over it (the chain
    // itself is in `WAYS`).
    step([6249.5, 3040.2, 1819.5], [6246.0, 3042.8, 1829.8], true),
    // --- Mt. Gelmir and Volcano Manor ---
    // The ladder at the head of the Seethewater gorge, up to the road
    // that leads to the manor.
    step([2495.6, 2711.1, 820.4], [2495.0, 2711.5, 833.8], true),
    // The road's upper ledge down to the Ninth Mt. Gelmir Campsite (the
    // way back up is the spiritspring there, read from the layouts:
    // `crate::springs`).
    step([2200.4, 2673.8, 1031.9], [2227.2, 2666.7, 1009.0], false),
    // The manor's prison town and the floor of the Temple of Eiglay over
    // it.
    step([2228.8, 3009.4, 924.7], [2228.8, 3009.5, 942.4], true),
    // Under the manor: the Subterranean Inquisition Chamber's tunnels and
    // the lava before the Abductor Virgins.
    step([2392.9, 3041.1, 861.4], [2418.5, 3059.1, 846.7], true),
    // Out of the Abductor Virgins' hall onto the slope over the
    // Seethewater River.
    step([2471.1, 3092.9, 846.6], [2486.9, 3100.2, 839.8], false),
    // --- Crumbling Farum Azula ---
    // From where the Forge's cutscene sets the player down, off the
    // ledge toward the Crumbling Beast Grave.
    step([5529.9, 2813.9, 1291.9], [5530.75, 2806.75, 1285.25], false),
    // The Crumbling Beast Grave down to its depths.
    step([5393.0, 2814.4, 1266.1], [5393.0, 2814.6, 1263.1], false),
    // The Dragon Temple's hall and the floor above it (to the Dragon
    // Temple Lift).
    step([5243.8, 2555.4, 1198.1], [5243.8, 2555.4, 1215.5], true),
    // --- The Haligtree ---
    // Haligtree Town's roofs and the plaza.
    step([5660.0, 1050.3, 1111.9], [5661.7, 1046.6, 1106.4], true),
    // The plaza's stairs down to Loretta's promenade.
    step([5629.3, 1125.8, 1088.2], [5638.3, 1137.4, 1075.3], true),
    // Elphael: the long ladder between the Prayer Room's walls and the
    // Drainage Channel.
    step([5726.6, 888.5, 853.7], [5730.3, 889.1, 797.2], true),
    // Elphael's inner wall and the landing of the lift to the roots.
    step([5695.3, 756.9, 832.8], [5695.3, 756.9, 839.8], true),
];

/// A connection listed by hand.
pub struct Way {
    pub kind: LinkKind,
    pub from: (MapName, [f32; 3]),
    pub to: (MapName, [f32; 3]),
    pub two_way: bool,
    pub needs: Option<&'static str>,
    pub name: Option<&'static str>,
}

const fn over(kind: LinkKind, from: [f32; 3], to: [f32; 3], two_way: bool) -> Way {
    Way {
        kind,
        from: (MapName::Overworld, from),
        to: (MapName::Overworld, to),
        two_way,
        needs: None,
        name: None,
    }
}

/// A ride on the Academy of Raya Lucaria's waterwheel: it always turns,
/// the same way round, so nothing is called or opened and nothing goes
/// back the same way.
const fn wheel(from: [f32; 3], to: [f32; 3]) -> Way {
    Way {
        name: Some(ROTATING_LIFT),
        ..over(LinkKind::Lift, from, to, false)
    }
}

/// The connections of the regions.
pub const WAYS: &[Way] = &[
    // --- The Consecrated Snowfield ---
    // The Grand Lift of Rold's hidden stop and the Hidden Path to the
    // Haligtree behind it (a dungeon without a graph), out of its door in
    // the Snowfield; back the same way.
    Way {
        needs: Some("the Haligtree Secret Medallion (both halves)"),
        name: Some("the Grand Lift of Rold's hidden stop and the Hidden Path to the Haligtree"),
        ..over(
            LinkKind::Dungeon,
            [5484.0, 2982.9, 1070.5],
            [5399.0, 2811.0, 1339.0],
            true,
        )
    },
    // --- Mohgwyn Palace ---
    // The Pureblood Knight's Medal carries its bearer to the palace from
    // anywhere; it is given at the Rose Church, so the way starts there.
    Way {
        kind: LinkKind::Warp,
        from: (MapName::Overworld, [1831.6, 5360.5, 241.8]),
        to: (MapName::Underground, [5716.6, 6688.8, -250.4]),
        two_way: false,
        needs: Some("the Pureblood Knight's Medal (Varr\u{e9}'s quest)"),
        name: Some("use the Pureblood Knight's Medal"),
    },
    // --- Mountaintops of the Giants ---
    // The great chain from the Foot of the Forge up to the Fire Giant's
    // field: no navmesh for 180 m. (The field's nearest ground is a
    // ledge that only leads out of it: the end is the ground that leads
    // on.)
    over(
        LinkKind::Descent,
        [6415.8, 3105.2, 1865.5],
        [6248.2, 3047.2, 1833.8],
        true,
    ),
    // --- Crumbling Farum Azula ---
    // The Forge of the Giants: the cutscene after the Fire Giant.
    Way {
        needs: Some(
            "the Fire Giant defeated, then Melina (or the Frenzied Flame) at the Forge of the Giants",
        ),
        name: Some("rest at the Forge of the Giants and talk to Melina"),
        ..over(
            LinkKind::Warp,
            [6762.2, 2965.1, 1969.5],
            [5570.1, 2897.7, 1301.6],
            false,
        )
    },
    // The Tempest-Facing Balcony down the ruins to the Dragon Temple.
    over(
        LinkKind::Descent,
        [5224.6, 2697.9, 1251.9],
        [5255.8, 2651.6, 1172.0],
        false,
    ),
    // From the Dragon Temple Lift over the roofs to the Dragon Temple
    // Rooftop.
    over(
        LinkKind::Descent,
        [5318.7, 2509.5, 1215.4],
        [5380.8, 2385.9, 1132.1],
        false,
    ),
    // The lift from the rooftop up to the great bridge.
    over(
        LinkKind::Lift,
        [5397.9, 2390.0, 1152.1],
        [5398.0, 2389.3, 1132.9],
        true,
    ),
    // From the great bridge down the falling ruins to the ledge where
    // the player lies down.
    over(
        LinkKind::Descent,
        [5382.0, 2569.9, 1175.1],
        [5365.0, 2588.0, 1031.3],
        false,
    ),
    // Lying down there: to Dragonlord Placidusax.
    Way {
        name: Some("lie down at the ledge's end"),
        ..over(
            LinkKind::Warp,
            [5365.0, 2588.0, 1031.3],
            [5215.9, 2698.2, 2227.3],
            false,
        )
    },
    // --- The Haligtree ---
    // From the canopy along the branches down to Haligtree Town.
    over(
        LinkKind::Descent,
        [5651.6, 1303.1, 1243.5],
        [5696.9, 1154.3, 1130.4],
        true,
    ),
    // The lift behind Loretta's promenade down into Elphael.
    over(
        LinkKind::Lift,
        [5778.2, 1010.6, 1036.8],
        [5778.4, 1010.8, 987.3],
        true,
    ),
    // The lift from Elphael's inner wall down to the Haligtree's roots.
    over(
        LinkKind::Lift,
        [5692.5, 754.7, 833.1],
        [5692.5, 754.0, 739.7],
        true,
    ),
    // The Drainage Channel's end, down to the roots.
    over(
        LinkKind::Descent,
        [5767.4, 809.0, 773.0],
        [5767.6, 809.0, 750.8],
        false,
    ),
    // --- The Academy of Raya Lucaria ---
    // The waterwheel behind the Church of the Cuckoo (AEG257_001_0500, the
    // academy's only one of that model, no entity id: no script runs it,
    // it turns on its own). Its platforms go round: up on the east side,
    // down on the west side, 18.6 m to either side of its middle at
    // 1905, 4950. So each ride goes one way only.
    // Up (ridden in the game: on at the hall past the graveyard, off at
    // the north edge of the Schoolhouse Classroom's floor), from the
    // wheel's floor (265 m: the Abductor Virgin, the Longtail Cat
    // Talisman) and past the hall (370 m).
    wheel([1927.2, 4958.8, 370.2], [1925.8, 4955.5, 398.0]),
    wheel([1923.5, 4949.0, 266.0], [1927.2, 4958.8, 370.2]),
    wheel([1923.5, 4949.0, 266.0], [1925.8, 4955.5, 398.0]),
    // Down: from the west end of the same floor (401 m), past a ledge of
    // rock on the north side (321 m: the Avionette Soldier Ashes), to the
    // wheel's floor. Nothing stands at 370 m on that side. The guides go
    // the same way (Fextralife's walkthrough: back where the lift was
    // left, turn left, and at the end take the lift going down; off early
    // where the ground sticks out).
    wheel([1884.8, 4958.0, 401.0], [1887.2, 4945.2, 321.0]),
    wheel([1884.8, 4958.0, 401.0], [1886.5, 4950.0, 265.0]),
    // From the ledge on down.
    wheel([1887.2, 4945.2, 321.0], [1886.5, 4950.0, 265.0]),
    // --- The Subterranean Shunning-Grounds and Deeproot Depths ---
    // From the Frenzied Flame Proscription (the Shunning-Grounds' bottom,
    // on the land's map) through two hidden walls to the Root-Facing
    // Cliffs above Deeproot (stage 50d). The two blocks' ground lies 9 m
    // apart there (679 m and 670.5 m), on two maps; nothing else leads to
    // the cliffs and the climb below them, which leads only down. The
    // guides know the same way: a roll at the south-east wall opens a
    // hidden passage with a chest in it, and a second roll, behind that
    // chest, opens another to the Root-Facing Cliffs grace (Fextralife,
    // Deeproot Depths).
    Way {
        kind: LinkKind::Descent,
        from: (MapName::Overworld, [4640.8, 3425.2, 679.0]),
        to: (MapName::Underground, [4639.0, 3434.2, 670.5]),
        two_way: true,
        needs: None,
        name: Some("the hidden walls behind the Frenzied Flame Proscription's chest"),
    },
    // Rennala's second phase (stage 50c): when the first ends in the
    // Grand Library, the game plays a cutscene and moves the player to
    // the full moon's arena under the academy (m14_00's event 14002811:
    // cutscene 14000010, then `2002:11` to regions 14002803 / 14002806,
    // 993 m below the library, a place no walk reaches).
    Way {
        name: Some("end Rennala's first phase: the game carries you to her second"),
        ..over(
            LinkKind::Warp,
            [1869.5, 4829.2, 464.8],
            [1858.8, 4829.0, -528.2],
            false,
        )
    },
    // And back once she falls (event 14002800: `2003:14` to region
    // 14003900 in the library).
    Way {
        name: Some("Rennala defeated: the game carries you back to the Grand Library"),
        ..over(
            LinkKind::Warp,
            [1858.8, 4829.0, -528.2],
            [1869.5, 4829.2, 464.8],
            false,
        )
    },
    // --- The Divine Tower of East Altus ---
    // The Fell Twins (stage 50c): on the bridge to the tower the game
    // moves the player into their arena (m34_14's event 34142870: in
    // region 34142870, `2004:74` moves the player to region 34142851,
    // 400 m below the bridge), and sets them down at the tower's end of
    // it once the twins fall (event 34142865: `2003:14` to region
    // 34142852).
    Way {
        name: Some(
            "cross the bridge to the Divine Tower: the Fell Twins pull you into their arena",
        ),
        ..over(
            LinkKind::Warp,
            [4987.2, 3601.8, 1111.8],
            [5034.8, 3684.5, 712.0],
            false,
        )
    },
    Way {
        name: Some(
            "the Fell Twins defeated: the game sets you down at the tower's end of the bridge",
        ),
        ..over(
            LinkKind::Warp,
            [5034.8, 3684.5, 712.0],
            [5087.0, 3771.2, 1111.8],
            false,
        )
    },
    // --- The Carian Study Hall ---
    // The inverted hall (stage 50c): with the Carian Inverted Statue
    // placed at its altar (m34_11's event 34112150: the action at asset
    // 34111150 with item 8111 sets flag 370 and plays cutscene 34110000)
    // the hall turns over, and the player drops from platform to
    // platform to its foot; the navmesh holds the platforms as pieces
    // with nothing between them. At the foot the game carries the player
    // up to the Liurnia Tower Bridge (event 34112151, already a link).
    Way {
        needs: Some("the Carian Inverted Statue, placed at the Study Hall's altar"),
        name: Some("place the Inverted Statue and drop down the turned hall"),
        ..over(
            LinkKind::Descent,
            [2910.0, 5148.5, 242.5],
            [2945.8, 5204.8, 86.8],
            false,
        )
    },
    // --- Mt. Gelmir and Volcano Manor ---
    // The Abductor Virgin under Raya Lucaria's waterwheel: caught by it,
    // the player wakes in the Subterranean Inquisition Chamber. (Stage
    // 50c: the way starts where the layout puts it, m14_00's c4470_9001,
    // entity 14000294; no event script makes the warp, it is the enemy's
    // own grab.)
    Way {
        needs: Some("to be caught by the Abductor Virgin under Raya Lucaria's waterwheel"),
        name: Some("let the Abductor Virgin catch you"),
        ..over(
            LinkKind::Warp,
            [1912.4, 4952.7, 264.8],
            [2351.0, 2983.0, 872.0],
            false,
        )
    },
];

/// What the regions' sending gates ask for, by the entity id of the
/// asset the player uses.
pub const NEEDS: &[(u32, &str)] = &[
    // Ordina's gate to the Haligtree.
    (
        1048571500,
        "Ordina's seal broken (the four flames lit in its evergaol)",
    ),
];

/// [`WAYS`] as connections.
pub fn links() -> Vec<Link> {
    WAYS.iter()
        .map(|w| Link {
            kind: w.kind,
            from: LinkEnd {
                map: w.from.0,
                at: w.from.1,
            },
            to: LinkEnd {
                map: w.to.0,
                at: w.to.1,
            },
            two_way: w.two_way,
            gate: (w.name == Some(ROTATING_LIFT)).then(|| Gate {
                free: true,
                hand: true,
                ..Gate::transition(GateKind::Lift, 0, w.from.1, ROTATING_LIFT.into())
            }),
            needs: w.needs.map(str::to_string),
            entity: 0,
            name: w.name.map(str::to_string),
            doubtful: false,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    #[test]
    fn steps_are_short_and_their_ends_differ() {
        for s in STEPS {
            let d = apart(s.from, s.to);
            // A ladder may be long, but it stands: far only in height.
            let across = (s.from[0] - s.to[0]).hypot(s.from[1] - s.to[1]);
            assert!(d > 2.5 && across < 35.0, "{s:?}");
            // An edge of the graph: two ends on one node would join
            // nothing (the builder takes the node within 4 m of height).
            assert!((s.from[2] - s.to[2]).abs() > 2.5 || across > 8.0, "{s:?}");
        }
    }

    #[test]
    fn ways_say_how_they_are_taken_and_what_they_need() {
        let links = links();
        assert_eq!(links.len(), WAYS.len());
        for (i, l) in links.iter().enumerate() {
            // Each way once (stage 50c: a copy slipped in).
            assert!(
                links[..i]
                    .iter()
                    .all(|o| (o.from.at, o.to.at) != (l.from.at, l.to.at)),
                "listed twice: {l:?}"
            );
            assert!(apart(l.from.at, l.to.at) > 5.0);
            assert_eq!(l.entity, 0);
            match l.kind {
                // The game carries the player one way; the page needs
                // the words for how.
                LinkKind::Warp => assert!(!l.two_way && l.name.is_some(), "{l:?}"),
                LinkKind::Dungeon => assert!(l.name.is_some(), "{l:?}"),
                // The waterwheel only goes round.
                LinkKind::Lift if l.name.as_deref() == Some(ROTATING_LIFT) => {
                    assert!(!l.two_way, "{l:?}")
                }
                // A lift goes both ways, top first.
                LinkKind::Lift => assert!(l.two_way && l.from.at[2] > l.to.at[2], "{l:?}"),
                // A way on foot upward is stairs (both ways).
                LinkKind::Descent => {
                    assert!(l.two_way || l.to.at[2] < l.from.at[2], "{l:?}")
                }
                _ => panic!("{l:?}"),
            }
        }
        let needs = |part: &str| {
            links
                .iter()
                .filter(|l| l.needs.as_deref().is_some_and(|n| n.contains(part)))
                .count()
        };
        // The Snowfield's hidden way, the Forge, the medal, the
        // abduction.
        assert_eq!(needs("Haligtree Secret Medallion"), 1);
        assert_eq!(needs("Fire Giant"), 1);
        assert_eq!(needs("Pureblood Knight's Medal"), 1);
        assert_eq!(needs("Abductor Virgin"), 1);
        // The waterwheel's rides are open while playing, each one way.
        let wheel: Vec<_> = links
            .iter()
            .filter(|l| l.name.as_deref() == Some(ROTATING_LIFT))
            .collect();
        assert_eq!(wheel.len(), 6);
        let live = codex_core::ways::WorldState::observed();
        for l in wheel {
            assert!(l.available(false, &live) && !l.available(true, &live));
            assert!(l.stop(false, &live).is_none() && l.action(true, &live).is_none());
            let a = l.action(false, &live).unwrap();
            let up = l.to.at[2] > l.from.at[2];
            assert!(
                a.instruction()
                    .ends_with(if up { "ride up" } else { "ride down" })
            );
            // Up in the east, down in the west.
            assert_eq!(up, l.from.at[0] > 1905.0);
            assert!(!a.informs());
        }
        // Stage 50c: the Study Hall's turned hall needs the statue; the
        // fights the game moves the player into and out of (Rennala's
        // second phase, the Fell Twins) are warps both ways round.
        assert_eq!(needs("Carian Inverted Statue"), 1);
        let named = |part: &str| {
            links
                .iter()
                .filter(|l| l.kind == LinkKind::Warp)
                .filter(|l| l.name.as_deref().is_some_and(|n| n.contains(part)))
                .count()
        };
        assert_eq!(named("Rennala"), 2);
        assert_eq!(named("Fell Twins"), 2);
        // The medal's way leads below.
        let medal = links
            .iter()
            .find(|l| l.needs.as_deref().is_some_and(|n| n.contains("Medal (")))
            .unwrap();
        assert_eq!(
            (medal.from.map, medal.to.map),
            (MapName::Overworld, MapName::Underground)
        );
    }
}
