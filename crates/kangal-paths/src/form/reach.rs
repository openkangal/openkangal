// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a cutter must stand out of its holder for a path (docs/design/
//! tool-paths-forms.md, "Out of the holder"). This file stands alone.

use super::cutter::Cutter;
use super::skin::Skin;
use crate::moves::{plain, seen_from_above, Move};
use glam::{DVec2, DVec3};

/// The least the tip must be below a holder of `radius` that keeps `gap` from the
/// part, along the cutting moves; 0 where the holder is over nothing.
pub fn out_of_holder(moves: &[Move], skin: &Skin, radius: f64, gap: f64) -> f64 {
    let end = Cutter {
        flat: radius + gap,
        round: 0.0,
    };
    let step = (0.05 * radius).clamp(0.05, 1.0);
    let mut out = 0.0f64;
    let mut at: Option<DVec3> = None;
    for m in plain(moves) {
        let was = at.unwrap_or_else(|| m.end(DVec3::ZERO));
        let Some(way) = seen_from_above(&m, was) else {
            continue;
        };
        let to = m.end(was);
        at = Some(to);
        // Rapid moves are above the part, or straight up out of a cut.
        if matches!(m, Move::Rapid(_)) {
            continue;
        }
        let n = (way.length() / step).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let z = was.z + (to.z - was.z) * t;
            // What is known already asks for more than the whole part can.
            if skin.hi.z + gap - z <= out {
                continue;
            }
            let p: DVec2 = way.at(t);
            if let Some(rest) = skin.rest(p, &end) {
                out = out.max(rest.tip + gap - z);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step 30 high at x 0; the tip runs beside it on the ground.
    #[test]
    fn a_holder_beside_a_step_keeps_over_it() {
        let c = |x: f64, y: f64| DVec3::new(x, y, 30.0);
        let [a, b, e, f] = [c(-20.0, 0.0), c(0.0, 0.0), c(0.0, 50.0), c(-20.0, 50.0)];
        let skin = Skin::new([[a, b, e], [a, e, f]]);
        let way = |x: f64| {
            let line = |y: f64| Move::Line {
                to: DVec3::new(x, y, 4.0),
                feed: 100.0,
            };
            [line(10.0), line(40.0)]
        };
        assert_eq!(out_of_holder(&way(5.0), &skin, 20.0, 1.0), 27.0);
        assert_eq!(out_of_holder(&way(22.0), &skin, 20.0, 1.0), 0.0);
    }
}
