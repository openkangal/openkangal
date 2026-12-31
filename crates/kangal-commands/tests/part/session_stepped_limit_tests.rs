// SPDX-License-Identifier: AGPL-3.0-or-later
//! Up to next on several faces (docs/design/up-to-limits.md §5): a pad onto a stepped
//! floor and a pocket through a stepped underside, each ray stopped by the face it
//! meets first; an overhang the region partly beside the faces is still refused; Limit
//! boxes refuse picks they cannot take, in words. Driven through the session like a
//! user.

use crate::command::FieldValue;
use crate::commands::LIMIT_TYPES;
use crate::doc::{FeatureId, LimitType};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec3;
use kangal_kernel::geom::Plane;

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

fn sketch(
    s: &mut Session,
    on: FeatureId,
    curves: impl Fn(&Plane) -> Vec<SketchEntity>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(on, false);
    let id = s.cx.active_sketch.expect("the support was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    for c in curves(&plane) {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
    assert!(s.run("exit_sketch"));
    id
}

/// The rectangle [x0, x1] x [y0, y1] of world points at height z.
fn rect(p: &Plane, x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> Vec<SketchEntity> {
    let q = [
        DVec3::new(x0, y0, z),
        DVec3::new(x1, y0, z),
        DVec3::new(x1, y1, z),
        DVec3::new(x0, y1, z),
    ]
    .map(|w| p.project(w));
    (0..4)
        .map(|i| SketchEntity::Line {
            a: q[i],
            b: q[(i + 1) % 4],
        })
        .collect()
}

fn ty(kind: LimitType) -> FieldValue {
    FieldValue::Choice {
        options: LIMIT_TYPES,
        selected: LimitType::ALL.iter().position(|k| *k == kind).unwrap(),
    }
}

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

fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

/// A stepped base: 60 x 40 x 10 with a step 30 x 40 x 10 on its left half
/// (top at z = 20 for x < 30, z = 10 for x > 30), and a plane 40 above xy.
/// Returns the session and the plane.
fn stepped_base() -> (Session, FeatureId) {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, xy, |p| rect(p, 0.0, 0.0, 60.0, 40.0, 0.0));
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(10.0))]);
    sketch(&mut s, xy, |p| rect(p, 0.0, 0.0, 30.0, 40.0, 0.0));
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(20.0))]);
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(40.0));
    s.ok();
    assert_eq!(s.error, None);
    let plane = last(&s);
    (s, plane)
}

#[test]
fn a_pad_up_to_next_fills_down_onto_both_steps() {
    let (mut s, plane) = stepped_base();
    let base = volume(&s);
    assert!(close(base, 60.0 * 40.0 * 10.0 + 30.0 * 40.0 * 10.0));
    // A block 20 x 10 straddling the step, padded down from z = 40: each
    // ray stops on the step it meets first (20 down onto the high step,
    // 30 onto the low one).
    sketch(&mut s, plane, |p| rect(p, 20.0, 15.0, 40.0, 25.0, 40.0));
    let pad = extrude(
        &mut s,
        "pad",
        &[
            ("f_type", ty(LimitType::UpToNext)),
            ("f_reversed", FieldValue::Bool(true)),
        ],
    );
    let added = 10.0 * 10.0 * 20.0 + 10.0 * 10.0 * 30.0;
    let made = volume(&s);
    assert!(close(made - base, added), "{} vs {added}", made - base);

    // Undo / redo, save and open.
    assert!(s.run("undo"));
    assert!(close(volume(&s), base));
    assert!(s.run("redo"));
    assert!(close(volume(&s), made));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(close(volume(&t), made));

    // Redefined with a wider profile that still lands on both steps.
    s.activate(pad);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), made));
}

#[test]
fn a_pocket_up_to_next_leaves_through_a_stepped_underside() {
    // The same stepped block upside down: a slab 60 x 40 from z = 0 to 20
    // with a step 30 x 40 under its right half removed (its underside at
    // z = 0 for x < 30, z = 10 for x > 30). A pocket from the top face down
    // goes through, each ray to where it leaves the material.
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, xy, |p| rect(p, 0.0, 0.0, 60.0, 40.0, 0.0));
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(20.0))]);
    sketch(&mut s, xy, |p| rect(p, 30.0, -5.0, 65.0, 45.0, 0.0));
    extrude(
        &mut s,
        "pocket",
        &[
            ("f_length", FieldValue::Length(10.0)),
            ("f_reversed", FieldValue::Bool(true)),
        ],
    );
    let base = volume(&s);
    assert!(close(base, 60.0 * 40.0 * 20.0 - 30.0 * 40.0 * 10.0));
    let top = s.cx.build.shapes[0]
        .solid
        .faces
        .iter()
        .position(|f| {
            f.plane()
                .is_some_and(|p| (p.origin.z - 20.0).abs() < 1e-9 && p.normal().z.abs() > 0.99)
        })
        .expect("the top face");
    let body = s.cx.build.shapes[0].feature;
    s.click_empty();
    assert!(s.run("sketch"));
    s.click_sub(body, SubRef::Face(top), false);
    let id = s.cx.active_sketch.expect("the top face was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    for c in rect(&plane, 20.0, 15.0, 40.0, 25.0, 20.0) {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
    assert!(s.run("exit_sketch"));
    extrude(&mut s, "pocket", &[("f_type", ty(LimitType::UpToNext))]);
    let removed = 10.0 * 10.0 * 20.0 + 10.0 * 10.0 * 10.0;
    assert!(close(base - volume(&s), removed), "{}", base - volume(&s));
}

#[test]
fn a_pad_partly_beside_the_faces_is_still_refused() {
    // A table: a plate 60 x 40 x 5 at z = 20..25 on a leg 10 x 40 at the
    // left (x 0..10), z 0..20. A pad up from below the plate, beside the
    // leg and reaching past the plate's right edge, would end partly on the
    // plate's underside and partly beyond it: open, refused as before.
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, xy, |p| rect(p, 0.0, 0.0, 10.0, 40.0, 0.0));
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(25.0))]);
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(20.0));
    s.ok();
    let deck = last(&s);
    sketch(&mut s, deck, |p| rect(p, 0.0, 0.0, 60.0, 40.0, 20.0));
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(5.0))]);
    let before = volume(&s);
    sketch(&mut s, xy, |p| rect(p, 40.0, 10.0, 70.0, 30.0, 0.0));
    assert!(s.run("pad"));
    s.set_field("f_type", ty(LimitType::UpToNext));
    s.ok();
    assert!(s.error.is_some(), "refused");
    assert_eq!(s.active_id(), Some("pad"), "the dialog stays open");
    s.cancel();
    assert!(close(volume(&s), before));
}

#[test]
fn a_limit_box_refuses_an_edge_in_words() {
    let (mut s, plane) = stepped_base();
    sketch(&mut s, plane, |p| rect(p, 20.0, 15.0, 40.0, 25.0, 40.0));
    assert!(s.run("pad"));
    s.set_field("f_type", ty(LimitType::UpToPlane));
    s.set_field(
        "f_limit",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    // An edge of the body: not a plane.
    let body = s.cx.build.shapes[0].feature;
    s.click_sub(body, SubRef::Edge(0), false);
    s.ok();
    assert_eq!(s.error, Some("err_limit_plane_kind"));
    assert_eq!(s.active_id(), Some("pad"));
    // A plane is taken.
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
}
