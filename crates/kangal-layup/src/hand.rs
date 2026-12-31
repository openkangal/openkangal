// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is known without a net, to hold a net against.

use std::f64::consts::FRAC_PI_2;

/// Steps of the integration.
const STEPS: u32 = 2000;

/// The angle between the threads of a cloth laid on a sphere of radius 1, at
/// lengths u and v along them from the seed: it depends on `s = u v` alone,
/// `s w'' + w' + sin w = 0` with a right angle at 0 (Howell, Ockendon,
/// Ockendon, Draping woven sheets, equation 49). Below zero the cloth has
/// locked: from `s = 1.3644²` on.
pub fn angle_on_sphere(s: f64) -> f64 {
    let s = s.abs();
    let start = s.min(1e-3);
    // The series at 0, where the equation cannot be stepped from.
    let mut y = [
        FRAC_PI_2 - start + start.powi(3) / 18.0,
        -1.0 + start * start / 6.0,
    ];
    let slope = |s: f64, y: [f64; 2]| [y[1], -(y[1] + y[0].sin()) / s];
    let h = (s - start) / f64::from(STEPS);
    if h <= 0.0 {
        return y[0];
    }
    for n in 0..STEPS {
        let t = start + h * f64::from(n);
        let add = |k: [f64; 2], by: f64| [y[0] + by * k[0], y[1] + by * k[1]];
        let k1 = slope(t, y);
        let k2 = slope(t + 0.5 * h, add(k1, 0.5 * h));
        let k3 = slope(t + 0.5 * h, add(k2, 0.5 * h));
        let k4 = slope(t + h, add(k3, h));
        for i in 0..2 {
            y[i] += h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
    }
    y[0]
}
