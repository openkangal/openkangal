// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the body checks.

use super::*;
use crate::brep::{CoEdge, Face, Lump, Shell};
use crate::curve::{Circle, Curve};
use crate::geom::{Frame, Plane};
use crate::primitive::{make_box, make_cylinder};
use crate::prism::prism;
use crate::profile::tests::rect;
use crate::profile::{find_loops, regions, Curve2};
use crate::surface::Surface;
use std::f64::consts::TAU;

fn unit_box() -> Solid {
    make_box(&Frame::WORLD, 2.0, 3.0, 4.0).unwrap()
}

fn errors(s: &Solid) -> Vec<Defect> {
    check_solid(s).expect_err("the solid is broken")
}

/// Turns a face inside out: the other side is its outside.
pub fn invert_face(face: &mut Face) {
    face.reversed = !face.reversed;
    for l in &mut face.loops {
        l.reverse();
        for ce in l.iter_mut() {
            ce.reversed = !ce.reversed;
        }
    }
}

/// Appends `b` to `a` as further lumps; returns the face offset.
pub fn append(a: &mut Solid, b: &Solid) -> usize {
    let (v0, e0, f0, s0) = (
        a.vertices.len(),
        a.edges.len(),
        a.faces.len(),
        a.shells.len(),
    );
    a.vertices.extend(&b.vertices);
    a.edges.extend(b.edges.iter().map(|e| {
        let mut e = e.clone();
        e.start += v0;
        e.end += v0;
        e
    }));
    a.faces.extend(b.faces.iter().map(|f| {
        let mut f = f.clone();
        for ce in f.loops.iter_mut().flatten() {
            ce.edge += e0;
        }
        f
    }));
    a.shells.extend(b.shells.iter().map(|s| Shell {
        faces: s.faces.iter().map(|f| f + f0).collect(),
    }));
    a.lumps.extend(b.lumps.iter().map(|l| Lump {
        shells: l.shells.iter().map(|s| s + s0).collect(),
    }));
    f0
}

#[test]
fn valid_solids_pass() {
    assert_eq!(check_solid(&unit_box()), Ok(()));
    // A box with a void: the void's faces point into the void.
    let mut s = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let mut inner = make_box(
        &Frame {
            origin: DVec3::splat(3.0),
            ..Frame::WORLD
        },
        2.0,
        2.0,
        2.0,
    )
    .unwrap();
    inner.faces.iter_mut().for_each(invert_face);
    append(&mut s, &inner);
    let void_shell = s.lumps.pop().unwrap().shells[0];
    s.lumps[0].shells.push(void_shell);
    assert_eq!(check_solid(&s), Ok(()));
}

#[test]
fn an_empty_solid_is_reported() {
    assert_eq!(errors(&Solid::default()), vec![Defect::Empty]);
}

#[test]
fn a_missing_face_leaves_edges_used_once() {
    let mut s = unit_box();
    s.faces.pop();
    s.shells[0].faces.pop();
    let d = errors(&s);
    let open: Vec<_> = d
        .iter()
        .filter(|x| {
            matches!(
                x,
                Defect::EdgeUse {
                    forward: 1,
                    reversed: 0,
                    ..
                } | Defect::EdgeUse {
                    forward: 0,
                    reversed: 1,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(open.len(), 4, "{d:?}");
}

#[test]
fn an_edge_used_once_is_reported() {
    let mut s = unit_box();
    // Face 0 uses a copy of its first edge instead of the edge itself.
    let e = s.faces[0].loops[0][0].edge;
    let copy = s.edges[e].clone();
    s.edges.push(copy);
    s.faces[0].loops[0][0].edge = s.edges.len() - 1;
    let d = errors(&s);
    assert!(d
        .iter()
        .any(|x| matches!(x, Defect::EdgeUse { edge, .. } if *edge == e)));
    assert!(d
        .iter()
        .any(|x| matches!(x, Defect::EdgeUse { edge, .. } if *edge == s.edges.len() - 1)));
}

#[test]
fn a_flipped_face_has_the_wrong_loop_orientation() {
    let mut s = unit_box();
    s.faces[3].reversed = !s.faces[3].reversed;
    assert_eq!(errors(&s), vec![Defect::LoopOrientation { face: 3, lp: 0 }]);
}

#[test]
fn an_inside_out_solid_has_a_negative_volume() {
    let mut s = make_cylinder(&Frame::WORLD, 2.0, 5.0).unwrap();
    s.faces.iter_mut().for_each(invert_face);
    let d = errors(&s);
    assert!(
        matches!(d[..], [Defect::ShellOrientation { shell: 0, volume }] if volume < 0.0),
        "{d:?}"
    );
}

#[test]
fn a_vertex_off_its_curve_is_reported() {
    let mut s = unit_box();
    s.vertices[5] += DVec3::new(0.0, 0.0, 0.01);
    let d = errors(&s);
    assert!(!d.is_empty());
    assert!(
        d.iter()
            .all(|x| matches!(x, Defect::VertexOffCurve { vertex: 5, .. })),
        "{d:?}"
    );
}

#[test]
fn an_edge_off_its_surface_is_reported() {
    let mut s = make_cylinder(&Frame::WORLD, 2.0, 5.0).unwrap();
    let f = s
        .faces
        .iter()
        .position(|f| matches!(f.surface, Surface::Cylinder(_)))
        .unwrap();
    if let Surface::Cylinder(c) = &mut s.faces[f].surface {
        c.radius += 0.01;
    }
    let d = errors(&s);
    assert!(d
        .iter()
        .any(|x| matches!(x, Defect::EdgeOffSurface { face, .. } if *face == f)));
}

/// A circle hole oriented like an outer circle: every edge is still used once
/// in each direction, so `is_closed` does not see it.
#[test]
fn circle_holes_oriented_like_outer_circles_are_reported() {
    let mut c = rect(0.0, 0.0, 40.0, 40.0);
    c.push(Curve2::Circle {
        center: DVec2::new(20.0, 20.0),
        radius: 5.0,
    });
    let (mut s, _) = prism(&Plane::XY, &regions(&find_loops(&c, 1e-6)), 0.0, 10.0);
    let hole = s
        .faces
        .iter()
        .position(|f| matches!(f.surface, Surface::Cylinder(_)))
        .unwrap();
    let [seam, ct, _, cb] = s.faces[hole].loops[0][..] else {
        unreachable!()
    };
    let (cb, ct, seam) = (cb.edge, ct.edge, seam.edge);
    // The old loops: as for an outer circle.
    s.faces[0].loops[1] = vec![CoEdge::rev(cb)];
    s.faces[1].loops[1] = vec![CoEdge::fwd(ct)];
    s.faces[hole].loops[0] = vec![
        CoEdge::fwd(cb),
        CoEdge::fwd(seam),
        CoEdge::rev(ct),
        CoEdge::rev(seam),
    ];
    assert!(s.is_closed());
    let d = errors(&s);
    for face in [0, 1, hole] {
        assert!(
            d.iter()
                .any(|x| matches!(x, Defect::LoopOrientation { face: f, .. } if *f == face)),
            "{d:?}"
        );
    }
}

#[test]
fn a_wrong_seam_flag_is_reported() {
    let mut s = make_cylinder(&Frame::WORLD, 2.0, 5.0).unwrap();
    let seam = s.edges.iter().position(|e| e.seam).unwrap();
    s.edges[seam].seam = false;
    assert_eq!(errors(&s), vec![Defect::SeamFlag { edge: seam }]);
}

#[test]
fn a_periodic_face_without_a_seam_does_not_close_in_its_parameters() {
    // A cylinder whose side is bounded by two circles and no seam edge:
    // topologically fine (V − E + F − (L − F) = 2), but its loops wind
    // around the axis and are not closed in the parameter plane.
    let mut s = Solid::default();
    let vb = s.add_vertex(DVec3::new(2.0, 0.0, 0.0));
    let vt = s.add_vertex(DVec3::new(2.0, 0.0, 5.0));
    let circle = |z: f64| {
        Curve::Circle(Circle {
            center: DVec3::Z * z,
            x: DVec3::X,
            y: DVec3::Y,
            radius: 2.0,
        })
    };
    let cb = s.add_edge(circle(0.0), [0.0, TAU], vb, vb, false);
    let ct = s.add_edge(circle(5.0), [0.0, TAU], vt, vt, false);
    let faces = vec![
        s.add_face(
            Surface::Plane(Plane {
                origin: DVec3::ZERO,
                x: DVec3::Y,
                y: DVec3::X,
            }),
            false,
            vec![vec![CoEdge::rev(cb)]],
        ),
        s.add_face(
            Surface::Plane(Plane {
                origin: DVec3::Z * 5.0,
                x: DVec3::X,
                y: DVec3::Y,
            }),
            false,
            vec![vec![CoEdge::fwd(ct)]],
        ),
        s.add_face(
            Surface::Cylinder(crate::surface::Cylinder {
                frame: Frame::WORLD,
                radius: 2.0,
            }),
            false,
            vec![vec![CoEdge::fwd(cb)], vec![CoEdge::rev(ct)]],
        ),
    ];
    s.add_lump(faces);
    assert_eq!(s.shell_euler(0), 2);
    let d = errors(&s);
    assert!(d.contains(&Defect::LoopParameters {
        face: 2,
        lp: 0,
        error: UvError::NotClosed
    }));
}

#[test]
fn solids_touching_at_a_vertex_are_not_manifold() {
    let mut s = unit_box();
    let other = make_box(
        &Frame {
            origin: DVec3::new(2.0, 3.0, 4.0),
            ..Frame::WORLD
        },
        1.0,
        1.0,
        1.0,
    )
    .unwrap();
    let v0 = s.vertices.len();
    append(&mut s, &other);
    // Merge the touching corner (2, 3, 4) into one vertex.
    let shared = (0..v0)
        .find(|&v| s.vertices[v] == DVec3::new(2.0, 3.0, 4.0))
        .unwrap();
    let theirs = (v0..s.vertices.len())
        .find(|&v| s.vertices[v] == DVec3::new(2.0, 3.0, 4.0))
        .unwrap();
    for e in &mut s.edges {
        for v in [&mut e.start, &mut e.end] {
            if *v == theirs {
                *v = shared;
            }
        }
    }
    let d = errors(&s);
    assert!(
        d.contains(&Defect::NonManifoldVertex { vertex: shared }),
        "{d:?}"
    );
    assert!(
        d.contains(&Defect::UnusedVertex { vertex: theirs }),
        "{d:?}"
    );
}

#[test]
fn a_shell_of_two_pieces_is_disconnected() {
    let mut s = unit_box();
    let f0 = append(
        &mut s,
        &make_box(
            &Frame {
                origin: DVec3::splat(10.0),
                ..Frame::WORLD
            },
            1.0,
            1.0,
            1.0,
        )
        .unwrap(),
    );
    s.lumps.pop();
    s.shells.pop();
    s.shells[0].faces.extend(f0..s.faces.len());
    // Two spheres in one shell also break Euler–Poincaré (χ = 4).
    assert_eq!(
        errors(&s),
        vec![
            Defect::ShellDisconnected { shell: 0 },
            Defect::Euler { shell: 0, chi: 4 }
        ]
    );
}

#[test]
fn voids_must_point_inwards_and_lie_inside() {
    let base = || make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let void = |origin: DVec3, invert: bool| {
        let mut v = make_box(
            &Frame {
                origin,
                ..Frame::WORLD
            },
            2.0,
            2.0,
            2.0,
        )
        .unwrap();
        if invert {
            v.faces.iter_mut().for_each(invert_face);
        }
        v
    };
    for (origin, invert, expect) in [
        (DVec3::splat(3.0), false, "orientation"),
        (DVec3::splat(30.0), true, "outside"),
    ] {
        let mut s = base();
        append(&mut s, &void(origin, invert));
        let sh = s.lumps.pop().unwrap().shells[0];
        s.lumps[0].shells.push(sh);
        let d = errors(&s);
        let ok = match expect {
            "orientation" => matches!(d[..], [Defect::ShellOrientation { shell: 1, .. }]),
            _ => d == vec![Defect::VoidOutside { shell: 1 }],
        };
        assert!(ok, "{expect}: {d:?}");
    }
}

#[test]
fn non_finite_and_bad_references_are_reported_first() {
    let mut s = unit_box();
    s.vertices[0].x = f64::NAN;
    assert!(errors(&s).contains(&Defect::NotFinite(Entity::Vertex(0))));
    let mut s = unit_box();
    s.faces[2].loops[0][1].edge = 99;
    assert!(matches!(
        errors(&s)[..],
        [Defect::BadReference {
            at: Entity::CoEdge {
                face: 2,
                lp: 0,
                index: 1
            },
            ..
        }]
    ));
    let mut s = unit_box();
    if let Curve::Line(l) = &mut s.edges[0].curve {
        l.dir *= 2.0;
    }
    assert!(matches!(
        errors(&s)[..],
        [Defect::BadGeometry {
            at: Entity::Edge(0),
            ..
        }]
    ));
}

#[test]
fn an_open_loop_is_reported() {
    let mut s = unit_box();
    s.faces[4].loops[0].swap(0, 1);
    let d = errors(&s);
    assert!(
        d.iter()
            .any(|x| matches!(x, Defect::OpenLoop { face: 4, .. })),
        "{d:?}"
    );
}

/// A surface that evaluates to NaN (here a plane whose origin is NaN, past the
/// reference stage that would catch it) is reported by every stage: `fold(0.0,
/// f64::max)` drops NaN distances and every `>` test on them is false.
#[test]
fn nan_distances_and_parameters_are_defects_not_passes() {
    let mut s = make_cylinder(&Frame::WORLD, 4.0, 10.0).unwrap();
    let top = (0..s.faces.len())
        .find(|&f| matches!(&s.faces[f].surface, Surface::Plane(p) if p.origin.z > 5.0))
        .expect("the top face");
    if let Surface::Plane(p) = &mut s.faces[top].surface {
        p.origin.x = f64::NAN;
    }
    let rim: Vec<EdgeId> = s.faces[top].loops[0].iter().map(|ce| ce.edge).collect();
    let mut d = Vec::new();
    geometry(&s, &mut d);
    for e in &rim {
        assert!(d.contains(&Defect::NotFinite(Entity::Edge(*e))), "{d:?}");
    }
    assert!(
        !d.iter().any(|x| matches!(x, Defect::EdgeOffSurface { .. })),
        "a NaN distance is not a distance: {d:?}"
    );
    let mut d = Vec::new();
    parameters(&s, &mut d);
    assert!(
        d.iter().any(|x| matches!(
            x,
            Defect::NotFinite(Entity::Loop { face, lp: 0 })
                | Defect::LoopParameters { face, lp: 0, .. } if *face == top
        )),
        "{d:?}"
    );
    // The whole check fails too (at the reference stage, first).
    assert!(check_solid(&s).is_err());
}

/// The sweep finds exactly the crossings the plain pairwise test
/// finds: random short and long segments, and the loops of a box face
/// with a hole crossing its outline.
#[test]
fn the_crossing_sweep_agrees_with_the_pairwise_test() {
    let brute = |segs: &[(DVec2, DVec2)]| {
        (0..segs.len()).any(|i| {
            (i + 1..segs.len()).any(|j| cross_properly(segs[i].0, segs[i].1, segs[j].0, segs[j].1))
        })
    };
    let mut rng = crate::curve::tests::Lcg(7);
    let mut both = [0usize; 2];
    for round in 0..400 {
        let n = 2 + round % 12;
        let reach = if round % 3 == 0 { 10.0 } else { 1.5 };
        let segs: Vec<(DVec2, DVec2)> = (0..n)
            .map(|_| {
                let a = DVec2::new(rng.next() * 10.0, rng.next() * 10.0);
                let d = DVec2::new(rng.next() - 0.5, rng.next() - 0.5) * reach;
                (a, a + d)
            })
            .collect();
        let expect = brute(&segs);
        assert_eq!(any_crossing(&segs), expect, "round {round}: {segs:?}");
        both[expect as usize] += 1;
    }
    assert!(both[0] > 20 && both[1] > 20, "{both:?}");
    // A closed polygon (no crossing) and a figure eight (one crossing).
    let ring = |pts: &[(f64, f64)]| -> Vec<(DVec2, DVec2)> {
        (0..pts.len())
            .map(|k| {
                let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
                (DVec2::new(a.0, a.1), DVec2::new(b.0, b.1))
            })
            .collect()
    };
    assert!(!any_crossing(&ring(&[
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 3.0),
        (0.0, 3.0)
    ])));
    assert!(any_crossing(&ring(&[
        (0.0, 0.0),
        (4.0, 3.0),
        (4.0, 0.0),
        (0.0, 3.0)
    ])));
}

/// A hole pushed across its face's outline is still found: a box face
/// with a circular hole whose circle crosses the face's edge.
#[test]
fn a_hole_across_the_outline_is_reported() {
    let mut s = unit_box();
    // The bottom face z = 0 of the 2 × 3 box, a hole of radius 1 about
    // (1.7, 1.5): it crosses the edge x = 2 between its sample points.
    let bottom = (0..s.faces.len())
        .find(|&f| {
            let n = s.faces[f].normal(DVec2::ZERO);
            matches!(s.faces[f].surface, Surface::Plane(_)) && n.z < -0.5
        })
        .expect("the bottom face");
    let c = Circle {
        center: DVec3::new(1.7, 1.5, 0.0),
        x: DVec3::X,
        y: DVec3::Y,
        radius: 1.0,
    };
    let v = s.vertices.len();
    s.vertices.push(c.center + c.x * c.radius);
    s.edges.push(crate::brep::Edge {
        curve: Curve::Circle(c),
        t0: 0.0,
        t1: TAU,
        start: v,
        end: v,
        seam: false,
        gap: 0.0,
    });
    // A hole runs clockwise seen from outside (−z here): forward along
    // the circle about +z.
    s.faces[bottom].loops.push(vec![CoEdge {
        edge: s.edges.len() - 1,
        reversed: false,
    }]);
    // Gaps at the edges are no excuse for a crossing far from their ends.
    for gap in [0.0, 1e-2] {
        s.edges.iter_mut().for_each(|e| e.gap = gap);
        let mut d = Vec::new();
        parameters(&s, &mut d);
        assert!(d.contains(&Defect::LoopsCross { face: bottom }), "{d:?}");
    }
}

/// Finite vertices can still give an infinite shell volume (the triple products
/// overflow), which is no valid outer shell.
#[test]
fn infinite_shell_volume_is_not_finite() {
    let s = make_box(&Frame::WORLD, 1e110, 1e110, 1e110).unwrap();
    let mut d = Vec::new();
    orientation(&s, &mut d);
    assert!(d.contains(&Defect::NotFinite(Entity::Shell(0))), "{d:?}");
}

/// An edge off its faces passes within the gap it says it has, and only it.
#[test]
fn an_edge_is_measured_by_its_own_gap() {
    let off = 3e-4;
    let mut s = crate::primitive::make_cylinder(
        &crate::geom::Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap(),
        5.0,
        12.0,
    )
    .unwrap();
    let rim = (s.edges.iter())
        .position(|e| matches!(e.curve, Curve::Circle(_)))
        .unwrap();
    let Curve::Circle(c) = &mut s.edges[rim].curve else {
        unreachable!()
    };
    c.radius += off;
    let found = check_solid(&s).unwrap_err();
    let of_rim = |d: &Defect| match d {
        Defect::EdgeOffSurface { edge, .. } | Defect::VertexOffCurve { edge, .. } => *edge == rim,
        _ => false,
    };
    assert!(found.iter().all(of_rim), "{found:?}");
    s.edges[rim].gap = 0.9 * off;
    assert!(check_solid(&s).is_err());
    s.edges[rim].gap = 1.1 * off;
    assert_eq!(check_solid(&s), Ok(()));
    // A copy twice as large has twice the gap.
    let double = crate::transform::scale::Scaling::uniform(DVec3::ZERO, 2.0).unwrap();
    let large = s.scaled(&double).unwrap();
    assert!((large.edges[rim].gap - 2.2 * off).abs() < 1e-15);
    assert_eq!(check_solid(&large), Ok(()));
}
