//! Several who change the same few strokes at random, with messages on their way for a while.

use crate::data::{self, Dice, Edit, Id, Look, Order, Reader, Thing};
use crate::{Replica, loros::Loro, merges::Automerge, own::Own, yjs::Yrs};
use std::collections::VecDeque;
use std::sync::Arc;

const PEOPLE: usize = 4;

/// To find out what a difference comes from: `WITHOUT=undo,quit,loss,wait`.
fn without(what: &str) -> bool {
    std::env::var("WITHOUT").is_ok_and(|v| v.split(',').any(|w| w == what))
}

/// False if somebody ends up with another drawing.
fn random<R: Replica>(seed: u64, parts: bool, things: &[Arc<Thing>]) -> bool {
    let (undo, quit) = (!without("undo"), !without("quit"));
    let (loss, wait) = (!without("loss"), !without("wait"));
    let mut dice = Dice::new(seed);
    let author = |i: usize| 0x1000_0000 * (PEOPLE - i) as u32 + 77;
    let mut all: Vec<R> = (0..PEOPLE).map(|i| R::new(author(i), parts)).collect();
    if undo {
        all.iter_mut().for_each(R::track);
    }
    // What is on its way from one to another.
    let mut way: Vec<VecDeque<Vec<u8>>> = vec![VecDeque::new(); PEOPLE * PEOPLE];
    let (mut n, mut changes) = (0, [0; PEOPLE]);
    for _ in 0..400 {
        let who = dice.below(PEOPLE);
        if dice.below(3) == 0 {
            for from in 0..PEOPLE {
                for _ in 0..dice.below(4) {
                    if let Some(m) = way[from * PEOPLE + who].pop_front() {
                        all[who].receive(&m);
                    }
                }
            }
            continue;
        }
        let there = all[who].all();
        let any = dice.below(there.len().max(1));
        let message = if undo && dice.below(6) == 0 && changes[who] > 0 {
            changes[who] -= 1;
            all[who].undo()
        } else {
            changes[who] += 1;
            let thing = things[dice.below(things.len())].clone();
            let some: Vec<_> = there.iter().skip(any).take(1 + dice.below(5)).collect();
            let kind = if there.len() < 3 { 0 } else { dice.below(6) };
            let edits: Vec<_> = match kind {
                0 | 1 => {
                    n += 1;
                    let id = Id {
                        author: author(who),
                        n,
                    };
                    // On top, or between two.
                    let order = match there.get(any..any + 2) {
                        Some([a, b]) if a.0 < b.0 && kind == 1 => Order::between(&a.0, &b.0),
                        _ => Order::nth(n),
                    };
                    vec![Edit::Add(id, order, thing)]
                }
                2 => some
                    .iter()
                    .map(|t| Edit::Shape(t.1, thing.clone()))
                    .collect(),
                3 => {
                    let look = Look {
                        width: 2.0 + dice.below(4) as f32,
                        color: [dice.below(256) as u8, 0, 0, 255],
                        layer: dice.below(3) as u16,
                    };
                    some.iter().map(|t| Edit::Look(t.1, look)).collect()
                }
                4 => vec![Edit::Order(some[0].1, Order::nth(1_000 + n))],
                _ => some.iter().map(|t| Edit::Remove(t.1)).collect(),
            };
            Some(all[who].change(&edits))
        };
        for to in (0..PEOPLE).filter(|to| *to != who) {
            // Some get lost, and come later with everything else that is missing.
            if let Some(m) = message
                .as_ref()
                .filter(|m| !m.is_empty() && !(loss && dice.below(30) == 0))
            {
                if wait {
                    way[who * PEOPLE + to].push_back(m.clone());
                } else {
                    all[to].receive(m);
                }
            }
        }
        if quit && dice.below(60) == 0 {
            // Quits and comes back.
            let file = all[who].save(false);
            all[who] = R::load(&file, author(who), parts);
            if undo {
                all[who].track();
            }
            changes[who] = 0;
        }
    }
    // Everybody asks everybody for what is missing.
    for _ in 0..2 {
        for i in 0..PEOPLE * PEOPLE {
            let (from, to) = (i / PEOPLE, i % PEOPLE);
            if from != to {
                let version = all[to].version();
                let m = all[from].since(&version);
                all[to].receive(&m);
            }
        }
    }
    let first = all[0].all();
    let mut good = true;
    let mut say = |same: bool, what: &str| {
        if !same {
            println!("  {} parts={parts} seed={seed}: {what} differs", R::NAME);
            good = false;
        }
    };
    for (i, r) in all.iter_mut().enumerate() {
        say(r.all() == first, &format!("the drawing of number {i}"));
        let mine = r.all();
        let b = r.save(false);
        say(R::load(&b, 5, parts).all() == mine, "the file");
        let b = r.save(true);
        say(
            b.is_empty() || R::load(&b, 5, parts).all() == mine,
            "the short file",
        );
    }
    good
}

/// What becomes of some cases that matter for an undo of one's own.
fn cases<R: Replica>(parts: bool, things: &[Arc<Thing>]) {
    let id = Id { author: 1, n: 1 };
    let look = |c: u8| Look {
        width: 3.0,
        color: [c, 0, 0, 255],
        layer: 0,
    };
    let two = || {
        let (mut a, mut b) = (R::new(1, parts), R::new(2, parts));
        a.track();
        b.track();
        b.receive(&a.change(&[Edit::Add(id, Order::nth(1), things[0].clone())]));
        (a, b)
    };
    let color = |r: &R| r.get(id).map(|t| t.stroke.color[0]);
    let say = |what: &str, v: String| {
        println!(
            "  {:9} {} {what}: {v}",
            R::NAME,
            if parts { "parts" } else { "whole" }
        )
    };

    // At the same time one colors and one moves.
    let (mut a, mut b) = two();
    let (x, y) = (
        a.change(&[Edit::Look(id, look(9))]),
        b.change(&[Edit::Shape(id, things[1].clone())]),
    );
    a.receive(&y);
    b.receive(&x);
    let t = a.get(id).unwrap();
    assert!(Some(&t) == b.get(id).as_ref());
    let both = (
        t.stroke.color[0] == 9,
        t.stroke.points == things[1].stroke.points,
    );
    say("colored and moved at once: both stay", format!("{both:?}"));

    // At the same time one deletes and one colors.
    let (mut a, mut b) = two();
    let (x, y) = (
        a.change(&[Edit::Remove(id)]),
        b.change(&[Edit::Look(id, look(9))]),
    );
    a.receive(&y);
    b.receive(&x);
    assert!(a.get(id) == b.get(id));
    say(
        "deleted and colored at once: it is gone",
        a.get(id).is_none().to_string(),
    );
    if let Some(m) = a.undo() {
        b.receive(&m);
        say(
            "  and back after an undo, with the color",
            format!("{:?}", color(&a)),
        );
        assert!(a.get(id) == b.get(id));
    }

    // An undo after somebody else has changed the same.
    let (mut a, mut b) = two();
    b.receive(&a.change(&[Edit::Look(id, look(5))]));
    a.receive(&b.change(&[Edit::Look(id, look(9))]));
    if let Some(m) = a.undo() {
        b.receive(&m);
        assert!(a.get(id) == b.get(id));
        say(
            "undo leaves the later color of the other",
            (color(&a) == Some(9)).to_string(),
        );
    }
    // Several undos one after the other.
    let (mut a, _) = two();
    a.change(&[Edit::Look(id, look(5))]);
    a.change(&[Edit::Look(id, look(6))]);
    a.change(&[Edit::Remove(id)]);
    let mut seen = Vec::new();
    while seen.len() < 4 && a.undo().is_some() {
        seen.push(color(&a));
    }
    if !seen.is_empty() {
        let first = Some(things[0].stroke.color[0]);
        say(
            "undone one by one",
            (seen == [Some(6), Some(5), first, None]).to_string(),
        );
    }
}

/// `only`: one of the four, or an empty text for all.
pub fn check(seed: u64, rounds: usize, only: &str) {
    let things: Vec<_> = data::by_hand(200).into_iter().map(Arc::new).collect();
    for t in &things {
        let b = data::shape_bytes(t);
        assert!(data::shape(&mut Reader(&b), t.look()).unwrap() == **t);
        let b = data::whole_bytes(&Order::nth(3), t);
        assert!(data::from_whole(&b).unwrap() == (Order::nth(3), (**t).clone()));
    }
    let mut dice = Dice::new(seed);
    let mut orders = vec![Order::nth(1), Order::nth(2)];
    for _ in 0..3_000 {
        let i = dice.below(orders.len() - 1);
        let new = Order::between(&orders[i], &orders[i + 1]);
        assert!(orders[i] < new && new < orders[i + 1]);
        orders.insert(i + 1, new);
    }
    cases::<Own>(true, &things);
    for parts in [false, true] {
        cases::<Loro>(parts, &things);
        cases::<Automerge>(parts, &things);
        cases::<Yrs>(parts, &things);
    }
    let all = |name: &str, parts: bool, f: fn(u64, bool, &[Arc<Thing>]) -> bool| {
        if !name.starts_with(only) {
            return;
        }
        let good = (0..rounds as u64)
            .filter(|i| f(seed + i, parts, &things))
            .count();
        println!("{name} parts={parts}: all the same in {good} of {rounds} rounds");
    };
    all("own", true, random::<Own>);
    for parts in [false, true] {
        all("loro", parts, random::<Loro>);
        all("automerge", parts, random::<Automerge>);
        all("yrs", parts, random::<Yrs>);
    }
}
