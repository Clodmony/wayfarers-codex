//! Kraken decompression through the game's own Oodle library
//! (`oo2core_6_win64.dll` in the game folder). Windows target only: in the
//! mod this runs inside the game process, where the library is already
//! loaded.

use std::path::Path;

use crate::{Decompress, Result};

type DecompressFn = unsafe extern "system" fn(
    comp: *const u8,
    comp_len: isize,
    raw: *mut u8,
    raw_len: isize,
    fuzz_safe: i32,
    check_crc: i32,
    verbosity: i32,
    dec_buf_base: *mut u8,
    dec_buf_size: isize,
    fp_callback: *mut core::ffi::c_void,
    callback_user: *mut core::ffi::c_void,
    decoder_memory: *mut core::ffi::c_void,
    decoder_memory_size: isize,
    thread_phase: i32,
) -> isize;

pub struct Oodle {
    decompress: DecompressFn,
}

impl Oodle {
    pub fn load(game_dir: &Path) -> Result<Self> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = game_dir.join("oo2core_6_win64.dll");
        let wide: Vec<u16> = dll
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        if module.is_null() {
            return Err(format!("could not load {}", dll.display()));
        }
        let proc = unsafe { GetProcAddress(module, c"OodleLZ_Decompress".as_ptr().cast()) }
            .ok_or("OodleLZ_Decompress not exported")?;
        Ok(Self {
            // SAFETY: the export has this signature in Oodle 2.6.
            decompress: unsafe {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, DecompressFn>(proc)
            },
        })
    }
}

impl Decompress for Oodle {
    fn kraken(&self, comp: &[u8], raw_size: usize) -> Result<Vec<u8>> {
        if raw_size > 256 << 20 {
            return Err(format!("refusing to decompress {raw_size} bytes"));
        }
        let mut raw = vec![0u8; raw_size];
        // SAFETY: both buffers are valid for the lengths given; fuzz-safe
        // decoding checks the compressed data.
        let n = unsafe {
            (self.decompress)(
                comp.as_ptr(),
                comp.len() as isize,
                raw.as_mut_ptr(),
                raw_size as isize,
                1,
                0,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                3,
            )
        };
        if n < 0 || n as usize != raw_size {
            return Err(format!("Oodle returned {n}, expected {raw_size}"));
        }
        Ok(raw)
    }
}
