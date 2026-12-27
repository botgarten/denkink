//! Where things go so that one sees what they have to do with each other: rows, columns, a chain, a ring, a middle with
//! branches, or a line of time. Only sizes and places, nothing is drawn here.

use super::P;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Below each other, each from left to right.
    Rows,
    /// Beside each other, each from its heading down.
    Columns,
    /// One after the other.
    Chain,
    /// One after the other, and the last one leads to the first.
    Ring,
    /// The first one is what all others belong to.
    Center,
    /// One after the other along a line.
    Time,
}

/// A thing, by its number, and its size.
pub type Cell = (usize, P);

#[derive(Debug, Default)]
pub struct Placed {
    /// The upper left corners.
    pub at: Vec<Cell>,
    pub size: P,
    /// From which thing to which one an arrow goes.
    pub links: Vec<(usize, usize)>,
    /// Arrows that belong to no thing.
    pub lines: Vec<[P; 2]>,
}

/// Between things, in points.
const ROWS: P = [44.0, 36.0];
const COLUMNS: P = [64.0, 24.0];
const CHAIN: P = [76.0, 60.0];
const AROUND: f64 = 54.0;
const TIME: P = [48.0, 44.0];
/// From the things down to the line of time, and how far that goes on at both ends.
const AXIS: f64 = 16.0;
const BEYOND: f64 = 18.0;
/// More of them in a row are hard to read, also if there is room.
const BESIDE: usize = 6;

impl Placed {
    /// `other` below this one.
    fn below(&mut self, other: Placed, gap: f64) {
        let down = if self.at.is_empty() {
            0.0
        } else {
            self.size[1] + gap
        };
        let moved = |[x, y]: P| [x, y + down];
        self.at
            .extend(other.at.into_iter().map(|(i, p)| (i, moved(p))));
        self.links.extend(other.links);
        self.lines
            .extend(other.lines.into_iter().map(|l| l.map(moved)));
        self.size = [self.size[0].max(other.size[0]), down + other.size[1]];
    }
}

/// `lists`: only rows and columns have several. `pt`: of one point. `wide`: longer than that nothing gets, if that can be
/// avoided.
pub fn place(form: Form, lists: &[Vec<Cell>], pt: f64, wide: f64) -> Placed {
    let all: Vec<Cell> = lists.iter().flatten().copied().collect();
    match form {
        Form::Columns => columns(lists, pt, wide),
        Form::Chain if all.len() > 1 => chain(&all, pt, wide),
        Form::Ring if all.len() == 2 => chain(&all, pt, wide),
        Form::Ring if all.len() > 2 => ring(&all, pt),
        Form::Center if all.len() > 1 => center(&all, pt),
        Form::Time if !all.is_empty() => time(&all, pt, wide),
        _ => rows(lists.to_vec(), pt, wide),
    }
}

/// What is below each other begins at the same place, and what is beside each other has its middle at the same height. Rows
/// that are too long are broken.
fn rows(mut rows: Vec<Vec<Cell>>, pt: f64, wide: f64) -> Placed {
    let gap = ROWS.map(|v| v * pt);
    let columns = |rows: &[Vec<Cell>]| {
        // Something alone in its row is no column.
        let mut all: Vec<f64> = Vec::new();
        for row in rows.iter().filter(|r| r.len() > 1) {
            for (i, (_, size)) in row.iter().enumerate() {
                match all.get_mut(i) {
                    Some(w) => *w = w.max(size[0]),
                    None => all.push(size[0]),
                }
            }
        }
        all
    };
    let long = |all: &[f64]| all.iter().sum::<f64>() + gap[0] * all.len().saturating_sub(1) as f64;
    while long(&columns(&rows)) > wide
        && let Some(i) = (0..rows.len()).max_by_key(|i| (rows[*i].len(), usize::MAX - i))
        && rows[i].len() > 1
    {
        let half = rows[i].len().div_ceil(2);
        let rest = rows[i].split_off(half);
        rows.insert(i + 1, rest);
    }
    let columns = columns(&rows);
    let (mut out, mut y) = (Placed::default(), 0.0);
    for row in rows.iter().filter(|r| !r.is_empty()) {
        let high = row.iter().map(|(_, s)| s[1]).fold(0.0, f64::max);
        let mut x = 0.0;
        for (i, (of, s)) in row.iter().enumerate() {
            out.at.push((*of, [x, y + (high - s[1]) / 2.0]));
            out.size[0] = out.size[0].max(x + s[0]);
            x += columns.get(i).copied().unwrap_or(s[0]).max(s[0]) + gap[0];
        }
        out.size[1] = y + high;
        y += high + gap[1];
    }
    out
}

fn columns(all: &[Vec<Cell>], pt: f64, wide: f64) -> Placed {
    let gap = COLUMNS.map(|v| v * pt);
    let all: Vec<&Vec<Cell>> = all.iter().filter(|c| !c.is_empty()).collect();
    let width = |c: &[Cell]| c.iter().map(|(_, s)| s[0]).fold(0.0, f64::max);
    let some = |cols: &[&Vec<Cell>]| {
        let mut out = Placed::default();
        // All headings are at the same height.
        let head = cols.iter().map(|c| c[0].1[1]).fold(0.0, f64::max);
        let mut x = 0.0;
        for c in cols {
            let (w, mut y) = (width(c), 0.0);
            for (i, (of, s)) in c.iter().enumerate() {
                let high = if i == 0 { head } else { s[1] };
                let at = [x + (w - s[0]) / 2.0, y + (high - s[1]) / 2.0];
                out.at.push((*of, at));
                out.size = [x + w, out.size[1].max(y + high)];
                y += high + gap[1];
            }
            x += w + gap[0];
        }
        out
    };
    let mut beside = all.len().max(1);
    while beside > 1 && all.chunks(beside).any(|c| some(c).size[0] > wide) {
        beside -= 1;
    }
    let mut out = Placed::default();
    for c in all.chunks(beside) {
        out.below(some(c), gap[1] * 2.0);
    }
    out
}

/// Goes to and fro if it is too long, so that each arrow is a short one.
fn chain(all: &[Cell], pt: f64, wide: f64) -> Placed {
    let gap = CHAIN.map(|v| v * pt);
    let widths = |beside: usize| {
        let mut out = vec![0.0f64; beside.min(all.len())];
        for (i, (_, s)) in all.iter().enumerate() {
            let k = to_and_fro(i, beside);
            // The last row can be turned, and then it stands on the right.
            if let Some(w) = out.get_mut(k) {
                *w = w.max(s[0]);
            }
        }
        out
    };
    let long = |w: &[f64]| w.iter().sum::<f64>() + gap[0] * (w.len() - 1) as f64;
    let mut beside = all.len().min(BESIDE);
    while beside > 1 && long(&widths(beside)) > wide {
        beside -= 1;
    }
    let widths = widths(beside);
    let mut out = Placed::default();
    let mut y = 0.0;
    for (n, row) in all.chunks(beside).enumerate() {
        let high = row.iter().map(|(_, s)| s[1]).fold(0.0, f64::max);
        for (i, (of, s)) in row.iter().enumerate() {
            let k = to_and_fro(n * beside + i, beside);
            let x = widths[..k].iter().map(|w| w + gap[0]).sum::<f64>();
            let at = [x + (widths[k] - s[0]) / 2.0, y + (high - s[1]) / 2.0];
            out.at.push((*of, at));
        }
        out.size = [long(&widths), y + high];
        y += high + gap[1];
    }
    out.links = all.windows(2).map(|w| (w[0].0, w[1].0)).collect();
    out
}

/// In which column number `i` is, if every second row goes back.
fn to_and_fro(i: usize, beside: usize) -> usize {
    let k = i % beside;
    if i / beside % 2 == 1 {
        beside - 1 - k
    } else {
        k
    }
}

/// Around a middle, which may be a thing itself: as close to it as they can be without coming too close to each other.
fn round(middle: Option<Cell>, all: &[Cell], pt: f64) -> Placed {
    let gap = AROUND * pt;
    let at = |far: f64, i: usize| {
        let turn = (i as f64 / all.len() as f64 - 0.25) * std::f64::consts::TAU;
        // Wider than high, as a window is.
        [turn.cos() * far * 1.35, turn.sin() * far]
    };
    let apart = |a: (P, P), b: (P, P)| {
        (0..2).any(|k| (a.0[k] - b.0[k]).abs() >= (a.1[k] + b.1[k]) / 2.0 + gap)
    };
    // Also a few short words need room for arrows that one can see.
    let mut far = 96.0 * pt;
    loop {
        let boxes = all.iter().enumerate().map(|(i, (_, s))| (at(far, i), *s));
        let boxes: Vec<(P, P)> = middle
            .iter()
            .map(|m| ([0.0; 2], m.1))
            .chain(boxes)
            .collect();
        let free = |i: usize| boxes[..i].iter().all(|b| apart(*b, boxes[i]));
        if (1..boxes.len()).all(free) || far > 1e5 * pt {
            let low = [0, 1].map(|k| {
                let ends = boxes.iter().map(|(p, s)| p[k] - s[k] / 2.0);
                ends.fold(f64::MAX, f64::min)
            });
            let high = [0, 1].map(|k| {
                let ends = boxes.iter().map(|(p, s)| p[k] + s[k] / 2.0);
                ends.fold(f64::MIN, f64::max)
            });
            let names = middle.iter().chain(all).map(|c| c.0);
            let corner = |(p, s): &(P, P)| [0, 1].map(|k| p[k] - s[k] / 2.0 - low[k]);
            return Placed {
                at: names.zip(boxes.iter().map(corner)).collect(),
                size: [high[0] - low[0], high[1] - low[1]],
                ..Placed::default()
            };
        }
        far += 6.0 * pt;
    }
}

fn ring(all: &[Cell], pt: f64) -> Placed {
    let mut out = round(None, all, pt);
    let next = |i: usize| (all[i].0, all[(i + 1) % all.len()].0);
    out.links = (0..all.len()).map(next).collect();
    out
}

fn center(all: &[Cell], pt: f64) -> Placed {
    let mut out = round(Some(all[0]), &all[1..], pt);
    out.links = all[1..].iter().map(|c| (all[0].0, c.0)).collect();
    out
}

fn time(all: &[Cell], pt: f64, wide: f64) -> Placed {
    let gap = TIME.map(|v| v * pt);
    let long = |c: &[Cell]| {
        let own: f64 = c.iter().map(|(_, s)| s[0]).sum();
        own + gap[0] * (c.len() - 1) as f64 + 2.0 * BEYOND * pt
    };
    let mut beside = all.len();
    while beside > 1 && all.chunks(beside).any(|c| long(c) > wide) {
        beside -= 1;
    }
    let mut out = Placed::default();
    for c in all.chunks(beside) {
        let high = c.iter().map(|(_, s)| s[1]).fold(0.0, f64::max);
        let axis = high + AXIS * pt;
        let mut x = BEYOND * pt;
        let mut one = Placed::default();
        for (of, s) in c {
            // All of them stand on the line.
            one.at.push((*of, [x, high - s[1]]));
            x += s[0] + gap[0];
        }
        one.size = [long(c), axis];
        one.lines.push([[0.0, axis], [long(c), axis]]);
        out.below(one, gap[1]);
    }
    out
}

/// Things and forms below each other.
pub fn stack(parts: Vec<Placed>, pt: f64) -> Placed {
    let mut out = Placed::default();
    for p in parts {
        out.below(p, 40.0 * pt);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Form; 6] = [
        Form::Rows,
        Form::Columns,
        Form::Chain,
        Form::Ring,
        Form::Center,
        Form::Time,
    ];

    fn cells(n: usize) -> Vec<Cell> {
        let size = |i: usize| [40.0 + 25.0 * (i % 4) as f64, 30.0 + 20.0 * (i % 3) as f64];
        (0..n).map(|i| (i, size(i))).collect()
    }

    fn boxes(p: &Placed, all: &[Cell]) -> Vec<[f64; 4]> {
        let one = |(i, at): &Cell| {
            let s = all[*i].1;
            [at[0], at[1], at[0] + s[0], at[1] + s[1]]
        };
        p.at.iter().map(one).collect()
    }

    #[test]
    fn nothing_lies_on_anything_else_in_any_form() {
        for form in ALL {
            for n in 1..=14 {
                for wide in [180.0, 700.0, 2000.0] {
                    let all = cells(n);
                    let lists: Vec<Vec<Cell>> = match form {
                        Form::Rows | Form::Columns => all.chunks(3).map(<[Cell]>::to_vec).collect(),
                        _ => vec![all.clone()],
                    };
                    let p = place(form, &lists, 1.0, wide);
                    let what = format!("{form:?} {n} {wide}");
                    let mut there: Vec<usize> = p.at.iter().map(|c| c.0).collect();
                    there.sort_unstable();
                    assert_eq!(there, (0..n).collect::<Vec<_>>(), "{what}");
                    let b = boxes(&p, &all);
                    for i in 0..n {
                        let [x, y, right, foot] = b[i];
                        assert!(x > -0.01 && y > -0.01, "{what}");
                        assert!(
                            right < p.size[0] + 0.01 && foot < p.size[1] + 0.01,
                            "{what}"
                        );
                        for c in &b[..i] {
                            let apart = right + 10.0 < c[0] || c[2] + 10.0 < x;
                            assert!(apart || foot + 10.0 < c[1] || c[3] + 10.0 < y, "{what}");
                        }
                        for [a, _] in &p.lines {
                            assert!(foot < a[1] || y > a[1], "{what}");
                        }
                    }
                    if !matches!(form, Form::Ring | Form::Center) {
                        assert!(p.size[0] <= wide.max(200.0), "{what} {:?}", p.size);
                    }
                }
            }
        }
    }

    #[test]
    fn each_form_says_what_leads_to_what() {
        let links = |f: Form, n: usize| place(f, &[cells(n)], 1.0, 900.0).links;
        assert_eq!(links(Form::Chain, 3), [(0, 1), (1, 2)]);
        assert_eq!(links(Form::Ring, 3), [(0, 1), (1, 2), (2, 0)]);
        assert_eq!(links(Form::Ring, 2), [(0, 1)]);
        assert_eq!(links(Form::Center, 4), [(0, 1), (0, 2), (0, 3)]);
        for f in ALL {
            assert!(links(f, 1).is_empty() && links(f, 0).is_empty());
        }
        assert!(links(Form::Rows, 5).is_empty() && links(Form::Time, 5).is_empty());
        assert_eq!(place(Form::Time, &[cells(3)], 1.0, 900.0).lines.len(), 1);
    }

    #[test]
    fn a_long_chain_turns_around() {
        let all: Vec<Cell> = (0..7).map(|i| (i, [60.0, 40.0])).collect();
        let p = place(Form::Chain, &[all], 1.0, 400.0);
        let at = |i: usize| p.at.iter().find(|c| c.0 == i).unwrap().1;
        // Three beside each other, and the fourth is right below the third.
        assert!(at(2)[1] == at(0)[1] && at(3)[1] > at(2)[1]);
        assert_eq!(at(3)[0], at(2)[0]);
        assert!(at(4)[0] < at(3)[0] && at(6)[0] == at(5)[0]);
    }

    #[test]
    fn rows_are_even_and_fit() {
        let sizes = |from: usize| -> Vec<Cell> {
            (0..3)
                .map(|i| (from + i, [50.0 + 10.0 * i as f64, 40.0]))
                .collect()
        };
        let p = place(
            Form::Rows,
            &[vec![(9, [400.0, 20.0])], sizes(0), sizes(3)],
            1.0,
            900.0,
        );
        let at = |i: usize| p.at.iter().find(|c| c.0 == i).unwrap().1;
        assert_eq!((at(0), at(3)), ([0.0, 56.0], [0.0, 132.0]));
        assert_eq!(at(1)[0], at(4)[0]);
        assert_eq!(p.size, [400.0, 172.0]);
        // Something that is wider than the window alone cannot be broken.
        let p = place(Form::Rows, &[vec![(0, [500.0, 5.0])]], 1.0, 200.0);
        assert_eq!(p.at, [(0, [0.0, 0.0])]);
    }
}
