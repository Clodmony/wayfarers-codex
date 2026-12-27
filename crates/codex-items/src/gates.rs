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
//! - **Hidden walls** (stage 67): `common_func` 90005525 (its flag, the
//!   wall). With the flag on it switches the wall off at once; else it
//!   waits for any hit of a player, sets the flag and switches it off.
//!   Nothing else is asked for.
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

/// Stable bytes for the effective parameters that affect the walking graph.
/// HashMap iteration order must not force a new build on every launch.
pub fn action_inputs(rows: &ObjActRows) -> Vec<u8> {
    let mut ordered: Vec<_> = rows.iter().collect();
    ordered.sort_unstable_by_key(|(id, _)| **id);
    let mut values = Vec::with_capacity(ordered.len() * 15);
    for (id, row) in ordered {
        values.extend(id.to_le_bytes());
        values.extend(row.failed_msg.to_le_bytes());
        values.extend(row.dummy.to_le_bytes());
        values.push(row.item_type);
        values.extend(row.item.to_le_bytes());
    }
    values
}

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

/// A hidden wall (`common_func`, stage 67): its flag, the wall.
const HIDDEN_WALL_FUNC: u32 = 90005525;

/// The common functions of a boss's fog walls (stage 57b), each started
/// with the boss's defeated flag and the fog wall's asset as its first two
/// arguments: 9005800 the arena's way in (the player walks through and
/// the fight starts; its third argument is the point inside the arena
/// the player comes out at), 9005811, 9005812 and 9005813 every fog wall
/// of the arena (shown until the boss is beaten). (91005600's fog walls
/// stand only in a session with other players: no way closed alone.)
const FOG_ENTRY_FUNC: u32 = 9005800;
const FOG_FUNCS: [u32; 4] = [FOG_ENTRY_FUNC, 9005811, 9005812, 9005813];

/// Ground under water until a lever drains it (stage 57b), by hand.
pub struct Flood {
    pub block: &'static str,
    /// The flooded ground's box on the map (pixel x, y of its middle, half
    /// its extents along x and y) and the water's surface (height).
    pub centre: [f32; 2],
    pub half: [f32; 2],
    pub top: f32,
    /// The flag the draining sets, and the lever's asset.
    pub flag: u32,
    pub lever: i32,
    pub text: &'static str,
    pub source: &'static str,
}

/// The Shadow Keep's Church District: the floor of its basin (458 to 466
/// m, measured on the graph: the Sunken Chapel, the lift down to the
/// Tree-Worship Passage) lies under water until the lever drains it; the
/// ways above it (the Church District Entrance at 481 m) stay dry.
pub const FLOODS: &[Flood] = &[Flood {
    block: "m21_00_00_00",
    centre: [5626.0, 4444.0],
    half: [96.0, 92.0],
    top: 470.0,
    flag: 21000500,
    lever: 21001500,
    text: "The Shadow Keep's Church District is under water: the lever on its walls south of the cathedral drains it",
    source: "m21_00_00_00 event 21002500: after the lever's ObjAct 21003500 a cutscene, flag 21000500 set, the water's collision 21007500 gone",
}];

/// A model's shape: half its width (local x), its height, its dummy
/// points (reference id, local position, forward direction).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// The bounding box (local x, y, z).
    pub min: [f32; 3],
    pub max: [f32; 3],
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
        min,
        max,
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
/// Follow local initializers with their actual arguments. In particular a
/// common call inside a parameterized wrapper is not a call with zero IDs.
/// Cycles in modded scripts are bounded and repeated instances coalesced.
pub(crate) fn initializers(script: &Emevd) -> Vec<crate::emevd::Instruction> {
    let mut calls = Vec::new();
    let mut seen = HashSet::new();
    let mut pending: Vec<_> = script
        .events
        .iter()
        .filter(|e| e.params.is_empty())
        .map(|e| (e, Vec::new()))
        .collect();
    while let Some((event, args)) = pending.pop() {
        for (k, i) in event.instructions.iter().enumerate() {
            if !(i.is(2000, 0) || i.is(2000, 6)) {
                continue;
            }
            let bytes = event.args_of(k, &args);
            if bytes.len() < 8 || !seen.insert((i.id, bytes.clone())) {
                continue;
            }
            if i.id == 0
                && let Some(t) = script.get(arg_i32(&bytes, 4) as u32 as u64)
                && !t.params.is_empty()
                && t.params
                    .iter()
                    .all(|p| p.source.saturating_add(p.len) <= bytes.len() - 8)
            {
                pending.push((t, bytes[8..].to_vec()));
            }
            calls.push(crate::emevd::Instruction {
                args: bytes,
                ..i.clone()
            });
            if calls.len() >= 65536 {
                return calls;
            }
        }
    }
    calls
}

fn runs_of(script: &Emevd, common: Option<&Emevd>) -> Vec<Run> {
    let mut out: Vec<_> = script
        .events
        .iter()
        .filter(|e| e.params.is_empty())
        .map(|e| Run::of(e, 0, &[]))
        .collect();
    for i in initializers(script) {
        let id = arg_i32(&i.args, 4) as u32;
        let target = if i.id == 0 { Some(script) } else { common };
        if let Some(t) = target.and_then(|e| e.get(id as u64)) {
            out.push(Run::of(t, if i.id == 0 { 0 } else { id }, &i.args[8..]));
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
            every: false,
            unless: Vec::new(),
            during: Vec::new(),
            id,
            kind,
            flags,
            item: None,
            at: p,
            front: None,
            lever: None,
            boss: None,
            area: None,
            also: Vec::new(),
            text: String::new(),
            source,
            hand: false,
            free: false,
            lift: None,
        },
        centre,
        normal,
        half_width,
        height,
        block: None,
        zone: None,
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
    for i in initializers(script).into_iter().filter(|i| i.is(2000, 6)) {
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
        // 90005620 compares the inventory register with 1 or 2
        // and consumes that quantity (2003:24). The fourth argument
        // is the second seal asset, zero for a single lock.
        if i.args.len() < 24 {
            continue;
        }
        s.gate.item = Some(codex_core::ways::STONESWORD_KEY);
        if arg_i32(&i.args, 20) > 0 {
            s.gate.also.push(codex_core::ways::STONESWORD_KEY);
        }
        s.half_width = 3.0;
        out.push(s);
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
    out.extend(hidden_walls(
        name,
        block,
        layout,
        script,
        mapper,
        shapes,
        &mut gate_parts,
    ));
    out.extend(fog_walls(
        name,
        block,
        layout,
        script,
        mapper,
        shapes,
        &mut gate_parts,
    ));
    out.extend(floods(name, block, layout, mapper));
    for s in &mut out {
        if let Some((_, text, source)) = HAND_TEXTS.iter().find(|(id, _, _)| *id == s.gate.id) {
            s.gate.text = text.to_string();
            s.gate.source = format!("{}; {source}", s.gate.source);
            s.gate.hand = true;
        }
    }
    out
}

/// A part's scale (1 where the layout gives none).
fn scale_of(layout: &msb::Msb, i: usize) -> [f32; 3] {
    layout.scales.get(i).copied().unwrap_or([1.0; 3]).map(|v| {
        if v.is_finite() && v.abs() > 1e-3 {
            v.abs()
        } else {
            1.0
        }
    })
}

/// The hidden walls of a block ([`HIDDEN_WALL_FUNC`]), each with its
/// real width. A wall an event without a condition switches off at the
/// start is never there (the Road's End Catacombs have one): no gate.
fn hidden_walls(
    name: &str,
    block: BlockId,
    layout: &msb::Msb,
    script: &Emevd,
    mapper: &WorldMapper,
    shapes: &Shapes,
    gate_parts: &mut HashSet<usize>,
) -> Vec<GateSpec> {
    // The assets switched off (2005:3, state 0) by an event's first
    // instruction, before it could wait for anything.
    let gone: HashSet<i32> = script
        .events
        .iter()
        .filter(|e| e.params.is_empty())
        .filter_map(|e| e.instructions.first())
        .filter(|i| i.is(2005, 3) && i.args.get(4) == Some(&0))
        .map(|i| arg_i32(&i.args, 0))
        .collect();
    let mut out = Vec::new();
    for i in initializers(script).into_iter().filter(|i| i.is(2000, 6)) {
        if arg_i32(&i.args, 4) as u32 != HIDDEN_WALL_FUNC {
            continue;
        }
        let (flag, wall) = (arg_i32(&i.args, 8), arg_i32(&i.args, 12));
        let Some(pi) = layout
            .parts
            .iter()
            .position(|p| p.kind == msb::PART_ASSET && p.entity == wall)
        else {
            continue;
        };
        if flag <= 0 || wall <= 0 || gone.contains(&wall) || !gate_parts.insert(pi) {
            continue;
        }
        let part = &layout.parts[pi];
        let Some((map, centre)) = place(block, part.pos, mapper) else {
            continue;
        };
        let shape = shapes.of(part.model());
        let sc = scale_of(layout, pi);
        let mut s = spec(
            map,
            centre,
            yaw(layout, pi),
            shape.as_ref(),
            GateKind::Wall,
            wall as u32,
            vec![flag as u32],
            format!(
                "{name}: common_func {HIDDEN_WALL_FUNC} (flag {flag}, wall {})",
                part.name
            ),
        );
        s.half_width = shape
            .as_ref()
            .map_or(2.0, |m| m.half_width * sc[0])
            .clamp(0.5, 12.0);
        // Only the floor it stands on: many a wall's model is taller than
        // its passage, and a route on the floor above never meets it.
        s.height = 2.0;
        // Across the wall on the map: global z runs north, y south.
        s.gate.front = Some([s.normal[0], -s.normal[1]]);
        out.push(s);
    }
    out
}

/// A fog wall's calls as read: its asset, the boss flags, whether one
/// is the arena's way in, the point inside, the common funcs.
type FogCall = (i32, Vec<u32>, bool, i32, Vec<u32>);

/// A fog wall placed, before its side is known.
struct Wall {
    spec: GateSpec,
    /// Its centre and the boss's point (global metres).
    centre: [f32; 3],
    boss: Option<[f32; 3]>,
    /// A boss without a way in: without its enemy part, the arena is the
    /// middle of its walls.
    middle: bool,
    /// It lets the player into the arena.
    lets_in: bool,
}

/// The bosses' fog walls of a block (stage 57b): every asset a fog
/// wall's common function names ([`FOG_FUNCS`]), open once the boss's
/// defeated flag is on. The arena's way in is passed into the arena
/// before: its `front` is the side away from the boss (where the boss
/// enemy stands, else the point inside the arena the function names). A
/// boss with no way-in call: see the comment in the body.
fn fog_walls(
    name: &str,
    block: BlockId,
    layout: &msb::Msb,
    script: &Emevd,
    mapper: &WorldMapper,
    shapes: &Shapes,
    gate_parts: &mut HashSet<usize>,
) -> Vec<GateSpec> {
    // Fog asset -> (flags, the arena's way in, the point inside, funcs).
    let mut fogs: Vec<FogCall> = Vec::new();
    for i in initializers(script) {
        if !i.is(2000, 6) {
            continue;
        }
        let func = arg_i32(&i.args, 4) as u32;
        if !FOG_FUNCS.contains(&func) {
            continue;
        }
        let (flag, fog) = (arg_i32(&i.args, 8), arg_i32(&i.args, 12));
        if flag <= 0 || fog <= 0 {
            continue;
        }
        let at = match fogs.iter().position(|f| f.0 == fog) {
            Some(k) => k,
            None => {
                fogs.push((fog, Vec::new(), false, 0, Vec::new()));
                fogs.len() - 1
            }
        };
        let f = &mut fogs[at];
        if !f.1.contains(&(flag as u32)) {
            f.1.push(flag as u32);
        }
        if !f.4.contains(&func) {
            f.4.push(func);
        }
        if func == FOG_ENTRY_FUNC {
            f.2 = true;
            f.3 = arg_i32(&i.args, 16);
        }
    }
    let enemy = |e: u32| {
        layout
            .parts
            .iter()
            .find(|p| p.kind == msb::PART_ENEMY && p.entity == e as i32)
            .map(|p| p.pos)
    };
    let region = |e: i32| layout.regions.iter().find(|r| r.entity == e).map(|r| r.pos);
    // The bosses with a way in (a 9005800 call) among their walls. A boss
    // without one is walked into all the same (its walls show once the
    // fight starts): with one wall, the arena behind it is a dead end
    // and the entry side unknown (its enemy part does not always
    // stand in the arena: Sage's
    // Cave's Necromancer Garris waits before his wall until the fight
    // moves him); with more (the Mimic Tear's), each wall lets the player
    // in towards the boss's enemy part (else the middle of the walls)
    // and leaving waits for the defeat.
    let with_entry: HashSet<u32> = fogs
        .iter()
        .filter(|f| f.2)
        .flat_map(|f| f.1.iter().copied())
        .collect();
    let walls_of = |flags: &[u32]| {
        fogs.iter()
            .filter(|f| f.1.iter().any(|x| flags.contains(x)))
            .count()
    };
    let no_way_in: Vec<(i32, bool)> = fogs
        .iter()
        .filter(|f| !f.1.iter().any(|x| with_entry.contains(x)))
        .map(|f| (f.0, walls_of(&f.1) > 1))
        .collect();
    // Each wall: its spec, its centre, the boss's point (global) and the
    // point its front is turned away from (the boss's, or the middle of
    // the arena's walls), and whether it lets the player into the arena.
    let mut walls: Vec<Wall> = Vec::new();
    for (fog, flags, entry, inside, funcs) in fogs {
        let Some(pi) = layout.parts.iter().position(|p| p.entity == fog) else {
            continue;
        };
        if !gate_parts.insert(pi) {
            continue;
        }
        let part = &layout.parts[pi];
        let Some((map, centre)) = place(block, part.pos, mapper) else {
            continue;
        };
        let shape = shapes.of(part.model());
        let sc = scale_of(layout, pi);
        let mut s = spec(
            map,
            centre,
            yaw(layout, pi),
            shape.as_ref(),
            GateKind::Boss,
            fog as u32,
            flags.clone(),
            format!(
                "{name}: {} named by common_func {} (boss flag {})",
                part.name,
                funcs
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
                flags
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
        s.half_width = shape
            .as_ref()
            .map_or(2.0 * sc[0], |m| m.half_width * sc[0])
            .clamp(1.0, 20.0);
        s.height = shape.as_ref().map_or(3.0, |m| m.height * sc[1]).max(2.0);
        // Where the boss stands: its enemy (the flag is its entity id),
        // else the point inside the arena.
        let boss = flags
            .iter()
            .find_map(|&f| enemy(f))
            .or_else(|| (inside > 0).then(|| region(inside)).flatten())
            .and_then(|p| place(block, p, mapper))
            .filter(|(m, _)| *m == map)
            .map(|(_, g)| g);
        let lets_in = match no_way_in.iter().find(|w| w.0 == fog) {
            // The single-wall arenas in 57b have no reliable side
            // evidence. Preserve the diagnostic override, but stop live
            // on either side until defeat or an observed manual crossing.
            Some((_, false)) => {
                s.gate.hand = true;
                s.gate.text = "Check the arena entrance. The entry side is unknown.".into();
                false
            }
            Some((_, true)) => true,
            None => entry,
        };
        let middle = no_way_in.iter().any(|w| w.0 == fog);
        walls.push(Wall {
            spec: s,
            centre,
            boss,
            middle,
            lets_in,
        });
    }
    // A wall without its boss: the boss of another wall of the same flag.
    let known: Vec<(Vec<u32>, [f32; 3])> = walls
        .iter()
        .filter_map(|w| w.boss.map(|b| (w.spec.gate.flags.clone(), b)))
        .collect();
    let centres: Vec<(Vec<u32>, codex_core::coords::MapName, [f32; 3])> = walls
        .iter()
        .map(|w| (w.spec.gate.flags.clone(), w.spec.map, w.centre))
        .collect();
    let mut out = Vec::new();
    for mut w in walls {
        let same = |f: &Vec<u32>| f.iter().any(|x| w.spec.gate.flags.contains(x));
        if w.boss.is_none() {
            w.boss = known.iter().find(|(f, _)| same(f)).map(|(_, b)| *b);
        }
        // The middle of the arena's walls (on the wall's map).
        let group: Vec<[f32; 3]> = centres
            .iter()
            .filter(|(f, m, _)| same(f) && *m == w.spec.map)
            .map(|c| c.2)
            .collect();
        let middle = (group.len() >= 2).then(|| {
            let n = group.len() as f32;
            let sum = group
                .iter()
                .fold([0.0; 3], |a, c| [a[0] + c[0], a[1] + c[1], a[2] + c[2]]);
            [sum[0] / n, sum[1] / n, sum[2] / n]
        });
        let mut s = w.spec;
        s.gate.boss = w.boss.or(middle).map(to_point);
        let inside = if w.middle { w.boss.or(middle) } else { w.boss };
        if let Some(b) = inside.filter(|_| w.lets_in) {
            let side = (b[0] - w.centre[0]) * s.normal[0] + (b[2] - w.centre[2]) * s.normal[1];
            if side.abs() > 0.05 {
                // Away from the arena; global z runs north, the map's y south.
                let k = -side.signum();
                s.gate.front = Some([k * s.normal[0], -k * s.normal[1]]);
            }
        }
        out.push(s);
    }
    out
}

/// A part's turn about the vertical (degrees).
fn yaw(layout: &msb::Msb, i: usize) -> f32 {
    layout.yaws.get(i).copied().unwrap_or(0.0)
}

/// The flooded ground of a block ([`FLOODS`]).
fn floods(name: &str, block: BlockId, layout: &msb::Msb, mapper: &WorldMapper) -> Vec<GateSpec> {
    let mut out = Vec::new();
    for f in FLOODS.iter().filter(|f| f.block == name) {
        let centre = codex_map::pathgraph::from_point(&[f.centre[0], f.centre[1], f.top]);
        let lever = layout
            .parts
            .iter()
            .find(|p| p.entity == f.lever)
            .and_then(|p| place(block, p.pos, mapper));
        // The lever's map (the flood's own: the box is placed on it).
        let Some((map, _)) = lever else {
            continue;
        };
        let mut s = spec(
            map,
            centre,
            0.0,
            None,
            GateKind::Flood,
            f.flag,
            vec![f.flag],
            format!("{name}: {}", f.source),
        );
        // Map x runs east (global x, local x of a turn 0), map y south
        // (local z north).
        s.zone = Some(codex_map::pathgraph::Zone {
            half: f.half,
            top: f.top,
        });
        s.gate.area = Some(f.half);
        s.gate.text = f.text.into();
        s.gate.hand = true;
        s.gate.lever = lever.map(|(_, g)| to_point(g));
        out.push(s);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_inputs_track_conditions_independently_of_row_order() {
        let mut a = ObjActRows::from([(101, ObjActRow::default()), (9, ObjActRow::default())]);
        let b = ObjActRows::from([(9, a[&9]), (101, a[&101])]);
        assert_eq!(action_inputs(&a), action_inputs(&b));
        a.get_mut(&9).unwrap().item = 123;
        assert_ne!(action_inputs(&a), action_inputs(&b));
    }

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

    struct NoFiles;
    impl Source for NoFiles {
        fn each_msb(&self, _each: &mut crate::EachMsb) -> Result<()> {
            Ok(())
        }
    }

    fn part(name: &str, kind: i32, entity: i32, pos: [f32; 3]) -> msb::Part {
        msb::Part {
            name: name.into(),
            kind,
            pos,
            entity,
            instance: 0,
            npc_param: -1,
            talk: 0,
        }
    }

    #[test]
    fn a_nested_seal_call_resolves_the_statue_flag_and_both_key_counts() {
        use crate::links::tests::script;
        let bytes = |words: &[i32]| words.iter().flat_map(|x| x.to_le_bytes()).collect();
        let events = script(&[
            (
                0,
                vec![
                    (2000, 0, bytes(&[0, 100, 90, 200, 300, 0])),
                    (2000, 0, bytes(&[1, 100, 91, 201, 301, 302])),
                ],
                vec![],
            ),
            (
                100,
                vec![(2000, 6, bytes(&[0, 90005620, 0, 0, 0, 0]))],
                vec![(0, 8, 0, 16)],
            ),
        ]);
        let layout = msb::Msb {
            parts: vec![
                part("AEG099_001_0001", msb::PART_ASSET, 200, [10., 0., 0.]),
                part("AEG099_001_0002", msb::PART_ASSET, 201, [20., 0., 0.]),
            ],
            ..Default::default()
        };
        let shapes = Shapes {
            src: &NoFiles,
            known: RefCell::new(HashMap::new()),
        };
        let block = "m60_42_36_00";
        let gates = of_block(
            block,
            parse_block(block).unwrap(),
            &layout,
            &events,
            None,
            &WorldMapper::new(Vec::new()),
            &ObjActRows::new(),
            &shapes,
        );
        for (id, flag, n) in [(200, 90, 1), (201, 91, 2)] {
            let g = &gates.iter().find(|g| g.gate.id == id).unwrap().gate;
            assert_eq!(g.flags, [flag]);
            assert_eq!(g.requirements()[0].count, n);
        }
    }

    #[test]
    fn a_hidden_wall_is_read_with_its_flag_unless_it_is_never_there() {
        use crate::emevd::tests::{build, i};
        let script = crate::emevd::parse(&build(&[
            (
                0,
                vec![
                    i(2000, 6, &[0, 90005525, 30030570, 30031570], &[]),
                    i(2000, 6, &[0, 90005525, 30030575, 30031575], &[]),
                    // Named by the script, not in the layout.
                    i(2000, 6, &[0, 90005525, 30030579, 30031579], &[]),
                    i(2000, 0, &[0, 30032579, 0], &[]),
                ],
            ),
            (30032579, vec![i(2005, 3, &[30031575, 0], &[])]),
        ]))
        .unwrap();
        let layout = msb::Msb {
            parts: vec![
                part("AEG027_069_1", msb::PART_ASSET, 30031570, [40., 10., 0.]),
                part("AEG027_069_2", msb::PART_ASSET, 30031575, [0., 10., 0.]),
            ],
            yaws: vec![90.0, 0.0],
            scales: vec![[1.0; 3]; 2],
            ..Default::default()
        };
        let mapper = WorldMapper::new(Vec::new());
        let shapes = Shapes {
            src: &NoFiles,
            known: RefCell::new(HashMap::new()),
        };
        let block = parse_block("m60_42_36_00").unwrap();
        let mut taken = HashSet::new();
        let walls = hidden_walls("m", block, &layout, &script, &mapper, &shapes, &mut taken);
        assert_eq!(walls.len(), 1);
        let g = &walls[0].gate;
        assert_eq!(
            (g.id, g.kind, &g.flags[..]),
            (30031570, GateKind::Wall, &[30030570][..])
        );
        let f = g.front.unwrap();
        assert!(
            (f[0] - 1.).abs() < 1e-3 && f[1].abs() < 1e-3,
            "turned a quarter"
        );
        // A part another reader took keeps that gate alone.
        assert!(
            hidden_walls("m", block, &layout, &script, &mapper, &shapes, &mut taken).is_empty()
        );
    }

    #[test]
    fn a_bosss_fog_walls_are_read_with_the_arenas_side() {
        use crate::emevd::tests::{build, i};
        // Margit's arena as in m10_00_00_00: the way in (9005800) east of
        // the boss, the way on (9005813) west of him; both shown by
        // 9005811 until flag 10000850.
        let script = crate::emevd::parse(&build(&[(
            0,
            vec![
                i(
                    2000,
                    6,
                    &[
                        0, 9005800, 10000850, 10001850, 10002850, 10002855, 10000850, 10000,
                        10000851, 0,
                    ],
                    &[],
                ),
                i(2000, 6, &[0, 9005811, 10000850, 10001850, 3, 10000851], &[]),
                i(
                    2000,
                    6,
                    &[0, 9005813, 10000850, 10001851, 3, 10000851, 806760],
                    &[],
                ),
                // Another function naming an asset: no fog wall.
                i(2000, 6, &[0, 90005500, 1, 10001852], &[]),
            ],
        )]))
        .unwrap();
        // Turned a quarter: the fog walls' planes run north-south.
        let layout = msb::Msb {
            parts: vec![
                part(
                    "AEG099_002_9001",
                    msb::PART_ASSET,
                    10001850,
                    [40.0, 10.0, 0.0],
                ),
                part(
                    "AEG099_002_9002",
                    msb::PART_ASSET,
                    10001851,
                    [-20.0, 10.0, 0.0],
                ),
                part("c2130_9000", msb::PART_ENEMY, 10000850, [0.0, 10.0, 0.0]),
                part(
                    "AEG099_002_9003",
                    msb::PART_ASSET,
                    10001852,
                    [0.0, 10.0, 50.0],
                ),
            ],
            yaws: vec![90.0, 90.0, 0.0, 0.0],
            scales: vec![[3.0, 2.0, 1.0], [1.0; 3], [1.0; 3], [1.0; 3]],
            ..Default::default()
        };
        let mapper = WorldMapper::new(Vec::new());
        let shapes = Shapes {
            src: &NoFiles,
            known: RefCell::new(HashMap::new()),
        };
        let block = parse_block("m60_42_36_00").unwrap();
        let mut taken = HashSet::new();
        let fogs = fog_walls(
            "m60_42_36_00",
            block,
            &layout,
            &script,
            &mapper,
            &shapes,
            &mut taken,
        );
        assert_eq!(fogs.len(), 2);
        let way_in = fogs.iter().find(|f| f.gate.id == 10001850).unwrap();
        let way_on = fogs.iter().find(|f| f.gate.id == 10001851).unwrap();
        for f in [way_in, way_on] {
            assert_eq!(f.gate.kind, GateKind::Boss);
            assert_eq!(f.gate.flags, vec![10000850]);
            // The boss is named from where he stands.
            let b = f.gate.boss.unwrap();
            let boss = place(block, [0.0, 10.0, 0.0], &mapper).unwrap().1;
            assert!((b[0] - to_point(boss)[0]).abs() < 0.01);
        }
        // Scaled: 2 m per unit of width without a model, times 3.
        assert!((way_in.half_width - 6.0).abs() < 1e-4);
        // The way in opens from the east (map x up), away from the boss.
        let f = way_in.gate.front.unwrap();
        assert!(f[0] > 0.99 && f[1].abs() < 1e-3, "{f:?}");
        // The way on: closed both ways until the boss is beaten.
        assert!(way_on.gate.front.is_none());
        assert!(taken.len() == 2);
    }

    #[test]
    fn a_boss_without_a_way_in_call_is_walked_into_and_not_left() {
        use crate::emevd::tests::{build, i};
        // Two walls only shown by 9005811 / 9005812 (as flag 12020850's in
        // m12_02_00_00), no enemy part of the flag: the arena between them.
        let script = crate::emevd::parse(&build(&[(
            0,
            vec![
                i(2000, 6, &[0, 9005811, 12020850, 12021850, 8, 0], &[]),
                i(2000, 6, &[0, 9005812, 12020850, 12021851, 8, 0, 0], &[]),
            ],
        )]))
        .unwrap();
        let layout = msb::Msb {
            parts: vec![
                part(
                    "AEG099_002_9000",
                    msb::PART_ASSET,
                    12021850,
                    [40.0, 10.0, 0.0],
                ),
                part(
                    "AEG099_002_9001",
                    msb::PART_ASSET,
                    12021851,
                    [-20.0, 10.0, 0.0],
                ),
            ],
            yaws: vec![90.0, 90.0],
            scales: vec![[1.0; 3], [1.0; 3]],
            ..Default::default()
        };
        let mapper = WorldMapper::new(Vec::new());
        let shapes = Shapes {
            src: &NoFiles,
            known: RefCell::new(HashMap::new()),
        };
        let block = parse_block("m60_42_36_00").unwrap();
        let fogs = fog_walls(
            "m60_42_36_00",
            block,
            &layout,
            &script,
            &mapper,
            &shapes,
            &mut HashSet::new(),
        );
        assert_eq!(fogs.len(), 2);
        let east = fogs.iter().find(|f| f.gate.id == 12021850).unwrap();
        let west = fogs.iter().find(|f| f.gate.id == 12021851).unwrap();
        // The boss is taken as the middle of its walls.
        let mid = to_point(place(block, [10.0, 10.0, 0.0], &mapper).unwrap().1);
        assert!((east.gate.boss.unwrap()[0] - mid[0]).abs() < 0.01);
        // Each wall lets the player in from its far side: the east one from
        // the east, the west one from the west; leaving waits for the flag.
        let (e, w) = (east.gate.front.unwrap(), west.gate.front.unwrap());
        assert!(e[0] > 0.99 && e[1].abs() < 1e-3, "{e:?}");
        assert!(w[0] < -0.99 && w[1].abs() < 1e-3, "{w:?}");
        let fresh = codex_core::ways::WorldState::fresh();
        let (out, inn) = (
            [east.gate.at[0] + 5.0, east.gate.at[1], east.gate.at[2]],
            [east.gate.at[0] - 5.0, east.gate.at[1], east.gate.at[2]],
        );
        assert!(east.gate.passable_closed(&fresh, &out, &inn));
        assert!(!east.gate.passable_closed(&fresh, &inn, &out));
        // With its enemy part past the east wall (the Mimic Tear's pit):
        // both walls let the player in from the west, towards it.
        let mut layout = layout;
        layout.parts.push(part(
            "c0000_9010",
            msb::PART_ENEMY,
            12020850,
            [60.0, 10.0, 0.0],
        ));
        layout.yaws.push(0.0);
        layout.scales.push([1.0; 3]);
        let fogs = fog_walls(
            "m60_42_36_00",
            block,
            &layout,
            &script,
            &mapper,
            &shapes,
            &mut HashSet::new(),
        );
        for f in &fogs {
            let v = f.gate.front.unwrap();
            assert!(v[0] < -0.99, "{} {v:?}", f.gate.id);
        }
    }

    #[test]
    fn one_wall_without_an_entry_call_has_no_inferred_front() {
        use crate::emevd::tests::{build, i};
        // As Sage's Cave's Necromancer Garris: one wall shown by 9005813,
        // his enemy part before it (the fight moves him in).
        let script = crate::emevd::parse(&build(&[(
            0,
            vec![i(2000, 6, &[0, 9005813, 31190850, 31191850, 3, 0, 3], &[])],
        )]))
        .unwrap();
        let layout = msb::Msb {
            parts: vec![
                part(
                    "AEG099_001_9002",
                    msb::PART_ASSET,
                    31191850,
                    [10.0, 0.0, 0.0],
                ),
                part("c0000_9001", msb::PART_ENEMY, 31190850, [0.0, 0.0, 0.0]),
            ],
            yaws: vec![90.0, 0.0],
            scales: vec![[1.0; 3], [1.0; 3]],
            ..Default::default()
        };
        let shapes = Shapes {
            src: &NoFiles,
            known: RefCell::new(HashMap::new()),
        };
        let fogs = fog_walls(
            "m60_42_36_00",
            parse_block("m60_42_36_00").unwrap(),
            &layout,
            &script,
            &WorldMapper::new(Vec::new()),
            &shapes,
            &mut HashSet::new(),
        );
        assert_eq!(fogs.len(), 1);
        assert!(fogs[0].gate.front.is_none());
    }
}
