//! Test-only: picks up an item, to check that the page sees it live.
//!
//! Enabled only by the flag file `wayfarers_codex_pickup.txt` next to the
//! DLL (scripted runs with the test save). Each line names an item that
//! lies on the ground: `<grid block> <flag> <x> <y> <z>`, the position in
//! the block's metres (`m60_42_36 1042367060 -62.0 92.9 87.4`). Once the
//! self-test is done and the item list is built, it takes the first item
//! whose flag is not set yet, moves the character onto it, and presses the
//! interact key (E, the default binding) until the game sets the flag, as
//! it does when a player picks the item up. The report (`/api/pickup`,
//! `wayfarers_codex_pickup.json`) says when.

use std::path::Path;

use codex_core::tracker::{Position, Status};
use serde::Serialize;

use crate::game::log;
use crate::items::{FLAGS, FlagReader};

const SETTLE_FRAMES: u32 = 60;
const MOVE_FRAMES: u32 = 45;
const PRESS_EVERY: u32 = 90;
const MAX_PRESSES: u32 = 8;
const MAX_MOVES: u32 = 3;

#[derive(Clone, Debug)]
struct Candidate {
    flag: u32,
    /// Global grid metres (x, y, z).
    target: [f32; 3],
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub phase: &'static str,
    /// Items of the list already picked up in the test save.
    pub already_picked: Vec<u32>,
    pub flag: Option<u32>,
    pub flag_before: Option<bool>,
    pub flag_after: Option<bool>,
    /// Distance from the item when the presses began (metres, flat).
    pub distance_m: Option<f32>,
    pub presses: u32,
    /// When the game set the flag.
    pub picked_unix_ms: Option<u64>,
    pub finished: bool,
    pub passed: bool,
    pub note: String,
}

enum Phase {
    Waiting(u32),
    Moving { frames: u32, moves: u32 },
    Pressing { frames: u32 },
    Done,
}

pub struct Pickup {
    candidates: Vec<Candidate>,
    chosen: Option<Candidate>,
    phase: Phase,
    report: Report,
    pub written: bool,
}

fn parse_line(line: &str) -> Option<Candidate> {
    let w: Vec<&str> = line.split_whitespace().collect();
    let [block, flag, x, y, z] = w[..] else {
        return None;
    };
    let mut parts = block.strip_prefix('m')?.split('_');
    let area: u8 = parts.next()?.parse().ok()?;
    let bx: f32 = parts.next()?.parse().ok()?;
    let bz: f32 = parts.next()?.parse().ok()?;
    if !matches!(area, 60 | 61) {
        return None;
    }
    let (x, y, z): (f32, f32, f32) = (x.parse().ok()?, y.parse().ok()?, z.parse().ok()?);
    Some(Candidate {
        flag: flag.parse().ok()?,
        target: [bx * 256.0 + x, y, bz * 256.0 + z],
    })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Pickup {
    pub fn from_flag_file(dir: &Path) -> Option<Pickup> {
        let text = std::fs::read_to_string(dir.join("wayfarers_codex_pickup.txt")).ok()?;
        let candidates: Vec<Candidate> = text.lines().filter_map(parse_line).collect();
        log(&format!("pickup test enabled: {} items", candidates.len()));
        Some(Pickup {
            candidates,
            chosen: None,
            phase: Phase::Waiting(0),
            report: Report {
                phase: "waiting",
                ..Default::default()
            },
            written: false,
        })
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    pub fn is_done(&self) -> bool {
        matches!(self.phase, Phase::Done)
    }

    fn finish(&mut self, passed: bool, note: String) {
        log(&format!("pickup test finished: passed={passed}: {note}"));
        self.report.passed = passed;
        self.report.finished = true;
        self.report.note = note;
        self.report.phase = "done";
        self.phase = Phase::Done;
    }

    /// Called every frame with the player in the world; `ready`: the other
    /// tests are done. Gives a move for the character, if any.
    pub fn step(&mut self, p: &Position, ready: bool, _frame: u64) -> Option<[f32; 3]> {
        let tracking = p.status == Status::Tracking;
        let global = p.global.filter(|g| g.grid_area == 60 || g.grid_area == 61);
        match &mut self.phase {
            Phase::Done => None,
            Phase::Waiting(frames) => {
                if !ready || !tracking || FLAGS.get().is_none() || global.is_none() {
                    *frames = 0;
                    return None;
                }
                *frames += 1;
                if *frames < SETTLE_FRAMES {
                    return None;
                }
                for c in self.candidates.clone() {
                    match FlagReader::is_set(c.flag) {
                        Some(true) => self.report.already_picked.push(c.flag),
                        Some(false) => {
                            self.chosen = Some(c);
                            break;
                        }
                        None => {
                            self.finish(false, "the game's event flags were not found".into());
                            return None;
                        }
                    }
                }
                let Some(c) = self.chosen.clone() else {
                    self.finish(false, "every item listed is picked up already".into());
                    return None;
                };
                log(&format!(
                    "pickup test: going to the item of flag {}",
                    c.flag
                ));
                self.report.flag = Some(c.flag);
                self.report.flag_before = Some(false);
                self.report.phase = "moving";
                self.phase = Phase::Moving {
                    frames: 0,
                    moves: 1,
                };
                let g = global?;
                Some([
                    c.target[0] - g.x,
                    c.target[1] + 0.3 - g.y,
                    c.target[2] - g.z,
                ])
            }
            Phase::Moving { frames, moves } => {
                *frames += 1;
                if *frames < MOVE_FRAMES {
                    return None;
                }
                let c = self.chosen.clone()?;
                let g = global?;
                let d = ((c.target[0] - g.x).powi(2) + (c.target[2] - g.z).powi(2)).sqrt();
                if d > 1.5 && *moves < MAX_MOVES {
                    *moves += 1;
                    *frames = 0;
                    return Some([
                        c.target[0] - g.x,
                        c.target[1] + 0.3 - g.y,
                        c.target[2] - g.z,
                    ]);
                }
                self.report.distance_m = Some((d * 100.0).round() / 100.0);
                self.report.phase = "pressing";
                self.phase = Phase::Pressing { frames: 0 };
                None
            }
            Phase::Pressing { frames } => {
                let flag = self.chosen.as_ref()?.flag;
                if FlagReader::is_set(flag) == Some(true) {
                    self.report.flag_after = Some(true);
                    self.report.picked_unix_ms = Some(now_ms());
                    let presses = self.report.presses;
                    self.finish(
                        true,
                        format!("the game set flag {flag} after {presses} presses"),
                    );
                    return None;
                }
                if (*frames).is_multiple_of(PRESS_EVERY) {
                    if self.report.presses >= MAX_PRESSES {
                        self.report.flag_after = Some(false);
                        self.finish(false, format!("flag {flag} not set after the presses"));
                        return None;
                    }
                    self.report.presses += 1;
                    std::thread::spawn(crate::autoload::press_interact);
                }
                *frames += 1;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_from_lines() {
        let c = parse_line("m60_42_36 1042367060 -62.0 92.9 87.4").unwrap();
        assert_eq!(c.flag, 1042367060);
        assert_eq!(c.target, [42.0 * 256.0 - 62.0, 92.9, 36.0 * 256.0 + 87.4]);
        assert!(parse_line("m30_00_00 1 0 0 0").is_none());
        assert!(parse_line("m60_42_36 x 0 0 0").is_none());
        assert!(parse_line("").is_none());
    }
}
