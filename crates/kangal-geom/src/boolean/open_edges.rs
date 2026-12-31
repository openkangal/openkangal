// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges whose faces do not meet exactly, in the imprint
//! (docs/design/booleans.md, "Edges with a gap").
//!
//! An edge with a gap ([`crate::brep::Edge::gap`]) lies beside its two faces,
//! not in the line where they meet: there may be no such line. A face of the
//! other solid that crosses the edge gives one vertex on it, and the curves
//! in which that face meets the two faces end beside the vertex, each as far
//! off as its face is. [`OpenEdges`] knows for every such vertex which faces
//! pass how near, so that those curves, and no others, are taken to it; the
//! new edges get the distance as their own gap. Such a curve crosses the rim of
//! its face somewhere beside the vertex; it is ended clearly inside the rim, or
//! its last bit would run outside the face and cross the rim's own edge.
//!
//! What runs within the gap itself (an edge of the other solid through it, a
//! face along it) lies on neither face for certain. It is refused.
//!
//! Without such an edge there is no [`OpenEdges`] and nothing here is asked.

use super::imprint::Input;
use super::workspace::Workspace;
use super::{BooleanError, FaceRef};
use crate::brep::{EdgeId, FaceId};
use crate::curve::Curve;
use crate::intersect::signed_distance;
use crate::tol;
use glam::DVec3;
use std::collections::HashMap;
use std::f64::consts::TAU;

/// What a new gap is given over the distance measured.
const SPARE: f64 = 1.25;
/// Faces that cross an open edge's face at a smaller sine than this are not
/// taken to its vertices: the curve may pass many times the gap away.
const CROSSING: f64 = 0.2;
/// The same for a curve that runs into the open edge at a small angle: how far
/// its end may be moved along it to lie inside the rim, per gap.
const ALONG: f64 = 10.0;

/// A face that passes a vertex within `reach`.
struct Beside {
    operand: usize,
    face: FaceId,
    reach: f64,
    /// The open edges of the face at the vertex.
    edges: Vec<EdgeId>,
}

/// The edges with a gap of both solids, and the vertices on them.
pub(super) struct OpenEdges<'a, 'b> {
    inputs: &'a [Input<'b>; 2],
    /// The edges with a gap round each face.
    of_face: [HashMap<FaceId, Vec<EdgeId>>; 2],
    beside: HashMap<usize, Vec<Beside>>,
}

impl<'a, 'b> OpenEdges<'a, 'b> {
    /// `None` when every edge of both solids lies on its faces. `vmap`: the
    /// workspace vertices of the vertices of each.
    pub fn of(inputs: &'a [Input<'b>; 2], vmap: &[Vec<usize>; 2]) -> Option<OpenEdges<'a, 'b>> {
        let mut out = OpenEdges {
            inputs,
            of_face: [HashMap::new(), HashMap::new()],
            beside: HashMap::new(),
        };
        let mut any = false;
        for (k, inp) in inputs.iter().enumerate() {
            for (e, edge) in inp.solid.edges.iter().enumerate() {
                if edge.gap <= 0.0 {
                    continue;
                }
                any = true;
                for f in out.faces(k, e) {
                    let edges = out.of_face[k].entry(f).or_default();
                    edges.push(e);
                }
                // An end lies off the curve, and that off the faces.
                for v in [edge.start, edge.end] {
                    out.note(vmap[k][v], k, e, 2.0 * edge.reach());
                }
            }
        }
        any.then_some(out)
    }

    fn faces(&self, operand: usize, e: EdgeId) -> Vec<FaceId> {
        let mut faces = self.inputs[operand].edge_faces[e].to_vec();
        faces.retain(|&f| f != usize::MAX);
        faces.dedup();
        faces
    }

    fn note(&mut self, v: usize, operand: usize, e: EdgeId, reach: f64) {
        let faces = self.faces(operand, e);
        let known = self.beside.entry(v).or_default();
        for face in faces {
            match (known.iter_mut()).find(|b| (b.operand, b.face) == (operand, face)) {
                Some(b) => {
                    b.reach = b.reach.max(reach);
                    if !b.edges.contains(&e) {
                        b.edges.push(e);
                    }
                }
                None => known.push(Beside {
                    operand,
                    face,
                    reach,
                    edges: vec![e],
                }),
            }
        }
    }

    /// Notes that vertex `v` lies on edge `e` of an input.
    pub fn on_edge(&mut self, v: usize, operand: usize, e: EdgeId) {
        let reach = self.inputs[operand].solid.edges[e].reach();
        self.note(v, operand, e, reach);
    }

    /// The vertex where the open edge `e` goes through face `f` of the other
    /// solid at `p`: an end of the edge (`ends`, in the workspace) when that
    /// is as near as the edge is known.
    pub fn crossed(
        &mut self,
        ws: &mut Workspace,
        (operand, e): (usize, EdgeId),
        f: FaceId,
        ends: [usize; 2],
        p: DVec3,
    ) {
        let reach = 2.0 * self.inputs[operand].solid.edges[e].reach();
        let through = &self.inputs[1 - operand].solid.faces[f].surface;
        let end = ends.into_iter().find(|&v| {
            let q = ws.verts[v];
            q.distance(p) <= reach && signed_distance(through, q).abs() <= reach
        });
        let v = end.unwrap_or_else(|| ws.vertex(p));
        self.on_edge(v, operand, e);
    }

    /// Whether `p` is within the gap of an edge of face `f`.
    fn within_gap(&self, operand: usize, f: FaceId, p: DVec3) -> bool {
        let input = &self.inputs[operand];
        let edges = self.of_face[operand].get(&f);
        edges.into_iter().flatten().any(|&e| {
            let edge = &input.solid.edges[e];
            let reach = edge.reach();
            input.edge_boxes[e].contains(p, reach) && {
                let t = edge.curve.project_in(p, edge.t0, edge.t1);
                edge.eval(t).distance(p) <= reach
            }
        })
    }

    /// Refuses a point where an edge of the other solid goes through face
    /// `f` within the gap at its rim.
    pub fn clear(&self, operand: usize, f: FaceId, p: DVec3) -> Result<(), BooleanError> {
        match self.within_gap(operand, f, p) {
            true => Err(self.refused(
                operand,
                f,
                "an edge of the other body goes through the gap beside this face, \
                 where its neighbour does not meet it exactly",
            )),
            false => Ok(()),
        }
    }

    /// Refuses the span of a curve on face `f` that stays within the gap at
    /// its rim: on which side of the rim it runs is not known.
    pub fn clear_along(
        &self,
        operand: usize,
        f: FaceId,
        curve: &Curve,
        [ta, tb]: [f64; 2],
    ) -> Result<(), BooleanError> {
        let inside = |x: f64| self.within_gap(operand, f, curve.eval(ta + (tb - ta) * x));
        match [0.5, 0.25, 0.75, 0.1, 0.9].into_iter().all(inside) {
            true => Err(self.refused(
                operand,
                f,
                "the other body runs along the gap beside this face, \
                 where its neighbour does not meet it exactly",
            )),
            false => Ok(()),
        }
    }

    fn refused(&self, operand: usize, face: FaceId, what: &'static str) -> BooleanError {
        BooleanError::Imprint {
            face: FaceRef {
                operand: self.inputs[operand].op,
                face,
            },
            what,
        }
    }

    /// The parameter near `t` at which `curve` lies one gap inside the rims of
    /// its faces at a vertex. `None` where it does not come to lie so.
    fn inside_rim(&self, rims: &[&Beside], curve: &Curve, t: f64, reach: f64) -> Option<f64> {
        // The least of (depth - gap) over the open edges there.
        let over = |t: f64| {
            let p = curve.eval(t);
            (rims.iter())
                .flat_map(|b| b.edges.iter().map(move |&e| (b, e)))
                .map(|(b, e)| {
                    let input = &self.inputs[b.operand];
                    depth(input, b.face, e, p) - input.solid.edges[e].reach()
                })
                .fold(f64::INFINITY, f64::min)
        };
        let speed = curve.d1(t).length();
        let most = ALONG * reach / speed;
        let step = 0.1 * reach / speed;
        let mut x = t;
        for _ in 0..20 {
            let d = over(x);
            if d.abs() <= 0.1 * reach {
                return Some(x);
            }
            let slope = (over(x + step) - over(x - step)) / (2.0 * step);
            x -= d / slope;
            // Not a number either.
            if !((x - t).abs() <= most) {
                return None;
            }
        }
        None
    }

    /// Adds to `points`, the vertices on the curve in which faces `a` and `b`
    /// meet, those of `cands` that the curve passes only as near as one of
    /// the faces passes them.
    pub fn take_in(
        &self,
        ws: &Workspace,
        cands: &[usize],
        [a, b]: [FaceId; 2],
        (curve, [lo, hi], closed): (&Curve, [f64; 2], bool),
        points: &mut Vec<(f64, usize)>,
    ) {
        let surface = |k: usize, f: FaceId| &self.inputs[k].solid.faces[f].surface;
        let (sa, sb) = (surface(0, a), surface(1, b));
        let before = points.len();
        for &v in cands {
            let Some(beside) = self.beside.get(&v) else {
                continue;
            };
            let own =
                |b0: &&Beside| (b0.operand, b0.face) == (0, a) || (b0.operand, b0.face) == (1, b);
            let reach = (beside.iter().filter(own))
                .map(|b| b.reach)
                .fold(0.0, f64::max);
            if reach == 0.0 || points[..before].iter().any(|x| x.1 == v) {
                continue;
            }
            let p = ws.verts[v];
            // Both faces pass that near, and cross clearly: so does the curve.
            let near = |s| signed_distance(s, p).abs() <= reach;
            let normal = |s: &crate::surface::Surface| s.normal(s.project(p));
            let sine = normal(sa).cross(normal(sb)).length();
            if !(near(sa) && near(sb) && sine >= CROSSING) {
                continue;
            }
            let round = |t: f64| lo + (t - lo).rem_euclid(curve.period().unwrap_or(TAU));
            let t = if closed {
                round(curve.project(p))
            } else {
                curve.project_in(p, lo, hi)
            };
            if curve.eval(t).distance(p) <= 2.0 * reach / sine {
                let rims: Vec<&Beside> = beside.iter().filter(own).collect();
                let inside = self.inside_rim(&rims, curve, t, reach);
                let inside = match closed {
                    true => inside.map(round),
                    false => inside.filter(|t| (lo..=hi).contains(t)),
                };
                points.push((inside.unwrap_or(t), v));
            }
        }
        if points.len() > before {
            points.sort_by(|x, y| x.0.total_cmp(&y.0));
        }
    }
}

/// How far `p` lies inside the rim of its face at edge `e`, along the face.
fn depth(input: &Input, f: FaceId, e: EdgeId, p: DVec3) -> f64 {
    let (edge, face) = (&input.solid.edges[e], &input.solid.faces[f]);
    let t = edge.curve.project_in(p, edge.t0, edge.t1);
    let along = edge.curve.d1(t).normalize_or_zero();
    let along = match input.edge_faces[e][1] == f {
        true => -along,
        false => along,
    };
    let outward = face.normal(face.surface.project(p));
    (p - edge.eval(t)).dot(outward.cross(along))
}

/// The gap of an edge along `curve` over a range that is taken to the points
/// `ends`: none when it ends in them.
pub(super) fn gap_at_ends(curve: &Curve, range: [f64; 2], ends: [DVec3; 2]) -> f64 {
    let off = |k: usize| curve.eval(range[k]).distance(ends[k]);
    let off = off(0).max(off(1));
    if off > tol::LINEAR {
        SPARE * off
    } else {
        0.0
    }
}
