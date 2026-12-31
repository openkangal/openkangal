// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loads of a case as forces on the nodes of its mesh
//! (docs/design/analysis-options.md, "Loads").

use crate::supports::{set, sides};
use crate::{Action, Load};
use glam::DVec3;
use kangal_fe::conditions::{
    bearing, body_force, force_and_moment, hydrostatic, rotation, thermal_load, traction, Axis,
    ConditionError, LoadVector, PerElement, Temperatures, ThermalMaterial, NEWTON,
};
use kangal_fe::Problem;
use kangal_field::Mesh;

/// kg/m³ to kg/mm³.
pub(crate) const PER_MM3: f64 = 1e-9;

impl Action {
    /// `part` (0 or more) of it, whose effect is so many times as large.
    #[must_use]
    pub fn times(self, part: f64) -> Action {
        let mut out = self;
        match &mut out {
            Action::Pressure(v) | Action::NormalForce(v) | Action::Along { pressure: v, .. } => {
                *v *= part
            }
            Action::Force(f) | Action::Bearing { force: f, .. } => *f *= part,
            Action::Gravity { pull, .. } => *pull *= part,
            Action::Remote { force, moment, .. } => {
                *force *= part;
                *moment *= part;
            }
            // Its level stays, it only gets lighter.
            Action::Liquid { pull, .. } => *pull *= part,
            // The pull of turning goes with the square of the speed.
            Action::Spin { speed, spin_up, .. } => {
                *speed *= part.sqrt();
                *spin_up *= part;
            }
            Action::Heat { rise, .. } => *rise *= part,
        }
        out
    }

    /// Does it act on the whole body, not on faces?
    pub fn on_body(&self) -> bool {
        matches!(
            self,
            Action::Gravity { .. } | Action::Spin { .. } | Action::Heat { .. }
        )
    }

    pub(crate) fn is_usable(&self) -> bool {
        let line = |p: DVec3, d: DVec3| p.is_finite() && d.try_normalize().is_some();
        let weight = |d: f64| d > 0.0 && d.is_finite();
        match *self {
            Action::Pressure(p) => p.is_finite(),
            Action::Force(f) => f.is_finite(),
            Action::NormalForce(f) => f.is_finite(),
            Action::Along {
                pressure, along, ..
            } => pressure.is_finite() && along.try_normalize().is_some(),
            Action::Remote {
                force, moment, at, ..
            } => force.is_finite() && moment.is_finite() && at.is_none_or(|p| p.is_finite()),
            Action::Bearing {
                force,
                point,
                direction,
            } => force.is_finite() && line(point, direction),
            Action::Liquid {
                surface,
                down,
                density,
                pull,
            } => line(surface, down) && weight(density) && pull.is_finite() && pull >= 0.0,
            Action::Gravity { pull, density } => pull.is_finite() && weight(density),
            Action::Spin {
                point,
                direction,
                speed,
                spin_up,
                density,
            } => {
                line(point, direction)
                    && speed.is_finite()
                    && spin_up.is_finite()
                    && weight(density)
            }
            Action::Heat { rise, expansion } => rise.is_finite() && expansion.is_finite(),
        }
    }
}

/// The element faces of all the faces `l` stands on.
fn all_sides(mesh: &Mesh, l: &Load) -> Result<Vec<(u32, u8)>, ConditionError> {
    let mut out = Vec::new();
    for &face in &l.faces {
        out.extend_from_slice(sides(mesh, face)?);
    }
    Ok(out)
}

/// The area of `sides` and its centre, by the quadrature of the loads.
pub(crate) fn centre(mesh: &Mesh, sides: &[(u32, u8)]) -> Result<(f64, DVec3), ConditionError> {
    let sum = |v: LoadVector| Ok::<_, ConditionError>(v.resultant(mesh, [0.0; 3])?.force);
    let area = sum(traction(mesh, sides, |_| [1.0, 0.0, 0.0])?)?[0];
    let first = DVec3::from(sum(traction(mesh, sides, |p| p.position)?)?);
    if !(area > 0.0) {
        return Err(ConditionError::Degenerate);
    }
    Ok((area, first / area))
}

/// Puts `loads` into `out`; the part of a heated body stands
/// apart: its forces only stand for the strain it wants to take.
pub(crate) fn load(
    loads: &[Load],
    mesh: &Mesh,
    out: &mut Problem,
) -> Result<Option<LoadVector>, ConditionError> {
    let mut heat: Option<LoadVector> = None;
    for l in loads {
        let more = match l.action {
            Action::Pressure(p) => {
                for &face in &l.faces {
                    out.pressure_on_side_set(mesh, &set(face), p)?;
                }
                continue;
            }
            Action::NormalForce(force) => {
                let (area, _) = centre(mesh, &all_sides(mesh, l)?)?;
                for &face in &l.faces {
                    out.pressure_on_side_set(mesh, &set(face), force / area)?;
                }
                continue;
            }
            Action::Force(force) => {
                spread(mesh, l, force, out)?;
                continue;
            }
            Action::Along {
                pressure,
                along,
                projected,
            } => {
                let along = along.normalize_or_zero();
                traction(mesh, &all_sides(mesh, l)?, |p| {
                    // The part of the face that is seen along the direction.
                    let seen = match projected {
                        true => (-DVec3::from(p.normal).dot(along)).max(0.0),
                        false => 1.0,
                    };
                    (along * pressure * seen).into()
                })?
            }
            Action::Remote {
                force, moment, at, ..
            } => {
                let sides = all_sides(mesh, l)?;
                let at = match at {
                    Some(at) => at,
                    None => centre(mesh, &sides)?.1,
                };
                force_and_moment(mesh, &sides, force.into(), moment.into(), at.into())?
            }
            Action::Bearing {
                force,
                point,
                direction,
            } => {
                let axis = Axis::new(point.into(), direction.into())?;
                // A pin that can slide takes nothing along its axis.
                let along = direction.normalize();
                let across = force - along * force.dot(along);
                if across.length() <= 1e-9 * force.length() {
                    continue;
                }
                let force = across - along * across.dot(along);
                bearing(mesh, &all_sides(mesh, l)?, &axis, force.into())?.load
            }
            Action::Liquid {
                surface,
                down,
                density,
                pull,
            } => {
                let weight = density * PER_MM3 * pull * NEWTON;
                let sides = all_sides(mesh, l)?;
                hydrostatic(mesh, &sides, surface.into(), down.into(), weight)?
            }
            Action::Gravity { pull, density } => {
                let density = PerElement::One(density * PER_MM3);
                body_force(mesh, density, |_| pull.into())?
            }
            Action::Spin {
                point,
                direction,
                speed,
                spin_up,
                density,
            } => {
                let axis = Axis::new(point.into(), direction.into())?;
                let density = PerElement::One(density * PER_MM3);
                rotation(mesh, density, &axis, speed, spin_up)?
            }
            Action::Heat { rise, expansion } => {
                let at_nodes = vec![rise; mesh.nodes.len()];
                let temperatures = Temperatures {
                    at_nodes: &at_nodes,
                    reference: 0.0,
                };
                let material = PerElement::One(ThermalMaterial::isotropic(out.material, expansion));
                let more = thermal_load(mesh, material, temperatures)?;
                match &mut heat {
                    Some(sum) => sum.add(&more, 1.0)?,
                    None => heat = Some(more.clone()),
                }
                more
            }
        };
        out.loads.extend(more.to_loads());
    }
    Ok(heat)
}

/// The total `force` over the faces of `l`, even over their area.
fn spread(mesh: &Mesh, l: &Load, force: DVec3, out: &mut Problem) -> Result<(), ConditionError> {
    let mut areas = Vec::with_capacity(l.faces.len());
    for &face in &l.faces {
        areas.push(kangal_fe::side_set_area(mesh, &set(face))?);
    }
    let total: f64 = areas.iter().sum();
    if !(total > 0.0) {
        return Err(ConditionError::Empty("faces"));
    }
    for (&face, area) in l.faces.iter().zip(areas) {
        let part = force * (area / total);
        out.force_on_side_set(mesh, &set(face), part.into())?;
    }
    Ok(())
}

/// The strain every heated body wants to take, the same everywhere: the sum
/// over the loads.
pub(crate) fn free_strain(loads: &[Load]) -> f64 {
    let of = |l: &Load| match l.action {
        Action::Heat { rise, expansion } => rise * expansion,
        _ => 0.0,
    };
    loads.iter().map(of).sum()
}
