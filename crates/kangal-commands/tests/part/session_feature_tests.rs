// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies built by booleans, Pocket, and the limits of Pad and Pocket, driven
//! through the session like a user.

use crate::build::Shape;
use crate::command::{FieldValue, Pick};
use crate::commands::LIMIT_TYPES;
use crate::doc::{FeatureId, FeatureKind, LimitType};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity, Support};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;
use std::f64::consts::PI;

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// A closed polygon through world points, in the sketch's plane.
fn poly(plane: &Plane, points: &[DVec3]) -> Vec<SketchEntity> {
    let p: Vec<DVec2> = points.iter().map(|q| plane.project(*q)).collect();
    (0..p.len())
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % p.len()],
        })
        .collect()
}

/// The rectangle [x0, x1] x [y0, y1] at height z (a plane normal to z).
fn rect_z(plane: &Plane, x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> Vec<SketchEntity> {
    poly(
        plane,
        &[
            DVec3::new(x0, y0, z),
            DVec3::new(x1, y0, z),
            DVec3::new(x1, y1, z),
            DVec3::new(x0, y1, z),
        ],
    )
}

fn circle(plane: &Plane, center: DVec3, radius: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: plane.project(center),
        radius,
    }
}

/// Starts a sketch, lets `pick` choose its support, draws `curves` and
/// leaves the Sketcher (the sketch stays selected).
fn sketch(
    s: &mut Session,
    pick: impl FnOnce(&mut Session),
    curves: impl Fn(&Plane) -> Vec<SketchEntity>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    pick(s);
    let id = s.cx.active_sketch.expect("the support was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    for c in curves(&plane) {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
    assert!(s.run("exit_sketch"));
    id
}

fn on_plane(name: &'static str) -> impl FnOnce(&mut Session) {
    move |s: &mut Session| {
        let id = id_of(s, name);
        s.click(id, false)
    }
}

/// Clicks the face of the body made by `feature` with `role` (and element).
fn on_face(feature: &'static str, role: Role, element: Option<u32>) -> impl FnOnce(&mut Session) {
    move |s: &mut Session| {
        let f = id_of(s, feature);
        let face = face_of(s, f, role, element, 0).expect("the face exists");
        s.click_sub(f, SubRef::Face(face), false);
    }
}

fn face_of(
    s: &Session,
    feature: FeatureId,
    role: Role,
    element: Option<u32>,
    piece: u32,
) -> Option<usize> {
    let shape = s.cx.build.shape(feature)?;
    (0..shape.faces.len()).find(|&f| {
        let n = shape.faces[f];
        n.feature == feature
            && n.role == role
            && n.piece == piece
            && element.is_none_or(|e| n.element == ElementId(e))
    })
}

fn ty(kind: LimitType) -> FieldValue {
    FieldValue::Choice {
        options: LIMIT_TYPES,
        selected: LimitType::ALL.iter().position(|k| *k == kind).unwrap(),
    }
}

/// Runs Pad or Pocket on the selected sketch with these fields, then OK.
fn extrude(s: &mut Session, command: &str, fields: &[(&str, FieldValue)]) -> FeatureId {
    assert!(s.run(command));
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    assert_eq!(s.active_id(), None);
    last(s)
}

fn length(v: f64) -> FieldValue {
    FieldValue::Length(v)
}

fn body(s: &Session) -> &Shape {
    assert_eq!(s.cx.build.shapes.len(), 1, "one solid per body");
    &s.cx.build.shapes[0]
}

/// The body's volume; checks the solid first.
fn volume(s: &Session) -> f64 {
    let shape = body(s);
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    shape.mesh.volume()
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * b.abs().max(1.0)
}

/// An open chain through world points, in the sketch's plane.
fn chain(plane: &Plane, points: &[DVec3]) -> Vec<SketchEntity> {
    let p: Vec<DVec2> = points.iter().map(|q| plane.project(*q)).collect();
    p.windows(2)
        .map(|w| SketchEntity::Line { a: w[0], b: w[1] })
        .collect()
}

/// Does the open dialog show the row `key`?
fn shows(s: &Session, key: &str) -> bool {
    s.dialog().unwrap().iter().any(|f| f.key == key)
}

/// An open line across the top face pockets the side on its left as drawn, seen
/// from above; Reverse Side the other side.
#[test]
fn an_open_line_pockets_one_side_and_reverse_side_the_other() {
    let y12 = |from: f64, to: f64| {
        move |p: &Plane| {
            chain(
                p,
                &[DVec3::new(from, 12.0, 10.0), DVec3::new(to, 12.0, 10.0)],
            )
        }
    };
    for (from, to, reverse_side, removed) in [
        (-5.0, 45.0, false, 8.0),
        (-5.0, 45.0, true, 12.0),
        (45.0, -5.0, false, 12.0),
    ] {
        let mut s = plate(10.0);
        sketch(&mut s, on_face("Pad.1", Role::EndCap, None), y12(from, to));
        assert!(s.run("pocket"));
        assert!(shows(&s, "f_reverse_side"), "an open profile has the row");
        s.set_field("f_length", length(4.0));
        s.set_field("f_reverse_side", FieldValue::Bool(reverse_side));
        s.ok();
        assert_eq!(s.error, None);
        let expected = 8000.0 - removed * 40.0 * 4.0;
        assert!(close(volume(&s), expected, 1e-9), "{}", volume(&s));
    }
    // A closed profile has no Reverse Side.
    let mut s = plate(10.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, 5.0, 5.0, 10.0, 10.0, 10.0)
    });
    assert!(s.run("pocket"));
    assert!(!shows(&s, "f_reverse_side"));
    s.cancel();
}

/// A U whose ends lie on the block's edge pads the gap between it and the
/// block; Reverse Side (toward the block) and a U with no material are refused.
#[test]
fn an_open_pad_profile_is_closed_by_the_material() {
    let u = |p: &Plane| {
        chain(
            p,
            &[
                DVec3::new(10.0, 20.0, 0.0),
                DVec3::new(10.0, 30.0, 0.0),
                DVec3::new(30.0, 30.0, 0.0),
                DVec3::new(30.0, 20.0, 0.0),
            ],
        )
    };
    let mut s = plate(10.0);
    sketch(&mut s, on_plane("xy plane"), u);
    extrude(&mut s, "pad", &[("f_length", length(10.0))]);
    assert!(close(volume(&s), 10000.0, 1e-9), "{}", volume(&s));
    let mut s = plate(10.0);
    sketch(&mut s, on_plane("xy plane"), u);
    assert!(s.run("pad"));
    s.set_field("f_reverse_side", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, Some("err_open_profile_side"));
    s.cancel();
    let mut s = Session::new();
    sketch(&mut s, on_plane("xy plane"), u);
    assert!(s.run("pad"));
    s.ok();
    assert_eq!(s.error, Some("err_open_profile_no_material"));
}

/// Pad.1: the rectangle [0, 40] x [0, 20] on xy, `height` up.
fn plate(height: f64) -> Session {
    let mut s = Session::new();
    sketch(&mut s, on_plane("xy plane"), |p| {
        rect_z(p, 0.0, 0.0, 40.0, 20.0, 0.0)
    });
    extrude(&mut s, "pad", &[("f_length", length(height))]);
    s
}

// ---- bodies built by booleans -------------------------------------------------

#[test]
fn pads_of_one_body_make_one_solid() {
    // Overlapping: a second block across the first.
    let mut s = plate(10.0);
    sketch(&mut s, on_plane("xy plane"), |p| {
        rect_z(p, 30.0, 5.0, 60.0, 15.0, 0.0)
    });
    extrude(&mut s, "pad", &[("f_length", length(20.0))]);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let overlap = 10.0 * 10.0 * 10.0;
    assert!(close(volume(&s), 8000.0 + 6000.0 - overlap, 1e-9));
    assert_eq!(body(&s).solid.lumps.len(), 1);

    // Touching along a face: one box, the coplanar faces merged.
    let mut s = plate(10.0);
    sketch(&mut s, on_plane("xy plane"), |p| {
        rect_z(p, 40.0, 0.0, 80.0, 20.0, 0.0)
    });
    extrude(&mut s, "pad", &[("f_length", length(10.0))]);
    assert!(close(volume(&s), 16000.0, 1e-9));
    assert_eq!(body(&s).solid.faces.len(), 6, "merged into one box");
    let pad1 = id_of(&s, "Pad.1");
    let top = face_of(&s, pad1, Role::EndCap, None, 0).unwrap();
    assert!(
        body(&s).faces_of(id_of(&s, "Pad.2")).len() == 1,
        "only the far side of Pad.2 is its own face"
    );
    assert!(
        top < body(&s).solid.faces.len(),
        "merged faces keep Pad.1's name"
    );

    // Disjoint: two lumps of one body.
    let mut s = plate(10.0);
    sketch(&mut s, on_plane("xy plane"), |p| {
        rect_z(p, 50.0, 0.0, 60.0, 10.0, 0.0)
    });
    extrude(&mut s, "pad", &[("f_length", length(10.0))]);
    assert!(close(volume(&s), 8000.0 + 1000.0, 1e-9));
    assert_eq!(body(&s).solid.lumps.len(), 2);
}

#[test]
fn pockets_remove_material() {
    // Blind rectangular pocket in the top face.
    let mut s = plate(20.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, 10.0, 5.0, 30.0, 15.0, 20.0)
    });
    let pocket = extrude(&mut s, "pocket", &[("f_length", length(5.0))]);
    assert!(close(volume(&s), 16000.0 - 1000.0, 1e-9));
    assert_eq!(body(&s).solid.faces.len(), 11);
    let floor = face_of(&s, pocket, Role::EndCap, None, 0).expect("the floor");
    let plane = body(&s).solid.faces[floor].plane().unwrap();
    assert!((plane.origin.z - 15.0).abs() < 1e-12 && plane.normal().z > 0.99);

    // Through all (Up to last): a round hole.
    let mut s = plate(20.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        vec![circle(p, DVec3::new(20.0, 10.0, 20.0), 4.0)]
    });
    extrude(&mut s, "pocket", &[("f_type", ty(LimitType::UpToLast))]);
    let hole = PI * 16.0 * 20.0;
    assert!(close(volume(&s), 16000.0 - hole, 2e-3));
    assert_eq!(body(&s).solid.euler(), 0, "a through hole");

    // At an edge: a notch through the side.
    let mut s = plate(20.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, 35.0, 5.0, 45.0, 15.0, 20.0)
    });
    extrude(&mut s, "pocket", &[("f_length", length(5.0))]);
    assert!(close(volume(&s), 16000.0 - 5.0 * 10.0 * 5.0, 1e-9));

    // A slot (two lines, two arcs), 10 deep.
    let mut s = plate(20.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        let q = |x: f64, y: f64| p.project(DVec3::new(x, y, 20.0));
        let (a, b, c, d) = (q(10.0, 7.0), q(30.0, 7.0), q(30.0, 13.0), q(10.0, 13.0));
        let (c1, c2) = (q(30.0, 10.0), q(10.0, 10.0));
        // Arcs run counter-clockwise in the sketch plane; pick the order that
        // bulges outwards whatever the plane's orientation.
        let arc = |center: DVec2, from: DVec2, to: DVec2, out: DVec2| {
            let mid = kangal_kernel::profile::arc_mid(center, from, to);
            if (mid - center).dot(out - center) > 0.0 {
                SketchEntity::Arc {
                    center,
                    start: from,
                    end: to,
                }
            } else {
                SketchEntity::Arc {
                    center,
                    start: to,
                    end: from,
                }
            }
        };
        vec![
            SketchEntity::Line { a, b },
            arc(c1, b, c, q(40.0, 10.0)),
            SketchEntity::Line { a: c, b: d },
            arc(c2, d, a, q(0.0, 10.0)),
        ]
    });
    extrude(&mut s, "pocket", &[("f_length", length(10.0))]);
    let slot = (20.0 * 6.0 + PI * 9.0) * 10.0;
    assert!(close(volume(&s), 16000.0 - slot, 2e-3));

    // A pocket with an island: a ring is removed, the island stays.
    let mut s = plate(20.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        let mut c = rect_z(p, 5.0, 2.0, 35.0, 18.0, 20.0);
        c.extend(rect_z(p, 15.0, 6.0, 25.0, 14.0, 20.0));
        c
    });
    extrude(&mut s, "pocket", &[("f_length", length(5.0))]);
    let ring = (30.0 * 16.0 - 10.0 * 8.0) * 5.0;
    assert!(close(volume(&s), 16000.0 - ring, 1e-9));
    assert!(s.cx.build.errors.is_empty());
}

#[test]
fn a_pocket_removing_everything_is_a_failed_feature() {
    let mut s = plate(10.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, -5.0, -5.0, 45.0, 25.0, 10.0)
    });
    // The dialog says it and refuses OK, as the update would fail (the preview
    // offered OK and the feature then failed in the tree).
    assert!(s.run("pocket"));
    s.set_field("f_type", ty(LimitType::UpToLast));
    assert_eq!(
        s.field_text("f_extrude_state"),
        "The pocket removes all the material of the body"
    );
    s.ok();
    assert_eq!(s.error, Some("err_pocket_empty"));
    assert_eq!(s.active_id(), Some("pocket"), "the dialog stays");
    // One made at OK that fails later, when something before it changed,
    // stays in the tree as failed.
    s.set_field("f_type", ty(LimitType::Dimension));
    s.set_field("f_length", length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let pocket = last(&s);
    if let Some(FeatureKind::Pocket(p)) = s.cx.doc.feature_mut(pocket).map(|f| &mut f.kind) {
        p.first.kind = LimitType::UpToLast;
    }
    s.refresh();
    assert_eq!(s.cx.build.error(pocket), Some("err_pocket_empty"));
    // The body keeps the solid of the features before it.
    assert!(close(volume(&s), 8000.0, 1e-9));
    assert!(s.cx.build.shape(pocket).is_none());
    assert_eq!(
        s.cx.build.error_text(s.lang, pocket).as_deref(),
        Some("The pocket removes all the material of the body")
    );
    // A pocket as the first feature of PartBody is made
    // (k3_pocket_first_in_partbody): the body holds the removed material.
    let mut s = Session::new();
    sketch(&mut s, on_plane("xy plane"), |p| {
        rect_z(p, 0.0, 0.0, 10.0, 10.0, 0.0)
    });
    assert!(s.run("pocket"));
    s.set_field("f_length", length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), 400.0, 1e-9));
}

/// Unequal crossing cylinders meet in a marched intersection curve, an edge:
/// the union succeeds. A pair the kernel cannot decide (crossing cylinders
/// whose radii differ by 1e-5 mm, nearly tangent along the curve) is still
/// refused: a failed feature with the faces named. (The name is kept: the help
/// links to this test.)
#[test]
fn an_unsupported_boolean_is_a_failed_feature_with_the_faces_named() {
    let mut s = Session::new();
    sketch(&mut s, on_plane("xy plane"), |p| {
        vec![circle(p, DVec3::ZERO, 5.0)]
    });
    let mirrored = [
        ("f_length", length(10.0)),
        ("f_mirrored", FieldValue::Bool(true)),
    ];
    extrude(&mut s, "pad", &mirrored);

    sketch(&mut s, on_plane("zx plane"), |p| {
        vec![circle(p, DVec3::new(0.0, 0.0, 1.0), 3.0)]
    });
    let pad2 = extrude(&mut s, "pad", &mirrored);
    assert_eq!(s.cx.build.error(pad2), None);
    // Their common volume: ∫ 2√(9 − (z−1)²) · 2√(25 − z²) dz.
    let n = 200_000;
    let h = 6.0 / n as f64;
    let common: f64 = (0..n)
        .map(|k| {
            let z = -2.0 + h * (k as f64 + 0.5);
            4.0 * (9.0 - (z - 1.0) * (z - 1.0)).max(0.0).sqrt() * (25.0 - z * z).max(0.0).sqrt()
        })
        .sum::<f64>()
        * h;
    let pi = std::f64::consts::PI;
    let expected = pi * 25.0 * 20.0 + pi * 9.0 * 20.0 - common;
    assert!(
        close(volume(&s), expected, 5e-3),
        "{} vs {expected}",
        volume(&s)
    );
    let before = volume(&s);
    // Nearly tangent: the dialog refuses OK, naming the faces, the pad to
    // come by the name it would get.
    let sketch3 = sketch(&mut s, on_plane("zx plane"), |p| {
        vec![circle(p, DVec3::ZERO, 5.00001)]
    });
    assert!(s.run("pad"));
    for (key, value) in mirrored {
        s.set_field(key, value);
    }
    let note = s.field_text("f_extrude_state");
    assert!(
        note.contains("Pad.1\\Side.") && note.contains("Pad.3\\Side."),
        "{note}"
    );
    s.ok();
    assert_eq!(s.error, Some("err_bool_undecided"));
    s.cancel();
    // Written into the tree all the same (as when something before it
    // changed): a failed feature, the result before it is kept.
    let FeatureKind::Pad(mut ext) = s.cx.doc.feature(pad2).unwrap().kind.clone() else {
        panic!("Pad.2 is a pad");
    };
    ext.sketch = sketch3;
    let pad3 = s.cx.doc.add("Pad", FeatureKind::Pad(ext));
    s.refresh();
    assert_eq!(s.cx.build.error(pad3), Some("err_bool_undecided"));
    let text = s.cx.build.error_text(s.lang, pad3).unwrap();
    assert!(
        text.contains("Pad.1\\Side.") && text.contains("Pad.3\\Side."),
        "{text}"
    );
    assert!(close(volume(&s), before, 1e-12), "Pad.2 is kept");
    // A feature after the failed one is not updated (the update stops at the
    // first failure): no failure of its own, the solid stays
    // the last good one.
    sketch(&mut s, on_plane("xy plane"), |p| {
        rect_z(p, 20.0, 0.0, 30.0, 10.0, 0.0)
    });
    let pad4 = extrude(&mut s, "pad", &[("f_length", length(10.0))]);
    assert_eq!(s.cx.build.error(pad4), None);
    assert!(s.cx.build.not_updated.contains(&pad4));
    assert!(close(volume(&s), before, 1e-12));
}

// ---- limits --------------------------------------------------------------------

/// A body with two arms over the xy plane: z in [10, 15] and [25, 30], over
/// x in [0, 40], y in [0, 10], joined by a wall at x in [40, 45]. Volume 5000.
fn two_arms() -> Session {
    let mut s = Session::new();
    sketch(&mut s, on_plane("zx plane"), |p| {
        let w = |x: f64, z: f64| DVec3::new(x, 0.0, z);
        poly(
            p,
            &[
                w(0.0, 10.0),
                w(0.0, 15.0),
                w(40.0, 15.0),
                w(40.0, 25.0),
                w(0.0, 25.0),
                w(0.0, 30.0),
                w(45.0, 30.0),
                w(45.0, 10.0),
            ],
        )
    });
    extrude(&mut s, "pad", &[("f_length", length(10.0))]);
    assert!(close(volume(&s), 5000.0, 1e-9));
    s
}

/// The rectangle [5, 30] x [2, 8] on the xy plane, selected.
fn under_the_arms(s: &mut Session) -> FeatureId {
    sketch(s, on_plane("xy plane"), |p| {
        rect_z(p, 5.0, 2.0, 30.0, 8.0, 0.0)
    })
}

#[test]
fn up_to_next_and_up_to_last_differ_on_a_stepped_body() {
    let mut s = two_arms();
    under_the_arms(&mut s);
    extrude(&mut s, "pad", &[("f_type", ty(LimitType::UpToNext))]);
    assert!(close(volume(&s), 5000.0 + 25.0 * 6.0 * 10.0, 1e-9));
    s.run("undo");

    under_the_arms(&mut s);
    extrude(&mut s, "pad", &[("f_type", ty(LimitType::UpToLast))]);
    assert!(close(volume(&s), 5000.0 + 25.0 * 6.0 * 20.0, 1e-9));

    let mut s = two_arms();
    under_the_arms(&mut s);
    let pocket = extrude(
        &mut s,
        "pocket",
        &[
            ("f_type", ty(LimitType::UpToNext)),
            ("f_reversed", FieldValue::Bool(true)),
        ],
    );
    assert!(close(volume(&s), 5000.0 - 25.0 * 6.0 * 5.0, 1e-9));
    // Up to last through both arms; the change is one edit of the pocket.
    s.activate(pocket);
    s.set_field("f_type", ty(LimitType::UpToLast));
    s.ok();
    assert!(close(volume(&s), 5000.0 - 25.0 * 6.0 * 10.0, 1e-9));
    assert!(s.cx.build.errors.is_empty());
}

#[test]
fn a_limit_that_is_not_reached_is_refused() {
    let mut s = two_arms();
    under_the_arms(&mut s);
    // A pocket goes down from xy by default: there is nothing below.
    assert!(s.run("pocket"));
    s.set_field("f_type", ty(LimitType::UpToNext));
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, Some("err_limit_unreachable"));
    assert_eq!(s.active_id(), Some("pocket"), "the dialog stays open");
    // Up to plane without a plane yet.
    s.set_field("f_type", ty(LimitType::UpToPlane));
    assert_eq!(s.prompt(), "Select a plane or a planar face as the limit");
    s.ok();
    assert_eq!(s.error, Some("err_limit_missing"));
    // A plane behind the profile.
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.click(id_of(&s, "xy plane"), false);
    s.ok();
    assert_eq!(s.error, Some("err_limit_behind"));
    // A plane parallel to the direction.
    s.click(id_of(&s, "yz plane"), false);
    s.ok();
    assert_eq!(s.error, Some("err_limit_parallel"));
    s.cancel();
}

#[test]
fn second_limits_up_to_next_fill_the_gap_between_the_arms() {
    let mut s = two_arms();
    // A plane at z = 20, in the gap.
    let mid = Plane {
        origin: DVec3::new(0.0, 0.0, 20.0),
        x: DVec3::X,
        y: DVec3::Y,
    };
    s.cx.doc.checkpoint();
    s.cx.doc.add("Plane", FeatureKind::Plane(mid));
    s.refresh();
    sketch(&mut s, on_plane("Plane.1"), |p| {
        rect_z(p, 5.0, 2.0, 30.0, 8.0, 20.0)
    });
    assert!(s.run("pad"));
    s.set_field("f_type", ty(LimitType::UpToNext));
    let names: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert_eq!(
        names,
        [
            "f_type",
            "f_offset",
            "f_profile",
            "f_reversed",
            "f_direction",
            "f_type2",
            "f_length2",
            "f_extrude_thick",
            // Behind the closed More section.
            "f_more",
            "f_extrude_draft",
            "f_extrude_begin",
            "f_profile_outlines"
        ],
        "no Length, no Mirrored for Up to next"
    );
    s.set_field("f_type2", ty(LimitType::UpToNext));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), 5000.0 + 25.0 * 6.0 * 10.0, 1e-9));
    assert_eq!(body(&s).solid.lumps.len(), 1);
}

#[test]
fn up_to_an_inclined_plane_is_exact() {
    let a: f64 = 0.2;
    let mut s = Session::new();
    let inclined = Plane {
        origin: DVec3::new(0.0, 0.0, 20.0),
        x: DVec3::X,
        y: DVec3::new(0.0, a.cos(), a.sin()),
    };
    s.cx.doc.checkpoint();
    s.cx.doc.add("Plane", FeatureKind::Plane(inclined));
    s.refresh();
    sketch(&mut s, on_plane("xy plane"), |p| {
        rect_z(p, 0.0, 0.0, 10.0, 10.0, 0.0)
    });
    assert!(s.run("pad"));
    s.set_field("f_type", ty(LimitType::UpToPlane));
    s.click(id_of(&s, "Plane.1"), false);
    let limit = s
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_limit")
        .unwrap();
    assert_eq!(
        limit.value,
        FieldValue::Slot {
            filled: Some(Pick::Feature(id_of(&s, "Plane.1"))),
            active: true
        }
    );
    assert!(s.preview.is_some());
    s.ok();
    let pad = last(&s);
    // z = 20 + y tan(a) over the square.
    assert!(close(volume(&s), 2000.0 + 500.0 * a.tan(), 1e-9));
    let top = face_of(&s, pad, Role::EndCap, Some(1), 0).expect("the cap on the plane");
    let n = body(&s).solid.faces[top].plane().unwrap().normal();
    assert!(n.abs_diff_eq(inclined.normal(), 1e-12));
    // An offset moves the limit along the extrusion.
    s.activate(pad);
    s.set_field("f_offset", length(5.0));
    s.ok();
    assert!(close(volume(&s), 2500.0 + 500.0 * a.tan(), 1e-9));
}

#[test]
fn up_to_surface_and_plane_take_planar_faces() {
    let mut s = two_arms();
    under_the_arms(&mut s);
    assert!(s.run("pad"));
    s.set_field("f_type", ty(LimitType::UpToSurface));
    // The top of the upper arm (z = 30): the Side of the profile line at z = 30.
    let shape = body(&s);
    let top = (0..shape.faces.len())
        .find(|&f| {
            shape.solid.faces[f]
                .plane()
                .is_some_and(|p| (p.origin.z - 30.0).abs() < 1e-9 && p.normal().z > 0.99)
        })
        .unwrap();
    let pad1 = id_of(&s, "Pad.1");
    s.click_sub(pad1, SubRef::Face(top), false);
    s.set_field("f_offset", length(-2.0));
    s.ok();
    assert_eq!(s.error, None);
    // Up to z = 28: 28 high, of which 5 + 3 were already material.
    assert!(close(
        volume(&s),
        5000.0 + 25.0 * 6.0 * (28.0 - 5.0 - 3.0),
        1e-9
    ));
    // The limit face is referenced by name: it survives a change of Pad.1.
    let pad2 = last(&s);
    let Some(FeatureKind::Pad(p)) = s.cx.doc.feature(pad2).map(|f| f.kind.clone()) else {
        unreachable!()
    };
    assert!(matches!(p.first.target, Some(Support::Face(_))));
    assert_eq!(
        s.cx.doc.users_of(pad1),
        vec![pad2],
        "deleting Pad.1 deletes it"
    );
}

// ---- naming through booleans ----------------------------------------------------

#[test]
fn the_top_face_keeps_its_name_when_a_pocket_cuts_a_hole_in_it() {
    let mut s = plate(20.0);
    let pad1 = id_of(&s, "Pad.1");
    let top_name = FaceName {
        feature: pad1,
        role: Role::EndCap,
        element: ElementId(1),
        piece: 0,
        instance: None,
        seen: None,
    };
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        vec![circle(p, DVec3::new(10.0, 10.0, 20.0), 3.0)]
    });
    let pocket = extrude(&mut s, "pocket", &[("f_type", ty(LimitType::UpToLast))]);
    assert!(body(&s).resolve(&SubName::Face(top_name)).is_ok());
    // A sketch on the top (now with a hole) and a boss on it.
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, 25.0, 5.0, 35.0, 15.0, 20.0)
    });
    let sketch3 = last(&s);
    assert_eq!(
        s.cx.doc.sketch(sketch3).unwrap().support,
        Support::Face(top_name)
    );
    let boss = extrude(&mut s, "pad", &[("f_length", length(5.0))]);
    let z = |s: &Session| {
        let f = face_of(s, boss, Role::EndCap, None, 0).unwrap();
        body(s).solid.faces[f].plane().unwrap().origin.z
    };
    assert_eq!(z(&s), 25.0);
    // Edit the pocket (bigger, elsewhere, blind): the boss stays on the top.
    s.cx.doc.checkpoint();
    let sk = s.cx.doc.sketch_mut(id_of(&s, "Sketch.2")).unwrap();
    sk.elements[0].curve = SketchEntity::Circle {
        center: DVec2::new(8.0, 12.0),
        radius: 5.0,
    };
    if let Some(FeatureKind::Pocket(p)) = s.cx.doc.feature_mut(pocket).map(|f| &mut f.kind) {
        p.first.kind = LimitType::Dimension;
        p.first.length = 4.0;
    }
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(z(&s), 25.0);
}

#[test]
fn a_sketch_on_a_pocket_floor_follows_the_pad_and_the_depth() {
    let mut s = plate(20.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, 10.0, 5.0, 30.0, 15.0, 20.0)
    });
    let pocket = extrude(&mut s, "pocket", &[("f_length", length(5.0))]);
    sketch(&mut s, on_face("Pocket.1", Role::EndCap, None), |p| {
        vec![circle(p, DVec3::new(20.0, 10.0, 15.0), 2.0)]
    });
    let boss = extrude(&mut s, "pad", &[("f_length", length(2.0))]);
    let z = |s: &Session| {
        let f = face_of(s, boss, Role::EndCap, None, 0).unwrap();
        body(s).solid.faces[f].plane().unwrap().origin.z
    };
    assert_eq!(z(&s), 17.0);
    // Pad.1 30 high: the floor moves up.
    s.activate(id_of(&s, "Pad.1"));
    s.set_field("f_length", length(30.0));
    s.ok();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(z(&s), 27.0);
    // The pocket 8 deep: the floor moves down.
    s.activate(pocket);
    s.set_field("f_length", length(8.0));
    s.ok();
    assert_eq!(z(&s), 24.0);
    // Undo and redo follow.
    s.run("undo");
    assert_eq!(z(&s), 27.0);
    s.run("redo");
    assert_eq!(z(&s), 24.0);
    assert_eq!(kangal_kernel::check_solid(&body(&s).solid), Ok(()));
}

/// Pad.1 40 x 20 x 10 cut in two by a through slot at x in [x0, x0 + 4].
fn split_plate(s: &mut Session, x0: f64) {
    sketch(s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, x0, -5.0, x0 + 4.0, 25.0, 10.0)
    });
    extrude(s, "pocket", &[("f_type", ty(LimitType::UpToLast))]);
}

#[test]
fn a_face_split_in_two_keeps_resolvable_names() {
    let mut s = plate(10.0);
    split_plate(&mut s, 18.0);
    let pad1 = id_of(&s, "Pad.1");
    assert_eq!(body(&s).solid.lumps.len(), 2);
    let left = face_of(&s, pad1, Role::EndCap, None, 0).unwrap();
    let right = face_of(&s, pad1, Role::EndCap, None, 1).unwrap();
    let x = |s: &Session, f: usize| crate::body::face_center(&body(s).solid, f).x;
    assert!(
        x(&s, left) < 18.0 && x(&s, right) > 22.0,
        "pieces in x order"
    );
    for f in [left, right] {
        let name = body(&s).face_name(f);
        assert_eq!(body(&s).resolve(&name), Ok(SubRef::Face(f)));
    }
    // A sketch on the right piece and a boss on it.
    s.click_empty();
    s.run("sketch");
    s.click_sub(pad1, SubRef::Face(right), false);
    let sk = s.cx.active_sketch.unwrap();
    let plane = s.cx.sketch_plane(sk).unwrap();
    for c in rect_z(&plane, 30.0, 5.0, 35.0, 15.0, 10.0) {
        s.cx.doc.sketch_mut(sk).unwrap().add(c);
    }
    s.run("exit_sketch");
    let boss = extrude(&mut s, "pad", &[("f_length", length(3.0))]);
    // Move the slot: the right piece is still the right piece.
    s.cx.doc.checkpoint();
    let slot = id_of(&s, "Sketch.2");
    let plane2 = s.cx.sketch_plane(slot).unwrap();
    let moved = rect_z(&plane2, 12.0, -5.0, 16.0, 25.0, 10.0);
    let sk2 = s.cx.doc.sketch_mut(slot).unwrap();
    assert_eq!(sk2.elements.len(), 4);
    for (e, c) in sk2.elements.iter_mut().zip(moved) {
        e.curve = c;
    }
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let f = face_of(&s, boss, Role::EndCap, None, 0).unwrap();
    assert!(crate::body::face_center(&body(&s).solid, f).x > 29.0);
    assert_eq!(
        crate::body::face_center(&body(&s).solid, f).z,
        13.0,
        "the boss is still on the top"
    );
}

#[test]
fn names_through_booleans_are_deterministic_and_survive_save_and_open() {
    let mut s = plate(10.0);
    split_plate(&mut s, 18.0);
    let pad1 = id_of(&s, "Pad.1");
    let right = face_of(&s, pad1, Role::EndCap, None, 1).unwrap();
    s.click_empty();
    s.run("sketch");
    s.click_sub(pad1, SubRef::Face(right), false);
    let sk = s.cx.active_sketch.unwrap();
    let plane = s.cx.sketch_plane(sk).unwrap();
    for c in rect_z(&plane, 30.0, 5.0, 35.0, 15.0, 10.0) {
        s.cx.doc.sketch_mut(sk).unwrap().add(c);
    }
    s.run("exit_sketch");
    extrude(&mut s, "pad", &[("f_length", length(3.0))]);
    let text = s.document_text();
    assert!(
        text.contains("\"piece\": 1"),
        "the split face's name is stored"
    );
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.build.errors.is_empty(), "{:?}", t.cx.build.errors);
    assert_eq!(body(&t).faces, body(&s).faces);
    assert!(close(volume(&t), volume(&s), 1e-12));
    let again = crate::build::build(&s.cx.doc);
    assert_eq!(again.shapes[0].faces, body(&s).faces);
}

#[test]
fn every_face_edge_and_vertex_of_a_pocketed_plate_has_a_unique_name() {
    let mut s = plate(20.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, 10.0, 5.0, 30.0, 15.0, 20.0)
    });
    extrude(&mut s, "pocket", &[("f_length", length(5.0))]);
    let shape = body(&s);
    let subs = (0..shape.solid.faces.len())
        .map(SubRef::Face)
        .chain((0..shape.solid.edges.len()).map(SubRef::Edge))
        .chain((0..shape.solid.vertices.len()).map(SubRef::Vertex));
    for sub in subs {
        assert_eq!(shape.resolve(&shape.name_of(sub)), Ok(sub));
    }
}

// ---- Pocket as a command ----------------------------------------------------------

#[test]
fn pocket_both_flows_preview_definition_and_reverse() {
    let mut s = plate(20.0);
    let sk = sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, 10.0, 5.0, 30.0, 15.0, 20.0)
    });
    // Command first, with nothing selected: the dialog opens and asks.
    s.click_empty();
    assert!(s.run("pocket"));
    assert_eq!(s.prompt(), "Select a sketch as the profile");
    assert!(s.dialog().is_some());
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, Some("err_no_profile"));
    s.click(sk, false);
    assert_eq!(s.prompt(), "Define the pocket, then click OK");
    let preview = s.preview.as_ref().expect("the tool is previewed");
    let (lo, hi) = preview.bounds().unwrap();
    assert!(
        (lo.z - 10.0).abs() < 1e-9 && (hi.z - 20.0).abs() < 1e-9,
        "into the material"
    );
    s.ok();
    let pocket = id_of(&s, "Pocket.1");
    assert!(close(volume(&s), 16000.0 - 2000.0, 1e-9));
    assert!(
        s.cx.doc.feature(sk).unwrap().hidden,
        "the profile is hidden"
    );
    let rows: Vec<_> =
        s.cx.doc
            .tree()
            .iter()
            .map(|&(id, d)| (s.cx.doc.feature(id).unwrap().name.clone(), d))
            .collect();
    assert_eq!(
        rows[rows.len() - 2..],
        [("Pocket.1".into(), 2), ("Sketch.2".into(), 3)]
    );

    // Definition: double-click, change, reverse (out of the material).
    s.activate(pocket);
    assert_eq!(s.active_id(), Some("pocket"));
    assert_eq!(s.editing(), Some(pocket));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.cx.build.error(pocket), Some("warn_removes_nothing"));
    assert!(close(volume(&s), 16000.0, 1e-9), "nothing to remove above");
    s.run("undo");
    assert!(close(volume(&s), 14000.0, 1e-9));

    // Selection first: the selected sketch fills the profile box.
    s.click(sk, false);
    assert!(s.run("pocket"));
    assert_eq!(s.prompt(), "Define the pocket, then click OK");
    s.cancel();
}

#[test]
fn selecting_a_feature_highlights_its_faces_and_a_face_click_selects_its_owner() {
    let mut s = plate(20.0);
    sketch(&mut s, on_face("Pad.1", Role::EndCap, None), |p| {
        rect_z(p, 10.0, 5.0, 30.0, 15.0, 20.0)
    });
    let pocket = extrude(&mut s, "pocket", &[("f_length", length(5.0))]);
    s.click(pocket, false);
    let faces = s.cx.highlighted_faces(body(&s));
    assert_eq!(faces, body(&s).faces_of(pocket));
    assert_eq!(faces.len(), 5, "four walls and the floor");
    // Clicking a wall selects that face, and the tree shows Pocket.1.
    let pad1 = id_of(&s, "Pad.1");
    let wall = faces[0];
    s.click_sub(pad1, SubRef::Face(wall), false);
    assert!(s.cx.involves(pocket));
    assert!(!s.cx.involves(pad1));
    assert_eq!(s.cx.selected_on(body(&s)), vec![SubRef::Face(wall)]);
    // Hide / Show of a pad hides the body.
    s.click(pad1, false);
    s.run("hide_show");
    assert!(s.cx.doc.feature(id_of(&s, "PartBody")).unwrap().hidden);
}
