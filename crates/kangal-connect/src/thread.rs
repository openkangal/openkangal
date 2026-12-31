// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pin and a hole on one axis that would share a volume if they were plain:
//! a screw in its thread (docs/design/connections.md, "Contacts"). Its turns
//! lie in those of the nut; the bolt holds the two together, and the contact
//! of the flanks, minutes of work on cut threads, says nothing beside it.

use crate::body::Body;
use crate::round::{off_axis, Round};
use glam::DVec3;
use kangal_geom::brep::FaceId;

/// The faces of a thread, its lead-in with them, reach no farther out than
/// this many times the radius of the screw.
const LEAD_IN: f64 = 1.1;

pub(crate) struct Thread {
    origin: DVec3,
    dir: DVec3,
    radius: f64,
}

/// The thread `x` and `y` are held together by.
pub(crate) fn between(x: &Body, y: &Body, tol: f64) -> Option<Thread> {
    let one = |pins: &Body, holes: &Body| -> Option<Thread> {
        let holes: Vec<&Round> = holes.rounds.iter().filter(|r| !r.pin).collect();
        let pin = (pins.rounds.iter().filter(|r| r.pin))
            .find(|pin| holes.iter().any(|hole| is_in(pin, hole, tol)))?;
        Some(Thread {
            origin: pin.origin,
            dir: pin.dir,
            radius: pin.radius,
        })
    };
    one(x, y).or_else(|| one(y, x))
}

/// Is `pin` in a `hole` it is too large for?
fn is_in(pin: &Round, hole: &Round, tol: f64) -> bool {
    let along = hole.span_along(pin.origin, pin.dir);
    let common = along[1].min(pin.span[1]) - along[0].max(pin.span[0]);
    pin.radius > hole.radius + tol
        && common > tol
        && (hole.off(pin.origin, pin.dir)).is_some_and(|off| off <= tol)
}

impl Thread {
    /// Is face `f` of `b` one of the thread: nowhere far from the axis?
    pub fn has(&self, b: &Body, f: FaceId) -> bool {
        let far = |p: &DVec3| off_axis(*p, self.origin, self.dir) > LEAD_IN * self.radius;
        !b.tris[f].iter().flatten().any(far)
    }
}
