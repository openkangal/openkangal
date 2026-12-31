// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tension and curvature at the points of a spline.

use super::*;
use kangal_kernel::bspline::Interpolation;

fn points() -> Vec<DVec3> {
    vec![
        DVec3::ZERO,
        DVec3::new(20.0, 10.0, 0.0),
        DVec3::new(40.0, 0.0, 5.0),
        DVec3::new(60.0, 10.0, 0.0),
    ]
}

fn made(shapes: &[PointShape]) -> Result<(Curve, Vec<f64>), Failure> {
    let points = points();
    let plain = BsplineCurve::interpolate(&points, &Interpolation::default()).unwrap();
    let curve = Curve::Bspline(Arc::new(shaped(plain, &points, shapes)?));
    let mut at = vec![0.0];
    for w in points.windows(2) {
        at.push(at[at.len() - 1] + w[0].distance(w[1]));
    }
    Ok((curve, at))
}

fn radius(c: &Curve, t: f64) -> f64 {
    let (d, dd) = (c.d1(t), c.d2(t));
    d.length().powi(3) / d.cross(dd).length()
}

#[test]
fn a_radius_and_a_tension_hold_at_their_point() {
    let shapes = [
        PointShape {
            point: 1,
            tension: 1.5,
            radius: Some(12.0),
        },
        PointShape {
            point: 2,
            tension: 0.5,
            radius: None,
        },
    ];
    let (c, at) = made(&shapes).unwrap();
    let points = points();
    let plain = BsplineCurve::interpolate(&points, &Interpolation::default()).unwrap();
    let [a, b] = plain.domain();
    let share = |t: f64| a + (b - a) * t / at[3];
    let plain = Curve::Bspline(Arc::new(plain));
    for (p, t) in points.iter().zip(&at) {
        assert!(c.eval(*t).distance(*p) < 1e-9);
        assert!(c.d1(*t).angle_between(plain.d1(share(*t))) < 1e-7);
    }
    println!("radii {} and {}", radius(&c, at[1]), radius(&c, at[2]));
    assert!((radius(&c, at[1]) - 12.0).abs() < 1e-6);
    // A tension alone keeps the curvature there.
    let before = radius(&plain, share(at[2]));
    assert!((radius(&c, at[2]) - before).abs() < 1e-6 * before);
    // Smooth to the second derivative across the points.
    for t in &at[1..3] {
        let gap = c.d2(t - 1e-7).distance(c.d2(t + 1e-7));
        assert!(gap < 1e-4, "{gap}");
    }
}

#[test]
fn nonsense_is_refused_and_plain_values_change_nothing() {
    let (c, _) = made(&[PointShape::plain(1)]).unwrap();
    assert!(matches!(c, Curve::Bspline(b) if b.degree() == 3));
    let zero = PointShape {
        tension: 0.0,
        ..PointShape::plain(1)
    };
    assert_eq!(made(&[zero]).unwrap_err().key, "err_bad_value");
}
