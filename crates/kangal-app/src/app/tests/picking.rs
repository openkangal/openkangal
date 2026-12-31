// SPDX-License-Identifier: AGPL-3.0-or-later
//! Picking, selecting and navigating in the 3D view by clicking.

use super::*;

#[test]
fn sketch_rectangle_pad_by_clicking_like_a_user() {
    let mut h = harness();
    press(&mut h, "Sketch");
    h.get_by_label("Select a plane or a planar face");
    press(&mut h, "xy plane");
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
    h.run_steps(60); // let the view turn normal to the plane

    press(&mut h, "Rectangle");
    h.get_by_label("Select or click the first point to create the rectangle");
    let (a, b) = (on_xy(&h, 0.0, 0.0), on_xy(&h, 40.0, 20.0));
    click_at(&mut h, a);
    h.get_by_label("Select or click the second point to create the rectangle");
    click_at(&mut h, b);
    assert_eq!(h.state().session.active_id(), None);

    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    h.get_by_label("Pad Definition");
    press(&mut h, "OK");

    let s = &h.state().session;
    assert_eq!(s.cx.build.shapes.len(), 1);
    let volume = s.cx.build.shapes[0].mesh.volume();
    assert!((volume - 16000.0).abs() < 160.0, "volume {volume}");
    h.get_by_label("Pad.1");
    h.get_by_label("Select an object or a command");
}

#[test]
fn picking_in_the_3d_view_selects_and_double_click_edits() {
    let mut h = harness();
    press(&mut h, "Sketch");
    // Pick the plane in the 3D view instead of the tree.
    let inside_xy = h
        .state()
        .viewport
        .screen_of(Plane::XY.point(DVec2::new(8.0, 8.0), 0.0));
    click_at(&mut h, inside_xy);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
    h.run_steps(60);
    press(&mut h, "Circle");
    let (c, r) = (on_xy(&h, 0.0, 0.0), on_xy(&h, 10.0, 0.0));
    click_at(&mut h, c);
    click_at(&mut h, r);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    assert_eq!(h.state().session.cx.build.shapes[0].solid.faces.len(), 3);

    // Click empty space, then the solid.
    click_at(&mut h, egui::pos2(300.0, 700.0));
    assert!(h.state().session.cx.selection.is_empty());
    let on_top = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(-3.0, -4.0, 20.0));
    click_at(&mut h, on_top);
    let pad = h.state().session.cx.build.members[0].0;
    assert!(
        h.state().session.cx.involves(pad),
        "a face of the pad is selected"
    );

    // Double-click opens the definition dialog.
    let again = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(-6.0, -1.0, 20.0));
    h.event(egui::Event::PointerMoved(again));
    h.run_steps(2);
    let button = |pressed| egui::Event::PointerButton {
        pos: again,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    for pressed in [true, false, true, false] {
        h.event(button(pressed));
        h.run_steps(1);
    }
    h.run_steps(3);
    h.get_by_label("Pad Definition");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
}

#[test]
fn sketch_on_the_top_face_of_a_pad_by_clicking() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    click_at(&mut h, egui::pos2(300.0, 700.0));

    press(&mut h, "Sketch");
    // Near an edge of the top face: Sketch wants a plane, so the face is
    // picked, not the edge.
    let near_edge = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(39.5, 10.0, 20.0));
    click_at(&mut h, near_edge);
    let s = &h.state().session;
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    let sketch = s.cx.active_sketch.unwrap();
    let plane = s.cx.sketch_plane(sketch).unwrap();
    assert_eq!(plane.origin.z, 20.0, "on the top face");
    h.get_by_label("Sketch.2");
}

#[test]
fn selection_filter_buttons_change_what_a_click_picks() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    click_at(&mut h, egui::pos2(300.0, 700.0));
    let pad = h.state().session.cx.build.members[0].0;
    let near_edge = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(39.5, 10.0, 20.0));

    // By default the edge wins near the border of the top face.
    click_at(&mut h, near_edge);
    let selected = |h: &Harness<'static, App>| h.state().session.cx.selection.clone();
    assert!(matches!(
        &selected(&h)[..],
        [SelItem::Sub {
            name: SubName::Edge(_),
            ..
        }]
    ));

    // Curve filter off: the face is picked instead.
    press(&mut h, "Curve Filter");
    click_at(&mut h, near_edge);
    assert!(matches!(
        &selected(&h)[..],
        [SelItem::Sub {
            name: SubName::Face(_),
            ..
        }]
    ));

    // Surface filter off as well: the whole solid.
    press(&mut h, "Surface Filter");
    click_at(&mut h, near_edge);
    assert_eq!(selected(&h), vec![SelItem::Feature(pad)]);

    // Volume filter off too: nothing to pick on the solid.
    press(&mut h, "Volume Filter");
    click_at(&mut h, near_edge);
    assert!(selected(&h).is_empty());
}

#[test]
fn picking_works_in_perspective_and_wireframe_has_no_faces() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    menu(&mut h, "View", "Render Style");
    press(&mut h, "Perspective");
    assert!(h.state().session.cx.display.perspective);
    click_at(&mut h, egui::pos2(300.0, 700.0));
    h.run_steps(3);

    // screen_of follows the perspective camera; a click there hits the face.
    let pad = h.state().session.cx.build.members[0].0;
    let centre_of_top = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(20.0, 10.0, 20.0));
    click_at(&mut h, centre_of_top);
    let s = &h.state().session;
    let [SelItem::Sub {
        name: SubName::Face(face),
        ..
    }] = &s.cx.selection[..]
    else {
        panic!("expected a face, got {:?}", s.cx.selection)
    };
    assert_eq!(face.role, kangal_core::naming::Role::EndCap);
    assert!(s.cx.involves(pad));

    // A corner, a few points off: the vertex, found through the BVH with a
    // tolerance that grows with distance in perspective.
    let corner = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(40.0, 20.0, 20.0))
        + egui::vec2(3.0, -2.0);
    click_at(&mut h, corner);
    assert!(matches!(
        &h.state().session.cx.selection[..],
        [SelItem::Sub {
            name: SubName::Vertex(_),
            ..
        }]
    ));

    // In wireframe the inside of a face is empty space: the click goes
    // through to what lies behind (here the zx plane symbol), not the face.
    press(&mut h, "Wireframe");
    click_at(&mut h, centre_of_top);
    let s = &h.state().session;
    assert!(!s.cx.involves(pad), "{:?}", s.cx.selection);
}

#[test]
fn the_tree_floats_over_the_view_collapses_hides_and_zooms() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");

    // The tree lies inside the 3D view, at its top left.
    let view = h.state().viewport.rect();
    let node = h.get_by_label("Pad.1").rect();
    assert!(view.contains_rect(node), "{node:?} inside {view:?}");
    assert!(node.left() < view.left() + 120.0);

    // Collapse PartBody: the pad and its sketch disappear from the tree.
    press(&mut h, "Collapse PartBody");
    assert!(h.query_by_label("Pad.1").is_none());
    press(&mut h, "Expand PartBody");
    h.get_by_label("Pad.1");

    // Collapse the part node, select the pad in the view, Center Graph opens
    // the branches again.
    press(&mut h, "Collapse Part1");
    assert!(h.query_by_label("xy plane").is_none());
    let pad = h.state().session.cx.build.members[0].0;
    h.state_mut().session.click(pad, false);
    menu(&mut h, "View", "Center Graph");
    h.get_by_label("Pad.1");

    // F3 hides and shows the tree.
    h.key_press(Key::F3);
    h.run_steps(3);
    assert!(h.query_by_label("Pad.1").is_none());
    h.key_press(Key::F3);
    h.run_steps(3);
    h.get_by_label("Pad.1");

    // Ctrl + wheel over the tree makes it bigger; the model zoom stays.
    let before = h.get_by_label("Pad.1").rect().height();
    let over = h.get_by_label("Pad.1").rect().center();
    let at = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(20.0, 10.0, 20.0));
    h.event(egui::Event::PointerMoved(over));
    h.run_steps(1);
    h.event(egui::Event::Zoom(1.5));
    h.run_steps(3);
    assert!(h.get_by_label("Pad.1").rect().height() > before * 1.3);
    let after = h
        .state()
        .viewport
        .screen_of(kangal_core::DVec3::new(20.0, 10.0, 20.0));
    assert!(at.distance(after) < 0.5, "the model did not zoom");
}

#[test]
fn reframe_on_from_the_tree_centres_the_feature() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    h.get_by_label("xy plane").click_secondary();
    h.run_steps(3);
    press(&mut h, "Reframe On");
    h.run_steps(90);
    let view = h.state().viewport.rect();
    // The plane symbol's corner at the origin and its far corner straddle the
    // centre of the view.
    let origin = h.state().viewport.screen_of(kangal_core::DVec3::ZERO);
    assert!(origin.distance(view.center()) < view.width() / 2.0);
    assert_eq!(
        h.state().session.cx.selected_features().collect::<Vec<_>>(),
        vec![h.state().session.cx.doc.state.features[0].id]
    );
}

#[test]
fn dragging_the_compass_turns_and_moves_the_view() {
    use crate::viewport::CompassHandle;
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    click_at(&mut h, egui::pos2(300.0, 700.0));
    let corner = kangal_core::DVec3::new(40.0, 20.0, 20.0);

    // Each knob turns the view; nothing gets selected.
    for axis in [2, 0, 1] {
        let before = h.state().viewport.screen_of(corner);
        let knob = h.state().viewport.compass_point(CompassHandle::Knob(axis));
        drag(&mut h, knob, knob + egui::vec2(60.0, 10.0));
        assert!(
            h.state().viewport.screen_of(corner).distance(before) > 10.0,
            "knob {axis}"
        );
        assert!(h.state().session.cx.selection.is_empty());
    }

    // The y axis moves the model along y with the cursor.
    let origin = h.state().viewport.screen_of(kangal_core::DVec3::ZERO);
    let on_y = h.state().viewport.compass_point(CompassHandle::Axis(1));
    let y_dir = (h.state().viewport.screen_of(kangal_core::DVec3::Y * 10.0) - origin).normalized();
    drag(&mut h, on_y, on_y + y_dir * 25.0);
    let moved = h.state().viewport.screen_of(kangal_core::DVec3::ZERO) - origin;
    assert!((moved - y_dir * 25.0).length() < 1.5, "{moved:?}");
    assert!(h.state().session.cx.selection.is_empty());
}

#[test]
fn a_rectangle_trap_selects_what_lies_inside_or_crosses_it() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    // In the Sketcher, a trap around the left half catches the left side
    // (inside), and with Intersecting also the bottom and top that cross it.
    let (a, b) = (on_xy(&h, -5.0, -5.0), on_xy(&h, 10.0, 25.0));
    drag(&mut h, a, b);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    assert_eq!(h.state().session.cx.selected_elements(sketch).len(), 1);
    press(&mut h, "Intersecting Trap");
    drag(&mut h, a, b);
    assert_eq!(h.state().session.cx.selected_elements(sketch).len(), 3);

    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    click_at(&mut h, egui::pos2(300.0, 700.0));
    let pad = h.state().session.cx.build.members[0].0;
    let screen = |h: &Harness<'static, App>, x, y, z| {
        h.state()
            .viewport
            .screen_of(kangal_core::DVec3::new(x, y, z))
    };
    // A box around the whole pad, from outside it: the pad (and the plane
    // symbols near the origin when they fit) are caught.
    press(&mut h, "Rectangle Selection Trap");
    let corners: Vec<egui::Pos2> = [0.0, 40.0]
        .into_iter()
        .flat_map(|x| {
            [0.0, 20.0]
                .into_iter()
                .flat_map(move |y| [(x, y, 0.0), (x, y, 20.0)])
        })
        .map(|(x, y, z)| screen(&h, x, y, z))
        .collect();
    let all = egui::Rect::from_points(&corners).expand(15.0);
    drag(&mut h, all.left_top(), all.right_bottom());
    assert!(h.state().session.cx.selected_features().any(|f| f == pad));

    // A small box over the middle of the top face holds no whole object.
    let mid = screen(&h, 20.0, 10.0, 20.0);
    let small = egui::Rect::from_center_size(mid, egui::vec2(10.0, 10.0));
    drag(&mut h, small.left_top(), small.right_bottom());
    assert!(!h.state().session.cx.selected_features().any(|f| f == pad));
    // A box across the right edge of the top face: Intersecting catches it.
    press(&mut h, "Intersecting Trap");
    let edge = screen(&h, 40.0, 10.0, 20.0);
    let across = egui::Rect::from_center_size(edge, egui::vec2(16.0, 16.0));
    drag(&mut h, across.left_top(), across.right_bottom());
    assert_eq!(
        h.state().session.cx.selected_features().collect::<Vec<_>>(),
        vec![pad]
    );
}

/// Presses `buttons` at `from`, moves in steps to `to`, releases them.
fn drag_with(
    h: &mut Harness<'static, App>,
    buttons: &[egui::PointerButton],
    from: egui::Pos2,
    to: egui::Pos2,
) {
    let event = |pos, button, pressed| egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(2);
    for b in buttons {
        h.event(event(from, *b, true));
        h.run_steps(1);
    }
    for k in 1..=12 {
        h.event(egui::Event::PointerMoved(from.lerp(to, k as f32 / 12.0)));
        h.run_steps(1);
    }
    for b in buttons {
        h.event(event(to, *b, false));
    }
    h.run_steps(2);
}

#[test]
fn middle_click_centres_and_the_disc_chooses_turn_or_roll() {
    use egui::PointerButton::{Middle, Primary};
    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    click_at(&mut h, egui::pos2(300.0, 700.0));
    let view = h.state().viewport.rect();

    // Middle click on a corner region of the top face: it comes to the centre.
    let point = kangal_core::DVec3::new(35.0, 15.0, 20.0);
    let at = h.state().viewport.screen_of(point);
    let middle = |pressed| egui::Event::PointerButton {
        pos: at,
        button: Middle,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(2);
    h.event(middle(true));
    h.run_steps(1);
    h.event(middle(false));
    h.run_steps(90);
    let now = h.state().viewport.screen_of(point);
    assert!(
        now.distance(view.center()) < 1.0,
        "{now:?} vs {:?}",
        view.center()
    );
    assert!(
        h.state().session.cx.selection.is_empty(),
        "a middle click selects nothing"
    );

    // Middle + left starting near the centre turns: the centre stays put, the
    // view direction changes.
    let dir = |h: &Harness<'static, App>| h.state().viewport.view_direction();
    let before = dir(&h);
    let c = view.center();
    drag_with(
        &mut h,
        &[Middle, Primary],
        c + egui::vec2(20.0, 10.0),
        c + egui::vec2(80.0, 40.0),
    );
    assert!(h.state().viewport.screen_of(point).distance(c) < 1.0);
    assert!(dir(&h).angle_between(before) > 0.1);

    // Starting outside the disc rolls: the view direction stays the same.
    let before = dir(&h);
    let edge = c + egui::vec2(view.height() * 0.45, 0.0);
    drag_with(
        &mut h,
        &[Middle, Primary],
        edge,
        c + egui::vec2(0.0, -view.height() * 0.45),
    );
    assert!(dir(&h).angle_between(before) < 1e-6);
    assert!(h.state().viewport.screen_of(point).distance(c) < 1.0);
    assert!(
        h.state().session.cx.selection.is_empty(),
        "navigation selects nothing"
    );
}

#[test]
fn sketch_elements_are_picked_and_deleted_in_the_view() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    let count = |h: &Harness<'static, App>| {
        let doc = &h.state().session.cx.doc;
        doc.sketch(sketch).unwrap().elements.len()
    };
    assert_eq!(count(&h), 4);

    // Click the middle of the bottom side, then press Delete.
    let bottom = on_xy(&h, 20.0, 0.0);
    click_at(&mut h, bottom);
    assert_eq!(h.state().session.cx.selected_elements(sketch).len(), 1);
    h.key_press(Key::Delete);
    h.run_steps(3);
    assert_eq!(count(&h), 3);

    // Clicking empty space clears the selection.
    let right = on_xy(&h, 40.0, 10.0);
    click_at(&mut h, right);
    assert_eq!(h.state().session.cx.selected_elements(sketch).len(), 1);
    let nowhere = on_xy(&h, 20.0, 10.0);
    click_at(&mut h, nowhere);
    assert!(h.state().session.cx.selection.is_empty());
}

#[test]
fn clicking_a_solid_selects_the_face_edge_or_vertex_under_the_cursor() {
    use kangal_core::command::SelItem;
    use kangal_core::naming::{Role, SubName};
    use kangal_core::DVec3;

    let mut h = harness();
    rectangle_sketch(&mut h);
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    press(&mut h, "Pad");
    press(&mut h, "OK");
    h.run_steps(60);
    let at = |h: &Harness<'static, App>, x, y, z| h.state().viewport.screen_of(DVec3::new(x, y, z));
    let picked = |h: &Harness<'static, App>| match h.state().session.cx.selection.as_slice() {
        [SelItem::Sub { name, .. }] => name.clone(),
        other => panic!("expected one face, edge or vertex, got {other:?}"),
    };

    // Middle of the top face.
    let p = at(&h, 20.0, 10.0, 20.0);
    click_at(&mut h, p);
    let SubName::Face(face) = picked(&h) else {
        panic!("expected a face")
    };
    assert_eq!(face.role, Role::EndCap);

    // Middle of the edge between the top face and the x = 40 side.
    let p = at(&h, 40.0, 10.0, 20.0);
    click_at(&mut h, p);
    let SubName::Edge(faces) = picked(&h) else {
        panic!("expected an edge")
    };
    assert!(faces.iter().any(|f| f.role == Role::EndCap));
    assert!(faces.iter().any(|f| f.role == Role::Side));

    // The corner nearest to the viewer.
    let p = at(&h, 40.0, 20.0, 20.0);
    click_at(&mut h, p);
    let SubName::Vertex(faces) = picked(&h) else {
        panic!("expected a vertex")
    };
    assert_eq!(faces.len(), 3);

    // The corner farthest from the viewer is hidden behind the solid: what is
    // in front of it is picked, never the hidden vertex itself.
    let p = at(&h, 0.0, 0.0, 0.0);
    click_at(&mut h, p);
    if let SubName::Vertex(faces) = picked(&h) {
        assert!(
            !faces.iter().all(|f| f.role != Role::EndCap),
            "a vertex on the bottom cap would be hidden"
        );
    }

    // The tree highlights the pad; Delete removes it.
    h.key_press(Key::Delete);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("delete"));
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(h.state().session.cx.build.shapes.is_empty());
}
