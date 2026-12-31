// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the surface shape operations on realistic parts: the side skin of
//! a rounded housing offset, a draft wall extrapolated, a bottle shoulder
//! blended to its neck.

use super::*;
use crate::body::extrude_sheet;
use crate::brep::Solid;
use crate::bspline::BsplineCurve;
use crate::check::{check_sheet, check_wire};
use crate::curve::{Circle, Curve, Line};
use crate::geom::Plane;
use crate::gsd_surface::Chain;
use crate::profile::{Path, Seg};
use crate::revolve::revolve_sheet;
use crate::tess::tessellate;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, TAU};

const XY: Plane = Plane {
    origin: DVec3::ZERO,
    x: DVec3::X,
    y: DVec3::Y,
};

const XZ: Plane = Plane {
    origin: DVec3::ZERO,
    x: DVec3::X,
    y: DVec3::Z,
};

/// The side skin of a rounded housing 60 x 20 x 30: a stadium (two lines,
/// two half circles of radius 10 about (±20, 0)) extruded 30 up. Faces in
/// order: bottom line, right arc, top line, left arc.
fn housing_skin() -> Solid {
    let path = Path {
        points: vec![
            DVec2::new(-20.0, -10.0),
            DVec2::new(20.0, -10.0),
            DVec2::new(20.0, 10.0),
            DVec2::new(-20.0, 10.0),
        ],
        segs: vec![
            Seg::Line,
            Seg::Arc {
                center: DVec2::new(20.0, 0.0),
                radius: 10.0,
                ccw: true,
            },
            Seg::Line,
            Seg::Arc {
                center: DVec2::new(-20.0, 0.0),
                radius: 10.0,
                ccw: true,
            },
        ],
        src: vec![0, 1, 2, 3],
        closed: true,
    };
    let (sheet, src) = extrude_sheet(&XY, &[path], DVec3::Z, 0.0, 30.0).unwrap();
    assert_eq!(src, vec![0, 1, 2, 3]);
    sheet
}

/// The distance of `p` from the stadium's spine (the segment between the
/// arc centres), in the plane of the profile.
fn from_spine(p: DVec3) -> f64 {
    let x = p.x.clamp(-20.0, 20.0);
    DVec2::new(p.x - x, p.y).length()
}

/// Every tessellation vertex of `body`.
fn samples(body: &Solid) -> Vec<DVec3> {
    tessellate(body).tris.iter().flat_map(|t| t.p).collect()
}

#[test]
fn an_offset_housing_skin_keeps_its_distance() {
    let skin = housing_skin();
    let made = offset_sheet(&skin, &[FaceOffset::Constant(2.0); 4], None).unwrap();
    check_sheet(&made.sheet).unwrap();
    assert_eq!(made.sheet.faces.len(), 4);
    let pts = samples(&made.sheet);
    assert!(!pts.is_empty());
    // One side or the other, the same for every point, 2 mm off.
    let side = from_spine(pts[0]) - 10.0;
    assert!((side.abs() - 2.0).abs() < 1e-6, "{side}");
    for p in pts {
        assert!((from_spine(p) - 10.0 - side).abs() < 1e-6, "{p}");
        assert!(p.z > -1e-6 && p.z < 30.0 + 1e-6);
    }
    // A sharp skin (an open box) is refused.
    let square = Path {
        points: vec![
            DVec2::new(-10.0, -10.0),
            DVec2::new(10.0, -10.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(-10.0, 10.0),
        ],
        segs: vec![Seg::Line; 4],
        src: vec![0, 1, 2, 3],
        closed: true,
    };
    let (boxed, _) = extrude_sheet(&XY, &[square], DVec3::Z, 0.0, 20.0).unwrap();
    assert!(matches!(
        offset_sheet(&boxed, &[FaceOffset::Constant(1.0); 4], None),
        Err(SheetOffsetError::SharpEdge { .. })
    ));
}

#[test]
fn a_variable_offset_follows_its_fixed_neighbours() {
    let skin = housing_skin();
    // The bottom wall 1 mm, the top wall 3 mm, the round ends between.
    let offsets = [
        FaceOffset::Constant(1.0),
        FaceOffset::Variable,
        FaceOffset::Constant(3.0),
        FaceOffset::Variable,
    ];
    let made = offset_sheet(&skin, &offsets, None).unwrap();
    check_sheet(&made.sheet).unwrap();
    let pts = samples(&made.sheet);
    let sign = (from_spine(pts[0]) - 10.0).signum();
    for p in &pts {
        let d = (from_spine(*p) - 10.0) * sign;
        // Between the two fixed distances everywhere (within the fit).
        assert!(d > 1.0 - 1e-3 && d < 3.0 + 1e-3, "{p} {d}");
        // On the walls, their own distance.
        if p.x.abs() < 19.0 {
            let want = if p.y < 0.0 { 1.0 } else { 3.0 };
            assert!((d - want).abs() < 1e-6, "{p} {d}");
        }
    }
    // An end is 2 mm off half way round (equally near both walls).
    let mid = pts
        .iter()
        .filter(|p| p.x > 20.0)
        .min_by(|a, b| a.y.abs().total_cmp(&b.y.abs()))
        .unwrap();
    assert!(
        ((from_spine(*mid) - 10.0) * sign - 2.0).abs() < 0.2,
        "{mid}"
    );
    // Both fixed walls touching each other would be a jump: refused.
    let jump = [FaceOffset::Constant(1.0), FaceOffset::Constant(2.0)]
        .into_iter()
        .chain([FaceOffset::Constant(1.0); 2])
        .collect::<Vec<_>>();
    assert!(matches!(
        offset_sheet(&skin, &jump, None),
        Err(SheetOffsetError::DistanceJump { .. })
    ));
}

/// The skin moved by 1 mm at its bottom to 3 mm at its top, round ends
/// included.
#[test]
fn an_offset_follows_a_distance_of_the_place() {
    let skin = housing_skin();
    let by = |p: DVec3| 2.0 + p.y / 10.0;
    let made = offset_sheet_by(&skin, &by).unwrap();
    check_sheet(&made.sheet).unwrap();
    let pts = samples(&made.sheet);
    let sign = (from_spine(pts[0]) - 10.0).signum();
    let mut worst: f64 = 0.0;
    for p in &pts {
        let d = (from_spine(*p) - 10.0) * sign;
        // Square to the skin: the point it came from is on the same radius.
        let from = p.y * 10.0 / from_spine(*p);
        worst = worst.max((d - (2.0 + from / 10.0)).abs());
    }
    println!("off by {worst}");
    assert!(worst < 1e-5, "{worst}");
    // A distance that jumps has no surface.
    let jumps = |p: DVec3| if p.x > 0.0 { 1.0 } else { 2.0 };
    assert!(offset_sheet_by(&skin, &jumps).is_err());
}

#[test]
fn a_rough_offset_stays_within_its_deviation() {
    let skin = housing_skin();
    let made = offset_sheet(&skin, &[FaceOffset::Constant(2.0); 4], Some(0.5)).unwrap();
    check_sheet(&made.sheet).unwrap();
    assert_eq!(made.faces.len(), 4);
    let pts = samples(&made.sheet);
    let side = (from_spine(pts[0]) - 10.0).signum() * 2.0;
    for p in pts {
        assert!((from_spine(p) - 10.0 - side).abs() < 0.5, "{p}");
    }
}

/// A draft wall: the line from (0, 0) to (40, 0) extruded 30 up, tilted
/// 5 degrees off the vertical.
fn draft_wall() -> Solid {
    let path = Path {
        points: vec![DVec2::new(0.0, 0.0), DVec2::new(40.0, 0.0)],
        segs: vec![Seg::Line],
        src: vec![0],
        closed: false,
    };
    let tilt = 5f64.to_radians();
    let dir = DVec3::new(0.0, tilt.sin(), tilt.cos());
    extrude_sheet(&XY, &[path], dir, 0.0, 30.0).unwrap().0
}

fn top_edge(sheet: &Solid) -> crate::brep::EdgeId {
    sheet
        .free_edges()
        .into_iter()
        .max_by(|&a, &b| {
            let z = |e: usize| {
                sheet.edges[e]
                    .eval(0.5 * (sheet.edges[e].t0 + sheet.edges[e].t1))
                    .z
            };
            z(a).total_cmp(&z(b))
        })
        .unwrap()
}

fn spec(limit: Limit<'_>, continuity: Continuity, assemble: bool) -> ExtrapolateSpec<'_> {
    ExtrapolateSpec {
        limit,
        continuity,
        bending: Bending::Even,
        extremities: Extremities::Tangent,
        assemble,
    }
}

#[test]
fn extrapolating_a_sheet_by_length_and_up_to_a_plane() {
    let wall = draft_wall();
    let top = top_edge(&wall);
    let tilt = 5f64.to_radians();
    // 10 mm on along the wall: up to 40 mm along its slope.
    let made = extrapolate_sheet(
        &wall,
        &[top],
        &spec(Limit::Length(10.0), Continuity::Tangent, true),
    )
    .unwrap();
    check_sheet(&made.body).unwrap();
    assert_eq!(made.body.faces.len(), 2);
    let pts = samples(&made.body);
    let zmax = pts.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    assert!((zmax - 40.0 * tilt.cos()).abs() < 1e-6, "{zmax}");
    // Still the plane of the wall.
    let n = DVec3::new(0.0, tilt.cos(), -tilt.sin());
    assert!(pts.iter().all(|p| p.dot(n).abs() < 1e-6));
    // Up to the plane z = 45, the extension alone.
    let plane = Plane {
        origin: DVec3::new(0.0, 0.0, 45.0),
        x: DVec3::X,
        y: DVec3::Y,
    };
    let made = extrapolate_sheet(
        &wall,
        &[top],
        &spec(Limit::UpTo(plane), Continuity::Tangent, false),
    )
    .unwrap();
    check_sheet(&made.body).unwrap();
    assert_eq!(made.body.faces.len(), 1);
    let pts = samples(&made.body);
    let zmax = pts.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    let zmin = pts.iter().map(|p| p.z).fold(f64::MAX, f64::min);
    assert!((zmax - 45.0).abs() < 1e-6 && (zmin - 30.0 * tilt.cos()).abs() < 1e-6);
    // A plane behind the edge is never reached.
    let behind = Plane {
        origin: DVec3::new(0.0, 0.0, 10.0),
        ..plane
    };
    assert!(matches!(
        extrapolate_sheet(
            &wall,
            &[top],
            &spec(Limit::UpTo(behind), Continuity::Tangent, true)
        ),
        Err(ExtrapolateError::Unreached)
    ));
    // An inner edge is not a boundary.
    let curved = housing_skin();
    let inner = (0..curved.edges.len())
        .find(|e| !curved.free_edges().contains(e))
        .unwrap();
    assert!(matches!(
        extrapolate_sheet(
            &curved,
            &[inner],
            &spec(Limit::Length(5.0), Continuity::Tangent, true)
        ),
        Err(ExtrapolateError::NotBoundary(_))
    ));
}

#[test]
fn a_curvature_extrapolation_of_a_round_end_stays_on_its_circle() {
    // A quarter of a cylinder of radius 10 (an arc extruded 20 up); its
    // straight side at (0, 10) carried on by curvature keeps the radius.
    let path = Path {
        points: vec![DVec2::new(10.0, 0.0), DVec2::new(0.0, 10.0)],
        segs: vec![Seg::Arc {
            center: DVec2::ZERO,
            radius: 10.0,
            ccw: true,
        }],
        src: vec![0],
        closed: false,
    };
    let (sheet, _) = extrude_sheet(&XY, &[path], DVec3::Z, 0.0, 20.0).unwrap();
    let side = sheet
        .free_edges()
        .into_iter()
        .find(|&e| {
            let p = sheet.edges[e].eval(sheet.edges[e].t0);
            let q = sheet.edges[e].eval(sheet.edges[e].t1);
            p.x.abs() < 1e-9 && q.x.abs() < 1e-9
        })
        .unwrap();
    let made = extrapolate_sheet(
        &sheet,
        &[side],
        &spec(Limit::Length(5.0), Continuity::Curvature, false),
    )
    .unwrap();
    check_sheet(&made.body).unwrap();
    for p in samples(&made.body) {
        assert!((DVec2::new(p.x, p.y).length() - 10.0).abs() < 1e-3, "{p}");
        assert!(p.x < 1e-6);
    }
}

#[test]
fn a_curve_extrapolated_tangent_and_by_curvature() {
    let ends = |w: &Solid| -> Vec<DVec3> {
        w.edges
            .iter()
            .flat_map(|e| [e.eval(e.t0), e.eval(e.t1)])
            .collect()
    };
    let line = crate::body::wire(&[(
        Curve::Line(Line {
            origin: DVec3::ZERO,
            dir: DVec3::X,
        }),
        [0.0, 10.0],
    )])
    .unwrap();
    let made = extrapolate_curve(
        &line,
        DVec3::new(10.0, 0.0, 0.0),
        &spec(Limit::Length(5.0), Continuity::Tangent, true),
    )
    .unwrap();
    check_wire(&made.body).unwrap();
    assert_eq!(made.body.edges.len(), 2);
    assert!(ends(&made.body)
        .iter()
        .any(|p| p.distance(DVec3::new(15.0, 0.0, 0.0)) < 1e-9));
    // A quarter circle run on by curvature: still on its circle, 5 mm of
    // arc further.
    let arc = crate::body::wire(&[(
        Curve::Circle(Circle {
            center: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            radius: 10.0,
        }),
        [0.0, FRAC_PI_2],
    )])
    .unwrap();
    let made = extrapolate_curve(
        &arc,
        DVec3::new(0.0, 10.0, 0.0),
        &spec(Limit::Length(5.0), Continuity::Curvature, true),
    )
    .unwrap();
    check_wire(&made.body).unwrap();
    let want = 10.0 * DVec3::new((FRAC_PI_2 + 0.5).cos(), (FRAC_PI_2 + 0.5).sin(), 0.0);
    let pts = ends(&made.body);
    assert!(pts.iter().all(|p| (p.length() - 10.0).abs() < 1e-9));
    assert!(pts.iter().any(|p| p.distance(want) < 1e-6), "{pts:?}");
}

/// A bottle: the body a cylinder of radius 30 up to z = 60, the neck one
/// of radius 10 from z = 80 to 100 (revolved sheets).
fn bottle() -> (Solid, Solid) {
    let tube = |r: f64, z0: f64, z1: f64| {
        let path = Path {
            points: vec![DVec2::new(r, z0), DVec2::new(r, z1)],
            segs: vec![Seg::Line],
            src: vec![0],
            closed: false,
        };
        revolve_sheet(&XZ, &[path], DVec2::ZERO, DVec2::Y, TAU)
            .unwrap()
            .0
    };
    (tube(30.0, 0.0, 60.0), tube(10.0, 80.0, 100.0))
}

/// The free circle of `sheet` at height `z`, as a closed chain.
fn rim(sheet: &Solid, z: f64) -> Chain {
    let e = sheet
        .free_edges()
        .into_iter()
        .find(|&e| (sheet.edges[e].eval(sheet.edges[e].t0).z - z).abs() < 1e-9)
        .unwrap();
    let edge = &sheet.edges[e];
    let (curve, _) = BsplineCurve::from_curve(&edge.curve, edge.t0, edge.t1).unwrap();
    Chain {
        curves: vec![curve],
        closed: true,
    }
}

#[test]
fn a_bottle_shoulder_blend_meets_both_supports() {
    let (body, neck) = bottle();
    let (low, high) = (rim(&body, 60.0), rim(&neck, 80.0));
    let side = |curve, support, continuity| BlendSide {
        curve,
        support: Some(support),
        continuity,
        tension: 1.0,
        tension_end: None,
        flip: false,
        closing: None,
        form: Default::default(),
    };
    for continuity in [Continuity::Tangent, Continuity::Curvature] {
        let a = side(&low, &body, continuity);
        let b = side(&high, &neck, continuity);
        let shoulder = blend([&a, &b], BlendSpec::Ratio).unwrap();
        check_sheet(&shoulder).unwrap();
        // Every point between the rims, inside the body's radius.
        for p in samples(&shoulder) {
            assert!(p.z > 60.0 - 1e-6 && p.z < 80.0 + 1e-6, "{p}");
            let r = DVec2::new(p.x, p.y).length();
            assert!(r < 30.0 + 1e-3 && r > 10.0 - 1e-3, "{p}");
        }
        // Tangent to both cylinders: its normal on each rim is radial.
        for (at, k) in [(30.0, 60.0), (10.0, 80.0)] {
            for angle in [0.3, 2.0, 4.5] {
                let p = DVec3::new(at * f64::cos(angle), at * f64::sin(angle), k);
                let face = shoulder
                    .faces
                    .iter()
                    .min_by(|f, g| {
                        let d = |f: &crate::brep::Face| {
                            f.surface.eval(f.surface.project(p)).distance(p)
                        };
                        d(f).total_cmp(&d(g))
                    })
                    .unwrap();
                let uv = face.surface.project(p);
                assert!(face.surface.eval(uv).distance(p) < 1e-3);
                let n = face.normal(uv);
                let radial = DVec3::new(angle.cos(), angle.sin(), 0.0);
                assert!(n.dot(radial).abs() > 0.999, "{continuity:?} {p} {n}");
            }
        }
    }
    // Point continuity needs no support; a ring with a lone end refused.
    let a = BlendSide {
        support: None,
        continuity: Continuity::Point,
        ..side(&low, &body, Continuity::Point)
    };
    let b = BlendSide {
        support: None,
        continuity: Continuity::Point,
        ..side(&high, &neck, Continuity::Point)
    };
    check_sheet(&blend([&a, &b], BlendSpec::Ratio).unwrap()).unwrap();
    let tangent = BlendSide {
        continuity: Continuity::Tangent,
        ..a
    };
    assert!(matches!(
        blend([&tangent, &b], BlendSpec::Ratio),
        Err(BlendError::NoSupport { .. })
    ));
}

#[test]
fn the_curvatures_of_a_cylinder_and_a_sphere() {
    // The housing's round end: radius 10, flat along its axis.
    let skin = housing_skin();
    let end = &skin.faces[1];
    let p = DVec3::new(30.0, 0.0, 15.0);
    let uv = end.surface.project(p);
    let c = analysis::curvatures(&end.surface, uv, end.normal(uv)).unwrap();
    assert!(c.min.abs().min(c.max.abs()) < 1e-9, "{c:?}");
    assert!((c.min.abs().max(c.max.abs()) - 0.1).abs() < 1e-9, "{c:?}");
    assert!(c.gaussian().abs() < 1e-9);
    assert!((c.mean().abs() - 0.05).abs() < 1e-9);
    // A sphere of radius 20: 1/20 both ways.
    let sphere = crate::surface::Surface::Sphere(crate::surface::Sphere {
        frame: crate::geom::Frame::WORLD,
        radius: 20.0,
    });
    let uv = sphere.project(DVec3::new(20.0, 0.0, 0.0));
    let c = analysis::curvatures(&sphere, uv, DVec3::X).unwrap();
    assert!((c.gaussian() - 1.0 / 400.0).abs() < 1e-9, "{c:?}");
    // The draft of the tilted wall against z: 5 degrees.
    let wall = draft_wall();
    let face = &wall.faces[0];
    let uv = face.surface.project(DVec3::new(20.0, 1.0, 10.0));
    let a = analysis::draft_angle(face.normal(uv), DVec3::Z).abs();
    assert!((a - 5f64.to_radians()).abs() < 1e-9, "{a}");
}

#[test]
fn a_gap_between_two_walls_is_found() {
    // Two walls end to end along x, 0.05 apart.
    let wall = |x0: f64, x1: f64| {
        let path = Path {
            points: vec![DVec2::new(x0, 0.0), DVec2::new(x1, 0.0)],
            segs: vec![Seg::Line],
            src: vec![0],
            closed: false,
        };
        extrude_sheet(&XY, &[path], DVec3::Z, 0.0, 20.0).unwrap().0
    };
    let (a, b) = (wall(0.0, 30.0), wall(30.05, 60.0));
    let found = joints::connections(&a, Some(&b), 0.1, 12);
    assert_eq!(found.len(), 1);
    let (d, angle, _) = found[0].worst();
    assert!((d - 0.05).abs() < 1e-9 && angle < 1e-9, "{d} {angle}");
    // Too far for a gap of 0.01.
    assert!(joints::connections(&a, Some(&b), 0.01, 12).is_empty());
}

/// The inner edges of a joined sheet: a flat wall running into a quarter
/// round is tangent there with a jump of curvature, two walls at a right
/// angle are not even tangent.
#[test]
fn the_joints_of_a_sheet_read_their_angle_and_curvature() {
    let path = Path {
        points: vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(20.0, 0.0),
            DVec2::new(30.0, 10.0),
            DVec2::new(10.0, 10.0),
        ],
        segs: vec![
            Seg::Line,
            Seg::Arc {
                center: DVec2::new(20.0, 10.0),
                radius: 10.0,
                ccw: true,
            },
            Seg::Line,
        ],
        src: vec![0, 1, 2],
        closed: false,
    };
    let sheet = extrude_sheet(&XY, &[path], DVec3::Z, 0.0, 20.0).unwrap().0;
    let found = joints::joints(&sheet, 8);
    assert_eq!(found.len(), 2);
    let mut worst: Vec<_> = found.iter().map(|c| c.worst()).collect();
    worst.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert!(
        worst[0].1 < 1e-9 && (worst[0].2 - 1.0).abs() < 1e-9,
        "{worst:?}"
    );
    assert!((worst[1].1 - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
}

/// The free edges of `sheet` at height `z`, chained head to tail.
fn loop_at(sheet: &Solid, z: f64) -> Chain {
    let mut left: Vec<BsplineCurve> = sheet
        .free_edges()
        .into_iter()
        .filter(|&e| (sheet.edges[e].eval(sheet.edges[e].t0).z - z).abs() < 1e-9)
        .map(|e| {
            let edge = &sheet.edges[e];
            BsplineCurve::from_curve(&edge.curve, edge.t0, edge.t1)
                .unwrap()
                .0
        })
        .collect();
    let mut curves = vec![left.remove(0)];
    while !left.is_empty() {
        let end = curves
            .last()
            .unwrap()
            .eval(curves.last().unwrap().domain()[1]);
        let k = left
            .iter()
            .position(|c| {
                let [a, b] = c.domain();
                c.eval(a).distance(end) < 1e-6 || c.eval(b).distance(end) < 1e-6
            })
            .unwrap();
        let c = left.remove(k);
        let a = c.domain()[0];
        curves.push(if c.eval(a).distance(end) < 1e-6 {
            c
        } else {
            c.reversed()
        });
    }
    Chain {
        curves,
        closed: true,
    }
}

#[test]
fn a_blend_from_a_circle_to_a_slot_is_fitted_across_the_slots_tangent_joints() {
    // A hair dryer's nozzle: the barrel's round rim (radius 30 at z 60)
    // blended up to a slot (the housing's stadium rim at z 30, lifted to
    // z 90). The slot's lines meet its arcs tangent; the blend's track
    // still changes speed there.
    let (body, _) = bottle();
    let low = rim(&body, 60.0);
    let skin = housing_skin();
    let mut slot = loop_at(&skin, 30.0);
    assert_eq!(slot.curves.len(), 4);
    for c in &mut slot.curves {
        *c = c.transformed(&crate::transform::Transform::translation(DVec3::new(
            0.0, 0.0, 60.0,
        )));
    }
    let side = |curve| BlendSide {
        curve,
        support: None,
        continuity: Continuity::Point,
        tension: 1.0,
        tension_end: None,
        flip: false,
        closing: None,
        form: Default::default(),
    };
    let (a, b) = (side(&low), side(&slot));
    let nozzle = blend([&a, &b], BlendSpec::Ratio).unwrap();
    check_sheet(&nozzle).unwrap();
    for p in samples(&nozzle) {
        assert!(p.z > 60.0 - 1e-6 && p.z < 90.0 + 1e-6, "{p}");
    }
}

/// A curve made on its support (an intersection, a split's edge) lies on
/// it only within its fit: a rim a few hundred-thousandths off the body is
/// still on it for a tangent blend, and the blend's edges are the input
/// curves exactly, so Join sews it to the neck without a gap.
#[test]
fn a_tangent_blend_takes_a_curve_lying_on_its_support_within_the_merging_distance() {
    let (body, neck) = bottle();
    let (low, high) = (rim(&body, 60.0), rim(&neck, 80.0));
    // The body's rim, 2e-5 mm outward: an intersection curve's fit.
    let off = Chain {
        curves: low
            .curves
            .iter()
            .map(|c| {
                let k = 1.0 + 2e-5 / 30.0;
                c.map_points(|p: DVec3| DVec3::new(p.x * k, p.y * k, p.z))
            })
            .collect(),
        closed: true,
    };
    let side = |curve, support| BlendSide {
        curve,
        support: Some(support),
        continuity: Continuity::Tangent,
        tension: 1.0,
        tension_end: None,
        flip: false,
        closing: None,
        form: Default::default(),
    };
    let shoulder = blend([&side(&off, &body), &side(&high, &neck)], BlendSpec::Ratio).unwrap();
    check_sheet(&shoulder).unwrap();
    let joined = crate::sew::join(&[&shoulder, &neck], &crate::sew::JoinOptions::default());
    assert_eq!(check_sheet(&joined.unwrap().body), Ok(()));
}
