//! A shared drawing has one table for everybody. The agents at it run on the computer of whoever has opened it, and that
//! one has the `Table`. All others have a `Visit`: where it is, who sits there, and what became of what was said. What
//! people say to the agents goes to everybody, so that a question looks the same everywhere.

use super::*;
use crate::board::asking::Asked;
use crate::merge::{Reader, list, put, put_place};
use anyhow::ensure;
use bench_core::camera::Camera;

/// So much is told of what was said to agents, the newest first.
const MOST_SAID: usize = 100;
const MOST_IDS: usize = 5000;
/// Of one text, in letters.
const LONGEST: usize = 8000;

/// The table of somebody else.
pub struct Visit {
    /// Whose it is.
    number: u64,
    name: String,
    place: Place,
    area: Edges,
    pt: f64,
    /// The numbers of the agents, as they have come.
    agents: Vec<u64>,
    /// Who has heard what was said, by the group of the text.
    states: HashMap<Id, (String, bool)>,
    /// As it was told.
    told: Vec<u8>,
}

/// Says whose table it is. The host does that again for everybody, so that nobody can speak for somebody else.
pub fn signed(number: u64, name: &str, table: &[u8]) -> Vec<u8> {
    let mut out = number.to_le_bytes().to_vec();
    list(&mut out, name.as_bytes());
    out.extend(table);
    out
}

/// The same table, but signed by somebody else.
pub fn signed_again(number: u64, name: &str, m: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut r = Reader(m);
    r.array::<8>()?;
    r.list()?;
    Ok(signed(number, name, r.0))
}

fn put_f64(out: &mut Vec<u8>, v: f64) {
    out.extend(v.to_le_bytes());
}

fn long_text(r: &mut Reader) -> anyhow::Result<String> {
    let text = String::from_utf8_lossy(r.list()?).into_owned();
    ensure!(text.len() <= 4 * LONGEST, "a text is too long");
    let good = |c: &char| !c.is_control() || *c == '\n';
    Ok(text.chars().filter(good).collect())
}

impl Visit {
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Board {
    // --- Ids as everybody knows them ---

    pub(super) fn put_id(&self, out: &mut Vec<u8>, id: Id) {
        let person = self.doc.people.get(usize::from(id.who));
        out.extend(person.map_or(0, |p| p.number).to_le_bytes());
        put(out, id.n.into());
    }

    pub(super) fn read_id(&mut self, r: &mut Reader) -> anyhow::Result<Id> {
        let number = u64::from_le_bytes(r.array()?);
        let n = u32::try_from(r.whole()?)?;
        let who = self.doc.seat(number);
        Ok(if n == 0 { Id::NONE } else { Id { who, n } })
    }

    // --- The table ---

    /// There is a table, here or at somebody else.
    pub fn any_table(&self) -> bool {
        self.table.is_some() || self.visit.is_some()
    }

    /// Where the table lies, whoever has it.
    pub(in crate::board) fn table_top(&self) -> Option<(&Place, &Edges)> {
        let own = self.table.as_ref().map(|t| (&t.place, &t.area));
        own.or_else(|| self.visit.as_ref().map(|v| (&v.place, &v.area)))
    }

    /// How large the cards are at a place, in the units of `place`. None: this is not on the table.
    pub(in crate::board) fn pt_on_table(&self, at: P, place: &Place) -> Option<f64> {
        let (top, area) = self.table_top()?;
        let own = self.table.as_ref().map(|t| t.pt);
        let pt = own.or_else(|| self.visit.as_ref().map(|v| v.pt))?;
        let map = place.to(top);
        let p = map.at(at);
        let inside = (0..2).all(|i| p[i] >= area[i] && p[i] <= area[i + 2]);
        inside.then_some(pt / map.scale)
    }

    /// The table here, for everybody else.
    pub fn table_to_tell(&self) -> Option<Vec<u8>> {
        let t = self.table.as_ref()?;
        let mut out = Vec::new();
        put_place(&mut out, &t.place);
        t.area.iter().for_each(|v| put_f64(&mut out, *v));
        put_f64(&mut out, t.pt);
        let mut agents: Vec<u16> = t.seats.values().map(|s| s.who).collect();
        agents.sort_unstable();
        put(&mut out, agents.len() as u64);
        for who in agents {
            out.extend(self.doc.people[usize::from(who)].number.to_le_bytes());
        }
        let mut states = Vec::new();
        for (group, typed) in self.typed.iter().filter(|t| t.1.is_told()) {
            let (words, heard) = self.heard_by(*group, typed);
            if !words.is_empty() {
                states.push((*group, words, heard));
            }
        }
        // The order of a map is a new one every time.
        states.sort_by_key(|s| s.0);
        put(&mut out, states.len() as u64);
        for (group, words, heard) in states {
            self.put_id(&mut out, group);
            list(&mut out, words.as_bytes());
            out.push(heard.into());
        }
        Some(out)
    }

    /// Somebody else has the table, or nobody has. There is only one, so the one here is closed: true.
    pub fn visit_table(&mut self, table: Option<&[u8]>) -> anyhow::Result<bool> {
        let Some(m) = table else {
            self.visit = None;
            return Ok(false);
        };
        if self.visit.as_ref().is_some_and(|v| v.told == m) {
            return Ok(false);
        }
        let before = self.visit.take().map(|v| (v.number, v.area));
        let mut r = Reader(m);
        let number = u64::from_le_bytes(r.array()?);
        let name = r.text(24)?;
        let place = r.place()?;
        let mut area = [0.0; 4];
        for v in &mut area {
            *v = r.f64()?;
        }
        let pt = r.f64()?;
        let good = area[0] < area[2] && area[1] < area[3] && pt > 0.0;
        ensure!(good, "a table without a size");
        match before {
            Some((n, a)) if n == number => {
                if a != area {
                    self.others.top.iter_mut().for_each(|t| t.goes_to(area));
                }
            }
            _ => self.others.top = None,
        }
        let mut agents = Vec::new();
        for _ in 0..r.whole()?.min(50) {
            agents.push(u64::from_le_bytes(r.array()?));
        }
        let mut states = HashMap::new();
        for _ in 0..r.whole()?.min(1000) {
            let (group, words) = (self.read_id(&mut r)?, r.text(300)?);
            states.insert(group, (words, r.array::<1>()? != [0]));
        }
        self.visit = Some(Visit {
            number,
            name,
            place,
            area,
            pt,
            agents,
            states,
            told: m.to_vec(),
        });
        let own = self.table.is_some();
        self.close_table();
        Ok(own)
    }

    /// Who has the table, if that is somebody else.
    pub fn table_from(&self) -> Option<&str> {
        self.visit.as_ref().map(|v| &v.name[..])
    }

    /// The same by their number.
    pub fn table_of(&self) -> Option<u64> {
        self.visit.as_ref().map(|v| v.number)
    }

    /// Names and colors of the agents at the table of somebody else.
    pub(super) fn visited(&self) -> Vec<(String, usize)> {
        let agents = self.visit.iter().flat_map(|v| &v.agents);
        let of = |n: &u64| {
            let mut all = self.seated().filter(|s| s.3);
            all.find(|s| s.1 == *n).map(|s| (s.2.to_string(), s.4))
        };
        agents.filter_map(of).collect()
    }

    /// What became there of what was said.
    pub(super) fn heard_there(&self, v: &Visit, group: Id, typed: &Typed) -> (String, bool) {
        if let Some(s) = v.states.get(&group) {
            return s.clone();
        }
        let named = is_told(&typed.text, &self.table_names());
        let words = if named { "On its way" } else { "" };
        (words.into(), !named)
    }

    /// Flies to the table, all of it.
    pub(in crate::board) fn go_to_table(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let Some((place, a)) = self.table_top() else {
            return Ok(());
        };
        let place = place.clone();
        let center = [(a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0];
        let zoom = |i: usize| self.size[i] / (a[i + 2] - a[i]);
        let zoom = zoom(0).min(zoom(1)) * 0.85;
        self.fly(place, Camera { center, zoom }, r)
    }

    // --- What people say ---

    /// When somebody has done something last, whoever it is and wherever they are.
    pub(super) fn people_acted(&self) -> u64 {
        let elsewhere = self.seated().filter(|s| !s.3).map(|s| s.0);
        let all = elsewhere.chain([self.doc.me]);
        let last = all.filter_map(|who| self.others.acted.get(&who)).max();
        last.copied().unwrap_or(0)
    }

    /// Who has said something, if that was not the one here.
    pub(super) fn said_by(&self, by: u64) -> Option<String> {
        if by == self.number() {
            return None;
        }
        let mut all = self.seated().filter(|s| !s.3);
        let name = all.find(|s| s.1 == by).map(|s| s.2.to_string());
        Some(name.unwrap_or_else(|| "somebody who has left".into()))
    }

    /// What was said to agents, for somebody else. `by`: only by this one, or by everybody `but` that one.
    pub fn said_to_tell(&self, by: Option<u64>, but: Option<u64>) -> Vec<u8> {
        let to_tell = |t: &&(&Id, &Typed)| {
            let who = t.1.by;
            t.1.is_told() && by.is_none_or(|b| who == b) && but != Some(who)
        };
        let all: Vec<(&Id, &Typed)> = self.typed.iter().collect();
        let mut all: Vec<_> = all.iter().filter(to_tell).collect();
        all.sort_by_key(|t| (std::cmp::Reverse(t.1.ids[0].n), t.0));
        all.truncate(MOST_SAID);
        let mut out = Vec::new();
        put(&mut out, all.len() as u64);
        for (group, t) in all {
            out.extend(t.by.to_le_bytes());
            put(&mut out, t.turn.into());
            self.put_id(&mut out, **group);
            let text: String = t.text.chars().take(LONGEST).collect();
            list(&mut out, text.as_bytes());
            list(&mut out, t.begins.as_bytes());
            let asked = t.question;
            let sent = asked.is_some_and(|q| q.sent);
            let is = [asked.is_some(), sent, t.stays];
            out.push((0..3).map(|i| u8::from(is[i]) << i).sum());
            let size = asked.map_or([0.0; 2], |q| q.size());
            size.iter().for_each(|v| put_f64(&mut out, *v));
            // Letters are made one after the other, so there are few of these.
            let mut runs: Vec<(Id, u32)> = Vec::new();
            for id in t.ids.iter().take(MOST_IDS) {
                match runs.last_mut() {
                    Some((from, n)) if from.who == id.who && from.n + *n == id.n => *n += 1,
                    _ => runs.push((*id, 1)),
                }
            }
            put(&mut out, runs.len() as u64);
            for (from, n) in runs {
                self.put_id(&mut out, from);
                put(&mut out, n.into());
            }
        }
        out
    }

    /// All that others have said to agents, or all that this one has said, whatever it claims about that.
    pub fn hear_said(&mut self, by: Option<u64>, m: &[u8]) -> anyhow::Result<()> {
        let mut r = Reader(m);
        let me = self.number();
        let mut new = HashMap::new();
        for _ in 0..r.whole()?.min(MOST_SAID as u64) {
            let from = u64::from_le_bytes(r.array()?);
            let turn = u32::try_from(r.whole()?)?;
            let group = self.read_id(&mut r)?;
            let (text, begins) = (long_text(&mut r)?, long_text(&mut r)?);
            let [is] = r.array()?;
            let size = [r.f64()?, r.f64()?].map(|v| v.clamp(0.0, 1e4));
            let mut ids = Vec::new();
            for _ in 0..r.whole()?.min(MOST_IDS as u64) {
                let (first, n) = (self.read_id(&mut r)?, r.whole()?);
                ensure!(n as usize + ids.len() <= MOST_IDS, "too many letters");
                let end = first.n.checked_add(n as u32);
                ensure!(end.is_some(), "an id is damaged");
                ids.extend((0..n as u32).map(|i| Id {
                    who: first.who,
                    n: first.n + i,
                }));
            }
            ensure!(!ids.is_empty(), "a text without letters");
            let typed = Typed {
                ids,
                begins,
                text,
                stays: is & 4 != 0,
                question: (is & 1 != 0).then(|| Asked::told(size, is & 2 != 0)),
                by: by.unwrap_or(from),
                turn,
            };
            if typed.by != me && group.is_some() {
                new.insert(group, typed);
            }
        }
        let theirs = |t: &Typed| by.map_or(t.by != me, |b| t.by == b);
        let before = self.typed.len();
        self.typed.retain(|g, t| !theirs(t) || new.contains_key(g));
        let mut other = self.typed.len() != before;
        for (group, t) in new {
            let old = self.typed.get(&group);
            // Two have changed the same one: the later one counts, and everybody means the same one by that.
            let later = |o: &Typed| (t.turn, t.by) > (o.turn, o.by);
            if old.is_none_or(|o| later(o) || o.by == t.by && *o != t) {
                self.typed.insert(group, t);
                other = true;
            }
        }
        self.says += u64::from(other);
        Ok(())
    }
}
