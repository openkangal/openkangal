// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tightening a screw with a torque wrench: the force and the torque at
//! 90 % of the yield strength, computed, never looked up.
//!
//! The shank carries the pull and, while it is turned, the twist of the
//! friction in the thread. At the limit both together (von Mises) reach
//! 90 % of yield in the stress cross section. The torque overcomes the
//! slope of the thread, the friction in it (60 degree flanks) and that
//! under the head: the textbook relations also used in VDI 2230.

use crate::strength::PropertyClass;
use crate::thread::ThreadSize;
use std::f64::consts::PI;

/// Friction in the thread and under the head, for steel as delivered,
/// lightly oiled.
pub const FRICTION: f64 = 0.12;
/// The part of the yield strength that is used.
pub const USE_OF_YIELD: f64 = 0.9;

/// What the numbers rest on, shown with them.
pub const ASSUMES: &str = "Computed: 90 % of the yield strength under pull and twist together, \
friction 0.12 in the thread and under the head, medium clearance hole, head and nut strong enough";

/// The force in the screw and the torque that gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tightening {
    /// N.
    pub preload: f64,
    /// N·m.
    pub torque: f64,
}

/// `bearing`: inner and outer diameter of the ring the head presses on, mm.
pub fn tighten(size: &ThreadSize, class: &PropertyClass, bearing: [f64; 2]) -> Tightening {
    with_friction(size, class, bearing, FRICTION)
}

pub fn with_friction(
    size: &ThreadSize,
    class: &PropertyClass,
    bearing: [f64; 2],
    friction: f64,
) -> Tightening {
    let (pitch, middle) = (size.pitch, size.pitch_diameter());
    let across = size.stress_diameter();
    let flank = 30f64.to_radians().cos();
    let slope = pitch / (PI * middle) + friction / flank;
    // Twist over pull in the round cross section.
    let twist = 2.0 * middle / across * slope;
    let pull = USE_OF_YIELD * class.yielding / (1.0 + 3.0 * twist * twist).sqrt();
    let preload = pull * size.stress_area();
    let under_head = 0.25 * (bearing[0] + bearing[1]) * friction;
    Tightening {
        preload,
        torque: preload * (0.5 * middle * slope + under_head) / 1000.0,
    }
}
