//! In-game self-test of the coordinate tracking.
//!
//! Only runs when the player enables it (a flag file next to the DLL, for
//! test saves). It moves the character by known offsets for a few frames
//! and checks that the computed global position moved by the same amount,
//! across physics re-centring and tile borders, then moves it back.

use serde::Serialize;

use crate::coords::Global;
use crate::tracker::{Position, Status};

/// Frames the position must be tracked before the test starts.
const SETTLE_FRAMES: u32 = 120;
/// Frames to wait after a move before measuring.
const MEASURE_AFTER: u32 = 4;
/// Frames to wait after moving back before the next hop.
const RECOVER_FRAMES: u32 = 30;
/// A hop passes when the horizontal error is below this (metres).
pub const TOLERANCE_M: f32 = 1.0;

pub const HOPS: [[f32; 3]; 8] = [
    [100.0, 0.0, 0.0],
    [0.0, 0.0, 100.0],
    [-100.0, 0.0, 0.0],
    [0.0, 0.0, -100.0],
    [300.0, 0.0, 0.0],
    [0.0, 0.0, 300.0],
    [-300.0, 0.0, 0.0],
    [0.0, 0.0, -300.0],
];

/// What the game side should do this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Nothing,
    /// Add this offset to the player's physics position.
    MoveBy([f32; 3]),
}

#[derive(Clone, Debug, Serialize)]
pub struct HopResult {
    pub requested: [f32; 3],
    pub measured: [f32; 3],
    pub horizontal_error_m: f32,
    pub passed: bool,
    pub block_before: String,
    pub block_after: String,
    pub frame_before: String,
    pub frame_after: String,
    pub chunk_before: [f32; 3],
    pub chunk_after: [f32; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub finished: bool,
    pub passed: bool,
    pub note: String,
    pub start_block: String,
    pub hops: Vec<HopResult>,
}

#[derive(Debug)]
enum Phase {
    Settling(u32),
    Moved {
        hop: usize,
        wait: u32,
        before: Box<Position>,
    },
    Recovering {
        hop: usize,
        wait: u32,
    },
    Done,
}

pub struct SelfTest {
    phase: Phase,
    report: Report,
}

impl Default for SelfTest {
    fn default() -> Self {
        Self::new()
    }
}

fn delta(a: &Global, b: &Global) -> [f32; 3] {
    [b.x - a.x, b.y - a.y, b.z - a.z]
}

impl SelfTest {
    pub fn new() -> Self {
        Self {
            phase: Phase::Settling(0),
            report: Report {
                finished: false,
                passed: false,
                note: "waiting for a stable position".into(),
                start_block: String::new(),
                hops: Vec::new(),
            },
        }
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    pub fn is_done(&self) -> bool {
        matches!(self.phase, Phase::Done)
    }

    fn finish(&mut self, note: &str) -> Action {
        self.report.finished = true;
        self.report.passed =
            self.report.hops.len() == HOPS.len() && self.report.hops.iter().all(|h| h.passed);
        self.report.note = note.into();
        self.phase = Phase::Done;
        Action::Nothing
    }

    /// Advances one game frame given the position computed this frame.
    pub fn step(&mut self, pos: &Position) -> Action {
        let tracking = pos.status == Status::Tracking && pos.global.is_some();
        match &mut self.phase {
            Phase::Done => Action::Nothing,
            Phase::Settling(n) => {
                if !tracking {
                    *n = 0;
                    return Action::Nothing;
                }
                *n += 1;
                if *n < SETTLE_FRAMES {
                    return Action::Nothing;
                }
                self.report.start_block = pos.block.clone();
                self.report.note = "running".into();
                self.phase = Phase::Moved {
                    hop: 0,
                    wait: 0,
                    before: Box::new(pos.clone()),
                };
                Action::MoveBy(HOPS[0])
            }
            Phase::Moved { hop, wait, before } => {
                *wait += 1;
                if *wait < MEASURE_AFTER {
                    return Action::Nothing;
                }
                let hop = *hop;
                let before = before.clone();
                let (Some(g0), Some(g1)) = (before.global, pos.global) else {
                    return self.finish("position lost during a hop");
                };
                let measured = delta(&g0, &g1);
                let want = HOPS[hop];
                let err =
                    ((measured[0] - want[0]).powi(2) + (measured[2] - want[2]).powi(2)).sqrt();
                self.report.hops.push(HopResult {
                    requested: want,
                    measured,
                    horizontal_error_m: err,
                    passed: err < TOLERANCE_M,
                    block_before: before.block.clone(),
                    block_after: pos.block.clone(),
                    frame_before: before.frame.clone(),
                    frame_after: pos.frame.clone(),
                    chunk_before: before.debug.chunk,
                    chunk_after: pos.debug.chunk,
                });
                self.phase = Phase::Recovering { hop, wait: 0 };
                // Go back by exactly what was measured.
                Action::MoveBy([-measured[0], -measured[1], -measured[2]])
            }
            Phase::Recovering { hop, wait } => {
                *wait += 1;
                if *wait < RECOVER_FRAMES {
                    return Action::Nothing;
                }
                let next = *hop + 1;
                if next >= HOPS.len() {
                    return self.finish("done");
                }
                if !tracking {
                    return self.finish("position lost while recovering");
                }
                self.phase = Phase::Moved {
                    hop: next,
                    wait: 0,
                    before: Box::new(pos.clone()),
                };
                Action::MoveBy(HOPS[next])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coords::Global;

    fn at(x: f32, z: f32) -> Position {
        let mut p = Position::with_status(Status::Tracking, 0);
        p.global = Some(Global {
            grid_area: 60,
            x,
            y: 0.0,
            z,
        });
        p
    }

    /// Simulates a game that applies moves exactly.
    #[test]
    fn exact_moves_pass() {
        let mut t = SelfTest::new();
        let (mut x, mut z) = (10_000.0f32, 9_000.0f32);
        for _ in 0..10_000 {
            match t.step(&at(x, z)) {
                Action::MoveBy(d) => {
                    x += d[0];
                    z += d[2];
                }
                Action::Nothing => {}
            }
            if t.is_done() {
                break;
            }
        }
        let r = t.report();
        assert!(r.finished && r.passed, "{r:?}");
        assert_eq!(r.hops.len(), HOPS.len());
        // Ends where it started.
        assert!((x - 10_000.0).abs() < 0.01 && (z - 9_000.0).abs() < 0.01);
    }

    /// A game that ignores the moves fails every hop.
    #[test]
    fn ignored_moves_fail() {
        let mut t = SelfTest::new();
        for _ in 0..10_000 {
            t.step(&at(1.0, 1.0));
            if t.is_done() {
                break;
            }
        }
        let r = t.report();
        assert!(r.finished && !r.passed);
        assert!(r.hops.iter().all(|h| !h.passed));
    }

    #[test]
    fn waits_for_tracking() {
        let mut t = SelfTest::new();
        let none = Position::with_status(Status::NoPlayer, 0);
        for _ in 0..500 {
            assert_eq!(t.step(&none), Action::Nothing);
        }
        assert!(!t.is_done());
    }
}
