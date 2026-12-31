// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a body reaches: its box as a measure, from its faces and edges
//! and not from the triangles of a view, whose chords cut the round off
//! (docs/design/kernel.md §6, "Extents").
//!
//! Along a direction a body is farthest at a vertex, at a place of an edge
//! where the edge runs square to the direction, or inside a face where the
//! face lies square to it. The last only happens on faces that bulge: on
//! planes, cylinders, cones and extrusions a straight line of the surface
//! leads from every point to the boundary without going back.
//!
//! - Circles, ellipses, spheres and tori are answered in closed form.
//! - B-splines and marched curves are looked at span by span and the highest
//!   places followed to the top: within a thousandth of the modelling
//!   tolerance of the true value. [`Extents::exact`] tells which it was.
//!
//! A place inside a face counts only where the face is, not where its
//! surface goes on beyond the boundary.

mod curves;
mod free;
#[cfg(test)]
mod tests;

use crate::boolean::chart::{FaceChart, Where};
use crate::brep::{Edge, FaceId, Solid};
use crate::curve::Curve;
use crate::kept::Kept;
use crate::recent::Digest;
use crate::surface::{Sphere, Surface, Torus};
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// What reaches less than this farther than what is known is not looked at,
/// mm: a thousandth of the modelling tolerance.
pub(crate) const GAIN: f64 = 1e-3 * crate::tol::LINEAR;

/// Segments per turn of the triangles that answer for a face whose
/// parameters cannot be told (an invalid body).
const FINE: usize = 512;

/// The box of a body along the axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extents {
    pub lo: DVec3,
    pub hi: DVec3,
    /// In closed form throughout; else some of it was found by a search.
    pub exact: bool,
}

impl Extents {
    pub fn corners(&self) -> (DVec3, DVec3) {
        (self.lo, self.hi)
    }
}

/// Extents of bodies asked for before: a body is read again and again while
/// it does not change.
static KEPT: Kept<Option<Extents>> = Kept::new(1 << 13);

/// The box of `solid` (a sheet, a wire and points have one too). `None`:
/// there is nothing in it.
pub fn extents(solid: &Solid) -> Option<Extents> {
    let mut key = Digest::new();
    key.solid(solid);
    let key = key.key();
    if let Some(known) = KEPT.get(key) {
        return known;
    }
    let found = boxed(Search::of_all(solid, &AXES));
    KEPT.put(key, found, 1);
    found
}

/// The box of the faces `faces` of `solid` with their edges.
pub fn face_extents(solid: &Solid, faces: &[FaceId]) -> Option<Extents> {
    boxed(Search::of_faces(solid, faces, &AXES))
}

/// From where to where `solid` reaches along each of `dirs`, and whether
/// that is exact. Of a direction that is not of length one the values are
/// multiples of its length.
pub fn along(solid: &Solid, dirs: &[DVec3]) -> Option<(Vec<[f64; 2]>, bool)> {
    spans(Search::of_all(solid, &both_ways(dirs)))
}

/// [`along`] of the faces `faces` with their edges.
pub fn faces_along(
    solid: &Solid,
    faces: &[FaceId],
    dirs: &[DVec3],
) -> Option<(Vec<[f64; 2]>, bool)> {
    spans(Search::of_faces(solid, faces, &both_ways(dirs)))
}

const AXES: [DVec3; 6] = [
    DVec3::X,
    DVec3::NEG_X,
    DVec3::Y,
    DVec3::NEG_Y,
    DVec3::Z,
    DVec3::NEG_Z,
];

fn both_ways(dirs: &[DVec3]) -> Vec<DVec3> {
    dirs.iter().flat_map(|d| [*d, -*d]).collect()
}

/// What was found, two directions against each other at a time.
fn spans(found: Option<(Vec<f64>, bool)>) -> Option<(Vec<[f64; 2]>, bool)> {
    let (best, exact) = found?;
    let spans = best.chunks_exact(2).map(|b| [-b[1], b[0]]).collect();
    Some((spans, exact))
}

fn boxed(found: Option<(Vec<f64>, bool)>) -> Option<Extents> {
    let (s, exact) = spans(found)?;
    Some(Extents {
        lo: DVec3::new(s[0][0], s[1][0], s[2][0]),
        hi: DVec3::new(s[0][1], s[1][1], s[2][1]),
        exact,
    })
}

/// The farthest reach along each direction, as far as it is known.
struct Search<'a> {
    solid: &'a Solid,
    dirs: &'a [DVec3],
    best: Vec<f64>,
    exact: bool,
    /// Faces whose parameters could not be told.
    lost: Vec<FaceId>,
}

impl<'a> Search<'a> {
    fn new(solid: &'a Solid, dirs: &'a [DVec3]) -> Search<'a> {
        Search {
            solid,
            dirs,
            best: vec![f64::NEG_INFINITY; dirs.len()],
            exact: true,
            lost: Vec::new(),
        }
    }

    fn of_all(solid: &Solid, dirs: &[DVec3]) -> Option<(Vec<f64>, bool)> {
        let mut s = Search::new(solid, dirs);
        solid.vertices.iter().for_each(|p| s.take(*p));
        // The edges first: what they reach spares most looks into faces.
        for e in &solid.edges {
            crate::interrupt::stop_here();
            s.edge(e);
        }
        for f in 0..solid.faces.len() {
            crate::interrupt::stop_here();
            s.face(f);
        }
        s.found()
    }

    fn of_faces(solid: &Solid, faces: &[FaceId], dirs: &[DVec3]) -> Option<(Vec<f64>, bool)> {
        let mut s = Search::new(solid, dirs);
        let known = faces.iter().filter(|f| **f < solid.faces.len());
        let mut edges: Vec<usize> = (known.clone())
            .flat_map(|f| solid.faces[*f].loops.iter().flatten())
            .map(|ce| ce.edge)
            .collect();
        edges.sort_unstable();
        edges.dedup();
        for e in edges.iter().map(|e| &solid.edges[*e]) {
            s.take(solid.vertices[e.start]);
            s.take(solid.vertices[e.end]);
            s.edge(e);
        }
        known.for_each(|f| s.face(*f));
        s.found()
    }

    fn found(mut self) -> Option<(Vec<f64>, bool)> {
        if !self.lost.is_empty() {
            self.exact = false;
            let mesh = crate::tess::tessellate_with(self.solid, FINE);
            for t in &mesh.tris {
                if self.lost.contains(&(t.face as usize)) {
                    t.p.iter().for_each(|p| self.take(*p));
                }
            }
        }
        let known = self.best.iter().all(|b| b.is_finite());
        (known && !self.best.is_empty()).then_some((self.best, self.exact))
    }

    fn take(&mut self, p: DVec3) {
        for (b, d) in self.best.iter_mut().zip(self.dirs) {
            *b = b.max(p.dot(*d));
        }
    }

    /// Does `height` add to what is known along direction `k`?
    fn adds(&self, k: usize, height: f64) -> bool {
        height > self.best[k] + GAIN
    }

    fn edge(&mut self, e: &Edge) {
        let range = [e.t0.min(e.t1), e.t0.max(e.t1)];
        self.take(e.eval(range[0]));
        self.take(e.eval(range[1]));
        match &e.curve {
            Curve::Line(_) => {}
            Curve::Circle(c) => {
                curves::conic(self, c.center, [c.x * c.radius, c.y * c.radius], range);
            }
            Curve::Ellipse(c) => curves::conic(self, c.center, [c.x * c.a, c.y * c.b], range),
            Curve::Intersection(_) | Curve::Spline(_) | Curve::Bspline(_) => {
                self.exact = false;
                curves::searched(self, &e.curve, range);
            }
        }
    }

    fn face(&mut self, f: FaceId) {
        let mut on = OnFace { f, chart: None };
        let solid = self.solid;
        match &solid.faces[f].surface {
            Surface::Plane(_) | Surface::Cylinder(_) | Surface::Cone(_) | Surface::Extrusion(_) => {
            }
            Surface::Sphere(s) => self.sphere(s, &mut on),
            Surface::Torus(t) => self.torus(t, &mut on),
            Surface::Bspline(b) => {
                self.exact = false;
                free::searched(self, b, &mut on);
            }
            Surface::Sweep(s) => {
                self.exact = false;
                match s.to_bspline() {
                    Some(b) => free::searched(self, &b, &mut on),
                    None => self.lose(f),
                }
            }
        }
    }

    fn lose(&mut self, f: FaceId) {
        if !self.lost.contains(&f) {
            self.lost.push(f);
        }
    }

    /// The top of a sphere, where the face has it.
    fn sphere(&mut self, s: &Sphere, on: &mut OnFace) {
        for k in 0..self.dirs.len() {
            let Some(up) = self.dirs[k].try_normalize() else {
                continue;
            };
            let top = s.frame.origin + up * s.radius;
            let height = top.dot(self.dirs[k]);
            if !self.adds(k, height) {
                continue;
            }
            // At a pole every angle is the same place, and only those the
            // face has are inside its parameters: just beside it all of
            // them are asked.
            let l = s.frame.to_local(top) / s.radius;
            let beside = (l.x.hypot(l.y) < BESIDE_POLE).then(|| {
                let v = l.z.signum() * (std::f64::consts::FRAC_PI_2 - BESIDE_POLE);
                [0.4, 1.9, 3.5, 5.1].map(|u| DVec2::new(u, v))
            });
            let own = [placed(self.solid, on.f, top)];
            if on.has(self, beside.as_ref().map_or(&own[..], |b| &b[..])) {
                self.best[k] = height;
            }
        }
    }

    /// The top of a ring: the top of the tube's circle on the side the
    /// direction leans to. Upright it is the same all round, and a part of
    /// that circle in the face either crosses its boundary or is whole.
    fn torus(&mut self, t: &Torus, on: &mut OnFace) {
        for k in 0..self.dirs.len() {
            let Some(up) = self.dirs[k].try_normalize() else {
                continue;
            };
            let l = DVec3::new(up.dot(t.frame.x), up.dot(t.frame.y), 0.0);
            let out = l.try_normalize().unwrap_or(DVec3::X);
            let middle = t.frame.to_world(out * t.major);
            let top = middle + up * t.minor;
            let height = top.dot(self.dirs[k]);
            let own = [placed(self.solid, on.f, top)];
            if self.adds(k, height) && on.has(self, &own) {
                self.best[k] = height;
            }
        }
    }
}

/// Sine of the angle from the pole of a sphere within which it is taken for
/// the pole: a ball of a metre is 5e-8 mm lower there.
const BESIDE_POLE: f64 = 1e-5;

fn placed(solid: &Solid, f: FaceId, p: DVec3) -> DVec2 {
    solid.faces[f].surface.project(p)
}

/// A face, with its place in its parameters once that is asked for.
struct OnFace {
    f: FaceId,
    chart: Option<Option<Arc<FaceChart>>>,
}

impl OnFace {
    /// The face in its parameters; `None` where they cannot be told: the
    /// triangles of the face answer then.
    fn chart(&mut self, s: &mut Search) -> Option<Arc<FaceChart>> {
        let solid = s.solid;
        let made = self.chart.get_or_insert_with(|| {
            FaceChart::shared(&solid.vertices, &solid.edges, &solid.faces[self.f]).ok()
        });
        if made.is_none() {
            s.lose(self.f);
        }
        made.clone()
    }

    /// Is one of these places of its surface on the face?
    fn has(&mut self, s: &mut Search, places: &[DVec2]) -> bool {
        let Some(chart) = self.chart(s) else {
            return false;
        };
        let holds = |uv: &DVec2| holds(s.solid, self.f, &chart, *uv);
        places.iter().any(holds)
    }
}

/// Is the place `uv` of its surface on face `f`?
///
/// Beside an edge the chart asks on which side of the edge a place lies, and
/// for a nearly straight edge "beside" reaches far. Past the end of the edge
/// that side says nothing: a place beyond the end of a long narrow face lies
/// between its two sides and would count. So what its outline does not have is
/// taken only between an edge and the chords the outline has in its place, and
/// there the nearest place of the edge is not one of its ends.
fn holds(solid: &Solid, f: FaceId, chart: &FaceChart, uv: DVec2) -> bool {
    if chart.contains_at(uv) == Where::Out {
        return false;
    }
    if chart.inside_uv(uv) {
        return true;
    }
    let p = chart.surface.eval(uv);
    let edges = solid.faces[f].loops.iter().flatten();
    let nearest = edges
        .map(|ce| {
            let e = &solid.edges[ce.edge];
            let (t0, t1) = (e.t0.min(e.t1), e.t0.max(e.t1));
            let t = e.curve.project_in(p, t0, t1);
            let end = AT_END * (t1 - t0);
            let inner = t > t0 + end && t < t1 - end;
            (e.curve.eval(t).distance(p), inner)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    nearest.is_some_and(|(_, inner)| inner)
}

/// The part of an edge that counts as its end.
const AT_END: f64 = 1e-6;
