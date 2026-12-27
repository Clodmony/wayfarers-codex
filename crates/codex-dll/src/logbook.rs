//! The logbook's readings of the character (stage 33), in the frame task:
//! level, attributes, runes, NG cycle, play time and equipment from the
//! game's data (`PlayerGameData`, `GameDataMan`) twice a second; on Torrent
//! or not and deaths (the hit points falling to nothing, with the boss
//! health bar shown then) every frame. Only reads, only while the
//! character in the game is recorded (the page's Record switch), under the
//! frame task's version gate and its own `catch_unwind`. The server gets
//! them through a lock the game thread never waits for.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use codex_core::logbook::{Attributes, Equipment, Live};
use codex_core::server::Hub;
use eldenring::cs::{ChrAsmHand, GameDataMan, PlayerIns};
use fromsoftware_shared::FromStatic;

use crate::game::log;

/// The item names in the game's language (set once the item list is
/// built), to name the equipment.
pub static NAMES: OnceLock<codex_items::Names> = OnceLock::new();

/// Frames between two reads of the character's data (two a second).
const READ_EVERY: u64 = 30;

/// The equipment slots: right and left hand weapons, armour, talismans
/// (`ChrAsmSlot` numbers).
const RIGHT: [usize; 3] = [1, 3, 5];
const LEFT: [usize; 3] = [0, 2, 4];
const ARMOUR: [usize; 4] = [12, 13, 14, 15];
const TALISMANS: [usize; 4] = [17, 18, 19, 20];
/// What an empty slot holds: bare hands, no armour.
const UNARMED: i32 = 110000;
const BARE: [i32; 4] = [10000, 10100, 10200, 10300];

#[derive(Default)]
pub struct Reader {
    live: Live,
    /// The player object seen alive last frame (0: none).
    alive: usize,
    /// The readings changed since the server last took them.
    pending: bool,
    /// The equipment the names were looked up for.
    named: Option<Equipment>,
    logged: bool,
}

impl Reader {
    /// Called every frame with the player in the world.
    pub fn frame(&mut self, hub: &Hub, player: &PlayerIns, player_ptr: usize, frame: u64) {
        if !hub.logbook_reading() {
            self.alive = 0;
            return;
        }
        // A death: the hit points of the same player object fall to
        // nothing (a new object after a load is no death).
        if player.chr_ins.modules.data.hp <= 0 {
            if self.alive == player_ptr {
                self.live.deaths += 1;
                self.live.death_boss = boss_bar();
                self.pending = true;
            }
            self.alive = 0;
        } else {
            self.alive = player_ptr;
        }
        let mounted = player.chr_ins.modules.ride.is_mounted;
        if mounted != self.live.mounted {
            self.live.mounted = mounted;
            self.pending = true;
        }
        if frame.is_multiple_of(READ_EVERY) {
            self.read(player);
        }
        if self.pending && hub.try_set_live(self.live.clone()) {
            self.pending = false;
        }
    }

    /// The kill watch's count and last kills (stage 35), for the server.
    pub fn set_kills(&mut self, kills: u32, recent: &[codex_core::logbook::KillSeen]) {
        self.live.kills = kills;
        self.live.recent_kills = recent.to_vec();
        self.pending = true;
    }

    fn read(&mut self, player: &PlayerIns) {
        // SAFETY: the player's own game data, which the game keeps for as
        // long as the player object lives; read on the game's frame thread.
        let data = unsafe { player.player_game_data.as_ref() };
        let mut live = self.live.clone();
        live.level = Some(data.level);
        live.runes_held = Some(data.rune_count);
        live.attributes = Some(Attributes {
            vigor: data.vigor,
            mind: data.mind,
            endurance: data.endurance,
            strength: data.strength,
            dexterity: data.dexterity,
            intelligence: data.intelligence,
            faith: data.faith,
            arcane: data.arcane,
        });
        let chr_asm = &data.equipment.chr_asm;
        let ids = &chr_asm.equipment_param_ids;
        let pick = |slots: &[usize], empty: &dyn Fn(i32) -> bool| -> Vec<i32> {
            slots
                .iter()
                .filter_map(|&s| ids.get(s).copied())
                .filter(|&id| id > 0 && !empty(id))
                .collect()
        };
        let held = |hand| {
            let slot = chr_asm.equipment.active_weapon_slot(hand) as usize;
            ids.get(slot).copied().filter(|&id| id > 0)
        };
        let equipment = Equipment {
            right: pick(&RIGHT, &|id| id == UNARMED),
            left: pick(&LEFT, &|id| id == UNARMED),
            armour: pick(&ARMOUR, &|id| BARE.contains(&id)),
            talismans: pick(&TALISMANS, &|_| false),
            armour_slots: Some(std::array::from_fn(|i| {
                ids.get(ARMOUR[i])
                    .copied()
                    .filter(|&id| id > 0 && !BARE.contains(&id))
            })),
            held_right: held(ChrAsmHand::Right),
            held_left: held(ChrAsmHand::Left),
        };
        if self.named.as_ref() != Some(&equipment)
            && let Some(names) = NAMES.get()
        {
            live.equipment_names = Some(name(names, &equipment));
            // Their icons (stage 36), for `/api/icon?id=`.
            live.equipment_icons = crate::items::PARAMS.get().map(|p| icons(p, &equipment));
            self.named = Some(equipment.clone());
        }
        live.equipment = Some(equipment);
        // SAFETY: the game's own singleton, read on its frame thread.
        if let Ok(man) = unsafe { GameDataMan::instance() } {
            live.play_ms = Some(u64::from(man.play_time));
            live.ng_cycle = Some(man.ng_lvl);
            live.game_deaths = Some(man.death_count);
        }
        if !self.logged {
            self.logged = true;
            log(&format!(
                "logbook: the character's data read (level {}, NG+{}, play time {} s, game deaths {})",
                data.level,
                live.ng_cycle.map_or("?".into(), |n| n.to_string()),
                live.play_ms.map_or("?".into(), |t| (t / 1000).to_string()),
                live.game_deaths.map_or("?".into(), |n| n.to_string()),
            ));
        }
        if live != self.live {
            self.live = live;
            self.pending = true;
        }
    }
}

/// The boss whose health bar the game shows, if a boss fight is on (its
/// `NpcParam` row).
fn boss_bar() -> Option<i32> {
    // SAFETY: the game's own singleton, read on its frame thread.
    let man = unsafe { GameDataMan::instance() }.ok()?;
    let npc = man.boss_health_bar_npc_param_id as i32;
    (man.boss_fight_active && npc > 0).then_some(npc)
}

/// The equipment's ids with their lot item types.
fn slots(e: &Equipment) -> impl Iterator<Item = (i32, i32)> + '_ {
    use codex_items::category::{LOT_ARMOUR, LOT_TALISMAN, LOT_WEAPON};
    [
        (LOT_WEAPON, &e.right),
        (LOT_WEAPON, &e.left),
        (LOT_ARMOUR, &e.armour),
        (LOT_TALISMAN, &e.talismans),
    ]
    .into_iter()
    .flat_map(|(cat, ids)| ids.iter().map(move |&id| (cat, id)))
}

/// The names the game shows for the equipment's ids: a weapon's with its
/// upgrade level ("Heavy Longsword +10").
fn name(names: &codex_items::Names, e: &Equipment) -> BTreeMap<String, String> {
    let rows = crate::details::PARAMS.get();
    let mut out = BTreeMap::new();
    for (cat, id) in slots(e) {
        let level = if cat == codex_items::category::LOT_WEAPON {
            rows.and_then(|r| r.weapon(id)).map_or(0, |w| w.2)
        } else {
            0
        };
        if let Some(n) = codex_items::details::one::item_name(names, cat, id, level) {
            out.insert(id.to_string(), n);
        }
    }
    out
}

/// The equipment's icons (`iconId`) by id, those the params name.
fn icons(params: &codex_items::GameParams, e: &Equipment) -> BTreeMap<String, u32> {
    slots(e)
        .map(|(cat, id)| (id.to_string(), params.icon(cat, id)))
        .filter(|(_, icon)| *icon > 0)
        .collect()
}

#[cfg(feature = "game-tests")]
pub use death_test::DeathTest;

/// Test-only: the death of the logbook's game check.
#[cfg(feature = "game-tests")]
mod death_test {
    use super::*;

    /// Test-only: the flag file that makes the character die once, after the
    /// self-test, for the logbook's death check (scripted runs with their own
    /// copy of the test save only).
    pub const DEATH_FLAG: &str = "wayfarers_codex_death.enable";
    /// Frames in the world, after the self-test, before the death.
    const DEATH_AFTER_FRAMES: u32 = 300;
    /// Frames of the walk away (a walking pace: the game drops the runes at
    /// the last footing it saw, which a jump of metres does not give it), and
    /// to come to stand after it.
    const WALK_AWAY_FRAMES: u32 = 600;
    const SETTLE_AFTER_WALK: u32 = 180;
    /// Frames alive again before the warp back to the open map (the test
    /// save's respawn is not on it), and the grace warped to (Church of Elleh).
    const BACK_AFTER_FRAMES: u32 = 600;
    const BACK_GRACE: u32 = 61423600;

    /// Test-only (stage 50c): the file the run writes to let a waiting death
    /// go ahead, with the map point to die at (`<x> <y> <h>`: overworld map
    /// pixels and height), once the character stands where the run wants it
    /// to respawn (a grace it travelled to).
    pub const DEATH_GO: &str = "wayfarers_codex_death.go";
    /// Frames to stand at the point before the death (the game drops the
    /// runes at the last footing it saw), and the tries to get there.
    const AT_POINT_FRAMES: u32 = 240;
    const AT_POINT_TRIES: u32 = 5;
    /// How near the point counts as there (metres).
    const AT_POINT_M: f32 = 3.0;

    /// The death of the logbook's game check, and of the death waypoint's.
    #[derive(Default)]
    pub struct DeathTest {
        frames: u32,
        /// Metres to walk away from the spot before dying (the flag file's
        /// number; stage 51, so the warp back is not where the death was).
        away: f32,
        done: bool,
        /// Frames alive again after the death.
        back: u32,
        /// `wait` in the flag file: no death before the run's go file
        /// ([`DEATH_GO`]); `go`: it came, with the point to die at.
        wait: bool,
        go: Option<Option<[f32; 3]>>,
        /// Moving to the point: tries made, frames since the last.
        tries: u32,
        since_move: u32,
        /// At the point (or given up on it): the death may come.
        there: bool,
        /// `stay` in the flag file: no warp back after the respawn (the
        /// respawn is where the run wants the character).
        stay: bool,
    }

    impl DeathTest {
        pub fn from_flag_file(dir: &std::path::Path) -> Option<DeathTest> {
            let text = std::fs::read_to_string(dir.join(DEATH_FLAG)).ok()?;
            log("logbook test: the character dies once after the self-test");
            let mut words = text.split_whitespace();
            let away = words.next().and_then(|w| w.parse().ok()).unwrap_or(0.0);
            let rest: Vec<&str> = words.collect();
            Some(DeathTest {
                away,
                wait: rest.contains(&"wait"),
                stay: rest.contains(&"stay"),
                ..DeathTest::default()
            })
        }

        /// The run's go file, once: the point to die at, if it names one.
        fn take_go() -> Option<Option<[f32; 3]>> {
            let dir = crate::game::DLL_DIR.get()?;
            let text = std::fs::read_to_string(dir.join(DEATH_GO)).ok()?;
            let _ = std::fs::remove_file(dir.join(DEATH_GO));
            let v: Vec<f32> = text
                .split_whitespace()
                .filter_map(|w| w.parse().ok())
                .collect();
            let at = (v.len() == 3).then(|| [v[0], v[1], v[2]]);
            log(&format!("logbook test: go, the death at {at:?}"));
            Some(at)
        }

        /// Called every frame with the player in the world; `ready` once the
        /// self-test is done.
        pub fn frame(
            &mut self,
            player: &mut PlayerIns,
            position: &codex_core::tracker::Position,
            ready: bool,
        ) {
            if self.done {
                self.come_back(player);
                return;
            }
            if !ready {
                return;
            }
            if self.wait {
                if self.go.is_none() {
                    self.go = Self::take_go();
                    return;
                }
                if let Some(Some(at)) = self.go
                    && !self.at_point(player, position, at)
                {
                    return;
                }
            }
            self.frames += 1;
            let mut after = DEATH_AFTER_FRAMES;
            if self.away != 0.0 {
                after += WALK_AWAY_FRAMES + SETTLE_AFTER_WALK;
                let walked = self.frames.saturating_sub(DEATH_AFTER_FRAMES);
                if (1..=WALK_AWAY_FRAMES).contains(&walked) {
                    let physics = &mut player.chr_ins.modules.physics;
                    physics.position.0 += self.away / WALK_AWAY_FRAMES as f32;
                    physics.chr_proxy_pos_update_requested = true;
                }
                if walked == WALK_AWAY_FRAMES {
                    log(&format!(
                        "logbook test: the character walked {} m before the death",
                        self.away
                    ));
                }
            }
            if self.frames >= after && player.chr_ins.modules.data.hp > 0 {
                // Runes to drop, so the game leaves a bloodstain (stage 51).
                // SAFETY: the player's own game data, on the game's frame
                // thread; test runs only, on their own copy of the save.
                let data = unsafe { player.player_game_data.as_mut() };
                if data.rune_count == 0 {
                    data.rune_count = 1000;
                    log("logbook test: the character given 1000 runes");
                }
                player.chr_ins.modules.data.hp = 0;
                self.done = true;
                log("logbook test: the character's hit points set to 0");
            }
        }

        /// Puts the character on the overworld map point `at` (pixels and
        /// height), a metre above it to land on its floor; true once it has
        /// stood there long enough (or the tries are spent).
        fn at_point(
            &mut self,
            player: &mut PlayerIns,
            position: &codex_core::tracker::Position,
            at: [f32; 3],
        ) -> bool {
            use codex_core::coords::{MapName, px_to_global};
            if self.there {
                return true;
            }
            let Some(g) = position.global else {
                return false;
            };
            let t = px_to_global(MapName::Overworld, [at[0], at[1]], at[2]);
            let off = ((t.x - g.x).powi(2) + (t.z - g.z).powi(2)).sqrt();
            let near = off <= AT_POINT_M && (t.y - g.y).abs() <= AT_POINT_M;
            self.since_move += 1;
            if self.tries == 0 || (!near && self.since_move >= AT_POINT_FRAMES / 2) {
                if self.tries >= AT_POINT_TRIES {
                    log(&format!(
                        "logbook test: the death point not reached ({off:.1} m off, height {:.1} for {:.1})",
                        g.y, t.y
                    ));
                    self.there = true;
                    return true;
                }
                let physics = &mut player.chr_ins.modules.physics;
                physics.position.0 += t.x - g.x;
                physics.position.1 += t.y + 1.0 - g.y;
                physics.position.2 += t.z - g.z;
                physics.chr_proxy_pos_update_requested = true;
                self.tries += 1;
                self.since_move = 0;
                return false;
            }
            if near && self.since_move >= AT_POINT_FRAMES {
                log(&format!(
                    "logbook test: at the death point ({off:.1} m off, height {:.1} for {:.1})",
                    g.y, t.y
                ));
                self.there = true;
                return true;
            }
            false
        }

        /// The death waypoint's check: back to the open map once alive again.
        fn come_back(&mut self, player: &PlayerIns) {
            if self.away == 0.0
                || self.stay
                || self.back > BACK_AFTER_FRAMES
                || player.chr_ins.modules.data.hp <= 0
            {
                return;
            }
            self.back += 1;
            if self.back == BACK_AFTER_FRAMES {
                crate::warp::request(BACK_GRACE, 0);
            }
        }
    }
}
