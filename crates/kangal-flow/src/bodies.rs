// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies beside a flow whose heat is computed with it: each of its own matter, and
//! what holds the heat up between them.

use crate::scheme::FaceShape;
use crate::{Case, FlowError, Mesh, OverTemperature, Solid};
use std::sync::Arc;

/// One of several bodies.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub solid: Solid,
    /// Its conductivity and heat capacity over the temperature; its density stays. `None`:
    /// all stay.
    pub warms: Option<Arc<OverTemperature>>,
}

/// The bodies, in the place of [`Case::solid`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bodies {
    pub all: Vec<Body>,
    /// The number of its body by cell of solid, in the order of the mesh.
    pub whose: Vec<u32>,
    /// What holds the heat up at each face between two cells of solid, m² K/W, in the order
    /// of the mesh; empty: nothing. Of a face that stands for a slanted one it is over the
    /// cosine between the two.
    pub between: Vec<f64>,
}

impl Bodies {
    /// As the solver asks for them: of what the case says, whichever way.
    pub(crate) fn of(case: &Case) -> Bodies {
        if let Some(b) = &case.bodies {
            return b.clone();
        }
        let all = (case.solid.iter())
            .map(|s| Body {
                solid: *s,
                warms: None,
            })
            .collect();
        Bodies {
            all,
            ..Bodies::default()
        }
    }

    /// The body of a cell, counted from the first cell of solid.
    pub(crate) fn body(&self, cell: usize) -> &Body {
        &self.all[self.whose.get(cell).map_or(0, |b| *b as usize)]
    }

    /// Whether the cells of a face are of two bodies.
    pub(crate) fn parts(&self, a: usize, b: usize) -> bool {
        self.whose.get(a) != self.whose.get(b)
    }

    /// The conductivity that brings the heat through a face between two cells with these
    /// conductivities, and through what is between them.
    pub(crate) fn through(&self, face: usize, s: &FaceShape, [a, b]: [f64; 2]) -> f64 {
        let holds_up = self.between.get(face).copied().unwrap_or(0.0);
        if a == b && holds_up == 0.0 {
            return a;
        }
        1.0 / (s.second / a + (1.0 - s.second) / b + holds_up / s.apart)
    }

    pub(crate) fn check(&self, mesh: &Mesh, in_time: bool) -> Result<(), FlowError> {
        let bad = |why| Err(FlowError::BadInput(why));
        let count = mesh.cells() - mesh.fluid;
        if self.all.is_empty() {
            return bad("the solid");
        }
        if !self.whose.is_empty() && self.whose.len() != count
            || self.whose.iter().any(|b| *b as usize >= self.all.len())
        {
            return bad("the bodies of the cells of solid");
        }
        let faces = self.between.len();
        if faces != 0 && faces != mesh.solid_faces.len()
            || self.between.iter().any(|r| !(*r >= 0.0 && r.is_finite()))
        {
            return bad("what holds the heat up between two bodies");
        }
        let good = |v: f64| v > 0.0 && v.is_finite();
        for b in &self.all {
            if !good(b.solid.conductivity) {
                return bad("conductivity of the solid");
            }
            if in_time && !(good(b.solid.density) && good(b.solid.heat_capacity)) {
                return bad("density and heat capacity of the solid");
            }
        }
        Ok(())
    }
}

impl Body {
    /// W/(m K).
    pub(crate) fn conductivity(&self, t: f64) -> f64 {
        (self.warms.as_ref()).map_or(self.solid.conductivity, |w| w.conductivity(t))
    }

    /// The heat of a cubic metre between two temperatures over their difference, J/(m³ K).
    pub(crate) fn holds(&self, a: f64, b: f64) -> f64 {
        let capacity =
            (self.warms.as_ref()).map_or(self.solid.heat_capacity, |w| w.mean_capacity(a, b));
        self.solid.density * capacity
    }
}
