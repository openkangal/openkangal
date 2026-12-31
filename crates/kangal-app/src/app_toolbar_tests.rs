// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the toolbar docks (toolbar_dock.rs): SELECT and FILTER in the
//! bottom bar, dragging toolbars between docks, View > Toolbars, and the
//! layout surviving a restart.

use super::prefs::MemoryPrefs;
use super::tests::{click_at, drag, harness, harness_sized, press};
use super::toolbar_dock::grip_label;
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::i18n::{tr, Lang};
use kangal_core::toolbar_layout::Dock;
use kangal_core::workbench::{workbench, Item, WorkbenchId};

const SK: WorkbenchId = WorkbenchId::Sketcher;

fn in_sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(5);
}

fn with_prefs(prefs: &MemoryPrefs) -> Harness<'static, App> {
    let app = App::with_files(Box::new(MemoryFiles::default())).with_prefs(Box::new(prefs.clone()));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut App| app.root(ui), app);
    h.run_steps(3);
    h
}

fn place(h: &Harness<'static, App>, name: &str) -> Option<(Dock, usize)> {
    let wb = h.state().session.cx.workbench;
    h.state().session.ribbon.layout().place(wb, name)
}

fn rect_of(h: &Harness<'static, App>, label: &str) -> egui::Rect {
    h.get_by_label(label).rect()
}

#[test]
fn select_and_filter_are_in_the_bottom_bar_and_still_work() {
    let mut h = harness();
    in_sketcher(&mut h);
    let view = h.state().viewport.rect();
    // Not in the ribbon: at the left end of the bottom bar, before the view
    // tools, inside the view.
    let select = rect_of(&h, "SELECT");
    let filter = rect_of(&h, "FILTER");
    let point = rect_of(&h, tr(Lang::En, "filter_point"));
    let fit = rect_of(&h, tr(Lang::En, "fit_all"));
    for r in [select, filter, point, fit] {
        assert!(view.contains_rect(r), "{r:?} in {view:?}");
        assert!(r.bottom() > view.bottom() - 60.0, "{r:?}");
    }
    assert!(select.right() <= point.left() && point.right() <= fit.left());
    // The bar is centred.
    let bar = h.state().docking.frame.bottom.expect("a bottom bar");
    assert!((bar.center().x - view.center().x).abs() < 2.0, "{bar:?}");
    // A filter click changes the filter.
    let before = h.state().session.checked("filter_point");
    press(&mut h, tr(Lang::En, "filter_point"));
    assert_ne!(h.state().session.checked("filter_point"), before);
    // The arrow opens the group menu with its pin boxes, as in the ribbon.
    press(&mut h, "FILTER");
    h.get_by_label(&super::ribbon_menu::pin_label(Lang::En, "filter_curve"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    // The ribbon has only the workbench's groups.
    let ribbon: Vec<&str> = h
        .state()
        .session
        .ribbon_layout()
        .iter()
        .map(|t| t.name)
        .collect();
    let groups: Vec<&str> = workbench(SK).groups().iter().map(|g| g.name).collect();
    assert_eq!(ribbon, groups);
}

#[test]
fn dragging_a_group_name_to_the_right_edge_docks_it_and_it_survives_a_restart() {
    let prefs = MemoryPrefs::default();
    let mut h = with_prefs(&prefs);
    in_sketcher(&mut h);
    let view = h.state().viewport.rect();
    let name = rect_of(&h, "MODIFY");
    assert!(name.bottom() < view.top(), "in the ribbon");
    drag(
        &mut h,
        name.center(),
        egui::pos2(view.right() - 10.0, view.center().y),
    );
    h.run_steps(3);
    assert_eq!(place(&h, "tb_modify"), Some((Dock::Right, 0)));
    // Drawn at the right edge, a column of icons with its menu arrow; the
    // view gave way.
    let arrow = rect_of(&h, "MODIFY");
    assert!(
        arrow.left() >= 1280.0 - super::toolbar_dock::SIDE_WIDTH - 1.0,
        "{arrow:?}"
    );
    let view2 = h.state().viewport.rect();
    assert!(view2.right() <= arrow.left(), "{view2:?} {arrow:?}");
    let corner = rect_of(&h, tr(Lang::En, "corner"));
    assert!(corner.left() > view2.right(), "{corner:?}");
    // Its family buttons still work from there.
    press(&mut h, tr(Lang::En, "corner"));
    assert_eq!(h.state().session.active_id(), Some("corner"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    drop(h);
    // A restart with the same preferences: still at the right edge.
    let mut h = with_prefs(&prefs);
    in_sketcher(&mut h);
    assert_eq!(place(&h, "tb_modify"), Some((Dock::Right, 0)));
    // Back into the ribbon between CREATE and CONSTRAINTS, by its grip.
    let grip = rect_of(&h, &grip_label(Lang::En, "tb_modify"));
    let create = rect_of(&h, "CREATE");
    let constraints = rect_of(&h, "CONSTRAINTS");
    let between = egui::pos2(
        (create.right() + constraints.left()) / 2.0,
        create.center().y,
    );
    drag(&mut h, grip.center(), between);
    h.run_steps(3);
    assert_eq!(place(&h, "tb_modify"), Some((Dock::Ribbon, 1)));
    assert!(h.state().session.ribbon.layout().is_default(SK));
}

#[test]
fn a_plain_click_on_a_group_name_opens_its_menu_and_moves_nothing() {
    let mut h = harness();
    in_sketcher(&mut h);
    let name = rect_of(&h, "CONSTRAINTS");
    click_at(&mut h, name.center());
    h.get_by_label(&super::ribbon_menu::pin_label(Lang::En, "contact"));
    assert!(h.state().session.ribbon.layout().is_default(SK));
    // A tiny wobble is still a click.
    h.key_press(Key::Escape);
    h.run_steps(3);
    drag(&mut h, name.center(), name.center() + egui::vec2(2.0, 1.0));
    assert!(h.state().session.ribbon.layout().is_default(SK));
}

#[test]
fn dropping_on_the_view_floats_a_toolbar_and_dropping_it_on_a_dock_docks_it() {
    let mut h = harness();
    in_sketcher(&mut h);
    let view = h.state().viewport.rect();
    let name = rect_of(&h, "CONSTRAINTS");
    let to = view.center() + egui::vec2(-150.0, -80.0);
    drag(&mut h, name.center(), to);
    h.run_steps(3);
    assert_eq!(
        place(&h, "tb_constraint").map(|p| p.0),
        Some(Dock::Floating)
    );
    // A small window near the drop point, inside the view.
    let arrow = rect_of(&h, "CONSTRAINTS");
    assert!(view.contains_rect(arrow));
    assert!(arrow.distance_to_pos(to) < 250.0, "{arrow:?} {to:?}");
    // Its grip drops it at the start of the bottom bar.
    let grip = rect_of(&h, &grip_label(Lang::En, "tb_constraint"));
    let select = rect_of(&h, &grip_label(Lang::En, "tb_select"));
    drag(
        &mut h,
        grip.center(),
        select.left_center() - egui::vec2(4.0, 0.0),
    );
    h.run_steps(3);
    assert_eq!(place(&h, "tb_constraint"), Some((Dock::Bottom, 0)));
    // Esc while dragging cancels.
    let grip = rect_of(&h, &grip_label(Lang::En, "tb_constraint"));
    h.event(egui::Event::PointerMoved(grip.center()));
    h.run_steps(1);
    h.event(egui::Event::PointerButton {
        pos: grip.center(),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(1);
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(
            grip.center() + egui::vec2(0.0, -40.0 * k as f32),
        ));
        h.run_steps(1);
    }
    assert!(h.state().docking.drag.is_some());
    h.key_press(Key::Escape);
    h.run_steps(1);
    assert!(h.state().docking.drag.is_none());
    h.event(egui::Event::PointerButton {
        pos: grip.center() + egui::vec2(0.0, -200.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(2);
    assert_eq!(place(&h, "tb_constraint"), Some((Dock::Bottom, 0)));
}

/// Presses the button at `from` and moves to `to` without letting go.
fn drag_to(h: &mut Harness<'static, App>, from: egui::Pos2, to: egui::Pos2) {
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(1);
    pointer_button(h, from, true);
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(from.lerp(to, k as f32 / 5.0)));
        h.run_steps(1);
    }
}

fn pointer_button(h: &mut Harness<'static, App>, pos: egui::Pos2, pressed: bool) {
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(1);
}

/// Where the row of toolbar `name` is drawn.
fn bar_of(h: &Harness<'static, App>, name: &str) -> egui::Rect {
    let bars = &h.state().docking.frame.bars;
    bars.iter().find(|b| b.1 == name).expect("it is drawn").2
}

#[test]
fn a_dropped_bar_stands_where_its_ghost_hung() {
    let mut h = harness();
    in_sketcher(&mut h);
    let center = h.state().viewport.rect().center();
    let mut from = rect_of(&h, "CONSTRAINTS").center();
    // From the ribbon, then by its grip.
    for by in [egui::vec2(-150.0, -80.0), egui::vec2(60.0, 40.0)] {
        let to = center + by;
        drag_to(&mut h, from, to);
        let held = h.state().docking.drag.expect("dragging");
        pointer_button(&mut h, to, false);
        h.run_steps(3);
        let bar = bar_of(&h, "tb_constraint");
        let frame = (held.size - bar.size()) / 2.0;
        assert!(
            frame.x > 0.0 && (frame.x - frame.y).abs() < 1.0,
            "{frame:?}"
        );
        let off = (bar.min - frame) - (to - held.grab);
        assert!(off.length() < 2.0, "{bar:?} away from its ghost by {off:?}");
        from = rect_of(&h, &grip_label(Lang::En, "tb_constraint")).center();
    }
}

#[test]
fn a_floating_bar_stays_when_another_docks_and_when_the_window_shrinks() {
    let mut h = harness();
    in_sketcher(&mut h);
    let s = &mut h.state_mut().session;
    assert!(s.move_toolbar("tb_constraint", Dock::Floating, 0, [500, 200]));
    h.run_steps(5);
    let was = bar_of(&h, "tb_constraint");
    let view = h.state().viewport.rect();
    let s = &mut h.state_mut().session;
    assert!(s.move_toolbar("tb_modify", Dock::Left, 0, [0, 0]));
    h.run_steps(5);
    assert!(h.state().viewport.rect().left() > view.left());
    let now = bar_of(&h, "tb_constraint");
    assert!((now.min - was.min).length() < 1.0, "{was:?} {now:?}");
    h.set_size(egui::vec2(700.0, 420.0));
    h.run_steps(5);
    let view = h.state().viewport.rect();
    let small = bar_of(&h, "tb_constraint");
    assert!(view.contains_rect(small), "{small:?} in {view:?}");
    h.set_size(egui::vec2(1280.0, 800.0));
    h.run_steps(5);
    let back = bar_of(&h, "tb_constraint");
    assert!((back.min - was.min).length() < 1.0, "{was:?} {back:?}");
}

fn checkbox(h: &mut Harness<'static, App>, label: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, label)
        .click();
    h.run_steps(3);
}

#[test]
fn view_toolbars_hides_and_shows_toolbars_and_the_bottom_bar_and_resets() {
    let mut h = harness();
    in_sketcher(&mut h);
    press(&mut h, "View");
    press(&mut h, "Toolbars");
    // One row per toolbar of the workbench, one per dock but the ribbon.
    for t in kangal_core::toolbar_layout::toolbars_of(SK) {
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, tr(Lang::En, t.name));
    }
    for dock in ["Bottom bar", "Left edge", "Right edge", "Floating toolbars"] {
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, dock);
    }
    assert!(h
        .query_by_role_and_label(egui::accesskit::Role::CheckBox, "Ribbon")
        .is_none());
    checkbox(&mut h, "FILTER");
    assert!(!h
        .state()
        .session
        .dock_toolbars(Dock::Bottom)
        .iter()
        .any(|t| t.name == "tb_selection_filter"));
    // The menu stays open: hide the bottom bar too.
    checkbox(&mut h, "Bottom bar");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label(tr(Lang::En, "view_wireframe")).is_none());
    assert!(h.query_by_label(tr(Lang::En, "filter_point")).is_none());
    // Hidden commands stay reachable: the menus and the session.
    assert!(h.state().session.enabled("filter_point"));
    press(&mut h, "View");
    h.get_by_label(tr(Lang::En, "fit_all"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    // Reset layout brings everything back.
    press(&mut h, "View");
    press(&mut h, "Toolbars");
    press(&mut h, tr(Lang::En, "toolbars_reset"));
    h.key_press(Key::Escape);
    h.run_steps(3);
    h.get_by_label(tr(Lang::En, "view_wireframe"));
    h.get_by_label(tr(Lang::En, "filter_point"));
}

#[test]
fn the_sketcher_at_800_points_shows_more_icons_than_before() {
    let mut h = harness_sized(MemoryFiles::default(), egui::vec2(800.0, 600.0));
    in_sketcher(&mut h);
    let view = h.state().viewport.rect();
    // With SELECT and FILTER in the ribbon it shows three large icons at 800
    // points (one per group) and the last two groups in "More".
    let mut icons = 0;
    for group in workbench(SK).groups() {
        assert!(
            h.query_by_label(tr(Lang::En, group.name)).is_some(),
            "{}",
            group.name
        );
        for item in h.state().session.ribbon.pinned(&group) {
            let id = match item {
                Item::Single(id) => id,
                Item::Family(f) => h.state().session.ribbon.current(f),
            };
            if h.query_by_label(tr(Lang::En, id))
                .is_some_and(|n| n.rect().bottom() < view.top())
            {
                icons += 1;
            }
        }
    }
    assert!(icons > 3 + 3, "{icons} icons");
    assert!(h.query_by_label(tr(Lang::En, "ribbon_more")).is_none());
}

#[test]
fn a_narrow_window_puts_the_last_bottom_toolbars_in_an_overflow_menu() {
    let mut h = harness_sized(MemoryFiles::default(), egui::vec2(640.0, 480.0));
    in_sketcher(&mut h);
    let view = h.state().viewport.rect();
    let more = super::toolbar_dock::dock_more_label(Lang::En, Dock::Bottom);
    let button = rect_of(&h, &more);
    assert!(view.contains_rect(button));
    let bar = h.state().docking.frame.bottom.unwrap();
    assert!(view.contains_rect(bar), "{bar:?} in {view:?}");
    // VIEW went into it, SELECT stayed; the overflow lists VIEW's commands.
    h.get_by_label("SELECT");
    assert!(h.query_by_label(tr(Lang::En, "view_wireframe")).is_none());
    press(&mut h, &more);
    h.get_by_label("VIEW").hover();
    h.run_steps(3);
    press(&mut h, tr(Lang::En, "view_wireframe"));
    assert_eq!(h.state().session.checked("view_wireframe"), Some(true));
}
