// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is computed of the heat of a case.

use super::matter::InBodies;
use super::shine::{Shines, SunOn};
use glam::DVec3;
use kangal_field::WallState;

/// What is computed of the heat.
#[derive(Clone, Debug, PartialEq)]
pub enum Warmth {
    None,
    /// The flow carries heat.
    Carried(Heating),
    /// Warm fluid rises too: the pull, m/s².
    Rising(Heating, DVec3),
}

impl Warmth {
    pub(in crate::flow) fn heating(&self) -> Option<&Heating> {
        match self {
            Warmth::None => None,
            Warmth::Carried(h) | Warmth::Rising(h, _) => Some(h),
        }
    }

    /// The sun on the walls.
    pub fn sun(&self) -> Option<SunOn> {
        self.heating()?.shines?.sun
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heating {
    /// The heat runs through the bodies as well.
    pub solid: Option<InBodies>,
    /// The temperatures of the walls another study found.
    pub walls: Option<WallState>,
    /// Walls shine at each other too.
    pub shines: Option<Shines>,
}
