// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface extrusion of open and closed profile paths.

use super::*;
use crate::brep::BodyKind;
use crate::measure::sheet_properties;
use crate::profile::{find_paths, Curve2, PathError};
use crate::tess::tessellate;

fn v2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> Curve2 {
    Curve2::Line { a, b }
}

fn paths(curves: &[Curve2]) -> Vec<Path> {
    find_paths(curves, 1e-9).expect("paths")
}

/// The sheet is valid, has one face per profile edge, `shells` pieces, and
/// the area returned.
fn valid(s: &Solid, src: &[usize], shells: usize) -> f64 {
    assert_eq!(check_sheet(s), Ok(()));
    assert_eq!(s.kind(), Some(BodyKind::Sheet));
    assert_eq!(src.len(), s.faces.len());
    assert_eq!(s.shells.len(), shells);
    let mesh = tessellate(s);
    assert!(!mesh.tris.is_empty());
    sheet_properties(s).expect("faces").area
}

fn close(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps * (1.0 + b.abs()), "{a} != {b}");
}

/// An L of two lines with a tangent fillet arc between them: a bracket's
/// open profile.
fn bent_chain() -> Vec<Curve2> {
    vec![
        line(v2(0.0, 0.0), v2(30.0, 0.0)),
        // Quarter arc of radius 5 around (30, 5), from (30, 0) to (35, 5).
        Curve2::Arc {
            center: v2(30.0, 5.0),
            start: v2(30.0, 0.0),
            end: v2(35.0, 5.0),
        },
        line(v2(35.0, 5.0), v2(35.0, 25.0)),
    ]
}

#[test]
fn a_line_sweeps_one_planar_face_with_exact_area() {
    let p = paths(&[line(v2(0.0, 0.0), v2(40.0, 0.0))]);
    let (s, src) = extrude_sheet(&Plane::XY, &p, DVec3::Z, 0.0, 15.0).unwrap();
    assert_eq!(src, [0]);
    close(valid(&s, &src, 1), 600.0, 1e-9);
    assert_eq!(s.free_edges().len(), 4);
    assert!(matches!(s.faces[0].surface, Surface::Plane(_)));
}

#[test]
fn a_chain_of_lines_and_an_arc_is_one_connected_sheet() {
    let p = paths(&bent_chain());
    assert_eq!(p.len(), 1);
    assert!(!p[0].closed);
    // Both limits: from -5 to 20.
    let (s, src) = extrude_sheet(&Plane::XY, &p, DVec3::Z, -5.0, 20.0).unwrap();
    let length = 30.0 + 5.0 * std::f64::consts::FRAC_PI_2 + 20.0;
    close(valid(&s, &src, 1), length * 25.0, 1e-9);
    assert!(matches!(s.faces[1].surface, Surface::Cylinder(_)));
    // Two inner edges shared, the rest free: 3 + 3 along, 2 ends.
    assert_eq!(s.free_edges().len(), 8);
}

#[test]
fn a_spline_chain_sweeps_extrusion_faces() {
    let spline = Curve2::Spline {
        points: vec![v2(0.0, 0.0), v2(10.0, 6.0), v2(20.0, 0.0), v2(30.0, 4.0)],
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let curves = [spline.clone(), line(v2(30.0, 4.0), v2(40.0, 4.0))];
    let p = paths(&curves);
    let (s, src) = extrude_sheet(&Plane::XY, &p, DVec3::Z, 0.0, 10.0).unwrap();
    let area = valid(&s, &src, 1);
    assert!(matches!(s.faces[0].surface, Surface::Extrusion(_)));
    // The spline's length from a fine polyline.
    let pts = spline.polyline();
    let len: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    close(area, (len + 10.0) * 10.0, 1e-3);
}

#[test]
fn separate_chains_make_separate_pieces_of_one_sheet() {
    let curves = [
        line(v2(0.0, 0.0), v2(10.0, 0.0)),
        line(v2(0.0, 20.0), v2(10.0, 20.0)),
        line(v2(10.0, 20.0), v2(10.0, 30.0)),
    ];
    let p = paths(&curves);
    assert_eq!(p.len(), 2);
    let (s, src) = extrude_sheet(&Plane::XY, &p, DVec3::Z, 0.0, 5.0).unwrap();
    assert_eq!(src, [0, 1, 2]);
    close(valid(&s, &src, 2), 30.0 * 5.0, 1e-9);
}

#[test]
fn a_closed_loop_sweeps_an_open_tube_without_caps() {
    let curves = [
        line(v2(0.0, 0.0), v2(20.0, 0.0)),
        line(v2(20.0, 0.0), v2(20.0, 10.0)),
        line(v2(20.0, 10.0), v2(0.0, 10.0)),
        line(v2(0.0, 10.0), v2(0.0, 0.0)),
    ];
    let p = paths(&curves);
    assert!(p[0].closed);
    let (s, src) = extrude_sheet(&Plane::XY, &p, DVec3::Z, 0.0, 8.0).unwrap();
    close(valid(&s, &src, 1), 60.0 * 8.0, 1e-9);
    // The two rims are the only free edges.
    assert_eq!(s.free_edges().len(), 8);
    let props = sheet_properties(&s).unwrap();
    close(props.boundary_length, 120.0, 1e-9);
}

#[test]
fn a_circle_sweeps_one_cylindrical_face_with_a_seam() {
    let p = paths(&[Curve2::Circle {
        center: v2(5.0, 5.0),
        radius: 4.0,
    }]);
    let (s, src) = extrude_sheet(&Plane::YZ, &p, Plane::YZ.normal(), 0.0, 10.0).unwrap();
    assert_eq!(s.faces.len(), 1);
    close(valid(&s, &src, 1), TAU * 4.0 * 10.0, 1e-9);
}

#[test]
fn an_oblique_line_sweeps_a_parallelogram() {
    let p = paths(&[line(v2(0.0, 0.0), v2(40.0, 0.0))]);
    let dir = DVec3::new(0.0, 1.0, 1.0).normalize();
    let (s, src) = extrude_sheet(&Plane::XY, &p, dir, 0.0, 10.0).unwrap();
    // |x × dir| = 1: the parallelogram is a rectangle 40 × 10.
    close(valid(&s, &src, 1), 400.0, 1e-9);
    let dir = DVec3::new(1.0, 0.0, 1.0).normalize();
    let (s, src) = extrude_sheet(&Plane::XY, &p, dir, 0.0, 10.0).unwrap();
    close(
        valid(&s, &src, 1),
        400.0 * std::f64::consts::FRAC_1_SQRT_2,
        1e-9,
    );
}

/// The area a planar curve sweeps along unit `dir` over `h`:
/// `h ∫ |t × dir| ds`, by a fine sum.
fn swept_area(points: &[DVec2], dir: DVec3, h: f64) -> f64 {
    points
        .windows(2)
        .map(|w| {
            let d = w[1] - w[0];
            DVec3::new(d.x, d.y, 0.0).cross(dir).length()
        })
        .sum::<f64>()
        * h
}

#[test]
fn an_oblique_arc_chain_sweeps_ruled_b_spline_faces() {
    let curves = bent_chain();
    let p = paths(&curves);
    let dir = DVec3::new(0.3, -0.2, 1.0).normalize();
    let (s, src) = extrude_sheet(&Plane::XY, &p, dir, 0.0, 12.0).unwrap();
    let area = valid(&s, &src, 1);
    assert!(matches!(s.faces[1].surface, Surface::Bspline(_)));
    let fine: Vec<DVec2> = (0..=4000)
        .map(|k| {
            let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::FRAC_PI_2 * k as f64 / 4000.0;
            v2(30.0, 5.0) + DVec2::from_angle(a) * 5.0
        })
        .collect();
    let expected = swept_area(&[v2(0.0, 0.0), v2(30.0, 0.0)], dir, 12.0)
        + swept_area(&fine, dir, 12.0)
        + swept_area(&[v2(35.0, 5.0), v2(35.0, 25.0)], dir, 12.0);
    close(area, expected, 1e-4);
}

#[test]
fn an_oblique_circle_sweeps_a_closed_tube_of_two_halves() {
    let p = paths(&[Curve2::Circle {
        center: v2(0.0, 0.0),
        radius: 6.0,
    }]);
    let dir = DVec3::new(1.0, 0.0, 2.0).normalize();
    let (s, src) = extrude_sheet(&Plane::XY, &p, dir, 0.0, 10.0).unwrap();
    assert_eq!(src, [0, 0]);
    let area = valid(&s, &src, 1);
    let fine: Vec<DVec2> = (0..=8000)
        .map(|k| DVec2::from_angle(TAU * k as f64 / 8000.0) * 6.0)
        .collect();
    close(area, swept_area(&fine, dir, 10.0), 1e-4);
    assert_eq!(s.free_edges().len(), 4);
}

#[test]
fn bad_directions_and_ranges_are_refused() {
    let p = paths(&[line(v2(0.0, 0.0), v2(40.0, 0.0))]);
    let in_plane = extrude_sheet(&Plane::XY, &p, DVec3::X, 0.0, 10.0);
    assert!(matches!(in_plane, Err(BodyError::BadValue(_))));
    let zero = extrude_sheet(&Plane::XY, &p, DVec3::ZERO, 0.0, 10.0);
    assert!(matches!(zero, Err(BodyError::BadValue(_))));
    let empty = extrude_sheet(&Plane::XY, &p, DVec3::Z, 5.0, 5.0);
    assert!(matches!(empty, Err(BodyError::BadValue(_))));
    assert_eq!(
        extrude_sheet(&Plane::XY, &[], DVec3::Z, 0.0, 1.0),
        Err(BodyError::Empty)
    );
}

#[test]
fn paths_refuse_branches_and_profiles_without_curves() {
    let tee = [
        line(v2(0.0, 0.0), v2(10.0, 0.0)),
        line(v2(10.0, 0.0), v2(20.0, 0.0)),
        line(v2(10.0, 0.0), v2(10.0, 10.0)),
    ];
    match find_paths(&tee, 1e-9) {
        Err(PathError::Branch { point, curves }) => {
            assert!(point.distance(v2(10.0, 0.0)) < 1e-9);
            assert_eq!(curves, [0, 1, 2]);
        }
        other => panic!("{other:?}"),
    }
    let point = [Curve2::Point { p: v2(1.0, 1.0) }];
    assert!(matches!(find_paths(&point, 1e-9), Err(PathError::Empty)));
    assert!(matches!(find_paths(&[], 1e-9), Err(PathError::Empty)));
}

#[test]
fn a_path_runs_from_end_to_end_whatever_the_order_of_its_curves() {
    // Drawn out of order and with the middle line backwards.
    let curves = [
        line(v2(20.0, 10.0), v2(20.0, 20.0)),
        line(v2(10.0, 0.0), v2(0.0, 0.0)),
        line(v2(20.0, 10.0), v2(10.0, 0.0)),
    ];
    let p = paths(&curves);
    assert_eq!(p.len(), 1);
    let path = &p[0];
    assert!(!path.closed);
    assert_eq!(path.points.len(), 4);
    // The lowest curve runs forward.
    let k = path.src.iter().position(|&c| c == 0).unwrap();
    assert!(path.points[k].distance(v2(20.0, 10.0)) < 1e-12);
    assert!(path.points[k + 1].distance(v2(20.0, 20.0)) < 1e-12);
    // Every edge starts where the one before ends.
    let ends = [v2(0.0, 0.0), v2(20.0, 20.0)];
    assert!(ends.iter().any(|e| e.distance(path.points[0]) < 1e-12));
    assert!(ends.iter().any(|e| e.distance(path.points[3]) < 1e-12));
}
