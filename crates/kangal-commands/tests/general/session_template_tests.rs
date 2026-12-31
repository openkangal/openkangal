// SPDX-License-Identifier: AGPL-3.0-or-later
//! Templates driven through the session like a user
//! (docs/design/feature-templates.md, section 8).

use crate::command::{FieldValue, FileRequest};
use crate::doc::{Document, FeatureId};
use crate::parts::*;
use crate::session::Session;
use crate::sketch::ElementId;

const PI: f64 = std::f64::consts::PI;

/// A 100 x 60 x 10 plate about the origin; on its top, at (20, 10), a boss
/// of radius 12 and height 20 with a fillet of 2 at its upper edge.
fn plate_with_boss() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-50.0, -30.0), v2(50.0, 30.0));
    let base = exit(&mut s);
    pad(&mut s, base, 10.0);
    sketch_on_face(&mut s, v3(5.0, 5.0, 10.0));
    circle(&mut s, v2(20.0, 10.0), 12.0);
    let round = exit(&mut s);
    pad(&mut s, round, 20.0);
    fillet(&mut s, &[v3(32.0, 10.0, 30.0)], 2.0).expect("the boss is rounded");
    s
}

fn part_volume(s: &Session) -> f64 {
    let part = id(s, "PartBody");
    assert_eq!(errors(s), Vec::new());
    assert_valid(s, part);
    volume(s, part)
}

/// Selects the boss's features and saves them as `Boss`.
fn save_boss(s: &mut Session) {
    for (at, name) in ["Pad.2", "EdgeFillet.1"].iter().enumerate() {
        let feature = id(s, name);
        s.click(feature, at > 0);
    }
    run(s, "template_save");
    s.set_field_text("f_tpl_name", "Boss");
}

#[test]
fn a_boss_is_made_again_on_another_face_with_another_size() {
    let mut s = plate_with_boss();
    let one = part_volume(&s) - 60000.0;
    save_boss(&mut s);
    assert_eq!(s.sheet("f_tpl_inputs").rows.len(), 1, "the face under it");
    s.set_field_text("f_tpl_inputs[#0, #0]", "Base face");
    ok(&mut s, "template_save");

    // The same size on the face below: the same volume again.
    run(&mut s, "template_insert");
    s.ok();
    assert_eq!(s.error, Some("err_template_input"));
    click_face(&mut s, v3(5.0, 5.0, 0.0), false);
    assert!(s.preview.is_some(), "the result before OK");
    ok(&mut s, "template_insert");
    assert!(rel_close(part_volume(&s), 60000.0 + 2.0 * one, 1e-6));
    // By hand: the underside looks down, n = -z; it is the start cap of
    // Pad.1, so H is the H of Sketch.1, x, and V = n x H = -y, about the
    // origin. The boss drawn at (20, 10) stands at (20, -10), its end 20
    // below the plate.
    let part = id(&s, "PartBody");
    let (lo, hi) = (v3(-50.0, -30.0, -20.0), v3(50.0, 30.0, 30.0));
    assert_box(&s, part, lo, hi, 1e-6);
    click_face(&mut s, v3(20.0, -10.0, -20.0), false);
    s.click_empty();

    // One undo step for all of it.
    run(&mut s, "undo");
    assert!(rel_close(part_volume(&s), 60000.0 + one, 1e-6));

    // Ten higher.
    run(&mut s, "template_insert");
    click_face(&mut s, v3(5.0, 5.0, 0.0), false);
    let sheet = s.sheet("f_tpl_values");
    let length = sheet.rows.iter().position(|r| r.cells[1].text == "20 mm");
    let length = length.expect("the boss's length is asked for");
    s.set_field_text(&format!("f_tpl_values[#{length}, #1]"), "30");
    ok(&mut s, "template_insert");
    let more = PI * 144.0 * 10.0;
    assert!(rel_close(part_volume(&s), 60000.0 + 2.0 * one + more, 1e-6));
}

#[test]
fn a_pick_that_does_not_fit_is_refused_at_the_click() {
    let mut s = plate_with_boss();
    click_named(&mut s, "EdgeFillet.1");
    run(&mut s, "template_save");
    ok(&mut s, "template_save");
    run(&mut s, "template_insert");
    // The fillet stands on an edge: a face is no edge.
    click_face(&mut s, v3(5.0, 5.0, 0.0), false);
    assert!(note(&s, "f_tpl_state").is_some());
    click_edge(&mut s, v3(50.0, -30.0, 5.0), false);
    assert!(note(&s, "f_tpl_state").is_none());
    let before = part_volume(&s);
    ok(&mut s, "template_insert");
    let removed = (4.0 - PI) * 10.0;
    assert!(rel_close(before - part_volume(&s), removed, 1e-6));
}

#[test]
fn elements_of_one_name_are_picked_once() {
    let mut s = Session::new();
    for x in [0.0, 50.0] {
        sketch_on(&mut s, "yz plane");
        rectangle(&mut s, v2(x, 0.0), v2(x + 20.0, 20.0));
        let sketch = exit(&mut s);
        pad(&mut s, sketch, 10.0);
    }
    click_named(&mut s, "Pad.1");
    let second = id(&s, "Pad.2");
    s.click(second, true);
    run(&mut s, "template_save");
    // Both sketches lie on one plane: one input from the start.
    assert_eq!(s.sheet("f_tpl_inputs").rows.len(), 1);
    ok(&mut s, "template_save");
    run(&mut s, "template_insert");
    // An origin plane stands there already.
    ok(&mut s, "template_insert");
    // Both pads are made, in the place of the first two, and say that.
    let nothing = |pad: &str| (pad.to_owned(), "warn_adds_nothing");
    assert_eq!(errors(&s), [nothing("Pad.3"), nothing("Pad.4")]);
}

#[test]
fn a_template_goes_through_a_file_into_another_part() {
    let mut s = plate_with_boss();
    let one = part_volume(&s) - 60000.0;
    save_boss(&mut s);
    s.press("f_tpl_save_file");
    let Some(FileRequest::Export {
        bytes, extension, ..
    }) = s.cx.file_request.take()
    else {
        panic!("no file to write");
    };
    assert_eq!(extension, "kpart");
    let text = String::from_utf8(bytes).unwrap();
    assert!(Document::read(&text).is_ok());

    let mut other = Session::new();
    sketch_on(&mut other, "xy plane");
    rectangle(&mut other, v2(-100.0, -100.0), v2(100.0, 100.0));
    let base = exit(&mut other);
    pad(&mut other, base, 50.0);
    run(&mut other, "template_insert");
    other.ok();
    assert_eq!(other.error, Some("err_template_none"));
    other.press("f_tpl_open_file");
    assert!(matches!(
        other.cx.file_request.take(),
        Some(FileRequest::Text { .. })
    ));
    other.text_file("f_tpl_open_file", "boss.kpart", &text);
    assert_eq!(other.error, None);
    click_face(&mut other, v3(5.0, 5.0, 50.0), false);
    ok(&mut other, "template_insert");
    let whole = 200.0 * 200.0 * 50.0 + one;
    assert!(rel_close(part_volume(&other), whole, 1e-6));
    let groups = &other.cx.doc.state.organisation.groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "Boss");
}

/// A template in the folder of own parts is offered without a file chosen.
#[test]
fn templates_of_the_own_folder_are_offered() {
    use crate::options::{table::OWN_PARTS_FOLDER, RowValue};
    let mut s = plate_with_boss();
    save_boss(&mut s);
    ok(&mut s, "template_save");
    let text = s.document_text();
    let mut ws = crate::workspace::Workspace::empty();
    ws.new_document();
    let folder = RowValue::Text("/firm".into());
    ws.cx.options.set(&OWN_PARTS_FOLDER, &folder).unwrap();
    assert!(ws.run("template_insert"));
    assert!(ws.list_rows("f_tpl_list").is_empty());
    let Some(FileRequest::OwnParts { folder }) = ws.take_file_request() else {
        panic!("the folder is not read");
    };
    let read = |l: &str| (l == "/firm/bosses/boss.kpart").then(|| text.clone());
    let list = |f: &str| match f {
        "/firm" => vec!["/firm/bosses".to_owned(), "/firm/notes.txt".to_owned()],
        "/firm/bosses" => vec!["/firm/bosses/boss.kpart".to_owned()],
        other => panic!("{other} is no folder"),
    };
    assert_eq!(ws.read_own_parts(&folder, read, list), 1);
    assert_eq!(ws.list_rows("f_tpl_list").len(), 1);
}

/// The points `at` in a sketch of their own on the xy plane.
fn points_sketch(s: &mut Session, at: &[(f64, f64)]) -> (FeatureId, Vec<ElementId>) {
    sketch_on(s, "xy plane");
    let ids = at.iter().map(|&(x, y)| point(s, v2(x, y))).collect();
    (exit(s), ids)
}

/// A 100 x 60 x 10 plate with a boss of radius 4 and height 5 on its top, whose
/// positioned sketch has its origin on a point: kept as `Boss`.
fn plate_with_a_boss_on_a_point() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-50.0, -30.0), v2(50.0, 30.0));
    let base = exit(&mut s);
    pad(&mut s, base, 10.0);
    let (example, ids) = points_sketch(&mut s, &[(0.0, 0.0)]);
    s.click_empty();
    run(&mut s, "positioned_sketch");
    click_face(&mut s, v3(5.0, 5.0, 10.0), false);
    let (filled, active) = (None, true);
    s.set_field("f_pos_origin", FieldValue::Slot { filled, active });
    s.click_sketch_element(example, ids[0], false);
    s.ok();
    assert_eq!(s.error, None);
    circle(&mut s, v2(0.0, 0.0), 4.0);
    let round = exit(&mut s);
    pad(&mut s, round, 5.0);
    click_named(&mut s, "Pad.2");
    run(&mut s, "template_save");
    s.set_field_text("f_tpl_name", "Boss");
    assert_eq!(s.sheet("f_tpl_inputs").rows.len(), 2, "the face, the point");
    ok(&mut s, "template_save");
    s
}

/// Gives Insert Template the plate's top and the point, each for the input that
/// takes it.
fn pick_inputs(s: &mut Session, sketch: FeatureId, point: ElementId) {
    let names: Vec<String> = s
        .list_rows("f_tpl_places")
        .iter()
        .filter_map(|r| r.text.clone())
        .collect();
    assert_eq!(names.len(), 2);
    for (i, name) in names.iter().enumerate() {
        let (rows, selected) = (0, Some(i));
        s.set_field("f_tpl_places", FieldValue::List { rows, selected });
        match name.starts_with("Face") {
            true => click_face(s, v3(-45.0, 25.0, 10.0), false),
            false => s.click_sketch_element(sketch, point, false),
        }
    }
}

#[test]
fn a_boss_at_all_points_of_a_sketch() {
    let mut s = plate_with_a_boss_on_a_point();
    let before = part_volume(&s);
    let one = PI * 16.0 * 5.0;
    assert!(rel_close(before, 60000.0 + one, 1e-6));
    let six = [-30.0, 0.0, 30.0].map(|x| [(x, -18.0), (x, 18.0)]).concat();
    let (sketch, ids) = points_sketch(&mut s, &six);
    let features = feature_count(&s);
    let template = |s: &mut Session| {
        run(s, "template_insert");
        pick_inputs(s, sketch, ids[0]);
        assert!(has_row(s, "f_tpl_all_points"));
        s.set_field("f_tpl_all_points", FieldValue::Bool(true));
    };
    template(&mut s);
    assert_eq!(row(&s, "f_tpl_points"), FieldValue::Count(6));
    assert!(
        has_row(&s, "f_tpl_points_once"),
        "later points are not followed"
    );
    assert!(!has_row(&s, "f_tpl_fails"));
    ok(&mut s, "template_insert");
    assert!(rel_close(part_volume(&s), before + 6.0 * one, 1e-6));
    let groups = &s.cx.doc.state.organisation.groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].members.len(), 6);
    run(&mut s, "undo");
    assert_eq!(feature_count(&s), features, "one undo step");
    assert!(rel_close(part_volume(&s), before, 1e-9));
}

#[test]
fn a_point_beside_the_plate_is_named() {
    let mut s = plate_with_a_boss_on_a_point();
    let (sketch, ids) = points_sketch(&mut s, &[(30.0, 10.0), (80.0, 10.0)]);
    s.click_empty();
    run(&mut s, "template_insert");
    pick_inputs(&mut s, sketch, ids[0]);
    assert!(!has_row(&s, "f_tpl_fails"));
    s.set_field("f_tpl_all_points", FieldValue::Bool(true));
    let told = s.list_rows("f_tpl_fails");
    let name = format!("Point.{}:", ids[1].0);
    let first = told[0].text.as_deref().unwrap_or_default();
    assert!(first.starts_with(&name), "{first}");
}
