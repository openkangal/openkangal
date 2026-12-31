// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icon of Curve from a Table: rows of numbers and the curve that runs
//! through their points.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("gsd_table_curve", table_curve);
    r.icon("sketch_table_curve", table_curve);
}

fn table_curve(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.08, 0.1), (0.5, 0.1), (0.5, 0.58), (0.08, 0.58)], fg);
    for y in [0.26, 0.42] {
        pen.line(&[(0.08, y), (0.5, y)], fg);
    }
    pen.line(&[(0.29, 0.1), (0.29, 0.58)], fg);
    // Smooth through its three points.
    let curve: Vec<Pt> = (0..=20)
        .map(|k| {
            let t = k as f32 / 20.0;
            (0.26 + 0.66 * t, 0.9 - 0.66 * t * t * (1.6 - 0.6 * t))
        })
        .collect();
    pen.line(&curve, accent);
    for k in [0, 11, 20] {
        pen.dot(curve[k], 0.06, accent);
    }
}
