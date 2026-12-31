// SPDX-License-Identifier: AGPL-3.0-or-later
//! The normal distribution.

/// Its density.
pub(crate) fn density(z: f64) -> f64 {
    (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt()
}

/// The part below `z` (Abramowitz and Stegun, "Handbook of Mathematical
/// Functions", 26.2.17; wrong by less than 1e-7).
pub(crate) fn below(z: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.231_641_9 * z.abs());
    let tail = density(z)
        * t
        * (0.319_381_530
            + t * (-0.356_563_782
                + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    if z >= 0.0 {
        1.0 - tail
    } else {
        tail
    }
}

/// The part above `z` with all its digits, also where it is very small: the
/// sum of 26.2.11 near the middle, the continued fraction 26.2.14 far out.
pub(crate) fn above(z: f64) -> f64 {
    if z < 0.0 {
        return 1.0 - above(-z);
    }
    if z < 3.0 {
        let (mut term, mut sum) = (z, z);
        for n in 1..200 {
            term *= z * z / f64::from(2 * n + 1);
            sum += term;
            if term < 1e-17 * sum {
                break;
            }
        }
        return 0.5 - density(z) * sum;
    }
    // From the inside out: z + 1/(z + 2/(z + 3/ ...)).
    let under = (1..=120).rev().fold(z, |v, n| z + f64::from(n) / v);
    density(z) / under
}

/// How much less than `best` a value of `mean` and `spread` is on average,
/// counting what is more as nothing (Jones, Schonlau and Welch, "Efficient
/// global optimization of expensive black-box functions", 1998).
pub(crate) fn expected_gain(best: f64, mean: f64, spread: f64) -> f64 {
    if spread <= 0.0 {
        return (best - mean).max(0.0);
    }
    let z = (best - mean) / spread;
    (best - mean) * below(z) + spread * density(z)
}
