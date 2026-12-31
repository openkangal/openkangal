// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the search of a closest point starts from (`project.rs`), one for all
//! places a surface stands in.
//!
//! Decision: a moved surface shares it with the one it was moved from, and a
//! point is taken back to where it was worked out. Up to nine thousand seeds a
//! face are most of what a free-form body weighs: a product had them once more
//! for every component, before anything asked for a closest point.

use super::*;
use crate::transform::Transform;

/// The seeds and what is found with them.
#[derive(Default)]
pub(super) struct Near {
    /// The parameters of a grid, along `u` and along `v`...
    pub(super) grid: [Vec<f64>; 2],
    /// ...and the points there, row by row along `v`: the closest-point seeds.
    pub(super) seeds: Vec<DVec3>,
    /// Bounding spheres of runs of consecutive seeds (centre, radius, seed
    /// range): the closest-point search skips the runs that cannot hold a
    /// nearer seed, so its cost does not grow with every row of a dense
    /// surface (a fitted offset of some 2000 rows).
    pub(super) groups: Vec<(DVec3, f64, usize, usize)>,
    /// Where the rows of seeds turn too fast to show the way.
    pub(super) bends: Vec<tight::Bend>,
}

impl Near {
    /// The seeds of one row.
    pub(super) fn columns(&self) -> usize {
        self.grid[1].len()
    }

    /// The parameters of seed `i`.
    pub(super) fn uv(&self, i: usize) -> DVec2 {
        let columns = self.columns();
        DVec2::new(self.grid[0][i / columns], self.grid[1][i % columns])
    }
}

/// The way from where the seeds were worked out to the surface, and back.
#[derive(Clone, Copy)]
pub(super) struct Away {
    to: Transform,
    back: Transform,
}

impl Away {
    /// `before`, and then the motion `t`.
    pub(super) fn further(before: Option<Away>, t: &Transform) -> Away {
        let to = before.map_or(*t, |b| b.to.then(t));
        Away {
            back: to.inverse(),
            to,
        }
    }
}

impl Cache {
    /// The point `p` beside the surface as it lies beside the seeds.
    pub(super) fn home(&self, p: DVec3) -> DVec3 {
        self.away.map_or(p, |a| a.back.point(p))
    }

    /// The point `q` beside the seeds as it lies beside the surface.
    pub(super) fn here(&self, q: DVec3) -> DVec3 {
        self.away.map_or(q, |a| a.to.point(q))
    }
}

impl BsplineSurface {
    /// The closest-point seeds ([`crate::surface::Surface::samples`]).
    pub fn kept_places(&self) -> Vec<(DVec2, DVec3)> {
        let near = &self.cache.near;
        let place = |(i, &q): (usize, &DVec3)| (near.uv(i), self.cache.here(q));
        near.seeds.iter().enumerate().map(place).collect()
    }

    /// The closest-point seeds and the number of their runs (tests).
    #[cfg(test)]
    pub(crate) fn seeds(&self) -> (Vec<(DVec2, DVec3)>, usize) {
        (self.kept_places(), self.cache.near.groups.len())
    }
}
