// SPDX-License-Identifier: AGPL-3.0-or-later
//! The places of points on the exact surfaces, each searched for once.
//!
//! While the skin is made, the surface at a vertex is asked for with every
//! flip around it, and that at the middle of an edge whenever the edge is
//! looked at. On a free-form surface each answer is a search over the whole
//! surface. So the answers are kept by the coordinates of the points, and the
//! middle of an edge is looked for from the places of its ends.
//!
//! Design: `docs/design/mesher-robustness.md`, "Places on a surface".

use crate::mesher::Mesher;
use crate::HashMap;
use glam::{DVec2, DVec3};
use kangal_geom::surface::Surface;
use kangal_geom::tol::LINEAR;
use std::cell::{Cell, RefCell};

/// Kept places; beyond it all are forgotten.
const MOST: usize = 1 << 20;
/// The surface is at most this part of an edge away from its middle: more
/// than a quarter of a circle has. Farther away the place found from the ends
/// may not be the nearest.
const BESIDE: f64 = 0.25;

#[derive(Default)]
pub(crate) struct Feet {
    known: RefCell<HashMap<(u32, [u64; 3]), DVec2>>,
    /// The last place found on each face: the next is mostly near it.
    last: RefCell<HashMap<u32, DVec2>>,
    /// Searches over a whole surface.
    searches: Cell<usize>,
}

impl Feet {
    /// The parameters of the place of `surface`, that of face `f`, nearest
    /// to `p`.
    pub fn of(&self, f: u32, surface: &Surface, p: DVec3) -> DVec2 {
        if Feet::is_formula(surface) {
            return surface.project(p);
        }
        self.kept(f, p, || self.search(f, surface, p))
    }

    /// The same for the middle `m` of the skin edge or triangle between `ends`.
    pub fn of_middle(&self, f: u32, surface: &Surface, ends: &[DVec3], m: DVec3) -> DVec2 {
        if Feet::is_formula(surface) {
            return surface.project(m);
        }
        self.kept(f, m, || {
            let near = self.beside_middle(f, surface, ends, m);
            near.unwrap_or_else(|| self.search(f, surface, m))
        })
    }

    /// Is the closest point of `surface` a formula, faster than looking up?
    pub fn is_formula(surface: &Surface) -> bool {
        use Surface::{Cone, Cylinder, Plane, Sphere, Torus};
        matches!(
            surface,
            Plane(_) | Cylinder(_) | Cone(_) | Sphere(_) | Torus(_)
        )
    }

    fn kept(&self, f: u32, p: DVec3, find: impl FnOnce() -> DVec2) -> DVec2 {
        let key = (f, p.to_array().map(f64::to_bits));
        if let Some(uv) = self.known.borrow().get(&key) {
            return *uv;
        }
        let uv = find();
        self.keep(f, p, uv);
        uv
    }

    /// `p` is the place of face `f` with the parameters `uv`: no search will be
    /// needed for it.
    pub fn keep(&self, f: u32, p: DVec3, uv: DVec2) {
        let mut known = self.known.borrow_mut();
        if known.len() >= MOST {
            known.clear();
        }
        known.insert((f, p.to_array().map(f64::to_bits)), uv);
    }

    fn search(&self, f: u32, surface: &Surface, p: DVec3) -> DVec2 {
        let last = self.last.borrow().get(&f).copied();
        let near = last.and_then(|uv| on_from(surface, uv, p));
        let uv = near.unwrap_or_else(|| {
            self.searches.set(self.searches.get() + 1);
            surface.project(p)
        });
        self.last.borrow_mut().insert(f, uv);
        uv
    }

    /// The place beside `m`, the middle of `around`, found from those of the points
    /// around it, when there is one.
    fn beside_middle(
        &self,
        f: u32,
        surface: &Surface,
        around: &[DVec3],
        m: DVec3,
    ) -> Option<DVec2> {
        let Surface::Bspline(s) = surface else {
            return None;
        };
        let first = self.of(f, surface, around[0]);
        let (mut sum, mut long) = (first, 0.0f64);
        for &p in &around[1..] {
            let uv = self.of(f, surface, p);
            // Across a seam the middle of the parameters is on the other side.
            let across = |k: usize| {
                let turn = s.period(k);
                turn.is_some_and(|t| (first[k] - uv[k]).abs() > 0.5 * t)
            };
            if across(0) || across(1) {
                return None;
            }
            sum += uv;
            long = long.max(p.distance(around[0]));
        }
        s.project_from(m, sum / around.len() as f64, BESIDE * long)
    }
}

/// The place of `p` found from the one at `uv`, where `p` is on the surface: no place
/// is nearer then, so none of the rest need be searched.
fn on_from(surface: &Surface, uv: DVec2, p: DVec3) -> Option<DVec2> {
    let Surface::Bspline(s) = surface else {
        return None;
    };
    let found = s.project_from(p, uv, 2.0 * LINEAR)?;
    // Past its sides the surface may be carried on over another part of it.
    let d = s.domain();
    let inside = |k: usize| (d[k][0]..=d[k][1]).contains(&found[k]);
    (inside(0) && inside(1)).then_some(found)
}

impl Mesher<'_> {
    /// Unit outward normal of face `f` near `p`.
    pub(crate) fn face_normal(&self, f: u32, p: DVec3) -> DVec3 {
        let face = &self.solid.faces[f as usize];
        let uv = face.surface.project(p);
        face.normal(uv)
    }

    /// [`Mesher::face_normal`] at a vertex: asked for again and again.
    pub(crate) fn normal_at_vertex(&self, f: u32, p: DVec3) -> DVec3 {
        let face = &self.solid.faces[f as usize];
        face.normal(self.feet.of(f, &face.surface, p))
    }

    /// `p` moved onto the exact surface of face `f`; `p` itself when the
    /// projection fails or moves it more than `guard`.
    pub(crate) fn project_face(&self, f: u32, p: DVec3, guard: f64) -> DVec3 {
        let s = &self.solid.faces[f as usize].surface;
        self.moved_onto(s, s.project(p), p, guard)
    }

    /// [`Mesher::project_face`] of the middle of the skin edge between
    /// `ends`.
    pub(crate) fn project_middle(&self, f: u32, ends: [DVec3; 2], guard: f64) -> DVec3 {
        let s = &self.solid.faces[f as usize].surface;
        let m = (ends[0] + ends[1]) * 0.5;
        let uv = self.feet.of_middle(f, s, &ends, m);
        let on = self.moved_onto(s, uv, m, guard);
        // A vertex may come to be there: its place is known.
        if on != m && !Feet::is_formula(s) {
            self.feet.keep(f, on, uv);
        }
        on
    }

    /// Unit outward normal of face `f` at the middle of a skin triangle.
    pub(crate) fn normal_at_middle(&self, f: u32, p: [DVec3; 3]) -> DVec3 {
        let face = &self.solid.faces[f as usize];
        let m = (p[0] + p[1] + p[2]) / 3.0;
        face.normal(self.feet.of_middle(f, &face.surface, &p, m))
    }

    fn moved_onto(&self, s: &Surface, uv: DVec2, p: DVec3, guard: f64) -> DVec3 {
        let q = s.eval(uv);
        if matches!(s, Surface::Plane(_)) {
            return q;
        }
        if q.is_finite() && q.distance(p) <= guard {
            q
        } else {
            p
        }
    }
}

#[cfg(test)]
#[path = "feet_tests.rs"]
mod tests;
