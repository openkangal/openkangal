// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is cut beyond the plies: border, overlap and gap, joints moved apart,
//! a file for each roll (docs/design/composites.md, "Borders and joints").

use crate::command::{FieldValue, FileRequest};
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::steps::*;
use kangal_kernel::draw2d::{LineType, Prim};

/// A plate of 200 x 100 with the laminate `[0_4]`; every ply is cut across at
/// `angles`.
fn plate(angles: &str) -> Session {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 0.0), v(200.0, 0.0)]);
    let wide = wall(&mut s, "xy plane", &line, 100.0);
    assert!(s.run("cmp_layup"));
    s.click(wide, false);
    let along = id_of(&s, "yz plane");
    s.click(along, false);
    s.set_field_text("f_layup_laminate", "[0_4]");
    for row in 0..4 {
        choose(&mut s, row);
        s.set_field_text("f_layup_cut_angles", angles);
    }
    assert_eq!(s.error, None);
    s
}

fn choose(s: &mut Session, row: usize) {
    let chosen = FieldValue::Table {
        rows: 4,
        selected: Some(row),
    };
    s.set_field("f_layup_plies", chosen);
}

fn joint(s: &mut Session, selected: usize, width: f64) {
    let options = &["layup_joint_edge", "layup_joint_overlap", "layup_joint_gap"];
    s.set_field("f_layup_joint", FieldValue::Choice { options, selected });
    if selected != 0 {
        s.set_field("f_layup_joint_width", FieldValue::Length(width));
    }
}

/// The sizes of the patterns in the ply book along and across the fibres.
fn sizes(s: &mut Session) -> Vec<[f64; 2]> {
    let rows = s.list_rows("f_cmp_book");
    let size = |r: &crate::command::ListRow| {
        let text = r.text.clone().unwrap_or_default();
        let cell = text.split('\t').nth(5).unwrap_or_default().to_owned();
        let mut own = cell.split(" x ").filter_map(|v| v.parse().ok());
        [own.next().unwrap(), own.next().unwrap()]
    };
    rows.iter().map(size).collect()
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05)
}

#[test]
fn every_pattern_grows_by_the_border_on_each_side() {
    let mut s = plate("");
    s.set_field("f_layup_border", FieldValue::Length(15.0));
    assert!(s.field_text("f_layup_cut_only").contains("without them"));
    let id = ok(&mut s);
    let again = round_trip(&mut s, id);
    let FeatureKind::Layup(read) = &again.cx.doc.feature(id).unwrap().kind else {
        panic!("no layup");
    };
    assert_eq!(read.border, 15.0);
    assert!(s.run("cmp_ply_book"));
    let own = sizes(&mut s);
    assert!(own.iter().all(|a| near(*a, [230.0, 130.0])), "{own:?}");
    // What stays on the part is what it was.
    s.press("f_cmp_patterns");
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file");
    };
    let file = crate::export::dxf_import::read(&bytes).unwrap();
    let cut = drawn_length(&file.strokes, LineType::Continuous);
    assert!((cut - 4.0 * 2.0 * 360.0).abs() < 0.1, "{cut}");
}

#[test]
fn pieces_overlap_in_the_patterns_and_the_joints_move_apart() {
    let mut s = plate("90");
    joint(&mut s, 1, 20.0);
    let id = ok(&mut s);
    assert!(s.run("cmp_ply_book"));
    // Two halves of 100, each with half of the overlap.
    let own = sizes(&mut s);
    assert_eq!(own.len(), 8);
    assert!(own.iter().all(|a| near(*a, [110.0, 100.0])), "{own:?}");
    // Four joints on each other are said, and shown on the part.
    assert!(s.field_text("f_cmp_heaps").contains("Three overlaps"));
    s.cancel();
    s.click_empty();
    assert!(s.run("cmp_core_sample"));
    let said = s.field_text("f_cmp_laps");
    assert!(
        said.contains("Ply.1 x2") && said.contains("Ply.4 x2"),
        "{said}"
    );
    assert_eq!(s.list_rows("f_cmp_layers").len(), 4);
    s.cancel();

    // Moved aside in turn by more than the overlap no three meet.
    change(&mut s, id);
    s.set_field("f_layup_stagger", FieldValue::Length(25.0));
    ok(&mut s);
    assert!(s.run("cmp_ply_book"));
    let mut long: Vec<f64> = sizes(&mut s).iter().map(|a| a[0]).collect();
    long.sort_by(f64::total_cmp);
    let wanted = [85.0, 85.0, 110.0, 110.0, 110.0, 110.0, 135.0, 135.0];
    let same = long.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.05);
    assert!(same, "{long:?}");
    assert_eq!(s.field_text("f_cmp_heaps"), "");
}

#[test]
fn a_gap_takes_from_both_pieces() {
    let mut s = plate("90");
    joint(&mut s, 2, 2.0);
    ok(&mut s);
    assert!(s.run("cmp_ply_book"));
    let own = sizes(&mut s);
    assert!(own.iter().all(|a| near(*a, [99.0, 100.0])), "{own:?}");
}

#[test]
fn each_roll_has_a_file_of_its_own() {
    let mut s = plate("");
    s.set_field_text("f_layup_laminate", "[0/0:2/0]");
    assert_eq!(s.error, None);
    ok(&mut s);
    assert!(s.run("cmp_ply_book"));
    assert_eq!(s.list_rows("f_cmp_cloths").len(), 2);
    let names = |s: &mut Session| {
        s.press("f_cmp_patterns");
        let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
            panic!("no file");
        };
        let file = crate::export::dxf_import::read(&bytes).unwrap();
        let text = |s: &kangal_kernel::draw2d::Stroke| match &s.prim {
            Prim::Text { text, .. } => Some(text.clone()),
            _ => None,
        };
        file.strokes.iter().filter_map(text).collect::<Vec<_>>()
    };
    assert_eq!(names(&mut s), ["Ply.1", "Ply.2", "Ply.3"]);
    let of = |selected| FieldValue::List { rows: 2, selected };
    s.set_field("f_cmp_cloths", of(Some(1)));
    assert_eq!(names(&mut s), ["Ply.2"]);
    s.set_field("f_cmp_cloths", of(Some(0)));
    assert_eq!(names(&mut s), ["Ply.1", "Ply.3"]);
}

fn change(s: &mut Session, id: FeatureId) {
    s.click_empty();
    s.activate(id);
    assert_eq!(s.active_id(), Some("cmp_layup"));
}
