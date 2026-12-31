// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces one body has and the other has not
//! (docs/design/shape-compare.md, "Faces that changed").
//!
//! Names say which feature made a face, not whether it is where it was, so
//! the geometry decides: two faces are the same when each lies on the other's
//! surface, their boundaries run along each other, and the material is on the
//! same side.

use glam::DVec3;
use kangal_kernel::brep::{Edge, Face, Solid};
use kangal_kernel::geom::Mesh;
use kangal_kernel::interrupt;

/// Nearer than this (mm) is the same place: well below what is made or
/// drawn, well above what two computations of one curve differ by.
const SAME: f64 = 1e-4;
/// Two triangulations of one face differ by less than this part of its size.
const LOOSE: f64 = 0.03;
/// Points looked at along an edge and on a face.
const ALONG: usize = 5;
const INSIDE: usize = 12;

/// What is asked of a face, worked out once.
struct Traits<'a> {
    face: &'a Face,
    /// Its edges but the seams, and points along them.
    rim: Vec<&'a Edge>,
    along: Vec<DVec3>,
    /// Points on it.
    inside: Vec<DVec3>,
    lo: DVec3,
    hi: DVec3,
    middle: DVec3,
}

fn along(e: &Edge) -> impl Iterator<Item = DVec3> + '_ {
    (0..ALONG).map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / (ALONG - 1) as f64))
}

fn on_edge(e: &Edge, p: DVec3) -> bool {
    e.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p) <= SAME
}

fn traits<'a>(solid: &'a Solid, mesh: &Mesh) -> Vec<Traits<'a>> {
    let mut corners: Vec<Vec<[DVec3; 3]>> = vec![Vec::new(); solid.faces.len()];
    for t in &mesh.tris {
        if let Some(own) = corners.get_mut(t.face as usize) {
            own.push(t.p);
        }
    }
    let of = |(face, tris): (&'a Face, Vec<[DVec3; 3]>)| {
        let all: Vec<usize> = face.loops.iter().flatten().map(|c| c.edge).collect();
        let once = |e: &&usize| all.iter().filter(|x| x == e).count() == 1;
        let edges = all.iter().filter(once).filter_map(|&e| solid.edges.get(e));
        let rim: Vec<&Edge> = edges.filter(|e| !e.seam).collect();
        let along = rim.iter().flat_map(|e| along(e)).collect();
        let points: Vec<DVec3> = tris.iter().flatten().copied().collect();
        let step = (points.len() / INSIDE).max(1);
        let (mut area, mut middle) = (0.0, DVec3::ZERO);
        for [a, b, c] in &tris {
            let own = (*b - *a).cross(*c - *a).length();
            area += own;
            middle += (*a + *b + *c) / 3.0 * own;
        }
        let far = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let (lo, hi) = (points.iter()).fold(far, |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        Traits {
            face,
            rim,
            along,
            inside: points.into_iter().step_by(step).collect(),
            lo,
            hi,
            middle: if area > 0.0 { middle / area } else { lo },
        }
    };
    solid.faces.iter().zip(corners).map(of).collect()
}

impl Traits<'_> {
    /// Cheap: could they be the same face at all?
    fn may_be(&self, other: &Traits) -> bool {
        // A face without triangles is compared by its boundary alone.
        if self.inside.is_empty() || other.inside.is_empty() {
            return true;
        }
        let loose = SAME + LOOSE * (self.hi - self.lo).length();
        let near = |a: DVec3, b: DVec3| (a - b).abs().max_element() <= loose;
        near(self.lo, other.lo) && near(self.hi, other.hi) && near(self.middle, other.middle)
    }

    /// Does this face lie on the surface of `other`, its boundary along the
    /// other's?
    fn lies_on(&self, other: &Traits) -> bool {
        let points = self.along.iter().chain(&self.inside);
        let surface = &other.face.surface;
        points.clone().all(|p| surface.distance(*p) <= SAME)
            && (self.along.iter()).all(|p| other.rim.iter().any(|e| on_edge(e, *p)))
    }

    /// The outward normal at `p`, a point on it.
    fn normal(&self, p: DVec3) -> DVec3 {
        self.face.normal(self.face.surface.project(p))
    }

    fn same(&self, other: &Traits) -> bool {
        if !self.may_be(other) || !self.lies_on(other) || !other.lies_on(self) {
            return false;
        }
        let at = self.inside.first().or(self.along.first());
        at.is_none_or(|p| self.normal(*p).dot(other.normal(*p)) > 0.0)
    }
}

/// For every face of the two, whether the other has no such face.
pub(super) fn changed(old: (&Solid, &Mesh), new: (&Solid, &Mesh)) -> (Vec<bool>, Vec<bool>) {
    let (a, b) = (traits(old.0, old.1), traits(new.0, new.1));
    let mut left = vec![true; b.len()];
    let gone = a.iter().map(|f| {
        if interrupt::stopped() {
            return true;
        }
        match (0..b.len()).find(|&j| left[j] && f.same(&b[j])) {
            Some(j) => {
                left[j] = false;
                false
            }
            None => true,
        }
    });
    let gone = gone.collect();
    (gone, left)
}

/// Do the curves and points of two wires run along each other?
pub(super) fn same_lines(a: &Solid, b: &Solid) -> bool {
    let within = |a: &Solid, b: &Solid| {
        let on = |p: DVec3| b.edges.iter().any(|e| on_edge(e, p));
        let point = |p: &DVec3| b.vertices.iter().any(|q| q.distance(*p) <= SAME) || on(*p);
        a.edges.iter().all(|e| along(e).all(on)) && a.vertices.iter().all(point)
    };
    within(a, b) && within(b, a)
}

/// Do two meshes have the same triangles, in the same order?
pub(super) fn same_mesh(a: &Mesh, b: &Mesh) -> bool {
    let near = |(p, q): (&DVec3, &DVec3)| p.distance(*q) <= SAME;
    a.tris.len() == b.tris.len()
        && (a.tris.iter().zip(&b.tris)).all(|(s, t)| s.p.iter().zip(&t.p).all(near))
}
