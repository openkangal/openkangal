// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icon of Frame.

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("bar_frame", bar_frame);
}

/// A gate of bars with mitres (body colour) and a bar across it (accent).
fn bar_frame(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let ring = |a: f32, b: f32| [(a, a), (b, a), (b, b), (a, b), (a, a)];
    pen.line(&ring(0.1, 0.9), fg);
    pen.line(&ring(0.26, 0.74), fg);
    for (x, y, u, v) in [
        (0.1, 0.1, 0.26, 0.26),
        (0.9, 0.1, 0.74, 0.26),
        (0.9, 0.9, 0.74, 0.74),
        (0.1, 0.9, 0.26, 0.74),
    ] {
        pen.line(&[(x, y), (u, v)], fg);
    }
    pen.line(&[(0.26, 0.44), (0.74, 0.44)], accent);
    pen.line(&[(0.26, 0.56), (0.74, 0.56)], accent);
}
