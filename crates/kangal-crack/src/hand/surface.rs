// SPDX-License-Identifier: AGPL-3.0-or-later
//! Half an ellipse at the face of a plate (NASA TM-85793, equations 14 to
//! 36).

use super::ellipse::{secant, Ratios};
use crate::crack::{Crack, Wall};
use crate::stress::Split;
use std::f64::consts::PI;

pub(super) fn k(crack: &Crack, wall: &Wall, s: Split, angle: f64) -> f64 {
    let r = Ratios::new(crack, wall, angle);
    let square = r.at.powi(2);
    let (m, g) = if r.is_flat() {
        let m = [
            1.13 - 0.09 * r.ac,
            -0.54 + 0.89 / (0.2 + r.ac),
            0.5 - 1.0 / (0.65 + r.ac) + 14.0 * (1.0 - r.ac).powi(24),
        ];
        (m, 0.1 + 0.35 * square)
    } else {
        let fourth = r.ca.powi(4);
        let m = [
            r.ca.sqrt() * (1.0 + 0.04 * r.ca),
            0.2 * fourth,
            -0.11 * fourth,
        ];
        (m, 0.1 + 0.35 * r.ca * square)
    };
    let g = 1.0 + g * (1.0 - r.sin).powi(2);
    let across = PI * crack.length / wall.width * r.at.sqrt();
    let all = r.series(m) * g * r.turn() * secant(across).sqrt();
    (s.membrane + r.bending(0.55) * s.bending) * all * r.root(crack.depth)
}
