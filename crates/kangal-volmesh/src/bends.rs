// SPDX-License-Identifier: AGPL-3.0-or-later
//! How strongly a face bends near a point, for the size of its elements.
//!
//! On a free-form surface the exact closest point is a search over the whole
//! surface, far too much for each of the hundred thousand triangles a wheel
//! with blades is shown with. The bending is a matter of the neighbourhood:
//! it is worked out at the places of the surface its searches start from
//! (some in every span), each at most once, and a point takes that of the
//! nearest one.
//!
//! Design: `docs/design/mesh-sizing.md`, "Bent faces".

use crate::size::max_curvature;
use crate::space::near::PointTree;
use glam::{DVec2, DVec3};
use kangal_geom::surface::Surface;

pub(crate) struct Bends<'a> {
    surface: &'a Surface,
    /// Parameters of the places in `tree`; both empty for a surface whose
    /// closest point is a formula.
    places: Vec<DVec2>,
    tree: PointTree,
    known: Vec<Option<f64>>,
    /// How often a curvature was worked out.
    pub worked_out: usize,
}

impl<'a> Bends<'a> {
    pub fn new(surface: &'a Surface) -> Bends<'a> {
        let inside = |uv: DVec2| match surface {
            Surface::Bspline(b) => b.contains(uv),
            _ => true,
        };
        let samples = surface.samples();
        let samples = samples.iter().filter(|s| inside(s.0));
        let (places, points): (Vec<DVec2>, Vec<DVec3>) = samples.copied().unzip();
        Bends {
            surface,
            known: vec![None; places.len()],
            tree: PointTree::new(&points),
            places,
            worked_out: 0,
        }
    }

    /// The largest curvature near `p`, a point beside the surface.
    pub fn at(&mut self, p: DVec3) -> f64 {
        let Some((i, _)) = self.tree.nearest(p) else {
            self.worked_out += 1;
            return max_curvature(self.surface, self.surface.project(p));
        };
        if let Some(k) = self.known[i] {
            return k;
        }
        self.worked_out += 1;
        let mut uv = self.places[i];
        if self.is_pole(uv) {
            // It has no curvature there: that of the first point beside it.
            uv = self.surface.project(p);
        }
        let k = max_curvature(self.surface, uv);
        self.known[i] = Some(k);
        k
    }

    /// Do the parameter lines run into one point or one direction at `uv`?
    fn is_pole(&self, uv: DVec2) -> bool {
        let [a, b] = self.surface.d1(uv);
        a.cross(b).length() <= 1e-9 * a.length_squared().max(b.length_squared())
    }
}

#[cfg(test)]
#[path = "bends_tests.rs"]
mod tests;
