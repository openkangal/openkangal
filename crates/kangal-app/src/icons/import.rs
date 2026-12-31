// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of core module `import` (`kangal_commands::modules::import`): File >
//! Import, the Import Mesh dialog (also the tree icon of Mesh.n) and the tree
//! icon of an imported dead solid, and Replace from File on its tree menu.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("import", import);
    r.icon("mesh_import", mesh_import);
    r.icon("replace_solid", replace_solid);
    r.icon("open_parts", open_parts);
    r.tree_icon("datum_solid", datum_solid);
    r.tree_icon("datum_shape", datum_shape);
}

fn import(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A file sheet with an arrow coming into it.
    pen.closed(
        &[
            (0.34, 0.1),
            (0.7, 0.1),
            (0.86, 0.26),
            (0.86, 0.9),
            (0.34, 0.9),
        ],
        fg,
    );
    pen.line(&[(0.7, 0.1), (0.7, 0.26), (0.86, 0.26)], fg);
    pen.arrow((0.08, 0.58), (0.62, 0.58), accent);
}

fn mesh_import(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A square split into triangles.
    pen.closed(
        &[(0.14, 0.14), (0.86, 0.14), (0.86, 0.86), (0.14, 0.86)],
        fg,
    );
    pen.line(&[(0.14, 0.86), (0.5, 0.14), (0.86, 0.86)], accent);
    pen.line(&[(0.14, 0.5), (0.32, 0.5)], accent);
    pen.line(&[(0.68, 0.5), (0.86, 0.5)], accent);
    pen.line(&[(0.32, 0.5), (0.68, 0.5)], accent);
}

fn open_parts(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Rows of a tree, some with a tick.
    pen.line(&[(0.12, 0.1), (0.12, 0.8), (0.3, 0.8)], fg);
    pen.line(&[(0.12, 0.5), (0.3, 0.5)], fg);
    for y in [0.2, 0.5, 0.8] {
        pen.line(&[(0.38, y), (0.66, y)], fg);
    }
    for y in [0.2, 0.8] {
        pen.line(&[(0.74, y), (0.81, y + 0.08), (0.94, y - 0.12)], accent);
    }
}

fn replace_solid(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The imported box, and a file sheet swapping into it (two arrows).
    pen.closed(&[(0.42, 0.42), (0.9, 0.42), (0.9, 0.9), (0.42, 0.9)], fg);
    pen.line(&[(0.42, 0.42), (0.56, 0.28), (0.98, 0.28), (0.9, 0.42)], fg);
    pen.closed(&[(0.04, 0.06), (0.3, 0.06), (0.3, 0.4), (0.04, 0.4)], fg);
    pen.arrow((0.3, 0.16), (0.6, 0.16), accent);
    pen.arrow((0.3, 0.66), (0.04, 0.66), accent);
}

fn datum_shape(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A skin with an open side, and a small arrow into it.
    pen.closed(&[(0.3, 0.42), (0.52, 0.18), (0.96, 0.3), (0.74, 0.54)], fg);
    pen.line(&[(0.3, 0.42), (0.3, 0.8), (0.74, 0.92), (0.74, 0.54)], fg);
    pen.arrow((0.02, 0.6), (0.24, 0.6), accent);
}

fn datum_solid(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A box seen from a corner, with a small arrow into it.
    pen.closed(&[(0.3, 0.3), (0.86, 0.3), (0.86, 0.86), (0.3, 0.86)], fg);
    pen.line(&[(0.3, 0.3), (0.46, 0.14), (0.98, 0.14), (0.86, 0.3)], fg);
    pen.line(&[(0.98, 0.14), (0.98, 0.7), (0.86, 0.86)], fg);
    pen.arrow((0.02, 0.6), (0.26, 0.6), accent);
}
