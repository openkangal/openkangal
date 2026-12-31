// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `sketch_create` (`kangal_commands::modules::sketch_create`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("profile", profile);
    r.workbench_icon("wb_sketcher", wb_sketcher);
    r.icon("arc", arc);
    r.icon("point_coordinates", point_coordinates);
    r.icon("point", point);
    r.icon("points_on_curve", points_on_curve);
    r.icon("sketch_text", sketch_text);
    r.icon("sketch_formula_curve", formula_curve);
    r.icon("sketch_cam", cam);
    r.icon("sketch_insert_file", sketch_insert_file);
    r.icon("arc_3pt", arc_3pt);
    r.icon("arc_3pt_limits", arc_3pt_limits);
    r.icon("circle_3pt", circle_3pt);
    r.icon("rectangle_centered", rectangle_centered);
    r.icon("rectangle_oriented", rectangle_oriented);
    r.icon("elongated_hole", elongated_hole);
    r.icon("cylindrical_elongated_hole", cylindrical_elongated_hole);
    r.icon("polygon", polygon);
    r.icon("line_infinite", line_infinite);
    r.icon("line_bisecting", line_bisecting);
    r.icon("parallelogram_centered", parallelogram_centered);
    r.icon("keyhole_profile", keyhole_profile);
    r.icon("sketch_connect", sketch_connect);
    r.icon("axis", axis);
    r.icon("profile_line", profile_line);
    r.icon("profile_tangent_arc", profile_tangent_arc);
    r.icon("profile_arc_3pt", profile_arc_3pt);
    r.icon("line", line);
    r.icon("rectangle", rectangle);
    r.icon("circle", circle);
    r.icon("spline", spline);
    r.icon("conic", conic);
    r.icon("parabola", parabola);
    r.icon("hyperbola", hyperbola);
    r.icon("ellipse", ellipse);
    r.icon("ellipse_box", ellipse_box);
    r.icon("ellipse_foci", ellipse_foci);
    r.icon("conic_5pt", conic_5pt);
    r.icon("conic_4pt", conic_4pt);
    r.icon("parallelogram", parallelogram);
    r.icon("circle_coordinates", circle_coordinates);
    r.icon("circle_tritangent", circle_tritangent);
    r.icon("line_bitangent", line_bitangent);
    r.icon("line_normal", line_normal);
}

/// Bi-Tangent Line: two circles and the line touching both.
fn line_bitangent(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.28, 0.6), 0.18, fg);
    pen.circle((0.74, 0.6), 0.14, fg);
    pen.line(&[(0.28, 0.42), (0.74, 0.46)], accent);
    pen.dot((0.28, 0.42), 0.06, accent);
    pen.dot((0.74, 0.46), 0.06, accent);
}

/// Line Normal To Curve: from a point square onto an arc.
fn line_normal(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.arc((0.5, 1.1), 0.6, 0.6, 2.54, fg);
    pen.line(&[(0.5, 0.12), (0.5, 0.5)], accent);
    pen.dot((0.5, 0.12), 0.07, accent);
    pen.line(&[(0.5, 0.42), (0.58, 0.42), (0.58, 0.5)], accent);
}

/// Tri-Tangent Circle: the inscribed circle of a triangle, its three
/// touching points marked.
fn circle_tritangent(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.06, 0.9), (0.94, 0.9), (0.06, 0.24)], fg);
    // Inradius of the 0.88 x 0.66 right triangle: (0.88 + 0.66 - 1.1) / 2.
    let r = 0.22;
    let c = (0.06 + r, 0.9 - r);
    pen.circle(c, r, accent);
    pen.dot((c.0, 0.9), 0.05, accent);
    pen.dot((0.06, c.1), 0.05, accent);
    pen.dot((c.0 + r * 0.6, c.1 - r * 0.8), 0.05, accent);
}

/// Circle Using Coordinates: a circle whose centre sits at H and V from
/// the axes.
fn circle_coordinates(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.06), (0.08, 0.92), (0.94, 0.92)], fg);
    pen.circle((0.6, 0.42), 0.26, fg);
    pen.line(&[(0.08, 0.42), (0.6, 0.42), (0.6, 0.92)], accent);
    pen.dot((0.6, 0.42), 0.08, accent);
}

/// Parallelogram: a slanted four-sider, its three clicked corners marked.
fn parallelogram(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let p = [(0.08, 0.78), (0.62, 0.78), (0.92, 0.24), (0.38, 0.24)];
    pen.closed(&p, fg);
    for q in &p[..3] {
        pen.dot(*q, 0.07, accent);
    }
}

/// Ellipse: a tilted ellipse, its centre and the ends of the two
/// semi-axes it is drawn by.
fn ellipse(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let (c, a, b, t) = ((0.5f32, 0.5f32), 0.42f32, 0.24f32, 0.45f32);
    let (u, v) = ((t.cos(), -t.sin()), (t.sin(), t.cos()));
    let at = |s: f32| {
        let (x, y) = (a * s.cos(), b * s.sin());
        (c.0 + x * u.0 + y * v.0, c.1 + x * u.1 + y * v.1)
    };
    let pts: Vec<(f32, f32)> = (0..48)
        .map(|k| at(k as f32 * std::f32::consts::TAU / 48.0))
        .collect();
    pen.closed(&pts, fg);
    let (m, n) = (at(0.0), at(std::f32::consts::FRAC_PI_2));
    pen.line(&[c, m], accent);
    pen.line(&[c, n], accent);
    pen.dot(c, 0.06, accent);
    pen.dot(m, 0.06, accent);
    pen.dot(n, 0.06, accent);
}

fn spline(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A smooth S through four points (a cubic Bezier sampled).
    let p = [(0.1, 0.8), (0.45, -0.1), (0.55, 1.1), (0.9, 0.2)];
    let at = |t: f32| {
        let s = 1.0 - t;
        let w = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
        (
            w.iter().zip(&p).map(|(w, q)| w * q.0).sum::<f32>(),
            w.iter().zip(&p).map(|(w, q)| w * q.1).sum::<f32>(),
        )
    };
    let pts: Vec<(f32, f32)> = (0..=24).map(|k| at(k as f32 / 24.0)).collect();
    pen.line(&pts, fg);
    for t in [0.0, 0.36, 0.64, 1.0] {
        pen.dot(at(t), 0.06, accent);
    }
}

fn profile(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A chain: two lines and a tangent arc, joints marked.
    pen.line(&[(0.12, 0.84), (0.12, 0.42), (0.5, 0.42)], fg);
    pen.arc((0.5, 0.62), 0.2, FRAC_PI_2, -FRAC_PI_2, fg);
    pen.line(&[(0.5, 0.82), (0.3, 0.82)], fg);
    for p in [(0.12, 0.84), (0.12, 0.42), (0.5, 0.42), (0.5, 0.82)] {
        pen.dot(p, 0.06, accent);
    }
}

fn arc(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Centre and radius, the arc swept from the start.
    let c = (0.36, 0.64);
    pen.arc(c, 0.46, -0.1, 1.75, fg);
    pen.line(&[c, Pen::polar(c, 0.46, -0.1)], accent);
    pen.dot(c, 0.07, accent);
    pen.dot(Pen::polar(c, 0.46, 1.75), 0.07, accent);
}

fn point_coordinates(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A point at H and V from the axes.
    pen.line(&[(0.14, 0.1), (0.14, 0.86), (0.9, 0.86)], fg);
    pen.line(&[(0.14, 0.4), (0.62, 0.4), (0.62, 0.86)], accent);
    pen.dot((0.62, 0.4), 0.1, accent);
}

/// Dots at equal steps on an arc.
fn points_on_curve(pen: &Pen) {
    let at = |k: f32| {
        let a = std::f32::consts::PI * (1.0 + k / 4.0);
        (0.5 + 0.4 * a.cos(), 0.74 + 0.5 * a.sin())
    };
    let arc: Vec<(f32, f32)> = (0..=16).map(|k| at(k as f32 / 4.0)).collect();
    pen.line(&arc, pen.fg);
    for k in 0..=4 {
        pen.dot(at(k as f32), 0.07, pen.accent);
    }
}

/// A capital A on its base line.
/// A sheet with an outline on it, and an arrow into the sketch.
fn sketch_insert_file(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.34, 0.1), (0.9, 0.1), (0.9, 0.7), (0.34, 0.7)], fg);
    pen.circle((0.62, 0.4), 0.16, fg);
    pen.line(&[(0.1, 0.6), (0.1, 0.9), (0.5, 0.9)], accent);
    pen.line(&[(0.4, 0.8), (0.5, 0.9), (0.4, 1.0)], accent);
}

/// A cam under a roller.
fn cam(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let at = |k: u8| {
        let t = f32::from(k) / 24.0 * std::f32::consts::TAU;
        let r = 0.23 + 0.08 * t.cos();
        (0.5 + r * t.sin(), 0.68 - r * t.cos())
    };
    let outline: Vec<_> = (0..24).map(at).collect();
    pen.closed(&outline, accent);
    pen.dot((0.5, 0.68), 0.05, fg);
    pen.circle((0.5, 0.26), 0.1, fg);
    pen.line(&[(0.5, 0.16), (0.5, 0.04)], fg);
}

/// A wave over the two axes it is a formula of.
fn formula_curve(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.12, 0.1), (0.12, 0.88), (0.92, 0.88)], fg);
    let at = |k: u8| {
        let t = f32::from(k) / 16.0;
        let y = 0.48 - 0.24 * (t * std::f32::consts::TAU).sin();
        (0.12 + 0.76 * t, y)
    };
    let wave: Vec<_> = (0..=16).map(at).collect();
    pen.line(&wave, accent);
}

fn sketch_text(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.2, 0.76), (0.5, 0.12), (0.8, 0.76)], fg);
    pen.line(&[(0.31, 0.54), (0.69, 0.54)], fg);
    pen.line(&[(0.1, 0.9), (0.9, 0.9)], accent);
}

fn point(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.3, 0.3), (0.7, 0.7)], fg);
    pen.line(&[(0.3, 0.7), (0.7, 0.3)], fg);
    pen.dot((0.5, 0.5), 0.1, accent);
}

fn arc_3pt(pen: &Pen) {
    three_point_arc(pen, false);
}

fn arc_3pt_limits(pen: &Pen) {
    three_point_arc(pen, true);
}

fn three_point_arc(pen: &Pen, limits: bool) {
    let (fg, accent) = (pen.fg, pen.accent);
    let c = (0.5, 0.72);
    pen.arc(c, 0.4, 0.2, 2.94, fg);
    let (a, m, b) = (
        Pen::polar(c, 0.4, 0.2),
        Pen::polar(c, 0.4, FRAC_PI_2),
        Pen::polar(c, 0.4, 2.94),
    );
    if !limits {
        for p in [a, m, b] {
            pen.dot(p, 0.07, accent);
        }
    } else {
        // The limits first: the ends filled, the point on the arc hollow.
        pen.dot(a, 0.08, accent);
        pen.dot(b, 0.08, accent);
        pen.circle(m, 0.07, accent);
    }
}

fn circle_3pt(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let c = (0.5, 0.5);
    pen.circle(c, 0.36, fg);
    for a in [0.5f32, 2.6, 4.4] {
        pen.dot(Pen::polar(c, 0.36, a), 0.07, accent);
    }
}

fn rectangle_centered(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.12, 0.26), (0.88, 0.26), (0.88, 0.74), (0.12, 0.74)],
        fg,
    );
    pen.line(&[(0.5, 0.5), (0.88, 0.26)], accent);
    pen.dot((0.5, 0.5), 0.08, accent);
    pen.dot((0.88, 0.26), 0.07, accent);
}

fn rectangle_oriented(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Turned: two corners of the first side, then the width.
    let p = [(0.1, 0.5), (0.5, 0.12), (0.84, 0.48), (0.44, 0.86)];
    pen.closed(&p, fg);
    pen.dot(p[0], 0.07, accent);
    pen.dot(p[1], 0.07, accent);
    pen.dot(p[2], 0.07, accent);
}

fn elongated_hole(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let (c1, c2, r) = ((0.3, 0.5), (0.7, 0.5), 0.2);
    pen.line(&[(0.3, 0.3), (0.7, 0.3)], fg);
    pen.line(&[(0.3, 0.7), (0.7, 0.7)], fg);
    pen.arc(c2, r, -FRAC_PI_2, FRAC_PI_2, fg);
    pen.arc(c1, r, FRAC_PI_2, 3.0 * FRAC_PI_2, fg);
    pen.line(&[c1, c2], accent);
    pen.dot(c1, 0.06, accent);
    pen.dot(c2, 0.06, accent);
}

fn cylindrical_elongated_hole(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A slot bent along an arc around a centre below: outer and inner arcs,
    // half-circle ends, the centre line and its centre.
    let (c, radius, r) = ((0.5, 0.92), 0.6, 0.13);
    let (a0, a1) = (FRAC_PI_2 - 0.6, FRAC_PI_2 + 0.6);
    pen.arc(c, radius + r, a0, a1, fg);
    pen.arc(c, radius - r, a0, a1, fg);
    pen.arc(
        Pen::polar(c, radius, a1),
        r,
        a1,
        a1 + std::f32::consts::PI,
        fg,
    );
    pen.arc(
        Pen::polar(c, radius, a0),
        r,
        a0 - std::f32::consts::PI,
        a0,
        fg,
    );
    pen.arc(c, radius, a0, a1, accent);
    pen.line(&[c, Pen::polar(c, radius, a0)], accent);
    pen.dot(c, 0.06, accent);
}

fn polygon(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let c = (0.5, 0.5);
    let corners: Vec<Pt> = (0..6)
        .map(|k| Pen::polar(c, 0.38, k as f32 * FRAC_PI_3))
        .collect();
    pen.closed(&corners, fg);
    pen.dashed(
        &(0..16)
            .map(|k| Pen::polar(c, 0.38, k as f32 * FRAC_PI_8))
            .collect::<Vec<_>>(),
        accent,
    );
    pen.dot(c, 0.06, accent);
}

fn axis(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The axis line style, long, with its two defining points.
    let at = |t: f32| (0.5, 0.9 - 0.8 * t);
    pen.line(&[at(0.0), at(0.3)], fg);
    pen.dot(at(0.42), 0.04, fg);
    pen.line(&[at(0.54), at(1.0)], fg);
    pen.dot(at(0.0), 0.07, accent);
    pen.dot(at(1.0), 0.07, accent);
}

fn profile_line(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.14, 0.8), (0.86, 0.3)], accent);
    pen.dot((0.14, 0.8), 0.07, fg);
}

fn profile_tangent_arc(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.78), (0.46, 0.78)], fg);
    pen.arc((0.46, 0.46), 0.32, -FRAC_PI_2, 0.9, accent);
    pen.dot((0.46, 0.78), 0.07, fg);
}

fn profile_arc_3pt(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let c = (0.5, 0.74);
    pen.arc(c, 0.38, 0.25, 2.9, accent);
    pen.dot(Pen::polar(c, 0.38, 2.9), 0.07, fg);
    pen.dot(Pen::polar(c, 0.38, FRAC_PI_2), 0.06, accent);
    pen.dot(Pen::polar(c, 0.38, 0.25), 0.06, accent);
}

fn line(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.18, 0.8), (0.82, 0.2)], fg);
    pen.dot((0.18, 0.8), 0.08, accent);
    pen.dot((0.82, 0.2), 0.08, accent);
}

fn rectangle(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.14, 0.28), (0.86, 0.28), (0.86, 0.74), (0.14, 0.74)],
        fg,
    );
    pen.dot((0.14, 0.74), 0.08, accent);
    pen.dot((0.86, 0.28), 0.08, accent);
}

fn circle(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.circle((0.5, 0.5), 0.36, fg);
    let rim = (0.5 + 0.36 * 0.8, 0.5 - 0.36 * 0.6);
    pen.line(&[(0.5, 0.5), rim], accent);
    pen.dot((0.5, 0.5), 0.07, accent);
    pen.dot(rim, 0.07, accent);
}

/// The Sketcher workbench: a closed profile on a grid, a pencil drawing it.
fn wb_sketcher(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let grid = fg.gamma_multiply(0.35);
    for t in [0.3, 0.55, 0.8] {
        pen.line(&[(0.06, t), (0.94, t)], grid);
        pen.line(&[(t - 0.2, 0.1), (t - 0.2, 0.94)], grid);
    }
    pen.closed(
        &[(0.14, 0.86), (0.14, 0.42), (0.46, 0.42), (0.66, 0.86)],
        fg,
    );
    // The pencil, its point on the profile.
    pen.line(&[(0.66, 0.6), (0.92, 0.18)], accent);
    pen.line(&[(0.74, 0.66), (0.98, 0.26)], accent);
    pen.line(&[(0.66, 0.6), (0.68, 0.76), (0.74, 0.66)], accent);
}

fn line_infinite(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A line running out of the frame both ways, a point it passes through.
    pen.line(&[(0.0, 0.86), (1.0, 0.14)], fg);
    pen.arrow((0.3, 0.645), (0.04, 0.83), accent);
    pen.arrow((0.7, 0.355), (0.96, 0.17), accent);
    pen.dot((0.5, 0.5), 0.07, accent);
}

fn line_bisecting(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two lines from a corner and the line halving their angle.
    let o = (0.12, 0.86);
    pen.line(&[o, (0.92, 0.86)], fg);
    pen.line(&[o, Pen::polar(o, 0.9, 1.1)], fg);
    pen.line(&[o, Pen::polar(o, 1.0, 0.55)], accent);
    pen.arc(o, 0.3, 0.0, 0.5, accent);
    pen.arc(o, 0.34, 0.6, 1.1, accent);
}

fn parallelogram_centered(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two crossing lines and the parallelogram centred on their crossing.
    pen.dashed(&[(0.04, 0.5), (0.96, 0.5)], accent);
    pen.dashed(&[(0.3, 0.92), (0.7, 0.08)], accent);
    pen.closed(&[(0.3, 0.26), (0.84, 0.26), (0.7, 0.74), (0.16, 0.74)], fg);
    pen.dot((0.5, 0.5), 0.06, accent);
}

fn keyhole_profile(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A large circle below, a narrow slot with a round end above.
    let (c1, c2, big, small): (Pt, Pt, f32, f32) = ((0.5, 0.66), (0.5, 0.24), 0.24, 0.1);
    let h = (big * big - small * small).sqrt();
    let a = (small / big).asin();
    pen.arc(
        c1,
        big,
        FRAC_PI_2 + a,
        FRAC_PI_2 + 2.0 * std::f32::consts::PI - a,
        fg,
    );
    pen.line(&[(0.5 - small, c1.1 - h), (0.5 - small, c2.1)], fg);
    pen.line(&[(0.5 + small, c1.1 - h), (0.5 + small, c2.1)], fg);
    pen.arc(c2, small, 0.0, std::f32::consts::PI, fg);
    pen.line(&[c1, c2], accent);
    pen.dot(c1, 0.05, accent);
    pen.dot(c2, 0.05, accent);
}

fn sketch_connect(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Two lines ending apart, joined by a tangent arc.
    pen.line(&[(0.08, 0.84), (0.5, 0.84)], fg);
    pen.line(&[(0.84, 0.08), (0.84, 0.5)], fg);
    pen.arc((0.5, 0.5), 0.34, -FRAC_PI_2, 0.0, accent);
    pen.dot((0.5, 0.84), 0.06, accent);
    pen.dot((0.84, 0.5), 0.06, accent);
}

/// The points of a curve given as `f(-1..1)`.
fn swept(f: impl Fn(f32) -> (f32, f32)) -> Vec<(f32, f32)> {
    (0..=24).map(|k| f(k as f32 / 12.0 - 1.0)).collect()
}

/// Conic: the curve between two ends and the tangents that meet.
fn conic(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let (a, b, c) = ((0.12f32, 0.85f32), (0.2f32, 0.12f32), (0.88f32, 0.3f32));
    pen.line(&[a, b, c], accent);
    let curve = swept(|s| {
        let t = (s + 1.0) / 2.0;
        let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
        (u * a.0 + v * b.0 + w * c.0, u * a.1 + v * b.1 + w * c.1)
    });
    pen.line(&curve, fg);
    pen.dot(a, 0.06, accent);
    pen.dot(c, 0.06, accent);
}

/// Parabola: the curve and its focus.
fn parabola(pen: &Pen) {
    pen.line(&swept(|t| (0.5 + 0.38 * t, 0.85 - 0.7 * t * t)), pen.fg);
    pen.dot((0.5, 0.55), 0.07, pen.accent);
}

/// Hyperbola: one branch, its asymptotes and its focus.
fn hyperbola(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.5, 0.92), (0.1, 0.12)], accent);
    pen.line(&[(0.5, 0.92), (0.9, 0.12)], accent);
    pen.line(
        &swept(|t| {
            let x = 0.32 * t;
            (0.5 + x, 0.92 - (0.04 + 4.0 * x * x).sqrt())
        }),
        fg,
    );
    pen.dot((0.5, 0.45), 0.07, accent);
}

/// A level ellipse for the ways to draw one.
fn level_ellipse(pen: &Pen) {
    let pts: Vec<(f32, f32)> = (0..40)
        .map(|k| {
            let (s, c) = (k as f32 * std::f32::consts::TAU / 40.0).sin_cos();
            (0.5 + 0.4 * c, 0.5 + 0.26 * s)
        })
        .collect();
    pen.closed(&pts, pen.fg);
}

fn ellipse_box(pen: &Pen) {
    level_ellipse(pen);
    let frame = [(0.1, 0.24), (0.9, 0.24), (0.9, 0.76), (0.1, 0.76)];
    pen.closed(&frame, pen.accent.gamma_multiply(0.6));
    pen.dot((0.1, 0.76), 0.06, pen.accent);
    pen.dot((0.9, 0.24), 0.06, pen.accent);
}

fn ellipse_foci(pen: &Pen) {
    level_ellipse(pen);
    let top = (0.62, 0.252);
    pen.line(
        &[(0.2, 0.5), top, (0.8, 0.5)],
        pen.accent.gamma_multiply(0.6),
    );
    for p in [(0.2, 0.5), (0.8, 0.5), top] {
        pen.dot(p, 0.06, pen.accent);
    }
}

/// A conic through points at the given places along it.
fn conic_on(pen: &Pen, places: &[f32]) {
    let at = |t: f32| (0.1 + 0.8 * t, 0.85 - 2.6 * t * (1.0 - t));
    let curve: Vec<(f32, f32)> = (0..=24).map(|k| at(k as f32 / 24.0)).collect();
    pen.line(&curve, pen.fg);
    for t in places {
        pen.dot(at(*t), 0.06, pen.accent);
    }
}

fn conic_5pt(pen: &Pen) {
    conic_on(pen, &[0.0, 0.25, 0.5, 0.75, 1.0]);
}

fn conic_4pt(pen: &Pen) {
    conic_on(pen, &[0.0, 0.4, 0.7, 1.0]);
    pen.line(&[(0.1, 0.85), (0.26, 0.33)], pen.accent);
}
