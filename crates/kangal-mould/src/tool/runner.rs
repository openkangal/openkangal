// SPDX-License-Identifier: AGPL-3.0-or-later
//! A main runner with taps on it: the radius of every tap so that the melt asks
//! for the same pressure at each gate while the same flow goes into each. Melt
//! that thins by a power of the rate, in round pipes, without cooling.

use super::above_zero;
use std::f64::consts::PI;

/// Stress = `thickness` x rate ^ `power`: MPa s^n; 1: melt that does not thin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PowerLaw {
    pub thickness: f64,
    pub power: f64,
}

impl PowerLaw {
    fn sound(&self) -> bool {
        above_zero(&[self.thickness, self.power]) && self.power <= 1.0
    }

    /// (3 n + 1)/n Q/pi: the rate at the wall times the radius cubed.
    fn rate(&self, flow: f64) -> f64 {
        (3.0 * self.power + 1.0) / self.power * flow / PI
    }
}

/// The pressure a round pipe takes for `flow` mm3/s.
pub fn pressure(melt: PowerLaw, flow: f64, radius: f64, length: f64) -> Option<f64> {
    let sound = melt.sound() && above_zero(&[flow, radius, length]);
    let rate = melt.rate(flow) / radius.powi(3);
    sound.then(|| 2.0 * melt.thickness * length / radius * rate.powf(melt.power))
}

/// The radius at which it takes `pressure`.
pub fn radius_for(melt: PowerLaw, flow: f64, pressure: f64, length: f64) -> Option<f64> {
    let sound = melt.sound() && above_zero(&[flow, pressure, length]);
    let per = 2.0 * melt.thickness * length / pressure;
    let n = melt.power;
    sound.then(|| (per * melt.rate(flow).powf(n)).powf(1.0 / (1.0 + 3.0 * n)))
}

/// A main with equal stretches, a tap at the end of each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Branches {
    pub melt: PowerLaw,
    pub taps: usize,
    /// Into each tap, mm3/s.
    pub flow: f64,
    pub main_radius: f64,
    /// Of the main from tap to tap.
    pub stretch: f64,
    pub tap_length: f64,
    /// Of the last tap; the others follow.
    pub last_radius: f64,
}

/// The radius of every tap, in the order the melt comes to them, and the
/// pressure from the first tap on.
pub fn balance(b: &Branches) -> Option<(Vec<f64>, f64)> {
    if b.taps == 0 {
        return None;
    }
    let last = pressure(b.melt, b.flow, b.last_radius, b.tap_length)?;
    let mut radii = vec![b.last_radius];
    let mut need = last;
    // Backwards: each stretch carries what the taps behind it take.
    for behind in 1..b.taps {
        need += pressure(b.melt, b.flow * behind as f64, b.main_radius, b.stretch)?;
        radii.push(radius_for(b.melt, b.flow, need, b.tap_length)?);
    }
    radii.reverse();
    Some((radii, need))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_ask_for_the_same_pressure() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 6e-5, "{a} {b}");
        for (thickness, power, main, tap, radii) in [
            (200e-6, 1.0, [0.9947, 0.4974], 3.1831, [1.8167, 1.9287]),
            (0.01, 0.35, [1.8216, 1.4292], 2.3674, [1.3120, 1.5884]),
        ] {
            let melt = PowerLaw { thickness, power };
            near(pressure(melt, 10_000.0, 4.0, 50.0).unwrap(), main[0]);
            near(pressure(melt, 5000.0, 4.0, 50.0).unwrap(), main[1]);
            near(pressure(melt, 5000.0, 2.0, 20.0).unwrap(), tap);
            let b = Branches {
                melt,
                taps: 3,
                flow: 5000.0,
                main_radius: 4.0,
                stretch: 50.0,
                tap_length: 20.0,
                last_radius: 2.0,
            };
            let (r, need) = balance(&b).unwrap();
            near(r[0], radii[0]);
            near(r[1], radii[1]);
            near(r[2], 2.0);
            // Each way to a gate takes the same.
            let first = pressure(melt, 5000.0, r[0], 20.0).unwrap();
            let second = pressure(melt, 5000.0, r[1], 20.0).unwrap();
            assert!((first - need).abs() < 1e-9 * need);
            let main = pressure(melt, 10_000.0, 4.0, 50.0).unwrap();
            assert!((main + second - need).abs() < 1e-9 * need);
        }
    }

    #[test]
    fn a_melt_that_does_not_thin_follows_the_pipe_law() {
        let melt = PowerLaw {
            thickness: 200e-6,
            power: 1.0,
        };
        let want = 8.0 * 200e-6 * 50.0 * 5000.0 / (PI * 256.0);
        assert!((pressure(melt, 5000.0, 4.0, 50.0).unwrap() - want).abs() < 1e-12);
        assert_eq!(pressure(melt, 0.0, 4.0, 50.0), None);
        let thickens = PowerLaw { power: 1.4, ..melt };
        assert_eq!(radius_for(thickens, 5000.0, 1.0, 50.0), None);
    }
}
