// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface revolution of open and closed profile paths.

use super::*;
use crate::brep::BodyKind;
use crate::measure::sheet_properties;
use crate::profile::{find_paths, Curve2};
use crate::tess::tessellate;
use std::f64::consts::{FRAC_PI_2, PI};

fn v2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> Curve2 {
    Curve2::Line { a, b }
}

/// Revolves the curves (in the XY plane, x the radius) about the y axis.
fn turn(curves: &[Curve2], angle: f64) -> Result<(Solid, Vec<usize>), RevolveError> {
    let paths = find_paths(curves, 1e-9).expect("paths");
    revolve_sheet(&Plane::XY, &paths, DVec2::ZERO, DVec2::Y, angle)
}

/// Checks the sheet and returns its area and free edge count.
fn valid(s: &Solid, src: &[usize]) -> (f64, usize) {
    assert_eq!(check_sheet(s), Ok(()));
    assert_eq!(s.kind(), Some(BodyKind::Sheet));
    assert_eq!(src.len(), s.faces.len());
    assert!(!tessellate(s).tris.is_empty());
    (sheet_properties(s).unwrap().area, s.free_edges().len())
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * (1.0 + b.abs()), "{a} != {b}");
}

#[test]
fn a_line_along_the_axis_turns_into_an_open_tube() {
    let (s, src) = turn(&[line(v2(10.0, 0.0), v2(10.0, 20.0))], TAU).unwrap();
    let (area, free) = valid(&s, &src);
    close(area, TAU * 10.0 * 20.0);
    assert_eq!(free, 2);
    assert!(matches!(s.faces[0].surface, Surface::Cylinder(_)));
}

#[test]
fn a_cup_from_the_axis_is_a_disc_and_a_cylinder_with_a_pole() {
    let curves = [
        line(v2(0.0, 0.0), v2(10.0, 0.0)),
        line(v2(10.0, 0.0), v2(10.0, 20.0)),
    ];
    let (s, src) = turn(&curves, TAU).unwrap();
    assert_eq!(src, [0, 1]);
    let (area, free) = valid(&s, &src);
    close(area, PI * 100.0 + TAU * 10.0 * 20.0);
    // The rim is the only free edge.
    assert_eq!(free, 1);
    assert_eq!(s.shells.len(), 1);
}

#[test]
fn an_annulus_and_a_cone_with_its_apex_on_the_axis() {
    let (s, src) = turn(&[line(v2(5.0, 0.0), v2(15.0, 0.0))], TAU).unwrap();
    close(valid(&s, &src).0, PI * (225.0 - 25.0));
    let (s, src) = turn(&[line(v2(0.0, 0.0), v2(10.0, 10.0))], TAU).unwrap();
    let (area, free) = valid(&s, &src);
    close(area, PI * 10.0 * 200f64.sqrt());
    assert_eq!(free, 1);
    assert!(matches!(s.faces[0].surface, Surface::Cone(_)));
}

#[test]
fn a_half_circle_from_pole_to_pole_closes_into_a_sphere() {
    let arc = Curve2::Arc {
        center: v2(0.0, 0.0),
        start: v2(0.0, -5.0),
        end: v2(0.0, 5.0),
    };
    let (s, src) = turn(&[arc], TAU).unwrap();
    let (area, free) = valid(&s, &src);
    close(area, 4.0 * PI * 25.0);
    assert_eq!(free, 0);
    // A half turn: a hemisphere bounded by two half circles.
    let arc = Curve2::Arc {
        center: v2(0.0, 0.0),
        start: v2(0.0, -5.0),
        end: v2(0.0, 5.0),
    };
    let (s, src) = turn(&[arc], PI).unwrap();
    let (area, free) = valid(&s, &src);
    close(area, 2.0 * PI * 25.0);
    assert_eq!(free, 2);
}

#[test]
fn an_arc_off_the_axis_sweeps_a_torus_band() {
    // The outer half of a circle of radius 5 around (20, 0).
    let arc = Curve2::Arc {
        center: v2(20.0, 0.0),
        start: v2(20.0, -5.0),
        end: v2(20.0, 5.0),
    };
    let (s, src) = turn(&[arc], TAU).unwrap();
    let (area, free) = valid(&s, &src);
    close(area, TAU * 5.0 * (20.0 * PI + 10.0));
    assert_eq!(free, 2);
    assert!(matches!(s.faces[0].surface, Surface::Torus(_)));
}

#[test]
fn a_partial_turn_of_a_chain_has_free_profile_edges_at_both_ends() {
    let curves = [
        line(v2(10.0, 0.0), v2(10.0, 20.0)),
        line(v2(10.0, 20.0), v2(20.0, 30.0)),
    ];
    let (s, src) = turn(&curves, FRAC_PI_2).unwrap();
    let (area, free) = valid(&s, &src);
    let cone = PI * (10.0 + 20.0) * 200f64.sqrt();
    close(area, (TAU * 10.0 * 20.0 + cone) / 4.0);
    // Two profile edges at each end, the parallels of both chain ends.
    assert_eq!(free, 6);
}

#[test]
fn a_whole_circle_turns_into_a_torus_closed_both_ways() {
    let c = Curve2::Circle {
        center: v2(20.0, 0.0),
        radius: 4.0,
    };
    let (s, src) = turn(std::slice::from_ref(&c), TAU).unwrap();
    let (area, free) = valid(&s, &src);
    close(area, 4.0 * PI * PI * 20.0 * 4.0);
    assert_eq!(free, 0);
    let (s, src) = turn(&[c], PI).unwrap();
    let (area, free) = valid(&s, &src);
    close(area, 2.0 * PI * PI * 20.0 * 4.0);
    assert_eq!(free, 2);
}

#[test]
fn a_closed_loop_turns_into_a_closed_ring_sheet() {
    let curves = [
        line(v2(10.0, 0.0), v2(20.0, 0.0)),
        line(v2(20.0, 0.0), v2(20.0, 5.0)),
        line(v2(20.0, 5.0), v2(10.0, 5.0)),
        line(v2(10.0, 5.0), v2(10.0, 0.0)),
    ];
    let (s, src) = turn(&curves, TAU).unwrap();
    let (area, free) = valid(&s, &src);
    let expected = 2.0 * PI * (400.0 - 100.0) + TAU * 20.0 * 5.0 + TAU * 10.0 * 5.0;
    close(area, expected);
    assert_eq!(free, 0);
    assert_eq!(s.faces.len(), 4);
}

#[test]
fn a_profile_on_the_other_side_of_the_axis_turns_the_same() {
    // Mirrored about the axis: the same surface area.
    let curves = [
        line(v2(-10.0, 0.0), v2(-10.0, 20.0)),
        Curve2::Arc {
            center: v2(-15.0, 20.0),
            start: v2(-10.0, 20.0),
            end: v2(-20.0, 20.0),
        },
    ];
    let (s, src) = turn(&curves, TAU).unwrap();
    let (area, _) = valid(&s, &src);
    // Torus band: the upper half of a circle of radius 5 around r = 15.
    let band = TAU * 5.0 * 15.0 * PI;
    close(area, TAU * 10.0 * 20.0 + band);
}

#[test]
fn crossing_or_touching_the_axis_between_curves_is_refused() {
    let crossing = turn(&[line(v2(-5.0, 0.0), v2(5.0, 10.0))], TAU);
    assert!(matches!(
        crossing,
        Err(RevolveError::CrossesAxis { curve: 0 })
    ));
    let vee = [
        line(v2(10.0, 0.0), v2(0.0, 5.0)),
        line(v2(0.0, 5.0), v2(10.0, 10.0)),
    ];
    assert!(matches!(
        turn(&vee, TAU),
        Err(RevolveError::TouchesAxis { .. })
    ));
    let spline = Curve2::Spline {
        points: vec![v2(5.0, 0.0), v2(8.0, 4.0), v2(6.0, 9.0)],
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let (s, src) = turn(&[spline], TAU).unwrap();
    assert_eq!((src.len(), s.faces.len()), (1, 1));
    assert!(matches!(
        turn(&[line(v2(5.0, 0.0), v2(5.0, 1.0))], 0.0),
        Err(RevolveError::BadAngle)
    ));
}

#[test]
fn a_piece_on_the_axis_sweeps_nothing() {
    // Up the axis, then out: a disc at the top only.
    let curves = [
        line(v2(0.0, 0.0), v2(0.0, 10.0)),
        line(v2(0.0, 10.0), v2(8.0, 10.0)),
    ];
    let (s, src) = turn(&curves, TAU).unwrap();
    assert_eq!(src, [1]);
    close(valid(&s, &src).0, PI * 64.0);
}
