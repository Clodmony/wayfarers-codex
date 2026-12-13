//! Test-only: enemies near the player die in every way the kill watch tells
//! apart (stages 35 and 38's game check). Enabled only by the file
//! `wayfarers_codex_kills.txt` next to the DLL, in scripted runs with their
//! own copy of the test save (`KILLS=1 scripts/run-test.sh` in a slot).
//!
//! After the self-test it waits for the characters around to load, lists
//! them (`survey`) and runs its cases one after the other, each with an
//! enemy of its own. The mod's test steps cannot swing a weapon, but they
//! can fire a projectile for any character (the game's own bullet spawn),
//! and a projectile's hit goes through the game's damage code like any
//! other, so these deaths are real kills with the game's own attribution:
//!
//! - `bullet`: the player's projectile kills an enemy beside the player:
//!   the player's kill.
//! - `far`: the same at an enemy about 100 m away (past the old watch
//!   range): the player's kill.
//! - `enemy-bullet`: another character's projectile kills an enemy beside
//!   the player (the shooter is an enemy put on a team that fights the
//!   enemies): not counted.
//! - `summon`: the player's own spirit summon (called through the game's
//!   summon manager) kills by its projectile: counted, the summon's.
//! - `partner-summon`: the same with the summon marked as called by a
//!   co-op partner (the manager's flag, set for the moment): not counted.
//!
//! And deaths set in memory (hit points 0) for what cannot be staged:
//! `partner` (killed by another player's handle: not counted), `fall-near`
//! (no killer, beside the player: counted by the radius rule), `fall-far`
//! (no killer, 20 to 60 m away: not counted), `gone` (a summon's handle the
//! game no longer knows, near: the radius rule).
//!
//! The player cannot be hit meanwhile (in memory only). The report
//! (`/api/killtest`, `wayfarers_codex_killtest.json`) gives per case what
//! the watch did, and the watch's cost.

use std::path::Path;

use codex_core::kills::{Cost, is_enemy};
use codex_core::server::Hub;
use eldenring::cs::{
    BehaviorParam, Bullet, BulletSpawnData, CSBulletManager, ChrIns, FieldInsHandle,
    FieldInsSelector, FieldInsType, SoloParamRepository, WorldChrMan,
};
use fromsoftware_shared::FromStatic;
use serde::Serialize;

use crate::game::log;
use crate::kills::{ByRule, KillWatch, chr_type, distance, handle_text, key};

pub const FLAG: &str = "wayfarers_codex_kills.txt";
/// Frames after the self-test before the survey (the area loads).
const SETTLE_FRAMES: u32 = 600;
/// Frames a case's enemy stands in place before it dies (the watch sees it
/// alive there), a death may take, and the watch gets to count it.
const READY_FRAMES: u32 = 60;
const DEATH_FRAMES: u32 = 300;
const COUNT_FRAMES: u32 = 60;
/// A projectile is fired again this often while the case's enemy lives.
const SHOT_FRAMES: u32 = 40;
/// Frames a summon gets after it came (its arrival) before it fires.
const SUMMON_READY_FRAMES: u32 = 150;
/// The far case gives an enemy this long, and tries this many others.
const FAR_FRAMES: u32 = 130;
const FAR_TRIES: u32 = 5;
/// Frames the summon gets to appear.
const SUMMON_FRAMES: u32 = 600;
/// Frames after the last case for the second count (once per death).
const AGAIN_FRAMES: u32 = 300;
/// Characters listed at most, and how far.
const SURVEY_MAX: usize = 60;
const SURVEY_M: f32 = 210.0;
/// Enemies are moved this near the player.
const BESIDE_M: f32 = 6.0;
/// The far case's enemy is this far (past the old watch range of 80 m, in
/// the range the game still updates characters).
const FAR_M: (f32, f32) = (85.0, 125.0);
/// A projectile with an attack of its own that the game fires for any
/// owner (found by the stage 38 probe; a row of the game's `Bullet`
/// param).
const BULLET: i32 = 950;
/// Projectiles for other characters come from the NPCs' own behaviours
/// (`BehaviorParam` rows that fire a `Bullet` row with an attack): these
/// places in that list, in turn (the first is the one that killed in the
/// test runs).
const NPC_BULLETS: [usize; 5] = [160, 120, 80, 200, 40];
/// The first spirit summon's trigger effect (the summon manager's map).
const SUMMON_EFFECT: i32 = 200_000;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Survey {
    pub npc_param: i32,
    pub model: String,
    pub team: u8,
    pub chr_type: i32,
    pub dist_m: f32,
    pub hp: i32,
    pub enemy: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Case {
    pub name: &'static str,
    /// `player`, `summon`, `near` (counted, by which rule) or `none`.
    pub expect: &'static str,
    /// What the watch did: as `expect`, `not staged` (no enemy, no summon),
    /// `no death` (the enemy did not die).
    pub got: String,
    pub npc_param: i32,
    pub model: String,
    /// Metres from the player at the death.
    pub dist_m: f32,
    /// The killer as the game names it.
    pub killer: String,
    pub ok: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub finished: bool,
    pub passed: bool,
    pub note: String,
    /// The game's list of loaded characters: how many, the farthest.
    pub listed: usize,
    pub farthest_m: f32,
    pub survey: Vec<Survey>,
    pub cases: Vec<Case>,
    /// Kills that must count, what the watch counted after the cases and
    /// five seconds later (once per death).
    pub expected: u32,
    pub counted: Option<u32>,
    pub counted_later: Option<u32>,
    pub by_rule: ByRule,
    pub cost: Cost,
    pub per_frame_us: f64,
    pub frame_pct: f64,
}

/// The cases in their order: name, what must come of it.
const CASES: [(&str, &str); 9] = [
    ("bullet", "player"),
    ("far", "player"),
    ("enemy-bullet", "none"),
    ("partner", "none"),
    ("fall-near", "near"),
    ("fall-far", "none"),
    ("gone", "near"),
    ("summon", "summon"),
    ("partner-summon", "none"),
];

#[derive(Clone, Copy, PartialEq)]
enum Step {
    /// The enemy is picked and put in place.
    Setup,
    /// It stands; then the death is made.
    Ready(u32),
    /// The death is awaited.
    Dying(u32),
    /// The watch counts.
    Counting(u32),
}

enum Phase {
    Settle,
    Case(usize, Step),
    Again(u32),
    Done,
}

pub struct KillTest {
    phase: Phase,
    frames: u32,
    /// Enemies not used yet, nearest first.
    enemies: Vec<usize>,
    /// The case's enemy, its shooter, the watch's counts before.
    victim: usize,
    /// Its handle (it leaves the game's list at its death, the handle
    /// stays).
    victim_h: Option<FieldInsHandle>,
    shooter: Option<(usize, u8)>,
    /// Who fires at the case's enemy (again while it lives).
    shot_by: Option<FieldInsHandle>,
    /// Shots fired in the case, and the NPCs' projectiles to pick from.
    shots: std::cell::Cell<usize>,
    npc_bullets: Vec<i32>,
    before: (u32, ByRule, u32),
    kills_start: u32,
    /// The summon called (its handle), and frames waited for it.
    summon: Option<FieldInsHandle>,
    summon_asked: Option<u32>,
    summon_tries: u32,
    far_tries: u32,
    report: Report,
    written: bool,
}

#[repr(C, align(16))]
struct RawSpawn([u8; 0x110]);

/// Fires the game's projectile `bullet` for `owner` from `from` at `to`.
fn spawn(owner: FieldInsHandle, target: FieldInsHandle, bullet: i32, from: [f32; 3], to: [f32; 3]) {
    const _: () = assert!(size_of::<BulletSpawnData>() == 0x110);
    let mut raw = RawSpawn([0; 0x110]);
    let b = &mut raw.0;
    let put = |b: &mut [u8; 0x110], at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
    // Owner, behaviour and magic (none), the bullet, goods and dummy
    // polygon (none), the target, then direction and place.
    put(b, 0x0, &key(&owner).to_le_bytes());
    put(b, 0x8, &(-1i32).to_le_bytes());
    put(b, 0xc, &(-1i32).to_le_bytes());
    put(b, 0x14, &bullet.to_le_bytes());
    put(b, 0x18, &(-1i32).to_le_bytes());
    put(b, 0x1c, &(-1i32).to_le_bytes());
    put(b, 0x20, &key(&target).to_le_bytes());
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(0.001);
    for (i, v) in d.iter().enumerate() {
        put(b, 0x70 + i * 4, &(v / n).to_le_bytes());
        put(b, 0x80 + i * 4, &from[i].to_le_bytes());
    }
    put(b, 0x8c, &1.0f32.to_le_bytes());
    let Ok(man) = (unsafe { CSBulletManager::instance_mut() }) else {
        log("kill test: no bullet manager");
        return;
    };
    // SAFETY: the same size and layout as the library's spawn data.
    let data = unsafe { &*(std::ptr::from_ref(&raw).cast::<BulletSpawnData>()) };
    if let Err(e) = man.spawn_bullet(data) {
        log(&format!("kill test: the projectile was not fired ({e})"));
    }
}

/// The projectiles the NPCs' behaviours fire that have an attack, by id.
fn npc_bullets() -> Vec<i32> {
    let Ok(repo) = (unsafe { SoloParamRepository::instance() }) else {
        return Vec::new();
    };
    let mut ids: Vec<i32> = repo
        .rows::<BehaviorParam>()
        .filter(|(_, r)| r.ref_type() == 1)
        .map(|(_, r)| r.ref_id())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.retain(|&id| {
        id > 0
            && repo
                .get::<Bullet>(id as u32)
                .is_some_and(|b| b.atk_id_bullet() > 0 && b.life() != 0.0)
    });
    ids
}

fn place(c: &mut ChrIns, at: [f32; 3]) {
    let ph = &mut c.modules.physics;
    ph.position.0 = at[0];
    ph.position.1 = at[1];
    ph.position.2 = at[2];
    ph.chr_proxy_pos_update_requested = true;
}

fn listed(world: &WorldChrMan, p: usize) -> bool {
    p != 0
        && world
            .chr_inses_by_distance
            .iter()
            .any(|e| e.chr_ins.as_ptr() as usize == p)
}

impl KillTest {
    pub fn from_flag_file(dir: &Path) -> Option<KillTest> {
        dir.join(FLAG).exists().then(|| {
            log("kill test: enemies near the player die after the self-test");
            KillTest {
                phase: Phase::Settle,
                frames: 0,
                enemies: Vec::new(),
                victim: 0,
                victim_h: None,
                shooter: None,
                shot_by: None,
                shots: std::cell::Cell::new(0),
                npc_bullets: Vec::new(),
                before: (0, ByRule::default(), 0),
                kills_start: 0,
                summon: None,
                summon_asked: None,
                summon_tries: 0,
                far_tries: 0,
                report: Report::default(),
                written: false,
            }
        })
    }

    /// Called every frame with the player in the world; `ready` once the
    /// self-test is done.
    pub fn frame(
        &mut self,
        hub: &Hub,
        world: &mut WorldChrMan,
        watch: &KillWatch,
        ready: bool,
        frame: u64,
    ) {
        if !ready || matches!(self.phase, Phase::Done) {
            return;
        }
        let Some(me) = world
            .main_player
            .as_mut()
            .map(|p| std::ptr::from_mut(&mut p.chr_ins))
        else {
            return;
        };
        // SAFETY: the player's own character, on the frame thread.
        let me = unsafe { &mut *me };
        // Enemies beside the player must not end the run.
        me.debug_flags.set_disabled_hit(true);
        self.frames += 1;
        match self.phase {
            Phase::Settle if self.frames >= SETTLE_FRAMES => {
                self.survey(world, me);
                self.npc_bullets = npc_bullets();
                self.kills_start = watch.kills;
                self.phase = Phase::Case(0, Step::Setup);
            }
            Phase::Settle => {}
            Phase::Case(i, step) => {
                let next = self.case(i, step, world, me, watch);
                self.phase = match next {
                    Some(step) => Phase::Case(i, step),
                    None if i + 1 < CASES.len() => Phase::Case(i + 1, Step::Setup),
                    None => {
                        self.report.counted = Some(watch.kills - self.kills_start);
                        Phase::Again(0)
                    }
                };
            }
            Phase::Again(n) if n >= AGAIN_FRAMES => {
                self.report.counted_later = Some(watch.kills - self.kills_start);
                let r = &self.report;
                self.report.passed = r.cases.iter().all(|c| c.ok)
                    && r.counted == Some(r.expected)
                    && r.counted_later == Some(r.expected);
                self.finish(watch);
                self.phase = Phase::Done;
            }
            Phase::Again(n) => self.phase = Phase::Again(n + 1),
            Phase::Done => {}
        }
        if frame.is_multiple_of(30) || (matches!(self.phase, Phase::Done) && !self.written) {
            let json = serde_json::to_string_pretty(&self.report).unwrap_or_default();
            hub.set_report("killtest", json.clone());
            if matches!(self.phase, Phase::Done) && !self.written {
                self.written = true;
                if let Some(dir) = crate::game::dll_dir() {
                    let _ = std::fs::write(dir.join("wayfarers_codex_killtest.json"), json);
                }
            }
        }
    }

    /// One frame of case `i`; `None` when it is over.
    fn case(
        &mut self,
        i: usize,
        step: Step,
        world: &mut WorldChrMan,
        me: &mut ChrIns,
        watch: &KillWatch,
    ) -> Option<Step> {
        let (name, expect) = CASES[i];
        let at = {
            let p = me.modules.physics.position;
            [p.0, p.1, p.2]
        };
        match step {
            Step::Setup => {
                // The summon cases wait for the summon first.
                if name.ends_with("summon") && !self.await_summon(world) {
                    return Some(Step::Setup);
                }
                if name.ends_with("summon") && self.summon_chr(world).is_none() {
                    self.skip(name, expect, "not staged (no spirit summon came)");
                    return None;
                }
                let pick = match name {
                    "far" => self.take(world, me, FAR_M.0, FAR_M.1),
                    "fall-far" => self.take(world, me, 20.0, 60.0),
                    _ => self.take(world, me, 0.0, 80.0),
                };
                let Some(v) = pick else {
                    self.skip(name, expect, "not staged (no enemy left for it)");
                    return None;
                };
                self.victim = v;
                self.shooter = None;
                // SAFETY: a character in the game's list this frame.
                let c = unsafe { &mut *(v as *mut ChrIns) };
                if !matches!(name, "far" | "fall-far") {
                    place(c, [at[0] + BESIDE_M, at[1], at[2]]);
                }
                if name == "enemy-bullet" {
                    // The shooter: an enemy on the players' team for the
                    // moment, so its projectile hits enemies.
                    if let Some(s) = self.take(world, me, 0.0, 80.0) {
                        // SAFETY: as above.
                        let sc = unsafe { &mut *(s as *mut ChrIns) };
                        self.shooter = Some((s, sc.team_type));
                        place(sc, [at[0], at[1], at[2] + BESIDE_M]);
                    } else {
                        self.skip(name, expect, "not staged (no enemy to shoot)");
                        return None;
                    }
                }
                Some(Step::Ready(0))
            }
            Step::Ready(n) if n < READY_FRAMES => Some(Step::Ready(n + 1)),
            Step::Ready(_) => {
                if !listed(world, self.victim) {
                    self.skip(name, expect, "not staged (the enemy left the game's list)");
                    return None;
                }
                self.before = (watch.kills, watch.by_rule, watch.not_counted);
                // SAFETY: a character in the game's list this frame.
                let c = unsafe { &mut *(self.victim as *mut ChrIns) };
                self.victim_h = Some(c.field_ins_handle);
                let mine = me.field_ins_handle;
                let buddy_set = world.summon_buddy_chr_set.index as u32;
                self.shot_by = None;
                self.shots.set(0);
                match name {
                    "bullet" | "far" => {
                        c.modules.data.hp = 1;
                        self.shot_by = Some(mine);
                    }
                    "enemy-bullet" => {
                        c.modules.data.hp = 1;
                        self.shot_by =
                            self.shooter
                                .filter(|(s, _)| listed(world, *s))
                                .map(|(s, _)| {
                                    // SAFETY: a character in the game's list
                                    // this frame. On the players' team from
                                    // now, so its projectile hits enemies.
                                    let sc = unsafe { &mut *(s as *mut ChrIns) };
                                    sc.team_type = 1;
                                    sc.field_ins_handle
                                });
                    }
                    "summon" | "partner-summon" => {
                        c.modules.data.hp = 1;
                        if name == "partner-summon" {
                            self.mark_remote(world, true);
                        }
                        self.shot_by = self.summon;
                    }
                    "partner" => {
                        // Another player's handle (the players' set, the
                        // second place).
                        c.last_hit_by = FieldInsHandle {
                            selector: FieldInsSelector::from_parts(
                                FieldInsType::Chr,
                                mine.selector.container(),
                                1,
                            ),
                            block_id: mine.block_id,
                        };
                        c.modules.data.hp = 0;
                    }
                    "gone" => {
                        // A summon the game no longer has (an empty place
                        // of the summons' set).
                        c.last_hit_by = FieldInsHandle {
                            selector: FieldInsSelector::from_parts(FieldInsType::Chr, buddy_set, 7),
                            block_id: mine.block_id,
                        };
                        c.modules.data.hp = 0;
                    }
                    // No killer at all.
                    _ => c.modules.data.hp = 0,
                }
                self.fire(world, at);
                Some(Step::Dying(0))
            }
            Step::Dying(n) => {
                let dead = self
                    .victim_h
                    .and_then(|h| world.chr_ins_by_handle(&h))
                    .is_none_or(|c| c.modules.data.hp <= 0);
                if dead || !listed(world, self.victim) {
                    Some(Step::Counting(0))
                } else if name == "far" && n >= FAR_FRAMES && self.far_tries < FAR_TRIES {
                    // Not every enemy that far can be hit (asleep, in the
                    // air): another one.
                    self.far_tries += 1;
                    self.shot_by = None;
                    log("kill test: case far: that enemy did not die, another one");
                    Some(Step::Setup)
                } else if n >= DEATH_FRAMES {
                    self.shot_by = None;
                    self.close(name, expect, world, me, watch, false);
                    None
                } else {
                    // Again while it lives (it may have moved).
                    if (n + 1).is_multiple_of(SHOT_FRAMES) {
                        self.fire(world, at);
                    }
                    Some(Step::Dying(n + 1))
                }
            }
            Step::Counting(n) if n < COUNT_FRAMES => Some(Step::Counting(n + 1)),
            Step::Counting(_) => {
                self.close(name, expect, world, me, watch, true);
                None
            }
        }
    }

    /// The case's shooter fires at its enemy: the player's projectile from
    /// beside the enemy (so the distance does not matter); another
    /// character's from that character, both put beside the player first,
    /// six metres apart (enemies wander, a summon follows the player).
    fn fire(&self, world: &mut WorldChrMan, at: [f32; 3]) {
        let (Some(owner), Some(target)) = (self.shot_by, self.victim_h) else {
            return;
        };
        let mine = world
            .main_player
            .as_ref()
            .is_some_and(|p| p.chr_ins.field_ins_handle == owner);
        if !mine {
            let stand = [at[0], at[1], at[2] + BESIDE_M];
            match world.chr_ins_by_handle_mut(&owner) {
                Some(o) => place(o, stand),
                None => return,
            }
            let Some(c) = world.chr_ins_by_handle_mut(&target) else {
                return;
            };
            place(c, [stand[0] + BESIDE_M, stand[1], stand[2]]);
            let n = self.shots.get();
            self.shots.set(n + 1);
            let bullet = self
                .npc_bullets
                .get(NPC_BULLETS[n % NPC_BULLETS.len()])
                .copied()
                .unwrap_or(BULLET);
            log(&format!(
                "kill test: shot {} with projectile {bullet}",
                n + 1
            ));
            spawn(
                owner,
                target,
                bullet,
                [stand[0] + 0.8, stand[1] + 1.2, stand[2]],
                [stand[0] + BESIDE_M, stand[1] + 1.0, stand[2]],
            );
            return;
        }
        let Some(c) = world.chr_ins_by_handle(&target) else {
            return;
        };
        let cp = c.modules.physics.position;
        spawn(
            owner,
            target,
            BULLET,
            [cp.0 + 2.0, cp.1 + 1.2, cp.2],
            [cp.0, cp.1 + 1.0, cp.2],
        );
    }

    /// The case is over: what the watch did, the things changed are put
    /// back.
    fn close(
        &mut self,
        name: &'static str,
        expect: &'static str,
        world: &mut WorldChrMan,
        me: &ChrIns,
        watch: &KillWatch,
        died: bool,
    ) {
        if let Some((s, team)) = self.shooter.take()
            && listed(world, s)
        {
            // SAFETY: a character in the game's list this frame.
            unsafe { &mut *(s as *mut ChrIns) }.team_type = team;
        }
        if name == "partner-summon" {
            self.mark_remote(world, false);
        }
        self.shot_by = None;
        let (kills, by, not) = self.before;
        let now = watch.by_rule;
        let got = if !died {
            "no death".to_string()
        } else if watch.kills == kills {
            if watch.not_counted > not {
                "none".to_string()
            } else {
                "not seen".to_string()
            }
        } else if now.summon > by.summon {
            "summon".to_string()
        } else if now.near > by.near {
            "near".to_string()
        } else {
            "player".to_string()
        };
        let victim = self.victim_h.and_then(|h| world.chr_ins_by_handle(&h));
        let (npc_param, model, dist_m, killer) = victim.map_or_else(
            || (0, String::new(), 0.0, "unknown".to_string()),
            |c| {
                (
                    c.npc_param_id,
                    format!("c{:04}", c.character_id),
                    (distance(me, c) * 10.0).round() / 10.0,
                    handle_text(world, &c.last_hit_by),
                )
            },
        );
        let ok = got == expect;
        if expect != "none" {
            self.report.expected += 1;
        }
        log(&format!(
            "kill test: case {name}: expected {expect}, got {got} (NpcParam {npc_param}, {model}, \
             {dist_m} m, killed by {killer})"
        ));
        self.report.cases.push(Case {
            name,
            expect,
            got,
            npc_param,
            model,
            dist_m,
            killer,
            ok,
        });
        self.victim = 0;
        self.victim_h = None;
    }

    fn skip(&mut self, name: &'static str, expect: &'static str, why: &str) {
        log(&format!("kill test: case {name}: {why}"));
        self.report.cases.push(Case {
            name,
            expect,
            got: why.to_string(),
            ..Default::default()
        });
    }

    /// The nearest unused enemy alive between `min` and `max` metres.
    fn take(&mut self, world: &WorldChrMan, me: &ChrIns, min: f32, max: f32) -> Option<usize> {
        let i = self.enemies.iter().position(|&p| {
            listed(world, p) && {
                // SAFETY: a character in the game's list this frame.
                let c = unsafe { &*(p as *const ChrIns) };
                let d = distance(me, c);
                c.modules.data.hp > 0 && d >= min && d <= max
            }
        })?;
        Some(self.enemies.remove(i))
    }

    /// Asks the game's summon manager for a spirit summon (again when the
    /// last one is gone: away from a summoning stone the game sends it
    /// off after some seconds); true when one is there and ready, or the
    /// wait is over.
    fn await_summon(&mut self, world: &mut WorldChrMan) -> bool {
        let Some(asked) = self.summon_asked else {
            world.summon_buddy_manager.request_summon_speffect_id = SUMMON_EFFECT;
            self.summon_asked = Some(self.frames);
            self.summon = None;
            return false;
        };
        let waited = self.frames - asked;
        if self.summon.is_none() {
            let found = world
                .summon_buddy_manager
                .groups
                .iter()
                .flat_map(|o| o.second.iter())
                // SAFETY: a group's character is in the summons' set.
                .map(|g| unsafe { g.chr_ins.as_ref() }.field_ins_handle)
                .next();
            if let Some(h) = found {
                self.summon = Some(h);
                log(&format!(
                    "kill test: a spirit summon came after {waited} frames ({})",
                    handle_text(world, &h)
                ));
            }
        }
        match self.summon_chr(world) {
            Some(_) if waited >= SUMMON_READY_FRAMES => true,
            Some(_) => false,
            // Gone again (or never came): once more, then give up.
            None if waited >= SUMMON_FRAMES => {
                if self.summon.is_some() && self.summon_tries < 2 {
                    self.summon_tries += 1;
                    self.summon_asked = None;
                    false
                } else {
                    true
                }
            }
            None => false,
        }
    }

    fn summon_chr<'a>(&self, world: &'a WorldChrMan) -> Option<&'a ChrIns> {
        let h = self.summon?;
        world
            .chr_ins_by_handle(&h)
            .filter(|c| c.field_ins_handle == h && c.modules.data.hp > 0)
    }

    /// Marks the summon as called by a co-op partner (or not).
    fn mark_remote(&self, world: &mut WorldChrMan, remote: bool) {
        let Some(ptr) = self.summon_chr(world).map(std::ptr::from_ref) else {
            return;
        };
        for o in world.summon_buddy_manager.groups.iter_mut() {
            for g in o.second.iter_mut() {
                if std::ptr::eq(g.chr_ins.as_ptr(), ptr) {
                    g.is_remote = remote;
                }
            }
        }
    }

    fn finish(&mut self, watch: &KillWatch) {
        self.report.finished = true;
        self.report.by_rule = watch.by_rule;
        self.report.cost = watch.cost;
        self.report.per_frame_us = watch.cost.per_frame_us();
        self.report.frame_pct = watch.cost.frame_pct();
        log(&format!(
            "kill test finished: passed={}, counted {:?} then {:?} of {}, cases {}, the watch \
             {:.2} µs a frame ({:.4} %), longest look {} µs",
            self.report.passed,
            self.report.counted,
            self.report.counted_later,
            self.report.expected,
            self.report
                .cases
                .iter()
                .map(|c| format!("{} {}", c.name, if c.ok { "ok" } else { "WRONG" }))
                .collect::<Vec<_>>()
                .join(", "),
            self.report.per_frame_us,
            self.report.frame_pct,
            self.report.cost.max_us,
        ));
    }

    /// The characters around, and the enemies for the cases.
    fn survey(&mut self, world: &WorldChrMan, me: &ChrIns) {
        let buddies = world.summon_buddy_chr_set.index;
        let mut enemies: Vec<(f32, usize)> = Vec::new();
        let mut all: Vec<(f32, Survey)> = Vec::new();
        for e in world.chr_inses_by_distance.iter() {
            // SAFETY: the game's list of its loaded characters.
            let c: &ChrIns = unsafe { e.chr_ins.as_ref() };
            if c.field_ins_handle == me.field_ins_handle {
                continue;
            }
            let d = distance(me, c);
            self.report.listed += 1;
            self.report.farthest_m = self.report.farthest_m.max(d.round());
            if d > SURVEY_M {
                continue;
            }
            let own = c.field_ins_handle.selector.container() as i32 == buddies;
            let enemy = is_enemy(c.team_type, chr_type(c), own);
            all.push((
                d,
                Survey {
                    npc_param: c.npc_param_id,
                    model: format!("c{:04}", c.character_id),
                    team: c.team_type,
                    chr_type: chr_type(c),
                    dist_m: (d * 10.0).round() / 10.0,
                    hp: c.modules.data.hp,
                    enemy,
                },
            ));
            // Not the strong ones (team 7: bosses and their kind).
            if enemy && c.modules.data.hp > 0 && c.team_type != 7 {
                enemies.push((d, e.chr_ins.as_ptr() as usize));
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.report.survey = all.into_iter().take(SURVEY_MAX).map(|a| a.1).collect();
        enemies.sort_by(|a, b| a.0.total_cmp(&b.0));
        log(&format!(
            "kill test: the game's list has {} characters, the farthest {} m; {} enemies alive: {}",
            self.report.listed,
            self.report.farthest_m,
            enemies.len(),
            self.report
                .survey
                .iter()
                .take(20)
                .map(|s| format!(
                    "{} {} team {} type {} {:.0} m{}",
                    s.npc_param,
                    s.model,
                    s.team,
                    s.chr_type,
                    s.dist_m,
                    if s.enemy { "" } else { " (no enemy)" }
                ))
                .collect::<Vec<_>>()
                .join("; ")
        ));
        self.enemies = enemies.into_iter().map(|e| e.1).collect();
    }
}
