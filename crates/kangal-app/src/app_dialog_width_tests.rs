// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dialog sizes: a dialog keeps its width when a pick fills a box, and a list
//! is as tall as its rows.

use super::tests::harness;
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::doc::FeatureId;
use kangal_core::sketch::SketchEntity;
use kangal_core::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn sketch(h: &mut Harness<'static, App>, plane: usize, curves: &[SketchEntity]) -> FeatureId {
    let s = &mut h.state_mut().session;
    s.click_empty();
    assert!(s.run("sketch"));
    let p = s.cx.doc.state.features[plane].id;
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

fn bend() -> Vec<SketchEntity> {
    vec![
        SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(20.0, 0.0),
        },
        SketchEntity::Arc {
            center: v(20.0, 10.0),
            start: v(20.0, 0.0),
            end: v(30.0, 10.0),
        },
        SketchEntity::Line {
            a: v(30.0, 10.0),
            b: v(30.0, 30.0),
        },
    ]
}

/// The dialog's buttons inside its rectangle (the ribbon has some of the
/// same names).
fn dialog_button(h: &Harness<'static, App>, label: &str) -> egui::Rect {
    let dialog = h.state().dialog_rect;
    h.get_all_by_label(label)
        .map(|n| n.rect())
        .find(|r| dialog.contains(r.center()))
        .unwrap_or_else(|| panic!("no {label} in the dialog"))
}

/// Rib keeps its width and place when the center curve is picked and a long
/// note appears; its buttons stay under the mouse.
#[test]
fn the_rib_dialog_keeps_its_width_when_a_pick_brings_a_note() {
    let mut h = harness();
    let center = sketch(&mut h, 0, &bend());
    // The profile in the plane of the center curve: the sweep crosses
    // itself, and the note says so.
    sketch(
        &mut h,
        0,
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 2.0,
        }],
    );
    h.run_steps(5);
    assert!(h.state_mut().session.run("rib"));
    h.run_steps(10);
    let (before, ok) = (h.state().dialog_rect, dialog_button(&h, "OK"));
    assert!(h.state().session.field_text("f_rib_state").is_empty());
    h.state_mut().session.click(center, false);
    h.run_steps(10);
    let note = h.state().session.field_text("f_rib_state");
    assert!(note.len() > 40, "a long note: {note}");
    let after = h.state().dialog_rect;
    assert!(
        (after.left() - before.left()).abs() < 0.5 && (after.right() - before.right()).abs() < 0.5,
        "{before:?} -> {after:?}"
    );
    assert!((dialog_button(&h, "OK").left() - ok.left()).abs() < 0.5);
}

/// Multi-sections shows "Sections" once, beside a list as tall as its rows (one
/// empty row before any section).
#[test]
fn the_multi_sections_list_is_named_once_and_as_tall_as_its_rows() {
    let mut h = harness();
    let a = sketch(
        &mut h,
        0,
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 5.0,
        }],
    );
    let b = sketch(
        &mut h,
        0,
        &[SketchEntity::Circle {
            center: v(30.0, 0.0),
            radius: 3.0,
        }],
    );
    h.state_mut().session.click_empty();
    assert!(h.state_mut().session.run("multi_sections"));
    h.run_steps(10);
    assert_eq!(h.query_all_by_label("Sections").count(), 1, "one heading");
    let name = h.get_by_label("Sections").rect();
    let gap = dialog_button(&h, "Add").top() - name.bottom();
    assert!(gap < 40.0, "an empty list is one row: {gap}");
    let top = h.state().dialog_rect.top();
    for sketch in [a, b] {
        h.state_mut().session.click(sketch, false);
        h.run_steps(5);
    }
    h.run_steps(5);
    // A dialog that would pass the end of the view moves up.
    let moved = top - h.state().dialog_rect.top();
    let grown = dialog_button(&h, "Add").top() - name.bottom() + moved;
    assert!(
        grown > gap + 15.0 && grown < gap + 60.0,
        "two rows: {gap} -> {grown}"
    );
}
