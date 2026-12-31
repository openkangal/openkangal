// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where faces that move meet faces that stay.

use kangal_implicit::{BrepDistance, DistanceLeaf};
use kangal_kernel::brep::Solid;

/// Below this cosine of half the bend an edge is sharp (some 5 degrees).
const SHARP: f64 = 0.999;

/// The faces outside `moving` that share an edge with one of them at which
/// the body does not stick out: smooth, or a hollow. `step` is a length far
/// below the size of the body, mm.
pub(in crate::forms) fn bound(
    solid: &Solid,
    distance: &BrepDistance,
    moving: &[usize],
    step: f64,
) -> Vec<usize> {
    let mut out = Vec::new();
    for (e, edge) in solid.edges.iter().enumerate().filter(|(_, e)| !e.seam) {
        let faces = solid.edge_faces(e);
        let stays = |f: &&usize| !moving.contains(f);
        if faces.iter().all(|f| moving.contains(f)) || faces.iter().all(|f| stays(&f)) {
            continue;
        }
        let p = edge.eval(0.5 * (edge.t0 + edge.t1));
        let normals = faces.iter().map(|f| {
            let face = &solid.faces[*f];
            face.normal(face.surface.project(p))
        });
        let middle = normals.sum::<glam::DVec3>().normalize_or_zero();
        // Inwards from an edge that sticks out the faces are nearer than it.
        let sticks_out = distance.eval(p - middle * step) > -SHARP * step;
        if !sticks_out {
            out.extend(faces.iter().filter(stays));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};

    /// The step between a disc and the shaft on it is a hollow, its rim not.
    #[test]
    fn a_hollow_binds_and_a_rim_does_not() {
        let disc = make_cylinder(&Frame::WORLD, 10.0, 5.0).unwrap();
        let shaft = Frame {
            origin: DVec3::Z * 5.0,
            ..Frame::WORLD
        };
        let shaft = make_cylinder(&shaft, 4.0, 20.0).unwrap();
        let solid = kangal_kernel::boolean::unite(&disc, &shaft).unwrap();
        let solid = solid.solid().unwrap().clone();
        let distance = BrepDistance::new("in0", &solid).unwrap();
        let radius_at = |p: DVec3| {
            let near = |f: &usize| {
                let own = &solid.faces[*f];
                own.surface.eval(own.surface.project(p)).distance(p) < 1e-6
                    && own.normal(own.surface.project(p)).z.abs() < 0.5
            };
            (0..solid.faces.len()).find(near).unwrap()
        };
        let (rim, side) = (
            radius_at(DVec3::new(10.0, 0.0, 2.0)),
            radius_at(DVec3::new(4.0, 0.0, 15.0)),
        );
        assert_eq!(bound(&solid, &distance, &[side], 0.01).len(), 1);
        assert!(bound(&solid, &distance, &[rim], 0.01).is_empty());
        let all: Vec<usize> = (0..solid.faces.len()).collect();
        assert!(bound(&solid, &distance, &all, 0.01).is_empty());
    }

    #[test]
    fn a_block_binds_nothing() {
        let solid = make_box(&Frame::WORLD, 10.0, 20.0, 30.0).unwrap();
        let distance = BrepDistance::new("in0", &solid).unwrap();
        for f in 0..solid.faces.len() {
            assert!(bound(&solid, &distance, &[f], 0.01).is_empty());
        }
    }
}
