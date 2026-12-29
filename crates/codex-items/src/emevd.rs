//! Event scripts (EMEVD, `/event/<block>.emevd.dcx`, `common.emevd.dcx`,
//! `common_func.emevd.dcx`): their events, instructions and parameters.
//!
//! The layout as read from Elden Ring's files (`EVD\0`, 64-bit, little
//! endian). The header holds `(count, offset)` pairs as two u64 each:
//! events at `0x10`, instructions at `0x20`, layers at `0x40`, parameters
//! at `0x50`, the argument data at `0x70` (its length and offset).
//!
//! - an event (0x30 bytes): id u64, instruction count u64, first
//!   instruction (offset into the instructions) u64, parameter count u64,
//!   first parameter (offset into the parameters; -1 without any) u64,
//!   rest behaviour u32;
//! - an instruction (0x20 bytes): bank i32, id i32, argument length u64,
//!   argument offset (into the argument data) u64, layer offset i64;
//! - a parameter (0x20 bytes): instruction index u64, target byte u64,
//!   source byte u64, byte count u32, an id u32. When the event runs, the
//!   `count` bytes at `source` of the arguments it was started with are
//!   copied into the instruction's arguments at `target`.
//!
//! Instructions this module knows by number (bank:id), as the scripts use
//! them: `2000:0` starts an event of the same file, `2000:6` one of
//! `common_func` (arguments: slot i32, event id u32, then the event's
//! arguments); `2003:4` and `2003:36` award an `ItemLotParam_map` row (the
//! lot is the first i32); `2003:12` handles a boss's defeat (entity at 0);
//! `2003:11` shows a boss's health bar (on at 0, entity at 4, its name's
//! `NpcName` id at 12);
//! `2003:66` sets an event flag (flag at 4, state at 8); `3:0` waits for an
//! event flag (flag at 4); `3:24` waits for an action button on an entity
//! (entity at 8); `4:0` waits for a character's death (entity at 4).

use std::collections::HashMap;

use crate::Result;
use crate::bytes::{i32_at, slice, u64_at};

const MAX_EVENTS: usize = 1 << 16;
const MAX_INSTRUCTIONS: usize = 1 << 21;
const MAX_PARAMS: usize = 1 << 20;
const MAX_ARGS: usize = 1 << 12;

#[derive(Clone, Debug, PartialEq)]
pub struct Instruction {
    pub bank: i32,
    pub id: i32,
    pub args: Vec<u8>,
}

impl Instruction {
    pub fn is(&self, bank: i32, id: i32) -> bool {
        self.bank == bank && self.id == id
    }
}

/// Where an event's own arguments go when it runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Param {
    pub instruction: usize,
    pub target: usize,
    pub source: usize,
    pub len: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub id: u64,
    pub instructions: Vec<Instruction>,
    pub params: Vec<Param>,
}

impl Event {
    /// The arguments instruction `k` runs with when the event was started
    /// with `args` (missing bytes read as 0).
    pub fn args_of(&self, k: usize, args: &[u8]) -> Vec<u8> {
        let mut out = self.instructions[k].args.clone();
        for p in self.params.iter().filter(|p| p.instruction == k) {
            for i in 0..p.len {
                if let Some(t) = out.get_mut(p.target + i) {
                    *t = args.get(p.source + i).copied().unwrap_or(0);
                }
            }
        }
        out
    }

    /// For each byte of the event's own arguments that is used: which
    /// instructions (bank, id, target byte) it goes to.
    pub fn flows(&self) -> Vec<(usize, i32, i32, usize)> {
        let mut out: Vec<_> = self
            .params
            .iter()
            .filter_map(|p| {
                let i = self.instructions.get(p.instruction)?;
                Some((p.source, i.bank, i.id, p.target))
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct Emevd {
    pub events: Vec<Event>,
    index: HashMap<u64, usize>,
}

impl Emevd {
    pub fn get(&self, id: u64) -> Option<&Event> {
        self.index.get(&id).map(|&i| &self.events[i])
    }
}

/// An i32 in instruction arguments (0 when they are too short).
pub fn arg_i32(args: &[u8], at: usize) -> i32 {
    i32_at(args, at).unwrap_or(0)
}

fn count_at(b: &[u8], at: usize, max: usize, what: &str) -> Result<usize> {
    let n = u64_at(b, at)?;
    usize::try_from(n)
        .ok()
        .filter(|&n| n <= max)
        .ok_or_else(|| format!("bad {what} count {n}"))
}

fn offset(b: &[u8], at: usize) -> Result<usize> {
    let v = u64_at(b, at)?;
    usize::try_from(v)
        .ok()
        .filter(|&o| o <= b.len())
        .ok_or_else(|| format!("offset {v:#x} at {at:#x} outside the file"))
}

/// Reads an unpacked event script.
pub fn parse(b: &[u8]) -> Result<Emevd> {
    if b.get(0..4) != Some(b"EVD\0") {
        return Err("not an event script".into());
    }
    if b.get(5) != Some(&0xFF) {
        return Err("not a 64-bit event script".into());
    }
    let n_events = count_at(b, 0x10, MAX_EVENTS, "event")?;
    let events_at = offset(b, 0x18)?;
    let n_instr = count_at(b, 0x20, MAX_INSTRUCTIONS, "instruction")?;
    let instr_at = offset(b, 0x28)?;
    let n_params = count_at(b, 0x50, MAX_PARAMS, "parameter")?;
    let params_at = offset(b, 0x58)?;
    let args_len = count_at(b, 0x70, b.len(), "argument byte")?;
    let args_at = offset(b, 0x78)?;
    let args = slice(b, args_at, args_len)?;
    let mut out = Emevd::default();
    for e in 0..n_events {
        let at = events_at + e * 0x30;
        let id = u64_at(b, at)?;
        let n = count_at(b, at + 8, n_instr, "instruction")?;
        // An event without instructions may have -1 there (modding tools
        // write it so).
        let first = if n == 0 { 0 } else { offset(b, at + 0x10)? };
        let np = count_at(b, at + 0x18, n_params, "parameter")?;
        // An event without parameters has -1 there.
        let first_param = if np == 0 { 0 } else { offset(b, at + 0x20)? };
        let mut instructions = Vec::with_capacity(n);
        for k in 0..n {
            let o = instr_at
                .checked_add(first)
                .and_then(|x| x.checked_add(k * 0x20))
                .ok_or("instruction offset overflows")?;
            let bank = i32_at(b, o)?;
            let iid = i32_at(b, o + 4)?;
            let len = count_at(b, o + 8, MAX_ARGS, "argument")?;
            let a = if len == 0 {
                Vec::new()
            } else {
                slice(args, offset(b, o + 0x10)?, len)?.to_vec()
            };
            instructions.push(Instruction {
                bank,
                id: iid,
                args: a,
            });
        }
        let mut params = Vec::with_capacity(np);
        for k in 0..np {
            let o = params_at
                .checked_add(first_param)
                .and_then(|x| x.checked_add(k * 0x20))
                .ok_or("parameter offset overflows")?;
            let p = Param {
                instruction: count_at(b, o, n, "instruction index")?,
                target: count_at(b, o + 8, MAX_ARGS, "target byte")?,
                source: count_at(b, o + 0x10, MAX_ARGS, "source byte")?,
                len: (i32_at(b, o + 0x18)? as u32 as usize).min(MAX_ARGS),
            };
            if p.instruction < n {
                params.push(p);
            }
        }
        out.index.insert(id, out.events.len());
        out.events.push(Event {
            id,
            instructions,
            params,
        });
    }
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::bytes::tests::Writer;

    /// An instruction for [`build`]: bank, id, arguments and the
    /// parameters that fill them `(target, source, len)`.
    pub struct I<'a> {
        pub bank: i32,
        pub id: i32,
        pub args: Vec<u8>,
        pub params: &'a [(usize, usize, usize)],
    }

    /// Instruction arguments from i32 values.
    pub fn ints(v: &[i32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    pub fn i<'a>(bank: i32, id: i32, args: &[i32], params: &'a [(usize, usize, usize)]) -> I<'a> {
        I {
            bank,
            id,
            args: ints(args),
            params,
        }
    }

    /// Builds an event script in the layout [`parse`] reads.
    pub fn build(events: &[(u64, Vec<I>)]) -> Vec<u8> {
        let mut instrs = Writer::default();
        let mut params = Writer::default();
        let mut args = Writer::default();
        let mut heads = Writer::default();
        let mut n_instr = 0u64;
        let mut n_params = 0u64;
        for (id, list) in events {
            let first = instrs.len();
            let first_param = params.len();
            let mut np = 0u64;
            for (k, ins) in list.iter().enumerate() {
                let a = args.len();
                args.0.extend_from_slice(&ins.args);
                args.align(4);
                instrs.i32(ins.bank).i32(ins.id).u64(ins.args.len() as u64);
                instrs.u64(if ins.args.is_empty() { 0 } else { a as u64 });
                instrs.u64(u64::MAX);
                for &(target, source, len) in ins.params {
                    params.u64(k as u64).u64(target as u64).u64(source as u64);
                    params.i32(len as i32).i32(0);
                    np += 1;
                }
            }
            n_instr += list.len() as u64;
            n_params += np;
            heads.u64(*id).u64(list.len() as u64).u64(first as u64);
            let first_param = if np == 0 {
                u64::MAX
            } else {
                first_param as u64
            };
            heads.u64(np).u64(first_param).i32(0).i32(0);
        }
        let events_at = 0x90u64;
        let instr_at = events_at + heads.len() as u64;
        let args_at = instr_at + instrs.len() as u64;
        let params_at = args_at + args.len() as u64;
        let end = params_at + params.len() as u64;
        let mut w = Writer::default();
        w.0.extend_from_slice(b"EVD\0");
        w.0.extend_from_slice(&[0, 0xFF, 1, 0xFF]);
        w.i32(0xCD).i32(end as i32);
        w.u64(events.len() as u64).u64(events_at);
        w.u64(n_instr).u64(instr_at);
        w.u64(0).u64(args_at);
        w.u64(0).u64(args_at);
        w.u64(n_params).u64(params_at);
        w.u64(0).u64(end);
        w.u64(args.len() as u64).u64(args_at);
        w.u64(0).u64(end);
        assert_eq!(w.len(), 0x90);
        w.0.extend_from_slice(&heads.0);
        w.0.extend_from_slice(&instrs.0);
        w.0.extend_from_slice(&args.0);
        w.0.extend_from_slice(&params.0);
        w.0
    }

    /// Field boss of the Church of Elleh's block: event 0 starts common
    /// event 90005860 with the Tree Sentinel and the Golden Halberd's lot.
    pub fn elleh_like() -> Vec<u8> {
        build(&[
            (
                0,
                vec![i(
                    2000,
                    6,
                    &[0, 90005860, 1042360800, 0, 1042360800, 0, 30100, 0],
                    &[],
                )],
            ),
            (
                1042362500,
                vec![
                    i(3, 0, &[0, 0], &[(4, 0, 4)]),
                    i(2003, 36, &[0], &[(0, 4, 4)]),
                ],
            ),
        ])
    }

    #[test]
    fn reads_events_instructions_and_params() {
        let e = parse(&elleh_like()).unwrap();
        assert_eq!(e.events.len(), 2);
        let ev0 = e.get(0).unwrap();
        assert_eq!(ev0.instructions.len(), 1);
        let call = &ev0.instructions[0];
        assert!(call.is(2000, 6));
        assert_eq!(arg_i32(&call.args, 4), 90005860);
        assert_eq!(arg_i32(&call.args, 24), 30100);
        let ev = e.get(1042362500).unwrap();
        assert_eq!(ev.params.len(), 2);
        assert_eq!(
            ev.params[1],
            Param {
                instruction: 1,
                target: 0,
                source: 4,
                len: 4
            }
        );
        assert_eq!(ev.flows(), vec![(0, 3, 0, 4), (4, 2003, 36, 0)]);
        // Started with (flag 77, lot 30100): the award gets the lot.
        let a = ints(&[77, 30100]);
        assert_eq!(arg_i32(&ev.args_of(1, &a), 0), 30100);
        assert_eq!(arg_i32(&ev.args_of(0, &a), 4), 77);
        // Too few arguments read as 0.
        assert_eq!(arg_i32(&ev.args_of(1, &[]), 0), 0);
        assert!(e.get(5).is_none());
    }

    /// An event a mod emptied costs only itself, not the whole script.
    #[test]
    fn an_event_without_instructions_may_start_nowhere() {
        let mut b = build(&[
            (1, vec![]),
            (2, vec![i(2000, 0, &[0, 7], &[])]),
            (3, vec![]),
        ]);
        let heads = u64_at(&b, 0x18).unwrap() as usize;
        let start = |e: usize| heads + e * 0x30 + 0x10;
        for e in [0, 2] {
            b[start(e)..start(e) + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        }
        let read = parse(&b).unwrap();
        assert_eq!(read.events.len(), 3);
        assert!(read.get(1).unwrap().instructions.is_empty());
        assert_eq!(read.get(2).unwrap().instructions.len(), 1);
        // With instructions the start must lie in the file.
        b[start(1)..start(1) + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(parse(&b).is_err());
    }

    #[test]
    fn damaged_scripts_give_errors() {
        assert!(parse(b"EVD\0").is_err());
        assert!(parse(b"MSB something else").is_err());
        let good = elleh_like();
        let mut b32 = good.clone();
        b32[5] = 0;
        assert!(parse(&b32).is_err());
        for cut in (0..good.len()).step_by(5) {
            let _ = parse(&good[..cut]);
        }
        for i in (8..good.len()).step_by(3) {
            let mut b = good.clone();
            b[i] ^= 0xA5;
            let _ = parse(&b);
        }
        // An absurd event count.
        let mut bad = good.clone();
        bad[0x10..0x18].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(parse(&bad).is_err());
    }
}
