// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the fluid of a case is.

use glam::DVec3;

/// Where the fluid is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FluidPlace {
    /// In the hollow of the bodies.
    Inside,
    /// The only body is the fluid itself; its ends are flat faces.
    Body,
    /// Around the bodies.
    Around(Stream),
}

/// A stream that is even far away from the bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stream {
    /// m/s.
    pub velocity: DVec3,
    /// °C.
    pub temperature: f64,
    /// The bodies stand on a ground square to this axis (0 to 2), below them
    /// or above when `true`.
    pub ground: Option<Ground>,
    /// The bodies are one half; the other is their mirror image beyond this side of them: 0 to
    /// 5 for low x, high x, low y, ...
    pub mirror: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// The side of the bodies it is on: 0 to 5 for low x, high x, low y, ...
    pub side: u8,
    /// It moves with the stream, as the road under a car.
    pub moves: bool,
}
