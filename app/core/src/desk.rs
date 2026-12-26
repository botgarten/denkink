//! A board and the files it is kept in: opening, changing and beginning drawings. Every window does this the same way.

use crate::board::Board;
use crate::doc::Doc;
use crate::file;
use crate::session::{Drawing, Session};
use crate::settings::Settings;
use crate::store::Store;
use anyhow::Context as _;
use backend_capsule::TileRenderer;
use bench_core::{Id, WORLD_H, WORLD_W, camera::Camera};
use std::path::{Path, PathBuf};
use std::time::Duration;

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
) -> anyhow::Result<TileRenderer> {
    rune::gpu::register_wgsl_compiler();
    let ms = Duration::from_millis;
    let mut r = TileRenderer::new(512, [ms(4), ms(7)], memory);
    let texture = texture(device, format, size);
    r.init_on(wgpu_target::Target {
        device: device.clone(),
        queue: queue.clone(),
        view: texture.create_view(&Default::default()),
        texture,
        adapter: String::new(),
        width: size.0,
        height: size.1,
    })?;
    Ok(r)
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

pub fn open(b: &mut Board, path: &Path, r: &mut TileRenderer) -> anyhow::Result<()> {
    let d = file::read(path)?;
    let doc = d.doc;
    r.open_layers(d.strokes, &d.at, |s| doc.rank(s.extra().layer))?;
    b.as_number = None;
    b.reset(d.cam, doc, r);
    Ok(())
}

pub fn change_to(
    b: &mut Board,
    path: PathBuf,
    store: &mut Store,
    r: &mut TileRenderer,
) -> anyhow::Result<()> {
    open(b, &path, r)?;
    store.use_file(path);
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
            .save_now(&picture)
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
