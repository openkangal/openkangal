// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the pieces of a section end.

use super::*;
use crate::geom::Frame;
use crate::primitive::make_box;
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use glam::DVec2;

/// A plane that leaves a face at any angle cuts pieces that end on the edges
/// and join each other there.
#[test]
fn pieces_of_a_cut_box_join_on_its_edges() {
    let block = make_box(&Frame::WORLD, 4.6, 2.5, 2.9).unwrap();
    let mut cuts = 0;
    for k in 0..200 {
        let a = 0.618_034 * f64::from(k);
        let n = DVec3::new((3.0 * a).cos(), a.sin(), (5.0 * a).sin() * 0.3 + 0.01);
        let n = n.normalize();
        let x = n.any_orthonormal_vector();
        let origin = DVec3::new(2.3, 1.25, 1.45) + n * (0.9 * (7.0 * a).sin());
        let y = n.cross(x);
        let plane = Target::Plane(Plane { origin, x, y });
        let Ok(cut) = section(&faces_of(&block), &[plane]) else {
            continue;
        };
        cuts += 1;
        let ends: Vec<DVec3> = (cut.curves.iter())
            .flat_map(|(c, r)| r.map(|t| c.eval(t)))
            .collect();
        for (i, p) in ends.iter().enumerate() {
            let others = ends.iter().enumerate().filter(|(j, _)| *j != i);
            let near = others.map(|(_, q)| q.distance(*p)).fold(9.0, f64::min);
            assert!(near < 1e-7, "cut {k}: {p} is {near:e} from the next end");
        }
    }
    assert!(cuts > 150, "{cuts}");
}

/// A plane in any face of an L-shaped block cuts it in one rectangle: at the
/// step the block goes on below the face, and the face's rim is no outline
/// there.
#[test]
fn a_plane_in_a_face_of_a_stepped_block_cuts_a_closed_outline() {
    let corners = [(0, 0), (30, 0), (30, 10), (10, 10), (10, 30), (0, 30)]
        .map(|(x, y)| DVec2::new(f64::from(x), f64::from(y)));
    let sides: Vec<Curve2> = (0..6)
        .map(|k| Curve2::Line {
            a: corners[k],
            b: corners[(k + 1) % 6],
        })
        .collect();
    let areas = regions(&find_loops(&sides, 1e-6));
    let (block, _) = prism(&Plane::XY, &areas, 0.0, 5.0);
    let along_x = |y: f64| (DVec3::new(0.0, y, 0.0), DVec3::Y);
    let along_y = |x: f64| (DVec3::new(x, 0.0, 0.0), DVec3::X);
    let level = |z: f64| (DVec3::new(0.0, 0.0, z), DVec3::Z);
    let cuts = [
        (along_x(0.0), 70.0),
        (along_x(10.0), 70.0),
        (along_x(30.0), 30.0),
        (along_y(0.0), 70.0),
        (along_y(10.0), 70.0),
        (along_y(30.0), 30.0),
        (level(0.0), 120.0),
        (level(5.0), 120.0),
    ];
    for ((origin, n), around) in cuts {
        let x = n.any_orthonormal_vector();
        let y = n.cross(x);
        let plane = Target::Plane(Plane { origin, x, y });
        let cut = section(&faces_of(&block), &[plane]).unwrap();
        let mut length = 0.0;
        let mut ends: Vec<DVec3> = Vec::new();
        for (c, r) in &cut.curves {
            let [a, b] = r.map(|t| c.eval(t));
            length += a.distance(b);
            ends.extend([a, b]);
        }
        assert!((length - around).abs() < 1e-6, "{origin} {n}: {length}");
        for p in &ends {
            let here = ends.iter().filter(|q| q.distance(*p) < 1e-6).count();
            assert_eq!(here, 2, "{origin} {n}: {here} ends at {p}");
        }
    }
}

/// The faces of the block that were picked are not the block: every edge the
/// plane meets is given.
#[test]
fn a_plane_in_one_of_a_few_faces_keeps_every_piece() {
    let block = make_box(&Frame::WORLD, 4.0, 3.0, 2.0).unwrap();
    let few = &faces_of(&block)[..5];
    for z in [0.0, 2.0] {
        let origin = DVec3::new(0.0, 0.0, z);
        let (x, y) = (DVec3::X, DVec3::Y);
        let cut = section(few, &[Target::Plane(Plane { origin, x, y })]).unwrap();
        assert!(cut.curves.len() >= 3, "{z}: {}", cut.curves.len());
    }
}
