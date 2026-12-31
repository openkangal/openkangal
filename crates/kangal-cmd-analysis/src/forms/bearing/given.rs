// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a calculated bearing gives to a shaft bearing and to a study of heat
//! (docs/design/bearings.md, "Into other studies").

use crate::analysis::{FormCell, FormValues, ItemId, Values, SPEEDS};
use crate::engines::rotor::per_second;
use crate::engines::Job;
use kangal_analysis::AnalysisError;
use kangal_rotor::BearingPoint;

/// The values of the bearing that gives those of restraint or load `id`, and
/// how many times they count.
fn given<'a>(job: &'a Job, id: ItemId) -> Option<(&'a FormValues, f64)> {
    let fed = job.fed.iter().find(|f| f.input.to == Some(id))?;
    match &fed.solution.values {
        Values::Form(v) => Some((v, fed.input.factor)),
        _ => None,
    }
}

fn point(row: &[FormCell]) -> Option<BearingPoint> {
    let mut v = [0.0; 9];
    for (own, cell) in v.iter_mut().zip(row) {
        let FormCell::Number(n) = cell else {
            return None;
        };
        *own = *n;
    }
    Some(BearingPoint {
        speed: per_second(v[0]),
        stiffness: [[v[1], v[2]], [v[3], v[4]]],
        damping: [[v[5], v[6]], [v[7], v[8]]],
        tilting: 0.0,
    })
}

/// The stiffness and damping over the speed of shaft bearing `id`, with its
/// own `damping` added; `None`: they are not calculated.
pub(crate) fn points_of(
    job: &Job,
    id: ItemId,
    damping: f64,
) -> Result<Option<Vec<BearingPoint>>, AnalysisError> {
    let Some((v, _)) = given(job, id) else {
        return Ok(None);
    };
    const NONE: AnalysisError = AnalysisError::BadInput("the calculated bearing");
    let rows = v.tables.get(SPEEDS).filter(|r| !r.is_empty()).ok_or(NONE)?;
    let mut all: Vec<BearingPoint> = (rows.iter().map(|r| point(r)))
        .collect::<Option<_>>()
        .ok_or(NONE)?;
    for p in &mut all {
        p.damping[0][0] += damping;
        p.damping[1][1] += damping;
    }
    Ok(Some(all))
}

/// The heat that goes into the faces of load `id`, W; `None`: it is typed.
pub(crate) fn heat_of(job: &Job, id: ItemId) -> Option<f64> {
    let (v, share) = given(job, id)?;
    Some(share * v.numbers.get("heat")?.first()?)
}
