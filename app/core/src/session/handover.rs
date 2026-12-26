//! Somebody wants to run the agents, and whoever has the table says yes or no. Both can be guests, then it goes through
//! the host.

use super::*;

const ASKS: u8 = 1;
const ANSWERS: u8 = 2;

/// About handing over the table, for the one here.
#[derive(Default)]
pub(super) struct Handover {
    /// Whose table was asked for.
    wants: Option<u64>,
    /// The table that has come, until the old one is closed.
    handed: Option<Vec<u8>>,
    /// Who wants to have the table that is here.
    asked: Vec<(u64, String)>,
}

fn asks(number: u64, name: &str) -> Vec<u8> {
    let mut m = vec![ASKS];
    m.extend(number.to_le_bytes());
    list(&mut m, name.as_bytes());
    m
}

impl Session {
    pub(super) fn wants_table(&self) -> bool {
        self.over.wants.is_some()
    }

    pub(super) fn table_asked(&self) -> Vec<(u64, String)> {
        self.over.asked.clone()
    }

    /// The one here wants to run the agents.
    pub fn ask_for_table(&mut self, b: &Board) {
        let (Some(whose), Some(at), true) = (b.table_of(), self.table_at, self.is_ready()) else {
            return;
        };
        if self.over.wants.is_none() && b.calls {
            self.over.wants = Some(whose);
            let m = asks(self.number, &self.name);
            self.link.send(&[at], Kind::Over, m);
        }
    }

    /// The answer to somebody who wants the table, with all that they need for it if that is a yes.
    pub fn answer_table(&mut self, number: u64, table: Option<Vec<u8>>) {
        let known = self.over.asked.iter().any(|a| a.0 == number);
        match table {
            // Nobody else can have it any more.
            Some(_) => self.over.asked.clear(),
            None => self.over.asked.retain(|a| a.0 != number),
        }
        if !known {
            return;
        }
        let mut m = vec![ANSWERS];
        m.extend(number.to_le_bytes());
        m.extend(table.unwrap_or_default());
        self.pass_on(number, m);
    }

    /// Somebody who does not keep to the rules: gives away a table that is not theirs.
    #[cfg(any(test, feature = "trial"))]
    pub fn answer_as_if(&self, number: u64) {
        let mut m = vec![ANSWERS];
        m.extend(number.to_le_bytes());
        m.extend([1, 2, 3]);
        self.pass_on(number, m);
    }

    /// Sends an answer to somebody. A guest only has the host for that.
    fn pass_on(&self, number: u64, m: Vec<u8>) {
        let there = |p: &&Peer| p.inside && (!self.host || p.number == number);
        if let Some(p) = self.peers.iter().find(there) {
            self.link.send(&[p.guest], Kind::Over, m);
        }
    }

    pub(super) fn hear_over(
        &mut self,
        guest: Guest,
        m: Vec<u8>,
        b: &Board,
        events: &mut Vec<Event>,
    ) -> anyhow::Result<()> {
        let mut r = Reader(&m);
        let [what] = r.array()?;
        let number = u64::from_le_bytes(r.array()?);
        match what {
            ASKS => {
                let mut who = (number, clean_name(&r.text(24)?));
                if self.host {
                    // Nobody speaks for somebody else.
                    let from = self.peers.iter().find(|p| p.guest == guest);
                    let from = from.context("nobody")?;
                    who = (from.number, from.name.clone());
                }
                if b.table.is_some() {
                    if !self.over.asked.iter().any(|a| a.0 == who.0) {
                        self.over.asked.push(who);
                        events.push(Event::Asks);
                    }
                } else if let Some(at) = self.table_at.filter(|g| self.host && *g != guest) {
                    self.link.send(&[at], Kind::Over, asks(who.0, &who.1));
                }
            }
            ANSWERS => {
                let from_there = !self.host || self.table_at == Some(guest);
                anyhow::ensure!(from_there, "an answer of somebody who has no table");
                if number != self.number {
                    if self.host {
                        self.pass_on(number, m);
                    }
                } else if self.over.wants.is_some() {
                    if r.0.is_empty() {
                        self.over.wants = None;
                        events.push(Event::Keeps(b.table_from().unwrap_or("Somebody").into()));
                    } else {
                        self.over.handed = Some(r.0.to_vec());
                    }
                }
            }
            _ => anyhow::bail!("an unknown word about the table"),
        }
        Ok(())
    }

    /// Opens the table here as soon as it is closed where it was. Forgets what does not count any more.
    pub(super) fn take_over(&mut self, b: &mut Board, events: &mut Vec<Event>) {
        if b.table.is_none() {
            self.over.asked.clear();
        } else if !self.over.asked.is_empty() {
            let there: HashSet<u64> = b.seated().map(|s| s.1).collect();
            self.over.asked.retain(|a| there.contains(&a.0));
        }
        if self.over.wants.is_none() || b.table_of() == self.over.wants {
            return;
        }
        self.over.wants = None;
        let Some(m) = self.over.handed.take() else {
            return;
        };
        // Somebody else was faster.
        if b.any_table() {
            return;
        }
        match b.open_handed(&m) {
            Ok(all) => events.push(Event::Handed(all)),
            Err(e) => eprintln!("a table that was handed over: {e:#}"),
        }
    }
}
