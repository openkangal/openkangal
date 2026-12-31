// SPDX-License-Identifier: AGPL-3.0-or-later
//! Density and viscosity of the fluid itself where the equations ask for them: the
//! same everywhere, or another in each cell of a gas that burns or a fluid that changes
//! (`fluid/`).

use crate::fluid::Fluids;
use crate::scheme::Cells;
use crate::Fluid;

#[derive(Clone)]
pub(crate) struct Medium {
    /// kg/m³, in the cells, at the faces between them and on the boundary.
    pub density: Vec<f64>,
    pub density_face: Vec<f64>,
    pub density_at: Vec<f64>,
    /// Pa s, without that of eddies.
    pub viscosity: Vec<f64>,
    pub viscosity_face: Vec<f64>,
    pub viscosity_at: Vec<f64>,
}

impl Medium {
    pub fn even(cells: &Cells, fluid: &Fluid) -> Medium {
        let (n, faces, bounds) = (cells.count(), cells.faces.len(), cells.bounds.len());
        Medium {
            density: vec![fluid.density; n],
            density_face: vec![fluid.density; faces],
            density_at: vec![fluid.density; bounds],
            viscosity: vec![fluid.viscosity; n],
            viscosity_face: vec![fluid.viscosity; faces],
            viscosity_at: vec![fluid.viscosity; bounds],
        }
    }

    /// Of each fluid in its cells, at the temperature of the case.
    pub fn of(cells: &Cells, fluids: &Fluids) -> Medium {
        let mut out = Medium::even(cells, &fluids.kinds[0].fluid);
        if fluids.kinds.len() == 1 {
            return out;
        }
        let own = |c: usize| fluids.of(c).fluid;
        for c in 0..cells.count() {
            (out.density[c], out.viscosity[c]) = (own(c).density, own(c).viscosity);
        }
        for (i, a, ..) in cells.inner() {
            out.density_face[i] = own(a).density;
            out.viscosity_face[i] = own(a).viscosity;
        }
        for (i, c, _) in cells.outer() {
            (out.density_at[i], out.viscosity_at[i]) = (own(c).density, own(c).viscosity);
        }
        out
    }

    /// The values at the faces from those in the cells. What is on the boundary is told
    /// by who knows what enters there.
    pub fn spread(&mut self, cells: &Cells) {
        for (i, a, b, s) in cells.inner() {
            self.density_face[i] = s.mean(self.density[a], self.density[b]);
            self.viscosity_face[i] = s.mean(self.viscosity[a], self.viscosity[b]);
        }
    }
}
