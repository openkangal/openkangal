// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `gsd_surfaces`
//! (`kangal_commands::modules::gsd_surfaces`): sheets drawn by their edges, the
//! curves they are made from in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("gsd_sweep", gsd_sweep);
    r.icon("gsd_fill", gsd_fill);
    r.icon("gsd_form_finding", gsd_form_finding);
    r.icon("gsd_shape_fillet", gsd_shape_fillet);
    r.icon("gsd_edge_fillet", gsd_edge_fillet);
    r.icon("gsd_develop", gsd_develop);
    r.icon("gsd_curve_smooth", gsd_curve_smooth);
    r.icon("gsd_multi_sections", gsd_multi_sections);
}

/// Points of a gentle S curve from `(x0, y0)` to `(x1, y1)`.
fn bend(x0: f32, y0: f32, x1: f32, y1: f32, depth: f32) -> Vec<Pt> {
    (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            (
                x0 + (x1 - x0) * t,
                y0 + (y1 - y0) * t - depth * (t * std::f32::consts::PI).sin(),
            )
        })
        .collect()
}

/// Sweep: a band along a curved guide, the profile at its start in the
/// accent colour.
fn gsd_sweep(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&bend(0.2, 0.62, 0.86, 0.32, 0.16), fg);
    pen.line(&bend(0.14, 0.86, 0.8, 0.56, 0.16), fg);
    pen.line(&[(0.86, 0.32), (0.8, 0.56)], fg);
    pen.line(&[(0.2, 0.62), (0.14, 0.86)], accent);
    pen.dashed(
        &bend(0.17, 0.74, 0.83, 0.44, 0.16),
        accent.gamma_multiply(0.7),
    );
}

/// Fill: four curved sides closing a loop, the surface inside shaded,
/// the boundary in the accent colour.
fn gsd_fill(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let mut lp = bend(0.16, 0.3, 0.84, 0.24, 0.06);
    lp.extend(bend(0.84, 0.24, 0.8, 0.8, -0.06).into_iter().skip(1));
    lp.extend(bend(0.8, 0.8, 0.2, 0.84, -0.06).into_iter().skip(1));
    lp.extend(bend(0.2, 0.84, 0.16, 0.3, 0.06).into_iter().skip(1));
    pen.fill(&lp, fg.gamma_multiply(0.25));
    pen.line(&lp, accent);
}

/// Form Finding: a film drawn in between two rings, the rings in the accent
/// colour.
fn gsd_form_finding(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let half = |side: f32| -> Vec<Pt> {
        (0..=16)
            .map(|k| {
                let y = k as f32 / 16.0;
                let neck = 0.2 * (y * std::f32::consts::PI).sin();
                (0.5 + side * (0.36 - neck), 0.2 + 0.6 * y)
            })
            .collect()
    };
    let mut skin = half(-1.0);
    skin.extend(half(1.0).into_iter().rev());
    pen.fill(&skin, fg.gamma_multiply(0.25));
    pen.line(&half(-1.0), fg);
    pen.line(&half(1.0), fg);
    ellipse(pen, (0.5, 0.2), (0.36, 0.09), 0.0, 360.0, accent);
    ellipse(pen, (0.5, 0.8), (0.36, 0.09), 0.0, 360.0, accent);
}

/// Multi-sections Surface: three section outlines in the accent colour
/// joined by two sides.
fn gsd_multi_sections(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    ellipse(pen, (0.22, 0.5), (0.08, 0.3), 0.0, 360.0, accent);
    ellipse(pen, (0.5, 0.46), (0.06, 0.2), 0.0, 360.0, accent);
    ellipse(pen, (0.78, 0.5), (0.08, 0.28), 0.0, 360.0, accent);
    pen.line(&bend(0.22, 0.2, 0.78, 0.22, -0.06), fg);
    pen.line(&bend(0.22, 0.8, 0.78, 0.78, 0.1), fg);
}

/// Shape Fillet: a floor and a wall seen from the side, the round between
/// them.
fn gsd_shape_fillet(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.82), (0.44, 0.82)], fg);
    pen.line(&[(0.82, 0.44), (0.82, 0.08)], fg);
    pen.dashed(
        &[(0.44, 0.82), (0.82, 0.82), (0.82, 0.44)],
        fg.gamma_multiply(0.6),
    );
    let round: Vec<Pt> = (0..=12)
        .map(|k| {
            let a = k as f32 / 12.0 * std::f32::consts::FRAC_PI_2;
            (0.44 + 0.38 * a.sin(), 0.44 + 0.38 * a.cos())
        })
        .collect();
    pen.line(&round, accent);
}

/// Surface Edge Fillet: two faces of one bent sheet, the round along the edge
/// between them.
fn gsd_edge_fillet(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.62), (0.3, 0.9), (0.62, 0.7)], fg);
    pen.line(&[(0.08, 0.62), (0.36, 0.44)], fg);
    pen.line(&[(0.36, 0.1), (0.68, 0.1), (0.82, 0.36)], fg);
    pen.line(&bend(0.36, 0.44, 0.36, 0.1, 0.0), fg);
    pen.line(&bend(0.62, 0.7, 0.82, 0.36, -0.1), accent);
    pen.line(&bend(0.36, 0.44, 0.44, 0.3, -0.04), accent);
}

/// Curve Smooth: a bent line and the curve that rounds its corner.
fn gsd_curve_smooth(pen: &Pen) {
    let ends: [Pt; 3] = [(0.1, 0.84), (0.5, 0.16), (0.9, 0.84)];
    pen.line(&ends, pen.fg.gamma_multiply(0.6));
    let curve: Vec<Pt> = (0..=20)
        .map(|k| {
            let t = k as f32 / 20.0;
            let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            (
                a * ends[0].0 + b * ends[1].0 + c * ends[2].0,
                a * ends[0].1 + b * ends[1].1 + c * ends[2].1,
            )
        })
        .collect();
    pen.line(&curve, pen.accent);
}

/// Develop: a tube, a wave on it and the same wave on the flat sheet that
/// comes off it.
fn gsd_develop(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.14), (0.1, 0.86)], fg);
    pen.line(&[(0.42, 0.14), (0.42, 0.86)], fg);
    for y in [0.14, 0.86] {
        let rim: Vec<Pt> = (0..=16)
            .map(|k| {
                let a = k as f32 / 16.0 * std::f32::consts::TAU;
                (0.26 + 0.16 * a.cos(), y + 0.05 * a.sin())
            })
            .collect();
        pen.line(&rim, fg);
    }
    pen.line(
        &[(0.42, 0.14), (0.92, 0.14), (0.92, 0.86), (0.42, 0.86)],
        fg.gamma_multiply(0.6),
    );
    let wave: Vec<Pt> = (0..=20)
        .map(|k| {
            let t = k as f32 / 20.0;
            (
                0.1 + 0.82 * t,
                0.5 - 0.14 * (t * std::f32::consts::TAU).sin(),
            )
        })
        .collect();
    pen.line(&wave, accent);
}
