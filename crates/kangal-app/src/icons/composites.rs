// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of module `composites`: sheets on each other.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    // The Start menu row of the tab (kangal_core::start_rows).
    r.workbench_icon("tab_composites", layup);
    r.icon("cmp_layup", layup);
    r.icon("cmp_layup_mirror", layup_mirror);
    r.icon("cmp_core_sample", core_sample);
    r.icon("cmp_ply_book", ply_book);
    r.icon("cmp_calculator", calculator);
    r.icon("cmp_thickness", thickness);
    r.icon("cmp_roll", on_roll);
}

/// Steps of a laminate with the thickness told at the highest one.
fn thickness(pen: &Pen) {
    pen.closed(
        &[
            (0.08, 0.8),
            (0.92, 0.8),
            (0.92, 0.66),
            (0.68, 0.66),
            (0.68, 0.5),
            (0.42, 0.5),
            (0.42, 0.3),
            (0.08, 0.3),
        ],
        pen.fg,
    );
    pen.arrow((0.25, 0.56), (0.25, 0.32), pen.accent);
    pen.arrow((0.25, 0.54), (0.25, 0.78), pen.accent);
}

/// A band of cloth with patterns lying on it.
fn on_roll(pen: &Pen) {
    pen.closed(
        &[(0.06, 0.24), (0.94, 0.24), (0.94, 0.76), (0.06, 0.76)],
        pen.fg,
    );
    pen.closed(
        &[(0.12, 0.3), (0.5, 0.3), (0.38, 0.7), (0.12, 0.7)],
        pen.accent,
    );
    pen.closed(
        &[(0.6, 0.3), (0.84, 0.3), (0.72, 0.7), (0.48, 0.7)],
        pen.accent,
    );
}

/// A sheet seen from the front and above, its middle at height `y`.
fn sheet(y: f32) -> [Pt; 4] {
    [(0.5, y - 0.16), (0.92, y), (0.5, y + 0.16), (0.08, y)]
}

/// Three plies, the last one coming down with its fibres.
fn layup(pen: &Pen) {
    pen.closed(&sheet(0.76), pen.fg);
    pen.closed(&sheet(0.58), pen.fg);
    pen.closed(&sheet(0.28), pen.accent);
    for k in 1..4 {
        let t = 0.25 * k as f32;
        let from = (0.08 + 0.42 * t, 0.28 - 0.16 * t);
        pen.line(&[from, (from.0 + 0.42, from.1 + 0.16)], pen.accent);
    }
}

/// Fibres on both sides of a plane, leaning towards each other.
fn layup_mirror(pen: &Pen) {
    pen.line(&[(0.5, 0.06), (0.5, 0.94)], pen.fg);
    for (x, colour) in [(0.08, pen.fg), (0.92, pen.accent)] {
        let inner = 0.5 + 0.2 * (x - 0.5);
        pen.closed(&[(x, 0.2), (inner, 0.2), (inner, 0.8), (x, 0.8)], colour);
        pen.line(&[(x, 0.5), (inner, 0.2)], colour);
        pen.line(&[(x, 0.8), (inner, 0.5)], colour);
    }
}

/// A drilled core of layers.
fn core_sample(pen: &Pen) {
    pen.closed(&[(0.3, 0.1), (0.7, 0.1), (0.7, 0.9), (0.3, 0.9)], pen.fg);
    for y in [0.26, 0.42, 0.58, 0.74] {
        pen.line(&[(0.3, y), (0.7, y)], pen.fg);
    }
    for y in [0.42, 0.74] {
        pen.line(&[(0.32, y), (0.46, y - 0.16)], pen.accent);
        pen.line(&[(0.54, y), (0.68, y - 0.16)], pen.accent);
    }
}

/// A page with a cut pattern and lines of text.
fn ply_book(pen: &Pen) {
    pen.closed(
        &[(0.16, 0.08), (0.84, 0.08), (0.84, 0.92), (0.16, 0.92)],
        pen.fg,
    );
    pen.closed(
        &[
            (0.28, 0.22),
            (0.64, 0.18),
            (0.72, 0.4),
            (0.44, 0.52),
            (0.28, 0.44),
        ],
        pen.accent,
    );
    for y in [0.64, 0.78] {
        pen.line(&[(0.28, y), (0.72, y)], pen.fg);
    }
}

/// A plate of two layers pulled at both ends.
fn calculator(pen: &Pen) {
    pen.closed(
        &[(0.28, 0.36), (0.72, 0.36), (0.72, 0.64), (0.28, 0.64)],
        pen.fg,
    );
    pen.line(&[(0.28, 0.5), (0.72, 0.5)], pen.fg);
    pen.arrow((0.72, 0.5), (0.96, 0.5), pen.accent);
    pen.arrow((0.28, 0.5), (0.04, 0.5), pen.accent);
}
