// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids cut by a plane across the axis of a machine, as outlines in that
//! plane.

use super::MachineBody;
use crate::slice::cut;
use crate::AnalysisError;
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::surface::Surface;
use kangal_machine::Outline;

/// The plane across the axis: `z` along it, seen against it.
#[derive(Clone, Copy, Debug)]
pub struct Across {
    pub frame: Frame,
}

impl Across {
    pub fn new(point: DVec3, along: DVec3) -> Result<Across, AnalysisError> {
        const BAD: AnalysisError = AnalysisError::BadInput("the axis of the machine");
        let z = along.try_normalize().ok_or(BAD)?;
        // The axes of the drawing where they lie in the plane.
        let near = if z.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        let x = (near - z * near.dot(z)).try_normalize().ok_or(BAD)?;
        Ok(Across {
            frame: Frame {
                origin: point,
                x,
                y: z.cross(x),
                z,
            },
        })
    }

    /// A point of the plane at `height` along the axis in space.
    pub fn out(&self, [u, v]: [f64; 2], height: f64) -> DVec3 {
        let f = &self.frame;
        f.origin + f.x * u + f.y * v + f.z * height
    }

    /// A vector in the plane in space.
    pub fn vector(&self, [u, v]: [f64; 2]) -> DVec3 {
        self.frame.x * u + self.frame.y * v
    }

    pub fn into_plane(&self, v: DVec3) -> [f64; 2] {
        [v.dot(self.frame.x), v.dot(self.frame.y)]
    }

    /// From where to where a solid reaches along the axis.
    pub fn heights(&self, solid: &Solid) -> Option<[f64; 2]> {
        cut::heights(solid, &self.frame)
    }

    /// The faces the plane at `height` cuts out of a body.
    pub fn cut(&self, body: &MachineBody, height: f64) -> Result<Vec<Outline>, AnalysisError> {
        let Some([low, high]) = self.heights(body.solid) else {
            return Ok(Vec::new());
        };
        if height <= low || height >= high {
            return Ok(Vec::new());
        }
        let plane = Frame {
            origin: self.out([0.0; 2], height),
            ..self.frame
        };
        let refuse = || {
            AnalysisError::Condition(format!(
                "{} cannot be cut across the axis there: move the plane of the section a little",
                body.name
            ))
        };
        let Some(below) = cut::below(body.solid, &plane).map_err(|_| refuse())? else {
            return Ok(Vec::new());
        };
        let out: Vec<Outline> = (cut::faces(&below, &plane).into_iter())
            .map(|f| f.outline)
            .collect();
        if out.is_empty() {
            return Err(refuse());
        }
        Ok(out)
    }
}

/// The line about which the largest round face of `solids` is made.
pub fn axis_of(solids: &[&Solid]) -> Option<(DVec3, DVec3)> {
    let round = solids.iter().flat_map(|s| &s.faces).filter_map(|f| {
        let Surface::Cylinder(c) = &f.surface else {
            return None;
        };
        Some((c.radius, c.frame.origin, c.frame.z))
    });
    let most = round.max_by(|a, b| a.0.total_cmp(&b.0))?;
    // Along the axis of space it lies nearest to, not against it.
    let z = most.2;
    let large = z
        .to_array()
        .into_iter()
        .max_by(|a, b| a.abs().total_cmp(&b.abs()))?;
    Some((most.1, if large < 0.0 { -z } else { z }))
}
