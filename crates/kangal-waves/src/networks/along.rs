// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where along a line its impedance changes: what comes back from a step sent
//! into it, out of what it throws back over the frequency.

use super::resampled;
use crate::touchstone::Table;
use crate::Matrix;
use faer::c64;
use std::f64::consts::PI;

/// How steeply the high end is faded out, which keeps a step from ringing.
const FADE: f64 = 6.0;
const MOST: usize = 2000;

#[derive(Clone, Debug, PartialEq)]
pub struct Along {
    /// The time there and back, s, and the impedance, ohm. True up to the
    /// first strong change; behind it a part of the step is gone.
    pub points: Vec<[f64; 2]>,
    /// Two changes nearer than this time melt into one.
    pub melts: f64,
}

/// The modified Bessel function of order 0.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..60 {
        term *= (0.5 * x / f64::from(k)).powi(2);
        sum += term;
    }
    sum
}

/// What port `i` throws back at even steps from 0 on. Below the first
/// frequency it is a straight line to a real value at 0.
fn even(table: &Table, i: usize) -> Option<(f64, Vec<c64>)> {
    let points = &table.points;
    let (first, last) = (points.first()?.0, points.last()?.0);
    if points.len() < 3 || i >= points[0].1.size || !(last > first && first >= 0.0) {
        return None;
    }
    let step = (last - first) / (points.len() - 1) as f64;
    let count = ((last / step).round() as usize).clamp(8, MOST);
    let step = last / count as f64;
    let begin = points[0].1.at(i, i);
    let at_rest = match first > 0.0 {
        true => {
            let slope = (points[1].1.at(i, i) - begin) / (points[1].0 - first);
            c64::new((begin - slope * first).re.clamp(-1.0, 1.0), 0.0)
        }
        false => c64::new(begin.re, 0.0),
    };
    let own = |n: usize| (n as f64 * step).min(last);
    let inside: Vec<f64> = (0..=count).map(own).filter(|f| *f >= first).collect();
    let low = count + 1 - inside.len();
    let read = |s: &Matrix| s.at(i, i);
    let mut all: Vec<c64> = (0..low)
        .map(|n| at_rest + (begin - at_rest) * (own(n) / first))
        .collect();
    all.extend(resampled(table, &inside)?.points.iter().map(|p| read(&p.1)));
    all[0] = at_rest;
    Some((step, all))
}

/// Seen from port `i` of `table`.
pub fn along(table: &Table, i: usize) -> Option<Along> {
    let (step, mut all) = even(table, i)?;
    let n = all.len() - 1;
    let whole = bessel(FADE);
    for (k, s) in all.iter_mut().enumerate() {
        let x = k as f64 / n as f64;
        *s *= bessel(FADE * (1.0 - x * x).max(0.0).sqrt()) / whole;
    }
    // One period of the answer to a blow, from half of it before the time 0.
    let blow = |m: i64| {
        let turn = c64::from_polar(1.0, PI * m as f64 / n as f64);
        let mut phase = turn;
        let mut sum = all[0].re;
        for s in &all[1..n] {
            sum += 2.0 * (*s * phase).re;
            phase *= turn;
        }
        (sum + (all[n] * phase).re) / (2 * n) as f64
    };
    let half = n as i64;
    let mut sum: f64 = (-half..0).map(blow).sum();
    let each = 1.0 / (2.0 * n as f64 * step);
    let mut points = Vec::with_capacity(n / 2 + 1);
    for m in 0..=half / 2 {
        sum += blow(m);
        let r = sum.clamp(-0.9999, 0.9999);
        let z = table.resistance * (1.0 + r) / (1.0 - r);
        points.push([m as f64 * each, z]);
    }
    Some(Along {
        points,
        melts: 1.0 / (n as f64 * step),
    })
}
