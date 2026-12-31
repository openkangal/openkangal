// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `generative_texture`
//! (`kangal_commands::modules::generative_texture`): simple original drawings of
//! a periodic fill, a strut lattice, a wall, a field boolean, an
//! expression graph, meshing and conversion to a solid, a knurled
//! surface, an embossed picture and Voronoi cells.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    // The Start menu row of the tab (kangal_core::start_rows).
    r.workbench_icon("tab_gen_texture", gt_tpms_fill);
    r.icon("gt_tpms_fill", gt_tpms_fill);
    r.icon("gt_lattice_fill", gt_lattice_fill);
    r.icon("gt_shell_field", gt_shell_field);
    r.icon("gt_field_boolean", gt_field_boolean);
    r.icon("gt_graph", gt_graph);
    r.icon("gt_convert_mesh", gt_convert_mesh);
    r.icon("gt_bake", gt_bake);
    r.tree_icon("gt_implicit", gt_implicit);
    r.icon("gt_convert_solid", gt_convert_solid);
    r.icon("gt_surface_texture", gt_surface_texture);
    r.icon("gt_image_texture", gt_image_texture);
    r.icon("gt_voronoi_fill", gt_voronoi_fill);
    r.icon("gt_infill", gt_infill);
    r.icon("gt_voxel_grid", gt_voxel_grid);
}

/// A slab whose top face carries a crossed knurl.
fn gt_surface_texture(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.45), (0.9, 0.45), (0.9, 0.85), (0.1, 0.85)], fg);
    for i in 0..4 {
        let x = 0.1 + 0.2 * i as f32;
        pen.line(&[(x, 0.45), (x + 0.2, 0.15)], accent);
        pen.line(&[(x + 0.2, 0.45), (x, 0.15)], accent);
    }
    pen.line(&[(0.1, 0.15), (0.9, 0.15)], accent);
}

/// A picture (a sun over hills) standing out of a slab.
fn gt_image_texture(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.6), (0.9, 0.6), (0.9, 0.9), (0.1, 0.9)], fg);
    pen.line(
        &[
            (0.1, 0.6),
            (0.35, 0.3),
            (0.55, 0.5),
            (0.7, 0.38),
            (0.9, 0.6),
        ],
        accent,
    );
    pen.dot((0.72, 0.2), 0.08, accent);
}

/// A round outline with the squares it passes through.
fn gt_voxel_grid(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    for i in 0..5 {
        let at = 0.1 + 0.2 * i as f32;
        pen.line(&[(at, 0.1), (at, 0.9)], fg);
        pen.line(&[(0.1, at), (0.9, at)], fg);
    }
    pen.circle((0.5, 0.5), 0.3, accent);
}

/// A square holding a six-sided cell and the walls that leave it.
fn gt_infill(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)], fg);
    let ring = [
        (0.5, 0.28),
        (0.69, 0.39),
        (0.69, 0.61),
        (0.5, 0.72),
        (0.31, 0.61),
        (0.31, 0.39),
    ];
    let ends = [
        (0.5, 0.1),
        (0.9, 0.27),
        (0.9, 0.73),
        (0.5, 0.9),
        (0.1, 0.73),
        (0.1, 0.27),
    ];
    pen.closed(&ring, accent);
    for (from, to) in ring.into_iter().zip(ends) {
        pen.line(&[from, to], accent);
    }
}

/// A square holding irregular cells.
fn gt_voronoi_fill(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)], fg);
    pen.line(&[(0.1, 0.42), (0.38, 0.5), (0.55, 0.1)], accent);
    pen.line(&[(0.38, 0.5), (0.45, 0.9)], accent);
    pen.line(&[(0.55, 0.1), (0.62, 0.45), (0.9, 0.38)], accent);
    pen.line(&[(0.62, 0.45), (0.45, 0.9)], accent);
    pen.line(&[(0.62, 0.45), (0.9, 0.72)], accent);
}

/// A square outline filled with two crossing waves.
fn gt_tpms_fill(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)], fg);
    for y in [0.3, 0.6] {
        pen.line(
            &[
                (0.1, y),
                (0.3, y - 0.12),
                (0.5, y),
                (0.7, y + 0.12),
                (0.9, y),
            ],
            accent,
        );
    }
    for x in [0.38, 0.68] {
        pen.line(
            &[(x, 0.1), (x + 0.1, 0.3), (x, 0.5), (x - 0.1, 0.7), (x, 0.9)],
            accent,
        );
    }
}

/// A square outline holding a strut lattice: crossed diagonals with round
/// nodes.
fn gt_lattice_fill(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)], fg);
    pen.line(&[(0.1, 0.1), (0.9, 0.9)], accent);
    pen.line(&[(0.1, 0.9), (0.9, 0.1)], accent);
    pen.line(
        &[(0.5, 0.1), (0.9, 0.5), (0.5, 0.9), (0.1, 0.5), (0.5, 0.1)],
        accent,
    );
    for p in [(0.5, 0.5), (0.3, 0.3), (0.7, 0.3), (0.3, 0.7), (0.7, 0.7)] {
        pen.dot(p, 0.06, accent);
    }
}

/// A rounded body and, inside it, a wall following its outline.
fn gt_shell_field(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.5, 0.5), 0.4, fg);
    pen.circle((0.5, 0.5), 0.28, accent);
}

/// Two overlapping blobs, the overlap smoothed.
fn gt_field_boolean(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.36, 0.55), 0.26, fg);
    pen.circle((0.64, 0.45), 0.26, accent);
}

/// Three nodes wired into one.
fn gt_graph(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.22, 0.25), (0.78, 0.5)], fg);
    pen.line(&[(0.22, 0.75), (0.78, 0.5)], fg);
    pen.dot((0.22, 0.25), 0.09, fg);
    pen.dot((0.22, 0.75), 0.09, fg);
    pen.dot((0.78, 0.5), 0.11, accent);
}

/// A curve beside the triangles that stand for it.
fn gt_convert_mesh(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.arc((0.5, 0.9), 0.45, 0.6, 2.54, fg);
    pen.line(
        &[
            (0.1, 0.85),
            (0.3, 0.45),
            (0.5, 0.35),
            (0.7, 0.45),
            (0.9, 0.85),
        ],
        accent,
    );
    pen.line(&[(0.3, 0.45), (0.5, 0.85), (0.7, 0.45)], accent);
    pen.line(&[(0.1, 0.85), (0.9, 0.85)], accent);
}

/// A triangle net with a solid block beneath: the mesh kept as it is.
fn gt_bake(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &[(0.1, 0.5), (0.3, 0.15), (0.5, 0.5), (0.7, 0.15), (0.9, 0.5)],
        accent,
    );
    pen.line(&[(0.1, 0.5), (0.9, 0.5)], accent);
    pen.line(&[(0.3, 0.15), (0.7, 0.15)], accent);
    pen.fill(&[(0.15, 0.62), (0.85, 0.62), (0.85, 0.9), (0.15, 0.9)], fg);
}

/// A small cube showing a wave through it.
fn gt_implicit(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.15, 0.25), (0.75, 0.25), (0.75, 0.85), (0.15, 0.85)],
        fg,
    );
    pen.line(&[(0.15, 0.25), (0.3, 0.1), (0.9, 0.1), (0.75, 0.25)], fg);
    pen.line(&[(0.9, 0.1), (0.9, 0.7), (0.75, 0.85)], fg);
    pen.line(
        &[
            (0.15, 0.55),
            (0.3, 0.42),
            (0.45, 0.55),
            (0.6, 0.68),
            (0.75, 0.55),
        ],
        accent,
    );
}

/// A wave-filled box turned into a solid block: the wave on the left, the
/// block's faces on the right, an arrow between.
fn gt_convert_solid(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.06, 0.3), (0.42, 0.3), (0.42, 0.8), (0.06, 0.8)], fg);
    pen.line(
        &[
            (0.06, 0.55),
            (0.15, 0.45),
            (0.24, 0.55),
            (0.33, 0.65),
            (0.42, 0.55),
        ],
        accent,
    );
    pen.line(&[(0.46, 0.55), (0.58, 0.55)], fg);
    pen.line(&[(0.54, 0.5), (0.58, 0.55), (0.54, 0.6)], fg);
    pen.fill(
        &[(0.62, 0.4), (0.86, 0.4), (0.86, 0.8), (0.62, 0.8)],
        accent,
    );
    pen.line(&[(0.62, 0.4), (0.7, 0.3), (0.94, 0.3), (0.86, 0.4)], fg);
    pen.line(&[(0.94, 0.3), (0.94, 0.7), (0.86, 0.8)], fg);
}
