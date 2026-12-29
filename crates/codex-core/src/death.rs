//! Where the player last died (stage 51), for the waypoint that leads
//! back there.
//!
//! The DLL gives the [`Watch`] one [`Reading`] a frame: whether the player
//! has hit points left, where they are, and the game's own bloodstain (the
//! runes dropped: its block, its place in that block and the runes in it).
//! A death is the same player object's hit points falling to nothing, as
//! in the logbook. The watch tells the place only after the respawn, so
//! the player is no longer standing on it when it becomes a waypoint:
//!
//! - **The game's bloodstain**, when this death made a new one: it is
//!   where the game leaves the runes (the last safe ground, not the spot
//!   in the air or the water the player died at).
//! - **Else the place of death**, in the player's own world only (a death
//!   with no runes to drop). As a summon or an invader nothing is dropped
//!   and nothing is told: that death was in someone else's world.
//!
//! Who leaves the game while dead is dead again on the next load, and only
//! then respawns. That death was never seen, or was forgotten: a player
//! dead for [`LOADED_DEAD_MS`] at a known place from the load on counts as
//! one. Every other load has the hit points at once, or a moment later.

use crate::coords::{BlockId, Layer, MapName, WorldMapper, map_px};
use crate::tracker::{Position, Status};

/// Frames of a tracked position after the respawn before the place is
/// told: the new position is then the one the server holds.
pub const SETTLE_FRAMES: u32 = 60;
/// A death with no respawn this long after it is forgotten (the game was
/// left for the title screen).
pub const GIVE_UP_MS: u64 = 120_000;

/// A player with no hit points this long after a load, at a known place,
/// died before it.
pub const LOADED_DEAD_MS: u64 = 3_000;
/// A bloodstain this close to a death from before the load is taken for
/// that death's (map pixels, a metre each).
const STAIN_NEAR: f32 = 60.0;

/// A place to lead back to.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub map: MapName,
    /// Map pixel.
    pub x: f32,
    pub y: f32,
    /// Height in the game's metres.
    pub h: Option<f32>,
    /// The small dungeon it lies in (`m31_03`).
    pub dungeon: Option<String>,
    /// Runes lie there: the game's bloodstain, with runes in it.
    pub runes: bool,
}

/// A small dungeon's id for a block in one.
fn dungeon_of(layer: Layer, block: BlockId) -> Option<String> {
    (layer == Layer::Dungeon).then(|| format!("m{:02}_{:02}", block.area(), block.block()))
}

impl Spot {
    /// Where the player stands, if the position is known.
    pub fn at(position: &Position) -> Option<Spot> {
        let position = position.for_records();
        if position.status != Status::Tracking {
            return None;
        }
        let m = position.walking()?;
        let block = BlockId::parse(&position.block)?;
        Some(Spot {
            map: m.name,
            x: m.x,
            y: m.y,
            h: position.global.as_ref().map(|g| g.y),
            dungeon: dungeon_of(position.layer, block),
            runes: false,
        })
    }

    /// The place of a bloodstain, if its block can be placed on a map.
    pub fn of_stain(mapper: &WorldMapper, stain: &Stain) -> Option<Spot> {
        let block = BlockId(stain.block);
        if block.is_none() || !stain.pos.iter().all(|v| v.is_finite()) {
            return None;
        }
        let global = mapper.to_global(block, stain.pos)?;
        let layer = Layer::of(block, Some(&global));
        let map = MapName::walking(layer, &global)?;
        let [x, y] = map_px(map, &global)?;
        Some(Spot {
            map,
            x,
            y,
            h: Some(global.y),
            dungeon: dungeon_of(layer, block),
            // The game leaves a stain with nothing in it too.
            runes: stain.runes > 0,
        })
    }
}

/// The game's bloodstain (`GameDataMan`), when it has one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stain {
    pub block: i32,
    /// Metres within that block.
    pub pos: [f32; 3],
    pub runes: i32,
}

/// One frame with the player in the world.
#[derive(Clone, Copy, Debug)]
pub struct Reading<'a> {
    pub unix_ms: u64,
    /// The player object; a new one after a load.
    pub player: usize,
    /// Which character it is (any number that differs between characters).
    pub character: u64,
    pub alive: bool,
    /// The player is in their own world (not a summon or an invader).
    pub own_world: bool,
    pub position: &'a Position,
    pub stain: Option<Stain>,
}

#[derive(Clone, Debug)]
struct Died {
    since_ms: u64,
    character: u64,
    own_world: bool,
    spot: Option<Spot>,
    stain_before: Option<Stain>,
    /// The death was before the load: `stain_before` may be its own.
    loaded: bool,
}

/// What the watch keeps between frames.
#[derive(Debug, Default)]
pub struct Watch {
    /// The player object seen alive last frame (0: none).
    alive: usize,
    /// What the last frame with the player alive gave.
    spot: Option<Spot>,
    stain: Option<Stain>,
    own_world: bool,
    died: Option<Died>,
    /// A player with no hit points since the load: a death from before it,
    /// once it lasted (the player object, and what it would be told as).
    loaded_dead: Option<(usize, Died)>,
    settled: u32,
    /// Where the death told last was (for the log).
    died_at: Option<Spot>,
}

impl Watch {
    /// Where the death told last was (the bloodstain may lie elsewhere).
    pub fn died_at(&self) -> Option<&Spot> {
        self.died_at.as_ref()
    }

    /// One frame: the place to lead back to, once, after a death and the
    /// respawn from it.
    pub fn step(&mut self, r: &Reading, mapper: &WorldMapper) -> Option<Spot> {
        if self
            .died
            .as_ref()
            .is_some_and(|d| r.unix_ms.saturating_sub(d.since_ms) > GIVE_UP_MS)
        {
            self.died = None;
        }
        if !r.alive {
            self.settled = 0;
            if self.alive == r.player && self.alive != 0 {
                self.died = Some(Died {
                    since_ms: r.unix_ms,
                    character: r.character,
                    own_world: self.own_world,
                    spot: Spot::at(r.position).or_else(|| self.spot.take()),
                    stain_before: self.stain,
                    loaded: false,
                });
            } else if self.died.is_none() {
                self.dead_since_load(r);
            }
            self.alive = 0;
            return None;
        }
        self.loaded_dead = None;
        if self.died.is_some() {
            if r.position.for_records().status != Status::Tracking || r.position.settling {
                self.settled = 0;
                return None;
            }
            self.settled += 1;
            if self.settled < SETTLE_FRAMES {
                return None;
            }
        }
        // Alive: after a respawn, and every other frame.
        let died = self.died.take();
        self.settled = 0;
        self.alive = r.player;
        self.own_world = r.own_world;
        self.stain = r.stain;
        self.spot = Spot::at(r.position);
        let died = died.filter(|d| d.character == r.character)?;
        self.died_at = died.spot.clone();
        match r.stain.filter(|s| died.stain_before != Some(*s)) {
            Some(new) => Spot::of_stain(mapper, &new).or(died.spot),
            None => {
                let place = died.spot.filter(|_| died.own_world)?;
                let near = |s: &Spot| {
                    s.runes
                        && s.map == place.map
                        && (s.x - place.x).hypot(s.y - place.y) <= STAIN_NEAR
                };
                r.stain
                    .filter(|_| died.loaded)
                    .and_then(|s| Spot::of_stain(mapper, &s))
                    .filter(near)
                    .or(Some(place))
            }
        }
    }

    /// A frame with a player who was not seen alive and has no hit points.
    fn dead_since_load(&mut self, r: &Reading) {
        let known = r.position.for_records().status == Status::Tracking && !r.position.settling;
        let spot = Spot::at(r.position).filter(|_| known);
        match (&mut self.loaded_dead, spot) {
            (Some((player, d)), Some(_)) if *player == r.player && d.character == r.character => {
                if r.unix_ms.saturating_sub(d.since_ms) >= LOADED_DEAD_MS {
                    // Given up counting from here, not from the load.
                    d.since_ms = r.unix_ms;
                    self.died = self.loaded_dead.take().map(|(_, d)| d);
                }
            }
            (at, Some(spot)) => {
                *at = Some((
                    r.player,
                    Died {
                        since_ms: r.unix_ms,
                        character: r.character,
                        own_world: r.own_world,
                        spot: Some(spot),
                        stain_before: r.stain,
                        loaded: true,
                    },
                ));
            }
            (at, None) => *at = None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coords::Global;
    use crate::tracker::MapPoint;

    fn at(x: f32, y: f32) -> Position {
        Position {
            status: Status::Tracking,
            block: "m60_42_36_00".into(),
            global: Some(Global {
                grid_area: 60,
                x: 0.0,
                y: 90.0,
                z: 0.0,
            }),
            map: Some(MapPoint {
                name: MapName::Overworld,
                x,
                y,
                live: true,
            }),
            ..Position::with_status(Status::Tracking, 0)
        }
    }

    fn stain(x: f32, runes: i32) -> Stain {
        Stain {
            block: BlockId::from_parts(60, 42, 36, 0).0,
            pos: [x, 90.0, 0.0],
            runes,
        }
    }

    struct Game {
        watch: Watch,
        ms: u64,
        player: usize,
        character: u64,
        own_world: bool,
        stain: Option<Stain>,
    }

    impl Game {
        fn new() -> Game {
            Game {
                watch: Watch::default(),
                ms: 0,
                player: 1,
                character: 7,
                own_world: true,
                stain: None,
            }
        }

        fn frame(&mut self, alive: bool, position: &Position) -> Option<Spot> {
            self.ms += 16;
            let r = Reading {
                unix_ms: self.ms,
                player: self.player,
                character: self.character,
                alive,
                own_world: self.own_world,
                position,
                stain: self.stain,
            };
            self.watch.step(&r, &WorldMapper::default())
        }

        /// Alive at a place, dead there, respawned at `grace` with the
        /// bloodstain `after`: what the watch told.
        fn die(&mut self, grace: &Position, after: Option<Stain>) -> Vec<Spot> {
            let place = at(100.0, 200.0);
            let mut told = Vec::new();
            told.extend(self.frame(true, &place));
            for _ in 0..10 {
                told.extend(self.frame(false, &place));
            }
            self.player += 1;
            self.stain = after;
            // The load: no hit points yet, then no position yet.
            told.extend(self.frame(false, grace));
            let unsure = Position::with_status(Status::Unmapped, 0);
            told.extend(self.frame(true, &unsure));
            for _ in 0..SETTLE_FRAMES + 20 {
                told.extend(self.frame(true, grace));
            }
            told
        }
    }

    #[test]
    fn a_death_is_told_once_after_the_respawn_at_the_bloodstain() {
        let mut g = Game::new();
        let told = g.die(&at(900.0, 900.0), Some(stain(10.0, 500)));
        assert_eq!(told.len(), 1);
        let s = &told[0];
        assert!(s.runes);
        let want = Spot::of_stain(&WorldMapper::default(), &stain(10.0, 500)).unwrap();
        assert_eq!(*s, want);
        assert_eq!(s.h, Some(90.0));
        assert_eq!(s.dungeon, None);
    }

    #[test]
    fn nothing_is_told_before_the_respawn_or_for_a_load_without_death() {
        let mut g = Game::new();
        let place = at(100.0, 200.0);
        assert_eq!(g.frame(true, &place), None);
        for _ in 0..500 {
            assert_eq!(g.frame(false, &place), None);
        }
        // A new player object with no death before it.
        let mut g = Game::new();
        g.frame(true, &place);
        g.player += 1;
        g.stain = Some(stain(1.0, 1));
        for _ in 0..500 {
            assert_eq!(g.frame(true, &place), None);
        }
    }

    #[test]
    fn with_no_new_bloodstain_the_place_of_death_in_the_own_world_only() {
        // No runes to drop: the old stain (or none) stays.
        let mut g = Game::new();
        let told = g.die(&at(900.0, 900.0), None);
        assert_eq!(told.len(), 1);
        assert_eq!((told[0].x, told[0].y, told[0].runes), (100.0, 200.0, false));
        g.stain = Some(stain(5.0, 3));
        let told = g.die(&at(900.0, 900.0), Some(stain(5.0, 3)));
        assert_eq!((told[0].x, told[0].runes), (100.0, false));
        // As a summon: the own bloodstain stays as it was, nothing told.
        let mut g = Game::new();
        g.own_world = false;
        g.stain = Some(stain(5.0, 3));
        assert!(g.die(&at(900.0, 900.0), Some(stain(5.0, 3))).is_empty());
        // A new bloodstain is the player's own, wherever the game says
        // they are (Seamless Co-op).
        assert!(g.die(&at(900.0, 900.0), Some(stain(8.0, 40)))[0].runes);
        // A new one with nothing in it is a place of death.
        assert!(!g.die(&at(900.0, 900.0), Some(stain(9.0, 0)))[0].runes);
    }

    #[test]
    fn another_character_or_a_death_long_ago_is_nothing() {
        let place = at(100.0, 200.0);
        let mut g = Game::new();
        g.frame(true, &place);
        g.frame(false, &place);
        (g.player, g.character) = (2, 8);
        for _ in 0..SETTLE_FRAMES + 5 {
            assert_eq!(g.frame(true, &place), None);
        }
        let mut g = Game::new();
        g.frame(true, &place);
        g.frame(false, &place);
        g.player = 2;
        g.ms += GIVE_UP_MS;
        for _ in 0..SETTLE_FRAMES + 5 {
            assert_eq!(g.frame(true, &place), None);
        }
    }

    /// The game was left while dead: a new start loads the dead player,
    /// `dead_ms` long, then the respawn at the grace.
    fn load_dead(g: &mut Game, dead_ms: u64, after: Option<Stain>) -> Vec<Spot> {
        let (place, grace) = (at(100.0, 200.0), at(900.0, 900.0));
        let mut told = Vec::new();
        let unsure = Position::with_status(Status::Unmapped, 0);
        told.extend(g.frame(false, &unsure));
        for _ in 0..dead_ms / 16 {
            told.extend(g.frame(false, &place));
        }
        g.player += 1;
        g.stain = after;
        for _ in 0..SETTLE_FRAMES + 20 {
            told.extend(g.frame(true, &grace));
        }
        told
    }

    #[test]
    fn a_death_the_game_was_left_in_is_told_after_the_next_load() {
        // The respawn makes the bloodstain.
        let mut g = Game::new();
        g.stain = Some(stain(5.0, 3));
        let told = load_dead(&mut g, 13_500, Some(stain(10.0, 500)));
        let want = Spot::of_stain(&WorldMapper::default(), &stain(10.0, 500)).unwrap();
        assert_eq!(told, [want]);
        // No new one, and the old one lies far off: the place of death.
        let mut g = Game::new();
        g.stain = Some(stain(5.0, 3));
        let told = load_dead(&mut g, 13_500, Some(stain(5.0, 3)));
        assert_eq!(told.len(), 1);
        assert_eq!((told[0].x, told[0].y, told[0].runes), (100.0, 200.0, false));
        // Left for the title screen, and back long after the death.
        let mut g = Game::new();
        g.frame(true, &at(100.0, 200.0));
        g.frame(false, &at(100.0, 200.0));
        g.ms += GIVE_UP_MS * 2;
        g.player += 1;
        assert_eq!(load_dead(&mut g, 13_500, Some(stain(10.0, 500))).len(), 1);
        // As a summon nothing is told.
        let mut g = Game::new();
        g.own_world = false;
        assert!(load_dead(&mut g, 13_500, None).is_empty());
    }

    #[test]
    fn a_stain_made_before_the_load_is_the_deaths_when_it_lies_beside_it() {
        let made = Spot::of_stain(&WorldMapper::default(), &stain(10.0, 500)).unwrap();
        let mut place = at(made.x + 20.0, made.y);
        place.map.as_mut().unwrap().name = made.map;
        let mut g = Game::new();
        g.stain = Some(stain(10.0, 500));
        for _ in 0..500 {
            assert_eq!(g.frame(false, &place), None);
        }
        g.player += 1;
        let told: Vec<Spot> = (0..SETTLE_FRAMES + 20)
            .filter_map(|_| g.frame(true, &at(900.0, 900.0)))
            .collect();
        assert_eq!(told, [made]);
    }

    #[test]
    fn hit_points_that_come_late_in_a_load_are_no_death() {
        for ms in [0, 500, LOADED_DEAD_MS - 100] {
            let mut g = Game::new();
            assert!(load_dead(&mut g, ms, Some(stain(10.0, 500))).is_empty());
        }
    }

    #[test]
    fn a_death_in_a_place_apart_leaves_no_mark() {
        // The Grafted Scion kills most new characters.
        let mut chapel = at(2840.0, 6608.0);
        chapel.block = "m10_01_00_00".into();
        (chapel.inside, chapel.map, chapel.apart) = (chapel.map, None, true);
        assert!(chapel.walking().is_some());
        assert_eq!(Spot::at(&chapel), None);
        let mut g = Game::new();
        for alive in [true, false, false] {
            assert_eq!(g.frame(alive, &chapel), None);
        }
        g.player += 1;
        for _ in 0..SETTLE_FRAMES + 20 {
            assert_eq!(g.frame(true, &at(900.0, 900.0)), None);
        }
    }

    #[test]
    fn a_small_dungeon_is_named() {
        let cave = Position {
            block: "m31_03_00_00".into(),
            layer: Layer::Dungeon,
            map: None,
            inside: Some(MapPoint {
                name: MapName::Overworld,
                x: 1.0,
                y: 2.0,
                live: true,
            }),
            ..at(0.0, 0.0)
        };
        let s = Spot::at(&cave).unwrap();
        assert_eq!(s.dungeon.as_deref(), Some("m31_03"));
        assert!(crate::store::dungeon_id("m31_03").is_some());
    }
}
