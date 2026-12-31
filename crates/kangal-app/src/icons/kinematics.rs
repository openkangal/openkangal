// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `kinematics`
//! (`kangal_commands::modules::kinematics`): the parts in the foreground colour,
//! the motion in the accent colour.

use super::*;
use std::f32::consts::TAU;

pub(super) fn register(r: &mut IconRegistrar) {
    r.workbench_icon("tab_kinematics", mechanism);
    r.icon("kin_mechanism", mechanism);
    r.icon("kin_revolute", revolute);
    r.icon("kin_prismatic", prismatic);
    r.icon("kin_cylindrical", cylindrical);
    r.icon("kin_rigid", rigid);
    r.icon("kin_gear", gear);
    r.icon("kin_spherical", spherical);
    r.icon("kin_planar", planar);
    r.icon("kin_universal", universal);
    r.icon("kin_even", even);
    r.icon("kin_screw", screw);
    r.icon("kin_rack", rack);
    r.icon("kin_cable", cable);
    r.icon("kin_belt", belt);
    r.icon("kin_point_curve", point_curve);
    r.icon("kin_rolling", rolling);
    r.icon("kin_trace", trace);
    r.icon("kin_graph", graph);
    r.icon("kin_distance", distance);
    r.icon("kin_clashes", clashes);
    r.icon("kin_swept", swept);
    r.icon("kin_from_constraints", from_constraints);
    r.icon("kin_joint_edit", joint_edit);
    r.icon("kin_fixed", fixed);
    r.icon("kin_analysis", analysis);
    r.icon("kin_simulation", simulation);
}

fn rect(pen: &Pen, a: Pt, b: Pt, c: Color32) {
    pen.closed(&[a, (b.0, a.1), b, (a.0, b.1)], c);
}

/// A crank, a rod and a slider.
fn linkage(pen: &Pen, c: Color32) {
    pen.line(&[(0.22, 0.7), (0.38, 0.3), (0.76, 0.7)], c);
    for p in [(0.22, 0.7), (0.38, 0.3), (0.76, 0.7)] {
        pen.dot(p, 0.06, c);
    }
}

fn mechanism(pen: &Pen) {
    linkage(pen, pen.fg);
    pen.circle((0.22, 0.7), 0.16, pen.accent);
}

fn revolute(pen: &Pen) {
    pen.circle((0.5, 0.5), 0.13, pen.fg);
    pen.dot((0.5, 0.5), 0.05, pen.fg);
    pen.arc_arrow((0.5, 0.5), 0.36, 200.0, -70.0, pen.accent);
}

fn prismatic(pen: &Pen) {
    pen.line(&[(0.08, 0.74), (0.92, 0.74)], pen.fg);
    rect(pen, (0.3, 0.44), (0.7, 0.74), pen.fg);
    pen.arrow((0.2, 0.26), (0.84, 0.26), pen.accent);
}

fn cylindrical(pen: &Pen) {
    rect(pen, (0.3, 0.46), (0.7, 0.78), pen.fg);
    pen.line(&[(0.08, 0.62), (0.3, 0.62)], pen.fg);
    pen.line(&[(0.7, 0.62), (0.92, 0.62)], pen.fg);
    pen.arrow((0.5, 0.24), (0.92, 0.24), pen.accent);
    pen.arc_arrow((0.24, 0.24), 0.14, 220.0, -60.0, pen.accent);
}

fn rigid(pen: &Pen) {
    rect(pen, (0.1, 0.36), (0.48, 0.78), pen.fg);
    rect(pen, (0.52, 0.22), (0.9, 0.64), pen.fg);
    pen.line(&[(0.32, 0.56), (0.68, 0.46)], pen.accent);
    pen.dot((0.32, 0.56), 0.06, pen.accent);
    pen.dot((0.68, 0.46), 0.06, pen.accent);
}

/// A wheel with `n` teeth.
fn wheel(pen: &Pen, c: Pt, r: f32, n: usize, color: Color32) {
    let pts: Vec<Pt> = (0..4 * n)
        .map(|k| {
            let out = k % 4 < 2;
            let a = k as f32 / (4 * n) as f32 * TAU;
            Pen::polar(c, if out { r } else { r * 0.78 }, a)
        })
        .collect();
    pen.closed(&pts, color);
    pen.dot(c, 0.045, color);
}

fn gear(pen: &Pen) {
    wheel(pen, (0.36, 0.6), 0.32, 9, pen.fg);
    wheel(pen, (0.76, 0.28), 0.21, 6, pen.accent);
}

/// A point led along a curve.
fn point_curve(pen: &Pen) {
    let at = |k: usize| {
        let x = 0.1 + 0.08 * k as f32;
        (x, 0.52 - 0.24 * ((x - 0.1) / 0.8 * TAU).sin())
    };
    let way: Vec<Pt> = (0..=10).map(at).collect();
    pen.line(&way, pen.fg);
    pen.dot(at(3), 0.09, pen.accent);
}

/// A disc on a bent rail.
fn rolling(pen: &Pen) {
    pen.line(
        &[
            (0.08, 0.8),
            (0.3, 0.72),
            (0.5, 0.7),
            (0.7, 0.72),
            (0.92, 0.8),
        ],
        pen.fg,
    );
    pen.circle((0.5, 0.48), 0.2, pen.fg);
    pen.arc_arrow((0.5, 0.48), 0.32, 200.0, -70.0, pen.accent);
}

/// Two wheels and the belt over them.
fn belt(pen: &Pen) {
    pen.circle((0.32, 0.56), 0.17, pen.fg);
    pen.circle((0.76, 0.44), 0.09, pen.fg);
    pen.line(&[(0.27, 0.34), (0.74, 0.29)], pen.accent);
    pen.line(&[(0.38, 0.77), (0.8, 0.58)], pen.accent);
    pen.dot((0.32, 0.56), 0.04, pen.fg);
}

fn from_constraints(pen: &Pen) {
    pen.circle((0.2, 0.3), 0.12, pen.fg);
    pen.circle((0.2, 0.7), 0.12, pen.fg);
    pen.line(&[(0.2, 0.42), (0.2, 0.58)], pen.fg);
    pen.arrow((0.38, 0.5), (0.58, 0.5), pen.fg);
    pen.arc_arrow((0.76, 0.5), 0.17, 200.0, -70.0, pen.accent);
}

fn joint_edit(pen: &Pen) {
    pen.arc_arrow((0.4, 0.44), 0.27, 200.0, -40.0, pen.accent);
    pen.dot((0.4, 0.44), 0.06, pen.fg);
    pen.line(&[(0.5, 0.9), (0.56, 0.72), (0.86, 0.42)], pen.fg);
    pen.line(&[(0.5, 0.9), (0.68, 0.84), (0.96, 0.54)], pen.fg);
}

/// The ground of a mechanism: a part on a hatched line.
fn fixed(pen: &Pen) {
    rect(pen, (0.28, 0.2), (0.72, 0.58), pen.fg);
    pen.line(&[(0.12, 0.62), (0.88, 0.62)], pen.accent);
    for k in 0..5 {
        let x = 0.24 + 0.15 * k as f32;
        pen.line(&[(x, 0.62), (x - 0.12, 0.82)], pen.accent);
    }
}

fn analysis(pen: &Pen) {
    linkage(pen, pen.fg);
    pen.circle((0.62, 0.36), 0.2, pen.accent);
    pen.line(&[(0.76, 0.5), (0.94, 0.7)], pen.accent);
}

fn simulation(pen: &Pen) {
    pen.line(&[(0.08, 0.84), (0.92, 0.84)], pen.fg);
    pen.dot((0.4, 0.84), 0.08, pen.accent);
    pen.fill(&[(0.32, 0.12), (0.32, 0.64), (0.76, 0.38)], pen.accent);
}

/// A ball in its socket.
fn spherical(pen: &Pen) {
    pen.circle((0.5, 0.42), 0.2, pen.accent);
    pen.line(&[(0.5, 0.22), (0.5, 0.06)], pen.accent);
    let socket: Vec<Pt> = (0..=8)
        .map(|k| Pen::polar((0.5, 0.42), 0.3, -(k as f32) / 16.0 * TAU))
        .collect();
    pen.line(&socket, pen.fg);
    pen.line(&[(0.5, 0.72), (0.5, 0.94)], pen.fg);
}

fn planar(pen: &Pen) {
    pen.closed(&[(0.06, 0.8), (0.3, 0.5), (0.94, 0.5), (0.7, 0.8)], pen.fg);
    pen.arrow((0.44, 0.64), (0.82, 0.64), pen.accent);
    pen.arrow((0.44, 0.64), (0.3, 0.78), pen.accent);
    pen.arc_arrow((0.5, 0.26), 0.16, 200.0, -70.0, pen.accent);
}

/// Two bent shafts and the cross between them.
fn universal(pen: &Pen) {
    pen.line(&[(0.06, 0.62), (0.4, 0.62)], pen.fg);
    pen.line(&[(0.62, 0.5), (0.92, 0.2)], pen.fg);
    pen.circle((0.5, 0.58), 0.13, pen.fg);
    pen.line(&[(0.5, 0.38), (0.5, 0.78)], pen.accent);
    pen.line(&[(0.36, 0.44), (0.64, 0.72)], pen.accent);
}

/// Two shafts with a ball between them that turn alike.
fn even(pen: &Pen) {
    pen.line(&[(0.06, 0.66), (0.4, 0.66)], pen.fg);
    pen.line(&[(0.6, 0.54), (0.92, 0.22)], pen.fg);
    pen.circle((0.5, 0.62), 0.13, pen.fg);
    pen.arc_arrow((0.2, 0.66), 0.14, 120.0, -60.0, pen.accent);
    pen.arc_arrow((0.78, 0.36), 0.14, 120.0, -60.0, pen.accent);
}

/// A lever that turns into a block.
fn clashes(pen: &Pen) {
    pen.dot((0.18, 0.8), 0.06, pen.fg);
    pen.line(&[(0.18, 0.8), (0.62, 0.36)], pen.fg);
    rect(pen, (0.54, 0.14), (0.9, 0.5), pen.fg);
    pen.arc_arrow((0.18, 0.8), 0.4, 80.0, 48.0, pen.accent);
    pen.dot((0.6, 0.38), 0.08, pen.accent);
}

fn screw(pen: &Pen) {
    pen.line(&[(0.36, 0.1), (0.36, 0.9)], pen.fg);
    pen.line(&[(0.64, 0.1), (0.64, 0.9)], pen.fg);
    for k in 0..4 {
        let y = 0.24 + 0.18 * k as f32;
        pen.line(&[(0.3, y + 0.08), (0.7, y - 0.04)], pen.fg);
    }
    pen.arrow((0.86, 0.7), (0.86, 0.26), pen.accent);
}

fn rack(pen: &Pen) {
    wheel(pen, (0.5, 0.34), 0.26, 8, pen.fg);
    let mut teeth = vec![(0.06, 0.82)];
    for k in 0..5 {
        let x = 0.06 + 0.18 * k as f32;
        teeth.extend([
            (x, 0.68),
            (x + 0.08, 0.68),
            (x + 0.08, 0.76),
            (x + 0.16, 0.76),
        ]);
    }
    teeth.push((0.94, 0.82));
    pen.closed(&teeth, pen.accent);
}

/// Two weights over a pulley.
fn cable(pen: &Pen) {
    pen.circle((0.5, 0.26), 0.18, pen.fg);
    pen.dot((0.5, 0.26), 0.05, pen.fg);
    pen.line(&[(0.32, 0.26), (0.32, 0.6)], pen.accent);
    pen.line(&[(0.68, 0.26), (0.68, 0.72)], pen.accent);
    rect(pen, (0.2, 0.6), (0.44, 0.8), pen.fg);
    rect(pen, (0.56, 0.72), (0.8, 0.92), pen.fg);
}

fn trace(pen: &Pen) {
    linkage(pen, pen.fg);
    let path: Vec<Pt> = (0..=24)
        .map(|k| {
            let a = k as f32 / 24.0 * TAU;
            (
                0.56 + 0.32 * a.cos(),
                0.36 + 0.2 * a.sin() - 0.08 * (2.0 * a).cos(),
            )
        })
        .collect();
    pen.line(&path, pen.accent);
}

/// The way of a slide and its speed over the time.
fn graph(pen: &Pen) {
    pen.line(&[(0.1, 0.1), (0.1, 0.9), (0.94, 0.9)], pen.fg);
    let wave = |shift: f32, height: f32| -> Vec<Pt> {
        (0..=24)
            .map(|k| {
                let s = k as f32 / 24.0;
                (0.1 + 0.8 * s, 0.5 - height * (s * TAU + shift).sin())
            })
            .collect()
    };
    pen.line(&wave(TAU / 4.0, 0.3), pen.fg);
    pen.line(&wave(0.0, 0.22), pen.accent);
}

/// Two parts and the way between them.
fn distance(pen: &Pen) {
    rect(pen, (0.08, 0.36), (0.3, 0.84), pen.fg);
    rect(pen, (0.7, 0.36), (0.92, 0.84), pen.fg);
    pen.arrow((0.5, 0.6), (0.3, 0.6), pen.accent);
    pen.arrow((0.5, 0.6), (0.7, 0.6), pen.accent);
    pen.arc_arrow((0.5, 0.3), 0.18, 200.0, -20.0, pen.accent);
}

/// A bar in three positions and the edge of what it sweeps.
fn swept(pen: &Pen) {
    let at = |a: f32, r: f32| (0.2 + r * a.cos(), 0.82 - r * a.sin());
    for k in 0..3 {
        let a = 0.1 + k as f32 * 0.65;
        pen.line(&[at(a, 0.0), at(a, 0.62)], pen.fg);
    }
    let rim: Vec<Pt> = (0..=16)
        .map(|k| at(0.1 + k as f32 * 1.3 / 16.0, 0.7))
        .collect();
    pen.line(&rim, pen.accent);
}
