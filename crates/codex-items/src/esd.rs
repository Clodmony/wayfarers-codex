//! Talk scripts (ESD, the files `t<talk id>.esd` of a block's binder
//! `/script/talk/<block>.talkesdbnd.dcx`): what a character's talk does —
//! the shops it opens, the event flags it sets, the lots it hands out.
//!
//! The layout as read from Elden Ring's files (`fsSL`, 64-bit, little
//! endian). After the magic come 4-byte numbers; those read here, by
//! index: 6 the machine header's size (72), 8 and 9 the size (32) and
//! count of the state groups, 10 and 11 of the states (72), 12 and 13 of
//! the conditions (56), 14 and 15 of the command calls (24), 16 and 17 of
//! the command arguments (16). The data starts at `0x6C`; every offset in
//! it counts from there. The tables follow each other in that order after
//! the machine header.
//!
//! - a state group: id, offset of its states, their count, its first state;
//! - a state: index, offset and count of its conditions' offsets, then
//!   offset and count of the commands run on entry, on exit and while in it;
//! - a condition: target state, offset and count of its commands, offset
//!   and count of its sub-conditions' offsets, offset and length of its
//!   expression;
//! - a command call: bank i32, id i32, offset and count of its arguments;
//! - a command argument: offset and length of its expression.
//!
//! An expression is a small stack program ending in `A1`. Read here: a
//! byte below `0x80` is the number `byte - 64`; `82` with four bytes is a
//! 32-bit number; a number followed by `B8` is the state group's own
//! argument of that index; `85` and `86` call a function with one or two
//! arguments, the function's number pushed first (15: the state of an
//! event flag; 236 with 3: how many of a goods item the player holds).
//!
//! Commands by number, as the talk scripts use them: bank 1 runs a
//! command, bank 5 the same with a condition as its first argument, bank 6
//! calls the state group whose id is the command's id, with arguments.
//! `1:11` sets an event flag (flag, state), `1:104` hands out an
//! `ItemLotParam_map` row, `1:19` and `1:149` add a line to the talk's
//! menu (index, its `EventTextForTalk` text), `1:22`, `1:111`, `1:135`,
//! `1:143`, `1:144` and `1:148` open a shop on a range of `ShopLineupParam`
//! rows (first, last).

use std::collections::{BTreeSet, HashSet};

use crate::Result;
use crate::bytes::{i32_at, slice, u64_at};

const DATA: usize = 0x6C;
const MACHINE: usize = 72;
const GROUP: usize = 32;
const STATE: usize = 72;
const CONDITION: usize = 56;
const CALL: usize = 24;
const ARG: usize = 16;
const MAX_COUNT: usize = 1 << 18;
const MAX_ARGS: usize = 64;
const MAX_EXPRESSION: usize = 1 << 12;
const MAX_DEPTH: usize = 8;

pub const BANK_COMMAND: i32 = 1;
pub const BANK_CONDITIONAL: i32 = 5;
pub const BANK_GROUP: i32 = 6;

pub const SET_FLAG: i32 = 11;
pub const AWARD_LOT: i32 = 104;
pub const MENU_LINE: i32 = 19;
pub const MENU_LINE_ITEM: i32 = 149;
pub const SHOP: i32 = 22;
pub const SHOP_REMEMBRANCE: i32 = 111;
pub const SHOP_DRAGON: i32 = 135;
pub const SHOP_DUPLICATE: i32 = 143;
pub const SHOP_PUPPETS: i32 = 144;
pub const SHOP_BOSS_ARMOUR: i32 = 148;

/// One argument of a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    Int(i32),
    /// The argument of that index the command's state group was called with.
    Group(usize),
    /// Any other expression, as its bytes.
    Expr(Vec<u8>),
}

impl Arg {
    fn read(e: &[u8]) -> Arg {
        match e {
            [n, 0xA1] if *n < 0x80 => Arg::Int(*n as i32 - 64),
            [0x82, a, b, c, d, 0xA1] => Arg::Int(i32::from_le_bytes([*a, *b, *c, *d])),
            [n, 0xB8, 0xA1] if (0x40..0x80).contains(n) => Arg::Group((*n - 0x40) as usize),
            _ => Arg::Expr(e.to_vec()),
        }
    }
}

/// The event flags an expression asks for (function 15 with a 32-bit
/// number).
pub fn flags_in(expr: &[u8]) -> Vec<u32> {
    expr.windows(7)
        .filter(|w| w[0] == 0x4F && w[1] == 0x82 && w[6] == 0x85)
        .map(|w| u32::from_le_bytes([w[2], w[3], w[4], w[5]]))
        .collect()
}

/// The goods item an expression counts in the player's inventory
/// (function 236 with item type 3).
pub fn goods_in(expr: &[u8]) -> Option<i32> {
    const HEAD: [u8; 7] = [0x82, 0xEC, 0, 0, 0, 0x43, 0x82];
    expr.windows(12)
        .find(|w| w[..7] == HEAD && w[11] == 0x86)
        .map(|w| i32::from_le_bytes([w[7], w[8], w[9], w[10]]))
}

/// A command of a talk script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// The state group it is in.
    pub group: i32,
    /// [`BANK_COMMAND`] or [`BANK_GROUP`]; a conditional command is a
    /// command with [`Call::condition`].
    pub bank: i32,
    pub id: i32,
    pub condition: Option<Vec<u8>>,
    pub args: Vec<Arg>,
}

impl Call {
    pub fn is(&self, id: i32) -> bool {
        self.bank == BANK_COMMAND && self.id == id
    }
}

/// A talk script: its commands, in the file's order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Esd {
    pub calls: Vec<Call>,
}

fn i64_at(b: &[u8], at: usize) -> Result<i64> {
    Ok(u64_at(b, at)? as i64)
}

/// A count of the file's own tables.
fn count(v: i64, what: &str) -> Result<usize> {
    usize::try_from(v)
        .ok()
        .filter(|&n| n <= MAX_COUNT)
        .ok_or_else(|| format!("bad {what} count {v}"))
}

/// An offset into the data.
fn data(v: i64) -> Result<usize> {
    usize::try_from(v)
        .ok()
        .and_then(|o| o.checked_add(DATA))
        .ok_or_else(|| format!("bad offset {v}"))
}

struct Reader<'a> {
    b: &'a [u8],
    calls_at: usize,
    owner: Vec<i32>,
    seen: HashSet<usize>,
}

impl Reader<'_> {
    /// Marks `n` command calls at data offset `off` as `group`'s.
    fn own(&mut self, off: i64, n: i64, group: i32) -> Result<()> {
        if n <= 0 || off < 0 {
            return Ok(());
        }
        let at = data(off)?;
        let first = at
            .checked_sub(self.calls_at)
            .filter(|d| d % CALL == 0)
            .map(|d| d / CALL)
            .ok_or_else(|| format!("commands at {at:#x} outside their table"))?;
        let n = count(n, "command")?;
        let slots = first
            .checked_add(n)
            .and_then(|end| self.owner.get_mut(first..end))
            .ok_or_else(|| format!("commands at {at:#x} outside their table"))?;
        slots.fill(group);
        Ok(())
    }

    /// A list of condition offsets at data offset `off`.
    fn conditions(&mut self, off: i64, n: i64, group: i32, depth: usize) -> Result<()> {
        if n <= 0 || off < 0 {
            return Ok(());
        }
        if depth > MAX_DEPTH {
            return Err("conditions nested too deep".into());
        }
        let at = data(off)?;
        for k in 0..count(n, "condition")? {
            let c = data(i64_at(self.b, at + 8 * k)?)?;
            // A condition reached twice was read already.
            if !self.seen.insert(c) {
                continue;
            }
            self.own(i64_at(self.b, c + 8)?, i64_at(self.b, c + 16)?, group)?;
            self.conditions(
                i64_at(self.b, c + 24)?,
                i64_at(self.b, c + 32)?,
                group,
                depth + 1,
            )?;
        }
        Ok(())
    }
}

/// Reads the commands of an ESD and the state group each is in.
pub fn parse(b: &[u8]) -> Result<Esd> {
    if b.get(0..4) != Some(b"fsSL") {
        return Err("not a talk script (ESD)".into());
    }
    let int = |i: usize| i32_at(b, 4 + 4 * i);
    for (i, size) in [
        (6, MACHINE),
        (8, GROUP),
        (10, STATE),
        (12, CONDITION),
        (14, CALL),
        (16, ARG),
    ] {
        if int(i)? != size as i32 {
            return Err(format!("unknown ESD layout (size {} at {i})", int(i)?));
        }
    }
    let n = |i: usize, what: &str| count(int(i)? as i64, what);
    let (groups, states, conditions, calls) = (
        n(9, "group")?,
        n(11, "state")?,
        n(13, "condition")?,
        n(15, "command")?,
    );
    let groups_at = DATA + MACHINE;
    let states_at = groups_at + groups * GROUP;
    let calls_at = states_at + states * STATE + conditions * CONDITION;
    let mut r = Reader {
        b,
        calls_at,
        owner: vec![0; calls],
        seen: HashSet::new(),
    };
    for g in 0..groups {
        let o = groups_at + g * GROUP;
        let id = i64_at(b, o)? as i32;
        let first = data(i64_at(b, o + 8)?)?;
        for s in 0..count(i64_at(b, o + 16)?, "state")? {
            let at = first + s * STATE;
            for k in [3, 5, 7] {
                r.own(i64_at(b, at + 8 * k)?, i64_at(b, at + 8 * k + 8)?, id)?;
            }
            r.conditions(i64_at(b, at + 8)?, i64_at(b, at + 16)?, id, 0)?;
        }
    }
    let mut out = Vec::with_capacity(calls);
    for (i, &group) in r.owner.iter().enumerate() {
        let o = calls_at + i * CALL;
        let (bank, id) = (i32_at(b, o)?, i32_at(b, o + 4)?);
        let n = usize::try_from(i64_at(b, o + 16)?)
            .ok()
            .filter(|&n| n <= MAX_ARGS)
            .ok_or_else(|| format!("bad argument count at {o:#x}"))?;
        let mut args = Vec::with_capacity(n);
        if n > 0 {
            let at = data(i64_at(b, o + 8)?)?;
            for k in 0..n {
                let a = at + k * ARG;
                let len = usize::try_from(i64_at(b, a + 8)?)
                    .ok()
                    .filter(|&l| l <= MAX_EXPRESSION)
                    .ok_or_else(|| format!("bad expression length at {a:#x}"))?;
                args.push(slice(b, data(i64_at(b, a)?)?, len)?);
            }
        }
        let (bank, condition, args) = match (bank, args.split_first()) {
            (BANK_CONDITIONAL, Some((c, rest))) => (BANK_COMMAND, Some(c.to_vec()), rest),
            _ => (bank, None, &args[..]),
        };
        out.push(Call {
            group,
            bank,
            id,
            condition,
            args: args.iter().map(|e| Arg::read(e)).collect(),
        });
    }
    Ok(Esd { calls: out })
}

impl Esd {
    /// The numbers an argument of a command can be: its own, or what the
    /// command's state group is called with (followed up the calls).
    pub fn values(&self, call: &Call, arg: usize) -> BTreeSet<i32> {
        let mut out = BTreeSet::new();
        self.collect(call, arg, 0, &mut out);
        out
    }

    fn collect(&self, call: &Call, arg: usize, depth: usize, out: &mut BTreeSet<i32>) {
        match call.args.get(arg) {
            Some(Arg::Int(v)) => {
                out.insert(*v);
            }
            Some(Arg::Group(k)) if depth < MAX_DEPTH => {
                for c in &self.calls {
                    if c.bank == BANK_GROUP && c.id == call.group {
                        self.collect(c, *k, depth + 1, out);
                    }
                }
            }
            _ => {}
        }
    }

    /// The one number an argument is, if it is one.
    pub fn value(&self, call: &Call, arg: usize) -> Option<i32> {
        let v = self.values(call, arg);
        (v.len() == 1).then(|| v.into_iter().next()).flatten()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::bytes::tests::Writer;

    /// An argument for [`build`].
    #[derive(Clone)]
    pub enum A {
        Int(i32),
        Group(u8),
        Expr(Vec<u8>),
    }

    fn expr(a: &A) -> Vec<u8> {
        match a {
            A::Int(v) if (-64..64).contains(v) => vec![(*v + 64) as u8, 0xA1],
            A::Int(v) => [&[0x82][..], &v.to_le_bytes(), &[0xA1]].concat(),
            A::Group(k) => vec![0x40 + k, 0xB8, 0xA1],
            A::Expr(e) => e.clone(),
        }
    }

    /// "Event flag `flag` is set", as the scripts write it.
    pub fn flag_is_set(flag: u32) -> Vec<u8> {
        [
            &[0x4F, 0x82][..],
            &flag.to_le_bytes(),
            &[0x85, 0x41, 0x95, 0xA1],
        ]
        .concat()
    }

    /// "The player holds the goods item `id`".
    pub fn holds_goods(id: i32) -> Vec<u8> {
        [
            &[0x82, 0xEC, 0, 0, 0, 0x43, 0x82][..],
            &id.to_le_bytes(),
            &[0x86, 0xA1],
        ]
        .concat()
    }

    /// A call for [`build`]: bank, id, arguments.
    pub type C = (i32, i32, Vec<A>);

    /// Builds an ESD in the layout [`parse`] reads: state groups
    /// `(id, commands)`, each with one state that runs its commands
    /// `(bank, id, arguments)` on entry, but for the last, which hangs on a
    /// condition of that state.
    pub fn build(groups: &[(i32, Vec<C>)]) -> Vec<u8> {
        let calls: usize = groups.iter().map(|g| g.1.len()).sum();
        let args: usize = groups.iter().flat_map(|g| &g.1).map(|c| c.2.len()).sum();
        let n = groups.len();
        let mut w = Writer::default();
        w.0.extend_from_slice(b"fsSL");
        for v in [1, 1, 1, 0x54, 0, 6, MACHINE, 1, GROUP, n, STATE, n] {
            w.i32(v as i32);
        }
        for v in [CONDITION, n, CALL, calls, ARG, args] {
            w.i32(v as i32);
        }
        w.zeros(DATA - w.len());
        w.zeros(MACHINE);
        let groups_at = w.len();
        w.zeros(n * GROUP);
        let states_at = w.len();
        w.zeros(n * STATE);
        let conditions_at = w.len();
        w.zeros(n * CONDITION);
        let calls_at = w.len();
        w.zeros(calls * CALL);
        let args_at = w.len();
        w.zeros(args * ARG);
        // One offset per condition.
        let offsets_at = w.len();
        for g in 0..n {
            w.u64((conditions_at + g * CONDITION - DATA) as u64);
        }
        let (mut call, mut arg) = (0, 0);
        for (g, (id, commands)) in groups.iter().enumerate() {
            let o = groups_at + g * GROUP;
            w.put_u64(o, *id as u32 as u64);
            w.put_u64(o + 8, (states_at + g * STATE - DATA) as u64);
            w.put_u64(o + 16, 1);
            let s = states_at + g * STATE;
            let on_entry = commands.len().saturating_sub(1);
            w.put_u64(s + 8, (offsets_at + 8 * g - DATA) as u64);
            w.put_u64(s + 16, 1);
            w.put_u64(s + 24, (calls_at + call * CALL - DATA) as u64);
            w.put_u64(s + 32, on_entry as u64);
            let c = conditions_at + g * CONDITION;
            w.put_u64(c + 8, (calls_at + (call + on_entry) * CALL - DATA) as u64);
            w.put_u64(c + 16, (commands.len() - on_entry) as u64);
            w.put_u64(c + 24, u64::MAX);
            for (bank, cid, list) in commands {
                let at = calls_at + call * CALL;
                w.put_i32(at, *bank);
                w.put_i32(at + 4, *cid);
                w.put_u64(at + 8, (args_at + arg * ARG - DATA) as u64);
                w.put_u64(at + 16, list.len() as u64);
                for a in list {
                    let e = expr(a);
                    let (slot, here) = (args_at + arg * ARG, w.len());
                    w.put_u64(slot, (here - DATA) as u64);
                    w.put_u64(slot + 8, e.len() as u64);
                    w.0.extend_from_slice(&e);
                    arg += 1;
                }
                call += 1;
            }
        }
        w.0
    }

    /// A merchant's script: the top group calls a shared one with the shop's
    /// rows; that opens the shop, sets a flag when asked and gives a lot.
    pub fn merchant(first: i32, last: i32) -> Vec<u8> {
        build(&[
            (
                0x7FFF_FFFF,
                vec![(BANK_GROUP, 0x7FFF_FFF0, vec![A::Int(first), A::Int(last)])],
            ),
            (
                0x7FFF_FFF0,
                vec![
                    (BANK_COMMAND, SHOP, vec![A::Group(0), A::Group(1)]),
                    (
                        BANK_CONDITIONAL,
                        SET_FLAG,
                        vec![A::Expr(flag_is_set(400)), A::Int(1_042_369_416), A::Int(1)],
                    ),
                    (BANK_COMMAND, AWARD_LOT, vec![A::Int(100_330)]),
                ],
            ),
        ])
    }

    #[test]
    fn reads_commands_groups_and_arguments() {
        let esd = parse(&merchant(100_500, 100_524)).unwrap();
        assert_eq!(esd.calls.len(), 4);
        let shop = esd.calls.iter().find(|c| c.is(SHOP)).unwrap();
        assert_eq!(shop.group, 0x7FFF_FFF0);
        assert_eq!(shop.args, [Arg::Group(0), Arg::Group(1)]);
        assert_eq!(esd.value(shop, 0), Some(100_500));
        assert_eq!(esd.value(shop, 1), Some(100_524));
        assert_eq!(esd.value(shop, 2), None);
        let set = esd.calls.iter().find(|c| c.is(SET_FLAG)).unwrap();
        assert_eq!(set.args, [Arg::Int(1_042_369_416), Arg::Int(1)]);
        assert_eq!(flags_in(set.condition.as_ref().unwrap()), [400]);
        // The last command hangs on the state's condition.
        let lot = esd.calls.iter().find(|c| c.is(AWARD_LOT)).unwrap();
        assert_eq!((lot.group, esd.value(lot, 0)), (0x7FFF_FFF0, Some(100_330)));
        assert_eq!(esd.calls[0].bank, BANK_GROUP);
    }

    #[test]
    fn an_argument_passed_by_two_callers_has_two_values() {
        let b = build(&[
            (
                1,
                vec![
                    (BANK_GROUP, 2, vec![A::Int(5)]),
                    (BANK_GROUP, 2, vec![A::Int(7)]),
                ],
            ),
            (2, vec![(BANK_COMMAND, SHOP, vec![A::Group(0), A::Int(9)])]),
            // A group that calls itself ends.
            (3, vec![(BANK_GROUP, 3, vec![A::Group(0)])]),
        ]);
        let esd = parse(&b).unwrap();
        let shop = esd.calls.iter().find(|c| c.is(SHOP)).unwrap();
        assert_eq!(esd.values(shop, 0).into_iter().collect::<Vec<_>>(), [5, 7]);
        assert_eq!(esd.value(shop, 0), None);
        let own = esd.calls.iter().find(|c| c.group == 3).unwrap();
        assert!(esd.values(own, 0).is_empty());
    }

    #[test]
    fn expressions_name_flags_and_goods() {
        let both = [
            &flag_is_set(11_109_713)[..10],
            &flag_is_set(11_109_714)[..10],
            &[0x99, 0xA1],
        ]
        .concat();
        assert_eq!(flags_in(&both), [11_109_713, 11_109_714]);
        assert_eq!(goods_in(&holds_goods(8921)), Some(8921));
        assert_eq!(goods_in(&both), None);
        assert!(flags_in(&[0x4F, 0x82, 1]).is_empty());
        assert_eq!(Arg::read(&[0x3F, 0xA1]), Arg::Int(-1));
        assert_eq!(Arg::read(&[0x41, 0xB8, 0xA1]), Arg::Group(1));
    }

    #[test]
    fn damaged_files_give_errors() {
        assert!(parse(b"fsSL").is_err());
        assert!(parse(b"EVD\0 something else entirely").is_err());
        let good = merchant(100_500, 100_524);
        // Another layout (a 32-bit file's sizes).
        let mut other = good.clone();
        other[4 + 4 * 14..8 + 4 * 14].copy_from_slice(&16i32.to_le_bytes());
        assert!(parse(&other).is_err());
        // Cut anywhere, bytes flipped: an error or a result, never a panic.
        for cut in (0..good.len()).step_by(7) {
            let _ = parse(&good[..cut]);
        }
        for i in (4..good.len()).step_by(3) {
            let mut b = good.clone();
            b[i] ^= 0xA5;
            let _ = parse(&b);
        }
    }
}
