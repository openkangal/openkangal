// SPDX-License-Identifier: AGPL-3.0-or-later
use super::super::subtypes::{sweep_line_shape, LineShape};
use super::super::tests_depth::{arc, open};
use super::*;
use crate::bspline::BsplineCurve;
use crate::surface::Surface;
use glam::DVec2;
use std::f64::consts::PI;

fn line(a: DVec3, b: DVec3) -> BsplineCurve {
    BsplineCurve::bezier(vec![a, b], None).unwrap()
}

/// Straight 40, a half turn of radius 12 to the left, straight 40.
fn bow() -> Chain {
    open(vec![
        line(DVec3::X * -40.0, DVec3::ZERO),
        arc(DVec3::Y * 12.0, -DVec3::Y, DVec3::X, 12.0, 0.0, PI),
        line(DVec3::Y * 24.0, DVec3::new(-40.0, 24.0, 0.0)),
    ])
}

fn reaching(inwards: f64) -> Chain {
    let at = DVec3::X * -40.0;
    open(vec![line(at - DVec3::Y * 3.0, at + DVec3::Y * inwards)])
}

#[test]
fn a_profile_that_reaches_past_the_centre_of_the_bend_is_found() {
    let carry = Carry::default();
    assert_eq!(sweep_folds(&reaching(11.0), &bow(), &carry), Ok(vec![]));
    let folds = sweep_folds(&reaching(15.0), &bow(), &carry).unwrap();
    assert_eq!(folds.len(), 1);
    let f = &folds[0];
    assert!((f.needs - 15.0).abs() < 1e-6 && (f.has - 12.0).abs() < 1e-3);
    assert!((f.from - 40.0).abs() < 0.01 && (f.to - 40.0 - 12.0 * PI).abs() < 0.01);
    // Left out, the two straight parts stay.
    let carry = Carry {
        leave_folds: true,
        ..Default::default()
    };
    let made = sweep_explicit_carried(&reaching(15.0), &bow(), &carry).unwrap();
    assert_eq!(made.faces.len(), 2);
    let whole = sweep_explicit_carried(&reaching(11.0), &bow(), &carry).unwrap();
    assert_eq!(whole.faces.len(), 3);
}

#[test]
fn a_wall_keeps_its_angle_on_a_climbing_guide() {
    let climbing = open(vec![line(DVec3::ZERO, DVec3::new(70.0, 0.0, 70.0))]);
    let wall = |degrees: f64| {
        let shape = LineShape::Wall {
            direction: DVec3::Z,
            angle: Value::Constant(degrees.to_radians()),
        };
        let ten = Value::Constant(10.0);
        sweep_line_shape(&climbing, None, &shape, &ten, &Value::Constant(0.0), 0)
    };
    let made = wall(10.0).unwrap();
    let Surface::Bspline(s) = &made.faces[0].surface else {
        panic!("a patch")
    };
    let [u, v] = s.domain();
    let n = s.normal(DVec2::new(0.5 * (u[0] + u[1]), 0.5 * (v[0] + v[1])));
    assert!((n.z.abs() - 10f64.to_radians().sin()).abs() < 1e-6);
    // The guide climbs 45 degrees: no wall leans further than the other 45.
    assert!(wall(44.0).is_ok());
    assert!(matches!(wall(50.0), Err(SurfError::NoShape { .. })));
}
