// SPDX-License-Identifier: AGPL-3.0-or-later
//! The corner a fillet or chamfer is made in, across the middle of its first
//! edge: where its grips stand (grip.rs).

use super::*;

/// Across the middle of an edge.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    /// On the edge.
    pub at: DVec3,
    /// The two faces, each the unit direction from the edge into it: first the
    /// face that uses the edge in its own direction.
    pub into: [DVec3; 2],
    pub edge: EdgeId,
}

impl Corner {
    /// The angle between the faces, on the side the dress-up works in.
    pub fn angle(&self) -> f64 {
        self.into[0].dot(self.into[1]).clamp(-1.0, 1.0).acos()
    }

    /// The direction from the edge to the middle of a round, and how far that
    /// is for a radius of 1 mm; `None` where the faces are nearly in line or
    /// on each other.
    pub fn round(&self) -> Option<(DVec3, f64)> {
        let dir = (self.into[0] + self.into[1]).try_normalize()?;
        let sin = (self.angle() / 2.0).sin();
        (sin > 0.05 && sin < 0.98).then(|| (dir, 1.0 / sin - 1.0))
    }
}

/// The corner at the first edge the `objects` of a dress-up name in `body`.
pub fn corner(doc: &Document, body: &Body, objects: &[ChamferObject]) -> Option<Corner> {
    let edge = resolve_objects(doc, body, objects, &mut Lost::default())
        .first()?
        .0;
    let (at, along) = edge_probe(&body.solid, edge);
    let (first, second) = edge_normals(&body.solid, edge, at);
    // A face lies to the left of its boundary, seen from outside.
    let into = [first.cross(along), second.cross(-along)];
    let into = [into[0].try_normalize()?, into[1].try_normalize()?];
    Some(Corner { at, into, edge })
}

/// The directions length 1 and length 2 of `chamfer` lie in at `corner`.
pub fn lengths(doc: &Document, body: &Body, chamfer: &Chamfer, corner: &Corner) -> [DVec3; 2] {
    let own = resolve_objects(doc, body, &chamfer.flipped, &mut Lost::default());
    let flipped = own.iter().any(|r| r.0 == corner.edge);
    let [a, b] = corner.into;
    match chamfer.reversed ^ flipped {
        true => [b, a],
        false => [a, b],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Faces at `angle` across an edge along z, one of them along x.
    fn at(angle: f64) -> Corner {
        Corner {
            at: DVec3::ZERO,
            into: [DVec3::X, DVec3::new(angle.cos(), angle.sin(), 0.0)],
            edge: 0,
        }
    }

    #[test]
    fn the_middle_of_a_round_of_5_mm() {
        // r (1 / sin(a / 2) - 1), worked out by hand.
        for (deg, want) in [(60.0_f64, 5.0), (90.0, 2.071_068), (120.0, 0.773_503)] {
            let (dir, per) = at(deg.to_radians()).round().unwrap();
            assert!((5.0 * per - want).abs() < 1e-6, "{deg}: {}", 5.0 * per);
            let half = (deg / 2.0).to_radians();
            assert!(dir.distance(DVec3::new(half.cos(), half.sin(), 0.0)) < 1e-12);
        }
    }

    #[test]
    fn faces_nearly_in_line_have_no_arrow() {
        assert!(at(179_f64.to_radians()).round().is_none());
    }
}
