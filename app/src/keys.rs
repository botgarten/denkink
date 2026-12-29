//! All keys on one page, and the quiet word in the corner that leads there.

use crate::State;
use crate::controls::{self, Open, Rect};
use crate::icons;
use crate::panels::Skin;
use rune::tok::type_;
use rune::{Cursor, Curve, Easing, El, Icon, ScrollSpec, Transition, col, el, icon, row, text};

type Key = (&'static str, &'static [&'static str]);

/// What the mouse and the trackpad do: a sign, what happens, and how.
const HANDS: [(&Icon, &str, &str); 4] = [
    (&icons::PEN, "Draw", "Press and drag"),
    (
        &icons::HAND,
        "Move the paper",
        "Two fingers, or hold the right button",
    ),
    (
        &icons::SEARCH,
        "Zoom in and out, without end",
        "Pinch, or turn the wheel",
    ),
    (
        &icons::EMPTY,
        "Get a neat shape",
        "Rest at the end of a stroke",
    ),
];

const RIGHT: &str = "right click";

/// Several keys behind one name do one thing each.
pub const GROUPS: [(&str, &[Key]); 6] = [
    (
        "Tools",
        &[
            ("Pen", &["B"]),
            ("Marker", &["M"]),
            ("Glowing pen", &["S"]),
            ("Eraser", &["E"]),
            ("Text", &["W"]),
            ("Card", &["W", "W"]),
            ("Arrow", &["A"]),
            ("Dashed arrow", &["A", "A"]),
            ("Choose", &["V"]),
            ("Move and bend", &["D"]),
            ("Take a color", &["I"]),
        ],
    ),
    (
        "Color and width",
        &[
            ("Colors", &["1–6"]),
            ("Thinner, thicker", &["-", "+"]),
            ("Color inside a shape", &["C"]),
        ],
    ),
    (
        "View",
        &[
            ("Show everything", &["F"]),
            ("Actual size", &["0"]),
            ("Day and night", &["N"]),
            ("Paper", &["P"]),
            ("Draw with the trackpad", &["T"]),
            ("Hide controls", &["H"]),
        ],
    ),
    (
        "Places and layers",
        &[
            ("Places, layers", &["K", "L"]),
            ("New place, new layer", &["⇧K", "⇧L"]),
            ("Fly from place to place", &["←", "→"]),
            ("Table for agents", &["J"]),
            ("Draw together", &["⇧J"]),
            ("Microphone, camera", &["⇧M", "⇧V"]),
            ("Question to agents", &["W", "W", "W"]),
            ("Write the next card", &["⌘↩"]),
        ],
    ),
    (
        "Change",
        &[
            ("Undo, redo", &["U", "⇧U"]),
            ("Choose everything", &["⌘A"]),
            ("Cut, copy, paste", &["⌘X", "⌘C", "⌘V"]),
            ("Group, ungroup", &["⌘G", "⇧⌘G"]),
            ("To the back, to the front", &["⌘[", "⌘]"]),
            ("Lock", &["⇧⌘L"]),
            ("Delete, also what was just drawn", &["⌫"]),
        ],
    ),
    (
        "Drawings",
        &[
            ("All drawings", &["G"]),
            ("Search", &["⌘F"]),
            ("New, open", &["⌘N", "⌘O"]),
            ("Save as", &["⇧⌘S"]),
            ("Insert an image", &["⇧⌘I"]),
            ("Export", &["⇧⌘E"]),
            ("Menu at the pointer", &[RIGHT]),
        ],
    ),
];

const ROW: f32 = 27.0;
const TITLE: f32 = 26.0;
/// Below a group.
const REST: f32 = 18.0;
/// Keys that are called by words take more room than the signs of the Mac.
const COLUMN: f32 = if cfg!(target_os = "macos") {
    258.0
} else {
    322.0
};
const APART: f32 = 36.0;
const ROOM: f32 = 28.0;
const HEAD: f32 = 44.0;
const HAND: f32 = 66.0;
/// To the window's edge, at least.
const EDGE: f32 = 20.0;

fn cap(sign: &str, skin: Skin) -> El {
    el().h(20.0)
        .min_w(20.0)
        .px(if sign.chars().count() > 1 { 6.0 } else { 0.0 })
        .center()
        .radius(5.0)
        .fill(skin.quiet())
        .border(1.0, skin.edge())
        .child(text(sign.to_string()).font(type_::LABEL).color(skin.ink()))
}

/// Keys that are held together stand close together.
fn caps(keys: &str, skin: Skin) -> El {
    // Not letters one after the other, but words.
    if keys.contains(['–', ' ']) {
        return cap(keys, skin);
    }
    let here = crate::skin::keys(keys);
    if here != keys {
        return row().gap(3.0).children(
            here.split_inclusive('+')
                .map(|k| cap(k.strip_suffix('+').unwrap_or(k), skin)),
        );
    }
    let one = |c: char| cap(c.encode_utf8(&mut [0; 4]), skin);
    row().gap(3.0).children(keys.chars().map(one))
}

/// In the lower right corner. Hardly there until the pointer comes.
pub fn hint([x, y, w, h]: Rect, lit: bool, away: bool, skin: Skin) -> El {
    let seen = match (away, lit) {
        (true, _) => 0.0,
        (_, true) => 1.0,
        _ => 0.42,
    };
    let ink = if lit { skin.ink() } else { skin.pale() };
    row()
        .key("hotkeys")
        .role("button")
        .label("Hotkeys")
        .absolute(x, y)
        .size(w, h)
        .items_center()
        .center()
        .gap(7.0)
        .radius(8.0)
        .cursor(Cursor::Default)
        .keyboard_focus_only()
        .opacity(seen)
        .opacity_motion(Curve::tween(0.2, Easing::EASE_OUT))
        .on_press(|s: &mut State| s.0.borrow_mut().controls.toggle(Open::Keys))
        .child(text("Hotkeys").font(type_::LABEL).color(ink))
        .child(cap("?", skin))
}

fn tall((_, keys): &(&str, &[Key])) -> f32 {
    TITLE + keys.len() as f32 * ROW + REST
}

/// The groups in so many columns, one after the other. They are ordered so that this is about even.
fn columns(n: usize) -> Vec<(f32, Vec<usize>)> {
    let all: Vec<usize> = (0..GROUPS.len()).collect();
    let column = |c: &[usize]| (c.iter().map(|&i| tall(&GROUPS[i])).sum(), c.to_vec());
    all.chunks(GROUPS.len().div_ceil(n)).map(column).collect()
}

fn hands(across: usize, wide: f32, skin: Skin) -> El {
    let w = (wide - 12.0 * (across - 1) as f32) / across as f32;
    let one = |(sign, what, how): &(&'static Icon, &'static str, &'static str)| {
        row()
            .size(w, HAND)
            .items_center()
            .gap(12.0)
            .px(14.0)
            .radius(12.0)
            .fill(skin.tint())
            .child(icon(sign, 22.0).color(skin.accent()))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(
                        text(*what)
                            .font(type_::TITLE)
                            .color(skin.ink())
                            .max_lines(1),
                    )
                    .child(
                        text(*how)
                            .font(type_::LABEL)
                            .color(skin.pale())
                            .max_lines(1),
                    ),
            )
    };
    let rows = HANDS.chunks(across);
    col()
        .gap(12.0)
        .children(rows.map(|r| row().gap(12.0).children(r.iter().map(one))))
}

/// Over everything. Any press closes it.
pub fn page(window: [f32; 2], skin: Skin) -> El {
    let fits = |n: usize| {
        let wide = n as f32 * (COLUMN + APART) - APART;
        (wide, wide + 2.0 * (ROOM + EDGE) <= window[0])
    };
    let n = (2..=3).rev().find(|&n| fits(n).1).unwrap_or(1);
    let wide = fits(n).0;
    let across = if n == 1 { 1 } else { 2 };
    let columns = columns(n);
    let rows = HANDS.len().div_ceil(across) as f32;
    let hands_tall = rows * (HAND + 12.0) - 12.0;
    let longest = columns.iter().map(|c| c.0).fold(0.0, f32::max) - REST;
    let whole = 2.0 * ROOM + HEAD + hands_tall + REST + 4.0 + longest;
    let size = [wide + 2.0 * ROOM, whole.min(window[1] - 2.0 * EDGE)];
    let at = [0, 1].map(|i| ((window[i] - size[i]) / 2.0).round());
    let group = |&i: &usize| {
        let (name, keys) = GROUPS[i];
        let line = |&(name, keys): &Key| {
            row()
                .w_full()
                .h(ROW)
                .items_center()
                .child(
                    text(crate::skin::words(name).to_string())
                        .font(type_::BODY)
                        .color(skin.ink())
                        .grow(1.0)
                        .max_lines(1),
                )
                .child(row().gap(9.0).children(keys.iter().map(|k| caps(k, skin))))
        };
        col()
            .w_full()
            .child(
                el().h(TITLE)
                    .child(text(name).font(type_::SECTION).color(skin.accent())),
            )
            .children(keys.iter().map(line))
            .child(el().h(REST))
    };
    let column = |(_, all): &(f32, Vec<usize>)| col().w(COLUMN).children(all.iter().map(group));
    let head = row()
        .w_full()
        .h(HEAD)
        .child(
            text("Hotkeys")
                .font(rune::TextStyle::new(20.0, 650.0))
                .color(skin.ink())
                .grow(1.0),
        )
        .child(
            text("A click or a quick move closes this")
                .font(type_::LABEL)
                .color(skin.pale()),
        );
    let card = col()
        .key("keys-card")
        .absolute(at[0], at[1])
        .size(size[0], size[1])
        .radius(20.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .shadow(12.0, 48.0, skin.shade())
        .transition(Transition::opacity().combined(Transition::scale(0.97)))
        .child(
            col()
                .size(size[0], size[1])
                .padding(ROOM)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(head)
                .child(hands(across, wide, skin))
                .child(el().h(REST + 4.0))
                .child(row().gap(APART).children(columns.iter().map(column))),
        );
    el().key("keys")
        .absolute(0.0, 0.0)
        .size(window[0], window[1])
        .fill(skin.veil())
        .cursor(Cursor::Default)
        .label("Hotkeys")
        .transition(Transition::opacity())
        .on_press(|s: &mut State| s.0.borrow_mut().controls.close())
        .child(card)
}

/// So long the pointer rests on the word before the page comes by itself.
pub const HOLD: std::time::Duration = std::time::Duration::from_secs(1);
/// Farther than this, pt, in less than `FLICK_TIME` is a quick move.
pub const FLICK: f32 = 170.0;
pub const FLICK_TIME: std::time::Duration = std::time::Duration::from_millis(150);

/// Where the word is, if there is room beside the bar.
pub fn hint_area(window: [f32; 2]) -> Option<Rect> {
    const SIZE: [f32; 2] = [94.0, 28.0];
    let edge = 14.0;
    let r = [
        window[0] - edge - SIZE[0],
        window[1] - edge - SIZE[1],
        SIZE[0],
        SIZE[1],
    ];
    (r[0] > controls::bar_end(window) + 12.0).then_some(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fields;
    use rune::{LogicalKey, Tx};

    /// Whatever is promised here does something. (What the clipboard and the search do is left out: the
    /// first belongs to the person, the second is not a key of its own function. Return is one only while typing.)
    #[test]
    fn every_key_on_the_page_works() {
        let dir = std::env::temp_dir().join(format!("denkink-keys-{}", std::process::id()));
        for keys in GROUPS.iter().flat_map(|g| g.1).flat_map(|k| k.1) {
            if ["⌘V", "⌘F", "↩", "⌘↩"].contains(keys) {
                continue;
            }
            let shared = crate::Link::default();
            if *keys == RIGHT {
                let c = &mut shared.borrow_mut().controls;
                assert!(!c.right(true) && c.right(false));
                continue;
            }
            {
                let mut s = shared.borrow_mut();
                s.store = Some(crate::store::Store::new(dir.clone()));
                s.doc.marks.push(crate::doc::Mark {
                    id: bench_core::Id::NONE,
                    name: "A".into(),
                    at: bench_core::deep::Place::root(),
                    cam: crate::HOME,
                });
            }
            let mut state = State(shared, Fields::default());
            let (shift, cmd) = (keys.contains('⇧'), keys.contains('⌘'));
            let sign = keys.trim_start_matches(['⇧', '⌘']).chars().next().unwrap();
            let key = match sign {
                '←' => LogicalKey::Named("ArrowLeft".into()),
                '→' => LogicalKey::Named("ArrowRight".into()),
                '⌫' => LogicalKey::Named("Backspace".into()),
                c => LogicalKey::Character(c.to_lowercase().to_string()),
            };
            let tx = &mut Tx::default();
            let done = if cmd {
                crate::on_shortcut(&mut state, &key, shift, tx)
            } else {
                crate::on_list(&mut state, &key, shift, false, tx)
                    || crate::on_key(&mut state, &key, shift, tx)
            };
            assert!(done, "{keys}");
        }
        // Nothing was saved, so it may not be there.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_columns_are_about_as_long() {
        for n in 1..=3 {
            let all = columns(n);
            assert_eq!(all.iter().map(|c| c.1.len()).sum::<usize>(), GROUPS.len());
            let long = |f: fn(f32, f32) -> f32, from: f32| all.iter().map(|c| c.0).fold(from, f);
            let (most, least) = (long(f32::max, 0.0), long(f32::min, 1e6));
            assert!(most - least < 130.0, "{n}: {all:?}");
        }
    }
}
