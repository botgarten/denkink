//! Pictures of the drawing for other apps: as PNG, PDF or SVG files, and on the clipboard, and small
//! ones of whole files. They are made on another thread, so that drawing can go on.

use crate::file;
use crate::previews::{Previews, State};
use crate::vector;
use anyhow::Context as _;
use backend_capsule::{Drawn, Kit, Shot};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

/// Where a picture goes.
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Its ending says what it becomes.
    File(PathBuf),
    /// If nobody else has used it since it had this count.
    Clipboard(isize),
}

/// The longer side of a small picture, px.
const SMALL: f64 = 440.0;

/// Where pictures are drawn.
#[derive(Clone)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// What renderers for it have made already.
    pub kit: Kit,
}

pub enum Job {
    Shot(Box<Take>),
    /// A small picture of a file.
    Look(Look),
    /// These are all drawings that there are, so pictures of others are not needed any more.
    Tidy(Previews, Vec<PathBuf>),
}

pub struct Look {
    pub path: PathBuf,
    pub dark: bool,
    pub gpu: Gpu,
    /// Where it is kept, and perhaps there already.
    pub kept: Previews,
}

impl Look {
    /// Reads the whole drawing for it.
    fn make(&self) -> Option<Small> {
        let state = State::of(&self.path);
        let small = look(&self.path, self.dark, &self.gpu).unwrap_or_else(|e| {
            eprintln!("no picture of {}: {e:#}", self.path.display());
            None
        });
        if let (Some(small), Some(state)) = (&small, state) {
            self.kept.keep(&self.path, self.dark, state, small);
        }
        small
    }
}

/// A small picture that is done.
pub struct Seen {
    pub path: PathBuf,
    pub dark: bool,
    pub small: Option<Small>,
    /// It is from before the drawing was changed, and the new one follows.
    pub old: bool,
}

pub struct Take {
    pub strokes: Vec<Drawn>,
    pub shot: Shot,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// Pixels per point.
    pub scale: f64,
    pub to: To,
}

/// What a small picture shows: its size and RGBA.
pub type Small = ([u32; 2], Vec<u8>);

fn look(path: &Path, dark: bool, gpu: &Gpu) -> anyhow::Result<Option<Small>> {
    let d = file::read(path)?;
    let seen = |s: &bench_core::Stroke| d.doc.is_visible(s.extra().layer);
    let strokes = d.strokes.iter().filter(|(_, s)| seen(s));
    let strokes: Vec<Drawn> = strokes
        .map(|(p, s)| Drawn::new(p.clone(), s.clone()))
        .collect();
    let Some(shot) = Shot::within(&strokes, SMALL) else {
        return Ok(None);
    };
    let shot = shot.on_dark(dark);
    let px = shot.draw_with(&strokes, &gpu.device, &gpu.queue, &gpu.kit)?;
    Ok(Some((shot.size, px)))
}

impl Take {
    fn file(&self, path: &Path) -> anyhow::Result<Vec<u8>> {
        let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        let page =
            || Shot::within(&self.strokes, vector::PAGE).context("there is nothing to be seen");
        Ok(match ending.as_deref() {
            Some("svg") => vector::svg(&self.strokes, &page()?),
            Some("pdf") => vector::pdf(&self.strokes, &page()?),
            _ => self.png()?,
        })
    }

    fn png(&self) -> anyhow::Result<Vec<u8>> {
        let px = self.shot.draw(&self.strokes, &self.device, &self.queue)?;
        encode(&px, self.shot.size, self.scale)
    }
}

/// Without alpha. `scale` says how large it is meant to be shown.
pub(crate) fn encode(rgba: &[u8], [w, h]: [u32; 2], scale: f64) -> anyhow::Result<Vec<u8>> {
    let rgb: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    // 72 points are one inch.
    let per_meter = (scale * 72.0 / 0.0254).round() as u32;
    e.set_pixel_dims(Some(png::PixelDimensions {
        xppu: per_meter,
        yppu: per_meter,
        unit: png::Unit::Meter,
    }));
    let mut w = e.write_header()?;
    w.write_image_data(&rgb)?;
    w.finish()?;
    Ok(out)
}

enum Done {
    File(anyhow::Result<()>),
    Clipboard(isize, anyhow::Result<Vec<u8>>),
    /// A later copy takes its place.
    Skipped,
    Look(Seen),
}

pub struct Painter {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    waiting: usize,
    /// The clipboard's count after this app used it.
    pub own: Option<isize>,
    /// Small pictures that are done.
    pub small: Vec<Seen>,
    /// How many of what is waited for are small pictures, which nobody misses at the end.
    looks: usize,
}

impl Painter {
    /// `wake` is called whenever a picture is done.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, todo) = channel::<Job>();
        let (tell, done) = channel();
        std::thread::spawn(move || {
            // Small pictures for which a whole drawing has to be read, the largest first.
            let mut later: Vec<(u64, Look)> = Vec::new();
            loop {
                let (mut all, mut ends) = (Vec::new(), false);
                if later.is_empty() {
                    let Ok(first) = todo.recv() else { return };
                    all.push(first);
                }
                loop {
                    match todo.try_recv() {
                        Ok(job) => all.push(job),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            ends = true;
                            break;
                        }
                    }
                }
                let last = all
                    .iter()
                    .rposition(|j| matches!(j, Job::Shot(t) if matches!(t.to, To::Clipboard(_))));
                for (i, job) in all.into_iter().enumerate() {
                    let result = match job {
                        Job::Tidy(kept, there) => {
                            kept.tidy(&there);
                            continue;
                        }
                        Job::Look(l) => {
                            let kept = l.kept.find(&l.path, l.dark);
                            let old = kept.as_ref().is_none_or(|k| !k.1);
                            let seen = Seen {
                                path: l.path.clone(),
                                dark: l.dark,
                                small: kept.map(|k| k.0),
                                old,
                            };
                            if old {
                                later.push((State::of(&l.path).map_or(0, |s| s.len), l));
                                if seen.small.is_none() {
                                    continue;
                                }
                            }
                            Done::Look(seen)
                        }
                        Job::Shot(job) => match &job.to {
                            To::File(path) => {
                                Done::File(job.file(path).and_then(|b| file::write(path, &b)))
                            }
                            To::Clipboard(_) if Some(i) != last => Done::Skipped,
                            To::Clipboard(count) => Done::Clipboard(*count, job.png()),
                        },
                    };
                    if tell.send(result).is_err() {
                        return;
                    }
                    wake();
                }
                if ends {
                    return;
                }
                // One at a time, so that whatever comes meanwhile does not wait for all of them. The smallest drawing
                // is first, so that none waits for a large one.
                later.sort_by_key(|l| std::cmp::Reverse(l.0));
                if let Some((_, l)) = later.pop() {
                    let small = l.make();
                    let seen = Seen {
                        path: l.path,
                        dark: l.dark,
                        small,
                        old: false,
                    };
                    if tell.send(Done::Look(seen)).is_err() {
                        return;
                    }
                    wake();
                }
            }
        });
        Self {
            jobs,
            done,
            waiting: 0,
            own: None,
            small: Vec::new(),
            looks: 0,
        }
    }

    pub fn start(&mut self, job: Job) {
        let answers = !matches!(job, Job::Tidy(..));
        self.looks += usize::from(matches!(job, Job::Look(_)));
        if self.jobs.send(job).is_ok() && answers {
            self.waiting += 1;
        }
    }

    /// Hands over what is done. On the main thread, because of the clipboard.
    pub fn receive(&mut self) -> anyhow::Result<()> {
        while let Ok(d) = self.done.try_recv() {
            self.take(d)?;
        }
        Ok(())
    }

    /// Waits for everything: the app ends.
    pub fn finish(&mut self) -> anyhow::Result<()> {
        while self.waiting > self.looks {
            let d = self.done.recv()?;
            self.take(d)?;
        }
        Ok(())
    }

    fn take(&mut self, d: Done) -> anyhow::Result<()> {
        self.waiting -= usize::from(!matches!(&d, Done::Look(s) if s.old));
        match d {
            Done::File(result) => result,
            Done::Skipped => Ok(()),
            Done::Look(seen) => {
                self.looks -= usize::from(!seen.old);
                self.small.push(seen);
                Ok(())
            }
            Done::Clipboard(count, png) => {
                let (png, now) = (png?, clipboard::count());
                if now == count || Some(now) == self.own {
                    clipboard::set_png(&png)?;
                    self.own = Some(clipboard::count());
                }
                Ok(())
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub mod clipboard {
    use anyhow::{Context as _, ensure};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};
    use std::ffi::c_void;

    fn general() -> Option<Retained<AnyObject>> {
        // SAFETY: a class method of NSPasteboard without arguments. AppKit is linked.
        unsafe { msg_send![class!(NSPasteboard), generalPasteboard] }
    }

    /// Changes whenever an app puts something there.
    pub fn count() -> isize {
        // SAFETY: a property of every NSPasteboard, an NSInteger.
        general().map_or(0, |p| unsafe { msg_send![&p, changeCount] })
    }

    pub fn set_png(png: &[u8]) -> anyhow::Result<()> {
        put(&*general().context("no clipboard")?, png)
    }

    pub(super) fn put(p: &AnyObject, png: &[u8]) -> anyhow::Result<()> {
        // SAFETY: the types match NSPasteboard.h, NSData.h and NSString.h. NSData copies the bytes,
        // and the string ends with a zero.
        let ok: Bool = unsafe {
            let data: Retained<AnyObject> = msg_send![
                class!(NSData),
                dataWithBytes: png.as_ptr().cast::<c_void>(),
                length: png.len()
            ];
            let kind: Retained<AnyObject> =
                msg_send![class!(NSString), stringWithUTF8String: c"public.png".as_ptr()];
            let _: isize = msg_send![p, clearContents];
            msg_send![p, setData: &*data, forType: &*kind]
        };
        ensure!(ok.as_bool(), "the clipboard did not take the picture");
        Ok(())
    }
}

#[cfg(any(target_os = "linux", windows))]
pub mod clipboard {
    pub use crate::photo::pc::{count, set_png};
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub mod clipboard {
    pub fn count() -> isize {
        0
    }

    pub fn set_png(_: &[u8]) -> anyhow::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use backend_capsule::TileRenderer;
    use bench_core::workload;
    use std::time::Duration;

    #[test]
    fn a_picture_file_holds_the_strokes() {
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24);
        r.init(200, 100).unwrap();
        let mut all = workload::generate(50, 1, false);
        all.iter_mut().for_each(|s| s.color = [200, 30, 40, 255]);
        r.load(&all);
        let strokes = r.document();
        let shot = Shot::new(&strokes, None).unwrap();
        let folder = std::env::temp_dir().join(format!("denkink-picture-{}", std::process::id()));
        let path = folder.join("a.png");
        let mut p = Painter::new(|| {});
        let t = r.target().unwrap();
        p.start(Job::Shot(Box::new(Take {
            strokes,
            shot: shot.clone(),
            device: t.device.clone(),
            queue: t.queue.clone(),
            scale: 2.0,
            to: To::File(path.clone()),
        })));
        p.finish().unwrap();
        let file = std::io::BufReader::new(std::fs::File::open(&path).unwrap());
        let mut d = png::Decoder::new(file).read_info().unwrap();
        let mut px = vec![0; d.output_buffer_size().unwrap()];
        d.next_frame(&mut px).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        let info = d.info();
        assert_eq!([info.width, info.height], shot.size);
        // 144 per inch.
        assert_eq!(info.pixel_dims.unwrap().xppu, 5669);
        let ink = px.as_chunks::<3>().0.iter().filter(|p| **p != [255; 3]);
        assert!(ink.count() > 1000);
        // Red is not blue.
        let count = |c: [u8; 3]| px.as_chunks::<3>().0.iter().filter(|p| **p == c).count();
        assert!(count([200, 30, 40]) > 1000 && count([40, 30, 200]) == 0);
    }

    /// The second time nobody reads the drawings, and one that was changed is seen as it was until its new picture is there.
    #[test]
    fn small_pictures_are_there_at_once() {
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24);
        r.init(64, 64).unwrap();
        let t = r.target().unwrap();
        let gpu = Gpu {
            device: t.device.clone(),
            queue: t.queue.clone(),
            kit: Kit::default(),
        };
        let folder = std::env::temp_dir().join(format!("denkink-looks-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        std::fs::create_dir_all(&folder).unwrap();
        let draw = |name: &str, n: usize, color: [u8; 4]| {
            let mut all = workload::generate(n, 1, false);
            all.iter_mut().for_each(|s| s.color = color);
            let mut r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24);
            r.init(64, 64).unwrap();
            r.load(&all);
            let place = r.place().clone();
            let cam = bench_core::camera::Camera {
                center: [0.0; 2],
                zoom: 1.0,
            };
            let doc = crate::doc::Doc::default();
            let path = folder.join(name);
            file::write(&path, &file::encode(&r.document(), &place, cam, &doc)).unwrap();
            path
        };
        let large = draw("large.strokes", 3000, [200, 30, 40, 255]);
        let small = draw("small.strokes", 20, [200, 30, 40, 255]);
        let look = |dark| {
            let mut p = Painter::new(|| {});
            for path in [&large, &small] {
                p.start(Job::Look(Look {
                    path: path.clone(),
                    dark,
                    gpu: gpu.clone(),
                    kept: Previews::new(&folder),
                }));
            }
            while p.waiting > 0 {
                let d = p.done.recv_timeout(Duration::from_secs(20)).unwrap();
                p.take(d).unwrap();
            }
            assert_eq!(p.looks, 0);
            p.small
        };
        let told = |all: &[Seen]| -> Vec<(bool, bool)> {
            all.iter().map(|s| (s.path == large, s.old)).collect()
        };
        // Both have to be read. The small one does not wait for the large one.
        let first = look(false);
        assert_eq!(told(&first), [(false, false), (true, false)]);
        let again = look(false);
        assert_eq!(told(&again), [(true, false), (false, false)]);
        let of = |all: &[Seen], path: &PathBuf, old: bool| {
            let mut found = all.iter().filter(|s| s.path == *path && s.old == old);
            found.next().unwrap().small.clone().unwrap()
        };
        for path in [&large, &small] {
            assert!(of(&first, path, false) == of(&again, path, false));
        }
        // Dark paper has its own.
        assert_eq!(told(&look(true)), [(false, false), (true, false)]);
        draw("small.strokes", 20, [30, 40, 200, 255]);
        let new = look(false);
        assert_eq!(told(&new), [(true, false), (false, true), (false, false)]);
        assert!(of(&new, &small, true) == of(&first, &small, false));
        assert!(of(&new, &small, false) != of(&first, &small, false));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// On a clipboard of its own, so that nobody loses what they copied.
    #[cfg(target_os = "macos")]
    #[test]
    fn other_apps_find_the_picture() {
        use objc2::rc::Retained;
        use objc2::runtime::{AnyObject, Bool};
        use objc2::{class, msg_send};
        let (w, h) = (300, 200);
        let png = encode(&vec![200; w * h * 4], [w as u32, h as u32], 2.0).unwrap();
        // SAFETY: the types match NSPasteboard.h, NSImage.h and NSGeometry.h.
        unsafe {
            let p: Retained<AnyObject> = msg_send![class!(NSPasteboard), pasteboardWithUniqueName];
            clipboard::put(&p, &png).unwrap();
            let can: Bool = msg_send![class!(NSImage), canInitWithPasteboard: &*p];
            assert!(can.as_bool());
            let kind: Retained<AnyObject> =
                msg_send![class!(NSString), stringWithUTF8String: c"public.png".as_ptr()];
            let data: Retained<AnyObject> = msg_send![&p, dataForType: &*kind];
            let length: usize = msg_send![&data, length];
            assert_eq!(length, png.len());
            let () = msg_send![&p, releaseGlobally];
        }
    }

    #[test]
    fn a_failed_file_is_reported() {
        let mut p = Painter::new(|| {});
        p.waiting = 1;
        assert!(p.take(Done::File(Err(anyhow::anyhow!("full")))).is_err());
        assert_eq!(p.waiting, 0);
    }
}
