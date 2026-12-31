// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of core module `sketch_analysis` (`kangal_commands::modules::sketch_analysis`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("sketch_analysis", sketch_analysis);
    r.icon("analyse_sketch", sketch_analysis);
}

fn sketch_analysis(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    // A profile with a gap, looked at through a magnifying glass.
    pen.line(&[(0.1, 0.5), (0.1, 0.12), (0.5, 0.12), (0.5, 0.36)], fg);
    pen.dot((0.1, 0.66), 0.06, accent);
    pen.circle((0.56, 0.58), 0.22, accent);
    pen.line(&[(0.72, 0.74), (0.92, 0.94)], accent);
}
