// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icons of the tools for the drawing as a whole.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("drw_style", style);
    r.icon("drw_sheet_notes", notes);
    r.icon("drw_changes", changes);
    r.icon("drw_copy_sheet", copy);
    r.icon("drw_move_sheet", order);
    r.icon("drw_arrange_balloons", balloons);
    r.icon("drw_hole_ring", ring);
    r.icon("drw_general_roughness", general);
}

const SHEET: [(f32, f32); 4] = [(0.1, 0.15), (0.9, 0.15), (0.9, 0.85), (0.1, 0.85)];

/// Lines one wider than the other, and a letter.
fn style(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.08, 0.2), (0.92, 0.2)], fg);
    for y in [0.36, 0.4, 0.44] {
        pen.line(&[(0.08, y), (0.92, y)], fg);
    }
    let accent = pen.accent;
    pen.line(&[(0.32, 0.92), (0.5, 0.56), (0.68, 0.92)], accent);
    pen.line(&[(0.39, 0.79), (0.61, 0.79)], accent);
}

/// A sheet; written rows on its block.
fn notes(pen: &Pen) {
    pen.closed(&SHEET, pen.fg);
    let accent = pen.accent;
    pen.closed(
        &[(0.45, 0.45), (0.9, 0.45), (0.9, 0.85), (0.45, 0.85)],
        accent,
    );
    for y in [0.58, 0.71] {
        pen.line(&[(0.52, y), (0.83, y)], accent);
    }
}

/// A list of rows and a flag.
fn changes(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(&[(0.08, 0.5), (0.92, 0.5), (0.92, 0.92), (0.08, 0.92)], fg);
    pen.line(&[(0.08, 0.71), (0.92, 0.71)], fg);
    pen.line(&[(0.28, 0.5), (0.28, 0.92)], fg);
    let accent = pen.accent;
    pen.closed(&[(0.35, 0.4), (0.5, 0.1), (0.65, 0.4)], accent);
}

/// A sheet before another.
fn copy(pen: &Pen) {
    pen.closed(&[(0.3, 0.1), (0.92, 0.1), (0.92, 0.6), (0.3, 0.6)], pen.fg);
    pen.closed(
        &[(0.08, 0.38), (0.7, 0.38), (0.7, 0.88), (0.08, 0.88)],
        pen.accent,
    );
}

/// Sheets in a row and an arrow over them.
fn order(pen: &Pen) {
    let fg = pen.fg;
    for x in [0.06, 0.38, 0.7] {
        pen.closed(
            &[(x, 0.5), (x + 0.24, 0.5), (x + 0.24, 0.88), (x, 0.88)],
            fg,
        );
    }
    let accent = pen.accent;
    pen.line(
        &[(0.18, 0.4), (0.18, 0.2), (0.82, 0.2), (0.82, 0.4)],
        accent,
    );
    pen.line(&[(0.74, 0.3), (0.82, 0.4), (0.9, 0.3)], accent);
}

/// Balloons in a row over a part, their leaders side by side.
fn balloons(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(&[(0.1, 0.65), (0.9, 0.65), (0.9, 0.9), (0.1, 0.9)], fg);
    for x in [0.18, 0.5, 0.82] {
        pen.circle((x, 0.2), 0.11, pen.accent);
        pen.line(&[(x, 0.31), (x, 0.72)], fg);
    }
}

/// Holes on a circle.
fn ring(pen: &Pen) {
    pen.circle((0.5, 0.5), 0.33, pen.accent);
    for (x, y) in [(0.83, 0.5), (0.5, 0.17), (0.17, 0.5), (0.5, 0.83)] {
        pen.circle((x, y), 0.1, pen.fg);
    }
}

/// A surface sign and brackets after it.
fn general(pen: &Pen) {
    let accent = pen.accent;
    pen.line(
        &[(0.06, 0.55), (0.18, 0.8), (0.42, 0.25), (0.56, 0.25)],
        accent,
    );
    pen.line(&[(0.06, 0.55), (0.29, 0.55)], accent);
    let fg = pen.fg;
    pen.line(&[(0.7, 0.4), (0.62, 0.52), (0.62, 0.7), (0.7, 0.82)], fg);
    pen.line(&[(0.86, 0.4), (0.94, 0.52), (0.94, 0.7), (0.86, 0.82)], fg);
    pen.line(&[(0.71, 0.62), (0.77, 0.74), (0.85, 0.5)], fg);
}
