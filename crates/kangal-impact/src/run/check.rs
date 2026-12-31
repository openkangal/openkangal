// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study must have before its way through the time begins.

use crate::friction::Friction;
use crate::{limits, End, ImpactError, Settings, Study};

pub(super) fn check(study: &Study) -> Result<(), ImpactError> {
    let refuse = |what| Err(ImpactError::Input(what));
    let Settings {
        end,
        safety,
        viscosity,
        damping,
        samples,
        frames,
        ..
    } = study.settings;
    let positive = |v: f64| v > 0.0 && v.is_finite();
    let ends = match end {
        End::Time(t) => positive(t),
        End::Left { most, after } => positive(most) && positive(after),
    };
    if !ends {
        return refuse("the time of the study must be above zero");
    }
    let sound = positive(safety) && safety <= 1.0 && damping >= 0.0 && damping.is_finite();
    if !sound || !viscosity.iter().all(|v| *v >= 0.0 && *v < 10.0) {
        return refuse("a setting of the steps is not usable");
    }
    if samples == 0 || samples > 100_000 || frames > 10_000 {
        return refuse("the number of points of the history or of kept states is not usable");
    }
    // Times between two of them that are zero would never pass the end.
    if !(end.most() / samples.max(frames) as f64).is_normal() {
        return refuse("the time of the study is too short for so many points");
    }
    Friction::of(study, study.friction)?;
    if !study.gravity.iter().all(|g| g.is_finite()) {
        return refuse("the weight is not usable");
    }
    let there = |w: &crate::NodeRef| (w.node as usize) < study.nodes_of(w.body);
    if !study.watched.iter().all(there) {
        return refuse("a watched node is not in the mesh");
    }
    limits::check(study)
}
