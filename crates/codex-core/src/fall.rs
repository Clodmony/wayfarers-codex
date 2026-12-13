//! Falls (stage 61): which drops a walking path may take.
//!
//! The game's rule, measured in a test game (the frame test's `fall`
//! step: the character lifted above flat ground at the Church of Elleh
//! and let fall, its health read after landing; game 2.7.2.0):
//!
//! | Fall | Health lost |
//! |---|---|
//! | up to 15.5 m | none |
//! | 16 m | 30 % |
//! | 17, 18, 19 m | 35, 40, 45 % |
//! | 19.5 m | 47.5 % |
//! | 20 m and more | dead (the fall-death motion starts in the air) |
//!
//! The damage lands on whole shares of the maximum health (136 of 455 at
//! 16 m, 182 at 18 m): 5 % per metre above 10 m, from 16 m on. On
//! Torrent the game takes 0.7 of it (`GameSystemCommonParam`
//! `fallDamageRate_forRidePC`). A landing on a material that disables
//! fall damage (`CSChrMaterialModule`) takes none; the navmeshes do not
//! say where those are, so every landing counts as hard ground. The
//! game's scripts land some long falls themselves: the shared events
//! 90005690 and 90005691 give the player the special effect 4080 or 4085
//! while in a landing region (under Belurat's and Bonny Gaol's
//! collapsing stairs, the Shunning-Grounds' breaking floor). The ways
//! listed by hand that say how they are gone down (ledge by ledge, or
//! such a fall) are kept as `staged`, not weighed as one fall.
//!
//! The heights the graphs know are a ledge's border and the ground under
//! it, each good to about a metre. So the rule keeps a metre's margin:
//! a drop of [`KILLS_FROM_M`] or more is no way at all; one of
//! [`HURTS_FROM_M`] or more is a way that costs [`penalty_m`] more than its
//! length (a safe detour wins unless it is much longer) and that the
//! guide names ([`hp_lost_pct`]).

/// A fall from this height (metres) hurts.
pub const HURTS_FROM_M: f32 = 15.0;
/// A fall from this height (metres) kills (measured: 20 m).
pub const KILLS_FROM_M: f32 = 19.0;
/// What a fall costs a path, per percent of health it takes (metres).
const PENALTY_M_PER_PCT: f32 = 5.0;

/// What a drop does to the character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fall {
    Safe,
    Hurts,
    Deadly,
}

/// A drop of `depth` metres (down positive).
pub fn classify(depth: f32) -> Fall {
    if depth >= KILLS_FROM_M {
        Fall::Deadly
    } else if depth >= HURTS_FROM_M {
        Fall::Hurts
    } else {
        Fall::Safe
    }
}

/// About how much of its health the character loses in a drop of `depth`
/// metres (percent; 0 for a safe one). A hurting drop below the measured
/// 16 m counts as 25 %: the margin says it may hurt.
pub fn hp_lost_pct(depth: f32) -> u8 {
    match classify(depth) {
        Fall::Safe => 0,
        Fall::Hurts => (5.0 * (depth - 10.0)).clamp(25.0, 50.0).round() as u8,
        Fall::Deadly => 100,
    }
}

/// What a hurting drop costs a path on top of its length (metres): 0 for
/// a safe one (a deadly one is no way).
pub fn penalty_m(depth: f32) -> f32 {
    match classify(depth) {
        Fall::Safe | Fall::Deadly => 0.0,
        Fall::Hurts => PENALTY_M_PER_PCT * hp_lost_pct(depth) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_are_safe_hurting_or_deadly_as_measured() {
        for d in [0.0, 5.0, 12.0, 14.9] {
            assert_eq!(classify(d), Fall::Safe, "{d}");
            assert_eq!(hp_lost_pct(d), 0);
            assert_eq!(penalty_m(d), 0.0);
        }
        for d in [15.0, 16.0, 18.0, 18.9] {
            assert_eq!(classify(d), Fall::Hurts, "{d}");
        }
        for d in [19.0, 20.0, 35.0, 400.0] {
            assert_eq!(classify(d), Fall::Deadly, "{d}");
            assert_eq!(penalty_m(d), 0.0);
        }
        // The game's shares: 30 % at 16 m, 5 % more per metre.
        assert_eq!(hp_lost_pct(16.0), 30);
        assert_eq!(hp_lost_pct(17.0), 35);
        assert_eq!(hp_lost_pct(18.5), 43);
        // Within the margin below 16 m: may hurt.
        assert_eq!(hp_lost_pct(15.2), 26);
        assert_eq!(hp_lost_pct(15.0), 25);
    }

    #[test]
    fn a_hurting_drop_costs_more_the_more_it_takes() {
        assert_eq!(penalty_m(16.0), 150.0);
        assert!(penalty_m(18.0) > penalty_m(16.0));
        // A safe detour up to 150 m longer beats a 16 m drop.
        assert!(penalty_m(16.0) >= 150.0);
    }
}
