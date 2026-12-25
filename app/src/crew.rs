//! Agents that Denkink starts itself: with the Claude Code or the opencode that is installed on this computer, in the
//! background and for as long as the table is open. Denkink has no model of its own and no key.
//!
//! Such an agent has the table and the search in the internet, and nothing else: no commands, no files, no settings of
//! other projects. It is not asked for anything in between, it is called when there is something for it.

mod opencode;

pub use opencode::Model;

use crate::agents;
use crate::board::{Board, Colleague, Doing, Handed, Is, Keep};
use anyhow::Context as _;
use backend_capsule::TileRenderer;
use rune_json::{Value, json};
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// So many at once.
const MOST: usize = 4;
/// What one does is told in so many letters.
const DOES: usize = 1000;
/// How fast the dots below one that works go on.
const BEAT: Duration = Duration::from_millis(450);
/// So long the window shows why somebody has done nothing.
const FRESH: Duration = Duration::from_secs(12);
/// How long one may take to clear up behind itself when it is sent away. Mostly it is some hundredths of a second.
const LEAVES: Duration = Duration::from_millis(500);
/// It takes some seconds before one says anything.
const STARTS: &str = "is starting";

/// What agents are started with. Each of them is only offered if it is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Claude,
    OpenCode,
}

impl By {
    pub const ALL: [Self; 2] = [Self::Claude, Self::OpenCode];

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::OpenCode => "opencode",
        }
    }

    fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
        }
    }
}

/// What is known of the models that opencode has.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Models {
    #[default]
    Unknown,
    Looks,
    There(Arc<[Model]>),
    Failed(String),
}

/// Who somebody is at the table: a name and what they do there.
#[derive(Clone, Debug, PartialEq)]
pub struct Role {
    pub name: String,
    pub does: String,
}

const SITS_DOWN: &str = "You have just sat down at the table. Look at it and begin.";
const GOES_ON: &str = "You sit down in the place of an agent with your name, who had to leave. The cards of that one are \
from you, so do not make them again, and what has an answer with a card is done. Look at the table. Do what was asked and \
has no answer yet. If there is nothing, end your turn and change nothing.";

const ROLES: [[&str; 2]; 4] = [
    [
        "scout",
        "Looks for examples, facts and images in the internet, and always says where they are from.",
    ],
    [
        "skeptic",
        "Doubts. Says what is wrong with a card, or what has to be true for it to work.",
    ],
    [
        "orderer",
        "Sees what belongs together. Orders its own cards, sums up and names what is missing.",
    ],
    [
        "stranger",
        "Comes from another field. Asks what everybody here takes for granted.",
    ],
];

pub fn first_roles() -> Vec<Role> {
    let role = |[name, does]: [&str; 2]| Role {
        name: name.into(),
        does: does.into(),
    };
    ROLES.map(role).to_vec()
}

impl Role {
    /// As somebody has typed it. Err: what is wrong with that, in words for them.
    pub fn new(name: &str, does: &str) -> Result<Self, &'static str> {
        // Both in one field is fine as well.
        let (name, does) = match name.split_once(':') {
            Some((name, rest)) if does.trim().is_empty() => (name, rest),
            _ => (name, does),
        };
        let plain = |c: char| {
            let is = c.is_alphanumeric() || matches!(c, '-' | '_');
            if is { c } else { ' ' }
        };
        let name: String = name.chars().map(plain).collect();
        let on_one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let name = on_one_line(&name);
        if name.is_empty() {
            return Err("It needs a name");
        }
        if agents::check_name(&name).is_err() {
            return Err("The name has at most 24 letters");
        }
        let does = on_one_line(does);
        if does.chars().count() > DOES {
            return Err("That is too long, 1000 letters are the most");
        }
        Ok(Self { name, does })
    }

    /// One of those that everybody has.
    pub fn is_first(&self) -> bool {
        ROLES.iter().any(|r| r[0] == self.name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Works,
    /// Has nothing to do, and is called when there is something.
    Waits,
    Paused,
    /// Something went wrong, in words for the person.
    Failed(String),
}

/// What the window shows of one.
#[derive(Clone, Debug, PartialEq)]
pub struct Helper {
    pub name: String,
    pub state: State,
    pub doing: String,
    /// It has failed, but it may work another time.
    pub again: bool,
    /// Since when it does that, in seconds, and which of three dots is lit: so one sees that it is not stuck.
    pub since: u64,
    pub beat: usize,
    pub thorough: bool,
    /// Which model it is, and from where if that is not Claude Code.
    pub model: String,
    /// What it goes on doing, if the person has asked for that.
    pub keeps: Vec<Keep>,
    /// Why it has done nothing the last time it was called, and whether that is new.
    pub said: String,
    pub fresh: bool,
}

impl Helper {
    /// Something calls it from time to time.
    pub fn looks(&self) -> bool {
        self.keeps.iter().any(|k| k.every.is_some())
    }

    /// Lines about that in its panel: there is one also if it does not look.
    pub fn lines(&self) -> usize {
        self.keeps.len() + usize::from(!self.looks())
    }
}

/// What the window knows of all this.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// What there is to start them with.
    pub found: Vec<By>,
    /// The model of opencode that the person has chosen. None: the one that was used there last.
    pub model: Option<Model>,
    pub models: Models,
    pub full: bool,
    pub roles: Vec<Role>,
    pub helpers: Vec<Helper>,
}

impl Seen {
    pub fn able(&self) -> bool {
        !self.found.is_empty()
    }

    /// There is something to choose from.
    pub fn both(&self) -> bool {
        self.found.len() > 1
    }

    /// With what the next one is started, if this is what the person wants.
    pub fn by(&self, wanted: By) -> By {
        one_of(self.found.iter().copied(), wanted).unwrap_or(wanted)
    }
}

/// How many lines there are to choose with what they are started: one for the program, one for its model.
pub fn choices(found: &[By], wanted: By) -> usize {
    let model = one_of(found.iter().copied(), wanted) == Some(By::OpenCode);
    usize::from(found.len() > 1) + usize::from(model)
}

/// The one that is wanted, or else what is there.
fn one_of(mut found: impl Iterator<Item = By> + Clone, wanted: By) -> Option<By> {
    let first = found.clone().next();
    found.find(|b| *b == wanted).or(first)
}

/// What the person wants.
#[derive(Clone, Debug)]
pub enum Order {
    Start(Role),
    Pause(String),
    GoOn(String),
    Stop(String),
    /// It does not go on doing this any more, by the number of it.
    EndKeep(String, u32),
    /// So many seconds from one time to the next.
    Every(String, u32, f64),
    /// Remembers a role, in the place of the one with this name.
    Keep(Option<String>, Role),
    /// It leaves the table and is not known any more.
    Forget(String),
    /// Those who sat at the table of somebody else go on here. They are not remembered: they are not from here.
    TakeOver(Vec<Handed>),
    /// Which model of opencode those get that are called from now on.
    Model(Option<Model>),
    /// Asks opencode which ones it has.
    LookForModels,
}

enum Event {
    /// Of which one, by its number.
    Line(u64, String),
    Gone(u64, String),
    /// What opencode takes by itself, and all that it has. With whether nobody sat there with it then.
    Models(Result<(Model, Vec<Model>), String>, bool),
}

struct Member {
    number: u64,
    role: Role,
    thorough: bool,
    /// None: it is Claude Code.
    talk: Option<opencode::Talk>,
    /// Nobody else sat there with opencode when it was called.
    first: bool,
    child: Child,
    /// None: it has been told that nothing more will come.
    to: Option<ChildStdin>,
    state: State,
    doing: String,
    /// It was in the middle of something when it was paused.
    broken_off: bool,
    /// So many answers still come from what was broken off.
    late: usize,
    keeps: Vec<Keep>,
    /// It has changed something since it was called, and what it said at the end if not, since when.
    acted: bool,
    said: Option<(String, Instant)>,
    /// When it has begun with what it is doing.
    since: Instant,
    folder: PathBuf,
    /// Since when it is about to leave, and where one hears that it has cleared up.
    leaves: Option<Instant>,
    cleared: Receiver<()>,
}

impl Member {
    fn say(&mut self, v: &Value) {
        let Some(to) = &mut self.to else { return };
        if writeln!(to, "{v}").and_then(|()| to.flush()).is_err() {
            self.to = None;
        }
    }

    fn say_all(&mut self, all: Vec<Value>) {
        all.iter().for_each(|v| self.say(v));
    }

    fn tell(&mut self, text: &str) {
        let told = match &mut self.talk {
            Some(talk) => talk.tell(text),
            None => vec![json!({
                "type": "user",
                "message": { "role": "user", "content": (text) }
            })],
        };
        self.say_all(told);
        self.state = State::Works;
        self.does("thinks");
        self.broken_off = false;
        (self.acted, self.said) = (false, None);
    }

    fn is_fresh(&self) -> bool {
        let said = self.said.as_ref();
        self.state == State::Waits && said.is_some_and(|s| s.1.elapsed() < FRESH)
    }

    /// For the others at the table.
    fn doing(&self) -> Doing {
        Doing {
            role: self.role.does.clone(),
            state: match self.state {
                State::Works => Is::Working,
                State::Waits => Is::Free,
                State::Paused => Is::Paused,
                State::Failed(_) => Is::Failed,
            },
            what: self.doing.clone(),
        }
    }

    fn does(&mut self, what: &str) {
        if self.doing != what {
            (self.doing, self.since) = (what.into(), Instant::now());
        }
    }

    /// Its turn is over, with these words at the end.
    fn done(&mut self, said: &str) {
        self.doing.clear();
        if !self.acted && !said.trim().is_empty() {
            self.said = Some((short(&said.replace('\n', " "), 130), Instant::now()));
        }
        self.state = State::Waits;
    }

    fn fail(&mut self, why: &str) {
        self.doing.clear();
        self.state = State::Failed(short(why, 160));
    }

    fn uses(&mut self, tool: &str, input: &Value) {
        self.acted |= changes(tool);
        self.does(&doing(tool, input));
    }

    fn model(&self) -> String {
        match &self.talk {
            None if self.thorough => "Opus".into(),
            None => "Sonnet".into(),
            Some(t) if t.model().is_empty() => By::OpenCode.name().into(),
            Some(t) => format!("{} · {}", By::OpenCode.name(), t.model()),
        }
    }

    /// Lets it clear up, without waiting for that.
    fn leave(&mut self) {
        if self.leaves.is_none()
            && let Some(talk) = &mut self.talk
        {
            let last = talk.end();
            if last.is_empty() {
                return;
            }
            self.say_all(last);
            self.leaves = Some(Instant::now());
        }
    }

    fn end(&mut self) {
        self.leave();
        if let Some(since) = self.leaves {
            let left = LEAVES.saturating_sub(since.elapsed());
            let _ = self.cleared.recv_timeout(left);
        }
        self.to = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Drop for Member {
    fn drop(&mut self) {
        self.end();
    }
}

pub struct Crew {
    programs: Vec<(By, PathBuf)>,
    /// This program, which is also the way to the table for them.
    me: Option<PathBuf>,
    roles: Vec<Role>,
    /// The model of opencode that the person has chosen.
    model: Option<Model>,
    /// The one that opencode takes by itself. A session of ours changes what it says about that as long as it is there.
    usual: Option<Model>,
    models: Models,
    members: Vec<Member>,
    next: u64,
    tell: Sender<Event>,
    news: Receiver<Event>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Crew {
    pub fn new(roles: Vec<Role>, model: Option<Model>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tell, news) = channel();
        Self {
            programs: By::ALL
                .into_iter()
                .filter_map(|b| Some((b, find(b.program())?)))
                .collect(),
            me: std::env::current_exe().ok(),
            roles,
            model,
            usual: None,
            models: Models::Unknown,
            members: Vec::new(),
            next: 1,
            tell,
            news,
            wake,
        }
    }

    /// A test is not the program that they need.
    #[cfg(test)]
    pub fn by_way_of(&mut self, me: PathBuf) {
        self.me = Some(me);
    }

    pub fn seen(&self) -> Seen {
        let one = |m: &Member| Helper {
            name: m.role.name.clone(),
            state: m.state.clone(),
            doing: m.doing.clone(),
            thorough: m.thorough,
            model: m.model(),
            keeps: m.keeps.clone(),
            said: m.said.as_ref().map_or(String::new(), |s| s.0.clone()),
            fresh: m.is_fresh(),
            again: m.to.is_some(),
            since: if m.state == State::Works {
                m.since.elapsed().as_secs()
            } else {
                0
            },
            beat: if m.state == State::Works {
                (m.since.elapsed().as_millis() / BEAT.as_millis()) as usize % 3
            } else {
                0
            },
        };
        Seen {
            found: self.programs.iter().map(|p| p.0).collect(),
            model: self.model.clone(),
            models: self.models.clone(),
            full: self.members.len() >= MOST,
            roles: self.roles.clone(),
            helpers: self.members.iter().map(one).collect(),
        }
    }

    pub fn roles(&self) -> &[Role] {
        &self.roles
    }

    /// What somebody has to know who starts them again.
    pub fn colleagues(&self) -> Vec<Colleague> {
        let one = |m: &Member| Colleague {
            name: m.role.name.clone(),
            does: m.role.does.clone(),
            thorough: m.thorough,
            paused: m.state == State::Paused,
            busy: m.state == State::Works || m.broken_off,
        };
        self.members.iter().map(one).collect()
    }

    pub fn model(&self) -> Option<&Model> {
        self.model.as_ref()
    }

    /// Nobody sits there with opencode.
    fn none_with_opencode(&self) -> bool {
        self.members.iter().all(|m| m.talk.is_none())
    }

    fn look_for_models(&mut self) {
        let program = self.programs.iter().find(|p| p.0 == By::OpenCode);
        let Some((_, program)) = program.filter(|_| self.models != Models::Looks) else {
            return;
        };
        // Those that are known stay there until the new ones come.
        if !matches!(self.models, Models::There(_)) {
            self.models = Models::Looks;
        }
        let (program, free) = (program.clone(), self.none_with_opencode());
        let (tell, wake) = (self.tell.clone(), self.wake.clone());
        let folder = folder(self.next);
        self.next += 1;
        std::thread::spawn(move || {
            let all =
                opencode::models(&program, &folder).map_err(|e| short(&format!("{e:#}"), 160));
            let _ = tell.send(Event::Models(all, free));
            wake();
        });
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    pub fn order(&mut self, o: Order, b: &mut Board) -> anyhow::Result<()> {
        let at = |s: &Self, name: &str| s.members.iter().position(|m| m.role.name == name);
        match o {
            Order::Start(role) => {
                match self.roles.iter_mut().find(|r| r.name == role.name) {
                    Some(r) if !role.does.is_empty() => r.does.clone_from(&role.does),
                    Some(_) => {}
                    None => self.roles.push(role.clone()),
                }
                if b.table.is_some() && self.members.len() < MOST && !b.sits(&role.name) {
                    let thorough = b.settings.thorough;
                    self.start(role, thorough, SITS_DOWN, b)?;
                }
            }
            Order::TakeOver(all) => {
                for h in all {
                    let c = &h.who;
                    let role = Role::new(&c.name, &c.does).map_err(anyhow::Error::msg)?;
                    if b.table.is_none() || self.members.len() >= MOST || b.sits(&role.name) {
                        continue;
                    }
                    self.start(role, c.thorough, GOES_ON, b)?;
                    b.take_place(&h);
                    if c.paused {
                        self.order(Order::Pause(c.name.clone()), b)?;
                    }
                }
            }
            Order::Pause(name) => {
                if let Some(i) = at(self, &name) {
                    let m = &mut self.members[i];
                    if m.state == State::Works {
                        if let Some(talk) = &mut m.talk {
                            let stop = talk.pause();
                            m.say_all(stop);
                        } else {
                            m.say(&json!({
                                "type": "control_request",
                                "request_id": (format!("pause-{}", self.next)),
                                "request": { "subtype": "interrupt" }
                            }));
                            self.next += 1;
                            m.late += 1;
                        }
                        m.broken_off = true;
                    }
                    (m.state, m.doing) = (State::Paused, String::new());
                }
            }
            Order::GoOn(name) => {
                if let Some(i) = at(self, &name) {
                    let m = &mut self.members[i];
                    let failed = matches!(m.state, State::Failed(_)) && m.to.is_some();
                    if failed || m.state == State::Paused && m.broken_off {
                        m.tell("You were interrupted. Look at the table, and go on with what you were doing.");
                    } else if m.state == State::Paused {
                        m.state = State::Waits;
                    }
                }
            }
            Order::Keep(old, role) => {
                let old = old.unwrap_or_else(|| role.name.clone());
                match self.roles.iter_mut().find(|r| r.name == old) {
                    Some(r) => *r = role,
                    None => self.roles.push(role),
                }
            }
            Order::Forget(name) => {
                self.roles.retain(|r| r.name != name || r.is_first());
                self.order(Order::Stop(name), b)?;
            }
            Order::Model(model) => self.model = model,
            Order::LookForModels => self.look_for_models(),
            Order::EndKeep(name, number) => b.end_keep(&name, number),
            Order::Every(name, number, every) => b.set_every(&name, number, every),
            Order::Stop(name) => {
                if let Some(i) = at(self, &name) {
                    self.members.remove(i);
                    b.dismiss(&name);
                }
            }
        }
        Ok(())
    }

    fn start(
        &mut self,
        role: Role,
        thorough: bool,
        words: &str,
        b: &mut Board,
    ) -> anyhow::Result<()> {
        let found = self.programs.iter().map(|p| p.0);
        let by = one_of(found, b.settings.by);
        let Some((by, program)) = self.programs.iter().find(|p| Some(p.0) == by) else {
            anyhow::bail!("neither Claude Code nor opencode was found");
        };
        let number = self.next;
        self.next += 1;
        let folder = folder(number);
        std::fs::create_dir_all(&folder)?;
        let me = self
            .me
            .clone()
            .context("Denkink does not know where it is")?;
        let first = self.none_with_opencode();
        let (talk, mut command) = match by {
            By::Claude => (None, claude(program, &me, &role, thorough)),
            By::OpenCode => {
                let usual = self.usual.clone().filter(|_| !first);
                let model = self.model.clone().or(usual);
                let talk = opencode::Talk::new(&me, &role, thorough, model, &folder);
                (Some(talk), opencode::command(program, &who(&role), &folder))
            }
        };
        let mut child = alone(&mut command, program, &folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (to, from, errors) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (tell, wake) = (self.tell.clone(), self.wake.clone());
        let (clears, cleared) = channel();
        let end = format!("\"id\":\"{}\"", opencode::END);
        std::thread::spawn(move || {
            // What it complains about is only read if it ends.
            let said = std::thread::spawn(move || {
                let mut last = String::new();
                for l in errors.into_iter().flat_map(|e| BufReader::new(e).lines()) {
                    let Ok(l) = l else { break };
                    if !l.trim().is_empty() {
                        last = l;
                    }
                }
                last
            });
            for l in from.into_iter().flat_map(|f| BufReader::new(f).lines()) {
                let Ok(l) = l else { break };
                if l.contains(&end) {
                    let _ = clears.send(());
                }
                if tell.send(Event::Line(number, l)).is_err() {
                    return;
                }
                wake();
            }
            let _ = tell.send(Event::Gone(number, said.join().unwrap_or_default()));
            wake();
        });
        b.hire(&role.name);
        let mut m = Member {
            number,
            role,
            thorough,
            talk,
            first,
            child,
            to,
            state: State::Works,
            doing: String::new(),
            broken_off: false,
            late: 0,
            keeps: Vec::new(),
            acted: false,
            said: None,
            since: Instant::now(),
            folder,
            leaves: None,
            cleared,
        };
        m.tell(words);
        m.does(STARTS);
        b.agent_does(&m.role.name, m.doing());
        self.members.push(m);
        Ok(())
    }

    /// Hears what they do, and calls those that have something to do. True if the window has to show something else.
    pub fn step(&mut self, b: &mut Board, r: &mut TileRenderer) -> bool {
        let mut new = false;
        while let Ok(e) = self.news.try_recv() {
            new = true;
            let member = |all: &[Member], n: u64| all.iter().position(|m| m.number == n);
            match e {
                Event::Models(Ok((usual, all)), free) => {
                    self.models = Models::There(all.into());
                    if free {
                        self.usual = Some(usual);
                    }
                }
                Event::Models(Err(why), _) => self.models = Models::Failed(why),
                Event::Line(n, line) => {
                    let Some(i) = member(&self.members, n) else {
                        continue;
                    };
                    let m = &mut self.members[i];
                    hear(m, &line);
                    let usual = m.talk.as_mut().and_then(|t| t.usual.take());
                    if let Some(usual) = usual.filter(|_| m.first) {
                        self.usual = Some(usual);
                    }
                }
                Event::Gone(n, why) => {
                    let Some(i) = member(&self.members, n) else {
                        continue;
                    };
                    let m = &mut self.members[i];
                    m.to = None;
                    if !matches!(m.state, State::Failed(_)) {
                        let why = if why.trim().is_empty() {
                            "It has ended by itself.".into()
                        } else {
                            short(&why, 160)
                        };
                        m.state = State::Failed(why);
                    }
                }
            }
        }
        // The table is closed, or it was sent away.
        let before = self.members.len();
        let gone = self.members.iter_mut().filter(|m| !b.sits(&m.role.name));
        gone.for_each(Member::leave);
        self.members.retain(|m| b.sits(&m.role.name));
        new |= self.members.len() != before;
        for m in &mut self.members {
            b.agent_does(&m.role.name, m.doing());
            let keeps = b.keeps_of(&m.role.name);
            if m.keeps != keeps {
                m.keeps = keeps;
                new = true;
            }
        }
        for m in self.members.iter_mut().filter(|m| m.state == State::Waits) {
            if let Some(news) = b.calls_for(&m.role.name, r) {
                m.tell(&format!("Something is new at the table: {news}"));
                // Before the next one is asked whether this one is done.
                b.agent_does(&m.role.name, m.doing());
                new = true;
                continue;
            }
            let whom = b.waits_for(&m.role.name).join(", ");
            let doing = if whom.is_empty() {
                whom
            } else {
                format!("waits for {whom}")
            };
            new |= m.doing != doing;
            m.doing = doing;
        }
        new
    }

    /// Somebody works, so the window has to look again after this time.
    pub fn beats(&self) -> Option<Duration> {
        let works = |m: &Member| m.state == State::Works;
        // What one has said goes away by itself.
        let some = |m: &Member| works(m) || m.is_fresh();
        self.members.iter().any(some).then_some(BEAT)
    }

    pub fn stop_all(&mut self) {
        // All at once, so that the end of the app waits for the slowest only.
        self.members.iter_mut().for_each(Member::leave);
        self.members.clear();
    }
}

fn short(s: &str, most: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= most {
        return s.into();
    }
    let start: String = s.chars().take(most - 1).collect();
    format!("{start}…")
}

/// What one line of its output says about what it does.
fn hear(m: &mut Member, line: &str) {
    let Ok(v) = rune_json::parse_owned(line) else {
        return;
    };
    if let Some(talk) = &mut m.talk {
        use opencode::News;
        let (answers, news) = talk.hear(&v);
        let opened = talk.opened();
        m.say_all(answers);
        match news.filter(|_| m.state == State::Works) {
            Some(News::Uses(tool, input)) => m.uses(&tool, &input),
            Some(News::Thinks) => m.does("thinks"),
            Some(News::Done(said)) => m.done(&said),
            Some(News::Failed(why)) => m.fail(&why),
            None if opened && m.doing == STARTS => m.does("thinks"),
            None => {}
        }
        return;
    }
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    match text(&v, "type").as_str() {
        "assistant" if m.state == State::Works => {
            let parts = v.pointer("/message/content").and_then(Value::as_array);
            for part in parts.unwrap_or_default() {
                if text(part, "type") == "tool_use" {
                    let input = part.get("input").cloned().unwrap_or(Value::Null);
                    m.uses(&text(part, "name"), &input);
                }
            }
        }
        // It has got an answer from a tool and thinks about it.
        "user" if m.state == State::Works => m.does("thinks"),
        "system" if m.doing == STARTS => m.does("thinks"),
        "result" if m.late > 0 => m.late -= 1,
        "result" => {
            let bad = v.get("is_error").and_then(Value::as_bool) == Some(true);
            if m.state == State::Paused {
                return;
            }
            let said = text(&v, "result");
            match (bad, said.is_empty()) {
                (false, _) => m.done(&said),
                (true, false) => m.fail(&said),
                (true, true) => m.fail(&text(&v, "subtype")),
            }
        }
        _ => {}
    }
}

/// Whether something on the table, or what it will do, is different after this.
fn changes(tool: &str) -> bool {
    let own = tool.rsplit("__").next().unwrap_or(tool);
    tool.starts_with("mcp__") && !matches!(own, "table_look" | "image_load")
}

fn doing(tool: &str, input: &Value) -> String {
    let of = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or("");
    let host = |a: &str| {
        let a = a.split_once("://").map_or(a, |a| a.1);
        short(a.split('/').next().unwrap_or(a), 40)
    };
    match tool.rsplit("__").next().unwrap_or(tool) {
        "WebSearch" => format!("searches for “{}”", short(of("query"), 60)),
        "WebFetch" => format!("reads {}", host(of("url"))),
        "table_look" => "looks at the table".into(),
        "wait_for" => "waits for others".into(),
        "keep_doing" | "schedule" => "takes on a task".into(),
        "unschedule" => "ends a task".into(),
        "card_add" => "writes a card".into(),
        "card_change" => "changes a card".into(),
        "card_connect" => "draws an arrow".into(),
        "sketch_add" => "draws".into(),
        "sketch_change" => "changes a drawing".into(),
        "mark" => "marks something".into(),
        "move" => "moves something".into(),
        "card_order" => "puts cards in order".into(),
        "card_remove" => "takes cards away".into(),
        "image_load" => format!("loads an image from {}", host(of("address"))),
        _ => "works".into(),
    }
}

/// Where programs are. The app does not know what a shell knows: started from the Finder, it has a short list of
/// folders only.
fn folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let own = [
        ".local/bin",
        ".claude/local",
        ".opencode/bin",
        ".npm-global/bin",
        ".bun/bin",
        ".volta/bin",
    ];
    let own = own.iter().filter_map(|p| Some(home.as_ref()?.join(p)));
    let all = ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::split_paths(&path).filter(|p| p.is_absolute());
    own.chain(all).chain(path).collect()
}

fn find(program: &str) -> Option<PathBuf> {
    let mut all = folders().into_iter().map(|p| p.join(program));
    all.find(|p| is_program(p))
}

fn is_program(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Where one is started. Nothing is in there, so that it finds nothing of other projects.
fn folder(number: u64) -> PathBuf {
    std::env::temp_dir().join(format!("denkink-crew-{}-{number}", std::process::id()))
}

/// What one is told about itself.
fn who(role: &Role) -> String {
    let mut who = format!("Your name at the table is {}. ", role.name);
    if !role.does.is_empty() {
        who += &format!("What you do there: {} ", role.does);
    }
    who + "What counts is only what you put on the table. Do not explain in between what you are doing."
}

/// How one is started with Claude Code. `me`: this program, which is also the way to the table for it.
fn claude(claude: &Path, me: &Path, role: &Role, thorough: bool) -> Command {
    let way = json!({ "mcpServers": { "denkink": {
        "command": (me.to_string_lossy().into_owned()),
        "args": ["mcp", "--agent", (role.name.as_str()), "--hired"]
    } } });
    // The names stand for the newest model of a kind.
    let (model, effort) = if thorough {
        ("opus", "high")
    } else {
        ("sonnet", "low")
    };
    let mut c = Command::new(claude);
    c.args(["--print", "--verbose"])
        .args(["--input-format", "stream-json"])
        .args(["--output-format", "stream-json"])
        // Nothing but the search and the table. What is not in the list is refused without a question.
        .args([
            "--restricted",
            "--strict-mcp-config",
            "--disable-slash-commands",
        ])
        .args(["--tools", "WebSearch,WebFetch"])
        .args(["--allowedTools", "WebSearch,WebFetch,mcp__denkink__*"])
        .args(["--permission-prompts", "none"])
        .args(["--model", model, "--effort", effort])
        .args(["--no-session-persistence"])
        .arg("--mcp-config")
        .arg(way.to_string())
        .arg("--append-system-prompt")
        .arg(who(role))
        // It uses the plan that the person has signed in with.
        .env_remove("ANTHROPIC_API_KEY");
    c
}

/// It is not a part of what this app was started from.
fn alone<'a>(c: &'a mut Command, program: &Path, folder: &Path) -> &'a mut Command {
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy().into_owned();
        if name.starts_with("CLAUDE_CODE_") || name == "CLAUDECODE" {
            c.env_remove(name);
        }
    }
    // It may need others: opencode looks for Claude Code if the person uses a model from there.
    let system = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(PathBuf::from);
    let own = program.parent().map(Path::to_path_buf);
    let mut all: Vec<PathBuf> = own.into_iter().chain(folders()).chain(system).collect();
    // What cannot be in such a list is left out.
    all.retain(|p| std::env::join_paths([p]).is_ok());
    c.env("PATH", std::env::join_paths(all).unwrap_or_default())
        .current_dir(folder)
}

/// Roles are kept as lines of text.
pub fn read_roles(folder: &Path) -> Vec<Role> {
    let text = std::fs::read_to_string(folder.join("roles")).unwrap_or_default();
    let all: Vec<Role> = text.lines().filter_map(|l| Role::new(l, "").ok()).collect();
    if all.is_empty() { first_roles() } else { all }
}

pub fn save_roles(folder: &Path, all: &[Role]) -> anyhow::Result<()> {
    let line = |r: &Role| format!("{}: {}\n", r.name, r.does.replace('\n', " "));
    let text: String = all.iter().map(line).collect();
    crate::file::write(&folder.join("roles"), text.as_bytes())
}

pub fn read_model(folder: &Path) -> Option<Model> {
    let text = std::fs::read_to_string(folder.join("opencode-model")).ok()?;
    Model::from_line(text.lines().next()?)
}

/// The one that opencode takes by itself is an empty file.
pub fn save_model(folder: &Path, model: Option<&Model>) -> anyhow::Result<()> {
    let text = model.map_or_else(String::new, Model::line);
    crate::file::write(&folder.join("opencode-model"), text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use backend_capsule::TileRenderer;
    use bench_core::camera::Camera;

    /// Stands in for Claude Code: says what it would say, and repeats what it is told.
    const FAKE: &str = r#"#!/bin/sh
printf '%s\n' "$@" > args
echo '{"type":"system","subtype":"init"}'
while read -r line; do
  printf '%s\n' "$line" >> told
  case "$line" in
    *control_request*) echo '{"type":"result","subtype":"error_during_execution","is_error":true}'; continue;;
    *limit*) echo '{"type":"result","subtype":"success","is_error":true,"result":"You have hit your session limit"}'; continue;;
    *nothing*) echo '{"type":"result","subtype":"success","is_error":false,"result":"Kein Budget genannt."}'; continue;;
    *writes*) echo '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"mcp__denkink__card_add","input":{}}]}}'
      echo '{"type":"result","subtype":"success","is_error":false,"result":"Fertig."}'; continue;;
    *slow*) echo '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"WebSearch","input":{"query":"Preise"}}]}}'; continue;;
  esac
  echo '{"type":"result","subtype":"success","is_error":false,"result":""}'
done
"#;

    /// The same for opencode. A turn that is slow goes on until it is broken off.
    const FAKE_OPENCODE: &str = r#"#!/bin/sh
printf '%s\n' "$@" "$OPENCODE_CONFIG_CONTENT" "$OPENCODE_CONFIG_DIR" > args
mode=denkink
[ -e "$(dirname "$0")/old" ] && mode=build
update() { echo "{\"jsonrpc\":\"2.0\",\"method\":\"session/update\",\"params\":{\"sessionId\":\"s1\",\"update\":{$1}}}"; }
result() { echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{$1}}"; }
while read -r line; do
  printf '%s\n' "$line" >> told
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\)[,}].*/\1/p')
  case "$line" in
    *'"initialize"'*) result '"protocolVersion":1';;
    *'"session/new"'*) result '"sessionId":"s1","configOptions":[{"id":"model","currentValue":"a/b","options":[{"value":"a/c","name":"A / C"},{"value":"a/b","name":"A / Bee 2"}]},{"id":"effort","currentValue":"default","options":[{"value":"low","name":"Low"},{"value":"default","name":"Default"}]},{"id":"mode","currentValue":"'$mode'","options":[]}]';;
    *'"gone/x"'*) echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"error\":{\"code\":-32602,\"message\":\"model not found\"}}";;
    *'"a/c"'*) result '"configOptions":[{"id":"effort","currentValue":"default","options":[{"value":"default","name":"Default"}]}]';;
    *'"model"'*) result '"configOptions":[{"id":"effort","currentValue":"default","options":[{"value":"low","name":"Low"},{"value":"default","name":"Default"}]}]';;
    *set_config_option*) result '"configOptions":[]';;
    *session/cancel*) id=$slow; result '"stopReason":"cancelled"';;
    *session/delete*) echo gone >> "$(dirname "$0")/deleted"; echo '{"jsonrpc":"2.0","id":"denkink-end","result":{}}';;
    *limit*) echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"error\":{\"code\":-32603,\"message\":\"Internal error: Usage limit reached\"}}";;
    *slow*) slow=$id
      update '"sessionUpdate":"tool_call","title":"websearch","status":"pending","rawInput":{}'
      update '"sessionUpdate":"tool_call_update","title":"websearch","status":"in_progress","rawInput":{"query":"Preise"}';;
    *nothing*) update '"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Ich sehe nach."}'
      update '"sessionUpdate":"tool_call","title":"denkink_table_look","status":"pending","rawInput":{}'
      update '"sessionUpdate":"tool_call_update","title":"denkink_table_look","status":"in_progress","rawInput":{}'
      update '"sessionUpdate":"tool_call_update","status":"completed"'
      update '"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Kein Budget"}'
      update '"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":" genannt."}'
      result '"stopReason":"end_turn"';;
    *writes*) update '"sessionUpdate":"tool_call_update","title":"denkink_card_add","status":"in_progress","rawInput":{}'
      update '"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Fertig."}'
      result '"stopReason":"end_turn"';;
    *session/prompt*) result '"stopReason":"end_turn"';;
  esac
done
"#;

    fn program(dir: &Path, name: &str, does: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::create_dir_all(dir).unwrap();
        let fake = dir.join(name);
        std::fs::write(&fake, does).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        fake
    }

    #[test]
    fn opencode_is_started_called_paused_and_stopped() {
        use crate::board::Act;
        let dir = std::env::temp_dir().join(format!("denkink-fake-oc-{}", std::process::id()));
        let fake = program(&dir, "opencode", FAKE_OPENCODE);
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 24);
        r.init(400, 300).unwrap();
        r.load(&[]);
        let mut b = Board::new(Camera {
            center: [200.0, 150.0],
            zoom: 1.0,
        });
        b.size = [400.0, 300.0];
        b.act(Act::OpenTable, &mut r).unwrap();
        let mut c = Crew::new(first_roles(), None, Arc::new(|| {}));
        // The other test runs in the same process, and has folders with the same names.
        c.next = 100;
        // Neither of them: nobody can be called.
        c.programs.clear();
        let role = |i: usize| Order::Start(first_roles()[i].clone());
        assert!(!c.seen().able() && c.order(role(0), &mut b).is_err() && c.is_empty());
        // Claude Code is wanted, but only opencode is there.
        c.programs = vec![(By::OpenCode, fake)];
        assert!(c.seen().able() && !c.seen().both());
        assert_eq!(c.seen().by(b.settings.by), By::OpenCode);
        c.order(role(0), &mut b).unwrap();
        let until = |c: &mut Crew, b: &mut Board, r: &mut TileRenderer, s: &str| {
            let from = Instant::now();
            loop {
                c.step(b, r);
                let seen = c.seen().helpers;
                let is = seen.first().map(|h| format!("{:?} {}", h.state, h.doing));
                let is = is.unwrap_or_default();
                if is.trim() == s {
                    return;
                }
                assert!(from.elapsed() < Duration::from_secs(5), "{is} is not {s}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until(&mut c, &mut b, &mut r, "Waits");
        assert_eq!(c.seen().helpers[0].model, "opencode · Bee 2");
        let folder = c.members[0].folder.clone();
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
        let args = read("args");
        let rules = r#""permissions":[{"action":"*","resource":"*","effect":"deny"},{"action":"websearch","#;
        assert!(args.starts_with("acp\n") && args.contains(rules), "{args}");
        assert!(args.contains(&*folder.to_string_lossy()), "{args}");
        // First the model stays what it is, then how long it thinks, and only then it is told something.
        let told = read("told");
        let at = |s: &str| told.find(s).unwrap_or_else(|| panic!("{s} in {told}"));
        assert!(at("--hired") < at(r#""value":"a/b""#));
        assert!(at(r#""value":"a/b""#) < at(r#""value":"low""#));
        assert!(at(r#""value":"low""#) < at("just sat down"));
        c.members[0].tell("slow");
        until(&mut c, &mut b, &mut r, "Works searches for “Preise”");
        // It goes on only after what was broken off is over.
        c.order(Order::Pause("scout".into()), &mut b).unwrap();
        assert_eq!(c.members[0].state, State::Paused);
        c.order(Order::GoOn("scout".into()), &mut b).unwrap();
        until(&mut c, &mut b, &mut r, "Waits");
        assert!(read("told").contains("go on with"));
        c.members[0].tell("nothing");
        until(&mut c, &mut b, &mut r, "Waits");
        let h = c.seen().helpers[0].clone();
        assert_eq!((&*h.said, h.fresh), ("Kein Budget genannt.", true));
        c.members[0].tell("writes");
        until(&mut c, &mut b, &mut r, "Waits");
        assert_eq!(c.seen().helpers[0].said, "");
        c.members[0].tell("limit");
        until(&mut c, &mut b, &mut r, "Failed(\"Usage limit reached\")");
        c.order(Order::GoOn("scout".into()), &mut b).unwrap();
        until(&mut c, &mut b, &mut r, "Waits");
        // It leaves nothing in the list of opencode, also not if the table is closed while it works.
        c.order(Order::Stop("scout".into()), &mut b).unwrap();
        let gone = || std::fs::read_to_string(dir.join("deleted")).unwrap_or_default();
        assert!(c.is_empty() && !folder.exists() && gone() == "gone\n");
        c.order(role(1), &mut b).unwrap();
        until(&mut c, &mut b, &mut r, "Waits");
        c.members[0].tell("slow");
        until(&mut c, &mut b, &mut r, "Works searches for “Preise”");
        b.act(Act::CloseTable, &mut r).unwrap();
        assert!(c.step(&mut b, &mut r) && c.is_empty() && gone() == "gone\ngone\n");
        // One that does not keep to what it may do is not told anything.
        std::fs::write(dir.join("old"), "").unwrap();
        b.act(Act::OpenTable, &mut r).unwrap();
        c.order(role(2), &mut b).unwrap();
        let why = "This opencode does not keep to the table. A newer one may do";
        until(&mut c, &mut b, &mut r, &format!("Failed({why:?})"));
        let folder = c.members[0].folder.clone();
        let told = std::fs::read_to_string(folder.join("told")).unwrap();
        assert!(!told.contains("session/prompt"), "{told}");
        c.stop_all();
        std::fs::remove_file(dir.join("old")).unwrap();
        // It says which models it has, and nothing is left of the question.
        let before = gone().lines().count();
        c.order(Order::LookForModels, &mut b).unwrap();
        assert_eq!(c.seen().models, Models::Looks);
        let from = Instant::now();
        let all = loop {
            c.step(&mut b, &mut r);
            if let Models::There(all) = c.seen().models {
                break all;
            }
            assert!(from.elapsed() < Duration::from_secs(5), "no models");
            std::thread::sleep(Duration::from_millis(5));
        };
        let names: Vec<_> = all.iter().map(Model::parts).collect();
        assert_eq!(names, [("A", "C"), ("A", "Bee 2")]);
        assert_eq!(gone().lines().count(), before + 1);
        assert_eq!(c.usual.as_ref(), Some(&all[1]));
        // The one that is chosen is set before the first words. This one knows no ways to think.
        let model = |c: &mut Crew, b: &mut Board, m: Option<Model>| {
            c.order(Order::Model(m), b).unwrap();
        };
        model(&mut c, &mut b, Some(all[0].clone()));
        c.order(role(0), &mut b).unwrap();
        until(&mut c, &mut b, &mut r, "Waits");
        assert_eq!(c.seen().helpers[0].model, "opencode · C");
        let told = std::fs::read_to_string(c.members[0].folder.join("told")).unwrap();
        assert!(told.contains(r#""value":"a/c""#) && !told.contains(r#""effort""#));
        // Beside it, the next one gets what opencode takes by itself and not the same.
        model(&mut c, &mut b, None);
        c.order(role(1), &mut b).unwrap();
        assert!(c.members[1].talk.as_ref().unwrap().model() == "Bee 2");
        c.stop_all();
        // One that is gone is not replaced by another one in silence, also not at the second try.
        let gone_one = Model {
            id: "gone/x".into(),
            name: "Gone / X".into(),
        };
        model(&mut c, &mut b, Some(gone_one));
        c.step(&mut b, &mut r);
        b.act(Act::CloseTable, &mut r).unwrap();
        b.act(Act::OpenTable, &mut r).unwrap();
        c.order(role(0), &mut b).unwrap();
        let why = "Failed(\"opencode has no X now. Choose another model\")";
        until(&mut c, &mut b, &mut r, why);
        c.order(Order::GoOn("scout".into()), &mut b).unwrap();
        until(&mut c, &mut b, &mut r, why);
        let told = std::fs::read_to_string(c.members[0].folder.join("told")).unwrap();
        assert!(!told.contains("session/prompt"), "{told}");
        c.stop_all();
        b.act(Act::CloseTable, &mut r).unwrap();
        b.act(Act::OpenTable, &mut r).unwrap();
        // With both of them, it is the one that is wanted.
        c.programs
            .insert(0, (By::Claude, program(&dir, "claude", FAKE)));
        assert!(c.seen().both());
        for (i, by) in By::ALL.into_iter().enumerate() {
            b.act(Act::AgentsBy(by), &mut r).unwrap();
            c.order(role(i), &mut b).unwrap();
            let opencode = c.members.last().unwrap().talk.is_some();
            assert_eq!((opencode, c.seen().by(by)), (by == By::OpenCode, by));
        }
        // Somebody hands their table over to one who wants opencode. The one that was paused there is not told
        // anything before it shall go on.
        model(&mut c, &mut b, None);
        let mut all = c.colleagues();
        all.reverse();
        all[0].paused = true;
        let table = b.hand_over(&all).unwrap();
        assert!(c.step(&mut b, &mut r) && c.is_empty());
        let handed = b.open_handed(&table).unwrap();
        c.order(Order::TakeOver(handed), &mut b).unwrap();
        assert!(c.members.len() == 2 && c.members.iter().all(|m| m.talk.is_some()));
        let from = Instant::now();
        while c.members[1].state != State::Waits || !c.members[0].talk.as_ref().unwrap().opened() {
            c.step(&mut b, &mut r);
            assert!(from.elapsed() < Duration::from_secs(5), "{:?}", c.seen());
            std::thread::sleep(Duration::from_millis(5));
        }
        let told =
            |c: &Crew, i: usize| std::fs::read_to_string(c.members[i].folder.join("told")).unwrap();
        assert_eq!(c.members[0].state, State::Paused);
        assert!(!told(&c, 0).contains("session/prompt"), "{}", told(&c, 0));
        assert!(told(&c, 1).contains("session/prompt"));
        c.order(Order::GoOn(all[0].name.clone()), &mut b).unwrap();
        until(&mut c, &mut b, &mut r, "Waits");
        assert!(told(&c, 0).contains("session/prompt"));
        drop(c);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_is_started_called_paused_and_stopped() {
        let dir = std::env::temp_dir().join(format!("denkink-fake-{}", std::process::id()));
        let fake = program(&dir, "claude", FAKE);
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 24);
        r.init(400, 300).unwrap();
        r.load(&[]);
        let mut b = Board::new(Camera {
            center: [200.0, 150.0],
            zoom: 1.0,
        });
        b.size = [400.0, 300.0];
        let mut c = Crew::new(first_roles(), None, Arc::new(|| {}));
        c.programs = vec![(By::Claude, fake)];
        let scout = c.roles[0].clone();
        // Without a table there is nowhere to sit.
        c.order(Order::Start(scout.clone()), &mut b).unwrap();
        assert!(c.is_empty());
        b.act(crate::board::Act::OpenTable, &mut r).unwrap();
        c.order(Order::Start(scout.clone()), &mut b).unwrap();
        c.order(Order::Start(scout), &mut b).unwrap();
        assert_eq!((c.members.len(), b.sits("scout")), (1, true));
        let until = |c: &mut Crew, b: &mut Board, r: &mut TileRenderer, s: &str| {
            let from = Instant::now();
            loop {
                c.step(b, r);
                let seen = c.seen().helpers;
                let is = seen.first().map(|h| format!("{:?} {}", h.state, h.doing));
                let is = is.unwrap_or_default();
                if is.trim() == s {
                    return;
                }
                assert!(from.elapsed() < Duration::from_secs(5), "{is} is not {s}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until(&mut c, &mut b, &mut r, "Waits");
        let folder = c.members[0].folder.clone();
        let args = std::fs::read_to_string(folder.join("args")).unwrap();
        for needed in [
            "--restricted",
            "--strict-mcp-config",
            "WebSearch,WebFetch",
            "--hired",
            "--model\nsonnet\n--effort\nlow",
        ] {
            assert!(args.contains(needed), "{args}");
        }
        for never in ["bypass", "dangerously", "Bash"] {
            assert!(!args.contains(never), "{args}");
        }
        c.members[0].tell("slow");
        until(&mut c, &mut b, &mut r, "Works searches for “Preise”");
        c.order(Order::Pause("scout".into()), &mut b).unwrap();
        until(&mut c, &mut b, &mut r, "Paused");
        c.order(Order::GoOn("scout".into()), &mut b).unwrap();
        until(&mut c, &mut b, &mut r, "Waits");
        let told = std::fs::read_to_string(folder.join("told")).unwrap();
        assert!(
            told.contains("interrupt") && told.contains("go on with"),
            "{told}"
        );
        // Whoever has done nothing says why, and that is shown for a moment.
        c.members[0].tell("nothing");
        until(&mut c, &mut b, &mut r, "Waits");
        let h = c.seen().helpers[0].clone();
        assert_eq!((&*h.said, h.fresh), ("Kein Budget genannt.", true));
        assert!(c.beats().is_some());
        c.members[0].tell("writes");
        until(&mut c, &mut b, &mut r, "Waits");
        let h = c.seen().helpers[0].clone();
        assert_eq!((&*h.said, h.fresh), ("", false));
        // What went wrong is told in its own words.
        c.members[0].tell("limit");
        until(
            &mut c,
            &mut b,
            &mut r,
            "Failed(\"You have hit your session limit\")",
        );
        c.order(Order::GoOn("scout".into()), &mut b).unwrap();
        until(&mut c, &mut b, &mut r, "Waits");
        c.order(Order::Stop("scout".into()), &mut b).unwrap();
        assert!(c.is_empty() && !b.sits("scout") && !folder.exists());
        // A role of one's own is changed, called and forgotten.
        let kim = Role::new("Kim", "sucht").unwrap();
        c.order(Order::Keep(None, kim.clone()), &mut b).unwrap();
        let kim = Role::new("Kim B", "sucht Preise").unwrap();
        let new = Order::Keep(Some("Kim".into()), kim.clone());
        c.order(new, &mut b).unwrap();
        assert_eq!((c.roles.len(), c.roles.last()), (5, Some(&kim)));
        c.order(Order::Start(kim), &mut b).unwrap();
        assert!(b.sits("Kim B"));
        c.order(Order::Forget("Kim B".into()), &mut b).unwrap();
        c.order(Order::Forget("scout".into()), &mut b).unwrap();
        assert!(c.is_empty() && !b.sits("Kim B") && c.roles == first_roles());
        // With the table, everybody goes.
        let role = c.roles[1].clone();
        c.order(Order::Start(role), &mut b).unwrap();
        let mut pid = c.members[0].child.id();
        until(&mut c, &mut b, &mut r, "Waits");
        // Who sits there already stays as it is, the next one thinks longer.
        b.act(crate::board::Act::AgentsThorough(true), &mut r)
            .unwrap();
        assert!(!c.seen().helpers[0].thorough);
        let role = c.roles[2].clone();
        c.order(Order::Start(role), &mut b).unwrap();
        assert!(c.seen().helpers[1].thorough);
        let folder = c.members[1].folder.clone();
        let from = Instant::now();
        while !folder.join("told").exists() {
            assert!(from.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        let args = std::fs::read_to_string(folder.join("args")).unwrap();
        assert!(args.contains("--model\nopus\n--effort\nhigh"), "{args}");
        // Somebody else takes the table over: the same ones, but they start anew, and are not remembered here.
        let mut all = c.colleagues();
        assert_eq!(
            (all.len(), all[0].thorough, all[1].thorough),
            (2, false, true)
        );
        all[0].name = "Kim C".into();
        (all[0].does, all[0].paused) = ("sucht".into(), true);
        b.act(crate::board::Act::CloseTable, &mut r).unwrap();
        assert!(c.step(&mut b, &mut r) && c.is_empty());
        b.act(crate::board::Act::OpenTable, &mut r).unwrap();
        b.hire("Kim C");
        b.hire(&all[1].name);
        let table = b.hand_over(&all).unwrap();
        assert!(b.table.is_none());
        let handed = b.open_handed(&table).unwrap();
        let known = c.roles.clone();
        c.order(Order::TakeOver(handed), &mut b).unwrap();
        assert!(b.sits("Kim C") && b.sits(&all[1].name) && c.roles == known);
        let seen = c.seen().helpers;
        assert_eq!((&seen[0].state, seen[0].thorough), (&State::Paused, false));
        assert!(seen[1].thorough);
        b.act(crate::board::Act::CloseTable, &mut r).unwrap();
        assert!(c.step(&mut b, &mut r) && c.is_empty());
        pid = pid.max(1);
        let alive = Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .stderr(Stdio::null())
            .status();
        assert!(!alive.unwrap().success());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_model_is_kept_and_found() {
        let m = Model {
            id: "openai/gpt-5.6-luna".into(),
            name: "OpenAI / GPT-5.6 Luna".into(),
        };
        let dir = std::env::temp_dir().join(format!("denkink-model-{}", std::process::id()));
        assert_eq!(read_model(&dir), None);
        save_model(&dir, Some(&m)).unwrap();
        assert_eq!(read_model(&dir), Some(m.clone()));
        save_model(&dir, None).unwrap();
        assert_eq!(read_model(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
        for (words, fits) in [
            ("", true),
            ("luna open", true),
            ("gpt-5", true),
            ("sol", false),
        ] {
            assert_eq!(m.fits(words), fits, "{words}");
        }
        // A line for the program if there are two, and one for the model if that can be chosen.
        let (claude, opencode) = (By::Claude, By::OpenCode);
        let both = [claude, opencode];
        let all = [&[][..], &[claude], &[opencode], &both];
        assert_eq!(all.map(|f| choices(f, claude)), [0, 0, 1, 1]);
        assert_eq!(all.map(|f| choices(f, opencode)), [0, 0, 1, 2]);
    }

    #[test]
    fn roles_are_kept() {
        let of = |name: &str, does: &str| Role::new(name, does).map(|r| (r.name, r.does));
        let is = |name: &str, does: &str| Ok((name.to_string(), does.to_string()));
        assert_eq!(of(" @Preisfuchs ", ""), is("Preisfuchs", ""));
        assert_eq!(
            of("Dr. Kim, 2", "prüft\nalles: genau"),
            is("Dr Kim 2", "prüft alles: genau")
        );
        assert_eq!(
            of("Kim: sucht Preise: überall", ""),
            is("Kim", "sucht Preise: überall")
        );
        assert!(of("", "sucht").is_err() && of(" @ ", "").is_err());
        assert!(of("Jemand, der überall nach Preisen sucht", "").is_err());
        assert!(of("Kim", &"a".repeat(1001)).is_err());
        let r = Role::new("Kim", &"ab ".repeat(300)).unwrap();
        let dir = std::env::temp_dir().join(format!("denkink-roles-{}", std::process::id()));
        assert_eq!(read_roles(&dir), first_roles());
        let all = [first_roles(), vec![r]].concat();
        save_roles(&dir, &all).unwrap();
        assert_eq!(read_roles(&dir), all);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
