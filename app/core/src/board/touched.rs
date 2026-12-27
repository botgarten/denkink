//! What the hand has just drawn or held, so that one key takes it away without choosing it first.

use super::*;

/// So many things that were drawn one after the other are known.
const MOST: usize = 200;

/// Of the tool in use. With another tool it begins anew.
#[derive(Default)]
pub(super) struct Touched {
    /// The last one is the newest. A line that goes on after another one belongs to it.
    all: Vec<Vec<Id>>,
    /// They were drawn. What was only held is one thing: whatever was held before stays where it was put.
    drawn: bool,
}

impl Touched {
    pub(super) fn drew(&mut self, ids: Vec<Id>, goes_on: bool) {
        if !std::mem::replace(&mut self.drawn, true) {
            self.all.clear();
        }
        match self.all.last_mut().filter(|_| goes_on) {
            Some(last) => last.extend(ids),
            None => self.all.push(ids),
        }
        if self.all.len() > MOST {
            self.all.remove(0);
        }
    }

    pub(super) fn held(&mut self, ids: Vec<Id>) {
        (self.all, self.drawn) = (vec![ids], false);
    }

    pub(super) fn forget(&mut self) {
        self.all.clear();
    }
}

impl Board {
    /// Takes away what is being drawn or held, or else what was drawn or held last with the tool in use. Pressed again,
    /// it is the turn of what was drawn before that.
    pub(super) fn delete_touched(
        &mut self,
        at: Instant,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        if self.pressed() {
            self.handle(at, Input::Cancel, r)?;
            if self.look.tool != Tool::Hand {
                // It was never there, so nothing else goes.
                return Ok(());
            }
        }
        let mut all = r.document();
        all.retain(|d| !d.stroke().extra().locked);
        let of = |ids: &Vec<Id>| -> Vec<Drawn> {
            let own = all.iter().filter(|d| ids.contains(&d.id()));
            own.cloned().collect()
        };
        // What was taken back or erased meanwhile is not there any more.
        let last = self.touched.all.iter().rev().map(of);
        let Some(mut hit) = last.into_iter().find(|h| !h.is_empty()) else {
            return Ok(());
        };
        let (from, to) = (self.world([0.0; 2]), self.world(self.size));
        let seen = r.look(&[from[0], from[1], to[0], to[1]]);
        if !hit.iter().any(|d| seen.iter().any(|l| l.0 == d.key)) {
            // Nobody would see what goes.
            return Ok(());
        }
        // A group is one thing, as for the eraser.
        let mut keys: HashSet<u64> = hit.iter().map(|d| d.key).collect();
        hit = beside::whole_groups_of(&hit, r);
        keys.extend(hit.iter().map(|d| d.key));
        self.select.set(keys.into_iter().collect(), r);
        self.edit(r, None, |_, _| Vec::new())?;
        self.select.set(Vec::new(), r);
        r.overlay(None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELETE: Input = Input::Delete;

    fn board() -> (Board, TileRenderer) {
        rune::gpu::register_wgsl_compiler();
        let mut b = Board::new(Camera {
            center: [400.0, 300.0],
            zoom: 1.0,
        });
        b.size = [800.0, 600.0];
        let mut r = TileRenderer::new(512, [std::time::Duration::ZERO; 2], 1 << 24);
        r.init(800, 600).unwrap();
        r.load(&[]);
        (b, r)
    }

    fn play(b: &mut Board, r: &mut TileRenderer, all: &[Input]) -> usize {
        for &e in all {
            b.handle(Instant::now(), e, r).unwrap();
        }
        b.land_change(r).unwrap();
        r.document().len()
    }

    /// With the tool in use, from one place to another.
    fn drag(b: &mut Board, r: &mut TileRenderer, from: P, to: P) -> usize {
        let middle = [0, 1].map(|i| (from[i] + to[i]) / 2.0);
        let way = [
            Input::Move(from),
            Input::Primary(true),
            Input::Move(middle),
            Input::Move(to),
            Input::Primary(false),
        ];
        play(b, r, &way)
    }

    #[test]
    fn what_was_drawn_goes_one_after_the_other() {
        for nib in [Nib::Pen, Nib::Marker] {
            let (mut b, mut r) = board();
            play(&mut b, &mut r, &[Input::Nib(nib)]);
            for y in [100.0, 200.0, 300.0] {
                drag(&mut b, &mut r, [100.0, y], [300.0, y]);
            }
            let ids = |r: &mut TileRenderer| -> HashSet<Id> {
                r.document().iter().map(Drawn::id).collect()
            };
            let three = ids(&mut r);
            assert_eq!(play(&mut b, &mut r, &[DELETE]), 2);
            assert_eq!(play(&mut b, &mut r, &[DELETE]), 1);
            // It is a step like any other. What has come back is the last one again.
            assert_eq!(play(&mut b, &mut r, &[Input::Undo, Input::Undo]), 3);
            assert_eq!(ids(&mut r), three);
            assert_eq!(play(&mut b, &mut r, &[DELETE]), 2);
            let left = r.document();
            assert!(left.iter().all(|d| d.stroke().points[0][1] < 250.0));
            assert_eq!(play(&mut b, &mut r, &[DELETE, DELETE, DELETE]), 0);
        }
    }

    #[test]
    fn what_is_being_drawn_goes_and_nothing_else() {
        for tool in [Tool::Brush, Tool::Arrow] {
            let (mut b, mut r) = board();
            play(&mut b, &mut r, &[Input::Use(tool)]);
            assert_eq!(drag(&mut b, &mut r, [100.0, 100.0], [300.0, 100.0]), 1);
            let part = [
                Input::Move([100.0, 200.0]),
                Input::Primary(true),
                Input::Move([200.0, 200.0]),
                DELETE,
                Input::Move([300.0, 200.0]),
                Input::Primary(false),
            ];
            assert_eq!(play(&mut b, &mut r, &part), 1, "{tool:?}");
            assert!(!b.pressed());
            assert_eq!(play(&mut b, &mut r, &[DELETE]), 0, "{tool:?}");
        }
    }

    #[test]
    fn what_the_hand_holds_or_has_held_goes() {
        let (mut b, mut r) = board();
        for y in [100.0, 200.0, 300.0] {
            drag(&mut b, &mut r, [100.0, y], [300.0, y]);
        }
        // With another tool, what was drawn before is not meant.
        assert_eq!(play(&mut b, &mut r, &[Input::Use(Tool::Hand), DELETE]), 3);
        // Moved, or only touched. What was held before stays.
        drag(&mut b, &mut r, [200.0, 100.0], [200.0, 140.0]);
        let tap = [
            Input::Move([200.0, 200.0]),
            Input::Primary(true),
            Input::Primary(false),
        ];
        assert_eq!(play(&mut b, &mut r, &tap), 3);
        assert_eq!(play(&mut b, &mut r, &[DELETE]), 2);
        assert_eq!(play(&mut b, &mut r, &[DELETE]), 2);
        // Still in the hand.
        let holds = [
            Input::Move([200.0, 300.0]),
            Input::Primary(true),
            Input::Move([200.0, 350.0]),
            DELETE,
            Input::Primary(false),
        ];
        assert_eq!(play(&mut b, &mut r, &holds), 1);
        // One undo, and it is where it was before.
        assert_eq!(play(&mut b, &mut r, &[Input::Undo]), 2);
        let there = |d: &Drawn| (d.stroke().points[0][1] - 300.0).abs() < 1.0;
        assert!(r.document().iter().any(there));
        // Whoever has touched the paper since then does not mean it any more.
        drag(&mut b, &mut r, [600.0, 500.0], [610.0, 510.0]);
        assert_eq!(play(&mut b, &mut r, &[DELETE]), 2);
    }

    #[test]
    fn a_group_goes_as_a_whole_and_an_arrow_alone() {
        let (mut b, mut r) = board();
        drag(&mut b, &mut r, [100.0, 100.0], [200.0, 100.0]);
        drag(&mut b, &mut r, [100.0, 140.0], [200.0, 140.0]);
        play(&mut b, &mut r, &[Input::All, Input::Group(true)]);
        play(&mut b, &mut r, &[Input::Use(Tool::Arrow)]);
        assert_eq!(drag(&mut b, &mut r, [150.0, 141.0], [500.0, 300.0]), 3);
        assert_eq!(play(&mut b, &mut r, &[DELETE]), 2);
        play(&mut b, &mut r, &[Input::Use(Tool::Hand)]);
        drag(&mut b, &mut r, [150.0, 100.0], [180.0, 120.0]);
        assert_eq!(play(&mut b, &mut r, &[DELETE]), 0);
        assert_eq!(play(&mut b, &mut r, &[Input::Undo]), 2);
    }

    #[test]
    fn nothing_goes_that_nobody_sees_or_that_is_not_meant() {
        let (mut b, mut r) = board();
        drag(&mut b, &mut r, [100.0, 100.0], [200.0, 100.0]);
        let away = b.cam.center;
        b.cam.center = [9000.0, 9000.0];
        assert_eq!(play(&mut b, &mut r, &[DELETE]), 1);
        b.cam.center = away;
        // Escape, and the tools that do not draw.
        for tool in [Tool::Select, Tool::Eraser, Tool::Text] {
            assert_eq!(play(&mut b, &mut r, &[Input::Use(tool), DELETE]), 1);
        }
        assert_eq!(play(&mut b, &mut r, &[Input::Use(Tool::Brush), DELETE]), 1);
    }
}
