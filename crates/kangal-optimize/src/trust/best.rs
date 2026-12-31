// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several fits compete for the same runs: the one that foretells the runs it
//! has not seen best is taken, not the one that lies nearest to those it has
//! (Hastie, Tibshirani and Friedman, "The Elements of Statistical Learning",
//! 2009, chapter 7).

use super::{Fit, NoTrust, Trust};
use crate::moments::Moments;
use crate::study::Variable;

/// What rounding alone leaves of the errors, as a part of the change.
const ROUNDING: f64 = 1e-9;

/// The error of a fit at runs it has not seen, and how sure that is.
fn errors(trust: &Trust, values: &[f64]) -> [f64; 2] {
    let own = values.iter().zip(trust.foretold());
    let squares = Moments::of(own.map(|(v, f)| (v - f).powi(2)));
    let error = trust.error();
    let sure = match error > 0.0 {
        true => squares.spread() / (2.0 * error * (values.len() as f64).sqrt()),
        false => 0.0,
    };
    [error, sure]
}

impl Trust {
    /// The fit that foretells the runs best, with `out` of them left out at a
    /// time; a simpler one that is as good as far as can be told goes before
    /// it. Refused as the plane is when none can be laid.
    pub fn best(
        variables: &[Variable],
        at: &[Vec<f64>],
        values: &[f64],
        out: usize,
    ) -> Result<(Fit, Trust), NoTrust> {
        let of = |fit| Trust::of(variables, at, values, fit, out).map(|t| (fit, t));
        let plane = of(Fit::Straight);
        // From the simplest on.
        let rest = [Fit::Square, Fit::Smooth].map(of);
        let mut all = Vec::new();
        let mut why = None;
        for own in std::iter::once(plane).chain(rest) {
            match own {
                Ok((fit, trust)) => all.push((errors(&trust, values), fit, trust)),
                Err(e) => why = why.or(Some(e)),
            }
        }
        let least = all.iter().map(|a| a.0);
        let least = least.min_by(|a, b| a[0].total_cmp(&b[0]));
        let Some([error, sure]) = least else {
            return Err(why.unwrap_or(NoTrust::NoInput));
        };
        let change = Moments::of(values.iter().copied()).spread();
        let enough = error + sure + ROUNDING * change;
        let own = all.into_iter().find(|a| a.0[0] <= enough);
        own.map(|(_, fit, trust)| (fit, trust))
            .ok_or(NoTrust::NoInput)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(side: usize) -> Vec<Vec<f64>> {
        let part = |n: usize| n as f64 / (side - 1) as f64;
        let row = |i: usize| (0..side).map(move |j| vec![part(i), part(j)]);
        (0..side).flat_map(row).collect()
    }

    fn taken(law: impl Fn(&[f64]) -> f64) -> (Fit, Trust) {
        let variables = ["a", "b"].map(|n| Variable::new(n, 0.0, 1.0));
        let at = grid(5);
        let values: Vec<f64> = at.iter().map(|p| law(p)).collect();
        Trust::best(&variables, &at, &values, 1).unwrap()
    }

    #[test]
    fn each_course_gets_its_own_fit() {
        let (fit, trust) = taken(|p| 1.0 + 2.0 * p[0] - p[1]);
        assert_eq!(fit, Fit::Straight);
        assert!(trust.explained() > 1.0 - 1e-9);
        let (fit, trust) = taken(|p| (p[0] - 0.4).powi(2) + p[0] * p[1]);
        assert_eq!(fit, Fit::Square);
        assert!(trust.explained() > 1.0 - 1e-9);
        let (fit, trust) = taken(|p| (4.0 * p[0]).sin() + (3.0 * p[1]).cos());
        assert_eq!(fit, Fit::Smooth);
        assert!(trust.explained() > 0.9);
    }

    /// Nine even places on -1 .. 1; by hand (a program of its own) the plane
    /// is off by 1.570789, and the square law wins also when each value is
    /// 0.2 up and down in turns.
    #[test]
    fn a_square_law_with_errors_stays_one() {
        let v = [Variable::new("x", -1.0, 1.0)];
        let at: Vec<Vec<f64>> = (0..9).map(|n| vec![-1.0 + 0.25 * f64::from(n)]).collect();
        let law = |x: f64| 1.0 + 2.0 * x + 3.0 * x * x;
        let values: Vec<f64> = at.iter().map(|p| law(p[0])).collect();
        let plane = Trust::of(&v, &at, &values, Fit::Straight, 1).unwrap();
        assert!(
            (plane.error() - 1.570_789).abs() < 1e-6,
            "{}",
            plane.error()
        );
        let up = |n: usize| if n % 2 == 0 { 0.2 } else { -0.2 };
        let rough: Vec<f64> = (values.iter().enumerate())
            .map(|(n, v)| v + up(n))
            .collect();
        let square = Trust::of(&v, &at, &rough, Fit::Square, 1).unwrap();
        assert!(
            (square.error() - 0.282_314).abs() < 1e-6,
            "{}",
            square.error()
        );
        assert_eq!(Trust::best(&v, &at, &rough, 1).unwrap().0, Fit::Square);
    }
}
