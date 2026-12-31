// SPDX-License-Identifier: AGPL-3.0-or-later
//! The material window (docs/design/materials.md, "The window"), driven as a
//! front end drives it: rows, cells, buttons and files.

use crate::command::{FieldValue, FileRequest, Sheet};
use crate::common::products::{pad, rectangle};
use crate::material::{builtin, Library, Shelf};
use crate::session::Session;
use glam::DVec2;

fn open(s: &mut Session) {
    s.click_empty();
    assert!(s.run("materials"));
    assert_eq!(s.error, None);
}

fn choose(s: &mut Session, key: &str, option: &str) {
    let row = s.dialog_row(key).map(|f| f.value);
    let Some(FieldValue::Choice { options, .. }) = row else {
        panic!("no choice {key}");
    };
    let selected = options.iter().position(|o| *o == option);
    let selected = selected.unwrap_or_else(|| panic!("{option} is not offered"));
    s.set_field(key, FieldValue::Choice { options, selected });
}

/// Finds a material with the search and clicks it.
fn pick_material(s: &mut Session, name: &str) {
    s.set_field_text("f_matw_search", name);
    let rows = s.list_rows("f_matw_tree");
    let is = |t: &Option<String>| t.as_deref() == Some(name);
    let at = rows.iter().position(|r| is(&r.text));
    let selected = Some(at.unwrap_or_else(|| panic!("{name} is not found: {rows:?}")));
    let rows = rows.len();
    s.set_field("f_matw_tree", FieldValue::List { rows, selected });
    s.set_field_text("f_matw_search", "");
    assert_eq!(s.field_text("f_mat_name"), name);
}

fn typed(s: &mut Session, key: &str, text: &str) {
    s.set_field_text(key, text);
    assert_eq!(s.error, None, "{key} = {text}");
}

fn cell<'a>(sheet: &'a Sheet, place: &str) -> &'a str {
    let (row, column) = sheet.place(place).unwrap_or_else(|| panic!("no {place}"));
    &sheet.rows[row].cells[column].text
}

/// The foot plate of a bracket with a slot, 60 x 40 x 8.
fn bracket(s: &mut Session) {
    pad(
        s,
        false,
        |s: &mut Session| {
            rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0))(s);
            rectangle(DVec2::new(20.0, 15.0), DVec2::new(40.0, 25.0))(s);
        },
        8.0,
    );
}

#[test]
fn a_data_sheet_becomes_a_material_and_goes_onto_the_part() {
    let mut s = Session::new();
    bracket(&mut s);
    open(&mut s);
    pick_material(&mut s, "Steel 42CrMo4");
    // Built-in: it is read, not changed.
    assert!(!s.field_enabled("f_mat_name"));
    s.set_field_text("f_matw_sheet[Yield strength, Value]", "900");
    assert_eq!(s.error, Some("err_field_disabled"));
    s.press("f_matw_duplicate");
    typed(&mut s, "f_mat_name", "42CrMo4, heat 7");
    typed(&mut s, "f_matw_sheet[Yield strength, Value]", "0.82 GPa");
    typed(&mut s, "f_matw_sheet[Density, Value]", "7840");
    typed(
        &mut s,
        "f_matw_sheet[Yield strength, Source]",
        "Certificate 3.1",
    );
    let sheet = s.sheet("f_matw_sheet");
    assert_eq!(cell(&sheet, "Yield strength, Unit"), "GPa");
    assert_eq!(cell(&sheet, "Yield strength, Quality"), "Entered");
    assert_eq!(cell(&sheet, "Tensile strength, Quality"), "Typical");
    // Another unit shows the same strength.
    typed(&mut s, "f_matw_sheet[Yield strength, Unit]", "MPa");
    assert_eq!(
        cell(&s.sheet("f_matw_sheet"), "Yield strength, Value"),
        "820"
    );
    s.set_field_text("f_matw_sheet[Density, Value]", "heavy");
    assert_eq!(s.error, Some("err_matw_number"));
    s.press("f_matw_apply");
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!((s.error, s.active_id()), (None, None));
    let m = s.cx.doc.state.materials.part.clone().expect("a material");
    assert_eq!((m.name.as_str(), m.density), ("42CrMo4, heat 7", 7840.0));
    assert_eq!(m.yield_strength, 820.0);
    assert_eq!(s.cx.library.recent(), ["42CrMo4, heat 7"]);
    // The part carries everything to a computer without the library.
    let text = s.document_text();
    let mut other = Session::new();
    assert!(other.opened(&text, None));
    assert_eq!(other.cx.doc.state.materials.part, Some(m.clone()));
    let source = &m.full_data().yield_strength.expect("given").source;
    assert_eq!(source, "Certificate 3.1");
    assert!(s.run("undo"));
    assert!(s.cx.doc.state.materials.part.is_none());
}

#[test]
fn a_value_still_to_be_checked_says_so_until_its_source_is_named() {
    let mut s = Session::new();
    open(&mut s);
    pick_material(&mut s, "PA6, conditioned");
    s.press("f_matw_duplicate");
    let quality = |s: &Session| cell(&s.sheet("f_matw_sheet"), "Density, Quality").to_owned();
    assert_eq!(quality(&s), "Typical, to be checked");
    typed(
        &mut s,
        "f_matw_sheet[Density, Source]",
        "Supplier's data sheet",
    );
    assert_eq!(quality(&s), "Typical");
}

#[test]
fn cancel_drops_the_changes_of_the_library() {
    let mut s = Session::new();
    open(&mut s);
    s.press("f_matw_new");
    assert_eq!(s.error, None);
    s.cancel();
    assert_eq!(s.cx.library, Library::default());
}

#[test]
fn a_table_over_temperature_is_typed_pasted_and_drawn() {
    let mut s = Session::new();
    open(&mut s);
    // One value of the modulus; those of the series 5 and 6 have a table.
    pick_material(&mut s, "Aluminium 7020-T6");
    s.press("f_matw_duplicate");
    choose(&mut s, "f_matw_page", "matw_page_curves");
    choose(&mut s, "f_matw_subject", "f_mat_young");
    // The first point has the value there was.
    s.press("f_matw_point_add");
    typed(&mut s, "f_matw_points", "20\t70000\n100\t67000\n200\t60000");
    typed(&mut s, "f_matw_points[3, #2]", "59000");
    let chart = s.chart("f_matw_chart");
    let points = [[20.0, 70_000.0], [100.0, 67_000.0], [200.0, 59_000.0]];
    assert_eq!(chart.series[0].points, points);
    assert!(!chart.x.logarithmic);
    // At 150 °C between two points; at 300 °C there is no value.
    let state = |s: &Session| cell(&s.sheet("f_matw_needs"), "Static, Material").to_owned();
    s.set_field("f_matw_temperature", FieldValue::Number(150.0));
    assert_eq!(state(&s), "Ready");
    s.set_field("f_matw_temperature", FieldValue::Number(300.0));
    assert_eq!(state(&s), "Missing: Elasticity");
    choose(&mut s, "f_matw_outside", "matw_hold");
    assert_eq!(state(&s), "Ready");
    s.press("f_matw_constant");
    s.ok();
    let m = s.cx.library.find("Aluminium 7020-T6 (2)").expect("kept");
    assert_eq!(m.young_modulus, 70_000.0);
}

#[test]
fn an_sn_curve_makes_the_material_ready_for_fatigue() {
    let mut s = Session::new();
    open(&mut s);
    // Without a strain life, which would bring a curve with it.
    pick_material(&mut s, "Aluminium 7020-T6");
    s.press("f_matw_duplicate");
    choose(&mut s, "f_matw_page", "matw_page_curves");
    choose(&mut s, "f_matw_subject", "matw_sn");
    let state = |s: &Session| cell(&s.sheet("f_matw_needs"), "Fatigue, Material").to_owned();
    assert_eq!(state(&s), "Missing: S-N curve");
    s.press("f_matw_point_add");
    // One point is no curve: the window says so and does not close.
    s.ok();
    assert_eq!(s.error, Some("err_matw_incomplete"));
    assert!(!s.field_text("f_matw_remarks").is_empty());
    typed(
        &mut s,
        "f_matw_points",
        "Cycles,Stress\n1e4,420\n1e6,270\n1e7,270.0",
    );
    assert_eq!(state(&s), "Ready");
    assert!(s.chart("f_matw_chart").x.logarithmic);
    // A second curve for a warm part.
    s.press("f_matw_curve_add");
    typed(&mut s, "f_matw_curve_temperature", "200");
    typed(&mut s, "f_matw_points[1, #2]", "380");
    let names: Vec<String> = (s.chart("f_matw_chart").series.into_iter())
        .map(|l| l.name)
        .collect();
    assert_eq!(names, ["20 \u{b0}C", "200 \u{b0}C"]);
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn limits_find_the_light_and_strong_ones_and_three_stand_side_by_side() {
    let mut s = Session::new();
    open(&mut s);
    choose(&mut s, "f_matw_page", "matw_page_find");
    s.set_field("f_matw_min_yield", FieldValue::Number(250.0));
    s.set_field("f_matw_max_density", FieldValue::Number(5000.0));
    let found = s.sheet("f_matw_found");
    let names: Vec<&str> = found
        .rows
        .iter()
        .map(|r| r.cells[0].text.as_str())
        .collect();
    assert!(names[0].starts_with("Titanium Ti-6Al-4V"), "{}", names[0]);
    assert!(names.contains(&"Aluminium 7075-T6") && !names.contains(&"Steel S355"));
    for m in crate::material::catalogue() {
        let keeps = m.yield_strength >= 250.0 && m.density <= 5000.0;
        assert_eq!(names.contains(&m.name.as_str()), keeps, "{}", m.name);
    }
    let selected = Some(0);
    s.set_field("f_matw_found", FieldValue::Table { rows: 1, selected });
    assert_eq!(s.field_text("f_mat_name"), names[0]);
    for name in ["Steel", "Oak", "Steel S355, 20 to 600 \u{b0}C"] {
        s.press("f_matw_compare");
        pick_material(&mut s, name);
    }
    s.press("f_matw_compare");
    choose(&mut s, "f_matw_page", "matw_page_compare");
    s.set_field("f_matw_temperature", FieldValue::Number(400.0));
    let sheet = s.sheet("f_matw_comparison");
    assert_eq!(sheet.columns.len(), 4);
    let hot = "Young's modulus (MPa), Steel S355, 20 to 600 \u{b0}C";
    let at = sheet
        .rows
        .iter()
        .position(|r| r.cells[0].text == "Young's modulus (MPa)");
    assert_eq!(sheet.rows[at.expect(hot)].cells[3].text, "147000");
    assert_eq!(sheet.rows[at.expect(hot)].cells[2].text, "-");
}

#[test]
fn a_project_library_is_opened_changed_and_written_back() {
    let mut project = kangal_matdata::Library::new("Gearbox");
    let mut m = builtin("Steel 16MnCr5").unwrap().full_data();
    m.name = "16MnCr5, supplier A".into();
    project.put(m).unwrap();
    let mut s = Session::new();
    open(&mut s);
    choose(&mut s, "f_matw_page", "matw_page_files");
    s.press("f_matw_project_open");
    let Some(FileRequest::Text { field, .. }) = s.cx.file_request.take() else {
        panic!("a file is asked for");
    };
    s.text_file(field, "D:/gearbox.kmaterials", &project.to_json());
    assert_eq!(s.error, None);
    assert!(s.field_text("f_matw_report").contains("1 materials"));
    pick_material(&mut s, "16MnCr5, supplier A");
    choose(&mut s, "f_matw_page", "matw_page_values");
    typed(&mut s, "f_matw_sheet[Yield strength, Value]", "640");
    s.ok();
    let Some(FileRequest::WriteLibraries { files }) = s.cx.file_request.take() else {
        panic!("the library is written");
    };
    assert_eq!(files[0].location, "D:/gearbox.kmaterials");
    let yields = |text: &str| {
        let (l, _) = kangal_matdata::Library::from_json(text).unwrap();
        l.materials()[0].basic_at(293.15).yield_strength
    };
    assert_eq!(yields(&files[0].text), 640.0);
    assert_eq!(s.cx.library.on(Shelf::Project(0)).len(), 1);

    // Somebody else changed the file while the window was open: it is not
    // written over, and said.
    let mut theirs = project.materials()[0].clone();
    theirs.name = "16MnCr5, supplier B".into();
    project.put(theirs).unwrap();
    let other = project.to_json();
    let left = s.libraries_to_write(files, |_| Some(other.clone()));
    assert!(left.is_empty());
    assert_eq!(s.notice, Some("note_library_changed"));

    // The window reads the files again and asks whose changes stay.
    let reopened = |s: &mut Session| {
        open(s);
        let Some(FileRequest::ReadTexts { field, locations }) = s.cx.file_request.take() else {
            panic!("the files are read again");
        };
        assert_eq!(locations, ["D:/gearbox.kmaterials"]);
        s.text_file(field, &locations[0], &other);
        assert!(s
            .field_text("f_matw_other")
            .contains("1 with other values, 1 not here"));
    };
    reopened(&mut s);
    s.ok();
    assert_eq!(s.error, Some("err_matw_other"));
    s.press("f_matw_other_keep");
    s.ok();
    assert_eq!(s.error, None);
    let Some(FileRequest::WriteLibraries { files }) = s.cx.file_request.take() else {
        panic!("mine is written over it");
    };
    assert_eq!(yields(&files[0].text), 640.0);
    let left = s.libraries_to_write(files, |_| Some(other.clone()));
    assert_eq!(left.len(), 1);

    reopened(&mut s);
    s.press("f_matw_other_take");
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.file_request.take().is_none(), "nothing to write");
    assert_eq!(s.cx.library.on(Shelf::Project(0)).len(), 2);
}

/// Without a document the window opens for the libraries alone.
#[test]
fn the_window_opens_without_a_document() {
    let mut ws = crate::workspace::Workspace::empty();
    assert!(ws.run("materials"));
    assert_eq!(ws.active_id(), Some("materials"));
    let has = |key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(!has("f_matw_apply") && !has("f_matw_apply_study"));
    ws.ok();
    assert_eq!(ws.active_id(), None);
}

#[test]
fn rows_of_a_spreadsheet_come_in_by_the_rule_for_names() {
    let mut s = Session::new();
    open(&mut s);
    choose(&mut s, "f_matw_page", "matw_page_files");
    let rows = "name;density [g/cm3];young [GPa];poisson\nHousing alloy;2,68;71;0,33\n";
    s.text_file("f_matw_library_file", "", rows);
    assert_eq!(s.error, None);
    s.text_file("f_matw_library_file", "", &rows.replace("2,68", "2,70"));
    assert!(s
        .field_text("f_matw_report")
        .starts_with("0 added, 0 replaced, 1"));
    choose(&mut s, "f_matw_duplicates", "matw_replace");
    s.text_file("f_matw_library_file", "", &rows.replace("2,68", "2,70"));
    assert!(s
        .field_text("f_matw_report")
        .starts_with("0 added, 1 replaced"));
    s.text_file("f_matw_library_file", "", "no table at all");
    assert_eq!(s.error, Some("err_matw_file"));
    s.press("f_matw_export_rows");
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = s.cx.file_request.take()
    else {
        panic!("a file is written");
    };
    assert_eq!(extension, "csv");
    assert!(String::from_utf8(bytes).unwrap().contains("Housing alloy"));
    s.ok();
    let m = s.cx.library.find("Housing alloy").expect("kept");
    assert!((m.density - 2700.0).abs() < 1e-9 && (m.young_modulus - 71_000.0).abs() < 1e-9);
}

#[test]
fn a_part_takes_the_values_the_library_has_now() {
    let mut s = Session::new();
    bracket(&mut s);
    open(&mut s);
    pick_material(&mut s, "PA12 (SLS)");
    s.press("f_matw_duplicate");
    typed(&mut s, "f_mat_name", "PA12, our printer");
    s.press("f_matw_apply");
    typed(&mut s, "f_matw_sheet[Density, Value]", "930");
    choose(&mut s, "f_matw_page", "matw_page_used");
    let used = s.sheet("f_matw_used");
    assert_eq!(cell(&used, "Part, Material"), "PA12, our printer");
    assert_eq!(
        cell(&used, "Part, Values"),
        "Other values than in the library"
    );
    s.press("f_matw_renew");
    assert_eq!(
        cell(&s.sheet("f_matw_used"), "Part, Values"),
        "As in the library"
    );
    s.press("f_matw_renew");
    assert_eq!(s.error, Some("err_matw_nothing_to_renew"));
    s.ok();
    assert_eq!(
        s.cx.doc.state.materials.part.as_ref().unwrap().density,
        930.0
    );
}

/// Two properties against each other: a click on a point, or on a row of the
/// table, shows the material.
#[test]
fn materials_stand_on_a_chart_and_a_click_shows_one() {
    let mut s = Session::new();
    open(&mut s);
    choose(&mut s, "f_matw_page", "matw_page_chart");
    choose(&mut s, "f_matw_map_purpose", "matw_map_stiff_plate");
    let dots = s.chart_dots("f_matw_map");
    let sheet = s.sheet("f_matw_map_rows");
    assert_eq!(dots.len(), sheet.rows.len());
    assert!(!s.field_text("f_matw_map_missing").is_empty());
    let chart = s.chart("f_matw_map");
    assert!(chart.x.logarithmic && chart.x.title.starts_with("Density"));
    // For a light plate wood is better than steel.
    let place = |name: &str| dots.iter().position(|d| d.name == name).unwrap();
    assert!(place("Oak") < place("Steel"));
    s.set_field_text(&format!("f_matw_map[#{}]", place("Oak")), "");
    assert_eq!(s.error, None);
    assert_eq!(s.field_text("f_mat_name"), "Oak");
    let chosen = s.chart_dots("f_matw_map");
    assert!(chosen[place("Oak")].is_chosen);
    assert_eq!(
        s.sheet("f_matw_map_rows").rows[place("Oak")].cells[3].text,
        "1.000"
    );
    let selected = Some(place("Steel"));
    s.set_field("f_matw_map_rows", FieldValue::Table { rows: 1, selected });
    assert_eq!(s.field_text("f_mat_name"), "Steel");
    s.set_field_text("f_matw_map[#100000]", "");
    assert_eq!(s.error, Some("err_field_disabled"));
    s.cancel();
}

/// A newer program wrote the project library while this one ran.
#[test]
fn a_library_of_a_newer_version_is_not_written_over() {
    let ours = kangal_matdata::Library::new("Gearbox").to_json();
    let newer = r#"{"format": "openkangal-materials", "version": 99, "shelves": []}"#;
    let mut s = Session::new();
    let files = vec![crate::command::LibraryFile {
        location: "D:/gearbox.kmaterials".into(),
        was: ours.clone(),
        text: ours.clone(),
    }];
    let left = s.libraries_to_write(files.clone(), |_| Some(newer.into()));
    assert!(left.is_empty());
    assert_eq!(s.notice, Some("note_library_version"));
    let said = s.notice_text().unwrap();
    assert!(
        said.contains("version 99") && said.contains("D:/gearbox"),
        "{said}"
    );
    // One that is gone is written again.
    assert_eq!(s.libraries_to_write(files, |_| None).len(), 1);
}
