//! Falls of the base network that lead straight through rock: a ceiling, a
//! wall or a floor of the 3D map stands in every way through the air from
//! the edge to the landing. They are no way in this direction. Two falls of
//! about 20 m through free air, which kill, are listed with them.
//!
//! `rock.bin` holds one fall per row (14 bytes, little endian): the map,
//! then edge and landing in quarter metres (x, y, x, y, height, height).
//! Falls walked in the game are not in it.

use super::*;
use std::collections::HashSet;

const ROW: usize = 14;

fn falls(map: MapName) -> impl Iterator<Item = [Point; 2]> {
    let rows = include_bytes!("rock.bin").as_chunks::<ROW>().0.iter();
    rows.filter(move |r| r[0] == map as u8).map(|r| {
        let across = |i: usize| f32::from(u16::from_le_bytes([r[i], r[i + 1]])) / 4.0;
        let height = |i: usize| f32::from(i16::from_le_bytes([r[i], r[i + 1]])) / 4.0;
        [
            [across(2), across(4), height(10)],
            [across(6), across(8), height(12)],
        ]
    })
}

impl Graph {
    /// Takes those falls out. A build of the network that does not hold one
    /// of them loses nothing.
    pub(super) fn cut_rock_falls(&self, blocked: &mut HashSet<(u32, u32)>) {
        for [from, to] in falls(self.map) {
            let same = |n: u32, p: &Point| dist3(&self.position(n), p) < 0.05;
            for a in self.index.near(from[0], from[1], 0.5) {
                if same(a, &from) {
                    blocked.extend(self.edges(a).filter(|&b| same(b, &to)).map(|b| (a, b)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_a_fall_and_none_was_walked() {
        assert_eq!(include_bytes!("rock.bin").len() % ROW, 0);
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            for [from, to] in falls(map) {
                assert!(from[2] - to[2] > 3.0, "{from:?} -> {to:?}");
                let near = |p: &Point, q: &Point| dist3(p, q) < 0.5;
                let walked = measured::all(map);
                assert!(
                    !(walked.iter()).any(|(_, [a, b])| near(a, &from) && near(b, &to)),
                    "{from:?} -> {to:?} was walked"
                );
            }
        }
    }

    #[test]
    fn a_fall_through_rock_goes_and_the_way_up_stays() {
        let [from, to] = falls(MapName::Overworld).next().unwrap();
        let mut b = GraphBuilder::default();
        let (edge, end) = (b.add_node(from), b.add_node(to));
        let beside = b.add_node([to[0] + 1.0, to[1], to[2]]);
        b.add_two_way(edge, end);
        b.add_edge(edge, beside);
        let mut blocked = HashSet::new();
        b.finish(MapName::Overworld).cut_rock_falls(&mut blocked);
        assert_eq!(blocked, HashSet::from([(edge, end)]));
    }
}
