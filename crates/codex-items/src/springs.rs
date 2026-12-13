//! Spiritsprings: the winds that throw the spectral steed up a cliff, and
//! in which a fall from above does no harm.
//!
//! The map layouts hold them as points of kinds of their own
//! ([`msb::POINT_JUMP`], [`msb::POINT_FALL`]; the developers' names for
//! them read "mounted great jump" and "great jump, descending"), in the
//! Lands Between, below them and in the Realm of Shadow alike:
//!
//! - **the jump**: a sphere at the wind's foot, with the jump height in
//!   metres. The steed's own jump comes on top of it, so the ground
//!   reached may lie higher than that height says;
//! - **the fall**: an upright cylinder over the same spot, as tall as the
//!   cliff: inside it a fall on the steed is safe. A few springs have
//!   none (their jump is a way up only), two share one (the two steps of
//!   the cliff below the Stranded Graveyard);
//! - **sealed** springs (the Realm of Shadow's, [`msb::POINT_SEALED_JUMP`])
//!   work once their stone cairn is broken.
//!
//! Where a jump lands is not in the files: the build looks at the walking
//! graph for the ground above each spring
//! (`codex_core::paths::Graph::place_springs`) and makes a connection of
//! each ledge found; a spring without ground above it on the graph is
//! kept as a mark for the map and joins nothing.

use codex_core::coords::WorldMapper;
use codex_core::paths::{LinkEnd, Spring, SpringFall};

use crate::links::place;
use crate::{msb, parse_block};

/// A point placed twice (in two layouts that overlap) is one spring:
/// nearer than this on the map and in height.
const SAME_M: f32 = 2.0;
/// A fall's cylinder belongs to the jump that stands in it: its foot at
/// most this far outside the cylinder's wall, and this far under its
/// floor.
const FALL_EDGE_M: f32 = 2.0;
const FALL_FLOOR_M: f32 = 6.0;

/// The springs' points of the layouts read so far.
#[derive(Default)]
pub struct Found {
    /// (sealed, where, jump height)
    jumps: Vec<(bool, LinkEnd, f32)>,
    /// (where the cylinder's foot is, radius, height)
    falls: Vec<(LinkEnd, f32, f32)>,
}

fn apart(a: &LinkEnd, b: &LinkEnd) -> f32 {
    (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1])
}

impl Found {
    /// Adds the spring points of one layout.
    pub fn add_block(&mut self, block: &str, layout: &msb::Msb, mapper: &WorldMapper) {
        let Some(block) = parse_block(block) else {
            return;
        };
        for j in &layout.jumps {
            let Some(at) = place(block, j.pos, mapper) else {
                continue;
            };
            let same = |o: &LinkEnd| {
                o.map == at.map && apart(o, &at) < SAME_M && (o.at[2] - at.at[2]).abs() < SAME_M
            };
            let jump = matches!(j.kind, msb::POINT_JUMP | msb::POINT_SEALED_JUMP);
            let fall = matches!(j.kind, msb::POINT_FALL | msb::POINT_SEALED_FALL);
            if jump && j.height > 0.0 && !self.jumps.iter().any(|o| same(&o.1)) {
                self.jumps
                    .push((j.kind == msb::POINT_SEALED_JUMP, at, j.height));
            }
            if fall && j.half[0] > 0.0 && j.tall > 0.0 && !self.falls.iter().any(|o| same(&o.0)) {
                self.falls.push((at, j.half[0].max(j.half[1]), j.tall));
            }
        }
    }

    /// The springs, each with the fall it stands in, in a fixed order
    /// (by map, then west to east).
    pub fn springs(&self) -> Vec<Spring> {
        let mut out: Vec<Spring> = self
            .jumps
            .iter()
            .map(|&(sealed, at, rise)| {
                let fall = self
                    .falls
                    .iter()
                    .filter(|(f, radius, tall)| {
                        f.map == at.map
                            && apart(f, &at) <= radius + FALL_EDGE_M
                            && at.at[2] >= f.at[2] - FALL_FLOOR_M
                            && at.at[2] < f.at[2] + tall
                    })
                    .min_by(|a, b| apart(&a.0, &at).total_cmp(&apart(&b.0, &at)))
                    .map(|(f, radius, tall)| SpringFall {
                        at: [f.at[0], f.at[1]],
                        radius: *radius,
                        top: f.at[2] + tall,
                    });
                Spring {
                    map: at.map,
                    at: at.at,
                    rise,
                    fall,
                    sealed,
                    tops: Vec::new(),
                }
            })
            .collect();
        out.sort_by(|a, b| {
            (a.map, a.at[0].to_bits(), a.at[1].to_bits()).cmp(&(
                b.map,
                b.at[0].to_bits(),
                b.at[1].to_bits(),
            ))
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use codex_core::coords::MapName;

    fn jump(kind: i32, pos: [f32; 3], height: f32) -> msb::Jump {
        msb::Jump {
            kind,
            pos,
            yaw: 0.0,
            half: [5.0, 5.0],
            tall: 0.0,
            height,
            entity: 0,
        }
    }

    fn fall(kind: i32, pos: [f32; 3], radius: f32, tall: f32) -> msb::Jump {
        msb::Jump {
            kind,
            pos,
            yaw: 0.0,
            half: [radius, radius],
            tall,
            height: 0.0,
            entity: 0,
        }
    }

    #[test]
    fn springs_come_from_the_layouts_points() {
        let layout = msb::Msb {
            jumps: vec![
                // A spring and its fall, a little under it.
                jump(msb::POINT_JUMP, [10.0, 100.0, 20.0], 45.0),
                fall(msb::POINT_FALL, [11.0, 96.0, 20.0], 17.0, 50.0),
                // Two steps of one cliff share the lower one's fall.
                jump(msb::POINT_JUMP, [-27.0, 0.0, 85.0], 20.0),
                jump(msb::POINT_JUMP, [-4.0, 39.5, 90.0], 70.0),
                fall(msb::POINT_FALL, [-24.0, -13.0, 100.0], 24.0, 110.0),
                // A way up only: no fall over it (the next one is too
                // far, and one right over it starts too high).
                jump(msb::POINT_JUMP, [100.0, 50.0, -100.0], 40.0),
                fall(msb::POINT_FALL, [100.0, 80.0, -100.0], 12.0, 30.0),
                // A sealed spring with its own kind of fall.
                jump(msb::POINT_SEALED_JUMP, [-90.0, 300.0, -90.0], 60.0),
                fall(msb::POINT_SEALED_FALL, [-90.0, 301.0, -90.0], 12.0, 66.0),
                // Points that are no spring: no height, no size.
                jump(msb::POINT_JUMP, [0.0, 0.0, 0.0], 0.0),
                fall(msb::POINT_FALL, [50.0, 0.0, 50.0], 0.0, 0.0),
            ],
            ..Default::default()
        };
        let mapper = WorldMapper::new(Vec::new());
        let mut found = Found::default();
        found.add_block("m60_42_36_00", &layout, &mapper);
        // The same layout again (a point in two overlapping blocks'
        // files): nothing twice.
        found.add_block("m60_42_36_00", &layout, &mapper);
        found.add_block("nonsense", &layout, &mapper);
        let s = found.springs();
        assert_eq!(s.len(), 5);
        assert!(
            s.iter()
                .all(|s| s.map == MapName::Overworld && s.tops.is_empty())
        );
        // West to east.
        assert!(s.windows(2).all(|w| w[0].at[0] <= w[1].at[0]));
        let of = |rise: f32| s.iter().find(|s| s.rise == rise).unwrap();
        let plain = of(45.0);
        assert_eq!(plain.at[2], 100.0);
        let f = plain.fall.unwrap();
        assert_eq!((f.radius, f.top), (17.0, 146.0));
        assert!(!plain.sealed);
        // Both steps stand in the one fall.
        assert_eq!(of(20.0).fall, of(70.0).fall);
        assert_eq!(of(20.0).fall.unwrap().top, 97.0);
        assert!(of(40.0).fall.is_none());
        let sealed = of(60.0);
        assert!(sealed.sealed && sealed.fall.is_some());
        // The Realm of Shadow's blocks land on its map.
        let mut dlc = Found::default();
        dlc.add_block("m61_46_46_00", &layout, &mapper);
        assert!(dlc.springs().iter().all(|s| s.map == MapName::Dlc));
    }
}
