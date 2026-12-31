// SPDX-License-Identifier: AGPL-3.0-or-later
//! The triangles of a shape and the trees to pick on them, once for all
//! places it stands in (docs/design/large-products.md, "Memory").
//!
//! Decision: a component of a product keeps the way to its place, and not its
//! triangles moved there. These are made when something asks for them as a
//! whole; the pointer, the box and the volume do without. A product of bladed
//! wheels held everything twice before, and nobody looked at the second one:
//! the view draws meshes made for the zoom.

use super::packed::Packed;
use glam::DVec3;
use kangal_kernel::bvh::PickIndex;
use kangal_kernel::geom::{Mesh, Ray, Tri};
use kangal_kernel::transform::Transform;
use std::borrow::Cow;
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

/// The mesh of a shape where it was made.
enum Own {
    Whole(Mesh),
    /// In less room, and whole once somebody asked for it.
    Packed(Packed, OnceLock<Mesh>),
}

/// A mesh and its trees, shared by all places.
#[derive(Clone)]
pub struct Form(Arc<Once>);

struct Once {
    mesh: Own,
    index: PickIndex,
    /// The corners of the body, which the trees are over too.
    vertices: Vec<DVec3>,
}

impl Form {
    /// The form of a body with these `vertices` and the display mesh `mesh`.
    pub fn new(mesh: Mesh, vertices: &[DVec3]) -> Form {
        let index = PickIndex::new(&mesh, vertices);
        let mesh = match Packed::new(&mesh) {
            Some(packed) => Own::Packed(packed, OnceLock::new()),
            None => Own::Whole(mesh),
        };
        Form(Arc::new(Once {
            mesh,
            index,
            vertices: vertices.to_vec(),
        }))
    }

    /// Its mesh, where it was made.
    pub fn mesh(&self) -> Placed<Mesh> {
        Placed::new(self.clone(), None)
    }

    /// Its trees, where it was made.
    pub fn index(&self) -> Placed<PickIndex> {
        Placed::new(self.clone(), None)
    }

    fn whole(&self) -> &Mesh {
        match &self.0.mesh {
            Own::Whole(mesh) => mesh,
            Own::Packed(packed, whole) => whole.get_or_init(|| packed.mesh()),
        }
    }

    /// The whole mesh for once: what was not there is not kept.
    fn lent(&self) -> Cow<'_, Mesh> {
        match &self.0.mesh {
            Own::Whole(mesh) => Cow::Borrowed(mesh),
            Own::Packed(packed, whole) => match whole.get() {
                Some(mesh) => Cow::Borrowed(mesh),
                None => Cow::Owned(packed.mesh()),
            },
        }
    }

    fn corners(&self, i: usize) -> [DVec3; 3] {
        match &self.0.mesh {
            Own::Whole(mesh) => mesh.tris[i].p,
            Own::Packed(packed, _) => packed.corners(i),
        }
    }

    fn count(&self) -> usize {
        match &self.0.mesh {
            Own::Whole(mesh) => mesh.tris.len(),
            Own::Packed(packed, _) => packed.count(),
        }
    }
}

/// What a [`Form`] gives as a whole at a place.
pub trait Part: Sized {
    fn of(form: &Form) -> &Self;
    fn moved(form: &Form, at: &Transform) -> Self;
}

impl Part for Mesh {
    fn of(form: &Form) -> &Mesh {
        form.whole()
    }

    fn moved(form: &Form, at: &Transform) -> Mesh {
        form.lent().moved(at)
    }
}

impl Part for PickIndex {
    fn of(form: &Form) -> &PickIndex {
        &form.0.index
    }

    fn moved(form: &Form, at: &Transform) -> PickIndex {
        let mesh = form.lent().moved(at);
        let vertices: Vec<DVec3> = form.0.vertices.iter().map(|&p| at.point(p)).collect();
        PickIndex::new(&mesh, &vertices)
    }
}

/// The mesh or the trees of a form at the place `at`. It can be read as the
/// thing itself; that makes it and keeps it, where it is not there. What is
/// asked for often, or of every component, has functions of its own here.
pub struct Placed<T> {
    form: Form,
    at: Option<Transform>,
    whole: OnceLock<T>,
    bounds: OnceLock<Option<(DVec3, DVec3)>>,
}

impl<T> std::fmt::Debug for Placed<T> {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let triangles = self.form.count();
        write!(to, "Placed({triangles} triangles, {:?})", self.at)
    }
}

impl<T: Part> Deref for Placed<T> {
    type Target = T;

    fn deref(&self) -> &T {
        match &self.at {
            None => T::of(&self.form),
            Some(at) => self.whole.get_or_init(|| T::moved(&self.form, at)),
        }
    }
}

impl<T> Placed<T> {
    fn new(form: Form, at: Option<Transform>) -> Placed<T> {
        Placed {
            form,
            at,
            whole: OnceLock::new(),
            bounds: OnceLock::new(),
        }
    }

    /// The same at the same place, for another shape.
    pub fn again(&self) -> Placed<T> {
        Placed::new(self.form.clone(), self.at)
    }

    /// The same moved on by the motion `t` (no mirror).
    pub fn placed(&self, t: &Transform) -> Placed<T> {
        let at = self.at.map_or(*t, |at| at.then(t));
        let moves = at != Transform::identity();
        Placed::new(self.form.clone(), moves.then_some(at))
    }
}

impl Placed<Mesh> {
    /// How many triangles it has.
    pub fn count(&self) -> usize {
        self.form.count()
    }

    /// Triangle `i`.
    pub fn tri(&self, i: usize) -> Tri {
        let mut tri = match &self.form.0.mesh {
            Own::Whole(mesh) => mesh.tris[i],
            Own::Packed(packed, _) => packed.tri(i),
        };
        if let Some(at) = &self.at {
            tri.p = tri.p.map(|p| at.point(p));
            tri.normal = at.direction(tri.normal);
        }
        tri
    }

    /// The whole mesh for once, for what goes over it and is done: it is not
    /// kept where it was not there.
    pub fn lent(&self) -> Cow<'_, Mesh> {
        match (&self.at, self.whole.get()) {
            (None, _) => self.form.lent(),
            (Some(_), Some(mesh)) => Cow::Borrowed(mesh),
            (Some(at), None) => Cow::Owned(self.form.lent().moved(at)),
        }
    }

    /// How many pieces its edges have.
    pub fn edge_count(&self) -> usize {
        match &self.form.0.mesh {
            Own::Whole(mesh) => mesh.edges.len(),
            Own::Packed(packed, _) => packed.edge_count(),
        }
    }

    /// Piece `i` of its edges, and the edge of the body it belongs to.
    pub fn edge(&self, i: usize) -> ([DVec3; 2], usize) {
        let (ends, of) = match &self.form.0.mesh {
            Own::Whole(mesh) => (mesh.edges[i], mesh.edge_of[i]),
            Own::Packed(packed, _) => packed.edge(i),
        };
        let there = |p: DVec3| self.at.map_or(p, |at| at.point(p));
        (ends.map(there), of as usize)
    }

    /// Every piece of its edges ([`Self::edge`]).
    pub fn each_edge(&self) -> impl Iterator<Item = ([DVec3; 2], usize)> + Clone + '_ {
        (0..self.edge_count()).map(|i| self.edge(i))
    }

    /// [`Mesh::bounds`], worked out once.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        *self.bounds.get_or_init(|| {
            let there = |p: DVec3| self.at.map_or(p, |at| at.point(p));
            let grown = |b: Option<(DVec3, DVec3)>, p: DVec3| {
                let p = there(p);
                Some(b.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))))
            };
            match &self.form.0.mesh {
                Own::Whole(mesh) => mesh.tris.iter().flat_map(|t| t.p).fold(None, grown),
                Own::Packed(packed, _) => packed.points().iter().copied().fold(None, grown),
            }
        })
    }

    /// The corners of every triangle, one after the other.
    pub fn each_corners(&self) -> impl Iterator<Item = [DVec3; 3]> + Clone + '_ {
        let there = |p: DVec3| self.at.map_or(p, |at| at.point(p));
        (0..self.count()).map(move |i| self.form.corners(i).map(there))
    }

    /// [`Mesh::volume`].
    pub fn volume(&self) -> f64 {
        self.each_corners()
            .map(|p| p[0].dot(p[1].cross(p[2])) / 6.0)
            .sum()
    }
}

impl Placed<PickIndex> {
    /// `ray` as seen from where the trees are.
    fn there(&self, ray: &Ray) -> Ray {
        self.at.map_or(*ray, |at| {
            let back = at.inverse();
            Ray {
                origin: back.point(ray.origin),
                dir: back.vector(ray.dir),
            }
        })
    }

    /// [`PickIndex::raycast`] on `mesh`, which is of the same shape.
    pub fn raycast(&self, mesh: &Placed<Mesh>, ray: &Ray) -> Option<(f64, usize)> {
        let at = |i: usize| mesh.form.corners(i);
        self.form.0.index.raycast_by(&at, &self.there(ray))
    }

    /// [`PickIndex::blocked`] by `mesh`, which is of the same shape.
    pub fn blocked(&self, mesh: &Placed<Mesh>, ray: &Ray, reach: f64) -> bool {
        let at = |i: usize| mesh.form.corners(i);
        (self.form.0.index).blocked_by(&at, &self.there(ray), reach)
    }

    /// Visits the vertices near the ray ([`kangal_kernel::bvh::Bvh::query`]).
    pub fn near_vertices(&self, ray: &Ray, radius: impl Fn(f64) -> f64, visit: impl FnMut(usize)) {
        let vertices = &self.form.0.index.vertices;
        vertices.query(&self.there(ray), radius, visit);
    }

    /// The same for the pieces of the edges.
    pub fn near_edges(&self, ray: &Ray, radius: impl Fn(f64) -> f64, visit: impl FnMut(usize)) {
        let edges = &self.form.0.index.edges;
        edges.query(&self.there(ray), radius, visit);
    }
}

#[cfg(test)]
#[path = "form_tests.rs"]
mod tests;
