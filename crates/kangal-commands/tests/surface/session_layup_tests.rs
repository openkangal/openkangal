// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts of plies, driven through the session like a user
//! (docs/design/composites.md, "In a part").

use crate::command::{FieldValue, FileRequest};
use crate::doc::{FeatureId, FeatureKind};
use crate::layup::Layup;
use crate::session::Session;
use crate::steps::*;

/// A flat sheet of 200 (x) by 100 (z) in the zx plane, and the Layup dialog
/// open on it with 0 degrees along x.
fn dialog(s: &mut Session) {
    let line = run_of_lines(&[v(0.0, 0.0), v(200.0, 0.0)]);
    let wide = wall(s, "xy plane", &line, 100.0);
    assert!(s.run("cmp_layup"));
    s.click(wide, false);
    // The direction is asked for next.
    let across = id_of(s, "yz plane");
    s.click(across, false);
}

fn plies(s: &Session, id: FeatureId) -> &Layup {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Layup(x) => x,
        other => panic!("no layup: {other:?}"),
    }
}

fn volume(s: &Session, id: FeatureId) -> f64 {
    let solid = &s.cx.build.shape(id).expect("a result").solid;
    kangal_kernel::tess::tessellate(solid).volume()
}

/// The cells of row `row` of a list.
fn cells(s: &Session, key: &str, row: usize) -> Vec<String> {
    let rows = s.list_rows(key);
    let text = rows[row].text.clone().expect("a row of words");
    text.split('\t').map(str::to_owned).collect()
}

#[test]
fn ok_says_what_is_missing() {
    let mut s = Session::new();
    assert!(s.run("cmp_layup"));
    refused(&mut s, "err_layup_no_surface");
    s.cancel();
    dialog(&mut s);
    refused(&mut s, "err_layup_no_plies");
}

#[test]
fn a_written_laminate_becomes_a_solid() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field_text("f_layup_laminate", "[45/-45/0/90]s");
    assert_eq!(s.error, None);
    assert_eq!(s.field_text("f_layup_laminate"), "[45/-45/0/90]s");
    assert_eq!(s.field_text("f_layup_rules"), "All kept");
    let id = ok(&mut s);
    // 8 plies of 0.125 on 200 x 100.
    near(volume(&s, id), 20_000.0);
    assert_eq!(plies(&s, id).plies.len(), 8);
    let again = round_trip(&mut s, id);
    assert_eq!(plies(&again, id), plies(&s, id));

    // Changed: one angle, and another half on top.
    s.activate(id);
    s.set_field_text("f_layup_plies[Ply.1, #2]", "30");
    assert_eq!(s.error, None);
    assert!(s.field_text("f_layup_rules").contains("not symmetric"));
    s.press("f_layup_mirror");
    assert!(!s.field_text("f_layup_rules").contains("not symmetric"));
    assert_eq!(ok(&mut s), id);
    near(volume(&s, id), 40_000.0);
    assert_eq!(plies(&s, id).plies[15].angle, 30.0);
}

#[test]
fn a_ply_within_a_contour() {
    let mut s = Session::new();
    // 40 (z) by 50 (x) on the sheet.
    let corners = [
        (20.0, 30.0),
        (60.0, 30.0),
        (60.0, 80.0),
        (20.0, 80.0),
        (20.0, 30.0),
    ];
    let around = sketch_on(
        &mut s,
        "zx plane",
        &run_of_lines(&corners.map(|(z, x)| v(z, x))),
    );
    dialog(&mut s);
    for _ in 0..3 {
        s.press("f_layup_add");
    }
    // The last ply is the chosen one.
    into_box(&mut s, "f_layup_contour");
    s.click(around, false);
    let id = ok(&mut s);
    near(volume(&s, id), 200.0 * 100.0 * 0.25 + 50.0 * 40.0 * 0.125);
}

/// A sketch on the plies cannot say where one of them ends: each would wait for
/// the other. OK says so with the names, and the part is as it was.
#[test]
fn a_contour_drawn_on_the_plies_is_refused() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field_text("f_layup_laminate", "[0/90]");
    let id = ok(&mut s);
    assert!(s.run("sketch"));
    click_face(&mut s, id, p3(100.0, 0.0, 50.0));
    let later = s.cx.active_sketch.expect("the face was accepted");
    let sketch = s.cx.doc.sketch_mut(later).unwrap();
    let corners = [(20.0, 30.0), (60.0, 30.0), (60.0, 80.0), (20.0, 30.0)];
    for line in run_of_lines(&corners.map(|(x, y)| v(x, y))) {
        sketch.add(line);
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    let before = s.cx.doc.state.clone();
    s.activate(id);
    // A contour belongs to a ply: without a chosen one nothing takes it.
    into_box(&mut s, "f_layup_contour");
    s.click(later, false);
    let said = s.field_text("f_layup_note");
    assert!(said.contains("Choose a row"), "{said}");
    let chosen = FieldValue::Table {
        rows: 2,
        selected: Some(1),
    };
    s.set_field("f_layup_plies", chosen);
    into_box(&mut s, "f_layup_contour");
    s.click(later, false);
    s.ok();
    assert_eq!(s.error, Some("err_ref_later"));
    assert_eq!(s.active_id(), Some("cmp_layup"), "the dialog is still open");
    let said = s.status_text.clone().expect("with the names");
    for name in [id, later].map(|f| s.cx.doc.feature(f).unwrap().name.clone()) {
        assert!(said.contains(&name), "{said}");
    }
    assert_eq!(s.cx.doc.state, before);
    s.cancel();
    assert_eq!(s.cx.build.errors, vec![]);
}

#[test]
fn a_layup_without_a_solid_leaves_the_body() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field_text("f_layup_laminate", "[0/90]");
    s.set_field("f_layup_solid", FieldValue::Bool(false));
    let id = ok(&mut s);
    assert!(s
        .cx
        .build
        .shape(id)
        .is_none_or(|b| b.solid.faces.is_empty()));
    assert!(s.run("cmp_core_sample"));
    assert_eq!(s.list_rows("f_cmp_layers").len(), 2);
}

#[test]
fn a_core_sample_and_the_ply_book() {
    let mut s = Session::new();
    dialog(&mut s);
    s.set_field_text("f_layup_laminate", "[0/90/45]");
    ok(&mut s);
    // The only layup is taken at once, and its middle.
    assert!(s.run("cmp_core_sample"));
    let top = cells(&s, "f_cmp_layers", 0);
    assert_eq!((top[1].as_str(), top[3].as_str()), ("Ply.3", "45.0"));
    assert_eq!(s.list_rows("f_cmp_layers").len(), 3);
    s.cancel();

    assert!(s.run("cmp_ply_book"));
    assert_eq!(s.field_text("f_cmp_note"), "");
    let first = cells(&s, "f_cmp_book", 0);
    assert_eq!((first[0].as_str(), first[2].as_str()), ("Ply.1", "0"));
    // Flat: nothing shears, nothing speaks against it.
    assert_eq!((first[6].as_str(), first[7].as_str()), ("0.0", ""));
    let area: f64 = first[3].parse().unwrap();
    assert!((area - 20_000.0).abs() < 1.0, "{area}");
    s.press("f_cmp_patterns");
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = s.cx.file_request.take()
    else {
        panic!("a file is asked for");
    };
    assert_eq!(extension, "dxf");
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("Ply.1") && text.contains("Ply.3"));
    s.press("f_cmp_sheets");
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = s.cx.file_request.take()
    else {
        panic!("a file is asked for");
    };
    assert_eq!(extension, "pdf");
    // The table, and a sheet for each ply.
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 4"));
}

/// Cloth that locks is shown, but nothing of it is saved for the cutter.
#[test]
fn plies_that_cannot_be_laid_do_not_leave_the_program() {
    let mut s = Session::new();
    let centre = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let start = point_at(&mut s, p3(100.0, 0.0, 0.0));
    // 300 degrees round: the threads lock at 133.
    assert!(s.run("gsd_sphere"));
    s.click(centre, false);
    s.set_field("f_gsd_radius", FieldValue::Length(100.0));
    for (key, degrees) in [
        ("f_gsd_parallel_start", -75.0f64),
        ("f_gsd_parallel_end", 75.0),
        ("f_gsd_meridian_start", -150.0),
        ("f_gsd_meridian_end", 150.0),
    ] {
        s.set_field(key, FieldValue::Angle(degrees.to_radians()));
    }
    let ball = ok(&mut s);
    assert!(s.run("cmp_layup"));
    s.click(ball, false);
    let across = id_of(&s, "zx plane");
    s.click(across, false);
    s.set_field_text("f_layup_laminate", "[45]");
    s.set_field("f_layup_solid", FieldValue::Bool(false));
    let layup = ok(&mut s);

    assert!(s.run("cmp_ply_book"));
    s.click(start, false);
    let row = cells(&s, "f_cmp_book", 0);
    println!("{row:?}");
    assert!(row[7].contains("locks"), "{row:?}");
    for button in ["f_cmp_patterns", "f_cmp_sheets", "f_cmp_save"] {
        s.press(button);
        assert_eq!(s.error, Some("err_cmp_not_to_cut"));
        s.error = None;
        assert!(s.cx.file_request.is_none());
        assert!(s.field_text("f_cmp_note").contains("Ply.1"));
    }
    s.cancel();

    // Cut as it is proposed, every piece can be laid.
    s.activate(layup);
    let chosen = FieldValue::Table {
        rows: 1,
        selected: Some(0),
    };
    s.set_field("f_layup_plies", chosen);
    s.press("f_layup_propose_cuts");
    let said = s.field_text("f_layup_cut_advice");
    assert!(said.contains("With these cuts"), "{said}");
    ok(&mut s);
    assert!(s.run("cmp_ply_book"));
    let rows = s.list_rows("f_cmp_book").len();
    assert!(rows > 1);
    s.press("f_cmp_patterns");
    assert_eq!(s.error, None);
}

#[test]
fn the_calculator_needs_no_part() {
    let mut s = Session::new();
    assert!(s.run("cmp_calculator"));
    s.set_field_text("f_layup_laminate", "[0_8]");
    assert_eq!(s.error, None);
    // 1500 MPa times 1 mm over 100 N/mm.
    let fibre = cells(&s, "f_cmp_reserves", 0);
    assert_eq!(fibre[3], "15.000");
    s.set_field("f_cmp_nx", FieldValue::Number(0.0));
    s.set_field("f_cmp_ny", FieldValue::Number(80.0));
    // 40 MPa across the fibres.
    assert_eq!(cells(&s, "f_cmp_reserves", 0)[3], "0.500");
}
