//! Test-only: warps the character to a Site of Grace before the self-test.
//!
//! Enabled only by the file `wayfarers_codex_warp.txt` next to the DLL, for
//! scripted runs with the test save. It holds a `BonfireWarpParam` row id and
//! optionally an offset added to the grace's entity id to get the spawn point
//! (`61423600 -1000`). Once the player has been in the world for a second it
//! asks the game for a map move the way its own warps do (`GameMan`: target
//! block, spawn entity, warp flag), then waits for a load screen and for the
//! player's frame to be the target block.

use std::path::Path;

use codex_core::coords::BlockId;
use codex_core::tracker::{Position, Status};
use eldenring::cs::{BonfireWarpParam, GameMan, SoloParamRepository};
use fromsoftware_shared::FromStatic;

use crate::game::log;

/// Frames in the world before the warp is requested.
const SETTLE_FRAMES: u32 = 60;
/// Frames to wait for the warp to land before giving up.
const GIVE_UP_FRAMES: u32 = 60 * 90;

enum State {
    Waiting(u32),
    /// `left`: the player has left the world (load screen) since the request.
    Requested {
        target: String,
        frames: u32,
        left: bool,
    },
    Finished,
}

pub struct Warp {
    grace: u32,
    entity_offset: i64,
    state: State,
}

impl Warp {
    pub fn from_flag_file(dir: &Path) -> Option<Warp> {
        let text = std::fs::read_to_string(dir.join("wayfarers_codex_warp.txt")).ok()?;
        let mut words = text.split_whitespace();
        let grace = words.next()?.parse().ok()?;
        let entity_offset = words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
        log(&format!(
            "warp enabled: grace {grace}, entity offset {entity_offset}"
        ));
        Some(Warp {
            grace,
            entity_offset,
            state: State::Waiting(0),
        })
    }

    /// Called every frame with the player in the world. True once the warp
    /// has landed or was given up, so the self-test may run.
    pub fn step(&mut self, position: &Position) -> bool {
        let in_world = matches!(position.status, Status::Tracking | Status::Unmapped);
        match &mut self.state {
            State::Finished => return true,
            State::Waiting(n) => {
                if in_world {
                    *n += 1;
                }
                if *n >= SETTLE_FRAMES {
                    self.state = match self.request() {
                        Some(target) => State::Requested {
                            target,
                            frames: 0,
                            left: false,
                        },
                        None => State::Finished,
                    };
                }
            }
            State::Requested {
                target,
                frames,
                left,
            } => {
                *frames += 1;
                *left |= !in_world;
                if *left && in_world && position.frame == *target {
                    log(&format!(
                        "warp landed in {target} at local {:?} after {frames} frames",
                        position.local
                    ));
                    self.state = State::Finished;
                } else if *frames >= GIVE_UP_FRAMES {
                    log(&format!(
                        "warp did not land in {target} (frame {}, status {:?})",
                        position.frame, position.status
                    ));
                    self.state = State::Finished;
                }
            }
        }
        matches!(self.state, State::Finished)
    }

    fn request(&self) -> Option<String> {
        request(self.grace, self.entity_offset)
    }
}

/// A grace row: its block, entity id and position in the block.
pub fn grace_row(grace: u32) -> Option<(BlockId, u32, [f32; 3])> {
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let (_, row) = repo
        .rows::<BonfireWarpParam>()
        .find(|(id, _)| *id == grace)?;
    Some((
        BlockId::from_parts(row.area_no(), row.grid_x_no(), row.grid_z_no(), 0),
        row.bonfire_entity_id(),
        [row.pos_x(), row.pos_y(), row.pos_z()],
    ))
}

/// Asks the game for a map move to a grace's block, as its own warps do
/// (`GameMan`: target block, spawn entity, warp flag). Returns the target
/// block's name.
pub fn request(grace: u32, entity_offset: i64) -> Option<String> {
    let Some((target, entity, pos)) = grace_row(grace) else {
        log(&format!("warp: no grace row {grace}"));
        return None;
    };
    let entity = (entity as i64 + entity_offset) as u32;
    let Ok(game) = (unsafe { GameMan::instance_mut() }) else {
        log("warp: GameMan not available");
        return None;
    };
    game.move_map_target =
        eldenring::cs::BlockId::from_parts(target.area(), target.block(), target.region(), 0);
    game.initial_area_entity_id = entity;
    game.warp_requested = true;
    log(&format!(
        "warp requested: {} entity {entity} (grace {grace} at {pos:?})",
        target.name()
    ));
    Some(target.name())
}

/// Logs the game's warp state (test runs: a warp that does not land).
pub fn log_state() {
    let Ok(game) = (unsafe { GameMan::instance() }) else {
        return;
    };
    log(&format!(
        "warp state: requested {} target {} entity {}",
        game.warp_requested,
        BlockId(game.move_map_target.0).name(),
        game.initial_area_entity_id
    ));
}
