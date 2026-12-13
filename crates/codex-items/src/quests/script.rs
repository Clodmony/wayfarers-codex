//! Which event flags show or hide a character: the paths through the
//! game's event scripts that end with the character switched on or off.
//!
//! An event that places an NPC reads flags and then switches the
//! character on or off (`2004:5`). [`shown`] walks every path through such
//! an event, deciding each flag it reads both ways, and returns the flag
//! combinations that leave the character on, as short as they can be
//! without touching a combination that leaves it off.
//!
//! Instructions this module knows by number (bank:id), as the scripts use
//! them:
//!
//! - conditions into a group (banks below 100; the group is the first
//!   byte: 0 waits, positive groups are "and", negative "or"): `3:0` an
//!   event flag (state at 1, flag at 4), `3:1` a range of flags (state at
//!   1, first at 4, last at 8), `0:0` another group (wanted state at 1,
//!   group at 2); every other condition is something the flags do not
//!   tell (where the player is, the time of day, a character's death);
//! - `1000:0` waits for a group (state at 0, group at 1); `1000:1`/`2`/
//!   `101` skip lines, end or go to a label by a group (lines, end kind or
//!   label at 0, state at 1, group at 2) and `1000:7`/`8`/`107` by a group
//!   as it was at the last wait; `1000:3` skips lines, `1000:4` ends,
//!   `1000:103` goes to a label; `1000:5`/`6`/`105`/`109`/`111` and
//!   `1000:10`/`11`/`108` skip, end or go by comparing two numbers
//!   (comparison at 1, the numbers at 4 and 8);
//! - `1003:0` waits for a flag (state at 0, flag at 4); `1003:1`/`2`/`101`
//!   skip, end or go by a flag (state at 1, flag at 4), `1003:3`/`4`/`103`
//!   by a range of flags; `1003:12`/`13`/`14` by whose world it is (the
//!   player's own is 0, at 1);
//! - `1014:n` is label `n`; bank 1001 only waits;
//! - `2004:5` switches a character on or off (entity at 0, on at 4).
//!
//! A wait whose condition does not hold ends the path there: the flags
//! are taken as they are now. So does a jump to a label the event does
//! not have (the game's scripts have a few). A jump this module does not know makes the
//! event not understood (`None`): its character is then listed without
//! conditions and marked as not sure.

use std::collections::BTreeMap;

use crate::emevd::{Event, Instruction};

/// What a path decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Atom {
    /// An event flag is on.
    Flag(u32),
    /// A range of flags, by the scripts' state number: 0 all off, 1 all
    /// on, 2 one or more on, 3 one or more off.
    Range(u8, u32, u32),
    /// Something the flags do not tell (numbered within the event).
    Other(u32),
}

/// One thing that must hold: an atom and whether it is wanted true.
pub type Literal = (Atom, bool);

/// When a character is shown: one of the lists holds, each list in full.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// Empty with `always`: nothing hides the character.
    pub any: Vec<Vec<Literal>>,
    /// No path switches the character off.
    pub always: bool,
    /// Conditions the flags do not tell were left out: the character may
    /// be hidden although a list holds.
    pub unsure: bool,
}

const MAX_STEPS: usize = 300_000;
const MAX_PATHS: usize = 4_096;
const MAX_LABEL: u8 = 30;

type Assign = BTreeMap<Atom, bool>;

#[derive(Clone)]
struct Path {
    pc: usize,
    assign: Assign,
    /// The groups' conditions so far: an atom and its wanted state, or a
    /// value already known.
    groups: BTreeMap<i8, Vec<Term>>,
    /// The groups' values at the last wait.
    compiled: BTreeMap<i8, bool>,
    /// The character: `None` untouched.
    on: Option<bool>,
}

#[derive(Clone, Copy)]
enum Term {
    Atom(Atom, bool),
    Value(bool),
}

fn byte(a: &[u8], at: usize) -> u8 {
    a.get(at).copied().unwrap_or(0)
}

fn u32_at(a: &[u8], at: usize) -> u32 {
    a.get(at..at + 4)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn i32_at(a: &[u8], at: usize) -> i32 {
    u32_at(a, at) as i32
}

/// A group's value under what the path decided, or the atom to decide
/// next. An empty group holds.
fn group_value(terms: &[Term], group: i8, assign: &Assign) -> Result<bool, Atom> {
    let or = group < 0;
    let mut open = None;
    for t in terms {
        let v = match *t {
            Term::Value(v) => v,
            Term::Atom(a, want) => match assign.get(&a) {
                Some(&v) => v == want,
                None => {
                    open.get_or_insert(a);
                    continue;
                }
            },
        };
        if or && v {
            return Ok(true);
        }
        if !or && !v {
            return Ok(false);
        }
    }
    match open {
        Some(a) => Err(a),
        None => Ok(!or || terms.is_empty()),
    }
}

enum Jump {
    Skip(usize),
    Goto(u8),
    End,
}

fn label_after(ins: &[Instruction], pc: usize, label: u8) -> Option<usize> {
    if label > MAX_LABEL {
        return None;
    }
    ins.iter()
        .enumerate()
        .skip(pc + 1)
        .find(|(_, i)| i.is(1014, label as i32))
        .map(|(k, _)| k + 1)
}

fn compare(kind: u8, signed: bool, l: u32, r: u32) -> Option<bool> {
    let (l, r) = if signed {
        (l as i32 as i64, r as i32 as i64)
    } else {
        (l as i64, r as i64)
    };
    Some(match kind {
        0 => l == r,
        1 => l != r,
        2 => l > r,
        3 => l < r,
        4 => l >= r,
        5 => l <= r,
        _ => return None,
    })
}

/// The paths of an event's instructions (its arguments already put in)
/// for the character `entity`: what each decided and how the character
/// ended. `None` when the event is not understood or has too many paths.
fn paths(ins: &[Instruction], entity: u32) -> Option<Vec<(Assign, Option<bool>)>> {
    let mut out = Vec::new();
    let mut stack = vec![Path {
        pc: 0,
        assign: Assign::new(),
        groups: BTreeMap::new(),
        compiled: BTreeMap::new(),
        on: None,
    }];
    let mut steps = 0usize;
    while let Some(mut p) = stack.pop() {
        loop {
            steps += 1;
            if steps > MAX_STEPS || out.len() + stack.len() > MAX_PATHS {
                return None;
            }
            let Some(i) = ins.get(p.pc) else {
                out.push((p.assign, p.on));
                break;
            };
            let a = &i.args[..];
            // Decides `atom` both ways: the other way goes on the stack.
            macro_rules! decide {
                ($atom:expr) => {{
                    let atom = $atom;
                    let mut other = p.clone();
                    other.assign.insert(atom, false);
                    stack.push(other);
                    p.assign.insert(atom, true);
                    continue;
                }};
            }
            // Jumps when `cond` holds; an end closes the path.
            macro_rules! jump {
                ($jump:expr, $cond:expr) => {{
                    if !$cond {
                        p.pc += 1;
                        continue;
                    }
                    match $jump {
                        Jump::Skip(n) => p.pc += 1 + n,
                        // A label the event does not have: nothing more runs.
                        Jump::Goto(l) => match label_after(ins, p.pc, l) {
                            Some(pc) => p.pc = pc,
                            None => {
                                out.push((p.assign, p.on));
                                break;
                            }
                        },
                        Jump::End => {
                            out.push((p.assign, p.on));
                            break;
                        }
                    }
                    continue;
                }};
            }
            let other = Atom::Other(p.pc as u32);
            match (i.bank, i.id) {
                // A condition into a group.
                (bank, id) if (0..100).contains(&bank) => {
                    let group = byte(a, 0) as i8;
                    let term = match (bank, id) {
                        (0, 0) => {
                            let src = byte(a, 2) as i8;
                            let terms = p.groups.get(&src).map_or(&[][..], |t| &t[..]);
                            match group_value(terms, src, &p.assign) {
                                Ok(v) => Term::Value(v == (byte(a, 1) == 1)),
                                Err(atom) => decide!(atom),
                            }
                        }
                        (3, 0) => Term::Atom(Atom::Flag(u32_at(a, 4)), byte(a, 1) == 1),
                        (3, 1) => {
                            Term::Atom(Atom::Range(byte(a, 1), u32_at(a, 4), u32_at(a, 8)), true)
                        }
                        _ => Term::Atom(other, true),
                    };
                    if group != 0 {
                        p.groups.entry(group).or_default().push(term);
                        p.pc += 1;
                        continue;
                    }
                    // A wait: goes on only if the condition holds now.
                    let holds = match term {
                        Term::Value(v) => v,
                        Term::Atom(atom, want) => match p.assign.get(&atom) {
                            Some(&v) => v == want,
                            None => decide!(atom),
                        },
                    };
                    p.compiled = p
                        .groups
                        .iter()
                        .filter_map(|(&g, t)| Some((g, group_value(t, g, &p.assign).ok()?)))
                        .collect();
                    p.groups.clear();
                    if !holds {
                        out.push((p.assign, p.on));
                        break;
                    }
                    p.pc += 1;
                }
                (1014, _) | (1001, _) => p.pc += 1,
                (1000, 0) => {
                    let group = byte(a, 1) as i8;
                    let terms = p.groups.get(&group).map_or(&[][..], |t| &t[..]);
                    let v = match group_value(terms, group, &p.assign) {
                        Ok(v) => v,
                        Err(atom) => decide!(atom),
                    };
                    p.groups.clear();
                    if v != (byte(a, 0) == 1) {
                        out.push((p.assign, p.on));
                        break;
                    }
                    p.pc += 1;
                }
                (1000, id @ (1 | 2 | 101 | 7 | 8 | 107)) => {
                    let group = byte(a, 2) as i8;
                    let v = if matches!(id, 7 | 8 | 107) {
                        match p.compiled.get(&group) {
                            Some(&v) => v,
                            None => match p.assign.get(&other) {
                                Some(&v) => v,
                                None => decide!(other),
                            },
                        }
                    } else {
                        let terms = p.groups.get(&group).map_or(&[][..], |t| &t[..]);
                        match group_value(terms, group, &p.assign) {
                            Ok(v) => v,
                            Err(atom) => decide!(atom),
                        }
                    };
                    let j = match id {
                        1 | 7 => Jump::Skip(byte(a, 0) as usize),
                        2 | 8 => Jump::End,
                        _ => Jump::Goto(byte(a, 0)),
                    };
                    jump!(j, v == (byte(a, 1) == 1))
                }
                (1000, 3) => p.pc += 1 + byte(a, 0) as usize,
                (1000, 4) => {
                    out.push((p.assign, p.on));
                    break;
                }
                (1000, 103) => match label_after(ins, p.pc, byte(a, 0)) {
                    Some(pc) => p.pc = pc,
                    None => {
                        out.push((p.assign, p.on));
                        break;
                    }
                },
                (1000, id @ (5 | 6 | 105 | 109 | 111 | 10 | 11 | 108)) => {
                    let signed = !matches!(id, 10 | 11 | 108);
                    let v = compare(byte(a, 1), signed, u32_at(a, 4), u32_at(a, 8))?;
                    let j = match id {
                        5 | 10 | 109 => Jump::Skip(byte(a, 0) as usize),
                        6 | 11 | 111 => Jump::End,
                        _ => Jump::Goto(byte(a, 0)),
                    };
                    jump!(j, v)
                }
                (1003, 0) => {
                    let atom = Atom::Flag(u32_at(a, 4));
                    let v = match p.assign.get(&atom) {
                        Some(&v) => v,
                        None => decide!(atom),
                    };
                    p.groups.clear();
                    if v != (byte(a, 0) == 1) {
                        out.push((p.assign, p.on));
                        break;
                    }
                    p.pc += 1;
                }
                (1003, id @ (1 | 2 | 101 | 3 | 4 | 103)) => {
                    let (atom, want) = if matches!(id, 1 | 2 | 101) {
                        (Atom::Flag(u32_at(a, 4)), byte(a, 1) == 1)
                    } else {
                        (Atom::Range(byte(a, 1), u32_at(a, 4), u32_at(a, 8)), true)
                    };
                    let v = match p.assign.get(&atom) {
                        Some(&v) => v,
                        None => decide!(atom),
                    };
                    let j = match id {
                        1 | 3 => Jump::Skip(byte(a, 0) as usize),
                        2 | 4 => Jump::End,
                        _ => Jump::Goto(byte(a, 0)),
                    };
                    jump!(j, v == want)
                }
                // Whose world: the player's own.
                (1003, id @ (12..=14)) => {
                    let j = match id {
                        12 => Jump::Skip(byte(a, 0) as usize),
                        13 => Jump::Goto(byte(a, 0)),
                        _ => Jump::End,
                    };
                    jump!(j, byte(a, 1) == 0)
                }
                // Jumps by something the flags do not tell: both ways.
                (1003, 5 | 6 | 105) | (1004, 0) | (1003..=1005, 200..) => {
                    let v = match p.assign.get(&other) {
                        Some(&v) => v,
                        None => decide!(other),
                    };
                    let j = match i.id {
                        5 | 0 => Jump::Skip(byte(a, 0) as usize),
                        6 => Jump::End,
                        _ => Jump::Goto(byte(a, 0)),
                    };
                    jump!(j, v)
                }
                (1000..=1013, _) => return None,
                (2004, 5) => {
                    if u32_at(a, 0) == entity && a.len() >= 5 {
                        p.on = Some(byte(a, 4) == 1);
                    }
                    p.pc += 1;
                }
                _ => p.pc += 1,
            }
        }
    }
    Some(out)
}

fn clashes(a: &Assign, b: &Assign) -> bool {
    a.iter().any(|(k, v)| b.get(k).is_some_and(|w| w != v))
}

/// A range literal as one wanted true: a range that must not hold is the
/// opposite state (0 all off ↔ 2 one on, 1 all on ↔ 3 one off).
fn literal(atom: Atom, want: bool) -> Literal {
    match atom {
        Atom::Range(state, lo, hi) if !want && state < 4 => {
            (Atom::Range([2, 3, 0, 1][state as usize], lo, hi), true)
        }
        _ => (atom, want),
    }
}

/// When the instructions `ins` of an event (its arguments put in, see
/// [`Event::args_of`]) leave the character `entity` shown. `None` when
/// the event is not understood.
pub fn shown(ins: &[Instruction], entity: u32) -> Option<Shown> {
    let paths = paths(ins, entity)?;
    let (off, on): (Vec<_>, Vec<_>) = paths.into_iter().partition(|(_, on)| *on == Some(false));
    if off.is_empty() {
        return Some(Shown {
            always: true,
            ..Shown::default()
        });
    }
    let mut any: Vec<Assign> = Vec::new();
    for (mut c, _) in on {
        // Drop what does not keep it apart from a path that hides the
        // character: first what the flags do not tell, then the rest.
        let mut keys: Vec<Atom> = c.keys().copied().collect();
        keys.sort_by_key(|k| !matches!(k, Atom::Other(_)));
        for k in keys {
            let v = c.remove(&k);
            if !off.iter().all(|(d, _)| clashes(&c, d))
                && let Some(v) = v
            {
                c.insert(k, v);
            }
        }
        if !any.contains(&c) {
            any.push(c);
        }
    }
    // A list that holds whenever a shorter one does adds nothing.
    let keep: Vec<Assign> = any
        .iter()
        .filter(|c| {
            !any.iter()
                .any(|o| o.len() < c.len() && o.iter().all(|(k, v)| c.get(k) == Some(v)))
        })
        .cloned()
        .collect();
    let mut unsure = false;
    let any = keep
        .into_iter()
        .map(|c| {
            c.into_iter()
                .filter(|(k, _)| {
                    let other = matches!(k, Atom::Other(_));
                    unsure |= other;
                    !other
                })
                .map(|(k, v)| literal(k, v))
                .collect()
        })
        .collect();
    Some(Shown {
        any,
        always: false,
        unsure,
    })
}

/// The instructions of `event` as it runs with `args`.
pub fn with_args(event: &Event, args: &[u8]) -> Vec<Instruction> {
    (0..event.instructions.len())
        .map(|k| Instruction {
            bank: event.instructions[k].bank,
            id: event.instructions[k].id,
            args: event.args_of(k, args),
        })
        .collect()
}

/// The characters `ins` switches on or off (`2004:5`).
pub fn switched(ins: &[Instruction]) -> Vec<u32> {
    let mut out: Vec<u32> = ins
        .iter()
        .filter(|i| i.is(2004, 5) && i.args.len() >= 5)
        .map(|i| u32_at(&i.args, 0))
        .filter(|&e| e != 0)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The event an instruction starts: `(in common_func, id, its arguments)`.
pub fn started(i: &Instruction) -> Option<(bool, u64, &[u8])> {
    if !(i.is(2000, 0) || i.is(2000, 6)) || i.args.len() < 8 {
        return None;
    }
    Some((i.id == 6, i32_at(&i.args, 4) as u32 as u64, &i.args[8..]))
}
