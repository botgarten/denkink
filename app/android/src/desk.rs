//! What is done with drawings as a whole: opening, bringing and sending them, their small pictures, and sharing one with
//! others. `canvas` calls it between two pictures.

use crate::canvas::Canvas;
use crate::{Open, Shared};
use anyhow::{Context as _, bail, ensure};
use backend_capsule::{Shot, TileRenderer};
use denkink_core::board::{Act, Board};
use denkink_core::contacts::{self, Contacts, Next};
use denkink_core::library::Spot;
use denkink_core::people::{self, Order, farewell};
use denkink_core::picture::{Gpu, Job, Painter, Take, To};
use denkink_core::session::{Drawing, Event, Session};
use denkink_core::store::{EXTENSION, title_of};
use denkink_core::{desk, file, photo};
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

pub fn end_session(l: &mut Shared, b: &mut Board) {
    let Some(mut s) = l.session.take() else {
        return;
    };
    s.leave(b);
    b.unshare();
    // To say goodbye takes a moment.
    std::thread::spawn(move || drop(s));
}

fn painter(l: &mut Shared) -> &mut Painter {
    if l.painter.is_none() {
        l.painter = Some(Painter::new(l.waking()));
    }
    l.painter.as_mut().expect("made above")
}

impl Canvas {
    pub fn obey(&mut self, l: &mut Shared, r: &mut TileRenderer, gpu: Option<&Gpu>) {
        for a in std::mem::take(&mut *l.arrived.clone().lock().expect("files")) {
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
        for c in std::mem::take(&mut l.commands) {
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
            end_session(l, &mut self.board);
            self.board.land(r);
        }
        let changed = self.board.changes != self.told;
        let store = l.store.as_mut().context("no folder")?;
        // The page with all drawings shows this one as it is now. And a save on its way must not bring back a file that
        // is deleted.
        store.settle();
        if store.has_changes() || changed {
            store.save_now(&self.board.picture(r))?;
        }
        match c {
            Command::New => desk::start_new(&mut self.board, store, r),
            Command::Open(path) if path == here => {}
            Command::Open(path) => desk::change_to(&mut self.board, path, store, r)?,
            Command::Visit(path, name, spot) => {
                if path != here {
                    desk::change_to(&mut self.board, path, store, r)?;
                }
                let before = self.board.changes;
                self.board.visit(&name, &spot, r)?;
                // A layer that was hidden is shown now.
                if self.board.changes != before {
                    store.note_change();
                }
            }
            Command::List => {}
            Command::Rename(path, name) => store.rename(&path, &name)?,
            Command::Delete(path) => {
                std::fs::remove_file(&path)?;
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
    fn list(&mut self, l: &mut Shared, gpu: Option<&Gpu>) {
        let (Some(Open::Drawings), Some(store)) = (l.open, &l.store) else {
            return;
        };
        let dark = self.board.settings.dark;
        let missing = l.gallery.set(store.all(), store.path.clone(), dark);
        let Some(gpu) = gpu else { return };
        for path in missing {
            painter(l).start(Job::Look(path, dark, gpu.clone()));
        }
    }

    fn show_pictures(&mut self, l: &mut Shared) {
        let Some(p) = &mut l.painter else { return };
        let done = p.receive();
        let small = std::mem::take(&mut p.small);
        let new = !small.is_empty() || done.is_err();
        for (path, dark, px) in small {
            l.gallery.put(&path, dark, px);
        }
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
        while let Some(mut o) = orders.pop_front() {
            if let Order::Contact(c) = o {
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
        let asks = l.open == Some(Open::People);
        if let Some(c) = &mut l.contacts {
            if !asks {
                c.forget_question();
            }
            for e in c.step(l.session.as_mut(), &title) {
                if let contacts::Event::Declined(name) = e {
                    l.note = Some(format!("{name} does not come now."));
                }
            }
        }
        let mut events = Vec::new();
        if let Some(s) = &mut l.session {
            events = s.step(&title, self.board.time(), &mut self.board, r);
        }
        for e in events {
            let note = match e {
                Event::Came(name) => {
                    l.people.said = Some((Instant::now(), format!("{name} is here")));
                    let wake = l.waking();
                    std::thread::spawn(move || {
                        std::thread::sleep(people::SAID + Duration::from_millis(20));
                        wake();
                    });
                    l.wake();
                    continue;
                }
                Event::Met(key, name, device) => {
                    if let Some(c) = &mut l.contacts {
                        c.met(key, &name, device);
                    }
                    continue;
                }
                Event::Opened(d) => {
                    l.commands.push(Command::Joined(d));
                    l.close();
                    continue;
                }
                Event::Over(why) => {
                    let host = self.host.as_deref().filter(|_| self.board.shared.is_some());
                    let note = farewell(why, host);
                    end_session(l, &mut self.board);
                    note
                }
                Event::Failed(e) => {
                    end_session(l, &mut self.board);
                    format!("That did not work: {e}")
                }
                // The question is at the top of the screen anyway. The others are about agents and voices, which
                // nobody has here.
                Event::Asks
                | Event::Table(_)
                | Event::Handed(_)
                | Event::Keeps(_)
                | Event::Mute(_)
                | Event::Hidden(_) => continue,
            };
            l.people.note = Some(note);
            l.show(Open::People);
        }
        let known = l.contacts.as_ref().map(Contacts::seen).unwrap_or_default();
        if known != l.people.contacts {
            l.people.contacts = known;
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
                end_session(l, &mut self.board);
                self.board.share(r)?;
                l.session = Some(Session::host(
                    reach,
                    who,
                    &name,
                    self.board.number(),
                    l.waking(),
                ));
                l.people.note = None;
            }
            Order::Join => {
                let to = l.people.invited.take().context("there is no invitation")?;
                end_session(l, &mut self.board);
                self.host = None;
                let me = self.settings.me;
                ensure!(me != 0, "this device has no number yet");
                l.session = Some(Session::join(reach, to, who, &name, me, l.waking()));
                l.people.note = None;
            }
            Order::End => {
                end_session(l, &mut self.board);
                l.close();
            }
            Order::LetIn(guest, yes) => {
                if let Some(s) = &mut l.session {
                    s.let_in(guest, yes, title, &mut self.board, r);
                }
            }
            Order::Forget => l.people.invited = None,
            // Agents, the microphone and the camera are not here.
            Order::AskTable | Order::HandOver(..) | Order::Speak(_) | Order::Show(_) => {}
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
