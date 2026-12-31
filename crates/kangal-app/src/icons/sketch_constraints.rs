// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `sketch_constraints` (`kangal_commands::modules::sketch_constraints`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("constraint_dialog", constraint_dialog);
    r.icon("constraint", constraint);
    r.icon("contact", contact);
    r.icon("auto_constraint", auto_constraint);
    r.icon("fix_together", fix_together);
    r.icon("edit_multi_constraint", edit_multi_constraint);
    r.icon("animate_constraint", animate_constraint);
    r.icon("tidy_dimensions", tidy_dimensions);
    r.icon("sketch_other_solutions", other_solutions);
    r.icon("sketch_status", sketch_status);
}

fn constraint_dialog(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two perpendicular lines and a ticked box.
    pen.line(&[(0.12, 0.88), (0.12, 0.32)], fg);
    pen.line(&[(0.12, 0.88), (0.68, 0.88)], fg);
    pen.closed(&[(0.12, 0.74), (0.26, 0.74), (0.26, 0.88)], fg);
    pen.closed(
        &[(0.5, 0.12), (0.88, 0.12), (0.88, 0.5), (0.5, 0.5)],
        accent,
    );
    pen.line(&[(0.57, 0.31), (0.66, 0.41), (0.82, 0.2)], accent);
}

fn constraint(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A dimension: extension lines, a dimension line with arrows.
    pen.line(&[(0.14, 0.86), (0.86, 0.86)], fg);
    pen.line(&[(0.14, 0.86), (0.14, 0.3)], accent);
    pen.line(&[(0.86, 0.86), (0.86, 0.3)], accent);
    pen.arrow((0.5, 0.42), (0.18, 0.42), accent);
    pen.arrow((0.5, 0.42), (0.82, 0.42), accent);
}

fn contact(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A circle touching a line.
    pen.line(&[(0.1, 0.84), (0.9, 0.84)], fg);
    pen.circle((0.5, 0.5), 0.32, accent);
    pen.dot((0.5, 0.82), 0.07, accent);
}

/// Auto Constraint: an outline whose joints and level sides get their
/// marks at once.
fn auto_constraint(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.12, 0.84), (0.84, 0.84), (0.84, 0.36), (0.12, 0.36)],
        fg,
    );
    for p in [(0.12, 0.84), (0.84, 0.84), (0.84, 0.36), (0.12, 0.36)] {
        pen.dot(p, 0.07, accent);
    }
    // H mark on the top side, a spark for "automatic".
    pen.line(&[(0.4, 0.22), (0.4, 0.3)], accent);
    pen.line(&[(0.56, 0.22), (0.56, 0.3)], accent);
    pen.line(&[(0.4, 0.26), (0.56, 0.26)], accent);
    pen.line(
        &[(0.78, 0.06), (0.7, 0.2), (0.8, 0.2), (0.72, 0.32)],
        accent,
    );
}

fn sketch_status(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A small profile with a ticked status badge.
    pen.closed(&[(0.1, 0.34), (0.56, 0.34), (0.56, 0.84), (0.1, 0.84)], fg);
    pen.dot((0.1, 0.84), 0.06, fg);
    pen.circle((0.68, 0.34), 0.24, accent);
    pen.line(&[(0.57, 0.34), (0.65, 0.43), (0.8, 0.24)], accent);
}

fn fix_together(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A triangle and a circle held in one frame, an anchor below.
    pen.closed(&[(0.14, 0.62), (0.46, 0.62), (0.3, 0.3)], fg);
    pen.circle((0.68, 0.46), 0.16, fg);
    pen.dashed(
        &[
            (0.06, 0.18),
            (0.94, 0.18),
            (0.94, 0.72),
            (0.06, 0.72),
            (0.06, 0.18),
        ],
        accent,
    );
    pen.line(&[(0.5, 0.72), (0.5, 0.86)], accent);
    pen.line(&[(0.34, 0.86), (0.66, 0.86)], accent);
    pen.line(&[(0.38, 0.93), (0.62, 0.93)], accent);
}

/// Edit Multi-Constraint: two dimensions and a list of values.
fn edit_multi_constraint(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.12), (0.08, 0.36)], fg);
    pen.line(&[(0.92, 0.12), (0.92, 0.36)], fg);
    pen.line(&[(0.08, 0.24), (0.92, 0.24)], fg);
    for y in [0.52, 0.7, 0.88] {
        pen.dot((0.16, y), 0.05, accent);
        pen.line(&[(0.3, y), (0.9, y)], accent);
    }
}

/// Tidy Dimensions: three dimensions in rows below an edge.
fn tidy_dimensions(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.16), (0.9, 0.16)], fg);
    for (y, to) in [(0.4, 0.4), (0.62, 0.64), (0.84, 0.9)] {
        pen.line(&[(0.1, y), (to, y)], accent);
        pen.line(&[(0.1, y - 0.08), (0.1, y + 0.08)], accent);
        pen.line(&[(to, y - 0.08), (to, y + 0.08)], accent);
    }
}

/// Other Solutions: a circle on one side of a line, and its other place.
fn other_solutions(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.5), (0.92, 0.5)], fg);
    pen.circle((0.36, 0.3), 0.2, fg);
    pen.circle((0.64, 0.7), 0.2, accent);
}

/// Animate Constraint: a dimension with a play sign below.
fn animate_constraint(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.1), (0.1, 0.4)], fg);
    pen.line(&[(0.9, 0.1), (0.9, 0.4)], fg);
    pen.line(&[(0.1, 0.25), (0.9, 0.25)], fg);
    pen.closed(&[(0.36, 0.5), (0.36, 0.92), (0.72, 0.71)], accent);
}
