//! Doors that open once an enemy is dead. The route leads to the enemy first,
//! then through the door.
//!
//! The enemies of the hero's graves are shadows: event 30082400 (30172400)
//! keeps them without collision until they stand in a magic circle (effect
//! 806720) on the floor, so they have to be lured into one. Which circle is
//! there, and whether the enemy has been in one, are flags. That the player has
//! been to the enemy is not: [`Met`] remembers it.

use super::{Found, Graph, Point};
use crate::coords::MapName;
use crate::navigate::Here;
use crate::ways::{Blocked, WorldState};

mod deeds;

struct Door {
    gate: u32,
    /// Where the enemy stands.
    enemy: Point,
    /// The flag that it has been in a circle.
    solid: u32,
    /// The circle it has to be lured into.
    circle: Point,
    /// A circle that is there only after a lift was sent up: its flag, and
    /// the lift's lower stop.
    lift: Option<(u32, Point)>,
}

/// Both lie on the overworld's map. Solid is each event's own slot flag.
const DOORS: &[Door] = &[
    // m30_08: event 30082400, slot 12, for character 30080450; the regions
    // 30082300 to 30082302. Only the last has a way from the enemy; the other
    // two lie higher, before drops.
    Door {
        gate: 30081540,
        enemy: [3321.4, 3182.1, 777.0],
        solid: 30082412,
        circle: [3372.6, 3265.7, 766.1],
        lift: None,
    },
    // m30_17: event 30172400, slot 11, for character 30170400. Of its four
    // regions only 30172407 is on the enemy's side of the door and of the
    // lift. Event 30172520 brings it (flag 30170521) ten seconds after lift
    // 30171515 has gone up (flag 30170515).
    Door {
        gate: 30171540,
        enemy: [5635.9, 2979.9, 1472.0],
        solid: 30172411,
        circle: [5563.86, 2980.47, 1476.57],
        lift: Some((30170521, [5561.0, 2972.5, 1477.0])),
    },
];

const TO_ENEMY: &str = "Go to the enemy that opens the door.";
const LURE: &str = "Lure the enemy into the magic circle.";
const KILL: &str = "Kill the enemy to open the door.";
const KILL_HERE: &str = "Kill the enemy here to open the door.";
const TO_LIFT: &str = "Go to the lift.";
const SEND_LIFT: &str = "Send the lift up: a magic circle appears.";

/// The enemy has seen a player this near (metres, and metres of height).
const MET_M: f32 = 20.0;
const MET_HEIGHT_M: f32 = 4.0;
/// The way from the enemy to a circle bends: this much longer than the
/// straight line it may be. Farther off the enemy has turned back.
const LED_M: f32 = 80.0;
/// A walk ends this near to its goal; the circles are 3.75 m wide.
const NEAR_M: f32 = 3.5;

/// What to do next: where, the words on the way and the words there.
struct Leg {
    to: Point,
    go: &'static str,
    says: &'static str,
}

fn of(gate: u32) -> Option<&'static Door> {
    DOORS.iter().find(|d| d.gate == gate)
}

pub(crate) fn has(gate: u32) -> bool {
    of(gate).is_some() || deeds::has(gate)
}

/// The flags that change where the way leads while this gate is shut.
pub(crate) fn flags(gate: u32) -> impl Iterator<Item = u32> {
    of(gate)
        .into_iter()
        .flat_map(|d| [d.solid, d.lift.map_or(0, |l| l.0)])
        .filter(|f| *f != 0)
        .chain(deeds::flags(gate))
}

fn apart(a: &Point, b: &Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Door {
    fn leg(&self, state: &WorldState) -> Leg {
        let on = |f: u32| state.flags.contains(&f);
        let leg = |to, go, says| Leg { to, go, says };
        let met = state.met.contains(&self.gate);
        match (on(self.solid), self.lift) {
            (true, _) if met => leg(self.circle, KILL, KILL_HERE),
            (true, _) => leg(self.enemy, TO_ENEMY, KILL),
            (_, Some((there, lift))) if !on(there) => leg(lift, TO_LIFT, SEND_LIFT),
            _ if met => leg(self.circle, LURE, KILL_HERE),
            _ => leg(self.enemy, TO_ENEMY, LURE),
        }
    }

    /// Whether a player here can still have the enemy behind them.
    fn led(&self, at: &Point) -> bool {
        let straight = apart(&self.enemy, &self.circle);
        apart(at, &self.enemy) + apart(at, &self.circle) <= straight + LED_M
    }
}

/// The walk to what opens this gate, with its words in `b`. None: the gate
/// is none of these, or no walk is known; the way then ends at the door.
pub(crate) fn walk(
    graph: &Graph,
    here: &Here,
    b: &mut Blocked,
    state: &WorldState,
) -> Option<Found> {
    let (leg, found) = match of(b.id) {
        Some(d) => {
            let leg = d.leg(state);
            let p = leg.to;
            let found = graph.find(here.at, here.have_height, [p[0], p[1]], Some(p[2]));
            let found = found.ok().filter(|f| {
                let end = f.points.last();
                end.is_some_and(|q| apart(q, &p) <= NEAR_M && (q[2] - p[2]).abs() <= 2.0)
            })?;
            (leg, found)
        }
        None => deeds::next(graph, here, b.id, state)?,
    };
    b.at = leg.to;
    // The door's own words, with its names, are for the door.
    b.named = None;
    b.says = leg.says.into();
    b.go = Some(leg.go.into());
    b.go_only = true;
    Some(found)
}

/// Whether `b` leads to what opens the gate: its words are set.
pub(crate) fn leads(b: &Blocked) -> bool {
    deeds::leads(b)
        || of(b.id).is_some_and(|d| {
            d.enemy == b.at || d.circle == b.at || d.lift.is_some_and(|l| l.1 == b.at)
        })
}

/// The doors whose enemy the player has been to and may be leading away.
#[derive(Clone, Debug, Default)]
pub struct Met(Vec<u32>);

impl Met {
    /// After a load the enemy stands at its place again. True: the way
    /// changes.
    pub fn forget(&mut self) -> bool {
        !std::mem::take(&mut self.0).is_empty()
    }

    pub fn gates(&self) -> &[u32] {
        &self.0
    }

    /// The player is here, on the way of `blocked`. True: the way changes.
    pub fn step(&mut self, here: &Here, blocked: Option<&Blocked>) -> bool {
        let count = self.0.len();
        self.0
            .retain(|&g| here.map == MapName::Overworld && of(g).is_some_and(|d| d.led(&here.at)));
        let lost = self.0.len() != count;
        let new = blocked.filter(|b| {
            let enemy = of(b.id).map(|d| d.enemy);
            here.map == MapName::Overworld
                && !self.0.contains(&b.id)
                && enemy.is_some_and(|e| {
                    b.at == e
                        && apart(&e, &here.at) <= MET_M
                        && (e[2] - here.at[2]).abs() <= MET_HEIGHT_M
                })
        });
        self.0.extend(new.map(|b| b.id));
        lost || new.is_some()
    }
}

#[cfg(test)]
mod tests;
