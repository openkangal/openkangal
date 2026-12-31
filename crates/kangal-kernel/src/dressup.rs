// SPDX-License-Identifier: AGPL-3.0-or-later
//! Helpers shared by the edge dress-ups, fillet and chamfer
//! (docs/design/fillet.md, docs/design/chamfer.md): the edge and face
//! queries both run on the input solid, tangent propagation, and the
//! bookkeeping that unites the tools and carries every face's origin
//! through the booleans.

use crate::boolean::{unite, BooleanError, BooleanResult, History, Operand};
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use glam::DVec3;

/// Two directions within this angle (radians) are tangent-continuous.
pub(crate) const TANGENT: f64 = 1e-7;

/// Where a face of an intermediate result comes from, first the source:
/// an input face, or a face of a tool tagged `T`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Src<T> {
    Input(FaceId),
    Tool(T),
}

/// The sources of a face of an intermediate result, and whether an input
/// face it comes from was changed (split, merged or trimmed).
#[derive(Clone, Debug)]
pub(crate) struct Origin<T> {
    pub srcs: Vec<Src<T>>,
    pub modified: bool,
}

/// The outgoing unit tangent of edge `e` at its vertex `v`.
pub(crate) fn out_dir(solid: &Solid, e: EdgeId, v: VertexId) -> DVec3 {
    let edge = &solid.edges[e];
    if edge.start == v {
        edge.curve.d1(edge.t0).normalize_or_zero()
    } else {
        -edge.curve.d1(edge.t1).normalize_or_zero()
    }
}

/// The faces using edge `e`, with whether each uses it reversed.
pub(crate) fn uses(solid: &Solid, e: EdgeId) -> Vec<(FaceId, bool)> {
    let mut out = Vec::new();
    for (f, face) in solid.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            if ce.edge == e {
                out.push((f, ce.reversed));
            }
        }
    }
    out
}

/// Whether edges `a` and `b` lie on a common face.
pub(crate) fn share_face(solid: &Solid, a: EdgeId, b: EdgeId) -> bool {
    let fa = solid.edge_faces(a);
    solid.edge_faces(b).iter().any(|f| fa.contains(f))
}

/// Whether edges `a` and `b` continue each other tangentially at `v`.
pub(crate) fn tangent(solid: &Solid, a: EdgeId, b: EdgeId, v: VertexId) -> bool {
    (out_dir(solid, a, v) + out_dir(solid, b, v)).length() <= TANGENT && share_face(solid, a, b)
}

/// The edges without repeats, in their order.
pub(crate) fn unique(edges: &[EdgeId]) -> Vec<EdgeId> {
    let mut out: Vec<EdgeId> = Vec::new();
    for &e in edges {
        if !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

/// The edges that continue edge `e` tangentially at one of its vertices,
/// each once, those at its start first.
pub(crate) fn continuations(solid: &Solid, e: EdgeId) -> Vec<EdgeId> {
    let edge = &solid.edges[e];
    let mut out = Vec::new();
    if edge.is_closed() || edge.seam {
        return out;
    }
    for v in [edge.start, edge.end] {
        for (f, other) in solid.edges.iter().enumerate() {
            if f == e || other.seam || other.is_closed() || out.contains(&f) {
                continue;
            }
            if (other.start == v || other.end == v) && tangent(solid, e, f, v) {
                out.push(f);
            }
        }
    }
    out
}

/// The requested edges (without repeats) followed by their tangent
/// continuations, breadth first.
pub(crate) fn propagate(solid: &Solid, edges: &[EdgeId]) -> Vec<EdgeId> {
    let mut out = unique(edges);
    let mut k = 0;
    while k < out.len() {
        for f in continuations(solid, out[k]) {
            if !out.contains(&f) {
                out.push(f);
            }
        }
        k += 1;
    }
    out
}

/// The outward normal of `face` at `p` and the direction into the face
/// perpendicular to the edge (tangent `t`) it uses, `reversed` or not.
pub(crate) fn local(
    solid: &Solid,
    face: FaceId,
    reversed: bool,
    p: DVec3,
    t: DVec3,
) -> (DVec3, DVec3) {
    let f = &solid.faces[face];
    let n = f.normal(f.surface.project(p));
    let tf = if reversed { -t } else { t };
    (n, n.cross(tf).normalize())
}

/// The point where three planes (through `o[i]` with normals `n[i]`) meet.
pub(crate) fn three_planes(o: [DVec3; 3], n: [DVec3; 3]) -> Option<DVec3> {
    let det = n[0].dot(n[1].cross(n[2]));
    if det.abs() <= 1e-9 {
        return None;
    }
    let d = [n[0].dot(o[0]), n[1].dot(o[1]), n[2].dot(o[2])];
    Some((n[1].cross(n[2]) * d[0] + n[2].cross(n[0]) * d[1] + n[0].cross(n[1]) * d[2]) / det)
}

/// Unites the tools; every face of the union with the tags of the tool faces
/// it lies on (the source first). `None` without tools.
#[allow(clippy::type_complexity)]
pub(crate) fn unite_all<T: Copy>(
    tools: Vec<(Solid, Vec<T>)>,
) -> Result<Option<(Solid, Vec<Vec<T>>)>, BooleanError> {
    let mut it = tools.into_iter();
    let Some((first, tags)) = it.next() else {
        return Ok(None);
    };
    let mut acc = first;
    let mut acc_tags: Vec<Vec<T>> = tags.into_iter().map(|t| vec![t]).collect();
    for (s, tags) in it {
        // The union of two non-empty solids is never empty.
        let BooleanResult::Solid { solid, history } = unite(&acc, &s)? else {
            unreachable!("the union of non-empty solids is not empty");
        };
        let lookup = |op: Operand, f: FaceId| -> Vec<T> {
            match op {
                Operand::A => acc_tags[f].clone(),
                Operand::B => vec![tags[f]],
            }
        };
        let new: Vec<Vec<T>> = history
            .faces
            .iter()
            .map(|h| {
                std::iter::once(&h.source)
                    .chain(&h.merged)
                    .flat_map(|r| lookup(r.operand, r.face))
                    .collect()
            })
            .collect();
        acc = solid;
        acc_tags = new;
    }
    Ok(Some((acc, acc_tags)))
}

/// The origins of the faces of a boolean result whose operand A had
/// `origins` and operand B (the tools) `tags`.
pub(crate) fn compose<T: Copy + PartialEq>(
    history: &History,
    origins: &[Origin<T>],
    tags: &[Vec<T>],
) -> Vec<Origin<T>> {
    history
        .faces
        .iter()
        .map(|h| {
            let mut srcs = Vec::new();
            let mut modified = h.split || !h.merged.is_empty();
            for r in std::iter::once(&h.source).chain(&h.merged) {
                match r.operand {
                    Operand::A => {
                        srcs.extend(origins[r.face].srcs.iter().copied());
                        modified |= origins[r.face].modified;
                    }
                    Operand::B => srcs.extend(tags[r.face].iter().map(|&t| Src::Tool(t))),
                }
            }
            let mut seen = Vec::new();
            srcs.retain(|s| {
                let new = !seen.contains(s);
                seen.push(*s);
                new
            });
            Origin { srcs, modified }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Plane;
    use crate::prism::prism;
    use crate::profile::{find_loops, regions, Curve2};
    use glam::DVec2;

    fn seg(a: (f64, f64), b: (f64, f64)) -> Curve2 {
        Curve2::Line {
            a: DVec2::new(a.0, a.1),
            b: DVec2::new(b.0, b.1),
        }
    }

    fn arc(c: (f64, f64), s: (f64, f64), e: (f64, f64)) -> Curve2 {
        Curve2::Arc {
            center: DVec2::new(c.0, c.1),
            start: DVec2::new(s.0, s.1),
            end: DVec2::new(e.0, e.1),
        }
    }

    fn pad(curves: &[Curve2], h: f64) -> Solid {
        let regs = regions(&find_loops(curves, 1e-9));
        prism(&Plane::XY, &regs, 0.0, h).0
    }

    /// The edge from `a` to `b` (either direction).
    fn edge(s: &Solid, a: [f64; 3], b: [f64; 3]) -> EdgeId {
        let (a, b) = (DVec3::from(a), DVec3::from(b));
        let near = |p: DVec3, q: DVec3| (p - q).length() < 1e-6;
        (0..s.edges.len())
            .find(|&e| {
                let (p, q) = (s.vertices[s.edges[e].start], s.vertices[s.edges[e].end]);
                (near(p, a) && near(q, b)) || (near(p, b) && near(q, a))
            })
            .expect("no such edge")
    }

    /// A stadium plate (two lines and two half circles, padded 3): picking
    /// one top line propagates round the whole tangent loop of four edges,
    /// the picked edge first and no edge twice; picking it twice changes
    /// nothing.
    #[test]
    fn propagation_runs_round_a_tangent_loop_once() {
        let s = pad(
            &[
                seg((0.0, -2.0), (6.0, -2.0)),
                arc((6.0, 0.0), (6.0, -2.0), (6.0, 2.0)),
                seg((6.0, 2.0), (0.0, 2.0)),
                arc((0.0, 0.0), (0.0, 2.0), (0.0, -2.0)),
            ],
            3.0,
        );
        let top = edge(&s, [0.0, -2.0, 3.0], [6.0, -2.0, 3.0]);
        let loop4 = propagate(&s, &[top]);
        assert_eq!(loop4.len(), 4, "{loop4:?}");
        assert_eq!(loop4[0], top);
        assert_eq!(unique(&loop4), loop4);
        assert_eq!(propagate(&s, &[top, top]), loop4);
        // Every one is at z = 3 (the bottom loop is not tangent to it).
        for &e in &loop4 {
            let ed = &s.edges[e];
            assert!((s.vertices[ed.start].z - 3.0).abs() < 1e-9);
        }
        // A vertical edge has no tangent continuation.
        let side = edge(&s, [0.0, -2.0, 0.0], [0.0, -2.0, 3.0]);
        assert!(continuations(&s, side).is_empty());
    }

    #[test]
    fn three_planes_meet_in_a_point_or_none() {
        let o = [
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 2.0, 0.0),
            DVec3::new(0.0, 0.0, 3.0),
        ];
        let p = three_planes(o, [DVec3::X, DVec3::Y, DVec3::Z]).unwrap();
        assert!((p - DVec3::new(1.0, 2.0, 3.0)).length() < 1e-12);
        assert!(three_planes(o, [DVec3::X, DVec3::Y, DVec3::X]).is_none());
    }
}
