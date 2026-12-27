//! One person lets a program think along, and everybody in the session can use it. What it is about is not known here:
//! there is a state for everybody, there are wishes to whoever has it, and answers to one person. All of it goes through
//! the host. Versions that do not know this never hear of it, because an unknown message ends the line.

use super::*;

const STATE: u8 = 1;
const WISH: u8 = 2;
const ANSWER: u8 = 3;
/// A state has a few small drawings in it. More than that is no state, and the others are only words.
const LARGEST: usize = 4 << 20;
const WORDS: usize = 16 << 10;
/// More wishes that nobody has looked at are not kept.
const WAITING: usize = 32;

/// Something that somebody else wants.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub number: u64,
    pub name: String,
    pub what: Vec<u8>,
}

/// Whoever lets a program think along for all, if that is somebody else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thinker<'a> {
    pub number: u64,
    pub name: &'a str,
    pub state: &'a [u8],
}

#[derive(Default)]
pub(super) struct Thinking {
    /// What everybody shall know of the one here.
    own: Option<Vec<u8>>,
    /// Who has it, as the host says, and what they tell.
    there: Option<(u64, String, Vec<u8>)>,
    /// The guest at whom it is, for the host.
    at: Option<Guest>,
    pub(super) told: HashMap<Guest, Vec<u8>>,
    wishes: Vec<Wish>,
    answers: Vec<Vec<u8>>,
}

fn signed(number: u64, name: &str, what: &[u8]) -> Vec<u8> {
    let mut m = number.to_le_bytes().to_vec();
    list(&mut m, name.as_bytes());
    m.extend(what);
    m
}

fn read(m: &[u8]) -> anyhow::Result<(u64, String, &[u8])> {
    let mut r = Reader(m);
    let number = u64::from_le_bytes(r.array()?);
    let name = clean_name(&r.text(24)?);
    Ok((number, name, r.0))
}

fn message(what: u8, m: &[u8]) -> Vec<u8> {
    [&[what], m].concat()
}

impl Session {
    /// Everybody in it can hear of such a thing at all. If the host cannot, nobody does. While the line is cut that is
    /// not known, and nothing has to end because of that.
    pub fn can_think_together(&self) -> bool {
        self.host || self.peers.first().is_none_or(|p| p.thinks)
    }

    /// What everybody shall know of the one who thinks along here. None: nobody does.
    pub fn think_for_all(&mut self, state: Option<Vec<u8>>) {
        if self.thinking.own != state {
            self.thinking.own = state;
            self.tell_thinking();
        }
    }

    /// Somebody else has it. Then nobody thinks along here, or it has to stop: the host has decided.
    pub fn thinker(&self) -> Option<Thinker<'_>> {
        let (number, name, state) = self.thinking.there.as_ref()?;
        Some(Thinker {
            number: *number,
            name,
            state,
        })
    }

    /// Asks whoever has it for something.
    pub fn wish(&self, what: &[u8]) {
        let Some((number, ..)) = &self.thinking.there else {
            return;
        };
        if self.is_ready() && what.len() <= WORDS {
            let m = message(WISH, &signed(self.number, &self.name, what));
            self.to_person(*number, m);
        }
    }

    /// What others want from the one here.
    pub fn wishes(&mut self) -> Vec<Wish> {
        std::mem::take(&mut self.thinking.wishes)
    }

    /// To somebody who has wished for something.
    pub fn answer_wish(&self, number: u64, what: &[u8]) {
        let mut m = vec![ANSWER];
        m.extend(number.to_le_bytes());
        m.extend(what);
        self.to_person(number, m);
    }

    pub fn answers(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.thinking.answers)
    }

    /// A guest only has the host for that.
    fn to_person(&self, number: u64, m: Vec<u8>) {
        let there = |p: &&Peer| p.inside && p.thinks && (!self.host || p.number == number);
        if let Some(p) = self.peers.iter().find(there) {
            self.link.send(&[p.guest], Kind::Mind, m);
        }
    }

    pub(super) fn hear_thinking(&mut self, guest: Guest, m: &[u8]) -> anyhow::Result<()> {
        anyhow::ensure!(m.len() <= LARGEST, "too much about one who thinks along");
        let (what, m) = m.split_first().context("an empty message")?;
        match *what {
            STATE => {
                if let Some(p) = self.peers.iter_mut().find(|p| p.guest == guest) {
                    p.thought = m.to_vec();
                }
            }
            WISH => {
                let (mut number, mut name, what) = read(m)?;
                anyhow::ensure!(what.len() <= WORDS, "a wish is too long");
                if self.host {
                    // Nobody speaks for somebody else.
                    let from = self.peers.iter().find(|p| p.guest == guest);
                    let from = from.context("nobody")?;
                    (number, name) = (from.number, from.name.clone());
                }
                let what = what.to_vec();
                if self.thinking.own.is_some() {
                    if self.thinking.wishes.len() < WAITING {
                        self.thinking.wishes.push(Wish { number, name, what });
                    }
                } else if let Some(at) = self.thinking.at.filter(|g| self.host && *g != guest) {
                    let m = message(WISH, &signed(number, &name, &what));
                    self.link.send(&[at], Kind::Mind, m);
                }
            }
            ANSWER => {
                let from_there = !self.host || self.thinking.at == Some(guest);
                anyhow::ensure!(from_there, "an answer of somebody who does not think along");
                let mut r = Reader(m);
                let number = u64::from_le_bytes(r.array()?);
                if number == self.number {
                    if self.thinking.answers.len() < WAITING {
                        self.thinking.answers.push(r.0.to_vec());
                    }
                } else if self.host {
                    self.to_person(number, message(ANSWER, m));
                }
            }
            _ => anyhow::bail!("an unknown word about one who thinks along"),
        }
        Ok(())
    }

    /// Finds out who has it. There is only one: the host's own counts, or else the first one they heard of.
    pub(super) fn think_together(&mut self) {
        let own = self.host && self.thinking.own.is_some();
        let has = |p: &&Peer| p.inside && !p.thought.is_empty() && !own;
        let all = || self.peers.iter().filter(has);
        let at = all().find(|p| Some(p.guest) == self.thinking.at);
        let at = at.or_else(|| all().next());
        self.thinking.at = at.map(|p| p.guest);
        let there = at.and_then(|p| match self.host {
            // They may say anything about who they are, and the host knows better.
            true => Some((p.number, p.name.clone(), read(&p.thought).ok()?.2)),
            false => read(&p.thought).ok(),
        });
        let same = match (&there, &self.thinking.there) {
            (Some(a), Some(b)) => a.0 == b.0 && a.1 == b.1 && *a.2 == b.2,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.thinking.there = there.map(|(n, name, s)| (n, name, s.to_vec()));
        }
        self.tell_thinking();
    }

    fn tell_thinking(&mut self) {
        if !self.is_ready() {
            return;
        }
        let own = self.thinking.own.as_ref();
        let own = own.map(|s| signed(self.number, &self.name, s));
        let theirs = self.thinking.there.as_ref().filter(|_| self.host);
        let theirs = theirs.map(|(number, name, s)| signed(*number, name, s));
        for p in self.peers.iter().filter(|p| p.inside && p.thinks) {
            // Whoever has it does not hear of it from somebody else.
            let theirs = theirs
                .as_ref()
                .filter(|_| self.thinking.at != Some(p.guest));
            let m = own.as_ref().or(theirs).cloned().unwrap_or_default();
            let told = self.thinking.told.entry(p.guest).or_default();
            if *told != m {
                self.link.send(&[p.guest], Kind::Mind, message(STATE, &m));
                *told = m;
            }
        }
    }
}
