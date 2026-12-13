//! Test-only: picks up a gathered pickup and follows its state (stage 45).
//!
//! Enabled only by the flag file `wayfarers_codex_gather.txt` next to the
//! DLL (scripted runs with the test save, in a slot: its own copy). Lines:
//!
//! - `<asset> <x> <y> <z>`: a limited gathered pickup of the item list
//!   (`m60_42_36_00/AEG099_651_9001`) and where it lies in its block's
//!   metres, in the order tried (overworld blocks only);
//! - `far <grace>`: a Site of Grace far enough away that the pickup's
//!   tile unloads; `back <grace>`: one near it again.
//!
//! Once the other checks are done and the item list is built, it takes
//! the first pickup the reader does not report picked, moves the
//! character onto it and presses the interact key until the reader
//! reports it picked from its live instance (a). It then warps far away
//! and waits for the tile to unload: the reader must report it picked
//! from the game's table of unloaded tiles (b). Then it warps back: picked
//! again from the live instance, restored when the tile loaded (c). Each
//! time the next pickup of the list not picked at the start (the
//! neighbour) must stay unpicked. The report: `/api/gathertest`,
//! `wayfarers_codex_gather.json`.

use std::path::Path;

use codex_core::tracker::{Position, Status};
use serde::Serialize;

use crate::game::log;
use crate::geom::{ASSETS, LAST, Source, TABLE};

const SETTLE_FRAMES: u32 = 90;
const MOVE_FRAMES: u32 = 45;
const PRESS_EVERY: u32 = 90;
const MAX_PRESSES: u32 = 8;
const MAX_MOVES: u32 = 3;
/// Frames to wait for a warp, then for the tile to (un)load.
const WARP_FRAMES: u32 = 60 * 120;
/// Frames in the world after a warp before the state is checked (a few
/// reads of the save table, which is read every few polls).
const AFTER_WARP_FRAMES: u32 = 240;

#[derive(Clone, Debug)]
struct Candidate {
    asset: String,
    tile: u32,
    /// Global grid metres.
    target: [f32; 3],
}

/// One check of the chosen pickup and its neighbour.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Check {
    pub picked: bool,
    pub source: Option<Source>,
    pub neighbour_picked: bool,
    /// Whether the pickup's tile was loaded then.
    pub tile_loaded: bool,
    pub tile_in_table: bool,
    pub ok: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub phase: &'static str,
    /// Pickups of the list the reader reported picked at the start.
    pub already_picked: Vec<String>,
    pub asset: Option<String>,
    pub key: Option<u32>,
    pub neighbour: Option<String>,
    pub neighbour_key: Option<u32>,
    pub distance_m: Option<f32>,
    pub presses: u32,
    /// (a) right after the pickup, (b) away, (c) back.
    pub live: Option<Check>,
    pub away: Option<Check>,
    pub back: Option<Check>,
    /// The reader's cost at the last check (µs).
    pub read_micros: Option<u128>,
    pub finished: bool,
    pub passed: bool,
    pub note: String,
}

enum Phase {
    Waiting(u32),
    Moving { frames: u32, moves: u32 },
    Pressing { frames: u32 },
    Warping { far: bool, frames: u32, left: bool },
    Settling { far: bool, frames: u32 },
    Done,
}

pub struct GatherTest {
    candidates: Vec<Candidate>,
    far: Option<u32>,
    back: Option<u32>,
    chosen: Option<(Candidate, u32)>,
    neighbour: Option<u32>,
    phase: Phase,
    report: Report,
    pub written: bool,
}

fn parse_line(line: &str) -> Option<Candidate> {
    let w: Vec<&str> = line.split_whitespace().collect();
    let [asset, x, y, z] = w[..] else {
        return None;
    };
    let (block, _) = asset.split_once('/')?;
    let tile = codex_items::geom::tile_id(block)?;
    let (area, bx, bz) = (tile >> 24, (tile >> 16) & 0xff, (tile >> 8) & 0xff);
    if !matches!(area, 60 | 61) {
        return None;
    }
    let (x, y, z): (f32, f32, f32) = (x.parse().ok()?, y.parse().ok()?, z.parse().ok()?);
    Some(Candidate {
        asset: asset.to_string(),
        tile,
        target: [bx as f32 * 256.0 + x, y, bz as f32 * 256.0 + z],
    })
}

impl GatherTest {
    pub fn from_flag_file(dir: &Path) -> Option<GatherTest> {
        let text = std::fs::read_to_string(dir.join("wayfarers_codex_gather.txt")).ok()?;
        let mut candidates = Vec::new();
        let (mut far, mut back) = (None, None);
        for line in text.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            match w[..] {
                ["far", g] => far = g.parse().ok(),
                ["back", g] => back = g.parse().ok(),
                _ => candidates.extend(parse_line(line)),
            }
        }
        log(&format!(
            "gather test enabled: {} pickups, away to grace {far:?}, back to {back:?}",
            candidates.len()
        ));
        Some(GatherTest {
            candidates,
            far,
            back,
            chosen: None,
            neighbour: None,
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
        log(&format!("gather test finished: passed={passed}: {note}"));
        self.report.passed = passed;
        self.report.finished = true;
        self.report.note = note;
        self.report.phase = "done";
        self.phase = Phase::Done;
    }

    /// The chosen pickup's state as the reader last saw it.
    fn check(&mut self) -> Option<Check> {
        let (c, key) = self.chosen.clone()?;
        let last = LAST.lock().ok()?;
        let snap = last.as_ref()?;
        self.report.read_micros = Some(snap.micros);
        Some(Check {
            picked: snap.picked.contains_key(&key),
            source: snap.picked.get(&key).copied(),
            neighbour_picked: self.neighbour.is_some_and(|n| snap.picked.contains_key(&n)),
            tile_loaded: snap.loaded.contains(&c.tile),
            tile_in_table: snap
                .table_tiles
                .as_ref()
                .is_some_and(|t| t.contains(&c.tile)),
            ok: false,
        })
    }

    /// Called every frame with the player in the world; `ready`: the other
    /// tests are done. Gives a move for the character, if any.
    pub fn step(&mut self, p: &Position, ready: bool) -> Option<[f32; 3]> {
        let tracking = p.status == Status::Tracking;
        let in_world = matches!(p.status, Status::Tracking | Status::Unmapped);
        let global = p.global.filter(|g| g.grid_area == 60 || g.grid_area == 61);
        match &mut self.phase {
            Phase::Done => None,
            Phase::Waiting(frames) => {
                let read = LAST.lock().ok().is_some_and(|l| l.is_some());
                if !ready || !tracking || TABLE.get().is_none() || !read || global.is_none() {
                    *frames = 0;
                    return None;
                }
                *frames += 1;
                if *frames < SETTLE_FRAMES {
                    return None;
                }
                let Some(assets) = ASSETS.get() else {
                    self.finish(false, "no item list".into());
                    return None;
                };
                let picked: Vec<u32> = LAST
                    .lock()
                    .ok()
                    .and_then(|l| l.as_ref().map(|s| s.picked.keys().copied().collect()))
                    .unwrap_or_default();
                let mut free = Vec::new();
                for c in self.candidates.clone() {
                    let Some(&key) = assets.get(&c.asset) else {
                        log(&format!("gather test: {} is not in the item list", c.asset));
                        continue;
                    };
                    if picked.contains(&key) {
                        self.report.already_picked.push(c.asset.clone());
                    } else {
                        free.push((c, key));
                    }
                }
                if free.len() < 2 {
                    self.finish(
                        false,
                        format!(
                            "{} pickups of the list not picked yet: one to pick and a neighbour are needed",
                            free.len()
                        ),
                    );
                    return None;
                }
                let (c, key) = free[0].clone();
                let (n, nkey) = free[1].clone();
                log(&format!(
                    "gather test: going to {} (key {key}); neighbour {} (key {nkey})",
                    c.asset, n.asset
                ));
                self.report.asset = Some(c.asset.clone());
                self.report.key = Some(key);
                self.report.neighbour = Some(n.asset);
                self.report.neighbour_key = Some(nkey);
                self.neighbour = Some(nkey);
                self.chosen = Some((c.clone(), key));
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
                let (c, _) = self.chosen.clone()?;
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
                let frame = *frames;
                *frames += 1;
                let check = self.check()?;
                if check.picked {
                    let mut check = check;
                    check.ok = check.source == Some(Source::Loaded)
                        && check.tile_loaded
                        && !check.neighbour_picked;
                    log(&format!("gather test: picked, live: {check:?}"));
                    self.report.live = Some(check);
                    let Some(far) = self.far else {
                        self.finish(false, "no grace to warp away to".into());
                        return None;
                    };
                    if crate::warp::request(far, 0).is_none() {
                        self.finish(false, format!("the warp to grace {far} failed"));
                        return None;
                    }
                    self.report.phase = "away";
                    self.phase = Phase::Warping {
                        far: true,
                        frames: 0,
                        left: false,
                    };
                    return None;
                }
                if frame.is_multiple_of(PRESS_EVERY) {
                    if self.report.presses >= MAX_PRESSES {
                        self.finish(
                            false,
                            "the reader did not report it picked after the presses".into(),
                        );
                        return None;
                    }
                    self.report.presses += 1;
                    std::thread::spawn(crate::autoload::press_interact);
                }
                None
            }
            Phase::Warping { far, frames, left } => {
                *frames += 1;
                *left |= !in_world;
                let (far, frames, left) = (*far, *frames, *left);
                if left && in_world {
                    // Landed: wait for the tile to (un)load.
                    let loaded = self.check().is_some_and(|c| c.tile_loaded);
                    if loaded != far {
                        self.phase = Phase::Settling { far, frames: 0 };
                        return None;
                    }
                }
                if frames >= WARP_FRAMES {
                    let c = self.check();
                    self.finish(
                        false,
                        format!(
                            "{}: the tile did not {} ({c:?})",
                            if far { "away" } else { "back" },
                            if far { "unload" } else { "load" }
                        ),
                    );
                }
                None
            }
            Phase::Settling { far, frames } => {
                *frames += 1;
                if *frames < AFTER_WARP_FRAMES {
                    return None;
                }
                let far = *far;
                let mut check = self.check()?;
                if far {
                    check.ok = check.picked
                        && check.source == Some(Source::Table)
                        && !check.tile_loaded
                        && check.tile_in_table
                        && !check.neighbour_picked;
                    log(&format!("gather test: away: {check:?}"));
                    self.report.away = Some(check);
                    let Some(back) = self.back else {
                        self.finish(false, "no grace to warp back to".into());
                        return None;
                    };
                    if crate::warp::request(back, 0).is_none() {
                        self.finish(false, format!("the warp to grace {back} failed"));
                        return None;
                    }
                    self.report.phase = "back";
                    self.phase = Phase::Warping {
                        far: false,
                        frames: 0,
                        left: false,
                    };
                } else {
                    check.ok = check.picked
                        && check.source == Some(Source::Loaded)
                        && check.tile_loaded
                        && !check.neighbour_picked;
                    log(&format!("gather test: back: {check:?}"));
                    self.report.back = Some(check);
                    let ok = |c: &Option<Check>| c.as_ref().is_some_and(|c| c.ok);
                    let passed =
                        ok(&self.report.live) && ok(&self.report.away) && ok(&self.report.back);
                    self.finish(
                        passed,
                        format!(
                            "live {}, away {}, back {}",
                            ok(&self.report.live),
                            ok(&self.report.away),
                            ok(&self.report.back)
                        ),
                    );
                }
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
        let c = parse_line("m60_42_36_00/AEG099_651_9001 107.36 64.71 116.79").unwrap();
        assert_eq!(c.tile, 0x3C2A_2400);
        assert_eq!(
            c.target,
            [42.0 * 256.0 + 107.36, 64.71, 36.0 * 256.0 + 116.79]
        );
        assert!(parse_line("m32_00_00_00/AEG099_870_9000 0 0 0").is_none());
        assert!(parse_line("far 61433100").is_none());
    }
}
