// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids whose edges are marched intersection curves: the side of points far
//! outside a bend of such an edge.

use super::*;
use crate::boolean::intersect;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cylinder, make_torus};

/// Points in a cube of half side `size` about `at`, the same ones every time.
fn points(at: DVec3, size: f64, n: usize) -> impl Iterator<Item = DVec3> {
    let mut state = 7u64;
    let mut r = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    (0..n).map(move |_| at + DVec3::new(r(), r(), r()) * size)
}

/// Every point of `points` on the side `inside` (negative within) says.
fn sides(solid: &Solid, points: impl Iterator<Item = DVec3>, inside: &dyn Fn(DVec3) -> f64) {
    let sd = SolidDistance::new(solid).unwrap();
    let wrong: Vec<DVec3> = points
        .filter(|&p| inside(p).abs() > 1e-6 && (sd.signed_distance(p) < 0.0) != (inside(p) < 0.0))
        .collect();
    assert!(wrong.is_empty(), "{} wrong: {:?}", wrong.len(), &wrong[..1]);
}

fn cylinder_field(f: Frame, radius: f64, height: f64) -> impl Fn(DVec3) -> f64 {
    move |p| {
        let l = f.to_local(p);
        (l.truncate().length() - radius).max(-l.z).max(l.z - height)
    }
}

#[test]
fn points_about_crossing_cylinders_lie_on_their_side() {
    for (a, b, tilt) in [(2.7, 1.1, 1.3_f64), (2.0, 1.2, 1.1), (5.8, 1.3, 1.5)] {
        let up = Frame::new(DVec3::Z * -15.0, DVec3::Z, DVec3::X).unwrap();
        let z = DVec3::new(tilt.sin(), 0.0, tilt.cos());
        let across = Frame::new(DVec3::new(0.1, 0.3, 0.2) - z * 15.0, z, DVec3::Y).unwrap();
        let one = make_cylinder(&up, a, 30.0).unwrap();
        let two = make_cylinder(&across, b, 30.0).unwrap();
        let common = intersect(&one, &two).unwrap();
        let (x, y) = (cylinder_field(up, a, 30.0), cylinder_field(across, b, 30.0));
        let field = |p: DVec3| x(p).max(y(p));
        sides(
            common.solid().unwrap(),
            points(DVec3::ZERO, 9.0, 4000),
            &field,
        );
    }
}

#[test]
fn points_about_a_cut_ring_lie_on_their_side() {
    let ring = make_torus(&Frame::WORLD, 3.0, 0.7).unwrap();
    let z = DVec3::new(0.5, 0.0, 0.8).normalize();
    let x = DVec3::Y;
    let y = z.cross(x);
    let below = Frame {
        origin: z * 0.1 - x * 10.0 - y * 10.0,
        x,
        y,
        z,
    };
    let block = make_box(&below, 20.0, 20.0, 20.0).unwrap();
    let cut = intersect(&ring, &block).unwrap();
    let field = |p: DVec3| {
        let tube = DVec2::new(p.truncate().length() - 3.0, p.z).length() - 0.7;
        tube.max(0.1 - p.dot(z))
    };
    sides(cut.solid().unwrap(), points(DVec3::ZERO, 7.0, 4000), &field);
}
