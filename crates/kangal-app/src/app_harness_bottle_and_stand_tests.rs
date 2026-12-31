// SPDX-License-Identifier: AGPL-3.0-or-later
//! A surface-heavy part and a product with sub-products, built only by what a
//! person does in the window. Ribbon buttons are pressed, tree rows and faces
//! clicked, values typed into dialog fields and the value bar. The session is
//! only read, for the checks: every area and volume is checked against a hand
//! calculation (with the tolerance the construction allows: a loft or a fill is
//! a fitted surface), the face counts and the tree names at each step.
//!
//! G1 is a bottle: a Multi-sections Surface with a guide, a Sweep with a
//! spine, a tangent Fill on the sweep, a flat Fill, joined with Simplify
//! and closed into a solid, then a Minimal fillet, a Shell with faces to
//! ignore and a hole on the curved neck. G2 is a stand: two sub-products,
//! one of them a product document inserted twice, constrained, checked
//! for clashes, exploded at all levels, saved and opened again.
//!
//! Reference values: the cases `f4_bottle_*` replay the bottle's surface
//! steps (crates/kangal-commands/tests/reference_values/cases); they have no
//! recorded values yet, nor has Explode (assembly.md).

use super::harness_parts_tests::{
    choose, click3d, field_of_check, field_of_slot, key, key_mod, names, pause, row,
    sketch_on_tree_plane, tree_row, type_into, type_keys, type_point, H,
};
use super::harness_vice_product_tests::{
    constrain, constrain_in, existing, first_seen, instances, product, round, saved_part,
    scrolled_to_row, translation, tree_or_label, update_all, value, Step,
};
use super::tests::{choose_workbench, click_at, harness_with, menu, press};
use crate::files::MemoryFiles;
use eframe::egui::{Key, Modifiers};
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::i18n::{tr, Lang};
use kangal_core::{DVec2, DVec3};
use std::f64::consts::PI;

// ---------------------------------------------------------------- helpers

/// The feature named `name`.
fn id(h: &H, name: &str) -> FeatureId {
    let s = &h.state().session;
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name} in {:?}", names(h)))
        .id
}

/// The build has no failure, no dialog is open, and the feature made
/// last is named `name` in the tree (not always its last row: a plane or
/// a sketch goes into the In Work Object, the body, above the set).
fn made(h: &H, name: &str) {
    let s = &h.state().session;
    assert!(
        s.cx.build.errors.is_empty(),
        "{name}: {:?}",
        s.cx.build
            .errors
            .iter()
            .map(|(f, e)| (s.cx.doc.feature(*f).map(|f| f.name.clone()), *e))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        s.active_id(),
        None,
        "{name}: a dialog is still open ({:?})",
        s.error
    );
    let newest = s.cx.doc.state.features.iter().max_by_key(|f| f.id.0);
    assert_eq!(
        newest.map(|f| f.name.as_str()),
        Some(name),
        "the feature made last"
    );
    assert!(names(h).iter().any(|n| n == name), "{name}: no tree row");
}

/// The area of the surface feature `name`.
fn area(h: &H, name: &str) -> f64 {
    let s = &h.state().session;
    let shape =
        s.cx.build
            .shape(id(h, name))
            .unwrap_or_else(|| panic!("{name} has no result"));
    kangal_core::measure::sheet_properties(&shape.solid)
        .unwrap_or_else(|| panic!("{name} is not a surface"))
        .area
}

/// The faces of the feature `name`'s result.
fn faces(h: &H, name: &str) -> usize {
    let s = &h.state().session;
    s.cx.build
        .shape(id(h, name))
        .unwrap_or_else(|| panic!("{name} has no result"))
        .solid
        .faces
        .len()
}

/// PartBody's solid, which must be valid: (volume, faces).
fn body(h: &H) -> (f64, usize) {
    let s = &h.state().session;
    let body = s.cx.doc.main_body().expect("a PartBody");
    let shape = s.cx.build.shape(body).expect("PartBody has a solid");
    assert_eq!(kangal_core::kernel::check_solid(&shape.solid), Ok(()));
    let volume = kangal_core::measure::solid_properties(&shape.solid)
        .expect("measurable")
        .volume;
    (volume, shape.solid.faces.len())
}

fn near(got: f64, want: f64, rel: f64, step: &str) {
    assert!(
        (got - want).abs() <= rel * want.abs().max(1.0),
        "{step}: {got}, by hand {want} (within {rel})"
    );
}

fn between(got: f64, low: f64, high: f64, step: &str) {
    assert!(
        got > low && got < high,
        "{step}: {got}, expected between {low} and {high}"
    );
}

/// Clicks the tree row `name`.
fn pick_row(h: &mut H, name: &str) {
    pause(h);
    let row = tree_row(h, name);
    click_at(h, row);
}

/// Clicks the box of the dialog row `label` (the box the next pick fills).
fn pick_box(h: &mut H, label: &str) {
    let at = field_of_slot(h, label);
    pause(h);
    click_at(h, at);
}

/// A click on the empty background of the 3D view: nothing is selected.
fn deselect(h: &mut H) {
    pause(h);
    let empty = h.state().viewport.rect().left_bottom() + eframe::egui::vec2(40.0, -40.0);
    click_at(h, empty);
    assert!(
        h.state().session.cx.selection.is_empty(),
        "a click on the background clears the selection"
    );
}

/// Starts the tool `label` with nothing selected.
fn tool(h: &mut H, label: &str) {
    deselect(h);
    press(h, label);
}

/// A plane offset `offset` from the plane `from`, picked in the tree.
fn offset_plane(h: &mut H, from: &str, offset: f64) {
    tool(h, "Plane");
    pick_row(h, from);
    type_into(h, "Offset", &format!("{offset}"));
    press(h, "OK");
}

/// A sketch on the tree plane `plane` holding one circle centred at the
/// sketch origin, its radius typed into the value bar.
fn circle_sketch(h: &mut H, plane: &str, r: f64) {
    sketch_on_tree_plane(h, plane);
    press(h, "Circle");
    type_point(h, 0.0, 0.0);
    key(h, Key::Tab);
    key(h, Key::Tab);
    type_keys(h, &format!("{r}"));
    key(h, Key::Enter);
    key(h, Key::Escape);
    press(h, "Finish Sketch");
    pause(h);
}

/// A sketch on the xy plane holding one line from `a` to `b`, typed into
/// the value bar.
fn line_sketch(h: &mut H, a: (f64, f64), b: (f64, f64)) {
    sketch_on_tree_plane(h, "xy plane");
    press(h, "Line");
    type_point(h, a.0, a.1);
    type_point(h, b.0, b.1);
    key(h, Key::Escape);
    press(h, "Finish Sketch");
    pause(h);
}

/// The model point at radius `rho`, height `y` and angle `phi` (from +x
/// towards +z) about the bottle's axis (+y).
fn about_y(rho: f64, y: f64, phi: f64) -> DVec3 {
    DVec3::new(
        rho * phi.to_radians().cos(),
        y,
        rho * phi.to_radians().sin(),
    )
}

/// The round of radius `r` in a corner of a section about the y axis:
/// the corner at `v` (radius, height), its two sides going along `d1` and
/// `d2` into the material. Gives the volume the round takes away (Pappus:
/// the area between the sides and the arc, turned about the axis at its
/// centroid's radius) and the middle of the arc.
fn corner_ring(v: DVec2, d1: DVec2, d2: DVec2, r: f64) -> (f64, DVec2) {
    let (d1, d2) = (d1.normalize(), d2.normalize());
    let half = d1.dot(d2).clamp(-1.0, 1.0).acos() / 2.0;
    let b = (d1 + d2).normalize();
    let c = v + b * (r / half.sin());
    let t = r / half.tan();
    let (t1, t2) = (v + d1 * t, v + d2 * t);
    // The kite V, T1, C, T2: two triangles of area t r / 2.
    let tri = 0.5 * t * r;
    let rho1 = (v.x + t1.x + c.x) / 3.0;
    let rho2 = (v.x + c.x + t2.x) / 3.0;
    // The sector at C between T1 and T2, opening towards V.
    let theta = PI - 2.0 * half;
    let sector = 0.5 * r * r * theta;
    let rho_s = (c - b * (4.0 * r * (theta / 2.0).sin() / (3.0 * theta))).x;
    let a = 2.0 * tri - sector;
    let rho = (tri * rho1 + tri * rho2 - sector * rho_s) / a;
    (2.0 * PI * rho * a, c - b * r)
}

// ------------------------------------------------------------------- G1

/// G1 bottle of surfaces (axis +y). The body: a Multi-sections Surface
/// from a circle R30 on the zx plane to a circle R20 on a plane 60 up,
/// guided by a line in the xy plane from (30, 0) to (20, 60); the neck: a
/// Sweep of the R20 circle along a guide line (20, 60) - (20, 90) with the
/// axis as its spine; the top: a Fill of a circle R20 on a plane 90 up,
/// tangent to the neck; the bottom: a Fill of the R30 circle. Joined with
/// Simplify, closed into PartBody; an Edge Fillet R1.5 with Minimal
/// propagation on both halves of the bottom rim; a Shell 2 with the top
/// removed and the rounds ignored; a Hole Ø6, 5 deep, clicked on the neck.
#[test]
#[ignore = "an edge fillet along a closed loop of tangent faces (the bottle's bottom rim) is not supported yet, see docs/design/fillet-general.md"]
fn bottle_from_sections_sweep_and_fills() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    choose_workbench(&mut h, "wb_generative_shape_design");

    // The wireframe: two sections, the body's guide, the neck's guide and
    // its spine.
    circle_sketch(&mut h, "zx plane", 30.0);
    made(&h, "Sketch.1");
    offset_plane(&mut h, "zx plane", 60.0);
    made(&h, "Plane.1");
    circle_sketch(&mut h, "Plane.1", 20.0);
    made(&h, "Sketch.2");
    line_sketch(&mut h, (30.0, 0.0), (20.0, 60.0));
    made(&h, "Sketch.3");
    line_sketch(&mut h, (20.0, 60.0), (20.0, 90.0));
    made(&h, "Sketch.4");
    line_sketch(&mut h, (0.0, 60.0), (0.0, 90.0));
    made(&h, "Sketch.5");

    // Multi-sections Surface: the two circles picked into Sections, then
    // the Guides box clicked and the line picked. A straight guide
    // through both circles keeps the frustum: its side, pi (R + r) s.
    tool(&mut h, "Multi-sections Surface");
    pick_row(&mut h, "Sketch.1");
    pick_row(&mut h, "Sketch.2");
    pick_box(&mut h, "Guides");
    pick_row(&mut h, "Sketch.3");
    press(&mut h, "OK");
    made(&h, "Multi-sections Surface.1");
    let side = PI * (30.0 + 20.0) * (10.0f64 * 10.0 + 60.0 * 60.0).sqrt();
    near(area(&h, "Multi-sections Surface.1"), side, 1e-3, "body");
    // A closed skin is cut at its coupling rows (two faces at least), where
    // one face would also do.
    between(
        faces(&h, "Multi-sections Surface.1") as f64,
        1.5,
        8.5,
        "body faces",
    );

    // Sweep, Explicit: profile, guide and spine picked in turn (each pick
    // fills the next empty box). The neck: a cylinder R20, 30 long.
    tool(&mut h, "Sweep");
    pick_row(&mut h, "Sketch.2");
    pick_row(&mut h, "Sketch.4");
    pick_row(&mut h, "Sketch.5");
    press(&mut h, "OK");
    made(&h, "Sweep.1");
    let neck = 2.0 * PI * 20.0 * 30.0;
    near(area(&h, "Sweep.1"), neck, 1e-3, "neck");
    between(faces(&h, "Sweep.1") as f64, 1.5, 8.5, "neck faces");

    // The top: a circle R20 on a plane 90 up, filled tangent to the neck
    // (Continuity Tangent, the sweep in Supports): a dome, more than the
    // flat disc, less than a hemisphere and a half.
    offset_plane(&mut h, "zx plane", 90.0);
    made(&h, "Plane.2");
    circle_sketch(&mut h, "Plane.2", 20.0);
    made(&h, "Sketch.6");
    tool(&mut h, "Fill");
    pick_row(&mut h, "Sketch.6");
    choose(&mut h, "Continuity", "Tangent");
    pick_box(&mut h, "Supports");
    pick_row(&mut h, "Sweep.1");
    press(&mut h, "OK");
    made(&h, "Fill.1");
    let disc20 = PI * 400.0;
    let dome = area(&h, "Fill.1");
    between(dome, disc20 * 1.02, disc20 * 3.0, "dome");

    // The bottom: the R30 circle filled (a flat boundary, no support: a
    // planar face).
    tool(&mut h, "Fill");
    pick_row(&mut h, "Sketch.1");
    press(&mut h, "OK");
    made(&h, "Fill.2");
    let bottom = PI * 900.0;
    near(area(&h, "Fill.2"), bottom, 1e-6, "bottom");
    assert_eq!(faces(&h, "Fill.2"), 1, "the bottom is one face");

    // Join with Simplify the result: one closed sheet, nothing lost.
    tool(&mut h, "Join");
    for name in ["Multi-sections Surface.1", "Sweep.1", "Fill.1", "Fill.2"] {
        pick_row(&mut h, name);
    }
    let simplify = field_of_check(&h, "Simplify the result");
    pause(&mut h);
    click_at(&mut h, simplify);
    assert!(
        matches!(row(&h, "f_gsd_simplify"), Some(FieldValue::Bool(true))),
        "Simplify the result is on"
    );
    press(&mut h, "OK");
    made(&h, "Join.1");
    // Nothing lost: the elements' own areas (the body and the neck are
    // fitted, within 1e-3 of the frustum and the cylinder).
    let skin = ["Multi-sections Surface.1", "Sweep.1", "Fill.1", "Fill.2"]
        .iter()
        .map(|name| area(&h, name))
        .sum::<f64>();
    near(area(&h, "Join.1"), skin, 1e-6, "joined");
    let joined = faces(&h, "Join.1");
    between(joined as f64, 3.5, 20.5, "joined faces");

    // Close Surface into PartBody: the frustum, the neck and the dome.
    choose_workbench(&mut h, "wb_part_design");
    tool(&mut h, "Close Surface");
    pick_row(&mut h, "Join.1");
    press(&mut h, "OK");
    made(&h, "CloseSurface.1");
    let frustum = PI * 60.0 / 3.0 * (900.0 + 600.0 + 400.0);
    let cylinder = PI * 400.0 * 30.0;
    let (closed, closed_faces) = body(&h);
    // The dome holds less than a hemisphere and a half of R20.
    let hemisphere = 2.0 / 3.0 * PI * 8000.0;
    between(
        closed,
        (frustum + cylinder) * (1.0 - 1e-3),
        frustum + cylinder + 1.5 * hemisphere,
        "closed",
    );
    assert_eq!(closed_faces, joined, "the solid has the sheet's faces");

    // Edge Fillet R1.5, Propagation Minimal, on the bottom rim seen from
    // below. The rim is cut where the skin's faces meet, so each half is
    // clicked (Minimal takes only what is clicked). The wall leans in by
    // 10 over 60: the corner's sides go along -x and (-10, 60).
    let r = 1.5;
    let (ring, mid) = corner_ring(
        DVec2::new(30.0, 0.0),
        DVec2::new(-1.0, 0.0),
        DVec2::new(-10.0, 60.0),
        r,
    );
    tool(&mut h, "Edge Fillet");
    type_into(&mut h, "Radius", &format!("{r}"));
    choose(&mut h, "Propagation", "Minimal");
    press(&mut h, "Left View");
    pause(&mut h);
    click3d(&mut h, about_y(30.0, 0.0, 45.0));
    click3d(&mut h, about_y(30.0, 0.0, 225.0));
    press(&mut h, "Isometric View");
    press(&mut h, "OK");
    made(&h, "EdgeFillet.1");
    let (filleted, filleted_faces) = body(&h);
    near(closed - filleted, ring, 0.03, "the round's volume");
    assert!(
        filleted_faces >= closed_faces + 1,
        "the rounds: {closed_faces} -> {filleted_faces} faces"
    );

    // Shell 2 inside: the dome clicked from above (Faces to remove), the
    // Faces to ignore box clicked and the two rounds clicked from below
    // (thinner than the wall: the inside keeps a sharp corner). The wall
    // is about the outer area (without the dome) times 2, a little less
    // on these convex faces.
    let t = 2.0;
    tool(&mut h, "Shell");
    type_into(&mut h, "Default inside thickness", &format!("{t}"));
    press(&mut h, "Right View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(6.0, 90.0, 6.0));
    pick_box(&mut h, "Faces to ignore");
    press(&mut h, "Left View");
    pause(&mut h);
    for phi in [45.0, 225.0] {
        click3d(&mut h, about_y(mid.x, mid.y, phi));
    }
    press(&mut h, "Isometric View");
    press(&mut h, "OK");
    made(&h, "Shell.1");
    let (shelled, shelled_faces) = body(&h);
    let outer = side + neck + bottom;
    between(
        shelled,
        0.85 * outer * t,
        1.02 * outer * t,
        "the shell's wall",
    );
    assert!(
        shelled_faces > filleted_faces,
        "inner walls: {filleted_faces} -> {shelled_faces} faces"
    );

    // Hole Ø6, 5 deep, clicked on the neck at 45 degrees (seen from +x):
    // normal to the curved face there, through the wall of 2 into the
    // cavity. The cylinder r 3 through the wall: pi 9 t, the sags of the
    // outer (R20) and inner (R18) walls nearly cancel.
    tool(&mut h, "Hole");
    press(&mut h, "Front View");
    pause(&mut h);
    click3d(&mut h, about_y(20.0, 75.0, 45.0));
    type_into(&mut h, "Diameter", "6");
    type_into(&mut h, "Depth", "5");
    press(&mut h, "Isometric View");
    press(&mut h, "OK");
    made(&h, "Hole.1");
    let (holed, holed_faces) = body(&h);
    near(
        shelled - holed,
        PI * 9.0 * t,
        0.06,
        "the hole through the neck",
    );
    assert_eq!(holed_faces, shelled_faces + 1, "the hole's wall");

    // Undo, redo, save and open again.
    key_mod(&mut h, Modifiers::COMMAND, Key::Z);
    near(body(&h).0, shelled, 1e-9, "undone");
    key_mod(&mut h, Modifiers::COMMAND, Key::Y);
    near(body(&h).0, holed, 1e-9, "redone");
    menu(&mut h, "File", "Save As...");
    assert!(files.stored.borrow().is_some(), "saved");
    press(&mut h, "Open...");
    h.run_steps(10);
    made(&h, "Hole.1");
    let (again, again_faces) = body(&h);
    near(again, holed, 1e-9, "reopened");
    assert_eq!(again_faces, holed_faces, "reopened faces");
    near(area(&h, "Join.1"), skin, 1e-9, "reopened skin");
}

// ------------------------------------------------------------------- G2

const LEFT: &str = "/work/f4/LeftPlate.kpart";
const RIGHT: &str = "/work/f4/RightPlate.kpart";
const BLOCK: &str = "/work/f4/Block.kpart";
const PIN: &str = "/work/f4/Pin.kpart";
const STAND: &str = "/work/f4/Stand.kproduct";
const POST: &str = "/work/f4/Product2.kproduct";

/// The stand's saved parts:
/// - Left plate F4-110: 60 x 60 x 10 at x 0..60, a Ø8 hole through at
///   (20, 30).
/// - Right plate F4-120: 60 x 60 x 10 at x 60..120, a Ø8 hole through at
///   (100, 30); it touches the left plate along x = 60.
/// - Block F4-200: 20 x 20 x 20, a Ø6 hole through at (10, 10).
/// - Pin F4-300: Ø6, 30 long, at (10, 10): in the block's hole.
fn stand_files(files: &MemoryFiles) {
    let v = DVec2::new;
    saved_part(
        files,
        LEFT,
        "F4-110",
        &[
            Step::PadRect(v(0.0, 0.0), v(60.0, 60.0), 10.0),
            Step::PocketCircles(vec![(v(20.0, 30.0), 4.0)], 10.0),
        ],
    );
    saved_part(
        files,
        RIGHT,
        "F4-120",
        &[
            Step::PadRect(v(60.0, 0.0), v(120.0, 60.0), 10.0),
            Step::PocketCircles(vec![(v(100.0, 30.0), 4.0)], 10.0),
        ],
    );
    saved_part(
        files,
        BLOCK,
        "F4-200",
        &[
            Step::PadRect(v(0.0, 0.0), v(20.0, 20.0), 20.0),
            Step::PocketCircles(vec![(v(10.0, 10.0), 3.0)], 20.0),
        ],
    );
    saved_part(
        files,
        PIN,
        "F4-300",
        &[Step::PadCircle(v(10.0, 10.0), 3.0, 30.0)],
    );
}

/// Does a row of Check Clash say what is there now? What is gone since the
/// check before, and pairs this one leaves out, stay in the list with a word.
pub(super) fn is_there_now(text: &str) -> bool {
    let of_before = ["clash_gone", "clash_not_looked_at"];
    !(of_before.iter()).any(|key| text.ends_with(tr(Lang::En, key)))
}

/// The Check Clash rows after Apply, as the list shows them.
fn clash_rows(h: &mut H) -> Vec<String> {
    press(h, "Apply");
    h.run_steps(30);
    let s = &h.state().session;
    s.list_rows("f_clash_results")
        .iter()
        .map(|r| s.list_row_text(r))
        .filter(|t| is_there_now(t))
        .collect()
}

fn count(texts: &[String], what: &str) -> usize {
    texts.iter().filter(|t| t.contains(what)).count()
}

/// The value of the reading row `key` of the open dialog.
fn reading(h: &H, key: &str) -> f64 {
    match row(h, key) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

fn near3(a: DVec3, b: DVec3, tol: f64, what: &str) {
    assert!((a - b).length() < tol, "{what}: {a}, by hand {b}");
}

/// G2 stand. A product with a sub-product of its own (the base: the two
/// plates) and a product document (a post: the block and its pin)
/// inserted twice; the base fixed, the first post put on the left plate
/// (Contact) with its pin on the plate's hole (Coincidence), the second
/// post's pin on the right plate's hole (Coincidence) and its top 25
/// above the plate's top (Offset); Check
/// Clash before and after; Explode at all levels and Undo; saved, closed,
/// opened again and checked again.
#[test]
fn stand_with_sub_products_constraints_clash_and_explode() {
    let files = MemoryFiles::default();
    stand_files(&files);
    let mut h = harness_with(files.clone());
    menu(&mut h, "File", "New Product");
    h.run_steps(5);

    // The post: New Product on the top row, the block and the pin into it.
    h.state_mut().session.click_empty();
    press(&mut h, "New Product");
    pause(&mut h);
    let at = scrolled_to_row(&mut h, "Product1");
    click_at(&mut h, at);
    h.run_steps(10);
    assert_eq!(instances(&h), ["Product2.1"]);
    existing(&mut h, &files, "Product2 (Product2.1)", &[BLOCK, PIN]);

    // The base: New Component (a product of the product's own), the two
    // plates into it.
    h.state_mut().session.click_empty();
    press(&mut h, "New Component");
    pause(&mut h);
    let at = scrolled_to_row(&mut h, "Product1");
    click_at(&mut h, at);
    h.run_steps(10);
    let base = instances(&h).last().unwrap().clone();
    assert_eq!(base, "Product3.1", "{:?}", instances(&h));
    let base_row = format!("Product3 ({base})");
    existing(&mut h, &files, &base_row, &[LEFT, RIGHT]);
    let mut all = instances(&h);
    all.sort();
    assert_eq!(all, ["F4-110.1", "F4-120.1", "Product2.1", "Product3.1"]);

    // Saved: the product where Save As says, the post next to it.
    *files.save_as.borrow_mut() = Some(STAND.into());
    key_mod(&mut h, Modifiers::COMMAND, Key::S);
    h.run_steps(30);
    {
        let saved = files.files.borrow();
        assert!(saved.contains_key(STAND), "{:?}", saved.keys());
        assert!(saved.contains_key(POST), "{:?}", saved.keys());
    }

    // The post a second time, from its file: the same document.
    // Saved, the product is named after its file: its part number was
    // never typed, so the tree's top row shows the name
    // (docs/design/part-number.md).
    existing(&mut h, &files, "Stand", &[POST]);
    let p = product(&h);
    let doc_of = |h: &H, instance: &str| {
        h.state()
            .session
            .components(p)
            .into_iter()
            .find(|c| c.instance == instance)
            .and_then(|c| c.document_id)
    };
    assert!(instances(&h).iter().any(|i| i == "Product2.2"));
    assert_eq!(
        doc_of(&h, "Product2.1"),
        doc_of(&h, "Product2.2"),
        "one post document, two instances"
    );

    // Rough places by the compass: the first post beside the left plate
    // and 15 above it (its bottom seen from below); the second sunk 5 into
    // the right plate, away from its hole.
    for (row_label, instance, at) in [
        (
            "Product2 (Product2.1)",
            "Product2.1",
            DVec3::new(-30.0, 0.0, 25.0),
        ),
        (
            "Product2 (Product2.2)",
            "Product2.2",
            DVec3::new(70.0, 5.0, 5.0),
        ),
    ] {
        h.state_mut().session.click_empty();
        press(&mut h, "Edit Compass");
        h.run_steps(3);
        let r = scrolled_to_row(&mut h, row_label);
        pause(&mut h);
        click_at(&mut h, r);
        h.run_steps(3);
        type_into(&mut h, "Position X", &format!("{}", at.x));
        type_into(&mut h, "Position Y", &format!("{}", at.y));
        type_into(&mut h, "Position Z", &format!("{}", at.z));
        press(&mut h, "Move to position");
        h.run_steps(3);
        press(&mut h, "OK");
        h.run_steps(3);
        near3(translation(&h, instance), at, 1e-9, instance);
    }
    menu(&mut h, "View", "Reset Compass");
    h.run_steps(3);
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);

    // ---- Check Clash between all, Contact + Clash. The plates touch,
    // each pin sits in its block's hole, and the second post goes 5 into
    // the right plate: its block (400 - 9 pi) 5 and its pin 9 pi 5.
    h.state_mut().session.click_empty();
    h.run_steps(3);
    press(&mut h, "Clash");
    h.run_steps(3);
    let before = clash_rows(&mut h);
    assert_eq!(before.len(), 5, "{before:#?}");
    assert_eq!(count(&before, "Clash"), 2, "{before:#?}");
    assert_eq!(count(&before, "Contact"), 3, "{before:#?}");
    let mut volumes = Vec::new();
    for text in before.iter().filter(|t| t.contains("Clash")) {
        let at = tree_or_label(&h, text);
        pause(&mut h);
        click_at(&mut h, at);
        h.run_steps(3);
        near(reading(&h, "f_clash_depth"), 5.0, 1e-3, "clash depth");
        volumes.push(reading(&h, "f_clash_volume"));
    }
    volumes.sort_by(f64::total_cmp);
    near(volumes[0], 45.0 * PI, 1e-3, "the pin in the plate");
    near(
        volumes[1],
        (400.0 - 9.0 * PI) * 5.0,
        1e-3,
        "the block in the plate",
    );
    press(&mut h, "OK");
    h.run_steps(3);

    // ---- Constraints. The base fixed: its row clicked, Fix Component.
    let at = scrolled_to_row(&mut h, &base_row);
    pause(&mut h);
    click_at(&mut h, at);
    press(&mut h, "Fix Component");
    h.run_steps(5);
    // The first post's block bottom on the left plate's top (Contact):
    // it comes down to z 10 where it is.
    constrain(
        &mut h,
        "Contact Constraint",
        DVec3::new(-26.0, 4.0, 25.0),
        DVec3::new(45.0, 10.0, 10.0),
    );
    press(&mut h, "OK");
    update_all(&mut h);
    near3(
        translation(&h, "Product2.1"),
        DVec3::new(-30.0, 0.0, 10.0),
        1e-6,
        "the first post down on the plate's level",
    );
    // Its pin in the left plate's hole (Coincidence of the pin's side and
    // the hole's rim, a circle: its axis), zoomed on.
    let a = 225f64.to_radians();
    let rim = |c: DVec2| DVec3::new(c.x + 4.0 * a.cos(), c.y + 4.0 * a.sin(), 10.0);
    let pin_side = first_seen(&h, round(DVec3::new(-20.0, 10.0, 35.0), DVec3::Z, 3.0));
    constrain_in(
        &mut h,
        "Coincidence Constraint",
        pin_side,
        rim(DVec2::new(20.0, 30.0)),
        true,
    );
    press(&mut h, "OK");
    update_all(&mut h);
    near3(
        translation(&h, "Product2.1"),
        DVec3::new(10.0, 20.0, 10.0),
        1e-4,
        "the first post on the plate",
    );
    // The second post's pin in the right plate's hole, the same way.
    let pin_side = first_seen(&h, round(DVec3::new(80.0, 15.0, 32.0), DVec3::Z, 3.0));
    constrain_in(
        &mut h,
        "Coincidence Constraint",
        pin_side,
        rim(DVec2::new(100.0, 30.0)),
        true,
    );
    press(&mut h, "OK");
    update_all(&mut h);
    let moved = translation(&h, "Product2.2");
    near3(
        DVec3::new(moved.x, moved.y, 0.0),
        DVec3::new(90.0, 20.0, 0.0),
        1e-4,
        "the second pin on the hole's axis",
    );
    // Its block's top 25 above the right plate's top (Offset; the first
    // plane's normal, +z, is the positive side: -25).
    constrain(
        &mut h,
        "Offset Constraint",
        DVec3::new(moved.x + 4.0, moved.y + 4.0, moved.z + 20.0),
        DVec3::new(70.0, 50.0, 10.0),
    );
    let now = value(&h, "f_asm_offset");
    near(now, -(moved.z + 10.0), 1e-6, "the offset the faces have");
    type_into(&mut h, "Offset", "-25");
    choose(&mut h, "Orientation", "Same");
    press(&mut h, "OK");
    update_all(&mut h);
    let placed = |h: &H, what: &str| {
        near3(
            translation(h, "Product2.1"),
            DVec3::new(10.0, 20.0, 10.0),
            1e-4,
            what,
        );
        near3(
            translation(h, "Product2.2"),
            DVec3::new(90.0, 20.0, 15.0),
            1e-4,
            what,
        );
        near3(translation(h, &base), DVec3::ZERO, 1e-12, what);
        let list = h.state().session.constraints(product(h));
        assert_eq!(list.len(), 5, "{what}: {list:?}");
        assert!(
            list.iter().all(|k| k.state == "satisfied"),
            "{what}: {list:?}"
        );
    };
    placed(&h, "constrained");

    // ---- Check Clash again: no clash; the plates, the first post on the
    // left plate and both pins in their blocks touch. The second post
    // stands 5 clear of its plate.
    let check_clash = |h: &mut H, what: &str| {
        h.state_mut().session.click_empty();
        h.run_steps(3);
        press(h, "Clash");
        h.run_steps(3);
        let rows = clash_rows(h);
        assert_eq!(count(&rows, "Clash"), 0, "{what}: {rows:#?}");
        assert_eq!(count(&rows, "Contact"), 4, "{what}: {rows:#?}");
        assert_eq!(rows.len(), 4, "{what}: {rows:#?}");
        press(h, "OK");
        h.run_steps(3);
    };
    check_clash(&mut h, "after the constraints");

    // ---- Explode, Depth All levels, Spread 1. The top level: the box
    // centres of the posts (20, 30, 25) and (100, 30, 30) and of the base
    // (60, 30, 5), their mean (60, 30, 20); each post goes away from it by
    // its distance, the base is fixed and stays. Inside the base (a
    // product of its own) the plates spread about their own centre
    // (60, 30, 5): 30 each along x. The post document is one piece at
    // every depth: its block and pin do not move.
    let start: Vec<(String, DVec3)> = ["Product2.1", "Product2.2", "F4-110.1", "F4-120.1"]
        .iter()
        .map(|n| (n.to_string(), translation(&h, n)))
        .collect();
    let post_doc = h
        .state()
        .session
        .components(p)
        .into_iter()
        .find(|c| c.instance == "Product2.1")
        .and_then(|c| c.document)
        .expect("the post document is open");
    let inside_post = |h: &H| -> Vec<DVec3> {
        h.state()
            .session
            .components(post_doc)
            .iter()
            .map(|c| DVec3::from_array(c.placement.translation))
            .collect()
    };
    let post_parts = inside_post(&h);
    h.state_mut().session.click_empty();
    h.run_steps(3);
    press(&mut h, "Explode");
    h.run_steps(10);
    assert_eq!(h.state().session.active_id(), Some("asm_explode"));
    choose(&mut h, "Depth", "All levels");
    h.run_steps(10);
    let spread = |h: &H, what: &str| {
        let moved: Vec<DVec3> = start.iter().map(|(n, s)| translation(h, n) - *s).collect();
        near3(moved[0], DVec3::new(-40.0, 0.0, 5.0), 1e-6, what);
        near3(moved[1], DVec3::new(40.0, 0.0, 10.0), 1e-6, what);
        near3(moved[2], DVec3::new(-30.0, 0.0, 0.0), 1e-6, what);
        near3(moved[3], DVec3::new(30.0, 0.0, 0.0), 1e-6, what);
        near3(translation(h, &base), DVec3::ZERO, 1e-12, what);
        assert_eq!(inside_post(h), post_parts, "{what}: the post is one piece");
    };
    spread(&h, "All levels");
    press(&mut h, "OK");
    h.run_steps(10);
    assert!(h.state().session.active_id().is_none());
    spread(&h, "after OK");
    // Undo: the whole spread back in one step.
    key_mod(&mut h, Modifiers::COMMAND, Key::Z);
    h.run_steps(10);
    for (n, s) in &start {
        near3(translation(&h, n), *s, 1e-9, n);
    }
    placed(&h, "after Undo");

    // ---- Saved, closed, opened again: the same structure, placements,
    // constraints and clashes.
    key_mod(&mut h, Modifiers::COMMAND, Key::S);
    h.run_steps(30);
    assert!(h.state().session.documents().iter().all(|d| !d.modified));
    key_mod(&mut h, Modifiers::COMMAND, Key::W);
    h.run_steps(10);
    let text = files.files.borrow()[STAND].clone();
    *files.stored.borrow_mut() = Some(text);
    *files.open_location.borrow_mut() = Some(STAND.into());
    menu(&mut h, "File", "Open...");
    h.run_steps(40);
    let mut all = instances(&h);
    all.sort();
    assert_eq!(
        all,
        [
            "F4-110.1",
            "F4-120.1",
            "Product2.1",
            "Product2.2",
            "Product3.1"
        ]
    );
    for c in h.state().session.components(product(&h)) {
        assert_eq!(format!("{:?}", c.status), "Loaded", "{}", c.instance);
    }
    placed(&h, "reopened");
    press(&mut h, "Isometric View");
    pause(&mut h);
    press(&mut h, "Fit All In");
    pause(&mut h);
    check_clash(&mut h, "reopened");
}
