// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `cutting` (`kangal_commands::modules::cutting`):
//! Part Design's Split, Thick Surface and Close Surface, and the Split and
//! Trim of Surface Design.

use super::*;
use std::f32::consts::{PI, TAU};

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("pd_split", pd_split);
    r.icon("pd_thick_surface", pd_thick_surface);
    r.icon("pd_close_surface", pd_close_surface);
    r.icon("gsd_split", gsd_split);
    r.icon("gsd_trim", gsd_trim);
}

/// A thin sheet in an oblique view: a parallelogram `w` wide and `h` high
/// with its top edge shifted `k` right, lightly filled.
fn sheet(pen: &Pen, x: f32, y: f32, w: f32, h: f32, k: f32, line: Color32) {
    let q = [(x + k, y), (x + k + w, y), (x + w, y + h), (x, y + h)];
    pen.fill(&q, pen.fg.gamma_multiply(0.18));
    pen.closed(&q, line);
}

/// A block cut by an upright sheet: the kept half solid, the cut-off half
/// dashed beyond it.
fn pd_split(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let kept = [(0.06, 0.5), (0.46, 0.5), (0.46, 0.9), (0.06, 0.9)];
    let top = [(0.06, 0.5), (0.2, 0.36), (0.6, 0.36), (0.46, 0.5)];
    pen.fill(&kept, fg.gamma_multiply(0.35));
    pen.closed(&kept, fg);
    pen.closed(&top, fg);
    pen.dashed(
        &[
            (0.6, 0.36),
            (0.94, 0.36),
            (0.8, 0.5),
            (0.8, 0.9),
            (0.46, 0.9),
        ],
        fg.gamma_multiply(0.6),
    );
    let cutter = [(0.46, 0.2), (0.66, 0.04), (0.66, 0.8), (0.46, 0.96)];
    pen.fill(&cutter, accent.gamma_multiply(0.25));
    pen.closed(&cutter, accent);
}

/// A bent sheet and the slab it grows into, an arrow giving the side.
fn pd_thick_surface(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let slab = [
        (0.08, 0.62),
        (0.3, 0.46),
        (0.64, 0.46),
        (0.9, 0.62),
        (0.9, 0.8),
        (0.64, 0.64),
        (0.3, 0.64),
        (0.08, 0.8),
    ];
    pen.fill(&slab, fg.gamma_multiply(0.3));
    pen.closed(&slab, fg);
    pen.line(
        &[(0.08, 0.8), (0.3, 0.64), (0.64, 0.64), (0.9, 0.8)],
        accent,
    );
    pen.arrow((0.48, 0.46), (0.48, 0.1), accent);
}

/// A tube whose open ends are capped: the top cap in the accent colour.
fn pd_close_surface(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let body = [(0.2, 0.26), (0.8, 0.26), (0.8, 0.76), (0.2, 0.76)];
    pen.fill(&body, fg.gamma_multiply(0.3));
    pen.line(&[(0.2, 0.26), (0.2, 0.76)], fg);
    pen.line(&[(0.8, 0.26), (0.8, 0.76)], fg);
    ellipse(pen, (0.5, 0.76), (0.3, 0.1), 0.0, PI, fg);
    let cap: Vec<Pt> = (0..16)
        .map(|i| ellipse_point((0.5, 0.26), (0.3, 0.1), i as f32 * TAU / 16.0))
        .collect();
    pen.fill(&cap, accent.gamma_multiply(0.35));
    pen.closed(&cap, accent);
}

/// A sheet crossed by a cutting sheet; the cut-off part dashed.
fn gsd_split(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    sheet(pen, 0.04, 0.42, 0.44, 0.36, 0.16, fg);
    pen.dashed(
        &[(0.64, 0.42), (0.96, 0.42), (0.8, 0.78), (0.48, 0.78)],
        fg.gamma_multiply(0.6),
    );
    let cutter = [(0.5, 0.2), (0.66, 0.06), (0.66, 0.84), (0.5, 0.96)];
    pen.fill(&cutter, accent.gamma_multiply(0.25));
    pen.closed(&cutter, accent);
}

/// Two sheets crossing, each cut back to the corner where they meet.
fn gsd_trim(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    sheet(pen, 0.04, 0.5, 0.46, 0.36, 0.16, fg);
    let wall = [(0.5, 0.86), (0.66, 0.5), (0.66, 0.1), (0.5, 0.46)];
    pen.fill(&wall, fg.gamma_multiply(0.18));
    pen.closed(&wall, fg);
    pen.dashed(
        &[(0.66, 0.5), (0.96, 0.5), (0.8, 0.86), (0.5, 0.86)],
        fg.gamma_multiply(0.5),
    );
    pen.line(&[(0.5, 0.86), (0.66, 0.5)], accent);
}
