// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icon of the commands of module `bladed_wheel` (`kangal_commands::modules::bladed_wheel`).

use super::*;
use std::f32::consts::TAU;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("bladed_wheel", bladed_wheel);
    r.icon("stages", stages);
    r.icon("volute", volute);
}

fn bladed_wheel(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A wheel seen from the front: rim and hub (body colour), six blades
    // swept back between them (accent).
    let c = (0.5, 0.5);
    pen.circle(c, 0.44, fg);
    pen.circle(c, 0.13, fg);
    for k in 0..6 {
        let a = TAU * k as f32 / 6.0;
        let blade: Vec<Pt> = (0..=5)
            .map(|i| {
                let t = i as f32 / 5.0;
                Pen::polar(c, 0.13 + 0.31 * t, a + 0.75 * t * t)
            })
            .collect();
        pen.line(&blade, accent);
    }
}

fn volute(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // The inlet (body colour), the spiral around it and the outlet that runs
    // off along the tangent (accent).
    let c = (0.44, 0.56);
    pen.circle(c, 0.16, fg);
    let mut wall: Vec<Pt> = (0..=30)
        .map(|i| {
            let t = i as f32 / 30.0;
            Pen::polar(c, 0.22 + 0.16 * t, TAU * t)
        })
        .collect();
    wall.push((0.82, 0.06));
    pen.line(&wall, accent);
    pen.line(&[(0.66, 0.56), (0.66, 0.06), (0.82, 0.06)], accent);
}

fn stages(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // An engine from the side: the shaft (body colour) with the compressor
    // wheel in front and the turbine behind (accent).
    pen.line(&[(0.06, 0.5), (0.94, 0.5)], fg);
    let mirrored = |points: &[Pt]| {
        for side in [1.0, -1.0] {
            let half: Vec<Pt> = points
                .iter()
                .map(|(x, y)| (*x, 0.5 + side * (y - 0.5)))
                .collect();
            pen.line(&half, accent);
        }
    };
    mirrored(&[
        (0.12, 0.6),
        (0.24, 0.68),
        (0.32, 0.9),
        (0.38, 0.9),
        (0.38, 0.5),
    ]);
    mirrored(&[(0.62, 0.5), (0.62, 0.78), (0.68, 0.78), (0.68, 0.5)]);
    mirrored(&[(0.78, 0.5), (0.78, 0.82), (0.86, 0.82), (0.86, 0.5)]);
}
