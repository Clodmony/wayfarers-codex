//! The game's texts from its memory: item names, descriptions, place
//! names and the menu's labels as the game holds them, so they are the
//! texts it shows (its language, and any mod's texts), whatever files
//! they were loaded from.
//!
//! The message repository (`MsgRepositoryImp`, found by name like every
//! other singleton) holds, as seen in game 1.16.1:
//!
//! - `+0x08`: a pointer to an array of pointers, one per text version;
//! - `+0x10`: the number of versions (1), `+0x14`: the number of
//!   categories a version has room for (512);
//! - a version is an array of that many pointers, one per category: the
//!   category is the text file's id in the game's text binders
//!   (`codex_items::TEXT_CATEGORIES`: 10 `GoodsName`, 319
//!   `GoodsName_dlc01`, ...), null when the game has no such file;
//! - each points at the whole text file (FMG) in its file layout, with
//!   the offsets turned into addresses (`codex_items::fmg::from_memory`).
//!
//! Nothing here can stop the game: no game function is called, every read
//! is checked first ([`readable`]: the pages are committed and readable),
//! every number is bounded, and the copy runs in the frame task under its
//! `catch_unwind`, behind the version gate. If anything is not as
//! described the texts come from the game's text files as before.

use codex_items::{GameTexts, fmg};
use eldenring::cs::MsgRepositoryImp;
use fromsoftware_shared::FromStatic;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
};

/// The game's texts, copied by the frame task with the params (`None`
/// inside: the repository was not understood, or reading it is off).
pub static TEXTS: std::sync::OnceLock<Option<GameTexts>> = std::sync::OnceLock::new();

/// Versions and categories a repository can sensibly have.
const MAX_VERSIONS: u32 = 16;
const MAX_CATEGORIES: u32 = 8192;

/// Whether `len` bytes at `ptr` are committed and readable.
pub fn readable(ptr: usize, len: usize) -> bool {
    let Some(end) = ptr.checked_add(len) else {
        return false;
    };
    if ptr < 0x1_0000 || len == 0 {
        return false;
    }
    let mut at = ptr;
    while at < end {
        // SAFETY: VirtualQuery only describes the address; `info` is ours.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let got = unsafe {
            VirtualQuery(
                at as *const _,
                &mut info,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if got == 0
            || info.State != MEM_COMMIT
            || info.Protect == 0
            || info.Protect & (PAGE_NOACCESS | PAGE_GUARD) != 0
        {
            return false;
        }
        let next = (info.BaseAddress as usize).saturating_add(info.RegionSize);
        if next <= at {
            return false;
        }
        at = next;
    }
    true
}

/// A copy of `len` bytes at `ptr`, if they can be read.
fn copy(ptr: usize, len: usize) -> Option<Vec<u8>> {
    // SAFETY: the range was just found committed and readable; the game
    // loads its texts once at start and keeps them.
    readable(ptr, len)
        .then(|| unsafe { std::slice::from_raw_parts(ptr as *const u8, len) }.to_vec())
}

fn u64_of(b: &[u8], at: usize) -> usize {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) as usize
}

fn u32_of(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Copies the text files the item list, places and details use out of
/// the repository at `repo`.
fn read(repo: usize) -> Result<GameTexts, String> {
    let head = copy(repo, 0x18).ok_or("the repository cannot be read")?;
    let (versions, count, categories) =
        (u64_of(&head, 8), u32_of(&head, 0x10), u32_of(&head, 0x14));
    if !(1..=MAX_VERSIONS).contains(&count) || !(1..=MAX_CATEGORIES).contains(&categories) {
        return Err(format!(
            "unexpected repository: {count} versions, {categories} categories"
        ));
    }
    let first = copy(versions, 8).ok_or("the version table cannot be read")?;
    let table = copy(u64_of(&first, 0), categories as usize * 8)
        .ok_or("the category table cannot be read")?;
    let mut texts = GameTexts::default();
    for id in codex_items::text_category_ids() {
        if id >= categories {
            continue;
        }
        let at = u64_of(&table, id as usize * 8);
        if at == 0 {
            continue;
        }
        let file = copy(at, fmg::HEADER)
            .ok_or_else(|| format!("text file {id} cannot be read"))
            .and_then(|h| fmg::size_in_header(&h))
            .and_then(|size| copy(at, size).ok_or_else(|| format!("text file {id} is cut off")))
            .and_then(|image| fmg::from_memory(image, at as u64))
            .map_err(|e| format!("category {id}: {e}"))?;
        texts.fmgs.insert(id, file);
    }
    if !texts.is_complete() {
        return Err(format!(
            "the item names are not loaded ({} text files)",
            texts.fmgs.len()
        ));
    }
    Ok(texts)
}

/// The texts from the game's memory. Called in the frame task.
pub fn snapshot() -> Result<GameTexts, String> {
    let repo = unsafe { MsgRepositoryImp::instance() }
        .map_err(|e| format!("no message repository ({e})"))?;
    read(repo as *const MsgRepositoryImp as usize)
}

/// Texts by id from any of the game's text files, as `(category, id,
/// text)`: for texts whose file the mod does not otherwise read (the
/// game's reasons against travel, stage 55). Reads every text file of
/// the repository, so not for the frame task: the texts are loaded once
/// at the game's start and kept, and every read is checked.
pub fn find(ids: &[i32]) -> Result<Vec<(u32, i32, String)>, String> {
    let repo = unsafe { MsgRepositoryImp::instance() }
        .map_err(|e| format!("no message repository ({e})"))?
        as *const MsgRepositoryImp as usize;
    let head = copy(repo, 0x18).ok_or("the repository cannot be read")?;
    let (versions, count, categories) =
        (u64_of(&head, 8), u32_of(&head, 0x10), u32_of(&head, 0x14));
    if !(1..=MAX_VERSIONS).contains(&count) || !(1..=MAX_CATEGORIES).contains(&categories) {
        return Err(format!(
            "unexpected repository: {count} versions, {categories} categories"
        ));
    }
    let first = copy(versions, 8).ok_or("the version table cannot be read")?;
    let table = copy(u64_of(&first, 0), categories as usize * 8)
        .ok_or("the category table cannot be read")?;
    let mut out = Vec::new();
    for category in 0..categories {
        let at = u64_of(&table, category as usize * 8);
        if at == 0 {
            continue;
        }
        // A file that cannot be read is left out, not an error: only
        // some of the files are asked for.
        let Some(texts) = copy(at, fmg::HEADER)
            .and_then(|h| fmg::size_in_header(&h).ok())
            .and_then(|size| copy(at, size))
            .and_then(|image| fmg::from_memory(image, at as u64).ok())
            .and_then(|file| fmg::parse(&file).ok())
        else {
            continue;
        };
        for id in ids {
            if let Some(t) = texts.get(id) {
                out.push((category, *id, t.clone()));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A made-up text file with the layout `fmg::parse` reads.
    fn file(texts: &[(i32, &str)]) -> Vec<u8> {
        let mut sorted = texts.to_vec();
        sorted.sort_by_key(|t| t.0);
        let mut b = vec![0u8; 0x28 + 16 * sorted.len()];
        b[2] = 2;
        b[8] = 1;
        b[0x0C..0x10].copy_from_slice(&(sorted.len() as i32).to_le_bytes());
        b[0x10..0x14].copy_from_slice(&(sorted.len() as i32).to_le_bytes());
        for (i, (id, _)) in sorted.iter().enumerate() {
            let g = 0x28 + 16 * i;
            b[g..g + 4].copy_from_slice(&(i as i32).to_le_bytes());
            b[g + 4..g + 8].copy_from_slice(&id.to_le_bytes());
            b[g + 8..g + 12].copy_from_slice(&id.to_le_bytes());
        }
        let table = b.len();
        b[0x18..0x20].copy_from_slice(&(table as u64).to_le_bytes());
        b.resize(table + 8 * sorted.len(), 0);
        for (i, (_, text)) in sorted.iter().enumerate() {
            let at = b.len() as u64;
            b[table + 8 * i..table + 8 * i + 8].copy_from_slice(&at.to_le_bytes());
            for u in text.encode_utf16().chain([0]) {
                b.extend_from_slice(&u.to_le_bytes());
            }
        }
        let size = b.len() as u32;
        b[4..8].copy_from_slice(&size.to_le_bytes());
        b
    }

    /// `f` at its own address, as the game holds it: addresses for offsets.
    fn pinned(f: Vec<u8>) -> Box<[u8]> {
        let mut m = f.into_boxed_slice();
        let base = m.as_ptr() as u64;
        let table = u64_of(&m, 0x18);
        m[0x18..0x20].copy_from_slice(&(table as u64 + base).to_le_bytes());
        let strings = u32_of(&m, 0x10) as usize;
        for k in 0..strings {
            let at = table + 8 * k;
            let v = u64_of(&m, at) as u64;
            m[at..at + 8].copy_from_slice(&(v + base).to_le_bytes());
        }
        m
    }

    /// A repository of our own in this process's memory, laid out as the
    /// game's: read back through the same checked reads.
    #[test]
    fn reads_a_repository_laid_out_as_the_games() {
        let files: HashMap<u32, Box<[u8]>> = [
            (10, vec![(100, "Rune Arc"), (8000, "Codex Test Key")]),
            (11, vec![(1000000, "Dagger")]),
            (19, vec![(10000, "Stormveil Castle")]),
            (319, vec![(2000000, "Scadutree Fragment")]),
            // Not a category the build uses: never read.
            (1, vec![(1, "talk")]),
        ]
        .into_iter()
        .map(|(id, t)| (id, pinned(file(&t))))
        .collect();
        let mut table = vec![0u64; 512];
        for (id, f) in &files {
            table[*id as usize] = f.as_ptr() as u64;
        }
        let versions = [table.as_ptr() as u64];
        let mut repo = [0u64; 3];
        repo[1] = versions.as_ptr() as u64;
        repo[2] = 1 | (512 << 32);
        let texts = read(repo.as_ptr() as usize).unwrap();
        assert_eq!(
            texts.fmgs.keys().copied().collect::<Vec<_>>(),
            [10, 11, 19, 319]
        );
        let goods = fmg::parse(&texts.fmgs[&10]).unwrap();
        assert_eq!(goods[&8000], "Codex Test Key");
        let names = codex_items::Names::from_game(&texts).unwrap();
        assert_eq!(names.item(1, 100), Some("Rune Arc"));
        assert_eq!(names.item(1, 2000000), Some("Scadutree Fragment"));
        assert_eq!(names.place(10000), Some("Stormveil Castle"));

        // Not as described: an error each, never a fault.
        let mut odd = repo;
        odd[2] = 0;
        assert!(read(odd.as_ptr() as usize).is_err());
        odd[2] = 1 | (1 << 60);
        assert!(read(odd.as_ptr() as usize).is_err());
        odd = repo;
        odd[1] = 8;
        assert!(read(odd.as_ptr() as usize).is_err());
        assert!(read(0).is_err());
        assert!(read(usize::MAX - 4).is_err());
        // A category that points nowhere, and one that is no text file.
        let mut bad = table.clone();
        bad[10] = 0x10;
        let v = [bad.as_ptr() as u64];
        odd = repo;
        odd[1] = v.as_ptr() as u64;
        assert!(read(odd.as_ptr() as usize).is_err());
        let junk = vec![0xEEu8; 256];
        bad[10] = junk.as_ptr() as u64;
        assert!(read(odd.as_ptr() as usize).is_err());
        // The item names missing: not complete.
        bad[10] = 0;
        assert!(
            read(odd.as_ptr() as usize)
                .unwrap_err()
                .contains("not loaded")
        );
    }

    #[test]
    fn only_committed_memory_is_readable() {
        let here = [1u8; 64];
        assert!(readable(here.as_ptr() as usize, 64));
        assert!(!readable(0, 8));
        assert!(!readable(0x1000, 8));
        assert!(!readable(here.as_ptr() as usize, 0));
        assert!(!readable(usize::MAX - 2, 8));
        // Far above anything mapped in a user process.
        assert!(!readable(0x7FFF_FFFF_0000_0000, 8));
    }
}
