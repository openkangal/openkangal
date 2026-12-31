// SPDX-License-Identifier: AGPL-3.0-or-later
//! The unbalance an Impact study leaves behind when a piece was let go
//! (docs/design/unbalance-case.md, "What was let go").

use super::{NONE, TONNE};
use crate::analysis::{Hit, ItemId, LeftUnbalance, StudyKind, LEFT};
use crate::engines::rotor::{across, nearest, Turning};
use crate::engines::Job;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_rotor::{Rotor, Unbalance};

/// Two axes are one within this angle, rad, and this distance, mm.
const PARALLEL: f64 = 1e-3;
const TOGETHER: f64 = 0.1;

/// The case it comes from.
fn from(job: &Job) -> Option<Hit> {
    let input = job.study.input(LEFT)?;
    match job.a.study(input.from)?.kind {
        StudyKind::Impact(hit) => Some(hit),
        _ => None,
    }
}

fn broke(hit: Hit) -> bool {
    hit.thrown.is_some_and(|t| t.piece.is_some())
}

/// What is gone, by the case it comes from.
fn gone(job: &Job) -> Option<LeftUnbalance> {
    let fed = job.fed.iter().find(|f| f.input.what == LEFT)?;
    fed.solution.as_impact()?.left
}

/// The mass of a piece that broke off a body and is still in it here, kg.
pub(super) fn still_there(job: &Job) -> Option<f64> {
    from(job).filter(|hit| broke(*hit))?;
    gone(job).map(|left| left.mass)
}

/// The bodies of that case that do not turn with the rotor: the piece that is
/// gone, and what should hold it. A piece that broke off is no body of its own:
/// the one it came from turns on.
pub(super) fn beside(job: &Job) -> Vec<ItemId> {
    let of = |hit: Hit| {
        let gone = hit.flies.filter(|_| !broke(hit));
        gone.into_iter().chain(hit.shields.ids()).collect()
    };
    from(job).map(of).unwrap_or_default()
}

/// It pulls away from where the piece was; `None` when nothing goes in.
pub(super) fn behind(
    job: &Job,
    turning: &Turning,
    rotor: &Rotor,
) -> Result<Option<Unbalance>, AnalysisError> {
    if !job.fed.iter().any(|f| f.input.what == LEFT) {
        return Ok(None);
    }
    let of_it = job.fed.iter().find(|f| f.input.what == LEFT);
    let of_it = of_it.and_then(|f| f.solution.as_impact());
    if of_it.is_some_and(|v| v.broke_down()) {
        return Err(AnalysisError::Condition(
            "the numbers of the Impact study broke down, so what it left behind is not used: \
             see there why, and compute it again"
                .into(),
        ));
    }
    let thrown = from(job).and_then(|hit| hit.thrown);
    let (Some(thrown), Some(left)) = (thrown, gone(job)) else {
        return Err(NONE);
    };
    let plan = &turning.plan;
    let axis = plan.direction.normalize();
    let of_it = [thrown.through, thrown.direction()].map(DVec3::from_array);
    let apart = (of_it[0] - plan.point).reject_from_normalized(axis);
    if of_it[1].cross(axis).length() > PARALLEL || apart.length() > TOGETHER {
        return Err(AnalysisError::Condition(
            "the axis the piece was let go about is not that of the bearings".into(),
        ));
    }
    let arm = DVec3::from_array(left.at) - plan.point;
    let missing = arm.reject_from_normalized(axis);
    let [x, y] = across(turning);
    Ok(Some(Unbalance {
        station: nearest(rotor, arm.dot(axis)),
        moment: left.amount() * TONNE,
        angle: (-missing.dot(y)).atan2(-missing.dot(x)),
    }))
}
