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

use crate::line::{HEADING_OVER, Line, MIN_LENGTH};

/// Never more runners than this at once.
pub const CAP: usize = 12;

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
        ahead: 40.0,
        up: 0.6,
    };
    /// Night, or by choice: half as many.
    pub const SUBTLE: Look = Look {
        apart: 16.0,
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
    fn runners_are_evenly_apart_on_the_shown_stretch() {
        let l = way([0.0, 2.0, 200.0], Vec::new(), [0.0, 2.0, 0.0]);
        let r = l.runners(&Look::CLEAR, 0.0);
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
        // Half as many in the subtle look, at places of the clear one.
        let s = l.runners(&Look::SUBTLE, 0.0);
        assert_eq!(s.len(), 3, "{s:?}");
        assert!(s.iter().all(|x| r.iter().any(|y| (x.s - y.s).abs() < 1e-3)));
    }

    #[test]
    fn a_runner_moves_ahead_at_its_speed_and_keeps_its_number() {
        let l = way([0.0, 0.0, 200.0], Vec::new(), [0.0; 3]);
        let a = l.runners(&Look::CLEAR, 10.0);
        let b = l.runners(&Look::CLEAR, 10.5);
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
        let first = l.runners(&Look::CLEAR, 0.0)[0].key;
        let after = Look::CLEAR.run_seconds() as f64 + 0.1;
        assert!(l.runners(&Look::CLEAR, after).iter().all(|x| x.key > first));
        for i in 0..200 {
            for x in l.runners(&Look::CLEAR, i as f64 * 0.137) {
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
                from: 50.0,
                ..Look::CLEAR
            },
        ] {
            assert!(far.runners(&bad, 0.0).is_empty());
        }
    }
}
