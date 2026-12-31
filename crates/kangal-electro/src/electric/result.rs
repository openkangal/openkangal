// SPDX-License-Identifier: AGPL-3.0-or-later
//! What comes out of an electrostatic computation.

use super::equations::Equations;
use super::fields::{element_fields, energies};
use super::forces::forces;
use kangal_field::vec3::V3;

/// The field and the numbers that follow from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ElectricState {
    /// V, at the nodes of the mesh.
    pub potential: Vec<f64>,
    /// V/mm, in the middle of each element; 0 inside conductors.
    pub field: Vec<V3>,
    /// V/mm, at the corners of each element: the field of second order
    /// changes inside it.
    pub corner_field: Vec<[V3; 4]>,
    /// Of each conductor, V.
    pub voltages: Vec<f64>,
    /// C.
    pub charges: Vec<f64>,
    /// F, by rows: the charge of the first conductor for a volt on the
    /// second, all others at 0 (the matrix of Maxwell; its entries beside
    /// the diagonal are negative).
    pub capacitance: Vec<Vec<f64>>,
    /// J, with that of the space beyond the room.
    pub energy: f64,
    /// J, in each region of the mesh.
    pub energies: Vec<f64>,
    /// On each region; of the room 0.
    pub forces: Vec<BodyForce>,
    /// What is left of the equations as a part of the largest charge.
    pub remainder: f64,
}

/// What the field does to a body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyForce {
    /// N.
    pub force: V3,
    /// N·mm, about the origin.
    pub torque: V3,
}

impl BodyForce {
    /// Adds the work of the stresses in an element: `push` is `-T grad g`
    /// times the volume (J/mm), at the point `at`.
    pub(crate) fn push(&mut self, push: V3, at: V3) {
        use kangal_field::vec3::{add, cross};
        add(&mut self.force, crate::NEWTON, push);
        add(&mut self.torque, crate::NEWTON, cross(at, push));
    }

    /// The torque about another point, N·mm.
    pub fn torque_about(&self, point: V3) -> V3 {
        let moved = kangal_field::vec3::cross(point, self.force);
        kangal_field::vec3::sub(self.torque, moved)
    }
}

impl ElectricState {
    pub(super) fn of(
        equations: &Equations,
        potential: Vec<f64>,
        voltages: Vec<f64>,
        charges: Vec<f64>,
        capacitance: Vec<Vec<f64>>,
        energy: f64,
        remainder: f64,
    ) -> ElectricState {
        let (field, corner_field) = element_fields(equations, &potential);
        let nodes = equations.model.mesh.nodes.len();
        ElectricState {
            energies: energies(equations, &potential),
            forces: forces(equations, &potential),
            potential: potential[..nodes].to_vec(),
            field,
            corner_field,
            voltages,
            charges,
            capacitance,
            energy,
            remainder,
        }
    }

    /// The partial capacitance (F) between two conductors, the one a drawing
    /// of a circuit shows; of one with itself that to ground.
    pub fn between(&self, i: usize, j: usize) -> f64 {
        if i == j {
            self.capacitance[i].iter().sum()
        } else {
            -self.capacitance[i][j]
        }
    }
}
