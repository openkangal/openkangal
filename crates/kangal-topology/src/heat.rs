// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a body should conduct heat (docs/design/topology-optimisation.md,
//! "Heat"). The equations of heat are those of a body that can move along one
//! axis only: with every other movement held and a material whose stiffness
//! is `k` on the whole main diagonal, the energy is `k |∇u|²`. So the
//! displacement along x stands for the rise of temperature, a force along x
//! for heat, and the solver and all rounds serve as they are. The compliance is
//! the thermal work, heat times rise.
//!
//! Units: K, mW and mW/(mm K), which is the same number as W/(m K).

use crate::elastic::{Displacements, Force, Hold, Matrix6, Model, Solver};
use crate::problem::Run;
use glam::DVec3;

/// What an empty voxel still conducts, as a part of the material. Faint
/// voxels of 1e-6 would shut the heat in.
pub const FAINT: f64 = 1e-3;

/// A material that conducts `k` in every direction.
pub fn conductor(k: f64) -> Matrix6 {
    std::array::from_fn(|r| std::array::from_fn(|c| if r == c { k } else { 0.0 }))
}

/// Makes a grid one for heat: nothing moves along y and z.
pub fn only_heat(model: &mut Model) {
    model.hold_where(|_| true, [false, true, true]);
}

/// Keeps `nodes` at the temperature everything is measured from.
pub fn keep_cold(model: &mut Model, nodes: Vec<usize>) {
    model.holds.push(Hold {
        nodes,
        axes: [true, false, false],
    });
}

/// Heat that goes in at nodes, mW.
pub fn heat(on: impl IntoIterator<Item = (usize, f64)>) -> Force {
    Force {
        on: on.into_iter().map(|(n, q)| (n, q * DVec3::X)).collect(),
    }
}

/// The rise at every node, K.
pub fn rises(solver: &Solver, model: &Model, u: &Displacements) -> Vec<f64> {
    let of = |n| solver.at_node(u, n).x;
    (0..model.node_count()).map(of).collect()
}

/// How such an optimisation is run.
pub fn run() -> Run {
    Run {
        soft: FAINT,
        ..Run::default()
    }
}
