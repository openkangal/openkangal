// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `part_transform` (`kangal_commands::modules::part_transform`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("part_translation", part_translation);
    r.icon("part_rotation", part_rotation);
    r.icon("part_symmetry", part_symmetry);
    r.icon("part_scaling", part_scaling);
    r.icon("part_axis_to_axis", part_axis_to_axis);
    r.icon("part_affinity", part_affinity);
}

fn part_translation(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The body where it was, the body moved, and the vector.
    block(pen, (0.04, 0.42), 0.24, fg, false);
    block(pen, (0.6, 0.42), 0.24, accent, true);
    pen.arrow((0.1, 0.86), (0.88, 0.86), accent);
}

fn part_rotation(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A body on a dash-dot axis, turned about it.
    axis_line(pen, 0.5, 0.04, 0.96, fg);
    block(pen, (0.3, 0.38), 0.32, accent, true);
    ellipse_arrow(pen, (0.5, 0.82), (0.4, 0.1), 200.0, 340.0, accent);
}

fn part_symmetry(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A plane seen edge-on, the body before it and its image.
    pen.closed(&[(0.44, 0.2), (0.56, 0.08), (0.56, 0.8), (0.44, 0.92)], fg);
    block(pen, (0.06, 0.44), 0.24, fg, false);
    block(pen, (0.64, 0.44), 0.24, accent, true);
}

fn part_scaling(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A small square and its image twice the size from a corner.
    let small = [(0.12, 0.62), (0.4, 0.62), (0.4, 0.9), (0.12, 0.9)];
    pen.fill(&small, fg.gamma_multiply(0.5));
    pen.closed(&small, fg);
    pen.closed(
        &[(0.12, 0.34), (0.68, 0.34), (0.68, 0.9), (0.12, 0.9)],
        accent,
    );
    pen.arrow((0.4, 0.62), (0.9, 0.12), accent);
}

/// Three arrows from one point: an axis system at `o`, its X towards `x`
/// and its Y towards `y`.
fn frame(pen: &Pen, o: (f32, f32), x: (f32, f32), y: (f32, f32), color: Color32) {
    pen.arrow(o, x, color);
    pen.arrow(o, y, color);
    pen.dot(o, 0.04, color);
}

fn part_axis_to_axis(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The reference axis system low left, the target turned up right, and
    // the move from one to the other.
    frame(pen, (0.1, 0.9), (0.42, 0.9), (0.1, 0.58), fg);
    frame(pen, (0.6, 0.42), (0.9, 0.24), (0.42, 0.12), accent);
    pen.line(&[(0.2, 0.8), (0.52, 0.5)], accent);
}

fn part_affinity(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A square stretched along X and squeezed along Y into a flat block,
    // with the two ratio arrows.
    let square = [(0.1, 0.5), (0.4, 0.5), (0.4, 0.8), (0.1, 0.8)];
    pen.fill(&square, fg.gamma_multiply(0.5));
    pen.closed(&square, fg);
    pen.closed(
        &[(0.1, 0.64), (0.86, 0.64), (0.86, 0.8), (0.1, 0.8)],
        accent,
    );
    pen.arrow((0.5, 0.9), (0.94, 0.9), accent);
    pen.arrow((0.25, 0.14), (0.25, 0.46), accent);
}
