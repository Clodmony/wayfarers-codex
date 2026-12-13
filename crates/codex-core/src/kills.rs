//! Normal enemy kills (stage 35): which deaths of the characters around
//! the player are the player's kills. The game keeps no record of them
//! (normal enemies come back at every rest), so the DLL looks at the
//! characters near the player a few times a second and gives this watch
//! what it saw ([`Seen`]); the watch notes a character that goes from
//! alive to dead and tells whether that death is the player's ([`Kill`]).
//!
//! The rules, each a constant or a function here so the unit tests hold
//! them:
//!
//! - **Alive to dead, once:** a character counts when it was seen alive
//!   and is now seen dead (hit points at nothing). After that it is dead
//!   and counts no more until it is seen alive again (a rest at a grace, a
//!   reload). One seen dead first (a corpse at a load) never counts.
//! - **Who made the kill** (the game's `last_hit_by` of the dead
//!   character; stage 38 found what it is: the game writes it only at the
//!   killing blow, and only with a character: for a projectile its owner,
//!   for poison or bleeding the one who applied it): the player
//!   ([`By::Player`]) or the player's own spirit summon or mount
//!   ([`By::Summon`]) count at any distance ([`Rule::Attributed`]); another
//!   character ([`By::Other`]: an enemy, an NPC, a co-op partner, a
//!   partner's summon) never counts.
//! - **Where the game names nobody** the old radius rule decides
//!   ([`Rule::Near`], said in the data): no killer at all
//!   ([`By::Nothing`]: a fall, a trap, a script) counts within
//!   [`NEAR_UNHIT_M`]; a killer the game no longer knows or whose owner
//!   cannot be told ([`By::Unknown`]) within [`KILL_RADIUS_M`]. Horizontal
//!   distance at the moment the death is seen.
//! - **Enemies only** ([`is_enemy`]): by the character's team (the NPC
//!   param's team type, which the game copies to the character): friendly
//!   NPCs, spirit summons, Torrent, the player's side and the teams that
//!   attack nobody are left out, and by its character type: players,
//!   phantoms, co-op partners and summoned NPC helpers are left out.
//!   Critters (sheep, birds, crabs, ...) are on the enemy team in the
//!   game's data and nothing in it tells them apart from small enemies:
//!   the mod's name table marks them ([`names`]), and the recorder shows
//!   them apart and counts them only while its `critters` setting is on.
//!   Bosses are left out by the recorder (they are logged as bosses).

use std::collections::HashMap;

use serde::Serialize;

/// A death whose killer the game no longer knows counts this near the
/// player (horizontally): past the reach of melee and of spells and bows
/// aimed at a target.
pub const KILL_RADIUS_M: f32 = 50.0;
/// A death with no killer at all (a fall) counts only this near.
pub const NEAR_UNHIT_M: f32 = 15.0;
/// A character not seen this long is forgotten (unloaded).
pub const FORGET_MS: u64 = 60_000;
/// The watch looks this often (frames at 60 a second: four a second).
pub const EVERY_FRAMES: u64 = 15;

/// Team types (`NpcParam.teamType`, the character's `team_type`) that are
/// not enemies of the player. From the game's own data: 0 none (props,
/// dummies), 1 the player, 2 white phantoms and NPC summons, 5 wandering
/// ghosts, 8 allies, 10 Torrent, 24 neutral merchants, 26 friendly NPCs,
/// 47 spirit summons.
pub const FRIENDLY_TEAMS: [u8; 9] = [0, 1, 2, 5, 8, 10, 24, 26, 47];

/// Character types (`ChrType`) that are players or their helpers, never
/// enemies: the local player, phantoms (white, blue, gray), invaders and
/// co-op partners (players), ghosts and messages, the arena, summoned NPC
/// helpers.
pub const PLAYER_TYPES: [i32; 15] = [0, 1, 2, 3, 4, 8, 10, 11, 13, 14, 15, 16, 17, 18, 19];

mod names;

pub use names::{ENEMY_NAMES, EnemyName, lookup};

/// The name an enemy is listed under: the game's own (`NpcName`), else
/// the table's for its row, else the table's for its model; `None` for
/// one with none of them (listed as `Unknown enemy`).
pub fn enemy_name<'a>(
    game: Option<&'a str>,
    model: u32,
    param: i32,
    table: &'a [EnemyName],
) -> Option<&'a str> {
    game.filter(|g| !g.is_empty())
        .or_else(|| lookup(model, param, table).map(|n| n.name))
}

/// A harmless animal by the table (one the game names never is).
pub fn is_critter(game: Option<&str>, model: u32, param: i32, table: &[EnemyName]) -> bool {
    game.is_none_or(str::is_empty) && lookup(model, param, table).is_some_and(|n| n.critter)
}

/// Who made the kill, as far as the game tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// The player: a hit, their projectile, their poison or bleeding.
    Player,
    /// The player's own spirit summon, or the mount they ride.
    Summon,
    /// Another character: an enemy, an NPC, a co-op partner, a partner's
    /// spirit summon.
    Other,
    /// A killer the game no longer knows (unloaded since), or a summon
    /// whose owner cannot be told.
    Unknown,
    /// No killer: a fall, a trap, a script.
    Nothing,
}

/// Which rule made a death the player's kill.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Rule {
    /// The game names the player or their summon as the killer.
    Attributed,
    /// The game names nobody; the death was near the player.
    Near,
}

/// One character as the DLL saw it at a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    /// The game's handle of the character (stays while it is loaded).
    pub key: u64,
    /// Its `NpcParam` row.
    pub npc_param: i32,
    /// Its model (`c4300` is 4300).
    pub model: u32,
    pub team: u8,
    pub chr_type: i32,
    pub alive: bool,
    /// Horizontal metres from the player.
    pub dist_m: f32,
    pub by: By,
    /// One of the player's own (spirit summon, Torrent), whatever its team.
    pub own: bool,
}

/// A kill of the player's.
#[derive(Clone, Debug, PartialEq)]
pub struct Kill {
    /// The dead character's key (as [`Seen::key`]).
    pub key: u64,
    pub npc_param: i32,
    pub model: u32,
    pub dist_m: f32,
    pub by: By,
    pub rule: Rule,
}

/// A death the watch saw and did not count, and why (for the log).
#[derive(Clone, Debug, PartialEq)]
pub struct NotCounted {
    pub key: u64,
    pub npc_param: i32,
    pub model: u32,
    pub dist_m: f32,
    pub by: By,
}

/// Whether a character is an enemy of the player (see the module's rules).
pub fn is_enemy(team: u8, chr_type: i32, own: bool) -> bool {
    !own && !FRIENDLY_TEAMS.contains(&team) && !PLAYER_TYPES.contains(&chr_type)
}

/// Whether a death at `dist_m` by `by` is the player's kill, and by which
/// rule.
pub fn decide(by: By, dist_m: f32) -> Option<Rule> {
    match by {
        By::Player | By::Summon => Some(Rule::Attributed),
        By::Other => None,
        By::Unknown => (dist_m <= KILL_RADIUS_M).then_some(Rule::Near),
        By::Nothing => (dist_m <= NEAR_UNHIT_M).then_some(Rule::Near),
    }
}

#[derive(Clone, Copy, Debug)]
struct State {
    npc_param: i32,
    alive: bool,
    seen_ms: u64,
}

/// What one look found.
#[derive(Debug, Default, PartialEq)]
pub struct Look {
    pub kills: Vec<Kill>,
    pub not_counted: Vec<NotCounted>,
}

/// The characters around the player, followed from look to look.
#[derive(Debug, Default)]
pub struct Watch {
    states: HashMap<u64, State>,
}

impl Watch {
    /// One look: the characters seen now (enemies or not; the watch picks).
    pub fn look(&mut self, now_ms: u64, seen: &[Seen]) -> Look {
        let mut out = Look::default();
        for s in seen {
            if !is_enemy(s.team, s.chr_type, s.own) {
                self.states.remove(&s.key);
                continue;
            }
            let was = self.states.get(&s.key).copied();
            // A handle given to another character since: a new one.
            let was = was.filter(|w| w.npc_param == s.npc_param);
            if !s.alive && was.is_some_and(|w| w.alive) {
                if let Some(rule) = decide(s.by, s.dist_m) {
                    out.kills.push(Kill {
                        key: s.key,
                        npc_param: s.npc_param,
                        model: s.model,
                        dist_m: s.dist_m,
                        by: s.by,
                        rule,
                    });
                } else {
                    out.not_counted.push(NotCounted {
                        key: s.key,
                        npc_param: s.npc_param,
                        model: s.model,
                        dist_m: s.dist_m,
                        by: s.by,
                    });
                }
            }
            self.states.insert(
                s.key,
                State {
                    npc_param: s.npc_param,
                    alive: s.alive,
                    seen_ms: now_ms,
                },
            );
        }
        self.states
            .retain(|_, st| now_ms.saturating_sub(st.seen_ms) < FORGET_MS);
        out
    }

    /// The characters known alive that this look did not see (out of the
    /// list): the DLL looks them up by handle, as a death can take a
    /// character out of the list before it was seen dead.
    pub fn alive_keys(&self) -> impl Iterator<Item = u64> + '_ {
        self.states.iter().filter(|(_, s)| s.alive).map(|(k, _)| *k)
    }

    /// Forgets everything (a load: the handles are given anew).
    pub fn clear(&mut self) {
        self.states.clear();
    }

    pub fn len(&self) -> usize {
        self.states.len()
    }

    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }
}

/// The time the watch takes, for the frame-cost check.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Cost {
    /// Looks taken.
    pub looks: u64,
    /// Frames the game ran meanwhile.
    pub frames: u64,
    /// Microseconds of all looks.
    pub total_us: u64,
    pub max_us: u64,
}

impl Cost {
    pub fn add(&mut self, us: u64) {
        self.looks += 1;
        self.total_us += us;
        self.max_us = self.max_us.max(us);
    }

    /// The watch's mean time per frame (µs).
    pub fn per_frame_us(&self) -> f64 {
        self.total_us as f64 / self.frames.max(1) as f64
    }

    /// Its share of a frame at 60 frames a second, in percent.
    pub fn frame_pct(&self) -> f64 {
        self.per_frame_us() / (1_000_000.0 / 60.0) * 100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enemy(key: u64, alive: bool, dist_m: f32, by: By) -> Seen {
        Seen {
            key,
            npc_param: 43_000_010,
            model: 4300,
            team: 6,
            chr_type: 5,
            alive,
            dist_m,
            by,
            own: false,
        }
    }

    #[test]
    fn alive_to_dead_is_a_kill() {
        let mut w = Watch::default();
        assert!(
            w.look(0, &[enemy(1, true, 10.0, By::Nothing)])
                .kills
                .is_empty()
        );
        let l = w.look(250, &[enemy(1, false, 10.0, By::Player)]);
        assert_eq!(l.kills.len(), 1);
        assert_eq!(l.kills[0].npc_param, 43_000_010);
        assert_eq!(l.kills[0].model, 4300);
    }

    #[test]
    fn once_per_death_until_alive_again() {
        let mut w = Watch::default();
        w.look(0, &[enemy(1, true, 5.0, By::Nothing)]);
        assert_eq!(
            w.look(250, &[enemy(1, false, 5.0, By::Player)]).kills.len(),
            1
        );
        // Still dead: no more.
        for t in 1..20 {
            assert!(
                w.look(250 + t * 250, &[enemy(1, false, 5.0, By::Player)])
                    .kills
                    .is_empty()
            );
        }
        // A rest: alive again, then killed again.
        w.look(10_000, &[enemy(1, true, 5.0, By::Player)]);
        assert_eq!(
            w.look(10_250, &[enemy(1, false, 5.0, By::Player)])
                .kills
                .len(),
            1
        );
    }

    #[test]
    fn seen_dead_first_never_counts() {
        let mut w = Watch::default();
        assert!(
            w.look(0, &[enemy(1, false, 5.0, By::Player)])
                .kills
                .is_empty()
        );
        assert!(
            w.look(250, &[enemy(1, false, 5.0, By::Player)])
                .kills
                .is_empty()
        );
    }

    #[test]
    fn the_decision() {
        // The player's and their summon's: at any distance, attributed.
        for d in [0.0, 49.0, 120.0, 400.0] {
            assert_eq!(decide(By::Player, d), Some(Rule::Attributed));
            assert_eq!(decide(By::Summon, d), Some(Rule::Attributed));
        }
        // Another character's (an enemy, a partner, a partner's summon):
        // never, however near.
        for d in [0.0, 1.0, 49.0, 120.0] {
            assert_eq!(decide(By::Other, d), None);
        }
        // Nobody named: the radius, and said so.
        assert_eq!(decide(By::Unknown, 30.0), Some(Rule::Near));
        assert_eq!(decide(By::Unknown, KILL_RADIUS_M), Some(Rule::Near));
        assert_eq!(decide(By::Unknown, KILL_RADIUS_M + 0.1), None);
        assert_eq!(decide(By::Nothing, NEAR_UNHIT_M), Some(Rule::Near));
        assert_eq!(decide(By::Nothing, NEAR_UNHIT_M + 1.0), None);
    }

    #[test]
    fn far_kills_and_the_rule_in_the_look() {
        let mut w = Watch::default();
        w.look(
            0,
            &[
                enemy(1, true, 40.0, By::Nothing),
                enemy(2, true, 170.0, By::Nothing),
                enemy(3, true, 170.0, By::Nothing),
                enemy(4, true, 12.0, By::Nothing),
                enemy(5, true, 70.0, By::Nothing),
            ],
        );
        let l = w.look(
            250,
            &[
                enemy(1, false, 40.0, By::Summon),
                enemy(2, false, 170.0, By::Player),
                enemy(3, false, 170.0, By::Unknown),
                enemy(4, false, 12.0, By::Nothing),
                enemy(5, false, 70.0, By::Other),
            ],
        );
        let got: Vec<(f32, By, Rule)> = l.kills.iter().map(|k| (k.dist_m, k.by, k.rule)).collect();
        assert_eq!(
            got,
            vec![
                (40.0, By::Summon, Rule::Attributed),
                (170.0, By::Player, Rule::Attributed),
                (12.0, By::Nothing, Rule::Near),
            ]
        );
        let not: Vec<(f32, By)> = l.not_counted.iter().map(|k| (k.dist_m, k.by)).collect();
        assert_eq!(not, vec![(170.0, By::Unknown), (70.0, By::Other)]);
    }

    #[test]
    fn killed_by_another_or_a_far_fall_is_none() {
        let mut w = Watch::default();
        w.look(
            0,
            &[
                enemy(1, true, 5.0, By::Nothing),
                enemy(2, true, 30.0, By::Nothing),
            ],
        );
        let l = w.look(
            250,
            &[
                enemy(1, false, 5.0, By::Other),
                enemy(2, false, 30.0, By::Nothing),
            ],
        );
        assert!(l.kills.is_empty());
        assert_eq!(l.not_counted.len(), 2);
        // A fall right beside the player counts, by the radius rule.
        let mut w = Watch::default();
        w.look(0, &[enemy(3, true, 8.0, By::Nothing)]);
        let l = w.look(250, &[enemy(3, false, 8.0, By::Nothing)]);
        assert_eq!(l.kills.len(), 1);
        assert_eq!(l.kills[0].rule, Rule::Near);
    }

    #[test]
    fn not_enemies() {
        // Friendly NPC, spirit summon, Torrent, co-op partner, own summon.
        assert!(!is_enemy(26, 5, false));
        assert!(!is_enemy(47, 5, false));
        assert!(!is_enemy(10, 5, false));
        assert!(!is_enemy(6, 1, false));
        assert!(!is_enemy(6, 19, false));
        assert!(!is_enemy(6, 5, true));
        // Enemies, bosses' teams, NPC invaders, enemy factions.
        assert!(is_enemy(6, 5, false));
        assert!(is_enemy(7, 5, false));
        assert!(is_enemy(28, 20, false));
        assert!(is_enemy(51, 5, false));
        let mut w = Watch::default();
        let mut friend = enemy(1, true, 5.0, By::Nothing);
        friend.team = 26;
        w.look(0, std::slice::from_ref(&friend));
        friend.alive = false;
        friend.by = By::Player;
        assert!(w.look(250, &[friend]).kills.is_empty());
        assert!(w.is_empty());
    }

    #[test]
    fn a_handle_given_to_another_character() {
        let mut w = Watch::default();
        w.look(0, &[enemy(1, true, 5.0, By::Nothing)]);
        let mut other = enemy(1, false, 5.0, By::Player);
        other.npc_param = 45_000_000;
        assert!(w.look(250, &[other]).kills.is_empty());
    }

    #[test]
    fn forgets_the_unloaded_and_lists_the_alive() {
        let mut w = Watch::default();
        w.look(
            0,
            &[
                enemy(1, true, 5.0, By::Nothing),
                enemy(2, false, 5.0, By::Nothing),
            ],
        );
        let alive: Vec<u64> = w.alive_keys().collect();
        assert_eq!(alive, vec![1]);
        w.look(FORGET_MS + 1, &[]);
        assert!(w.is_empty());
    }

    #[test]
    fn names_in_order() {
        const fn n(model: u32, params: Option<(i32, i32)>, name: &'static str) -> EnemyName {
            EnemyName {
                model,
                params,
                name,
                critter: false,
            }
        }
        const T: &[EnemyName] = &[
            n(0, Some((43_000_010, 43_000_010)), "Test Soldier"),
            n(0, None, "Test Human"),
            n(2120, None, "Test Wolf"),
            EnemyName {
                model: 6100,
                params: None,
                name: "Test Hare",
                critter: true,
            },
        ];
        // The game's name first.
        assert_eq!(
            enemy_name(Some("Merchant"), 0, 43_000_010, T),
            Some("Merchant")
        );
        // Then the row, then the model.
        assert_eq!(enemy_name(None, 0, 43_000_010, T), Some("Test Soldier"));
        assert_eq!(enemy_name(None, 0, 43_000_020, T), Some("Test Human"));
        assert_eq!(enemy_name(Some(""), 2120, 1, T), Some("Test Wolf"));
        assert_eq!(enemy_name(None, 4300, 1, T), None);
        // Critters by the table, never one the game names.
        assert!(is_critter(None, 6100, 61_000_000, T));
        assert!(!is_critter(Some("Hare"), 6100, 61_000_000, T));
        assert!(!is_critter(None, 2120, 1, T));
        assert!(!is_critter(None, 9999, 1, T));
    }

    #[test]
    fn the_shipped_table() {
        // Whole models.
        assert_eq!(
            enemy_name(None, 4311, 43_110_010, ENEMY_NAMES),
            Some("Godrick Soldier")
        );
        assert_eq!(
            enemy_name(None, 4300, 43_006_020, ENEMY_NAMES),
            Some("Wandering Noble")
        );
        // A variant range wins over the model, the model is the fallback.
        assert_eq!(
            enemy_name(None, 4191, 41_912_014, ENEMY_NAMES),
            Some("Ash-of-War Scarab")
        );
        assert_eq!(
            enemy_name(None, 4191, 41_915_062, ENEMY_NAMES),
            Some("Somber Scarab")
        );
        assert_eq!(
            enemy_name(None, 4191, 41_919_000, ENEMY_NAMES),
            Some("Scarab")
        );
        assert_eq!(
            enemy_name(None, 3300, 33_001_940, ENEMY_NAMES),
            Some("Nox Swordstress")
        );
        assert_eq!(
            enemy_name(None, 3300, 33_000_940, ENEMY_NAMES),
            Some("Nox Monk")
        );
        assert_eq!(enemy_name(None, 6060, 60_603_000, ENEMY_NAMES), Some("Ram"));
        assert_eq!(
            enemy_name(None, 6060, 60_600_010, ENEMY_NAMES),
            Some("Sheep")
        );
        // A row of another model's range does not match.
        assert_eq!(
            enemy_name(None, 4190, 41_912_014, ENEMY_NAMES),
            Some("Scarab")
        );
        assert_eq!(
            enemy_name(None, 4192, 41_502_000, ENEMY_NAMES),
            Some("Scarab")
        );
        // Unknowns stay unknown: event dummies, humans without a game name.
        assert_eq!(enemy_name(None, 100, 1_000_000, ENEMY_NAMES), None);
        assert_eq!(enemy_name(None, 0, 0, ENEMY_NAMES), None);
        // Critters: fleeing animals; rams, boars and wolves attack.
        assert!(is_critter(None, 6100, 61_000_010, ENEMY_NAMES));
        assert!(is_critter(None, 6060, 60_600_010, ENEMY_NAMES));
        assert!(!is_critter(None, 6060, 60_603_000, ENEMY_NAMES));
        assert!(!is_critter(None, 6050, 60_500_000, ENEMY_NAMES));
        assert!(!is_critter(None, 4070, 40_700_000, ENEMY_NAMES));
        assert!(is_critter(None, 4191, 41_912_014, ENEMY_NAMES));
        assert!(!is_critter(None, 2270, 22_700_000, ENEMY_NAMES));
        assert!(is_critter(None, 2271, 22_710_000, ENEMY_NAMES));
    }

    #[test]
    fn the_table_is_well_formed() {
        let mut models = std::collections::BTreeSet::new();
        let mut last = 0;
        for n in ENEMY_NAMES {
            assert!(!n.name.trim().is_empty(), "{n:?}");
            assert_eq!(n.name, n.name.trim(), "{n:?}");
            // Sorted by model, every model's own entry once and last.
            assert!(n.model >= last, "not sorted at {n:?}");
            last = n.model;
            match n.params {
                None => assert!(models.insert(n.model), "twice: {n:?}"),
                Some((a, b)) => {
                    assert!(!models.contains(&n.model), "range after the model: {n:?}");
                    assert!(a <= b, "{n:?}");
                    // The model's own rows.
                    let m = i64::from(n.model) * 10_000;
                    assert!(i64::from(a) >= m && i64::from(b) < m + 10_000, "{n:?}");
                }
            }
        }
        // Ranges of one model do not overlap.
        for (i, x) in ENEMY_NAMES.iter().enumerate() {
            for y in &ENEMY_NAMES[i + 1..] {
                if let (Some((a, b)), Some((c, d))) = (x.params, y.params) {
                    assert!(x.model != y.model || b < c || d < a, "{x:?} {y:?}");
                }
            }
        }
    }

    #[test]
    fn cost() {
        let mut c = Cost::default();
        c.add(30);
        c.add(50);
        c.frames = 30;
        assert_eq!(c.max_us, 50);
        assert!((c.per_frame_us() - 80.0 / 30.0).abs() < 1e-9);
        assert!(c.frame_pct() < 0.5);
    }
}
