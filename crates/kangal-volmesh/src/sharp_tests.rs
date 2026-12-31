// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `sharp`.

use super::*;
use glam::DVec2;
use kangal_geom::geom::Plane;
use kangal_geom::profile::{find_loops, regions, Curve2};

/// A prism over a polygon.
fn prism(pts: &[[f64; 2]]) -> Solid {
    let curves: Vec<Curve2> = (0..pts.len())
        .map(|i| Curve2::Line {
            a: DVec2::from(pts[i]),
            b: DVec2::from(pts[(i + 1) % pts.len()]),
        })
        .collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let regs = regions(&find_loops(&curves, 1e-9));
    kangal_geom::prism::prism(&plane, &regs, 0.0, 5.0).0
}

#[test]
fn a_box_has_no_acute_place() {
    let s = Sharp::new(&prism(&[[0.0, 0.0], [9.0, 0.0], [9.0, 4.0], [0.0, 4.0]]));
    assert!(s.faces.is_empty() && s.edges.is_empty());
}

/// A wedge of 30° has one acute pair of faces and, on each of its two end
/// faces, one acute pair of edges.
#[test]
fn a_wedge_has_its_faces_and_the_edges_of_its_ends() {
    let t = 30f64.to_radians().tan();
    let s = Sharp::new(&prism(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0 * t]]));
    assert_eq!(s.faces.len(), 1);
    assert_eq!(s.edges.len(), 2);
    let &(f, g) = s.faces.iter().next().unwrap();
    assert!(s.across(On::Face(f), On::Face(g)));
    assert!(!s.across(On::Face(f), On::Face(f)));
    assert!(!s.across(On::Face(f), On::Interior));
}

/// A V notch of 30° is acute in the air, not in the material: only the
/// edges of its ends are.
#[test]
fn a_notch_is_no_wedge_of_material() {
    let t = 15f64.to_radians().tan();
    let s = Sharp::new(&prism(&[
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 10.0],
        [10.0 + 6.0 * t, 10.0],
        [10.0, 4.0],
        [10.0 - 6.0 * t, 10.0],
        [0.0, 10.0],
    ]));
    assert!(s.faces.is_empty());
    assert_eq!(s.edges.len(), 2);
}
