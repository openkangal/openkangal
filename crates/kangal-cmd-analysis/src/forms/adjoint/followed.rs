// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a number of a solved study changes with chosen dimensions, for a search
//! that wants to know where to go (docs/design/adjoint.md, "In Goal Search").

use super::places::Places;
use super::skin::OnSkin;
use super::{refuse, sensitivity, trials};
use crate::analysis::Solution;
use crate::analysis_fields::Fields;
use crate::engines::adjoint::Sought;
use crate::engines::Job;
use crate::params::ParamRef;
use kangal_analysis::AnalysisError;

/// A result as the engine has it, and its change for 1 more of each dimension:
/// mm, radians or the number.
pub(crate) struct Followed {
    pub(crate) value: f64,
    pub(crate) unit: &'static str,
    pub(crate) by: Vec<f64>,
}

/// Follows `sought` of the study of `job`, which gave `solution` and `fields`.
/// Each of `by` is a dimension of the document with this id. One the numbers
/// would not be right for is refused, not guessed.
pub(crate) fn follow(
    job: &Job,
    solution: &Solution,
    fields: &Fields,
    sought: Sought,
    by: &[(String, ParamRef)],
) -> Result<Followed, AnalysisError> {
    let bodies = job.bodies()?;
    let skin = OnSkin::new(&fields.skin, &solution.bodies, &bodies)?;
    let change = sensitivity(job, &bodies, &skin, sought)?;
    if change.pieces.is_empty() || !change.is_sound() {
        return Err(refuse("the change with the shape is not a number"));
    }
    let places = Places::new(&change, &skin);
    Ok(Followed {
        value: change.value,
        unit: change.unit,
        by: trials::along(job, &bodies, &places, by, skin.size())?,
    })
}
