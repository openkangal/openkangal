// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moisture and Swelling study: from its settings and loads to the engine and back.

use super::{elastic, given, largest, of_bodies, on_each, Solved};
use crate::analysis::{FieldValues, FormValues, Settings, Weight, MOISTURE};
use crate::analysis_fields::Step;
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use crate::forms::sought::settings;
use kangal_analysis::coupled::{compute_moisture, MoistureCase, MoistureResult, Soaks};
use kangal_analysis::Watch;

pub(super) struct MoistureEngine;

const PERCENT: f64 = 1e-2;
/// kJ/(mol K).
const GAS: f64 = 8.314_462_6e-3;

/// How a body takes moisture up at `kelvin`.
fn soaks(s: &Settings, kelvin: f64) -> Soaks {
    let colder = 1.0 / kelvin - 1.0 / s.get("measured_at");
    Soaks {
        spreads: s.get("spreads") * (-s.get("activation") / GAS * colder).exp(),
        most: PERCENT * s.get("most"),
        swells: s.get("swells"),
    }
}

/// The names of the bodies, and the most each takes, as a share.
fn told(r: &MoistureResult, bodies: &[(&str, f64)]) -> (FormValues, Vec<Step>) {
    let lines = bodies.iter().enumerate().filter(|(_, b)| b.1 > 0.0);
    let lines = lines.map(|(b, (name, _))| {
        let points = r.taken.iter().map(|(t, of)| [*t, of[b] / PERCENT]);
        ((*name).to_owned(), points.collect())
    });
    let end: &[f64] = r.taken.last().map_or(&[], |(_, of)| &of[..]);
    let rows = bodies.iter().zip(end).map(|((name, most), mean)| {
        let part = if *most > 0.0 { mean / most } else { 0.0 };
        vec![
            (*name).to_owned().into(),
            (mean / PERCENT).into(),
            (part / PERCENT).into(),
        ]
    });
    let moments = r.moments.iter().map(|m| {
        let moved = largest(m.moved.iter().map(|u| u.length()));
        let stress = largest(m.von_mises.iter().copied());
        (m.time, stress, moved)
    });
    let moments: Vec<(f64, f64, f64)> = moments.collect();
    let worst = (moments.iter().enumerate())
        .max_by(|a, b| a.1 .1.total_cmp(&b.1 .1))
        .map_or(0, |(n, _)| n);
    let mut out = FormValues::of(&MOISTURE)
        .number("taken", largest(end.iter().map(|m| m / PERCENT)))
        .number("stress", largest(moments.iter().map(|m| m.1)))
        .number("moved", largest(moments.iter().map(|m| m.2)))
        .table(
            "moments",
            (moments.iter())
                .map(|m| vec![m.0.into(), m.1.into(), m.2.into()])
                .collect(),
        )
        .table("bodies", rows.collect())
        .chart("taken", lines.collect())
        .first_shown(worst);
    if moments.len() > 1 && worst + 1 < moments.len() {
        let text = format!(
            "The stress is largest at {:.3e} s, on the way, not at the end.",
            moments[worst].0
        );
        out = out.say(Weight::Note, text);
    }
    let dry: Vec<&str> = bodies.iter().filter(|b| b.1 == 0.0).map(|b| b.0).collect();
    if !dry.is_empty() {
        let text = format!(
            "Without Moisture Values, taken as tight: {}.",
            dry.join(", ")
        );
        out = out.say(Weight::Note, text);
    }
    out = out.say(
        Weight::Note,
        "The bodies stay as stiff as they are dry, and they do not creep: real stresses are \
         mostly lower.",
    );
    let share = MOISTURE.fields[0];
    let steps = r.moments.iter().map(|m| {
        let percent = m.share.iter().map(|s| s / PERCENT).collect();
        Step {
            at: m.time,
            displacement: m.moved.clone(),
            von_mises: m.von_mises.clone(),
            stress: m.stress.clone(),
            forms: vec![FieldValues::plain(share, percent)],
            ..Step::default()
        }
    });
    (out, steps.collect())
}

impl OnBodies for MoistureEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = settings(job, &MOISTURE)?;
        let kelvin = job.kelvin();
        let own = of_bodies(job, bodies, MOISTURE.loads[1])?;
        let own = own.iter().map(|s| match s {
            Some(s) => soaks(s, kelvin),
            None => Soaks::NOTHING,
        });
        let wet = given(job, bodies, MOISTURE.loads[0]).into_iter();
        let case = MoistureCase {
            bodies: on_each(job, bodies)?,
            soaks: own.collect(),
            elastic: bodies.iter().map(elastic).collect::<Result<_, _>>()?,
            start: PERCENT * s.get("start"),
            wet: wet
                .map(|(_, s, on)| (on, PERCENT * s.get("full")))
                .collect(),
            end: s.get("end"),
            steps: s.count("steps"),
            shown: s.count("pictures"),
        };
        let r = compute_moisture(&case, watch)?;
        let names = bodies.iter().zip(&case.soaks);
        let names: Vec<(&str, f64)> = names.map(|(b, s)| (b.name, s.most)).collect();
        let (values, steps) = told(&r, &names);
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
    use crate::analysis::Filled;
    use glam::DVec3;
    use kangal_analysis::coupled::MoistureMoment;

    #[test]
    fn it_spreads_faster_when_it_is_warm() {
        let usual = Filled::usual(MOISTURE.loads[1]);
        let own = soaks(&usual.settings, 350.0);
        assert_eq!((own.spreads, own.most), (1e-6, 0.01));
        let warm = usual.with("activation", 50.0).unwrap();
        // exp(50 / 0.0083144626 * (1/296.15 - 1/350))
        let times = soaks(&warm.settings, 350.0).spreads / 1e-6;
        assert!((times / 22.75 - 1.0).abs() < 0.01, "{times}");
    }

    #[test]
    fn the_worst_moment_is_shown_first() {
        let moment = |time, stress| MoistureMoment {
            time,
            von_mises: vec![stress],
            moved: vec![DVec3::X],
            ..MoistureMoment::default()
        };
        let r = MoistureResult {
            moments: vec![moment(1.0, 5.0), moment(2.0, 3.0)],
            taken: vec![(0.0, vec![0.0, 0.0]), (2.0, vec![0.005, 0.0])],
            ..MoistureResult::default()
        };
        let (v, steps) = told(&r, &[("Plastic", 0.01), ("Metal", 0.0)]);
        assert!(v.fits(&MOISTURE) && steps.len() == 2);
        assert_eq!((v.numbers["taken"][0], v.numbers["stress"][0]), (0.5, 5.0));
        assert_eq!(v.charts["taken"].len(), 1);
        assert!(v.said[0].text.contains("on the way"));
        assert!(v.said[1].text.contains("Metal"));
    }
}
