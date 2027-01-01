//! Several copies of a drawing, and people who draw over real connections.

use super::*;

/// Whatever several people do at the same time, whatever is late, and whoever is away for a while: in the end all
/// have the same drawing, and everybody sees what they have.
#[test]
fn all_copies_become_the_same() {
    let first = number("TRIAL_SEED", 1);
    let (mut messages, mut images, mut grown, mut held) = (0, 0, 0, 0);
    for seed in first..first + number("TRIALS", 3) {
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut t = Trial::new();
        if let Ok(f) = std::env::var("TRIAL_FILE") {
            t.open(std::path::Path::new(&f));
        }
        (0..6).for_each(|_| anything(&mut t, &mut d));
        t.settle();
        let mut g = Together::new(t, 3);
        if seed % 2 == 0 {
            g.all.iter_mut().for_each(|t| t.b.many = 1);
        }
        g.check(seed);
        for step in 0..number("TRIAL_STEPS", 25) {
            let i = d.next(3) as usize;
            g.all[i].said.push(format!("-- step {step}"));
            if d.next(3) == 0 {
                anything(&mut g.all[i], &mut d);
            } else {
                something_there(&mut g.all[i], &mut d);
            }
            g.send();
            for _ in 0..d.next(6) {
                messages += usize::from(g.deliver(d.next(2) as usize, d.next(2) == 0));
                let i = d.next(3) as usize;
                g.all[i].frame();
            }
            match d.next(12) {
                0 => g.cut(d.next(2) as usize),
                1 | 2 => g.mend(d.next(2) as usize),
                _ => {}
            }
            if d.next(6) == 0 {
                g.settle();
                g.check(seed);
            }
        }
        g.settle();
        g.check(seed);
        images += g.images;
        grown += g.grown;
        held += g.held;
        for t in &mut g.all {
            // Of a stroke that was given up, that may have been lost.
            t.words = None;
            t.now += Duration::from_secs(6);
            t.frame();
            t.now += Duration::from_secs(2);
            t.frame();
            assert_eq!(t.b.growing(), [], "seed {seed}");
            assert_eq!(t.b.in_other_hands(), [], "seed {seed}");
            t.all();
            t.check();
            t.check_file();
        }
    }
    println!(
        "{messages} messages, {images} images, {grown} strokes seen while they were drawn, {held} while they were held"
    );
}

/// Where something is on the screen, once the view has gone there.
fn look_at(t: &mut Trial, g: Id) -> Option<P> {
    let all = t.b.rest().picture(&mut t.r).strokes;
    let of = |d: &&Drawn| d.stroke().extra().group == g && d.stroke().extra().text.is_some();
    let ids: Vec<Id> = all.iter().filter(of).map(Drawn::id).collect();
    let place = t.r.place().clone();
    let [x, y, right, bottom] = t.b.box_at(&ids, &place, &t.r)?;
    let middle = [(x + right) / 2.0, (y + bottom) / 2.0];
    let px = |p: P| [0, 1].map(|i| (p[i] - t.b.cam.center[i]) * t.b.cam.zoom + t.b.size[i] / 2.0);
    let at = px(middle);
    let seen = (0..2).all(|i| at[i] > 60.0 && at[i] < t.b.size[i] - 60.0);
    seen.then_some(at)
}

/// Three have the same few cards and work on them without seeing what the others do at the moment.
#[test]
fn nothing_is_left_of_a_card_that_two_change() {
    let first = number("TRIAL_SEED", 1);
    let mut did = [0; 6];
    for seed in first..first + number("TRIALS", 4) {
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut t = Trial::new();
        let spots = [
            [200.0, 200.0],
            [800.0, 200.0],
            [200.0, 550.0],
            [800.0, 550.0],
        ];
        for (i, at) in spots.iter().enumerate() {
            t.input(Input::Use(if i == 3 { Tool::Text } else { Tool::Card }));
            t.tap(*at);
            let say = format!("Karte {i}\nmit Text");
            t.act(Act::Type(say.clone(), 0, say.len()));
            t.act(Act::EndTyping);
        }
        t.settle();
        let mut g = Together::new(t, 3);
        g.all.iter_mut().for_each(|t| t.b.look.tool = Tool::Select);
        for _ in 0..number("TRIAL_STEPS", 8) {
            // Each of them does one or two things.
            for i in 0..3 {
                for _ in 0..1 + d.next(2) {
                    let t = &mut g.all[i];
                    let all = t.b.rest().picture(&mut t.r).strokes;
                    let mut groups: Vec<Id> = Vec::new();
                    for d in &all {
                        let e = d.stroke().extra();
                        if e.text.is_some() && e.group.is_some() && !groups.contains(&e.group) {
                            groups.push(e.group);
                        }
                    }
                    if groups.is_empty() {
                        continue;
                    }
                    let any = |d: &mut Dice| groups[d.next(groups.len().min(3) as u64) as usize];
                    let (one, two) = (any(&mut d), any(&mut d));
                    let (Some(a), Some(b)) = (look_at(t, one), look_at(t, two)) else {
                        continue;
                    };
                    let what = d.next(12);
                    t.said.push(format!("-- {what} at {one} {two}"));
                    match what {
                        0..=3 => {
                            t.input(Input::Use(Tool::Text));
                            t.tap(a);
                            let say = [
                                "Ja",
                                "Nein, viel mehr als das\nund noch\neine Zeile",
                                "x\ny",
                            ];
                            let say = say[d.next(3) as usize];
                            t.act(Act::Type(say.into(), 0, say.len()));
                            t.act(Act::EndTyping);
                            did[0] += 1;
                        }
                        4..=6 => {
                            t.input(Input::Use(Tool::Hand));
                            t.drag(&[a, [a[0] + d.next(300) as f64 - 150.0, a[1] + 40.0]]);
                            did[1] += 1;
                        }
                        7 => {
                            t.input(Input::Use(Tool::Select));
                            t.tap(a);
                            t.input(Input::Delete);
                            did[2] += 1;
                        }
                        8 | 9 if one != two => {
                            t.input(Input::Use(Tool::Arrow));
                            t.drag(&[a, b]);
                            did[3] += 1;
                        }
                        10 => {
                            t.input(Input::Undo);
                            did[4] += 1;
                        }
                        _ => {
                            t.input(Input::Use(Tool::Select));
                            t.tap(a);
                            t.input([Input::Color(3), Input::Front(true)][d.next(2) as usize]);
                            did[5] += 1;
                        }
                    }
                }
            }
            if d.next(3) == 0 {
                (0..2).for_each(|l| g.cut(l));
            }
            g.settle();
            g.check(seed);
            fits_together(&mut g.all[0], seed);
        }
        // The word that a hand is empty may have been lost.
        let t = &mut g.all[2];
        for wait in [6, 2] {
            t.now += Duration::from_secs(wait);
            t.frame();
        }
        t.check();
    }
    println!("{did:?}");
}

/// No text without some of its letters, no card without its paper, and no arrow that points at nothing.
fn fits_together(t: &mut Trial, seed: u64) {
    let all = t.b.rest().picture(&mut t.r).strokes;
    let mut groups: HashMap<Id, Vec<&Drawn>> = HashMap::new();
    for d in &all {
        groups.entry(d.stroke().extra().group).or_default().push(d);
    }
    let said = || {
        let said = t.said.iter().filter(|s| !s.starts_with("Move"));
        said.cloned().collect::<Vec<_>>().join(" ")
    };
    for (g, own) in groups.iter().filter(|g| g.0.is_some()) {
        let mut texts: Vec<(&bench_core::Text, usize)> = Vec::new();
        for text in own.iter().filter_map(|d| d.stroke().extra().text.as_ref()) {
            match texts.iter_mut().find(|t| t.0 == text) {
                Some(t) => t.1 += 1,
                None => texts.push((text, 1)),
            }
        }
        for (text, n) in &texts {
            let all = crate::board::letters_in(text);
            let known = || t.b.shared.as_ref().unwrap().merge.say(*g);
            assert!(
                *n == all,
                "seed {seed}: {n} of {all} of {text:?} in {g}\n{}",
                known()
            );
        }
        let cards = own
            .iter()
            .filter(|d| d.stroke().extra().card.is_some())
            .count();
        let good = if cards > 0 {
            texts.len() <= 2
        } else {
            texts.len() <= 1
        };
        assert!(
            good,
            "seed {seed}: {texts:?} in {g}\n{}",
            t.b.shared.as_ref().unwrap().merge.say(*g) + &said()
        );
    }
    for d in &all {
        let Some(a) = d.stroke().extra().arrow else {
            continue;
        };
        for (g, tip) in [(a.from, 0), (a.to, 1)]
            .into_iter()
            .filter(|e| e.0.is_some())
        {
            let own = groups.get(&g);
            assert!(
                own.is_some(),
                "seed {seed}: an arrow {} at nothing {g}\n{}\n{}",
                d.id(),
                t.b.shared.as_ref().unwrap().merge.say(g),
                said()
            );
            let ids: Vec<Id> = own.unwrap().iter().map(|d| d.id()).collect();
            let b = t.b.box_at(&ids, &d.place, &t.r).unwrap();
            let p = d.stroke().points[tip].map(f64::from);
            let away = (0..2).map(|i| (b[i] - p[i]).max(p[i] - b[i + 2]).max(0.0));
            let away = away.fold(0.0, f64::max);
            assert!(
                away < 60.0,
                "seed {seed}: {} is {away} away from {g}\n{}",
                d.id(),
                said()
            );
        }
    }
}

/// Over a real line: come in, draw at both ends, an image, another guest, and going away.
#[test]
fn people_meet_at_one_drawing() {
    let mut t = Trial::new();
    text(&mut t, [200.0, 200.0], "Hallo 🎄");
    t.drag(&[[300.0, 500.0], [600.0, 520.0], [500.0, 700.0]]);
    let mut m = Meeting::new(t, "Mia");
    m.come("Ben", 7);
    m.let_in("Ben");
    m.until("same drawing", Meeting::same);
    let strokes = |m: &mut Meeting, i: usize| m.all[i].0.r.document().len();
    assert_eq!(strokes(&mut m, 0), strokes(&mut m, 1));
    // Each sees the other sitting there.
    m.until("seats", |m| {
        let names = |t: &Trial| t.b.seated().map(|s| s.2.to_string()).collect::<Vec<_>>();
        names(&m.all[0].0) == ["Ben"] && names(&m.all[1].0) == ["Mia"]
    });
    let before = strokes(&mut m, 0);
    m.all[1].0.input(Input::Use(Tool::Brush));
    m.all[1].0.drag(&[[100.0, 100.0], [200.0, 400.0]]);
    m.all[0].0.input(Input::Move([640.0, 300.0]));
    m.all[0].0.act(Act::Image(screenshot(400, 300), true));
    m.until("both changes", |m| {
        m.all
            .iter_mut()
            .all(|a| a.0.r.document().len() == before + 2)
            && m.same()
    });
    // Another one, with the number of the first guest: a computer that was copied.
    m.come("Kim", 7);
    m.let_in("Kim");
    m.until("same drawing for all", |m| m.same());
    let mut numbers: Vec<u64> = m.all.iter().map(|a| a.0.b.number()).collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), 3);
    m.all[2].0.input(Input::Use(Tool::Brush));
    m.all[2].0.drag(&[[700.0, 100.0], [900.0, 400.0]]);
    m.until("what Kim drew", |m| {
        m.all
            .iter_mut()
            .all(|a| a.0.r.document().len() == before + 3)
            && m.same()
    });
    m.until("pointers", |m| {
        let t = &m.all[1].0;
        t.b.seated()
            .filter(|s| t.b.points_at(s.0).is_some())
            .count()
            == 2
    });
    // One leaves, and then the drawing is not shared any more.
    drop(m.all.remove(2));
    m.until("Kim gone", |m| m.all[1].0.b.seated().count() == 1);
    let (t, s) = m.all.remove(0);
    drop(s);
    m.until("end", |m| {
        m.all[0].0.said.contains(&"over Over".to_string())
    });
    drop(t);
}

/// Others see a stroke while it is drawn, and it never flickers when it is done.
#[test]
fn others_see_how_one_draws() {
    let mut m = Meeting::new(Trial::new(), "Mia");
    for (i, name) in ["Ben", "Kim"].into_iter().enumerate() {
        m.come(name, 7 + i as u64);
        m.let_in(name);
    }
    m.until("seats", |m| {
        m.all.iter().all(|a| a.0.b.seated().count() == 2)
    });
    let count = |m: &mut Meeting| -> Vec<usize> {
        let all = m.all.iter_mut();
        all.map(|a| a.0.r.document().len()).collect()
    };
    let say = |m: &mut Meeting, i: usize, e: Input| {
        let (t, _) = &mut m.all[i];
        t.b.handle(Instant::now(), e, &mut t.r).unwrap();
        m.frame();
    };
    let ink = |t: &Trial, p: P| at(&t.r.read_pixels().unwrap(), p)[1] < 120;
    let grows = |m: &Meeting, i: usize| m.all[i].0.b.growing();
    // The host, and a guest whose strokes the host passes on.
    for (from, tool, nib) in [
        (1, Tool::Brush, Nib::Pen),
        (0, Tool::Brush, Nib::Pen),
        (2, Tool::Brush, Nib::Marker),
        (2, Tool::Arrow, Nib::Pen),
    ] {
        let others: Vec<usize> = (0..3).filter(|i| *i != from).collect();
        let before = count(&mut m);
        let y = 100.0 + 120.0 * before[0] as f64;
        // Straight, because on a slow computer the pen rests for so long that a neat shape is made of it.
        let way = |i: u32| [100.0 + f64::from(i) * 8.0, y];
        say(&mut m, from, Input::Use(tool));
        if tool == Tool::Brush {
            say(&mut m, from, Input::Nib(nib));
        }
        say(&mut m, from, Input::Move(way(0)));
        say(&mut m, from, Input::Primary(true));
        (1..60).for_each(|i| say(&mut m, from, Input::Move(way(i))));
        let dark = way(30);
        let level = nib == Nib::Marker;
        let seen = |t: &Trial, p: P| match level {
            true => at(&t.r.read_pixels().unwrap(), p).iter().any(|v| *v < 215),
            false => ink(t, p) || ink(t, [p[0], p[1] + 2.0]) || ink(t, [p[0], p[1] - 2.0]),
        };
        for &i in &others {
            m.until("the stroke in the making", |m| {
                let all = grows(m, i);
                let last = all
                    .first()
                    .and_then(|g| g.1.points.iter().map(|p| p[0]).reduce(f32::max));
                last.is_some_and(|x| (f64::from(x) - (way(59)[0] + 640.0)).abs() < 1200.0)
                    && seen(&m.all[i].0, dark)
            });
        }
        assert!(others.iter().all(|i| m.all[*i].0.b.blank.is_none()));
        // It is not a part of any drawing.
        assert_eq!(count(&mut m), before);
        assert!(
            m.all
                .iter_mut()
                .all(|a| a.0.b.rest().picture(&mut a.0.r).strokes.len() == before[0])
        );
        // A pen that rests is not forgotten.
        let start = Instant::now();
        while start.elapsed().as_millis() < 400 {
            m.frame();
        }
        assert!(others.iter().all(|i| grows(&m, *i).len() == 1));
        let id = grows(&m, others[0])[0].0;
        say(&mut m, from, Input::Primary(false));
        for k in 0.. {
            m.frame();
            for &i in &others {
                assert!(seen(&m.all[i].0, dark), "gone at {i} after {k} frames");
            }
            let there = count(&mut m).iter().all(|n| *n == before[0] + 1);
            if there && others.iter().all(|i| grows(&m, *i).is_empty()) {
                break;
            }
            assert!(k < 2000);
        }
        m.until("the same", Meeting::same);
        // It has the name that it had while it was drawn.
        let (t, _) = &m.all[others[0]];
        assert!(t.b.find_shown(id, &t.r).is_some());
        // Nobody has to be told that it is new.
        let (t, _) = &mut m.all[others[1]];
        assert_eq!(t.b.scene(&t.r).shines, []);
        for &i in &others {
            assert!(seen(&m.all[i].0, dark));
        }
    }
    // One that is given up goes everywhere, long before anybody would stop to wait.
    let draw = |m: &mut Meeting, i: usize| {
        say(m, i, Input::Use(Tool::Brush));
        say(m, i, Input::Nib(Nib::Pen));
        say(m, i, Input::Move([900.0, 100.0]));
        say(m, i, Input::Primary(true));
        (1..30).for_each(|k| say(m, i, Input::Move([900.0, 100.0 + f64::from(k) * 9.0])));
    };
    let before = count(&mut m);
    draw(&mut m, 1);
    m.until("a stroke", |m| {
        [0, 2].iter().all(|i| grows(m, *i).len() == 1)
    });
    say(&mut m, 1, Input::Cancel);
    let start = Instant::now();
    m.until("its end", |m| {
        [0, 2].iter().all(|i| grows(m, *i).is_empty())
    });
    assert!(start.elapsed().as_secs() < 2);
    // A rough line that becomes a neat one.
    draw(&mut m, 2);
    m.until("a neat shape", |m| {
        [0, 1].iter().all(|i| {
            grows(m, *i)
                .first()
                .is_some_and(|g| g.1.points.len() == 2 && !g.1.handles.is_empty())
        })
    });
    say(&mut m, 2, Input::Primary(false));
    m.until("one more", |m| {
        m.same() && count(m)[0] == before[0] + 1 && [0, 1].iter().all(|i| grows(m, *i).is_empty())
    });
    // Somebody leaves while they draw.
    draw(&mut m, 2);
    m.until("a stroke", |m| {
        [0, 1].iter().all(|i| grows(m, *i).len() == 1)
    });
    drop(m.all.remove(2));
    m.until("nothing of it", |m| {
        [0, 1].iter().all(|i| grows(m, *i).is_empty())
    });
    assert_eq!(count(&mut m), [before[0] + 1; 2]);
}

/// Others see how a text is bent while it is in the hand, and that it is as before if that is taken back.
#[test]
fn others_see_how_a_text_is_bent() {
    let mut t = Trial::new();
    t.input(Input::Use(Tool::Text));
    t.tap([500.0, 400.0]);
    let words = "Gebogen wird es hier";
    t.act(Act::Type(words.into(), words.len(), words.len()));
    t.input(Input::Leave);
    let first = |t: &mut Trial| {
        let all = t.r.document().into_iter();
        let mut all = all.filter(|d| d.stroke().extra().text.is_some());
        all.next().expect("a letter")
    };
    let on = first(&mut t).stroke().points[0].map(f64::from);
    let mut m = Meeting::new(t, "Mia");
    m.come("Ben", 7);
    m.let_in("Ben");
    m.until("the same", |m| m.same());
    let form = |m: &mut Meeting, i: usize| {
        let d = first(&mut m.all[i].0);
        d.stroke()
            .extra()
            .text
            .as_ref()
            .and_then(|t| t.form.clone())
    };
    for keep in [false, true] {
        {
            let t = &mut m.all[0].0;
            t.input(Input::Use(Tool::Hand));
            let on = t.b.pixel(on);
            t.input(Input::Move(on));
            t.frame();
            let knob = t.b.knobs_seen()[1];
            t.input(Input::Move(knob));
            t.input(Input::Primary(true));
            t.input(Input::Move([knob[0] + 40.0, knob[1] - 90.0]));
        }
        m.until("it bends", |m| form(m, 1).is_some());
        // It is not done here, and not there.
        assert!(form(&mut m, 0).is_none());
        m.all[0].0.input(if keep {
            Input::Primary(false)
        } else {
            Input::Cancel
        });
        m.until("it is let go", |m| m.same() && form(m, 1).is_some() == keep);
    }
}

/// Others see how one writes, erases, moves and bends something, and nothing flickers when it is let go.
#[test]
fn others_see_what_one_does() {
    let mut t = Trial::new();
    let card = |t: &mut Trial, at: P, say: &str| {
        t.input(Input::Use(Tool::Card));
        t.tap(at);
        t.act(Act::Type(say.into(), 0, say.len()));
        t.act(Act::EndTyping);
    };
    card(&mut t, [150.0, 150.0], "One");
    card(&mut t, [150.0, 520.0], "Two");
    t.input(Input::Use(Tool::Arrow));
    t.drag(&[[200.0, 200.0], [200.0, 560.0]]);
    t.input(Input::Use(Tool::Brush));
    t.drag(&[[700.0, 720.0], [1000.0, 720.0]]);
    t.settle();
    let mut m = Meeting::new(t, "Mia");
    for (i, name) in ["Ben", "Kim"].into_iter().enumerate() {
        m.come(name, 7 + i as u64);
        m.let_in(name);
    }
    m.until("seats", |m| {
        m.all.iter().all(|a| a.0.b.seated().count() == 2) && m.same()
    });
    let say = |m: &mut Meeting, i: usize, e: Input| {
        let (t, _) = &mut m.all[i];
        t.b.handle(Instant::now(), e, &mut t.r).unwrap();
        m.frame();
    };
    let act = |m: &mut Meeting, i: usize, a: Act| {
        let (t, _) = &mut m.all[i];
        t.b.act(a, &mut t.r).unwrap();
        m.frame();
    };
    let all = |t: &mut Trial| t.b.rest().picture(&mut t.r).strokes;
    let has = |t: &mut Trial, say: &str| {
        let all = all(t);
        let mut texts = all.iter().filter_map(|d| d.stroke().extra().text.clone());
        texts.any(|t| &*t.content == say)
    };
    // In no frame anything is missing: as dark as before, or nearly so.
    let ink = |t: &Trial| {
        let px = t.r.read_pixels().unwrap();
        px.chunks_exact(4).filter(|p| p[1] < 140).count() as f64
    };
    let steady =
        |m: &mut Meeting, others: [usize; 2], what: &str, is: &dyn Fn(&mut Meeting) -> bool| {
            let mut seen: Vec<Vec<f64>> = others.iter().map(|&i| vec![ink(&m.all[i].0)]).collect();
            let start = Instant::now();
            let mut done = 0;
            while done < 20 {
                m.frame();
                for (seen, &i) in seen.iter_mut().zip(&others) {
                    seen.push(ink(&m.all[i].0));
                }
                done += u32::from(is(m));
                assert!(start.elapsed().as_secs() < patience(), "no {what}");
            }
            // An arrow may become shorter on the way, but nothing is there twice or not at all.
            // For one frame the tiles and the hand show the same, which makes soft edges a little darker.
            for seen in seen {
                let ends = [seen[0], seen[seen.len() - 1]];
                let (least, most) = (ends[0].min(ends[1]) * 0.96, ends[0].max(ends[1]) * 1.08);
                let off = seen.iter().position(|v| !(least..most).contains(v));
                assert_eq!(off, None, "{what}: {seen:?}");
            }
        };
    for (i, others) in [(1, [0, 2]), (0, [1, 2])] {
        m.until("no light of what was before", |m| {
            let dark = |t: &mut Trial| t.b.scene(&t.r).shines.is_empty();
            m.all.iter_mut().all(|a| dark(&mut a.0))
        });
        // Written letter by letter, and not done.
        say(&mut m, i, Input::Use(Tool::Text));
        say(&mut m, i, Input::Move([600.0, 150.0 + 80.0 * i as f64]));
        say(&mut m, i, Input::Primary(true));
        say(&mut m, i, Input::Primary(false));
        let undo = m.all[i].0.b.look.can_undo;
        for text in ["H", "Ha", "Hal", "Hall"] {
            act(&mut m, i, Act::Type(text.into(), text.len(), text.len()));
        }
        assert!(m.all[i].0.b.look.typing);
        m.until("letters", |m| {
            others.iter().all(|&k| has(&mut m.all[k].0, "Hall"))
        });
        act(&mut m, i, Act::Type("Hallo".into(), 5, 5));
        m.until("one more", |m| {
            others.iter().all(|&k| has(&mut m.all[k].0, "Hallo"))
        });
        assert_eq!(m.all[i].0.b.look.can_undo, undo);
        // Nobody is told that it is new as long as they can see it.
        assert!(others.iter().all(|&k| {
            let (t, _) = &mut m.all[k];
            t.b.scene(&t.r).shines.is_empty()
        }));
        act(&mut m, i, Act::EndTyping);
        m.until("the same", Meeting::same);
        // It is one step.
        say(&mut m, i, Input::Undo);
        m.until("nothing of it", |m| {
            m.same() && !has(&mut m.all[others[0]].0, "Hallo")
        });

        // A card is moved, and its arrow follows.
        say(&mut m, i, Input::Use(Tool::Select));
        say(&mut m, i, Input::Move([300.0, 520.0]));
        let place = |m: &mut Meeting, k: usize| {
            let t = &mut m.all[k].0;
            let two = group_of(&all(t), "Two");
            look_at(t, two).unwrap()
        };
        let at = place(&mut m, i);
        for on in [true, false] {
            say(&mut m, i, Input::Move(at));
            say(&mut m, i, Input::Primary(on));
        }
        let keep = i == 1;
        let before: Vec<P> = others.iter().map(|&k| place(&mut m, k)).collect();
        say(&mut m, i, Input::Primary(true));
        for k in 1..=30 {
            say(&mut m, i, Input::Move([at[0] + f64::from(k) * 10.0, at[1]]));
        }
        m.until("the hand", |m| {
            others.iter().all(|&k| {
                let held = m.all[k].0.b.in_other_hands();
                held.len() == 1 && held[0].1 >= 3 && (held[0].2.shift[0] - 300.0).abs() < 1.0
            })
        });
        // It is not in the drawing yet, but one sees it there, and nothing where it was.
        for (&k, was) in others.iter().zip(&before) {
            assert_eq!(place(&mut m, k), *was);
            let (t, _) = &m.all[k];
            let px = t.r.read_pixels().unwrap();
            let dark = |x: f64| {
                (0..60).any(|d| {
                    (0..40).any(|e| {
                        at_px(&px, [x - 30.0 + f64::from(d), was[1] - 20.0 + f64::from(e)]) < 140
                    })
                })
            };
            assert!(dark(was[0] + 300.0) && !dark(was[0]), "at {k}");
        }
        if keep {
            say(&mut m, i, Input::Primary(false));
        } else {
            say(&mut m, i, Input::Cancel);
        }
        steady(&mut m, others, "end of the hand", &|m| {
            others
                .iter()
                .all(|&k| m.all[k].0.b.in_other_hands().is_empty())
        });
        m.until("the same", Meeting::same);
        for (&k, was) in others.iter().zip(&before) {
            let far = place(&mut m, k)[0] - was[0];
            assert!((far - if keep { 300.0 } else { 0.0 }).abs() < 2.0, "{far}");
        }

        // Something is erased, and that is taken back before it is done.
        let count = |m: &mut Meeting, k: usize| all(&mut m.all[k].0).len();
        let before = count(&mut m, i);
        // The arrow to it is not lost meanwhile, although it points at nothing for a moment.
        say(&mut m, i, Input::Parts(false));
        say(&mut m, i, Input::Use(Tool::Eraser));
        let two = group_of(&all(&mut m.all[i].0), "Two");
        let at = place(&mut m, i);
        say(&mut m, i, Input::Move(at));
        say(&mut m, i, Input::Primary(true));
        (1..20).for_each(|k| say(&mut m, i, Input::Move([at[0], at[1] + f64::from(k) * 4.0])));
        m.until("no card", |m| {
            let there = |k: &usize| {
                let all = all(&mut m.all[*k].0);
                all.iter().any(|d| d.stroke().extra().group == two)
            };
            !others.iter().any(there)
        });
        assert!(others.iter().all(|&k| m.all[k].0.b.others_are_at_it()));
        (0..30).for_each(|_| m.frame());
        say(&mut m, i, Input::Cancel);
        m.until("the card", |m| {
            m.same() && others.iter().all(|&k| count(m, k) == before)
        });
        assert!(others.iter().all(|&k| !m.all[k].0.b.others_are_at_it()));

        say(&mut m, i, Input::Parts(true));
        say(&mut m, i, Input::Use(Tool::Eraser));
        say(&mut m, i, Input::Move([850.0, 600.0]));
        say(&mut m, i, Input::Primary(true));
        (0..20).for_each(|k| say(&mut m, i, Input::Move([850.0, 600.0 + f64::from(k) * 10.0])));
        // Its own window erases when it draws a frame.
        m.until("two pieces", |m| {
            others.iter().all(|&k| count(m, k) == before + 1)
        });
        say(&mut m, i, Input::Cancel);
        m.until("all of it", |m| {
            m.same() && others.iter().all(|&k| count(m, k) == before)
        });

        // A line is bent.
        say(&mut m, i, Input::Use(Tool::Hand));
        say(&mut m, i, Input::Move([850.0, 720.0]));
        say(&mut m, i, Input::Primary(true));
        (1..20).for_each(|k| say(&mut m, i, Input::Move([850.0, 720.0 - f64::from(k) * 5.0])));
        m.until("a bent line", |m| {
            others.iter().all(|&k| {
                let (t, _) = &m.all[k];
                let px = t.r.read_pixels().unwrap();
                t.b.in_other_hands().len() == 1
                    && (610..645).any(|y| at_px(&px, [850.0, f64::from(y)]) < 140)
            })
        });
        assert!(others.iter().all(|&k| count(&mut m, k) == before));
        say(&mut m, i, Input::Primary(false));
        m.until("the bent line", |m| {
            m.same()
                && others
                    .iter()
                    .all(|&k| m.all[k].0.b.in_other_hands().is_empty())
        });
        for k in 0..3 {
            let (t, _) = &mut m.all[k];
            t.online = false;
            t.check();
            t.online = true;
        }
        say(&mut m, i, Input::Undo);
        m.until("the straight line", Meeting::same);
    }
    // Somebody leaves with something in their hand: it stays where it was.
    say(&mut m, 2, Input::Use(Tool::Select));
    let two = group_of(&all(&mut m.all[2].0), "Two");
    let at = look_at(&mut m.all[2].0, two).unwrap();
    for on in [true, false, true] {
        say(&mut m, 2, Input::Move(at));
        say(&mut m, 2, Input::Primary(on));
    }
    (1..20).for_each(|k| say(&mut m, 2, Input::Move([at[0], at[1] - f64::from(k) * 5.0])));
    m.until("the hand", |m| {
        (0..2).all(|k| m.all[k].0.b.in_other_hands().len() == 1)
    });
    drop(m.all.remove(2));
    m.until("no hand", |m| {
        (0..2).all(|k| m.all[k].0.b.in_other_hands().is_empty())
    });
    for (t, _) in &mut m.all {
        t.check();
    }
}

fn at_px(px: &[u8], p: P) -> i32 {
    let inside = (0..2).all(|i| p[i] >= 0.0 && p[i] < f64::from(SIZE[i]));
    if inside { at(px, p)[1] } else { 255 }
}

/// The group of the text that says this.
fn group_of(all: &[Drawn], say: &str) -> Id {
    let is = |d: &&Drawn| {
        d.stroke()
            .extra()
            .text
            .as_ref()
            .is_some_and(|t| &*t.content == say)
    };
    all.iter().find(is).unwrap().stroke().extra().group
}

/// People talk while they draw. The host passes on what guests say, but nothing of somebody who is not in.
#[test]
fn people_talk_with_each_other() {
    use crate::link::Sound;
    use crate::talk::tests::Head;
    let tones = [400.0, 700.0, 1100.0, 1700.0];
    let mut heads = Vec::new();
    let mut sound = |m: &mut Meeting, i: usize| {
        let (head, open) = Head::new(tones[i]);
        heads.push(head);
        let (t, s) = m.all.remove(i);
        m.all.insert(i, (t, s.with_sound(open)));
    };
    let mut m = Meeting::new(Trial::new(), "Mia");
    sound(&mut m, 0);
    for (i, name) in ["Ben", "Kim"].into_iter().enumerate() {
        m.come(name, 7 + i as u64);
        sound(&mut m, i + 1);
        // As long as nobody is there, there is nobody to talk with.
        if i == 0 {
            assert!(m.all[0].1.seen().talk.is_none());
        }
        m.let_in(name);
    }
    m.come("Eve", 9);
    sound(&mut m, 3);
    m.until("question", |m| !m.all[0].1.seen().asking.is_empty());
    m.until("others", |m| {
        let others = |s: &crate::session::Session| s.seen().talk.map_or(0, |t| t.others.len());
        m.all[..3].iter().all(|a| others(&a.1) == 2)
    });
    // Nobody speaks before they want to, and nothing is opened for that.
    let wait = |m: &mut Meeting, ms: u128| {
        let start = Instant::now();
        while start.elapsed().as_millis() < ms {
            m.frame();
        }
    };
    wait(&mut m, 300);
    for h in &heads {
        assert_eq!(h.fake.start_count(), 0);
        assert!(tones.iter().all(|t| h.hears(*t) < 0.001));
    }
    // Ben speaks, and both others hear that and see it.
    m.all[1].1.speak(true);
    let level = |m: &Meeting, at: usize, of: &str| {
        let (t, s) = &m.all[at];
        let who = t.b.seated().find(|s| s.2 == of).map(|s| s.0);
        let all = s.seen().talk.unwrap().others;
        let one = all.into_iter().find(|o| Some(o.who) == who).unwrap();
        (one.on, one.level)
    };
    m.until("Ben", |m| {
        [0, 2].iter().all(|i| {
            let (on, loud) = level(m, *i, "Ben");
            on && loud > 1 && heads[*i].hears(tones[1]) > 0.08
        })
    });
    assert!(m.all[1].1.seen().talk.unwrap().own > 1);
    assert_eq!(level(&m, 2, "Mia"), (false, 0));
    // All three at once, and nobody hears themself.
    m.all[0].1.speak(true);
    m.all[2].1.speak(true);
    m.until("all", |m| {
        m.frame();
        (0..3).all(|i| (0..3).all(|j| (heads[i].hears(tones[j]) > 0.08) == (i != j)))
    });
    // Off means that nothing goes out, however loud it is.
    m.all[1].1.speak(false);
    heads[1]
        .loud
        .store(900, std::sync::atomic::Ordering::Relaxed);
    m.until("silence of Ben", |m| {
        level(m, 0, "Ben") == (false, 0) && level(m, 2, "Ben") == (false, 0)
    });
    wait(&mut m, 500);
    for i in [0, 2] {
        assert!(
            heads[i].hears(tones[1]) < 0.001,
            "{}",
            heads[i].hears(tones[1])
        );
        assert!(heads[i].hears(tones[2 - i]) > 0.08);
    }
    // Whoever is not in is not heard and hears nothing, also if they do not ask for it.
    let air = m.all[3].1.air();
    for at in 0..50 {
        let speech = vec![0xf8; 60];
        air.say(&Sound {
            from: 7,
            at,
            speech,
        });
        m.frame();
    }
    assert_eq!(heads[3].fake.start_count(), 0);
    assert!(m.all[3].1.seen().talk.is_none());
    // And nobody speaks for somebody else.
    let air = m.all[1].1.air();
    let mia = m.all[0].0.b.number();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = heard.clone();
    m.all[0]
        .1
        .air()
        .listen(move |s| h.lock().unwrap().push(s.from));
    let speech = vec![1; 60];
    air.say(&Sound {
        from: mia,
        at: 1,
        speech,
    });
    let ben = m.all[1].0.b.number();
    m.until("Ben again", |_| heard.lock().unwrap().contains(&ben));
    assert!(!heard.lock().unwrap().contains(&mia));
    // The line breaks and comes back, and they go on.
    m.all[2].1.pull_the_plug();
    m.until("cut", |m| {
        m.all[2].1.seen().state == crate::session::State::Away
    });
    m.until("line", |m| {
        m.all[2].1.seen().state == crate::session::State::Joined
    });
    wait(&mut m, 700);
    m.until("Mia again", |m| {
        level(m, 2, "Mia").0 && heads[2].hears(tones[0]) > 0.08
    });
    // The last one leaves, and the microphone here is turned off.
    m.all.truncate(1);
    m.until("alone", |m| m.all[0].1.seen().talk.is_none());
    m.come("Lea", 12);
    m.let_in("Lea");
    m.until("off", |m| m.all[0].1.seen().talk.is_some_and(|t| !t.on));
}

/// People see each other in the same way.
#[test]
#[cfg(any(
    target_os = "macos",
    target_os = "android",
    target_os = "linux",
    windows
))]
fn people_see_each_other() {
    use crate::face::tests::{DYES, Eye};
    use crate::link::{Piece, Sight};
    use crate::talk::tests::Head;
    use std::sync::atomic::Ordering::Relaxed;
    let (mut eyes, mut heads) = (Vec::new(), Vec::new());
    let mut sight = |m: &mut Meeting, i: usize| {
        let ((eye, sees), (head, hears)) = (Eye::new(DYES[i]), Head::new(500.0));
        (eyes.push(eye), heads.push(head));
        let (t, s) = m.all.remove(i);
        m.all.insert(i, (t, s.with_sound(hears).with_sight(sees)));
    };
    let mut m = Meeting::new(Trial::new(), "Mia");
    sight(&mut m, 0);
    for (i, name) in ["Ben", "Kim"].into_iter().enumerate() {
        m.come(name, 7 + i as u64);
        sight(&mut m, i + 1);
        m.let_in(name);
    }
    m.come("Eve", 9);
    sight(&mut m, 3);
    m.until("others", |m| {
        let others = |s: &crate::session::Session| s.seen().talk.map_or(0, |t| t.others.len());
        m.all[..3].iter().all(|a| others(&a.1) == 2)
    });
    // Which color one sees of somebody.
    let sees = |m: &Meeting, at: usize, of: &str| {
        let (t, s) = &m.all[at];
        let who = t.b.seated().find(|s| s.2 == of).map(|s| s.0);
        let all = s.seen().talk?.others;
        let view = all.into_iter().find(|o| Some(o.who) == who)?.face?;
        DYES.iter().position(|d| view.shows(*d))
    };
    let wait = |m: &mut Meeting, ms: u128| {
        let start = Instant::now();
        while start.elapsed().as_millis() < ms {
            m.frame();
        }
    };
    // No camera is opened before somebody wants that.
    wait(&mut m, 300);
    assert!(eyes.iter().all(|e| e.opened.load(Relaxed) == 0));
    m.all[1].1.show(true);
    m.until("Ben", |m| {
        sees(m, 0, "Ben") == Some(1) && sees(m, 2, "Ben") == Some(1)
    });
    assert_eq!(sees(&m, 2, "Mia"), None);
    let own = m.all[1].1.seen().talk.unwrap();
    assert!(own.shows && own.face.unwrap().shows(DYES[1]));
    // All of them. Whoever turns it on later is seen as well, and nobody sees themself among the others.
    m.all[0].1.show(true);
    m.all[2].1.show(true);
    let names = ["Mia", "Ben", "Kim"];
    let everybody =
        |m: &Meeting| (0..3).all(|i| (0..3).all(|j| sees(m, i, names[j]) == (i != j).then_some(j)));
    m.until("all", |m| everybody(m));
    // Speech goes on beside that.
    m.all[1].1.speak(true);
    m.until("voice", |_| heads[0].hears(500.0) > 0.08);
    // Off is really off: there is a letter again, and the camera is not in use any more.
    m.all[1].1.show(false);
    m.until("off", |m| {
        let gone = [0, 2].iter().all(|i| sees(m, *i, "Ben").is_none());
        gone && eyes[1].on.load(Relaxed) == 0
    });
    assert!(m.all[1].1.seen().talk.unwrap().face.is_none());
    assert_eq!(sees(&m, 1, "Kim"), Some(2));
    // Again, and quickly on and off.
    for on in [true, false, true, false, true] {
        m.all[1].1.show(on);
    }
    m.until("again", |m| everybody(m) && eyes[1].on.load(Relaxed) == 1);
    // Whoever is not in sees nothing and is not seen.
    assert!(m.all[3].1.seen().talk.is_none());
    m.all[3].1.show(true);
    let piece = |from: u64| Piece {
        from,
        at: 1,
        whole: true,
        part: 0,
        of: 1,
        data: vec![1; 60],
    };
    let heard = Arc::new(Mutex::new(HashSet::new()));
    let h = heard.clone();
    m.all[0].1.air().watch(move |s| {
        if let Sight::Piece(p) = s {
            h.lock().unwrap().insert(p.from);
        }
    });
    let [mia, ben, kim, eve] = [0, 1, 2, 3].map(|i| m.all[i].0.b.number());
    m.all[3].1.air().show(&[piece(ben)]);
    // And nobody shows a face for somebody else.
    m.all[1].1.air().show(&[piece(mia)]);
    wait(&mut m, 500);
    assert_eq!(eyes[3].opened.load(Relaxed), 0);
    assert_eq!(*heard.lock().unwrap(), HashSet::from([ben, kim]));
    assert!(![ben, kim].contains(&eve));
    // The line breaks and comes back.
    m.all[2].1.pull_the_plug();
    m.until("cut", |m| {
        m.all[2].1.seen().state == crate::session::State::Away
    });
    assert!(m.all[2].1.seen().talk.is_none());
    m.until("line", |m| {
        m.all[2].1.seen().state == crate::session::State::Joined
    });
    m.until("Mia again", |m| {
        sees(m, 2, "Mia") == Some(0) && sees(m, 2, "Ben") == Some(1)
    });
    // The last one leaves: nobody is filmed any more, also not once somebody else comes.
    m.all.truncate(1);
    m.until("alone", |m| {
        m.all[0].1.seen().talk.is_none() && eyes[0].on.load(Relaxed) == 0
    });
    m.come("Lea", 12);
    m.let_in("Lea");
    m.until("still off", |m| {
        m.all[0].1.seen().talk.is_some_and(|t| !t.shows)
    });
    assert!(eyes.iter().all(|e| e.on.load(Relaxed) == 0));
}

/// Comes with `DENKINK_INVITATION` into a real window, listens there for `DENKINK_SECONDS`, and says how much came.
/// `DENKINK_FACE=1`: a made-up camera is on as well.
/// `DENKINK_DRAW=1`: draws all the time, and `2`: only from the middle of the time on.
/// `3`: writes, moves and erases instead, one after the other.
/// `DENKINK_TONE`: how loud it whistles in the second half, in thousandths. That tells whether its echo is taken away.
#[test]
#[ignore = "needs a window that shares a drawing"]
fn somebody_comes_and_listens() {
    use crate::talk::tests::Head;
    let of = |key: &str| std::env::var(key).ok();
    let number = |key: &str, or: u32| of(key).and_then(|v| v.parse().ok()).unwrap_or(or);
    let text = of("DENKINK_INVITATION").expect("an invitation");
    let to = crate::link::Invitation::find(&text).unwrap().unwrap();
    let mut t = Trial::new();
    (t.b.settings.me, t.online) = (4711, true);
    let (head, open) = Head::new(600.0);
    head.loud.store(0, std::sync::atomic::Ordering::Relaxed);
    let s = crate::session::Session::join(crate::link::Reach::World, to, None, "Ben", 4711, || {});
    // Shows a made-up face, and says what comes from the other camera without keeping it.
    #[cfg(any(
        target_os = "macos",
        target_os = "android",
        target_os = "linux",
        windows
    ))]
    let (s, eye) = {
        let (eye, sees) = crate::face::tests::Eye::new([90, 200, 110]);
        (s.with_sight(sees), eye)
    };
    let face = number("DENKINK_FACE", 0) > 0;
    let mut m = Meeting {
        all: vec![(t, s.with_sound(open))],
        start: Instant::now(),
    };
    let (seconds, tone) = (number("DENKINK_SECONDS", 20), number("DENKINK_TONE", 0));
    let (mut told, mut whistles) = (0, false);
    let (draw, mut pressed) = (number("DENKINK_DRAW", 0), false);
    let mut hands = (0, 0);
    while m.start.elapsed().as_secs() < seconds.into() {
        m.frame();
        let (t, s) = &mut m.all[0];
        if draw == 3 && s.seen().state == crate::session::State::Joined {
            busy_hands(t, m.start.elapsed().as_secs_f64(), &mut hands);
        } else if draw > 0 && s.seen().state == crate::session::State::Joined {
            // Each time four seconds long, and then a short rest.
            let now = m.start.elapsed().as_secs_f64();
            let (row, at) = ((now / 4.5).floor(), now % 4.5);
            let (sin, cos) = (at * 5.0).sin_cos();
            let y = 300.0 + row % 5.0 * 130.0;
            let p = [200.0 + at * 170.0 + 60.0 * cos, y + 60.0 * sin];
            let mut say = |e| t.b.handle(Instant::now(), e, &mut t.r).unwrap();
            say(Input::Move(p));
            let draws = draw == 1 || draw == 2 && now * 2.0 > f64::from(seconds);
            let on = at < 4.0 && draws;
            if std::mem::replace(&mut pressed, on) != on {
                say(Input::Primary(on));
            }
        }
        let now = m.start.elapsed().as_secs();
        if !whistles && tone > 0 && now * 2 >= seconds.into() {
            whistles = true;
            head.loud.store(tone, std::sync::atomic::Ordering::Relaxed);
            m.all[0].1.speak(true);
        }
        #[cfg(any(
            target_os = "macos",
            target_os = "android",
            target_os = "linux",
            windows
        ))]
        if face && now > told {
            m.all[0].1.show(true);
            print!(
                "camera {}, ",
                eye.on.load(std::sync::atomic::Ordering::Relaxed)
            );
        }
        if now > told {
            told = now;
            let seen = m.all[0].1.seen();
            let out = head.out.lock().unwrap();
            let last = &out[out.len().saturating_sub(48_000)..];
            let strength = (last.iter().map(|v| v * v).sum::<f32>() / 48_000.0).sqrt();
            drop(out);
            let tone = head.hears(600.0);
            println!(
                "{now} s: {} strokes, draws: {pressed}, {:?}, {:?}, heard {strength:.4}, of that the tone {tone:.4}",
                m.all[0].0.r.document().len(),
                seen.state,
                seen.talk
            );
            #[cfg(any(
                target_os = "macos",
                target_os = "android",
                target_os = "linux",
                windows
            ))]
            for o in seen.talk.into_iter().flat_map(|t| t.others) {
                let Some(view) = o.face else { continue };
                let last = view.last.lock().unwrap();
                let light = |x| last.as_ref().map(|p| p.look(x, 160).0[0]);
                let all = [80, 160, 240].map(light);
                let n = view.on.revision();
                println!("   {} is seen, picture {n}, light {all:?}", o.who);
            }
        }
    }
}

/// Writes on a card for four seconds, moves it for four, and erases a line for four. `done`: the step it was in last,
/// and how many letters it has written.
fn busy_hands(t: &mut Trial, now: f64, done: &mut (u32, usize)) {
    let (step, at) = ((now / 4.0) as u32 + 1, now % 4.0);
    let new = done.0 != step;
    let say = |t: &mut Trial, e| t.b.handle(Instant::now(), e, &mut t.r).unwrap();
    let press = |t: &mut Trial, p: P, on: bool| {
        say(t, Input::Move(p));
        say(t, Input::Primary(on));
    };
    let card = [250.0, 200.0];
    if new {
        // Whatever it held goes back to where it was, so that it finds it again.
        say(t, Input::Cancel);
        t.b.act(Act::EndTyping, &mut t.r).unwrap();
        *done = (step, 0);
    }
    match step % 3 {
        1 => {
            if new {
                say(t, Input::Use(Tool::Card));
                press(t, card, true);
                press(t, card, false);
            }
            let text = "Written letter by letter, and everybody can read along";
            let n = ((at * 14.0) as usize).min(text.len());
            if n > done.1 {
                done.1 = n;
                let a = Act::Type(text[..n].into(), n, n);
                t.b.act(a, &mut t.r).unwrap();
            }
        }
        2 => {
            if new {
                say(t, Input::Use(Tool::Select));
                for on in [true, false, true] {
                    press(t, card, on);
                }
            }
            let (sin, cos) = (at * 2.5).sin_cos();
            say(
                t,
                Input::Move([card[0] + 250.0 * (1.0 - cos), card[1] + 180.0 * sin.abs()]),
            );
        }
        _ => {
            if new {
                say(t, Input::Use(Tool::Brush));
                press(t, [250.0, 600.0], true);
                press(t, [1000.0, 600.0], false);
                say(t, Input::Parts(true));
                say(t, Input::Use(Tool::Eraser));
                press(t, [300.0, 540.0], true);
            }
            say(
                t,
                Input::Move([300.0 + at * 170.0, 600.0 + 60.0 * (at * 9.0).sin()]),
            );
        }
    }
}

/// Without any rest in between: a text that is just finished is moved at once, and what is erased is written anew.
/// Nobody loses anything of it, and all see the same picture.
#[test]
fn hands_that_never_rest() {
    let mut m = Meeting::new(Trial::new(), "Mia");
    for (name, number) in [("Ben", 7), ("Kim", 8)] {
        m.come(name, number);
        m.let_in(name);
    }
    m.until("seats", |m| {
        m.all.iter().all(|a| a.0.b.seated().count() == 2) && m.same()
    });
    let (start, mut hands, mut seen) = (Instant::now(), (0, 0), [0; 3]);
    let mut moved = Instant::now();
    // An emulated computer gets more time for each step.
    let slow = patience() as f64 / 8.0;
    while start.elapsed().as_secs_f64() < 9.0 * slow {
        // Three times as fast as in a window.
        let now = start.elapsed().as_secs_f64() * 3.0 / slow;
        let step = hands.0;
        busy_hands(&mut m.all[1].0, now, &mut hands);
        if hands.0 != step {
            moved = Instant::now();
        }
        m.frame();
        // The first part of each step is on its way for a moment.
        if moved.elapsed().as_secs_f64() < 0.7 * slow || hands.0 % 3 != 2 {
            continue;
        }
        let ben = m.all[1].0.r.document().len();
        for i in [0, 2] {
            let t = &mut m.all[i].0;
            assert_eq!(t.r.document().len(), ben, "strokes at {i}");
            let held = t.b.in_other_hands();
            assert!(held.len() == 1 && held[0].1 > 50, "at {i}: {held:?}");
            // All that they write can be seen. What is chosen has a blue frame there, which does not count.
            let ink = |t: &Trial| {
                let px = t.r.read_pixels().unwrap();
                px.chunks_exact(4).filter(|p| p[2] < 140).count() as f64
            };
            let part = ink(&m.all[i].0) / ink(&m.all[1].0);
            assert!((0.8..1.2).contains(&part), "at {i}: {part}");
            let (t, _) = &mut m.all[i];
            assert!(t.b.scene(&t.r).shines.is_empty(), "a light at {i}");
            seen[i] += 1;
        }
    }
    assert!(seen[0] > 20 && seen[2] > 20, "{seen:?}");
    let ben = &mut m.all[1].0;
    ben.b
        .handle(Instant::now(), Input::Cancel, &mut ben.r)
        .unwrap();
    ben.b.act(Act::EndTyping, &mut ben.r).unwrap();
    m.until("the same", Meeting::same);
}

/// Whoever loses the line draws on, and gets the rest once it is back. Whoever is sent away stays away.
#[test]
fn a_line_that_breaks_is_mended() {
    use crate::link::End;
    use crate::session::State;
    let mut t = Trial::new();
    text(&mut t, [200.0, 200.0], "One");
    let mut m = Meeting::new(t, "Mia");
    m.come("Ben", 7);
    m.let_in("Ben");
    m.until("same drawing", Meeting::same);
    let before = m.all[0].0.r.document().len();
    for round in 1..=3 {
        m.all[usize::from(round == 2)].1.pull_the_plug();
        m.until("cut", |m| m.all[1].1.seen().state == State::Away);
        for i in [0, 1] {
            let t = &mut m.all[i].0;
            t.input(Input::Use(Tool::Brush));
            let y = 80.0 * round as f64 + 30.0 * i as f64;
            t.drag(&[[500.0, y], [800.0, y + 10.0]]);
        }
        // Nobody has to let them in again.
        m.until("line", |m| m.all[1].1.seen().state == State::Joined);
        m.until("both changes", |m| {
            let all = before + 2 * round;
            m.all.iter_mut().all(|a| a.0.r.document().len() == all) && m.same()
        });
    }
    m.until("seats", |m| {
        m.all.iter().all(|a| a.0.b.seated().count() == 1)
    });
    // Somebody else is not wanted.
    m.come("Eve", 9);
    m.until("question", |m| !m.all[0].1.seen().asking.is_empty());
    let (eve, name) = m.all[0].1.seen().asking[0].clone();
    assert_eq!(name, "Eve");
    // Before that they are not heard, and get nothing.
    m.all[2].1.push_in([0; 32]);
    let strokes = m.all[0].0.r.document().len();
    for _ in 0..100 {
        m.frame();
    }
    assert_eq!(m.all[0].0.b.seated().count(), 1);
    assert_eq!(m.all[0].0.r.document().len(), strokes);
    assert_eq!(m.all[2].1.seen().state, State::Asks);
    assert!(m.all[2].0.r.document().is_empty() && m.all[2].0.b.shared.is_none());
    let (t, s) = &mut m.all[0];
    s.let_in(eve, false, "Plan", &mut t.b, &mut t.r);
    m.until("no", |m| {
        m.all[2].1.seen().state == State::Over(End::Refused)
    });
    m.all.pop();
    let ben = m.all[0].1.seen().inside[0].0;
    let (t, s) = &mut m.all[0];
    s.let_in(ben, false, "Plan", &mut t.b, &mut t.r);
    m.until("end", |m| {
        m.all[1].1.seen().state == State::Over(End::Refused)
    });
    assert_eq!(m.all[0].0.b.seated().count(), 0);
}

/// Somebody comes too late: the one who shared is gone, before or after they were asked.
#[test]
fn nobody_waits_for_a_computer_that_is_gone() {
    use crate::link::End;
    use crate::session::State;
    let mut m = Meeting::new(Trial::new(), "Mia");
    m.come("Ben", 7);
    m.until("question", |m| m.all[1].1.seen().state == State::Asks);
    m.until("question", |m| !m.all[0].1.seen().asking.is_empty());
    drop(m.all.remove(0));
    m.until("end", |m| m.all[0].1.seen().state == State::Over(End::Over));
}

/// Nobody can bring the app of somebody else down with a message, whatever is in it.
#[test]
fn damaged_messages_do_no_harm() {
    let mut t = Trial::new();
    text(&mut t, [200.0, 200.0], "Hallo 🎄");
    t.drag(&[[300.0, 500.0], [600.0, 520.0], [500.0, 700.0]]);
    t.act(Act::Image(screenshot(40, 30), false));
    let mut first = Together::new(t, 2);
    let whole: Vec<Vec<u8>> = {
        let t = &mut first.all[0];
        let s = t.b.shared.as_mut().unwrap();
        let all = s.merge.since(&t.b.doc, &[]);
        all.into_iter().map(crate::merge::Parcel::encode).collect()
    };
    let start = Instant::now();
    let mut state = 41u64;
    let mut below = move |n: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % n
    };
    let (mut good, mut bad) = (0, 0);
    while start.elapsed().as_secs() < 5 {
        let mut m = whole[below(whole.len())].clone();
        damage(&mut m, &mut below);
        let t = &mut first.all[1];
        let s = t.b.shared.as_mut().unwrap();
        match s.merge.take(&mut t.b.doc, &m) {
            Ok(()) => good += 1,
            Err(_) => bad += 1,
        }
        t.frame();
        if (good + bad) % 200 == 0 {
            let _ = same_everywhere(t);
        }
    }
    println!("{good} could be read, {bad} not");
    assert!(good + bad > 200);
}

/// How long it takes until a large drawing is there, and for how long the windows stand still.
#[test]
#[ignore = "a measurement"]
fn time_to_join() {
    for count in [1_000, 20_000, 100_000] {
        let mut t = Trial::new();
        let mut all = bench_core::workload::generate(count, 42, false);
        for (n, s) in (1..).zip(&mut all) {
            s.id = Id { who: 0, n };
        }
        t.r.load(&all);
        t.b.doc.people[0].count = count as u32;
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
        let start = Instant::now();
        let mut m = Meeting::new(t, "Mia");
        let share = ms(start);
        m.come("Ben", 7);
        m.until("question", |m| !m.all[0].1.seen().asking.is_empty());
        let guest = m.all[0].1.seen().asking[0].0;
        let start = Instant::now();
        let (t, s) = &mut m.all[0];
        s.let_in(guest, true, "Plan", &mut t.b, &mut t.r);
        let let_in = ms(start);
        m.until("drawing", |m| {
            m.all[1].1.seen().state == crate::session::State::Joined
        });
        let there = ms(start);
        // From the end of a stroke here until it is on the board there.
        let mut late = Vec::new();
        for i in 0..20 {
            let n = m.all[1].0.r.document().len();
            let t = &mut m.all[0].0;
            t.input(Input::Use(Tool::Brush));
            t.drag(&[[100.0, 100.0 + f64::from(i) * 9.0], [300.0, 150.0]]);
            let start = Instant::now();
            m.until("stroke", |m| m.all[1].0.r.document().len() > n);
            late.push(ms(start));
        }
        late.sort_by(f64::total_cmp);
        println!(
            "{count} strokes: share {share:.0} ms, let in {let_in:.0} ms, there after {there:.0} ms, a stroke after {:.1} ms",
            late[10]
        );
    }
}

/// Somebody deletes a layer while another one puts a stroke into it, so it goes to the lowest one. That is hidden here,
/// and the stroke is there once.
#[test]
fn a_stroke_of_a_deleted_layer_is_there_once() {
    let mut t = Trial::new();
    t.input(Input::Use(Tool::Brush));
    t.drag(&[[300.0, 300.0], [500.0, 340.0]]);
    t.act(Act::AddLayer);
    let low = t.b.doc.layers[0].id;
    let mut g = Together::new(t, 3);
    g.check(0);
    g.all[0].act(Act::ShowLayer(low, false));
    let ben = &mut g.all[1];
    let high = ben.b.doc.layers[1].id;
    ben.input(Input::Use(Tool::Select));
    ben.input(Input::All);
    ben.act(Act::IntoLayer(high));
    let kim = &mut g.all[2];
    let high = kim.b.doc.layers[1].id;
    kim.act(Act::RemoveLayer(high));
    g.settle();
    g.check(0);
    for t in &mut g.all {
        assert_eq!(t.b.rest().picture(&mut t.r).strokes.len(), 1);
        t.check();
    }
}

/// Everybody closes the drawing now and then, draws on alone and comes back, or puts an old copy there. In the end all
/// have the same, and what somebody has drawn is there.
#[test]
fn a_drawing_is_shared_for_good() {
    use crate::store::Store;
    let first = number("TRIAL_SEED", 1);
    for seed in first..first + number("TRIALS", 2) {
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let folder = |who: usize| {
            std::env::temp_dir().join(format!("denkink-kept-{}-{seed}-{who}", std::process::id()))
        };
        let mut stores: Vec<Store> = (0..2).map(|i| Store::new(folder(i))).collect();
        let mut t = Trial::new();
        (0..5).for_each(|_| anything(&mut t, &mut d));
        t.settle();
        let mut m = Meeting::new(t, "Mia");
        m.come("Ben", 7);
        m.let_in("Ben");
        m.until("same drawing", Meeting::same);
        let id = keep_both(&mut m, &mut stores);
        // An old copy of each, as somebody might bring it back.
        let mut old: Vec<Option<Vec<u8>>> = vec![None, None];
        for round in 0..number("TRIAL_STEPS", 40) / 10 {
            let mut windows = part(m, &mut stores);
            for (i, t) in windows.iter_mut().enumerate() {
                let path = stores[i].path.clone();
                for _ in 0..d.next(3) {
                    // Alone, some of the time in another window.
                    (0..=d.next(4)).for_each(|_| anything(t, &mut d));
                    t.settle();
                    stores[i].save_now(t.b.picture(&mut t.r)).unwrap();
                    if d.next(3) == 0 {
                        // The app has ended without a word: what was seen is older than the drawing.
                        something_there(t, &mut d);
                        t.settle();
                        let rest = t.b.rest().picture(&mut t.r);
                        stores[i].save_now(rest).unwrap();
                    }
                    *t = opened(t, &path, &mut stores[i]);
                }
                let now = std::fs::read(&path).unwrap();
                if d.next(4) == 0
                    && let Some(b) = &old[i]
                {
                    std::fs::write(&path, b).unwrap();
                    *t = opened(t, &path, &mut stores[i]);
                }
                old[i] = Some(now);
                assert!(t.b.shared.is_some(), "seed {seed} round {round}");
            }
            m = meet_again(windows, id);
            m.until("the same again", Meeting::same);
            for i in [0, 1] {
                something_there(&mut m.all[i].0, &mut d);
                m.all[i].0.settle();
            }
            m.until("the same after that", Meeting::same);
        }
        for (t, _) in &mut m.all {
            t.all();
            t.check();
            t.check_file();
        }
        drop(m);
        for i in 0..2 {
            std::fs::remove_dir_all(folder(i)).ok();
        }
    }
}

fn opened(old: &Trial, path: &std::path::Path, store: &mut crate::store::Store) -> Trial {
    let mut t = Trial::new();
    t.b.settings.me = old.b.settings.me;
    crate::desk::open(&mut t.b, path.into(), store, &mut t.r).unwrap();
    t.given.clear();
    t
}

/// Both remember that they share the drawing.
fn keep_both(m: &mut Meeting, stores: &mut [crate::store::Store]) -> crate::kept::ShareId {
    let mut id = [0; 16];
    use crate::kept::{Kept, Member};
    for (i, s) in stores.iter_mut().enumerate() {
        let number = m.all[i].0.b.number();
        let mia = Member {
            key: [3; 32],
            name: "Mia".into(),
        };
        let k = match i {
            0 => Kept::host(s.folder(), &s.path, number).unwrap(),
            _ => Kept::guest(s.folder(), &s.path, id, number, mia).unwrap(),
        };
        id = k.id;
        s.kept = Some(k);
    }
    id
}

/// Both close the drawing.
fn part(mut m: Meeting, stores: &mut [crate::store::Store]) -> Vec<Trial> {
    let mut windows = Vec::new();
    for (i, (mut t, mut s)) in m.all.drain(..).enumerate() {
        t.settle();
        s.pause();
        s.leave(&mut t.b);
        drop(s);
        stores[i].save_now(t.b.picture(&mut t.r)).unwrap();
        t.online = false;
        windows.push(t);
    }
    windows
}

/// And both have it open again.
fn meet_again(mut windows: Vec<Trial>, id: crate::kept::ShareId) -> Meeting {
    use crate::link::{Invitation, Reach};
    use crate::session::{Session, State};
    for t in &mut windows {
        (t.online, t.now) = (true, Instant::now());
    }
    let guest = windows.pop().unwrap();
    let host = windows.pop().unwrap();
    let number = host.b.number();
    let s = Session::host(Reach::Here, None, Some(id), "Mia", number, || {});
    let mut m = Meeting {
        all: vec![(host, s)],
        start: Instant::now(),
    };
    m.until("an invitation", |m| m.all[0].1.seen().invitation.is_some());
    let text = m.all[0].1.seen().invitation.unwrap();
    let to = Invitation::find(&text).unwrap().unwrap();
    assert_eq!(to.share, Some(id));
    let s = Session::come_back(Reach::Here, to, None, "Ben", &guest.b, || {});
    m.all.push((guest, s));
    m.until("a question", |m| !m.all[0].1.seen().asking.is_empty());
    let who = m.all[0].1.seen().asking[0].0;
    let (t, s) = &mut m.all[0];
    s.let_in(who, true, "Plan", &mut t.b, &mut t.r);
    m.until("both there", |m| m.all[1].1.seen().state == State::Joined);
    m
}

/// What one has drawn alone is there afterwards, what one has deleted is not, and an old file or an app that has ended
/// without a word deletes nothing.
#[test]
fn nothing_is_lost_in_the_meantime() {
    use crate::store::Store;
    let folder = |who: usize| {
        std::env::temp_dir().join(format!("denkink-lost-{}-{who}", std::process::id()))
    };
    let mut stores: Vec<Store> = (0..2).map(|i| Store::new(folder(i))).collect();
    // Each line is known by how high it is.
    let line = |t: &mut Trial, y: f64| {
        t.input(Input::Use(Tool::Brush));
        t.drag(&[[300.0, y], [600.0, y]]);
        t.settle();
    };
    let erase = |t: &mut Trial, y: f64| {
        t.input(Input::Use(Tool::Eraser));
        t.input(Input::Parts(false));
        t.drag(&[[450.0, y - 12.0], [450.0, y + 12.0]]);
        t.settle();
    };
    let lines = |t: &mut Trial| {
        let all = t.r.document();
        let y = |d: &Drawn| (d.stroke().points[0][1] / 50.0).round() as i32 * 50;
        let mut all: Vec<i32> = all.iter().map(y).collect();
        all.sort_unstable();
        all
    };
    let mut t = Trial::new();
    // Coordinates are those of the window, moved to where the drawing begins.
    line(&mut t, 100.0);
    let zero = lines(&mut t)[0] - 100;
    let mut m = Meeting::new(t, "Mia");
    m.come("Ben", 7);
    m.let_in("Ben");
    let id = keep_both(&mut m, &mut stores);
    line(&mut m.all[1].0, 200.0);
    m.until("both", Meeting::same);
    let seen = |m: &mut Meeting, all: &[i32]| {
        let all: Vec<i32> = all.iter().map(|y| y + zero).collect();
        m.until("what everybody should have", |m| {
            m.same() && m.all.iter_mut().all(|a| lines(&mut a.0) == all)
        });
    };
    seen(&mut m, &[100, 200]);
    // Alone, one deletes and draws, the other one only draws.
    let mut w = part(m, &mut stores);
    erase(&mut w[1], 100.0);
    line(&mut w[1], 300.0);
    line(&mut w[0], 400.0);
    for (i, t) in w.iter_mut().enumerate() {
        let path = stores[i].path.clone();
        stores[i].save_now(t.b.picture(&mut t.r)).unwrap();
        *t = opened(t, &path, &mut stores[i]);
    }
    let old = std::fs::read(&stores[1].path).unwrap();
    let mut m = meet_again(w, id);
    seen(&mut m, &[200, 300, 400]);
    // Somebody puts a copy back from before that, and has drawn on it.
    let mut w = part(m, &mut stores);
    let path = stores[1].path.clone();
    std::fs::write(&path, old).unwrap();
    w[1] = opened(&w[1], &path, &mut stores[1]);
    line(&mut w[1], 500.0);
    let mut m = meet_again(w, id);
    seen(&mut m, &[200, 300, 400, 500]);
    // An app ends without a word: what it has told the other one is in no file here.
    let kept = || {
        let all = std::fs::read_dir(folder(1).join("Shared")).unwrap();
        let mut all: Vec<_> = all.map(|f| f.unwrap().path()).collect();
        all.push(path.clone());
        all.into_iter()
            .map(|p| (p.clone(), std::fs::read(p).unwrap()))
            .collect::<Vec<_>>()
    };
    let t = &mut m.all[1].0;
    stores[1].save_now(t.b.picture(&mut t.r)).unwrap();
    let before = kept();
    line(&mut m.all[1].0, 600.0);
    seen(&mut m, &[200, 300, 400, 500, 600]);
    let mut w = part(m, &mut stores);
    before
        .iter()
        .for_each(|(p, b)| std::fs::write(p, b).unwrap());
    for again in [700, 800] {
        w[1] = opened(&w[1], &path, &mut stores[1]);
        line(&mut w[1], f64::from(again));
        let t = &mut w[1];
        stores[1].save_now(t.b.picture(&mut t.r)).unwrap();
    }
    let mut m = meet_again(w, id);
    seen(&mut m, &[200, 300, 400, 500, 600, 700, 800]);
    drop(m);
    for i in 0..2 {
        std::fs::remove_dir_all(folder(i)).ok();
    }
}

/// Whoever comes back is told whether something is new, and so are those who were there. If both have made something else
/// of the same, one version counts, and whoever had the other one gets it as a drawing. If they have not, nobody is asked.
#[test]
fn an_own_version_is_not_lost() {
    use crate::store::Store;
    let folder = |who: usize| {
        std::env::temp_dir().join(format!("denkink-mine-{}-{who}", std::process::id()))
    };
    let mut stores: Vec<Store> = (0..2).map(|i| Store::new(folder(i))).collect();
    let mut t = Trial::new();
    t.input(Input::Use(Tool::Brush));
    t.drag(&[[300.0, 100.0], [600.0, 100.0]]);
    t.drag(&[[300.0, 200.0], [600.0, 200.0]]);
    text(&mut t, [300.0, 400.0], "Milk");
    t.settle();
    let mut m = Meeting::new(t, "Mia");
    m.come("Ben", 7);
    m.let_in("Ben");
    let id = keep_both(&mut m, &mut stores);
    m.until("the same", Meeting::same);
    let colored = |t: &mut Trial, y: f64, color: u8| {
        t.input(Input::Use(Tool::Select));
        t.tap([450.0, y]);
        t.input(Input::Color(color));
        t.input(Input::Leave);
        t.settle();
    };
    let written = |t: &mut Trial, s: &str| {
        t.input(Input::Use(Tool::Text));
        t.tap([310.0, 400.0]);
        t.act(Act::Type(s.into(), s.len(), s.len()));
        t.act(Act::EndTyping);
        t.settle();
    };
    let erase = |t: &mut Trial, y: f64| {
        t.input(Input::Use(Tool::Eraser));
        t.input(Input::Parts(false));
        t.drag(&[[450.0, y - 12.0], [450.0, y + 12.0]]);
        t.settle();
    };
    let draw = |t: &mut Trial, y: f64| {
        t.input(Input::Use(Tool::Brush));
        t.drag(&[[300.0, y], [600.0, y]]);
        t.settle();
    };
    // Returns who has got their version, and how it looks.
    let mut back = |m: Meeting, what: &dyn Fn(&mut [Trial])| {
        let mut w = part(m, &mut stores);
        for t in &mut w {
            t.said.clear();
            t.mine.clear();
        }
        what(&mut w);
        let own: Vec<_> = w.iter_mut().map(same_everywhere).collect();
        let mut m = meet_again(w, id);
        m.until("the same again", Meeting::same);
        for _ in 0..30 {
            m.frame();
        }
        let mut seen: Vec<usize> = Vec::new();
        for (i, (t, _)) in m.all.iter_mut().enumerate() {
            let all = std::mem::take(&mut t.mine);
            assert!(all.len() < 2);
            for (with, p) in all {
                assert_eq!(with, ["Ben", "Mia"][i]);
                assert_eq!(p.strokes.len(), own[i][0].len());
                seen.push(i);
            }
        }
        let said: Vec<String> = (m.all.iter())
            .map(|a| {
                a.0.said
                    .iter()
                    .find(|s| s.contains("Ben is") || s.contains("Together"))
            })
            .map(|s| s.cloned().unwrap_or_default())
            .collect();
        (m, seen, said)
    };
    let (m, seen, said) = back(m, &|_| {});
    assert_eq!(
        (seen, &said[..]),
        (
            vec![],
            &["Ben is back".into(), "Together with Mia again".into()][..]
        )
    );
    // Different things.
    let (m, seen, said) = back(m, &|w| {
        draw(&mut w[0], 600.0);
        colored(&mut w[1], 100.0, 3);
    });
    assert!(seen.is_empty(), "{seen:?}");
    assert!(
        said.iter().all(|s| s.ends_with("All changes are in")),
        "{said:?}"
    );
    let (m, seen, said) = back(m, &|w| draw(&mut w[1], 640.0));
    assert!(seen.is_empty(), "{seen:?}");
    assert_eq!(
        said,
        [
            "Ben is back and has changed something",
            "Together with Mia again. Your changes are in"
        ]
    );
    // The same line. Whoever has changed more counts.
    let (m, seen, _) = back(m, &|w| {
        colored(&mut w[0], 100.0, 1);
        draw(&mut w[1], 660.0);
        colored(&mut w[1], 100.0, 2);
    });
    assert_eq!(seen, [0]);
    let (m, seen, _) = back(m, &|w| {
        colored(&mut w[1], 100.0, 1);
        draw(&mut w[0], 680.0);
        colored(&mut w[0], 100.0, 4);
    });
    assert_eq!(seen, [1]);
    // Both have done the same.
    let (m, seen, _) = back(m, &|w| {
        colored(&mut w[0], 100.0, 5);
        colored(&mut w[1], 100.0, 5);
    });
    assert!(seen.is_empty(), "{seen:?}");
    // What one has changed the other one has deleted.
    let (m, seen, _) = back(m, &|w| {
        colored(&mut w[0], 200.0, 2);
        erase(&mut w[1], 200.0);
    });
    assert_eq!(seen, [0]);
    // The same text.
    let (mut m, seen, _) = back(m, &|w| {
        written(&mut w[0], "Milk and bread");
        draw(&mut w[1], 700.0);
        written(&mut w[1], "Milk and eggs");
    });
    assert_eq!(seen, [0]);
    let contents = |t: &mut Trial| {
        let all = t.r.document();
        let mut all: Vec<String> = (all.iter())
            .filter_map(|d| Some(d.stroke().extra().text.as_ref()?.content.to_string()))
            .collect();
        all.sort();
        all.dedup();
        all
    };
    for (t, _) in &mut m.all {
        assert_eq!(contents(t), ["Milk and eggs"]);
    }
    drop(m);
    for i in 0..2 {
        std::fs::remove_dir_all(folder(i)).ok();
    }
}

/// The field of a window, as it takes what others write.
struct Field(rune::TextEdit);

impl Field {
    /// Opens the text at a place, or begins one there.
    fn open(t: &mut Trial, at: P) -> Self {
        t.input(Input::Use(Tool::Text));
        t.tap(at);
        let (text, [_, caret]) = t.b.opened.take().expect("a text");
        let mut e = rune::TextEdit::new(text);
        e.set_caret(caret);
        Self(e)
    }

    fn take(&mut self, t: &mut Trial) {
        if let Some(new) = t.b.cowriting.retyped.take() {
            t.b.act(Act::Took(new.serial), &mut t.r).unwrap();
            new.put_into(&mut self.0);
        }
    }

    fn mark(&mut self, t: &mut Trial, a: usize, b: usize) {
        self.take(t);
        self.0.set_selection(a, b);
        let text = self.0.text.clone();
        t.b.act(Act::Type(text, a, b), &mut t.r).unwrap();
    }

    /// Writes at a place, or at the end, and takes letters away before it.
    fn write(&mut self, t: &mut Trial, at: usize, less: usize, more: &str) {
        self.take(t);
        let text = &self.0.text;
        let at = at.min(text.len());
        let less = text[..at].chars().rev().take(less);
        let from = at - less.map(char::len_utf8).sum::<usize>();
        let new = [&text[..from], more, &text[at..]].concat();
        let caret = from + more.len();
        self.0 = rune::TextEdit::new(new.clone());
        self.0.set_caret(caret);
        t.b.act(Act::Type(new, caret, caret), &mut t.r).unwrap();
    }
}

/// All texts of the drawing, each once, and whether all of their strokes are there, and none twice.
fn whole_texts(t: &mut Trial) -> Vec<String> {
    let all = t.b.rest().picture(&mut t.r).strokes;
    let mut texts: Vec<(Id, bench_core::Text, usize)> = Vec::new();
    for d in &all {
        let e = d.stroke().extra();
        let Some(x) = &e.text else { continue };
        match texts.iter_mut().find(|o| (o.0, &o.1) == (e.group, x)) {
            Some(o) => o.2 += 1,
            None => texts.push((e.group, x.clone(), 1)),
        }
    }
    let long = |x: &bench_core::Text| crate::board::letters_in(x);
    for (_, x, n) in &texts {
        assert_eq!(*n, long(x), "strokes of {:?}", x.content);
    }
    let mut all: Vec<String> = texts.iter().map(|x| x.1.content.to_string()).collect();
    all.sort();
    all
}

/// Two write in the same text at the same time. Each sees what the other one writes and where, a third one sees it as
/// one text, and nothing is lost, whoever ends first and if the line breaks in the middle.
#[test]
fn two_write_in_one_text() {
    use crate::session::State;
    const AT: P = [300.0, 300.0];
    let mut m = Meeting::new(Trial::new(), "Mia");
    for (name, number) in [("Ben", 7), ("Kim", 9)] {
        m.come(name, number);
        m.let_in(name);
    }
    let mut mia = Field::open(&mut m.all[0].0, AT);
    mia.write(&mut m.all[0].0, 0, 0, "Milk and tea");
    m.until("the text", |m| {
        m.all
            .iter_mut()
            .all(|a| whole_texts(&mut a.0) == ["Milk and tea"])
    });
    let mut ben = Field::open(&mut m.all[1].0, [330.0, 300.0]);
    assert_eq!(ben.0.text, "Milk and tea");
    let typed = |t: &Trial| t.b.typed_text().map(String::from);
    let both = |m: &mut Meeting, fields: [&mut Field; 2], what: &str| {
        let [a, b] = fields;
        let start = Instant::now();
        loop {
            m.frame();
            a.take(&mut m.all[0].0);
            b.take(&mut m.all[1].0);
            let seen = [typed(&m.all[0].0), typed(&m.all[1].0)];
            if seen.iter().all(|s| s.as_deref() == Some(what))
                && [&a.0.text, &b.0.text] == [what; 2]
            {
                return;
            }
            assert!(
                start.elapsed().as_secs() < patience(),
                "{what:?}: {seen:?} {:?} {:?}",
                a.0.text,
                b.0.text
            );
        }
    };
    for (i, c) in "Buy: ".char_indices() {
        ben.write(&mut m.all[1].0, i, 0, &c.to_string());
        mia.write(&mut m.all[0].0, usize::MAX, 0, "!");
        m.frame();
    }
    both(&mut m, [&mut mia, &mut ben], "Buy: Milk and tea!!!!!");
    // Where the other one is can be seen. Kim is not in it, and sees only the text.
    m.until("the carets", |m| {
        let of = |t: &mut Trial| t.b.scene(&t.r).carets;
        let [a, b, c] = [0, 1, 2].map(|i| of(&mut m.all[i].0));
        a.len() == 1
            && b.len() == 1
            && c.is_empty()
            && a[0].name == "Ben"
            && b[0].name == "Mia"
            && a[0].ends[0][0] < b[0].ends[0][0]
    });
    // The names go after a while, the carets stay.
    let named = |m: &mut Meeting| {
        let (t, _) = &mut m.all[0];
        let carets = t.b.scene(&t.r).carets;
        (carets.len(), carets.iter().filter(|c| c.named).count())
    };
    assert_eq!(named(&mut m), (1, 1));
    m.until("only the caret", |m| named(m) == (1, 0));
    m.until("one text for Kim", |m| {
        whole_texts(&mut m.all[2].0) == ["Buy: Milk and tea!!!!!"]
    });
    // Mia, whose text it is, ends. Ben goes on.
    m.all[0].0.act(Act::EndTyping);
    for _ in 0..10 {
        m.frame();
    }
    ben.write(&mut m.all[1].0, 22, 5, ".");
    m.until("what Ben writes alone", |m| {
        [0, 2]
            .iter()
            .all(|&i| whole_texts(&mut m.all[i].0) == ["Buy: Milk and tea."])
    });
    // She comes back, and this time he ends first.
    let mut mia = Field::open(&mut m.all[0].0, [330.0, 300.0]);
    for _ in 0..20 {
        m.frame();
    }
    mia.write(&mut m.all[0].0, 9, 0, ", eggs");
    both(&mut m, [&mut mia, &mut ben], "Buy: Milk, eggs and tea.");
    m.all[1].0.act(Act::EndTyping);
    m.until("the pen", |m| typed(&m.all[1].0).is_none());
    mia.write(&mut m.all[0].0, 15, 0, ", ham");
    m.all[0].0.act(Act::EndTyping);
    let is = |m: &mut Meeting, what: &str| {
        m.until(what, |m| {
            m.same() && m.all.iter_mut().all(|a| whole_texts(&mut a.0) == [what])
        });
    };
    is(&mut m, "Buy: Milk, eggs, ham and tea.");
    // The line is cut while both write, and both go on.
    let mut mia = Field::open(&mut m.all[0].0, [330.0, 300.0]);
    let mut ben = Field::open(&mut m.all[1].0, [330.0, 300.0]);
    for _ in 0..30 {
        m.frame();
    }
    ben.write(&mut m.all[1].0, 5, 0, "2 ");
    both(
        &mut m,
        [&mut mia, &mut ben],
        "Buy: 2 Milk, eggs, ham and tea.",
    );
    m.all[1].1.pull_the_plug();
    m.until("cut", |m| m.all[1].1.seen().state == State::Away);
    ben.write(&mut m.all[1].0, 7, 0, "x ");
    mia.write(&mut m.all[0].0, usize::MAX, 1, " Now!");
    m.until("line", |m| m.all[1].1.seen().state == State::Joined);
    both(
        &mut m,
        [&mut mia, &mut ben],
        "Buy: 2 x Milk, eggs, ham and tea Now!",
    );
    // Both end at once, right after a letter.
    mia.write(&mut m.all[0].0, 4, 1, "");
    ben.write(&mut m.all[1].0, usize::MAX, 0, "!");
    m.all[0].0.act(Act::EndTyping);
    m.all[1].0.act(Act::EndTyping);
    is(&mut m, "Buy 2 x Milk, eggs, ham and tea Now!!");
}

/// Whoever writes along can color a part of the text, whoever holds the pen. All see it at once, also who comes later, and it is
/// there when the one who did it is gone.
#[test]
fn colors_are_seen_by_all_who_write() {
    const AT: P = [300.0, 300.0];
    let mut m = Meeting::new(Trial::new(), "Mia");
    for (name, number) in [("Ben", 7), ("Kim", 9)] {
        m.come(name, number);
        m.let_in(name);
    }
    // Each letter as it is on a canvas: `.` has the color of the first one.
    let seen = |m: &mut Meeting, i: usize| -> String {
        let all = m.all[i].0.r.document();
        let first = all.first().map(|d| d.stroke().color);
        let one = |d: &Drawn| match Some(d.stroke().color) == first {
            true => '.',
            false => 'x',
        };
        all.iter().map(one).collect()
    };
    let all_see = |m: &mut Meeting, who: &[usize], what: &str| {
        m.until(what, |m| who.iter().all(|&i| seen(m, i) == what));
    };
    let mut mia = Field::open(&mut m.all[0].0, AT);
    mia.write(&mut m.all[0].0, 0, 0, "cos soc cos");
    // Before anybody else writes in it.
    mia.mark(&mut m.all[0].0, 8, 9);
    m.all[0].0.input(Input::Color(1));
    all_see(&mut m, &[0, 1, 2], "......x..");
    let mut ben = Field::open(&mut m.all[1].0, [330.0, 300.0]);
    for _ in 0..20 {
        m.frame();
    }
    all_see(&mut m, &[0, 1, 2], "......x..");
    // Ben does not hold the pen.
    ben.mark(&mut m.all[1].0, 4, 7);
    m.all[1].0.input(Input::Color(3));
    all_see(&mut m, &[0, 1, 2], "...xxxx..");
    // Mia writes in front of that, and in it.
    mia.write(&mut m.all[0].0, 0, 0, "so ");
    all_see(&mut m, &[0, 1, 2], ".....xxxx..");
    // Kim comes later, and sees all of it while the letters are laid out there.
    let _kim = Field::open(&mut m.all[2].0, [330.0, 300.0]);
    for _ in 0..20 {
        m.frame();
    }
    assert!(m.all[2].0.b.typed_text().is_some());
    all_see(&mut m, &[0, 1, 2], ".....xxxx..");
    // Whoever had the pen goes, and then the one who has painted.
    m.all[0].0.act(Act::EndTyping);
    for _ in 0..20 {
        m.frame();
    }
    ben.write(&mut m.all[1].0, 9, 0, "o");
    all_see(&mut m, &[0, 1, 2], ".....xxxxx..");
    m.all[1].0.act(Act::EndTyping);
    m.all[2].0.act(Act::EndTyping);
    m.until("the same", Meeting::same);
    all_see(&mut m, &[0, 1, 2], ".....xxxxx..");
}

/// Three write in a text and on a card, end and begin again, take things back, and lines break. In the end all have the
/// same, every letter is there once, and nobody writes any more.
#[test]
fn whatever_three_write() {
    let first = number("TRIAL_SEED", 1);
    let (mut together, mut cuts) = (0, 0);
    for seed in first..first + number("TRIALS", 2) {
        let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut m = Meeting::new(Trial::new(), "Mia");
        for (name, number) in [("Ben", 7), ("Kim", 9)] {
            m.come(name, number);
            m.let_in(name);
        }
        let places = [[300.0, 200.0], [300.0, 420.0]];
        let mut fields: [Option<Field>; 3] = [None, None, None];
        {
            let t = &mut m.all[0].0;
            Field::open(t, places[0]).write(t, 0, 0, "Milk and tea");
            t.act(Act::EndTyping);
            t.input(Input::Use(Tool::Card));
            t.tap(places[1]);
            let title = "To do\nBuy bread";
            t.act(Act::Type(title.into(), title.len(), title.len()));
            t.act(Act::EndTyping);
            t.settle();
        }
        m.until("the beginning", Meeting::same);
        for _ in 0..number("TRIAL_STEPS", 120) {
            let i = d.next(3) as usize;
            let t = &mut m.all[i].0;
            // Something else can have ended it.
            if t.b.typed_text().is_none() {
                fields[i] = None;
            }
            match (&mut fields[i], d.next(12)) {
                (f @ None, 0..=5) => {
                    let [x, y] = places[d.next(2) as usize];
                    let at = [x + 30.0 + d.next(60) as f64, y + 4.0];
                    t.input(Input::Use(Tool::Text));
                    t.tap(at);
                    let Some((text, [_, caret])) = t.b.opened.take() else {
                        continue;
                    };
                    let mut e = rune::TextEdit::new(text);
                    e.set_caret(caret);
                    *f = Some(Field(e));
                }
                (Some(_), 0) => {
                    t.act(Act::EndTyping);
                    fields[i] = None;
                }
                (Some(_), 1) if d.next(4) == 0 => {
                    t.input(Input::Undo);
                    fields[i] = None;
                }
                (Some(f), 2) => {
                    f.take(t);
                    let all: Vec<usize> = f.0.text.char_indices().map(|c| c.0).collect();
                    let [a, b] = [0, 1].map(|_| {
                        let at = all.get(d.next(all.len() as u64 + 1) as usize);
                        at.copied().unwrap_or(f.0.text.len())
                    });
                    f.mark(t, a, b);
                    t.input(Input::Color(d.next(5) as u8));
                }
                (Some(f), _) => {
                    f.take(t);
                    let all: Vec<usize> = f.0.text.char_indices().map(|c| c.0).collect();
                    let at = all.get(d.next(all.len() as u64 + 1) as usize);
                    let at = at.copied().unwrap_or(f.0.text.len());
                    let more = ["a", "ü", " ", "\n", "", "word ", "😀"][d.next(7) as usize];
                    // Nobody empties it: then it is gone, and that counts.
                    let less = if all.len() > 8 { d.next(3) } else { 0 };
                    f.write(t, at, less as usize, more);
                }
                _ => {}
            }
            if d.next(25) == 0 {
                m.all[1 + d.next(2) as usize].1.pull_the_plug();
                cuts += 1;
            }
            for _ in 0..d.next(5) {
                m.frame();
                for (i, f) in fields.iter_mut().enumerate() {
                    f.iter_mut().for_each(|f| f.take(&mut m.all[i].0));
                }
            }
            let carets = |t: &mut Trial| t.b.scene(&t.r).carets.len();
            together += (0..3).map(|i| carets(&mut m.all[i].0)).sum::<usize>();
        }
        m.until("everybody", |m| {
            let there = |a: &(Trial, crate::session::Session)| {
                a.1.seen().state == crate::session::State::Joined
            };
            m.all.iter().skip(1).all(there)
        });
        for i in 0..3 {
            m.all[i].0.act(Act::EndTyping);
            for _ in 0..d.next(8) {
                m.frame();
            }
        }
        m.until("the same", Meeting::same);
        for _ in 0..60 {
            m.frame();
        }
        m.until("the same after a while", Meeting::same);
        for (t, _) in &mut m.all {
            t.settle();
            whole_texts(t);
            assert!(t.b.typed_text().is_none());
        }
    }
    println!("{together} carets of others, {cuts} cuts");
}
