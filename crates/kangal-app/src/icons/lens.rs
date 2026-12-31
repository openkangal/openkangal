// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icon of the command of module `lens` (`kangal_commands::modules::lens`).

use super::*;

pub(super) fn register(r: &mut IconRegistrar) {
    r.icon("lens", lens);
}

/// A gathering lens and a hollow one behind it on their axis (body colour),
/// with a ray through both (accent).
fn lens(pen: &Pen) {
    let (fg, accent) = (pen.fg, pen.accent);
    let bow = |x: f32, deep: f32| -> Vec<Pt> {
        (0..=8)
            .map(|i| {
                let t = i as f32 / 4.0 - 1.0;
                (x + deep * (1.0 - t * t), 0.5 + 0.38 * t)
            })
            .collect()
    };
    pen.line(&bow(0.3, -0.12), fg);
    pen.line(&bow(0.3, 0.12), fg);
    pen.line(&bow(0.56, 0.07), fg);
    pen.line(&bow(0.78, -0.07), fg);
    pen.line(&[(0.56, 0.12), (0.78, 0.12)], fg);
    pen.line(&[(0.56, 0.88), (0.78, 0.88)], fg);
    pen.line(
        &[(0.04, 0.3), (0.3, 0.3), (0.67, 0.42), (0.96, 0.46)],
        accent,
    );
    pen.line(&[(0.04, 0.5), (0.96, 0.5)], accent);
}
