// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part that is drawn as it is under its loads
//! (docs/design/nonlinear-case.md, "Drawn as it is loaded"): the shape it
//! must have before them, what is said of it and how it is shown.

use super::{On, NONE};
use crate::analysis::{DrawnLoaded, FieldValues, FreeShape, Loading, Peak, Way, FREE_SHAPE};
use crate::analysis_fields::Step;
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    compute_free_shape_on, Drawn, FreeShape as Found, Nonlinear, Progress,
};
use kangal_analysis::structure::{compute_buckling_on, BucklingCase, Load};
use kangal_analysis::{AnalysisError, Watch};
use kangal_kernel::surface::Surface;
use kangal_post::RigidMove;
use std::collections::{BTreeMap, BTreeSet};

/// Every further run is taken for so much of what was left to do.
const LEFT: f64 = 0.6;

/// Looks for the shape. `tell` hears how far it is, 0 to 1.
pub(super) fn found(
    on: &On,
    loads: &[Load],
    (how, asked): (&Nonlinear, DrawnLoaded),
    tell: impl Fn(f64) -> bool,
    watch: &mut Watch,
) -> Result<Found, AnalysisError> {
    let stages = how.stages.len();
    let drawn = Drawn {
        tolerance: asked.within,
        rounds: asked.rounds as usize,
    };
    let (mut left, mut before) = (1.0, 0.0);
    let mut progress = |p: &Progress| {
        let done = p.done(stages);
        if done < before {
            left *= LEFT;
        }
        before = done;
        tell(1.0 - left + left * (1.0 - LEFT) * done)
    };
    let of = (how, &drawn);
    compute_free_shape_on(on.structure, on.meshes, loads, of, watch, &mut progress)
}

/// What the document keeps of it.
pub(super) fn values(found: &Found) -> Result<FreeShape, AnalysisError> {
    let nodes = &found.result.steps.last().ok_or(NONE)?.field.nodes;
    let lengths = found.away.iter().map(|d| d.length()).enumerate();
    let most = lengths.max_by(|a, b| a.1.total_cmp(&b.1));
    let away = most.map_or_else(Peak::default, |(n, value)| Peak {
        value,
        at: nodes.get(n).map_or([0.0; 3], |p| p.to_array()),
    });
    Ok(FreeShape {
        away,
        misses: found.misses.clone(),
    })
}

/// The face that loses most of its form, by whether it is drawn flat: how far
/// it is from that form wherever it has gone as a whole.
fn lost(on: &On, found: &Found) -> BTreeMap<bool, (f64, String)> {
    let mut out: BTreeMap<bool, (f64, String)> = BTreeMap::new();
    let (r, away) = (&found.result, &found.away);
    let Some(field) = r.steps.last().map(|s| &s.field) else {
        return out;
    };
    let bodies = on.structure.bodies.iter().zip(on.meshes);
    for ((body, meshed), range) in bodies.zip(&r.bodies) {
        let mut own: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        let triangles = field.skin.get(range.skin.clone()).unwrap_or_default();
        for (t, face) in triangles.iter().zip(meshed.skin_faces()) {
            own.entry(face).or_default().extend(t);
        }
        for (face, nodes) in own {
            let Some(face) = body.solid.faces.get(face as usize) else {
                continue;
            };
            let of = |all: &[DVec3]| -> Vec<DVec3> {
                let known = nodes.iter().filter_map(|n| all.get(*n as usize));
                known.copied().collect()
            };
            let (from, moved) = (of(&field.nodes), of(away));
            let Some(whole) = RigidMove::of(&from, &moved) else {
                continue;
            };
            let left = from.iter().zip(&moved);
            let left = left.map(|(p, d)| whole.left(*p, *d).length());
            let left = left.fold(0.0, kangal_field::larger);
            let flat = matches!(face.surface, Surface::Plane(_));
            let most = out.entry(flat).or_default();
            if left > most.0 {
                *most = (left, body.name.clone());
            }
        }
    }
    out
}

/// Are the loads beyond those the drawn shape buckles at? None when that
/// cannot be worked out for this study.
fn buckles(
    on: &On,
    loads: &[Load],
    asked: &Loading,
    watch: &mut Watch,
) -> Result<Option<String>, AnalysisError> {
    if !asked.large || asked.way != Way::Up {
        return Ok(None);
    }
    let case = BucklingCase {
        growing: loads.to_vec(),
        positive: 1,
        ..BucklingCase::default()
    };
    let first = match compute_buckling_on(on.structure, on.meshes, &case, watch) {
        Ok(found) => found.factors.first().map(|f| f.factor),
        Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
        Err(_) => None,
    };
    Ok(first.filter(|f| *f < asked.times).map(|f| {
        format!(
            "the drawn shape buckles at {f:.3} times the loads, and they grow to {:.3} times: more \
             than one shape before the load may end in the drawn one, and the part may take \
             another way",
            asked.times
        )
    }))
}

/// What is to be said of the shape.
pub(super) fn notes(
    on: &On,
    loads: &[Load],
    (asked, creeps): (&Loading, bool),
    found: &Found,
    watch: &mut Watch,
) -> Result<Vec<String>, AnalysisError> {
    let mut out = vec![format!(
        "the part is drawn as it is under its loads. The shape before them was found in {} runs; \
         from it the loads bring every place to within {:.2e} mm of the drawn one. The \
         displacements in tables and curves count from that shape, those in the pictures from the \
         drawn one, so the last state shows none",
        found.misses.len(),
        found.miss()
    )];
    for (flat, (by, body)) in lost(on, found) {
        let what = match flat {
            true => "a flat face",
            false => "a face that is not flat",
        };
        if by > found.miss() {
            out.push(format!(
                "without load {what} of {body} is off its drawn form by up to {by:.3} mm"
            ));
        }
    }
    let yielded = found
        .result
        .history
        .last()
        .is_some_and(|h| h.spread.yielded > 0.0);
    if yielded || creeps {
        out.push(
            "metals yield or creep on the way: the shape holds for these loads in this order, put \
             on a new part for the first time"
                .into(),
        );
    }
    out.extend(buckles(on, loads, asked, watch)?);
    Ok(out)
}

/// The pictures stay on the drawn part: each state is as far from it as it is,
/// and the last one is there.
pub(super) fn from_drawn(steps: &mut [Step], away: &[DVec3]) {
    let count = steps.len();
    for (i, step) in steps.iter_mut().enumerate() {
        let moved = step.displacement.iter_mut().zip(away);
        match i + 1 == count {
            true => moved.for_each(|(d, _)| *d = DVec3::ZERO),
            false => moved.for_each(|(d, a)| *d += *a),
        }
        let own = FieldValues::directed(&FREE_SHAPE, away.to_vec());
        step.forms.push(own);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_state_is_the_drawn_part() {
        let step = |x: f64| Step {
            displacement: vec![DVec3::X * x],
            ..Step::default()
        };
        let mut steps = vec![step(1.0), step(2.0)];
        from_drawn(&mut steps, &[DVec3::X * -2.0]);
        assert_eq!(steps[0].displacement, [DVec3::X * -1.0]);
        assert_eq!(steps[1].displacement, [DVec3::ZERO]);
        let own = steps[1].forms[0].of;
        assert!(own == crate::analysis::FieldId(&FREE_SHAPE));
    }
}
