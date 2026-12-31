// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two parts without loss that make a load look like a resistance at one
//! frequency, and how good any such net can be over a band (R. M. Fano, J.
//! Franklin Inst. 249 (1950) 57).

use crate::filters::{Branch, Element};
use crate::vector::ONE;
use faer::c64;
use std::f64::consts::{PI, TAU};

/// From the source to the load.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwoParts {
    pub first: Branch,
    pub second: Branch,
}

fn part(across: bool, imaginary: f64, w: f64) -> Branch {
    // A susceptance across, a reactance in the line.
    let element = match (across, imaginary > 0.0) {
        (true, true) => Element::Capacitor(imaginary / w),
        (true, false) => Element::Coil(-1.0 / (w * imaginary)),
        (false, true) => Element::Coil(imaginary / w),
        (false, false) => Element::Capacitor(-1.0 / (w * imaginary)),
    };
    Branch { across, element }
}

/// All pairs of one part across and one in the line that make `load` ohm look
/// like `source` ohm at `frequency` Hz; none for a load that takes no power.
pub fn in_two_parts(load: c64, source: f64, frequency: f64) -> Vec<TwoParts> {
    let w = TAU * frequency;
    let good = source > 0.0 && load.re > 0.0 && load.norm().is_finite() && w > 0.0;
    if !good {
        return Vec::new();
    }
    let mut out = Vec::new();
    // Across the load first, then in the line.
    let y = ONE / load;
    let room = y.re * (1.0 / source - y.re);
    if room >= 0.0 {
        for root in [room.sqrt(), -room.sqrt()] {
            let b = root - y.im;
            let x = -(ONE / c64::new(y.re, root)).im;
            out.push(TwoParts {
                first: part(false, x, w),
                second: part(true, b, w),
            });
        }
    }
    // In the line at the load, then across the source.
    let room = load.re * (source - load.re);
    if room >= 0.0 {
        for root in [room.sqrt(), -room.sqrt()] {
            let x = root - load.im;
            let b = -(ONE / c64::new(load.re, root)).im;
            out.push(TwoParts {
                first: part(true, b, w),
                second: part(false, x, w),
            });
        }
    }
    // A part of nothing is no part.
    let is_real = |b: &Branch| match b.element {
        Element::Coil(v) | Element::Capacitor(v) => v > 0.0 && v.is_finite(),
        _ => false,
    };
    out.retain(|t| is_real(&t.first) && is_real(&t.second));
    out
}

/// The least any net without loss throws back evenly over a band of `width`
/// Hz before a resistance and a store of energy, whose product or ratio is
/// `time` s: `R C` side by side, `L / R` in a row.
pub fn best_over_band(time: f64, width: f64) -> f64 {
    (-PI / (TAU * width * time)).exp()
}
