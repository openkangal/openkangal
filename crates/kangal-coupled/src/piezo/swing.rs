// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a voltage that swings does: the current it drives and the ways of the
//! nodes, at one frequency after the other.

use super::model::{Drive, Equations, Of, PiezoModel};
use crate::error::CoupledError;
use crate::Stopped;
use kangal_field::vec3::V3;
use kangal_linsolve::c64;
use std::f64::consts::TAU;

/// C in a N·mm/V.
const CHARGE: f64 = 1e-3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtFrequency {
    /// Hz.
    pub frequency: f64,
    /// Voltage over current, Ω: in step and a quarter of a turn ahead.
    pub impedance: [f64; 2],
    /// mm, the largest way of a node at the voltage of the model.
    pub moved: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Swing {
    pub all: Vec<AtFrequency>,
    /// The frequency with the least impedance, and how far each node swings there,
    /// mm.
    pub at_least: f64,
    pub moved: Vec<V3>,
}

/// The one electrode with a voltage that is not 0; the others are at 0 or open.
fn driven(model: &PiezoModel) -> Result<(usize, f64), CoupledError> {
    let all = model.electrodes.iter().enumerate();
    let mut on = all.filter_map(|(k, e)| match e.drive {
        Drive::Voltage(v) if v != 0.0 => Some((k, v)),
        _ => None,
    });
    let grounded = model
        .electrodes
        .iter()
        .any(|e| e.drive == Drive::Voltage(0.0));
    match (on.next(), on.next()) {
        (Some(one), None) if grounded => Ok(one),
        _ => Err(CoupledError::bad(
            "the impedance is that between one electrode with a voltage and the others at 0 V: \
             give one a voltage that is not 0 and at least one 0 V",
        )),
    }
}

pub fn swing(
    model: &PiezoModel,
    frequencies: &[f64],
    stopped: Stopped,
) -> Result<Swing, CoupledError> {
    let (one, volts) = driven(model)?;
    if frequencies.is_empty() || !frequencies.iter().all(|f| *f > 0.0 && f.is_finite()) {
        return Err(CoupledError::bad("a frequency is not above 0"));
    }
    let drives: Vec<Option<f64>> = (model.electrodes.iter())
        .map(|e| match e.drive {
            Drive::Voltage(v) => Some(v),
            Drive::Open => None,
        })
        .collect();
    let eq = Equations::new(model, &drives, true, stopped)?;
    let rest = eq.numbers(Of::Rest, stopped)?;
    let loss = eq.numbers(Of::Loss, stopped)?;
    let mass = eq.numbers(Of::Mass, stopped)?;
    let mut out = Swing::default();
    let mut least = f64::MAX;
    for f in frequencies {
        if stopped() {
            return Err(CoupledError::Stopped);
        }
        let square = (TAU * f).powi(2);
        let at = |k: f64, l: f64, m: f64| c64::new(k - square * m, l);
        let each = rest.values.iter().zip(&loss.values).zip(&mass.values);
        let values = each.map(|((k, l), m)| at(*k, *l, *m)).collect();
        let each = rest.right.iter().zip(&loss.right).zip(&mass.right);
        let right: Vec<c64> = each.map(|((k, l), m)| at(*k, *l, *m)).collect();
        let x = eq.system.factor(values, stopped)?.solve(&right)?;
        let part = |of: fn(&c64) -> f64| x.iter().map(of).collect::<Vec<f64>>();
        // The given voltage is in step with itself.
        let (re, im) = (
            eq.system.spread(&part(|v| v.re), true),
            eq.system.spread(&part(|v| v.im), false),
        );
        // K x with K = rest + j loss; the mass has no part in the charges.
        let [rr, ri] = [&re, &im].map(|x| eq.charges(&eq.left(x, Of::Rest))[one]);
        let [lr, li] = [&re, &im].map(|x| eq.charges(&eq.left(x, Of::Loss))[one]);
        let charge = c64::new(rr - li, ri + lr);
        let current = c64::new(0.0, TAU * f * CHARGE) * charge;
        let z = c64::new(volts, 0.0) / current;
        let ways: Vec<V3> = (eq.moved(&re).iter().zip(eq.moved(&im)))
            .map(|(a, b)| [0, 1, 2].map(|k| a[k].hypot(b[k])))
            .collect();
        let sizes = ways.iter().map(|w| kangal_field::vec3::norm(*w));
        let moved = sizes.fold(0.0, kangal_field::larger);
        if z.norm() < least {
            least = z.norm();
            (out.at_least, out.moved) = (*f, ways);
        }
        out.all.push(AtFrequency {
            frequency: *f,
            impedance: [z.re, z.im],
            moved,
        });
    }
    Ok(out)
}
