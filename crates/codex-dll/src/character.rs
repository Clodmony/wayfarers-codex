//! Which character is in the game, for the explored map: the save slot
//! (`GameMan`) and the character's name (`PlayerGameData`). Together they
//! tell the characters of a save apart; the name alone does not (two slots
//! can share one). The item list's picked-up state needs neither: it is
//! read live from the loaded character.

use std::sync::Mutex;

use codex_core::explored::Character;
use eldenring::cs::{GameMan, PlayerIns};
use fromsoftware_shared::FromStatic;

use crate::game::log;

/// The last character logged, to log each one once.
static LOGGED: Mutex<Option<String>> = Mutex::new(None);

/// The character of `player`, or `None` while its name is empty (the
/// game is still loading it).
pub fn read(player: &PlayerIns) -> Option<Character> {
    let name = name(player)?;
    // A save slot the game does not give (should not happen): -1.
    let slot = unsafe { GameMan::instance() }.map_or(-1, |g| g.save_slot);
    let c = Character::new(slot, &name);
    if let Ok(mut last) = LOGGED.try_lock()
        && last.as_deref() != Some(&c.key)
    {
        // The key only: the name is the player's own text.
        log(&format!(
            "character in the game: {} (save slot {slot})",
            c.key
        ));
        *last = Some(c.key.clone());
    }
    Some(c)
}

/// The character's name, or `None` while the game is still loading it.
pub fn name(player: &PlayerIns) -> Option<String> {
    // SAFETY: the player's own game data, which the game keeps for as long
    // as the player object lives; read on the game's frame thread.
    let data = unsafe { player.player_game_data.as_ref() };
    let raw = &data.character_name;
    let len = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    Some(String::from_utf16_lossy(&raw[..len])).filter(|n| !n.trim().is_empty())
}
