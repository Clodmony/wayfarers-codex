//! Ways the world state opens and closes (stage 57): doors that open from
//! one side only, doors that need a key, gates a lever or an event opens,
//! the imp statues' seals, and the two states of a city (Leyndell, Royal
//! Capital and Ashen Capital).
//!
//! The graph build finds them in the game's files (the map layouts'
//! ObjAct entries with their `ObjActParam` rows, the event scripts that
//! open an asset and the flag they set) and stores them with the graph
//! ([`GateTable`]): each gate's edges, or for a city state its nodes.
//! The path search then takes the graph as it is in the player's world
//! ([`WorldState`], `Graph::with_state`): a closed gate's edges are left
//! out, a closed one-way door's are kept from the side it opens from.
//! Without a world state (a page without the game) every way is open, as
//! before.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::paths::Point;

/// What kind of way a gate is, and so what opens it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateKind {
    /// A door that opens from one side only ("Does not open from this
    /// side"): closed, it is passed from its front side (the player opens
    /// it there), never from behind.
    OneWay,
    /// A door that needs a key item (`item`): from its front side with the
    /// key held.
    Key,
    /// A gate a lever opens (`lever`: where the lever stands).
    Lever,
    /// A gate an event opens (a character, a boss, a quest step).
    Event,
    /// An imp statue's seal: a Stonesword Key opens it.
    Seal,
    /// A city in the state its flag is on: its nodes are there only then.
    StateOn,
    /// A city in the state its flag is off.
    StateOff,
}

impl GateKind {
    pub fn as_str(self) -> &'static str {
        match self {
            GateKind::OneWay => "one_way",
            GateKind::Key => "key",
            GateKind::Lever => "lever",
            GateKind::Event => "event",
            GateKind::Seal => "seal",
            GateKind::StateOn => "state_on",
            GateKind::StateOff => "state_off",
        }
    }

    /// A city state rather than a way to open.
    pub fn is_state(self) -> bool {
        matches!(self, GateKind::StateOn | GateKind::StateOff)
    }
}

/// The Stonesword Key (goods id), what an imp statue's seal takes.
pub const STONESWORD_KEY: u32 = 8000;

/// One way the world state opens or closes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    /// The asset's entity id (the door, the gate), or a hand row's own id.
    pub id: u32,
    pub kind: GateKind,
    /// Open when any of these event flags is on (for [`GateKind::StateOff`]:
    /// there while none is).
    pub flags: Vec<u32>,
    /// The key item (goods id) it needs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u32>,
    /// Where the door or gate stands (map pixel x, y and height).
    pub at: Point,
    /// A one-way or key door: the direction on the map (unit x, y) from
    /// the door to the side it opens from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front: Option<[f32; 2]>,
    /// Where the lever that opens it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lever: Option<Point>,
    /// What opens it, in one short line for the player ("Opens from the
    /// other side"); empty when nothing is known.
    #[serde(default)]
    pub text: String,
    /// Where it was found: the block, the event, the param row.
    pub source: String,
    /// Checked by hand (a row of the hand list, or a found one whose text
    /// was written by hand).
    #[serde(default)]
    pub hand: bool,
}

impl Gate {
    /// Whether the gate is open (or a city state there) in `state`.
    pub fn open_in(&self, state: &WorldState) -> bool {
        let any = self.flags.iter().any(|f| state.flags.contains(f));
        match self.kind {
            GateKind::StateOff => !any,
            _ => any,
        }
    }

    /// Whether a closed gate still lets the player through from `from`
    /// to `to` (map points): a one-way door from its front, a key door
    /// from its front with the key held (both ways when the door's sides
    /// are not known).
    pub fn passable_closed(&self, state: &WorldState, from: &Point, to: &Point) -> bool {
        let from_front = || match self.front {
            Some(f) => {
                let side = |p: &Point| (p[0] - self.at[0]) * f[0] + (p[1] - self.at[1]) * f[1];
                side(from) > 0.0 && side(to) <= side(from)
            }
            None => true,
        };
        match self.kind {
            GateKind::OneWay => self.front.is_some() && from_front(),
            GateKind::Key => self.item.is_some_and(|i| state.items.contains(&i)) && from_front(),
            GateKind::Seal => state.items.contains(&STONESWORD_KEY),
            // The player on the lever's side pulls it and walks through.
            GateKind::Lever => self.lever.is_some_and(|l| {
                let d = |p: &Point| (p[0] - l[0]).hypot(p[1] - l[1]);
                d(from) < d(to)
            }),
            _ => false,
        }
    }

    /// The line for the player when the gate closes the way
    /// ([`Self::text`], or one made from its kind).
    pub fn says(&self) -> String {
        if !self.text.is_empty() {
            return self.text.clone();
        }
        match self.kind {
            GateKind::OneWay => "Opens from the other side".into(),
            GateKind::Key => "Locked: needs a key".into(),
            GateKind::Lever => "Opened by a lever".into(),
            GateKind::Event => "Opens later in the game".into(),
            GateKind::Seal => "Sealed: needs a Stonesword Key".into(),
            GateKind::StateOn | GateKind::StateOff => "The city is in its other state".into(),
        }
    }
}

/// A graph's gates: the ways (edges) and places (node ranges) each one
/// opens or closes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GateTable {
    pub gates: Vec<Gate>,
    /// Edges through a gate: from, to, the gate's index.
    pub edges: Vec<(u32, u32, u16)>,
    /// Nodes there only in a city state: first, one past the last, the
    /// gate's index.
    pub nodes: Vec<(u32, u32, u16)>,
}

impl GateTable {
    pub fn is_empty(&self) -> bool {
        self.gates.is_empty()
    }

    /// Every event flag a gate reads.
    pub fn flags(&self) -> Vec<u32> {
        let mut f: Vec<u32> = self.gates.iter().flat_map(|g| g.flags.clone()).collect();
        f.sort_unstable();
        f.dedup();
        f
    }

    /// Every key item a gate needs.
    pub fn items(&self) -> Vec<u32> {
        let mut f: Vec<u32> = self
            .gates
            .iter()
            .filter_map(|g| match g.kind {
                GateKind::Seal => Some(STONESWORD_KEY),
                _ => g.item,
            })
            .collect();
        f.sort_unstable();
        f.dedup();
        f
    }
}

/// The player's world as far as the gates read it: the event flags that
/// are on and the key items held. `known` false: no game read (every way
/// open).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldState {
    pub known: bool,
    pub flags: HashSet<u32>,
    pub items: HashSet<u32>,
}

impl WorldState {
    /// A world read from the game.
    pub fn read(
        flags: impl IntoIterator<Item = u32>,
        items: impl IntoIterator<Item = u32>,
    ) -> Self {
        WorldState {
            known: true,
            flags: flags.into_iter().collect(),
            items: items.into_iter().collect(),
        }
    }

    /// A new character's world: no flag on, no key held.
    pub fn fresh() -> Self {
        WorldState {
            known: true,
            ..Default::default()
        }
    }
}

/// Why a route's way is closed, for the API and the guide.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Blocked {
    /// The gate's id and kind.
    pub id: u32,
    pub kind: GateKind,
    /// What opens it, in one line.
    pub says: String,
    /// Where it stands (map pixel x, y, height) and on which map.
    pub at: Point,
    pub map: String,
    /// The key item it needs, and whether the player holds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_held: Option<bool>,
    /// Where the lever stands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lever: Option<Point>,
}

impl Blocked {
    pub fn of(g: &Gate, map: &str, state: &WorldState) -> Blocked {
        let item = match g.kind {
            GateKind::Seal => Some(STONESWORD_KEY),
            _ => g.item,
        };
        Blocked {
            id: g.id,
            kind: g.kind,
            says: g.says(),
            at: g.at,
            map: map.to_string(),
            item,
            item_held: item
                .filter(|_| state.known)
                .map(|i| state.items.contains(&i)),
            lever: g.lever,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn door(kind: GateKind) -> Gate {
        Gate {
            id: 1,
            kind,
            flags: vec![100, 101],
            item: (kind == GateKind::Key).then_some(8010),
            at: [0.0, 0.0, 0.0],
            front: Some([1.0, 0.0]),
            lever: None,
            text: String::new(),
            source: "test".into(),
            hand: false,
        }
    }

    #[test]
    fn a_gate_is_open_when_any_of_its_flags_is_on() {
        let g = door(GateKind::Lever);
        assert!(!g.open_in(&WorldState::fresh()));
        assert!(g.open_in(&WorldState::read([101], [])));
        let city = Gate {
            kind: GateKind::StateOff,
            ..door(GateKind::Lever)
        };
        assert!(city.open_in(&WorldState::fresh()));
        assert!(!city.open_in(&WorldState::read([100], [])));
    }

    #[test]
    fn a_closed_lever_gate_is_passed_from_its_levers_side_only() {
        let g = Gate {
            lever: Some([-14.0, 0.0, 8.0]),
            ..door(GateKind::Lever)
        };
        let s = WorldState::fresh();
        let (inside, outside) = ([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
        assert!(g.passable_closed(&s, &inside, &outside));
        assert!(!g.passable_closed(&s, &outside, &inside));
        // No lever known: not passed.
        assert!(!door(GateKind::Lever).passable_closed(&s, &inside, &outside));
    }

    #[test]
    fn a_closed_one_way_door_is_passed_from_its_front_only() {
        let g = door(GateKind::OneWay);
        let s = WorldState::fresh();
        let (front, back) = ([5.0, 1.0, 0.0], [-5.0, 0.0, 0.0]);
        assert!(g.passable_closed(&s, &front, &back));
        assert!(!g.passable_closed(&s, &back, &front));
        // Sides unknown: not passed.
        let unknown = Gate {
            front: None,
            ..door(GateKind::OneWay)
        };
        assert!(!unknown.passable_closed(&s, &front, &back));
    }

    #[test]
    fn a_key_door_opens_from_its_front_with_the_key() {
        let g = door(GateKind::Key);
        let (front, back) = ([5.0, 1.0, 0.0], [-5.0, 0.0, 0.0]);
        assert!(!g.passable_closed(&WorldState::fresh(), &front, &back));
        let with = WorldState::read([], [8010]);
        assert!(g.passable_closed(&with, &front, &back));
        assert!(!g.passable_closed(&with, &back, &front));
        let b = Blocked::of(&g, "overworld", &WorldState::fresh());
        assert_eq!(b.item, Some(8010));
        assert_eq!(b.item_held, Some(false));
        assert_eq!(b.says, "Locked: needs a key");
    }
}
