// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of Drop Test, Impact study and Containment study
//! (`kangal_cmd_analysis::modules::study_impact`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_case_drop", drop);
    r.icon("ana_case_impact", impact);
    r.icon("ana_case_containment", containment);
}

/// A box above the floor and the way it falls.
fn drop(pen: &Pen) {
    pen.closed(&[(0.3, 0.1), (0.7, 0.1), (0.7, 0.46), (0.3, 0.46)], pen.fg);
    pen.line(&[(0.5, 0.52), (0.5, 0.8)], pen.accent);
    pen.line(&[(0.4, 0.69), (0.5, 0.8), (0.6, 0.69)], pen.accent);
    pen.line(&[(0.1, 0.9), (0.9, 0.9)], pen.fg);
}

/// A ring around a wheel, and the piece that left it.
fn containment(pen: &Pen) {
    let middle = (0.5, 0.5);
    pen.circle(middle, 0.4, pen.fg);
    // The wheel lacks a quarter.
    let quarter = std::f32::consts::FRAC_PI_2;
    pen.arc(middle, 0.2, quarter, 4.0 * quarter, pen.fg);
    pen.line(&[(0.5, 0.3), middle, (0.7, 0.5)], pen.fg);
    pen.closed(&[(0.58, 0.42), (0.74, 0.42), (0.58, 0.26)], pen.accent);
}

/// A body that flies against a wall, and the marks of the blow.
fn impact(pen: &Pen) {
    pen.closed(
        &[(0.1, 0.36), (0.52, 0.36), (0.52, 0.64), (0.1, 0.64)],
        pen.fg,
    );
    pen.line(&[(0.86, 0.1), (0.86, 0.9)], pen.fg);
    pen.line(&[(0.6, 0.5), (0.8, 0.5)], pen.accent);
    pen.line(&[(0.62, 0.34), (0.78, 0.2)], pen.accent);
    pen.line(&[(0.62, 0.66), (0.78, 0.8)], pen.accent);
}
