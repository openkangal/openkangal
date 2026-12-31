// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design tables, rules and checks driven through the session like a user
//! (docs/design/design-table.md): a bearing housing in six sizes from one
//! table, its wall thickness check, a linked file, refusals that name the
//! cell, undo / redo and save / open.

use crate::command::{Field, FieldValue, FileRequest, Pick};
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role, SubRef};
use crate::params::fields::dimension_path;
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;
use crate::sketch::ConstraintKind;
use glam::{dvec3, DVec2};

/// Six sizes: bore, outer diameter and width of the housing, mm.
const SIZES: &str = "Size;Bore (mm);Outer (mm);Width (mm)\n\
    6200;30;50;9\n\
    6201;32;52;10\n\
    6202;35;55;11\n\
    6203;40;62;12\n\
    6204;47;70;14\n\
    6205;52;78;15\n";

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn field(s: &Session, key: &str) -> Option<Field> {
    s.dialog()?.into_iter().find(|f| f.key == key)
}

fn press(s: &mut Session, key: &str) {
    assert!(field(s, key).is_some(), "no button {key}");
    s.set_field(key, FieldValue::Button { enabled: true });
}

fn select(s: &mut Session, key: &str, row: usize) {
    let Some(FieldValue::List { rows, .. }) = field(s, key).map(|f| f.value) else {
        panic!("no list {key}");
    };
    s.set_field(
        key,
        FieldValue::List {
            rows,
            selected: Some(row),
        },
    );
}

fn value(s: &Session, name: &str) -> f64 {
    let r = s.resolve_param(name).unwrap_or_else(|| panic!("no {name}"));
    s.cx.doc.param_value(&r).unwrap().0
}

/// The exact volume of the one body.
fn volume(s: &Session) -> f64 {
    assert_eq!(s.cx.build.shapes.len(), 1);
    crate::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .expect("measurable")
        .volume
}

/// The volume of a ring of these sizes.
fn ring(outer: f64, bore: f64, width: f64) -> f64 {
    std::f64::consts::PI / 4.0 * (outer * outer - bore * bore) * width
}

/// A round housing: a disc of diameter Outer, Width high, with a bore of
/// diameter Bore through it, and the user parameter Wall following both.
fn housing() -> Session {
    let mut s = Session::new();
    for (name, value) in [("Outer", "50"), ("Bore", "30"), ("Width", "9")] {
        s.add_parameter(ParamKind::Length, Some(name), Some(value))
            .unwrap();
    }
    s.add_parameter(ParamKind::Length, Some("Wall"), Some("(Outer - Bore) / 2"))
        .unwrap();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("circle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(25.0, 0.0), 0.0);
    // Its diameter is a dimension that follows Outer.
    let sketch = s.cx.active_sketch.unwrap();
    let circle = s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id;
    assert!(s.run("constraint"));
    s.click_element(circle, false);
    s.point(v(30.0, 30.0), 0.0);
    let diameter = s.cx.doc.sketch(sketch).unwrap().constraints.last().unwrap();
    assert!(matches!(diameter.kind, ConstraintKind::Diameter { .. }));
    let diameter = ParamRef::feature(sketch, dimension_path(diameter.id));
    s.set_formula(&diameter, "Outer").unwrap();
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field_formula("f_length", "=Width").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    let pad = id_of(&s, "Pad.1");
    s.click_empty();
    assert!(s.run("hole"));
    // The top face of the disc, clicked at its centre.
    let shape = &s.cx.build.shapes[0];
    let is_top = |f: &FaceName| f.feature == pad && f.role == Role::EndCap;
    let top = shape.faces.iter().position(is_top).expect("a top face");
    s.click_sub_at(
        shape.feature,
        SubRef::Face(top),
        dvec3(0.0, 0.0, 9.0),
        false,
    );
    s.set_field_formula("f_hole_diameter", "=Bore").unwrap();
    s.set_field_formula("f_hole_depth", "=Width").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    s
}

/// The Design Table dialog with the six sizes typed into it.
fn with_table(s: &mut Session) {
    s.click_empty();
    assert!(s.run("know_design_table"));
    s.set_field_text("f_dt_text", SIZES);
    assert_eq!(
        s.field_text("f_dt_message"),
        "3 column(s) associated with parameters of the same name"
    );
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn a_bearing_housing_family_follows_its_table() {
    let mut s = housing();
    with_table(&mut s);
    assert_eq!(value(&s, "DesignTable.1.Row"), 1.0);
    assert!((volume(&s) - ring(50.0, 30.0, 9.0)).abs() < 1e-3);
    // Size 6204: the fifth row, through the rows list of the dialog.
    assert!(s.run("know_design_table"));
    select(&mut s, "f_dt_rows", 4);
    s.ok();
    assert_eq!((value(&s, "Bore"), value(&s, "Outer")), (47.0, 70.0));
    assert_eq!(value(&s, "Wall"), 11.5);
    assert!((volume(&s) - ring(70.0, 47.0, 14.0)).abs() < 1e-3);
    assert_eq!(s.cx.build.errors, vec![]);
    // One undo step back to the first size, and forward again.
    s.run("undo");
    assert_eq!(value(&s, "Bore"), 30.0);
    s.run("redo");
    assert_eq!(value(&s, "Bore"), 47.0);
    // The configuration is a parameter a formula or an agent can set.
    let row = s.resolve_param("DesignTable.1.Row").unwrap();
    s.set_parameter(&row, "6").unwrap();
    assert_eq!(value(&s, "Width"), 15.0);
    assert!(s.set_parameter(&row, "7").is_err());
    // A driven dimension takes no value of its own.
    let bore = s.resolve_param("Bore").unwrap();
    assert!(s.set_parameter(&bore, "33").is_err());
    // Saved and reopened, the table still drives.
    let text = s.cx.doc.to_json_at(Some("2026-12-23T12:00:00Z"));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    let row = t.resolve_param("DesignTable.1.Row").unwrap();
    t.set_parameter(&row, "2").unwrap();
    assert_eq!(value(&t, "Outer"), 52.0);
}

#[test]
fn a_check_says_when_the_wall_is_too_thin() {
    let mut s = housing();
    with_table(&mut s);
    assert!(s.run("know_check"));
    s.set_field_text("f_check_condition", "Wall >= 10.5mm");
    s.set_field_text("f_check_message", "Wall too thin");
    s.ok();
    assert_eq!(s.error, None);
    // Size 6200 has a 10 mm wall.
    let check = s.cx.doc.state.parameters.checks[0].id;
    assert!(s.cx.doc.check_violated(check));
    assert_eq!(s.notice, Some("note_check_warning"));
    let row = s.resolve_param("DesignTable.1.Row").unwrap();
    s.set_parameter(&row, "5").unwrap();
    assert!(!s.cx.doc.check_violated(check));
}

#[test]
fn a_rule_sets_parameters_by_cases() {
    let mut s = housing();
    s.add_parameter(ParamKind::Integer, Some("Ribs"), None)
        .unwrap();
    with_table(&mut s);
    assert!(s.run("know_rule"));
    s.set_field_text(
        "f_rule_body",
        "if Wall < 11mm {\n  Ribs = 6\n} else {\n  Ribs = 4\n}",
    );
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(value(&s, "Ribs"), 6.0);
    let row = s.resolve_param("DesignTable.1.Row").unwrap();
    s.set_parameter(&row, "6").unwrap();
    assert_eq!(value(&s, "Ribs"), 4.0);
    // The rule's parameter takes no formula.
    let ribs = s.resolve_param("Ribs").unwrap();
    assert!(s.set_formula(&ribs, "3").is_err());
}

#[test]
fn a_refused_cell_is_named_and_changes_nothing() {
    let mut s = housing();
    with_table(&mut s);
    assert!(s.run("know_design_table"));
    s.set_field_text("f_dt_text", &SIZES.replace("6202;35", "6202;wide"));
    let message = s.field_text("f_dt_message");
    assert!(message.starts_with("Row 3, column Bore"), "{message}");
    assert_eq!(s.cx.doc.state.parameters.tables[0].rows[2][1], "35");
    s.cancel();
}

#[test]
fn a_linked_file_is_read_written_and_synchronised() {
    let mut s = housing();
    assert!(s.run("know_design_table"));
    press(&mut s, "f_dt_open");
    assert_eq!(s.cx.file_request.take(), Some(FileRequest::Import));
    assert!(s.import_file("sizes.csv", SIZES.as_bytes()));
    // The file changed outside: told, and taken on Synchronize.
    assert_eq!(s.linked_files_to_read(true), ["sizes.csv"]);
    let now = SIZES.replace("6200;30", "6200;31");
    s.linked_file("sizes.csv", Some(now.as_bytes()));
    assert_eq!(s.notice, Some("note_dt_changed"));
    press(&mut s, "f_dt_sync");
    assert_eq!(value(&s, "Bore"), 31.0);
    press(&mut s, "f_dt_write");
    let Some(FileRequest::WriteFiles { files }) = s.cx.file_request.take() else {
        panic!("the file is written");
    };
    assert_eq!(files[0].0, "sizes.csv");
    assert!(files[0].1.contains("6200,31,50,9"), "{}", files[0].1);
    s.ok();
}

#[test]
fn a_table_of_a_file_in_a_network_is_read_when_asked() {
    let mut s = housing();
    assert!(s.run("know_design_table"));
    press(&mut s, "f_dt_open");
    s.cx.file_request.take();
    assert!(s.import_file("//server/sizes.csv", SIZES.as_bytes()));
    s.ok();
    let mut opened = Session::new();
    assert!(opened.opened(&s.document_text(), None));
    let bore = value(&opened, "Bore");
    assert!(opened.linked_files_to_read(true).is_empty());
    assert_eq!(opened.notice.take(), Some("note_links_waiting"));
    // The dialog says it too; its button is the yes.
    assert!(opened.run("know_design_table"));
    let message = opened.field_text("f_dt_message");
    assert!(message.contains("was not read"), "{message}");
    press(&mut opened, "f_dt_sync");
    assert_eq!(opened.linked_files_to_read(false), ["//server/sizes.csv"]);
    let now = SIZES.replace("6200;30", "6200;31");
    opened.linked_file("//server/sizes.csv", Some(now.as_bytes()));
    let message = opened.field_text("f_dt_message");
    assert!(message.contains("has changed"), "{message}");
    assert_eq!(value(&opened, "Bore"), bore, "told, not taken");
    press(&mut opened, "f_dt_sync");
    assert_eq!(value(&opened, "Bore"), 31.0);
}

/// A part of somebody else names a file on this computer, or on a drive with a
/// letter: opening and showing it reads nothing, by the window or by a script.
#[test]
fn a_part_that_is_opened_reads_no_file() {
    for file in ["C:/tables/sizes.csv", "Z:/sizes.csv", "sizes.csv"] {
        let mut s = housing();
        assert!(s.run("know_design_table"));
        press(&mut s, "f_dt_open");
        s.cx.file_request.take();
        assert!(s.import_file(file, SIZES.as_bytes()));
        s.ok();
        let mut opened = Session::new();
        assert!(opened.opened(&s.document_text(), None));
        assert!(opened.linked_files_to_read(false).is_empty(), "{file}");
        assert_eq!(opened.notice.take(), Some("note_links_waiting"));
        assert!(opened.linked_files_to_read(true).is_empty(), "{file}");
        assert_eq!(value(&opened, "Bore"), value(&s, "Bore"), "as stored");
        assert!(opened.enabled("update"));
        assert!(opened.run("update"));
        assert_eq!(opened.linked_files_to_read(false), [file]);
        opened.linked_file(file, Some(SIZES.as_bytes()));
        // Asked for once, it is followed on return to the window.
        assert!(opened.linked_files_to_read(false).is_empty());
        assert_eq!(opened.linked_files_to_read(true), [file]);
    }
}

#[test]
fn a_table_from_current_values_takes_the_chosen_parameters() {
    let mut s = housing();
    assert!(s.run("know_design_table"));
    // An empty selection is no error.
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("know_design_table"));
    s.set_field_text("f_dt_filter", "Outer");
    select(&mut s, "f_dt_params", 0);
    press(&mut s, "f_dt_create");
    s.ok();
    let t = &s.cx.doc.state.parameters.tables[0];
    assert_eq!(t.columns, ["Outer (mm)"]);
    assert_eq!(t.rows, [["50".to_owned()]]);
    assert_eq!(
        s.cx.doc.driver_of(&ParamRef::User(t.row)),
        None,
        "the configuration is free"
    );
    // The feature box of the dialog takes a tree pick.
    assert!(s.run("know_design_table"));
    press(&mut s, "f_dt_new");
    s.set_field(
        "f_dt_feature",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    let pad = id_of(&s, "Pad.1");
    s.click(pad, false);
    assert_eq!(
        field(&s, "f_dt_feature").map(|f| f.value),
        Some(FieldValue::Slot {
            filled: Some(Pick::Feature(pad)),
            active: false
        })
    );
    s.cancel();
}
