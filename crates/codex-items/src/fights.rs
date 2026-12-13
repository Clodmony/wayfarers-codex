//! Who is in a boss fight: every health bar the game's event scripts show
//! for it, in the order they show it.
//!
//! A boss's reward names one entity (stage 11). The fight can have more:
//! a second form with a row of its own (Rennala, Radagon and the Elden
//! Beast), a new name on the same character (Godfrey, then Hoarah Loux),
//! a partner (the Valiant Gargoyles), several in a row (Fia's champions),
//! or two that share one bar (the Godskin Duo). The scripts say all of it:
//!
//! - `2003:11` shows a health bar: the entity, the bar's slot and the
//!   name (`NpcName`). The event that shows it first checks the fight's
//!   own flag (`1003:2`, `1003:101`, `1003:1`, `3:0`), the flag the defeat
//!   sets;
//! - the event that hands out the defeat (`2003:12`) sets that flag
//!   (`2003:66` or `2003:69`), and kills who is left (`2004:4`): for a duo
//!   with one shared bar these are its two members.
//!
//! So a fight is: the bars of the reward's entity, and the bars of the
//! same block whose event checks a flag the entity's defeat sets. Bars of
//! one event stand together; a later event is a later phase.

use std::collections::{BTreeMap, BTreeSet};

use crate::emevd::{Event, arg_i32};
use crate::rewards::{MAX_BOSSES_PER_FLAG, is_entity};

/// One health bar shown by one run of an event.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    /// The block whose script shows it (`m14_00_00_00`).
    pub block: String,
    pub event: u64,
    pub entity: i32,
    pub slot: u8,
    /// `NpcName` text (0: the character's own name).
    pub name: i32,
    /// The flags the event checks.
    pub checks: Vec<u32>,
}

/// One run of an event that hands out a boss's defeat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defeat {
    pub block: String,
    pub bosses: Vec<i32>,
    /// The flags it sets.
    pub flags: Vec<u32>,
    /// The characters it kills with the boss.
    pub kills: Vec<i32>,
}

/// One of a fight: a health bar, or a character that shares one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub entity: i32,
    /// `NpcName` text of its bar (0: none).
    pub name: i32,
    /// 1 for the bars the fight starts with, 2 for those of the next
    /// event that shows new ones, and so on.
    pub phase: u8,
    pub slot: u8,
    /// No bar of its own: it shares the bar of the fight (a duo's member).
    pub shares: bool,
}

/// A fight can have this many health bars and members (the game's largest
/// has five).
pub const MAX_MEMBERS: usize = 8;
/// More characters killed with the boss than this are its helpers, not a
/// duo's members.
const MAX_SHARING: usize = 3;

/// The health bars and defeats of every script, collected by the reward
/// walk ([`crate::rewards::scan`]).
#[derive(Clone, Debug, Default)]
pub struct Fights {
    pub bars: Vec<Bar>,
    pub defeats: Vec<Defeat>,
}

impl Fights {
    /// Notes what one run of `ev` (with its arguments filled in) shows
    /// and defeats. `block` is the script that started it.
    pub fn note(&mut self, block: &str, ev: &Event, args: &[u8]) {
        let mut shown: Vec<(i32, u8, i32)> = Vec::new();
        let mut checks = Vec::new();
        let mut sets = Vec::new();
        let mut bosses = Vec::new();
        let mut kills = Vec::new();
        for (k, ins) in ev.instructions.iter().enumerate() {
            let wanted = matches!(
                (ins.bank, ins.id),
                (2003, 11 | 12 | 66 | 69) | (2004, 4) | (1003, 1 | 2 | 101) | (3, 0)
            );
            if !wanted {
                continue;
            }
            let a = ev.args_of(k, args);
            match (ins.bank, ins.id) {
                (2003, 11) if a.first() == Some(&1) => {
                    let (entity, slot) = (arg_i32(&a, 4), arg_i32(&a, 8) as u8);
                    if is_entity(entity) && !shown.iter().any(|s| s.0 == entity && s.1 == slot) {
                        shown.push((entity, slot, arg_i32(&a, 12).max(0)));
                    }
                }
                (2003, 12) => bosses.push(arg_i32(&a, 0)),
                (2003, 66 | 69) if a.get(8) == Some(&1) => sets.push(arg_i32(&a, 4) as u32),
                (2004, 4) => kills.push(arg_i32(&a, 0)),
                (1003, 1 | 2 | 101) | (3, 0) => checks.push(arg_i32(&a, 4) as u32),
                _ => {}
            }
        }
        checks.retain(|&f| f != 0);
        checks.sort_unstable();
        checks.dedup();
        for (entity, slot, name) in shown {
            self.bars.push(Bar {
                block: block.to_string(),
                event: ev.id,
                entity,
                slot,
                name,
                checks: checks.clone(),
            });
        }
        bosses.retain(|&b| is_entity(b));
        if !bosses.is_empty() {
            sets.retain(|&f| f != 0);
            kills.retain(|&e| is_entity(e));
            self.defeats.push(Defeat {
                block: block.to_string(),
                bosses,
                flags: sets,
                kills,
            });
        }
    }

    /// Every entity a fight could name: to keep their parts when the map
    /// layouts are read.
    pub fn entities(&self) -> BTreeSet<i32> {
        self.bars
            .iter()
            .map(|b| b.entity)
            .chain(self.defeats.iter().flat_map(|d| d.kills.iter().copied()))
            .collect()
    }

    /// The one name every health bar of a block's own script has, if they
    /// all have the same (the two Erdtree Avatars of the Mountaintops, whose
    /// bar is shown for a third entity).
    pub fn only_name(&self, block: &str) -> Option<i32> {
        let mut names = self
            .bars
            .iter()
            .filter(|b| b.block == block && b.name > 0)
            .map(|b| b.name);
        let first = names.next()?;
        names.all(|n| n == first).then_some(first)
    }

    /// Flags set next to more bosses than one fight has: "a boss was
    /// defeated", not this boss's.
    fn shared_flags(&self) -> BTreeSet<u32> {
        let mut by_flag: BTreeMap<u32, BTreeSet<i32>> = BTreeMap::new();
        for d in &self.defeats {
            for &f in &d.flags {
                by_flag.entry(f).or_default().extend(&d.bosses);
            }
        }
        by_flag
            .into_iter()
            .filter(|(_, b)| b.len() > MAX_BOSSES_PER_FLAG)
            .map(|(f, _)| f)
            .collect()
    }

    /// The fight of the boss a reward names (`entities`: usually one), in
    /// the order the game shows it. Empty when the scripts show no bar.
    pub fn of(&self, entities: &[i32]) -> Vec<Member> {
        let shared = self.shared_flags();
        let defeats: Vec<&Defeat> = self
            .defeats
            .iter()
            .filter(|d| d.bosses.iter().any(|b| entities.contains(b)))
            .collect();
        let flags: BTreeSet<(&str, u32)> = defeats
            .iter()
            .flat_map(|d| d.flags.iter().map(|&f| (d.block.as_str(), f)))
            .filter(|(_, f)| !shared.contains(f))
            .collect();
        let mut bars: Vec<&Bar> = self
            .bars
            .iter()
            .filter(|b| {
                entities.contains(&b.entity)
                    || b.checks
                        .iter()
                        .any(|&f| flags.contains(&(b.block.as_str(), f)))
            })
            .collect();
        // By event; of one event the reward's own boss first.
        bars.sort_by_key(|b| (b.event, !entities.contains(&b.entity), b.slot));
        let mut out: Vec<Member> = Vec::new();
        let mut phase = 0u8;
        let mut last_event = None;
        for b in bars {
            if out.iter().any(|m| m.entity == b.entity && m.name == b.name) {
                continue;
            }
            if last_event != Some(b.event) {
                last_event = Some(b.event);
                phase = phase.saturating_add(1);
            }
            out.push(Member {
                entity: b.entity,
                name: b.name,
                phase,
                slot: b.slot,
                shares: false,
            });
        }
        // One bar and a few characters killed with it: they share it.
        let mut sharing: Vec<i32> = Vec::new();
        for &k in defeats.iter().flat_map(|d| &d.kills) {
            if !sharing.contains(&k) && !out.iter().any(|m| m.entity == k) {
                sharing.push(k);
            }
        }
        if out.len() == 1 && (2..=MAX_SHARING).contains(&sharing.len()) {
            out.extend(sharing.into_iter().map(|entity| Member {
                entity,
                name: 0,
                phase: 1,
                slot: 0,
                shares: true,
            }));
        }
        out.truncate(MAX_MEMBERS);
        out
    }
}

#[cfg(test)]
mod tests;
