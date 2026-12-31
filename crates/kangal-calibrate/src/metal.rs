// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tensile test of a metal: Young's modulus, the 0.2 % proof stress, the
//! strength, and the true stress over plastic strain up to the largest force,
//! with a formula through it that also says what is likely beyond.

use crate::fit::{CalibrationError, Curve, Fit};
use crate::least::{left, squares};
use crate::reading::{merged, Mode, Test};
use crate::score::{chosen, score};
use crate::search::lowest;

/// The formula of the hardening.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    /// The formula with the best [`score`] of the three.
    Best,
    /// The points themselves, no formula.
    Points,
    /// `s0 + q (1 - exp(-b e))`: levels off. Aluminium.
    Voce,
    /// `k (e0 + e)^n`: goes on rising. Steel sheet.
    #[default]
    Swift,
    /// `s0 + k e^n`.
    Ludwik,
}

impl Form {
    pub const ALL: [Form; 5] = [
        Form::Best,
        Form::Swift,
        Form::Voce,
        Form::Ludwik,
        Form::Points,
    ];
    const FORMULAS: [Form; 3] = [Form::Swift, Form::Voce, Form::Ludwik];

    pub fn label(self) -> &'static str {
        match self {
            Form::Best => "The best of the formulas",
            Form::Points => "The points themselves",
            Form::Voce => "Voce, levels off",
            Form::Swift => "Swift, goes on rising",
            Form::Ludwik => "Ludwik",
        }
    }
}

/// What the test says of the metal.
#[derive(Clone, Debug, PartialEq)]
pub struct Metal {
    /// MPa.
    pub young: f64,
    /// Taken from the curve, not given.
    pub young_measured: bool,
    /// The 0.2 % proof stress, engineering.
    pub proof: f64,
    /// The largest engineering stress.
    pub strength: f64,
    /// The plastic strain up to which the bar stretched evenly.
    pub even: f64,
    pub form: Form,
    /// Of the formula: `[s0, q, b]`, `[k, e0, n]`, `[s0, k, n]`.
    pub constants: [f64; 3],
    /// `[plastic strain, true stress]` for the library: the formula, or the
    /// points.
    pub curve: Vec<[f64; 2]>,
}

impl Form {
    fn at(self, [a, b, c]: [f64; 3], e: f64) -> f64 {
        match self {
            Form::Best | Form::Points => f64::NAN,
            Form::Voce => a + b * (1.0 - (-c * e).exp()),
            Form::Swift => a * (b + e).powf(c),
            Form::Ludwik => a + b * e.powf(c),
        }
    }
}

/// The slope of the elastic part and the strain where its line meets zero, by
/// turns with the proof stress: the line goes through what lies between a
/// tenth and four tenths of it.
fn elastic(points: &[[f64; 2]], young: Option<f64>) -> Option<(f64, f64)> {
    let top = points.iter().map(|p| p[1]).fold(0.0, f64::max);
    let mut proof = 0.6 * top;
    let mut found = None;
    for _ in 0..30 {
        let own: Vec<&[f64; 2]> = points
            .iter()
            .take_while(|p| p[1] <= 0.4 * proof)
            .filter(|p| p[1] >= 0.1 * proof)
            .collect();
        let line = match young {
            Some(e) => {
                let offs: Vec<f64> = own.iter().map(|p| p[0] - p[1] / e).collect();
                let count = offs.len().max(1) as f64;
                (e, offs.iter().sum::<f64>() / count)
            }
            None if own.len() < 3 => return found,
            None => {
                let rows: Vec<Vec<f64>> = own.iter().map(|p| vec![1.0, p[1]]).collect();
                let strains: Vec<f64> = own.iter().map(|p| p[0]).collect();
                let x = squares(&rows, &strains)?;
                if x[1] <= 0.0 {
                    return found;
                }
                (1.0 / x[1], x[0])
            }
        };
        let next = proof_at(points, line);
        found = Some(line);
        if (next - proof).abs() <= 1e-9 * next {
            break;
        }
        proof = next;
    }
    found
}

/// Where the curve meets the elastic line moved by 0.2 %; the largest stress
/// when it does not.
fn proof_at(points: &[[f64; 2]], (young, zero): (f64, f64)) -> f64 {
    let past = |p: &[f64; 2]| p[0] - zero - p[1] / young - 0.002;
    for w in points.windows(2) {
        let (a, b) = (past(&w[0]), past(&w[1]));
        if a < 0.0 && b >= 0.0 {
            return w[0][1] + (w[1][1] - w[0][1]) * a / (a - b);
        }
    }
    points.iter().map(|p| p[1]).fold(0.0, f64::max)
}

/// The formula through points `[plastic strain, true stress]`.
fn formula(points: &[[f64; 2]], form: Form) -> Option<[f64; 3]> {
    let values: Vec<f64> = points.iter().map(|p| p[1]).collect();
    let largest = values.iter().fold(0.0f64, |m, v| m.max(*v));
    let last = points.last()?[0];
    // For the one number that is not linear the others follow.
    let rows = |c: f64| -> Vec<Vec<f64>> {
        let row = |p: &[f64; 2]| match form {
            Form::Voce => vec![1.0, 1.0 - (-c * p[0]).exp()],
            _ => vec![1.0, p[0].powf(c)],
        };
        points.iter().map(row).collect()
    };
    match form {
        Form::Best | Form::Points => None,
        Form::Voce | Form::Ludwik => {
            let start = if form == Form::Voce { 3.0 / last } else { 0.4 };
            let off = |x: &[f64]| {
                let c = x[0].exp();
                if form == Form::Ludwik && c > 1.0 {
                    return f64::INFINITY;
                }
                let rows = rows(c);
                match squares(&rows, &values) {
                    Some(x) if x[0] > 0.0 && x[1] >= 0.0 => left(&rows, &values, &x),
                    _ => f64::INFINITY,
                }
            };
            let (x, off) = lowest(&[start.ln()], &[0.4], off);
            let c = x[0].exp();
            let x = squares(&rows(c), &values).filter(|_| off.is_finite())?;
            Some([x[0], x[1], c])
        }
        Form::Swift => {
            // k by the mean of the ratios, e0 and n searched.
            let shape = |e0: f64, n: f64, e: f64| (e0 + e).powf(n);
            let factor = |e0: f64, n: f64| {
                let (mut top, mut below) = (0.0, 0.0);
                for p in points {
                    let s = shape(e0, n, p[0]);
                    top += s * p[1];
                    below += s * s;
                }
                top / below
            };
            let off = |x: &[f64]| {
                let (e0, n) = (x[0].exp(), x[1]);
                if !(0.0..=1.0).contains(&n) || e0 > 1.0 {
                    return f64::INFINITY;
                }
                let k = factor(e0, n);
                let parts = points
                    .iter()
                    .map(|p| ((k * shape(e0, n, p[0]) - p[1]) / largest).powi(2));
                parts.sum()
            };
            let (x, off) = lowest(&[0.005f64.ln(), 0.2], &[1.0, 0.1], off);
            let (e0, n) = (x[0].exp(), x[1]);
            off.is_finite().then(|| [factor(e0, n), e0, n])
        }
    }
}

/// Reads a tensile test. `young` in MPa when it is known better than from the
/// curve; the formula goes on to the plastic strain `up_to`.
pub fn fit(
    test: &Test,
    form: Form,
    young: Option<f64>,
    up_to: f64,
) -> Result<Fit<Metal>, CalibrationError> {
    if form == Form::Best {
        return best(test, young, up_to);
    }
    if test.mode != Mode::Tension {
        return Err(CalibrationError::Missing(
            "a metal is read from a test in tension or compression",
        ));
    }
    if young.is_some_and(|e| !(e.is_finite() && e > 0.0)) {
        return Err(CalibrationError::Input(
            "Young's modulus has to be above zero",
        ));
    }
    let pressed = test.points.iter().map(|p| p[1]).sum::<f64>() < 0.0;
    // A pressed specimen gets thicker: true values bring both together.
    let mut points: Vec<[f64; 2]> = match pressed {
        true => test.points.iter().map(|p| [-p[0], -p[1]]).collect(),
        false => test.points.clone(),
    };
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    if points.len() < 6 {
        return Err(CalibrationError::TooFew {
            needed: 6,
            given: points.len(),
        });
    }
    let Some((slope, zero)) = elastic(&points, young) else {
        return Err(CalibrationError::Missing(
            "too few points on the elastic line: give Young's modulus",
        ));
    };
    let strength = points.iter().map(|p| p[1]).fold(0.0, f64::max);
    let proof = proof_at(&points, (slope, zero));
    // Beyond the largest force the bar necks and the numbers say nothing of
    // the material; a pressed one does not neck.
    let end = match pressed {
        true => points.len(),
        false => points.iter().position(|p| p[1] == strength).unwrap_or(0) + 1,
    };
    let to_true = |[e, s]: [f64; 2]| match pressed {
        true => [-(-e).ln_1p(), s * (1.0 - e)],
        false => [e.ln_1p(), s * (1.0 + e)],
    };
    let mut plastic: Vec<[f64; 2]> = Vec::new();
    for p in &points[..end] {
        let [e, s] = to_true([p[0] - zero, p[1]]);
        let own = e - s / slope;
        // Strictly rising, and never softer than before: noise is not
        // hardening that comes and goes.
        let after = plastic.last().is_none_or(|l| own > l[0]);
        if own > 2e-4 && after {
            plastic.push([own, s]);
        }
    }
    let plastic = merged(&rising(&plastic));
    if plastic.len() < 4 {
        return Err(CalibrationError::Missing(
            "the metal hardly yields in this test: no hardening can be read from it",
        ));
    }
    let even = plastic[plastic.len() - 1][0];
    let constants = match form {
        Form::Points => [0.0; 3],
        form => formula(&plastic, form).ok_or(CalibrationError::NoFit(
            "this formula does not follow the points: take another one or the points themselves",
        ))?,
    };
    let sampled = |to: f64| -> Vec<[f64; 2]> {
        const COUNT: usize = 30;
        let place = |k: usize| to * (k as f64 / COUNT as f64).powi(3);
        (0..=COUNT)
            .map(|k| [place(k), form.at(constants, place(k))])
            .collect()
    };
    let curve = match form {
        Form::Points => {
            // Back to no strain along the first two points, not below them by
            // more than their own step.
            let (a, b) = (plastic[0], plastic[1]);
            let back = a[1] - a[0] * (b[1] - a[1]) / (b[0] - a[0]);
            let mut all = vec![[0.0, back.clamp(0.5 * a[1], a[1])]];
            all.extend(&plastic);
            all
        }
        _ => sampled(up_to.max(even)),
    };
    let law = Metal {
        young: slope,
        young_measured: young.is_none(),
        proof,
        strength,
        even,
        form,
        constants,
        curve,
    };
    let measured = vec![Curve {
        name: test.name.clone(),
        points: plastic,
    }];
    let mut out = Fit::judged(law, measured, |law, _, e| match law.form {
        Form::Points => between(&law.curve, e),
        form => form.at(law.constants, e),
    });
    if up_to > even && form != Form::Points {
        out = out.note(format!(
            "Measured up to a plastic strain of {even:.3}; beyond it the curve is the formula's \
             guess."
        ));
    }
    if form == Form::Points {
        out = out.note(format!(
            "The curve ends at a plastic strain of {even:.3}: a study that goes further stops there."
        ));
    }
    if !pressed && end == points.len() {
        out = out.note(
            "The force still rose at the last point: the strength is at least this, not this.",
        );
    }
    Ok(out)
}

/// The formula that is worth its constants most, and what the others score.
fn best(test: &Test, young: Option<f64>, up_to: f64) -> Result<Fit<Metal>, CalibrationError> {
    const CONSTANTS: usize = 3;
    let mut first_fault = None;
    let (mut all, mut scores) = (Vec::new(), Vec::new());
    for form in Form::FORMULAS {
        match fit(test, form, young, up_to) {
            Ok(found) => {
                let points: usize = found.measured.iter().map(|c| c.points.len()).sum();
                let rest = found.mean_off * found.mean_off * points as f64;
                if let Some(own) = score(rest, points, CONSTANTS) {
                    scores.push((own, CONSTANTS));
                    all.push(found);
                }
            }
            Err(why) => {
                first_fault.get_or_insert(why);
            }
        }
    }
    let Some(at) = chosen(&scores) else {
        return Err(first_fault.unwrap_or(CalibrationError::NoFit(
            "too few points to tell the formulas apart: take the points themselves",
        )));
    };
    let told: Vec<String> = (all.iter().zip(&scores))
        .map(|(f, s)| format!("{}: {:.1}", f.law.form.label(), s.0))
        .collect();
    let out = all.swap_remove(at);
    Ok(out.note(format!(
        "Score of each formula, the least is best: {}.",
        told.join("; ")
    )))
}

/// Never falling: runs that fall become their mean (pool of neighbours).
fn rising(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    // Mean and count of each run.
    let mut runs: Vec<(f64, usize)> = Vec::new();
    for p in points {
        runs.push((p[1], 1));
        while let [.., a, b] = runs[..] {
            if a.0 <= b.0 {
                break;
            }
            let count = a.1 + b.1;
            let mean = (a.0 * a.1 as f64 + b.0 * b.1 as f64) / count as f64;
            runs.truncate(runs.len() - 2);
            runs.push((mean, count));
        }
    }
    let all = runs.iter().flat_map(|(v, n)| std::iter::repeat_n(*v, *n));
    points.iter().zip(all).map(|(p, s)| [p[0], s]).collect()
}

/// A straight line between two points, held at the ends.
fn between(points: &[[f64; 2]], x: f64) -> f64 {
    let after = points.iter().position(|p| p[0] >= x);
    match after {
        Some(0) => points[0][1],
        Some(k) => {
            let (a, b) = (points[k - 1], points[k]);
            a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])
        }
        None => points[points.len() - 1][1],
    }
}
