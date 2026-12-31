// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `part_pattern` (`kangal_commands::modules::part_pattern`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("part_mirror", part_mirror);
    r.icon("rect_pattern", rect_pattern);
    r.icon("circ_pattern", circ_pattern);
    r.icon("user_pattern", user_pattern);
    r.icon("explode_pattern", explode_pattern);
}

/// Mirror and patterns: the original in the foreground colour, the copies in
/// the accent.
fn part_mirror(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A dash-dot mirror line, the body kept on one side and its
    // image on the other, an arc over the line from one to the other.
    axis_line(pen, 0.5, 0.3, 0.96, fg);
    block(pen, (0.04, 0.5), 0.3, fg, true);
    block(pen, (0.62, 0.5), 0.3, accent, true);
    pen.arc_arrow((0.5, 0.42), 0.3, 160.0, 20.0, accent);
}

fn rect_pattern(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Three by two squares: the original and its copies in rows.
    for j in 0..2 {
        for i in 0..3 {
            let (x, y) = (0.08 + 0.3 * i as f32, 0.2 + 0.36 * j as f32);
            let square = [(x, y), (x + 0.22, y), (x + 0.22, y + 0.22), (x, y + 0.22)];
            if i == 0 && j == 0 {
                pen.fill(&square, fg.gamma_multiply(0.5));
                pen.closed(&square, fg);
            } else {
                pen.closed(&square, accent);
            }
        }
    }
}

fn circ_pattern(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // Six holes on a circle about a centre: the first is the original.
    pen.circle((0.5, 0.5), 0.34, fg.gamma_multiply(0.5));
    pen.dot((0.5, 0.5), 0.05, fg);
    for k in 0..6 {
        let c = Pen::polar((0.5, 0.5), 0.34, std::f32::consts::TAU * k as f32 / 6.0);
        if k == 0 {
            pen.dot(c, 0.1, fg);
        } else {
            pen.circle(c, 0.1, accent);
        }
    }
}

fn user_pattern(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The original and copies at scattered points.
    let square = |x: f32, y: f32| [(x, y), (x + 0.2, y), (x + 0.2, y + 0.2), (x, y + 0.2)];
    pen.fill(&square(0.08, 0.68), fg.gamma_multiply(0.5));
    pen.closed(&square(0.08, 0.68), fg);
    for (x, y) in [(0.44, 0.52), (0.18, 0.18), (0.7, 0.1), (0.72, 0.7)] {
        pen.closed(&square(x, y), accent);
        pen.dot((x + 0.1, y + 0.1), 0.035, accent);
    }
}

fn explode_pattern(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A block in the middle, others going away from it to the corners.
    block(pen, (0.36, 0.36), 0.28, fg, true);
    for (x, y) in [(0.04, 0.04), (0.76, 0.04), (0.04, 0.76), (0.76, 0.76)] {
        block(pen, (x, y), 0.2, accent, true);
    }
}
