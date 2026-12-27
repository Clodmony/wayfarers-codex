//! Map layouts (MSB, `/map/mapstudio/<block>.msb.dcx`): the parts placed in
//! a block (assets, enemies) and its treasure events.
//!
//! The layout as read from Elden Ring's files (MSB version 73, little
//! endian): after the 16-byte header come lists `MODEL_PARAM_ST`,
//! `EVENT_PARAM_ST`, `POINT_PARAM_ST`, `ROUTE_PARAM_ST`, `LAYER_PARAM_ST`
//! and `PARTS_PARAM_ST`, each `{i32 version, i32 count + 1, u64 name,
//! u64 entry[count], u64 next list}`. Only what item placement needs is
//! read:
//!
//! - an event: name (offset relative to the entry, `+0x00`), type
//!   (`+0x0C`, 4 = treasure) and its type data (offset `+0x20`); a
//!   treasure's type data holds the part index (`+0x08`) and the
//!   `ItemLotParam_map` row (`+0x10`);
//! - a part: name (`+0x00`), type (`+0x0C`, 2 = enemy, 13 = asset),
//!   position in block metres (`+0x20`), entity data (offset `+0x60`; its
//!   first i32 is the entity id) and type data (offset `+0x68`; an
//!   enemy's holds its `NpcParam` row at `+0x0C` and the id of its talk
//!   script at `+0x10`);
//! - a point (region): position in block metres (`+0x14`) and its entity
//!   id, the second i32 of the data at offset `+0x50`. Only points with
//!   an entity id are kept (the game's events name them: where a sending
//!   gate lets the player out);
//! - a spiritspring's point ([`Jump`]): the point's type (`+0x08`: 46 the
//!   jump, 52 the fall, 54 and 55 those of a sealed spring), its shape
//!   (`+0x10`: 2 a sphere, 3 a cylinder, 5 a box) with the shape's sizes
//!   (offset `+0x48`: radius, or radius and height, or width, depth and
//!   height), its turn about the upright axis (`+0x24`) and, for a jump,
//!   the jump height (the first f32 of the type data at offset `+0x58`).

use crate::Result;
use crate::bytes::{f32_at, i32_at, offset_at, utf16_at};

pub const EVENT_TREASURE: i32 = 4;
/// An ObjAct entry (stage 57).
pub const EVENT_OBJACT: i32 = 7;
pub const PART_ENEMY: i32 = 2;
pub const PART_ASSET: i32 = 13;

const MAX_LISTS: usize = 16;
const MAX_ENTRIES: usize = 1 << 20;
const MAX_NAME: usize = 256;

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub kind: i32,
    /// Block-local metres: x east, y up, z north.
    pub pos: [f32; 3],
    /// The entity id (0: none).
    pub entity: i32,
    /// `InstanceID` (0x08): the number the game keys the part by at run
    /// time, usually its name's suffix (`AEG099_870_9000` → 9000) but
    /// not on every layout. The geometry save names an asset by it
    /// (stage 45, [`crate::geom`]).
    pub instance: i32,
    /// An enemy's `NpcParam` row (-1 for other parts).
    pub npc_param: i32,
    /// A character's talk script (`t<id>.esd`; 0 or less: none).
    pub talk: i32,
}

impl Part {
    /// The model the part was placed from: its name without the instance
    /// number (`AEG099_610_9000` → `AEG099_610`) and without the small
    /// block a large block's part comes from (`m60_42_37_00-AEG100_101_1000`
    /// → `AEG100_101`).
    pub fn model(&self) -> &str {
        let name = self
            .name
            .rsplit_once('-')
            .map_or(&self.name[..], |(_, n)| n);
        name.rsplit_once('_').map_or(name, |(m, _)| m)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Treasure {
    /// The developers' name for the event (Japanese notes).
    pub name: String,
    /// Index into [`Msb::parts`] (may be out of range in the game's data).
    pub part: i32,
    /// The `ItemLotParam_map` row.
    pub lot: i32,
}

/// A point of the layout the game's events name by its entity id.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub entity: i32,
    /// In block metres.
    pub pos: [f32; 3],
}

/// A point's type: where the spectral steed is thrown up by a
/// spiritspring's wind, and where a fall is caught by it; the two of a
/// spring sealed by a stone cairn (the Realm of Shadow's).
pub const POINT_JUMP: i32 = 46;
pub const POINT_FALL: i32 = 52;
pub const POINT_SEALED_JUMP: i32 = 54;
pub const POINT_SEALED_FALL: i32 = 55;

/// A spiritspring's point: the wind that throws the steed up, or the
/// space over it in which a fall does no harm.
#[derive(Clone, Debug, PartialEq)]
pub struct Jump {
    /// [`POINT_JUMP`], [`POINT_FALL`] or their sealed forms.
    pub kind: i32,
    /// In block metres: the foot of its shape.
    pub pos: [f32; 3],
    /// Turned about the upright axis, in degrees.
    pub yaw: f32,
    /// Its shape's half width and half depth (a round one: its radius
    /// twice) and its height, in metres; zeros for a bare point.
    pub half: [f32; 2],
    pub tall: f32,
    /// How high the wind throws the steed, in metres (0 for a fall's
    /// point).
    pub height: f32,
    /// The entity id (0: none).
    pub entity: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Msb {
    pub parts: Vec<Part>,
    /// Each part's turn about the vertical (degrees; `parts`' order):
    /// stage 57's doors lie across their local z.
    pub yaws: Vec<f32>,
    /// Each part's scale along its local x, y, z (`+0x38`), by the parts'
    /// order (stage 57b: a fog wall's model is scaled to the doorway).
    pub scales: Vec<[f32; 3]>,
    /// The ObjAct entries: an asset the player acts on (a door, a lever,
    /// a chest), its `ObjActParam` row and its flag.
    pub objacts: Vec<ObjAct>,
    pub treasures: Vec<Treasure>,
    /// The points with an entity id.
    pub regions: Vec<Region>,
    /// The spiritsprings' points.
    pub jumps: Vec<Jump>,
}

impl Msb {
    pub fn part(&self, index: i32) -> Option<&Part> {
        usize::try_from(index).ok().and_then(|i| self.parts.get(i))
    }
}

/// Every list's name and entry offsets.
fn lists(b: &[u8]) -> Result<Vec<(String, Vec<usize>)>> {
    if b.get(0..4) != Some(b"MSB ") {
        return Err("not an MSB".into());
    }
    let mut out = Vec::new();
    let mut at = 0x10;
    while at != 0 {
        if out.len() == MAX_LISTS {
            return Err("too many lists in the MSB".into());
        }
        let n = i32_at(b, at + 4)?;
        let n = usize::try_from(n)
            .ok()
            .filter(|&n| (1..=MAX_ENTRIES).contains(&n))
            .ok_or_else(|| format!("bad list size {n} at {at:#x}"))?;
        let name = utf16_at(b, offset_at(b, at + 8)?, MAX_NAME)?;
        let mut entries = (0..n)
            .map(|i| offset_at(b, at + 0x10 + 8 * i))
            .collect::<Result<Vec<_>>>()?;
        let next = entries.pop().unwrap_or(0);
        out.push((name, entries));
        if next != 0 && next <= at {
            return Err(format!("MSB list at {next:#x} points backwards"));
        }
        at = next;
    }
    Ok(out)
}

fn rel(b: &[u8], entry: usize, field: usize) -> Result<usize> {
    let o = offset_at(b, entry + field)?;
    entry
        .checked_add(o)
        .filter(|&a| a <= b.len())
        .ok_or_else(|| format!("relative offset at {:#x} outside the file", entry + field))
}

fn read_part(b: &[u8], o: usize) -> Result<Part> {
    let name = utf16_at(b, rel(b, o, 0)?, MAX_NAME)?;
    let instance = i32_at(b, o + 0x08)?;
    let kind = i32_at(b, o + 0x0C)?;
    let pos = [
        f32_at(b, o + 0x20)?,
        f32_at(b, o + 0x24)?,
        f32_at(b, o + 0x28)?,
    ];
    let entity = match offset_at(b, o + 0x60)? {
        0 => 0,
        _ => i32_at(b, rel(b, o, 0x60)?)?,
    };
    let (npc_param, talk) = if kind == PART_ENEMY {
        let data = rel(b, o, 0x68)?;
        (i32_at(b, data + 0x0C)?, i32_at(b, data + 0x10)?)
    } else {
        (-1, 0)
    };
    Ok(Part {
        name,
        kind,
        pos,
        entity,
        instance,
        npc_param,
        talk,
    })
}

/// A point with an entity id; `None` without one.
fn read_region(b: &[u8], o: usize) -> Result<Option<Region>> {
    if offset_at(b, o + 0x50)? == 0 {
        return Ok(None);
    }
    let entity = i32_at(b, rel(b, o, 0x50)? + 4)?;
    if entity <= 0 {
        return Ok(None);
    }
    Ok(Some(Region {
        entity,
        pos: [
            f32_at(b, o + 0x14)?,
            f32_at(b, o + 0x18)?,
            f32_at(b, o + 0x1C)?,
        ],
    }))
}

/// A spiritspring's point; `None` for any other point.
fn read_jump(b: &[u8], o: usize) -> Result<Option<Jump>> {
    let kind = i32_at(b, o + 0x08)?;
    if ![POINT_JUMP, POINT_FALL, POINT_SEALED_JUMP, POINT_SEALED_FALL].contains(&kind) {
        return Ok(None);
    }
    let shape = i32_at(b, o + 0x10)?;
    let dims = |n: usize| -> Result<[f32; 3]> {
        let mut d = [0.0; 3];
        if offset_at(b, o + 0x48)? != 0 {
            let at = rel(b, o, 0x48)?;
            for (k, v) in d.iter_mut().enumerate().take(n) {
                *v = f32_at(b, at + 4 * k)?;
            }
        }
        Ok(d)
    };
    // Circle, sphere, cylinder (radius, height), rectangle, box (width,
    // depth, height).
    let (half, tall) = match shape {
        1 | 2 => {
            let d = dims(1)?;
            ([d[0], d[0]], 0.0)
        }
        3 => {
            let d = dims(2)?;
            ([d[0], d[0]], d[1])
        }
        4 => {
            let d = dims(2)?;
            ([d[0] / 2.0, d[1] / 2.0], 0.0)
        }
        5 => {
            let d = dims(3)?;
            ([d[0] / 2.0, d[1] / 2.0], d[2])
        }
        _ => ([0.0; 2], 0.0),
    };
    let entity = match offset_at(b, o + 0x50)? {
        0 => 0,
        _ => i32_at(b, rel(b, o, 0x50)? + 4)?,
    };
    let height = match (kind, offset_at(b, o + 0x58)?) {
        (POINT_JUMP | POINT_SEALED_JUMP, 1..) => f32_at(b, rel(b, o, 0x58)?)?,
        _ => 0.0,
    };
    Ok(Some(Jump {
        kind,
        pos: [
            f32_at(b, o + 0x14)?,
            f32_at(b, o + 0x18)?,
            f32_at(b, o + 0x1C)?,
        ],
        yaw: f32_at(b, o + 0x24)?,
        half,
        tall,
        height,
        entity: entity.max(0),
    }))
}

/// An ObjAct entry of the events (type 7): what the player acts on.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ObjAct {
    /// The entry's own entity id: the "ObjAct event flag" the scripts
    /// wait on (`5:2`).
    pub entity: i32,
    /// The asset's index in `parts`.
    pub part: i32,
    /// The `ObjActParam` row.
    pub param: i32,
    /// The flag the game keeps once the action is done (0: none).
    pub flag: i32,
}

/// An ObjAct entry; `None` for any other event.
fn read_objact(b: &[u8], o: usize) -> Result<Option<ObjAct>> {
    if i32_at(b, o + 0x0C)? != EVENT_OBJACT {
        return Ok(None);
    }
    let d = rel(b, o, 0x20)?;
    Ok(Some(ObjAct {
        entity: i32_at(b, d)?,
        part: i32_at(b, d + 4)?,
        param: i32_at(b, d + 8)?,
        flag: i32_at(b, d + 0x10)?,
    }))
}

/// Reads the parts, treasure events and named points of an unpacked MSB.
pub fn parse(b: &[u8]) -> Result<Msb> {
    let mut msb = Msb::default();
    for (name, entries) in lists(b)? {
        match name.as_str() {
            "EVENT_PARAM_ST" => {
                // An ObjAct that cannot be read is left out (stage 57's
                // gates only).
                msb.objacts = entries
                    .iter()
                    .filter_map(|&o| read_objact(b, o).ok().flatten())
                    .collect();
                for o in entries {
                    if i32_at(b, o + 0x0C)? != EVENT_TREASURE {
                        continue;
                    }
                    let t = rel(b, o, 0x20)?;
                    msb.treasures.push(Treasure {
                        name: utf16_at(b, rel(b, o, 0)?, MAX_NAME)?,
                        part: i32_at(b, t + 0x08)?,
                        lot: i32_at(b, t + 0x10)?,
                    });
                }
            }
            // A point that cannot be read is left out: the items do not
            // depend on them.
            "POINT_PARAM_ST" => {
                msb.jumps = entries
                    .iter()
                    .filter_map(|&o| read_jump(b, o).ok().flatten())
                    .collect();
                msb.regions = entries
                    .into_iter()
                    .filter_map(|o| read_region(b, o).ok().flatten())
                    .collect();
            }
            "PARTS_PARAM_ST" => {
                msb.yaws = entries
                    .iter()
                    .map(|&o| f32_at(b, o + 0x30).unwrap_or(0.0))
                    .collect();
                msb.scales = entries
                    .iter()
                    .map(|&o| {
                        let f = |k: usize| f32_at(b, o + 0x38 + 4 * k).unwrap_or(1.0);
                        [f(0), f(1), f(2)]
                    })
                    .collect();
                msb.parts = entries
                    .into_iter()
                    .map(|o| read_part(b, o))
                    .collect::<Result<_>>()?;
            }
            _ => {}
        }
    }
    Ok(msb)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::bytes::tests::Writer;

    /// A part for [`build`].
    pub struct P<'a> {
        pub name: &'a str,
        pub kind: i32,
        pub pos: [f32; 3],
        pub entity: i32,
        pub npc: i32,
        pub talk: i32,
    }

    /// A part name's instance number (`AEG099_870_9001` → 9001), the
    /// `InstanceID` the test layouts give their parts (0 without one).
    pub fn suffix(name: &str) -> i32 {
        name.rsplit_once('_')
            .and_then(|(_, n)| n.parse().ok())
            .unwrap_or(0)
    }

    /// Sets part `index`'s `InstanceID` in a layout [`build`] made (one
    /// whose instance is not its name's suffix).
    pub fn set_instance(b: &mut [u8], index: usize, instance: i32) {
        let lists = lists(b).unwrap();
        let (_, parts) = lists.iter().find(|(n, _)| n == "PARTS_PARAM_ST").unwrap();
        let o = parts[index];
        b[o + 0x08..o + 0x0C].copy_from_slice(&instance.to_le_bytes());
    }

    /// Builds an MSB in the layout [`parse`] reads: a model list (empty),
    /// the events (treasures `(name, part, lot)` and one other event) and
    /// the parts.
    pub fn build(treasures: &[(&str, i32, i32)], parts: &[P]) -> Vec<u8> {
        build_with_regions(treasures, parts, &[])
    }

    /// [`build`] with a point list `(entity, position)` between the
    /// events and the parts.
    pub fn build_with_regions(
        treasures: &[(&str, i32, i32)],
        parts: &[P],
        regions: &[(i32, [f32; 3])],
    ) -> Vec<u8> {
        build_with_points(treasures, parts, regions, &[])
    }

    /// A spiritspring's point for [`build_with_points`]: its type, its
    /// shape with the shape's sizes, where it is, and the jump height.
    pub struct J {
        pub kind: i32,
        pub shape: i32,
        pub sizes: &'static [f32],
        pub pos: [f32; 3],
        pub height: f32,
    }

    /// [`build_with_regions`] with spiritspring points after the others.
    pub fn build_with_points(
        treasures: &[(&str, i32, i32)],
        parts: &[P],
        regions: &[(i32, [f32; 3])],
        jumps: &[J],
    ) -> Vec<u8> {
        let mut w = Writer::default();
        w.0.extend_from_slice(b"MSB ");
        w.i32(1).i32(0x10).i32(0);
        // Lists: header {version, count + 1, name, entries..., next}.
        let list = |w: &mut Writer, name: &str, n: usize| -> (usize, usize) {
            let at = w.len();
            w.i32(73).i32(n as i32 + 1).u64(0);
            let slots = w.len();
            w.zeros(8 * (n + 1));
            let name_at = w.len();
            w.utf16(name).align(8);
            w.put_u64(at + 8, name_at as u64);
            (at, slots)
        };
        let (models, slots) = list(&mut w, "MODEL_PARAM_ST", 0);
        let _ = models;
        let events_at = w.len();
        w.put_u64(slots, events_at as u64);
        let n_events = treasures.len() + 1;
        let (_, slots) = list(&mut w, "EVENT_PARAM_ST", n_events);
        for i in 0..n_events {
            let o = w.len();
            w.put_u64(slots + 8 * i, o as u64);
            w.zeros(0x30);
            let name_at = w.len();
            let (name, part, lot, kind) = match treasures.get(i) {
                Some(&(n, p, l)) => (n, p, l, EVENT_TREASURE),
                None => ("not a treasure", 0, 0, 1),
            };
            w.utf16(name).align(8);
            w.put_u64(o, (name_at - o) as u64);
            w.put_i32(o + 0x0C, kind);
            let t = w.len();
            w.put_u64(o + 0x20, (t - o) as u64);
            w.zeros(0x40);
            w.put_i32(t + 0x08, part);
            w.put_i32(t + 0x10, lot);
        }
        let points_at = w.len();
        w.put_u64(slots + 8 * n_events, points_at as u64);
        let (_, slots) = list(&mut w, "POINT_PARAM_ST", regions.len() + jumps.len());
        for (i, (entity, pos)) in regions.iter().enumerate() {
            let o = w.len();
            w.put_u64(slots + 8 * i, o as u64);
            w.zeros(0x68);
            for (k, v) in pos.iter().enumerate() {
                w.0[o + 0x14 + 4 * k..o + 0x18 + 4 * k].copy_from_slice(&v.to_le_bytes());
            }
            let data = w.len();
            w.put_u64(o + 0x50, (data - o) as u64);
            w.i32(-1).i32(*entity).i32(0).i32(0);
        }
        for (i, j) in jumps.iter().enumerate() {
            let o = w.len();
            w.put_u64(slots + 8 * (regions.len() + i), o as u64);
            w.zeros(0x68);
            w.put_i32(o + 0x08, j.kind);
            w.put_i32(o + 0x10, j.shape);
            for (k, v) in j.pos.iter().enumerate() {
                w.0[o + 0x14 + 4 * k..o + 0x18 + 4 * k].copy_from_slice(&v.to_le_bytes());
            }
            w.0[o + 0x24..o + 0x28].copy_from_slice(&(-90.0f32).to_le_bytes());
            let shape = w.len();
            w.put_u64(o + 0x48, (shape - o) as u64);
            for v in j.sizes {
                w.f32(*v);
            }
            w.align(8);
            // The entity data: none set.
            let data = w.len();
            w.put_u64(o + 0x50, (data - o) as u64);
            w.i32(-1).i32(0).i32(0).i32(0);
            let kind = w.len();
            w.put_u64(o + 0x58, (kind - o) as u64);
            w.f32(j.height).i32(-1).i32(-1).i32(0);
        }
        let parts_at = w.len();
        w.put_u64(slots + 8 * (regions.len() + jumps.len()), parts_at as u64);
        let (_, slots) = list(&mut w, "PARTS_PARAM_ST", parts.len());
        for (i, p) in parts.iter().enumerate() {
            let o = w.len();
            w.put_u64(slots + 8 * i, o as u64);
            w.zeros(0x80);
            let name_at = w.len();
            w.utf16(p.name).align(8);
            w.put_u64(o, (name_at - o) as u64);
            w.put_i32(o + 0x08, suffix(p.name));
            w.put_i32(o + 0x0C, p.kind);
            for (k, v) in p.pos.iter().enumerate() {
                w.0[o + 0x20 + 4 * k..o + 0x24 + 4 * k].copy_from_slice(&v.to_le_bytes());
            }
            let ent = w.len();
            w.put_u64(o + 0x60, (ent - o) as u64);
            w.i32(p.entity).i32(0);
            let td = w.len();
            w.put_u64(o + 0x68, (td - o) as u64);
            w.zeros(0x20);
            w.put_i32(td + 0x0C, p.npc);
            w.put_i32(td + 0x10, p.talk);
        }
        w.0
    }

    pub fn elleh_like() -> Vec<u8> {
        build(
            &[
                ("宝死体001", 0, 1042360010),
                ("宝箱", 1, 1042360050),
                ("no part", 7, 1042360070),
            ],
            &[
                P {
                    name: "AEG099_610_9000",
                    kind: PART_ASSET,
                    pos: [35.1, 79.7, -126.4],
                    entity: 0,
                    npc: 0,
                    talk: 0,
                },
                P {
                    name: "AEG099_620_9000",
                    kind: PART_ASSET,
                    pos: [99.3, 64.5, -85.7],
                    entity: 1042361000,
                    npc: 0,
                    talk: 0,
                },
                P {
                    name: "c3200_9000",
                    kind: PART_ENEMY,
                    pos: [-57.0, 92.3, 91.6],
                    entity: 1042360700,
                    npc: 32000010,
                    talk: 0,
                },
            ],
        )
    }

    #[test]
    fn reads_treasures_and_parts() {
        let msb = parse(&elleh_like()).unwrap();
        assert_eq!(msb.treasures.len(), 3);
        assert_eq!(msb.treasures[0].name, "宝死体001");
        assert_eq!(msb.treasures[1].lot, 1042360050);
        assert_eq!(msb.parts.len(), 3);
        let p = msb.part(msb.treasures[1].part).unwrap();
        assert_eq!(p.name, "AEG099_620_9000");
        assert_eq!(p.model(), "AEG099_620");
        let mut big = p.clone();
        big.name = "m60_42_37_00-AEG100_101_1000".into();
        assert_eq!(big.model(), "AEG100_101");
        assert_eq!(p.pos, [99.3, 64.5, -85.7]);
        assert_eq!(p.entity, 1042361000);
        assert_eq!(p.instance, 9000);
        assert_eq!(p.npc_param, -1);
        assert!(msb.part(msb.treasures[2].part).is_none());
        assert!(msb.part(-1).is_none());
        let e = &msb.parts[2];
        assert_eq!(
            (e.kind, e.npc_param, e.entity, e.talk),
            (PART_ENEMY, 32000010, 1042360700, 0)
        );
    }

    #[test]
    fn reads_points_with_an_entity_id() {
        let b = build_with_regions(
            &[],
            &[P {
                name: "AEG099_510_9000",
                kind: PART_ASSET,
                pos: [1.0, 2.0, 3.0],
                entity: 12021203,
                npc: 0,
                talk: 0,
            }],
            &[(12022203, [10.5, -386.7, 20.25]), (0, [1.0, 1.0, 1.0])],
        );
        let msb = parse(&b).unwrap();
        assert_eq!(
            msb.regions,
            [Region {
                entity: 12022203,
                pos: [10.5, -386.7, 20.25]
            }]
        );
        assert_eq!(msb.parts.len(), 1);
        // Cut anywhere: no panic.
        for cut in (0..b.len()).step_by(5) {
            let _ = parse(&b[..cut]);
        }
    }

    #[test]
    fn reads_the_spiritsprings_points() {
        let b = build_with_points(
            &[],
            &[],
            // A point that is no spring's keeps being read.
            &[(1042352500, [1.0, 2.0, 3.0])],
            &[
                // The jump: a sphere, 5 m, 45 m high.
                J {
                    kind: POINT_JUMP,
                    shape: 2,
                    sizes: &[5.0],
                    pos: [-76.9, 253.0, 30.25],
                    height: 45.0,
                },
                // The fall: a cylinder, 17 m wide and 50 m tall.
                J {
                    kind: POINT_FALL,
                    shape: 3,
                    sizes: &[17.0, 50.0],
                    pos: [-76.9, 248.7, 30.25],
                    height: 0.0,
                },
                // A sealed spring's two, the fall as a box.
                J {
                    kind: POINT_SEALED_JUMP,
                    shape: 2,
                    sizes: &[5.0],
                    pos: [42.0, 300.6, -122.4],
                    height: 60.0,
                },
                J {
                    kind: POINT_SEALED_FALL,
                    shape: 5,
                    sizes: &[24.0, 20.0, 66.0],
                    pos: [42.0, 301.4, -122.4],
                    height: 0.0,
                },
                // A point of another kind with the same layout.
                J {
                    kind: 33,
                    shape: 2,
                    sizes: &[5.0],
                    pos: [0.0, 0.0, 0.0],
                    height: 7.0,
                },
            ],
        );
        let msb = parse(&b).unwrap();
        assert_eq!(msb.regions.len(), 1);
        assert_eq!(msb.jumps.len(), 4);
        let j = &msb.jumps[0];
        assert_eq!(
            (j.kind, j.height, j.half, j.tall),
            (POINT_JUMP, 45.0, [5.0, 5.0], 0.0)
        );
        assert_eq!(j.pos, [-76.9, 253.0, 30.25]);
        assert_eq!(j.yaw, -90.0);
        let f = &msb.jumps[1];
        assert_eq!(
            (f.kind, f.height, f.half, f.tall),
            (POINT_FALL, 0.0, [17.0, 17.0], 50.0)
        );
        assert_eq!(
            (msb.jumps[2].kind, msb.jumps[2].height),
            (POINT_SEALED_JUMP, 60.0)
        );
        let f = &msb.jumps[3];
        assert_eq!(
            (f.kind, f.half, f.tall),
            (POINT_SEALED_FALL, [12.0, 10.0], 66.0)
        );
        // Cut anywhere: no panic.
        for cut in (0..b.len()).step_by(5) {
            let _ = parse(&b[..cut]);
        }
    }

    #[test]
    fn damaged_files_give_errors() {
        assert!(parse(b"MSB ").is_err());
        assert!(parse(b"DCX\0 something else entirely").is_err());
        let good = elleh_like();
        // Cut anywhere: an error or a smaller result, never a panic.
        for cut in (0..good.len()).step_by(7) {
            let _ = parse(&good[..cut]);
        }
        // A list size that is absurd.
        let mut bad = good.clone();
        bad[0x14..0x18].copy_from_slice(&(-5i32).to_le_bytes());
        assert!(parse(&bad).is_err());
        // Flipped bytes: no panic.
        for i in (16..good.len()).step_by(3) {
            let mut b = good.clone();
            b[i] ^= 0xA5;
            let _ = parse(&b);
        }
    }
}
