//! What agents know of each other: what each of them is for, what the person has asked them, what they do right now, and
//! how one waits for what another one is still working on.

use super::*;

/// What one that Denkink has started does right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doing {
    /// What it is there for.
    pub role: String,
    pub state: Is,
    /// In a few words, while it works.
    pub what: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Is {
    Working,
    #[default]
    Free,
    Paused,
    Failed,
}

/// For what another one does.
pub(super) struct WaitsFor {
    name: String,
    /// It has worked since then, so it is done as soon as it has nothing to do.
    worked: bool,
    /// By `Board::changes`: what it has changed after that is new as well.
    since: u64,
}

/// What was said to somebody is repeated for others in so many letters.
const SHORT: usize = 300;
/// So many things around a text are told with it, and only up to this part of the width of the table.
const AROUND: usize = 8;
const NEAR: f64 = 0.2;

impl Board {
    /// The crew tells what one of them does.
    pub fn agent_does(&mut self, name: &str, doing: Doing) {
        self.look_whether_still();
        let Some(t) = &mut self.table else { return };
        if doing.state == Is::Working {
            let all = t.seats.values_mut().flat_map(|s| &mut s.waits_for);
            for w in all.filter(|w| w.name == name) {
                w.worked = true;
            }
        }
        if let Some(s) = t.seats.get_mut(name) {
            s.doing = Some(doing);
        }
    }

    /// For whom this one waits.
    pub fn waits_for(&self, name: &str) -> Vec<&str> {
        let s = self.table.as_ref().and_then(|t| t.seats.get(name));
        let all = s.into_iter().flat_map(|s| &s.waits_for);
        all.map(|w| w.name.as_str()).collect()
    }

    /// Something still comes from this one.
    fn is_busy(&self, name: &str, r: &TileRenderer) -> bool {
        let Some(s) = self.table.as_ref().and_then(|t| t.seats.get(name)) else {
            return false;
        };
        let works = match &s.doing {
            Some(d) if d.state == Is::Failed => return false,
            // The person has stopped it for a while, so it goes on later.
            Some(d) => matches!(d.state, Is::Working | Is::Paused),
            None => self.now > s.waits && self.now - s.asked <= LISTENS,
        };
        works || !s.waits_for.is_empty() || !self.said_to(name, r).is_empty()
    }

    /// Those that this one has waited for, once all of them are done. Then it does not wait any more.
    pub(super) fn waited(&mut self, agent: &str, r: &TileRenderer) -> Option<Vec<String>> {
        let s = self.table.as_ref()?.seats.get(agent)?;
        if s.waits_for.is_empty() {
            return None;
        }
        let done = |w: &WaitsFor| {
            let Some(other) = self.table.as_ref().and_then(|t| t.seats.get(&w.name)) else {
                return true;
            };
            let failed = other.doing.as_ref().is_some_and(|d| d.state == Is::Failed);
            let acted = self.others.acted.get(&other.who).copied().unwrap_or(0);
            failed || !self.is_busy(&w.name, r) && (w.worked || acted > w.since)
        };
        if !s.waits_for.iter().all(done) {
            return None;
        }
        let s = self.table.as_mut()?.seats.get_mut(agent)?;
        let all = std::mem::take(&mut s.waits_for).into_iter();
        Some(all.map(|w| w.name).collect())
    }

    /// Answers at once if they are done already, otherwise the agent is called later.
    pub(super) fn wait_for(
        &mut self,
        agent: &str,
        who: u16,
        names: &[String],
        r: &mut TileRenderer,
    ) -> Result<Value, String> {
        let t = self.table.as_ref().expect("asked before");
        let mut all: Vec<WaitsFor> = Vec::new();
        for name in names {
            let same =
                |n: &&String| n.to_lowercase() == name.trim_start_matches('@').to_lowercase();
            let Some(name) = t.seats.keys().find(same) else {
                return Err(format!(
                    "Nobody with the name {name} sits at the table. Go on without."
                ));
            };
            if name == agent {
                return Err("That is you.".into());
            }
            // Whoever waits for somebody who waits for them waits forever.
            let mut open = vec![name.as_str()];
            let mut seen: HashSet<&str> = HashSet::new();
            while let Some(n) = open.pop() {
                if n == agent {
                    return Err(format!(
                        "{name} waits for you already. Begin with what you can do now."
                    ));
                }
                if seen.insert(n) {
                    open.extend(self.waits_for(n));
                }
            }
            if all.iter().all(|w| w.name != *name) {
                all.push(WaitsFor {
                    name: name.clone(),
                    worked: self.is_busy(name, r),
                    since: t.seats[agent].seen,
                });
            }
        }
        let busy = all.iter().all(|w| w.worked);
        let t = self.table.as_mut().expect("asked before");
        t.seats.get_mut(agent).expect("it asks").waits_for = all;
        if names.is_empty() {
            return Ok(json!({ "waits": false }));
        }
        if let Some(done) = self.waited(agent, r) {
            let v = self.news_after(agent, who, done, r);
            return Ok(noted(
                v,
                Some("They are done already. Go on now with what is there.".into()),
            ));
        }
        let mut note =
            "End your turn now. You are called with what is new as soon as they are done."
                .to_string();
        if !busy {
            note += " Somebody you wait for has nothing to do at the moment. If they do not know what you need, comment on \
                     one of their cards first: that calls them.";
        }
        Ok(json!({ "waits": true, "agents_at_the_table": (self.agents(r)), "note": (note) }))
    }

    /// What is new for one that has waited for these, also if that is nothing.
    pub(super) fn news_after(
        &mut self,
        agent: &str,
        who: u16,
        done: Vec<String>,
        r: &mut TileRenderer,
    ) -> Value {
        let mut v = self.news_or_none(agent, who, r);
        if let Value::Object(v) = &mut v {
            let done = done.into_iter().map(Value::from).collect();
            v.insert(0, ("you_have_waited_for".into(), Value::Array(done)));
        }
        v
    }

    /// What is new for one that is called in any case.
    pub(super) fn news_or_none(&mut self, agent: &str, who: u16, r: &mut TileRenderer) -> Value {
        if let Some(v) = self.news_for(agent, who, r) {
            return v;
        }
        json!({ "nothing_else_is_new": true, "agents_at_the_table": (self.agents(r)) })
    }

    /// Who sits there, what for, and what they do, for agents.
    pub(super) fn agents(&self, r: &TileRenderer) -> Value {
        let seats = self.table.iter().flat_map(|t| &t.seats);
        let mut all: Vec<(&String, &Sitting)> = seats.collect();
        all.sort_by_key(|s| s.0);
        let one = |(name, s): (&String, &Sitting)| {
            let away = self.now > s.waits && self.now - s.asked > LISTENS;
            let does = match (&s.doing, &s.waits_for[..]) {
                (Some(d), _) if d.state == Is::Failed => {
                    "has stopped, nothing comes from it".into()
                }
                (Some(d), _) if d.state == Is::Paused => "is paused by the person".into(),
                (Some(d), _) if d.state == Is::Working && d.what.is_empty() => "works".into(),
                (Some(d), _) if d.state == Is::Working => format!("works: {}", d.what),
                (_, [_, ..]) => format!("waits for {}", self.waits_for(name).join(", ")),
                _ if !self.said_to(name, r).is_empty() => "is about to begin".into(),
                (Some(_), _) => "has nothing to do".into(),
                (None, _) if self.now <= s.waits => "waits".into(),
                (None, _) if away => "is away".into(),
                (None, _) => String::from("works"),
            };
            let mut v = vec![("name".to_string(), Value::from(name.as_str()))];
            if let Some(d) = s.doing.as_ref().filter(|d| !d.role.is_empty()) {
                v.push(("is_there_for".into(), d.role.as_str().into()));
            }
            v.push(("does".into(), does.into()));
            let keeps = self.keeps_of(name).into_iter().map(|k| k.said().into());
            let keeps: Vec<Value> = keeps.collect();
            if !keeps.is_empty() {
                v.push(("keeps_doing".into(), Value::Array(keeps)));
            }
            if !s.asked_for.is_empty() {
                let short: String = s.asked_for.chars().take(SHORT).collect();
                v.push(("was_asked_last".into(), short.into()));
            }
            Value::Object(v)
        };
        Value::Array(all.into_iter().map(one).collect())
    }

    /// Who else a text is said to.
    pub(super) fn also_said_to(&self, text: &str, agent: &str) -> Vec<Value> {
        let seats = self.table.iter().flat_map(|t| t.seats.keys());
        let mut all: Vec<&String> = seats
            .filter(|n| *n != agent && told(text).any(|said| is_name(said, n)))
            .collect();
        all.sort();
        all.into_iter().map(|n| n.as_str().into()).collect()
    }

    /// Where something that is said stands, and what is there: "here" and "this" mean something only with that.
    pub(super) fn stands_at(&self, id: Id, things: &[Thing]) -> Vec<(String, Value)> {
        let (Some(t), Ok(said)) = (&self.table, known(things, id)) else {
            return Vec::new();
        };
        let a = said.around;
        let far = (t.area[2] - t.area[0]) * NEAR;
        let group = groups_of(said.strokes.iter()).into_iter().next();
        let mut all: Vec<(f64, &str, &Thing)> = Vec::new();
        let mut points_at: Vec<Id> = Vec::new();
        for thing in things.iter().filter(|o| o.id != said.id) {
            let b = thing.around;
            if let Some(arrow) = thing.arrow() {
                let from = if arrow.from.is_some() {
                    Some(arrow.from) == group
                } else {
                    // It begins beside the text without holding on to it.
                    let close = 3.0 * CLOSE * t.pt;
                    self.end_of(thing, 0).is_some_and(|p| gap_to(&a, p) < close)
                };
                if from {
                    points_at.extend(self.tip_of(thing, arrow, things).filter(|i| *i != id));
                }
                continue;
            }
            let gap = [0, 1].map(|i| (b[i] - a[i + 2]).max(a[i] - b[i + 2]).max(0.0));
            let distance = gap[0].hypot(gap[1]);
            if distance > far {
                continue;
            }
            let holds = (0..2).all(|i| b[i] <= a[i] && b[i + 2] >= a[i + 2]);
            let side = match () {
                () if holds => "around it",
                () if distance == 0.0 => "touches it",
                () if gap[0] > gap[1] && b[0] > a[0] => "right of it",
                () if gap[0] > gap[1] => "left of it",
                () if b[1] > a[1] => "below it",
                () => "above it",
            };
            all.push((distance, side, thing));
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.truncate(AROUND);
        let one = |(_, side, thing): (f64, &str, &Thing)| {
            let text = thing.texts().join(" ");
            let what = match () {
                () if thing.card().is_some() => "card",
                () if thing.image().is_some() => "image",
                () if thing.is_drawing() || text.is_empty() => "drawing",
                () => "text or sketch",
            };
            let mut v = vec![
                ("id".to_string(), Value::from(thing.id.to_string())),
                ("what".into(), what.into()),
                ("where".into(), side.into()),
                ("color".into(), thing.color().into()),
            ];
            if !text.is_empty() {
                let short: String = text.chars().take(60).collect();
                v.push(("text".into(), short.into()));
            }
            if thing.locked() {
                v.push(("locked".into(), true.into()));
            }
            Value::Object(v)
        };
        let near: Vec<Value> = all.into_iter().map(one).collect();
        let mut v = vec![("place".to_string(), self.place_of(&a))];
        if !near.is_empty() {
            v.push(("closest_first".into(), Value::Array(near)));
        }
        if !points_at.is_empty() {
            let all = points_at.iter().map(|i| i.to_string().into()).collect();
            v.push(("its_arrows_point_at".into(), Value::Array(all)));
        }
        v
    }

    /// What an arrow points at: what it holds on to, or what lies at its tip.
    fn tip_of(&self, thing: &Thing, arrow: Arrow, things: &[Thing]) -> Option<Id> {
        let holds = |o: &&Thing| groups_of(o.strokes.iter()).contains(&arrow.to);
        let others = || things.iter().filter(|o| o.arrow().is_none());
        if arrow.to.is_some() {
            return others().find(holds).map(|o| o.id);
        }
        let close = 3.0 * CLOSE * self.table.as_ref()?.pt;
        let tip = self.end_of(thing, 1)?;
        let near = others().map(|o| (gap_to(&o.around, tip), o.id));
        let near = near.filter(|o| o.0 < close);
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|o| o.1)
    }

    /// Where an arrow begins (0) or points at (1).
    fn end_of(&self, thing: &Thing, i: usize) -> Option<P> {
        let is = |d: &&Drawn| d.stroke().extra().arrow.is_some();
        let line = thing.strokes.iter().find(is)?;
        let p = line.stroke().points.get(i)?.map(f64::from);
        Some(line.place.to(&self.table.as_ref()?.place).at(p))
    }
}

/// How far a point is away from a box.
fn gap_to(b: &Edges, p: P) -> f64 {
    let g = [0, 1].map(|i| (b[i] - p[i]).max(p[i] - b[i + 2]).max(0.0));
    g[0].hypot(g[1])
}
