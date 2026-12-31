// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layups beyond the plain ones: where a ply lies by a rule, stacks with names,
//! 0 degrees round an axis, slanted cores, the layup as a file, and every
//! criterion side by side (docs/design/composites.md).

use crate::command::{FieldValue, FileRequest};
use crate::doc::{FeatureId, FeatureKind};
use crate::layup::{Layup, ZeroBy};
use crate::session::Session;
use crate::steps::*;

/// A sheet of 200 (x) by 100 (z) in the zx plane, and the dialog open on it
/// with 0 degrees along x.
fn dialog(s: &mut Session) {
    let line = run_of_lines(&[v(0.0, 0.0), v(200.0, 0.0)]);
    let wide = wall(s, "xy plane", &line, 100.0);
    assert!(s.run("cmp_layup"));
    s.click(wide, false);
    let across = id_of(s, "yz plane");
    s.click(across, false);
}

fn layup(s: &Session, id: FeatureId) -> &Layup {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Layup(x) => x,
        other => panic!("no layup: {other:?}"),
    }
}

fn volume(s: &Session, id: FeatureId) -> f64 {
    let solid = &s.cx.build.shape(id).expect("a result").solid;
    kangal_kernel::tess::tessellate(solid).volume()
}

#[test]
fn a_rule_says_where_a_ply_lies() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field_text("f_layup_laminate", "[0/0]");
    let second = FieldValue::List {
        rows: 2,
        selected: Some(1),
    };
    s.set_field("f_layup_plies", second);
    s.set_field_text("f_layup_rule", "tube(100,0,50; 0,1,0");
    assert_eq!(s.error, Some("err_layup_rule"));
    s.set_field_text("f_layup_rule", "tube(100,0,50; 0,1,0; 30)");
    assert_eq!(s.error, None);
    let id = ok(&mut s);
    // 0.125 mm over all of it, and over a circle of 30.
    let wanted = 0.125 * (20_000.0 + std::f64::consts::PI * 900.0);
    let found = volume(&s, id);
    assert!((found / wanted - 1.0).abs() < 1e-3, "{found} for {wanted}");
    let again = round_trip(&mut s, id);
    assert_eq!(layup(&again, id), layup(&s, id));
}

#[test]
fn a_zone_is_written_with_a_named_stack() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field("f_layup_by", choice(1));
    s.press("f_layup_add_stack");
    s.set_field_text("f_layup_stacks[#0, #0]", "skin");
    s.set_field_text("f_layup_stacks[#0, #1]", "[45/-45]");
    assert_eq!(s.error, None);
    // It cannot be a part of itself.
    s.set_field_text("f_layup_stacks[#0, #1]", "[skin/0]");
    assert_eq!(s.error, Some("err_cmp_written"));
    s.set_field_text("f_layup_zones[#0, #1]", "[skin/0/skin]");
    assert_eq!(s.error, None);
    let id = ok(&mut s);
    near(volume(&s, id), 5.0 * 0.125 * 20_000.0);
}

#[test]
fn zero_degrees_go_round_an_axis_that_is_picked() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field_text("f_layup_laminate", "[0]");
    s.set_field("f_layup_follow", choice(2));
    // The direction there was is no axis.
    refused(&mut s, "err_layup_no_direction");
    s.set_field("f_layup_follow", choice(0));
    let across = id_of(&s, "yz plane");
    s.click(across, false);
    let id = ok(&mut s);
    assert_eq!(layup(&s, id).zero, ZeroBy::Direction);
}

#[test]
fn a_layup_goes_out_as_a_file_and_comes_back() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field_text("f_layup_laminate", "[45/-45/0]");
    s.press("f_layup_save_file");
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = s.cx.file_request.take()
    else {
        panic!("a file is asked for");
    };
    assert_eq!(extension, "json");
    let text = String::from_utf8(bytes).unwrap();
    s.set_field_text("f_layup_laminate", "[90]");
    s.text_file("f_layup_file", "", "{}");
    assert_eq!(s.error, Some("err_layup_file"));
    assert_eq!(s.field_text("f_layup_laminate"), "[90]");
    s.text_file("f_layup_file", "", &text);
    assert_eq!(s.error, None);
    assert_eq!(s.field_text("f_layup_laminate"), "[45/-45/0]");
    let id = ok(&mut s);
    near(volume(&s, id), 3.0 * 0.125 * 20_000.0);
}

#[test]
fn every_criterion_stands_beside_the_chosen_one() {
    let mut s = Session::new();
    assert!(s.run("cmp_calculator"));
    s.set_field_text("f_layup_laminate", "[0]");
    let rows = s.list_rows("f_cmp_every");
    assert_eq!(rows.len(), 8);
    let cells = |n: usize| -> Vec<String> {
        let text = rows[n].text.clone().unwrap();
        text.split('\t').map(str::to_owned).collect()
    };
    // Pulled along its fibres, a layer breaks at its strength: 1500 MPa over
    // 100 N/mm on 0.125 mm.
    for n in [0, 1, 3, 4, 6] {
        let own = cells(n);
        let reserve: f64 = own[1].parse().unwrap();
        assert!((reserve - 1.875).abs() < 2e-3, "{own:?}");
    }
    // A thin layer held by others needs the energies of a crack.
    s.set_field_text("f_layup_laminate", "[0/90/0]");
    let last = s.list_rows("f_cmp_every")[7].text.clone().unwrap();
    assert!(last.contains("not judged"), "{last}");
    assert!(s
        .field_text("f_cmp_not_judged")
        .contains("between the layers"));
}

#[test]
fn a_box_of_a_laminate_is_a_beam() {
    let mut s = Session::new();
    assert!(s.run("cmp_calculator"));
    s.set_field_text("f_layup_laminate", "[0]");
    assert_eq!(s.field_text("f_cmp_box"), "");
    s.set_field("f_cmp_box_wide", FieldValue::Length(100.0));
    s.set_field("f_cmp_box_high", FieldValue::Length(50.0));
    // 300 mm of wall, 0.125 thick, of 181 GPa along the fibres.
    let ea = 300.0 * 0.125 * 181_000.0;
    let said = s.field_text("f_cmp_box");
    assert!(said.starts_with(&format!("EA {ea:.4e} N")), "{said}");
}
