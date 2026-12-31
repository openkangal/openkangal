// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the intersection of a B-spline surface solved along its
//! parameter lines.

use super::*;
use crate::bspline::{BsplineCurve, Interpolation};
use crate::geom::{Frame, Plane};
use crate::surface::Cylinder;
use std::f64::consts::TAU;
use std::sync::Arc;

/// A band ruled between two coils about z: from (r0, z0) to (r1, z1),
/// rising `rise` over `turns`.
fn band([r0, z0]: [f64; 2], [r1, z1]: [f64; 2], turns: f64, rise: f64) -> Surface {
    let n = (turns * 64.0) as usize;
    let coil = |r: f64, z: f64| {
        let pts: Vec<DVec3> = (0..=n)
            .map(|k| {
                let s = k as f64 / n as f64;
                let a = TAU * turns * s;
                DVec3::new(r * a.cos(), r * a.sin(), z + rise * s)
            })
            .collect();
        BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap()
    };
    // The same parameters on both sides: scaled chord lengths differ, so
    // the second takes the first's knots.
    let (a, b) = (coil(r0, z0), coil(r1, z1));
    let points: Vec<DVec3> = a.points().iter().chain(b.points()).copied().collect();
    let count = a.points().len();
    Surface::Bspline(Arc::new(
        BsplineSurface::new(
            [1, 3],
            [vec![0.0, 0.0, 1.0, 1.0], a.knots().to_vec()],
            [2, count],
            points,
            None,
        )
        .unwrap(),
    ))
}

fn lies_on(m: &MarchedCurve, a: &Surface, b: &Surface) {
    let [t0, t1] = m.range();
    for k in 0..=500 {
        let p = m.eval(t0 + (t1 - t0) * k as f64 / 500.0);
        let off = signed_distance(a, p).abs().max(signed_distance(b, p).abs());
        assert!(off < 1e-7, "{off:e} at {p}");
    }
}

#[test]
fn a_flank_meets_its_shank_in_one_coil() {
    let flank = band([13.5, 0.0], [15.2, 1.0], 6.0, 18.0);
    let shank = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 14.0,
    });
    let region = Aabb::around(DVec3::ZERO, 60.0);
    for (x, y) in [(&flank, &shank), (&shank, &flank)] {
        let c = graph(x, y, [x, y], &region).expect("a graph");
        assert_eq!(c.len(), 1);
        lies_on(&c[0], &flank, &shank);
        let coil = 6.0 * (TAU * 14.0).hypot(3.0);
        // Followed a little past both ends of the band.
        let length = c[0].range()[1];
        assert!(length > coil && length < 1.005 * coil, "{length} {coil}");
        let t = tangent_at(x, y, c[0].points[0]).unwrap();
        assert!(t.dot(c[0].points[1] - c[0].points[0]) > 0.0);
    }
}

/// A square thread's flank (its lines lie in the plane) crosses the plane
/// along the coil's parameter; a slanted one along the profile's.
#[test]
fn a_flank_and_a_crest_meet_an_end_plane() {
    let plane = Surface::Plane(Plane {
        origin: DVec3::new(0.0, 0.0, 8.0),
        x: DVec3::X,
        y: DVec3::Y,
    });
    let region = Aabb::around(DVec3::ZERO, 60.0);
    for (from, to) in [
        ([13.5, 0.0], [15.2, 1.0]),
        ([13.5, 0.0], [15.2, 0.0]),
        ([15.2, 0.0], [15.2, 0.6]),
    ] {
        let s = band(from, to, 6.0, 18.0);
        let c = graph(&s, &plane, [&s, &plane], &region).expect("a graph");
        assert_eq!(c.len(), 1, "{from:?} {to:?}");
        lies_on(&c[0], &s, &plane);
    }
}

#[test]
fn a_crest_beside_its_shank_is_left_to_the_general_method() {
    let crest = band([15.2, 0.0], [15.2, 0.6], 2.0, 6.0);
    let shank = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 14.0,
    });
    let region = Aabb::around(DVec3::ZERO, 60.0);
    assert!(graph(&crest, &shank, [&crest, &shank], &region).is_none());
}

/// The foot of a thread, wide enough that its extension covers the edge of
/// its next turn: a point of an edge gets the parameters of that edge.
#[test]
fn a_point_between_two_turns_belongs_to_its_own() {
    let s = band([13.5, 0.0], [13.5, 2.9], 6.0, 18.0);
    let Surface::Bspline(b) = &s else {
        unreachable!()
    };
    for k in 0..=1000 {
        for u in [0.0, 1.0] {
            let uv = DVec2::new(u, b.domain()[1][1] * k as f64 / 1000.0);
            let got = b.project(b.eval(uv));
            assert!(got.distance(uv) < 1e-6, "{uv} {got}");
        }
    }
}

/// A curved strip about `x = 0`, `half` wide on each side and 60 long, its
/// lines across it along x.
fn strip(half: f64) -> Surface {
    let side = |x: f64| {
        let pts: Vec<DVec3> = (0..=6)
            .map(|k| {
                let y = 10.0 * k as f64;
                DVec3::new(x, y, 4.0 * (y / 30.0).sin())
            })
            .collect();
        BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap()
    };
    let (a, b) = (side(-half), side(half));
    Surface::Bspline(Arc::new(
        BsplineSurface::new(
            [1, 3],
            [vec![0.0, 0.0, 1.0, 1.0], a.knots().to_vec()],
            [2, a.points().len()],
            a.points().iter().chain(b.points()).copied().collect(),
            None,
        )
        .unwrap(),
    ))
}

fn plane_through(origin: DVec3, normal: DVec3) -> Surface {
    let x = normal.normalize().any_orthonormal_vector();
    let y = normal.normalize().cross(x);
    Surface::Plane(Plane { origin, x, y })
}

fn only_curve(s: &Surface, o: &Surface, region: &Aabb) -> MarchedCurve {
    let mut curves = graph(s, o, [s, o], region).unwrap();
    assert_eq!(curves.len(), 1);
    curves.remove(0)
}

/// The curve lies wholly between two lines of the grid: one ends before the
/// plane, the next starts past it.
#[test]
fn a_narrow_strip_is_crossed_between_two_lines_of_the_grid() {
    let s = strip(0.05);
    let plane = plane_through(DVec3::new(0.0, 26.3, 0.0), DVec3::new(0.3, 1.0, 0.0));
    let m = only_curve(&s, &plane, &Aabb::around(DVec3::ZERO, 100.0));
    lies_on(&m, &s, &plane);
    let across = (m.points[0] - m.points[m.points.len() - 1]).x.abs();
    assert!(across > 0.0999, "{across}");
}

/// The region is narrower than the lines of the grid are apart.
#[test]
fn a_curve_through_a_small_region_is_found() {
    let s = strip(20.0);
    let plane = plane_through(DVec3::new(1.0, 0.0, 0.0), DVec3::new(1.0, 0.02, 0.0));
    let place = DVec3::new(1.0 - 0.02 * 26.3, 26.3, 4.0 * (26.3f64 / 30.0).sin());
    let m = only_curve(&s, &plane, &Aabb::around(place, 0.2));
    lies_on(&m, &s, &plane);
    assert!(m.points.iter().any(|p| p.distance(place) < 0.3));
}
