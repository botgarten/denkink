//! What the controls look like: colors for white and for dark paper, surfaces and buttons.

use crate::brand::{self, clear, color};
use rune::{Color, Cursor, El, Icon, el, icon};

/// Points: a button, and the edge around what is on a surface.
pub const CELL: f32 = 36.0;
pub const PADDING: f32 = 6.0;

/// The colors of the controls.
#[derive(Clone, Copy)]
pub struct Skin {
    /// From 0 to 1, as dark as the paper.
    pub dark: f32,
}

impl Skin {
    /// Between a color on white paper and one on dark paper.
    pub fn between(self, white: Color, dark: Color) -> Color {
        let (t, a, b) = (self.dark.clamp(0.0, 1.0), white, dark);
        let part = |a: f32, b: f32| a + (b - a) * t;
        // The ends stay exactly what they are.
        match t {
            0.0 => a,
            1.0 => b,
            _ => Color {
                r: part(a.r, b.r),
                g: part(a.g, b.g),
                b: part(a.b, b.b),
                a: part(a.a, b.a),
            },
        }
    }

    pub fn ink(self) -> Color {
        self.between(color(brand::INK), Color::srgba_u8(236, 239, 250, 255))
    }

    pub fn pale(self) -> Color {
        let (white, dark) = ([101, 109, 134], [152, 159, 184]);
        self.between(color(white), color(dark))
    }

    pub fn fill(self) -> Color {
        self.between(Color::WHITE, color([30, 34, 49]))
    }

    /// Below the pointer.
    pub fn quiet(self) -> Color {
        self.between(clear(brand::INK, 0.06), clear([255; 3], 0.09))
    }

    pub fn edge(self) -> Color {
        self.between(clear(brand::INK, 0.10), clear([255; 3], 0.11))
    }

    /// What is in use, and what was found.
    pub fn accent(self) -> Color {
        self.between(color(brand::BLUE), color([110, 162, 255]))
    }

    /// Behind it.
    pub fn chosen(self) -> Color {
        self.between(clear(brand::BLUE, 0.12), clear(brand::BLUE, 0.30))
    }

    /// What one draws on.
    pub fn paper(self) -> Color {
        self.between(Color::WHITE, color(brand::NIGHT))
    }

    /// The same, but quieter, for something large.
    pub fn tint(self) -> Color {
        self.between(clear(brand::BLUE, 0.08), clear(brand::BLUE, 0.13))
    }

    /// Over what does not matter for the moment.
    pub fn veil(self) -> Color {
        self.between(clear(brand::PAPER, 0.62), clear(brand::NIGHT, 0.66))
    }

    /// Behind what takes something away.
    pub fn good(self) -> Color {
        color(brand::PENS[3])
    }

    pub fn alarm(self) -> Color {
        color([214, 44, 62])
    }

    pub fn shade(self) -> Color {
        let dark = clear([4, 5, 10], 0.45);
        self.between(clear(brand::INK, 0.14), dark)
    }

    pub fn surface(self, key: &'static str, [x, y, w, h]: [f32; 4]) -> El {
        el().key(key)
            .size(w, h)
            .absolute(x, y)
            .padding(PADDING)
            .radius(14.0)
            .fill(self.fill())
            .border(1.0, self.edge())
            .shadow(4.0, 18.0, self.shade())
    }

    pub fn sign(self, i: &'static Icon) -> El {
        icon(i, 20.0).color(self.ink())
    }

    /// `help`: what it does, and the key that does the same.
    pub fn button(self, key: impl Into<String>, help: [&str; 2], on: bool, inside: El) -> El {
        let e = el()
            .key(key.into())
            .role("button")
            .label(help[0])
            .help(help[0])
            .help_keys([keys(help[1])])
            .help_above()
            .size(CELL, CELL)
            .center()
            .radius(9.0)
            .hover(self.quiet())
            .cursor(Cursor::Default)
            .keyboard_focus_only()
            .child(inside);
        if on {
            e.fill(self.chosen()).hover(self.chosen())
        } else {
            e
        }
    }

    /// The picture on a button for something that is in use, or not.
    pub fn sign_if(self, on: bool, i: &'static Icon) -> El {
        icon(i, 20.0).color(if on { self.accent() } else { self.ink() })
    }

    pub fn small(self, key: String, help: [&str; 2], i: &'static Icon) -> El {
        let e = self.button(key, help, false, icon(i, 17.0).color(self.pale()));
        e.size(26.0, 26.0).radius(7.0)
    }
}

/// Keys as they are called here. The Mac has signs for them, and everywhere else they are words: `⇧⌘G` is Ctrl+Shift+G. The
/// same for several of them in a line, between other words.
pub fn keys(signs: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(any(target_os = "linux", windows)) {
        in_words(signs).into()
    } else {
        signs.into()
    }
}

fn in_words(signs: &str) -> String {
    const HELD: [(char, &str); 3] = [('⌘', "Ctrl+"), ('⌥', "Alt+"), ('⇧', "Shift+")];
    const OTHERS: [(char, &str); 4] = [
        ('↩', "Enter"),
        ('⇥', "Tab"),
        ('⌫', "Backspace"),
        ('⎋', "Esc"),
    ];
    let (mut all, mut held) = (String::new(), Vec::new());
    for c in signs.chars() {
        if HELD.iter().any(|h| h.0 == c) {
            held.push(c);
            continue;
        }
        // They are always said in the same sequence.
        all.extend(HELD.iter().filter(|h| held.contains(&h.0)).map(|h| h.1));
        held.clear();
        match OTHERS.iter().find(|o| o.0 == c) {
            Some(o) => all += o.1,
            None => all.push(c),
        }
    }
    all
}

/// A text about what one touches, with the word for it that is used here.
pub fn words(text: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(any(target_os = "linux", windows)) && text.contains("trackpad") {
        text.replace("trackpad", "touchpad").into()
    } else {
        text.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_names_where_they_have_no_signs() {
        for (signs, is) in [
            ("", ""),
            ("B", "B"),
            ("⌘C", "Ctrl+C"),
            ("⇧⌘G", "Ctrl+Shift+G"),
            ("⇧J", "Shift+J"),
            ("⌥↑", "Alt+↑"),
            ("⇧↩", "Shift+Enter"),
            (
                "⌥↑↓ sort  ↩ name  ⌫ delete",
                "Alt+↑↓ sort  Enter name  Backspace delete",
            ),
            (
                "Draw together with others (⇧J)",
                "Draw together with others (Shift+J)",
            ),
            ("right click", "right click"),
        ] {
            assert_eq!(in_words(signs), is, "{signs}");
        }
        let here = cfg!(any(target_os = "linux", windows));
        assert_eq!(keys("⌘[") == "⌘[", !here);
        assert_eq!(words("Draw with the trackpad").ends_with("touchpad"), here);
    }
}
