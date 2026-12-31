// SPDX-License-Identifier: AGPL-3.0-or-later
//! Restraints on faces of a thin part as what they are for its shell.
//!
//! A face that ends a wall holds the wall over its whole thickness: what stops
//! `d · (u + θ × z s)` for every height `z` stops the displacement along `d` and
//! the turn about `s × d`. Held along its own normal it does not
//! turn in the surface either: the wall goes on behind it as its mirror image. A
//! side of a wall held along its normal does not tilt
//! either; held along the wall only its displacement stops.

use super::answers::{Before, Held};
use super::beds::Bed;
use super::faces::{Faces, OnFace};
use crate::{AnalysisError, Hold, Restraint};
use glam::DVec3;
use kangal_shell::{Model, Place, Rail, TURN_X, TURN_Y, TURN_Z, X, Y, Z};

/// Puts the restraints into the model; what holds for each of them.
pub(super) fn add(
    model: &mut Model,
    faces: &Faces,
    restraints: &[Restraint],
) -> Result<Vec<Held>, AnalysisError> {
    let mut out = Vec::with_capacity(restraints.len());
    for r in restraints {
        if !r.narrow.is_empty() {
            return Err(AnalysisError::Condition(
                "a thin part is computed as the middle of its walls, which has no edge or corner \
                 of the solid: hold the face of the end instead"
                    .into(),
            ));
        }
        let mut own = Held::default();
        let first = model.springs.len();
        for &face in &r.faces {
            let on = faces.on(face)?;
            if let Hold::Elastic { across, along } = r.hold {
                let bed = Bed { across, along };
                model.springs.extend(bed.under(faces, face, &on));
                continue;
            }
            if let Hold::Resting { .. } = r.hold {
                return Err(presses_only());
            }
            let is_side = matches!(on, OnFace::Side(_));
            for p in on.points(faces.middle) {
                if faces.hangs(p) {
                    continue;
                }
                let before = Before::of(model);
                at_point(model, faces, r.hold, face, p, is_side)?;
                own.grip(model, before, Place::Point(p));
            }
        }
        own.springs = first..model.springs.len();
        out.push(own);
    }
    Ok(out)
}

fn at_point(
    model: &mut Model,
    faces: &Faces,
    hold: Hold,
    face: usize,
    p: u32,
    is_side: bool,
) -> Result<(), AnalysisError> {
    let (up, out) = (faces.normals[p as usize], faces.normal(face, p));
    match hold {
        Hold::Clamp => model.hold(p, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]),
        Hold::Slide => along(model, p, faces.normal(face, p), 0.0, [up, out], is_side),
        Hold::Directions { axes, values } => {
            let place = faces.middle.points[p as usize];
            let Some(directions) = axes.at(place) else {
                return Err(AnalysisError::Condition(
                    "a restraint around an axis has a point on that axis".into(),
                ));
            };
            for (d, value) in directions.into_iter().zip(values) {
                if let Some(value) = value {
                    along(model, p, d, value, [up, out], is_side);
                }
            }
        }
        // Its springs hold the shells, not single points.
        Hold::Elastic { .. } => {}
        Hold::Resting { .. } => return Err(presses_only()),
        Hold::Carried => {
            return Err(AnalysisError::Condition(
                "a detail that moves as another study says is computed as a solid".into(),
            ))
        }
    }
    Ok(())
}

/// Walls and bars are solved at once, which a support that lets go is not.
pub(super) fn presses_only() -> AnalysisError {
    AnalysisError::Condition(
        "a support that only presses is known to static and nonlinear studies of solids: let it \
         pull too, or compute the part as a solid"
            .into(),
    )
}

/// Stops the displacement along `d` of the material at a point with the shell
/// normal `up` on a face with the normal `out`.
fn along(model: &mut Model, p: u32, d: DVec3, value: f64, [up, out]: [DVec3; 2], is_side: bool) {
    let place = Place::Point(p);
    model.rails.push(Rail {
        place,
        turn: false,
        direction: d,
        value,
    });
    let mut still = |axis: DVec3| {
        model.rails.push(Rail {
            place,
            turn: true,
            direction: axis,
            value: 0.0,
        });
    };
    if is_side {
        if d.dot(up).abs() > 0.7 {
            let one = up.any_orthonormal_vector();
            still(one);
            still(up.cross(one));
        }
    } else {
        let axis = up.cross(d);
        if axis.length() > 1e-3 {
            still(axis.normalize());
        }
        if d.dot(out).abs() > 0.7 {
            still(up);
        }
    }
}
