// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the workbenches of single trades (docs/design/workplaces.md).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.workbench_icon("tab_pipes", pipes);
    r.workbench_icon("tab_machines", machines);
    r.workbench_icon("wb_machining", machining);
}

/// An elbow of pipe with a flange at its lower end.
fn pipes(pen: &Pen) {
    pen.line(&[(0.1, 0.2), (0.6, 0.2), (0.8, 0.4), (0.8, 0.76)], pen.fg);
    pen.line(
        &[(0.1, 0.48), (0.46, 0.48), (0.52, 0.54), (0.52, 0.76)],
        pen.fg,
    );
    pen.closed(
        &[(0.4, 0.76), (0.92, 0.76), (0.92, 0.9), (0.4, 0.9)],
        pen.accent,
    );
}

/// A wheel with its hub and its blades.
fn machines(pen: &Pen) {
    let round = |radius: f32| -> Vec<Pt> {
        let at = |k: i32| (k as f32 * 15.0).to_radians();
        let point = |a: f32| (0.5 + radius * a.cos(), 0.5 + radius * a.sin());
        (0..24).map(|k| point(at(k))).collect()
    };
    pen.closed(&round(0.42), pen.fg);
    pen.closed(&round(0.14), pen.fg);
    for k in 0..6 {
        let (from, to) = (k as f32 * 60.0, k as f32 * 60.0 + 30.0);
        let at = |deg: f32, r: f32| {
            let a = deg.to_radians();
            (0.5 + r * a.cos(), 0.5 + r * a.sin())
        };
        pen.line(&[at(from, 0.16), at(to, 0.4)], pen.accent);
    }
}

/// A cutter over the step it leaves in a block.
fn machining(pen: &Pen) {
    pen.closed(
        &[
            (0.08, 0.5),
            (0.44, 0.5),
            (0.44, 0.7),
            (0.92, 0.7),
            (0.92, 0.92),
            (0.08, 0.92),
        ],
        pen.fg,
    );
    pen.closed(
        &[(0.52, 0.08), (0.8, 0.08), (0.8, 0.64), (0.52, 0.64)],
        pen.accent,
    );
    pen.line(&[(0.52, 0.6), (0.8, 0.36)], pen.accent);
    pen.line(&[(0.52, 0.42), (0.8, 0.18)], pen.accent);
}
