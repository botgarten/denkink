//! What an agent does by the clock, like the lines of a cron table: every so often, or once at a time of the day. The
//! person says it in words, and the agent makes numbers of them.

use super::*;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// At least so many seconds from one time to the next, and at most a day.
pub(super) const SHORTEST: f64 = 10.0;
/// What the panel of an agent offers from there on, and with what it begins.
const STEPS: [f64; 13] = [
    SHORTEST, 15.0, 20.0, 30.0, 45.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0,
];
const BEGINS: f64 = 30.0;
const LONGEST: f64 = 86_400.0;
/// So often without the person doing anything in between. Then it rests until they do, so that nothing goes on for a
/// whole night because somebody has forgotten it.
const RUNS: usize = 20;
/// So many for one agent.
pub(super) const MOST: usize = 3;
/// Letters of what is to be done.
const WORDS: usize = 600;

/// As an agent asks for it.
pub struct Plan {
    pub task: String,
    /// Seconds from one time to the next. None: only once.
    pub every: Option<f64>,
    /// Seconds until the first time.
    pub first: Option<f64>,
    /// How often in all.
    pub times: Option<usize>,
}

pub(super) struct Job {
    number: u32,
    task: String,
    every: Option<f64>,
    /// When it is due, in the time of the board, and the same as a clock shows it.
    next: f64,
    shown: String,
    left: Option<usize>,
    /// Since the person has done something last, and when that was, by `Board::changes`.
    runs: usize,
    round: u64,
}

impl Job {
    /// What to do, every so many seconds, in how many the next time, and how often.
    pub fn told(&self, now: f64) -> (&str, Option<f64>, f64, Option<usize>) {
        (&self.task, self.every, self.next - now, self.left)
    }

    /// The same at another computer.
    pub fn again(
        number: u32,
        (task, every, next, left): &(String, Option<f64>, f64, Option<usize>),
        now: f64,
        round: u64,
    ) -> Self {
        let next = next.clamp(0.0, LONGEST);
        Self {
            number,
            task: task.clone(),
            every: every.map(|e| e.clamp(SHORTEST, LONGEST)),
            next: now + next,
            shown: clock_in(next),
            left: *left,
            runs: 0,
            round,
        }
    }
}

/// Something that an agent goes on doing, for the window. The number is 0 for what it does whenever something changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Keep {
    pub number: u32,
    pub words: String,
    /// Seconds from one time to the next. None: it is done once.
    pub every: Option<f64>,
}

impl Keep {
    /// For the others at the table.
    pub fn said(&self) -> String {
        match self.every {
            Some(e) => format!("Every {}: {}", span(e), self.words),
            None => self.words.clone(),
        }
    }
}

/// The next longer or shorter time. The same one, if there is none.
pub fn step(every: Option<f64>, longer: bool) -> f64 {
    let Some(e) = every else { return BEGINS };
    let next = match longer {
        true => STEPS.into_iter().find(|s| *s > e + 0.5),
        false => STEPS.into_iter().rev().find(|s| *s < e - 0.5),
    };
    next.unwrap_or(e)
}

/// "20:41", where this computer is.
pub(super) fn clock_in(seconds: f64) -> String {
    #[repr(C)]
    #[derive(Default)]
    struct Tm {
        sec: i32,
        min: i32,
        hour: i32,
        rest: [i32; 6],
        off: i64,
        zone: usize,
    }
    #[cfg(not(windows))]
    unsafe extern "C" {
        fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
    }
    #[cfg(windows)]
    unsafe extern "C" {
        #[link_name = "_localtime64_s"]
        fn localtime_s(out: *mut Tm, time: *const i64) -> i32;
    }
    let at = SystemTime::now() + Duration::from_secs_f64(seconds.max(0.0));
    let time = at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let mut tm = Tm::default();
    // SAFETY: both live until it returns, and `Tm` has the fields of the `struct tm` of macOS and Linux. That
    // of Windows has only the first ones.
    #[cfg(not(windows))]
    unsafe {
        localtime_r(&time, &mut tm)
    };
    // SAFETY: the same.
    #[cfg(windows)]
    unsafe {
        localtime_s(&mut tm, &time)
    };
    format!("{:02}:{:02}", tm.hour, tm.min)
}

pub fn span(seconds: f64) -> String {
    let s = seconds.round() as u64;
    match s {
        _ if s.is_multiple_of(3600) => format!("{} h", s / 3600),
        _ if s.is_multiple_of(60) => format!("{} min", s / 60),
        _ => format!("{s} s"),
    }
}

impl Board {
    fn jobs_of(&self, agent: &str) -> &[Job] {
        let s = self.table.as_ref().and_then(|t| t.seats.get(agent));
        s.map_or(&[], |s| &s.jobs)
    }

    /// It has been done often enough while the person was away.
    fn job_rests(&self, j: &Job) -> bool {
        let last = self.people_acted();
        j.runs >= RUNS && last <= j.round
    }

    /// Everything that this one goes on doing.
    pub fn keeps_of(&self, agent: &str) -> Vec<Keep> {
        let task = self.task_of(agent);
        let watch = (!task.is_empty()).then(|| Keep {
            number: 0,
            words: match task {
                watch::LOOKS => "Looks at what is new".into(),
                _ => task.into(),
            },
            every: Some(self.apart_of(agent)),
        });
        let one = |j: &Job| {
            let when = match (j.every, j.left) {
                (None, _) => format!("At {}: ", j.shown),
                (Some(_), None) => String::new(),
                (Some(_), Some(n)) => format!("{n} more: "),
            };
            let rests = if self.job_rests(j) {
                "Rests until you do something. "
            } else {
                ""
            };
            Keep {
                number: j.number,
                words: format!("{rests}{when}{}", j.task),
                every: j.every,
            }
        };
        let jobs = self.jobs_of(agent).iter().map(one);
        watch.into_iter().chain(jobs).collect()
    }

    pub fn end_keep(&mut self, agent: &str, number: u32) {
        if number == 0 {
            self.end_task(agent);
        } else if let Some(s) = self.table.as_mut().and_then(|t| t.seats.get_mut(agent)) {
            s.jobs.retain(|j| j.number != number);
        }
    }

    /// The person sets how often it looks. With number 0 and without a task it begins with that.
    pub fn set_every(&mut self, agent: &str, number: u32, every: f64) {
        let every = every.clamp(SHORTEST, LONGEST);
        if number == 0 {
            return self.look_every(agent, every);
        }
        let now = self.now;
        let Some(s) = self.table.as_mut().and_then(|t| t.seats.get_mut(agent)) else {
            return;
        };
        let all = s.jobs.iter_mut();
        for j in all.filter(|j| j.number == number && j.every.is_some()) {
            (j.every, j.next, j.shown) = (Some(every), now + every, clock_in(every));
            // If it was resting, it goes on.
            j.runs = 0;
        }
    }

    pub(super) fn schedule(&mut self, agent: &str, p: &Plan) -> Result<Value, String> {
        let task: String = p.task.trim().chars().take(WORDS).collect();
        if task.is_empty() {
            return Err("\"task\" says what is to be done.".into());
        }
        let every = p.every.map(|e| e.clamp(SHORTEST, LONGEST));
        let Some(first) = p.first.or(every) else {
            return Err("It needs \"every_seconds\", \"first_in_seconds\" or both.".into());
        };
        let first = first.clamp(0.0, LONGEST);
        let (now, round) = (self.now, self.people_acted());
        let s = self.table.as_mut().and_then(|t| t.seats.get_mut(agent));
        let s = s.ok_or("You do not sit at the table.")?;
        if s.jobs.len() >= MOST {
            return Err(format!(
                "You have {MOST} of them already. End one with unschedule first."
            ));
        }
        let number = s.jobs.iter().map(|j| j.number).max().unwrap_or(0) + 1;
        s.jobs.push(Job {
            number,
            task,
            every,
            next: now + first,
            shown: clock_in(first),
            left: p.times.filter(|_| every.is_some()).map(|t| t.max(1)),
            runs: 0,
            round,
        });
        let mut note = String::from(
            "End your turn. You are called when it is time, with it_is_time_for. Do not wait for it yourself.",
        );
        if p.every.is_some_and(|e| e < SHORTEST) {
            note += &format!(
                " It cannot be more often than every {SHORTEST} seconds. Tell the person."
            );
        }
        Ok(json!({
            "number": (u64::from(number)),
            "now": (clock_in(0.0)),
            "first_at": (clock_in(first)),
            "every_seconds": (every.map_or(Value::Null, Value::from)),
            "note": (note)
        }))
    }

    /// None: all of them.
    pub(super) fn unschedule(&mut self, agent: &str, number: Option<u32>) -> Result<Value, String> {
        let s = self.table.as_mut().and_then(|t| t.seats.get_mut(agent));
        let s = s.ok_or("You do not sit at the table.")?;
        let before = s.jobs.len();
        s.jobs.retain(|j| number.is_some_and(|n| n != j.number));
        if s.jobs.len() == before {
            return Err("There is no such time.".into());
        }
        Ok(json!({ "ended": ((before - s.jobs.len()) as u64) }))
    }

    /// Seconds until one of them is due, if the agent can be called then.
    pub(super) fn job_in(&self, agent: &str) -> Option<f64> {
        let s = self.table.as_ref()?.seats.get(agent)?;
        if s.doing.as_ref().is_some_and(|d| d.state != Is::Free) {
            return None;
        }
        let open = s.jobs.iter().filter(|j| !self.job_rests(j));
        open.map(|j| j.next - self.now).reduce(f64::min)
    }

    /// What has to be done now. What was missed in the meantime is done once and not again and again.
    pub(super) fn due_jobs(&mut self, agent: &str) -> Vec<Value> {
        if self.job_in(agent).is_none_or(|s| s > 0.0) {
            return Vec::new();
        }
        let resting: Vec<bool> = (self.jobs_of(agent).iter())
            .map(|j| self.job_rests(j))
            .collect();
        let last = self.people_acted();
        let now = self.now;
        let Some(s) = self.table.as_mut().and_then(|t| t.seats.get_mut(agent)) else {
            return Vec::new();
        };
        let mut due = Vec::new();
        for (j, rests) in s.jobs.iter_mut().zip(resting) {
            if rests || j.next > now {
                continue;
            }
            if last > j.round {
                (j.round, j.runs) = (last, 0);
            }
            j.runs += 1;
            j.left = match (j.every, j.left) {
                (None, _) => Some(0),
                (_, left) => left.map(|n| n - 1),
            };
            if let Some(every) = j.every {
                // In step with the first time, however long it took.
                j.next += every * ((now - j.next) / every).floor() + every;
                j.shown = clock_in(j.next - now);
            }
            let mut v = json!({ "number": (u64::from(j.number)), "task": (j.task.as_str()) });
            if let (Value::Object(v), Some(left)) = (&mut v, j.left) {
                v.push(("times_left".into(), (left as u64).into()));
            }
            due.push(v);
        }
        s.jobs.retain(|j| j.left != Some(0));
        // Each time it may write something again.
        s.cards = 0;
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_told_as_a_clock_shows_them() {
        let is = |s: &str| {
            let (h, m) = s.split_once(':').unwrap();
            h.parse::<u32>().unwrap() < 24 && m.parse::<u32>().unwrap() < 60 && s.len() == 5
        };
        assert!(is(&clock_in(0.0)) && is(&clock_in(1e5)));
        // An hour later the minutes are the same, unless one has passed in between.
        let (a, b) = (clock_in(0.0), clock_in(3600.0));
        assert!(a[..2] != b[..2] && (a[3..] == b[3..] || clock_in(0.0) != a));
        let all = [30.0, 90.0, 600.0, 7200.0].map(span);
        assert_eq!(all, ["30 s", "90 s", "10 min", "2 h"]);
    }

    #[test]
    fn one_step_after_the_other() {
        assert_eq!(step(None, true), BEGINS);
        let (mut e, mut all) = (7200.0, Vec::new());
        while step(Some(e), false) != e {
            e = step(Some(e), false);
            all.push(e);
        }
        assert_eq!((e, all.len()), (SHORTEST, STEPS.len() - 1));
        // What was said in words lies in between, or is longer than all of them.
        assert_eq!(
            [step(Some(25.0), true), step(Some(25.0), false)],
            [30.0, 20.0]
        );
        assert_eq!(
            [step(Some(9e4), true), step(Some(9e4), false)],
            [9e4, 7200.0]
        );
    }
}
