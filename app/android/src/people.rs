//! Drawing together, on a phone: who is there, the panel to invite and to join, and the question whether somebody may
//! come in. What it says is the same as on the Mac.

use crate::bar::{self, CELL};
use crate::desk::SENT;
use crate::{Naming, Open, Shared, State, act, field};
use denkink_core::around::{pen, sign_of};
use denkink_core::board::{Act, Seat, Sign, Way};
use denkink_core::busy;
use denkink_core::contacts::{self, One};
use denkink_core::icons;
use denkink_core::link::Invitation;
use denkink_core::people::{
    Line, OWN, Order, Press, call_of, lines, mine_of, state_of, write_invitation,
};
use denkink_core::skin::Skin;
use rune::tok::type_;
use rune::{Color, El, ScrollSpec, SurfaceFit, TextEdit, Tx, col, el, icon, row, text};

pub fn order(s: &State, o: Order) {
    let mut l = s.link.borrow_mut();
    if matches!(o, Order::Forget) {
        l.people.invited = None;
        l.close();
    } else {
        l.orders.push(o);
    }
    l.wake();
}

/// How large an invitation is that somebody scans.
const CODE: f32 = 232.0;

/// The system has opened a link, or one was pasted. False: this is no invitation.
pub fn invited(s: &State, text: &str) -> bool {
    invited_to(&mut s.link.borrow_mut(), text)
}

pub fn invited_to(l: &mut Shared, text: &str) -> bool {
    let Some(found) = Invitation::find(text) else {
        return false;
    };
    let own = l.session.as_ref().and_then(|s| s.invitation()).cloned();
    match found {
        // The own one, or that of the session one is in.
        Ok(i) if own.as_ref() == Some(&i) => {
            let host = l.session.as_ref().is_some_and(|s| s.is_host());
            l.people.note = host.then(|| OWN.into());
        }
        Ok(i) => {
            (l.people.invited, l.people.note) = (Some(i), None);
            if l.people.goes_at_once() {
                l.orders.push(Order::Join);
            }
        }
        Err(e) => l.people.note = Some(format!("That did not work: {e:#}.")),
    }
    l.show(Open::People);
    l.wake();
    true
}

fn paste(_: &mut State, tx: &mut Tx) {
    tx.read_clipboard(|s: &mut State, c: &rune::ClipboardContent, _| {
        if !invited(s, c.text()) {
            let note = "There is no invitation on the clipboard. Copy the whole link that was sent to you.";
            let mut l = s.link.borrow_mut();
            l.people.note = Some(note.into());
            l.wake();
        }
    });
}

/// As a file, which others can open with a press.
fn send(s: &mut State, tx: &mut Tx) {
    let mut l = s.link.borrow_mut();
    let Some(folder) = l.store.as_ref().map(|k| k.folder().join(SENT)) else {
        return;
    };
    match write_invitation(&folder, &l.people) {
        Ok(path) => {
            l.orders.push(Order::Expect);
            // What it was open for goes on in the system's own sheet.
            l.close();
            drop(l);
            crate::send_file(&path, tx);
        }
        Err(e) => {
            l.people.note = Some(format!("That did not work: {e:#}."));
            l.wake();
        }
    }
}

/// A few words for a moment, below the buttons at the top.
pub fn said(words: &str, skin: Skin) -> El {
    let words = text(words.to_string())
        .font(type_::BODY)
        .color(Color::WHITE);
    row()
        .key("said")
        .px(16.0)
        .py(10.0)
        .items_center()
        .radius(20.0)
        .fill(skin.accent())
        .shadow(2.0, 12.0, skin.shade())
        .inert()
        .child(words.max_lines(3).max_w(310.0))
}

pub fn panel(l: &Shared, name: &TextEdit, width: f32, skin: Skin) -> El {
    let button = |(shown, meant, press): (&'static str, bool, Press)| {
        let e = el()
            .key(format!("people-{shown}"))
            .role("button")
            .label(shown)
            .h(CELL - 4.0)
            .min_w(0.0)
            .grow(1.0)
            .center()
            .radius(12.0)
            .on_press(move |s: &mut State, tx: &mut Tx| match &press {
                Press::Order(o) => order(s, o.clone()),
                Press::Copy | Press::Send => send(s, tx),
                Press::Paste => paste(s, tx),
            });
        let (back, ink) = if meant {
            (skin.accent(), Color::WHITE)
        } else {
            (skin.quiet(), skin.ink())
        };
        e.fill(back)
            .child(text(shown).font(type_::BODY).color(ink).max_lines(1))
    };
    let line = |line: Line| {
        let r = row().w_full().px(4.0).items_center().gap(8.0);
        match line {
            Line::Title(t) => {
                // What goes on says so with the same dots as everywhere.
                let (t, goes_on) = t.strip_suffix('…').map_or((t, false), |t| (t, true));
                r.py(4.0)
                    .items_center()
                    .gap(8.0)
                    .child(text(t).font(type_::TITLE).color(skin.ink()))
                    .children(goes_on.then(|| busy::dots(skin.accent())))
            }
            Line::Words(w) => r.child(
                text(w)
                    .font(type_::BODY)
                    .color(skin.pale())
                    .max_lines(12)
                    .min_w(0.0)
                    .grow(1.0),
            ),
            Line::Name => {
                let r = r
                    .h(CELL)
                    .child(text("Your name").font(type_::BODY).color(skin.pale()));
                if l.naming == Some(Naming::Me) {
                    return r.child(
                        field(name, skin)
                            .on_submit(crate::end_naming)
                            .grow(1.0)
                            .min_w(0.0),
                    );
                }
                let own = l.people.name.clone();
                let shown = if own.is_empty() { "Guest" } else { &own }.to_string();
                let shown = text(shown)
                    .font(type_::BODY)
                    .color(skin.ink())
                    .max_lines(1)
                    .grow(1.0)
                    .min_w(0.0);
                let change = bar::button(
                    skin,
                    "own-name",
                    "Change",
                    false,
                    bar::sign(skin, false, &icons::PEN),
                );
                r.child(shown)
                    .child(change.on_press(move |s: &mut State, tx: &mut Tx| {
                        crate::begin_naming(s, Naming::Me, &own, tx);
                    }))
            }
            Line::Person(guest, name) => {
                let away = bar::button(
                    skin,
                    format!("send-away-{guest}"),
                    "Send away",
                    false,
                    bar::sign(skin, false, &icons::CLOSE),
                );
                let away = away.on_press(move |s: &mut State| order(s, Order::LetIn(guest, false)));
                let name = text(name).font(type_::BODY).color(skin.ink()).max_lines(1);
                r.h(CELL).child(name.min_w(0.0).grow(1.0)).child(away)
            }
            Line::Contact(o, calls) => contact(r, &o, calls, skin),
            Line::Code(link) => {
                let code = denkink_core::qr::pixels(&link);
                // Black on white, also at night: not every camera reads it the other way round.
                let code = code.map(|px| {
                    el().key("people-code")
                        .label("Invitation, to be scanned")
                        .size(CODE, CODE)
                        .radius(8.0)
                        .pixels_fit(&px, SurfaceFit::Fit)
                });
                r.justify_center().children(code)
            }
            Line::Buttons(all) => r.px(0.0).children(all.into_iter().map(button)),
        }
    };
    let seats = l.others.seats.iter().map(|s| seat(s, skin));
    col()
        .w(width)
        .gap(8.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .children(lines(&l.people, true).into_iter().map(line))
        .children(seats)
}

/// A press anywhere on the line calls them, and the cross asks whether they are to go.
fn contact(line: El, o: &One, calls: bool, skin: Skin) -> El {
    let (shown, does) = state_of(o);
    let id = o.id();
    let dot = if o.here { skin.good() } else { skin.edge() };
    let ink = if o.blocked { skin.pale() } else { skin.ink() };
    let word = if o.here || o.blocked {
        skin.accent()
    } else {
        skin.pale()
    };
    let name = text(o.name.clone())
        .font(type_::BODY)
        .color(ink)
        .max_lines(1);
    let device = text(o.device.name()).font(type_::LABEL).color(skin.pale());
    let inside = row()
        .h(CELL)
        .min_w(0.0)
        .grow(1.0)
        .px(4.0)
        .gap(10.0)
        .items_center()
        .child(el().size(10.0, 10.0).radius(5.0).fill(dot))
        .child(name.min_w(0.0))
        .child(device)
        .child(el().grow(1.0));
    let inside = if calls {
        let word = text(shown).font(type_::BODY).color(word).max_lines(1);
        inside
            .key(format!("contact-{id}"))
            .role("button")
            .label(format!("{} {shown}", o.name))
            .on_press(move |s: &mut State| order(s, Order::Contact(does.clone())))
            .child(word)
    } else {
        inside
    };
    let key = o.key;
    let cross = bar::sign(skin, false, &icons::CLOSE).opacity(0.5);
    let away = bar::button(skin, format!("remove-{id}"), "Remove", false, cross);
    let away = away.on_press(move |s: &mut State| {
        order(s, Order::Contact(contacts::Order::Ask(Some(key))));
    });
    line.px(0.0).child(inside).child(away)
}

/// Somebody who is there. A press goes to where they are.
fn seat(s: &Seat, skin: Skin) -> El {
    let who = s.who;
    let away = s.way.and_then(sign_of);
    let kind = if s.agent { "an agent" } else { "" };
    let place = match (s.way, away) {
        (None, _) => String::new(),
        (_, None) => "here".into(),
        (_, Some((_, place))) => place.to_string(),
    };
    let about: Vec<&str> = [kind, &place]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    row()
        .key(format!("seat-{who}"))
        .role("button")
        .label(s.name.clone())
        .w_full()
        .h(CELL)
        .px(4.0)
        .gap(10.0)
        .items_center()
        .on_press(move |s: &mut State| {
            s.link.borrow_mut().close();
            act(s, Act::GoTo(who));
        })
        .child(face(s, 30.0, skin))
        .child(
            text(s.name.clone())
                .font(type_::BODY)
                .color(skin.ink())
                .max_lines(1)
                .min_w(0.0)
                .grow(1.0),
        )
        .child(
            text(about.join(", "))
                .font(type_::LABEL)
                .color(skin.pale())
                .max_lines(1),
        )
}

/// The first letter in the own color. An agent has corners, a person is round.
fn face(s: &Seat, size: f32, skin: Skin) -> El {
    let first: String = s
        .name
        .chars()
        .take(1)
        .flat_map(char::to_uppercase)
        .collect();
    let font = rune::TextStyle::new(size * 0.45, 650.0);
    el().size(size, size)
        .center()
        .radius(if s.agent { size * 0.28 } else { size / 2.0 })
        .fill(pen(s.color, skin))
        .child(text(first).font(font).color(Color::WHITE))
}

/// On the button that opens all this: who is there, up to two and a number.
pub fn button(l: &Shared, skin: Skin) -> El {
    let all = &l.others.seats;
    let on = l.open == Some(Open::People);
    let shared = l.people.session.is_some() || l.people.kept.is_some();
    let inside = match &all[..] {
        [] => bar::sign(skin, on || shared, &icons::PEOPLE),
        [one] => face(one, 28.0, skin),
        [one, ..] => {
            let more = text(format!("+{}", all.len() - 1))
                .font(type_::LABEL)
                .color(skin.ink());
            row()
                .gap(3.0)
                .items_center()
                .child(face(one, 24.0, skin))
                .child(more)
        }
    };
    bar::button(skin, "people", "Draw together", on, inside).on_press(|s: &mut State| {
        let mut l = s.link.borrow_mut();
        if l.open == Some(Open::People) {
            l.close();
        } else {
            l.show(Open::People);
        }
    })
}

/// Somebody wants to come in, or wants one to come.
pub fn knock(l: &Shared, width: f32, skin: Skin) -> Option<El> {
    let (question, yes, meant): (_, _, fn(u64, bool) -> Order);
    let (mut guest, mut below) = (0, false);
    if let Some((g, name)) = l.people.asks() {
        (guest, question, yes) = (*g, format!("{name} wants to come in"), "Let in");
        meant = Order::LetIn;
    } else if let Some(call) = call_of(&l.people) {
        (question, yes) = call;
        meant = |_, yes| Order::Contact(contacts::Order::Answer(yes));
    } else {
        // It is longer, so the buttons are below it.
        (question, yes) = mine_of(&l.people)?;
        meant = |_, yes| Order::KeepMine(yes);
        below = true;
    }
    let answer = |key: &'static str, shown: &'static str, yes: bool| {
        let (back, ink) = if yes {
            (skin.accent(), Color::WHITE)
        } else {
            (skin.quiet(), skin.ink())
        };
        el().key(key)
            .role("button")
            .label(shown)
            .h(CELL - 6.0)
            .px(14.0)
            .center()
            .radius(12.0)
            .fill(back)
            .on_press(move |s: &mut State| order(s, meant(guest, yes)))
            .child(text(shown).font(type_::BODY).color(ink))
    };
    let words = text(question)
        .font(type_::BODY)
        .color(skin.ink())
        .max_lines(if below { 5 } else { 2 });
    if below {
        let no = answer("knock-no", "No", false);
        let both = row().w_full().gap(8.0).justify_end().child(no);
        let both = both.child(answer("knock-yes", yes, true));
        let inside = col()
            .w(width)
            .gap(10.0)
            .padding(6.0)
            .child(words)
            .child(both);
        return Some(bar::float(skin, "knock", inside));
    }
    let inside = row()
        .w(width)
        .gap(8.0)
        .items_center()
        .pl(6.0)
        .child(words.min_w(0.0).grow(1.0))
        .child(answer("knock-no", "No", false))
        .child(answer("knock-yes", yes, true));
    Some(bar::float(skin, "knock", inside))
}

/// At the edge: something is new there. A press goes to it.
pub fn sign(s: &Sign, [from, to]: [[f32; 2]; 2], skin: Skin) -> El {
    const WIDE: f32 = 58.0;
    let way = s.way;
    let (i, place) = sign_of(way).unwrap_or((&icons::DEEPER, "here"));
    let count = if s.count > 99 {
        "99+".into()
    } else {
        s.count.to_string()
    };
    let ([left, top], [right, bottom]) = (from, [to[0] - WIDE, to[1]]);
    let middle = (left + right) / 2.0;
    let center = (top + bottom - CELL) / 2.0;
    let [x, y] = match way {
        Way::Left => [left, center],
        Way::Right => [right, center],
        Way::Up => [middle, top],
        Way::Down | Way::Here => [middle, bottom - CELL],
        Way::In => [middle - WIDE - 8.0, bottom - CELL],
        Way::Out => [middle + WIDE + 8.0, bottom - CELL],
    };
    let inside = row()
        .size(WIDE, 32.0)
        .center()
        .items_center()
        .gap(3.0)
        .radius(16.0)
        .fill(skin.fill())
        .border(1.5, pen(s.color, skin))
        .shadow(2.0, 8.0, skin.shade())
        .child(icon(i, 17.0).color(skin.ink()))
        .child(text(count.clone()).font(type_::LABEL).color(skin.ink()));
    el().key(format!("new-{way:?}"))
        .role("button")
        .label(format!("{count} new, {place}"))
        .absolute(x, y)
        .size(WIDE, CELL)
        .center()
        .on_press(move |s: &mut State| act(s, Act::GoToNew(way)))
        .child(inside)
}
