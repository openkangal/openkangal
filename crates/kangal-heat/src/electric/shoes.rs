// SPDX-License-Identifier: AGPL-3.0-or-later
//! Terminals of one voltage that is not known, only their current is: a
//! cable shoe on a bar. The potential is the sum of the one with all of them
//! at zero and of one for each of them alone, as large as makes the currents
//! right. All of these have the same matrix, so its factor serves them all.

use super::model::{Circuit, Drive};
use crate::curve::{Amount, Moment};
use crate::error::HeatError;
use crate::settle::Settler;

pub(crate) struct Shoe {
    /// Its place among the terminals.
    pub terminal: usize,
    current: Amount,
}

pub(crate) fn shoes(circuit: &Circuit) -> Vec<Shoe> {
    let all = circuit.terminals.iter().enumerate();
    all.filter_map(|(terminal, t)| match &t.drive {
        Drive::CurrentAtOneVoltage(current) => Some(Shoe {
            terminal,
            current: current.clone(),
        }),
        _ => None,
    })
    .collect()
}

/// The current into the bodies through each of `shoes`.
fn currents(
    settler: &mut Settler,
    shoes: &[Shoe],
    moment: Moment,
    volts: &[f64],
) -> Result<Vec<f64>, HeatError> {
    let (entering, _) = settler.unbalanced(moment, volts, None)?;
    let holds = &settler.system.holds;
    let of = |s: &Shoe| {
        let own = holds.iter().zip(&entering);
        let own = own.filter(|(h, _)| **h == Some(s.terminal as u32));
        own.map(|(_, i)| i).sum::<f64>()
    };
    Ok(shoes.iter().map(of).collect())
}

/// Lifts `volts`, found with the shoes at zero, to where each shoe carries
/// its current.
pub(crate) fn lift(
    settler: &mut Settler,
    shoes: &[Shoe],
    moment: Moment,
    volts: &mut [f64],
) -> Result<(), HeatError> {
    if shoes.is_empty() {
        return Ok(());
    }
    let before = currents(settler, shoes, moment, volts)?;
    let mut alone = Vec::new();
    let mut conductance = Vec::new();
    for s in shoes {
        let mut raised = volts.to_vec();
        for (v, h) in raised.iter_mut().zip(&settler.system.holds) {
            if *h == Some(s.terminal as u32) {
                *v += 1.0;
            }
        }
        settler.follow(moment, &mut raised)?;
        let mut row = currents(settler, shoes, moment, &raised)?;
        row.iter_mut().zip(&before).for_each(|(i, b)| *i -= b);
        conductance.push(row);
        raised.iter_mut().zip(&*volts).for_each(|(r, v)| *r -= v);
        alone.push(raised);
    }
    let missing = shoes.iter().zip(&before);
    let missing = missing
        .map(|(s, b)| s.current.at(moment) - b)
        .collect::<Vec<f64>>();
    let levels = solve(conductance, missing);
    for (level, part) in levels.iter().zip(&alone) {
        volts
            .iter_mut()
            .zip(part)
            .for_each(|(v, p)| *v += level * p);
    }
    Ok(())
}

/// Solves symmetric equations above zero, which these are where every
/// conductor has a level.
fn solve(mut a: Vec<Vec<f64>>, mut right: Vec<f64>) -> Vec<f64> {
    let n = right.len();
    for k in 0..n {
        let (row, known) = (a[k].clone(), right[k]);
        for (below, r) in a.iter_mut().zip(&mut right).skip(k + 1) {
            let part = below[k] / row[k];
            below.iter_mut().zip(&row).for_each(|(x, y)| *x -= part * y);
            *r -= part * known;
        }
    }
    for k in (0..n).rev() {
        let known: f64 = (k + 1..n).map(|j| a[k][j] * right[j]).sum();
        right[k] = (right[k] - known) / a[k][k];
    }
    right
}
