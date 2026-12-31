// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `gsd_shape_ops`
//! (`kangal_commands::modules::gsd_shape_ops`): the input surface in the
//! foreground colour, what the command makes in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("gsd_offset", gsd_offset);
    r.icon("gsd_variable_offset", gsd_variable_offset);
    r.icon("gsd_rough_offset", gsd_rough_offset);
    r.icon("gsd_extrapolate", gsd_extrapolate);
    r.icon("gsd_blend", gsd_blend);
    r.icon("gsd_draft_analysis", gsd_draft_analysis);
    r.icon("gsd_curvature_analysis", gsd_curvature_analysis);
    r.icon("gsd_connect_checker", gsd_connect_checker);
    r.icon("gsd_distance_analysis", gsd_distance_analysis);
    r.icon("gsd_light_lines", gsd_light_lines);
    r.icon("gsd_section_combs", gsd_section_combs);
    r.icon("gsd_skin_checklist", gsd_skin_checklist);
    r.icon("gsd_height_lines", gsd_height_lines);
}

/// Points of an arch from `(x0, y)` to `(x1, y)` rising by `h`, shifted
/// by `dy`.
fn arch(x0: f32, x1: f32, y: f32, h: f32) -> Vec<Pt> {
    (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            (x0 + (x1 - x0) * t, y - h * (t * std::f32::consts::PI).sin())
        })
        .collect()
}

/// Offset: a curved surface and its copy a step above, an arrow between.
fn gsd_offset(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&arch(0.12, 0.88, 0.86, 0.22), fg);
    pen.line(&arch(0.12, 0.88, 0.52, 0.22), accent);
    pen.arrow((0.5, 0.62), (0.5, 0.34), accent.gamma_multiply(0.8));
}

/// Variable Offset: the copy closer at one end than at the other.
fn gsd_variable_offset(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&arch(0.12, 0.88, 0.86, 0.22), fg);
    let copy: Vec<Pt> = arch(0.12, 0.88, 0.86, 0.22)
        .into_iter()
        .map(|(x, y)| (x, y - 0.1 - 0.36 * (x - 0.12) / 0.76))
        .collect();
    pen.line(&copy, accent);
    pen.arrow((0.2, 0.8), (0.2, 0.68), accent.gamma_multiply(0.8));
    pen.arrow((0.8, 0.66), (0.8, 0.3), accent.gamma_multiply(0.8));
}

/// Rough Offset: a stepped copy (a polyline) above the smooth surface.
fn gsd_rough_offset(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&arch(0.12, 0.88, 0.86, 0.22), fg);
    let rough: Vec<Pt> = arch(0.12, 0.88, 0.52, 0.22)
        .into_iter()
        .step_by(4)
        .collect();
    pen.line(&rough, accent);
    for p in &rough {
        pen.dot(*p, 0.035, accent);
    }
}

/// Extrapolate: a surface and its extension past the boundary, dashed.
fn gsd_extrapolate(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let face = [(0.1, 0.78), (0.5, 0.78), (0.6, 0.4), (0.2, 0.4)];
    pen.fill(&face, fg.gamma_multiply(0.25));
    pen.line(&[face[0], face[1], face[2], face[3], face[0]], fg);
    pen.line(&[(0.6, 0.4), (0.68, 0.1)], accent);
    pen.dashed(&[(0.2, 0.4), (0.28, 0.1), (0.68, 0.1)], accent);
    pen.line(&[face[2], face[3]], accent);
}

/// Blend: two surfaces at different heights joined by an S-shaped strip.
fn gsd_blend(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.06, 0.78), (0.32, 0.78)], fg);
    pen.line(&[(0.68, 0.3), (0.94, 0.3)], fg);
    let s: Vec<Pt> = (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            let e = t * t * (3.0 - 2.0 * t);
            (0.32 + 0.36 * t, 0.78 - 0.48 * e)
        })
        .collect();
    pen.line(&s, accent);
    pen.dot((0.32, 0.78), 0.04, accent);
    pen.dot((0.68, 0.3), 0.04, accent);
}

/// Draft Analysis: a tapered wall in three colour bands under the pulling
/// arrow.
fn gsd_draft_analysis(pen: &Pen) {
    let fg = pen.fg;
    let bands = [
        (
            [(0.18, 0.86), (0.4, 0.86), (0.44, 0.62), (0.24, 0.62)],
            Color32::from_rgb(40, 170, 60),
        ),
        (
            [(0.24, 0.62), (0.44, 0.62), (0.48, 0.4), (0.3, 0.4)],
            Color32::from_rgb(220, 50, 40),
        ),
        (
            [(0.3, 0.4), (0.48, 0.4), (0.5, 0.2), (0.34, 0.2)],
            Color32::from_rgb(40, 90, 220),
        ),
    ];
    for (quad, colour) in bands {
        pen.fill(&quad, colour);
    }
    pen.line(
        &[
            (0.18, 0.86),
            (0.34, 0.2),
            (0.5, 0.2),
            (0.4, 0.86),
            (0.18, 0.86),
        ],
        fg,
    );
    pen.arrow((0.76, 0.86), (0.76, 0.18), pen.accent);
}

/// Curvature Analysis: a curve with its comb, the envelope in the accent
/// colour.
fn gsd_curvature_analysis(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let curve: Vec<Pt> = (0..=16)
        .map(|k| {
            let t = k as f32 / 16.0;
            (
                0.1 + 0.8 * t,
                0.82 - 0.36 * (t * std::f32::consts::PI).sin(),
            )
        })
        .collect();
    let tip = |&(x, y): &Pt| {
        let t = (x - 0.1) / 0.8;
        let len = 0.08 + 0.14 * (t * std::f32::consts::PI).sin();
        (x, y - len)
    };
    for p in curve.iter().step_by(2) {
        pen.line(&[*p, tip(p)], fg.gamma_multiply(0.7));
    }
    pen.line(&curve, fg);
    let envelope: Vec<Pt> = curve.iter().map(tip).collect();
    pen.line(&envelope, accent);
}

/// Connect Checker: two surfaces meeting at a gap, the gap marked.
fn gsd_connect_checker(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.fill(
        &[(0.08, 0.78), (0.46, 0.7), (0.46, 0.3), (0.08, 0.38)],
        fg.gamma_multiply(0.25),
    );
    pen.fill(
        &[(0.54, 0.7), (0.92, 0.62), (0.92, 0.22), (0.54, 0.3)],
        fg.gamma_multiply(0.25),
    );
    pen.line(&[(0.46, 0.7), (0.46, 0.3)], fg);
    pen.line(&[(0.54, 0.7), (0.54, 0.3)], fg);
    for y in [0.38, 0.5, 0.62] {
        pen.line(&[(0.46, y), (0.54, y)], accent);
    }
}

/// Distance Analysis: two skins and the ways between them.
fn gsd_distance_analysis(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let (low, high) = (arch(0.1, 0.9, 0.86, 0.12), arch(0.1, 0.9, 0.52, 0.32));
    pen.line(&low, fg);
    pen.line(&high, fg);
    for k in [2, 5, 8, 11, 14] {
        pen.line(&[low[k], high[k]], accent);
    }
}

/// Light Lines: a skin with stripes of light over it.
fn gsd_light_lines(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let (low, high) = (arch(0.08, 0.8, 0.9, 0.2), arch(0.2, 0.92, 0.42, 0.2));
    pen.line(&low, fg);
    pen.line(&high, fg);
    pen.line(&[low[0], high[0]], fg);
    pen.line(&[low[16], high[16]], fg);
    for k in [3, 6, 9, 12] {
        pen.line(&[low[k], high[k + 1]], accent);
    }
}

/// Section Combs: a cut with its teeth.
fn gsd_section_combs(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let cut = arch(0.1, 0.9, 0.84, 0.3);
    let tips: Vec<Pt> = arch(0.04, 0.96, 0.78, 0.6);
    pen.line(&cut, fg);
    for k in (0..=16).step_by(2) {
        pen.line(&[cut[k], tips[k]], accent.gamma_multiply(0.8));
    }
    pen.line(&tips, accent);
}

/// Height Lines: a hill, and its lines below each other.
fn gsd_height_lines(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&arch(0.08, 0.92, 0.9, 0.78), fg);
    for (half, y) in [(0.39, 0.74), (0.31, 0.52), (0.2, 0.3)] {
        pen.line(&[(0.5 - half, y), (0.5 + half, y)], accent);
    }
}

/// Skin Checklist: a list with marks beside a piece of a skin.
fn gsd_skin_checklist(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    for y in [0.24, 0.5, 0.76] {
        pen.line(&[(0.44, y), (0.92, y)], fg);
        pen.line(&[(0.1, y), (0.18, y + 0.09), (0.32, y - 0.11)], accent);
    }
}
