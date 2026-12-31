// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use kangal_geom::geom::Frame;
use kangal_geom::surface::{Cylinder, Sphere};

#[test]
fn steps_stay_on_the_surface_and_near_the_point_asked_for() {
    let frame = Frame::WORLD;
    let round = Surface::Cylinder(Cylinder {
        frame,
        radius: 10.0,
    });
    let start = DVec3::new(10.0, 0.0, 3.0);
    let mut at = OnSurface::at(&round, round.project(start), start);
    // Around the axis and across the seam, one millimetre at a time.
    for _ in 0..70 {
        let (x, y) = at.plane().unwrap();
        let p = at.point();
        let along = DVec3::new(-p.y, p.x, 1.0) / 10.0;
        let q = p + x * along.dot(x) + y * along.dot(y);
        at = at.near(q, 0.5).unwrap();
        assert!((at.point().x.hypot(at.point().y) - 10.0).abs() < 1e-9);
        assert!(at.point().distance(q) < 0.06);
    }
    assert!((at.point().z - 10.0).abs() < 0.1);
    assert!(at.near(DVec3::ZERO, 0.5).is_none());
}

#[test]
fn a_pole_is_left_by_searching_the_surface() {
    let ball = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: 5.0,
    });
    let at = OnSurface::at(&ball, ball.project(DVec3::Z * 5.0), DVec3::Z * 5.0);
    let q = DVec3::new(0.3, 0.4, 5.0);
    let p = at.near(q, 0.2).unwrap().point();
    assert!((p.length() - 5.0).abs() < 1e-9 && p.distance(q) < 0.05);
}
