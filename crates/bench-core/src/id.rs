//! What a thing of a drawing is called: who made it, and the how-manieth of theirs it is.

/// Strokes, groups, layers and places all have one, and none has that of another. It never changes, and it is
/// never given again, also not after the thing is gone.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id {
    /// A place in the list of participants of the drawing, which only grows.
    pub who: u16,
    /// Counts from 1.
    pub n: u32,
}

impl Id {
    /// No group, or a stroke that is not a part of the drawing yet. As a layer: the one that every drawing
    /// has from the beginning.
    pub const NONE: Self = Self { who: 0, n: 0 };

    pub fn is_none(self) -> bool {
        self == Self::NONE
    }

    pub fn is_some(self) -> bool {
        !self.is_none()
    }
}

impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}", self.who, self.n)
    }
}

impl std::fmt::Debug for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{self}")
    }
}
