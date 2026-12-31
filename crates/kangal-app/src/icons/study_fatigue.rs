// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of Fatigue study and what stands in it
//! (`kangal_cmd_analysis::modules::study_fatigue`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_case_fatigue", case_fatigue);
    r.icon("ana_load_event", load_event);
    r.icon("ana_judged_faces", judged_faces);
}

/// A bar with a crack, and the load that comes and goes below it.
fn case_fatigue(pen: &Pen) {
    pen.closed(
        &[(0.08, 0.14), (0.92, 0.14), (0.92, 0.48), (0.08, 0.48)],
        pen.fg,
    );
    pen.line(
        &[(0.5, 0.14), (0.45, 0.22), (0.54, 0.29), (0.48, 0.38)],
        pen.accent,
    );
    let wave: Vec<Pt> = (0..=36)
        .map(|i| {
            let t = i as f32 / 36.0;
            (
                0.08 + 0.84 * t,
                0.74 - 0.13 * (t * 3.0 * std::f32::consts::TAU).sin(),
            )
        })
        .collect();
    pen.line(&wave, pen.accent);
}

/// States one after the other, and that they come again.
fn load_event(pen: &Pen) {
    pen.line(&[(0.08, 0.6), (0.92, 0.6)], pen.fg);
    pen.line(
        &[
            (0.1, 0.6),
            (0.28, 0.2),
            (0.42, 0.46),
            (0.54, 0.32),
            (0.7, 0.86),
            (0.84, 0.6),
        ],
        pen.accent,
    );
    pen.arrow((0.72, 0.1), (0.92, 0.1), pen.accent);
}

/// A body with one face that is looked at.
fn judged_faces(pen: &Pen) {
    pen.closed(
        &[(0.08, 0.3), (0.7, 0.3), (0.7, 0.9), (0.08, 0.9)],
        pen.accent,
    );
    pen.line(&[(0.08, 0.3), (0.3, 0.1), (0.92, 0.1), (0.7, 0.3)], pen.fg);
    pen.line(&[(0.92, 0.1), (0.92, 0.7), (0.7, 0.9)], pen.fg);
    pen.line(&[(0.24, 0.6), (0.36, 0.74), (0.56, 0.46)], pen.accent);
}
