// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces and edges joined for the mesh only. The part keeps its slivers, short
//! edges and fillets that run out; the mesh goes over them as if they belonged
//! to what lies beside them. They are drawn together as small details are
//! ([`crate::leave_out`]), but with a limit of their own at every place: named by
//! hand, or found by a rule where the surface goes on smoothly.
//!
//! What carries a load or a support stays: an edge between faces with unlike
//! conditions is never moved, so a load acts on the area it was put on.
//!
//! Design: `docs/design/mesh-joined-faces.md`.

mod details;
mod limits;

pub use details::{details, Detail, Details, Gone};
pub(crate) use limits::{Draw, Limits};

use crate::{MeshError, MeshOptions};
use kangal_geom::brep::{EdgeId, FaceId, Solid};
use kangal_geom::geom::Mesh;

/// What is joined for the mesh, and what has to stay.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Joined {
    /// Slivers, short edges and thin ends are joined with what lies beside them
    /// where the surface goes on smoothly.
    pub by_rule: bool,
    /// Faces joined by hand, each group with each other; a face alone with
    /// whatever is beside it.
    pub faces: Vec<Vec<FaceId>>,
    /// Edges joined by hand: a short one becomes a point.
    pub edges: Vec<EdgeId>,
    /// Places with a length of their own below which details are left out.
    pub lengths: Vec<DetailLength>,
    /// The faces of each load, support and connection. They count only when
    /// something is joined.
    pub conditions: Vec<Vec<FaceId>>,
}

/// Below which length details are left out on some faces and edges.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetailLength {
    pub faces: Vec<FaceId>,
    pub edges: Vec<EdgeId>,
    /// 0: every detail there stays, whatever is said elsewhere.
    pub length: f64,
}

/// A face joined by hand turns by less than this (cosine to its mean normal):
/// the half of a bore does not count, a quarter of a circle does.
const BENDS: f64 = 0.55;

impl Joined {
    /// Is anything asked for? The conditions alone ask for nothing.
    pub fn is_set(&self) -> bool {
        let by_hand = !self.faces.is_empty() || !self.edges.is_empty();
        self.by_rule || by_hand || !self.lengths.is_empty()
    }

    pub(crate) fn check(&self, solid: &Solid) -> Result<(), MeshError> {
        let faces = (self.faces.iter().chain(&self.conditions).flatten())
            .chain(self.lengths.iter().flat_map(|l| &l.faces));
        let edges = (self.edges.iter()).chain(self.lengths.iter().flat_map(|l| &l.edges));
        let bad = |what: String| Err(MeshError::BadInput(what));
        if let Some(f) = faces.into_iter().find(|f| **f >= solid.faces.len()) {
            return bad(format!("the solid has no face {f} to join"));
        }
        if let Some(e) = edges.into_iter().find(|e| **e >= solid.edges.len()) {
            return bad(format!("the solid has no edge {e} to join"));
        }
        let usable = |l: &DetailLength| l.length.is_finite() && l.length >= 0.0;
        if !self.lengths.iter().all(usable) {
            return bad("the length below which details are left out must not be negative".into());
        }
        Ok(())
    }

    /// The conditions on face `f`, by their numbers.
    pub(crate) fn on(&self, f: FaceId) -> impl Iterator<Item = usize> + '_ {
        let with = move |(i, faces): (usize, &Vec<FaceId>)| faces.contains(&f).then_some(i);
        self.conditions.iter().enumerate().filter_map(with)
    }
}

/// The width of each face of `tess`, twice its area over its outline, and the
/// unit mean of its normals.
fn widths(solid: &Solid, tess: &Mesh) -> Vec<(f64, glam::DVec3)> {
    let mut area = vec![(0.0, glam::DVec3::ZERO); solid.faces.len()];
    for t in &tess.tris {
        let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
        let own = &mut area[t.face as usize];
        own.0 += 0.5 * n.length();
        own.1 += n;
    }
    let outline = |f: usize| -> f64 {
        let edges = solid.faces[f].loops.iter().flatten();
        let real = edges.filter(|c| !solid.edges[c.edge].seam);
        real.map(|c| limits::length(&solid.edges[c.edge])).sum()
    };
    let of = |(f, (a, n)): (usize, (f64, glam::DVec3))| {
        let round = outline(f);
        let width = if round > 0.0 {
            2.0 * a / round
        } else {
            f64::INFINITY
        };
        (width, n.normalize_or_zero())
    };
    area.into_iter().enumerate().map(of).collect()
}

/// The faces joined by hand that are narrower than an element: they are to go,
/// so how they bend asks for no small elements. Empty when there are none.
pub(crate) fn going(solid: &Solid, tess: &Mesh, opts: &MeshOptions) -> Vec<bool> {
    let picked = opts.joined.faces.iter().flatten();
    let mut out = vec![false; solid.faces.len()];
    picked.for_each(|f| out[*f] = true);
    if !out.contains(&true) {
        return Vec::new();
    }
    let widths = widths(solid, tess);
    for (own, (width, _)) in out.iter_mut().zip(&widths) {
        *own &= *width < opts.size;
    }
    for t in &tess.tris {
        let f = t.face as usize;
        if out[f] && t.normal.dot(widths[f].1) < BENDS {
            out[f] = false;
        }
    }
    out
}

/// Is `e` an end of one of the faces that are `going`, no longer than an
/// element? Its bend goes with them.
pub(crate) fn ends_one(solid: &Solid, going: &[bool], e: EdgeId, size: f64) -> bool {
    !going.is_empty()
        && limits::length(&solid.edges[e]) < size
        && solid.edge_faces(e).iter().any(|f| going[*f])
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
