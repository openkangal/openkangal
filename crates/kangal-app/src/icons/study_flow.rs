// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the flows (`kangal_cmd_analysis::modules::study_flow`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_case_flow_through", through);
    r.icon("ana_case_flow_around", around);
    r.icon("ana_inlet", inlet);
    r.icon("ana_open_end", open_end);
    r.icon("ana_moving_wall", moving_wall);
    r.icon("ana_flow_zone", zone);
    r.icon("ana_blowing_wall", blowing);
}

/// A wall with holes, and what comes out of them.
fn blowing(pen: &Pen) {
    for x in [0.08, 0.34, 0.6, 0.86] {
        pen.line(&[(x, 0.78), (x + 0.1, 0.78)], pen.fg);
    }
    for x in [0.26, 0.52, 0.78] {
        pen.line(&[(x, 0.72), (x, 0.36)], pen.accent);
        pen.line(&[(x - 0.07, 0.46), (x, 0.36), (x + 0.07, 0.46)], pen.accent);
    }
    pen.line(&[(0.1, 0.2), (0.9, 0.2)], pen.fg);
}

/// An arrow from `x` to `to` at the height `y`.
fn arrow(pen: &Pen, x: f32, to: f32, y: f32) {
    pen.line(&[(x, y), (to, y)], pen.accent);
    pen.line(
        &[(to - 0.1, y - 0.09), (to, y), (to - 0.1, y + 0.09)],
        pen.accent,
    );
}

/// A passage that gets narrower, and the flow through it.
fn through(pen: &Pen) {
    pen.line(&[(0.1, 0.2), (0.4, 0.2), (0.6, 0.34), (0.9, 0.34)], pen.fg);
    pen.line(&[(0.1, 0.8), (0.4, 0.8), (0.6, 0.66), (0.9, 0.66)], pen.fg);
    arrow(pen, 0.14, 0.86, 0.5);
}

/// A body between two lines of a stream.
fn around(pen: &Pen) {
    pen.closed(
        &[
            (0.36, 0.5),
            (0.46, 0.38),
            (0.62, 0.42),
            (0.7, 0.5),
            (0.62, 0.58),
            (0.46, 0.62),
        ],
        pen.fg,
    );
    pen.line(
        &[(0.1, 0.4), (0.28, 0.36), (0.48, 0.2), (0.66, 0.26)],
        pen.accent,
    );
    arrow(pen, 0.66, 0.9, 0.26);
    pen.line(
        &[(0.1, 0.6), (0.28, 0.64), (0.48, 0.8), (0.66, 0.74)],
        pen.accent,
    );
    arrow(pen, 0.66, 0.9, 0.74);
}

/// The mouth of a passage.
fn mouth(pen: &Pen) {
    pen.line(&[(0.46, 0.1), (0.46, 0.3), (0.9, 0.3)], pen.fg);
    pen.line(&[(0.46, 0.9), (0.46, 0.7), (0.9, 0.7)], pen.fg);
}

fn inlet(pen: &Pen) {
    mouth(pen);
    arrow(pen, 0.1, 0.7, 0.5);
}

/// The mouth with the two ways through it.
fn open_end(pen: &Pen) {
    mouth(pen);
    pen.line(&[(0.1, 0.5), (0.8, 0.5)], pen.accent);
    pen.line(&[(0.2, 0.41), (0.1, 0.5), (0.2, 0.59)], pen.accent);
    pen.line(&[(0.7, 0.41), (0.8, 0.5), (0.7, 0.59)], pen.accent);
}

/// A wall with strokes behind it that slides.
fn moving_wall(pen: &Pen) {
    pen.line(&[(0.1, 0.6), (0.9, 0.6)], pen.fg);
    for x in [0.2, 0.4, 0.6, 0.8] {
        pen.line(&[(x, 0.6), (x - 0.1, 0.76)], pen.fg);
    }
    arrow(pen, 0.2, 0.8, 0.36);
}

/// A filter across a passage.
fn zone(pen: &Pen) {
    pen.line(&[(0.1, 0.2), (0.9, 0.2)], pen.fg);
    pen.line(&[(0.1, 0.8), (0.9, 0.8)], pen.fg);
    pen.closed(&[(0.4, 0.2), (0.6, 0.2), (0.6, 0.8), (0.4, 0.8)], pen.fg);
    for y in [0.35, 0.65] {
        pen.line(&[(0.4, y), (0.6, y - 0.1)], pen.fg);
    }
    arrow(pen, 0.14, 0.9, 0.5);
}
