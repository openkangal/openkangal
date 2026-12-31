// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pressures among loads that turn with their faces, side by side of the
//! elements, for the studies that ask what a load does while a wall leans
//! (docs/design/loaded-states.md, "Pressure that turns with its face").

use super::loose::by_body;
use super::spread::{facing, inner, triangles};
use super::{BodyFace, Load};
use crate::compute::solve_error;
use crate::frequency::TONNE_PER_MM3;
use crate::supports::sides;
use crate::{Action, AnalysisError, Meshed};
use glam::DVec3;
use kangal_fe::conditions::Side;
use kangal_fe::loaded::Following;
use kangal_field::Mesh;

/// Said when the pressure that keeps its direction gives the lower factor.
const OPEN_RIM: &str =
    "the rim of a pressed face can move here, so what the pressure does while it turns with the \
     face depends on the way there: it was also taken to keep its direction, and that lower \
     factor is the one told";
/// The same where no factor is left to tell.
const OPEN_RIM_NONE: &str =
    "the rim of a pressed face can move here, so what the pressure does while it turns with the \
     face depends on the way there: it was taken to keep its direction";

/// What is said when the pressures were taken to keep their direction.
pub(crate) fn open_rim(has_factor: bool) -> &'static str {
    match has_factor {
        true => OPEN_RIM,
        false => OPEN_RIM_NONE,
    }
}

/// Sides of one body under one pressure.
pub(super) struct Leaning {
    body: usize,
    sides: Vec<Side>,
    pressure: f64,
}

impl Leaning {
    pub fn following(all: &[Leaning]) -> Vec<Following<'_>> {
        all.iter()
            .map(|l| Following {
                body: l.body,
                faces: &l.sides,
                pressure: l.pressure,
            })
            .collect()
    }
}

/// `faces` with the sides of the elements on each.
fn on(meshes: &[Mesh], faces: &[BodyFace]) -> Result<Vec<(usize, Vec<Side>)>, AnalysisError> {
    let mut out = Vec::new();
    for (body, faces) in by_body(faces) {
        for face in faces {
            let own = sides(&meshes[body], face).map_err(solve_error)?;
            out.push((body, own.to_vec()));
        }
    }
    Ok(out)
}

/// The mean of `of` over a side, and its area.
pub(crate) fn mean(mesh: &Mesh, side: Side, of: impl Fn(DVec3) -> f64) -> (f64, f64) {
    let (mut sum, mut area) = (0.0, 0.0);
    for flat in triangles(mesh, side) {
        let own = facing(flat).1;
        sum += own * inner(flat).into_iter().map(&of).sum::<f64>() / 3.0;
        area += own;
    }
    (if area > 0.0 { sum / area } else { 0.0 }, area)
}

/// Those of `loads` on the meshes of the bodies.
pub(super) fn leaning(meshed: &[&Meshed], loads: &[Load]) -> Result<Vec<Leaning>, AnalysisError> {
    let is_one = |l: &Load| match l {
        Load::Faces { action, .. } => matches!(
            action,
            Action::Pressure(_) | Action::NormalForce(_) | Action::Liquid { .. }
        ),
        Load::Pressed(_) | Load::Spread(_) | Load::Opened { .. } => true,
        _ => false,
    };
    let mut out = Vec::new();
    if !loads.iter().any(is_one) {
        return Ok(out);
    }
    let meshes: Vec<Mesh> = meshed.iter().map(|m| (*m.mesh).clone()).collect();
    let mut put = |body: usize, sides: Vec<Side>, pressure: f64| {
        if pressure != 0.0 && !sides.is_empty() {
            out.push(Leaning {
                body,
                sides,
                pressure,
            });
        }
    };
    for load in loads.iter().filter(|l| is_one(l)) {
        match load {
            Load::Faces { action, faces } => {
                let on = on(&meshes, faces)?;
                match action {
                    Action::Pressure(p) => on.into_iter().for_each(|(b, s)| put(b, s, *p)),
                    Action::NormalForce(force) => {
                        let area = |(b, s): &(usize, Vec<Side>)| -> f64 {
                            let own = s.iter().map(|s| mean(&meshes[*b], *s, |_| 0.0).1);
                            own.sum()
                        };
                        let whole: f64 = on.iter().map(area).sum();
                        on.into_iter().for_each(|(b, s)| put(b, s, force / whole));
                    }
                    Action::Liquid {
                        surface,
                        down,
                        density,
                        pull,
                    } => {
                        let under = under(*surface, *down, density * pull);
                        for (b, sides) in on {
                            for s in sides {
                                put(b, vec![s], mean(&meshes[b], s, &under).0);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Load::Opened {
                body,
                pressure,
                sides,
            } => put(*body, sides.to_vec(), *pressure),
            Load::Pressed(_) | Load::Spread(_) => {
                let each = match load {
                    Load::Spread(own) => own.on_sides(&meshes)?,
                    Load::Pressed(own) => own.on_sides(&meshes)?,
                    _ => Vec::new(),
                };
                for (b, sides) in each.into_iter().enumerate() {
                    sides.into_iter().for_each(|(s, p)| put(b, vec![s], p));
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

/// The pressure of a liquid at rest, MPa; `heavy`: kg/m³ times mm/s².
pub(crate) fn under(surface: DVec3, down: DVec3, heavy: f64) -> impl Fn(DVec3) -> f64 {
    let down = down.normalize_or_zero();
    move |x| heavy * TONNE_PER_MM3 * (x - surface).dot(down).max(0.0)
}
