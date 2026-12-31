// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges of a body chosen by what they are and where they run.

use crate::brep::{EdgeId, Solid};
use crate::curve::Curve;
use crate::tol;
use glam::DVec3;

/// The curves an edge may lie on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    Any,
    Line,
    Circle,
    /// Neither a line nor a circle.
    Other,
}

impl EdgeKind {
    fn holds(self, curve: &Curve) -> bool {
        match self {
            EdgeKind::Any => true,
            EdgeKind::Line => matches!(curve, Curve::Line(_)),
            EdgeKind::Circle => matches!(curve, Curve::Circle(_)),
            EdgeKind::Other => !matches!(curve, Curve::Line(_) | Curve::Circle(_)),
        }
    }
}

/// The edges of `solid` of a kind, without seams. With a direction `along`
/// (zero: any), only lines that run along it and circles about it.
pub fn edges_of(solid: &Solid, kind: EdgeKind, along: DVec3) -> Vec<EdgeId> {
    let along = (along.length() > tol::LINEAR).then(|| along.normalize());
    let chosen = |e: &EdgeId| {
        let edge = &solid.edges[*e];
        !edge.seam && kind.holds(&edge.curve) && along.is_none_or(|d| runs_along(&edge.curve, d))
    };
    (0..solid.edges.len()).filter(chosen).collect()
}

/// A line along `d`, or a circle about an axis along `d`.
fn runs_along(curve: &Curve, d: DVec3) -> bool {
    let axis = match curve {
        Curve::Line(l) => l.dir,
        Curve::Circle(k) => k.normal(),
        _ => return false,
    };
    axis.normalize().cross(d).length() <= 1e-9
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Frame;

    #[test]
    fn a_cylinder_has_two_circles_about_its_axis() {
        let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        let can = crate::primitive::make_cylinder(&frame, 5.0, 20.0).unwrap();
        assert_eq!(edges_of(&can, EdgeKind::Any, DVec3::ZERO).len(), 2);
        assert_eq!(edges_of(&can, EdgeKind::Circle, DVec3::Z).len(), 2);
        assert!(edges_of(&can, EdgeKind::Circle, DVec3::X).is_empty());
        assert!(edges_of(&can, EdgeKind::Line, DVec3::ZERO).is_empty());
    }
}
