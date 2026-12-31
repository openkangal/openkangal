// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the closed form of swept fillets turned about an axis.

use super::*;
use crate::intersect::{signed_distance, surface_surface, Aabb, IsectGeom};
use crate::surface::{Cylinder, Surface};
use std::sync::Arc;

/// The arc from angle `from` to `to` of the tube `(major, minor)` turned
/// about the line through `o` along `z`, the other way round the axis when
/// `back`.
fn tube(
    o: DVec3,
    z: DVec3,
    major: f64,
    minor: f64,
    [from, to]: [f64; 2],
    back: bool,
) -> SweepSurface {
    let f = Frame::new(o, z, DVec3::X).unwrap();
    let n = 512;
    let (half, mid) = (0.5 * (to - from), 0.5 * (from + to));
    let (mut us, mut rows, mut ws) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..n {
        let a = TAU * k as f64 / n as f64 * if back { -1.0 } else { 1.0 };
        let e = f.x * a.cos() + f.y * a.sin();
        let at = |v: f64, r: f64| o + e * (major + r * v.cos()) + f.z * (r * v.sin());
        rows.push([at(from, minor), at(mid, minor / half.cos()), at(to, minor)]);
        ws.push(half.cos());
        us.push(major.abs().max(1.0) * TAU * k as f64 / n as f64);
    }
    us.push(major.abs().max(1.0) * TAU);
    SweepSurface::interpolate(&us, &rows, &ws).unwrap()
}

fn leaning() -> (DVec3, DVec3) {
    (
        DVec3::new(3.0, -2.0, 5.0),
        DVec3::new(0.2, -0.3, 1.0).normalize(),
    )
}

#[test]
fn horn_spindle_and_ring_tubes_are_recognised() {
    let (o, z) = leaning();
    for (major, minor, arc) in [
        (18.0, 18.0, [0.0, 0.85]),
        (16.0, 20.0, [0.1, 0.9]),
        (-2.0, 20.0, [0.1, 0.9]),
        (22.0, 8.0, [PI, PI + 0.8]),
    ] {
        for back in [false, true] {
            let s = tube(o, z, major, minor, arc, back);
            let r = s.revolved().unwrap_or_else(|| panic!("{major} {minor}"));
            assert!((r.torus.major - major).abs() < 1e-7);
            assert!((r.torus.minor - minor).abs() < 1e-7);
            assert!(r.torus.frame.origin.distance(o) < 1e-7);
            assert!(r.torus.frame.z.cross(z).length() < 1e-9);
            assert_ne!(r.outward, back);
        }
    }
}

#[test]
fn a_sweep_of_changing_radius_is_no_surface_of_revolution() {
    let s = tube(DVec3::ZERO, DVec3::Z, 18.0, 18.0, [0.0, 0.85], false);
    let squeezed = s.map(|p| DVec3::new(p.x * 1.001, p.y, p.z), false);
    assert!(squeezed.revolved().is_none());
    // Turned and moved, it stays one.
    let moved = s.map(|p| DVec3::new(p.y + 4.0, p.z - 1.0, p.x), false);
    assert!(moved.revolved().is_some());
}

#[test]
fn the_offset_of_a_revolved_sweep_is_exact_and_keeps_its_parameters() {
    let (o, z) = leaning();
    for (major, minor, arc) in [(18.0, 18.0, [0.0, 0.85]), (-2.0, 20.0, [0.1, 0.9])] {
        for back in [false, true] {
            let s = tube(o, z, major, minor, arc, back);
            for d in [0.8, -0.8] {
                let Some(Offset::To(t)) = offset(&s, d) else {
                    panic!("no offset");
                };
                for k in 0..200 {
                    let uv = DVec2::new(s.period() * k as f64 / 200.0, (k % 11) as f64 / 10.0);
                    let want = s.eval(uv) + s.normal(uv) * d;
                    assert!(t.eval(uv).distance(want) < 1e-7, "{uv}");
                }
            }
            let gone = if back { minor } else { -minor };
            assert!(matches!(offset(&s, gone), Some(Offset::Vanishes(_))));
        }
    }
}

#[test]
fn a_coaxial_cylinder_meets_the_arc_in_one_circle() {
    let (o, z) = leaning();
    let s = Surface::Sweep(Arc::new(tube(o, z, 18.0, 18.0, [0.0, 0.85], false)));
    let cylinder = |radius: f64| {
        Surface::Cylinder(Cylinder {
            frame: Frame::new(o + z * 7.0, -z, DVec3::Y).unwrap(),
            radius,
        })
    };
    let region = Aabb::around(o, 100.0);
    // The tube meets the cylinder twice, the arc once.
    for (a, b) in [(s.clone(), cylinder(33.0)), (cylinder(33.0), s.clone())] {
        let r = surface_surface(&a, &b, &region).unwrap();
        assert_eq!(r.curves().len(), 1);
        let c = &r.curves()[0];
        assert!(matches!(c.geom, IsectGeom::Exact { .. }));
        for k in 0..40 {
            let p = c.eval(TAU * k as f64 / 40.0);
            assert!(signed_distance(&a, p).abs() < 1e-6 && signed_distance(&b, p).abs() < 1e-6);
        }
    }
    // Within the tube but outside the arc's reach.
    assert!(surface_surface(&s, &cylinder(20.0), &region)
        .unwrap()
        .curves()
        .is_empty());
}
