// SPDX-License-Identifier: AGPL-3.0-or-later
//! The raw piece as heights on a grid, cut move by move (docs/design/
//! tool-paths.md, "Watching the cut"): how much is taken away, and rapid moves
//! through what is still there.

use crate::grid::{apart, parts};
use crate::moves::{plain, seen_from_above, Move};
use glam::{DVec2, DVec3};

/// The most cells along one side.
const MOST: f64 = 320.0;

pub struct Field {
    lo: DVec2,
    cell: DVec2,
    size: [usize; 2],
    top: f64,
    heights: Vec<f64>,
}

/// A rapid move through metal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crash {
    pub place: DVec2,
    /// How far below the metal, mm.
    pub deep: f64,
}

/// The cells whose middles are nearer than `radius` to `at`, told from the
/// corner of the grid.
fn under(cell: DVec2, size: [usize; 2], at: DVec2, radius: f64) -> impl Iterator<Item = usize> {
    let from = |v: f64, cell: f64| ((v - radius) / cell - 0.5).ceil().max(0.0) as usize;
    let to = |v: f64, cell: f64, n: usize| {
        (((v + radius) / cell - 0.5).floor() + 1.0).clamp(0.0, n as f64) as usize
    };
    let (rows, columns) = (
        from(at.y, cell.y)..to(at.y, cell.y, size[1]),
        from(at.x, cell.x)..to(at.x, cell.x, size[0]),
    );
    rows.flat_map(move |j| columns.clone().map(move |i| (i, j)))
        .filter(move |(i, j)| {
            let c = (DVec2::new(*i as f64, *j as f64) + 0.5) * cell;
            c.distance_squared(at) <= radius * radius
        })
        .map(move |(i, j)| j * size[0] + i)
}

impl Field {
    /// A box from `lo` to `hi` up to `top`, in cells of about `cell`.
    pub fn new(lo: DVec2, hi: DVec2, top: f64, cell: f64) -> Field {
        let span = (hi - lo).max(DVec2::splat(1e-6));
        let (size, cell) = parts(span, cell, MOST);
        Field {
            lo,
            cell,
            size,
            top,
            heights: vec![top; size[0] * size[1]],
        }
    }

    /// Cuts with a flat tool of `radius` along `moves`; what it goes through
    /// fast. A step no longer than half a cell is taken at a time.
    pub fn run(&mut self, moves: &[Move], radius: f64) -> Vec<Crash> {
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
                let p = way.at(t);
                let z = was.z + (to.z - was.z) * t;
                let mut deep = 0.0f64;
                for i in under(self.cell, self.size, p - self.lo, radius) {
                    deep = deep.max(self.heights[i] - z);
                    self.heights[i] = self.heights[i].min(z);
                }
                // Straight up out of a hole it just made is no crash: there
                // the heights are its own already.
                let fast = matches!(m, Move::Rapid(_)) && deep > 1e-3;
                if fast && worst.is_none_or(|w| deep > w.deep) {
                    worst = Some(Crash { place: p, deep });
                }
            }
            out.extend(worst);
        }
        out
    }

    /// Cuts down to `z` under a disc at `at`.
    pub(crate) fn lower(&mut self, at: DVec2, radius: f64, z: f64) {
        for i in under(self.cell, self.size, at - self.lo, radius) {
            self.heights[i] = self.heights[i].min(z);
        }
    }

    /// The highest metal left above `floor` under a disc at `at`.
    pub(crate) fn highest(&self, at: DVec2, radius: f64, floor: f64) -> Option<f64> {
        let own = under(self.cell, self.size, at - self.lo, radius);
        let left = own.map(|i| self.heights[i]).filter(|z| *z > floor);
        left.reduce(f64::max)
    }

    /// The longer side of a cell.
    pub(crate) fn cell(&self) -> f64 {
        self.cell.max_element()
    }

    /// What was taken away, mm3.
    pub fn removed(&self) -> f64 {
        let deep: f64 = self.heights.iter().map(|h| self.top - h).sum();
        deep * self.cell.x * self.cell.y
    }

    /// The height left at `p`; none beside the piece.
    pub fn height(&self, p: DVec2) -> Option<f64> {
        let at = (p - self.lo) / self.cell;
        let inside = at.cmpge(DVec2::ZERO).all();
        let [i, j] = [at.x, at.y].map(|v| v.max(0.0) as usize);
        let inside = inside && i < self.size[0] && j < self.size[1];
        inside.then(|| self.heights[j * self.size[0] + i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn along(z: f64, xs: [f64; 2]) -> [Move; 2] {
        let at = |x: f64| DVec3::new(x, 15.0, z);
        [
            Move::Rapid(at(xs[0]) + DVec3::Z * 20.0),
            Move::Line {
                to: at(xs[1]),
                feed: 100.0,
            },
        ]
    }

    /// A way of 60, 3 deep, with a cutter of 10, and 0.2 deeper in its middle.
    #[test]
    fn what_a_cutter_takes_away_is_counted() {
        let mut field = Field::new(DVec2::ZERO, DVec2::new(100.0, 30.0), 0.0, 0.25);
        let cell = 100.0 / MOST;
        let mut moves = vec![Move::Rapid(DVec3::new(20.0, 15.0, 20.0))];
        for p in [
            (20.0, -3.0),
            (50.0, -3.0),
            (50.0, -3.2),
            (50.0, -3.0),
            (80.0, -3.0),
        ] {
            moves.push(Move::Line {
                to: DVec3::new(p.0, 15.0, p.1),
                feed: 100.0,
            });
        }
        assert!(field.run(&moves, 5.0).is_empty());
        let circle = std::f64::consts::PI * 25.0;
        let exact = 3.0 * (600.0 + circle) + 0.2 * circle;
        assert!((exact - 2051.327).abs() < 1e-3);
        let removed = field.removed();
        assert!((removed / exact - 1.0).abs() < 0.01, "{removed}");
        assert_eq!(field.height(DVec2::new(50.0, 15.0)), Some(-3.2));
        assert_eq!(field.height(DVec2::new(5.0, 15.0)), Some(0.0));
        assert_eq!(field.height(DVec2::new(-5.0, 15.0)), None);
        assert!((field.cell() - cell).abs() < 1e-12);
    }

    /// All of the top taken 2 deep, and a strip along the far side: by hand the
    /// area of the piece and 5 times its length, whatever the cells.
    #[test]
    fn nothing_beside_the_piece_is_counted() {
        for (x, y) in [(100.0, 60.0), (100.3, 60.2), (30.1, 70.0), (47.77, 12.34)] {
            let new = || Field::new(DVec2::ZERO, DVec2::new(x, y), 0.0, 0.5);
            let down = |z: f64| Move::Line {
                to: DVec3::new(0.5 * x, 0.5 * y, z),
                feed: 100.0,
            };
            let mut field = new();
            assert!(field.run(&[down(5.0), down(-2.0)], 200.0).is_empty());
            let whole = 2.0 * x * y;
            assert!((field.removed() - whole).abs() < 1e-6 * whole, "{x} {y}");
            let along = |x: f64| Move::Line {
                to: DVec3::new(x, y, -2.0),
                feed: 100.0,
            };
            let mut field = new();
            field.run(&[along(-10.0), along(x + 10.0)], 5.0);
            // To half a cell at the one rim inside the piece.
            let off = (field.removed() / (2.0 * x) - 5.0).abs();
            assert!(off < 0.55 * field.cell(), "{x} {y}: {off}");
        }
    }

    #[test]
    fn a_rapid_move_through_metal_is_a_crash_and_one_in_a_cut_is_none() {
        let new = || Field::new(DVec2::ZERO, DVec2::new(100.0, 30.0), 0.0, 0.5);
        let back = Move::Rapid(DVec3::new(20.0, 15.0, -2.0));
        let mut field = new();
        let mut moves = along(-2.0, [20.0, 80.0]).to_vec();
        moves.push(back.clone());
        // Down first, along, and back in what was cut.
        moves.insert(
            1,
            Move::Line {
                to: DVec3::new(20.0, 15.0, -2.0),
                feed: 50.0,
            },
        );
        assert!(field.run(&moves, 5.0).is_empty());
        let moves = [Move::Rapid(DVec3::new(80.0, 15.0, 5.0)), back];
        let found = new().run(&moves, 5.0);
        assert_eq!(found.len(), 1);
        assert!((found[0].deep - 2.0).abs() < 0.1, "{found:?}");
    }
}
