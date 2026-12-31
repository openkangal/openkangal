// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `gsd_wire_ops`
//! (`kangal_commands::modules::gsd_wire_ops`): the inputs in the foreground
//! colour, what the command makes in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("gsd_curve_offset_3d", gsd_curve_offset_3d);
    r.icon("gsd_combine", gsd_combine);
    r.icon("gsd_reflect_line", gsd_reflect_line);
    r.icon("gsd_spine", gsd_spine);
    r.icon("gsd_isoparametric", gsd_isoparametric);
    r.icon("gsd_spiral", gsd_spiral);
    r.icon("gsd_extremum", gsd_extremum);
    r.icon("gsd_extremum_polar", gsd_extremum_polar);
    r.icon("pd_sew_surface", pd_sew_surface);
}

/// Points of `f` over `[0, 1]` in `n` steps.
fn curve(n: usize, f: impl Fn(f32) -> Pt) -> Vec<Pt> {
    (0..=n).map(|k| f(k as f32 / n as f32)).collect()
}

/// 3D Curve Offset: a wavy curve, its copy beside it, the pulling
/// direction as an arrow upright.
fn gsd_curve_offset_3d(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let wave = |dy: f32| {
        curve(16, move |t| {
            (
                0.1 + 0.62 * t,
                0.78 - dy - 0.12 * (t * std::f32::consts::TAU).sin(),
            )
        })
    };
    pen.line(&wave(0.0), fg);
    pen.line(&wave(0.3), accent);
    pen.arrow((0.86, 0.86), (0.86, 0.2), fg.gamma_multiply(0.8));
}

/// Combine: a top view and a side view (two flat curves) and the curve in
/// space between them.
fn gsd_combine(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.9), (0.92, 0.9)], fg.gamma_multiply(0.5));
    pen.line(
        &curve(12, |t| (0.12 + 0.76 * t, 0.9 - 0.1 * (t * 3.0).sin())),
        fg,
    );
    pen.line(&[(0.08, 0.1), (0.08, 0.9)], fg.gamma_multiply(0.5));
    pen.line(&curve(12, |t| (0.08 + 0.12 * t, 0.84 - 0.7 * t)), fg);
    pen.line(
        &curve(16, |t| {
            (0.2 + 0.68 * t, 0.7 - 0.5 * t - 0.08 * (t * 3.0).sin())
        }),
        accent,
    );
}

/// Reflect Line: a cylinder seen from the side with its two silhouette
/// lines and the viewing direction.
fn gsd_reflect_line(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(
        &curve(16, |t| {
            (
                0.18 + 0.48 * t,
                0.2 + 0.06 * (t * std::f32::consts::PI).sin(),
            )
        }),
        fg,
    );
    pen.line(
        &curve(16, |t| {
            (
                0.18 + 0.48 * t,
                0.84 + 0.06 * (t * std::f32::consts::PI).sin(),
            )
        }),
        fg,
    );
    pen.line(&[(0.22, 0.22), (0.22, 0.88)], accent);
    pen.line(&[(0.62, 0.22), (0.62, 0.88)], accent);
    pen.arrow((0.96, 0.54), (0.74, 0.54), fg.gamma_multiply(0.8));
}

/// Spine: three tilted section lines and the curve through them.
fn gsd_spine(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.06, 0.62), (0.3, 0.86)], fg);
    pen.line(&[(0.36, 0.3), (0.64, 0.48)], fg);
    pen.line(&[(0.76, 0.06), (0.94, 0.3)], fg);
    pen.line(
        &curve(16, |t| {
            (
                0.1 + 0.76 * t,
                0.84 - 0.66 * t + 0.12 * (t * std::f32::consts::PI).sin(),
            )
        }),
        accent,
    );
}

/// Isoparametric Curve: a curved patch with one constant-parameter line.
fn gsd_isoparametric(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let bow = |x: f32, t: f32| (x + 0.1 * (t * std::f32::consts::PI).sin(), 0.14 + 0.72 * t);
    let left = curve(12, |t| bow(0.1, t));
    let right = curve(12, |t| bow(0.68, t));
    let mut patch = left.clone();
    patch.extend(right.iter().rev().copied());
    pen.fill(&patch, fg.gamma_multiply(0.2));
    pen.line(&left, fg);
    pen.line(&right, fg);
    pen.line(&[(0.1, 0.14), (0.68, 0.14)], fg);
    pen.line(&[(0.1, 0.86), (0.68, 0.86)], fg);
    pen.line(&curve(12, |t| bow(0.39, t)), accent);
    pen.dot(bow(0.39, 0.5), 0.05, accent);
}

/// Spiral: a curve winding out from a centre.
fn gsd_spiral(pen: &Pen) {
    let accent = pen.accent;
    pen.dot((0.5, 0.5), 0.04, pen.fg);
    pen.line(
        &curve(48, |t| {
            let a = t * 2.5 * std::f32::consts::TAU;
            let r = 0.06 + 0.36 * t;
            (0.5 + r * a.cos(), 0.5 - r * a.sin())
        }),
        accent,
    );
}

/// Extremum: a curved profile, the direction arrow and its highest point.
fn gsd_extremum(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let hump = curve(16, |t| {
        (
            0.08 + 0.7 * t,
            // sin(PI) is a hair below zero in f32: a power of it would be NaN.
            0.86 - 0.56 * (t * std::f32::consts::PI).sin().max(0.0).powf(1.5),
        )
    });
    pen.line(&hump, fg);
    pen.dot((0.43, 0.3), 0.07, accent);
    pen.arrow((0.88, 0.84), (0.88, 0.16), accent.gamma_multiply(0.8));
}

/// Extremum Polar: a closed cam profile, its centre and the farthest point.
fn gsd_extremum_polar(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let cam = curve(32, |t| {
        let a = t * std::f32::consts::TAU;
        let r = 0.24 + 0.14 * t;
        (0.46 + r * a.cos(), 0.54 - r * a.sin())
    });
    pen.line(&cam, fg);
    pen.dot((0.46, 0.54), 0.035, fg);
    pen.line(&[(0.46, 0.54), (0.84, 0.54)], accent);
    pen.dot((0.84, 0.54), 0.06, accent);
}

/// Sew Surface: a block whose top carries a dome sewn on.
fn pd_sew_surface(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let block = [(0.08, 0.92), (0.92, 0.92), (0.92, 0.56), (0.08, 0.56)];
    pen.fill(&block, fg.gamma_multiply(0.25));
    pen.line(&[block[0], block[1], block[2], block[3], block[0]], fg);
    let dome = curve(16, |t| {
        (
            0.24 + 0.52 * t,
            0.56 - 0.36 * (t * std::f32::consts::PI).sin(),
        )
    });
    pen.fill(&dome, accent.gamma_multiply(0.35));
    pen.line(&dome, accent);
}
