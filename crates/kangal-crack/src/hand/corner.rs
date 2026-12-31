// SPDX-License-Identifier: AGPL-3.0-or-later
//! A quarter of an ellipse at the edge of a plate (NASA TM-85793, equations
//! 37 to 52).

use super::ellipse::Ratios;
use crate::crack::{Crack, Wall};
use crate::stress::Split;

pub(super) fn k(crack: &Crack, wall: &Wall, s: Split, angle: f64) -> f64 {
    let r = Ratios::new(crack, wall, angle);
    // Length over thickness, for one deeper than long.
    let ct = r.ca * r.at;
    let (m, square) = if r.is_flat() {
        let m = [
            1.08 - 0.03 * r.ac,
            -0.44 + 1.06 / (0.3 + r.ac),
            -0.5 + 0.25 * r.ac + 14.8 * (1.0 - r.ac).powi(15),
        ];
        (m, r.at.powi(2))
    } else {
        let two = r.ca.powi(2);
        let m = [r.ca.sqrt() * (1.08 - 0.03 * r.ca), 0.375 * two, -0.25 * two];
        (m, ct.powi(2))
    };
    let g = (1.0 + (0.08 + 0.4 * square) * (1.0 - r.sin).powi(3))
        * (1.0 + (0.08 + 0.15 * square) * (1.0 - r.cos).powi(3));
    let all = r.series(m) * g * r.turn() * width(crack.length / wall.width * r.at.sqrt());
    (s.membrane + r.bending(0.64) * s.bending) * all * r.root(crack.depth)
}

/// The change by the width: that of a crack from one side.
fn width(l: f64) -> f64 {
    1.0 + l * (-0.2 + l * (9.4 + l * (-19.4 + l * 27.1)))
}
