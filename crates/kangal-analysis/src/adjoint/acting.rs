// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loads of a static case in the terms `kangal_fe::adjoint` follows; one
//! whose change with the shape is not followed is refused.

use super::refuse;
use crate::compute::{condition_error, solve_error, unloaded};
use crate::loads::{free_strain, load, PER_MM3};
use crate::supports::sides;
use crate::{Action, AnalysisError, StaticCase};
use glam::DVec3;
use kangal_fe::adjoint::{Acting, BodyField, FaceLoad, Push, Warming};
use kangal_fe::conditions::NEWTON;
use kangal_field::Mesh;

/// The loads of `case` in the terms that are followed.
pub(super) fn acting(case: &StaticCase, mesh: &Mesh) -> Result<Acting, AnalysisError> {
    let mut out = Acting {
        warming: Warming {
            even: held_back(case) * free_strain(&case.loads),
            ..Warming::default()
        },
        ..Acting::default()
    };
    for l in &case.loads {
        let push =
            match l.action {
                Action::Pressure(p) => Push::Pressure(p),
                Action::NormalForce(f) => Push::Total(f),
                Action::Force(f) => Push::Force(f.into()),
                Action::Liquid {
                    surface,
                    down,
                    density,
                    pull,
                } => Push::Liquid {
                    surface: surface.into(),
                    down: down.normalize_or_zero().into(),
                    weight: density * PER_MM3 * pull * NEWTON,
                },
                Action::Gravity { pull, density } => {
                    let force = pull * (density * PER_MM3 * NEWTON);
                    out.body.add(BodyField::of(|_| force.into()));
                    continue;
                }
                Action::Spin {
                    point,
                    direction,
                    speed,
                    spin_up,
                    density,
                } => {
                    let axis = direction.normalize_or_zero();
                    let mass = density * PER_MM3 * NEWTON;
                    out.body.add(BodyField::of(|x| {
                        let off = DVec3::from(x) - point;
                        let arm = off - axis * off.dot(axis);
                        (mass * (arm * speed * speed - (axis * spin_up).cross(arm))).into()
                    }));
                    continue;
                }
                Action::Heat { .. } => continue,
                Action::Remote { .. } => return Err(refuse(
                    "a force at a distance or a moment is spread by the shape of its faces: how \
                     that changes with the shape is not computed yet",
                )),
                Action::Along { .. } => {
                    return Err(refuse(
                        "how a pressure in a direction changes with the shape is not computed yet",
                    ))
                }
                Action::Bearing { .. } => return Err(refuse(
                    "where a pin presses changes with the shape: that is not computed yet for a \
                     bearing load",
                )),
            };
        let mut on = Vec::new();
        for &face in &l.faces {
            on.extend_from_slice(sides(mesh, face).map_err(solve_error)?);
        }
        out.faces.push(FaceLoad { sides: on, push });
    }
    Ok(out)
}

/// The pressure that holds back a free strain of 1, MPa.
pub(super) fn held_back(case: &StaticCase) -> f64 {
    case.material.young / (1.0 - 2.0 * case.material.poisson)
}

/// The forces on the nodes without those that stand for the warming.
pub(super) fn forces(case: &StaticCase, mesh: &Mesh) -> Result<Vec<f64>, AnalysisError> {
    let cold: Vec<_> = (case.loads.iter())
        .filter(|l| !matches!(l.action, Action::Heat { .. }))
        .cloned()
        .collect();
    let mut out = unloaded(case.material);
    load(&cold, mesh, &mut out).map_err(condition_error)?;
    kangal_fe::load_vector(mesh, &out).map_err(solve_error)
}
