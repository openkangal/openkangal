// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window in the light theme, as it is on a light background
//! (docs/design/interface-customize.md, "Theme").

use super::backgrounds::{on_background, PALE_YELLOW};
use super::*;
use egui_kittest::kittest::Queryable as _;
use kangal_core::options::Background;
use kangal_core::DVec2;

fn light(size: egui::Vec2) -> Harness<'static, App> {
    let mut h = harness_sized(size);
    on_background(&mut h, Background::Light);
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    h
}

/// As it is: menus and flyouts stay open.
fn snap_open(h: &mut Harness<'static, App>, name: &str) {
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, name) {
        panic!("{message}");
    }
}

#[test]
fn part_design_in_the_light_theme() {
    let _gpu = gpu();
    let mut h = light(egui::vec2(1280.0, 800.0));
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    snap(&mut h, "light_pad_dialog");
    // The menu of the workbenches over the open dialog.
    h.get_by_role_and_label(egui::Role::Button, "Workbench")
        .click();
    snap_open(&mut h, "light_start_menu_over_a_dialog");
}

#[test]
fn the_sketcher_in_the_light_theme() {
    let _gpu = gpu();
    let mut h = light(egui::vec2(1280.0, 800.0));
    rectangle_sketch(&mut h);
    snap(&mut h, "light_sketcher");
    // A colour of the user's own, as light.
    on_background(&mut h, PALE_YELLOW);
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
    snap(&mut h, "light_sketcher_on_pale_yellow");
}

#[test]
fn the_analysis_ribbon_in_the_light_theme() {
    let _gpu = gpu();
    let mut h = light(egui::vec2(1280.0, 800.0));
    let pads = [(false, DVec2::ZERO, DVec2::new(100.0, 20.0), 10.0)];
    let text = super::super::assembly_tests::part_text("Beam", &pads);
    assert!(h.state_mut().session.opened(&text, None));
    h.run_steps(3);
    engineering::run(&mut h, "new_analysis");
    h.state_mut().session.ok();
    super::super::study_map_tests::study_on_all(&mut h, kangal_core::analysis::StudyKind::Static);
    h.run_steps(60);
    snap(&mut h, "light_analysis_ribbon");
}

/// The tree lies on the view: its rows are read there when the window is
/// light by choice and the view is dark.
#[test]
fn a_light_window_around_a_dark_view() {
    let _gpu = gpu();
    let mut h = harness();
    assert!(h.state_mut().session.run("theme_light"));
    crossed_pads(&mut h.state_mut().session);
    h.run_steps(3);
    snap(&mut h, "light_window_dark_view");
}
