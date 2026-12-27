//! What the walking paths need from inside the small dungeons (caves,
//! catacombs, tunnels, hero's graves, gaols, forges), read from the map
//! layouts beside the passages and connections ([`crate::links`]).
//!
//! - **Their lifts.** A catacomb's or tunnel's lift is a platform with a
//!   lever at each floor it stops at (a tunnel's levers, `AEG027_080`,
//!   since stage 42's review). The levers carry the entity ids right after
//!   their platform's (platform `…1515`, levers `…1516` and `…1517`), so
//!   two lifts standing close together are told apart. A lift becomes a
//!   connection between its floors, each to the next, both ways, like the
//!   wells' lifts: the path leads to the lever and goes on at the other
//!   floor.
//! - **Where a position inside lies on the map** ([`place`]): a small
//!   dungeon's frame is a true place in the world, under the map of the
//!   grid it belongs to.

use codex_core::coords::{BlockId, Layer, MapName, WorldMapper, map_px};
use codex_core::paths::{Link, LinkEnd, LinkKind};

use crate::msb::Msb;
use crate::{msb, parse_block};

/// The levers of the small dungeons' lifts: the catacombs', the tunnels'
/// and caves', the DLC's.
const LEVERS: [&str; 3] = ["AEG027_002", "AEG027_080", "AEG447_054"];
/// Their platforms.
const PLATFORMS: [&str; 10] = [
    "AEG024_846",
    "AEG027_001",
    "AEG027_010",
    "AEG027_016",
    "AEG027_017",
    "AEG027_036",
    "AEG027_038",
    "AEG027_054",
    "AEG027_058",
    "AEG447_053",
];
/// How far past its platform's entity id a lever's may be.
const LEVER_IDS: i32 = 9;
/// How far from its platform a lever may stand on the map (metres).
const LEVER_REACH_M: f32 = 24.0;
/// Two levers nearer in height than this are one floor (metres).
const FLOOR_M: f32 = 4.0;

/// Whether a block is a small dungeon.
pub fn is_small(block: BlockId) -> bool {
    Layer::of(block, None) == Layer::Dungeon
}

/// A position of a small dungeon's layout on the map of its grid: pixel
/// x, y and height.
pub fn place(block: BlockId, pos: [f32; 3], mapper: &WorldMapper) -> Option<LinkEnd> {
    if !is_small(block) {
        return None;
    }
    let g = mapper.to_global(block, pos)?;
    let map = MapName::walking(Layer::Dungeon, &g)?;
    let [x, y] = map_px(map, &g)?;
    Some(LinkEnd {
        map,
        at: [x, y, g.y],
    })
}

/// The lifts of the small dungeons, gathered layout by layout.
#[derive(Default)]
pub struct Lifts {
    links: Vec<Link>,
}

impl Lifts {
    /// Adds the lifts of one layout (nothing for a block that is no
    /// small dungeon).
    pub fn add_block(&mut self, block: &str, layout: &msb::Msb, mapper: &WorldMapper) {
        let Some(block) = parse_block(block).filter(|b| is_small(*b)) else {
            return;
        };
        let placed = |models: &[&str]| -> Vec<(i32, LinkEnd)> {
            layout
                .parts
                .iter()
                .filter(|p| {
                    p.kind == msb::PART_ASSET && p.entity > 0 && models.contains(&p.model())
                })
                .filter_map(|p| Some((p.entity, place(block, p.pos, mapper)?)))
                .collect()
        };
        let platforms = placed(&PLATFORMS);
        let levers = placed(&LEVERS);
        for (platform, at) in &platforms {
            // Its levers: the ids right after its own, up to the next
            // platform's, standing around it.
            let next = platforms
                .iter()
                .map(|p| p.0)
                .filter(|e| e > platform)
                .min()
                .unwrap_or(i32::MAX);
            let mut stops: Vec<&(i32, LinkEnd)> = levers
                .iter()
                .filter(|(e, l)| {
                    e > platform
                        && *e < next
                        && e - platform <= LEVER_IDS
                        && (l.at[0] - at.at[0]).hypot(l.at[1] - at.at[1]) <= LEVER_REACH_M
                })
                .collect();
            stops.sort_by(|a, b| a.1.at[2].total_cmp(&b.1.at[2]).then(a.0.cmp(&b.0)));
            let mut floors: Vec<&(i32, LinkEnd)> = Vec::new();
            for s in stops {
                if floors
                    .last()
                    .is_none_or(|f| s.1.at[2] - f.1.at[2] >= FLOOR_M)
                {
                    floors.push(s);
                }
            }
            for w in floors.windows(2) {
                let (bottom, top) = (w[0], w[1]);
                self.links.push(Link {
                    kind: LinkKind::Lift,
                    from: top.1,
                    to: bottom.1,
                    two_way: true,
                    gate: None,
                    needs: None,
                    entity: top.0 as u32,
                    name: None,
                    doubtful: false,
                });
            }
        }
    }

    /// The lifts found, in a steady order.
    pub fn links(mut self) -> Vec<Link> {
        self.links.sort_by_key(|l| l.entity);
        self.links
    }
}

/// The model of a Site of Grace.
const BONFIRE: &str = "AEG099_060";
/// A dungeon's graces have the entities `AABB1950` and on, in the order
/// of their rows `AABB00` and on.
const BONFIRE_ENTITY: u32 = 1950;

/// A place in a small dungeon as a pixel of its map (the map of its
/// grid: the dungeon lies under it) and its height.
pub fn inner(g: &codex_core::coords::Global) -> Option<[f32; 3]> {
    let map = MapName::walking(Layer::Dungeon, g)?;
    let [x, y] = codex_core::coords::map_px(map, g)?;
    let r = |v: f32| (v * 10.0).round() / 10.0;
    Some([r(x), r(y), r(g.y)])
}

/// The Sites of Grace of a small dungeon's layout: their rows and where
/// they stand.
pub fn bonfires(block: BlockId, msb: &Msb, mapper: &WorldMapper) -> Vec<(u32, [f32; 3])> {
    if !is_small(block) {
        return Vec::new();
    }
    let base = block.area() as u32 * 1_000_000 + block.block() as u32 * 10_000 + BONFIRE_ENTITY;
    msb.parts
        .iter()
        .filter(|p| p.model() == BONFIRE)
        .filter_map(|p| {
            let n = (p.entity as u32).checked_sub(base).filter(|n| *n < 50)?;
            let (b, pos) = crate::to_level0(block, p.pos);
            let at = inner(&mapper.to_global(b, pos)?)?;
            Some((
                block.area() as u32 * 10_000 + block.block() as u32 * 100 + n,
                at,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msb::tests::{P, build};
    use codex_core::coords::LegacyConv;

    fn mapper() -> WorldMapper {
        // A catacomb whose frame is the frame of the grid block (60, 40, 40).
        WorldMapper::new(vec![LegacyConv {
            src: (30, 7, 0),
            src_pos: [0.0; 3],
            dst: (60, 40, 40),
            dst_pos: [0.0; 3],
        }])
    }

    fn asset(name: &str, pos: [f32; 3], entity: i32) -> P<'_> {
        P {
            name,
            kind: msb::PART_ASSET,
            pos,
            entity,
            npc: -1,
            talk: 0,
        }
    }

    #[test]
    fn a_position_inside_lies_on_its_grids_map() {
        let m = mapper();
        let at = place(BlockId::from_parts(30, 7, 0, 0), [10.0, 50.0, 20.0], &m).unwrap();
        assert_eq!(at.map, MapName::Overworld);
        // Block (40, 40): x = 40·256 + 10, z = 40·256 + 20.
        assert!((at.at[0] - (40.0 * 256.0 + 10.0 - (28.0 * 256.0 - 128.0))).abs() < 0.01);
        assert!((at.at[1] - ((64.0 * 256.0 + 128.0) - (40.0 * 256.0 + 20.0))).abs() < 0.01);
        assert_eq!(at.at[2], 50.0);
        // A grid block or a legacy dungeon is none of this module's.
        assert!(place(BlockId::from_parts(60, 40, 40, 0), [0.0; 3], &m).is_none());
        assert!(place(BlockId::from_parts(10, 0, 0, 0), [0.0; 3], &m).is_none());
    }

    #[test]
    fn the_graces_of_a_dungeon_stand_at_their_assets() {
        let layout = msb::parse(&build(
            &[],
            &[
                asset("AEG099_060_9000", [10.0, 50.0, 20.0], 30071950),
                asset("AEG099_060_9001", [-30.0, 12.5, 4.0], 30071951),
                // Not a grace of this dungeon's rows; another model.
                asset("AEG099_060_9002", [1.0, 1.0, 1.0], 0),
                asset("AEG099_060_9003", [1.0, 1.0, 1.0], 30081950),
                asset("AEG099_090_9000", [1.0, 1.0, 1.0], 30071952),
            ],
        ))
        .unwrap();
        let m = mapper();
        let block = BlockId::from_parts(30, 7, 0, 0);
        let got = bonfires(block, &layout, &m);
        let px = |x: f32, z: f32| {
            [
                40.0 * 256.0 + x - (28.0 * 256.0 - 128.0),
                (64.0 * 256.0 + 128.0) - (40.0 * 256.0 + z),
            ]
        };
        let [x0, y0] = px(10.0, 20.0);
        let [x1, y1] = px(-30.0, 4.0);
        assert_eq!(
            got,
            vec![(300700, [x0, y0, 50.0]), (300701, [x1, y1, 12.5])]
        );
        // The land's layouts and the legacy dungeons' have none here.
        assert!(bonfires(BlockId::from_parts(60, 40, 40, 0), &layout, &m).is_empty());
        // A dungeon the game places nowhere: none.
        assert!(bonfires(block, &layout, &WorldMapper::default()).is_empty());
    }

    #[test]
    fn a_lift_joins_its_floors_and_two_lifts_side_by_side_stay_apart() {
        let layout = msb::parse(&build(
            &[],
            &[
                // A lift of two floors, 50 m apart.
                asset("AEG027_016_1000", [0.0, 0.0, 0.0], 30071515),
                asset("AEG027_002_1000", [-5.0, 50.0, 4.0], 30071516),
                asset("AEG027_002_1001", [3.0, 0.0, -4.0], 30071517),
                // Another one 14 m beside it, of three floors, with two
                // levers at its top floor.
                asset("AEG027_054_1000", [14.0, 0.0, 0.0], 30071520),
                asset("AEG027_002_1002", [18.0, 160.0, 4.0], 30071521),
                asset("AEG027_002_1003", [10.0, 80.0, -4.0], 30071522),
                asset("AEG027_002_1004", [18.0, 0.0, 4.0], 30071523),
                asset("AEG027_002_1005", [19.0, 161.0, 5.0], 30071524),
                // A lever of no lift, and one without an entity id.
                asset("AEG027_002_1006", [300.0, 0.0, 0.0], 30071590),
                asset("AEG027_002_1007", [1.0, 20.0, 0.0], 0),
            ],
        ))
        .unwrap();
        let mut lifts = Lifts::default();
        lifts.add_block("m30_07_00_00", &layout, &mapper());
        // A layout of the land has none.
        lifts.add_block("m60_40_40_00", &layout, &mapper());
        let links = lifts.links();
        let floors: Vec<(u32, f32, f32)> = links
            .iter()
            .map(|l| (l.entity, l.from.at[2], l.to.at[2]))
            .collect();
        assert_eq!(
            floors,
            vec![
                (30071516, 50.0, 0.0),
                (30071521, 160.0, 80.0),
                (30071522, 80.0, 0.0),
            ]
        );
        assert!(
            links
                .iter()
                .all(|l| l.two_way && l.kind == LinkKind::Lift && l.from.map == MapName::Overworld)
        );
    }
}
