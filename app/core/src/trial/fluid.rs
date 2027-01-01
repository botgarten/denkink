//! How long the frames take in which somebody does something with long texts, without a window but as large as one.
//!
//!     cargo test --release -p denkink-core --lib fluid -- --ignored --nocapture

use super::*;
use crate::board::TextShape;
use bench_core::{Form, Spiral};

/// All of a large notebook.
const SCREEN: [u32; 2] = [3456, 2234];

/// What one frame took: what the board did, what the renderer prepared, and all of it with the GPU. And whether everything
/// on the screen was as it should be.
struct Took {
    board: f64,
    draw: f64,
    whole: f64,
    sharp: bool,
}

fn step(t: &mut Trial, all: impl IntoIterator<Item = Input>) -> Took {
    t.now += Duration::from_millis(8);
    let start = Instant::now();
    t.b.clock(t.now);
    for e in all {
        t.b.handle(t.now, e, &mut t.r).unwrap();
    }
    t.b.tick(t.now, &mut t.r);
    t.b.let_others(&mut t.r);
    t.b.travel(&mut t.r);
    t.b.show_live(&mut t.r).unwrap();
    t.b.scene(&t.r);
    let board = start.elapsed();
    let sharp = t.r.frame(t.b.cam).unwrap().sharp;
    let draw = start.elapsed();
    t.r.finish();
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    Took {
        board: ms(board),
        draw: ms(draw - board),
        whole: ms(start.elapsed()),
        sharp,
    }
}

fn say(what: &str, all: &[Took]) -> f64 {
    let of = |f: fn(&Took) -> f64| {
        let mut v: Vec<f64> = all.iter().map(f).collect();
        v.sort_by(f64::total_cmp);
        [0.5, 0.99, 1.0].map(|q| v[(q * (v.len() - 1) as f64) as usize])
    };
    let (board, draw, whole) = (of(|t| t.board), of(|t| t.draw), of(|t| t.whole));
    let blurred = all.iter().filter(|t| !t.sharp).count();
    println!(
        "  {what:22} whole {:6.2} {:6.2} {:6.2}   board {:6.2} {:6.2}   renderer {:6.2} {:6.2}   not ready {blurred:3} of {}",
        whole[0],
        whole[1],
        whole[2],
        board[0],
        board[1],
        draw[0],
        draw[1],
        all.len()
    );
    whole[1]
}

/// Frames until everything is there and nothing is in the hand, at most. As often as on a screen, because something may be
/// made beside them.
fn rest(t: &mut Trial) -> Vec<Took> {
    let mut all = Vec::new();
    while all.last().is_none_or(|t: &Took| !t.sharp) || t.b.pressed() {
        let start = Instant::now();
        all.push(step(t, []));
        assert!(all.len() < 400, "it never ends");
        std::thread::sleep(Duration::from_micros(8300).saturating_sub(start.elapsed()));
    }
    all
}

fn long_text(t: &mut Trial, letters: usize) {
    let words = "Людмила, где моя чашка? Это для друга, und noch ein Satz. ";
    let all: String = words.chars().cycle().take(letters).collect();
    t.input(Input::Use(Tool::Text));
    t.tap([300.0, 160.0]);
    typed(t, all.trim());
    t.input(Input::Leave);
    rest(t);
}

/// Looking around in a text, and writing at its end.
fn around(t: &mut Trial) {
    let go = |k: i32| Input::Scroll([if k / 60 % 2 == 0 { 9.0 } else { -9.0 }, -7.0]);
    let all: Vec<Took> = (0..120).map(|k| step(t, [go(k)])).collect();
    say("pan", &all);
    (0..120).for_each(|k| {
        step(t, [Input::Scroll([0.0, if k < 120 { 7.0 } else { 0.0 }])]);
    });
    let zoom = |k: i32| Input::Wheel(if k / 60 % 2 == 0 { -0.3 } else { 0.3 });
    t.input(Input::Move([900.0, 600.0]));
    let all: Vec<Took> = (0..240).map(|k| step(t, [zoom(k)])).collect();
    say("zoom", &all);
    t.input(Input::Use(Tool::Text));
    t.tap([306.0, 160.0]);
    assert!(t.b.look.typing);
    let text = t.b.opened.take().expect("its words").0;
    let all: Vec<Took> = (1..40)
        .map(|n| {
            let now = format!("{text}{}", &"abcdefghij".repeat(4)[..n]);
            let act = Act::Type(now.clone(), now.len(), now.len());
            let start = Instant::now();
            t.b.act(act, &mut t.r).unwrap();
            let board = start.elapsed().as_secs_f64() * 1e3;
            let mut took = step(t, []);
            (took.board, took.whole) = (took.board + board, took.whole + board);
            took
        })
        .collect();
    say("write at its end", &all);
    t.input(Input::Leave);
    rest(t);
    t.input(Input::Undo);
    rest(t);
}

fn pull(t: &mut Trial, what: &str, from: P, by: P) {
    t.input(Input::Move(from));
    t.frame();
    let begin = step(t, [Input::Primary(true)]);
    let way = |i: i32| {
        let part = f64::from(i) / 120.0;
        [0, 1].map(|k| from[k] + by[k] * part)
    };
    let all: Vec<Took> = (1..=120).map(|i| step(t, [Input::Move(way(i))])).collect();
    say(what, &all);
    let end = step(t, [Input::Primary(false)]);
    let after = rest(t);
    let most = after.iter().max_by(|a, b| a.whole.total_cmp(&b.whole));
    let most = most.expect("a frame");
    println!(
        "  {:22} press {:.2}, let go {:.2}, then {} frames until all is there, at most {:.2} (board {:.2}, renderer {:.2})",
        "",
        begin.whole,
        end.whole,
        after.len(),
        most.whole,
        most.board,
        most.draw
    );
    let back = step(t, [Input::Undo]);
    let more = rest(t);
    println!(
        "  {:22} taken back {:.2}, then at most {:.2}",
        "",
        back.whole,
        more.iter().map(|t| t.whole).fold(0.0, f64::max)
    );
    step(t, [Input::Redo]);
    rest(t);
    if number("SAY", 0) > 0 {
        let all = after
            .iter()
            .map(|t| format!("{:.1}/{:.1}/{:.1}", t.board, t.draw, t.whole));
        println!("    {}", all.collect::<Vec<_>>().join("  "));
    }
}

#[test]
#[ignore = "prints times"]
fn how_fluid_texts_are() {
    println!("milliseconds: p50, p99 and the most");
    for letters in [200, 1000, 4000, 12_000] {
        let mut t = Trial::with_time([4, 7].map(Duration::from_millis), SCREEN);
        long_text(&mut t, letters);
        println!("{letters} letters, {} strokes", t.r.document().len());
        around(&mut t);
        t.input(Input::Use(Tool::Hand));
        let on = [332.0, 156.0];
        let all: Vec<Took> = (0..120)
            .map(|i| step(&mut t, [Input::Move([on[0] + f64::from(i), on[1]])]))
            .collect();
        say("over it", &all);
        t.input(Input::Move(on));
        t.frame();
        let corner = t.b.knobs_seen()[1];
        pull(&mut t, "bend a corner", corner, [200.0, -60.0]);
        t.input(Input::Undo);
        t.input(Input::Move(on));
        t.frame();
        pull(&mut t, "move it", on, [300.0, 200.0]);
        t.input(Input::Undo);
        rest(&mut t);
        t.input(Input::Use(Tool::Select));
        t.input(Input::All);
        for shape in [TextShape::Wave, TextShape::Spiral] {
            let start = Instant::now();
            t.act(Act::Bend(shape));
            let made = start.elapsed().as_secs_f64() * 1e3;
            println!("  as {shape:?}: {made:.1}, {} frames", rest(&mut t).len());
            t.input(Input::Use(Tool::Hand));
            let first = t.r.document()[0].clone();
            let map = first.place.to(t.r.place());
            let on = t.b.pixel(map.at(first.stroke().points[0].map(f64::from)));
            t.input(Input::Move(on));
            t.frame();
            let knobs = t.b.knobs_seen();
            pull(&mut t, "  pull a dot", knobs[0], [-60.0, -60.0]);
            t.input(Input::Undo);
            rest(&mut t);
            t.input(Input::Use(Tool::Select));
            t.input(Input::All);
        }
        into_the_spiral(&mut t);
    }
}

/// Zooms in around the middle until the last letter is large.
fn into_the_spiral(t: &mut Trial) {
    t.input(Input::Use(Tool::Hand));
    let all = t.r.document();
    let text = all[0].stroke().extra().text.clone().unwrap();
    let Some(Form::Spiral(Spiral { .. })) = text.form.as_deref() else {
        panic!("no spiral")
    };
    let last = all.last().unwrap().clone();
    let mut frames = Vec::new();
    let mut seen = 0.0;
    for _ in 0..4000 {
        let map = last.place.to(t.r.place());
        seen = f64::from(last.stroke().width) * map.scale * t.b.cam.zoom;
        if seen > 4.0 {
            break;
        }
        // Where the last letter is.
        let at = t.b.pixel(map.at(last.stroke().points[0].map(f64::from)));
        frames.push(step(t, [Input::Move(at), Input::Wheel(0.5)]));
    }
    say("into the spiral", &frames);
    println!(
        "  {:22} the last letter is {seen:.3} px wide after {} frames, at depth {} of {}",
        "",
        frames.len(),
        t.r.place().depth,
        last.place.depth
    );
}

/// Again and again the same, for somebody who looks with a profiler: LOOP is move, bend, shape or write.
#[test]
#[ignore = "for a profiler"]
fn again_and_again() {
    let what = std::env::var("LOOP").unwrap_or("move".into());
    let mut t = Trial::large();
    long_text(&mut t, number("LETTERS", 4000) as usize);
    if std::env::var("SPIRAL").is_ok() {
        t.input(Input::Use(Tool::Select));
        t.input(Input::All);
        t.act(Act::Bend(TextShape::Spiral));
    }
    t.input(Input::Use(Tool::Hand));
    rest(&mut t);
    let first = t.r.document()[0].clone();
    let on = t.b.pixel(first.stroke().points[0].map(f64::from));
    let begin = Instant::now();
    let mut times: Vec<f64> = Vec::new();
    if what == "write" {
        t.input(Input::Use(Tool::Text));
        t.tap([on[0], on[1]]);
        let mut text = t.r.document()[0]
            .stroke()
            .extra()
            .text
            .as_ref()
            .unwrap()
            .content
            .to_string();
        while begin.elapsed().as_secs_f64() < 5.0 {
            text.push('a');
            let start = Instant::now();
            typed(&mut t, &text);
            times.push(start.elapsed().as_secs_f64() * 1e3);
            if text.ends_with("aaaaaa") {
                text.truncate(text.len() - 6);
                text.push(' ');
            }
        }
    }
    while begin.elapsed().as_secs_f64() < 5.0 {
        t.input(Input::Use(Tool::Hand));
        let first = t.r.document()[0].clone();
        let map = first.place.to(t.r.place());
        let on = t.b.pixel(map.at(first.stroke().points[0].map(f64::from)));
        t.input(Input::Move(on));
        t.frame();
        let from = if what == "bend" {
            let knobs = t.b.knobs_seen();
            assert!(!knobs.is_empty(), "{} times, {on:?}", times.len());
            knobs[0]
        } else {
            [on[0], on[1]]
        };
        t.input(Input::Move(from));
        step(&mut t, [Input::Primary(true)]);
        let far = 1.0 + (times.len() % 40) as f64;
        step(
            &mut t,
            [Input::Move([from[0] - 50.0 - far, from[1] + 40.0])],
        );
        if what == "shape" {
            t.input(Input::Cancel);
            t.input(Input::Use(Tool::Select));
            t.input(Input::All);
            let start = Instant::now();
            t.act(Act::Bend(TextShape::Wave));
            times.push(start.elapsed().as_secs_f64() * 1e3);
        } else {
            let end = step(&mut t, [Input::Primary(false)]).whole;
            let after = rest(&mut t).into_iter().map(|t| t.whole);
            times.push(after.fold(end, f64::max));
        }
        // Without it, every form is a new one.
        if std::env::var("KEEP").is_err() {
            t.input(Input::Undo);
        }
        t.said.clear();
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{what}: {} times, p50 {:.2}, most {:.2}, {} worlds",
        times.len(),
        times[times.len() / 2],
        times[times.len() - 1],
        t.r.world_count()
    );
}
