// SPDX-License-Identifier: AGPL-3.0-or-later
//! A force and a moment spread over faces with exactly the given resultant:
//! remote forces, couples on a shaft end, weights of parts left out.
//! Design: `docs/design/fe-conditions.md`.

use super::quadrature::visit_faces;
use super::surface::traction;
use super::vector::{add, cross, dot, finite, scale, solve3, sub};
use super::{ConditionError, LoadVector, Side};
use kangal_field::Mesh;

/// Spreads `force` (N) and `moment` (N·mm) that act at the point `at`, on
/// the faces or away from them. The traction is `a + b × r`, with `r` from
/// the centre of area: even for the force, growing linearly for the moment,
/// as in a beam section. The faces stay free to deform.
pub fn force_and_moment(
    mesh: &Mesh,
    faces: &[Side],
    force: [f64; 3],
    moment: [f64; 3],
    at: [f64; 3],
) -> Result<LoadVector, ConditionError> {
    if !(finite(force) && finite(moment) && finite(at)) {
        return Err(ConditionError::BadValue("the force"));
    }
    let mut area = 0.0;
    let mut first = [0.0; 3];
    visit_faces(mesh, faces, None, |p| {
        area += p.da;
        first = add(first, scale(p.x, p.da));
    })?;
    let centre = scale(first, 1.0 / area);
    let mut inertia = [[0.0; 3]; 3];
    visit_faces(mesh, faces, None, |p| {
        let r = sub(p.x, centre);
        for (i, row) in inertia.iter_mut().enumerate() {
            row[i] += dot(r, r) * p.da;
            for (c, x) in row.iter_mut().zip(r) {
                *c -= r[i] * x * p.da;
            }
        }
    })?;
    let couple = add(moment, cross(sub(at, centre), force));
    let turn = solve3(&inertia, couple).ok_or(ConditionError::Degenerate)?;
    let even = scale(force, 1.0 / area);
    traction(mesh, faces, |p| {
        add(even, cross(turn, sub(p.position, centre)))
    })
}
