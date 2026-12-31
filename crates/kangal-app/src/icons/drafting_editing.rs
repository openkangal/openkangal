// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icons of the tools that work on placed dimensions and notes.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("drw_dim_interrupt", interrupt);
    r.icon("drw_dim_reroute", reroute);
    r.icon("drw_note_replicate", replicate);
    r.icon("drw_point_table", point_table);
}

/// A dimension; a gap in one of its extension lines.
fn interrupt(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.15, 0.22), (0.85, 0.22)], fg);
    pen.line(&[(0.15, 0.1), (0.15, 0.9)], fg);
    let accent = pen.accent;
    pen.line(&[(0.85, 0.1), (0.85, 0.42)], accent);
    pen.line(&[(0.85, 0.66), (0.85, 0.9)], accent);
}

/// An extension line that leaves one edge for another.
fn reroute(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.15, 0.1), (0.15, 0.6)], fg);
    pen.line(&[(0.15, 0.2), (0.88, 0.2)], fg);
    pen.line(&[(0.05, 0.75), (0.5, 0.75), (0.5, 0.92), (0.95, 0.92)], fg);
    let accent = pen.accent;
    pen.line(&[(0.5, 0.3), (0.5, 0.66)], accent);
    pen.line(&[(0.5, 0.48), (0.88, 0.48), (0.88, 0.84)], accent);
    pen.line(&[(0.8, 0.74), (0.88, 0.84), (0.96, 0.74)], accent);
}

/// A note on its leader, and the same again.
fn replicate(pen: &Pen) {
    for (x, color) in [(0.0, pen.fg), (0.44, pen.accent)] {
        pen.line(&[(x + 0.06, 0.88), (x + 0.2, 0.4)], color);
        pen.line(&[(x + 0.2, 0.4), (x + 0.48, 0.4)], color);
        pen.line(&[(x + 0.24, 0.22), (x + 0.44, 0.22)], color);
        pen.line(&[(x + 0.34, 0.22), (x + 0.34, 0.34)], color);
    }
}

/// Points beside a table of two columns.
fn point_table(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(
        &[(0.42, 0.15), (0.94, 0.15), (0.94, 0.85), (0.42, 0.85)],
        fg,
    );
    pen.line(&[(0.68, 0.15), (0.68, 0.85)], fg);
    for y in [0.38, 0.62] {
        pen.line(&[(0.42, y), (0.94, y)], fg);
    }
    let accent = pen.accent;
    for at in [(0.14, 0.27), (0.26, 0.5), (0.12, 0.73)] {
        pen.circle(at, 0.055, accent);
    }
}
