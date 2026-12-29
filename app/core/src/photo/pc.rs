//! What Linux and Windows do for images: emojis, the clipboard, the trash, and pictures as phones take them.

use anyhow::Context as _;
use rune::clipboard;
use rune_text::TextSystem;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(target_os = "linux")]
#[path = "heif_linux.rs"]
mod heif;
#[cfg(windows)]
#[path = "heif_windows.rs"]
mod heif;

/// HEIC with what the system has for it. Everything else is read without it.
pub fn decode(file: &[u8]) -> anyhow::Result<([u32; 2], Vec<u8>)> {
    let (size, rgba) = heif::decode(file)?;
    let most = u64::from(size[0]) * u64::from(size[1]);
    anyhow::ensure!(most > 0 && most <= super::MOST, "the image is too large");
    Ok((size, rgba))
}

/// HEIC and AVIF begin with their size and `ftyp`. The second one Rune can read.
pub fn is_heif(file: &[u8]) -> bool {
    let kinds = [
        b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1",
    ];
    file.get(4..8) == Some(b"ftyp")
        && file
            .get(8..12)
            .is_some_and(|k| kinds.iter().any(|h| *h == k))
        && !file[12..file.len().min(64)]
            .as_chunks::<4>()
            .0
            .contains(b"avif")
}

// --- Emojis ---

thread_local! {
    /// With the fonts of the system. Finding them takes a moment, so it is kept.
    static FONTS: RefCell<TextSystem> = RefCell::default();
}

/// Letters in the middle of a square image, as large as fits. None: there is no picture of them.
pub fn letters(text: &str, side: u32) -> Option<Vec<u8>> {
    let all = side as f32;
    FONTS.with_borrow_mut(|fonts| {
        let mut draw = |size: f32| {
            let mut quads = Vec::new();
            fonts.begin_frame();
            let style = rune::TextStyle::new(size, 400.0);
            fonts.glyphs(text, style, 1.0, [0.0; 2], &mut quads);
            quads.retain(|q| q.color > 0);
            let edge = |i: usize| {
                let from = quads.iter().map(|q| q.rect[i]).fold(f32::MAX, f32::min);
                let to = quads
                    .iter()
                    .map(|q| q.rect[i] + q.rect[i + 2])
                    .fold(f32::MIN, f32::max);
                [from, to]
            };
            let area = [edge(0), edge(1)];
            (quads, area)
        };
        let (quads, [x, y]) = draw(all * 0.8);
        if quads.is_empty() {
            return None;
        }
        let large = (x[1] - x[0]).max(y[1] - y[0]).max(1.0);
        let (quads, [x, y]) = draw(all * 0.8 * (all * 0.98 / large).min(1.2));
        let mid = [(all - x[0] - x[1]) / 2.0, (all - y[0] - y[1]) / 2.0];
        let mut to = vec![0.0f32; (side * side * 4) as usize];
        for q in quads {
            let image = fonts.color_glyph(q.color);
            let ((w, h), px) = (image.size(), image.rgba());
            if w > 0 && h > 0 && px.len() == (w * h * 4) as usize {
                let [x, y, wide, high] = q.rect;
                put(
                    &mut to,
                    side,
                    (&px, [w, h]),
                    [x + mid[0], y + mid[1], wide, high],
                );
            }
        }
        Some(straight(&to))
    })
}

/// Lays a picture into a square one, whose colors are multiplied by how much is seen of them.
fn put(to: &mut [f32], side: u32, (px, [w, h]): (&[u8], [u32; 2]), [x, y, wide, high]: [f32; 4]) {
    let at = |x: u32, y: u32| {
        let i = ((y.min(h - 1) * w + x.min(w - 1)) * 4) as usize;
        let a = f32::from(px[i + 3]) / 255.0;
        [0, 1, 2, 3].map(|c| {
            if c == 3 {
                a
            } else {
                f32::from(px[i + c]) / 255.0 * a
            }
        })
    };
    let step = [w as f32 / wide.max(1.0), h as f32 / high.max(1.0)];
    // All points of the picture that lie below one of the square count alike.
    let span = |i: u32, from: f32, step: f32, n: u32| {
        let a = ((i as f32 - from) * step).max(0.0);
        let b = ((i as f32 + 1.0 - from) * step).min(n as f32);
        (b > a).then_some((a, b))
    };
    for i in 0..side {
        let Some((y0, y1)) = span(i, y, step[1], h) else {
            continue;
        };
        for j in 0..side {
            let Some((x0, x1)) = span(j, x, step[0], w) else {
                continue;
            };
            let (mut sum, mut area) = ([0.0; 4], 0.0);
            for v in y0 as u32..(y1.ceil() as u32).max(y0 as u32 + 1) {
                let tall = (y1.min(v as f32 + 1.0) - y0.max(v as f32)).max(0.0);
                for u in x0 as u32..(x1.ceil() as u32).max(x0 as u32 + 1) {
                    let part = tall * (x1.min(u as f32 + 1.0) - x0.max(u as f32)).max(0.0);
                    let c = at(u, v);
                    (0..4).for_each(|k| sum[k] += c[k] * part);
                    area += part;
                }
            }
            if area > 0.0 {
                let over = sum.map(|v| v / area);
                let k = ((i * side + j) * 4) as usize;
                (0..4).for_each(|c| to[k + c] = over[c] + to[k + c] * (1.0 - over[3]));
            }
        }
    }
}

fn straight(px: &[f32]) -> Vec<u8> {
    let one = |p: &[f32; 4]| {
        let a = p[3].clamp(0.0, 1.0);
        let c = |v: f32| {
            if a > 0.0 {
                (v / a * 255.0).round().clamp(0.0, 255.0) as u8
            } else {
                0
            }
        };
        [c(p[0]), c(p[1]), c(p[2]), (a * 255.0).round() as u8]
    };
    px.as_chunks::<4>().0.iter().flat_map(one).collect()
}

// --- The clipboard ---

/// Says that what is there came from here, and when. Others do not know it and leave it alone.
const OURS: &str = "application/x-denkink-copy";

#[derive(Debug, PartialEq)]
/// The image on the clipboard, or the files that were copied among the files of the person.
pub enum Found {
    Image(Vec<u8>),
    Files(Vec<PathBuf>),
    Text(String),
    Nothing,
}

const IMAGES: [&str; 6] = [
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/heic",
    "image/tiff",
    "image/bmp",
];

pub fn clipboard() -> Found {
    found(
        &clipboard::clipboard_available_formats(),
        clipboard::clipboard_read_format,
    )
}

fn found(there: &[String], read: impl Fn(&str) -> Option<Vec<u8>>) -> Found {
    let has = |m: &str| there.iter().any(|t| t.eq_ignore_ascii_case(m));
    if has("text/uri-list") {
        let files = clipboard::uri_list::parse(&read("text/uri-list").unwrap_or_default());
        if !files.is_empty() {
            return Found::Files(files);
        }
    }
    let image = IMAGES.iter().filter(|m| has(m)).find_map(|m| read(m));
    if let Some(b) = image.filter(|b| !b.is_empty()) {
        return Found::Image(b);
    }
    let kinds = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
    let text = kinds.iter().filter(|m| has(m)).find_map(|m| read(m));
    let text = text.map(|b| {
        String::from_utf8_lossy(&b)
            .trim_end_matches('\0')
            .to_string()
    });
    match text {
        Some(t) if !t.trim().is_empty() => Found::Text(t),
        _ => Found::Nothing,
    }
}

/// Another number whenever an app has put something there. Windows counts it. Elsewhere, what is there tells: whether it
/// came from here, or else what it is.
pub fn count() -> isize {
    if let Some(n) = clipboard::revision().filter(|_| cfg!(windows)) {
        return n as isize;
    }
    let there = clipboard::clipboard_available_formats();
    let mut all = blake3::Hasher::new();
    if there.iter().any(|t| t == OURS) {
        all.update(&clipboard::clipboard_read_format(OURS).unwrap_or_default());
    } else {
        for t in &there {
            all.update(t.as_bytes());
        }
        // On X11 it is known when it was put there. Otherwise its first bytes have to do.
        let stamp = there.iter().find(|t| *t == "TIMESTAMP");
        let kinds = [
            "text/plain;charset=utf-8",
            "UTF8_STRING",
            "text/plain",
            "text/uri-list",
        ];
        let known = kinds
            .iter()
            .chain(&IMAGES)
            .find(|k| there.iter().any(|t| t == *k));
        let which = stamp.map(String::as_str).or(known.copied());
        let what = which.and_then(clipboard::clipboard_read_format);
        all.update(&what.unwrap_or_default());
    }
    let hash = all.finalize();
    isize::from_ne_bytes(*hash.as_bytes().first_chunk().expect("32 bytes"))
}

fn give(offer: clipboard::ClipboardOffer) -> anyhow::Result<()> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let offer = offer.mime(OURS, format!("{}-{n}", std::process::id()));
    clipboard::clipboard_write_formats(offer)
        .map_err(|e| anyhow::anyhow!("the clipboard did not take it: {e}"))
}

pub fn set_png(png: &[u8]) -> anyhow::Result<()> {
    give(clipboard::ClipboardOffer::new().mime("image/png", png))
}

/// Puts a text on the clipboard.
pub fn copy_text(text: &str) {
    if let Err(e) = give(clipboard::ClipboardOffer::new().text(text)) {
        eprintln!("{e:#}");
    }
}

// --- Others ---

/// How the window asks for attention. Set by the app when it has one.
pub static CALL: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// What stands for the app among the open ones shows once that something has happened, if another app is in front.
pub fn call() {
    if let Some(call) = CALL.get() {
        call();
    }
}

/// Moves a file to the trash, where it can be taken back.
pub fn trash(path: &Path) -> anyhow::Result<()> {
    rune::trash_paths([path])
        .map_err(|e| anyhow::anyhow!("{e:?}"))
        .context("it could not be moved to the trash")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clipboard_is_read() {
        let see = |all: &[(&str, &[u8])]| {
            let kinds: Vec<String> = all.iter().map(|a| a.0.to_string()).collect();
            found(&kinds, |m| {
                all.iter().find(|a| a.0 == m).map(|a| a.1.to_vec())
            })
        };
        assert_eq!(see(&[]), Found::Nothing);
        assert_eq!(see(&[("text/plain", b"  \n")]), Found::Nothing);
        assert_eq!(
            see(&[("UTF8_STRING", "Grüße".as_bytes())]),
            Found::Text("Grüße".into())
        );
        let both = [("text/plain", &b"x"[..]), ("image/png", b"abc")];
        assert_eq!(see(&both), Found::Image(b"abc".to_vec()));
        let name = if cfg!(windows) {
            "C:\\Mein Bild.png"
        } else {
            "/tmp/Mein Bild.png"
        };
        let uris = clipboard::uri_list::encode(&[name.into()]);
        let files = [
            ("text/plain", name.as_bytes()),
            ("text/uri-list", &uris[..]),
        ];
        assert_eq!(see(&files), Found::Files(vec![name.into()]));
        // A link to a page is a text.
        let page = [
            ("text/uri-list", &b"https://example.com/\r\n"[..]),
            ("text/plain", b"https://example.com/"),
        ];
        assert_eq!(see(&page), Found::Text("https://example.com/".into()));
    }

    #[test]
    fn phones_are_known_by_the_beginning_of_their_pictures() {
        assert!(is_heif(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"));
        assert!(!is_heif(b"\0\0\0\x18ftypavif\0\0\0\0mif1avif"));
        assert!(!is_heif(b"\0\0\0\x18ftypmif1\0\0\0\0avifmif1"));
        assert!(!is_heif(b"\x89PNG\r\n\x1a\n") && !is_heif(b""));
        assert!(decode(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic").is_err());
    }

    /// The system needs a font for it. Without one there is no picture, and nothing breaks.
    #[test]
    fn emojis_are_drawn_in_the_middle() {
        const SIDE: u32 = 160;
        let Some(px) = letters("🌍", SIDE) else {
            assert!(
                std::env::var_os("DENKINK_FONTS").is_none(),
                "there is a font, but no picture"
            );
            return;
        };
        assert_eq!(px.len(), (SIDE * SIDE * 4) as usize);
        let seen = |i: usize| px[i * 4 + 3] > 128;
        let all = (0..(SIDE * SIDE) as usize).filter(|i| seen(*i));
        let mut edges = [SIDE as usize, 0, SIDE as usize, 0];
        for i in all.clone() {
            let (x, y) = (i % SIDE as usize, i / SIDE as usize);
            edges = [
                edges[0].min(x),
                edges[1].max(x),
                edges[2].min(y),
                edges[3].max(y),
            ];
        }
        let [l, r, t, b] = edges;
        assert!(all.count() > 9000, "{edges:?}");
        let side = SIDE as usize - 1;
        assert!(
            l.abs_diff(side - r) < 6 && t.abs_diff(side - b) < 6,
            "{edges:?}"
        );
        // The earth has blue and green, and not only gray.
        let blue = px
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 200 && p[2] > p[0].saturating_add(60));
        assert!(blue.count() > 1000);
        // Several characters that are one picture, and a letter that is none.
        let one = letters("👩‍🚀", SIDE).unwrap();
        assert!(one.as_chunks::<4>().0.iter().filter(|p| p[3] > 128).count() > 6000);
        assert!(letters("a", SIDE).is_none());
    }
}
