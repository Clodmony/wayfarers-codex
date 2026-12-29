//! Elden Ring 2018.1 collision tagfiles. Read layout and item sizes from
//! TYPE, including array fields and inherited members. Only the packed
//! codecs, index widths and fixed vector components are format constants.
use super::*;
use crate::havok::{Item, Tagfile, u32_le, u64_le};
use std::collections::BTreeMap;

fn float(b: &[u8], at: usize) -> Result<f32> {
    let v = f32::from_bits(u32_le(b, at)?);
    v.is_finite()
        .then_some(v)
        .ok_or_else(|| format!("non-finite collision value at {at}"))
}
pub(super) fn vector(b: &[u8], i: usize) -> Result<Point> {
    Ok([float(b, i)?, float(b, i + 4)?, float(b, i + 8)?])
}
fn byte(b: &[u8], i: usize) -> Result<u8> {
    b.get(i)
        .copied()
        .ok_or_else(|| format!("collision byte {i} out of range"))
}
fn short(b: &[u8], i: usize) -> Result<usize> {
    Ok(u16::from_le_bytes([byte(b, i)?, byte(b, i + 1)?]) as usize)
}

// Object (or embedded value) in a tagfile.
#[derive(Clone, Copy)]
struct Obj<'a> {
    t: &'a Tagfile<'a>,
    at: usize,
    ty: usize,
}
#[derive(Clone, Copy)]
struct Array<'a> {
    first: Obj<'a>,
    size: usize,
    n: usize,
}
impl<'a> Array<'a> {
    fn checked(t: &'a Tagfile, item: Item) -> Result<Self> {
        let size = t.type_size(item.type_index)?;
        if size == 0
            || item.count > 1 << 24
            || item.offset > t.bytes.len()
            || item.count > (t.bytes.len() - item.offset) / size
        {
            return Err("collision item outside tagfile".into());
        }
        Ok(Self {
            first: Obj {
                t,
                at: item.offset,
                ty: item.type_index,
            },
            n: item.count,
            size,
        })
    }
    fn get(&self, i: usize) -> Result<Obj<'a>> {
        if i >= self.n {
            return Err(format!("collision index {i} >= {}", self.n));
        }
        Ok(Obj {
            at: self.first.at + i * self.size,
            ..self.first
        })
    }
    fn offset(&self, i: usize) -> Result<usize> {
        Ok(self.get(i)?.at)
    }
}
impl<'a> Obj<'a> {
    fn field(self, name: &str) -> Result<usize> {
        Ok(self.at + self.t.field_offset(self.ty, name)?)
    }
    fn embedded(self, name: &str, ty: &str) -> Result<Self> {
        Ok(Self {
            at: self.field(name)?,
            ty: self.t.type_named(ty)?,
            ..self
        })
    }
    fn int(self, name: &str) -> Result<u32> {
        u32_le(self.t.bytes, self.field(name)?)
    }
    fn small(self, name: &str) -> Result<usize> {
        Ok(byte(self.t.bytes, self.field(name)?)? as usize)
    }
    fn vec(self, name: &str) -> Result<Point> {
        vector(self.t.bytes, self.field(name)?)
    }
    fn items(self, name: &str, width: usize) -> Result<Array<'a>> {
        self.array(
            u64_le(self.t.bytes, self.field(name)?)? as usize,
            name,
            width,
        )
    }
    fn relative(self, name: &str, width: usize) -> Result<Array<'a>> {
        // hkRelArray uses a four-byte item index in TAG0.
        self.array(self.int(name)? as usize, name, width)
    }
    fn array(self, index: usize, name: &str, width: usize) -> Result<Array<'a>> {
        if index == 0 {
            return Ok(Array {
                first: self,
                n: 0,
                size: width,
            });
        }
        let a = Array::checked(
            self.t,
            *self.t.items.get(index).ok_or("bad collision item index")?,
        )?;
        if width != 0 && a.size != width {
            return Err(format!("unexpected {name} stride {}", a.size));
        }
        Ok(a)
    }
    fn ptr(self, name: &str) -> Result<Self> {
        self.items(name, 0)?.get(0)
    }
    fn name(self) -> &'a str {
        &self.t.types[self.ty].name
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// MSB metres, degrees about x/y/z, then scale factors as stored.
    pub position: Point,
    pub degrees: Point,
    pub scale: Point,
}
impl Placement {
    pub const IDENTITY: Self = Self {
        position: [0.; 3],
        degrees: [0.; 3],
        scale: [1.; 3],
    };
    fn apply(self, p: Point) -> Point {
        let mut p = std::array::from_fn(|i| p[i] * self.scale[i]);
        // MSB applies scale, rotations X then Z then Y, then translation.
        for i in [0, 2, 1] {
            if self.degrees[i] == 0. {
                continue;
            }
            let (s, c) = self.degrees[i].to_radians().sin_cos();
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            (p[j], p[k]) = (p[j] * c - p[k] * s, p[j] * s + p[k] * c);
        }
        add(p, self.position)
    }

    /// The corners of a box of the member, where the part stands (MSB metres).
    pub fn corners(self, [lo, hi]: [Point; 2]) -> [Point; 8] {
        std::array::from_fn(|k| {
            self.apply(std::array::from_fn(|i| {
                if k >> i & 1 == 0 { lo[i] } else { hi[i] }
            }))
        })
    }
}

pub(super) struct Body {
    filter: u32,
    pub(super) faces: Vec<Triangle>,
    convex: bool,
}
/// Diagnostic metadata counts are per member, before MSB instancing.
#[derive(Default)]
pub struct Member {
    pub(super) bodies: Vec<Body>,
    pub shapes: BTreeMap<String, usize>,
    pub unsupported: BTreeMap<String, usize>,
    pub materials: BTreeMap<i32, usize>,
    pub unknown: usize,
    pub dead: usize,
    pub invalid_keys: usize,
    pub extra_rows: usize,
    pub ambiguous: usize,
    pub posed: usize,
    pub max_radius: f32,
}

impl Member {
    /// Decode a decompressed hkx, using its own binder's decompressed
    /// compendium when present. An unsupported shape is counted, never
    /// replaced by its bounds. Convex shapes use the stored inner hull,
    /// without Havok's solver margin.
    pub fn read(bytes: &[u8], compendium: Option<&[u8]>) -> Result<Self> {
        let t = Tagfile::with_compendium(bytes, compendium)?;
        let mut m = Self::default();
        let system = t.type_named("hknpPhysicsSystemData")?;
        for item in t.items.iter().filter(|it| it.type_index == system) {
            let systems = Array::checked(&t, *item)?;
            for s in 0..systems.n {
                let bodies = systems.get(s)?.items("bodyCinfos", 0)?;
                for i in 0..bodies.n {
                    m.body(bodies.get(i)?)?
                }
            }
        }
        Ok(m)
    }

    /// The corners of every face of its bodies.
    pub(super) fn faces(&self) -> impl Iterator<Item = [Point; 3]> {
        (self.bodies.iter()).flat_map(|b| b.faces.iter().map(|t| t.p))
    }

    fn body(&mut self, c: Obj) -> Result<()> {
        let b = c.t.bytes;
        let shape = c.ptr("shape")?;
        let name = shape.name();
        *self.shapes.entry(name.into()).or_default() += 1;
        let mut faces = vec![];
        let mut convex = false;
        match name {
            "hknpCompressedMeshShape" | "fsnpCustomParamCompressedMeshShape" => {
                self.mesh(shape, &mut faces)?
            }
            "hknpExternMeshShape" => external(shape, &mut faces)?,
            "hknpBoxShape" | "hknpConvexPolytopeShape" => {
                polytope(shape, &mut faces)?;
                convex = true
            }
            _ => {
                *self.unsupported.entry(name.into()).or_default() += 1;
            }
        }
        let pos = c.vec("position")?;
        let at = c.field("orientation")?;
        let q = vector(b, at)?;
        let w = float(b, at + 12)?;
        let norm = dot(q, q) + w * w;
        if (norm - 1.).abs() > 0.001 {
            return Err("non-unit collision orientation".into());
        }
        if pos != [0.; 3] || q != [0.; 3] {
            self.posed += 1
        }
        self.max_radius = self.max_radius.max(float(b, shape.field("convexRadius")?)?);
        for t in &mut faces {
            for p in &mut t.p {
                // q * p * inverse(q), including slightly rounded quaternions.
                *p = add(
                    pos,
                    add(*p, mul(cross(q, add(cross(q, *p), mul(*p, w))), 2. / norm)),
                );
                if !valid(*p) {
                    return Err("invalid body vertex".into());
                }
            }
            if t.material < 0 {
                self.unknown += 1
            } else {
                *self.materials.entry(t.material).or_default() += 1
            }
        }
        self.bodies.push(Body {
            filter: c.int("collisionFilterInfo")?,
            faces,
            convex,
        });
        Ok(())
    }

    // The key array and triangle rows may have different lengths. If the
    // position of an extra row could change the material, leave it unknown.
    fn bindings(&mut self, shape: Obj, bits: usize) -> Result<std::collections::HashMap<u32, i32>> {
        let mut out = std::collections::HashMap::new();
        if shape.name() != "fsnpCustomParamCompressedMeshShape" {
            return Ok(out);
        }
        let b = shape.t.bytes;
        let keys = shape.items("triangleIndexToShapeKey", 4)?;
        if keys.n == 0 {
            return Ok(out);
        }
        let param = shape.ptr("pParam")?;
        let rows = param.items("triangleDataArray", 0)?;
        let ids = param.items("primitiveDataArray", 0)?;
        let extra = rows
            .n
            .checked_sub(keys.n)
            .ok_or("more keys than triangle data")?;
        self.extra_rows += extra;
        let mut materials = Vec::with_capacity(rows.n);
        for i in 0..rows.n {
            let index = rows.get(i)?.int("primitiveDataIndex")?;
            materials.push(ids.get(index as usize)?.int("materialNameData")? as i32)
        }
        let mut end = 0;
        for i in 0..keys.n {
            let stored = u32_le(b, keys.offset(i)?)?;
            if stored == u32::MAX {
                self.invalid_keys += 1;
                continue;
            }
            let key = stored >> (32 - bits);
            end = end.max(i + 1);
            while end < materials.len() && materials[end] == materials[i] {
                end += 1
            }
            if i + extra >= end {
                self.ambiguous += 1;
                continue;
            }
            if let Some(old) = out.insert(key, materials[i])
                && old != materials[i]
            {
                return Err("conflicting material key".into());
            }
        }
        Ok(out)
    }

    fn mesh(&mut self, shape: Obj, out: &mut Vec<Triangle>) -> Result<()> {
        let b = shape.t.bytes;
        let tree = shape
            .ptr("data")?
            .embedded("meshTree", "hknpCompressedMeshShapeTree")?;
        let sections = tree.items("sections", 0)?;
        let primitives = tree.items("primitives", 4)?;
        let shared = tree.items("sharedVertices", 8)?;
        let indices = tree.items("sharedVerticesIndex", 2)?;
        let packed = tree.items("packedVertices", 4)?;
        if sections.n == 0 && primitives.n == 0 {
            return Ok(());
        }
        let dom = tree.field("domain")?;
        let min = vector(b, dom)?;
        let extent = sub(vector(b, dom + 16)?, min);
        let bits = shape.small("numShapeKeyBits")?;
        if !(1..=32).contains(&bits) {
            return Err(format!("unsupported shape key width {bits}"));
        }
        let materials = self.bindings(shape, bits)?;
        for s in 0..sections.n {
            let section = sections.get(s)?;
            let at = section.field("codecParms")?;
            // A shared-only section can store infinity for its unused scale.
            let codec = if section.small("numPackedVertices")? == 0 {
                None
            } else {
                Some((vector(b, at)?, vector(b, at + 12)?))
            };
            let start = section.int("firstPackedVertexIndex")? as usize;
            let first = section.int("firstSharedVertexIndex")? as usize;
            let page = section.small("page")?;
            let count = section.small("numPackedVertices")?;
            let vertex = |i: u8| -> Result<Point> {
                let i = i as usize;
                if i < count {
                    let (base, step) = codec.ok_or("packed vertex without codec")?;
                    let v = u32_le(b, packed.offset(start + i)?)?;
                    let raw = [v & 2047, (v >> 11) & 2047, v >> 22];
                    Ok(std::array::from_fn(|j| base[j] + step[j] * raw[j] as f32))
                } else {
                    let index = short(b, indices.offset(first + i - count)?)? + page * 65536;
                    let v = u64_le(b, shared.offset(index)?)?;
                    let raw = [v & 0x1fffff, (v >> 21) & 0x1fffff, v >> 42];
                    Ok(std::array::from_fn(|j| {
                        min[j] + extent[j] * (raw[j] as f32 / [2097151., 2097151., 4194303.][j])
                    }))
                }
            };
            let begin = section.int("firstPrimitiveIndex")? as usize;
            for i in 0..section.small("numPrimitives")? {
                let p = u32_le(b, primitives.offset(begin + i)?)?.to_le_bytes();
                if p == [0xde, 0xad, 0xde, 0xad] {
                    self.dead += 1;
                    continue;
                }
                let [a, x, c, d] = p;
                if x == d {
                    *self
                        .unsupported
                        .entry("custom primitive".into())
                        .or_default() += 1;
                    continue;
                }
                let key = ((s << 8) | (i << 1)) as u32;
                let mut emit = |key, p| {
                    out.push(Triangle {
                        p,
                        key,
                        source: 0,
                        material: materials.get(&key).copied().unwrap_or(-1),
                    })
                };
                let (u, v, w) = (vertex(a)?, vertex(x)?, vertex(c)?);
                emit(key, [u, v, w]);
                if c != d {
                    emit(key + 1, [u, w, vertex(d)?])
                }
            }
        }
        Ok(())
    }
}

fn external(shape: Obj, out: &mut Vec<Triangle>) -> Result<()> {
    let g = shape.ptr("geometry")?.ptr("geometry")?;
    let v = g.items("vertices", 16)?;
    let faces = g.items("triangles", 16)?;
    for i in 0..faces.n {
        let f = faces.get(i)?;
        let point = |field| vector(g.t.bytes, v.offset(f.int(field)? as usize)?);
        out.push(Triangle {
            p: [point("a")?, point("b")?, point("c")?],
            material: -1,
            key: u32::MAX,
            source: 0,
        })
    }
    Ok(())
}

fn polytope(shape: Obj, out: &mut Vec<Triangle>) -> Result<()> {
    let b = shape.t.bytes;
    let vertices = shape.relative("vertices", 16)?;
    let faces = shape.relative("faces", 4)?;
    let indices = shape.relative("indices", 1)?;
    let planes = shape.relative("planes", 16)?;
    for i in 0..faces.n {
        let face = faces.get(i)?;
        let first = short(b, face.field("firstIndex")?)?;
        let point = |j| {
            vector(
                b,
                vertices.offset(byte(b, indices.offset(first + j)?)? as usize)?,
            )
        };
        let normal = vector(b, planes.offset(i)?)?;
        for j in 2..face.small("numIndices")? {
            let mut p = [point(0)?, point(j - 1)?, point(j)?];
            if dot(normal, cross(sub(p[1], p[0]), sub(p[2], p[0]))) < 0. {
                p.swap(1, 2)
            }
            out.push(Triangle {
                p,
                material: -1,
                key: u32::MAX,
                source: 0,
            })
        }
    }
    Ok(())
}

impl Builder {
    /// Add the decoded member once for each actual placement. A source
    /// index corresponds to one body, even if it shares a shape with others.
    pub fn place(
        &mut self,
        member: &Member,
        label: &str,
        part: &str,
        placement: Placement,
    ) -> Result<()> {
        if !valid(placement.position)
            || !valid(placement.degrees)
            || !valid(placement.scale)
            || placement.scale.contains(&0.)
        {
            return Err(format!("invalid placement {part}"));
        }
        let mirror = placement.scale.iter().product::<f32>() < 0.;
        for (body, b) in member.bodies.iter().enumerate() {
            if b.faces.is_empty() {
                continue;
            }
            let source = self.sources.len() as u32;
            self.sources.push(Source {
                block: self.frame.id,
                layer: None,
                member: label.into(),
                part: part.into(),
                body,
                filter: b.filter,
                convex: b.convex,
            });
            for &t in &b.faces {
                let mut p = t.p.map(|v| self.frame.project(placement.apply(v)));
                if !p.iter().copied().all(valid) {
                    return Err(format!("invalid vertex {part}"));
                }
                if mirror {
                    p.swap(1, 2)
                }
                self.push(Triangle { source, p, ..t });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::havok::tests::{TestType, build, section};

    // Arbitrary field offsets. Two packed and two shared vertices form
    // a quad with a different material on each half.
    fn fixture(bad_index: bool) -> Vec<u8> {
        let types = [
            TestType {
                name: "hknpPhysicsSystemData",
                parent: 0,
                size: 8,
                fields: &[("bodyCinfos", 0)],
            },
            TestType {
                name: "body",
                parent: 0,
                size: 48,
                fields: &[
                    ("shape", 0),
                    ("collisionFilterInfo", 8),
                    ("position", 16),
                    ("orientation", 32),
                ],
            },
            TestType {
                name: "fsnpCustomParamCompressedMeshShape",
                parent: 0,
                size: 32,
                fields: &[
                    ("data", 0),
                    ("numShapeKeyBits", 8),
                    ("convexRadius", 12),
                    ("pParam", 16),
                    ("triangleIndexToShapeKey", 24),
                ],
            },
            TestType {
                name: "data",
                parent: 0,
                size: 72,
                fields: &[("meshTree", 0)],
            },
            TestType {
                name: "hknpCompressedMeshShapeTree",
                parent: 0,
                size: 72,
                fields: &[
                    ("domain", 0),
                    ("sections", 32),
                    ("primitives", 40),
                    ("sharedVertices", 48),
                    ("sharedVerticesIndex", 56),
                    ("packedVertices", 64),
                ],
            },
            TestType {
                name: "section",
                parent: 0,
                size: 40,
                fields: &[
                    ("codecParms", 0),
                    ("firstPackedVertexIndex", 24),
                    ("firstSharedVertexIndex", 28),
                    ("firstPrimitiveIndex", 32),
                    ("page", 36),
                    ("numPackedVertices", 37),
                    ("numPrimitives", 38),
                ],
            },
            TestType {
                name: "word",
                parent: 0,
                size: 4,
                fields: &[],
            },
            TestType {
                name: "shared",
                parent: 0,
                size: 8,
                fields: &[],
            },
            TestType {
                name: "short",
                parent: 0,
                size: 2,
                fields: &[],
            },
            TestType {
                name: "param",
                parent: 0,
                size: 16,
                fields: &[("triangleDataArray", 0), ("primitiveDataArray", 8)],
            },
            TestType {
                name: "row",
                parent: 0,
                size: 4,
                fields: &[("primitiveDataIndex", 0)],
            },
            TestType {
                name: "id",
                parent: 0,
                size: 4,
                fields: &[("materialNameData", 0)],
            },
        ];
        let mut d = [0u8; 280];
        for (i, id) in [
            (0, 2),
            (8, 3),
            (16, 19),
            (56, 4),
            (64, 2),
            (72, 10),
            (80, 11),
            (120, 5),
            (128, 6),
            (136, 7),
            (144, 8),
            (152, 9),
            (197, 2),
            (198, 1),
            (240, 12),
            (248, 13),
            (268, 1),
            (272, 7),
            (276, 9),
        ] {
            d[i] = id
        }
        for (i, x) in [
            (24, 3.0f32),
            (28, 2.),
            (52, 1.),
            (104, 2.),
            (112, 2.),
            (172, 1.),
            (176, 1.),
            (180, 1.),
        ] {
            d[i..i + 4].copy_from_slice(&x.to_le_bytes());
        }
        d[200..204].copy_from_slice(&[0, 1, 2, 3]);
        d[208..216].copy_from_slice(&(0x1fffffu64 | (0x3fffff << 42)).to_le_bytes());
        d[216..224].copy_from_slice(&0x1fffffu64.to_le_bytes());
        d[226] = if bad_index { 2 } else { 1 };
        d[236..240].copy_from_slice(&(2u32 << 22).to_le_bytes());
        d[256..260].copy_from_slice(&0x3fff_ffffu32.to_le_bytes());
        d[260..264].copy_from_slice(&0x7fff_ffffu32.to_le_bytes());
        build(
            &types,
            &d,
            &[
                (1, 0, 1),
                (2, 8, 1),
                (3, 56, 1),
                (4, 88, 1),
                (6, 160, 1),
                (7, 200, 1),
                (8, 208, 2),
                (9, 224, 2),
                (7, 232, 2),
                (10, 240, 1),
                (7, 256, 2),
                (11, 264, 2),
                (12, 272, 2),
            ],
        )
    }

    #[test]
    fn pack_keys_pose_and_frame() {
        let member = Member::read(&fixture(false), None).unwrap();
        assert_eq!(member.posed, 1);
        let mut b = Builder::new(Frame {
            origin: [100., 200., 300.],
            ..Frame::local(BlockId::NONE)
        });
        b.place(
            &member,
            "sample",
            "instance",
            Placement {
                position: [10., 20., 30.],
                degrees: [0., 90., 0.],
                scale: [2., 3., 1.],
            },
        )
        .unwrap();
        let b = b.finish();
        assert_eq!(b.triangles(), 2);
        assert_eq!(b.sources[0].filter, 19);
        assert_eq!(
            support_below(&b, [111.5, 177., 327.]),
            Some((326., Some(7)))
        );
        assert_eq!(
            support_below(&b, [110.5, 179., 327.]),
            Some((326., Some(9)))
        );
        for xy in [[111.5, 177.], [300., 300.]] {
            let mut local = Builder::local(b.frame, xy, 1.).unwrap();
            local
                .place(
                    &member,
                    "sample",
                    "instance",
                    Placement {
                        position: [10., 20., 30.],
                        degrees: [0., 90., 0.],
                        scale: [2., 3., 1.],
                    },
                )
                .unwrap();
            let local = local.finish();
            assert_eq!(local.triangles(), b.window(xy, 1.).unwrap().triangles());
            assert_eq!(stack_at(&local, xy), stack_at(&b, xy));
        }
        assert!(Member::read(&fixture(true), None).is_err());
    }

    #[test]
    fn external_type_id_must_match() {
        let file = fixture(false);
        let ty = file.windows(4).position(|s| s == b"TYPE").unwrap() - 4;
        let ix = file.windows(4).position(|s| s == b"INDX").unwrap() - 4;
        let mut body = file[8..ty].to_vec();
        body.extend(section(b"TCRF", true, &123u64.to_le_bytes()));
        body.extend_from_slice(&file[ix..]);
        let member = section(b"TAG0", false, &body);
        let mut comp = section(b"TCID", true, &123u64.to_le_bytes());
        comp.extend_from_slice(&file[ty..ix]);
        let mut comp = section(b"TCM0", false, &comp);
        assert!(Member::read(&member, None).is_err());
        assert!(Member::read(&member, Some(&comp)).is_ok());
        comp[16] ^= 1;
        assert!(Member::read(&member, Some(&comp)).is_err());
    }
}
