// SPDX-License-Identifier: AGPL-3.0-or-later
//! Relaxation at several temperatures as one curve: each is moved along the
//! logarithm of the time until it lies on the others, and the moves go by the
//! temperature (Williams, Landel and Ferry 1955, or Arrhenius).

use crate::fit::{CalibrationError, Fit};
use crate::least::squares;
use crate::relaxation::{self, Series};
use crate::search::lowest;

/// J/(mol K).
const GAS: f64 = 8.314_462_618;

/// A specimen strained at once and held.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub name: String,
    pub kelvin: f64,
    /// `[time in s, stress]`.
    pub points: Vec<[f64; 2]>,
}

/// How the times go with the temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shift {
    /// `lg a = -c1 (T - from) / (c2 + T - from)`, above `from`.
    Wlf { c1: f64, c2: f64 },
    /// `ln a = energy / R (1 / T - 1 / from)`, J/mol.
    Energy(f64),
}

/// One series with its times at the lowest temperature.
#[derive(Clone, Debug, PartialEq)]
pub struct Shifted {
    pub series: Series,
    /// K.
    pub from: f64,
    pub shift: Shift,
    /// `[K, lg a]` as each curve was moved.
    pub moved: Vec<[f64; 2]>,
}

impl Shift {
    /// `lg a` at `kelvin`.
    pub fn at(&self, kelvin: f64, from: f64) -> f64 {
        let over = kelvin - from;
        match self {
            Shift::Wlf { c1, c2 } => -c1 * over / (c2 + over),
            Shift::Energy(energy) => {
                energy / GAS * (1.0 / kelvin - 1.0 / from) * std::f64::consts::LOG10_E
            }
        }
    }
}

/// The value of a curve over the logarithm of the time; `None` beside it.
fn on(curve: &[[f64; 2]], at: f64) -> Option<f64> {
    let pair = curve.windows(2).find(|w| at >= w[0][0] && at <= w[1][0])?;
    let ([a, p], [b, q]) = (pair[0], pair[1]);
    Some(p + (q - p) * (at - a) / (b - a))
}

/// How far `next`, moved by `by`, is off `curve` where they overlap, in the
/// mean of the squares; `None` when fewer than three points do.
fn apart(curve: &[[f64; 2]], next: &[[f64; 2]], by: f64) -> Option<f64> {
    let off = |p: &[f64; 2]| on(curve, p[0] + by).map(|v| (p[1] / v - 1.0).powi(2));
    let all: Vec<f64> = next.iter().filter_map(off).collect();
    (all.len() >= 3).then(|| all.iter().sum::<f64>() / all.len() as f64)
}

const TOO_FAR: CalibrationError = CalibrationError::Missing(
    "the curves of two temperatures have no stresses in common: hold longer, or add a \
     temperature between them",
);
const BAD: CalibrationError =
    CalibrationError::Input("each temperature of a relaxation has to be there once, with points");

/// Fits one series and its shift to tests at two or more temperatures.
pub fn fit(tests: &[Held]) -> Result<Fit<Shifted>, CalibrationError> {
    let mut tests: Vec<&Held> = tests.iter().collect();
    tests.sort_by(|a, b| a.kelvin.total_cmp(&b.kelvin));
    let apart_ones = tests.windows(2).all(|w| w[1].kelvin > w[0].kelvin);
    if tests.len() < 2 || !apart_ones || !(tests[0].kelvin > 0.0) {
        return Err(BAD);
    }
    let from = tests[0].kelvin;
    let logarithmic = |t: &Held| -> Vec<[f64; 2]> {
        let mut own: Vec<[f64; 2]> = (t.points.iter())
            .filter(|p| p[0] > 0.0 && p[1] > 0.0)
            .map(|p| [p[0].log10(), p[1]])
            .collect();
        own.sort_by(|a, b| a[0].total_cmp(&b[0]));
        own.dedup_by(|a, b| a[0] == b[0]);
        own
    };
    let mut before = logarithmic(tests[0]);
    let mut all = before.clone();
    let mut moved = vec![[from, 0.0]];
    for t in &tests[1..] {
        let next = logarithmic(t);
        let (Some(first), Some(last)) = (next.first(), next.last()) else {
            return Err(BAD);
        };
        let (Some(start), Some(end)) = (before.first(), before.last()) else {
            return Err(BAD);
        };
        // From the ends just touching on one side to the other; it relaxes
        // faster when it is hotter, so it moves to later times only.
        let already = moved[moved.len() - 1][1];
        let range = [(start[0] - last[0]).max(-already), end[0] - first[0]];
        const PLACES: usize = 200;
        let place = |k: usize| range[0] + (range[1] - range[0]) * k as f64 / PLACES as f64;
        let tried = (0..=PLACES).filter_map(|k| Some((apart(&before, &next, place(k))?, place(k))));
        let best = tried.min_by(|a, b| a.0.total_cmp(&b.0)).ok_or(TOO_FAR)?;
        let step = (range[1] - range[0]) / PLACES as f64;
        let (x, _) = lowest(&[best.1], &[0.5 * step], |x| {
            apart(&before, &next, x[0]).unwrap_or(f64::INFINITY)
        });
        before = next.iter().map(|p| [p[0] + x[0], p[1]]).collect();
        all.extend(&before);
        moved.push([t.kelvin, -x[0]]);
    }
    let shift = shift_of(&moved, from)?;
    let points: Vec<[f64; 2]> = all.iter().map(|p| [10f64.powf(p[0]), p[1]]).collect();
    let name = format!("All, moved to {:.0} \u{b0}C", from - 273.15);
    let own = relaxation::fit(&points, &name)?;
    let worst = (moved.iter())
        .map(|[t, lg]| (shift.at(*t, from) - lg).abs())
        .fold(0.0, |a: f64, b| if b > a || b.is_nan() { b } else { a });
    let law = Shifted {
        series: own.law,
        from,
        shift,
        moved,
    };
    let out = Fit {
        law,
        measured: own.measured,
        computed: own.computed,
        mean_off: own.mean_off,
        most_off: own.most_off,
        notes: own.notes,
    };
    Ok(out.note(format!(
        "The times are those at {:.0} \u{b0}C, the lowest temperature. The formula of the shift is \
         off by at most {worst:.2} decades of time from the moves of the curves.",
        from - 273.15
    )))
}

/// The formula through the moves.
fn shift_of(moved: &[[f64; 2]], from: f64) -> Result<Shift, CalibrationError> {
    let others: Vec<[f64; 2]> = moved.iter().skip(1).copied().collect();
    if others.iter().any(|m| m[1] >= 0.0) {
        return Err(CalibrationError::NoFit(
            "a hotter test does not relax faster than a colder one",
        ));
    }
    if others.len() > 1 {
        // -(T - from) / lg a = c2 / c1 + (T - from) / c1.
        let rows: Vec<Vec<f64>> = others.iter().map(|m| vec![1.0, m[0] - from]).collect();
        let values: Vec<f64> = others.iter().map(|m| -(m[0] - from) / m[1]).collect();
        if let Some(x) = squares(&rows, &values).filter(|x| x[0] > 0.0 && x[1] > 0.0) {
            return Ok(Shift::Wlf {
                c1: 1.0 / x[1],
                c2: x[0] / x[1],
            });
        }
    }
    let along = |t: f64| (1.0 / t - 1.0 / from) * std::f64::consts::LOG10_E / GAS;
    let (top, below) = others.iter().fold((0.0, 0.0), |(top, below), m| {
        let own = along(m[0]);
        (top + own * m[1], below + own * own)
    });
    Ok(Shift::Energy(top / below))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Curves made from one series and a known shift fall on one again.
    #[test]
    fn curves_of_several_temperatures_fall_on_one() {
        let series = Series {
            at_once: 1000.0,
            branches: vec![[0.2, 0.3], [0.2, 10.0], [0.2, 300.0], [0.2, 10_000.0]],
        };
        let shift = Shift::Wlf { c1: 8.0, c2: 80.0 };
        let from = 300.0;
        // lg a = -8 * 10 / 90.
        assert!((shift.at(310.0, from) + 80.0 / 90.0).abs() < 1e-12);
        let held = |kelvin: f64| {
            let faster = 10f64.powf(shift.at(kelvin, from));
            let point = |k: usize| {
                let t = 10f64.powf(-1.0 + 0.125 * k as f64);
                [t, series.at_once * series.left(t / faster)]
            };
            Held {
                name: format!("{kelvin}"),
                kelvin,
                points: (0..=24).map(point).collect(),
            }
        };
        let tests = [held(320.0), held(300.0), held(310.0), held(330.0)];
        let found = fit(&tests).unwrap();
        for [kelvin, lg] in &found.law.moved {
            assert!(
                (lg - shift.at(*kelvin, from)).abs() < 0.03,
                "{kelvin}: {lg}"
            );
        }
        assert!((found.law.shift.at(325.0, from) - shift.at(325.0, from)).abs() < 0.05);
        assert!(found.most_off < 0.05, "{}", found.most_off);
        // Two temperatures give an energy.
        let two = fit(&tests[..2]).unwrap();
        assert!(matches!(two.law.shift, Shift::Energy(e) if e > 0.0));
        assert!(fit(&tests[..1]).is_err());
    }
}
