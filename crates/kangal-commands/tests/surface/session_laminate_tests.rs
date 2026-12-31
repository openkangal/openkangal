// SPDX-License-Identifier: AGPL-3.0-or-later
//! The laminate calculator, the ply materials, and 0 degrees along a curve
//! (docs/design/composites.md, "Commands").

use crate::command::FieldValue;
use crate::doc::FeatureKind;
use crate::session::Session;
use crate::steps::*;

fn calculator(laminate: &str) -> Session {
    let mut s = Session::new();
    assert!(s.run("cmp_calculator"));
    s.set_field_text("f_layup_laminate", laminate);
    assert_eq!(s.error, None);
    s
}

#[test]
fn a_laminate_carries_on_after_its_first_failure() {
    let mut s = calculator("[0/90]s");
    let said = s.field_text("f_cmp_course");
    println!("{said}");
    // The layers across the pull crack long before the fibres along it break.
    let factors: Vec<f64> = said.split(' ').filter_map(|w| w.parse().ok()).collect();
    assert!(said.contains("in layer 2") || said.contains("in layer 3"));
    assert!(factors[0] * 1.5 < *factors.last().unwrap(), "{said}");
    s.set_field("f_cmp_nx", FieldValue::Number(0.0));
    assert_eq!(s.field_text("f_cmp_course"), "");
}

#[test]
fn an_uneven_laminate_warps_when_it_cools() {
    let mut s = calculator("[0/90]");
    let without = s.field_text("f_cmp_warp");
    s.set_field("f_cmp_warmer", FieldValue::Number(-100.0));
    let warped = s.field_text("f_cmp_warp");
    println!("{warped}");
    assert!(warped.contains("rises") && warped != without);
    s.set_field_text("f_layup_laminate", "[0/90]s");
    assert_eq!(s.field_text("f_cmp_warp"), "stays flat");
}

#[test]
fn a_changed_value_no_longer_names_its_source_alone() {
    let mut s = calculator("[0]");
    // The second row, under the name.
    let source = |s: &Session| s.sheet("f_layup_values").rows[1].cells[1].text.clone();
    assert!(source(&s).contains("T300/5208"));
    s.set_field_text("f_layup_values[#4, #1]", "150000");
    assert_eq!(s.error, None);
    assert!(source(&s).ends_with("Changed here"));
}

#[test]
fn a_layer_of_the_library_brings_its_strengths_by_direction() {
    let mut s = calculator("[0]");
    let rows = s.list_rows("f_layup_library");
    let selected = rows
        .iter()
        .position(|r| r.text.as_deref() == Some("Glass fibre, one direction"));
    assert!(selected.is_some());
    let chosen = FieldValue::List {
        rows: rows.len(),
        selected,
    };
    s.set_field("f_layup_library", chosen);
    s.press("f_layup_take_library");
    s.set_field_text("f_layup_laminate", "[0:5]");
    assert_eq!(s.error, None);
    // Nothing is missing for the reserve.
    assert_eq!(s.field_text("f_cmp_note"), "");
    let values = s.sheet("f_layup_values");
    let cell = |row: usize| values.rows[row].cells[5].text.as_str();
    for (row, strength) in [(13, "1280"), (14, "800"), (15, "40")] {
        assert!(cell(row).starts_with(strength), "{}", cell(row));
    }
    assert_eq!(cell(1), "Material library: Glass fibre, one direction");
}

#[test]
fn a_layer_of_the_library_gets_its_strengths_at_once() {
    let mut s = calculator("[0]");
    let rows = s.list_rows("f_layup_library");
    // No source was found for the strengths of this one.
    let spruce = rows
        .iter()
        .position(|r| r.text.as_deref() == Some("Spruce"));
    assert!(spruce.is_some());
    let chosen = FieldValue::List {
        rows: rows.len(),
        selected: spruce,
    };
    s.set_field("f_layup_library", chosen);
    s.press("f_layup_take_library");
    // The fifth one, after the four to begin with.
    s.set_field_text("f_layup_laminate", "[0:5]");
    assert_eq!(s.error, None);
    assert!(s.field_text("f_cmp_note").contains("strengths"));
    s.set_field_text("f_layup_values[#13, #5]", "1000");
    assert_eq!(s.error, Some("err_cmp_strengths"));
    s.error = None;
    s.set_field_text("f_layup_values[#13, #5]", "1000/600/30/120/70");
    assert_eq!(s.error, None);
    assert_eq!(s.field_text("f_cmp_note"), "");
}

#[test]
fn zero_degrees_follow_a_curve() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 0.0), v(200.0, 0.0)]);
    let wide = wall(&mut s, "xy plane", &line, 100.0);
    // In the zx plane, as far along z as along x.
    let slant = sketch_on(
        &mut s,
        "zx plane",
        &run_of_lines(&[v(10.0, 10.0), v(80.0, 80.0)]),
    );
    assert!(s.run("cmp_layup"));
    s.click(wide, false);
    s.set_field("f_layup_follow", choice(1));
    s.click(slant, false);
    s.set_field_text("f_layup_laminate", "[0]");
    let id = ok(&mut s);
    let FeatureKind::Layup(def) = &s.cx.doc.feature(id).unwrap().kind else {
        panic!("no layup");
    };
    assert!(def.follow);
    let body_of = |f| s.cx.build.body(s.cx.build.home(f));
    let laid = crate::layup::resolve(&s.cx.doc, &s.cx.build, def, id, &body_of).unwrap();
    let spot = laid.skin.at(laid.start(), None);
    let zero = laid.rosette.zero(&spot).unwrap();
    assert!((zero.x.abs() - 0.5f64.sqrt()).abs() < 1e-9);
    assert!((zero.x - zero.z).abs() < 1e-9);
    let again = round_trip(&mut s, id);
    let FeatureKind::Layup(read) = &again.cx.doc.feature(id).unwrap().kind else {
        panic!("no layup");
    };
    assert!(read.follow);
}

#[test]
fn a_ply_cut_in_pieces_has_a_pattern_for_each() {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 0.0), v(200.0, 0.0)]);
    let wide = wall(&mut s, "xy plane", &line, 100.0);
    assert!(s.run("cmp_layup"));
    s.click(wide, false);
    let across = id_of(&s, "yz plane");
    s.click(across, false);
    s.set_field_text("f_layup_laminate", "[0/45]");
    let chosen = FieldValue::Table {
        rows: 2,
        selected: Some(0),
    };
    s.set_field("f_layup_plies", chosen);
    // A flat cloth lies anywhere.
    s.press("f_layup_propose_cuts");
    assert!(s
        .field_text("f_layup_cut_advice")
        .contains("no cut is needed"));
    assert_eq!(s.field_text("f_layup_cut_angles"), "");
    s.set_field_text("f_layup_cut_angles", "0, x");
    assert_eq!(s.error, Some("err_cmp_number"));
    s.error = None;
    s.set_field_text("f_layup_cut_angles", "0, 90");
    assert_eq!(s.error, None);
    let id = ok(&mut s);
    let again = round_trip(&mut s, id);
    let FeatureKind::Layup(read) = &again.cx.doc.feature(id).unwrap().kind else {
        panic!("no layup");
    };
    assert_eq!(read.plies[0].cut_angles, [0.0, 90.0]);

    assert!(s.run("cmp_ply_book"));
    let rows = s.list_rows("f_cmp_book");
    let names = rows
        .iter()
        .filter_map(|r| r.text.as_deref()?.split('\t').next());
    let names: Vec<&str> = names.collect();
    assert_eq!(names, ["Ply.1-1", "Ply.1-2", "Ply.1-3", "Ply.1-4", "Ply.2"]);
    // Together they are as large as the ply that is not cut.
    let laid = crate::layup::resolve(&s.cx.doc, &s.cx.build, read, id, &|f| {
        s.cx.build.body(s.cx.build.home(f))
    })
    .unwrap();
    let book = crate::layup::book(&laid, laid.start(), 5.0);
    let areas: Vec<f64> = (book.iter())
        .map(|r| r.laid.as_ref().unwrap().area)
        .collect();
    assert!(
        areas[..4].iter().all(|a| (a - 5000.0).abs() < 5.0),
        "{areas:?}"
    );
    assert!((areas[4] - 20_000.0).abs() < 5.0);
}

/// The patterns of `[0/45]` on a plate of 200 x 100, read back from the file
/// for the cutter.
fn patterns_of_a_plate() -> crate::export::dxf_import::DxfDrawing {
    let mut s = Session::new();
    let line = run_of_lines(&[v(0.0, 0.0), v(200.0, 0.0)]);
    let wide = wall(&mut s, "xy plane", &line, 100.0);
    assert!(s.run("cmp_layup"));
    s.click(wide, false);
    let across = id_of(&s, "yz plane");
    s.click(across, false);
    s.set_field_text("f_layup_laminate", "[0/45]");
    ok(&mut s);
    assert!(s.run("cmp_ply_book"));
    s.press("f_cmp_patterns");
    assert_eq!(s.error, None);
    let Some(crate::command::FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file");
    };
    crate::export::dxf_import::read(&bytes).unwrap()
}

#[test]
fn only_outlines_lie_on_the_layer_that_is_cut() {
    use kangal_kernel::draw2d::LineType;
    let file = patterns_of_a_plate();
    let on = |line| drawn_length(&file.strokes, line);
    let cut = on(LineType::Continuous);
    // Two plies of 200 x 100 and nothing else.
    assert!((cut - 1200.0).abs() < 0.1, "{cut} mm would be cut");
    assert!(
        on(LineType::Chain) > 60.0,
        "the arrows are there to be drawn"
    );
}
