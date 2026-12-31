// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of light in the window (docs/design/optics.md). What they ask
//! for and give is in `kangal-model/src/analysis/forms/light/`; the light itself
//! is followed by `kangal-optics`. `waves` holds those of numbers alone
//! (docs/design/light-waves.md), `bent` the way over mirrors and prisms
//! (docs/design/bent-light.md).

mod bent;
mod drawn;
mod given;
mod lighting;
mod path;
mod waves;
mod words;

pub(super) use bent::WINDOW as BENT;
pub(super) use lighting::WINDOW as LIGHTING;
pub(super) use path::WINDOW as PATH;
pub(super) use waves::{GRATING, GUIDE, LAYERS};
pub(super) use words::TEXT;

use crate::analysis::{Settings, Study, StudyForm};
use kangal_analysis::AnalysisError;

/// The settings of `study`, one of kind `form`.
fn asked(study: &Study, form: &StudyForm) -> Result<Settings, AnalysisError> {
    let own = study.kind.form().filter(|f| f.of.id == form.id);
    let own = own.ok_or(AnalysisError::BadInput("the settings of the light"))?;
    Ok(own.settings)
}
