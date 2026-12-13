//! Bounds-checked little-endian reads: a damaged or changed file gives an
//! error, never a panic.

use crate::Result;

pub fn slice(b: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    at.checked_add(len)
        .and_then(|end| b.get(at..end))
        .ok_or_else(|| format!("file truncated at {at:#x}"))
}

pub fn u8_at(b: &[u8], at: usize) -> Result<u8> {
    Ok(slice(b, at, 1)?[0])
}

pub fn i32_at(b: &[u8], at: usize) -> Result<i32> {
    Ok(i32::from_le_bytes(slice(b, at, 4)?.try_into().unwrap()))
}

pub fn u64_at(b: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(slice(b, at, 8)?.try_into().unwrap()))
}

/// A 64-bit offset that must point into the file.
pub fn offset_at(b: &[u8], at: usize) -> Result<usize> {
    let v = u64_at(b, at)?;
    usize::try_from(v)
        .ok()
        .filter(|&o| o <= b.len())
        .ok_or_else(|| format!("offset {v:#x} at {at:#x} outside the file"))
}

pub fn f32_at(b: &[u8], at: usize) -> Result<f32> {
    Ok(f32::from_le_bytes(slice(b, at, 4)?.try_into().unwrap()))
}

/// A NUL-terminated UTF-16 string, at most `max` units long.
pub fn utf16_at(b: &[u8], at: usize, max: usize) -> Result<String> {
    let rest = b
        .get(at..)
        .ok_or_else(|| format!("string at {at:#x} outside the file"))?;
    let units: Vec<u16> = rest
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&u| u != 0)
        .take(max)
        .collect();
    Ok(String::from_utf16_lossy(&units))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Appends little-endian values; tests build files with it.
    #[derive(Default)]
    pub struct Writer(pub Vec<u8>);

    impl Writer {
        pub fn len(&self) -> usize {
            self.0.len()
        }
        pub fn is_empty(&self) -> bool {
            self.0.is_empty()
        }
        pub fn i32(&mut self, v: i32) -> &mut Self {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn u64(&mut self, v: u64) -> &mut Self {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn f32(&mut self, v: f32) -> &mut Self {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn zeros(&mut self, n: usize) -> &mut Self {
            self.0.resize(self.0.len() + n, 0);
            self
        }
        pub fn utf16(&mut self, s: &str) -> &mut Self {
            for u in s.encode_utf16().chain([0]) {
                self.0.extend_from_slice(&u.to_le_bytes());
            }
            self
        }
        pub fn align(&mut self, n: usize) -> &mut Self {
            while !self.0.len().is_multiple_of(n) {
                self.0.push(0);
            }
            self
        }
        pub fn put_u64(&mut self, at: usize, v: u64) {
            self.0[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
        pub fn put_i32(&mut self, at: usize, v: i32) {
            self.0[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    #[test]
    fn reads_fail_cleanly_outside_the_file() {
        let b = [1u8, 0, 0, 0, 0x41, 0, 0x42, 0, 0, 0];
        assert_eq!(i32_at(&b, 0).unwrap(), 1);
        assert!(i32_at(&b, 8).is_err());
        assert!(i32_at(&b, usize::MAX - 1).is_err());
        assert!(u64_at(&b, 4).is_err());
        assert_eq!(utf16_at(&b, 4, 100).unwrap(), "AB");
        assert_eq!(utf16_at(&b, 4, 1).unwrap(), "A");
        assert!(utf16_at(&b, 11, 1).is_err());
        let mut w = Writer::default();
        w.u64(4).u64(1 << 40);
        assert_eq!(offset_at(&w.0, 0).unwrap(), 4);
        assert!(offset_at(&w.0, 8).is_err());
    }
}
