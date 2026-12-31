// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `curve_laws`
//! (`kangal_commands::modules::curve_laws`): the inputs in the foreground colour,
//! what the command makes in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("know_law", know_law);
    r.icon("gsd_repetition", gsd_repetition);
    r.icon("gsd_connect", gsd_connect);
}

/// Law: two axes and the graph of a function.
fn know_law(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.14, 0.1), (0.14, 0.86), (0.92, 0.86)], fg);
    let graph: Vec<Pt> = (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            (0.18 + 0.68 * t, 0.74 - 0.55 * t * t)
        })
        .collect();
    pen.line(&graph, accent);
}

/// Points Repetition: points at equal steps round a trochoid-like loop.
fn gsd_repetition(pen: &Pen) {
    for k in 0..10 {
        let a = k as f32 / 10.0 * std::f32::consts::TAU;
        let r = 0.32 + 0.08 * (2.0 * a).cos();
        pen.dot((0.5 + r * a.cos(), 0.5 - r * a.sin()), 0.06, pen.accent);
    }
}

/// Connect Curve: two straight curves and the smooth curve between them.
fn gsd_connect(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.06, 0.78), (0.3, 0.78)], fg);
    pen.line(&[(0.7, 0.22), (0.94, 0.22)], fg);
    let bridge: Vec<Pt> = (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            (0.3 + 0.4 * t, 0.78 - 0.56 * t * t * (3.0 - 2.0 * t))
        })
        .collect();
    pen.line(&bridge, accent);
    pen.dot((0.3, 0.78), 0.05, accent);
    pen.dot((0.7, 0.22), 0.05, accent);
}
