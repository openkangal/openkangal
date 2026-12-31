// SPDX-License-Identifier: AGPL-3.0-or-later
//! The most bent place of a body, against radii worked out by hand.

use super::analysis::curvatures;
use super::most_bent::{most_bent, MostBent};
use crate::body::surface_patch;
use crate::brep::Solid;
use crate::bspline::{BsplineCurve, BsplineSurface, Interpolation};
use crate::curve::Curve;
use crate::geom::{Frame, Plane};
use crate::gsd_surface::{grid_sheet, revolve_curves};
use crate::primitive::{make_box, make_cone, make_cylinder, make_torus};
use crate::profile::{find_paths, Curve2};
use crate::revolve::revolve_sheet;
use crate::surface::{Surface, Torus};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

fn most(s: &Solid) -> MostBent {
    let found = most_bent(s);
    assert_eq!((found.without_value, found.unread), (0, 0));
    found.most.expect("it is bent")
}

#[test]
fn known_bodies_have_their_radius_at_its_place() {
    let flat = make_box(&Frame::WORLD, 10.0, 20.0, 30.0).unwrap();
    assert_eq!(most_bent(&flat).most, None);
    let tube = make_cylinder(&Frame::WORLD, 5.0, 12.0).unwrap();
    assert!((most(&tube).bend - 0.2).abs() < 1e-12);
    // A ring of a thick wire: the hole of radius 5 bends more than the wire
    // of radius 7.
    let ring = make_torus(&Frame::WORLD, 12.0, 7.0).unwrap();
    let found = most(&ring);
    assert!((found.bend - 0.2).abs() < 1e-9, "{found:?}");
    assert!((found.at.truncate().length() - 5.0).abs() < 1e-4);
    assert!(found.at.z.abs() < 1e-2);
}

/// A cone bends most at its narrow end, on the edge of the face; with a tip it
/// bends without end there, which is said and not given as a number.
#[test]
fn a_cone_is_read_at_its_edge_and_not_at_its_tip() {
    let slant = 20.0_f64.hypot(6.0);
    let cone = make_cone(&Frame::WORLD, 10.0, 4.0, 20.0).unwrap();
    let found = most(&cone);
    // The radius across a cone is that of its circle over the cosine.
    let radius = 4.0 * slant / 20.0;
    assert!((1.0 / found.bend - radius).abs() < 1e-9, "{found:?}");
    assert!((found.at.z - 20.0).abs() < 1e-9);
    let tip = make_cone(&Frame::WORLD, 10.0, 0.0, 20.0).unwrap();
    assert_eq!(most_bent(&tip).without_value, 1);
}

/// A sheet over a rectangle: straight along y, with the heights `z` over the
/// Greville places of a cubic with knots `step` apart along x.
fn sheet(z: &[f64], step: f64) -> Solid {
    let n = z.len();
    let last = (n - 3) as f64 * step;
    let mut knots = vec![0.0; 4];
    knots.extend((1..n - 3).map(|k| k as f64 * step));
    knots.extend([last; 4]);
    let x = |i: usize| (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0;
    let mut points = Vec::new();
    for (i, z) in z.iter().enumerate() {
        points.extend([0.0, 25.0].map(|y| DVec3::new(x(i), y, *z)));
    }
    let across = vec![0.0, 0.0, 25.0, 25.0];
    let patch = BsplineSurface::new([3, 1], [knots.clone(), across], [n, 2], points, None);
    grid_sheet(&[vec![patch.unwrap()]], false, false).unwrap()
}

/// One narrow ripple in a wide sheet, 0.05 mm of its control points: a mesh
/// that shows the sheet as flat steps over it.
#[test]
fn a_narrow_ripple_is_found() {
    let mut z = vec![0.0; 43];
    z[20] = 0.05;
    let found = most(&sheet(&z, 1.0));
    // The second derivative of a cubic basis function is -2 at its middle.
    assert!((found.bend - 0.1).abs() < 1e-9, "{found:?}");
    assert!((found.at.x - 19.0).abs() < 1e-3);
}

/// A bowl `x²/40 + y²/100` off the middle of its sheet: radius 20 at its
/// bottom, which is no place of a regular grid.
#[test]
fn the_bottom_of_a_bowl_is_climbed_to() {
    let (a, b): ([f64; 2], [f64; 2]) = ([-7.3, 11.9], [-9.1, 6.7]);
    let place = |r: [f64; 2]| [r[0], 0.5 * (r[0] + r[1]), r[1]];
    // The control values of a square over [p, q]: p², pq, q².
    let square = |r: [f64; 2]| [r[0] * r[0], r[0] * r[1], r[1] * r[1]];
    let mut points = Vec::new();
    for i in 0..3 {
        for j in 0..3 {
            let z = square(a)[i] / 40.0 + square(b)[j] / 100.0;
            points.push(DVec3::new(place(a)[i], place(b)[j], z));
        }
    }
    let knots = |r: [f64; 2]| vec![r[0], r[0], r[0], r[1], r[1], r[1]];
    let patch = BsplineSurface::new([2, 2], [knots(a), knots(b)], [3, 3], points, None);
    let found = most(&grid_sheet(&[vec![patch.unwrap()]], false, false).unwrap());
    assert!((1.0 / found.bend - 20.0).abs() < 1e-9, "{found:?}");
    assert!(found.at.length() < 1e-4);
}

/// A piece of a ring, middle radius 30 and tube 20, 0 farthest from the axis:
/// the hole counts where the piece reaches it, on the border where it ends
/// before, and the tube where the piece ends early enough.
#[test]
fn a_piece_of_a_ring_is_read_where_it_ends() {
    let ring = Surface::Torus(Torus {
        frame: Frame::WORLD,
        major: 30.0,
        minor: 20.0,
    });
    for (half, radius, off) in [(150.0_f64, 14.641016, Some(12.679492)), (120.0, 20.0, None)] {
        let half = half.to_radians();
        let sheet = surface_patch(&ring, [0.0, 3.0], [-half, half]).unwrap();
        let found = most(&sheet);
        let r = 1.0 / found.bend;
        assert!((r / radius - 1.0).abs() < 1e-6, "{r} for {radius}");
        if let Some(off) = off {
            assert!((found.at.truncate().length() - off).abs() < 1e-3);
        }
    }
    let whole = most(&make_torus(&Frame::WORLD, 30.0, 20.0).unwrap());
    assert!((whole.bend - 0.1).abs() < 1e-7, "{whole:?}");
}

/// One patch with these control points, row by row across.
fn patch(degree: [usize; 2], points: Vec<DVec3>) -> Solid {
    let count = degree.map(|p| p + 1);
    let knots = degree.map(|p| [vec![0.0; p + 1], vec![1.0; p + 1]].concat());
    let patch = BsplineSurface::new(degree, knots, count, points, None).unwrap();
    grid_sheet(&[vec![patch]], false, false).unwrap()
}

/// `y = x³/1200`: most bent where x⁴ = 1200²/45, by turns on both sides.
#[test]
fn a_cubic_has_its_two_peaks() {
    let across = [
        (-30.0, -22.5),
        (-20.0 / 3.0, 30.0),
        (50.0 / 3.0, -40.0),
        (40.0, 160.0 / 3.0),
    ];
    let points = across
        .iter()
        .flat_map(|&(x, z)| [0.0, 25.0].map(|y| DVec3::new(x, y, z)));
    let found = most(&patch([3, 1], points.collect()));
    assert!(
        (1.0 / found.bend / 19.656870 - 1.0).abs() < 1e-6,
        "{found:?}"
    );
    assert!((found.at.x.abs() - 13.374806).abs() < 1e-3, "{found:?}");
}

/// The same curve with a little bend across, on a net 30 degrees askew to it:
/// its peak lies on a ridge that no step along the net climbs.
#[test]
fn a_peak_on_a_skew_ridge_is_reached() {
    let heights = [
        [-0.7242687523, 0.9044169672, -1.076939653, -0.001671946024],
        [1.987299413, -0.2075720264, -1.682358786, 4.229605800],
        [-7.320511931, -4.901440528, 2.567842572, 21.75400404],
        [20.67515029, 36.14566454, 60.99651750, 101.8943758],
    ];
    let mut points = Vec::new();
    for (i, row) in heights.iter().enumerate() {
        for (j, z) in row.iter().enumerate() {
            let (x, y) = (15.0 * i as f64 - 5.0, 40.0 / 3.0 * j as f64 - 10.0);
            points.push(DVec3::new(x, y, *z));
        }
    }
    let found = most(&patch([3, 3], points));
    assert!(
        (1.0 / found.bend / 19.656870 - 1.0).abs() < 1e-6,
        "{found:?}"
    );
    let (sin, cos) = 30.0_f64.to_radians().sin_cos();
    let along = found.at.x * cos + found.at.y * sin;
    let across = found.at.y * cos - found.at.x * sin;
    assert!((along - 13.374806).abs() < 1e-3, "{found:?}");
    assert!(across.abs() < 0.05, "{found:?}");
}

/// Half an ellipse, half axes 30 and 12, turned about its long axis: the tips
/// are poles, where only the parameters fail. The radius there is 12²/30.
#[test]
fn the_tip_of_an_egg_has_its_radius() {
    let half = Curve2::Ellipse {
        center: DVec2::ZERO,
        major: DVec2::X * 30.0,
        minor: 12.0,
        arc: Some([DVec2::X * 30.0, DVec2::X * -30.0]),
    };
    let paths = find_paths(&[half], 1e-9).unwrap();
    let (egg, _) = revolve_sheet(&Plane::XY, &paths, DVec2::ZERO, DVec2::X, TAU).unwrap();
    let found = most(&egg);
    assert!((1.0 / found.bend / 4.8 - 1.0).abs() < 1e-5, "{found:?}");
    assert!((found.at.x.abs() - 30.0).abs() < 1e-3, "{found:?}");
}

/// A tube of radius 40 with waves of 0.005, 25 long: the bend along the axis
/// changes sign from crest to trough, and with it the product of the two.
#[test]
fn small_waves_on_a_tube_show_in_the_bend_along_it() {
    let point = |k: i32| {
        let z = 0.25 * f64::from(k) - 25.0;
        DVec3::new(40.0 + 0.005 * (TAU * z / 25.0).sin(), 0.0, z)
    };
    let points: Vec<DVec3> = (0..=300).map(point).collect();
    let c = BsplineCurve::interpolate(&points, &Interpolation::default()).unwrap();
    let range = c.domain();
    let run = [(Curve::Bspline(Arc::new(c)), range)];
    let (tube, _) = revolve_curves(&run, DVec3::ZERO, DVec3::Z, 0.0, 1.0).unwrap();
    let face = &tube.faces[0];
    for (z, across, along) in [
        (6.25, 0.02499687539, 3.158273e-4),
        (18.75, 0.02500312539, -3.158273e-4),
    ] {
        let wave = 0.005 * (TAU * z / 25.0_f64).sin();
        let (sin, cos) = 0.5_f64.sin_cos();
        let at = DVec3::new((40.0 + wave) * cos, (40.0 + wave) * sin, z);
        let uv = face.surface.closest(at).0;
        // Against the outward normal both are negative on a crest.
        let c = curvatures(&face.surface, uv, DVec3::new(cos, sin, 0.0)).unwrap();
        let (small, large) = if c.min.abs() < c.max.abs() {
            (c.min, c.max)
        } else {
            (c.max, c.min)
        };
        assert!((large / -across - 1.0).abs() < 1e-3, "{c:?}");
        assert!((small / -along - 1.0).abs() < 1e-3, "{c:?}");
    }
}
