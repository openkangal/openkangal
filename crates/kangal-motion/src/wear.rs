// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a pin loses while it turns under its load: a depth in proportion to
//! the pressure and the way it slides (J. F. Archard 1953;
//! docs/design/motion.md, "Play").

use crate::Outcome;

/// The wear of a pin over a motion.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Worn {
    /// How far its surface slid.
    pub way: f64,
    /// How deep it is worn, all around alike.
    pub depth: f64,
}

/// The wear of the pin of joint `j`, `length` long and `radius` thick, over
/// the kept moments of `ran`. `wears`: volume per force and way.
pub fn pin_wears(ran: &Outcome, j: usize, [radius, length]: [f64; 2], wears: f64) -> Worn {
    let mut out = Worn::default();
    for w in ran.moments.windows(2) {
        let [a, b] = [&w[0], &w[1]].map(|m| {
            let now = &m.joints[j];
            let turning = now.speeds[0].abs();
            [turning, turning * now.force.truncate().length()]
        });
        let time = w[1].time - w[0].time;
        out.way += 0.5 * time * (a[0] + b[0]) * radius;
        // The way of the rim over its own length: the radius leaves.
        let turned = 0.5 * time * (a[1] + b[1]) / std::f64::consts::TAU;
        out.depth += wears * turned / length;
    }
    out
}
