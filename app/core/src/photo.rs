//! Images from files and from the clipboard.

use anyhow::ensure;
use bench_core::ImageData;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The longer side of an image at most. Larger ones are made smaller.
const LARGEST: u32 = 4096;
/// Pixels of a file. A small one can claim to be larger than the memory.
#[cfg(not(target_os = "android"))]
const MOST: u64 = 200_000_000;
pub const ENDINGS: [&str; 9] = [
    "png", "jpg", "jpeg", "heic", "gif", "webp", "tif", "tiff", "bmp",
];

pub fn is_image(path: &Path) -> bool {
    let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    ending.is_some_and(|e| ENDINGS.contains(&e.as_str()))
}

fn smaller(mut size: [u32; 2], mut rgba: Vec<u8>) -> ([u32; 2], Vec<u8>, bool) {
    let mut changed = false;
    while size[0].max(size[1]) > LARGEST {
        let (w, h) = (size[0] as usize, size[1] as usize);
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut to = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| {
                        let (x, y) = ((x * 2 + dx).min(w - 1), (y * 2 + dy).min(h - 1));
                        u32::from(rgba[(y * w + x) * 4 + c])
                    };
                    to.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                }
            }
        }
        (size, rgba, changed) = ([nw as u32, nh as u32], to, true);
    }
    (size, rgba, changed)
}

/// An emoji, which can consist of many characters, as the system draws it. None if it cannot.
pub fn emoji(text: &str) -> Option<Arc<ImageData>> {
    thread_local! {
        static KNOWN: RefCell<HashMap<String, Option<Arc<ImageData>>>> = RefCell::default();
    }
    KNOWN.with_borrow_mut(|known| {
        if let Some(e) = known.get(text) {
            return e.clone();
        }
        let made = draw_emoji(text);
        known.insert(text.into(), made.clone());
        made
    })
}

/// As large as the pictures in the system's font are.
const EMOJI: u32 = 160;

/// How the system draws one: into a square with sides of so many pixels, RGBA. None: it does not know it.
pub type DrawEmoji = fn(&str, u32) -> Option<Vec<u8>>;

/// Set by the app where the core cannot do it by itself, before the first drawing is opened.
pub static DRAW_EMOJI: std::sync::OnceLock<DrawEmoji> = std::sync::OnceLock::new();

fn letters(text: &str) -> Option<Vec<u8>> {
    if let Some(draw) = DRAW_EMOJI.get() {
        return draw(text, EMOJI);
    }
    #[cfg(target_os = "macos")]
    return mac::letters(text, EMOJI).ok();
    #[cfg(any(target_os = "linux", windows))]
    return pc::letters(text, EMOJI);
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    None
}

fn draw_emoji(text: &str) -> Option<Arc<ImageData>> {
    let rgba = letters(text)?;
    // Nothing but empty space: the system does not know it either.
    rgba.as_chunks::<4>().0.iter().find(|p| p[3] > 0)?;
    let file = encode(&rgba, EMOJI, EMOJI).ok()?;
    Some(Arc::new(ImageData {
        width: EMOJI,
        height: EMOJI,
        rgba,
        file,
    }))
}

/// Keeps the file as it is if that is reasonable.
pub fn read(file: Vec<u8>) -> anyhow::Result<Arc<ImageData>> {
    let (size, rgba) = decode(&file)?;
    ensure!(size[0] > 0 && size[1] > 0, "the image is empty");
    let ([width, height], rgba, changed) = smaller(size, rgba);
    // Formats without compression would make drawings large.
    let known = [&b"\x89PNG"[..], b"\xff\xd8\xff", b"RIFF"];
    let small = !changed && known.iter().any(|k| file.starts_with(k));
    let file = if small {
        file
    } else {
        encode(&rgba, width, height)?
    };
    Ok(Arc::new(ImageData {
        width,
        height,
        rgba,
        file,
    }))
}

pub fn encode(rgba: &[u8], width: u32, height: u32) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, width, height);
    e.set_color(png::ColorType::Rgba);
    let mut w = e.write_header()?;
    w.write_image_data(rgba)?;
    w.finish()?;
    Ok(out)
}

/// In the place of an image that cannot be read here. Its file stays in the drawing.
pub fn unreadable(file: Vec<u8>) -> Arc<ImageData> {
    Arc::new(ImageData {
        width: 1,
        height: 1,
        rgba: vec![200, 200, 205, 255],
        file,
    })
}

fn decode_png(file: &[u8]) -> anyhow::Result<([u32; 2], Vec<u8>)> {
    let mut d = png::Decoder::new(std::io::Cursor::new(file));
    d.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut r = d.read_info()?;
    let size = r.output_buffer_size();
    let size = size.filter(|s| *s <= 1 << 30);
    let mut px = vec![0; size.ok_or_else(|| anyhow::anyhow!("the image is too large"))?];
    let info = r.next_frame(&mut px)?;
    px.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => px,
        png::ColorType::GrayscaleAlpha => px
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        other => anyhow::bail!("unexpected colors: {other:?}"),
    };
    Ok(([info.width, info.height], rgba))
}

/// Everything but HEIC, which a phone hands over as JPEG, and for which computers have something else. A photo that was taken with the camera held sideways is turned,
/// as the Mac does it.
#[cfg(any(test, not(target_os = "macos")))]
fn decode_anywhere(file: &[u8]) -> anyhow::Result<([u32; 2], Vec<u8>)> {
    let limits = rune::ImageLimits::default();
    let (w, h, rgba) = rune::raster_rgba_contain(file, u32::MAX, u32::MAX, limits)
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    Ok(([w, h], rgba))
}

#[cfg(not(target_os = "macos"))]
fn decode(file: &[u8]) -> anyhow::Result<([u32; 2], Vec<u8>)> {
    if file.starts_with(b"\x89PNG")
        && let Ok(d) = decode_png(file)
    {
        return Ok(d);
    }
    #[cfg(any(target_os = "linux", windows))]
    if pc::is_heif(file) {
        return pc::decode(file);
    }
    decode_anywhere(file)
}

/// PNG here, everything else with what the system has.
#[cfg(target_os = "macos")]
fn decode(file: &[u8]) -> anyhow::Result<([u32; 2], Vec<u8>)> {
    if file.starts_with(b"\x89PNG")
        && let Ok(d) = decode_png(file)
    {
        return Ok(d);
    }
    mac::decode(file)
}

/// What the system here has: the clipboard, the trash, and how the app asks for attention.
#[cfg(target_os = "macos")]
pub use mac as here;
#[cfg(any(target_os = "linux", windows))]
pub use pc as here;

#[cfg(any(target_os = "linux", windows))]
pub mod pc;

#[cfg(target_os = "macos")]
pub mod mac {
    use anyhow::{Context as _, ensure};
    use objc2::encode::{Encode, Encoding};
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};
    use std::ffi::c_void;
    use std::path::PathBuf;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect([f64; 4]);

    // SAFETY: the layout of NSRect on 64 bit systems.
    unsafe impl Encode for Rect {
        const ENCODING: Encoding = Encoding::Struct(
            "CGRect",
            &[
                Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]),
                Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]),
            ],
        );
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size([f64; 2]);

    // SAFETY: the layout of NSSize on 64 bit systems.
    unsafe impl Encode for Size {
        const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point([f64; 2]);

    // SAFETY: the layout of NSPoint on 64 bit systems.
    unsafe impl Encode for Point {
        const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }

    unsafe fn string(s: &str) -> Retained<AnyObject> {
        // SAFETY: NSString copies the bytes. 4 is NSUTF8StringEncoding.
        unsafe {
            let new: *mut AnyObject = msg_send![class!(NSString), alloc];
            let new: *mut AnyObject = msg_send![
                new,
                initWithBytes: s.as_ptr().cast::<c_void>(),
                length: s.len(),
                encoding: 4usize
            ];
            Retained::from_raw(new).expect("a string")
        }
    }

    unsafe fn data(b: &[u8]) -> Retained<AnyObject> {
        // SAFETY: NSData copies the bytes.
        unsafe {
            msg_send![class!(NSData), dataWithBytes: b.as_ptr().cast::<c_void>(), length: b.len()]
        }
    }

    unsafe fn bytes(d: &AnyObject) -> Vec<u8> {
        // SAFETY: `d` is an NSData, whose bytes stay where they are while it lives.
        unsafe {
            let at: *const std::ffi::c_void = msg_send![d, bytes];
            let n: usize = msg_send![d, length];
            if n == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(at.cast::<u8>(), n).to_vec()
            }
        }
    }

    /// Runs `draw`, and returns what it has drawn into an image of this size: straight RGBA.
    ///
    /// # Safety
    /// `draw` may only draw into the current graphics context.
    unsafe fn paint([w, h]: [isize; 2], draw: impl FnOnce() -> bool) -> anyhow::Result<Vec<u8>> {
        // SAFETY: the types match NSBitmapImageRep.h and NSGraphicsContext.h. This may run on any
        // thread, and the context is only set on this one.
        unsafe {
            let space = string("NSDeviceRGBColorSpace");
            let new: *mut AnyObject = msg_send![class!(NSBitmapImageRep), alloc];
            let new: *mut AnyObject = msg_send![
                new,
                initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(),
                pixelsWide: w,
                pixelsHigh: h,
                bitsPerSample: 8isize,
                samplesPerPixel: 4isize,
                hasAlpha: true,
                isPlanar: false,
                colorSpaceName: &*space,
                bytesPerRow: w * 4,
                bitsPerPixel: 32isize
            ];
            let to = Retained::from_raw(new).context("no memory for the image")?;
            let context: Option<Retained<AnyObject>> =
                msg_send![class!(NSGraphicsContext), graphicsContextWithBitmapImageRep: &*to];
            let context = context.context("the image cannot be drawn")?;
            let () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
            let () = msg_send![class!(NSGraphicsContext), setCurrentContext: &*context];
            let drawn = draw();
            let () = msg_send![&context, flushGraphics];
            let () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
            ensure!(drawn, "the image cannot be drawn");
            let px: *const u8 = msg_send![&to, bitmapData];
            ensure!(!px.is_null(), "the image is empty");
            let mut rgba = std::slice::from_raw_parts(px, (w * h * 4) as usize).to_vec();
            // It is premultiplied.
            for p in rgba.as_chunks_mut::<4>().0 {
                let a = u32::from(p[3]);
                if a > 0 && a < 255 {
                    for v in &mut p[..3] {
                        *v = ((u32::from(*v) * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
            Ok(rgba)
        }
    }

    /// Draws the image into memory of the kind that is needed here.
    pub fn decode(file: &[u8]) -> anyhow::Result<([u32; 2], Vec<u8>)> {
        // SAFETY: the types match NSBitmapImageRep.h.
        autoreleasepool(|_| unsafe {
            let rep: Option<Retained<AnyObject>> =
                msg_send![class!(NSBitmapImageRep), imageRepWithData: &*data(file)];
            let rep = rep.context("this is no image that can be read")?;
            let (w, h): (isize, isize) = (msg_send![&rep, pixelsWide], msg_send![&rep, pixelsHigh]);
            ensure!(
                w > 0 && h > 0 && (w as u64).saturating_mul(h as u64) <= super::MOST,
                "the image is too large"
            );
            let all = Rect([0.0, 0.0, w as f64, h as f64]);
            let rgba = paint([w, h], || {
                let drawn: Bool = msg_send![&rep, drawInRect: all];
                drawn.as_bool()
            })?;
            Ok(([w as u32, h as u32], rgba))
        })
    }

    /// Letters in the middle of a square image, as large as fits.
    pub fn letters(text: &str, side: u32) -> anyhow::Result<Vec<u8>> {
        let all = f64::from(side);
        // SAFETY: the types match NSFont.h, NSDictionary.h and NSStringDrawing.h. "NSFont" is the
        // value of NSFontAttributeName.
        autoreleasepool(|_| unsafe {
            let (text, key) = (string(text), string("NSFont"));
            let style = |size: f64| -> Retained<AnyObject> {
                let font: Retained<AnyObject> = msg_send![class!(NSFont), systemFontOfSize: size];
                msg_send![class!(NSDictionary), dictionaryWithObject: &*font, forKey: &*key]
            };
            let measure = |size: f64| -> [f64; 2] {
                let s: Size = msg_send![&text, sizeWithAttributes: &*style(size)];
                s.0
            };
            let [w, _] = measure(all);
            let size = all * (all / w.max(1.0)).min(0.8);
            let [w, h] = measure(size);
            let at = Point([(all - w) / 2.0, (all - h) / 2.0]);
            paint([side as isize; 2], || {
                let () = msg_send![&text, drawAtPoint: at, withAttributes: &*style(size)];
                true
            })
        })
    }

    #[derive(Debug, PartialEq)]
    /// The image on the clipboard, or the files that were copied in the Finder.
    pub enum Found {
        Image(Vec<u8>),
        Files(Vec<PathBuf>),
        Text(String),
        Nothing,
    }

    pub fn clipboard() -> Found {
        // SAFETY: a class method of NSPasteboard. This is the main thread.
        let p: Option<Retained<AnyObject>> =
            unsafe { msg_send![class!(NSPasteboard), generalPasteboard] };
        p.map_or(Found::Nothing, |p| found(&p))
    }

    fn found(p: &AnyObject) -> Found {
        // SAFETY: the types match NSPasteboard.h, NSURL.h and NSString.h.
        autoreleasepool(|_| unsafe {
            let items: Option<Retained<AnyObject>> = msg_send![p, pasteboardItems];
            let count: usize = items.as_ref().map_or(0, |i| msg_send![&**i, count]);
            let text = |s: Option<Retained<AnyObject>>| {
                // Its bytes are there as long as it is.
                let s = s?;
                let at: *const std::ffi::c_char = msg_send![&*s, UTF8String];
                (!at.is_null()).then(|| std::ffi::CStr::from_ptr(at).to_string_lossy().into_owned())
            };
            let mut files = Vec::new();
            for i in 0..count {
                let items = items.as_ref().expect("counted");
                let item: Retained<AnyObject> = msg_send![&**items, objectAtIndex: i];
                let url: Option<Retained<AnyObject>> =
                    msg_send![&item, stringForType: &*string("public.file-url")];
                let Some(url) = url else { continue };
                let url: Option<Retained<AnyObject>> =
                    msg_send![class!(NSURL), URLWithString: &*url];
                let Some(url) = url else { continue };
                files.extend(text(msg_send![&url, path]).map(PathBuf::from));
            }
            if !files.is_empty() {
                return Found::Files(files);
            }
            for kind in ["public.png", "public.jpeg", "public.tiff", "public.heic"] {
                let d: Option<Retained<AnyObject>> = msg_send![p, dataForType: &*string(kind)];
                if let Some(d) = d {
                    return Found::Image(bytes(&d));
                }
            }
            match text(msg_send![p, stringForType: &*string("public.utf8-plain-text")]) {
                Some(t) if !t.trim().is_empty() => Found::Text(t),
                _ => Found::Nothing,
            }
        })
    }

    /// Puts a text on the clipboard.
    pub fn copy_text(text: &str) {
        // SAFETY: the types match NSPasteboard.h. This is the main thread.
        unsafe {
            let text = string(text);
            let p: Option<Retained<AnyObject>> = msg_send![class!(NSPasteboard), generalPasteboard];
            let Some(p) = p else { return };
            let _: isize = msg_send![&p, clearContents];
            let _: bool =
                msg_send![&p, setString: &*text, forType: &*string("public.utf8-plain-text")];
        }
    }

    /// The icon in the Dock jumps once if another app is in front.
    pub fn call() {
        const INFORMATIONAL: usize = 10;
        // SAFETY: the types match NSApplication.h. This is the main thread.
        unsafe {
            let app: Option<Retained<AnyObject>> =
                msg_send![class!(NSApplication), sharedApplication];
            if let Some(app) = app {
                let _: isize = msg_send![&app, requestUserAttention: INFORMATIONAL];
            }
        }
    }

    /// Moves a file to the trash, where it can be taken back.
    pub fn trash(path: &std::path::Path) -> anyhow::Result<()> {
        // SAFETY: the types match NSFileManager.h. The two results are not asked for.
        autoreleasepool(|_| unsafe {
            let url: Retained<AnyObject> =
                msg_send![class!(NSURL), fileURLWithPath: &*string(&path.to_string_lossy())];
            let files: Retained<AnyObject> = msg_send![class!(NSFileManager), defaultManager];
            let none = std::ptr::null_mut::<*mut AnyObject>();
            let ok: Bool =
                msg_send![&files, trashItemAtURL: &*url, resultingItemURL: none, error: none];
            ensure!(ok.as_bool(), "it could not be moved to the trash");
            Ok(())
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// On a clipboard of its own, so that nobody loses what they copied.
        #[test]
        fn a_clipboard_is_read() {
            // SAFETY: the types match NSPasteboard.h.
            unsafe {
                let p: Retained<AnyObject> =
                    msg_send![class!(NSPasteboard), pasteboardWithUniqueName];
                assert_eq!(found(&p), Found::Nothing);
                let put = |kind: &str, b: &[u8]| {
                    let _: isize = msg_send![&p, clearContents];
                    let ok: Bool = msg_send![&p, setData: &*data(b), forType: &*string(kind)];
                    assert!(ok.as_bool());
                };
                put("public.png", b"abc");
                assert_eq!(found(&p), Found::Image(b"abc".to_vec()));
                put("public.utf8-plain-text", "Grüße".as_bytes());
                assert_eq!(found(&p), Found::Text("Grüße".into()));
                let name = format!("Mein Bild {}.png", std::process::id());
                let file = std::env::temp_dir().join(name);
                std::fs::write(&file, b"x").unwrap();
                let url = format!("file://{}", file.to_string_lossy().replace(' ', "%20"));
                put("public.file-url", url.as_bytes());
                let Found::Files(files) = found(&p) else {
                    panic!("no files")
                };
                assert_eq!(files.len(), 1);
                assert_eq!(files[0].file_name(), file.file_name());
                assert_eq!(std::fs::read(&files[0]).unwrap(), b"x");
                std::fs::remove_file(&file).unwrap();
                let () = msg_send![&p, releaseGlobally];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file is 32 wide and 16 high, dark on the left, and says that the camera was held sideways. Everywhere it has
    /// to be the same picture, or a drawing would look different on another device.
    #[test]
    fn photos_are_turned_upright() {
        let file = include_bytes!("trial/sideways.jpg");
        let (size, px) = decode_anywhere(file).unwrap();
        assert_eq!(size, [16, 32]);
        assert!(px[0] < 60 && px[31 * 16 * 4] > 190);
        #[cfg(target_os = "macos")]
        {
            let mac = mac::decode(file).unwrap();
            assert_eq!(mac.0, size);
            let far = mac.1.iter().zip(&px).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(far < Some(12), "{far:?}");
        }
    }

    #[test]
    fn images_can_be_read() {
        let rgba: Vec<u8> = (0..30 * 20u32)
            .flat_map(|i| [(i % 251) as u8, 40, 200, 255])
            .collect();
        let file = encode(&rgba, 30, 20).unwrap();
        let d = read(file.clone()).unwrap();
        assert_eq!(
            (d.width, d.height, &d.rgba, &d.file),
            (30, 20, &rgba, &file)
        );
        assert!(read(b"nothing".to_vec()).is_err());
        // One that is too large gets smaller, and is written anew.
        let large = encode(&vec![128; 5000 * 8 * 4], 5000, 8).unwrap();
        let d = read(large).unwrap();
        assert_eq!((d.width, d.height), (2500, 4));
        assert_eq!(decode_png(&d.file).unwrap().0, [2500, 4]);
        #[cfg(target_os = "macos")]
        {
            let (size, px) = mac::decode(&file).unwrap();
            assert_eq!(size, [30, 20]);
            let far = px.iter().zip(&rgba).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(far < Some(12), "{far:?}");
        }
    }
}
