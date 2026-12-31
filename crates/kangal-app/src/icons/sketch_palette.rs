// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `sketch_palette` (`kangal_commands::modules::sketch_palette`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("element_toggle", element_toggle);
    r.icon("snap_to_point", snap_to_point);
    r.icon("grid_display", grid_display);
    r.icon("grid_options", grid_options);
    r.icon("geometrical_constraints", geometrical_constraints);
    r.icon("dimensional_constraints", dimensional_constraints);
    r.icon("show_geometrical", show_geometrical);
    r.icon("show_dimensional", show_dimensional);
    r.icon("cut_part_by_sketch", cut_part_by_sketch);
    r.icon("pale_part_in_sketch", pale_part);
    r.icon("hide_part_in_sketch", hide_part);
}

/// An eye above what it shows.
fn eye(pen: &Pen) {
    let lid = [(0.2, 0.28), (0.36, 0.15), (0.64, 0.15), (0.8, 0.28)];
    pen.line(&lid, pen.fg);
    pen.line(
        &[(0.2, 0.28), (0.36, 0.41), (0.64, 0.41), (0.8, 0.28)],
        pen.fg,
    );
    pen.dot((0.5, 0.28), 0.08, pen.fg);
}

fn show_geometrical(pen: &Pen) {
    eye(pen);
    // Two parallel strokes: a constraint's symbol.
    pen.line(&[(0.3, 0.9), (0.46, 0.56)], pen.accent);
    pen.line(&[(0.54, 0.9), (0.7, 0.56)], pen.accent);
}

fn show_dimensional(pen: &Pen) {
    eye(pen);
    let accent = pen.accent;
    pen.line(&[(0.16, 0.56), (0.16, 0.92)], pen.fg);
    pen.line(&[(0.84, 0.56), (0.84, 0.92)], pen.fg);
    pen.line(&[(0.16, 0.74), (0.84, 0.74)], accent);
    pen.line(&[(0.28, 0.65), (0.16, 0.74), (0.28, 0.83)], accent);
    pen.line(&[(0.72, 0.65), (0.84, 0.74), (0.72, 0.83)], accent);
}

/// A sketch line in front of a box whose edges are broken up.
fn pale_part(pen: &Pen) {
    let fg = pen.fg;
    let corners = [(0.3, 0.12), (0.88, 0.12), (0.88, 0.7), (0.3, 0.7)];
    for (k, a) in corners.iter().enumerate() {
        let b = corners[(k + 1) % 4];
        let at = |t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        pen.line(&[at(0.0), at(0.22)], fg);
        pen.line(&[at(0.4), at(0.6)], fg);
        pen.line(&[at(0.78), at(1.0)], fg);
    }
    pen.line(&[(0.12, 0.9), (0.6, 0.42)], pen.accent);
}

/// The sketch line alone, and the box crossed out.
fn hide_part(pen: &Pen) {
    let fg = pen.fg;
    pen.closed(&[(0.4, 0.12), (0.88, 0.12), (0.88, 0.6), (0.4, 0.6)], fg);
    pen.line(&[(0.32, 0.68), (0.96, 0.04)], fg);
    pen.line(&[(0.12, 0.9), (0.44, 0.9)], pen.accent);
}

fn cut_part_by_sketch(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The kept half of a box, its cut face hatched, and the plane's edge.
    let cut = [(0.12, 0.44), (0.56, 0.44), (0.56, 0.88), (0.12, 0.88)];
    pen.closed(&cut, accent);
    pen.line(&[(0.12, 0.66), (0.34, 0.44)], accent);
    pen.line(&[(0.12, 0.88), (0.56, 0.44)], accent);
    pen.line(&[(0.34, 0.88), (0.56, 0.66)], accent);
    pen.line(&[(0.12, 0.44), (0.4, 0.16), (0.84, 0.16), (0.56, 0.44)], fg);
    pen.line(&[(0.84, 0.16), (0.84, 0.6), (0.56, 0.88)], fg);
}

fn geometrical_constraints(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two lines meeting square, with a small square mark at the corner.
    pen.line(&[(0.16, 0.84), (0.84, 0.84)], fg);
    pen.line(&[(0.16, 0.84), (0.16, 0.16)], fg);
    pen.line(&[(0.16, 0.6), (0.4, 0.6), (0.4, 0.84)], accent);
    pen.dot((0.7, 0.3), 0.08, accent);
}

fn dimensional_constraints(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A dimension line with arrow ticks between two extension lines.
    pen.line(&[(0.16, 0.2), (0.16, 0.8)], fg);
    pen.line(&[(0.84, 0.2), (0.84, 0.8)], fg);
    pen.line(&[(0.16, 0.5), (0.84, 0.5)], accent);
    pen.line(&[(0.28, 0.4), (0.16, 0.5), (0.28, 0.6)], accent);
    pen.line(&[(0.72, 0.4), (0.84, 0.5), (0.72, 0.6)], accent);
}

fn element_toggle(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A solid half and a dashed half: the two element types in one.
    pen.line(&[(0.12, 0.8), (0.5, 0.5)], fg);
    pen.dot((0.12, 0.8), 0.07, accent);
    for k in 0..2 {
        let t0 = 0.5 + k as f32 * 0.22;
        let at = |t: f32| (0.12 + 0.76 * t, 0.8 - 0.6 * t);
        pen.line(&[at(t0 + 0.02), at(t0 + 0.14)], accent);
    }
}

fn snap_to_point(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A cursor cross drawn onto a grid intersection, held by a magnet ring.
    pen.line(&[(0.14, 0.5), (0.86, 0.5)], fg);
    pen.line(&[(0.5, 0.14), (0.5, 0.86)], fg);
    pen.circle((0.5, 0.5), 0.26, accent);
    pen.dot((0.5, 0.5), 0.07, accent);
}

fn grid_display(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A grid of lines.
    for k in 0..4 {
        let t = 0.14 + 0.24 * k as f32;
        pen.line(&[(t, 0.12), (t, 0.88)], if k == 1 { accent } else { fg });
        pen.line(&[(0.12, t), (0.88, t)], if k == 2 { accent } else { fg });
    }
}

fn grid_options(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A smaller grid with a gear-like slider beside it.
    for k in 0..3 {
        let t = 0.14 + 0.2 * k as f32;
        pen.line(&[(t, 0.14), (t, 0.7)], fg);
        pen.line(&[(0.14, t), (0.54, t)], fg);
    }
    pen.line(&[(0.14, 0.84), (0.86, 0.84)], accent);
    pen.dot((0.66, 0.84), 0.08, accent);
    pen.line(&[(0.74, 0.2), (0.74, 0.62)], accent);
    pen.dot((0.74, 0.4), 0.08, accent);
}
