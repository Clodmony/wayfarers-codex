//! Reading files out of Elden Ring's `DataN.bhd` / `DataN.bdt` archive pairs.
//!
//! The `.bhd` index is RSA-encrypted with a public key; once decrypted it is
//! a BHD5 table of 64-bit path hashes pointing into the `.bdt` data file.
//! Some files have byte ranges encrypted with AES-128-ECB.
//!
//! The public keys are not shipped with the mod: the game's executable holds
//! them as PEM text, and [`find_pem_keys`] picks them out of it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use aes::Aes128;
use aes::cipher::{BlockDecrypt, KeyInit, generic_array::GenericArray};
use base64::Engine;
use num_bigint::BigUint;

use crate::Result;

fn u32_le(b: &[u8], at: usize) -> Result<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("index truncated at {at:#x}"))
}
fn u64_le(b: &[u8], at: usize) -> Result<u64> {
    b.get(at..at + 8)
        .map(|s| u64::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| format!("index truncated at {at:#x}"))
}

/// Path hash used by Elden Ring's BHD5 index: lowercase, forward slashes,
/// rooted at '/', multiply-add with prime 133 over 64 bits.
pub fn path_hash(path: &str) -> u64 {
    let trimmed = path.trim_start_matches(['/', '\\']);
    let mut h: u64 = 0;
    for b in std::iter::once(b'/').chain(trimmed.bytes()) {
        let c = match b {
            b'A'..=b'Z' => b | 32,
            b'\\' => b'/',
            _ => b,
        };
        h = h.wrapping_mul(133).wrapping_add(c as u64);
    }
    h
}

const PEM_BEGIN: &[u8] = b"-----BEGIN RSA PUBLIC KEY-----";
const PEM_END: &[u8] = b"-----END RSA PUBLIC KEY-----";

/// All `RSA PUBLIC KEY` PEM blocks in `bytes` (the game's executable).
pub fn find_pem_keys(bytes: &[u8]) -> Vec<String> {
    let mut keys = Vec::new();
    let mut at = 0;
    while let Some(start) = find(&bytes[at..], PEM_BEGIN).map(|i| at + i) {
        let Some(end) = find(&bytes[start..], PEM_END).map(|i| start + i + PEM_END.len()) else {
            break;
        };
        if end - start < 4096
            && let Ok(text) = std::str::from_utf8(&bytes[start..end])
        {
            keys.push(text.to_string());
        }
        at = end;
    }
    keys
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// An RSA public key: modulus and exponent.
pub struct PublicKey {
    n: BigUint,
    e: BigUint,
}

impl PublicKey {
    /// Parses a PKCS#1 `RSA PUBLIC KEY` PEM block.
    pub fn from_pem(pem: &str) -> Result<Self> {
        let b64: String = pem
            .lines()
            .filter(|l| !l.starts_with("-----"))
            .map(str::trim)
            .collect();
        let der = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| format!("pem base64: {e}"))?;
        let mut pos = 0;
        let mut read_tlv = |expect: u8| -> Result<Vec<u8>> {
            if der.get(pos) != Some(&expect) {
                return Err(format!("der: expected tag {expect:#x} at {pos}"));
            }
            pos += 1;
            let mut len = *der.get(pos).ok_or("der truncated")? as usize;
            pos += 1;
            if len & 0x80 != 0 {
                let n = len & 0x7f;
                len = 0;
                for _ in 0..n {
                    len = (len << 8) | *der.get(pos).ok_or("der truncated")? as usize;
                    pos += 1;
                }
            }
            let start = pos;
            if expect != 0x30 {
                pos += len;
            }
            der.get(start..start + len)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| "der truncated".to_string())
        };
        read_tlv(0x30)?;
        let n = read_tlv(0x02)?;
        let e = read_tlv(0x02)?;
        Ok(Self {
            n: BigUint::from_bytes_be(&n),
            e: BigUint::from_bytes_be(&e),
        })
    }

    fn block_len(&self) -> usize {
        self.n.to_bytes_be().len()
    }

    /// Decrypts `data` block by block; `max_blocks` limits the work (used to
    /// test a key on the first block only).
    fn decrypt(&self, data: &[u8], max_blocks: usize) -> Result<Vec<u8>> {
        let in_len = self.block_len();
        let out_len = in_len - 1;
        if !data.len().is_multiple_of(in_len) {
            return Err(format!(
                "index size {} is not a multiple of {in_len}",
                data.len()
            ));
        }
        let mut out = Vec::with_capacity(data.len() / in_len * out_len);
        for block in data.chunks(in_len).take(max_blocks) {
            let m = BigUint::from_bytes_be(block)
                .modpow(&self.e, &self.n)
                .to_bytes_be();
            if m.len() > out_len {
                return Err("rsa block decrypted to more than its output size".into());
            }
            out.extend(std::iter::repeat_n(0u8, out_len - m.len()));
            out.extend_from_slice(&m);
        }
        Ok(out)
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub hash: u64,
    pub size: u64,
    pub unpadded_size: u64,
    pub offset: u64,
    pub aes_key: Option<[u8; 16]>,
    /// Encrypted byte ranges, relative to the start of the entry.
    pub aes_ranges: Vec<(i64, i64)>,
}

/// Parses a decrypted BHD5 index.
pub fn parse_bhd5(bhd: &[u8]) -> Result<Vec<Entry>> {
    if bhd.get(0..4) != Some(b"BHD5") {
        return Err("index is not BHD5".into());
    }
    let bucket_count = u32_le(bhd, 0x10)? as usize;
    let bucket_offset = u32_le(bhd, 0x14)? as usize;
    let mut entries = Vec::new();
    for b in 0..bucket_count {
        let at = bucket_offset + b * 8;
        let count = u32_le(bhd, at)? as usize;
        let offset = u32_le(bhd, at + 4)? as usize;
        for i in 0..count {
            let e = offset + i * 40;
            let enc_offset = u64_le(bhd, e + 32)? as usize;
            let (aes_key, aes_ranges) = if enc_offset == 0 {
                (None, Vec::new())
            } else {
                let key: [u8; 16] = bhd
                    .get(enc_offset..enc_offset + 16)
                    .ok_or("index truncated")?
                    .try_into()
                    .unwrap();
                let n = u32_le(bhd, enc_offset + 16)? as usize;
                let ranges = (0..n)
                    .map(|r| {
                        let at = enc_offset + 20 + r * 16;
                        Ok((u64_le(bhd, at)? as i64, u64_le(bhd, at + 8)? as i64))
                    })
                    .collect::<Result<Vec<_>>>()?;
                (Some(key), ranges)
            };
            entries.push(Entry {
                hash: u64_le(bhd, e)?,
                size: u32_le(bhd, e + 8)? as u64,
                unpadded_size: u32_le(bhd, e + 12)? as u64,
                offset: u64_le(bhd, e + 16)?,
                aes_key,
                aes_ranges,
            });
        }
    }
    Ok(entries)
}

/// The most read from the archive at once; the files the map needs are a
/// few megabytes at most.
const MAX_READ: usize = 256 << 20;

/// Anything the archive data can be read from (the `.bdt` file).
pub trait Data: Read + Seek + Send {}
impl<T: Read + Seek + Send> Data for T {}

pub struct Archive {
    pub entries: Vec<Entry>,
    bdt: Box<dyn Data>,
}

impl Archive {
    /// Opens `<game_dir>/<name>.bhd` + `.bdt`, decrypting the index with the
    /// first of `keys` (PEM text) that yields a BHD5 table.
    pub fn open(game_dir: &Path, name: &str, keys: &[String]) -> Result<Self> {
        let bhd_raw = std::fs::read(game_dir.join(format!("{name}.bhd")))
            .map_err(|e| format!("read {name}.bhd: {e}"))?;
        let key = keys
            .iter()
            .filter_map(|pem| PublicKey::from_pem(pem).ok())
            .find(|k| {
                k.decrypt(&bhd_raw[..k.block_len().min(bhd_raw.len())], 1)
                    .is_ok_and(|first| first.starts_with(b"BHD5"))
            })
            .ok_or_else(|| format!("none of {} keys opens {name}.bhd", keys.len()))?;
        let bhd = key.decrypt(&bhd_raw, usize::MAX)?;
        let entries = parse_bhd5(&bhd)?;
        let bdt = File::open(game_dir.join(format!("{name}.bdt")))
            .map_err(|e| format!("open {name}.bdt: {e}"))?;
        Ok(Self {
            entries,
            bdt: Box::new(bdt),
        })
    }

    pub fn find(&self, path: &str) -> Option<&Entry> {
        let h = path_hash(path);
        self.entries.iter().find(|e| e.hash == h)
    }

    /// Reads a whole file.
    pub fn read(&mut self, path: &str) -> Result<Vec<u8>> {
        let entry = self
            .find(path)
            .ok_or(format!("{path} not in archive"))?
            .clone();
        self.read_entry(&entry)
    }

    /// The whole file of an entry of this archive.
    pub fn read_entry(&mut self, entry: &Entry) -> Result<Vec<u8>> {
        let mut buf = self.read_at(entry, 0, entry.size as usize)?;
        if entry.unpadded_size != 0 && (entry.unpadded_size as usize) < buf.len() {
            buf.truncate(entry.unpadded_size as usize);
        }
        Ok(buf)
    }

    /// Reads `len` bytes at `rel` within `entry`, decrypting AES ranges.
    pub fn read_at(&mut self, entry: &Entry, rel: u64, len: usize) -> Result<Vec<u8>> {
        if rel + len as u64 > entry.size {
            return Err(format!(
                "read past the end of an archive entry ({rel}+{len} > {})",
                entry.size
            ));
        }
        let mut buf = self.raw(entry.offset + rel, len)?;
        let Some(key) = entry.aes_key else {
            return Ok(buf);
        };
        let cipher = Aes128::new(GenericArray::from_slice(&key));
        let (lo, hi) = (rel as i64, rel as i64 + len as i64);
        for &(start, end) in &entry.aes_ranges {
            let end = end.min(entry.size as i64);
            if start < 0 || end <= start || end <= lo || start >= hi {
                continue;
            }
            // Whole 16-byte blocks of this range that touch [lo, hi).
            let first = start + (lo.max(start) - start) / 16 * 16;
            let last = (start + (hi.min(end) - start + 15) / 16 * 16).min(end);
            let mut window = self.raw(entry.offset + first as u64, (last - first) as usize)?;
            for block in window.as_chunks_mut::<16>().0 {
                cipher.decrypt_block(GenericArray::from_mut_slice(block));
            }
            let (copy_lo, copy_hi) = (lo.max(first), hi.min(last));
            buf[(copy_lo - lo) as usize..(copy_hi - lo) as usize]
                .copy_from_slice(&window[(copy_lo - first) as usize..(copy_hi - first) as usize]);
        }
        Ok(buf)
    }

    fn raw(&mut self, at: u64, len: usize) -> Result<Vec<u8>> {
        // Sizes come from the archive's index: a damaged or changed one must
        // not make us allocate gigabytes (that would end the game process).
        if len > MAX_READ {
            return Err(format!(
                "refusing to read {len} bytes at once from the archive"
            ));
        }
        let mut buf = vec![0u8; len];
        self.bdt
            .seek(SeekFrom::Start(at))
            .and_then(|_| self.bdt.read_exact(&mut buf))
            .map_err(|e| format!("read archive data at {at}: {e}"))?;
        Ok(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_hash_is_case_and_slash_insensitive() {
        assert_eq!(
            path_hash("/menu/71_maptile.tpfbhd"),
            path_hash("MENU\\71_MapTile.tpfbhd")
        );
        assert_ne!(
            path_hash("/menu/71_maptile.tpfbhd"),
            path_hash("/menu/71_maptile.tpfbdt")
        );
    }

    #[test]
    fn finds_pem_blocks_in_binary_noise() {
        let mut exe = vec![0u8, 1, 2, 3];
        exe.extend_from_slice(
            b"-----BEGIN RSA PUBLIC KEY-----\nAAAA\n-----END RSA PUBLIC KEY-----\n",
        );
        exe.extend_from_slice(&[0xff; 10]);
        exe.extend_from_slice(
            b"-----BEGIN RSA PUBLIC KEY-----\nBBBB\n-----END RSA PUBLIC KEY-----",
        );
        let keys = find_pem_keys(&exe);
        assert_eq!(keys.len(), 2);
        assert!(keys[1].contains("BBBB"));
    }

    #[test]
    fn rsa_public_key_round_trip() {
        // Tiny textbook key: n = 3233 (61 * 53), e = 17, d = 2753. The game
        // "decrypts" with the public exponent, so encrypt with d here.
        let key = PublicKey {
            n: BigUint::from(3233u32),
            e: BigUint::from(17u32),
        };
        let m = 65u32;
        let c = BigUint::from(m).modpow(&BigUint::from(2753u32), &BigUint::from(3233u32));
        let mut block = c.to_bytes_be();
        while block.len() < key.block_len() {
            block.insert(0, 0);
        }
        assert_eq!(key.decrypt(&block, 1).unwrap(), vec![65]);
    }

    #[test]
    fn read_at_decrypts_partial_aes_ranges() {
        let key = [7u8; 16];
        let plain: Vec<u8> = (0..96u32).map(|i| i as u8).collect();
        // Encrypt bytes 16..80 of the entry (which starts at file offset 8).
        let mut stored = plain.clone();
        {
            use aes::cipher::BlockEncrypt;
            let c = Aes128::new(GenericArray::from_slice(&key));
            for block in stored[16..80].as_chunks_mut::<16>().0 {
                c.encrypt_block(GenericArray::from_mut_slice(block));
            }
        }
        let mut file = vec![0xEE; 8];
        file.extend_from_slice(&stored);
        let mut archive = Archive {
            entries: vec![],
            bdt: Box::new(std::io::Cursor::new(file)),
        };
        let entry = Entry {
            hash: 0,
            size: 96,
            unpadded_size: 96,
            offset: 8,
            aes_key: Some(key),
            aes_ranges: vec![(16, 80), (-1, -1)],
        };
        for (rel, len) in [(0, 96), (20, 7), (30, 40), (0, 17), (79, 17), (5, 90)] {
            assert_eq!(
                archive.read_at(&entry, rel, len).unwrap(),
                &plain[rel as usize..rel as usize + len],
                "rel {rel} len {len}"
            );
        }
    }
}
