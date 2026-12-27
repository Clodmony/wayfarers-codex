//! The grace light as a flow (stage 32): light that runs along the way
//! ahead of the player, the way the game's own guidance leaves a grace.
//!
//! The game's guidance (effect 6400) is a head that moves along a curve
//! stored in the effect and leaves ribbons and sparkles behind. Two of its
//! neighbours are that head without a way of its own: whatever moves them
//! draws the light (`docs/grace-mist-research.md`, section 7). Here they
//! are moved along the line's way ([`crate::line::Line`]): a few
//! **runners**, evenly apart, each from the player's end of the shown
//! stretch to its far end, where it goes and another starts behind.
//!
//! This module is the layout without the game: where each runner is at a
//! given time. A runner's place is counted from the waypoint and from the
//! clock, never from the player: walking does not push the flow along or
//! hold it back, and a runner keeps its number for its whole run.

use crate::curve::flat;
use crate::line::{Column, HEADING_OVER, Line, MIN_LENGTH};

/// Never more runners than this at once.
pub const CAP: usize = 32;

/// How far the light leads by itself (metres): along the way as far as it
/// may be seen, over a valley or from a hill (the owner, 26 Dec).
pub const AHEAD: f32 = 300.0;
/// From here on every second runner is left out, and past the second
/// distance three of four: far off they stand close together to the eye.
const THIN_M: [f32; 2] = [80.0, 160.0];
/// The game may hold no floor to find this far from the player: the way's
/// own height counts there. Past [`PROBE_M`] none is looked for.
pub const TRUST_M: f32 = 60.0;
pub const PROBE_M: f32 = 150.0;

/// Whether runner `key` is shown `away` metres along the way. The rule
/// asks for its number, so the ones left over stay the same runners.
fn shown(key: i64, away: f32) -> bool {
    let every = 1 << THIN_M.iter().filter(|m| away > **m).count();
    key.rem_euclid(every) == 0
}

/// An emitter may move only within the same continuous run and spacing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Epoch {
    pub run: (u64, usize),
    pub waypoint: u32,
    pub apart: f32,
}
impl Epoch {
    pub fn continues(self, next: Self, a: [f32; 3], b: [f32; 3], advance: f32) -> bool {
        self == next && flat(a, b) <= advance + 0.25 && (a[1] - b[1]).abs() <= advance + 0.4
    }
}

/// Whether the frame's origin in the game's physics space is the same as a
/// frame ago. It is worked out anew in every frame, so it differs by a
/// rounding error while the player moves; the game itself shifts it by
/// whole metres.
pub fn same_origin(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= 0.01)
}

/// Index of the oldest stopped runner to release before a spawn.
pub fn evict(ages: impl ExactSizeIterator<Item = Option<u32>>, cap: usize) -> Option<usize> {
    if ages.len() < cap {
        return None;
    }
    ages.enumerate()
        .filter_map(|(i, age)| age.map(|n| (i, n)))
        .max_by_key(|&(_, n)| n)
        .map(|(i, _)| i)
}

/// How the flow looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Metres a second along the way.
    pub speed: f32,
    /// Metres between one runner and the next.
    pub apart: f32,
    /// A runner starts this far along the way from the player and ends
    /// this far (or where the route ends).
    pub from: f32,
    pub ahead: f32,
    /// Metres above the ground.
    pub up: f32,
    /// Metres along the way before this stretch of it begins.
    pub offset: f32,
}

impl Default for Look {
    fn default() -> Look {
        Look::CLEAR
    }
}

impl Look {
    /// To be seen in daylight: a runner every 8 m.
    pub const CLEAR: Look = Look {
        speed: 8.0,
        apart: 8.0,
        from: 3.0,
        ahead: AHEAD,
        up: 1.2,
        offset: 0.0,
    };
    /// Night, or by choice: fewer on the same way, and as much faster, so
    /// that the trail of each still reaches the next.
    pub const SUBTLE: Look = Look {
        speed: 11.0,
        apart: 11.0,
        ..Look::CLEAR
    };

    /// The look `level` of the way from subtle (0) to clear (1): clear
    /// from half way.
    pub fn mix(level: f32) -> Look {
        if level.is_nan() || level >= 0.5 {
            Look::CLEAR
        } else {
            Look::SUBTLE
        }
    }

    /// Seconds a runner is under way at most.
    pub fn run_seconds(&self) -> f32 {
        (self.ahead - self.from).max(0.0) / self.speed.max(0.1)
    }
}

/// A runner of the flow at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Runner {
    /// The same number is the same runner for its whole run; the next to
    /// start has the next higher one.
    pub key: i64,
    /// Metres along the curve from the player, the point there (at the
    /// curve's height) and the way's direction and slope there (radians
    /// clockwise from north, radians upwards).
    pub s: f32,
    pub at: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
}

/// A source and the path height used to find the floor beneath it.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub at: [f32; 3],
    pub path_y: f32,
}

impl Source {
    /// A long frame can skip a step or a hole. Check the actual chord
    /// drawn by the emitter at no more than a normal 30 Hz stride.
    pub fn supported_to(
        self,
        next: Self,
        mut column: impl FnMut([f32; 3]) -> Option<Column>,
    ) -> bool {
        let steps = (flat(self.at, next.at) / 0.27).ceil() as usize;
        (1..steps).all(|i| {
            let t = i as f32 / steps as f32;
            let lerp = |a, b| a + (b - a) * t;
            let [x, y, z] = std::array::from_fn(|j| lerp(self.at[j], next.at[j]));
            column([x, lerp(self.path_y, next.path_y), z])
                .is_some_and(|c| c.floor + 0.15 <= y && y <= c.limit)
        })
    }
}

/// After a break, require a fresh stretch of uninterrupted support
/// before lighting this runner again. At normal speed this is 1/4 s.
const RECOVER_M: f32 = 2.0;
#[derive(Debug)]
struct Track {
    key: i64,
    last: Option<Source>,
    clear_m: f32,
}

/// Track breaks by runner, independently of the effects fading behind.
/// Never move an emitter across a break, even if the next sample is close.
#[derive(Default)]
pub struct Tracks {
    epoch: Epoch,
    tracks: Vec<Track>,
}

impl Tracks {
    pub fn clear(&mut self) {
        self.tracks.clear();
    }

    fn restart(&mut self, epoch: Epoch, runners: &[Runner]) {
        if self.epoch != epoch {
            self.clear();
            self.epoch = epoch;
        }
        self.tracks
            .retain(|t| runners.iter().any(|r| r.key == t.key));
    }

    fn track(&mut self, key: i64) -> &mut Track {
        let i = self.tracks.iter().position(|t| t.key == key);
        let i = i.unwrap_or_else(|| {
            self.tracks.push(Track {
                key,
                last: None,
                clear_m: RECOVER_M,
            });
            self.tracks.len() - 1
        });
        &mut self.tracks[i]
    }

    /// One entry for each supported runner ready to draw. The bool says
    /// whether an existing effect can move there, leaving a ribbon.
    pub fn step(
        &mut self,
        epoch: Epoch,
        runners: &[Runner],
        columns: &[Option<Column>],
        up: f32,
        advance: f32,
        mut clear: impl FnMut(&Runner, Source, Source) -> bool,
    ) -> Vec<(Runner, bool)> {
        self.restart(epoch, runners);
        let mut ready = Vec::with_capacity(runners.len());
        for (i, &runner) in runners.iter().enumerate() {
            let track = self.track(runner.key);
            // Runners can be a whole hillside apart. A missed probe must
            // not move (or restart) either of its neighbours.
            let Some(y) = columns[i].and_then(|c| c.raw(up)) else {
                track.last = None;
                track.clear_m = 0.;
                continue;
            };
            let [x, path_y, z] = runner.at;
            let at = [x, y, z];
            let next = Source { at, path_y };
            let mut continuing = false;
            if let Some(last) = track.last.replace(next) {
                if !epoch.continues(epoch, last.at, at, advance) || !clear(&runner, last, next) {
                    track.clear_m = 0.;
                } else if track.clear_m < RECOVER_M {
                    track.clear_m += flat(last.at, at).min(advance);
                } else {
                    continuing = true;
                }
            }
            if track.clear_m >= RECOVER_M {
                ready.push((Runner { at, ..runner }, continuing));
            }
        }
        ready
    }
}

impl Line {
    /// The runners under way at `time` (seconds, any steady clock),
    /// nearest first.
    ///
    /// Runner `k` is `k * apart - speed * time` metres before the
    /// waypoint (past it when negative), so it moves toward the waypoint
    /// and on along the route at `speed`, whatever the player does.
    pub fn runners(&self, look: &Look, time: f64) -> Vec<Runner> {
        let end = look.ahead.min(self.curve.len());
        let from = look.from.max(0.0);
        if end < MIN_LENGTH || end <= from || look.apart <= 0.1 || look.speed <= 0.0 {
            return Vec::new();
        }
        let (apart, run) = (look.apart as f64, look.speed as f64 * time);
        // Metres before the waypoint of the stretch's two ends.
        let near = (self.to_waypoint - from) as f64;
        let far = (self.to_waypoint - end) as f64;
        // k * apart - run within [far, near], the highest (nearest) first.
        let mut key = ((near + run) / apart).floor() as i64;
        let last = ((far + run) / apart).ceil() as i64;
        let mut out = Vec::new();
        while key >= last && out.len() < CAP {
            let s = self.to_waypoint - (key as f64 * apart - run) as f32;
            if !shown(key, look.offset + s) {
                key -= 1;
                continue;
            }
            let (yaw, pitch) = self.curve.heading(s, HEADING_OVER);
            out.push(Runner {
                key,
                s,
                at: self.curve.at(s),
                yaw,
                pitch,
            });
            key -= 1;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::GuideSettings;
    use crate::guide::tests::on_map_target;
    use crate::line::{self, line};
    use std::f32::consts::FRAC_PI_2;

    /// The nearest 40 m.
    const NEAR: Look = Look {
        ahead: 40.0,
        ..Look::CLEAR
    };

    fn way(to: [f32; 3], path: Vec<[f32; 3]>, player: [f32; 3]) -> Line {
        let look = line::Look {
            ahead: Look::CLEAR.ahead,
            ..line::Look::CLEAR
        };
        line(
            &on_map_target(to, path),
            player,
            &GuideSettings::default(),
            &look,
        )
        .unwrap()
    }

    #[test]
    fn restarts_on_replan_or_brightness_or_discontinuity_and_makes_room_at_cap() {
        let e = Epoch {
            run: (12, 3),
            waypoint: 1,
            apart: 8.,
        };
        for next in [
            Epoch { run: (13, 3), ..e },
            Epoch { run: (12, 4), ..e },
            Epoch { apart: 16., ..e },
        ] {
            assert!(!e.continues(next, [0.; 3], [0.; 3], 0.));
        }
        assert!(e.continues(e, [0.; 3], [0.8, 0., 0.], 0.8));
        assert!(!e.continues(e, [0.; 3], [2., 0., 0.], 0.8));
        let mut held = [None; 36];
        held[4] = Some(5);
        held[33] = Some(80);
        assert_eq!(evict(held.into_iter(), 36), Some(33));
        assert_eq!(evict(held[..35].iter().copied(), 36), None);
    }

    #[test]
    fn losing_a_runner_does_not_move_or_restart_neighbours_on_a_brow() {
        let l = way([0., 0., 200.], Vec::new(), [0.; 3]);
        let runners = l.runners(&NEAR, 0.);
        let floors = [0., 4., 0., -4., 0.];
        for missing in [0, 2] {
            let mut tracks = Tracks::default();
            let mut columns = floors.map(|y| Column::new(y, None));
            let mut step = |columns: &[Option<Column>]| {
                tracks.step(Epoch::default(), &runners, columns, 1.2, 0., |_, _, _| true)
            };
            let before = step(&columns);
            assert_eq!(before.len(), 5);
            for ((r, _), floor) in before.iter().zip(floors) {
                assert_eq!(r.at[1], floor + 1.2);
            }
            columns[missing] = None;
            let live = step(&columns);
            assert_eq!(live.len(), 4);
            assert!(
                live.iter()
                    .all(|(r, moving)| *moving && r.key != runners[missing].key)
            );
            for (r, _) in live {
                let old = before.iter().find(|(old, _)| old.key == r.key).unwrap();
                assert_eq!(r.at, old.0.at);
            }
        }
    }

    #[test]
    fn intermittent_support_cannot_keep_spawning_the_same_light() {
        let l = way([0., 0., 200.], Vec::new(), [0.; 3]);
        let mut runner = l.runners(&Look::CLEAR, 0.)[0];
        let mut tracks = Tracks::default();
        let flat = Column::new(0., None);
        let mut step = |column, wall: bool| {
            runner.at[2] += 0.25;
            tracks
                .step(
                    Epoch::default(),
                    &[runner],
                    &[column],
                    1.2,
                    0.25,
                    |_, _, _| !wall,
                )
                .first()
                .map(|(_, moving)| *moving)
        };
        assert_eq!(step(flat, false), Some(false));
        assert_eq!(step(flat, false), Some(true));
        for _ in 0..8 {
            assert_eq!(step(None, false), None);
            for _ in 0..7 {
                assert_eq!(step(flat, false), None);
            }
        }
        // Even valid columns on both sides cannot carry the effect through a wall.
        assert_eq!(step(flat, true), None);
        for _ in 0..7 {
            assert_eq!(step(flat, false), None);
        }
        assert_eq!(step(flat, false), Some(false));
        assert_eq!(step(flat, false), Some(true));
        assert_eq!(step(flat, true), None);
    }

    #[test]
    fn walking_by_a_grace_does_not_count_as_a_new_origin() {
        // The Church of the Cuckoo: the game's own origin, and what is
        // left of it after the position was taken off and on again. The
        // physics position has finer steps than the one in the frame.
        let origin = [8.0f32, -56.0, 96.0];
        let seen = |m: f32| -> [f32; 3] {
            let havok = [-5.4 + m * 0.1, 6.0, -5.0 - m];
            std::array::from_fn(|i| havok[i] - (havok[i] - origin[i]))
        };
        let walk: Vec<_> = (0..200).map(|i| seen(i as f32 * 0.07)).collect();
        assert!(walk.windows(2).any(|w| w[0] != w[1]), "no rounding here");
        assert!(walk.windows(2).all(|w| same_origin(w[0], w[1])));
        assert!(!same_origin(origin, [8.0, -56.0, 128.0]));
    }

    #[test]
    fn a_long_frame_cannot_bridge_an_unsupported_or_obstructed_column() {
        let a = Source {
            at: [0., 1.2, 0.],
            path_y: 0.,
        };
        let b = Source {
            at: [0.8, 1.2, 0.],
            path_y: 0.,
        };
        let floor = Column::new(0., None);
        for bad in [
            None,
            Column::new(-2., None),
            Column::new(1.1, None),
            Column::new(0., Some(1.25)),
        ] {
            assert!(!a.supported_to(b, |p| if (0.4..0.6).contains(&p[0]) {
                bad
            } else {
                floor
            }));
        }
        assert!(a.supported_to(b, |_| floor));
    }

    #[test]
    fn a_route_change_does_not_move_a_ribbon_or_carry_a_break_to_the_next_route() {
        let l = way([0., 0., 200.], Vec::new(), [0.; 3]);
        let runners = l.runners(&Look::CLEAR, 0.);
        let mut tracks = Tracks::default();
        let flat = Column::new(0., None);
        let mut epoch = Epoch::default();
        tracks.step(epoch, &runners[..2], &[None, flat], 1.2, 0., |_, _, _| true);
        epoch.waypoint += 1;
        let fresh = tracks.step(epoch, &runners[..2], &[flat; 2], 1.2, 0., |_, _, _| {
            panic!("crossed routes")
        });
        assert_eq!(fresh.len(), 2);
        assert!(fresh.iter().all(|(_, moving)| !moving));
    }

    #[test]
    fn runners_are_evenly_apart_on_the_shown_stretch() {
        let l = way([0.0, 2.0, 200.0], Vec::new(), [0.0, 2.0, 0.0]);
        let r = l.runners(&NEAR, 0.0);
        // From 3 m to 40 m ahead, 8 m apart, counted from the waypoint
        // 200 m away: 8, 16, 24, 32 and 40 m.
        assert_eq!(r.len(), 5, "{r:?}");
        for (i, x) in r.iter().enumerate() {
            assert!((x.s - (8.0 + 8.0 * i as f32)).abs() < 1e-3, "{x:?}");
            assert!(x.at[0].abs() < 1e-4 && (x.at[2] - x.s).abs() < 1e-3 && x.at[1] == 2.0);
            assert!(x.yaw.abs() < 1e-4 && x.pitch.abs() < 1e-4);
        }
        for w in r.windows(2) {
            assert_eq!(w[1].key, w[0].key - 1);
        }
        // Fewer in the subtle look, and still no more than a second apart.
        let s = l.runners(
            &Look {
                ahead: 40.0,
                ..Look::SUBTLE
            },
            0.0,
        );
        assert_eq!(s.len(), 3, "{s:?}");
        assert_eq!(Look::SUBTLE.apart, Look::SUBTLE.speed);
    }

    #[test]
    fn a_runner_moves_ahead_at_its_speed_and_keeps_its_number() {
        let l = way([0.0, 0.0, 200.0], Vec::new(), [0.0; 3]);
        let a = l.runners(&NEAR, 10.0);
        let b = l.runners(&NEAR, 10.5);
        // Half a second on, each runner still under way is 4 m further.
        let mut same = 0;
        for x in &a {
            if let Some(y) = b.iter().find(|y| y.key == x.key) {
                assert!((y.s - x.s - 4.0).abs() < 1e-2, "{x:?} {y:?}");
                same += 1;
            }
        }
        assert!(same >= a.len() - 1, "{a:?} {b:?}");
        // A whole run: a runner that starts now is gone after it, and
        // none is ever outside the stretch.
        let first = l.runners(&NEAR, 0.0)[0].key;
        let after = NEAR.run_seconds() as f64 + 0.1;
        assert!(l.runners(&NEAR, after).iter().all(|x| x.key > first));
        for i in 0..200 {
            for x in l.runners(&NEAR, i as f64 * 0.137) {
                assert!((3.0 - 1e-3..=40.0 + 1e-3).contains(&x.s), "{x:?}");
            }
        }
    }

    #[test]
    fn walking_does_not_move_the_flow() {
        // The same moment, seen from the start and from 5 m further on:
        // a runner both see is at the same place in the world.
        let a = way([0.0, 0.0, 200.0], Vec::new(), [0.0; 3]).runners(&Look::CLEAR, 3.3);
        let b = way([0.0, 0.0, 200.0], Vec::new(), [0.0, 0.0, 5.0]).runners(&Look::CLEAR, 3.3);
        let mut same = 0;
        for x in &a {
            if let Some(y) = b.iter().find(|y| y.key == x.key) {
                assert!((x.at[2] - y.at[2]).abs() < 1e-2, "{x:?} {y:?}");
                same += 1;
            }
        }
        assert!(same >= 3, "{a:?} {b:?}");
    }

    #[test]
    fn runners_follow_the_path_round_a_bend_and_up_a_slope() {
        // 20 m north rising 4 m, then east.
        let path = vec![
            [0.0, 0.0, 0.0],
            [0.0, 4.0, 20.0],
            [30.0, 4.0, 20.0],
            [60.0, 4.0, 20.0],
        ];
        let mut t = on_map_target([60.0, 4.0, 20.0], path);
        t.path_heights = true;
        let look = line::Look {
            ahead: Look::CLEAR.ahead,
            ..line::Look::CLEAR
        };
        let l = line(&t, [0.0; 3], &GuideSettings::default(), &look).unwrap();
        assert!(l.on_ground);
        let mut north = 0;
        let mut east = 0;
        for i in 0..100 {
            for x in l.runners(&Look::CLEAR, i as f64 * 0.1) {
                // On the way: near the two legs (the bend is rounded and
                // swings a little wide), at the path's height.
                let off = if x.at[2] < 20.0 - 4.0 {
                    x.at[0].abs()
                } else if x.at[0] > 4.0 {
                    (x.at[2] - 20.0).abs()
                } else {
                    0.0
                };
                assert!(off < 2.5, "{x:?}");
                assert!((-0.5..=4.5).contains(&x.at[1]), "{x:?}");
                if x.at[2] < 12.0 {
                    assert!(x.yaw.abs() < 0.2 && x.pitch > 0.1, "{x:?}");
                    north += 1;
                } else if x.at[0] > 10.0 {
                    assert!(
                        (x.yaw - FRAC_PI_2).abs() < 0.2 && x.pitch.abs() < 0.05,
                        "{x:?}"
                    );
                    east += 1;
                }
            }
        }
        assert!(north > 50 && east > 50, "{north} {east}");
    }

    #[test]
    fn the_flow_ends_where_the_route_ends_and_is_capped() {
        // 20 m to the last waypoint: runners up to it, none beyond.
        let l = way([0.0, 0.0, 20.0], Vec::new(), [0.0; 3]);
        for i in 0..50 {
            let r = l.runners(&Look::CLEAR, i as f64 * 0.21);
            assert!(!r.is_empty() && r.len() <= 3, "{r:?}");
            assert!(r.iter().all(|x| x.s <= 20.0 + 1e-3));
        }
        // At the feet: nothing.
        let near = way([0.0, 0.0, 2.5], Vec::new(), [0.0; 3]);
        assert!(near.runners(&Look::CLEAR, 1.0).is_empty());
        // A look gone wild is capped.
        let wild = Look {
            apart: 0.2,
            ..Look::CLEAR
        };
        let far = way([0.0, 0.0, 200.0], Vec::new(), [0.0; 3]);
        assert_eq!(far.runners(&wild, 0.0).len(), CAP);
        // Nonsense looks give nothing instead of dividing by zero.
        for bad in [
            Look {
                apart: 0.0,
                ..Look::CLEAR
            },
            Look {
                speed: 0.0,
                ..Look::CLEAR
            },
            Look {
                from: 350.0,
                ..Look::CLEAR
            },
        ] {
            assert!(far.runners(&bad, 0.0).is_empty());
        }
    }

    #[test]
    fn a_long_way_is_lit_to_its_end_with_fewer_lights_far_off() {
        let all = line::Look {
            ahead: 600.,
            ..line::Look::CLEAR
        };
        let t = on_map_target([0., 0., 900.], Vec::new());
        let l = line(&t, [0.; 3], &GuideSettings::default(), &all).unwrap();
        for (ahead, most) in [(300., 20), (500., 26)] {
            let look = Look {
                ahead,
                ..Look::CLEAR
            };
            let mut before: Vec<Runner> = Vec::new();
            for i in 0..300 {
                let r = l.runners(&look, f64::from(i) / 30.);
                assert!(r.len() <= most, "{ahead} {}", r.len());
                assert!(r.last().unwrap().s > ahead - 32. - 1e-3);
                for w in r.windows(2) {
                    let gap = w[1].s - w[0].s;
                    assert!((8. ..=32.001).contains(&gap), "{gap}");
                    assert!(w[1].s > 80. || gap < 8.001, "{w:?}");
                }
                // Far off none starts in the middle of the way.
                for x in r.iter().filter(|x| x.s > 12.) {
                    assert!(i == 0 || before.iter().any(|b| b.key == x.key), "{x:?}");
                }
                before = r;
            }
        }
    }
}
