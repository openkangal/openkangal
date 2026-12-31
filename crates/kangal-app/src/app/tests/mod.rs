// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI behaviour tests: they press the same buttons and click the same pixels a
//! user would, then check what the session ended up with.

use super::*;
use crate::files::MemoryFiles;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::command::SelItem;
use kangal_core::i18n::Lang;
use kangal_core::kernel::geom::Plane;
use kangal_core::naming::SubName;
use kangal_core::workbench::{ribbon_end, WorkbenchId};
use kangal_core::DVec2;

mod constraints;
mod files;
mod picking;
mod ribbon;

/// The languages the window is tested in. Turkish (`Lang::Tr`) has no
/// translations to test.
pub(super) const UI_LANGS: &[Lang] = &[Lang::En];

pub(super) fn harness_with(files: MemoryFiles) -> Harness<'static, App> {
    harness_sized(files, egui::vec2(1280.0, 800.0))
}

pub(super) fn harness_sized(files: MemoryFiles, size: egui::Vec2) -> Harness<'static, App> {
    harness_app(App::with_files(Box::new(files)), size)
}

/// A harness for `app` (a window with recovery records, for example).
pub(super) fn harness_app(app: App, size: egui::Vec2) -> Harness<'static, App> {
    let builder = Harness::builder().with_size(size).with_step_dt(1.0 / 60.0);
    // A frame rendered by this harness (a screenshot) uses the process's
    // one test device (test_gpu.rs), never a device of its own.
    #[cfg(feature = "snapshots")]
    let builder = builder.renderer(egui_kittest::LazyRenderer::new(
        crate::app::test_gpu::renderer,
    ));
    let mut app = app;
    app.session.told_of_notices();
    let mut h = builder.build_ui_state(|ui, app: &mut App| app.root(ui), app);
    h.run_steps(3);
    h
}

pub(super) fn harness() -> Harness<'static, App> {
    harness_with(MemoryFiles::default())
}

/// Opens a top-level menu and presses one of its entries.
pub(super) fn menu(h: &mut Harness<'static, App>, menu: &str, entry: &str) {
    press(h, menu);
    press(h, entry);
}

/// Sketch on the xy plane with a rectangle from (0, 0) to (40, 20).
pub(super) fn rectangle_sketch(h: &mut Harness<'static, App>) {
    press(h, "Sketch");
    press(h, "xy plane");
    h.run_steps(60);
    press(h, "Rectangle");
    let (a, b) = (on_xy(h, 0.0, 0.0), on_xy(h, 40.0, 20.0));
    click_at(h, a);
    click_at(h, b);
}

/// Presses the button or menu entry named `label`. A command that is
/// inside a family and not on screen is reached the way a user reaches it:
/// through the family's flyout when the family has a large button, else
/// through its group's menu and the family's sub-menu.
pub(super) fn press(h: &mut Harness<'static, App>, label: &str) {
    if h.query_all_by_label(label).next().is_none() && reveal_family_command(h, label) {
        // A mode of a mode family: chosen in the tool's own window.
        return;
    }
    scroll_dialog_to(h, label);
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// Chooses the Start menu row `name` (an i18n key such as
/// `wb_generative_shape_design`) in the workbench switcher, as a user
/// does: a click on the switcher, on the row's drawer, then on the row.
pub(super) fn choose_workbench(h: &mut Harness<'static, App>, name: &str) {
    h.get_by_role_and_label(egui::Role::Button, "Workbench")
        .click();
    h.run_steps(3);
    let en = |key| kangal_core::i18n::tr(kangal_core::i18n::Lang::En, key);
    let drawer = (kangal_core::start_rows::start_menu().iter())
        .find(|c| c.entries.iter().any(|e| e.name == name))
        .unwrap_or_else(|| panic!("no drawer has the row {name}"));
    h.get_by_role_and_label(egui::Role::Button, en(drawer.name))
        .click();
    h.run_steps(5);
    h.get_by_role_and_label(egui::Role::MenuItemRadio, en(name))
        .click();
    h.run_steps(3);
}

/// A row of the open dialog scrolled out of its rows' area (a dialog
/// taller than the window: the rows scroll, the footer stays) is
/// scrolled into view with the mouse wheel over the dialog, as a user
/// would, before it is clicked or typed into.
pub(super) fn scroll_dialog_to(h: &mut Harness<'static, App>, label: &str) {
    // The footer's own buttons never scroll.
    if matches!(label, "OK" | "Cancel" | "Preview") {
        return;
    }
    for _ in 0..20 {
        let dialog = h.state().dialog_rect;
        let Some(row) = h.query_all_by_label(label).next().map(|n| n.rect()) else {
            return;
        };
        let Some(footer) = h.query_all_by_label("OK").last().map(|n| n.rect().top()) else {
            return;
        };
        if !dialog.contains(row.center()) || row.bottom() <= footer - 4.0 {
            return;
        }
        h.event(egui::Event::PointerMoved(egui::pos2(
            dialog.center().x,
            dialog.top() + 60.0,
        )));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -120.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::default(),
        });
        h.run_steps(5);
    }
}

/// Opens what hides the command named `label`, if it is in a family.
/// True when it also chose the command (a mode family's mode, picked in
/// the started tool's window).
pub(super) fn reveal_family_command(h: &mut Harness<'static, App>, label: &str) -> bool {
    let lang = Lang::En;
    // A label several commands share (Split of Part Design and of the
    // SURFACE tab, Symmetry of the Sketcher and of the surfaces) names
    // the one the ribbon shows now, else the one of the workbench in use.
    let session = &h.state().session;
    let workbench = session.cx.workbench;
    let shown: Vec<&str> = session.ribbon_layout().iter().map(|g| g.name).collect();
    let named = || {
        kangal_core::workbench::commands()
            .iter()
            .filter(|c| tr(lang, c.id) == label)
    };
    let Some(info) = named()
        .find(|c| kangal_core::ribbon::group_of(c.id).is_some_and(|g| shown.contains(&g.name)))
        .or_else(|| named().find(|c| c.workbench.is_none_or(|w| w == workbench)))
        .or_else(|| named().next())
    else {
        return false;
    };
    let Some(family) = kangal_core::workbench::family_of(info.id) else {
        return false;
    };
    // The group of the workbench on screen (a family can be in several).
    let wb = h.state().session.cx.workbench;
    let group_name = kangal_core::workbench::workbench(wb)
        .groups()
        .into_iter()
        .find(|g| g.commands.contains(&info.id))
        .map(|g| g.name)
        .or_else(|| kangal_core::ribbon::group_of(info.id).map(|g| g.name));
    if kangal_core::workbench::mode_families().contains(&family.name) {
        // A mode family has no flyout and no sub-menu: the user starts the
        // tool (its button, or its one row in the group menu) and chooses
        // the mode in the tool's own window.
        let running = h
            .state()
            .session
            .active_id()
            .is_some_and(|a| family.commands.contains(&a));
        if !running {
            let current = tr(lang, h.state().session.ribbon.current(family));
            if h.query_all_by_label(current).next().is_none() {
                if let Some(group) = group_name {
                    press(h, tr(lang, group));
                }
                h.get_by_label(tr(lang, family.name)).click();
            } else {
                h.get_by_label(current).click();
            }
            h.run_steps(3);
        }
        h.get_by_label(&format!("Mode: {label}")).click();
        h.run_steps(3);
        return true;
    }
    let arrow = family_arrow_label(lang, family);
    if h.query_all_by_label(&arrow).next().is_some() {
        h.get_by_label(&arrow).click();
    } else if let Some(group) = group_name {
        press(h, tr(lang, group));
        h.get_by_label(tr(lang, family.name)).click();
    }
    h.run_steps(3);
    false
}

pub(super) fn click_at(h: &mut Harness<'static, App>, pos: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    h.event(button(true));
    h.run_steps(1);
    h.event(button(false));
    h.run_steps(2);
}

pub(super) fn on_xy(h: &Harness<'static, App>, x: f64, y: f64) -> egui::Pos2 {
    h.state()
        .viewport
        .screen_of(Plane::XY.point(DVec2::new(x, y), 0.0))
}

/// Presses at `from`, moves in steps to `to`, releases.
pub(super) fn drag(h: &mut Harness<'static, App>, from: egui::Pos2, to: egui::Pos2) {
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
    h.run_steps(2);
}

/// Labels, roles and rectangles of every node of the accessibility tree that
/// has a rectangle.
fn nodes(h: &Harness<'static, App>) -> Vec<(String, egui::Role, egui::Rect)> {
    h.root()
        .children_recursive()
        .filter_map(|n| {
            let node = n.accesskit_node();
            let b = node.bounding_box()?;
            let rect = egui::Rect::from_min_max(
                egui::pos2(b.x0 as f32, b.y0 as f32),
                egui::pos2(b.x1 as f32, b.y1 as f32),
            );
            Some((node.label().unwrap_or_default(), node.role(), rect))
        })
        .collect()
}

/// The labels of all nodes, sorted: a multiset to compare before and after.
fn labels(h: &Harness<'static, App>) -> Vec<String> {
    let mut all: Vec<String> = nodes(h).into_iter().map(|n| n.0).collect();
    all.sort();
    all
}

/// The arrow part of a family button lies on the button by design.
pub(super) fn arrow_on_its_button(
    a: &(String, egui::Role, egui::Rect),
    b: &(String, egui::Role, egui::Rect),
) -> bool {
    let arrow = tr(Lang::En, "ribbon_family_open");
    let (small, big) = if a.2.area() < b.2.area() {
        (a, b)
    } else {
        (b, a)
    };
    small.0.ends_with(arrow) && big.2.contains_rect(small.2)
}

/// The groups of the ribbon of a workbench (its own, then the selection groups).
/// The ribbon groups of `wb`, each with the tab that shows it (None:
/// shown in every tab).
pub(super) fn ribbon_groups(wb: WorkbenchId) -> Vec<(Option<&'static str>, Toolbar)> {
    let w = workbench(wb);
    let tab_of = |g: &Toolbar| {
        w.tabs
            .iter()
            .find(|t| t.toolbars.iter().any(|x| x.name == g.name))
            .filter(|_| w.tabs.len() > 1)
            .map(|t| t.name)
    };
    let mut groups: Vec<_> = w.groups().into_iter().map(|g| (tab_of(&g), g)).collect();
    // DATA waits for a vault.
    let end = ribbon_end().iter().filter(|g| g.name != "tb_data");
    groups.extend(end.map(|g| (None, *g)));
    groups
}

/// The tabs of `wb`'s ribbon (one None for a workbench of one tab).
pub(super) fn ribbon_tab_list(wb: WorkbenchId) -> Vec<Option<&'static str>> {
    let tabs = workbench(wb).tabs;
    if tabs.len() < 2 {
        return vec![None];
    }
    tabs.iter().map(|t| Some(t.name)).collect()
}

/// The lower edge of the ribbon panel as last drawn: the top bars are
/// above it.
pub(super) fn ribbon_bottom(h: &Harness<'static, App>) -> f32 {
    h.state().docking.frame.ribbon.expect("a ribbon").bottom() + 0.5
}

/// The roles of the controls of the top bars: buttons, the ribbon's
/// tabs and the workbench switcher.
pub(super) fn is_bar_control(role: egui::Role) -> bool {
    matches!(
        role,
        egui::Role::Button | egui::Role::Tab | egui::Role::ComboBox
    )
}

/// Shows ribbon tab `tab` (nothing for None).
pub(super) fn show_tab(h: &mut Harness<'static, App>, tab: Option<&'static str>) {
    if let Some(tab) = tab {
        assert!(h.state_mut().session.set_ribbon_tab(tab), "{tab}");
        h.run_steps(3);
    }
}
