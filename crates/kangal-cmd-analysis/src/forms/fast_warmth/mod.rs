// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fast Warmth study (docs/design/fast-models.md, "Warmth"): the network of a
//! body fitted to one run over time, tested, and run over any course of the
//! power. Nothing is solved again.

mod taught;
mod window;

pub(super) use window::WINDOW;

use super::on_voxels::refuse;
use crate::analysis::{
    FormCell, FormValues, Settings, Values, Weight, FAST_WARMTH, TAUGHT, TESTED,
};
use crate::analysis_fields::{Fields, Step};
use crate::command::number_text;
use crate::engines::{Computed, Job, Outcome, Parts};
use kangal_analysis::AnalysisError;
use kangal_fast::{ladder, NoWarmth, Warmth};
use taught::Heated;

/// More pulses than this are no picture any more.
const MOST_PULSES: f64 = 2000.0;
/// Moments of the drawn course of the warmest place.
const DRAWN: usize = 400;
/// The run it learns from has settled when so much of the whole rise is there.
const SETTLED: f64 = 0.95;

/// The course asked for, as times the taught power, and how long.
struct Asked {
    power: Vec<[f64; 2]>,
    length: f64,
}

impl Asked {
    fn of(job: &Job, s: &Settings, taught: f64) -> Result<Asked, AnalysisError> {
        let times = s.get("times");
        let length = match s.get("length") {
            l if l > 0.0 => l,
            _ => taught,
        };
        let power = match s.chosen("power") {
            "table" => {
                let course = job.study.course("power");
                let last = course.last();
                let last = last.ok_or(AnalysisError::BadInput("the table of the power"))?;
                return Ok(Asked {
                    power: course.to_vec(),
                    length: last[0],
                });
            }
            "pulses" => {
                let (on, off) = (s.get("on"), s.get("off"));
                let count = length / (on + off);
                if count > MOST_PULSES {
                    return Err(refuse(format!(
                        "{count:.0} pulses are too many: look at a shorter time, or give the mean \
                         power"
                    )));
                }
                let pulse = |n: usize| {
                    let from = n as f64 * (on + off);
                    [
                        [from, times],
                        [from + on, times],
                        [from + on, 0.0],
                        [from + on + off, 0.0],
                    ]
                };
                (0..=count as usize).flat_map(pulse).collect()
            }
            _ => vec![[0.0, times]],
        };
        Ok(Asked { power, length })
    }

    /// Evenly `count` moments up to the end.
    fn even(&self, count: usize) -> Vec<f64> {
        let part = |i: usize| self.length * i as f64 / count as f64;
        (1..=count).map(part).collect()
    }

    /// The moments a course is drawn at: evenly, and at every bend.
    fn drawn(&self) -> Vec<f64> {
        let mut out = self.even(DRAWN);
        let bends = self.power.iter().map(|p| p[0]);
        out.extend(bends.filter(|t| *t > 0.0 && *t < self.length));
        out.sort_by(f64::total_cmp);
        out.dedup();
        out
    }
}

/// How far the model is off, each as a part of the largest rise.
struct Errors {
    /// At the moments it learned from, and at those left out.
    own: f64,
    left_out: Option<f64>,
    /// Against the other run.
    tested: Option<f64>,
}

impl Errors {
    fn told(&self) -> f64 {
        let all = [Some(self.own), self.left_out, self.tested];
        all.into_iter().flatten().fold(0.0, kangal_field::larger)
    }
}

fn percent(part: f64) -> String {
    number_text(100.0 * part, 2)
}

fn say_errors(mut out: FormValues, errors: &Errors, wished: f64) -> FormValues {
    let told = errors.told();
    let mut text = format!(
        "Told error {} % of the largest rise: {} % at the moments it learned from",
        percent(told),
        percent(errors.own)
    );
    if let Some(e) = errors.left_out {
        text += &format!(
            ", {} % at every second moment when they are left out",
            percent(e)
        );
    }
    if let Some(e) = errors.tested {
        text += &format!(", {} % against the run it was tested with", percent(e));
    }
    // Also when it is no number.
    let is_good = told <= wished;
    out = match is_good {
        true => out.say(Weight::Good, text + "."),
        false => out.say(
            Weight::Critical,
            text + ". That is more than wished: do not use it. Let the run keep more moments, \
                    look for what does not grow with the power, or allow more.",
        ),
    };
    match errors.tested {
        Some(_) => out,
        None => out.say(
            Weight::Warning,
            "Not tested with another run. Compute the case at half the power, or with a power \
             that changes, and choose it as the test: only that shows whether the warmth grows \
             evenly with the power.",
        ),
    }
}

fn compute(job: &Job) -> Outcome {
    let form = job.study.kind.form().filter(|f| f.of.id == FAST_WARMTH.id);
    let form = form.ok_or(AnalysisError::BadInput("the settings of the fast model"))?;
    let settings = &form.settings;
    let of = |what: &str| job.fed.iter().find(|f| f.input.what == what);
    let fed = of(TAUGHT).ok_or(AnalysisError::BadInput("the run it learns from"))?;
    let taught = Heated::of(job, fed)?;
    taught.is_steady()?;
    let wished = 0.01 * settings.get("wished");
    let model = Warmth::teach(&taught.at, &taught.rises, wished).map_err(|e| {
        refuse(match e {
            NoWarmth::TooFew(least) => format!(
                "{} keeps {} moments and at least {least} are needed: let it keep 40",
                taught.study.name,
                taught.at.len()
            ),
            NoWarmth::NoRise => format!("the part gets no warmer in {}", taught.study.name),
        })
    })?;
    let tested = match of(TESTED).filter(|t| t.input.from != fed.input.from) {
        None => None,
        Some(other) => {
            let run = Heated::of(job, other)?;
            if other.fields.skin.nodes != fed.fields.skin.nodes {
                return Err(refuse(format!(
                    "{} was computed on another mesh than {}",
                    run.study.name, taught.study.name
                )));
            }
            let times = run.times(&taught)?;
            Some((model.misses(&times, &run.at, &run.rises), run, times))
        }
    };
    let errors = Errors {
        own: model.misses(&[[0.0, 1.0]], &taught.at, &taught.rises),
        left_out: Warmth::left_out(&taught.at, &taught.rises, wished),
        tested: tested.as_ref().map(|t| t.0),
    };
    let end = taught.at.last().copied().unwrap_or(0.0);
    let asked = Asked::of(job, settings, end)?;
    let kelvin = |rise: f64| taught.start + rise;

    // The warmest place, close by; every place at the moments of the pictures.
    let drawn = asked.drawn();
    let course = model.network.course(&asked.power, &drawn);
    let warmest = drawn.iter().zip(&course).map(|(t, r)| [*t, kelvin(*r)]);
    let mut line: Vec<[f64; 2]> = vec![[0.0, taught.start]];
    line.extend(warmest);
    let moments = asked.even(settings.count("moments"));
    let rises = model.rises(&asked.power, &moments);
    let mut highest = line[0];
    let highest_of = |r: &Vec<f64>| r.iter().copied().fold(f64::MIN, f64::max);
    let of_places = moments
        .iter()
        .zip(&rises)
        .map(|(t, r)| [*t, kelvin(highest_of(r))]);
    for p in line.iter().copied().chain(of_places) {
        if p[1] > highest[1] {
            highest = p;
        }
    }

    let network = &model.network;
    // In K/W and J/K when the power is known, else for the taught power.
    let power = taught.power.unwrap_or(1.0);
    let rows = network.resistance.iter().zip(&network.time);
    let rows = rows.map(|(r, tau)| -> Vec<FormCell> {
        vec![(*tau).into(), (r / power).into(), (tau * power / r).into()]
    });
    let rungs = ladder(network).unwrap_or_default();
    let rungs = rungs.iter().map(|r| {
        let store: FormCell = (r.store * power).into();
        vec![store, (r.resistance / power).into()]
    });
    let mut own = vec![(taught.study.name.clone(), of_run(&taught, model.warmest))];
    let start = [0.0, taught.start];
    let fitted = taught.at.iter().map(|t| [*t, kelvin(network.rise(*t))]);
    own.push((
        "Fast model".to_owned(),
        std::iter::once(start).chain(fitted).collect(),
    ));
    if let Some((_, run, times)) = &tested {
        own.push((run.study.name.clone(), of_run(run, model.warmest)));
        let found = network.course(times, &run.at);
        let points = run.at.iter().zip(found).map(|(t, r)| [*t, kelvin(r)]);
        own.push((
            format!("Fast model of {}", run.study.name),
            std::iter::once(start).chain(points).collect(),
        ));
    }
    let slowest = network.time.last().copied().unwrap_or(0.0);
    let mut values = FormValues::of(&FAST_WARMTH)
        .number("highest", highest[1])
        .number("highest_at", highest[0])
        .number("slowest", slowest)
        .number("error", 100.0 * errors.told())
        .table("network", rows.collect())
        .table("ladder", rungs.collect())
        .chart("course", vec![("Warmest place".to_owned(), line)])
        .chart("taught", own);
    if taught.power.is_some() {
        values = values
            .number("resistance", network.whole() / power)
            .number("power", power);
    }
    values = say_errors(values, &errors, wished);
    let reached = network.rise(end) / network.whole();
    if reached < SETTLED {
        values = values.say(
            Weight::Warning,
            format!(
                "{} ended at {} % of the rise it would reach: what comes later than {end:.4} s is \
                 a guess. Let it run longer.",
                taught.study.name,
                percent(reached)
            ),
        );
    }
    let first = taught.at.first().copied().unwrap_or(0.0);
    if settings.chosen("power") == "pulses" && settings.get("on") < first {
        values = values.say(
            Weight::Warning,
            format!(
                "The pulses are shorter than the first moment it learned from, {first:.4} s: their \
                 peaks are a guess. Compute a short run with a close start for them."
            ),
        );
    }
    if !taught.bent.is_empty() {
        values = values.say(
            Weight::Warning,
            format!(
                "{} cools the more the warmer the part is, so the warmth does not grow evenly with \
                 the power: teach near the power you ask for.",
                taught.bent.join(", ")
            ),
        );
    }
    let values = values.say(
        Weight::Note,
        format!(
            "It holds for the cooling, the materials and the contacts of {} only. With another \
             flow it is wrong by far: teach it anew.",
            taught.study.name
        ),
    );
    let steps = moments.iter().zip(rises).map(|(t, r)| Step {
        at: *t,
        temperature: r.into_iter().map(kelvin).collect(),
        ..Step::default()
    });
    Ok(Computed {
        values: Values::Form(values),
        elements: fed.solution.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: fed.solution.bodies.clone(),
            ..Parts::default()
        },
        fields: Fields {
            skin: fed.fields.skin.clone(),
            steps: steps.collect(),
        },
    })
}

/// The temperature of place `n` over the time of a run.
fn of_run(run: &Heated, n: usize) -> Vec<[f64; 2]> {
    let points = run.at.iter().zip(&run.rises);
    let points = points.map(|(t, r)| [*t, run.start + r[n]]);
    std::iter::once([0.0, run.start]).chain(points).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worst_of_all_tests_is_told() {
        let errors = Errors {
            own: 0.002,
            left_out: Some(0.01),
            tested: Some(0.07),
        };
        assert_eq!(errors.told(), 0.07);
        let v = say_errors(FormValues::of(&FAST_WARMTH), &errors, 0.02);
        assert_eq!(v.said.len(), 1);
        assert_eq!(v.said[0].weight, Weight::Critical);
        let untested = Errors {
            tested: None,
            ..errors
        };
        let v = say_errors(FormValues::of(&FAST_WARMTH), &untested, 0.02);
        assert_eq!(v.said[0].weight, Weight::Good);
        assert_eq!(v.said[1].weight, Weight::Warning);
    }

    #[test]
    fn a_course_is_drawn_at_every_bend() {
        let asked = Asked {
            power: vec![[0.0, 1.0], [0.333, 1.0], [0.333, 0.0], [9.0, 0.0]],
            length: 4.0,
        };
        let at = asked.drawn();
        assert_eq!(at.len(), DRAWN + 1);
        assert!(at.contains(&0.333) && at.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(asked.even(2), [2.0, 4.0]);
    }
}
