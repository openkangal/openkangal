// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `sketch_3d` (`kangal_commands::modules::sketch_3d`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("project_3d", project_3d);
    r.icon("intersect_3d", intersect_3d);
    r.icon("silhouette_3d", silhouette_3d);
    r.icon("sketch_isolate", sketch_isolate);
    r.icon("snap_3d", snap_3d);
    r.icon("sketch_output", sketch_output);
    r.icon("sketch_profile", sketch_profile);
}

/// Project / Intersect 3D Elements: a box edge above the sketch plane and what
/// it gives there, in the accent colour.
fn project_3d(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let plane = [(0.06, 0.66), (0.7, 0.66), (0.94, 0.9), (0.3, 0.9)];
    pen.closed(&plane, fg.gamma_multiply(0.7));
    pen.line(&[(0.26, 0.14), (0.66, 0.14)], fg);
    for x in [0.3, 0.62] {
        pen.line(&[(x, 0.22), (x, 0.66)], fg.gamma_multiply(0.5));
    }
    pen.line(&[(0.3, 0.78), (0.62, 0.78)], accent);
}

fn intersect_3d(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let plane = [(0.06, 0.48), (0.7, 0.48), (0.94, 0.74), (0.3, 0.74)];
    pen.closed(&plane, fg.gamma_multiply(0.7));
    // A wall through the plane, and the line where they meet.
    pen.closed(
        &[(0.42, 0.14), (0.64, 0.14), (0.64, 0.92), (0.42, 0.92)],
        fg,
    );
    pen.line(&[(0.42, 0.61), (0.64, 0.61)], accent);
}

/// A ball above the sketch plane and its outline there.
fn silhouette_3d(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let plane = [(0.06, 0.62), (0.7, 0.62), (0.94, 0.94), (0.3, 0.94)];
    pen.closed(&plane, fg.gamma_multiply(0.7));
    pen.circle((0.5, 0.26), 0.17, fg);
    for x in [0.33, 0.67] {
        pen.line(&[(x, 0.3), (x, 0.74)], fg.gamma_multiply(0.5));
    }
    pen.circle((0.5, 0.78), 0.12, accent);
}

fn sketch_isolate(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A link broken in two, the freed element in the accent colour.
    pen.circle((0.3, 0.3), 0.14, fg);
    pen.line(&[(0.4, 0.4), (0.48, 0.48)], fg);
    pen.line(&[(0.6, 0.6), (0.86, 0.86)], accent);
    pen.line(&[(0.52, 0.66), (0.66, 0.52)], DANGER);
}

fn snap_3d(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A box corner with a magnet ring on it.
    pen.line(&[(0.14, 0.86), (0.14, 0.4), (0.6, 0.4)], fg);
    pen.line(&[(0.14, 0.4), (0.4, 0.14), (0.86, 0.14)], fg);
    pen.line(&[(0.6, 0.4), (0.86, 0.14)], fg);
    pen.circle((0.6, 0.4), 0.13, accent);
    pen.dot((0.6, 0.4), 0.05, accent);
}

/// The way out of the sketch: an arrow up.
fn way_out(pen: &Pen) {
    pen.line(&[(0.84, 0.9), (0.84, 0.3)], pen.accent);
    pen.line(&[(0.74, 0.42), (0.84, 0.28), (0.94, 0.42)], pen.accent);
}

/// One side of an outline given out.
fn sketch_output(pen: &Pen) {
    pen.line(
        &[(0.6, 0.2), (0.1, 0.2), (0.1, 0.8), (0.6, 0.8)],
        pen.fg.gamma_multiply(0.6),
    );
    pen.line(&[(0.6, 0.2), (0.6, 0.8)], pen.accent);
    way_out(pen);
}

/// A whole outline given out.
fn sketch_profile(pen: &Pen) {
    pen.closed(
        &[(0.1, 0.2), (0.6, 0.2), (0.6, 0.8), (0.1, 0.8)],
        pen.accent,
    );
    way_out(pen);
}
