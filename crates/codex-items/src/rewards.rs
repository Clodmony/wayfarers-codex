//! Rewards given by the event scripts (phase B): bosses, NPC gifts and
//! the enemies whose drop an event hands out.
//!
//! The block scripts start the game's shared events (`common_func`, with
//! `2000:6`) and their own (`2000:0`) with arguments. Every call is
//! followed down to concrete argument values ([`scan`]). A reward is an
//! award of an `ItemLotParam_map` row (`2003:4`, `2003:36`); the place is
//! an entity of a map layout (the boss, the NPC, the asset).
//!
//! - **The table** ([`TABLE`]): for each shared event that awards a lot from
//!   its arguments, which argument is the lot and which is the entity (or
//!   the boss-defeated flag). Each row is checked against the event's own
//!   instructions when the game's files are read ([`Row::matches`]): the
//!   lot argument must reach the award, the entity argument a character,
//!   asset or boss instruction, the flag argument a flag check. A row that
//!   no longer matches (a game update) is not used and counted.
//! - **Block events** that award a lot themselves: the entity is the boss
//!   whose defeat the same event handles (`2003:12`), else the character
//!   whose death it waits for (`4:0`), else the entity of its action
//!   button (`3:24`), else a boss found through the flags it waits for.
//! - **Boss flags**: `common.emevd` gives the remembrances and the bosses'
//!   other rewards by a flag of their own (9101: Godrick defeated). The
//!   block event that sets that flag (`2003:66`) and handles a boss's
//!   defeat (`2003:12`) names the boss; a flag set next to more than
//!   [`MAX_BOSSES_PER_FLAG`] bosses is shared (any evergaol) and not used.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::emevd::{Emevd, Event, arg_i32};

/// Where a reward came from, as the page shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// A map treasure (phase A).
    Treasure,
    /// Dropped once by an enemy.
    Enemy,
    Boss,
    /// Given by an NPC.
    Npc,
    /// A map fragment (a treasure whose flag is a `WorldMapPieceParam`'s).
    MapFragment,
    /// Gathered from an asset placed in the map: a plant, a glovewort, a
    /// smithing stone in a wall or on the ground (stage 43).
    Gathering,
}

impl Source {
    pub const ALL: [Source; 6] = [
        Source::Treasure,
        Source::Enemy,
        Source::Boss,
        Source::Npc,
        Source::MapFragment,
        Source::Gathering,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Source::Treasure => "treasure",
            Source::Enemy => "enemy",
            Source::Boss => "boss",
            Source::Npc => "npc",
            Source::MapFragment => "map_fragment",
            Source::Gathering => "gathering",
        }
    }
}

/// The script file an event is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum File {
    /// `common_func.emevd`, started with `2000:6` from any script.
    CommonFunc,
    /// `common.emevd`, its own events started with `2000:0`.
    Common,
}

/// Where a row's reward is placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    /// The entity in this argument (byte offset).
    Entity(usize),
    /// The boss whose defeated flag is in this argument.
    BossFlag(usize),
    /// The event names no place (quest rewards by flag): counted only.
    Nowhere,
}

/// A shared event that awards a lot from its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub event: u32,
    pub file: File,
    /// The arguments (byte offsets) holding lots.
    pub lots: &'static [usize],
    pub at: At,
    pub source: Source,
    /// What the event is, for the census.
    pub what: &'static str,
}

/// Whether an argument can be an entity id. Ids are unsigned: the DLC's
/// `22…` ids are above `i32::MAX` and read as negative numbers here, so
/// only 0 and -1 (none) are left out.
pub fn is_entity(e: i32) -> bool {
    e != 0 && e != -1
}

/// The reward events, read from the player's `common_func` and `common`.
pub const TABLE: [Row; 17] = [
    Row {
        event: 90005110,
        file: File::CommonFunc,
        lots: &[12],
        at: At::Entity(8),
        source: Source::Treasure,
        what: "great rune restored at its Divine Tower (an asset)",
    },
    Row {
        event: 90005300,
        file: File::CommonFunc,
        lots: &[8],
        at: At::Entity(4),
        source: Source::Enemy,
        what: "enemy that drops a lot once when killed",
    },
    Row {
        event: 90005301,
        file: File::CommonFunc,
        lots: &[8],
        at: At::Entity(4),
        source: Source::Enemy,
        what: "enemy that drops a lot once when killed (variant)",
    },
    Row {
        event: 90005390,
        file: File::CommonFunc,
        lots: &[20],
        at: At::Entity(12),
        source: Source::Enemy,
        what: "enemy killed in an area, then a lot",
    },
    Row {
        event: 90005555,
        file: File::CommonFunc,
        lots: &[4],
        at: At::Entity(8),
        source: Source::Treasure,
        what: "item taken at an action button on an asset",
    },
    Row {
        event: 90005632,
        file: File::CommonFunc,
        lots: &[8],
        at: At::Entity(4),
        source: Source::Treasure,
        what: "painting's reward at the place it shows (an asset)",
    },
    Row {
        event: 90005724,
        file: File::CommonFunc,
        lots: &[8],
        at: At::Entity(4),
        source: Source::Enemy,
        what: "NPC or enemy that drops a lot once when killed",
    },
    Row {
        event: 90005750,
        file: File::CommonFunc,
        lots: &[8],
        at: At::Entity(0),
        source: Source::Npc,
        what: "NPC gift or an NPC's belongings, at an action button",
    },
    Row {
        event: 90005768,
        file: File::CommonFunc,
        lots: &[4, 12],
        at: At::Nowhere,
        source: Source::Npc,
        what: "two lots given when flags are set",
    },
    Row {
        event: 90005774,
        file: File::CommonFunc,
        lots: &[4],
        at: At::Nowhere,
        source: Source::Npc,
        what: "lot given when a flag is set (quests)",
    },
    Row {
        event: 90005776,
        file: File::CommonFunc,
        lots: &[8],
        at: At::Nowhere,
        source: Source::Npc,
        what: "lot given when a flag is set",
    },
    Row {
        event: 90005792,
        file: File::CommonFunc,
        lots: &[16],
        at: At::Entity(12),
        source: Source::Enemy,
        what: "invader or NPC that drops a lot once when killed",
    },
    Row {
        event: 90005860,
        file: File::CommonFunc,
        lots: &[16],
        at: At::Entity(8),
        source: Source::Boss,
        what: "field boss",
    },
    Row {
        event: 90005861,
        file: File::CommonFunc,
        lots: &[16],
        at: At::Entity(8),
        source: Source::Boss,
        what: "field boss (variant)",
    },
    Row {
        event: 90005880,
        file: File::CommonFunc,
        lots: &[16],
        at: At::Entity(12),
        source: Source::Boss,
        what: "evergaol boss",
    },
    Row {
        event: 1100,
        file: File::Common,
        lots: &[4, 8],
        at: At::BossFlag(0),
        source: Source::Boss,
        what: "remembrance boss, by its defeated flag",
    },
    Row {
        event: 1200,
        file: File::Common,
        lots: &[4, 8],
        at: At::BossFlag(0),
        source: Source::Boss,
        what: "boss reward, by its defeated flag",
    },
];

pub fn row(file: File, event: u64) -> Option<&'static Row> {
    TABLE
        .iter()
        .find(|r| r.file == file && r.event as u64 == event)
}

/// Instructions that take a lot (bank, id, byte).
const AWARDS: [(i32, i32, usize); 2] = [(2003, 4, 0), (2003, 36, 0)];

/// Instructions that take an entity (bank, id or -1 for any, byte): a
/// boss's defeat, a character's death or state, character and asset
/// commands, an action button, effects on an entity.
const ENTITY_USES: [(i32, i32, usize); 9] = [
    (2003, 12, 0),
    (4, 0, 4),
    (4, 2, 4),
    (4, 14, 4),
    (4, 15, 4),
    (2004, -1, 0),
    (2010, 2, 0),
    (3, 24, 8),
    (2006, -1, 0),
];

/// A flag check: `3:0`, flag at byte 4.
const FLAG_CHECK: (i32, i32, usize) = (3, 0, 4);

fn uses(list: &[(i32, i32, usize)], bank: i32, id: i32, target: usize) -> bool {
    list.iter()
        .any(|&(b, i, t)| b == bank && (i == -1 || i == id) && t == target)
}

/// What an event does with its arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Derived {
    /// Arguments that reach an award.
    pub lots: BTreeSet<usize>,
    /// Arguments that reach an entity instruction.
    pub entities: BTreeSet<usize>,
    /// Arguments that reach a flag check.
    pub flags: BTreeSet<usize>,
}

/// Reads from the event's parameters which argument goes where.
pub fn derive(event: &Event) -> Derived {
    let mut d = Derived::default();
    for (source, bank, id, target) in event.flows() {
        if uses(&AWARDS, bank, id, target) {
            d.lots.insert(source);
        }
        if uses(&ENTITY_USES, bank, id, target) {
            d.entities.insert(source);
        }
        if (bank, id, target) == FLAG_CHECK {
            d.flags.insert(source);
        }
    }
    d
}

impl Row {
    /// Whether the game's event still uses its arguments as the row says.
    pub fn matches(&self, event: &Event) -> bool {
        let d = derive(event);
        let lots: BTreeSet<usize> = self.lots.iter().copied().collect();
        d.lots == lots
            && match self.at {
                At::Entity(a) => d.entities.contains(&a),
                At::BossFlag(a) => d.flags.contains(&a),
                At::Nowhere => true,
            }
    }
}

/// Where a reward is, before the map layouts are read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Where {
    Entity(i32),
    /// A boss found through flags the event checks or the row names.
    BossFlags(Vec<u32>),
    Nowhere,
}

/// How a block event's own award found its entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// A table row.
    Row(u32),
    /// A block event: its boss (`2003:12`).
    BlockBoss,
    /// A block event: the character it waits to die (`4:0`).
    BlockDeath,
    /// A block event: its action button's entity (`3:24`).
    BlockButton,
    /// A block event: a boss through the flags it waits for.
    BlockFlags,
    /// A shared event not in the table, or a `common` event.
    Other,
}

/// One award found in the scripts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reward {
    pub lot: i32,
    /// The block whose script started it (`m60_42_36_00`; `common`).
    pub block: String,
    pub at: Where,
    pub source: Source,
    pub how: How,
    /// The event that awards it (`90005860`, `31032800`).
    pub event: u64,
    /// For a reward whose event names no place: the event flags it waits
    /// for (a talk script or another event sets them).
    pub waits: Vec<u32>,
    /// For a block event that names no boss, death or action button: the
    /// first character its instructions handle (`2004`), else the first
    /// asset (`2005`); the place when no boss is found through its flags.
    pub else_at: Option<(i32, Source)>,
}

/// What [`scan`] found.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub rewards: Vec<Reward>,
    /// Flag → bosses `(entity, block)` whose defeat sets it.
    pub boss_flags: HashMap<u32, BTreeSet<(i32, String)>>,
    /// Boss → the name its health bar shows (`2003:11`, an `NpcName` id).
    pub boss_names: HashMap<i32, i32>,
    /// Flag → the characters and assets of the events that set it: whose
    /// death (`4:0`, `4:15`), defeat (`2003:12`) or action button the
    /// event waits for (events with at most [`MAX_ENTITIES_PER_SETTER`]
    /// of them).
    pub flag_entities: HashMap<u32, BTreeSet<(i32, String)>>,
    /// Table rows that no longer match the game's events.
    pub mismatched: Vec<u32>,
    /// Calls of each table row, and of shared events with an award that
    /// are not in the table.
    pub calls: BTreeMap<String, usize>,
    pub invocations: usize,
    /// The walk stopped at its limit.
    pub truncated: bool,
    /// The health bars and defeats: who is in each boss's fight.
    pub fights: crate::fights::Fights,
}

impl Scan {
    /// The bosses a reward's flags lead to (none when shared or unknown).
    pub fn bosses(&self, flags: &[u32]) -> Vec<(i32, String)> {
        let mut out = BTreeSet::new();
        for f in flags {
            if let Some(b) = self.boss_flags.get(f) {
                let distinct: BTreeSet<i32> = b.iter().map(|x| x.0).collect();
                if distinct.len() <= MAX_BOSSES_PER_FLAG {
                    out.extend(b.iter().cloned());
                }
            }
        }
        out.into_iter().collect()
    }
}

/// A flag set next to more bosses is a shared one (any evergaol boss).
pub const MAX_BOSSES_PER_FLAG: usize = 2;
/// An event that waits for more characters than this and sets a flag
/// tells no single place for it.
pub const MAX_ENTITIES_PER_SETTER: usize = 2;
/// Calls followed at most; the game's scripts have about 18,000.
const MAX_INVOCATIONS: usize = 200_000;
const MAX_DEPTH: usize = 6;

/// A script file: `common_func`, `common` or a block (`m60_42_36_00`).
pub struct Script {
    pub name: String,
    pub emevd: Emevd,
}

struct Walker<'a> {
    files: &'a [Script],
    common_func: Option<usize>,
    common: Option<usize>,
    seen: HashSet<(usize, u64, Vec<u8>)>,
    scan: Scan,
}

impl Walker<'_> {
    fn run(&mut self, file: usize, event: u64, args: Vec<u8>, origin: usize, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        if self.seen.len() >= MAX_INVOCATIONS {
            self.scan.truncated = true;
            return;
        }
        let Some(ev) = self.files[file].emevd.get(event) else {
            return;
        };
        // An event without parameters runs the same whatever it was given.
        let args = if ev.params.is_empty() {
            Vec::new()
        } else {
            args
        };
        if !self.seen.insert((file, event, args.clone())) {
            return;
        }
        self.visit(file, ev, &args, origin);
        for k in 0..ev.instructions.len() {
            let ins = &ev.instructions[k];
            if !matches!((ins.bank, ins.id), (2000, 0 | 6)) {
                continue;
            }
            let a = ev.args_of(k, &args);
            let callee = arg_i32(&a, 4) as u32 as u64;
            let to = match ins.id {
                // A few blocks start an event of their own this way (the
                // Night's Cavalry of the Forbidden Lands).
                6 => self
                    .common_func
                    .filter(|&c| self.files[c].emevd.get(callee).is_some())
                    .or(Some(file)),
                _ => Some(file),
            };
            if let Some(to) = to {
                self.run(
                    to,
                    callee,
                    a.get(8..).unwrap_or(&[]).to_vec(),
                    origin,
                    depth + 1,
                );
            }
        }
    }

    fn visit(&mut self, file: usize, ev: &Event, args: &[u8], origin: usize) {
        let block = self.files[origin].name.clone();
        self.scan.fights.note(&block, ev, args);
        // Flags set next to a boss's defeat.
        let mut sets = Vec::new();
        let mut bosses = Vec::new();
        let mut deaths = Vec::new();
        let mut dead = Vec::new();
        let mut buttons = Vec::new();
        let mut checks = Vec::new();
        let mut awards = Vec::new();
        let (mut chars, mut assets) = (Vec::new(), Vec::new());
        for (k, ins) in ev.instructions.iter().enumerate() {
            // Character and asset commands: the entity comes first.
            if matches!(ins.bank, 2004 | 2005) {
                let e = arg_i32(&ev.args_of(k, args), 0);
                if is_entity(e) {
                    let list = if ins.bank == 2004 {
                        &mut chars
                    } else {
                        &mut assets
                    };
                    list.push(e);
                }
                continue;
            }
            let interesting = matches!(
                (ins.bank, ins.id),
                (2003, 66)
                    | (2003, 12)
                    | (2003, 11)
                    | (4, 0)
                    | (4, 15)
                    | (3, 24)
                    | (3, 0)
                    | (2003, 4)
                    | (2003, 36)
            );
            if !interesting {
                continue;
            }
            let a = ev.args_of(k, args);
            match (ins.bank, ins.id) {
                (2003, 66) if a.get(8) == Some(&1) => sets.push(arg_i32(&a, 4) as u32),
                (2003, 12) => bosses.push(arg_i32(&a, 0)),
                (2003, 11) if a.first() == Some(&1) => {
                    let (boss, name) = (arg_i32(&a, 4), arg_i32(&a, 12));
                    if is_entity(boss) && name > 0 {
                        self.scan.boss_names.entry(boss).or_insert(name);
                    }
                }
                (4, 0) => deaths.push(arg_i32(&a, 4)),
                (4, 15) => dead.push(arg_i32(&a, 4)),
                (3, 24) => buttons.push(arg_i32(&a, 8)),
                (3, 0) => checks.push(arg_i32(&a, 4) as u32),
                (2003, 4) | (2003, 36) => awards.push(arg_i32(&a, 0)),
                _ => {}
            }
        }
        for &f in sets.iter().filter(|&&f| f != 0) {
            for &b in bosses.iter().filter(|&&b| is_entity(b)) {
                self.scan
                    .boss_flags
                    .entry(f)
                    .or_default()
                    .insert((b, block.clone()));
            }
        }
        let near: BTreeSet<i32> = deaths
            .iter()
            .chain(&dead)
            .chain(&bosses)
            .chain(&buttons)
            .copied()
            .filter(|&e| is_entity(e))
            .collect();
        if !near.is_empty() && near.len() <= MAX_ENTITIES_PER_SETTER {
            for &f in sets.iter().filter(|&&f| f != 0) {
                let at = self.scan.flag_entities.entry(f).or_default();
                at.extend(near.iter().map(|&e| (e, block.clone())));
            }
        }
        let kind = if Some(file) == self.common_func {
            Some(File::CommonFunc)
        } else if Some(file) == self.common {
            Some(File::Common)
        } else {
            None
        };
        if let Some(r) = kind.and_then(|k| row(k, ev.id)) {
            if self.scan.mismatched.contains(&r.event) {
                return;
            }
            *self.scan.calls.entry(r.event.to_string()).or_default() += 1;
            let at = match r.at {
                At::Entity(a) => Where::Entity(arg_i32(args, a)),
                At::BossFlag(a) => Where::BossFlags(vec![arg_i32(args, a) as u32]),
                At::Nowhere => Where::Nowhere,
            };
            let waits: Vec<u32> = match r.at {
                At::Nowhere => derive(ev)
                    .flags
                    .into_iter()
                    .map(|a| arg_i32(args, a) as u32)
                    .filter(|&f| f != 0)
                    .collect(),
                _ => Vec::new(),
            };
            for &l in r.lots {
                self.scan.rewards.push(Reward {
                    lot: arg_i32(args, l),
                    block: block.clone(),
                    at: at.clone(),
                    source: r.source,
                    how: How::Row(r.event),
                    event: ev.id,
                    waits: waits.clone(),
                    else_at: None,
                });
            }
            return;
        }
        if awards.is_empty() {
            return;
        }
        let first = |v: &[i32]| v.iter().copied().find(|&e| is_entity(e));
        let mut waits = Vec::new();
        let mut else_at = None;
        let (at, source, how) = if kind.is_some() {
            *self
                .scan
                .calls
                .entry(format!("other {}", ev.id))
                .or_default() += 1;
            waits = checks.iter().copied().filter(|&f| f != 0).collect();
            (Where::Nowhere, Source::Npc, How::Other)
        } else if let Some(e) = first(&bosses) {
            (Where::Entity(e), Source::Boss, How::BlockBoss)
        } else if let Some(e) = first(&deaths) {
            (Where::Entity(e), Source::Enemy, How::BlockDeath)
        } else if let Some(e) = first(&buttons) {
            (Where::Entity(e), Source::Npc, How::BlockButton)
        } else {
            let flags: Vec<u32> = checks.into_iter().filter(|&f| f != 0).collect();
            else_at = first(&chars)
                .map(|e| (e, Source::Enemy))
                .or_else(|| first(&assets).map(|e| (e, Source::Treasure)));
            (Where::BossFlags(flags), Source::Boss, How::BlockFlags)
        };
        for lot in awards {
            self.scan.rewards.push(Reward {
                lot,
                block: block.clone(),
                at: at.clone(),
                source,
                how,
                event: ev.id,
                waits: waits.clone(),
                else_at,
            });
        }
    }
}

/// Follows every call of every script and collects the rewards.
pub fn scan(files: &[Script]) -> Scan {
    let common_func = files.iter().position(|f| f.name == "common_func");
    let common = files.iter().position(|f| f.name == "common");
    let mut w = Walker {
        files,
        common_func,
        common,
        seen: HashSet::new(),
        scan: Scan::default(),
    };
    for r in &TABLE {
        let file = match r.file {
            File::CommonFunc => common_func,
            File::Common => common,
        };
        let ev = file.and_then(|f| files[f].emevd.get(r.event as u64));
        if ev.is_some_and(|e| !r.matches(e)) {
            w.scan.mismatched.push(r.event);
        }
    }
    for (i, f) in files.iter().enumerate() {
        if Some(i) == common_func {
            continue;
        }
        // The game starts events 0 and 50 of each script; the ones without
        // parameters run once as they are.
        for e in &f.emevd.events {
            if e.params.is_empty() || e.id == 0 || e.id == 50 {
                w.run(i, e.id, Vec::new(), i, 0);
            }
        }
    }
    w.scan.invocations = w.seen.len();
    w.scan
}

#[cfg(test)]
mod tests;
