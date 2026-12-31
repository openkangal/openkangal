// SPDX-License-Identifier: AGPL-3.0-or-later
//! One thin plate in an endless stream, in closed form: Theodorsen, NACA
//! report 496 (1935); for gusts Sears, J. Aeronaut. Sci. 8 (1941).

use super::{Push, Pushes};
use crate::Complex;
use std::f64::consts::{FRAC_2_PI, PI};

/// Euler's constant.
const EULER: f64 = 0.577_215_664_901_532_9;
/// Terms of the series; enough for the arguments up to 10 used here.
const TERMS: usize = 45;

/// Bessel's functions `[J0, J1, Y0, Y1]` of `x` above 0 by their series.
fn bessel(x: f64) -> [f64; 4] {
    let half = 0.5 * x;
    let square = half * half;
    let [mut j0, mut j1, mut y0, mut y1] = [0.0; 4];
    // (-1)^m (x/2)^2m / m!², and the same over (m + 1).
    let mut term = 1.0;
    // 1 + 1/2 + .. + 1/m.
    let mut sum = 0.0;
    for m in 0..TERMS {
        let next = (m + 1) as f64;
        if m > 0 {
            term *= -square / (m * m) as f64;
            sum += 1.0 / m as f64;
        }
        let one = half * term / next;
        j0 += term;
        j1 += one;
        y0 -= term * sum;
        y1 += one * (sum + sum + 1.0 / next - 2.0 * EULER);
    }
    let log = half.ln();
    [
        j0,
        j1,
        FRAC_2_PI * ((log + EULER) * j0 + y0),
        FRAC_2_PI * (log * j1 - 1.0 / x) - y1 / PI,
    ]
}

/// The part of the lift that is left when the wake answers: 1 at rest, half
/// of it for fast swings.
pub fn theodorsen(k: f64) -> Complex {
    if k <= 0.0 {
        return Complex::ONE;
    }
    let [j0, j1, y0, y1] = bessel(k);
    // H = J - i Y.
    let [h0, h1] = [Complex::new(j0, -y0), Complex::new(j1, -y1)];
    h1 / (h1 + Complex::I * h0)
}

/// The lift in a gust over that of a steady one, `2 pi`; the phase is that
/// at the middle of the plate.
pub fn sears(k: f64) -> Complex {
    if k <= 0.0 {
        return Complex::ONE;
    }
    let [j0, j1, ..] = bessel(k);
    theodorsen(k) * Complex::new(j0, -j1) + Complex::I * j1
}

/// The forces on one plate, `k` up to [`super::FASTEST`].
pub fn alone(k: f64) -> Pushes {
    let c = theodorsen(k);
    let late = c * Complex::new(1.0, 0.5 * k);
    let s = sears(k);
    Pushes {
        down: Push {
            lift: Complex::from(-PI * k * k) + Complex::I * c * (2.0 * PI * k),
            moment: Complex::I * c * (PI * k),
        },
        turned: Push {
            lift: Complex::I * (PI * k) + late * (2.0 * PI),
            moment: Complex::new(PI * k * k / 8.0, -0.5 * PI * k) + late * PI,
        },
        gust: Push {
            lift: s * (2.0 * PI),
            moment: s * PI,
        },
    }
}
