//! People who draw on one canvas from several computers. One has the drawing and lets the others in, and what a
//! guest changes goes through that computer to all others. If a line breaks, everybody goes on, and gets what they
//! have missed once it is there again. How that becomes one drawing is in `merge`, how it travels in `link`.

use crate::board::growing::Tail;
use crate::board::{Board, Handed, signed, signed_again};
use crate::contacts::{self, Device, Identity, Key};
use crate::face::{self, Look, View};
use crate::kept::{Member, ShareId};
use crate::link::{End, Guest, Hello, Invitation, Kind, Link, News, Reach};
use crate::merge::{Merge, Name, Parcel, Reader, list, put, put_place};
use crate::photo;
use crate::script::{self, Mail, Rooms, Say, TextId};
use crate::store::Picture;
use crate::talk::{self, Talk};
use anyhow::Context as _;
use backend_capsule::TileRenderer;
use bench_core::{ImageData, Stroke, camera::Camera, deep::Place};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

mod handover;
mod thinking;
pub use thinking::{Thinker, Wish};

/// Seconds between two times that one tells where one points.
const POINT: f64 = 0.04;
/// Bytes of such a word at most, together with what comes of a stroke that is being drawn. More does not go through
/// every line in one piece.
const WORD: usize = 1000;
/// After so many tries, a line that is cut stays so. The last ones come every 15 seconds.
const TRIES: u32 = 45;
/// So many if one was never in.
const CALLS: u32 = 5;
/// Somebody brings along so many agents at most.
const MOST: usize = 24;
/// So many can wait to be let in.
const WAITING: usize = 20;
/// An image that did not come is asked for again.
const ASK_AGAIN: f64 = 30.0;

/// How an agent is told to others, and a person whose microphone is on, or whose camera.
const AGENT: u8 = 1;
const SPEAKS: u8 = 2;
const SHOWS: u8 = 4;
/// Two bits: how they came, see `Way`.
const CAME: u8 = 3;
/// At the end of the first messages: this version can write in a text together with others.
const WRITES: u8 = 1;
/// And this: it shows somebody who thinks along, also if that is at another computer.
const THINKS: u8 = 2;
/// And this: it has texts in all scripts, and bent ones.
const LETTERS: u8 = 4;
const ALL: u8 = WRITES | THINKS | LETTERS;

/// How it stands, for the window.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// The host has no invitation yet.
    Opening,
    /// Others can come.
    Open,
    /// The guest looks for the other computer.
    Calls,
    /// The guest waits to be let in.
    Asks,
    /// The drawing is on its way.
    Comes,
    Joined,
    /// The line is cut. What is drawn is sent later.
    Away,
    Over(End),
}

/// All that the window shows of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub host: bool,
    pub state: State,
    pub invitation: Option<String>,
    /// Who wants to come in, by their name.
    pub asking: Vec<(Guest, String)>,
    /// Who is in. Only the host can send them away.
    pub inside: Vec<(Guest, String)>,
    /// Who of them has proved who they are, see `contacts`.
    pub with: Vec<Key>,
    /// Who wants to have the table that is here, by their number, and whether one has asked for that of somebody else.
    pub table_asked: Vec<(u64, String)>,
    pub wants_table: bool,
    /// None: nobody else is there, or this computer has no way to do it.
    pub talk: Option<Voices>,
}

/// Who can be heard and seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Voices {
    /// The microphone here is on, and how loud one speaks, up to `talk::STEPS`.
    pub on: bool,
    pub own: u8,
    /// The camera here is on, and what it sees, once it does.
    pub shows: bool,
    pub face: Option<View>,
    pub others: Vec<Voice>,
}

/// The same of somebody else.
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    /// Their place in the list of participants.
    pub who: u16,
    pub on: bool,
    pub level: u8,
    pub face: Option<View>,
}

/// Two who had the drawing before are together again.
#[derive(Clone, Debug, PartialEq)]
pub struct Return {
    /// Who the other one is.
    pub name: String,
    /// The drawing is from here, and they have come back to it.
    pub host: bool,
    /// Whether something was changed in the meantime, here and there.
    pub mine: bool,
    pub theirs: bool,
}

/// What the window has to do.
pub enum Event {
    /// A drawing of somebody else has come. It is to be opened as a new one.
    Opened(Box<Drawing>),
    /// The session is over.
    Over(End),
    Failed(String),
    /// Somebody wants to come in.
    Asks,
    /// Somebody has come in without being asked.
    Came(String),
    /// One draws with somebody who has proved who they are.
    Met(Key, String, Device),
    /// Another guest, says the host.
    Known(Key, String, Device),
    /// Two are together again who had the drawing before.
    Back(Return),
    /// Somebody who was away has made something else of the same, and that counts. How the drawing was here before.
    Overruled(String, Box<Picture>),
    /// Somebody who has proved who they are does not want to be in it any more.
    Left(Key),
    /// Two have opened a table at the same time, and that of the other one counts. The one here is closed.
    Table(String),
    /// The table that the one here has asked for is open here now, and these agents are to be started again.
    Handed(Vec<Handed>),
    /// They do not give it away.
    Keeps(String),
    /// Nobody can be heard, or not the one here. Why.
    Mute(String),
    /// The one here cannot be seen. Why.
    Hidden(String),
}

pub struct Drawing {
    pub title: String,
    /// Which one it is, and whose. None: they do not say it, so it is a copy that never comes back.
    pub kept: Option<(ShareId, Member)>,
    pub merge: Merge,
    pub doc: crate::doc::Doc,
    pub strokes: Vec<(Place, Stroke)>,
    pub at: Place,
    pub cam: Camera,
    pub number: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct Person {
    number: u64,
    name: String,
    agent: bool,
    color: usize,
    /// The microphone there is on, and the camera.
    mic: bool,
    cam: bool,
    came: Way,
    /// Who they are, as they have proved to the host.
    contact: Option<(Key, Device)>,
}

/// How somebody has come in, for the others to hear.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Way {
    /// Nothing is said about it: the line was only cut for a moment.
    #[default]
    Quiet,
    New,
    Back,
    /// And they have changed something in the meantime.
    BackWithNews,
}

impl Way {
    fn of(n: u8) -> Self {
        [Self::Quiet, Self::New, Self::Back, Self::BackWithNews][usize::from(n & 3)]
    }
}

struct Peer {
    guest: Guest,
    /// Of this line.
    key: [u8; 32],
    contact: Option<(Key, Device)>,
    name: String,
    /// What they had when they came.
    version: Vec<(u64, u32)>,
    number: u64,
    inside: bool,
    came: Way,
    /// Their version can write in a text together with others, and shows somebody who thinks along.
    writes: bool,
    thinks: bool,
    /// See `LETTERS`.
    letters: bool,
    people: Vec<Person>,
    /// The table there, signed. Empty: there is none.
    table: Vec<u8>,
    /// Who thinks along there, signed. Empty: nobody.
    thought: Vec<u8>,
    /// What they have said to agents, until the board hears it.
    said: Option<Vec<u8>>,
}

/// What a guest hears first.
struct Welcome {
    number: u64,
    count: usize,
    title: String,
    name: String,
    contact: Option<(Key, Device)>,
    share: Option<ShareId>,
    writes: bool,
    thinks: bool,
    /// See `LETTERS`.
    letters: bool,
    version: Vec<(u64, u32)>,
    at: Place,
    cam: Camera,
}

type Ready<T> = Arc<Mutex<Vec<T>>>;

pub struct Session {
    link: Link,
    /// Who the one here is. None: that is not known here, and nobody becomes a contact.
    me: Option<Identity>,
    /// Who comes in without being asked, and who does not even get to ask.
    trusted: HashSet<Key>,
    blocked: HashSet<Key>,
    /// Which drawing it is.
    share: Option<ShareId>,
    /// One has been in it. Before that, whoever comes back only looks for the others.
    came: bool,
    /// The invitation is on the screen here, for somebody in the same room.
    shows: bool,
    /// But somebody was sent away since it is there, and must not come in again with it.
    wary: bool,
    /// Who writes in which text, if this is the host, and what they still have to hear.
    rooms: Rooms,
    letters: Vec<Mail>,
    /// Other guests of whom one knows.
    introduced: HashSet<Key>,
    /// Who has come back last.
    returned: String,
    /// An invitation was sent a moment ago, so the next one who has it comes in.
    expects: bool,
    met: Vec<Event>,
    host: bool,
    name: String,
    /// The one here, as the others know them.
    number: u64,
    state: State,
    invitation: Option<Invitation>,
    /// For the host the guests, for a guest only the host.
    peers: Vec<Peer>,
    /// Whoever was let in once comes back without asking, and with the same number.
    known: HashMap<[u8; 32], u64>,
    refused: HashSet<[u8; 32]>,
    /// Who is there from elsewhere: their numbers and places in the list of participants.
    seated: HashMap<u64, u16>,
    /// What was said last about who is there.
    told: HashMap<Guest, Vec<Person>>,
    told_table: HashMap<Guest, Vec<u8>>,
    /// With `Board::says` at that time.
    told_said: HashMap<Guest, (u64, Vec<u8>)>,
    /// Who has the table, if that is somebody else.
    table_at: Option<Guest>,
    over: handover::Handover,
    thinking: thinking::Thinking,
    /// The drawing while it comes, and what comes after it.
    welcome: Option<Welcome>,
    coming: Vec<Vec<u8>>,
    later: Vec<Vec<u8>>,
    drawing: Ready<anyhow::Result<Drawing>>,
    /// Images that were asked for, and when. And those that others want as soon as they are here.
    asked: HashMap<Name, f64>,
    wanted: Vec<(Guest, Name)>,
    images: Ready<(Name, Arc<ImageData>)>,
    pointed: f64,
    last_point: Option<(Place, [f64; 2], f64)>,
    agents_point: HashMap<u16, f64>,
    tries: u32,
    /// How to open what sounds here, until somebody is there to talk with.
    sound: Option<talk::Open>,
    talk: Option<Talk>,
    /// The same for the camera.
    sight: Option<face::Open>,
    look: Option<Look>,
    floor: Vec<(Guest, u64)>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

/// A name is shown to others, so it is short.
pub fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(24).collect();
    let name = name.trim();
    if name.is_empty() { "Somebody" } else { name }.into()
}

fn put_version(out: &mut Vec<u8>, v: &[(u64, u32)]) {
    put(out, v.len() as u64);
    for (number, time) in v {
        out.extend(number.to_le_bytes());
        put(out, (*time).into());
    }
}

fn version(r: &mut Reader) -> anyhow::Result<Vec<(u64, u32)>> {
    let mut all = Vec::new();
    for _ in 0..r.whole()? {
        all.push((u64::from_le_bytes(r.array()?), u32::try_from(r.whole()?)?));
    }
    Ok(all)
}

/// Older versions do not read the proof at the end.
fn hello(name: &str, number: u64, v: &[(u64, u32)], proof: Option<Vec<u8>>) -> Hello {
    let mut b = number.to_le_bytes().to_vec();
    list(&mut b, name.as_bytes());
    put_version(&mut b, v);
    list(&mut b, &proof.unwrap_or_default());
    b.push(ALL);
    Hello(b)
}

impl Session {
    /// Shares the drawing on the board, which `Board::share` was called for.
    pub fn host(
        reach: Reach,
        me: Option<Identity>,
        share: Option<ShareId>,
        name: &str,
        number: u64,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let w = wake.clone();
        let link = Link::host(reach, move || w());
        let mut s = Self::new(link, true, name, number, wake);
        (s.me, s.share) = (me, share);
        s
    }

    /// Asks somebody to be let in. The drawing on the board stays until theirs has come.
    pub fn join(
        reach: Reach,
        to: Invitation,
        me: Option<Identity>,
        name: &str,
        number: u64,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self::go(reach, to, me, name, number, &[], wake)
    }

    /// Goes back to a drawing that is on the board already, see `Board::resume`.
    pub fn come_back(
        reach: Reach,
        to: Invitation,
        me: Option<Identity>,
        name: &str,
        b: &Board,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let version = b.shared.as_ref().map(|s| s.merge.version());
        let version = version.unwrap_or_default();
        let mut s = Self::go(reach, to, me, name, b.number(), &version, wake);
        if !version.is_empty() {
            s.state = State::Away;
        }
        s
    }

    fn go(
        reach: Reach,
        to: Invitation,
        me: Option<Identity>,
        name: &str,
        number: u64,
        version: &[(u64, u32)],
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let w = wake.clone();
        let name = clean_name(name);
        let there = to.host();
        let proof = |here: &Key| me.as_ref().map(|m| m.vouch(here, &there));
        let hello = |here: &Key| hello(&name, number, version, proof(here));
        let link = Link::join(reach, to.clone(), hello, move || w());
        let mut s = Self::new(link, false, &name, number, wake);
        s.me = me;
        s.invitation = Some(to);
        s
    }

    fn new(
        link: Link,
        host: bool,
        name: &str,
        number: u64,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            link,
            me: None,
            trusted: HashSet::new(),
            blocked: HashSet::new(),
            share: None,
            came: false,
            shows: false,
            wary: false,
            rooms: Rooms::default(),
            letters: Vec::new(),
            introduced: HashSet::new(),
            returned: String::new(),
            expects: false,
            met: Vec::new(),
            host,
            name: clean_name(name),
            number,
            state: if host { State::Opening } else { State::Calls },
            invitation: None,
            peers: Vec::new(),
            known: HashMap::new(),
            refused: HashSet::new(),
            seated: HashMap::new(),
            told: HashMap::new(),
            told_table: HashMap::new(),
            told_said: HashMap::new(),
            table_at: None,
            over: handover::Handover::default(),
            thinking: thinking::Thinking::default(),
            welcome: None,
            coming: Vec::new(),
            later: Vec::new(),
            drawing: Ready::default(),
            asked: HashMap::new(),
            wanted: Vec::new(),
            images: Ready::default(),
            pointed: 0.0,
            last_point: None,
            agents_point: HashMap::new(),
            tries: 0,
            sound: None,
            talk: None,
            sight: None,
            look: None,
            floor: Vec::new(),
            wake,
        }
    }

    /// The others hear that it goes on another time.
    pub fn pause(&mut self) {
        self.link.end_with(End::Paused);
    }

    /// Nobody from elsewhere sits at the board any more.
    pub fn leave(&mut self, b: &mut Board) {
        b.is_alone();
        self.peers.clear();
        self.sit(b);
        let _ = b.visit_table(None);
    }

    pub fn is_host(&self) -> bool {
        self.host
    }

    /// Who is in and has proved who they are.
    pub fn with(&self) -> impl Iterator<Item = Key> {
        let inside = self.peers.iter().filter(|p| p.inside);
        inside.filter_map(|p| Some(p.contact?.0))
    }

    /// Who may come in without being asked, and who does not even get to ask.
    pub fn trust(&mut self, all: HashSet<Key>, blocked: HashSet<Key>) {
        (self.trusted, self.blocked) = (all, blocked);
    }

    /// The invitation goes to somebody now. Whoever comes with it first is that one, and all others knock.
    pub fn expect(&mut self) {
        self.expects = self.host;
    }

    /// Whoever comes while it is on the screen has seen it there.
    pub fn show_code(&mut self, on: bool) {
        self.wary &= on;
        self.shows = on && self.host && !self.wary;
    }

    /// Somebody is no contact any more, so they go. True: one is with them, and has to go oneself.
    pub fn drop_contact(&mut self, who: Key, b: &mut Board) -> bool {
        self.trusted.remove(&who);
        let of = |p: &&Peer| p.contact.is_some_and(|c| c.0 == who);
        let all: Vec<_> = self.peers.iter().filter(of).map(|p| p.guest).collect();
        if !self.host {
            return !all.is_empty();
        }
        (self.shows, self.wary) = (false, true);
        all.into_iter().for_each(|g| self.send_away(g, b));
        false
    }

    pub fn invitation(&self) -> Option<&Invitation> {
        self.invitation.as_ref()
    }

    /// Something has to be told a moment later, also if nothing else happens until then.
    pub fn waits(&self, b: &Board, r: &TileRenderer) -> Option<Duration> {
        let moved = || self.last_point.as_ref() != Some(&b.pointed_at(r));
        let waits = b.shared.is_some() && self.peers.iter().any(|p| p.inside);
        let waits = waits && (b.is_making() || b.is_holding() || moved());
        waits.then_some(Duration::from_secs_f64(POINT))
    }

    pub fn seen(&self) -> Seen {
        let of = |inside: bool| {
            let all = self.peers.iter().filter(move |p| p.inside == inside);
            all.map(|p| (p.guest, p.name.clone())).collect()
        };
        Seen {
            host: self.host,
            state: match &self.state {
                State::Away if !self.came => State::Calls,
                state => state.clone(),
            },
            invitation: (self.invitation.as_ref().filter(|_| self.host)).map(Invitation::text),
            asking: of(false),
            inside: of(true),
            with: self.with().collect(),
            table_asked: self.table_asked(),
            wants_table: self.wants_table(),
            talk: self.voices(),
        }
    }

    /// Lets people talk. Without that they can only draw.
    pub fn with_sound(mut self, open: talk::Open) -> Self {
        self.sound = Some(open);
        self
    }

    /// Lets people see each other.
    pub fn with_sight(mut self, open: face::Open) -> Self {
        self.sight = Some(open);
        self
    }

    fn voices(&self) -> Option<Voices> {
        let talk = self.talk.as_ref().filter(|_| !self.floor.is_empty())?;
        let heard = talk.heard();
        let mut faces = self.look.as_ref().map(Look::faces).unwrap_or_default();
        let people = self.peers.iter().flat_map(|p| &p.people);
        let mut others: Vec<_> = people
            .filter(|p| !p.agent)
            .filter_map(|p| {
                // The last picture is not kept once the camera there is off.
                let face = faces.others.remove(&p.number).filter(|_| p.cam);
                Some(Voice {
                    who: *self.seated.get(&p.number)?,
                    on: p.mic,
                    level: heard.others.get(&p.number).copied().unwrap_or(0),
                    face,
                })
            })
            .collect();
        others.sort_unstable_by_key(|v| v.who);
        let shows = self.look.as_ref().is_some_and(Look::is_on);
        Some(Voices {
            on: talk.is_on(),
            own: heard.own,
            shows,
            face: faces.own.filter(|_| shows),
            others,
        })
    }

    /// Turns the microphone here on or off.
    pub fn speak(&mut self, on: bool) {
        if let Some(t) = &mut self.talk {
            t.turn(on);
        }
    }

    /// Turns the camera here on or off.
    pub fn show(&mut self, on: bool) {
        if let Some(l) = &mut self.look {
            l.turn(on);
        }
    }

    /// Whoever is in can be heard and hears the others, as long as the line is there. The same with faces.
    fn talk(&mut self, events: &mut Vec<Event>) {
        let mut floor = Vec::new();
        if self.is_ready() {
            let inside = self.peers.iter().filter(|p| p.inside);
            floor.extend(inside.map(|p| (p.guest, p.number)));
        }
        if floor != self.floor {
            self.link.set_floor(floor.clone());
            self.floor = floor;
        }
        // Only now a guest has the number that they keep.
        if !self.floor.is_empty()
            && let Some(open) = self.sound.take()
        {
            let talk = Talk::new(self.number, self.link.air(), open, self.wake.clone());
            self.talk = Some(talk);
        }
        if !self.floor.is_empty()
            && let Some(open) = self.sight.take()
        {
            let look = Look::new(self.number, self.link.air(), open, self.wake.clone());
            self.look = Some(look);
        }
        if let Some(look) = &mut self.look {
            // Nobody is filmed whom nobody sees.
            if self.floor.is_empty() && look.is_on() {
                look.turn(false);
            }
            events.extend(look.trouble().map(Event::Hidden));
        }
        let Some(talk) = &mut self.talk else { return };
        // Nobody goes on speaking without knowing when the next one comes in.
        if self.floor.is_empty() && self.host && talk.is_on() {
            talk.turn(false);
        }
        events.extend(talk.trouble().map(Event::Mute));
    }

    /// There is something to do, also if the window shows nothing at the moment.
    pub fn has_news(&self) -> bool {
        let ready = !self.drawing.lock().expect("a drawing").is_empty();
        let heard = self.talk.as_ref().is_some_and(Talk::has_news)
            || self.look.as_ref().is_some_and(Look::has_news);
        let images = !self.images.lock().expect("images").is_empty();
        ready || heard || images || self.link.has_news()
    }

    /// Somebody who does not keep to the rules: says things before being let in.
    #[cfg(any(test, feature = "trial"))]
    pub fn push_in(&self, image: Name) {
        for guest in 1..9 {
            self.link.send(&[guest], Kind::Want, image.to_vec());
            self.link.send(&[guest], Kind::Parcel, vec![1, 2, 3]);
            let mut people = vec![1];
            people.extend(9u64.to_le_bytes());
            people.extend([3, b'E', b'v', b'e', 0, 1]);
            self.link.send(&[guest], Kind::Seats, people);
        }
    }

    #[cfg(any(test, feature = "trial"))]
    pub fn air(&self) -> crate::link::Air {
        self.link.air()
    }

    #[cfg(any(test, feature = "trial"))]
    pub fn pull_the_plug(&self) {
        self.link.cut();
    }

    fn inside(&self) -> Vec<Guest> {
        let all = self.peers.iter().filter(|p| p.inside);
        all.map(|p| p.guest).collect()
    }

    /// All that there is to do before a frame. `now` in seconds. Somebody else's drawing is only on the board once
    /// the window has opened it after `Event::Opened`.
    pub fn step(
        &mut self,
        title: &str,
        now: f64,
        b: &mut Board,
        r: &mut TileRenderer,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        for n in self.link.news() {
            if let Err(e) = self.hear(n, title, b, r, &mut events) {
                eprintln!("what came from somebody: {e:#}");
            }
        }
        events.append(&mut self.met);
        for d in std::mem::take(&mut *self.drawing.lock().expect("a drawing")) {
            match d {
                Ok(d) => events.push(Event::Opened(Box::new(d))),
                Err(e) => events.push(Event::Failed(format!("{e:#}"))),
            }
        }
        if b.shared.is_none() {
            return events;
        }
        for (name, data) in std::mem::take(&mut *self.images.lock().expect("images")) {
            if let Some(s) = &mut b.shared {
                if s.merge.bring(name, &data) {
                    // It may be needed another time, once nothing here has it any more.
                    self.asked.remove(&name);
                }
            }
        }
        if let Some(p) = b.overruled() {
            events.push(Event::Overruled(self.returned.clone(), p));
        }
        self.talk(&mut events);
        // Before anything of a text is told, it has to be known who holds the pen.
        if self.is_ready() && self.writes_with_others() {
            b.write_together();
        }
        self.tell_changes(b, r);
        // After the strokes, see `Board::end_typing`.
        self.write_together(b, r);
        self.ask_for_images(now, b);
        self.sit_together(b, &mut events);
        self.take_over(b, &mut events);
        self.tell_seats(b);
        self.tell_table(b);
        self.think_together();
        self.tell_said(b);
        self.tell_points(now, b, r);
        events
    }

    /// The drawing from `Event::Opened` is on the board.
    pub fn opened(&mut self, b: &mut Board) {
        self.state = State::Joined;
        self.tries = 0;
        for m in std::mem::take(&mut self.later) {
            take(b, &m);
        }
        self.seated.clear();
        self.sit(b);
    }

    fn hear(
        &mut self,
        n: News,
        title: &str,
        b: &mut Board,
        r: &mut TileRenderer,
        events: &mut Vec<Event>,
    ) -> anyhow::Result<()> {
        // Whoever has not been let in is only heard when they ask, and when they go.
        if let News::Message(g, ..) | News::Point(g, _) | News::Image(g, ..) = &n
            && self.host
            && !self.peers.iter().any(|p| p.guest == *g && p.inside)
        {
            return Ok(());
        }
        match n {
            News::Open(mut i) => {
                i.share = self.share;
                self.invitation = Some(i);
                self.state = State::Open;
            }
            News::Reached if self.state == State::Calls => self.state = State::Asks,
            News::Reached => {}
            News::Failed(e) => events.push(Event::Failed(e)),
            News::Asks { guest, key, hello } => {
                let mut r2 = Reader(&hello);
                let number = u64::from_le_bytes(r2.array()?);
                let name = clean_name(&r2.text(24)?);
                let version = version(&mut r2)?;
                let had = !version.is_empty();
                // Older versions say nothing of it.
                let proof = r2.list().unwrap_or_default();
                let flags = r2.array().map_or(0, |[b]| b);
                let (writes, thinks) = (flags & WRITES != 0, flags & THINKS != 0);
                let contact = contacts::proven(proof, &key, &self.link.id);
                let blocked = contact.is_some_and(|c| self.blocked.contains(&c.0));
                let waiting = self.peers.iter().filter(|p| !p.inside).count();
                if blocked || self.refused.contains(&key) || waiting >= WAITING {
                    self.link.close(guest, End::Refused);
                    return Ok(());
                }
                // The old line of somebody who comes again may not be known to be cut yet.
                let old = self.peers.iter().find(|p| p.key == key).map(|p| p.guest);
                if let Some(old) = old {
                    self.link.close(old, End::Lost);
                    self.gone(old, b);
                }
                let known = self.known.get(&key).copied();
                self.peers.push(Peer {
                    guest,
                    key,
                    contact,
                    name,
                    version,
                    number: known.unwrap_or(number),
                    inside: false,
                    came: Way::Quiet,
                    writes,
                    thinks,
                    letters: flags & LETTERS != 0,
                    people: Vec::new(),
                    table: Vec::new(),
                    thought: Vec::new(),
                    said: None,
                });
                let trusted = contact.is_some_and(|c| self.trusted.contains(&c.0));
                let back = known.is_some();
                if back || trusted || self.shows || std::mem::take(&mut self.expects) {
                    self.let_in(guest, true, title, b, r);
                    if let Some(p) = self.peers.last().filter(|_| !back && !had) {
                        events.push(Event::Came(p.name.clone()));
                    }
                } else {
                    events.push(Event::Asks);
                }
            }
            News::Welcome(guest, m) => self.welcomed(guest, &m, b, r)?,
            News::Message(guest, Kind::Parcel, m, _held) => self.parcel(guest, m, b, events),
            News::Message(guest, Kind::Seats, m, _) => self.seats(guest, &m, b)?,
            News::Message(guest, Kind::Table, m, _) => {
                let host = self.host;
                if let Some(p) = self.peers.iter_mut().find(|p| p.guest == guest) {
                    p.table = match m.is_empty() || !host {
                        true => m,
                        false => signed_again(p.number, &p.name, &m)?,
                    };
                }
            }
            News::Message(guest, Kind::Over, m, _) => self.hear_over(guest, m, b, events)?,
            News::Message(guest, Kind::Mind, m, _) => self.hear_thinking(guest, &m)?,
            News::Message(guest, Kind::Said, m, _) => {
                if let Some(p) = self.peers.iter_mut().find(|p| p.guest == guest) {
                    p.said = Some(m);
                }
            }
            News::Message(guest, Kind::Letters, m, _) => {
                let (id, from, say) = script::decode(&m)?;
                if !self.host {
                    self.letters.push((self.number, id, from, say));
                } else if let Some(p) = self.peers.iter().find(|p| p.guest == guest && p.inside) {
                    // Nobody speaks for somebody else.
                    let from = p.number;
                    self.hear_letters(id, from, say, b);
                }
            }
            News::Message(guest, Kind::Want, m, _) => {
                let (names, _) = m.as_chunks::<32>();
                self.wanted.extend(names.iter().map(|n| (guest, *n)));
                self.give_images(b);
            }
            News::Message(..) => {}
            News::Point(guest, m) => {
                self.point(guest, &m, b, r)?;
                if self.host {
                    let mut others = self.inside();
                    others.retain(|g| *g != guest);
                    self.link.point(others, m);
                }
            }
            News::Image(_, name, file, held) => {
                // To make a picture of a photo takes longer than a frame.
                let (images, wake) = (self.images.clone(), self.wake.clone());
                std::thread::spawn(move || {
                    let _held = held;
                    let data =
                        photo::read(file.clone()).unwrap_or_else(|_| photo::unreadable(file));
                    images.lock().expect("images").push((name, data));
                    wake();
                });
            }
            News::Left(guest, why) => {
                let known = self.peers.iter().find(|p| p.guest == guest && p.inside);
                if let Some((key, _)) = known.and_then(|p| p.contact)
                    && self.host
                    && why == End::Over
                {
                    events.push(Event::Left(key));
                }
                self.gone(guest, b);
                if !self.host {
                    self.cut(why, b, events);
                }
            }
        }
        Ok(())
    }

    // --- The host ---

    /// The answer to somebody who asks to come in, or sends away somebody who is in.
    pub fn let_in(
        &mut self,
        guest: Guest,
        yes: bool,
        title: &str,
        b: &mut Board,
        r: &mut TileRenderer,
    ) {
        let Some(at) = self.peers.iter().position(|p| p.guest == guest) else {
            return;
        };
        if !yes {
            self.send_away(guest, b);
            return;
        }
        // What is new here goes to those who are in already.
        self.tell_changes(b, r);
        let taken = |n: u64, s: &Self| {
            let other = |(i, p): (usize, &Peer)| i != at && p.number == n;
            n == 0 || n == s.number || s.peers.iter().enumerate().any(other)
        };
        // One person with two computers, one of which was made from the other, is there twice.
        let mut number = self.peers[at].number;
        while taken(number, self) {
            let mut new = crate::settings::Settings::default();
            new.introduce();
            number = new.me;
        }
        let p = &mut self.peers[at];
        (p.number, p.inside) = (number, true);
        let again = self.known.insert(p.key, number).is_some();
        if let Some((key, device)) = p.contact {
            self.met.push(Event::Met(key, p.name.clone(), device));
        }
        let proof = self.me.as_ref().map(|m| m.vouch(&self.link.id, &p.key));
        let (name, version) = (p.name.clone(), std::mem::take(&mut p.version));
        p.people = vec![Person {
            number,
            name,
            agent: false,
            color: 0,
            mic: false,
            cam: false,
            came: Way::Quiet,
            contact: None,
        }];
        p.came = if again { Way::Quiet } else { Way::New };
        if !version.is_empty() {
            let [mine, theirs] = b.meet_again(&version, r);
            self.returned.clone_from(&p.name);
            if !again || mine || theirs {
                p.came = if theirs { Way::BackWithNews } else { Way::Back };
                self.met.push(Event::Back(Return {
                    name: p.name.clone(),
                    host: true,
                    mine,
                    theirs,
                }));
            }
        }
        let (at, cam) = (r.place().clone(), b.cam);
        let Some(s) = &mut b.shared else { return };
        let mine = s.merge.version();
        let parcels = s.merge.since(&b.doc, &version);
        let mut m = number.to_le_bytes().to_vec();
        put(&mut m, parcels.len() as u64);
        list(&mut m, title.as_bytes());
        list(&mut m, self.name.as_bytes());
        put_version(&mut m, &mine);
        put_place(&mut m, &at);
        for v in [cam.center[0], cam.center[1], cam.zoom] {
            m.extend(v.to_le_bytes());
        }
        // Older versions do not read this.
        list(&mut m, &proof.unwrap_or_default());
        list(&mut m, &self.share.map_or(Vec::new(), |s| s.to_vec()));
        m.push(ALL);
        self.link.send(&[guest], Kind::Welcome, m);
        let letters = self.has_letters(guest);
        self.link.send_made(guest, Kind::Parcel, move || {
            let all = parcels.into_iter();
            all.map(|p| p.encode_as(letters)).collect()
        });
        self.sit(b);
    }

    fn send_away(&mut self, guest: Guest, b: &mut Board) {
        let Some(p) = self.peers.iter().find(|p| p.guest == guest) else {
            return;
        };
        let key = p.key;
        (self.expects, self.shows, self.wary) = (false, false, true);
        self.refused.insert(key);
        self.known.remove(&key);
        self.link.close(guest, End::Refused);
        self.gone(guest, b);
    }

    fn gone(&mut self, guest: Guest, b: &mut Board) {
        let number = self
            .peers
            .iter()
            .find(|p| p.guest == guest)
            .map(|p| p.number);
        if let Some(n) = number.filter(|_| self.host) {
            let (mail, lost) = self.rooms.leave(n);
            self.letters.extend(mail);
            lost.into_iter().for_each(|(id, t)| b.finish_text(id, t));
        }
        self.peers.retain(|p| p.guest != guest);
        self.told.remove(&guest);
        self.told_table.remove(&guest);
        self.thinking.told.remove(&guest);
        self.told_said.remove(&guest);
        self.wanted.retain(|w| w.0 != guest);
        self.asked.clear();
        self.sit(b);
    }

    // --- The guest ---

    fn welcomed(
        &mut self,
        guest: Guest,
        m: &[u8],
        b: &mut Board,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let mut m = Reader(m);
        let mut w = Welcome {
            number: u64::from_le_bytes(m.array()?),
            count: usize::try_from(m.whole()?)?,
            title: m.text(120)?,
            name: clean_name(&m.text(24)?),
            version: version(&mut m)?,
            at: m.place()?,
            cam: m.camera()?,
            contact: None,
            share: None,
            writes: false,
            thinks: false,
            letters: false,
        };
        if let (Some(i), Ok(proof)) = (&self.invitation, m.list()) {
            w.contact = contacts::proven(proof, &i.host(), &self.link.id);
            w.share = m.list().ok().and_then(|s| s.try_into().ok());
            let flags = m.array().map_or(0, |[b]| b);
            (w.writes, w.thinks) = (flags & WRITES != 0, flags & THINKS != 0);
            w.letters = flags & LETTERS != 0;
        }
        if let Some((key, device)) = w.contact {
            self.met.push(Event::Met(key, w.name.clone(), device));
        }
        // On a way there is only the other end.
        self.peers = vec![Peer {
            guest,
            key: [0; 32],
            contact: w.contact,
            name: w.name.clone(),
            version: Vec::new(),
            number: 0,
            inside: true,
            came: Way::Quiet,
            writes: w.writes,
            thinks: w.thinks,
            letters: w.letters,
            people: Vec::new(),
            table: Vec::new(),
            thought: Vec::new(),
            said: None,
        }];
        let (came, name) = (self.came, w.name.clone());
        (self.tries, self.came) = (0, true);
        if self.state == State::Away {
            // What was drawn in the meantime.
            self.tell_changes(b, r);
            let [mine, theirs] = b.meet_again(&w.version, r);
            self.returned.clone_from(&name);
            // The line was only cut for a moment, and nothing has happened.
            if !came || mine || theirs {
                let host = false;
                self.met.push(Event::Back(Return {
                    name,
                    host,
                    mine,
                    theirs,
                }));
            }
            self.state = State::Joined;
            if let Some(s) = &mut b.shared {
                let parcels = s.merge.since(&b.doc, &w.version);
                let letters = w.letters;
                self.link.send_made(guest, Kind::Parcel, move || {
                    let all = parcels.into_iter();
                    all.map(|p| p.encode_as(letters)).collect()
                });
            }
            return Ok(());
        }
        self.number = w.number;
        self.state = State::Comes;
        self.welcome = Some(w);
        Ok(())
    }

    fn cut(&mut self, why: End, b: &Board, events: &mut Vec<Event>) {
        if matches!(self.state, State::Over(_)) {
            return;
        }
        let inside = matches!(self.state, State::Joined | State::Away);
        let most = if inside { TRIES } else { CALLS };
        let again = why == End::Lost && self.tries < most;
        let Some(to) = self.invitation.clone().filter(|_| again) else {
            self.state = State::Over(why);
            events.push(Event::Over(why));
            return;
        };
        let version = match (&self.state, &b.shared) {
            (State::Joined | State::Away, Some(s)) => {
                self.state = State::Away;
                s.merge.version()
            }
            // The drawing was still on its way.
            _ => {
                (self.welcome, self.state) = (None, State::Calls);
                self.coming.clear();
                self.later.clear();
                Vec::new()
            }
        };
        let pause = Duration::from_millis(400) * (1 << self.tries.min(5));
        self.tries += 1;
        let proof = self.me.as_ref();
        let proof = proof.map(|m| m.vouch(&self.link.id, &to.host()));
        let hello = hello(&self.name, self.number, &version, proof);
        self.link
            .again(to, hello, pause.min(Duration::from_secs(15)));
    }

    // --- The drawing ---

    fn parcel(&mut self, guest: Guest, m: Vec<u8>, b: &mut Board, events: &mut Vec<Event>) {
        if let Some(w) = self
            .welcome
            .as_ref()
            .filter(|w| self.coming.len() < w.count)
        {
            let count = w.count;
            self.coming.push(m);
            if self.coming.len() == count {
                self.make_drawing();
            }
            return;
        }
        if self.state == State::Comes {
            self.later.push(m);
            return;
        }
        if !take(b, &m) {
            self.link.close(guest, End::Version);
            if !self.host {
                self.gone(guest, b);
                self.state = State::Over(End::Version);
                events.push(Event::Over(End::Version));
            }
            return;
        }
        if self.host {
            let mut others = self.inside();
            others.retain(|g| *g != guest);
            self.link.send(&others, Kind::Parcel, m);
        }
    }

    /// Everything has come. To read a large drawing takes longer than a frame.
    fn make_drawing(&mut self) {
        let Some(w) = self.welcome.take() else { return };
        let messages = std::mem::take(&mut self.coming);
        let (out, wake) = (self.drawing.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let done = Merge::join(w.number, &messages).map(|(merge, doc)| {
                let strokes = merge.strokes(&doc).into_iter();
                Drawing {
                    title: w.title,
                    kept: w.share.zip(w.contact).map(|(id, (key, _))| {
                        let name = w.name;
                        (id, Member { key, name })
                    }),
                    strokes: strokes
                        .map(|d| (d.place.clone(), d.stroke().clone()))
                        .collect(),
                    merge,
                    doc,
                    at: w.at,
                    cam: w.cam,
                    number: w.number,
                }
            });
            out.lock().expect("a drawing").push(done);
            wake();
        });
    }

    /// What was changed here goes to all others.
    fn tell_changes(&mut self, b: &mut Board, r: &TileRenderer) {
        for parcel in b.news(r) {
            self.tell_all(parcel);
        }
    }

    fn tell_all(&mut self, parcel: Parcel) {
        let to = match self.state {
            State::Joined | State::Open | State::Opening => self.inside(),
            // It is found again by its time once the line is there.
            _ => return,
        };
        if to.is_empty() {
            return;
        }
        // Written down once for all, and not by the thread that draws.
        let all = Arc::new((
            Mutex::new(parcel),
            [const { OnceLock::<Vec<u8>>::new() }; 2],
        ));
        for guest in to {
            let (all, letters) = (all.clone(), self.has_letters(guest));
            self.link.send_made(guest, Kind::Parcel, move || {
                let make = || {
                    let parcel = all.0.lock().expect("a parcel").clone();
                    parcel.encode_as(letters)
                };
                vec![all.1[usize::from(letters)].get_or_init(make).clone()]
            });
        }
    }

    /// Whether the version there has texts in all scripts.
    fn has_letters(&self, guest: Guest) -> bool {
        let p = self.peers.iter().find(|p| p.guest == guest);
        p.is_some_and(|p| p.letters)
    }

    // --- Images ---

    fn ask_for_images(&mut self, now: f64, b: &Board) {
        let Some(s) = &b.shared else { return };
        let late = |n: &Name| self.asked.get(n).is_none_or(|t| now - t > ASK_AGAIN);
        let names: Vec<Name> = s.merge.lacking().filter(|n| late(n)).copied().collect();
        let to = self.inside();
        if !names.is_empty() && !to.is_empty() {
            self.asked.extend(names.iter().map(|n| (*n, now)));
            self.link.send(&to, Kind::Want, names.concat());
        }
        self.give_images(b);
    }

    fn give_images(&mut self, b: &Board) {
        let link = &self.link;
        self.wanted
            .retain(|(guest, name)| match b.shared_image(name) {
                Some(i) => {
                    link.send_image(*guest, *name, i.file.clone());
                    false
                }
                None => true,
            });
    }

    // --- Who is there, and where ---

    /// Those from elsewhere sit at the board, and nobody else.
    fn sit(&mut self, b: &mut Board) {
        // Not at the drawing that is left soon.
        if b.shared.is_none() {
            return;
        }
        let all: Vec<Person> = (self.peers.iter())
            .flat_map(|p| p.people.iter())
            .filter(|p| p.number != self.number && p.number != 0)
            .cloned()
            .collect();
        let there: HashSet<u64> = all.iter().map(|p| p.number).collect();
        self.seated.retain(|number, who| {
            let stays = there.contains(number);
            if !stays {
                b.leave(*who);
            }
            stays
        });
        for p in &all {
            let who = self.seated.get(&p.number);
            let same = |s: (u16, u64, &str, bool, usize)| (s.2, s.3) == (&p.name[..], p.agent);
            if who.is_some_and(|w| b.seated().filter(|s| s.0 == *w).any(same)) {
                continue;
            }
            // The host gives the colors, so that everybody means the same one by "the blue one".
            let color = (!self.host).then_some(p.color);
            let who = b.sit_as(&p.name, p.agent, p.number, color);
            self.seated.insert(p.number, who);
        }
    }

    fn seats(&mut self, guest: Guest, m: &[u8], b: &mut Board) -> anyhow::Result<()> {
        let mut r = Reader(m);
        let mut people = Vec::new();
        for _ in 0..r.whole()?.min(500) {
            let number = u64::from_le_bytes(r.array()?);
            let name = clean_name(&r.text(24)?);
            let [what, color] = r.array()?;
            people.push(Person {
                number,
                name,
                agent: what & AGENT != 0,
                color: color.into(),
                mic: what & SPEAKS != 0,
                cam: what & SHOWS != 0,
                came: Way::of(what >> CAME),
                contact: None,
            });
        }
        let host = self.host;
        // Whom the host has let in, and who has shown them who they are.
        for _ in 0..r.whole().unwrap_or(0).min(500) {
            let number = u64::from_le_bytes(r.array()?);
            let who = (r.array()?, Device::of(r.array::<1>()?[0]));
            let mut all = people.iter_mut();
            if let Some(p) = all.find(|p| p.number == number && !p.agent && !host) {
                p.contact = Some(who);
            }
        }
        // A guest has only one other end, whatever number it has there.
        let mut peers = self.peers.iter_mut();
        let Some(p) = peers.find(|p| !host || p.guest == guest && p.inside) else {
            return Ok(());
        };
        if host {
            // Nobody speaks for somebody else.
            people.retain(|q| q.agent || q.number == p.number);
            people.truncate(MOST);
        }
        let old = std::mem::replace(&mut p.people, people);
        if !host {
            self.hear_who_came(&old);
        }
        self.sit(b);
        Ok(())
    }

    /// Guests hear from the host who else is there. `old`: who was there before.
    fn hear_who_came(&mut self, old: &[Person]) {
        let there = |p: &Person| old.iter().any(|o| o.number == p.number);
        for p in self.peers.iter().flat_map(|p| &p.people) {
            if let Some((key, device)) = p.contact
                && self.introduced.insert(key)
            {
                self.met.push(Event::Known(key, p.name.clone(), device));
            }
            // Whoever is new here oneself does not hear about each of them.
            if p.agent || old.is_empty() || there(p) {
                continue;
            }
            let back = |theirs| {
                Event::Back(Return {
                    name: p.name.clone(),
                    host: true,
                    mine: false,
                    theirs,
                })
            };
            self.met.extend(match p.came {
                Way::Quiet => None,
                Way::New => Some(Event::Came(p.name.clone())),
                Way::Back => Some(back(false)),
                Way::BackWithNews => Some(back(true)),
            });
        }
    }

    fn tell_seats(&mut self, b: &Board) {
        let me = Person {
            number: self.number,
            name: self.name.clone(),
            agent: false,
            color: 1,
            mic: self.talk.as_ref().is_some_and(Talk::is_on),
            cam: self.look.as_ref().is_some_and(Look::is_on),
            came: Way::Quiet,
            contact: None,
        };
        let devices: HashMap<u64, (bool, bool)> = (self.peers.iter().flat_map(|p| &p.people))
            .map(|p| (p.number, (p.mic, p.cam)))
            .collect();
        let here = b.seated().map(|(who, number, name, agent, color)| {
            let (mic, cam) = devices.get(&number).copied().unwrap_or_default();
            // Only the host knows this, from those who are in.
            let from = |p: &&Peer| p.inside && p.number == number && !agent;
            let from = self.peers.iter().find(from).filter(|_| self.host);
            let person = Person {
                number,
                name: name.into(),
                agent,
                color,
                mic,
                cam,
                came: from.map_or(Way::Quiet, |p| p.came),
                contact: from.and_then(|p| p.contact),
            };
            (who, person)
        });
        let from_elsewhere: HashSet<u16> = self.seated.values().copied().collect();
        let (others, own): (Vec<_>, Vec<_>) = here.partition(|p| from_elsewhere.contains(&p.0));
        let own: Vec<Person> = [me]
            .into_iter()
            .chain(own.into_iter().map(|p| p.1))
            .collect();
        let ready = self.is_ready();
        for p in self.peers.iter().filter(|p| p.inside && ready) {
            let mut all = own.clone();
            if self.host {
                let theirs: HashSet<u64> = p.people.iter().map(|q| q.number).collect();
                let others = others.iter().map(|o| &o.1);
                all.extend(others.filter(|o| !theirs.contains(&o.number)).cloned());
            }
            if self.told.get(&p.guest) == Some(&all) {
                continue;
            }
            let mut m = Vec::new();
            put(&mut m, all.len() as u64);
            for q in &all {
                m.extend(q.number.to_le_bytes());
                list(&mut m, q.name.as_bytes());
                let of = |on: bool, flag: u8| if on { flag } else { 0 };
                let what = of(q.agent, AGENT) | of(q.mic, SPEAKS) | of(q.cam, SHOWS);
                m.extend([what | (q.came as u8) << CAME, q.color as u8]);
            }
            // Older versions do not read this.
            let known: Vec<_> = all.iter().filter_map(|q| Some((q, q.contact?))).collect();
            put(&mut m, known.len() as u64);
            for (q, (key, device)) in known {
                m.extend(q.number.to_le_bytes());
                m.extend(key);
                m.push(device as u8);
            }
            self.link.send(&[p.guest], Kind::Seats, m);
            self.told.insert(p.guest, all);
        }
    }

    // --- Texts in which several write, see `script` ---

    fn hear_letters(&mut self, id: TextId, from: u64, say: Say, b: &mut Board) {
        let (mail, lost) = self.rooms.hear(id, from, say);
        self.letters.extend(mail);
        if let Some(text) = lost {
            b.finish_text(id, text);
        }
    }

    /// The host has a version that can do that.
    fn writes_with_others(&self) -> bool {
        self.host || self.peers.first().is_some_and(|p| p.writes)
    }

    fn write_together(&mut self, b: &mut Board, r: &mut TileRenderer) {
        if !self.is_ready() || !self.writes_with_others() {
            b.write_alone();
            self.letters.clear();
            return;
        }
        // What one hears can be something to say, and the other way round.
        for _ in 0..8 {
            for (group, say) in std::mem::take(&mut b.cowriting.mail) {
                let Some(id) = b.text_id(group) else { continue };
                if self.host {
                    self.hear_letters(id, self.number, say, b);
                } else if let Some(p) = self.peers.first() {
                    let m = script::encode(id, self.number, &say);
                    self.link.send(&[p.guest], Kind::Letters, m);
                }
            }
            let mail = std::mem::take(&mut self.letters);
            if mail.is_empty() {
                break;
            }
            for (to, id, from, say) in mail {
                if to == self.number {
                    if let Err(e) = b.hear_letters(id, from, &say, r) {
                        eprintln!("what somebody writes: {e:#}");
                    }
                    continue;
                }
                let to = self.peers.iter().find(|p| p.inside && p.number == to);
                if let Some(p) = to {
                    let m = script::encode(id, from, &say);
                    self.link.send(&[p.guest], Kind::Letters, m);
                }
            }
        }
    }

    // --- The table, see `board::table::common` ---

    /// What others have said to agents, and whose table it is. If there are two, the host says which one counts.
    fn sit_together(&mut self, b: &mut Board, events: &mut Vec<Event>) {
        for p in &mut self.peers {
            let Some(m) = p.said.take() else { continue };
            if let Err(e) = b.hear_said(self.host.then_some(p.number), &m) {
                eprintln!("what somebody has said to agents: {e:#}");
            }
        }
        let own = self.host && b.table.is_some();
        let has = |p: &&Peer| p.inside && !p.table.is_empty() && !own;
        let all = || self.peers.iter().filter(has);
        let at = all().find(|p| Some(p.guest) == self.table_at);
        let at = at.or_else(|| all().next()).map(|p| p.guest);
        self.table_at = at;
        let Some(p) = self.peers.iter_mut().find(|p| Some(p.guest) == at) else {
            let _ = b.visit_table(None);
            return;
        };
        match b.visit_table(Some(&p.table)) {
            Ok(true) => events.push(Event::Table(b.table_from().unwrap_or_default().into())),
            Ok(false) => {}
            Err(e) => {
                eprintln!("the table of somebody else: {e:#}");
                p.table.clear();
            }
        }
    }

    /// One is in it, and the line is there.
    pub fn is_ready(&self) -> bool {
        matches!(self.state, State::Joined | State::Open | State::Opening)
    }

    fn tell_table(&mut self, b: &Board) {
        let to = self.inside();
        if to.is_empty() || !self.is_ready() {
            return;
        }
        let own = b.table_to_tell();
        let own = own.map(|t| signed(self.number, &self.name, &t));
        let there = self.peers.iter().find(|p| Some(p.guest) == self.table_at);
        for guest in to {
            let theirs = there.filter(|p| self.host && p.guest != guest);
            let theirs = theirs.map(|p| &p.table);
            let m = own.as_ref().or(theirs).cloned().unwrap_or_default();
            let told = self.told_table.entry(guest).or_default();
            if *told != m {
                self.link.send(&[guest], Kind::Table, m.clone());
                *told = m;
            }
        }
    }

    fn tell_said(&mut self, b: &Board) {
        if !self.is_ready() {
            return;
        }
        for p in self.peers.iter().filter(|p| p.inside) {
            let (at, told) = self.told_said.entry(p.guest).or_default();
            if *at == b.says {
                continue;
            }
            *at = b.says;
            let m = match self.host {
                true => b.said_to_tell(None, Some(p.number)),
                false => b.said_to_tell(Some(self.number), None),
            };
            if *told != m {
                self.link.send(&[p.guest], Kind::Said, m.clone());
                *told = m;
            }
        }
    }

    /// Where the person here and their agents point, and what is being drawn there.
    fn tell_points(&mut self, now: f64, b: &mut Board, r: &TileRenderer) {
        let to = self.inside();
        if to.is_empty() || now - self.pointed < POINT {
            return;
        }
        let say = |number: u64, place: &Place, at: [f64; 2], reach: f64| {
            let mut m = number.to_le_bytes().to_vec();
            put_place(&mut m, place);
            [at[0], at[1], reach]
                .iter()
                .for_each(|v| m.extend(v.to_le_bytes()));
            m
        };
        let here = b.pointed_at(r);
        let (place, at, reach) = &here;
        let word = say(self.number, place, *at, *reach);
        // Whoever knows only pointers does not mind that something follows.
        let room = WORD.saturating_sub(word.len());
        let mut tails = b.tell_making(room);
        tails.extend(b.tell_hand(room, r));
        if !tails.is_empty() || self.last_point.as_ref() != Some(&here) {
            if tails.is_empty() {
                self.link.point(to.clone(), word);
            } else {
                for t in &tails {
                    self.link.point(to.clone(), [&word[..], t].concat());
                }
            }
            self.last_point = Some(here);
            self.pointed = now;
        }
        let from_elsewhere: HashSet<u16> = self.seated.values().copied().collect();
        for (who, number, ..) in b.seated().filter(|s| !from_elsewhere.contains(&s.0)) {
            let Some((place, at, reach, since)) = b.points_at(who) else {
                continue;
            };
            if self.agents_point.insert(who, since) != Some(since) {
                self.link.point(to.clone(), say(number, place, at, reach));
                self.pointed = now;
            }
        }
    }

    fn point(
        &mut self,
        guest: Guest,
        m: &[u8],
        b: &mut Board,
        renderer: &TileRenderer,
    ) -> anyhow::Result<()> {
        let mut r = Reader(m);
        let number = u64::from_le_bytes(r.array()?);
        let place = r.place()?;
        let at = [r.f64()?, r.f64()?];
        let reach = r.f64()?;
        let host = self.host;
        let mut peers = self.peers.iter();
        let from = peers
            .find(|p| !host || p.guest == guest)
            .context("nobody")?;
        let own = from.people.iter().any(|p| p.number == number);
        if let Some(&who) = self.seated.get(&number).filter(|_| own && reach > 0.0) {
            b.point(who, &place, at, reach);
            match Tail::read(&mut r)? {
                Some(Tail::Held(h)) => b.holds(who, &place, h, renderer),
                Some(t) => b.grows(who, &place, t),
                None => {}
            }
        }
        Ok(())
    }
}

/// False if it cannot be read.
fn take(b: &mut Board, m: &[u8]) -> bool {
    let Some(s) = &mut b.shared else { return true };
    match s.merge.take(&mut b.doc, m) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("a change of somebody else: {e:#}");
            false
        }
    }
}
