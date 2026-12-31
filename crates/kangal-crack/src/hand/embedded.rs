// SPDX-License-Identifier: AGPL-3.0-or-later
//! A whole ellipse in the middle of a plate (NASA TM-85793, equations 3 to
//! 13). There is no formula for bending; the stress at the point of the
//! front nearest to the pulled face is taken for all of it, on the safe side.

use super::ellipse::{secant, Ratios};
use crate::crack::{Crack, Wall};
use crate::stress::Split;
use std::f64::consts::PI;

pub(super) fn k(crack: &Crack, wall: &Wall, s: Split, angle: f64) -> f64 {
    let r = Ratios::new(crack, wall, angle);
    let m = middle_series(&r);
    let g = middle_change(&r);
    let across = PI * crack.length / wall.width * r.at.sqrt();
    let all = r.series(m) * g * r.turn() * secant(across).sqrt();
    let stress = s.membrane + s.bending.abs() * r.at;
    stress * all * r.root(crack.depth)
}

/// `M1`, `M2` and `M3` of a crack half way through the wall, inside it or in
/// a bore.
pub(super) fn middle_series(r: &Ratios) -> [f64; 3] {
    let ratio = r.ac.powf(1.5);
    let first = if r.is_flat() { 1.0 } else { r.ca.sqrt() };
    [first, 0.05 / (0.11 + ratio), 0.29 / (0.23 + ratio)]
}

pub(super) fn middle_change(r: &Ratios) -> f64 {
    let fall = r.at.powi(4) * (2.6 - 2.0 * r.at).sqrt() / (1.0 + 4.0 * r.ac);
    1.0 - fall * r.cos.abs()
}
