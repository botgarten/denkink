//! Finding things again: the search, which also knows the other drawings, and the places one has remembered.

use crate::bar::{CELL, button, float, sign};
use crate::desk::Command;
use crate::{Naming, Open, Shared, State, act, ask};
use denkink_core::board::Act;
use denkink_core::icons;
use denkink_core::library::{Library, News, Spot};
use denkink_core::search::{Hit, Kind};
use denkink_core::skin::{PADDING, Skin};
use rune::tok::type_;
use rune::{Color, El, ScrollSpec, Span, TextEdit, Tx, col, el, icon, row, text};

/// With what was looked for last, marked, so that typing replaces it.
pub fn open(s: &mut State, tx: &mut Tx) {
    (s.find.anchor, s.find.focus) = (0, s.find.text.len());
    {
        let l = &mut *s.link.borrow_mut();
        l.show(Open::Search);
        l.asks = Some(s.find.text.clone());
        l.searches = true;
        let wake = l.waking();
        if let Some(store) = &l.store {
            // The others can have changed since the last time.
            l.search.is_open(&store.path);
            let library = l.library.get_or_insert_with(|| Library::new(wake));
            library.list(store.folder(), &store.path);
        }
    }
    act(s, Act::Search);
    tx.focus_when_shown("find", false);
}

/// Before each picture: looks for what is in the field, and takes over what was found in the other drawings.
pub fn step(s: &State) {
    let l = &mut *s.link.borrow_mut();
    let news: Vec<News> = l.library.iter().flat_map(|l| l.news.try_iter()).collect();
    for n in news {
        if let News::Found(entries, more) = n {
            l.search.set_far(entries, more);
            l.asks = None;
        }
    }
    if l.open == Some(Open::Search) && l.asks.as_ref() != Some(&s.find.text) {
        l.search.look_for(&s.find.text);
        l.asks = Some(s.find.text.clone());
    }
}

fn go(s: &mut State, i: usize) {
    let found = {
        let mut l = s.link.borrow_mut();
        l.search.at = i;
        let e = l.search.chosen();
        e.map(|e| (e.kind.clone(), e.name.clone()))
    };
    let Some((kind, name)) = found else { return };
    if let Kind::Far(source, spot) = kind {
        ask(s, Command::Visit(source.path.clone(), name, spot));
    } else {
        act(s, Act::LookAt(kind, true));
    }
    s.link.borrow_mut().close();
}

pub fn panel(l: &Shared, edit: &TextEdit, width: f32, skin: Skin) -> El {
    let found = &l.search;
    let field = rune::text_input(edit, type_::BODY)
        .key("find")
        .label("Search")
        .color(skin.ink())
        .caret(skin.accent(), skin.chosen())
        .placeholder("Search in all drawings", skin.pale())
        .single_line()
        .px(12.0)
        .py(14.0)
        .grow(1.0)
        .min_w(0.0)
        .on_submit(|s: &mut State, _| go(s, 0))
        .on_edit(|s: &mut State| &mut s.find);
    let close = button(
        skin,
        "close",
        "Close",
        false,
        sign(skin, false, &icons::CLOSE),
    );
    let head = row()
        .w_full()
        .items_center()
        .child(field)
        .child(close.on_press(|s: &mut State| s.link.borrow_mut().close()));
    let hit = |(i, h): (usize, &Hit)| {
        let e = &found.entries[h.entry];
        let (sign, mut about) = match &e.kind {
            Kind::Text(_, layer) => (&icons::TEXT, layer.clone().unwrap_or_default()),
            Kind::Place(_) => (&icons::PLACE, "Place".into()),
            Kind::Layer(_) => (&icons::LAYERS, "Layer".into()),
            Kind::Far(_, Spot::Whole) => (&icons::DRAWING, "Drawing".into()),
            Kind::Far(s, Spot::Text(..)) => (&icons::TEXT, s.name.clone()),
            Kind::Far(s, Spot::Place(_)) => (&icons::PLACE, s.name.clone()),
            Kind::Far(s, Spot::Layer(_)) => (&icons::LAYERS, s.name.clone()),
        };
        if e.hidden {
            about += if about.is_empty() {
                "hidden"
            } else {
                ", hidden"
            };
        }
        let marks = h.marks.iter();
        let marks = marks.map(|m| Span::new(m.start, m.end).bold().color(skin.accent()));
        let name = text(h.shown.clone())
            .font(type_::BODY)
            .color(if e.hidden { skin.pale() } else { skin.ink() })
            .spans(marks.collect::<Vec<_>>())
            .grow(1.0)
            .min_w(0.0)
            .max_lines(1);
        row()
            .key(format!("hit-{i}"))
            .role("button")
            .label(h.shown.clone())
            .w_full()
            .h(CELL)
            .items_center()
            .gap(10.0)
            .px(12.0)
            .on_press(move |s: &mut State| go(s, i))
            .child(icon(sign, 20.0).color(skin.pale()))
            .child(name)
            .child(
                text(about)
                    .font(type_::LABEL)
                    .color(skin.pale())
                    .max_w(120.0)
                    .max_lines(1),
            )
    };
    let nothing = found.hits.is_empty().then(|| {
        let why = match () {
            () if !found.ready || found.reading => "",
            () if edit.text.trim().is_empty() => "No texts, places or layers yet",
            () => "Nothing like this in any drawing",
        };
        let why = text(why).font(type_::BODY).color(skin.pale());
        row().w_full().h(CELL).center().child(why)
    });
    col()
        .w(width)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(head)
        .children(found.hits.iter().enumerate().map(hit))
        .children(nothing)
}

/// Views one has remembered, in the order they were made.
/// To go from place to place with the thumb, as small as it can be: the left half goes to the one before, the right half
/// to the next. Between them is which one it is.
pub fn turns(l: &Shared, wide: f32, skin: Skin) -> Option<El> {
    let count = l.doc.marks.len();
    if count < 2 {
        return None;
    }
    let inside = wide - 2.0 * PADDING;
    let way = |key: &'static str, name, i, next: bool| {
        let sign = icon(i, 20.0).color(skin.ink());
        let half = skin.button(key, [name, ""], false, el());
        let half = half.size(inside / 2.0, CELL).radius(13.0);
        let sign = sign.absolute(if next { inside / 2.0 - 20.0 } else { 0.0 }, 14.0);
        half.child(sign)
            .on_press(move |s: &mut State| crate::turn(&mut s.link.borrow_mut(), next))
    };
    let which = match l.at_place() {
        Some(i) => text(format!("{}/{count}", i + 1))
            .font(type_::LABEL)
            .color(skin.ink())
            .max_lines(1),
        // Nobody was at one yet, so it says what the arrows are for.
        None => icon(&icons::PLACE, 18.0).color(skin.pale()),
    };
    let which = row()
        .absolute(0.0, 0.0)
        .size(inside, CELL)
        .justify_center()
        .items_center()
        .inert()
        .child(which);
    let all = row()
        .child(way(
            "place-before",
            "The place before",
            &icons::BEFORE,
            false,
        ))
        .child(way("place-next", "The next place", &icons::NEXT, true))
        .child(which);
    Some(float(skin, "turns", all))
}

pub fn places(l: &Shared, edit: &TextEdit, width: f32, skin: Skin) -> El {
    let add = button(
        skin,
        "add-place",
        "Remember this view",
        false,
        sign(skin, false, &icons::PLUS),
    );
    let title = text("Places")
        .font(type_::TITLE)
        .color(skin.ink())
        .grow(1.0);
    let title = row()
        .w_full()
        .pl(12.0)
        .items_center()
        .child(title)
        .child(add.on_press(|s: &mut State| act(s, Act::AddMark)));
    let one = |(i, m): (usize, &denkink_core::doc::Mark)| {
        let first = row().w_full().items_center();
        if l.naming == Some(Naming::Place(i)) {
            let field = crate::field(edit, skin).on_submit(crate::end_naming);
            return first.child(field.grow(1.0).min_w(0.0));
        }
        let old = m.name.clone();
        let name = text(m.name.clone())
            .font(type_::BODY)
            .color(skin.ink())
            .max_lines(1);
        let name = row()
            .key(format!("place-{i}"))
            .role("button")
            .label(m.name.clone())
            .h(CELL)
            .px(12.0)
            .grow(1.0)
            .min_w(0.0)
            .items_center()
            .on_press(move |s: &mut State| act(s, Act::GoToMark(i)))
            .child(name);
        let rename = button(
            skin,
            format!("place-name-{i}"),
            "Rename",
            false,
            sign(skin, false, &icons::PEN),
        );
        let forget = button(
            skin,
            format!("place-remove-{i}"),
            "Forget",
            false,
            sign(skin, false, &icons::DELETE),
        );
        first
            .child(name)
            .child(rename.on_press(move |s: &mut State, tx: &mut Tx| {
                crate::begin_naming(s, Naming::Place(i), &old, tx);
            }))
            .child(forget.on_press(move |s: &mut State| act(s, Act::RemoveMark(i))))
    };
    let hint = l.doc.marks.is_empty().then(|| {
        let hint = text("Press + to remember what you see now.")
            .font(type_::BODY)
            .color(skin.pale());
        row().w_full().h(CELL).px(12.0).items_center().child(hint)
    });
    // Only there if the system is set to reduce motion.
    let fly = l.look.flies.map(|on| {
        let knob = el().size(20.0, 20.0).radius(10.0).fill(Color::WHITE);
        let slot = el()
            .size(44.0, 26.0)
            .radius(13.0)
            .fill(if on { skin.accent() } else { skin.edge() })
            .child(knob.absolute(if on { 21.0 } else { 3.0 }, 3.0));
        let name = "Fly between places";
        row()
            .key("fly")
            .role("switch")
            .label(name)
            .w_full()
            .h(CELL)
            .px(12.0)
            .items_center()
            .on_press(move |s: &mut State| act(s, Act::Fly(!on)))
            .child(text(name).font(type_::BODY).color(skin.ink()).grow(1.0))
            .child(slot)
    });
    col()
        .w(width)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(title)
        .children(l.doc.marks.iter().enumerate().map(one))
        .children(hint)
        .children(fly)
}
