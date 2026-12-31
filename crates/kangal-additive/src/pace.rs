// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long a build takes and what goes into it.

use crate::Grid;

/// How fast the printer lays material down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// The height of a layer of the printer, mm.
    pub layer: f64,
    /// mm³/s while it lays down.
    pub rate: f64,
    /// Seconds from the end of a layer to the start of the next.
    pub pause: f64,
}

impl Pace {
    pub fn is_sound(&self) -> bool {
        self.layer > 0.0 && self.rate > 0.0 && self.pause >= 0.0
    }

    /// Layers of the printer in a layer of cubes; not whole.
    pub fn layers_in(&self, grid: &Grid) -> f64 {
        grid.frame.cell / self.layer
    }

    /// Seconds in which layer `k` of cubes is laid down, and those of its
    /// pauses.
    pub fn times(&self, grid: &Grid, k: usize) -> [f64; 2] {
        let laying = grid.volume_in(k) / self.rate;
        [laying, self.pause * self.layers_in(grid)]
    }

    /// Seconds for all of it.
    pub fn whole(&self, grid: &Grid) -> f64 {
        let all = (0..grid.layers()).map(|k| self.times(grid, k));
        all.map(|[laying, pause]| laying + pause).sum()
    }
}
