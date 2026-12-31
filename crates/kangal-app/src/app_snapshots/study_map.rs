// SPDX-License-Identifier: AGPL-3.0-or-later
//! The study map (docs/design/study-map.md): a finished static case, a heat
//! case, and a static case that goes on from it.

use super::super::study_map_tests::{analysis, empty_analysis, rect, study_on_all};
use super::*;
use kangal_core::analysis::StudyKind;
use kangal_core::command::FieldValue;
use kangal_core::naming::SubRef;
use kangal_core::study_map::MapEdit;

pub(super) fn run(h: &mut Harness<'static, App>, id: &str) {
    assert!(h.state_mut().session.run(id), "{id}");
    h.run_steps(3);
}

pub(super) fn ok(h: &mut Harness<'static, App>) {
    h.state_mut().session.ok();
    h.run_steps(3);
    assert_eq!(h.state().session.error, None);
}

/// Clicks the face at the end `x` of the bar.
fn end(h: &mut Harness<'static, App>, x: f64) {
    let s = &mut h.state_mut().session;
    let shape = &s.cx.build.shapes[0];
    let out = if x > 0.0 { 1.0 } else { -1.0 };
    let faces = shape.solid.faces.iter();
    let found = faces.clone().position(|f| {
        let plane = f.plane();
        plane
            .is_some_and(|q| (q.x.cross(q.y).x - out).abs() < 1e-6 && (q.origin.x - x).abs() < 1e-6)
    });
    let (body, face) = (shape.feature, found.expect("the end of the bar"));
    s.click_sub(body, SubRef::Face(face), false);
}

/// A new analysis of a steel beam, held at one end and pushed down at the
/// other with 200 N.
pub(super) fn bent_beam(h: &mut Harness<'static, App>) {
    analysis(h);
    run(h, "ana_material");
    let rows = h.state().session.list_rows("f_mat_list");
    let steel = rows.iter().position(|r| r.text.as_deref() == Some("Steel"));
    let list = FieldValue::List {
        rows: rows.len(),
        selected: Some(steel.expect("steel is listed")),
    };
    h.state_mut().session.set_field("f_mat_list", list);
    ok(h);
    run(h, "ana_clamp");
    end(h, 0.0);
    ok(h);
    run(h, "ana_force");
    end(h, 100.0);
    let down = FieldValue::Number(-200.0);
    h.state_mut().session.set_field("f_ana_force_z", down);
    ok(h);
}

#[test]
fn study_map() {
    let _gpu = gpu();
    let mut h = harness_sized(egui::vec2(1400.0, 900.0));
    bent_beam(&mut h);
    let id = h.state().session.current_study().expect("a study");
    run(&mut h, "ana_map");
    let s = &mut h.state_mut().session;
    assert!(s.compute_studies(Some(id)));
    ok(&mut h);
    let heat = study_on_all(&mut h, StudyKind::HeatSteady);
    let edit = MapEdit::Add {
        kind: StudyKind::Static,
        after: Some(heat),
        at: None,
    };
    h.state_mut().session.map_edit(&edit).unwrap();
    h.run_steps(3);
    // Nothing is chosen: what the studies share comes from the source card.
    click_at(&mut h, egui::pos2(1380.0, 860.0));
    let all = rect(&h, "Show All").center();
    click_at(&mut h, all);
    snap(&mut h, "study_map");
    let interface = h.state_mut().session.interface_mut();
    assert!(interface.set("theme", &serde_json::json!("light")));
    snap(&mut h, "study_map_light");
}

/// The first study takes from the second one, whose temperatures go to a
/// third one too: nothing runs back behind a card. Then the taker is put at
/// the left, and its wire runs round.
#[test]
fn study_map_branches() {
    let _gpu = gpu();
    let mut h = harness_sized(egui::vec2(1400.0, 900.0));
    bent_beam(&mut h);
    run(&mut h, "ana_map");
    let still = h.state().session.current_study().expect("a study");
    let edit = |h: &mut Harness<'static, App>, edit: MapEdit| {
        h.state_mut().session.map_edit(&edit).unwrap()
    };
    let heat = study_on_all(&mut h, StudyKind::HeatSteady);
    let what = "temperature";
    let from = heat;
    edit(
        &mut h,
        MapEdit::Join {
            from,
            to: still,
            what,
        },
    );
    let more = MapEdit::Add {
        kind: StudyKind::Static,
        after: Some(heat),
        at: None,
    };
    edit(&mut h, more);
    h.run_steps(3);
    let show = |h: &mut Harness<'static, App>, name: &str| {
        // The corner of the map no card stands in.
        click_at(h, egui::pos2(340.0, 140.0));
        let all = rect(h, "Show All").center();
        click_at(h, all);
        snap(h, name);
    };
    show(&mut h, "study_map_branches");
    let left = vec![(still, [-400.0, 60.0])];
    edit(&mut h, MapEdit::Move(left));
    h.run_steps(3);
    show(&mut h, "study_map_way_back");
}

/// A new analysis, then a study and a source card that nothing connects yet.
#[test]
fn study_map_by_hand() {
    let _gpu = gpu();
    let mut h = harness_sized(egui::vec2(1400.0, 900.0));
    empty_analysis(&mut h);
    snap(&mut h, "study_map_empty");
    let bases = h.state().session.cx.doc.analysis().unwrap().bases();
    let (rows, at) = (bases, [-320.0, 0.0]);
    let place = MapEdit::Place { rows, at };
    let add = MapEdit::Add {
        kind: StudyKind::Static,
        after: None,
        at: Some([0.0, 0.0]),
    };
    for edit in [place, add] {
        h.state_mut().session.map_edit(&edit).unwrap();
        h.run_steps(3);
    }
    click_at(&mut h, egui::pos2(1380.0, 860.0));
    let all = rect(&h, "Show All").center();
    click_at(&mut h, all);
    snap(&mut h, "study_map_open_inputs");
}

/// The kinds of study in the menu of the workbenches.
#[test]
fn analysis_drawer() {
    use egui_kittest::kittest::Queryable as _;
    let _gpu = gpu();
    let mut h = harness_sized(egui::vec2(1400.0, 900.0));
    let open = |h: &mut Harness<'static, App>, theme: &str, name: &str| {
        let interface = h.state_mut().session.interface_mut();
        assert!(interface.set("theme", &serde_json::json!(theme)));
        h.run_steps(3);
        for label in ["Workbench", "Analysis"] {
            h.get_by_role_and_label(egui::Role::Button, label).click();
            h.run_steps(5);
        }
        snap(h, name);
        h.key_press(egui::Key::Escape);
        h.run_steps(5);
    };
    open(&mut h, "dark", "analysis_drawer");
    open(&mut h, "light", "analysis_drawer_light");
    // A click on a family's name opens it and closes the one before; the
    // drawer stays.
    for label in ["Workbench", "Analysis"] {
        h.get_by_role_and_label(egui::Role::Button, label).click();
        h.run_steps(5);
    }
    let kinds = |h: &Harness<'static, App>| {
        let has = |name| {
            h.query_by_role_and_label(egui::Role::MenuItemRadio, name)
                .is_some()
        };
        [has("Static"), has("Rotor Dynamics")]
    };
    assert_eq!(kinds(&h), [true, false]);
    for want in [[false, true], [false, false]] {
        h.get_by_role_and_label(egui::Role::Button, "VIBRATION")
            .click();
        h.run_steps(5);
        assert_eq!(kinds(&h), want);
    }
}
