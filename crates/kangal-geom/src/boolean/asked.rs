// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many points asked of one solid: its faces are prepared once.

use super::chart::FaceChart;
use super::classify;
use super::imprint::Input;
use super::Operand;
use crate::brep::Solid;
use glam::DVec3;

pub struct Asked<'a>(Input<'a>);

impl<'a> Asked<'a> {
    /// `None` when the solid's faces cannot be charted.
    pub fn new(solid: &'a Solid) -> Option<Asked<'a>> {
        Input::new(Operand::A, solid).ok().map(Asked)
    }

    /// Whether `p` lies inside (strictly; a point on the boundary may give
    /// either answer), by ray casting against the exact faces as the booleans
    /// classify. `None` when no ray gave a trustworthy answer.
    pub fn contains(&self, p: DVec3) -> Option<bool> {
        let charts: Vec<&FaceChart> = self.0.charts.iter().map(|c| &**c).collect();
        classify::point_in(&charts, &self.0.boxes, &self.0.bbox, p)
    }
}
