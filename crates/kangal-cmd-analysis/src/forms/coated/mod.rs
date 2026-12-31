// SPDX-License-Identifier: AGPL-3.0-or-later
//! Coated Channel (docs/design/coated-channels.md): what it asks for and gives is
//! `kangal_model::analysis::COATED`; it is computed by `kangal_burn::coated`.

mod window;

pub(super) use window::WINDOW;

use crate::analysis::{CarriedGas, FormValues, Settings, Study, Values, Weight, COATED};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_burn::coated::{coat_at_work, sticking, Coated, Passed};
use kangal_burn::BurnError;
use std::f64::consts::PI;

const MM: f64 = 1e-3;
const MM2: f64 = 1e-6;
const MPA: f64 = 1e6;
const PERCENT: f64 = 0.01;
const KILO: f64 = 1e3;
/// J/(mol K), and of air J/(kg K).
const R: f64 = 8.314_46;
const R_AIR: f64 = 287.05;
/// Above it the stream in a pipe swirls.
const SWIRLS: f64 = 2100.0;
/// Way over the way in which the stream finds its shape, `0.05 Re d`.
const SHAPED: f64 = 0.05;
/// Temperatures of the curve, K from the coldest to the hottest.
const WARMTHS: usize = 31;
const COLDEST: f64 = 300.0;
const HOTTEST: f64 = 1200.0;

struct CoatedEngine;

fn why(e: BurnError) -> AnalysisError {
    AnalysisError::Condition(e.to_string())
}

fn condition(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.to_owned())
}

fn gas(s: &Settings) -> CarriedGas {
    match s.chosen("gas") {
        "methane" => CarriedGas::Methane,
        "propane" => CarriedGas::Propane,
        "hydrogen" => CarriedGas::Hydrogen,
        "ammonia" => CarriedGas::Ammonia,
        "oxygen" => CarriedGas::Oxygen,
        _ => CarriedGas::CarbonMonoxide,
    }
}

/// The wall at `t`: how fast it takes the gas, m/s, and how much of the coat works.
fn wall(s: &Settings, t: f64) -> Result<[f64; 2], AnalysisError> {
    if s.chosen("reacts") == "sticks" {
        let part = s.get("sticks");
        if part <= 0.0 {
            return Err(condition(
                "type how much of the gas that hits the wall stays: there is no usual number",
            ));
        }
        let molar = gas(s).molar().ok_or(AnalysisError::BadInput("the gas"))?;
        return Ok([sticking(part, t, molar / KILO), 1.0]);
    }
    let known = MM * s.get("wall");
    if known <= 0.0 {
        return Err(condition(
            "type the speed at the wall of your coat: there is no usual one",
        ));
    }
    let climbs = KILO * s.get("barrier") / R * (1.0 / s.get("known_at") - 1.0 / t);
    let own = known * climbs.exp();
    if !s.is_on("coat") {
        return Ok([own, 1.0]);
    }
    let inside = MM2 * s.get("inside");
    if inside <= 0.0 {
        return Err(condition(
            "type how fast the gas spreads inside the coat, or switch its thickness off",
        ));
    }
    let works = coat_at_work(own, MM * s.get("thickness"), inside);
    Ok([own * works, works])
}

/// The channel at `t`: as much gas by mass goes through as at the temperature of the study.
fn channel(s: &Settings, t: f64) -> Result<Coated, AnalysisError> {
    let spreads = gas(s).spreads(t, MPA * s.get("pressure"));
    Ok(Coated {
        radius: 0.5 * MM * s.get("across"),
        length: MM * s.get("length"),
        speed: MM * s.get("speed") * t / s.get("temperature"),
        spreads: spreads.ok_or(AnalysisError::BadInput("the gas"))?,
        wall: wall(s, t)?[0],
    })
}

/// `ρ v d / μ` of air.
fn swirls(s: &Settings, c: &Coated) -> f64 {
    let t = s.get("temperature");
    let thick = 1.458e-6 * t.powf(1.5) / (t + 110.4);
    MPA * s.get("pressure") / (R_AIR * t) * c.speed * 2.0 * c.radius / thick
}

fn taken(passed: &Passed) -> f64 {
    (1.0 - passed.left()) / PERCENT
}

fn values(s: &Settings, stopped: fn() -> bool) -> Result<FormValues, AnalysisError> {
    let t = s.get("temperature");
    let own = channel(s, t)?;
    let re = swirls(s, &own);
    if re > SWIRLS {
        return Err(AnalysisError::Condition(format!(
            "the Reynolds number is {re:.0}: above {SWIRLS:.0} the stream swirls, which this \
             study does not know. Take narrower channels or more of them"
        )));
    }
    let passed = own.passes().map_err(why)?;
    let best = Coated {
        wall: f64::INFINITY,
        ..own
    };
    let best = best.passes().map_err(why)?;
    let way = |p: &Passed| -> Vec<[f64; 2]> {
        let left = p.course.iter().map(|[z, left]| [z / MM, left / PERCENT]);
        left.collect()
    };
    let section = PI * own.radius * own.radius * s.count("channels") as f64;
    let mut out = FormValues::of(&COATED)
        .number("taken", taken(&passed))
        .number("by_hand", (1.0 - own.left_by_hand()) / PERCENT)
        .number("most", taken(&best))
        .number("in_gas", own.in_gas() / PERCENT)
        .number("wall", own.wall / MM)
        .number("flow", section * own.speed)
        .chart(
            "along",
            vec![
                ("This coat".to_owned(), way(&passed)),
                ("One that takes all that comes".to_owned(), way(&best)),
            ],
        );
    if s.chosen("reacts") == "speed" && s.is_on("coat") {
        out = out.number("works", wall(s, t)?[1] / PERCENT);
    }
    if let Some(z) = passed.reaches(0.1) {
        out = out.number("nine_tenths", z / MM);
    }
    // By a law of the temperature alone.
    if s.chosen("reacts") == "speed" && s.get("barrier") > 0.0 {
        let mut points = Vec::with_capacity(WARMTHS);
        for i in 0..WARMTHS {
            if stopped() {
                return Err(AnalysisError::Stopped);
            }
            let t = COLDEST + (HOTTEST - COLDEST) * i as f64 / (WARMTHS - 1) as f64;
            points.push([t, taken(&channel(s, t)?.passes().map_err(why)?)]);
        }
        out = out.chart("warmth", vec![("This coat".to_owned(), points)]);
    }
    let held = own.in_gas();
    let (weight, said) = match held {
        h if h > 0.9 => (
            Weight::Note,
            "The gas hardly gets to the wall fast enough: a better coat would change little, \
             narrower or longer channels more.",
        ),
        h if h < 0.1 => (
            Weight::Note,
            "The coat holds it back: more or warmer coat helps, narrower channels do so only by \
             their larger wall.",
        ),
        _ => (
            Weight::Note,
            "Coat and stream hold it back both: each of them helps when it is made better.",
        ),
    };
    out = out.say(weight, said);
    if SHAPED * re * 2.0 * own.radius > 0.2 * own.length {
        out = out.say(
            Weight::Warning,
            "The stream needs a good part of the channel to find its shape: more is taken there \
             than this study says.",
        );
    }
    if s.chosen("reacts") == "sticks" && s.get("sticks") > 0.1 {
        out = out.say(
            Weight::Warning,
            "So large a part stays only on an empty wall. A wall that fills up takes far less, \
             which is not computed.",
        );
    }
    Ok(out.say(
        Weight::Note,
        "The gas is thin in air and takes no other with it, all channels get the same, and the \
         warmth of the reaction is not computed.",
    ))
}

impl OnBodies for CoatedEngine {
    fn stages(&self, _study: &Study) -> usize {
        1
    }

    fn compute(&self, job: &Job, _bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let form = job.study.kind.form();
        let form = form.ok_or(AnalysisError::BadInput("the settings of the channel"))?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        Ok(Computed {
            values: Values::Form(values(&form.settings, watch.stopped)?),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}
