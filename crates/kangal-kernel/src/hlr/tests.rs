// SPDX-License-Identifier: AGPL-3.0-or-later
//! Views of blocks with holes, a cylinder, a sphere, a torus and a filleted
//! block, and sections through them.

use super::*;
use crate::boolean::{subtract, BooleanResult};
use crate::draw2d::signed_area;
use crate::fillet::fillet;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cylinder, make_sphere, make_torus};
use crate::transform::Transform;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// Looking along +Y (the eye at −Y): x to the right, z up.
fn front() -> ViewFrame {
    ViewFrame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    }
}

/// Looking down −Z.
fn top() -> ViewFrame {
    ViewFrame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    }
}

/// Looking along (−1, 1, −1) (the eye up at +X, −Y, +Z).
fn iso() -> ViewFrame {
    let x = DVec3::new(1.0, 1.0, 0.0).normalize();
    let z = DVec3::new(1.0, -1.0, 1.0).normalize();
    ViewFrame {
        origin: DVec3::ZERO,
        x,
        y: z.cross(x),
    }
}

const ALL: HlrOptions = HlrOptions {
    hidden: true,
    smooth: true,
};

fn minus(a: &Solid, b: &Solid) -> Solid {
    match subtract(a, b).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing left"),
    }
}

/// 20 × 10 × 5 with a Ø4 hole through it along Z at (10, 5).
fn block_with_hole() -> Solid {
    let b = make_box(&Frame::WORLD, 20.0, 10.0, 5.0).unwrap();
    // The cylinder's seam away from the silhouettes of the front view.
    let f = Frame::new(DVec3::new(10.0, 5.0, -1.0), DVec3::Z, DVec3::Y).unwrap();
    minus(&b, &make_cylinder(&f, 2.0, 7.0).unwrap())
}

fn length(p: &Prim) -> f64 {
    match p {
        Prim::Line { a, b } => a.distance(*b),
        Prim::Arc {
            radius, start, end, ..
        } => radius * (end - start).rem_euclid(TAU),
        Prim::Circle { radius, .. } => TAU * radius,
        Prim::Polyline { points, closed } => {
            let open: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
            if *closed {
                open + points[points.len() - 1].distance(points[0])
            } else {
                open
            }
        }
        _ => 0.0,
    }
}

fn total(edges: &[ProjectedEdge], visible: bool) -> f64 {
    edges
        .iter()
        .filter(|e| e.visible == visible)
        .map(|e| length(&e.prim))
        .sum()
}

fn points(p: &Prim) -> Vec<DVec2> {
    match p {
        Prim::Line { a, b } => vec![*a, *b],
        Prim::Polyline { points, .. } => points.clone(),
        Prim::Circle { center, radius } => (0..16)
            .map(|k| *center + DVec2::from_angle(TAU * k as f64 / 16.0) * *radius)
            .collect(),
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let span = (end - start).rem_euclid(TAU);
            (0..=8)
                .map(|k| *center + DVec2::from_angle(start + span * k as f64 / 8.0) * *radius)
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The length of the circles and arcs about `center` of `radius`.
fn round(edges: &[ProjectedEdge], visible: bool, center: DVec2, radius: f64) -> f64 {
    edges
        .iter()
        .filter(|e| e.visible == visible)
        .map(|e| match e.prim {
            Prim::Circle {
                center: c,
                radius: r,
            }
            | Prim::Arc {
                center: c,
                radius: r,
                ..
            } if c.distance(center) < 1e-6 && (r - radius).abs() < 1e-6 => length(&e.prim),
            _ => 0.0,
        })
        .sum()
}

#[test]
fn a_frame_with_bad_axes_is_refused() {
    let b = make_box(&Frame::WORLD, 1.0, 1.0, 1.0).unwrap();
    let bad = ViewFrame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::new(1.0, 1.0, 0.0),
    };
    assert_eq!(
        project(&[&b], &bad, &HlrOptions::default()),
        Err(HlrError::BadFrame)
    );
    assert_eq!(
        section(&[&b], &bad, &HlrOptions::default()),
        Err(HlrError::BadFrame)
    );
}

#[test]
fn a_box_from_the_front_shows_its_front_face() {
    let b = make_box(&Frame::WORLD, 20.0, 10.0, 5.0).unwrap();
    let shown = project(&[&b], &front(), &HlrOptions::default()).unwrap();
    assert!(
        shown.iter().all(|e| e.visible),
        "hidden lines are off by default"
    );
    assert!(shown.iter().all(|e| matches!(e.prim, Prim::Line { .. })));
    assert!(shown
        .iter()
        .all(|e| e.kind == EdgeKind::Sharp && e.source.is_some_and(|s| s.0 == 0)));
    assert!((total(&shown, true) - 50.0).abs() < 1e-6, "{shown:#?}");
    // The back face's edges lie behind the front face's: drawn once, as
    // the visible ones.
    let all = project(&[&b], &front(), &ALL).unwrap();
    assert!((total(&all, true) - 50.0).abs() < 1e-6);
    assert!(total(&all, false) < 1e-6, "{all:#?}");
}

#[test]
fn a_box_seen_corner_on_hides_three_edges() {
    let b = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let all = project(&[&b], &iso(), &ALL).unwrap();
    // Nine edges seen, the three at the far corner (0, 10, 0) hidden; each
    // is foreshortened to 10 · √(2/3) in an isometric view.
    let edge = 10.0 * (2.0f64 / 3.0).sqrt();
    assert_eq!(all.len(), 12, "{all:#?}");
    assert!((total(&all, true) - 9.0 * edge).abs() < 1e-6, "{all:#?}");
    assert!((total(&all, false) - 3.0 * edge).abs() < 1e-6, "{all:#?}");
}

#[test]
fn a_hole_from_the_top_is_one_visible_circle() {
    let s = block_with_hole();
    let all = project(&[&s], &top(), &ALL).unwrap();
    let c = DVec2::new(10.0, 5.0);
    assert!(
        (round(&all, true, c, 2.0) - TAU * 2.0).abs() < 1e-6,
        "{all:#?}"
    );
    // The bottom rim is right behind the top one: not drawn again.
    assert!(round(&all, false, c, 2.0) < 1e-6, "the bottom rim");
    // The top rim stays a circle (one piece) seen face-on.
    assert!(all
        .iter()
        .any(|e| e.visible && matches!(e.prim, Prim::Circle { .. })));
    // The outline: 2 · (20 + 10).
    assert!((total(&all, true) - 60.0 - TAU * 2.0).abs() < 1e-6);
    // No silhouettes: the hole's wall is seen end-on.
    assert!(all.iter().all(|e| e.kind != EdgeKind::Silhouette));
}

#[test]
fn a_hole_from_the_front_is_two_hidden_lines() {
    let s = block_with_hole();
    let all = project(&[&s], &front(), &ALL).unwrap();
    let sil: Vec<_> = all
        .iter()
        .filter(|e| e.kind == EdgeKind::Silhouette)
        .collect();
    assert_eq!(sil.len(), 2, "{sil:#?}");
    for e in &sil {
        assert!(!e.visible);
        assert!(e.source.and_then(|(_, n)| silhouette_of(n)).is_some());
        let Prim::Line { a, b } = e.prim else {
            panic!("{e:?}")
        };
        assert!(
            (a.x - b.x).abs() < 1e-9 && ((a.x - 8.0).abs() < 1e-9 || (a.x - 12.0).abs() < 1e-9)
        );
        assert!(((a.y - b.y).abs() - 5.0).abs() < 1e-9, "{all:#?}");
    }
    let shown = project(&[&s], &front(), &HlrOptions::default()).unwrap();
    assert!(shown.iter().all(|e| e.kind != EdgeKind::Silhouette));
}

#[test]
fn a_hole_seen_at_an_angle_is_an_ellipse_partly_hidden() {
    let s = block_with_hole();
    let all = project(&[&s], &iso(), &ALL).unwrap();
    // The top rim is a whole visible ellipse.
    assert!(all.iter().any(|e| e.visible
        && matches!(&e.prim, Prim::Polyline { closed: true, points } if points.len() > 32)));
    // The bottom rim is seen through the hole only in part.
    let rim = |e: &&ProjectedEdge| match &e.prim {
        Prim::Polyline { points, .. } => points.iter().all(|p| {
            let q = iso().to_plane(DVec3::new(10.0, 5.0, 0.0));
            (p.distance(q) - 2.0).abs() < 2.0
        }),
        _ => false,
    };
    assert!(all.iter().filter(rim).any(|e| !e.visible));
    // Every piece is in the view of the block.
    let (lo, hi) = (-30.0, 30.0);
    for e in &all {
        for p in points(&e.prim) {
            assert!(p.x > lo && p.x < hi && p.y > lo && p.y < hi, "{e:?}");
        }
    }
}

#[test]
fn a_cylinder_from_the_side_has_two_silhouettes() {
    // make_cylinder's seam is at +X, on a silhouette of this view.
    let c = make_cylinder(&Frame::WORLD, 5.0, 10.0).unwrap();
    let all = project(&[&c], &front(), &ALL).unwrap();
    let sil: Vec<_> = all
        .iter()
        .filter(|e| e.kind == EdgeKind::Silhouette)
        .collect();
    assert_eq!(sil.len(), 2, "{all:#?}");
    let mut outlines = Vec::new();
    for e in &sil {
        assert!(e.visible);
        let Prim::Line { a, b } = e.prim else {
            panic!("{e:?}")
        };
        assert!((a.x.abs() - 5.0).abs() < 1e-9 && (a.x - b.x).abs() < 1e-9);
        assert!(((a.y - b.y).abs() - 10.0).abs() < 1e-9, "{all:#?}");
        // Each names the side face and which of its two outlines it is.
        let (solid, n) = e.source.expect("a silhouette has a source");
        let (face, k) = silhouette_of(n).expect("a face's outline");
        assert_eq!(solid, 0);
        assert!(matches!(
            c.faces[face].surface,
            crate::surface::Surface::Cylinder(_)
        ));
        outlines.push((a.x, k));
    }
    outlines.sort_by(|x, y| x.0.total_cmp(&y.0));
    assert_eq!(outlines.iter().map(|o| o.1).collect::<Vec<_>>(), [0, 1]);
    // The caps are seen edge-on: lines across the diameter, from their
    // edges.
    let caps: Vec<_> = all
        .iter()
        .filter(|e| e.visible && e.kind != EdgeKind::Silhouette)
        .collect();
    assert_eq!(caps.len(), 2, "{caps:#?}");
    for e in caps {
        let Prim::Line { a, b } = e.prim else {
            panic!("a cap seen edge-on is a line: {e:?}")
        };
        assert!((a.distance(b) - 10.0).abs() < 1e-6 && (a.y - b.y).abs() < 1e-9);
        assert!(e.source.is_some_and(|(_, n)| silhouette_of(n).is_none()));
    }
}

/// The outlines of a turned cylinder keep their numbers when the
/// cylinder's frame turns about its axis (a rebuild may turn it): which
/// outline is which depends on where it lies in the view.
#[test]
fn a_cylinders_outlines_keep_their_numbers_when_its_frame_turns() {
    let mut seen = Vec::new();
    let up = (DVec3::ZERO, DVec3::Z);
    let down = (DVec3::new(0.0, 0.0, 10.0), -DVec3::Z);
    for ((o, z), x) in [
        (up, DVec3::X),
        (up, DVec3::Y),
        (up, -DVec3::X),
        (up, DVec3::new(1.0, 1.0, 0.0)),
        (down, DVec3::X),
        (down, DVec3::new(-1.0, 2.0, 0.0)),
    ] {
        let f = Frame::new(o, z, x).unwrap();
        let c = make_cylinder(&f, 5.0, 10.0).unwrap();
        let mut sil: Vec<(f64, usize)> = project(&[&c], &front(), &ALL)
            .unwrap()
            .iter()
            .filter(|e| e.kind == EdgeKind::Silhouette)
            .map(|e| {
                let Prim::Line { a, .. } = e.prim else {
                    panic!("{e:?}")
                };
                (a.x, silhouette_of(e.source.unwrap().1).unwrap().1)
            })
            .collect();
        sil.sort_by(|a, b| a.0.total_cmp(&b.0));
        seen.push(sil.iter().map(|s| s.1).collect::<Vec<_>>());
    }
    assert!(seen.iter().all(|s| s == &seen[0]), "{seen:?}");
}

#[test]
fn a_cylinder_from_its_axis_is_a_circle() {
    let c = make_cylinder(&Frame::WORLD, 5.0, 10.0).unwrap();
    let all = project(&[&c], &top(), &ALL).unwrap();
    assert!(
        (round(&all, true, DVec2::ZERO, 5.0) - TAU * 5.0).abs() < 1e-6,
        "{all:#?}"
    );
    assert!(round(&all, false, DVec2::ZERO, 5.0) < 1e-6);
    assert!(all.iter().all(|e| e.kind != EdgeKind::Silhouette));
}

#[test]
fn a_sphere_is_its_outline_circle_from_anywhere() {
    let s = make_sphere(
        &Frame::new(DVec3::new(1.0, 2.0, 3.0), DVec3::Z, DVec3::X).unwrap(),
        10.0,
    )
    .unwrap();
    for frame in [front(), top(), iso()] {
        let shown = project(&[&s], &frame, &ALL).unwrap();
        assert_eq!(shown.len(), 1, "{shown:#?}");
        let e = &shown[0];
        assert!(e.visible && e.kind == EdgeKind::Silhouette);
        assert_eq!(e.source.map(|(_, n)| silhouette_of(n)), Some(Some((0, 0))));
        let Prim::Circle { center, radius } = e.prim else {
            panic!("{e:?}")
        };
        assert!(center.distance(frame.to_plane(DVec3::new(1.0, 2.0, 3.0))) < 1e-9);
        assert!((radius - 10.0).abs() < 1e-9);
    }
}

#[test]
fn a_torus_from_its_axis_is_two_circles() {
    let t = make_torus(&Frame::WORLD, 20.0, 5.0).unwrap();
    let shown = project(&[&t], &top(), &HlrOptions::default()).unwrap();
    assert!(!shown.is_empty());
    for e in &shown {
        assert!(e.visible && e.kind == EdgeKind::Silhouette);
        for p in points(&e.prim) {
            let r = p.length();
            assert!((r - 25.0).abs() < 0.01 || (r - 15.0).abs() < 0.01, "{r}");
        }
    }
    let l = total(&shown, true);
    assert!((l - TAU * 40.0).abs() < 0.01 * TAU * 40.0, "{l}");
}

#[test]
fn a_torus_from_the_side_hides_the_back_of_its_hole() {
    let t = make_torus(&Frame::WORLD, 20.0, 5.0).unwrap();
    let all = project(&[&t], &front(), &ALL).unwrap();
    assert!(all.iter().any(|e| e.visible));
    for e in all.iter().filter(|e| e.visible) {
        assert_eq!(e.kind, EdgeKind::Silhouette);
        for p in points(&e.prim) {
            assert!(p.x.abs() < 25.01 && p.y.abs() < 5.01, "{p}");
        }
    }
    // The outline is 2 · 50 across plus the round ends, at least.
    assert!(total(&all, true) > 100.0);
    // Seen a little from above, part of the contour is behind the tube.
    let tilted = {
        let x = DVec3::X;
        let z = DVec3::new(0.0, -1.0, 0.5).normalize();
        ViewFrame {
            origin: DVec3::ZERO,
            x,
            y: z.cross(x),
        }
    };
    let all = project(&[&t], &tilted, &ALL).unwrap();
    assert!(all.iter().any(|e| !e.visible), "{all:#?}");
}

#[test]
fn a_fillet_shows_its_outline_and_hides_its_smooth_edges() {
    let b = make_box(&Frame::WORLD, 20.0, 20.0, 10.0).unwrap();
    let e = (0..b.edges.len())
        .find(|&e| {
            let ed = &b.edges[e];
            let p = ed.eval(0.5 * (ed.t0 + ed.t1));
            p.y.abs() < 1e-9 && (p.z - 10.0).abs() < 1e-9
        })
        .unwrap();
    let s = fillet(&b, &[e], 2.0).unwrap().solid;
    let shown = project(&[&s], &front(), &HlrOptions::default()).unwrap();
    assert!(
        shown.iter().all(|e| e.kind != EdgeKind::Smooth),
        "smooth edges are off by default"
    );
    // The round's top edge is the outline, seen edge-on, and the top's
    // back edge lies on it: one line, kept with its source.
    let tops: Vec<_> = shown
        .iter()
        .filter(|e| {
            matches!(e.prim, Prim::Line { a, b } if (a.y - 10.0).abs() < 1e-9 && (b.y - 10.0).abs() < 1e-9)
        })
        .collect();
    assert_eq!(tops.len(), 1, "{shown:#?}");
    assert!(tops[0].visible && tops[0].source.is_some());
    assert!(length(&tops[0].prim) > 19.9);
    // The round's own silhouette lies on that edge: not drawn twice.
    assert!(shown
        .iter()
        .all(|e| e.kind != EdgeKind::Silhouette || e.source.is_some()));
    // On request, the edge where the round meets the front face.
    let smooth = project(
        &[&s],
        &front(),
        &HlrOptions {
            hidden: false,
            smooth: true,
        },
    )
    .unwrap();
    assert!(smooth.iter().any(|e| {
        e.kind == EdgeKind::Smooth
            && e.visible
            && matches!(e.prim, Prim::Line { a, b } if (a.y - 8.0).abs() < 1e-9 && (b.y - 8.0).abs() < 1e-9)
    }), "{smooth:#?}");
}

#[test]
fn a_filleted_block_from_above_has_no_spurious_silhouettes() {
    let b = make_box(&Frame::WORLD, 20.0, 20.0, 10.0).unwrap();
    // The front and back top edges rounded.
    let edges: Vec<_> = (0..b.edges.len())
        .filter(|&e| {
            let ed = &b.edges[e];
            let p = ed.eval(0.5 * (ed.t0 + ed.t1));
            (p.z - 10.0).abs() < 1e-9 && (p.x - 10.0).abs() < 1e-9
        })
        .collect();
    assert_eq!(edges.len(), 2);
    let s = fillet(&b, &edges, 3.0).unwrap().solid;
    let shown = project(&[&s], &top(), &HlrOptions::default()).unwrap();
    assert!(shown.iter().all(|e| e.kind != EdgeKind::Smooth));
    // The outline is the square: every visible point in it.
    for e in &shown {
        for p in points(&e.prim) {
            assert!(
                p.x > -1e-6 && p.x < 20.0 + 1e-6 && p.y > -1e-6 && p.y < 20.0 + 1e-6,
                "{e:?}"
            );
        }
    }
    // The square's sides are drawn whole.
    let l = total(&shown, true);
    assert!(l >= 80.0 - 1e-6, "{l}");
}

#[test]
fn two_solids_hide_each_other() {
    let near = make_box(&Frame::WORLD, 10.0, 1.0, 10.0).unwrap();
    let far = make_box(
        &Frame::new(DVec3::new(2.0, 5.0, 2.0), DVec3::Z, DVec3::X).unwrap(),
        6.0,
        1.0,
        6.0,
    )
    .unwrap();
    let all = project(&[&near, &far], &front(), &ALL).unwrap();
    assert!(all
        .iter()
        .filter(|e| e.source.is_some_and(|s| s.0 == 1))
        .all(|e| !e.visible));
    assert!(all
        .iter()
        .filter(|e| e.source.is_some_and(|s| s.0 == 0))
        .any(|e| e.visible));
}

#[test]
fn a_section_through_a_hole_hatches_both_sides_of_it() {
    let s = block_with_hole();
    let frame = ViewFrame {
        origin: DVec3::new(0.0, 5.0, 0.0),
        ..front()
    };
    let cut = section(&[&s], &frame, &HlrOptions::default()).unwrap();
    assert_eq!(cut.faces.len(), 2, "{:?}", cut.faces);
    let a: f64 = cut.faces.iter().map(|f| signed_area(&f[0])).sum();
    assert!((a - 80.0).abs() < 1e-6, "{a}");
    assert!(cut.faces.iter().all(|f| f.len() == 1));
    assert!(!cut.edges.is_empty() && cut.edges.iter().all(|e| e.visible));
}

/// A cut through the axis of a hole whose seam lies in the cut plane (on
/// either side of the axis), or anywhere else round it: the two sides of
/// the hole are hatched whatever the seam.
#[test]
fn a_section_through_a_hole_axis_hatches_both_sides_whatever_the_seam() {
    let frame = ViewFrame {
        origin: DVec3::new(0.0, 5.0, 0.0),
        ..front()
    };
    for seam in [
        DVec3::X,
        -DVec3::X,
        DVec3::Y,
        -DVec3::Y,
        DVec3::new(1.0, 1.0, 0.0).normalize(),
    ] {
        let b = make_box(&Frame::WORLD, 20.0, 10.0, 5.0).unwrap();
        let f = Frame::new(DVec3::new(10.0, 5.0, -1.0), DVec3::Z, seam).unwrap();
        let s = minus(&b, &make_cylinder(&f, 2.0, 7.0).unwrap());
        let cut = section(&[&s], &frame, &HlrOptions::default())
            .unwrap_or_else(|e| panic!("seam {seam}: {e:?}"));
        assert_eq!(cut.faces.len(), 2, "seam {seam}: {:?}", cut.faces);
        let a: f64 = cut.faces.iter().map(|f| signed_area(&f[0])).sum();
        assert!((a - 80.0).abs() < 1e-6, "seam {seam}: {a}");
    }
}

/// A bored boss as wide as its base (a pillow block) cut through the bore's
/// axis by a plane a few micrometres off it, as a cut line clicked on the sheet
/// gives: the plane goes onto the axis, and both sides of the bore are hatched.
/// Unmoved, it passes a hair from the lines where the boss touches the base's
/// sides and the cut fails.
#[test]
fn a_section_a_hair_off_a_bore_axis_cuts_through_it() {
    let cylinder = |z: f64, r: f64, h: f64| {
        let f = Frame::new(DVec3::new(0.0, 0.0, z), DVec3::Z, DVec3::X).unwrap();
        make_cylinder(&f, r, h).unwrap()
    };
    let base = make_box(
        &Frame::new(DVec3::new(-60.0, -20.0, 0.0), DVec3::Z, DVec3::X).unwrap(),
        120.0,
        40.0,
        15.0,
    )
    .unwrap();
    let block = match crate::boolean::unite(&base, &cylinder(15.0, 20.0, 25.0)).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing"),
    };
    let s = minus(&block, &cylinder(-1.0, 10.0, 42.0));
    for off in [3.4e-6, -1e-4, 1e-3] {
        let frame = ViewFrame {
            origin: DVec3::new(off, 0.0, 20.0),
            x: -DVec3::Y,
            y: DVec3::Z,
        };
        let cut = section(&[&s], &frame, &HlrOptions::default())
            .unwrap_or_else(|e| panic!("{off}: {e:?}"));
        assert_eq!(cut.faces.len(), 2, "{off}: {:?}", cut.faces);
        let a: f64 = cut.faces.iter().map(|f| signed_area(&f[0])).sum();
        assert!((a - 800.0).abs() < 1e-6, "{off}: {a}");
    }
}

#[test]
fn a_section_across_a_hole_has_a_hole_loop() {
    let b = make_box(&Frame::WORLD, 20.0, 10.0, 5.0).unwrap();
    let f = Frame::new(DVec3::new(10.0, -1.0, 2.5), DVec3::Y, DVec3::X).unwrap();
    let s = minus(&b, &make_cylinder(&f, 1.0, 12.0).unwrap());
    let frame = ViewFrame {
        origin: DVec3::new(0.0, 5.0, 0.0),
        ..front()
    };
    let cut = section(&[&s], &frame, &HlrOptions::default()).unwrap();
    assert_eq!(cut.faces.len(), 1);
    let loops = &cut.faces[0];
    assert_eq!(loops.len(), 2);
    assert!((signed_area(&loops[0]) - 100.0).abs() < 1e-6);
    assert!(
        (signed_area(&loops[1]) + PI).abs() < 1e-3,
        "{}",
        signed_area(&loops[1])
    );
}

#[test]
fn a_section_through_a_sphere_is_a_disc() {
    let s = make_sphere(&Frame::WORLD, 10.0).unwrap();
    let cut = section(&[&s], &front(), &ALL).unwrap();
    assert_eq!(cut.faces.len(), 1);
    let a = signed_area(&cut.faces[0][0]);
    assert!((a - PI * 100.0).abs() < 0.005 * PI * 100.0, "{a}");
    // Behind the cut, the half sphere's outline is the cut circle itself.
    assert!(cut.edges.iter().any(|e| e.visible));
}

#[test]
fn a_section_plane_before_or_behind_the_part() {
    let b = make_box(&Frame::WORLD, 20.0, 10.0, 5.0).unwrap();
    let before = ViewFrame {
        origin: DVec3::new(0.0, -5.0, 0.0),
        ..front()
    };
    let cut = section(&[&b], &before, &HlrOptions::default()).unwrap();
    assert!(cut.faces.is_empty());
    let plain = project(&[&b], &front(), &HlrOptions::default()).unwrap();
    assert!((total(&cut.edges, true) - total(&plain, true)).abs() < 1e-6);
    let behind = ViewFrame {
        origin: DVec3::new(0.0, 15.0, 0.0),
        ..front()
    };
    let cut = section(&[&b], &behind, &HlrOptions::default()).unwrap();
    assert!(cut.faces.is_empty() && cut.edges.is_empty());
}

#[test]
fn a_hole_has_an_axis_from_the_front_and_a_centre_from_the_top() {
    let s = block_with_hole();
    let side = axes(&[&s], &front(), 2.0).unwrap();
    let ax: Vec<_> = side.iter().filter(|m| m.kind == MarkKind::Axis).collect();
    assert_eq!(ax.len(), 1, "{side:#?}");
    let Prim::Line { a, b } = ax[0].lines[0] else {
        panic!("{side:#?}")
    };
    // At x = 10, from z = −2 to z = 7 (the block's 5 and 2 past each end).
    assert!((a.x - 10.0).abs() < 1e-9 && (b.x - 10.0).abs() < 1e-9);
    assert!((a.y.min(b.y) + 2.0).abs() < 1e-6 && (a.y.max(b.y) - 7.0).abs() < 1e-6);
    assert!((ax[0].radius - 2.0).abs() < 1e-9);
    assert!(side.iter().all(|m| m.kind != MarkKind::Center));
    let above = axes(&[&s], &top(), 2.0).unwrap();
    let c: Vec<_> = above
        .iter()
        .filter(|m| m.kind == MarkKind::Center)
        .collect();
    // The top and bottom rims are concentric: one mark.
    assert_eq!(c.len(), 1, "{above:#?}");
    assert!(c[0].center.distance(DVec2::new(10.0, 5.0)) < 1e-9);
    assert_eq!(c[0].lines.len(), 2);
    for l in &c[0].lines {
        assert!((length(l) - 2.0 * (2.0 + 2.0)).abs() < 1e-9);
    }
    assert!(above.iter().all(|m| m.kind != MarkKind::Axis));
}

#[test]
fn a_fillet_has_no_axis() {
    let b = make_box(&Frame::WORLD, 20.0, 20.0, 10.0).unwrap();
    let e = (0..b.edges.len())
        .find(|&e| {
            let ed = &b.edges[e];
            let p = ed.eval(0.5 * (ed.t0 + ed.t1));
            p.y.abs() < 1e-9 && (p.z - 10.0).abs() < 1e-9
        })
        .unwrap();
    let s = fillet(&b, &[e], 2.0).unwrap().solid;
    assert!(axes(&[&s], &top(), 2.0).unwrap().is_empty());
}

fn tapped() -> (Solid, ThreadCylinder) {
    // An M4 hole (Ø3.3 drill) through the 20 × 10 × 5 block, tapped from
    // the top for 4.
    let b = make_box(&Frame::WORLD, 20.0, 10.0, 5.0).unwrap();
    let f = Frame::new(DVec3::new(10.0, 5.0, -1.0), DVec3::Z, DVec3::Y).unwrap();
    let s = minus(&b, &make_cylinder(&f, 1.65, 7.0).unwrap());
    let th = ThreadCylinder {
        origin: DVec3::new(10.0, 5.0, 5.0),
        axis: -DVec3::Z,
        length: 4.0,
        diameter: 4.0,
        pitch: 0.7,
        internal: true,
    };
    (s, th)
}

#[test]
fn a_tapped_hole_from_the_top_is_three_quarters_of_a_circle() {
    let (s, th) = tapped();
    let lines = threads(&[&s], &[th], &top(), &HlrOptions::default()).unwrap();
    assert_eq!(lines.len(), 1, "{lines:#?}");
    let l = &lines[0];
    assert!(l.visible && l.thread == 0);
    let Prim::Arc {
        center,
        radius,
        start,
        end,
    } = l.prim
    else {
        panic!("{l:?}")
    };
    assert!(center.distance(DVec2::new(10.0, 5.0)) < 1e-9 && (radius - 2.0).abs() < 1e-9);
    assert!(((end - start).rem_euclid(TAU) - 1.5 * PI).abs() < 1e-6);
    // From below, the thread's end is inside the block: hidden.
    let below = ViewFrame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: -DVec3::Y,
    };
    assert!(threads(&[&s], &[th], &below, &HlrOptions::default())
        .unwrap()
        .is_empty());
}

#[test]
fn a_tapped_hole_from_the_front_has_two_hidden_thin_lines() {
    let (s, th) = tapped();
    assert!(threads(&[&s], &[th], &front(), &HlrOptions::default())
        .unwrap()
        .is_empty());
    let lines = threads(&[&s], &[th], &front(), &ALL).unwrap();
    assert_eq!(lines.len(), 2, "{lines:#?}");
    for l in &lines {
        assert!(!l.visible);
        let Prim::Line { a, b } = l.prim else {
            panic!("{l:?}")
        };
        assert!(((a.x - 10.0).abs() - 2.0).abs() < 1e-9);
        assert!((length(&l.prim) - 4.0).abs() < 1e-6, "{a} {b}");
    }
    // Cut through the axis, the lines lie on the cut: seen.
    let frame = ViewFrame {
        origin: DVec3::new(0.0, 5.0, 0.0),
        ..front()
    };
    let cut = section(&[&s], &frame, &HlrOptions::default()).unwrap();
    assert!(!cut.faces.is_empty());
    let rest = minus(
        &s,
        &make_box(
            &Frame::new(DVec3::new(-1.0, -1.0, -1.0), DVec3::Z, DVec3::X).unwrap(),
            22.0,
            6.0,
            7.0,
        )
        .unwrap(),
    );
    let lines = threads(&[&rest], &[th], &frame, &HlrOptions::default()).unwrap();
    assert_eq!(lines.len(), 2, "{lines:#?}");
    assert!(lines.iter().all(|l| l.visible));
}

#[test]
fn a_threaded_shaft_shows_its_minor_diameter() {
    let c = make_cylinder(&Frame::WORLD, 5.0, 20.0).unwrap();
    let th = ThreadCylinder {
        origin: DVec3::new(0.0, 0.0, 20.0),
        axis: -DVec3::Z,
        length: 12.0,
        diameter: 10.0,
        pitch: 1.5,
        internal: false,
    };
    let lines = threads(&[&c], &[th], &front(), &HlrOptions::default()).unwrap();
    assert_eq!(lines.len(), 2, "{lines:#?}");
    let r = 0.5 * th.thin_diameter();
    for l in &lines {
        let Prim::Line { a, .. } = l.prim else {
            panic!("{l:?}")
        };
        assert!(l.visible && (a.x.abs() - r).abs() < 1e-9);
    }
}

#[test]
fn a_product_names_its_instances() {
    let b = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let moved = Transform::translation(DVec3::new(20.0, 0.0, 0.0));
    let all = project_instances(
        &[(&b, Transform::identity()), (&b, moved)],
        &front(),
        &HlrOptions::default(),
    )
    .unwrap();
    for (k, x0) in [(0, 0.0), (1, 20.0)] {
        let mine: Vec<_> = all
            .iter()
            .filter(|e| e.source.is_some_and(|s| s.0 == k))
            .collect();
        let l: f64 = mine.iter().map(|e| length(&e.prim)).sum();
        assert!((l - 40.0).abs() < 1e-6, "{k}: {mine:#?}");
        for e in mine {
            for p in points(&e.prim) {
                assert!(p.x > x0 - 1e-9 && p.x < x0 + 10.0 + 1e-9);
            }
        }
    }
}

#[test]
fn two_boxes_side_by_side_share_their_common_edge_once() {
    let a = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let moved = Transform::translation(DVec3::new(10.0, 0.0, 0.0));
    let all =
        project_instances(&[(&a, Transform::identity()), (&a, moved)], &front(), &ALL).unwrap();
    // 2 · 20 along, 3 · 10 up: the touching sides drawn once.
    assert!((total(&all, true) - 70.0).abs() < 1e-6, "{all:#?}");
    assert!(total(&all, false) < 1e-6);
}

/// The far rim of a hole is seen as far as the near rim lets it, to the point
/// where the two circles cross in the view, not where their chords do.
#[test]
fn a_rim_seen_through_its_hole_ends_on_the_near_rim() {
    let s = block_with_hole();
    for (tx, ty) in [(0.3, -0.2), (0.05, 0.02), (-0.5, 0.33), (0.1, 0.7)] {
        let toward = DVec3::new(tx, ty, 1.0).normalize();
        let x = DVec3::Y.cross(toward).normalize();
        let view = ViewFrame {
            origin: DVec3::ZERO,
            x,
            y: toward.cross(x),
        };
        let edges = project(&[&s], &view, &ALL).unwrap();
        let far = |e: &&ProjectedEdge| {
            e.visible
                && e.source.is_some_and(|(_, k)| {
                    s.edges.get(k).is_some_and(|c| {
                        matches!(c.curve, crate::curve::Curve::Circle(_))
                            && c.eval(c.t0).z.abs() < 1e-9
                    })
                })
        };
        let seen: Vec<_> = edges.iter().filter(far).collect();
        assert!(!seen.is_empty(), "{tx} {ty}");
        let mut ends = 0;
        for e in seen {
            let p = points(&e.prim);
            for q in [p[0], p[p.len() - 1]] {
                // Along the look to the plane of the near rim.
                let on = view.x * q.x + view.y * q.y;
                let on = on + toward * ((5.0 - on.z) / toward.z);
                let off = (on.truncate() - DVec2::new(10.0, 5.0)).length() - 2.0;
                // A start of the circle itself lies inside.
                if off > -1e-2 {
                    assert!(off.abs() < 1e-8, "{tx} {ty}: {off}");
                    ends += 1;
                }
            }
        }
        assert_eq!(ends, 2, "{tx} {ty}");
    }
}
