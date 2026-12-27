//! What blocks a route's items (the item gates): the reviewed gates the
//! item build writes into `items.json` (`gates`, and each entry's gate
//! ids), read against the event flags and the key items the player's game
//! has now. A gate clears itself here, with no page open; the page and the
//! game's banner only show what this module says.
//!
//! A gate whose state was not read shows nothing: "locked" is never a
//! guess. An item no gate is known for says nothing either.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::logbook::catalog::Cond;

/// How a gate blocks. Only [`Kind::Lock`] keeps the player out: such a
/// stop goes last in "Best order". For the others a walk there helps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Shut until something is done or held: a seal, a key, a boss before it.
    Lock,
    /// A door that opens from its other side only, with another way in.
    Door,
    /// An enemy carries it.
    Drop,
    /// A boss's reward.
    Boss,
    /// Only there at night.
    Night,
    /// A kind of a newer list: never shown.
    #[serde(other)]
    Unknown,
}

impl Kind {
    pub fn locks(self) -> bool {
        self == Kind::Lock
    }
}

/// One gate of the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gate {
    pub id: String,
    pub kind: Kind,
    /// For a route stop and the banner: at most [`SAYS_MAX`] characters.
    /// Names no person and no boss.
    pub says: String,
    /// The same with names, once one of `met` is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says_named: Option<String>,
    /// For the item's details, in a sentence or two.
    pub how: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how_named: Option<String>,
    /// One of these is on: the player has met who the named texts name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub met: Vec<u32>,
    /// Open when one of these lists is on in full.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<Vec<u32>>,
    /// Open too when so many of one of these key items are held: `[id, n]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<[u32; 2]>,
    /// An area far ahead: named in the item's details, never on a stop.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub far: bool,
    /// The kind's tag on the page's stop says it all: no line under it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tag_only: bool,
}

/// The longest `says`: a line of the game's banner.
pub const SAYS_MAX: usize = 60;

/// What the game has now, of what [`ItemGates::watch`] asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Observed {
    pub flags: BTreeSet<u32>,
    /// Key item to how many are held.
    pub items: BTreeMap<u32, u32>,
}

/// What to read in the game, sorted.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Watch {
    pub flags: Vec<u32>,
    pub items: Vec<u32>,
}

/// The gates' state for the page (`/api/items/gates`, the event `gates`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct State {
    /// Whether the game was read. If not, both lists are empty.
    pub known: bool,
    /// The gates not open now, by id.
    pub closed: Vec<String>,
    /// The gates whose named texts may be shown.
    pub met: Vec<String>,
    /// The route followed, and the item flags of its stops from before
    /// stops carried them, by the waypoint's id: found by their spot and
    /// name ([`crate::itemstops`]), here only, so that the page and the
    /// banner speak of the same items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stops: BTreeMap<u32, Vec<u32>>,
}

/// What a route stop says ([`ItemGates::mark`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub gate: String,
    pub kind: Kind,
    pub says: String,
}

/// The gates and which items each blocks.
#[derive(Default)]
pub struct ItemGates {
    gates: Vec<Gate>,
    /// An item's flag to its gates, the first to pass first.
    of: HashMap<u32, Vec<usize>>,
    watch: std::sync::Arc<Watch>,
}

impl ItemGates {
    /// From `items.json`. A list from before the gates has none.
    pub fn read(bytes: &[u8]) -> ItemGates {
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            gates: Vec<Gate>,
            entries: Vec<Entry>,
        }
        #[derive(Deserialize)]
        struct Entry {
            flag: u32,
            #[serde(default)]
            gates: Vec<String>,
        }
        let Ok(file) = serde_json::from_slice::<File>(bytes) else {
            return ItemGates::default();
        };
        let at: HashMap<&str, usize> = file
            .gates
            .iter()
            .enumerate()
            .map(|(i, g)| (g.id.as_str(), i))
            .collect();
        let of = file
            .entries
            .iter()
            .filter(|e| !e.gates.is_empty())
            .map(|e| {
                let ids = e.gates.iter().filter_map(|id| at.get(id.as_str()).copied());
                (e.flag, ids.collect())
            })
            .collect();
        let sorted = |s: BTreeSet<u32>| s.into_iter().collect();
        let watch = Watch {
            flags: sorted(
                file.gates
                    .iter()
                    .flat_map(|g| g.flags.iter().flatten().chain(&g.met))
                    .copied()
                    .collect(),
            ),
            items: sorted(
                file.gates
                    .iter()
                    .flat_map(|g| &g.items)
                    .map(|i| i[0])
                    .collect(),
            ),
        };
        ItemGates {
            gates: file.gates,
            of,
            watch: std::sync::Arc::new(watch),
        }
    }

    pub fn watch(&self) -> std::sync::Arc<Watch> {
        self.watch.clone()
    }

    fn open(g: &Gate, now: &Observed) -> bool {
        g.flags
            .iter()
            .any(|all| !all.is_empty() && all.iter().all(|f| now.flags.contains(f)))
            || g.items
                .iter()
                .any(|[id, n]| now.items.get(id).is_some_and(|held| held >= n))
    }

    fn met(g: &Gate, now: &Observed) -> bool {
        g.met.iter().any(|f| now.flags.contains(f))
    }

    pub fn state(&self, now: Option<&Observed>) -> State {
        let Some(now) = now else {
            return State::default();
        };
        let ids = |keep: &dyn Fn(&Gate) -> bool| {
            self.gates
                .iter()
                .filter(|g| g.kind != Kind::Unknown && keep(g))
                .map(|g| g.id.clone())
                .collect()
        };
        State {
            known: true,
            closed: ids(&|g| !Self::open(g, now)),
            met: ids(&|g| Self::met(g, now)),
            ..State::default()
        }
    }

    /// What a stop on the items `flags` says: the first gate still closed
    /// of an item not picked up yet. One such item with no gate closed
    /// makes the stop worth the walk, and says nothing; one that is only
    /// dropped, say, goes before one that is locked.
    pub fn mark(
        &self,
        flags: &[u32],
        picked: &dyn Fn(u32) -> bool,
        now: Option<&Observed>,
    ) -> Option<Mark> {
        let now = now?;
        let mut mine: Option<&Gate> = None;
        for f in flags.iter().filter(|&&f| !picked(f)) {
            let g = self
                .of
                .get(f)?
                .iter()
                .map(|&i| &self.gates[i])
                .find(|g| !g.far && g.kind != Kind::Unknown && !Self::open(g, now))?;
            if mine.is_none_or(|m| m.kind.locks() && !g.kind.locks()) {
                mine = Some(g);
            }
        }
        mine.map(|g| Mark {
            gate: g.id.clone(),
            kind: g.kind,
            says: g
                .says_named
                .as_ref()
                .filter(|_| Self::met(g, now))
                .unwrap_or(&g.says)
                .clone(),
        })
    }
}

// --- the quests' rewards --------------------------------------------------------

#[derive(Deserialize)]
struct QuestsList {
    #[serde(default)]
    lines: Vec<Line>,
}

#[derive(Deserialize)]
struct Line {
    #[serde(default)]
    met: Cond,
    #[serde(default)]
    dead: Vec<u32>,
    #[serde(default)]
    steps: Vec<Step>,
    #[serde(default)]
    ends: Vec<End>,
    #[serde(default)]
    rewards: Vec<Reward>,
}

#[derive(Deserialize)]
struct Step {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    done: Cond,
}

#[derive(Deserialize)]
struct End {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    when: Cond,
}

#[derive(Clone, Deserialize)]
struct Reward {
    #[serde(default)]
    how: String,
    #[serde(default)]
    flag: u32,
    step: Option<usize>,
    end: Option<usize>,
    #[serde(default)]
    dead: bool,
    #[serde(default)]
    locked_by: Vec<usize>,
    /// It can be had while this holds, whatever its step says.
    from: Option<Cond>,
}

/// The quests' rewards (`quests.json`) with what each is tied to, by the
/// page's rule (web/quests.js `rewardReady`): enough to tell when a stop
/// the page marked as waiting on a quest waits no more.
#[derive(Default)]
pub struct QuestTies {
    lines: Vec<Line>,
    of: HashMap<u32, Vec<(usize, Reward)>>,
}

impl QuestTies {
    pub fn read(bytes: &[u8]) -> QuestTies {
        let lines =
            serde_json::from_slice::<QuestsList>(bytes).map_or_else(|_| vec![], |q| q.lines);
        let mut of: HashMap<u32, Vec<(usize, Reward)>> = HashMap::new();
        for (i, l) in lines.iter().enumerate() {
            for r in l.rewards.iter().filter(|r| r.how != "shop" && r.flag != 0) {
                of.entry(r.flag).or_default().push((i, r.clone()));
            }
        }
        QuestTies { lines, of }
    }

    /// Whether a stop on the items `flags` still waits on a quest with the
    /// flags that are `on`: every item not picked up is a reward whose tie
    /// is not reached (or out of reach).
    pub fn waits(&self, flags: &[u32], on: &dyn Fn(u32) -> bool) -> bool {
        let mut left = flags.iter().filter(|&&f| !on(f)).peekable();
        left.peek().is_some()
            && left.all(|f| {
                self.of
                    .get(f)
                    .is_some_and(|ties| !ties.iter().any(|(l, r)| ready(&self.lines[*l], r, on)))
            })
    }
}

fn ready(l: &Line, r: &Reward, on: &dyn Fn(u32) -> bool) -> bool {
    if let Some(from) = &r.from {
        return from.holds(on);
    }
    let must = |s: &Step| s.kind != "optional";
    let mut done: Vec<bool> = l.steps.iter().map(|s| s.done.holds(on)).collect();
    let mut later = false;
    for i in (0..l.steps.len()).rev().filter(|&i| must(&l.steps[i])) {
        done[i] |= later;
        later |= done[i];
    }
    let end = l.ends.iter().position(|e| e.when.holds(on));
    let dead = l.dead.iter().any(|&f| on(f));
    if let Some(e) = r.end {
        return end.is_some_and(|at| at == e || !r.locked_by.contains(&at));
    }
    if let Some(i) = r.step {
        let own = done.get(i).copied().unwrap_or(false);
        let before = r.how != "body"
            && l.steps
                .iter()
                .zip(&done)
                .take(i)
                .all(|(s, &d)| d || !must(s));
        // A line that failed or went another way gives no more of its steps.
        let over = match end {
            Some(at) => l.ends[at].kind != "done",
            None => dead,
        };
        return own || (before && !over);
    }
    if r.dead {
        return dead;
    }
    // The line as a whole: once it is met.
    end.is_some() || dead || done.iter().any(|&d| d) || l.met.holds(on)
}

#[cfg(test)]
mod tests;
