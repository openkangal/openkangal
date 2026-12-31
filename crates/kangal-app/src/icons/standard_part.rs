// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the commands of the standard library.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("standard_part", standard_part);
    r.icon("asm_standard_parts", standard_part);
}

/// A hexagon screw from the side: head (body colour), shank with its thread
/// (accent).
fn standard_part(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let head = [(0.2, 0.1), (0.8, 0.1), (0.8, 0.34), (0.2, 0.34), (0.2, 0.1)];
    pen.line(&head, fg);
    pen.line(&[(0.38, 0.1), (0.38, 0.34)], fg);
    pen.line(&[(0.62, 0.1), (0.62, 0.34)], fg);
    let shank = [
        (0.36, 0.34),
        (0.36, 0.86),
        (0.42, 0.92),
        (0.58, 0.92),
        (0.64, 0.86),
        (0.64, 0.34),
    ];
    pen.line(&shank, accent);
    for y in [0.5, 0.62, 0.74] {
        pen.line(&[(0.36, y + 0.05), (0.64, y)], accent);
    }
}
