//! Where a mod changed the shape of objects. The checked falls and the light's
//! line were made on the game's own shapes: near such an object they prove
//! nothing, everywhere else they stay as good as they were.
//!
//! The list is written beside the path graphs when mods bring such files
//! (`codex_items::altered`); without the file nothing here does anything. It
//! never touches the surveys: one changed verdict would unbind a whole map
//! ([`Graph::surveyed`]).

use super::{Graph, LEAP_COST_M, MapName, NoteKind, Point};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path};

/// The list, beside the graphs.
pub const FILE: &str = "altered.json";
/// How far from the object's box a way still counts as beside it, in metres:
/// the body's width and what a graph point is rounded by.
const BESIDE_M: f32 = 1.;
/// Room for the body over a floor: an object higher than this is over it.
const BODY_M: f32 = 2.;
/// Edge of a square of the lookup in metres.
const SQUARE_M: f32 = 32.;

/// The box around one object, in map pixels and height.
pub type Spot = [Point; 2];

/// What the file holds.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct File {
    /// What it was made from: the paths' own and the mods' files.
    pub fingerprint: String,
    /// The boxes in whole tenths of a metre: a big mod has many.
    spots: HashMap<MapName, Vec<[[i32; 3]; 2]>>,
}

impl File {
    pub fn new(fingerprint: String, spots: HashMap<MapName, Vec<Spot>>) -> File {
        let tenths = |s: Spot| s.map(|p| p.map(|v| (v * 10.).round() as i32));
        let spots = (spots.into_iter())
            .map(|(map, s)| (map, s.into_iter().map(tenths).collect()))
            .collect();
        File { fingerprint, spots }
    }

    pub fn spots(&self, map: MapName) -> Vec<Spot> {
        let metres = |s: &[[i32; 3]; 2]| s.map(|p| p.map(|v| v as f32 / 10.));
        (self.spots.get(&map).into_iter().flatten())
            .map(metres)
            .collect()
    }
}

/// The changed objects of one map.
#[derive(Clone, Debug, Default)]
pub struct Altered {
    /// The boxes with the body's room around them.
    spots: Vec<Spot>,
    squares: HashMap<[i32; 2], Vec<u32>>,
}

fn square(v: f32) -> i32 {
    (v / SQUARE_M).floor() as i32
}

impl Altered {
    pub fn new(spots: &[Spot]) -> Altered {
        let mut out = Altered::default();
        for &[lo, hi] in spots {
            // Written by us, but a broken box must not fill the memory.
            let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            if !size.iter().all(|s| (0. ..=4096.).contains(s)) {
                continue;
            }
            let lo = [lo[0] - BESIDE_M, lo[1] - BESIDE_M, lo[2] - BODY_M];
            let hi = [hi[0] + BESIDE_M, hi[1] + BESIDE_M, hi[2] + BESIDE_M];
            let k = out.spots.len() as u32;
            for x in square(lo[0])..=square(hi[0]) {
                for y in square(lo[1])..=square(hi[1]) {
                    out.squares.entry([x, y]).or_default().push(k);
                }
            }
            out.spots.push([lo, hi]);
        }
        out
    }

    /// The list of a map beside the graphs in `dir`; empty without one.
    pub fn read(dir: &Path, map: MapName) -> Altered {
        std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice::<File>(&b).ok())
            .map(|f| Altered::new(&f.spots(map)))
            .unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.spots.is_empty()
    }

    /// The objects in the squares the box reaches into.
    fn around(&self, lo: Point, hi: Point) -> impl Iterator<Item = &Spot> {
        let of = |a: f32, b: f32| square(a)..=square(b);
        (!self.is_empty())
            .then(|| of(lo[0], hi[0]).flat_map(move |x| of(lo[1], hi[1]).map(move |y| [x, y])))
            .into_iter()
            .flatten()
            .filter_map(|s| self.squares.get(&s))
            .flatten()
            .map(|&k| &self.spots[k as usize])
    }

    /// Whether a changed object is beside the straight line.
    pub fn on_line(&self, a: Point, b: Point) -> bool {
        let (lo, hi) = around(a, b);
        self.around(lo, hi).any(|[from, to]| {
            // The part of the line inside the box, side by side.
            let mut inside = [0f32, 1.];
            (0..3).all(|i| {
                let way = b[i] - a[i];
                if way.abs() < 1e-6 {
                    return (from[i]..=to[i]).contains(&a[i]);
                }
                let [t, u] = [(from[i] - a[i]) / way, (to[i] - a[i]) / way];
                inside = [inside[0].max(t.min(u)), inside[1].min(t.max(u))];
                inside[0] <= inside[1]
            })
        })
    }

    /// Whether one is beside a fall: over the edge first, then down, and
    /// nobody knows where on the way.
    pub fn at_fall(&self, a: Point, b: Point) -> bool {
        let (lo, hi) = around(a, b);
        self.around(lo, hi)
            .any(|[from, to]| (0..3).all(|i| from[i] <= hi[i] && lo[i] <= to[i]))
    }
}

fn around(a: Point, b: Point) -> (Point, Point) {
    (
        std::array::from_fn(|i| a[i].min(b[i])),
        std::array::from_fn(|i| a[i].max(b[i])),
    )
}

impl Graph {
    /// The falls beside changed objects are no longer checked ones. Most
    /// changed shapes block nothing, so they stay ways: at the price of the
    /// other doubtful steps, where a way round wins, and with the words that
    /// say so. Last of all, after everything that checks falls. Says how many
    /// there were.
    pub fn doubt_altered(&mut self, altered: &Altered) -> usize {
        if altered.is_empty() {
            return 0;
        }
        let falls = &self.falls;
        let mut doubted: Vec<_> = (falls.ledges.iter())
            .filter(|(_, k)| matches!(k, NoteKind::Drop | NoteKind::Jump))
            .map(|(e, _)| *e)
            .chain(falls.ways.iter().filter(|(_, w)| w.checked()).map(|w| *w.0))
            .filter(|&(a, b)| altered.at_fall(self.position(a), self.position(b)))
            // Nothing to take back where nothing was proven.
            .filter(|&(a, b)| !self.unproved(a, b) && !self.uncertain_descent(a, b))
            .collect();
        doubted.sort_unstable();
        doubted.dedup();
        let mut leaps: Vec<_> = (doubted.iter())
            .map(|&(a, b)| {
                let price = self.falls.obstruction_cost(a, b);
                // Two doubts together would be the price of a dead end.
                let more = if price < LEAP_COST_M { LEAP_COST_M } else { 0. };
                (a, b, price + more)
            })
            .collect();
        let words = self.node_count().div_ceil(64);
        let falls = &mut *self.falls;
        falls.from.resize(falls.from.len().max(words), 0);
        for &e in &doubted {
            falls.altered.insert(e);
            falls.from[e.0 as usize / 64] |= 1 << (e.0 % 64);
        }
        leaps.append(&mut falls.leap);
        self.take_leaps(leaps);
        doubted.len()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DROP_SUPPORTED, GraphBuilder, OBSTRUCTION_COST_M, UNPROVED};
    use super::*;
    use crate::ways::WorldState;

    #[test]
    fn a_line_or_a_fall_is_beside_an_object_only_near_its_box() {
        let all = Altered::new(&[
            [[100., 100., 10.], [104., 101., 12.]],
            // Over several squares of the lookup.
            [[-200., 300., 0.], [-20., 302., 5.]],
        ]);
        let on = |a, b| all.on_line(a, b);
        assert!(on([90., 100.5, 10.], [120., 100.5, 10.]), "through it");
        assert!(on([90., 101.9, 10.], [120., 101.9, 10.]), "along it");
        assert!(!on([90., 103., 10.], [120., 103., 10.]), "3 m beside it");
        assert!(on([102., 100., 8.5], [102., 90., 8.5]), "under its edge");
        assert!(!on([102., 100., 20.], [102., 90., 20.]), "a floor higher");
        // The box around this line holds the object, the line passes it.
        assert!(!on([80., 90., 10.], [120., 130., 10.]));
        assert!(on([-110., 290., 1.], [-110., 310., 1.]));
        assert!(!on([-10., 290., 1.], [-10., 310., 1.]));
        // Over the edge first, then down: beside what stands at the foot.
        assert!(all.at_fall([96., 100., 20.], [99.5, 100., 10.]));
        assert!(!all.at_fall([90., 100., 20.], [95., 100., 10.]));
        assert!(!Altered::default().at_fall([0.; 3], [1.; 3]));
    }

    #[test]
    fn a_broken_box_is_left_out() {
        for hi in [[f32::NAN; 3], [1e30; 3], [-5.; 3]] {
            assert!(Altered::new(&[[[0.; 3], hi]]).is_empty());
        }
    }

    /// Two equal ledges 200 m apart, both checked; at each a way round of
    /// `round` metres to the foot, or none. The object is at one.
    #[test]
    fn beside_the_object_a_way_round_wins_and_without_one_the_fall_goes_on_unchecked() {
        let dir = std::env::temp_dir().join(format!("codex-altered-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let routes = |round: Option<f32>, spots: Option<Vec<Spot>>| {
            let mut b = GraphBuilder::default();
            let falls = [0., 200.].map(|x| {
                let lip = b.add_node([1000. + x, 1000., 20.]);
                let foot = b.add_node([1006. + x, 1000., 14.]);
                b.add_edge(lip, foot);
                if let Some(round) = round {
                    let far = b.add_node([1003. + x, 1000. + round / 2., 17.]);
                    b.add_two_way(lip, far);
                    b.add_two_way(far, foot);
                }
                (lip, foot)
            });
            let bytes = b.finish(MapName::Overworld).to_bytes();
            let cache = Graph::drop_cache(&bytes, &[DROP_SUPPORTED; 2]);
            std::fs::write(dir.join("overworld.drops.bin"), &cache).unwrap();
            let _ = std::fs::remove_file(dir.join(FILE));
            if let Some(s) = spots {
                let file = File::new("x".into(), HashMap::from([(MapName::Overworld, s)]));
                std::fs::write(dir.join(FILE), serde_json::to_vec(&file).unwrap()).unwrap();
            }
            let mut g = Graph::from_bytes(&bytes).unwrap();
            crate::navigate::bind_drops(&mut g, &dir, &bytes);
            let live = g.with_state(&WorldState::observed()).unwrap_or(g);
            falls.map(|(a, b)| {
                let [x, y, h] = live.position(b);
                let found = live.find(live.position(a), true, [x, y], Some(h)).unwrap();
                assert!(!found.ends_short && !found.no_way_in);
                assert_eq!(found.points.last(), Some(&live.position(b)));
                match &found.notes[..] {
                    [] => "round",
                    [note] => {
                        assert_eq!(note.kind, NoteKind::Drop);
                        match note.text.as_deref() {
                            None => "checked",
                            Some(UNPROVED) => "not checked",
                            Some(other) => panic!("{other}"),
                        }
                    }
                    more => panic!("{more:?}"),
                }
            })
        };
        let at = |x: f32| Some(vec![[[x, 999., 14.], [x + 1., 1001., 16.]]]);
        for round in [None, Some(400.)] {
            for spots in [None, Some(vec![]), at(1100.)] {
                assert_eq!(routes(round, spots), ["checked"; 2]);
            }
        }
        assert_eq!(routes(None, at(1003.)), ["not checked", "checked"]);
        assert_eq!(routes(None, at(1203.)), ["checked", "not checked"]);
        assert_eq!(routes(Some(400.), at(1003.)), ["round", "checked"]);
        // Not at any price.
        assert_eq!(routes(Some(9000.), at(1003.)), ["not checked", "checked"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The falls of the calculated network and those checked by hand too.
    #[test]
    fn a_judged_fall_and_one_checked_by_hand_are_doubted_as_well() {
        let mut b = GraphBuilder::default();
        let a = b.add_node([1000., 1000., 20.]);
        let z = b.add_node([1006., 1000., 14.]);
        b.add_edge(a, z);
        let plain = b.finish(MapName::Overworld);
        let spot = Altered::new(&[[[1002., 999., 14.], [1003., 1001., 16.]]]);
        let mut judged = plain.clone();
        std::sync::Arc::make_mut(&mut judged.exact).points = [0, 2];
        judged.falls.ledges.insert((a, z), NoteKind::Drop);
        judged.falls.from = vec![1];
        let mut priced = judged.clone();
        let mut hand = plain;
        hand.falls.from = vec![1];
        hand.falls.ways.insert(
            (a, z),
            crate::fall::FallWay {
                from: a,
                to: z,
                depth_m: 6.,
                at: [1000., 1000., 20.],
                kind: crate::fall::LEDGE.into(),
                via: "Drop to the ledge".into(),
                landing: None,
                block: String::new(),
                cut: false,
            },
        );
        hand.falls.ledges.insert((a, z), NoteKind::Drop);
        for mut g in [judged, hand] {
            let words = |g: &Graph| g.action_on(&[a, z]).unwrap().text;
            assert!(!g.leg_is_doubtful(a, z) && g.descent_action(a, z).is_some());
            assert_ne!(words(&g).as_deref(), Some(UNPROVED));
            assert_eq!(g.doubt_altered(&spot), 1);
            assert_eq!(words(&g).as_deref(), Some(UNPROVED));
            assert!(g.leg_is_doubtful(a, z) && g.descent_action(a, z).is_none());
            assert_eq!(g.falls.cost(a, z), LEAP_COST_M);
            assert!(!g.uncertain_descent(a, z) && !g.falls.obstructed(a, z));
            assert_eq!(g.doubt_altered(&spot), 0, "once");
        }
        // One that already costs much does not become a dead end.
        priced.set_leaps(&[(a, z, 6000.)]);
        assert_eq!(priced.doubt_altered(&spot), 1);
        assert_eq!(priced.falls.cost(a, z), 6000.);
        priced.falls.altered.clear();
        priced.set_leaps(&[(a, z, LEAP_COST_M - 1.)]);
        assert_eq!(priced.doubt_altered(&spot), 1);
        assert!(priced.falls.cost(a, z) < OBSTRUCTION_COST_M);
        // What it leads through is said first.
        priced.exact_words(&[(a, z)], "Break the crates.");
        let text = priced.action_on(&[a, z]).unwrap().text.unwrap();
        assert_eq!(text, format!("Break the crates. {UNPROVED}"));
    }
}
