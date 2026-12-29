//! Game map blocks and conversion of in-game positions to world-map metres.
//!
//! Elden Ring places every map "block" (`mAA_BB_CC_DD`) in its own coordinate
//! frame. Overworld blocks (area 60, DLC area 61) form a grid of 256 m tiles,
//! so a tile-local position converts to a global one by adding
//! `grid * 256`. Other blocks (legacy dungeons, caves, the underground) are
//! tied to an overworld tile by rows of the game's `WorldMapLegacyConvParam`:
//! a point `src_pos` in the source block equals `dst_pos` in the target tile.
//!
//! The game has three world maps, all with the same pixel grid (one pixel
//! per metre, level 0 tile column `c` = block x `28 + c`, row `r` = block z
//! `64 - r`): the overworld and the underground on the `m60` grid, the
//! Shadow of the Erdtree map on the `m61` grid.

use serde::{Deserialize, Deserializer, Serialize};

/// Edge length of an overworld tile in metres.
pub const TILE_SIZE: f32 = 256.0;

/// A map block ID: `area` (top byte), `block`, `region`, `index`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlockId(pub i32);

impl BlockId {
    pub const NONE: BlockId = BlockId(-1);

    pub fn from_parts(area: u8, block: u8, region: u8, index: u8) -> Self {
        BlockId(i32::from_be_bytes([area, block, region, index]))
    }
    pub fn is_none(self) -> bool {
        self.0 == -1
    }
    pub fn area(self) -> u8 {
        (self.0 as u32 >> 24) as u8
    }
    /// Second byte: the grid X for overworld tiles.
    pub fn block(self) -> u8 {
        (self.0 as u32 >> 16) as u8
    }
    /// Third byte: the grid Z for overworld tiles.
    pub fn region(self) -> u8 {
        (self.0 as u32 >> 8) as u8
    }
    pub fn index(self) -> u8 {
        self.0 as u32 as u8
    }
    /// True for the overworld grid (60) and the DLC grid (61).
    pub fn is_grid(self) -> bool {
        matches!(self.area(), 60 | 61)
    }
    /// The block of a `m60_42_36_00` style name (`none` is
    /// [`BlockId::NONE`]).
    pub fn parse(name: &str) -> Option<BlockId> {
        if name == "none" {
            return Some(BlockId::NONE);
        }
        let parts: Vec<u8> = name
            .strip_prefix('m')?
            .split('_')
            .map(|p| (p.len() == 2).then(|| p.parse().ok()).flatten())
            .collect::<Option<_>>()?;
        match parts[..] {
            [a, b, r, i] => Some(BlockId::from_parts(a, b, r, i)),
            _ => None,
        }
    }

    /// `m60_42_36_00` style name, or `none`.
    pub fn name(self) -> String {
        if self.is_none() {
            return "none".into();
        }
        format!(
            "m{:02}_{:02}_{:02}_{:02}",
            self.area(),
            self.block(),
            self.region(),
            self.index()
        )
    }
}

/// Which world map a position belongs on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// The overworld map, including the legacy dungeons drawn on it.
    Overworld,
    /// Catacombs, caves, tunnels and sewers: not drawn on the map.
    Dungeon,
    Underground,
    Dlc,
}

/// Areas of the small dungeons, which no map draws: catacombs (30), caves
/// (31), tunnels (32) and the Leyndell sewers (35); in the DLC its
/// catacombs, caves, gaols and forges (40 to 43).
pub const DUNGEON_AREAS: [u8; 8] = [30, 31, 32, 35, 40, 41, 42, 43];

/// The DLC's legacy dungeons (Belurat, Shadow Keep, Stone Coffin Fissure,
/// ...), drawn on the DLC map.
const DLC_LEGACY_AREAS: std::ops::RangeInclusive<u8> = 20..=28;

impl Layer {
    /// The layer for a player standing in `block` whose position converted to
    /// `global`: the underground is area 12, the DLC is grid area 61 and its
    /// legacy dungeons; small dungeons of either are `Dungeon`.
    pub fn of(block: BlockId, global: Option<&Global>) -> Layer {
        if block.area() == 12 {
            Layer::Underground
        } else if DUNGEON_AREAS.contains(&block.area()) {
            Layer::Dungeon
        } else if global.is_some_and(|g| g.grid_area == 61)
            || block.area() == 61
            || DLC_LEGACY_AREAS.contains(&block.area())
        {
            Layer::Dlc
        } else {
            Layer::Overworld
        }
    }
}

/// One of the game's world maps. Route and marker files name it (`"map"`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MapName {
    /// The Lands Between, with the legacy dungeons drawn on it.
    #[default]
    Overworld,
    /// Siofra, Ainsel, Nokron, Deeproot Depths, the Lake of Rot, Mohgwyn.
    Underground,
    /// Shadow of the Erdtree: the Realm of Shadow and its legacy dungeons.
    Dlc,
}

impl MapName {
    /// Every map, in the order they are built and shown.
    pub const ALL: [MapName; 3] = [MapName::Overworld, MapName::Underground, MapName::Dlc];

    /// The name in files and URLs: `overworld`, `underground`, `dlc`.
    pub fn as_str(self) -> &'static str {
        match self {
            MapName::Overworld => "overworld",
            MapName::Underground => "underground",
            MapName::Dlc => "dlc",
        }
    }

    pub fn parse(name: &str) -> Option<MapName> {
        MapName::ALL.into_iter().find(|m| m.as_str() == name)
    }

    /// The grid area its positions are on.
    pub fn grid_area(self) -> u8 {
        match self {
            MapName::Dlc => 61,
            _ => 60,
        }
    }

    /// The map a converted position is drawn on, given the player's layer.
    /// Small dungeons are on none.
    pub fn of(layer: Layer, g: &Global) -> Option<MapName> {
        let map = match layer {
            Layer::Overworld => MapName::Overworld,
            Layer::Underground => MapName::Underground,
            Layer::Dlc => MapName::Dlc,
            Layer::Dungeon => return None,
        };
        (g.grid_area == map.grid_area()).then_some(map)
    }

    /// The map whose walking graph holds the ground at a converted
    /// position: as [`MapName::of`], and for a small dungeon the map of
    /// the grid it lies under (no map draws it, but its frame is a true
    /// place in the world: the paths go on inside it).
    pub fn walking(layer: Layer, g: &Global) -> Option<MapName> {
        match layer {
            Layer::Dungeon => match g.grid_area {
                60 => Some(MapName::Overworld),
                61 => Some(MapName::Dlc),
                _ => None,
            },
            _ => MapName::of(layer, g),
        }
    }
}

impl<'de> Deserialize<'de> for MapName {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        MapName::parse(&name).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "unknown map \"{}\" (this version of Wayfarer’s Codex knows {}); \
                 the file may come from a newer version",
                name.chars().take(40).collect::<String>(),
                MapName::ALL.map(|m| m.as_str()).join(", ")
            ))
        })
    }
}

/// The overworld block whose centre is pixel (128, 128) of the map image.
pub const MAP_ORIGIN_TILE: (u8, u8) = (28, 64);

/// Pixel on the overworld map image (level 0) for a global position, or
/// `None` off the overworld grid.
///
/// The image is one pixel per metre, x east and y south, and its 256 px
/// tile grid is the `m60` block grid: tile column `c` is block x `28 + c`,
/// tile row `r` is block z `64 - r`. Checked by drawing 314 grace positions
/// on the extracted map.
pub fn overworld_map_px(g: &Global) -> Option<[f32; 2]> {
    map_px(MapName::Overworld, g)
}

/// Pixel on `map`'s image (level 0) for a global position, or `None` if
/// the position is on the other grid. The three maps share the overworld's
/// pixel grid: the underground's tiles lie under the overworld's, and the
/// DLC's `m61` grid uses the same origin block numbers (checked with every
/// grace of both).
pub fn map_px(map: MapName, g: &Global) -> Option<[f32; 2]> {
    (g.grid_area == map.grid_area()).then(|| grid_px(g))
}

/// The inverse of [`map_px`]: the global position of pixel `px` on `map`'s
/// image, at height `y` (maps have no height).
pub fn px_to_global(map: MapName, px: [f32; 2], y: f32) -> Global {
    let (ox, oz) = (MAP_ORIGIN_TILE.0 as f32, MAP_ORIGIN_TILE.1 as f32);
    Global {
        grid_area: map.grid_area(),
        x: px[0] + (ox * TILE_SIZE - TILE_SIZE / 2.0),
        y,
        z: (oz * TILE_SIZE + TILE_SIZE / 2.0) - px[1],
    }
}

fn grid_px(g: &Global) -> [f32; 2] {
    let (ox, oz) = (MAP_ORIGIN_TILE.0 as f32, MAP_ORIGIN_TILE.1 as f32);
    [
        g.x - (ox * TILE_SIZE - TILE_SIZE / 2.0),
        (oz * TILE_SIZE + TILE_SIZE / 2.0) - g.z,
    ]
}

/// One row of `WorldMapLegacyConvParam`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegacyConv {
    /// Source (area, block, region).
    pub src: (u8, u8, u8),
    pub src_pos: [f32; 3],
    /// Destination (area, grid x, grid z).
    pub dst: (u8, u8, u8),
    pub dst_pos: [f32; 3],
}

/// A position in global world metres on one of the grid maps.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Global {
    /// Grid area the coordinates are on (60 overworld, 61 DLC).
    pub grid_area: u8,
    /// East.
    pub x: f32,
    /// Height.
    pub y: f32,
    /// North.
    pub z: f32,
}

/// Converts frame-local positions to global ones.
#[derive(Default, Clone, Debug)]
pub struct WorldMapper {
    convs: Vec<LegacyConv>,
    /// Rows read backwards, for blocks that are only led to
    /// ([`WorldMapper::to_global_or_back`]).
    back: Vec<LegacyConv>,
}

impl WorldMapper {
    pub fn new(convs: Vec<LegacyConv>) -> Self {
        let mut back: Vec<LegacyConv> = Vec::new();
        for c in &convs {
            let led_from = |k| convs.iter().chain(&back).any(|c| c.src == k);
            if !matches!(c.dst.0, 60 | 61) && !led_from(c.dst) {
                back.push(LegacyConv {
                    src: c.dst,
                    src_pos: c.dst_pos,
                    dst: c.src,
                    dst_pos: c.src_pos,
                });
            }
        }
        Self { convs, back }
    }

    pub fn conv_count(&self) -> usize {
        self.convs.len()
    }

    /// The conversion rows, as read from the game.
    pub fn rows(&self) -> &[LegacyConv] {
        &self.convs
    }

    /// Converts `local`, a position in the coordinate frame of block `frame`,
    /// to global grid metres. Follows up to four conversion steps for blocks
    /// that are tied to another non-grid block first.
    ///
    /// Grid blocks of index 16 (`m61_45_46_16`, seen on arrival at four
    /// graces of the DLC) are a second name of the same tile, with the same
    /// origin. Those of any other non-zero index (`m60_11_09_02`: the game's
    /// 512 m and 1 km blocks of distant terrain) have no known origin yet and
    /// give `None`, so the page never shows a position kilometres off.
    pub fn to_global(&self, frame: BlockId, local: [f32; 3]) -> Option<Global> {
        if frame.is_grid() && !matches!(frame.index(), 0 | 16) {
            return None;
        }
        let mut key = (frame.area(), frame.block(), frame.region());
        let mut pos = local;
        for _ in 0..5 {
            if matches!(key.0, 60 | 61) {
                return Some(Global {
                    grid_area: key.0,
                    x: key.1 as f32 * TILE_SIZE + pos[0],
                    y: pos[1],
                    z: key.2 as f32 * TILE_SIZE + pos[2],
                });
            }
            let conv = self
                .convs
                .iter()
                .filter(|c| c.src == key)
                .min_by_key(|c| !matches!(c.dst.0, 60 | 61))?;
            pos = [
                pos[0] - conv.src_pos[0] + conv.dst_pos[0],
                pos[1] - conv.src_pos[1] + conv.dst_pos[1],
                pos[2] - conv.src_pos[2] + conv.dst_pos[2],
            ];
            key = conv.dst;
        }
        None
    }

    /// As [`to_global`](Self::to_global), and for a block the game ties to
    /// the world only from the other side, along that row backwards: a row of
    /// Stormveil Castle leads to the Chapel of Anticipation, one of the Ashen
    /// Capital to the arenas of the last fight, two of Nokron to the Ancestor
    /// Spirits' grounds, and none leads from them. The game's own map shows
    /// nobody in there, so this is for the ways and the light alone.
    pub fn to_global_or_back(&self, frame: BlockId, local: [f32; 3]) -> Option<Global> {
        self.to_global(frame, local).or_else(|| {
            let key = (frame.area(), frame.block(), frame.region());
            let row = self.back.iter().find(|c| c.src == key)?;
            let (a, b, c) = row.dst;
            let at = |i: usize| local[i] - row.src_pos[i] + row.dst_pos[i];
            self.to_global(BlockId::from_parts(a, b, c, 0), [at(0), at(1), at(2)])
        })
    }

    /// The inverse of [`to_global_or_back`](Self::to_global_or_back): `global`
    /// in the coordinate frame of block `frame`, or `None` if the frame has no
    /// conversion or lies on the other grid (a DLC position seen from an
    /// overworld frame). Every conversion is a translation, so the frame's
    /// origin is all it takes: `local = global - to_global(frame, 0)`.
    pub fn to_local(&self, frame: BlockId, global: &Global) -> Option<[f32; 3]> {
        let origin = self.to_global_or_back(frame, [0.0; 3])?;
        (origin.grid_area == global.grid_area).then_some([
            global.x - origin.x,
            global.y - origin.y,
            global.z - origin.z,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Values recorded in a test session in the game.
    fn m18_rows() -> Vec<LegacyConv> {
        vec![
            LegacyConv {
                src: (18, 0, 0),
                src_pos: [-1.0, -1.0, 2.0],
                dst: (60, 42, 35),
                dst_pos: [146.0, 15.0, 156.0],
            },
            LegacyConv {
                src: (18, 0, 0),
                src_pos: [-1.0, -1.0, 2.0],
                dst: (60, 42, 36),
                dst_pos: [146.0, 15.0, -100.0],
            },
            LegacyConv {
                src: (31, 3, 0),
                src_pos: [0.0, 0.0, 0.0],
                dst: (60, 42, 37),
                dst_pos: [0.0, 0.0, 0.0],
            },
        ]
    }

    fn dist(a: Global, b: Global) -> f32 {
        ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt()
    }

    #[test]
    fn block_id_parts_and_name() {
        let b = BlockId(1009394688);
        assert_eq!(
            (b.area(), b.block(), b.region(), b.index()),
            (60, 42, 36, 0)
        );
        assert_eq!(b.name(), "m60_42_36_00");
        assert_eq!(BlockId::from_parts(60, 42, 36, 0), b);
        assert_eq!(BlockId::NONE.name(), "none");
        assert_eq!(BlockId::parse("m60_42_36_00"), Some(b));
        assert_eq!(BlockId::parse("none"), Some(BlockId::NONE));
        for bad in [
            "m60_42_36",
            "60_42_36_00",
            "m60_42_36_0x",
            "m600_42_36_00",
            "",
        ] {
            assert_eq!(BlockId::parse(bad), None, "{bad}");
        }
    }

    /// The body's place on arrival at four graces of the DLC, as the game's
    /// log had it, against the graces' own places on the map.
    #[test]
    fn a_tiles_second_name_has_the_same_origin() {
        let table = WorldMapper::default();
        for (name, local, grace) in [
            ("m61_45_46_16", [79.362, 292.71, -119.041], [4560.1, 4852.8]),
            ("m61_47_45_16", [5.733, 398.80, -59.587], [4996.0, 5051.7]),
            ("m61_44_46_16", [-47.709, 625.51, -54.833], [4176.5, 4792.5]),
            ("m61_44_45_16", [110.795, 636.61, 35.489], [4334.3, 4954.7]),
        ] {
            let block = BlockId::parse(name).unwrap();
            let g = table.to_global(block, local).unwrap();
            let first = BlockId::from_parts(61, block.block(), block.region(), 0);
            assert_eq!(table.to_global(first, local), Some(g));
            let px = map_px(MapName::Dlc, &g).unwrap();
            let off = (px[0] - grace[0]).hypot(px[1] - grace[1]);
            assert!(off < 3., "{name}: {px:?} is {off} m from {grace:?}");
        }
        let far = BlockId::from_parts(61, 11, 10, 2);
        assert_eq!(table.to_global(far, [0.; 3]), None);
    }

    #[test]
    fn overworld_tile_is_grid_times_256_plus_local() {
        let m = WorldMapper::default();
        let g = m
            .to_global(BlockId::from_parts(60, 42, 36, 0), [-46.5, 92.4, 81.7])
            .unwrap();
        assert_eq!(g.grid_area, 60);
        assert!((g.x - (42.0 * 256.0 - 46.5)).abs() < 0.01);
        assert!((g.z - (36.0 * 256.0 + 81.7)).abs() < 0.01);
    }

    #[test]
    fn spawn_at_church_of_elleh_is_near_its_grace() {
        let m = WorldMapper::default();
        let me = m
            .to_global(BlockId::from_parts(60, 42, 36, 0), [-46.5, 92.4, 81.7])
            .unwrap();
        let grace = m
            .to_global(BlockId::from_parts(60, 42, 36, 0), [-40.7, 91.0, 79.3])
            .unwrap();
        assert!(dist(me, grace) < 8.0);
    }

    #[test]
    fn stranded_graveyard_frame_converts_through_legacy_row() {
        // Walked from the Stranded Graveyard (m18 frame) to the Church of Elleh.
        let m = WorldMapper::new(m18_rows());
        let me = m
            .to_global(BlockId::from_parts(18, 0, 0, 0), [-205.27, 76.34, 191.75])
            .unwrap();
        let grace = m
            .to_global(BlockId::from_parts(60, 42, 36, 0), [-40.7, 91.0, 79.3])
            .unwrap();
        assert!(dist(me, grace) < 25.0, "{me:?} vs {grace:?}");
        assert!((me.y - grace.y).abs() < 3.0);
    }

    #[test]
    fn neighbouring_destination_rows_agree() {
        let rows = m18_rows();
        let to = |r: &LegacyConv| {
            WorldMapper::new(vec![*r])
                .to_global(BlockId::from_parts(18, 0, 0, 0), [0.0, 0.0, 0.0])
                .unwrap()
        };
        let (a, b) = (to(&rows[0]), to(&rows[1]));
        assert!(dist(a, b) < 0.01, "{a:?} vs {b:?}");
    }

    #[test]
    fn cave_shares_the_frame_of_its_tile() {
        let m = WorldMapper::new(m18_rows());
        let grace = m
            .to_global(
                BlockId::from_parts(31, 3, 0, 0),
                [-59.563, 110.818, -11.039],
            )
            .unwrap();
        // Sitting at the Groveside Cave grace, measured in the m60_42_36 frame.
        let me = m
            .to_global(BlockId::from_parts(60, 42, 36, 0), [-65.3, 110.1, 253.6])
            .unwrap();
        assert!(dist(me, grace) < 12.0, "{me:?} vs {grace:?}");
    }

    #[test]
    fn large_grid_blocks_are_unmapped() {
        // A warp in the stage 2 tour loaded the player into m60_11_09_02.
        let m = WorldMapper::default();
        assert!(
            m.to_global(BlockId::from_parts(60, 11, 9, 2), [31.2, 90.0, 109.8])
                .is_none()
        );
        assert!(
            m.to_global(BlockId::from_parts(60, 22, 19, 1), [0.0; 3])
                .is_none()
        );
    }

    #[test]
    fn a_block_only_led_to_follows_its_row_backwards() {
        let row = |src, src_pos, dst, dst_pos| LegacyConv {
            src,
            src_pos,
            dst,
            dst_pos,
        };
        let m = WorldMapper::new(vec![
            row(
                (10, 0, 0),
                [1.0, 2.0, 3.0],
                (60, 34, 40),
                [11.0, 22.0, 33.0],
            ),
            row((10, 0, 0), [-514.0, 28.0, 200.0], (10, 1, 0), [0.0; 3]),
            row((38, 11, 0), [0.0; 3], (38, 12, 0), [0.0; 3]),
        ]);
        let (castle, chapel) = (
            BlockId::from_parts(10, 0, 0, 0),
            BlockId::from_parts(10, 1, 0, 0),
        );
        // The strict way knows no such block, nor do the rows handed on.
        assert_eq!(m.to_global(chapel, [0.0; 3]), None);
        assert_eq!(m.conv_count(), 3);
        let g = m.to_global_or_back(chapel, [5.0, 6.0, 7.0]).unwrap();
        assert_eq!(Some(g), m.to_global(castle, [-509.0, 34.0, 207.0]));
        let back = m.to_local(chapel, &g).unwrap();
        assert!((0..3).all(|i| (back[i] - [5.0, 6.0, 7.0][i]).abs() < 0.01));
        // A block of the strict way goes the same way as before, and one
        // whose neighbour is on no map stays on none.
        let at = [1.5, -4.0, 9.0];
        assert_eq!(m.to_global_or_back(castle, at), m.to_global(castle, at));
        let nowhere = BlockId::from_parts(38, 12, 0, 0);
        assert_eq!(m.to_global_or_back(nowhere, at), None);
    }

    #[test]
    fn unknown_block_is_unmapped() {
        let m = WorldMapper::new(m18_rows());
        assert!(
            m.to_global(BlockId::from_parts(10, 0, 0, 0), [0.0; 3])
                .is_none()
        );
    }

    #[test]
    fn layer_of_block() {
        let dlc = Global {
            grid_area: 61,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        assert_eq!(
            Layer::of(BlockId::from_parts(12, 1, 0, 0), None),
            Layer::Underground
        );
        assert_eq!(
            Layer::of(BlockId::from_parts(20, 0, 0, 0), Some(&dlc)),
            Layer::Dlc
        );
        assert_eq!(
            Layer::of(BlockId::from_parts(60, 42, 36, 0), None),
            Layer::Overworld
        );
        assert_eq!(
            Layer::of(BlockId::from_parts(31, 3, 0, 0), None),
            Layer::Dungeon
        );
        assert_eq!(
            Layer::of(BlockId::from_parts(10, 0, 0, 0), None),
            Layer::Overworld
        );
        // The DLC's catacombs, caves, gaols and forges convert onto the
        // m61 grid but are drawn on no map, as the base game's.
        for area in [40, 41, 42, 43] {
            assert_eq!(
                Layer::of(BlockId::from_parts(area, 0, 0, 0), Some(&dlc)),
                Layer::Dungeon
            );
        }
        assert_eq!(
            Layer::of(BlockId::from_parts(61, 45, 41, 0), Some(&dlc)),
            Layer::Dlc
        );
        assert_eq!(
            Layer::of(BlockId::from_parts(28, 0, 0, 0), None),
            Layer::Dlc
        );
    }

    fn global(x: f32, z: f32) -> Global {
        Global {
            grid_area: 60,
            x,
            y: 0.0,
            z,
        }
    }

    #[test]
    fn map_pixel_of_block_centres_and_corners() {
        // Centre of the origin block.
        assert_eq!(
            overworld_map_px(&global(28.0 * 256.0, 64.0 * 256.0)),
            Some([128.0, 128.0])
        );
        // North-west corner of m60_28_64 is the image's top-left corner.
        assert_eq!(
            overworld_map_px(&global(28.0 * 256.0 - 128.0, 64.0 * 256.0 + 128.0)),
            Some([0.0, 0.0])
        );
        // Church of Elleh grace (m60_42_36): column 14, row 28.
        let m = WorldMapper::default();
        let g = m
            .to_global(BlockId::from_parts(60, 42, 36, 0), [-40.7, 91.0, 79.3])
            .unwrap();
        let [x, y] = overworld_map_px(&g).unwrap();
        assert_eq!(((x / 256.0) as u32, (y / 256.0) as u32), (14, 28));
        assert!(
            (x - 3671.3).abs() < 0.1 && (y - 7216.7).abs() < 0.1,
            "{x} {y}"
        );
        // Not on the overworld grid.
        let mut dlc = global(0.0, 0.0);
        dlc.grid_area = 61;
        assert_eq!(overworld_map_px(&dlc), None);
    }

    #[test]
    fn stormveil_converts_onto_the_castle() {
        // Stormveil grace row 100001 (m10_00) through the game's conversion
        // rows (recorded in the game): the pixel lies on the castle in the
        // map art (checked by eye).
        let m = WorldMapper::new(vec![
            LegacyConv {
                src: (10, 0, 0),
                src_pos: [0.0, 0.0, 0.0],
                dst: (34, 10, 0),
                dst_pos: [0.0, 0.0, 0.0],
            },
            LegacyConv {
                src: (10, 0, 0),
                src_pos: [0.0, 0.0, 0.0],
                dst: (60, 39, 39),
                dst_pos: [387.383, 273.608, -282.331],
            },
        ]);
        let g = m
            .to_global(BlockId::from_parts(10, 0, 0, 0), [-28.55, -1.76, -18.58])
            .unwrap();
        let [x, y] = overworld_map_px(&g).unwrap();
        assert!(
            (x - 3302.8).abs() < 0.1 && (y - 6828.9).abs() < 0.1,
            "{x} {y}"
        );
    }

    /// Conversion rows and grace positions read from the running game
    /// (`WorldMapLegacyConvParam`, `BonfireWarpParam`, stage 7).
    fn stage7_rows() -> Vec<LegacyConv> {
        let row = |src: (u8, u8, u8), sp: [f32; 3], dst: (u8, u8, u8), dp: [f32; 3]| LegacyConv {
            src,
            src_pos: sp,
            dst,
            dst_pos: dp,
        };
        vec![
            // Siofra River (m12_02) onto the overworld grid under Mistwood.
            row(
                (12, 2, 0),
                [1549.947, -301.49, 1910.793],
                (60, 48, 39),
                [143.636, 116.941, 243.683],
            ),
            // Ainsel River (m12_01).
            row(
                (12, 1, 0),
                [400.899, -15.538, -122.692],
                (60, 38, 46),
                [89.012, 252.618, 76.68],
            ),
            // Mohgwyn Palace (m12_05): far from its tile.
            row(
                (12, 5, 0),
                [0.0, 0.0, 0.0],
                (60, 51, 38),
                [-2000.0, 370.0, -1250.0],
            ),
            // Deeproot Depths (m12_03) goes through the Leyndell sewers.
            row(
                (12, 3, 0),
                [672.648, -397.374, 228.076],
                (35, 0, 0),
                [1007.321, -1087.521, 632.564],
            ),
            row(
                (35, 0, 0),
                [-184.0, -88.5, -163.0],
                (11, 0, 0),
                [-184.0, -88.5, -163.0],
            ),
            row(
                (11, 0, 0),
                [-90.017, -118.9, 66.456],
                (60, 45, 52),
                [-73.338, 968.621, -54.108],
            ),
            row((11, 0, 0), [0.0; 3], (34, 14, 0), [0.0; 3]),
            row(
                (11, 0, 0),
                [-184.0, -88.5, -163.0],
                (35, 0, 0),
                [-184.0, -88.5, -163.0],
            ),
            // Belurat (m20_00), a DLC legacy dungeon, onto the m61 grid.
            row((20, 0, 0), [0.0; 3], (61, 44, 43), [108.45, 432.72, -90.97]),
            // A DLC catacomb (m40_00).
            row((40, 0, 0), [0.0; 3], (61, 46, 45), [256.0, 0.0, 256.0]),
        ]
    }

    fn pixel_of(m: &WorldMapper, block: BlockId, pos: [f32; 3]) -> Option<(MapName, [f32; 2])> {
        let g = m.to_global(block, pos)?;
        let map = MapName::of(Layer::of(block, Some(&g)), &g)?;
        Some((map, map_px(map, &g)?))
    }

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 0.05 && (a[1] - b[1]).abs() < 0.05
    }

    #[test]
    fn underground_graces_land_on_the_underground_map() {
        let m = WorldMapper::new(stage7_rows());
        // (grace row, block, position) -> pixel; drawn on the extracted
        // underground map, each lies on its region's art.
        for (grace, block, pos, px) in [
            (
                120200,
                (12, 2),
                [1184.54, -619.219, 1909.859],
                [5026.23, 6285.25],
            ),
            (
                120100,
                (12, 1),
                [-113.845, -223.497, 118.07],
                [2262.27, 4418.56],
            ),
            (
                120500,
                (12, 5),
                [1533.44, -501.0, 1243.16],
                [5549.44, 6790.84],
            ),
        ] {
            let b = BlockId::from_parts(block.0, block.1, 0, 0);
            let (map, at) = pixel_of(&m, b, pos).unwrap();
            assert_eq!(map, MapName::Underground, "{grace}");
            assert!(near(at, px), "{grace}: {at:?} vs {px:?}");
        }
    }

    #[test]
    fn deeproot_converts_through_the_sewers_and_leyndell() {
        // m12_03 -> m35_00 -> m11_00 -> m60_45_52: Deeproot Depths' first
        // grace (row 120300) on the underground map under Leyndell.
        let m = WorldMapper::new(stage7_rows());
        let (map, at) = pixel_of(
            &m,
            BlockId::from_parts(12, 3, 0, 0),
            [-379.5, 149.74, -202.16],
        )
        .unwrap();
        assert_eq!(map, MapName::Underground);
        assert!(near(at, [4451.85, 3118.24]), "{at:?}");
        // Without Leyndell's grid row the chain ends unmapped instead of
        // going round between m11 and m35.
        let rows: Vec<LegacyConv> = stage7_rows()
            .into_iter()
            .filter(|r| r.dst != (60, 45, 52))
            .collect();
        assert!(
            WorldMapper::new(rows)
                .to_global(BlockId::from_parts(12, 3, 0, 0), [0.0; 3])
                .is_none()
        );
    }

    #[test]
    fn dlc_graces_land_on_the_dlc_map() {
        let m = WorldMapper::new(stage7_rows());
        for (grace, block, pos, px) in [
            (
                61454100,
                (61, 45, 41),
                [-8.01, 393.135, 55.91],
                [4471.99, 5960.09],
            ),
            (
                68473600,
                (61, 47, 35),
                [21.8, -96.37, 121.0],
                [5013.8, 7431.0],
            ),
            (
                200000,
                (20, 0, 0),
                [-49.67, 118.11, 311.77],
                [4282.78, 5283.2],
            ),
        ] {
            let b = BlockId::from_parts(block.0, block.1, block.2, 0);
            let (map, at) = pixel_of(&m, b, pos).unwrap();
            assert_eq!(map, MapName::Dlc, "{grace}");
            assert!(near(at, px), "{grace}: {at:?} vs {px:?}");
        }
        // A DLC catacomb converts, but is drawn on no map.
        let b = BlockId::from_parts(40, 0, 0, 0);
        let g = m.to_global(b, [-92.01, 259.02, -68.97]).unwrap();
        assert_eq!(g.grid_area, 61);
        assert_eq!(MapName::of(Layer::of(b, Some(&g)), &g), None);
    }

    #[test]
    fn map_pixels_need_their_own_grid() {
        let ow = global(5000.0, 6000.0);
        let mut dlc = ow;
        dlc.grid_area = 61;
        assert_eq!(map_px(MapName::Dlc, &ow), None);
        assert_eq!(map_px(MapName::Overworld, &dlc), None);
        assert_eq!(map_px(MapName::Underground, &ow), overworld_map_px(&ow));
        assert_eq!(map_px(MapName::Dlc, &dlc), overworld_map_px(&ow));
        assert_eq!(MapName::of(Layer::Dlc, &ow), None);
        assert_eq!(
            MapName::of(Layer::Underground, &ow),
            Some(MapName::Underground)
        );
    }

    #[test]
    fn map_names_round_trip_and_unknown_ones_are_refused() {
        for m in MapName::ALL {
            assert_eq!(MapName::parse(m.as_str()), Some(m));
            let json = serde_json::to_string(&m).unwrap();
            assert_eq!(json, format!("\"{}\"", m.as_str()));
            assert_eq!(serde_json::from_str::<MapName>(&json).unwrap(), m);
        }
        let err = serde_json::from_str::<MapName>("\"dlc_underground\"")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("unknown map \"dlc_underground\"")
                && err.contains("overworld, underground, dlc"),
            "{err}"
        );
        assert!(serde_json::from_str::<MapName>("3").is_err());
    }

    #[test]
    fn pixels_convert_back_to_global_on_every_map() {
        for map in MapName::ALL {
            for px in [
                [0.0, 0.0],
                [3671.2, 7217.9],
                [5026.23, 6285.25],
                [10239.0, 10239.0],
            ] {
                let g = px_to_global(map, px, 42.0);
                assert_eq!(g.grid_area, map.grid_area());
                assert_eq!(g.y, 42.0);
                let back = map_px(map, &g).unwrap();
                assert!(near(back, px), "{map:?} {px:?} -> {back:?}");
            }
        }
        // Pixel (128, 128) is the centre of the origin block.
        let g = px_to_global(MapName::Overworld, [128.0, 128.0], 0.0);
        assert_eq!((g.x, g.z), (28.0 * 256.0, 64.0 * 256.0));
    }

    /// A pixel on `map`, converted into `frame` and back again.
    fn round_trip(m: &WorldMapper, frame: BlockId, map: MapName, px: [f32; 2]) -> [f32; 2] {
        let local = m
            .to_local(frame, &px_to_global(map, px, 100.0))
            .unwrap_or_else(|| panic!("{} has no conversion", frame.name()));
        let g = m.to_global(frame, local).unwrap();
        assert!((g.y - 100.0).abs() < 0.01, "{g:?}");
        map_px(map, &g).unwrap()
    }

    #[test]
    fn waypoints_convert_into_the_players_frame_on_every_map() {
        let mut rows = stage7_rows();
        rows.extend(m18_rows());
        let m = WorldMapper::new(rows);
        let b = |a, x, z| BlockId::from_parts(a, x, z, 0);
        for (frame, map, px) in [
            // Overworld tiles, the frame next door and one far away.
            (b(60, 42, 36), MapName::Overworld, [3671.2, 7217.9]),
            (b(60, 43, 36), MapName::Overworld, [3671.2, 7217.9]),
            (b(60, 51, 57), MapName::Overworld, [100.0, 9000.0]),
            // Legacy dungeons: the Stranded Graveyard (m18), and Stormveil's
            // grace seen from the tile next to it.
            (b(18, 0, 0), MapName::Overworld, [3671.2, 7217.9]),
            (b(60, 41, 37), MapName::Overworld, [3302.8, 6828.9]),
            // Underground: Siofra, Ainsel, Mohgwyn and Deeproot (three hops).
            (b(12, 2, 0), MapName::Underground, [5026.23, 6285.25]),
            (b(12, 1, 0), MapName::Underground, [2262.27, 4418.56]),
            (b(12, 5, 0), MapName::Underground, [5549.44, 6790.84]),
            (b(12, 3, 0), MapName::Underground, [4451.85, 3118.24]),
            // The DLC: a grid tile and Belurat.
            (b(61, 45, 41), MapName::Dlc, [4471.99, 5960.09]),
            (b(20, 0, 0), MapName::Dlc, [4282.78, 5283.2]),
        ] {
            let back = round_trip(&m, frame, map, px);
            assert!(near(back, px), "{}: {px:?} -> {back:?}", frame.name());
        }
    }

    #[test]
    fn waypoints_match_the_graces_they_were_put_on() {
        // A waypoint put on a grace's pixel converts to the grace's own
        // position in the grace's block (the frame the player loads into).
        let m = WorldMapper::new(stage7_rows());
        for (block, pos) in [
            (BlockId::from_parts(12, 3, 0, 0), [-379.5, 149.74, -202.16]),
            (BlockId::from_parts(20, 0, 0, 0), [-49.67, 118.11, 311.77]),
            (BlockId::from_parts(61, 45, 41, 0), [-8.01, 393.135, 55.91]),
        ] {
            let (map, px) = pixel_of(&m, block, pos).unwrap();
            let g = m.to_global(block, pos).unwrap();
            let local = m.to_local(block, &px_to_global(map, px, g.y)).unwrap();
            for i in 0..3 {
                assert!(
                    (local[i] - pos[i]).abs() < 0.05,
                    "{}: {local:?} vs {pos:?}",
                    block.name()
                );
            }
        }
    }

    #[test]
    fn frames_without_conversion_or_on_the_other_grid_give_none() {
        let m = WorldMapper::new(stage7_rows());
        let ow = px_to_global(MapName::Overworld, [3671.2, 7217.9], 0.0);
        let dlc = px_to_global(MapName::Dlc, [4471.99, 5960.09], 0.0);
        // m12_06 has no row; large grid blocks have no known origin.
        assert_eq!(m.to_local(BlockId::from_parts(12, 6, 0, 0), &ow), None);
        assert_eq!(m.to_local(BlockId::from_parts(60, 11, 9, 2), &ow), None);
        // A DLC waypoint seen from the overworld, and the other way round.
        assert_eq!(m.to_local(BlockId::from_parts(60, 42, 36, 0), &dlc), None);
        assert_eq!(m.to_local(BlockId::from_parts(20, 0, 0, 0), &ow), None);
    }
}
