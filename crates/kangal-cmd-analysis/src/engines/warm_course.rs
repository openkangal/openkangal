// SPDX-License-Identifier: AGPL-3.0-or-later
//! All the temperatures of a study of heat, moment by moment, for a study that
//! follows a run (docs/design/running-gap.md).

use super::temperatures::{at_time, between, free_strain};
use super::{Fed, Job};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::material::Material;
use kangal_analysis::structure::Load;
use kangal_analysis::{heat, AnalysisError, Meshed, Watch};
use std::borrow::Cow;
use std::sync::Arc;

/// The bodies of an analysis while they warm up and cool down.
pub(crate) struct WarmCourse<'j, 'a> {
    fed: &'j Fed<'a>,
    /// The meshes of the study of heat.
    from: Vec<Arc<Meshed>>,
    materials: Vec<Cow<'a, Material>>,
}

/// One moment of it.
pub(crate) struct Warm {
    pub load: Load,
    /// The mean of each body, K.
    pub mean: Vec<f64>,
}

impl<'j, 'a> WarmCourse<'j, 'a> {
    /// `None` when no temperatures go into the study.
    pub(crate) fn of(
        job: &'j Job<'a>,
        meshes: &mut BodyMeshes,
        watch: &mut Watch,
    ) -> Result<Option<WarmCourse<'j, 'a>>, AnalysisError> {
        let Some(fed) = job.temperatures() else {
            return Ok(None);
        };
        Ok(Some(WarmCourse {
            fed,
            from: job.heated_meshes(meshes, watch)?,
            materials: job.materials(),
        }))
    }

    /// When it ends, s; 0 for temperatures that stay.
    pub(crate) fn end(&self) -> f64 {
        self.fed.fields.steps.last().map_or(0.0, |s| s.at)
    }

    /// At `time` on the meshes `on`, the bodies being free of stress at `free` K.
    pub(crate) fn at(&self, time: f64, on: &[&Meshed], free: f64) -> Result<Warm, AnalysisError> {
        const NONE: AnalysisError = AnalysisError::BadInput("the temperatures of the other case");
        let kelvin = at_time(self.fed.fields.moments(), time).ok_or(NONE)?;
        let from: Vec<&Meshed> = self.from.iter().map(|m| &**m).collect();
        let strain = |body: usize, kelvin: f64| {
            free_strain(&self.materials, body, kelvin, free - ZERO_CELSIUS)
        };
        let strain = heat::warming(&from, &kelvin, on, &strain, between(self.fed))?;
        let mut rest = kelvin.as_slice();
        let mean = from.iter().map(|m| {
            let (own, others) = rest.split_at(m.nodes().min(rest.len()));
            rest = others;
            own.iter().sum::<f64>() / own.len().max(1) as f64
        });
        Ok(Warm {
            mean: mean.collect(),
            load: Load::Warmed {
                strain: Arc::new(strain),
            },
        })
    }
}
