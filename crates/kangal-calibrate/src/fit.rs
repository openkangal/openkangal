// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a fit tells beside its constants, and why there is none.

use std::fmt;

/// A named line of points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    pub name: String,
    pub points: Vec<[f64; 2]>,
}

/// A law through measured points.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit<L> {
    pub law: L,
    /// The points it was fitted to, one curve a test.
    pub measured: Vec<Curve>,
    /// The law at the same tests, in the same order.
    pub computed: Vec<Curve>,
    /// The root of the mean square of the differences, and the largest one,
    /// each as a part of the largest measured value of its test.
    pub mean_off: f64,
    pub most_off: f64,
    /// What a user has to know before relying on it.
    pub notes: Vec<String>,
}

impl<L> Fit<L> {
    /// Holds `computed` against `measured`, point by point: `at` gives the
    /// law at the first number of a point of test `i`.
    pub(crate) fn judged(
        law: L,
        measured: Vec<Curve>,
        at: impl Fn(&L, usize, f64) -> f64,
    ) -> Fit<L> {
        const LINE: usize = 60;
        let (mut squares, mut count, mut most) = (0.0, 0usize, 0.0f64);
        let mut computed = Vec::with_capacity(measured.len());
        for (i, test) in measured.iter().enumerate() {
            let largest = (test.points.iter()).fold(0.0f64, |m, p| m.max(p[1].abs()));
            for p in &test.points {
                let off = (at(&law, i, p[0]) - p[1]).abs() / largest.max(f64::MIN_POSITIVE);
                squares += off * off;
                count += 1;
                if !(off <= most) && !most.is_nan() {
                    most = off;
                }
            }
            // A test without a point has no curve either.
            if test.points.is_empty() {
                computed.push(test.clone());
                continue;
            }
            let (from, to) = ends(&test.points);
            let place = |k: usize| from + (to - from) * k as f64 / LINE as f64;
            computed.push(Curve {
                name: test.name.clone(),
                points: (0..=LINE)
                    .map(|k| [place(k), at(&law, i, place(k))])
                    .collect(),
            });
        }
        Fit {
            law,
            measured,
            computed,
            mean_off: (squares / count.max(1) as f64).sqrt(),
            most_off: most,
            notes: Vec::new(),
        }
    }

    pub(crate) fn note(mut self, note: impl Into<String>) -> Fit<L> {
        self.notes.push(note.into());
        self
    }
}

/// The smallest and the largest first number.
pub(crate) fn ends(points: &[[f64; 2]]) -> (f64, f64) {
    points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p[0]), b.max(p[0]))
        })
}

/// Why nothing was fitted.
#[derive(Clone, Debug, PartialEq)]
pub enum CalibrationError {
    /// Fewer points than the law needs.
    TooFew { needed: usize, given: usize },
    /// A number that cannot be, in words.
    Input(&'static str),
    /// The tests do not say what the law asks for, in words.
    Missing(&'static str),
    /// No law of this kind goes through the points, in words.
    NoFit(&'static str),
}

impl fmt::Display for CalibrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CalibrationError::TooFew { needed, given } => {
                write!(f, "{needed} points are needed, {given} are there")
            }
            CalibrationError::Input(what)
            | CalibrationError::Missing(what)
            | CalibrationError::NoFit(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for CalibrationError {}
