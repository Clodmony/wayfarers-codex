//! Text files (FMG version 2, as in Elden Ring's `/msg/<language>/*.msgbnd.dcx`
//! binders): id → text.
//!
//! Layout as read: byte 2 is the version (2), `+0x0C` the number of id
//! groups, `+0x18` the offset of the string offset table. The groups start
//! at `+0x28`, 16 bytes each: `{i32 first string index, i32 first id,
//! i32 last id, pad}`. Each string offset (u64, 0 = no text) points at a
//! NUL-terminated UTF-16 string.
//!
//! The running game keeps each text file whole in memory, in this layout,
//! with the offsets turned into addresses ([`from_memory`] turns them
//! back): `+0x04` is the file's size, `+0x10` the number of strings.

use std::collections::HashMap;

use crate::Result;
use crate::bytes::{i32_at, offset_at, u8_at, u64_at, utf16_at};

const MAX_TEXT: usize = 4096;
const MAX_IDS: i64 = 1 << 22;

pub fn parse(b: &[u8]) -> Result<HashMap<i32, String>> {
    if u8_at(b, 2)? != 2 || u8_at(b, 1)? != 0 {
        return Err("not a version 2 little-endian FMG".into());
    }
    let groups = i32_at(b, 0x0C)?;
    if !(0..=1 << 20).contains(&groups) {
        return Err(format!("bad FMG group count {groups}"));
    }
    let table = offset_at(b, 0x18)?;
    let mut out = HashMap::new();
    let mut ids = 0i64;
    for g in 0..groups as usize {
        let at = 0x28 + g * 16;
        let (index, first, last) = (i32_at(b, at)?, i32_at(b, at + 4)?, i32_at(b, at + 8)?);
        let span = last as i64 - first as i64 + 1;
        ids += span.max(0);
        if index < 0 || span < 0 || ids > MAX_IDS {
            return Err(format!("bad FMG group {g}"));
        }
        for k in 0..span as usize {
            let at = table + 8 * (index as usize + k);
            let s = offset_at(b, at)?;
            if s != 0 {
                let text = utf16_at(b, s, MAX_TEXT)?;
                out.insert(first + k as i32, text);
            }
        }
    }
    Ok(out)
}

/// The header's length, and the largest text file taken from memory.
pub const HEADER: usize = 0x28;
const MAX_FILE: usize = 64 << 20;

/// The size of the text file whose first [`HEADER`] bytes are `header`,
/// as the header says; an error if it is no such file.
pub fn size_in_header(header: &[u8]) -> Result<usize> {
    if header.len() < HEADER || u8_at(header, 0)? != 0 || u8_at(header, 1)? != 0 {
        return Err("no text file here".into());
    }
    if u8_at(header, 2)? != 2 {
        return Err("not a version 2 text file".into());
    }
    let size = i32_at(header, 4)? as u32 as usize;
    if !(HEADER..=MAX_FILE).contains(&size) {
        return Err(format!("unlikely text file size {size}"));
    }
    Ok(size)
}

/// A text file as the game holds it in memory at address `base` (`image`:
/// its bytes, as long as its header says) in the file's own layout: the
/// address of the string table and the strings' addresses are offsets
/// again. Offsets that are already offsets stay.
pub fn from_memory(mut image: Vec<u8>, base: u64) -> Result<Vec<u8>> {
    if size_in_header(&image)? != image.len() {
        return Err("the text file's size is not its header's".into());
    }
    let len = image.len() as u64;
    let rebase = |v: u64| -> Result<u64> {
        match v.checked_sub(base) {
            _ if v <= len => Ok(v),
            Some(off) if off <= len => Ok(off),
            _ => Err(format!("address {v:#x} outside the text file at {base:#x}")),
        }
    };
    let table = rebase(u64_at(&image, 0x18)?)?;
    image[0x18..0x20].copy_from_slice(&table.to_le_bytes());
    let strings = i32_at(&image, 0x10)?;
    if !(0..=MAX_IDS as i32).contains(&strings) {
        return Err(format!("bad string count {strings}"));
    }
    for k in 0..strings as usize {
        let at = table as usize + 8 * k;
        let v = u64_at(&image, at)?;
        if v != 0 {
            let off = rebase(v)?;
            image[at..at + 8].copy_from_slice(&off.to_le_bytes());
        }
    }
    Ok(image)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::bytes::tests::Writer;

    /// Builds an FMG with one group per run of consecutive ids.
    pub fn build(texts: &[(i32, Option<&str>)]) -> Vec<u8> {
        let mut sorted = texts.to_vec();
        sorted.sort_by_key(|t| t.0);
        let mut groups: Vec<(usize, i32, i32)> = Vec::new();
        for (i, (id, _)) in sorted.iter().enumerate() {
            match groups.last_mut() {
                Some(g) if g.2 + 1 == *id => g.2 = *id,
                _ => groups.push((i, *id, *id)),
            }
        }
        let mut w = Writer::default();
        w.0.extend_from_slice(&[0, 0, 2, 0]);
        w.i32(0)
            .i32(1)
            .i32(groups.len() as i32)
            .i32(sorted.len() as i32)
            .i32(0);
        w.u64(0); // string table offset, below
        w.zeros(8);
        for g in &groups {
            w.i32(g.0 as i32).i32(g.1).i32(g.2).i32(0);
        }
        let table = w.len();
        w.put_u64(0x18, table as u64);
        w.zeros(8 * sorted.len());
        for (i, (_, text)) in sorted.iter().enumerate() {
            if let Some(t) = text {
                let at = w.len();
                w.put_u64(table + 8 * i, at as u64);
                w.utf16(t);
            }
        }
        let size = w.len() as u32;
        w.0[4..8].copy_from_slice(&size.to_le_bytes());
        w.0
    }

    /// `file` as the game holds it at `base`: addresses for offsets.
    pub fn in_memory(file: &[u8], base: u64) -> Vec<u8> {
        let mut m = file.to_vec();
        let table = u64::from_le_bytes(m[0x18..0x20].try_into().unwrap());
        m[0x18..0x20].copy_from_slice(&(table + base).to_le_bytes());
        let strings = i32::from_le_bytes(m[0x10..0x14].try_into().unwrap()) as usize;
        for k in 0..strings {
            let at = table as usize + 8 * k;
            let v = u64::from_le_bytes(m[at..at + 8].try_into().unwrap());
            if v != 0 {
                m[at..at + 8].copy_from_slice(&(v + base).to_le_bytes());
            }
        }
        m
    }

    #[test]
    fn a_file_in_memory_reads_as_the_file() {
        let file = build(&[
            (10100, Some("Smithing Stone [1]")),
            (10102, None),
            (2900, Some("Golden Rune [1]")),
        ]);
        assert_eq!(size_in_header(&file).unwrap(), file.len());
        let base = 0x7ffa_d23c_0000;
        let memory = in_memory(&file, base);
        assert_ne!(memory, file);
        assert_eq!(from_memory(memory.clone(), base).unwrap(), file);
        // Already offsets: unchanged.
        assert_eq!(from_memory(file.clone(), base).unwrap(), file);
        // Another base, a cut image, no text file: errors, no panic.
        assert!(from_memory(memory.clone(), base + (1 << 32)).is_err());
        assert!(from_memory(memory[..memory.len() - 4].to_vec(), base).is_err());
        assert!(size_in_header(&[0u8; 8]).is_err());
        assert!(size_in_header(&[0xFFu8; 0x28]).is_err());
        for i in 0..memory.len() {
            let mut b = memory.clone();
            b[i] ^= 0x5A;
            let _ = from_memory(b, base);
        }
    }

    #[test]
    fn reads_groups_and_skips_empty_texts() {
        let b = build(&[
            (10100, Some("Smithing Stone [1]")),
            (10101, Some("Smithing Stone [2]")),
            (10102, None),
            (2900, Some("Golden Rune [1]")),
            (8920, Some("Kalé's Bell Bearing")),
        ]);
        let t = parse(&b).unwrap();
        assert_eq!(t.len(), 4);
        assert_eq!(t[&10101], "Smithing Stone [2]");
        assert_eq!(t[&8920], "Kalé's Bell Bearing");
        assert!(!t.contains_key(&10102));
    }

    #[test]
    fn damaged_files_give_errors() {
        assert!(parse(b"").is_err());
        assert!(parse(&[0, 1, 2, 0, 0, 0]).is_err());
        let good = build(&[(1, Some("a")), (2, Some("b")), (7, Some("c"))]);
        for cut in 0..good.len() {
            let _ = parse(&good[..cut]);
        }
        let mut bad = good.clone();
        bad[0x0C..0x10].copy_from_slice(&(-1i32).to_le_bytes());
        assert!(parse(&bad).is_err());
        for i in 0..good.len() {
            let mut b = good.clone();
            b[i] ^= 0x5A;
            let _ = parse(&b);
        }
    }
}
