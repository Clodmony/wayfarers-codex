//! Doors that open once something is done elsewhere: beasts hit, flames lit.
//! The route leads to each spot not done yet, the nearest first, then back to
//! the door. Every spot is where the thing stands in the game's layouts, with
//! the flag the event sets for it alone.

use super::{Leg, NEAR_M, apart};
use crate::navigate::Here;
use crate::paths::{Found, Graph, Point};
use crate::ways::{Blocked, WorldState};

struct Spot {
    /// Done once this is on.
    flag: u32,
    at: Point,
}

const fn spot(flag: u32, at: Point) -> Spot {
    Spot { flag, at }
}

/// What has to be done before the spots are there, in this order.
struct First {
    flag: u32,
    at: Point,
    go: &'static str,
    says: &'static str,
}

struct Deed {
    gates: &'static [u32],
    first: &'static [First],
    spots: &'static [Spot],
    /// Goods the deed takes, with all their levels. Without them the door's
    /// own words say what is missing.
    needs: Option<std::ops::RangeInclusive<u32>>,
    go: &'static str,
    says: &'static str,
}

/// The beasts stand there only after the message was read; the event's flag
/// for that is gone after a load.
const fn message(flag: u32, at: Point) -> First {
    First {
        flag,
        at,
        go: "Go to the statue near the tower.",
        says: "Read the message: the wise beasts appear.",
    }
}

const TO_BEAST: &str = "Go to the next wise beast.";
const HIT: &str = "Hit the wise beast here.";
const TO_PILLAR: &str = "Go to the next fire pillar.";
const LIGHT: &str = "Light the fire pillar here.";

const DEEDS: &[Deed] = &[
    // m60_35_47: event 1035472222 (message), 1035472205 and 1035472206. The
    // first beast is out of reach on its carrier 1035470220; a hit on that
    // counts as well.
    Deed {
        gates: &[1035471210],
        first: &[message(1035472211, [1813.07, 4407.06, 254.11])],
        spots: &[
            spot(1035470200, [1857.57, 4403.42, 262.8]),
            spot(1035470201, [1837.18, 4443.29, 246.61]),
            spot(1035470202, [1822.21, 4366.84, 258.31]),
        ],
        needs: None,
        go: TO_BEAST,
        says: HIT,
    },
    // m60_33_40: event 1034432612 (message), 1034432614 and its likes in
    // m60_33_42 and m60_35_41. No way is known to the first two.
    Deed {
        gates: &[1033401610],
        first: &[message(1034432616, [1418.07, 6232.04, 236.07])],
        spots: &[
            spot(1033400610, [1368.39, 6247.94, 224.76]),
            spot(1033420610, [1450.12, 5747.66, 389.87]),
            spot(1035410610, [1998.04, 6110.23, 279.5]),
        ],
        needs: None,
        go: TO_BEAST,
        says: HIT,
    },
    // m60_45_33: event 1045332254 (message) and 1045332251.
    Deed {
        gates: &[1045331620],
        first: &[message(1045332621, [4416.84, 8101.21, 89.05])],
        spots: &[
            spot(1045330200, [4417.29, 8089.9, 86.77]),
            spot(1045330201, [4419.98, 8109.55, 91.04]),
            spot(1045330202, [4391.72, 8133.96, 88.98]),
        ],
        needs: None,
        go: TO_BEAST,
        says: HIT,
    },
    // m60_50_56: event 1050562250; the two stand 17 m apart.
    Deed {
        gates: &[1050561250, 1050561251, 1050561252],
        first: &[],
        spots: &[spot(1050560250, [5660.34, 2248.26, 1326.05])],
        needs: None,
        go: "Go to the two imps by the tower.",
        says: "Make the two imps here fight each other.",
    },
    // m60_48_57: events 1048572310 (message), 1048572300 (the evergaol, flag
    // 1048572309 while the player is in it) and 1048572370. No way is known
    // to the third flame.
    Deed {
        gates: &[1048571350, 1048571500],
        first: &[
            First {
                flag: 1048570310,
                at: [5293.48, 1888.11, 1295.5],
                go: "Go to the evergaol.",
                says: "Read the message at the evergaol.",
            },
            First {
                flag: 1048572309,
                at: [5295.34, 1889.89, 1295.5],
                go: "Go to the evergaol.",
                says: "Enter the evergaol.",
            },
        ],
        spots: &[
            spot(1048570370, [5235.68, 1901.72, 1305.0]),
            spot(1048570371, [5274.67, 1933.78, 1313.1]),
            spot(1048570372, [5319.94, 1903.86, 1316.25]),
            spot(1048570373, [5316.92, 1930.74, 1293.61]),
        ],
        needs: None,
        go: "Go to the next flame.",
        says: "Light the flame here.",
    },
    // m60_51_56: event 1051563701, the spirit within 7 m of the jellyfish.
    Deed {
        gates: &[1051561500],
        first: &[],
        spots: &[spot(1051569206, [6005.92, 2128.27, 1660.02])],
        needs: Some(236000..=236010),
        go: "Go to the jellyfish.",
        says: "Summon Spirit Jellyfish Ashes here.",
    },
    // m12_02: events 12022601 and 12022621, one call per pillar.
    Deed {
        gates: &[12021609],
        first: &[],
        spots: &[
            spot(12020600, [4985.49, 6931.79, -404.95]),
            spot(12020601, [4882.85, 6799.89, -380.42]),
            spot(12020602, [5133.44, 6790.62, -398.82]),
            spot(12020603, [5330.62, 6873.97, -387.68]),
            spot(12020604, [5280.6, 6728.58, -401.31]),
            spot(12020605, [5194.63, 6658.36, -393.31]),
            spot(12020606, [5352.79, 6473.92, -375.83]),
            spot(12020607, [5264.91, 6489.14, -365.34]),
        ],
        needs: None,
        go: TO_PILLAR,
        says: LIGHT,
    },
    Deed {
        gates: &[12021629],
        first: &[],
        spots: &[
            spot(12020620, [4965.99, 6754.06, -203.83]),
            spot(12020621, [4899.58, 6696.8, -191.68]),
            spot(12020622, [4930.93, 6593.56, -191.11]),
            spot(12020623, [4791.21, 6602.05, -179.62]),
            spot(12020624, [4831.61, 6476.77, -166.54]),
            spot(12020625, [5030.98, 6708.1, -204.28]),
        ],
        needs: None,
        go: TO_PILLAR,
        says: LIGHT,
    },
];

/// A flame on a wall is reached from its foot: a little farther than
/// [`NEAR_M`].
const REACH_M: f32 = NEAR_M + 0.5;

fn of(gate: u32) -> Option<&'static Deed> {
    DEEDS.iter().find(|d| d.gates.contains(&gate))
}

pub(super) fn has(gate: u32) -> bool {
    of(gate).is_some()
}

pub(super) fn flags(gate: u32) -> impl Iterator<Item = u32> {
    of(gate).into_iter().flat_map(|d| {
        let first = d.first.iter().map(|f| f.flag);
        first.chain(d.spots.iter().map(|s| s.flag))
    })
}

pub(super) fn leads(b: &Blocked) -> bool {
    of(b.id).is_some_and(|d| {
        d.first.iter().any(|f| f.at == b.at) || d.spots.iter().any(|s| s.at == b.at)
    })
}

fn way(graph: &Graph, here: &Here, p: Point) -> Option<Found> {
    let found = graph.find(here.at, here.have_height, [p[0], p[1]], Some(p[2]));
    found.ok().filter(|f| {
        let end = f.points.last();
        end.is_some_and(|q| apart(q, &p) <= REACH_M && (q[2] - p[2]).abs() <= 2.0)
    })
}

/// The walk to what is to be done next. None: nothing of it can be walked to.
pub(super) fn next(
    graph: &Graph,
    here: &Here,
    gate: u32,
    state: &WorldState,
) -> Option<(Leg, Found)> {
    let d = of(gate)?;
    let held = |i: u32| state.count(i).is_some_and(|n| n > 0);
    if d.needs.clone().is_some_and(|mut g| !g.any(held)) {
        return None;
    }
    let on = |f: u32| state.flags.contains(&f);
    if let Some(f) = d.first.iter().find(|f| !on(f.flag)) {
        let leg = Leg {
            to: f.at,
            go: f.go,
            says: f.says,
        };
        return way(graph, here, f.at).map(|w| (leg, w));
    }
    let mut left: Vec<&Spot> = d.spots.iter().filter(|s| !on(s.flag)).collect();
    left.sort_by(|a, b| apart(&here.at, &a.at).total_cmp(&apart(&here.at, &b.at)));
    let mut best: Option<(&Spot, Found)> = None;
    for s in left {
        // No way is shorter than the straight line, less what is left out at
        // its end.
        let least = apart(&here.at, &s.at) - REACH_M;
        if best.as_ref().is_some_and(|(_, w)| w.length_m <= least) {
            break;
        }
        if let Some(w) = way(graph, here, s.at)
            && best.as_ref().is_none_or(|(_, b)| w.length_m < b.length_m)
        {
            best = Some((s, w));
        }
    }
    best.map(|(s, w)| {
        let leg = Leg {
            to: s.at,
            go: d.go,
            says: d.says,
        };
        (leg, w)
    })
}

#[cfg(test)]
pub(super) fn words() -> impl Iterator<Item = &'static str> {
    DEEDS.iter().flat_map(|d| {
        let first = d.first.iter().flat_map(|f| [f.go, f.says]);
        first.chain([d.go, d.says])
    })
}

/// The flag of the thing at `p`.
#[cfg(test)]
pub(super) fn flag_at(gate: u32, p: &Point) -> Option<u32> {
    let d = of(gate)?;
    let first = d.first.iter().map(|f| (f.flag, f.at));
    let mut all = first.chain(d.spots.iter().map(|s| (s.flag, s.at)));
    all.find(|s| s.1 == *p).map(|s| s.0)
}
