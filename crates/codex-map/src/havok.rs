//! A reader for Havok 2018 tagfiles (`TAG0`), the format of the game's
//! navmeshes.
//!
//! Written from the files' own structure: a tagfile is a tree of sections
//! (`TAG0` holding `SDKV`, `DATA`, `TYPE` and `INDX`), and it describes its
//! own types. `TYPE` names every type (`TNA1`, strings in `TSTR`) and gives
//! each its parent, size and fields (`TBDY`, field names in `FSTR`), so a
//! reader finds a field's offset by its name instead of hard-coding it.
//! `INDX/ITEM` lists the objects and arrays in `DATA`: an array field
//! (`hkArray`) holds the index of its item in its pointer slot.
//!
//! Only what the navmesh reader needs: types by name, field offsets, items
//! and arrays. Every read is bounds-checked; a damaged file gives an error.

use crate::Result;

/// A section: its tag and the byte range of its body.
#[derive(Clone, Copy, Debug)]
struct Section {
    tag: [u8; 4],
    start: usize,
    end: usize,
}

fn u32_be(b: &[u8], at: usize) -> Result<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_be_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("tagfile truncated at {at:#x}"))
}

pub(crate) fn u32_le(b: &[u8], at: usize) -> Result<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("tagfile truncated at {at:#x}"))
}

pub(crate) fn u64_le(b: &[u8], at: usize) -> Result<u64> {
    b.get(at..at + 8)
        .map(|s| u64::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("tagfile truncated at {at:#x}"))
}

/// The sections directly inside `start..end`. A section header is a
/// big-endian word (top two bits: 0 = holds sections, else data; the rest:
/// size including the header) and a four-letter tag.
fn sections(b: &[u8], start: usize, end: usize) -> Result<Vec<Section>> {
    let mut out = Vec::new();
    let mut at = start;
    while at + 8 <= end {
        let size = (u32_be(b, at)? & 0x3FFF_FFFF) as usize;
        if size < 8 || at + size > end {
            return Err(format!("tagfile section at {at:#x} has a bad size {size}"));
        }
        out.push(Section {
            tag: b[at + 4..at + 8].try_into().unwrap(),
            start: at + 8,
            end: at + size,
        });
        at += size;
    }
    Ok(out)
}

fn child(list: &[Section], tag: &[u8; 4]) -> Result<Section> {
    list.iter()
        .find(|s| &s.tag == tag)
        .copied()
        .ok_or_else(|| format!("tagfile has no {} section", String::from_utf8_lossy(tag)))
}

/// Reads tagfile variable-length numbers. The prefix selects a width,
/// with a further split at 0xe8 for wide template parameters.
struct VarReader<'a> {
    b: &'a [u8],
    at: usize,
    end: usize,
}

impl VarReader<'_> {
    fn more(&self) -> bool {
        self.at < self.end
    }

    fn byte(&mut self) -> Result<u64> {
        if self.at >= self.end {
            return Err("tagfile type table ends early".into());
        }
        self.at += 1;
        Ok(self.b[self.at - 1] as u64)
    }

    fn next(&mut self) -> Result<u64> {
        let first = self.byte()?;
        let (extra, mask) = match first {
            0x00..=0x7F => return Ok(first),
            0x80..=0xBF => (1, 0x3F),
            0xC0..=0xDF => (2, 0x1F),
            0xE0..=0xE7 => (3, 0x07),
            0xE8..=0xEF => (4, 0x07), // e8 7fffffff in collision template parameters
            0xF0..=0xF7 => (4, 0x07),
            _ => return Err(format!("tagfile number {first:#x} not understood")),
        };
        let mut v = first & mask;
        for _ in 0..extra {
            v = (v << 8) | self.byte()?;
        }
        Ok(v)
    }

    fn index(&mut self) -> Result<usize> {
        Ok(self.next()? as usize)
    }
}

/// One field of a type.
#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub offset: usize,
    pub type_index: usize,
}

/// One type of the file's type table.
#[derive(Clone, Debug, Default)]
pub struct Type {
    pub name: String,
    pub parent: usize,
    pub size: Option<usize>,
    pub fields: Vec<Field>,
}

/// One entry of `INDX/ITEM`: `count` values of `type_index` at `offset`
/// (absolute, in the file).
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub type_index: usize,
    pub offset: usize,
    pub count: usize,
}

/// A parsed tagfile: its bytes, type table and items.
pub struct Tagfile<'a> {
    pub bytes: &'a [u8],
    /// Index 0 is "no type".
    pub types: Vec<Type>,
    pub items: Vec<Item>,
}

fn string_table(b: &[u8], s: Section) -> Vec<String> {
    b[s.start..s.end]
        .split(|&c| c == 0)
        .map(|x| String::from_utf8_lossy(x).into_owned())
        .collect()
}

fn lookup(table: &[String], i: usize, what: &str) -> Result<String> {
    table
        .get(i)
        .cloned()
        .ok_or_else(|| format!("tagfile {what} string {i} out of range"))
}

impl<'a> Tagfile<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self> {
        Self::with_compendium(bytes, None)
    }

    /// As parse, resolving external TYPE metadata only against a matching
    /// compendium ID. Items and DATA always belong to the member itself.
    pub(crate) fn with_compendium(bytes: &'a [u8], compendium: Option<&[u8]>) -> Result<Self> {
        let top = sections(bytes, 0, bytes.len())?;
        let tag0 = child(&top, b"TAG0")?;
        let inner = sections(bytes, tag0.start, tag0.end)?;
        let data = child(&inner, b"DATA")?;
        let types = if let Ok(ty) = child(&inner, b"TYPE") {
            Self::read_types(bytes, ty)?
        } else {
            let reference = child(&inner, b"TCRF")?;
            let id = u64_le(&bytes[..reference.end], reference.start)?;
            let c = compendium.ok_or("missing collision compendium")?;
            let root = child(&sections(c, 0, c.len())?, b"TCM0")?;
            let parts = sections(c, root.start, root.end)?;
            let ids = child(&parts, b"TCID")?;
            if !c[ids.start..ids.end]
                .as_chunks::<8>()
                .0
                .contains(&id.to_le_bytes())
            {
                return Err("collision compendium ID mismatch".into());
            }
            Self::read_types(c, child(&parts, b"TYPE")?)?
        };
        let index = child(&inner, b"INDX")?;
        // Items: 12 bytes each (type and flags, offset in DATA, count).
        let is = sections(bytes, index.start, index.end)?;
        let item = child(&is, b"ITEM")?;
        let mut items = Vec::with_capacity((item.end - item.start) / 12);
        let mut at = item.start;
        while at + 12 <= item.end {
            let type_index = (u32_le(bytes, at)? & 0x00FF_FFFF) as usize;
            let offset = data.start + u32_le(bytes, at + 4)? as usize;
            let count = u32_le(bytes, at + 8)? as usize;
            items.push(Item {
                type_index,
                offset,
                count,
            });
            at += 12;
        }
        Ok(Tagfile {
            bytes,
            types,
            items,
        })
    }

    fn read_types(bytes: &[u8], type_sec: Section) -> Result<Vec<Type>> {
        let ts = sections(bytes, type_sec.start, type_sec.end)?;
        let tstr = string_table(bytes, child(&ts, b"TSTR")?);
        let fstr = string_table(bytes, child(&ts, b"FSTR")?);

        // Type names and template parameters.
        let tna = child(&ts, b"TNA1")?;
        let mut r = VarReader {
            b: bytes,
            at: tna.start,
            end: tna.end,
        };
        let count = r.index()?;
        if count > 1 << 20 {
            return Err(format!("tagfile claims {count} types"));
        }
        let mut types = vec![Type::default(); count.max(1)];
        for t in types.iter_mut().skip(1) {
            t.name = lookup(&tstr, r.index()?, "type name")?;
            let params = r.index()?;
            for _ in 0..params {
                r.next()?;
                r.next()?;
            }
        }

        // Type bodies: parent, size and fields.
        let body = child(&ts, b"TBDY")?;
        let mut r = VarReader {
            b: bytes,
            at: body.start,
            end: body.end,
        };
        while r.more() {
            let ti = r.index()?;
            if ti == 0 {
                continue;
            }
            let parent = r.index()?;
            let flags = r.next()?;
            let mut t = Type {
                parent,
                ..Type::default()
            };
            if flags & 0x01 != 0 {
                r.next()?; // format
            }
            if flags & 0x02 != 0 {
                r.next()?; // subtype
            }
            if flags & 0x04 != 0 {
                r.next()?; // version
            }
            if flags & 0x08 != 0 {
                t.size = Some(r.index()?);
                r.next()?; // alignment
            }
            if flags & 0x10 != 0 {
                r.next()?; // type flags
            }
            if flags & 0x20 != 0 {
                // The low 16 bits count the fields.
                let n = (r.next()? & 0xFFFF) as usize;
                for _ in 0..n {
                    let name = lookup(&fstr, r.index()?, "field name")?;
                    r.next()?; // field flags
                    let offset = r.index()?;
                    let type_index = r.index()?;
                    t.fields.push(Field {
                        name,
                        offset,
                        type_index,
                    });
                }
            }
            if flags & 0x40 != 0 {
                let n = r.index()?;
                for _ in 0..n {
                    r.next()?;
                    r.next()?;
                }
            }
            if flags & 0x80 != 0 {
                r.next()?; // attributes
            }
            let slot = types
                .get_mut(ti)
                .ok_or_else(|| format!("tagfile type body for unknown type {ti}"))?;
            t.name = std::mem::take(&mut slot.name);
            *slot = t;
        }

        Ok(types)
    }

    /// The index of the type named `name`.
    pub fn type_named(&self, name: &str) -> Result<usize> {
        self.types
            .iter()
            .position(|t| t.name == name)
            .ok_or_else(|| format!("tagfile has no type {name}"))
    }

    /// The offset of field `field` in type `ti` or one of its parents.
    pub fn field_offset(&self, ti: usize, field: &str) -> Result<usize> {
        let mut t = ti;
        for _ in 0..64 {
            let ty = self
                .types
                .get(t)
                .filter(|_| t != 0)
                .ok_or_else(|| format!("tagfile type has no field {field}"))?;
            if let Some(f) = ty.fields.iter().find(|f| f.name == field) {
                return Ok(f.offset);
            }
            t = ty.parent;
        }
        Err(format!("tagfile type chain too deep looking for {field}"))
    }

    /// The size of type `ti` (inherited from a parent if not its own).
    pub fn type_size(&self, ti: usize) -> Result<usize> {
        let mut t = ti;
        for _ in 0..64 {
            let ty = self
                .types
                .get(t)
                .filter(|_| t != 0)
                .ok_or("tagfile type has no size")?;
            if let Some(s) = ty.size {
                return Ok(s);
            }
            t = ty.parent;
        }
        Err("tagfile type chain too deep".into())
    }

    /// The first item that is an object of type `ti`.
    pub fn item_of_type(&self, ti: usize) -> Option<&Item> {
        self.items.iter().find(|i| i.type_index == ti)
    }

    /// The item an array field (`hkArray`) at `at` points to, as the
    /// absolute offset of its first value and the number of values. An
    /// empty array (item 0) gives `(0, 0)`.
    pub fn array(&self, at: usize) -> Result<(usize, usize)> {
        let idx = u64_le(self.bytes, at)? as usize;
        if idx == 0 {
            return Ok((0, 0));
        }
        let item = self
            .items
            .get(idx)
            .ok_or_else(|| format!("tagfile array points to item {idx} of {}", self.items.len()))?;
        Ok((item.offset, item.count))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Encodes a tagfile number.
    pub fn var(v: u64, out: &mut Vec<u8>) {
        match v {
            0..=0x7F => out.push(v as u8),
            0x80..=0x3FFF => out.extend_from_slice(&[0x80 | (v >> 8) as u8, v as u8]),
            0x4000..=0x1F_FFFF => {
                out.extend_from_slice(&[0xC0 | (v >> 16) as u8, (v >> 8) as u8, v as u8])
            }
            0x0800_0000.. => {
                out.push(0xe8);
                out.extend_from_slice(&(v as u32).to_be_bytes());
            }
            _ => out.extend_from_slice(&[
                0xE0 | (v >> 24) as u8,
                (v >> 16) as u8,
                (v >> 8) as u8,
                v as u8,
            ]),
        }
    }

    pub fn section(tag: &[u8; 4], leaf: bool, body: &[u8]) -> Vec<u8> {
        let size = (body.len() + 8) as u32 | if leaf { 0x4000_0000 } else { 0 };
        let mut out = size.to_be_bytes().to_vec();
        out.extend_from_slice(tag);
        out.extend_from_slice(body);
        out
    }

    /// A type for [`build`]: name, parent index, size, fields (name, offset).
    pub struct TestType<'a> {
        pub name: &'a str,
        pub parent: usize,
        pub size: usize,
        pub fields: &'a [(&'a str, usize)],
    }

    /// Builds a tagfile with these types (index 1 onward), DATA bytes and
    /// items (type, offset in DATA, count); item 0 is the empty item.
    pub fn build<'a>(
        types: &[TestType<'a>],
        data: &[u8],
        items: &[(usize, usize, usize)],
    ) -> Vec<u8> {
        let mut tstr: Vec<&'a str> = Vec::new();
        let mut fstr: Vec<&'a str> = Vec::new();
        let sidx = |list: &mut Vec<&'a str>, s: &'a str| -> u64 {
            if let Some(i) = list.iter().position(|x| *x == s) {
                return i as u64;
            }
            list.push(s);
            (list.len() - 1) as u64
        };
        let mut tna = Vec::new();
        var(types.len() as u64 + 1, &mut tna);
        let mut names = Vec::new();
        for t in types {
            names.push(sidx(&mut tstr, t.name));
        }
        for n in names {
            var(n, &mut tna);
            var(0, &mut tna);
        }
        let mut body = Vec::new();
        for (i, t) in types.iter().enumerate() {
            var(i as u64 + 1, &mut body);
            var(t.parent as u64, &mut body);
            var(0x08 | 0x20, &mut body);
            var(t.size as u64, &mut body);
            var(4, &mut body);
            var(t.fields.len() as u64, &mut body);
            for (name, off) in t.fields {
                let n = sidx(&mut fstr, name);
                var(n, &mut body);
                var(0, &mut body);
                var(*off as u64, &mut body);
                var(0, &mut body);
            }
        }
        let join = |l: &[&str]| {
            let mut v = Vec::new();
            for s in l {
                v.extend_from_slice(s.as_bytes());
                v.push(0);
            }
            v
        };
        let mut type_sec = section(b"TSTR", true, &join(&tstr));
        type_sec.extend(section(b"TNA1", true, &tna));
        type_sec.extend(section(b"FSTR", true, &join(&fstr)));
        type_sec.extend(section(b"TBDY", true, &body));
        let mut item_bytes = vec![0u8; 12];
        for (t, off, count) in items {
            item_bytes.extend_from_slice(&((*t as u32) | 0x1000_0000).to_le_bytes());
            item_bytes.extend_from_slice(&(*off as u32).to_le_bytes());
            item_bytes.extend_from_slice(&(*count as u32).to_le_bytes());
        }
        let mut inner = section(b"SDKV", true, b"20180100");
        inner.extend(section(b"DATA", true, data));
        inner.extend(section(b"TYPE", false, &type_sec));
        inner.extend(section(
            b"INDX",
            false,
            &section(b"ITEM", true, &item_bytes),
        ));
        section(b"TAG0", false, &inner)
    }

    #[test]
    fn numbers_round_trip() {
        for v in [
            0u64,
            1,
            0x7F,
            0x80,
            0x3FFF,
            0x4000,
            0x1F_FFFF,
            0x20_0000,
            0x0FFF_FFFF,
            0x7FFF_FFFF,
        ] {
            let mut b = Vec::new();
            var(v, &mut b);
            let mut r = VarReader {
                b: &b,
                at: 0,
                end: b.len(),
            };
            assert_eq!(r.next().unwrap(), v);
            assert!(!r.more());
        }
    }

    #[test]
    fn finds_types_fields_and_arrays() {
        let mut data = vec![0u8; 32];
        data[8..16].copy_from_slice(&1u64.to_le_bytes()); // array -> item 1
        data.extend_from_slice(&[7, 0, 0, 0, 9, 0, 0, 0]);
        let types = [
            TestType {
                name: "Base",
                parent: 0,
                size: 8,
                fields: &[("first", 0)],
            },
            TestType {
                name: "Thing",
                parent: 1,
                size: 32,
                fields: &[("list", 8)],
            },
            TestType {
                name: "int",
                parent: 0,
                size: 4,
                fields: &[],
            },
        ];
        let file = build(&types, &data, &[(3, 32, 2), (2, 0, 1)]);
        let t = Tagfile::parse(&file).unwrap();
        let thing = t.type_named("Thing").unwrap();
        assert_eq!(t.field_offset(thing, "list").unwrap(), 8);
        assert_eq!(t.field_offset(thing, "first").unwrap(), 0);
        assert!(t.field_offset(thing, "missing").is_err());
        assert_eq!(t.type_size(thing).unwrap(), 32);
        let obj = t.item_of_type(thing).unwrap().offset;
        let (at, n) = t.array(obj + 8).unwrap();
        assert_eq!(n, 2);
        assert_eq!(u32_le(&file, at + 4).unwrap(), 9);
        assert!(t.type_named("Other").is_err());
    }

    #[test]
    fn damaged_files_fail_cleanly() {
        assert!(Tagfile::parse(b"").is_err());
        assert!(Tagfile::parse(&[0u8; 64]).is_err());
        let types = [TestType {
            name: "Thing",
            parent: 0,
            size: 8,
            fields: &[("x", 0)],
        }];
        let good = build(&types, &[0; 8], &[(1, 0, 1)]);
        for cut in [4, 12, 40, good.len() / 2, good.len() - 1] {
            assert!(Tagfile::parse(&good[..cut]).is_err(), "cut at {cut}");
        }
        // An array slot pointing past the items.
        let mut data = vec![0u8; 8];
        data[0..8].copy_from_slice(&99u64.to_le_bytes());
        let file = build(&types, &data, &[(1, 0, 1)]);
        let t = Tagfile::parse(&file).unwrap();
        let obj = t.item_of_type(1).unwrap().offset;
        assert!(t.array(obj).is_err());
    }
}
