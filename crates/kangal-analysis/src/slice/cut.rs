// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces a plane cuts out of a solid, and the faces of the solid their
//! sides lie on.

use kangal_geom::boolean::{subtract, BooleanResult, Operand};
use kangal_geom::brep::{EdgeId, FaceId, Solid};
use kangal_geom::extents::along;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;
use kangal_geom::surface::Surface;
use kangal_geom::uv::{edge_samples, loop_points};
use kangal_volmesh::flat::Outline;
use std::collections::HashMap;

/// Straight pieces in a full circle.
const PIECES: usize = 1024;

/// How far such a circle is off, over its radius.
pub(crate) const OFF: f64 = 5e-6;

/// Why there is no cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoCut {
    /// A face lies in the plane: whether the body goes on there is not clear.
    FaceInPlane,
    Failed,
}

/// A solid without what lies above a plane.
pub(crate) struct Below {
    pub solid: Solid,
    /// Of each face the one it was; `None`: the plane made it.
    pub from: Vec<Option<FaceId>>,
    /// The faces in the plane.
    pub cut: Vec<FaceId>,
}

/// A face in the plane, in the axes of its frame.
#[derive(Clone, Debug)]
pub(crate) struct CutFace {
    pub outline: Outline,
    /// Of each way of its loops from point to point, the face of the solid it
    /// lies on.
    pub beside: Vec<Vec<Option<FaceId>>>,
}

/// From where to where a solid reaches along `z` of `plane`, from its origin.
pub(crate) fn heights(solid: &Solid, plane: &Frame) -> Option<[f64; 2]> {
    let own = *along(solid, &[plane.z])?.0.first()?;
    let at = plane.origin.dot(plane.z);
    Some([own[0] - at, own[1] - at])
}

/// `solid` without what lies above `plane`; `None`: nothing is left.
pub(crate) fn below(solid: &Solid, plane: &Frame) -> Result<Option<Below>, NoCut> {
    let (z, at) = (plane.z, plane.origin);
    let far = kangal_geom::extents::extents(solid)
        .map(|e| e.lo.distance(at).max(e.hi.distance(at)))
        .ok_or(NoCut::Failed)?;
    let size = 4.0 * far + 10.0;
    let corner = Frame {
        origin: at - (plane.x + plane.y) * size,
        ..*plane
    };
    let cutter = make_box(&corner, 2.0 * size, 2.0 * size, size).map_err(|_| NoCut::Failed)?;
    let (rest, history) = match subtract(solid, &cutter) {
        Ok(BooleanResult::Solid { solid, history }) => (solid, history),
        Ok(BooleanResult::Empty) => return Ok(None),
        Err(_) => return Err(NoCut::Failed),
    };
    let (mut from, mut cut) = (Vec::new(), Vec::new());
    for (n, f) in rest.faces.iter().enumerate() {
        let origin = history.faces.get(n).ok_or(NoCut::Failed)?;
        let of_cutter = origin.source.operand == Operand::B;
        from.push((!of_cutter).then_some(origin.source.face));
        let Surface::Plane(p) = &f.surface else {
            continue;
        };
        let outward = if f.reversed { -1.0 } else { 1.0 };
        let up = outward * p.normal().dot(z);
        if up < 1.0 - 1e-9 || (p.origin - at).dot(z).abs() > 1e-6 {
            continue;
        }
        if !of_cutter || !origin.merged.is_empty() {
            return Err(NoCut::FaceInPlane);
        }
        cut.push(n);
    }
    Ok(Some(Below {
        solid: rest,
        from,
        cut,
    }))
}

/// The faces of `below` in its `plane`.
pub(crate) fn faces(below: &Below, plane: &Frame) -> Vec<CutFace> {
    let solid = &below.solid;
    let samples = edge_samples(solid, PIECES);
    let mut on: HashMap<EdgeId, Vec<FaceId>> = HashMap::new();
    for (n, f) in solid.faces.iter().enumerate() {
        for c in f.loops.iter().flatten() {
            on.entry(c.edge).or_default().push(n);
        }
    }
    let of = |n: &FaceId| {
        let loops = &solid.faces[*n].loops;
        let outline = Outline {
            loops: (loops.iter())
                .map(|l| {
                    let own = loop_points(l, &samples)
                        .into_iter()
                        .map(|p| p - plane.origin);
                    own.map(|p| [p.dot(plane.x), p.dot(plane.y)]).collect()
                })
                .collect(),
        };
        let beside = loops.iter().map(|l| {
            let mut ways = Vec::new();
            for c in l {
                let other = on[&c.edge].iter().find(|f| *f != n);
                let own = other.and_then(|f| below.from[*f]);
                let count = samples[c.edge].len().saturating_sub(1);
                ways.extend(std::iter::repeat_n(own, count));
            }
            ways
        });
        CutFace {
            beside: beside.collect(),
            outline,
        }
    };
    below.cut.iter().map(of).collect()
}
