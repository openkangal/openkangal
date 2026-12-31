// SPDX-License-Identifier: AGPL-3.0-or-later
//! Analysis in the window (docs/design/analysis-document.md):
//! the colour scale beside the part, the symbols under the mouse, and the
//! results file beside the document.

use super::study_map_tests::study_on_all;
use super::tests::{click_at, harness_sized};
use super::{assembly_tests, App};
use crate::files::MemoryFiles;
use eframe::egui;
use egui_kittest::Harness;
use kangal_core::analysis::StudyKind;
use kangal_core::command::{FieldValue, SymbolKind};
use kangal_core::kernel::geom::Plane;
use kangal_core::naming::SubRef;
use kangal_core::{DVec2, DVec3};

type H = Harness<'static, App>;

const PART: &str = "/work/Beam.kpart";
const ANALYSIS: &str = "/work/Beam analysis.kanalysis";

fn run(h: &mut H, id: &str) {
    assert!(h.state_mut().session.run(id), "{id}");
    settle(h);
}

fn ok(h: &mut H) {
    h.state_mut().session.ok();
    settle(h);
    assert_eq!(h.state().session.error, None);
}

/// Until a long operation is over and the camera stands.
fn settle(h: &mut H) {
    for _ in 0..2000 {
        h.run_steps(1);
        let app = h.state();
        if !app.jobs.busy() && !app.viewport.animating() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.run_steps(2);
}

/// Clicks the plane face through `p` that looks along `n`.
fn face(h: &mut H, p: DVec3, n: DVec3) {
    let s = &mut h.state_mut().session;
    let shape = &s.cx.build.shapes[0];
    let on = |q: Plane| {
        let own = q.x.cross(q.y);
        own.dot(n) > 0.999 && (p - q.origin).dot(own).abs() < 1e-6
    };
    let faces = shape.solid.faces.iter();
    let i = faces.clone().position(|f| f.plane().is_some_and(on));
    let (feature, i) = (shape.feature, i.expect("a face there"));
    s.click_sub(feature, SubRef::Face(i), false);
    h.run_steps(2);
}

/// A steel beam of 100 by 20 by 10, clamped at one end and pressed on from
/// above, in a window of the size the scale once stood on the part in.
fn loaded_beam(files: &MemoryFiles) -> H {
    let v = DVec2::new;
    let text = assembly_tests::part_text("Beam", &[(false, v(0.0, 0.0), v(100.0, 20.0), 10.0)]);
    files.files.borrow_mut().insert(PART.into(), text.clone());
    let mut h = harness_sized(files.clone(), egui::vec2(1400.0, 1025.0));
    assert!(h.state_mut().session.opened(&text, Some(PART.into())));
    settle(&mut h);
    run(&mut h, "new_analysis");
    ok(&mut h);
    study_on_all(&mut h, StudyKind::Static);
    run(&mut h, "ana_material");
    let rows = h.state().session.list_rows("f_mat_list");
    let steel = rows.iter().position(|r| r.text.as_deref() == Some("Steel"));
    let list = FieldValue::List {
        rows: rows.len(),
        selected: Some(steel.expect("steel is listed")),
    };
    h.state_mut().session.set_field("f_mat_list", list);
    ok(&mut h);
    run(&mut h, "ana_mesh");
    let size = FieldValue::Length(8.0);
    h.state_mut().session.set_field("f_ana_size", size);
    ok(&mut h);
    run(&mut h, "ana_clamp");
    face(&mut h, DVec3::ZERO, -DVec3::X);
    ok(&mut h);
    run(&mut h, "ana_pressure");
    face(&mut h, DVec3::new(0.0, 0.0, 10.0), DVec3::Z);
    let pressure = FieldValue::Number(0.1);
    h.state_mut().session.set_field("f_ana_pressure", pressure);
    ok(&mut h);
    run_view(&mut h, "view_iso");
    run_view(&mut h, "fit_all");
    h
}

#[test]
fn the_colour_scale_stands_beside_the_part() {
    let mut h = loaded_beam(&MemoryFiles::default());
    assert_eq!(h.state().viewport.legend_rect(), None);
    run(&mut h, "ana_compute");
    ok(&mut h);
    assert_eq!(h.state().session.active_id(), Some("ana_results"));
    run_view(&mut h, "fit_all");
    let app = h.state();
    let scale = app.viewport.legend_rect().expect("a scale");
    let view = app.viewport.rect();
    assert!(view.contains_rect(scale), "{scale:?} in {view:?}");
    assert!(view.right() - scale.right() < 20.0, "at the edge");
    let part = app.session.preview.as_ref().expect("the deformed part");
    for p in part.tris.iter().flat_map(|t| t.p) {
        let at = app.viewport.screen_of(p);
        assert!(!scale.contains(at), "{p} at {at:?} below {scale:?}");
    }
}

/// A view command leaves the dialog open.
fn run_view(h: &mut H, id: &str) {
    h.state_mut().session.run(id);
    settle(h);
}

#[test]
fn a_symbol_is_clicked_and_opened_in_the_view() {
    let mut h = loaded_beam(&MemoryFiles::default());
    let symbols = h.state().session.analysis_symbols();
    let load = symbols.iter().find(|s| s.kind == SymbolKind::Load);
    let load = load.expect("the pressure has a symbol").clone();
    let item = load.item.unwrap();
    // The middle of an arrow above the plate, clear of the part.
    let [a, b] = load.lines[0];
    let pos = h.state().viewport.screen_of(a.lerp(b, 0.3));
    click_at(&mut h, pos);
    assert!(h.state().session.cx.is_selected(item));
    h.run_steps(60);
    click_at(&mut h, pos);
    click_at(&mut h, pos);
    assert_eq!(h.state().session.active_id(), Some("ana_pressure"));
}

#[test]
fn the_pictures_come_back_from_the_results_file() {
    let files = MemoryFiles::default();
    let mut h = loaded_beam(&files);
    run(&mut h, "ana_compute");
    ok(&mut h);
    h.state_mut().session.cancel();
    *files.save_as.borrow_mut() = Some(ANALYSIS.into());
    run(&mut h, "save");
    let kept: Vec<String> = files.beside.borrow().keys().cloned().collect();
    assert_eq!(kept, ["/work/Beam analysis.kresults"]);
    let pictured = |h: &mut H| {
        run(h, "close");
        *files.open_location.borrow_mut() = Some(ANALYSIS.into());
        *files.stored.borrow_mut() = files.files.borrow().get(ANALYSIS).cloned();
        run(h, "open");
        run(h, "ana_results");
        let shown = h.state().session.preview.is_some();
        assert!(!h.state().session.field_text("f_ana_energy").is_empty());
        h.state_mut().session.cancel();
        shown
    };
    assert!(pictured(&mut h));
    // Damaged: the values are there, the pictures are not, no message.
    let damage = |b: &mut Vec<u8>| b.truncate(100);
    files.beside.borrow_mut().values_mut().for_each(damage);
    assert!(!pictured(&mut h));
    assert_eq!(h.state().session.notice_text(), None);
}
