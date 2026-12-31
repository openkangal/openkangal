// SPDX-License-Identifier: AGPL-3.0-or-later
//! Four realistic parts built only by what a person does in the window. Ribbon
//! buttons are pressed, faces and edges clicked at their pixels in the 3D view,
//! values typed into dialog fields and the value bar, Tab / Enter / Esc and
//! shortcuts pressed, tree rows clicked, double-clicked and right-clicked. The
//! session is only read, for the checks; every volume is checked against a hand
//! calculation.

use super::tests::{click_at, harness, press};
use super::App;
use eframe::egui::{self, Key, Modifiers, Pos2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureKind;
use kangal_core::kernel::geom::Plane;
use kangal_core::workbench::WorkbenchId;
use kangal_core::{DVec2, DVec3};
use std::f64::consts::PI;

pub(super) type H = Harness<'static, App>;

// ---------------------------------------------------------------- helpers

/// Lets a moment pass, so the next click is not taken as a double-click and
/// view animations end.
pub(super) fn pause(h: &mut H) {
    h.run_steps(40);
}

/// Where the world point `p` is on screen; it must be inside the 3D view.
pub(super) fn screen(h: &H, p: DVec3) -> Pos2 {
    let pos = h.state().viewport.screen_of(p);
    assert!(
        h.state().viewport.rect().contains(pos),
        "{p} is off the view"
    );
    assert!(
        !h.state().dialog_rect.contains(pos),
        "{p} is under the dialog: a person cannot click it"
    );
    pos
}

/// A click on the world point `p` in the 3D view.
pub(super) fn click3d(h: &mut H, p: DVec3) {
    pause(h);
    let pos = screen(h, p);
    click_at(h, pos);
}

/// A click on the sketch point (x, y) of the sketch plane `plane`.
pub(super) fn click_sketch(h: &mut H, plane: Plane, x: f64, y: f64) {
    click3d(h, plane.point(DVec2::new(x, y), 0.0));
}

pub(super) fn button(pos: Pos2, which: egui::PointerButton, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: which,
        pressed,
        modifiers: Modifiers::default(),
    }
}

/// A double-click at `pos`.
pub(super) fn double_click(h: &mut H, pos: Pos2) {
    pause(h);
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(button(pos, egui::PointerButton::Primary, pressed));
        h.run_steps(1);
    }
    h.run_steps(3);
}

/// A right click at `pos`.
pub(super) fn right_click(h: &mut H, pos: Pos2) {
    pause(h);
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(button(pos, egui::PointerButton::Secondary, pressed));
        h.run_steps(1);
    }
    h.run_steps(3);
}

/// Types `text` with the keyboard into whatever has it.
pub(super) fn type_keys(h: &mut H, text: &str) {
    h.event(egui::Event::Text(text.to_owned()));
    h.run_steps(2);
}

pub(super) fn key(h: &mut H, k: Key) {
    h.key_press(k);
    h.run_steps(3);
}

pub(super) fn key_mod(h: &mut H, m: Modifiers, k: Key) {
    h.key_press_modifiers(m, k);
    h.run_steps(3);
}

/// The centre of the tree row named `name`.
pub(super) fn tree_row(h: &H, name: &str) -> Pos2 {
    let tree = h.state().bar.tree.unwrap_or(egui::Rect::EVERYTHING);
    h.get_all_by_label(name)
        .map(|n| n.rect())
        .find(|r| tree.contains(r.center()))
        .unwrap_or_else(|| panic!("no tree row {name}"))
        .center()
}

/// The value field (spin button or text box) on the dialog row labelled
/// `label`: the field level with the label, right of it.
pub(super) fn field_of(h: &H, label: &str) -> Pos2 {
    let dialog = h.state().dialog_rect.expand(2.0);
    let label_rect = h
        .get_all_by_label(label)
        .map(|n| n.rect())
        .find(|r| dialog.contains(r.center()))
        .unwrap_or_else(|| panic!("no row {label} in the dialog"));
    h.get_all_by(|n| {
        matches!(
            n.role(),
            egui::accesskit::Role::SpinButton | egui::accesskit::Role::TextInput
        )
    })
    .map(|n| n.rect())
    .filter(|r| dialog.contains(r.center()))
    .filter(|r| r.center().x > label_rect.center().x)
    .filter(|r| (r.center().y - label_rect.center().y).abs() < r.height().max(10.0))
    .min_by(|a, b| a.center().x.total_cmp(&b.center().x))
    .unwrap_or_else(|| panic!("no field on the row {label}"))
    .center()
}

/// The combo box on the dialog row labelled `label`, then the option
/// `option` in its list.
pub(super) fn choose(h: &mut H, label: &str, option: &str) {
    let dialog = h.state().dialog_rect.expand(2.0);
    let label_rect = h
        .get_all_by_label(label)
        .map(|n| n.rect())
        .find(|r| dialog.contains(r.center()))
        .unwrap_or_else(|| panic!("no row {label} in the dialog"));
    let combo = h
        .get_all_by_role(egui::accesskit::Role::ComboBox)
        .map(|n| n.rect())
        .filter(|r| dialog.contains(r.center()))
        .filter(|r| (r.center().y - label_rect.center().y).abs() < r.height().max(10.0))
        .min_by(|a, b| a.center().x.total_cmp(&b.center().x))
        .unwrap_or_else(|| panic!("no list on the row {label}"))
        .center();
    pause(h);
    click_at(h, combo);
    let at = h
        .get_all_by_label(option)
        .map(|n| n.rect())
        .max_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap_or_else(|| panic!("no option {option}"))
        .center();
    click_at(h, at);
}

/// Picks the edges at `points` in the view; an edge hidden behind the part
/// is picked after turning the view with Back View (and Isometric View
/// after), as a person does.
pub(super) fn pick_edges(h: &mut H, points: &[DVec3]) {
    let hidden: Vec<DVec3> = points
        .iter()
        .copied()
        .filter(|p| h.state().viewport.is_hidden(&h.state().session, *p))
        .collect();
    for p in points.iter().filter(|p| !hidden.contains(p)) {
        click3d(h, *p);
    }
    if !hidden.is_empty() {
        press(h, "Back View");
        pause(h);
        for p in &hidden {
            assert!(
                !h.state().viewport.is_hidden(&h.state().session, *p),
                "{p} hidden from the back too"
            );
            click3d(h, *p);
        }
        press(h, "Isometric View");
        pause(h);
    }
}

/// Clicks into the field of row `label`, types `text` over what it holds
/// and leaves it with Tab.
pub(super) fn type_into(h: &mut H, label: &str, text: &str) {
    let pos = field_of(h, label);
    pause(h);
    click_at(h, pos);
    key_mod(h, Modifiers::COMMAND, Key::A);
    type_keys(h, text);
    key(h, Key::Tab);
}

/// The value of row `key` of the open dialog.
pub(super) fn row(h: &H, key: &str) -> Option<FieldValue> {
    let rows = h.state().session.dialog()?;
    rows.iter().find(|f| f.key == key).map(|f| f.value)
}

/// The exact volume of the part's single solid, which must be valid.
pub(super) fn volume(h: &H) -> f64 {
    let s = &h.state().session;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1, "one solid");
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_core::kernel::check_solid(solid), Ok(()));
    kangal_core::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

pub(super) fn assert_volume(h: &H, want: f64, step: &str) {
    let got = volume(h);
    assert!(
        (got - want).abs() <= 1e-6 * want.abs().max(1.0),
        "{step}: volume {got}, by hand {want}"
    );
}

/// The names of the features in the tree, in order.
pub(super) fn names(h: &H) -> Vec<String> {
    let s = &h.state().session;
    s.cx.doc
        .state
        .features
        .iter()
        .map(|f| f.name.clone())
        .collect()
}

pub(super) fn last_kind(h: &H) -> &FeatureKind {
    &h.state().session.cx.doc.state.features.last().unwrap().kind
}

/// Starts a sketch on the plane named `plane` in the tree.
pub(super) fn sketch_on_tree_plane(h: &mut H, plane: &str) {
    press(h, "Sketch");
    pause(h);
    let row = tree_row(h, plane);
    click_at(h, row);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
    h.run_steps(60);
}

/// Places a dimension on the sketch element at `on` with the Constraint
/// tool, the value at `at`, then double-clicks it and types `value` into
/// the Value field, Enter.
pub(super) fn dimension(h: &mut H, plane: Plane, on: (f64, f64), at: (f64, f64), value: &str) {
    let sketch = h.state().session.cx.active_sketch.expect("in a sketch");
    press(h, "Constraint");
    click_sketch(h, plane, on.0, on.1);
    click_sketch(h, plane, at.0, at.1);
    let id = h
        .state()
        .session
        .cx
        .doc
        .sketch(sketch)
        .unwrap()
        .constraints
        .last()
        .expect("a dimension was placed")
        .id;
    let symbol = h
        .state()
        .viewport
        .symbol_position(&h.state().session, id)
        .expect("the dimension is shown");
    double_click(h, symbol);
    assert_eq!(
        h.state().session.active_id(),
        Some("dimension_edit"),
        "a double-click on a dimension edits it"
    );
    type_into_focused_value(h, value);
}

/// Types `value` into the dimension dialog's Value field and confirms
/// with Enter.
pub(super) fn type_into_focused_value(h: &mut H, value: &str) {
    let pos = field_of(h, "Value");
    click_at(h, pos);
    key_mod(h, Modifiers::COMMAND, Key::A);
    type_keys(h, value);
    key(h, Key::Enter);
    assert_eq!(
        h.state().session.active_id(),
        None,
        "Enter closes the dialog"
    );
}

// ------------------------------------------------------------------- Pillow
// block

/// Pillow block: a base 120 x 40 x 15 (centred rectangle with its two
/// dimensions typed), a boss Ø40 x 25 on its top face (sketch on the face), a
/// Ø20 bore by Hole clicked at the boss's centre, a Ø10 mounting hole clicked
/// on the base and mirrored about the yz plane, R5 fillets on the four vertical
/// edges of the base picked in the view.
#[test]
fn pillow_block_by_mouse_and_keyboard() {
    let mut h = harness();
    // Base sketch: a centred rectangle, its sides dimensioned.
    sketch_on_tree_plane(&mut h, "xy plane");
    press(&mut h, "Centered Rectangle");
    click_sketch(&mut h, Plane::XY, 0.0, 0.0);
    click_sketch(&mut h, Plane::XY, 55.0, 18.0);
    dimension(&mut h, Plane::XY, (20.0, -18.0), (20.0, -30.0), "120");
    dimension(&mut h, Plane::XY, (60.0, 8.0), (75.0, 8.0), "40");
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Pad");
    type_into(&mut h, "Length", "15");
    key(&mut h, Key::Enter);
    let base = 120.0 * 40.0 * 15.0;
    assert_volume(&h, base, "base");

    // Boss: a sketch on the top face, a circle dimensioned Ø40, Pad 25.
    press(&mut h, "Sketch");
    click3d(&mut h, DVec3::new(40.0, 10.0, 15.0));
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
    h.run_steps(60);
    let top = Plane {
        origin: DVec3::new(0.0, 0.0, 15.0),
        x: DVec3::X,
        y: DVec3::Y,
    };
    press(&mut h, "Circle");
    click_sketch(&mut h, top, 0.0, 0.0);
    // On a grid point: Snap to Point puts the radius there anyway.
    click_sketch(&mut h, top, 20.0, 0.0);
    // A circle's dimension is its diameter.
    dimension(&mut h, top, (0.0, 20.0), (12.0, 30.0), "40");
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Pad");
    type_into(&mut h, "Length", "25");
    key(&mut h, Key::Enter);
    let boss = PI * 20.0 * 20.0 * 25.0;
    assert_volume(&h, base + boss, "boss");

    // Bore: Hole clicked near the centre of the boss's top face (taken
    // concentric to its edge), Ø20, Up to last.
    press(&mut h, "Hole");
    click3d(&mut h, DVec3::new(1.0, 0.5, 40.0));
    type_into(&mut h, "Diameter", "20");
    choose(&mut h, "Extension", "Up to last");
    press(&mut h, "OK");
    let bore = PI * 10.0 * 10.0 * 40.0;
    assert_volume(&h, base + boss - bore, "bore");

    // Mounting hole Ø10 on the base, mirrored about the yz plane.
    press(&mut h, "Hole");
    click3d(&mut h, DVec3::new(45.0, 0.0, 15.0));
    type_into(&mut h, "Diameter", "10");
    choose(&mut h, "Extension", "Up to last");
    press(&mut h, "OK");
    let mount = PI * 5.0 * 5.0 * 15.0;
    assert_volume(&h, base + boss - bore - mount, "mounting hole");
    press(&mut h, "Mirror");
    let yz = tree_row(&h, "yz plane");
    pause(&mut h);
    click_at(&mut h, yz);
    press(&mut h, "OK");
    assert_volume(&h, base + boss - bore - 2.0 * mount, "mirrored hole");

    // R5 fillets on the four vertical edges of the base.
    press(&mut h, "Edge Fillet");
    type_into(&mut h, "Radius", "5");
    let corners: Vec<DVec3> = [(60.0, 20.0), (-60.0, 20.0), (-60.0, -20.0), (60.0, -20.0)]
        .iter()
        .map(|&(x, y)| DVec3::new(x, y, 7.5))
        .collect();
    pick_edges(&mut h, &corners);
    press(&mut h, "OK");
    let fillets = 4.0 * (1.0 - PI / 4.0) * 25.0 * 15.0;
    assert_volume(&h, base + boss - bore - 2.0 * mount - fillets, "fillets");
    let names = names(&h);
    for want in [
        "Pad.1",
        "Pad.2",
        "Hole.1",
        "Hole.2",
        "Mirror.1",
        "EdgeFillet.1",
    ] {
        assert!(names.iter().any(|n| n == want), "{want} in {names:?}");
    }
}

// ------------------------------------------------------------------- Shaft

/// Types the sketch point (x, y) into the value bar: x, Tab, y, Enter.
pub(super) fn type_point(h: &mut H, x: f64, y: f64) {
    type_keys(h, &format!("{x}"));
    key(h, Key::Tab);
    type_keys(h, &format!("{y}"));
    key(h, Key::Enter);
}

/// A point on the circle of radius `r` about the x axis at `x` that the
/// camera sees (not behind the part).
pub(super) fn visible_on_x_circle(h: &H, x: f64, r: f64) -> DVec3 {
    (0..36)
        .map(|k| {
            let a = k as f64 * PI / 18.0;
            DVec3::new(x, r * a.cos(), r * a.sin())
        })
        .find(|p| {
            let vp = &h.state().viewport;
            vp.rect().contains(vp.screen_of(*p)) && !vp.is_hidden(&h.state().session, *p)
        })
        .unwrap_or_else(|| panic!("no visible point of the circle at x = {x}"))
}

/// Shaft: a stepped half profile typed point by point into the value bar with
/// its axis (Shaft), a groove 4 wide and 2 deep from a typed rectangle
/// (Groove), a chamfer 1 on the small end picked in the view, a thread on the
/// large step (Thread/Tap, lateral and limit faces picked) and a keyway (Plane
/// offset 10 from xy, typed; a rectangle on it; Pocket 3 deep).
#[test]
fn shaft_with_groove_chamfer_thread_and_keyway() {
    let mut h = harness();
    sketch_on_tree_plane(&mut h, "xy plane");
    press(&mut h, "Profile");
    for (x, y) in [
        (0.0, 0.0),
        (0.0, 15.0),
        (40.0, 15.0),
        (40.0, 10.0),
        (100.0, 10.0),
        (100.0, 0.0),
        (0.0, 0.0),
    ] {
        type_point(&mut h, x, y);
    }
    key(&mut h, Key::Escape);
    super::tests::menu(&mut h, "CREATE", "Axis");
    type_point(&mut h, -10.0, 0.0);
    type_point(&mut h, 110.0, 0.0);
    key(&mut h, Key::Escape);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Shaft");
    press(&mut h, "OK");
    let shaft = PI * 15.0 * 15.0 * 40.0 + PI * 10.0 * 10.0 * 60.0;
    assert_volume(&h, shaft, "shaft");

    // Groove: a rectangle x 60..64, y 8..12 with its own axis.
    sketch_on_tree_plane(&mut h, "xy plane");
    press(&mut h, "Rectangle");
    type_point(&mut h, 60.0, 8.0);
    type_point(&mut h, 64.0, 12.0);
    super::tests::menu(&mut h, "CREATE", "Axis");
    type_point(&mut h, 50.0, 0.0);
    type_point(&mut h, 70.0, 0.0);
    key(&mut h, Key::Escape);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Groove");
    press(&mut h, "OK");
    let groove = PI * (100.0 - 64.0) * 4.0;
    assert_volume(&h, shaft - groove, "groove");

    // Chamfer 1 x 45 deg on the small end's edge.
    press(&mut h, "Chamfer");
    type_into(&mut h, "Length 1", "1");
    let edge = visible_on_x_circle(&h, 100.0, 10.0);
    pick_edges(&mut h, &[edge]);
    press(&mut h, "OK");
    let chamfer = 2.0 * PI * (10.0 - 1.0 / 3.0) * 0.5;
    assert_volume(&h, shaft - groove - chamfer, "chamfer");

    // Thread on the large step: its cylinder, limited by the end face x = 0.
    press(&mut h, "Thread/Tap");
    let lateral = visible_on_x_circle(&h, 20.0, 15.0);
    click3d(&mut h, lateral);
    let limit_row = field_of_slot(&h, "Limit Face");
    pause(&mut h);
    click_at(&mut h, limit_row);
    press(&mut h, "Back View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(0.0, 5.0, 5.0));
    press(&mut h, "Isometric View");
    press(&mut h, "OK");
    assert!(
        matches!(last_kind(&h), FeatureKind::ThreadTap(_)),
        "a thread: {:?}",
        names(&h)
    );
    assert_volume(&h, shaft - groove - chamfer, "the thread is cosmetic");

    // Keyway: a plane tangent to the top of the small step, a 20 x 6
    // rectangle on it, Pocket 3.
    press(&mut h, "Plane");
    let xy = tree_row(&h, "xy plane");
    pause(&mut h);
    click_at(&mut h, xy);
    type_into(&mut h, "Offset", "10");
    press(&mut h, "OK");
    sketch_on_tree_plane(&mut h, "Plane.1");
    press(&mut h, "Rectangle");
    type_point(&mut h, 70.0, -3.0);
    type_point(&mut h, 90.0, 3.0);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Pocket");
    type_into(&mut h, "Length", "3");
    press(&mut h, "OK");
    let keyway = 20.0 * (3.0 * 91f64.sqrt() + 100.0 * 0.3f64.asin() - 42.0);
    assert_volume(&h, shaft - groove - chamfer - keyway, "keyway");
}

/// The selection box on the dialog row labelled `label`.
pub(super) fn field_of_slot(h: &H, label: &str) -> Pos2 {
    let dialog = h.state().dialog_rect.expand(2.0);
    let label_rect = h
        .get_all_by_label(label)
        .map(|n| n.rect())
        .find(|r| dialog.contains(r.center()))
        .unwrap_or_else(|| panic!("no row {label} in the dialog"));
    h.get_all_by_role(egui::accesskit::Role::Button)
        .map(|n| n.rect())
        .filter(|r| dialog.contains(r.center()))
        .filter(|r| r.center().x > label_rect.center().x)
        .filter(|r| (r.center().y - label_rect.center().y).abs() < r.height().max(10.0))
        .min_by(|a, b| a.center().x.total_cmp(&b.center().x))
        .unwrap_or_else(|| panic!("no box on the row {label}"))
        .center()
}

// ------------------------------------------------------------------- Enclosure

/// A centred rectangle 2a x 2b on the xy plane, its two sides dimensioned by
/// typing, padded `height` (typed): the start of three of the parts.
pub(super) fn centred_block(h: &mut H, a: f64, b: f64, height: f64) {
    sketch_on_tree_plane(h, "xy plane");
    press(h, "Centered Rectangle");
    click_sketch(h, Plane::XY, 0.0, 0.0);
    click_sketch(h, Plane::XY, a * 0.9, b * 0.9);
    let (a9, b9) = (a * 0.9, b * 0.9);
    dimension(
        h,
        Plane::XY,
        (a9 / 3.0, -b9),
        (a9 / 3.0, -b9 - 12.0),
        &format!("{}", 2.0 * a),
    );
    dimension(
        h,
        Plane::XY,
        (a, b / 3.0),
        (a + 15.0, b / 3.0),
        &format!("{}", 2.0 * b),
    );
    press(h, "Finish Sketch");
    pause(h);
    press(h, "Pad");
    type_into(h, "Length", &format!("{height}"));
    key(h, Key::Enter);
    assert_volume(h, 4.0 * a * b * height, "the block");
}

/// Shelled enclosure: a block 80 x 60 x 30, Draft Angle 2 deg on its sides
/// found from the bottom face (Selection by neutral face, the bottom picked in
/// Bottom View), R8 fillets on the four vertical edges picked in the view,
/// Shell 2 with the top face picked to remove, a stiffener From Top across the
/// cavity from a line typed into the value bar.
#[test]
fn shelled_enclosure_with_draft_fillets_and_stiffener() {
    let mut h = harness();
    centred_block(&mut h, 40.0, 30.0, 30.0);
    let t = 2f64.to_radians().tan();
    let (a, b) = (|z: f64| 40.0 - z * t, |z: f64| 30.0 - z * t);

    press(&mut h, "Draft Angle");
    type_into(&mut h, "Angle", "2");
    let by_neutral = field_of_check(&h, "Selection by neutral face");
    pause(&mut h);
    click_at(&mut h, by_neutral);
    let neutral = field_of_slot(&h, "Neutral element");
    pause(&mut h);
    click_at(&mut h, neutral);
    press(&mut h, "Bottom View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(10.0, 5.0, 0.0));
    press(&mut h, "Isometric View");
    pause(&mut h);
    // The pulling direction points from the neutral face toward the faces to
    // draft (up), so the walls taper without Reverse direction.
    press(&mut h, "OK");
    // A prismatoid: V = h / 6 (A0 + 4 Am + A1).
    let area = |z: f64| 4.0 * a(z) * b(z);
    let drafted = 30.0 / 6.0 * (area(0.0) + 4.0 * area(15.0) + area(30.0));
    assert_volume(&h, drafted, "draft");

    // R8 on the four inclined vertical edges. By hand, each height loses
    // the corners of a rounded rectangle, (4 - pi) r^2; the edges lean by
    // under 3 deg, so this is right to about 1e-5 of the volume.
    press(&mut h, "Edge Fillet");
    type_into(&mut h, "Radius", "8");
    let corners: Vec<DVec3> = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .iter()
        .map(|&(sx, sy)| DVec3::new(sx * a(15.0), sy * b(15.0), 15.0))
        .collect();
    pick_edges(&mut h, &corners);
    press(&mut h, "OK");
    let filleted = drafted - (4.0 - PI) * 64.0 * 30.0;
    assert_near(&h, filleted, 1e-4, "fillets");

    // Shell 2 inside, the top face removed: the cavity is the drafted
    // block offset 2 inwards (walls 2 / cos 2deg in plan, corners R6) from
    // the floor at z = 2 to the top.
    press(&mut h, "Shell");
    click3d(&mut h, DVec3::new(5.0, 5.0, 30.0));
    type_into(&mut h, "Default inside thickness", "2");
    press(&mut h, "OK");
    let w = 2.0 / 2f64.to_radians().cos();
    let (ai, bi) = (|z: f64| a(z) - w, |z: f64| b(z) - w);
    let inner = |z: f64| 4.0 * ai(z) * bi(z) - (4.0 - PI) * 36.0;
    let cavity = 28.0 / 6.0 * (inner(2.0) + 4.0 * inner(16.0) + inner(30.0));
    let shelled = filleted - cavity;
    assert_near(&h, shelled, 1e-4, "shell");

    // Stiffener From Top, 2 thick, from a line across the cavity on a
    // plane at the rim (offset 30 from xy); it fills the cavity from the
    // rim down to the floor and out to the walls.
    press(&mut h, "Plane");
    let xy = tree_row(&h, "xy plane");
    pause(&mut h);
    click_at(&mut h, xy);
    type_into(&mut h, "Offset", "30");
    press(&mut h, "OK");
    sketch_on_tree_plane(&mut h, "Plane.1");
    press(&mut h, "Line");
    type_point(&mut h, -30.0, 0.0);
    type_point(&mut h, 30.0, 0.0);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Stiffener");
    choose(&mut h, "Mode", "From Top");
    type_into(&mut h, "Thickness1", "2");
    press(&mut h, "OK");
    let rib = 2.0 * 28.0 * (2.0 * ai(2.0) + 2.0 * ai(30.0)) / 2.0;
    assert_near(&h, shelled + rib, 1e-4, "stiffener");
}

/// The volume is `want` within `rel` (a hand calculation that is itself
/// approximate, as said where it is used).
pub(super) fn assert_near(h: &H, want: f64, rel: f64, step: &str) {
    let got = volume(h);
    assert!(
        (got - want).abs() <= rel * want.abs(),
        "{step}: volume {got}, by hand {want}"
    );
}

/// The check box on the dialog row labelled `label` (its own text).
pub(super) fn field_of_check(h: &H, label: &str) -> Pos2 {
    let dialog = h.state().dialog_rect.expand(2.0);
    h.get_all_by_role(egui::accesskit::Role::CheckBox)
        .filter(|n| dialog.contains(n.rect().center()))
        .find(|n| n.accesskit_node().label().is_some_and(|l| l == label))
        .map(|n| n.rect().center())
        .unwrap_or_else(|| panic!("no check box {label}"))
}

// ------------------------------------------------------------------- Bracket

/// The volume of the bracket: an L of legs `base` x 8 and 8 x 40 (the inner
/// corner at (8, 8)), padded `depth`, less the Ø8 hole through the upright leg
/// (if `hole`), plus the concave fillet of radius `r` along the inner corner.
pub(super) fn bracket(base: f64, depth: f64, hole: bool, r: f64) -> f64 {
    let area = base * 8.0 + 8.0 * 32.0;
    let hole = if hole { PI * 16.0 * 8.0 } else { 0.0 };
    area * depth - hole + (1.0 - PI / 4.0) * r * r * depth
}

/// Bracket edited afterwards: an L profile typed into the value bar, Pad 30
/// typed straight into the open dialog, a Ø8 hole clicked on the upright's
/// outer face, an R5 fillet on the inner corner; then edits as a person makes
/// them: Pad.1 double-clicked in the tree and 40 typed, Ctrl+Z and Ctrl+Y,
/// Delete of the hole from its contextual menu in the tree and Ctrl+Z, the
/// fillet's Definition from a right click on its face in the view with 3 typed,
/// the sketch double-clicked in the tree and its base dimensioned 70.
#[test]
fn bracket_built_then_edited_by_mouse_and_keyboard() {
    let mut h = harness();
    sketch_on_tree_plane(&mut h, "xy plane");
    press(&mut h, "Profile");
    for (x, y) in [
        (0.0, 0.0),
        (60.0, 0.0),
        (60.0, 8.0),
        (8.0, 8.0),
        (8.0, 40.0),
        (0.0, 40.0),
        (0.0, 0.0),
    ] {
        type_point(&mut h, x, y);
    }
    key(&mut h, Key::Escape);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Pad");
    // Typed with nothing clicked: the first value of the dialog takes it.
    type_keys(&mut h, "30");
    key(&mut h, Key::Enter);
    assert_volume(&h, bracket(60.0, 30.0, false, 0.0), "pad");

    press(&mut h, "Hole");
    press(&mut h, "Back View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(0.0, 25.0, 15.0));
    press(&mut h, "Isometric View");
    pause(&mut h);
    type_into(&mut h, "Diameter", "8");
    choose(&mut h, "Extension", "Up to last");
    press(&mut h, "OK");
    assert_volume(&h, bracket(60.0, 30.0, true, 0.0), "hole");

    press(&mut h, "Edge Fillet");
    type_into(&mut h, "Radius", "5");
    pick_edges(&mut h, &[DVec3::new(8.0, 8.0, 15.0)]);
    press(&mut h, "OK");
    assert_volume(&h, bracket(60.0, 30.0, true, 5.0), "fillet");

    // Pad.1 redefined from the tree: 40 typed into its Length.
    let row = tree_row(&h, "Pad.1");
    double_click(&mut h, row);
    assert_eq!(h.state().session.active_id(), Some("pad"));
    type_keys(&mut h, "40");
    key(&mut h, Key::Enter);
    assert_eq!(h.state().session.active_id(), None);
    assert_volume(&h, bracket(60.0, 40.0, true, 5.0), "pad 40");
    key_mod(&mut h, Modifiers::COMMAND, Key::Z);
    assert_volume(&h, bracket(60.0, 30.0, true, 5.0), "undo");
    key_mod(&mut h, Modifiers::COMMAND, Key::Y);
    assert_volume(&h, bracket(60.0, 40.0, true, 5.0), "redo");

    // Delete of the hole from the tree's contextual menu: the Delete dialog
    // opens, Enter confirms it; then Ctrl+Z.
    let row = tree_row(&h, "Hole.1");
    right_click(&mut h, row);
    menu_entry(&mut h, "Delete");
    assert_eq!(
        h.state().session.active_id(),
        Some("delete"),
        "the Delete dialog"
    );
    key(&mut h, Key::Enter);
    assert!(!names(&h).iter().any(|n| n == "Hole.1"), "{:?}", names(&h));
    assert_volume(&h, bracket(60.0, 40.0, false, 5.0), "hole deleted");
    key_mod(&mut h, Modifiers::COMMAND, Key::Z);
    assert_volume(&h, bracket(60.0, 40.0, true, 5.0), "hole back");

    // The fillet's Definition from a right click on its face in the view.
    let (c, a) = (DVec3::new(13.0, 13.0, 20.0), (PI * 1.25).sin_cos());
    let on_face = c + DVec3::new(5.0 * a.1, 5.0 * a.0, 0.0);
    pause(&mut h);
    let pos = screen(&h, on_face);
    right_click(&mut h, pos);
    menu_entry(&mut h, "Definition...");
    assert_eq!(h.state().session.active_id(), Some("edge_fillet"));
    type_keys(&mut h, "3");
    key(&mut h, Key::Enter);
    assert_volume(&h, bracket(60.0, 40.0, true, 3.0), "fillet R3");

    // The sketch double-clicked in the tree: the base dimensioned 70.
    let row = tree_row(&h, "Sketch.1");
    double_click(&mut h, row);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
    h.run_steps(60);
    dimension(&mut h, Plane::XY, (30.0, 0.0), (30.0, -12.0), "70");
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    assert_volume(&h, bracket(70.0, 40.0, true, 3.0), "base 70");
}

/// Presses the entry `label` of the open contextual menu (an entry with a
/// shortcut is labelled with it, "Delete Del").
pub(super) fn menu_entry(h: &mut H, label: &str) {
    let node = h
        .get_all_by_role(egui::accesskit::Role::Button)
        .find(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l == label || l.starts_with(&format!("{label} ")))
        })
        .unwrap_or_else(|| panic!("no menu entry {label}"));
    let pos = node.rect().center();
    click_at(h, pos);
}

// ------------------------------------------------- regression tests (fixes)

/// A number typed while a dialog is open and nothing has the keyboard goes into
/// the dialog's first value (the first value is selected when the
/// dialog opens), also when the first rows are lists or selection boxes; it
/// starts no shortcut and closes nothing.
#[test]
fn typed_number_goes_into_the_first_value_of_the_open_dialog() {
    let mut h = harness();
    centred_block(&mut h, 30.0, 20.0, 15.0);
    let features = names(&h).len();
    for (cmd, key_name) in [
        ("Pad", "f_length"),
        ("Hole", "f_hole_depth"),
        ("Edge Fillet", "f_fillet_radius"),
        ("Chamfer", "f_chamfer_length1"),
        ("Shell", "f_shell_inside"),
        ("Plane", "f_pl_offset"),
    ] {
        press(&mut h, cmd);
        pause(&mut h);
        let active = h.state().session.active_id();
        type_keys(&mut h, "7");
        assert_eq!(h.state().session.active_id(), active, "{cmd}: still open");
        // Tab takes the value, as Enter would (Enter would also run OK).
        key(&mut h, Key::Tab);
        assert_eq!(row(&h, key_name), Some(FieldValue::Length(7.0)), "{cmd}");
        key(&mut h, Key::Escape);
        assert_eq!(h.state().session.active_id(), None, "{cmd}: Esc cancels");
        assert_eq!(names(&h).len(), features, "{cmd}: nothing was created");
    }
}

/// Once a field has the keyboard, typing goes there and nowhere else; with no
/// dialog open a digit does not open one.
#[test]
fn typed_number_respects_the_focused_field_and_needs_a_dialog() {
    let mut h = harness();
    centred_block(&mut h, 30.0, 20.0, 15.0);
    type_keys(&mut h, "5");
    h.run_steps(5);
    assert_eq!(
        h.state().session.active_id(),
        None,
        "no dialog from a digit"
    );
    assert_volume(&h, 4.0 * 30.0 * 20.0 * 15.0, "unchanged");

    press(&mut h, "Chamfer");
    pause(&mut h);
    type_into(&mut h, "Length 1", "2");
    assert_eq!(row(&h, "f_chamfer_length1"), Some(FieldValue::Length(2.0)));
    // The Angle field clicked: typing replaces it, not the first value.
    let pos = field_of(&h, "Angle");
    click_at(&mut h, pos);
    key_mod(&mut h, Modifiers::COMMAND, Key::A);
    type_keys(&mut h, "30");
    key(&mut h, Key::Tab);
    assert_eq!(row(&h, "f_chamfer_length1"), Some(FieldValue::Length(2.0)));
    assert_eq!(
        row(&h, "f_chamfer_angle"),
        Some(FieldValue::Angle(30f64.to_radians()))
    );
    key(&mut h, Key::Escape);
}

/// An edge picked from the front, then the edge exactly behind it in Back View,
/// holds both: the click in Back View takes the edge in front of the eye, it
/// does not toggle off the one behind it.
#[test]
fn a_click_on_coincident_edges_picks_the_front_one() {
    let mut h = harness();
    let (a, b, height, r) = (30.0, 20.0, 15.0, 2.0);
    centred_block(&mut h, a, b, height);
    press(&mut h, "Edge Fillet");
    type_into(&mut h, "Radius", &format!("{r}"));
    let near = DVec3::new(a, 0.0, height);
    let far = DVec3::new(-a, 0.0, height);
    assert!(!h.state().viewport.is_hidden(&h.state().session, near));
    click3d(&mut h, near);
    // In Back View the edge behind the part lies on the same pixels as the
    // edge in front, both on the outline of the top face.
    press(&mut h, "Back View");
    pause(&mut h);
    let (pn, pf) = (screen(&h, near), screen(&h, far));
    assert!(
        (pn - pf).length() < 1.0,
        "the two edges are on the same pixels"
    );
    click3d(&mut h, far);
    press(&mut h, "OK");
    let removed = 2.0 * (1.0 - PI / 4.0) * r * r * 2.0 * b;
    assert_volume(&h, 4.0 * a * b * height - removed, "both edges filleted");
}

/// A right click on a face in the view selects the feature that made it and
/// opens that feature's contextual menu (Definition..., Delete); it opens none
/// during a command or on the background.
#[test]
fn a_right_click_on_a_face_opens_the_menu_of_its_feature() {
    let mut h = harness();
    let (a, b, height) = (30.0, 20.0, 15.0);
    centred_block(&mut h, a, b, height);
    let pad = h.state().session.cx.doc.state.features.last().unwrap().id;
    let top = DVec3::new(a / 2.0, b / 2.0, height);

    // Background: no feature menu.
    let empty = h.state().viewport.rect().left_bottom() + egui::vec2(40.0, -40.0);
    right_click(&mut h, empty);
    assert!(
        !has_menu_entry(&h, "Definition..."),
        "no menu on the background"
    );
    key(&mut h, Key::Escape);

    // During a command: the right click is not a menu.
    press(&mut h, "Edge Fillet");
    pause(&mut h);
    let pos = screen(&h, top);
    right_click(&mut h, pos);
    assert!(!has_menu_entry(&h, "Definition..."), "no menu in a command");
    key(&mut h, Key::Escape);
    key(&mut h, Key::Escape);
    assert_eq!(h.state().session.active_id(), None);

    // On the pad's top face: its menu; Definition... opens its dialog.
    let pos = screen(&h, top);
    right_click(&mut h, pos);
    assert!(h.state().session.cx.is_selected(pad), "the pad is selected");
    menu_entry(&mut h, "Definition...");
    assert_eq!(h.state().session.active_id(), Some("pad"));
    key(&mut h, Key::Escape);
    assert_volume(&h, 4.0 * a * b * height, "Esc keeps the pad");

    // Delete from the same menu removes the pad; Ctrl+Z brings it back.
    let pos = screen(&h, top);
    right_click(&mut h, pos);
    menu_entry(&mut h, "Delete");
    assert_eq!(
        h.state().session.active_id(),
        Some("delete"),
        "the Delete dialog"
    );
    key(&mut h, Key::Enter);
    assert!(!names(&h).iter().any(|n| n == "Pad.1"), "{:?}", names(&h));
    key_mod(&mut h, Modifiers::COMMAND, Key::Z);
    assert_volume(&h, 4.0 * a * b * height, "the pad is back");
}

pub(super) fn has_menu_entry(h: &H, label: &str) -> bool {
    h.get_all_by_role(egui::accesskit::Role::Button).any(|n| {
        n.accesskit_node()
            .label()
            .is_some_and(|l| l == label || l.starts_with(&format!("{label} ")))
    })
}
