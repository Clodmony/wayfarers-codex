//! Ways the world state opens and closes (stage 57): doors that open from
//! one side only, doors that need a key, gates a lever or an event opens,
//! the imp statues' seals, and the two states of a city (Leyndell, Royal
//! Capital and Ashen Capital). Stage 57b: the bosses' fog walls, ground
//! under water until a lever drains it, and connections (a Grand Lift, a
//! sealed warp) that need key items or an event.
//!
//! The graph build finds them in the game's files (the map layouts'
//! ObjAct entries with their `ObjActParam` rows, the event scripts that
//! open an asset and the flag they set) and stores them with the graph
//! ([`GateTable`]): each gate's edges, or for a city state its nodes.
//! The path search then takes the graph as it is in the player's world
//! ([`WorldState`], `Graph::with_state`): a closed gate's edges are left
//! out, a closed one-way door's are kept from the side it opens from.
//! The live graph only crosses observed open gates. The historical
//! diagnostic modes remain available separately.

pub mod actions;
use actions::{Action, Truth};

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
    Door,
    Lift,
    Ladder,
    Scripted,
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
    /// A directed descent whose landing has not been verified.
    Descent,
    /// A boss's fog wall (stage 57b): open once the boss is beaten
    /// (`flags`: its defeated flag). The arena's way in (`front`: the side
    /// away from the boss) is walked through before: the fight starts
    /// inside; its other fog walls are closed both ways until then.
    Boss,
    /// Ground under water until an event drains it (stage 57b: the Shadow
    /// Keep's Church District): its edges are there once a flag is on.
    Flood,
    /// A hidden wall (stage 67): it stands until a hit from a player turns
    /// its flag on. A route leads through it all the same, since all it
    /// takes is the hit.
    Wall,
}

impl GateKind {
    pub fn as_str(self) -> &'static str {
        match self {
            GateKind::OneWay => "one_way",
            GateKind::Door => "door",
            GateKind::Lift => "lift",
            GateKind::Ladder => "ladder",
            GateKind::Scripted => "scripted",
            GateKind::Key => "key",
            GateKind::Lever => "lever",
            GateKind::Event => "event",
            GateKind::Seal => "seal",
            GateKind::StateOn => "state_on",
            GateKind::StateOff => "state_off",
            GateKind::Descent => "descent",
            GateKind::Boss => "boss",
            GateKind::Flood => "flood",
            GateKind::Wall => "wall",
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
    /// Not any one of [`Self::flags`] but all of them. Older files do not
    /// say it and read as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub every: bool,
    /// Shut for good once any of these flags is on, whatever [`Self::flags`]
    /// say. Older files do not have it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless: Vec<u32>,
    /// Shut only while one of these flags is on, until [`Self::flags`] open
    /// it; before that it stands open. Older files do not have it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub during: Vec<u32>,
    /// The key item (goods id) it needs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u32>,
    /// More key items it needs, all of them with [`Self::item`] (stage 57b:
    /// the two halves of a medallion).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<u32>,
    /// Where the door or gate stands (map pixel x, y and height).
    pub at: Point,
    /// A one-way or key door: the direction on the map (unit x, y) from
    /// the door to the side it opens from. A hidden wall: the direction
    /// across it (it opens from both sides).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front: Option<[f32; 2]>,
    /// Where the lever that opens it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lever: Option<Point>,
    /// A fog wall: where its boss stands (for naming the boss: the page
    /// takes the boss of its places list nearest to it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss: Option<Point>,
    /// Flooded ground: half its extents on the map (pixels x, y) around
    /// [`Self::at`], whose height is the water's surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<[f32; 2]>,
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
    /// Nothing ever closes it (stage 67): a ladder that simply stands
    /// there, a dungeon's mark, a sending gate without a lock. Older
    /// files do not say it and read as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub free: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lift: Option<Box<actions::Lift>>,
}

impl Gate {
    /// Whether one of [`Self::unless`] is on.
    pub fn shut_for_good(&self, state: &WorldState) -> bool {
        (self.unless.iter()).any(|f| state.flags.contains(f) && !state.opens_only.contains(f))
    }

    /// Only completion flags open a crossing. A remote control or a
    /// key in the inventory may enable the prompt, never the crossing.
    pub fn predicate(&self, state: &WorldState) -> Truth {
        if state.known && self.free {
            return Truth::from(!self.shut_for_good(state));
        }
        if !state.known || self.flags.is_empty() {
            return Truth::Unknown;
        }
        if self.shut_for_good(state) {
            return Truth::No;
        }
        let on = |f: &u32| state.flags.contains(f);
        if !self.during.is_empty() && !self.during.iter().any(on) {
            return Truth::Yes;
        }
        let any = if self.every {
            self.flags.iter().all(on)
        } else {
            self.flags.iter().any(on)
        };
        Truth::from(any != (self.kind == GateKind::StateOff))
    }

    /// What the player rides here when it goes up and down by itself, like a
    /// guillotine blade: no lever calls it and no flag tells where it is, so
    /// there is nothing to wait for but the thing itself. The hand-listed
    /// rides say it in their words; a real lift among them is none of these.
    pub fn moves_itself(&self) -> Option<&'static str> {
        const RIDES: [(&str, &str); 5] = [
            ("ride the guillotine blade", "the guillotine blade"),
            ("ride the rising floor", "the rising floor"),
            ("ride the spiked ceiling up", "the spiked ceiling"),
            ("ride the fire statue up", "the fire statue"),
            ("ride the frost statue up", "the frost statue"),
        ];
        if self.kind != GateKind::Lift
            || !self.hand
            || self.lift.is_some()
            || !self.flags.is_empty()
        {
            return None;
        }
        RIDES.iter().find(|r| r.0 == self.text).map(|r| r.1)
    }

    pub fn open_in(&self, state: &WorldState) -> bool {
        if self.moves_itself().is_some() {
            return state.known;
        }
        if self.kind == GateKind::Lift || self.lift.is_some() {
            return state.known
                && !state.live()
                && !self
                    .lift
                    .as_ref()
                    .is_some_and(|l| l.inactive(true, state) || l.inactive(false, state))
                && (self.flags.is_empty() || self.predicate(state) == Truth::Yes);
        }
        if self.kind == GateKind::Ladder {
            return state.known && (self.flags.is_empty() || self.predicate(state) == Truth::Yes);
        }
        // A state the player brings about with an item: in a plan that holds
        // the item it can be there.
        if self.kind == GateKind::StateOn && !state.live() && self.items_held(state) {
            return state.known;
        }
        self.predicate(state) == Truth::Yes
    }

    pub fn watched_flags(&self) -> impl Iterator<Item = u32> + '_ {
        self.flags
            .iter()
            .chain(&self.unless)
            .chain(&self.during)
            .copied()
            .chain(self.lift.iter().flat_map(|l| {
                [
                    l.position,
                    l.moving,
                    l.activation.as_ref().map_or(0, |a| a.flag),
                ]
            }))
            .chain(crate::paths::foes::flags(self.id))
            .filter(|f| *f != 0)
    }

    /// Whether a closed gate still lets the player through from `from`
    /// to `to` (map points): a one-way door from its front, a key door
    /// from its identified front with the key held in a simulation.
    pub fn passable_closed(&self, state: &WorldState, from: &Point, to: &Point) -> bool {
        // A hidden wall opens with a hit, from either side and with
        // nothing in hand, also before the game is read: it never takes a
        // place off the map. The route of the running game stops at it
        // (`crate::navigate::stop_at_wall`).
        if self.kind == GateKind::Wall {
            return true;
        }
        // A prompt on the near side is an interaction, not an open
        // crossing. In the live graph wait for an observed change. The
        // player may also cross manually and replan on the far side.
        if !state.known {
            return false;
        }
        // Onto or off a platform standing at this floor is no ride.
        if self.lift.as_ref().is_some_and(|l| l.level(from, to))
            && (!state.live() || self.lift.as_ref().is_some_and(|l| l.stands_at(from, state)))
        {
            return true;
        }
        if state.live() {
            return false;
        }
        // A lift opened from one stop is ridden from that stop.
        if self.lift.is_some() {
            return !self.inactive(state, from, to)
                && (self.flags.is_empty() || self.predicate(state) == Truth::Yes);
        }
        // Historical census only. A remote lever is never a
        // directional permission, even for simulated inventories.
        (self.hand && self.kind == GateKind::Boss && self.front.is_none())
            || matches!(
                self.kind,
                GateKind::Door | GateKind::Scripted | GateKind::Ladder
            )
            || (matches!(
                self.kind,
                GateKind::Key | GateKind::Seal | GateKind::Boss | GateKind::OneWay
            ) && (self.can_interact(state, from, to) || self.goes_on_behind(state, from, to)))
            || self.asked(from, to)
    }

    /// Whether this is a lift that is not active yet for a player going
    /// from `from` to `to` (stage 67).
    pub fn inactive(&self, state: &WorldState, from: &Point, to: &Point) -> bool {
        self.lift
            .as_ref()
            .is_some_and(|l| !l.level(from, to) && l.inactive(l.from_upper(from, to), state))
    }

    /// Whether a step goes through a lever gate from the side where it opens
    /// without the lever. The leaf can stand a little off [`Self::at`], so
    /// the step's direction counts.
    pub fn asked(&self, from: &Point, to: &Point) -> bool {
        crate::paths::asks::front(self)
            .is_some_and(|f| (to[0] - from[0]) * f[0] + (to[1] - from[1]) * f[1] < 0.0)
    }

    /// Whether a step leads on, away from the leaf, on the far side of a gate
    /// that opens from its front. It does not cross it; the ground close
    /// behind is only held with it.
    fn goes_on_behind(&self, state: &WorldState, from: &Point, to: &Point) -> bool {
        let Some(f) = self.front else { return false };
        let side = |p: &Point| (p[0] - self.at[0]) * f[0] + (p[1] - self.at[1]) * f[1];
        side(from) <= 0.0
            && side(to) < side(from)
            && match self.kind {
                GateKind::OneWay | GateKind::Boss => true,
                GateKind::Key => self.items_held(state),
                _ => false,
            }
    }

    fn can_interact(&self, state: &WorldState, from: &Point, to: &Point) -> bool {
        if !state.known {
            return false;
        }
        let from_front = || match self.front {
            Some(f) => {
                let side = |p: &Point| (p[0] - self.at[0]) * f[0] + (p[1] - self.at[1]) * f[1];
                side(from) > 0.0 && side(to) <= side(from)
            }
            None => false,
        };
        match self.kind {
            GateKind::OneWay => self.front.is_some() && from_front(),
            GateKind::Key => self.items_held(state) && from_front(),
            // The arena's way in: walked into, the fight starts inside.
            GateKind::Boss => self.front.is_some() && from_front(),
            GateKind::Seal => self.items_held(state),
            GateKind::Door => true,
            GateKind::Lever | GateKind::Flood => self.lever.is_some(),
            _ => false,
        }
    }

    /// Explain the action on the actual reachable side without
    /// turning the action into a walk or assuming a consumable cost.
    pub fn approach(&self, state: &WorldState, from: &Point, to: &Point) -> String {
        if state.inventory.is_none() || !self.can_interact(state, from, to) {
            return self.says();
        }
        match self.kind {
            GateKind::OneWay => "Open the door from this side".into(),
            GateKind::Key => "Use the key at the door".into(),
            GateKind::Boss => "Stop at the boss fog. Enter when ready.".into(),
            GateKind::Seal => {
                let count = state
                    .inventory
                    .as_ref()
                    .and_then(|v| v.get(&STONESWORD_KEY))
                    .copied()
                    .unwrap_or(0);
                if self.also.is_empty() {
                    format!("Use a Stonesword Key at the imp statue ({count} held)")
                } else {
                    format!("Use two Stonesword Keys at the imp statue ({count} held)")
                }
            }
            GateKind::Lever if self.asked(from, to) => self.says(),
            GateKind::Lever => "Pull the lever before crossing".into(),
            _ => self.says(),
        }
    }

    /// Whether a map point is ground under its water (flooded ground
    /// only: the way is closed there; ground up to a metre under the
    /// surface is waded).
    pub fn floods(&self, p: &Point) -> bool {
        self.area.is_some_and(|a| {
            (p[0] - self.at[0]).abs() <= a[0]
                && (p[1] - self.at[1]).abs() <= a[1]
                && p[2] < self.at[2] - 1.0
                && p[2] > self.at[2] - 30.0
        })
    }

    /// The key items it needs ([`Self::item`] and [`Self::also`]).
    pub fn keys(&self) -> Vec<u32> {
        match self.kind {
            GateKind::Seal => std::iter::once(STONESWORD_KEY)
                .chain(self.also.iter().copied())
                .collect(),
            _ => self
                .item
                .into_iter()
                .chain(self.also.iter().copied())
                .collect(),
        }
    }

    /// Whether the player holds every key item it needs (and it needs one).
    pub fn items_held(&self, state: &WorldState) -> bool {
        let keys = self.keys();
        !keys.is_empty()
            && self
                .requirements()
                .iter()
                .all(|i| state.count(i.item).is_some_and(|n| n >= i.count))
    }

    /// Whether a connection that needs this gate can be taken in `state`
    /// (stage 57b): it is open, or the player holds what it needs.
    /// Unknown state grants no permission.
    pub fn lets_through(&self, state: &WorldState) -> bool {
        self.open_in(state)
            || (state.known
                && !state.live()
                && self.kind == GateKind::Key
                && self.items_held(state))
    }

    /// The line for the player when the gate closes the way
    /// ([`Self::text`], or one made from its kind).
    pub fn says(&self) -> String {
        if !self.text.is_empty() {
            return self.text.clone();
        }
        match self.kind {
            GateKind::Door => "Open the door".into(),
            GateKind::Lift => "Check the lift at this stop".into(),
            GateKind::Ladder => "Lower the ladder from above".into(),
            // No flag was found for it: it may stand open or not.
            GateKind::Scripted if self.flags.is_empty() && !self.free => {
                "This way may be closed. Check it before you go on.".into()
            }
            GateKind::Scripted => "This way is closed.".into(),
            GateKind::Seal if !self.also.is_empty() => "Sealed: needs two Stonesword Keys".into(),
            GateKind::OneWay => "Opens from the other side".into(),
            GateKind::Key => "Locked: needs a key".into(),
            GateKind::Lever => "Opened by a lever".into(),
            GateKind::Event => "Opens later in the game".into(),
            GateKind::Descent => "Stop here. The descent is unverified.".into(),
            GateKind::Seal => "Sealed: needs a Stonesword Key".into(),
            GateKind::StateOn | GateKind::StateOff => "The city is in its other state".into(),
            GateKind::Boss => "A boss's fog wall: open once the boss is beaten".into(),
            GateKind::Flood => "Under water until it is drained".into(),
            GateKind::Wall => "Hit this wall to open the way.".into(),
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
    /// A DLC ladder can be found by both its model and its activation
    /// script. Merge identical evidence only. Distinct conditions on the
    /// same crossing must still be enforced together.
    pub(crate) fn coalesce(mut self) -> Self {
        let mut ids = std::collections::HashMap::new();
        let mut remap = Vec::new();
        let mut gates: Vec<Gate> = Vec::new();
        for g in self.gates {
            let key = (g.id, g.kind, g.at.map(f32::to_bits));
            let index = *ids.entry(key).or_insert(gates.len());
            if let Some(first) = gates.get_mut(index)
                && g.id != 0
                && *first
                    == (Gate {
                        source: first.source.clone(),
                        ..g.clone()
                    })
            {
                if first.source != g.source {
                    first.source.push_str(" + ");
                    first.source.push_str(&g.source);
                }
                remap.push(index as u16);
            } else {
                remap.push(gates.len() as u16);
                gates.push(g);
            }
        }
        if gates.len() != remap.len() {
            for (_, _, k) in self.edges.iter_mut().chain(&mut self.nodes) {
                *k = remap[*k as usize];
            }
            self.edges.sort_unstable();
            self.edges.dedup();
            self.nodes.sort_unstable();
            self.nodes.dedup();
        }
        self.gates = gates;
        self
    }

    pub fn is_empty(&self) -> bool {
        self.gates.is_empty()
    }

    /// The entries of the link from `a` to `b`, none when it goes through no
    /// gate. The links are sorted: every graph sorts them when it takes a
    /// table in, and whoever adds to one sorts it again.
    pub fn on(&self, a: u32, b: u32) -> &[(u32, u32, u16)] {
        let from = self.edges.partition_point(|&(u, v, _)| (u, v) < (a, b));
        let rest = &self.edges[from..];
        let same = |&&(u, v, _): &&(u32, u32, u16)| (u, v) == (a, b);
        &rest[..rest.iter().take_while(same).count()]
    }

    /// Every event flag a gate reads.
    pub fn flags(&self) -> Vec<u32> {
        let mut f: Vec<u32> = self.gates.iter().flat_map(Gate::watched_flags).collect();
        f.sort_unstable();
        f.dedup();
        f
    }

    /// Every key item a gate needs.
    pub fn items(&self) -> Vec<u32> {
        let mut f: Vec<u32> = self.gates.iter().flat_map(|g| g.keys()).collect();
        f.sort_unstable();
        f.dedup();
        f
    }
}

/// The goods id a gate asks for when the player holds `id`: a spirit ash has
/// one of its own for each level it was strengthened by (236000 to 236010
/// are the Spirit Jellyfish), and each level summons the same spirit.
pub fn held_as(id: u32) -> u32 {
    match id % 100 {
        level @ 1..=10 if (200_000..300_000).contains(&id) => id - level,
        _ => id,
    }
}

/// The player's world as far as the gates read it: the event flags that
/// are on and the key items held. Unknown state cannot grant access.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldState {
    pub known: bool,
    pub flags: HashSet<u32>,
    pub items: HashSet<u32>,
    /// The actual watched inventory, including stack sizes. Only a live
    /// observation has this. Old snapshots and offline what-if searches
    /// retain their original interpretation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inventory: Option<std::collections::BTreeMap<u32, u32>>,
    /// How many of the key items are held, in a state that is not the live
    /// one but made from it (an order's plan). Without it each item of
    /// `items` counts once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<std::collections::BTreeMap<u32, u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mounted: Option<bool>,
    /// A plan's state that takes no fall nobody proved, as the live one
    /// does ([`Self::proven_falls_only`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub proven_falls: bool,
    /// Gates whose enemy the player has been to (`crate::paths`, foes). No
    /// flag of the game: the path's own memory puts it in.
    #[serde(skip)]
    pub met: Vec<u32>,
    /// Flags a plan turned on only for what they open: they shut nothing
    /// ([`Gate::unless`]), so what is open now stays open beside it.
    #[serde(skip)]
    pub opens_only: Vec<u32>,
}

impl WorldState {
    pub fn live(&self) -> bool {
        self.inventory.is_some()
    }

    /// Whether a fall nobody proved is no way in this state: in the live
    /// one, and in a plan made from it.
    pub fn proven_falls_only(&self) -> bool {
        self.live() || self.proven_falls
    }

    pub fn count(&self, id: u32) -> Option<u32> {
        self.known.then(|| {
            self.inventory
                .as_ref()
                .or(self.counts.as_ref())
                .map_or_else(
                    || u32::from(self.items.contains(&id)),
                    |v| v.get(&id).copied().unwrap_or_default(),
                )
        })
    }

    /// A simulated world with single, non-stacking key items.
    pub fn read(
        flags: impl IntoIterator<Item = u32>,
        items: impl IntoIterator<Item = u32>,
    ) -> Self {
        WorldState {
            known: true,
            flags: flags.into_iter().collect(),
            items: items.into_iter().collect(),
            inventory: None,
            counts: None,
            mounted: None,
            proven_falls: false,
            met: Vec::new(),
            opens_only: Vec::new(),
        }
    }

    /// Start an observation only after obtaining the flag manager and
    /// the complete watch list. Absent watched goods then count as zero.
    pub fn observed() -> Self {
        Self {
            inventory: Some(Default::default()),
            ..Self::fresh()
        }
    }

    pub fn count_item(&mut self, id: u32, quantity: u32) {
        if quantity == 0 {
            return;
        }
        self.items.insert(id);
        for items in self.inventory.iter_mut().chain(&mut self.counts) {
            let total = items.entry(id).or_default();
            *total = total.saturating_add(quantity);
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Box<Action>>,
    /// A lift that is not active yet (stage 67): it cannot be called from
    /// here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inactive: bool,
    /// Where the way through it ends: a lift that only has to be called
    /// and leads as near is the way to go.
    #[serde(skip)]
    pub leads_to: Option<Point>,
    /// The gate's id and kind.
    pub id: u32,
    pub kind: GateKind,
    /// What opens it, in one line.
    pub says: String,
    /// The same with the names of people and places, for the page while it
    /// is not spoiler-free.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named: Option<String>,
    /// Where to go while the path's end is still far ("Ride to the door
    /// of Caelid Catacombs."), see [`Self::text`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub go: Option<String>,
    /// `go` says it all: `says` is only the next thing to do right there,
    /// not what is missing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub go_only: bool,
    /// "Dismount first.": said right there, before `says`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stance: Option<String>,
    /// Where it stands (map pixel x, y, height) and on which map.
    pub at: Point,
    pub map: String,
    /// The key item it needs, and whether the player holds it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_held: Option<bool>,
    /// Every key item it needs, each with whether the player holds it
    /// (stage 71: a gate of two halves names both; `item` stays the first
    /// one not held). Empty for a gate without key items, and in answers of
    /// older versions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<KeyNeed>,
    /// Where the lever stands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lever: Option<Point>,
    /// A descent is identified by its directed graph edge. There is no
    /// associated gate entity (id 0). Preserve authored action evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descent: Option<crate::fall::FallWay>,
    /// A fog wall: where its boss stands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boss: Option<Point>,
}

/// One key item a closed way needs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyNeed {
    pub id: u32,
    /// How many (a seal wants a Stonesword Key per seal).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub count: u32,
    /// Whether the player holds enough of it; unknown without the game's
    /// inventory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<bool>,
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

/// From this near (metres left to walk) a closed way says what to do
/// there instead of where to go. The page has the same number.
pub const CLOSE_M: f32 = 15.0;

impl Blocked {
    /// The line for a player with `rest_m` left to walk to it (none: not
    /// on the path).
    pub fn text(&self, rest_m: Option<f32>) -> String {
        match (&self.go, &self.stance) {
            (Some(go), _) if rest_m.is_none_or(|m| m > CLOSE_M) => {
                if self.go_only {
                    go.clone()
                } else {
                    format!("{go} {}", self.says)
                }
            }
            (_, Some(stance)) if rest_m.is_some_and(|m| m <= CLOSE_M) => {
                format!("{stance} {}", self.says)
            }
            _ => self.says.clone(),
        }
    }

    pub fn of(g: &Gate, map: &str, state: &WorldState) -> Blocked {
        // Of several key items, the first one not held (the one to look
        // for); `item_held` is whether all are.
        let keys = g.keys();
        let item = keys
            .iter()
            .copied()
            .find(|i| !state.items.contains(i))
            .or(keys.first().copied());
        Blocked {
            action: None,
            inactive: false,
            leads_to: None,
            id: g.id,
            kind: g.kind,
            says: g.says(),
            named: crate::paths::doors::named(g.id)
                .or_else(|| crate::paths::asks::named(g.id))
                .map(Into::into),
            go: None,
            go_only: false,
            stance: None,
            at: g.at,
            map: map.to_string(),
            item,
            item_held: item.filter(|_| state.known).map(|_| g.items_held(state)),
            needs: g
                .requirements()
                .into_iter()
                .map(|r| KeyNeed {
                    id: r.item,
                    count: r.count,
                    held: state.count(r.item).map(|n| n >= r.count),
                })
                .collect(),
            lever: g.lever,
            descent: None,
            boss: g.boss,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lever_gate_someone_opens_from_the_front_is_passed_from_there() {
        let gate = |id| Gate {
            lever: Some([-10., 0., 8.]),
            text: "Ask at the grace, or pull the lever inside".into(),
            ..Gate::transition(GateKind::Lever, id, [0., 0., 0.], "test".into())
        };
        let g = gate(10001500);
        // The point before the leaf lies behind the asset's own place.
        let (out, inside) = ([-0.8, 0., 0.], [-3., 0., 0.]);
        let (plan, live) = (WorldState::fresh(), WorldState::observed());
        assert!(g.passable_closed(&plan, &out, &inside));
        assert!(!g.passable_closed(&plan, &inside, &out));
        assert!(!gate(1).passable_closed(&plan, &out, &inside));
        // In the running game the way ends at it, with its own words.
        assert!(!g.passable_closed(&live, &out, &inside));
        assert_eq!(g.approach(&live, &out, &inside), g.text);
    }

    #[test]
    fn live_action_possibility_does_not_unseal_the_crossing() {
        let mut observed = WorldState::observed();
        let a = [1., 0., 0.];
        let b = [-1., 0., 0.];
        observed.count_item(STONESWORD_KEY, 0);
        assert!(!observed.items.contains(&STONESWORD_KEY));
        observed.count_item(STONESWORD_KEY, 1);
        observed.count_item(STONESWORD_KEY, 2);
        observed.count_item(8010, 1);
        for kind in [
            GateKind::OneWay,
            GateKind::Boss,
            GateKind::Key,
            GateKind::Seal,
            GateKind::Lever,
        ] {
            let mut gate = door(kind);
            gate.lever = Some(a);
            assert!(gate.can_interact(&observed, &a, &b));
            assert!(!gate.passable_closed(&observed, &a, &b));
            assert!(!gate.passable_closed(&observed, &b, &a));
            if kind == GateKind::Seal {
                assert!(gate.approach(&observed, &a, &b).contains('3'));
            }
            assert!(!gate.open_in(&observed));
            observed.flags.insert(100);
            assert!(gate.open_in(&observed));
            observed.flags.clear();
        }
        let old: WorldState =
            serde_json::from_str(r#"{"known":true,"items":[8000],"flags":[]}"#).unwrap();
        assert!(old.inventory.is_none());
        assert!(door(GateKind::Seal).passable_closed(&old, &a, &b));
        // Before the game is read every gate is shut but a hidden wall.
        let unread = WorldState::default();
        assert!(!door(GateKind::Seal).passable_closed(&unread, &a, &b));
        assert!(door(GateKind::Wall).passable_closed(&unread, &a, &b));
        assert!(door(GateKind::Wall).passable_closed(&unread, &b, &a));
    }

    #[test]
    fn blocked_names_every_key_item_with_what_is_held() {
        let mut lift = door(GateKind::Key);
        lift.item = Some(8105);
        lift.also = vec![8106];
        let b = Blocked::of(&lift, "overworld", &WorldState::read([], [8105]));
        let needs: Vec<_> = b.needs.iter().map(|n| (n.id, n.held)).collect();
        assert_eq!(needs, [(8105, Some(true)), (8106, Some(false))]);
        assert_eq!((b.item, b.item_held), (Some(8106), Some(false)));
        let unknown = Blocked::of(&lift, "overworld", &WorldState::default());
        assert!(unknown.needs.iter().all(|n| n.held.is_none()));
        // A phone's older answer has no list; it reads as none.
        let mut json = serde_json::to_value(&b).unwrap();
        json.as_object_mut().unwrap().remove("needs");
        let old: Blocked = serde_json::from_value(json).unwrap();
        assert!(old.needs.is_empty());
        let plain = serde_json::to_value(Blocked::of(
            &door(GateKind::OneWay),
            "m",
            &WorldState::default(),
        ))
        .unwrap();
        assert!(plain.get("needs").is_none());
    }

    fn door(kind: GateKind) -> Gate {
        Gate {
            every: false,
            unless: Vec::new(),
            during: Vec::new(),
            id: 1,
            kind,
            flags: vec![100, 101],
            item: (kind == GateKind::Key).then_some(8010),
            at: [0.0, 0.0, 0.0],
            front: Some([1.0, 0.0]),
            lever: None,
            boss: None,
            area: None,
            also: Vec::new(),
            text: String::new(),
            source: "test".into(),
            hand: false,
            free: false,
            lift: None,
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
    fn nearness_to_a_lever_does_not_open_the_gate() {
        let g = Gate {
            lever: Some([-14.0, 0.0, 8.0]),
            ..door(GateKind::Lever)
        };
        let s = WorldState::fresh();
        let (inside, outside) = ([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
        assert!(!g.passable_closed(&s, &inside, &outside));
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
        // The ground close behind the leaf is held with it: from there one
        // goes on, away from it, and never back towards it.
        let behind = [-0.4, 0.0, 0.0];
        assert!(g.passable_closed(&s, &behind, &back));
        assert!(!g.passable_closed(&s, &back, &behind));
        assert!(!g.passable_closed(&s, &behind, &front));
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

    #[test]
    fn a_fog_wall_is_walked_into_the_arena_only_until_its_boss_is_beaten() {
        // The arena's way in: the boss stands west, the front is east.
        let entry = Gate {
            flags: vec![10000850],
            boss: Some([-30.0, 0.0, 0.0]),
            ..door(GateKind::Boss)
        };
        let s = WorldState::fresh();
        let (outside, arena) = ([5.0, 0.0, 0.0], [-5.0, 0.0, 0.0]);
        assert!(!entry.open_in(&s));
        assert!(entry.passable_closed(&s, &outside, &arena));
        assert!(!entry.passable_closed(&s, &arena, &outside));
        // Another fog wall of the arena: closed both ways.
        let exit = Gate {
            front: None,
            ..entry.clone()
        };
        assert!(!exit.passable_closed(&s, &outside, &arena));
        assert!(!exit.passable_closed(&s, &arena, &outside));
        // The boss beaten: open.
        assert!(exit.open_in(&WorldState::read([10000850], [])));
        let b = Blocked::of(&exit, "overworld", &s);
        assert_eq!(b.kind, GateKind::Boss);
        assert_eq!(b.boss, Some([-30.0, 0.0, 0.0]));
        assert!(b.item.is_none());
        assert!(b.says.contains("fog wall"));
    }

    #[test]
    fn flooded_ground_is_there_once_drained() {
        let g = Gate {
            flags: vec![21000500],
            front: None,
            ..door(GateKind::Flood)
        };
        let s = WorldState::fresh();
        assert!(!g.open_in(&s));
        assert!(!g.passable_closed(&s, &[0.0; 3], &[1.0, 0.0, 0.0]));
        assert!(g.open_in(&WorldState::read([21000500], [])));
        // As a connection's gate: closed until the flag is on, open
        // without a world state.
        assert!(!g.lets_through(&s));
        assert!(g.lets_through(&WorldState::read([21000500], [])));
        assert!(!g.lets_through(&WorldState::default()));
        // Its area: ground under the surface (at's height) is flooded,
        // ground just under it waded, ground outside the box dry.
        let basin = Gate {
            at: [100.0, 100.0, 470.0],
            area: Some([50.0, 40.0]),
            ..g
        };
        assert!(basin.floods(&[120.0, 130.0, 459.0]));
        assert!(!basin.floods(&[120.0, 130.0, 469.5]));
        assert!(!basin.floods(&[160.0, 130.0, 459.0]));
        assert!(!basin.floods(&[120.0, 130.0, 420.0]));
    }

    #[test]
    fn a_gate_needing_two_key_items_takes_both() {
        // The Grand Lift of Dectus: both medallion halves.
        let lift = Gate {
            item: Some(8105),
            also: vec![8106],
            flags: Vec::new(),
            front: None,
            ..door(GateKind::Key)
        };
        assert_eq!(lift.keys(), vec![8105, 8106]);
        let left = WorldState::read([], [8105]);
        assert!(!lift.lets_through(&WorldState::fresh()));
        assert!(!lift.lets_through(&left));
        assert!(lift.lets_through(&WorldState::read([], [8105, 8106])));
        let mut observed = WorldState::observed();
        observed.count_item(8105, 1);
        observed.count_item(8106, 1);
        assert!(lift.items_held(&observed));
        assert!(!lift.lets_through(&observed));
        // What is said: the half not held yet.
        let b = Blocked::of(&lift, "overworld", &left);
        assert_eq!(b.item, Some(8106));
        assert_eq!(b.item_held, Some(false));
        let both = Blocked::of(&lift, "overworld", &WorldState::read([], [8105, 8106]));
        assert_eq!((both.item, both.item_held), (Some(8105), Some(true)));
        let t = GateTable {
            gates: vec![lift],
            ..Default::default()
        };
        assert_eq!(t.items(), vec![8105, 8106]);
    }

    #[test]
    fn a_strengthened_ash_counts_as_the_ash() {
        assert_eq!([236_000, 236_003, 236_010].map(held_as), [236_000; 3]);
        assert_eq!(
            [236_011, 8_109, 2_008_021].map(held_as),
            [236_011, 8_109, 2_008_021]
        );
    }

    /// A link's gates by search are those a scan of the whole table finds.
    #[test]
    fn a_links_gates_are_found_in_the_sorted_table() {
        let mut t = GateTable::default();
        for n in 0..400u32 {
            t.edges.push((n * 7 % 31, n * 11 % 29, (n % 5) as u16));
        }
        t.edges.sort_unstable();
        t.edges.dedup();
        for a in 0..33 {
            for b in 0..31 {
                let scan: Vec<_> = (t.edges.iter().copied())
                    .filter(|&(u, v, _)| (u, v) == (a, b))
                    .collect();
                assert_eq!(t.on(a, b), scan, "{a} {b}");
            }
        }
        assert!(GateTable::default().on(1, 2).is_empty());
    }

    #[test]
    fn a_gate_of_an_older_file_reads_without_the_new_fields() {
        let g: Gate = serde_json::from_str(
            r#"{"id":1,"kind":"key","flags":[2],"item":8010,"at":[0,0,0],"source":"s"}"#,
        )
        .unwrap();
        assert!(g.also.is_empty() && g.boss.is_none());
        assert_eq!(g.keys(), vec![8010]);
    }
}
