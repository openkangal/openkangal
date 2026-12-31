// SPDX-License-Identifier: AGPL-3.0-or-later
//! The runs a Fast Warmth study stands on: what heats them, what is held
//! fixed, and their temperatures over the start.

use crate::analysis::{Item, Load, Study, StudyKind, Values};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::engines::{Fed, Job};
use crate::forms::on_voxels::refuse;
use kangal_analysis::AnalysisError;

const GONE: AnalysisError =
    AnalysisError::BadInput("the temperatures of the run it learns from: compute that one again");
/// Two shares of the power nearer than this are the same.
const SAME: f64 = 1e-6;

/// A run over time.
pub(super) struct Heated<'a> {
    pub(super) study: &'a Study,
    /// K.
    pub(super) start: f64,
    /// s, above 0.
    pub(super) at: Vec<f64>,
    /// K over the start, of every place at each moment.
    pub(super) rises: Vec<Vec<f64>>,
    /// W up to the end over its time; none: nothing said it.
    pub(super) power: Option<f64>,
    /// Something in it does not grow with the power.
    pub(super) bent: Vec<&'a str>,
}

/// The heat a load makes, whatever its unit.
fn heat_of(load: &Load) -> Option<f64> {
    match load {
        Load::HeatFlow(v) | Load::HeatFlux(v) | Load::HeatSource(v) | Load::FrictionHeat(v) => {
            Some(*v)
        }
        _ => None,
    }
}

fn heating(study: &Study) -> impl Iterator<Item = &Item<Load>> {
    study.loads.iter().filter(|l| heat_of(&l.what).is_some())
}

fn held(study: &Study) -> impl Iterator<Item = &Item<Load>> {
    study.loads.iter().filter(|l| heat_of(&l.what).is_none())
}

/// Why what is not the power cannot be part of a fast model; `start` in °C.
fn why_not(load: &Item<Load>, start: f64) -> Option<String> {
    let name = &load.name;
    let around = match &load.what {
        Load::HeatSymmetry => return None,
        Load::FixedTemperature(t) => *t,
        Load::Convection { around, .. }
        | Load::StillAir { around, .. }
        | Load::Radiation { around, .. } => *around,
        _ => {
            return Some(format!(
                "{name} is no steady cooling and no heat of a known size: a fast model takes heat \
                 flows, heat sources and coolings"
            ))
        }
    };
    if !load.over_time.is_empty() {
        return Some(format!(
            "{name} changes over time: only the power may, everything else is held as it was"
        ));
    }
    let is_start = (around - start).abs() < 1e-6;
    (!is_start).then(|| {
        format!(
            "{name} is at {around:.2} °C and the part starts at {start:.2} °C: then it warms \
             without any power. Start the run at the temperature around it"
        )
    })
}

impl<'a> Heated<'a> {
    pub(super) fn of(job: &'a Job, fed: &'a Fed) -> Result<Heated<'a>, AnalysisError> {
        let study = job.a.study(fed.input.from).ok_or(GONE)?;
        let StudyKind::HeatOverTime(span) = study.kind else {
            return Err(GONE);
        };
        if let Some(input) = study.inputs.first() {
            let from = job.a.study(input.from).map_or("", |s| s.name.as_str());
            return Err(refuse(format!(
                "{} takes something from {from}: a fast model holds only what stands in the run \
                 itself",
                study.name
            )));
        }
        if let Some(why) = held(study).find_map(|l| why_not(l, span.start)) {
            return Err(refuse(format!("{}: {why}", study.name)));
        }
        if heating(study).all(|l| heat_of(&l.what) == Some(0.0)) {
            return Err(refuse(format!(
                "nothing heats the part in {}: give it a heat flow or a heat source",
                study.name
            )));
        }
        let start = span.start + ZERO_CELSIUS;
        let places = fed.fields.skin.nodes.len();
        let steps = || fed.fields.steps.iter().filter(|s| s.at > 0.0);
        if steps().any(|s| s.temperature.len() != places) || steps().next().is_none() {
            return Err(GONE);
        }
        let bent = held(study)
            .filter(|l| matches!(l.what, Load::StillAir { .. } | Load::Radiation { .. }));
        Ok(Heated {
            start,
            at: steps().map(|s| s.at).collect(),
            rises: steps()
                .map(|s| s.temperature.iter().map(|t| t - start).collect())
                .collect(),
            power: power(study, &fed.solution.values, span.end),
            bent: bent.map(|l| l.name.as_str()).collect(),
            study,
        })
    }

    /// Is its power switched on at the start and left on?
    pub(super) fn is_steady(&self) -> Result<(), AnalysisError> {
        match heating(self.study).find(|l| !l.over_time.is_empty()) {
            None => Ok(()),
            Some(l) => Err(refuse(format!(
                "{} changes over time: the run it learns from needs a power that is switched on \
                 and stays. Use this one to test with",
                l.name
            ))),
        }
    }

    /// The power of this run over the time as times that of `taught`; the
    /// rest of both must be alike.
    pub(super) fn times(&self, taught: &Heated) -> Result<Vec<[f64; 2]>, AnalysisError> {
        let (a, b) = (taught.study, self.study);
        let alike = |a: &Item<Load>, b: &Item<Load>| {
            a.supports == b.supports && a.groups == b.groups && a.over_time == b.over_time
        };
        let is_held = held(a).count() == held(b).count()
            && held(a)
                .zip(held(b))
                .all(|(a, b)| a.what == b.what && alike(a, b));
        if !is_held || (self.start - taught.start).abs() > 1e-6 {
            return Err(refuse(format!(
                "{} is cooled otherwise than {}, or starts at another temperature: a fast model \
                 holds for the cooling it was taught at, so it cannot be tested with this one",
                b.name, a.name
            )));
        }
        if a.material != b.material {
            return Err(refuse(format!(
                "{} has another material than {}",
                b.name, a.name
            )));
        }
        let unlike = || {
            refuse(format!(
                "{} does not heat the same places in the same shares as {}",
                b.name, a.name
            ))
        };
        let mut course: Option<Vec<[f64; 2]>> = None;
        if heating(a).count() != heating(b).count() {
            return Err(unlike());
        }
        for (a, b) in heating(a).zip(heating(b)) {
            let (one, other) = (heat_of(&a.what), heat_of(&b.what));
            let (Some(one), Some(other)) = (one, other) else {
                return Err(unlike());
            };
            let is_kind = std::mem::discriminant(&a.what) == std::mem::discriminant(&b.what);
            if !is_kind || a.supports != b.supports || a.groups != b.groups {
                return Err(unlike());
            }
            if one == 0.0 {
                match other == 0.0 && b.over_time.is_empty() {
                    true => continue,
                    false => return Err(unlike()),
                }
            }
            let own: Vec<[f64; 2]> = match b.over_time.is_empty() {
                true => vec![[0.0, other / one]],
                false => b.over_time.iter().map(|p| [p[0], p[1] / one]).collect(),
            };
            let near = |known: &Vec<[f64; 2]>| {
                let both = || known.iter().zip(&own);
                known.len() == own.len()
                    && both().all(|(a, b)| a[0] == b[0] && (a[1] - b[1]).abs() < SAME)
            };
            match &course {
                Some(known) if !near(known) => return Err(unlike()),
                Some(_) => {}
                None => course = Some(own),
            }
        }
        course.ok_or_else(unlike)
    }
}

/// W, from the heat each load brought in until `end`; only of a steady power.
fn power(study: &Study, values: &Values, end: f64) -> Option<f64> {
    let Values::Heat(v) = values else { return None };
    let is_heating = |id| heating(study).any(|l| l.id == id);
    let own = v.flows.iter().filter(|f| is_heating(f.item));
    let all: f64 = own.map(|f| f.heat).sum();
    let power = all / end;
    (power.is_finite() && power != 0.0).then_some(power)
}
