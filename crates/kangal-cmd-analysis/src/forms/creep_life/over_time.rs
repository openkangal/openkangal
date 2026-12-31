// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads and temperatures over the hours of a run: they stand still, or come
//! from a table or from the moments of another study.

use super::outcome::Whole;
use super::GONE;
use crate::analysis::creep_life::COURSE_OF_HEAT;
use crate::analysis::{Settings, StudyKind};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::engines::fatigue::part_of;
use crate::engines::{Fed, Job};
use kangal_analysis::fatigue::creep::{Course, Moment, Temperature, Warmth};
use kangal_analysis::AnalysisError;
use std::ops::Range;

/// s.
const HOUR: f64 = 3600.0;

/// The stresses of each case at every node of the body.
type Fields<'a> = Vec<&'a [[f64; 6]]>;

pub(super) struct OverTime<'a> {
    fields: Fields<'a>,
    pub(super) moments: Vec<Moment>,
    warmth: Vec<Warmth<'a>>,
    pub(super) hours: f64,
    /// The stresses of a case that yields are taken so many times.
    pub(super) scales_yielding: bool,
}

fn refuse<T>(text: String) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(text))
}

fn name<'a>(job: &'a Job, fed: &Fed) -> &'a str {
    job.a.study(fed.input.from).map_or("", |s| s.name.as_str())
}

/// The states of a nonlinear case with their hours.
fn states<'a>(job: &Job, fed: &'a Fed) -> Result<(Fields<'a>, Vec<Moment>), AnalysisError> {
    let kind = job.a.study(fed.input.from).map(|s| s.kind);
    let Some(StudyKind::Nonlinear(loading)) = kind else {
        return refuse(format!(
            "{} has no moments of its own: say that the loads stand still or give a table",
            name(job, fed)
        ));
    };
    let (steps, states) = (&fed.fields.steps, loading.states());
    if steps.len() != states.len() {
        return refuse(format!(
            "{} did not get to the end of its loads, so its moments have no times",
            name(job, fed)
        ));
    }
    let mut hours = 0.0;
    let mut moments = Vec::new();
    for (i, state) in states.iter().enumerate() {
        hours += state.hours;
        let mut factors = vec![0.0; states.len()];
        factors[i] = fed.input.factor;
        moments.push(Moment { hours, factors });
    }
    let fields = steps.iter().map(|s| s.stress.as_slice()).collect();
    Ok((fields, moments))
}

/// The stresses of a case under its full loads.
fn full<'a>(fed: &'a Fed) -> Result<Fields<'a>, AnalysisError> {
    // A nonlinear case has more than one state; the last with the most load.
    let steps = fed.fields.steps.iter();
    let most = steps.max_by(|a, b| a.at.total_cmp(&b.at)).ok_or(GONE)?;
    Ok(vec![most.stress.as_slice()])
}

fn warmth<'a>(
    job: &'a Job,
    fed: &Fed,
    settings: &Settings,
) -> Result<Vec<Warmth<'a>>, AnalysisError> {
    let even = |hours, kelvin| Warmth {
        hours,
        temperature: Temperature::Even(kelvin),
    };
    match settings.chosen("heat") {
        "even" => return Ok(vec![even(0.0, settings.get("temperature"))]),
        "table" => {
            let table = job.study.course("heat").iter();
            return Ok(table.map(|p| even(p[0], p[1] + ZERO_CELSIUS)).collect());
        }
        _ => {}
    }
    let Some(heat) = job.fed.iter().find(|f| f.input.what == COURSE_OF_HEAT) else {
        return refuse("no study of heat is chosen to take the temperatures from".into());
    };
    if heat.fields.skin.nodes != fed.fields.skin.nodes {
        return refuse(format!(
            "{} was computed on another mesh than {}: give both the same mesh, without refining it",
            name(job, heat),
            name(job, fed)
        ));
    }
    let steps = heat.fields.steps.iter();
    let own = steps.map(|s| Warmth {
        hours: s.at / HOUR,
        temperature: Temperature::Field(&s.temperature),
    });
    Ok(own.collect())
}

impl<'a> OverTime<'a> {
    pub(super) fn of(
        job: &'a Job,
        fed: &'a Fed,
        settings: &Settings,
    ) -> Result<OverTime<'a>, AnalysisError> {
        let factor = fed.input.factor;
        let at = |hours, factor| Moment {
            hours,
            factors: vec![factor],
        };
        let mut hours = settings.get("hours");
        let loads = settings.chosen("loads");
        let (fields, moments) = match loads {
            "steady" => (full(fed)?, vec![at(0.0, factor)]),
            "table" => {
                let table = job.study.course("loads");
                hours = table.last().map_or(hours, |p| p[0]);
                let moments = table.iter().map(|p| at(p[0], p[1] * factor));
                (full(fed)?, moments.collect())
            }
            _ => states(job, fed)?,
        };
        let yields = fed.solution.as_static().is_none();
        Ok(OverTime {
            fields,
            moments,
            warmth: warmth(job, fed, settings)?,
            hours,
            scales_yielding: yields && (factor != 1.0 || loads == "table"),
        })
    }

    /// Stresses and temperatures at the nodes of one body.
    pub(super) fn of_body(
        &self,
        nodes: &Range<usize>,
    ) -> Result<(Fields<'a>, Vec<Warmth<'a>>), AnalysisError> {
        let fields = self.fields.iter().map(|f| part_of(*f, nodes));
        let own = |w: &Warmth<'a>| -> Result<Warmth<'a>, AnalysisError> {
            let temperature = match w.temperature {
                Temperature::Even(t) => Temperature::Even(t),
                Temperature::Field(f) => Temperature::Field(f.get(nodes.clone()).ok_or(GONE)?),
            };
            Ok(Warmth {
                hours: w.hours,
                temperature,
            })
        };
        let warmth: Result<Vec<_>, AnalysisError> = self.warmth.iter().map(own).collect();
        Ok((fields.collect::<Result<Vec<_>, AnalysisError>>()?, warmth?))
    }

    /// The coldest and the hottest temperature of a body in the run, K.
    pub(super) fn range(&self, warmth: &[Warmth]) -> [f64; 2] {
        let mut out = [f64::INFINITY, 0.0];
        // The first one stands from the start on, however late it is given.
        let in_run = |(i, w): &(usize, &Warmth)| *i == 0 || w.hours <= self.hours;
        for (_, w) in warmth.iter().enumerate().filter(in_run) {
            let own = match w.temperature {
                Temperature::Even(t) => [t, t],
                Temperature::Field(f) => {
                    let least = f.iter().copied().fold(f64::INFINITY, f64::min);
                    [least, f.iter().copied().fold(0.0, kangal_field::larger)]
                }
            };
            out = [out[0].min(own[0]), kangal_field::larger(out[1], own[1])];
        }
        out
    }

    /// The largest stress and temperature of the run at each node, for the
    /// pictures.
    pub(super) fn largest(&self, course: &Course, whole: &mut Whole) {
        for node in 0..course.nodes() {
            let mut stress = 0.0f64;
            for m in course.moments.iter().filter(|m| m.hours <= course.hours) {
                let mut own = course.constant.map_or([0.0; 6], |c| c[node]);
                for (field, factor) in course.fields.iter().zip(&m.factors) {
                    for (o, v) in own.iter_mut().zip(&field[node]) {
                        *o += factor * v;
                    }
                }
                stress = kangal_field::larger(stress, kangal_post::von_mises(&own));
            }
            let at = |w: &Warmth| match w.temperature {
                Temperature::Even(t) => t,
                Temperature::Field(f) => f[node],
            };
            let warm = course.warmth.iter().map(at).fold(0.0, kangal_field::larger);
            whole.stress.push(stress);
            whole.temperature.push(warm);
        }
    }
}
