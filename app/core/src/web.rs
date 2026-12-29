//! What is loaded from the internet for somebody who has searched there: images, and the page that one belongs to. Only
//! from public addresses, and with the program that the system brings for it.

use crate::agents::LARGEST;
use std::path::Path;

/// Of a page. The name of its image stands near its beginning.
const PAGE: usize = 3 << 20;

/// Only what everybody can see in the internet, not what lies in this house.
pub fn is_public(address: &str) -> bool {
    let Some(rest) = address.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.');
    let last = host.rsplit('.').next().unwrap_or("");
    host.contains('.')
        && host.chars().all(name)
        && last.chars().any(|c| c.is_ascii_alphabetic())
        && !matches!(
            last,
            "local" | "localhost" | "internal" | "lan" | "home" | "arpa"
        )
        && !address.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Loads what is at an address into a file. Err: why not.
pub fn load(address: &str, to: &Path, most: usize, seconds: u32) -> Result<(), String> {
    if !is_public(address) {
        return Err("An address begins with https:// and the name of a public host.".into());
    }
    let mut curl = crate::system::command(&crate::system::curl());
    curl.args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--max-redirs", "5", "--max-time", &seconds.to_string()])
        .args(["--max-filesize", &most.to_string()])
        .args(["--user-agent", "Denkink/0.1 (drawing app)"])
        .arg("--output")
        .arg(to)
        .arg("--")
        .arg(address);
    let done = curl.output().map_err(|e| format!("curl: {e}"))?;
    if done.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&done.stderr).trim().to_string();
    Err(format!("It could not be loaded: {why}"))
}

/// The ending for the file of an image that begins like this.
pub fn kind_of(file: &[u8]) -> Option<&'static str> {
    match file {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("webp"),
        [_, _, _, _, b'f', b't', b'y', b'p', b'h', b'e', ..] => Some("heic"),
        _ => None,
    }
}

/// The file of the image at `address`, or else of the one that the page `source` shows of itself. `part`: a file that is
/// used for that, and is gone afterwards.
pub fn image(address: &str, source: &str, part: &Path, seconds: u32) -> Option<Vec<u8>> {
    let file = |address: &str, most: usize| {
        load(address, part, most, seconds).ok()?;
        let file = std::fs::read(part).ok();
        let _ = std::fs::remove_file(part);
        file.filter(|f| f.len() <= most)
    };
    let image = |address: &str| file(address, LARGEST).filter(|f| kind_of(f).is_some());
    let own = is_public(address).then(|| image(address)).flatten();
    own.or_else(|| {
        let page = file(source, PAGE)?;
        image(&shown_by(&String::from_utf8_lossy(&page), source)?)
    })
}

/// The address of the image that a page has for those who link to it.
fn shown_by(page: &str, address: &str) -> Option<String> {
    let mut found: Option<(usize, String)> = None;
    for tag in page.split("<meta").skip(1) {
        let Some((tag, _)) = tag.split_once('>') else {
            continue;
        };
        let of = |key: &str| {
            let begin = format!("{key}=");
            let mut rest = tag;
            loop {
                let (before, after) = rest.split_once(begin.as_str())?;
                rest = after;
                if !before.ends_with(|c: char| c.is_ascii_whitespace()) {
                    continue;
                }
                let quote = after.chars().next()?;
                return match quote {
                    '"' | '\'' => after[1..].split(quote).next(),
                    _ => after.split([' ', '/']).next(),
                };
            }
        };
        let name = of("property").or_else(|| of("name")).unwrap_or("");
        let names = [
            "og:image",
            "og:image:secure_url",
            "og:image:url",
            "twitter:image",
        ];
        let Some(rank) = names.iter().position(|n| *n == name) else {
            continue;
        };
        let Some(image) = of("content").and_then(|c| whole(c.trim(), address)) else {
            continue;
        };
        if found.as_ref().is_none_or(|f| rank < f.0) {
            found = Some((rank, image));
        }
    }
    found.map(|f| f.1)
}

/// An address as it stands in a page, which can leave out what it has in common with that of the page.
fn whole(address: &str, page: &str) -> Option<String> {
    let address = address.replace("&amp;", "&");
    let host = page.strip_prefix("https://")?;
    let host = host.split(['/', '?', '#']).next()?;
    let all = if let Some(rest) = address.strip_prefix("//") {
        format!("https://{rest}")
    } else if address.starts_with('/') {
        format!("https://{host}{address}")
    } else if let Some(rest) = address.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        address
    };
    is_public(&all).then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_says_which_image_is_its_own() {
        let page = |meta: &str| format!("<html><head><title>x</title>{meta}</head><body>");
        let at = "https://shop.example.com/grills/3?x=1";
        for (meta, is) in [
            (
                r#"<meta property="og:image" content="https://a.example.com/1.jpg?a=1&amp;b=2">"#,
                Some("https://a.example.com/1.jpg?a=1&b=2"),
            ),
            (
                "<meta content='//b.example.com/2.png' property='og:image'/>",
                Some("https://b.example.com/2.png"),
            ),
            (
                r#"<meta name="twitter:image" content="/t.png"><meta property="og:image" content="/o.png">"#,
                Some("https://shop.example.com/o.png"),
            ),
            (
                r#"<meta data-content="no" property="og:image" content="http://c.example.com/3.webp">"#,
                Some("https://c.example.com/3.webp"),
            ),
            (
                r#"<meta property="og:image" content="https://192.168.1.1/a.png">"#,
                None,
            ),
            (
                r#"<meta property="og:image" content="file:///etc/passwd">"#,
                None,
            ),
            (r#"<meta property="og:image">"#, None),
            (
                r#"<meta property="og:title" content="https://a.example.com/1.jpg">"#,
                None,
            ),
            ("<meta property=", None),
        ] {
            assert_eq!(shown_by(&page(meta), at).as_deref(), is, "{meta}");
        }
    }

    #[test]
    fn nothing_else_is_loaded() {
        let part = std::env::temp_dir().join(format!("denkink-web-{}", std::process::id()));
        for a in [
            "http://example.com/a.png",
            "https://localhost/",
            "file:///etc/hosts",
            "",
        ] {
            assert!(load(a, &part, 1000, 5).is_err(), "{a}");
            assert_eq!(image(a, a, &part, 5), None, "{a}");
        }
        assert!(!part.exists());
    }
}
