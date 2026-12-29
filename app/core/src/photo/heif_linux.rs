//! Pictures of phones with `libheif`, which most desktops have. It is looked for when the first one comes: patents are why
//! it is not a part of this. See `libheif/heif.h`.

use anyhow::{Context as _, bail, ensure};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

type Ref = *mut c_void;

/// `struct heif_error`.
#[repr(C)]
struct Told {
    code: c_int,
    more: c_int,
    words: *const c_char,
}

impl Told {
    fn check(self) -> anyhow::Result<()> {
        if self.code == 0 {
            return Ok(());
        }
        // SAFETY: a text that ends with a zero and lives as long as what it is about.
        let words = (!self.words.is_null()).then(|| unsafe { CStr::from_ptr(self.words) });
        bail!(
            "{}",
            words.map_or("it cannot be read".into(), CStr::to_string_lossy)
        )
    }
}

struct Lib {
    new: unsafe extern "C" fn() -> Ref,
    free: unsafe extern "C" fn(Ref),
    read: unsafe extern "C" fn(Ref, *const c_void, usize, *const c_void) -> Told,
    first: unsafe extern "C" fn(Ref, *mut Ref) -> Told,
    free_first: unsafe extern "C" fn(Ref),
    width: unsafe extern "C" fn(Ref) -> c_int,
    height: unsafe extern "C" fn(Ref) -> c_int,
    decode: unsafe extern "C" fn(Ref, *mut Ref, c_int, c_int, *const c_void) -> Told,
    free_image: unsafe extern "C" fn(Ref),
    wide: unsafe extern "C" fn(Ref, c_int) -> c_int,
    high: unsafe extern "C" fn(Ref, c_int) -> c_int,
    plane: unsafe extern "C" fn(Ref, c_int, *mut c_int) -> *const u8,
}

fn lib() -> Option<&'static Lib> {
    static LIB: OnceLock<Option<Lib>> = OnceLock::new();
    // SAFETY: the types are those of heif.h, which stay the same as long as the number at the end of the name. It is
    // never closed again.
    let load = || unsafe {
        let lib = libc::dlopen(c"libheif.so.1".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        if lib.is_null() {
            return None;
        }
        macro_rules! find {
            ($name:literal) => {{
                let at = libc::dlsym(lib, $name.as_ptr());
                if at.is_null() {
                    return None;
                }
                std::mem::transmute(at)
            }};
        }
        Some(Lib {
            new: find!(c"heif_context_alloc"),
            free: find!(c"heif_context_free"),
            read: find!(c"heif_context_read_from_memory_without_copy"),
            first: find!(c"heif_context_get_primary_image_handle"),
            free_first: find!(c"heif_image_handle_release"),
            width: find!(c"heif_image_handle_get_width"),
            height: find!(c"heif_image_handle_get_height"),
            decode: find!(c"heif_decode_image"),
            free_image: find!(c"heif_image_release"),
            wide: find!(c"heif_image_get_width"),
            high: find!(c"heif_image_get_height"),
            plane: find!(c"heif_image_get_plane_readonly"),
        })
    };
    LIB.get_or_init(load).as_ref()
}

/// Gives something back at the end.
struct Own(Ref, unsafe extern "C" fn(Ref));

impl Drop for Own {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: it was made for us, and this is the function for it.
            unsafe { (self.1)(self.0) };
        }
    }
}

pub fn decode(file: &[u8]) -> anyhow::Result<([u32; 2], Vec<u8>)> {
    const RGB: c_int = 1;
    const RGBA: c_int = 11;
    const TOGETHER: c_int = 10;
    let lib = lib().context("pictures from an iPhone (HEIC) need the package libheif")?;
    // SAFETY: as in heif.h. What is there is given back in the opposite order, the file lives until then, and each row
    // of the picture is read only as far as it is wide.
    unsafe {
        let all = Own((lib.new)(), lib.free);
        ensure!(!all.0.is_null(), "no memory for the image");
        (lib.read)(all.0, file.as_ptr().cast(), file.len(), null()).check()?;
        let mut first = Own(null_mut(), lib.free_first);
        (lib.first)(all.0, &mut first.0).check()?;
        let size =
            [(lib.width)(first.0), (lib.height)(first.0)].map(|v| u64::from(v.max(0) as u32));
        ensure!(
            size[0] * size[1] <= super::super::MOST,
            "the image is too large"
        );
        let mut image = Own(null_mut(), lib.free_image);
        (lib.decode)(first.0, &mut image.0, RGB, RGBA, null()).check()?;
        let [w, h] = [(lib.wide)(image.0, TOGETHER), (lib.high)(image.0, TOGETHER)]
            .map(|v| v.max(0) as usize);
        let mut row = 0;
        let at = (lib.plane)(image.0, TOGETHER, &mut row);
        ensure!(
            !at.is_null() && w > 0 && h > 0 && row as usize >= w * 4,
            "the image is empty"
        );
        let line = |y: usize| std::slice::from_raw_parts(at.add(y * row as usize), w * 4);
        let rgba = (0..h).flat_map(|y| line(y).iter().copied()).collect();
        Ok(([w as u32, h as u32], rgba))
    }
}
