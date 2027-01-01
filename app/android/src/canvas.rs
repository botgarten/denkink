//! What is drawn below the controls: the board, its renderer, and the file that both are kept in.

use crate::thought;
use crate::{Link, SLOT, Shared, State};
use backend_capsule::{Kit, TileRenderer};
use bench_core::camera::Camera;
use denkink_core::board::{Board, Rest};
use denkink_core::desk::{self, HOME};
use denkink_core::link::Reach;
use denkink_core::opens::Coming;
use denkink_core::picture::Gpu;
use denkink_core::settings::Settings;
use denkink_core::smooth::Filter;
use rune::compose::{Compositor, DeviceKey, Frame};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Points around the caret that are kept free.
const LINE: f64 = 24.0;

type P = [f64; 2];

/// How the view makes room for what is typed.
#[derive(Default)]
struct Aside {
    /// So many points the view is away from where it was, to the right and down.
    by: P,
    /// The same when it was typed last, and how high the keyboard was.
    from: (P, f32),
    /// The view after the last picture. Another one was chosen by somebody.
    cam: Option<Camera>,
    /// What it has made room for: the corners of what is typed, the caret, and the corners of what is free.
    seen: Option<[P; 5]>,
}

/// How far the view has to go, along one side. `typed`, `caret`: where they are if it does not. `free`: where they can
/// be seen. `now`: where it is.
fn aside(typed: P, caret: f64, free: P, now: f64) -> f64 {
    let room = free[1] - free[0];
    if room <= 0.0 {
        return now;
    }
    if typed[1] - typed[0] <= room {
        return 0.0_f64.clamp(typed[1] - free[1], typed[0] - free[0]);
    }
    // Not all of it can be seen, but the line that is written can.
    let line = LINE.min(room / 2.0);
    now.clamp(caret + line - free[1], caret - line - free[0])
}

pub struct Canvas {
    link: Link,
    pub board: Board,
    r: Option<TileRenderer>,
    /// The graphics card that the renderer was made for. The system can take it away.
    on: Option<DeviceKey>,
    /// What the renderer does not know about the drawing in the last picture.
    rest: Option<Rest>,
    /// Where small pictures and those that are sent are drawn.
    pub gpu: Option<Gpu>,
    pub format: wgpu::TextureFormat,
    /// A drawing that is on its way here.
    pub coming: Option<Coming>,
    pub settings: Settings,
    /// A test looks at what is shown while a drawing is on its way.
    #[cfg(test)]
    pub watches: bool,
    /// So many changes of the board are known to the store.
    pub told: u64,
    /// Who shares the drawing that is here, for the farewell.
    pub host: Option<String>,
    pub reach: Reach,
    busy: bool,
    aside: Aside,
    /// Threads will wake the window: to see if something has to be saved or is not needed any more, to tell where one
    /// points, because a pointer rests, and because somebody thinks.
    ticking: [Arc<AtomicBool>; 4],
}

/// A finger that rests still moves by so many points.
const FINGER: f64 = 5.0;

impl Canvas {
    pub fn new(link: Link) -> Self {
        let mut board = Board::new(HOME);
        board.asks_below = true;
        // Lines as smooth as on the Mac, and one that ends in a finger that rests becomes a neat shape.
        board.filter = Filter::Line;
        board.steady = FINGER;
        Self {
            link,
            board,
            r: None,
            on: None,
            rest: None,
            gpu: None,
            format: wgpu::TextureFormat::Rgba8Unorm,
            coming: None,
            settings: Settings::default(),
            #[cfg(test)]
            watches: false,
            told: 0,
            host: None,
            // Tests stay on this computer.
            reach: if cfg!(test) {
                Reach::Here
            } else {
                Reach::World
            },
            busy: true,
            aside: Aside::default(),
            ticking: Default::default(),
        }
    }

    /// A renderer for this graphics card, with the drawing in it: the one before, if there was one.
    fn renderer(&mut self, f: &Frame<'_, State>, l: &mut Shared) -> anyhow::Result<TileRenderer> {
        let kit = &self.gpu.as_ref().expect("the window has one").kit;
        let memory = tile_memory(f.size);
        let mut r = desk::renderer(f.device, f.queue, f.format, f.size, memory, kit)?;
        if let (Some(rest), Some(mut old)) = (self.rest.take(), self.r.take()) {
            let p = rest.picture(&mut old);
            let strokes = p
                .strokes
                .into_iter()
                .map(|d| (d.place.clone(), d.stroke().clone()))
                .collect();
            r.open_layers(strokes, &p.at, |s| p.doc.rank(s.extra().layer))?;
            self.board.reset(p.cam, p.doc, &mut r);
            return Ok(r);
        }
        self.begin(l, &mut r);
        Ok(r)
    }

    /// Goes on with the drawing that was open when the app was used last.
    fn begin(&mut self, l: &mut Shared, r: &mut TileRenderer) {
        r.load(&[]);
        let Some(store) = &mut l.store else { return };
        self.settings = desk::settings(store);
        self.board.use_settings(self.settings, r);
        let Some(path) = store.last() else {
            self.board.blank = Some(self.board.cam);
            return;
        };
        if self.gpu.is_some() {
            if let Err(e) = self.begin_to_open(path, None, true, l) {
                l.note = Some(format!("Could not open the last drawing: {e:#}"));
            }
            return;
        }
        match desk::open(&mut self.board, path, store, r) {
            Ok(()) => {}
            // A drawing that cannot be read stays as it is, and a new one begins.
            Err(e) => l.note = Some(format!("Could not open the last drawing: {e:#}")),
        }
        self.told = self.board.changes;
    }

    fn draw(&mut self, f: &mut Frame<'_, State>) -> anyhow::Result<()> {
        let now = Instant::now();
        let link = self.link.clone();
        let l = &mut *link.borrow_mut();
        let key = f.device_key();
        if self.r.is_none() || self.on != Some(key) {
            self.format = f.format;
            self.gpu = Some(Gpu {
                device: f.device.clone(),
                queue: f.queue.clone(),
                kit: Kit::default(),
            });
            self.r = Some(self.renderer(f, l)?);
            self.on = Some(key);
            self.open_again(l)?;
        }
        // Whatever goes wrong here, the renderer stays, and with it the drawing.
        let mut r = self.r.take().expect("made above");
        let done = self.picture(f, l, &mut r, now);
        self.r = Some(r);
        done
    }

    fn picture(
        &mut self,
        f: &mut Frame<'_, State>,
        l: &mut Shared,
        r: &mut TileRenderer,
        now: Instant,
    ) -> anyhow::Result<()> {
        let size = [f.size.0, f.size.1].map(f64::from);
        if self.board.size != size {
            r.resize(f.size.0, f.size.1);
            r.limit_tiles(tile_memory(f.size));
            self.board.size = size;
        }
        l.scale = f.rt.env().scale.into();
        if self.board.scale != l.scale {
            self.board.scale = l.scale;
            self.board.show_paper(r);
        }
        self.step(l, r, now)?;
        // Before the window's own commands, which show what these prepare.
        let mut encoder = f.device.create_command_encoder(&Default::default());
        let info = r.prepare(self.board.cam, &mut encoder)?;
        let clear = f.rt.clear_color();
        f.prepare_ui();
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if site.mark == SLOT {
                r.paint(pass);
            }
        });
        f.queue
            .submit(r.uploads().into_iter().chain([encoder.finish()]));
        self.busy = !info.sharp || self.board.moving() || self.coming.is_some();
        Ok(())
    }

    /// Everything of a picture that needs no window: what fingers and controls have done since the last one, and what
    /// the controls have to know of that.
    pub fn step(
        &mut self,
        l: &mut Shared,
        r: &mut TileRenderer,
        now: Instant,
    ) -> anyhow::Result<()> {
        let opens = self.still_opens(l, r);
        let mut events = std::mem::take(&mut l.queue);
        if opens {
            // They were not meant for the drawing that comes.
            events.clear();
        }
        if events.is_empty() {
            self.board.settle(now, r)?;
        }
        self.board.keep_calm(l.calm);
        self.board.clock(now);
        for (at, e) in events {
            self.board.handle(at, e, r)?;
        }
        if !opens {
            for a in std::mem::take(&mut l.acts) {
                self.board.act(a, r)?;
            }
        }
        let gpu = self.gpu.clone();
        self.obey(l, r, gpu.as_ref());
        self.board.tick(now, r);
        if std::mem::take(&mut self.board.copied) {
            l.copied = Some(crate::millis());
        }
        l.snaps[0] = self.board.snaps;
        if l.snaps[0] != l.snaps[1] {
            l.wake();
        }
        if self.coming.is_none() {
            self.meet(l, r);
            thought::step(l, &self.board, r);
        }
        self.board.let_others(r);
        self.keep(l, r);
        self.step_aside(l);
        if let Some(entries) = self.board.entries.take() {
            l.search.begin(entries);
            // It looks again for what is in its field.
            l.asks = None;
            l.wake();
        }
        let (caret, opened) = (self.board.caret_pt(), self.board.opened.take());
        let scale = l.scale;
        l.ends = self
            .board
            .mark_ends()
            .map(|e| e.map(|p| p.map(|v| v / scale)));
        let new = self.board.look != l.look
            || self.board.doc != l.doc
            || caret != l.caret
            || opened.is_some();
        if new {
            l.look = self.board.look;
            l.caret = caret;
            if self.board.doc != l.doc {
                l.doc = self.board.doc.clone();
            }
            if opened.is_some() {
                l.retyped = None;
            }
            l.opened = opened.or(l.opened.take());
            l.wake();
        }
        if let Some(new) = self.board.cowriting.retyped.take() {
            l.retyped = Some(new);
            l.wake();
        }
        self.board.travel(r);
        self.board.show_live(r)?;
        let scene = self.board.scene(r);
        if scene != l.others {
            l.others = scene;
            l.wake();
        }
        let points = l.session.as_ref().and_then(|s| s.waits(&self.board, r));
        let rests = self
            .board
            .rests_for(r)
            .map(|s| Duration::from_secs_f64(s + 0.02));
        self.look_again(1, points, l);
        self.look_again(2, rests, l);
        let moves = l.thinks.as_ref().is_some_and(|v| v.moves(l.calm));
        self.look_again(3, moves.then_some(thought::BEAT), l);
        self.aside.cam = Some(self.board.cam);
        self.rest = Some(self.board.rest());
        Ok(())
    }

    /// The keyboard takes nearly half of the glass. The view goes aside while one types, so that all of the text or its
    /// card can be seen, and comes back with the keyboard's going.
    fn step_aside(&mut self, l: &Shared) {
        let (b, a) = (&mut self.board, &mut self.aside);
        // Whoever moves the canvas wants to be there.
        let taken = b.pressed() || a.cam != Some(b.cam);
        if taken {
            (a.by, a.from) = Default::default();
        }
        let before = a.by;
        let per_pt = b.scale / b.cam.zoom;
        if let (Some([from, to]), Some(caret)) = (b.typed_pt(), b.caret_pt()) {
            // Where things are on the canvas, which does not change when the view goes aside.
            let c = b.cam.center.map(|v| v / per_pt);
            let all = [from, to, caret].map(|p| [p[0] + c[0], p[1] + c[1]]);
            let now = [all[0], all[1], all[2], l.free[0], l.free[1]];
            let same = |s: [P; 5]| {
                let mut each = s.iter().flatten().zip(now.iter().flatten());
                each.all(|(a, b)| (a - b).abs() < 0.1)
            };
            if !taken && !a.seen.is_some_and(same) {
                a.by = [0, 1].map(|i| {
                    let [from, to, caret] = [from, to, caret].map(|p| p[i] + before[i]);
                    aside([from, to], caret, [l.free[0][i], l.free[1][i]], before[i])
                });
            }
            (a.seen, a.from) = (Some(now), (a.by, l.keyboard));
        } else if a.by != [0.0; 2] {
            a.seen = None;
            let (by, high) = a.from;
            if high <= 0.0 {
                // Nothing goes that it could go with.
                a.by = [0.0; 2];
                return;
            }
            let left = f64::from((l.keyboard / high).clamp(0.0, 1.0));
            // Not away again: another keyboard may come, for something else.
            a.by = [0, 1].map(|i| by[i].signum() * (by[i] * left).abs().min(a.by[i].abs()));
        } else {
            a.seen = None;
        }
        for i in 0..2 {
            b.cam.center[i] += (a.by[i] - before[i]) * per_pt;
        }
    }

    /// Saves on its own, a second after the last change.
    fn keep(&mut self, l: &mut Shared, r: &mut TileRenderer) {
        let Some(store) = &mut l.store else { return };
        if let Some(Err(e)) = store.finished() {
            l.note = Some(format!("Not saved: {e:#}"));
            l.due.store(true, Ordering::Relaxed);
            l.waker.iter().for_each(|w| w());
        }
        if self.board.changes != self.told {
            self.told = self.board.changes;
            store.note_change();
        }
        if store.due() && !self.board.pressed() {
            store.save(self.board.picture(r));
        }
        if self.board.settings != self.settings && !self.board.pressed() {
            self.settings = self.board.settings;
            self.settings.save_soon(store.folder().to_path_buf());
        }
        // Whether there are more pictures or not, it looks again in time.
        let next = store.has_changes().then_some(Duration::from_millis(500));
        self.look_again(0, next.or(r.tidies_in()), l);
    }

    fn look_again(&self, which: usize, left: Option<Duration>, l: &Shared) {
        let flag = &self.ticking[which];
        let Some(left) = left.filter(|_| !flag.load(Ordering::Relaxed)) else {
            return;
        };
        let (flag, wake) = (flag.clone(), l.waking());
        flag.store(true, Ordering::Relaxed);
        std::thread::spawn(move || {
            std::thread::sleep(left);
            flag.store(false, Ordering::Relaxed);
            wake();
        });
    }

    #[cfg(test)]
    pub fn without_window(&mut self, l: &mut Shared, size: [f64; 2], scale: f64, now: Instant) {
        if self.r.is_none() {
            rune::gpu::register_wgsl_compiler();
            let ms = Duration::from_millis;
            let mut r = TileRenderer::new(512, [ms(4), ms(7)], 64 << 20);
            r.init(size[0] as u32, size[1] as u32)
                .expect("a graphics card");
            self.begin(l, &mut r);
            self.r = Some(r);
        }
        let mut r = self.r.take().expect("made above");
        (self.board.size, self.board.scale, l.scale) = (size, scale, scale);
        if !self.watches {
            self.coming.iter_mut().for_each(Coming::wait);
        }
        self.step(l, &mut r, now).expect("a picture");
        r.frame(self.board.cam).expect("a picture");
        r.finish();
        self.r = Some(r);
    }

    /// As with a window: drawings are opened by another thread.
    #[cfg(test)]
    pub fn has_window(&mut self) {
        let t = self.r.as_ref().and_then(|r| r.target()).expect("a target");
        self.format = t.texture.format();
        self.gpu = Some(Gpu {
            device: t.device.clone(),
            queue: t.queue.clone(),
            kit: Kit::default(),
        });
    }

    #[cfg(test)]
    pub fn pixels(&self) -> Vec<u8> {
        let r = self.r.as_ref().expect("a renderer");
        r.read_pixels().expect("a picture")
    }

    #[cfg(test)]
    pub fn as_file(&mut self) -> denkink_core::store::Picture {
        self.board.picture(self.r.as_mut().expect("a renderer"))
    }

    #[cfg(test)]
    pub fn beside(&self, at: [f64; 2]) -> denkink_core::board::Beside {
        self.board.beside(at, self.r.as_ref().expect("a renderer"))
    }

    #[cfg(test)]
    pub fn strokes(&mut self) -> Vec<backend_capsule::Drawn> {
        self.r.as_mut().expect("a renderer").document()
    }

    /// The app leaves the screen, and what is not in the file by then may never get there. A line that is still being
    /// drawn is taken back, because nobody is there to end it.
    pub fn save_now(&mut self) {
        let link = self.link.clone();
        let Ok(mut l) = link.try_borrow_mut() else {
            return;
        };
        let l = &mut *l;
        let Some(mut r) = self.r.take() else { return };
        let now = Instant::now();
        let ended = l.fingers.leave();
        l.queue.extend(ended.into_iter().map(|e| (now, e)));
        if let Err(e) = self.finish(l, &mut r, now) {
            l.note = Some(format!("Not saved: {e:#}"));
        }
        self.r = Some(r);
    }

    fn finish(&mut self, l: &mut Shared, r: &mut TileRenderer, now: Instant) -> anyhow::Result<()> {
        self.step(l, r, now)?;
        self.board.land_change(r)?;
        let Some(store) = &mut l.store else {
            return Ok(());
        };
        // A save on its way could come after this one, with less in it.
        store.settle();
        self.settings = self.board.settings;
        self.settings.save(store.folder())?;
        self.told = self.board.changes;
        if store.path.exists() || store.has_changes() || self.board.rest().landed() {
            // With what the others have seen, because this may be the last word.
            store.save_now(self.board.picture(r))?;
        }
        Ok(())
    }
}

/// The most that tiles of the drawing may take. A phone has more memory than it lets one app have, and ends those first
/// that take much, so this is little: the view and what is around it in two zooms.
pub fn tile_memory((w, h): (u32, u32)) -> u64 {
    let view = u64::from(w + 1024) * u64::from(h + 1024) * 4;
    (3 * view).clamp(64 << 20, 160 << 20)
}

pub struct Shown(pub std::rc::Rc<std::cell::RefCell<Canvas>>);

impl Compositor<State> for Shown {
    fn render(&mut self, f: &mut Frame<'_, State>) {
        let mut c = self.0.borrow_mut();
        if let Err(e) = c.draw(f) {
            // The controls go on without the canvas, and say what is wrong.
            eprintln!("{e:#}");
            let link = c.link.clone();
            link.borrow_mut().note = Some(format!("{e:#}"));
        }
    }

    fn animating(&self) -> bool {
        self.0.borrow().busy
    }
}
