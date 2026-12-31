// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts have the volumes and faces their problems count on.

use super::*;
use kangal_kernel::surface::Surface;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6};

fn volume(p: &Part) -> f64 {
    kangal_kernel::measure::solid_properties(&p.solid)
        .expect("measurable")
        .volume
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * b.abs()
}

#[test]
fn an_extruded_ring_sector_knows_its_faces() {
    let p = Part::extruded(&ring_sector(10.0, 20.0, 0.0, FRAC_PI_2), 8.0).unwrap();
    assert!(close(volume(&p), 300.0 * FRAC_PI_2 / 2.0 * 8.0));
    for (curve, radius) in [(1, 20.0), (3, 10.0)] {
        let f = &p.solid.faces[p.side(curve).unwrap()];
        assert!(matches!(&f.surface, Surface::Cylinder(c) if close(c.radius, radius)));
    }
    let normal = |f: FaceId, at: DVec3| {
        let f = &p.solid.faces[f];
        f.normal(f.surface.project(at))
    };
    let at = DVec3::new(15.0, 0.0, 4.0);
    assert!(normal(p.side(0).unwrap(), at).distance(-DVec3::Y) < 1e-9);
    let at = DVec3::new(0.0, 15.0, 4.0);
    assert!(normal(p.side(2).unwrap(), at).distance(-DVec3::X) < 1e-9);
    assert!(normal(p.start().unwrap(), DVec3::ZERO).distance(-DVec3::Z) < 1e-9);
    assert!(normal(p.end().unwrap(), DVec3::ZERO).distance(DVec3::Z) < 1e-9);
    assert!(p.side(4).is_err());
}

#[test]
fn a_turned_ring_sector_is_a_piece_of_a_hollow_ball() {
    let profile = ring_sector(10.0, 20.0, -FRAC_PI_6, FRAC_PI_6);
    let p = Part::turned(&profile, FRAC_PI_3).unwrap();
    // The solid angle is the turn times the difference of the sines.
    assert!(close(volume(&p), FRAC_PI_3 * (8000.0 - 1000.0) / 3.0));
    let surface = |curve| &p.solid.faces[p.side(curve).unwrap()].surface;
    assert!(matches!(surface(1), Surface::Sphere(s) if close(s.radius, 20.0)));
    assert!(matches!(surface(3), Surface::Sphere(s) if close(s.radius, 10.0)));
    assert!(matches!(surface(0), Surface::Cone(_)));
    assert!(matches!(surface(2), Surface::Cone(_)));
}

#[test]
fn a_profile_that_is_not_closed_is_refused() {
    let open = &rectangle(3.0, 2.0)[..3];
    assert!(matches!(
        Part::extruded(open, 1.0),
        Err(VerifyError::Geometry(_))
    ));
}
