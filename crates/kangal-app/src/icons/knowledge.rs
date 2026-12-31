// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `knowledge` (`kangal_commands::modules::knowledge`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("formula", formula);
    r.icon("know_design_table", design_table);
    r.icon("know_rule", rule);
    r.icon("know_check", check);
    r.icon("know_equal", equal);
    r.icon("know_inspector", inspector);
    r.icon("know_sizes", sizes);
}

/// Two dimension lines of the same length, an equals sign between them.
fn equal(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    for y in [0.2, 0.8] {
        pen.line(&[(0.14, y), (0.86, y)], fg);
        for x in [0.14, 0.86] {
            pen.line(&[(x, y - 0.1), (x, y + 0.1)], fg);
        }
    }
    pen.line(&[(0.34, 0.43), (0.66, 0.43)], accent);
    pen.line(&[(0.34, 0.57), (0.66, 0.57)], accent);
}

/// A magnifier over the links of a value to two others.
fn inspector(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.arc((0.42, 0.42), 0.28, 0.0, std::f32::consts::TAU, fg);
    pen.line(&[(0.62, 0.62), (0.88, 0.88)], fg);
    pen.line(&[(0.28, 0.42), (0.42, 0.42), (0.56, 0.3)], accent);
    pen.line(&[(0.42, 0.42), (0.56, 0.54)], accent);
}

/// A can between two dimension lines, the least place of a curve beside it.
fn sizes(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.12, 0.14),
            (0.44, 0.14),
            (0.44, 0.62),
            (0.12, 0.62),
            (0.12, 0.14),
        ],
        fg,
    );
    pen.line(&[(0.12, 0.8), (0.44, 0.8)], fg);
    pen.line(&[(0.12, 0.72), (0.12, 0.88)], fg);
    pen.line(&[(0.44, 0.72), (0.44, 0.88)], fg);
    pen.line(
        &[
            (0.56, 0.22),
            (0.62, 0.48),
            (0.72, 0.62),
            (0.82, 0.48),
            (0.88, 0.22),
        ],
        accent,
    );
    pen.arc((0.72, 0.62), 0.06, 0.0, std::f32::consts::TAU, accent);
}

/// f(x): a script f, then (x) in the accent colour.
fn formula(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.arc((0.42, 0.24), 0.1, 0.0, 2.6, fg);
    pen.line(&[(0.32, 0.25), (0.26, 0.78)], fg);
    pen.arc((0.16, 0.76), 0.1, -2.6, 0.0, fg);
    pen.line(&[(0.14, 0.44), (0.44, 0.44)], fg);
    pen.arc((0.66, 0.56), 0.22, 2.2, 4.1, accent);
    pen.arc((0.7, 0.56), 0.22, -0.95, 0.95, accent);
    pen.line(&[(0.6, 0.46), (0.78, 0.68)], accent);
    pen.line(&[(0.78, 0.46), (0.6, 0.68)], accent);
}

/// A table with its header filled and one row in the accent colour.
fn design_table(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.14, 0.18),
            (0.86, 0.18),
            (0.86, 0.82),
            (0.14, 0.82),
            (0.14, 0.18),
        ],
        fg,
    );
    pen.line(&[(0.14, 0.36), (0.86, 0.36)], fg);
    pen.line(&[(0.42, 0.18), (0.42, 0.82)], fg);
    pen.line(&[(0.14, 0.52), (0.86, 0.52)], accent);
    pen.line(&[(0.14, 0.66), (0.86, 0.66)], accent);
}

/// A decision: one line that splits into two, the taken one accented.
fn rule(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.16, 0.5), (0.42, 0.5)], fg);
    pen.line(&[(0.42, 0.5), (0.62, 0.26), (0.84, 0.26)], accent);
    pen.line(&[(0.42, 0.5), (0.62, 0.74), (0.84, 0.74)], fg);
    pen.line(&[(0.76, 0.18), (0.84, 0.26), (0.76, 0.34)], accent);
}

/// A tick in a box.
fn check(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[
            (0.72, 0.16),
            (0.16, 0.16),
            (0.16, 0.84),
            (0.84, 0.84),
            (0.84, 0.48),
        ],
        fg,
    );
    pen.line(&[(0.32, 0.48), (0.48, 0.66), (0.88, 0.18)], accent);
}
