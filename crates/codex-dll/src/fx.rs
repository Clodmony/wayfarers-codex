//! The game's own effects (the FXR effects its data calls "sfx") at a place
//! of our choosing: how the guide can show the golden light of a Site of
//! Grace along the route (`docs/grace-mist-research.md`).
//!
//! The game's event scripts start the Guidance of Grace by attaching
//! effect 6400 to a dummy asset at the grace. Underneath, every such effect
//! is an instance made by the effect system (`CSSfx`), placed with a 4x4
//! matrix. Three of the game's functions are used, found by their code
//! bytes (the same in every supported executable) instead of by address:
//!
//! - create: `(CSSfx, out handle, &effect id, &group mask) -> out handle`,
//!   which makes the instance and hands back a counted reference;
//! - place: `(handle, &matrix)`, rows right, up, forward, position, in
//!   the physics world's coordinates;
//! - release: `(handle)`, which gives the reference back.
//!
//! Stopping an effect is a flag on the instance, as the game's own stop
//! does it. Everything here is local: the effect system draws for this
//! player only and sends nothing.
//!
//! Nothing is called unless all three functions were found, each exactly
//! as expected; then [`available`] is true.

use std::ffi::c_void;
use std::sync::OnceLock;

use eldenring::cs::CSSfxImp;
use fromsoftware_shared::FromStatic;
use pelite::pe64::{Pe, PeView};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

/// The Guidance of Grace: the thin golden rays the event scripts attach to
/// the dummy asset at a grace (test runs count them).
#[cfg(feature = "game-tests")]
pub const GUIDANCE_RAYS: i32 = 6400;

/// The guidance's light without a way of its own: ribbons, sparkles and
/// a glow that it leaves behind where it is moved, and nothing while it
/// stands (stage 32). It ends by itself after about seven seconds.
pub const GUIDANCE_FLOW: i32 = 6420;

/// The golden glow of an item to pick up: a point of gold with a soft
/// light on the ground around it, by day too. The grace light's line is
/// made of these (stage 16).
pub const ITEM_GLOW: i32 = 7000;

/// The group mask the game's event code passes for effects in the world.
const WORLD_GROUP: [u64; 2] = [8, 0];
/// Instance flag: stop (no new light; what is in the air fades out).
const FLAG_STOP: u32 = 1;
/// Instance flag: end at once (the effect system then drops the instance).
const FLAG_END: u32 = 2;
const SECTION_CODE: u32 = 0x20;

const CREATE: &str = "48 89 54 24 10 53 48 83 ec 30 48 c7 44 24 28 fe ff ff ff 49 8b c0 48 8b da \
                      c7 44 24 20 00 00 00 00 4d 8b c1 48 8b d0 e8 ?? ?? ?? ?? 48 89 03";
const PLACE: &str = "40 57 48 83 ec 30 48 c7 44 24 20 fe ff ff ff 48 89 5c 24 48 48 8b fa 48 8b d9 \
                     48 83 39 00 74 43 4c 8b 05 ?? ?? ?? ?? 4c 89 44 24 40 ba 10 00 00 00 \
                     b9 b0 00 00 00";
/// The compiler made several copies of this one (one per pointer type);
/// they are the same code, so the first is taken.
const RELEASE: &str = "48 89 4c 24 08 57 48 83 ec 30 48 c7 44 24 20 fe ff ff ff 48 89 5c 24 48 \
                       48 8b d9 48 8b 39 48 85 ff 74 39 48 8d 4f 08 e8 ?? ?? ?? ?? 90 83 f8 01 \
                       75 0b 48 8b 07 48 8b cf ff 10";

#[cfg(feature = "game-tests")]
/// The call of the effect manager's "register a definition" inside the
/// repository's loader: `(scene control, effect id, &file bytes, length)
/// -> made`. The pattern is the call site (the argument set-up and the
/// call); the function is where the call goes.
const DEFINE_CALL: &str = "44 8b 4c 24 60 4d 8b c6 49 8b 4f 60 8b d3 e8 ?? ?? ?? ?? 84 c0";
#[cfg(feature = "game-tests")]
/// Where the call's relative target is in the pattern, and where the
/// instruction after it begins.
const DEFINE_REL: usize = 15;
#[cfg(feature = "game-tests")]
const DEFINE_NEXT: usize = 19;
#[cfg(feature = "game-tests")]
/// The effect system's scene control (`CSSfx + 0x60`), which the game's
/// loader passes to the call.
const SFX_SCENE: usize = 0x60;

#[cfg(feature = "game-tests")]
type DefineFn = unsafe extern "C" fn(*mut c_void, i32, *const u8, i32) -> u8;
type CreateFn = unsafe extern "C" fn(
    *mut CSSfxImp,
    *mut *mut c_void,
    *const i32,
    *const [u64; 2],
) -> *mut *mut c_void;
type PlaceFn = unsafe extern "C" fn(*mut *mut c_void, *const Matrix);
type ReleaseFn = unsafe extern "C" fn(*mut *mut c_void);

/// Rows: right, up, forward, position (w = 1).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug)]
pub struct Matrix(pub [[f32; 4]; 4]);

impl Matrix {
    /// At `at` (physics coordinates), turned `yaw` radians around the up
    /// axis (0 looks north, +z; a quarter turn looks east, +x) and tilted
    /// `pitch` radians upwards.
    pub fn at(at: [f32; 3], yaw: f32, pitch: f32) -> Matrix {
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        Matrix([
            [cy, 0.0, -sy, 0.0],
            [sy * -sp, cp, cy * -sp, 0.0],
            [sy * cp, sp, cy * cp, 0.0],
            [at[0], at[1], at[2], 1.0],
        ])
    }

    #[cfg(feature = "game-tests")]
    /// The same turned `roll` radians around its forward axis (clockwise
    /// seen from behind).
    pub fn rolled(mut self, roll: f32) -> Matrix {
        let (s, c) = roll.sin_cos();
        let (r, u) = (self.0[0], self.0[1]);
        for i in 0..3 {
            self.0[0][i] = r[i] * c - u[i] * s;
            self.0[1][i] = r[i] * s + u[i] * c;
        }
        self
    }

    #[cfg(feature = "game-tests")]
    /// The same with its three axes `scale` times as long (test spikes:
    /// whether the effect system sizes an effect by its matrix).
    pub fn scaled(mut self, scale: f32) -> Matrix {
        for row in &mut self.0[..3] {
            for v in row.iter_mut() {
                *v *= scale;
            }
        }
        self
    }
}

struct Calls {
    create: CreateFn,
    place: PlaceFn,
    release: ReleaseFn,
}

static CALLS: OnceLock<Result<Calls, String>> = OnceLock::new();
#[cfg(feature = "game-tests")]
static DEFINE: OnceLock<Result<usize, String>> = OnceLock::new();

pub(crate) fn parse(pattern: &str) -> Vec<Option<u8>> {
    pattern
        .split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).ok())
        .collect()
}

/// Every place `pattern` is found in `hay` (at most `max`).
pub(crate) fn scan(hay: &[u8], pattern: &[Option<u8>], max: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let Some(Some(first)) = pattern.first().copied() else {
        return out;
    };
    if hay.len() < pattern.len() {
        return out;
    }
    let last = hay.len() - pattern.len();
    let mut i = 0;
    while i <= last {
        match hay[i..=last].iter().position(|&b| b == first) {
            Some(p) => i += p,
            None => break,
        }
        if pattern
            .iter()
            .zip(&hay[i..])
            .all(|(p, b)| p.is_none_or(|p| p == *b))
        {
            out.push(i);
            if out.len() == max {
                break;
            }
        }
        i += 1;
    }
    out
}

/// The game's code sections.
pub(crate) fn code() -> Result<Vec<&'static [u8]>, String> {
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as *const u8;
    if base.is_null() {
        return Err("the game's module was not found".into());
    }
    // SAFETY: the main module stays mapped for the life of the process,
    // and its code sections are readable.
    let view = unsafe { PeView::module(base) };
    Ok(view
        .section_headers()
        .iter()
        .filter(|s| s.Characteristics & SECTION_CODE != 0)
        .map(|s| unsafe {
            std::slice::from_raw_parts(base.add(s.VirtualAddress as usize), s.VirtualSize as usize)
        })
        .collect())
}

#[cfg(feature = "game-tests")]
/// Where a call's relative target leads: `rel` is the place of its four
/// bytes in `code`, `next` the place of the instruction after it.
fn call_target(code: &[u8], rel: usize, next: usize) -> Option<usize> {
    let d = i32::from_le_bytes(code.get(rel..rel + 4)?.try_into().ok()?);
    (code.as_ptr() as usize + next).checked_add_signed(d as isize)
}

#[cfg(feature = "game-tests")]
/// Finds the function that registers an effect definition (once).
fn find_define() -> Result<usize, String> {
    let pattern = parse(DEFINE_CALL);
    let mut found = Vec::new();
    for s in code()? {
        for i in scan(s, &pattern, 2) {
            found.push(call_target(&s[i..], DEFINE_REL, DEFINE_NEXT));
        }
    }
    match found.as_slice() {
        [Some(f)] => Ok(*f),
        [] => Err("define: not found".into()),
        _ => Err(format!("define: found {} times", found.len())),
    }
}

#[cfg(feature = "game-tests")]
/// Registers the effect file `bytes` (an FXR of the game's own format)
/// with the effect system as effect `id`, the way the game's loader does
/// for the files of its effect archives; from then on [`Effect::spawn`]
/// can start it. The id must be one the game does not have. The bytes
/// are kept for the life of the process (the game may read them later).
/// Local like everything here: a definition is this process's own.
pub fn define(id: i32, bytes: Vec<u8>) -> Result<(), String> {
    let f = DEFINE
        .get_or_init(|| {
            std::panic::catch_unwind(find_define)
                .unwrap_or_else(|_| Err("looking for the define function failed".into()))
        })
        .clone()?;
    if bytes.len() < 0x90 || &bytes[..4] != b"FXR\0" || bytes.len() > i32::MAX as usize {
        return Err("not an effect file".into());
    }
    let sfx = unsafe { CSSfxImp::instance_mut() }
        .map_err(|_| "the effect system is not there".to_string())? as *mut CSSfxImp
        as *const u8;
    // SAFETY: the scene control is the effect system's own, read where
    // the game's loader reads it.
    let scene = unsafe { (sfx.add(SFX_SCENE) as *const *mut c_void).read() };
    if scene.is_null() {
        return Err("the effect system has no scene yet".into());
    }
    let bytes: &'static [u8] = Vec::leak(bytes);
    // SAFETY: the call the game's loader makes, with its arguments, on
    // the game's frame thread.
    let made = unsafe {
        let f = std::mem::transmute::<usize, DefineFn>(f);
        f(scene, id, bytes.as_ptr(), bytes.len() as i32)
    };
    if made == 0 {
        return Err("the effect system did not take it".into());
    }
    Ok(())
}

/// Finds the three functions in the game's code. `unique`: the pattern
/// must be there exactly once.
fn find() -> Result<Calls, String> {
    let sections = code()?;
    let one = |name: &str, pattern: &str, unique: bool| -> Result<*const u8, String> {
        let pattern = parse(pattern);
        let mut found = Vec::new();
        for s in &sections {
            found.extend(scan(s, &pattern, 2).into_iter().map(|i| s[i..].as_ptr()));
        }
        match found.len() {
            0 => Err(format!("{name}: not found")),
            1 => Ok(found[0]),
            _ if !unique => Ok(found[0]),
            n => Err(format!("{name}: found {n} times")),
        }
    };
    let create = one("create", CREATE, true)?;
    let place = one("place", PLACE, true)?;
    let release = one("release", RELEASE, false)?;
    // SAFETY: the patterns are whole function starts of the signatures
    // above (docs/grace-mist-research.md).
    Ok(unsafe {
        Calls {
            create: std::mem::transmute::<*const u8, CreateFn>(create),
            place: std::mem::transmute::<*const u8, PlaceFn>(place),
            release: std::mem::transmute::<*const u8, ReleaseFn>(release),
        }
    })
}

/// Looks for the game's effect functions (once; about 0.1 s, so call it
/// from a thread that may take that long). Says what was found.
pub fn resolve() -> Result<(), String> {
    CALLS
        .get_or_init(|| {
            std::panic::catch_unwind(find)
                .unwrap_or_else(|_| Err("looking for the effect functions failed".into()))
        })
        .as_ref()
        .map(|_| ())
        .map_err(String::clone)
}

/// True once [`resolve`] found everything.
pub fn available() -> bool {
    matches!(CALLS.get(), Some(Ok(_)))
}

#[cfg(feature = "game-tests")]
/// The effect ids of the instances the effect system holds now, with how
/// many of each (test runs: what plays around the player). Reads the
/// system's two instance lists: the running ones (a linked list whose end
/// node is at `CSSfx + 0x18`, its count at `+0x20`) and the ones made this
/// frame (`+0x30`, `+0x38`); each node holds an instance at `+0x10`, whose
/// effect id is at `+0x70`.
pub fn census() -> Option<std::collections::BTreeMap<i32, u32>> {
    let sfx = unsafe { CSSfxImp::instance() }.ok()? as *const CSSfxImp as *const u8;
    let mut out = std::collections::BTreeMap::new();
    for list in [0x18, 0x30] {
        unsafe {
            let end = (sfx.add(list) as *const *const u8).read();
            let count = (sfx.add(list + 8) as *const u64).read();
            if end.is_null() || count > 100_000 {
                return None;
            }
            let mut node = (end as *const *const u8).read();
            let mut seen = 0;
            while node != end && !node.is_null() && seen < count {
                let ins = (node.add(0x10) as *const *const u8).read();
                if !ins.is_null() {
                    *out.entry((ins.add(0x70) as *const i32).read()).or_default() += 1;
                }
                node = (node as *const *const u8).read();
                seen += 1;
            }
        }
    }
    Some(out)
}

/// One effect in the world. Dropping it ends the effect at once and gives
/// the reference back; the effect system then frees the instance. For a
/// soft end, [`Effect::stop`] it and drop it a few seconds later (a
/// stopped guidance effect fades within about 5 s but its instance does
/// not finish by itself).
pub struct Effect {
    /// The instance; one counted reference is ours.
    ins: *mut c_void,
}

// Only ever used on the game's frame thread, where it was made.
unsafe impl Send for Effect {}

impl Effect {
    /// Starts effect `id` at `matrix`. `None` when the functions were not
    /// found, the effect system is not there, or it made no instance.
    pub fn spawn(id: i32, matrix: &Matrix) -> Option<Effect> {
        let calls = CALLS.get()?.as_ref().ok()?;
        let sfx = unsafe { CSSfxImp::instance_mut() }.ok()? as *mut CSSfxImp;
        let mut ins: *mut c_void = std::ptr::null_mut();
        // SAFETY: called on the game's frame thread with the arguments the
        // game's own event code passes.
        unsafe { (calls.create)(sfx, &mut ins, &id, &WORLD_GROUP) };
        if ins.is_null() {
            return None;
        }
        let mut e = Effect { ins };
        e.place(matrix);
        Some(e)
    }

    /// Moves the effect.
    pub fn place(&mut self, matrix: &Matrix) {
        if let Some(Ok(calls)) = CALLS.get() {
            unsafe { (calls.place)(&mut self.ins, matrix) };
        }
    }

    fn word(&self, at: usize) -> *mut u32 {
        unsafe { (self.ins as *mut u8).add(at) as *mut u32 }
    }

    /// The instance's state: 0 waiting, 1 running, 2 ending, 3 finished
    /// (the effect system then drops it).
    pub fn state(&self) -> u32 {
        unsafe { self.word(0x10).read() }
    }

    /// Asks the effect to fade out (as the game's own stop does).
    pub fn stop(&mut self) {
        unsafe { *self.word(0x14) |= FLAG_STOP };
    }

    /// Ends the effect at once.
    pub fn end(&mut self) {
        unsafe { *self.word(0x14) |= FLAG_END };
    }
}

impl Drop for Effect {
    fn drop(&mut self) {
        self.end();
        if let Some(Ok(calls)) = CALLS.get() {
            unsafe { (calls.release)(&mut self.ins) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "game-tests")]
    #[test]
    fn the_define_call_is_found() {
        let d = parse(DEFINE_CALL);
        assert!(d[DEFINE_REL..DEFINE_NEXT].iter().all(|b| b.is_none()));
        assert_eq!(
            (d[DEFINE_REL - 1], d[DEFINE_NEXT]),
            (Some(0xe8), Some(0x84))
        );
        // A call 16 bytes into a buffer, to 0x100 past the next instruction.
        let mut c = [0u8; 32];
        c[15..19].copy_from_slice(&0x100i32.to_le_bytes());
        assert_eq!(
            call_target(&c, 15, 19),
            Some(c.as_ptr() as usize + 19 + 0x100)
        );
        c[15..19].copy_from_slice(&(-8i32).to_le_bytes());
        assert_eq!(call_target(&c, 15, 19), Some(c.as_ptr() as usize + 11));
        assert_eq!(call_target(&c[..17], 15, 19), None);
    }

    #[test]
    fn patterns_parse_and_scan() {
        for p in [CREATE, PLACE, RELEASE] {
            let p = parse(p);
            assert!(p.len() > 40);
            assert!(p[0].is_some());
            assert_eq!(p.iter().filter(|b| b.is_none()).count(), 4);
        }
        let hay = [0u8, 1, 2, 3, 9, 1, 2, 7, 9, 1];
        let p = parse("01 02 ?? 09");
        assert_eq!(scan(&hay, &p, 8), vec![1, 5]);
        assert_eq!(scan(&hay, &p, 1), vec![1]);
        assert_eq!(scan(&hay[..3], &p, 8), Vec::<usize>::new());
        assert_eq!(scan(&hay, &parse("09 01"), 8), vec![4, 8]);
    }

    #[test]
    fn matrix_rows() {
        let m = Matrix::at([1.0, 2.0, 3.0], 0.0, 0.0).0;
        assert_eq!(m[2], [0.0, 0.0, 1.0, 0.0]);
        assert_eq!(m[3], [1.0, 2.0, 3.0, 1.0]);
        let m = Matrix::at([0.0; 3], std::f32::consts::FRAC_PI_2, 0.0).0;
        assert!((m[2][0] - 1.0).abs() < 1e-6 && m[2][2].abs() < 1e-6);
        assert!((m[0][2] + 1.0).abs() < 1e-6);
    }
}
