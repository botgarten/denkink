//! Lasso selection: which strokes a free-hand polygon touches.

use crate::Stroke;

const CELLS: usize = 64;

/// A closed polygon whose edges are sorted into cells, because most segments of a stroke are
/// nowhere near an edge.
pub struct Lasso {
    points: Vec<[f64; 2]>,
    pub bbox: [f64; 4],
    cells: Vec<Vec<u32>>,
}

impl Lasso {
    pub fn new(points: Vec<[f64; 2]>) -> Self {
        let mut bbox = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in &points {
            bbox = [
                bbox[0].min(p[0]),
                bbox[1].min(p[1]),
                bbox[2].max(p[0]),
                bbox[3].max(p[1]),
            ];
        }
        let mut lasso = Self {
            points,
            bbox,
            cells: vec![Vec::new(); CELLS * CELLS],
        };
        for i in 0..lasso.points.len() {
            let (a, b) = lasso.edge(i as u32);
            if let Some((x0, y0, x1, y1)) = lasso.span(a, b) {
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        lasso.cells[y * CELLS + x].push(i as u32);
                    }
                }
            }
        }
        lasso
    }

    fn edge(&self, i: u32) -> ([f64; 2], [f64; 2]) {
        let i = i as usize;
        (self.points[i], self.points[(i + 1) % self.points.len()])
    }

    /// Cells under the box of a segment, or nothing if it lies outside.
    fn span(&self, p: [f64; 2], q: [f64; 2]) -> Option<(usize, usize, usize, usize)> {
        let b = &self.bbox;
        let (x0, x1) = (p[0].min(q[0]), p[0].max(q[0]));
        let (y0, y1) = (p[1].min(q[1]), p[1].max(q[1]));
        if x1 < b[0] || x0 > b[2] || y1 < b[1] || y0 > b[3] {
            return None;
        }
        let cell = |v: f64, lo: f64, hi: f64| {
            ((v - lo) / (hi - lo).max(1e-9) * CELLS as f64).clamp(0.0, CELLS as f64 - 1.0) as usize
        };
        Some((
            cell(x0, b[0], b[2]),
            cell(y0, b[1], b[3]),
            cell(x1, b[0], b[2]),
            cell(y1, b[1], b[3]),
        ))
    }

    fn contains(&self, p: [f64; 2]) -> bool {
        let b = &self.bbox;
        if p[0] < b[0] || p[0] > b[2] || p[1] < b[1] || p[1] > b[3] {
            return false;
        }
        (0..self.points.len() as u32).fold(false, |inside, i| {
            let (a, b) = self.edge(i);
            inside
                ^ ((a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0])
        })
    }

    fn crosses(&self, p: [f64; 2], q: [f64; 2]) -> bool {
        let Some((x0, y0, x1, y1)) = self.span(p, q) else {
            return false;
        };
        (y0..=y1).any(|y| {
            (x0..=x1).any(|x| {
                self.cells[y * CELLS + x].iter().any(|&i| {
                    let (a, b) = self.edge(i);
                    cross(a, b, p, q)
                })
            })
        })
    }

    /// Whether most of the stroke is inside, or half of an image. Looks at some of its points.
    pub fn holds(&self, s: &Stroke) -> bool {
        if s.image().is_some()
            && let [a, b, _, d] = s.points[..]
        {
            const N: usize = 8;
            let part = |k: usize| (k as f64 + 0.5) / N as f64;
            let place = |k: usize| {
                let (x, y) = (part(k % N), part(k / N));
                [0, 1].map(|i| {
                    let [a, b, d] = [a, b, d].map(|p| f64::from(p[i]));
                    a + (b - a) * x + (d - a) * y
                })
            };
            let inside = (0..N * N).filter(|&k| self.contains(place(k)));
            return inside.count() * 2 >= N * N;
        }
        let n = s.points.len().min(24);
        let last = (s.points.len() - 1) as f64;
        let at = |k: usize| (k as f64 / (n - 1).max(1) as f64 * last).round() as usize;
        let inside = (0..n).filter(|&k| self.contains(s.points[at(k)].map(f64::from)));
        inside.count() * 2 > n
    }

    /// Whether the outline goes over an image, or through a stroke or around a part of it.
    pub fn touches(&self, s: &Stroke) -> bool {
        match s.image() {
            Some(_) => self.points.iter().any(|&p| s.image_holds(p)),
            None => self.hits(s),
        }
    }

    /// Touches the stroke's axis: its first point is inside, or some segment crosses the outline.
    pub fn hits(&self, s: &Stroke) -> bool {
        let p = |i: usize| s.points[i].map(f64::from);
        self.contains(p(0)) || (1..s.points.len()).any(|i| self.crosses(p(i - 1), p(i)))
    }

    /// The candidates that the lasso touches, in the same order, found on up to 8 threads.
    pub fn select(&self, strokes: &[Stroke], candidates: &[u32]) -> Vec<u32> {
        let threads = (candidates.len() / 500).clamp(1, 8);
        let find = |part: &[u32]| -> Vec<u32> {
            part.iter()
                .copied()
                .filter(|&i| self.hits(&strokes[i as usize]))
                .collect()
        };
        if threads == 1 {
            return find(candidates);
        }
        std::thread::scope(|s| {
            let parts: Vec<_> = candidates
                .chunks(candidates.len().div_ceil(threads))
                .map(|part| s.spawn(move || find(part)))
                .collect();
            parts
                .into_iter()
                .flat_map(|t| t.join().expect("lasso thread"))
                .collect()
        })
    }
}

fn cross(a: [f64; 2], b: [f64; 2], p: [f64; 2], q: [f64; 2]) -> bool {
    let side = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.0
    };
    side(a, b, p) != side(a, b, q) && side(p, q, a) != side(p, q, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload;

    #[test]
    fn same_as_testing_every_edge() {
        let strokes = workload::generate(3_000, 7, false);
        let points: Vec<[f64; 2]> = (0..200)
            .map(|i| {
                let a = f64::from(i) / 200.0 * std::f64::consts::TAU;
                let r = 330.0 * (1.0 + 0.15 * (5.0 * a).sin() + 0.05 * (17.0 * a).cos());
                [1280.0 + r * a.cos(), 800.0 + r * a.sin()]
            })
            .collect();
        let lasso = Lasso::new(points);
        let slow: Vec<u32> = (0..strokes.len() as u32)
            .filter(|&i| {
                let s = &strokes[i as usize].points;
                let p = |i: usize| s[i].map(f64::from);
                lasso.contains(p(0))
                    || (1..s.len()).any(|i| {
                        (0..200).any(|e| {
                            let (a, b) = lasso.edge(e);
                            cross(a, b, p(i - 1), p(i))
                        })
                    })
            })
            .collect();
        assert!(slow.len() > 100 && slow.len() < 2_900);
        let all: Vec<u32> = (0..strokes.len() as u32).collect();
        assert_eq!(lasso.select(&strokes, &all), slow);
    }
}
