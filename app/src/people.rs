//! Drawing together with people at other computers, as the window shows it: the panel to invite somebody or to
//! join, and the question whether somebody may come in. What happens behind it is in `session`.

use crate::controls::{Controls, Naming, Open, PADDING, Rect};
use crate::face::View;
use crate::link::{End, Guest, Invitation};
use crate::panels::{Skin, name_or_field};
use crate::session::{self, State as Is};
use crate::{State, icons, seats};
use rune::tok::type_;
use rune::{Color, Cursor, El, TextEdit, col, el, row, text};
use std::path::Path;

/// What the person wants.
#[derive(Clone, Debug)]
pub enum Order {
    Share,
    /// With the invitation that was found.
    Join,
    /// Not with it.
    Forget,
    /// Stops sharing, or leaves.
    End,
    LetIn(Guest, bool),
    /// Wants to run the agents at the table of somebody else.
    AskTable,
    /// The answer to somebody who wants that, by their number.
    HandOver(u64, bool),
    /// The microphone on or off.
    Speak(bool),
    /// The camera on or off.
    Show(bool),
}

/// What the system has to allow first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Device {
    Mic,
    Camera,
}

/// What the window knows of all this.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub name: String,
    pub session: Option<session::Seen>,
    /// It was pasted, or the system has opened it.
    pub invited: Option<Invitation>,
    /// How the last one has ended.
    pub note: Option<String>,
    /// The invitation is on the clipboard.
    pub copied: bool,
}

impl Seen {
    /// Who asks to come in.
    pub fn asks(&self) -> Option<&(Guest, String)> {
        self.session.as_ref()?.asking.first()
    }

    /// Who wants to have the table that is here.
    pub fn table_asked(&self) -> Option<&(u64, String)> {
        self.session.as_ref()?.table_asked.first()
    }

    /// None: there is nobody to talk with.
    pub fn voices(&self) -> Option<&session::Voices> {
        self.session.as_ref()?.talk.as_ref()
    }

    /// None: the camera there is off.
    pub fn face_of(&self, who: u16) -> Option<&View> {
        let one = self.voices()?.others.iter().find(|v| v.who == who)?;
        one.face.as_ref()
    }

    pub fn wants_table(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.wants_table)
    }
}

/// What is said at the end. `with`: who had shared it, if it was here already.
pub fn farewell(why: End, with: Option<&str>) -> String {
    match (why, with) {
        (End::Over, Some(n)) => {
            format!("{n} does not share the drawing any more. What you have here is your own copy.")
        }
        (End::Refused, Some(n)) => {
            format!("{n} has ended this for you. What you have here is your own copy.")
        }
        (End::Lost, Some(n)) => format!(
            "The line to {n} does not come back. What you have here is your own copy. Ask for a new invitation to go on together."
        ),
        (End::Version, _) => {
            "The other one has a version of Denkink that does not fit to this one. Both should have the newest.".into()
        }
        (End::Refused, None) => "You were not let in.".into(),
        (End::Over | End::Invalid, None) | (End::Invalid, _) => {
            "This invitation does not count any more. Ask for a new one.".into()
        }
        (End::Lost, None) => {
            "Nobody can be reached with this invitation. Does the other one still share the drawing?".into()
        }
    }
}

// --- The name ---

const NAME: &str = "name";

/// How the person is called for others: as they have said, or as this computer calls them.
pub fn name_in(folder: &Path) -> String {
    let own = std::fs::read_to_string(folder.join(NAME)).ok();
    let own = own.filter(|n| !n.trim().is_empty());
    session::clean_name(&own.unwrap_or_else(name_here))
}

pub fn keep_name(folder: &Path, name: &str) -> anyhow::Result<()> {
    crate::file::write(&folder.join(NAME), session::clean_name(name).as_bytes())
}

/// The first name of the account.
fn name_here() -> String {
    #[cfg(target_os = "macos")]
    {
        use objc2::{msg_send, rc::Retained, runtime::AnyObject};
        #[link(name = "Foundation", kind = "framework")]
        unsafe extern "C" {
            fn NSFullUserName() -> *mut AnyObject;
        }
        // SAFETY: as in NSPathUtilities.h, it gives a string that belongs to nobody. `retain` keeps it as long as
        // its bytes are read.
        let name = unsafe {
            Retained::retain(NSFullUserName()).map(|s| {
                let at: *const std::ffi::c_char = msg_send![&*s, UTF8String];
                match at.is_null() {
                    true => String::new(),
                    false => std::ffi::CStr::from_ptr(at).to_string_lossy().into_owned(),
                }
            })
        };
        let name = name.unwrap_or_default();
        name.split_whitespace().next().unwrap_or("").into()
    }
    #[cfg(not(target_os = "macos"))]
    String::new()
}

// --- The panel ---

const WIDTH: f32 = 340.0;
const LINE: f32 = 34.0;
const GAP: f32 = 6.0;
/// Of small letters, and how many of them are in a line at least.
const HIGH: f32 = 16.0;
const WIDE: usize = 48;

enum Line {
    Title(&'static str),
    Words(String),
    /// The own one.
    Name,
    Person(Guest, String),
    /// The second one is the one that is meant.
    Buttons(Vec<(&'static str, bool, Press)>),
}

#[derive(Clone)]
enum Press {
    Order(Order),
    Copy,
    /// Looks for an invitation on the clipboard.
    Paste,
}

impl Line {
    fn height(&self) -> f32 {
        match self {
            Self::Title(_) => 24.0,
            Self::Words(w) => w.chars().count().div_ceil(WIDE) as f32 * HIGH + 6.0,
            Self::Name | Self::Person(..) | Self::Buttons(_) => LINE,
        }
    }
}

fn lines(s: &Seen) -> Vec<Line> {
    use Line::{Buttons, Name, Person, Title, Words};
    let mut all = Vec::new();
    if s.invited.is_some() {
        all.push(Title("Join a shared drawing?"));
        let left = match s.session.as_ref().map(|s| s.host) {
            Some(true) => " You stop sharing the one you have here.",
            Some(false) => " You leave the session you are in.",
            None => "",
        };
        all.push(Words(format!(
            "It opens as a new drawing, once somebody there lets you in. The one you have here is kept.{left}"
        )));
        all.push(Name);
        all.push(Buttons(vec![
            ("Not now", false, Press::Order(Order::Forget)),
            ("Join", true, Press::Order(Order::Join)),
        ]));
        return all;
    }
    all.extend(s.note.clone().map(Words));
    let Some(now) = &s.session else {
        all.push(Title("Draw together"));
        all.push(Words(
            "Others see this whole drawing on their computer and can change everything in it. You decide who comes in. They keep a copy.".into(),
        ));
        all.push(Name);
        all.push(Buttons(vec![
            ("Paste invitation", false, Press::Paste),
            ("Share this drawing", true, Press::Order(Order::Share)),
        ]));
        all.push(Words(
            "It goes encrypted from computer to computer. To find each other, they use public servers of iroh, which see addresses, but nothing of the drawing.".into(),
        ));
        return all;
    };
    let names: Vec<&str> = now.inside.iter().map(|p| &p.1[..]).collect();
    let host = names.first().copied().unwrap_or("the other one");
    if !now.host {
        let (title, words) = match now.state {
            Is::Calls => ("Joining…", "Looking for the other computer.".into()),
            Is::Asks => ("Joining…", "Somebody there has to let you in.".into()),
            Is::Comes => ("Joining…", "The drawing is on its way.".into()),
            Is::Away => (
                "The line is cut",
                "Draw on. It is tried again and again, and then everybody gets what they have missed.".into(),
            ),
            _ => (
                "Drawing together",
                format!("This is the drawing of {host}. You keep a copy of it."),
            ),
        };
        all.push(Title(title));
        all.push(Words(words));
        all.push(Buttons(vec![("Leave", false, Press::Order(Order::End))]));
        return all;
    }
    all.push(Title("This drawing is shared"));
    if now.state == Is::Opening {
        all.push(Words("The invitation is being made…".into()));
    } else {
        all.push(Words(
            "Send the invitation to somebody. They paste it in their Denkink, and then you let them in.".into(),
        ));
        let copy = if s.copied {
            "Copied"
        } else {
            "Copy invitation"
        };
        all.push(Buttons(vec![(copy, true, Press::Copy)]));
    }
    all.extend(now.inside.iter().map(|(g, n)| Person(*g, n.clone())));
    all.push(Buttons(vec![(
        "Stop sharing",
        false,
        Press::Order(Order::End),
    )]));
    all
}

/// Below the button, in the upper right corner.
pub fn height(s: &Seen) -> f32 {
    let all = lines(s);
    let gaps = all.len().saturating_sub(1) as f32 * GAP;
    all.iter().map(Line::height).sum::<f32>() + gaps + 2.0 * PADDING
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
            .on_press(move |s: &mut State| match &press {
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
        let h = l.height();
        let line = row().w_full().h(h).px(4.0).items_center().gap(6.0);
        match l {
            Line::Title(t) => line.child(text(t).font(type_::TITLE).color(skin.ink())),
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
            Line::Buttons(all) => line.px(0.0).children(all.into_iter().map(button)),
        }
    };
    let all = lines(s).into_iter().map(line);
    col().w_full().h_full().gap(GAP).children(all)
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
    let (fill, ink) = match (cut, on) {
        (true, _) => (skin.alarm(), Color::WHITE),
        (_, true) => (skin.accent(), Color::WHITE),
        _ => (skin.fill(), skin.ink()),
    };
    let e = el()
        .key("people")
        .role("button")
        .label(help)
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

/// Around somebody who speaks, as wide as they are loud.
pub fn ring(level: u8, [w, h]: [f32; 2], radius: f32, color: Color) -> Option<El> {
    let out = 1.0 + f32::from(level);
    (level > 0).then(|| {
        el().absolute(-out, -out)
            .size(w + 2.0 * out, h + 2.0 * out)
            .radius(radius + out)
            .border(out.min(3.0), color)
            .inert()
    })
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
        Some(view) => seats::face(e, view, area[2], skin.accent()),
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
    let e = el()
        .key(key)
        .role("button")
        .label(help)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_kept_and_short() {
        let folder = std::env::temp_dir().join(format!("denkink-name-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!name_in(&folder).is_empty());
        keep_name(&folder, "  Mia\n🎄 ").unwrap();
        assert_eq!(name_in(&folder), "Mia🎄");
        keep_name(&folder, &"x".repeat(100)).unwrap();
        assert_eq!(name_in(&folder).len(), 24);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
