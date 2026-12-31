// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laws of rubber through its tests: Neo-Hooke, Mooney and Rivlin, Yeoh,
//! Ogden with one to three pairs.
//!
//! The volume is kept. What is made small is the difference against each
//! measured stress, with a twentieth of the largest one beside it, so small
//! strains count and the first noisy points do not decide.

use crate::fit::{CalibrationError, Curve, Fit};
use crate::least::squares;
use crate::reading::{Mode, Test};
use crate::search::lowest;
use crate::stable;
use kangal_matdata::RubberAt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    /// The law with the smallest difference among those that are stable where
    /// it was measured; one with fewer constants when it is nearly as good.
    #[default]
    Best,
    NeoHooke,
    Mooney,
    Yeoh,
    Ogden(usize),
}

impl Form {
    pub const ALL: [Form; 7] = [
        Form::Best,
        Form::NeoHooke,
        Form::Mooney,
        Form::Yeoh,
        Form::Ogden(1),
        Form::Ogden(2),
        Form::Ogden(3),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Form::Best => "Best of all",
            Form::NeoHooke => "Neo-Hooke",
            Form::Mooney => "Mooney-Rivlin",
            Form::Yeoh => "Yeoh",
            Form::Ogden(1) => "Ogden, 1 pair",
            Form::Ogden(2) => "Ogden, 2 pairs",
            Form::Ogden(_) => "Ogden, 3 pairs",
        }
    }

    fn constants(self) -> usize {
        match self {
            Form::Best | Form::NeoHooke => 1,
            Form::Mooney => 2,
            Form::Yeoh => 3,
            Form::Ogden(n) => 2 * n,
        }
    }
}

/// The law that was chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Rubber {
    pub form: Form,
    pub constants: RubberAt,
    /// The strains between which it is stable in each way of pulling, as far
    /// as looked (a fifth to ten times the length).
    pub stable: Vec<(Mode, [f64; 2])>,
}

/// The difference of the stresses `l dW/dl` along the axes with the largest
/// and the smallest stretch, or the first and the third.
pub(crate) fn pull(law: &RubberAt, l: [f64; 3], between: [usize; 2]) -> f64 {
    let [i, k] = between;
    let j = 3 - i - k;
    let square = l.map(|l| l * l);
    let over = square[0] + square[1] + square[2] - 3.0;
    let first = law.c10 + over * (2.0 * law.c20 + 3.0 * law.c30 * over);
    let ogden = law.ogden.iter();
    2.0 * (square[i] - square[k]) * (first + square[j] * law.c01)
        + ogden
            .map(|[m, a]| m * (l[i].powf(*a) - l[k].powf(*a)))
            .sum::<f64>()
}

/// The engineering stress of a test at a strain.
pub fn stress(law: &RubberAt, mode: Mode, strain: f64) -> f64 {
    let l = mode.stretches(strain);
    let whole = pull(law, l, [0, 2]);
    match mode {
        Mode::Shear => whole / (l[0] + 1.0 / l[0]),
        _ => whole / l[0],
    }
}

/// The rows of the unknown constants of a law that takes them linearly.
fn rows(tests: &[Test], units: &[RubberAt]) -> (Vec<Vec<f64>>, Vec<f64>) {
    let (mut rows, mut values) = (Vec::new(), Vec::new());
    for test in tests {
        let largest = test.points.iter().fold(0.0f64, |m, p| m.max(p[1].abs()));
        for [strain, measured] in test.points.iter().filter(|p| p[0] != 0.0) {
            let weight = 1.0 / (measured.abs() + 0.05 * largest);
            let row = units
                .iter()
                .map(|u| weight * stress(u, test.mode, *strain))
                .collect();
            rows.push(row);
            values.push(weight * measured);
        }
    }
    (rows, values)
}

/// Unknown constants one by one, each as a law of its own.
fn polynomial(tests: &[Test], form: Form) -> Option<RubberAt> {
    let one = |f: fn(&mut RubberAt)| {
        let mut r = RubberAt::default();
        f(&mut r);
        r
    };
    let units = match form {
        Form::NeoHooke => vec![one(|r| r.c10 = 1.0)],
        Form::Mooney => vec![one(|r| r.c10 = 1.0), one(|r| r.c01 = 1.0)],
        _ => vec![
            one(|r| r.c10 = 1.0),
            one(|r| r.c20 = 1.0),
            one(|r| r.c30 = 1.0),
        ],
    };
    let (rows, values) = rows(tests, &units);
    let x = squares(&rows, &values)?;
    let mut out = RubberAt::default();
    for (u, x) in units.iter().zip(x) {
        out.c10 += x * u.c10;
        out.c01 += x * u.c01;
        out.c20 += x * u.c20;
        out.c30 += x * u.c30;
    }
    Some(out)
}

/// Ogden's law: for given exponents the stresses follow linearly, so only the
/// exponents are searched, from several starts.
fn ogden(tests: &[Test], pairs: usize) -> Option<RubberAt> {
    const STARTS: [&[f64]; 8] = [
        &[2.0],
        &[8.0],
        &[-4.0],
        &[1.5, 6.0],
        &[2.0, -2.0],
        &[5.0, -3.0],
        &[1.3, 5.0, -2.0],
        &[2.0, 9.0, -1.0],
    ];
    let units = |exponents: &[f64]| -> Vec<RubberAt> {
        let one = |a: &f64| RubberAt {
            ogden: vec![[1.0, *a]],
            ..RubberAt::default()
        };
        exponents.iter().map(one).collect()
    };
    // Each pair has to stiffen the rubber, else the law is not stable
    // (Ogden 1972): `m a > 0`, so the sign goes with that of the exponent.
    let solved = |exponents: &[f64]| {
        let far = |a: &f64| a.abs() < 0.2 || a.abs() > 25.0;
        if exponents.iter().any(far) {
            return None;
        }
        let (rows, values) = rows(tests, &units(exponents));
        let signed: Vec<Vec<f64>> = rows
            .iter()
            .map(|row| {
                row.iter()
                    .zip(exponents)
                    .map(|(v, a)| v * a.signum())
                    .collect()
            })
            .collect();
        let x = crate::least::not_negative(&signed, &values)?;
        let off = crate::least::left(&signed, &values, &x);
        let m: Vec<f64> = x
            .iter()
            .zip(exponents)
            .map(|(x, a)| x * a.signum())
            .collect();
        Some((off, m))
    };
    let mut best: Option<(f64, Vec<f64>)> = None;
    for start in STARTS.iter().filter(|s| s.len() == pairs) {
        let step: Vec<f64> = start.iter().map(|a| 0.3 * a).collect();
        let (a, off) = lowest(start, &step, |a| solved(a).map_or(f64::INFINITY, |s| s.0));
        if off.is_finite() && best.as_ref().is_none_or(|b| off < b.0) {
            best = Some((off, a));
        }
    }
    let exponents = best?.1;
    let m = solved(&exponents)?.1;
    let pairs = m.iter().zip(&exponents).filter(|(m, _)| **m != 0.0);
    Some(RubberAt {
        ogden: pairs.map(|(m, a)| [*m, *a]).collect(),
        ..RubberAt::default()
    })
}

/// Fits a law to one or several tests at once.
pub fn fit(tests: &[Test], form: Form) -> Result<Fit<Rubber>, CalibrationError> {
    let given = tests
        .iter()
        .flat_map(|t| &t.points)
        .filter(|p| p[0] != 0.0)
        .count();
    let needed = form.constants() + 1;
    if given < needed {
        return Err(CalibrationError::TooFew { needed, given });
    }
    if form != Form::Best {
        return of_form(tests, form);
    }
    let all: Vec<Fit<Rubber>> = Form::ALL[1..]
        .iter()
        .filter(|f| f.constants() < given)
        .filter_map(|f| of_form(tests, *f).ok())
        .filter(|f| f.mean_off.is_finite() && reaches(tests, &f.law))
        .collect();
    let least = all.iter().map(|f| f.mean_off).fold(f64::INFINITY, f64::min);
    // With noise a further constant always wins a little.
    let good = |f: &Fit<Rubber>| f.mean_off <= 1.15 * least + 0.002;
    all.into_iter().find(good).ok_or(CalibrationError::NoFit(
        "no law is stable over the range that was measured: look at the units and the kind of test",
    ))
}

/// Is the law stable at every measured strain?
fn reaches(tests: &[Test], law: &Rubber) -> bool {
    tests.iter().all(|t| {
        let (from, to) = crate::fit::ends(&t.points);
        let own = law.stable.iter().find(|(m, _)| *m == t.mode);
        own.is_some_and(|(_, [a, b])| *a <= from.min(0.0) && *b >= to.max(0.0))
    })
}

fn of_form(tests: &[Test], form: Form) -> Result<Fit<Rubber>, CalibrationError> {
    let constants = match form {
        Form::Ogden(pairs) => ogden(tests, pairs.clamp(1, 3)),
        form => polynomial(tests, form),
    };
    let constants = constants.filter(|c| c.shear() > 0.0);
    let constants = constants.ok_or(CalibrationError::NoFit(
        "this law does not follow the points: look at the units and the kind of test",
    ))?;
    let stable = Mode::ALL
        .iter()
        .map(|m| (*m, stable::range(&constants, *m)))
        .collect();
    let law = Rubber {
        form,
        constants,
        stable,
    };
    let measured = tests
        .iter()
        .map(|t| Curve {
            name: t.name.clone(),
            points: t.points.clone(),
        })
        .collect();
    let steady = reaches(tests, &law);
    let mut out = Fit::judged(law, measured, |law, i, x| {
        stress(&law.constants, tests[i].mode, x)
    });
    if !steady {
        out = out.note(
            "The law is not stable over the whole range that was measured: a part would give way \
             there without a reason. Take another law.",
        );
    }
    let one_way = tests.windows(2).all(|w| w[0].mode == w[1].mode);
    if one_way && form.constants() > 1 {
        out = out.note(format!(
            "Only one way of pulling was measured ({}). In the others the law is a guess; a second \
             kind of test would tell.",
            tests[0].mode.label().to_lowercase()
        ));
    }
    Ok(out)
}
