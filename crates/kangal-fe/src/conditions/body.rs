// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads on the volume: gravity, acceleration and rotation. Design:
//! `docs/design/fe-conditions.md`.

use super::quadrature::VolumeRule;
use super::vector::{cross, finite, scale, sub, V3};
use super::{solids, Axis, ConditionError, LoadVector, PerElement, NEWTON};
use kangal_field::Mesh;

/// The force `density × field(position)`, with the density in kg/mm³ and
/// the field in mm/s².
pub fn body_force(
    mesh: &Mesh,
    density: PerElement<f64>,
    field: impl Fn([f64; 3]) -> [f64; 3],
) -> Result<LoadVector, ConditionError> {
    let block = solids(mesh)?;
    density.check(block.len())?;
    let rule = VolumeRule::new(mesh);
    let mut out = LoadVector::zero(mesh);
    for e in 0..block.len() {
        let rho = density.at(e);
        if !(rho >= 0.0 && rho.is_finite()) {
            return Err(ConditionError::BadValue("the density"));
        }
        if rho == 0.0 {
            continue;
        }
        rule.visit(mesh, e, |p| {
            let force = scale(field(p.x), rho * NEWTON * p.dv);
            for (&node, n) in block.element(e).iter().zip(p.n) {
                out.push(node, scale(force, n));
            }
        })?;
    }
    out.checked("the acceleration")
}

/// The weight of the part in the field `g` (mm/s², pointing down).
pub fn gravity(
    mesh: &Mesh,
    density: PerElement<f64>,
    g: [f64; 3],
) -> Result<LoadVector, ConditionError> {
    body_force(mesh, density, |_| g)
}

/// The inertia force on a part whose support accelerates by `a` (mm/s²):
/// it acts against `a`.
pub fn acceleration(
    mesh: &Mesh,
    density: PerElement<f64>,
    a: [f64; 3],
) -> Result<LoadVector, ConditionError> {
    body_force(mesh, density, |_| scale(a, -1.0))
}

/// The inertia force on a part that turns about `axis` with `speed` (rad/s)
/// and gains `spin_up` (rad/s²), both right-handed about the axis: outward
/// `ω² r`, and against the spin-up.
pub fn rotation(
    mesh: &Mesh,
    density: PerElement<f64>,
    axis: &Axis,
    speed: f64,
    spin_up: f64,
) -> Result<LoadVector, ConditionError> {
    let spin: V3 = scale(axis.direction, spin_up);
    if !speed.is_finite() || !finite(spin) {
        return Err(ConditionError::BadValue("the speed of rotation"));
    }
    body_force(mesh, density, |x| {
        let arm = axis.arm(x);
        sub(scale(arm, speed * speed), cross(spin, arm))
    })
}
