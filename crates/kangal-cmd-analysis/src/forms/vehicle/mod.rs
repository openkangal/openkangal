// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vehicle over a Course (docs/design/vehicles.md): what it asks for and gives
//! is `kangal_model::analysis::VEHICLE`; it is computed by `kangal-vehicle` in
//! SI units.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Settings, Study, Values};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_vehicle::{over, Asked, Battery, Drive, Engine, Road, Source};

/// mm in a m, and mm² in a m².
const MILLI: f64 = 1e-3;
const KM_H: f64 = 1.0 / 3.6;

struct VehicleEngine;

/// The settings in SI units.
fn asked(s: &Settings) -> Asked {
    let [mass, turning, slope] = ["mass", "turning", "slope"].map(|id| s.get(id));
    let road = match s.chosen("road") {
        "coasted" => Road {
            rolling: s.get("held"),
            by_speed: s.get("by_speed"),
            by_square: s.get("by_square"),
            ..Road::new([mass, turning], 0.0, slope, [0.0, 0.0], 0.0)
        },
        _ => Road::new(
            [mass, turning],
            s.get("rolling"),
            slope,
            [MILLI * MILLI * s.get("area"), s.get("air")],
            MILLI * s.get("wind"),
        ),
    };
    let limit = |id: &str| Some(s.get(id)).filter(|v| *v > 0.0);
    let battery = Battery {
        voltage: s.get("voltage"),
        resistance: s.get("resistance"),
    };
    let engine = Engine {
        idle: s.get("idle"),
        by_power: s.get("by_power"),
        // From W for each kW².
        by_square: 1e-6 * s.get("bent"),
        rests: s.is_on("rests"),
    };
    let source = match s.chosen("source") {
        "engine" => Source::Engine(engine),
        "both" => Source::Both(battery, engine),
        _ => Source::Battery(battery),
    };
    Asked {
        road,
        drive: Drive {
            through: s.get("through"),
            back: s.get("back"),
            most_power: limit("most_power"),
            most_force: limit("most_force"),
            others: s.get("others"),
        },
        source,
    }
}

impl OnBodies for VehicleEngine {
    fn stages(&self, _study: &Study) -> usize {
        1
    }

    fn compute(&self, job: &Job, _bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let form = job.study.kind.form();
        let form = form.ok_or(AnalysisError::BadInput("the settings of the vehicle"))?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let s = &form.settings;
        let unit = if s.chosen("unit") == "m_s" { 1.0 } else { KM_H };
        let course: Vec<[f64; 2]> = job
            .study
            .curve
            .iter()
            .map(|[t, v]| [*t, unit * v])
            .collect();
        let asked = asked(s);
        let ran = over(&course, &asked).map_err(|e| AnalysisError::Condition(e.to_string()))?;
        let coasts = asked.road.coasted(MILLI * s.get("coast_from"));
        Ok(Computed {
            values: Values::Form(outcome::values(&ran, &asked, coasts, unit)),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}
