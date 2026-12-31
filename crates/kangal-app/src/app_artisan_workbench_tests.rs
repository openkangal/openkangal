// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Artisan workbench driven like a user: chosen in the switcher, blocks
//! from the ribbon, things of the part dragged from the tree and the 3D
//! view onto the canvas, the split, and the way back.

use super::artisan_canvas_tests::{big, drag, graph};
use super::harness_parts_tests::{tree_row, H};
use super::tests::{choose_workbench, press};
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::kittest::Queryable as _;
use kangal_core::artisan::engine::{NodeId, Value};
use kangal_core::artisan::{DIMENSION, REFERENCE};
use kangal_core::artisan_workbench::TAB;
use kangal_core::i18n::{tr, Lang};
use kangal_core::params::ParamKind;
use kangal_core::sketch::SketchEntity;
use kangal_core::DVec2;

/// A disc with the parameter `width`, in the workbench with an open graph.
fn disc_and_graph() -> H {
    let mut h = big();
    let s = &mut h.state_mut().session;
    let xy =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "xy plane");
    let xy = xy.unwrap().id;
    assert!(s.run("sketch"));
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    s.cx.doc.sketch_mut(id).unwrap().add(SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: 60.0,
    });
    assert!(s.run("exit_sketch") && s.run("pad"));
    s.ok();
    s.add_parameter_value(ParamKind::Length, Some("width"), 25.0)
        .unwrap();
    s.run("view_iso");
    h.run_steps(40);
    choose_workbench(&mut h, TAB);
    press(&mut h, tr(Lang::En, "aw_new"));
    h.run_steps(5);
    h.state_mut().session.run("fit_all");
    h.run_steps(40);
    h
}

fn middle(h: &H) -> Pos2 {
    h.state().artisan_canvas.rect().center()
}

/// The types of the blocks on the canvas.
fn types(h: &H) -> Vec<String> {
    let g = graph(h).graph;
    g.nodes.iter().map(|n| n.ty.clone()).collect()
}

/// The canvas beside another tab: an agent brings a block that lies far off
/// into view, and closes the canvas.
#[test]
fn a_canvas_outside_the_workbench_is_fitted_and_left_by_commands() {
    use kangal_core::artisan::ArtisanEdit;
    use kangal_core::interface::program_window::CanvasFill;
    let mut h = big();
    let s = &mut h.state_mut().session;
    assert!(s.run("artisan_create") && !s.in_artisan());
    let g = s.graphs()[0].0;
    let node = NodeId(s.place_block(g, "input.slider@1").unwrap());
    h.run_steps(5);
    let far = ArtisanEdit::Move {
        node,
        at: [9000.0, 9000.0],
    };
    h.state_mut().session.artisan_edit(g, &far).unwrap();
    h.run_steps(5);
    let is_seen = |h: &H| {
        let canvas = &h.state().artisan_canvas;
        let at = canvas.node_screen(node);
        at.is_some_and(|at| canvas.rect().contains_rect(at))
    };
    assert!(!is_seen(&h));
    assert!(h.state_mut().session.run("fit_graph"));
    h.run_steps(30);
    assert!(is_seen(&h));
    // It shares the window as asked, and says how it does.
    for fill in CanvasFill::ALL {
        let interface = h.state_mut().session.interface_mut();
        interface.order_canvas(fill).unwrap();
        h.run_steps(5);
        let now = h.state().session.interface().graph_canvas();
        assert_eq!(now.map(|c| c.fill), Some(fill));
        assert_eq!(h.state().artisan_canvas.fill, fill);
    }
    assert!(h.state_mut().session.run("artisan_leave"));
    h.run_steps(5);
    assert!(h.state().artisan_canvas.feature().is_none());
    assert!(h.state().session.interface().graph_canvas().is_none());
}

#[test]
fn the_ribbon_places_blocks_in_the_middle_and_leaving_goes_back() {
    let mut h = big();
    choose_workbench(&mut h, TAB);
    assert!(h.state().artisan_canvas.feature().is_none());
    assert!(h.query_by_label("Bolt circle flange").is_some());
    press(&mut h, "Slider Block");
    h.run_steps(5);
    assert_eq!(types(&h), ["input.slider@1"]);
    press(&mut h, "Expression Block");
    h.run_steps(5);
    let node = graph(&h).graph.nodes[1].id;
    let at = h.state().artisan_canvas.node_screen(node).unwrap();
    assert!(h.state().artisan_canvas.rect().contains_rect(at));
    press(&mut h, tr(Lang::En, "artisan_leave"));
    h.run_steps(5);
    assert!(h.state().artisan_canvas.feature().is_none());
    assert_eq!(h.state().session.ribbon_tab(), Some("tab_solid"));
}

#[test]
fn a_parameter_a_feature_and_a_face_are_dragged_onto_the_canvas() {
    let mut h = disc_and_graph();
    let to = middle(&h);
    let row = h.get_by_label_contains("width = ").rect().center();
    drag(&mut h, row, to, Modifiers::default());
    assert_eq!(types(&h), [DIMENSION]);

    let row = tree_row(&h, "Pad.1");
    drag(
        &mut h,
        row,
        to + eframe::egui::vec2(0.0, 150.0),
        Modifiers::default(),
    );
    assert_eq!(types(&h), [DIMENSION, REFERENCE]);

    // A face of the disc, from the middle of the view.
    let face = h.state().viewport.rect().center();
    drag(
        &mut h,
        face,
        to - eframe::egui::vec2(0.0, 150.0),
        Modifiers::default(),
    );
    assert_eq!(types(&h), [DIMENSION, REFERENCE, REFERENCE]);
    let id = h.state().artisan_canvas.feature().unwrap();
    let report = h.state().session.artisan_report(id, false).unwrap();
    let label = report.nodes[2].label.clone().unwrap();
    assert!(label.starts_with("Face of"), "{label}");
}

#[test]
fn either_side_fills_the_window() {
    let mut h = disc_and_graph();
    let width = |h: &H| h.state().artisan_canvas.rect().width();
    let split = width(&h);
    press(&mut h, tr(Lang::En, "aw_canvas"));
    h.run_steps(5);
    assert!(width(&h) > split * 1.4, "{split} {}", width(&h));
    press(&mut h, tr(Lang::En, "aw_view"));
    h.run_steps(5);
    assert!(h.state().viewport.rect().width() > 1800.0);
    press(&mut h, tr(Lang::En, "aw_split"));
    h.run_steps(5);
    assert!((width(&h) - split).abs() < 2.0);
}

/// The value of the slider `node`.
fn slider(h: &H, node: NodeId) -> f64 {
    let g = graph(h).graph;
    let v = &g.node(node).unwrap().constants["value"][0];
    v.as_number().unwrap()
}

#[test]
fn a_slider_is_dragged_on_its_block_and_the_part_follows_in_one_undo_step() {
    let mut h = big();
    choose_workbench(&mut h, TAB);
    press(&mut h, "Bolt circle flange");
    h.run_steps(5);
    let height = |h: &H| {
        let body = &h.state().session.cx.build.shapes[0].solid;
        let z = body.vertices.iter().map(|v| v.z);
        z.fold(f64::MIN, f64::max)
    };
    assert_eq!(height(&h), 18.0);
    let doc = graph(&h);
    let names = &doc.layout.names;
    let node = *names.iter().find(|n| n.1 == "Thickness").unwrap().0;
    let r = h.state().artisan_canvas.node_screen(node).unwrap();
    // The track is the row under the ports, a third of the way in.
    let from = eframe::egui::pos2(r.left() + r.width() * 0.3, r.bottom() - r.height() * 0.25);
    drag(
        &mut h,
        from,
        from + eframe::egui::vec2(r.width() * 0.3, 0.0),
        Modifiers::default(),
    );
    let v = slider(&h, node);
    assert!(v > 30.0, "{v}");
    assert!((height(&h) - v).abs() < 1e-9);
    h.state_mut().session.run("undo");
    h.run_steps(5);
    let back = h
        .state()
        .session
        .cx
        .build
        .shapes
        .first()
        .map(|_| height(&h));
    assert!(back.is_none_or(|z| z == 18.0), "one step: {back:?}");
}

#[test]
fn blocks_are_renamed_grouped_and_aligned_from_the_menu() {
    let mut h = disc_and_graph();
    for block in ["ab_slider", "ab_toggle", "ab_dropdown"] {
        assert!(h.state_mut().session.run(block));
        h.run_steps(5);
    }
    let at = |h: &H, k: usize| {
        let id = graph(h).graph.nodes[k].id;
        h.state().artisan_canvas.node_screen(id).unwrap()
    };
    // The toggle turns over with a click on its switch.
    let r = at(&h, 1);
    let switch = eframe::egui::pos2(r.center().x, r.bottom() - r.height() * 0.25);
    super::tests::click_at(&mut h, switch);
    h.run_steps(3);
    let on = graph(&h).graph.nodes[1].constants["value"].clone();
    assert_eq!(on, [Value::Bool(true)]);

    h.hover_at(middle(&h));
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    let menu = |h: &mut H, entry: &str| {
        let header = at(h, 0).center_top() + eframe::egui::vec2(0.0, 8.0);
        h.hover_at(header);
        for pressed in [true, false] {
            h.event(Event::PointerButton {
                pos: header,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::default(),
            });
            h.run_steps(1);
        }
        h.run_steps(2);
        press(h, tr(Lang::En, entry));
        h.run_steps(3);
    };
    menu(&mut h, "aw_group_selection");
    assert_eq!(graph(&h).layout.groups[0].nodes.len(), 3);
    menu(&mut h, "aw_stack");
    assert!(at(&h, 0).bottom() < at(&h, 1).top());
    assert_eq!(at(&h, 0).left(), at(&h, 2).left());
    menu(&mut h, "aw_rename");
    h.event(Event::Text("Width of slot".into()));
    h.run_steps(1);
    h.key_press(Key::Enter);
    h.run_steps(3);
    let doc = graph(&h);
    assert_eq!(doc.layout.names[&doc.graph.nodes[0].id], "Width of slot");
}
