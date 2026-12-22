//! All drawings beside each other, with a small picture of each.

use crate::controls::{Naming, Open, Seen};
use crate::panels::Skin;
use crate::{Command, State, ask, icons};
use rune::tok::type_;
use rune::{Cursor, El, Pixels, ScrollSpec, TextStyle, Tx, col, el, row, text, text_input};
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
    /// The picture of a file as it was at a time. None: it could not be made.
    pictures: HashMap<PathBuf, (SystemTime, Option<Pixels>)>,
    pub current: PathBuf,
}

impl Gallery {
    /// Takes over what there is. Returns the files that need a new picture.
    pub fn set(&mut self, items: Vec<Item>, current: PathBuf) -> Vec<PathBuf> {
        let old = |i: &&Item| {
            let made = self.pictures.get(&i.path);
            made.is_none_or(|p| p.0 != i.changed)
        };
        let missing = items.iter().filter(old).map(|i| i.path.clone()).collect();
        (self.items, self.current) = (items, current);
        missing
    }

    pub fn put(&mut self, path: &Path, picture: Option<([u32; 2], Vec<u8>)>) {
        let Some(item) = self.items.iter().find(|i| i.path == path) else {
            return;
        };
        let px = picture.map(|([w, h], rgba)| Pixels::from_rgba(w, h, rgba));
        self.pictures.insert(path.into(), (item.changed, px));
    }
}

pub fn open(s: &mut State) {
    s.0.borrow_mut().controls.open = Some(Open::Gallery);
    ask(&s.0, Command::List);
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

pub fn view(s: &Seen, naming: Option<&Naming>, skin: Skin) -> El {
    let g = s.gallery;
    let back = if skin.dark {
        rune::oklch(0.22, 0.008, 280.0)
    } else {
        rune::oklch(0.965, 0.003, 280.0)
    };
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
        let named = naming == Some(&Naming::Drawing(item.path.clone()));
        let mut inside = frame().center().padding(8.0);
        if let Some((_, Some(px))) = g.pictures.get(&item.path) {
            let paper = el()
                .size(CARD[0] - 16.0, CARD[1] - 16.0)
                .radius(6.0)
                .pixels_fit(px, rune::SurfaceFit::Fit);
            inside = inside.fill(rune::Color::WHITE).child(paper);
        }
        if here {
            inside = inside.border(2.0, rune::oklch(0.62, 0.19, 259.0));
        }
        let open = path.clone();
        let picture = inside
            .key(format!("drawing-{i}"))
            .role("button")
            .label(name.clone())
            .on_press(move |s: &mut State| {
                s.0.borrow_mut().controls.close();
                ask(&s.0, Command::Open(open.clone()));
            });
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
                        .w_full()
                        .single_line()
                        .on_edit(|s: &mut State| &mut s.1.name)
                        .on_submit(|s: &mut State, _| crate::end_naming(s, true)),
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
        if !named {
            line = line.child(
                small(format!("rename-{i}"), "Rename", &icons::PEN).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        crate::begin_naming(s, Naming::Drawing(to.clone()), &old, tx);
                    },
                ),
            );
            // The one that is open cannot go.
            if !here {
                line = line.child(
                    small(format!("trash-{i}"), "Move to the trash", &icons::DELETE)
                        .on_press(move |s: &mut State| ask(&s.0, Command::Trash(path.clone()))),
                );
            }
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
        .child(
            text("Drawings")
                .font(TextStyle::new(22.0, 600.0))
                .color(skin.ink())
                .grow(1.0),
        )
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
