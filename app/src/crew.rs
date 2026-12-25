//! Agents that Denkink starts itself: with the Claude Code that is installed on this computer, in the background and for as
//! long as the table is open. Denkink has no model of its own and no key.
//!
//! Such an agent has the table and the search in the internet, and nothing else: no commands, no files, no settings of
//! other projects. It is not asked for anything in between, it is called when there is something for it.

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
/// Claude Code takes some seconds before it says anything.
const STARTS: &str = "is starting";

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
    /// What it goes on doing, if the person has asked for that.
    pub keeps: Vec<Keep>,
    /// Why it has done nothing the last time it was called, and whether that is new.
    pub said: String,
    pub fresh: bool,
}

/// What the window knows of all this.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// There is a Claude Code to start them with.
    pub able: bool,
    pub full: bool,
    pub roles: Vec<Role>,
    pub helpers: Vec<Helper>,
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
    /// Remembers a role, in the place of the one with this name.
    Keep(Option<String>, Role),
    /// It leaves the table and is not known any more.
    Forget(String),
    /// Those who sat at the table of somebody else go on here. They are not remembered: they are not from here.
    TakeOver(Vec<Handed>),
}

enum Event {
    /// Of which one, by its number.
    Line(u64, String),
    Gone(u64, String),
}

struct Member {
    number: u64,
    role: Role,
    thorough: bool,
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
}

impl Member {
    fn say(&mut self, v: &Value) {
        let Some(to) = &mut self.to else { return };
        if writeln!(to, "{v}").and_then(|()| to.flush()).is_err() {
            self.to = None;
        }
    }

    fn tell(&mut self, text: &str) {
        self.say(&json!({
            "type": "user",
            "message": { "role": "user", "content": (text) }
        }));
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

    fn end(&mut self) {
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
    claude: Option<PathBuf>,
    /// This program, which is also the way to the table for them.
    me: Option<PathBuf>,
    roles: Vec<Role>,
    members: Vec<Member>,
    next: u64,
    tell: Sender<Event>,
    news: Receiver<Event>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Crew {
    pub fn new(roles: Vec<Role>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tell, news) = channel();
        Self {
            claude: find(),
            me: std::env::current_exe().ok(),
            roles,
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
            able: self.claude.is_some(),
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
                        m.say(&json!({
                            "type": "control_request",
                            "request_id": (format!("pause-{}", self.next)),
                            "request": { "subtype": "interrupt" }
                        }));
                        self.next += 1;
                        m.broken_off = true;
                        m.late += 1;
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
            Order::EndKeep(name, number) => b.end_keep(&name, number),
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
        let Some(claude) = &self.claude else {
            anyhow::bail!("Claude Code was not found");
        };
        let number = self.next;
        self.next += 1;
        // An empty folder, so that it finds nothing of other projects.
        let folder =
            std::env::temp_dir().join(format!("denkink-crew-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let me = self
            .me
            .clone()
            .context("Denkink does not know where it is")?;
        let mut child = command(claude, &me, &role, thorough, &folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (to, from, errors) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (tell, wake) = (self.tell.clone(), self.wake.clone());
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
            let (Event::Line(n, _) | Event::Gone(n, _)) = &e;
            let Some(m) = self.members.iter_mut().find(|m| m.number == *n) else {
                continue;
            };
            match e {
                Event::Line(_, line) => hear(m, &line),
                Event::Gone(_, why) => {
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
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    match text(&v, "type").as_str() {
        "assistant" if m.state == State::Works => {
            let parts = v.pointer("/message/content").and_then(Value::as_array);
            for part in parts.unwrap_or_default() {
                if text(part, "type") == "tool_use" {
                    let input = part.get("input").cloned().unwrap_or(Value::Null);
                    let name = text(part, "name");
                    m.acted |= changes(&name);
                    m.does(&doing(&name, &input));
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
            m.doing.clear();
            m.state = if bad {
                let why = text(&v, "result");
                let why = if why.is_empty() {
                    text(&v, "subtype")
                } else {
                    why
                };
                State::Failed(short(&why, 160))
            } else {
                let said = text(&v, "result");
                if !m.acted && !said.trim().is_empty() {
                    m.said = Some((short(&said.replace('\n', " "), 130), Instant::now()));
                }
                State::Waits
            };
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

/// Where Claude Code is. The app does not know what a shell knows: started from the Finder, it has a short list of
/// folders only.
fn find() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let own = [
        ".local/bin",
        ".claude/local",
        ".npm-global/bin",
        ".bun/bin",
        ".volta/bin",
    ];
    let own = own.map(|p| home.join(p)).into_iter();
    let all = ["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .collect();
    let mut all = own.chain(all).chain(path).map(|p| p.join("claude"));
    all.find(|p| is_program(p))
}

fn is_program(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// How one is started. `me`: this program, which is also the way to the table for it.
fn command(claude: &Path, me: &Path, role: &Role, thorough: bool, folder: &Path) -> Command {
    let way = json!({ "mcpServers": { "denkink": {
        "command": (me.to_string_lossy().into_owned()),
        "args": ["mcp", "--agent", (role.name.as_str()), "--hired"]
    } } });
    let mut who = format!("Your name at the table is {}. ", role.name);
    if !role.does.is_empty() {
        who += &format!("What you do there: {} ", role.does);
    }
    who += "What counts is only what you put on the table. Do not explain in between what you are doing.";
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
        .arg(who)
        .current_dir(folder);
    // It is not a part of what this app was started from, and it uses the plan that the person has signed in with.
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy().into_owned();
        if name.starts_with("CLAUDE_CODE_") || name == "CLAUDECODE" || name == "ANTHROPIC_API_KEY" {
            c.env_remove(name);
        }
    }
    let own = claude.parent().unwrap_or(Path::new("/usr/bin")).display();
    c.env("PATH", format!("{own}:/usr/bin:/bin:/usr/sbin:/sbin"));
    c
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

    #[test]
    fn one_is_started_called_paused_and_stopped() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("denkink-fake-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("claude");
        std::fs::write(&fake, FAKE).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 24);
        r.init(400, 300).unwrap();
        r.load(&[]);
        let mut b = Board::new(Camera {
            center: [200.0, 150.0],
            zoom: 1.0,
        });
        b.size = [400.0, 300.0];
        let mut c = Crew::new(first_roles(), Arc::new(|| {}));
        c.claude = Some(fake);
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
