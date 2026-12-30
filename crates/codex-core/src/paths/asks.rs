//! What the connections that ask for an item or a deed really wait for.
//!
//! The build writes these connections with words only ("the Pureblood
//! Knight's Medal"), and words without a condition stop every player, the
//! one who holds the medal too. Each row here was read from the game's own
//! event: the item it looks for, or the flags. The list counts when the path
//! data is loaded, so the data a player has already gets it as well.

use super::{Link, LinkKind, MapName, Point, dist3};
use crate::ways::{Gate, GateKind, WorldState};

/// Which connection a row is about.
enum Of {
    /// The asset the player uses.
    Asset(u32),
    /// One listed by hand, which has no asset: its own words begin so, and
    /// the gate gets this id.
    Words(&'static str, u32),
    /// The game carries the player on in a boss fight: the connection's own
    /// name begins so, and the gate gets this id.
    Carried(&'static str, u32),
    /// A sealed spiritspring, by its foot.
    Spring(u32, Point),
}

struct Ask {
    of: Of,
    /// Open once all of these are on.
    flags: &'static [u32],
    /// And as long as none of these is.
    unless: &'static [u32],
    /// Or, without flags, while the player holds this.
    item: Option<u32>,
    /// Said while it is shut. Without words nothing is asked: the event waits
    /// for the button alone.
    says: &'static str,
    /// Where the player does what opens it, if that is somewhere else.
    lever: Option<Point>,
    source: &'static str,
}

const ASK: Ask = Ask {
    of: Of::Asset(0),
    flags: &[],
    unless: &[],
    item: None,
    says: "",
    lever: None,
    source: "",
};

/// The goods row of the Spectral Steed Whistle.
pub(crate) const WHISTLE: u32 = 130;
pub(crate) const NO_WHISTLE: &str = "You need the Spectral Steed Whistle.";
const BOSS_HERE: &str = "Beat the boss here first.";
const CAIRN: &str = "Break the stone cairn that seals this spring.";
const CAIRN_SOURCE: &str =
    "common_func 90005638: a hit on the cairn breaks it, clears the spring and sets the flag";

const fn spring(flag: u32, foot: Point, cairn: Point) -> Ask {
    Ask {
        of: Of::Spring(flag, foot),
        says: CAIRN,
        lever: Some(cairn),
        source: CAIRN_SOURCE,
        ..ASK
    }
}

const ASKS: &[Ask] = &[
    Ask {
        of: Of::Words("the Pureblood Knight's Medal", 12052021),
        item: Some(2160),
        says: "Needs the Pureblood Knight's Medal.",
        source: "goods 2160 (not used up) puts effect 502160 on the player, then common event 922 carries them to region 12052021",
        ..ASK
    },
    Ask {
        of: Of::Asset(12051500),
        flags: &[9112, 9130],
        says: "Opens once two great bosses are beaten.",
        source: "m12_05_00_00 event 12052500 waits on 9112 (set by 12052800, Mohg) and 9130 (set by m60_52_38_00 event 1252382800, Radahn); its third flag, 6951, says that the expansion is there",
        ..ASK
    },
    Ask {
        of: Of::Asset(12031500),
        flags: &[12030800, 182, 105],
        unless: &[300],
        says: "Not active: a boss or a great rune is missing.",
        source: "m12_03_00_00 event 12032500 waits on 12030800 (the champions beaten), 182 (common event 730: two of the flags 170 to 179, one for each great rune) and 105 (m11_10_00_00 event 11100020: the Roundtable Hold visited), and refuses from 300 on",
        ..ASK
    },
    Ask {
        of: Of::Asset(1034511620),
        flags: &[1034510739],
        says: "Bring the witch the treasure of Nokron.",
        source: "m60_34_51_00: 90005605 without a flag of its own; the tower round it opens with 1034510739 (900055278, barrier 1034511739)",
        ..ASK
    },
    Ask {
        of: Of::Asset(1048571500),
        flags: &[1048570350],
        says: "Light the four flames in the evergaol here.",
        source: "m60_48_57_00: 90005605 without a flag of its own; the door before it opens with 1048570350 (event 1048572350)",
        ..ASK
    },
    Ask {
        of: Of::Asset(2044451500),
        // Burnt, the tree can no longer be used: the kindling is gone then,
        // and the way on is the tower the fire uncovers.
        unless: &[330],
        item: Some(2008021),
        says: "Needs the kindling that burns this tree.",
        source: "common event 916 looks for goods 2008021 at the tree, sets 330 and takes them away",
        ..ASK
    },
    Ask {
        of: Of::Words("the Fire Giant defeated", 1252520801),
        flags: &[1252520800],
        says: "Beat the boss of this field first.",
        source: "m60_52_52_00: 1252520800, the Fire Giant's. Common events 901 and 902 carry the player on after the talk at the forge (1054539205, 1054539206), which can only be had behind him",
        ..ASK
    },
    Ask {
        of: Of::Words("the Haligtree Secret Medallion", 1049531504),
        item: Some(8175),
        says: "Needs both halves of the secret medallion.",
        source: "common event 930 looks for goods 8175 and 8176 at each ride",
        ..ASK
    },
    Ask {
        of: Of::Words("Ancient Dragon-Man defeated", 43010801),
        flags: &[43010800],
        says: "Beat the boss at the end of this cave first.",
        source: "m43_01_00_00 event 43012800 sets 43010800",
        ..ASK
    },
    Ask {
        of: Of::Words("Jori, Elder Inquisitor defeated", 2052430801),
        flags: &[2052430800],
        says: "Beat the boss of these catacombs first.",
        source: "m61_52_43_00 event 2052432800 and m40_02_00_00 event 2052432845 set 2052430800",
        ..ASK
    },
    spring(
        2044460500,
        [4317.112, 4652.231, 552.16],
        [4297.919, 4666.308, 616.501],
    ),
    spring(
        2046460500,
        [4778.1, 4858.327, 301.549],
        [4746.912, 4939.938, 319.894],
    ),
    spring(
        2049420600,
        [5524.454, 5644.205, 206.824],
        [5558.551, 5640.415, 218.531],
    ),
    spring(
        2049440600,
        [5578.904, 5353.511, 377.867],
        [5620.885, 5379.273, 391.163],
    ),
    spring(
        2051470600,
        [6121.187, 4571.905, 448.297],
        [6124.519, 4621.926, 455.502],
    ),
    // Coffins. The build has no condition for them, so each said that it may
    // be closed.
    Ask {
        of: Of::Asset(12011506),
        source: "m12_01_00_00 events 12012506 and 12012507: the button, before and after the boss (12040800)",
        ..ASK
    },
    Ask {
        of: Of::Asset(12031504),
        source: "m12_03_00_00 event 12032504: the button",
        ..ASK
    },
    Ask {
        of: Of::Asset(21001576),
        source: "m21_00_00_00 event 21002505: the button",
        ..ASK
    },
    Ask {
        of: Of::Asset(12021502),
        flags: &[12020800],
        says: "Beat the boss before this coffin first.",
        source: "m12_02_00_00 event 12022502 waits on 12020800",
        ..ASK
    },
    // Sending gates without a lock.
    Ask {
        of: Of::Asset(16001570),
        source: "m16_00_00_00 event 16002570: the button",
        ..ASK
    },
    Ask {
        of: Of::Asset(1046391600),
        source: "m60_46_39_00 event 1035472200: the button; the flag it could wait for is 0",
        ..ASK
    },
    Ask {
        of: Of::Asset(1051371600),
        source: "m60_51_37_00 event 1051372598: the button",
        ..ASK
    },
    // No sending gate: the scene at the end of a quest, which sets the player
    // down where they stood.
    Ask {
        of: Of::Asset(1035421152),
        unless: &[1035420150],
        source: "m60_35_42_00 event 1035422150: the button, once; it plays a scene, takes goods 8121 and sets 1035420150",
        ..ASK
    },
    // What a boss fight does with the player.
    Ask {
        of: Of::Carried("end Rennala's first phase", 14002811),
        unless: &[14000800],
        source: "m14_00_00_00 event 14002811: at the end of the first phase, until 14000800 is on",
        ..ASK
    },
    Ask {
        of: Of::Carried("Rennala defeated", 14002800),
        flags: &[14000800],
        says: BOSS_HERE,
        source: "m14_00_00_00 event 14002800: 14000800 on, then the warp to 14003900",
        ..ASK
    },
    Ask {
        of: Of::Carried("cross the bridge to the Divine Tower", 34142870),
        unless: &[34140850],
        source: "m34_14_00_00 event 34142870: whoever enters region 34142870 is pulled down, until 34140850 is on",
        ..ASK
    },
    Ask {
        of: Of::Carried("the Fell Twins defeated", 34142865),
        flags: &[34140850],
        says: BOSS_HERE,
        source: "m34_14_00_00 event 34142865: 34140850 on, then the warp to 34142852",
        ..ASK
    },
    Ask {
        of: Of::Carried("lie down at the ledge's end", 13002834),
        unless: &[13000830],
        source: "m13_00_00_00 event 13002834: the button at 13001505, until 13000830 is on",
        ..ASK
    },
];

/// The other half of the medallion of [`ASKS`].
const SECOND_HALF: (u32, u32) = (8175, 8176);

/// The same with names, for a player who does not play spoiler-free.
pub(crate) fn named(id: u32) -> Option<&'static str> {
    Some(match id {
        12052021 => {
            "Mohgwyn Palace: needs the Pureblood Knight's Medal from White Mask Varr\u{e9}."
        }
        12051500 => {
            "The Land of Shadow: beat Starscourge Radahn and Mohg, Lord of Blood, then touch the withered arm."
        }
        12031500 => {
            "The gate to Leyndell: beat Fia's Champions, hold two Great Runes and visit the Roundtable Hold. It closes when the capital burns."
        }
        1034511620 => "Renna's Rise: give Ranni the Fingerslayer Blade.",
        1048571500 => "Ordina, Liturgical Town: light the four flames in its evergaol.",
        2044451500 => "The sealing tree: burn it with Messmer's Kindling.",
        1252520801 => {
            "Crumbling Farum Azula: beat the Fire Giant, then rest at the Forge of the Giants."
        }
        1049531504 => "The hidden path: needs both halves of the Haligtree Secret Medallion.",
        43010801 => "The Dragon's Pit: beat the Ancient Dragon-Man.",
        2052430801 => "The Darklight Catacombs: beat Jori, Elder Inquisitor.",
        12021502 => "The coffin to the Deeproot Depths: beat the Valiant Gargoyles.",
        _ => return None,
    })
}

/// Lever gates that also open from the side without the lever: the asset, and
/// the direction on the map to that side.
const FRONTS: &[(u32, [f32; 2])] = &[
    // Stormveil's main gate, from the grace before it: the gatekeeper has it
    // opened when asked (event 10002500 waits on 10009355 of his talk).
    (10001500, [1., 0.]),
    // Two gates of the Shadow Keep's approach: their own action (row 464057,
    // "Cannot open from this side") opens them by hand from the front of the
    // model, the lever from the other side (events 2045472542, 2046472540).
    (2045471542, [0.676, -0.737]),
    (2046471540, [-0.676, 0.737]),
];

/// The side a lever gate also opens from, see [`FRONTS`].
pub(crate) fn front(gate: &Gate) -> Option<[f32; 2]> {
    let row = FRONTS.iter().find(|r| r.0 == gate.id);
    row.filter(|_| gate.kind == GateKind::Lever).map(|r| r.1)
}

/// How far from its foot a spring's connection may begin (m).
const FOOT_M: f32 = 3.;

impl Ask {
    fn is(&self, l: &Link) -> bool {
        match &self.of {
            Of::Asset(id) => l.entity == *id,
            Of::Words(w, _) => {
                l.entity == 0 && l.needs.as_deref().is_some_and(|n| n.starts_with(w))
            }
            Of::Carried(w, _) => {
                l.kind == LinkKind::Warp
                    && l.entity == 0
                    && l.name.as_deref().is_some_and(|n| n.starts_with(w))
            }
            Of::Spring(_, foot) => {
                l.kind == LinkKind::Spring
                    && l.needs.is_some()
                    && l.from.map == MapName::Dlc
                    && dist3(&l.from.at, foot) < FOOT_M
            }
        }
    }

    fn gate(&self, l: &Link) -> Gate {
        let (id, flags) = match self.of {
            Of::Asset(id) | Of::Words(_, id) | Of::Carried(_, id) => (id, self.flags.to_vec()),
            Of::Spring(flag, _) => (flag + 1000, vec![flag]),
        };
        let kind = match (self.item, self.says.is_empty()) {
            _ if self.says == BOSS_HERE => GateKind::Boss,
            (Some(_), _) => GateKind::Key,
            (None, true) => GateKind::Scripted,
            (None, false) => GateKind::Event,
        };
        Gate {
            every: flags.len() > 1,
            flags,
            unless: self.unless.to_vec(),
            // The wind of a spring lifts the steed only.
            item: match self.of {
                Of::Spring(..) => Some(WHISTLE),
                _ => self.item,
            },
            also: (self.item == Some(SECOND_HALF.0))
                .then_some(SECOND_HALF.1)
                .into_iter()
                .collect(),
            text: self.says.into(),
            lever: self.lever,
            free: self.says.is_empty(),
            hand: true,
            ..Gate::transition(kind, id, l.from.at, self.source.into())
        }
    }
}

/// Set once the capital has burnt. The royal city (m11_00) and all that
/// stands in it is gone from then on, the burnt one (m11_05) is not there
/// before. Their ground is bound to it in `city`; m11_00_00_00's own event
/// 11002510 does not even set up the lift to the bridge any more.
const BURNT: u32 = 300;
const ROYAL_CITY: std::ops::Range<u32> = 11_001_000..11_002_000;
const BURNT_CITY: std::ops::Range<u32> = 11_051_000..11_052_000;

/// The lifts and sending gates of the capital go with its state.
fn capital(l: &mut Link) {
    let Some(g) = l.gate.as_mut() else {
        return;
    };
    if ROYAL_CITY.contains(&l.entity) && !g.unless.contains(&BURNT) {
        g.unless.push(BURNT);
    }
    if BURNT_CITY.contains(&l.entity) && g.flags.is_empty() {
        g.flags.push(BURNT);
        g.free = false;
        g.text = "Only there once the capital has changed.".into();
    }
}

/// A lift or sending gate of the burnt capital while the royal one stands.
/// Many share their place with one of the royal city, which does work.
pub(super) fn not_there_yet(l: &Link, state: &WorldState) -> bool {
    state.known && BURNT_CITY.contains(&l.entity) && !state.flags.contains(&BURNT)
}

/// A spiritspring throws up the steed, not the player, and a fall into its
/// wind is harmless on the steed only: both ways ask for his whistle. A
/// sealed one gets its gate from [`ASKS`].
pub(crate) fn whistle(l: &mut Link) {
    if l.kind == LinkKind::Spring && l.needs.is_none() && l.gate.is_none() {
        l.gate = Some(Gate {
            item: Some(WHISTLE),
            text: NO_WHISTLE.into(),
            ..Gate::transition(
                GateKind::Key,
                l.entity,
                l.from.at,
                "spiritspring, for the steed".into(),
            )
        });
    }
}

/// Gives the connections of [`ASKS`] their gate. One that has a gate keeps
/// it: a later build may bring its own.
pub(crate) fn read(links: &mut [Link]) {
    for l in links.iter_mut() {
        capital(l);
    }
    for l in links.iter_mut().filter(|l| l.gate.is_none()) {
        if let Some(a) = ASKS.iter().find(|a| a.is(l)) {
            l.gate = Some(a.gate(l));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::LinkEnd;
    use crate::ways::WorldState;

    fn link(kind: LinkKind, entity: u32, needs: Option<&str>, map: MapName, at: Point) -> Link {
        let mut l = [Link {
            kind,
            from: LinkEnd { map, at },
            to: LinkEnd {
                map,
                at: [at[0] + 50., at[1], at[2]],
            },
            two_way: false,
            needs: needs.map(Into::into),
            entity,
            name: None,
            gate: None,
            doubtful: false,
        }];
        read(&mut l);
        let [l] = l;
        l
    }

    fn with(flags: &[u32], items: &[u32]) -> WorldState {
        let mut w = WorldState::observed();
        w.mounted = Some(false);
        w.flags.extend(flags);
        for &i in items {
            w.count_item(i, 1);
        }
        w
    }

    #[test]
    fn the_medal_opens_its_way_to_the_one_who_holds_it() {
        let l = link(
            LinkKind::Warp,
            0,
            Some("the Pureblood Knight's Medal (Varr\u{e9}'s quest)"),
            MapName::Overworld,
            [0.; 3],
        );
        let shut = l.stop(false, &with(&[], &[])).unwrap();
        assert_eq!(shut.says, "Needs the Pureblood Knight's Medal.");
        assert!(shut.named.is_some());
        assert!(l.available(false, &with(&[], &[2160])));
        assert!(!l.available(false, &WorldState::default()));
    }

    #[test]
    fn the_arm_waits_for_both_bosses() {
        let l = link(
            LinkKind::Warp,
            12051500,
            Some("both"),
            MapName::Underground,
            [0.; 3],
        );
        for part in [&[][..], &[9112], &[9130]] {
            assert!(!l.available(false, &with(part, &[])), "{part:?}");
        }
        assert!(l.available(false, &with(&[9112, 9130], &[])));
    }

    #[test]
    fn a_gate_shut_for_good_stays_shut() {
        let l = link(
            LinkKind::Portal,
            12031500,
            Some("x"),
            MapName::Underground,
            [0.; 3],
        );
        assert!(l.available(false, &with(&[12030800, 182, 105], &[])));
        assert!(!l.available(false, &with(&[12030800, 182, 105, 300], &[])));
        assert!(l.gate.as_ref().unwrap().watched_flags().any(|f| f == 300));
        let tree = link(LinkKind::Warp, 2044451500, Some("x"), MapName::Dlc, [0.; 3]);
        assert!(tree.available(false, &with(&[], &[2008021])));
        assert!(!tree.available(false, &with(&[], &[])));
        assert!(!tree.available(false, &with(&[330], &[2008021])));
    }

    #[test]
    fn a_broken_cairn_opens_its_own_spring_only() {
        for a in ASKS {
            let Of::Spring(flag, foot) = a.of else {
                continue;
            };
            let l = link(
                LinkKind::Spring,
                0,
                Some(super::super::SPRING_SEALED_NEEDS),
                MapName::Dlc,
                foot,
            );
            let shut = l.stop(false, &with(&[flag + 1], &[])).unwrap();
            assert_eq!(shut.says, CAIRN);
            // Broken, it still wants the steed, in a plan and in the game.
            assert!(l.available(false, &with(&[flag], &[WHISTLE])));
            assert!(!l.available(false, &with(&[flag + 1], &[WHISTLE])));
            let shut = l.stop(false, &with(&[flag], &[])).unwrap();
            assert_eq!(shut.action.unwrap().instruction(), NO_WHISTLE);
            for (items, open) in [(&[WHISTLE][..], true), (&[], false)] {
                let mut live = with(&[flag], items);
                live.inventory = live.counts.clone();
                assert_eq!(l.available(false, &live), open);
            }
        }
        // An open one waits for the whistle alone.
        let mut free = link(
            LinkKind::Spring,
            0,
            None,
            MapName::Dlc,
            [4778., 4858., 301.],
        );
        assert!(free.gate.is_none());
        free.two_way = true;
        whistle(&mut free);
        for back in [false, true] {
            assert!(!free.available(back, &with(&[], &[])));
            assert!(free.available(back, &with(&[], &[WHISTLE])));
        }
        assert_eq!(free.stop(false, &with(&[], &[])).unwrap().says, NO_WHISTLE);
    }

    #[test]
    fn the_lifts_of_the_capital_go_with_its_state() {
        use crate::ways::actions::Lift;
        let lift = |entity| {
            let mut l = link(LinkKind::Lift, entity, None, MapName::Overworld, [0.; 3]);
            l.from.at[2] = 40.;
            l.two_way = true;
            l.gate = Some(Gate {
                lift: Some(Box::new(Lift {
                    platform: 1,
                    position: 2,
                    moving: 3,
                    upper: None,
                    lower: None,
                    activation: None,
                    plate: false,
                    step_off: None,
                })),
                ..Gate::transition(GateKind::Lift, entity, [0.; 3], String::new())
            });
            let mut l = [l];
            read(&mut l);
            read(&mut l);
            let [l] = l;
            l
        };
        // At its lower stop: free from below.
        let open = |l: &Link, on: &[u32]| l.available(true, &with(on, &[]));
        let (royal, burnt) = (lift(11001516), lift(11051611));
        assert!(open(&royal, &[]) && !open(&royal, &[300]));
        assert!(!open(&burnt, &[]) && open(&burnt, &[300]));
        assert_eq!(royal.gate.unwrap().unless, [300]);
    }

    #[test]
    fn a_coffin_that_asks_for_nothing_is_open() {
        let l = link(LinkKind::Coffin, 21001576, None, MapName::Dlc, [0.; 3]);
        assert!(l.available(false, &with(&[], &[])));
        let l = link(
            LinkKind::Coffin,
            12021502,
            None,
            MapName::Underground,
            [0.; 3],
        );
        assert!(!l.available(false, &with(&[], &[])));
        assert!(l.available(false, &with(&[12020800], &[])));
    }

    #[test]
    fn a_boss_carries_the_player_on_while_the_fight_is_to_be_had() {
        let named = |name: &str| {
            let mut l = [Link {
                name: Some(name.into()),
                ..link(LinkKind::Warp, 0, None, MapName::Overworld, [0.; 3])
            }];
            read(&mut l);
            let [l] = l;
            assert!(l.gate.is_some(), "{name}");
            l
        };
        // In, until the boss is beaten.
        for (name, beaten) in [
            ("end Rennala's first phase: the game", 14000800),
            ("cross the bridge to the Divine Tower: the", 34140850),
            ("lie down at the ledge's end", 13000830),
        ] {
            let l = named(name);
            assert!(l.available(false, &with(&[], &[])), "{name}");
            assert!(!l.available(false, &with(&[beaten], &[])), "{name}");
            let says = l.stop(false, &with(&[beaten], &[])).unwrap().says;
            assert!(!says.contains("may be"), "{says}");
        }
        // Out once he is; a plan counts on beating him.
        for (name, beaten) in [
            ("Rennala defeated: the game", 14000800),
            ("the Fell Twins defeated: the game", 34140850),
        ] {
            let l = named(name);
            let shut = l.stop(false, &with(&[], &[])).unwrap();
            assert_eq!(shut.says, BOSS_HERE);
            assert!(l.available(false, &with(&[beaten], &[])), "{name}");
            assert!(l.available(false, &WorldState::fresh()), "{name}");
        }
    }

    #[test]
    fn a_free_sending_gate_is_shut_by_its_last_flag_only() {
        for id in [16001570, 1046391600, 1051371600] {
            let l = link(LinkKind::Portal, id, None, MapName::Overworld, [0.; 3]);
            assert!(l.available(false, &with(&[], &[])), "{id}");
        }
        let l = link(
            LinkKind::Portal,
            1035421152,
            None,
            MapName::Overworld,
            [0.; 3],
        );
        assert!(l.available(false, &with(&[], &[])));
        assert!(!l.available(false, &with(&[1035420150], &[])));
    }

    #[test]
    fn the_words_fit_the_bar_and_name_nobody() {
        for a in ASKS {
            assert!(a.says.chars().count() <= 47, "{}", a.says);
            for name in [
                "Ranni", "Renna", "Mohg", "Radahn", "Fia", "Jori", "Messmer", "Giant", "Varr",
            ] {
                assert!(!a.says.contains(name), "{}", a.says);
            }
            assert!(!a.source.is_empty());
        }
    }

    /// Every connection of the built data that asks for something in words
    /// also reads something. Those that do not are named here with a reason.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn whoever_asks_reads_it_on_the_stock_maps() {
        // The Abductor Virgin's grab: nothing to hold, no flag before it.
        const READS_NOTHING: &[&str] = &["to be caught by the Abductor Virgin"];
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for m in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            graphs.get(m, &|_| {}).unwrap();
        }
        let mut seen = std::collections::BTreeSet::new();
        for l in graphs.links() {
            if let Some(k) = ASKS.iter().position(|a| a.is(l)) {
                seen.insert(k);
            }
            let Some(needs) = l.needs.as_deref() else {
                continue;
            };
            let reads = (l.gate.as_ref()).is_some_and(|g| {
                g.free || !g.keys().is_empty() || g.watched_flags().next().is_some()
            });
            assert!(
                reads || READS_NOTHING.iter().any(|w| needs.starts_with(w)),
                "{needs}"
            );
        }
        assert_eq!(seen.len(), ASKS.len(), "every row has its connection");

        // Before: the burnt city's lifts are not there, so none is ever named.
        graphs.set_state(with(&[], &[]));
        let all = graphs.world_all(&|_| {}).unwrap();
        let burnt = |h: &&super::super::Hop| BURNT_CITY.contains(&all.links[h.link].entity);
        assert!(all.hops.iter().any(|h| burnt(&h)));
        assert!((all.hops.iter().filter(burnt)).all(|h| h.cost.is_infinite()));

        // Burnt: the royal lifts give no way, and every connection keeps its
        // number, by which the rest of the program looks it up.
        graphs.set_state(with(&[BURNT], &[]));
        let all = graphs.world_all(&|_| {}).unwrap();
        assert_eq!(all.links.len(), graphs.links().len());
        let mut shut = 0;
        for h in &all.hops {
            let l = &graphs.links()[h.link];
            assert_eq!(all.links[h.link].entity, l.entity);
            // Fia's gate shuts with the city too.
            let gone = ROYAL_CITY.contains(&l.entity) || l.entity == 12031500;
            assert_eq!(h.cost.is_infinite(), gone, "{}", l.entity);
            shut += usize::from(h.cost.is_infinite());
        }
        assert!(shut > 0);
    }
}
