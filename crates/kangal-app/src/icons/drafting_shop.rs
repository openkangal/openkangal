// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icons of the tools for what a shop reads from a drawing.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("drw_hole_note", hole_note);
    r.icon("drw_check_dimensions", check);
    r.icon("drw_part_notes", part_notes);
}

/// A solid, and a frame that comes from it to the sheet.
fn part_notes(pen: &Pen) {
    let fg = pen.fg;
    pen.line(
        &[
            (0.08, 0.6),
            (0.3, 0.5),
            (0.52, 0.6),
            (0.3, 0.7),
            (0.08, 0.6),
        ],
        fg,
    );
    pen.line(
        &[
            (0.08, 0.6),
            (0.08, 0.82),
            (0.3, 0.92),
            (0.52, 0.82),
            (0.52, 0.6),
        ],
        fg,
    );
    pen.line(&[(0.3, 0.7), (0.3, 0.92)], fg);
    let accent = pen.accent;
    pen.line(&[(0.4, 0.55), (0.55, 0.36)], accent);
    pen.line(
        &[
            (0.42, 0.12),
            (0.94, 0.12),
            (0.94, 0.36),
            (0.42, 0.36),
            (0.42, 0.12),
        ],
        accent,
    );
    pen.line(&[(0.64, 0.12), (0.64, 0.36)], accent);
}

/// A hole, and two rows of words on a leader from it.
fn hole_note(pen: &Pen) {
    pen.circle((0.28, 0.7), 0.18, pen.fg);
    let accent = pen.accent;
    pen.line(&[(0.41, 0.57), (0.55, 0.36), (0.94, 0.36)], accent);
    pen.line(&[(0.6, 0.12), (0.92, 0.12)], accent);
    pen.line(&[(0.6, 0.24), (0.84, 0.24)], accent);
}

/// A dimension, and a tick.
fn check(pen: &Pen) {
    let fg = pen.fg;
    pen.line(&[(0.1, 0.1), (0.1, 0.5)], fg);
    pen.line(&[(0.9, 0.1), (0.9, 0.5)], fg);
    pen.line(&[(0.1, 0.28), (0.9, 0.28)], fg);
    pen.line(&[(0.2, 0.21), (0.1, 0.28), (0.2, 0.35)], fg);
    pen.line(&[(0.8, 0.21), (0.9, 0.28), (0.8, 0.35)], fg);
    pen.line(&[(0.32, 0.7), (0.46, 0.86), (0.72, 0.5)], pen.accent);
}
