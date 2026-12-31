// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the studies of heat and their loads
//! (`kangal_cmd_analysis::modules::study_heat`). The part is drawn in the
//! foreground colour, what the command adds in the accent colour.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("ana_case_heat", case_heat);
    r.icon("ana_case_heat_time", case_heat_time);
    r.icon("ana_fixed_temperature", fixed_temperature);
    r.icon("ana_convection", convection);
    r.icon("ana_blown_surface", blown_surface);
    r.icon("ana_turning_surface", turning_surface);
    r.icon("ana_cooled_wall", cooled_wall);
    r.icon("ana_film_by_temperature", film_by_temperature);
    r.icon("ana_channel_stream", channel_stream);
    r.icon("ana_wall_layers", wall_layers);
    r.icon("ana_regulated_heat", regulated_heat);
    r.icon("ana_rubbing_faces", rubbing_faces);
    r.icon("ana_cooling_item", cooling_item);
    r.icon("ana_part_by_resistances", part_by_resistances);
    r.icon("ana_boiling_wall", boiling_wall);
    r.icon("ana_heat_flow", heat_flow);
    r.icon("ana_radiation", radiation);
    r.icon("ana_heat_source", heat_source);
    r.icon("ana_friction_heat", friction_heat);
    r.icon("ana_heat_symmetry", heat_symmetry);
    r.icon("ana_moving_heat", moving_heat);
    r.icon("ana_voltage", voltage);
    r.icon("ana_electric_current", current);
    r.icon("ana_seebeck_values", seebeck);
}

/// Two legs between a cold and a warm plate, and the heat that goes along.
fn seebeck(pen: &Pen) {
    frame(pen, (0.1, 0.12), (0.9, 0.24), pen.fg);
    frame(pen, (0.1, 0.76), (0.9, 0.88), pen.fg);
    frame(pen, (0.22, 0.24), (0.38, 0.76), pen.accent);
    frame(pen, (0.62, 0.24), (0.78, 0.76), pen.accent);
    pen.arrow((0.5, 0.32), (0.5, 0.68), pen.accent);
}

fn frame(pen: &Pen, (x0, y0): Pt, (x1, y1): Pt, color: Color32) {
    pen.closed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], color);
}

/// A rising wave of warmth from `x`, `y` upwards.
fn wave(pen: &Pen, x: f32, y: f32, height: f32, color: Color32) {
    let points: Vec<Pt> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            let side = 0.05 * (t * std::f32::consts::TAU).sin();
            (x + side, y - height * t)
        })
        .collect();
    pen.line(&points, color);
}

/// A block with warmth rising from it.
fn case_heat(pen: &Pen) {
    frame(pen, (0.14, 0.6), (0.86, 0.86), pen.fg);
    for x in [0.3, 0.5, 0.7] {
        wave(pen, x, 0.5, 0.36, pen.accent);
    }
}

/// The same with a clock.
fn case_heat_time(pen: &Pen) {
    frame(pen, (0.08, 0.62), (0.56, 0.86), pen.fg);
    for x in [0.2, 0.42] {
        wave(pen, x, 0.52, 0.34, pen.accent);
    }
    pen.circle((0.74, 0.34), 0.2, pen.fg);
    pen.line(&[(0.74, 0.2), (0.74, 0.34), (0.84, 0.4)], pen.accent);
}

/// A thermometer on a held face.
fn fixed_temperature(pen: &Pen) {
    pen.line(&[(0.14, 0.12), (0.14, 0.88)], pen.fg);
    for y in [0.24, 0.44, 0.64, 0.84] {
        pen.line(&[(0.14, y), (0.04, y + 0.08)], pen.fg);
    }
    pen.line(
        &[(0.5, 0.6), (0.5, 0.16), (0.64, 0.16), (0.64, 0.6)],
        pen.fg,
    );
    pen.circle((0.57, 0.72), 0.13, pen.fg);
    pen.dot((0.57, 0.72), 0.07, pen.accent);
    pen.line(&[(0.57, 0.72), (0.57, 0.36)], pen.accent);
    pen.line(&[(0.14, 0.5), (0.4, 0.5)], pen.accent);
}

/// Air that passes a wall.
fn convection(pen: &Pen) {
    pen.line(&[(0.1, 0.86), (0.9, 0.86)], pen.fg);
    pen.line(&[(0.1, 0.74), (0.9, 0.74)], pen.fg);
    for y in [0.2, 0.4, 0.6] {
        let bend: Vec<Pt> = (0..=10)
            .map(|i| {
                let t = i as f32 / 10.0;
                let up = 0.05 * (t * std::f32::consts::TAU).sin();
                (0.12 + 0.6 * t, y - up)
            })
            .collect();
        pen.line(&bend, pen.accent);
        pen.arrow((0.7, y), (0.9, y), pen.accent);
    }
}

/// Arrows into a face.
fn heat_flow(pen: &Pen) {
    frame(pen, (0.52, 0.14), (0.88, 0.86), pen.fg);
    for y in [0.28, 0.5, 0.72] {
        let half = [(0.06, y), (0.14, y - 0.05), (0.22, y + 0.05), (0.3, y)];
        pen.line(&half, pen.accent);
        pen.arrow((0.3, y), (0.5, y), pen.accent);
    }
}

/// Rays from a hot corner.
fn radiation(pen: &Pen) {
    pen.circle((0.24, 0.76), 0.14, pen.fg);
    for angle in [0.0f32, 0.4, 0.8, 1.2, 1.57] {
        let at = |r: f32| (0.24 + r * angle.cos(), 0.76 - r * angle.sin());
        pen.arrow(at(0.24), at(0.62), pen.accent);
    }
}

/// A coil inside a block.
fn heat_source(pen: &Pen) {
    frame(pen, (0.1, 0.2), (0.9, 0.8), pen.fg);
    let coil = [
        (0.2, 0.5),
        (0.28, 0.34),
        (0.38, 0.66),
        (0.5, 0.34),
        (0.62, 0.66),
        (0.72, 0.34),
        (0.8, 0.5),
    ];
    pen.line(&coil, pen.accent);
}

/// A half room and its image, with a plane between them.
fn heat_symmetry(pen: &Pen) {
    pen.line(&[(0.5, 0.06), (0.5, 0.94)], pen.accent);
    pen.line(
        &[(0.44, 0.24), (0.14, 0.24), (0.14, 0.76), (0.44, 0.76)],
        pen.fg,
    );
    pen.line(
        &[(0.56, 0.24), (0.86, 0.24), (0.86, 0.76), (0.56, 0.76)],
        pen.fg,
    );
    wave(pen, 0.3, 0.64, 0.28, pen.accent);
    wave(pen, 0.7, 0.64, 0.28, pen.accent);
}

/// Two blocks that slide on each other, warm between them.
fn friction_heat(pen: &Pen) {
    frame(pen, (0.2, 0.18), (0.9, 0.44), pen.fg);
    frame(pen, (0.1, 0.56), (0.8, 0.82), pen.fg);
    pen.line(
        &[
            (0.2, 0.5),
            (0.32, 0.46),
            (0.44, 0.54),
            (0.56, 0.46),
            (0.68, 0.54),
            (0.8, 0.5),
        ],
        pen.accent,
    );
    pen.arrow((0.4, 0.31), (0.7, 0.31), pen.fg);
}

/// A flame over a plate, and where it goes.
fn moving_heat(pen: &Pen) {
    frame(pen, (0.08, 0.7), (0.92, 0.86), pen.fg);
    pen.line(
        &[
            (0.24, 0.12),
            (0.36, 0.12),
            (0.33, 0.36),
            (0.27, 0.36),
            (0.24, 0.12),
        ],
        pen.fg,
    );
    pen.line(
        &[(0.27, 0.36), (0.2, 0.68), (0.4, 0.68), (0.33, 0.36)],
        pen.accent,
    );
    pen.arrow((0.48, 0.5), (0.86, 0.5), pen.accent);
}

/// A plate between plus and minus.
fn voltage(pen: &Pen) {
    frame(pen, (0.34, 0.3), (0.66, 0.7), pen.fg);
    pen.line(&[(0.08, 0.5), (0.24, 0.5)], pen.accent);
    pen.line(&[(0.16, 0.42), (0.16, 0.58)], pen.accent);
    pen.line(&[(0.76, 0.5), (0.92, 0.5)], pen.accent);
}

/// A bolt of lightning into a bar.
fn current(pen: &Pen) {
    frame(pen, (0.12, 0.62), (0.88, 0.84), pen.fg);
    pen.line(
        &[(0.56, 0.1), (0.4, 0.34), (0.58, 0.34), (0.44, 0.6)],
        pen.accent,
    );
    pen.arrow((0.24, 0.73), (0.76, 0.73), pen.accent);
}

/// A plate with a stream along it.
fn blown_surface(pen: &Pen) {
    frame(pen, (0.1, 0.66), (0.9, 0.82), pen.fg);
    for y in [0.24, 0.44] {
        pen.arrow((0.12, y), (0.88, y), pen.accent);
    }
}

/// A disc on its shaft, the way it turns, and warmth beside it.
fn turning_surface(pen: &Pen) {
    frame(pen, (0.3, 0.14), (0.42, 0.86), pen.fg);
    pen.line(&[(0.08, 0.44), (0.3, 0.44)], pen.fg);
    pen.line(&[(0.08, 0.56), (0.3, 0.56)], pen.fg);
    for y in [0.42, 0.84] {
        wave(pen, 0.58, y, 0.26, pen.accent);
    }
    let arc: Vec<Pt> = (0..=8)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 8.0 - 0.5);
            (0.74 + 0.14 * a.cos(), 0.5 + 0.3 * a.sin())
        })
        .collect();
    pen.line(&arc, pen.accent);
    pen.line(&[(0.86, 0.72), (0.74, 0.8), (0.78, 0.66)], pen.accent);
}

/// A plate with a curve that rises over it.
fn film_by_temperature(pen: &Pen) {
    frame(pen, (0.1, 0.72), (0.9, 0.88), pen.fg);
    pen.line(&[(0.14, 0.12), (0.14, 0.6), (0.86, 0.6)], pen.fg);
    pen.line(
        &[(0.2, 0.54), (0.46, 0.48), (0.64, 0.34), (0.8, 0.12)],
        pen.accent,
    );
}

/// A bore in a block, and a stream through it that grows warmer.
fn channel_stream(pen: &Pen) {
    frame(pen, (0.08, 0.16), (0.92, 0.32), pen.fg);
    frame(pen, (0.08, 0.68), (0.92, 0.84), pen.fg);
    pen.arrow((0.12, 0.5), (0.9, 0.5), pen.accent);
    for (x, height) in [(0.36, 0.08), (0.6, 0.16)] {
        wave(pen, x, 0.64, height, pen.accent);
    }
}

/// A wall with two thin layers on it.
fn wall_layers(pen: &Pen) {
    frame(pen, (0.12, 0.14), (0.5, 0.86), pen.fg);
    frame(pen, (0.5, 0.14), (0.62, 0.86), pen.accent);
    frame(pen, (0.62, 0.14), (0.84, 0.86), pen.accent);
}

/// A heater whose warmth goes to and fro between two limits.
fn regulated_heat(pen: &Pen) {
    frame(pen, (0.12, 0.68), (0.88, 0.88), pen.fg);
    pen.line(&[(0.12, 0.2), (0.88, 0.2)], pen.fg);
    pen.line(&[(0.12, 0.52), (0.88, 0.52)], pen.fg);
    let to_and_fro = [
        (0.12, 0.6),
        (0.3, 0.2),
        (0.46, 0.52),
        (0.6, 0.2),
        (0.76, 0.52),
        (0.88, 0.28),
    ];
    pen.line(&to_and_fro, pen.accent);
}

/// A sink with its fins on a warm part.
fn cooling_item(pen: &Pen) {
    frame(pen, (0.3, 0.76), (0.7, 0.92), pen.fg);
    frame(pen, (0.1, 0.62), (0.9, 0.74), pen.accent);
    for x in [0.14, 0.32, 0.5, 0.68, 0.86] {
        pen.line(&[(x, 0.62), (x, 0.12)], pen.accent);
    }
}

/// A component on a board, with a resistance up and one down.
fn part_by_resistances(pen: &Pen) {
    pen.line(&[(0.08, 0.9), (0.92, 0.9)], pen.fg);
    frame(pen, (0.2, 0.3), (0.8, 0.74), pen.fg);
    for from in [0.1, 0.58] {
        let zigzag = [
            (0.5, from),
            (0.5, from + 0.05),
            (0.42, from + 0.09),
            (0.58, from + 0.15),
            (0.42, from + 0.21),
            (0.5, from + 0.25),
            (0.5, from + 0.3),
        ];
        pen.line(&zigzag, pen.accent);
    }
}

/// Two blocks that slide on each other, and the warmth between them.
fn rubbing_faces(pen: &Pen) {
    frame(pen, (0.1, 0.18), (0.66, 0.42), pen.fg);
    frame(pen, (0.34, 0.6), (0.9, 0.84), pen.fg);
    pen.arrow((0.7, 0.3), (0.94, 0.3), pen.accent);
    pen.arrow((0.3, 0.72), (0.06, 0.72), pen.accent);
    pen.line(&[(0.3, 0.51), (0.7, 0.51)], pen.accent);
}

/// A warm wall with bubbles that rise from it.
fn boiling_wall(pen: &Pen) {
    pen.closed(
        &[(0.08, 0.74), (0.92, 0.74), (0.92, 0.9), (0.08, 0.9)],
        pen.fg,
    );
    for (x, y, r) in [
        (0.26, 0.64, 0.06),
        (0.34, 0.36, 0.09),
        (0.56, 0.6, 0.08),
        (0.68, 0.24, 0.11),
        (0.8, 0.62, 0.06),
    ] {
        let round: Vec<Pt> = (0..=16)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 16.0;
                (x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        pen.line(&round, pen.accent);
    }
}

/// A wall with holes whose jets bend over it, under a warm stream.
fn cooled_wall(pen: &Pen) {
    for x in [0.06, 0.38, 0.7] {
        pen.line(&[(x, 0.66), (x + 0.2, 0.66)], pen.fg);
        pen.line(&[(x, 0.8), (x + 0.2, 0.8)], pen.fg);
    }
    for x in [0.32, 0.64] {
        pen.line(
            &[(x, 0.92), (x, 0.6), (x + 0.06, 0.5), (x + 0.26, 0.48)],
            pen.accent,
        );
    }
    pen.line(&[(0.08, 0.24), (0.9, 0.24)], pen.fg);
    pen.line(&[(0.78, 0.14), (0.9, 0.24), (0.78, 0.34)], pen.fg);
}
