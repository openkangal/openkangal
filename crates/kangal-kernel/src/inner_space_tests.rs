// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::boolean::subtract;
use crate::check::check_solid;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cylinder};
use crate::surface::Surface;
use crate::tess::tessellate;
use glam::DVec3;

fn block(from: [f64; 3], size: [f64; 3]) -> Solid {
    make_box(&at(from), size[0], size[1], size[2]).unwrap()
}

fn at(origin: [f64; 3]) -> Frame {
    Frame {
        origin: DVec3::from(origin),
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

fn volume(s: &Solid) -> f64 {
    tessellate(s).volume()
}

/// The faces with a hole that look along z, by rising height.
fn holed(s: &Solid) -> Vec<FaceId> {
    let height = |f: &FaceId| match &s.faces[*f].surface {
        Surface::Plane(p) => p.origin.z,
        _ => 0.0,
    };
    let mut out: Vec<FaceId> = (0..s.faces.len())
        .filter(|f| s.faces[*f].loops.len() > 1)
        .collect();
    out.sort_by(|a, b| height(a).total_cmp(&height(b)));
    out
}

#[test]
fn a_void_is_a_space_with_all_its_walls() {
    let whole = block([0.0; 3], [100.0, 80.0, 60.0]);
    let hollow = subtract(&whole, &block([5.0; 3], [90.0, 70.0, 50.0]))
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    let space = inner_space(&hollow, &[]).unwrap();
    assert!(check_solid(&space.solid).is_ok());
    assert!((volume(&space.solid) - 90.0 * 70.0 * 50.0).abs() < 1e-6);
    let walls = |f: &SpaceFace| matches!(f, SpaceFace::Wall(_));
    assert!(space.faces.len() == 6 && space.faces.iter().all(walls));
    assert_eq!(inner_space(&whole, &[]), Err(InnerSpaceError::Full));
}

/// A pot with a round hole in its bottom: both rims have to be named.
#[test]
fn a_pot_with_a_drain_is_closed_at_both_ends() {
    let whole = block([0.0; 3], [100.0, 80.0, 60.0]);
    let pot = subtract(&whole, &block([5.0; 3], [90.0, 70.0, 70.0]))
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    let drill = make_cylinder(&at([50.0, 40.0, -5.0]), 10.0, 20.0).unwrap();
    let pot = subtract(&pot, &drill).unwrap().solid().unwrap().clone();
    // The bottom from below, the floor inside with the same hole, the rim.
    let rings = holed(&pot);
    assert_eq!(rings.len(), 3);
    let (below, rim) = (rings[0], rings[2]);
    let space = inner_space(&pot, &[below, rim]).unwrap();
    assert!(check_solid(&space.solid).is_ok());
    let known = 90.0 * 70.0 * 55.0 + std::f64::consts::PI * 100.0 * 5.0;
    assert!((volume(&space.solid) / known - 1.0).abs() < 1e-3);
    let caps: Vec<_> = (space.faces.iter())
        .filter_map(|f| match f {
            SpaceFace::Opening(o) => Some(*o),
            SpaceFace::Wall(_) => None,
        })
        .collect();
    assert!(caps.len() == 2 && caps.contains(&below) && caps.contains(&rim));
    assert!(matches!(
        inner_space(&pot, &[rim]),
        Err(InnerSpaceError::Leaks(_))
    ));
}

#[test]
fn a_face_without_a_hole_is_refused() {
    let whole = block([0.0; 3], [10.0; 3]);
    assert_eq!(inner_space(&whole, &[2]), Err(InnerSpaceError::NoHole(2)));
    assert_eq!(inner_space(&whole, &[99]), Err(InnerSpaceError::NoHole(99)));
}
