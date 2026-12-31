// SPDX-License-Identifier: AGPL-3.0-or-later
//! Material from Test (docs/design/material-tests.md), driven as a front end
//! drives it.

use crate::command::{FieldValue, FileRequest};
use crate::session::Session;
use kangal_matdata::{Property, Quality, ROOM_TEMPERATURE};

fn open() -> Session {
    let mut s = Session::new();
    assert!(s.run("material_from_test"));
    assert_eq!(s.error, None);
    s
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

fn table(points: impl Iterator<Item = [f64; 2]>) -> String {
    let line = |[x, y]: [f64; 2]| format!("{x},{y}\n");
    "strain,stress\n".to_owned() + &points.map(line).collect::<String>()
}

/// The engineering curve of steel sheet that hardens after Swift, in %.
fn steel() -> String {
    let true_stress = |e: f64| 530.0 * (0.004 + e).powf(0.22);
    let elastic = (0..20).map(|k| {
        let s = true_stress(0.0) * f64::from(k) / 20.0;
        [100.0 * s / 200_000.0, s]
    });
    let plastic = (0..=60).map(|k| {
        let e = 0.25 * (f64::from(k) / 60.0).powi(2);
        let s = true_stress(e);
        let strain = (e + s / 200_000.0).exp_m1();
        [100.0 * strain, s / (1.0 + strain)]
    });
    table(elastic.chain(plastic))
}

#[test]
fn a_pulled_steel_becomes_a_material() {
    let mut s = open();
    choose(&mut s, "f_mt_strain", "mt_strain_percent");
    s.press("f_mt_open");
    let Some(FileRequest::Text { field, .. }) = s.cx.file_request.take() else {
        panic!("a file is asked for");
    };
    s.text_file(field, "D:/lab/dc04.csv", &steel());
    assert_eq!(s.error, None);
    assert_eq!(s.field_text("f_mt_test_name"), "dc04.csv");
    let chart = s.chart("f_mt_chart");
    assert_eq!(chart.series.len(), 2);
    assert!(s.field_text("f_mt_off").contains('%'));
    // Without a name it stays open.
    s.ok();
    assert_eq!(s.error, Some("err_mt_name"));
    s.set_field_text("f_mt_name", "Sheet, coil 12");
    s.set_field_text("f_mt_source", "Own laboratory, report 7");
    s.ok();
    assert_eq!((s.error, s.active_id()), (None, None));
    let m =
        s.cx.library
            .find("Sheet, coil 12")
            .expect("kept")
            .full_data();
    let curve = m.hardening_at(ROOM_TEMPERATURE).unwrap();
    let last = curve.points[curve.points.len() - 1];
    println!("{last:?}");
    assert!((last[0] - 0.5).abs() < 1e-9);
    assert!((last[1] / (530.0 * 0.504f64.powf(0.22)) - 1.0).abs() < 0.02);
    let young = m.isotropic_at(ROOM_TEMPERATURE).unwrap().0;
    assert!((young / 200_000.0 - 1.0).abs() < 0.01, "{young}");
    assert_eq!(m.quality(Property::StressStrain), Some(Quality::Measured));
    assert_eq!(m.stress_strain.unwrap().source, "Own laboratory, report 7");
}

#[test]
fn two_tests_of_rubber_make_one_law() {
    let mut s = open();
    choose(&mut s, "f_mt_kind", "mt_kind_rubber");
    let (c10, c01) = (0.3, 0.08);
    let strains = || (0..=10).map(|k| 0.1 * f64::from(k));
    let pulled = strains().map(|e| {
        let l: f64 = 1.0 + e;
        [e, 2.0 * (l - l.powi(-2)) * (c10 + c01 / l)]
    });
    s.set_field_text("f_mt_points", &table(pulled));
    s.press("f_mt_add");
    choose(&mut s, "f_mt_mode", "mt_mode_shear");
    s.set_field_text("f_mt_points", &table(strains().map(|e| [e, 0.76 * e])));
    choose(&mut s, "f_mt_law", "mt_law_mooney");
    assert_eq!(s.error, None);
    let sheet = s.sheet("f_mt_constants");
    let value = |name: &str| {
        let row = sheet.rows.iter().find(|r| r.cells[0].text == name);
        row.expect("a constant").cells[1]
            .text
            .parse::<f64>()
            .unwrap()
    };
    assert!((value("C10") - c10).abs() < 1e-4 && (value("C01") - c01).abs() < 1e-4);
    s.set_field_text("f_mt_name", "Seal");
    s.ok();
    assert_eq!(s.error, Some("err_mt_source"));
    s.set_field_text("f_mt_source", "Supplier");
    s.ok();
    assert_eq!(s.error, None);
    let m = s.cx.library.find("Seal").expect("kept").full_data();
    let law = m.rubber_at(ROOM_TEMPERATURE).unwrap();
    assert!((law.c01 - c01).abs() < 1e-6);
    assert!((law.bulk.unwrap() / (1000.0 * law.shear()) - 1.0).abs() < 1e-9);
    // The bulk modulus was not measured and says so.
    let bulk = m.rubber.bulk.as_ref().unwrap();
    assert_eq!(bulk.quality, Quality::Estimated);

    // Its relaxation joins the same material and leaves the rubber alone.
    assert!(s.run("material_from_test"));
    choose(&mut s, "f_mt_kind", "mt_kind_relaxation");
    choose(&mut s, "f_mt_time", "mt_time_min");
    let falls = (0..=30).map(|k| {
        let t = 0.1 * 10f64.powf(f64::from(k) / 10.0);
        [t, 0.5 + 0.2 * (-t / 3.0).exp()]
    });
    s.set_field_text("f_mt_points", &table(falls));
    s.set_field_text("f_mt_source", "Supplier");
    let row = s.list_rows("f_mt_into");
    let selected = row.iter().position(|r| r.text.as_deref() == Some("Seal"));
    let rows = row.len();
    s.set_field("f_mt_into", FieldValue::List { rows, selected });
    s.ok();
    assert_eq!(s.error, None);
    let m = s.cx.library.find("Seal").expect("kept").full_data();
    let left: f64 = (m.relaxation_at(ROOM_TEMPERATURE).unwrap().branches.iter())
        .map(|b| b[0])
        .sum();
    assert!((left - 0.2 / 0.7).abs() < 0.03, "{left}");
    assert!(m.has(Property::Rubber));
}

#[test]
fn a_bad_table_says_why() {
    let mut s = open();
    s.set_field_text("f_mt_points", "strain,stress\n0.1,ten\n");
    assert_eq!(s.error, Some("err_matw_rows"));
    s.set_field_text("f_mt_points", "0,0\n0.1,100\n");
    assert!(s.field_text("f_mt_notes").contains("6 points are needed"));
    s.set_field_text("f_mt_points[#1, #1]", "120");
    assert_eq!(s.error, None);
    s.press("f_mt_row_add");
    assert_eq!(s.sheet("f_mt_points").rows.len(), 3);
    s.ok();
    assert_eq!(s.error, Some("err_mt_no_law"));
}

/// Half swings of settled loops, in %, become the law whose yield drifts.
#[test]
fn settled_loops_become_a_special_law() {
    let mut s = open();
    choose(&mut s, "f_mt_kind", "mt_kind_cycles");
    choose(&mut s, "f_mt_strain", "mt_strain_percent");
    let swings = [0.02, 0.05, 0.1, 0.2, 0.4, 0.7, 1.0, 1.5, 2.0, 3.0];
    let loops = swings.map(|e: f64| {
        let e = 0.01 * e;
        let stress = 200.0 + 100.0 * (600.0 * e).tanh() + 160.0 * (50.0 * e).tanh();
        [100.0 * e, stress]
    });
    s.set_field_text("f_mt_points", &table(loops.into_iter()));
    assert!(s.field_text("f_mt_notes").contains("Drift not measured"));
    s.set_field_text("f_mt_name", "Cycled");
    s.set_field_text("f_mt_source", "Own laboratory");
    s.ok();
    assert_eq!(s.error, None);
    let m = s.cx.library.find("Cycled").expect("kept").full_data();
    let law = m.special_law_at(ROOM_TEMPERATURE).expect("a law");
    let first = law.number("first");
    assert!((first - 200.0).abs() < 25.0, "{first}");
    assert_eq!(m.quality(Property::SpecialLaw), Some(Quality::Measured));
}

/// A law fitted into a project library goes to its file as from the window of
/// materials: not over what somebody else wrote there meanwhile.
#[test]
fn a_project_library_changed_by_somebody_else_is_not_written_over() {
    const PLACE: &str = "D:/gearbox.kmaterials";
    let mut project = kangal_matdata::Library::new("Gearbox");
    let named = |name: &str| {
        let steel = crate::material::builtin("Steel 16MnCr5").unwrap();
        let mut m = steel.full_data();
        m.name = name.into();
        m
    };
    project.put(named("Coil 12")).unwrap();
    let mut s = Session::new();
    s.cx.library.attach(PLACE, &project.to_json()).unwrap();
    assert!(s.run("material_from_test"));
    choose(&mut s, "f_mt_strain", "mt_strain_percent");
    s.set_field_text("f_mt_points", &steel());
    s.set_field_text("f_mt_source", "Own laboratory");
    let rows = s.list_rows("f_mt_into");
    let is_coil = |t: &Option<String>| t.as_deref().is_some_and(|t| t.contains("Coil 12"));
    let selected = rows.iter().position(|r| is_coil(&r.text));
    assert!(selected.is_some());
    let rows = rows.len();
    s.set_field("f_mt_into", FieldValue::List { rows, selected });
    s.ok();
    assert_eq!(s.error, None);
    let Some(FileRequest::WriteLibraries { files }) = s.cx.file_request.take() else {
        panic!("the library is written");
    };
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].location, PLACE);
    assert_eq!(files[0].was, project.to_json());

    let as_it_was = project.to_json();
    let left = s.libraries_to_write(files.clone(), |_| Some(as_it_was.clone()));
    assert_eq!(left.len(), 1);
    project.put(named("Coil 13")).unwrap();
    let theirs = project.to_json();
    let left = s.libraries_to_write(files, |_| Some(theirs.clone()));
    assert!(left.is_empty());
    assert_eq!(s.notice, Some("note_library_changed"));
    assert!(s.cx.library.projects()[0].unwritten);
}
