// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equal wheel: which waves a load drives, at which frequencies they
//! answer and how much.

use super::dense::{negatives, solve};
use super::RoundModel;
use crate::{Complex, ResponseError};

/// The waves a load drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Driven {
    pub diameters: usize,
    /// The wave runs the other way than the shapes say: with the turning.
    pub back: bool,
}

/// What `order` loads around a wheel of `count` sectors drive: a wheel has no
/// finer waves than half its sectors, so higher orders look like lower ones.
pub fn driven(order: usize, count: usize) -> Driven {
    let left = order % count;
    let back = 2 * left > count;
    Driven {
        diameters: if back { count - left } else { left },
        back,
    }
}

/// The ways a wave of `diameters` can run around a wheel of `count` sectors:
/// two, or one when it stands.
pub fn ways(diameters: usize, count: usize) -> impl Iterator<Item = Driven> {
    let both = diameters != 0 && 2 * diameters != count;
    let all = [false, true].into_iter().take(1 + usize::from(both));
    all.map(move |back| Driven { diameters, back })
}

/// The longest a point gets from its place that moves by the real part of
/// `x exp(i w t)`.
pub fn swing(x: &[Complex; 3]) -> f64 {
    let size: f64 = x.iter().map(|c| c.along(*c)).sum();
    let mut square = Complex::ZERO;
    x.iter().for_each(|c| square += *c * *c);
    (0.5 * (size + square.amplitude())).max(0.0).sqrt()
}

/// Halvings of the way to a frequency.
const ROUNDS: usize = 60;

impl RoundModel {
    /// The waves of `d`, by their numbers in the model.
    pub fn block(&self, d: Driven) -> Vec<usize> {
        let own = |i: &usize| self.waves[*i].diameters == d.diameters;
        (0..self.waves.len()).filter(own).collect()
    }

    /// `K - w² + i w G` of the waves of `d`; with the damping and the stream or
    /// without both.
    pub(super) fn equations(
        &self,
        d: Driven,
        block: &[usize],
        omega: Complex,
        damped: bool,
    ) -> Vec<Complex> {
        let mut out = Vec::with_capacity(block.len() * block.len());
        for &a in block {
            for &b in block {
                let mut v = self.whirl(a, b, d.back, omega);
                if a == b {
                    let k = match damped {
                        true => self.damped(a),
                        false => self.waves[a].omega2.into(),
                    };
                    v = v + k - omega * omega;
                }
                if damped {
                    v = v - self.blown(a, b, d.back);
                }
                out.push(v);
            }
        }
        out
    }

    /// The frequencies of the waves that `order` drives, rad/s, rising, as the
    /// wheel feels them, with the Coriolis forces.
    pub fn frequencies(&self, order: usize) -> Result<Vec<f64>, ResponseError> {
        self.frequencies_of(driven(order, self.count))
    }

    /// The same of the waves of `d`.
    pub fn frequencies_of(&self, d: Driven) -> Result<Vec<f64>, ResponseError> {
        self.check()?;
        let block = self.block(d);
        // Each direction of motion has one frequency above zero, so the
        // number of those passed only grows.
        let passed = |w: f64| negatives(self.equations(d, &block, w.into(), false), block.len());
        let squares = block.iter().map(|&i| self.waves[i].omega2);
        let mut top = 2.0 * squares.fold(0.0, kangal_field::larger).sqrt();
        while passed(top) < block.len() && top.is_finite() {
            top *= 2.0;
        }
        let find = |number: usize| {
            let [mut low, mut high] = [0.0, top];
            for _ in 0..ROUNDS {
                let middle = 0.5 * (low + high);
                match passed(middle) > number {
                    true => high = middle,
                    false => low = middle,
                }
            }
            0.5 * (low + high)
        };
        Ok((0..block.len()).map(find).collect())
    }

    /// The weights of the waves `order` drives, in the order of
    /// [`RoundModel::block`], when the wheel is shaken at `omega`, rad/s.
    /// `force`: `uᴴ F` of every wave of the model that runs as its shape says
    /// and `uᵀ F` when it runs back ([`Driven::back`]), `F` the load on the
    /// first sector.
    pub fn answer(
        &self,
        order: usize,
        force: &[Complex],
        omega: f64,
    ) -> Result<Vec<Complex>, ResponseError> {
        self.check()?;
        if force.len() != self.waves.len() {
            return Err(ResponseError::BadValue("the forces on the waves"));
        }
        let d = driven(order, self.count);
        let block = self.block(d);
        let own = block.iter().map(|&i| force[i]).collect();
        solve(self.equations(d, &block, omega.into(), true), own)
            .ok_or(ResponseError::BadValue("the waves of the wheel"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Wave;
    use super::*;

    #[test]
    fn an_order_drives_the_wave_its_number_leaves() {
        let of = |order, count| {
            let d = driven(order, count);
            (d.diameters, d.back)
        };
        assert_eq!(of(11, 12), (1, true));
        assert_eq!(of(13, 12), (1, false));
        assert_eq!([of(24, 12), of(6, 12)], [(0, false), (6, false)]);
    }

    #[test]
    fn the_swing_is_the_half_axis_of_the_ellipse() {
        let c = Complex::new;
        // A circle of 2, and a line of 5 whatever the phase.
        let circle = [c(2.0, 0.0), c(0.0, 2.0), Complex::ZERO];
        assert!((swing(&circle) - 2.0).abs() < 1e-14);
        let turned = Complex::turned(0.7);
        let line = [turned * 3.0, turned * 4.0, Complex::ZERO];
        assert!((swing(&line) - 5.0).abs() < 1e-14);
    }

    /// A mass on a ring that turns, sprung alike along and around: seen from
    /// the ring its circles have `w0 +- W`, and at resonance the damping alone
    /// holds against the load.
    #[test]
    fn coriolis_forces_part_the_two_ways() {
        let (w0, turns, z) = (100.0_f64, 7.0, 0.01);
        // The softening of the turning is in the stiffness: w0² - W².
        let square = w0 * w0 - turns * turns;
        // u = (1, i) / sqrt 2 along and around: 2 W uᴴ (axis x u) = -2 W i.
        let model = RoundModel {
            count: 8,
            waves: vec![Wave {
                diameters: 1,
                omega2: square,
            }],
            turning: vec![Complex::new(0.0, -2.0 * turns)],
            elastic: Vec::new(),
            damping: z,
            stream: Default::default(),
        };
        let [ahead, back] = [1, 7].map(|k| model.frequencies(k).unwrap()[0]);
        // w² - 2 W w - (w0² - W²) = 0 and its mirror image.
        assert!((ahead - (w0 + turns)).abs() < 1e-9, "{ahead}");
        assert!((back - (w0 - turns)).abs() < 1e-9, "{back}");
        let q = model.answer(1, &[Complex::from(3.0)], ahead).unwrap()[0];
        let want = 3.0 / (2.0 * z * square);
        assert!((q.amplitude() / want - 1.0).abs() < 1e-9);
    }
}
