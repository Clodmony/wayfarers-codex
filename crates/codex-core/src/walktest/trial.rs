//! Optional hidden WALK controller trial. One setup placement, then only
//! movement keys. A placement, a loaded frame, or a controller blocked
//! without moving is never counted as a successful crossing.
use super::*;
use std::collections::HashMap;

/// A leg that ends this far below its start is walked off an edge.
const STEP_OFF_M: f32 = 0.6;
/// Frames after which a start without ground is set up once more: a far
/// object can load after the placement, and the character falls through.
const LATE_GROUND: usize = 90;
/// How far behind the aim a jump may land and still walk back to it.
const JUMP_PAST_M: f32 = 2.5;

#[derive(Default, Debug)]
pub struct Trials {
    routes: HashMap<String, (Vec<Leg>, bool)>,
    independent: std::collections::HashSet<String>,
    /// Cases that sprint (`sprint`), and that turn the character and the
    /// camera this many degrees from north first (`face=D`).
    sprint: std::collections::HashSet<String>,
    face: HashMap<String, f32>,
    active: Option<Run>,
    require_guard: bool,
    guarded: bool,
}

#[derive(Debug)]
struct Run {
    trial: Trial,
    hp: i32,
    started: u64,
    best: f32,
    stalled: usize,
    rest: usize,
    driving: bool,
    /// The start was set up a second time.
    again: bool,
    taps: Option<usize>,
    braking: bool,
    airborne: usize,
    jump_start: Option<(usize, f32)>,
    jump_seen: bool,
    /// Keep the direction pressed in the air, as a player does.
    hold: bool,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Leg {
    from: Point,
    to: Point,
    jump_at: Option<f32>,
}

fn route<'a>(tokens: impl Iterator<Item = &'a str>) -> Option<Vec<Leg>> {
    let mut steps: Vec<Leg> = vec![];
    for tok in tokens {
        if let Some(text) = tok.strip_prefix("trial=") {
            if !steps.is_empty() {
                return None;
            }
            let [from, to] = parse(text)?;
            steps.push(Leg {
                from,
                to,
                jump_at: None,
            });
        } else if let Some(text) = tok.strip_prefix("then=") {
            if steps.len() >= 8 {
                return None;
            }
            let [x, y, z] = steps.last()?.to;
            let [from, to] = parse(&format!("{x},{y},{z},{text}"))?;
            steps.push(Leg {
                from,
                to,
                jump_at: None,
            });
        } else if let Some(text) = tok.strip_prefix("jump=") {
            let leg = steps.last_mut()?;
            let t = text.parse::<f32>().ok()?;
            if leg.jump_at.is_some() || !(0.0..dist2(&leg.from, &leg.to) - 0.55).contains(&t) {
                return None;
            }
            leg.jump_at = Some(t);
        }
    }
    (!steps.is_empty()).then_some(steps)
}

#[derive(Clone, Debug, Serialize)]
pub struct Trial {
    from: Point,
    to: Point,
    legs: Vec<Leg>,
    /// Indices of the frames that reached the intermediate points.
    checkpoints: Vec<usize>,
    pub outcome: &'static str,
    protected: bool,
    max_hp: i32,
    hp_lost: i32,
    /// With the no-death clamp the last hit is only a lower bound.
    clamped: bool,
    samples: Vec<Sample>,
}

#[derive(Clone, Debug, Serialize)]
struct Sample {
    at: Point,
    ms: u64,
    block: String,
    frame: String,
    hp: i32,
    keys: [i8; 2],
    camera: Option<[f32; 2]>,
    jump: bool,
    contacts: Contacts,
}

fn steer(aim: [f32; 2], forward: [f32; 2]) -> [i8; 2] {
    let [x, y] = aim;
    let [e, n] = forward;
    let edge = x.hypot(y) * (std::f32::consts::PI / 8.).sin();
    let axis = |v: f32| if v.abs() > edge { v.signum() as i8 } else { 0 };
    [axis(x * e - y * n), axis(x * n + y * e)]
}

// Retry with the same two anchors, reach and landing checks. Aim at
// a point one metre ahead on the segment to correct lateral drift
// before takeoff. Tap the movement keys on short approaches to avoid
// carrying a full run past the landing. Never override game velocity.
fn aligned([dx, dy]: [f32; 2], [x, y]: [f32; 2], along: f32, frame: usize, f: [f32; 2]) -> [i8; 2] {
    let run = dx.hypot(dy);
    if run < 7. && frame % 6 >= 3 {
        return [0, 0];
    }
    let k = ((along + 1.) / run).min(1.);
    steer([dx * k - x, dy * k - y], f)
}

fn parse(text: &str) -> Option<[Point; 2]> {
    let [x, y, z, a, b, c]: [f32; 6] = text
        .split(',')
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()?;
    let start = [x, y, z];
    let end = [a, b, c];
    (start.iter().chain(&end).all(|v| v.is_finite())
        && (0.3..=17.).contains(&dist2(&start, &end))
        && (-4.0..crate::fall::KILLS_FROM_M).contains(&(z - c)))
    .then_some([start, end])
}

fn needs_guard(legs: &[Leg]) -> bool {
    legs.len() != 1
        || legs[0].jump_at.is_some()
        || !(2.0..=16.).contains(&dist2(&legs[0].from, &legs[0].to))
        || legs[0].from[2] - legs[0].to[2] >= crate::fall::HURTS_FROM_M
}

impl Run {
    fn late_ground(&self) -> bool {
        !self.driving && !self.again && self.rest == 0 && self.trial.samples.len() == LATE_GROUND
    }

    fn frame(&mut self, s: &mut Sample, camera: Option<[f32; 2]>) -> Option<&'static str> {
        s.camera = camera;
        self.trial.hp_lost = self.trial.hp_lost.max(self.hp.saturating_sub(s.hp));
        let t = &mut self.trial;
        let leg = t.legs[t.checkpoints.len()];
        if s.hp < self.hp {
            if !t.protected {
                return Some("interrupted");
            }
            if s.hp <= 1 {
                t.clamped = true;
                return Some("possible lethal damage");
            }
            if !self.driving {
                return Some("damage before movement");
            }
        }
        if s.ms.saturating_sub(self.started) > 45000 || t.samples.len() >= 1500 {
            return Some("timeout");
        }
        let contacts = &s.contacts;
        if !contacts.state.known || contacts.mounted {
            return Some("unknown state or mounted");
        }
        if let Some(prev) = t.samples.last() {
            if prev.contacts.frame_number + 1 != contacts.frame_number
                || prev.frame != s.frame
                || prev.contacts.state != contacts.state
            {
                return Some("changed frame or world");
            }
            let limit = if leg.from[2] - leg.to[2] >= 3. {
                2.5
            } else {
                1.
            };
            if dist2(&prev.at, &s.at) > 1. || (prev.at[2] - s.at[2]).abs() > limit {
                return Some("displaced");
            }
        }
        let grounded = contacts.controller.as_ref().is_some_and(|c| {
            c.standing
                && c.touching
                && c.grounded
                && !c.falling
                && !c.sliding_surface
                && c.normal[2] > 0.
        });
        // On a lip the centre ray can already see the lower floor
        // while the controller is still standing on the upper one.
        // Require independent support for setup and landing, but use
        // the controller's own airborne state to release the keys.
        let supported = grounded && contacts.heights[0].is_some_and(|h| (h - s.at[2]).abs() < 0.22);
        let left = dist2(&s.at, &leg.to);
        if !self.driving {
            if t.samples.len() > 180 {
                return Some("no stable start");
            }
            // A sloping beam meets the feet beside the centre ray.
            let stands = grounded
                && contacts
                    .heights
                    .iter()
                    .flatten()
                    .any(|h| (h - s.at[2]).abs() < 0.22);
            if stands && dist2(&s.at, &leg.from) < 0.35 && (s.at[2] - leg.from[2]).abs() < 0.5 {
                self.rest += 1;
            } else {
                self.rest = 0;
            }
            if self.rest < 30 {
                return None;
            }
            self.driving = true;
            self.rest = 0;
        }
        if !grounded {
            if self.jump_start.is_some_and(|(_, h)| s.at[2] - h > 0.25) {
                self.jump_seen = true;
            }
            // Let the game's own fall finish. No position writes and
            // no active input in the air. Record a bad landing separately.
            self.airborne += 1;
            if (leg.from[2] - leg.to[2] >= STEP_OFF_M || self.jump_start.is_some())
                && !self.braking
                && self.airborne <= 120
                && s.at[2] >= leg.from[2].min(leg.to[2]) - 1.
            {
                if self.hold && left > 1. {
                    s.keys = t.samples.last().map_or([0, 0], |p| p.keys);
                }
                return None;
            }
            return Some("lost support");
        }
        self.airborne = 0;
        let run = dist2(&leg.from, &leg.to);
        let dx = leg.to[0] - leg.from[0];
        let dy = leg.to[1] - leg.from[1];
        let x = s.at[0] - leg.from[0];
        let y = s.at[1] - leg.from[1];
        let along = (x * dx + y * dy) / run;
        // A jump carries 4 m at a run: one that lands further on walks back.
        let past = if self.jump_start.is_some() {
            JUMP_PAST_M
        } else {
            1.2
        };
        if (x * dy - y * dx).abs() > run * 1.2 || along < -1. || along > run + past {
            return Some("off course");
        }
        // Nearly vertical scan candidates can start inside the horizontal
        // arrival radius. Require actual movement to the lower floor.
        let near_vertical = run < 0.9 && leg.from[2] - leg.to[2] >= 3.;
        if left < 0.55 && !(near_vertical && s.at[2] > leg.to[2] + 1.) {
            if (s.at[2] - leg.to[2]).abs() >= 1. {
                return Some("wrong floor");
            }
            if leg.jump_at.is_some() && !self.jump_seen {
                return Some("jump unconfirmed");
            }
            if t.checkpoints.len() + 1 < t.legs.len() {
                if !supported || (s.at[2] - leg.to[2]).abs() >= 0.5 {
                    return Some("unsupported checkpoint");
                }
                t.checkpoints.push(t.samples.len());
                self.best = f32::INFINITY;
                self.stalled = 0;
                self.jump_seen = false;
                self.jump_start = None;
                return None;
            }
            self.braking = true;
        }
        if self.braking {
            self.rest += 1;
            if self.rest < 30 {
                return None;
            }
            let still = t
                .samples
                .iter()
                .rev()
                .take(10)
                .all(|p| dist2(&s.at, &p.at) < 0.1 && (s.at[2] - p.at[2]).abs() < 0.1);
            return Some(
                if supported
                    && still
                    && left < 0.8
                    && along >= run - 0.55
                    && (s.at[2] - leg.to[2]).abs() < 0.5
                {
                    "crossed"
                } else {
                    "missed landing"
                },
            );
        }
        if left + 0.10 < self.best {
            self.best = left;
            self.stalled = 0;
        }
        self.stalled += 1;
        if self.stalled > 75 {
            return Some(if run - self.best > 0.5 {
                "stopped short"
            } else {
                "no movement"
            });
        }
        let Some(f) = camera.filter(|f| (0.98..=1.02).contains(&f[0].hypot(f[1]))) else {
            return Some("missing camera");
        };
        s.keys = if let Some(frame) = &mut self.taps {
            let keys = aligned([dx, dy], [x, y], along, *frame, f);
            *frame += 1;
            keys
        } else {
            steer([dx - x, dy - y], f)
        };
        if let Some(distance) = leg.jump_at {
            if along >= distance && self.jump_start.is_none() {
                self.jump_start = Some((t.samples.len(), s.at[2]));
            }
            if let Some((start, _)) = self.jump_start {
                let elapsed = t.samples.len() - start;
                s.jump = elapsed < 3;
                if elapsed > 36 && !self.jump_seen {
                    return Some("jump unconfirmed");
                }
            }
        }
        None
    }
}

impl WalkTest {
    pub(super) fn independent_trial(&self, label: &str) -> bool {
        self.trials.require_guard && self.trials.guarded && self.trials.independent.contains(label)
    }

    pub fn require_trial_guard(&mut self) {
        self.trials.require_guard = true;
    }
    pub fn note_trial_guard(&mut self, active: bool) {
        self.trials.guarded = active;
    }
    /// Refill only between attempts, never after setup or during a fall.
    pub fn prepare_trial(&self) -> bool {
        self.trials.require_guard
            && self.trials.guarded
            && self.trials.active.is_none()
            && matches!(
                self.phase,
                Phase::Point {
                    i: 0,
                    frames: 0,
                    ..
                }
            )
            && self
                .report
                .cases
                .last()
                .is_some_and(|c| self.trials.routes.contains_key(&c.label))
    }

    pub fn with_trials(mut self, text: &str) -> Self {
        for line in text.lines() {
            let mut tokens = line.split_whitespace();
            if let Some(label) = tokens.next()
                && let Some(pair) = route(tokens)
            {
                if line.split_whitespace().any(|t| t == "drive=only") {
                    self.trials.independent.insert(label.to_owned());
                }
                if line.split_whitespace().any(|t| t == "sprint") {
                    self.trials.sprint.insert(label.to_owned());
                }
                if let Some(d) = line
                    .split_whitespace()
                    .find_map(|t| t.strip_prefix("face=")?.parse::<f32>().ok())
                    .filter(|d| d.is_finite())
                {
                    self.trials.face.insert(label.to_owned(), d.to_radians());
                }
                self.trials.routes.insert(
                    label.to_owned(),
                    (pair, line.split_whitespace().any(|t| t == "steer=align")),
                );
            }
        }
        self
    }

    pub fn end_trial(&mut self, reason: &'static str) {
        if let Some(mut r) = self.trials.active.take() {
            r.trial.outcome = reason;
            self.report.cases.last_mut().unwrap().trial = Some(r.trial);
            self.next();
            self.sync();
        }
    }

    pub fn trial_jump(&self) -> bool {
        self.trials
            .active
            .as_ref()
            .and_then(|r| r.trial.samples.last())
            .is_some_and(|s| s.jump)
    }

    /// Hold the sprint key: while the trial moves, and in its jump.
    pub fn trial_sprint(&self) -> bool {
        self.report
            .cases
            .last()
            .is_some_and(|c| self.trials.sprint.contains(&c.label))
            && self.trials.active.as_ref().is_some_and(|r| {
                r.driving
                    && !r.braking
                    && r.trial
                        .samples
                        .last()
                        .is_some_and(|s| s.jump || s.keys != [0, 0])
            })
    }

    /// Where this case's character looks at its start, clockwise from north.
    pub fn trial_face(&self) -> Option<f32> {
        let case = self.report.cases.last()?;
        self.trials.face.get(&case.label).copied()
    }

    pub fn trial_step(
        &mut self,
        p: &Position,
        sample: impl FnOnce() -> Contacts,
        camera: impl FnOnce() -> Option<[f32; 2]>,
    ) -> Option<(Action, [i8; 2])> {
        if !matches!(
            self.phase,
            Phase::Point {
                i: 0,
                frames: 0,
                ..
            }
        ) {
            return None;
        }
        let case = self.report.cases.last()?;
        let (legs, align) = self.trials.routes.get(&case.label)?;
        let from = legs.first()?.from;
        let to = legs.last()?.to;
        let (hp, max_hp) = self.hp?;
        let idle = (Action::Nothing, [0, 0]);
        let valid = p.status == Status::Tracking && !p.settling && !p.frame_uncertain;
        if self.trials.active.is_none() {
            self.trials.active = Some(Run {
                trial: Trial {
                    from,
                    to,
                    legs: legs.clone(),
                    checkpoints: vec![],
                    outcome: "pending",
                    protected: self.trials.require_guard && self.trials.guarded,
                    hp_lost: 0,
                    max_hp,
                    clamped: false,
                    samples: vec![],
                },
                hp,
                started: p.unix_ms,
                best: f32::INFINITY,
                stalled: 0,
                rest: 0,
                taps: align.then_some(0),
                driving: false,
                again: false,
                braking: false,
                airborne: 0,
                jump_start: None,
                jump_seen: false,
                hold: self.trials.sprint.contains(&case.label),
            });
            if hp <= 1 || max_hp <= 1 {
                self.end_trial("no live character");
                return Some(idle);
            }
            if needs_guard(legs) && !self.trials.require_guard {
                self.end_trial("guard required for this trial");
                return Some(idle);
            }
            if self.trials.require_guard && !self.trials.guarded {
                self.end_trial("protection unavailable");
                return Some(idle);
            }
            if let Some(g) = p.global.filter(|_| valid) {
                let t = global_of(&from);
                return Some((
                    Action::MoveBy([t[0] - g.x, t[1] + LIFT_M - g.y, t[2] - g.z]),
                    [0, 0],
                ));
            }
        }
        if self.trials.require_guard && !self.trials.guarded {
            self.end_trial("protection lost");
            return Some(idle);
        }
        let Some(at) = here(p, case.map?).filter(|a| valid && a.iter().all(|v| v.is_finite()))
        else {
            self.end_trial("unloaded");
            return Some(idle);
        };
        let mut s = Sample {
            at,
            ms: p.unix_ms,
            block: p.block.clone(),
            frame: p.frame.clone(),
            hp,
            keys: [0, 0],
            camera: None,
            jump: false,
            contacts: sample(),
        };
        let run = self.trials.active.as_mut().unwrap();
        let end = run.frame(&mut s, camera());
        let keys = s.keys;
        run.trial.samples.push(s);
        if end.is_none()
            && run.late_ground()
            && let Some(g) = p.global
        {
            run.again = true;
            run.trial.samples.clear();
            let t = global_of(&run.trial.from);
            return Some((
                Action::MoveBy([t[0] - g.x, t[1] + LIFT_M - g.y, t[2] - g.z]),
                [0, 0],
            ));
        }
        if let Some(reason) = end {
            self.end_trial(reason);
        }
        Some((Action::Nothing, keys))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alignment_corrects_drift_and_only_taps_on_short_walks() {
        let f = [1., 0.];
        assert_eq!(aligned([5., 0.], [0., 0.], 0., 0, f), [1, 0]);
        assert_eq!(aligned([5., 0.], [0., 0.], 0., 3, f), [0, 0]);
        assert_eq!(aligned([9., 0.], [2., 0.8], 2., 3, f), [1, -1]);
        assert_eq!(aligned([9., 0.], [9.7, 0.], 9.7, 4, f), [-1, 0]);
    }
    #[test]
    fn map_y_is_south_and_keys_follow_the_camera() {
        assert_eq!(steer([0., -2.], [0., 1.]), [1, 0]);
        assert_eq!(steer([2., 0.], [0., 1.]), [0, 1]);
        assert_eq!(steer([2., 2.], [1., 0.]), [1, 1]);
        assert_eq!(steer([-2., 0.], [1., 0.]), [-1, 0]);
        assert_eq!(steer([0., -2.], [1., 0.]), [0, -1]);
    }
    fn standing(trial: &str, at: Point) -> (Run, Sample) {
        let legs = route(trial.split_whitespace()).unwrap();
        let run = Run {
            trial: Trial {
                from: legs[0].from,
                to: legs.last().unwrap().to,
                legs,
                checkpoints: vec![],
                outcome: "pending",
                protected: false,
                hp_lost: 0,
                max_hp: 100,
                clamped: false,
                samples: vec![],
            },
            taps: None,
            hp: 100,
            started: 0,
            best: f32::INFINITY,
            stalled: 0,
            rest: 0,
            driving: false,
            again: false,
            braking: false,
            airborne: 0,
            jump_start: None,
            jump_seen: false,
            hold: false,
        };
        let s = Sample {
            at,
            ms: 1,
            block: String::new(),
            frame: String::new(),
            hp: 100,
            keys: [0, 0],
            camera: None,
            jump: false,
            contacts: Contacts {
                state: crate::ways::WorldState::observed(),
                controller: Some(Controller {
                    standing: true,
                    touching: true,
                    grounded: true,
                    normal: [0., 0., 1.],
                    ..Default::default()
                }),
                heights: [Some(5.); 5],
                ..Default::default()
            },
        };
        (run, s)
    }
    #[test]
    fn a_start_without_ground_is_set_up_once_more() {
        let (mut run, s) = standing("trial=0,0,10,4,0,5", [0., 0., 7.]);
        for _ in 0..LATE_GROUND {
            assert!(!run.late_ground());
            run.trial.samples.push(s.clone());
        }
        assert!(run.late_ground());
        run.rest = 1;
        assert!(!run.late_ground());
        run.rest = 0;
        run.again = true;
        assert!(!run.late_ground());
    }
    #[test]
    fn a_beam_beside_the_centre_ray_is_a_start_and_a_metre_down_is_no_lost_support() {
        let camera = Some([1., 0.]);
        let (mut run, mut s) = standing("trial=0,0,10,4,0,9", [0., 0., 10.]);
        s.contacts.heights = [Some(9.7), Some(10.05), None, None, None];
        for _ in 0..30 {
            assert_eq!(run.frame(&mut s, camera), None);
        }
        assert!(run.driving);
        s.at = [1., 0., 9.6];
        s.contacts.controller.as_mut().unwrap().falling = true;
        assert_eq!(run.frame(&mut s, camera), None);
        // On level ground, or below the landing, it still is.
        s.at[2] = 7.9;
        assert_eq!(run.frame(&mut s, camera), Some("lost support"));
        let (mut run, mut s) = standing("trial=0,0,10,4,0,9.7", [0., 0., 10.]);
        s.contacts.heights = [Some(10.); 5];
        for _ in 0..30 {
            assert_eq!(run.frame(&mut s, camera), None);
        }
        s.at = [1., 0., 9.9];
        s.contacts.controller.as_mut().unwrap().falling = true;
        assert_eq!(run.frame(&mut s, camera), Some("lost support"));
    }
    #[test]
    fn a_jump_may_go_up_cross_a_tile_border_and_walk_back_from_further_on() {
        let camera = Some([1., 0.]);
        let (mut run, mut s) = standing("trial=0,0,10,3,0,11.5 jump=0.5", [0., 0., 10.]);
        s.contacts.heights = [Some(10.); 5];
        for _ in 0..30 {
            assert_eq!(run.frame(&mut s, camera), None);
        }
        s.at = [0.6, 0., 10.];
        assert_eq!(run.frame(&mut s, camera), None);
        assert!(s.jump);
        run.trial.samples.push(s.clone());
        s.block = "the next tile".into();
        s.contacts.frame_number += 1;
        s.contacts.controller.as_mut().unwrap().falling = true;
        assert_eq!(run.frame(&mut s, camera), None);
        run.trial.samples.clear();
        s.at = [2., 0., 11.];
        assert_eq!(run.frame(&mut s, camera), None);
        assert!(run.jump_seen);
        s.contacts.controller.as_mut().unwrap().falling = false;
        s.at = [5., 0., 11.5];
        s.contacts.heights = [Some(11.5); 5];
        assert_eq!(run.frame(&mut s, camera), None);
        assert_eq!(s.keys, [-1, 0]);
        s.at = [5.6, 0., 11.5];
        assert_eq!(run.frame(&mut s, camera), Some("off course"));
    }
    #[test]
    fn a_centre_ray_over_the_lip_does_not_release_movement_on_ground() {
        let (mut run, mut s) = standing("trial=0,0,10,4,0,5", [0., 0., 10.]);
        let camera = Some([1., 0.]);
        for _ in 0..32 {
            assert_eq!(run.frame(&mut s, camera), None);
        }
        assert!(!run.driving);
        s.contacts.heights = [Some(10.); 5];
        for _ in 0..30 {
            assert_eq!(run.frame(&mut s, camera), None);
        }
        s.at = [1., 0., 10.];
        s.contacts.heights[0] = Some(5.);
        s.keys = [0, 0];
        assert_eq!(run.frame(&mut s, camera), None);
        assert_eq!(s.keys, [1, 0]);
        s.keys = [0, 0];
        s.contacts.controller.as_mut().unwrap().falling = true;
        assert_eq!(run.frame(&mut s, camera), None);
        assert_eq!(s.keys, [0, 0]);
        s.at = [4., 0., 5.];
        s.contacts.controller.as_mut().unwrap().falling = false;
        s.contacts.heights[0] = None;
        for _ in 0..29 {
            assert_eq!(run.frame(&mut s, camera), None);
        }
        assert_eq!(run.frame(&mut s, camera), Some("missed landing"));
        s.hp = 74;
        assert_eq!(run.frame(&mut s, camera), Some("interrupted"));
        run.trial.protected = true;
        s.contacts.heights[0] = Some(5.);
        assert_eq!(run.frame(&mut s, camera), Some("crossed"));
        assert_eq!(run.trial.hp_lost, 26);
        s.hp = 1;
        assert_eq!(run.frame(&mut s, camera), Some("possible lethal damage"));
        assert!(run.trial.clamped);
        assert_eq!(run.trial.hp_lost, 99);
    }

    #[test]
    fn chained_trials_share_each_checkpoint_and_reject_bad_jump_timing() {
        let legs = route("trial=0,0,10,4,0,10 then=4,5,5 jump=1.5".split_whitespace()).unwrap();
        assert_eq!(legs.len(), 2);
        assert!(needs_guard(&legs));
        assert!(needs_guard(
            &route("trial=0,0,18,4,0,0".split_whitespace()).unwrap()
        ));
        assert!(needs_guard(
            &route("trial=0,0,5,1,0,0".split_whitespace()).unwrap()
        ));
        assert!(parse("0,0,19,4,0,0").is_none());
        assert!(needs_guard(
            &route("trial=0,0,10,0.35,0,5".split_whitespace()).unwrap()
        ));
        assert!(parse("0,0,10,0.1,0,5").is_none());
        assert!(!needs_guard(&legs[..1]));
        assert_eq!(legs[0].to, legs[1].from);
        assert_eq!(legs[1].jump_at, Some(1.5));
        for bad in [
            "jump=1.0",
            "then=1,2,3",
            "trial=0,0,0,4,0,0 jump=4",
            "trial=0,0,0,4,0,0 then=4,0,0",
            "trial=0,0,0,4,0,0 jump=nan",
        ] {
            assert!(route(bad.split_whitespace()).is_none());
        }
    }

    /// The fence jump of the Academy of Raya Lucaria (stage 71): off the
    /// courtyard onto the strut, up it, onto its end cap and over the
    /// railing. The trial ends at once in the air unless each drop counts
    /// as one and each jump starts less than a metre below its landing.
    #[test]
    fn the_academy_fence_jump_is_a_valid_trial() {
        let legs = route(
            "fence 140001 1991 4915.5 425 trial=1972.5,4911.75,422.95,1976.6,4912.65,419.85 \
             then=1982.2,4913.88,421.75 then=1987.0,4914.94,423.4 \
             then=1989.7,4915.54,424.35 jump=0.9 then=1992.3,4915.95,424.8 jump=0.2"
                .split_whitespace(),
        )
        .unwrap();
        assert_eq!(legs.len(), 5);
        assert!(legs[0].from[2] - legs[0].to[2] >= 3.);
        assert!(legs[0].from[2] - legs[0].to[2] < crate::fall::HURTS_FROM_M);
        for l in legs.iter().filter(|l| l.jump_at.is_some()) {
            assert!(l.from[2] >= l.to[2] - 1.);
        }
        assert_eq!(legs.iter().filter(|l| l.jump_at.is_some()).count(), 2);
    }

    #[test]
    fn trials_need_two_distinct_nearby_finite_points() {
        assert!(parse("3058,6610,300,3052,6611,300.5").is_some());
        for text in [
            "1,2,3,1,2,3",
            "1,2,3,5,6,30",
            "0,0,0,0,200,0",
            "0,0,0,nan,5,0",
            "0,0",
        ] {
            assert!(parse(text).is_none());
        }
    }
}
