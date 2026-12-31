// SPDX-License-Identifier: AGPL-3.0-or-later
//! The raw piece as heights on a grid, cut by cutters of any form
//! (docs/design/tool-paths-forms.md, "Watching the cut").

use super::cutter::Cutter;
use crate::field::Crash;
use crate::grid::{apart, parts};
use crate::moves::{plain, seen_from_above, Move};
use glam::{DVec2, DVec3};

const MOST: f64 = 320.0;

#[derive(Clone, Debug)]
pub struct Stock {
    pub lo: DVec2,
    /// From node to node; the last ones lie on the far sides.
    pub cell: DVec2,
    /// Nodes along each side.
    pub size: [usize; 2],
    pub top: f64,
    pub heights: Vec<f64>,
}

impl Stock {
    /// A box up to `top`.
    pub fn new(lo: DVec2, hi: DVec2, top: f64, cell: f64) -> Stock {
        let span = (hi - lo).max(DVec2::splat(1e-6));
        let (cells, cell) = parts(span, cell, MOST);
        let size = cells.map(|n| n + 1);
        Stock {
            lo,
            cell,
            size,
            top,
            heights: vec![top; size[0] * size[1]],
        }
    }

    pub fn place(&self, i: usize, j: usize) -> DVec2 {
        self.lo + DVec2::new(i as f64, j as f64) * self.cell
    }

    /// Cuts with the tip at `at`; how deep it was in the metal.
    pub fn cut(&mut self, at: DVec3, cutter: &Cutter) -> f64 {
        let r = cutter.radius();
        let p = (DVec2::new(at.x, at.y) - self.lo) / self.cell;
        let wide = DVec2::splat(r) / self.cell;
        let from = |v: f64, wide: f64| (v - wide).ceil().max(0.0) as usize;
        let to =
            |v: f64, wide: f64, n: usize| ((v + wide).floor() + 1.0).clamp(0.0, n as f64) as usize;
        let mut deep = 0.0f64;
        for j in from(p.y, wide.y)..to(p.y, wide.y, self.size[1]) {
            for i in from(p.x, wide.x)..to(p.x, wide.x, self.size[0]) {
                let far = ((DVec2::new(i as f64, j as f64) - p) * self.cell).length();
                if far > r {
                    continue;
                }
                let z = at.z + cutter.rise(far);
                let h = &mut self.heights[j * self.size[0] + i];
                deep = deep.max(*h - z);
                *h = h.min(z);
            }
        }
        deep
    }

    /// Cuts along `moves`; the rapid moves that go through metal.
    pub fn run(&mut self, moves: &[Move], cutter: &Cutter) -> Vec<Crash> {
        let mut out = Vec::new();
        let mut at: Option<DVec3> = None;
        for m in plain(moves) {
            let was = at.unwrap_or_else(|| m.end(DVec3::ZERO));
            let Some(way) = seen_from_above(&m, was) else {
                continue;
            };
            let to = m.end(was);
            at = Some(to);
            if was.z.min(to.z) >= self.top {
                continue;
            }
            let n = (way.length() / apart(self.cell)).ceil().max(1.0) as usize;
            let mut worst: Option<Crash> = None;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let place = way.at(t);
                let deep = self.cut(place.extend(was.z + (to.z - was.z) * t), cutter);
                // Between two places looked at a rounded cutter leaves a little.
                let fast = matches!(m, Move::Rapid(_)) && deep > 0.05;
                if fast && worst.is_none_or(|w| deep > w.deep) {
                    worst = Some(Crash { place, deep });
                }
            }
            out.extend(worst);
        }
        out
    }

    /// What was taken away, mm3; nodes on the rim stand for half a cell.
    pub fn removed(&self) -> f64 {
        let rim = |k: usize, n: usize| if k == 0 || k + 1 == n { 0.5 } else { 1.0 };
        let mut deep = 0.0;
        for j in 0..self.size[1] {
            for i in 0..self.size[0] {
                let share = rim(i, self.size[0]) * rim(j, self.size[1]);
                deep += share * (self.top - self.heights[j * self.size[0] + i]);
            }
        }
        deep * self.cell.x * self.cell.y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All of the top taken 2 deep: by hand the area of the piece, whatever
    /// the cells.
    #[test]
    fn nothing_beside_the_piece_is_counted() {
        for (x, y) in [(100.0, 60.0), (100.3, 60.2), (30.1, 70.0), (47.77, 12.34)] {
            let mut stock = Stock::new(DVec2::ZERO, DVec2::new(x, y), 0.0, 0.5);
            let deep = stock.cut(DVec3::new(0.5 * x, 0.5 * y, -2.0), &Cutter::new(400.0, 0.0));
            assert_eq!(deep, 2.0);
            let whole = 2.0 * x * y;
            assert!((stock.removed() - whole).abs() < 1e-6 * whole, "{x} {y}");
            let last = stock.place(stock.size[0] - 1, stock.size[1] - 1);
            assert!(last.distance(DVec2::new(x, y)) < 1e-9, "{last}");
        }
    }
}
