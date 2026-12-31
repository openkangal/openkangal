// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads on faces that vary in space: pressure, hydrostatic pressure and
//! traction. Design: `docs/design/fe-conditions.md`.

use super::quadrature::{visit_faces, Region};
use super::vector::{dot, finite, scale, sub, unit, V3};
use super::{ConditionError, LoadVector, Side};
use kangal_field::Mesh;

/// A place on a loaded face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfacePoint {
    pub position: [f64; 3],
    /// Out of the material, length one.
    pub normal: [f64; 3],
}

/// Force per area `value(place)` in MPa, in the axes of the part.
pub fn traction(
    mesh: &Mesh,
    faces: &[Side],
    value: impl Fn(&SurfacePoint) -> [f64; 3],
) -> Result<LoadVector, ConditionError> {
    traction_in(mesh, faces, None, value)
}

/// `traction` over the part of the faces where `region` is positive.
pub(crate) fn traction_in(
    mesh: &Mesh,
    faces: &[Side],
    region: Option<Region>,
    value: impl Fn(&SurfacePoint) -> V3,
) -> Result<LoadVector, ConditionError> {
    let mut out = LoadVector::zero(mesh);
    visit_faces(mesh, faces, region, |p| {
        let t = value(&SurfacePoint {
            position: p.x,
            normal: p.normal,
        });
        let force = scale(t, p.da);
        for (&node, n) in p.nodes.iter().zip(p.n) {
            out.push(node, scale(force, *n));
        }
    })?;
    out.checked("the value of the load")
}

/// The places of `faces` a load is asked for at, with the area, mm², each stands
/// for.
pub fn face_points(
    mesh: &Mesh,
    faces: &[Side],
) -> Result<Vec<(SurfacePoint, f64)>, ConditionError> {
    let mut out = Vec::new();
    visit_faces(mesh, faces, None, |p| {
        let point = SurfacePoint {
            position: p.x,
            normal: p.normal,
        };
        out.push((point, p.da));
    })?;
    Ok(out)
}

/// Pressure `value(position)` in MPa, positive into the material.
pub fn pressure(
    mesh: &Mesh,
    faces: &[Side],
    value: impl Fn([f64; 3]) -> f64,
) -> Result<LoadVector, ConditionError> {
    traction(mesh, faces, |p| scale(p.normal, -value(p.position)))
}

/// Pressure that is `value` at `at` and changes by `gradient` (MPa/mm)
/// everywhere, also below zero.
pub fn linear_pressure(
    mesh: &Mesh,
    faces: &[Side],
    at: [f64; 3],
    value: f64,
    gradient: [f64; 3],
) -> Result<LoadVector, ConditionError> {
    pressure(mesh, faces, |x| value + dot(gradient, sub(x, at)))
}

/// The pressure of a liquid at rest: zero above the surface through
/// `surface`, below it `specific_weight` (N/mm³) times the depth along
/// `down`. Faces cut by the surface are loaded up to it. Faces wholly above
/// it give no load.
pub fn hydrostatic(
    mesh: &Mesh,
    faces: &[Side],
    surface: [f64; 3],
    down: [f64; 3],
    specific_weight: f64,
) -> Result<LoadVector, ConditionError> {
    let Some(down) = unit(down).filter(|_| finite(surface)) else {
        return Err(ConditionError::BadValue("the liquid surface"));
    };
    if !(specific_weight >= 0.0 && specific_weight.is_finite()) {
        return Err(ConditionError::BadValue("the specific weight"));
    }
    let depth = |x: V3| dot(sub(x, surface), down);
    traction_in(mesh, faces, Some(&|x, _| depth(x)), |p| {
        scale(p.normal, -specific_weight * depth(p.position))
    })
}
