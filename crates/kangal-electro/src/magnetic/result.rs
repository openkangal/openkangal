// SPDX-License-Identifier: AGPL-3.0-or-later
//! What comes out of a magnetostatic computation.

use super::equations::Equations;
use super::fields::{at_places, energies, forces};
use super::laws::Slope;
use crate::electric::BodyForce;
use crate::ElectroError;
use kangal_field::vec3::V3;

/// The field and the numbers that follow from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MagneticState {
    /// The flux density, V·s/mm² (one is 10⁶ T), in the middle of each
    /// element.
    pub flux: Vec<V3>,
    /// The same at the corners of each element.
    pub corner_flux: Vec<[V3; 4]>,
    /// A/mm, in the middle of each element.
    pub field: Vec<V3>,
    /// How the field changes with the flux density there: what a small
    /// change on top of this field meets.
    pub slopes: Vec<Slope>,
    /// The flux through all turns of each winding, V·s.
    pub linkages: Vec<f64>,
    /// H, by rows: how the linkage of the first winding grows with the
    /// current of the second, at the currents there are.
    pub inductance: Vec<Vec<f64>>,
    /// J, of the whole field with that beyond the room; of a magnet counted
    /// from its remanence. In a field from outside, which has no end, that in
    /// the room.
    pub energy: f64,
    /// J, `∫ H dB` in each region; of a magnet counted from its remanence.
    pub energies: Vec<f64>,
    /// On each region; of the room 0.
    pub forces: Vec<BodyForce>,
    /// The regions of iron that are fuller than the last point of their
    /// curve somewhere.
    pub beyond: Vec<u32>,
    /// The windings whose current ends inside the room.
    pub closed: Vec<String>,
    /// Steps of Newton's method.
    pub steps: usize,
    /// What is left of the equations as a part of what drives the field.
    pub remainder: f64,
}

impl MagneticState {
    pub(super) fn of(equations: &Equations, a: &[f64]) -> Result<MagneticState, ElectroError> {
        let at = at_places(equations, a)?;
        let model = equations.model;
        let is_beyond = |r: &u32| {
            let law = &model.materials[*r as usize].law;
            let mut own = at.flux.iter().zip(&model.mesh.region);
            own.any(|(b, of)| of == r && law.is_beyond(*b))
        };
        Ok(MagneticState {
            beyond: (0..model.materials.len() as u32)
                .filter(is_beyond)
                .collect(),
            energies: energies(equations, a)?,
            forces: forces(equations, a)?,
            flux: at.flux,
            corner_flux: at.corner_flux,
            field: at.field,
            slopes: at.slopes,
            ..MagneticState::default()
        })
    }
}
