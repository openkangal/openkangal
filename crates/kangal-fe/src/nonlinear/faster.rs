// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that carries more the faster it flows: how the stress of the
//! hardening curve grows with the speed of the plastic strain. Only engines
//! that step through a real time read it. Design: `docs/design/impact.md`,
//! "The speed of strain".

use super::plastic::at;
use super::Hardening;

/// The laws. A speed is that of the equivalent plastic strain, 1/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Faster {
    /// `1 + (speed / reference)^(1 / exponent)`: Cowper and Symonds, Brown
    /// University, Technical Report 28 (1957).
    Power { reference: f64, exponent: f64 },
    /// `1 + factor ln(speed / reference)`, and 1 below the reference: the part
    /// of the speed in Johnson and Cook, 7th International Symposium on
    /// Ballistics (1983).
    Log { factor: f64, reference: f64 },
}

impl Faster {
    /// How many times the stress of the curve it carries at `speed`.
    pub fn times(&self, speed: f64) -> f64 {
        match *self {
            _ if speed <= 0.0 => 1.0,
            Faster::Power {
                reference,
                exponent,
            } => 1.0 + (speed / reference).powf(1.0 / exponent),
            Faster::Log { factor, reference } => 1.0 + factor * (speed / reference).ln().max(0.0),
        }
    }

    /// How [`Faster::times`] grows with the speed, by 1/s.
    pub(super) fn growth(&self, speed: f64) -> f64 {
        match *self {
            _ if speed <= 0.0 => 0.0,
            Faster::Power {
                reference,
                exponent,
            } => (speed / reference).powf(1.0 / exponent) / (exponent * speed),
            Faster::Log { factor, reference } if speed > reference => factor / speed,
            Faster::Log { .. } => 0.0,
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        let positive = |v: f64| v > 0.0 && v.is_finite();
        match *self {
            Faster::Power {
                reference,
                exponent,
            } => positive(reference) && positive(exponent),
            Faster::Log { factor, reference } => {
                factor >= 0.0 && factor.is_finite() && positive(reference)
            }
        }
    }
}

/// The most tries to find the strain at the end of a step.
const TRIES: usize = 60;
/// The stress it is found to, as a part of the curve's.
const FOUND: f64 = 1e-10;

/// The plastic strain `x` from `from` on, reached within `seconds`, where
/// `reach - stiff (x - from)` meets the curve raised by the speed. `slow` is
/// where it meets the curve itself: the metal never flows further.
pub(super) fn meet(
    curve: &Hardening,
    law: Faster,
    from: f64,
    slow: f64,
    [reach, stiff, seconds]: [f64; 3],
) -> f64 {
    let left = |x: f64| {
        let raised = law.times((x - from) / seconds);
        reach - stiff * (x - from) - raised * at(curve, x).0
    };
    let (mut low, mut high) = ((from, left(from)), (slow, left(slow)));
    if !(low.1 > 0.0 && high.1 < 0.0) {
        return slow;
    }
    // False position; an end that stays counts half, so both close in.
    let enough = FOUND * at(curve, from).0;
    let mut stayed = 0i32;
    for _ in 0..TRIES {
        let x = low.0 + (high.0 - low.0) * low.1 / (low.1 - high.1);
        let now = left(x);
        if now.abs() <= enough {
            return x;
        }
        if now > 0.0 {
            low = (x, now);
            if stayed > 0 {
                high.1 *= 0.5;
            }
            stayed = 1;
        } else {
            high = (x, now);
            if stayed < 0 {
                low.1 *= 0.5;
            }
            stayed = -1;
        }
    }
    0.5 * (low.0 + high.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nonlinear::Beyond;

    #[test]
    fn the_laws_give_their_published_form() {
        // Twice the stress at the reference speed.
        let power = Faster::Power {
            reference: 40.4,
            exponent: 5.0,
        };
        assert!((power.times(40.4) - 2.0).abs() < 1e-12);
        assert!((power.times(32.0 * 40.4) - 3.0).abs() < 1e-12);
        let log = Faster::Log {
            factor: 0.014,
            reference: 1.0,
        };
        assert!((log.times(1000.0) - (1.0 + 0.014 * 1000f64.ln())).abs() < 1e-12);
        // Slower than the test the curve comes from it is the curve.
        assert_eq!((log.times(0.1), power.times(0.0)), (1.0, 1.0));
    }

    #[test]
    fn the_end_of_a_step_lies_on_the_raised_curve() {
        let curve = Hardening::table(vec![[0.0, 300.0], [0.1, 400.0], [1.0, 500.0]], Beyond::Hold);
        let laws = [
            Faster::Power {
                reference: 40.4,
                exponent: 5.0,
            },
            Faster::Log {
                factor: 0.03,
                reference: 1.0,
            },
        ];
        for law in laws {
            for seconds in [1e-9, 1e-7, 1e-3] {
                let (from, stiff, reach) = (0.05, 240e3, 900.0);
                let slow = from + (reach - at(&curve, from).0) / stiff;
                let x = meet(&curve, law, from, slow, [reach, stiff, seconds]);
                assert!(x >= from && x <= slow);
                let carried = law.times((x - from) / seconds) * at(&curve, x).0;
                let left = reach - stiff * (x - from);
                assert!((carried - left).abs() < 1e-6 * left, "{law:?} {seconds}");
            }
        }
    }
}
