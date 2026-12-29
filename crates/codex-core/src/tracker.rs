//! Turns raw per-frame readings from the game into a position for the page.
//!
//! The game's physics position uses a floating origin: `havok - chunk` is
//! the player's position in the coordinate frame of the block where they
//! last loaded in (title screen, death, resting, fast travel). The frame is
//! not stored anywhere we know of yet, so it is tracked here: it is set to
//! the player's block after every load. A load is recognised by any of:
//! the block reading as none, the player object being replaced, or the
//! chunk offset resetting to zero.
//!
//! Those signs miss some moves of the origin (the cutscene from the Chapel
//! of Anticipation to the Stranded Graveyard can keep the player object's
//! address and never shows a frame without a player). So every reading is
//! checked against the game's own position of the player, a block and the
//! metres within it ([`GamePos`]): when the two disagree for a few frames in
//! a row, the frame is anchored anew on the game's position, in the running
//! game, without any load. While they disagree the position counts as
//! unsure and is not drawn.

use serde::Serialize;

use crate::coords::{BlockId, Global, Layer, MapName, WorldMapper, map_px};

/// One reading of the main player, taken in the game's frame loop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawSample {
    pub unix_ms: u64,
    /// Address of the player object; changes when the game rebuilds it.
    pub player_ptr: usize,
    pub block: i32,
    /// The previously visited block (not the frame, see module docs).
    pub previous_block: i32,
    pub havok: [f32; 3],
    pub chunk: [f32; 3],
    /// Unidentified block IDs from `WorldChrMan`, kept for diagnosis.
    pub debug_blocks: [i32; 2],
    /// The game's own position of the player, when it could be read.
    pub game: Option<GamePos>,
}

/// The game's own position of the player (`PlayerIns`): the block it
/// counts the player in and the metres within that block. Independent of
/// the physics origin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamePos {
    pub block: i32,
    pub local: [f32; 3],
}

/// What the page should show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The DLL is loaded but the game has not started its world yet.
    Starting,
    /// Title screen or loading screen: no player in the world.
    NoPlayer,
    /// Position known and placed on a map.
    Tracking,
    /// Position known but the area has no conversion to a map.
    Unmapped,
    /// The game structures could not be found (likely a new game patch).
    Unsupported,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Position {
    pub status: Status,
    pub unix_ms: u64,
    /// Block the player stands in, e.g. `m60_42_36_00`.
    pub block: String,
    /// Block whose coordinate frame `local` is in.
    pub frame: String,
    /// True while the frame is a guess (the DLL started mid-game).
    pub frame_uncertain: bool,
    /// True while the position is being found anew: the physics origin
    /// moved, or the frame does not fit the game's own position. Nothing is
    /// drawn as live meanwhile; it ends by itself within a second.
    pub settling: bool,
    pub local: [f32; 3],
    pub global: Option<Global>,
    pub layer: Layer,
    /// Where to draw the player: on which map, and where on it.
    pub map: Option<MapPoint>,
    /// In a small dungeon (a cave, a catacomb: no map draws it), or in a
    /// place the game's own map shows nobody in (`apart`): where the player
    /// really is, as a pixel of the map of its grid. The walking paths go on
    /// in there; `map` keeps the last position outside.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside: Option<MapPoint>,
    /// In the Chapel of Anticipation, the arenas of the last fight or the
    /// Ancestor Spirits' grounds, which the game's rows only lead to
    /// ([`WorldMapper::to_global_or_back`]).
    #[serde(skip)]
    pub apart: bool,
    /// Raw values for diagnosis.
    pub debug: Debug,
}

/// A pixel on one map's image (level 0, one pixel per metre).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct MapPoint {
    /// The map the pixel is on.
    pub name: MapName,
    pub x: f32,
    pub y: f32,
    /// False when this is the last position on a map, shown while the
    /// player is in a dungeon or an area no map covers.
    pub live: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Debug {
    pub previous_block: String,
    pub havok: [f32; 3],
    pub chunk: [f32; 3],
    pub world_chr_man_blocks: [String; 2],
    pub loads_seen: u32,
    /// The game's own position: its block and the metres within it.
    pub game_block: String,
    pub game_local: Option<[f32; 3]>,
    /// Metres between the tracked position and the game's own (when both
    /// can be compared).
    pub game_error_m: Option<f32>,
    /// How often the frame was anchored anew on the game's position.
    pub reanchors: u32,
}

impl Position {
    pub fn with_status(status: Status, unix_ms: u64) -> Self {
        Position {
            status,
            unix_ms,
            block: BlockId::NONE.name(),
            frame: BlockId::NONE.name(),
            frame_uncertain: false,
            settling: false,
            local: [0.0; 3],
            global: None,
            layer: Layer::Overworld,
            map: None,
            inside: None,
            apart: false,
            debug: Debug::default(),
        }
    }

    /// The position as the records of a character take it (logbook, explored
    /// map, deaths): a place apart is on no map for them, as it was before
    /// the ways went on in there. A new character begins in one.
    pub fn for_records(&self) -> std::borrow::Cow<'_, Position> {
        if !self.apart {
            return std::borrow::Cow::Borrowed(self);
        }
        std::borrow::Cow::Owned(Position {
            status: Status::Unmapped,
            global: None,
            inside: None,
            apart: false,
            ..self.clone()
        })
    }

    /// Where the player stands for a walking path: the live point on a
    /// map, or the true place inside a small dungeon.
    pub fn walking(&self) -> Option<MapPoint> {
        self.map.filter(|m| m.live).or(self.inside)
    }
}

/// Metres the tracked position may be off the game's own before the frame
/// counts as not fitting (the game's own can lag a frame behind).
const FIT_M: f32 = 3.0;
/// Frames in a row of not fitting before the position counts as unsure,
/// for a misfit below [`GROSS_M`].
const UNSURE_AFTER: u32 = 3;
/// A misfit beyond this, or one that cannot be measured, makes the position
/// unsure at once.
const GROSS_M: f32 = 30.0;
/// Frames in a row of not fitting, with the game's position steady, before
/// the frame is anchored anew: 0.2 s at 60 frames a second.
const ANCHOR_AFTER: u32 = 12;
/// How well the anchor has to hold from frame to frame while counting.
const STEADY_M: f32 = 1.5;
/// A candidate frame block fits the game's position this well.
const SNAP_M: f32 = 1.0;
/// A move from one reading to the next that no walking, riding or falling
/// makes.
const JUMP_M: f32 = 60.0;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = sub(a, b);
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// Metres between two global positions; `None` across the two grids.
fn global_dist(a: &Global, b: &Global) -> Option<f32> {
    (a.grid_area == b.grid_area).then(|| dist([a.x, a.y, a.z], [b.x, b.y, b.z]))
}

#[derive(Default, Debug)]
pub struct Tracker {
    frame: Option<BlockId>,
    /// Added to `havok - chunk` to get the position in the frame block:
    /// zero when the physics origin is the frame block's own origin.
    offset: [f32; 3],
    frame_uncertain: bool,
    pending_load: bool,
    last_player_ptr: usize,
    last_chunk: [f32; 3],
    loads_seen: u32,
    /// Last live point on a map.
    last_map: Option<(MapName, [f32; 2])>,
    /// What the game's own position gave at the last reading: its block
    /// and `its metres - (havok - chunk)`, constant while the origin and
    /// the block stay.
    anchor: Option<(BlockId, [f32; 3])>,
    /// `havok - chunk` at the last reading.
    last_raw: Option<[f32; 3]>,
    /// Readings in a row at which the frame did not fit the game's position.
    misfit: u32,
    /// The origin moved where the frame cannot be compared with the game's
    /// position; kept until the frame is anchored anew.
    suspect: bool,
    reanchors: u32,
    /// What happened, for the log (taken with [`Tracker::take_notes`]).
    notes: Vec<String>,
}

impl Tracker {
    pub fn new() -> Self {
        Self {
            pending_load: true,
            ..Default::default()
        }
    }

    /// Call when no player exists (title screen, loading).
    pub fn no_player(&mut self, unix_ms: u64) -> Position {
        self.pending_load = true;
        Position::with_status(Status::NoPlayer, unix_ms)
    }

    /// Lines for the log about what the tracker did since the last call.
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// Test runs only: forgets the frame and takes `frame` instead, as if
    /// a move of the physics origin had been missed.
    pub fn force_frame(&mut self, frame: BlockId) {
        self.frame = Some(frame);
        self.offset = [0.0; 3];
        self.frame_uncertain = false;
        self.misfit = 0;
        self.suspect = false;
    }

    /// Whether the frame fits the game's own position (`None` when the
    /// two cannot be compared), and the metres between them.
    fn fits(
        frame: BlockId,
        local: [f32; 3],
        game: &GamePos,
        mapper: &WorldMapper,
    ) -> (Option<bool>, Option<f32>) {
        let block = BlockId(game.block);
        if frame == block {
            let e = dist(local, game.local);
            return (Some(e < FIT_M), Some(e));
        }
        match (
            mapper.to_global(frame, local),
            mapper.to_global(block, game.local),
        ) {
            (Some(t), Some(o)) => match global_dist(&t, &o) {
                Some(e) => (Some(e < FIT_M), Some(e)),
                // On the other grid: the frame is from before a load.
                None => (Some(false), None),
            },
            // The game's position can be placed, the tracked one cannot.
            (None, Some(_)) => (Some(false), None),
            _ => (None, None),
        }
    }

    /// Anchors the frame on the game's own position: on a block whose own
    /// origin fits (the player's block, the one before, the game's), else
    /// on the game's block with the offset its position gives.
    fn reanchor(&mut self, s: &RawSample, raw: [f32; 3], game: &GamePos, mapper: &WorldMapper) {
        let block = BlockId(game.block);
        let anchor = sub(game.local, raw);
        let own = mapper.to_global(block, game.local);
        let snapped = [BlockId(s.block), BlockId(s.previous_block), block]
            .into_iter()
            .filter(|f| !f.is_none())
            .find(|&f| {
                if f == block {
                    return dist(raw, game.local) < SNAP_M;
                }
                match (mapper.to_global(f, raw), &own) {
                    (Some(t), Some(o)) => global_dist(&t, o).is_some_and(|e| e < SNAP_M),
                    _ => false,
                }
            });
        let before = self.frame.map_or("none".to_string(), |f| f.name());
        (self.frame, self.offset) = match snapped {
            Some(f) => (Some(f), [0.0; 3]),
            None => (Some(block), anchor),
        };
        self.frame_uncertain = false;
        self.misfit = 0;
        self.suspect = false;
        self.reanchors += 1;
        self.notes.push(format!(
            "tracker: the frame {before} did not fit the game's position ({} {:?}): the frame is \
             now {} with offset {:?} (block {}, previous {}, havok - chunk {:?})",
            block.name(),
            game.local,
            self.frame.map_or("none".to_string(), |f| f.name()),
            self.offset,
            BlockId(s.block).name(),
            BlockId(s.previous_block).name(),
            raw,
        ));
    }

    pub fn update(&mut self, s: &RawSample, mapper: &WorldMapper) -> Position {
        let block = BlockId(s.block);
        if block.is_none() {
            return self.no_player(s.unix_ms);
        }
        let chunk_reset = s.chunk == [0.0; 3] && self.last_chunk != [0.0; 3];
        let new_player = self.last_player_ptr != 0 && s.player_ptr != self.last_player_ptr;
        if self.pending_load || new_player || chunk_reset {
            let first_ever = self.frame.is_none() && self.loads_seen == 0;
            self.frame = Some(block);
            self.offset = [0.0; 3];
            // A first reading that already has a previous block means the DLL
            // started mid-game: the player may not have loaded in at this
            // block. Still the best guess until the game's own position
            // confirms or corrects it.
            self.frame_uncertain = first_ever && !BlockId(s.previous_block).is_none();
            self.pending_load = false;
            self.loads_seen += 1;
            self.misfit = 0;
            self.suspect = false;
            self.anchor = None;
            self.last_raw = None;
        }
        self.last_player_ptr = s.player_ptr;
        self.last_chunk = s.chunk;

        let raw = sub(s.havok, s.chunk);
        // A height of exactly zero is the game's own position not set yet
        // (seen for a fraction of a second after a move onto new ground,
        // longer in the pit before Highroad Cave): not a position to
        // anchor on.
        let game = s
            .game
            .filter(|g| !BlockId(g.block).is_none() && g.local[1] != 0.0);
        let mut settling = false;
        let mut game_error_m = None;
        if let Some(g) = &game {
            let game_block = BlockId(g.block);
            let anchor = sub(g.local, raw);
            let frame = self.frame.unwrap_or(block);
            let (fits, error) = Self::fits(frame, add(raw, self.offset), g, mapper);
            game_error_m = error;
            let steady = self
                .anchor
                .is_some_and(|(b, a)| b == game_block && dist(a, anchor) < STEADY_M);
            let fits = fits.unwrap_or_else(|| {
                // Nothing to compare with: the origin has moved when the
                // game's position shifts against the physics one within a
                // block, or when the physics position jumps.
                let moved = match self.anchor {
                    Some((b, a)) if b == game_block => dist(a, anchor) >= FIT_M,
                    _ => self.last_raw.is_some_and(|r| dist(r, raw) > JUMP_M),
                };
                self.suspect |= moved;
                !self.suspect
            });
            if fits {
                self.misfit = 0;
                self.suspect = false;
                if error.is_some() {
                    self.frame_uncertain = false;
                }
            } else {
                self.misfit = if steady || self.misfit == 0 {
                    self.misfit + 1
                } else {
                    1
                };
                if self.misfit >= ANCHOR_AFTER {
                    self.reanchor(s, raw, g, mapper);
                    let frame = self.frame.unwrap_or(block);
                    game_error_m = Self::fits(frame, add(raw, self.offset), g, mapper).1;
                } else {
                    // A small misfit may be the game's position lagging a
                    // frame; a gross one is never that.
                    settling = self.misfit >= UNSURE_AFTER || error.is_none_or(|e| e > GROSS_M);
                }
            }
            self.anchor = Some((game_block, anchor));
        }
        self.last_raw = Some(raw);

        let frame = self.frame.unwrap_or(block);
        let local = add(raw, self.offset);
        // Unsure: no position at all rather than one in the wrong place.
        let placed = mapper.to_global(frame, local).filter(|_| !settling);
        // Only while the game too counts the player in that block: the frame
        // of the Chapel can outlast the cutscene that leaves it.
        let back = (placed.is_none() && !settling && frame == block)
            .then(|| mapper.to_global_or_back(frame, local))
            .flatten();
        let apart = back.is_some();
        let global = placed.or(back);
        let layer = Layer::of(block, global.as_ref());
        let live = global.as_ref().filter(|_| !apart).and_then(|g| {
            let name = MapName::of(layer, g)?;
            Some((name, map_px(name, g)?))
        });
        if live.is_some() {
            self.last_map = live;
        }
        let map = live.or(self.last_map).map(|(name, [x, y])| MapPoint {
            name,
            x,
            y,
            live: live.is_some(),
        });
        // A small dungeon: no map shows it, its frame is a true place. So is
        // a place apart.
        let inside = global
            .as_ref()
            .filter(|_| apart || layer == Layer::Dungeon)
            .and_then(|g| {
                let name = MapName::walking(layer, g)?;
                let [x, y] = map_px(name, g)?;
                Some(MapPoint {
                    name,
                    x,
                    y,
                    live: true,
                })
            });
        Position {
            status: if global.is_some() {
                Status::Tracking
            } else {
                Status::Unmapped
            },
            unix_ms: s.unix_ms,
            block: block.name(),
            frame: frame.name(),
            frame_uncertain: self.frame_uncertain,
            settling,
            local,
            layer,
            global,
            map,
            inside,
            apart,
            debug: Debug {
                previous_block: BlockId(s.previous_block).name(),
                havok: s.havok,
                chunk: s.chunk,
                world_chr_man_blocks: [
                    BlockId(s.debug_blocks[0]).name(),
                    BlockId(s.debug_blocks[1]).name(),
                ],
                loads_seen: self.loads_seen,
                game_block: game.map_or(BlockId::NONE.name(), |g| BlockId(g.block).name()),
                game_local: game.map(|g| g.local),
                game_error_m,
                reanchors: self.reanchors,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(a: u8, x: u8, z: u8) -> i32 {
        BlockId::from_parts(a, x, z, 0).0
    }

    fn sample(block: i32, prev: i32, havok: [f32; 3], chunk: [f32; 3]) -> RawSample {
        RawSample {
            unix_ms: 1,
            player_ptr: 0x1000,
            block,
            previous_block: prev,
            havok,
            chunk,
            debug_blocks: [-1, -1],
            game: None,
        }
    }

    #[test]
    fn frame_is_the_block_at_load_and_survives_tile_crossing() {
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        // Load in at m60_42_36, chunk zero.
        let p = t.update(
            &sample(b(60, 42, 36), -1, [-46.4, 92.4, 81.6], [0.0; 3]),
            &m,
        );
        assert_eq!(p.frame, "m60_42_36_00");
        assert_eq!(p.status, Status::Tracking);
        // Walk north into m60_42_37; physics re-centred (chunk changed).
        let p = t.update(
            &sample(
                b(60, 42, 37),
                b(60, 42, 36),
                [8.7, 7.1, 16.5],
                [40.0, -88.0, -112.0],
            ),
            &m,
        );
        assert_eq!(p.frame, "m60_42_36_00");
        let g = p.global.unwrap();
        assert!((g.z - (36.0 * 256.0 + 128.5)).abs() < 0.01);
    }

    #[test]
    fn frame_does_not_follow_previous_block_field() {
        // Entering a cave reports the tile just left as previous block, but
        // the frame stays the load tile.
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        t.update(&sample(b(60, 42, 36), -1, [0.0; 3], [0.0; 3]), &m);
        t.update(
            &sample(b(60, 42, 37), b(60, 42, 36), [1.0; 3], [8.0, 0.0, 8.0]),
            &m,
        );
        let p = t.update(
            &sample(b(31, 3, 0), b(60, 42, 37), [1.0; 3], [48.0, -112.0, -240.0]),
            &m,
        );
        assert_eq!(p.frame, "m60_42_36_00");
    }

    #[test]
    fn loading_screen_then_new_block_resets_frame() {
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        t.update(&sample(b(60, 42, 36), -1, [0.0; 3], [0.0; 3]), &m);
        t.update(&sample(b(60, 42, 36), -1, [0.0; 3], [16.0, 0.0, 16.0]), &m);
        let p = t.update(&sample(-1, -1, [0.0; 3], [0.0; 3]), &m);
        assert_eq!(p.status, Status::NoPlayer);
        let p = t.update(&sample(b(60, 43, 36), -1, [5.0, 0.0, 5.0], [0.0; 3]), &m);
        assert_eq!(p.frame, "m60_43_36_00");
    }

    #[test]
    fn replaced_player_object_counts_as_load() {
        // The cutscene from the Chapel to the Stranded Graveyard showed no
        // empty block in between; a new player object must still reset.
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        t.update(&sample(b(10, 1, 0), -1, [0.0; 3], [0.0; 3]), &m);
        t.update(&sample(b(10, 1, 0), -1, [0.0; 3], [32.0, -32.0, 176.0]), &m);
        let mut s = sample(
            b(18, 0, 0),
            b(10, 1, 0),
            [-1.3, 6.0, 5.6],
            [88.0, -24.0, 32.0],
        );
        s.player_ptr = 0x2000;
        let p = t.update(&s, &m);
        assert_eq!(p.frame, "m18_00_00_00");
    }

    #[test]
    fn chunk_reset_counts_as_load() {
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        t.update(&sample(b(10, 1, 0), -1, [0.0; 3], [0.0; 3]), &m);
        t.update(&sample(b(10, 1, 0), -1, [0.0; 3], [32.0, -32.0, 176.0]), &m);
        let p = t.update(&sample(b(18, 0, 0), b(10, 1, 0), [1.0; 3], [0.0; 3]), &m);
        assert_eq!(p.frame, "m18_00_00_00");
    }

    #[test]
    fn dungeon_keeps_the_last_overworld_point() {
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        let p = t.update(&sample(b(60, 42, 36), -1, [10.0, 0.0, 20.0], [0.0; 3]), &m);
        let outside = p.map.unwrap();
        assert!(outside.live);
        assert_eq!(p.layer, Layer::Overworld);
        // Walk into a cave: same frame, no load screen.
        let p = t.update(
            &sample(
                b(31, 3, 0),
                b(60, 42, 36),
                [60.0, -30.0, 90.0],
                [8.0, 0.0, 8.0],
            ),
            &m,
        );
        assert_eq!(p.layer, Layer::Dungeon);
        assert_eq!(p.status, Status::Tracking);
        let last = p.map.unwrap();
        assert!(!last.live);
        assert_eq!((last.x, last.y), (outside.x, outside.y));
        // The true place inside goes beside it, on the map of the cave's
        // grid: 42 m east and 62 m north of where the player was (the
        // physics position less the chunk's origin), for the paths.
        let inside = p.inside.expect("the place inside");
        assert!(inside.live && inside.name == MapName::Overworld);
        assert!((inside.x - (outside.x + 42.0)).abs() < 0.01, "{inside:?}");
        assert!((inside.y - (outside.y - 62.0)).abs() < 0.01, "{inside:?}");
        assert_eq!(p.walking(), Some(inside));
        // Back outside: live again, at the new place; nothing inside.
        let p = t.update(
            &sample(b(60, 42, 36), -1, [30.0, 0.0, 20.0], [0.0, 0.0, 0.0]),
            &m,
        );
        assert!(p.map.unwrap().live && p.inside.is_none());
        assert_eq!(p.walking(), p.map);
    }

    #[test]
    fn unmapped_area_is_reported() {
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        let p = t.update(&sample(b(10, 1, 0), -1, [0.0; 3], [0.0; 3]), &m);
        assert_eq!(p.status, Status::Unmapped);
        assert!(p.global.is_none());
        assert!(p.map.is_none());
    }

    /// The Stranded Graveyard's rows of the game's conversion table.
    fn graveyard() -> WorldMapper {
        WorldMapper::new(vec![crate::coords::LegacyConv {
            src: (18, 0, 0),
            src_pos: [-1.0, -1.0, 2.0],
            dst: (60, 42, 36),
            dst_pos: [146.0, 15.0, -100.0],
        }])
    }

    /// The game's rows round the Chapel of Anticipation, and the graveyard's.
    fn with_the_chapel() -> WorldMapper {
        let row = |src, src_pos, dst, dst_pos| crate::coords::LegacyConv {
            src,
            src_pos,
            dst,
            dst_pos,
        };
        let mut rows = graveyard().rows().to_vec();
        rows.push(row((10, 0, 0), [0.0; 3], (60, 34, 40), [-28.0, 80.0, 28.0]));
        rows.push(row((10, 0, 0), [-514.0, 28.0, 200.0], (10, 1, 0), [0.0; 3]));
        WorldMapper::new(rows)
    }

    #[test]
    fn a_new_character_in_the_chapel_is_placed_for_the_ways_and_not_for_the_records() {
        let m = with_the_chapel();
        let mut t = Tracker::new();
        let start = sample(b(10, 1, 0), -1, [-33.55, 39.08, -179.28], [0.0; 3]);
        let p = t.update(&start, &m);
        assert_eq!((p.status, p.apart), (Status::Tracking, true));
        // On no map of the game, as in a cave: the ways go on in there.
        assert!(p.map.is_none());
        let at = p.walking().unwrap();
        assert_eq!((Some(at), at.name), (p.inside, MapName::Overworld));
        assert_eq!(p.layer, Layer::Overworld);
        // What is written down of it is what was written down before: the
        // reading of a mapper that has no row for the place.
        let before = Tracker::new().update(&start, &graveyard());
        assert_eq!(before.status, Status::Unmapped);
        assert_eq!(*p.for_records(), before);
        // The cutscene to the graveyard, with the frame still the Chapel's:
        // never a place in there from the graveyard's metres.
        let after = sample(
            b(60, 42, 36),
            b(18, 0, 0),
            [-15.492483, 4.354681, 22.41468],
            [208.0, -96.0, -112.0],
        );
        let p = t.update(&after, &m);
        assert_eq!(
            (p.status, p.frame.as_str()),
            (Status::Unmapped, "m10_01_00_00")
        );
        assert!(p.global.is_none() && p.walking().is_none() && !p.apart);
    }

    #[test]
    fn a_visit_to_the_chapel_keeps_the_last_place_outside() {
        let m = with_the_chapel();
        let mut t = Tracker::new();
        let out = t.update(
            &sample(b(60, 42, 36), -1, [-46.0, 92.0, 80.0], [0.0; 3]),
            &m,
        );
        assert!(out.map.unwrap().live && !out.apart);
        assert_eq!(*out.for_records(), out);
        t.no_player(1);
        let p = t.update(
            &sample(b(10, 1, 0), -1, [-33.0, 39.0, -179.0], [0.0; 3]),
            &m,
        );
        let kept = MapPoint {
            live: false,
            ..out.map.unwrap()
        };
        assert_eq!((p.map, p.apart), (Some(kept), true));
        assert!(p.walking().is_some_and(|w| w.live));
        let r = p.for_records();
        assert_eq!(
            (r.status, r.map, r.walking()),
            (Status::Unmapped, Some(kept), None)
        );
    }

    fn with_game(mut s: RawSample, block: i32, local: [f32; 3]) -> RawSample {
        s.game = Some(GamePos { block, local });
        s
    }

    /// The state seen in a player's game on 2026-12-11 (`/api/position`):
    /// a new character, the Chapel of Anticipation, the cutscene to the
    /// Stranded Graveyard, the walk out to the Church of Elleh, and the
    /// frame still the chapel's after one load seen.
    fn stuck_after_the_tutorial() -> (Tracker, RawSample) {
        let mut t = Tracker::new();
        let m = graveyard();
        let p = t.update(
            &sample(b(10, 1, 0), -1, [-33.55, 39.08, -179.28], [0.0; 3]),
            &m,
        );
        assert_eq!((p.frame.as_str(), p.debug.loads_seen), ("m10_01_00_00", 1));
        let s = sample(
            b(60, 42, 36),
            b(18, 0, 0),
            [-15.492483, 4.354681, 22.41468],
            [208.0, -96.0, -112.0],
        );
        (t, s)
    }

    #[test]
    fn the_state_after_the_tutorial_without_the_games_position_stays_unmapped() {
        // What 0.4.0 did, and what happens when the game's own position
        // cannot be read.
        let (mut t, s) = stuck_after_the_tutorial();
        let p = t.update(&s, &graveyard());
        assert_eq!(
            (p.status, p.frame.as_str()),
            (Status::Unmapped, "m10_01_00_00")
        );
        assert_eq!(p.local, [-223.49248, 100.35468, 134.41468]);
        assert!(!p.settling);
    }

    #[test]
    fn the_state_after_the_tutorial_recovers_while_standing() {
        let m = graveyard();
        let (mut t, s) = stuck_after_the_tutorial();
        // The origin is the graveyard's: the physics position, through
        // its conversion row, is this place in the Elleh tile, which is
        // what the game holds as the player's own position there.
        let own = [
            -223.49248 + 1.0 + 146.0,
            100.35468 + 1.0 + 15.0,
            134.41468 - 2.0 - 100.0,
        ];
        let s = with_game(s, b(60, 42, 36), own);
        let mut shown = Vec::new();
        for i in 0..ANCHOR_AFTER {
            let mut s = s;
            s.unix_ms = 1000 + i as u64 * 16;
            let p = t.update(&s, &m);
            shown.push((p.status, p.settling));
            if i + 1 < ANCHOR_AFTER {
                // Until then: said to be settling, nothing drawn.
                assert_eq!((p.status, p.settling), (Status::Unmapped, true));
                assert!(p.global.is_none() && p.map.is_none());
            }
        }
        // 12 readings: 0.2 s at 60 frames a second, 0.4 s at 30.
        let p = t.update(&s, &m);
        assert_eq!(
            (p.status, p.settling),
            (Status::Tracking, false),
            "{shown:?}"
        );
        // The frame is the graveyard's, as after a load seen there.
        assert_eq!(
            (p.frame.as_str(), p.frame_uncertain),
            ("m18_00_00_00", false)
        );
        assert_eq!(p.local, [-223.49248, 100.35468, 134.41468]);
        let g = p.global.unwrap();
        assert!((g.x - (42.0 * 256.0 + own[0])).abs() < 0.01);
        assert!((g.y - own[1]).abs() < 0.01);
        assert!((g.z - (36.0 * 256.0 + own[2])).abs() < 0.01);
        let pt = p.map.unwrap();
        assert!(pt.live && pt.name == MapName::Overworld);
        // No load: the same one as before.
        assert_eq!((p.debug.loads_seen, p.debug.reanchors), (1, 1));
        assert!(p.debug.game_error_m.unwrap() < 0.01);
    }

    #[test]
    fn the_state_after_the_tutorial_recovers_while_walking_and_tracks_on() {
        let m = graveyard();
        let (mut t, s) = stuck_after_the_tutorial();
        let own = [-76.49248, 116.35468, 32.41468];
        // Walking east at 6 m/s, the game's position one frame behind.
        let at = |i: u32| {
            let dx = i as f32 * 0.1;
            let mut s = s;
            s.havok[0] += dx;
            with_game(s, b(60, 42, 36), [own[0] + dx - 0.1, own[1], own[2]])
        };
        let mut i = 0;
        let p = loop {
            let p = t.update(&at(i), &m);
            i += 1;
            if p.status == Status::Tracking {
                break p;
            }
            assert!(i <= ANCHOR_AFTER, "not recovered while walking");
        };
        assert_eq!(p.frame, "m18_00_00_00");
        // On into the next tile east, through a re-centre of the physics:
        // tracked from the graveyard's frame as after a load there.
        for k in 0..2000 {
            let dx = (i + k) as f32 * 0.1;
            let east = own[0] + dx > 128.0;
            let mut s = s;
            s.block = if east { b(60, 43, 36) } else { b(60, 42, 36) };
            s.previous_block = if east { b(60, 42, 36) } else { b(18, 0, 0) };
            s.havok[0] += dx - if east { 128.0 } else { 0.0 };
            s.chunk[0] -= if east { 128.0 } else { 0.0 };
            let own_x = own[0] + dx - 0.1 - if east { 256.0 } else { 0.0 };
            let p = t.update(&with_game(s, s.block, [own_x, own[1], own[2]]), &m);
            assert_eq!(
                (p.status, p.settling, p.frame.as_str(), p.debug.reanchors),
                (Status::Tracking, false, "m18_00_00_00", 1)
            );
            assert!(p.debug.game_error_m.unwrap() < 0.2);
        }
    }

    #[test]
    fn an_origin_that_is_no_blocks_own_is_anchored_with_an_offset() {
        // The same state, but the game's position fits none of the blocks'
        // origins (the origin of a block left long ago): the frame is the
        // game's block, with the offset its position gives.
        let m = graveyard();
        let (mut t, s) = stuck_after_the_tutorial();
        let own = [-40.7, 91.0, 79.3];
        let s = with_game(s, b(60, 42, 36), own);
        let mut p = t.update(&s, &m);
        for _ in 0..ANCHOR_AFTER {
            p = t.update(&s, &m);
        }
        assert_eq!(
            (p.status, p.frame.as_str()),
            (Status::Tracking, "m60_42_36_00")
        );
        for k in 0..3 {
            assert!((p.local[k] - own[k]).abs() < 0.001);
        }
        // A step on: the offset holds.
        let mut s2 = s;
        s2.havok[2] += 5.0;
        s2.game.as_mut().unwrap().local[2] += 5.0;
        let p = t.update(&s2, &m);
        assert!((p.local[2] - (own[2] + 5.0)).abs() < 0.001 && !p.settling);
    }

    #[test]
    fn a_game_position_with_no_height_is_not_anchored_on() {
        // As in the pit before Highroad Cave (a scripted walk, stage 21):
        // the game gave the block and the metres across, with the height
        // exactly zero, for longer than the anchoring waits.
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        let at = [87.1, 101.25, 6.9];
        let s = with_game(sample(b(60, 43, 39), -1, at, [0.0; 3]), b(60, 43, 39), at);
        let before = t.update(&s, &m);
        assert_eq!(before.status, Status::Tracking);
        let unset = with_game(s, b(60, 43, 39), [87.1, 0.0, 6.9]);
        let mut p = t.update(&unset, &m);
        for _ in 0..2 * ANCHOR_AFTER {
            p = t.update(&unset, &m);
        }
        assert_eq!((p.status, p.settling), (Status::Tracking, false));
        assert_eq!(p.global, before.global);
        assert!(t.take_notes().is_empty());
    }

    #[test]
    fn the_cutscene_to_the_graveyard_as_recorded_in_a_test_run() {
        // Recorded in a scripted run: in the
        // chapel, the death, frames without a player, a new player object
        // in the graveyard; later the tracker given the chapel's frame
        // again there, after the physics re-centred.
        let m = graveyard();
        let mut t = Tracker::new();
        let chapel = with_game(
            sample(b(10, 1, 0), -1, [-33.55, 39.083103, -179.28], [0.0; 3]),
            b(10, 1, 0),
            [-33.55, 39.083103, -179.28],
        );
        let p = t.update(&chapel, &m);
        // The chapel has no place on the map: said so, not "settling".
        assert_eq!((p.status, p.settling), (Status::Unmapped, false));
        t.no_player(2);
        let mut arrived = with_game(
            sample(b(18, 0, 0), -1, [-57.27, 6.0020847, 21.6], [0.0; 3]),
            b(18, 0, 0),
            [-57.27, 6.0020847, 21.6],
        );
        arrived.player_ptr = 0x2000;
        let p = t.update(&arrived, &m);
        assert_eq!(
            (p.status, p.frame.as_str()),
            (Status::Tracking, "m18_00_00_00")
        );
        let before = p.global.unwrap();
        let mut later = with_game(
            sample(b(18, 0, 0), -1, [-1.27, 6.0020847, 5.6], [56.0, 0.0, -16.0]),
            b(18, 0, 0),
            [-57.27, 6.0020847, 21.6],
        );
        later.player_ptr = 0x2000;
        assert_eq!(t.update(&later, &m).global, Some(before));
        t.force_frame(BlockId(b(10, 1, 0)));
        let mut p = t.update(&later, &m);
        for _ in 1..ANCHOR_AFTER {
            assert_eq!((p.status, p.settling), (Status::Unmapped, true));
            p = t.update(&later, &m);
        }
        assert_eq!(
            (p.status, p.frame.as_str()),
            (Status::Tracking, "m18_00_00_00")
        );
        assert_eq!(p.global, Some(before));
    }

    #[test]
    fn a_frame_that_fits_the_games_position_is_kept() {
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        // Loaded in at m60_42_36, walked north into m60_42_37: the game
        // counts the metres within the new tile, a frame behind.
        t.update(
            &with_game(
                sample(b(60, 42, 36), -1, [-46.4, 92.4, 81.6], [0.0; 3]),
                b(60, 42, 36),
                [-46.4, 92.4, 81.6],
            ),
            &m,
        );
        for i in 0..40 {
            let z = 16.5 + i as f32 * 0.3;
            let p = t.update(
                &with_game(
                    sample(
                        b(60, 42, 37),
                        b(60, 42, 36),
                        [8.7, 7.1, z],
                        [40.0, -88.0, -112.0],
                    ),
                    b(60, 42, 37),
                    [-31.3, 95.1, z + 112.0 - 256.0 - 0.3],
                ),
                &m,
            );
            assert_eq!(
                (p.status, p.settling, p.frame.as_str()),
                (Status::Tracking, false, "m60_42_36_00")
            );
            assert!(p.debug.game_error_m.unwrap() < 0.31);
            assert_eq!(p.debug.reanchors, 0);
        }
    }

    #[test]
    fn a_wrong_frame_is_never_drawn_and_is_anchored_anew_without_a_load() {
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        let here = with_game(
            sample(b(60, 42, 36), -1, [-30.0, 92.0, 60.0], [16.0, 0.0, 16.0]),
            b(60, 42, 36),
            [-46.0, 92.0, 44.0],
        );
        let before = t.update(&here, &m);
        assert_eq!(before.status, Status::Tracking);
        // A frame kilometres off, as after a missed move of the origin.
        t.force_frame(BlockId(b(60, 40, 40)));
        let mut n = 0;
        let after = loop {
            let p = t.update(&here, &m);
            n += 1;
            if p.status == Status::Tracking {
                break p;
            }
            // Unsure: said so, and nothing live on the map.
            assert!(p.settling && p.global.is_none());
            assert!(p.map.is_some_and(|pt| !pt.live));
            assert!(n < 60, "never anchored anew");
        };
        // Within a second at any frame rate a game runs at.
        assert_eq!(n, ANCHOR_AFTER);
        assert_eq!(after.frame, "m60_42_36_00");
        assert_eq!(after.global, before.global);
        assert_eq!(
            (after.debug.loads_seen, after.debug.reanchors),
            (before.debug.loads_seen, 1)
        );
        assert_eq!(t.take_notes().len(), 1);
    }

    #[test]
    fn a_short_misfit_does_not_move_the_frame() {
        // The character is moved 40 m in one frame (the self-test's hops)
        // and the game's own position follows a few frames later.
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        let at = |x: f32, gx: f32| {
            with_game(
                sample(b(60, 42, 36), -1, [x, 92.0, 60.0], [0.0; 3]),
                b(60, 42, 36),
                [gx, 92.0, 60.0],
            )
        };
        t.update(&at(0.0, 0.0), &m);
        for _ in 0..5 {
            let p = t.update(&at(40.0, 0.0), &m);
            assert!(p.settling && p.global.is_none());
        }
        let p = t.update(&at(40.0, 40.0), &m);
        assert_eq!(
            (p.status, p.settling, p.debug.reanchors),
            (Status::Tracking, false, 0)
        );
        assert_eq!(p.local, [40.0, 92.0, 60.0]);
    }

    #[test]
    fn an_unsteady_game_position_never_anchors() {
        // The game's own position stands still while the character moves
        // (a stale value): the count starts over at every reading, so the
        // frame is not anchored on it.
        let m = WorldMapper::default();
        let mut t = Tracker::new();
        for i in 0..200 {
            let x = i as f32 * 2.0;
            let p = t.update(
                &with_game(
                    sample(b(60, 42, 36), -1, [x, 92.0, 60.0], [0.0; 3]),
                    b(60, 42, 36),
                    [0.0, 92.0, 60.0],
                ),
                &m,
            );
            assert_eq!((p.frame.as_str(), p.debug.reanchors), ("m60_42_36_00", 0));
            // Far apart: unsure rather than one of the two.
            assert_eq!(p.settling, x > GROSS_M);
        }
    }

    #[test]
    fn the_games_position_confirms_a_guessed_frame() {
        let m = graveyard();
        let mut t = Tracker::new();
        // The DLL started mid-game, in the cave under the graveyard, with
        // the origin still the overworld tile's the player loaded in at.
        let raw = [-80.0, 60.0, 20.0];
        let s = sample(b(18, 0, 0), b(60, 42, 36), raw, [0.0; 3]);
        let p = t.update(&s, &m);
        assert!(p.frame_uncertain);
        assert_eq!(p.frame, "m18_00_00_00");
        // The game says where: m18 metres that the frame m18 does not give.
        let own = [
            raw[0] - 146.0 - 1.0,
            raw[1] - 15.0 - 1.0,
            raw[2] + 100.0 + 2.0,
        ];
        let s = with_game(s, b(18, 0, 0), own);
        let mut last = t.update(&s, &m);
        for _ in 0..ANCHOR_AFTER {
            last = t.update(&s, &m);
        }
        assert_eq!(
            (last.status, last.frame_uncertain, last.frame.as_str()),
            (Status::Tracking, false, "m60_42_36_00")
        );
        assert_eq!(last.local, raw);
    }

    #[test]
    fn a_jump_into_a_block_without_a_conversion_drops_the_old_frame() {
        // From Limgrave into the Chapel of Anticipation (no conversion to
        // the map) with nothing that looks like a load: the physics
        // position jumps, so the Limgrave frame must not be kept.
        let m = graveyard();
        let mut t = Tracker::new();
        let limgrave = with_game(
            sample(b(60, 42, 36), -1, [-46.0, 92.0, 80.0], [0.0; 3]),
            b(60, 42, 36),
            [-46.0, 92.0, 80.0],
        );
        assert_eq!(t.update(&limgrave, &m).status, Status::Tracking);
        let chapel = with_game(
            sample(b(10, 1, 0), b(60, 42, 36), [-33.0, 39.0, -179.0], [0.0; 3]),
            b(10, 1, 0),
            [-33.0, 39.0, -179.0],
        );
        let mut p = t.update(&chapel, &m);
        for _ in 0..ANCHOR_AFTER {
            // Never a live point in Limgrave from the chapel's metres.
            assert!(p.global.is_none() && p.map.is_none_or(|pt| !pt.live));
            p = t.update(&chapel, &m);
        }
        assert_eq!(
            (p.status, p.settling, p.frame.as_str()),
            (Status::Unmapped, false, "m10_01_00_00")
        );
    }

    #[test]
    fn underground_and_dlc_points_are_live_on_their_own_maps() {
        let m = WorldMapper::new(vec![
            crate::coords::LegacyConv {
                src: (12, 2, 0),
                src_pos: [1549.947, -301.49, 1910.793],
                dst: (60, 48, 39),
                dst_pos: [143.636, 116.941, 243.683],
            },
            crate::coords::LegacyConv {
                src: (40, 0, 0),
                src_pos: [0.0; 3],
                dst: (61, 46, 45),
                dst_pos: [256.0, 0.0, 256.0],
            },
        ]);
        let mut t = Tracker::new();
        let p = t.update(
            &sample(b(60, 48, 39), -1, [143.0, 117.0, 243.0], [0.0; 3]),
            &m,
        );
        let ow = p.map.unwrap();
        assert_eq!((ow.name, ow.live), (MapName::Overworld, true));
        // Down the Siofra lift: no load screen, the frame stays the
        // overworld tile, the map is the underground's, at the same pixel
        // grid.
        let p = t.update(
            &sample(
                b(12, 2, 0),
                b(60, 48, 39),
                [151.0, -300.0, 251.0],
                [8.0, 0.0, 8.0],
            ),
            &m,
        );
        assert_eq!(p.layer, Layer::Underground);
        let ug = p.map.unwrap();
        assert_eq!((ug.name, ug.live), (MapName::Underground, true));
        assert_eq!((ug.x, ug.y), (ow.x, ow.y));
        // Loaded into the Siofra frame.
        let p = t.update(&sample(-1, -1, [0.0; 3], [0.0; 3]), &m);
        assert!(p.map.is_none());
        let p = t.update(
            &sample(b(12, 2, 0), -1, [1184.54, -619.219, 1909.859], [0.0; 3]),
            &m,
        );
        let ug = p.map.unwrap();
        assert_eq!(ug.name, MapName::Underground);
        assert!((ug.x - 5026.23).abs() < 0.05 && (ug.y - 6285.25).abs() < 0.05);
        // The DLC: its own map; a DLC catacomb keeps the last DLC point.
        t.no_player(1);
        let p = t.update(
            &sample(b(61, 45, 41), -1, [-8.0, 393.0, 56.0], [0.0; 3]),
            &m,
        );
        let dlc = p.map.unwrap();
        assert_eq!(
            (dlc.name, dlc.live, p.layer),
            (MapName::Dlc, true, Layer::Dlc)
        );
        let p = t.update(
            &sample(
                b(40, 0, 0),
                b(61, 45, 41),
                [-8.0, 300.0, 60.0],
                [8.0, 0.0, 8.0],
            ),
            &m,
        );
        assert_eq!(p.layer, Layer::Dungeon);
        let last = p.map.unwrap();
        assert_eq!((last.name, last.live), (MapName::Dlc, false));
        assert_eq!((last.x, last.y), (dlc.x, dlc.y));
    }
}
