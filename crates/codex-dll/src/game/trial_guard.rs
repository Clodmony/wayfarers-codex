//! Hidden offline WALK builds only. These are process-local switches. No
//! game data or saved flags change, and movement and damage stay native.
use eldenring::cs::WorldChrManDbgFlags;
use fromsoftware_shared::FromStatic;

pub(super) struct Guard {
    saved: [bool; 2],
    placement: Option<(u64, String, String)>,
    settled: u32,
    waited: u32,
}

impl Guard {
    pub(super) fn start() -> Option<Self> {
        let flags = unsafe { WorldChrManDbgFlags::instance_mut() }.ok()?;
        if flags.all_no_damage || flags.all_no_hit {
            return None;
        }
        let saved = [flags.player_no_dead, flags.all_no_hit];
        flags.player_no_dead = true;
        flags.all_no_hit = true;
        super::log(
            "walk trial: no death, enemy hits suppressed. Calibration only, verify the 18 m fall cost.",
        );
        Some(Self {
            saved,
            placement: None,
            settled: 0,
            waited: 0,
        })
    }
    // During warp fade-in the position can already be on the grace
    // while physics is still at the spawn, even with grounded set.
    // Keep ticking WALK's bounded path timeout until physics catches up.
    pub(super) fn grace_ready(&mut self, player: &eldenring::cs::PlayerIns, waiting: bool) -> bool {
        if !waiting {
            self.settled = 0;
            self.waited = 0;
            return true;
        }
        let modules = &player.chr_ins.modules;
        let body = &modules.physics;
        self.waited += 1;
        let on_ground = body.standing_on_solid_ground
            && body.touching_solid_ground
            && body.is_touching_ground
            && !body.is_falling
            && modules.fall.fall_timer == 0.
            && (body.position.1 - body.last_update_position.1).abs() < 0.05;
        self.settled = if on_ground { self.settled + 1 } else { 0 };
        if self.waited == 1 || self.waited.is_multiple_of(300) || self.settled == 15 {
            super::log(&format!(
                "walk setup: grace waited={} settled={} hp={} y={} last_y={} touching={} timer={}",
                self.waited,
                self.settled,
                modules.data.hp,
                body.position.1,
                body.last_update_position.1,
                body.touching_solid_ground,
                modules.fall.fall_timer,
            ));
        }
        self.settled >= 15
    }
    // The game's own position can lag the controller by one tick after
    // the setup teleport. Never bridge a load, lost HP or a missing
    // sample once the independent 30-frame rest has begun.
    pub(super) fn placement_settling(
        &mut self,
        player: &eldenring::cs::PlayerIns,
        pos: &super::Position,
        placing: bool,
        frame: u64,
    ) -> bool {
        let previous = self.placement.take();
        if previous.is_some() || placing {
            let modules = &player.chr_ins.modules;
            let physics = &modules.physics;
            super::log(&format!(
                "walk setup: {} block={} frame={} height={:?} hp={}/{} grounded={} falling={} timer={} y={} last_y={}",
                if placing {
                    "before refill"
                } else {
                    "after placement"
                },
                pos.block,
                pos.frame,
                pos.global.map(|g| g.y),
                modules.data.hp,
                modules.data.max_hp,
                physics.is_touching_ground,
                physics.is_falling,
                modules.fall.fall_timer,
                physics.position.1,
                physics.last_update_position.1,
            ));
        }
        if placing {
            self.placement = Some((frame, pos.block.clone(), pos.frame.clone()));
        }
        let data = &player.chr_ins.modules.data;
        let waiting = previous.is_some_and(|(at, block, origin)| {
            frame == at + 1
                && block == pos.block
                && origin == pos.frame
                && !pos.frame_uncertain
                && pos.settling
                && pos.status == super::Status::Unmapped
                && data.hp > 1
                && data.hp == data.max_hp
                && self.active()
        });
        if waiting {
            super::log("walk setup: waiting one frame for the game's position");
        }
        waiting
    }
    pub(super) fn active(&self) -> bool {
        unsafe { WorldChrManDbgFlags::instance() }
            .is_ok_and(|f| f.player_no_dead && f.all_no_hit && !f.all_no_damage)
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if let Ok(f) = unsafe { WorldChrManDbgFlags::instance_mut() } {
            [f.player_no_dead, f.all_no_hit] = self.saved;
            super::log("walk trial: restored original switches");
        }
    }
}
