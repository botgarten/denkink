//! The way in for agents: a socket on this computer that only its owner can use, and only while a table is open.
//! Each line that comes is what an agent asks for, and each line that goes is the answer. The board stays the only
//! one that changes the drawing: a question waits here until a frame, or a wake-up of the window, takes it.

use crate::board::{
    Answer, Board, Call, Marked, New, Shift, Sketch, Style, TextWay, Times, check_name,
    color_named, shape_named,
};
use crate::photo;
use crate::settings::Nib;
use anyhow::ensure;
use backend_capsule::TileRenderer;
use bench_core::Id;
use rune_base64::STANDARD;
use rune_json::{Value, json};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

mod way;
use way::Line;

/// An image has at most so many bytes, and a line that much more.
pub const LARGEST: usize = 10 << 20;
const LONGEST: u64 = (LARGEST as u64) * 4 / 3 + (1 << 16);
/// So long an agent waits for an answer. Then it hears that there is nothing yet, and may ask again.
const PATIENCE: Duration = Duration::from_secs(50);
/// The same for a question that only the person can answer.
const LONG_PATIENCE: Duration = Duration::from_secs(600);

/// Where the socket is. Looks at nothing and changes nothing.
pub fn path() -> Option<PathBuf> {
    Some(in_folder(&crate::system::support()?.join("Denkink")))
}

/// The one that belongs to this folder.
pub fn in_folder(folder: &Path) -> PathBuf {
    way::at(folder)
}

type Reply = Result<Answer, String>;

pub struct Question {
    agent: String,
    call: Call,
    reply: SyncSender<Reply>,
    /// Gone when nobody waits for the answer any more.
    asked: Weak<()>,
}

pub type Questions = Arc<Mutex<Vec<Question>>>;

/// Answers what can be answered now. True if something was done.
pub fn answer(all: &Questions, b: &mut Board, r: &mut TileRenderer) -> bool {
    let mut open = std::mem::take(&mut *all.lock().expect("questions"));
    if open.is_empty() {
        return false;
    }
    let before = open.len();
    open.retain(|q| {
        if q.asked.strong_count() == 0 {
            return false;
        }
        let answer = match b.call(&q.agent, &q.call, r) {
            Ok(None) => return true,
            Ok(Some(a)) => Ok(a),
            Err(e) => Err(e),
        };
        // They may have gone in the meantime.
        let _ = q.reply.try_send(answer);
        false
    });
    let done = open.len() < before;
    let mut new = all.lock().expect("questions");
    open.append(&mut new);
    *new = open;
    done
}

/// The socket. It is gone with this.
pub struct Door {
    path: PathBuf,
    closed: Arc<AtomicBool>,
    /// Lets them in, and has what they come through.
    porter: std::thread::JoinHandle<()>,
}

impl Door {
    /// `wake` is called for every question.
    pub fn open(
        path: PathBuf,
        questions: Questions,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> anyhow::Result<Self> {
        let mut door = way::Door::open(&path)?;
        let closed = Arc::new(AtomicBool::new(false));
        let (is_closed, wake) = (closed.clone(), Arc::new(wake));
        let porter = std::thread::spawn(move || {
            loop {
                let agent = door.next();
                if is_closed.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(agent) = agent else {
                    // Not again at once, whatever it is that does not work.
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                };
                let (questions, wake) = (questions.clone(), wake.clone());
                std::thread::spawn(move || {
                    if let Err(e) = talk(agent, &questions, &*wake) {
                        eprintln!("an agent left: {e:#}");
                    }
                });
            }
        });
        Ok(Self {
            path,
            closed,
            porter,
        })
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        // Whoever waits for the next one wakes up and leaves.
        let _ = Line::to(&self.path);
        // A pipe is there as long as somebody has it, and a table that is opened again at once would find it taken.
        let from = Instant::now();
        while cfg!(windows) && !self.porter.is_finished() && from.elapsed().as_millis() < 500 {
            std::thread::sleep(Duration::from_millis(1));
        }
        way::Door::forget(&self.path);
    }
}

/// Answers one agent, line by line, until it leaves.
fn talk(s: Line, questions: &Questions, wake: &dyn Fn()) -> anyhow::Result<()> {
    let mut out = s.another()?;
    let mut lines = BufReader::new(s);
    loop {
        let mut line = String::new();
        let n = (&mut lines).take(LONGEST).read_line(&mut line)?;
        if n == 0 {
            return Ok(());
        }
        ensure!(line.ends_with('\n'), "a line is too long");
        let answer = ask(&line, questions, wake);
        let v = answer.unwrap_or_else(|e| json!({ "error": (e) }));
        writeln!(out, "{v}")?;
    }
}

fn ask(line: &str, questions: &Questions, wake: &dyn Fn()) -> Result<Value, String> {
    let v: Value = rune_json::parse_owned(line).map_err(|e| format!("not JSON: {e}"))?;
    let agent = v.get("agent").and_then(Value::as_str).unwrap_or("");
    check_name(agent)?;
    let tool = v.get("tool").and_then(Value::as_str).unwrap_or("");
    let call = read(tool, v.get("arguments").unwrap_or(&Value::Null))?;
    let waits = matches!(call, Call::Wait);
    let patience = if matches!(call, Call::MayLoad(_)) {
        LONG_PATIENCE
    } else {
        PATIENCE
    };
    let put = |call: Call| {
        let (reply, answer) = sync_channel(1);
        let here = Arc::new(());
        questions.lock().expect("questions").push(Question {
            agent: agent.into(),
            call,
            reply,
            asked: Arc::downgrade(&here),
        });
        wake();
        (here, answer)
    };
    let (_here, answer) = put(call);
    let a = match answer.recv_timeout(patience) {
        Ok(a) => a?,
        Err(RecvTimeoutError::Timeout) if waits => {
            let (_here, answer) = put(Call::Here);
            let answer = answer.recv_timeout(Duration::from_secs(2));
            let v = answer.ok().and_then(Result::ok).map(|a| a.json);
            let v = v.unwrap_or(json!({ "nothing_new": true }));
            return Ok(json!({ "answer": (v) }));
        }
        Err(RecvTimeoutError::Timeout) => {
            return Err("The person has not let you sit down yet, or their computer rests. Ask again in a moment.".into());
        }
        Err(RecvTimeoutError::Disconnected) => return Err("The table was closed.".into()),
    };
    let mut v = json!({ "answer": (a.json) });
    if let Some(paint) = a.paint {
        let png = paint().and_then(|([w, h], px)| photo::encode(&px, w, h));
        let png = png.map_err(|e| format!("no picture: {e:#}"))?;
        if let Value::Object(all) = &mut v {
            all.push(("png".into(), STANDARD.encode(png).into()));
        }
    }
    Ok(v)
}

fn id(v: &Value) -> Result<Id, String> {
    let read = |s: &str| {
        let (who, n) = s.split_once('.')?;
        Some(Id {
            who: who.parse().ok()?,
            n: n.parse().ok()?,
        })
    };
    let s = v.as_str().unwrap_or("");
    read(s).ok_or_else(|| format!("\"{s}\" is no id. table_look tells the ids."))
}

/// What the arguments of a tool say.
pub fn read(tool: &str, v: &Value) -> Result<Call, String> {
    let text = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    let some = |key: &str| text(key).unwrap_or_default();
    let one = |key: &str| v.get(key).filter(|v| !v.is_null()).map(id).transpose();
    let must = |key: &str| one(key)?.ok_or_else(|| format!("\"{key}\" is missing."));
    let ids = |v: Option<&Value>| -> Result<Vec<Id>, String> {
        let all = v.and_then(Value::as_array).unwrap_or_default();
        all.iter().map(id).collect()
    };
    let color = || {
        let c = text("color");
        c.map(|c| color_named(&c, Nib::Pen)).transpose()
    };
    Ok(match tool {
        "table_look" => Call::Look {
            picture: v.get("picture").and_then(Value::as_bool) == Some(true),
            around: one("around")?,
        },
        "table_wait" => Call::Wait,
        "schedule" => {
            let number = |key: &str| v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite());
            Call::Schedule(Times {
                task: some("task"),
                every: number("every_seconds"),
                first: number("first_in_seconds"),
                times: number("times").map(|t| t.max(1.0) as usize),
            })
        }
        "unschedule" => {
            let number = v.get("number").and_then(Value::as_f64);
            Call::Unschedule(number.map(|n| n as u32))
        }
        "keep_doing" => Call::KeepDoing(some("task")),
        "wait_for" => {
            let all = v.get("agents").and_then(Value::as_array);
            let all = all.unwrap_or_default().iter().filter_map(Value::as_str);
            Call::WaitFor(all.map(String::from).collect())
        }
        "image_load" => Call::MayLoad(some("address")),
        "card_add" => Call::Add(New {
            title: some("title"),
            text: some("text"),
            source: some("source"),
            on: one("on")?,
            near: one("near")?,
            image: match text("image") {
                Some(i) => Some(image(&i)?),
                None => None,
            },
            color: color()?,
        }),
        "sketch_add" => Call::Sketch(Sketch::read(v, one("near")?, one("on")?)?),
        "sketch_change" => Call::Redraw(must("id")?, Sketch::read(v, None, None)?),
        "mark" => Call::Mark(Marked::read(v, ids(v.get("ids"))?)?),
        "card_change" => Call::Change {
            id: must("id")?,
            title: text("title"),
            text: text("text"),
            source: text("source"),
            color: color()?,
        },
        "card_connect" => Call::Connect {
            from: must("from")?,
            to: must("to")?,
            word: some("word"),
            bend: v
                .get("bend")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .clamp(-1.0, 1.0),
        },
        "card_order" => {
            let groups = v.get("groups").and_then(Value::as_array);
            let group = |g: &Value| -> Result<(String, Vec<Id>), String> {
                let name = g.get("heading").and_then(Value::as_str).unwrap_or("");
                Ok((name.into(), ids(g.get("cards"))?))
            };
            let groups: Result<_, String> = groups.unwrap_or_default().iter().map(group).collect();
            Call::Order(groups?)
        }
        "move" => {
            let to = v.get("to").and_then(Value::as_array).unwrap_or_default();
            let to: Vec<f64> = to.iter().filter_map(Value::as_f64).collect();
            let scale = v.get("scale").and_then(Value::as_f64).unwrap_or(1.0);
            Call::Shift(Shift {
                ids: ids(v.get("ids"))?,
                near: one("near")?,
                to: match to[..] {
                    [x, y] => Some([x / 100.0, y / 100.0]),
                    [] => None,
                    _ => {
                        return Err(
                            "\"to\" is [percent from the left, percent from the top].".into()
                        );
                    }
                },
                scale: if scale.is_finite() {
                    scale.clamp(0.1, 10.0)
                } else {
                    1.0
                },
            })
        }
        "text_style" => Call::Style(style(must("id")?, one("along")?, v)?),
        "card_remove" => Call::Remove(ids(v.get("ids"))?),
        _ => return Err(format!("There is no tool {tool}.")),
    })
}

/// The form of a text, and the colors of its words.
fn style(id: Id, along: Option<Id>, v: &Value) -> Result<Style, String> {
    const POINTS: usize = 400;
    const PARTS: usize = 40;
    let list = |key: &str| v.get(key).and_then(Value::as_array);
    let mut ways = Vec::new();
    if let Some(name) = v.get("form").filter(|v| !v.is_null()) {
        let name = name.as_str().unwrap_or("");
        let shape = shape_named(name);
        ways.push(TextWay::Shape(shape.ok_or_else(|| {
            format!("There is no form \"{name}\". It is straight, arc, wave, circle or spiral.")
        })?));
    }
    ways.extend(along.map(TextWay::Along));
    if let Some(points) = list("line") {
        let point = |p: &Value| match p.as_array()? {
            [x, y] => Some([x.as_f64()?, y.as_f64()?]),
            _ => None,
        };
        let points: Option<Vec<[f64; 2]>> = points.iter().map(point).collect();
        let good = points.filter(|p| {
            let fits = p.iter().flatten().all(|v| v.abs() < 1e5);
            fits && (2..=POINTS).contains(&p.len())
        });
        let good =
            good.ok_or_else(|| format!("\"line\" is [[x, y], ...], with 2 to {POINTS} points."))?;
        ways.push(TextWay::Path(good));
    }
    if ways.len() > 1 {
        return Err("Only one of form, along and line.".into());
    }
    let part = |p: &Value| -> Result<(String, [u8; 4]), String> {
        let text = |key: &str| p.get(key).and_then(Value::as_str).unwrap_or("").trim();
        if text("words").is_empty() {
            return Err("Each part of \"colors\" has words and a color.".into());
        }
        Ok((text("words").into(), color_named(text("color"), Nib::Pen)?))
    };
    let parts = list("colors").unwrap_or_default();
    if parts.len() > PARTS {
        return Err(format!("At most {PARTS} parts at once."));
    }
    let paint: Result<_, String> = parts.iter().map(part).collect();
    Ok(Style {
        id,
        way: ways.pop(),
        paint: paint?,
    })
}

/// Here it is the file itself as base64. Reading it takes longer than a frame, but this is a thread of its own.
fn image(s: &str) -> Result<Arc<bench_core::ImageData>, String> {
    let file = STANDARD.decode(s).map_err(|e| format!("the image: {e}"))?;
    if file.len() > LARGEST {
        return Err("The image is larger than 10 MB.".into());
    }
    photo::read(file).map_err(|e| format!("the image: {e:#}"))
}

/// One question and its answer, from another program.
pub fn call(path: &Path, line: &Value) -> anyhow::Result<Value> {
    let mut s = Line::to(path)?;
    writeln!(s, "{line}")?;
    let mut answer = String::new();
    BufReader::new(s).read_line(&mut answer)?;
    ensure!(!answer.is_empty(), "the table was closed");
    rune_json::parse_owned(&answer).map_err(|e| anyhow::anyhow!("not JSON: {e}"))
}
