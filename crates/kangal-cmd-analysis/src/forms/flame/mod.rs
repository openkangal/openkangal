// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flame study (docs/design/burning.md): a gas flame from its fuel and air
//! alone. What it asks for and gives is `kangal_model::analysis::FLAME`; what it
//! computes is in `kangal-burn`.

mod detailed;
mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Settings, Values, FLAME};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use detailed::ByScheme;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_burn::scheme::Scheme;
use kangal_burn::{
    blow_out, flame, flame_complete, flame_range, front, ignition, nitric, stirred, BurnError,
    Feed, Fuel, Steps,
};
use outcome::{AirRatio, Found};

struct FlameEngine;

/// Pa in a MPa.
const MPA: f64 = 1e6;
/// How long a gas is given to ignite, s.
const WAITED: f64 = 10.0;
/// Air ratios of the curves.
const AIR_RATIOS: usize = 33;

fn why(e: BurnError) -> AnalysisError {
    AnalysisError::Condition(e.to_string())
}

/// That of the setting `fuel`.
pub(super) fn fuel(s: &Settings) -> Fuel {
    match s.chosen("fuel") {
        "methane" => Fuel::Methane,
        "propane" => Fuel::Propane,
        "hydrogen" => Fuel::Hydrogen,
        _ => Fuel::Kerosene,
    }
}

/// The steps of the file the study holds.
pub(super) fn read(job: &Job) -> Result<Scheme, AnalysisError> {
    let own = job.study.scheme.as_ref().ok_or_else(|| {
        AnalysisError::Condition("the reactions are to come from a file: choose it".into())
    })?;
    Scheme::read(&own.text, &own.heats)
        .map_err(|e| AnalysisError::Condition(format!("{}: {e}", own.name)))
}

fn feed(s: &Settings) -> Feed {
    let oxygen = s.get("oxygen");
    Feed {
        fuel: fuel(s),
        air_ratio: s.get("air_ratio"),
        // As it usually is the rest of the air counts too.
        oxygen: (oxygen != 21.0).then_some(0.01 * oxygen),
        fuel_temperature: s.get("fuel_temperature"),
        air_temperature: s.get("air_temperature"),
        lost: 0.01 * s.get("lost"),
    }
}

/// The curves run from half the air to three times the air of the case.
fn over_air(feed: &Feed, pressure: f64) -> Vec<AirRatio> {
    let last = (AIR_RATIOS - 1) as f64;
    let end = (3.0 * feed.air_ratio).clamp(2.0, 10.0);
    (0..AIR_RATIOS)
        .filter_map(|i| {
            let ratio = 0.5 + (end - 0.5) * i as f64 / last;
            let here = Feed {
                air_ratio: ratio,
                ..*feed
            };
            Some(AirRatio {
                ratio,
                settled: flame(&here, pressure).ok()?,
                whole: flame_complete(&here, pressure).ok()?.temperature,
            })
        })
        .collect()
}

impl OnBodies for FlameEngine {
    fn compute(&self, job: &Job, _: &[BodyOf], watch: &mut Watch) -> Outcome {
        let form = job.study.kind.form().filter(|f| f.of.id == FLAME.id);
        let s = form.ok_or(AnalysisError::BadInput("the settings of the flame"))?;
        let s = s.settings;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let feed = feed(&s);
        let pressure = s.get("pressure") * MPA;
        let steps = match (feed.fuel, s.chosen("steps")) {
            (Fuel::Methane, "two") => Steps::Two,
            _ => Steps::One,
        };
        // The steps of a file take the place of those of the program.
        let scheme = job.study.burns_by_scheme().then(|| read(job)).transpose()?;
        let asked = |id| {
            let known = scheme.is_none() && matches!(feed.fuel, Fuel::Methane | Fuel::Propane);
            known && s.is_on(id)
        };
        let stay = s.get("stay");
        let settled = flame(&feed, pressure).map_err(why)?;
        let hot_stay = s.get("hot_stay");
        let found = Found {
            feed,
            power: s.get("power"),
            steps,
            settled,
            nitric: s.is_on("nitric").then(|| nitric(&settled, hot_stay)),
            hot_stay,
            whole: flame_complete(&feed, pressure).map_err(why)?.temperature,
            over_air: over_air(&feed, pressure),
            shortest: asked("stirred").then(|| blow_out(&feed, pressure, steps)),
            stirred: asked("stirred").then(|| stirred(&feed, pressure, steps, stay)),
            stay,
            ignition: asked("ignites").then(|| ignition(&feed, pressure, steps, WAITED)),
            front: s.is_on("front").then(|| front(&feed, pressure, steps)),
            range: flame_range(feed.fuel, steps),
            pressure,
        };
        let mut values = found.values();
        if let Some(scheme) = &scheme {
            let by = ByScheme {
                scheme,
                feed: &feed,
                settings: &s,
                fuel_rate: found.fuel_rate(),
                stopped: watch.stopped,
            };
            values = by.fill(values)?;
        }
        if !(watch.stage)(Stage::Stress) {
            return Err(AnalysisError::Stopped);
        }
        Ok(Computed {
            values: Values::Form(values),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}
