//! Drawing together with people at other computers, as the window shows it: the panel to invite somebody or to
//! join, and the question whether somebody may come in. What happens behind it is in `session`.

use crate::controls::{Controls, Naming, Open, PADDING, Rect};
use crate::panels::{Skin, name_or_field};
use crate::session::{self, State as Is};
use crate::{State, icons, seats};
use denkink_core::around::{face, ring};
use denkink_core::busy;
use denkink_core::contacts::One;
use rune::tok::type_;
use rune::{Color, Cursor, El, ScrollSpec, SurfaceFit, TextEdit, col, el, row, text};

/// What the system has to allow first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Device {
    Mic,
    Camera,
}

// --- The panel ---

pub use denkink_core::people::*;

const WIDTH: f32 = 340.0;
const LINE: f32 = 34.0;
const GAP: f32 = 6.0;
const CODE: f32 = 216.0;
/// Of small letters, and how many of them are in a line at least.
const HIGH: f32 = 16.0;
const WIDE: usize = 48;

fn height_of(l: &Line) -> f32 {
    match l {
        Line::Title(_) => 24.0,
        Line::Code(_) => CODE,
        Line::Words(w) => w.chars().count().div_ceil(WIDE) as f32 * HIGH + 6.0,
        Line::Name | Line::Person(..) | Line::Contact(..) | Line::Buttons(_) => LINE,
    }
}

/// Below the button, in the upper right corner.
pub fn height(s: &Seen) -> f32 {
    let all = lines(s, false);
    let gaps = all.len().saturating_sub(1) as f32 * GAP;
    all.iter().map(height_of).sum::<f32>() + gaps + 2.0 * PADDING
}

pub fn area(window: [f32; 2], height: f32) -> Rect {
    let y = seats::BELOW;
    let h = height.min(window[1] - y - 90.0);
    [window[0] - seats::EDGE - WIDTH, y, WIDTH, h]
}

pub fn panel(s: &Seen, c: &Controls, name: &TextEdit, skin: Skin) -> El {
    let button = |(shown, meant, press): (&'static str, bool, Press)| {
        let e = el()
            .key(format!("people-{shown}"))
            .role("button")
            .label(shown)
            .h(32.0)
            .min_w(0.0)
            .grow(1.0)
            .center()
            .radius(8.0)
            .cursor(Cursor::Default)
            .on_press(move |s: &mut State, tx: &mut rune::Tx| match &press {
                Press::Send => crate::send_invitation(s, tx),
                Press::Order(o) => crate::order_people(s, o.clone()),
                Press::Copy => crate::copy_invitation(s),
                Press::Paste => crate::paste_invitation(s),
            });
        let e = match meant {
            true => e.fill(skin.accent()),
            false => e.fill(skin.quiet()).hover(skin.edge()),
        };
        let color = if meant { Color::WHITE } else { skin.ink() };
        e.child(text(shown).font(type_::BODY).color(color).max_lines(1))
    };
    let line = |l: Line| {
        let h = height_of(&l);
        let line = row().w_full().h(h).px(4.0).items_center().gap(6.0);
        match l {
            Line::Title(t) => {
                // What goes on says so with the same dots as everywhere.
                let (t, goes_on) = t.strip_suffix('…').map_or((t, false), |t| (t, true));
                line.child(text(t).font(type_::TITLE).color(skin.ink()))
                    .children(goes_on.then(|| busy::dots(skin.accent())))
            }
            Line::Words(w) => line.child(
                text(w)
                    .font(type_::LABEL)
                    .color(skin.pale())
                    .max_lines(9)
                    .min_w(0.0)
                    .grow(1.0),
            ),
            Line::Name => {
                let named = c.naming == Some(Naming::Me);
                let own = s.name.clone();
                let label = text("Your name").font(type_::BODY).color(skin.pale());
                let line = line
                    .child(label)
                    .child(name_or_field(&s.name, named, name, true, skin));
                if named {
                    return line;
                }
                let change = skin.small("people-name".into(), ["Change", ""], &icons::PEN);
                line.child(change.on_press(move |s: &mut State, tx: &mut rune::Tx| {
                    crate::begin_naming(s, Naming::Me, &own, tx)
                }))
            }
            Line::Person(guest, name) => {
                let help = ["Send away", ""];
                let away = skin.small(format!("send-away-{guest}"), help, &icons::CLOSE);
                let away = away.on_press(move |s: &mut State| {
                    crate::order_people(s, Order::LetIn(guest, false))
                });
                let name = text(name).font(type_::BODY).color(skin.ink()).max_lines(1);
                line.child(name.min_w(0.0).grow(1.0)).child(away)
            }
            Line::Contact(o, calls) => contact(line, &o, calls, skin),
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
                line.justify_center().children(code)
            }
            Line::Buttons(all) => line.px(0.0).children(all.into_iter().map(button)),
        }
    };
    let all = lines(s, false).into_iter().map(line);
    col()
        .w_full()
        .h_full()
        .gap(GAP)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .children(all)
}

/// A press anywhere on the line calls them, and the cross asks whether they are to go.
fn contact(line: El, o: &One, calls: bool, skin: Skin) -> El {
    let (shown, order) = state_of(o);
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
        .h_full()
        .min_w(0.0)
        .grow(1.0)
        .px(4.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .child(el().size(8.0, 8.0).radius(4.0).fill(dot))
        .child(name.min_w(0.0))
        .child(device)
        .child(el().grow(1.0));
    let inside = if calls {
        let word = text(shown).font(type_::LABEL).color(word).max_lines(1);
        inside
            .key(format!("contact-{id}"))
            .role("button")
            .label(format!("{} {shown}", o.name))
            .cursor(Cursor::Default)
            .hover(skin.quiet())
            .on_press(move |s: &mut State| {
                crate::order_people(s, Order::Contact(order.clone()));
            })
            .child(word)
    } else {
        inside
    };
    let key = o.key;
    let away = skin.small(format!("remove-{id}"), ["Remove", ""], &icons::CLOSE);
    let away = away.on_press(move |s: &mut State| {
        let ask = denkink_core::contacts::Order::Ask(Some(key));
        crate::order_people(s, Order::Contact(ask));
    });
    line.px(0.0).child(inside).child(away)
}

/// Says something for a moment, where the panel was. Nothing is there to be pressed, and the pointer goes through it.
pub fn said(words: &str, window: [f32; 2], skin: Skin) -> El {
    let [x, y, w, _] = area(window, 0.0);
    let words = row()
        .h(36.0)
        .px(14.0)
        .gap(8.0)
        .items_center()
        .radius(18.0)
        .fill(skin.accent())
        .shadow(2.0, 12.0, skin.shade())
        .child(rune::icon(&icons::DONE, 16.0).color(Color::WHITE))
        .child(
            text(words.to_string())
                .font(type_::BODY)
                .color(Color::WHITE)
                .max_lines(1),
        );
    row()
        .key("said")
        .absolute(x, y)
        .w(w)
        .justify_end()
        .inert()
        .child(words)
        .transition(rune::Transition::opacity())
}

/// The button beside the seats. It is blue as long as others can see the drawing.
pub fn button(s: &Seen, [x, y, w, h]: Rect, skin: Skin) -> El {
    let on = s.session.is_some();
    let cut = s.session.as_ref().is_some_and(|s| s.state == Is::Away);
    let help = match &s.session {
        _ if cut => "The line is cut",
        Some(s) if s.host => "This drawing is shared",
        Some(s) if matches!(s.state, Is::Calls | Is::Asks | Is::Comes) => "Joining…",
        Some(_) => "Drawing together",
        None => "Draw together with others (⇧J)",
    };
    let waits = waits_for(s);
    let help = waits
        .clone()
        .unwrap_or_else(|| crate::skin::keys(help).into_owned());
    let (fill, ink) = match (cut, on) {
        (true, _) => (skin.alarm(), Color::WHITE),
        (_, true) => (skin.accent(), Color::WHITE),
        _ if waits.is_some() => (skin.fill(), skin.accent()),
        _ => (skin.fill(), skin.ink()),
    };
    let e = el()
        .key("people")
        .role("button")
        .label(help.clone())
        .help(help)
        .absolute(x, y)
        .size(w, h)
        .center()
        .radius(h / 2.0)
        .fill(fill)
        .border(1.0, if on { fill } else { skin.edge() })
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .on_press(|s: &mut State| s.0.borrow_mut().controls.toggle(Open::People));
    let e = if on { e } else { e.hover(skin.quiet()) };
    e.child(rune::icon(&icons::PEOPLE, 18.0).color(ink))
}

/// The own microphone, left of that button as long as somebody else is there.
pub fn mic(v: &session::Voices, [x, y, w, h]: Rect, skin: Skin) -> El {
    let (help, sign) = match v.on {
        true => ("Turn your microphone off (⇧M)", &icons::MIC),
        false => ("Turn your microphone on (⇧M)", &icons::MIC_OFF),
    };
    own("mic", help, Some(sign), v.on, [x, y, w, h], skin)
        .on_press(|s: &mut State| crate::turn_device(s, Device::Mic))
        .children(ring(v.own, [w, h], h / 2.0, skin.accent().alpha(0.55)))
}

/// The own camera beside it. Once it is on, one sees oneself in it.
pub fn camera(v: &session::Voices, area: Rect, skin: Skin) -> El {
    let (help, sign) = match v.shows {
        true => ("Turn your camera off (⇧V)", Some(&icons::CAMERA)),
        false => ("Turn your camera on (⇧V)", Some(&icons::CAMERA_OFF)),
    };
    let e = own(
        "camera",
        help,
        sign.filter(|_| v.face.is_none()),
        v.shows,
        area,
        skin,
    )
    .on_press(|s: &mut State| crate::turn_device(s, Device::Camera));
    match &v.face {
        Some(view) => face(e, view, area[2], skin.accent()),
        None => e,
    }
}

/// A device of the one here, blue as long as it is on.
fn own(
    key: &'static str,
    help: &'static str,
    sign: Option<&'static rune::Icon>,
    on: bool,
    [x, y, w, h]: Rect,
    skin: Skin,
) -> El {
    let help = crate::skin::keys(help).into_owned();
    let e = el()
        .key(key)
        .role("button")
        .label(help.clone())
        .help(help)
        .absolute(x, y)
        .size(w, h)
        .center()
        .radius(h / 2.0)
        .cursor(Cursor::Default)
        .keyboard_focus_only();
    let (e, ink) = if on {
        (e.fill(skin.accent()), Color::WHITE)
    } else {
        let e = e.fill(skin.fill()).border(1.0, skin.edge());
        (e.hover(skin.quiet()), skin.pale())
    };
    e.children(sign.map(|s| rune::icon(s, 18.0).color(ink)))
}
