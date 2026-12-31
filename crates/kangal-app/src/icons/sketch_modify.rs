// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `sketch_modify` (`kangal_commands::modules::sketch_modify`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("corner", corner);
    r.icon("chamfer", chamfer);
    r.icon("trim", trim);
    r.icon("quick_trim", quick_trim);
    r.icon("break", break_);
    r.icon("close_arc", close_arc);
    r.icon("complement", complement);
    r.icon("mirror", mirror);
    r.icon("symmetry", symmetry);
    r.icon("translate", translate);
    r.icon("rotate", rotate);
    r.icon("scale", scale);
    r.icon("offset", offset);
    r.icon("sketch_pattern", sketch_pattern);
}

fn corner(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two sides meeting, the corner between them rounded.
    pen.line(&[(0.14, 0.1), (0.14, 0.5)], fg);
    pen.line(&[(0.52, 0.88), (0.9, 0.88)], fg);
    pen.arc(
        (0.52, 0.5),
        0.38,
        std::f32::consts::PI,
        3.0 * FRAC_PI_2,
        accent,
    );
    pen.dot((0.14, 0.88), 0.05, accent);
}

fn chamfer(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.14, 0.1), (0.14, 0.5)], fg);
    pen.line(&[(0.52, 0.88), (0.9, 0.88)], fg);
    pen.line(&[(0.14, 0.5), (0.52, 0.88)], accent);
    pen.dot((0.14, 0.88), 0.05, accent);
}

fn trim(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two lines crossing, each cut at the crossing: the kept halves
    // solid (a "<"), the removed halves dashed.
    pen.line(&[(0.1, 0.12), (0.5, 0.5), (0.1, 0.88)], fg);
    pen.dashed(&[(0.5, 0.5), (0.9, 0.12)], accent);
    pen.dashed(&[(0.5, 0.5), (0.9, 0.88)], accent);
}

fn quick_trim(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // One stroke across a line takes the piece out: a bolt in the gap.
    pen.line(&[(0.06, 0.5), (0.3, 0.5)], fg);
    pen.line(&[(0.7, 0.5), (0.94, 0.5)], fg);
    pen.line(
        &[(0.62, 0.06), (0.36, 0.52), (0.58, 0.52), (0.4, 0.94)],
        accent,
    );
}

fn break_(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // One line in two, with the point where it was cut.
    pen.line(&[(0.08, 0.5), (0.42, 0.5)], fg);
    pen.line(&[(0.58, 0.5), (0.92, 0.5)], fg);
    pen.line(&[(0.42, 0.34), (0.42, 0.66)], accent);
    pen.line(&[(0.58, 0.34), (0.58, 0.66)], accent);
}

/// Close: an arc, and the rest that closes it into a circle.
fn close_arc(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let c = (0.5, 0.5);
    pen.arc(c, 0.36, 0.3, 3.6, fg);
    pen.arc(c, 0.36, 3.6, 0.3 + std::f32::consts::TAU, accent);
    pen.dot(c, 0.06, accent);
}

/// Complement: a dashed arc that was, the other part of its circle drawn.
fn complement(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let c = (0.5, 0.5);
    pen.arc(c, 0.36, 0.6, 2.5, fg.gamma_multiply(0.45));
    pen.arc(c, 0.36, 2.5, 0.6 + std::f32::consts::TAU, accent);
    for a in [0.6f32, 2.5] {
        pen.dot((c.0 + 0.36 * a.cos(), c.1 - 0.36 * a.sin()), 0.06, fg);
    }
}

fn mirror(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.5, 0.06), (0.5, 0.94)], fg);
    pen.closed(&[(0.12, 0.3), (0.4, 0.5), (0.12, 0.74)], fg);
    pen.closed(&[(0.88, 0.3), (0.6, 0.5), (0.88, 0.74)], accent);
}

fn symmetry(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The shape itself crosses over the line.
    pen.dashed(&[(0.5, 0.06), (0.5, 0.94)], fg);
    pen.dashed(&[(0.12, 0.3), (0.4, 0.5), (0.12, 0.74)], fg);
    pen.closed(&[(0.88, 0.3), (0.6, 0.5), (0.88, 0.74)], accent);
    pen.arrow((0.3, 0.14), (0.7, 0.14), fg);
}

fn translate(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.08, 0.5), (0.36, 0.5), (0.36, 0.78), (0.08, 0.78)], fg);
    pen.dashed(
        &[(0.64, 0.22), (0.92, 0.22), (0.92, 0.5), (0.64, 0.5)],
        accent,
    );
    pen.arrow((0.3, 0.46), (0.66, 0.26), accent);
}

fn rotate(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.3, 0.42), (0.58, 0.42), (0.58, 0.7), (0.3, 0.7)], fg);
    pen.arc_arrow((0.44, 0.56), 0.4, 20.0, 200.0, accent);
    pen.dot((0.44, 0.56), 0.05, accent);
}

fn scale(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.9), (0.4, 0.9), (0.4, 0.6), (0.1, 0.6)], fg);
    pen.closed(&[(0.1, 0.9), (0.9, 0.9), (0.9, 0.1), (0.1, 0.1)], accent);
    pen.arrow((0.4, 0.6), (0.82, 0.18), accent);
}

fn offset(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.8), (0.1, 0.5), (0.5, 0.2), (0.9, 0.2)], fg);
    pen.line(
        &[(0.34, 0.9), (0.34, 0.62), (0.58, 0.44), (0.9, 0.44)],
        accent,
    );
}

/// Pattern: one circle and its copies in two rows.
fn sketch_pattern(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.2, 0.72), 0.11, fg);
    for at in [
        (0.5, 0.72),
        (0.8, 0.72),
        (0.2, 0.32),
        (0.5, 0.32),
        (0.8, 0.32),
    ] {
        pen.circle(at, 0.11, accent);
    }
}
