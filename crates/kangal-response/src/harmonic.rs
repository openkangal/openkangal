// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steady motion under loads that swing with one frequency.
//!
//! Mode `k` with the force `f` on it moves by
//! `f / (w_k² (1 + i g) - w² + 2 i z w_k w)`, `g` the loss factor and `z` the
//! viscous ratio. The modes that are not there follow as if at rest.

use crate::excitation::check_forces;
use crate::patterns::fits;
use crate::{Complex, Drive, Excitation, Frame, Layout, Modes, Quantity, ResponseError};
use std::f64::consts::TAU;

/// The weights at every frequency.
#[derive(Clone, Debug)]
pub struct Harmonic {
    layout: Layout,
    /// Hz.
    pub frequencies: Vec<f64>,
    /// Per frequency the displacement of each mode, then of each excitation
    /// the weight of its rest, then the acceleration of its base.
    rows: Vec<Vec<Complex>>,
}

/// An excitation whose curve is at 1, as a force or as an acceleration of the
/// base.
pub(crate) fn as_acceleration(drive: Drive, omega: f64) -> Complex {
    let turned = Complex::I * omega;
    match drive {
        Drive::Force | Drive::Base(Quantity::Acceleration) => Complex::ONE,
        Drive::Base(Quantity::Velocity) => turned,
        Drive::Base(Quantity::Displacement) => turned * turned,
    }
}

/// The response at `frequencies`, Hz.
pub fn harmonic(
    modes: &Modes,
    excitations: &[Excitation],
    frequencies: &[f64],
    stopped: &dyn Fn() -> bool,
) -> Result<Harmonic, ResponseError> {
    excitations.iter().try_for_each(|e| e.check(modes.len()))?;
    if !frequencies.iter().all(|f| *f >= 0.0 && f.is_finite()) {
        return Err(ResponseError::BadValue("a frequency"));
    }
    let mut rows = Vec::with_capacity(frequencies.len());
    for f in frequencies {
        if stopped() {
            return Err(ResponseError::Stopped);
        }
        rows.push(row(modes, excitations, *f)?);
    }
    Ok(Harmonic {
        layout: Layout {
            modes: modes.len(),
            excitations: excitations.len(),
        },
        frequencies: frequencies.to_vec(),
        rows,
    })
}

fn row(modes: &Modes, excitations: &[Excitation], f: f64) -> Result<Vec<Complex>, ResponseError> {
    let omega = TAU * f;
    let value =
        |e: &Excitation| as_acceleration(e.drive, omega) * Complex::turned(e.phase) * e.curve.at(f);
    let values: Vec<Complex> = excitations.iter().map(value).collect();
    let mut row = Vec::with_capacity(modes.len() + 2 * excitations.len());
    for k in 0..modes.len() {
        let mut force = Complex::ZERO;
        for (e, v) in excitations.iter().zip(&values) {
            force += *v * e.forces[k];
        }
        row.push(if force == Complex::ZERO {
            force
        } else {
            force * modes.transfer(k, omega).ok_or(ResponseError::Undamped(k))?
        });
    }
    row.extend(values.iter().map(|v| *v / modes.loss()));
    row.extend(
        (excitations.iter().zip(&values)).map(|(e, v)| match e.drive {
            Drive::Base(_) => *v,
            Drive::Force => Complex::ZERO,
        }),
    );
    Ok(row)
}

impl Harmonic {
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// The weights of the patterns at frequency number `i`. At 0 Hz a base
    /// that accelerates runs away: its displacement seen from outside is not
    /// a number then.
    pub fn weights(&self, i: usize, quantity: Quantity, frame: Frame) -> Vec<Complex> {
        let omega = TAU * self.frequencies[i];
        // `(i w)^n`: from the displacement to its derivatives.
        let turned = Complex::I * omega;
        let factor = (0..quantity.order()).fold(Complex::ONE, |c, _| c * turned);
        let mut out = self.rows[i].clone();
        let (inner, carried) = out.split_at_mut(self.layout.carried(0));
        inner.iter_mut().for_each(|w| *w = *w * factor);
        for w in carried.iter_mut().filter(|w| **w != Complex::ZERO) {
            *w = match (frame, quantity) {
                (Frame::Relative, _) => Complex::ZERO,
                (_, Quantity::Acceleration) => *w,
                _ => *w * factor / Complex::from(-omega * omega),
            };
        }
        out
    }

    /// One value over all frequencies: `patterns` has its number in each
    /// pattern.
    pub fn curve(
        &self,
        patterns: &[f64],
        quantity: Quantity,
        frame: Frame,
    ) -> Result<Vec<Complex>, ResponseError> {
        fits(patterns.len(), self.layout.count())?;
        let at = |i: usize| {
            let mut sum = Complex::ZERO;
            for (w, p) in self.weights(i, quantity, frame).iter().zip(patterns) {
                sum += *w * *p;
            }
            sum
        };
        Ok((0..self.rows.len()).map(at).collect())
    }

    /// How well the motion of the modes meets the equation of motion at
    /// frequency number `i`: the work the loads do against what the damping
    /// takes, relative. `load` is the only excitation. About 1e-12 for a
    /// sound result.
    pub fn power_balance(
        &self,
        i: usize,
        modes: &Modes,
        load: &Excitation,
    ) -> Result<f64, ResponseError> {
        check_forces(&load.forces, modes.len())?;
        let f = self.frequencies[i];
        let (omega, value) = (TAU * f, self.rows[i][self.layout.rest(0)] * modes.loss());
        let (mut given, mut taken) = (0.0, 0.0);
        for (k, q) in self.rows[i][..modes.len()].iter().enumerate() {
            let own = modes.omega(k);
            let speed = *q * (Complex::I * omega);
            given += 0.5 * (value * load.forces[k]).along(speed);
            // Structural damping takes with the displacement, viscous damping
            // with the speed.
            taken += 0.5 * modes.viscous_rate(k) * speed.along(speed);
            taken += 0.5 * modes.loss().im * own * own * omega * q.along(*q);
        }
        Ok(if given == 0.0 {
            taken.abs()
        } else {
            (taken / given - 1.0).abs()
        })
    }
}
