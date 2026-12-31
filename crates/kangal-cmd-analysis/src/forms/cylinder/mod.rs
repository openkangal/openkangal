// SPDX-License-Identifier: AGPL-3.0-or-later
//! Engine Cylinder (docs/design/cylinder.md): what it asks for and gives is
//! `kangal_model::analysis::CYLINDER`; it is computed by `kangal_burn::cylinder`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::flame::{fuel, read};
use crate::analysis::{Settings, Study, Values};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_burn::cylinder::{
    knock, run, waits, Breathing, Charge, Crank, Cylinder, Fire, Knock, Over, Ran, Valve, Waits,
    Walls, Zones, STEP,
};
use kangal_burn::{BurnError, Feed};
use std::f64::consts::PI;

/// m in a mm, Pa in a MPa, and a percent.
const MM: f64 = 1e-3;
const MPA: f64 = 1e6;
const PERCENT: f64 = 0.01;
/// The law of the walls is looked at so many times as strong too.
const DOUBTED: [f64; 2] = [0.7, 1.3];

struct CylinderEngine;

/// What came out.
struct Found {
    asked: Cylinder,
    count: f64,
    ran: Ran,
    /// With the law of the walls so many times as strong.
    doubted: Vec<(f64, Ran)>,
    /// `Err`: the gas never gets warm enough to ask.
    knock: Option<Result<Knock, ()>>,
    /// Less air than the fuel needs.
    rich: bool,
}

fn why(e: BurnError) -> AnalysisError {
    match e {
        BurnError::Stopped => AnalysisError::Stopped,
        e => AnalysisError::Condition(e.to_string()),
    }
}

fn valve(s: &Settings, [across, lift, opens, closes, counts]: [&str; 5]) -> Valve {
    Valve {
        across: MM * s.get(across),
        lift: MM * s.get(lift),
        opens: s.get(opens),
        closes: s.get(closes),
        counts: s.get(counts),
    }
}

/// The settings in SI units.
fn asked(s: &Settings) -> Result<Cylinder, BurnError> {
    let burns = s.is_on("burns");
    let fire = Fire {
        from: s.get("fire_from"),
        lasts: s.get("fire_lasts"),
        bend: [s.get("fire_a"), s.get("fire_m")],
        second: s.is_on("second").then(|| {
            [
                PERCENT * s.get("second_share"),
                s.get("second_from"),
                s.get("second_lasts"),
            ]
        }),
    };
    let walls = Walls {
        head: s.get("head"),
        piston: s.get("piston"),
        sleeve: s.get("sleeve"),
        times: s.get("times"),
        shut_in: Walls::SHUT_IN,
    };
    let [pressure, temperature] = [MPA * s.get("pressure"), s.get("temperature")];
    let over = match s.chosen("over") {
        "whole" => Over::Whole(Breathing {
            pressure,
            temperature,
            behind: MPA * s.get("behind"),
            intake: valve(
                s,
                ["in_across", "in_lift", "in_opens", "in_closes", "in_counts"],
            ),
            exhaust: valve(
                s,
                [
                    "out_across",
                    "out_lift",
                    "out_opens",
                    "out_closes",
                    "out_counts",
                ],
            ),
        }),
        _ => Over::Shut {
            from: s.get("shuts"),
            to: s.get("ends"),
            pressure,
            temperature,
            left: PERCENT * s.get("left"),
        },
    };
    let zones = match burns && s.chosen("zones") == "two" {
        true => Zones::Two,
        false => Zones::One,
    };
    Ok(Cylinder {
        crank: Crank {
            bore: MM * s.get("bore"),
            stroke: MM * s.get("stroke"),
            rod: MM * s.get("rod"),
            squeeze: s.get("squeeze"),
        },
        speed: s.get("speed") * PI / 30.0,
        charge: Charge::of(&Feed::new(fuel(s), s.get("air_ratio")))?,
        fire: burns.then_some(fire),
        zones,
        walls: s.is_on("walls").then_some(walls),
        over,
        nitric: zones == Zones::Two && s.is_on("nitric"),
        step: STEP,
    })
}

/// How long the gas not yet burnt waits; `None`: nobody asked, or it stays too cold.
fn waiting(
    job: &Job,
    s: &Settings,
    of: &Cylinder,
    ran: &Ran,
    go: &dyn Fn() -> bool,
) -> Result<Option<Result<Knock, ()>>, AnalysisError> {
    if of.fire.is_some() && of.zones == Zones::One {
        return Ok(None);
    }
    let own = match s.chosen("knock") {
        "law" => {
            let law = ["wait", "wait_n", "wait_b"].map(|id| s.get(id));
            if law[0] <= 0.0 {
                return Err(AnalysisError::Condition(
                    "type how long your fuel waits before it ignites by itself: there is no usual \
                     one"
                    .to_owned(),
                ));
            }
            Some(Waits::Law(law))
        }
        "scheme" if job.study.burns_by_scheme() => {
            waits(&read(job)?, &of.charge, ran, go).map_err(why)?
        }
        "scheme" => {
            return Err(AnalysisError::Condition(
                "kerosene is no gas of a file of reactions: type a law of waiting for it"
                    .to_owned(),
            ))
        }
        _ => return Ok(None),
    };
    Ok(Some(own.map(|w| knock(of, ran, &w)).ok_or(())))
}

impl OnBodies for CylinderEngine {
    fn stages(&self, _study: &Study) -> usize {
        1
    }

    fn compute(&self, job: &Job, _bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let form = job.study.kind.form();
        let form = form.ok_or(AnalysisError::BadInput("the settings of the cylinder"))?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let s = &form.settings;
        let stopped = watch.stopped;
        let go = || !stopped();
        let asked = asked(s).map_err(why)?;
        let ran = run(&asked, &go).map_err(why)?;
        let knock = waiting(job, s, &asked, &ran, &go)?;
        let mut doubted = Vec::new();
        for times in DOUBTED {
            let Some(walls) = asked.walls.filter(|w| w.times > 0.0) else {
                break;
            };
            let other = Cylinder {
                walls: Some(Walls {
                    times: times * walls.times,
                    ..walls
                }),
                nitric: false,
                ..asked
            };
            doubted.push((times, run(&other, &go).map_err(why)?));
        }
        let found = Found {
            asked,
            count: s.get("count"),
            ran,
            doubted,
            knock,
            rich: s.get("air_ratio") < 1.0,
        };
        Ok(Computed {
            values: Values::Form(found.values()),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}
