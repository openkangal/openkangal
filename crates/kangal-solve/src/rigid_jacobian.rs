// SPDX-License-Identifier: AGPL-3.0-or-later
//! The derivatives of the equations between rigid bodies (rigid.rs,
//! docs/design/kinematics.md "Solver"): how each residual changes when a body
//! moves by a small translation and turns by a small rotation vector about
//! its own origin.
//!
//! The directions across a line or an axis that the residuals are measured
//! along belong to the body of that line: when it turns they turn with it,
//! so both bodies of a relation have their full share.

use crate::linalg::Qrcp;
use crate::rigid::{add, cross, off_line, scale, sub, turned_target, unit};
use crate::rigid::{Bases, Pose, Relation, Rigid, RigidOptions, V3};
use crate::track::Curves;

/// One equation's derivative: for a body, with its translation and turn.
pub(crate) type Row = Vec<(usize, V3, V3)>;

const NIL: V3 = [0.0; 3];

/// The rows of relation `r` at `poses`, in the order of its residuals.
pub(crate) fn rows(
    r: &Relation,
    curves: &Curves,
    poses: &[Pose],
    basis: Option<(V3, V3)>,
    out: &mut Vec<Row>,
) {
    let across = || {
        let (e1, e2) = basis.expect("a basis");
        [e1, e2]
    };
    match *r {
        Relation::PointPoint { a, b } => {
            let (ra, rb) = (poses[a.0].direction(a.1), poses[b.0].direction(b.1));
            for i in 0..3 {
                let e: V3 = std::array::from_fn(|k| if k == i { 1.0 } else { 0.0 });
                out.push(vec![
                    (a.0, e, cross(ra, e)),
                    (b.0, scale(e, -1.0), cross(e, rb)),
                ]);
            }
        }
        Relation::PointLine { a, b } => {
            let (ra, rb) = (poses[a.0].direction(a.1), poses[b.0].direction(b.1));
            let d = sub(poses[a.0].point(a.1), poses[b.0].point(b.1));
            for e in across() {
                out.push(vec![
                    (a.0, e, cross(ra, e)),
                    (b.0, scale(e, -1.0), add(cross(e, rb), cross(e, d))),
                ]);
            }
        }
        Relation::PointPlane { a, b, .. } => {
            let n = unit(poses[b.0].direction(b.2));
            let (ra, rb) = (poses[a.0].direction(a.1), poses[b.0].direction(b.1));
            let d = sub(poses[a.0].point(a.1), poses[b.0].point(b.1));
            out.push(vec![
                (a.0, n, cross(ra, n)),
                (b.0, scale(n, -1.0), add(cross(n, rb), cross(n, d))),
            ]);
        }
        Relation::LineDistance { a, b, .. } => {
            let (ra, rb) = (poses[a.0].direction(a.1), poses[b.0].direction(b.1));
            let d = sub(poses[a.0].point(a.1), poses[b.0].point(b.1));
            let (_, e) = off_line(d, poses[b.0].direction(b.2));
            out.push(vec![
                (a.0, e, cross(ra, e)),
                (b.0, scale(e, -1.0), add(cross(e, rb), cross(e, d))),
            ]);
        }
        Relation::Parallel { a, b, .. } => {
            let da = unit(poses[a.0].direction(a.1));
            for e in across() {
                out.push(vec![(a.0, NIL, cross(da, e)), (b.0, NIL, cross(e, da))]);
            }
        }
        Relation::Cosine { a, b, .. } => {
            let da = unit(poses[a.0].direction(a.1));
            let db = unit(poses[b.0].direction(b.1));
            out.push(vec![(a.0, NIL, cross(da, db)), (b.0, NIL, cross(db, da))]);
        }
        Relation::Untwisted { a, b } => {
            let (pa, pb) = (&poses[a.0], &poses[b.0]);
            let one = cross(pa.direction(a.1), pb.direction(b.2));
            let w = sub(one, cross(pa.direction(a.2), pb.direction(b.1)));
            out.push(vec![(a.0, NIL, w), (b.0, NIL, scale(w, -1.0))]);
        }
        Relation::Turned { a, b, axis, angle } => {
            let da = unit(poses[a.0].direction(a.1));
            let to = turned_target(poses, b, axis, angle);
            for e in across() {
                out.push(vec![(a.0, NIL, cross(da, e)), (b.0, NIL, cross(e, to))]);
            }
        }
        Relation::Linked(l) => {
            let mut row = Row::new();
            l.gradient(poses, &mut row);
            out.push(row);
        }
        Relation::Curved(c) => c.rows(curves, poses, basis, out),
    }
}

impl Rigid {
    /// The residuals at the poses now, the relation each belongs to, and
    /// the transposed Jacobian (one column per equation). A turn counts as
    /// the way a point `length` from the origin makes.
    pub(crate) fn linearise(
        &self,
        bases: &Bases,
        length: f64,
    ) -> (Vec<f64>, Vec<usize>, Vec<Vec<f64>>) {
        let (cols, n) = self.columns();
        let poses = self.poses();
        let (mut r, mut owner) = (Vec::new(), Vec::new());
        self.residuals(&poses, bases, &mut r, &mut owner);
        let mut list = Vec::with_capacity(r.len());
        for ((relation, _), basis) in self.relations.iter().zip(bases) {
            rows(relation, &self.curves, &poses, *basis, &mut list);
        }
        debug_assert_eq!(list.len(), r.len());
        let jt = list
            .iter()
            .map(|row| {
                let mut out = vec![0.0; n];
                for (body, t, w) in row {
                    let Some(c) = cols[*body] else { continue };
                    for k in 0..3 {
                        out[c + k] += t[k];
                        out[c + 3 + k] += w[k] / length;
                    }
                }
                out
            })
            .collect();
        (r, owner, jt)
    }

    /// The number of independent equations and of unknowns.
    pub(crate) fn rank(&self, options: &RigidOptions) -> (usize, usize) {
        let (_, n) = self.columns();
        let (_, _, jt) = self.linearise(&self.bases(&self.poses()), options.length.max(1e-9));
        if n == 0 || jt.is_empty() {
            return (0, n);
        }
        (Qrcp::with_tolerance(n, &jt, 1e-7).rank, n)
    }
}

#[cfg(test)]
#[path = "rigid_jacobian_tests.rs"]
mod tests;
