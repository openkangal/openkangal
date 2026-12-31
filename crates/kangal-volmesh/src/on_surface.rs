// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small steps on the exact surface of a face. The closest point of a
//! free-form surface is a search over the whole surface; while a vertex is
//! moved the search is needed at most once ([`crate::feet`] keeps the answers). From there a step is turned into one of
//! the parameters by the surface's derivatives, and the new place is on the
//! surface by construction.
//!
//! Design: `docs/design/mesher-robustness.md`, "Improvement by a work list".

use glam::{DVec2, DVec3};
use kangal_geom::surface::Surface;

/// A place on a surface.
pub(crate) struct OnSurface<'a> {
    surface: &'a Surface,
    uv: DVec2,
    at: DVec3,
    /// The derivatives at `uv` and the determinant of their metric.
    d: [DVec3; 2],
    det: f64,
}

impl<'a> OnSurface<'a> {
    /// The place `at` of `surface`, whose parameters are `uv`.
    pub fn at(surface: &'a Surface, uv: DVec2, at: DVec3) -> OnSurface<'a> {
        let d = surface.d1(uv);
        let (e, f, g) = (d[0].dot(d[0]), d[0].dot(d[1]), d[1].dot(d[1]));
        let det = e * g - f * f;
        OnSurface {
            surface,
            uv,
            at,
            d,
            // Nothing at a pole, where one derivative vanishes.
            det: if det > 1e-12 * e * g && e.min(g) > 1e-20 * e.max(g) {
                det
            } else {
                0.0
            },
        }
    }

    /// The parameters after a step `by` along the tangent plane.
    fn step(&self, by: DVec3) -> Option<DVec2> {
        if self.det <= 0.0 {
            return None;
        }
        let [a, b] = self.d;
        let (e, f, g) = (a.dot(a), a.dot(b), b.dot(b));
        let (x, y) = (by.dot(a), by.dot(b));
        Some(self.uv + DVec2::new(g * x - f * y, e * y - f * x) / self.det)
    }

    /// The point of the surface near `q`, `None` when it is farther than
    /// `reach` from it. At a pole, where a step has no parameters, the
    /// surface is searched from here, and all of it only when that finds nothing.
    pub fn near(&self, q: DVec3, reach: f64) -> Option<OnSurface<'a>> {
        let uv = self.step(q - self.at);
        let uv = uv.or_else(|| match self.surface {
            Surface::Bspline(s) => s.project_from(q, self.uv, reach),
            _ => None,
        });
        let uv = uv.unwrap_or_else(|| self.surface.project(q));
        let p = self.surface.eval(uv);
        (p.is_finite() && p.distance(q) < reach).then(|| OnSurface::at(self.surface, uv, p))
    }

    pub fn point(&self) -> DVec3 {
        self.at
    }

    pub fn uv(&self) -> DVec2 {
        self.uv
    }

    /// Two unit directions square to each other in the tangent plane.
    pub fn plane(&self) -> Option<(DVec3, DVec3)> {
        let n = self.d[0].cross(self.d[1]).try_normalize();
        n.or_else(|| {
            let n = self.surface.normal(self.uv);
            (n.is_finite() && n.length() > 0.5).then(|| n.normalize())
        })
        .map(|n| n.any_orthonormal_pair())
    }
}

#[cfg(test)]
#[path = "on_surface_tests.rs"]
mod tests;
