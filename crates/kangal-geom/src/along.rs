// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of a run of points on one surface
//! (docs/design/intersections.md, "Points along an edge").
//!
//! The closest point of a free-form surface is searched from the nearest seeds
//! of a grid over the whole surface, several searches for one answer. The
//! points of an edge follow each other: from the parameters of one the next is
//! a step or two away. That answer is taken only where it is certain, a place
//! on the surface within the tolerance and inside the parameter rectangle; any
//! other point is searched for from the seeds.

use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};

pub struct Along<'a> {
    surface: &'a Surface,
    /// How near the surface has to pass for an answer near the last one to
    /// be taken.
    reach: f64,
    last: Option<DVec2>,
}

impl<'a> Along<'a> {
    pub fn new(surface: &'a Surface) -> Along<'a> {
        Along::within(surface, tol::LINEAR)
    }

    /// For points that may lie as far as `reach` off the surface. A place
    /// that near need not be the nearest there is, so this is for asking
    /// whether they are within it, not for parameters.
    pub fn within(surface: &'a Surface, reach: f64) -> Along<'a> {
        Along {
            surface,
            reach,
            last: None,
        }
    }

    /// [`Surface::project`] of the next point of the run.
    pub fn project(&mut self, p: DVec3) -> DVec2 {
        let near = match (self.surface, self.last) {
            (Surface::Bspline(b), Some(last)) => b
                .project_from(p, last, self.reach)
                .filter(|uv| b.within(*uv, 0.0)),
            _ => None,
        };
        let uv = near.unwrap_or_else(|| self.surface.project(p));
        self.last = Some(uv);
        uv
    }

    /// [`Surface::distance`] of the next point of the run.
    pub fn distance(&mut self, p: DVec3) -> f64 {
        let uv = self.project(p);
        self.surface.eval(uv).distance(p)
    }
}
