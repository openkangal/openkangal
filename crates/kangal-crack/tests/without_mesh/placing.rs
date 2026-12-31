// SPDX-License-Identifier: AGPL-3.0-or-later
//! The place, the wall and the stress of a crack in a computed part.

use super::near;
use glam::DVec3;
use kangal_crack::{Crack, CrackError, Shape, Stressed, Wall};
use kangal_field::generate::box_tet4;
use kangal_field::TET_FACES;

/// A bar 100 by 40 by 10 along x, bent about y: from 200 MPa at the top (z =
/// 10) to -100 at the bottom, a little more towards x = 60.
struct Bar {
    nodes: Vec<DVec3>,
    stress: Vec<[f64; 6]>,
    skin: Vec<[u32; 3]>,
}

impl Bar {
    fn new() -> Bar {
        let even = |n: usize, long: f64| -> Vec<f64> {
            (0..=n).map(|i| long * i as f64 / n as f64).collect()
        };
        let mesh = box_tet4(&even(10, 100.0), &even(6, 40.0), &even(5, 10.0));
        let nodes: Vec<DVec3> = mesh.nodes.iter().map(|n| DVec3::from(*n)).collect();
        let pull = |p: &DVec3| {
            let along = if p.x == 60.0 && p.y == 40.0 / 3.0 {
                10.0
            } else {
                0.0
            };
            [30.0 * p.z - 100.0 + along, 5.0, 0.0, 0.0, 0.0, 0.0]
        };
        let block = &mesh.blocks[0];
        let skin = mesh.boundary_faces(0).into_iter();
        Bar {
            stress: nodes.iter().map(pull).collect(),
            skin: skin
                .map(|(e, f)| TET_FACES[f].map(|n| block.element(e)[n]))
                .collect(),
            nodes,
        }
    }

    fn stressed(&self) -> Stressed<'_> {
        Stressed {
            nodes: &self.nodes,
            stress: &self.stress,
            triangles: &self.skin,
        }
    }
}

#[test]
fn the_wall_under_the_hardest_pulled_point() {
    let bar = Bar::new();
    let on = bar.stressed();
    let top: Vec<usize> = (0..bar.skin.len())
        .filter(|t| (bar.skin[*t].iter()).all(|n| bar.nodes[*n as usize].z == 10.0))
        .collect();
    let spot = on.hardest_pulled(&top).unwrap();
    assert!(spot.point.distance(DVec3::new(60.0, 40.0 / 3.0, 10.0)) < 1e-9);
    assert!(spot.inwards.distance(-DVec3::Z) < 1e-9);
    let wall = on.wall(spot, None).unwrap();
    assert!(wall.opens.x.abs() > 1.0 - 1e-3, "{}", wall.opens);
    near(wall.thickness, 10.0, 1e-4);
    near(wall.width, 40.0, 1e-3);
    assert_eq!(
        on.hardest_pulled(&[]),
        Err(CrackError::Input("the faces the crack is on"))
    );
}

/// The nodes give back a straight course as it is.
#[test]
fn the_stress_through_the_wall() {
    let bar = Bar::new();
    let on = bar.stressed();
    let spot = on.nearest(DVec3::new(25.0, 20.0, 11.0)).unwrap();
    near(spot.point.z, 10.0, 1e-9);
    let place = on.wall(spot, Some(DVec3::X)).unwrap();
    let wall = Wall {
        thickness: place.thickness,
        width: place.width,
        hole: 0.0,
    };
    let crack = Crack::new(Shape::Surface, 2.0, 4.0);
    let by_hand = kangal_crack::Stress::Split(kangal_crack::Split {
        membrane: 50.0,
        bending: 150.0,
    });
    let k = |s| kangal_crack::hand::stress_intensity(&crack, &wall, s, 1.0).unwrap();
    near(k(&place.stress), k(&by_hand), 1e-3);
    // A crack that lies in the face cannot go into it.
    assert!(on.wall(spot, Some(DVec3::Z)).is_err());
}
