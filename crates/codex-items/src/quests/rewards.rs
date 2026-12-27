//! What each questline gives (stage 34): the items, from the item list
//! the game's own files built (`items.json`), tied to the step or the
//! end of the line that gives them.
//!
//! Found by these rules, in this order; the first that holds ties it:
//!
//! 1. the [`TABLE`] of this file (written by hand: the flag of an entry
//!    of the item list, or of a shop's ware, and where in the line it is
//!    given);
//! 2. the entry's flag is one of a **done** end's flags, or one of a
//!    step's: that end or step gives it (an end before a step: what an
//!    end's flags name is what that end gives);
//! 3. an item of the entry is named in a step's or an end's text
//!    (`{g:8158|…}`): the first that names it, if the entry is given by
//!    an NPC of the line or by no NPC the item list knows;
//! 4. given by an NPC of the line (the item list's `who`, or the enemy's
//!    `NpcParam` row named so): a gift is the line's as a whole, an item
//!    dropped by the NPC lies on its body.
//!
//! Stage 72: what the line's own NPC drops (not in the table) is tied to
//! the first end where that NPC dies ([`super::lines::End::dies`]),
//! whatever rules 2 to 4 found: it exists only from then on. It is
//! locked only by the ends where the NPC lives on.
//!
//! Shop stock: a ware the game adds to a shop once a flag is set
//! (`ShopLineupParam`'s release flag, stage 24a) is the line's when that
//! flag is one of the line's steps' or ends' flags, when the table names
//! it, or when a step's text names the item and one of the line's NPCs
//! sells it. A reward that is a bell bearing tells how many wares it
//! opens at the merchant that takes it (the Twin Maiden Husks).
//!
//! A reward of an end is locked by every other end of the line: the
//! first end that holds decides the line.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use super::EndKind;
use super::lines::{Line, When};
use crate::{EntrySource, Item, ItemsFile, category};

/// Where a reward of the [`TABLE`] is given. Steps and ends are counted
/// from 1, as the page shows them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tie {
    Step(usize),
    End(usize),
    /// On the NPC's body: when the NPC dies.
    Dead,
    /// By the line as a whole (no one step).
    Line,
}

#[derive(Clone, Copy, Debug)]
pub enum Fix {
    /// The item list's entry of this flag is the line's, given there.
    At(u32, Tie),
    /// Not a reward of the line: a prerequisite its texts name, or what
    /// another line gives (an entry's flag, or a ware's release flag).
    Not(u32),
    /// The wares a shop adds once this flag is set are the line's.
    Sold(u32, Tie),
    /// The item list's entry of this flag can be had while the condition
    /// holds. For a step that is done only by the pickup itself: such a
    /// step cannot tell when the thing is there. The tie stays. The
    /// condition is that it lies at the entry's own spot, not only that
    /// it was dropped somewhere: when in doubt it waits.
    From(u32, When),
}

use Fix::{At, From, Not, Sold};
use Tie::{Dead, End as E, Step as S};

/// The rewards the rules above would get wrong or miss. Flags are the
/// item list's (an entry's pickup flag) or a ware's release flag; each
/// was looked up in the item list built from game 1.16.1.
pub const TABLE: &[(&str, &[Fix])] = &[
    // The chest at Renna's Rise (the step's text names it).
    ("ranni", &[At(1034517900, S(7))]),
    // His bell bearing and attire lie in his rise once he is dead, with
    // either end; the puppets of the potion's choice join his shop.
    (
        "seluvis",
        &[At(400148, Dead), Sold(11109919, S(3)), Sold(35009326, S(3))],
    ),
    // Gold sign: the insignia, her needle and the stone by the flower;
    // red sign: her prosthesis.
    (
        "millicent",
        &[
            At(400480, E(1)),
            At(400321, E(1)),
            At(400324, E(1)),
            At(400325, E(1)),
            At(400323, E(2)),
        ],
    ),
    // Her hood and robe lie by her at the throne after the dream.
    ("fia", &[At(400339, E(1))]),
    // Gold sign: the Kris, Jerren's attire, the masters' attire and
    // Azur's staff in the library once she has changed; red sign: her
    // bell bearing. Her crown comes either way (the choice's step).
    (
        "sellen",
        &[
            At(400101, E(1)),
            At(400401, E(1)),
            At(400431, E(1)),
            At(400441, E(1)),
            At(14007840, E(1)),
            At(400106, E(2)),
        ],
    ),
    ("jerren", &[At(400400, E(1)), At(400401, E(2))]),
    // His staff lies at his desk in the academy. The scarab comes once he
    // is gone from the church, either way (m60_39_39, event 1039392200).
    ("thops", &[At(400361, E(1)), From(540_206, &[&[3803]])]),
    // Old Albus is there, and hands it over, from the start.
    ("latenna", &[At(1051587800, S(3)), From(400_130, &[&[]])]),
    // D's body in the Hold (m11_10, event 90005750): killed in Limgrave
    // (4043) he lies there, not here. His brother's sword (400348) has two
    // spots, the aqueduct when he is killed (4063) and the throne after
    // his revenge (4067): one condition would free both, so it has none
    // and waits until it is picked up.
    ("d-brother", &[From(400_349, &[&[4048]])]),
    // The finger once he lies at the canyon (m61_52_40, event 2052400700);
    // the other bow and armour (their own flag) only on his body at the
    // road (4265; m61_48_42, event 2048420700).
    (
        "igon",
        &[
            From(400_710, &[&[4267, -4263]]),
            At(400_711, Dead),
            From(400_711, &[&[4263, 4265]]),
        ],
    ),
    // Ensha's attack and what he leaves.
    ("gideon", &[At(11107900, S(3)), At(400490, S(3))]),
    // The hunts' targets leave their things; Bernahl's reward is his
    // line's; the Consort's set lies on her seat.
    (
        "tanith",
        &[
            Not(400291),
            At(400074, S(2)),
            At(1042397500, S(2)),
            At(400075, S(3)),
            At(1039537700, S(3)),
            At(1050567700, S(5)),
            At(400071, S(8)),
        ],
    ),
    ("patches", &[At(39207500, S(4))]),
    (
        "yura",
        &[
            At(1042377700, S(2)),
            At(1035467700, S(3)),
            At(400161, S(3)),
            At(400163, S(4)),
            At(400162, S(5)),
        ],
    ),
    // Everything he leaves in Farum Azula; Vargram's set for the hunt.
    (
        "bernahl",
        &[
            At(400292, E(1)),
            At(400293, E(1)),
            At(400294, E(1)),
            At(400295, E(1)),
            At(11007985, S(3)),
        ],
    ),
    // The finger he drops when killed early.
    ("varre", &[At(400036, Dead)]),
    // His armour comes with the rune.
    ("dung-eater", &[At(400382, E(1))]),
    ("goldmask", &[At(400500, E(1))]),
    // Gold sign: defended, the longbow and the rune; red sign: his
    // things on the body.
    ("ansbach", &[At(400595, S(6)), At(400625, E(1))]),
    // The letter is Ansbach's to give.
    ("freyja", &[Not(400625)]),
    // The maps; Leda's gift for defending him; Falx and the garb are on
    // his body however he dies.
    (
        "hornsent",
        &[
            At(400610, S(1)),
            At(400611, S(2)),
            At(400594, S(3)),
            At(400614, Dead),
        ],
    ),
    // Red sign against the Hornsent: her talisman at the cross.
    ("leda", &[At(400590, S(5))]),
    // The foragers' gifts beside their cookbooks.
    (
        "moore",
        &[
            At(400750, S(3)),
            At(400751, S(3)),
            At(400752, S(3)),
            At(400753, S(3)),
            At(400754, S(3)),
            At(400755, S(3)),
        ],
    ),
    // The prawn is bought, not given.
    ("boggart", &[Not(1036439209)]),
    // Roderika's ashes are her line's first step.
    ("aureliette", &[Not(400190)]),
];

/// Where a reward comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// Given by an NPC (talk or event).
    Gift,
    /// Lying in the world (a chest, a corpse).
    Pickup,
    /// Dropped by the NPC (or an invader) when killed.
    Body,
    /// A boss's reward.
    Boss,
    /// Sold in a shop from then on.
    Shop,
}

/// A bell bearing's stock: who takes it and how many wares it opens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opens {
    pub by: String,
    pub n: usize,
}

/// One reward of a questline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuestReward {
    pub how: How,
    /// Set once it is picked up (the item list's flag); a ware: set once
    /// it is sold out, 0 for a ware sold without limit.
    pub flag: u32,
    pub items: Vec<Item>,
    /// Given by this step (index into the line's steps).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub step: Option<usize>,
    /// Given by this end (index into the line's ends).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub end: Option<usize>,
    /// On the NPC's body.
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub dead: bool,
    /// The ends that rule it out (indices into the line's ends).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub locked_by: Vec<usize>,
    /// It can be had while this holds, whatever its step says (the step
    /// is done by nothing but the pickup itself).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub from: Option<super::Cond>,
    /// Who gives, drops or sells it, in the game's language.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub who: Option<String>,
    /// A ware: its price in runes.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub runes: Option<u32>,
    /// A ware: the flag that puts it in the shop.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub rel: Option<u32>,
    /// A bell bearing: the stock it opens.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub opens: Option<Opens>,
}

impl QuestReward {
    /// The order of the page's groups: steps, ends, the body, the rest.
    fn rank(&self) -> (u8, usize) {
        match (self.step, self.end) {
            (Some(i), _) => (0, i),
            (_, Some(i)) => (1, i),
            _ if self.dead => (2, 0),
            _ => (3, 0),
        }
    }
}

/// What the rewards' build found, for the statistics.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RewardStats {
    pub rewards: usize,
    pub by_how: BTreeMap<String, usize>,
    /// Lines with no reward.
    pub lines_without: Vec<String>,
    /// Flags of the table the item list does not have (`line flag`).
    pub table_not_found: Vec<String>,
}

/// The game's names the rewards need.
pub struct Ctx<'a> {
    pub items: &'a ItemsFile,
    /// `NpcParam` row → `NpcName` id.
    pub npc_names: &'a BTreeMap<i32, i32>,
    /// `EquipParamCustomWeapon` row → its weapon (a lot's weapon of
    /// category 6).
    pub custom_weapons: &'a BTreeMap<i32, i32>,
    /// An NPC's name (`NpcName` id) in the game's language.
    pub name: &'a dyn Fn(i32) -> Option<String>,
}

/// The `{g:8158|…}` placeholders of a text: `(lot category, id)`.
pub(crate) fn named(text: &str) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        let Some(end) = rest[at..].find('}') else {
            break;
        };
        let inner = &rest[at + 1..at + end];
        rest = &rest[at + end + 1..];
        let key = inner.split_once('|').map_or(inner, |(k, _)| k);
        let Some((kind, id)) = key.split_once(':') else {
            continue;
        };
        let Ok(id) = id.parse::<i32>() else { continue };
        let t = match kind {
            "g" => category::LOT_GOODS,
            "w" => category::LOT_WEAPON,
            "p" => category::LOT_ARMOUR,
            "a" => category::LOT_TALISMAN,
            "s" => category::LOT_ASH_OF_WAR,
            _ => continue,
        };
        out.push((t, id));
    }
    out
}

fn positive(when: When) -> impl Iterator<Item = u32> {
    when.iter()
        .flat_map(|all| all.iter())
        .filter(|&&f| f > 0)
        .map(|&f| f as u32)
}

/// The ties of the steps and ends by flag and by name, as indices.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At0 {
    Step(usize),
    End(usize),
    /// The first end where the line's NPC dies (stage 72).
    Died(usize),
    Dead,
    Line,
}

impl At0 {
    fn of(t: Tie) -> At0 {
        match t {
            Tie::Step(n) => At0::Step(n.saturating_sub(1)),
            Tie::End(n) => At0::End(n.saturating_sub(1)),
            Tie::Dead => At0::Dead,
            Tie::Line => At0::Line,
        }
    }
}

/// The rewards of `line`, with the `fixes` of the table.
pub fn for_line(
    line: &Line,
    fixes: &[Fix],
    ctx: &Ctx,
    not_found: &mut Vec<String>,
) -> Vec<QuestReward> {
    let names: BTreeSet<String> = line
        .npcs
        .iter()
        .filter_map(|&id| (ctx.name)(id))
        .chain([line.name.to_string()])
        .collect();
    let npc_ids: BTreeSet<i32> = line.npcs.iter().copied().collect();
    // The line's own NPC (its first, or the line's name) and the first
    // end where it dies.
    let own: BTreeSet<String> = line
        .npcs
        .first()
        .and_then(|&id| (ctx.name)(id))
        .into_iter()
        .chain([line.name.to_string()])
        .collect();
    let died = line.ends.iter().position(|e| e.dies).map(At0::Died);
    // By flag: a done end's flags, then the steps'.
    let mut by_flag: HashMap<u32, At0> = HashMap::new();
    for (i, e) in line.ends.iter().enumerate() {
        if e.kind == EndKind::Done {
            for f in positive(e.when) {
                by_flag.entry(f).or_insert(At0::End(i));
            }
        }
    }
    for (i, s) in line.steps.iter().enumerate() {
        for f in positive(s.done) {
            by_flag.entry(f).or_insert(At0::Step(i));
        }
    }
    // By name: the steps' texts in order, then the ends'.
    let mut by_name: HashMap<(i32, i32), At0> = HashMap::new();
    for (i, s) in line.steps.iter().enumerate() {
        for k in named(s.text) {
            by_name.entry(k).or_insert(At0::Step(i));
        }
    }
    for (i, e) in line.ends.iter().enumerate() {
        for k in named(e.text) {
            by_name.entry(k).or_insert(At0::End(i));
        }
    }
    let fixed = |flag: u32| {
        fixes.iter().find_map(|f| match *f {
            Fix::At(g, t) if g == flag => Some(Some(At0::of(t))),
            Fix::Not(g) if g == flag => Some(None),
            _ => None,
        })
    };
    // A weapon with an affinity names its weapon in the texts.
    let key = |i: &Item| match i.lot_category {
        category::LOT_CUSTOM_WEAPON => (
            category::LOT_WEAPON,
            ctx.custom_weapons.get(&i.id).copied().unwrap_or(i.id),
        ),
        t => (t, i.id),
    };
    let mut out: Vec<(At0, QuestReward)> = Vec::new();
    let mut seen = BTreeSet::new();
    for e in &ctx.items.entries {
        let ours = e.who.as_ref().is_some_and(|w| names.contains(w))
            || e.npc
                .and_then(|n| ctx.npc_names.get(&n))
                .is_some_and(|id| npc_ids.contains(id));
        let anyone = e.who.is_none() && e.npc.is_none();
        let own_body = e.source == EntrySource::Enemy
            && (e.who.as_ref().is_some_and(|w| own.contains(w))
                || e.npc
                    .and_then(|n| ctx.npc_names.get(&n))
                    .is_some_and(|id| line.npcs.first() == Some(id)));
        let at = match fixed(e.flag) {
            Some(Some(at)) => Some(at),
            Some(None) => None,
            None if own_body && died.is_some() => died,
            None => by_flag.get(&e.flag).copied().or_else(|| {
                let name = e
                    .items
                    .iter()
                    .find_map(|i| by_name.get(&key(i)).copied())
                    .filter(|_| ours || (anyone && e.source == EntrySource::Npc));
                name.or(match e.source {
                    _ if !ours => None,
                    EntrySource::Enemy | EntrySource::Boss => Some(At0::Dead),
                    _ => Some(At0::Line),
                })
            }),
        };
        let Some(at) = at else { continue };
        if !seen.insert(e.flag) {
            continue;
        }
        let from = fixes.iter().find_map(|f| match *f {
            Fix::From(g, when) if g == e.flag => Some(super::Cond::from_lists(when)),
            _ => None,
        });
        let how = match e.source {
            EntrySource::Npc => How::Gift,
            EntrySource::Enemy => How::Body,
            EntrySource::Boss => How::Boss,
            EntrySource::Treasure | EntrySource::MapFragment | EntrySource::Gathering => {
                How::Pickup
            }
        };
        out.push((
            at,
            QuestReward {
                how,
                flag: e.flag,
                items: e.items.clone(),
                step: None,
                end: None,
                dead: false,
                locked_by: Vec::new(),
                from,
                who: e.who.clone(),
                runes: None,
                rel: None,
                opens: None,
            },
        ));
    }
    // Shop stock: who sells each shop (not the bell bearings' stocks).
    // The line's NPC first, else the merchant with the fewest shops (not
    // the Twin Maiden Husks, who sell every bell bearing's stock).
    let mut seller: HashMap<i32, (bool, usize, &str)> = HashMap::new();
    for m in &ctx.items.merchants {
        let Some(name) = m.name.as_deref() else {
            continue;
        };
        let rank = (!names.contains(name), m.sells.len(), name);
        for s in m.sells.iter().filter(|s| s.unlock.is_none()) {
            let e = seller.entry(s.shop).or_insert(rank);
            if rank < *e {
                *e = rank;
            }
        }
    }
    let given: BTreeSet<(i32, i32)> = out
        .iter()
        .flat_map(|(_, r)| r.items.iter().map(key))
        .collect();
    for shop in &ctx.items.shops {
        let who = seller.get(&shop.id).map(|s| s.2);
        for w in &shop.wares {
            let Some(rel) = w.release else { continue };
            // Not the line's, or already given by it.
            let not = fixes.iter().any(|f| matches!(*f, Fix::Not(g) if g == rel));
            if not || given.contains(&key(&w.item)) {
                continue;
            }
            let sold_by_line = who.is_some_and(|n| names.contains(n));
            let fix = fixes.iter().find_map(|f| match *f {
                Fix::Sold(g, t) if g == rel => Some(At0::of(t)),
                _ => None,
            });
            let at = fix
                .or_else(|| by_flag.get(&rel).copied())
                .or_else(|| by_name.get(&key(&w.item)).copied().filter(|_| sold_by_line));
            let Some(at) = at else { continue };
            out.push((
                at,
                QuestReward {
                    how: How::Shop,
                    flag: w.stock.unwrap_or(0),
                    items: vec![w.item.clone()],
                    step: None,
                    end: None,
                    dead: false,
                    locked_by: Vec::new(),
                    from: None,
                    who: who.map(str::to_string),
                    runes: (w.runes > 0).then_some(w.runes),
                    rel: Some(rel),
                    opens: None,
                },
            ));
        }
    }
    // The table's flags the item list does not have.
    for f in fixes {
        let missing = match *f {
            Fix::At(flag, _) | Fix::From(flag, _) => {
                !ctx.items.entries.iter().any(|e| e.flag == flag)
            }
            Fix::Sold(rel, _) => !ctx
                .items
                .shops
                .iter()
                .flat_map(|s| &s.wares)
                .any(|w| w.release == Some(rel)),
            Fix::Not(_) => false,
        };
        let flag = match *f {
            Fix::At(g, _) | Fix::Sold(g, _) | Fix::From(g, _) | Fix::Not(g) => g,
        };
        if missing {
            not_found.push(format!("{} {flag}", line.id));
        }
    }
    // Bell bearings: the stock each opens.
    let mut bells: HashMap<(i32, i32), Opens> = HashMap::new();
    for m in &ctx.items.merchants {
        for s in &m.sells {
            let (Some(bell), Some(shop)) =
                (&s.bell, ctx.items.shops.iter().find(|x| x.id == s.shop))
            else {
                continue;
            };
            bells.entry((bell.lot_category, bell.id)).or_insert(Opens {
                by: m.name.clone().unwrap_or_default(),
                n: shop.wares.len(),
            });
        }
    }
    let ends = line.ends.len();
    let mut rewards: Vec<QuestReward> = out
        .into_iter()
        .filter_map(|(at, mut r)| {
            match at {
                At0::Step(i) if i < line.steps.len() => r.step = Some(i),
                At0::End(i) if i < ends => {
                    r.end = Some(i);
                    r.locked_by = (0..ends).filter(|&j| j != i).collect();
                }
                At0::Died(i) if i < ends => {
                    r.end = Some(i);
                    r.locked_by = (0..ends).filter(|&j| !line.ends[j].dies).collect();
                }
                At0::Dead => r.dead = true,
                At0::Line => {}
                // A tie past the line's steps or ends: a fault of the
                // table, found by the unit tests.
                _ => return None,
            }
            r.opens = r
                .items
                .iter()
                .find_map(|i| bells.get(&(i.lot_category, i.id)).cloned());
            Some(r)
        })
        .collect();
    rewards.sort_by_key(QuestReward::rank);
    rewards
}

/// The rewards of every line of `file`, from the hand-written `lines`
/// (their texts' placeholders and flags) and the `table`.
pub fn add(file: &mut super::QuestsFile, lines: &[Line], table: &[(&str, &[Fix])], ctx: &Ctx) {
    let mut stats = RewardStats::default();
    for out in &mut file.lines {
        let Some(line) = lines.iter().find(|l| l.id == out.id) else {
            continue;
        };
        let fixes = table
            .iter()
            .find(|(id, _)| *id == line.id)
            .map_or(&[][..], |(_, f)| *f);
        out.rewards = for_line(line, fixes, ctx, &mut stats.table_not_found);
        if out.rewards.is_empty() {
            stats.lines_without.push(out.id.clone());
        }
        stats.rewards += out.rewards.len();
        for r in &out.rewards {
            let how = serde_json::to_value(r.how)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default();
            *stats.by_how.entry(how).or_default() += 1;
        }
    }
    file.stats.rewards = stats;
}

/// Changes with the table: part of the file's fingerprint.
pub fn stamp() -> String {
    crate::short_hash(&format!("{TABLE:?}"))
}
