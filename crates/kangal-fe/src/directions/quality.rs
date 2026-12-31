// SPDX-License-Identifier: AGPL-3.0-or-later
//! The energy a body with a law of its own keeps, its stresses element by
//! element, and how wrong a solution of it is (docs/design/directions.md).

use super::law::{dual, factor};
use super::{Laws, Placed};
use crate::conditions::fitted::corner_weights;
use crate::error::{estimate, gradient_flux, ErrorEstimate, EstimateError};
use crate::{element, FeError};
use kangal_field::Mesh;

impl Placed {
    /// The energy of the strain that carries stress under the displacements
    /// `u`, three per node.
    pub fn energy(&self, mesh: &Mesh, u: &[f64]) -> Result<f64, FeError> {
        self.check(mesh)?;
        let own = crate::strain_energy::energy(mesh, &Laws::Placed(self), u)?;
        Ok(own + self.inside.as_ref().map_or(0.0, |i| i.energy(mesh, u)))
    }

    /// The stresses at the nodes of element `e` under `u`, its own alone.
    pub fn element_stress(
        &self,
        mesh: &Mesh,
        e: usize,
        u: &[f64],
    ) -> Result<Vec<[f64; 6]>, FeError> {
        self.check(mesh)?;
        if e >= mesh.element_count() || u.len() != 3 * mesh.nodes.len() {
            return Err(FeError::BadReference);
        }
        let (ty, conn) = (mesh.element_type(e), mesh.element(e));
        let own = Laws::Placed(self).of(mesh, e);
        let strains = element::node_strains(ty, &mesh.nodes, conn, &own.d, u);
        let strains = strains.ok_or(FeError::BadElement(e))?.into_iter();
        let stress = |(a, strain)| own.times(own.carrying_at_node(strain, a));
        Ok(strains.enumerate().map(stress).collect())
    }

    /// The estimated error of the displacements `u` in the energy norm.
    pub fn error(
        &self,
        mesh: &Mesh,
        u: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<ErrorEstimate, EstimateError> {
        if self.check(mesh).is_err() {
            return Err(EstimateError::WrongSize("the elastic constants"));
        }
        let laws = Laws::Placed(self);
        let flux = gradient_flux(mesh, u, 3, 6, |s, out| {
            let g = s.gradient;
            let strain = [
                g[0][0],
                g[1][1],
                g[2][2],
                g[1][2] + g[2][1],
                g[0][2] + g[2][0],
                g[0][1] + g[1][0],
            ];
            let own = laws.of(mesh, s.element);
            let l = corner_weights(mesh.element_type(s.element), s.shape);
            out.copy_from_slice(&own.times(own.carrying(strain, &l)));
        })?
        .shared(mesh.element_type(0), |e| self.stiffness(e));
        let energy = |e: usize, s: &[f64]| {
            // Refused at its birth unless it has a factor.
            factor(&self.stiffness(e)).map_or(f64::NAN, |l| dual(&l, s))
        };
        estimate(mesh, &flux, &[], energy, stopped)
    }
}
