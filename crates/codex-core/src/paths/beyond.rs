//! Places the walking network has no ground at, because the game only carries
//! the player there: the Chapel of Anticipation behind its sending gate, and
//! the arenas of the last fight. Such a place stands for its gate, as a small
//! dungeon does for its entrance: a way to it ends where the gate is used,
//! and what the gate asks for is said there.
//!
//! One rule for all of them. An area counts only on a graph that has the
//! ground before its gate and none in the area itself, and only while its gate
//! still leads there ([`Gate::unless`]).
//!
//! With the area's ground in the table the rides of `rides.tsv` lead on from
//! the same gates, and this rule is off.

use super::{Graph, Link, LinkEnd, LinkKind, MapName, Point, dist3};
use crate::ways::{Blocked, Gate, GateKind, WorldState};

struct Area {
    map: MapName,
    kind: LinkKind,
    entity: u32,
    /// Where the gate stands, the ground a walk to it ends on, and where it
    /// lets out.
    gate: Point,
    ground: Point,
    lands: Point,
    /// The space it lets out into: low and high corners.
    boxes: &'static [[Point; 2]],
    /// The key it takes and the flag it is open for good by.
    key: Option<(u32, u32)>,
    /// It leads nowhere any more once this is on.
    over: Option<u32>,
    /// What the player does there.
    words: &'static str,
    /// What is said while it is shut.
    shut: &'static str,
    source: &'static str,
}

const AREAS: &[Area] = &[
    Area {
        map: MapName::Overworld,
        kind: LinkKind::Portal,
        entity: 1034471610,
        gate: [1543.9, 4567.8, 358.9],
        ground: [1543.8, 4567.2, 359.0],
        lands: [2840.2, 6608.0, 314.7],
        boxes: &[[[2740., 6580., 300.], [2870., 6810., 360.]]],
        key: Some((8186, 1034470610)),
        over: None,
        words: "Use the sending gate.",
        shut: "Needs an Imbued Sword Key",
        source: "m60_34_47 events 90005605 and 1034472611",
    },
    Area {
        map: MapName::Overworld,
        kind: LinkKind::Warp,
        entity: 19001500,
        gate: [4582.6, 3800.6, 1166.6],
        ground: [4572.0, 3786.2, 1166.5],
        lands: [4679.0, 3939.2, 1189.8],
        // The first arena, and the one the game carries the player on to.
        boxes: &[
            [[4600., 3860., 1170.], [4750., 4010., 1215.]],
            [[4600., 3895., 335.], [4810., 4105., 400.]],
        ],
        key: None,
        over: Some(19000800),
        words: "Go in here to the last fight.",
        shut: "",
        source: "m19_00 event 19002500",
    },
];

/// Whether `p` lies in one of the areas, whatever ground is there.
#[cfg(test)]
pub(crate) fn apart(map: MapName, p: &Point) -> bool {
    AREAS.iter().any(|a| a.map == map && a.holds(p))
}

/// An area without ground on a graph, as the graph's world leaves its gate.
#[derive(Clone, Debug, PartialEq)]
pub struct Beyond {
    area: usize,
    /// The gate as a connection: from where it stands to where it lets out.
    pub link: Link,
    /// The ground a walk to it ends on.
    pub ground: Point,
    /// The player can go through: it is open, or what it takes is held.
    pub open: bool,
    /// What keeps the player out, said at the gate.
    pub shut: Option<Blocked>,
}

impl Beyond {
    pub fn holds(&self, p: &Point) -> bool {
        AREAS[self.area].holds(p)
    }

    pub fn gate(&self) -> &Gate {
        self.link.gate.as_ref().expect("made with a gate")
    }

    pub(crate) fn passes(&self, state: &WorldState) -> bool {
        let g = self.gate();
        !state.known || g.open_in(state) || g.items_held(state)
    }
}

impl Area {
    fn holds(&self, p: &Point) -> bool {
        let within = |[lo, hi]: &[Point; 2]| (0..3).all(|i| (lo[i]..=hi[i]).contains(&p[i]));
        self.boxes.iter().any(within)
    }

    fn link(&self) -> Link {
        let kind = if self.key.is_some() {
            GateKind::Key
        } else {
            GateKind::Event
        };
        let mut gate = Gate::transition(kind, self.entity, self.gate, self.source.into());
        gate.text = self.shut.into();
        gate.free = self.key.is_none();
        gate.item = self.key.map(|k| k.0);
        gate.flags = self.key.iter().map(|k| k.1).collect();
        gate.unless = self.over.into_iter().collect();
        let end = |at| LinkEnd { map: self.map, at };
        Link {
            kind: self.kind,
            from: end(self.gate),
            to: end(self.lands),
            two_way: false,
            needs: None,
            entity: self.entity,
            name: Some(self.words.into()),
            gate: Some(gate),
            doubtful: false,
        }
    }
}

/// Where a way on from the place `p` starts: at its gate, when it lies in
/// such an area. For a place, never for the player, who may stand in there.
pub fn leaves(map: MapName, p: Point) -> Point {
    let area = AREAS.iter().find(|a| a.map == map && a.holds(&p));
    area.map_or(p, |a| a.ground)
}

/// Whether both places lie in one such area: no walk between them is known,
/// and none is asked of the gate.
pub fn together(map: MapName, a: &Point, b: &Point) -> bool {
    (AREAS.iter()).any(|x| x.map == map && x.holds(a) && x.holds(b))
}

impl Graph {
    /// Finds the areas this graph has no ground in but a gate to. None of them
    /// is open until a world is known ([`Graph::with_state`]).
    pub(crate) fn find_beyond(&mut self) {
        let made = (AREAS.iter().enumerate())
            .filter(|(_, a)| a.map == self.map)
            .filter(|(_, a)| {
                self.near(a.ground[0], a.ground[1], 2.)
                    .any(|n| dist3(&self.position(n), &a.ground) <= 2.)
                    && !self.pos.iter().any(|p| a.holds(p))
            })
            .map(|(area, a)| Beyond {
                area,
                link: a.link(),
                ground: a.ground,
                open: false,
                shut: None,
            });
        self.beyond = made.collect();
    }

    /// The areas as `state` leaves them; one whose gate leads there no more is
    /// none.
    pub(crate) fn beyond_in(&self, state: &WorldState) -> Vec<Beyond> {
        (self.beyond.iter())
            .filter(|b| !b.gate().shut_for_good(state))
            .map(|b| {
                let open = b.passes(state);
                let shut = (!open).then(|| b.link.stop(false, state)).flatten();
                Beyond {
                    open,
                    shut,
                    ..b.clone()
                }
            })
            .collect()
    }

    /// The area the place `to` at height `h` lies in, its gate open or not.
    pub fn beyond_at(&self, to: [f32; 2], h: Option<f32>) -> Option<&Beyond> {
        let p = [to[0], to[1], h?];
        self.beyond.iter().find(|b| b.holds(&p))
    }

    pub(crate) fn beyond(&self) -> &[Beyond] {
        &self.beyond
    }

    /// Where a way to a place in such an area ends while its gate is open.
    pub(super) fn beyond_end(&self, to: [f32; 2], h: Option<f32>) -> Option<Point> {
        self.beyond_at(to, h).filter(|b| b.open).map(|b| b.ground)
    }
}

#[cfg(test)]
mod tests;
