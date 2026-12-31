// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the permittivity of an insulator follows the frequency. A loss needs a
//! permittivity that falls with the frequency: a fixed pair of both holds near
//! one frequency only. Laws with `exp(jωt)`, so a loss is a negative imaginary
//! part. Design: `docs/design/waves.md`, "Materials over the frequency".

use crate::frequency;
use crate::vector::{J, ONE};
use faer::c64;

/// Hz: between these an insulator with an even loss loses.
const EVEN: [f64; 2] = [1e3, 1e12];

/// How a permittivity follows the frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spread {
    /// Its parts turn with the field up to a frequency (P. Debye): the
    /// permittivity of [`crate::Medium`] is that of a steady field, `end`
    /// that far above `at`, Hz. Water.
    Relaxing { end: f64, at: f64 },
    /// It loses nearly the same everywhere (A. R. Djordjević and others, IEEE
    /// Trans. Electromagn. Compat. 43 (2001) 662): permittivity and loss
    /// tangent of [`crate::Medium`] were measured at `at`, Hz. Boards.
    Even { at: f64 },
}

fn relaxing([steady, end]: [f64; 2], over: f64) -> c64 {
    ONE * end + ONE * (steady - end) / (ONE + J * over)
}

fn even_shape(f: f64) -> c64 {
    ((ONE * EVEN[1] + J * f) / (ONE * EVEN[0] + J * f)).ln()
}

impl Spread {
    /// At the wave number `k`, for a permittivity and loss tangent as said at
    /// each kind.
    pub(crate) fn at(&self, permittivity: f64, loss: f64, k: f64) -> c64 {
        let f = frequency(k);
        match *self {
            Spread::Relaxing { end, at } => relaxing([permittivity, end], f / at),
            Spread::Even { at } => {
                let known = even_shape(at);
                let by = -loss * permittivity / known.im;
                ONE * (permittivity - by * known.re) + even_shape(f) * by
            }
        }
    }

    pub(crate) fn is_usable(&self, permittivity: f64) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        match *self {
            Spread::Relaxing { end, at } => good(end) && end <= permittivity && good(at),
            Spread::Even { at } => at > EVEN[0] && at < EVEN[1],
        }
    }
}

/// Pure water at a temperature, °C: its permittivity in a steady field and how
/// it follows the frequency. Up to 100 GHz (H. J. Liebe, G. A. Hufford, T.
/// Manabe, Int. J. Infrared Millim. Waves 12 (1991) 659, equations 1 and 2);
/// `None` outside of -4 to 40 °C.
pub fn water(celsius: f64) -> Option<(f64, Spread)> {
    if !(-4.0..=40.0).contains(&celsius) {
        return None;
    }
    let t = 1.0 - 300.0 / (273.15 + celsius);
    let steady = 77.66 - 103.3 * t;
    let law = Spread::Relaxing {
        end: 0.066 * steady,
        at: 1e9 * (20.27 + 146.5 * t + 314.0 * t * t),
    };
    Some((steady, law))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wave_number;

    #[test]
    fn water_is_that_of_the_paper() {
        let (steady, law) = water(25.0).unwrap();
        assert!((steady - 78.3010).abs() < 1e-4, "{steady}");
        let e = law.at(steady, 0.0, wave_number(3e9));
        assert!((e.re - 76.5883).abs() < 1e-3, "{e}");
        assert!((e.im + 11.0598).abs() < 1e-3, "{e}");
        assert!(water(60.0).is_none() && law.is_usable(steady));
        assert!(!law.is_usable(2.0));
    }

    /// A board with 4.3 and 0.02 at 1 GHz, worked out beside the program.
    #[test]
    fn a_board_that_loses_evenly_has_a_falling_permittivity() {
        let law = Spread::Even { at: 1e9 };
        for (f, permittivity, loss) in [
            (1e6, 4.67844, 0.018382),
            (1e8, 4.42615, 0.019441),
            (1e9, 4.3, 0.02),
            (1e10, 4.17386, 0.020486),
            (1e11, 4.04798, 0.019910),
        ] {
            let e = law.at(4.3, 0.02, wave_number(f));
            assert!((e.re - permittivity).abs() < 2e-5, "{f}: {e}");
            assert!((-e.im / e.re - loss).abs() < 2e-6, "{f}: {e}");
        }
    }
}
