//! Ground that hurts whoever stands on it: the Lake of Rot and the lava of
//! the 3D map's own material. The way through stays open, but every metre
//! costs as much as [`DRY_M`] more on dry ground, so a route takes the
//! shortest stretch and the islands, and says what comes.
//!
//! `hurts.bin` holds 1 m cells as runs along x (12 bytes, little endian):
//! map, kind, y, first x, end x, height in cm. Ground that only looks like
//! a swamp or lava and has an ordinary material is not in it.

use super::*;
use std::sync::OnceLock;

/// So many metres of dry ground are taken before one that hurts. The rot
/// takes about 12 of 1,900 health a metre at a run. No single link comes
/// near [`LEAP_COST_M`].
const DRY_M: f32 = 10.0;
/// So much dry ground in a row is a place to stand on: a stretch ends there.
const STAND_M: f32 = 2.0;
/// A single stretch shorter than this needs no words.
const TOLD_M: f32 = 5.0;
/// Stretches with less dry ground between them are told together.
const DRY_GAP_M: f32 = 15.0;
/// Heights of a point over the ground it stands on that still count.
const OVER_M: std::ops::RangeInclusive<f32> = -1.0..=1.6;
/// Links start at most so far from a pool they lead into (the longest over
/// the lake has 241 m).
const REACH_M: f32 = 256.0;
const ROW: usize = 12;
// No single link that leads in may cost like a leap.
const _: () = assert!(DRY_M * REACH_M < LEAP_COST_M);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Rot,
    Lava,
}

impl Kind {
    /// A longer stretch in one go is told as deadly. Measured in the game at
    /// a run: the rot takes 3.6 % of the health a second and kills after
    /// 104 m, the lava 2.2 % every 3.3 m, which kills after about 150 m.
    fn deadly_m(self) -> f32 {
        match self {
            Kind::Rot => 60.0,
            Kind::Lava => 85.0,
        }
    }
}

/// Ground that hurts without a dry place to stand on, on a walk.
struct Stretch {
    kind: Kind,
    /// The step of the walk it begins on.
    step: usize,
    m: f32,
    /// Dry metres since the one before it.
    dry: f32,
}

struct Run {
    kind: Kind,
    x: [i16; 2],
    h: f32,
}

/// The runs of one map by their row.
pub(super) struct Pools(HashMap<i16, Vec<Run>>);

impl Pools {
    fn read(data: &[u8], map: MapName) -> Pools {
        let own = match map {
            MapName::Overworld => 0,
            MapName::Underground => 1,
            MapName::Dlc => 2,
        };
        let mut rows: HashMap<i16, Vec<Run>> = HashMap::new();
        for r in data.as_chunks::<ROW>().0.iter().filter(|r| r[0] == own) {
            let short = |i: usize| i16::from_le_bytes([r[i], r[i + 1]]);
            let kind = match r[1] {
                0 => Kind::Rot,
                1 => Kind::Lava,
                _ => continue,
            };
            rows.entry(short(2)).or_default().push(Run {
                kind,
                x: [short(4), short(6)],
                h: i32::from_le_bytes([r[8], r[9], r[10], r[11]]) as f32 / 100.0,
            });
        }
        Pools(rows)
    }

    /// The pools of the shipped list.
    pub(super) fn of(map: MapName) -> &'static Pools {
        static ALL: [OnceLock<Pools>; 3] = [const { OnceLock::new() }; 3];
        ALL[map as usize].get_or_init(|| Pools::read(include_bytes!("hurts.bin"), map))
    }

    fn at(&self, p: Point) -> Option<Kind> {
        let x = p[0].floor() as i16;
        self.0
            .get(&(p[1].floor() as i16))?
            .iter()
            .find(|r| (r.x[0]..r.x[1]).contains(&x) && OVER_M.contains(&(p[2] - r.h)))
            .map(|r| r.kind)
    }

    /// How much of the straight step hurts (metres), and what it is.
    pub(super) fn on(&self, a: Point, b: Point) -> Option<(Kind, f32)> {
        if self.0.is_empty() {
            return None;
        }
        let mut kind = None;
        let mut wet = 0.0;
        for (p, m) in samples(a, b) {
            if let Some(k) = self.at(p) {
                kind = kind.or(Some(k));
                wet += m;
            }
        }
        kind.map(|k| (k, wet))
    }

    /// The box round all pools, with room for a link that leads in.
    fn around(&self) -> Option<[f32; 4]> {
        let y = |f: fn(f32, f32) -> f32, z| self.0.keys().map(|&y| f32::from(y)).fold(z, f);
        let runs = || self.0.values().flatten();
        let x0 = runs().map(|r| r.x[0]).min()?;
        let x1 = runs().map(|r| r.x[1]).max()?;
        Some([
            f32::from(x0) - REACH_M,
            y(f32::min, f32::MAX) - REACH_M,
            f32::from(x1) + REACH_M,
            y(f32::max, f32::MIN) + REACH_M,
        ])
    }
}

/// The words at the edge of ground that hurts: `m` metres of it in one go,
/// or `again` and again with dry ground between. They fit the banner.
fn words(kind: Kind, m: f32, again: bool) -> String {
    let deadly = m > kind.deadly_m();
    let m = (m / 10.0).ceil() * 10.0;
    let what = match kind {
        Kind::Rot => "Scarlet rot",
        Kind::Lava => "Lava",
    };
    let then = match (kind, again) {
        _ if deadly => {
            return format!("{what} for {m:.0} m. Deadly unless you heal on the way.");
        }
        (Kind::Rot, true) => "Rest on dry ground.",
        (Kind::Rot, false) => "Cross it quickly, then rest.",
        (Kind::Lava, _) => "It burns: cross it quickly.",
    };
    if again {
        format!("{what}, up to {m:.0} m at a time. {then}")
    } else {
        format!("{what} for {m:.0} m. {then}")
    }
}

impl Graph {
    /// Every link over ground that hurts costs more, by the same list as a
    /// suspect leap: routes, orders and the searches for graces read it.
    pub(super) fn price_hurts(&mut self, pools: &Pools) {
        let Some([x0, y0, x1, y1]) = pools.around() else {
            return;
        };
        let mut priced = Vec::new();
        for a in 0..self.pos.len() as u32 {
            let p = self.position(a);
            if !(x0..=x1).contains(&p[0]) || !(y0..=y1).contains(&p[1]) {
                continue;
            }
            for b in self.edges(a) {
                if let Some((_, m)) = pools.on(p, self.position(b)) {
                    priced.push((a, b, m * DRY_M));
                }
            }
        }
        if !priced.is_empty() {
            priced.append(&mut self.falls.leap);
            self.set_leaps(&priced);
        }
    }

    /// The stretches that hurt on the way over `nodes`, looked at every metre.
    fn stretches(&self, pools: &Pools, nodes: &[u32]) -> Vec<Stretch> {
        let mut out: Vec<Stretch> = Vec::new();
        let mut dry = 0.0;
        for (step, w) in nodes.windows(2).enumerate() {
            let [a, b] = [self.position(w[0]), self.position(w[1])];
            for (p, m) in samples(a, b) {
                let Some(kind) = pools.at(p) else {
                    dry += m;
                    continue;
                };
                match out.last_mut() {
                    Some(s) if s.kind == kind && dry < STAND_M => s.m += m,
                    _ => out.push(Stretch { kind, step, m, dry }),
                }
                dry = 0.0;
            }
        }
        out
    }

    /// What to say on the way over `nodes`: where ground that hurts begins,
    /// with the length to cross in one go. A deadly stretch has its own words,
    /// shorter ones close together share theirs. (Index of the step, note.)
    pub(super) fn hurts_on(&self, pools: &Pools, nodes: &[u32]) -> Vec<(usize, WayNote)> {
        // The first step, the longest stretch, whether there are more.
        let mut told: Vec<(usize, Kind, f32, bool)> = Vec::new();
        let deadly = |kind: Kind, m: f32| m > kind.deadly_m();
        for s in self.stretches(pools, nodes) {
            match told.last_mut() {
                // Words of one step are one: the longer stretch has them.
                Some((step, kind, m, again))
                    if *kind == s.kind
                        && (*step == s.step
                            || s.dry < DRY_GAP_M && !deadly(s.kind, s.m) && !deadly(*kind, *m)) =>
                {
                    *m = m.max(s.m);
                    *again = true;
                }
                _ => told.push((s.step, s.kind, s.m, false)),
            }
        }
        told.into_iter()
            .filter(|&(_, _, m, again)| again || m >= TOLD_M)
            .map(|(step, kind, m, again)| {
                let note = WayNote {
                    kind: NoteKind::Hurts,
                    at: self.position(nodes[step]),
                    down_m: 0.0,
                    hp_pct: 0,
                    text: Some(words(kind, m, again)),
                };
                (step, note)
            })
            .collect()
    }
}

/// The middles of the pieces of a straight step, a metre long at most, and
/// their length.
fn samples(a: Point, b: Point) -> impl Iterator<Item = (Point, f32)> {
    let long = dist3(&a, &b);
    let n = long.ceil().max(1.0) as usize;
    (0..n).map(move |i| {
        let t = (i as f32 + 0.5) / n as f32;
        let p = std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t);
        (p, long / n as f32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: u8, y: i16, x: [i16; 2], h: i32) -> Vec<u8> {
        let mut r = vec![2, kind];
        for v in [y, x[0], x[1]] {
            r.extend(v.to_le_bytes());
        }
        r.extend(h.to_le_bytes());
        r
    }

    /// A pool of 20 m x 20 m at height 0 with an island of 4 m x 20 m in it.
    fn pool() -> Pools {
        let rows: Vec<u8> = (10..30)
            .flat_map(|y| [row(0, y, [10, 18], 0), row(0, y, [22, 30], 0)].concat())
            .collect();
        Pools::read(&rows, MapName::Dlc)
    }

    #[test]
    fn the_shipped_list_knows_the_lake_and_not_what_stands_over_it() {
        let data = include_bytes!("hurts.bin");
        assert_eq!(data.len() % ROW, 0);
        assert!(
            data.as_chunks::<ROW>()
                .0
                .iter()
                .all(|r| r[0] < 2 && r[1] < 2)
        );
        assert!(Pools::of(MapName::Dlc).0.is_empty());
        for (map, kind) in [
            (MapName::Underground, Kind::Rot),
            (MapName::Overworld, Kind::Lava),
        ] {
            let pools = Pools::of(map);
            let (y, r) = pools.0.iter().next().unwrap();
            let p = [
                f32::from(r[0].x[0]) + 0.5,
                f32::from(*y) + 0.5,
                r[0].h + 0.7,
            ];
            assert_eq!(pools.at(p), Some(kind));
            assert_eq!(pools.at([p[0], p[1], p[2] + 20.0]), None);
            assert_eq!(pools.at([p[0], p[1], p[2] - 20.0]), None);
        }
    }

    #[test]
    fn a_way_round_wins_over_the_rot_while_it_is_not_too_long() {
        // Straight through the pool, or round it by a point `out` m aside.
        let made = |out: f32| {
            let mut b = GraphBuilder::default();
            for p in [[5.5, 20.5], [15.5, 20.5], [25.5, 20.5], [35.5, 20.5]] {
                b.add_node([p[0], p[1], 0.7]);
            }
            b.add_node([5.5, 20.5 + out, 0.7]);
            b.add_node([35.5, 20.5 + out, 0.7]);
            for (x, y) in [(0, 1), (1, 2), (2, 3), (0, 4), (4, 5), (5, 3)] {
                b.add_two_way(x, y);
            }
            let mut g = b.finish(MapName::Dlc);
            g.price_hurts(&pool());
            g
        };
        let find = |g: &Graph| {
            g.find([5.5, 20.5, 0.7], true, [35.5, 20.5], Some(0.7))
                .unwrap()
        };
        // A straight way comes back as its two ends: the length tells.
        let through = |g: &Graph| find(g).length_m < 31.0;
        assert!(!through(&made(50.0)));
        assert!(through(&made(100.0)));
        let g = made(100.0);
        assert!(!find(&g).no_way_in && !find(&g).ends_short);
        // Dry links cost nothing more, wet ones as much either way.
        assert_eq!(g.falls.cost(4, 5), 0.0);
        assert_eq!(g.falls.cost(1, 2), g.falls.cost(2, 1));
        assert!((40.0..80.0).contains(&g.falls.cost(1, 2)));
    }

    fn walk(xs: &[f32]) -> (Graph, Vec<u32>) {
        let mut b = GraphBuilder::default();
        for &x in xs {
            b.add_node([x, 20.5, 0.7]);
        }
        let last = xs.len() as u32 - 1;
        for a in 0..last {
            b.add_two_way(a, a + 1);
        }
        (b.finish(MapName::Dlc), (0..=last).collect())
    }

    /// A row of rot along y = 20 from x to x, one after the other.
    fn rot(xs: &[[i16; 2]]) -> Pools {
        let rows: Vec<u8> = xs.iter().flat_map(|&x| row(0, 20, x, 0)).collect();
        Pools::read(&rows, MapName::Dlc)
    }

    #[test]
    fn short_stretches_close_together_are_told_once_where_they_begin() {
        let (g, nodes) = walk(&[0.5, 5.5, 15.5, 25.5, 35.5, 45.5]);
        let [(1, note)] = &g.hurts_on(&pool(), &nodes)[..] else {
            panic!()
        };
        assert_eq!((note.kind, note.at), (NoteKind::Hurts, g.position(1)));
        // Two stretches of 8 m, not one of 16.
        assert_eq!(note.text, Some(words(Kind::Rot, 8.0, true)));
        assert!(g.hurts_on(&pool(), &nodes[..2]).is_empty());
    }

    #[test]
    fn a_long_stretch_without_dry_ground_is_told_as_deadly() {
        let (g, nodes) = walk(&[0.0, 10.0, 40.0, 50.0, 60.0, 130.0, 150.0]);
        let told = |xs: &[[i16; 2]]| -> Vec<(usize, String)> {
            g.hurts_on(&rot(xs), &nodes)
                .into_iter()
                .map(|(i, n)| (i, n.text.unwrap()))
                .collect()
        };
        // Dry ground at 40 to 50 m: only what lies behind it is deadly.
        assert_eq!(
            told(&[[10, 40], [50, 130]]),
            [
                (1, words(Kind::Rot, 30.0, false)),
                (3, words(Kind::Rot, 80.0, false))
            ]
        );
        assert!(words(Kind::Rot, 80.0, false).contains("80 m. Deadly"));
        assert!(told(&[[10, 13]]).is_empty());
        // A metre of dry ground is no place to rest, three metres are.
        assert_eq!(
            told(&[[10, 50], [51, 80]]),
            [(1, words(Kind::Rot, 69.0, false))]
        );
        assert_eq!(
            told(&[[10, 50], [53, 80]]),
            [(1, words(Kind::Rot, 40.0, true))]
        );
        assert!(!words(Kind::Rot, 60.0, false).contains("Deadly"));
        assert!(!words(Kind::Lava, 80.0, false).contains("Deadly"));
        assert!(words(Kind::Lava, 90.0, true).contains("Deadly"));
    }

    #[test]
    fn the_words_fit_the_banner() {
        for k in [Kind::Rot, Kind::Lava] {
            for (m, again) in [(40.0, false), (40.0, true), (1234.0, false)] {
                let w = words(k, m, again);
                assert!(w.chars().count() <= crate::itemgates::SAYS_MAX, "{w}");
            }
        }
    }
}
