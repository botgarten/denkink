//! What an agent does again and again because the person has asked for it: it is called whenever others have changed
//! something and it has become quiet at the table.

use super::*;

/// Nothing has changed for so many seconds: somebody has finished a thought.
const STILL: f64 = 4.0;
/// The same while another agent still works: it is probably not done yet.
const STILL_AT_WORK: f64 = 10.0;
/// From one call to the next at least so many, unless the person has set something else.
const APART: f64 = 15.0;
/// So often without the person doing anything in between. Otherwise two of them could keep each other busy forever.
const TIMES: usize = 6;
/// The same if the person lets them go on alone.
const TIMES_ALONE: usize = 100;
const LONGEST: usize = 600;
/// The task if the person has only said how often.
pub(super) const LOOKS: &str = "See what is new on the table. If there is something in it for what you are there for, or for \
what you were asked, do that. Otherwise change nothing.";
/// Something has moved if its middle is so far away from where it was, in points.
const MOVED: f64 = 16.0;
/// So many of them are told one by one.
const MOST_MOVED: usize = 40;

#[derive(Default)]
pub(super) struct Watch {
    /// In its own words. Empty: nothing.
    task: String,
    /// So many seconds from one call to the next. It stays if the task becomes another one.
    pub(super) apart: Option<f64>,
    /// Since the person has done something last.
    pub(super) times: usize,
    called: f64,
    /// The strokes of all drawings that it knows.
    drawn: HashSet<Id>,
    /// Where everything lay when it has looked last, and its form.
    places: HashMap<Id, (Edges, Vec<Form>)>,
}

/// How a stroke looks, without its place and size: its color, and how its points lie in the box of the whole thing.
#[derive(Clone, PartialEq)]
struct Form {
    id: Id,
    color: [u8; 4],
    points: usize,
    lies: [f64; 3],
}

/// Of everything but letters. Those are told as text.
fn forms(t: &Thing) -> Vec<Form> {
    let drawn = t
        .strokes
        .iter()
        .filter(|d| d.stroke().extra().text.is_none());
    let strokes: Vec<&Stroke> = drawn.map(|d| d.stroke()).collect();
    let all = || {
        strokes
            .iter()
            .flat_map(|s| &s.points)
            .map(|p| p.map(f64::from))
    };
    let low = [0, 1].map(|i| all().map(|p| p[i]).fold(f64::INFINITY, f64::min));
    let high = [0, 1].map(|i| all().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max));
    let size = (high[0] - low[0])
        .max(high[1] - low[1])
        .max(f64::MIN_POSITIVE);
    let one = |s: &&Stroke| {
        let n = s.points.len().max(1) as f64;
        let mut lies = [0.0; 3];
        for p in &s.points {
            let p = [0, 1].map(|i| (f64::from(p[i]) - low[i]) / size);
            lies = [
                lies[0] + p[0] / n,
                lies[1] + p[1] / n,
                lies[2] + (p[0] * p[0] + p[1] * p[1]) / n,
            ];
        }
        Form {
            id: s.id,
            color: s.color,
            points: s.points.len(),
            lies,
        }
    };
    let mut all: Vec<Form> = strokes.iter().map(one).collect();
    all.sort_by_key(|f| f.id);
    all
}

fn is_same(a: &[Form], b: &[Form]) -> bool {
    let near = |a: &[f64; 3], b: &[f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.01);
    let one = |(a, b): (&Form, &Form)| {
        (a.id, a.color, a.points) == (b.id, b.color, b.points) && near(&a.lies, &b.lies)
    };
    a.len() == b.len() && a.iter().zip(b).all(one)
}

impl Watch {
    pub(super) fn task(&self) -> &str {
        &self.task
    }

    /// It goes on with what another one has done before it.
    pub(super) fn begin(&mut self, task: &str, now: f64) {
        (self.task, self.called) = (task.into(), now);
    }

    /// Everything at the table has moved together, which is nothing new.
    pub(super) fn go_along(&mut self, m: &Motion) {
        for (b, _) in self.places.values_mut() {
            let ([x, y], [z, w]) = (m.at([b[0], b[1]]), m.at([b[2], b[3]]));
            *b = [x, y, z, w];
        }
    }
}

impl Board {
    fn watch_of(&self, agent: &str) -> Option<&Watch> {
        let s = self.table.as_ref()?.seats.get(agent)?;
        (!s.watch.task.is_empty()).then_some(&s.watch)
    }

    pub(super) fn has_task(&self, agent: &str) -> bool {
        self.watch_of(agent).is_some()
    }

    /// What it does again and again.
    pub fn task_of(&self, agent: &str) -> &str {
        self.watch_of(agent).map_or("", |w| &w.task)
    }

    pub(super) fn apart_of(&self, agent: &str) -> f64 {
        self.watch_of(agent).and_then(|w| w.apart).unwrap_or(APART)
    }

    /// Whoever does nothing again and again yet begins to look at what is new.
    pub(super) fn look_every(&mut self, agent: &str, every: f64) {
        let now = self.now;
        let Some(s) = self.table.as_mut().and_then(|t| t.seats.get_mut(agent)) else {
            return;
        };
        (s.watch.apart, s.watch.times) = (Some(every), 0);
        if s.watch.task.is_empty() {
            s.watch.begin(LOOKS, now);
            // What it was not called for until now is new to it as well.
            s.seen = 0;
        }
    }

    pub fn end_task(&mut self, agent: &str) {
        if let Some(s) = self.table.as_mut().and_then(|t| t.seats.get_mut(agent)) {
            s.watch.task.clear();
        }
    }

    pub(super) fn keep_doing(&mut self, agent: &str, task: &str, r: &mut TileRenderer) -> Value {
        let task: String = task.trim().chars().take(LONGEST).collect();
        let (now, ends) = (self.now, task.is_empty());
        if let Some(s) = self.table.as_mut().and_then(|t| t.seats.get_mut(agent)) {
            (s.watch.task, s.watch.called) = (task.clone(), now);
        }
        if ends {
            return json!({ "keeps_doing": null, "note": "You are not called for that any more." });
        }
        let who = self.table.as_ref().map_or(0, |t| t.seats[agent].who);
        let (all, ..) = self.items(agent, who, r);
        self.new_to_watch(agent, &all, r);
        json!({
            "keeps_doing": (task),
            "note": "Do it now for what is there already, if that is meant as well. Then end your turn. You are called when others have changed something."
        })
    }

    /// Drawings that it does not know yet, and what others have moved, if it keeps an eye on the table. It knows them
    /// then.
    pub(super) fn new_to_watch(
        &mut self,
        agent: &str,
        all: &[Item],
        r: &mut TileRenderer,
    ) -> [Vec<Value>; 3] {
        let (mut new, mut moved, mut different) = (Vec::new(), Vec::new(), Vec::new());
        if !self.has_task(agent) {
            return [new, moved, different];
        }
        let things = self.things(r);
        let things: HashMap<Id, &Thing> = things.iter().map(|t| (t.id, t)).collect();
        let (Some(w), Some(t)) = (self.watch_of(agent), &self.table) else {
            return [new, moved, different];
        };
        let (mut drawn, mut places) = (HashSet::new(), HashMap::new());
        for i in all.iter().filter(|i| i.kind != Kind::Arrow) {
            let Some(thing) = things.get(&i.id) else {
                continue;
            };
            let old = w.places.get(&i.id);
            let form = forms(thing);
            let same = old.is_none_or(|o| is_same(&o.1, &form));
            places.insert(i.id, (thing.around, form));
            if i.kind == Kind::Drawing {
                let ids = thing.ids();
                let known = ids.iter().all(|i| w.drawn.contains(i));
                drawn.extend(ids);
                if !known {
                    // A scribble across other things is something else than a drawing beside them.
                    let mut v = i.json.clone();
                    let on = things
                        .values()
                        .filter(|o| o.id != i.id && o.arrow().is_none());
                    let on = on.filter(|o| {
                        let hits = |d: &Drawn| {
                            edges_at(d, &t.place).is_some_and(|b| meets(&b, &o.around, 0.0))
                        };
                        thing.strokes.iter().any(hits)
                    });
                    let mut on: Vec<Id> = on.map(|o| o.id).collect();
                    on.sort();
                    if let (Value::Object(v), false) = (&mut v, on.is_empty()) {
                        let on = on.iter().take(8).map(|i| i.to_string().into());
                        v.push(("lies_across".into(), Value::Array(on.collect())));
                    }
                    new.push(v);
                    continue;
                }
            }
            let Some(old) = old else { continue };
            let text: String = thing.texts().join(" ").chars().take(40).collect();
            if !same && different.len() < MOST_MOVED {
                different.push(json!({ "id": (i.id.to_string()), "text": (text.as_str()) }));
            }
            let (a, b) = (middle_of(&old.0), middle_of(&thing.around));
            if (a[0] - b[0]).hypot(a[1] - b[1]) > MOVED * t.pt && moved.len() < MOST_MOVED {
                moved.push(json!({
                    "id": (i.id.to_string()),
                    "text": (text),
                    "was_at": (self.place_of(&old.0)),
                    "is_at": (self.place_of(&thing.around))
                }));
            }
        }
        if let Some(s) = self.table.as_mut().and_then(|t| t.seats.get_mut(agent)) {
            // What is gone for a moment may come back, and is not new then.
            s.watch.drawn.extend(drawn);
            s.watch.places = places;
        }
        [new, moved, different]
    }

    /// Where its own work and what it has just moved lies is nothing new.
    pub(super) fn has_moved_itself(&mut self, agent: &str, who: u16, r: &mut TileRenderer) {
        if !self.has_task(agent) {
            return;
        }
        let things = self.things(r);
        let Some(s) = self.table.as_mut().and_then(|t| t.seats.get_mut(agent)) else {
            return;
        };
        for t in &things {
            let own = |d: &Drawn| s.touched.contains(&d.id());
            let new = t.id.who == who && !s.watch.places.contains_key(&t.id);
            if new || t.strokes.iter().any(own) {
                s.watch.places.insert(t.id, (t.around, forms(t)));
            }
        }
    }

    pub(super) fn look_whether_still(&mut self) {
        let (changes, now) = (self.changes, self.now);
        if let Some(t) = self.table.as_mut().filter(|t| t.still.0 != changes) {
            t.still = (changes, now);
        }
    }

    /// So many seconds until this one has to be called, if others have done something since it has looked last.
    fn due_in(&self, agent: &str) -> Option<f64> {
        let w = self.watch_of(agent)?;
        let t = self.table.as_ref()?;
        let s = t.seats.get(agent)?;
        let new = |(who, at): (&u16, &u64)| *who != s.who && *at > s.seen;
        let free = s.doing.as_ref().is_none_or(|d| d.state == Is::Free);
        let most = match self.settings.talk {
            true => TIMES_ALONE,
            false => TIMES,
        };
        let may = w.times < most;
        if !free || !may || !self.others.acted.iter().any(new) {
            return None;
        }
        let since = if t.still.0 == self.changes {
            t.still.1
        } else {
            self.now
        };
        let works = |s: &Sitting| s.doing.as_ref().is_some_and(|d| d.state == Is::Working);
        let still = match t.seats.values().any(works) {
            true => STILL_AT_WORK,
            false => STILL,
        };
        let left = (since + still).max(w.called + self.apart_of(agent)) - self.now;
        // Whoever writes or draws has not finished.
        let busy = self.drawing() || self.others_are_at_it();
        Some(if busy { left.max(1.0) } else { left })
    }

    /// The same for all of them.
    pub fn watch_in(&self) -> Option<f64> {
        let seats = self.table.iter().flat_map(|t| t.seats.keys());
        let all = seats
            .flat_map(|n| [self.due_in(n), self.job_in(n)])
            .flatten();
        all.reduce(f64::min).map(|s| s.max(0.0))
    }

    pub(super) fn news_to_watch(
        &mut self,
        agent: &str,
        who: u16,
        r: &mut TileRenderer,
    ) -> Option<Value> {
        // What is new stays new until then.
        if self.due_in(agent)? > 0.0 {
            return None;
        }
        let v = self.news_for(agent, who, r)?;
        let now = self.now;
        let s = self.table.as_mut()?.seats.get_mut(agent)?;
        s.watch.times += 1;
        s.watch.called = now;
        Some(v)
    }

    /// With everything it is called for, it is reminded of what it has to do again and again.
    pub(super) fn with_task(&self, agent: &str, mut v: Value) -> Value {
        if let Value::Object(v) = &mut v {
            if let Some(w) = self.watch_of(agent) {
                v.insert(0, ("you_keep_doing".into(), w.task.as_str().into()));
            }
            v.push(("time".into(), clock::clock_in(0.0).into()));
        }
        v
    }
}
