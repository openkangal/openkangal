// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Part study in the window (docs/design/thin-part-case.md): a steel
//! strip of 100 by 20, held at one end, against the formulas for beams.

use crate::analysis::{Filled, FormCell, FormValues, StudyKind, Values, Weight, THIN};
use crate::analysis_state::Status;
use crate::bars::{analyse, analysis_of, choose_row, clamp, push_down, Made, LENGTH};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::edge_supports_tests::{hold, refuses_the_edge};
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

const LONG: f64 = 100.0;
const WIDE: f64 = 20.0;

/// The strip, `thick`; elements of 5 mm.
fn strip(thick: f64) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let corners = [DVec2::ZERO, DVec2::new(LONG, WIDE)];
    pad(&mut ws, false, rectangle(corners[0], corners[1]), thick);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(5.0));
    ws.ok();
    accepted(&ws);
    ws
}

/// A case that looks for the choice number `seeks`.
fn case(ws: &mut Workspace, seeks: usize) {
    assert!(begin_study(ws, "ana_case_thin_part"));
    let options = [
        "ana_seeks_stresses",
        "ana_seeks_frequencies",
        "ana_seeks_buckling",
    ];
    let options: &'static [&'static str] = Vec::leak(options.to_vec());
    let selected = seeks;
    ws.set_field("f_ana_seeks", FieldValue::Choice { options, selected });
    ws.ok();
    accepted(ws);
}

/// The end at x = 0 clamped, `force` on the other one.
fn conditions(ws: &mut Workspace, thick: f64, force: Option<(&'static str, f64)>) {
    assert!(ws.run("ana_clamp"));
    click_at(ws, DVec3::new(0.0, 0.5 * WIDE, 0.5 * thick), -DVec3::X);
    ws.ok();
    accepted(ws);
    let Some((key, value)) = force else {
        return;
    };
    assert!(ws.run("ana_force"));
    click_at(ws, DVec3::new(LONG, 0.5 * WIDE, 0.5 * thick), DVec3::X);
    ws.set_field(key, FieldValue::Number(value));
    ws.ok();
    accepted(ws);
}

fn solved(ws: &mut Workspace) -> FormValues {
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    match &a.study(id).unwrap().solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

/// In Results, where several cases are asked about.
fn choose_case(ws: &mut Workspace) {
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(ws, "f_ana_cases", "Thin Part.1");
    }
}

/// Young's modulus (MPa) and density (kg/m³) of the strip.
fn steel_of(ws: &Workspace) -> [f64; 2] {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let m = crate::analysis_state::material(a, &a.studies[0], source).unwrap();
    [m.young_modulus, m.density]
}

#[track_caller]
fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got} for {want}");
}

/// A strip stops contraction at its clamp: a few percent stiffer than a beam.
#[test]
fn a_strip_bends_and_shows_its_wall() {
    let thick = 2.0;
    let mut ws = strip(thick);
    case(&mut ws, 0);
    conditions(&mut ws, thick, Some(("f_ana_force_z", -10.0)));
    let v = solved(&mut ws);
    let [young, _] = steel_of(&ws);
    let inertia = WIDE * thick.powi(3) / 12.0;
    let sag = 10.0 * LONG.powi(3) / (3.0 * young * inertia);
    near(v.numbers["max_displacement"][0], sag, 0.04);
    // Both show the walls, not solid elements.
    for id in ["ana_quality", "ana_make_mesh"] {
        assert!(ws.run(id), "{id}: {:?}", ws.error);
        assert_eq!(ws.active_id(), Some(id));
        assert!(ws.preview.is_some());
        let elements = ws.field_text("f_ana_elements");
        assert!(elements.contains("four corners"), "{elements}");
        ws.ok();
        assert_eq!(ws.error, None);
    }
    assert_eq!(v.said[0].weight, Weight::Good, "{:?}", v.said);
    assert_eq!(v.tables["reactions"].len(), 1);
    assert_eq!(v.tables["walls"].len(), 1);

    // Results opens with the numbers, the table and a picture.
    assert!(ws.run("ana_results"));
    choose_case(&mut ws);
    assert!(ws.preview.is_some());
    assert_eq!(ws.list_rows("f_ana_thin_walls").len(), 1);
    assert!(!ws.field_text("ana_max_von_mises").is_empty());
    ws.cancel();
}

#[test]
fn a_strip_swings_and_buckles() {
    let thick = 2.0;
    let mut ws = strip(thick);
    let [young, density] = steel_of(&ws);
    let inertia = WIDE * thick.powi(3) / 12.0;
    case(&mut ws, 1);
    conditions(&mut ws, thick, None);
    let v = solved(&mut ws);
    let along = density * 1e-12 * WIDE * thick;
    let first = 3.516 / (2.0 * PI * LONG * LONG) * (young * inertia / along).sqrt();
    near(v.numbers["lowest_frequency"][0], first, 0.04);
    let rows = v.tables["modes"].len();
    assert_eq!(rows, StudyKind::MODES);
    // A click on a row shows that motion.
    assert!(ws.run("ana_results"));
    choose_case(&mut ws);
    choose_row(&mut ws, "f_ana_sought_mode_table", rows - 1);
    assert!(ws.preview.is_some());
    ws.cancel();

    case(&mut ws, 2);
    let critical = PI * PI * young * inertia / (4.0 * LONG * LONG);
    conditions(&mut ws, thick, Some(("f_ana_force_x", -critical)));
    let v = solved(&mut ws);
    near(v.numbers["load_factor"][0], 1.0, 0.04);
}

/// A block is refused with the reason, and a case without a load says so.
#[test]
fn what_cannot_be_computed_is_said() {
    let thick = 18.0;
    let mut ws = strip(thick);
    case(&mut ws, 0);
    conditions(&mut ws, thick, Some(("f_ana_force_z", -10.0)));
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(status.contains("thin"), "{status}");

    let mut ws = strip(2.0);
    case(&mut ws, 0);
    conditions(&mut ws, 2.0, None);
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(status.contains("add a load"), "{status}");
}

/// The middle of a wall has no edges to hold.
#[test]
fn a_thin_part_refuses_an_edge() {
    let thick = 2.0;
    let mut ws = strip(thick);
    case(&mut ws, 0);
    conditions(&mut ws, thick, Some(("f_ana_force_z", -10.0)));
    let line = [DVec3::X * LONG, DVec3::new(LONG, WIDE, 0.0)];
    hold(&mut ws, &line, [false, false, true]);
    refuses_the_edge(&mut ws);
}

/// The number of frequencies counts only where frequencies are looked for.
#[test]
fn settings_that_are_not_asked_for_change_nothing() {
    let usual = Filled::usual(&THIN);
    let other = usual.with("modes", 3.0).unwrap();
    let settings = |f| {
        let kind = StudyKind::Form(f);
        (kind.about().settings)(kind)
    };
    assert_eq!(settings(usual), settings(other));
    let sought = |f: Filled<_>| f.with("seeks", 1.0).unwrap();
    assert_ne!(settings(sought(usual)), settings(sought(other)));
}

/// The words kept with the solution of the current study.
fn notes(ws: &Workspace) -> String {
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    study.solution.as_ref().unwrap().notes.join("\n")
}

/// A sheet in a static study, one layer of flat elements: the result says what
/// it is worth, and Compute makes the study that fits, with what holds it.
#[test]
fn a_sheet_in_a_static_study_is_led_to_thin_part() {
    let mut ws = strip(1.0);
    conditions(&mut ws, 1.0, Some(("f_ana_force_z", -10.0)));
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cancel();
    assert!(notes(&ws).contains("Thin Part"), "{}", notes(&ws));

    assert!(ws.run("ana_compute"));
    ws.press("f_ana_as_thin");
    assert_eq!(ws.error, None);
    ws.cancel();
    let a = ws.cx.doc.analysis().unwrap();
    let made = a.studies.last().unwrap();
    assert_eq!(made.kind.command(), "ana_case_thin_part");
    assert_eq!((made.restraints.len(), made.loads.len()), (1, 1));
}

/// A bar is long and thin as well, and no sheet.
#[test]
fn a_thick_strip_is_left_alone() {
    let mut ws = strip(8.0);
    conditions(&mut ws, 8.0, Some(("f_ana_force_z", -10.0)));
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cancel();
    assert!(!notes(&ws).contains("Thin Part"), "{}", notes(&ws));
}

fn taken_as(ws: &mut Workspace, body: usize, kind: usize) {
    choose_row(ws, "f_ana_thin_bodies", body);
    let options: &'static [&'static str] =
        &["ana_thin_as_wall", "ana_thin_as_bar", "ana_thin_as_solid"];
    let selected = kind;
    ws.set_field("f_ana_thin_taken", FieldValue::Choice { options, selected });
}

/// A steel cantilever of 120 by 20 by 10, one half a solid and the other a bar.
#[test]
fn a_solid_and_a_bar_bend_as_one_beam() {
    let mut ws = analysis_of(Made::TwoBodies);
    assert!(begin_study(&mut ws, "ana_case_thin_part"));
    let has = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(has(&ws, "f_ana_thin_joint"), "asked for walls alone");
    taken_as(&mut ws, 0, 2);
    assert!(!has(&ws, "f_ana_thin_joint"));
    taken_as(&mut ws, 1, 1);
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    let v = solved(&mut ws);
    let [young, _] = steel_of(&ws);
    let sag = 100.0 * LENGTH.powi(3) / (3.0 * young * 20.0 * 1000.0 / 12.0);
    near(v.numbers["max_displacement"][0], sag, 0.03);
    let taken = &v.tables["taken"];
    assert_eq!(taken[0][1], FormCell::Text("solid".into()));
    assert_eq!(taken[1][1], FormCell::Text("bar".into()));
    assert_eq!(v.tables["bars"].len(), 1);
    assert!(v.tables["walls"].is_empty());
    assert!(ws.run("ana_results"));
    choose_case(&mut ws);
    assert!(ws.preview.is_some());
    assert_eq!(ws.list_rows("f_ana_thin_taken_as").len(), 2);
    ws.cancel();
    // What each body is taken as is kept with the study.
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
}

fn pick_choice(ws: &mut Workspace, key: &'static str, selected: usize) {
    let fields = ws.dialog().unwrap();
    let own = fields.iter().find(|f| f.key == key);
    let Some(FieldValue::Choice { options, .. }) = own.map(|f| f.value.clone()) else {
        panic!("{key} is no choice");
    };
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// The wall drawn 2 mm thick counts with 4: an eighth of the sag. It is no load.
#[test]
fn a_chosen_wall_counts_as_thick_as_typed() {
    let thick = 2.0;
    let mut ws = strip(thick);
    assert!(ws.disabled_reason("ana_chosen_wall").is_some());
    case(&mut ws, 0);
    assert!(ws.run("ana_chosen_wall"));
    click_at(&mut ws, DVec3::new(50.0, 10.0, thick), DVec3::Z);
    pick_choice(&mut ws, "f_ana_wall_thickness", 2);
    ws.set_field("f_ana_wall_thick", FieldValue::Length(4.0));
    ws.ok();
    accepted(&ws);
    conditions(&mut ws, thick, None);
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(status.contains("add a load"), "{status}");

    assert!(ws.run("ana_force"));
    click_at(&mut ws, DVec3::new(LONG, 0.5 * WIDE, 0.5 * thick), DVec3::X);
    ws.set_field("f_ana_force_z", FieldValue::Number(-10.0));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let [young, _] = steel_of(&ws);
    let sag = 10.0 * LONG.powi(3) / (3.0 * young * WIDE * 64.0 / 12.0);
    near(v.numbers["max_displacement"][0], sag, 0.05);

    // Seen before the run, and coloured by the thickness that counts.
    assert!(ws.run("ana_quality"));
    let legend = ws.overlay().legend.expect("colours");
    assert!(
        format!("{legend:?}").contains("Wall thickness"),
        "{legend:?}"
    );
    assert!(!ws.list_rows("f_ana_mesh_notes").is_empty());
    assert!(ws.field_text("f_ana_quality").starts_with("Good"));
    let first = ws.list_rows("f_ana_worst").len();
    assert_eq!(first, 12);
    choose_row(&mut ws, "f_ana_worst", 0);
    assert_eq!(ws.overlay().labels.len(), 1);
    ws.ok();
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
}
