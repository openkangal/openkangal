// SPDX-License-Identifier: AGPL-3.0-or-later
//! What passes a face between two states of the gas: the flow of mass and a
//! pressure, each from both sides (SLAU2; Kitamura & Shima 2013, "Towards shock-
//! stable and accurate hypersonic heating computations", J. Comput. Phys. 245).
//! It has no constant to choose, keeps still gas still beside a slip layer, and
//! stays sharp in slow parts of the flow.

use super::point::{Five, Point};
use super::Gas;
use glam::DVec3;

/// From `l` to `r` through `area`, which itself moves with `moves` m/s.
pub(super) fn upwind(gas: &Gas, l: &Point, r: &Point, area: DVec3, moves: DVec3) -> Five {
    let size = area.length();
    let unit = area / size;
    let (dl, dr) = (l.density(gas), r.density(gas));
    let (ul, ur) = (l.velocity - moves, r.velocity - moves);
    let (nl, nr) = (ul.dot(unit), ur.dot(unit));
    let sound = 0.5 * (l.sound(gas) + r.sound(gas));
    let (ml, mr) = (nl / sound, nr / sound);
    let speed = (0.5 * (ul.length_squared() + ur.length_squared())).sqrt();

    let mean = (dl * nl.abs() + dr * nr.abs()) / (dl + dr);
    // One where the gas flees from the face on both sides.
    let apart = -ml.clamp(-1.0, 0.0) * mr.clamp(0.0, 1.0);
    let beside = |n: f64| (1.0 - apart) * mean + apart * n.abs();
    let slow = (1.0 - (speed / sound).min(1.0)).powi(2);
    let jump = r.pressure - l.pressure;
    let mass = 0.5 * (dl * (nl + beside(nl)) + dr * (nr - beside(nr)) - slow / sound * jump);

    let (pl, pr) = (share(ml, 1.0), share(mr, -1.0));
    let pressure = 0.5 * (l.pressure + r.pressure) - 0.5 * (pl - pr) * jump
        + speed * (pl + pr - 1.0) * 0.5 * (dl + dr) * sound;

    let mass = mass * size;
    let from = if mass >= 0.0 { l } else { r };
    from.carried(gas, mass) + Five::push(pressure, area, moves.dot(area))
}

/// The part of the pressure on one side that acts on the face.
fn share(mach: f64, side: f64) -> f64 {
    if mach.abs() >= 1.0 {
        0.5 * (1.0 + side * mach.signum())
    } else {
        0.25 * (mach + side).powi(2) * (2.0 - side * mach)
    }
}
