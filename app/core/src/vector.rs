//! Drawings as SVG and PDF: sharp in any size, for printing and for other programs.

use backend_capsule::{Drawn, Shot};
use bench_core::{Fill, HALO, ImageData, Stroke, area as inside, curve};
use flate2::{Compression, write::ZlibEncoder};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Arc;

type P = [f64; 2];

/// The longer side of the page in points.
pub const PAGE: f64 = 1200.0;
/// Thinner than this nobody sees them, and there can be very many.
const THINNEST: f64 = 0.004;

/// Takes the points of a stroke to the page.
struct Way {
    scale: f64,
    shift: P,
}

impl Way {
    fn new(d: &Drawn, shot: &Shot) -> Self {
        let (map, cam) = (d.place.to(shot.world()), shot.camera());
        let half = shot.size.map(|v| f64::from(v) / 2.0);
        Self {
            scale: map.scale * cam.zoom,
            shift: [0, 1].map(|i| (map.offset[i] - cam.center[i]) * cam.zoom + half[i]),
        }
    }

    fn at(&self, p: P) -> P {
        [0, 1].map(|i| p[i] * self.scale + self.shift[i])
    }
}

/// Three digits after the point, without zeros at the end.
fn number(out: &mut String, v: f64) {
    let start = out.len();
    let _ = write!(out, "{v:.3}");
    while out.ends_with('0') {
        out.pop();
    }
    if out.ends_with('.') {
        out.pop();
    }
    if &out[start..] == "-0" {
        out.truncate(start);
        out.push('0');
    }
}

fn numbers(out: &mut String, all: &[P]) {
    for p in all {
        for v in p {
            number(out, *v);
            out.push(' ');
        }
    }
}

/// A line of one width, or the area of one whose width changes.
enum Path {
    Line(Vec<[P; 4]>, bool),
    Area(Vec<P>),
}

/// The curves from point to point.
fn around<'a>(s: &'a Stroke, way: &'a Way) -> impl Iterator<Item = [P; 4]> + 'a {
    (0..s.points.len() - 1).map(|i| curve::cubic(s, i).map(|p| way.at(p)))
}

fn path(s: &Stroke, way: &Way) -> Path {
    if !s.pressure.is_empty() {
        let mut center = Vec::new();
        curve::flatten(s, 0.05 / way.scale, |p, w| center.push((way.at(p), w)));
        return Path::Area(area(&center, f64::from(s.width) * way.scale / 2.0));
    }
    let straight = !s.handles.is_empty() && s.handles.iter().flatten().all(|v| *v == 0.0);
    Path::Line(around(s, way).collect(), straight)
}

/// What a stroke consists of, bottom first.
enum Part {
    /// All that it goes around.
    Face([u8; 4]),
    /// Lines beside each other, and how wide they are.
    Hatching(Vec<[P; 2]>, f64, [u8; 4]),
    /// A line like that of the stroke.
    Line(Stroke),
}

fn parts(s: &Stroke) -> Vec<Part> {
    let mut out = Vec::new();
    if let Some(fill) = s.extra().fill {
        let color = fill.shown(s.color);
        out.push(match fill {
            Fill { hatch: false, .. } => Part::Face(color),
            _ => {
                let a = inside::of(s, fill);
                Part::Hatching(a.lines, a.radius * 2.0, color)
            }
        });
    }
    if s.extra().glow {
        // Ever narrower lines above each other come close to light that gets weaker.
        const STEPS: i32 = 10;
        let mut before = 0.0;
        for k in 1..=STEPS {
            let t = f64::from(k) / f64::from(STEPS + 1);
            let strong = 0.55 * t * t;
            let alpha = 1.0 - (1.0 - strong) / (1.0 - before);
            before = strong;
            let mut s = s.clone();
            s.width *= HALO - (HALO - 1.0) * t as f32;
            s.color[3] = (f64::from(s.color[3]) * alpha).round() as u8;
            out.push(Part::Line(s));
        }
    }
    if s.is_dashed() {
        out.extend(s.dashes().into_iter().map(Part::Line));
    } else if s.color[3] > 0 {
        out.push(Part::Line(s.clone()));
    }
    out
}

/// Around a line whose width changes: along one side, around the end and back.
fn area(line: &[(P, f64)], half: f64) -> Vec<P> {
    let n = line.len();
    let side = |sign: f64| {
        (0..n).map(move |i| {
            let (a, b) = (line[i.saturating_sub(1)].0, line[(i + 1).min(n - 1)].0);
            let d = [b[0] - a[0], b[1] - a[1]];
            let long = d[0].hypot(d[1]).max(f64::MIN_POSITIVE);
            let r = line[i].1 * half * sign;
            [
                line[i].0[0] - d[1] / long * r,
                line[i].0[1] + d[0] / long * r,
            ]
        })
    };
    let cap = |p: (P, f64), from: P| {
        let start = (from[1] - p.0[1]).atan2(from[0] - p.0[0]);
        (1..8).map(move |k| {
            let (sin, cos) = (start - f64::from(k) / 8.0 * std::f64::consts::PI).sin_cos();
            [p.0[0] + cos * p.1 * half, p.0[1] + sin * p.1 * half]
        })
    };
    let mut out: Vec<P> = side(1.0).collect();
    out.extend(cap(line[n - 1], out[n - 1]));
    let back: Vec<P> = side(-1.0).collect();
    out.extend(back.iter().rev());
    out.extend(cap(line[0], back[0]));
    out
}

fn is_seen(s: &Stroke, way: &Way) -> bool {
    s.image().is_some() || f64::from(s.width) * way.scale > THINNEST
}

fn svg_part(out: &mut String, s: &Stroke, part: Part, way: &Way) {
    let paint = |[r, g, b, _]: [u8; 4]| format!("#{r:02x}{g:02x}{b:02x}");
    let see_through = |out: &mut String, name: &str, alpha: u8| {
        if alpha < 255 {
            let _ = write!(out, " {name}-opacity=\"");
            number(out, f64::from(alpha) / 255.0);
            out.push('"');
        }
    };
    out.push_str("<path d=\"M");
    match part {
        Part::Face(color) => {
            let all: Vec<[P; 4]> = around(s, way).collect();
            numbers(out, &all[0][..1]);
            for p in &all {
                out.push('C');
                numbers(out, &p[1..]);
            }
            let _ = write!(out, "Z\" stroke=\"none\" fill=\"{}\"", paint(color));
            see_through(out, "fill", color[3]);
        }
        Part::Hatching(lines, width, color) => {
            for (i, l) in lines.iter().enumerate() {
                if i > 0 {
                    out.push('M');
                }
                numbers(out, &[way.at(l[0])]);
                out.push('L');
                numbers(out, &[way.at(l[1])]);
            }
            let _ = write!(out, "\" stroke=\"{}\" stroke-width=\"", paint(color));
            number(out, width * way.scale);
            out.push('"');
            see_through(out, "stroke", color[3]);
        }
        Part::Line(s) => match path(&s, way) {
            Path::Line(parts, straight) => {
                numbers(out, &[parts[0][0]]);
                for p in &parts {
                    out.push(if straight { 'L' } else { 'C' });
                    numbers(out, if straight { &p[3..] } else { &p[1..] });
                }
                let _ = write!(out, "\" stroke=\"{}\" stroke-width=\"", paint(s.color));
                number(out, f64::from(s.width) * way.scale);
                out.push('"');
                see_through(out, "stroke", s.color[3]);
            }
            Path::Area(points) => {
                numbers(out, &points);
                let _ = write!(out, "Z\" fill=\"{}\"", paint(s.color));
                see_through(out, "fill", s.color[3]);
            }
        },
    }
    out.push_str("/>\n");
}

pub fn svg(strokes: &[Drawn], shot: &Shot) -> Vec<u8> {
    let [w, h] = shot.size;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n\
         <g fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n"
    );
    let mut images: HashMap<usize, usize> = HashMap::new();
    for d in strokes {
        let (s, way) = (d.stroke(), Way::new(d, shot));
        if !is_seen(s, &way) {
            continue;
        }
        if let Some(image) = s.image() {
            let next = images.len();
            let mut new = false;
            let id = *images
                .entry(Arc::as_ptr(&image.data) as usize)
                .or_insert_with(|| {
                    new = true;
                    next
                });
            if new {
                let _ = writeln!(
                    out,
                    "<defs><image id=\"i{id}\" width=\"1\" height=\"1\" preserveAspectRatio=\"none\" \
                     href=\"data:image/{};base64,{}\"/></defs>",
                    if image.data.file.starts_with(b"\xff\xd8") {
                        "jpeg"
                    } else {
                        "png"
                    },
                    base64(&web_file(&image.data))
                );
            }
            let [a, b, _, e] = [0, 1, 2, 3].map(|i| way.at(s.points[i].map(f64::from)));
            out.push_str("<use href=\"#i");
            let _ = write!(out, "{id}\" transform=\"matrix(");
            numbers(
                &mut out,
                &[[b[0] - a[0], b[1] - a[1]], [e[0] - a[0], e[1] - a[1]], a],
            );
            out.push_str(")\"/>\n");
            continue;
        }
        for part in parts(s) {
            svg_part(&mut out, s, part, &way);
        }
    }
    out.push_str("</g>\n</svg>\n");
    out.into_bytes()
}

/// What browsers know: PNG or JPEG.
fn web_file(d: &ImageData) -> Vec<u8> {
    let known = d.file.starts_with(b"\x89PNG") || d.file.starts_with(b"\xff\xd8");
    let png = (!known).then(|| crate::photo::encode(&d.rgba, d.width, d.height).ok());
    png.flatten().unwrap_or_else(|| d.file.clone())
}

fn base64(b: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let v = c.iter().fold(0u32, |v, &b| v << 8 | u32::from(b)) << (8 * (3 - c.len()));
        for i in 0..4 {
            let sign = SIGNS[(v >> (18 - 6 * i) & 63) as usize];
            out.push(if i <= c.len() { sign.into() } else { '=' });
        }
    }
    out
}

fn deflate(b: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    let done = z.write_all(b).and_then(|()| z.finish());
    done.expect("writing to memory")
}

/// One page as large as the drawing.
pub fn pdf(strokes: &[Drawn], shot: &Shot) -> Vec<u8> {
    let [w, h] = shot.size;
    // PDF counts from below.
    let mut page = format!("1 0 0 -1 0 {h} cm 1 J 1 j\n");
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let mut images: HashMap<usize, usize> = HashMap::new();
    let mut alphas: Vec<u8> = Vec::new();
    let mut state: Option<([u8; 4], bool)> = None;
    for d in strokes {
        let (s, way) = (d.stroke(), Way::new(d, shot));
        if !is_seen(s, &way) {
            continue;
        }
        if let Some(image) = s.image() {
            let id = *images
                .entry(Arc::as_ptr(&image.data) as usize)
                .or_insert_with(|| {
                    objects.push(image_object(&image.data, 6 + objects.len()));
                    objects.push(mask_object(&image.data));
                    3 + objects.len()
                });
            let [a, _, c, e] = [0, 1, 2, 3].map(|i| way.at(s.points[i].map(f64::from)));
            // Its lower left corner is where it begins, and it goes up.
            // The marker before it can be seen through.
            if !alphas.contains(&255) {
                alphas.push(255);
            }
            page.push_str("q /A255 gs ");
            numbers(
                &mut page,
                &[[c[0] - e[0], c[1] - e[1]], [a[0] - e[0], a[1] - e[1]], e],
            );
            let _ = writeln!(page, "cm /I{id} Do Q");
            continue;
        }
        for part in parts(s) {
            let (color, fill, path) = match part {
                Part::Face(color) => (color, true, None),
                Part::Hatching(_, _, color) => (color, false, None),
                Part::Line(ref s) => {
                    let path = path(s, &way);
                    (s.color, matches!(path, Path::Area(_)), Some(path))
                }
            };
            if state != Some((color, fill)) {
                for v in &color[..3] {
                    number(&mut page, f64::from(*v) / 255.0);
                    page.push(' ');
                }
                page.push_str(if fill { "rg " } else { "RG " });
                let alpha = color[3];
                if !alphas.contains(&alpha) {
                    alphas.push(alpha);
                }
                let _ = writeln!(page, "/A{alpha} gs");
                state = Some((color, fill));
            }
            let width = |page: &mut String, v: f64| {
                number(page, v * way.scale);
                page.push_str(" w ");
            };
            match (part, path) {
                (Part::Face(_), _) => {
                    let all: Vec<[P; 4]> = around(s, &way).collect();
                    numbers(&mut page, &all[0][..1]);
                    page.push_str("m ");
                    for p in &all {
                        numbers(&mut page, &p[1..]);
                        page.push_str("c ");
                    }
                    page.push_str("f\n");
                }
                (Part::Hatching(lines, wide, _), _) => {
                    width(&mut page, wide);
                    for [a, b] in lines {
                        numbers(&mut page, &[way.at(a)]);
                        page.push_str("m ");
                        numbers(&mut page, &[way.at(b)]);
                        page.push_str("l ");
                    }
                    page.push_str("S\n");
                }
                (Part::Line(s), Some(Path::Line(parts, straight))) => {
                    width(&mut page, s.width.into());
                    numbers(&mut page, &[parts[0][0]]);
                    page.push_str("m ");
                    for p in &parts {
                        numbers(&mut page, if straight { &p[3..] } else { &p[1..] });
                        page.push_str(if straight { "l " } else { "c " });
                    }
                    page.push_str("S\n");
                }
                (_, Some(Path::Area(points))) => {
                    numbers(&mut page, &points[..1]);
                    page.push_str("m ");
                    for p in &points[1..] {
                        numbers(&mut page, std::slice::from_ref(p));
                        page.push_str("l ");
                    }
                    page.push_str("f\n");
                }
                (Part::Line(_), None) => {}
            }
        }
    }
    let page = deflate(page.as_bytes());
    let mut names = String::new();
    images.values().for_each(|i| {
        let _ = write!(names, "/I{i} {i} 0 R ");
    });
    let mut looks = String::new();
    for a in alphas {
        let v = f64::from(a) / 255.0;
        let _ = write!(looks, "/A{a} << /CA {v:.3} /ca {v:.3} >> ");
    }
    let mut all: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents 4 0 R \
             /Resources << /XObject << {names}>> /ExtGState << {looks}>> >> >>"
        )
        .into_bytes(),
        stream("/Filter /FlateDecode", &page),
    ];
    all.extend(objects);
    let mut out = b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut starts = Vec::new();
    for (i, o) in all.iter().enumerate() {
        starts.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(o);
        out.extend(b"\nendobj\n");
    }
    let table = out.len();
    let n = all.len() + 1;
    out.extend(format!("xref\n0 {n}\n0000000000 65535 f \n").bytes());
    for s in starts {
        out.extend(format!("{s:010} 00000 n \n").bytes());
    }
    let end = format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
    out.extend(end.bytes());
    out
}

fn stream(what: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {what} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend(data);
    out.extend(b"\nendstream");
    out
}

fn image_object(d: &ImageData, mask: usize) -> Vec<u8> {
    let what = format!(
        "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB \
         /BitsPerComponent 8 /SMask {mask} 0 R /Filter /FlateDecode",
        d.width, d.height
    );
    let rgb = d
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]]);
    stream(&what, &deflate(&rgb.collect::<Vec<u8>>()))
}

fn mask_object(d: &ImageData) -> Vec<u8> {
    let what = format!(
        "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray \
         /BitsPerComponent 8 /Filter /FlateDecode",
        d.width, d.height
    );
    let a: Vec<u8> = d.rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
    stream(&what, &deflate(&a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        let mut s = String::new();
        numbers(&mut s, &[[1.5, -0.0001], [100.0, 2.0004]]);
        assert_eq!(s, "1.5 0 100 2 ");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
}
