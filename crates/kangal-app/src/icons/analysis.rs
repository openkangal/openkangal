// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of core module `analysis` (`kangal_commands::modules::analysis`):
//! the workbench's and its commands'. The part is drawn in the foreground
//! colour, what the command adds in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    super::analysis_joining::register(r);
    super::analysis_standing::register(r);
    super::study_heat::register(r);
    super::study_map::register(r);
    super::study_rotor::register(r);
    super::study_response::register(r);
    super::study_nonlinear::register(r);
    super::study_flow::register(r);
    super::study_impact::register(r);
    super::study_fatigue::register(r);
    r.workbench_icon("wb_analysis", |pen| bent_beam(pen, pen.accent));
    r.icon("new_analysis", new_analysis);
    r.icon("ana_part", part);
    r.icon("ana_mesh", mesh);
    r.icon("ana_local_size", local_size);
    r.icon("ana_size_region", size_region);
    r.icon("ana_layers", layers);
    r.icon("ana_swept_layers", swept_layers);
    r.icon("ana_hole_rings", hole_rings);
    r.icon("ana_join_faces", join_faces);
    r.icon("ana_material", material);
    r.icon("ana_clamp", clamp);
    r.icon("ana_slider", slider);
    r.icon("ana_pressure", pressure);
    r.icon("ana_force", force);
    r.icon("ana_compute", compute);
    r.icon("ana_results", results);
    r.icon("ana_points", points);
    r.icon("ana_path", path);
    r.icon("ana_edit", edit);
    r.icon("ana_case_static", case_static);
    r.icon("ana_case_frequency", case_frequency);
    r.icon("ana_sensor", sensor);
    r.icon("ana_report", report);
    r.icon("ana_make_mesh", make_mesh);
    r.icon("ana_quality", quality);
    r.icon("ana_displacement", displacement);
    r.icon("ana_elastic", elastic);
    r.icon("ana_cut_held", cut_held);
    r.icon("ana_remote", remote);
    r.icon("ana_bearing", bearing);
    r.icon("ana_liquid", liquid);
    r.icon("ana_acceleration", acceleration);
    r.icon("ana_rotation", rotation);
    r.icon("ana_temperature", temperature);
    r.icon("ana_case_combined", case_combined);
    r.icon("ana_bodies", bodies);
    r.icon("ana_small_detail", super::part_design::small_detail);
    r.icon("ana_find", find_connections);
    r.icon("ana_connection", connection);
    r.icon("ana_contact_check", contact_check);
    r.icon("ana_face_group", face_group);
    r.icon("ana_all_items", all_items);
    r.icon("ana_half_model", half_model);
    r.icon("ana_vary", vary);
    r.icon("ana_solution_quality", solution_quality);
    r.icon("ana_hand", hand_calculation);
    r.icon("ana_study_from", study_from);
    r.icon("ana_case_buckling", case_buckling);
}

/// A beam held at the left and bent down, the straight one dashed.
fn bent_beam(pen: &Pen, color: Color32) {
    pen.line(&[(0.14, 0.18), (0.14, 0.82)], pen.fg);
    pen.dashed(&[(0.14, 0.4), (0.9, 0.4)], pen.fg);
    pen.line(
        &[(0.14, 0.4), (0.4, 0.44), (0.66, 0.56), (0.88, 0.74)],
        color,
    );
}

/// The beam with the load that bends it.
fn case_static(pen: &Pen) {
    bent_beam(pen, pen.fg);
    pen.arrow((0.84, 0.12), (0.84, 0.62), pen.accent);
}

/// A held beam and the two ends of its swing.
fn case_frequency(pen: &Pen) {
    pen.line(&[(0.14, 0.18), (0.14, 0.82)], pen.fg);
    pen.dashed(&[(0.14, 0.5), (0.9, 0.5)], pen.fg);
    for up in [-1.0, 1.0] {
        let swing = [(0.14, 0.0), (0.4, 0.05), (0.66, 0.17), (0.88, 0.34)];
        pen.line(&swing.map(|(x, y)| (x, 0.5 + up * y)), pen.accent);
    }
}

/// A dial with its hand.
fn sensor(pen: &Pen) {
    let around = |angle: f32, r: f32| (0.5 + r * angle.cos(), 0.66 - r * angle.sin());
    let rim: Vec<(f32, f32)> = (0..=12)
        .map(|i| around(std::f32::consts::PI * i as f32 / 12.0, 0.38))
        .collect();
    pen.line(&rim, pen.fg);
    pen.line(&[(0.12, 0.66), (0.88, 0.66)], pen.fg);
    pen.line(&[(0.5, 0.66), around(0.8, 0.3)], pen.accent);
}

/// A page with a picture and lines of text.
fn report(pen: &Pen) {
    pen.closed(
        &[(0.2, 0.1), (0.62, 0.1), (0.8, 0.28), (0.8, 0.9), (0.2, 0.9)],
        pen.fg,
    );
    let bars = [(0.32, 0.4), (0.42, 0.28), (0.52, 0.34)];
    for (x, top) in bars {
        pen.line(&[(x, 0.5), (x, top)], pen.accent);
    }
    for y in [0.62, 0.7, 0.78] {
        pen.line(&[(0.3, y), (0.7, y)], pen.fg);
    }
}

fn new_analysis(pen: &Pen) {
    pen.closed(
        &[(0.2, 0.1), (0.62, 0.1), (0.8, 0.28), (0.8, 0.9), (0.2, 0.9)],
        pen.fg,
    );
    pen.line(&[(0.3, 0.4), (0.3, 0.76)], pen.accent);
    pen.line(&[(0.3, 0.52), (0.5, 0.56), (0.7, 0.72)], pen.accent);
}

/// An L bracket, the part of the other icons.
fn bracket(pen: &Pen, color: Color32) {
    pen.closed(
        &[
            (0.18, 0.14),
            (0.38, 0.14),
            (0.38, 0.64),
            (0.86, 0.64),
            (0.86, 0.84),
            (0.18, 0.84),
        ],
        color,
    );
}

fn part(pen: &Pen) {
    bracket(pen, pen.fg);
    pen.arrow((0.86, 0.2), (0.48, 0.52), pen.accent);
}

fn mesh(pen: &Pen) {
    let c = pen.fg;
    pen.closed(&[(0.12, 0.82), (0.5, 0.14), (0.88, 0.82)], c);
    pen.closed(&[(0.31, 0.48), (0.69, 0.48), (0.5, 0.82)], pen.accent);
}

/// The mesh with the mark of what runs.
fn make_mesh(pen: &Pen) {
    pen.closed(&[(0.08, 0.7), (0.4, 0.12), (0.72, 0.7)], pen.fg);
    pen.closed(&[(0.24, 0.41), (0.56, 0.41), (0.4, 0.7)], pen.fg);
    pen.closed(&[(0.6, 0.54), (0.92, 0.72), (0.6, 0.9)], pen.accent);
}

fn local_size(pen: &Pen) {
    pen.closed(&[(0.12, 0.82), (0.5, 0.14), (0.88, 0.82)], pen.fg);
    pen.closed(&[(0.12, 0.82), (0.31, 0.48), (0.5, 0.82)], pen.accent);
    pen.closed(&[(0.215, 0.65), (0.405, 0.65), (0.31, 0.82)], pen.accent);
}

/// A mesh with a ball in which it is finer.
fn size_region(pen: &Pen) {
    pen.closed(&[(0.12, 0.86), (0.5, 0.18), (0.88, 0.86)], pen.fg);
    pen.circle((0.5, 0.58), 0.24, pen.accent);
    pen.line(&[(0.36, 0.44), (0.5, 0.72), (0.64, 0.44)], pen.accent);
}

/// Thin elements along a face, thicker ones below.
fn layers(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.2), (0.88, 0.2), (0.88, 0.86), (0.12, 0.86)],
        pen.fg,
    );
    for y in [0.27, 0.37, 0.52] {
        pen.line(&[(0.12, y), (0.88, y)], pen.accent);
    }
    pen.line(&[(0.12, 0.86), (0.5, 0.52), (0.88, 0.86)], pen.fg);
}

/// A box in layers, with the squares of the face they start from.
fn swept_layers(pen: &Pen) {
    pen.closed(&[(0.1, 0.4), (0.6, 0.4), (0.6, 0.9), (0.1, 0.9)], pen.fg);
    pen.line(&[(0.1, 0.4), (0.4, 0.1), (0.9, 0.1), (0.6, 0.4)], pen.fg);
    pen.line(&[(0.9, 0.1), (0.9, 0.6), (0.6, 0.9)], pen.fg);
    pen.line(&[(0.35, 0.4), (0.35, 0.9)], pen.fg);
    pen.line(&[(0.1, 0.65), (0.6, 0.65)], pen.fg);
    for at in [0.1, 0.2] {
        let (x, y) = (0.6 + at, 0.4 - at);
        pen.line(&[(x - 0.5, y), (x, y), (x, y + 0.5)], pen.accent);
    }
}

/// A hole with rings of elements round it.
fn hole_rings(pen: &Pen) {
    pen.closed(
        &[(0.08, 0.08), (0.92, 0.08), (0.92, 0.92), (0.08, 0.92)],
        pen.fg,
    );
    let at = |k: usize, r: f32| {
        let turn = k as f32 * std::f32::consts::TAU / 16.0;
        (0.5 + r * turn.cos(), 0.5 + r * turn.sin())
    };
    let round = |r: f32| (0..16).map(|k| at(k, r)).collect::<Vec<_>>();
    pen.closed(&round(0.14), pen.fg);
    pen.closed(&round(0.23), pen.accent);
    pen.closed(&round(0.34), pen.accent);
    for k in (0..16).step_by(2) {
        pen.line(&[at(k, 0.14), at(k, 0.34)], pen.accent);
    }
}

/// A face with a narrow strip in it, and the two sides drawn towards each other.
fn join_faces(pen: &Pen) {
    pen.closed(
        &[(0.1, 0.24), (0.9, 0.24), (0.9, 0.76), (0.1, 0.76)],
        pen.fg,
    );
    pen.line(&[(0.45, 0.24), (0.45, 0.76)], pen.accent);
    pen.line(&[(0.55, 0.24), (0.55, 0.76)], pen.accent);
    for (from, to) in [(0.18, 0.4), (0.82, 0.6)] {
        let back = if from < to { -0.09 } else { 0.09 };
        pen.line(&[(from, 0.5), (to, 0.5)], pen.fg);
        pen.line(&[(to + back, 0.42), (to, 0.5), (to + back, 0.58)], pen.fg);
    }
}

fn material(pen: &Pen) {
    bracket(pen, pen.fg);
    for x in [0.3, 0.46, 0.62, 0.78] {
        pen.line(&[(x, 0.84), (x + 0.08, 0.64)], pen.accent);
    }
}

fn clamp(pen: &Pen) {
    pen.closed(&[(0.4, 0.3), (0.9, 0.3), (0.9, 0.7), (0.4, 0.7)], pen.fg);
    pen.line(&[(0.4, 0.14), (0.4, 0.86)], pen.accent);
    for y in [0.2, 0.38, 0.56, 0.74] {
        pen.line(&[(0.4, y), (0.2, y + 0.12)], pen.accent);
    }
}

fn slider(pen: &Pen) {
    pen.closed(&[(0.2, 0.2), (0.8, 0.2), (0.8, 0.52), (0.2, 0.52)], pen.fg);
    pen.circle((0.34, 0.62), 0.09, pen.accent);
    pen.circle((0.66, 0.62), 0.09, pen.accent);
    pen.line(&[(0.1, 0.74), (0.9, 0.74)], pen.accent);
}

fn pressure(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.6), (0.88, 0.6), (0.88, 0.86), (0.12, 0.86)],
        pen.fg,
    );
    pen.line(&[(0.16, 0.16), (0.84, 0.16)], pen.accent);
    for x in [0.2, 0.5, 0.8] {
        pen.arrow((x, 0.16), (x, 0.56), pen.accent);
    }
}

fn force(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.6), (0.88, 0.6), (0.88, 0.86), (0.12, 0.86)],
        pen.fg,
    );
    pen.arrow((0.2, 0.1), (0.5, 0.56), pen.accent);
    pen.dot((0.5, 0.6), 0.05, pen.accent);
}

fn compute(pen: &Pen) {
    pen.closed(
        &[(0.18, 0.12), (0.82, 0.12), (0.82, 0.88), (0.18, 0.88)],
        pen.fg,
    );
    pen.closed(
        &[(0.28, 0.22), (0.72, 0.22), (0.72, 0.4), (0.28, 0.4)],
        pen.accent,
    );
    for y in [0.56, 0.74] {
        for x in [0.34, 0.5, 0.66] {
            pen.dot((x, y), 0.04, pen.fg);
        }
    }
}

/// The part with values read at three points.
fn points(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.52), (0.88, 0.52), (0.88, 0.86), (0.12, 0.86)],
        pen.fg,
    );
    for (x, y) in [(0.26, 0.6), (0.52, 0.74), (0.76, 0.62)] {
        pen.dot((x, y), 0.05, pen.accent);
        pen.line(&[(x, y), (x + 0.08, 0.3)], pen.accent);
    }
}

/// A curve over a line through the part.
fn path(pen: &Pen) {
    pen.line(&[(0.14, 0.12), (0.14, 0.6), (0.9, 0.6)], pen.fg);
    pen.line(
        &[(0.14, 0.5), (0.34, 0.26), (0.56, 0.4), (0.88, 0.16)],
        pen.accent,
    );
    pen.line(&[(0.14, 0.8), (0.88, 0.8)], pen.fg);
    pen.dot((0.14, 0.8), 0.05, pen.accent);
    pen.dot((0.88, 0.8), 0.05, pen.accent);
}

fn results(pen: &Pen) {
    pen.line(
        &[(0.12, 0.3), (0.34, 0.33), (0.56, 0.44), (0.72, 0.6)],
        pen.fg,
    );
    pen.line(
        &[(0.12, 0.54), (0.32, 0.57), (0.5, 0.66), (0.6, 0.76)],
        pen.fg,
    );
    pen.line(&[(0.12, 0.3), (0.12, 0.54)], pen.fg);
    pen.closed(
        &[(0.8, 0.14), (0.92, 0.14), (0.92, 0.86), (0.8, 0.86)],
        pen.accent,
    );
    for y in [0.32, 0.5, 0.68] {
        pen.line(&[(0.8, y), (0.92, y)], pen.accent);
    }
}

fn edit(pen: &Pen) {
    bent_beam(pen, pen.fg);
    pen.line(
        &[(0.5, 0.3), (0.82, 0.08), (0.9, 0.18), (0.58, 0.4)],
        pen.accent,
    );
}

/// An element and the tick of a check.
fn quality(pen: &Pen) {
    pen.closed(&[(0.12, 0.82), (0.5, 0.14), (0.88, 0.82)], pen.fg);
    pen.line(&[(0.36, 0.6), (0.47, 0.72), (0.68, 0.44)], pen.accent);
}

/// The block of the loads, below what acts on it.
fn block(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.6), (0.88, 0.6), (0.88, 0.86), (0.12, 0.86)],
        pen.fg,
    );
}

/// A face held in one direction and pushed along another.
fn displacement(pen: &Pen) {
    pen.closed(&[(0.4, 0.26), (0.9, 0.26), (0.9, 0.7), (0.4, 0.7)], pen.fg);
    pen.line(&[(0.4, 0.14), (0.4, 0.82)], pen.accent);
    pen.arrow((0.08, 0.48), (0.36, 0.48), pen.accent);
    pen.dashed(&[(0.52, 0.88), (0.9, 0.88)], pen.fg);
}

fn elastic(pen: &Pen) {
    pen.closed(
        &[(0.12, 0.14), (0.88, 0.14), (0.88, 0.4), (0.12, 0.4)],
        pen.fg,
    );
    for x in [0.3, 0.7] {
        let spring = [
            (x, 0.4),
            (x + 0.09, 0.48),
            (x - 0.09, 0.58),
            (x + 0.09, 0.68),
            (x, 0.78),
        ];
        pen.line(&spring, pen.accent);
    }
    pen.line(&[(0.12, 0.8), (0.88, 0.8)], pen.fg);
}

/// A piece with a hole, cut out of a larger body.
fn cut_held(pen: &Pen) {
    pen.dashed(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)], pen.fg);
    pen.closed(
        &[(0.28, 0.28), (0.72, 0.28), (0.72, 0.72), (0.28, 0.72)],
        pen.accent,
    );
    pen.dot((0.5, 0.5), 0.08, pen.fg);
}

/// A force at a point away from the block, tied to its face.
fn remote(pen: &Pen) {
    block(pen);
    for x in [0.2, 0.5, 0.8] {
        pen.dashed(&[(0.5, 0.3), (x, 0.6)], pen.fg);
    }
    pen.dot((0.5, 0.3), 0.05, pen.accent);
    pen.arrow((0.9, 0.12), (0.56, 0.28), pen.accent);
}

fn bearing(pen: &Pen) {
    pen.circle((0.5, 0.52), 0.34, pen.fg);
    for (x, y) in [(0.28, 0.7), (0.5, 0.8), (0.72, 0.7)] {
        pen.arrow((0.5, 0.42), (x, y), pen.accent);
    }
}

/// A vessel, its level and the pressure that grows with the depth.
fn liquid(pen: &Pen) {
    pen.line(
        &[(0.16, 0.14), (0.16, 0.86), (0.84, 0.86), (0.84, 0.14)],
        pen.fg,
    );
    pen.line(&[(0.16, 0.3), (0.84, 0.3)], pen.accent);
    for (y, from) in [(0.46, 0.62), (0.6, 0.5), (0.74, 0.38)] {
        pen.arrow((from, y), (0.82, y), pen.accent);
    }
}

fn acceleration(pen: &Pen) {
    pen.closed(&[(0.2, 0.12), (0.8, 0.12), (0.8, 0.5), (0.2, 0.5)], pen.fg);
    pen.dot((0.5, 0.31), 0.05, pen.accent);
    pen.arrow((0.5, 0.31), (0.5, 0.9), pen.accent);
}

fn rotation(pen: &Pen) {
    let around = |a: f32| (0.5 + 0.34 * a.cos(), 0.52 - 0.34 * a.sin());
    let arc: Vec<(f32, f32)> = (0..=12).map(|i| around(0.4 + 0.38 * i as f32)).collect();
    pen.circle((0.5, 0.52), 0.14, pen.fg);
    pen.line(&arc, pen.accent);
    pen.arrow(around(4.9), around(5.5), pen.accent);
}

/// A thermometer.
fn temperature(pen: &Pen) {
    pen.line(
        &[(0.42, 0.62), (0.42, 0.14), (0.58, 0.14), (0.58, 0.62)],
        pen.fg,
    );
    pen.circle((0.5, 0.74), 0.14, pen.fg);
    pen.dot((0.5, 0.74), 0.07, pen.accent);
    pen.line(&[(0.5, 0.74), (0.5, 0.34)], pen.accent);
}

/// Two bent beams added up.
fn case_combined(pen: &Pen) {
    for y in [0.14, 0.38] {
        let beam = [(0.1, y), (0.34, y + 0.03), (0.58, y + 0.14)];
        pen.line(&beam, pen.fg);
    }
    pen.line(&[(0.78, 0.2), (0.78, 0.44)], pen.accent);
    pen.line(&[(0.66, 0.32), (0.9, 0.32)], pen.accent);
    pen.line(&[(0.1, 0.66), (0.4, 0.7), (0.88, 0.9)], pen.accent);
}

fn rect(pen: &Pen, (x0, y0): Pt, (x1, y1): Pt, color: Color32) {
    pen.closed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], color);
}

/// Two plates on each other.
fn plates(pen: &Pen) {
    rect(pen, (0.1, 0.24), (0.7, 0.48), pen.fg);
    rect(pen, (0.3, 0.52), (0.9, 0.76), pen.fg);
}

/// A plate and a block apart, one of them chosen.
fn bodies(pen: &Pen) {
    rect(pen, (0.1, 0.6), (0.9, 0.84), pen.fg);
    rect(pen, (0.3, 0.16), (0.7, 0.46), pen.accent);
}

/// The plates with the line they touch along.
fn connection(pen: &Pen) {
    plates(pen);
    pen.line(&[(0.3, 0.5), (0.7, 0.5)], pen.accent);
}

/// The plates under a magnifying glass.
fn find_connections(pen: &Pen) {
    plates(pen);
    pen.circle((0.5, 0.5), 0.2, pen.accent);
    pen.line(&[(0.64, 0.64), (0.86, 0.9)], pen.accent);
}

/// The two plates with a tick.
fn contact_check(pen: &Pen) {
    plates(pen);
    pen.line(&[(0.34, 0.5), (0.48, 0.64), (0.76, 0.32)], pen.accent);
}

/// The bent beam with a tick.
fn solution_quality(pen: &Pen) {
    bent_beam(pen, pen.fg);
    pen.line(&[(0.4, 0.72), (0.54, 0.86), (0.84, 0.5)], pen.accent);
}

/// A sheet with a bent beam and two lines of a calculation.
fn hand_calculation(pen: &Pen) {
    rect(pen, (0.14, 0.1), (0.86, 0.9), pen.fg);
    pen.line(&[(0.26, 0.28), (0.5, 0.31), (0.74, 0.42)], pen.fg);
    pen.line(&[(0.26, 0.58), (0.74, 0.58)], pen.accent);
    pen.line(&[(0.26, 0.74), (0.56, 0.74)], pen.accent);
}

/// A result over the designs, one of them chosen.
fn vary(pen: &Pen) {
    pen.line(&[(0.14, 0.12), (0.14, 0.86), (0.9, 0.86)], pen.fg);
    let designs = [(0.28, 0.28), (0.46, 0.52), (0.64, 0.66), (0.82, 0.72)];
    pen.line(&designs, pen.fg);
    pen.circle(designs[1], 0.09, pen.accent);
}

/// A plate with a pattern of faces taken together.
fn face_group(pen: &Pen) {
    rect(pen, (0.1, 0.14), (0.9, 0.86), pen.fg);
    for (x, y) in [(0.3, 0.34), (0.7, 0.34), (0.3, 0.66), (0.7, 0.66)] {
        pen.circle((x, y), 0.09, pen.accent);
    }
}

/// A table with one row marked.
fn all_items(pen: &Pen) {
    rect(pen, (0.1, 0.14), (0.9, 0.86), pen.fg);
    pen.line(&[(0.1, 0.38), (0.9, 0.38)], pen.fg);
    pen.line(&[(0.1, 0.62), (0.9, 0.62)], pen.fg);
    pen.line(&[(0.38, 0.14), (0.38, 0.86)], pen.fg);
    pen.line(&[(0.48, 0.5), (0.8, 0.5)], pen.accent);
}

/// Half a plate at its plane.
fn half_model(pen: &Pen) {
    rect(pen, (0.1, 0.28), (0.5, 0.72), pen.fg);
    pen.line(&[(0.5, 0.1), (0.5, 0.9)], pen.accent);
    pen.line(&[(0.62, 0.28), (0.72, 0.28)], pen.fg);
    pen.line(&[(0.8, 0.28), (0.9, 0.28), (0.9, 0.38)], pen.fg);
    pen.line(&[(0.62, 0.72), (0.72, 0.72)], pen.fg);
    pen.line(&[(0.8, 0.72), (0.9, 0.72), (0.9, 0.62)], pen.fg);
}

/// One box that leads to the next.
fn study_from(pen: &Pen) {
    let frame = |(x0, y0): Pt, (x1, y1): Pt, color| {
        pen.closed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], color);
    };
    frame((0.08, 0.14), (0.44, 0.44), pen.fg);
    frame((0.56, 0.58), (0.92, 0.88), pen.accent);
    pen.line(&[(0.26, 0.44), (0.26, 0.73)], pen.fg);
    pen.arrow((0.26, 0.73), (0.54, 0.73), pen.fg);
}

/// A pressed column that gives way sideways, the straight one dashed.
fn case_buckling(pen: &Pen) {
    pen.line(&[(0.24, 0.9), (0.76, 0.9)], pen.fg);
    pen.dashed(&[(0.42, 0.88), (0.42, 0.34)], pen.fg);
    let bent: Vec<Pt> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            let side = 0.28 * (t * std::f32::consts::PI).sin();
            (0.42 + side, 0.88 - 0.54 * t)
        })
        .collect();
    pen.line(&bent, pen.accent);
    pen.arrow((0.42, 0.06), (0.42, 0.3), pen.fg);
}
