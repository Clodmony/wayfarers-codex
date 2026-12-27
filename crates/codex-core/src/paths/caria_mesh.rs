//! Caria from the 3D map (pilot): a route network made from the player's
//! floor instead of enemy navmeshes. Points stand on floor a body fits
//! on, every walk is a straight line a body fits along, all the way.
//! `caria_mesh.bin` holds points and links only, no collision shapes.
//!
//! Inside the Caria box less a border band this replaces plan 35 and the
//! round 2 table; plan 35's own doors, gates, ladders and other special
//! links stay, joined to the new floor points. The band joins both,
//! less the band links the floor does not carry (cut).
//! Off with `CODEX_CARIA_MESH=0`. Jumps and steps load only with
//! `CODEX_CARIA_JUMPS=1`.

use super::Point;
use std::collections::HashSet;

static DATA: &[u8] = include_bytes!("caria_mesh.bin");

/// Width of the border where plan 35 and the new points overlap.
pub(super) const BAND_M: f32 = 10.0;

/// Inside the box, less the band: where plan 35 gives way.
pub(crate) fn inner(p: Point) -> bool {
    (1664.0 + BAND_M..=2176.0 - BAND_M).contains(&p[0])
        && (3456.0 + BAND_M..=3968.0 - BAND_M).contains(&p[1])
}

/// The switch: on unless `CODEX_CARIA_MESH=0`.
pub(crate) fn enabled() -> bool {
    std::env::var_os("CODEX_CARIA_MESH").is_none_or(|v| v != "0")
}

/// Jumps and steps: off unless `CODEX_CARIA_JUMPS=1`.
pub(super) fn jumps_enabled() -> bool {
    std::env::var_os("CODEX_CARIA_JUMPS").is_some_and(|v| v == "1")
}

/// The jump kind of a running jump that was made in the game: its words
/// follow it (a length and UTF-8).
const LEAP: u8 = 3;

/// A running jump down and its words.
pub(super) type Leap = ((u32, u32), String);

pub(super) struct Mesh {
    /// The first new node: after plan 35 and the round 2 points.
    pub base: usize,
    pub points: Vec<Point>,
    /// Both ways, by node ID: floor walks and the joins to plan 35.
    pub walks: Vec<(u32, u32)>,
    /// One way, safe (below 16 m) measured or found drops.
    pub drops: Vec<(u32, u32)>,
    /// One way, behind the jump switch: supported steps and jumps.
    pub jumps: Vec<(u32, u32)>,
    /// One way: running jumps made in the game, always drawn, with what the
    /// player is told there.
    pub leaps: Vec<Leap>,
    /// Plan 35 links kept inside: specials and the known map faults.
    pub keep: HashSet<(u32, u32)>,
    /// Plan 35 links in the band that the floor does not carry (too steep,
    /// a gap or a wall): cut, the floor network walks there instead.
    pub cut: HashSet<(u32, u32)>,
}

impl Mesh {
    /// Whether the plan 35 or round 2 link from `a` to `b` gives way to the
    /// floor network: inside the box less its band, unless kept, and the
    /// band links the floor does not carry.
    pub(crate) fn replaces(&self, (a, b): (u32, u32), pa: Point, pb: Point) -> bool {
        self.cut.contains(&(a, b)) || (!self.keep.contains(&(a, b)) && (inner(pa) || inner(pb)))
    }
}

struct Reader(&'static [u8]);

impl Reader {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let (head, rest) = self.0.split_first_chunk::<N>().expect("caria_mesh.bin");
        self.0 = rest;
        *head
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.take())
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take())
    }
}

pub(super) fn load() -> Mesh {
    let mut r = Reader(DATA);
    assert_eq!(&r.take::<8>(), b"CMESH2\0\0");
    let [base, points, walks, attach, drops, jumps, keep, cut] = [(); 8].map(|_| r.u32() as usize);
    let id = |base: usize, n: u16| (base + n as usize) as u32;
    let points = (0..points)
        .map(|_| {
            let x = r.u16() as f32 / 10. + 1664.;
            let y = r.u16() as f32 / 10. + 3456.;
            let z = i16::from_le_bytes(r.take()) as f32 / 20.;
            [x, y, z]
        })
        .collect();
    let mut walk: Vec<(u32, u32)> = (0..walks)
        .map(|_| (id(base, r.u16()), id(base, r.u16())))
        .collect();
    walk.extend((0..attach).map(|_| (r.u32(), id(base, r.u16()))));
    let drops = (0..drops)
        .map(|_| (id(base, r.u16()), id(base, r.u16())))
        .collect();
    let mut leaps = Vec::new();
    let mut found = Vec::new();
    for _ in 0..jumps {
        let e = (id(base, r.u16()), id(base, r.u16()));
        let [kind] = r.take();
        if kind == LEAP {
            let n = usize::from(r.u16());
            let words = (0..n).map(|_| r.take::<1>()[0]).collect();
            leaps.push((e, String::from_utf8(words).expect("caria_mesh.bin")));
        } else {
            found.push(e);
        }
    }
    let keep = (0..keep).map(|_| (r.u32(), r.u32())).collect();
    let cut = (0..cut).map(|_| (r.u32(), r.u32())).collect();
    assert!(r.0.is_empty());
    Mesh {
        base,
        points,
        walks: walk,
        drops,
        jumps: found,
        leaps,
        keep,
        cut,
    }
}
