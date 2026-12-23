//! All drawings beside each other, with a small picture of each.

use crate::board::Act;
use crate::brand::{self, color};
use crate::controls::{Controls, Naming, Open, Seen};
use crate::panels::Skin;
use crate::{Command, State, act, ask, icons};
use rune::tok::type_;
use rune::{Cursor, El, Pixels, ScrollSpec, Tx, col, el, row, text, text_input};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const CARD: [f32; 2] = [220.0, 150.0];
const NAME: f32 = 34.0;
const APART: f32 = 20.0;

pub struct Item {
    pub path: PathBuf,
    pub changed: SystemTime,
}

#[derive(Default)]
pub struct Gallery {
    pub items: Vec<Item>,
    /// The picture of a file as it was at a time, on white and on dark paper. None: it could not be
    /// made.
    pictures: [HashMap<PathBuf, (SystemTime, Option<Pixels>)>; 2],
    dark: bool,
    /// The paper has changed while they are seen: the old pictures stay until the new ones are there.
    changing: bool,
    pub current: PathBuf,
}

impl Gallery {
    /// Takes over what there is. Returns the files that need a new picture.
    pub fn set(&mut self, items: Vec<Item>, current: PathBuf, dark: bool) -> Vec<PathBuf> {
        let old = |i: &&Item| {
            let made = self.pictures[usize::from(dark)].get(&i.path);
            made.is_none_or(|p| p.0 != i.changed)
        };
        let missing = items.iter().filter(old).map(|i| i.path.clone()).collect();
        (self.items, self.current, self.dark) = (items, current, dark);
        missing
    }

    fn picture(&self, path: &Path) -> Option<&Pixels> {
        let on = |dark: bool| self.pictures[usize::from(dark)].get(path);
        let old = || on(!self.dark).filter(|_| self.changing);
        on(self.dark).or_else(old)?.1.as_ref()
    }

    pub fn put(&mut self, path: &Path, dark: bool, picture: Option<([u32; 2], Vec<u8>)>) {
        let Some(item) = self.items.iter().find(|i| i.path == path) else {
            return;
        };
        let px = picture.map(|([w, h], rgba)| Pixels::from_rgba(w, h, rgba));
        self.pictures[usize::from(dark)].insert(path.into(), (item.changed, px));
    }
}

/// Day or night, for the drawings as well.
pub fn change_paper(s: &mut State, dark: bool) {
    s.0.borrow_mut().gallery.changing = true;
    act(s, Act::Dark(dark));
    ask(&s.0, Command::List);
}

pub fn open(s: &mut State) {
    s.0.borrow_mut().gallery.changing = false;
    s.0.borrow_mut().controls.show(Open::Gallery);
    ask(&s.0, Command::List);
}

/// Whether the drawing that was asked about goes to the trash.
pub fn answer(s: &mut State, yes: bool) {
    let path = s.0.borrow_mut().controls.leaving.take();
    if let Some(path) = path.filter(|_| yes) {
        ask(&s.0, Command::Trash(path));
    }
}

/// The question, over the picture of the drawing.
fn question(path: &Path, name: &str, skin: Skin) -> El {
    let button = |key: &'static str, name: &'static str, yes: bool| {
        let (back, over, ink) = if yes {
            (skin.alarm(), skin.alarm(), rune::Color::WHITE)
        } else {
            (skin.quiet(), skin.edge(), skin.ink())
        };
        el().key(key)
            .role("button")
            .label(name)
            .size(86.0, 30.0)
            .center()
            .radius(8.0)
            .fill(back)
            .hover(over)
            .cursor(Cursor::Default)
            .keyboard_focus_only()
            .on_press(move |s: &mut State| answer(s, yes))
            .child(text(name).font(type_::BODY).color(ink))
    };
    // Two drawings can have the same name.
    let folder = path.parent().and_then(Path::file_name);
    let folder = folder.map_or_else(String::new, |f| f.to_string_lossy().into());
    col()
        .key("question")
        .size(CARD[0], CARD[1])
        .radius(12.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .items_center()
        .px(12.0)
        .child(el().h(26.0))
        .child(
            text(format!("Delete “{}”?", crate::panels::short(name)))
                .font(type_::BODY)
                .color(skin.ink())
                .max_lines(1),
        )
        .child(el().h(4.0))
        .child(
            text(format!("From {folder} to the trash"))
                .font(type_::LABEL)
                .color(skin.pale())
                .max_lines(1),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .gap(10.0)
                .child(button("keep", "Cancel", false))
                .child(button("leave", "Delete", true)),
        )
        .child(el().h(18.0))
}

/// "Today", "Yesterday" or the day.
fn when(t: SystemTime) -> String {
    let now = SystemTime::now();
    let days = |t: SystemTime| {
        t.duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
            / 86_400
    };
    match days(now).saturating_sub(days(t)) {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        n @ 2..=6 => format!("{n} days ago"),
        _ => crate::store::date(t),
    }
}

pub fn view(s: &Seen, c: &Controls, skin: Skin) -> El {
    let g = s.gallery;
    let back = skin.between(color(brand::PAPER), color(brand::NIGHT));
    let width = s.window[0];
    let across = (((width - 2.0 * 40.0 + APART) / (CARD[0] + APART)).floor() as usize).max(1);
    let frame = || {
        el().size(CARD[0], CARD[1])
            .radius(12.0)
            .fill(skin.fill())
            .border(1.0, skin.edge())
            .hover(skin.quiet())
            .cursor(Cursor::Default)
    };
    let new = col()
        .key("new")
        .w(CARD[0])
        .role("button")
        .label("New drawing")
        .on_press(|s: &mut State| {
            s.0.borrow_mut().controls.close();
            ask(&s.0, Command::New);
        })
        .child(
            frame()
                .center()
                .child(rune::icon(&icons::PLUS, 28.0).color(skin.pale())),
        )
        .child(
            row()
                .h(NAME)
                .items_center()
                .px(4.0)
                .child(text("New drawing").font(type_::BODY).color(skin.ink())),
        );
    let card = |(i, item): (usize, &Item)| {
        let name = crate::title_of(&item.path);
        let (path, old) = (item.path.clone(), name.clone());
        let here = item.path == g.current;
        let named = c.naming == Some(Naming::Drawing(item.path.clone()));
        let leaving = c.leaving.as_ref() == Some(&item.path);
        let mut inside = frame().center().padding(8.0);
        if let Some(px) = g.picture(&item.path) {
            let paper = el()
                .size(CARD[0] - 16.0, CARD[1] - 16.0)
                .radius(6.0)
                .pixels_fit(px, rune::SurfaceFit::Fit);
            inside = inside.fill(skin.paper()).child(paper);
        }
        if here {
            inside = inside.border(2.0, skin.accent());
        }
        let open = path.clone();
        let picture = if leaving {
            question(&item.path, &name, skin)
        } else {
            inside
                .key(format!("drawing-{i}"))
                .role("button")
                .label(name.clone())
                .on_press(move |s: &mut State| {
                    s.0.borrow_mut().controls.close();
                    ask(&s.0, Command::Open(open.clone()));
                })
        };
        let label = if named {
            el().grow(1.0)
                .min_w(0.0)
                .px(6.0)
                .py(3.0)
                .radius(6.0)
                .fill(skin.quiet())
                .child(
                    text_input(s.name, type_::BODY)
                        .key("name")
                        .color(skin.ink())
                        .caret(skin.accent(), skin.chosen())
                        .w_full()
                        .single_line()
                        .on_edit(|s: &mut State| &mut s.1.name)
                        .on_submit(|s: &mut State, _| crate::end_naming(s)),
                )
        } else {
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(name).font(type_::BODY).color(skin.ink()).max_lines(1))
                .child(
                    text(when(item.changed))
                        .font(type_::LABEL)
                        .color(skin.pale()),
                )
        };
        let small = |key: String, help: &str, i| {
            skin.button(
                key,
                [help, ""],
                false,
                rune::icon(i, 17.0).color(skin.pale()),
            )
            .size(26.0, 26.0)
            .radius(7.0)
        };
        let to = path.clone();
        let mut line = row()
            .h(NAME + 6.0)
            .w_full()
            .items_center()
            .px(4.0)
            .gap(2.0)
            .child(label);
        if !named && !leaving {
            line = line.child(
                small(format!("rename-{i}"), "Rename", &icons::PEN).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        crate::begin_naming(s, Naming::Drawing(to.clone()), &old, tx);
                    },
                ),
            );
            line = line.child(
                small(format!("trash-{i}"), "Delete…", &icons::DELETE).on_press(
                    move |s: &mut State| {
                        let controls = &mut s.0.borrow_mut().controls;
                        (controls.naming, controls.leaving) = (None, Some(path.clone()));
                    },
                ),
            );
        }
        col().w(CARD[0]).child(picture).child(line)
    };
    let mut cards: Vec<El> = vec![new];
    cards.extend(g.items.iter().enumerate().map(card));
    let mut rows: Vec<El> = Vec::new();
    let mut cards = cards.into_iter();
    loop {
        let some: Vec<El> = cards.by_ref().take(across).collect();
        if some.is_empty() {
            break;
        }
        rows.push(row().gap(APART).children(some));
    }
    let title = row()
        .w_full()
        .h(52.0)
        .items_center()
        .child(brand::head(skin))
        .child(el().grow(1.0))
        .child(
            skin.button(
                "close",
                ["Close", "Esc"],
                false,
                rune::icon(&icons::CLOSE, 20.0).color(skin.ink()),
            )
            .on_press(|s: &mut State| s.0.borrow_mut().controls.close()),
        );
    col()
        .key("gallery")
        .absolute(0.0, 0.0)
        .size(s.window[0], s.window[1])
        .fill(back)
        .cursor(Cursor::Default)
        .px(40.0)
        // Below the window's own buttons.
        .child(el().h(28.0))
        .child(title)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(APART)
                .py(8.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .children(rows)
                .child(el().h(30.0)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both papers have pictures of their own, and one that comes late does not take the other's place.
    #[test]
    fn at_night_the_pictures_are_dark() {
        let (path, changed) = (PathBuf::from("/a.strokes"), SystemTime::now());
        let items = || {
            vec![Item {
                path: path.clone(),
                changed,
            }]
        };
        let mut g = Gallery::default();
        let shown = |g: &Gallery| g.picture(&path).is_some();
        assert_eq!(g.set(items(), path.clone(), false), [path.clone()]);
        assert_eq!(g.set(items(), path.clone(), true), [path.clone()]);
        g.put(&path, false, Some(([1, 1], vec![255; 4])));
        assert!(!shown(&g));
        // Only if it was seen before.
        g.changing = true;
        assert!(shown(&g));
        g.changing = false;
        g.put(&path, true, Some(([1, 1], vec![17, 19, 28, 255])));
        assert!(shown(&g));
        for dark in [false, true] {
            assert!(g.set(items(), path.clone(), dark).is_empty() && shown(&g));
        }
    }
}
