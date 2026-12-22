//! Pictures of the drawing for other apps: as PNG files, and on the clipboard. They are made on
//! another thread, so that drawing can go on.

use crate::file;
use backend_capsule::{Drawn, Shot};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Where a picture goes.
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    File(PathBuf),
    /// If nobody else has used it since it had this count.
    Clipboard(isize),
}

pub struct Job {
    pub strokes: Vec<Drawn>,
    pub shot: Shot,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub format: wgpu::TextureFormat,
    /// Pixels per point.
    pub scale: f64,
    pub to: To,
}

impl Job {
    fn png(&self) -> anyhow::Result<Vec<u8>> {
        let px = self
            .shot
            .draw(&self.strokes, &self.device, &self.queue, self.format)?;
        encode(&px, self.shot.size, self.scale)
    }
}

/// Without alpha. `scale` says how large it is meant to be shown.
fn encode(rgba: &[u8], [w, h]: [u32; 2], scale: f64) -> anyhow::Result<Vec<u8>> {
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
}

pub struct Painter {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    waiting: usize,
    /// The clipboard's count after this app used it.
    own: Option<isize>,
}

impl Painter {
    /// `wake` is called whenever a picture is done.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, todo) = channel::<Job>();
        let (tell, done) = channel();
        std::thread::spawn(move || {
            while let Ok(first) = todo.recv() {
                let all: Vec<Job> = std::iter::once(first).chain(todo.try_iter()).collect();
                let last = all.iter().rposition(|j| matches!(j.to, To::Clipboard(_)));
                for (i, job) in all.into_iter().enumerate() {
                    let result = match &job.to {
                        To::File(path) => Done::File(job.png().and_then(|b| file::write(path, &b))),
                        To::Clipboard(_) if Some(i) != last => Done::Skipped,
                        To::Clipboard(count) => Done::Clipboard(*count, job.png()),
                    };
                    if tell.send(result).is_err() {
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
        }
    }

    pub fn start(&mut self, job: Job) {
        if self.jobs.send(job).is_ok() {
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
        while self.waiting > 0 {
            let d = self.done.recv()?;
            self.take(d)?;
        }
        Ok(())
    }

    fn take(&mut self, d: Done) -> anyhow::Result<()> {
        self.waiting -= 1;
        match d {
            Done::File(result) => result,
            Done::Skipped => Ok(()),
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

#[cfg(not(target_os = "macos"))]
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
        r.load(&workload::generate(50, 1, false));
        let strokes = r.document();
        let shot = Shot::new(&strokes, None).unwrap();
        let folder = std::env::temp_dir().join(format!("strokes-picture-{}", std::process::id()));
        let path = folder.join("a.png");
        let mut p = Painter::new(|| {});
        let t = r.target().unwrap();
        p.start(Job {
            strokes,
            shot: shot.clone(),
            device: t.device.clone(),
            queue: t.queue.clone(),
            format: wgpu::TextureFormat::Bgra8Unorm,
            scale: 2.0,
            to: To::File(path.clone()),
        });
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
