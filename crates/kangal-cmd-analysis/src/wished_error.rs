// SPDX-License-Identifier: AGPL-3.0-or-later
//! The error a refinement was to reach beside the one it reached
//! (docs/design/analysis-options.md, "Refinement"). Both are parts of the energy
//! norm in percent; why it ended before stands in the remarks.

use crate::analysis::{Solution, Study, Values};
use crate::i18n::tr;
use crate::picture::Words;
use crate::units::Quantity as Q;

/// The row of Results and of the report.
pub(crate) const WISHED_ERROR: &str = "f_ana_wished_error";

pub(crate) const TEXT: &[(&str, &str, &str)] = &[
    (WISHED_ERROR, "Error wished and reached", ""),
    ("ana_error_met", "{} % wished, {} % reached", ""),
    (
        "ana_error_missed",
        "{} % wished, only {} % reached: the remarks say why",
        "",
    ),
];

/// Wished and reached, percent. `None`: it was not refined, or its last mesh has no
/// error that is known.
fn both(study: &Study, solution: &Solution) -> Option<[f64; 2]> {
    let wished = study.refine?.target;
    let reached = match &solution.values {
        Values::Static(v) => v.passes.last()?.error?,
        _ => solution.rounds.last()?.error?,
    };
    Some([wished, reached])
}

/// The same in words.
pub(crate) fn said(words: &Words, study: &Study, solution: &Solution) -> Option<String> {
    let [wished, reached] = both(study, solution)?;
    let key = match reached <= wished {
        true => "ana_error_met",
        false => "ana_error_missed",
    };
    let text = tr(words.lang, key).to_owned();
    let number = |v| words.format.result_number(Q::Real, v);
    Some(
        [wished, reached]
            .map(number)
            .iter()
            .fold(text, |t, n| t.replacen("{}", n, 1)),
    )
}

#[cfg(test)]
#[path = "wished_error_tests.rs"]
mod tests;
