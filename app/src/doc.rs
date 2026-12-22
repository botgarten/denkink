//! What a drawing has besides its strokes: layers, places to come back to, and the paper.

use backend_capsule::Pattern;
use bench_core::{camera::Camera, deep::Place};

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// Strokes know their layer by this number.
    pub id: u16,
    pub name: String,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub name: String,
    pub at: Place,
    pub cam: Camera,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    /// Bottom first. Never empty.
    pub layers: Vec<Layer>,
    /// The number of the layer that is drawn on.
    pub active: u16,
    pub marks: Vec<Mark>,
    pub pattern: Pattern,
}

/// The rank of a layer has to fit a byte.
pub const MOST_LAYERS: usize = 200;

impl Default for Doc {
    fn default() -> Self {
        Self {
            layers: vec![Layer {
                id: 0,
                name: "Layer 1".into(),
                visible: true,
            }],
            active: 0,
            marks: Vec::new(),
            pattern: Pattern::None,
        }
    }
}

impl Doc {
    /// Where a layer is among the others.
    pub fn rank(&self, id: u16) -> u8 {
        let at = self.layers.iter().position(|l| l.id == id);
        at.unwrap_or(0) as u8
    }

    pub fn is_visible(&self, id: u16) -> bool {
        self.layers
            .iter()
            .find(|l| l.id == id)
            .is_none_or(|l| l.visible)
    }

    /// The visible layer that is closest to the active one, rather above it than below.
    pub fn nearest_visible(&self) -> Option<u16> {
        let active = usize::from(self.rank(self.active));
        let shown = self.layers.iter().enumerate().filter(|(_, l)| l.visible);
        let nearest = shown.min_by_key(|(i, _)| (i.abs_diff(active), *i < active));
        nearest.map(|(_, l)| l.id)
    }

    pub fn layer(&mut self, id: u16) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.id == id)
    }

    /// Adds a layer above the active one and draws on it.
    pub fn add_layer(&mut self) {
        if self.layers.len() >= MOST_LAYERS {
            return;
        }
        let id = self.layers.iter().map(|l| l.id + 1).max().unwrap_or(0);
        let number = (1..).find(|n| {
            let name = format!("Layer {n}");
            self.layers.iter().all(|l| l.name != name)
        });
        let layer = Layer {
            id,
            name: format!("Layer {}", number.unwrap_or(1)),
            visible: true,
        };
        let above = usize::from(self.rank(self.active)) + 1;
        self.layers.insert(above, layer);
        self.active = id;
    }

    /// Up or down by one.
    pub fn move_layer(&mut self, id: u16, up: bool) {
        let at = usize::from(self.rank(id));
        let to = if up { at + 1 } else { at.wrapping_sub(1) };
        if to < self.layers.len() {
            self.layers.swap(at, to);
        }
    }

    pub fn remove_layer(&mut self, id: u16) {
        if self.layers.len() > 1 {
            let at = usize::from(self.rank(id));
            self.layers.remove(at);
            if self.active == id {
                self.active = self.layers[at.saturating_sub(1)].id;
            }
        }
    }

    /// Up or down by one. The first one is the uppermost.
    pub fn move_mark(&mut self, i: usize, up: bool) {
        let to = if up { i.wrapping_sub(1) } else { i + 1 };
        if i < self.marks.len() && to < self.marks.len() {
            self.marks.swap(i, to);
        }
    }

    /// After an undo or a redo that led to `then`. `marks`: it was about places, otherwise about
    /// layers. The other ones stay as they are now, and so do
    /// names and what is hidden.
    pub fn back_to(&mut self, then: Self, marks: bool) {
        if marks {
            let now = std::mem::replace(&mut self.marks, then.marks);
            for m in &mut self.marks {
                if let Some(n) = now.iter().find(|n| n.at == m.at && n.cam == m.cam) {
                    m.name.clone_from(&n.name);
                }
            }
            return;
        }
        let now = std::mem::replace(&mut self.layers, then.layers);
        self.active = then.active;
        for l in &mut self.layers {
            if let Some(n) = now.iter().find(|n| n.id == l.id) {
                l.name.clone_from(&n.name);
                l.visible = n.visible;
            }
        }
    }

    pub fn new_mark_name(&self) -> String {
        let free = |n: &u32| {
            let name = format!("Place {n}");
            self.marks.iter().all(|m| m.name != name)
        };
        format!("Place {}", (1..).find(free).unwrap_or(1))
    }
}
