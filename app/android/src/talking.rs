//! Talking with those who draw along, and seeing them: the own microphone and camera, and below them who can be heard
//! or seen. As on the Mac both are off at the beginning, and the system asks once whether they may be used.

use crate::bar::{self, CELL};
use crate::{Shared, State, act, people};
use denkink_core::around::{face, pen, ring};
use denkink_core::board::{Act, Seat};
use denkink_core::face::View;
use denkink_core::icons;
use denkink_core::people::Order;
use denkink_core::session::Voice;
use denkink_core::skin::Skin;
use rune::{Color, El, Transition, el, icon, row, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Mic,
    Camera,
}

/// How large somebody is: with a letter, with a face, and with one that was made large.
const LETTER: f32 = 42.0;
const FACE: f32 = 64.0;
const LARGE: f32 = 190.0;
const APART: f32 = 12.0;
/// The one who shares sees up to so many here. All of them are in the panel.
const MOST: usize = 5;

/// Turns the microphone or the camera on or off. The system asks the person the first time.
fn turn(s: &State, device: Device) {
    let (answers, wake) = {
        let l = s.link.borrow();
        let Some(v) = l.people.voices() else { return };
        let off = match device {
            Device::Mic => v.on.then_some(Order::Speak(false)),
            Device::Camera => v.shows.then_some(Order::Show(false)),
        };
        if let Some(o) = off {
            drop(l);
            return people::order(s, o);
        }
        (l.answers.clone(), l.waking())
    };
    crate::may_use(device, move |yes| {
        answers.lock().expect("an answer").push((device, yes));
        wake();
    });
}

/// The answers of the system, which can come long after the press.
pub fn answer(l: &mut Shared) {
    let may = l.may_photo.lock().expect("an answer").take();
    match may {
        Some(true) if !crate::photo() => l.note = Some("There is no camera here.".into()),
        Some(false) => l.note = Some(refused("camera")),
        _ => {}
    }
    if may.is_some() {
        l.wake();
    }
    let answers = std::mem::take(&mut *l.answers.lock().expect("an answer"));
    for (device, yes) in answers {
        let (order, name) = match device {
            Device::Mic => (Order::Speak(true), "microphone"),
            Device::Camera => (Order::Show(true), "camera"),
        };
        if yes {
            l.orders.push(order);
        } else {
            l.note = Some(refused(name));
        }
        l.wake();
    }
}

fn refused(name: &str) -> String {
    format!(
        "Android does not let Denkink use the {name}. You can change that in the settings of the phone, below Apps, \
         Denkink, Permissions."
    )
}

/// `end`: the upper right corner of all this. `lies`: from there it goes to the left, else down.
pub fn view(l: &Shared, end: [f32; 2], lies: bool, skin: Skin) -> Vec<El> {
    let Some(v) = l.people.voices() else {
        return Vec::new();
    };
    let round = |on: bool, i| {
        let (back, ink) = if on {
            (skin.accent(), Color::WHITE)
        } else {
            (skin.quiet(), skin.ink())
        };
        let e = el().size(38.0, 38.0).radius(19.0).center().fill(back);
        e.child(icon(i, 22.0).color(ink))
    };
    let (name, sign) = match v.on {
        true => ("Turn your microphone off", &icons::MIC),
        false => ("Turn your microphone on", &icons::MIC_OFF),
    };
    let loud = ring(v.own, [38.0; 2], 19.0, skin.accent().alpha(0.55));
    let mic = bar::button(skin, "mic", name, false, round(v.on, sign).children(loud))
        .on_press(|s: &mut State| turn(s, Device::Mic));
    let (name, sign) = match v.shows {
        true => ("Turn your camera off", &icons::CAMERA),
        false => ("Turn your camera on", &icons::CAMERA_OFF),
    };
    // Once it is on, one sees oneself in it.
    let own = match &v.face {
        Some(view) => face(el().size(42.0, 42.0), view, 42.0, skin.accent()),
        None => round(v.shows, sign),
    };
    let camera = bar::button(skin, "camera", name, false, own)
        .on_press(|s: &mut State| turn(s, Device::Camera));
    let wide = bar::surface_height(2);
    let both = bar::float(skin, "talk", row().child(mic).child(camera));
    let mut all = vec![both.absolute(end[0] - wide, end[1])];
    // That somebody cannot be heard or seen only matters once anybody can.
    let talks = v.on || v.others.iter().any(|o| o.on);
    let shown = v.others.iter().filter(|o| talks || o.face.is_some());
    let seat = |o: &Voice| l.others.seats.iter().find(|s| s.who == o.who);
    let mut at = match lies {
        true => [end[0] - wide - APART, end[1]],
        false => [end[0], end[1] + CELL + 2.0 * APART + 4.0],
    };
    for (o, s) in shown.filter_map(|o| Some((o, seat(o)?))).take(MOST) {
        let size = match &o.face {
            Some(_) if l.large == Some(o.who) => LARGE,
            Some(_) => FACE,
            None => LETTER,
        };
        all.push(one(s, o, [at[0] - size, at[1]], size, skin));
        at[usize::from(!lies)] += (size + APART) * if lies { -1.0 } else { 1.0 };
    }
    all
}

/// Somebody else. A press makes a face large, or small again. Without one it leads to where they are, as in the panel.
fn one(s: &Seat, o: &Voice, [x, y]: [f32; 2], size: f32, skin: Skin) -> El {
    let (who, color, sees) = (s.who, pen(s.color, skin), o.face.is_some());
    let e = el()
        .key(format!("voice-{who}"))
        .role("button")
        .label(s.name.clone())
        .absolute(x, y)
        .size(size, size)
        .radius(size / 2.0)
        .center()
        .fill(color)
        .shadow(2.0, 10.0, skin.shade())
        .on_press(move |s: &mut State| {
            if !sees {
                return act(s, Act::GoTo(who));
            }
            let mut l = s.link.borrow_mut();
            l.large = (l.large != Some(who)).then_some(who);
            l.wake();
        });
    let e = inside(e, s, o.face.as_ref(), size, color);
    let e = e.children(ring(o.level, [size; 2], size / 2.0, color.alpha(0.55)));
    let quiet = (!o.on).then(|| {
        // On the edge of the circle.
        let at = size * 0.86 - 9.0;
        el().absolute(at, at)
            .size(18.0, 18.0)
            .center()
            .radius(9.0)
            .fill(skin.fill())
            .border(1.0, skin.edge())
            .inert()
            .child(icon(&icons::MIC_OFF, 13.0).color(skin.pale()))
    });
    e.children(quiet).transition(Transition::opacity())
}

fn inside(e: El, s: &Seat, view: Option<&View>, size: f32, color: Color) -> El {
    if let Some(view) = view {
        return face(e, view, size, color);
    }
    let first = s.name.chars().take(1).flat_map(char::to_uppercase);
    let font = rune::TextStyle::new(size * 0.45, 650.0);
    let first: String = first.collect();
    e.child(text(first).font(font).color(Color::WHITE))
}
