//! The talk with opencode, the other program besides Claude Code that agents can be started with. It speaks the Agent
//! Client Protocol: one JSON-RPC message in each line, both ways. `opencode acp` has a server of its own, so what is
//! set here holds for this agent only and not for the opencode that the person uses.

use super::{LEAVES, Role, alone, short};
use crate::thinking::How;
use rune_json::{Value, json};
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// What it may do is in there, and it is called like this in opencode as well.
const AGENT: &str = "denkink";
/// Of the message that ends it.
pub const END: &str = "denkink-end";

/// It has to tell its models within this time.
const TELLS: Duration = Duration::from_secs(20);

/// What the program has said, as far as it matters at the table.
#[derive(Debug, PartialEq)]
pub enum News {
    /// Uses a tool, called as Claude Code calls it.
    Uses(String, Value),
    Thinks,
    /// Its turn is over, with what it has said at the end.
    Done(String),
    Failed(String),
}

pub struct Talk {
    folder: String,
    /// The way to the table, for the program.
    way: Value,
    effort: &'static str,
    /// How hard the model thinks here. Empty: it is not known yet, or the model has nothing to choose.
    thinks: String,
    /// The number of the last message.
    last: u64,
    /// An answer to this one is needed before it goes on, and what it is about.
    opening: Option<(u64, Step)>,
    session: Option<String>,
    /// The model that it gets, and whether the person has chosen it here. Then it is that one or none.
    model: Model,
    chosen: bool,
    /// All is set, and it can be told something.
    ready: bool,
    /// The turn that goes on, and whether it was broken off.
    turn: Option<u64>,
    broken_off: bool,
    waiting: Option<String>,
    said: String,
    /// The model that opencode would have taken by itself, once that is known.
    pub usual: Option<Model>,
}

/// What is done before the first words, one after the other.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Session,
    Model,
    Effort,
}

/// One that opencode knows, by its own name for it and by the one for people: `Provider / Model`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub name: String,
}

impl Model {
    /// Who offers it, and what it is called there.
    pub fn parts(&self) -> (&str, &str) {
        self.name.split_once(" / ").unwrap_or(("", &self.name))
    }

    /// Whether all words are somewhere in its names.
    pub fn fits(&self, words: &str) -> bool {
        let all = format!("{} {}", self.name, self.id).to_lowercase();
        let words = words.to_lowercase();
        words.split_whitespace().all(|w| all.contains(w))
    }

    pub fn line(&self) -> String {
        format!("{}\t{}\n", self.id, self.name.replace(['\t', '\n'], " "))
    }

    pub fn from_line(line: &str) -> Option<Self> {
        let (id, name) = line.trim_end().split_once('\t')?;
        let is = !id.is_empty() && !name.is_empty();
        is.then(|| Self {
            id: id.into(),
            name: name.into(),
        })
    }
}

/// The options that a session has, as an answer tells them.
struct Options<'a>(&'a [Value]);

impl<'a> Options<'a> {
    fn of(answer: &'a Value) -> Self {
        let all = answer.pointer("/result/configOptions");
        Self(all.and_then(Value::as_array).unwrap_or_default())
    }

    fn now(&self, id: &str) -> &'a str {
        let one = self.0.iter().find(|o| text(o, "/id") == id);
        one.map_or("", |o| text(o, "/currentValue"))
    }

    fn choices(&self, id: &str) -> &'a [Value] {
        let one = self.0.iter().find(|o| text(o, "/id") == id);
        let all = one.and_then(|o| o.get("options"));
        all.and_then(Value::as_array).unwrap_or_default()
    }

    fn models(&self) -> Vec<Model> {
        let one = |c: &Value| Model {
            id: text(c, "/value").into(),
            name: text(c, "/name").into(),
        };
        self.choices("model").iter().map(one).collect()
    }

    fn model(&self) -> Model {
        let id = self.now("model");
        let known = self.models().into_iter().find(|m| m.id == id);
        known.unwrap_or_else(|| Model {
            id: id.into(),
            name: id.into(),
        })
    }
}

fn text<'a>(v: &'a Value, way: &str) -> &'a str {
    v.pointer(way).and_then(Value::as_str).unwrap_or("")
}

impl Talk {
    /// `model`: none is the one that opencode takes by itself.
    pub fn new(
        me: &Path,
        role: &Role,
        thorough: bool,
        model: Option<Model>,
        folder: &Path,
    ) -> Self {
        Self {
            chosen: model.is_some(),
            model: model.unwrap_or_default(),
            ready: false,
            usual: None,
            folder: folder.to_string_lossy().into_owned(),
            way: json!([{
                "name": "denkink",
                "command": (me.to_string_lossy().into_owned()),
                "args": ["mcp", "--agent", (role.name.as_str()), "--hired"],
                "env": []
            }]),
            effort: if thorough { "high" } else { "low" },
            thinks: String::new(),
            last: 0,
            opening: None,
            session: None,
            turn: None,
            broken_off: false,
            waiting: None,
            said: String::new(),
        }
    }

    /// What the model is called. Empty: not known yet.
    pub fn model(&self) -> String {
        short(self.model.parts().1, 24)
    }

    /// The model and how hard it thinks, once all of that is set.
    pub fn how(&self) -> Option<How> {
        self.ready.then(|| How {
            model: self.model.parts().1.into(),
            effort: self.thinks.clone(),
        })
    }

    pub fn opened(&self) -> bool {
        self.session.is_some()
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.last += 1;
        json!({ "jsonrpc": "2.0", "id": (self.last), "method": (method), "params": (params) })
    }

    /// What has to be sent so that it hears this, now or as soon as it can.
    pub fn tell(&mut self, words: &str) -> Vec<Value> {
        self.waiting = Some(words.into());
        if self.session.is_some() {
            return self.go_on();
        }
        if self.opening.is_some() {
            return Vec::new();
        }
        let [hello, new] = open(&self.folder, self.way.clone());
        let hello = self.ask(hello.0, hello.1);
        let new = self.ask(new.0, new.1);
        self.opening = Some((self.last, Step::Session));
        vec![hello, new]
    }

    fn set(&mut self, session: &str, step: Step, option: &str, value: &str) -> Value {
        let set = json!({ "sessionId": (session), "configId": (option), "value": (value) });
        let set = self.ask("session/set_config_option", set);
        self.opening = Some((self.last, step));
        set
    }

    /// The next message, if nothing has to be waited for.
    fn go_on(&mut self) -> Vec<Value> {
        let Some(session) = self.session.clone() else {
            return Vec::new();
        };
        if self.opening.is_some() || self.turn.is_some() {
            return Vec::new();
        }
        if !self.ready {
            // Also if it is the one that it has already. Otherwise the session goes along when another model is
            // chosen elsewhere.
            let model = self.model.id.clone();
            return vec![self.set(&session, Step::Model, "model", &model)];
        }
        let Some(words) = self.waiting.take() else {
            return Vec::new();
        };
        self.said.clear();
        let prompt = json!([{ "type": "text", "text": (words) }]);
        let prompt = json!({ "sessionId": (session), "prompt": (prompt) });
        let prompt = self.ask("session/prompt", prompt);
        self.turn = Some(self.last);
        vec![prompt]
    }

    pub fn pause(&mut self) -> Vec<Value> {
        self.waiting = None;
        let (Some(_), Some(session)) = (self.turn, &self.session) else {
            return Vec::new();
        };
        self.broken_off = true;
        let which = json!({ "sessionId": (session.as_str()) });
        vec![json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": (which) })]
    }

    /// Takes the talk out of the list that the person has in opencode. Empty: there is none.
    pub fn end(&mut self) -> Vec<Value> {
        let mut all = self.pause();
        if let Some(session) = self.session.take() {
            let which = json!({ "sessionId": (session) });
            all.push(json!({ "jsonrpc": "2.0", "id": (END), "method": "session/delete", "params": (which) }));
        }
        all
    }

    /// What one line of it says, and what has to be sent then.
    pub fn hear(&mut self, v: &Value) -> (Vec<Value>, Option<News>) {
        let id = v.get("id").and_then(Value::as_u64);
        match text(v, "/method") {
            "" => {}
            "session/update" => return (Vec::new(), self.update(v)),
            // It asks for something. All that is allowed is allowed from the start.
            _ => {
                let answer = v.get("id").map(|id| {
                    let no = json!({ "code": (-32601), "message": "Not here" });
                    json!({ "jsonrpc": "2.0", "id": (id.clone()), "error": (no) })
                });
                return (answer.into_iter().collect(), None);
            }
        }
        let wrong = v.get("error").map(|_| {
            let why = text(v, "/error/message");
            let why = why.strip_prefix("Internal error: ").unwrap_or(why);
            let why = if why.is_empty() {
                "opencode has failed"
            } else {
                why
            };
            short(why, 160)
        });
        if let Some((_, step)) = self.opening.filter(|o| Some(o.0) == id) {
            self.opening = None;
            return match self.next(step, v, wrong) {
                Ok(all) => (all, None),
                Err(why) => (Vec::new(), Some(News::Failed(why))),
            };
        }
        if id.is_none() || id != self.turn {
            return (Vec::new(), None);
        }
        self.turn = None;
        if std::mem::take(&mut self.broken_off) {
            return (self.go_on(), None);
        }
        let news = match (wrong, text(v, "/result/stopReason")) {
            (Some(why), _) => News::Failed(why),
            (None, "end_turn" | "cancelled") => News::Done(std::mem::take(&mut self.said)),
            (None, why) => News::Failed(format!("It has stopped: {}", why.replace('_', " "))),
        };
        (Vec::new(), Some(news))
    }

    /// One step is done. Err: it cannot go on, in words for the person.
    fn next(&mut self, step: Step, v: &Value, wrong: Option<String>) -> Result<Vec<Value>, String> {
        let options = Options::of(v);
        match step {
            Step::Session => {
                if let Some(why) = wrong {
                    return Err(why);
                }
                // Otherwise it could do everything that opencode can.
                if options.now("mode") != AGENT {
                    return Err(
                        "This opencode does not keep to the table. A newer one may do".into(),
                    );
                }
                let session = text(v, "/result/sessionId");
                if session.is_empty() {
                    return Err("opencode has not opened a session".into());
                }
                let usual = options.model();
                if !self.chosen {
                    self.model = usual.clone();
                }
                self.usual = Some(usual);
                self.session = Some(session.into());
            }
            Step::Model => {
                if wrong.is_some() && self.chosen {
                    let name = self.model();
                    return Err(format!("opencode has no {name} now. Choose another model"));
                }
                self.thinks = options.now("effort").into();
                // Each model has its own ways to think, and some have none.
                let mut ways = options.choices("effort").iter();
                if ways.any(|c| text(c, "/value") == self.effort) {
                    let session = self.session.clone().unwrap_or_default();
                    return Ok(vec![self.set(
                        &session,
                        Step::Effort,
                        "effort",
                        self.effort,
                    )]);
                }
                self.ready = true;
            }
            // If it does not take that, it stays as it was.
            Step::Effort => {
                if wrong.is_none() {
                    self.thinks = self.effort.into();
                }
                self.ready = true;
            }
        }
        Ok(self.go_on())
    }

    fn update(&mut self, v: &Value) -> Option<News> {
        self.turn?;
        let v = v.pointer("/params/update")?;
        match text(v, "/sessionUpdate") {
            "agent_message_chunk" => self.said += text(v, "/content/text"),
            // Only what it says after the last tool is its end.
            "tool_call" => self.said.clear(),
            "tool_call_update" => match text(v, "/status") {
                "in_progress" => {
                    let input = v.get("rawInput").cloned().unwrap_or(Value::Null);
                    return Some(News::Uses(tool(text(v, "/title")), input));
                }
                "completed" | "failed" => return Some(News::Thinks),
                _ => {}
            },
            _ => {}
        }
        None
    }
}

/// What opens a session.
fn open(folder: &str, way: Value) -> [(&'static str, Value); 2] {
    let hello = json!({ "protocolVersion": 1, "clientCapabilities": {} });
    let new = json!({ "cwd": (folder), "mcpServers": (way) });
    [("initialize", hello), ("session/new", new)]
}

/// The model that it takes by itself, and all that it has. It says that only in a session, which is deleted again.
/// Takes a second or more, so nobody should wait for it.
pub fn models(opencode: &Path, folder: &Path) -> anyhow::Result<(Model, Vec<Model>)> {
    std::fs::create_dir_all(folder)?;
    let mut child = alone(&mut command(opencode, "", folder), opencode, folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let (to, from) = (child.stdin.take(), child.stdout.take());
    let (tell, lines) = channel();
    std::thread::spawn(move || {
        let lines = from.into_iter().flat_map(|f| BufReader::new(f).lines());
        for l in lines.map_while(Result::ok) {
            if tell.send(l).is_err() {
                return;
            }
        }
    });
    // The answer to one message, if it comes in time.
    let answer = |id: Value, most: Duration| {
        let end = Instant::now() + most;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let line = lines.recv_timeout(left).ok()?;
            let v = rune_json::parse_owned(&line).ok();
            if let Some(v) = v.filter(|v| v.get("id") == Some(&id)) {
                return Some(v);
            }
        }
    };
    let ask = || {
        let mut to = to.as_ref()?;
        for (i, (method, params)) in open(&folder.to_string_lossy(), json!([]))
            .into_iter()
            .enumerate()
        {
            let i = i as u64;
            let v = json!({ "jsonrpc": "2.0", "id": (i), "method": (method), "params": (params) });
            writeln!(to, "{v}").ok()?;
        }
        let v = answer(json!(1), TELLS)?;
        let session = text(&v, "/result/sessionId");
        if !session.is_empty() {
            let which = json!({ "sessionId": (session) });
            let end = json!({ "jsonrpc": "2.0", "id": (END), "method": "session/delete", "params": (which) });
            writeln!(to, "{end}").ok()?;
            answer(json!((END)), LEAVES);
        }
        Some(v)
    };
    let said = ask();
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(folder);
    let said = said.ok_or_else(|| anyhow::anyhow!("opencode does not answer"))?;
    let options = Options::of(&said);
    let all = options.models();
    anyhow::ensure!(!all.is_empty(), "opencode has no models");
    Ok((options.model(), all))
}

fn tool(name: &str) -> String {
    match name {
        "websearch" => "WebSearch".into(),
        "webfetch" => "WebFetch".into(),
        _ => match name.strip_prefix("denkink_") {
            Some(own) => format!("mcp__denkink__{own}"),
            None => name.into(),
        },
    }
}

/// Which models there are, and how to get to them, is in here.
fn settings_of_the_person() -> Option<PathBuf> {
    let set = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let set = set.filter(|p| p.is_absolute());
    let folder = set.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    let names = ["opencode.jsonc", "opencode.json", "config.json"];
    let mut all = names.map(|n| folder.join("opencode").join(n)).into_iter();
    all.find(|p| p.is_file())
}

/// How it is started. In `folder` there is nothing.
pub fn command(opencode: &Path, about: &str, folder: &Path) -> Command {
    // Nothing but the search and the table. The last rule that fits counts.
    let rule = |action: &str, effect: &str| json!({ "action": (action), "resource": "*", "effect": (effect) });
    let rules = Value::Array(vec![
        rule("*", "deny"),
        rule("websearch", "allow"),
        rule("webfetch", "allow"),
        rule("denkink_*", "allow"),
    ]);
    let agent = json!({ "mode": "primary", "system": (about), "permissions": (rules) });
    let own = json!({
        "agents": { "denkink": (agent) },
        "default_agent": (AGENT),
        "share": "disabled"
    });
    let mut c = Command::new(opencode);
    c.arg("acp")
        .env("OPENCODE_CONFIG_CONTENT", own.to_string())
        // Its rules, skills and plugins stay out, and so do those of Claude Code.
        .env("OPENCODE_CONFIG_DIR", folder)
        .env("OPENCODE_DISABLE_CLAUDE_CODE", "1")
        .env("OPENCODE_DISABLE_AUTOUPDATE", "1");
    if let (None, Some(path)) = (
        std::env::var_os("OPENCODE_CONFIG"),
        settings_of_the_person(),
    ) {
        c.env("OPENCODE_CONFIG", path);
    }
    c
}
