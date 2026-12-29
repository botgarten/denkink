//! A board and the files it is kept in: opening, changing and beginning drawings. Every window does this the same way.

use crate::board::Board;
use crate::doc::Doc;
use crate::file;
use crate::input::Input;
use crate::kept::{self, Kept, ShareId};
use crate::session::{Drawing, Session};
use crate::settings::Settings;
use crate::store::Store;
use anyhow::Context as _;
use backend_capsule::{Kit, TileRenderer};
use bench_core::{Id, WORLD_H, WORLD_W, camera::Camera};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const HOME: Camera = Camera {
    center: [WORLD_W / 2.0, WORLD_H / 2.0],
    zoom: 1.0,
};

/// The renderer for a window of this size, on the graphics card that the window uses. `memory`: what its tiles may take.
pub fn renderer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    memory: u64,
    kit: &Kit,
) -> anyhow::Result<TileRenderer> {
    rune::gpu::register_wgsl_compiler();
    let ms = Duration::from_millis;
    let mut r = TileRenderer::new(512, [ms(4), ms(7)], memory);
    let texture = texture(device, format, size);
    let target = wgpu_target::Target {
        device: device.clone(),
        queue: queue.clone(),
        view: texture.create_view(&Default::default()),
        texture,
        adapter: String::new(),
        width: size.0,
        height: size.1,
    };
    r.init_with(target, kit)?;
    Ok(r)
}

/// Goes on with a new renderer, when the old one has lost its GPU. All that is drawn keeps its name.
pub fn move_over(b: &mut Board, r: &mut TileRenderer, new: TileRenderer) -> anyhow::Result<()> {
    if b.drawing() {
        b.handle(Instant::now(), Input::Cancel, r)?;
    }
    let mut old = std::mem::replace(r, new);
    let (all, place) = (old.document(), old.place().clone());
    r.replace(&[], &all)?;
    r.visit(&place);
    r.use_layer(b.doc.rank(b.doc.active));
    b.show_paper(r);
    Ok(())
}

pub fn texture(d: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) -> wgpu::Texture {
    d.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// Opens a drawing. If it is shared for good, it goes on where it was left, whoever is there now.
pub fn open(
    b: &mut Board,
    path: PathBuf,
    store: &mut Store,
    r: &mut TileRenderer,
) -> anyhow::Result<()> {
    let read = read(path, r)?;
    seat(b, read, store, r);
    Ok(())
}

/// A drawing whose strokes are in a renderer already.
pub struct Read {
    pub path: PathBuf,
    bytes: Vec<u8>,
    cam: Camera,
    doc: Doc,
}

/// The part of opening that takes long, for which nothing else has to be there.
pub fn read(path: PathBuf, r: &mut TileRenderer) -> anyhow::Result<Read> {
    let bytes = std::fs::read(&path)?;
    let d = file::decode(&bytes)?;
    let (cam, doc) = (d.cam, d.doc);
    r.open_layers(d.strokes, &d.at, |s| doc.rank(s.extra().layer))?;
    Ok(Read {
        path,
        bytes,
        cam,
        doc,
    })
}

/// The other part. `r`: the renderer that has its strokes.
pub fn seat(b: &mut Board, read: Read, store: &mut Store, r: &mut TileRenderer) {
    let Read {
        path,
        bytes,
        cam,
        doc,
    } = read;
    let kept = kept::find(store.folder(), &path);
    b.as_number = kept.as_ref().map(|k| k.number);
    b.reset(cam, doc, r);
    store.use_file(path);
    if let Some(k) = kept {
        let known = k.known(&bytes);
        match known.and_then(|known| b.resume(&known, k.host, r)) {
            Ok(()) => store.kept = Some(k),
            // The drawing is there anyway.
            Err(e) => eprintln!("it is not shared any more: {e:#}"),
        }
    }
}

/// The same for the drawing that is open, after something else was on the way.
pub fn go_on(b: &mut Board, store: &Store, r: &mut TileRenderer) {
    let Some(k) = store.kept.as_ref().filter(|_| b.shared.is_none()) else {
        return;
    };
    let bytes = std::fs::read(&store.path).unwrap_or_default();
    let known = k.known(&bytes).map(|known| kept::Known {
        // It is this one, whatever was drawn since it was saved.
        sealed: true,
        ..known
    });
    if let Err(e) = known.and_then(|known| b.resume(&known, k.host, r)) {
        eprintln!("it is not shared any more: {e:#}");
    }
}

pub fn change_to(
    b: &mut Board,
    path: PathBuf,
    store: &mut Store,
    r: &mut TileRenderer,
) -> anyhow::Result<()> {
    open(b, path, store, r)?;
    store.remember()
}

pub fn start_new(b: &mut Board, store: &mut Store, r: &mut TileRenderer) {
    b.as_number = None;
    store.use_file(store.unused());
    r.load(&[]);
    let pattern = b.doc.pattern;
    let doc = Doc {
        pattern,
        ..Doc::default()
    };
    b.reset(HOME, doc, r);
}

/// The line to the others ends, and the drawing goes on alone. If it is shared for good, only until they meet again.
/// `ends`: not even then.
pub fn part(b: &mut Board, session: &mut Option<Session>, store: &mut Store, ends: bool) {
    // Whoever has shared it with nobody has not shared it.
    let alone = |k: &Kept| k.host && k.with.is_empty();
    // One only wanted to go somewhere else, and this drawing has nothing to do with that.
    let elsewhere = session.is_some() && b.shared.is_none();
    let ends = !elsewhere && (ends || store.kept.as_ref().is_none_or(alone));
    if let Some(mut s) = session.take() {
        if !ends {
            s.pause();
        }
        s.leave(b);
        // To say goodbye takes a moment.
        std::thread::spawn(move || drop(s));
    }
    if ends {
        b.unshare();
        if let Some(k) = store.kept.take() {
            k.forget();
        }
    }
}

/// Before one goes to the drawing of somebody else: what everybody has seen of this one is saved.
pub fn set_aside(
    b: &mut Board,
    session: &mut Option<Session>,
    store: &mut Store,
    r: &mut TileRenderer,
) -> anyhow::Result<()> {
    part(b, session, store, false);
    if store.kept.is_some() && b.shared.is_some() {
        store.settle();
        store.save_now(b.picture(r))?;
    }
    b.unshare();
    Ok(())
}

/// Makes this drawing one that others can have for good. Returns which one it is.
pub fn share(
    b: &mut Board,
    known: bool,
    store: &mut Store,
    r: &mut TileRenderer,
) -> anyhow::Result<Option<ShareId>> {
    if store.kept.as_ref().is_some_and(|k| k.host) && b.shared.is_some() {
        return Ok(store.kept.as_ref().map(|k| k.id));
    }
    b.share(r)?;
    if let Some(k) = store.kept.take() {
        k.forget();
    }
    // Without an identity here, nobody could know this device again.
    if known {
        let path = store.path.clone();
        store.kept = Some(Kept::host(store.folder(), &path, b.number())?);
        store.note_change();
    }
    Ok(store.kept.as_ref().map(|k| k.id))
}

/// The file of the drawing is gone. Goes on with the latest of the others, or an empty one.
pub fn leave(b: &mut Board, store: &mut Store, r: &mut TileRenderer) {
    let gone = store.path.clone();
    for other in store.all().into_iter().filter(|i| i.path != gone) {
        match change_to(b, other.path, store, r) {
            Ok(()) => return,
            Err(e) => eprintln!("not the next one: {e:#}"),
        }
    }
    start_new(b, store, r);
}

/// How this one was left the last time. Whoever is here for the first time gets a number.
pub fn settings(store: &Store) -> Settings {
    let mut s = Settings::load(store.folder());
    if s.me == 0 {
        s.introduce();
        s.save_soon(store.folder().to_path_buf());
    }
    s
}

/// Goes on with the drawing of somebody else, who has let us in. It gets a file of its own.
pub fn open_shared(
    b: &mut Board,
    d: Drawing,
    session: &mut Option<Session>,
    store: &mut Store,
    r: &mut TileRenderer,
) -> anyhow::Result<()> {
    r.open_layers(d.strokes, &d.at, |s| d.doc.rank(s.extra().layer))?;
    store.use_file(store.unused_like(&d.title));
    if let Some((id, host)) = d.kept {
        let new = Kept::guest(store.folder(), &store.path, id, d.number, host);
        store.kept = Some(new?);
    }
    b.as_number = Some(d.number);
    b.reset(d.cam, d.doc, r);
    b.joined(d.merge, r);
    if let Some(s) = session {
        s.opened(b);
    }
    // It is kept from the beginning.
    store.note_change();
    store.remember()
}

/// Saves at once, without waiting for anything: the window may be gone in a moment. Also without changes, for the view,
/// but not a drawing that is still empty.
pub fn save_now(
    rest: &crate::board::Rest,
    store: &mut Store,
    r: &mut TileRenderer,
) -> anyhow::Result<()> {
    if store.path.exists() || store.has_changes() || rest.landed() {
        let picture = rest.clone().picture(r);
        store
            .save_now(picture)
            .with_context(|| store.path.display().to_string())?;
    }
    Ok(())
}

/// The strokes that are there without a file, for measuring.
pub fn load(b: &mut Board, mut strokes: Vec<bench_core::Stroke>, r: &mut TileRenderer) {
    for (n, s) in (1..).zip(&mut strokes) {
        s.id = Id { who: 0, n };
    }
    r.load(&strokes);
    b.doc.people[0].count = strokes.len() as u32;
}
