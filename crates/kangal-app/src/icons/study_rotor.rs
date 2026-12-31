// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of Rotor Dynamics study (`kangal_cmd_analysis::modules::study_rotor`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_case_rotor", case_rotor);
    r.icon("ana_shaft_bearing", shaft_bearing);
    r.icon("ana_wheel", wheel);
    r.icon("ana_coupled_machine", coupled_machine);
    r.icon("ana_swinging_torque", swinging_torque);
}

fn frame(pen: &Pen, (x0, y0): Pt, (x1, y1): Pt, color: Color32) {
    pen.closed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], color);
}

/// A bent shaft with a wheel on it and its straight axis.
fn case_rotor(pen: &Pen) {
    let bent: Vec<Pt> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            (
                0.08 + 0.84 * t,
                0.66 - 0.26 * (t * std::f32::consts::PI).sin(),
            )
        })
        .collect();
    pen.line(&bent, pen.accent);
    pen.line(&[(0.08, 0.66), (0.92, 0.66)], pen.fg);
    frame(pen, (0.43, 0.14), (0.57, 0.66), pen.fg);
}

/// A shaft between two rows of a bearing.
fn shaft_bearing(pen: &Pen) {
    frame(pen, (0.08, 0.4), (0.92, 0.6), pen.fg);
    for y in [0.27, 0.73] {
        pen.circle((0.5, y), 0.11, pen.accent);
        let side = if y < 0.5 { y - 0.14 } else { y + 0.14 };
        pen.line(&[(0.32, side), (0.68, side)], pen.accent);
    }
}

/// A wheel on a shaft.
fn wheel(pen: &Pen) {
    pen.circle((0.5, 0.5), 0.38, pen.accent);
    pen.circle((0.5, 0.5), 0.12, pen.fg);
    pen.arrow((0.72, 0.2), (0.86, 0.38), pen.accent);
}

/// A machine at the end of a shaft, behind a coupling.
fn coupled_machine(pen: &Pen) {
    pen.line(&[(0.04, 0.5), (0.3, 0.5)], pen.fg);
    frame(pen, (0.3, 0.32), (0.38, 0.68), pen.fg);
    frame(pen, (0.46, 0.32), (0.54, 0.68), pen.accent);
    pen.line(&[(0.54, 0.5), (0.64, 0.5)], pen.accent);
    frame(pen, (0.64, 0.22), (0.96, 0.78), pen.accent);
}

/// A shaft that is turned to and fro.
fn swinging_torque(pen: &Pen) {
    pen.circle((0.5, 0.5), 0.14, pen.fg);
    let arc = |from: f32, to: f32| -> Vec<Pt> {
        let at = |i: i32| {
            let a = from + (to - from) * i as f32 / 10.0;
            (0.5 + 0.34 * a.cos(), 0.5 - 0.34 * a.sin())
        };
        (0..=10).map(at).collect()
    };
    pen.line(&arc(0.6, 2.54), pen.accent);
    pen.arrow((0.26, 0.26), (0.16, 0.42), pen.accent);
    pen.arrow((0.74, 0.26), (0.84, 0.42), pen.accent);
}
