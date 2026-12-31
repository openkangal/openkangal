// SPDX-License-Identifier: AGPL-3.0-or-later
//! A condensed part as another study takes it: read from the result that is
//! kept, never computed again (docs/design/condensed-parts.md, "Into other
//! studies").

use super::refuse;
use crate::analysis::{Study, Support, Values, KEPT_PLACE};
use crate::analysis_state::face_of;
use crate::build::Shape;
use crate::engines::Job;
use kangal_analysis::AnalysisError;
use kangal_condensed::Stored;

/// A kept place of a study with its faces: of each the number of its solid
/// and its own.
pub(in crate::forms) struct KeptOn {
    pub name: String,
    pub faces: Vec<(usize, usize)>,
}

/// The kept places of `study` on `solids`, in its order.
pub(in crate::forms) fn places_of(job: &Job, study: &Study, solids: &[&Shape]) -> Vec<KeptOn> {
    let own = study.loads.iter().filter(|l| l.what.is_form(KEPT_PLACE.id));
    own.map(|l| {
        let supports = job.a.with_groups(&l.supports, &l.groups);
        let find = |s: &Support| {
            let mut all = solids.iter().enumerate();
            all.find_map(|(i, solid)| Some((i, face_of(solid, s)?)))
        };
        let mut faces: Vec<(usize, usize)> = supports.iter().filter_map(find).collect();
        faces.sort_unstable();
        faces.dedup();
        KeptOn {
            name: l.name.clone(),
            faces,
        }
    })
    .collect()
}

/// The solid all of `places` stand on.
pub(super) fn one_body(places: &[KeptOn]) -> Result<usize, AnalysisError> {
    let mut all = places.iter().flat_map(|p| p.faces.iter().map(|f| f.0));
    let first = all
        .next()
        .ok_or_else(|| refuse("the kept places are on no face of a body that takes part"))?;
    match all.all(|b| b == first) {
        true => Ok(first),
        false => Err(refuse(
            "the kept places are on several bodies: a condensed part is one body, so give each \
             a study of its own or unite them in the part",
        )),
    }
}

/// A condensed part that goes into a study.
pub(in crate::forms) struct Given {
    /// The name of the study it comes from.
    pub study: String,
    /// Is it held there?
    pub held: bool,
    /// The number of its solid.
    pub solid: usize,
    pub places: Vec<KeptOn>,
    pub stored: Stored,
}

impl Given {
    /// What `job` takes as `what`, one of `solids`; `None`: nothing.
    pub(in crate::forms) fn of(
        job: &Job,
        what: &str,
        solids: &[&Shape],
    ) -> Result<Option<Given>, AnalysisError> {
        let Some(fed) = job.fed.iter().find(|f| f.input.what == what) else {
            return Ok(None);
        };
        const GONE: AnalysisError = AnalysisError::BadInput("the condensed part");
        let study = job.a.study(fed.input.from).ok_or(GONE)?;
        let file = match &fed.solution.values {
            Values::Form(v) => v.file.as_ref().ok_or(GONE)?,
            _ => return Err(GONE),
        };
        let stored = Stored::read(&file.text)
            .map_err(|e| refuse(format!("the result of {}: {e}", study.name)))?;
        let places = places_of(job, study, solids);
        if places.len() != stored.places.len() {
            let why = "has other kept places than its result: compute it again";
            return Err(refuse(format!("{} {why}", study.name)));
        }
        Ok(Some(Given {
            study: study.name.clone(),
            held: !study.restraints.is_empty(),
            solid: one_body(&places)?,
            places,
            stored,
        }))
    }
}
