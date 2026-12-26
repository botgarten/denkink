//! Drawings that are shared for good. Each of the copies remembers whose drawing it is and what everybody has seen of
//! it, so they become the same again whenever two of them meet, whatever was drawn in the meantime.
//!
//! That is in three files in the folder `Shared`, named after the drawing's id. The file of the drawing itself stays as
//! it is, and every app can read it.
//!
//!   about:  where the file is, whose drawing it is and with whom
//!   state:  all that is known of it, as in the first messages to somebody new, see `merge`
//!   seal:   the checksum of the drawing's file, and how late it was
//!
//! They are written after the drawing. So whatever happens in between, they know less than the drawing, and never of
//! something that is not in it. If the seal does not fit, somebody has put another file there, like an old copy. Then
//! nothing counts as deleted only because it is missing.

use crate::contacts::Contacts;
use crate::file;
use crate::link::Invitation;
use crate::merge::{Parcel, Reader, list, put};
use crate::presence::Key;
use crate::session::Session;
use anyhow::{Context as _, ensure};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Of a drawing, the same for everybody.
pub type ShareId = [u8; 16];

const FOLDER: &str = "Shared";
const MAGIC: &[u8] = b"DENKINK SHARED";
const VERSION: u8 = 1;
/// Before one tries again to share what could not be shared.
const PAUSE: Duration = Duration::from_secs(30);

/// Somebody who has a copy, by their identity.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub key: Key,
    pub name: String,
}

pub struct Kept {
    folder: PathBuf,
    pub id: ShareId,
    /// It is from here. Otherwise it is from the only member there is.
    pub host: bool,
    /// As whom one is in it.
    pub number: u64,
    path: PathBuf,
    pub with: Vec<Member>,
    /// The invitation, or nothing for the own drawing, and when.
    tried: Option<(Option<Invitation>, Instant)>,
}

/// How a drawing goes on that was shared before.
#[derive(Debug, PartialEq)]
pub enum Back {
    Share,
    Go(Invitation),
}

/// What everybody has seen, on its way into a file.
pub struct State {
    pub parcels: Vec<Parcel>,
    pub time: u32,
    pub sure: Option<u32>,
}

/// The same from the file.
pub struct Known {
    pub messages: Vec<Vec<u8>>,
    pub time: u32,
    pub sure: Option<u32>,
    /// The drawing is as it was saved here last.
    pub sealed: bool,
}

/// Where that goes when a drawing is saved.
#[derive(Clone)]
pub struct Beside(PathBuf);

impl Beside {
    /// The drawing is saved, and these are the bytes of its file.
    pub fn save(&self, drawing: &[u8], state: Option<State>, time: u32) -> anyhow::Result<()> {
        // It could have been forgotten a moment ago.
        if !self.0.with_extension("about").exists() {
            return Ok(());
        }
        let old = read_seal(&self.0).unwrap_or_default();
        let (mut time, mut sure) = (time.max(old.1), old.2);
        if let Some(s) = state {
            (time, sure) = (time.max(s.time), s.sure);
            let mut b = [MAGIC, &[VERSION]].concat();
            put(&mut b, s.parcels.len() as u64);
            for p in s.parcels {
                list(&mut b, &p.encode());
            }
            file::write(&self.0.with_extension("state"), &b)?;
        }
        let mut b = blake3::hash(drawing).as_bytes().to_vec();
        b.extend(time.to_le_bytes());
        b.extend(sure.unwrap_or(u32::MAX).to_le_bytes());
        file::write(&self.0.with_extension("seal"), &b)
    }
}

fn read_seal(at: &Path) -> anyhow::Result<([u8; 32], u32, Option<u32>)> {
    let b = std::fs::read(at.with_extension("seal"))?;
    let mut r = Reader(&b);
    let hash = r.array()?;
    let [time, sure] = [
        u32::from_le_bytes(r.array()?),
        u32::from_le_bytes(r.array()?),
    ];
    Ok((hash, time, Some(sure).filter(|s| *s != u32::MAX)))
}

impl Kept {
    /// This drawing is shared from here on, by whoever is here.
    pub fn host(folder: &Path, path: &Path, number: u64) -> anyhow::Result<Self> {
        let mut id = [0; 16];
        id.copy_from_slice(&iroh::SecretKey::generate().to_bytes()[..16]);
        Self::new(folder, path, id, true, number, Vec::new())
    }

    /// This is a copy of somebody's drawing.
    pub fn guest(
        folder: &Path,
        path: &Path,
        id: ShareId,
        number: u64,
        host: Member,
    ) -> anyhow::Result<Self> {
        Self::new(folder, path, id, false, number, vec![host])
    }

    fn new(
        folder: &Path,
        path: &Path,
        id: ShareId,
        host: bool,
        number: u64,
        with: Vec<Member>,
    ) -> anyhow::Result<Self> {
        let k = Self {
            folder: folder.into(),
            id,
            host,
            number,
            path: path.into(),
            with,
            tried: None,
        };
        k.write()?;
        Ok(k)
    }

    fn at(&self) -> PathBuf {
        place(&self.folder, &self.id)
    }

    pub fn beside(&self) -> Beside {
        Beside(self.at())
    }

    fn write(&self) -> anyhow::Result<()> {
        let mut b = [MAGIC, &[VERSION, u8::from(self.host)]].concat();
        b.extend(self.number.to_le_bytes());
        // The folder of the app may be somewhere else one day.
        let own = self.path.parent() == Some(&self.folder);
        let name = self.path.file_name().filter(|_| own).map(Path::new);
        let path = name.unwrap_or(&self.path).to_string_lossy();
        list(&mut b, path.as_bytes());
        put(&mut b, self.with.len() as u64);
        for m in &self.with {
            b.extend(m.key);
            list(&mut b, m.name.as_bytes());
        }
        file::write(&self.at().with_extension("about"), &b)
    }

    fn read(folder: &Path, id: ShareId) -> anyhow::Result<Self> {
        let b = std::fs::read(place(folder, &id).with_extension("about"))?;
        let mut r = Reader(&b);
        ensure!(r.bytes(MAGIC.len())? == MAGIC, "this is something else");
        let [version, host] = r.array()?;
        ensure!(version == VERSION, "a newer Denkink has written it");
        let number = u64::from_le_bytes(r.array()?);
        // An absolute one takes the place of the folder.
        let path = folder.join(std::str::from_utf8(r.list()?)?);
        let mut with = Vec::new();
        for _ in 0..r.whole()? {
            let key = r.array()?;
            let name = r.text(24)?;
            with.push(Member { key, name });
        }
        Ok(Self {
            folder: folder.into(),
            id,
            host: host != 0,
            number,
            path,
            with,
            tried: None,
        })
    }

    /// What everybody had seen when it was saved last. `drawing`: the bytes of its file now.
    pub fn known(&self, drawing: &[u8]) -> anyhow::Result<Known> {
        let b = std::fs::read(self.at().with_extension("state"))?;
        let mut r = Reader(&b);
        ensure!(r.bytes(MAGIC.len())? == MAGIC, "this is something else");
        ensure!(r.array()? == [VERSION], "a newer Denkink has written it");
        let mut messages = Vec::new();
        for _ in 0..r.whole()? {
            messages.push(r.list()?.to_vec());
        }
        let (hash, time, sure) = read_seal(&self.at()).unwrap_or_default();
        let sealed = &hash == blake3::hash(drawing).as_bytes();
        Ok(Known {
            messages,
            time,
            sure,
            sealed,
        })
    }

    /// Somebody has a copy from now on, or has another name.
    pub fn add(&mut self, key: Key, name: &str) -> anyhow::Result<()> {
        let name = name.to_string();
        match self.with.iter_mut().find(|m| m.key == key) {
            Some(m) if m.name == name => return Ok(()),
            Some(m) => m.name = name,
            None if self.host => self.with.push(Member { key, name }),
            None => return Ok(()),
        }
        self.write()
    }

    /// Somebody may be called differently by now.
    fn use_names(&mut self, c: &Contacts) {
        let mut new = false;
        for m in &mut self.with {
            if let Some(name) = c.name_of(&m.key).filter(|n| *n != m.name) {
                m.name = name.into();
                new = true;
            }
        }
        if new && let Err(e) = self.write() {
            eprintln!("the new name is not kept: {e:#}");
        }
    }

    /// They do not come back by themselves any more.
    pub fn remove(&mut self, key: &Key) -> anyhow::Result<()> {
        if !self.host || self.with.iter().all(|m| m.key != *key) {
            return Ok(());
        }
        self.with.retain(|m| m.key != *key);
        self.write()
    }

    /// The drawing has another file now.
    pub fn follow(&mut self, path: &Path) -> anyhow::Result<()> {
        self.path = path.into();
        self.write()
    }

    /// From here on this is a drawing like any other.
    pub fn forget(self) {
        // Without this one, the others count for nothing.
        for end in ["about", "state", "seal"] {
            std::fs::remove_file(self.at().with_extension(end)).ok();
        }
    }

    /// Whoever could not do it does not try the same again at once.
    fn may_try(&mut self, to: Option<&Invitation>) -> bool {
        let old = self.tried.as_ref().filter(|t| t.0.as_ref() == to);
        let may = old.is_none_or(|t| t.1.elapsed() > PAUSE);
        if may {
            self.tried = Some((to.cloned(), Instant::now()));
        }
        may
    }

    /// To be asked often as long as the drawing is open: whether others can come, or one can go to them.
    pub fn comes_back(&mut self, c: &mut Contacts, s: Option<&Session>) -> Option<Back> {
        self.use_names(c);
        if self.host {
            let ready = s.is_none() && c.identity().is_some() && !self.with.is_empty();
            return (ready && self.may_try(None)).then_some(Back::Share);
        }
        let host = self.with.first()?.key;
        let Some(to) = c.open_at(&host, &self.id) else {
            // Also while one still looks for them where they were.
            let ours = |s: &Session| s.invitation().is_some_and(|i| i.share == Some(self.id));
            if s.is_none_or(|s| ours(s) && !s.is_ready()) {
                c.is_it(host, self.id);
            }
            return None;
        };
        // The one before does not count any more once they have opened it again.
        let there = s.is_some_and(|s| {
            let elsewhere = |i: &Invitation| i == &to || i.share != to.share;
            s.is_ready() || s.invitation().is_some_and(elsewhere)
        });
        (!there && self.may_try(Some(&to))).then_some(Back::Go(to))
    }

    /// With whom, in words.
    pub fn names(&self) -> String {
        let all: Vec<&str> = self.with.iter().map(|m| &m.name[..]).collect();
        match &all[..] {
            [] => "nobody yet".into(),
            [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            [one, ..] => (*one).into(),
        }
    }
}

fn place(folder: &Path, id: &ShareId) -> PathBuf {
    let name = data_encoding::HEXLOWER.encode(id);
    folder.join(FOLDER).join(name)
}

fn all(folder: &Path) -> impl Iterator<Item = Kept> {
    let files = std::fs::read_dir(folder.join(FOLDER)).into_iter().flatten();
    files.filter_map(move |f| {
        let path = f.ok()?.path();
        path.extension().filter(|e| *e == "about")?;
        let id = data_encoding::HEXLOWER.decode(path.file_stem()?.as_encoded_bytes());
        Kept::read(folder, id.ok()?.try_into().ok()?).ok()
    })
}

/// If the drawing in this file is shared for good.
pub fn find(folder: &Path, path: &Path) -> Option<Kept> {
    all(folder).find(|k| k.path == path)
}

/// The copy of this drawing that is here, and its file.
pub fn find_id(folder: &Path, id: &ShareId) -> Option<(Kept, PathBuf)> {
    let k = Kept::read(folder, *id).ok()?;
    let path = k.path.clone();
    path.exists().then_some((k, path))
}

/// Somebody is no contact any more, and comes back to none of the drawings here by themselves.
pub fn without(folder: &Path, who: &Key) {
    for mut k in all(folder) {
        if let Err(e) = k.remove(who) {
            eprintln!("they are still in a drawing: {e:#}");
        }
    }
}

/// The files of all that are.
pub fn paths(folder: &Path) -> HashSet<PathBuf> {
    all(folder).map(|k| k.path).collect()
}

/// The file has got another name, or none any more.
pub fn moved(folder: &Path, from: &Path, to: Option<&Path>) -> anyhow::Result<()> {
    let Some(mut k) = find(folder, from) else {
        return Ok(());
    };
    match to {
        Some(to) => k.follow(to).context("it is not known as shared any more"),
        None => {
            k.forget();
            Ok(())
        }
    }
}
