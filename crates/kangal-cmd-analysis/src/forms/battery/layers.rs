// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cell Layers study: a cell worked out from its electrodes.

use super::{failed, numbers, settings};
use crate::analysis::{FormCell, FormValues, Line, Settings, Weight, CELL_LAYERS};
use crate::engines::{Job, Outcome};
use kangal_analysis::AnalysisError;
use kangal_battery::layers::{as_circuit, draw, Drawn, Layers, MEASURED_AT};
use kangal_battery::{library, ZERO};

/// m in a mm, m² in a mm².
const METRE: f64 = 1e-3;
const SQUARE: f64 = 1e-6;
/// The rates told beside the one asked for.
const RATES: [f64; 4] = [0.1, 0.5, 1.0, 2.0];
const POINTS: usize = 200;
/// Up to this rate the published model was within a few hundredths of a
/// volt of the full one for such layers.
const FAST: f64 = 2.0;

fn layers(s: &Settings) -> Layers {
    let mut out = Layers::published();
    let electrode = |name: &str, e: &mut kangal_battery::layers::Electrode| {
        let of = |what: &str| s.get(&format!("{name}{what}"));
        e.thickness = METRE * of("");
        e.radius = METRE * of("_radius");
        e.active = of("_active");
        e.pores = of("_pores");
    };
    electrode("negative", &mut out.negative);
    electrode("positive", &mut out.positive);
    Layers {
        separator: [METRE * s.get("separator"), s.get("separator_pores")],
        area: SQUARE * s.get("area"),
        contacts: 1e-3 * s.get("contacts"),
        lowest: s.get("lowest"),
        highest: s.get("highest"),
        ..out
    }
}

fn thinned(d: &Drawn, of: impl Fn(&kangal_battery::layers::Point) -> [f64; 2]) -> Vec<[f64; 2]> {
    let every = d.points.len().div_ceil(POINTS).max(1);
    let last = d.points.len() - 1;
    let all = d.points.iter().enumerate();
    let some = all.filter(|(n, _)| n % every == 0 || *n == last);
    some.map(|(_, p)| of(p)).collect()
}

fn seconds(d: &Drawn) -> f64 {
    d.points.last().map_or(0.0, |p| p.time)
}

pub(super) fn compute(job: &Job) -> Outcome {
    let s = settings(job, &CELL_LAYERS)?;
    let l = layers(&s);
    let kelvin = s.get("warmth");
    let capacity = l.capacity().map_err(failed)?;
    let stopped = || crate::progress::cancelled();
    let mut rates: Vec<f64> = RATES.to_vec();
    let own = s.get("rate");
    if !rates.contains(&own) {
        rates.push(own);
    }
    rates.sort_unstable_by(f64::total_cmp);
    let mut rows: Vec<Vec<FormCell>> = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let mut asked = None;
    for (n, rate) in rates.iter().enumerate() {
        if !job.telling.part(n as f64 / (rates.len() + 1) as f64, 1) {
            return Err(AnalysisError::Stopped);
        }
        let d = match draw(&l, rate * capacity, kelvin, &stopped) {
            Ok(d) => d,
            // Beside the rate asked for a rate too fast is no error.
            Err(e) if *rate == own => return Err(failed(e)),
            Err(kangal_battery::BatteryError::Stopped) => return Err(AnalysisError::Stopped),
            Err(_) => continue,
        };
        let salt = d.points.iter().map(|p| p.salt).fold(1.0, f64::min);
        let time = seconds(&d).max(f64::MIN_POSITIVE);
        rows.push(
            [
                *rate,
                d.given,
                d.energy,
                d.mean,
                d.heat / time,
                100.0 * salt,
            ]
            .map(FormCell::from)
            .to_vec(),
        );
        lines.push((
            format!("{rate} times"),
            thinned(&d, |p| [p.given, p.voltage]),
        ));
        if *rate == own {
            asked = Some(d);
        }
    }
    let asked = asked.ok_or(AnalysisError::BadInput("the rate"))?;
    let time = seconds(&asked);
    let mut out = FormValues::of(&CELL_LAYERS)
        .number("capacity", capacity)
        .number("given", asked.given)
        .number("energy", asked.energy)
        .number("mean", asked.mean)
        .number("heat", asked.heat / time)
        .number("lasts", time)
        .table("rates", rows)
        .chart("voltage", lines);
    let charging = s.get("charging");
    if charging > 0.0 {
        let c = draw(&l, -charging * capacity, kelvin, &stopped).map_err(failed)?;
        out = out.chart(
            "negative",
            vec![(
                "while charged".to_owned(),
                thinned(&c, |p| [p.time, p.negative]),
            )],
        );
        let taken = c.given.abs();
        out = match c.plates {
            true => out.say(
                Weight::Critical,
                format!(
                    "Charged at {charging} times its capacity in an hour, the negative electrode \
                     falls below 0 V against lithium at the separator: metal can settle there, \
                     which ages the cell and can pierce the separator."
                ),
            ),
            false => out.say(
                // A charge that ends at once says little.
                if taken < 0.5 * capacity {
                    Weight::Warning
                } else {
                    Weight::Good
                },
                format!(
                    "Charged at {charging} times its capacity in an hour, the negative electrode \
                     stays above 0 V against lithium; the highest voltage ends that charge after \
                     {taken:.2} Ah."
                ),
            ),
        };
    }
    out = match as_circuit(
        &l,
        kelvin,
        library::known("power_18650").expect("it is there").cell,
    ) {
        Ok(cell) => {
            let row = |k: u32| {
                let charge = 0.05 * f64::from(k);
                let lag = &cell.lags[0];
                [
                    100.0 * charge,
                    kelvin - ZERO,
                    cell.open.at(charge),
                    1e3 * cell.series.at(charge, kelvin),
                    1e3 * lag.resistance.at(charge, kelvin),
                    lag.time.at(charge, kelvin),
                    0.0,
                ]
                .map(FormCell::from)
                .to_vec()
            };
            out.table("circuit", (0..=20).map(row).collect())
        }
        Err(e) => out.say(Weight::Note, format!("No equivalent circuit: {e}.")),
    };
    numbers(notes(out, own, kelvin, &asked, capacity))
}

fn notes(mut out: FormValues, rate: f64, kelvin: f64, d: &Drawn, capacity: f64) -> FormValues {
    out = out.say(
        Weight::Note,
        format!(
            "At {rate} times its capacity in an hour it gives {:.2} Ah of the {capacity:.2} Ah it \
             holds.",
            d.given
        ),
    );
    if !d.whole {
        out = out.say(
            Weight::Warning,
            "The electrolyte in one electrode runs out of salt before the lowest voltage: the \
             model ends there, a real cell goes on a little with part of its electrode.",
        );
    } else if rate > FAST {
        out = out.say(
            Weight::Warning,
            format!(
                "Above {FAST} times the capacity in an hour the particles of an electrode no \
                 longer work alike, which the model takes for granted: it promises too much."
            ),
        );
    }
    if (kelvin - MEASURED_AT).abs() > 10.0 {
        out = out.say(
            Weight::Warning,
            "Only the reactions follow the temperature. How lithium and salt move is that at 25 \
             °C: in the cold a real cell gives less, in the warm more.",
        );
    }
    out.say(
        Weight::Note,
        "The materials are graphite with some silicon oxide and an oxide of 80 % nickel, as \
         measured at 25 °C on one 21700 cell (J. Electrochem. Soc. 167 (2020) 080534). Its \
         authors found their model 36 to 46 mV off the measured voltage in the mean, up to \
         302 mV near the end.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn the_usual_settings_are_the_published_cell() {
        let l = layers(&Filled::usual(&CELL_LAYERS).settings);
        let p = Layers::published();
        let near = |a: f64, b: f64| (a / b - 1.0).abs() < 1e-9;
        assert!(near(l.negative.thickness, p.negative.thickness));
        assert!(near(l.positive.radius, p.positive.radius));
        assert!(near(l.area, p.area) && near(l.separator[0], p.separator[0]));
        assert_eq!(l.contacts, 0.005);
    }
}
