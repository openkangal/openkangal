// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `materials` (`kangal_commands::modules::materials`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("apply_material", apply_material);
    r.icon("material_new", material_new);
    r.icon("materials", materials);
    r.icon("material_from_test", material_from_test);
}

/// A curve through measured points.
fn material_from_test(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.08), (0.1, 0.9), (0.94, 0.9)], fg);
    pen.line(
        &[
            (0.1, 0.9),
            (0.26, 0.5),
            (0.42, 0.34),
            (0.64, 0.24),
            (0.9, 0.18),
        ],
        fg,
    );
    for at in [(0.2, 0.68), (0.32, 0.38), (0.52, 0.32), (0.76, 0.18)] {
        pen.dot(at, 0.07, accent);
    }
}

/// Three spheres of material on a shelf: the libraries.
fn materials(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dot((0.24, 0.56), 0.15, accent.gamma_multiply(0.85));
    pen.dot((0.76, 0.56), 0.15, accent.gamma_multiply(0.45));
    pen.circle((0.5, 0.3), 0.15, fg);
    pen.line(&[(0.06, 0.76), (0.94, 0.76)], fg);
    pen.line(&[(0.16, 0.76), (0.16, 0.92)], fg);
    pen.line(&[(0.84, 0.76), (0.84, 0.92)], fg);
}

/// A sphere of material dropped onto a block.
fn apply_material(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.62), (0.7, 0.62), (0.7, 0.92), (0.1, 0.92)], fg);
    pen.dot((0.66, 0.32), 0.2, accent.gamma_multiply(0.85));
    pen.dot((0.6, 0.26), 0.06, Color32::WHITE.gamma_multiply(0.8));
    pen.arrow((0.4, 0.2), (0.4, 0.56), fg);
}

/// A sphere of material with a plus: a new entry of the library.
fn material_new(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dot((0.42, 0.56), 0.3, accent.gamma_multiply(0.85));
    pen.dot((0.34, 0.46), 0.08, Color32::WHITE.gamma_multiply(0.8));
    pen.line(&[(0.66, 0.2), (0.94, 0.2)], fg);
    pen.line(&[(0.8, 0.06), (0.8, 0.34)], fg);
}
