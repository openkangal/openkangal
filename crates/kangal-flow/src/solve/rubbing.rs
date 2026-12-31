// SPDX-License-Identifier: AGPL-3.0-or-later
//! The heat that friction makes in the fluid.

use super::edges::Meets;
use super::friction::slip;
use super::rounds::Solver;
use crate::fluid::rate;

impl Solver<'_> {
    /// W in each cell; empty when it is left out. What the eddies take from the flow is
    /// counted where they take it: they pass it on as heat within a short way.
    pub(super) fn rubs(&self) -> Vec<f64> {
        if !self.case.rubs_warm {
            return Vec::new();
        }
        let (cells, s) = (&self.cells, &self.state);
        let turn = self.slopes.velocity(cells, s);
        let eddies = self.stirred.as_ref().map(|t| &t.model.viscosity);
        // The part of each cell its gradient tells of.
        let mut even = cells.volume.to_vec();
        let mut out = vec![0.0; cells.count()];
        if self.stirred.is_some() {
            // Beside a wall the law of the wall holds: between it and the middle of the cell
            // the pull of the wall works on the whole difference of the speeds.
            for (i, c, shape) in cells.outer() {
                let Meets::Wall(v) = self.edges.meets[i] else {
                    continue;
                };
                let past = slip(shape, s.u[c], &turn[c], v, true).length_squared();
                out[c] += self.viscosity_at[i] / shape.apart * past * shape.size;
                even[c] -= shape.size * shape.apart;
            }
        }
        for (c, out) in out.iter_mut().enumerate() {
            let viscosity = self.medium.viscosity[c] + eddies.map_or(0.0, |e| e[c]);
            *out += viscosity * rate(&turn[c]).powi(2) * even[c].max(0.0);
        }
        out
    }
}
