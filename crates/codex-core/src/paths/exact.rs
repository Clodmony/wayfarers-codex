//! The network calculated on the game's own ground: in the 256 m squares its
//! table names it replaces everything else, with the hand corrections made
//! for the old one. Every leg in it was judged exactly as it stands, start,
//! end and direction, by a body that moves as the game's does. So nothing
//! here rounds a point, pulls two legs into one or turns one round.
//!
//! A table holds points, legs and words only, no shapes. It counts only on
//! the graph file it was made for; without it the old network stays.

use super::{Graph, LEAP_COST_M, NodeIndex, NoteKind, Point, Ways};
use crate::store::MapName;
use crate::ways::GateTable;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Edge of a square in metres.
const SQUARE_M: f32 = 256.;
/// A fall lower than this is a step of the walk and gets no words (metres).
const STEP_M: f32 = 1.;
/// What a running jump costs on top, in metres: the finder's own price, so
/// the mod prefers what it preferred.
const JUMP_M: f32 = 10.;
/// What a step of each class costs on top: metres a step, and metres for each
/// metre of it. The table holds only classes, so a price changes here alone.
const STEP_COST_M: [[f32; 2]; 12] = [
    [0., 0.], // plain, or both ways of asking agree
    [2., 0.], // a deadly edge within 2 m
    [3., 0.], // a shut thing near by
    [0., 0.], // doubtful: a drop of over 4 m or a step only one model takes
    [0., 0.], // doubtful: unclear
    [0., 0.], // doubtful: through a thing nothing proves to give way
    [0., 0.], // doubtful: never walked in one go
    [2., 0.], // a small hop
    [4., 2.], // poison, rot, or water nobody cleared
    [3., 0.], // narrow: the line passes, a step aside may not
    [5., 0.], // it goes, only the older way of asking objects
    [0., 0.], // doubtful: a leg of the old network's way, kept for a place without another
];
/// The same for what stands in the way, in metres a thing: a gate the mod
/// knows; gives way on contact; goes with a hit; not proven; a trap or a wall
/// of unknown state; then three kinds of narrow spots, where only the line
/// itself passes: one that costs a little, one where a step aside gets stuck,
/// one where it is deadly.
const THING_COST_M: [f32; 8] = [10., 0., 10., 0., 0., 12., 60., 200.];

/// All prices of the calculated network.
struct Costs {
    step: [[f32; 2]; 12],
    thing: [f32; 8],
    jump: f32,
    doubt: f32,
}

/// The prices above. For the measurements `CODEX_EXACT_COSTS` can give
/// others: 34 numbers with commas, in the order of [`Costs`].
fn costs() -> Costs {
    #[allow(unused_mut)]
    let mut all = Costs {
        step: STEP_COST_M,
        thing: THING_COST_M,
        jump: JUMP_M,
        doubt: LEAP_COST_M,
    };
    #[cfg(feature = "live-fixes")]
    if let Ok(v) = std::env::var("CODEX_EXACT_COSTS") {
        let v: Vec<f32> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
        assert_eq!(v.len(), 34, "CODEX_EXACT_COSTS needs 34 numbers");
        for (i, n) in v[..24].iter().enumerate() {
            all.step[i / 2][i % 2] = *n;
        }
        all.thing.copy_from_slice(&v[24..32]);
        (all.jump, all.doubt) = (v[32], v[33]);
    }
    all
}

fn square(p: &Point) -> [i32; 2] {
    [p[0], p[1]].map(|v| (v / SQUARE_M).floor() as i32)
}

/// What is said at an edge the body only gets over at a walk.
const SLOW: &str = "Walk slowly over the edge here.";

/// What is said at an edge a walker does not get over.
const RUN: &str = "Run over the edge here.";

/// How near a goal has to be to a place of the table to be that place: the
/// lists of places are rounded to a tenth.
const PLACE_M: f32 = 0.3;

/// First bytes of a table. The number goes up with every change of the
/// layout, so an older table is refused and never read wrong.
const MARK: &[u8] = b"XNET5\0\0\0";

/// The switch: on unless `CODEX_EXACT_NET` is `0`.
fn enabled() -> bool {
    std::env::var_os("CODEX_EXACT_NET").is_none_or(|v| v != "0")
}

/// The table for a map: `None` without one, an error for one that is named
/// and cannot be read.
fn data(map: MapName) -> Option<Result<std::borrow::Cow<'static, [u8]>, &'static str>> {
    // For the measurements: a table from a file, so a new one needs no build.
    #[cfg(feature = "live-fixes")]
    {
        let named = |n: &str| std::env::var_os(n);
        let overworld = named("CODEX_EXACT_TABLE");
        let own = match map {
            MapName::Overworld => overworld.clone(),
            MapName::Underground => named("CODEX_EXACT_TABLE_UNDERGROUND"),
            MapName::Dlc => named("CODEX_EXACT_TABLE_DLC"),
        };
        if let Some(f) = own {
            let read = std::fs::read(f).map(Into::into);
            return Some(read.map_err(|_| "its file cannot be read"));
        }
        // One map measured by its file: the others stay as they are today.
        if overworld.is_some() {
            return None;
        }
    }
    match map {
        MapName::Overworld => Some(Ok(include_bytes!("exact_overworld.bin").as_slice().into())),
        MapName::Dlc => Some(Ok(include_bytes!("exact_dlc.bin").as_slice().into())),
        MapName::Underground => Some(Ok(include_bytes!("exact_underground.bin")
            .as_slice()
            .into())),
    }
}

/// How a leg is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Walk,
    /// Over an edge at a walk, not at a run.
    Slow,
    Drop,
    Jump,
    Ladder,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Leg {
    from: u32,
    to: u32,
    kind: Kind,
    /// Not sure: only where no sure way leads.
    doubtful: bool,
    /// How it was judged, see [`STEP_COST_M`].
    class: u8,
    /// How far the body falls on it (metres), for a drop or a jump.
    fall: f32,
    /// What it leads through, by number in [`Table::names`].
    through: Option<u32>,
    pace: Pace,
}

/// What a step asks of the player besides going on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Pace {
    #[default]
    Any,
    /// The body gets over with a small hop.
    Hop,
    /// At a run: a walker does not get there. For a jump: a running one.
    Run,
    /// Only a jump out of a sprint gets across.
    Sprint,
}

/// The legs as they lie in the table, checked once when it is read. The
/// whole world has ten million of them, so they are never held unpacked.
#[derive(Debug, Default, PartialEq)]
struct Legs {
    bytes: Vec<u8>,
    count: usize,
}

impl Legs {
    /// Every leg by its start, in order. `None` where the bytes make no sense.
    fn each(&self, points: usize, mut f: impl FnMut(Leg)) -> Option<()> {
        let mut r = Reader(&self.bytes);
        each_leg(&mut r, points, &mut f)
    }
}

fn each_leg(r: &mut Reader, points: usize, f: &mut impl FnMut(Leg)) -> Option<()> {
    for from in 0..points as u32 {
        let mut to = from;
        for _ in 0..r.num()? {
            to = to.checked_add_signed(r.signed()?)?;
            let marks = r.byte()?;
            let class = r.byte().filter(|&c| (c as usize) < STEP_COST_M.len())?;
            let kind = match marks & 7 {
                0 => Kind::Walk,
                1 => Kind::Slow,
                2 => Kind::Drop,
                3 => Kind::Jump,
                4 => Kind::Ladder,
                _ => return None,
            };
            let fall = match kind {
                Kind::Drop | Kind::Jump => r.num()? as f32 / 10.,
                _ => 0.,
            };
            let through = match marks & 16 {
                0 => None,
                _ => Some(r.num()?),
            };
            let pace = [Pace::Any, Pace::Hop, Pace::Run, Pace::Sprint][(marks >> 5 & 3) as usize];
            f(Leg {
                from,
                to,
                kind,
                doubtful: marks & 8 != 0,
                class,
                fall,
                through,
                pace,
            });
        }
    }
    Some(())
}

/// A thing a leg leads through.
#[derive(Clone, Debug, PartialEq)]
struct Name {
    /// The gate that knows when it is open, 0 for none.
    gate: u32,
    /// See [`THING_COST_M`].
    class: u32,
    /// Else what the player does there; empty: nothing to say.
    words: String,
}

/// Points of one small dungeon, of the open land without an id, or of one
/// state of a city (see `city`).
#[derive(Debug, PartialEq)]
struct Group {
    dungeon: String,
    points: u32,
}

#[derive(Debug, PartialEq)]
pub(super) struct Table {
    squares: HashSet<[i32; 2]>,
    groups: Vec<Group>,
    points: Vec<Point>,
    /// The last points of the list: points of the old network just outside,
    /// where the two are tied.
    outer: usize,
    legs: Legs,
    names: Vec<Name>,
    /// Places whose way ends elsewhere than at their marker (stored inside a
    /// rock, on a perch no player gets to): the marker, the end.
    ends: Vec<[Point; 2]>,
}

/// Numbers of 7 bits a byte, low bits first.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }

    fn num(&mut self) -> Option<u32> {
        let mut v = 0;
        for shift in (0..32).step_by(7) {
            let b = self.byte()?;
            v |= u32::from(b & 127) << shift;
            if b < 128 {
                return Some(v);
            }
        }
        None
    }

    fn signed(&mut self) -> Option<i32> {
        let v = self.num()?;
        Some((v >> 1) as i32 ^ -((v & 1) as i32))
    }

    fn steps(&mut self, n: usize) -> Option<Vec<i32>> {
        let mut at = 0i32;
        (0..n)
            .map(|_| {
                at = at.checked_add(self.signed()?)?;
                Some(at)
            })
            .collect()
    }

    fn words(&mut self) -> Option<String> {
        let n = self.num()? as usize;
        let (text, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        String::from_utf8(text.to_vec()).ok()
    }
}

/// Bytes before the packed numbers: name, digest of the graph file, unpacked
/// size, check.
const HEAD: usize = 48;

fn check(head: &[u8], packed: &[u8]) -> [u8; 4] {
    use sha2::{Digest, Sha256};
    let all = Sha256::new().chain_update(head).chain_update(packed);
    let all = all.finalize();
    [all[0], all[1], all[2], all[3]]
}

/// The table, if it is whole and was made for this graph file.
fn read(data: &[u8], digest: Option<[u8; 32]>) -> Result<Table, &'static str> {
    let (head, packed) = data.split_at_checked(HEAD).ok_or("it is cut off")?;
    let (mark, rest) = head.split_at(MARK.len());
    if mark != MARK {
        return Err("it has another layout than this version reads");
    }
    let (made_for, numbers) = rest.split_at(32);
    let (size, sum) = numbers.split_at(4);
    if check(&head[..HEAD - 4], packed) != *sum {
        return Err("it is damaged");
    }
    if digest.is_none_or(|d| d != *made_for) {
        return Err("it was made for another graph file");
    }
    let size = u32::from_le_bytes(size.try_into().map_err(|_| "it is cut off")?) as usize;
    let body = miniz_oxide::inflate::decompress_to_vec_with_limit(packed, size)
        .map_err(|_| "it does not unpack")?;
    numbers_of(body).ok_or("its numbers do not fit together")
}

fn numbers_of(mut body: Vec<u8>) -> Option<Table> {
    let mut r = Reader(&body);
    let mut count = || r.num().map(|n| n as usize);
    let [squares, groups, points, outer, names] =
        [count()?, count()?, count()?, count()?, count()?];
    let (i, j) = (r.steps(squares)?, r.steps(squares)?);
    let groups = (0..groups)
        .map(|_| {
            Some(Group {
                dungeon: r.words()?,
                points: r.num()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    // Centimetres, as the judge was asked.
    let (x, y, z) = (r.steps(points)?, r.steps(points)?, r.steps(points)?);
    let m = |cm: i32| (f64::from(cm) / 100.) as f32;
    let points: Vec<Point> = (x.into_iter().zip(y).zip(z))
        .map(|((x, y), z)| [m(x), m(y), m(z)])
        .collect();
    let legs_start = body.len() - r.0.len();
    let (mut count, mut fits, known) = (0, true, names);
    each_leg(&mut r, points.len(), &mut |l| {
        count += 1;
        fits &= l.from != l.to
            && (l.to as usize) < points.len()
            && l.through.is_none_or(|n| (n as usize) < known);
    })?;
    let legs_end = body.len() - r.0.len();
    let names = (0..names)
        .map(|_| {
            Some(Name {
                gate: r.num()?,
                class: r.num().filter(|&c| (c as usize) < THING_COST_M.len())?,
                words: r.words()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let ends = r.num()? as usize;
    let mut point = || {
        let (x, y, z) = (r.steps(ends)?, r.steps(ends)?, r.steps(ends)?);
        let p = x.into_iter().zip(y).zip(z);
        Some(p.map(|((x, y), z)| [m(x), m(y), m(z)]).collect::<Vec<_>>())
    };
    let (marker, end) = (point()?, point()?);
    let ends = marker.into_iter().zip(end).map(|(a, b)| [a, b]).collect();
    let held: usize = groups.iter().map(|g| g.points as usize).sum();
    let whole = r.0.is_empty() && fits && held.checked_add(outer) == Some(points.len());
    body.truncate(legs_end);
    body.drain(..legs_start);
    body.shrink_to_fit();
    let legs = Legs { bytes: body, count };
    whole.then(|| Table {
        squares: i.into_iter().zip(j).map(|(i, j)| [i, j]).collect(),
        groups,
        points,
        outer,
        legs,
        names,
        ends,
    })
}

/// The part of a graph that comes from such a table.
#[derive(Clone, Debug, Default)]
pub(super) struct Exact {
    /// Its points: first and one past the last.
    pub(super) points: [u32; 2],
    /// What is said at a leg through a thing, by number in `words`.
    through: HashMap<(u32, u32), u32>,
    words: Vec<String>,
    /// Drops a walker does not get over, and jumps that need a sprint.
    pace: HashSet<(u32, u32)>,
    /// As in the table.
    ends: Vec<[Point; 2]>,
    /// Gates that had links on the old network and have no step now.
    lost: Vec<u16>,
    /// How many points came from the graph file, before any were added.
    file: Option<u32>,
}

impl Exact {
    pub(super) fn file_points(&self, all: usize) -> u32 {
        self.file.unwrap_or(all as u32)
    }
}

/// What the old network lost to the new one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Replaced {
    pub points: usize,
    pub links: usize,
    /// Corrections and notes made by hand or by the surveys that went with
    /// the links they belonged to.
    pub notes: usize,
    pub gate_links: usize,
    /// Points and legs that came in.
    pub new_points: usize,
    pub new_legs: usize,
    /// Points just outside that no old point has: bends of judged ways.
    pub bends: usize,
    /// Steps bound to a door again.
    pub doors: usize,
    /// Old points of a city's other state that stay, and the steps that tie
    /// them to the new ones.
    pub kept: usize,
    pub ties: usize,
    /// Steps of the old network that stay because the table has none there.
    pub steps: usize,
}

impl Graph {
    /// Before the first points of our own come in.
    pub(super) fn note_file_points(&mut self) {
        let all = self.pos.len() as u32;
        Arc::make_mut(&mut self.exact).file.get_or_insert(all);
    }

    /// Whether the link was judged as it stands.
    pub(crate) fn judged(&self, a: u32, b: u32) -> bool {
        let [first, end] = self.exact.points;
        (first..end).contains(&a) || (first..end).contains(&b)
    }

    /// What to say at a judged leg that leads through something.
    /// Where a way to a place ends: at its marker, or where the player can
    /// stand for it, or at the gate to it ([`super::beyond`]).
    pub(super) fn end_of(&self, to: [f32; 2], h: Option<f32>) -> ([f32; 2], Option<f32>) {
        match self.beyond_end(to, h) {
            Some([x, y, up]) => ([x, y], Some(up)),
            None => self.marker_end(to, h),
        }
    }

    /// Where the table says the player can stand for a marker.
    pub(super) fn marker_end(&self, to: [f32; 2], h: Option<f32>) -> ([f32; 2], Option<f32>) {
        let Some(z) = h else { return (to, h) };
        let same =
            |p: &Point| super::dist2(p, &[to[0], to[1], z]) < PLACE_M && (p[2] - z).abs() < PLACE_M;
        let end = self.exact.ends.iter().find(|[marker, _]| same(marker));
        // An end on ground of a city's other state is no end now.
        let gone = |p: &Point| {
            let mut at = (self.off.iter()).flat_map(|r| r[0].max(self.exact.points[0])..r[1]);
            at.any(|n| super::dist3(&self.pos[n as usize], p) < PLACE_M)
        };
        let end = end.filter(|[_, p]| !gone(p));
        end.map_or((to, h), |&[_, [x, y, up]]| ([x, y], Some(up)))
    }

    /// The height the player has at a place whose marker is not on its floor.
    pub fn stands_at(&self, to: [f32; 2], h: f32) -> Option<f32> {
        self.end_of(to, Some(h)).1.filter(|z| *z != h)
    }

    pub(super) fn leads_through(&self, a: u32, b: u32) -> Option<&str> {
        let &k = self.exact.through.get(&(a, b))?;
        Some(&self.exact.words[k as usize])
    }

    /// What the page says beside a judged drop or jump.
    pub(crate) fn judged_words(&self, kind: NoteKind, a: u32, b: u32) -> Option<String> {
        let words = match kind {
            NoteKind::Drop | NoteKind::Jump if self.leads_through(a, b).is_some() => {
                self.leads_through(a, b)?
            }
            NoteKind::Drop | NoteKind::Jump if self.unproved(a, b) => super::UNPROVED,
            NoteKind::Drop if self.exact.pace.contains(&(a, b)) => {
                "Keep running straight on over the edge."
            }
            NoteKind::Jump if self.exact.pace.contains(&(a, b)) => {
                "Sprint straight on and jump at the edge."
            }
            NoteKind::Drop => "Go straight on over the edge.",
            NoteKind::Jump => "Run straight on and jump at the edge.",
            _ => return None,
        };
        Some(words.into())
    }

    /// Put the calculated network in, after all that belongs to the old one.
    /// Nothing changes without a table for this map and graph file.
    /// One that is there and does not fit is an error to be said, and leaves
    /// the old network whole.
    pub fn exact_routes(&mut self) -> Option<Result<Replaced, &'static str>> {
        let data = data(self.map).filter(|_| enabled())?;
        let table = data.and_then(|d| read(&d, self.ground_digest));
        Some(table.map(|t| {
            let gates = self.gates_with_steps();
            let said = self.replace(t);
            self.add_levers();
            self.say_steps();
            // Bound before to the old points only.
            self.add_halls();
            self.add_floors();
            self.add_crater();
            let now = self.gates_with_steps();
            Arc::make_mut(&mut self.exact).lost = gates.difference(&now).copied().collect();
            said
        }))
    }

    /// The ground of the land with the calculated network in, the small
    /// dungeons' left out, without putting it in: all a share of the land is
    /// counted on. `None` where the old network stays.
    pub fn land_in_use(&self) -> Option<Vec<Point>> {
        let data = data(self.map).filter(|_| enabled())?.ok()?;
        let table = read(&data, self.ground_digest).ok()?;
        Some(self.land_with(&table, super::world_mesh::in_use(self.map).as_ref()))
    }

    /// `before`: the network that takes the file's place between this one's
    /// squares, the sea floor there above all.
    fn land_with(&self, t: &Table, before: Option<&super::world_mesh::Table>) -> Vec<Point> {
        let mut inside = Vec::new();
        for g in &t.groups {
            // The land has no name, a city's other state one with an "@".
            let small = g.dungeon.starts_with('m');
            inside.resize(inside.len() + g.points as usize, small);
        }
        let own = &t.points[..t.points.len() - t.outer];
        let new = (own.iter().enumerate()).filter(|(i, _)| inside.get(*i) != Some(&true));
        let stays = |n: u32, p: &Point| {
            !self.is_inside(n) && !self.edges(n).is_empty() && before.is_none_or(|b| !b.inner(*p))
        };
        let between = before.into_iter().flat_map(|b| b.points.iter());
        (self.pos.iter().enumerate())
            .filter(|(n, p)| stays(*n as u32, p))
            .map(|(_, p)| p)
            .chain(between)
            .filter(|p| !t.squares.contains(&square(p)))
            .chain(new.map(|(_, p)| p))
            .copied()
            .collect()
    }

    /// The gates that stand on a link, by their number in the table.
    fn gates_with_steps(&self) -> std::collections::BTreeSet<u16> {
        self.gates.edges.iter().map(|e| e.2).collect()
    }

    /// Gates of the old network that no step of the calculated one has: a way
    /// could lead through them without a word. None may be here that
    /// `carried::NO_STEP` does not name.
    pub fn lost_gates(&self) -> impl Iterator<Item = &crate::ways::Gate> {
        (self.exact.lost.iter()).map(|&k| &self.gates.gates[k as usize])
    }

    /// Words of their own for some steps.
    pub(super) fn exact_words(&mut self, steps: &[(u32, u32)], words: &str) {
        if !steps.is_empty() {
            let exact = Arc::make_mut(&mut self.exact);
            let k = exact.words.len() as u32;
            exact.words.push(words.into());
            exact.through.extend(steps.iter().map(|&s| (s, k)));
        }
    }

    /// Whether a point is one of the calculated network's.
    pub(super) fn exact_node(&self, n: u32) -> bool {
        (self.exact.points[0]..self.exact.points[1]).contains(&n)
    }

    /// How many points of the calculated network are in.
    pub fn exact_points(&self) -> u32 {
        self.exact.points[1] - self.exact.points[0]
    }

    #[cfg(test)]
    pub(super) fn replace_with(&mut self, t: Table) {
        self.replace(t);
    }

    fn replace(&mut self, t: Table) -> Replaced {
        let mut said = Replaced::default();
        let old = self.pos.len();
        let mut gone: Vec<bool> = (self.pos.iter())
            .map(|p| t.squares.contains(&square(p)))
            .collect();
        // A city's other state keeps its old ground.
        let groups = t.groups.iter().map(|g| (g.dungeon.as_str(), g.points));
        let mut city = self.city(&gone, &t.points[..t.points.len() - t.outer], groups);
        for (n, g) in gone.iter_mut().enumerate() {
            *g &= !city.keeps(n);
        }
        // Steps walked in the game that the table has no way for.
        let own = t.points.len() - t.outer;
        let kept = self.kept_steps(&gone, &t.points[..own], &|f| {
            (t.legs)
                .each(t.points.len(), |l| {
                    f(l.from, l.to, l.through.is_none() && !l.doubtful)
                })
                .expect("the legs were checked when read");
        });
        for &n in &kept.nodes {
            gone[n as usize] = false;
        }
        city.claim(kept.nodes.iter().map(|&n| (n, self.pos[n as usize])));
        said.steps = kept.steps;
        said.points = gone.iter().filter(|&&g| g).count();
        let out = |n: u32| gone.get(n as usize).copied().unwrap_or(false);
        let stays = |&(a, b): &(u32, u32)| !out(a) && !out(b);

        // The points of the table: its own come after the old ones, a tie
        // takes the old point at its very place. One without an old point is
        // a bend of a judged way beyond the edge: it comes along.
        let mut at: Vec<u32> = (0..own).map(|i| (old + i) as u32).collect();
        let mut points = t.points[..own].to_vec();
        for p in &t.points[own..] {
            let tie = (self.index.near(p[0], p[1], 0.1))
                .find(|&n| !gone[n as usize] && same(&self.pos[n as usize], p));
            at.push(tie.unwrap_or_else(|| {
                points.push(*p);
                (old + points.len() - 1) as u32
            }));
        }
        said.bends = points.len() - own;
        let inner = own as u32;
        let own = points.len();
        (said.new_points, said.new_legs) = (own, t.legs.count);

        // Links by their start, the old ones that stay and the new. The legs
        // come in the order of their start; only those that start outside at
        // an old point have to be put between the old ones.
        let (many, all) = (t.points.len(), "the legs were checked when read");
        let mut tied: Vec<(u32, u32)> = Vec::new();
        let ends = |l: &Leg| (at[l.from as usize], at[l.to as usize]);
        (t.legs)
            .each(many, |l| {
                if l.from >= inner && (ends(&l).0 as usize) < old {
                    tied.push(ends(&l));
                }
            })
            .expect(all);
        // The other state's ways out, and back in from the new points.
        let moved: Vec<_> = (city.ties.iter())
            .map(|&(e, t)| match city.keeps(e.0 as usize) {
                true => (e, (e.0, at[t as usize])),
                false => (e, (at[t as usize], e.1)),
            })
            .collect();
        let mut back: Vec<_> = moved.iter().map(|m| m.1).collect();
        back.retain(|e| e.0 as usize >= old);
        tied.extend(moved.iter().map(|m| m.1).filter(|e| (e.0 as usize) < old));
        let ties = kept.ties.iter().map(|&(n, p)| (n, at[p as usize]));
        back.extend(ties.clone().map(|(n, p)| (p, n)));
        tied.extend(ties);
        back.sort_unstable();
        back.dedup();
        let mut back = back.into_iter().peekable();
        tied.sort_unstable();
        tied.dedup();
        let mut tied = tied.into_iter().peekable();
        let mut first = Vec::with_capacity(old + own + 1);
        let mut to = Vec::with_capacity(self.edge_count() + t.legs.count);
        first.push(0);
        for a in 0..old as u32 {
            let start = to.len();
            to.extend(self.edges(a).filter(|&b| stays(&(a, b))));
            said.links += self.edges(a).len() - (to.len() - start);
            while let Some((_, b)) = tied.next_if(|l| l.0 == a) {
                to.push(b);
            }
            sort_row(&mut to, start);
            first.push(to.len() as u32);
        }
        // Closes the rows up to the one of `a`.
        let mut close = |first: &mut Vec<u32>, to: &mut Vec<u32>, a: usize| {
            while first.len() <= a {
                let row = first.len() as u32 - 1;
                while let Some((_, b)) = back.next_if(|l| l.0 == row) {
                    to.push(b);
                }
                let start = *first.last().unwrap_or(&0) as usize;
                sort_row(to, start);
                first.push(to.len() as u32);
            }
        };
        (t.legs)
            .each(many, |l| {
                let (a, b) = ends(&l);
                if a as usize >= old {
                    close(&mut first, &mut to, a as usize);
                    to.push(b);
                }
            })
            .expect(all);
        close(&mut first, &mut to, old + own);
        to.shrink_to_fit();

        // What was known of the old links goes with them.
        let mut gates = GateTable::clone(&self.gates);
        let falls = &mut *self.falls;
        let before = falls.notes();
        for &(e, new) in &moved {
            falls.also(e, new);
        }
        falls.depth.retain(|e, _| stays(e));
        falls.ways.retain(|e, _| stays(e));
        falls.ledges.retain(|e, _| stays(e));
        falls.pending.retain(stays);
        falls.shut.retain(stays);
        falls.unproved.retain(stays);
        falls.climb.retain(|e, _| stays(e));
        falls.leap_row.clear();
        falls.leap.retain(|&(a, b, _)| stays(&(a, b)));
        falls.walls.retain(stays);
        falls.walls.sort_unstable();
        said.notes = before.saturating_sub(falls.notes());
        let links = gates.edges.len();
        let steps: HashMap<(u32, u32), (u32, u32)> = moved.iter().copied().collect();
        let carried: Vec<_> = (gates.edges.iter())
            .filter_map(|&(a, b, k)| steps.get(&(a, b)).map(|&(a, b)| (a, b, k)))
            .collect();
        let doors: Vec<_> = (gates.edges.iter())
            .filter(|&&(a, b, _)| !stays(&(a, b)))
            .map(|&(a, b, k)| (k, self.pos[a as usize], self.pos[b as usize]))
            .collect();
        gates.edges.retain(|&(a, b, _)| stays(&(a, b)));
        gates.edges.extend(carried);
        city.bind(&at, &mut gates);
        (said.kept, said.ties) = (city.kept.len(), moved.len());
        said.gate_links = links.saturating_sub(gates.edges.len());

        Arc::make_mut(&mut self.pos).extend_from_slice(&points);
        self.ways = Ways::new(first, to);
        self.comp = super::Pieces::new(self.pos.len(), &self.ways);
        // A point the index already left out stays out, everywhere: a dead one
        // would else be the nearest to a spot and lead nowhere.
        let mut hidden = vec![true; old];
        for &n in &self.index.nodes {
            hidden[n as usize] = gone[n as usize];
        }
        self.index = Arc::new(NodeIndex::without(&self.pos, |i| {
            hidden.get(i).copied().unwrap_or(false)
        }));

        // The dungeons move to their new points.
        let mut from = old as u32;
        for g in &t.groups {
            let range = [from, from + g.points];
            from = range[1];
            if let Some(d) = self.dungeons.iter_mut().find(|d| d.id == g.dungeon) {
                d.range = range;
            }
        }
        let dungeons = std::mem::take(&mut self.dungeons);
        if !dungeons.is_empty() {
            self.set_dungeons(dungeons);
        }

        self.exact = Arc::new(self.note_legs(&t, &at, old as u32, &mut gates));
        gates.edges.sort_unstable();
        gates.edges.dedup();
        self.gates = Arc::new(gates);
        said.doors = self.carry_doors(&doors);
        self.mend_doorways();
        super::city::apart(Arc::make_mut(&mut self.gates));
        said
    }

    /// Prices, words and gates of the new legs.
    fn note_legs(&mut self, t: &Table, at: &[u32], old: u32, gates: &mut GateTable) -> Exact {
        let end = self.pos.len() as u32;
        let mut out = Exact {
            points: [old, end],
            words: t.names.iter().map(|n| n.words.clone()).collect(),
            ends: t.ends.clone(),
            file: self.exact.file,
            ..Default::default()
        };
        let slow = out.words.len() as u32;
        out.words.extend([SLOW.into(), RUN.into()]);
        let run = slow + 1;
        // One name can stand for a thing several gates watch (a seal and its
        // door); all have to be open.
        let mut by_id: HashMap<u32, Vec<u16>> = HashMap::new();
        for (k, g) in gates.gates.iter().enumerate().filter(|(_, g)| g.id != 0) {
            by_id.entry(g.id).or_default().push(k as u16);
        }
        let mut leaps = std::mem::take(&mut self.falls.leap);
        self.falls.from.resize(self.pos.len().div_ceil(64), 0);
        let costs = costs();
        let (map, pos) = (self.map, Arc::clone(&self.pos));
        let falls = &mut *self.falls;
        let each = t.legs.each(t.points.len(), |l| {
            let e = (at[l.from as usize], at[l.to as usize]);
            let [step, metre] = costs.step[l.class as usize];
            let (p, q) = (&pos[e.0 as usize], &pos[e.1 as usize]);
            let mut price = step + metre * super::dist3(p, q);
            let mut mark = true;
            match l.kind {
                Kind::Drop | Kind::Jump if l.kind == Kind::Jump || l.fall >= STEP_M => {
                    let jump = l.kind == Kind::Jump;
                    price += if jump { costs.jump } else { 0. };
                    let note = if jump { NoteKind::Jump } else { NoteKind::Drop };
                    if matches!((l.pace, jump), (Pace::Sprint, _) | (Pace::Run, false)) {
                        out.pace.insert(e);
                    }
                    falls.ledges.insert(e, note);
                    if l.fall >= crate::fall::HURT_IN_GAME_M {
                        falls.depth.insert(e, l.fall);
                    }
                }
                Kind::Ladder => {
                    falls.climb.insert(e, NoteKind::Ladder);
                    // One that has to be let down first keeps its gate.
                    let [a, b] = [e.0, e.1].map(|n| &pos[n as usize]);
                    let own = super::ladder_ends::ladder_at(map, a, b);
                    for &k in own.and_then(|id| by_id.get(&id)).into_iter().flatten() {
                        if !gates.gates[k as usize].flags.is_empty() {
                            gates.edges.push((e.0, e.1, k));
                        }
                    }
                }
                Kind::Slow | Kind::Walk | Kind::Drop | Kind::Jump
                    if l.kind == Kind::Slow || l.pace == Pace::Run =>
                {
                    out.through
                        .insert(e, if l.kind == Kind::Slow { slow } else { run });
                    // The table gives no fall for these: it is the height
                    // between the two points, where they lie over each other.
                    let fall = p[2] - q[2];
                    if fall >= STEP_M && fall > super::dist2(p, q) {
                        falls.ledges.insert(e, NoteKind::Drop);
                        if fall >= crate::fall::HURT_IN_GAME_M {
                            falls.depth.insert(e, fall);
                        }
                        // Nobody lands on that: only where nothing else leads.
                        if fall >= crate::fall::KILLS_FROM_M {
                            price += super::OBSTRUCTION_COST_M;
                        }
                    }
                }
                _ => mark = l.doubtful,
            }
            if l.doubtful {
                price += costs.doubt;
                falls.unproved.insert(e);
            }
            if mark {
                falls.from[e.0 as usize / 64] |= 1 << (e.0 % 64);
            }
            if let Some(n) = l.through {
                let name = &t.names[n as usize];
                price += costs.thing[name.class as usize];
                match by_id.get(&name.gate) {
                    // Nothing closes these; the old network's links went free too.
                    _ if super::doors::free(name.gate) => {}
                    Some(ks) => gates.edges.extend(ks.iter().map(|&k| (e.0, e.1, k))),
                    None if name.words.is_empty() => {}
                    None => {
                        out.through.insert(e, n);
                    }
                }
            }
            if price > 0. {
                leaps.push((e.0, e.1, price));
            }
        });
        each.expect("the legs were checked when read");
        self.take_leaps(leaps);
        out
    }
}

/// Sorts the last row and leaves each link in it once: two ends of the table
/// can fall on one old point.
fn sort_row(to: &mut Vec<u32>, start: usize) {
    to[start..].sort_unstable();
    let mut kept = start;
    for i in start..to.len() {
        if i == start || to[i] != to[kept - 1] {
            to[kept] = to[i];
            kept += 1;
        }
    }
    to.truncate(kept);
}

/// The old points are good to 0.25 m, a tie names one exactly.
fn same(p: &Point, q: &Point) -> bool {
    (0..3).all(|k| (p[k] - q[k]).abs() < 0.006)
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{GraphBuilder, InsideDungeon};
    use super::*;
    use crate::ways::{Gate, GateKind, WorldState};

    pub(in crate::paths) use super::{Kind, Pace};

    /// The steps of a map's table: from, to, how it is gone.
    pub(in crate::paths) fn steps_of(map: MapName) -> Vec<(Point, Point, Kind, Pace)> {
        let bytes = data(map).unwrap().unwrap();
        let made_for = bytes[MARK.len()..][..32].try_into().unwrap();
        let t = read(&bytes, Some(made_for)).unwrap();
        let at = |n: u32| t.points[n as usize];
        let mut steps = Vec::with_capacity(t.legs.count);
        (t.legs).each(t.points.len(), |l| {
            steps.push((at(l.from), at(l.to), l.kind, l.pace))
        });
        steps
    }

    /// Old points: 0 to 3 in a row along x across the edge of square 1/0
    /// (x 256 to 512), 4 a dungeon's.
    fn old() -> Graph {
        let mut b = GraphBuilder::default();
        for x in [240., 250., 260., 270.] {
            b.add_node([x, 10., 5.]);
        }
        b.add_node([300., 40., -20.]);
        for (a, c) in [(0, 1), (1, 2), (2, 3), (3, 4)] {
            b.add_two_way(a, c);
        }
        let gate = Gate::transition(GateKind::Door, 77, [280., 10., 5.], "a door".into());
        b.set_gates(GateTable {
            gates: vec![gate],
            edges: vec![(3, 4, 0), (4, 3, 0)],
            nodes: vec![],
        });
        let mut g = b.finish(MapName::Overworld);
        g.set_dungeons(vec![InsideDungeon {
            id: "m30_00".into(),
            range: [4, 5],
            entrance: None,
            name: None,
        }]);
        g.falls.ledges.insert((2, 3), NoteKind::Drop);
        g
    }

    fn leg(from: u32, to: u32, kind: Kind) -> Leg {
        Leg {
            from,
            to,
            kind,
            doubtful: false,
            class: 0,
            fall: 0.,
            through: None,
            pace: Pace::Any,
        }
    }

    fn pack(points: usize, legs: &[Leg]) -> Legs {
        let mut o = Vec::new();
        for i in 0..points as u32 {
            let mine: Vec<_> = legs.iter().filter(|l| l.from == i).collect();
            num(&mut o, mine.len() as u32);
            let mut at = i as i32;
            for l in mine {
                let d = l.to as i32 - at;
                num(&mut o, ((d << 1) ^ (d >> 31)) as u32);
                at = l.to as i32;
                let named = u8::from(l.through.is_some()) << 4;
                o.push(l.kind as u8 | u8::from(l.doubtful) << 3 | named | (l.pace as u8) << 5);
                o.push(l.class);
                if matches!(l.kind, Kind::Drop | Kind::Jump) {
                    num(&mut o, (l.fall * 10.).round() as u32);
                }
                if let Some(n) = l.through {
                    num(&mut o, n);
                }
            }
        }
        Legs {
            bytes: o,
            count: legs.len(),
        }
    }

    fn num(o: &mut Vec<u8>, mut v: u32) {
        while v >= 128 {
            o.push(v as u8 & 127 | 128);
            v >>= 7;
        }
        o.push(v as u8);
    }

    fn table() -> Table {
        let two = |a, b| [leg(a, b, Kind::Walk), leg(b, a, Kind::Walk)];
        let mut legs = Vec::new();
        // 5 is the old point just outside, the tie.
        legs.extend(two(0, 5));
        legs.extend(two(0, 1));
        legs.push(Leg {
            fall: 6.5,
            ..leg(1, 2, Kind::Drop)
        });
        legs.push(Leg {
            through: Some(0),
            ..leg(1, 3, Kind::Walk)
        });
        legs.push(Leg {
            doubtful: true,
            ..leg(2, 3, Kind::Walk)
        });
        legs.push(Leg {
            through: Some(1),
            ..leg(3, 4, Kind::Walk)
        });
        legs.sort_by_key(|l| (l.from, l.to));
        Table {
            squares: [[1, 0]].into(),
            groups: vec![
                Group {
                    dungeon: String::new(),
                    points: 4,
                },
                Group {
                    dungeon: "m30_00".into(),
                    points: 1,
                },
            ],
            points: vec![
                [258.13, 10.01, 5.02],
                [270., 10., 5.],
                [272., 10., -1.5],
                [280., 10., -1.5],
                [300.25, 40.25, -20.],
                [250., 10., 5.],
            ],
            outer: 1,
            legs: pack(6, &legs),
            names: vec![
                Name {
                    gate: 0,
                    class: 2,
                    words: "Break the crates.".into(),
                },
                Name {
                    gate: 77,
                    class: 0,
                    words: String::new(),
                },
            ],
            ends: vec![[[271.4, 12., -9.], [272., 10., -1.5]]],
        }
    }

    /// Points in a row, each joined to the next both ways.
    pub(in super::super) fn walk_legs(points: u32) -> Vec<Leg> {
        let both = |a| [leg(a, a + 1, Kind::Walk), leg(a + 1, a, Kind::Walk)];
        let mut legs: Vec<Leg> = (0..points - 1).flat_map(both).collect();
        legs.sort_by_key(|l| (l.from, l.to));
        legs
    }

    /// Such a table whose points from `at` on are a state's; the first of
    /// them is tied both ways to `road`, not to the point before it.
    pub(in super::super) fn with_state_group(
        mut t: Table,
        at: u32,
        road: u32,
        name: &str,
    ) -> Table {
        let n = t.points.len();
        let mut legs = walk_legs(n as u32);
        legs.retain(|l| (l.from < at) == (l.to < at));
        legs.extend([leg(at, road, Kind::Walk), leg(road, at, Kind::Walk)]);
        legs.sort_by_key(|l| (l.from, l.to));
        t.legs = pack(n, &legs);
        t.groups[0].points = at;
        t.groups.push(Group {
            dungeon: name.into(),
            points: n as u32 - at,
        });
        t
    }

    /// A table of square 1/0 with only these points.
    pub(in super::super) fn two_state_table(points: Vec<Point>, legs: Vec<Leg>) -> Table {
        let n = points.len();
        Table {
            squares: [[1, 0]].into(),
            groups: vec![Group {
                dungeon: String::new(),
                points: n as u32,
            }],
            outer: 0,
            legs: pack(n, &legs),
            names: vec![],
            ends: vec![],
            points,
        }
    }

    /// The same bytes the table writer makes.
    fn write(t: &Table, digest: [u8; 32]) -> Vec<u8> {
        fn steps(o: &mut Vec<u8>, v: impl Iterator<Item = i32>) {
            let mut at = 0;
            for n in v {
                let d = n - at;
                num(o, ((d << 1) ^ (d >> 31)) as u32);
                at = n;
            }
        }
        fn words(o: &mut Vec<u8>, s: &str) {
            num(o, s.len() as u32);
            o.extend(s.as_bytes());
        }
        let mut o = Vec::new();
        let sizes = [t.squares.len(), t.groups.len(), t.points.len(), t.outer];
        for n in sizes.into_iter().chain([t.names.len()]) {
            num(&mut o, n as u32);
        }
        for k in 0..2 {
            steps(&mut o, t.squares.iter().map(|s| s[k]));
        }
        for g in &t.groups {
            words(&mut o, &g.dungeon);
            num(&mut o, g.points);
        }
        for k in 0..3 {
            steps(
                &mut o,
                t.points.iter().map(|p| (p[k] * 100.).round() as i32),
            );
        }
        o.extend(&t.legs.bytes);
        for n in &t.names {
            num(&mut o, n.gate);
            num(&mut o, n.class);
            words(&mut o, &n.words);
        }
        num(&mut o, t.ends.len() as u32);
        for (p, k) in [0, 1].into_iter().flat_map(|p| [0, 1, 2].map(|k| (p, k))) {
            let cm = |e: &[Point; 2]| (e[p][k] * 100.).round() as i32;
            steps(&mut o, t.ends.iter().map(cm));
        }
        let mut head = MARK.to_vec();
        head.extend(digest);
        head.extend((o.len() as u32).to_le_bytes());
        let packed = miniz_oxide::deflate::compress_to_vec(&o, 9);
        head.extend(check(&head, &packed));
        head.extend(packed);
        head
    }

    #[test]
    fn a_table_reads_back_and_a_damaged_or_foreign_one_does_not() {
        let t = table();
        let bytes = write(&t, [7; 32]);
        assert_eq!(read(&bytes, Some([7; 32])).unwrap(), t);
        let why = |b: &[u8], d| read(b, d).unwrap_err();
        assert_eq!(
            why(&bytes, Some([8; 32])),
            "it was made for another graph file"
        );
        assert!(read(&bytes, None).is_err());
        let mut older = bytes.clone();
        older[4] = b'1';
        assert_eq!(
            why(&older, Some([7; 32])),
            "it has another layout than this version reads"
        );
        for i in [0, 45, HEAD + 3, bytes.len() - 1] {
            let mut bad = bytes.clone();
            bad[i] ^= 1;
            assert!(read(&bad, Some([7; 32])).is_err(), "{i}");
        }
        assert!(read(&bytes[..HEAD], Some([7; 32])).is_err());
    }

    #[test]
    fn a_square_is_replaced_wholly_and_tied_at_its_edge() {
        let mut g = old();
        let said = g.replace(table());
        assert_eq!((said.points, said.links), (3, 6));
        assert_eq!((said.notes, said.gate_links, said.bends), (1, 2, 0));
        assert_eq!((said.new_points, said.new_legs), (5, 8));
        // Outside all is as before, inside nothing old is left.
        assert_eq!(g.edges(0), &[1]);
        assert_eq!(g.edges(1), &[0, 5]);
        for n in 2..5 {
            assert!(g.edges(n).is_empty());
        }
        // No point is moved, and none that went is found any more.
        assert_eq!(g.position(5), [258.13, 10.01, 5.02]);
        assert_eq!(g.node_near([261., 10., 5.], 5., 2.), Some(5));
        assert!(g.judged(1, 5) && g.judged(6, 7) && !g.judged(0, 1));
    }

    /// The table gives no fall for an edge gone over slowly or at a run.
    #[test]
    fn the_land_in_use_is_the_tables_ground_without_the_small_dungeons() {
        let mut g = old();
        g.set_inside(vec![[4, 5]]);
        let points = [300., 310., 320.].map(|x| [x, 10., 5.]).to_vec();
        let mut t = two_state_table(points, walk_legs(3));
        // The old ground outside the square, and the table's in it.
        let land = |t: &Table| {
            g.land_with(t, None)
                .iter()
                .map(|p| p[0])
                .collect::<Vec<_>>()
        };
        assert_eq!(land(&t), [240., 250., 300., 310., 320.]);
        for (name, last) in [("m30_00", 310.), ("@11050000", 320.)] {
            t.groups[0].points = 2;
            t.groups.truncate(1);
            t.groups.push(Group {
                dungeon: name.into(),
                points: 1,
            });
            assert_eq!(land(&t).last(), Some(&last), "{name}");
        }
    }

    #[test]
    fn a_slow_step_over_an_edge_says_how_deep_it_falls() {
        let at = |x: f32, h: f32| [x, 10., h];
        let points = vec![
            at(300., 50.),
            at(301., 43.), // 7 m down
            at(302., 26.), // 17 m
            at(303., 6.),  // 20 m
            at(308., 3.),  // a slope: 3 m on 5 m
        ];
        let run = Leg {
            pace: Pace::Run,
            ..leg(0, 1, Kind::Walk)
        };
        let legs = vec![
            run,
            leg(1, 2, Kind::Slow),
            leg(2, 3, Kind::Slow),
            leg(3, 4, Kind::Slow),
        ];
        let mut g = old();
        g.replace(two_state_table(points, legs));
        let n: Vec<u32> = [
            (300., 50.),
            (301., 43.),
            (302., 26.),
            (303., 6.),
            (308., 3.),
        ]
        .map(|(x, h)| g.node_near([x, 10., h], 0.1, 0.1).unwrap())
        .into();
        let note = |i: usize| g.action_on(&[n[i], n[i + 1]]).unwrap();
        let (seven, deep, dead, slope) = (note(0), note(1), note(2), note(3));
        assert_eq!((seven.kind, seven.hp_pct), (NoteKind::Drop, 0));
        assert_eq!(seven.text.as_deref(), Some(RUN));
        assert_eq!((deep.kind, deep.hp_pct), (NoteKind::Drop, 35));
        assert_eq!(deep.text.as_deref(), Some(SLOW));
        assert_eq!((dead.kind, dead.hp_pct), (NoteKind::Drop, 100));
        assert!(g.falls.obstructed(n[2], n[3]) && !g.falls.obstructed(n[1], n[2]));
        assert!(g.falls.cost(n[1], n[2]) > 100., "a detour is worth it");
        assert_eq!(slope.kind, NoteKind::Through);
    }

    #[test]
    fn a_point_out_of_the_index_stays_out_beyond_the_squares() {
        let mut g = old();
        // Point 0 lies outside of the square, dead for the finder.
        g.index = Arc::new(NodeIndex::without(&g.pos, |i| i == 0));
        assert!(!g.near(240., 10., 1.).any(|n| n == 0));
        g.replace(table());
        assert!(!g.near(240., 10., 1.).any(|n| n == 0));
        assert!(
            g.near(250., 10., 1.).any(|n| n == 1),
            "its neighbour is found"
        );
    }

    #[test]
    fn a_judged_way_may_bend_beyond_the_edge() {
        let mut g = old();
        let mut t = table();
        t.points[5] = [252.5, 14.25, 5.];
        let said = g.replace(t);
        assert_eq!((said.bends, said.new_points, said.new_legs), (1, 6, 8));
        let bend = g.node_near([252.5, 14.25, 5.], 0.1, 0.1).unwrap();
        assert_eq!(bend, 10);
        assert_eq!(g.edges(bend), &[5]);
        assert!(g.edges(5).contains(&bend) && g.edges(1) == [0]);
        assert!(g.judged(5, bend) && g.dungeon("m30_00").unwrap().range == [9, 10]);
    }

    #[test]
    fn a_row_keeps_each_link_once_and_the_rows_before_it() {
        let mut to = vec![7, 7, 4, 2, 4, 2, 9];
        sort_row(&mut to, 2);
        assert_eq!(to, [7, 7, 2, 4, 9]);
        sort_row(&mut to, 5);
        assert_eq!(to.len(), 5);
    }

    #[test]
    fn a_way_does_not_start_at_a_dead_end_with_good_ground_beside_it() {
        // No step leaves point 4 of the table; its point 0 has steps.
        let start = |beside: Point| {
            let (mut g, mut t) = (old(), table());
            t.points[0] = beside;
            g.replace(t);
            g.start_candidates(&[300.3, 40.25, -20.], true)
        };
        assert_eq!(start([300.95, 40.25, -20.1]), [5]);
        // Not from another floor, nor from further off.
        assert_eq!(start([300.95, 40.25, -19.]), [9]);
        assert_eq!(start([302.5, 40.25, -20.]), [9]);
    }

    #[test]
    fn a_way_does_not_start_behind_the_shut_door_beside_the_player() {
        // The first point has one step only, through a door.
        let mut g = GraphBuilder::default();
        for x in [0., 0.8, 6.] {
            g.add_node([x, 0., 0.]);
        }
        g.add_edge(0, 1);
        g.add_two_way(1, 2);
        let seal = crate::ways::Gate {
            flags: vec![7],
            ..crate::ways::Gate::transition(GateKind::Seal, 5, [0.4, 0., 0.], "test".into())
        };
        g.set_gates(GateTable {
            gates: vec![seal],
            edges: vec![(0, 1, 0)],
            nodes: vec![],
        });
        let mut raw = g.finish(MapName::Overworld);
        Arc::make_mut(&mut raw.exact).points = [0, 3];
        let starts = |g: &Graph| g.start_candidates(&[0., 0., 0.], true);
        let shut = raw.with_state(&WorldState::fresh()).unwrap();
        assert_eq!(starts(&shut), [0]);
        let open = raw.with_state(&WorldState::read([7], []));
        assert_eq!(starts(open.as_ref().unwrap_or(&raw)), [0]);
    }

    #[test]
    fn a_way_to_a_buried_place_ends_where_the_table_says() {
        let mut g = old();
        let from = [258.13, 10.01, 5.02];
        let go = |g: &Graph, z: f32| g.find(from, true, [271.4, 12.], Some(z)).unwrap();
        g.replace(Table {
            ends: vec![],
            ..table()
        });
        assert!(go(&g, -9.).ends_short, "seven metres under the ground");
        let mut g = old();
        g.replace(table());
        let end = |f: &super::super::Found| g.position(*f.nodes().last().unwrap());
        let found = go(&g, -9.);
        assert!(!found.ends_short);
        assert_eq!(end(&found), [272., 10., -1.5]);
        // Only that place: another one at the same spot is still too deep.
        assert!(go(&g, -12.).ends_short);
    }

    /// The second Nameless White Mask stands under the ground until he
    /// invades: the way leads to where he appears.
    #[test]
    fn a_way_to_an_invader_ends_where_he_appears() {
        let bytes = data(MapName::Underground).unwrap().unwrap();
        let made_for = bytes[MARK.len()..][..32].try_into().unwrap();
        let t = read(&bytes, Some(made_for)).unwrap();
        let (marker, appears) = ([5886.5, 6826.2, -252.1], [5853.3, 6909.7, -251.7]);
        let end = t
            .ends
            .iter()
            .find(|e| super::super::dist3(&e[0], &marker) < 0.1);
        let [_, end] = end.expect("no end");
        assert!(super::super::dist3(end, &appears) < 5.0, "{end:?}");
    }

    /// Scarabs under a bridge or in a tree and hands on a ceiling: the marker
    /// hangs over the ground their loot falls to.
    #[test]
    fn ways_to_what_hangs_end_on_the_ground_below() {
        for (map, marker) in [
            (MapName::Overworld, [2090.0, 5241.5, 249.3]),
            (MapName::Overworld, [6237.9, 2438.5, 1704.0]),
            (MapName::Overworld, [1925.6, 3755.0, 327.7]),
            (MapName::Dlc, [5804.8, 5032.6, 426.8]),
        ] {
            let bytes = data(map).unwrap().unwrap();
            let made_for = bytes[MARK.len()..][..32].try_into().unwrap();
            let t = read(&bytes, Some(made_for)).unwrap();
            let near = |p: &Point| super::super::dist3(p, &marker) < 0.1;
            let mut ends = t.ends.iter().filter(|e| near(&e[0]));
            let [_, end] = ends.next().unwrap_or_else(|| panic!("no end {marker:?}"));
            let down = marker[2] - end[2];
            assert!((5.0..25.0).contains(&down), "{marker:?} ends at {end:?}");
        }
    }

    /// Ledges, window sills and wall tops a metre wide, past a jump or behind
    /// a spiritspring: the scan that made the network never stood on them.
    /// From ground it knew, the steps of the table lead to the place.
    #[test]
    fn narrow_ledges_lead_to_what_lies_behind_them() {
        use MapName::{Dlc, Overworld, Underground};
        // Stormveil: the end of the scaffolding, a jump up to the ledge, the window.
        let platforms = [3119.25, 6508.25, 362.58];
        // Rauh: the foot of the stairs above the sealed spring.
        let stairs = [4345.75, 4642.25, 586.44];
        // Nokron: below the broken wall.
        let ruin = [4776.75, 6451.25, -182.84];
        // Stormveil: the wall above the ledge.
        let wall = [3120.25, 6798.75, 316.61];
        // The Shadow Keep's Church District: the walls above the water.
        let keep = [5641.75, 4438.25, 473.99];
        // The rocks beside a waterfall of the Realm of Shadow.
        let falls = [5004.75, 5642.75, 167.6];
        // Liurnia: the cliff over the ledge.
        let brink = [2958.25, 2696.75, 731.02];
        // Caelid: the cliff by the Minor Erdtree. One root on the way down is
        // 60 degrees steep: in the game the character slid off and fell 32 m.
        let cliff = [6051.25, 6270.25, 211.83];
        let shut = [
            (Overworld, cliff, [6056.9, 6317.4, 112.5]),
            (Overworld, cliff, [6025.6, 6327.1, 113.6]),
        ];
        let open = [
            (Overworld, platforms, [3041.5, 6541.4, 363.2]),
            (Overworld, platforms, [3009.8, 6575.5, 344.1]),
            (Overworld, platforms, [3108.8, 6534.0, 368.9]),
            (Overworld, platforms, [3144.6, 6563.0, 356.5]),
            (Overworld, platforms, [3065.8, 6542.4, 370.4]),
            (Overworld, platforms, [3017.4, 6534.2, 363.1]),
            (Overworld, platforms, [3075.3, 6537.0, 370.5]),
            (Dlc, stairs, [4406.4, 4666.6, 605.0]),
            (Dlc, stairs, [4402.1, 4659.0, 585.0]),
            (Dlc, stairs, [4356.8, 4685.8, 583.8]),
            (Underground, ruin, [4681.3, 6417.2, -179.3]),
            (Overworld, wall, [3154.7, 6824.0, 314.8]),
            (Dlc, keep, [5632.8, 4493.3, 474.1]),
            (Dlc, falls, [5023.7, 5686.6, 158.0]),
            (Overworld, brink, [2973.1, 2710.2, 722.5]),
        ];
        let all = open.map(|c| (c, true)).into_iter();
        for ((map, from, to), way) in all.chain(shut.map(|c| (c, false))) {
            let bytes = data(map).unwrap().unwrap();
            let made_for = bytes[MARK.len()..][..32].try_into().unwrap();
            let t = read(&bytes, Some(made_for)).unwrap();
            let near = |p: &Point, q: &Point| super::super::dist3(p, q) < 0.6;
            // Only the steps round the place: the tables hold millions.
            let round = |n: u32| super::super::dist2(&t.points[n as usize], &to) < 250.;
            let mut steps: HashMap<u32, Vec<u32>> = HashMap::new();
            t.legs
                .each(t.points.len(), |l| {
                    if round(l.from) && round(l.to) {
                        steps.entry(l.from).or_default().push(l.to);
                    }
                })
                .unwrap();
            let mut open: Vec<u32> = (0..t.points.len() as u32)
                .filter(|&n| near(&t.points[n as usize], &from))
                .collect();
            assert!(!open.is_empty(), "no ground at {from:?}");
            let mut seen: HashSet<u32> = open.iter().copied().collect();
            while let Some(n) = open.pop() {
                for &m in steps.get(&n).into_iter().flatten() {
                    if seen.insert(m) {
                        open.push(m);
                    }
                }
            }
            let there = |&n: &u32| near(&t.points[n as usize], &to);
            assert_eq!(seen.iter().any(there), way, "{to:?}");
        }
    }

    /// A step of a doubtful class says so: the finder takes it last.
    #[test]
    fn doubtful_classes_are_marked_doubtful() {
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            let bytes = data(map).unwrap().unwrap();
            let made_for = bytes[MARK.len()..][..32].try_into().unwrap();
            let t = read(&bytes, Some(made_for)).unwrap();
            let mut sure = 0;
            let ok = t.legs.each(t.points.len(), |l| {
                sure += usize::from(!l.doubtful && matches!(l.class, 3..=6 | 11));
            });
            assert!(ok.is_some() && sure == 0, "{map:?}: {sure}");
        }
    }

    /// Two bridges that a lever moves. The judge asked with each in the place
    /// the lever gives it, so no step on the way over them is doubtful.
    #[test]
    fn the_ways_over_moved_bridges_are_sure() {
        // Taylew's Ruined Forge tilted, from the run-up in the middle to the
        // room with the ladder; the Volcano Manor's raised.
        const FORGE: &[Point] = &[
            [5324.75, 4322.75, 319.5],
            [5326.5, 4327.5, 319.5],
            [5327.52, 4334.09, 320.35],
            [5326.24, 4333.73, 321.05],
            [5322.41, 4332.4, 323.39],
            [5318.59, 4331.08, 325.73],
            [5314.76, 4329.75, 328.07],
            [5310.93, 4328.43, 330.41],
            [5307.11, 4327.1, 332.74],
            [5303.28, 4325.78, 335.08],
            [5299.45, 4324.45, 337.42],
            [5295.63, 4323.13, 339.76],
            [5291.8, 4321.8, 342.1],
            [5289., 4322.5, 343.3],
            [5286.25, 4330.25, 337.54],
        ];
        const MANOR: &[Point] = &[
            [2167.9, 2956.4, 982.3],
            [2179.6, 2975.1, 982.4],
            [2187.75, 2991.75, 982.06],
        ];
        for (map, way) in [(MapName::Dlc, FORGE), (MapName::Overworld, MANOR)] {
            let bytes = data(map).unwrap().unwrap();
            let made_for = bytes[MARK.len()..][..32].try_into().unwrap();
            let t = read(&bytes, Some(made_for)).unwrap();
            let mut sure = HashSet::new();
            let step = |n: u32| {
                let p = t.points[n as usize];
                way.iter()
                    .position(|w| (0..3).all(|i| (w[i] - p[i]).abs() < 0.02))
            };
            t.legs.each(t.points.len(), |l| {
                if let (false, Some(a), Some(b)) = (l.doubtful, step(l.from), step(l.to)) {
                    sure.insert((a, b));
                }
            });
            let missing: Vec<_> = (1..way.len())
                .filter(|&i| !sure.contains(&(i - 1, i)))
                .map(|i| (way[i - 1], way[i]))
                .collect();
            assert!(missing.is_empty(), "{map:?}: {missing:?}");
        }
    }

    /// The Carian Study Hall turned over. The lake's water in it is switched
    /// off with it, so its floors below the lake are dry.
    #[test]
    fn the_turned_study_hall_is_dry() {
        const TURNED: u32 = 34116160;
        let bytes = data(MapName::Overworld).unwrap().unwrap();
        let made_for = bytes[MARK.len()..][..32].try_into().unwrap();
        let t = read(&bytes, Some(made_for)).unwrap();
        let (mut steps, mut doubtful) = (0, 0);
        t.legs.each(t.points.len(), |l| {
            if (l.through).is_some_and(|n| t.names[n as usize].gate == TURNED) {
                steps += 1;
                doubtful += usize::from(l.doubtful);
            }
        });
        assert!(steps > 1500 && doubtful <= 10, "{doubtful} of {steps}");
    }

    #[test]
    fn a_way_on_from_a_buried_place_starts_where_the_way_to_it_ended() {
        let starts = |ends| {
            let mut g = old();
            g.replace(Table { ends, ..table() });
            let n = g.start_candidates(&[271.4, 12., -9.], true);
            n.iter().map(|&n| g.position(n)).collect::<Vec<_>>()
        };
        assert_eq!(starts(table().ends), [[272., 10., -1.5]]);
        assert!(starts(vec![]).is_empty(), "no ground beside the marker");
    }

    /// `scripts/page-answers/across-maps.json`, what the server sends for a
    /// way on the calculated network and over three connections: the page test
    /// shows it. A made-up world, so no game is needed for it. After a wanted
    /// change: `WRITE_PAGE_ANSWER=1 cargo test -p codex-core page_answer`.
    #[test]
    fn the_page_answer_is_what_the_server_sends() {
        use crate::navigate::{Follower, Here, Target};
        use crate::paths::{Link, LinkEnd, LinkKind, WayNote, World};
        use MapName::{Dlc, Overworld, Underground};
        let ground = |map, from: Point, steps: &[f32]| {
            let mut b = GraphBuilder::default();
            for (i, x) in steps.iter().enumerate() {
                b.add_node([from[0] + x, from[1], from[2]]);
                if i > 0 {
                    b.add_two_way(i as u32 - 1, i as u32);
                }
            }
            b.finish(map)
        };
        // Where the page test's made-up player walks: up a ladder, through a
        // thing, over a step nothing proves.
        let at = |x: f32, h: f32| [x, 7217., h];
        let points = vec![
            at(3671., 100.),
            at(3690., 100.),
            at(3710., 100.),
            at(3710., 112.),
            at(3730., 112.),
            at(3745., 112.),
            at(3755., 112.),
            at(3775., 112.),
        ];
        let legs = vec![
            leg(0, 1, Kind::Walk),
            leg(1, 2, Kind::Walk),
            leg(2, 3, Kind::Ladder),
            leg(3, 4, Kind::Walk),
            Leg {
                through: Some(0),
                ..leg(4, 5, Kind::Walk)
            },
            Leg {
                doubtful: true,
                ..leg(5, 6, Kind::Walk)
            },
            leg(6, 7, Kind::Walk),
        ];
        let mut land = ground(Overworld, [3600., 7217., 100.], &[0., 10.]);
        land.replace(Table {
            squares: [[14, 28]].into(),
            names: table().names,
            ..two_state_table(points, legs)
        });
        let deep = ground(Underground, [2400., 4400., -40.], &[0., 15., 30.]);
        let link = |kind, from: (MapName, Point), to: (MapName, Point), name: Option<&str>| Link {
            kind,
            from: LinkEnd {
                map: from.0,
                at: from.1,
            },
            to: LinkEnd {
                map: to.0,
                at: to.1,
            },
            two_way: false,
            needs: None,
            entity: 0,
            name: name.map(Into::into),
            gate: None,
            doubtful: false,
        };
        let links = [
            link(
                LinkKind::Ride,
                (Overworld, at(3775., 112.)),
                (Underground, [2400., 4400., -40.]),
                None,
            ),
            link(
                LinkKind::Unmapped,
                (Underground, [2430., 4400., -40.]),
                (Dlc, [4700., 6150., 60.]),
                Some("the old stairs"),
            ),
            link(
                LinkKind::Spring,
                (Dlc, [4715., 6150., 60.]),
                (Dlc, [4760., 6150., 60.]),
                None,
            ),
        ];
        // The spring is the only way on.
        let shadow = {
            let mut b = GraphBuilder::default();
            for x in [0., 15., 60., 75.] {
                b.add_node([4700. + x, 6150., 60.]);
            }
            b.add_two_way(0, 1);
            b.add_two_way(2, 3);
            b.finish(Dlc)
        };
        let land = Arc::new(land);
        let world = World::join(vec![land.clone(), deep.into(), shadow.into()], &links, true);
        let goal = Target {
            route: "made-up".into(),
            waypoint: 1,
            name: "Far side".into(),
            map: Dlc,
            x: 4775.,
            y: 6150.,
            h: Some(60.),
            dungeon: None,
        };
        let here = Here {
            map: Overworld,
            at: at(3671., 100.),
            have_height: true,
        };
        let mut way = Follower::default()
            .find(here, goal, Some(&land), Some(&world), 0)
            .clone();
        way.millis = 0.;
        // The game's pools lie at fixed places: one is put on this way.
        way.notes.push(WayNote {
            kind: NoteKind::Hurts,
            at: at(3755., 112.),
            down_m: 0.,
            hp_pct: 0,
            text: Some("Poison for about 20 m.".into()),
        });
        let kinds: Vec<_> = way.notes.iter().map(|n| n.kind).collect();
        use NoteKind::{Hurts, Ladder, Through, Unproved};
        assert_eq!(kinds, [Ladder, Through, Unproved, Hurts]);
        assert_eq!((way.parts.len(), way.via.len()), (4, 3));

        let now = serde_json::to_string_pretty(&way).unwrap() + "\n";
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scripts/page-answers/across-maps.json");
        if std::env::var_os("WRITE_PAGE_ANSWER").is_some() {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, &now).unwrap();
        }
        let stored = std::fs::read_to_string(&file).unwrap_or_default();
        assert!(stored == now, "the server's answer changed, now: {now}");
    }

    #[test]
    fn what_a_leg_asks_for_is_said_and_priced() {
        let mut g = old();
        g.replace(table());
        // A drop keeps the depth of the fall, a walk through a thing its words.
        let note = |a, b| g.notes_on(&[a, b]).pop();
        assert_eq!(note(6, 7).unwrap().kind, NoteKind::Drop);
        assert!(g.descent_action(6, 7).is_some());
        let through = note(6, 8).unwrap();
        assert_eq!(through.kind, NoteKind::Through);
        assert_eq!(through.text.as_deref(), Some("Break the crates."));
        assert_eq!(note(7, 8).unwrap().kind, NoteKind::Unproved);
        assert!(note(5, 6).is_none());
        assert!(g.leg_is_doubtful(7, 8) && !g.leg_is_doubtful(6, 8));
        // The sure way round is taken, dear as it is, not the doubtful step.
        let found = g.find([258., 10., 5.], true, [280., 10.], Some(-1.5));
        assert_eq!(found.unwrap().nodes(), &[5, 6, 8]);
    }

    #[test]
    fn a_known_gate_and_the_dungeon_move_to_the_new_points() {
        let mut g = old();
        g.replace(table());
        assert_eq!(g.gates().edges, vec![(8, 9, 0)]);
        assert_eq!(g.dungeon("m30_00").unwrap().range, [9, 10]);
        assert!(g.is_inside(9) && !g.is_inside(8) && !g.is_inside(4));
    }
}
