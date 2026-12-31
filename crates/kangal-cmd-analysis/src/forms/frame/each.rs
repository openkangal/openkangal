// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each body of a frame is taken as: a bar, or a rope that only pulls.

use crate::analysis::FRAME;
use crate::engines::{BodyOf, Job};

/// For each body that is a rope how much longer it is than drawn, as a part.
pub(super) fn ropes(job: &Job, bodies: &[BodyOf]) -> Vec<Option<f64>> {
    let one = |body: &BodyOf| {
        let id = body.solid.feature.0.to_string();
        let own = (FRAME.list.as_ref()?).settings_of(&job.study.entries, &id);
        (own.chosen("pulls") == "rope").then(|| own.get("longer") / 100.0)
    };
    bodies.iter().map(one).collect()
}
