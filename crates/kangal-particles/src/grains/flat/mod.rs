// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grains with flat faces and sharp edges: how two of them, or one and a
//! wall, overlap, and the push that follows from the volume they share
//! (docs/design/bulk-grains-in-depth.md). The search by axes that part two
//! bodies: S. Gottschalk et al., SIGGRAPH 1996; the cutting of polygons:
//! I. E. Sutherland, G. W. Hodgman, Commun. ACM 17 (1974).

mod shared;
mod solid;

pub(super) use shared::{between, on_wall, Patch, Placed};
pub use solid::Solid;

use super::law::{Law, Meeting, Memory, Push};
use glam::DVec3;

/// What an overlap does in a step of `dt`. `across` is the size of the body,
/// m: the push by area is the stiffness times the depth by it. In `m` the
/// depth and the radius are of no matter.
pub(super) fn push(
    law: &Law,
    m: &Meeting,
    patch: &Patch,
    across: f64,
    memory: &mut Memory,
    dt: f64,
) -> Push {
    let stiff = law.young() / across;
    let away = m.speed.dot(m.normal);
    let spring = stiff * patch.volume;
    let damper = 2.0 * law.damping() * (m.mass * stiff * patch.area).sqrt();
    // It never pulls: a face that leaves is not held.
    let press = (spring - damper * away).max(0.0);
    let along = law.held_along(m, stiff * patch.area * law.slant(), press, memory, dt);
    let square = (spring - press) * away * dt;
    let held = 0.5 * stiff * patch.volume * patch.depth;
    memory.add(away, square, along.lost, held + along.held);
    Push {
        force: m.normal * press + along.pull,
        moment: DVec3::ZERO,
        press,
        rubs: along.rubs,
        half: 0.0,
        lost: [square, along.lost, 0.0],
        held: held + along.held,
    }
}
