// SPDX-License-Identifier: AGPL-3.0-or-later
//! The last look at a result before it is kept: a field with a value that is
//! no number is refused in words, whichever engine it came from. A picture or
//! a largest value would step over it.

use crate::analysis_fields::{Fields, Skin, Step};
use glam::DVec3;
use kangal_analysis::AnalysisError;

/// Refuses fields that are not numbers all over.
pub(crate) fn check(fields: &Fields) -> Result<(), AnalysisError> {
    let loose = loose(&fields.skin);
    match fields.steps.iter().find_map(|s| lost(s, &loose)) {
        None => Ok(()),
        Some(what) => Err(AnalysisError::Solve(format!(
            "{what} is not a number everywhere, so the result says nothing: look at the loads, \
             the material and the mesh"
        ))),
    }
}

/// The nodes that are on no face of a part. A picture brings pieces of its own along, such as the
/// surface of a liquid in a tray: these have no value of the walls, and that is no fault.
fn loose(skin: &Skin) -> Vec<bool> {
    let mut out = vec![false; skin.nodes.len()];
    for (t, face) in skin.triangles.iter().zip(&skin.faces) {
        if *face == u32::MAX {
            t.iter().for_each(|n| out[*n as usize] = true);
        }
    }
    out
}

/// The first field of `step` with a value that is no number. What only a wall has may be missing
/// at `loose` nodes; what a body has may not, for where one breaks its new skin is on no face
/// either. The film of a flow and the fields of described kinds may have places without a value.
fn lost(step: &Step, loose: &[bool]) -> Option<&'static str> {
    let counts = |i: usize| !loose.get(i).copied().unwrap_or(false);
    let vectors = |v: &[DVec3]| v.iter().any(|v| v.is_nan());
    let values = |v: &[f64]| v.iter().any(|v| v.is_nan());
    let pressure = (step.pressure.iter().enumerate()).any(|(i, v)| v.is_nan() && counts(i));
    let shear = (step.shear.iter().enumerate()).any(|(i, v)| v.is_nan() && counts(i));
    [
        (vectors(&step.displacement), "the displacement"),
        (values(&step.von_mises), "the stress"),
        (step.stress.iter().any(|s| values(s)), "the stress"),
        (values(&step.temperature), "the temperature"),
        (vectors(&step.flux), "the heat flux"),
        (values(&step.voltage), "the voltage"),
        (vectors(&step.current), "the current"),
        (values(&step.life), "the life"),
        (values(&step.damage), "the damage"),
        (values(&step.fatigue_safety), "the safety"),
        (values(&step.plastic_strain), "the plastic strain"),
        (values(&step.creep_strain), "the creep strain"),
        (values(&step.contact_pressure), "the contact pressure"),
        (values(&step.worn_depth), "the worn depth"),
        (values(&step.reserve), "the safety factor"),
        (values(&step.free_strain), "the strain of the temperatures"),
        (pressure, "the pressure"),
        (shear, "the pull along the walls"),
    ]
    .into_iter()
    .find_map(|(bad, what)| bad.then_some(what))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_field_without_a_number_is_refused_by_name() {
        let of = |stress: f64| Fields {
            steps: vec![Step {
                von_mises: vec![1.0, stress],
                fatigue_safety: vec![f64::INFINITY],
                ..Step::default()
            }],
            ..Fields::default()
        };
        assert!(check(&of(2.0)).is_ok());
        let why = check(&of(f64::NAN)).unwrap_err().to_string();
        assert!(why.contains("the stress"), "{why}");
    }

    /// A wall and a piece of the surface of a liquid, which has no pressure on a wall.
    #[test]
    fn only_a_piece_on_no_face_may_have_no_value() {
        let of = |wall: f64| Fields {
            skin: Arc::new(Skin {
                nodes: vec![DVec3::ZERO; 6],
                triangles: vec![[0, 1, 2], [3, 4, 5]],
                parabolic: false,
                faces: vec![0, u32::MAX],
            }),
            steps: vec![Step {
                pressure: vec![1.0, 2.0, wall, f64::NAN, f64::NAN, f64::NAN],
                ..Step::default()
            }],
        };
        assert!(check(&of(3.0)).is_ok());
        assert!(check(&of(f64::NAN)).is_err());
    }
}
