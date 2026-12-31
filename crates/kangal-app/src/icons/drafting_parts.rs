// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icons of the tools for views of products and parts.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("drw_edge_line", edge_line);
    r.icon("drw_view_to_sheet", view_to_sheet);
    r.icon("drw_bend_table", bend_table);
}

/// A corner of a part, one edge of it dashed.
fn edge_line(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.15, 0.4), (0.15, 0.9), (0.85, 0.9), (0.85, 0.4)], fg);
    pen.dashed(&[(0.15, 0.4), (0.85, 0.4)], pen.accent);
    pen.line(&[(0.15, 0.4), (0.4, 0.14), (0.6, 0.14), (0.85, 0.4)], fg);
}

/// Two sheets, a view going to the second.
fn view_to_sheet(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(&[(0.05, 0.1), (0.5, 0.1), (0.5, 0.5), (0.05, 0.5)], fg);
    pen.closed(&[(0.5, 0.55), (0.95, 0.55), (0.95, 0.92), (0.5, 0.92)], fg);
    let accent = pen.accent;
    pen.closed(
        &[(0.15, 0.2), (0.34, 0.2), (0.34, 0.38), (0.15, 0.38)],
        accent,
    );
    pen.arrow((0.3, 0.44), (0.68, 0.74), accent);
}

/// A bent strip and rows.
fn bend_table(pen: &Pen) {
    pen.line(&[(0.08, 0.12), (0.08, 0.4), (0.5, 0.4)], pen.accent);
    let fg = pen.fg;
    pen.closed(&[(0.3, 0.5), (0.94, 0.5), (0.94, 0.92), (0.3, 0.92)], fg);
    for y in [0.64, 0.78] {
        pen.line(&[(0.3, y), (0.94, y)], fg);
    }
    pen.line(&[(0.5, 0.5), (0.5, 0.92)], fg);
}
