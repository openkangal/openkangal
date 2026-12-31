// SPDX-License-Identifier: AGPL-3.0-or-later
//! Slot (docs/design/rib_slot.md), driven through the session like a user:
//! a curved half-round groove cut into a block, a straight groove carried
//! out of the block by Merge ends, a rib along an edge of the block, the
//! refusals in words, save / open and a mirror of a slot. The Rib Definition dialog is shared: its tests are in
//! session_rib_tests.rs.

use super::rib_tests::{
    circle, close, last, line, rect, row, sketch, sweep, sweep_pulled, v, volume, XY, YZ, ZX,
};
use crate::command::{FieldValue, SelFilter};
use crate::doc::{FeatureId, FeatureKind, Slot};
use crate::naming::Role;
use crate::reference::FramePart;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec3;
use std::f64::consts::PI;

/// A 60 x 40 x 20 block (x 0..60, y `y0`..`y0` + 40, z 0..20). Volume
/// 48000.
fn block(y0: f64) -> Session {
    let mut s = Session::new();
    sketch(&mut s, XY, &rect(v(0.0, y0), v(60.0, y0 + 40.0)));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 48000.0);
    s
}

/// The center curve of the curved groove in the xy plane: in from the
/// front (y = -10) at x = 50, a half turn of radius 20 about (30, 0)
/// through the block, out again at x = 10.
fn horseshoe() -> Vec<SketchEntity> {
    vec![
        line(v(50.0, -10.0), v(50.0, 0.0)),
        SketchEntity::Arc {
            center: v(30.0, 0.0),
            start: v(50.0, 0.0),
            end: v(10.0, 0.0),
        },
        line(v(10.0, 0.0), v(10.0, -10.0)),
    ]
}

/// The half disc of radius 5 in the block times the half turn of radius
/// 20 (Pappus: the half disc's centroid is at radius 20).
const GROOVE: f64 = (PI * 25.0 / 2.0) * (PI * 20.0);

fn data(s: &Session, id: FeatureId) -> Slot {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Slot(x) => x.clone(),
        k => panic!("not a slot: {k:?}"),
    }
}

/// The block with the curved groove cut into its bottom face: a circle
/// of radius 5 on the zx plane (y = 0) at x = 50, where the center curve
/// crosses that plane.
fn grooved_block() -> (Session, FeatureId) {
    let mut s = block(0.0);
    let center = sketch(&mut s, XY, &horseshoe());
    // In the zx plane u is z and v is x.
    sketch(&mut s, ZX, &[circle(0.0, 50.0, 5.0)]);
    let id = sweep(&mut s, "slot", center, &[]);
    (s, id)
}

#[test]
fn the_slot_dialog_opens_empty_and_waits_for_a_profile() {
    let mut s = block(0.0);
    s.click_empty();
    assert!(s.run("slot"));
    assert_eq!(s.active_id(), Some("slot"));
    assert_eq!(s.error, None);
    assert_eq!(s.request().pick, Some(SelFilter::Profile));
    assert_eq!(
        s.prompt(),
        "Select the slot's profile: a sketch, a planar face or a planar curve"
    );
    assert_eq!(
        row(&s, "f_slot_profile"),
        Some(FieldValue::Slot {
            filled: None,
            active: true
        })
    );
    assert_eq!(row(&s, "f_slot_merge_ends"), Some(FieldValue::Bool(false)));
    s.ok();
    assert_eq!(s.error, Some("err_rib_no_profile"));
    assert_eq!(s.active_id(), Some("slot"));
    s.cancel();
}

#[test]
fn a_slot_cuts_a_curved_groove_in_a_block() {
    let (s, id) = grooved_block();
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "Slot.1");
    assert_eq!(s.cx.build.error(id), None);
    // Only the half turn is in the block: the straight ends are in front.
    close(volume(&s), 48000.0 - GROOVE);
    // The groove's face carries the slot's name.
    let faces = &s.cx.build.shapes[0].faces;
    assert!(
        faces
            .iter()
            .any(|f| f.feature == id && f.role == Role::Side),
        "{faces:?}"
    );
}

#[test]
fn merge_ends_carry_a_slot_out_of_the_block() {
    // The block centred on y = 0; a center line on its top face, x from
    // 20 to 40, and a circle of radius 3 moved onto it.
    let mut s = block(-20.0);
    let center = sketch(&mut s, ZX, &[line(v(20.0, 20.0), v(20.0, 40.0))]);
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 3.0)]);
    let id = sweep_pulled(
        &mut s,
        "slot",
        center,
        FramePart::Z,
        &[("f_slot_move_profile", FieldValue::Bool(true))],
    );
    let half = PI * 9.0 / 2.0;
    close(volume(&s), 48000.0 - half * 20.0);
    // Merge ends: the groove runs on until it leaves the block.
    s.activate(id);
    s.set_field("f_slot_merge_ends", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert!(data(&s, id).merge_ends);
    close(volume(&s), 48000.0 - half * 60.0);
}

#[test]
fn a_slot_that_cannot_be_made_is_refused_in_words() {
    // No body: nothing to cut.
    let mut s = Session::new();
    let center = sketch(&mut s, XY, &[line(v(0.0, 0.0), v(20.0, 0.0))]);
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 2.0)]);
    assert!(s.run("slot"));
    s.click(center, false);
    s.ok();
    assert_eq!(s.error, Some("err_slot_no_body"));
    s.cancel();

    // An open profile without Thick Profile: a line across the bottom
    // face, y from 15 to 25.
    let mut s = block(0.0);
    let center = sketch(&mut s, XY, &[line(v(0.0, 20.0), v(60.0, 20.0))]);
    sketch(&mut s, YZ, &[line(v(15.0, 0.0), v(25.0, 0.0))]);
    assert!(s.run("slot"));
    s.click(center, false);
    s.ok();
    assert_eq!(s.error, Some("err_rib_open_profile"));
    let note = s.field_text("f_slot_state");
    assert!(note.contains("not closed"), "{note}");
    // A thick profile cuts a flat-bottomed groove 10 wide and 2 deep.
    s.set_field("f_slot_thick", FieldValue::Bool(true));
    s.set_field("f_slot_neutral", FieldValue::Bool(true));
    s.set_field("f_slot_thickness1", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 48000.0 - 10.0 * 2.0 * 60.0);
    s.cancel();

    // A slot that removes the whole block: the dialog says it and refuses OK,
    // as the update would fail (the class of Pad, Pocket, Hole and Groove),
    // instead of offering it and failing in the tree.
    let mut s = block(0.0);
    let center = sketch(&mut s, XY, &[line(v(-10.0, 20.0), v(70.0, 20.0))]);
    sketch(&mut s, YZ, &rect(v(-10.0, -10.0), v(50.0, 30.0)));
    let count = s.cx.doc.state.features.len();
    assert!(s.run("slot"));
    s.click(center, false);
    s.ok();
    assert_eq!(s.error, Some("err_slot_empty"));
    assert_eq!(
        s.field_text("f_slot_state"),
        "The slot removes the whole solid"
    );
    assert_eq!(s.active_id(), Some("slot"), "the dialog stays");
    s.cancel();
    assert_eq!(s.cx.doc.state.features.len(), count);
    close(volume(&s), 48000.0);
}

#[test]
fn undo_redo_save_open_and_redefine_a_slot() {
    let (mut s, id) = grooved_block();
    let cut = 48000.0 - GROOVE;
    assert!(s.run("undo"));
    close(volume(&s), 48000.0);
    assert!(s.run("redo"));
    close(volume(&s), cut);
    // Save and open: the same slot, the same face names.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(data(&t, id), data(&s, id));
    close(volume(&t), cut);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);
    // Redefine: the dialog holds the boxes.
    s.activate(id);
    assert_eq!(s.active_id(), Some("slot"));
    assert!(matches!(
        row(&s, "f_slot_center"),
        Some(FieldValue::Slot {
            filled: Some(_),
            ..
        })
    ));
    s.cancel();
    assert_eq!(s.cx.build.error(id), None);
}

#[test]
fn a_mirror_copies_a_slot() {
    // A straight half-round groove along the bottom face at y = 10 in a
    // block centred on y = 0, mirrored about the zx plane.
    let mut s = block(-20.0);
    let center = sketch(&mut s, XY, &[line(v(0.0, 10.0), v(60.0, 10.0))]);
    sketch(&mut s, YZ, &[circle(10.0, 0.0, 3.0)]);
    let id = sweep(&mut s, "slot", center, &[]);
    let groove = PI * 9.0 / 2.0 * 60.0;
    close(volume(&s), 48000.0 - groove);
    s.click(id, false);
    assert!(s.run("part_mirror"));
    let zx = s.cx.doc.state.features[ZX].id;
    s.click(zx, false);
    s.ok();
    assert_eq!(s.error, None, "the mirror of the slot was refused");
    close(volume(&s), 48000.0 - 2.0 * groove);
}

/// A whole part: the grooved block with a round boss
/// on top (radius 5 about (30, 32), up to z = 30) and a rib round the rim
/// of the boss: the rim edge is the (closed, 3D) center curve, a circle of
/// radius 1.5 moved onto it is the profile.
fn whole_part() -> Session {
    let (mut s, _) = grooved_block();
    sketch(&mut s, XY, &[circle(30.0, 32.0, 5.0)]);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(30.0));
    s.ok();
    assert_eq!(s.error, None);
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 1.5)]);
    assert!(s.run("rib"));
    let rim = rim_edge(&s);
    let body = s.cx.build.shapes[0].feature;
    s.click_sub(body, rim, false);
    // The v35 file stores Move profile to path under Keep angle, which the
    // dialog no longer offers; a saved file keeps it and its shape. The rib is
    // made pulled along z (the same frames round this flat rim), then set to
    // Keep angle as that file has it.
    super::rib_tests::pull(&mut s, "rib", FramePart::Z);
    s.set_field("f_rib_move_profile", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None, "the rib round the rim was refused");
    let rib = last(&s);
    if let Some(FeatureKind::Rib(r)) = s.cx.doc.feature_mut(rib).map(|f| &mut f.kind) {
        r.control = crate::doc::ProfileControl::KeepAngle;
        r.reference = None;
    }
    s.refresh();
    assert!(
        s.cx.build.errors.is_empty(),
        "the rib round the rim was refused"
    );
    assert!(matches!(
        s.cx.doc.feature(last(&s)).unwrap().kind,
        FeatureKind::Rib(_)
    ));
    s
}

/// The circular edge round the top of the boss.
fn rim_edge(s: &Session) -> crate::naming::SubRef {
    let c = DVec3::new(30.0, 32.0, 30.0);
    let solid = &s.cx.build.shapes[0].solid;
    let e = solid
        .edges
        .iter()
        .position(|e| {
            !e.seam
                && [e.t0, (e.t0 + e.t1) / 2.0, e.t1].iter().all(|&t| {
                    (e.eval(t).distance(c) - 5.0).abs() < 1e-9 && (e.eval(t).z - 30.0).abs() < 1e-9
                })
        })
        .expect("the rim of the boss");
    crate::naming::SubRef::Edge(e)
}

/// The boss above the block, and the rib round its rim: the whole ring of
/// the circle (Pappus) less the quarter inside the boss (its centroid
/// 4r / 3pi nearer the axis).
fn boss_and_rib() -> f64 {
    let (r, big) = (1.5, 5.0);
    let ring = PI * r * r * 2.0 * PI * big;
    let quarter = PI * r * r / 4.0 * 2.0 * PI * (big - 4.0 * r / (3.0 * PI));
    PI * 25.0 * 10.0 + ring - quarter
}

#[test]
fn a_rib_round_the_rim_edge_of_a_boss() {
    let s = whole_part();
    close(volume(&s), 48000.0 - GROOVE + boss_and_rib());
    let rib = last(&s);
    let faces = &s.cx.build.shapes[0].faces;
    assert!(
        faces
            .iter()
            .any(|f| f.feature == rib && f.role == Role::Side),
        "{faces:?}"
    );
}

#[test]
fn a_saved_part_keeps_its_slot_and_rib() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    close(volume(&s), 48000.0 - GROOVE + boss_and_rib());
}
