//! What somebody who thinks along has found in the internet: cards like those of the table, with an image and where that is
//! from, but on the canvas beside what they are about.

use super::super::cards::{Form, Sizes};
use super::{Board, Card, P, Plan};
use crate::board::with;
use backend_capsule::{Drawn, TileRenderer};
use bench_core::{Extra, Fill, ImageData};
use std::sync::Arc;

/// So many at once.
pub const FINDS: usize = 4;
/// Between two of them, in points.
const GAP: f64 = 18.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub title: String,
    pub text: String,
    /// The page where it is, and whoever has found it.
    pub source: String,
    pub by: String,
    /// The address of its image, and that once it is loaded.
    pub picture: String,
    pub image: Option<Arc<ImageData>>,
    /// What it is about: a box, in pixels. None: it does not matter.
    pub near: Option<[f64; 4]>,
}

impl Board {
    /// The strokes of them, beside each other or below, where the most room is close by. `taken`: boxes that are not free, in
    /// pixels. If there is no room at all they are at `under`, or below that if something is there: the canvas goes on outside of
    /// the window.
    pub(in crate::board) fn found_cards(
        &mut self,
        all: &[&Found],
        taken: &[[f64; 4]],
        under: f64,
        color: [u8; 4],
        r: &mut TileRenderer,
    ) -> Vec<Drawn> {
        let all = &all[..all.len().min(FINDS)];
        let who = self.doc.me;
        let plans: Vec<Plan> = all
            .iter()
            .map(|f| Plan {
                who,
                id: self.id_for(who),
                group: self.id_for(who),
                card: Card {
                    author: f.by.clone(),
                    agent: true,
                    source: f.source.clone(),
                    ..Card::default()
                },
                title: &f.title,
                text: &f.text,
                inks: Default::default(),
                image: f.image.clone().map(|i| (self.id_for(who), i)),
                color: Some(color),
            })
            .collect();
        let sizes: Vec<Sizes> = plans.iter().map(Plan::sizes).collect();
        let size = |i: usize| sizes[i].size;
        let Some(count) = plans.len().checked_sub(1) else {
            return Vec::new();
        };
        let long = |of: usize| (0..=count).map(|i| size(i)[of]).sum::<f64>() + GAP * count as f64;
        let wide = |of: usize| (0..=count).map(|i| size(i)[of]).fold(0.0, f64::max);
        let near = all.iter().find_map(|f| f.near);
        let middle = self.size.map(|v| v / 2.0);
        let near = near.unwrap_or([middle[0], middle[1], middle[0], middle[1]]);
        let scale = self.scale;
        let mut best: Option<(f64, P, bool)> = None;
        for (is_row, need) in [(true, [long(0), wide(1)]), (false, [wide(0), long(1)])] {
            let need = need.map(|v| v * scale);
            // Below what it is about, or beside it.
            for to in [
                [near[0], near[3] + GAP * scale],
                [near[2] + GAP * scale, near[1]],
            ] {
                if let Some(at) = self.room_beside(to, need, taken, r) {
                    let far = (at[0] - to[0]).hypot(at[1] - to[1]);
                    if best.is_none_or(|b| far < b.0) {
                        best = Some((far, at, is_row));
                    }
                }
            }
        }
        let pt = scale / self.cam.zoom;
        let (_, at, is_row) = best.unwrap_or_else(|| {
            let need = [long(0), wide(1)].map(|v| v * scale);
            let mut at = [near[0].max(0.0), under + GAP * scale];
            for _ in 0..100 {
                let from = self.world(at.map(|v| v - GAP / 2.0 * scale));
                let to = self.world([0, 1].map(|i| at[i] + need[i] + GAP / 2.0 * scale));
                if r.look(&[from[0], from[1], to[0], to[1]]).is_empty() {
                    break;
                }
                at[1] += need[1] / 2.0;
            }
            (0.0, at, true)
        });
        let layer = self.doc.active;
        // Several of them beside a drawing would be louder than that.
        let pale = [0, 1, 2].map(|i| 255 - (255 - color[i]) / 3);
        let mut corner = self.world(at);
        let place = r.place().clone();
        let mut out = Vec::new();
        for (plan, s) in plans.into_iter().zip(sizes) {
            let by = if is_row { 0 } else { 1 };
            let next = corner[by] + (s.size[by] + GAP) * pt;
            let new = self.build_on(plan, s, (&place, &Form::flat(corner, pt), layer), color);
            let own = |e: &mut Extra| {
                e.layer = layer;
                if e.card.is_some() {
                    e.fill = Some(Fill {
                        hatch: false,
                        color: Some(pale),
                    });
                }
            };
            out.extend(new.iter().map(|d| with(d, own)));
            corner[by] = next;
        }
        let keys = r.keys_at_end(out.len(), self.doc.rank(layer), true);
        let all = out.into_iter().zip(keys);
        all.map(|(d, key)| d.with_key(key)).collect()
    }
}
