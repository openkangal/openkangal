// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metric threads: their sections, the torque that tightens them, and how
//! much engaged length holds as much as the bolt.

use crate::error::{check, not_negative, positive, FastenError};
use std::f64::consts::PI;

/// A metric thread with flanks at 60°.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    /// Outer diameter and pitch, mm.
    pub diameter: f64,
    pub pitch: f64,
}

/// Yield (0.2 %) and tensile strength of a bolt, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strengths {
    pub yielding: f64,
    pub tensile: f64,
    /// The tensile strength the rules for steel joints count with: that of
    /// the name of the class. The least values of ISO 898-1 are a little
    /// higher.
    pub counted: f64,
    /// The part of it the thread stands in shear, by the same rules.
    pub sheared: f64,
}

impl Strengths {
    /// Of a property class such as 8.8: a hundredth of the tensile strength,
    /// and ten times the yield strength over it.
    pub fn of_class(class: f64) -> Strengths {
        let tensile = 100.0 * class.trunc();
        Strengths {
            yielding: tensile * class.fract(),
            tensile,
            counted: tensile,
            sheared: Self::sheared_of(&format!("{class:.1}")),
        }
    }

    /// `alpha_v` for a cut through the thread: EN 1993-1-8, table 3.4, and
    /// for stainless bolts EN 1993-1-4, 6.2. A class these do not name takes
    /// the lower value.
    pub fn sheared_of(class: &str) -> f64 {
        match class {
            "4.6" | "5.6" | "8.8" => 0.6,
            _ => 0.5,
        }
    }
}

/// The thread in a nut or a tapped hole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Engagement {
    /// Turns that hold: the length without chamfers, mm.
    pub length: f64,
    /// Tensile strength of the part with the inner thread, MPa.
    pub tensile: f64,
}

/// The shear strength against the tensile strength: the usual rule, on the
/// safe side. VDI 2230 as others print it goes from 0.60 (class 12.9) to 0.72
/// (A4-70); that leaves nothing for the least sizes of the tolerances, which
/// are not counted here.
const SHEAR: f64 = 0.5;

impl Thread {
    /// The coarse pitch of the usual sizes; `None` for others.
    pub fn coarse(diameter: f64) -> Option<Thread> {
        const PITCHES: [(f64, f64); 18] = [
            (3.0, 0.5),
            (4.0, 0.7),
            (5.0, 0.8),
            (6.0, 1.0),
            (8.0, 1.25),
            (10.0, 1.5),
            (12.0, 1.75),
            (14.0, 2.0),
            (16.0, 2.0),
            (18.0, 2.5),
            (20.0, 2.5),
            (22.0, 2.5),
            (24.0, 3.0),
            (27.0, 3.0),
            (30.0, 3.5),
            (33.0, 3.5),
            (36.0, 4.0),
            (39.0, 4.0),
        ];
        let found = PITCHES.iter().find(|p| (p.0 - diameter).abs() < 1e-6);
        found.map(|&(diameter, pitch)| Thread { diameter, pitch })
    }

    pub(super) fn checked(&self) -> Result<(), FastenError> {
        positive(self.diameter, "the diameter of a thread")?;
        positive(self.pitch, "the pitch of a thread")?;
        check(
            self.pitch < 0.5 * self.diameter,
            "a pitch below half of the diameter",
        )
    }

    /// The diameter at the flanks.
    pub fn flank(&self) -> f64 {
        self.diameter - 0.649_519 * self.pitch
    }

    /// The inner diameter of the nut.
    pub fn inner(&self) -> f64 {
        self.diameter - 1.082_532 * self.pitch
    }

    /// The diameter of the section that carries.
    pub fn carrying(&self) -> f64 {
        self.diameter - 0.938_194 * self.pitch
    }

    /// The section that carries, mm².
    pub fn area(&self) -> f64 {
        PI / 4.0 * self.carrying().powi(2)
    }

    /// The torque in the thread for each N of tension, mm.
    pub fn thread_arm(&self, friction: f64) -> f64 {
        0.159 * self.pitch + 0.577 * self.flank() * friction
    }

    /// The force at which the turns of the bolt, or those of the other part,
    /// shear off.
    pub fn stripped(&self, bolt: f64, engaged: &Engagement) -> Result<[f64; 2], FastenError> {
        let length = not_negative(engaged.length, "the engaged length of a thread")?;
        let other = positive(engaged.tensile, "the tensile strength at a thread")?;
        let turns = length / self.pitch;
        let flat = 0.5 * self.pitch;
        let root3 = 3f64.sqrt();
        // Cylinders through the teeth: of the bolt at the inner diameter of
        // the nut, of the nut at the outer one of the bolt.
        let of_bolt = PI * self.inner() * turns * (flat + (self.flank() - self.inner()) / root3);
        let of_nut = PI * self.diameter * turns * (flat + (self.diameter - self.flank()) / root3);
        Ok([SHEAR * bolt * of_bolt, SHEAR * other * of_nut])
    }

    /// The engaged length that holds `force`, mm.
    pub fn length_for(&self, force: f64, bolt: f64, other: f64) -> Result<f64, FastenError> {
        let one = Engagement {
            length: 1.0,
            tensile: other,
        };
        let [a, b] = self.stripped(positive(bolt, "the tensile strength of a bolt")?, &one)?;
        Ok(force.max(0.0) / a.min(b))
    }
}
