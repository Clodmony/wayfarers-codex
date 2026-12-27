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

/// The Spectral Steed Whistle.
const WHISTLE: u32 = 130;
/// The kind of effect that keeps the whistle from being blown: the game
/// lays it on the player in the Abyssal Woods and in evergaols.
const NO_STEED: u16 = 433;

/// Whether the game refuses the steed here and now. Beside its own bans
/// the whistle has no use with others in the world (its row in
/// `EquipParamGoods` allows it to the living alone); Seamless Co-op lifts
/// that one.
fn no_steed(player: &PlayerIns) -> bool {
    let banned = (player.chr_ins.special_effect.entries())
        // SAFETY: rows of the game's own parameters, never freed.
        .filter_map(|e| e.param_data.map(|p| unsafe { p.as_ref() }))
        .any(|p| p.state_info() == NO_STEED);
    banned || (crate::travel::multiplayer() && !crate::travel::seamless())
}

#[derive(Default)]
pub struct Watch {
    last: Option<std::sync::Arc<codex_core::server::GateWatch>>,
    #[cfg(feature = "game-tests")]
    /// The walk test's key items held or not (stage 57b: a case's
    /// `items=`), over what the inventory holds; empty in a player's game.
    pub forced: Vec<(u32, bool)>,
}

impl Watch {
    /// Until the next complete reading no previous character's flags
    /// or keys can be assumed to belong to the player.
    pub fn invalidate(&mut self, hub: &Hub) {
        if let Some(watch) = self.last.take() {
            hub.observe_world(&watch, WorldState::default());
        }
    }

    pub fn frame(&mut self, hub: &Hub, player: &PlayerIns, frame: u64) {
        if self.last.is_some() && !frame.is_multiple_of(READ_EVERY) {
            return;
        }
        let Some(watch) = hub.gate_watch() else {
            return;
        };
        let items = &watch.items;
        let Ok(man) = (unsafe { CSEventFlagMan::instance() }) else {
            self.invalidate(hub);
            return;
        };
        let mut state = WorldState::observed();
        state.mounted = Some(player.chr_ins.modules.ride.is_mounted);
        for &f in &watch.flags {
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
                    let id = codex_core::ways::held_as(e.item_id.param_id());
                    if items.binary_search(&id).is_ok() {
                        state.count_item(id, e.quantity);
                    }
                }
            }
        }
        // A whistle that cannot be blown is no whistle: the ways on foot.
        if state.items.contains(&WHISTLE) && no_steed(player) {
            state.items.remove(&WHISTLE);
            if let Some(counts) = &mut state.inventory {
                counts.remove(&WHISTLE);
            }
        }
        #[cfg(feature = "game-tests")]
        for &(id, held) in &self.forced {
            if held {
                if !state.items.contains(&id) {
                    state.count_item(id, 1);
                }
            } else {
                state.items.remove(&id);
                if let Some(counts) = &mut state.inventory {
                    counts.remove(&id);
                }
            }
        }
        hub.observe_world(&watch, state);
        self.last = Some(watch);
    }
}

/// What blocks a route's items (`codex_core::itemgates`): the flags and
/// key items the item list's gates ask for, read about once a second.
#[derive(Default)]
pub struct ItemGateWatch {
    last: Option<std::sync::Arc<codex_core::itemgates::Watch>>,
}

impl ItemGateWatch {
    /// Not known any more: no gate is named until the next reading.
    pub fn invalidate(&mut self, hub: &Hub) {
        if let Some(watch) = self.last.take() {
            hub.observe_item_gates(&watch, None);
        }
    }

    pub fn frame(&mut self, hub: &Hub, player: &PlayerIns, frame: u64) {
        if self.last.is_some() && !frame.is_multiple_of(READ_EVERY) {
            return;
        }
        let Some(watch) = hub.item_gate_watch() else {
            return;
        };
        let Ok(man) = (unsafe { CSEventFlagMan::instance() }) else {
            self.invalidate(hub);
            return;
        };
        let mut now = codex_core::itemgates::Observed::default();
        for &f in &watch.flags {
            if man.virtual_memory_flag.get_flag(f) {
                now.flags.insert(f);
            }
        }
        if !watch.items.is_empty() {
            // SAFETY: as in `Watch::frame`.
            let data = unsafe { player.player_game_data.as_ref() };
            for e in data.equipment.equip_inventory_data.items_data.items() {
                if e.item_id.category() == ItemCategory::Goods {
                    let id = e.item_id.param_id();
                    if watch.items.binary_search(&id).is_ok() {
                        *now.items.entry(id).or_default() += e.quantity;
                    }
                }
            }
        }
        hub.observe_item_gates(&watch, Some(now));
        self.last = Some(watch);
    }
}
