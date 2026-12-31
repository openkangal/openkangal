// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the response cases
//! (`kangal_cmd_analysis::modules::study_response`): what is known of the
//! shaking in the accent colour over its axes.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_case_harmonic", harmonic);
    r.icon("ana_case_random", random);
    r.icon("ana_case_shock", shock);
    r.icon("ana_case_motion", motion);
}

fn axes(pen: &Pen) {
    pen.line(&[(0.1, 0.1), (0.1, 0.88), (0.92, 0.88)], pen.fg);
}

/// The size over the frequency, with its peak.
fn harmonic(pen: &Pen) {
    axes(pen);
    let swing = |i: i32| {
        let ratio = 0.05 * i as f32;
        let size = 1.0 / ((1.0 - ratio * ratio).powi(2) + 0.06 * ratio * ratio).sqrt();
        (0.1 + 0.4 * ratio, 0.88 - 0.17 * size)
    };
    let curve: Vec<Pt> = (0..=40).map(swing).collect();
    pen.line(&curve, pen.accent);
}

/// A course without order.
fn random(pen: &Pen) {
    pen.line(&[(0.06, 0.5), (0.94, 0.5)], pen.fg);
    let heights = [
        0.5, 0.3, 0.62, 0.42, 0.84, 0.2, 0.56, 0.36, 0.74, 0.12, 0.66, 0.46, 0.58, 0.5,
    ];
    let step = 0.84 / (heights.len() - 1) as f32;
    let points: Vec<Pt> = (heights.iter().enumerate())
        .map(|(i, y)| (0.08 + step * i as f32, *y))
        .collect();
    pen.line(&points, pen.accent);
}

/// A shock spectrum: up, along, and what strikes.
fn shock(pen: &Pen) {
    axes(pen);
    pen.line(&[(0.14, 0.82), (0.4, 0.42), (0.88, 0.42)], pen.accent);
    let bolt = [(0.66, 0.06), (0.54, 0.22), (0.66, 0.22), (0.56, 0.36)];
    pen.line(&bolt, pen.fg);
}

/// A swing that dies away over the time.
fn motion(pen: &Pen) {
    axes(pen);
    pen.line(&[(0.1, 0.5), (0.92, 0.5)], pen.fg);
    let swing = |i: i32| {
        let t = i as f32 / 40.0;
        let wave = (t * 3.5 * std::f32::consts::TAU).sin();
        (0.12 + 0.78 * t, 0.5 - 0.36 * wave * (-2.2 * t).exp())
    };
    let curve: Vec<Pt> = (0..=40).map(swing).collect();
    pen.line(&curve, pen.accent);
}
