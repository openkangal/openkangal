// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies out of a solid, driven through the session like a user
//! (docs/design/composites.md, "Out of a solid").

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::steps::*;

/// A wedge in the first body, 200 (x) by 100 (z) and from 1 (y) down to nothing;
/// a second body in work; the Layup dialog open on the flat side of the wedge,
/// 0 degrees along x, laying out of a solid.
fn dialog(s: &mut Session) -> FeatureId {
    let corners = [(0.0, 0.0), (200.0, 0.0), (0.0, 1.0), (0.0, 0.0)];
    let outline = run_of_lines(&corners.map(|(x, y)| v(x, y)));
    let profile = sketch_on(s, "xy plane", &outline);
    s.click(profile, false);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(100.0));
    let wedge = ok(s);
    assert!(s.run("insert_body"));
    let line = run_of_lines(&[v(0.0, 0.0), v(200.0, 0.0)]);
    let wide = wall(s, "xy plane", &line, 100.0);
    assert!(s.run("cmp_layup"));
    s.click(wide, false);
    let across = id_of(s, "yz plane");
    s.click(across, false);
    s.set_field("f_layup_by", choice(3));
    wedge
}

/// Fills `wedge`; the surface may face either way.
fn fill(s: &mut Session, wedge: FeatureId) {
    into_box(s, "f_layup_from");
    s.click(wedge, false);
    s.set_field_text("f_layup_order", "[0/90]");
    assert_eq!(s.error, None);
    if s.field_text("f_layup_fills").is_empty() {
        s.set_field("f_layup_flip", FieldValue::Bool(true));
    }
}

fn volume(s: &Session, id: FeatureId) -> f64 {
    let solid = &s.cx.build.shape(id).expect("a result").solid;
    kangal_kernel::tess::tessellate(solid).volume()
}

#[test]
fn a_wedge_becomes_plies() {
    let mut s = Session::new();
    let wedge = dialog(&mut s);
    refused(&mut s, "err_layup_no_solid");
    fill(&mut s, wedge);
    // 1 mm in plies of 0.125, whose middles count.
    let rows = s.sheet("f_layup_found").rows;
    assert_eq!(rows.len(), 8);
    assert!(s.field_text("f_layup_fills").starts_with("8 plies"));
    // 1 in 200 is flatter than 1 in 20.
    assert!(!s.field_text("f_layup_findings").contains("as close as"));
    let id = ok(&mut s);
    assert!((volume(&s, id) - 10_000.0).abs() < 1.0);
    let again = round_trip(&mut s, id);
    let kind = |s: &Session| match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Layup(x) => x.clone(),
        other => panic!("no layup: {other:?}"),
    };
    assert_eq!(kind(&again), kind(&s));

    // The plies follow the solid.
    s.activate(wedge);
    s.set_field("f_length", FieldValue::Length(50.0));
    ok(&mut s);
    assert!((volume(&s, id) - 5_000.0).abs() < 1.0);
}

#[test]
fn small_plies_are_told_and_the_core_is_a_body() {
    let mut s = Session::new();
    let wedge = dialog(&mut s);
    fill(&mut s, wedge);
    // The last two are 37.5 and 12.5 long and 100 wide.
    s.set_field("f_layup_smallest", FieldValue::Length(30.0));
    assert_eq!(s.sheet("f_layup_found").rows.len(), 6);
    let told = s.field_text("f_layup_findings");
    assert!(told.starts_with("2 pieces smaller"), "{told}");

    s.set_field("f_layup_smallest", FieldValue::Length(10.0));
    s.set_field("f_layup_core", FieldValue::Bool(true));
    s.set_field("f_layup_core_under", whole_number(2));
    s.set_field("f_layup_core_least", FieldValue::Length(0.25));
    s.set_field("f_layup_core_body", FieldValue::Bool(true));
    assert_eq!(s.error, None);
    assert!(s.field_text("f_layup_fills").contains("core"));
    let id = ok(&mut s);
    // From where the wedge is 0.5 high, x = 100, to 1: on average 0.5 over the
    // two plies of 0.125.
    assert!((volume(&s, id) - 100.0 * 100.0 * 0.5).abs() < 1.0);
}

#[test]
fn a_body_is_not_filled_with_itself() {
    let mut s = Session::new();
    dialog(&mut s);
    into_box(&mut s, "f_layup_from");
    let own = s.cx.doc.in_work_body().expect("a body in work");
    s.click(own, false);
    assert!(s.field_text("f_layup_note").contains("another one"));
}
