// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshots of the sketcher: constraints, dimensions, element types
//! and the layout benchmark.

use super::*;

/// The rotation disc and centre of rotation while rolling (middle + left
/// dragged from outside the disc), buttons still held.
#[test]
fn rotation_disc_while_rolling() {
    let _gpu = gpu();
    let mut h = harness();
    *h.state_mut().session = crate::viewport::tests::l_part();
    h.state_mut().session.run("fit_all");
    h.run_steps(90);
    let c = h.state().viewport.rect().center();
    let from = c + egui::vec2(330.0, 0.0);
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(2);
    for button in [egui::PointerButton::Middle, egui::PointerButton::Primary] {
        h.event(egui::Event::PointerButton {
            pos: from,
            button,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
        h.run_steps(1);
    }
    for k in 1..=10 {
        let a = k as f32 * 0.05;
        h.event(egui::Event::PointerMoved(
            c + egui::vec2(a.cos(), -a.sin()) * 330.0,
        ));
        h.run_steps(1);
    }
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "rotation_disc_while_rolling") {
        panic!("{message}");
    }
}

/// Dimensions in the Sketcher: two lengths, a diameter and an angle, with the
/// rectangle's own constraint symbols.
#[test]
fn sketch_dimensions() {
    use kangal_core::command::FieldValue;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("rectangle");
        s.point(DVec2::new(0.0, 0.0), 0.0);
        s.point(DVec2::new(40.0, 20.0), 0.0);
        s.run("circle");
        s.point(DVec2::new(62.0, 10.0), 0.0);
        s.point(DVec2::new(68.0, 10.0), 0.0);
        s.run("line");
        s.point(DVec2::new(0.0, -15.0), 0.0);
        s.point(DVec2::new(25.0, -30.0), 0.0);
        let sketch = s.cx.active_sketch.unwrap();
        let ids: Vec<_> =
            s.cx.doc
                .sketch(sketch)
                .unwrap()
                .elements
                .iter()
                .map(|e| e.id)
                .collect();
        let dialog = |s: &mut Session, picks: &[usize], key: &str| {
            s.click_empty();
            for (k, i) in picks.iter().enumerate() {
                s.click_element(ids[*i], k > 0);
            }
            s.run("constraint_dialog");
            s.set_field(key, FieldValue::Bool(true));
            s.ok();
        };
        dialog(s, &[0], "c_length");
        dialog(s, &[1], "c_length");
        dialog(s, &[4], "c_diameter");
        dialog(s, &[0, 5], "c_angle");
        s.click_empty();
    }
    snap(&mut h, "sketch_dimensions");
}

/// Dimensions between two points measured along H and V: extension lines
/// along the other direction, dimension lines along the measured one.
#[test]
fn sketch_h_v_dimensions() {
    use kangal_core::command::FieldValue;
    use kangal_core::sketch::Ref;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let mut points = Vec::new();
        for p in [DVec2::new(30.0, 15.0), DVec2::new(60.0, -12.0)] {
            s.run("point");
            s.point(p, 0.0);
            s.cancel();
            let sketch = s.cx.active_sketch.unwrap();
            points.push(Ref::start(
                s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id,
            ));
        }
        const MEASURES: [&str; 3] = ["measure_true", "measure_h", "measure_v"];
        let dimension = |s: &mut Session, mode: usize, a: Ref, b: Ref| {
            s.run("constraint");
            s.set_field(
                "constraint_measure",
                FieldValue::Choice {
                    options: &MEASURES,
                    selected: mode,
                },
            );
            s.click_point(a, false);
            s.click_point(b, false);
            // Its value where the view puts it.
            s.cancel();
        };
        dimension(s, 1, points[0], Ref::ORIGIN);
        dimension(s, 2, points[0], Ref::ORIGIN);
        dimension(s, 1, points[1], points[0]);
        dimension(s, 2, points[1], Ref::ORIGIN);
        s.click_empty();
    }
    snap(&mut h, "sketch_h_v_dimensions");
}

/// A length dimension being placed: it follows the cursor (light blue).
#[test]
fn dimension_being_placed() {
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("rectangle");
        s.point(DVec2::new(0.0, 0.0), 0.0);
        s.point(DVec2::new(40.0, 20.0), 0.0);
        let sketch = s.cx.active_sketch.unwrap();
        let bottom = s.cx.doc.sketch(sketch).unwrap().elements[0].id;
        s.run("constraint");
        s.click_element(bottom, false);
    }
    h.run_steps(90);
    let at = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(28.0, -9.0, 0.0));
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "dimension_being_placed") {
        panic!("{message}");
    }
}

/// A line being drawn, its values in the tool's window: the end point's
/// H, V and angle follow the cursor, the length (40 mm) is typed and locked.
#[test]
fn sketch_value_fields() {
    use kangal_core::command::FieldValue;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("line");
        s.point(DVec2::new(10.0, 10.0), 0.0);
        s.set_live("lf_length", Some(FieldValue::Length(40.0)));
        s.hover(DVec2::new(60.0, 50.0), 0.0);
    }
    snap(&mut h, "sketch_value_fields");
}

/// The constraint dialog with its selection boxes: a line and the H axis
/// picked, the third box waiting; the axis drawn selected.
#[test]
fn constraint_dialog_with_selection_boxes() {
    use kangal_core::sketch::Ref;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("line");
        s.point(DVec2::new(10.0, 10.0), 0.0);
        s.point(DVec2::new(40.0, 25.0), 0.0);
        let sketch = s.cx.active_sketch.unwrap();
        let line = s.cx.doc.sketch(sketch).unwrap().elements[0].id;
        s.click_element(line, false);
        s.click_point(Ref::H_AXIS, true);
        s.run("constraint_dialog");
    }
    snap(&mut h, "constraint_dialog_with_selection_boxes");
}

/// Element types: a standard rectangle, a construction diagonal (dashed), an
/// axis (dash-dot); the Sketch Tools toolbar shows Axis as the current mode.
#[test]
fn sketch_element_types() {
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("rectangle");
        s.point(DVec2::new(0.0, 0.0), 0.0);
        s.point(DVec2::new(40.0, 20.0), 0.0);
        s.run("element_toggle");
        s.run("line");
        s.point(DVec2::new(0.0, 0.0), 0.5);
        s.point(DVec2::new(40.0, 20.0), 0.5);
        s.run("axis");
        s.point(DVec2::new(55.0, -10.0), 0.0);
        s.point(DVec2::new(55.0, 30.0), 0.0);
    }
    snap(&mut h, "sketch_element_types");
}

/// Edges behind faces drawn faintly (Shading with Edges and Hidden Edges).
#[test]
fn hidden_edges() {
    let _gpu = gpu();
    let mut h = harness();
    crossed_pads(&mut h.state_mut().session);
    h.state_mut().session.run("view_hidden_edges");
    snap(&mut h, "hidden_edges");
}

/// Wireframe in perspective: every edge visible, far edges smaller.
#[test]
fn wireframe_in_perspective() {
    let _gpu = gpu();
    let mut h = harness();
    crossed_pads(&mut h.state_mut().session);
    let s = &mut h.state_mut().session;
    s.run("view_wireframe");
    s.run("view_perspective");
    snap(&mut h, "wireframe_in_perspective");
}

/// A selected face (filled) and edge (outlined) in orange, and the pre-highlight
/// of the vertex under the cursor.
#[test]
fn selected_face_edge_and_preselected_vertex() {
    use kangal_core::naming::{Role, SubRef};
    use kangal_core::DVec3;

    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    let s = &mut h.state_mut().session;
    s.click_empty();
    let shape = &s.cx.build.shapes[0];
    let pad = shape.feature;
    let top = (0..shape.faces.len())
        .find(|&f| shape.faces[f].role == Role::EndCap)
        .unwrap();
    let edge = (0..shape.solid.edges.len())
        .find(|&e| {
            let [a, b] = [shape.solid.edges[e].start, shape.solid.edges[e].end]
                .map(|v| shape.solid.vertices[v]);
            // The rectangle was drawn with the mouse, so compare loosely.
            a.x > 39.0 && b.x > 39.0 && a.z < 1.0 && b.z < 1.0
        })
        .unwrap();
    s.click_sub(pad, SubRef::Face(top), false);
    s.click_sub(pad, SubRef::Edge(edge), true);
    h.run_steps(90);
    let corner = h.state().viewport.screen_of(DVec3::new(40.0, 20.0, 20.0));
    h.hover_at(corner);
    h.run_steps(5);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, "selected_face_edge_and_preselected_vertex") {
        panic!("{message}");
    }
}

/// CPU side of orbiting a model of about 200 000 triangles: UI layout and the
/// 3D view's per-frame work (camera, hover picking, frame description). The GPU
/// side is `gpu::bench::scene_pass_benchmark`; kittest renders on a software
/// rasterizer, so rendering is not timed here. Run with
/// `cargo test -p kangal-app --release --features snapshots -- --ignored --nocapture orbit`.
#[test]
#[ignore = "benchmark; run explicitly"]
fn orbit_layout_benchmark() {
    use kangal_core::sketch::SketchEntity;
    use kangal_core::DVec2;
    use std::time::Instant;

    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let sketch = s.cx.active_sketch.unwrap();
        let sk = s.cx.doc.sketch_mut(sketch).unwrap();
        for i in 0..28 {
            for j in 0..29 {
                sk.add(SketchEntity::Circle {
                    center: DVec2::new(i as f64 * 12.0, j as f64 * 12.0),
                    radius: 5.0,
                });
            }
        }
        s.run("exit_sketch");
        s.run("pad");
        s.ok();
        s.click_empty();
        s.run("fit_all");
    }
    let tris = h.state().session.cx.build.shapes[0].mesh.tris.len();
    assert!(tris >= 190_000, "{tris} triangles");
    h.run_steps(60);

    // Rotation: middle and left buttons held.
    let centre = egui::pos2(640.0, 400.0);
    h.event(egui::Event::PointerMoved(centre));
    for button in [egui::PointerButton::Middle, egui::PointerButton::Primary] {
        h.event(egui::Event::PointerButton {
            pos: centre,
            button,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
    }
    let frames = 300;
    let start = Instant::now();
    for k in 0..frames {
        let p = centre + egui::vec2((k % 100) as f32 * 2.0, (k as f32 * 0.1).sin() * 20.0);
        h.event(egui::Event::PointerMoved(p));
        h.step();
    }
    let ms = start.elapsed().as_secs_f64() / frames as f64 * 1000.0;
    println!("orbit layout benchmark: {tris} triangles, {ms:.2} ms per frame");
}

/// The diagnostic colours of the Sketcher at once: a free line (white), a
/// fixed line (green), a fixed line that is already horizontal by itself, so its Fix is redundant (purple) and
/// a fixed slanted line asked to be horizontal (red; it stays where it was).
#[test]
fn sketch_status_colours() {
    use kangal_core::command::FieldValue;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        for (a, b) in [
            ((0.0, 0.0), (30.0, 4.0)),
            ((0.0, 20.0), (30.0, 26.0)),
            ((0.0, 40.0), (30.0, 40.0)),
            ((0.0, 60.0), (30.0, 72.0)),
        ] {
            s.run("line");
            s.point(DVec2::new(a.0, a.1), 0.0);
            s.point(DVec2::new(b.0, b.1), 0.0);
        }
        let sketch = s.cx.active_sketch.unwrap();
        let ids: Vec<_> =
            s.cx.doc
                .sketch(sketch)
                .unwrap()
                .elements
                .iter()
                .map(|e| e.id)
                .collect();
        let dialog = |s: &mut Session, line: usize, key: &str| {
            s.click_empty();
            s.click_element(ids[line], false);
            s.run("constraint_dialog");
            s.set_field(key, FieldValue::Bool(true));
            s.ok();
        };
        dialog(s, 1, "c_fix");
        dialog(s, 2, "c_fix");
        dialog(s, 3, "c_fix");
        dialog(s, 3, "c_horizontal");
        s.click_empty();
    }
    snap(&mut h, "sketch_status_colours");
}

/// An elongated hole, an open profile (line, tangent arc, line), an arc from
/// its centre and a point, with their constraint symbols.
#[test]
fn sketch_arcs_and_profile() {
    use kangal_core::command::FieldValue;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("elongated_hole");
        s.point(DVec2::new(0.0, 28.0), 0.0);
        s.point(DVec2::new(25.0, 28.0), 0.0);
        s.point(DVec2::new(10.0, 33.0), 0.0);
        s.run("profile");
        s.point(DVec2::new(0.0, 0.0), 0.0);
        s.point(DVec2::new(30.0, 0.0), 0.0);
        s.run("profile_tangent_arc");
        s.point(DVec2::new(30.0, 14.0), 0.0);
        s.run("profile_line");
        s.point(DVec2::new(10.0, 14.0), 0.0);
        s.double_click();
        s.run("arc");
        s.point(DVec2::new(55.0, 5.0), 0.0);
        s.point(DVec2::new(65.0, 5.0), 0.0);
        s.set_live("lf_sweep", Some(FieldValue::Angle(2.0)));
        s.run("point");
        s.point(DVec2::new(55.0, 25.0), 0.0);
    }
    snap(&mut h, "sketch_arcs_and_profile");
}

/// The pad of an elongated hole: flat and cylindrical side faces.
#[test]
fn pad_of_a_slot() {
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("elongated_hole");
        s.point(DVec2::new(0.0, 10.0), 0.0);
        s.point(DVec2::new(30.0, 10.0), 0.0);
        s.point(DVec2::new(10.0, 18.0), 0.0);
        s.run("exit_sketch");
        s.run("pad");
        s.ok();
        s.click_empty();
    }
    h.run_steps(60);
    snap(&mut h, "pad_of_a_slot");
}

/// A rectangle with a typed radius on one corner (dimensions shown, still
/// fully constrained), and another with a bevel of two typed lengths.
#[test]
fn sketch_corner_and_chamfer() {
    use kangal_core::command::FieldValue;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        let sketch = s.cx.active_sketch.unwrap();
        let side = |s: &mut Session, k: usize| s.cx.doc.sketch(sketch).unwrap().elements[k].id;
        // Rectangle one: width 40, height 20, rounded at its lower right.
        s.run("rectangle");
        s.point(DVec2::new(0.0, 0.0), 0.0);
        s.set_live("lf_width", Some(FieldValue::Length(40.0)));
        s.set_live("lf_height", Some(FieldValue::Length(20.0)));
        s.run("corner");
        let (a, b) = (side(s, 0), side(s, 1));
        s.click_element(a, false);
        s.click_element(b, false);
        s.set_live("lf_radius", Some(FieldValue::Length(6.0)));
        // Rectangle two beside it, bevelled at its upper left.
        s.run("rectangle");
        s.point(DVec2::new(60.0, 0.0), 0.0);
        s.set_live("lf_width", Some(FieldValue::Length(40.0)));
        s.set_live("lf_height", Some(FieldValue::Length(20.0)));
        s.run("chamfer");
        let (c, d) = (side(s, 7), side(s, 8));
        s.click_element(c, false);
        s.click_element(d, false);
        s.set_live("lf_length", Some(FieldValue::Length(6.0)));
        s.set_live("lf_length2", Some(FieldValue::Length(8.0)));
        s.click_empty();
    }
    h.run_steps(60);
    snap(&mut h, "sketch_corner_and_chamfer");
}

/// The Mirror dialog: a triangle in its elements box, the V axis as the mirror
/// line, the mirror image previewed.
#[test]
fn sketch_mirror() {
    use kangal_core::sketch::Ref;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("profile");
        s.point(DVec2::new(10.0, 5.0), 0.0);
        s.point(DVec2::new(40.0, 5.0), 0.0);
        s.point(DVec2::new(25.0, 30.0), 0.0);
        s.point(DVec2::new(10.0, 5.0), 0.0);
        let sketch = s.cx.active_sketch.unwrap();
        let ids: Vec<_> =
            s.cx.doc
                .sketch(sketch)
                .unwrap()
                .elements
                .iter()
                .map(|e| e.id)
                .collect();
        for (k, id) in ids.iter().enumerate() {
            s.click_element(*id, k > 0);
        }
        s.run("mirror");
        s.click_point(Ref::V_AXIS, false);
    }
    snap(&mut h, "sketch_mirror");
}
