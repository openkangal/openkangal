// SPDX-License-Identifier: AGPL-3.0-or-later
//! The load of a pin in a hole, or of a bearing on a shaft: pressure with a
//! cosine distribution on the side that is pressed. Design:
//! `docs/design/fe-conditions.md`.

use super::quadrature::{visit_faces, FaceNodes};
use super::surface::traction_in;
use super::vector::{add, dot, finite, norm, perpendiculars, scale, V3};
use super::{Axis, ConditionError, LoadVector, Side};
use kangal_field::Mesh;
use std::f64::consts::FRAC_PI_2;

/// Radii of the face corners may differ by this part.
const SAME_RADIUS: f64 = 1e-3;
/// The mean over the faces of the normal's part along the radius: 1 for a
/// fine mesh of a cylinder, 0 for the flat end inside a rim.
const ROUND: f64 = 0.5;
/// Directions closer than this (radians) end the search of the pressed side.
const SETTLED: f64 = 1e-9;
/// Newton's steps tried before the angle is halved in.
const STEPS: usize = 12;
/// The side is cut out of the elements only nearly: where that makes the
/// direction jump, this (radians) is near enough. The resultant is exact.
const NEAR: f64 = 0.02;

/// A bearing load and its largest pressure (MPa).
#[derive(Clone, Debug)]
pub struct Bearing {
    pub load: LoadVector,
    pub peak_pressure: f64,
}

/// Presses `force` (N, perpendicular to `axis`) on the cylindrical `faces`.
/// The pressure is `max(0, q · e)`, `q` being the radial direction into the
/// material; `e` is found so that the resultant is exactly `force`, also on
/// part of a cylinder. It acts through the axis.
pub fn bearing(
    mesh: &Mesh,
    faces: &[Side],
    axis: &Axis,
    force: [f64; 3],
) -> Result<Bearing, ConditionError> {
    let size = norm(force);
    if !finite(force) || size == 0.0 {
        return Err(ConditionError::BadValue("the force"));
    }
    if dot(force, axis.direction).abs() > 1e-6 * size {
        return Err(ConditionError::AxialBearing);
    }
    let side = inner_side(mesh, faces, axis)?;

    // The radial direction into the material: outward from the axis in a
    // hole, towards it on a shaft. One answer for all the faces: a single
    // coarse element face can lean far off the cylinder.
    let inward = |x: V3| scale(axis.radial(x).unwrap_or([0.0; 3]), side);
    let [u, v] = perpendiculars(axis.direction);
    let wanted = [dot(force, u), dot(force, v)];

    // S(e) = ∫ q qᵀ over the side that e presses. It depends on the direction
    // of e alone, so that one angle is what is looked for: the one at which
    // S(e) e points along the force.
    let pressed = |e: V3| -> Result<[f64; 3], ConditionError> {
        let mut s = [0.0; 3];
        visit_faces(mesh, faces, Some(&|x, _| dot(inward(x), e)), |p| {
            let q = inward(p.x);
            let (a, b) = (dot(q, u), dot(q, v));
            s[0] += a * a * p.da;
            s[1] += a * b * p.da;
            s[2] += b * b * p.da;
        })?;
        Ok(s)
    };
    // The e that carries the force on the side `region` presses, and how far
    // it is turned from it.
    let carrying = |region: V3, s: [f64; 3]| -> Option<(V3, f64)> {
        let (det, trace) = (s[0] * s[2] - s[1] * s[1], s[0] + s[2]);
        if !(det > 1e-6 * trace * trace) {
            return None;
        }
        let e = add(
            scale(u, (s[2] * wanted[0] - s[1] * wanted[1]) / det),
            scale(v, (s[0] * wanted[1] - s[1] * wanted[0]) / det),
        );
        let turned = norm(add(
            scale(e, 1.0 / norm(e)),
            scale(region, -1.0 / norm(region)),
        ));
        Some((e, turned))
    };
    let done = |region: V3, e: V3| -> Result<Bearing, ConditionError> {
        let load = traction_in(mesh, faces, Some(&|x, _| dot(inward(x), region)), |p| {
            let q = inward(p.position);
            scale(q, dot(q, e))
        })?;
        let mut peak_pressure = 0.0f64;
        visit_faces(mesh, faces, None, |p| {
            peak_pressure = peak_pressure.max(dot(inward(p.x), e));
        })?;
        Ok(Bearing {
            load,
            peak_pressure,
        })
    };

    // Newton's steps, which end in a few on a fine mesh.
    let mut region = scale(force, 1.0 / size);
    for _ in 0..STEPS {
        let Some((e, turned)) = carrying(region, pressed(region)?) else {
            break;
        };
        if turned < SETTLED {
            return done(region, e);
        }
        region = e;
    }
    // On coarse elements they may go to and fro between two sides for ever.
    // The way S(e) e points turns with e, never against it (it is the slope
    // of a convex function), and is less than a quarter turn off it: the
    // angle is halved in.
    let along = scale(force, 1.0 / size);
    let across = add(scale(u, -dot(along, v)), scale(v, dot(along, u)));
    let at = |angle: f64| add(scale(along, angle.cos()), scale(across, angle.sin()));
    let (mut lo, mut hi) = (-FRAC_PI_2, FRAC_PI_2);
    while hi - lo > SETTLED {
        let middle = 0.5 * (lo + hi);
        let e = at(middle);
        let s = pressed(e)?;
        let (a, b) = (dot(e, u), dot(e, v));
        let held = [s[0] * a + s[1] * b, s[1] * a + s[2] * b];
        // Nothing is pressed: the force points past the end of the faces.
        if held == [0.0; 2] {
            return Err(ConditionError::NoBearing);
        }
        let past = wanted[0] * held[1] - wanted[1] * held[0];
        *(if past > 0.0 { &mut hi } else { &mut lo }) = middle;
    }
    let region = at(0.5 * (lo + hi));
    match carrying(region, pressed(region)?) {
        Some((e, turned)) if turned < NEAR => done(region, e),
        _ => Err(ConditionError::NoBearing),
    }
}

/// On which side of the cylinder the material is: 1 outside (a hole), -1
/// inside (a shaft). Refuses faces that are not on one cylinder around
/// `axis`. The corners lie on it exactly; the normals only on the whole,
/// since flat faces of a few elements around a narrow hole lean along it.
fn inner_side(mesh: &Mesh, faces: &[Side], axis: &Axis) -> Result<f64, ConditionError> {
    let (mut least, mut most) = (f64::MAX, 0.0f64);
    for &side in faces {
        for &x in FaceNodes::new(mesh, side)?.corners() {
            let r = norm(axis.arm(x));
            least = least.min(r);
            most = most.max(r);
        }
    }
    let (mut area, mut outward) = (0.0, 0.0);
    visit_faces(mesh, faces, None, |p| {
        area += p.da;
        outward += p.da * axis.radial(p.x).map_or(0.0, |r| dot(r, p.normal));
    })?;
    if outward.abs() > ROUND * area && most - least <= SAME_RADIUS * most {
        Ok(-outward.signum())
    } else {
        Err(ConditionError::NotACylinder)
    }
}
