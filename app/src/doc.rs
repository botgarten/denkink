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

    pub fn new_mark_name(&self) -> String {
        let free = |n: &u32| {
            let name = format!("Place {n}");
            self.marks.iter().all(|m| m.name != name)
        };
        format!("Place {}", (1..).find(free).unwrap_or(1))
    }
}
