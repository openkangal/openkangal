// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `inspect` (`kangal_commands::modules::inspect`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("export", export);
    r.icon("measure_between", measure_between);
    r.icon("measure_item", measure_item);
    r.icon("measure_inertia", measure_inertia);
}

/// A block with its centre of gravity and two principal axes through it.
fn measure_inertia(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.18, 0.3), (0.82, 0.3), (0.82, 0.78), (0.18, 0.78)], fg);
    pen.line(&[(0.06, 0.54), (0.94, 0.54)], accent);
    pen.line(&[(0.5, 0.1), (0.5, 0.94)], accent);
    pen.circle((0.5, 0.54), 0.1, accent);
    pen.dot((0.5, 0.54), 0.04, accent);
}

fn export(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A file sheet with an arrow leaving it.
    pen.closed(
        &[
            (0.14, 0.1),
            (0.5, 0.1),
            (0.66, 0.26),
            (0.66, 0.9),
            (0.14, 0.9),
        ],
        fg,
    );
    pen.line(&[(0.5, 0.1), (0.5, 0.26), (0.66, 0.26)], fg);
    pen.arrow((0.36, 0.58), (0.9, 0.58), accent);
}

fn measure_between(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two points joined by a dimension line with end ticks.
    pen.dot((0.16, 0.7), 0.07, fg);
    pen.dot((0.84, 0.3), 0.07, fg);
    pen.line(&[(0.16, 0.7), (0.84, 0.3)], accent);
    pen.line(&[(0.1, 0.9), (0.9, 0.9)], fg);
    pen.line(&[(0.1, 0.84), (0.1, 0.96)], fg);
    pen.line(&[(0.9, 0.84), (0.9, 0.96)], fg);
}

fn measure_item(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A ruler with graduations over a small box.
    let ruler = [(0.1, 0.3), (0.9, 0.3), (0.9, 0.6), (0.1, 0.6)];
    pen.closed(&ruler, fg);
    for k in 0..5 {
        let x = 0.1 + 0.2 * k as f32;
        let tick = if k % 2 == 0 { 0.5 } else { 0.44 };
        pen.line(&[(x, 0.3), (x, tick)], accent);
    }
    pen.closed(&[(0.2, 0.72), (0.5, 0.72), (0.5, 0.92), (0.2, 0.92)], fg);
}
