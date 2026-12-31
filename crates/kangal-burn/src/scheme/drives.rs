// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which steps drive an answer: what each of them made and took on the way, and how far the
//! answer moves when one of them goes faster.

use super::rates::{Back, Step, Third};
use super::{Run, Scheme};
use crate::BurnError;

/// So many times faster and slower a step is tried.
const BENT: f64 = 1.02;

/// How far each step went over the run, mol for a kilogram of gas, less what went back; times
/// the numbers of the step this is what it made of each gas.
pub fn made_and_taken(scheme: &Scheme, run: &Run) -> Vec<f64> {
    let mut out = vec![0.0; scheme.steps.len()];
    let mut before: Option<(f64, Vec<f64>)> = None;
    for m in &run.course {
        let held: Vec<f64> = (m.lot.mol.iter()).map(|n| n.max(0.0) / m.volume).collect();
        let mut goes = scheme.goes(m.lot.temperature, &held);
        goes.iter_mut().for_each(|q| *q *= m.volume);
        if let Some((time, last)) = before {
            let half = 0.5 * (m.time - time);
            for (sum, (a, b)) in out.iter_mut().zip(last.iter().zip(&goes)) {
                *sum += half * (a + b);
            }
        }
        before = Some((m.time, goes));
    }
    out
}

/// A step and how the answer follows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Turned {
    /// Its place in the scheme.
    pub step: usize,
    /// How far it went, as in [`made_and_taken`].
    pub went: f64,
    /// By how many percent the answer grows when the step goes one percent faster.
    pub slope: f64,
}

/// The `most` steps that went farthest of `went`, each with the slope of `answer`, which is
/// computed twice for each.
pub fn bent(
    scheme: &Scheme,
    went: &[f64],
    most: usize,
    answer: &dyn Fn(&Scheme) -> Result<f64, BurnError>,
) -> Result<Vec<Turned>, BurnError> {
    let mut order: Vec<usize> = (0..went.len()).filter(|i| went[*i] != 0.0).collect();
    order.sort_by(|a, b| went[*b].abs().total_cmp(&went[*a].abs()));
    order.truncate(most);
    let mut out = Vec::new();
    for step in order {
        let with = |times: f64| {
            let mut other = scheme.clone();
            faster(&mut other.steps[step], times);
            answer(&other)
        };
        let (more, less) = (with(BENT)?, with(1.0 / BENT)?);
        out.push(Turned {
            step,
            went: went[step],
            slope: (more / less).ln() / (2.0 * BENT.ln()),
        });
    }
    out.sort_by(|a, b| b.slope.abs().total_cmp(&a.slope.abs()));
    Ok(out)
}

/// Forth and back alike, so that its equilibrium stays.
fn faster(step: &mut Step, times: f64) {
    step.forth.factor *= times;
    if let Third::FallOff(f, _) = &mut step.third {
        f.low.factor *= times;
    }
    if let Back::Own(own) = &mut step.back {
        own.factor *= times;
    }
}
