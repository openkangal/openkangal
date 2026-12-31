// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric currents on the meshes of solids, alone and with their heat
//! (docs/design/heat.md, "Electric currents").

use super::compute::{faces, heat_error, model_of, options, steady_result, steps_result};
use super::input::HeatStructure;
use super::result::{HeatResult, HeatSteps};
use crate::compute::start;
use crate::structure::BodyFace;
use crate::{AnalysisError, Meshed, Stage, Watch};
use kangal_heat::electric::{self, Circuit, Drive, ElectricContact, ElectricState, Terminal};
use kangal_heat::{Curve, StepSummary, TimeSpan};

/// The electric side of the bodies of a [`HeatStructure`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ElectricBodies {
    /// Of each body, S/mm over its temperature in K; `None`: an insulator.
    pub conductivity: Vec<Option<Curve>>,
    pub terminals: Vec<ElectricTerminal>,
    pub joints: Vec<ElectricJoint>,
    /// Of each body, V/K over its temperature in K; empty: nothing anywhere.
    pub seebeck: Vec<Option<Curve>>,
}

/// Faces at which current enters or leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct ElectricTerminal {
    pub name: String,
    pub faces: Vec<BodyFace>,
    pub drive: Drive,
}

/// Faces that pass current to each other.
#[derive(Clone, Debug, PartialEq)]
pub struct ElectricJoint {
    pub name: String,
    pub first: Vec<BodyFace>,
    pub second: Vec<BodyFace>,
    /// S/mm²; `None`: no resistance.
    pub conductance: Option<f64>,
    /// mm; `None`: in proportion to the elements.
    pub reach: Option<f64>,
}

/// A steady state with its currents.
#[derive(Clone, Debug)]
pub struct Heated {
    pub heat: HeatResult,
    pub electric: ElectricState,
}

/// Temperatures over time with the currents at the end.
#[derive(Clone, Debug)]
pub struct HeatedSteps {
    pub heat: HeatSteps,
    pub electric: ElectricState,
}

fn circuit(of: &ElectricBodies) -> Circuit {
    let terminal = |t: &ElectricTerminal| Terminal {
        name: t.name.clone(),
        faces: faces(&t.faces),
        drive: t.drive.clone(),
    };
    let contact = |j: &ElectricJoint| ElectricContact {
        name: j.name.clone(),
        first: faces(&j.first),
        second: faces(&j.second),
        conductance: j.conductance,
        reach: j.reach,
    };
    Circuit {
        conductivity: of.conductivity.clone(),
        seebeck: of.seebeck.clone(),
        terminals: of.terminals.iter().map(terminal).collect(),
        contacts: of.joints.iter().map(contact).collect(),
    }
}

/// The currents alone, all bodies at the temperature `warm` (K).
pub fn compute_currents_on(
    structure: &HeatStructure,
    electric: &ElectricBodies,
    meshed: &[&Meshed],
    warm: f64,
    watch: &mut Watch,
) -> Result<ElectricState, AnalysisError> {
    let model = model_of(structure, meshed)?;
    start(watch, Stage::Solve)?;
    let even = |m: &&Meshed| vec![warm; m.mesh.nodes.len()];
    let warm: Vec<Vec<f64>> = meshed.iter().map(even).collect();
    let with = options(&watch.stopped);
    electric::solve(&model.bodies, &circuit(electric), &warm, &with).map_err(heat_error)
}

/// The steady temperatures while the currents run, each following the other.
pub fn compute_heated_on(
    structure: &HeatStructure,
    electric: &ElectricBodies,
    meshed: &[&Meshed],
    watch: &mut Watch,
) -> Result<Heated, AnalysisError> {
    let model = model_of(structure, meshed)?;
    start(watch, Stage::Solve)?;
    let with = options(&watch.stopped);
    let state = electric::steady(&model, &circuit(electric), &with).map_err(heat_error)?;
    start(watch, Stage::Stress)?;
    Ok(Heated {
        heat: steady_result(meshed, state.heat),
        electric: state.electric,
    })
}

/// The same over time, as [`super::compute_heat_steps_on`].
pub fn compute_heated_steps_on(
    structure: &HeatStructure,
    electric: &ElectricBodies,
    meshed: &[&Meshed],
    span: &TimeSpan,
    watch: &mut Watch,
    step: &mut dyn FnMut(&StepSummary) -> bool,
) -> Result<HeatedSteps, AnalysisError> {
    let model = model_of(structure, meshed)?;
    start(watch, Stage::Solve)?;
    let with = options(&watch.stopped);
    let found =
        electric::over_time(&model, &circuit(electric), span, &with, step).map_err(heat_error)?;
    Ok(HeatedSteps {
        heat: steps_result(meshed, found.heat)?,
        electric: found.electric,
    })
}
