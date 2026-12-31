// SPDX-License-Identifier: AGPL-3.0-or-later
//! Straight cracks through a wall in tension: `K = F s sqrt(pi l)`. H. Tada,
//! P. C. Paris and G. R. Irwin, The Stress Analysis of Cracks Handbook. The
//! formulas for a strip were compared with papers that print them from that
//! book (arXiv 1909.03688, equation 25; arXiv 2009.06588, appendix), the one
//! for a single crack at a hole with NASA TM-103591 (1992), 3.4.1, whose text
//! leaves the power 6 unreadable; the results below bear it out. At a hole
//! both stay within 2.5 % of the results of J. C. Newman, NASA TN D-6376
//! (1971).
//!
//! Bending through the wall counts with the stress of the pulled face.

use super::ellipse::secant;
use crate::crack::{Crack, Shape, Wall};
use std::f64::consts::FRAC_PI_2;

pub(super) fn factor(crack: &Crack, wall: &Wall) -> f64 {
    let l = crack.length;
    match crack.shape {
        Shape::Edge => edge(l / wall.width),
        Shape::HoleThrough => at_hole(crack, wall),
        _ => middle(2.0 * l / wall.width),
    }
}

/// In the middle of a strip, `x` the part of its width that is cracked; for
/// any `x`.
pub(super) fn middle(x: f64) -> f64 {
    let x2 = x * x;
    (1.0 - 0.025 * x2 + 0.06 * x2 * x2) * secant(FRAC_PI_2 * x).sqrt()
}

/// From one side of a strip that is free to bend; within 0.5 % for any `x`.
pub(super) fn edge(x: f64) -> f64 {
    let angle = FRAC_PI_2 * x;
    let (sin, cos) = angle.sin_cos();
    let root = if angle > 1e-6 {
        (angle.tan() / angle).sqrt()
    } else {
        1.0
    };
    root * (0.752 + 2.02 * x + 0.37 * (1.0 - sin).powi(3)) / cos.max(1e-9)
}

/// From a round hole in a wide plate, with the width as for the curved
/// cracks. Once hole and crack take more than half of the width that is up to
/// 6 % too much, on the safe side ([`crate::Doubt::Wide`]).
fn at_hole(crack: &Crack, wall: &Wall) -> f64 {
    let (r, l, b) = (wall.hole, crack.length, wall.width / 2.0);
    let s = l / (r + l);
    let left = 1.0 - s;
    let (wide, count) = if crack.both_sides {
        (0.5 * (3.0 - s) * (1.0 + 1.243 * left.powi(3)), 2.0)
    } else {
        let more = 1.0 + 0.2 * left + 0.3 * left.powi(6);
        let course = 2.243 + s * (-2.64 + s * (1.352 - 0.248 * s));
        (more * course, 1.0)
    };
    let ligament = 2.0 * FRAC_PI_2 * (2.0 * r + count * l) / (4.0 * (b - l) + 2.0 * count * l);
    wide * (secant(FRAC_PI_2 * r / b) * secant(ligament)).sqrt()
}
