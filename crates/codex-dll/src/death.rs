//! The game side of the death waypoint (stage 51): each frame's reading
//! for [`codex_core::death::Watch`], which finds the deaths and the place
//! to lead back to. Only reads: the player's hit points and character
//! type, and the game's own bloodstain (`GameDataMan`). Apart from the
//! logbook's readings, so it works with the logbook's Record switch off.

use std::hash::{DefaultHasher, Hash, Hasher};

use codex_core::coords::WorldMapper;
use codex_core::death::{Reading, Spot, Stain, Watch};
use codex_core::server::Hub;
use codex_core::tracker::Position;
use eldenring::cs::{GameDataMan, GameMan, PlayerIns};
use fromsoftware_shared::FromStatic;

use crate::game::log;

/// `ChrType::Local`: the player in their own world.
const OWN_WORLD: i32 = 0;

#[derive(Default)]
pub struct Reader {
    watch: Watch,
    /// A place the server has not taken yet (its lock was busy).
    told: Option<Spot>,
}

impl Reader {
    /// Called every frame with the player in the world.
    pub fn frame(
        &mut self,
        hub: &Hub,
        mapper: &WorldMapper,
        player: &PlayerIns,
        player_ptr: usize,
        position: &Position,
    ) {
        let reading = Reading {
            unix_ms: position.unix_ms,
            player: player_ptr,
            character: character(player),
            alive: player.chr_ins.modules.data.hp > 0,
            own_world: crate::kills::chr_type(&player.chr_ins) == OWN_WORLD,
            position,
            stain: stain(),
        };
        if let Some(spot) = self.watch.step(&reading, mapper) {
            let died = self.watch.died_at().map_or("unknown".into(), |d| {
                format!("{} {:.1}, {:.1}", d.map.as_str(), d.x, d.y)
            });
            log(&format!(
                "death: respawned; died at {died}; {} at {} {:.1}, {:.1}, height {:.1}{} (bloodstain: {})",
                if spot.runes {
                    "the game's bloodstain is"
                } else {
                    "no runes dropped, the place is"
                },
                spot.map.as_str(),
                spot.x,
                spot.y,
                spot.h.unwrap_or(f32::NAN),
                spot.dungeon
                    .as_deref()
                    .map_or(String::new(), |d| format!(" in {d}")),
                reading.stain.map_or("none".into(), |s| format!(
                    "block {} {:?}, {} runes",
                    codex_core::coords::BlockId(s.block).name(),
                    s.pos,
                    s.runes
                )),
            ));
            self.told = Some(spot);
        }
        if let Some(spot) = &self.told
            && hub.try_set_death(spot)
        {
            self.told = None;
        }
    }
}

/// A number that tells this character from the save's others: the slot and
/// the name.
fn character(player: &PlayerIns) -> u64 {
    // SAFETY: the player's own game data, which the game keeps for as long
    // as the player object lives; read on the game's frame thread.
    let data = unsafe { player.player_game_data.as_ref() };
    let mut h = DefaultHasher::new();
    data.character_name.hash(&mut h);
    // SAFETY: the game's own singleton, read on its frame thread.
    unsafe { GameMan::instance() }
        .map_or(-1, |g| g.save_slot)
        .hash(&mut h);
    h.finish()
}

/// The game's bloodstain: where it keeps the runes dropped.
fn stain() -> Option<Stain> {
    // SAFETY: the game's own singleton, read on its frame thread.
    let man = unsafe { GameDataMan::instance() }.ok()?;
    man.has_bloodstain.then(|| {
        let b = &man.bloodstain;
        Stain {
            block: b.block_id.0,
            pos: [b.msb_pos.0, b.msb_pos.1, b.msb_pos.2],
            runes: b.rune_count,
        }
    })
}
