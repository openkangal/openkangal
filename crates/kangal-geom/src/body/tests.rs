// SPDX-License-Identifier: AGPL-3.0-or-later
//! Open bodies: kinds, the sheet, wire and point checkers, orientation,
//! constructors, and what tessellation, transforms and measures do on them.

use super::*;
use crate::brep::BodyKind;
use crate::bspline::tests_surf::{tube, tube_solid};
use crate::bspline::BsplineSurface;
use crate::check::{check_body, check_solid, Entity};
use crate::geom::Frame;
use crate::measure::{face_properties, sheet_properties, solid_properties};
use crate::primitive::{make_box, make_cylinder, make_sphere};
use crate::profile::tests::rect;
use crate::profile::{find_loops, regions, Curve2};
use crate::surface::{Cylinder, Surface};
use crate::tess::tessellate;
use crate::transform::Transform;
use std::f64::consts::{PI, TAU};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn close(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps * (1.0 + b.abs())
}

fn errors(s: &Solid) -> Vec<Defect> {
    check_sheet(s).expect_err("the sheet is broken")
}

/// A sheet of planar polygons over `points`: each face lists its corners
/// counter-clockwise about its outward normal; edges between the same two
/// corners are shared. Shells by connectivity, no orientation fix-up.
fn poly_sheet(points: &[DVec3], faces: &[&[usize]]) -> Solid {
    let mut s = Solid::default();
    for &p in points {
        s.add_vertex(p);
    }
    for corners in faces {
        let n = corners.len();
        let mut lp = Vec::new();
        for k in 0..n {
            let (a, b) = (corners[k], corners[(k + 1) % n]);
            let found = s
                .edges
                .iter()
                .position(|e| (e.start, e.end) == (a, b) || (e.start, e.end) == (b, a));
            let ce = match found {
                Some(e) if s.edges[e].start == a => CoEdge::fwd(e),
                Some(e) => CoEdge::rev(e),
                None => {
                    let (pa, pb) = (points[a], points[b]);
                    let len = pa.distance(pb);
                    CoEdge::fwd(s.add_edge(
                        Curve::Line(Line::through(pa, pb)),
                        [0.0, len],
                        a,
                        b,
                        false,
                    ))
                }
            };
            lp.push(ce);
        }
        let (p0, p1, p2) = (
            points[corners[0]],
            points[corners[1]],
            points[corners[n - 1]],
        );
        let x = (p1 - p0).normalize();
        let normal = x.cross(p2 - p0).normalize();
        let plane = Plane {
            origin: p0,
            x,
            y: normal.cross(x),
        };
        s.add_face(Surface::Plane(plane), false, vec![lp]);
    }
    assign_shells(&mut s);
    s
}

/// Three unit squares in a row along `x`, in the plane `z = 0`.
fn strip() -> Solid {
    let pts: Vec<DVec3> = (0..4)
        .flat_map(|i| [v(i as f64, 0.0, 0.0), v(i as f64, 1.0, 0.0)])
        .collect();
    // Corner (i, 0) is 2i, (i, 1) is 2i + 1.
    poly_sheet(&pts, &[&[0, 2, 3, 1], &[2, 4, 5, 3], &[4, 6, 7, 5]])
}

fn area(s: &Solid) -> f64 {
    sheet_properties(s).expect("measurable").area
}

#[test]
fn kinds_follow_what_the_body_holds() {
    let b = make_box(&Frame::WORLD, 1.0, 2.0, 3.0).unwrap();
    assert_eq!(b.kind(), Some(BodyKind::Solid));
    assert_eq!(b.clone().into_sheet().kind(), Some(BodyKind::Sheet));
    assert_eq!(strip().kind(), Some(BodyKind::Sheet));
    let w = wire(&[(
        Curve::Line(Line::through(DVec3::ZERO, DVec3::X)),
        [0.0, 1.0],
    )])
    .unwrap();
    assert_eq!(w.kind(), Some(BodyKind::Wire));
    assert_eq!(
        point_body(&[DVec3::ZERO]).unwrap().kind(),
        Some(BodyKind::Point)
    );
    assert_eq!(Solid::default().kind(), None);
    assert_eq!(check_body(&Solid::default()), Err(vec![Defect::Empty]));
    for body in [b.clone(), b.clone().into_sheet(), w] {
        assert_eq!(check_body(&body), Ok(()));
    }
}

#[test]
fn each_checker_refuses_the_other_kinds() {
    let b = make_box(&Frame::WORLD, 1.0, 2.0, 3.0).unwrap();
    let sheet = b.clone().into_sheet();
    assert_eq!(
        check_solid(&sheet),
        Err(vec![Defect::Kind {
            expected: BodyKind::Solid,
            found: BodyKind::Sheet
        }])
    );
    assert_eq!(
        check_sheet(&b),
        Err(vec![Defect::Kind {
            expected: BodyKind::Sheet,
            found: BodyKind::Solid
        }])
    );
    assert_eq!(
        check_wire(&sheet),
        Err(vec![Defect::Kind {
            expected: BodyKind::Wire,
            found: BodyKind::Sheet
        }])
    );
    assert_eq!(
        check_point(&b),
        Err(vec![Defect::Kind {
            expected: BodyKind::Point,
            found: BodyKind::Solid
        }])
    );
}

#[test]
fn a_trimmed_planar_face_is_a_sheet_with_its_boundary_free() {
    // 40 × 30 with a hole of radius 5: area 1200 − 25π, boundary 140 + 10π.
    let mut c = rect(0.0, 0.0, 40.0, 30.0);
    c.push(Curve2::Circle {
        center: DVec2::new(20.0, 15.0),
        radius: 5.0,
    });
    let s = planar_sheet(&Plane::XY, &regions(&find_loops(&c, 1e-6))).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    assert_eq!((s.faces.len(), s.shells.len()), (1, 1));
    assert_eq!(s.free_edges().len(), 5);
    assert!(s.faces[0].normal(DVec2::ZERO).abs_diff_eq(DVec3::Z, 1e-12));
    let p = sheet_properties(&s).unwrap();
    assert!(p.exact);
    assert!(close(p.area, 1200.0 - 25.0 * PI, 1e-12), "{}", p.area);
    assert!(close(p.boundary_length, 140.0 + 10.0 * PI, 1e-12));
    assert!(
        p.centroid.abs_diff_eq(v(20.0, 15.0, 0.0), 1e-9),
        "{}",
        p.centroid
    );
    assert_eq!(solid_properties(&s), None);
}

#[test]
fn a_cylinder_patch_and_an_open_tube() {
    let cyl = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 2.0,
    });
    // Half the side of a cylinder: area π·r·h = 10π, four free edges.
    let half = surface_patch(&cyl, [0.0, PI], [0.0, 5.0]).unwrap();
    assert_eq!(half.free_edges().len(), 4);
    assert!(close(area(&half), 10.0 * PI, 1e-12));
    // The whole turn: a seam, two free circles, area 2π·r·h = 20π.
    let tube = surface_patch(&cyl, [0.0, TAU], [0.0, 5.0]).unwrap();
    assert_eq!(tube.edges.len(), 3);
    let free = tube.free_edges();
    assert_eq!(free.len(), 2);
    assert!(free.iter().all(|&e| !tube.edges[e].seam));
    let p = sheet_properties(&tube).unwrap();
    assert!(close(p.area, 20.0 * PI, 1e-12));
    assert!(close(p.boundary_length, 8.0 * PI, 1e-12));
    // A patch reaching a sphere's pole is refused, and so is a range over
    // a period.
    let sphere = make_sphere(&Frame::WORLD, 1.0).unwrap().faces[0]
        .surface
        .clone();
    assert!(matches!(
        surface_patch(&sphere, [0.0, 1.0], [0.0, PI / 2.0]),
        Err(BodyError::Unsupported { .. })
    ));
    assert!(matches!(
        surface_patch(&cyl, [0.0, 7.0], [0.0, 1.0]),
        Err(BodyError::BadValue(_))
    ));
}

#[test]
fn nurbs_patches_are_sheets() {
    // A flat bilinear patch over 3 × 4: area 12.
    let k = vec![0.0, 0.0, 1.0, 1.0];
    let pts = vec![
        v(0.0, 0.0, 1.0),
        v(0.0, 4.0, 1.0),
        v(3.0, 0.0, 1.0),
        v(3.0, 4.0, 1.0),
    ];
    let flat = BsplineSurface::new([1, 1], [k.clone(), k], [2, 2], pts, None).unwrap();
    let s = surface_patch(&Surface::Bspline(Arc::new(flat)), [0.0, 1.0], [0.0, 1.0]).unwrap();
    assert!(close(area(&s), 12.0, 1e-9), "{}", area(&s));
    // A periodic tube wraps around with a seam; its area is the side face of
    // the closed tube solid.
    let t = tube();
    let dom = t.domain();
    let side = surface_patch(&Surface::Bspline(Arc::new(t)), dom[0], dom[1]).unwrap();
    assert_eq!(side.free_edges().len(), 2);
    let solid = tube_solid();
    let expect = face_properties(&solid, 0).unwrap().area;
    assert!(
        close(area(&side), expect, 1e-9),
        "{} vs {expect}",
        area(&side)
    );
}

#[test]
fn a_sheet_of_several_faces_shares_its_inner_edges() {
    let s = strip();
    assert_eq!(check_sheet(&s), Ok(()));
    assert_eq!(s.shells.len(), 1);
    // 10 edges: 8 on the boundary, 2 inside.
    assert_eq!((s.edges.len(), s.free_edges().len()), (10, 8));
    assert!(close(area(&s), 3.0, 1e-12));
    // An open box: the box without its top, one shell, four free edges.
    let b = make_box(&Frame::WORLD, 2.0, 3.0, 4.0).unwrap();
    let top = (0..6)
        .find(|&f| b.faces[f].normal(DVec2::ZERO).abs_diff_eq(DVec3::Z, 1e-12))
        .unwrap();
    let keep: Vec<FaceId> = (0..6).filter(|&f| f != top).collect();
    let open = extract_faces(&b, &keep).unwrap();
    assert_eq!(open.faces, keep);
    assert_eq!(open.sheet.free_edges().len(), 4);
    assert!(close(
        area(&open.sheet),
        2.0 * (6.0 + 8.0 + 12.0) - 6.0,
        1e-12
    ));
    // Two opposite faces: two shells, every edge free.
    let two = extract_faces(&b, &[keep[0], top]).unwrap().sheet;
    assert_eq!(two.shells.len(), 2);
    assert_eq!(two.free_edges().len(), 8);
    assert_eq!(
        extract_faces(&b, &[0, 0]),
        Err(BodyError::BadValue("a face is listed twice"))
    );
    assert_eq!(extract_faces(&b, &[9]), Err(BodyError::UnknownFace(9)));
}

#[test]
fn closed_sheets_pass_without_a_volume_rule() {
    let b = make_box(&Frame::WORLD, 2.0, 3.0, 4.0).unwrap().into_sheet();
    assert_eq!(check_sheet(&b), Ok(()));
    assert!(b.free_edges().is_empty());
    assert!(close(area(&b), 52.0, 1e-12));
    let sphere = make_sphere(&Frame::WORLD, 3.0).unwrap().into_sheet();
    assert_eq!(check_sheet(&sphere), Ok(()));
    assert!(close(area(&sphere), 36.0 * PI, 1e-9), "{}", area(&sphere));
    assert_eq!(solid_properties(&sphere), None);
    // Turned inside out it is still a sheet (a solid would fail).
    let mut inside_out = b.clone();
    inside_out.invert_faces();
    assert_eq!(check_sheet(&inside_out), Ok(()));
    let mut c = make_cylinder(&Frame::WORLD, 2.0, 5.0).unwrap();
    c.invert_faces();
    assert!(check_solid(&c).is_err());
    assert_eq!(check_sheet(&c.into_sheet()), Ok(()));
}

#[test]
fn an_edge_used_three_times_is_reported() {
    // Three fins on the x axis: z = 0 towards +y, y = 0 towards +z, and
    // towards −y.
    let pts = [
        v(0.0, 0.0, 0.0),
        v(1.0, 0.0, 0.0),
        v(1.0, 1.0, 0.0),
        v(0.0, 1.0, 0.0),
        v(1.0, 0.0, 1.0),
        v(0.0, 0.0, 1.0),
        v(1.0, -1.0, 0.0),
        v(0.0, -1.0, 0.0),
    ];
    let s = poly_sheet(&pts, &[&[0, 1, 2, 3], &[1, 0, 5, 4], &[0, 1, 6, 7]]);
    let d = errors(&s);
    assert!(
        d.iter()
            .any(|x| matches!(x, Defect::EdgeUse { edge: 0, forward, reversed } if forward + reversed == 3)),
        "{d:?}"
    );
    let mut t = s.clone();
    assert_eq!(
        orient_sheet(&mut t),
        Err(BodyError::NonManifoldEdge { edge: 0 })
    );
    assert_eq!(t, s);
}

#[test]
fn a_vertex_where_two_fans_meet_is_reported() {
    // Two triangles touching only at the origin (a bow tie).
    let pts = [
        DVec3::ZERO,
        v(1.0, 0.0, 0.0),
        v(1.0, 1.0, 0.0),
        v(-1.0, 0.0, 0.0),
        v(-1.0, -1.0, 0.0),
    ];
    let s = poly_sheet(&pts, &[&[0, 1, 2], &[0, 3, 4]]);
    let d = errors(&s);
    assert!(
        d.contains(&Defect::NonManifoldVertex { vertex: 0 }),
        "{d:?}"
    );
    // One open fan at a corner of the strip, and a closed fan inside a
    // pyramid's skin, are fine.
    let pyramid = [
        v(0.0, 0.0, 0.0),
        v(1.0, 0.0, 0.0),
        v(1.0, 1.0, 0.0),
        v(0.0, 1.0, 0.0),
        v(0.5, 0.5, 1.0),
    ];
    let roof = poly_sheet(&pyramid, &[&[0, 1, 4], &[1, 2, 4], &[2, 3, 4], &[3, 0, 4]]);
    assert_eq!(check_sheet(&roof), Ok(()));
    assert_eq!(roof.free_edges().len(), 4);
}

#[test]
fn inconsistent_orientation_is_reported_and_oriented() {
    // The middle square listed clockwise: its shared edges run the same way
    // as in its neighbours.
    let pts: Vec<DVec3> = (0..4)
        .flat_map(|i| [v(i as f64, 0.0, 0.0), v(i as f64, 1.0, 0.0)])
        .collect();
    let mut s = poly_sheet(&pts, &[&[0, 2, 3, 1], &[2, 3, 5, 4], &[4, 6, 7, 5]]);
    let d = errors(&s);
    let same_sense = |x: &Defect| {
        matches!(
            x,
            Defect::EdgeUse {
                forward: 2,
                reversed: 0,
                ..
            } | Defect::EdgeUse {
                forward: 0,
                reversed: 2,
                ..
            }
        )
    };
    assert_eq!(d.iter().filter(|x| same_sense(x)).count(), 2, "{d:?}");
    assert_eq!(orient_sheet(&mut s), Ok(vec![1]));
    assert_eq!(check_sheet(&s), Ok(()));
    assert!(s.faces[1].normal(DVec2::ZERO).abs_diff_eq(DVec3::Z, 1e-12));
    assert!(close(area(&s), 3.0, 1e-12));
    // A valid sheet needs nothing.
    assert_eq!(orient_sheet(&mut s), Ok(vec![]));
}

#[test]
fn a_moebius_band_cannot_be_oriented() {
    // The five-vertex triangulation of the Möbius band.
    let pts: Vec<DVec3> = (0..5)
        .map(|k| {
            let a = k as f64 * TAU / 5.0;
            v(a.cos(), a.sin(), if k % 2 == 0 { 0.3 } else { -0.3 })
        })
        .collect();
    let mut s = poly_sheet(
        &pts,
        &[&[0, 1, 2], &[1, 2, 3], &[2, 3, 4], &[3, 4, 0], &[4, 0, 1]],
    );
    assert!(check_sheet(&s).is_err());
    let before = s.clone();
    assert!(matches!(
        orient_sheet(&mut s),
        Err(BodyError::NonOrientable { .. })
    ));
    assert_eq!(s, before);
}

#[test]
fn inverting_a_sheet_turns_its_normals() {
    let cyl = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 2.0,
    });
    for s in [
        strip(),
        surface_patch(&cyl, [0.0, TAU], [0.0, 5.0]).unwrap(),
    ] {
        let mut t = s.clone();
        t.invert_faces();
        assert_eq!(check_sheet(&t), Ok(()));
        let uv = DVec2::new(0.3, 0.4);
        for (a, b) in s.faces.iter().zip(&t.faces) {
            assert!(a.normal(uv).abs_diff_eq(-b.normal(uv), 1e-12));
            // The first co-edge stays first.
            assert_eq!(a.loops[0][0].edge, b.loops[0][0].edge);
        }
        assert!(close(area(&t), area(&s), 1e-12));
        assert_eq!(t.free_edges(), s.free_edges());
        t.invert_faces();
        assert_eq!(t, s);
    }
}

#[test]
fn a_free_edge_marked_as_a_seam_is_reported() {
    let mut s = strip();
    let e = s.free_edges()[0];
    s.edges[e].seam = true;
    assert_eq!(errors(&s), vec![Defect::SeamFlag { edge: e }]);
}

#[test]
fn sheets_tessellate_and_transform() {
    let cyl = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 2.0,
    });
    let half = surface_patch(&cyl, [0.0, PI], [0.0, 5.0]).unwrap();
    let mesh = tessellate(&half);
    // The chords of 32 segments over a half turn.
    let chord = 2.0 * 2.0 * (PI / 64.0).sin() * 32.0 * 5.0;
    assert!(
        close(mesh.area(), chord, 1e-9),
        "{} vs {chord}",
        mesh.area()
    );
    // Every free edge is drawn.
    let drawn: std::collections::BTreeSet<u32> = mesh.edge_of.iter().copied().collect();
    assert_eq!(drawn.len(), 4);
    let mirror = Transform::mirror(&Plane::YZ);
    let moved = Transform::rotation(v(1.0, 2.0, 3.0), v(1.0, 1.0, 0.0), 0.7)
        .unwrap()
        .then(&Transform::translation(v(5.0, -2.0, 1.0)));
    for t in [mirror, moved] {
        for s in [
            half.clone(),
            strip(),
            make_box(&Frame::WORLD, 1.0, 2.0, 3.0).unwrap().into_sheet(),
        ] {
            let m = s.transformed(&t);
            assert_eq!(check_sheet(&m), Ok(()));
            assert!(close(area(&m), area(&s), 1e-9));
            assert_eq!(m.free_edges(), s.free_edges());
        }
    }
}

#[test]
fn wires_join_curves_where_their_ends_meet() {
    // An L of two lines with an arc closing it to a quarter disc outline, and
    // a separate full circle.
    let arc = Circle {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        radius: 2.0,
    };
    let full = Circle {
        center: v(10.0, 0.0, 0.0),
        ..arc
    };
    let w = wire(&[
        (
            Curve::Line(Line::through(DVec3::ZERO, v(2.0, 0.0, 0.0))),
            [0.0, 2.0],
        ),
        (Curve::Circle(arc), [0.0, PI / 2.0]),
        (
            Curve::Line(Line::through(v(0.0, 2.0, 0.0), DVec3::ZERO)),
            [0.0, 2.0],
        ),
        (Curve::Circle(full), [0.0, TAU]),
    ])
    .unwrap();
    assert_eq!(check_wire(&w), Ok(()));
    assert_eq!((w.vertices.len(), w.edges.len()), (4, 4));
    assert!(w.edges[3].is_closed());
    assert!(w.free_edges().is_empty());
    assert_eq!(sheet_properties(&w), None);
    assert_eq!(solid_properties(&w), None);
    let m = w.transformed(&Transform::mirror(&Plane::XY));
    assert_eq!(check_wire(&m), Ok(()));
    // Three lines from one point: a wire may branch.
    let star = wire(&[
        (
            Curve::Line(Line::through(DVec3::ZERO, DVec3::X)),
            [0.0, 1.0],
        ),
        (
            Curve::Line(Line::through(DVec3::ZERO, DVec3::Y)),
            [0.0, 1.0],
        ),
        (
            Curve::Line(Line::through(DVec3::ZERO, DVec3::Z)),
            [0.0, 1.0],
        ),
    ])
    .unwrap();
    assert_eq!(star.vertices.len(), 4);
    // Defects.
    let mut bad = w.clone();
    bad.vertices[1] += v(0.0, 0.0, 0.01);
    assert!(check_wire(&bad)
        .unwrap_err()
        .iter()
        .all(|d| matches!(d, Defect::VertexOffCurve { vertex: 1, .. })));
    let mut bad = w.clone();
    bad.edges[0].seam = true;
    assert_eq!(check_wire(&bad), Err(vec![Defect::SeamFlag { edge: 0 }]));
    let mut bad = w.clone();
    bad.add_vertex(v(50.0, 0.0, 0.0));
    assert_eq!(
        check_wire(&bad),
        Err(vec![Defect::UnusedVertex { vertex: 4 }])
    );
    let mut bad = w;
    bad.edges[0].t1 = bad.edges[0].t0;
    assert_eq!(check_wire(&bad), Err(vec![Defect::BadRange { edge: 0 }]));
    assert_eq!(wire(&[]), Err(BodyError::Empty));
}

#[test]
fn point_bodies_hold_finite_vertices() {
    let p = point_body(&[v(1.0, 2.0, 3.0), v(4.0, 5.0, 6.0)]).unwrap();
    assert_eq!(check_point(&p), Ok(()));
    assert_eq!(check_body(&p), Ok(()));
    let m = p.transformed(&Transform::translation(DVec3::X));
    assert_eq!(m.vertices[0], v(2.0, 2.0, 3.0));
    assert_eq!(sheet_properties(&p), None);
    assert!(matches!(
        point_body(&[v(f64::NAN, 0.0, 0.0)]),
        Err(BodyError::InvalidResult(d)) if d == vec![Defect::NotFinite(Entity::Vertex(0))]
    ));
    assert_eq!(point_body(&[]), Err(BodyError::Empty));
}

/// Divide surface (artisan-core.md §13) cuts cones, spheres and tori into
/// cells too: each patch is a valid sheet whose area is the analytic one.
#[test]
fn cone_sphere_and_torus_patches_have_their_analytic_areas() {
    use crate::surface::{Cone, Sphere, Torus};
    // Sphere of radius 3, u in [0, 1], v in [-0.5, 0.7]:
    // area R²·Δu·(sin v1 − sin v0).
    let sphere = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: 3.0,
    });
    let s = surface_patch(&sphere, [0.0, 1.0], [-0.5, 0.7]).unwrap();
    assert_eq!(s.free_edges().len(), 4);
    let want = 9.0 * (0.7f64.sin() - (-0.5f64).sin());
    assert!(close(area(&s), want, 1e-6), "{} vs {want}", area(&s));
    // A whole turn of a band of the sphere: a seam and two circles.
    let band = surface_patch(&sphere, [0.0, TAU], [0.0, 0.5]).unwrap();
    assert_eq!(band.free_edges().len(), 2);
    let want = 9.0 * TAU * 0.5f64.sin();
    assert!(close(area(&band), want, 1e-6), "{} vs {want}", area(&band));

    // Torus R = 5, r = 1, u in [0, π/2], v in [0, π]:
    // area = r·Δu·(R·Δv + r·(sin v1 − sin v0)).
    let torus = Surface::Torus(Torus {
        frame: Frame::WORLD,
        major: 5.0,
        minor: 1.0,
    });
    let s = surface_patch(&torus, [0.0, PI / 2.0], [0.0, PI]).unwrap();
    let want = (PI / 2.0) * (5.0 * PI);
    assert!(close(area(&s), want, 1e-6), "{} vs {want}", area(&s));

    // Cone of radius 2 at v = 0 and half angle 30°, u in [0, π], v in
    // [0, 3]: area = Δu·∫(r + v·tan α)·dv / cos α.
    let a = PI / 6.0;
    let cone = Surface::Cone(Cone {
        frame: Frame::WORLD,
        radius: 2.0,
        half_angle: a,
    });
    let s = surface_patch(&cone, [0.0, PI], [0.0, 3.0]).unwrap();
    let want = PI * (2.0 * 3.0 + a.tan() * 4.5) / a.cos();
    assert!(close(area(&s), want, 1e-6), "{} vs {want}", area(&s));
    // Its corners are on the cone.
    for p in &s.vertices {
        assert!(cone.distance(*p) < 1e-9);
    }
    // Down to the apex is refused.
    assert!(matches!(
        surface_patch(&cone, [0.0, PI], [cone_apex(a, 2.0), 1.0]),
        Err(BodyError::Unsupported { .. })
    ));
}

fn cone_apex(half_angle: f64, radius: f64) -> f64 {
    -radius / half_angle.tan()
}

/// A padded spline's side (an extrusion) and a straight one: patches of
/// them are exact sheets (Artisan's Divide surface cells, AR3).
#[test]
fn an_extrusion_patch_is_a_sheet_bounded_by_rulings_and_moved_profiles() {
    use crate::bspline::BsplineCurve2;
    use crate::spline::PlanarSpline;
    // A straight line from (0, 0) to (6, 0) as a cubic: the side is the
    // plane y = 0, 6 long; a patch over half its length and 3 of height
    // has the area 9.
    let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let line = BsplineCurve2::new(
        3,
        k.clone(),
        vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(2.0, 0.0),
            DVec2::new(4.0, 0.0),
            DVec2::new(6.0, 0.0),
        ],
        None,
    )
    .unwrap();
    let flat = Surface::Extrusion(PlanarSpline::new(Frame::WORLD, line));
    let s = surface_patch(&flat, [0.25, 0.75], [1.0, 4.0]).unwrap();
    assert!(close(area(&s), 9.0, 1e-9), "{}", area(&s));
    // A curved profile: the patch's area is its profile stretch times the
    // height, and its corners lie on the surface.
    let arc = BsplineCurve2::new(
        3,
        k,
        vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(2.0, 3.0),
            DVec2::new(4.0, -3.0),
            DVec2::new(6.0, 0.0),
        ],
        None,
    )
    .unwrap();
    let wave = PlanarSpline::new(Frame::WORLD, arc);
    let surface = Surface::Extrusion(wave.clone());
    let s = surface_patch(&surface, [0.2, 0.6], [0.0, 2.0]).unwrap();
    let n = 400;
    let length: f64 = (0..n)
        .map(|i| {
            let (a, b) = (
                0.2 + 0.4 * i as f64 / n as f64,
                0.2 + 0.4 * (i + 1) as f64 / n as f64,
            );
            wave.eval(a).distance(wave.eval(b))
        })
        .sum();
    assert!(
        close(area(&s), 2.0 * length, 1e-4),
        "{} vs {}",
        area(&s),
        2.0 * length
    );
    for &p in &s.vertices {
        let uv = surface.project(p);
        assert!(surface.eval(uv).distance(p) < 1e-9);
    }
}
