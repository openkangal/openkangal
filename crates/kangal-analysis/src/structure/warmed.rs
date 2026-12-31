// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that are not equally warm everywhere: the forces, stresses,
//! energy and error of the free strain given at their nodes
//! (docs/design/heat.md, "Thermal stress").

use crate::compute::condition_error;
use crate::own_stress::FreeStrain;
use crate::refine::error_with;
use crate::{AnalysisError, Material};
use kangal_fe::conditions::{
    element_stresses, thermal_load, LoadVector, PerElement, Temperatures, ThermalMaterial,
};
use kangal_fe::error::ErrorEstimate;
use kangal_field::Mesh;

/// The free strain of one body, the same in every direction.
#[derive(Clone, Debug)]
pub(crate) struct Warmed {
    /// At the nodes.
    pub strain: Vec<f64>,
}

impl Warmed {
    /// A strain stands for a temperature: the material expands by 1 per
    /// degree.
    fn material(material: Material) -> PerElement<'static, ThermalMaterial> {
        let elastic = kangal_fe::Material {
            e: material.young,
            nu: material.poisson,
        };
        PerElement::One(ThermalMaterial::isotropic(elastic, 1.0))
    }

    fn temperatures(&self) -> Temperatures<'_> {
        Temperatures {
            at_nodes: &self.strain,
            reference: 0.0,
        }
    }

    /// The forces that press the strain into the body.
    pub fn forces(&self, mesh: &Mesh, material: Material) -> Result<LoadVector, AnalysisError> {
        thermal_load(mesh, Self::material(material), self.temperatures()).map_err(condition_error)
    }

    /// The stresses at the nodes of a body that also wants to take the
    /// strain `even` everywhere.
    pub fn stresses(
        &self,
        mesh: &Mesh,
        material: Material,
        even: f64,
        displacement: &[f64],
    ) -> Result<Vec<[f64; 6]>, AnalysisError> {
        let whole = self.and(even);
        let of = Self::material(material);
        let found = element_stresses(mesh, of, Some(whole.temperatures()), displacement);
        let mean = found
            .and_then(|s| s.averaged(mesh))
            .map_err(condition_error)?;
        Ok(mean.nodal)
    }

    /// What the strain adds to half the work of the forces that displace
    /// the body, those of the strain included.
    pub fn energy(
        &self,
        mesh: &Mesh,
        material: Material,
        even: f64,
        heat: &LoadVector,
        displacement: &[f64],
    ) -> f64 {
        let stiff = material.young / (1.0 - 2.0 * material.poisson);
        let shares = kangal_field::node_volumes(mesh);
        let squares = shares.iter().zip(&self.strain);
        let square: f64 = squares.map(|(v, e)| v * (e + even) * (e + even)).sum();
        let along = heat.values().iter().zip(displacement);
        1.5 * stiff * square - along.map(|(f, u)| f * u).sum::<f64>()
    }

    pub fn error(
        &self,
        mesh: &Mesh,
        material: Material,
        even: f64,
        displacement: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Option<ErrorEstimate> {
        let whole = self.and(even);
        let free = FreeStrain::AtNodes(&whole.strain);
        error_with(material, mesh, displacement, stopped, free)
    }

    fn and(&self, even: f64) -> Warmed {
        Warmed {
            strain: self.strain.iter().map(|e| e + even).collect(),
        }
    }
}
