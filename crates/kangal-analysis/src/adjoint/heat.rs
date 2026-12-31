// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a temperature of a steady heat case changes, and what a static case
//! needs of one (docs/design/adjoint.md, "Heat" and "Heat into static").

use super::{add_all, node_at, of_the_mean, on_faces, refuse};
use crate::compute::start;
use crate::heat::{heat_error, model_of, options, FaceAction, HeatStructure, ZERO_CELSIUS};
use crate::structure::warmed::Warmed;
use crate::{AnalysisError, Meshed, Stage, Watch};
use glam::DVec3;
use kangal_field::{Mesh, Sensitivity};
use kangal_heat::adjoint::{by_place, hottest, mean, not_followed};
use kangal_heat::HeatModel;

/// The result that is followed, °C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Warmth {
    /// The highest temperature, wherever it is.
    Highest,
    /// The mean over the volume.
    Mean,
    /// That of the point of the mesh nearest to this place, or of the hottest
    /// one.
    At(Option<DVec3>),
}

/// The steady heat case that makes a static case warm.
#[derive(Clone, Copy)]
pub struct HeatedBy<'a> {
    pub structure: &'a HeatStructure<'a>,
    /// The strain the body wants to take at a temperature in K.
    pub strain: &'a dyn Fn(f64) -> Result<f64, String>,
}

/// K to either side for the slope of the strain.
const STEP: f64 = 0.05;

/// A steady state on the mesh of one body.
struct Settled<'a> {
    model: HeatModel<'a>,
    /// K, at the nodes.
    temperature: Vec<f64>,
}

impl<'a> Settled<'a> {
    fn of(
        structure: &HeatStructure,
        meshed: &'a Meshed,
        watch: &Watch,
    ) -> Result<Settled<'a>, AnalysisError> {
        let model = model_of(structure, &[meshed])?;
        if let Some(what) = not_followed(&model) {
            return Err(AnalysisError::Condition(format!(
                "{what} changes with the shape too: that is not computed yet"
            )));
        }
        let state = kangal_heat::steady(&model, &options(&watch.stopped)).map_err(heat_error)?;
        Ok(Settled {
            model,
            temperature: state.temperature.into_iter().flatten().collect(),
        })
    }

    fn by_place(
        &self,
        by_temperature: &[f64],
        stopped: fn() -> bool,
    ) -> Result<Vec<[f64; 3]>, AnalysisError> {
        let options = options(&stopped);
        by_place(&self.model, &self.temperature, by_temperature, &options).map_err(heat_error)
    }

    /// Is the temperature given at node `n`?
    fn is_given(&self, mesh: &Mesh, n: usize) -> bool {
        let given = |action: &FaceAction| matches!(action, FaceAction::Temperature(_));
        let conditions = self.model.conditions.iter().filter(|c| given(&c.action));
        let mut sets = conditions.flat_map(|c| &c.faces);
        sets.any(|f| {
            let nodes = mesh.node_sets.get(&f.set);
            nodes.is_some_and(|nodes| nodes.contains(&(n as u32)))
        })
    }
}

/// The temperatures of a static case with the strain they cause.
pub(super) struct Warm<'a> {
    settled: Settled<'a>,
    pub(super) strain: Warmed,
    /// Its slope at each node, 1/K.
    slope: Vec<f64>,
}

impl<'a> Warm<'a> {
    pub(super) fn of(
        by: HeatedBy,
        meshed: &'a Meshed,
        watch: &Watch,
    ) -> Result<Warm<'a>, AnalysisError> {
        let settled = Settled::of(by.structure, meshed, watch)?;
        let mut strain = Vec::with_capacity(settled.temperature.len());
        let mut slope = Vec::with_capacity(settled.temperature.len());
        for &t in &settled.temperature {
            let here = (by.strain)(t).map_err(AnalysisError::Condition)?;
            // The values of a material can end here.
            slope.push(match ((by.strain)(t - STEP), (by.strain)(t + STEP)) {
                (Ok(a), Ok(b)) => (b - a) / (2.0 * STEP),
                (Err(_), Ok(b)) => (b - here) / STEP,
                (Ok(a), Err(_)) => (here - a) / STEP,
                (Err(why), Err(_)) => return Err(AnalysisError::Condition(why)),
            });
            strain.push(here);
        }
        Ok(Warm {
            settled,
            strain: Warmed { strain },
            slope,
        })
    }

    /// What a result that changes `by_strain` at the nodes changes with their
    /// place through the temperatures.
    pub(super) fn by_place(
        &self,
        by_strain: &[f64],
        stopped: fn() -> bool,
    ) -> Result<Vec<[f64; 3]>, AnalysisError> {
        let both = by_strain.iter().zip(&self.slope);
        let by_temperature: Vec<f64> = both.map(|(v, slope)| v * slope).collect();
        self.settled.by_place(&by_temperature, stopped)
    }
}

/// Follows a temperature of the steady state of the one body of `structure`.
pub fn follow_heat(
    meshed: &Meshed,
    structure: &HeatStructure,
    what: Warmth,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    let mesh: &Mesh = &meshed.mesh;
    start(watch, Stage::Solve)?;
    let settled = Settled::of(structure, meshed, watch)?;
    let t = &settled.temperature;
    let asked = match what {
        Warmth::Highest | Warmth::Mean => None,
        Warmth::At(place) => place,
    };
    let n = node_at(mesh, asked, |n| t[n])?;
    if what != Warmth::Mean && settled.is_given(mesh, n) {
        return Err(refuse(
            "the temperature looked at is on a face where the study gives it, so no shape \
             changes it",
        ));
    }
    start(watch, Stage::Stress)?;
    let at = mesh.nodes[n];
    let place = format!(
        "The temperature is that of the point of the mesh at ({:.2}, {:.2}, {:.2}) mm.",
        at[0], at[1], at[2]
    );
    let mut value = t[n];
    let (by_temperature, own, remark) = match what {
        Warmth::Mean => {
            let m = mean(&settled.model.bodies[0], t).map_err(heat_error)?;
            value = m.mean;
            let remark = "The temperature is the mean over the volume of the part.".into();
            (m.by_temperature, m.by_place, remark)
        }
        Warmth::Highest => {
            let h = hottest(&settled.model.bodies[0], t).map_err(heat_error)?;
            let remark = of_the_mean("rise from the lowest to the highest temperature", h.part);
            (h.by_temperature, h.by_place, remark)
        }
        Warmth::At(_) => {
            let mut one = vec![0.0; t.len()];
            one[n] = 1.0;
            (one, Vec::new(), place)
        }
    };
    let still = match what {
        Warmth::Highest | Warmth::Mean => Vec::new(),
        Warmth::At(_) => vec![n as u32],
    };
    let mut change = settled.by_place(&by_temperature, watch.stopped)?;
    add_all(&mut change, &own);
    Ok(Sensitivity {
        value: value - ZERO_CELSIUS,
        unit: "°C",
        remarks: vec![remark],
        ..on_faces(mesh, change, Vec::new(), &still, watch.stopped)?
    })
}
