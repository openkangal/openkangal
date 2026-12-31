// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a natural frequency changes (docs/design/adjoint.md, "Frequency").

use super::{on_faces, refuse};
use crate::compute::{condition_error, solve_error, solve_options, start, unloaded};
use crate::frequency::{check, FrequencyCase, MAX_MODES, TONNE_PER_MM3};
use crate::supports::hold;
use crate::{AnalysisError, Meshed, Stage, Watch};
use kangal_fe::Vibration;
use kangal_field::{Mesh, Sensitivity};

/// Frequencies this close, as a part of them, are followed as one: the mesh
/// alone makes such a difference.
const SAME: f64 = 0.01;
/// So many more are looked for, to see whether one is as low.
const BESIDE: usize = 3;

/// The modes around number `n` (from 0) with nearly its frequency.
fn alike(modes: &[Vibration], n: usize) -> std::ops::Range<usize> {
    let near = |a: usize, b: usize| {
        let [a, b] = [a, b].map(|i| modes[i].omega2.max(0.0).sqrt());
        b - a <= SAME * b
    };
    let (mut first, mut end) = (n, n + 1);
    while first > 0 && near(first - 1, first) {
        first -= 1;
    }
    while end < modes.len() && near(end - 1, end) {
        end += 1;
    }
    first..end
}

/// Follows the frequency of mode `number` (from 1) of `case`, Hz. How many
/// modes the case asks for does not matter.
pub fn follow_frequency(
    meshed: &Meshed,
    case: &FrequencyCase,
    number: usize,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    check(case)?;
    if !(1..=MAX_MODES).contains(&number) {
        return Err(AnalysisError::BadInput("the number of the mode"));
    }
    start(watch, Stage::Solve)?;
    let mesh: &Mesh = &meshed.mesh;
    let mut problem = unloaded(case.material);
    hold(case.solid, &case.restraints, mesh, &mut problem).map_err(solve_error)?;
    let density = case.density * TONNE_PER_MM3;
    let stopped = watch.stopped;
    let options = solve_options(&stopped);
    let found = kangal_fe::modes(mesh, &problem, density, number + BESIDE, &options);
    let found = found.map_err(solve_error)?;
    if found.free > 0 && !case.restraints.is_empty() {
        return Err(AnalysisError::FreeToMove(found.free));
    }
    let modes = found.modes;
    if modes.len() < number {
        return Err(refuse("the mesh has not so many modes"));
    }
    start(watch, Stage::Stress)?;
    let same = alike(&modes, number - 1);
    let elastic = problem.material.d_matrix();
    let own = &modes[same.clone()];
    let (value, change) =
        kangal_fe::adjoint::frequency(mesh, &elastic, density, own, options.stopped)
            .map_err(condition_error)?;
    let remark = match same.len() {
        1 => format!(
            "Mode {number} was followed. After a large change of the shape another mode can have \
             its number."
        ),
        _ => format!(
            "The modes {} to {} have nearly one frequency, so any mixture of them is a mode and \
             none has a change of its own: their mean was followed. A change that is not alike in \
             all directions takes them apart.",
            same.start + 1,
            same.end
        ),
    };
    let held = (case.restraints.iter())
        .flat_map(|r| r.faces.iter().map(|f| *f as u32))
        .collect();
    Ok(Sensitivity {
        value,
        unit: "Hz",
        remarks: vec![remark],
        ..on_faces(mesh, change, held, &[], stopped)?
    })
}
