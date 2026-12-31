// SPDX-License-Identifier: AGPL-3.0-or-later
//! The low-pass filter all others are made from: source and edge are 1.

use super::ladder::{ladder, Part};
use super::steep::{both_ripple, flat_delay, flat_then_ripple, Shape};
use super::MOST_ORDER;
use std::f64::consts::PI;

/// How evenly a filter lets through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Response {
    /// As flat as can be, 3 dB down at the edge (S. Butterworth, 1930).
    Flat,
    /// It ripples by so many dB up to the edge and then falls faster
    /// (P. L. Chebyshev's polynomials).
    Ripple(f64),
    /// It ripples up to the edge and holds back at least so many dB from close
    /// above it on (W. Cauer): the steepest of all. Odd orders only.
    Steep { ripple: f64, held: f64 },
    /// Flat, 3 dB down at the edge, and then at least so many dB held back
    /// (Chebyshev's polynomials turned inside out). Odd orders only.
    FlatStop(f64),
    /// All that goes through comes at the same time as nearly as can be, 3 dB
    /// down at the edge (W. E. Thomson 1949).
    FlatDelay,
}

/// More traps than four are not looked for.
const MOST_WITH_TRAPS: usize = 9;
/// Beyond that order the answer hardly changes.
const MOST_OF_DELAY: usize = 10;

impl Response {
    /// What is held back over what goes through, at `x` times the edge.
    pub fn ratio(self, order: usize, x: f64) -> f64 {
        let x = x.abs();
        match self {
            Response::Flat => x.powi(2 * order as i32),
            Response::Ripple(db) => {
                let n = order as f64;
                let t = match x <= 1.0 {
                    true => (n * x.acos()).cos(),
                    false => (n * x.acosh()).cosh(),
                };
                (10f64.powf(0.1 * db) - 1.0) * t * t
            }
            _ => self.shape(order).map_or(f64::NAN, |s| s.ratio(x)),
        }
    }

    fn is_usable(self) -> bool {
        match self {
            Response::Flat => true,
            Response::Ripple(db) => db > 1e-6 && db <= 10.0,
            Response::Steep { ripple, held } => {
                Response::Ripple(ripple).is_usable() && held > ripple + 3.0 && held <= 150.0
            }
            Response::FlatStop(held) => held > 6.0 && held <= 150.0,
            Response::FlatDelay => true,
        }
    }

    /// Is there one of this order?
    pub fn takes(self, order: usize) -> bool {
        let known = match self {
            Response::Flat | Response::Ripple(_) => (1..=MOST_ORDER).contains(&order),
            Response::Steep { .. } | Response::FlatStop(_) => {
                order % 2 == 1 && (3..=MOST_WITH_TRAPS).contains(&order)
            }
            Response::FlatDelay => (1..=MOST_OF_DELAY).contains(&order),
        };
        known && self.is_usable()
    }

    /// Of the three that are found by their poles.
    fn shape(self, order: usize) -> Option<Shape> {
        if !self.takes(order) {
            return None;
        }
        match self {
            Response::Flat | Response::Ripple(_) => None,
            Response::Steep { ripple, held } => Some(both_ripple(order, ripple, held)),
            Response::FlatStop(held) => Some(flat_then_ripple(order, held)),
            Response::FlatDelay => Some(flat_delay(order)),
        }
    }
}

/// The parts of the prototype, the first across the line, and what it ends in.
/// `None` when there is none, or none of parts that exist.
pub(super) fn parts(response: Response, order: usize) -> Option<(Vec<Part>, f64)> {
    if let Some(shape) = response.shape(order) {
        return ladder(&shape);
    }
    let g = plain(response, order)?;
    let of = |(i, v): (usize, &f64)| match i % 2 {
        0 => Part::Across(*v),
        _ => Part::Along(*v),
    };
    // A resistance behind a capacitor, a conductance behind a coil.
    let last = g[order];
    let load = if order % 2 == 1 { last } else { 1.0 / last };
    Some((g[..order].iter().enumerate().map(of).collect(), load))
}

/// The values of the elements in turn, and last what the filter ends in; `None`
/// also for those that need traps.
pub fn prototype(response: Response, order: usize) -> Option<Vec<f64>> {
    if response != Response::FlatDelay {
        return plain(response, order);
    }
    let (all, load) = parts(response, order)?;
    let value = |p: &Part| match *p {
        Part::Across(v) | Part::Along(v) => Some(v),
        Part::Trap { .. } => None,
    };
    let mut out = all.iter().map(value).collect::<Option<Vec<f64>>>()?;
    out.push(if order % 2 == 1 { load } else { 1.0 / load });
    Some(out)
}

fn plain(response: Response, order: usize) -> Option<Vec<f64>> {
    if order == 0 || !response.is_usable() {
        return None;
    }
    let n = order as f64;
    let sine = |k: usize| ((2 * k - 1) as f64 * PI / (2.0 * n)).sin();
    let mut out = Vec::with_capacity(order + 1);
    match response {
        Response::Flat => {
            out.extend((1..=order).map(|k| 2.0 * sine(k)));
            out.push(1.0);
        }
        Response::Ripple(db) => {
            // 17.37 is 40 / ln 10.
            let beta = (1.0 / (db * 10f64.ln() / 40.0).tanh()).ln();
            let gamma = (beta / (2.0 * n)).sinh();
            let b = |k: usize| gamma * gamma + (k as f64 * PI / n).sin().powi(2);
            let mut last = 2.0 * sine(1) / gamma;
            out.push(last);
            for k in 2..=order {
                last = 4.0 * sine(k - 1) * sine(k) / (b(k - 1) * last);
                out.push(last);
            }
            out.push(match order % 2 {
                1 => 1.0,
                _ => (1.0 / (0.25 * beta).tanh()).powi(2),
            });
        }
        _ => return None,
    }
    Some(out)
}

/// The least order that holds back `db` at `x` times the edge; `None` when
/// even the highest does not.
pub fn order_for(response: Response, x: f64, db: f64) -> Option<usize> {
    let held = |n: &usize| response.takes(*n) && 10.0 * (1.0 + response.ratio(*n, x)).log10() >= db;
    (1..=MOST_ORDER).find(held)
}
