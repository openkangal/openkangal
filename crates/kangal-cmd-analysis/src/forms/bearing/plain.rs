// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plain Bearing study: the shaft on its oil film at every speed.

use super::support::support;
use super::{computed, failed, row, settings, Speeds};
use crate::analysis::{FormValues, Line, Settings, Weight, PLAIN_BEARING, SPEEDS};
use crate::engines::rotor::per_minute;
use crate::engines::{Job, Outcome};
use kangal_analysis::AnalysisError;
use kangal_bearing::{Answer, BearingError, Bush, Inlet, Outline, Plain, PlainState, Warming};

/// t/mm³.
const OIL: f64 = 8.6e-10;
/// mPa·s in N·s/mm².
const VISCOUS: f64 = 1e-9;
const ZERO: f64 = 273.15;
/// The width over the diameter up to which the closed formulas are taken: there
/// they promise 8 % too much with the shaft 0.6 off the middle.
const SHORT: f64 = 0.25;
/// Further off the middle they promise far more than that.
const FAR: f64 = 0.7;
/// Shaft and bush of steel, MPa: how much they give under the film.
const STEEL: f64 = 206_000.0;
/// They may give by this part of the thinnest film.
const GIVES: f64 = 0.25;

/// What the study works out the film with.
enum Method {
    Short(Plain),
    Film(Bush),
    Warm(Bush, Warming),
}

impl Method {
    fn of(s: &Settings) -> Result<Method, AnalysisError> {
        let size = Plain {
            diameter: s.get("diameter"),
            width: s.get("width"),
            gap: s.get("gap"),
            viscosity: s.get("viscosity"),
        };
        if s.chosen("by") == "short" {
            let wide = size.width / size.diameter;
            if wide > SHORT {
                return Err(AnalysisError::Condition(format!(
                    "the bearing is {wide:.2} times as wide as the shaft is thick: the closed \
                     formulas promise too much above {SHORT}. Take the whole film"
                )));
            }
            return Ok(Method::Short(size));
        }
        let lobes = match s.chosen("outline") {
            "two" => 2,
            "three" => 3,
            "four" => 4,
            _ => 0,
        };
        let bush = Bush {
            size,
            outline: match lobes {
                0 => Outline::Round,
                count => Outline::Lobes {
                    count,
                    preload: s.get("preload"),
                    at: s.get("lobe_at"),
                },
            },
            inlet: match s.chosen("inlet") {
                "one" => Inlet::At(s.get("inlet_at")),
                "two" => Inlet::Both(s.get("inlet_at")),
                "ring" => Inlet::Round,
                _ => Inlet::Widest,
            },
            pressure: s.get("inlet_pressure"),
            long: s.get("inlet_long"),
            fine: s.chosen("places") == "fine",
        };
        if s.chosen("oil") != "warms" {
            return Ok(Method::Film(bush));
        }
        let oil = Warming {
            thickness: [s.get("oil_cold"), s.get("oil_warm")],
            enters: s.get("enters") - ZERO,
            share: s.get("taken"),
        };
        Ok(Method::Warm(bush, oil))
    }

    /// The film, its temperature (°C) where it is worked out, and the viscosity
    /// it has.
    fn at(&self, load: f64, speed: f64) -> Result<(PlainState, Option<f64>, f64), BearingError> {
        Ok(match self {
            Method::Short(p) => (p.at(load, speed)?, None, p.viscosity),
            Method::Film(b) => (b.at(load, speed)?, None, b.size.viscosity),
            Method::Warm(b, oil) => {
                let w = b.warm(load, speed, oil)?;
                (w.state, Some(w.film), w.viscosity)
            }
        })
    }

    fn size(&self) -> &Plain {
        match self {
            Method::Short(p) => p,
            Method::Film(b) | Method::Warm(b, _) => &b.size,
        }
    }
}

struct At {
    speed: f64,
    state: PlainState,
    /// °C.
    film: Option<f64>,
    /// mPa·s.
    viscosity: f64,
    /// With its soft support.
    answer: Answer,
}

pub(super) fn compute(job: &Job) -> Outcome {
    let s = settings(job, &PLAIN_BEARING)?;
    let method = Method::of(&s)?;
    let (load, support) = (s.get("load"), support(job)?);
    let speeds = Speeds::of(&s);
    let mut all = Vec::with_capacity(speeds.all.len());
    let mut without = 0;
    // At rest it has no film.
    for (i, speed) in speeds.all.iter().copied().enumerate().skip(1) {
        if !job.telling.part(i as f64 / speeds.all.len() as f64, 1) {
            return Err(AnalysisError::Stopped);
        }
        let (state, film, viscosity) =
            match method.at(load, speed) {
                Ok(found) => found,
                // Too slow to float: the curves begin where it does.
                Err(_) if speed != speeds.running => {
                    without += 1;
                    continue;
                }
                Err(BearingError::NoBalance) => return Err(AnalysisError::Solve(
                    "no film carries the load at the running speed: it is too heavy or the shaft \
                     too slow, or the oil comes in where the film has to press"
                        .to_owned(),
                )),
                Err(e) => return Err(failed(e)),
            };
        let own = Ok(state.answer);
        let answer = support.map_or(own, |s| s.with(&state.answer, speed));
        all.push(At {
            speed,
            state,
            film,
            viscosity,
            answer: answer.map_err(failed)?,
        });
    }
    let now = all.iter().find(|a| a.speed == speeds.running);
    let now = now.ok_or(AnalysisError::BadInput("the running speed"))?;
    let mut out = values(&method, &all, now);
    if without > 0 {
        out = out.say(
            Weight::Note,
            format!("At {without} of the other speeds no film carries the load; the curves and the table leave them out."),
        );
    }
    computed(out)
}

fn values(method: &Method, all: &[At], now: &At) -> FormValues {
    let bearing = method.size();
    let line = |name: &str, of: &dyn Fn(&At) -> f64| -> Line {
        let points = all.iter().map(|a| [per_minute(a.speed), of(a)]);
        (name.to_owned(), points.collect())
    };
    let mut stiffness = vec![
        line("Along the load", &|a| a.answer.stiffness[0][0]),
        line("Across the load", &|a| a.answer.stiffness[1][1]),
        // The two that make a shaft whirl.
        line("Along, for a motion across", &|a| {
            a.answer.stiffness[0][1].abs()
        }),
        line("Across, for a motion along", &|a| {
            a.answer.stiffness[1][0].abs()
        }),
    ];
    for l in &mut stiffness {
        l.1.retain(|p| p[1] > 0.0);
    }
    let state = &now.state;
    let reynolds =
        OIL * now.speed * 0.5 * bearing.diameter * bearing.gap / (VISCOUS * now.viscosity);
    let mut out = FormValues::of(&PLAIN_BEARING)
        .number("thinnest", state.thinnest)
        .number("reach", state.reach)
        .number("behind", state.behind)
        .number("heat", state.heat)
        // N·mm to N·m.
        .number("moment", 1e-3 * state.moment)
        // mm³/s to l/min.
        .number("flow", 6e-5 * state.flow)
        .number("warmer", state.warmer)
        .number("reynolds", reynolds)
        .number("pressure", state.pressure)
        .number("viscosity", now.viscosity)
        .table(
            SPEEDS,
            all.iter().map(|a| row(a.speed, &a.answer)).collect(),
        )
        .chart("stiffness", stiffness)
        .chart(
            "damping",
            vec![
                line("Along the load", &|a| a.answer.damping[0][0]),
                line("Across the load", &|a| a.answer.damping[1][1]),
            ],
        )
        .chart(
            "thinnest",
            vec![line("Thinnest film", &|a| a.state.thinnest)],
        )
        .chart(
            "pressure",
            vec![(
                "In the middle of the width".to_owned(),
                state.around.clone(),
            )],
        )
        .chart("heat", vec![line("Heat", &|a| a.state.heat)]);
    if let Some(film) = now.film {
        out = out.number("film", film + ZERO);
    }
    say(out, method, now, reynolds)
}

fn say(mut out: FormValues, method: &Method, now: &At, reynolds: f64) -> FormValues {
    let (b, state) = (method.size(), &now.state);
    // Above it, rings of eddies form between the shaft and the bush.
    let smooth = 41.2 * (0.5 * b.diameter / b.gap).sqrt();
    if reynolds > smooth {
        out = out.say(
            Weight::Critical,
            format!(
                "The oil no longer flows smoothly (Reynolds number {reynolds:.0}, smooth up to \
                 {smooth:.0}): the film is stiffer and hotter than given here."
            ),
        );
    }
    if matches!(method, Method::Short(_)) && state.reach > FAR {
        out = out.say(
            Weight::Warning,
            format!(
                "The shaft stands {:.2} of the gap off the middle: beyond {FAR} the closed \
                 formulas promise far too much, take the whole film.",
                state.reach
            ),
        );
    }
    // The dent of a shaft pressed over half its way round.
    let dent = state.pressure * 0.5 * b.diameter / STEEL;
    if dent > GIVES * state.thinnest {
        out = out.say(
            Weight::Warning,
            format!(
                "The film presses with up to {:.0} MPa: steel gives by about {:.1} \u{b5}m under \
                 it, which is not small against the film and not reckoned with.",
                state.pressure,
                1000.0 * dent
            ),
        );
    }
    let widest = |b: &Bush| b.outline == Outline::Round && b.inlet == Inlet::Widest;
    if matches!(method, Method::Film(b) | Method::Warm(b, _) if widest(b)) {
        out = out.say(
            Weight::Note,
            "The oil is taken to come in where the gap is widest, wherever that is at a speed: \
             say where the hole or groove is to have it there.",
        );
    }
    let warmth = match now.film {
        Some(film) => format!(
            "The oil has {film:.0} \u{b0}C and {:.1} mPa\u{b7}s in the film and leaves with about \
             {:.0} \u{b0}C. One temperature stands for all of the film.",
            now.viscosity,
            2.0 * film - enters(method)
        ),
        None => format!(
            "Oil that takes all the heat gets warmer by {:.0} K on its way; the viscosity typed \
             is that of the oil in the film, not of the oil that comes in.",
            state.warmer
        ),
    };
    out.say(
        Weight::Note,
        format!(
            "The thinnest film is {:.1} \u{b5}m: it must be several times as thick as shaft and \
             bush are rough.",
            1000.0 * state.thinnest
        ),
    )
    .say(Weight::Note, warmth)
    .say(
        Weight::Note,
        "A film pushes across the motion too and can make a light, fast shaft whirl: take it \
         into a Rotor Dynamics study and look for the speed up to which it is stable.",
    )
}

/// °C of the oil that comes in.
fn enters(method: &Method) -> f64 {
    match method {
        Method::Warm(_, oil) => oil.enters,
        _ => 0.0,
    }
}
