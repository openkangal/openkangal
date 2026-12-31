// SPDX-License-Identifier: AGPL-3.0-or-later
//! The constants of a cell from a measured discharge with changes of the
//! current in it.
//!
//! The voltage is `U(charge) - I R0 - u1`, with `u1` following the current
//! after the time `t1`. For a given `t1` that is linear in the open voltage
//! at some charges, in R0 and in R1, so those come from least squares and
//! only `t1` is searched for. With one current all the time R0 cannot be
//! told from the open voltage; the squares then have no answer and the
//! measurement is refused.

use crate::cell::{Cell, Lag};
use crate::curve::{Curve, Map};
use crate::error::BatteryError;
use crate::HOUR;
use kangal_calibrate::least::{left, squares};
use kangal_calibrate::search::lowest;

/// Points of the open voltage at most.
const KNOTS: usize = 9;

/// What was measured.
#[derive(Clone, Debug, PartialEq)]
pub struct Discharge {
    /// s, A, V by time.
    pub points: Vec<[f64; 3]>,
    /// The charge at the start, and the temperature, K.
    pub charge: f64,
    pub kelvin: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    pub cell: Cell,
    /// ohm, ohm, s.
    pub series: f64,
    pub slow: f64,
    pub time: f64,
    /// V: the root of the mean square off, and the most.
    pub mean_off: f64,
    pub most_off: f64,
    /// The charges it was measured at.
    pub charges: [f64; 2],
}

/// `cell` with its open voltage and resistances as `measured`; its capacity
/// must be right.
pub fn fit(cell: &Cell, measured: &Discharge) -> Result<Fitted, BatteryError> {
    let p = &measured.points;
    let sound = p.iter().flatten().all(|v| v.is_finite())
        && p.windows(2).all(|w| w[0][0] <= w[1][0])
        && p.iter().all(|r| r[2] > 0.0);
    if !sound || p.len() < 12 || !(cell.capacity > 0.0) {
        return BatteryError::input(
            "a measured discharge needs twelve points or more by rising time, with time, current \
             and a voltage above zero",
        );
    }
    let mean = |w: &[[f64; 3]]| 0.5 * (w[0][1] + w[1][1]);
    let mut charge = vec![measured.charge];
    for w in p.windows(2) {
        let gone = mean(w) * (w[1][0] - w[0][0]) / (HOUR * cell.capacity);
        charge.push(charge[charge.len() - 1] - gone);
    }
    let low = charge.iter().copied().fold(f64::INFINITY, f64::min);
    let high = charge.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if low < -0.02 || high > 1.02 {
        return BatteryError::input(format!(
            "the measured discharge takes the charge from {:.0} % to {:.0} %: its capacity, its \
             first charge or its currents are wrong",
            100.0 * high,
            100.0 * low
        ));
    }
    if high - low < 0.02 {
        return BatteryError::input("the measured discharge takes too little of the charge");
    }
    let knots = KNOTS.min(p.len() / 6).max(2);
    let place = |k: usize| low + (high - low) * k as f64 / (knots - 1) as f64;
    let volts: Vec<f64> = p.iter().map(|r| r[2]).collect();
    // Of the open voltage at the knots, then the two resistances.
    let rows = |time: f64| -> Vec<Vec<f64>> {
        let mut slow = 0.0;
        (0..p.len())
            .map(|k| {
                if k > 0 {
                    let w = &p[k - 1..=k];
                    let keeps = (-(w[1][0] - w[0][0]) / time).exp();
                    slow = mean(w) + (slow - mean(w)) * keeps;
                }
                let mut row = vec![0.0; knots + 2];
                let at = (charge[k] - low) / (high - low) * (knots - 1) as f64;
                let first = (at as usize).min(knots - 2);
                row[first] = 1.0 - (at - first as f64);
                row[first + 1] = at - first as f64;
                row[knots] = -p[k][1];
                row[knots + 1] = -slow;
                row
            })
            .collect()
    };
    let span = p[p.len() - 1][0] - p[0][0];
    let step = span / p.len() as f64;
    let off = |time: f64| {
        let rows = rows(time);
        let mut x = squares(&rows, &volts)?;
        if x[knots + 1] < 0.0 {
            // No part lags: the same without its column.
            let less: Vec<Vec<f64>> = rows.iter().map(|r| r[..=knots].to_vec()).collect();
            x = squares(&less, &volts)?;
            x.push(0.0);
        }
        Some((left(&rows, &volts, &x), x))
    };
    let of = |x: &[f64]| match x[0].exp() {
        t if t < 0.2 * step || t > span => f64::INFINITY,
        t => off(t).map_or(f64::INFINITY, |o| o.0),
    };
    let starts = [2.0 * step, (step * span).sqrt(), 0.3 * span];
    let found = starts.map(|t| lowest(&[t.ln()], &[0.7], of));
    let best = found.into_iter().min_by(|a, b| a.1.total_cmp(&b.1));
    let time = best.filter(|b| b.1.is_finite()).map(|b| b.0[0].exp());
    let none = || {
        BatteryError::Input(
            "the resistance cannot be told from the open voltage: the measurement needs changes \
             of the current, such as pulses or rests, all along the discharge"
                .into(),
        )
    };
    let time = time.ok_or_else(none)?;
    let (_, x) = off(time).ok_or_else(none)?;
    let (series, slow) = (x[knots], x[knots + 1]);
    if !(series > 0.0) {
        return Err(none());
    }
    let mut open: Vec<[f64; 2]> = (0..knots).map(|k| [place(k), x[k]]).collect();
    let falls = open
        .windows(2)
        .map(|w| w[0][1] - w[1][1])
        .fold(0.0, kangal_field::larger);
    if falls > 0.02 {
        return BatteryError::input(format!(
            "the open voltage of the measured discharge would rise by {:.0} mV while the charge \
             falls: the sign of the currents, the capacity or the times are wrong",
            1e3 * falls
        ));
    }
    for k in 1..knots {
        open[k][1] = open[k][1].max(open[k - 1][1]);
    }
    let rows = rows(time);
    let each = rows.iter().zip(&volts).map(|(row, v)| {
        let own: f64 = row.iter().zip(&x).map(|(a, b)| a * b).sum();
        (own - v).abs()
    });
    let each: Vec<f64> = each.collect();
    let mean_off = (each.iter().map(|e| e * e).sum::<f64>() / each.len() as f64).sqrt();
    let open = Curve::new(open).ok_or_else(none)?;
    let lags = (slow > 0.0).then(|| Lag {
        resistance: Map::constant(slow),
        time: Map::constant(time),
    });
    Ok(Fitted {
        cell: Cell {
            open,
            series: Map::constant(series),
            lags: lags.into_iter().collect(),
            measured: None,
            ..cell.clone()
        },
        series,
        slow,
        time,
        mean_off,
        most_off: each.iter().copied().fold(0.0, kangal_field::larger),
        charges: [low, high],
    })
}
