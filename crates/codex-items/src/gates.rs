//! The ways the world state opens and closes (stage 57), found in the
//! game's files for the walking-path graphs
//! (`codex_map::pathgraph::GateSpec`, `codex_core::ways`):
//!
//! - **Doors the player opens** are the map layouts' ObjAct entries
//!   (`EVENT_PARAM_ST` type 7: the asset, its `ObjActParam` row, its flag).
//!   A row whose failure message is 4010 ("Does not open from this side")
//!   is a one-way door; a row that needs a key item (`spQualifiedType` 1)
//!   a locked door. The side it opens from is where the row's dummy point
//!   (`objDummyId`) lies on the door's model (its FLVER), turned by the
//!   asset's yaw. It is open once its flag is on, or a flag the scripts
//!   set after its action (`5:2` IF ObjAct Event Flag, then `2003:66` /
//!   `2003:69` Set Event Flag).
//! - **Gates a lever opens**: a script that waits on a lever's ObjAct and
//!   plays another asset's animation (`2003:18`, `2005:7`); the gate is
//!   open once any flag a script that plays it sets is on (Stormveil's
//!   main gate: its lever, or Gostoc's talk).
//! - **Imp statues' seals**: `common_func` 90005620 (its flag, the
//!   statue).
//! - **Seals that need a key item**: a script that checks the item (`3:4`)
//!   and names a seal's asset (Raya Lucaria's).
//! - **Leyndell's two states**: the Ashen Capital's block (`m11_05`) is
//!   there once flag [`ASHEN_FLAG`] is on, the Royal Capital's (`m11_00`)
//!   until then ([`city_states`]).
//!
//! A door's width and height come from its model's bounding box.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use codex_core::coords::{BlockId, Layer, MapName, WorldMapper};
use codex_core::ways::{Gate, GateKind};
use codex_map::pathgraph::{GateSpec, to_point};

use crate::emevd::{Emevd, Event, arg_i32};
use crate::{Result, Source, msb, parse_block, to_level0};

/// What the build needs of an `ObjActParam` row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ObjActRow {
    /// `actionFailedMsgId` (`EventTextForMap`): 4010 "Does not open from
    /// this side", 4020 "Locked".
    pub failed_msg: i32,
    /// `objDummyId`: the dummy point of the asset's model the player acts
    /// at.
    pub dummy: u16,
    /// `spQualifiedType` and `spQualifiedId`: 1 and a goods id when the
    /// action needs a key item.
    pub item_type: u8,
    pub item: u32,
}

pub type ObjActRows = HashMap<i32, ObjActRow>;

/// "Does not open from this side".
pub const ONE_WAY_MSG: i32 = 4010;

/// The flag the game turns on when Leyndell becomes the Ashen Capital:
/// `common.emevd` event 900 sets it (with 301) once Maliketh is beaten in
/// Crumbling Farum Azula, and the scripts that warp into the capital take
/// `m11_05` while it is on and `m11_00` while it is off
/// (`m60_42_32_00` event 1042322510: "GOTO IF Event Flag 300 ON" before
/// the warp to `m11_05`). Hand-checked.
pub const ASHEN_FLAG: u32 = 300;

/// The common functions of the lifts (90005500 to 90005509): what their
/// levers play is a lift, not a gate.
const LIFT_FUNCS: std::ops::RangeInclusive<u32> = 90005500..=90005509;
/// The imp statue's seal (`common_func`): its flag, the statue.
const IMP_SEAL_FUNC: u32 = 90005620;

/// A model's shape: half its width (local x), its height, its dummy
/// points (reference id, local position, forward direction).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub half_width: f32,
    pub depth: f32,
    pub height: f32,
    pub dummies: Vec<(i16, [f32; 3], [f32; 3])>,
}

/// Reads the bounding box and dummy points of a FLVER model.
pub fn flver_shape(b: &[u8]) -> Option<Shape> {
    if b.get(0..6) != Some(b"FLVER\0") || b.get(6) != Some(&b'L') {
        return None;
    }
    let f = |at: usize| {
        b.get(at..at + 4)
            .map(|s| f32::from_le_bytes(s.try_into().unwrap()))
    };
    let n = u32::from_le_bytes(b.get(0x14..0x18)?.try_into().ok()?) as usize;
    let (min, max) = (
        [f(0x28)?, f(0x2C)?, f(0x30)?],
        [f(0x34)?, f(0x38)?, f(0x3C)?],
    );
    let mut dummies = Vec::with_capacity(n.min(256));
    for k in 0..n.min(1024) {
        let o = 0x80 + k * 0x40;
        let r = i16::from_le_bytes(b.get(o + 0x1C..o + 0x1E)?.try_into().ok()?);
        dummies.push((
            r,
            [f(o)?, f(o + 4)?, f(o + 8)?],
            [f(o + 0x10)?, f(o + 0x14)?, f(o + 0x18)?],
        ));
    }
    Some(Shape {
        half_width: (max[0] - min[0]).abs() / 2.0,
        depth: (max[2] - min[2]).abs(),
        height: (max[1] - min[1]).abs(),
        dummies,
    })
}

/// The models' shapes, read once each from the game's files.
struct Shapes<'a> {
    src: &'a dyn Source,
    known: RefCell<HashMap<String, Option<Shape>>>,
}

impl Shapes<'_> {
    fn of(&self, model: &str) -> Option<Shape> {
        if let Some(s) = self.known.borrow().get(model) {
            return s.clone();
        }
        let m = model.to_ascii_lowercase();
        let shape = m.get(0..6).and_then(|group| {
            let bnd = self
                .src
                .read_file(&format!("/asset/aeg/{group}/{m}.geombnd.dcx"))?;
            let f = codex_map::binder::parse(&bnd)
                .ok()?
                .into_iter()
                .find(|f| f.name.to_ascii_lowercase().ends_with(".flver"))?;
            let at = f.offset as usize;
            flver_shape(bnd.get(at..at + f.size as usize)?)
        });
        self.known
            .borrow_mut()
            .insert(model.to_string(), shape.clone());
        shape
    }
}

/// One run of an event: its instructions with the arguments it was
/// started with.
struct Run {
    func: u32,
    ins: Vec<(i32, i32, Vec<u8>)>,
}

impl Run {
    fn of(e: &Event, func: u32, args: &[u8]) -> Run {
        Run {
            func,
            ins: (0..e.instructions.len())
                .map(|k| {
                    let i = &e.instructions[k];
                    (i.bank, i.id, e.args_of(k, args))
                })
                .collect(),
        }
    }

    fn all(&self, bank: i32, id: i32) -> impl Iterator<Item = &Vec<u8>> + '_ {
        self.ins
            .iter()
            .filter(move |(b, i, _)| *b == bank && *i == id)
            .map(|(_, _, a)| a)
    }

    /// The ObjAct flags it waits on.
    fn objact_waits(&self) -> Vec<i32> {
        self.all(5, 2)
            .map(|a| arg_i32(a, 4))
            .filter(|&f| f > 0)
            .collect()
    }

    /// The flags it turns on.
    fn sets_on(&self) -> Vec<u32> {
        self.all(2003, 66)
            .chain(self.all(2003, 69))
            .filter(|a| a.get(8) == Some(&1))
            .map(|a| arg_i32(a, 4))
            .filter(|&f| f > 0)
            .map(|f| f as u32)
            .collect()
    }

    /// The assets whose animation it plays.
    fn animates(&self) -> Vec<i32> {
        self.all(2003, 18)
            .chain(self.all(2005, 7))
            .map(|a| arg_i32(a, 0))
            .filter(|&e| e > 0)
            .collect()
    }

    /// The key items (goods ids) it checks the player has.
    fn item_checks(&self) -> Vec<u32> {
        self.all(3, 4)
            .chain(self.all(3, 16))
            .filter(|a| a.get(1) == Some(&3) || a.get(1) == Some(&0))
            .map(|a| arg_i32(a, 4))
            .filter(|&i| (8000..9000).contains(&i))
            .map(|i| i as u32)
            .collect()
    }

    /// Every i32 of its arguments (the entities it names).
    fn names(&self) -> HashSet<i32> {
        self.ins
            .iter()
            .flat_map(|(_, _, a)| a.as_chunks::<4>().0.iter().map(|c| i32::from_le_bytes(*c)))
            .filter(|&v| v > 0)
            .collect()
    }
}

/// Every run of a block's script: its own events as they are, and each
/// start of one of its events (`2000:0`) or a common function (`2000:6`)
/// with the arguments given there.
fn runs_of(script: &Emevd, common: Option<&Emevd>) -> Vec<Run> {
    let mut out = Vec::new();
    for e in &script.events {
        if e.params.is_empty() {
            out.push(Run::of(e, 0, &[]));
        }
        for i in &e.instructions {
            let (target, func) = if i.is(2000, 0) {
                (script.get(arg_i32(&i.args, 4) as u32 as u64), 0)
            } else if i.is(2000, 6) {
                let id = arg_i32(&i.args, 4) as u32;
                (common.and_then(|c| c.get(id as u64)), id)
            } else {
                continue;
            };
            if let Some(t) = target {
                out.push(Run::of(t, func, i.args.get(8..).unwrap_or_default()));
            }
        }
    }
    out
}

/// A part's place: map, global position.
fn place(block: BlockId, pos: [f32; 3], mapper: &WorldMapper) -> Option<(MapName, [f32; 3])> {
    let (b, pos) = to_level0(block, pos);
    let g = mapper.to_global(b, pos)?;
    let map = MapName::walking(Layer::of(b, Some(&g)), &g)?;
    Some((map, [g.x, g.y, g.z]))
}

/// A gate at a part, its plane across the part's local z.
#[allow(clippy::too_many_arguments)]
fn spec(
    map: MapName,
    centre: [f32; 3],
    yaw: f32,
    shape: Option<&Shape>,
    kind: GateKind,
    id: u32,
    flags: Vec<u32>,
    source: String,
) -> GateSpec {
    let t = yaw.to_radians();
    // Checked against Stormveil's navmesh: the walkable way through a
    // door runs along (sin, cos) of its yaw in global x, z.
    let normal = [t.sin(), t.cos()];
    let p = to_point(centre);
    let (half_width, height) =
        shape.map_or((2.0, 3.0), |s| (s.half_width.clamp(0.5, 12.0), s.height));
    GateSpec {
        map,
        gate: Gate {
            id,
            kind,
            flags,
            item: None,
            at: p,
            front: None,
            lever: None,
            text: String::new(),
            source,
            hand: false,
        },
        centre,
        normal,
        half_width,
        height,
        block: None,
    }
}

/// The side a door opens from: its row's dummy point on the model, turned
/// into a direction on the map (pixel x east, y south).
fn front_of(shape: Option<&Shape>, dummy: u16, normal: [f32; 2]) -> Option<[f32; 2]> {
    let (_, pos, fwd) = shape?
        .dummies
        .iter()
        .find(|(r, _, _)| *r as i32 == dummy as i32)?;
    // The player stands at the dummy, facing the door along its forward
    // direction: the side is where the dummy stands, or, for a dummy in
    // the door's plane, the side its forward direction comes from.
    let s = if pos[2].abs() >= 0.05 {
        pos[2].signum()
    } else if fwd[2].abs() >= 0.05 {
        -fwd[2].signum()
    } else {
        return None;
    };
    // Global z runs north, the map's y south.
    Some([s * normal[0], -s * normal[1]])
}

/// Hand-checked texts for gates the data finds (asset entity id, text,
/// source).
const HAND_TEXTS: &[(u32, &str, &str)] = &[(
    10001500,
    "Stormveil's main gate: Gostoc opens it when asked at the Stormveil Main Gate grace, or pull its lever inside",
    "m10_00_00_00 events 10002500 (waits on flag 10009355, which Gostoc's talk scripts t3020x1000 set; sets 10000500) and 10002501 (the lever's ObjAct 10003501; sets 10000501)",
)];

/// Leyndell's two states: the Royal Capital's block there while
/// [`ASHEN_FLAG`] is off, the Ashen Capital's once it is on.
pub fn city_states(mapper: &WorldMapper) -> Vec<GateSpec> {
    let source = "common.emevd event 900 sets flag 300 after Maliketh; m60_42_32_00 event \
                  1042322510 warps into m11_05 when it is on, m11_00 when not";
    [
        (
            11u8,
            0u8,
            GateKind::StateOff,
            "Leyndell, Royal Capital: until the Erdtree burns",
        ),
        (
            11,
            5,
            GateKind::StateOn,
            "Leyndell, Ashen Capital: once the Erdtree has burned (after Maliketh)",
        ),
    ]
    .into_iter()
    .filter_map(|(area, b, kind, text)| {
        let block = BlockId::from_parts(area, b, 0, 0);
        let (map, centre) = place(block, [0.0; 3], mapper)?;
        let mut s = spec(
            map,
            centre,
            0.0,
            None,
            kind,
            11_000_000 + 10_000 * b as u32,
            vec![ASHEN_FLAG],
            source.into(),
        );
        s.gate.text = text.into();
        s.gate.hand = true;
        s.block = Some(block);
        Some(s)
    })
    .collect()
}

/// Every gate of the game's files. `rows`: the `ObjActParam` rows (the
/// running game's; without them only the scripts' gates are found).
pub fn read(src: &dyn Source, mapper: &WorldMapper, rows: &ObjActRows) -> Result<Vec<GateSpec>> {
    let mut scripts: HashMap<String, Emevd> = HashMap::new();
    let mut common: Option<Emevd> = None;
    src.each_emevd(&mut |name, bytes| {
        if let Ok(e) = bytes.and_then(|b| crate::emevd::parse(&b)) {
            if name == "common_func" {
                common = Some(e);
            } else {
                scripts.insert(name.to_string(), e);
            }
        }
    })?;
    let shapes = Shapes {
        src,
        known: RefCell::new(HashMap::new()),
    };
    let mut out: Vec<GateSpec> = Vec::new();
    src.each_msb(&mut |_, _, name, bytes| {
        let (Some(block), Some(script)) = (parse_block(name), scripts.get(name)) else {
            return;
        };
        let Ok(layout) = bytes.and_then(|b| msb::parse(&b)) else {
            return;
        };
        out.extend(of_block(
            name,
            block,
            &layout,
            script,
            common.as_ref(),
            mapper,
            rows,
            &shapes,
        ));
    })?;
    out.extend(city_states(mapper));
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn of_block(
    name: &str,
    block: BlockId,
    layout: &msb::Msb,
    script: &Emevd,
    common: Option<&Emevd>,
    mapper: &WorldMapper,
    rows: &ObjActRows,
    shapes: &Shapes,
) -> Vec<GateSpec> {
    let runs = runs_of(script, common);
    let by_entity: HashMap<i32, usize> = layout
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.kind == msb::PART_ASSET && p.entity > 0)
        .map(|(i, p)| (p.entity, i))
        .collect();
    let yaw = |i: usize| layout.yaws.get(i).copied().unwrap_or(0.0);
    // What the lifts' functions play: lifts, not gates.
    let lifts: HashSet<i32> = runs
        .iter()
        .filter(|r| LIFT_FUNCS.contains(&r.func))
        .flat_map(|r| r.names())
        .collect();
    let mut out: Vec<GateSpec> = Vec::new();
    let mut gate_parts: HashSet<usize> = HashSet::new();
    for oa in &layout.objacts {
        let Some(row) = rows.get(&oa.param) else {
            continue;
        };
        let Some(pi) = usize::try_from(oa.part)
            .ok()
            .filter(|&i| i < layout.parts.len())
        else {
            continue;
        };
        let part = &layout.parts[pi];
        let Some((map, centre)) = place(block, part.pos, mapper) else {
            continue;
        };
        let waiting: Vec<&Run> = runs
            .iter()
            .filter(|r| r.objact_waits().contains(&oa.entity))
            .collect();
        let mut flags: Vec<u32> = waiting.iter().flat_map(|r| r.sets_on()).collect();
        if oa.flag > 0 {
            flags.push(oa.flag as u32);
        }
        flags.sort_unstable();
        flags.dedup();
        let key = row.item_type == 1 && (8000..9000).contains(&row.item);
        if row.failed_msg == ONE_WAY_MSG || key {
            let shape = shapes.of(part.model());
            let kind = if key { GateKind::Key } else { GateKind::OneWay };
            let mut s = spec(
                map,
                centre,
                yaw(pi),
                shape.as_ref(),
                kind,
                // The asset's entity id, else the ObjAct's (assets without
                // one: the ruins' cellar doors).
                if part.entity > 0 {
                    part.entity as u32
                } else {
                    oa.entity.max(0) as u32
                },
                flags,
                format!(
                    "{name}: ObjAct {} on {} (ObjActParam {}{})",
                    oa.entity,
                    part.name,
                    oa.param,
                    if key {
                        format!(", needs goods {}", row.item)
                    } else {
                        ", \"Does not open from this side\"".into()
                    }
                ),
            );
            s.gate.front = front_of(shape.as_ref(), row.dummy, s.normal);
            if key {
                s.gate.item = Some(row.item);
            }
            gate_parts.insert(pi);
            out.push(s);
            continue;
        }
        // A lever: the assets its scripts play, but lifts.
        for r in &waiting {
            for e in r.animates() {
                let Some(&gi) = by_entity.get(&e) else {
                    continue;
                };
                if e == part.entity || lifts.contains(&e) || !gate_parts.insert(gi) {
                    continue;
                }
                let g = &layout.parts[gi];
                let Some((gmap, gcentre)) = place(block, g.pos, mapper) else {
                    continue;
                };
                // Open once any script that plays it has set its flag.
                let mut gflags: Vec<u32> = runs
                    .iter()
                    .filter(|r| r.animates().contains(&e))
                    .flat_map(|r| r.sets_on())
                    .collect();
                if oa.flag > 0 {
                    gflags.push(oa.flag as u32);
                }
                gflags.sort_unstable();
                gflags.dedup();
                let shape = shapes.of(g.model());
                let mut s = spec(
                    gmap,
                    gcentre,
                    yaw(gi),
                    shape.as_ref(),
                    GateKind::Lever,
                    e as u32,
                    gflags,
                    format!(
                        "{name}: {} played by the scripts after the lever {} (ObjAct {}, ObjActParam {})",
                        g.name, part.name, oa.entity, oa.param
                    ),
                );
                s.gate.lever = Some(to_point(centre));
                out.push(s);
            }
        }
    }
    // Imp statues' seals.
    for e in &script.events {
        for i in e.instructions.iter().filter(|i| i.is(2000, 6)) {
            if arg_i32(&i.args, 4) as u32 != IMP_SEAL_FUNC {
                continue;
            }
            let (flag, statue) = (arg_i32(&i.args, 8), arg_i32(&i.args, 12));
            let Some(&pi) = by_entity.get(&statue) else {
                continue;
            };
            let part = &layout.parts[pi];
            let Some((map, centre)) = place(block, part.pos, mapper) else {
                continue;
            };
            if flag <= 0 || !gate_parts.insert(pi) {
                continue;
            }
            let mut s = spec(
                map,
                centre,
                yaw(pi),
                None,
                GateKind::Seal,
                statue as u32,
                vec![flag as u32],
                format!(
                    "{name}: common_func {IMP_SEAL_FUNC} (flag {flag}, statue {})",
                    part.name
                ),
            );
            s.half_width = 3.0;
            out.push(s);
        }
    }
    // Seals a key item opens: a script checks the item and names the
    // seal.
    for r in &runs {
        let items = r.item_checks();
        let Some(&item) = items.first() else {
            continue;
        };
        for e in r.names() {
            let Some(&pi) = by_entity.get(&e) else {
                continue;
            };
            let part = &layout.parts[pi];
            if crate::passages::kind(part.model()) != Some(codex_map::pathgraph::PassageKind::Seal)
                || !gate_parts.insert(pi)
            {
                continue;
            }
            let Some((map, centre)) = place(block, part.pos, mapper) else {
                continue;
            };
            let shape = shapes.of(part.model());
            let mut s = spec(
                map,
                centre,
                yaw(pi),
                shape.as_ref(),
                GateKind::Key,
                e as u32,
                r.sets_on(),
                format!("{name}: a script checks goods {item} at {}", part.name),
            );
            s.gate.item = Some(item);
            out.push(s);
        }
    }
    for s in &mut out {
        if let Some((_, text, source)) = HAND_TEXTS.iter().find(|(id, _, _)| *id == s.gate.id) {
            s.gate.text = text.to_string();
            s.gate.source = format!("{}; {source}", s.gate.source);
            s.gate.hand = true;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A FLVER header with a bounding box and the dummies given (id,
    /// position, forward).
    fn flver(min: [f32; 3], max: [f32; 3], dummies: &[(i16, [f32; 3], [f32; 3])]) -> Vec<u8> {
        let mut b = vec![0u8; 0x80 + dummies.len() * 0x40];
        b[0..6].copy_from_slice(b"FLVER\0");
        b[6] = b'L';
        b[0x14..0x18].copy_from_slice(&(dummies.len() as u32).to_le_bytes());
        for (k, v) in min.iter().chain(max.iter()).enumerate() {
            b[0x28 + 4 * k..0x2C + 4 * k].copy_from_slice(&v.to_le_bytes());
        }
        for (k, (r, p, f)) in dummies.iter().enumerate() {
            let o = 0x80 + k * 0x40;
            for (i, v) in p.iter().chain(f.iter()).enumerate() {
                let at = o + if i < 3 { 4 * i } else { 0x10 + 4 * (i - 3) };
                b[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
            b[o + 0x1C..o + 0x1E].copy_from_slice(&r.to_le_bytes());
        }
        b
    }

    #[test]
    fn a_models_box_and_dummies_are_read() {
        let b = flver(
            [-1.2, 0.0, -0.1],
            [1.2, 3.0, 0.1],
            &[(121, [0.0, 0.0, -0.56], [0.0, 0.0, 0.19])],
        );
        let s = flver_shape(&b).unwrap();
        assert!((s.half_width - 1.2).abs() < 1e-5);
        assert!((s.height - 3.0).abs() < 1e-5);
        assert_eq!(s.dummies, vec![(121, [0.0, 0.0, -0.56], [0.0, 0.0, 0.19])]);
        assert!(flver_shape(b"not a model").is_none());
    }

    #[test]
    fn a_one_way_doors_open_side_is_where_its_dummy_stands_or_faces_from() {
        let normal = [1.0, 0.0];
        // Stormveil's door (AEG219_000, dummy 121): the player stands on
        // the -z side.
        let beside = Shape {
            dummies: vec![(121, [0.0, 0.0, -0.56], [0.0, 0.0, 0.19])],
            ..Shape::default()
        };
        assert_eq!(front_of(Some(&beside), 121, normal), Some([-1.0, -0.0]));
        // A cellar door (AEG110_063, dummy 120) has its dummy in the
        // door's plane, facing +z: the player comes from -z.
        let in_plane = Shape {
            dummies: vec![(120, [0.0, 0.0, 0.0], [0.0, 0.0, 0.21])],
            ..Shape::default()
        };
        assert_eq!(front_of(Some(&in_plane), 120, normal), Some([-1.0, -0.0]));
        // No side to read, or no such dummy: unknown.
        let none = Shape {
            dummies: vec![(120, [0.0, 0.0, 0.0], [0.3, 0.0, 0.0])],
            ..Shape::default()
        };
        assert_eq!(front_of(Some(&none), 120, normal), None);
        assert_eq!(front_of(Some(&beside), 120, normal), None);
        assert_eq!(front_of(None, 121, normal), None);
    }
}
