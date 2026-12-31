// SPDX-License-Identifier: AGPL-3.0-or-later
//! A stored voxel grid as a leaf (docs/design/voxel-grid.md): signed
//! distances kept near a surface, or any field a wall, a strut or a texture
//! depends on.
//!
//! Between the middles of the voxels the value is a mean of the stored ones
//! with weights that are never negative, so the stored values around a box
//! bound it there: the search for surface cells skips what is far without
//! asking how steep the field is.

use crate::interval::Interval;
use crate::kind::DistanceKind;
use crate::leaf::DistanceLeaf;
use glam::DVec3;
use kangal_voxel::{Dense, Frame, Range, Samples, Smooth, Smoothness, Sparse, BRICK};

#[derive(Debug)]
enum Held {
    Whole(Dense<f32>),
    Bricks(Sparse),
}

impl Samples for Held {
    fn frame(&self) -> &Frame {
        match self {
            Held::Whole(g) => g.frame(),
            Held::Bricks(g) => Samples::frame(g),
        }
    }

    fn value(&self, at: [usize; 3]) -> f32 {
        match self {
            Held::Whole(g) => g.get(at),
            Held::Bricks(g) => g.value(at),
        }
    }
}

/// A stored grid in an expression.
#[derive(Debug)]
pub struct GridLeaf {
    name: String,
    held: Held,
    range: Range,
    rule: Smoothness,
    distance: bool,
}

/// Boxes of at most this many voxels are bounded voxel by voxel also in a
/// grid of bricks.
const LOOKED_AT: usize = 512;

impl GridLeaf {
    /// Signed distances. Past the band the value stays at the band, so an
    /// offset or a shell must not go farther than that.
    pub fn distance(name: impl Into<String>, grid: Sparse) -> GridLeaf {
        GridLeaf {
            name: name.into(),
            range: grid.brick_range(),
            held: Held::Bricks(grid),
            rule: Smoothness::Cubic,
            distance: true,
        }
    }

    /// Signed distances for every voxel.
    pub fn whole_distance(name: impl Into<String>, grid: Dense<f32>) -> GridLeaf {
        GridLeaf {
            distance: true,
            ..GridLeaf::field(name, grid)
        }
    }

    /// Any field: a wall thickness, a stress. Outside the grid the value is
    /// that of the nearest place in it.
    pub fn field(name: impl Into<String>, grid: Dense<f32>) -> GridLeaf {
        GridLeaf {
            name: name.into(),
            range: Range::of(&grid),
            held: Held::Whole(grid),
            rule: Smoothness::Cubic,
            distance: false,
        }
    }

    /// The bricks of distances it reads, if that is what it was made of.
    pub fn sparse(&self) -> Option<&Sparse> {
        match &self.held {
            Held::Bricks(grid) => Some(grid),
            Held::Whole(_) => None,
        }
    }

    fn smooth(&self) -> Smooth<'_, Held> {
        Smooth::new(&self.held, self.rule)
    }

    /// From `p` to the grid's box and the direction away from it.
    fn outside(&self, p: DVec3) -> (f64, DVec3) {
        let (lo, hi) = self.held.frame().bounds();
        let away = p - p.clamp(lo, hi);
        let far = away.length();
        (far, if far > 0.0 { away / far } else { DVec3::ZERO })
    }

    fn stored_bounds(&self, lo: DVec3, hi: DVec3) -> [f64; 2] {
        let (a, b) = self.smooth().reach(lo.min(hi), hi.max(lo));
        let Held::Bricks(grid) = &self.held else {
            return self.range.over(a, b).map(f64::from);
        };
        let count: usize = (0..3).map(|x| b[x] - a[x] + 1).product();
        if count > LOOKED_AT {
            let over = self.range.over(a.map(|v| v / BRICK), b.map(|v| v / BRICK));
            return over.map(f64::from);
        }
        self.close_bounds(grid, (a, b), lo, hi)
    }

    /// Bounds over a small box that reads the voxels `a..=b`: the stored
    /// values bound it, and so does the value in its middle with the
    /// steepest step between two neighbours. The second says that a box a
    /// voxel away from the surface holds none of it, which the first cannot.
    fn close_bounds(
        &self,
        grid: &Sparse,
        (a, b): ([usize; 3], [usize; 3]),
        lo: DVec3,
        hi: DVec3,
    ) -> [f64; 2] {
        let mut out = [f64::INFINITY, f64::NEG_INFINITY];
        let mut step = [0f64; 3];
        let size = [0, 1, 2].map(|x| b[x] - a[x] + 1);
        let mut before = [0f64; LOOKED_AT];
        let steps = [1, size[0], size[0] * size[1]];
        let mut n = 0;
        for k in 0..size[2] {
            for j in 0..size[1] {
                for i in 0..size[0] {
                    let v = f64::from(grid.value([a[0] + i, a[1] + j, a[2] + k]));
                    out = [out[0].min(v), out[1].max(v)];
                    for (x, at) in [i, j, k].into_iter().enumerate() {
                        if at > 0 {
                            step[x] = step[x].max((v - before[n - steps[x]]).abs());
                        }
                    }
                    before[n] = v;
                    n += 1;
                }
            }
        }
        // Both rules have weights that are never negative, and so has their
        // slope over the steps between neighbours.
        let half = (hi - lo) * (0.5 / Samples::frame(grid).cell);
        let far = (0..3).map(|x| step[x] * half[x]).sum::<f64>();
        let middle = self.smooth().value(0.5 * (lo + hi));
        [out[0].max(middle - far), out[1].min(middle + far)]
    }
}

impl DistanceLeaf for GridLeaf {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        if self.distance {
            DistanceKind::Bound
        } else {
            DistanceKind::Field
        }
    }

    fn eval(&self, p: DVec3) -> f64 {
        self.eval_gradient(p).0
    }

    fn interval(&self, lo: DVec3, hi: DVec3) -> Interval {
        let [least, most] = self.stored_bounds(lo, hi);
        // The weights add up to one but for rounding.
        let slack = 1e-12 * (1.0 + least.abs().max(most.abs()));
        let mut out = Interval::new(least - slack, most + slack);
        if self.distance {
            let corners = (0..8).map(|n| {
                DVec3::new(
                    if n & 1 == 0 { lo.x } else { hi.x },
                    if n & 2 == 0 { lo.y } else { hi.y },
                    if n & 4 == 0 { lo.z } else { hi.z },
                )
            });
            // The distance from a box is largest in a corner.
            let far = corners.map(|c| self.outside(c).0).fold(0.0, f64::max);
            if far > 0.0 {
                out = Interval::new(out.lo, out.hi.max(far * (1.0 + 1e-12)));
            }
        }
        out
    }

    fn gradient(&self, p: DVec3) -> DVec3 {
        self.eval_gradient(p).1
    }

    fn eval_gradient(&self, p: DVec3) -> (f64, DVec3) {
        let own = self.smooth().value_gradient(p);
        if self.distance {
            // The body ends with its grid.
            let (far, away) = self.outside(p);
            if far > 0.0 && far > own.0 {
                return (far, away);
            }
        }
        own
    }

    fn reach(&self) -> f64 {
        match &self.held {
            Held::Bricks(grid) => grid.band(),
            Held::Whole(_) => f64::INFINITY,
        }
    }

    fn bounds(&self) -> Option<(DVec3, DVec3)> {
        self.distance.then(|| self.held.frame().bounds())
    }
}

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;
