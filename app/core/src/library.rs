//! What is written in the drawings that are not open, for the search, and a look at it. Another thread
//! reads them, and remembers what it has read until a file changes.

use crate::file::{self, Document};
use crate::picture::{Gpu, Small};
use crate::search::{Entry, Kind};
use crate::store;
use anyhow::Context as _;
use backend_capsule::{Drawn, Shot};
use bench_core::{Id, Stroke, Text, deep::Place};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

/// Another drawing.
#[derive(Debug, PartialEq)]
pub struct Source {
    pub path: PathBuf,
    pub name: String,
    /// Its name as the search sees it.
    pub plain: String,
}

/// Where something is in another drawing.
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    /// The drawing itself.
    Whole,
    Place(usize),
    Layer(Id),
    /// Where the text begins, as in `Text`.
    Text(Place, [f32; 2]),
}

/// Letters are this high in a look at a text, in points, unless it is too large for that.
const LETTERS: f64 = 17.0;
/// Around what is looked at, in points.
const ROOM: f64 = 24.0;
/// Whoever waits for many drawings sees what has been read so far this often.
const NEWS: Duration = Duration::from_millis(100);

/// The texts of a drawing, each with its strokes: they share its content.
pub fn texts<'a>(strokes: impl Iterator<Item = &'a Stroke>) -> Vec<(Vec<usize>, &'a Text)> {
    let mut known: HashMap<(Id, usize), usize> = HashMap::new();
    let mut found: Vec<(Vec<usize>, &Text)> = Vec::new();
    for (i, s) in strokes.enumerate() {
        let e = s.extra();
        let Some(t) = &e.text else { continue };
        let same = (e.group, t.content.as_ptr() as usize);
        let at = *known.entry(same).or_insert_with(|| {
            found.push((Vec::new(), t));
            found.len() - 1
        });
        found[at].0.push(i);
    }
    found
}

/// Nobody gave it this name.
fn is_number(name: &str, what: &str) -> bool {
    let rest = name.strip_prefix(what).and_then(|n| n.strip_prefix(' '));
    rest.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
}

/// What can be found in a drawing, without its own name.
fn finds(d: &Document, source: &Arc<Source>) -> Vec<Arc<Entry>> {
    let one = |spot: Spot, name: String, hidden: bool| {
        Arc::new(Entry::new(Kind::Far(source.clone(), spot), name, hidden))
    };
    let marks = d.doc.marks.iter().enumerate();
    let marks = marks.filter(|(_, m)| !is_number(&m.name, "Place"));
    let marks = marks.map(|(i, m)| one(Spot::Place(i), m.name.clone(), false));
    let layers = d.doc.layers.iter().rev();
    let layers = layers.filter(|l| !is_number(&l.name, "Layer"));
    let layers = layers.map(|l| one(Spot::Layer(l.id), l.name.clone(), !l.visible));
    // The newest first.
    let texts = texts(d.strokes.iter().map(|s| &s.1)).into_iter().rev();
    let texts = texts.map(|(strokes, t)| {
        let (place, s) = &d.strokes[strokes[0]];
        let hidden = !d.doc.is_visible(s.extra().layer);
        one(
            Spot::Text(place.clone(), t.at),
            t.content.to_string(),
            hidden,
        )
    });
    marks.chain(layers).chain(texts).collect()
}

/// A picture that somebody waits for.
pub struct Glance {
    /// On dark paper.
    pub dark: bool,
    pub source: Arc<Source>,
    pub spot: Spot,
    /// Points.
    pub size: [f64; 2],
    /// How much smaller that is than the window.
    pub share: f64,
    /// Pixels per point.
    pub scale: f64,
    pub gpu: Gpu,
}

enum Ask {
    /// All drawings of this folder but the one that is open.
    List(PathBuf, PathBuf),
    Look(Box<Glance>),
    /// Nobody looks at anything anymore.
    Rest,
}

pub enum News {
    /// What there is. True: there is more to come.
    Found(Vec<Arc<Entry>>, bool),
    Picture(Arc<Source>, Spot, Option<Small>),
}

/// The drawing that was looked at last, as it was at that time.
struct Opened {
    path: PathBuf,
    changed: SystemTime,
    drawing: Document,
}

struct Known {
    changed: SystemTime,
    /// First the drawing itself.
    entries: Vec<Arc<Entry>>,
}

#[derive(Default)]
struct Reader {
    known: HashMap<PathBuf, Known>,
    opened: Option<Opened>,
}

impl Reader {
    /// `tell` is false when nobody listens anymore.
    fn list(&mut self, folder: &Path, open: &Path, tell: &impl Fn(News) -> bool) {
        let mut all = store::all(folder);
        all.retain(|i| i.path != open);
        self.known
            .retain(|p, _| p == open || all.iter().any(|i| i.path == *p));
        let mut missing = Vec::new();
        for i in &all {
            if self
                .known
                .get(&i.path)
                .is_some_and(|k| k.changed == i.changed)
            {
                continue;
            }
            let name = crate::store::title_of(&i.path);
            let source = Arc::new(Source {
                path: i.path.clone(),
                plain: crate::search::plain(&name),
                name: name.clone(),
            });
            let whole = Entry::new(Kind::Far(source.clone(), Spot::Whole), name, false);
            // What was in there before is better than nothing.
            missing.push(source);
            let known = Known {
                changed: i.changed,
                entries: vec![Arc::new(whole)],
            };
            self.known.insert(i.path.clone(), known);
        }
        let tell = |s: &Self, more: bool| {
            let known = all.iter().filter_map(|i| s.known.get(&i.path));
            let entries = known.flat_map(|k| k.entries.iter().cloned());
            tell(News::Found(entries.collect(), more))
        };
        // The names at once.
        if !tell(self, !missing.is_empty()) || missing.is_empty() {
            return;
        }
        let mut told = Instant::now();
        for source in missing {
            match file::read_texts(&source.path) {
                Ok(d) => {
                    if let Some(k) = self.known.get_mut(&source.path) {
                        k.entries.extend(finds(&d, &source));
                    }
                }
                Err(e) => eprintln!("nothing to find in {}: {e:#}", source.path.display()),
            }
            if told.elapsed() > NEWS {
                tell(self, true);
                told = Instant::now();
            }
        }
        tell(self, false);
    }

    fn look(&mut self, l: &Glance) -> anyhow::Result<Option<Small>> {
        let path = &l.source.path;
        let changed = std::fs::metadata(path)?.modified()?;
        let same = |o: &&Opened| o.path == *path && o.changed == changed;
        if self.opened.as_ref().filter(same).is_none() {
            // Not two at a time.
            self.opened = None;
            self.opened = Some(Opened {
                path: path.clone(),
                changed,
                drawing: file::read(path)?,
            });
        }
        let d = &self.opened.as_ref().context("just opened")?.drawing;
        let Some((shot, strokes)) = shot(d, l) else {
            return Ok(None);
        };
        let shot = shot.on_dark(l.dark);
        let px = shot.draw_with(&strokes, &l.gpu.device, &l.gpu.queue, &l.gpu.kit)?;
        Ok(Some((shot.size, px)))
    }
}

/// What a look shows, and the strokes for it. None: nothing is left of it.
fn shot(d: &Document, l: &Glance) -> Option<(Shot, Vec<Drawn>)> {
    let size = l.size.map(|v| (v * l.scale).max(1.0));
    let room = ROOM * l.scale;
    let all = texts(d.strokes.iter().map(|s| &s.1));
    let text = |place: &Place, at: &[f32; 2]| {
        let here = |t: &&(Vec<usize>, &Text)| d.strokes[t.0[0]].0 == *place && t.1.at == *at;
        all.iter().find(here)
    };
    // Something hidden is shown nevertheless.
    let layer = match &l.spot {
        Spot::Layer(id) => Some(*id),
        Spot::Text(place, at) => text(place, at).map(|t| d.strokes[t.0[0]].1.extra().layer),
        _ => None,
    };
    let drawn = |(p, s): &(Place, Stroke)| Drawn::new(p.clone(), s.clone());
    let own = |s: &Stroke| Some(s.extra().layer) == layer;
    let seen = d.strokes.iter();
    let seen = seen.filter(|(_, s)| own(s) || d.doc.is_visible(s.extra().layer));
    let strokes: Vec<Drawn> = seen.map(drawn).collect();
    let (place, cam) = match &l.spot {
        Spot::Whole => Shot::new(&strokes, None)?.view(size, room),
        Spot::Layer(_) => {
            let own: Vec<Drawn> = strokes
                .iter()
                .filter(|d| own(d.stroke()))
                .cloned()
                .collect();
            Shot::new(&own, None)?.view(size, room)
        }
        Spot::Place(i) => {
            let m = d.doc.marks.get(*i)?;
            let mut cam = m.cam;
            cam.zoom *= l.share;
            (m.at.clone(), cam)
        }
        Spot::Text(place, at) => {
            let (own, t) = text(place, at)?;
            let own: Vec<Drawn> = own.iter().map(|&i| drawn(&d.strokes[i])).collect();
            let around = Shot::new(&own, None)?;
            let (at, mut cam) = around.view(size, room);
            let em = f64::from(t.em[0]).hypot(t.em[1].into()) * place.to(&at).scale;
            cam.zoom = cam.zoom.min(LETTERS * l.scale / em.max(f64::MIN_POSITIVE));
            (at, cam)
        }
    };
    let size = size.map(|v| v.round() as u32);
    Some((Shot::at(place, cam, size), strokes))
}

pub struct Library {
    asks: Sender<Ask>,
    pub news: Receiver<News>,
}

impl Library {
    /// `wake` is called whenever there is news.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (asks, todo) = channel::<Ask>();
        let (tell, news) = channel();
        std::thread::spawn(move || {
            let tell = |n: News| {
                let heard = tell.send(n).is_ok();
                wake();
                heard
            };
            let mut reader = Reader::default();
            while let Ok(first) = todo.recv() {
                // Only the last of each is still wanted.
                let (mut list, mut look) = (None, None);
                for a in std::iter::once(first).chain(todo.try_iter()) {
                    match a {
                        Ask::List(folder, open) => list = Some((folder, open)),
                        Ask::Look(l) => look = Some(l),
                        Ask::Rest => (look, reader.opened) = (None, None),
                    }
                }
                if let Some((folder, open)) = list {
                    reader.list(&folder, &open, &tell);
                }
                if let Some(l) = look {
                    let px = reader.look(&l).unwrap_or_else(|e| {
                        eprintln!("no look at {}: {e:#}", l.source.path.display());
                        None
                    });
                    tell(News::Picture(l.source, l.spot, px));
                }
            }
        });
        Self { asks, news }
    }

    pub fn list(&self, folder: &Path, open: &Path) {
        let _ = self.asks.send(Ask::List(folder.into(), open.into()));
    }

    pub fn look(&self, l: Glance) {
        let _ = self.asks.send(Ask::Look(Box::new(l)));
    }

    pub fn rest(&self) {
        let _ = self.asks.send(Ask::Rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Act, Board};
    use crate::input::Input;
    use backend_capsule::TileRenderer;
    use bench_core::camera::Camera;

    fn board() -> (Board, TileRenderer) {
        rune::gpu::register_wgsl_compiler();
        let mut b = Board::new(Camera {
            center: [100.0, 50.0],
            zoom: 2.0,
        });
        (b.size, b.scale) = ([800.0, 600.0], 2.0);
        let mut r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24);
        r.init(800, 600).unwrap();
        (b, r)
    }

    fn write(b: &mut Board, r: &mut TileRenderer, at: [f64; 2], text: &str) {
        let now = Instant::now();
        b.handle(now, Input::Move(at), r).unwrap();
        b.act(Act::PasteText(text.into(), true), r).unwrap();
        b.handle(now, Input::Leave, r).unwrap();
        b.handle(now, Input::Leave, r).unwrap();
    }

    fn save(b: &mut Board, r: &mut TileRenderer, path: &Path) {
        let p = b.picture(r);
        file::write(path, &file::encode(&p.strokes, &p.at, p.cam, &p.doc)).unwrap();
    }

    fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("denkink-{name}-{}", std::process::id()))
    }

    /// Waits until everything has been read.
    fn all(l: &Library) -> Vec<Arc<Entry>> {
        loop {
            let news = l.news.recv_timeout(Duration::from_secs(20)).unwrap();
            if let News::Found(all, false) = news {
                return all;
            }
        }
    }

    fn names(all: &[Arc<Entry>]) -> Vec<(&str, &str)> {
        all.iter()
            .map(|e| match &e.kind {
                Kind::Far(s, _) => (s.name.as_str(), e.name.as_str()),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn it_knows_what_is_in_the_other_drawings() {
        let dir = folder("library");
        let (mut b, mut r) = board();
        write(&mut b, &mut r, [200.0, 200.0], "Hochbeet\nbauen");
        write(&mut b, &mut r, [200.0, 400.0], "Rechnung");
        b.act(Act::AddMark, &mut r).unwrap();
        b.act(Act::AddMark, &mut r).unwrap();
        b.act(Act::NameMark(1, "Beete".into()), &mut r).unwrap();
        b.act(Act::AddLayer, &mut r).unwrap();
        b.act(Act::NameLayer(Id::NONE, "Skizze".into()), &mut r)
            .unwrap();
        b.act(Act::ShowLayer(Id::NONE, false), &mut r).unwrap();
        let garden = dir.join("Garten.strokes");
        save(&mut b, &mut r, &garden);
        let open = dir.join("Offen.strokes");
        save(&mut b, &mut r, &open);
        std::fs::write(dir.join("Kaputt.strokes"), b"x").unwrap();

        let l = Library::new(|| {});
        l.list(&dir, &open);
        let found = all(&l);
        let mut seen = names(&found);
        seen.retain(|n| n.0 == "Garten");
        // What nobody gave a name is not worth finding. The newest text comes first.
        let expected = ["Garten", "Beete", "Skizze", "Rechnung", "Hochbeet\nbauen"];
        assert_eq!(seen.iter().map(|n| n.1).collect::<Vec<_>>(), expected);
        let hidden: Vec<bool> = found
            .iter()
            .filter(|e| matches!(&e.kind, Kind::Far(s, _) if s.name == "Garten"))
            .map(|e| e.hidden)
            .collect();
        assert_eq!(hidden, [false, false, true, true, true]);
        // A damaged one has a name all the same.
        assert_eq!(found.len(), 6);
        assert!(names(&found).contains(&("Kaputt", "Kaputt")));

        // Read again only if it has changed.
        l.list(&dir, &open);
        let again = all(&l);
        let same = |(a, b): (&Arc<Entry>, &Arc<Entry>)| Arc::ptr_eq(a, b);
        assert!(again.len() == 6 && again.iter().zip(&found).all(same));
        write(&mut b, &mut r, [500.0, 400.0], "Neu");
        save(&mut b, &mut r, &garden);
        let later = SystemTime::now() + Duration::from_secs(5);
        let file = std::fs::File::options().write(true).open(&garden).unwrap();
        file.set_modified(later).unwrap();
        // Windows keeps what somebody has open.
        drop(file);
        l.list(&dir, &open);
        assert!(names(&all(&l)).contains(&("Garten", "Neu")));
        std::fs::remove_file(&garden).unwrap();
        l.list(&dir, &open);
        assert_eq!(names(&all(&l)), [("Kaputt", "Kaputt")]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_find_is_shown_and_visited() {
        let dir = folder("visit");
        let path = dir.join("Garten.strokes");
        let (mut b, mut r) = board();
        write(&mut b, &mut r, [200.0, 200.0], "Hochbeet");
        // The same words once more, far away and deeper.
        b.handle(Instant::now(), Input::Scroll([-9000.0, 0.0]), &mut r)
            .unwrap();
        for _ in 0..4 {
            b.handle(Instant::now(), Input::Wheel(9.0), &mut r).unwrap();
            b.travel(&mut r);
        }
        write(&mut b, &mut r, [300.0, 300.0], "Hochbeet");
        b.act(Act::AddLayer, &mut r).unwrap();
        b.act(Act::ShowLayer(Id::NONE, false), &mut r).unwrap();
        save(&mut b, &mut r, &path);
        let l = Library::new(|| {});
        l.list(&dir, Path::new(""));
        let found = all(&l);
        assert_eq!(found.len(), 3);

        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let t = wgpu_target::Target::new(1, 1, usage).unwrap();
        for e in &found {
            let Kind::Far(source, spot) = e.kind.clone() else {
                panic!()
            };
            l.look(Glance {
                dark: false,
                source: source.clone(),
                spot: spot.clone(),
                size: [300.0, 200.0],
                share: 0.5,
                scale: 2.0,
                gpu: Gpu {
                    device: t.device.clone(),
                    queue: t.queue.clone(),
                    kit: Default::default(),
                },
            });
            let News::Picture(from, to, px) = l.news.recv().unwrap() else {
                panic!()
            };
            assert_eq!((from, &to), (source, &spot));
            if spot == Spot::Whole {
                // Everything is in a layer that is hidden.
                assert!(px.is_none());
                continue;
            }
            let ([w, h], px) = px.unwrap();
            assert_eq!([w, h], [600, 400]);
            let ink = (0..w * h).filter(|i| px[*i as usize * 4..][..3] != [255; 3]);
            let ink: Vec<[u32; 2]> = ink.map(|i| [i % w, i / w]).collect();
            assert!(ink.len() > 200, "{}", ink.len());
            let middle = [0, 1].map(|i| {
                let all = ink.iter().map(|p| p[i]);
                (all.clone().min().unwrap() + all.max().unwrap()) / 2
            });
            assert!(
                middle[0].abs_diff(300) < 12 && middle[1].abs_diff(200) < 12,
                "{middle:?}"
            );

            // Opened, the view is at this one of the two.
            let d = file::read(&path).unwrap();
            let (mut b, mut r) = board();
            let doc = d.doc;
            r.open_layers(d.strokes, &d.at, |s| doc.rank(s.extra().layer))
                .unwrap();
            b.reset(d.cam, doc, &mut r);
            b.visit(&e.name, &spot, &mut r).unwrap();
            b.travel(&mut r);
            assert!(b.doc.is_visible(Id::NONE));
            let Spot::Text(place, at) = &spot else {
                panic!()
            };
            let p = place.to(r.place()).at(at.map(f64::from));
            let p = [0, 1].map(|i| (p[i] - b.cam.center[i]) * b.cam.zoom + b.size[i] / 2.0);
            assert!(
                (0.0..800.0).contains(&p[0]) && (0.0..600.0).contains(&p[1]),
                "{p:?}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// With drawings of one's own: SEARCH_IN=folder cargo test how_long_a_search -- --ignored --nocapture
    #[test]
    #[ignore = "measures"]
    fn how_long_a_search_takes() {
        let dir = PathBuf::from(std::env::var_os("SEARCH_IN").expect("SEARCH_IN"));
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
        for i in store::all(&dir) {
            let start = Instant::now();
            let d = file::read_texts(&i.path).unwrap();
            let texts = texts(d.strokes.iter().map(|s| &s.1)).len();
            println!(
                "{:7.1} ms: {texts} texts, {} strokes, {}",
                ms(start),
                d.strokes.len(),
                i.path.display()
            );
        }
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        rune::gpu::register_wgsl_compiler();
        let t = wgpu_target::Target::new(1, 1, usage).unwrap();
        let l = Library::new(|| {});
        for round in ["first", "again"] {
            let start = Instant::now();
            l.list(&dir, Path::new(""));
            let found = all(&l);
            println!("{round}: {} finds in {:.1} ms", found.len(), ms(start));
            for e in found.iter().take(30) {
                let Kind::Far(source, spot) = e.kind.clone() else {
                    panic!()
                };
                let start = Instant::now();
                l.look(Glance {
                    dark: false,
                    source,
                    spot,
                    size: [748.0, 438.0],
                    share: 0.6,
                    scale: 2.0,
                    gpu: Gpu {
                        device: t.device.clone(),
                        queue: t.queue.clone(),
                        kit: Default::default(),
                    },
                });
                let _ = l.news.recv().unwrap();
                println!(
                    "{:7.1} ms to look at {:.40}",
                    ms(start),
                    e.name.replace('\n', " ")
                );
            }
        }
    }
}
