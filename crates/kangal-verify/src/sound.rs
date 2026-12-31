// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the problems of sound share: air and water in mm, t and s, and the
//! errors of the engine.

use crate::{Input, Run, VerifyError};
use kangal_field::Mesh;
use kangal_sound::{Medium, SoundError, Space};

/// mm/s.
pub const SPEED: f64 = 343_000.0;
/// t/mm³.
pub const DENSITY: f64 = 1.2e-12;
/// Pa in a MPa.
pub const PA: f64 = 1e6;

pub fn air() -> Medium {
    Medium::new(DENSITY, SPEED)
}

pub fn with_air(mut inputs: Vec<Input>) -> Vec<Input> {
    inputs.push(Input::new("speed of sound", SPEED / 1000.0, "m/s"));
    inputs.push(Input::new("density of the air", 1e12 * DENSITY, "kg/m³"));
    inputs
}

pub fn space(mesh: &Mesh) -> Result<Space<'_>, VerifyError> {
    Ok(Space::of(mesh, air(), &|| false)?)
}

pub fn run_of(mesh: &Mesh, values: Vec<f64>) -> Run {
    Run {
        elements: mesh.element_count(),
        nodes: mesh.nodes.len(),
        values,
    }
}

impl From<SoundError> for VerifyError {
    fn from(e: SoundError) -> Self {
        VerifyError::Engine(e.to_string())
    }
}
