//! How long a later stop of the route that was taken first
//! ([`crate::navigate::NEARBY_M`]) stays the one walked to: until its item
//! is picked up, it is skipped, or the player has clearly moved away.
//! It gives way when the route's own next stop becomes another one (an
//! edit, a skip, another route) and after a load; before the place of a
//! death or a stop the player put first none is taken at all
//! ([`crate::store::Store::detour_candidates`]). A walk to it that grows
//! for a moment (a drop, a wall between) is no reason: that made the way
//! switch to and fro every second or two.

use crate::navigate::NEARBY_M;
use crate::paths::Point;

/// The player has moved away once they are this much farther from the
/// stop than they were at the nearest (metres, height counted) and
/// farther than any stop is taken from ([`crate::navigate::NEARBY_M`]),
/// and the walk back is no longer one the stop would be taken for.
pub const LEFT_M: f32 = 40.0;

/// The stop taken, and how near the player has been to it since.
#[derive(Clone, Debug, Default)]
pub struct Hold {
    stop: Option<(String, u32)>,
    nearest_m: f32,
}

impl Hold {
    /// Whether the player at `here` has left the taken stop `stop` at
    /// `at`. `near`: whether the walk to it is still a short one; only
    /// asked once they are far enough.
    pub fn left(
        &mut self,
        stop: &(String, u32),
        at: Point,
        here: Point,
        near: impl FnOnce() -> bool,
    ) -> bool {
        let d = (here[0] - at[0])
            .hypot(here[1] - at[1])
            .hypot(here[2] - at[2]);
        if self.stop.as_ref() != Some(stop) {
            *self = Hold {
                stop: Some(stop.clone()),
                nearest_m: d,
            };
            return false;
        }
        self.nearest_m = self.nearest_m.min(d);
        let left = d >= (self.nearest_m + LEFT_M).max(NEARBY_M) && !near();
        if left {
            // Taken again later, it counts from there.
            *self = Hold::default();
        }
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_taken_stays_until_the_player_has_clearly_left() {
        let stop = ("r".to_string(), 7);
        let at = [0.0, 0.0, 10.0];
        let mut h = Hold::default();
        let mut left =
            |x: f32, up: f32, near: bool| h.left(&stop, at, [x, 0.0, 10.0 + up], || near);
        assert!(!left(30.0, 0.0, true));
        // Past it, a floor down, no short walk back for a moment: it stays.
        assert!(!left(12.0, -9.0, false));
        assert!(!left(45.0, 5.0, false));
        assert!(!left(59.0, 0.0, false));
        // Far off, but still a short walk: it stays. Not one: left.
        assert!(!left(61.0, 0.0, true));
        assert!(left(61.0, 0.0, false));
        // Taken again from there, it counts anew.
        assert!(!left(58.0, 0.0, false));
        assert!(!left(90.0, 0.0, false));
        assert!(left(99.0, 0.0, false));
        // A lift down is away too.
        assert!(!left(5.0, 0.0, true));
        assert!(left(20.0, -65.0, false));
    }

    #[test]
    fn another_stop_starts_its_own_count() {
        let mut h = Hold::default();
        let at = [0.0, 0.0, 0.0];
        assert!(!h.left(&("r".into(), 1), at, [5.0, 0.0, 0.0], || false));
        assert!(!h.left(&("r".into(), 2), at, [80.0, 0.0, 0.0], || false));
        assert!(!h.left(&("r".into(), 2), at, [85.0, 0.0, 0.0], || false));
    }
}
