// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the tool settings window: the mode row of a family clicked and
//! cycled while the tool runs, the ribbon button following it, and the
//! window's place, kept across a restart.

use super::prefs::MemoryPrefs;
use super::tests::{click_at, on_xy, press};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::sketch::SketchEntity;

fn with_prefs(prefs: &MemoryPrefs) -> Harness<'static, App> {
    let app = App::with_files(Box::new(MemoryFiles::default())).with_prefs(Box::new(prefs.clone()));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut App| app.root(ui), app);
    h.run_steps(3);
    h
}

fn sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(60);
}

fn click_xy(h: &mut Harness<'static, App>, x: f64, y: f64) {
    let pos = on_xy(h, x, y);
    click_at(h, pos);
}

fn curves(h: &Harness<'static, App>) -> Vec<SketchEntity> {
    let s = &h.state().session;
    s.cx.doc
        .sketch(s.cx.active_sketch.unwrap())
        .unwrap()
        .elements
        .iter()
        .map(|e| e.curve.clone())
        .collect()
}

fn toggled(h: &Harness<'static, App>, label: &str) -> Option<egui::accesskit::Toggled> {
    h.get_by_label(label).accesskit_node().toggled()
}

/// A real mouse drag: press, move in steps, release.
fn mouse_drag(h: &mut Harness<'static, App>, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(2);
    h.event(button(from, true));
    h.run_steps(1);
    for k in 1..=10 {
        h.event(egui::Event::PointerMoved(from.lerp(to, k as f32 / 10.0)));
        h.run_steps(1);
    }
    h.event(button(to, false));
    h.run_steps(3);
}

#[test]
fn the_mode_row_switches_circle_while_it_runs_and_the_ribbon_follows() {
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    sketcher(&mut h);
    // No tool: no window.
    assert!(h.query_by_label("Circle Settings").is_none());
    press(&mut h, "Circle");
    h.get_by_label("Circle Settings");
    assert_eq!(
        toggled(&h, "Mode: Circle"),
        Some(egui::accesskit::Toggled::True)
    );
    // In the top right corner of the view, clear of its centre, with the
    // values of the step in it.
    let window = h.state().settings.rect;
    let view = h.state().viewport.rect();
    assert!(view.contains_rect(window), "{window:?} in {view:?}");
    assert!(window.left() > view.center().x && window.top() < view.center().y);
    assert!(window.contains_rect(h.state().bar.rect));

    // A click on the second mode: the tool goes on as Three Point Circle.
    press(&mut h, "Mode: Three Point Circle");
    assert_eq!(h.state().session.active_id(), Some("circle_3pt"));
    h.get_by_label("Three Point Circle Settings");
    assert_eq!(
        toggled(&h, "Mode: Three Point Circle"),
        Some(egui::accesskit::Toggled::True)
    );
    // The family button shows the current mode.
    assert!(h.query_by_label("Circle").is_none());
    h.get_by_label("Three Point Circle");
    click_xy(&mut h, 0.0, 0.0);
    click_xy(&mut h, 10.0, 10.0);
    click_xy(&mut h, 20.0, 0.0);
    match curves(&h)[..] {
        [SketchEntity::Circle { center, radius }] => {
            assert!(center.distance(kangal_core::DVec2::new(10.0, 0.0)) < 0.5);
            assert!((radius - 10.0).abs() < 0.5);
        }
        ref other => panic!("{other:?}"),
    }
    assert!(h.query_by_label("Three Point Circle Settings").is_none());

    // The button runs the mode used last; the cycle key moves on.
    press(&mut h, "Three Point Circle");
    assert_eq!(h.state().session.active_id(), Some("circle_3pt"));
    h.key_press(Key::M);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("circle"));
    h.get_by_label("Circle Settings");
    h.key_press(Key::Escape);
    h.run_steps(3);

    // A restart with the same preferences: still Circle (used last).
    let h = with_prefs(&prefs);
    let fam = kangal_core::workbench::family("fam_circle").unwrap();
    assert_eq!(h.state().session.ribbon.current(fam), "circle");
}

#[test]
fn the_window_keeps_the_place_it_was_moved_to() {
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    sketcher(&mut h);
    press(&mut h, "Rectangle");
    let before = h.state().settings.rect;
    assert!(before.is_positive());
    // Drag it by its title bar (its left end, clear of the title text).
    h.get_by_label("Rectangle Settings");
    let title = before.left_top() + egui::vec2(12.0, 10.0);
    let moved = egui::vec2(-300.0, 250.0);
    mouse_drag(&mut h, title, title + moved);
    let after = h.state().settings.rect;
    assert!(
        (after.min - before.min - moved).length() < 3.0,
        "{before:?} -> {after:?}"
    );
    let place = h.state().settings.place.expect("the place is kept");
    // Another tool's window opens there too.
    h.key_press(Key::Escape);
    h.run_steps(3);
    press(&mut h, "Profile");
    let profile = h.state().settings.rect;
    assert!(
        (profile.right_top() - after.right_top()).length() < 1.0,
        "{profile:?} {after:?}"
    );

    // After a restart the window opens at the kept place.
    let mut h = with_prefs(&prefs);
    assert_eq!(h.state().settings.place, Some(place));
    sketcher(&mut h);
    press(&mut h, "Profile");
    let view = h.state().viewport.rect();
    let again = h.state().settings.rect;
    assert!(
        (again.right_top() - (view.right_top() + place)).length() < 3.0,
        "{again:?} {view:?} {place:?} {after:?}"
    );
}
