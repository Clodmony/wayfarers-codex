//! The player's world state for the paths (stage 57): the event flags the
//! gates of the path graphs read (doors opened, the main gate of
//! Stormveil, the burnt capital) and the key items they ask for, read on
//! the game's frame about once a second. Only a change reaches the
//! server; the path thread then cuts the graphs anew (never this thread).

use codex_core::server::Hub;
use codex_core::ways::WorldState;
use eldenring::cs::{CSEventFlagMan, ItemCategory, PlayerIns};
use fromsoftware_shared::FromStatic;

/// Frames between two reads (about once a second).
const READ_EVERY: u64 = 60;

#[derive(Default)]
pub struct Watch {
    last: Option<WorldState>,
}

impl Watch {
    pub fn frame(&mut self, hub: &Hub, player: &PlayerIns, frame: u64) {
        if !frame.is_multiple_of(READ_EVERY) {
            return;
        }
        let (flags, items) = hub.gate_watch();
        if flags.is_empty() && items.is_empty() {
            return;
        }
        let Ok(man) = (unsafe { CSEventFlagMan::instance() }) else {
            return;
        };
        let mut state = WorldState::fresh();
        state.known = true;
        for f in flags {
            if man.virtual_memory_flag.get_flag(f) {
                state.flags.insert(f);
            }
        }
        if !items.is_empty() {
            // SAFETY: the player's own game data, kept for as long as the
            // player object lives; read on the game's frame thread.
            let data = unsafe { player.player_game_data.as_ref() };
            for e in data.equipment.equip_inventory_data.items_data.items() {
                if e.item_id.category() == ItemCategory::Goods {
                    let id = e.item_id.param_id();
                    if items.binary_search(&id).is_ok() {
                        state.items.insert(id);
                    }
                }
            }
        }
        if self.last.as_ref() != Some(&state) {
            hub.set_world_state(state.clone());
            self.last = Some(state);
        }
    }
}
