// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls of a Thin Part study before it is computed: the same mesh the run
//! makes, for Make Mesh and Mesh Quality.

use super::bodies::asked_of;
use super::walls::walls;
use crate::analysis::THIN;
use crate::doc::FeatureId;
use crate::engines::Job;
use crate::forms::sought::settings;
use kangal_analysis::thin::ThinMesh;
use kangal_analysis::{AnalysisError, Watch};

/// The walls of a body.
pub(crate) struct SeenWalls {
    pub(crate) name: String,
    pub(crate) body: FeatureId,
    pub(crate) mesh: ThinMesh,
}

/// The walls of every body that is computed as such.
pub(crate) fn seen(job: &Job, watch: &mut Watch) -> Result<Vec<SeenWalls>, AnalysisError> {
    let asked = settings(job, &THIN)?;
    let mut out = Vec::new();
    for body in &job.bodies()? {
        if asked_of(job, body).chosen("taken") != "wall" {
            continue;
        }
        let own = walls(job, body, &asked, watch).map_err(|e| match e {
            AnalysisError::Condition(why) => {
                AnalysisError::Condition(format!("{}: {why}", body.name))
            }
            e => e,
        })?;
        out.push(SeenWalls {
            name: body.name.to_owned(),
            body: body.solid.feature,
            mesh: own.mesh,
        });
    }
    if out.is_empty() {
        return Err(AnalysisError::Condition(
            "no body of the study is computed as walls".into(),
        ));
    }
    Ok(out)
}
