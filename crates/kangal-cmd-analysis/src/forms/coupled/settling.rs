// SPDX-License-Identifier: AGPL-3.0-or-later
//! Settling Ground study: from its settings and loads to the engine and back.

use super::{elastic, given, largest, of_bodies, on_each, Solved};
use crate::analysis::{FieldValues, FormCell, FormValues, Settings, Weight, SETTLING};
use crate::analysis_fields::Step;
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use crate::forms::sought::settings;
use kangal_analysis::coupled::{compute_settling, SettlingCase, SettlingResult, WetGround};
use kangal_analysis::{AnalysisError, Watch};

pub(super) struct SettlingEngine;

/// The weight of water, N/mm³.
const WATER: f64 = 9.81e-6;

fn ground(b: &BodyOf, own: Option<&Settings>) -> Result<WetGround, AnalysisError> {
    let Some(s) = own else {
        let text = format!(
            "{} has no Wet Ground: every body of this study is ground with water in it",
            b.name
        );
        return Err(AnalysisError::Condition(text));
    };
    let [young, poisson] = match s.get("young") > 0.0 {
        true => [s.get("young"), s.get("poisson")],
        false => elastic(b)?,
    };
    Ok(WetGround {
        young,
        poisson,
        lets: s.get("lets") / WATER,
        storage: s.get("storage"),
        share: s.get("share"),
    })
}

fn told(r: &SettlingResult) -> (FormValues, Vec<Step>) {
    let rows = r.course.iter().map(|c| c.map(FormCell::from).to_vec());
    let line = |k: usize| {
        let points = r.course.iter().map(|c| [c[0], c[k]]).collect();
        vec![(String::new(), points)]
    };
    let last = r.course.last().copied().unwrap_or([f64::NAN; 3]);
    let mut out = FormValues::of(&SETTLING)
        .number("settled", last[1])
        .number("water", last[2])
        .number("stress", largest(r.von_mises.iter().copied()))
        .table("course", rows.collect())
        .chart("settled", line(1))
        .chart("water", line(2))
        .first_shown(r.moments.len().saturating_sub(1));
    let first = r.course.iter().map(|c| c[0]).find(|t| *t > 0.0);
    if first.is_some_and(|t| t < r.least_step) {
        let text = format!(
            "The first step is shorter than the {:.3e} s the elements at the drained faces can \
             follow: the pressure swings there at first. Take fewer steps or smaller elements.",
            r.least_step
        );
        out = out.say(Weight::Warning, text);
    }
    let most = largest(r.course.iter().map(|c| c[2]));
    if most > 0.0 && last[2] > 0.1 * most {
        let text = format!(
            "It has not come to rest: {:.0} % of the pressure of the water are left at the end.",
            100.0 * last[2] / most
        );
        out = out.say(Weight::Note, text);
    }
    out = out.say(
        Weight::Note,
        "The ground gives way evenly and springs back: that it stays pressed together, creeps \
         or breaks is not in it. Ways are taken as small.",
    );
    let water = SETTLING.fields[0];
    let count = r.moments.len();
    let steps = r.moments.iter().enumerate().map(|(n, m)| {
        // What the ground carries is known at the end alone.
        let (von_mises, stress) = match n + 1 == count {
            true => (r.von_mises.clone(), r.carried.clone()),
            false => Default::default(),
        };
        Step {
            at: m.time,
            displacement: m.moved.clone(),
            von_mises,
            stress,
            forms: vec![FieldValues::plain(water, m.pressure.clone())],
            ..Step::default()
        }
    });
    (out, steps.collect())
}

impl OnBodies for SettlingEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = settings(job, &SETTLING)?;
        let own = of_bodies(job, bodies, SETTLING.loads[1])?;
        let grounds = bodies.iter().zip(&own).map(|(b, s)| ground(b, s.as_ref()));
        let drained = given(job, bodies, SETTLING.loads[0]).into_iter();
        let case = SettlingCase {
            ground: grounds.collect::<Result<_, _>>()?,
            bodies: on_each(job, bodies)?,
            drained: drained.flat_map(|d| d.2).collect(),
            end: s.get("end"),
            steps: s.count("steps"),
        };
        let r = compute_settling(&case, watch)?;
        let (values, steps) = told(&r);
        let solved = Solved {
            skin: r.skin,
            elements: r.elements,
            notes: r.notes,
        };
        Ok(solved.with(bodies, values, steps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::coupled::SettlingMoment;

    #[test]
    fn a_first_step_that_is_too_short_is_told() {
        let mut r = SettlingResult {
            course: vec![[0.0, 0.0, 0.1], [10.0, 1.0, 0.09], [20.0, 2.0, 0.05]],
            moments: vec![SettlingMoment::default(); 3],
            von_mises: vec![3.0],
            least_step: 5.0,
            ..SettlingResult::default()
        };
        let (v, steps) = told(&r);
        assert!(v.fits(&SETTLING));
        assert_eq!(
            (v.numbers["settled"][0], v.numbers["stress"][0]),
            (2.0, 3.0)
        );
        assert!(steps[1].von_mises.is_empty() && !steps[2].von_mises.is_empty());
        assert!(v.said[0].text.contains("50 %"));
        r.least_step = 11.0;
        assert_eq!(told(&r).0.said[0].weight, Weight::Warning);
    }
}
