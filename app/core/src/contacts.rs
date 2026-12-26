//! People and devices one has drawn with. They become contacts by themselves, and need neither a link nor to knock from
//! then on. Who of them is there is in `presence`.
//!
//! The identity of this device is made once, and never written over: not by an update, and not if it cannot be read.

use crate::board::Board;
use crate::link::{Invitation, Reach};
use crate::merge::{Reader, list, put};
pub use crate::presence::Key;
use crate::presence::{News, Offer, Presence};
use crate::session::{Session, clean_name};
use anyhow::{Context as _, ensure};
use iroh::{PublicKey, SecretKey, Signature};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

const IDENTITY: &str = "identity";
const FIRST_LINE: &str = "Denkink identity 1. Never copy it to another device.";
const LIST: &str = "contacts";
const MAGIC: &[u8] = b"DENKINK CONTACTS";
const VERSION: u8 = 1;
/// Whoever is there on a line of a session signs its two ends with this before them.
const VOUCH: &[u8] = b"denkink contact 1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Other,
    Mac,
    Phone,
}

impl Device {
    #[cfg(target_os = "macos")]
    const OWN: Self = Self::Mac;
    #[cfg(target_os = "android")]
    const OWN: Self = Self::Phone;
    #[cfg(not(any(target_os = "macos", target_os = "android")))]
    const OWN: Self = Self::Other;

    fn of(n: u8) -> Self {
        match n {
            1 => Self::Mac,
            2 => Self::Phone,
            _ => Self::Other,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Mac => "Mac",
            Self::Phone => "Phone",
            Self::Other => "",
        }
    }
}

// --- The identity ---

#[derive(Clone)]
pub struct Identity(SecretKey);

impl Identity {
    /// The one in this folder. Whoever has the lock is the only one who uses it.
    fn open(folder: &Path) -> anyhow::Result<(Self, Arc<File>)> {
        std::fs::create_dir_all(folder)?;
        let lock = lock(folder)?;
        let path = folder.join(IDENTITY);
        if !path.try_exists()? {
            let key = SecretKey::generate();
            let hex = data_encoding::HEXLOWER.encode(&key.to_bytes());
            keep_secret(&path, &format!("{FIRST_LINE}\n{hex}\n"))?;
        }
        let text = std::fs::read_to_string(&path)?;
        let hex = text.lines().nth(1).unwrap_or("").trim().as_bytes();
        let key = data_encoding::HEXLOWER_PERMISSIVE.decode(hex);
        let key: Option<Key> = key.ok().and_then(|k| k.try_into().ok());
        let key = key.context("the identity of this device cannot be read")?;
        Ok((Self(SecretKey::from_bytes(&key)), lock))
    }

    pub fn key(&self) -> Key {
        *self.0.public().as_bytes()
    }

    /// Proves to whoever is at the other end of a line that this one is here.
    pub fn vouch(&self, here: &Key, there: &Key) -> Vec<u8> {
        let mut b = vec![Device::OWN as u8];
        b.extend(self.key());
        b.extend(self.0.sign(&vouched(here, there)).to_bytes());
        b
    }
}

/// Nobody else on this device gets it as long as it is kept. On a phone the app can begin again in the same process.
fn lock(folder: &Path) -> anyhow::Result<Arc<File>> {
    static OWN: Mutex<Vec<(PathBuf, Weak<File>)>> = Mutex::new(Vec::new());
    let mut own = OWN.lock().expect("locks");
    own.retain(|l| l.1.strong_count() > 0);
    if let Some(l) = own
        .iter()
        .find(|l| l.0 == folder)
        .and_then(|l| l.1.upgrade())
    {
        return Ok(l);
    }
    let file = File::create(folder.join(".identity.lock"))?;
    file.try_lock()
        .context("another Denkink on this device uses them")?;
    let file = Arc::new(file);
    own.push((folder.into(), Arc::downgrade(&file)));
    Ok(file)
}

fn vouched(from: &Key, to: &Key) -> Vec<u8> {
    [VOUCH, from, to].concat()
}

/// Who is at the other end, if they have proved it.
pub fn proven(b: &[u8], there: &Key, here: &Key) -> Option<(Key, Device)> {
    let mut r = Reader(b);
    let [device] = r.array().ok()?;
    let key: Key = r.array().ok()?;
    let signed = Signature::from_bytes(&r.array().ok()?);
    let who = PublicKey::from_bytes(&key).ok()?;
    who.verify(&vouched(there, here), &signed).ok()?;
    Some((key, Device::of(device)))
}

/// A file that only the person here can read. Whoever calls this has the lock, and nothing is there yet.
fn keep_secret(path: &Path, text: &str) -> anyhow::Result<()> {
    use std::io::Write as _;
    let part = path.with_extension("part");
    let mut how = File::options();
    how.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    let mut f = how.open(&part)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&part, path)?;
    Ok(())
}

// --- The list ---

#[derive(Clone, Debug, PartialEq)]
struct Contact {
    key: Key,
    name: String,
    device: Device,
    blocked: bool,
    /// When one has drawn with them last, in seconds.
    last: u64,
}

struct Book {
    all: Vec<Contact>,
    /// The contacts see when one is there.
    visible: bool,
}

impl Default for Book {
    fn default() -> Self {
        let all = Vec::new();
        Self { all, visible: true }
    }
}

impl Book {
    fn encode(&self) -> Vec<u8> {
        let mut b = [MAGIC, &[VERSION, u8::from(self.visible)]].concat();
        put(&mut b, self.all.len() as u64);
        for c in &self.all {
            b.extend(c.key);
            b.extend([c.device as u8, u8::from(c.blocked)]);
            put(&mut b, c.last);
            list(&mut b, c.name.as_bytes());
        }
        b
    }

    fn decode(b: &[u8]) -> anyhow::Result<Self> {
        let mut r = Reader(b);
        ensure!(r.bytes(MAGIC.len())? == MAGIC, "this is no list");
        let [version, visible] = r.array()?;
        ensure!(version == VERSION, "a newer Denkink has written them");
        let mut all = Vec::new();
        for _ in 0..r.whole()? {
            let key = r.array()?;
            let [device, blocked] = r.array()?;
            all.push(Contact {
                key,
                device: Device::of(device),
                blocked: blocked != 0,
                last: r.whole()?,
                name: clean_name(&r.text(24)?),
            });
        }
        let visible = visible != 0;
        Ok(Self { all, visible })
    }
}

// --- What the window shows ---

/// One of them.
#[derive(Clone, Debug, PartialEq)]
pub struct One {
    pub key: Key,
    pub name: String,
    pub device: Device,
    pub here: bool,
    /// They were asked to come, and have not answered yet.
    pub invited: bool,
    /// They draw here.
    pub inside: bool,
    pub blocked: bool,
}

impl One {
    /// For the name of a button.
    pub fn id(&self) -> String {
        data_encoding::HEXLOWER.encode(&self.key[..6])
    }
}

/// Somebody wants one to come.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub key: Key,
    pub name: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// Who is there comes first, then who one has drawn with last.
    pub all: Vec<One>,
    pub call: Option<Call>,
    /// Is this one to be removed?
    pub asked: Option<Key>,
    pub visible: bool,
    /// Why there are none on this device now.
    pub trouble: Option<String>,
}

impl Seen {
    pub fn asked(&self) -> Option<&One> {
        self.all.iter().find(|o| Some(o.key) == self.asked)
    }
}

/// What the window has to do.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// Somebody wants one to come.
    Called,
    /// They do not come this time.
    Declined(String),
}

/// What the person wants.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// They are to come to the drawing that is open here. Once more: not any more.
    Invite(Key),
    /// The answer to whoever calls.
    Answer(bool),
    /// Asks whether this one is really to be removed. None: not.
    Ask(Option<Key>),
    /// True: they cannot even knock from now on.
    Remove(Key, bool),
    Unblock(Key),
    /// The contacts see when one is there.
    BeVisible(bool),
}

/// What has to be done for that.
#[derive(Debug, PartialEq)]
pub enum Next {
    Share,
    Join(Invitation),
    End,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Contacts {
    folder: PathBuf,
    reach: Reach,
    wake: Wake,
    name: String,
    me: Option<Identity>,
    /// As long as this one lives, no other Denkink uses the identity.
    _lock: Option<Arc<File>>,
    book: Book,
    presence: Option<Presence>,
    here: HashSet<Key>,
    /// Who is to come, and what they were told.
    wanted: HashMap<Key, Option<Offer>>,
    inside: HashSet<Key>,
    calls: Vec<(Key, Offer)>,
    /// The last one of each that was declined or taken. It comes again whenever their line does.
    answered: HashMap<Key, u64>,
    asked: Option<Key>,
    trouble: Option<String>,
}

impl Contacts {
    /// `folder`: where they are kept. On a phone nothing of it may go into a backup.
    pub fn open(
        folder: &Path,
        name: &str,
        reach: Reach,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let mut c = Self {
            folder: folder.into(),
            reach,
            wake: Arc::new(wake),
            name: clean_name(name),
            me: None,
            _lock: None,
            book: Book::default(),
            presence: None,
            here: HashSet::new(),
            wanted: HashMap::new(),
            inside: HashSet::new(),
            calls: Vec::new(),
            answered: HashMap::new(),
            asked: None,
            trouble: None,
        };
        if let Err(e) = c.read() {
            c.trouble = Some(format!("{e:#}"));
        }
        c.show_oneself();
        c
    }

    fn read(&mut self) -> anyhow::Result<()> {
        let (me, lock) = Identity::open(&self.folder)?;
        let path = self.folder.join(LIST);
        if path.try_exists()? {
            self.book = Book::decode(&std::fs::read(path)?).context("the list cannot be read")?;
        }
        // Only now, so that nothing is ever written over a list that nobody could read.
        (self.me, self._lock) = (Some(me), Some(lock));
        Ok(())
    }

    fn keep(&mut self) {
        if self.me.is_none() {
            return;
        }
        let done = crate::file::write(&self.folder.join(LIST), &self.book.encode());
        self.trouble = done.err().map(|e| format!("they are not saved: {e:#}"));
    }

    fn friends(&self) -> HashSet<Key> {
        let all = self.book.all.iter().filter(|c| !c.blocked);
        all.map(|c| c.key).collect()
    }

    /// Begins to be there for others, or ends it. Whoever has no contacts talks to nobody.
    fn show_oneself(&mut self) {
        let friends = self.friends();
        let Some(me) = &self.me else { return };
        if !self.book.visible || friends.is_empty() {
            // To say goodbye takes a moment.
            if let Some(p) = self.presence.take() {
                std::thread::spawn(move || drop(p));
            }
            self.here.clear();
            self.calls.clear();
            return;
        }
        let presence = self.presence.get_or_insert_with(|| {
            let wake = self.wake.clone();
            let p = Presence::new(self.reach, me.0.clone(), hello(&self.name), move || wake());
            for (k, o) in &self.wanted {
                p.offer(*k, o.clone());
            }
            p
        });
        presence.know(friends);
    }

    pub fn identity(&self) -> Option<Identity> {
        self.me.clone()
    }

    pub fn use_name(&mut self, name: &str) {
        let name = clean_name(name);
        if name != self.name {
            self.name = name;
            if let Some(p) = &self.presence {
                p.say_hello(hello(&self.name));
            }
        }
    }

    /// The window is used again.
    pub fn look_again(&self) {
        if let Some(p) = &self.presence {
            p.look_again();
        }
    }

    /// One draws with somebody who has proved who they are.
    pub fn met(&mut self, key: Key, name: &str, device: Device) {
        if self.me.as_ref().is_none_or(|m| m.key() == key) {
            return;
        }
        let name = clean_name(name);
        let last = SystemTime::now().duration_since(UNIX_EPOCH);
        let last = last.map_or(0, |t| t.as_secs());
        match self.book.all.iter_mut().find(|c| c.key == key) {
            Some(c) => (c.name, c.device, c.last) = (name, device, last),
            None => self.book.all.push(Contact {
                key,
                name,
                device,
                blocked: false,
                last,
            }),
        }
        self.keep();
        self.show_oneself();
    }

    /// To be called often. It hears who is there, and tells whoever is wanted where to come.
    pub fn step(&mut self, session: Option<&mut Session>, title: &str) -> Vec<Event> {
        let mut events = Vec::new();
        for n in self
            .presence
            .iter()
            .flat_map(Presence::news)
            .collect::<Vec<_>>()
        {
            self.hear(n, &mut events);
        }
        self.inside.clear();
        let mut invitation = None;
        if let Some(s) = session {
            let blocked = self.book.all.iter().filter(|c| c.blocked);
            s.trust(self.friends(), blocked.map(|c| c.key).collect());
            self.inside.extend(s.with());
            let here = s.invitation().map(Invitation::text);
            // Nobody has to be called to where they are already.
            self.calls
                .retain(|c| Some(&c.1.invitation) != here.as_ref());
            if s.is_host() {
                invitation = Some(here);
            }
        }
        match invitation {
            // It is not shared, or by somebody else.
            None => self.wanted.clear(),
            Some(None) => return events,
            Some(Some(text)) => {
                let inside = &self.inside;
                self.wanted.retain(|k, _| !inside.contains(k));
                for (k, told) in &mut self.wanted {
                    if told.as_ref().is_some_and(|o| o.invitation == text) {
                        continue;
                    }
                    let now = SystemTime::now().duration_since(UNIX_EPOCH);
                    let offer = Offer {
                        n: now.map_or(0, |t| t.as_micros() as u64),
                        invitation: text.clone(),
                        title: title.into(),
                    };
                    *told = Some(offer.clone());
                    if let Some(p) = &self.presence {
                        p.offer(*k, Some(offer));
                    }
                }
            }
        }
        if let Some(p) = &self.presence {
            p.only_offer(|k| self.wanted.contains_key(k));
        }
        events
    }

    fn hear(&mut self, n: News, events: &mut Vec<Event>) {
        let place = |s: &Self, k: &Key| s.book.all.iter().position(|c| c.key == *k && !c.blocked);
        match n {
            News::Here(k, b) => {
                let Some(i) = place(self, &k) else { return };
                self.here.insert(k);
                let mut r = Reader(&b);
                let (Ok(name), Ok([device])) = (r.text(24), r.array()) else {
                    return;
                };
                let (name, device) = (clean_name(&name), Device::of(device));
                let c = &mut self.book.all[i];
                if (&c.name, c.device) != (&name, device) {
                    (c.name, c.device) = (name, device);
                    self.keep();
                }
            }
            News::Gone(k) => {
                self.here.remove(&k);
                self.calls.retain(|c| c.0 != k);
            }
            News::Offer(k, what) => {
                let old = self.calls.iter().any(|c| c.0 == k);
                self.calls.retain(|c| c.0 != k);
                let what = what.filter(|o| self.answered.get(&k) != Some(&o.n));
                if let Some(o) = what.filter(|_| place(self, &k).is_some()) {
                    self.calls.push((k, o));
                    if !old {
                        events.push(Event::Called);
                    }
                }
            }
            News::Declined(k, n) => {
                let this = |o: &Option<Offer>| o.as_ref().is_some_and(|o| o.n == n);
                if self.wanted.get(&k).is_some_and(this) {
                    self.wanted.remove(&k);
                    if let Some(i) = place(self, &k) {
                        events.push(Event::Declined(self.book.all[i].name.clone()));
                    }
                }
            }
            News::Failed(e) => self.trouble = Some(e),
        }
    }

    // --- What the person wants ---

    pub fn obey(&mut self, o: Order, s: Option<&mut Session>, b: &mut Board) -> Option<Next> {
        match o {
            Order::Invite(key) => {
                self.invite(key);
                let shared = s.is_some_and(|s| s.is_host());
                return (!shared && self.wanted.contains_key(&key)).then_some(Next::Share);
            }
            Order::Answer(yes) => return self.answer(yes).map(Next::Join),
            Order::Ask(key) => self.asked = key,
            Order::Remove(key, block) => {
                self.remove(key, block);
                return s
                    .is_some_and(|s| s.drop_contact(key, b))
                    .then_some(Next::End);
            }
            Order::Unblock(key) => self.unblock(key),
            Order::BeVisible(on) => {
                self.book.visible = on;
                self.keep();
                self.show_oneself();
            }
        }
        None
    }

    /// Nobody sees it any more.
    pub fn forget_question(&mut self) {
        self.asked = None;
    }

    fn invite(&mut self, key: Key) {
        if !self.friends().contains(&key) || self.inside.contains(&key) {
            return;
        }
        if self.wanted.remove(&key).is_none() {
            self.wanted.insert(key, None);
        }
    }

    /// With a yes it is where to go.
    fn answer(&mut self, yes: bool) -> Option<Invitation> {
        if self.calls.is_empty() {
            return None;
        }
        let (key, offer) = self.calls.remove(0);
        self.answered.insert(key, offer.n);
        if yes {
            return Invitation::find(&offer.invitation)?.ok();
        }
        if let Some(p) = &self.presence {
            p.decline(key, offer.n);
        }
        None
    }

    /// They do not see any more when one is there, and nobody lets them in without being asked.
    fn remove(&mut self, key: Key, block: bool) {
        self.asked = None;
        if block {
            let all = self.book.all.iter_mut();
            all.filter(|c| c.key == key).for_each(|c| c.blocked = true);
        } else {
            self.book.all.retain(|c| c.key != key);
        }
        self.wanted.remove(&key);
        self.here.remove(&key);
        self.calls.retain(|c| c.0 != key);
        self.keep();
        self.show_oneself();
    }

    fn unblock(&mut self, key: Key) {
        let all = self.book.all.iter_mut();
        all.filter(|c| c.key == key).for_each(|c| c.blocked = false);
        self.keep();
        self.show_oneself();
    }

    pub fn seen(&self) -> Seen {
        let mut all: Vec<&Contact> = self.book.all.iter().collect();
        all.sort_by_key(|c| {
            let rank = match () {
                () if c.blocked => 2,
                () if self.here.contains(&c.key) => 0,
                () => 1,
            };
            (rank, std::cmp::Reverse(c.last))
        });
        let one = |c: &Contact| One {
            key: c.key,
            name: c.name.clone(),
            device: c.device,
            here: self.here.contains(&c.key),
            invited: self.wanted.contains_key(&c.key),
            inside: self.inside.contains(&c.key),
            blocked: c.blocked,
        };
        let name = |k: &Key| self.book.all.iter().find(|c| c.key == *k);
        let call = self.calls.first().and_then(|(k, o)| {
            Some(Call {
                key: *k,
                name: name(k)?.name.clone(),
                title: o.title.clone(),
            })
        });
        Seen {
            all: all.into_iter().map(one).collect(),
            call,
            asked: self.asked,
            visible: self.book.visible,
            trouble: self.trouble.clone(),
        }
    }
}

fn hello(name: &str) -> Vec<u8> {
    let mut b = Vec::new();
    list(&mut b, name.as_bytes());
    b.push(Device::OWN as u8);
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn folder(name: &str) -> PathBuf {
        let f =
            std::env::temp_dir().join(format!("denkink-contacts-{}-{name}", std::process::id()));
        std::fs::remove_dir_all(&f).ok();
        f
    }

    fn open(f: &Path, name: &str) -> Contacts {
        Contacts::open(f, name, Reach::Here, || {})
    }

    #[test]
    fn the_identity_is_made_once_and_never_written_over() {
        let f = folder("identity");
        let first = open(&f, "Mia").identity().unwrap().key();
        assert_eq!(open(&f, "Mia").identity().unwrap().key(), first);
        let path = f.join(IDENTITY);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Whatever has happened to it, it stays as it is, and nobody is invented instead.
        for damaged in ["", "Denkink identity 1.\nabc", "something else"] {
            std::fs::write(&path, damaged).unwrap();
            let c = open(&f, "Mia");
            assert!(c.identity().is_none() && c.seen().trouble.is_some());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged);
        }
        std::fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn a_list_that_cannot_be_read_is_not_written_over() {
        let f = folder("list");
        let mut c = open(&f, "Mia");
        c.met([7; 32], "Ben", Device::Phone);
        c.met(c.identity().unwrap().key(), "Mia", Device::Mac);
        c.remove([7; 32], true);
        drop(c);
        let c = open(&f, "Mia");
        let all = c.seen().all;
        assert_eq!(all.len(), 1, "nobody is their own contact");
        assert!(all[0].blocked && all[0].name == "Ben" && all[0].device == Device::Phone);
        drop(c);
        // From a newer version.
        let path = f.join(LIST);
        let mut b = std::fs::read(&path).unwrap();
        b[MAGIC.len()] = VERSION + 1;
        std::fs::write(&path, &b).unwrap();
        let mut c = open(&f, "Mia");
        c.met([8; 32], "Kim", Device::Mac);
        assert!(c.seen().trouble.is_some());
        assert_eq!(std::fs::read(&path).unwrap(), b);
        for n in 0..b.len() {
            assert!(Book::decode(&b[..n]).is_err());
        }
        std::fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn nobody_passes_for_somebody_else() {
        let own = |n: u8| Identity(SecretKey::from_bytes(&[n; 32]));
        let (mia, ben) = (own(1), own(2));
        let (here, there) = ([3; 32], [4; 32]);
        let proof = mia.vouch(&there, &here);
        assert_eq!(proven(&proof, &there, &here).unwrap().0, mia.key());
        // On another line, or in the other direction.
        assert_eq!(proven(&proof, &[5; 32], &here), None);
        assert_eq!(proven(&proof, &there, &[5; 32]), None);
        assert_eq!(proven(&proof, &here, &there), None);
        // With the name of somebody else.
        let mut false_name = proof.clone();
        false_name[1..33].copy_from_slice(&ben.key());
        assert_eq!(proven(&false_name, &there, &here), None);
        for n in 0..proof.len() {
            assert_eq!(proven(&proof[..n], &there, &here), None);
        }
    }

    /// Over the servers that tell where somebody is, with nothing but the identity. Needs the internet.
    #[test]
    #[ignore = "asks servers"]
    fn contacts_find_each_other_in_the_world() {
        let (f, g) = (folder("world-a"), folder("world-b"));
        let world = |f: &Path, name| Contacts::open(f, name, Reach::World, || {});
        let (mut a, mut b) = (world(&f, "A"), world(&g, "B"));
        let key = |c: &Contacts| c.identity().unwrap().key();
        let since = Instant::now();
        a.met(key(&b), "B", Device::Other);
        // The other one comes a while later.
        std::thread::sleep(Duration::from_secs(2));
        b.met(key(&a), "A", Device::Other);
        let come = Instant::now();
        while ![&a, &b].iter().all(|c| c.seen().all[0].here) {
            assert!(
                since.elapsed().as_secs() < 45,
                "{:?} {:?}",
                a.seen(),
                b.seen()
            );
            std::thread::sleep(Duration::from_millis(20));
            a.step(None, "");
            b.step(None, "");
        }
        println!("both there after {:.1} s", come.elapsed().as_secs_f64());
        drop(b);
        let gone = Instant::now();
        while a.seen().all[0].here {
            assert!(gone.elapsed().as_secs() < 45);
            std::thread::sleep(Duration::from_millis(20));
            a.step(None, "");
        }
        println!("gone after {:.1} s", gone.elapsed().as_secs_f64());
        drop(a);
        [f, g]
            .into_iter()
            .for_each(|f| std::fs::remove_dir_all(f).unwrap());
    }

    #[test]
    fn contacts_see_each_other_until_one_is_removed() {
        let (f, g) = (folder("see-a"), folder("see-b"));
        let (mut a, mut b) = (open(&f, "Mia"), open(&g, "Ben"));
        let key = |c: &Contacts| c.identity().unwrap().key();
        let (mia, ben) = (key(&a), key(&b));
        let here = |c: &Contacts| c.seen().all.iter().filter(|o| o.here).count();
        let wait = |a: &mut Contacts,
                    b: &mut Contacts,
                    what: &str,
                    done: &dyn Fn(&Contacts, &Contacts) -> bool| {
            let since = Instant::now();
            while !done(a, b) {
                assert!(
                    since.elapsed().as_secs() < 20,
                    "{what}: {:?} {:?}",
                    a.seen(),
                    b.seen()
                );
                std::thread::sleep(Duration::from_millis(10));
                a.step(None, "");
                b.step(None, "");
            }
        };
        assert!(a.presence.is_none(), "whoever knows nobody talks to nobody");
        a.met(ben, "Ben", Device::Phone);
        b.met(mia, "Mia", Device::Mac);
        wait(&mut a, &mut b, "both there", &|a, b| here(a) + here(b) == 2);
        // A new name comes by itself.
        a.use_name("Maria");
        wait(&mut a, &mut b, "a new name", &|_, b| {
            b.seen().all[0].name == "Maria"
        });
        let not = |c: &mut Contacts, o| {
            let mut board = Board::new(bench_core::camera::Camera {
                center: [0.0; 2],
                zoom: 1.0,
            });
            assert_eq!(c.obey(o, None, &mut board), None);
        };
        not(&mut a, Order::BeVisible(false));
        wait(&mut a, &mut b, "hidden", &|_, b| here(b) == 0);
        not(&mut a, Order::BeVisible(true));
        wait(&mut a, &mut b, "there again", &|a, b| {
            here(a) + here(b) == 2
        });
        not(&mut a, Order::Remove(ben, false));
        wait(&mut a, &mut b, "removed", &|a, b| {
            here(b) == 0 && a.seen().all.is_empty()
        });
        // Ben still knows her, looks for her, and is not told.
        b.look_again();
        std::thread::sleep(Duration::from_millis(300));
        b.step(None, "");
        assert!(here(&b) == 0 && b.seen().all.len() == 1);
        drop((a, b));
        [f, g]
            .into_iter()
            .for_each(|f| std::fs::remove_dir_all(f).unwrap());
    }
}
