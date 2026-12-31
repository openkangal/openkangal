// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `generative_shape_design`
//! (`kangal_commands::modules::generative_shape_design`): surfaces drawn as thin
//! sheets, the profile curve in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("gsd_extrude", gsd_extrude);
    r.icon("gsd_revolve", gsd_revolve);
    r.icon("gsd_sphere", gsd_sphere);
    r.icon("gsd_cylinder", gsd_cylinder);
    r.icon("gsd_circle", gsd_circle);
    r.icon("gsd_polyline", gsd_polyline);
    r.icon("gsd_spline", gsd_spline);
    r.icon("gsd_helix", gsd_helix);
    r.icon("gsd_parallel", gsd_parallel);
    r.icon("gsd_intersection", gsd_intersection);
    r.icon("gsd_projection", gsd_projection);
    r.icon("gsd_boundary", gsd_boundary);
    r.icon("gsd_extract", gsd_extract);
    r.icon("gsd_join", gsd_join);
    r.icon("gsd_healing", gsd_healing);
    r.icon("gsd_disassemble", gsd_disassemble);
    r.icon("gsd_invert", gsd_invert);
    r.icon("gsd_translate", gsd_translate);
    r.icon("gsd_rotate", gsd_rotate);
    r.icon("gsd_symmetry", gsd_symmetry);
    r.icon("gsd_scaling", gsd_scaling);
    r.workbench_icon("wb_generative_shape_design", wb_generative_shape_design);
}

/// A thin sheet: a parallelogram at `(x, y)` (top left), `w` wide and
/// `h` high, slanted by `k`.
fn sheet(pen: &Pen, x: f32, y: f32, w: f32, h: f32, k: f32, line: Color32) {
    let q = [(x + k, y), (x + k + w, y), (x + w, y + h), (x, y + h)];
    pen.fill(&q, pen.fg.gamma_multiply(0.18));
    pen.closed(&q, line);
}

/// Two sheets meeting along a seam drawn in the accent colour.
fn gsd_join(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    sheet(pen, 0.04, 0.3, 0.44, 0.44, 0.16, fg);
    sheet(pen, 0.48, 0.3, 0.44, 0.44, 0.16, fg);
    pen.line(&[(0.64, 0.3), (0.48, 0.74)], accent);
    pen.dot((0.56, 0.52), 0.05, accent);
}

/// Two sheets with a gap between them closed by a bandage in the accent
/// colour.
fn gsd_healing(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    sheet(pen, 0.04, 0.3, 0.4, 0.44, 0.16, fg);
    sheet(pen, 0.52, 0.3, 0.4, 0.44, 0.16, fg);
    let band = [(0.5, 0.36), (0.7, 0.36), (0.58, 0.68), (0.38, 0.68)];
    pen.fill(&band, accent.gamma_multiply(0.5));
    pen.closed(&band, accent);
}

/// A sheet split into pieces drawn apart.
fn gsd_disassemble(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    sheet(pen, 0.04, 0.44, 0.38, 0.4, 0.14, fg);
    sheet(pen, 0.5, 0.14, 0.38, 0.4, 0.14, accent);
    pen.dashed(&[(0.44, 0.56), (0.56, 0.44)], fg.gamma_multiply(0.7));
}

/// A sheet with its normal arrow turned the other way.
fn gsd_invert(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    sheet(pen, 0.06, 0.48, 0.66, 0.3, 0.22, fg);
    pen.arrow((0.48, 0.62), (0.48, 0.12), fg.gamma_multiply(0.5));
    pen.arrow((0.56, 0.62), (0.56, 0.96), accent);
}

/// A sheet and its copy moved along an arrow.
fn gsd_translate(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    sheet(pen, 0.04, 0.56, 0.4, 0.3, 0.12, fg.gamma_multiply(0.6));
    sheet(pen, 0.46, 0.14, 0.4, 0.3, 0.12, accent);
    pen.arrow((0.3, 0.6), (0.62, 0.38), fg);
}

/// A sheet and its copy turned about an axis.
fn gsd_rotate(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.5, 0.04), (0.5, 0.96)], fg);
    sheet(pen, 0.08, 0.36, 0.36, 0.36, 0.0, fg.gamma_multiply(0.6));
    let turned = [(0.56, 0.24), (0.9, 0.36), (0.9, 0.72), (0.56, 0.6)];
    pen.fill(&turned, accent.gamma_multiply(0.25));
    pen.closed(&turned, accent);
    pen.arc((0.5, 0.86), 0.2, 3.6, 5.8, fg);
}

/// A sheet and its mirror image across a dashed plane.
fn gsd_symmetry(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dashed(&[(0.5, 0.04), (0.5, 0.96)], fg);
    let left = [(0.08, 0.3), (0.4, 0.2), (0.4, 0.74), (0.08, 0.64)];
    pen.fill(&left, fg.gamma_multiply(0.18));
    pen.closed(&left, fg);
    let right = left.map(|(x, y)| (1.0 - x, y));
    pen.fill(&right, accent.gamma_multiply(0.25));
    pen.closed(&right, accent);
}

/// A small sheet and its larger copy from a point.
fn gsd_scaling(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.dot((0.1, 0.9), 0.05, fg);
    sheet(pen, 0.16, 0.6, 0.24, 0.22, 0.08, fg);
    sheet(pen, 0.34, 0.1, 0.5, 0.46, 0.16, accent);
    pen.dashed(&[(0.1, 0.9), (0.9, 0.1)], fg.gamma_multiply(0.6));
}

/// A tilted circle in space around its centre point, the radius drawn.
fn gsd_circle(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    ellipse(pen, (0.5, 0.56), (0.38, 0.22), 0.0, 360.0, accent);
    pen.dot((0.5, 0.56), 0.05, fg);
    pen.line(
        &[(0.5, 0.56), ellipse_point((0.5, 0.56), (0.38, 0.22), 330.0)],
        fg,
    );
    // The support plane, faint behind.
    let plane = [(0.06, 0.62), (0.3, 0.3), (0.94, 0.3), (0.7, 0.62)];
    pen.closed(&plane, fg.gamma_multiply(0.5));
}

/// Straight runs through points with a rounded bend.
fn gsd_polyline(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.86), (0.1, 0.42)], accent);
    pen.arc(
        (0.26, 0.42),
        0.16,
        std::f32::consts::PI,
        std::f32::consts::FRAC_PI_2,
        accent,
    );
    pen.line(&[(0.26, 0.26), (0.7, 0.26)], accent);
    pen.line(&[(0.7, 0.26), (0.9, 0.7)], accent);
    for p in [(0.1, 0.86), (0.1, 0.26), (0.7, 0.26), (0.9, 0.7)] {
        pen.dot(p, 0.045, fg);
    }
}

/// Two surfaces crossing and the curve where they meet.
fn gsd_intersection(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let flat = [(0.04, 0.66), (0.3, 0.42), (0.96, 0.42), (0.7, 0.66)];
    pen.fill(&flat, fg.gamma_multiply(0.15));
    pen.closed(&flat, fg);
    let upright = [(0.42, 0.1), (0.42, 0.86), (0.62, 0.86), (0.62, 0.1)];
    pen.fill(&upright, fg.gamma_multiply(0.2));
    pen.closed(&upright, fg);
    pen.line(&[(0.36, 0.6), (0.68, 0.48)], accent);
}

/// A curve above a surface dropped onto it along arrows.
fn gsd_projection(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let support = [(0.04, 0.86), (0.28, 0.64), (0.96, 0.64), (0.72, 0.86)];
    pen.fill(&support, fg.gamma_multiply(0.15));
    pen.closed(&support, fg);
    pen.line(&[(0.2, 0.16), (0.45, 0.08), (0.8, 0.2)], fg);
    pen.dashed(&[(0.3, 0.12), (0.3, 0.68)], fg.gamma_multiply(0.7));
    pen.arrow((0.7, 0.18), (0.7, 0.7), fg);
    pen.line(&[(0.2, 0.76), (0.45, 0.7), (0.8, 0.78)], accent);
}

/// A surface with its rim drawn in the accent colour.
fn gsd_boundary(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let sheet = [
        (0.08, 0.7),
        (0.3, 0.86),
        (0.7, 0.8),
        (0.92, 0.5),
        (0.66, 0.2),
        (0.24, 0.26),
    ];
    pen.fill(&sheet, fg.gamma_multiply(0.2));
    pen.closed(&sheet, accent);
    pen.dashed(&[(0.3, 0.5), (0.7, 0.52)], fg.gamma_multiply(0.6));
}

/// A face lifted off a block, the copy in the accent colour.
fn gsd_extract(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    block(pen, (0.08, 0.52), 0.4, fg, true);
    let lifted = [(0.3, 0.26), (0.46, 0.1), (0.94, 0.1), (0.78, 0.26)];
    pen.fill(&lifted, accent.gamma_multiply(0.3));
    pen.closed(&lifted, accent);
    pen.arrow((0.42, 0.42), (0.52, 0.3), accent);
}

/// An open curved profile swept up into a strip of surface, with the
/// direction arrow.
fn gsd_extrude(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let base = [
        (0.06, 0.82),
        (0.22, 0.74),
        (0.38, 0.76),
        (0.52, 0.86),
        (0.68, 0.8),
    ];
    let lift = 0.42;
    let top = base.map(|(x, y)| (x, y - lift));
    let mut sheet: Vec<(f32, f32)> = base.to_vec();
    sheet.extend(top.iter().rev());
    pen.fill(&sheet, fg.gamma_multiply(0.2));
    pen.line(&top, fg);
    pen.line(&[base[0], top[0]], fg);
    pen.line(&[base[4], top[4]], fg);
    pen.line(&base, accent);
    pen.arrow((0.86, 0.8), (0.86, 0.16), accent);
}

/// An open profile beside a dash-dot axis turned into a band of surface
/// around it.
fn gsd_revolve(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    axis_line(pen, 0.5, 0.04, 0.96, fg);
    // The band: two rims and its silhouette.
    ellipse(pen, (0.5, 0.24), (0.22, 0.06), 0.0, 360.0, fg);
    // The near half of the lower rim drawn, the far half dashed.
    ellipse(pen, (0.5, 0.74), (0.36, 0.09), 180.0, 360.0, fg);
    let far = [0.0f32, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0]
        .map(|a| ellipse_point((0.5, 0.74), (0.36, 0.09), a));
    pen.dashed(&far, fg.gamma_multiply(0.6));
    pen.line(&[(0.28, 0.24), (0.14, 0.74)], fg);
    // The profile on the right, in the accent colour.
    pen.line(&[(0.72, 0.24), (0.8, 0.5), (0.86, 0.74)], accent);
    ellipse_arrow(pen, (0.5, 0.9), (0.3, 0.06), 200.0, 340.0, accent);
}

/// Spline: a smooth curve in the accent colour through four points.
fn gsd_spline(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let curve: Vec<(f32, f32)> = (0..=24)
        .map(|k| {
            let t = k as f32 / 24.0;
            let x = 0.1 + 0.8 * t;
            (
                x,
                0.5 - 0.3 * (t * 1.6 * std::f32::consts::PI).sin() + 0.18 * t,
            )
        })
        .collect();
    pen.line(&curve, accent);
    for k in [0usize, 8, 16, 24] {
        let (x, y) = curve[k];
        pen.line(&[(x - 0.05, y - 0.05), (x + 0.05, y + 0.05)], fg);
        pen.line(&[(x - 0.05, y + 0.05), (x + 0.05, y - 0.05)], fg);
    }
}

/// Helix: a coil in the accent colour about a dashed axis, its far
/// halves dimmed.
fn gsd_helix(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    axis_line(pen, 0.5, 0.04, 0.96, fg);
    let turns = 3.0f32;
    let at = |t: f32| {
        let a = t * turns * std::f32::consts::TAU;
        (0.5 + 0.32 * a.cos(), 0.86 - 0.72 * t - 0.07 * a.sin())
    };
    let n = 96;
    let pts: Vec<(f32, f32)> = (0..=n).map(|k| at(k as f32 / n as f32)).collect();
    // The near half of each turn (sin < 0) bright, the far half dimmed.
    for w in pts.windows(2).enumerate() {
        let (k, seg) = w;
        let a = (k as f32 + 0.5) / n as f32 * turns * std::f32::consts::TAU;
        let c = if a.sin() < 0.0 {
            accent
        } else {
            accent.gamma_multiply(0.45)
        };
        pen.line(seg, c);
    }
}

/// Parallel Curve: a wavy curve and its offset in the accent colour, with
/// a dimension arrow between them.
fn gsd_parallel(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let wave = |dy: f32| -> Vec<(f32, f32)> {
        (0..=24)
            .map(|k| {
                let t = k as f32 / 24.0;
                (
                    0.1 + 0.8 * t,
                    0.62 + dy - 0.12 * (t * std::f32::consts::TAU).sin(),
                )
            })
            .collect()
    };
    pen.line(&wave(0.0), fg);
    pen.line(&wave(-0.3), accent);
    pen.line(&[(0.5, 0.6), (0.5, 0.34)], fg);
    pen.line(&[(0.46, 0.4), (0.5, 0.34), (0.54, 0.4)], fg);
}

/// Sphere: an outline with its equator, the far half dashed, and a
/// meridian in the accent colour.
fn gsd_sphere(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    ellipse(pen, (0.5, 0.5), (0.38, 0.38), 0.0, 360.0, fg);
    ellipse(pen, (0.5, 0.5), (0.38, 0.1), 180.0, 360.0, fg);
    let far = [0.0f32, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0]
        .map(|a| ellipse_point((0.5, 0.5), (0.38, 0.1), a));
    pen.dashed(&far, fg.gamma_multiply(0.6));
    ellipse(pen, (0.5, 0.5), (0.14, 0.38), 270.0, 450.0, accent);
}

/// Cylinder: two rims and two generators, the far half of the lower rim
/// dashed, the axis in the accent colour.
fn gsd_cylinder(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    axis_line(pen, 0.5, 0.04, 0.96, accent);
    ellipse(pen, (0.5, 0.22), (0.3, 0.08), 0.0, 360.0, fg);
    ellipse(pen, (0.5, 0.78), (0.3, 0.08), 180.0, 360.0, fg);
    let far = [0.0f32, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0]
        .map(|a| ellipse_point((0.5, 0.78), (0.3, 0.08), a));
    pen.dashed(&far, fg.gamma_multiply(0.6));
    pen.line(&[(0.2, 0.22), (0.2, 0.78)], fg);
    pen.line(&[(0.8, 0.22), (0.8, 0.78)], fg);
}

/// The Surface Design workbench: a curved sheet over its two
/// boundary curves.
fn wb_generative_shape_design(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let wave = |y: f32| -> Vec<(f32, f32)> {
        (0..=16)
            .map(|k| {
                let x = k as f32 / 16.0;
                (0.08 + 0.6 * x, y - 0.12 * (x * std::f32::consts::PI).sin())
            })
            .collect()
    };
    let back = wave(0.42)
        .iter()
        .map(|&(x, y)| (x + 0.24, y - 0.2))
        .collect::<Vec<_>>();
    let front = wave(0.78);
    pen.line(&back, fg);
    pen.line(&[front[0], back[0]], fg);
    pen.line(&[front[16], back[16]], fg);
    pen.line(&front, accent);
}
