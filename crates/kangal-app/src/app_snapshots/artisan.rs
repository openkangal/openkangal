// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures of the Artisan workbench: its start page, and ready graphs on
//! the canvas beside the part they make.

use super::*;

const SIZE: egui::Vec2 = egui::vec2(1600.0, 900.0);

fn workbench() -> Harness<'static, App> {
    let mut h = harness_sized(SIZE);
    choose_workbench(&mut h, "tab_artisan");
    h
}

/// The example titled `title`, opened from the start page.
fn example(title: &str) -> Harness<'static, App> {
    let mut h = workbench();
    press(&mut h, title);
    h.run_steps(5);
    h.state_mut().session.run("view_iso");
    h.state_mut().session.run("fit_all");
    h
}

#[test]
fn the_start_page_of_the_workbench() {
    let _gpu = gpu();
    snap(&mut workbench(), "artisan_start");
}

#[test]
fn a_flange_graph_beside_its_flange() {
    let _gpu = gpu();
    snap(&mut example("Bolt circle flange"), "artisan_flange");
}

#[test]
fn a_vase_graph_beside_its_vase() {
    let _gpu = gpu();
    snap(&mut example("Vase"), "artisan_vase");
}

/// The canvas over the whole window: the blocks with their controls.
#[test]
fn a_wheel_graph_filling_the_window() {
    let _gpu = gpu();
    let mut h = example("Toothed wheel");
    // Run times differ from run to run.
    h.state_mut().artisan_canvas.times = false;
    press(&mut h, "Canvas");
    press(&mut h, "Fit");
    snap(&mut h, "artisan_wheel_canvas");
}
