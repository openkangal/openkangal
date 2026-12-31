// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Combination study (docs/design/analysis-options.md, "Cases"): the solutions
//! that go in, each times its factor, added up.

use super::{Computed, Job, Outcome, Parts};
use crate::analysis::{StaticValues, Values};
use crate::analysis_fields::combine;
use glam::DVec3;
use kangal_analysis::AnalysisError;

/// Adds up the solutions the study is made of.
pub(super) fn add_up(job: &Job) -> Outcome {
    const GONE: &str = "a case it is made of has no fields: compute that one again";
    let gone = || AnalysisError::Condition(GONE.into());
    let mut parts = Vec::new();
    for fed in &job.fed {
        let values = fed.solution.as_static().ok_or_else(gone)?;
        parts.push((fed.input.factor, fed.solution, values, &*fed.fields));
    }
    let on_mesh: Vec<_> = parts.iter().map(|p| (p.0, p.3)).collect();
    let fields = combine(&on_mesh).ok_or_else(gone)?;
    let sum = |get: &dyn Fn(&StaticValues) -> [f64; 3]| {
        let all = parts.iter().map(|p| DVec3::from(get(p.2)) * p.0);
        all.sum::<DVec3>().to_array()
    };
    let step = &fields.steps[0];
    let (moved_at, moved) = most(step.displacement.iter().map(|d| d.length()));
    let (stressed_at, stressed) = most(step.von_mises.iter().copied());
    let at = |n: usize| fields.skin.nodes.get(n).map_or([0.0; 3], |p| p.to_array());
    let known = parts.iter().all(|p| p.2.applied.is_some());
    let values = Values::Static(StaticValues {
        max_displacement: moved,
        max_displacement_at: at(moved_at),
        max_von_mises: stressed,
        max_von_mises_at: at(stressed_at),
        energy: None,
        reaction: sum(&|v| v.reaction),
        reactions: Vec::new(),
        applied: known.then(|| sum(&|v| v.applied.unwrap_or_default())),
        error: None,
        passes: Vec::new(),
        safety: None,
    });
    Ok(Computed {
        values,
        elements: parts.first().map_or(0, |p| p.1.elements),
        meshes: Vec::new(),
        parts: Parts {
            notes: parted(job).into_iter().collect(),
            // On one mesh the bodies are the same ones.
            bodies: parts.first().map_or(Vec::new(), |p| p.1.bodies.clone()),
            ..Parts::default()
        },
        fields,
    })
}

/// Says that a sum of states in which something can part is not the state
/// under the sum of their loads.
pub(super) fn parted(job: &Job) -> Option<String> {
    let fed = || job.fed.iter().filter_map(|f| job.a.study(f.input.from));
    let held = (fed().flat_map(|s| &s.restraints))
        .find(|r| r.what.only_presses() == Some(true))
        .map(|r| &r.name);
    let mut joined = job.a.connections.iter();
    let joined = joined
        .find(|c| c.on && c.behaviour.opens())
        .map(|c| &c.name);
    let name = held.or(joined)?;
    Some(format!(
        "{name} lets its faces part, so the cases do not add up exactly: compute a static case \
         with all the loads together to be sure"
    ))
}

/// The largest of `values`, and which it is.
fn most(values: impl Iterator<Item = f64>) -> (usize, f64) {
    values.enumerate().fold(
        (0, 0.0),
        |best, (i, v)| if v > best.1 { (i, v) } else { best },
    )
}
