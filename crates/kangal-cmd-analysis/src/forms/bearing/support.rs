// SPDX-License-Identifier: AGPL-3.0-or-later
//! The soft seat of a bearing, as the study has it among its loads.

use super::failed;
use crate::analysis::{Load, Settings, BEARING_SUPPORT};
use crate::engines::Job;
use kangal_analysis::AnalysisError;
use kangal_bearing::{Squeeze, Support};

/// The settings of the only load `id` of the study.
pub(super) fn only(job: &Job, id: &str) -> Result<Option<Settings>, AnalysisError> {
    let mut all = job.study.loads.iter().filter(|l| l.what.is_form(id));
    let first = all.next();
    if let Some(second) = all.next() {
        let why = format!(
            "{}: one is there already, and only one can count",
            second.name
        );
        return Err(AnalysisError::Condition(why));
    }
    Ok(first.and_then(|l| match l.what {
        Load::Form(own) => Some(own.settings),
        _ => None,
    }))
}

pub(super) fn support(job: &Job) -> Result<Option<Support>, AnalysisError> {
    let Some(s) = only(job, BEARING_SUPPORT.id)? else {
        return Ok(None);
    };
    let film = Squeeze {
        diameter: s.get("diameter"),
        length: s.get("length"),
        gap: s.get("gap"),
        viscosity: s.get("viscosity"),
        reach: s.get("reach"),
        whole: s.chosen("fills") == "whole",
    };
    let out = Support {
        stiffness: s.get("stiffness"),
        damping: s.get("damping"),
        film: s.is_on("film").then_some(film),
    };
    out.check().map_err(failed)?;
    Ok(Some(out))
}
