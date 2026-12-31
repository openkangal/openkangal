// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `reference` (`kangal_commands::modules::reference`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("insert_geometrical_set", insert_geometrical_set);
    r.icon("ref_point", ref_point);
    r.icon("ref_line", ref_line);
    r.icon("ref_plane", ref_plane);
    r.icon("axis_system", axis_system);
    r.icon("gsd_planes_between", planes_between);
}

/// Geometrical sets and reference elements: wireframe symbols, the element in
/// the accent colour.
fn insert_geometrical_set(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A folder holding a point and a line.
    let folder = [
        (0.06, 0.24),
        (0.36, 0.24),
        (0.44, 0.34),
        (0.94, 0.34),
        (0.94, 0.86),
        (0.06, 0.86),
    ];
    pen.fill(&folder, fg.gamma_multiply(0.2));
    pen.closed(&folder, fg);
    pen.line(&[(0.2, 0.74), (0.5, 0.48)], accent);
    pen.line(&[(0.66, 0.6), (0.82, 0.6)], accent);
    pen.line(&[(0.74, 0.52), (0.74, 0.68)], accent);
}

fn ref_point(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A cross on its point.
    pen.line(&[(0.5, 0.12), (0.5, 0.88)], fg);
    pen.line(&[(0.12, 0.5), (0.88, 0.5)], fg);
    pen.circle((0.5, 0.5), 0.12, accent);
}

fn ref_line(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A finite line with marks at its ends.
    pen.line(&[(0.16, 0.84), (0.84, 0.16)], accent);
    pen.line(&[(0.06, 0.74), (0.26, 0.94)], fg);
    pen.line(&[(0.74, 0.06), (0.94, 0.26)], fg);
}

fn ref_plane(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A plane seen at an angle: a parallelogram frame.
    let frame = [(0.24, 0.2), (0.94, 0.2), (0.76, 0.8), (0.06, 0.8)];
    pen.fill(&frame, accent.gamma_multiply(0.25));
    pen.closed(&frame, accent);
    pen.line(&[(0.5, 0.5), (0.5, 0.06)], fg);
}

/// Planes Between: two outer planes and dashed ones between.
fn planes_between(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let plane = |y: f32| {
        [
            (0.3, y - 0.08),
            (0.94, y - 0.08),
            (0.7, y + 0.08),
            (0.06, y + 0.08),
        ]
    };
    pen.closed(&plane(0.2), fg);
    pen.closed(&plane(0.8), fg);
    for y in [0.4, 0.6] {
        let p = plane(y);
        pen.fill(&p, accent.gamma_multiply(0.25));
        pen.closed(&p, accent);
    }
}

/// Axis System, Scaling, User Pattern.
fn axis_system(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Three arrows from a corner and the patch between two of them.
    let o = (0.3, 0.7);
    pen.fill(
        &[o, (0.5, 0.7), (0.62, 0.56), (0.42, 0.56)],
        accent.gamma_multiply(0.3),
    );
    pen.arrow(o, (0.9, 0.7), accent);
    pen.arrow(o, (0.3, 0.1), fg);
    pen.arrow(o, (0.72, 0.32), fg);
    pen.dot(o, 0.06, accent);
}
