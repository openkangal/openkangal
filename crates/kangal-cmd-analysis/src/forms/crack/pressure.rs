// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pressure that stands in a crack and opens it (docs/design/cracks.md,
//! "Pressure in the crack"): typed, or that of the wall the crack opens to.

use super::{place, why};
use crate::analysis::{Item, Load, Settings, Study};
use crate::analysis_case::faces;
use crate::engines::{BodyOf, Job};
use kangal_analysis::AnalysisError;

/// Pressures closer than this part of each other are the same.
const SAME: f64 = 1e-9;

/// MPa on both faces of the crack with the settings `s`; 0: none. `from` is
/// the case whose loads pull at the crack; `inside`: it opens to no wall.
pub(super) fn entering(
    job: &Job,
    bodies: &[BodyOf],
    s: &Settings,
    from: Option<&Study>,
    inside: bool,
) -> Result<f64, AnalysisError> {
    match s.chosen("enters") {
        "typed" => Ok(s.get("entering")),
        "wall" if inside => Err(why(
            "a crack inside the wall opens to no face: type the pressure in it",
        )),
        "wall" => {
            let from = from.ok_or_else(|| {
                why("no case goes in whose pressure could enter the crack: type the pressure")
            })?;
            on_wall(job, bodies, from)
        }
        _ => Ok(0.0),
    }
}

/// What the case `from` presses with on the faces of the Crack Place.
fn on_wall(job: &Job, bodies: &[BodyOf], from: &Study) -> Result<f64, AnalysisError> {
    let (_, body, wall) = place::asked(job, bodies)?
        .ok_or_else(|| why("say where the crack is with a Crack Place on its faces"))?;
    let on = |l: &Item<Load>| {
        let picked = job.a.with_groups(&l.supports, &l.groups);
        faces(bodies[body].solid, &picked)
    };
    let mut each = vec![0.0; wall.len()];
    for l in &from.loads {
        let pressure = match l.what {
            Load::Pressure(p) if l.varies.is_none() => p,
            Load::Pressure(_) | Load::Liquid { .. } => {
                if on(l).iter().any(|f| wall.contains(f)) {
                    return Err(why(format!(
                        "the pressure of {} differs from place to place: type the one at the crack",
                        l.name
                    )));
                }
                continue;
            }
            _ => continue,
        };
        let own = on(l);
        for (sum, face) in each.iter_mut().zip(&wall) {
            if own.contains(face) {
                *sum += pressure;
            }
        }
    }
    let first = each.first().copied().unwrap_or(0.0);
    if each.iter().any(|p| (p - first).abs() > SAME * first.abs()) {
        return Err(why(
            "the faces of the Crack Place are under different pressures: leave the one the crack \
             opens to, or type the pressure",
        ));
    }
    match first > 0.0 {
        true => Ok(first),
        false => Err(why(format!(
            "{} has no pressure on the faces of the Crack Place that could enter the crack: type \
             the pressure",
            from.name
        ))),
    }
}
