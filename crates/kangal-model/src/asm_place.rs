// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a new part of a product begins (docs/design/component-state.md,
//! "A new part on a face"): its origin and axes on the face clicked.

use glam::{DMat3, DVec3};
use kangal_kernel::brep::{Curve, Solid};
use kangal_kernel::transform::Transform;

/// The frame a part made on flat face `face` of `solid` has: its origin at
/// `clicked` (or at the middle of the face's corners), z out of the material,
/// x along the longest straight edge of the face. `None`: the face is not
/// flat.
pub fn frame_on(solid: &Solid, face: usize, clicked: Option<DVec3>) -> Option<Transform> {
    let face = solid.faces.get(face)?;
    let plane = face.plane()?;
    let z = plane.normal().try_normalize()?;
    let edges = || {
        face.loops
            .iter()
            .flatten()
            .filter_map(|c| solid.edges.get(c.edge))
    };
    let ends = |e: &kangal_kernel::brep::Edge| (e.eval(e.t0), e.eval(e.t1));
    let origin = clicked.or_else(|| {
        let (lo, hi) = edges().flat_map(|e| <[DVec3; 2]>::from(ends(e))).fold(
            None,
            |all: Option<(DVec3, DVec3)>, p| match all {
                Some((lo, hi)) => Some((lo.min(p), hi.max(p))),
                None => Some((p, p)),
            },
        )?;
        Some((lo + hi) / 2.0)
    });
    let origin = origin.unwrap_or(plane.origin);
    // Onto the face: a click lies on its picture, which is only near it.
    let origin = origin - z * (origin - plane.origin).dot(z);
    let along = edges()
        .filter(|e| matches!(e.curve, Curve::Line(_)))
        .map(|e| {
            let (a, b) = ends(e);
            b - a
        })
        // Of equally long ones the first.
        .reduce(|a, b| {
            if b.length() > a.length() * (1.0 + 1e-9) {
                b
            } else {
                a
            }
        });
    let along = along.map(|d| d - z * d.dot(z));
    let mut x = along
        .and_then(DVec3::try_normalize)
        .unwrap_or_else(|| z.any_orthonormal_vector());
    // Towards the positive axis, whichever way the edge runs.
    let most = x.abs().max_element();
    if (0..3)
        .find(|&k| x[k].abs() > most - 1e-9)
        .is_some_and(|k| x[k] < 0.0)
    {
        x = -x;
    }
    Transform::from_parts(DMat3::from_cols(x, z.cross(x), z), origin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};

    fn towards(solid: &Solid, n: DVec3) -> usize {
        let faces = solid.faces.iter();
        let normals = faces.map(|f| f.plane().map(|p| p.normal()));
        normals
            .into_iter()
            .position(|p| p.is_some_and(|p| p.dot(n) > 0.999))
            .unwrap()
    }

    /// On the side of a block of 60 x 20 x 10: z out of it, x along the 60.
    #[test]
    fn a_part_stands_on_the_face_clicked() {
        let block = make_box(&Frame::WORLD, 60.0, 20.0, 10.0).unwrap();
        let side = towards(&block, DVec3::Y);
        let t = frame_on(&block, side, Some(DVec3::new(12.0, 20.4, 3.0))).unwrap();
        assert!((t.translation - DVec3::new(12.0, 20.0, 3.0)).length() < 1e-9);
        assert!((t.vector(DVec3::Z) - DVec3::Y).length() < 1e-9);
        assert!((t.vector(DVec3::X) - DVec3::X).length() < 1e-9);
        assert!((t.rot.determinant() - 1.0).abs() < 1e-9);
        let middle = frame_on(&block, side, None).unwrap().translation;
        assert!((middle - DVec3::new(30.0, 20.0, 5.0)).length() < 1e-9);
    }

    #[test]
    fn a_round_end_has_no_edge_to_go_by_and_a_wall_no_frame() {
        let pin = make_cylinder(&Frame::WORLD, 5.0, 30.0).unwrap();
        let top = towards(&pin, DVec3::Z);
        let t = frame_on(&pin, top, Some(DVec3::new(1.0, 1.0, 30.0))).unwrap();
        assert!((t.vector(DVec3::Z) - DVec3::Z).length() < 1e-9);
        assert!(t.vector(DVec3::X).z.abs() < 1e-9);
        let faces = 0..pin.faces.len();
        let wall = faces.into_iter().find(|f| pin.faces[*f].plane().is_none());
        assert!(frame_on(&pin, wall.unwrap(), None).is_none());
    }
}
