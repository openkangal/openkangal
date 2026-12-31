// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat problems: the calls of `kangal_analysis::heat`, as `engine.rs` has
//! those of a static case (docs/design/verification.md). Temperatures here
//! are in °C, heat is in mW.

use crate::assembly::on;
use crate::engine::unwatched;
use crate::geometry::Part;
use crate::{Run, VerifyError};
use glam::DVec3;
use kangal_analysis::heat::{
    compute_heat_on, compute_heat_steps_on, Amount, Ends, FaceAction, HeatCondition, HeatContact,
    HeatMaterial, HeatPart, HeatResult, HeatSteps, HeatStructure, Keep, Pass, Start, StepSize,
    TimeSpan, ZERO_CELSIUS,
};
use kangal_analysis::{MeshSpec, Meshed};
use kangal_kernel::brep::FaceId;

/// Bodies with their meshes and what acts on them.
#[derive(Default)]
pub struct HeatCase<'a> {
    pub(crate) structure: HeatStructure<'a>,
    meshes: Vec<Meshed>,
}

/// °C as the temperature of a face or of what is around it.
pub fn celsius(t: f64) -> Amount {
    Amount::Constant(t + ZERO_CELSIUS)
}

/// A gas or liquid, `film` in mW/(mm²·K).
pub fn fluid(film: f64, around: f64) -> FaceAction {
    FaceAction::Convection {
        film: film.into(),
        around: celsius(around),
    }
}

impl<'a> HeatCase<'a> {
    /// Meshes a body and gives its number.
    pub fn body(
        &mut self,
        part: &'a Part,
        material: HeatMaterial,
        size: f64,
    ) -> Result<usize, VerifyError> {
        let spec = MeshSpec::of_size(size);
        let mesh = unwatched(|w| kangal_analysis::mesh(&part.solid, &spec, w))?;
        self.meshes.push(mesh);
        self.structure.bodies.push(HeatPart {
            name: format!("Body {}", self.meshes.len()),
            solid: &part.solid,
            material,
        });
        Ok(self.meshes.len() - 1)
    }

    pub fn act(&mut self, body: usize, faces: &[FaceId], action: FaceAction) {
        self.structure.conditions.push(HeatCondition {
            name: format!("Condition {}", self.structure.conditions.len() + 1),
            faces: faces.iter().map(|f| on(body, *f)).collect(),
            action,
        });
    }

    /// Joins a face of body 0 with one of body 1.
    pub fn join(&mut self, faces: [FaceId; 2], pass: Pass) {
        self.structure.contacts.push(HeatContact {
            name: "Contact".into(),
            first: vec![on(0, faces[0])],
            second: vec![on(1, faces[1])],
            pass,
            reach: None,
        });
    }

    pub(crate) fn meshed(&self) -> Vec<&Meshed> {
        self.meshes.iter().collect()
    }

    pub fn steady(&self) -> Result<HeatResult, VerifyError> {
        Ok(unwatched(|w| {
            compute_heat_on(&self.structure, &self.meshed(), w)
        })?)
    }

    /// From an even temperature to `end` s, keeping only the end.
    pub fn until(&self, end: f64, start: f64) -> Result<HeatSteps, VerifyError> {
        let span = TimeSpan {
            end,
            start: Start::Even(start + ZERO_CELSIUS),
            size: StepSize::default(),
            keep: Keep::At(vec![end]),
            ends: Ends::default(),
        };
        Ok(unwatched(|w| {
            compute_heat_steps_on(&self.structure, &self.meshed(), &span, w, &mut |_| true)
        })?)
    }
}

/// The mean temperature (°C) of the nodes for which `at` holds.
pub fn mean_at(
    nodes: &[DVec3],
    kelvins: &[f64],
    place: &'static str,
    at: impl Fn(DVec3) -> bool,
) -> Result<f64, VerifyError> {
    let there = nodes.iter().zip(kelvins).filter(|(p, _)| at(**p));
    let (sum, count) = there.fold((0.0, 0usize), |(s, n), (_, t)| (s + t, n + 1));
    if count == 0 {
        return Err(VerifyError::NothingToMeasure(place));
    }
    Ok(sum / count as f64 - ZERO_CELSIUS)
}

pub fn run_of(elements: usize, nodes: &[DVec3], values: Vec<f64>) -> Run {
    Run {
        elements,
        nodes: nodes.len(),
        values,
    }
}
