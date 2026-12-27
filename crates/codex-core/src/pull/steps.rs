//! Collision evidence attached to a single pinned graph step. The two
//! sides of a ledge are separate walks, never a segment between floors.
use super::{Drawing, Point};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub enum Step {
    Walk(Vec<Point>),
    Edge {
        approach: Vec<Point>,
        landing: Vec<Point>,
        kind: Edge,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Edge {
    /// A walkable landing directly below an open lip.
    Down,
    /// A potentially fatal fall before the route reaches its next floor.
    Danger,
    /// No continuous walk and no verified direction to offer.
    Unknown,
}

impl Drawing {
    pub fn step(&self, i: usize) -> Option<&Step> {
        let j = self.pieces.partition_point(|p| p.last <= i);
        let p = self.pieces.get(j)?;
        if p.first != i || p.last != i + 1 {
            return None;
        }
        p.step.as_ref()
    }

    /// Keep the graph indices for the cursor and actions. Insert the
    /// sampled ground only after splitting, including a one-point run
    /// between two drops.
    pub(crate) fn ground_run(&self, range: std::ops::Range<usize>) -> Option<Vec<Point>> {
        if range.is_empty() {
            return None;
        }
        let mut points = if range.len() == 1 {
            vec![self.plan.points.get(range.start)?.map(|v| v as f32)]
        } else {
            self.run(range.clone())?
        };
        if let Some(Step::Edge { landing, .. }) =
            range.start.checked_sub(1).and_then(|i| self.step(i))
        {
            points.splice(..0, landing.iter().copied());
        }
        if let Some(Step::Edge { approach, .. }) = self.step(range.end - 1) {
            points.extend_from_slice(approach);
        }
        Some(points)
    }
}
