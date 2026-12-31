// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an update spent its time on (docs/design/diagnostics.md).

use crate::doc::FeatureId;
pub use kangal_base::stopwatch::Stopwatch;

/// How long one feature took in an update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeatureTime {
    pub feature: FeatureId,
    pub ms: f64,
    /// It ran; `false`: its result came from the update cache.
    pub ran: bool,
    /// How long it took when it ran last, now or in an earlier update of this
    /// document; `None` when it has not run since the document was opened.
    pub last_ms: Option<f64>,
}

/// What an update spent its time on (`Build::timings`). Empty when the
/// platform has no timer (a browser without one installed).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateTimings {
    /// The whole update, milliseconds.
    pub total_ms: f64,
    /// Every feature the walk visited, in update order.
    pub features: Vec<FeatureTime>,
    /// The big stages of the update, in order: `prepare` (leaving out
    /// deactivated features), `features` (the walk), `measures`.
    pub stages: Vec<(&'static str, f64)>,
}

impl UpdateTimings {
    /// The `n` slowest features, slowest first.
    pub fn slowest(&self, n: usize) -> Vec<FeatureTime> {
        let mut all = self.features.clone();
        all.sort_by(|a, b| b.ms.total_cmp(&a.ms));
        all.truncate(n);
        all
    }
}
