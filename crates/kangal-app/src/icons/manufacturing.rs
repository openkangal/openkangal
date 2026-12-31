// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of module `manufacturing`: the part in the
//! foreground colour, what makes it in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.workbench_icon("wb_manufacturing", check);
    r.icon("make_check", check);
    r.icon("make_machining", machining);
    r.icon("make_printing", printing);
    r.icon("make_sheet", sheet);
    r.icon("make_moulding", moulding);
    r.icon("make_tube", tube);
    r.icon("make_shop", shop);
    r.icon("make_cost", cost);
    r.icon("make_cost_over", cost_over);
}

/// A part with a pocket and a tick on it.
fn check(pen: &Pen) {
    pen.closed(
        &[
            (0.08, 0.4),
            (0.3, 0.4),
            (0.3, 0.62),
            (0.56, 0.62),
            (0.56, 0.4),
            (0.78, 0.4),
            (0.78, 0.9),
            (0.08, 0.9),
        ],
        pen.fg,
    );
    pen.line(&[(0.54, 0.24), (0.68, 0.38), (0.94, 0.08)], pen.accent);
}

/// An end mill over a pocket.
fn machining(pen: &Pen) {
    pen.closed(
        &[
            (0.08, 0.55),
            (0.36, 0.55),
            (0.36, 0.76),
            (0.64, 0.76),
            (0.64, 0.55),
            (0.92, 0.55),
            (0.92, 0.92),
            (0.08, 0.92),
        ],
        pen.fg,
    );
    pen.closed(
        &[(0.42, 0.08), (0.58, 0.08), (0.58, 0.68), (0.42, 0.68)],
        pen.accent,
    );
    for y in [0.3, 0.46, 0.62] {
        pen.line(&[(0.42, y), (0.58, y - 0.12)], pen.accent);
    }
}

/// Layers on each other under a nozzle.
fn printing(pen: &Pen) {
    for (y, half) in [(0.9, 0.36), (0.78, 0.32), (0.66, 0.28), (0.54, 0.24)] {
        pen.line(&[(0.5 - half, y), (0.5 + half, y)], pen.fg);
    }
    pen.closed(
        &[
            (0.4, 0.08),
            (0.6, 0.08),
            (0.6, 0.28),
            (0.52, 0.42),
            (0.48, 0.42),
            (0.4, 0.28),
        ],
        pen.accent,
    );
}

/// A tube bent round its die.
fn tube(pen: &Pen) {
    pen.line(
        &[
            (0.08, 0.2),
            (0.5, 0.2),
            (0.74, 0.32),
            (0.84, 0.56),
            (0.84, 0.92),
        ],
        pen.fg,
    );
    pen.line(
        &[
            (0.08, 0.4),
            (0.46, 0.4),
            (0.6, 0.46),
            (0.64, 0.6),
            (0.64, 0.92),
        ],
        pen.fg,
    );
    pen.line(&[(0.08, 0.2), (0.08, 0.4)], pen.fg);
    pen.line(&[(0.64, 0.92), (0.84, 0.92)], pen.fg);
    pen.closed(
        &[
            (0.14, 0.52),
            (0.4, 0.52),
            (0.52, 0.64),
            (0.52, 0.88),
            (0.14, 0.88),
        ],
        pen.accent,
    );
}

/// A bent sheet over the groove of its die.
fn sheet(pen: &Pen) {
    pen.line(&[(0.08, 0.3), (0.5, 0.62), (0.92, 0.3)], pen.fg);
    pen.line(&[(0.08, 0.2), (0.5, 0.52), (0.92, 0.2)], pen.fg);
    pen.closed(
        &[
            (0.14, 0.62),
            (0.3, 0.62),
            (0.5, 0.78),
            (0.7, 0.62),
            (0.86, 0.62),
            (0.86, 0.92),
            (0.14, 0.92),
        ],
        pen.accent,
    );
}

/// The two halves of a mould around a cup.
fn moulding(pen: &Pen) {
    pen.closed(
        &[
            (0.12, 0.92),
            (0.12, 0.44),
            (0.3, 0.44),
            (0.36, 0.76),
            (0.64, 0.76),
            (0.7, 0.44),
            (0.88, 0.44),
            (0.88, 0.92),
        ],
        pen.fg,
    );
    pen.closed(
        &[
            (0.12, 0.08),
            (0.88, 0.08),
            (0.88, 0.3),
            (0.62, 0.3),
            (0.57, 0.62),
            (0.43, 0.62),
            (0.38, 0.3),
            (0.12, 0.3),
        ],
        pen.accent,
    );
}

/// A list of values with one marked.
fn shop(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.08), (0.88, 0.08), (0.88, 0.92), (0.12, 0.92)],
        pen.fg,
    );
    for y in [0.28, 0.72] {
        pen.line(&[(0.24, y), (0.52, y)], pen.fg);
        pen.line(&[(0.64, y), (0.76, y)], pen.fg);
    }
    pen.line(&[(0.24, 0.5), (0.52, 0.5)], pen.accent);
    pen.line(&[(0.64, 0.5), (0.76, 0.5)], pen.accent);
}

/// A part with a price tag.
fn cost(pen: &Pen) {
    pen.closed(
        &[(0.08, 0.5), (0.5, 0.5), (0.5, 0.92), (0.08, 0.92)],
        pen.fg,
    );
    pen.closed(
        &[
            (0.38, 0.34),
            (0.62, 0.1),
            (0.92, 0.1),
            (0.92, 0.4),
            (0.68, 0.64),
        ],
        pen.accent,
    );
    pen.line(&[(0.76, 0.24), (0.82, 0.24), (0.82, 0.3)], pen.accent);
}

/// Two lines of cost that cross.
fn cost_over(pen: &Pen) {
    pen.line(&[(0.1, 0.08), (0.1, 0.9), (0.92, 0.9)], pen.fg);
    pen.line(
        &[(0.18, 0.2), (0.34, 0.5), (0.58, 0.66), (0.88, 0.72)],
        pen.accent,
    );
    pen.line(&[(0.18, 0.44), (0.88, 0.4)], pen.fg);
}
