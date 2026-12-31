// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `from_mesh`
//! (`kangal_commands::modules::from_mesh`): simple original drawings of a plane
//! through scattered points, a tilted patch of triangles turned onto its axes,
//! an outline beside a scattered one, a bent patch among points, a curve over
//! triangles, and a line pulled up to a bent one.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("gt_mesh_fit", gt_mesh_fit);
    r.icon("gt_mesh_align", gt_mesh_align);
    r.icon("gt_mesh_deviation", gt_mesh_deviation);
    r.icon("gt_mesh_patch", gt_mesh_patch);
    r.icon("gt_mesh_curve", gt_mesh_curve);
    r.icon("gt_mesh_pull", gt_mesh_pull);
}

/// Points above and below a plane.
fn gt_mesh_fit(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.08, 0.7), (0.4, 0.35), (0.92, 0.35), (0.6, 0.7)],
        accent,
    );
    for p in [
        (0.3, 0.45),
        (0.46, 0.6),
        (0.55, 0.38),
        (0.68, 0.52),
        (0.36, 0.72),
        (0.8, 0.28),
    ] {
        pen.dot(p, 0.045, fg);
    }
    pen.line(&[(0.5, 0.52), (0.5, 0.12)], accent);
    pen.line(&[(0.43, 0.22), (0.5, 0.12), (0.57, 0.22)], accent);
}

/// Two triangles standing askew over a pair of axes, and the way they turn.
fn gt_mesh_align(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.15, 0.1), (0.15, 0.88), (0.92, 0.88)], accent);
    let patch = [(0.36, 0.62), (0.78, 0.44), (0.88, 0.68), (0.46, 0.8)];
    pen.closed(&patch, fg);
    pen.line(&[patch[0], patch[2]], fg);
    pen.line(&[(0.72, 0.32), (0.56, 0.2), (0.36, 0.22)], accent);
    pen.line(&[(0.45, 0.12), (0.36, 0.22), (0.47, 0.3)], accent);
}

/// A true outline, the measured one beside it and the gap between them.
fn gt_mesh_deviation(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.72), (0.92, 0.72)], fg);
    let measured = [
        (0.08, 0.66),
        (0.25, 0.6),
        (0.42, 0.34),
        (0.58, 0.3),
        (0.75, 0.56),
        (0.92, 0.68),
    ];
    pen.line(&measured, accent);
    for p in &measured[1..5] {
        pen.line(&[*p, (p.0, 0.72)], accent);
    }
}

/// A bent patch with its middle lines, and the points it goes through.
fn gt_mesh_patch(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let near = [(0.08, 0.72), (0.3, 0.56), (0.52, 0.6), (0.7, 0.8)];
    let far = [(0.32, 0.34), (0.52, 0.18), (0.74, 0.22), (0.92, 0.42)];
    pen.line(&near, accent);
    pen.line(&far, accent);
    pen.line(&[near[0], far[0]], accent);
    pen.line(&[near[3], far[3]], accent);
    pen.line(
        &[(0.2, 0.53), (0.41, 0.37), (0.63, 0.41), (0.81, 0.61)],
        accent,
    );
    for p in [
        (0.3, 0.45),
        (0.46, 0.5),
        (0.52, 0.28),
        (0.66, 0.56),
        (0.74, 0.34),
    ] {
        pen.dot(p, 0.04, fg);
    }
}

/// A curve over a few triangles, with its places.
fn gt_mesh_curve(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.08, 0.8), (0.36, 0.2), (0.92, 0.2), (0.64, 0.8)], fg);
    pen.line(&[(0.36, 0.2), (0.36, 0.8)], fg);
    pen.line(&[(0.64, 0.2), (0.64, 0.8)], fg);
    let way = [
        (0.18, 0.68),
        (0.32, 0.5),
        (0.46, 0.46),
        (0.6, 0.54),
        (0.72, 0.5),
        (0.82, 0.32),
    ];
    pen.line(&way, accent);
    for p in [way[0], way[2], way[5]] {
        pen.dot(p, 0.05, accent);
    }
}

/// A straight outline and the bent one it is pulled to.
fn gt_mesh_pull(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.8), (0.92, 0.8)], fg);
    let bent = [
        (0.08, 0.62),
        (0.28, 0.4),
        (0.5, 0.3),
        (0.72, 0.4),
        (0.92, 0.62),
    ];
    pen.line(&bent, accent);
    for p in &bent[1..4] {
        pen.line(&[(p.0, 0.76), (p.0, p.1 + 0.1)], fg);
        pen.line(
            &[
                (p.0 - 0.05, p.1 + 0.18),
                (p.0, p.1 + 0.1),
                (p.0 + 0.05, p.1 + 0.18),
            ],
            fg,
        );
    }
}
