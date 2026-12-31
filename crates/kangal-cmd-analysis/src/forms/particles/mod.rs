// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Bulk Flow study and the Splashing study have in common
//! (docs/design/grains-and-free-surfaces.md): `scene.rs` makes walls of the
//! parts and reads the loads both kinds have, `places.rs` finds faces,
//! `drawn.rs` makes the pictures, `told.rs` the tables, curves and
//! sentences, `words.rs` the texts, help and icons of the shared loads.
//!
//! The document is in mm and MPa, `kangal-particles` in m and Pa: everything is
//! turned over here.

pub(super) mod drawn;
pub(super) mod places;
pub(super) mod scene;
pub(super) mod told;
pub(super) mod words;

use crate::engines::Job;
use kangal_analysis::AnalysisError;
use kangal_particles::ParticleError;

/// m by mm, and Pa by MPa.
pub(super) const M: f64 = 1e-3;
pub(super) const PA: f64 = 1e6;

/// The run tells its progress in so many stages.
pub(super) const STAGES: usize = 50;

pub(super) fn refuse<T>(what: impl Into<String>) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(what.into()))
}

/// Why nothing came out.
pub(super) fn why(e: ParticleError) -> AnalysisError {
    match e {
        ParticleError::Stopped => AnalysisError::Stopped,
        e => AnalysisError::Condition(e.to_string()),
    }
}

/// Tells the progress; false when the user stopped it.
pub(super) fn go_on(job: &Job, stopped: fn() -> bool, part: f64) -> bool {
    !stopped() && job.telling.part(part.clamp(0.0, 1.0), STAGES)
}
