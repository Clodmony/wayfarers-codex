//! Test-only map alignment tour: visits a list of Sites of Grace and checks
//! where the map puts the player at each.
//!
//! For every grace it asks the game side to warp to the grace's block,
//! waits for the load, moves the character onto the grace's own position
//! (from `BonfireWarpParam`, in that block's coordinates), and records the
//! map pixel the page gets. The expected pixel is the grace position
//! converted the same way, so a pass shows the whole chain (frame after a
//! warp, legacy dungeon conversion, map pixel) holds in the game; the page
//! screenshots taken while it dwells at each grace show whether the pixel
//! is on the right spot of the map art. Graces underground and in the DLC
//! are measured on their own maps; the found map must be the expected one.

use serde::Serialize;

use crate::coords::{BlockId, Global, Layer, MapName, WorldMapper, map_px};
use crate::tracker::{Position, Status};

/// Frames in the world before asking for a warp.
const SETTLE_FRAMES: u32 = 60;
/// Frames after landing before moving onto the grace.
const LANDED_FRAMES: u32 = 30;
/// Frames after the move before measuring.
const MEASURE_AFTER: u32 = 6;
/// Frames to stay at each grace (for page screenshots).
pub const DWELL_FRAMES: u32 = 60 * 8;
/// Frames to wait for a warp before giving up on a grace.
const GIVE_UP_FRAMES: u32 = 60 * 90;
/// A grace passes when the map pixel is within this many pixels (metres).
pub const TOLERANCE_PX: f32 = 2.0;
/// Height added when placing the character, so it does not start in the
/// ground.
const LIFT_M: f32 = 1.0;

/// A Site of Grace: its row id, block and position in that block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub grace: u32,
    pub block: BlockId,
    pub pos: [f32; 3],
}

/// What the game side should do this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Nothing,
    /// Warp to this grace row's block.
    Warp(u32),
    /// Add this offset to the player's physics position.
    MoveBy([f32; 3]),
}

#[derive(Clone, Debug, Serialize)]
pub struct PlaceResult {
    pub grace: u32,
    pub grace_block: String,
    pub grace_pos: [f32; 3],
    pub frame: String,
    pub block: String,
    pub local: [f32; 3],
    pub global: Option<Global>,
    /// The map the player was found on, and the one the grace is drawn on.
    pub map_name: Option<MapName>,
    pub expected_map_name: Option<MapName>,
    pub map: Option<[f32; 2]>,
    pub expected_map: Option<[f32; 2]>,
    /// Distance between the two pixels: metres, at one pixel per metre.
    pub error_px: Option<f32>,
    pub passed: bool,
    pub note: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub finished: bool,
    pub passed: bool,
    /// Index of the grace being visited.
    pub current: usize,
    /// `settle`, `warp`, `landed`, `place`, `dwell` or `done`.
    pub phase: &'static str,
    pub places: Vec<PlaceResult>,
}

#[derive(Debug)]
enum Phase {
    Settle(u32),
    Warping { frames: u32, left: bool },
    Landed(u32),
    Placing(u32),
    Dwell(u32),
    Done,
}

pub struct Tour {
    places: Vec<Place>,
    index: usize,
    phase: Phase,
    report: Report,
}

impl Tour {
    pub fn new(places: Vec<Place>) -> Self {
        let mut tour = Tour {
            places,
            index: 0,
            phase: Phase::Settle(0),
            report: Report::default(),
        };
        if tour.places.is_empty() {
            tour.phase = Phase::Done;
        }
        tour.sync();
        tour
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    pub fn is_done(&self) -> bool {
        matches!(self.phase, Phase::Done)
    }

    fn sync(&mut self) {
        self.report.current = self.index;
        self.report.phase = match self.phase {
            Phase::Settle(_) => "settle",
            Phase::Warping { .. } => "warp",
            Phase::Landed(_) => "landed",
            Phase::Placing(_) => "place",
            Phase::Dwell(_) => "dwell",
            Phase::Done => "done",
        };
        self.report.finished = self.is_done();
        self.report.passed = self.report.finished
            && !self.report.places.is_empty()
            && self.report.places.iter().all(|p| p.passed);
    }

    fn record(&mut self, p: &Position, mapper: &WorldMapper, note: &str) {
        let place = self.places[self.index];
        let on_map = |layer: Layer, g: &Global| {
            let name = MapName::of(layer, g)?;
            Some((name, map_px(name, g)?))
        };
        let expected = mapper
            .to_global(place.block, place.pos)
            .and_then(|g| on_map(Layer::of(place.block, Some(&g)), &g));
        let found = p.global.as_ref().and_then(|g| on_map(p.layer, g));
        let error_px = found
            .zip(expected)
            .filter(|(a, b)| a.0 == b.0)
            .map(|((_, a), (_, b))| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt());
        self.report.places.push(PlaceResult {
            grace: place.grace,
            grace_block: place.block.name(),
            grace_pos: place.pos,
            frame: p.frame.clone(),
            block: p.block.clone(),
            local: p.local,
            global: p.global,
            map_name: found.map(|f| f.0),
            expected_map_name: expected.map(|e| e.0),
            map: found.map(|f| f.1),
            expected_map: expected.map(|e| e.1),
            error_px,
            passed: note.is_empty() && error_px.is_some_and(|e| e <= TOLERANCE_PX),
            note: note.to_string(),
        });
    }

    fn next(&mut self) {
        self.index += 1;
        self.phase = if self.index >= self.places.len() {
            Phase::Done
        } else {
            Phase::Settle(0)
        };
    }

    /// Called every frame with the latest position.
    pub fn step(&mut self, p: &Position, mapper: &WorldMapper) -> Action {
        let in_world = matches!(p.status, Status::Tracking | Status::Unmapped);
        let mut action = Action::Nothing;
        match &mut self.phase {
            Phase::Done => return Action::Nothing,
            Phase::Settle(n) => {
                if in_world {
                    *n += 1;
                }
                if *n >= SETTLE_FRAMES {
                    action = Action::Warp(self.places[self.index].grace);
                    self.phase = Phase::Warping {
                        frames: 0,
                        left: false,
                    };
                }
            }
            Phase::Warping { frames, left } => {
                *frames += 1;
                *left |= !in_world;
                let target = self.places[self.index].block.name();
                if *left && in_world && p.frame == target {
                    self.phase = Phase::Landed(0);
                } else if *frames >= GIVE_UP_FRAMES {
                    self.record(p, mapper, "warp did not land in the grace's block");
                    self.next();
                }
            }
            Phase::Landed(n) => {
                *n += 1;
                if *n >= LANDED_FRAMES {
                    let place = self.places[self.index];
                    if p.frame != place.block.name() || !in_world {
                        self.record(p, mapper, "left the grace's block before the move");
                        self.next();
                    } else {
                        action = Action::MoveBy([
                            place.pos[0] - p.local[0],
                            place.pos[1] + LIFT_M - p.local[1],
                            place.pos[2] - p.local[2],
                        ]);
                        self.phase = Phase::Placing(0);
                    }
                }
            }
            Phase::Placing(n) => {
                *n += 1;
                if *n >= MEASURE_AFTER {
                    self.record(p, mapper, "");
                    self.phase = Phase::Dwell(0);
                }
            }
            Phase::Dwell(n) => {
                *n += 1;
                if *n >= DWELL_FRAMES {
                    self.next();
                }
            }
        }
        self.sync();
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coords::LegacyConv;
    use crate::tracker::{RawSample, Tracker};

    /// A fake game: a player in a frame block at a local position.
    struct Game {
        tracker: Tracker,
        mapper: WorldMapper,
        block: i32,
        local: [f32; 3],
        loading: u32,
        ptr: usize,
    }

    impl Game {
        fn frame(&mut self) -> Position {
            if self.loading > 0 {
                self.loading -= 1;
                return self.tracker.no_player(1);
            }
            self.tracker.update(
                &RawSample {
                    unix_ms: 1,
                    player_ptr: self.ptr,
                    block: self.block,
                    previous_block: -1,
                    havok: self.local,
                    chunk: [0.0; 3],
                    debug_blocks: [-1, -1],
                    game: None,
                },
                &self.mapper,
            )
        }
    }

    fn stormveil_mapper() -> WorldMapper {
        WorldMapper::new(vec![LegacyConv {
            src: (10, 0, 0),
            src_pos: [0.0, 0.0, 0.0],
            dst: (60, 39, 39),
            dst_pos: [387.383, 273.608, -282.331],
        }])
    }

    #[test]
    fn visits_each_grace_and_measures_its_pixel() {
        let elleh = Place {
            grace: 61423600,
            block: BlockId::from_parts(60, 42, 36, 0),
            pos: [-40.7, 91.0, 79.3],
        };
        let stormveil = Place {
            grace: 100001,
            block: BlockId::from_parts(10, 0, 0, 0),
            pos: [-28.55, -1.76, -18.58],
        };
        let mut game = Game {
            tracker: Tracker::new(),
            mapper: stormveil_mapper(),
            block: elleh.block.0,
            local: [0.0; 3],
            loading: 0,
            ptr: 1,
        };
        let mut tour = Tour::new(vec![elleh, stormveil]);
        let mut warps = Vec::new();
        for _ in 0..10_000 {
            let p = game.frame();
            match tour.step(&p, &game.mapper.clone()) {
                Action::Warp(g) => {
                    // Land 100 m off the grace after a short load screen.
                    let place = [elleh, stormveil]
                        .into_iter()
                        .find(|pl| pl.grace == g)
                        .unwrap();
                    warps.push(g);
                    game.block = place.block.0;
                    game.local = [place.pos[0] + 100.0, place.pos[1], place.pos[2]];
                    game.loading = 20;
                    game.ptr += 1;
                }
                Action::MoveBy(d) => {
                    for i in 0..3 {
                        game.local[i] += d[i];
                    }
                }
                Action::Nothing => {}
            }
            if tour.is_done() {
                break;
            }
        }
        let r = tour.report();
        assert!(r.finished && r.passed, "{r:#?}");
        assert_eq!(warps, vec![61423600, 100001]);
        assert_eq!(r.places.len(), 2);
        let s = &r.places[1];
        assert_eq!(s.frame, "m10_00_00_00");
        let [x, y] = s.map.unwrap();
        assert!(
            (x - 3302.8).abs() < 0.1 && (y - 6828.9).abs() < 0.1,
            "{x} {y}"
        );
    }

    #[test]
    fn a_warp_that_never_lands_fails_the_grace() {
        let place = Place {
            grace: 1,
            block: BlockId::from_parts(60, 40, 40, 0),
            pos: [0.0; 3],
        };
        let mut game = Game {
            tracker: Tracker::new(),
            mapper: WorldMapper::default(),
            block: BlockId::from_parts(60, 42, 36, 0).0,
            local: [0.0; 3],
            loading: 0,
            ptr: 1,
        };
        let mut tour = Tour::new(vec![place]);
        for _ in 0..(SETTLE_FRAMES + GIVE_UP_FRAMES + 10) {
            let p = game.frame();
            tour.step(&p, &WorldMapper::default());
        }
        let r = tour.report();
        assert!(r.finished && !r.passed);
        assert!(r.places[0].note.contains("did not land"));
    }

    #[test]
    fn underground_grace_is_measured_on_the_underground_map() {
        let siofra = Place {
            grace: 120200,
            block: BlockId::from_parts(12, 2, 0, 0),
            pos: [1184.54, -619.219, 1909.859],
        };
        let mapper = WorldMapper::new(vec![LegacyConv {
            src: (12, 2, 0),
            src_pos: [1549.947, -301.49, 1910.793],
            dst: (60, 48, 39),
            dst_pos: [143.636, 116.941, 243.683],
        }]);
        let mut game = Game {
            tracker: Tracker::new(),
            mapper: mapper.clone(),
            block: BlockId::from_parts(60, 42, 36, 0).0,
            local: [0.0; 3],
            loading: 0,
            ptr: 1,
        };
        let mut tour = Tour::new(vec![siofra]);
        for _ in 0..10_000 {
            let p = game.frame();
            match tour.step(&p, &mapper) {
                Action::Warp(_) => {
                    game.block = siofra.block.0;
                    game.local = [siofra.pos[0] - 30.0, siofra.pos[1], siofra.pos[2]];
                    game.loading = 20;
                    game.ptr += 1;
                }
                Action::MoveBy(d) => (0..3).for_each(|i| game.local[i] += d[i]),
                Action::Nothing => {}
            }
            if tour.is_done() {
                break;
            }
        }
        let r = tour.report();
        assert!(r.passed, "{r:#?}");
        let s = &r.places[0];
        assert_eq!(s.map_name, Some(MapName::Underground));
        assert_eq!(s.expected_map_name, Some(MapName::Underground));
        let [x, y] = s.map.unwrap();
        assert!(
            (x - 5026.23).abs() < 0.05 && (y - 6285.25).abs() < 0.05,
            "{x} {y}"
        );
    }
}
