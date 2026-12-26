//! Drawing together with people at other computers, as every window shows it: what one can ask for, and what is said
//! about it. What happens behind it is in `session`.

use crate::contacts::{self, One};
use crate::face::View;
use crate::link::{End, Guest, Invitation};
use crate::session::{self, State as Is};
use crate::store::{Picture, Store, title_of};
use anyhow::Context as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
    Contact(contacts::Order),
    /// The invitation is on its way to somebody.
    Expect,
    /// Whether the own version stays as a drawing of its own, see `Mine`.
    KeepMine(bool),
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
    /// A few words that are shown for a moment, and since when.
    pub said: Option<(Instant, String)>,
    pub contacts: contacts::Seen,
    /// The drawing that is open is shared for good: with whom, and whether it is from here.
    pub kept: Option<(String, bool)>,
    /// Something that was changed here while one was alone does not count. The own version is a drawing of its own now.
    pub mine: Option<Mine>,
}

/// It is there already when the question comes, so nothing is lost if nobody answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Mine {
    pub path: PathBuf,
    /// Who has changed the same.
    pub with: String,
}

/// How long that is.
pub const SAID: Duration = Duration::from_millis(2200);

impl Seen {
    /// The person has said how they are called, or the computer knows it.
    pub fn is_named(&self) -> bool {
        !self.name.is_empty() && self.name != session::clean_name("")
    }

    /// Whoever opens an invitation wants to go there. One is only asked if something is lost by that, or if nobody
    /// would know who comes.
    pub fn goes_at_once(&self) -> bool {
        self.is_named() && self.session.is_none()
    }

    /// Nobody sees it any more. True: just now.
    pub fn forget_said(&mut self) -> bool {
        self.said
            .take_if(|s| s.0.elapsed() >= stays(&s.1))
            .is_some()
    }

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
        (End::Paused, Some(n)) => format!("{n} has closed this drawing."),
        (End::Paused, None) => "They have closed this drawing.".into(),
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

// --- The invitation as a file ---

/// Apps for messages do not make a link of ours one that can be pressed, but they open files. This is how it ends.
pub const INVITATION: &str = "denkink";

/// Writes it into this folder, called after who invites.
pub fn write_invitation(folder: &Path, s: &Seen) -> anyhow::Result<PathBuf> {
    let link = s.session.as_ref().and_then(|s| s.invitation.as_ref());
    let link = link.context("there is no invitation yet")?;
    let name: String = s
        .name
        .chars()
        .filter(|c| c.is_alphanumeric() || " -".contains(*c))
        .collect();
    let name = match name.trim() {
        n if s.is_named() && !n.is_empty() => format!("{n} invites you"),
        _ => "Denkink invitation".into(),
    };
    let path = folder.join(format!("{name}.{INVITATION}"));
    let text = format!("Open this with Denkink to draw together.\n{link}\n");
    crate::file::write(&path, text.as_bytes())?;
    Ok(path)
}

pub fn is_invitation(path: &Path) -> bool {
    let end = path.extension();
    end.is_some_and(|e| e.eq_ignore_ascii_case(INVITATION))
}

/// The invitation in a file, whatever that is called. None: it is something else.
pub fn invitation_in(b: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(b).ok().filter(|t| t.len() <= 4096)?;
    text.contains(crate::link::SCHEME).then(|| text.into())
}

/// What one hears who opens the own one.
pub const OWN: &str =
    "This is your own invitation. Send it to somebody else, and they come to this drawing.";

/// What is in such a file. It may come from anybody.
pub fn read_invitation(path: &Path) -> anyhow::Result<String> {
    use std::io::Read as _;
    let mut b = Vec::new();
    std::fs::File::open(path)?.take(4096).read_to_end(&mut b)?;
    Ok(String::from_utf8_lossy(&b).into_owned())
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

/// A line of the panel for all this.
pub enum Line {
    /// An invitation for the camera of a phone.
    Code(String),
    Title(&'static str),
    Words(String),
    /// The own one.
    Name,
    Person(Guest, String),
    /// Whether one can be called to this drawing by a press.
    Contact(One, bool),
    /// The second one is the one that is meant.
    Buttons(Vec<(&'static str, bool, Press)>),
}

#[derive(Clone)]
pub enum Press {
    Order(Order),
    Copy,
    /// Opens the system's own sheet for that, with the invitation as a file.
    Send,
    /// Looks for an invitation on the clipboard.
    Paste,
}

/// For the button that opens the panel, while nobody else is there.
pub fn waits_for(s: &Seen) -> Option<String> {
    let (with, _) = s.kept.as_ref().filter(|_| s.session.is_none())?;
    Some(format!(
        "Shared with {with}. It goes on when you both have it open"
    ))
}

fn trouble(s: &contacts::Seen) -> Option<Line> {
    let why = s.trouble.as_ref()?;
    Some(Line::Words(format!("No contacts now: {why}.")))
}

/// What a press on a contact does, and the word for how it stands with them.
pub fn state_of(o: &One) -> (&'static str, contacts::Order) {
    let invite = contacts::Order::Invite(o.key);
    match () {
        () if o.blocked => ("Unblock", contacts::Order::Unblock(o.key)),
        () if o.invited && o.here => ("Called…", invite),
        () if o.invited => ("Called, once there", invite),
        () if o.here => ("Invite", invite),
        () => ("Offline", invite),
    }
}

/// The question at the top of the window when somebody calls.
pub fn call_of(s: &Seen) -> Option<(String, &'static str)> {
    let c = s.contacts.call.as_ref()?;
    let yes = if s.session.is_some() {
        "Leave and join"
    } else {
        "Join"
    };
    Some((format!("{} calls you to “{}”", c.name, c.title), yes))
}

/// The question when somebody else has changed the same in the meantime.
pub fn mine_of(s: &Seen) -> Option<(String, &'static str)> {
    let m = s.mine.as_ref()?;
    let with = &m.with;
    let question = format!(
        "You and {with} changed the same things while apart. The version of {with} is in the drawing now. Keep yours as a copy?"
    );
    Some((question, "Keep a copy"))
}

/// Puts the own version aside, and the window asks about it.
pub fn overruled(s: &mut Seen, with: String, p: Picture, store: &mut Store) {
    let path = store.save_beside(p, "my version");
    // That all changes are in is not the whole truth now.
    s.said = None;
    s.mine = Some(Mine { path, with });
}

/// The answer to that. Returns what to say.
pub fn keep_mine(s: &mut Seen, yes: bool, store: &mut Store) -> Option<String> {
    let m = s.mine.take()?;
    if yes {
        return Some(format!("Saved as “{}”", title_of(&m.path)));
    }
    // It may still be on its way.
    store.settle();
    if m.path != store.path
        && let Err(e) = std::fs::remove_file(&m.path)
    {
        eprintln!("the copy is still there: {e}");
    }
    None
}

/// What is said when two are together again.
pub fn together(r: &session::Return) -> String {
    let who = &r.name;
    let first = match r.host {
        true => format!("{who} is back"),
        false => format!("Together with {who} again"),
    };
    match (r.mine, r.theirs) {
        (true, true) => format!("{first}. All changes are in"),
        (false, true) if r.host => format!("{first} and has changed something"),
        (false, true) => format!("{first}. There is something new"),
        (true, false) if r.host => format!("{first} and sees what is new"),
        (true, false) => format!("{first}. Your changes are in"),
        (false, false) => first,
    }
}

/// How long some words are shown.
pub fn stays(words: &str) -> Duration {
    SAID + Duration::from_millis(45) * words.chars().count().saturating_sub(24) as u32
}

/// What the panel says and offers now. `sends`: here, nothing goes over the clipboard.
pub fn lines(s: &Seen, sends: bool) -> Vec<Line> {
    use Line::{Buttons, Contact, Name, Person, Title, Words};
    let mut all = Vec::new();
    let known = &s.contacts;
    if let Some(o) = known.asked() {
        all.push(Title("Remove this contact?"));
        all.push(Words(format!(
            "{} does not see any more when you are here, and has to knock again. Blocked, they cannot even do that. They are not told, and keep what you have drawn together.",
            o.name
        )));
        let button = |shown, meant, o| (shown, meant, Press::Order(Order::Contact(o)));
        all.push(Buttons(vec![
            button("Cancel", false, contacts::Order::Ask(None)),
            button("Block", false, contacts::Order::Remove(o.key, true)),
            button("Remove", true, contacts::Order::Remove(o.key, false)),
        ]));
        return all;
    }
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
    if let (None, Some((with, false))) = (&s.session, &s.kept) {
        all.push(Title("Shared with somebody"));
        all.push(Words(format!(
            "This is the drawing of {with}. You are together again as soon as you both have it open. What each of you draws until then comes together."
        )));
        all.push(Buttons(vec![("Leave", false, Press::Order(Order::End))]));
        return all;
    }
    let Some(now) = &s.session else {
        all.push(Title("Draw together"));
        if known.all.is_empty() {
            all.push(Words(
                "Others see this whole drawing on their computer and can change everything in it. You decide who comes in. They keep a copy.".into(),
            ));
        } else {
            all.push(Words(
                "A tap on a name shares this drawing and calls them.".into(),
            ));
            all.extend(known.all.iter().map(|o| Contact(o.clone(), true)));
        }
        all.extend(trouble(known));
        all.push(Name);
        all.push(Buttons(vec![
            ("Paste invitation", false, Press::Paste),
            ("Share this drawing", true, Press::Order(Order::Share)),
        ]));
        if known.all.is_empty() {
            all.push(Words(
                "It goes encrypted from computer to computer. To find each other, they use public servers of iroh, which see addresses, but nothing of the drawing.".into(),
            ));
        } else {
            let (shown, on) = match known.visible {
                true => ("Appear offline", false),
                false => ("Show contacts that I am here", true),
            };
            let order = Order::Contact(contacts::Order::BeVisible(on));
            all.push(Buttons(vec![(shown, on, Press::Order(order))]));
        }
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
            "Whoever scans this with the camera of a phone is in. Or send it: the first one who opens it is in, everybody else knocks.".into(),
        ));
        all.extend(now.invitation.clone().map(Line::Code));
        let copy = ("Copy invitation", false, Press::Copy);
        let send = |shown| (shown, true, Press::Send);
        // On a phone nothing but this may be in sight below the code.
        let stop = ("Stop sharing", false, Press::Order(Order::End));
        all.push(Buttons(match sends {
            true => vec![stop, send("Send invitation")],
            false => vec![copy, send("Send…")],
        }));
    }
    all.extend(now.inside.iter().map(|(g, n)| Person(*g, n.clone())));
    let others = known.all.iter().filter(|o| !o.inside && !o.blocked);
    all.extend(others.map(|o| Contact(o.clone(), now.state == Is::Open)));
    if !sends || now.state == Is::Opening {
        all.push(Buttons(vec![(
            "Stop sharing",
            false,
            Press::Order(Order::End),
        )]));
    }
    all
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
