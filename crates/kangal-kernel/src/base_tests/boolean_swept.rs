// SPDX-License-Identifier: AGPL-3.0-or-later
//! Booleans through swept fillet faces (`Surface::Sweep`, met by the general
//! method in their exact NURBS form) and their B-spline edges: a plate with a
//! leaning boss whose root is filleted, then drilled through the fillet, cut by
//! an oblique plane and met by a ball.

use crate::boolean::*;
use crate::brep::Solid;
use crate::curve::Curve;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::{make_cylinder, make_sphere};
use crate::surface::Surface;
use crate::testing::{bx, valid};
use glam::DVec3;

fn solid(r: Result<BooleanResult, BooleanError>) -> Solid {
    r.unwrap().solid().unwrap().clone()
}

/// A 60 x 60 x 10 plate with a d 16 boss leaning 30 degrees, its root
/// (an ellipse) filleted r 2: the fillet is a swept face.
fn filleted_boss() -> Solid {
    let plate = bx([-30.0, -30.0, 0.0], [60.0, 60.0, 10.0]);
    let tilt = 30f64.to_radians();
    let d = DVec3::new(0.0, -tilt.sin(), tilt.cos());
    let o = DVec3::new(0.0, 0.0, 10.0) - d * (5.0 / d.z);
    let boss = make_cylinder(&Frame::new(o, d, DVec3::X).unwrap(), 8.0, 25.0).unwrap();
    let s = solid(unite(&plate, &boss));
    let root: Vec<_> = (0..s.edges.len())
        .filter(|&e| matches!(s.edges[e].curve, Curve::Ellipse(_)))
        .collect();
    assert_eq!(root.len(), 1, "the root ellipse");
    let f = crate::fillet::fillet(&s, &root, 2.0).expect("root fillet");
    assert!(f
        .solid
        .faces
        .iter()
        .any(|x| matches!(x.surface, Surface::Sweep(_))));
    f.solid
}

fn vol(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// Unite, subtract and intersect: each valid (deep check), the volumes
/// consistent; returns the common volume.
fn identities(name: &str, a: &Solid, b: &Solid) -> f64 {
    let mut v = [0.0; 3];
    for (k, op) in [Operation::Unite, Operation::Subtract, Operation::Intersect]
        .into_iter()
        .enumerate()
    {
        let r = boolean(op, a, b).unwrap_or_else(|e| panic!("{name} {op:?}: {e}"));
        let s = valid(&r, a, b).unwrap_or_else(|| panic!("{name} {op:?}: empty"));
        assert_eq!(crate::check::check_solid_deep(&s), Ok(()), "{name} {op:?}");
        v[k] = vol(&s);
    }
    let (va, vb) = (vol(a), vol(b));
    let [u, d, i] = v;
    assert!(
        (u - (va + vb - i)).abs() < 1e-6 * u,
        "{name}: {u} {va} {vb} {i}"
    );
    assert!((d - (va - i)).abs() < 1e-6 * va, "{name}: {d} {va} {i}");
    assert!(i > 0.0 && i < vb, "{name}: {i} of {vb}");
    i
}

#[test]
fn drilled_cut_and_balled_through_a_swept_fillet() {
    let s = filleted_boss();
    // The fillet band runs about 8..10 from the boss axis on the low side
    // (y > 0 where the boss leans away).
    let hole = make_cylinder(
        &Frame::new(DVec3::new(0.0, 9.5, -1.0), DVec3::Z, DVec3::X).unwrap(),
        1.0,
        30.0,
    )
    .unwrap();
    identities("hole through the fillet", &s, &hole);
    // An oblique slab through boss, fillet and plate.
    let n = DVec3::new(0.3, 0.2, 1.0).normalize();
    let f = Frame::new(DVec3::new(0.0, 0.0, 11.0), n, DVec3::X).unwrap();
    let slab = crate::primitive::make_box(
        &Frame {
            origin: f.origin - f.x * 50.0 - f.y * 50.0,
            ..f
        },
        100.0,
        100.0,
        40.0,
    )
    .unwrap();
    identities("oblique cut", &s, &slab);
    // A ball sitting in the fillet's hollow on the high side.
    let ball = make_sphere(
        &Frame {
            origin: DVec3::new(0.0, -10.5, 11.0),
            ..Frame::WORLD
        },
        2.5,
    )
    .unwrap();
    identities("ball in the fillet", &s, &ball);
}
