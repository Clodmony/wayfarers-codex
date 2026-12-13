//! Test-only: moves of the physics origin, and the tracker's recovery.
//!
//! Enabled only by the file `wayfarers_codex_frame.txt` next to the DLL, for
//! scripted runs with the test save. One step a line:
//!
//! - `wait <frames>`: in the world for that many frames;
//! - `stuck <block>`: makes the tracker take `<block>` as its frame, as if
//!   it had missed a move of the origin, and measures how long the position
//!   takes to come back, with no load;
//! - `flag <id> <0|1>`: sets an event flag (in memory and the test save);
//! - `warp <block> <entity>`: asks the game for a map move to that block
//!   and spawn point, as its own warps do, and waits to arrive;
//! - `die <block>`: lets the character die and waits to be in `<block>`
//!   (the cutscene from the Chapel of Anticipation to the Stranded
//!   Graveyard);
//! - `hold <block>`: waits to be in `<block>` without doing anything.
//!
//! Every change of what the game holds about the player's place is written
//! to `wayfarers_codex_frame_samples.jsonl`, the result of each step to
//! `wayfarers_codex_frame.json` and `/api/frametest`.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use codex_core::coords::BlockId;
use codex_core::server::Hub;
use codex_core::tracker::{Position, RawSample, Status, Tracker};
use eldenring::cs::{CSEventFlagMan, FieldArea, GameMan, PlayerIns};
use fromsoftware_shared::FromStatic;
use serde::Serialize;
use serde_json::json;

use crate::game::log;

/// Frames a step may take before it fails.
const GIVE_UP_FRAMES: u32 = 60 * 150;
/// Frames in the target block, tracked, before an arrival counts.
const ARRIVED_FRAMES: u32 = 90;
/// A forced frame has to be recovered from within this time.
const RECOVER_MS: u64 = 1000;
/// Sample lines at most (a run writes a few hundred).
const MAX_SAMPLES: u32 = 20_000;

#[derive(Clone, Debug)]
enum Step {
    Wait(u32),
    Stuck(BlockId),
    Flag(u32, bool),
    Warp(BlockId, u32),
    Die(BlockId),
    Hold(BlockId),
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct StepResult {
    pub step: String,
    pub passed: bool,
    pub note: String,
    pub frames: u32,
    /// `stuck`: milliseconds and frames until the position was back.
    pub recover_ms: Option<u64>,
    pub recover_frames: Option<u32>,
    /// `stuck`: frames that showed a live position while it was wrong.
    pub wrong_frames: u32,
    /// `stuck`: metres between the position before and after.
    pub moved_m: Option<f32>,
    pub loads_before: u32,
    pub loads_after: u32,
    pub reanchors_before: u32,
    pub reanchors_after: u32,
    /// The position when the step ended.
    pub position: Option<Position>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub finished: bool,
    pub passed: bool,
    pub current: usize,
    pub phase: String,
    pub steps: Vec<StepResult>,
    /// The largest distance between the tracked position and the game's
    /// own while the position counted as known, and where.
    pub max_error_m: f32,
    pub max_error_at: String,
    pub samples: u32,
}

/// What a running step remembers.
#[derive(Default)]
struct Running {
    frames: u32,
    started_ms: u64,
    started: bool,
    left: bool,
    arrived: u32,
    before: Option<Position>,
    wrong_frames: u32,
}

pub struct FrameTest {
    steps: Vec<(String, Step)>,
    current: usize,
    run: Running,
    report: Report,
    written: bool,
    samples: Option<BufWriter<File>>,
    last_key: String,
    since_sample: u32,
    out: std::path::PathBuf,
}

fn parse_step(line: &str) -> Option<Step> {
    let w: Vec<&str> = line.split_whitespace().collect();
    let block = |i: usize| w.get(i).and_then(|b| BlockId::parse(b));
    Some(match *w.first()? {
        "wait" => Step::Wait(w.get(1)?.parse().ok()?),
        "stuck" => Step::Stuck(block(1)?),
        "flag" => Step::Flag(w.get(1)?.parse().ok()?, *w.get(2)? == "1"),
        "warp" => Step::Warp(block(1)?, w.get(2)?.parse().ok()?),
        "die" => Step::Die(block(1)?),
        "hold" => Step::Hold(block(1)?),
        _ => return None,
    })
}

/// The Havok position of a block's centre, as the game holds it.
fn block_center(block: i32) -> Option<[f32; 3]> {
    let area = unsafe { FieldArea::instance() }.ok()?;
    let info = area
        .world_info_owner
        .world_res
        .world_info
        .world_block_info_by_map(&eldenring::cs::BlockId(block))?;
    let c = info.physics_center;
    Some([c.0, c.1, c.2])
}

impl FrameTest {
    pub fn from_flag_file(dir: &Path) -> Option<FrameTest> {
        let text = std::fs::read_to_string(dir.join("wayfarers_codex_frame.txt")).ok()?;
        let steps: Vec<(String, Step)> = text
            .lines()
            .filter_map(|l| parse_step(l).map(|s| (l.trim().to_string(), s)))
            .collect();
        log(&format!("frame test enabled: {} steps", steps.len()));
        let samples = File::create(dir.join("wayfarers_codex_frame_samples.jsonl"))
            .ok()
            .map(BufWriter::new);
        Some(FrameTest {
            steps,
            current: 0,
            run: Running::default(),
            report: Report {
                phase: "waiting".into(),
                ..Default::default()
            },
            written: false,
            samples,
            last_key: String::new(),
            since_sample: 0,
            out: dir.join("wayfarers_codex_frame.json"),
        })
    }

    fn sample_line(&mut self, key: String, line: serde_json::Value) {
        self.since_sample += 1;
        if key == self.last_key && self.since_sample < 120 {
            return;
        }
        self.last_key = key;
        self.since_sample = 0;
        if self.report.samples >= MAX_SAMPLES {
            return;
        }
        self.report.samples += 1;
        if let Some(f) = self.samples.as_mut() {
            let _ = writeln!(f, "{line}");
            let _ = f.flush();
        }
    }

    /// A frame without a player (loading, title screen).
    pub fn no_player(&mut self, unix_ms: u64, frame_count: u64) {
        self.run.left = true;
        self.sample_line(
            "no player".into(),
            json!({"unix_ms": unix_ms, "n": frame_count, "player": false}),
        );
    }

    fn record(&mut self, s: &RawSample, p: &Position, frame_count: u64) {
        let game = s.game.unwrap_or_default();
        // What changes at a move of the origin, not what changes at every
        // step the character takes.
        let key = format!(
            "{:x} {} {} {:?} {} {:?} {} {} {} {}",
            s.player_ptr,
            s.block,
            s.previous_block,
            s.chunk,
            game.block,
            p.status,
            p.frame,
            p.settling,
            p.debug.loads_seen,
            p.debug.reanchors
        );
        let line = json!({
            "unix_ms": s.unix_ms,
            "n": frame_count,
            "player": true,
            "player_ptr": format!("{:x}", s.player_ptr),
            "block": BlockId(s.block).name(),
            "previous_block": BlockId(s.previous_block).name(),
            "havok": s.havok,
            "chunk": s.chunk,
            "game_block": BlockId(game.block).name(),
            "game_local": game.local,
            "block_center": block_center(s.block),
            "game_block_center": block_center(game.block),
            "status": p.status,
            "frame": p.frame,
            "settling": p.settling,
            "local": p.local,
            "global": p.global,
            "game_error_m": p.debug.game_error_m,
            "loads_seen": p.debug.loads_seen,
            "reanchors": p.debug.reanchors,
            "step": self.steps.get(self.current).map(|s| s.0.clone()),
        });
        self.sample_line(key, line);
        let known = p.status == Status::Tracking && !p.settling;
        if let Some(e) = p
            .debug
            .game_error_m
            .filter(|&e| known && e > self.report.max_error_m)
        {
            self.report.max_error_m = e;
            self.report.max_error_at = format!(
                "{} (frame {}, game {} {:?}, local {:?})",
                p.block, p.frame, p.debug.game_block, game.local, p.local
            );
        }
    }

    fn end_step(&mut self, passed: bool, note: String, extra: StepResult, p: &Position) {
        let before = self.run.before.take();
        let (name, _) = &self.steps[self.current];
        log(&format!(
            "frame test: {name}: {}: {note}",
            if passed { "passed" } else { "FAILED" }
        ));
        self.report.steps.push(StepResult {
            step: name.clone(),
            passed,
            note,
            frames: self.run.frames,
            wrong_frames: self.run.wrong_frames,
            loads_before: before.as_ref().map_or(0, |b| b.debug.loads_seen),
            loads_after: p.debug.loads_seen,
            reanchors_before: before.as_ref().map_or(0, |b| b.debug.reanchors),
            reanchors_after: p.debug.reanchors,
            position: Some(p.clone()),
            ..extra
        });
        self.current += 1;
        self.run = Running::default();
    }

    /// Called every frame with the player in the world; `ready` once the
    /// run's first warp has landed.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        hub: &Hub,
        tracker: &mut Tracker,
        sample: &RawSample,
        position: &Position,
        player: &mut PlayerIns,
        frame_count: u64,
        ready: bool,
    ) {
        self.record(sample, position, frame_count);
        if ready && self.current < self.steps.len() {
            self.step(tracker, position, player);
        }
        let finished = self.current >= self.steps.len();
        if finished && !self.report.finished {
            self.report.finished = true;
            self.report.passed = self.report.steps.iter().all(|s| s.passed);
            self.report.phase = "done".into();
            log(&format!(
                "frame test finished: passed={}, largest distance to the game's own position {:.2} m",
                self.report.passed, self.report.max_error_m
            ));
        }
        self.report.current = self.current;
        if frame_count.is_multiple_of(30) || (finished && !self.written) {
            let json = serde_json::to_string_pretty(&self.report).unwrap_or_default();
            hub.set_report("frametest", json.clone());
            if finished && !self.written {
                self.written = true;
                let _ = std::fs::write(&self.out, json);
            }
        }
    }

    fn step(&mut self, tracker: &mut Tracker, p: &Position, player: &mut PlayerIns) {
        let step = self.steps[self.current].1.clone();
        self.report.phase = self.steps[self.current].0.clone();
        self.run.frames += 1;
        if self.run.before.is_none() {
            self.run.before = Some(p.clone());
        }
        let known = p.status == Status::Tracking && !p.settling;
        let there = |block: BlockId| p.block == block.name();
        match step {
            Step::Wait(n) => {
                if self.run.frames >= n {
                    self.end_step(true, format!("{n} frames"), StepResult::default(), p);
                }
            }
            Step::Flag(id, on) => {
                let (ok, note) = match unsafe { CSEventFlagMan::instance_mut() } {
                    Ok(man) => {
                        let was = man.virtual_memory_flag.get_flag(id);
                        man.virtual_memory_flag.set_flag(id, on);
                        (true, format!("flag {id}: was {was}, now {on}"))
                    }
                    Err(e) => (false, format!("no event flag manager: {e:?}")),
                };
                self.end_step(ok, note, StepResult::default(), p);
            }
            Step::Stuck(block) => {
                if !self.run.started {
                    if !known {
                        if self.run.frames >= GIVE_UP_FRAMES {
                            let note = "the position was never known before the step".to_string();
                            self.end_step(false, note, StepResult::default(), p);
                        }
                        return;
                    }
                    // From here on the tracker holds a frame that is wrong.
                    self.run.before = Some(p.clone());
                    self.run.started = true;
                    self.run.started_ms = p.unix_ms;
                    self.run.frames = 0;
                    tracker.force_frame(block);
                    return;
                }
                if !known {
                    if self.run.frames >= GIVE_UP_FRAMES {
                        let note = format!("the position did not come back (frame {})", p.frame);
                        self.end_step(false, note, StepResult::default(), p);
                    }
                    return;
                }
                if p.frame == block.name() {
                    // Shown as known, in the wrong frame.
                    self.run.wrong_frames += 1;
                    if self.run.frames >= GIVE_UP_FRAMES {
                        let note = "the wrong frame was kept".to_string();
                        self.end_step(false, note, StepResult::default(), p);
                    }
                    return;
                }
                let ms = p.unix_ms.saturating_sub(self.run.started_ms);
                let before = self.run.before.clone();
                let moved = match (before.as_ref().and_then(|b| b.global), p.global) {
                    (Some(a), Some(b)) if a.grid_area == b.grid_area => Some(
                        ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt(),
                    ),
                    _ => None,
                };
                let loads = before.as_ref().map_or(0, |b| b.debug.loads_seen);
                let ok = ms <= RECOVER_MS
                    && self.run.wrong_frames == 0
                    && moved.is_some_and(|m| m < 3.0)
                    && p.debug.loads_seen == loads;
                let note = format!(
                    "back after {ms} ms ({} frames) with frame {}, {} m from where it was, \
                     {} frames shown in the wrong frame, loads {loads} -> {}",
                    self.run.frames,
                    p.frame,
                    moved.map_or("?".into(), |m| format!("{m:.2}")),
                    self.run.wrong_frames,
                    p.debug.loads_seen
                );
                let extra = StepResult {
                    recover_ms: Some(ms),
                    recover_frames: Some(self.run.frames),
                    moved_m: moved,
                    ..Default::default()
                };
                self.end_step(ok, note, extra, p);
            }
            Step::Warp(block, entity) => {
                if !self.run.started {
                    self.run.started = true;
                    self.run.left = false;
                    match unsafe { GameMan::instance_mut() } {
                        Ok(game) => {
                            game.move_map_target = eldenring::cs::BlockId(block.0);
                            game.initial_area_entity_id = entity;
                            game.warp_requested = true;
                            log(&format!(
                                "frame test: warp requested: {} entity {entity}",
                                block.name()
                            ));
                        }
                        Err(e) => {
                            let note = format!("no GameMan: {e:?}");
                            self.end_step(false, note, StepResult::default(), p);
                        }
                    }
                    return;
                }
                self.arrive(block, there(block), p);
            }
            Step::Die(block) => {
                if !self.run.started {
                    self.run.started = true;
                    player.chr_ins.modules.data.hp = 0;
                    log("frame test: the character's health set to 0");
                    return;
                }
                self.arrive(block, there(block), p);
            }
            Step::Hold(block) => self.arrive(block, there(block), p),
        }
    }

    /// Waits to be in `block` for a while, with whatever status.
    fn arrive(&mut self, block: BlockId, there: bool, p: &Position) {
        self.run.arrived = if there { self.run.arrived + 1 } else { 0 };
        if self.run.arrived >= ARRIVED_FRAMES {
            let note = format!(
                "in {} after {} frames (a frame without a player in between: {}): status {:?}, \
                 frame {}, local {:?}, {} m from the game's own position",
                block.name(),
                self.run.frames,
                self.run.left,
                p.status,
                p.frame,
                p.local,
                p.debug
                    .game_error_m
                    .map_or("?".into(), |e| format!("{e:.2}")),
            );
            self.end_step(true, note, StepResult::default(), p);
        } else if self.run.frames >= GIVE_UP_FRAMES {
            let note = format!(
                "not in {} after {} frames: block {}, frame {}, status {:?}",
                block.name(),
                self.run.frames,
                p.block,
                p.frame,
                p.status
            );
            self.end_step(false, note, StepResult::default(), p);
        }
    }
}
