// SPDX-License-Identifier: AGPL-3.0-or-later
//! Analysis and Kinematics in the window: the dialogs, trees and
//! coloured results, reached with the commands a user runs.

use super::super::study_map_tests::study_on_all;
use super::super::{assembly_tests, test_gpu};
use super::backgrounds::{on_background, DARK_RED, PALE_YELLOW};
use super::documents::harness_on;
use super::*;
use kangal_core::analysis::StudyKind;
use kangal_core::asm_constraint::{element_of_sub, Element};
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::naming::SubRef;
use kangal_core::options::Background;
use kangal_core::product::{component_of, view_id};
use kangal_core::study_map::Step;
use kangal_core::{DVec2, DVec3};

/// Runs frames until the long operation asked for is over.
pub(super) fn finish(h: &mut Harness<'static, App>) {
    let start = std::time::Instant::now();
    h.run_steps(3);
    while h.state().jobs.busy() {
        h.step();
        assert!(start.elapsed().as_secs() < 120, "never came back");
    }
    h.run_steps(5);
}

/// OK once the dialog has settled (a chosen material adds rows); the
/// dialog is gone afterwards.
pub(super) fn ok(h: &mut Harness<'static, App>) {
    h.run_steps(30);
    let open = h.state().session.active_id();
    press(h, "OK");
    finish(h);
    let s = &h.state().session;
    assert_eq!(s.error, None, "{open:?}");
    assert_ne!(s.active_id(), open, "OK closes the dialog");
}

/// The face of a body whose element `want` accepts, on component `c` (0: a
/// part).
pub(super) fn face(s: &Session, c: u64, want: impl Fn(&Element) -> bool) -> (FeatureId, SubRef) {
    for shape in &s.cx.build.shapes {
        if c != 0 && component_of(shape.feature) != c {
            continue;
        }
        for i in 0..shape.solid.faces.len() {
            if element_of_sub(shape, SubRef::Face(i)).is_some_and(|e| want(&e)) {
                return (shape.feature, SubRef::Face(i));
            }
        }
    }
    panic!("no such face on component {c}");
}

/// A plane looking along `n` whose origin lies at `at` along it.
fn plane(n: DVec3, at: f64) -> impl Fn(&Element) -> bool {
    move |e| match *e {
        Element::Plane { origin, normal } => {
            normal.dot(n) > 0.999 && (origin.dot(n) - at).abs() < 1e-6
        }
        _ => false,
    }
}

pub(super) fn round(r: f64) -> impl Fn(&Element) -> bool {
    move |e| matches!(*e, Element::Cylinder { radius, .. } if (radius - r).abs() < 1e-6)
}

pub(super) fn click(h: &mut Harness<'static, App>, at: (FeatureId, SubRef)) {
    h.state_mut().session.click_sub(at.0, at.1, false);
    h.run_steps(2);
}

pub(super) fn run(h: &mut Harness<'static, App>, id: &str) {
    assert!(h.state_mut().session.run(id), "{id}");
    finish(h);
}

/// A cantilever of 100 by 20 by 10 in steel, clamped at one end, pressed on
/// from above: Compute, then Results over the deformed shape in colours.
#[test]
fn analysis_results_of_a_cantilever() {
    let _gpu = gpu();
    let v = DVec2::new;
    let pads = [(false, v(0.0, 0.0), v(100.0, 20.0), 10.0)];
    let text = assembly_tests::part_text("Beam", &pads);
    let mut h = harness();
    assert!(h.state_mut().session.opened(&text, None));
    h.run_steps(3);
    run(&mut h, "apply_material");
    {
        let s = &mut h.state_mut().session;
        let rows = s.list_rows("f_mat_list");
        let steel = rows.iter().position(|r| r.text.as_deref() == Some("Steel"));
        let list = FieldValue::List {
            rows: rows.len(),
            selected: Some(steel.expect("steel is listed")),
        };
        s.set_field("f_mat_list", list);
    }
    ok(&mut h);
    let own = h.state().session.cx.doc.state.materials.part.clone();
    assert_eq!(own.expect("the part has a material").name, "Steel");
    run(&mut h, "new_analysis");
    ok(&mut h);
    study_on_all(&mut h, StudyKind::Static);
    run(&mut h, "ana_mesh");
    h.state_mut()
        .session
        .set_field("f_ana_size", FieldValue::Length(6.0));
    ok(&mut h);
    run(&mut h, "ana_clamp");
    let end = face(&h.state().session, 0, plane(-DVec3::X, 0.0));
    click(&mut h, end);
    ok(&mut h);
    run(&mut h, "ana_pressure");
    let top = face(&h.state().session, 0, plane(DVec3::Z, 10.0));
    click(&mut h, top);
    h.state_mut()
        .session
        .set_field("f_ana_pressure", FieldValue::Number(0.1));
    h.run_steps(3);
    h.state_mut().session.run("view_iso");
    h.state_mut().session.run("fit_all");
    snap(&mut h, "analysis_pressure_dialog");
    ok(&mut h);
    run(&mut h, "ana_compute");
    ok(&mut h);
    assert_eq!(h.state().session.active_id(), Some("ana_results"));
    // q L⁴ / (8 E I) = 2 · 100⁴ / (8 · E · 20 · 10³ / 12) with q = 2 N/mm.
    let analysis = h.state().session.cx.doc.analysis().unwrap();
    let most = analysis.studies[0].solution.as_ref().unwrap();
    let most = most.as_static().unwrap().max_displacement;
    assert!((0.065..0.085).contains(&most), "{most}");
    let shown = h.state().session.field_text("f_ana_max_displacement");
    assert!(shown.starts_with("0.07"), "{shown}");
    snap(&mut h, "analysis_results_of_a_cantilever");

    // The same with marks, arrows and the part as designed, light and dark.
    let s = &mut h.state_mut().session;
    s.set_field("f_ana_extremes", FieldValue::Bool(true));
    s.set_field("f_ana_outline", FieldValue::Bool(true));
    let rows = s.dialog().expect("Results is open");
    let arrows = rows.iter().find(|f| f.key == "f_ana_arrows");
    let Some(FieldValue::Choice { options, .. }) = arrows.map(|f| f.value) else {
        panic!("arrows are a choice");
    };
    let selected = 1;
    s.set_field("f_ana_arrows", FieldValue::Choice { options, selected });
    s.run("fit_all");
    snap(&mut h, "analysis_marks_and_arrows");
    on_background(&mut h, Background::Light);
    snap(&mut h, "analysis_marks_and_arrows_on_light");
    for (name, colour) in [
        ("analysis_marks_on_dark_red", DARK_RED),
        ("analysis_marks_on_pale_yellow", PALE_YELLOW),
    ] {
        on_background(&mut h, colour);
        snap(&mut h, name);
    }
    on_background(&mut h, Background::Light);
    // The wide tables scroll inside the dialog. The ribbon has a button of
    // this name too, above it.
    use egui_kittest::kittest::Queryable;
    let more = h.query_all_by_label("More").collect::<Vec<_>>();
    let low = |n: &egui_kittest::Node| n.rect().top();
    let of_dialog = more.iter().max_by(|a, b| low(a).total_cmp(&low(b)));
    of_dialog.expect("the dialog can show more").click();
    h.run_steps(3);
    snap(&mut h, "analysis_results_tables");
}

/// The two sides of a connection in their colours, on a light background.
#[test]
fn analysis_connection_on_a_light_background() {
    let _gpu = gpu();
    let files = MemoryFiles::default();
    let v = DVec2::new;
    // Side by side, touching in the plane x = 0.
    let blocks = [
        ("Long", v(-60.0, -50.0), v(0.0, 50.0), 20.0),
        ("Short", v(0.0, -25.0), v(60.0, 25.0), 12.0),
    ];
    for (name, a, b, high) in blocks {
        let pads = [(false, a, b, high)];
        let text = assembly_tests::part_text(name, &pads);
        let path = format!("/work/{name}.kpart");
        files.files.borrow_mut().insert(path, text);
    }
    let mut h = harness_on(files.clone());
    assembly_tests::product_by_clicks(&mut h, &files, &["Long", "Short"]);
    run(&mut h, "new_analysis");
    ok(&mut h);
    study_on_all(&mut h, StudyKind::Static);
    let s = &mut h.state_mut().session;
    // The line on the card leads to what New Analysis found.
    let a = s.cx.doc.analysis().unwrap();
    let (study, found) = (a.studies[0].id, a.connections.len());
    assert_eq!(found, 1, "the bodies touch");
    assert!(s.open_step(study, Step::Connections));
    s.run("view_iso");
    s.run("fit_all");
    on_background(&mut h, Background::Light);
    snap(&mut h, "analysis_connection_on_light");
}

/// A lever on the pin of a base: a revolute joint with an angle command, the
/// simulation at 45 degrees, then Play moves the slider by itself.
#[test]
fn kinematics_simulation_of_a_lever() {
    let _gpu = gpu();
    let v = DVec2::new;
    let files = MemoryFiles::default();
    let base = [
        (false, v(-20.0, -30.0), v(80.0, 30.0), 8.0),
        (true, v(0.0, 0.0), v(5.0, 0.0), 24.0),
    ];
    let lever = [
        (false, v(0.0, -6.0), v(60.0, 6.0), 8.0),
        (true, v(0.0, 0.0), v(10.0, 0.0), 12.0),
    ];
    for (name, pads) in [("Base", base), ("Lever", lever)] {
        let text = assembly_tests::part_text(name, &pads);
        let at = format!("/work/{name}.kpart");
        files.files.borrow_mut().insert(at, text);
    }
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .with_theme(egui::Theme::Dark)
        .renderer(test_gpu::renderer())
        .build_eframe({
            let files = files.clone();
            |cc| App::with_context(cc, Box::new(files))
        });
    h.run_steps(3);
    assembly_tests::product_by_clicks(&mut h, &files, &["Base", "Lever"]);
    finish(&mut h);
    choose_workbench(&mut h, "tab_kinematics");
    let ids: Vec<u64> = {
        let s = &h.state().session;
        let p = s.active_document().unwrap();
        s.components(p).iter().map(|c| c.id).collect()
    };
    assert_eq!(ids.len(), 2);
    h.state_mut().session.click_empty();
    h.state_mut().session.click(view_id(ids[0], 0), false);
    run(&mut h, "asm_fix");
    h.state_mut().session.click_empty();
    run(&mut h, "kin_revolute");
    for (c, want) in [
        (
            ids[0],
            Box::new(round(5.0)) as Box<dyn Fn(&Element) -> bool>,
        ),
        (ids[1], Box::new(round(10.0))),
        (ids[0], Box::new(plane(DVec3::Z, 8.0))),
        (ids[1], Box::new(plane(-DVec3::Z, 0.0))),
    ] {
        let at = face(&h.state().session, c, want);
        click(&mut h, at);
    }
    let choice = FieldValue::Choice {
        options: &[],
        selected: 1,
    };
    h.state_mut().session.set_field("f_kin_drive", choice);
    h.run_steps(3);
    h.state_mut().session.run("view_iso");
    h.state_mut().session.run("fit_all");
    snap(&mut h, "kinematics_revolute_joint_dialog");
    ok(&mut h);
    run(&mut h, "kin_simulation");
    let slider = |h: &Harness<'static, App>| {
        let rows = h.state().session.dialog().expect("the simulation dialog");
        let row = rows.into_iter().find(|f| f.key == "f_kin_value");
        row.expect("a slider").value
    };
    let FieldValue::Slider { min, max, unit, .. } = slider(&h) else {
        panic!("a slider");
    };
    let to = FieldValue::Slider {
        value: std::f64::consts::FRAC_PI_4,
        min,
        max,
        unit,
    };
    h.state_mut().session.set_field("f_kin_value", to);
    snap(&mut h, "kinematics_simulation_of_a_lever");
    press(&mut h, "Play");
    let before = slider(&h);
    h.run_steps(30);
    assert_ne!(slider(&h), before, "Play moves the mechanism");
}
