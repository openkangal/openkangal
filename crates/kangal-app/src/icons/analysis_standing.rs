// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of what a part as it stands needs
//! (`kangal_cmd_analysis::modules::analysis`): Carried Mass, Free Part, Plies in
//! Body, Reinforcing Bars, Coat, Directed Pressure, Closed Room, Pair of Forces and
//! Switch Off / On.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_carried_mass", carried_mass);
    r.icon("ana_free_part", free_part);
    r.icon("ana_plies_in_body", plies_in_body);
    r.icon("ana_bars_inside", bars_inside);
    r.icon("ana_face_coat", face_coat);
    r.icon("ana_pressure_along", pressure_along);
    r.icon("ana_closed_room", closed_room);
    r.icon("ana_force_pair", force_pair);
    r.icon("ana_switch", switch);
}

/// A weight led by the end of a held beam.
fn carried_mass(pen: &Pen) {
    pen.line(&[(0.12, 0.2), (0.12, 0.6)], pen.fg);
    pen.line(&[(0.12, 0.4), (0.7, 0.4)], pen.fg);
    pen.line(&[(0.7, 0.28), (0.7, 0.52)], pen.fg);
    pen.line(&[(0.7, 0.28), (0.6, 0.72)], pen.accent);
    pen.line(&[(0.7, 0.52), (0.6, 0.72)], pen.accent);
    pen.dot((0.6, 0.74), 0.13, pen.accent);
}

/// A body on no support, pulled one way and held back by its inertia.
fn free_part(pen: &Pen) {
    pen.closed(
        &[(0.34, 0.34), (0.66, 0.34), (0.66, 0.66), (0.34, 0.66)],
        pen.fg,
    );
    pen.arrow((0.66, 0.5), (0.95, 0.5), pen.fg);
    for y in [0.4, 0.5, 0.6] {
        pen.arrow((0.3, y), (0.08, y), pen.accent);
    }
}

/// The outline of a block seen from the side.
fn block(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.28), (0.88, 0.28), (0.88, 0.76), (0.12, 0.76)],
        pen.fg,
    );
}

/// A block of layers, every other one with fibres seen from their ends.
fn plies_in_body(pen: &Pen) {
    block(pen);
    for y in [0.44, 0.6] {
        pen.line(&[(0.12, y), (0.88, y)], pen.accent);
    }
    for x in [0.26, 0.42, 0.58, 0.74] {
        pen.dot((x, 0.52), 0.035, pen.accent);
    }
}

/// Two bars in a block, their ends bent up.
fn bars_inside(pen: &Pen) {
    block(pen);
    pen.line(
        &[(0.2, 0.4), (0.2, 0.66), (0.8, 0.66), (0.8, 0.4)],
        pen.accent,
    );
    pen.line(&[(0.2, 0.4), (0.8, 0.4)], pen.accent);
}

/// A thin layer over the top of a block.
fn face_coat(pen: &Pen) {
    block(pen);
    for y in [0.16, 0.21] {
        pen.line(&[(0.12, y), (0.88, y)], pen.accent);
    }
}

/// Slanting faces under arrows that all go down.
fn pressure_along(pen: &Pen) {
    pen.line(&[(0.08, 0.82), (0.5, 0.56), (0.92, 0.82)], pen.fg);
    for (x, y) in [(0.24, 0.68), (0.5, 0.52), (0.76, 0.68)] {
        pen.arrow((x, y - 0.4), (x, y), pen.accent);
    }
}

/// A box whose walls are all pushed from within.
fn closed_room(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.12), (0.88, 0.12), (0.88, 0.88), (0.12, 0.88)],
        pen.fg,
    );
    for (x, y) in [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)] {
        let at = |far: f32| (0.5 + far * x, 0.5 + far * y);
        pen.arrow(at(0.08), at(0.33), pen.accent);
    }
}

/// Two faces that forces pull towards each other.
fn force_pair(pen: &Pen) {
    pen.line(&[(0.12, 0.2), (0.12, 0.8)], pen.fg);
    pen.line(&[(0.88, 0.2), (0.88, 0.8)], pen.fg);
    pen.arrow((0.14, 0.5), (0.42, 0.5), pen.accent);
    pen.arrow((0.86, 0.5), (0.58, 0.5), pen.accent);
}

/// A push on a face, struck out.
fn switch(pen: &Pen) {
    pen.line(&[(0.12, 0.8), (0.88, 0.8)], pen.fg);
    pen.arrow((0.5, 0.16), (0.5, 0.74), pen.fg);
    pen.line(&[(0.18, 0.7), (0.82, 0.22)], pen.accent);
}
