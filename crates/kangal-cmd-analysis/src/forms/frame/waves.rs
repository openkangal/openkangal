// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sea Waves on the bars of a Frame study (docs/design/frame-case.md, "Sea Waves").

use crate::analysis::{Load, Settings, SEA_WAVES};
use crate::engines::Job;
use glam::{DQuat, DVec3};
use kangal_analysis::thin::bars::{BarPart, Crest, Law, SeaWaves, Train, WaveNow};
use kangal_analysis::AnalysisError;

/// m in a mm.
const MM: f64 = 1e-3;
const GRAVITY: f64 = 9.806_65;

fn waves(name: &str, s: &Settings) -> SeaWaves {
    // `toward` turns from the axis after `up` to the one after that.
    let (up, from) = match s.chosen("up") {
        "x" => (DVec3::X, DVec3::Y),
        "y" => (DVec3::Y, DVec3::Z),
        _ => (DVec3::Z, DVec3::X),
    };
    SeaWaves {
        name: name.to_owned(),
        up,
        along: DQuat::from_axis_angle(up, s.get("toward")) * from,
        level: s.get("level"),
        train: Train {
            deep: s.get("deep") * MM,
            height: s.get("height") * MM,
            period: s.get("period"),
            g: GRAVITY,
        },
        law: Law {
            density: s.get("density"),
            drag: s.get("drag"),
            inertia: s.get("inertia"),
        },
        crest: match s.chosen("crest") {
            "tip" => Crest::Tip,
            "typed" => Crest::At(s.get("crest_at")),
            _ => Crest::Push,
        },
    }
}

/// Every wave of the study at the moment it is computed for.
pub(super) fn settled(job: &Job, parts: &[BarPart]) -> Result<Vec<WaveNow>, AnalysisError> {
    let of = |item: &crate::analysis::Item<Load>| match &item.what {
        Load::Form(f) if f.of.id == SEA_WAVES.id => Some(waves(&item.name, &f.settings)),
        _ => None,
    };
    let own = job.study.loads.iter().filter_map(of);
    own.map(|w| w.settle(parts)).collect()
}
