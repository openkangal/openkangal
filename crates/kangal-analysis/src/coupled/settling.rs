// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ground that settles as the water leaves its pores.

use super::{coupled_error, vectors, von_mises, CoupledBody, CoupledSkin, Joined, WetGround};
use crate::structure::BodyFace;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_coupled::settling::{settling, SettlingModel};
use kangal_coupled::Six;

#[derive(Clone, Debug)]
pub struct SettlingCase<'a> {
    pub bodies: Vec<CoupledBody<'a>>,
    pub ground: Vec<WetGround>,
    /// Faces the water leaves through.
    pub drained: Vec<BodyFace>,
    /// s.
    pub end: f64,
    pub steps: usize,
}

#[derive(Clone, Debug, Default)]
pub struct SettlingMoment {
    /// s.
    pub time: f64,
    /// mm and MPa at the nodes of the skin.
    pub moved: Vec<DVec3>,
    pub pressure: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct SettlingResult {
    pub skin: CoupledSkin,
    pub moments: Vec<SettlingMoment>,
    /// s, the largest way of a node (mm) and the largest pressure of the water (MPa)
    /// at every step.
    pub course: Vec<[f64; 3]>,
    /// What the ground itself carries at the end, MPa at the nodes of the skin.
    pub carried: Vec<Six>,
    pub von_mises: Vec<f64>,
    /// s; a shorter first step lets the pressure swing beside the drained faces.
    pub least_step: f64,
    pub elements: usize,
    pub notes: Vec<String>,
}

pub fn compute_settling(
    case: &SettlingCase,
    watch: &mut Watch,
) -> Result<SettlingResult, AnalysisError> {
    let joined = Joined::of(&case.bodies, watch)?;
    let model = SettlingModel {
        mesh: joined.mesh.clone(),
        ground: case.ground.clone(),
        stands: joined.stands(&case.bodies)?,
        loads: joined.loads(&case.bodies)?,
        drained: joined.sides(&case.drained)?,
    };
    let found = settling(&model, case.end, case.steps, &watch.stopped).map_err(coupled_error)?;
    let skin = joined.skin();
    let course = found.steps.iter().map(|s| {
        let ways = s.moved.iter().map(|u| DVec3::from(*u).length());
        let most = s
            .pressure
            .iter()
            .copied()
            .fold(f64::MIN, kangal_field::larger);
        [s.time, ways.fold(0.0, kangal_field::larger), most]
    });
    let moments = found.steps.iter().map(|s| SettlingMoment {
        time: s.time,
        moved: skin.pick(&vectors(&s.moved)),
        pressure: skin.pick(&s.pressure),
    });
    let (course, moments) = (course.collect(), moments.collect());
    let mut notes = joined.notes.clone();
    // Two layers sank 2.79 mm for 3.33, held at corners between them; the cause is
    // not found (docs/KNOWN-FAULTS.md).
    if case.bodies.len() > 1 {
        notes.push(
            "Warning: ground of several joined bodies can sink too little, by a sixth in our \
             trial of two layers, and the water leaves too fast: do not rely on these numbers"
                .into(),
        );
    }
    let carried = joined.means(&skin, |t, k| found.carried[t][k]);
    Ok(SettlingResult {
        course,
        moments,
        von_mises: von_mises(&carried),
        carried,
        least_step: found.least_step,
        elements: joined.mesh.tets.len(),
        notes,
        skin,
    })
}
