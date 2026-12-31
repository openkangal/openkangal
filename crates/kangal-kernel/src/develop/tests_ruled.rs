// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free-form surfaces laid flat, against closed forms and against the same
//! surface in its exact kind.

use super::*;
use crate::bspline::{BsplineCurve, BsplineSurface, Interpolation};
use crate::geom::Frame;
use crate::surface::{Cone, Cylinder};

fn free(surface: &Surface, u: [f64; 2], v: [f64; 2]) -> Surface {
    let patch = BsplineSurface::from_surface(surface, u, v).unwrap();
    Surface::Bspline(Arc::new(patch.surface))
}

/// The surface of the straight lines between two curves of one parameter.
pub(super) fn between(
    a: impl Fn(f64) -> DVec3,
    b: impl Fn(f64) -> DVec3,
    range: [f64; 2],
) -> Surface {
    let n = 160;
    let ts: Vec<f64> = (0..=n)
        .map(|k| range[0] + (range[1] - range[0]) * k as f64 / n as f64)
        .collect();
    let rail = |f: &dyn Fn(f64) -> DVec3| {
        let points: Vec<DVec3> = ts.iter().map(|&t| f(t)).collect();
        BsplineCurve::interpolate_on_nodes(&points, &ts).unwrap()
    };
    let (a, b) = (rail(&a), rail(&b));
    // Rows along u of both, straight between them along v.
    let n = a.points().len();
    let points = (0..n).flat_map(|i| [a.points()[i], b.points()[i]]);
    let across = vec![0.0, 0.0, 1.0, 1.0];
    let knots = [a.knots().to_vec(), across];
    let made = BsplineSurface::new([3, 1], knots, [n, 2], points.collect(), None);
    Surface::Bspline(Arc::new(made.unwrap()))
}

/// The straight way between places of the flat side is what it is on `exact`,
/// the same surface in another kind.
fn agree(made: &Rolled, exact: &Rolled, places: &[DVec3], within: f64) {
    let flat = |on: &Rolled, p: DVec3| on.flat(on.surface.project(p)).unwrap();
    for p in places {
        let (a, b) = (flat(made, *p), flat(exact, *p));
        assert!(a.distance(b) < within, "{p}: {a} {b}");
    }
}

fn places(s: &Surface, u: [f64; 2], v: [f64; 2]) -> Vec<DVec3> {
    let at = |r: [f64; 2], k: usize| r[0] + (r[1] - r[0]) * k as f64 / 7.0;
    (0..8)
        .flat_map(|i| (0..8).map(move |j| (i, j)))
        .map(|(i, j)| s.eval(DVec2::new(at(u, i), at(v, j))))
        .collect()
}

#[test]
fn a_tube_and_a_cone_given_as_free_forms_are_what_they_are() {
    let frame = Frame::WORLD;
    let tube = Surface::Cylinder(Cylinder {
        frame,
        radius: 12.0,
    });
    let cone = Surface::Cone(Cone {
        frame,
        radius: 20.0,
        half_angle: -0.3,
    });
    let (u, v) = ([0.2, 2.6], [0.0, 30.0]);
    for exact in [tube, cone] {
        let made = free(&exact, u, v);
        let start = exact.eval(DVec2::new(1.1, 9.0));
        let way = DVec3::new(0.2, 0.3, 1.0);
        let made = Rolled::new(&made, start, way).unwrap();
        let exact = Rolled::new(&exact, start, way).unwrap();
        agree(&made, &exact, &places(&exact.surface, u, v), 1e-4);
        // And back.
        for q in [DVec2::new(3.0, 2.0), DVec2::new(-4.0, 5.0)] {
            let uv = made.rolled(q, made.angle).unwrap();
            assert!(made.flat(uv).unwrap().distance(q) < 1e-7);
        }
    }
}

/// The lines that touch a helix of the radius r and the pitch angle b make a
/// surface that opens into a ring: the helix becomes a circle of the radius
/// r / cos² b, its lines the tangents of that.
#[test]
fn the_tangents_of_a_helix_open_into_a_ring() {
    let (r, b) = (10.0, 0.5_f64);
    let (s, c) = b.sin_cos();
    let along = move |t: f64, far: f64| {
        let a = t * c / r;
        let p = DVec3::new(r * a.cos(), r * a.sin(), t * s);
        p + DVec3::new(-c * a.sin(), c * a.cos(), s) * far
    };
    let long = 30.0;
    let sheet = between(|t| along(t, 5.0), |t| along(t, 20.0), [0.0, long]);
    let start = along(15.0, 12.0);
    let on = Rolled::new(&sheet, start, along(15.0, 13.0) - start).unwrap();
    // The place t, far of the flat ring, laid down by the same start.
    let ring = r / (c * c);
    let exact = |t: f64, far: f64| {
        let turn = (t - 15.0) / ring;
        let (y, x) = turn.sin_cos();
        // The circle runs along x at the start and bends one way or the other.
        DVec2::new(ring * y, ring * (1.0 - x)) + DVec2::new(x, y) * far - DVec2::X * 12.0
    };
    let flat = |t: f64, far: f64| on.flat(sheet.project(along(t, far))).unwrap();
    let side = flat(25.0, 12.0).y.signum() * exact(25.0, 12.0).y.signum();
    for t in [0.0, 4.0, 11.0, 22.0, 30.0] {
        for far in [5.0, 9.0, 20.0] {
            let to = exact(t, far) * DVec2::new(1.0, side);
            let made = flat(t, far);
            assert!(made.distance(to) < 1e-3, "{t} {far}: {made} {to}");
        }
    }
}

/// A sheet over an S: where it turns over it is flat along one line only.
#[test]
fn a_waved_sheet_is_as_long_as_its_wave() {
    let wave = |t: f64, z: f64| DVec3::new(t, 6.0 * (0.12 * t).sin(), z);
    let sheet = between(|t| wave(t, 0.0), |t| wave(t, 25.0), [-40.0, 40.0]);
    let start = wave(10.0, 5.0);
    let on = Rolled::new(&sheet, start, DVec3::Z).unwrap();
    let flat = |p: DVec3| on.flat(sheet.project(p)).unwrap();
    let ends = [flat(wave(-35.0, 2.0)), flat(wave(35.0, 21.0))];
    let steps = 20_000;
    let at = |k: usize| wave(-35.0 + 70.0 * k as f64 / steps as f64, 0.0);
    let long: f64 = (0..steps).map(|k| at(k).distance(at(k + 1))).sum();
    // Along z the flat side has its x.
    assert!((ends[1].x - ends[0].x - 19.0).abs() < 1e-3, "{ends:?}");
    let off = (ends[1].y - ends[0].y).abs() - long;
    assert!(off.abs() < 1e-2, "{off}");
}

/// An outline goes round a closed free-form tube more than once and back.
#[test]
fn a_curve_goes_round_a_closed_tube_and_back() {
    let points: Vec<DVec3> = (0..24)
        .map(|k| {
            let (y, x) = (std::f64::consts::TAU * k as f64 / 24.0).sin_cos();
            DVec3::new(14.0 * x, 9.0 * y, 0.0)
        })
        .collect();
    let closed = Interpolation {
        closed: true,
        ..Interpolation::default()
    };
    let low = BsplineCurve::interpolate(&points, &closed).unwrap();
    let rows = low.points().iter().flat_map(|p| [*p, *p + DVec3::Z * 60.0]);
    let made = BsplineSurface::new_periodic(
        [3, 1],
        [low.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
        [low.points().len(), 2],
        rows.collect(),
        None,
        [true, false],
    );
    let tube = Surface::Bspline(Arc::new(made.unwrap()));
    let start = points[0] + DVec3::Z * 5.0;
    let on = Rolled::new(&tube, start, DVec3::Y).unwrap();
    let line = Line::through(DVec3::ZERO, DVec3::new(160.0, 45.0, 0.0));
    let long = 160.0_f64.hypot(45.0);
    let part = (Curve::Line(line), [0.0, long]);
    let made = wrap(&[part], &Plane::XY, &on).unwrap();
    let (curve, [a, b]) = &made[0];
    let at = |k: usize| curve.eval(a + (b - a) * k as f64 / 4000.0);
    let length: f64 = (0..4000).map(|k| at(k).distance(at(k + 1))).sum();
    assert!((length - long).abs() < 2e-4 * long, "{length} {long}");
    let back = develop(&made, &on, &Plane::XY).unwrap();
    let end = back[0].0.eval(back[0].1[1]);
    assert!(end.distance(DVec3::new(160.0, 45.0, 0.0)) < 1e-4, "{end}");
}

#[test]
fn what_stretches_or_has_a_flat_part_is_refused() {
    // z = x y / 50: straight lines both ways, and bent all over.
    let saddle = |x: f64, y: f64| DVec3::new(x, y, x * y / 50.0);
    let twisted = between(|t| saddle(t, -20.0), |t| saddle(t, 20.0), [-20.0, 20.0]);
    let refused = Rolled::new(&twisted, DVec3::ZERO, DVec3::X);
    // Its bends multiply to -1 / 50² in the middle, on a half width of 20.
    match refused.err() {
        Some(DevelopError::Stretches { share }) => {
            assert!((share - 400.0 / 2500.0 / 6.0).abs() < 2e-3, "{share}")
        }
        other => panic!("{other:?}"),
    }
    // Flat, then bent more and more.
    let run = |t: f64, y: f64| DVec3::new(t, y, 1e-3 * t.max(0.0).powi(3));
    let half = between(|t| run(t, 0.0), |t| run(t, 10.0), [-20.0, 20.0]);
    let refused = Rolled::new(&half, run(10.0, 5.0), DVec3::Y);
    assert_eq!(refused.err(), Some(DevelopError::FlatPart));
    // Flat all over is a plane.
    let flat = between(
        |t| DVec3::new(t, 0.0, t),
        |t| DVec3::new(t, 10.0, t),
        [0.0, 20.0],
    );
    let on = Rolled::new(&flat, DVec3::new(5.0, 5.0, 5.0), DVec3::Y).unwrap();
    let q = on.flat(flat.project(DVec3::new(8.0, 9.0, 8.0))).unwrap();
    assert!((q.x - 4.0).abs() < 1e-9 && (q.y.abs() - 18.0_f64.sqrt()).abs() < 1e-9);
    // Past its border it has no place.
    assert_eq!(on.rolled(DVec2::new(30.0, 0.0), 0.0), None);
}
