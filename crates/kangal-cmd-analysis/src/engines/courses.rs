// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads that follow what a Flow Network found over time
//! (docs/design/network.md, "Into other studies").

use super::Fed;
use crate::analysis::{around, course_points, Analysis, Input, Study};
use kangal_analysis::AnalysisError;

type Points = Vec<[f64; 2]>;

/// The points an input brings, and the pressure around the network.
fn points(a: &Analysis, fed: &Fed) -> Option<(Points, f64)> {
    let from = a.study(fed.input.from)?;
    let own = course_points(&fed.solution.values, fed.input.course.as_ref()?)?;
    Some((own, around(from)))
}

/// `studies` of `a` with their courses in their loads and tables; `None`:
/// they take none. `fed` has the result an input brings.
pub(crate) fn followed<'f>(
    a: &'f Analysis,
    studies: impl Iterator<Item = &'f Study>,
    fed: impl Fn(&'f Input) -> Option<Fed<'f>>,
) -> Result<Option<Analysis>, AnalysisError> {
    let mut out: Option<Analysis> = None;
    for study in studies {
        for input in study.inputs.iter().filter(|i| i.course.is_some()) {
            let refuse = |why: String| AnalysisError::Condition(why);
            let line = input.course.as_ref().map_or("", |c| c.line.as_str());
            let (own, around) = fed(input).and_then(|f| points(a, &f)).ok_or_else(|| {
                let from = a.study(input.from).map_or("", |s| s.name.as_str());
                refuse(format!("{from} gives no {line} any more: choose another"))
            })?;
            let next = out.get_or_insert_with(|| a.clone());
            if let Some(study) = next.study_mut(study.id) {
                study.follow_course(input, &own, around).map_err(refuse)?;
            }
        }
    }
    Ok(out)
}
