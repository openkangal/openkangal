// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a ray meets a surface and which way it goes on, with how much light.

mod coating;
mod profile;
mod turning;

pub use coating::{metal, stack, Coating, Film, Shares};
pub use profile::Profile;
pub use turning::{mirrored, refracted, unevenly};

use glam::DVec3;

/// A ray: a point and a direction of length 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub at: DVec3,
    pub along: DVec3,
}

impl Ray {
    pub fn new(at: DVec3, along: DVec3) -> Ray {
        Ray {
            at,
            along: along.normalize_or_zero(),
        }
    }

    pub fn to(&self, far: f64) -> DVec3 {
        self.at + self.along * far
    }
}
