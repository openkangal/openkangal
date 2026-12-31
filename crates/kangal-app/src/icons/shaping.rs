// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `shaping`
//! (`kangal_commands::modules::shaping`): the inputs in the foreground colour,
//! what the command makes in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("gsd_corner", gsd_corner);
    r.icon("gsd_network", gsd_network);
    r.icon("gsd_near", gsd_near);
    r.icon("gsd_untrim", gsd_untrim);
    r.icon("gsd_deform", gsd_deform);
    r.icon("gsd_pattern", gsd_pattern);
    r.icon("gsd_cage", gsd_cage);
}

fn curve(f: impl Fn(f32) -> Pt) -> Vec<Pt> {
    (0..=16).map(|k| f(k as f32 / 16.0)).collect()
}

/// Corner: two lines and the arc between them.
fn gsd_corner(pen: &Pen) {
    pen.line(&[(0.14, 0.92), (0.14, 0.56)], pen.fg);
    pen.line(&[(0.52, 0.18), (0.92, 0.18)], pen.fg);
    let arc = curve(|t| {
        let a = t * std::f32::consts::FRAC_PI_2;
        (0.52 - 0.38 * a.cos(), 0.56 - 0.38 * a.sin())
    });
    pen.line(&arc, pen.accent);
}

/// Network: curves both ways across a bulged patch.
fn gsd_network(pen: &Pen) {
    for k in 0..3 {
        let v = 0.28 + 0.27 * k as f32;
        pen.line(
            &curve(|t| (0.1 + 0.8 * t, v - 0.5 * t * (1.0 - t))),
            pen.accent,
        );
        let u = 0.1 + 0.4 * k as f32;
        let top = 0.28 - 0.5 * (k as f32 * 0.5) * (1.0 - k as f32 * 0.5);
        pen.line(&[(u, top), (u, top + 0.54)], pen.fg);
    }
}

/// Near: two pieces and a point; the one beside it is kept.
fn gsd_near(pen: &Pen) {
    pen.line(
        &curve(|t| (0.12 + 0.28 * t, 0.7 - 0.9 * t * (1.0 - t))),
        pen.fg,
    );
    pen.line(
        &curve(|t| (0.56 + 0.32 * t, 0.7 - 0.9 * t * (1.0 - t))),
        pen.accent,
    );
    pen.dot((0.72, 0.24), 0.06, pen.accent);
}

/// Untrim: a cut face and the whole one round it.
fn gsd_untrim(pen: &Pen) {
    let border = [
        (0.1, 0.14),
        (0.9, 0.14),
        (0.9, 0.86),
        (0.1, 0.86),
        (0.1, 0.14),
    ];
    pen.line(&border, pen.accent);
    let cut = curve(|t| {
        let a = t * std::f32::consts::TAU;
        (0.5 + 0.22 * a.cos(), 0.5 + 0.2 * a.sin())
    });
    pen.line(&cut, pen.fg);
}

/// Deform: a straight bar and the bar bent.
fn gsd_deform(pen: &Pen) {
    pen.line(&[(0.1, 0.84), (0.9, 0.84)], pen.fg);
    for r in [0.4, 0.62] {
        let bent = curve(|t| {
            let a = (0.15 + 0.7 * t) * std::f32::consts::PI;
            (0.5 - r * a.cos(), 0.74 - r * a.sin())
        });
        pen.line(&bent, pen.accent);
    }
}

/// Surface Pattern: a slot and its copies in two staggered rows.
fn gsd_pattern(pen: &Pen) {
    for (row, x0) in [(0.3, 0.1), (0.7, 0.24)] {
        for k in 0..3 {
            let x = x0 + 0.28 * k as f32;
            let color = if row < 0.5 && k == 0 {
                pen.fg
            } else {
                pen.accent
            };
            pen.line(&[(x, row - 0.13), (x + 0.08, row + 0.13)], color);
        }
    }
}

/// Cage Skin: a square cage with its points and the round skin within.
fn gsd_cage(pen: &Pen) {
    let corners = [(0.12, 0.12), (0.88, 0.12), (0.88, 0.88), (0.12, 0.88)];
    for k in 0..4 {
        pen.line(&[corners[k], corners[(k + 1) % 4]], pen.fg);
        pen.dot(corners[k], 0.05, pen.fg);
    }
    let round = curve(|t| {
        let a = t * std::f32::consts::TAU;
        (0.5 + 0.34 * a.cos(), 0.5 + 0.34 * a.sin())
    });
    pen.line(&round, pen.accent);
}
