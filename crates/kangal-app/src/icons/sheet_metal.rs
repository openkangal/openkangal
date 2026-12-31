// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `sheet_metal`
//! (`kangal_commands::modules::sheet_metal`): simple original drawings for Sheet
//! Metal Parameters, Wall, Wall On Edge and Fold/Unfold, and the tree icon
//! of the part's Sheet Metal Parameters row.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    // The Start menu row of the tab (kangal_core::start_rows).
    r.workbench_icon("tab_sheet_metal", sm_wall_on_edge);
    r.icon("sm_parameters", sm_parameters);
    r.icon("sm_wall", sm_wall);
    r.icon("sm_wall_on_edge", sm_wall_on_edge);
    r.icon("sm_fold_unfold", sm_fold_unfold);
    r.icon("sm_flat_dxf", sm_flat_dxf);
    r.icon("sm_cutout", sm_cutout);
    r.icon("sm_corners", sm_corners);
    r.icon("sm_close", sm_close);
    r.icon("sm_joggle", sm_joggle);
    r.icon("sm_rolled", sm_rolled);
    r.icon("sm_transition", sm_transition);
    r.icon("sm_from_solid", sm_from_solid);
    r.icon("sm_stamp", sm_stamp);
    r.icon("sm_mark", sm_mark);
    r.icon("sm_outline", sm_outline);
    r.icon("sm_flange", sm_flange);
    r.icon("sm_hem", sm_hem);
    r.icon("sm_tear_drop", sm_tear_drop);
    r.icon("sm_bend_from_flat", sm_bend_from_flat);
    r.tree_icon("sm_sheet_parameters", sm_sheet_parameters);
}

/// A thin plate with its thickness marked.
fn sm_parameters(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.12, 0.52), (0.88, 0.52), (0.88, 0.66), (0.12, 0.66)],
        fg,
    );
    pen.line(&[(0.5, 0.2), (0.5, 0.48)], accent);
    pen.line(&[(0.5, 0.9), (0.5, 0.7)], accent);
}

/// A flat plate seen at an angle.
fn sm_wall(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.62), (0.62, 0.62), (0.9, 0.38), (0.38, 0.38)], fg);
    pen.line(
        &[(0.1, 0.62), (0.1, 0.7), (0.62, 0.7), (0.62, 0.62)],
        accent,
    );
}

/// An L: a plate with a wall bent up on its edge.
fn sm_wall_on_edge(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.12, 0.72), (0.66, 0.72), (0.66, 0.84), (0.12, 0.84)],
        fg,
    );
    pen.closed(
        &[(0.72, 0.14), (0.84, 0.14), (0.84, 0.72), (0.72, 0.72)],
        accent,
    );
    pen.line(&[(0.66, 0.84), (0.84, 0.72)], accent);
}

/// An L and its flat strip.
fn sm_fold_unfold(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.12, 0.14), (0.12, 0.44), (0.5, 0.44)], fg);
    pen.closed(
        &[(0.12, 0.66), (0.88, 0.66), (0.88, 0.78), (0.12, 0.78)],
        accent,
    );
}

/// A flat blank with a dashed bend line, and an arrow out of it.
fn sm_flat_dxf(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.12), (0.7, 0.12), (0.7, 0.6), (0.1, 0.6)], fg);
    for y in [0.12, 0.3, 0.48] {
        pen.line(&[(0.4, y), (0.4, y + 0.12)], accent);
    }
    pen.arrow((0.56, 0.78), (0.9, 0.78), accent);
}

/// The tree row of the part's Sheet Metal Parameters: a sheet bent round
/// its bend radius, with the thickness marked across the flat leg.
fn sm_sheet_parameters(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let (pi, down) = (std::f32::consts::PI, 1.5 * std::f32::consts::PI);
    // The sheet: an upright leg and a flat leg joined by a quarter bend,
    // outside and inside lines.
    pen.line(&[(0.14, 0.1), (0.14, 0.52)], fg);
    pen.arc((0.44, 0.52), 0.3, pi, down, fg);
    pen.line(&[(0.44, 0.82), (0.9, 0.82)], fg);
    pen.line(&[(0.28, 0.1), (0.28, 0.52)], fg);
    pen.arc((0.44, 0.52), 0.16, pi, down, fg);
    pen.line(&[(0.44, 0.68), (0.9, 0.68)], fg);
    // The thickness: two arrows meeting the flat leg from above and below.
    pen.arrow((0.74, 0.42), (0.74, 0.66), accent);
    pen.arrow((0.74, 0.98), (0.74, 0.84), accent);
    // The bend radius: from the bend's centre to its inside.
    pen.dot((0.44, 0.52), 0.035, accent);
    pen.line(&[(0.44, 0.52), (0.33, 0.63)], accent);
}

/// A plate with a round hole cut through it.
fn sm_cutout(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.72), (0.66, 0.72), (0.9, 0.3), (0.34, 0.3)], fg);
    pen.arc((0.5, 0.51), 0.13, 0.0, std::f32::consts::TAU, accent);
}

/// A plate with one rounded and one cut corner.
fn sm_corners(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let (pi, down) = (std::f32::consts::PI, 1.5 * std::f32::consts::PI);
    pen.line(&[(0.36, 0.16), (0.68, 0.16)], fg);
    pen.arc((0.36, 0.4), 0.24, pi, down, accent);
    pen.line(&[(0.68, 0.16), (0.88, 0.36)], accent);
    pen.line(&[(0.88, 0.36), (0.88, 0.84), (0.12, 0.84), (0.12, 0.4)], fg);
}

/// Two walls that meet at their corner, seen from above.
fn sm_close(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(
        &[(0.12, 0.72), (0.62, 0.72), (0.62, 0.86), (0.12, 0.86)],
        fg,
    );
    pen.closed(
        &[(0.72, 0.12), (0.86, 0.12), (0.86, 0.62), (0.72, 0.62)],
        fg,
    );
    pen.line(&[(0.62, 0.72), (0.7, 0.72), (0.7, 0.62)], accent);
    pen.line(&[(0.62, 0.86), (0.86, 0.86), (0.86, 0.62)], accent);
}

/// A sheet rolled round, its slit above.
fn sm_rolled(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let round = |r: f32| -> Vec<(f32, f32)> {
        let at = |k: i32| {
            let a = (-70.0 + 20.0 * k as f32).to_radians();
            (0.5 + r * a.cos(), 0.52 + r * a.sin())
        };
        (0..=16).map(at).collect()
    };
    pen.line(&round(0.4), fg);
    pen.line(&round(0.28), fg);
    pen.line(&[(0.64, 0.14), (0.6, 0.26)], accent);
    pen.line(&[(0.36, 0.14), (0.4, 0.26)], accent);
}

/// A square below, a smaller ring above, and the folds between.
fn sm_transition(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.08, 0.78), (0.4, 0.62), (0.92, 0.72), (0.6, 0.92)], fg);
    let ring = [(0.34, 0.2), (0.5, 0.13), (0.66, 0.2), (0.5, 0.27)];
    pen.closed(&ring, fg);
    pen.line(&[(0.08, 0.78), (0.34, 0.2)], accent);
    pen.line(&[(0.6, 0.92), (0.5, 0.27)], accent);
    pen.line(&[(0.92, 0.72), (0.66, 0.2)], accent);
}

/// A thin box above, an arrow, and its flat cross below.
fn sm_from_solid(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.1, 0.1), (0.1, 0.42), (0.46, 0.42), (0.46, 0.1)], fg);
    pen.line(&[(0.18, 0.1), (0.18, 0.34), (0.38, 0.34), (0.38, 0.1)], fg);
    pen.arrow((0.54, 0.28), (0.7, 0.46), accent);
    let cross = [
        (0.64, 0.54),
        (0.78, 0.54),
        (0.78, 0.66),
        (0.92, 0.66),
        (0.92, 0.8),
        (0.78, 0.8),
        (0.78, 0.92),
        (0.64, 0.92),
        (0.64, 0.8),
        (0.5, 0.8),
        (0.5, 0.66),
        (0.64, 0.66),
    ];
    pen.closed(&cross, accent);
}

/// A sheet pressed up in its middle, with the punch below.
fn sm_stamp(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.06, 0.5), (0.24, 0.5)], fg);
    pen.line(&[(0.76, 0.5), (0.94, 0.5)], fg);
    let raised = [(0.24, 0.5), (0.36, 0.26), (0.64, 0.26), (0.76, 0.5)];
    pen.line(&raised, accent);
    pen.arrow((0.5, 0.9), (0.5, 0.44), accent);
}

/// A plate with a line and a letter on it.
fn sm_mark(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.16), (0.9, 0.16), (0.9, 0.84), (0.1, 0.84)], fg);
    pen.line(&[(0.26, 0.58), (0.38, 0.28), (0.5, 0.58)], accent);
    pen.line(&[(0.31, 0.47), (0.45, 0.47)], accent);
    pen.line(&[(0.26, 0.71), (0.74, 0.71)], accent);
}

/// A sheet that goes on a step higher.
fn sm_joggle(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.line(&[(0.08, 0.7), (0.38, 0.7)], fg);
    pen.line(&[(0.38, 0.7), (0.62, 0.4)], accent);
    pen.line(&[(0.62, 0.4), (0.92, 0.4)], fg);
}

/// A plate with a bent edge below and slanted ends.
fn sm_outline(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.12, 0.7), (0.88, 0.7), (0.88, 0.84), (0.12, 0.84)], fg);
    pen.closed(
        &[(0.12, 0.7), (0.32, 0.16), (0.68, 0.16), (0.88, 0.7)],
        accent,
    );
}

/// A plate whose edge turns up into a short flange.
fn sm_flange(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let quarter = std::f32::consts::FRAC_PI_2;
    pen.line(&[(0.1, 0.78), (0.6, 0.78)], fg);
    pen.arc((0.6, 0.56), 0.22, 0.0, quarter, accent);
    pen.line(&[(0.82, 0.56), (0.82, 0.18)], accent);
}

/// A sheet folded back on itself.
fn sm_hem(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let quarter = std::f32::consts::FRAC_PI_2;
    pen.line(&[(0.1, 0.72), (0.68, 0.72)], fg);
    pen.arc((0.68, 0.56), 0.16, -quarter, quarter, accent);
    pen.line(&[(0.68, 0.4), (0.3, 0.4)], accent);
}

/// A fold past 180 degrees whose end comes down to the sheet.
fn sm_tear_drop(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let quarter = std::f32::consts::FRAC_PI_2;
    pen.line(&[(0.1, 0.76), (0.66, 0.76)], fg);
    pen.arc((0.66, 0.54), 0.22, -quarter, quarter, accent);
    pen.line(&[(0.66, 0.32), (0.28, 0.72)], accent);
}

/// A flat sheet with a dashed bend line.
fn sm_bend_from_flat(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    pen.closed(&[(0.1, 0.72), (0.66, 0.72), (0.9, 0.3), (0.34, 0.3)], fg);
    pen.line(&[(0.6, 0.3), (0.52, 0.44)], accent);
    pen.line(&[(0.48, 0.51), (0.4, 0.65)], accent);
}
