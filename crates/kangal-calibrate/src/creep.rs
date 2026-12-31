// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep curves at constant stresses and temperatures as
//! `A s^n exp(-Q / (R T)) t^p`, with the stress in MPa and the time in hours.

use crate::fit::{CalibrationError, Curve, Fit};
use crate::least::squares;
use kangal_matdata::CreepRateAt;

/// J/(mol K).
const GAS: f64 = 8.314_462_618;

/// A creep curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Test {
    pub name: String,
    /// MPa.
    pub stress: f64,
    pub kelvin: f64,
    /// `[hours, creep strain]`, without the strain of the loading.
    pub points: Vec<[f64; 2]>,
}

/// The creep strain after `hours`.
pub fn strain(law: &CreepRateAt, stress: f64, kelvin: f64, hours: f64) -> f64 {
    let power =
        law.log_factor + law.stress_exponent * stress.ln() - law.activation / (GAS * kelvin);
    power.exp() * hours.powf(law.time_exponent)
}

/// Fits the law on logarithms, so every curve counts by its ratio.
/// `activation` in J/mol is needed when all tests were done at one
/// temperature.
pub fn fit(tests: &[Test], activation: Option<f64>) -> Result<Fit<CreepRateAt>, CalibrationError> {
    let usable = |v: f64| v.is_finite() && v > 0.0;
    if !tests.iter().all(|t| usable(t.stress) && usable(t.kelvin)) {
        return Err(CalibrationError::Input(
            "every creep curve needs its stress and its temperature",
        ));
    }
    let points = tests.iter().flat_map(|t| &t.points).flatten();
    if !points.chain(&activation).all(|v| v.is_finite()) {
        return Err(CalibrationError::Input(
            "a point of a creep curve or the activation energy is no number",
        ));
    }
    let differ = |f: fn(&Test) -> f64| tests.windows(2).any(|w| f(&w[0]) != f(&w[1]));
    if !differ(|t| t.stress) {
        return Err(CalibrationError::Missing(
            "creep needs curves at two or more stresses",
        ));
    }
    let hot = differ(|t| t.kelvin);
    if !hot && activation.is_none() {
        return Err(CalibrationError::Missing(
            "all curves are at one temperature: give the activation energy, or add a curve at \
             another temperature",
        ));
    }
    let given = activation.filter(|_| !hot);
    let (mut rows, mut values) = (Vec::new(), Vec::new());
    for t in tests {
        for [hours, strain] in t.points.iter().filter(|p| p[0] > 0.0 && p[1] > 0.0) {
            let heat = 1.0 / (GAS * t.kelvin);
            let mut row = vec![1.0, t.stress.ln(), hours.ln()];
            let mut value = strain.ln();
            match given {
                Some(q) => value += q * heat,
                // Of the size of the others.
                None => row.push(-1e4 * heat),
            }
            rows.push(row);
            values.push(value);
        }
    }
    let x = squares(&rows, &values).ok_or(CalibrationError::NoFit(
        "the curves do not tell the influence of stress, temperature and time apart",
    ))?;
    let law = CreepRateAt {
        log_factor: x[0],
        stress_exponent: x[1],
        time_exponent: x[2],
        activation: given.unwrap_or_else(|| x.get(3).map_or(0.0, |q| 1e4 * q)),
    };
    if !(law.stress_exponent >= 1.0 && law.time_exponent > 0.0 && law.activation > 0.0) {
        return Err(CalibrationError::NoFit(
            "the strain has to rise with stress, temperature and time",
        ));
    }
    let faster = law.time_exponent > 1.0;
    let law = CreepRateAt {
        time_exponent: law.time_exponent.min(1.0),
        ..law
    };
    let measured = tests
        .iter()
        .map(|t| Curve {
            name: t.name.clone(),
            points: t.points.clone(),
        })
        .collect();
    let mut out = Fit::judged(law, measured, |law, i, hours| {
        strain(law, tests[i].stress, tests[i].kelvin, hours)
    });
    if faster {
        out = out.note(
            "The curves get steeper with time: the last part before breaking is in them. Leave it \
             out; the law describes the first and the steady part.",
        );
    }
    if given.is_some() {
        out = out.note(
            "The activation energy was given, not measured: hold the law to the temperature of \
             the tests.",
        );
    }
    Ok(out)
}
