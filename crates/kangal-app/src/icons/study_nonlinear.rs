// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of Nonlinear Static study (`kangal_cmd_analysis::modules::study_nonlinear`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_case_nonlinear", nonlinear);
    r.icon("ana_load_steps", steps);
}

/// Two loads over the steps: one stands while the other comes.
fn steps(pen: &Pen) {
    pen.line(&[(0.1, 0.1), (0.1, 0.88), (0.92, 0.88)], pen.fg);
    let first = [(0.1, 0.88), (0.34, 0.3), (0.86, 0.3)];
    pen.line(&first, pen.accent);
    let second = [(0.34, 0.88), (0.6, 0.55), (0.86, 0.55)];
    pen.line(&second, pen.fg);
}

/// A load that grows evenly, bends over and comes off beside its way up.
fn nonlinear(pen: &Pen) {
    pen.line(&[(0.1, 0.1), (0.1, 0.88), (0.92, 0.88)], pen.fg);
    let up = [
        (0.1, 0.88),
        (0.34, 0.36),
        (0.44, 0.26),
        (0.6, 0.2),
        (0.8, 0.17),
    ];
    pen.line(&up, pen.accent);
    pen.line(&[(0.8, 0.17), (0.48, 0.88)], pen.fg);
}
