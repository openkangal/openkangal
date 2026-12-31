// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `update` (`kangal_commands::modules::update`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("update", update);
    r.icon("compute_again", compute_again);
    r.icon("mend_picks", mend_picks);
}

/// Two arrows chasing each other round a circle.
fn update(pen: &Pen) {
    let accent = pen.accent;
    pen.arc_arrow((0.5, 0.5), 0.32, 100.0, 260.0, accent);
    pen.arc_arrow((0.5, 0.5), 0.32, 280.0, 440.0, accent);
}

/// The arrows of Update round a solid: all of it is made again.
fn compute_again(pen: &Pen) {
    update(pen);
    pen.arc_arrow((0.5, 0.5), 0.14, 100.0, 440.0, pen.accent);
}

/// A dashed face, and an arrow from it to the face that is there now.
fn mend_picks(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    for x in [0.06, 0.22, 0.38] {
        pen.line(&[(x, 0.1), (x + 0.09, 0.1)], fg);
        pen.line(&[(x, 0.46), (x + 0.09, 0.46)], fg);
    }
    pen.line(&[(0.06, 0.2), (0.06, 0.34)], fg);
    pen.line(&[(0.47, 0.2), (0.47, 0.34)], fg);
    let new = [(0.5, 0.56), (0.94, 0.56), (0.94, 0.92), (0.5, 0.92)];
    pen.fill(&new, accent.gamma_multiply(0.3));
    pen.closed(&new, accent);
    pen.line(&[(0.26, 0.54), (0.26, 0.76), (0.42, 0.76)], accent);
    pen.line(&[(0.34, 0.68), (0.42, 0.76), (0.34, 0.84)], accent);
}
