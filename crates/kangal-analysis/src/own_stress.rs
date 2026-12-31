// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stresses of single elements, worked out again from the displacements
//! kept with a solution and the strain its material takes without stress
//! (docs/design/solution-quality.md, "Bodies that are warm").

use crate::compute::condition_error;
use crate::{AnalysisError, Material};
use kangal_fe::conditions::{
    element_stresses, ElementStresses, PerElement, Temperatures, ThermalMaterial,
};
use kangal_fe::error::Sample;
use kangal_field::Mesh;

impl Material {
    /// Does it hardly change its volume, as rubber? Linear elements of such a
    /// body are far too stiff.
    pub fn keeps_volume(self) -> bool {
        let elastic = kangal_fe::Material {
            e: self.young,
            nu: self.poisson,
        };
        kangal_fe::keeps_volume(&elastic.d_matrix())
    }
}

/// The strain a body takes without stress, the same in every direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FreeStrain<'a> {
    /// The same everywhere.
    Even(f64),
    /// At the nodes of its mesh.
    AtNodes(&'a [f64]),
}

impl FreeStrain<'_> {
    /// At a point of an element.
    pub(crate) fn at(&self, s: &Sample) -> f64 {
        match self {
            FreeStrain::Even(e) => *e,
            FreeStrain::AtNodes(all) => {
                let at = s.nodes.iter().zip(s.shape);
                at.map(|(n, w)| w * all[*n as usize]).sum()
            }
        }
    }
}

/// The stresses at the nodes of each element, not averaged with those beside
/// it: as the solution itself had them. `displacement`: three values per node.
pub(crate) fn own_stresses(
    mesh: &Mesh,
    displacement: &[f64],
    material: Material,
    free: FreeStrain,
) -> Result<ElementStresses, AnalysisError> {
    let even;
    let at_nodes = match free {
        FreeStrain::Even(e) => {
            even = vec![e; mesh.nodes.len()];
            even.as_slice()
        }
        FreeStrain::AtNodes(all) => all,
    };
    let elastic = kangal_fe::Material {
        e: material.young,
        nu: material.poisson,
    };
    // A strain stands for a temperature of a material that grows by 1 per
    // degree.
    let of = PerElement::One(ThermalMaterial::isotropic(elastic, 1.0));
    let warm = Temperatures {
        at_nodes,
        reference: 0.0,
    };
    element_stresses(mesh, of, Some(warm), displacement).map_err(condition_error)
}
