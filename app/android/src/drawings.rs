//! All drawings, as a page of its own.

use crate::bar::{self, CELL};
use crate::desk::Command;
use crate::{Naming, Open, Shared, State, ask};
use denkink_core::brand::{self, color};
use denkink_core::gallery::when;
use denkink_core::icons;
use denkink_core::skin::Skin;
use denkink_core::store::{EXTENSION, Item, title_of};
use rune::tok::type_;
use rune::{
    Color, El, FileDialogOptions, Icon, ScrollSpec, SurfaceFit, TextEdit, Tx, col, el, icon, row,
    text,
};
use std::path::Path;

const EDGE: f32 = 16.0;
/// So wide at least. A phone held upright shows two beside each other.
const CARD: f32 = 150.0;

pub fn open(s: &mut State) {
    s.link.borrow_mut().open = Some(Open::Drawings);
    ask(s, Command::List);
}

/// A drawing from anywhere the system can reach. It is copied: what is drawn here stays here.
fn bring(_: &mut State, tx: &mut Tx) {
    // The system knows no such kind of file, so all of them can be chosen.
    tx.pick_files(
        FileDialogOptions::default(),
        |s: &mut State, files, _| match files {
            Ok(Some(files)) => {
                s.link.borrow_mut().close();
                ask(s, Command::Bring(files));
            }
            Ok(None) => {}
            Err(e) => s.link.borrow_mut().note = Some(format!("No file: {e}")),
        },
    );
}

pub fn view(l: &Shared, name: &TextEdit, window: [f32; 2], skin: Skin) -> El {
    let back = skin.between(color(brand::PAPER), color(brand::NIGHT));
    let wide = window[0] - l.safe[1] - l.safe[3] - 2.0 * EDGE;
    let across = (((wide + EDGE) / (CARD + EDGE)) as usize).max(1);
    let size = (wide - (across - 1) as f32 * EDGE) / across as f32;
    let size = [size.floor(), (size * 0.75).floor()];
    let mut cards = vec![new(size, skin)];
    cards.extend(
        l.gallery
            .items
            .iter()
            .enumerate()
            .map(|(i, d)| card(l, i, d, name, size, skin)),
    );
    let mut rows = Vec::new();
    let mut cards = cards.into_iter();
    loop {
        let some: Vec<El> = cards.by_ref().take(across).collect();
        if some.is_empty() {
            break;
        }
        rows.push(row().gap(EDGE).children(some));
    }
    let title = row()
        .w_full()
        .h(56.0)
        .items_center()
        .child(
            text("Denkink")
                .font(type_::TITLE)
                .color(skin.ink())
                .grow(1.0),
        )
        .child(
            bar::button(
                skin,
                "bring",
                "Open a file",
                false,
                bar::sign(skin, false, &icons::FOLDER),
            )
            .on_press(bring),
        )
        .child(
            bar::button(
                skin,
                "close",
                "Close",
                false,
                bar::sign(skin, false, &icons::CLOSE),
            )
            .on_press(|s: &mut State| s.link.borrow_mut().close()),
        );
    let all = col()
        .key("all-drawings")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(EDGE)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .children(rows)
        .child(el().h(l.safe[2].max(l.keyboard) + EDGE));
    col()
        .key("gallery")
        .absolute(0.0, 0.0)
        .size(window[0], window[1])
        .fill(back)
        .hit()
        .pl(EDGE + l.safe[3])
        .child(el().h(l.safe[0]))
        .child(title)
        .child(all)
}

fn frame([w, h]: [f32; 2], skin: Skin) -> El {
    el().size(w, h)
        .radius(14.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .center()
}

fn new(size: [f32; 2], skin: Skin) -> El {
    let plus = icon(&icons::PLUS, 30.0).color(skin.pale());
    let name = text("New drawing").font(type_::BODY).color(skin.ink());
    col()
        .key("new")
        .w(size[0])
        .role("button")
        .label("New drawing")
        .on_press(|s: &mut State| {
            s.link.borrow_mut().close();
            ask(s, Command::New);
        })
        .child(frame(size, skin).child(plus))
        .child(row().h(CELL).px(4.0).items_center().child(name))
}

fn card(l: &Shared, i: usize, item: &Item, edit: &TextEdit, size: [f32; 2], skin: Skin) -> El {
    let name = title_of(&item.path);
    let asked = l.asked.as_ref().filter(|a| a.0 == item.path).map(|a| a.1);
    let named = l.naming == Some(Naming::Drawing(item.path.clone()));
    let mut inside = frame(size, skin);
    if let Some(leaves) = asked {
        inside = inside.child(if leaves {
            sure(&item.path, skin)
        } else {
            choices(&item.path, skin)
        });
    } else {
        if let Some(px) = l.gallery.picture(&item.path) {
            let [w, h] = size.map(|v| v - 14.0);
            inside = inside
                .fill(skin.paper())
                .child(el().size(w, h).radius(7.0).pixels_fit(px, SurfaceFit::Fit));
        }
        if item.path == l.gallery.current {
            inside = inside.border(2.0, skin.accent());
        }
        if l.gallery.shared.contains(&item.path) {
            inside = inside.child(shared(size, skin));
        }
        let path = item.path.clone();
        inside = inside
            .key(format!("drawing-{i}"))
            .role("button")
            .label(name.clone())
            .on_press(move |s: &mut State| {
                s.link.borrow_mut().close();
                ask(s, Command::Open(path.clone()));
            });
    }
    let label = if named {
        crate::field(edit, skin).on_submit(crate::end_naming)
    } else {
        col()
            .child(text(name).font(type_::BODY).color(skin.ink()).max_lines(1))
            .child(
                text(when(item.changed))
                    .font(type_::LABEL)
                    .color(skin.pale()),
            )
    };
    let path = item.path.clone();
    let more = bar::button(
        skin,
        format!("more-{i}"),
        "More",
        asked.is_some(),
        icon(&icons::MORE, 20.0).color(skin.pale()),
    );
    let more = more.on_press(move |s: &mut State| {
        let mut l = s.link.borrow_mut();
        l.naming = None;
        l.asked = l.asked.is_none().then(|| (path.clone(), false));
    });
    let line = row()
        .h(CELL)
        .w_full()
        .pl(4.0)
        .items_center()
        .child(label.grow(1.0).min_w(0.0))
        .children((!named).then_some(more));
    col().w(size[0]).child(inside).child(line)
}

/// In the corner of a drawing that others have, too.
fn shared(size: [f32; 2], skin: Skin) -> El {
    el().key("shared")
        .label("Shared with others")
        .absolute(size[0] - 34.0, 6.0)
        .size(28.0, 28.0)
        .center()
        .radius(14.0)
        .fill(skin.accent())
        .inert()
        .child(icon(&icons::PEOPLE, 16.0).color(rune::Color::WHITE))
}

/// What can be done with a drawing, in the place of its picture.
fn choices(path: &Path, skin: Skin) -> El {
    let one = |key: &'static str, name, i: &'static Icon| {
        bar::button(skin, key, name, false, bar::sign(skin, false, i))
    };
    let (a, b, c) = (path.to_path_buf(), path.to_path_buf(), path.to_path_buf());
    row()
        .key("choices")
        .child(
            one("rename", "Rename", &icons::PEN).on_press(move |s: &mut State, tx: &mut Tx| {
                crate::begin_naming(s, Naming::Drawing(a.clone()), &title_of(&a), tx);
            }),
        )
        .child(one("send", "Send the file", &icons::SEND).on_press(
            move |s: &mut State, tx: &mut Tx| {
                s.link.borrow_mut().asked = None;
                send(s, &b, tx);
            },
        ))
        .child(
            one("delete", "Delete…", &icons::DELETE).on_press(move |s: &mut State| {
                s.link.borrow_mut().asked = Some((c.clone(), true));
            }),
        )
}

/// There is no trash here, so it is asked for.
fn sure(path: &Path, skin: Skin) -> El {
    let path = path.to_path_buf();
    let answer = |key: &'static str, name: &'static str, back: Color, ink: Color| {
        let e = el()
            .key(key)
            .role("button")
            .label(name)
            .size(64.0, CELL - 8.0)
            .center()
            .radius(10.0);
        e.fill(back).child(text(name).font(type_::BODY).color(ink))
    };
    col()
        .items_center()
        .gap(8.0)
        .child(text("Delete for ever?").font(type_::BODY).color(skin.ink()))
        .child(
            row()
                .gap(8.0)
                .child(
                    answer("keep", "Keep", skin.quiet(), skin.ink())
                        .on_press(|s: &mut State| s.link.borrow_mut().asked = None),
                )
                .child(
                    answer("delete-it", "Delete", skin.alarm(), Color::WHITE).on_press(
                        move |s: &mut State| {
                            s.link.borrow_mut().asked = None;
                            ask(s, Command::Delete(path.clone()));
                        },
                    ),
                ),
        )
}

/// To another app, or to another device.
pub fn send(s: &mut State, path: &Path, tx: &mut Tx) {
    debug_assert!(path.extension().is_some_and(|e| e == EXTENSION));
    // What was drawn a moment ago goes along.
    if s.link
        .borrow()
        .store
        .as_ref()
        .is_some_and(|k| k.path == path)
    {
        crate::save(s);
    }
    crate::send_file(path, tx);
}
