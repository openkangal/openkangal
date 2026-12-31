// SPDX-License-Identifier: AGPL-3.0-or-later
//! The least and the greatest value over a box of cubes, from a pyramid of
//! ever larger cubes.

use crate::{Dense, Samples};

/// Bounds of the values of a grid over boxes of cubes.
#[derive(Clone, Debug)]
pub struct Range {
    levels: Vec<Level>,
}

#[derive(Clone, Debug)]
struct Level {
    dims: [usize; 3],
    bounds: Vec<[f32; 2]>,
}

impl Level {
    /// The bounds over the cubes `lo..=hi` of this level.
    fn over(&self, lo: [usize; 3], hi: [usize; 3]) -> [f32; 2] {
        let mut out = [f32::INFINITY, f32::NEG_INFINITY];
        for k in lo[2]..=hi[2] {
            for j in lo[1]..=hi[1] {
                let row = self.dims[0] * (j + self.dims[1] * k);
                for b in &self.bounds[row + lo[0]..=row + hi[0]] {
                    out = join(out, *b);
                }
            }
        }
        out
    }
}

fn join(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0].min(b[0]), a[1].max(b[1])]
}

/// The most cubes a side of a query covers at the level it is read from.
const SPAN: usize = 4;

impl Range {
    pub fn of(grid: &Dense<f32>) -> Range {
        Range::over_cubes(grid.frame().dims, |at| {
            let v = grid.get(at);
            [v, v]
        })
    }

    /// The pyramid over `dims` things with the bounds `bounds`.
    pub(crate) fn over_cubes(dims: [usize; 3], bounds: impl Fn([usize; 3]) -> [f32; 2]) -> Range {
        let mut first = Level {
            dims,
            bounds: Vec::with_capacity(dims[0] * dims[1] * dims[2]),
        };
        for k in 0..dims[2] {
            for j in 0..dims[1] {
                first.bounds.extend((0..dims[0]).map(|i| bounds([i, j, k])));
            }
        }
        let mut levels = vec![first];
        while levels[levels.len() - 1].dims.iter().any(|&n| n > SPAN) {
            let below = &levels[levels.len() - 1];
            let dims = below.dims.map(|n| n.div_ceil(2));
            let mut next = Level {
                dims,
                bounds: Vec::with_capacity(dims[0] * dims[1] * dims[2]),
            };
            for k in 0..dims[2] {
                for j in 0..dims[1] {
                    for i in 0..dims[0] {
                        let lo = [2 * i, 2 * j, 2 * k];
                        let hi = [0, 1, 2].map(|a| (lo[a] + 1).min(below.dims[a] - 1));
                        next.bounds.push(below.over(lo, hi));
                    }
                }
            }
            levels.push(next);
        }
        Range { levels }
    }

    /// Bounds of the values over the cubes `lo..=hi`; may be a little wide.
    pub fn over(&self, lo: [usize; 3], hi: [usize; 3]) -> [f32; 2] {
        let mut level = 0;
        while level + 1 < self.levels.len()
            && (0..3).any(|a| (hi[a] >> level) - (lo[a] >> level) >= SPAN)
        {
            level += 1;
        }
        self.levels[level].over(lo.map(|v| v >> level), hi.map(|v| v >> level))
    }
}

impl Samples for Dense<f32> {
    fn frame(&self) -> &crate::Frame {
        Dense::frame(self)
    }

    fn value(&self, at: [usize; 3]) -> f32 {
        self.get(at)
    }
}
