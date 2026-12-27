//! Directional action records, evaluated at a single observation. Graph
//! edges and world links use the same stop and completion vocabulary.
//! The input tables stay compact. Only requested directions are expanded.

use super::{Blocked, Gate, GateKind, WorldState};
use crate::coords::MapName;
use crate::paths::{Link, LinkEnd, LinkKind, Point};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Truth {
    Yes,
    No,
    Unknown,
}

impl From<bool> for Truth {
    fn from(value: bool) -> Self {
        if value { Self::Yes } else { Self::No }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Foot,
    Mounted,
    Either,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Front,
    Back,
    Upper,
    Lower,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requirement {
    pub item: u32,
    pub count: u32,
}

/// Common event 90005500. A matching position bit alone is insufficient:
/// it changes before the animation finishes. The busy bit must also clear.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lift {
    pub platform: u32,
    pub position: u32,
    pub moving: u32,
    pub upper: Option<Point>,
    pub lower: Option<Point>,
    /// Stage 67: a lift that moves only once a flag is on. Absent for a
    /// free lift and in older files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activation: Option<Activation>,
    /// Called by walking up to it: it has no lever (event 90005503).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plate: bool,
    /// This ride ends on a ledge in the shaft (`crate::paths`, step_off).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_off: Option<StepOff>,
}

/// How the player leaves a lift that does not stop at the ledge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepOff {
    /// The gap is wider than a step.
    pub run: bool,
    /// The platform's floor on the map: its low and high corner.
    pub deck: [[f32; 2]; 2],
}

impl StepOff {
    pub fn verb(&self) -> &'static str {
        if self.run { "Run off" } else { "Step off" }
    }

    pub fn carries(&self, at: &Point) -> bool {
        let [low, high] = self.deck;
        (low[0]..=high[0]).contains(&at[0]) && (low[1]..=high[1]).contains(&at[1])
    }
}

/// The stop a lift cannot be used from while it is not active.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locked {
    Upper,
    Lower,
    Both,
}

/// What makes a lift work. The lever at the locked stop is switched off
/// until the player has boarded at the other one, which turns the flag on.
/// A lift locked at both stops waits for something else (`text`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activation {
    pub flag: u32,
    pub locked: Locked,
    /// The line for the player, when the locked stop does not say it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

/// Less than this between two points of a lift is one floor, as for the
/// levers (metres).
const LIFT_LEVEL_M: f32 = 4.0;

impl Lift {
    /// Whether two points lie on one floor: no ride between them.
    pub fn level(&self, from: &Point, to: &Point) -> bool {
        (from[2] - to[2]).abs() < LIFT_LEVEL_M
    }

    /// Whether a player who goes from `from` to `to` starts at the upper
    /// stop. The shaft has points at neither stop (a ledge, the pit), so
    /// the nearer stop decides, not the slope of the step.
    pub fn from_upper(&self, from: &Point, to: &Point) -> bool {
        match (self.upper, self.lower) {
            (Some(u), Some(l)) => (from[2] - u[2]).abs() < (from[2] - l[2]).abs(),
            _ => from[2] > to[2],
        }
    }

    /// Whether the platform is seen standing at the floor of `at`.
    pub fn stands_at(&self, at: &Point, state: &WorldState) -> bool {
        let (Some(upper), Some(lower)) = (self.upper, self.lower) else {
            return false;
        };
        let top = (at[2] - upper[2]).abs() < (at[2] - lower[2]).abs();
        let floor = if top { upper } else { lower };
        state.known
            && self.position != 0
            && self.moving != 0
            && !state.flags.contains(&self.moving)
            && state.flags.contains(&self.position) == top
            && (at[2] - floor[2]).abs() < LIFT_LEVEL_M
    }

    /// Whether the lift is not active yet for a player at its upper (or
    /// lower) stop. Unknown state never claims that.
    pub fn inactive(&self, upper: bool, state: &WorldState) -> bool {
        state.known
            && self.activation.as_ref().is_some_and(|a| {
                !state.flags.contains(&a.flag)
                    && match a.locked {
                        Locked::Upper => upper,
                        Locked::Lower => !upper,
                        Locked::Both => true,
                    }
            })
    }
}

impl Activation {
    pub fn says(&self) -> String {
        if !self.text.is_empty() {
            return self.text.clone();
        }
        match self.locked {
            Locked::Upper => "This lift is not active yet. Open it from below.",
            Locked::Lower => "This lift is not active yet. Open it from above.",
            Locked::Both => "This lift is not active yet.",
        }
        .into()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Open,
    Pull,
    Call,
    Wait,
    Board,
    Ride,
    Exit,
    Cross,
    Climb,
    Drop,
    Warp,
    Jump,
    Enter,
    Inspect,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    AnyFlag(Vec<u32>),
    FlagOff(u32),
    Platform {
        position: u32,
        upper: bool,
        moving: u32,
    },
    AtExit,
    OnBoard,
    Moving(u32),
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Phase {
    pub step: Step,
    pub completion: Signal,
    pub instruction: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub entity: u32,
    pub source: String,
    pub approach: LinkEnd,
    /// Directed graph regions, in the maps of approach and exit.
    /// An unplaced stop retains its marker but has no region pair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<[u32; 2]>,
    pub side: Side,
    pub exit: LinkEnd,
    pub control: Option<Point>,
    pub mode: Mode,
    /// Permission for the transition, separate from the first interaction.
    pub predicate: Truth,
    pub items: Vec<Requirement>,
    /// Policy cost in metres, separate from physical walk distance.
    pub cost_m: f32,
    pub phases: Vec<Phase>,
    /// What stands there, for "Go to ..." ("the sending gate"). Empty: the
    /// gate's kind says it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
}

/// The name of a lift whose platforms go round without end: always open,
/// nothing calls it.
pub const ROTATING_LIFT: &str = "the waterwheel";
/// How a lift without a lever is called.
const CALL_PLATE: &str = "Walk up to the lift to call it";
pub const DISMOUNT: &str = "Dismount first.";
pub const MOUNT: &str = "Mount Torrent first.";

impl Action {
    fn new(entity: u32, source: String, approach: LinkEnd, exit: LinkEnd) -> Self {
        Self {
            entity,
            source,
            approach,
            regions: None,
            exit,
            control: None,
            mode: Mode::Foot,
            side: Side::Unknown,
            predicate: Truth::Unknown,
            items: vec![],
            cost_m: 0.,
            phases: vec![],
            place: String::new(),
        }
    }

    fn phase(&mut self, step: Step, completion: Signal, instruction: impl Into<String>) {
        self.phases.push(Phase {
            step,
            completion,
            instruction: instruction.into(),
        });
    }

    fn lift(&mut self, lift: Option<&Lift>, state: &WorldState) {
        let (from, to) = (&self.approach.at, &self.exit.at);
        let upper = lift.map_or(from[2] > to[2], |l| l.from_upper(from, to));
        self.side = if upper { Side::Upper } else { Side::Lower };
        self.predicate = Truth::Unknown;
        if let Some(l) = lift.filter(|l| l.inactive(upper, state))
            && let Some(a) = &l.activation
        {
            self.predicate = Truth::No;
            self.phase(Step::Inspect, Signal::AnyFlag(vec![a.flag]), a.says());
            return;
        }
        let Some(l) = lift.filter(|l| state.known && l.position != 0 && l.moving != 0) else {
            self.phase(
                Step::Inspect,
                Signal::Unknown,
                "Check the lift and its call control at this stop",
            );
            return;
        };
        let at = |upper| Signal::Platform {
            position: l.position,
            upper,
            moving: l.moving,
        };
        let moving = state.flags.contains(&l.moving);
        let present = state.flags.contains(&l.position) == upper;
        self.predicate = Truth::from(present && !moving);
        if !present && !moving {
            self.control = if upper { l.upper } else { l.lower };
            if self.control.is_none() {
                self.predicate = Truth::Unknown;
                self.phase(
                    Step::Inspect,
                    Signal::Unknown,
                    "The lift is away. Check the call control.",
                );
                return;
            }
            self.phase(
                Step::Call,
                Signal::Moving(l.moving),
                if l.plate {
                    CALL_PLATE
                } else {
                    "Call the lift at the lever"
                },
            );
        }
        if !present || moving {
            self.phase(
                Step::Wait,
                at(upper),
                "Wait for the lift to stop at this floor",
            );
        }
        self.phase(Step::Board, Signal::OnBoard, "Board the stationary lift");
        let ride = if upper { "Ride down" } else { "Ride up" };
        if let Some(s) = &l.step_off {
            self.phase(Step::Ride, Signal::AtExit, ride);
            let line = format!("{} at the ledge", s.verb());
            self.phase(Step::Exit, Signal::AtExit, line);
            return;
        }
        self.phase(Step::Ride, at(!upper), ride);
        self.phase(Step::Exit, Signal::AtExit, "Step off at the destination");
    }

    /// A lift that is away, with no walk known to its lever at height `h`:
    /// where the lever is. Told by the stop, so the line stays the same
    /// wherever the player walks.
    pub fn lift_away(&self, h: f32) -> String {
        let stop = match self.side {
            Side::Upper => "upper stop",
            Side::Lower => "lower stop",
            _ => "stop",
        };
        let plate =
            (self.phases.iter()).any(|p| p.step == Step::Call && p.instruction == CALL_PLATE);
        let how = if plate {
            "Walk up to it"
        } else {
            "Call it with the lever"
        };
        // Never "-0".
        let h = h.round() + 0.;
        format!("The lift is away. {how} at the {stop} ({h} m).")
    }

    /// What to do right there. Whether to get on or off the steed first
    /// is said apart from it ([`Self::stance`]), only close by.
    pub fn instruction(&self) -> String {
        self.phases
            .first()
            .map_or_else(|| "Check this passage".into(), |p| p.instruction.clone())
    }

    /// Nothing can be done there yet: the instruction only says why.
    pub fn informs(&self) -> bool {
        self.phases
            .first()
            .is_none_or(|p| matches!(p.step, Step::Inspect | Step::Wait))
    }

    /// Whether it starts with calling a lift.
    pub fn calls(&self) -> bool {
        self.phases.first().is_some_and(|p| p.step == Step::Call)
    }

    /// The steed first, when the action asks for the other stance.
    pub fn stance(&self, state: &WorldState) -> Option<&'static str> {
        match (self.mode, state.mounted.filter(|_| state.live())) {
            _ if self.informs() => None,
            (Mode::Mounted, Some(false)) => Some(MOUNT),
            (Mode::Foot, Some(true)) => Some(DISMOUNT),
            _ => None,
        }
    }

    pub fn descent(
        map: MapName,
        way: &crate::fall::FallWay,
        from: Point,
        to: Point,
        instruction: &str,
    ) -> Self {
        let mut a = Self::new(
            0,
            format!("{} {} edge {} -> {}", way.block, way.kind, way.from, way.to)
                .trim_start()
                .to_owned(),
            LinkEnd { map, at: from },
            LinkEnd {
                map,
                at: way.landing.unwrap_or(to),
            },
        );
        a.side = Side::Upper;
        a.regions = Some([way.from, way.to]);
        a.cost_m = crate::fall::penalty_m(way.depth_m);
        let line = if way.checked() {
            way.via.clone()
        } else if way.via.is_empty() {
            instruction.to_owned()
        } else {
            format!("{instruction} {}", way.via)
        };
        let line = crate::fall::spoken(&line).to_owned();
        use crate::paths::shelf;
        match way.kind.as_str() {
            shelf::HAZARD => a.phase(Step::Inspect, Signal::Unknown, line),
            shelf::RIDGE => {
                a.side = Side::Unknown;
                a.phase(Step::Jump, Signal::AtExit, line);
            }
            crate::fall::JUMP | crate::fall::GAP => {
                if way.depth_m < 0. {
                    a.side = Side::Lower;
                }
                a.phase(Step::Jump, Signal::AtExit, line);
            }
            "staged" => a.phase(Step::Jump, Signal::AtExit, line),
            _ => a.phase(Step::Drop, Signal::AtExit, line),
        }
        a
    }
}

impl Gate {
    pub fn requirements(&self) -> Vec<Requirement> {
        let mut counts = BTreeMap::new();
        for item in self.keys() {
            *counts.entry(item).or_default() += 1;
        }
        counts
            .into_iter()
            .map(|(item, count)| Requirement { item, count })
            .collect()
    }

    pub fn action(&self, map: MapName, from: Point, to: Point, state: &WorldState) -> Action {
        let mut a = Action::new(
            self.id,
            self.source.clone(),
            LinkEnd { map, at: from },
            LinkEnd { map, at: to },
        );
        a.items = self.requirements();
        a.predicate = self.predicate(state);
        if let Some(normal) = self.front {
            let dot = (from[0] - self.at[0]) * normal[0] + (from[1] - self.at[1]) * normal[1];
            a.side = if dot > 0. {
                Side::Front
            } else if dot < 0. {
                Side::Back
            } else {
                Side::Unknown
            };
        }
        if self.asked(&from, &to) {
            a.side = Side::Front;
        }
        if (self.kind == GateKind::Lift || self.lift.is_some())
            && (self.flags.is_empty() || a.predicate == Truth::Yes)
        {
            a.lift(self.lift.as_deref(), state);
            return a;
        }
        // A lower door can also gate a tall ladder. At the top the
        // player cannot use a key or interact with that lower door.
        if matches!(self.kind, GateKind::Key | GateKind::OneWay | GateKind::Door)
            && a.predicate != Truth::Yes
            && from[2] - self.at[2] >= crate::fall::KILLS_FROM_M
            && (to[2] - self.at[2]).abs() <= 3.
        {
            a.side = Side::Upper;
            a.phase(
                Step::Inspect,
                Signal::AnyFlag(self.flags.clone()),
                "Stop here. The door on the floor below is closed.",
            );
            return a;
        }
        if self.kind == GateKind::Ladder {
            a.side = if from[2] > to[2] {
                Side::Upper
            } else {
                Side::Lower
            };
            if self.flags.is_empty() && state.known {
                a.predicate = Truth::Yes
            }
        }
        if self.kind == GateKind::Ladder && state.mounted == Some(true) && a.predicate == Truth::Yes
        {
            a.predicate = Truth::No;
            a.phase(Step::Climb, Signal::AtExit, "Use the ladder");
            return a;
        }
        if a.predicate != Truth::Yes {
            let signal = match (self.kind, self.flags.first()) {
                (_, None) => Signal::Unknown,
                (GateKind::StateOff, Some(f)) => Signal::FlagOff(*f),
                _ => Signal::AnyFlag(self.flags.clone()),
            };
            let line = self.approach(state, &from, &to);
            match self.kind {
                GateKind::Lever | GateKind::Flood => {
                    a.control = self.lever;
                    a.phase(Step::Pull, signal, line);
                }
                GateKind::Boss if self.can_interact(state, &from, &to) => {
                    a.phase(Step::Enter, Signal::AtExit, line)
                }
                GateKind::OneWay
                | GateKind::Door
                | GateKind::Key
                | GateKind::Seal
                | GateKind::Ladder
                    if self.can_interact(state, &from, &to)
                        || (state.known
                            && self.kind == GateKind::Ladder
                            && a.side == Side::Upper) =>
                {
                    a.phase(Step::Open, signal, line)
                }
                _ => a.phase(Step::Inspect, signal, line),
            }
        }
        match self.kind {
            GateKind::Ladder => a.phase(Step::Climb, Signal::AtExit, "Use the ladder"),
            GateKind::Scripted if !self.text.is_empty() => {
                a.phase(Step::Warp, Signal::AtExit, self.says())
            }
            _ => a.phase(Step::Cross, Signal::AtExit, "Continue through the opening"),
        }
        a
    }

    pub fn transition(kind: GateKind, id: u32, at: Point, source: String) -> Self {
        Self {
            every: false,
            unless: Vec::new(),
            during: Vec::new(),
            kind,
            id,
            source,
            at,
            flags: vec![],
            item: None,
            also: vec![],
            front: None,
            lever: None,
            boss: None,
            area: None,
            text: String::new(),
            hand: false,
            free: false,
            lift: None,
        }
    }
}

impl Link {
    /// The direction is explicit even when the serialized link is reversible.
    pub fn action(&self, back: bool, state: &WorldState) -> Option<Action> {
        if back && !self.two_way {
            return None;
        }
        let (from, to) = if back {
            (self.to, self.from)
        } else {
            (self.from, self.to)
        };
        let source = self
            .gate
            .as_ref()
            .map(|g| g.source.clone())
            .unwrap_or_else(|| {
                format!(
                    "{} {} {:?} -> {:?}",
                    self.kind.as_str(),
                    self.entity,
                    self.from,
                    self.to
                )
            });
        let mut a = Action::new(self.entity, source, from, to);
        a.place = match self.kind {
            LinkKind::Lift => "the lift",
            LinkKind::Spring => "the spiritspring",
            LinkKind::Portal => "the sending gate",
            LinkKind::Coffin => "the coffin",
            LinkKind::Descent => "the way down",
            LinkKind::Ride => "the jump on Torrent",
            LinkKind::Warp | LinkKind::Dungeon | LinkKind::Unmapped => "the passage",
        }
        .into();
        a.side = if matches!(self.kind, LinkKind::Lift | LinkKind::Descent) {
            if from.at[2] > to.at[2] {
                Side::Upper
            } else {
                Side::Lower
            }
        } else if back {
            Side::Back
        } else {
            Side::Front
        };
        a.cost_m = self.cost_m();
        if let Some(g) = &self.gate {
            a.items = g.requirements();
            a.predicate = g.predicate(state);
            if g.shut_for_good(state) {
                a.predicate = Truth::No;
                a.phase(Step::Inspect, Signal::Unknown, g.says());
                return Some(a);
            }
            if !g.flags.is_empty() && a.predicate != Truth::Yes {
                a.control = g.lever;
                let use_key = g.kind == GateKind::Key && g.items_held(state);
                a.phase(
                    if use_key { Step::Open } else { Step::Inspect },
                    Signal::AnyFlag(g.flags.clone()),
                    if use_key {
                        "Use the key to activate the waygate".into()
                    } else if self.kind == LinkKind::Descent && g.kind == GateKind::Boss {
                        self.needs
                            .as_ref()
                            .map_or_else(|| g.says(), |n| format!("Requires {n}"))
                    } else {
                        g.says()
                    },
                );
                return Some(a);
            }
            // A spring with its cairn broken still lifts the steed only.
            let ridden = self.kind == LinkKind::Spring;
            if !a.items.is_empty() && (g.flags.is_empty() || ridden) {
                a.predicate = if state.known {
                    Truth::from(g.items_held(state))
                } else {
                    Truth::Unknown
                };
                if a.predicate != Truth::Yes {
                    let says = if ridden {
                        crate::paths::asks::NO_WHISTLE.into()
                    } else {
                        g.says()
                    };
                    a.phase(Step::Inspect, Signal::Unknown, says);
                    return Some(a);
                }
            }
        } else if let Some(needs) = &self.needs {
            a.phase(Step::Inspect, Signal::Unknown, format!("Requires {needs}"));
        }
        let name = self.name.as_deref().unwrap_or("the passage");
        match self.kind {
            LinkKind::Lift if !a.items.is_empty() => {
                a.phase(
                    Step::Board,
                    Signal::OnBoard,
                    "Hoist the medallion at the lift",
                );
                a.phase(Step::Ride, Signal::AtExit, "Ride the lift");
                a.phase(Step::Exit, Signal::AtExit, "Step off at the destination");
            }
            // It never stands still: its platforms pass each floor one after
            // the other, and between two of them the shaft is open.
            LinkKind::Lift if self.name.as_deref() == Some(ROTATING_LIFT) => {
                a.place = ROTATING_LIFT.into();
                a.phase(
                    Step::Board,
                    Signal::OnBoard,
                    if from.at[2] > to.at[2] {
                        "Wait until a platform is level with the floor, step on and ride down"
                    } else {
                        "Wait until a platform is level with the floor, step on and ride up"
                    },
                );
                a.phase(Step::Exit, Signal::AtExit, "Step off at the destination");
            }
            LinkKind::Lift => a.lift(self.gate.as_ref().and_then(|g| g.lift.as_deref()), state),
            LinkKind::Spring => {
                a.mode = Mode::Mounted;
                let descending = from.at[2] > to.at[2];
                a.side = if descending { Side::Upper } else { Side::Lower };
                // Stance changes the instruction, not whether a known
                // spring is usable. Never override a seal's predicate.
                if self.needs.is_none()
                    && self.gate.is_none()
                    && state.known
                    && state.mounted.is_some()
                {
                    a.predicate = Truth::Yes;
                }
                a.phase(
                    Step::Jump,
                    Signal::AtExit,
                    if descending {
                        "Land in the spiritspring"
                    } else {
                        "Jump in the spiritspring"
                    },
                );
            }
            LinkKind::Descent => {
                // A hand-listed passage joins its two ends. It is never a
                // straight fall between them (e.g. the ledges of Nokron).
                if self.needs.is_none() && self.gate.is_none() && state.known {
                    a.predicate = Truth::Yes;
                }
                a.phase(
                    Step::Inspect,
                    Signal::AtExit,
                    self.descent_instruction(back),
                );
            }
            LinkKind::Portal => a.phase(Step::Warp, Signal::AtExit, "Use the sending gate"),
            LinkKind::Coffin => a.phase(Step::Warp, Signal::AtExit, "Rest in the coffin"),
            LinkKind::Warp => a.phase(Step::Warp, Signal::AtExit, name),
            LinkKind::Ride => {
                a.mode = Mode::Mounted;
                a.phase(Step::Jump, Signal::AtExit, name);
            }
            LinkKind::Dungeon | LinkKind::Unmapped => a.phase(
                Step::Inspect,
                Signal::Unknown,
                format!("Check the way through {name}"),
            ),
        }
        if state.live() && a.predicate == Truth::Yes && self.needs.is_some() {
            a.cost_m = self.cost_without_requirements();
        }
        if a.predicate == Truth::Unknown
            && self.needs.is_none()
            && self.gate.is_none()
            && matches!(
                self.kind,
                LinkKind::Warp | LinkKind::Portal | LinkKind::Coffin
            )
        {
            a.phases.insert(
                0,
                Phase {
                    step: Step::Inspect,
                    completion: Signal::Unknown,
                    instruction: "This way may be closed. Check whether it is active.".into(),
                },
            );
        }
        Some(a)
    }

    pub(crate) fn descent_instruction(&self, back: bool) -> &str {
        // A fall read from the game's events has words of its own.
        if self.entity != 0
            && let Some(words) = &self.name
        {
            return words;
        }
        let depth = (self.from.at[2] - self.to.at[2]) * if back { -1. } else { 1. };
        if depth.abs() < 1. {
            "Go through the doorway."
        } else if depth >= crate::fall::KILLS_FROM_M {
            "The intermediate landings are unverified. Do not jump straight down."
        } else if depth >= crate::fall::HURTS_FROM_M {
            "Check the landing first. This drop can cost health."
        } else if depth > 0. {
            "Check the landing before going down."
        } else {
            "Follow the way up."
        }
    }

    /// Keep verified transit as an explicit Via. A platform at the
    /// other end grants no reverse trip and a sealed spring needs a
    /// separate observation. Unknown requirements only explain a stop.
    pub fn available(&self, back: bool, state: &WorldState) -> bool {
        if !state.known || (back && !self.two_way) {
            return false;
        }
        // Leyndell has its lifts twice, before and after the fire.
        let lift = self.gate.as_ref().and_then(|g| g.lift.as_ref());
        if lift.is_some_and(|l| crate::paths::other_city(l.platform, state)) {
            return false;
        }
        if !state.live() {
            let (from, to) = if back {
                (&self.to.at, &self.from.at)
            } else {
                (&self.from.at, &self.to.at)
            };
            return self.gate.as_ref().is_none_or(|g| {
                if self.kind == LinkKind::Spring && !g.items_held(state) {
                    return false;
                }
                g.lets_through(state)
                    || (g.lift.is_some() && g.passable_closed(state, from, to))
                    // A plan leads through a boss like through his fog.
                    || (self.kind == LinkKind::Warp
                        && g.kind == GateKind::Boss
                        && !g.shut_for_good(state))
            });
        }
        let Some(a) = self.action(back, state) else {
            return false;
        };
        if a.predicate != Truth::Yes {
            return false;
        }
        matches!(
            self.kind,
            LinkKind::Lift
                | LinkKind::Descent
                | LinkKind::Spring
                | LinkKind::Ride
                | LinkKind::Portal
                | LinkKind::Warp
                | LinkKind::Coffin
        )
    }

    pub fn allowed_direction(&self, state: &WorldState) -> Option<Self> {
        let forward = self.available(false, state);
        let back = self.available(true, state);
        if !forward && !back {
            return None;
        }
        let mut l = self.clone();
        if !forward {
            std::mem::swap(&mut l.from, &mut l.to);
        }
        l.two_way = forward && back;
        if state.live() {
            l.needs = None;
        }
        Some(l)
    }

    pub fn stop(&self, back: bool, state: &WorldState) -> Option<Blocked> {
        if self.available(back, state) {
            return None;
        }
        let a = self.action(back, state)?;
        let kind = match self.kind {
            LinkKind::Lift => GateKind::Lift,
            LinkKind::Descent => GateKind::Descent,
            _ => GateKind::Scripted,
        };
        let mut b = Blocked::of(
            self.gate.as_ref().unwrap_or(&Gate::transition(
                kind,
                self.entity,
                a.approach.at,
                a.source.clone(),
            )),
            a.approach.map.as_str(),
            state,
        );
        b.at = a.approach.at;
        b.inactive = self.inactive(back, state);
        if state.live() || self.inactive(back, state) || self.kind == LinkKind::Descent {
            b.says = a.instruction()
        }
        b.action = Some(Box::new(a));
        Some(b)
    }

    /// Whether this direction is a lift that is not active yet (stage 67):
    /// unlike a lift that is away, the player cannot call it from here.
    pub fn inactive(&self, back: bool, state: &WorldState) -> bool {
        let (from, to) = if back {
            (&self.to.at, &self.from.at)
        } else {
            (&self.from.at, &self.to.at)
        };
        self.gate
            .as_ref()
            .is_some_and(|g| g.inactive(state, from, to))
    }

    /// The connection without its directions over a lift that is not
    /// active yet.
    pub fn without_inactive(&self, state: &WorldState) -> Option<Self> {
        let forward = !self.inactive(false, state);
        let back = self.two_way && !self.inactive(true, state);
        if !forward && !back {
            return None;
        }
        let mut l = self.clone();
        if !forward {
            std::mem::swap(&mut l.from, &mut l.to);
        }
        l.two_way = forward && back;
        Some(l)
    }
}

fn end_key(end: LinkEnd) -> (MapName, [u32; 3]) {
    (
        end.map,
        end.at.map(|x| if x == 0. { 0 } else { x.to_bits() }),
    )
}

/// Prefer a conditional record to its unguarded twin, including a reverse
/// direction encoded in another row. Never collapse adjacent lift shafts.
pub(crate) fn directions(links: &[Link]) -> Vec<[bool; 2]> {
    let mut order: Vec<_> = (0..links.len()).collect();
    order.sort_by_key(|&i| (links[i].gate.is_none(), links[i].needs.is_none()));
    let mut seen = HashSet::new();
    let mut allowed = vec![[false; 2]; links.len()];
    for i in order {
        let l = &links[i];
        let key = |a, b| (l.entity, end_key(a), end_key(b));
        allowed[i] = [
            seen.insert(key(l.from, l.to)),
            l.two_way && seen.insert(key(l.to, l.from)),
        ];
    }
    allowed
}

pub fn deduplicate(links: &mut Vec<Link>) {
    links.sort_by_key(|l| (l.gate.is_none(), l.needs.is_none()));
    let mut allowed = directions(links).into_iter();
    links.retain_mut(|l| {
        let [forward, reverse] = allowed.next().unwrap();
        if !forward && reverse {
            std::mem::swap(&mut l.from, &mut l.to);
        }
        l.two_way = forward && reverse;
        forward || reverse
    });
}

#[cfg(test)]
mod tests;
