//! One person at the canvas, or several at the same one.

use super::*;
use crate::board::TextShape;

/// Arrows with gaps: from far and near, moved, bent, taken back, chosen, in the file and as SVG.
#[test]
fn arrows_are_dashed() {
    let mut t = Trial::new();
    let dashed = |t: &mut Trial| -> Vec<bool> {
        let all = t.r.document();
        let arrows = all.iter().filter(|d| d.stroke().extra().arrow.is_some());
        arrows.map(|d| d.stroke().is_dashed()).collect()
    };
    for (i, x) in [100.0, 700.0].into_iter().enumerate() {
        t.input(Input::Use(Tool::Brush));
        t.drag(&[[x, 500.0], [x + 60.0, 560.0], [x + 120.0, 500.0]]);
        t.input(Input::Use(Tool::Arrow));
        t.input(Input::Dashed(i == 1));
        t.input(Input::Size(2 + 2 * i as u8));
        t.drag(&[[x + 60.0, 530.0], [x + 200.0, 300.0], [x + 400.0, 120.0]]);
    }
    assert_eq!(dashed(&mut t), [false, true]);
    t.input(Input::Size(1));
    t.drag(&[[100.0, 700.0], [600.0, 720.0], [1100.0, 700.0]]);
    // Too short for a gap.
    t.drag(&[[1200.0, 700.0], [1210.0, 700.0], [1218.0, 700.0]]);
    t.check();
    save(&mut t, "dashed");
    // While it is pulled it looks as it will be.
    t.input(Input::Move([1000.0, 600.0]));
    t.input(Input::Primary(true));
    t.input(Input::Move([1200.0, 400.0]));
    t.frame();
    now(&mut t, "dashed-pulled");
    t.input(Input::Cancel);
    // Bent, and with what it holds on to.
    t.input(Input::Use(Tool::Hand));
    t.drag(&[[600.0, 710.0], [600.0, 740.0], [600.0, 780.0]]);
    t.drag(&[[700.0, 500.0], [680.0, 560.0], [660.0, 600.0]]);
    t.check();
    assert_eq!(dashed(&mut t), [false, true, true, true]);
    save(&mut t, "dashed-bent");
    for (way, n) in [(1.0, 30), (1.0, 60), (-1.0, 90), (-1.0, 30), (1.0, 30)] {
        (0..n).for_each(|_| t.input(Input::Wheel(way)));
        t.check();
        save(&mut t, &format!("dashed-{way}-{n}"));
    }
    // Those that are chosen, both ways, and one undo for all.
    t.input(Input::All);
    assert_eq!(t.b.look.dashed, Some(false));
    t.input(Input::Dashed(true));
    assert_eq!(
        (dashed(&mut t), t.b.look.dashed),
        (vec![true; 4], Some(true))
    );
    t.input(Input::Dashed(false));
    assert_eq!(dashed(&mut t), [false; 4]);
    t.input(Input::Undo);
    t.input(Input::Undo);
    assert_eq!(dashed(&mut t), [false, true, true, true]);
    t.check();
    // Moved and made larger with the frame.
    t.input(Input::All);
    t.drag(&[[600.0, 400.0], [640.0, 420.0], [660.0, 430.0]]);
    t.check();
    let doc = t.b.picture(&mut t.r);
    let bytes = crate::file::encode(&doc.strokes, &doc.at, doc.cam, &doc.doc);
    let back = crate::file::decode(&bytes).unwrap();
    assert_eq!(back.strokes.iter().filter(|s| s.1.is_dashed()).count(), 3);
    // Without an arrow, nothing is said about it.
    t.input(Input::Leave);
    t.input(Input::Use(Tool::Brush));
    assert_eq!(t.b.look.dashed, Some(true));
}

/// All looks of a shape and of light, on both papers and from far and near.
#[test]
fn shapes_are_filled_and_lines_glow() {
    let mut t = Trial::new();
    let ring = |x: f64, y: f64, rx: f64, ry: f64| -> Vec<P> {
        let at = |i: i32| (f64::from(i) / 40.0 * std::f64::consts::TAU).sin_cos();
        (0..=40)
            .map(|i| [x + at(i).1 * rx, y + at(i).0 * ry])
            .collect()
    };
    let boxed = |x: f64, y: f64| {
        let (w, h) = (x + 200.0, y + 150.0);
        vec![[x, y], [w, y], [w, h], [x, h], [x, y]]
    };
    let kinds = [Inside::Nothing, Inside::Color, Inside::Hatching];
    text(&mut t, [350.0, 120.0], "Hallo Welt");
    for (i, kind) in (0..).zip(kinds) {
        let x = 60.0 + f64::from(i) * 260.0;
        for (way, middle) in [
            (boxed(x, 60.0), [x + 100.0, 130.0]),
            (ring(x + 100.0, 330.0, 100.0, 80.0), [x + 100.0, 330.0]),
        ] {
            t.input(Input::Use(Tool::Brush));
            t.input(Input::Color(i * 2));
            t.input(Input::Nib(Nib::Pen));
            t.input(Input::Move(way[0]));
            t.input(Input::Primary(true));
            for w in way.windows(2) {
                let mix = |k: i32, i: usize| w[0][i] + (w[1][i] - w[0][i]) * f64::from(k) / 5.0;
                (1..=5).for_each(|k| t.input(Input::Move([mix(k, 0), mix(k, 1)])));
            }
            t.now += Duration::from_secs(1);
            t.frame();
            t.input(Input::Primary(false));
            t.input(Input::Move(middle));
            t.input(Input::Fill(kind));
        }
    }
    t.input(Input::Nib(Nib::Glow));
    for i in 0..6 {
        let y = 60.0 + f64::from(i) * 60.0;
        t.input(Input::Color(i as u8));
        t.input(Input::Size(i as u8 % 4));
        t.drag(&[
            [900.0, y],
            [1000.0, y + 40.0],
            [1100.0, y - 20.0],
            [1200.0, y + 20.0],
        ]);
    }
    let fills = |t: &mut Trial| -> usize {
        let all = t.r.document();
        all.iter()
            .filter(|d| d.stroke().extra().fill.is_some())
            .count()
    };
    t.input(Input::Move([1000.0, 700.0]));
    assert_eq!(fills(&mut t), 4);
    for dark in [false, true] {
        t.act(Act::Dark(dark));
        t.check();
        save(&mut t, &format!("looks-{dark}"));
        // Into the hatching, and out again.
        t.input(Input::Move([700.0, 330.0]));
        for (way, n) in [(1.0, 90), (-1.0, 90), (-1.0, 40), (1.0, 40)] {
            (0..n).for_each(|_| t.input(Input::Wheel(way)));
            t.check();
            save(&mut t, &format!("looks-{dark}-{way}-{n}"));
        }
    }
    // Rubbed inside, only what is inside goes.
    t.act(Act::Dark(false));
    t.input(Input::Use(Tool::Eraser));
    t.drag(&[[620.0, 330.0], [720.0, 330.0]]);
    assert_eq!((fills(&mut t), t.r.document().len()), (3, 25));
    t.input(Input::Undo);
    assert_eq!(fills(&mut t), 4);
    // Moved by the hand and with the frame, it comes along.
    t.input(Input::Use(Tool::Hand));
    t.drag(&[[780.0, 210.0], [840.0, 250.0]]);
    t.input(Input::Use(Tool::Select));
    t.tap([440.0, 330.0]);
    t.drag(&[[440.0, 330.0], [500.0, 500.0]]);
    t.check();
    save(&mut t, "looks-moved");
    let same = |t: &mut Trial| {
        let doc = t.b.picture(&mut t.r);
        let bytes = crate::file::encode(&doc.strokes, &doc.at, doc.cam, &doc.doc);
        let back = crate::file::decode(&bytes).unwrap();
        let all = doc.strokes.iter().map(|d| d.stroke().clone());
        all.eq(back.strokes.into_iter().map(|s| s.1))
    };
    assert!(same(&mut t));
    let all = t.r.document();
    let shot = backend_capsule::Shot::new(&all, None).unwrap();
    let (svg, pdf) = (
        crate::vector::svg(&all, &shot),
        crate::vector::pdf(&all, &shot),
    );
    let count = |what: &str| {
        svg.windows(what.len())
            .filter(|w| *w == what.as_bytes())
            .count()
    };
    // Two faces, two times hatching, and six lines with ten times light.
    assert_eq!((count("fill-opacity"), count("stroke-opacity")), (2, 62));
    if let Ok(dir) = std::env::var("TRIAL_OUT") {
        std::fs::write(format!("{dir}/looks.svg"), svg).unwrap();
        std::fs::write(format!("{dir}/looks.pdf"), pdf).unwrap();
    }
}

/// Draws around corners, as a neat shape with straight sides.
fn outline(t: &mut Trial, way: &[P]) {
    t.input(Input::Use(Tool::Brush));
    t.input(Input::Move(way[0]));
    t.input(Input::Primary(true));
    for w in way.windows(2) {
        for k in 1..=5 {
            let part = f64::from(k) / 5.0;
            let to = [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * part);
            t.input(Input::Move(to));
        }
    }
    t.now += Duration::from_secs(1);
    t.frame();
    t.input(Input::Primary(false));
}

fn boxed([x, y]: P, [w, h]: P) -> Vec<P> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]]
}

#[test]
fn paper_and_shapes_change_softly() {
    let mut t = Trial::new();
    outline(&mut t, &boxed([300.0, 200.0], [300.0, 200.0]));
    t.input(Input::Move([900.0, 600.0]));
    t.act(Act::Image(screenshot(200, 100), true));
    t.input(Input::Use(Tool::Brush));
    t.picture();
    let image = at(&now(&mut t, "soft-0"), [900.0, 600.0]);
    // From white to dark without a jump, while an image stays as it is.
    t.act(Act::Dark(true));
    let mut last = 255;
    let (mut frames, mut largest) = (0, 0);
    while t.b.moving() {
        let px = now(&mut t, &format!("soft-dark-{frames}"));
        let light = at(&px, [100.0, 100.0])[0];
        assert!(light <= last, "{light} after {last}");
        largest = largest.max(last - light);
        last = light;
        let there = at(&px, [900.0, 600.0]);
        assert!(
            (0..3).all(|i| (there[i] - image[i]).abs() < 4),
            "{there:?} {image:?}"
        );
        t.frame();
        frames += 1;
        assert!(frames < 300);
    }
    assert!(
        (25..60).contains(&frames) && largest < 24,
        "{frames} {largest}"
    );
    assert_eq!(t.b.look.dusk, 1.0);
    t.check();
    t.act(Act::Dark(false));
    t.check();
    // Hatching comes from the upper left.
    t.input(Input::Move([450.0, 300.0]));
    t.input(Input::Fill(Inside::Color));
    let paper = at(&now(&mut t, "soft-fill"), [320.0, 380.0]);
    assert_eq!(paper, [255; 3]);
    let mut first = [None; 2];
    for k in 0..200 {
        if !t.b.moving() {
            break;
        }
        let px = now(&mut t, &format!("soft-fill-{k}"));
        for (i, p) in [[320.0, 220.0], [580.0, 380.0]].into_iter().enumerate() {
            if first[i].is_none() && at(&px, p)[0] < 235 {
                first[i] = Some(k);
            }
        }
        t.frame();
    }
    let [Some(a), Some(b)] = first else {
        panic!("{first:?}")
    };
    assert!(b > a + 10, "{first:?}");
    t.check();
    // Whatever comes next does not wait for it.
    t.input(Input::Fill(Inside::Next));
    t.input(Input::Fill(Inside::Next));
    t.input(Input::Wheel(3.0));
    t.act(Act::Dark(true));
    t.act(Act::Dark(false));
    t.act(Act::Dark(true));
    t.input(Input::Undo);
    t.check();
}

/// White ink covers the lines of white paper, and so does a white picture. In no frame anything of them
/// shines through.
#[test]
fn ink_of_the_color_of_the_paper_covers_its_pattern() {
    let mut t = Trial::new();
    t.act(Act::Pattern(backend_capsule::Pattern::Squares));
    let white = crate::photo::encode(&[255; 200 * 120 * 4], 200, 120).unwrap();
    t.input(Input::Move([300.0, 600.0]));
    t.act(Act::Image(crate::photo::read(white).unwrap(), true));
    t.input(Input::Use(Tool::Brush));
    t.picture();
    // The lines of the paper from left to right at this height, outside and inside.
    let lines = |t: &Trial, paper: i32, [from, to]: [i32; 2], y: f64| {
        let px = t.r.read_pixels().unwrap();
        let off = |x: &i32| (at(&px, [f64::from(*x), y])[0] - paper).abs() > 3;
        (from..to).filter(off).count()
    };
    for (dark, paper) in [(false, 255), (true, 17)] {
        t.act(Act::Dark(dark));
        if dark {
            t.input(Input::Use(Tool::Eraser));
            t.input(Input::Size(2));
            t.drag(&[[200.0, 300.0], [1100.0, 300.0]]);
            t.input(Input::Use(Tool::Brush));
        }
        // White is shown as dark as dark paper.
        t.input(Input::Ink(0xffff_ffff));
        t.input(Input::Size(5));
        t.picture();
        assert!(lines(&t, paper, [250, 1050], 300.0) > 10);
        t.input(Input::Move([200.0, 300.0]));
        t.input(Input::Primary(true));
        (0..=30).for_each(|k| t.input(Input::Move([200.0 + f64::from(k) * 30.0, 300.0])));
        t.input(Input::Primary(false));
        for k in 0..40 {
            assert_eq!(lines(&t, paper, [250, 1050], 300.0), 0, "{dark} frame {k}");
            t.frame();
        }
        if !dark {
            assert_eq!(lines(&t, 255, [210, 390], 590.0), 0, "the picture");
        }
        // Something that mixes goes across it, in its own color.
        t.input(Input::Color(3));
        t.input(Input::Nib(Nib::Marker));
        t.input(Input::Color(3));
        t.drag(&[[500.0, 200.0], [500.0, 400.0]]);
        t.input(Input::Nib(Nib::Glow));
        t.input(Input::Color(2));
        t.input(Input::Size(3));
        t.drag(&[[900.0, 200.0], [900.0, 400.0]]);
        for k in 0..40 {
            assert_eq!(lines(&t, paper, [250, 440], 300.0), 0, "{dark} later {k}");
            assert_eq!(lines(&t, paper, [560, 800], 300.0), 0, "{dark} later {k}");
            t.frame();
        }
        t.picture();
        save(&mut t, &format!("pale-{dark}"));
        // Next to its line, light is not as strong as the line itself.
        let px = now(&mut t, "pale");
        let (line, beside, paper) = (
            at(&px, [900.0, 300.0]),
            at(&px, [918.0, 300.0]),
            at(&px, [700.0, 300.0]),
        );
        let far = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).max().unwrap();
        assert!(
            far(beside, paper) > 8 && far(beside, line) > 60,
            "{line:?} {beside:?}"
        );
        t.check();
        // From other distances, on the way there and at rest, and while something is moved.
        for (e, n) in [(Input::Pinch(0.03), 20), (Input::Pinch(-0.03), 20)] {
            t.input(Input::Move([700.0, 300.0]));
            for _ in 0..n {
                t.input(e);
                let there = at(&now(&mut t, "pale"), [700.0, 300.0])[0];
                assert_eq!(lines(&t, there, [650, 750], 300.0), 0);
            }
        }
        t.input(Input::Use(Tool::Select));
        t.tap([250.0, 300.0]);
        t.input(Input::Color(1));
        t.input(Input::Undo);
        t.picture();
        t.input(Input::Leave);
        t.check();
        t.input(Input::Use(Tool::Brush));
        t.input(Input::Nib(Nib::Pen));
    }
}

#[test]
fn a_shape_and_what_is_pulled_come_to_rest() {
    let mut t = Trial::new();
    // Drawn crooked, it becomes straight on a way that can be seen.
    let way = [
        [300.0, 200.0],
        [610.0, 212.0],
        [598.0, 405.0],
        [305.0, 392.0],
        [302.0, 206.0],
    ];
    t.input(Input::Move(way[0]));
    t.input(Input::Primary(true));
    for w in way.windows(2) {
        for k in 1..=8 {
            let part = f64::from(k) / 8.0;
            t.input(Input::Move(
                [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * part),
            ));
        }
    }
    t.now += Duration::from_secs(1);
    let mut pictures = Vec::new();
    for k in 0..60 {
        t.frame();
        if k == 5 {
            t.input(Input::Primary(false));
        }
        if k % 4 == 0 {
            pictures.push(now(&mut t, &format!("snap-{k}")));
        }
    }
    let different = pictures.windows(2).filter(|w| w[0] != w[1]).count();
    assert!((8..=12).contains(&different), "{different}");
    assert_eq!(t.r.document().len(), 1);
    assert!(!t.b.moving());
    t.check();
    // Pulled at its right edge, it goes on a little and comes back.
    let right = |px: &[u8]| {
        let dark = |x: &u32| at(px, [f64::from(*x), 300.0])[0] < 128;
        (0..SIZE[0]).rev().find(dark).unwrap()
    };
    t.input(Input::Use(Tool::Hand));
    let from = f64::from(right(&pictures[14])) - 4.0;
    t.input(Input::Move([from, 300.0]));
    t.input(Input::Primary(true));
    (1..=10).for_each(|k| t.input(Input::Move([from + f64::from(k) * 15.0, 300.0])));
    let there = right(&now(&mut t, "swing"));
    t.input(Input::Primary(false));
    let mut ends = Vec::new();
    while t.b.moving() {
        ends.push(right(&now(&mut t, &format!("swing-{}", ends.len()))));
        t.frame();
        assert!(ends.len() < 100);
    }
    let (least, most) = (*ends.iter().min().unwrap(), *ends.iter().max().unwrap());
    assert!(most > there + 2 && most < there + 14, "{there}: {ends:?}");
    assert!(
        least < there && ends.last().unwrap().abs_diff(there) < 2,
        "{ends:?}"
    );
    t.check();
    let before = t.all();
    t.input(Input::Undo);
    t.input(Input::Redo);
    assert_eq!(t.all(), before);
}

#[test]
fn arrows_come_along_while_something_is_moved() {
    let mut t = Trial::new();
    outline(&mut t, &boxed([200.0, 200.0], [160.0, 100.0]));
    outline(&mut t, &boxed([700.0, 200.0], [160.0, 100.0]));
    t.input(Input::Use(Tool::Arrow));
    t.drag(&[[280.0, 250.0], [780.0, 250.0]]);
    t.picture();
    t.input(Input::Use(Tool::Select));
    t.tap([860.0, 250.0]);
    assert!(t.b.look.chosen);
    let before = t.all();
    let shaft = |px: &[u8], p: P| at(px, p)[0] < 128;
    assert!(shaft(&now(&mut t, "along-0"), [530.0, 250.0]));
    // Held in the middle of its frame, which is where it can be moved.
    t.input(Input::Move([780.0, 250.0]));
    t.input(Input::Primary(true));
    (1..=10).for_each(|k| t.input(Input::Move([780.0, 250.0 + f64::from(k) * 30.0])));
    for _ in 0..200 {
        t.frame();
    }
    // Between both boxes, and not where it was.
    let px = now(&mut t, "along-1");
    let on = |px: &[u8], x: f64| {
        let dark = |y: &u32| at(px, [x, f64::from(*y)])[0] < 128;
        (0..SIZE[1]).filter(dark).map(f64::from).collect::<Vec<_>>()
    };
    let there = on(&px, 530.0);
    let middle = there.iter().sum::<f64>() / there.len() as f64;
    assert!(
        there.len() < 20 && (middle - 400.0).abs() < 6.0,
        "{there:?}"
    );
    // It never disappears on the way into the drawing.
    t.input(Input::Primary(false));
    for k in 0..40 {
        let there = on(&now(&mut t, &format!("along-2-{k}")), 530.0);
        assert!((4..20).contains(&there.len()), "{k}: {there:?}");
        t.frame();
    }
    t.check();
    t.input(Input::Undo);
    t.check();
    assert_eq!(t.all(), before);
    // Taken back while it is held.
    t.input(Input::Move([780.0, 250.0]));
    t.input(Input::Primary(true));
    (1..=5).for_each(|k| t.input(Input::Move([780.0, 250.0 + f64::from(k) * 30.0])));
    t.input(Input::Cancel);
    t.input(Input::Primary(false));
    t.check();
    assert_eq!(t.all(), before);
}

/// Thousands of shapes and glowing lines, against the same ones without anything.
#[test]
#[ignore = "a measurement"]
fn how_long_looks_take() {
    use bench_core::{Fill, Stroke, deep::Place, workload};
    let shape = |i: usize, looks: bool| {
        let (x, y) = ((i % 60) as f64 * 90.0, (i / 60) as f64 * 70.0);
        let mut s = Stroke {
            points: Vec::new(),
            width: 3.0,
            color: crate::cursor::COLORS[i % 6],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        let shape = if i.is_multiple_of(2) {
            crate::shapes::Shape::Ellipse([x, y], [40.0, 30.0])
        } else {
            crate::shapes::Shape::Lines(boxed([x - 40.0, y - 30.0], [80.0, 60.0]))
        };
        crate::shapes::put(&shape, &mut s);
        if looks {
            let (hatch, color) = (i % 4 < 2, None);
            s.set_extra(|e| e.fill = Some(Fill { hatch, color }));
        }
        s
    };
    for looks in [false, true] {
        let mut all: Vec<(Place, Stroke)> = Vec::new();
        for mut s in workload::generate(3000, 5, false) {
            s.set_extra(|e| e.glow = looks);
            all.push((Place::root(), s));
        }
        all.extend((0..3000).map(|i| (Place::root(), shape(i, looks))));
        let mut t = Trial::new();
        let start = Instant::now();
        t.r.open(all, &Place::root()).unwrap();
        let opened = start.elapsed().as_secs_f64() * 1e3;
        let mut times = Vec::new();
        let mut step = |t: &mut Trial, e: Input| {
            t.b.handle(t.now, e, &mut t.r).unwrap();
            let start = Instant::now();
            t.frame();
            times.push(start.elapsed().as_secs_f64() * 1e3);
        };
        step(&mut t, Input::Move([640.0, 400.0]));
        for (e, n) in [
            (Input::Pinch(0.02), 150),
            (Input::Pinch(-0.02), 260),
            (Input::Pinch(0.02), 110),
            (Input::Scroll([-9.0, -5.0]), 150),
        ] {
            (0..n).for_each(|_| step(&mut t, e));
        }
        times.sort_by(f64::total_cmp);
        let part = |p: f64| times[((times.len() - 1) as f64 * p) as usize];
        t.picture();
        let (start, mut frames) = (Instant::now(), 1);
        t.act(Act::Dark(true));
        while t.r.fading() == Some(false) {
            t.frame();
            frames += 1;
        }
        println!(
            "looks {looks}: opened in {opened:.0} ms, frames p50 {:.2} p95 {:.2} p99 {:.2} max {:.1} ms, \
             dark after {:.0} ms in {frames} frames",
            part(0.5),
            part(0.95),
            part(0.99),
            part(1.0),
            start.elapsed().as_secs_f64() * 1e3
        );
    }
}

#[test]
fn a_screenshot_is_moved_and_seen_from_afar() {
    let mut t = Trial::new();
    t.drag(&[[100.0, 100.0], [300.0, 150.0], [200.0, 300.0]]);
    t.drag(&[[900.0, 600.0], [1200.0, 650.0]]);
    t.input(Input::Move([500.0, 400.0]));
    t.act(Act::Image(screenshot(1400, 900), true));
    t.check();
    t.drag(&[[500.0, 400.0], [700.0, 460.0]]);
    t.check();
    t.drag(&[[700.0, 460.0], [520.0, 390.0]]);
    t.check();
    for wheel in [-1.0, 1.0] {
        for _ in 0..14 {
            t.input(Input::Wheel(wheel));
        }
        t.check();
    }
    for _ in 0..40 {
        t.input(Input::Wheel(-1.0));
    }
    t.check();
    for _ in 0..40 {
        t.input(Input::Wheel(1.0));
    }
    t.check();
    assert_eq!(t.r.document().len(), 3);
    t.input(Input::Undo);
    t.input(Input::Undo);
    t.input(Input::Undo);
    t.check();
    assert_eq!(t.r.document().len(), 2);
}

/// While something is held it is seen once, where it will be when it is let go.
#[test]
fn what_is_moved_is_not_seen_twice() {
    for (wheels, turn) in [(0, false), (50, false), (-70, true), (110, true)] {
        let mut t = Trial::new();
        t.drag(&[[100.0, 100.0], [300.0, 150.0], [1100.0, 700.0]]);
        t.act(Act::Image(screenshot(700, 400), false));
        t.input(Input::Leave);
        t.input(Input::Move([640.0, 400.0]));
        (0..wheels).for_each(|_| t.input(Input::Wheel(0.3)));
        (wheels..0).for_each(|_| t.input(Input::Wheel(-0.3)));
        t.input(Input::Use(Tool::Select));
        t.tap([640.0, 400.0]);
        assert!(t.b.look.chosen);
        t.picture();
        let mut at = [640.0, 400.0];
        t.input(Input::Primary(true));
        for _ in 0..30 {
            at = [at[0] + 7.0, at[1] - 4.0];
            t.input(Input::Move(at));
        }
        if turn {
            // The view can change while something is held.
            t.input(Input::Scroll([-30.0, 20.0]));
        }
        // It never counts as being at rest.
        for _ in 0..150 {
            t.frame();
            std::thread::sleep(Duration::from_millis(1));
        }
        let held = t.r.read_pixels().unwrap();
        t.input(Input::Primary(false));
        let done = t.picture();
        let pairs = held.chunks_exact(4).zip(done.chunks_exact(4));
        let far = |(a, b): &(&[u8], &[u8])| (0..3).any(|i| a[i].abs_diff(b[i]) > 90);
        let off = pairs.filter(far).count();
        assert!(off < 400, "{off} pixels differ, wheels {wheels}");
        t.check();
    }
}

#[test]
fn actual_size_from_everywhere() {
    let mut t = Trial::new();
    t.drag(&[[100.0, 100.0], [300.0, 150.0]]);
    t.act(Act::Image(screenshot(900, 500), false));
    for n in [-30, 30, 60, -60, 90, -90, 150] {
        for _ in 0..i32::abs(n) {
            t.input(Input::Wheel(f64::from(n.signum())));
        }
        t.input(Input::Go(View::Full));
        t.check();
        t.input(Input::Go(View::All));
        t.check();
    }
}

#[test]
fn a_lasso_chooses_everything_and_it_can_be_moved() {
    let mut t = Trial::new();
    t.act(Act::Image(screenshot(300, 200), false));
    text(&mut t, [200.0, 200.0], "Hallo Welt");
    t.drag(&[[900.0, 600.0], [1000.0, 650.0]]);
    t.input(Input::Use(Tool::Select));
    // Around the text.
    let around = |a: P, b: P| [a, [b[0], a[1]], b, [a[0], b[1]], a];
    t.drag(&around([150.0, 130.0], [600.0, 260.0]));
    assert!(t.b.look.chosen, "the text");
    let old = t.r.document();
    t.drag(&[[300.0, 200.0], [330.0, 500.0]]);
    t.check();
    let moved = |t: &mut Trial, old: &[backend_capsule::Drawn]| {
        let new = t.r.document();
        let pairs = new.iter().zip(old);
        pairs
            .filter(|(a, b)| a.stroke().points != b.stroke().points)
            .count()
    };
    assert!(moved(&mut t, &old) > 8, "{}", moved(&mut t, &old));
    t.tap([1200.0, 700.0]);
    t.drag(&around([450.0, 270.0], [830.0, 530.0]));
    assert!(t.b.look.chosen, "the image");
}

#[test]
fn a_careless_lasso_is_enough() {
    for wheels in [0, 12, 70, -40] {
        let mut t = Trial::new();
        t.act(Act::Image(screenshot(900, 500), false));
        text(&mut t, [300.0, 60.0], "Hallo Welt");
        t.input(Input::Leave);
        // At another depth than they were drawn at.
        t.input(Input::Move([640.0, 400.0]));
        (0..wheels).for_each(|_| t.input(Input::Wheel(1.0)));
        (wheels..0).for_each(|_| t.input(Input::Wheel(-1.0)));
        t.input(Input::Go(View::All));
        for _ in 0..100 {
            t.frame();
        }
        let old = t.all();
        let of = |t: &mut Trial, image: bool| {
            let all = t.r.document();
            let one = all.iter().filter(|d| d.stroke().image().is_some() == image);
            let keys: Vec<u64> = one.map(|d| d.key).collect();
            let b = t.r.bounds(&keys).unwrap();
            let px = |p: P| {
                let c = t.b.cam;
                let half = SIZE.map(|v| f64::from(v) / 2.0);
                [0, 1].map(|i| (p[i] - c.center[i]) * c.zoom + half[i])
            };
            (keys.len(), px([b[0], b[1]]), px([b[2], b[3]]))
        };
        for image in [false, true] {
            t.input(Input::Use(Tool::Select));
            let (n, a, c) = of(&mut t, image);
            // Only three quarters of it, and then a line that only goes across it.
            let to = [a[0] + (c[0] - a[0]) * 0.75, c[1] + 6.0];
            let from = a.map(|v| v - 6.0);
            let mid = [0, 1].map(|i| (a[i] + c[i]) / 2.0);
            let ways = [
                vec![from, [to[0], from[1]], to, [from[0], to[1]], from],
                vec![
                    [a[0] * 0.7 + c[0] * 0.3, mid[1]],
                    [a[0] * 0.3 + c[0] * 0.7, mid[1] + 4.0],
                ],
            ];
            for way in ways {
                t.tap([4.0, 4.0]);
                assert!(!t.b.look.chosen);
                t.drag(&way);
                assert_eq!(
                    t.b.select.keys.len(),
                    n,
                    "image {image} wheels {wheels} {way:?} {a:?} {c:?}"
                );
                t.drag(&[mid, [mid[0] + 60.0, mid[1] + 40.0]]);
                let (_, moved, _) = of(&mut t, image);
                assert!((moved[0] - a[0] - 60.0).abs() < 1.5, "{moved:?} {a:?}");
                t.check();
                t.input(Input::Undo);
                assert_eq!(t.all(), old);
                t.check();
            }
            // The eraser takes it away, and only it.
            t.input(Input::Use(Tool::Eraser));
            t.drag(&[[mid[0] - 30.0, a[1] + 2.0], [mid[0] - 30.0, c[1] - 2.0]]);
            assert_eq!(t.all().len(), old.len() - n);
            t.check();
            t.input(Input::Undo);
            assert_eq!(t.all(), old);
        }
    }
}

/// Whatever becomes of a stroke, it is still the same one.
#[test]
fn a_stroke_keeps_its_id() {
    let mut t = Trial::new();
    let ids = |t: &mut Trial| -> Vec<Id> {
        let p = t.b.rest().picture(&mut t.r);
        t.check_ids(&p);
        p.strokes.iter().map(Drawn::id).collect()
    };
    let rest = |t: &mut Trial| {
        (0..200).for_each(|_| {
            t.frame();
        })
    };
    // Saved while it is still on its way into its shape, and while an arrow and a pulled line are.
    outline(
        &mut t,
        &[
            [100.0, 100.0],
            [400.0, 100.0],
            [400.0, 300.0],
            [100.0, 300.0],
            [100.0, 100.0],
        ],
    );
    let landing = ids(&mut t);
    assert!(t.b.rest().landed());
    rest(&mut t);
    assert!(!t.b.rest().landed());
    assert_eq!((landing.len(), &landing), (1, &ids(&mut t)));
    t.input(Input::Use(Tool::Arrow));
    t.drag(&[[700.0, 200.0], [500.0, 200.0]]);
    t.drag(&[[900.0, 500.0], [410.0, 200.0]]);
    let landing = ids(&mut t);
    rest(&mut t);
    assert_eq!((landing.len(), &landing), (3, &ids(&mut t)));
    t.input(Input::Use(Tool::Hand));
    t.drag(&[[250.0, 300.0], [250.0, 400.0]]);
    assert_eq!(ids(&mut t), landing);
    rest(&mut t);
    assert_eq!(ids(&mut t), landing);
    // In another color, order and layer.
    t.input(Input::Use(Tool::Select));
    t.tap([100.0, 200.0]);
    t.input(Input::Color(3));
    t.input(Input::Front(true));
    t.act(Act::AddLayer);
    t.act(Act::IntoLayer(t.b.doc.active));
    let mut now = ids(&mut t);
    now.sort_unstable();
    assert_eq!(now, landing);
    // Of three pieces, one is the old stroke. All of it is one again after an undo.
    t.input(Input::Use(Tool::Brush));
    t.drag(&[[100.0, 600.0], [700.0, 600.0]]);
    let old = ids(&mut t);
    t.input(Input::Use(Tool::Eraser));
    t.input(Input::Parts(true));
    t.drag(&[[300.0, 560.0], [300.0, 640.0]]);
    t.drag(&[[500.0, 560.0], [500.0, 640.0]]);
    let pieces = ids(&mut t);
    assert_eq!(pieces.len(), old.len() + 2);
    assert!(old.iter().all(|i| pieces.contains(i)));
    t.input(Input::Undo);
    t.input(Input::Undo);
    assert_eq!(ids(&mut t), old);
    // A copy is another one.
    t.input(Input::Use(Tool::Select));
    t.tap([200.0, 600.0]);
    t.input(Input::Copy);
    t.input(Input::Paste(false));
    let copied = ids(&mut t);
    assert_eq!(copied.len(), old.len() + 1);
    // Letters that are typed anew stay what they were as far as there were any.
    text(&mut t, [800.0, 600.0], "Hallo");
    let letters = |t: &mut Trial| -> Vec<Id> {
        let mut all = t.r.document();
        all.retain(|d| d.stroke().extra().text.is_some());
        all.iter().map(Drawn::id).collect()
    };
    let before = letters(&mut t);
    t.input(Input::Use(Tool::Text));
    t.tap([815.0, 598.0]);
    assert_eq!(t.b.opened.take().unwrap().0, "Hallo");
    t.act(Act::Type("Holla die Waldfee".into(), 17, 17));
    t.input(Input::Use(Tool::Select));
    let after = letters(&mut t);
    assert!(after.len() > before.len());
    assert_eq!(after[..before.len()], before);
    t.input(Input::Undo);
    assert_eq!(letters(&mut t), before);
    ids(&mut t);
    t.check_file();
}

/// Turned and in any size, it is the same card when it is opened again.
#[test]
fn a_turned_card_is_opened() {
    let mut t = Trial::new();
    t.input(Input::Use(Tool::Card));
    t.tap([400.0, 300.0]);
    typed(&mut t, "Schief\nund doch gerade");
    t.act(Act::EndTyping);
    t.input(Input::All);
    let first = t.r.document();
    let keys: Vec<u64> = first.iter().map(|d| d.key).collect();
    let b = t.r.bounds(&keys).unwrap();
    let turn = backend_capsule::Motion {
        pivot: [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0],
        rotation: 0.6,
        scale: 0.5,
        shift: [0.0; 2],
    };
    let new = t.r.moved(&keys, &turn);
    t.r.replace(&keys, &new).unwrap();
    let frame = |t: &mut Trial| card_with(t, "Schief").0.stroke().points.clone();
    let was = frame(&mut t);
    t.input(Input::Use(Tool::Card));
    t.input(Input::Go(View::All));
    (0..100).for_each(|_| {
        t.frame();
    });
    t.tap([400.0, 300.0]);
    assert_eq!(t.b.opened.take().unwrap().0, "Schief\nund doch gerade");
    typed(&mut t, "Schief\nund doch gerader");
    t.act(Act::EndTyping);
    for (a, b) in was.iter().zip(frame(&mut t)) {
        assert!(
            (a[0] - b[0]).hypot(a[1] - b[1]) < 0.2,
            "{was:?} {:?}",
            frame(&mut t)
        );
    }
    t.check_file();
}

/// A note becomes a card where it is, and what points at it still does.
#[test]
fn texts_become_cards() {
    let mut t = Trial::new();
    text(&mut t, [200.0, 200.0], "Einkaufen\nMilch\nBrot");
    text(&mut t, [200.0, 420.0], "Anrufen");
    t.input(Input::Use(Tool::Brush));
    t.drag(&[[500.0, 100.0], [600.0, 100.0]]);
    let before = t.all();
    t.input(Input::All);
    assert!(t.b.look.words);
    t.act(Act::IntoCards);
    assert!(!t.b.look.words && t.b.look.chosen);
    let frames = |t: &mut Trial| {
        let all = t.r.document();
        let cards = all.iter().filter(|d| d.stroke().extra().card.is_some());
        cards.count()
    };
    assert_eq!(frames(&mut t), 2);
    card_with(&mut t, "Einkaufen");
    card_with(&mut t, "Milch\nBrot");
    t.check_file();
    t.input(Input::Undo);
    assert_eq!(t.all(), before);
}

/// `TRIALS` is how many, and `TRIAL_FILE` a drawing to begin with.
#[test]
fn whatever_somebody_does_the_picture_is_right() {
    let first = number("TRIAL_SEED", 1);
    for seed in first..first + number("TRIALS", 3) {
        let mut t = Trial::new();
        if let Ok(f) = std::env::var("TRIAL_FILE") {
            t.open(std::path::Path::new(&f));
        }
        t.said.push(format!("seed {seed}"));
        if seed % 2 == 0 {
            // As if everything was very much, see `settling`.
            t.b.many = 1;
        }
        if std::env::var("SAY").is_ok() {
            println!("seed {seed}");
        }
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let begin = t.all();
        for _ in 0..number("TRIAL_STEPS", 25) {
            let from = t.said.len();
            let old = t.all().len();
            // What is empty goes away when it ends.
            let typing = t.b.look.typing;
            anything(&mut t, &mut d);
            let new = t.all();
            if std::env::var("SAY").is_ok() {
                // With the last number, two versions of the app can be compared.
                let mut sum = std::hash::DefaultHasher::new();
                (&new, format!("{:?}", t.b.doc)).hash(&mut sum);
                println!(
                    "{} zoom {} {:?} {:x}",
                    t.r.depth(),
                    t.b.cam.zoom,
                    &t.said[from..].last(),
                    sum.finish()
                );
            }
            let new = new.len();
            let chosen = t.b.look.tool == Tool::Select;
            let last = t.said.last().map(|s| s.as_str());
            let same =
                !matches!(last, Some("Primary(false)")) || last == Some("IntoCards") || typing;
            assert!(
                !chosen || same || old == new,
                "{old} {new} {:#?}",
                &t.said[from..]
            );
            // Not always at rest before the next thing happens.
            if d.next(3) == 0 {
                t.check();
            }
        }
        t.check();
        let steps = |t: &mut Trial, e: Input| (0..200).for_each(|_| t.input(e));
        steps(&mut t, Input::Redo);
        let end = t.all();
        steps(&mut t, Input::Undo);
        let now = t.all();
        differ(&t, &begin, &now, "undone");
        t.check();
        steps(&mut t, Input::Redo);
        let now = t.all();
        differ(&t, &end, &now, "done again");
        t.check();
        t.check_file();
    }
}

/// Four at one drawing, with all tools and in any order. Nobody's undo takes back what another one did, and what
/// is seen is always the drawing.
#[test]
fn four_at_one_drawing() {
    let first = number("TRIAL_SEED", 1);
    for seed in first..first + number("TRIALS", 3) {
        let mut t = Trial::new();
        if let Ok(f) = std::env::var("TRIAL_FILE") {
            t.open(std::path::Path::new(&f));
        }
        t.said.push(format!("seed {seed}"));
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        t.books = Some(Books::new(&mut t));
        let mut seats = vec![t.b.doc.me];
        for _ in 0..number("TRIAL_STEPS", 25) {
            // What is on its way still belongs to the one before.
            t.settle();
            let who = 1 + d.next(4);
            t.b.settings.me = who;
            t.b.doc.sit_down(who);
            let me = t.b.doc.me;
            if !seats.contains(&me) {
                seats.push(me);
            }
            t.said.push(format!("-- {me}"));
            match d.next(10) {
                0 | 1 => {
                    let who = seats[d.next(seats.len() as u64) as usize];
                    t.take_back(who, d.next(3) > 0);
                }
                2..=5 => something_there(&mut t, &mut d),
                _ => anything(&mut t, &mut d),
            }
            t.all();
            if d.next(3) == 0 || number("TRIAL_ALWAYS", 0) > 0 {
                t.check();
            }
        }
        t.settle();
        for undo in [true, false, true] {
            for _ in 0..60 {
                let who = seats[d.next(seats.len() as u64) as usize];
                t.take_back(who, undo);
            }
            t.all();
            t.check();
            t.check_file();
        }
    }
}

#[test]
fn others_are_seen_where_they_are() {
    let mut t = Trial::new();
    let mia = t.b.sit("Mia", false, 2);
    let scout = t.b.sit("scout", true, 3);
    let place = t.r.place().clone();
    let [x, y] = t.b.cam.center;
    t.b.point(mia, &place, [x + 100.0, y], 500.0);
    t.b.point(scout, &place, [x + 9000.0, y], 500.0);
    t.frame();
    let s = t.b.scene(&t.r);
    let ways: Vec<_> = s.seats.iter().map(|s| s.way.unwrap()).collect();
    assert_eq!(ways, [Way::Here, Way::Right]);
    assert_ne!(s.seats[0].color, s.seats[1].color);
    // The window is 640 points wide.
    assert_eq!((s.tags.len(), s.tags[0].at), (1, [370.0, 200.0]));
    // A pointer that rests goes away, its seat stays, and then the window can rest.
    wait(&mut t, 7.0);
    let s = t.b.scene(&t.r);
    assert_eq!((s.tags.len(), s.seats.len()), (0, 2));
    assert!(!t.b.others.moving() && t.b.others.rests_for().is_none());
    // Far away, tiny, and right here.
    let far = writes(&mut t, scout, [x + 9000.0, y], 30.0);
    writes(&mut t, mia, [x - 200.0, y], 0.001);
    let before = t.b.cam;
    writes(&mut t, mia, [x, y - 100.0], 30.0);
    let s = t.b.scene(&t.r);
    let signs = |s: &crate::board::Scene| {
        let all = s.signs.iter().map(|s| (s.way, s.count));
        all.collect::<Vec<_>>()
    };
    assert_eq!(signs(&s), [(Way::Right, 1), (Way::In, 1)]);
    assert_eq!((s.shines.len(), t.b.cam), (1, before));
    wait(&mut t, 3.0);
    let s = t.b.scene(&t.r);
    assert_eq!((s.shines.len(), s.signs.len()), (0, 2));
    // A press leads there, and then it is not new any more.
    t.act(Act::GoToNew(Way::Right));
    wait(&mut t, 1.0);
    let s = t.b.scene(&t.r);
    assert_eq!(s.shines.len(), 1);
    assert!(signs(&s).iter().all(|s| s.0 != Way::Right), "{:?}", s.signs);
    let left = signs(&s)[0].0;
    t.act(Act::GoToNew(left));
    wait(&mut t, 1.0);
    assert_eq!(t.b.scene(&t.r).signs, []);
    t.check();
    // To somebody from anywhere.
    t.act(Act::GoTo(mia));
    wait(&mut t, 1.0);
    let place = t.r.place().clone();
    let at = place.to(&Place::root()).at(t.b.cam.center);
    assert!(
        (at[0] - x - 100.0).abs() < 1.0 && (at[1] - y).abs() < 1.0,
        "{at:?}"
    );
    // Something new that is gone before anybody has seen it is not counted.
    writes(&mut t, scout, [x + 9000.0, y + 100.0], 30.0);
    assert_eq!(t.b.scene(&t.r).signs.len(), 1);
    t.b.ask(scout, Deed::Undo);
    wait(&mut t, 0.1);
    assert_eq!(t.b.scene(&t.r).signs, []);
    assert!(t.b.find_shown(far[0], &t.r).is_some());
    t.act(Act::HideOthers(true));
    let s = t.b.scene(&t.r);
    assert_eq!((s.count, s.seats.len()), (2, 0));
    t.b.leave(mia);
    assert_eq!(t.b.scene(&t.r).count, 1);
}

#[test]
fn what_others_change_waits_for_the_hand() {
    let mut t = Trial::new();
    t.drag(&[[300.0, 400.0], [500.0, 400.0]]);
    t.drag(&[[300.0, 600.0], [500.0, 600.0]]);
    let mia = t.b.sit("Mia", false, 2);
    let all = |t: &mut Trial| {
        let one = |d: &Drawn| (d.id(), d.stroke().points[0], d.stroke().color);
        t.r.document().iter().map(one).collect::<Vec<_>>()
    };
    let old = all(&mut t);
    let place = t.r.place().clone();
    let red = [250, 0, 0, 255];
    t.input(Input::Use(Tool::Select));
    t.drag(&[
        [280.0, 380.0],
        [520.0, 380.0],
        [520.0, 420.0],
        [280.0, 420.0],
        [280.0, 380.0],
    ]);
    assert_eq!(t.b.chosen(&t.r), [old[0].0]);
    t.input(Input::Move([400.0, 400.0]));
    t.input(Input::Primary(true));
    t.input(Input::Move([400.0, 440.0]));
    for i in 0..2 {
        t.b.ask(mia, Deed::Color(vec![old[i].0], red));
    }
    // The second one waits for the first, because it is about the same.
    t.b.ask(mia, Deed::Shift(vec![old[0].0], [0.0, 10.0], place.clone()));
    wait(&mut t, 3.0);
    let now = all(&mut t);
    assert_eq!((now[0], now[1].2), (old[0], red));
    assert!(t.b.is_waiting() && !t.b.others.moving());
    t.input(Input::Primary(false));
    wait(&mut t, 0.1);
    let now = all(&mut t);
    assert_eq!(now[0].2, red);
    assert!((now[0].1[1] - old[0].1[1] - 50.0).abs() < 0.1, "{now:?}");
    // It is still chosen, and everybody takes back their own.
    assert_eq!(t.b.chosen(&t.r), [old[0].0]);
    t.input(Input::Undo);
    assert_eq!(all(&mut t), now);
    (0..3).for_each(|_| t.b.ask(mia, Deed::Undo));
    wait(&mut t, 0.1);
    t.input(Input::Redo);
    t.input(Input::Undo);
    assert_eq!(all(&mut t), old);
    // A text that is being typed keeps every letter, and layers do not move below it.
    t.b.settings.me = 2;
    t.b.doc.sit_down(2);
    t.act(Act::AddLayer);
    t.b.settings.me = 1;
    t.b.doc.sit_down(1);
    t.act(Act::UseLayer(Id::NONE));
    t.input(Input::Use(Tool::Text));
    t.input(Input::Move([600.0, 200.0]));
    t.input(Input::Primary(true));
    t.input(Input::Primary(false));
    t.act(Act::Type("Hal".into(), 3, 3));
    let letters = t.b.held_ids(&t.r);
    t.b.ask(mia, Deed::Remove(letters.clone()));
    t.b.ask(mia, Deed::Undo);
    wait(&mut t, 0.1);
    t.act(Act::Type("Hallo".into(), 5, 5));
    wait(&mut t, 0.1);
    let now = t.b.held_ids(&t.r);
    assert_eq!(
        (t.b.doc.layers.len(), &now[..letters.len()]),
        (2, &letters[..])
    );
    t.settle();
    wait(&mut t, 0.1);
    assert!(!t.b.is_waiting());
    // The undo took back that she removed the letters.
    assert_eq!(t.b.doc.layers.len(), 2);
    t.input(Input::Use(Tool::Select));
    t.input(Input::All);
    let chosen = t.b.chosen(&t.r);
    t.b.ask(mia, Deed::Undo);
    wait(&mut t, 0.1);
    assert_eq!((t.b.doc.layers.len(), chosen.len()), (1, 2 + now.len()));
    assert_eq!(t.b.chosen(&t.r), chosen);
    t.check();
}

/// In every single frame, and with tiles that take long: the line that one draws or has just drawn is there while others
/// change what is below it, and what has changed never goes back to how it was.
#[test]
fn nothing_flickers_while_others_work() {
    let mut t = Trial::slow();
    let mia = t.b.sit("Mia", false, 2);
    t.b.others.hidden = true;
    let place = t.r.place().clone();
    t.input(Input::Size(3));
    for i in 0..60 {
        let y = 30.0 + f64::from(i) * 12.0;
        t.drag(&[[40.0, y], [1240.0, y + 6.0]]);
    }
    while !t.frame() {}
    let below = t.r.document()[30].id();
    // Nothing covers this one.
    let last = t.r.document()[59].id();
    let paint = |t: &mut Trial, i: u32| {
        let color = [[240, 200, 0, 255], [0, 200, 240, 255]][i as usize % 2];
        t.b.ask(mia, Deed::Color(vec![below], color));
        let at = [t.b.cam.center[0] - 500.0, t.b.cam.center[1]];
        let text = t.b.written(mia, &place, at, 20.0, "Nein!", color);
        t.b.ask(mia, Deed::Add(text));
    };
    let is_green = |t: &mut Trial, p: P, when: &str| {
        let [r, g, b] = at(&t.r.read_pixels().unwrap(), p);
        assert!(g > r + 60 && g > b + 40, "{when}: {:?}", [r, g, b]);
    };
    t.input(Input::Color(3));
    t.input(Input::Size(5));
    t.input(Input::Move([200.0, 100.0]));
    t.input(Input::Primary(true));
    for i in 1..=20 {
        t.input(Input::Move([
            200.0 + f64::from(i) * 40.0,
            100.0 + f64::from(i) * 25.0,
        ]));
    }
    for i in 0..30 {
        if i % 6 == 0 {
            paint(&mut t, i / 6);
        }
        t.frame();
        is_green(&mut t, [600.0, 350.0], "while the pointer rests");
    }
    // Its tile is outdated in the frame in which it is let go, too.
    paint(&mut t, 1);
    t.input(Input::Primary(false));
    for i in 0..90 {
        is_green(&mut t, [600.0, 350.0], "after the line");
        if i % 5 == 0 {
            paint(&mut t, i / 5);
        }
        t.frame();
    }
    // What one changes oneself appears, although others never rest.
    t.input(Input::Use(Tool::Select));
    t.input(Input::All);
    t.input(Input::Color(3));
    let shown = (0..200).any(|i| {
        paint(&mut t, i);
        t.frame();
        let [r, g, _] = at(&t.r.read_pixels().unwrap(), [600.0, 740.0]);
        g > r + 60
    });
    assert!(shown);
    // Behind a picture that waits for all tiles, and that the view has left before.
    t.input(Input::Nudge([0.0, 1.0]));
    t.input(Input::Scroll([1.0, 0.0]));
    t.b.ask(mia, Deed::Color(vec![last], [240, 20, 0, 255]));
    let spot = [1000.0, 740.0];
    let mut seen = false;
    // Without a graphics chip there is less in each frame.
    let most = if cfg!(target_os = "macos") { 200 } else { 2000 };
    let mut after = 0;
    for i in 0..most {
        // Always some tiles are outdated, and that one waits for those in the middle.
        for (by, often) in [([-100.0, 0.0], i % 4 < 2), ([420.0, 330.0], i % 4 == 0)] {
            let at = [0, 1].map(|k| t.b.cam.center[k] + by[k]);
            let text = t.b.written(mia, &place, at, 20.0, "Nein!", [9, 9, 9, 255]);
            if often {
                let ids = text.iter().map(Drawn::id).collect();
                t.b.ask(mia, Deed::Add(text));
                t.b.ask(mia, Deed::Remove(ids));
            }
        }
        t.frame();
        let [r, g, _] = at(&t.r.read_pixels().unwrap(), spot);
        let red = r > g + 100;
        assert!(red || !seen, "{i}: it was seen in its new color before");
        seen |= red;
        after += u32::from(seen);
        if i >= 200 && after > 100 {
            break;
        }
    }
    assert!(seen);
}

/// They bring pictures and order them, although somebody moves one of them and holds another.
#[test]
fn others_bring_pictures_and_order_them() {
    let mut t = Trial::new();
    let (tell, pictures) = std::sync::mpsc::channel();
    for i in 0..7u32 {
        tell.send(crate::crowd::Picture {
            name: format!("Bild {i}"),
            group: ["Berge", "Wasser"][i as usize % 2].into(),
            data: screenshot(300 + i * 40, 260),
        })
        .unwrap();
    }
    drop(tell);
    let mut crowd = Crowd::new(3, 5.0, &mut t.b, &t.r, 3).bring(pictures);
    let mut held = None;
    for i in 0..1500 {
        // Once everything is in order, they begin again after a rest.
        crowd.step((f64::from(i) * 0.008).min(5.5), &mut t.b, &t.r);
        t.frame();
        let images = |t: &mut Trial| -> Vec<Drawn> {
            let mut all = t.r.document();
            all.retain(|d| d.stroke().image().is_some());
            all
        };
        let all = images(&mut t);
        if held.is_none() && all.len() == 5 {
            t.b.select.set(vec![all[0].key], &t.r);
            t.input(Input::Use(Tool::Hand));
            let [x, y, right, bottom] = t.r.bounds(&[all[4].key]).unwrap();
            let c = t.b.cam;
            let at = [(x + right) / 2.0, (y + bottom) / 2.0];
            let at = [0, 1].map(|k| (at[k] - c.center[k]) * c.zoom + t.b.size[k] / 2.0);
            t.input(Input::Move(at));
            t.input(Input::Primary(true));
            t.input(Input::Move([at[0] + 50.0, at[1] + 20.0]));
            assert!(!t.b.held_ids(&t.r).is_empty());
            held = Some((i, all[4].id()));
        }
        if held.is_some_and(|h| h.0 == i - 900) {
            t.input(Input::Primary(false));
        }
    }
    let all = t.r.document();
    // What was moved by hand stays that much beside its place.
    let moved = held.unwrap().1;
    let boxes: Vec<[f64; 4]> = all
        .iter()
        .filter(|d| d.stroke().image().is_some() && d.id() != moved)
        .map(|d| t.r.bounds(&[d.key]).unwrap())
        .collect();
    assert_eq!(boxes.len(), 6);
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[..i] {
            let apart = a[0] >= b[2] || b[0] >= a[2] || a[1] >= b[3] || b[1] >= a[3];
            assert!(apart, "{a:?} {b:?}");
        }
    }
    let rows: HashSet<i64> = boxes.iter().map(|b| b[1].round() as i64).collect();
    assert_eq!(rows.len(), 2, "{boxes:?}");
    wait(&mut t, 3.0);
    save(&mut t, "pictures");
    t.check();
    let before = t.all();
    for i in 0..1200 {
        crowd.step(8.0 + f64::from(i) * 0.008, &mut t.b, &t.r);
        t.frame();
    }
    assert_ne!(t.all(), before);
}

/// The same with a box that is erased, and once more after an undo.
#[test]
fn an_arrow_goes_with_an_erased_box() {
    let mut t = Trial::new();
    outline(&mut t, &boxed([200.0, 200.0], [160.0, 100.0]));
    outline(&mut t, &boxed([700.0, 200.0], [160.0, 100.0]));
    t.input(Input::Use(Tool::Arrow));
    t.drag(&[[280.0, 250.0], [780.0, 250.0]]);
    wait(&mut t, 0.5);
    let all = t.all();
    assert_eq!(all.len(), 3);
    t.input(Input::Use(Tool::Eraser));
    t.drag(&[[780.0, 340.0], [780.0, 280.0]]);
    assert_eq!(t.all().len(), 1);
    t.check();
    t.input(Input::Undo);
    assert_eq!(t.all(), all);
    t.input(Input::Redo);
    assert_eq!(t.all().len(), 1);
    t.check();
}

/// Whoever makes a group or takes one apart takes nothing away.
#[test]
fn an_arrow_stays_when_a_group_changes() {
    let mut t = Trial::new();
    outline(&mut t, &boxed([200.0, 200.0], [160.0, 100.0]));
    outline(&mut t, &boxed([700.0, 200.0], [160.0, 100.0]));
    t.input(Input::Use(Tool::Arrow));
    t.drag(&[[280.0, 250.0], [780.0, 250.0]]);
    wait(&mut t, 0.5);
    for on in [true, false] {
        t.input(Input::Use(Tool::Select));
        t.tap([700.0, 220.0]);
        assert!(t.b.look.chosen);
        t.input(Input::Group(on));
        assert_eq!(t.all().len(), 3, "group: {on}");
        t.input(Input::Leave);
    }
    t.check();
}

/// She moves a box, he bends the arrow that points at it, and she takes her move back.
#[test]
fn an_arrow_finds_its_box_again_after_an_undo() {
    let mut t = Trial::new();
    let mia = t.b.sit("Mia", false, 2);
    outline(&mut t, &boxed([700.0, 300.0], [200.0, 120.0]));
    t.input(Input::Use(Tool::Arrow));
    t.drag(&[[300.0, 360.0], [800.0, 360.0]]);
    wait(&mut t, 0.5);
    let find = |t: &mut Trial, arrow: bool| {
        let all = t.r.document();
        let is = |d: &&Drawn| d.stroke().extra().arrow.is_some() == arrow;
        all.iter().find(is).unwrap().clone()
    };
    let tip = |t: &mut Trial| find(t, true).stroke().points[1];
    let (old, id) = (tip(&mut t), find(&mut t, false).id());
    let place = t.r.place().clone();
    t.b.ask(mia, Deed::Shift(vec![id], [0.0, 200.0], place));
    wait(&mut t, 0.1);
    let moved = tip(&mut t);
    assert!(moved[1] > old[1] + 50.0, "{old:?} {moved:?}");
    // The other end goes somewhere else.
    t.input(Input::Use(Tool::Hand));
    t.drag(&[[300.0, 360.0], [300.0, 500.0]]);
    wait(&mut t, 0.6);
    t.b.ask(mia, Deed::Undo);
    wait(&mut t, 0.1);
    let end = tip(&mut t);
    let key = find(&mut t, false).key;
    let b = t.r.bounds(&[key]).unwrap();
    assert!(f64::from(end[1]) < b[3] + 20.0, "{end:?} {b:?}");
    t.check();
}

/// While one draws, drags, types, bends or erases, others change the same place. Nothing that is in the hand changes
/// by that, the picture is always right, and everybody takes back only what they did.
#[test]
fn nothing_falls_out_of_the_hand() {
    let first = number("TRIAL_SEED", 1);
    let mut came = [0; 3];
    for seed in first..first + number("TRIALS", 3) {
        let mut t = Trial::new();
        if let Ok(f) = std::env::var("TRIAL_FILE") {
            t.open(std::path::Path::new(&f));
        }
        t.said.push(format!("seed {seed}"));
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        t.books = Some(Books::new(&mut t));
        t.guests = Some(Guests::new(&mut t, seed + 7));
        // What shines takes its time, and with it every check.
        t.b.others.hidden = seed % 4 != 0;
        for _ in 0..number("TRIAL_STEPS", 25) {
            if d.next(4) == 0 {
                something_there(&mut t, &mut d);
            } else {
                anything(&mut t, &mut d);
            }
            if d.next(3) == 0 || number("TRIAL_ALWAYS", 0) > 0 {
                // At rest, and nobody comes in between, except for what waits already.
                t.calm();
                if !t.b.is_waiting() {
                    let guests = t.guests.take();
                    t.all();
                    t.check();
                    t.guests = guests;
                }
            }
        }
        // What had to wait comes now.
        t.settle();
        t.calm();
        assert!(!t.b.is_waiting());
        let guests = t.guests.take().unwrap();
        t.all();
        t.check();
        t.check_file();
        came = [0, 1, 2].map(|i| came[i] + guests.came[i]);
    }
    println!(
        "{} changes, {} in a press or a text, {} waited",
        came[0], came[1], came[2]
    );
    assert!(came.iter().all(|n| *n > 0), "{came:?}");
}

/// As it was seen last, next to the file.
#[test]
#[ignore = "draws files: TRIAL_FILE, with | between several"]
fn how_it_looks() {
    for f in std::env::var("TRIAL_FILE").unwrap().split('|') {
        let mut t = Trial::large();
        t.open(std::path::Path::new(f));
        let px = t.picture();
        let [w, h] = size_of(&t);
        std::fs::write(format!("{f}.png"), crate::photo::encode(&px, w, h).unwrap()).unwrap();
    }
}

#[test]
#[ignore = "shows what a file holds: TRIAL_FILE"]
fn what_is_in_it() {
    let d = crate::file::read(std::path::Path::new(&std::env::var("TRIAL_FILE").unwrap())).unwrap();
    println!(
        "{:?} zoom {} center {:?} at {:?}",
        d.doc, d.cam.zoom, d.cam.center, d.at
    );
    for (place, s) in &d.strokes {
        let e = s.extra();
        if let Some(c) = &e.card {
            println!("card {} group {} {c:?} {:?}", s.id, e.group, s.points);
        }
        if e.image.is_some() || e.text.is_some() || e.layer.is_some() || e.locked {
            let i = s.image().map(|i| (i.data.width, i.data.height, i.uv));
            println!(
                "{place:?} {:?} w {} img {i:?} text {:?} layer {} group {} locked {}",
                &s.points[..s.points.len().min(4)],
                s.width,
                e.text.as_ref().map(|t| &t.content),
                e.layer,
                e.group,
                e.locked
            );
        }
    }
    println!("{} strokes", d.strokes.len());
}

#[test]
#[ignore = "TRIAL_FILE"]
fn pressures() {
    let d = crate::file::read(std::path::Path::new(&std::env::var("TRIAL_FILE").unwrap())).unwrap();
    for (_, s) in d.strokes.iter().filter(|s| !s.1.pressure.is_empty()) {
        let p = &s.pressure;
        let (a, b) = p
            .iter()
            .fold((9f32, 0f32), |m, v| (m.0.min(*v), m.1.max(*v)));
        println!(
            "{} points, thickness {a:.2} to {b:.2}, first {:?}",
            p.len(),
            &p[..p.len().min(8)]
        );
    }
}

#[test]
#[ignore = "TRIAL_FILE, prints times"]
fn how_long() {
    let mut t = Trial::new();
    // Like the window's.
    t.open(std::path::Path::new(&std::env::var("TRIAL_FILE").unwrap()));
    let until = |t: &mut Trial, what: &str, first: Duration| {
        let (from, mut longest) = (Instant::now(), first);
        let mut n = 0;
        loop {
            let one = Instant::now();
            n += 1;
            if t.frame() {
                break;
            }
            longest = longest.max(one.elapsed());
            std::thread::sleep(Duration::from_millis(8).saturating_sub(one.elapsed()));
        }
        let all = (first + from.elapsed()).as_secs_f64() * 1e3;
        println!(
            "{what:28} {all:7.1} ms, {n:4} frames, longest {:6.1} ms",
            longest.as_secs_f64() * 1e3
        );
    };
    until(&mut t, "opened", Duration::ZERO);
    let go = |t: &mut Trial, v| t.b.handle(t.now, Input::Go(v), &mut t.r).unwrap();
    go(&mut t, View::All);
    until(&mut t, "everything", Duration::ZERO);
    let act = |t: &mut Trial, what: &str, a: Act| {
        let from = Instant::now();
        t.b.act(a, &mut t.r).unwrap();
        until(t, what, from.elapsed());
    };
    let first = t.b.doc.layers[0].id;
    for _ in 0..2 {
        act(&mut t, "add a layer", Act::AddLayer);
        act(&mut t, "hide the first", Act::ShowLayer(first, false));
        act(&mut t, "show the first", Act::ShowLayer(first, true));
        act(&mut t, "move it up", Act::MoveLayer(first, true));
        act(&mut t, "move it down", Act::MoveLayer(first, false));
    }
    let second = t.b.doc.active;
    act(
        &mut t,
        "image on the second",
        Act::Image(screenshot(1500, 900), false),
    );
    act(&mut t, "hide the second", Act::ShowLayer(second, false));
    act(&mut t, "show the second", Act::ShowLayer(second, true));
}

/// Only what the board does, without the frames.
#[test]
#[ignore = "TRIAL_FILE, prints times"]
fn how_long_changes_take() {
    let mut t = Trial::new();
    t.open(std::path::Path::new(&std::env::var("TRIAL_FILE").unwrap()));
    t.b.handle(t.now, Input::Go(View::All), &mut t.r).unwrap();
    while !t.frame() {}
    let mut times: Vec<(&str, Vec<f64>)> = Vec::new();
    for round in 0..9 {
        let mut one = |t: &mut Trial, what: &'static str, e: Input| {
            let from = Instant::now();
            t.b.handle(t.now, e, &mut t.r).unwrap();
            let time = from.elapsed().as_secs_f64() * 1e3;
            t.frame();
            match times.iter_mut().find(|v| v.0 == what) {
                Some(v) => v.1.push(time),
                None => times.push((what, vec![time])),
            }
        };
        one(&mut t, "choose all", Input::All);
        for (what, back, again, e) in [
            (
                "color",
                "color, undo",
                "color, redo",
                Input::Color(round % 5),
            ),
            ("move", "move, undo", "move, redo", Input::Nudge([9.0, 5.0])),
            ("group", "group, undo", "group, redo", Input::Group(true)),
            ("delete", "delete, undo", "delete, redo", Input::Delete),
        ] {
            one(&mut t, what, e);
            one(&mut t, back, Input::Undo);
            one(&mut t, again, Input::Redo);
            t.input(Input::Undo);
        }
        t.input(Input::Use(Tool::Brush));
        t.input(Input::Move([300.0, 300.0]));
        t.input(Input::Primary(true));
        (0..60).for_each(|k| t.input(Input::Move([300.0 + f64::from(k) * 9.0, 400.0])));
        one(&mut t, "a stroke", Input::Primary(false));
        one(&mut t, "a stroke, undo", Input::Undo);
    }
    for (what, mut v) in times {
        v.sort_by(f64::total_cmp);
        println!(
            "{what:16} {:9.3} ms, at most {:9.3}",
            v[v.len() / 2],
            v[v.len() - 1]
        );
    }
}

/// From deep inside of a stroke, nothing below it can be seen. When it goes, that is there again.
#[test]
fn what_was_covered_is_there_when_its_cover_goes() {
    for step in 0..5 {
        let mut t = Trial::new();
        let line = [[300.0, 400.0], [900.0, 400.0]];
        t.input(Input::Color(1));
        t.drag(&line);
        t.act(Act::AddLayer);
        t.input(Input::Color(3));
        t.drag(&line);
        t.input(Input::Move([600.0, 400.0]));
        // Over two depths.
        (0..160).for_each(|_| t.input(Input::Wheel(1.0)));
        t.check();
        assert!(t.r.depth() >= 2);
        let above = t.picture();
        let layer = t.b.doc.active;
        match step {
            0 => t.act(Act::ShowLayer(layer, false)),
            1 => t.input(Input::Undo),
            2 => t.act(Act::MoveLayer(layer, false)),
            3 => t.act(Act::RemoveLayer(layer)),
            _ => {
                t.input(Input::Use(Tool::Select));
                t.input(Input::All);
                t.input(Input::Delete);
            }
        }
        t.check();
        assert_ne!(t.picture(), above, "{step}");
        // Above it, too, and when it comes back.
        t.input(Input::Go(View::All));
        t.check();
        (0..4).for_each(|_| t.input(Input::Undo));
        (0..4).for_each(|_| t.input(Input::Redo));
        t.act(Act::ShowLayer(layer, true));
        t.input(Input::Move([600.0, 400.0]));
        (0..160).for_each(|_| t.input(Input::Wheel(1.0)));
        t.check();
    }
}

/// From the input to the end of the work of the GPU, without a window.
#[test]
#[ignore = "TRIAL_FILE, prints times"]
fn how_long_frames_take() {
    let mut t = Trial::new();
    t.open(std::path::Path::new(&std::env::var("TRIAL_FILE").unwrap()));
    t.b.handle(t.now, Input::Go(View::Full), &mut t.r).unwrap();
    while !t.frame() {}
    let one = |t: &mut Trial, e: Input| {
        let from = Instant::now();
        t.b.handle(t.now, e, &mut t.r).unwrap();
        t.frame();
        let time = from.elapsed();
        std::thread::sleep(Duration::from_micros(8333).saturating_sub(time));
        time.as_secs_f64() * 1e3
    };
    let say = |what: &str, mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        let at = |q: f64| v[(q * (v.len() - 1) as f64) as usize];
        println!("{what:8} p50 {:6.2} ms, p99 {:6.2} ms", at(0.5), at(0.99));
    };
    let zoom = |k: i32| Input::Wheel(if k / 60 % 2 == 0 { 0.25 } else { -0.25 });
    say("zoom", (0..480).map(|k| one(&mut t, zoom(k))).collect());
    let pan = |k: i32| Input::Scroll([if k / 120 % 2 == 0 { 6.0 } else { -6.0 }, 1.0]);
    say("pan", (0..480).map(|k| one(&mut t, pan(k))).collect());
    let mut draw = Vec::new();
    for k in 0..12 {
        let y = 100.0 + f64::from(k) * 40.0;
        t.input(Input::Move([200.0, y]));
        draw.push(one(&mut t, Input::Primary(true)));
        for i in 0..38 {
            let at = f64::from(i);
            draw.push(one(
                &mut t,
                Input::Move([200.0 + at * 20.0, y + (at * 0.7).sin() * 30.0]),
            ));
        }
        draw.push(one(&mut t, Input::Primary(false)));
    }
    say("draw", draw);
}

/// Three others who each make ten changes per second in a view of 20,000 strokes, and nobody but you. From the input
/// to the end of the work of the GPU, without a window, but as large as one.
#[test]
#[ignore = "prints times"]
fn how_long_with_others() {
    use bench_core::{WORLD_H, WORLD_W, workload};
    let rounds = number("TRIALS", 3);
    let mut all: HashMap<(&str, bool), [Vec<f64>; 3]> = HashMap::new();
    for round in 0..rounds * 2 {
        let others = round % 2 == 1;
        let mut t = Trial::new();
        t.r.resize(2560, 1600);
        t.b.size = [2560.0, 1600.0];
        let mut strokes = workload::generate(number("STROKES", 20_000) as usize, 42, false);
        for (n, s) in (1..).zip(&mut strokes) {
            s.id = Id { who: 0, n };
        }
        t.r.load(&strokes);
        let mut doc = crate::doc::Doc::default();
        doc.people[0].count = strokes.len() as u32;
        let home = Camera {
            center: [WORLD_W / 2.0, WORLD_H / 2.0],
            zoom: 1.0,
        };
        t.b.reset(home, doc, &mut t.r);
        while !t.frame() {}
        let count = if others { 3 } else { 0 };
        let mut crowd = Crowd::new(count, 10.0, &mut t.b, &t.r, round + 1);
        let from = Instant::now();
        let mut one = |t: &mut Trial, what: &'static str, e: Option<Input>| {
            let start = Instant::now();
            t.now = start;
            t.b.clock(start);
            if let Some(e) = e {
                t.b.handle(start, e, &mut t.r).unwrap();
            }
            crowd.step(from.elapsed().as_secs_f64(), &mut t.b, &t.r);
            t.b.tick(start, &mut t.r);
            t.b.let_others(&mut t.r);
            t.b.travel(&mut t.r);
            t.b.show_live(&mut t.r).unwrap();
            t.b.scene(&t.r);
            t.r.frame(t.b.cam).unwrap();
            let cpu = start.elapsed();
            t.r.finish();
            let whole = start.elapsed();
            let times = all.entry((what, others)).or_default();
            for (v, d) in times.iter_mut().zip([cpu, whole - cpu, whole]) {
                v.push(d.as_secs_f64() * 1e3);
            }
            std::thread::sleep(Duration::from_micros(8333).saturating_sub(whole));
        };
        (0..240).for_each(|_| one(&mut t, "rest", None));
        for k in 0..16 {
            let y = 300.0 + f64::from(k) * 60.0;
            one(&mut t, "draw", Some(Input::Move([500.0, y])));
            one(&mut t, "draw", Some(Input::Primary(true)));
            for i in 0..36 {
                let x = 500.0 + f64::from(i) * 40.0;
                let at = [x, y + (f64::from(i) * 0.7).sin() * 60.0];
                one(&mut t, "draw", Some(Input::Move(at)));
            }
            one(&mut t, "draw", Some(Input::Primary(false)));
        }
        let pan = |k: i32| Input::Scroll([if k / 120 % 2 == 0 { 6.0 } else { -6.0 }, 1.0]);
        (0..360).for_each(|k| one(&mut t, "pan", Some(pan(k))));
        println!(
            "others: {others}, {} strokes at the end",
            t.r.document().len()
        );
    }
    for what in ["rest", "draw", "pan"] {
        for others in [false, true] {
            let Some(times) = all.get_mut(&(what, others)) else {
                continue;
            };
            let mut line = format!("{what:5} others {others:5}");
            for (name, v) in ["CPU", "GPU", "both"].iter().zip(times.iter_mut()) {
                v.sort_by(f64::total_cmp);
                let at = |q: f64| v[(q * (v.len() - 1) as f64) as usize];
                let (a, b, c) = (at(0.5), at(0.99), at(1.0));
                line += &format!("  {name} p50 {a:5.2} p99 {b:5.2} most {c:5.2}");
            }
            let late = times[2].iter().filter(|v| **v > 8.33).count();
            line += &format!("  too long {late} of {}", times[2].len());
            println!("{line}");
        }
    }
}

/// Everything looks the same wherever it is drawn.
#[test]
fn far_out_lines_are_as_fine_as_in_the_middle() {
    let mut first: Option<Vec<[f64; 2]>> = None;
    for screens in [0.0, 30.0, 60.0, 90.0, 5e3, 1e6, 1e12] {
        let mut t = Trial::new();
        t.b.cam.center[0] += screens * 1280.0;
        t.frame();
        let way: Vec<P> = (0..40)
            .map(|i| {
                let a = f64::from(i) / 12.0;
                [640.0 + 250.0 * a.cos(), 400.0 + 200.0 * (a * 1.3).sin()]
            })
            .collect();
        t.drag(&way);
        t.check();
        let all = t.r.document();
        let c = t.b.cam;
        let map = all[0].place.to(t.r.place());
        let points = all[0].stroke().points.iter();
        let points: Vec<P> = points
            .map(|p| {
                let p = map.at(p.map(f64::from));
                [0, 1].map(|i| (p[i] - c.center[i]) * c.zoom)
            })
            .collect();
        let first = first.get_or_insert_with(|| points.clone());
        assert_eq!(first.len(), points.len(), "{screens} screens away");
        for (a, b) in first.iter().zip(&points) {
            let off = (a[0] - b[0]).hypot(a[1] - b[1]);
            assert!(off < 0.02, "{off} px, {screens} screens away");
        }
        // Moved back over the border between two worlds, and undone.
        let old = t.all();
        t.input(Input::Use(Tool::Select));
        t.tap(way[20]);
        assert!(t.b.look.chosen);
        t.input(Input::Scroll([400.0, 0.0]));
        t.drag(&[
            [way[20][0] + 800.0, way[20][1]],
            [way[20][0] + 300.0, way[20][1] + 80.0],
        ]);
        t.check();
        t.input(Input::Undo);
        t.check();
        assert_eq!(t.all(), old);
    }
}

#[test]
fn images_that_nobody_can_bring_back_are_freed() {
    let mut t = Trial::new();
    let mut made = Vec::new();
    for i in 0..6 {
        let data = screenshot(200 + i, 100);
        made.push(Arc::downgrade(&data));
        t.act(Act::Image(data, false));
        // From another depth, which has a copy of it.
        t.act(Act::AddMark);
        (0..80).for_each(|_| t.input(Input::Wheel(1.0)));
        t.check();
        t.act(Act::GoToMark(0));
        t.check();
        // The place, and the image.
        t.input(Input::Undo);
        t.input(Input::Undo);
        t.check();
    }
    // The last one can come back.
    t.input(Input::Redo);
    t.check();
    assert_eq!(t.r.document().len(), 1);
    let alive: Vec<bool> = made.iter().map(|d| d.strong_count() > 0).collect();
    assert_eq!(alive, [false, false, false, false, false, true]);
}

/// Whatever is in a file: it is refused, or it can be shown, moved and saved again.
#[test]
fn damaged_drawings_do_no_harm() {
    let mut t = Trial::new();
    t.drag(&[[100.0, 100.0], [300.0, 150.0], [200.0, 300.0]]);
    t.act(Act::Image(screenshot(60, 40), false));
    text(&mut t, [300.0, 150.0], "Hallo Welt");
    text(&mut t, [700.0, 350.0], "Ein Text, der um sich selbst geht");
    t.input(Input::Use(Tool::Select));
    t.tap([705.0, 350.0]);
    t.act(Act::Bend(TextShape::Spiral));
    (0..90).for_each(|_| t.input(Input::Wheel(1.0)));
    t.input(Input::UsePressure(true));
    t.drag(&[[100.0, 100.0], [300.0, 150.0], [200.0, 300.0]]);
    let picture = t.b.rest().picture(&mut t.r);
    let good = crate::file::encode(&picture.strokes, &picture.at, picture.cam, &picture.doc);
    assert!(crate::file::decode(&good).is_ok());
    let mut d = Dice(number("TRIAL_SEED", 7).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let (mut read, mut shown) = (0, 0);
    for round in 0..number("TRIALS", 300) {
        let bad = crate::file::damaged(&good, |n| d.next(n));
        let Ok(doc) = crate::file::decode(&bad) else {
            continue;
        };
        read += 1;
        if round % 3 > 0 && read > 40 {
            continue;
        }
        shown += 1;
        let mut t = Trial::new();
        let ranks = doc.doc.clone();
        let rank = |s: &bench_core::Stroke| ranks.rank(s.extra().layer);
        t.r.open_layers(doc.strokes, &doc.at, rank).unwrap();
        t.b.reset(doc.cam, doc.doc, &mut t.r);
        t.picture();
        t.input(Input::Go(View::All));
        t.input(Input::All);
        t.input(Input::Move([600.0, 400.0]));
        t.drag(&[[600.0, 400.0], [700.0, 420.0]]);
        t.picture();
        t.act(Act::Bend(
            [TextShape::Arc, TextShape::Spiral][d.next(2) as usize],
        ));
        t.input(Input::Go(View::Full));
        t.picture();
        let p = t.b.rest().picture(&mut t.r);
        crate::file::encode(&p.strokes, &p.at, p.cam, &p.doc);
    }
    assert!(read > 5 && shown > 3, "{read} {shown}");
}

/// A curve that is held where it is thousands of times larger than the window.
#[test]
fn the_hand_holds_a_curve_from_very_near() {
    for wheels in [0, 20, 60, 180] {
        let mut t = Trial::new();
        t.b.filter = Filter::Line;
        t.drag(&[
            [100.0, 100.0],
            [400.0, 300.0],
            [640.0, 400.0],
            [900.0, 350.0],
            [1200.0, 700.0],
        ]);
        let line = t.r.document()[0].stroke().clone();
        t.input(Input::Leave);
        t.input(Input::Use(Tool::Hand));
        // Onto a point of the line, and in at it.
        let p = line.points[line.points.len() / 2].map(f64::from);
        let cam = t.b.cam;
        let at = [0, 1].map(|i| (p[i] - cam.center[i]) * cam.zoom + f64::from(SIZE[i]) / 2.0);
        t.input(Input::Move(at));
        (0..wheels).for_each(|_| t.input(Input::Wheel(1.0)));
        t.input(Input::Move(at));
        t.input(Input::Primary(true));
        for i in 1..12 {
            t.input(Input::Move([
                at[0] + 4.0 * f64::from(i),
                at[1] - 9.0 * f64::from(i),
            ]));
            t.frame();
        }
        let held = t.r.read_pixels().unwrap();
        t.input(Input::Primary(false));
        let done = t.picture();
        assert_ne!(
            *t.r.document()[0].stroke(),
            line,
            "{wheels}: nothing was held"
        );
        let pairs = held.chunks_exact(4).zip(done.chunks_exact(4));
        let far = |(a, b): &(&[u8], &[u8])| (0..3).any(|i| a[i].abs_diff(b[i]) > 90);
        let off = pairs.filter(far).count();
        assert!(off < 1500, "{wheels}: {off} pixels differ");
        t.check();
    }
}

/// The name of the app is on paper only until somebody does something there.
#[test]
fn empty_paper_is_untouched_until_something_is_done() {
    let fresh = || {
        let mut t = Trial::new();
        t.r.load(&[]);
        t.b.reset(t.b.cam, Default::default(), &mut t.r);
        assert!(t.b.untouched());
        t
    };
    let mut t = fresh();
    // Choosing how to begin is not a beginning.
    t.input(Input::Move([300.0, 300.0]));
    t.input(Input::Color(2));
    t.act(Act::Dark(true));
    assert!(t.b.untouched());
    t.input(Input::Primary(true));
    assert!(!t.b.untouched());
    t.input(Input::Primary(false));
    t.input(Input::Undo);
    t.picture();
    assert!(!t.b.untouched(), "it does not come back");
    let mut t = fresh();
    t.input(Input::Pinch(0.2));
    t.frame();
    assert!(!t.b.untouched());
    // A drawing is not empty.
    t.input(Input::Use(Tool::Brush));
    t.drag(&[[200.0, 300.0], [600.0, 300.0]]);
    t.picture();
    t.b.reset(t.b.cam, Default::default(), &mut t.r);
    assert!(!t.b.untouched());
}

/// The hand bends an arrow in its middle. It stays bent when its box is moved, in the file, and after an undo.
#[test]
fn an_arrow_is_bent_and_stays_bent() {
    let mut t = Trial::new();
    outline(&mut t, &boxed([150.0, 300.0], [100.0, 80.0]));
    outline(&mut t, &boxed([650.0, 300.0], [100.0, 80.0]));
    t.input(Input::Use(Tool::Arrow));
    t.drag(&[[200.0, 340.0], [700.0, 340.0]]);
    wait(&mut t, 0.5);
    let arrow = |t: &mut Trial| {
        let all = t.r.document();
        let is = |d: &&Drawn| d.stroke().extra().arrow.is_some();
        all.iter().find(is).unwrap().clone()
    };
    let straight = arrow(&mut t);
    let world = |t: &mut Trial| {
        let d = arrow(t);
        let map = d.place.to(t.r.place());
        let line = crate::shapes::shaft(d.stroke());
        let line: Vec<P> = line.iter().map(|p| map.at(*p)).collect();
        let (cam, size) = (t.b.cam, t.b.size);
        let px = |p: &P| [0, 1].map(|i| (p[i] - cam.center[i]) * cam.zoom + size[i] / 2.0);
        line.iter().map(px).collect::<Vec<P>>()
    };
    let near = |line: &[P], p: P| {
        let far = line.iter().map(|q| (q[0] - p[0]).hypot(q[1] - p[1]));
        far.fold(f64::MAX, f64::min)
    };
    t.input(Input::Use(Tool::Hand));
    t.input(Input::Move([450.0, 340.0]));
    t.input(Input::Primary(true));
    for k in 1..=12 {
        t.input(Input::Move([450.0, 340.0 - f64::from(k) * 12.0]));
        t.frame();
    }
    // One sees it already while it is held.
    let px = now(&mut t, "bent-0");
    let dark = (186..206).any(|y| at(&px, [450.0, f64::from(y)])[0] < 128);
    assert!(dark);
    t.input(Input::Primary(false));
    wait(&mut t, 0.6);
    let line = world(&mut t);
    assert!(near(&line, [450.0, 196.0]) < 12.0, "{line:?}");
    let link = arrow(&mut t).stroke().extra().arrow;
    assert_eq!(link, straight.stroke().extra().arrow);
    t.check();
    t.check_file();
    // Its box goes down, the bend comes along.
    let bent = crate::shapes::Bend::of(arrow(&mut t).stroke());
    t.input(Input::Use(Tool::Select));
    t.tap([750.0, 340.0]);
    t.drag(&[[700.0, 340.0], [700.0, 500.0]]);
    wait(&mut t, 0.5);
    let now_bent = crate::shapes::Bend::of(arrow(&mut t).stroke());
    assert!(now_bent.is_like(&bent), "{now_bent:?} {bent:?}");
    let line = world(&mut t);
    assert!(line[24][1] > 400.0, "{line:?}");
    t.check();
    t.input(Input::Undo);
    t.input(Input::Undo);
    wait(&mut t, 0.3);
    assert_eq!(arrow(&mut t).stroke(), straight.stroke());
    // The word of an agent beside its arrow comes along with the middle, and pulled back it is straight.
    t.input(Input::Redo);
    wait(&mut t, 0.3);
    t.input(Input::Use(Tool::Hand));
    let middle = world(&mut t)[12];
    t.drag(&[middle, [middle[0], 341.0]]);
    wait(&mut t, 0.6);
    let handles = arrow(&mut t).stroke().handles.clone();
    assert!(handles.iter().flatten().all(|v| *v == 0.0), "{handles:?}");
    t.check();
}

/// The hand moves an arrow after a box: only that arrow is on its way.
#[test]
fn an_arrow_in_the_hand_brings_no_other_one() {
    let mut t = Trial::new();
    outline(&mut t, &boxed([200.0, 200.0], [160.0, 100.0]));
    outline(&mut t, &boxed([700.0, 200.0], [160.0, 100.0]));
    t.input(Input::Use(Tool::Arrow));
    t.drag(&[[280.0, 250.0], [780.0, 250.0]]);
    t.drag(&[[300.0, 600.0], [800.0, 600.0]]);
    t.picture();
    t.input(Input::Use(Tool::Hand));
    // A box, whose arrow comes along.
    t.drag(&[[780.0, 250.0], [780.0, 280.0]]);
    t.picture();
    let dark = |px: &[u8], x: f64, y: [u32; 2]| -> Vec<u32> {
        let dark = |y: &u32| at(px, [x, f64::from(*y)])[0] < 128;
        (y[0]..y[1]).filter(dark).collect()
    };
    let px = now(&mut t, "arrow-0");
    let before = [420.0, 530.0, 640.0].map(|x| dark(&px, x, [150, 500]));
    assert!(before.iter().all(|b| !b.is_empty()));
    // With shift it is moved as it is.
    t.input(Input::Also(crate::input::Also::Add));
    t.input(Input::Move([550.0, 600.0]));
    t.input(Input::Primary(true));
    (1..=10).for_each(|k| t.input(Input::Move([550.0, 600.0 + f64::from(k) * 12.0])));
    for _ in 0..100 {
        t.frame();
    }
    let px = now(&mut t, "arrow-1");
    assert_eq!(
        [420.0, 530.0, 640.0].map(|x| dark(&px, x, [150, 500])),
        before
    );
    let own = dark(&px, 530.0, [500, 800]).len();
    assert!((1..20).contains(&own), "{own}");
    t.input(Input::Primary(false));
    t.check();
}

/// Let go, but still on its way: whoever leaves the app now does not lose it.
#[test]
fn what_is_on_its_way_can_be_saved() {
    let mut t = Trial::new();
    assert!(!t.b.rest().landed());
    outline(&mut t, &boxed([200.0, 200.0], [160.0, 100.0]));
    assert!(t.r.document().is_empty() && t.b.rest().landed());
    assert_eq!(t.b.rest().picture(&mut t.r).strokes.len(), 1);
    t.picture();
    assert!(!t.b.rest().landed());
    assert_eq!(t.r.document().len(), 1);
}

/// A line that is far larger than what is seen does not blink when it is let go.
#[test]
fn a_line_from_above_stays_when_it_is_let_go() {
    let mut t = Trial::slow();
    let y = |x: f64| 300.0 + (x / 200.0).sin() * 60.0;
    let way: Vec<P> = (0..20)
        .map(|i| f64::from(i) * 60.0 + 60.0)
        .map(|x| [x, y(x)])
        .collect();
    // Just before the next world begins, so that the line is not much wider in there.
    t.input(Input::Move([640.0, 400.0]));
    (0..54).for_each(|_| t.input(Input::Wheel(1.0)));
    t.drag(&way);
    // Something lies on it, so it cannot just be drawn onto what is there.
    t.drag(&[[60.0, 100.0], [1200.0, 110.0]]);
    t.input(Input::Use(Tool::Hand));
    let line = t.r.document()[0].stroke().clone();
    let p = line.points[line.points.len() / 2].map(f64::from);
    let cam = t.b.cam;
    let on = [0, 1].map(|i| (p[i] - cam.center[i]) * cam.zoom + f64::from(SIZE[i]) / 2.0);
    t.input(Input::Move(on));
    // Only so far that it is one from above. Its edge can still be seen.
    let mut wheels = 0;
    while t.r.document()[0].place.to(t.r.place()).scale <= 1.0 {
        t.input(Input::Wheel(1.0));
        wheels += 1;
        assert!(wheels < 200);
    }
    t.picture();
    t.input(Input::Move(on));
    t.input(Input::Primary(true));
    (1..=10).for_each(|k| t.input(Input::Move([on[0], on[1] + 6.0 * f64::from(k)])));
    let ink = |t: &mut Trial, name: &str| {
        let px = now(t, name);
        px.chunks_exact(4).filter(|p| p[0] < 128).count()
    };
    for _ in 0..100 {
        t.frame();
    }
    let held = ink(&mut t, "above-held");
    let all = (SIZE[0] * SIZE[1]) as usize;
    assert!(held > 1000 && held < all * 9 / 10, "{held} after {wheels}");
    t.input(Input::Primary(false));
    for k in 0..60 {
        let there = ink(&mut t, &format!("above-{k}"));
        assert!(there * 2 > held, "{k}: {there} of {held}");
        t.frame();
    }
    t.check();
}

/// The old picture stays until the new one is there, also if nothing happened for a long time.
#[test]
fn a_change_after_a_rest_is_soft_as_well() {
    let mut t = Trial::slow();
    outline(&mut t, &boxed([200.0, 200.0], [160.0, 100.0]));
    t.picture();
    t.now += Duration::from_secs(20);
    t.act(Act::Dark(true));
    let mut waited = 0;
    while t.b.look.dusk == 0.0 {
        t.frame();
        waited += 1;
        assert!(waited < 60);
    }
    // Not before everything is there that comes.
    assert_eq!(t.r.fading(), Some(true));
    assert!(waited > 1, "{waited}");
    t.check();
}

#[test]
fn the_pipette_takes_what_is_under_it() {
    let mut t = Trial::new();
    outline(&mut t, &boxed([200.0, 200.0], [400.0, 300.0]));
    t.picture();
    t.input(Input::Move([400.0, 350.0]));
    t.input(Input::Fill(Inside::Color));
    let pink = [236, 44, 124];
    for inside in [None, Some(pink)] {
        let old = t.r.document().remove(0);
        let line = old.stroke().color;
        let line = [line[0], line[1], line[2]];
        let new = old.changed(|s| {
            s.set_extra(|e| e.fill.as_mut().expect("a fill").color = inside);
        });
        t.r.replace(&[old.key], &[new]).unwrap();
        for (p, right) in [
            ([400.0, 350.0], inside.unwrap_or(line)),
            ([200.0, 350.0], line),
        ] {
            t.input(Input::Use(Tool::Brush));
            t.input(Input::Color(3));
            t.input(Input::Use(Tool::Pipette));
            t.tap(p);
            assert_eq!(t.b.look.color[..3], right, "{p:?} {inside:?}");
        }
    }
}

/// What has a color inside can always lose it again.
#[test]
fn a_fill_in_an_open_shape_can_be_taken_out() {
    let mut t = Trial::new();
    outline(&mut t, &boxed([200.0, 200.0], [400.0, 300.0]));
    t.picture();
    t.input(Input::Move([400.0, 350.0]));
    t.input(Input::Fill(Inside::Color));
    // As the hand can leave it.
    let old = t.r.document().remove(0);
    let new = old.changed(|s| s.points[0][0] += 700.0);
    assert!(!bench_core::area::is_closed(new.stroke()));
    t.r.replace(&[old.key], &[new]).unwrap();
    t.input(Input::Use(Tool::Select));
    t.tap([600.0, 400.0]);
    assert!(t.b.look.chosen);
    assert!(matches!(t.b.look.fill, Some(Some(_))));
    t.input(Input::Fill(Inside::Nothing));
    assert_eq!(t.r.document()[0].stroke().extra().fill, None);
}

/// Nobody has to move the pointer to see that it is over.
#[test]
fn the_controls_know_when_something_has_landed() {
    let mut t = Trial::new();
    outline(&mut t, &boxed([200.0, 200.0], [400.0, 300.0]));
    t.picture();
    assert!(t.b.look.can_undo);
    t.input(Input::Use(Tool::Hand));
    t.input(Input::Move([600.0, 350.0]));
    t.input(Input::Primary(true));
    (1..=10).for_each(|k| t.input(Input::Move([600.0 + 10.0 * f64::from(k), 350.0])));
    assert!(t.b.look.holding);
    t.input(Input::Primary(false));
    t.picture();
    assert!(!t.b.look.holding);
}

/// A whole book is pasted: as a text, and into a card.
#[test]
fn a_long_text_does_no_harm() {
    let mut t = Trial::new();
    let book = "Ein ganzes Buch, Zeile für Zeile.\n".repeat(600);
    t.act(Act::PasteText(book.clone(), true));
    t.input(Input::Use(Tool::Card));
    t.tap([900.0, 100.0]);
    typed(&mut t, &book);
    t.act(Act::EndTyping);
    t.check_file();
    t.input(Input::Undo);
    t.input(Input::Undo);
    assert!(t.all().is_empty());
}

/// Seen from so close, a stroke reaches over far more tiles than there are on the screen.
#[test]
fn a_stroke_is_changed_from_very_close() {
    let mut t = Trial::new();
    t.input(Input::Use(Tool::Brush));
    t.drag(&[[100.0, 100.0], [640.0, 400.0], [1200.0, 760.0]]);
    let before = t.all();
    t.input(Input::Move([640.0, 400.0]));
    let from = Instant::now();
    for i in 0..260 {
        t.input(Input::Wheel(1.0));
        if i % 4 == 0 {
            t.input(Input::Undo);
            t.input(Input::Redo);
        }
    }
    assert!(from.elapsed() < Duration::from_secs(20));
    assert_eq!(t.all(), before);
}

/// A program without agents has no table of its own, and one with them has.
#[test]
fn a_table_needs_agents() {
    let mut t = Trial::new();
    t.act(Act::OpenTable);
    assert_eq!(t.b.table.is_some(), cfg!(feature = "agents"));
    assert_eq!(t.b.look.table, cfg!(feature = "agents"));
}

/// Curly lines all around the middle of the first world.
fn curls(count: usize, points: usize, glow: bool) -> Vec<(Place, bench_core::Stroke)> {
    let one = |k: usize| {
        let at = |i: usize| {
            let a = i as f32 / points as f32 * std::f32::consts::TAU * 12.0;
            let r = 120.0 + 60.0 * (a * 0.31 + k as f32).sin();
            [r * a.cos() + k as f32 * 20.0, r * a.sin()]
        };
        let mut s = bench_core::Stroke {
            points: (0..points).map(at).collect(),
            width: 6.0,
            color: crate::cursor::COLORS[k % 6],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        s.set_extra(|e| e.glow = glow);
        (Place::root(), s)
    };
    (0..count).map(one).collect()
}

/// Frames until the picture is complete, and the tiles that were made for it.
fn until_sharp(t: &mut Trial) -> (usize, u32) {
    let mut tiles = 0;
    for n in 1..1000 {
        t.now += Duration::from_millis(8);
        t.b.tick(t.now, &mut t.r);
        t.b.travel(&mut t.r);
        t.b.show_live(&mut t.r).unwrap();
        t.b.scene(&t.r);
        let i = t.r.frame(t.b.cam).unwrap();
        t.r.finish();
        tiles += i.tiles_rendered;
        if i.sharp && !t.b.moving() {
            return (n, tiles);
        }
    }
    panic!("never sharp");
}

/// Deep in the drawing, the light of what was drawn far above is a million times as wide as the window, and is drawn with
/// few lines. How few, `bench_core::deep` tests.
#[test]
fn light_from_far_above_is_seen_soon() {
    let mut t = Trial::large();
    t.r.open(curls(6, 1500, true), &Place::root()).unwrap();
    t.b.cam = Camera {
        center: [121.0, 9.0],
        zoom: 1.0,
    };
    until_sharp(&mut t);
    for step in 0..30 {
        t.b.cam.zoom *= 2.0;
        t.b.travel(&mut t.r);
        let (frames, _) = until_sharp(&mut t);
        // Without a graphics chip there is less in each of them.
        let most = if cfg!(target_os = "macos") { 60 } else { 400 };
        assert!(frames < most, "{frames} frames at step {step}");
    }
    assert!(t.r.place().depth > 1);
    t.check();
}

/// Tiles that were only passed by go first, not those of a view that one has looked at.
#[test]
fn a_view_one_has_looked_at_is_still_there() {
    let mut t = Trial::large();
    // As if 100 times as much time went by, or less on a slow computer.
    let slow = (patience() / 8).max(1) as u32;
    t.r.haste = 100 / slow;
    t.r.open(curls(6, 1500, false), &Place::root()).unwrap();
    let look = |t: &mut Trial, zoom: f64| {
        t.b.cam = Camera {
            center: [121.0, 9.0],
            zoom,
        };
        // While it moves, it shows another scale.
        t.frame();
        let made = until_sharp(t).1;
        // It rests, until the tiles beside it are there as well. On a slow computer that takes some frames.
        let mut still = 0;
        while still < 4 {
            still = if until_sharp(t).1 == 0 { still + 1 } else { 0 };
        }
        made
    };
    assert!(look(&mut t, 7.3) > 5);
    look(&mut t, 90.1);
    let wait = |t: &mut Trial| {
        std::thread::sleep(Duration::from_millis(400) * slow);
        (0..4).for_each(|_| _ = t.frame());
    };
    wait(&mut t);
    // What is coarser stays with all that is beside it.
    assert_eq!(look(&mut t, 7.3), 0);
    wait(&mut t);
    // Of what is finer only that stays which one has looked at, so nothing beside it is made now.
    t.r.prefetch = false;
    assert_eq!(look(&mut t, 90.1), 0);
}

/// Something is there from the first frame on, wherever one jumps, and not paper until the tiles are ready.
#[test]
fn there_is_never_a_hole_in_the_picture() {
    let mut t = Trial::with_time([Duration::from_micros(150); 2], [2560, 1600]);
    // One line that covers all that is looked at.
    let mut all = curls(1, 40, false);
    all[0].1.points = vec![[-9000.0, 0.0], [9000.0, 0.0]];
    all[0].1.width = 9000.0;
    all.extend(curls(6, 1500, true));
    t.r.open(all, &Place::root()).unwrap();
    for zoom in [1.0, 0.3, 7.0, 40.0, 0.9, 3000.0, 2.0] {
        // In the units of the first world.
        t.r.visit(&Place::root());
        t.b.cam = Camera {
            center: [121.0, 9.0],
            zoom,
        };
        t.b.travel(&mut t.r);
        for n in 0..3 {
            t.frame();
            let px = t.r.read_pixels().unwrap();
            let paper = px.chunks(4).filter(|p| p[..3] == [255; 3]).count();
            assert_eq!(paper, 0, "at {zoom}x in frame {n}");
        }
    }
}

/// Two places that nobody can fly between, with something at each of them.
fn two_far_places(t: &mut Trial) {
    let draw = |t: &mut Trial, color: u8, y: f64| {
        t.input(Input::Color(color));
        t.drag(&[[500.0, y], [900.0, y + 300.0], [1700.0, y - 100.0]]);
        t.act(Act::AddMark);
        (0..40).for_each(|_| _ = t.frame());
    };
    t.input(Input::Size(3));
    draw(t, 1, 500.0);
    t.input(Input::Move([1500.0, 1200.0]));
    (0..220).for_each(|_| t.input(Input::Wheel(1.0)));
    draw(t, 4, 900.0);
    assert!(t.r.depth() > 0);
}

/// How far apart two pictures are, on average, of 255.
fn apart(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    sum as f64 / a.len() as f64
}

#[test]
fn far_places_rush_by() {
    for dark in [false, true] {
        let mut t = Trial::new();
        t.act(Act::Dark(dark));
        two_far_places(&mut t);
        for to in [0, 1] {
            let before = t.r.read_pixels().unwrap();
            let mark = t.b.doc.marks[to].clone();
            t.b.act(Act::GoToMark(to), &mut t.r).unwrap();
            assert!(t.b.warps() && t.b.moving());
            // The view is there at once, so it gets sharp on the way.
            assert_eq!((t.r.place(), t.b.cam), (&mark.at, mark.cam));
            let mut seen = Vec::new();
            while t.b.warps() {
                t.frame();
                seen.push(t.r.read_pixels().unwrap());
                assert!(seen.len() < 100);
            }
            (0..60).for_each(|_| _ = t.frame());
            let after = t.r.read_pixels().unwrap();
            assert!(apart(&before, &after) > 0.3, "both places look the same");
            // It begins and ends without a jump, and is something else in the middle.
            assert_eq!(apart(&seen[0], &before), 0.0);
            assert!(apart(&seen[1], &before) < 0.05);
            let last = &seen[seen.len() - 2];
            assert!(apart(last, &after) < 0.05, "{}", apart(last, &after));
            let middle = &seen[seen.len() / 2];
            assert!(apart(middle, &before) > 0.3 && apart(middle, &after) > 0.3);
            // Between two frames nothing changes suddenly.
            let most = seen.windows(2).map(|w| apart(&w[0], &w[1]));
            let most = most.fold(0.0, f64::max);
            let all = apart(&before, &after);
            assert!(most < all.max(1.0), "{most} of {all}");
        }
    }
}

/// Into the depth, the new view grows out of the middle of the old one. On the way out, the old one gets lost in the middle.
#[test]
fn in_and_out_are_two_different_ways() {
    let mut t = Trial::new();
    // All of the lower view is on blue, and nothing is above it.
    t.input(Input::Size(3));
    t.act(Act::AddMark);
    t.input(Input::Color(1));
    t.drag(&[[1000.0, 800.0], [1500.0, 800.0]]);
    t.input(Input::Move([1250.0, 800.0]));
    (0..220).for_each(|_| t.input(Input::Wheel(1.0)));
    t.act(Act::AddMark);
    (0..60).for_each(|_| _ = t.frame());
    let at = |px: &[u8], p: [usize; 2]| -> [u8; 3] {
        let i = (p[1] * SIZE[0] as usize + p[0]) * 4;
        [px[i], px[i + 1], px[i + 2]]
    };
    let size = SIZE.map(|v| v as usize);
    let (middle, corner) = ([size[0] / 2, size[1] / 2], [size[0] / 40, size[1] / 40]);
    let ink = at(&t.r.read_pixels().unwrap(), middle);
    assert!(ink != [255; 3] && ink == at(&t.r.read_pixels().unwrap(), corner));
    let like = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| a[i].abs_diff(b[i]) < 60);
    for to in [0, 1] {
        t.b.act(Act::GoToMark(to), &mut t.r).unwrap();
        let mut both = 0;
        while t.b.warps() {
            t.frame();
            let px = t.r.read_pixels().unwrap();
            let (m, c) = (at(&px, middle), at(&px, corner));
            // The deeper one is never around the other one.
            assert!(!(like(c, ink) && like(m, [255; 3])), "to {to}: {m:?} {c:?}");
            both += u32::from(like(m, ink) && like(c, [255; 3]));
        }
        assert!(both > 8, "to {to}: only {both} frames");
        (0..60).for_each(|_| _ = t.frame());
    }
}

/// Nobody has to wait for it, and it does not lead anywhere else.
#[test]
fn whoever_does_something_ends_a_warp() {
    let mut t = Trial::new();
    two_far_places(&mut t);
    let marks = t.b.doc.marks.clone();
    let begin = |t: &mut Trial, to: usize| {
        t.b.act(Act::GoToMark(to), &mut t.r).unwrap();
        (0..20).for_each(|_| _ = t.frame());
        assert!(t.b.warps() && t.r.warps());
    };
    for e in [
        Input::Wheel(0.1),
        Input::Scroll([3.0, 0.0]),
        Input::Primary(true),
        Input::Size(1),
    ] {
        begin(&mut t, 0);
        let line = matches!(e, Input::Primary(_));
        t.input(e);
        assert!(!t.b.warps() && !t.r.warps());
        assert_eq!(t.r.place(), &marks[0].at);
        if line {
            t.input(Input::Primary(false));
            t.input(Input::Undo);
        }
        begin(&mut t, 1);
        t.b.land(&mut t.r);
        assert_eq!((t.r.place(), t.b.cam), (&marks[1].at, marks[1].cam));
    }
    // Moving the pointer is not doing something.
    begin(&mut t, 0);
    t.input(Input::Move([300.0, 300.0]));
    assert!(t.b.warps());
    // Somewhere else on the way, also twice without a frame in between.
    for to in [1, 0, 1] {
        t.b.act(Act::GoToMark(to), &mut t.r).unwrap();
    }
    (0..100).for_each(|_| _ = t.frame());
    assert!(!t.b.moving() && !t.r.warps());
    assert_eq!((t.r.place(), t.b.cam), (&marks[1].at, marks[1].cam));
}

/// Back and forth with the arrow keys, faster than any of the ways takes, between places near and far.
#[test]
fn quick_jumps_never_get_stuck() {
    let mut t = Trial::new();
    two_far_places(&mut t);
    // One more beside each of them, to which one flies.
    for to in [1, 0] {
        t.b.act(Act::GoToMark(to), &mut t.r).unwrap();
        (0..100).for_each(|_| _ = t.frame());
        t.input(Input::Scroll([600.0, 200.0]));
        t.act(Act::AddMark);
    }
    let marks = t.b.doc.marks.clone();
    assert_eq!(marks.len(), 4);
    let mut dice = Dice(7);
    let (mut warps, mut flies) = (0, 0);
    for round in 0..number("TRIAL_JUMPS", 60) {
        // Held down, or pressed again somewhere on the way.
        for _ in 0..1 + dice.next(6) {
            let to = dice.next(4) as usize;
            t.b.act(Act::GoToMark(to), &mut t.r).unwrap();
            *(if t.b.warps() { &mut warps } else { &mut flies }) += 1;
            for _ in 0..dice.next(40) {
                t.frame();
            }
        }
        let to = dice.next(4) as usize;
        t.b.act(Act::GoToMark(to), &mut t.r).unwrap();
        (0..100).for_each(|_| _ = t.frame());
        assert!(!t.b.moving() && !t.r.warps(), "round {round}");
        assert_eq!((t.r.place(), t.b.cam), (&marks[to].at, marks[to].cam));
        if round % 10 == 0 {
            t.check();
        }
    }
    assert!(warps > 30 && flies > 30, "{warps} {flies}");
}

/// Near places are flown to, also if the system is set to reduce motion, unless that was turned off here.
#[test]
fn whoever_wants_it_calm_sees_nothing_move() {
    let mut t = Trial::new();
    t.input(Input::Size(3));
    t.drag(&[[500.0, 500.0], [900.0, 800.0], [1700.0, 400.0]]);
    t.act(Act::AddMark);
    (0..40).for_each(|_| _ = t.frame());
    let before = t.r.read_pixels().unwrap();
    t.input(Input::Scroll([700.0, 300.0]));
    t.act(Act::AddMark);
    (0..40).for_each(|_| _ = t.frame());
    let after = t.r.read_pixels().unwrap();
    t.b.act(Act::GoToMark(0), &mut t.r).unwrap();
    assert!(!t.b.warps() && t.b.moving());
    (0..80).for_each(|_| _ = t.frame());
    t.b.act(Act::GoToMark(1), &mut t.r).unwrap();
    (0..80).for_each(|_| _ = t.frame());
    assert_eq!(t.b.look.flies, None);
    t.b.keep_calm(true);
    assert_eq!(t.b.look.flies, Some(true));
    t.b.act(Act::GoToMark(0), &mut t.r).unwrap();
    assert!(!t.b.warps() && t.b.moving());
    (0..80).for_each(|_| _ = t.frame());
    t.act(Act::Fly(false));
    t.b.act(Act::GoToMark(1), &mut t.r).unwrap();
    assert!(t.b.warps());
    let (mut frames, mut gone) = (0, 0.0);
    while t.b.warps() {
        t.frame();
        frames += 1;
        // Each pixel is between what it was and what it becomes.
        let px = t.r.read_pixels().unwrap();
        for ((p, a), b) in px.iter().zip(&before).zip(&after) {
            assert!(p.saturating_add(1) >= *a.min(b) && *p <= a.max(b).saturating_add(1));
        }
        let now = apart(&px, &before);
        assert!(now + 0.01 >= gone && now - gone < 0.4 * apart(&after, &before));
        gone = now;
    }
    assert!((20..40).contains(&frames), "{frames}");
    assert_eq!(apart(&t.r.read_pixels().unwrap(), &after), 0.0);
}
