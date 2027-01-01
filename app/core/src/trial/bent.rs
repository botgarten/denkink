//! Texts that are bent, as somebody does it.

use super::*;
use crate::board::TextShape;
use bench_core::{Form, Text};

fn text_of(t: &mut Trial) -> Text {
    let all = t.r.document();
    let mut texts = all.iter().filter_map(|d| d.stroke().extra().text.clone());
    texts.next().expect("a text")
}

fn write(t: &mut Trial, at: P, words: &str) {
    t.input(Input::Use(Tool::Text));
    t.input(Input::Move(at));
    t.input(Input::Primary(true));
    t.input(Input::Primary(false));
    typed(t, words);
    t.input(Input::Leave);
    t.picture();
}

/// Presses at a place, goes somewhere else and lets go there.
fn pull(t: &mut Trial, from: P, to: P) {
    t.input(Input::Move(from));
    t.frame();
    t.input(Input::Primary(true));
    for i in 1..=8 {
        let part = f64::from(i) / 8.0;
        t.input(Input::Move(
            [0, 1].map(|k| from[k] + (to[k] - from[k]) * part),
        ));
        t.frame();
    }
    t.input(Input::Primary(false));
    t.picture();
}

fn choose_all(t: &mut Trial) {
    t.input(Input::Use(Tool::Select));
    t.input(Input::All);
    t.frame();
}

/// The box of everything, on the screen.
fn seen(t: &mut Trial) -> [f64; 4] {
    let keys: Vec<u64> = t.r.document().iter().map(|d| d.key).collect();
    let b = t.r.bounds(&keys).unwrap();
    let [a, c] = [t.b.pixel([b[0], b[1]]), t.b.pixel([b[2], b[3]])];
    [a[0], a[1], c[0], c[1]]
}

#[test]
fn a_text_is_bent_with_the_hand() {
    let mut t = Trial::large();
    write(&mut t, [800.0, 700.0], "Wörter, die man biegt");
    let plain = seen(&mut t);
    let before = t.all();
    t.input(Input::Use(Tool::Hand));
    // Over its letters it shows where it can be held.
    t.input(Input::Move([plain[0] + 8.0, (plain[1] + plain[3]) / 2.0]));
    t.frame();
    save(&mut t, "bent_0");
    let knob = |t: &mut Trial, i: usize| -> P { t.b.knobs_seen()[i] };
    // A corner, and then the middle of the upper edge.
    let corner = knob(&mut t, 1);
    pull(&mut t, corner, [corner[0] + 60.0, corner[1] - 160.0]);
    assert!(!t.b.look.typing);
    assert!(matches!(
        text_of(&mut t).form.as_deref(),
        Some(Form::Block(_))
    ));
    let after = seen(&mut t);
    assert!(after[1] < plain[1] - 80.0, "{after:?} {plain:?}");
    save(&mut t, "bent_1");
    t.input(Input::Move([plain[0] + 8.0, (plain[1] + plain[3]) / 2.0]));
    t.frame();
    let side = knob(&mut t, 6);
    pull(&mut t, side, [side[0], side[1] + 120.0]);
    save(&mut t, "bent_2");
    t.check();
    t.check_file();
    // Somebody types in it again: it keeps its form.
    let form = text_of(&mut t).form;
    t.input(Input::Use(Tool::Text));
    let on = [plain[0] + 8.0, (plain[1] + plain[3]) / 2.0];
    t.input(Input::Move(on));
    t.input(Input::Primary(true));
    t.input(Input::Primary(false));
    assert!(t.b.look.typing);
    typed(&mut t, "Wörter, die jemand verbiegt");
    t.frame();
    save(&mut t, "bent_3");
    t.input(Input::Leave);
    assert_eq!(text_of(&mut t).form, form);
    // Each of that is one step.
    (0..3).for_each(|_| t.input(Input::Undo));
    assert_eq!(t.all(), before);
    // Taken back in the middle of it, nothing has happened.
    t.input(Input::Use(Tool::Hand));
    t.input(Input::Move(on));
    t.frame();
    let corner = knob(&mut t, 2);
    t.input(Input::Move(corner));
    t.input(Input::Primary(true));
    t.input(Input::Move([corner[0] + 90.0, corner[1] + 90.0]));
    t.frame();
    t.input(Input::Cancel);
    assert_eq!(t.all(), before);
}

#[test]
fn texts_get_forms_with_one_press() {
    let words = "Dieser Satz geht einmal ganz herum und hört nicht auf";
    for (name, shape) in [
        ("arc", TextShape::Arc),
        ("wave", TextShape::Wave),
        ("circle", TextShape::Circle),
        ("spiral", TextShape::Spiral),
    ] {
        let mut t = Trial::large();
        write(&mut t, [700.0, 700.0], words);
        let before = t.all();
        choose_all(&mut t);
        assert!(t.b.look.words);
        t.act(Act::Bend(shape));
        t.frame();
        assert!(text_of(&mut t).form.is_some());
        // All letters are near each other, and none goes off in a straight line.
        let b = seen(&mut t);
        let plain = words.len() as f64 * 26.0;
        assert!(b[2] - b[0] < plain, "{name}: {b:?}");
        t.input(Input::Use(Tool::Hand));
        let d = t.r.document();
        let first = t.b.pixel(d[0].stroke().points[0].map(f64::from));
        t.input(Input::Move(first));
        t.frame();
        save(&mut t, &format!("form_{name}"));
        t.check_file();
        t.check();
        // And back.
        choose_all(&mut t);
        t.act(Act::Bend(TextShape::Plain));
        assert!(text_of(&mut t).form.is_none());
        t.input(Input::Undo);
        t.input(Input::Undo);
        assert_eq!(t.all(), before, "{name}");
    }
}

#[test]
fn a_text_goes_along_a_line() {
    let mut t = Trial::large();
    t.input(Input::Use(Tool::Brush));
    let way = |i: u32| {
        let x = f64::from(i) * 15.0;
        [600.0 + x, 900.0 + (x / 150.0).sin() * 160.0]
    };
    t.input(Input::Move(way(0)));
    t.input(Input::Primary(true));
    (1..90).for_each(|i| t.input(Input::Move(way(i))));
    t.input(Input::Primary(false));
    write(
        &mut t,
        [800.0, 300.0],
        "Worte folgen einem Strich, den jemand mit der Hand gezogen hat",
    );
    choose_all(&mut t);
    assert!(t.b.look.along);
    t.act(Act::Bend(TextShape::Along));
    t.input(Input::Use(Tool::Hand));
    save(&mut t, "form_along");
    t.check();
}

/// A long spiral has letters at many depths. All of them can be reached, moved, turned and copied, and stay a text.
#[test]
fn a_spiral_has_no_end_to_see() {
    let mut t = Trial::large();
    let words = "Immer weiter hinein, und noch ein Stück, ".repeat(110);
    write(&mut t, [700.0, 400.0], words.trim());
    choose_all(&mut t);
    t.act(Act::Bend(TextShape::Spiral));
    t.picture();
    let depths =
        |t: &mut Trial| -> HashSet<i32> { t.r.document().iter().map(|d| d.place.depth).collect() };
    assert!(depths(&mut t).len() > 3, "{:?}", depths(&mut t));
    t.input(Input::Use(Tool::Hand));
    save(&mut t, "deep_0");
    t.check_file();
    t.check();
    // How each letter lies to the next one, in its own size.
    let steps = |t: &mut Trial| -> Vec<f64> {
        let all = t.r.document();
        let of = |w: &[Drawn]| {
            let (a, b) = (&w[0], &w[1]);
            let to = b.place.to(&a.place).at(b.stroke().points[0].map(f64::from));
            let from = a.stroke().points[0];
            (to[0] - f64::from(from[0])).hypot(to[1] - f64::from(from[1]))
                / f64::from(a.stroke().width)
        };
        all.windows(2).map(of).collect()
    };
    let before = steps(&mut t);
    let same = |t: &mut Trial, what: &str| {
        let now = steps(t);
        assert_eq!(now.len(), before.len(), "{what}");
        let off = now.iter().zip(&before).map(|(a, b)| (a - b).abs());
        let off = off.fold(0.0, f64::max);
        assert!(off < 0.5, "{what}: {off}");
    };
    // Larger and turned.
    choose_all(&mut t);
    let b = seen(&mut t);
    pull(
        &mut t,
        [b[2] + 12.0, b[3] + 12.0],
        [b[2] - 90.0, b[3] - 90.0],
    );
    same(&mut t, "smaller");
    choose_all(&mut t);
    let b = seen(&mut t);
    let middle = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    pull(&mut t, middle, [middle[0] + 77.0, middle[1] - 31.0]);
    same(&mut t, "moved");
    // Far inside.
    let d = t.r.document();
    let last = &d[d.len() * 2 / 3];
    let place = last.place.clone();
    let center = last.stroke().points[0].map(f64::from);
    t.b.cam.center = center;
    t.b.cam.zoom = 4.0 / f64::from(last.stroke().width);
    let all: Vec<_> = d
        .iter()
        .map(|d| (d.place.clone(), d.stroke().clone()))
        .collect();
    t.r.open(all, &place).unwrap();
    t.b.select.set(Vec::new(), &mut t.r);
    assert!(t.r.place().depth > 1);
    save(&mut t, "deep_1");
    t.check();
}

/// In a file for others, all words are still words.
#[test]
fn exported_texts_can_be_read() {
    let mut t = Trial::large();
    let all = [
        "Guten Morgen Welt",
        "Привет, как дела",
        "漢字かな交じり文",
        "שלום עולם",
        "مرحبا بالعالم",
        "नमस्ते दुनिया",
    ];
    for (i, words) in all.iter().enumerate() {
        write(&mut t, [900.0, 300.0 + 160.0 * i as f64], words);
    }
    write(
        &mut t,
        [1500.0, 500.0],
        "Ein Satz dreht sich immer weiter nach innen <und> & dort hinein",
    );
    t.input(Input::Use(Tool::Select));
    t.tap([1504.0, 500.0]);
    t.act(Act::Bend(TextShape::Spiral));
    let all = t.r.document();
    let shot = backend_capsule::Shot::new(&all, None).unwrap();
    let svg = String::from_utf8(crate::vector::svg(&all, &shot)).unwrap();
    if let Ok(dir) = std::env::var("TRIAL_OUT") {
        std::fs::write(format!("{dir}/words.svg"), &svg).unwrap();
        let pdf = crate::vector::pdf(&all, &shot);
        std::fs::write(format!("{dir}/words.pdf"), pdf).unwrap();
    }
    for word in ["Morgen", "Привет", "漢字", "innen", "&lt;und&gt;", "שלום"] {
        assert!(svg.contains(word), "{word}");
    }
}

/// Older versions would count the letters of some texts wrong and take some away. They get those as plain strokes, and all
/// other texts as texts.
#[test]
fn older_versions_get_what_they_can_count() {
    let mut t = Trial::large();
    for (i, words) in ["Hallo Welt", "漢字", "gebogen"].iter().enumerate() {
        write(&mut t, [900.0, 300.0 + 300.0 * i as f64], words);
    }
    t.input(Input::Use(Tool::Select));
    t.tap([906.0, 900.0]);
    t.act(Act::Bend(TextShape::Arc));
    let p = t.b.rest().picture(&mut t.r);
    let texts = |letters: bool| -> HashSet<String> {
        let mut merge = crate::merge::Merge::new(&p.doc, &p.strokes);
        let parcels = merge.since(&p.doc, &[]);
        let all = parcels.into_iter().flat_map(|p| {
            let b = p.encode_as(letters);
            let long = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
            crate::file::decode(&b[4..4 + long]).unwrap().strokes
        });
        let all: Vec<_> = all.collect();
        assert_eq!(all.len(), p.strokes.len());
        let all = all.iter().filter_map(|s| s.1.extra().text.as_ref());
        all.map(|t| t.content.to_string()).collect()
    };
    assert_eq!(texts(true).len(), 3);
    assert_eq!(texts(false), HashSet::from(["Hallo Welt".to_string()]));
}

#[test]
#[ignore = "prints times"]
fn how_long_bending_takes() {
    for n in [1, 10, 40] {
        let mut t = Trial::large();
        let words = "Ein Text mit einigen Worten, der sich biegen lässt. ".repeat(n);
        write(&mut t, [300.0, 200.0], words.trim());
        t.input(Input::Use(Tool::Hand));
        t.input(Input::Move([304.0, 200.0]));
        t.frame();
        let from = t.b.knobs_seen()[1];
        t.input(Input::Move(from));
        t.frame();
        t.input(Input::Primary(true));
        let mut times: Vec<f64> = (0..40)
            .map(|i| {
                let by = f64::from(i);
                let start = Instant::now();
                t.input(Input::Move([from[0] + 5.0 * by, from[1] - 3.0 * by]));
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        t.input(Input::Primary(false));
        times.sort_by(f64::total_cmp);
        let form = text_of(&mut t).form;
        assert!(matches!(form.as_deref(), Some(Form::Block(_))), "not bent");
        let strokes = t.r.document().len();
        choose_all(&mut t);
        let start = Instant::now();
        t.act(Act::Bend(TextShape::Spiral));
        let spiral = start.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{strokes} strokes: {:.2} ms, at most {:.2} ms, as a spiral {spiral:.1} ms",
            times[20], times[39]
        );
    }
}

/// Whoever writes gives the text a form and goes on, in a long text as well, whose middle nobody sees. And whoever
/// zooms in while a text is open gets to its last letter.
#[test]
fn a_form_is_chosen_while_one_writes() {
    let mut t = Trial::large();
    let words = "Immer weiter hinein, und noch ein Stück, ".repeat(90);
    t.input(Input::Use(Tool::Text));
    t.tap([700.0, 300.0]);
    typed(&mut t, words.trim());
    t.act(Act::Bend(TextShape::Spiral));
    assert!(t.b.look.typing);
    typed(&mut t, &format!("{words}ganz"));
    t.frame();
    let [x0, y0, x1, y1] = seen(&mut t);
    let size = size_of(&t).map(f64::from);
    assert!(
        x0 > 0.0 && y0 > 0.0 && x1 < size[0] && y1 < size[1],
        "nobody sees it"
    );
    save(&mut t, "typed_spiral");
    assert!(t.r.document().last().unwrap().place.depth > 1);
    assert!(reaches_the_end(&mut t) && !t.b.look.typing);
    save(&mut t, "typed_deep");
    t.check();
    t.input(Input::Undo);
    assert!(t.r.document().is_empty());
}

/// Zooms to the last letter of what was written. False: it does not get as large as one could read it.
fn reaches_the_end(t: &mut Trial) -> bool {
    let last = t.r.document().last().unwrap().clone();
    let all = (8 + last.place.depth.max(0) as usize * 12) * 10;
    for _ in 0..all {
        let map = last.place.to(t.r.place());
        let at = t.b.pixel(map.at(last.stroke().points[0].map(f64::from)));
        if f64::from(last.stroke().width) * map.scale * t.b.cam.zoom > 5.0 {
            return true;
        }
        t.input(Input::Move(at));
        t.input(Input::Wheel(1.0));
        t.frame();
    }
    false
}

/// However long a spiral is, and whatever one has just done with it: nothing keeps one from getting to its end.
#[test]
fn one_gets_to_the_end_of_every_spiral() {
    let words = "Immer weiter hinein, und noch ein Stück, ";
    let make = |t: &mut Trial, letters: usize| {
        t.input(Input::Use(Tool::Text));
        t.tap([700.0, 300.0]);
        typed(t, words.repeat(letters / words.chars().count()).trim());
        t.act(Act::Bend(TextShape::Spiral));
        t.frame();
    };
    for (letters, state) in [
        (3600, "chosen"),
        (3600, "moved"),
        (3600, "bent"),
        (12_000, "hand"),
    ] {
        let mut t = Trial::large();
        make(&mut t, letters);
        t.input(Input::Use(Tool::Hand));
        t.frame();
        let first = t.r.document()[0].clone();
        let map = first.place.to(t.r.place());
        let on = t.b.pixel(map.at(first.stroke().points[0].map(f64::from)));
        t.input(Input::Move(on));
        t.frame();
        match state {
            "chosen" => {
                t.input(Input::Use(Tool::Select));
                t.input(Input::All);
            }
            "hand" => {}
            _ => {
                let from = if state == "bent" {
                    t.b.knobs_seen()[0]
                } else {
                    on
                };
                t.input(Input::Move(from));
                t.input(Input::Primary(true));
                t.input(Input::Move([from[0] + 60.0, from[1] + 30.0]));
                t.frame();
                t.input(Input::Primary(false));
            }
        }
        t.frame();
        let (_, far) = (
            t.r.place().depth,
            t.r.document().last().unwrap().place.depth,
        );
        let there = reaches_the_end(&mut t);
        assert!(
            there,
            "{letters} {state}: {} of {far}, zoom {}",
            t.r.place().depth,
            t.b.cam.zoom
        );
        save(&mut t, &format!("end_{state}"));
        t.check();
    }
}

/// A line with a corner that is longer than its text: wherever one pulls, the dots stay at the letters.
#[test]
fn dots_stay_at_the_letters_on_a_slanted_line() {
    let mut t = Trial::large();
    t.input(Input::Use(Tool::Brush));
    let way = |i: u32| {
        let i = f64::from(i);
        match i {
            _ if i < 60.0 => [300.0 + i * 20.0, 600.0 + i * 6.0],
            _ => [1500.0 + (i - 60.0) * 2.0, 960.0 - (i - 60.0) * 18.0],
        }
    };
    t.input(Input::Move(way(0)));
    t.input(Input::Primary(true));
    (1..100).for_each(|i| t.input(Input::Move(way(i))));
    t.input(Input::Primary(false));
    write(&mut t, [800.0, 300.0], &"erfdgdfgdfg dfgsdfgsvd,".repeat(4));
    choose_all(&mut t);
    t.act(Act::Bend(TextShape::Along));
    t.input(Input::Leave);
    t.input(Input::Use(Tool::Hand));
    let letters = |t: &mut Trial| -> Vec<P> {
        let all = t.r.document().into_iter();
        let all = all.filter(|d| d.stroke().extra().text.is_some());
        let all: Vec<_> = all.flat_map(|d| d.stroke().points.clone()).collect();
        all.into_iter()
            .map(|p| t.b.pixel(p.map(f64::from)))
            .collect()
    };
    for (k, by) in [
        [300.0, -200.0],
        [-150.0, 260.0],
        [400.0, 300.0],
        [0.0, -350.0],
    ]
    .into_iter()
    .enumerate()
    {
        let on = letters(&mut t)[0];
        t.input(Input::Move(on));
        t.frame();
        let knobs = t.b.knobs_seen();
        let all = letters(&mut t);
        for p in &knobs {
            let far = all.iter().map(|q| (p[0] - q[0]).hypot(p[1] - q[1]));
            let far = far.fold(f64::MAX, f64::min);
            assert!(far < 40.0, "after {k}: {far} px from the next letter");
        }
        save(&mut t, &format!("slanted_{k}"));
        let from = knobs[[1, 3, knobs.len() - 1, 2][k] % knobs.len()];
        pull(&mut t, from, [from[0] + by[0], from[1] + by[1]]);
        t.check();
    }
}

/// Whoever writes, in the middle or at the end, sees what the text would look like if it was laid out anew.
#[test]
fn only_what_changes_is_laid_out_anew() {
    let parts = [
        "wer ",
        "sagt",
        " das? ",
        "\n",
        "Иван ",
        "😀 ",
        "AV ",
        "langeswortohneende",
        "é",
        "漢字 ",
    ];
    for shape in [
        None,
        Some(TextShape::Wave),
        Some(TextShape::Arc),
        Some(TextShape::Spiral),
    ] {
        let mut t = Trial::new();
        let mut d = Dice(5);
        t.input(Input::Use(Tool::Text));
        t.tap([300.0, 300.0]);
        let mut text = String::from("Ein Anfang, ");
        typed(&mut t, &text);
        if let Some(s) = shape {
            t.act(Act::Bend(s));
            t.b.typed_is_right(&t.r);
        }
        for i in 0..120 {
            let ends: Vec<usize> = text
                .char_indices()
                .map(|c| c.0)
                .chain([text.len()])
                .collect();
            let near = if i % 4 == 0 {
                ends.len()
            } else {
                ends.len().min(5)
            };
            let at = ends[ends.len() - 1 - d.next(near as u64) as usize];
            match d.next(5) {
                0 => text.truncate(at),
                _ => text.insert_str(at, parts[d.next(parts.len() as u64) as usize]),
            }
            typed(&mut t, &text);
            t.b.typed_is_right(&t.r);
            match d.next(25) {
                0 => t.input(Input::Width(true)),
                1 => t.input(Input::Width(false)),
                2 => t.input(Input::Color(d.next(6) as u8)),
                _ => continue,
            }
            t.b.typed_is_right(&t.r);
        }
        t.input(Input::Leave);
        t.check();
    }
}

/// Very many strokes that are let go are made beside the frames. It looks and is the same as if they were there at once, and
/// whoever does something in the meantime, or saves, has them.
#[test]
fn what_is_let_go_is_there_however_it_is_made() {
    let forms = [None, Some(TextShape::Wave), Some(TextShape::Spiral)];
    for (i, shape) in forms.into_iter().enumerate() {
        for bends in [true, false] {
            let run = |many: usize, then: usize| {
                let mut t = Trial::large();
                t.b.many = many;
                write(
                    &mut t,
                    [500.0, 300.0],
                    "Viele Buchstaben, und noch mehr. ".repeat(6).trim(),
                );
                if let Some(s) = shape {
                    choose_all(&mut t);
                    t.act(Act::Bend(s));
                }
                t.input(Input::Use(Tool::Hand));
                let first = t.r.document()[0].clone();
                let map = first.place.to(t.r.place());
                let on = t.b.pixel(map.at(first.stroke().points[0].map(f64::from)));
                t.input(Input::Move(on));
                t.frame();
                let from = if bends { t.b.knobs_seen()[0] } else { on };
                t.input(Input::Move(from));
                t.input(Input::Primary(true));
                t.input(Input::Move([from[0] + 90.0, from[1] + 50.0]));
                t.frame();
                let words = text_of(&mut t).content;
                let before = t.all();
                t.b.handle(t.now, Input::Primary(false), &mut t.r).unwrap();
                let waits = t.b.pressed();
                assert_eq!(waits, many == 1, "{shape:?} {bends}");
                match then {
                    // It comes by itself.
                    0 => {
                        let start = Instant::now();
                        while t.b.pressed() {
                            t.frame();
                            assert!(start.elapsed().as_secs() < 20);
                        }
                    }
                    // Somebody saves, or does something else.
                    1 => {
                        let p = t.b.rest().picture(&mut t.r);
                        let saved: Vec<_> = p
                            .strokes
                            .iter()
                            .map(|d| d.stroke().points.clone())
                            .collect();
                        t.input(Input::Use(Tool::Brush));
                        let now: Vec<_> =
                            t.r.document()
                                .iter()
                                .map(|d| d.stroke().points.clone())
                                .collect();
                        assert_eq!(saved, now);
                    }
                    _ => t.input(Input::Use(Tool::Brush)),
                }
                t.input(Input::Use(Tool::Hand));
                assert!(!t.b.pressed());
                let after = t.all();
                assert_ne!(after, before);
                // And all of them say what they belong to.
                let now = text_of(&mut t);
                let all = t.r.document();
                assert!(all.iter().all(|d| {
                    let text = d.stroke().extra().text.as_ref();
                    text.is_some_and(|t| t.content == words && t.form == now.form)
                }));
                t.check();
                t.check_file();
                // It can be taken again at once.
                let first = t.r.document()[0].clone();
                let map = first.place.to(t.r.place());
                t.input(Input::Move(
                    t.b.pixel(map.at(first.stroke().points[0].map(f64::from))),
                ));
                t.frame();
                assert!(
                    !t.b.knobs_seen().is_empty(),
                    "{shape:?} {bends} {many} {then}"
                );
                let twice = |t: &mut Trial| {
                    let from = t.b.knobs_seen()[0];
                    pull(t, from, [from[0] - 30.0, from[1] - 60.0]);
                    while t.b.pressed() {
                        t.frame();
                    }
                };
                twice(&mut t);
                assert_eq!(t.r.document().len(), after.len());
                assert_eq!(text_of(&mut t).content, words);
                t.check();
                t.input(Input::Undo);
                assert_eq!(t.all(), after);
                t.input(Input::Undo);
                assert_eq!(t.all(), before);
                t.check();
                t.input(Input::Redo);
                assert_eq!(t.all(), after);
                after
            };
            let right = run(usize::MAX, 2);
            for then in 0..3 {
                assert!(run(1, then) == right, "{i} {bends} {then}");
            }
        }
    }
}

/// Two clicks on a text put the caret into it, whatever one holds, and nothing else is left of them.
#[test]
fn two_clicks_open_a_text_with_every_tool() {
    let words = "Zweimal klicken, dann schreiben";
    for shape in [None, Some(TextShape::Arc), Some(TextShape::Free)] {
        for tool in [Tool::Hand, Tool::Select, Tool::Arrow, Tool::Brush] {
            let mut t = Trial::large();
            write(&mut t, [700.0, 700.0], words);
            if let Some(s) = shape {
                choose_all(&mut t);
                t.act(Act::Bend(s));
                t.picture();
            }
            let before = t.all();
            let d = t.r.document();
            let on = t.b.pixel(d[d.len() / 2].stroke().points[0].map(f64::from));
            t.input(Input::Use(tool));
            t.tap(on);
            assert!(!t.b.look.typing, "{shape:?} {tool:?}");
            t.drag(&[on, on]);
            assert!(t.b.look.typing, "{shape:?} {tool:?}");
            assert_eq!(t.b.look.tool, Tool::Text);
            let (_, [_, caret]) = t.b.opened.take().expect("a caret");
            assert!(caret > 4 && caret < words.len() - 4, "{caret}");
            t.input(Input::Leave);
            t.picture();
            assert_eq!(t.all(), before, "{shape:?} {tool:?}");
            t.input(Input::Redo);
            assert_eq!(t.all(), before, "{shape:?} {tool:?}");
            // A hand that trembles has clicked, too.
            t.input(Input::Use(tool));
            t.tap(on);
            if tool != Tool::Brush {
                t.drag(&[on, [on[0] + 5.0, on[1] + 4.0]]);
                assert!(t.b.look.typing, "{shape:?} {tool:?}");
                t.input(Input::Leave);
                t.picture();
                assert_eq!(t.all(), before, "{shape:?} {tool:?}");
            }
            if matches!(tool, Tool::Hand | Tool::Select) {
                // Whoever pulls after the first click moves it.
                t.input(Input::Use(tool));
                t.tap(on);
                t.drag(&[on, [on[0] + 90.0, on[1] + 60.0]]);
                assert!(!t.b.look.typing, "{shape:?} {tool:?}");
                assert_ne!(t.all(), before, "{shape:?} {tool:?}");
                t.input(Input::Undo);
            }
            if tool == Tool::Brush {
                t.input(Input::Undo);
            }
            assert_eq!(t.all(), before, "{shape:?} {tool:?}");
            // Beside it, two clicks are two clicks.
            t.input(Input::Use(tool));
            let beside = [1500.0, 1200.0];
            t.tap(beside);
            t.drag(&[beside, beside]);
            assert!(!t.b.look.typing);
            let dots = if tool == Tool::Brush { 2 } else { 0 };
            assert_eq!(t.all().len(), before.len() + dots);
            t.check();
        }
    }
}

/// Who wants to bend a text by its dots gets the hand and sees them. The text has not moved yet, and where one does not
/// pull, its line stays.
#[test]
fn a_text_is_bent_freely_by_its_dots() {
    let mut t = Trial::large();
    t.input(Input::Use(Tool::Text));
    t.tap([400.0, 700.0]);
    typed(&mut t, "Diese Zeile biegt man ganz frei, Punkt für Punkt");
    let plain = seen(&mut t);
    t.act(Act::Bend(TextShape::Free));
    t.frame();
    assert!(!t.b.look.typing && t.b.look.tool == Tool::Hand);
    let now = seen(&mut t);
    (0..4).for_each(|i| assert!((now[i] - plain[i]).abs() < 1.0, "{now:?} {plain:?}"));
    save(&mut t, "free_0");
    let all = t.b.knobs_seen();
    assert!(all.len() > 5, "{}", all.len());
    let mut bent: Vec<P> = Vec::new();
    for (k, (i, by)) in [(1, -130.0), (3, 150.0), (6, -150.0)]
        .into_iter()
        .enumerate()
    {
        let all = t.b.knobs_seen();
        let from = all[i];
        pull(&mut t, from, [from[0], from[1] + by]);
        t.input(Input::Move([from[0], from[1] + by]));
        t.frame();
        save(&mut t, &format!("free_{}", k + 1));
        t.check();
        // What was bent before is still there.
        bent.push([from[0], from[1] + by]);
        let all = t.r.document();
        let all = all.iter().flat_map(|d| d.stroke().points.clone());
        let all: Vec<P> = all.map(|p| t.b.pixel(p.map(f64::from))).collect();
        for p in &bent {
            let near = all.iter().map(|q| (p[0] - q[0]).hypot(p[1] - q[1]));
            let near = near.fold(f64::MAX, f64::min);
            assert!(near < 30.0, "after {k}: {near} px from {p:?}");
        }
    }
    // Pressed again, it keeps its line.
    let form = text_of(&mut t).form;
    choose_all(&mut t);
    t.act(Act::Bend(TextShape::Free));
    assert_eq!(text_of(&mut t).form, form);
    assert!(t.b.look.tool == Tool::Hand && !t.b.knobs_seen().is_empty());
}

/// Each letter with the color it has on the canvas, as one letter: the first one that is there is `a`, and so on.
fn colors(t: &mut Trial) -> String {
    let all = t.r.document();
    let all = all.iter().filter(|d| d.stroke().extra().card.is_none());
    let mut seen: Vec<[u8; 4]> = Vec::new();
    let mut out = String::new();
    for d in all {
        let c = d.stroke().color;
        let i = seen.iter().position(|s| *s == c).unwrap_or_else(|| {
            seen.push(c);
            seen.len() - 1
        });
        out.push((b'a' + i as u8) as char);
    }
    out
}

/// Where a letter stands on the screen.
fn letter(t: &mut Trial, i: usize) -> P {
    let d = t.r.document();
    let s = d[i].stroke();
    let at =
        |k: usize| s.points.iter().map(|p| f64::from(p[k])).sum::<f64>() / s.points.len() as f64;
    t.b.pixel([at(0), at(1)])
}

/// What is marked with the pointer gets another color, and only that. It stays like this while somebody writes around it, bends the
/// text, makes a card of it and opens all that again.
#[test]
fn a_part_of_a_text_has_its_own_color() {
    for shape in [None, Some(TextShape::Arc), Some(TextShape::Spiral)] {
        let mut t = Trial::large();
        // One stroke for each letter.
        t.input(Input::Use(Tool::Text));
        t.tap([700.0, 700.0]);
        typed(&mut t, "cos soc scoso");
        if let Some(s) = shape {
            t.act(Act::Bend(s));
        }
        t.frame();
        assert_eq!(colors(&mut t), "aaaaaaaaaaa", "{shape:?}");
        // Two taps mark a word.
        let on = letter(&mut t, 4);
        t.tap(on);
        t.drag(&[on, on]);
        assert_eq!(t.b.opened.take().unwrap().1, [4, 7], "{shape:?}");
        save(&mut t, &format!("marked_{}", shape.is_some()));
        let pen = t.b.settings.pens[crate::settings::LETTERS].color;
        t.input(Input::Color(1));
        assert_eq!(colors(&mut t), "aaabbbaaaaa", "{shape:?}");
        assert_eq!(t.b.settings.pens[crate::settings::LETTERS].color, pen);
        assert_ne!(t.b.look.current(), Some(pen));
        t.b.typed_is_right(&t.r);
        // Written in front of it, and in it.
        typed(&mut t, "so cos scoc scoso");
        assert_eq!(colors(&mut t), "aaaaabbbbaaaaa", "{shape:?}");
        t.b.typed_is_right(&t.r);
        t.input(Input::Leave);
        t.picture();
        save(&mut t, &format!("inked_{shape:?}"));
        t.check();
        t.check_file();
        // It is pulled from one letter to another.
        t.input(Input::Use(Tool::Hand));
        let (a, b) = (letter(&mut t, 11), letter(&mut t, 13));
        t.tap(a);
        t.drag(&[a, a]);
        assert!(t.b.look.typing);
        t.now += Duration::from_secs(1);
        t.drag(&[a, b]);
        let (_, [from, to]) = t.b.opened.take().unwrap();
        assert!(from >= 13 && to > from, "{shape:?} {from} {to}");
        t.input(Input::Color(3));
        let now = colors(&mut t);
        assert!(now.starts_with("aaaaabbbbaa") && now.contains('c'), "{now}");
        t.input(Input::Leave);
        // That was one step, and can be taken back.
        t.input(Input::Undo);
        assert_eq!(colors(&mut t), "aaaaabbbbaaaaa", "{shape:?}");
        t.input(Input::Redo);
        assert_eq!(colors(&mut t), now);
        t.input(Input::Undo);
        // Another form, and moved.
        choose_all(&mut t);
        t.act(Act::Bend(TextShape::Wave));
        assert_eq!(colors(&mut t), "aaaaabbbbaaaaa", "{shape:?}");
        t.input(Input::Use(Tool::Hand));
        let on = letter(&mut t, 2);
        t.input(Input::Move(on));
        t.frame();
        let dot = t.b.knobs_seen()[1];
        pull(&mut t, dot, [dot[0] + 20.0, dot[1] - 90.0]);
        assert_eq!(colors(&mut t), "aaaaabbbbaaaaa", "{shape:?}");
        // Nothing marked is all of it, but larger letters keep what they have.
        let on = letter(&mut t, 2);
        t.tap(on);
        t.drag(&[on, on]);
        t.input(Input::Width(true));
        assert_eq!(colors(&mut t), "aaaaabbbbaaaaa", "{shape:?}");
        t.input(Input::Color(2));
        assert_eq!(colors(&mut t), "aaaaaaaaaaaaaa", "{shape:?}");
        t.input(Input::Undo);
        // On a card as well.
        choose_all(&mut t);
        t.act(Act::IntoCards);
        assert_eq!(colors(&mut t), "aaaaabbbbaaaaa", "{shape:?}");
        let on = letter(&mut t, 3);
        t.input(Input::Use(Tool::Hand));
        t.tap(on);
        t.drag(&[on, on]);
        assert!(t.b.look.card);
        typed(&mut t, "so cos scoc scoso cc\nso");
        assert_eq!(colors(&mut t), "aaaaabbbbaaaaaaaaa", "{shape:?}");
        t.input(Input::Leave);
        t.check();
        t.check_file();
    }
}

/// A copy shares its words with the text that it is from. One of them is bent, and the file keeps how each of them looks.
#[test]
fn only_the_copy_is_bent() {
    for shape in [TextShape::Arc, TextShape::Wave, TextShape::Circle] {
        let mut t = Trial::large();
        t.input(Input::Use(Tool::Text));
        t.tap([500.0, 500.0]);
        t.act(Act::Type("Hallo Welt".into(), 10, 10));
        t.act(Act::EndTyping);
        t.input(Input::Use(Tool::Select));
        t.input(Input::All);
        t.input(Input::Copy);
        t.input(Input::Paste(true));
        t.act(Act::Bend(shape));
        t.frame();
        let forms = |all: &[Drawn]| -> Vec<bool> {
            let texts = all.iter().filter_map(|d| d.stroke().extra().text.clone());
            texts.map(|t| t.form.is_some()).collect()
        };
        let now = forms(&t.r.document());
        assert!(now.contains(&true) && now.contains(&false), "{shape:?}");
        t.check_file();
    }
}
