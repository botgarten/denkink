//! Uniform grid over stroke bounding boxes.

use crate::Stroke;

const CELL: f64 = 128.0;

/// Bounding box `[x0, y0, x1, y1]` including half the stroke width.
pub fn bbox(s: &Stroke) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for &[x, y] in &s.points {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
    let r = s.width / 2.0;
    [b[0] - r, b[1] - r, b[2] + r, b[3] + r]
}

fn overlaps(b: &[f32; 4], v: &[f64; 4]) -> bool {
    f64::from(b[0]) <= v[2] && f64::from(b[2]) >= v[0] && f64::from(b[1]) <= v[3] && f64::from(b[3]) >= v[1]
}

pub struct Grid {
    boxes: Vec<[f32; 4]>,
    origin: [f64; 2],
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
    stamp: Vec<u32>,
    now: u32,
}

impl Grid {
    pub fn new(strokes: &[Stroke]) -> Self {
        let boxes: Vec<_> = strokes.iter().map(bbox).collect();
        let mut b = [0f32, 0.0, 1.0, 1.0];
        for x in &boxes {
            b = [b[0].min(x[0]), b[1].min(x[1]), b[2].max(x[2]), b[3].max(x[3])];
        }
        let origin = [f64::from(b[0]), f64::from(b[1])];
        let cols = ((f64::from(b[2]) - origin[0]) / CELL) as usize + 1;
        let rows = ((f64::from(b[3]) - origin[1]) / CELL) as usize + 1;
        let mut g = Self {
            stamp: vec![0; boxes.len()],
            now: 0,
            cells: vec![Vec::new(); cols * rows],
            boxes,
            origin,
            cols,
            rows,
        };
        for i in 0..g.boxes.len() {
            let (x0, y0, x1, y1) = g.span(&g.boxes[i].map(f64::from));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    g.cells[y * cols + x].push(i as u32);
                }
            }
        }
        g
    }

    fn span(&self, b: &[f64; 4]) -> (usize, usize, usize, usize) {
        let cell = |v: f64, o: f64, n: usize| (((v - o) / CELL).max(0.0) as usize).min(n - 1);
        (
            cell(b[0], self.origin[0], self.cols),
            cell(b[1], self.origin[1], self.rows),
            cell(b[2], self.origin[0], self.cols),
            cell(b[3], self.origin[1], self.rows),
        )
    }

    /// Fills `out` with the indices whose bounding box touches `view`, in draw order.
    pub fn query(&mut self, view: &[f64; 4], out: &mut Vec<u32>) {
        out.clear();
        let (x0, y0, x1, y1) = self.span(view);
        if (x0, y0, x1, y1) == (0, 0, self.cols - 1, self.rows - 1) {
            out.extend((0..self.boxes.len() as u32).filter(|&i| overlaps(&self.boxes[i as usize], view)));
            return;
        }
        self.now += 1;
        for y in y0..=y1 {
            for x in x0..=x1 {
                for &i in &self.cells[y * self.cols + x] {
                    let s = &mut self.stamp[i as usize];
                    if *s != self.now {
                        *s = self.now;
                        if overlaps(&self.boxes[i as usize], view) {
                            out.push(i);
                        }
                    }
                }
            }
        }
        out.sort_unstable();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{camera::*, workload::generate};

    #[test]
    fn grid_equals_brute_force() {
        let s = generate(3_000, 42, false);
        let mut g = Grid::new(&s);
        let cams = Cameras::new(2560, 1600);
        let mut out = Vec::new();
        for sc in [Scenario::Pan, Scenario::Zoom] {
            for f in (0..sc.frames()).step_by(37) {
                let v = cams.at(sc, f).view(2560, 1600);
                g.query(&v, &mut out);
                let brute: Vec<u32> =
                    (0..s.len() as u32).filter(|&i| overlaps(&bbox(&s[i as usize]), &v)).collect();
                assert_eq!(out, brute, "{} frame {f}", sc.name());
            }
        }
    }
}
