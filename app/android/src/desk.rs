//! What is done with drawings as a whole: opening, bringing and sending them, their small pictures, and sharing one with
//! others. `canvas` calls it between two pictures.

use crate::canvas::Canvas;
use crate::{Open, Shared};
use anyhow::{Context as _, bail, ensure};
use backend_capsule::{Shot, TileRenderer};
use denkink_core::board::{Act, Board};
use denkink_core::contacts::{self, Contacts, Next};
use denkink_core::kept::{self, Back, Kept};
use denkink_core::library::Spot;
use denkink_core::link::End;
use denkink_core::people::{self, Order, farewell};
use denkink_core::picture::{Gpu, Job, Painter, Take, To};
use denkink_core::session::{Drawing, Event, Session};
use denkink_core::store::{EXTENSION, Store, title_of};
use denkink_core::{desk, file, opens, photo};
use rune::FileHandle;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Where other apps' files are put for this one, and where pictures wait to be sent. Below the folder of the drawings.
pub const CAME: &str = "came";
pub const SENT: &str = "sent";
/// Of a file from outside. More would not fit into the memory anyway.
const LARGEST: u64 = 512 << 20;

pub enum Command {
    New,
    Open(PathBuf),
    /// Opens it where the search has found something, which has a name.
    Visit(PathBuf, String, Spot),
    /// Looks which drawings there are.
    List,
    Rename(PathBuf, String),
    Delete(PathBuf),
    /// Drawings and pictures from elsewhere.
    Bring(Vec<FileHandle>),
    /// The same, which `DenkinkActivity` has put there.
    Came(PathBuf),
    /// Sends what is chosen, or everything. How the file ends says what it is.
    Send(&'static str),
    /// The drawing of somebody else has come.
    Joined(Box<Drawing>),
}

/// What another thread has read.
pub enum Arrived {
    Act(Act),
    Drawing(String, Vec<u8>),
    Invitation(String),
    Not(String),
}

/// What it is, by what is in it. Apps for messages give files names of their own, without the end that says so.
fn read(name: &str, bytes: Vec<u8>) -> anyhow::Result<Arrived> {
    let path = Path::new(name);
    if let Some(link) = people::invitation_in(&bytes) {
        return Ok(Arrived::Invitation(link));
    }
    if people::is_invitation(path) {
        bail!("there is no invitation in it");
    }
    let named = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
    if named || file::is_drawing(&bytes) {
        // One that cannot be read does not get a file here.
        file::decode(&bytes)?;
        let title = if named {
            title_of(path)
        } else {
            "Drawing".into()
        };
        return Ok(Arrived::Drawing(title, bytes));
    }
    Ok(Arrived::Act(Act::Image(photo::read(bytes)?, false)))
}

/// Reading takes longer than a frame.
pub fn bring(l: &Shared, files: Vec<FileHandle>) {
    let (arrived, wake) = (l.arrived.clone(), l.waking());
    std::thread::spawn(move || {
        for f in files {
            let small = f.size().is_none_or(|s| s <= LARGEST);
            let bytes = if small {
                f.read_bytes().map_err(anyhow::Error::from)
            } else {
                Err(anyhow::anyhow!("it is too large"))
            };
            let done = bytes.and_then(|b| read(f.name(), b));
            let done = done
                .unwrap_or_else(|e| Arrived::Not(format!("Could not read {}: {e:#}", f.name())));
            arrived.lock().expect("files").push(done);
            wake();
        }
    });
}

/// Does something with the drawing that is open, if it is shared for good.
fn with_kept<T>(l: &mut Shared, what: impl FnOnce(&mut Kept) -> T) -> Option<T> {
    l.store.as_mut()?.kept.as_mut().map(what)
}

/// The line to the others ends. `ends`: for good.
fn part(l: &mut Shared, b: &mut Board, ends: bool) {
    if let Some(store) = &mut l.store {
        desk::part(b, &mut l.session, store, ends);
    }
}

/// Another try to go somewhere has come to nothing, and the drawing here goes on as before.
fn go_on(l: &Shared, b: &mut Board, r: &mut TileRenderer) {
    if let Some(store) = &l.store {
        desk::go_on(b, store, r);
    }
}

/// A few words for a moment.
pub fn say(l: &mut Shared, words: String) {
    let stays = people::stays(&words);
    l.people.said = Some((Instant::now(), words));
    let wake = l.waking();
    std::thread::spawn(move || {
        std::thread::sleep(stays + Duration::from_millis(20));
        wake();
    });
    l.wake();
}

fn painter(l: &mut Shared) -> &mut Painter {
    if l.painter.is_none() {
        l.painter = Some(Painter::new(l.waking()));
    }
    l.painter.as_mut().expect("made above")
}

impl Canvas {
    pub fn obey(&mut self, l: &mut Shared, r: &mut TileRenderer, gpu: Option<&Gpu>) {
        let arrived = std::mem::take(&mut *l.arrived.clone().lock().expect("files"));
        if !arrived.is_empty() {
            // What becomes of it is seen with the next picture, and nobody else asks for one.
            l.wake();
        }
        for a in arrived {
            match a {
                Arrived::Act(a) => l.acts.push(a),
                Arrived::Not(why) => l.note = Some(why),
                Arrived::Invitation(text) => {
                    if !crate::people::invited_to(l, &text) {
                        l.note = Some("There is no invitation in this file.".into());
                    }
                }
                Arrived::Drawing(title, bytes) => {
                    let Some(path) = l.store.as_ref().map(|s| s.unused_like(&title)) else {
                        continue;
                    };
                    match file::write(&path, &bytes) {
                        Ok(()) => l.commands.push(Command::Open(path)),
                        Err(e) => l.note = Some(format!("Not kept: {e:#}")),
                    }
                }
            }
        }
        // Whatever comes after a drawing waits until that is there.
        while self.coming.is_none() && !l.commands.is_empty() {
            let c = l.commands.remove(0);
            if let Err(e) = self.command(c, l, r, gpu) {
                l.note = Some(format!("That did not work: {e:#}"));
            }
            self.told = self.board.changes;
            self.list(l, gpu);
            l.wake();
        }
        self.show_pictures(l);
    }

    /// Whatever leaves the drawing here has saved it before.
    fn command(
        &mut self,
        c: Command,
        l: &mut Shared,
        r: &mut TileRenderer,
        gpu: Option<&Gpu>,
    ) -> anyhow::Result<()> {
        self.board.land_change(r)?;
        self.board.end_typing(r)?;
        let here = l.store.as_ref().context("no folder")?.path.clone();
        let leaves = match &c {
            Command::New => true,
            Command::Open(p) | Command::Visit(p, ..) => *p != here,
            Command::Delete(p) => *p == here,
            Command::Joined(_) => {
                // The session is the one that brings it.
                self.board.land(r);
                false
            }
            _ => false,
        };
        if leaves {
            // What is shared is this drawing, not whatever is looked at here.
            part(l, &mut self.board, matches!(c, Command::Delete(_)));
            self.board.land(r);
        }
        let changed = self.board.changes != self.told;
        let store = l.store.as_mut().context("no folder")?;
        // The page with all drawings shows this one as it is now. And a save on its way must not bring back a file that
        // is deleted.
        store.settle();
        if store.has_changes() || changed {
            store.save_now(self.board.picture(r))?;
        }
        match c {
            Command::New => desk::start_new(&mut self.board, store, r),
            Command::Open(path) if path == here => {}
            Command::Open(path) if gpu.is_some() => self.begin_to_open(path, None, false, l)?,
            Command::Open(path) => desk::change_to(&mut self.board, path, store, r)?,
            Command::Visit(path, name, spot) if path != here && gpu.is_some() => {
                self.begin_to_open(path, Some((name, spot)), false, l)?;
            }
            Command::Visit(path, name, spot) => {
                if path != here {
                    desk::change_to(&mut self.board, path, store, r)?;
                }
                opens::visit(&mut self.board, &(name, spot), store, r)?;
            }
            Command::List => {}
            Command::Rename(path, name) => store.rename(&path, &name)?,
            Command::Delete(path) => {
                std::fs::remove_file(&path)?;
                kept::moved(store.folder(), &path, None)?;
                if path == here {
                    desk::leave(&mut self.board, store, r);
                }
            }
            Command::Bring(files) => bring(l, files),
            Command::Came(path) => {
                let name = path
                    .file_name()
                    .context("no name")?
                    .to_string_lossy()
                    .into_owned();
                let f = FileHandle::from_bytes(name, std::fs::read(&path)?);
                std::fs::remove_file(&path).ok();
                bring(l, vec![f]);
            }
            Command::Send(ending) => {
                let folder = store.folder().join(SENT);
                let to = folder.join(title_of(&here)).with_extension(ending);
                self.send(to, l, r, gpu)?;
            }
            Command::Joined(d) => desk::open_shared(&mut self.board, *d, &mut l.session, store, r)?,
        }
        Ok(())
    }

    fn send(
        &mut self,
        to: PathBuf,
        l: &mut Shared,
        r: &mut TileRenderer,
        gpu: Option<&Gpu>,
    ) -> anyhow::Result<()> {
        let gpu = gpu.context("there is no graphics card")?;
        let strokes = self.board.chosen_or_all(r);
        let shot = Shot::new(&strokes, None).context("there is nothing to be seen")?;
        // Those that were sent before are not needed any more.
        if let Some(folder) = to.parent() {
            std::fs::remove_dir_all(folder).ok();
        }
        painter(l).start(Job::Shot(Box::new(Take {
            strokes,
            shot,
            device: gpu.device.clone(),
            queue: gpu.queue.clone(),
            scale: self.board.scale,
            to: To::File(to.clone()),
        })));
        l.sends = Some(to);
        Ok(())
    }

    /// Which drawings there are, and pictures of those that have changed.
    pub fn list(&mut self, l: &mut Shared, gpu: Option<&Gpu>) {
        let (Some(Open::Drawings), Some(store)) = (l.open, &l.store) else {
            return;
        };
        let dark = self.board.settings.dark;
        l.gallery.shared = kept::paths(store.folder());
        let (all, now) = (store.all(), store.path.clone());
        let Some(gpu) = gpu else {
            l.gallery.set(all, now, dark);
            return;
        };
        let folder = store.folder().to_path_buf();
        let jobs = l.gallery.list(all, now, dark, &folder, gpu);
        jobs.into_iter().for_each(|j| painter(l).start(j));
    }

    fn show_pictures(&mut self, l: &mut Shared) {
        let Some(p) = &mut l.painter else { return };
        let done = p.receive();
        let small = std::mem::take(&mut p.small);
        let new = !small.is_empty() || done.is_err();
        small.into_iter().for_each(|p| l.gallery.put(p));
        if let Err(e) = done {
            (l.sends, l.note) = (None, Some(format!("No picture: {e:#}")));
        }
        if new {
            l.wake();
        }
    }

    /// Tells others what is new here, and hears what is new there.
    pub fn meet(&mut self, l: &mut Shared, r: &mut TileRenderer) {
        let Some(title) = l.store.as_ref().map(|s| title_of(&s.path)) else {
            return;
        };
        self.greet(l);
        let mut orders = VecDeque::from(std::mem::take(&mut l.orders));
        self.come_back(l, &mut orders);
        while let Some(mut o) = orders.pop_front() {
            if let Order::Contact(c) = o {
                if let contacts::Order::Remove(key, _) = &c {
                    if let Some(store) = &l.store {
                        kept::without(store.folder(), key);
                    }
                    with_kept(l, |k| k.remove(key));
                }
                let session = l.session.as_mut();
                let contacts = l.contacts.as_mut();
                o = match contacts.and_then(|a| a.obey(c, session, &mut self.board)) {
                    Some(Next::Share) => Order::Share,
                    Some(Next::Join(i)) => {
                        l.people.invited = Some(i);
                        Order::Join
                    }
                    Some(Next::End) => Order::End,
                    None => continue,
                };
            }
            if let Err(e) = self.order(o, &title, l, r) {
                l.people.note = Some(format!("That did not work: {e:#}"));
            }
        }
        crate::talking::answer(l);
        let asks = l.open == Some(Open::People);
        let mut ended = None;
        if let Some(c) = &mut l.contacts {
            if !asks {
                c.forget_question();
            }
            let kept = l.store.as_ref().and_then(|s| s.kept.as_ref());
            if let Some(s) = &mut l.session {
                s.show_code(asks);
            }
            for e in c.step(l.session.as_mut(), &title, kept) {
                match e {
                    contacts::Event::Called => {}
                    contacts::Event::Declined(name) => {
                        l.note = Some(format!("{name} does not come now."));
                        l.due.store(true, std::sync::atomic::Ordering::Relaxed);
                        l.waker.iter().for_each(|w| w());
                    }
                    contacts::Event::IsIt(who, id) => {
                        let folder = l.store.as_ref().map(Store::folder);
                        if folder.is_some_and(|f| kept::find_id(f, &id).is_none()) {
                            c.it_is_not(who, id);
                        }
                    }
                    contacts::Event::ItIsNot(who, id) => {
                        let from = |k: &&Kept| !k.host && k.id == id && k.with[0].key == who;
                        ended = kept.filter(from).map(Kept::names).or(ended);
                    }
                }
            }
        }
        if let Some(name) = ended {
            part(l, &mut self.board, true);
            l.people.note = Some(farewell(End::Over, Some(&name)));
            l.show(Open::People);
        }
        let mut events = Vec::new();
        if let Some(s) = &mut l.session {
            events = s.step(&title, self.board.time(), &mut self.board, r);
        }
        for e in events {
            let note = match e {
                Event::Came(name) => {
                    say(l, format!("{name} is here"));
                    continue;
                }
                Event::Back(r) => {
                    say(l, people::together(&r));
                    continue;
                }
                Event::Overruled(name, p) => {
                    if let Some(store) = &mut l.store {
                        people::overruled(&mut l.people, name, *p, store);
                        l.wake();
                    }
                    continue;
                }
                Event::Known(key, name, device) => {
                    if let Some(c) = &mut l.contacts {
                        c.introduced(key, &name, device);
                    }
                    continue;
                }
                Event::Left(key) => {
                    with_kept(l, |k| k.remove(&key));
                    continue;
                }
                Event::Met(key, name, device) => {
                    if let Some(c) = &mut l.contacts {
                        c.met(key, &name, device);
                    }
                    if let Some(Err(e)) = with_kept(l, |k| k.add(key, &name)) {
                        eprintln!("they do not come back by themselves: {e:#}");
                    }
                    continue;
                }
                Event::Opened(d) => {
                    l.commands.push(Command::Joined(d));
                    l.close();
                    continue;
                }
                Event::Over(why) => {
                    let host = self.host.clone().filter(|_| self.board.shared.is_some());
                    let words = farewell(why, host.as_deref());
                    part(l, &mut self.board, matches!(why, End::Over | End::Refused));
                    if self.board.shared.is_some() {
                        // It goes on by itself when they are there again.
                        say(l, words);
                        continue;
                    }
                    go_on(l, &mut self.board, r);
                    words
                }
                Event::Failed(e) => {
                    part(l, &mut self.board, false);
                    go_on(l, &mut self.board, r);
                    format!("That did not work: {e}")
                }
                Event::Mute(why) => {
                    l.note = Some(format!("You cannot be heard: {why}."));
                    l.wake();
                    continue;
                }
                Event::Hidden(why) => {
                    l.note = Some(format!("You cannot be seen: {why}."));
                    l.wake();
                    continue;
                }
                // The question is at the top of the screen anyway. The others are about agents, which nobody has here.
                Event::Asks | Event::Table(_) | Event::Handed(_) | Event::Keeps(_) => continue,
            };
            l.people.note = Some(note);
            l.show(Open::People);
        }
        let known = l.contacts.as_ref().map(Contacts::seen).unwrap_or_default();
        if known != l.people.contacts {
            l.people.contacts = known;
            l.wake();
        }
        let kept = l.store.as_ref().and_then(|s| s.kept.as_ref());
        let kept = kept.filter(|k| !k.with.is_empty());
        let kept = kept.map(|k| (k.names(), k.host));
        if kept != l.people.kept {
            l.people.kept = kept;
            l.wake();
        }
        let now = l.session.as_ref().map(Session::seen);
        if now != l.people.session {
            if let Some(s) = now.as_ref().filter(|s| !s.host) {
                self.host = s.inside.first().map(|p| p.1.clone()).or(self.host.take());
            }
            l.people.session = now;
            l.wake();
        }
    }

    /// A drawing that is shared for good goes on by itself.
    fn come_back(&self, l: &mut Shared, orders: &mut VecDeque<Order>) {
        let Some(store) = &mut l.store else { return };
        if let (Some(k), Some(c)) = (&mut store.kept, &mut l.contacts) {
            match k.comes_back(c, l.session.as_ref()) {
                Some(Back::Share) => orders.push_back(Order::Share),
                Some(Back::Go(i)) => {
                    l.people.invited = Some(i);
                    orders.push_back(Order::Join);
                }
                None => {}
            }
        }
        // The copy of a drawing to which somebody has called is open now.
        if l.commands.is_empty()
            && let Some(i) = l.goes_to.take()
            && store.kept.as_ref().is_some_and(|k| Some(k.id) == i.share)
        {
            l.people.invited = Some(i);
            orders.push_back(Order::Join);
        }
    }

    /// The contacts are there from the first picture on, once the window can be woken.
    fn greet(&self, l: &mut Shared) {
        let name = &l.people.name;
        if let Some(c) = &mut l.contacts {
            c.use_name(name);
        } else if let Some(folder) = &l.keeps {
            l.contacts = Some(Contacts::open(folder, name, self.reach, l.waking()));
        }
    }

    fn order(
        &mut self,
        o: Order,
        title: &str,
        l: &mut Shared,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let reach = self.reach;
        let name = match l.people.name.is_empty() {
            true => "Guest".to_string(),
            false => l.people.name.clone(),
        };
        let who = l.contacts.as_ref().and_then(Contacts::identity);
        match o {
            Order::Share => {
                if l.session.is_some() {
                    part(l, &mut self.board, false);
                }
                let store = l.store.as_mut().context("no folder")?;
                let id = desk::share(&mut self.board, who.is_some(), store, r)?;
                let number = self.board.number();
                l.session = Some(crate::with_devices(Session::host(
                    reach,
                    who,
                    id,
                    &name,
                    number,
                    l.waking(),
                )));
                l.people.note = None;
            }
            Order::Join => {
                let to = l.people.invited.take().context("there is no invitation")?;
                l.people.note = None;
                let store = l.store.as_mut().context("no folder")?;
                let copy = to.share.and_then(|id| kept::find_id(store.folder(), &id));
                if copy.as_ref().is_some_and(|c| c.0.host) {
                    l.people.note = Some(people::OWN.into());
                    return Ok(());
                }
                l.session = Some(crate::with_devices(match copy {
                    Some((_, path)) if path != store.path => {
                        l.commands.push(Command::Open(path));
                        l.goes_to = Some(to);
                        l.wake();
                        return Ok(());
                    }
                    Some(_) => {
                        desk::part(&mut self.board, &mut l.session, store, false);
                        desk::go_on(&mut self.board, store, r);
                        Session::come_back(reach, to, who, &name, &self.board, l.waking())
                    }
                    None => {
                        let me = self.settings.me;
                        ensure!(me != 0, "this device has no number yet");
                        desk::set_aside(&mut self.board, &mut l.session, store, r)?;
                        self.host = None;
                        Session::join(reach, to, who, &name, me, l.waking())
                    }
                }));
            }
            Order::End => {
                part(l, &mut self.board, true);
                go_on(l, &mut self.board, r);
                l.close();
            }
            Order::LetIn(guest, yes) => {
                if let Some(s) = &mut l.session {
                    s.let_in(guest, yes, title, &mut self.board, r);
                }
            }
            Order::Forget => l.people.invited = None,
            Order::KeepMine(yes) => {
                let store = l.store.as_mut().context("no folder")?;
                if let Some(words) = people::keep_mine(&mut l.people, yes, store) {
                    say(l, words);
                }
            }
            Order::Speak(on) => {
                if let Some(s) = &mut l.session {
                    s.speak(on);
                }
            }
            Order::Show(on) => {
                if let Some(s) = &mut l.session {
                    s.show(on);
                }
            }
            // Agents are not here.
            Order::AskTable | Order::HandOver(..) => {}
            Order::Expect => {
                if let Some(s) = &mut l.session {
                    s.expect();
                }
            }
            // Done before.
            Order::Contact(_) => {}
        }
        Ok(())
    }
}
