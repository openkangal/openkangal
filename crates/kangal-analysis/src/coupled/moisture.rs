// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moisture that wanders into bodies, makes them swell and strains them.

use super::{coupled_error, vectors, von_mises, CoupledBody, CoupledSkin, Joined};
use crate::structure::BodyFace;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_coupled::moisture::{coarse, moisture, swollen, MoistureModel, Soaks};
use kangal_coupled::strained::{strained, StrainedModel};
use kangal_coupled::{isotropic, Six};

#[derive(Clone, Debug)]
pub struct MoistureCase<'a> {
    pub bodies: Vec<CoupledBody<'a>>,
    pub soaks: Vec<Soaks>,
    /// MPa and Poisson's ratio, of each body.
    pub elastic: Vec<[f64; 2]>,
    /// How full everything is at the start, 0 to 1.
    pub start: f64,
    /// Faces kept so full.
    pub wet: Vec<(Vec<BodyFace>, f64)>,
    /// s.
    pub end: f64,
    pub steps: usize,
    /// How many of the steps get their stresses and are shown.
    pub shown: usize,
}

#[derive(Clone, Debug, Default)]
pub struct MoistureMoment {
    /// s.
    pub time: f64,
    /// At the nodes of the skin: the share of the body, mm and MPa.
    pub share: Vec<f64>,
    pub moved: Vec<DVec3>,
    pub stress: Vec<Six>,
    pub von_mises: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct MoistureResult {
    pub skin: CoupledSkin,
    pub moments: Vec<MoistureMoment>,
    /// s, and the mean share in each body, at every step.
    pub taken: Vec<(f64, Vec<f64>)>,
    pub elements: usize,
    pub notes: Vec<String>,
}

/// What is said of a body whose elements are too large for the layer that has
/// changed.
fn too_coarse(name: &str, part: f64) -> String {
    format!(
        "{name}: the elements are too large for how deep the moisture has changed: {:.0} % of \
         the change stands at the wet faces alone, so in truth it is less, and the stresses are \
         rough. Make the elements smaller at these faces.",
        100.0 * part
    )
}

pub fn compute_moisture(
    case: &MoistureCase,
    watch: &mut Watch,
) -> Result<MoistureResult, AnalysisError> {
    let joined = Joined::of(&case.bodies, watch)?;
    let wet = case.wet.iter().map(|(on, f)| Ok((joined.sides(on)?, *f)));
    let model = MoistureModel {
        mesh: joined.mesh.clone(),
        bodies: case.soaks.clone(),
        start: case.start,
        wet: wet.collect::<Result<_, AnalysisError>>()?,
    };
    let all = moisture(&model, case.end, case.steps, &watch.stopped).map_err(coupled_error)?;
    let told = coarse(&model, &all).into_iter().zip(&case.bodies);
    let told = told.filter_map(|(part, body)| Some(too_coarse(&body.name, part?)));
    let volumes = joined.volumes();
    let taken = all.iter().map(|s| {
        let means = s.taken.iter().zip(&volumes).map(|(m, v)| m / v);
        (s.time, means.collect())
    });
    let skin = joined.skin();
    let mut out = MoistureResult {
        taken: taken.collect(),
        elements: joined.mesh.tets.len(),
        notes: joined.notes.iter().cloned().chain(told).collect(),
        ..MoistureResult::default()
    };
    let stiffness = case.elastic.iter().map(|[e, nu]| isotropic(*e, *nu));
    let mut strains = StrainedModel {
        mesh: joined.mesh.clone(),
        stiffness: stiffness.collect(),
        free: Vec::new(),
        stands: joined.stands(&case.bodies)?,
        loads: joined.loads(&case.bodies)?,
    };
    let shown = case.shown.clamp(1, case.steps);
    for k in 1..=shown {
        let state = &all[k * case.steps / shown];
        strains.free = swollen(&model, &state.full);
        let own = strained(&strains, &watch.stopped).map_err(coupled_error)?;
        let stress = joined.means(&skin, |t, k| own.stress[t][k]);
        out.moments.push(MoistureMoment {
            time: state.time,
            share: (skin.pick(&state.full).iter().zip(&skin.of))
                .map(|(f, (_, body))| f * case.soaks[*body].most)
                .collect(),
            moved: skin.pick(&vectors(&own.moved)),
            von_mises: von_mises(&stress),
            stress,
        });
    }
    out.skin = skin;
    Ok(out)
}
