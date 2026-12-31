// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rolling Bearing study and Plain Bearing study (docs/design/bearings.md):
//! bearings by calculation, without a body. What they ask for and give is
//! `kangal_model::analysis::{ROLLING_BEARING, PLAIN_BEARING}`; the physics is
//! `kangal-bearing`.

mod given;
mod help;
mod icons;
mod library;
mod plain;
mod rolling;
mod said;
mod support;
#[cfg(test)]
mod tests;
mod words;

pub(crate) use given::{heat_of, points_of};
pub(super) use library::SIZES;
pub(super) use words::TEXT;

use super::{load, study, Window};
use crate::analysis::{
    FormCell, FormValues, Settings, StudyForm, Values, PLAIN_BEARING, ROLLING_BEARING,
};
use crate::analysis_fields::Fields;
use crate::engines::rotor::{per_minute, per_second};
use crate::engines::{Computed, Engine, Job, Outcome, Parts};
use kangal_analysis::AnalysisError;
use kangal_bearing::{Answer, BearingError};

pub(super) static ROLLING: Window = Window {
    form: &ROLLING_BEARING,
    engine: Engine::Solutions(rolling::compute),
    entries: None,
    create: |_| study(&ROLLING_BEARING),
    loads: &[
        |_| load(ROLLING_BEARING.loads[0]),
        |_| load(ROLLING_BEARING.loads[1]),
    ],
    group: "tb_ana_bearing",
    texts: words::ROLLING,
    help: help::ROLLING,
    icons: icons::ROLLING,
};

/// Its load is made by the kind before.
pub(super) static PLAIN: Window = Window {
    form: &PLAIN_BEARING,
    engine: Engine::Solutions(plain::compute),
    entries: None,
    create: |_| study(&PLAIN_BEARING),
    loads: &[],
    group: "tb_ana_bearing",
    texts: words::PLAIN,
    help: help::PLAIN,
    icons: icons::PLAIN,
};

fn failed(e: BearingError) -> AnalysisError {
    match e {
        BearingError::BadInput(_) => AnalysisError::Condition(e.to_string()),
        BearingError::NoBalance => AnalysisError::Solve(e.to_string()),
    }
}

/// The settings of the study when it is one of `form`.
fn settings(job: &Job, form: &StudyForm) -> Result<Settings, AnalysisError> {
    let own = job.study.kind.form().filter(|f| f.of.id == form.id);
    const NONE: AnalysisError = AnalysisError::BadInput("the settings of the bearing");
    Ok(own.ok_or(NONE)?.settings)
}

/// The running speed and those of the curves, rad/s, by rising speed.
struct Speeds {
    running: f64,
    all: Vec<f64>,
}

impl Speeds {
    fn of(s: &Settings) -> Speeds {
        let running = per_second(s.get("running"));
        let most = per_second(s.get("most")).max(running);
        let steps = s.count("steps");
        let mut all: Vec<f64> = (0..=steps)
            .map(|i| most * i as f64 / steps as f64)
            // The running speed takes the place of one it nearly is.
            .filter(|v| (v - running).abs() > 1e-9 * most)
            .collect();
        all.push(running);
        all.sort_unstable_by(f64::total_cmp);
        Speeds { running, all }
    }
}

/// A row of the table a rotor reads.
fn row(speed: f64, a: &Answer) -> Vec<FormCell> {
    let values = a.stiffness.iter().chain(&a.damping).flatten().copied();
    let all = std::iter::once(per_minute(speed)).chain(values);
    all.map(FormCell::from).collect()
}

/// The numbers alone: there is nothing to draw.
fn computed(values: FormValues) -> Outcome {
    Ok(Computed {
        values: Values::Form(values),
        fields: Fields::default(),
        elements: 0,
        meshes: Vec::new(),
        parts: Parts::default(),
    })
}
