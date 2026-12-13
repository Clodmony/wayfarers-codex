//! The logbook's kill watch (stages 35 and 38): the characters the game has
//! loaded, four times a second, from its own list of characters by
//! distance (`WorldChrMan.chr_inses_by_distance`); what it saw goes to
//! `codex_core::kills::Watch`, which tells the player's kills (the rules
//! are there). Only reads, only while the logbook records and its kill
//! count is on (the page's switches), in the frame task under the version
//! gate and its own `catch_unwind`; it times itself (the frame-cost check).
//!
//! What the game tells (found by tests in the game): a
//! character's `last_hit_by` is written by the damage code only at the
//! killing blow, and only with the handle of a character: the attacker,
//! for a projectile its owner, for a damage effect (poison, bleeding) the
//! one who applied it; a kill made on a co-op partner's game arrives with
//! the partner's (or their summon's) handle. A death nobody made (a fall, a
//! trap, a script) leaves it empty. So the killer is read from the handle:
//! the player's own, a character of the players' set (a partner), of the
//! spirit summons' set (whose summon: the summon manager's groups say
//! whether it was called here or by a partner), or of the map (an enemy,
//! an NPC).

use std::collections::HashMap;
use std::time::Instant;

use codex_core::kills::{By, Cost, EVERY_FRAMES, Look, Rule, Seen, Watch};
use codex_core::logbook::{KillSeen, RECENT_KILLS};
use eldenring::cs::{ChrIns, FieldInsHandle, FieldInsType, WorldChrMan};

use crate::game::log;

/// Characters read from the list at most (the game keeps a few hundred
/// loaded).
const MAX_LIST: usize = 1024;
/// Characters known alive but out of the list, looked up by handle at
/// most per look.
const MAX_LOOKUPS: usize = 16;
/// Kills and deaths not counted that the log names in full (for a game
/// where someone plays: co-op, summons, traps).
const LOG_KILLS: u32 = 12;
const LOG_NOT_COUNTED: u32 = 40;
/// The cost is logged after a minute, then every 30 minutes.
const LOG_FIRST_FRAMES: u64 = 60 * 60;
const LOG_EVERY_FRAMES: u64 = 30 * 60 * 60;

/// The kills by what counted them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct ByRule {
    /// The game names the player.
    pub player: u32,
    /// The game names the player's spirit summon or mount.
    pub summon: u32,
    /// Nobody named, near the player.
    pub near: u32,
}

#[derive(Default)]
pub struct KillWatch {
    watch: Watch,
    /// The handles of the characters followed, by key.
    handles: HashMap<u64, FieldInsHandle>,
    /// The player object of the last look (a new one: a load).
    player: usize,
    pub cost: Cost,
    /// Kills seen since the game started, and the last of them.
    pub kills: u32,
    pub recent: Vec<KillSeen>,
    /// The kills by what counted them (for the log and the test).
    pub by_rule: ByRule,
    logged_kills: u32,
    /// Deaths seen and not counted (for the log and the test).
    pub not_counted: u32,
    /// The watch's frame when it last logged its cost.
    logged_at: Option<u64>,
}

/// A handle as one number (the key of the core's watch).
pub fn key(h: &FieldInsHandle) -> u64 {
    const _: () = assert!(size_of::<FieldInsHandle>() == 8);
    // SAFETY: a plain 8-byte value (selector and block id).
    unsafe { std::mem::transmute::<FieldInsHandle, u64>(*h) }
}

/// The character's type as the game holds it (read as a number: a value
/// the library's enum does not know must not be read as that enum).
pub fn chr_type(c: &ChrIns) -> i32 {
    // SAFETY: the field is a 4-byte value inside the character.
    unsafe { std::ptr::from_ref(&c.chr_type).cast::<i32>().read() }
}

/// Horizontal metres between two characters (the same physics space).
pub fn distance(a: &ChrIns, b: &ChrIns) -> f32 {
    let (p, q) = (&a.modules.physics.position, &b.modules.physics.position);
    (p.0 - q.0).hypot(p.2 - q.2)
}

/// A handle for the log: what it names and where.
pub fn handle_text(world: &WorldChrMan, h: &FieldInsHandle) -> String {
    if h.is_empty() {
        return "nobody".into();
    }
    let set = h.selector.container() as i32;
    let what = match h.selector.field_ins_type() {
        Some(FieldInsType::Chr) if set == world.player_chr_set.index => "a player",
        Some(FieldInsType::Chr) if set == world.summon_buddy_chr_set.index => "a summon or mount",
        Some(FieldInsType::Chr) => "a map character",
        Some(FieldInsType::Bullet) => "a projectile",
        _ => "no character",
    };
    match world.chr_ins_by_handle(h) {
        Some(a) => format!(
            "{what}, NpcParam {}, c{:04}, team {}",
            a.npc_param_id, a.character_id, a.team_type
        ),
        None => format!("{what}, not loaded"),
    }
}

/// Whether the spirit summon or mount `a` is the local player's own:
/// `Some(false)` for one a co-op partner called, `None` when the game does
/// not tell.
fn own_buddy(world: &WorldChrMan, me: &ChrIns, a: &ChrIns) -> Option<bool> {
    let ptr = std::ptr::from_ref(a);
    // The summon manager's groups: every spirit summon alive, with whether
    // it was made on a partner's request.
    for owner in world.summon_buddy_manager.groups.iter() {
        for g in owner.second.iter() {
            if std::ptr::eq(g.chr_ins.as_ptr(), ptr) {
                return Some(!g.is_remote);
            }
        }
    }
    // No spirit summon: a mount. The player's own is the one they ride or
    // rode last.
    let mine = me
        .modules
        .ride
        .last_mounted
        .is_some_and(|m| std::ptr::eq(m.as_ptr(), ptr));
    mine.then_some(true)
}

/// Who killed `c` (its `last_hit_by`; see the module's notes).
pub fn by(world: &WorldChrMan, c: &ChrIns, me: &ChrIns) -> By {
    let h = &c.last_hit_by;
    if h.is_empty() {
        return By::Nothing;
    }
    if *h == me.field_ins_handle {
        return By::Player;
    }
    if h.selector.field_ins_type() != Some(FieldInsType::Chr) {
        // The game writes characters only; anything else is not known.
        return By::Unknown;
    }
    let set = h.selector.container() as i32;
    if set == world.player_chr_set.index {
        // Another player: a co-op partner, an invader.
        return By::Other;
    }
    if set == world.summon_buddy_chr_set.index {
        return match world
            .chr_ins_by_handle(h)
            .filter(|a| a.field_ins_handle == *h)
            .and_then(|a| own_buddy(world, me, a))
        {
            Some(true) => By::Summon,
            Some(false) => By::Other,
            None => By::Unknown,
        };
    }
    // A character of the map: an enemy, an NPC (loaded still or not).
    By::Other
}

/// The game's name of an `NpcParam` row (its `NpcName`), once the item
/// list read the params and the texts.
fn name_of(npc_param: i32) -> (Option<i32>, Option<String>) {
    let id = crate::items::PARAMS
        .get()
        .and_then(|p| p.npc_names.get(&npc_param).copied())
        .filter(|&n| n > 0);
    let name = id.and_then(|n| {
        crate::logbook::NAMES
            .get()
            .and_then(|names| names.npc(n))
            .map(str::to_string)
    });
    (id, name)
}

impl KillWatch {
    /// Called every frame while the watch is on; looks every
    /// [`EVERY_FRAMES`]. True when new kills came.
    pub fn frame(&mut self, world: &WorldChrMan, frame: u64, now_ms: u64) -> bool {
        self.cost.frames += 1;
        if !frame.is_multiple_of(EVERY_FRAMES) {
            return false;
        }
        let started = Instant::now();
        let new = self.look(world, now_ms);
        self.cost
            .add(started.elapsed().as_micros().try_into().unwrap_or(u64::MAX));
        let due = match self.logged_at {
            None => self.cost.frames >= LOG_FIRST_FRAMES,
            Some(at) => self.cost.frames - at >= LOG_EVERY_FRAMES,
        };
        if due {
            self.logged_at = Some(self.cost.frames);
            log(&format!(
                "kills: {} counted ({} the player's, {} their summon's, {} by the radius), \
                 {} deaths not counted; the watch: {} looks, \
                 {:.1} µs a look, longest {} µs, {:.2} µs a frame ({:.4} % of a 60 fps frame), \
                 {} characters followed",
                self.kills,
                self.by_rule.player,
                self.by_rule.summon,
                self.by_rule.near,
                self.not_counted,
                self.cost.looks,
                self.cost.total_us as f64 / self.cost.looks.max(1) as f64,
                self.cost.max_us,
                self.cost.per_frame_us(),
                self.cost.frame_pct(),
                self.watch.len()
            ));
        }
        new
    }

    fn look(&mut self, world: &WorldChrMan, now_ms: u64) -> bool {
        let Some(player) = world.main_player.as_ref() else {
            return false;
        };
        let me = &player.chr_ins;
        let ptr = std::ptr::from_ref(me) as usize;
        if ptr != self.player {
            // A load: the handles are given anew.
            self.player = ptr;
            self.watch.clear();
            self.handles.clear();
        }
        let my = me.field_ins_handle;
        let me: &ChrIns = me;
        let mut seen: Vec<Seen> = Vec::with_capacity(64);
        let mut keys: Vec<u64> = Vec::with_capacity(64);
        for e in world.chr_inses_by_distance.iter().take(MAX_LIST) {
            // SAFETY: the game's own list of its loaded characters, read on
            // its frame thread after the physics step.
            let c = unsafe { e.chr_ins.as_ref() };
            if c.field_ins_handle == my {
                continue;
            }
            // Every character the game has loaded, however far: a kill
            // from afar is the player's when the game says so.
            let d = distance(me, c);
            let k = key(&c.field_ins_handle);
            self.handles.insert(k, c.field_ins_handle);
            keys.push(k);
            seen.push(self.seen(world, c, d, me, k));
        }
        // Known alive, not in the list now: by handle (a death may take a
        // character out of the list before it was seen dead).
        let missing: Vec<u64> = self
            .watch
            .alive_keys()
            .filter(|k| !keys.contains(k))
            .take(MAX_LOOKUPS)
            .collect();
        for k in missing {
            let Some(h) = self.handles.get(&k).copied() else {
                continue;
            };
            if let Some(c) = world.chr_ins_by_handle(&h)
                && c.field_ins_handle == h
            {
                let d = distance(me, c);
                seen.push(self.seen(world, c, d, me, k));
            }
        }
        let Look { kills, not_counted } = self.watch.look(now_ms, &seen);
        // The killer as the game names it, for the log.
        let killer = |key: u64| {
            self.handles
                .get(&key)
                .and_then(|h| world.chr_ins_by_handle(h))
                .map_or_else(
                    || "unknown".to_string(),
                    |c| handle_text(world, &c.last_hit_by),
                )
        };
        for n in &not_counted {
            self.not_counted += 1;
            if self.not_counted <= LOG_NOT_COUNTED {
                log(&format!(
                    "kills: a death not counted (NpcParam {}, c{:04}, {:.1} m, killed by {:?}: {})",
                    n.npc_param,
                    n.model,
                    n.dist_m,
                    n.by,
                    killer(n.key)
                ));
            }
        }
        let new = !kills.is_empty();
        for k in kills {
            let (name_id, name) = name_of(k.npc_param);
            self.kills += 1;
            match (k.rule, k.by) {
                (Rule::Near, _) => self.by_rule.near += 1,
                (_, By::Summon) => self.by_rule.summon += 1,
                _ => self.by_rule.player += 1,
            }
            // The first kills, and for longer those not plainly the
            // player's own (a summon's, the radius rule).
            let plain = k.rule == Rule::Attributed && k.by == By::Player;
            if self.kills <= 3 || (!plain && self.logged_kills < LOG_KILLS) {
                self.logged_kills += 1;
                log(&format!(
                    "kills: kill {} (NpcParam {}, c{:04}, {}, {:.1} m, killed by {:?}: {}; rule {:?})",
                    self.kills,
                    k.npc_param,
                    k.model,
                    name.as_deref().unwrap_or("no name"),
                    k.dist_m,
                    k.by,
                    killer(k.key),
                    k.rule
                ));
            }
            self.recent.push(KillSeen {
                npc_param: k.npc_param,
                model: k.model,
                name_id,
                name,
                near: k.rule == Rule::Near,
            });
            if self.recent.len() > RECENT_KILLS {
                self.recent.remove(0);
            }
        }
        self.handles
            .retain(|k, _| keys.contains(k) || self.watch.alive_keys().any(|a| a == *k));
        new
    }

    fn seen(&self, world: &WorldChrMan, c: &ChrIns, d: f32, me: &ChrIns, k: u64) -> Seen {
        let alive = c.modules.data.hp > 0;
        Seen {
            key: k,
            npc_param: c.npc_param_id,
            model: c.character_id,
            team: c.team_type,
            chr_type: chr_type(c),
            alive,
            dist_m: d,
            // Who hit it matters only at its death.
            by: if alive { By::Nothing } else { by(world, c, me) },
            own: c.field_ins_handle.selector.container() as i32 == world.summon_buddy_chr_set.index,
        }
    }
}
