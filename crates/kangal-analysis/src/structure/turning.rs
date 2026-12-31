// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural frequencies of a structure that turns, under the pull of its
//! turning and other loads (docs/design/loaded-states.md, "Under load and
//! while turning"). One call per speed makes a Campbell diagram.

use super::check::{check, check_loads, density, refuse};
use super::linear::{can_open, loaded_error, options, settled, Linear, Shape};
use super::masses::refuse_any;
use super::modes::prestress;
use super::{compute_structure_on, Load, Structure, StructureResult};
use crate::compute::{start, vectors};
use crate::frequency::TONNE_PER_MM3;
use crate::{AnalysisError, Meshed, Stage, Watch, MAX_MODES};
use glam::DVec3;
use kangal_fe::conditions::Axis;
use kangal_fe::loaded::{loaded_modes, LoadedModes, LoadedRequest, Turning};
use std::f64::consts::TAU;

/// A structure that turns about a line.
#[derive(Clone, Debug, PartialEq)]
pub struct TurningCase {
    pub point: DVec3,
    pub direction: DVec3,
    /// rad/s.
    pub speed: f64,
    /// Beside the pull of the turning, which is always there.
    pub loads: Vec<Load>,
    /// How many modes, the lowest ones.
    pub modes: usize,
}

/// A mode seen from the turning structure.
#[derive(Clone, Debug)]
pub struct TurningMode {
    /// Hz.
    pub frequency: f64,
    /// Hz, seen from outside, for a mode that bends the axis (a shaft); below
    /// zero: against the turning.
    pub shaft_frequency: f64,
    /// 1: all points run around the axis with the turning, -1 against it.
    pub sense: f64,
    /// The displacement of each node at the start and a quarter of a turn
    /// earlier; the longest of both 1.
    pub shape: [Vec<DVec3>; 2],
}

#[derive(Clone, Debug)]
pub struct TurningResult {
    pub shape: Shape,
    /// kg.
    pub mass: f64,
    /// By rising frequency.
    pub modes: Vec<TurningMode>,
    /// The largest von Mises stress of the state, MPa.
    pub stress: f64,
    /// The largest remainder of the equations of the modes.
    pub remainder: f64,
    pub notes: Vec<String>,
}

/// The modes of `case` on the meshes of [`super::mesh_structure`].
pub fn compute_turning_modes_on(
    structure: &Structure,
    meshed: &[&Meshed],
    case: &TurningCase,
    watch: &mut Watch,
) -> Result<TurningResult, AnalysisError> {
    check(structure)?;
    if !(1..=MAX_MODES).contains(&case.modes) {
        return Err(AnalysisError::BadInput("the number of modes"));
    }
    let mut loads = case.loads.clone();
    loads.push(Load::Spin {
        point: case.point,
        direction: case.direction,
        speed: case.speed,
        spin_up: 0.0,
    });
    check_loads(structure, &loads)?;
    refuse_any(structure, "a vibration seen from the turning structure")?;
    let mut notes = Vec::new();
    let state = compute_structure_on(structure, meshed, &loads, watch)?;
    let held = if can_open(structure) {
        settled(structure, Some(&state), &mut notes)
    } else {
        structure.clone()
    };
    start(watch, Stage::Solve)?;
    let found = modes(&held, meshed, case, &loads, &state, watch)?;
    let whirls = match &found.coriolis {
        Some(c) => c.whirls().map_err(|e| loaded_error(e, UNSTABLE))?,
        None => Vec::new(),
    };
    let modes = whirls.iter().take(case.modes).map(|w| {
        let sum = |weights: &[f64]| {
            let mut out = vec![0.0; 3 * state.field.nodes.len()];
            for (mode, w) in found.modes.iter().zip(weights) {
                out.iter_mut()
                    .zip(&mode.shape)
                    .for_each(|(o, s)| *o += w * s);
            }
            vectors(&out)
        };
        let mut shape = [sum(&w.re), sum(&w.im)];
        let lengths = shape.iter().flatten().map(|d| d.length());
        let largest = lengths.fold(0.0, f64::max);
        shape.iter_mut().flatten().for_each(|d| *d /= largest);
        TurningMode {
            frequency: w.omega / TAU,
            shaft_frequency: w.of_shaft_from_outside(case.speed) / TAU,
            sense: w.sense,
            shape,
        }
    });
    Ok(TurningResult {
        shape: Shape::of(meshed),
        mass: 1000.0 * found.mass,
        modes: modes.collect(),
        stress: state.field.max_von_mises.value,
        remainder: kangal_field::largest(found.modes.iter().map(|m| m.remainder)),
        notes,
    })
}

pub(super) const UNSTABLE: &str =
    "at this speed, seen from the turning structure, it has no stable shape: it \
     turns faster than its first bending frequency; use a rotor study, which looks from outside";

fn modes(
    held: &Structure,
    meshed: &[&Meshed],
    case: &TurningCase,
    loads: &[Load],
    state: &StructureResult,
    watch: &Watch,
) -> Result<LoadedModes, AnalysisError> {
    let densities: Vec<f64> = (held.bodies.iter())
        .map(|b| density(b, "its frequencies").map(|d| d * TONNE_PER_MM3))
        .collect::<Result<_, _>>()?;
    let axis =
        Axis::new(case.point.into(), case.direction.into()).map_err(|e| refuse(e.to_string()))?;
    let stress = prestress(held, (loads, state))?;
    let linear = Linear::new(held, meshed)?;
    let request = LoadedRequest {
        densities: &densities,
        // The Coriolis forces mix the modes: twice as many as looked at.
        count: 2 * case.modes + 2,
        stress: Some(&stress),
        turning: Some(Turning {
            axis,
            speed: case.speed,
        }),
    };
    loaded_modes(linear.subject(), &request, &options(&watch.stopped))
        .map_err(|e| loaded_error(e, UNSTABLE))
}
