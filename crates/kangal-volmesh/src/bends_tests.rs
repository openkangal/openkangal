// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bending of faces from a few places on them.

use super::*;
use kangal_geom::bspline::BsplineSurface;
use kangal_geom::geom::Frame;
use kangal_geom::surface::Cylinder;
use std::sync::Arc;

/// A gutter: `z = x²/40` over 40 by 30, bent by 1/20 at the bottom.
fn gutter() -> Surface {
    let x = [-20.0, 0.0, 20.0];
    let z = [10.0, -10.0, 10.0];
    let mut points = Vec::new();
    for i in 0..3 {
        for y in [0.0, 30.0] {
            points.push(DVec3::new(x[i], y, z[i]));
        }
    }
    let knots = [vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], vec![0.0, 0.0, 1.0, 1.0]];
    let s = BsplineSurface::new([2, 1], knots, [3, 2], points, None).unwrap();
    Surface::Bspline(Arc::new(s))
}

#[test]
fn many_points_ask_for_few_curvatures() {
    let surface = gutter();
    let mut bends = Bends::new(&surface);
    let places = bends.places.len();
    assert!(places > 8, "{places}");
    let n = 200;
    for i in 0..n {
        for j in 0..n {
            let x = 40.0 * f64::from(i) / f64::from(n) - 20.0;
            let y = 30.0 * f64::from(j) / f64::from(n);
            let k = bends.at(DVec3::new(x, y, x * x / 40.0));
            let exact = (1.0 + (x / 20.0).powi(2)).powf(-1.5) / 20.0;
            assert!((k / exact - 1.0).abs() < 0.3, "{x} {y}: {k} {exact}");
        }
    }
    assert!(bends.worked_out <= places);
}

#[test]
fn a_formula_is_asked_at_the_point() {
    let surface = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 4.0,
    });
    let mut bends = Bends::new(&surface);
    assert!((bends.at(DVec3::new(4.0, 0.0, 1.0)) - 0.25).abs() < 1e-12);
    assert_eq!(bends.worked_out, 1);
}
