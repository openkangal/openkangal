// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the extrusion against a quadric in closed form.

use super::super::{signed_distance, Aabb};
use super::*;
use crate::geom::{Frame, Plane};
use crate::profile::{find_loops, regions, Curve2};
use crate::surface::{Cone, Cylinder, Sphere};
use glam::DVec2;

/// The side of an oblique pad of a circle of radius `r` on the xy
/// plane along `dir`: an extruded ellipse.
fn tube(r: f64, dir: DVec3) -> Surface {
    let xy = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let circle = Curve2::Circle {
        center: DVec2::ZERO,
        radius: r,
    };
    let regs = regions(&find_loops(&[circle], 1e-9));
    let (s, _) = crate::prism::prism_along(&xy, &regs, 0.0, 100.0, dir.normalize());
    s.faces
        .iter()
        .find(|f| matches!(f.surface, Surface::Extrusion(_)))
        .expect("an extruded side")
        .surface
        .clone()
}

fn frame(o: DVec3, z: DVec3) -> Frame {
    Frame::new(o, z, if z.x.abs() < 0.9 { DVec3::X } else { DVec3::Y }).unwrap()
}

/// The closed form's curves: valid marched curves, every skeleton point on both
/// surfaces. (The volumes of the unions, differences and intersections in the
/// kernel's tests of tubes check their extent.) The number of curves.
fn agrees(ex: &Surface, other: &Surface, region: &Aabb) -> usize {
    let fast = extrusion_quadric(ex, other, region).expect("solved in closed form");
    let curves = fast.curves();
    for c in curves {
        let IsectGeom::Marched(m) = &c.geom else {
            panic!("a marched curve");
        };
        m.validate().unwrap();
        for p in &m.points {
            assert!(signed_distance(ex, *p).abs() < 1e-9, "{p}");
            assert!(signed_distance(other, *p).abs() < 1e-9, "{p}");
        }
    }
    curves.len()
}

#[test]
fn a_thin_oblique_tube_through_a_cylinder_is_solved_in_closed_form() {
    // A handlebar stem's tube (16 by 1.6 across) through its clamp. The general
    // method gives up on this pair (its subdivision goes too deep at the
    // ellipse's sharp ends).
    let ex = tube(16.0, DVec3::new(100.0, 0.0, 10.0));
    let a = 72f64.to_radians();
    let axis = DVec3::new(a.cos(), 0.0, a.sin()).cross(DVec3::Y);
    let region = Aabb::new(DVec3::splat(-60.0), DVec3::splat(60.0));
    for r in [18.0, 14.3] {
        let clamp = Surface::Cylinder(Cylinder {
            frame: frame(DVec3::ZERO, axis),
            radius: r,
        });
        assert!(agrees(&ex, &clamp, &region) >= 1);
    }
}

#[test]
fn an_oblique_tube_against_a_sphere_and_a_cone_is_solved_in_closed_form() {
    let ex = tube(5.0, DVec3::new(1.0, 0.5, 2.0));
    let region = Aabb::new(DVec3::splat(-40.0), DVec3::splat(40.0));
    // Through a sphere, the tube's axis through its centre: two loops; a
    // cone and a cylinder across.
    let sphere = Surface::Sphere(Sphere {
        frame: frame(DVec3::new(10.0, 5.0, 20.0), DVec3::Z),
        radius: 12.0,
    });
    assert_eq!(agrees(&ex, &sphere, &region), 2);
    let cone = Surface::Cone(Cone {
        frame: frame(DVec3::new(-20.0, 0.0, 15.0), DVec3::X),
        radius: 8.0,
        half_angle: 0.3,
    });
    assert!(agrees(&ex, &cone, &region) >= 1);
    // A cylinder across one side of the tube.
    let side = Surface::Cylinder(Cylinder {
        frame: frame(DVec3::new(9.0, 2.5, 10.0), DVec3::Y),
        radius: 6.0,
    });
    assert!(agrees(&ex, &side, &region) >= 1);
}
