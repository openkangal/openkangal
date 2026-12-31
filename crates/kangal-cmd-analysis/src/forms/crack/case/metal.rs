// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tough metal around the front of the crack (docs/design/cracks.md,
//! "Yielding" and "Tearing"): it yields while the load rises, or tears
//! slowly before it goes.

use super::tough::{Loading, Rising, Slowly};
use super::{Of, Opening, Picture, RISING};
use crate::analysis::Settings;
use crate::analysis_fields::Fields;
use crate::analysis_structure::solved_bodies;
use crate::engines::behaviour::behaviour;
use crate::engines::{on_faces, Parts};
use crate::forms::crack::why;
use crate::joint_rating::fastener_values;
use kangal_analysis::structure::crack::{compute_yielding_crack_on, Loaded, Yielding};
use kangal_analysis::structure::nonlinear::Progress;
use kangal_analysis::{AnalysisError, Meshed, Watch};
use kangal_crack::front::{FrontPoint, Reading};
use kangal_crack::growth::Tearing;
use kangal_crack::Contour;

/// The times of the load of the case at which the front is read: `parts` even
/// ones up to `most`, and that load itself.
fn times(most: f64, parts: usize) -> Vec<f64> {
    let mut out: Vec<f64> = (1..=parts)
        .map(|i| most * i as f64 / parts as f64)
        .collect();
    let next = out.partition_point(|t| *t < 1.0);
    let near = |i: usize| out.get(i).is_some_and(|t| (t - 1.0).abs() < 1e-3);
    if next < out.len() && !near(next) && !(next > 0 && near(next - 1)) {
        out.insert(next, 1.0);
    }
    out
}

/// The part with its metal yielding while the loads rise, and what its front
/// carries on the way.
pub(super) fn yielding(
    of: &Of,
    s: &Settings,
    opening: &Opening,
    contour: &Contour,
    watch: &mut Watch,
) -> Result<(Picture, Rising), AnalysisError> {
    let job = of.job;
    let bodies = job.bodies()?;
    let kelvin = job.kelvin();
    let mut notes = Vec::new();
    let mut behaviours = Vec::with_capacity(bodies.len());
    for b in &bodies {
        let own = b.material.as_ref();
        let m = own.ok_or_else(|| why(format!("{} has no material", b.name)))?;
        let (own, said) = behaviour(m, [true, false], kelvin);
        behaviours.push(own);
        notes.extend(said);
    }
    let how = Yielding {
        behaviours,
        loads: times(s.get("load_up_to"), s.count("load_parts")),
    };
    let stages = how.loads.len();
    let mut go_on = |p: &Progress| job.telling.part(p.done(stages), RISING);
    let r = compute_yielding_crack_on(
        &of.case.structure,
        of.on,
        &of.case.loads,
        &opening.at(contour),
        &how,
        watch,
        &mut go_on,
    )?;
    let rising = Rising {
        steps: r.steps.iter().map(read).collect(),
        shown: r.shown,
        ended: r.ended,
    };
    let mut meshed: Vec<&Meshed> = of.on.to_vec();
    meshed[opening.body] = &r.meshed;
    let joined = (&of.case.structure, &of.case.connections[..]);
    let state = r.state;
    let joints = fastener_values(job, joined, &state.joints, &state.fastened);
    let picture = Picture {
        front: r.steps[r.shown].front.clone(),
        area: r.area,
        elements: state.field.elements,
        parts: Parts {
            bodies: solved_bodies(&of.case.bodies, &r.bodies),
            joints,
            notes,
        },
        fields: on_faces(Fields::of_static(state.field, true), &meshed),
    };
    Ok((picture, rising))
}

fn read(l: &Loaded) -> Loading {
    let points = || l.front.iter().flat_map(|f| &f.points);
    Loading {
        times: l.times,
        j: points().map(|p| p.j).fold(0.0, kangal_field::larger),
        k: points().map(|p| p.k[0]).fold(0.0, kangal_field::larger),
    }
}

/// The curve of tearing that is typed.
fn curve(s: &Settings) -> Result<Tearing, AnalysisError> {
    let own = Tearing {
        factor: s.get("tear_factor"),
        exponent: s.get("tear_exponent"),
        last: s.get("tear_last"),
    };
    match own.factor > 0.0 && own.exponent > 0.0 && own.last > 0.0 {
        true => Ok(own),
        false => Err(why(
            "type what the metal holds as its crack tears: J after 1 mm, the exponent and how far \
             the tests went; they come from tests of this metal and thickness (ASTM E1820 or alike)",
        )),
    }
}

/// Lets the crack tear up to the end of the tests, and finds the load at
/// which it no longer comes to rest.
pub(super) fn tearing(
    s: &Settings,
    opening: &Opening,
    contour: Contour,
    solve: &mut dyn FnMut(&Contour) -> Result<Vec<FrontPoint>, AnalysisError>,
) -> Result<Slowly, AnalysisError> {
    let curve = curve(s)?;
    let steps = s.count("tear_steps");
    let far = curve.last / steps as f64;
    // Every size has a front of its own only when it moved by an element.
    if far < opening.size {
        return Err(why(format!(
            "each step of tearing is {far:.3} mm, less than the elements of {:.3} mm at the front: \
             take fewer steps or more elements",
            opening.size
        )));
    }
    let torn = curve.follow(contour, (steps, far), solve)?;
    let sizes: Vec<[f64; 2]> = torn.iter().map(|t| [t.moved, t.largest]).collect();
    Ok(Slowly {
        holds: curve.holds(&sizes)?,
        curve,
        sizes,
    })
}

/// So many sizes of the elements the tubes and the last step of a crack that
/// turns need: all tubes lie beside that step.
pub(super) fn least_step(rings: usize) -> f64 {
    Reading::reach(rings) / 0.9
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_load_of_the_case_is_always_among_those_read() {
        assert_eq!(times(2.0, 4), [0.5, 1.0, 1.5, 2.0]);
        assert_eq!(times(1.5, 2), [0.75, 1.0, 1.5]);
        assert_eq!(times(3.0, 2), [1.0, 1.5, 3.0]);
        // One that does not go so far ends where it is told.
        assert_eq!(times(0.8, 2), [0.4, 0.8]);
    }

    #[test]
    fn a_step_of_a_crack_that_turns_holds_all_its_tubes() {
        assert!((least_step(4) - 3.0 / 0.9).abs() < 1e-12);
    }
}
