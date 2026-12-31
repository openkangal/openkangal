// SPDX-License-Identifier: AGPL-3.0-or-later
//! How wrong the shapes of a study are, body by body: ways to vibrate or to
//! buckle, and the states of a nonlinear case (docs/design/error-estimate.md,
//! "Shapes and states").

use super::loads::{of_body, uneven_strain};
use super::{Load, Structure};
use crate::finer::{spread, together};
use crate::loads::free_strain;
use crate::own_stress::FreeStrain;
use crate::refine::{error_by, error_with};
use crate::{AnalysisError, Material, Meshed};
use glam::DVec3;
use kangal_fe::error::ErrorEstimate;

/// So many shapes are judged at most: more say nothing new about the mesh.
const JUDGED: usize = 20;
/// Close to 0.5 the change of volume alone would count, which such a material
/// does not take.
const LARGEST_POISSON: f64 = 0.45;

/// The displacements of each body out of those of all, as the element layer
/// takes them; `None`: they are of other meshes.
fn by_body(all: &[DVec3], meshed: &[&Meshed]) -> Option<Vec<Vec<f64>>> {
    let count: usize = meshed.iter().map(|m| m.nodes()).sum();
    if all.len() != count {
        return None;
    }
    let mut rest = all;
    let own = |m: &&Meshed| {
        let (own, others) = rest.split_at(m.nodes());
        rest = others;
        own.iter().flat_map(|d| d.to_array()).collect()
    };
    Some(meshed.iter().map(own).collect())
}

/// The error of the bodies in all of the `shapes` together, whose sizes say
/// nothing: each counts alike. A frequency is off by about half the square of
/// this error, a buckling factor by about its square.
pub fn shape_errors(
    materials: &[Material],
    meshed: &[&Meshed],
    shapes: &[&[DVec3]],
    stopped: &dyn Fn() -> bool,
) -> Option<Vec<ErrorEstimate>> {
    if materials.len() != meshed.len() {
        return None;
    }
    let of = |i: usize| {
        let bodies = by_body(shapes[i], meshed)?;
        let each = materials.iter().zip(meshed).zip(&bodies);
        each.map(|((m, on), u)| error_with(*m, &on.mesh, u, stopped, FreeStrain::Even(0.0)))
            .collect::<Option<Vec<ErrorEstimate>>>()
    };
    let all: Option<Vec<Vec<ErrorEstimate>>> =
        spread(shapes.len(), JUDGED).into_iter().map(of).collect();
    together(all?, true)
}

/// A state of a nonlinear case.
#[derive(Clone, Copy, Debug)]
pub struct State<'a> {
    /// How many times the loads act.
    pub times: f64,
    /// At the nodes of all bodies, mm.
    pub displacement: &'a [DVec3],
}

/// The error of the bodies in `states` together, under `loads` times the
/// factor of each. It is the error of the strain, measured with the stiffness
/// of the material before it yields: where metal flows the stress hardly
/// changes any more, but the strain does. `large`: a body that turns is not
/// strained by that.
pub fn state_errors(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    states: &[State],
    large: bool,
    stopped: &dyn Fn() -> bool,
) -> Result<Option<Vec<ErrorEstimate>>, AnalysisError> {
    if structure.bodies.len() != meshed.len() {
        return Err(AnalysisError::BadInput("not every body has its mesh"));
    }
    let mut free = Vec::with_capacity(meshed.len());
    for (b, on) in meshed.iter().enumerate() {
        let even = free_strain(&of_body(structure, b, loads)?);
        let uneven = uneven_strain(loads, b);
        if !uneven.is_empty() && uneven.len() != on.nodes() {
            return Err(AnalysisError::BadInput("the temperatures"));
        }
        free.push((even, uneven));
    }
    let of = |state: &State| {
        let bodies = by_body(state.displacement, meshed)?;
        let each = structure.bodies.iter().zip(meshed).zip(&bodies).zip(&free);
        each.map(|(((body, on), u), (even, uneven))| {
            let material = Material {
                poisson: body.material.poisson.min(LARGEST_POISSON),
                ..body.material
            };
            error_by(material, &on.mesh, u, stopped, |s| {
                let there = match uneven.is_empty() {
                    true => 0.0,
                    false => {
                        let at = s.nodes.iter().zip(s.shape);
                        at.map(|(n, w)| w * uneven[*n as usize]).sum::<f64>()
                    }
                };
                strain(s.gradient, state.times * (even + there), large)
            })
        })
        .collect::<Option<Vec<ErrorEstimate>>>()
    };
    let all: Option<Vec<Vec<ErrorEstimate>>> = states.iter().map(of).collect();
    Ok(all.and_then(|all| together(all, false)))
}

/// The strain of the motion with the gradient `g` (component by direction)
/// that takes `free` without stress, `11 22 33 23 13 12`, the last three the
/// change of an angle.
fn strain(g: &[[f64; 3]], free: f64, large: bool) -> [f64; 6] {
    let of = |i: usize, j: usize| {
        let turned: f64 = match large {
            true => g.iter().map(|row| row[i] * row[j]).sum(),
            false => 0.0,
        };
        g[i][j] + g[j][i] + turned
    };
    [
        0.5 * of(0, 0) - free,
        0.5 * of(1, 1) - free,
        0.5 * of(2, 2) - free,
        of(1, 2),
        of(0, 2),
        of(0, 1),
    ]
}

#[cfg(test)]
mod tests {
    use super::strain;

    #[test]
    fn a_turned_body_is_strained_only_without_large_motions() {
        // A quarter turn about Z: the gradient is R - 1.
        let turn = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 0.0, 0.0]];
        let large = strain(&turn, 0.0, true);
        assert!(large.iter().all(|e| e.abs() < 1e-15), "{large:?}");
        assert_eq!(strain(&turn, 0.0, false)[..3], [-1.0, -1.0, 0.0]);
    }

    #[test]
    fn a_free_expansion_is_no_strain() {
        let e = 1e-3;
        let grown = [[e, 0.0, 0.0], [0.0, e, 0.0], [0.0, 0.0, e]];
        assert!(strain(&grown, e, false).iter().all(|e| e.abs() < 1e-18));
        // Stretched by 2 along X: half of 2² - 1.
        let long = [[1.0, 0.0, 0.0], [0.0; 3], [0.0; 3]];
        assert_eq!(strain(&long, 0.0, true)[0], 1.5);
    }
}
