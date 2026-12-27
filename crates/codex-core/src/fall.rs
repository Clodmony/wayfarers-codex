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

use serde::{Deserialize, Serialize};

/// A way down that hurts or kills (stage 61, [`crate::fall`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FallWay {
    /// The nodes it joins (top, bottom).
    pub from: u32,
    pub to: u32,
    /// How far it falls (metres).
    pub depth_m: f32,
    /// The ledge: map pixel x, y and height.
    pub at: [f32; 3],
    /// What made it: `navmesh` (a user edge of the game's navmesh),
    /// `drop` or `long_drop` (a gap between meshes, `crate::inside`),
    /// `hand` (a way listed by hand), `staged` (one listed by hand that
    /// says how it is gone down: no single fall, kept at no cost),
    /// [`JUMP`] and [`LEDGE`] (listed by hand and checked against the
    /// stock collision), [`GAP`] (a jump listed by hand, not checked).
    pub kind: String,
    /// Hand-authored route description, if recorded. It describes a
    /// possible action, never proof that the landing is currently safe.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub via: String,
    /// Actual marked destination of a staged descent, before graph snapping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landing: Option<[f32; 3]>,
    /// The block it lies in, when known (`m10_00_00_00`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub block: String,
    /// Deadly: left out of the graph.
    pub cut: bool,
}

/// A jump listed by hand whose line is clear in the stock collision and
/// that a guide names: `via` says what to do.
pub const JUMP: &str = "jump";
/// A drop listed by hand, checked the same way.
pub const LEDGE: &str = "ledge";
/// A jump listed by hand that nothing confirms: the route stops there.
pub const GAP: &str = "gap";
/// The last words of a jump with nothing to land on under it: a mark in the
/// tables, which the guide stops and draws by. The player never reads it
/// ([`spoken`]).
pub const MISS_KILLS: &str = "A miss is deadly.";

/// A way's words as the player reads them: the direction without the mark.
pub fn spoken(text: &str) -> &str {
    text.strip_suffix(MISS_KILLS).map_or(text, str::trim_end)
}

impl FallWay {
    /// Checked by hand and harmless: a way to take, with its own words.
    pub fn checked(&self) -> bool {
        matches!(self.kind.as_str(), JUMP | LEDGE)
            && !self.cut
            && !self.via.is_empty()
            && classify(self.depth_m) == Fall::Safe
    }

    /// The same way where a mod changes the collision it was checked in.
    pub fn unverified(mut self) -> Self {
        match self.kind.as_str() {
            JUMP => self.kind = GAP.into(),
            LEDGE => self.kind = "hand".into(),
            _ => {}
        }
        self
    }
}

/// A fall from this height (metres) hurts.
pub const HURTS_FROM_M: f32 = 15.0;
/// The height (metres) the game takes health from: none at 15.5 m, 30 % at
/// 16 m. Drops of 15.8 m and 15.9 m walked in the game cost none either.
pub const HURT_IN_GAME_M: f32 = 16.0;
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
    fn the_player_reads_the_direction_without_the_mark() {
        let over = "Jump over the railing onto the stairs.";
        assert_eq!(spoken(&format!("{over} {MISS_KILLS}")), over);
        assert_eq!(spoken(over), over);
    }

    #[test]
    fn a_hurting_drop_costs_more_the_more_it_takes() {
        assert_eq!(penalty_m(16.0), 150.0);
        assert!(penalty_m(18.0) > penalty_m(16.0));
        // A safe detour up to 150 m longer beats a 16 m drop.
        assert!(penalty_m(16.0) >= 150.0);
    }
}
