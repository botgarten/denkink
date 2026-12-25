//! The table goes to somebody else, who runs its agents from then on. Nothing can move from one computer to another but
//! words, so each agent starts anew there: with its name, what it is for, what it goes on doing and what it has heard.

use super::clock::Job;
use super::*;
use crate::merge::{Reader, list, put, put_place};
use anyhow::ensure;

/// So many texts that one has heard are told, the newest first.
const HEARD: u64 = 300;
const JOBS: u64 = 10;

/// An agent as the crew knows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Colleague {
    pub name: String,
    pub does: String,
    pub thorough: bool,
    pub paused: bool,
    /// It is in the middle of something.
    pub busy: bool,
}

/// An agent that comes with the table, and what the board remembers of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Handed {
    pub who: Colleague,
    task: String,
    /// What, every so many seconds, the first time in so many, and how often.
    jobs: Vec<(String, Option<f64>, f64, Option<usize>)>,
    heard: Vec<Id>,
    /// So many seconds from one look to the next, if the person has set that.
    apart: Option<f64>,
}

impl Board {
    /// Everything that somebody else needs to go on, and the table here is closed. None: there is none.
    pub fn hand_over(&mut self, crew: &[Colleague]) -> Option<Vec<u8>> {
        let t = self.table.as_ref()?;
        let mut out = Vec::new();
        put_place(&mut out, &t.place);
        for v in t.area.iter().chain([&t.pt, &t.first]) {
            out.extend(v.to_le_bytes());
        }
        list(&mut out, t.topic.as_bytes());
        // Only those that Denkink has started. Others belong to a program on this computer.
        let all: Vec<_> = (crew.iter())
            .filter_map(|c| Some((c, t.seats.get(&c.name)?)))
            .collect();
        put(&mut out, all.len() as u64);
        for (c, s) in &all {
            list(&mut out, c.name.as_bytes());
            list(&mut out, c.does.as_bytes());
            out.extend([u8::from(c.thorough), u8::from(c.paused)]);
            list(&mut out, s.watch.task().as_bytes());
            put(&mut out, s.jobs.len() as u64);
            for j in &s.jobs {
                let (task, every, next, left) = j.told(self.now);
                list(&mut out, task.as_bytes());
                out.extend(every.unwrap_or(0.0).to_le_bytes());
                out.extend(next.to_le_bytes());
                put(&mut out, left.map_or(0, |n| n as u64));
            }
            // What it is working on right now is asked again there.
            let is_done = |g: &Id| {
                let said = self.typed.get(g).map(|t| &t.text);
                said == s.heard.get(g) && !(c.busy && said == Some(&s.asked_for))
            };
            let mut heard: Vec<Id> = s.heard.keys().copied().filter(is_done).collect();
            heard.sort_by_key(|g| std::cmp::Reverse(g.n));
            heard.truncate(HEARD as usize);
            put(&mut out, heard.len() as u64);
            heard.iter().for_each(|g| self.put_id(&mut out, *g));
        }
        for (_, s) in all {
            out.extend(s.watch.apart.unwrap_or(0.0).to_le_bytes());
        }
        self.close_table();
        Some(out)
    }

    /// Opens the table that somebody has handed over. Its agents still have to come, see `take_place`.
    pub fn open_handed(&mut self, m: &[u8]) -> anyhow::Result<Vec<Handed>> {
        let mut r = Reader(m);
        let place = r.place()?;
        let mut v = [0.0; 6];
        for v in &mut v {
            *v = r.f64()?;
        }
        let [x, y, right, bottom, pt, first] = v;
        let good = x < right && y < bottom && pt > 0.0 && first > 0.0;
        ensure!(good, "a table without a size");
        let topic = r.text(4000)?;
        let mut all = Vec::new();
        for _ in 0..r.whole()?.min(20) {
            let (name, does) = (r.text(24)?, r.text(1000)?);
            let [thorough, paused] = r.array()?.map(|b| b != 0);
            ensure!(crate::agents::check_name(&name).is_ok(), "a bad name");
            let task = r.text(600)?;
            let mut jobs = Vec::new();
            for _ in 0..r.whole()?.min(JOBS) {
                let (task, every, next) = (r.text(600)?, r.f64()?, r.f64()?);
                let left = Some(r.whole()?).filter(|n| *n > 0);
                let left = left.map(|n| n.min(100_000) as usize);
                jobs.push((task, (every > 0.0).then_some(every), next, left));
            }
            let mut heard = Vec::new();
            for _ in 0..r.whole()?.min(HEARD) {
                heard.push(self.read_id(&mut r)?);
            }
            let who = Colleague {
                name,
                does,
                thorough,
                paused,
                busy: false,
            };
            all.push(Handed {
                who,
                task,
                jobs,
                heard,
                apart: None,
            });
        }
        for h in &mut all {
            let apart = r.f64()?;
            h.apart = (apart > 0.0).then_some(apart.max(clock::SHORTEST));
        }
        self.visit = None;
        self.table = Some(Table {
            place,
            area: [x, y, right, bottom],
            pt,
            first,
            topic,
            ..Table::empty()
        });
        Ok(all)
    }

    /// One that has just sat down goes on where the one with its name has ended.
    pub fn take_place(&mut self, h: &Handed) {
        let texts = |g: &Id| Some((*g, self.typed.get(g)?.text.clone()));
        let heard: Vec<(Id, String)> = h.heard.iter().filter_map(texts).collect();
        let (now, round) = (self.now, self.people_acted());
        let t = self.table.as_mut();
        let Some(s) = t.and_then(|t| t.seats.get_mut(&h.who.name)) else {
            return;
        };
        s.heard.extend(heard);
        s.watch.begin(&h.task, now);
        s.watch.apart = h.apart;
        let jobs = h.jobs.iter().take(clock::MOST).zip(1..);
        let job = |(j, n)| Job::again(n, j, now, round);
        s.jobs = jobs.map(job).collect();
    }
}
