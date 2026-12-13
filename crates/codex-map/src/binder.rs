//! BND4 / BHF4 binder headers (little-endian, Elden Ring layout).
//!
//! Only the layout seen in Elden Ring's menu files is supported: 0x24-byte
//! file headers with compressed size, uncompressed size, 32-bit data offset,
//! ID and name offset, and UTF-16 names.

use crate::Result;

#[derive(Debug, Clone)]
pub struct BinderFile {
    /// The file's id in the binder (a text file's id is its category in
    /// the game's message repository).
    pub id: u32,
    pub name: String,
    pub offset: u64,
    pub size: u64,
}

fn u32_le(b: &[u8], at: usize) -> Result<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("binder truncated at {at:#x}"))
}
fn u64_le(b: &[u8], at: usize) -> Result<u64> {
    b.get(at..at + 8)
        .map(|s| u64::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("binder truncated at {at:#x}"))
}

pub(crate) fn utf16_at(b: &[u8], at: usize) -> String {
    let units: Vec<u16> = b
        .get(at..)
        .unwrap_or_default()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// Parses the file table of a BND4 (data inline) or BHF4 (data in a BDF4).
pub fn parse(header: &[u8]) -> Result<Vec<BinderFile>> {
    let magic = header.get(0..4).ok_or("binder truncated")?;
    if magic != b"BND4" && magic != b"BHF4" {
        return Err(format!("not a BND4/BHF4 binder: {magic:?}"));
    }
    let count = u32_le(header, 0x0C)? as usize;
    let entry_size = u64_le(header, 0x20)? as usize;
    let unicode = header.get(0x30) == Some(&1);
    if entry_size != 0x24 || !unicode {
        return Err(format!(
            "unsupported binder layout: entry size {entry_size:#x}, unicode {unicode}"
        ));
    }
    (0..count)
        .map(|i| {
            let e = 0x40 + i * entry_size;
            Ok(BinderFile {
                id: u32_le(header, e + 0x1C)?,
                size: u64_le(header, e + 0x08)?,
                offset: u32_le(header, e + 0x18)? as u64,
                name: utf16_at(header, u32_le(header, e + 0x20)? as usize),
            })
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Builds a BND4 with inline data, in the layout `parse` reads.
    pub fn bnd4(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = vec![0u8; 0x40 + files.len() * 0x24];
        out[0..4].copy_from_slice(b"BND4");
        out[0x0C..0x10].copy_from_slice(&(files.len() as u32).to_le_bytes());
        out[0x20..0x28].copy_from_slice(&0x24u64.to_le_bytes());
        out[0x30] = 1;
        let mut names = Vec::new();
        for (i, (name, _)) in files.iter().enumerate() {
            let at = out.len() + names.len();
            let e = 0x40 + i * 0x24;
            out[e + 0x20..e + 0x24].copy_from_slice(&(at as u32).to_le_bytes());
            for u in name.encode_utf16().chain([0]) {
                names.extend_from_slice(&u.to_le_bytes());
            }
        }
        out.extend(names);
        for (i, (_, data)) in files.iter().enumerate() {
            let e = 0x40 + i * 0x24;
            let at = out.len();
            out[e + 0x08..e + 0x10].copy_from_slice(&(data.len() as u64).to_le_bytes());
            out[e + 0x18..e + 0x1C].copy_from_slice(&(at as u32).to_le_bytes());
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn parses_built_binder() {
        let b = bnd4(&[("a\\one.tpf", b"111"), ("two.mtmsk", b"2222")]);
        let files = parse(&b).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].name, "a\\one.tpf");
        assert_eq!(files[1].name, "two.mtmsk");
        let f = &files[1];
        assert_eq!(&b[f.offset as usize..(f.offset + f.size) as usize], b"2222");
    }

    #[test]
    fn rejects_other_data() {
        assert!(parse(b"DCX\0 not a binder at all, long enough to read").is_err());
        assert!(parse(b"BN").is_err());
    }
}
