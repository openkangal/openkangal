// SPDX-License-Identifier: AGPL-3.0-or-later
//! Three parts that mix Surface Design and Part Design, built only by
//! what a person does in the window, with the helpers of
//! `app_harness_parts_tests.rs`. Ribbon buttons are pressed, tree rows and
//! faces clicked, values typed into dialog fields and the value bar. The
//! session is only read, for the checks: every area, length and volume is
//! checked against a hand calculation, and each part is saved, reopened, undone
//! and redone at the end.

use super::harness_parts_tests::{
    choose, click3d, double_click, field_of_check, field_of_slot, key, key_mod, names, pause,
    sketch_on_tree_plane, tree_row, type_into, type_keys, type_point, H,
};
use super::site_tests::shown;
use super::tests::{choose_workbench, click_at, harness_with, menu, press};
use crate::files::MemoryFiles;
use eframe::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable as _;
use kangal_core::doc::FeatureId;
use kangal_core::DVec3;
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

/// The build has no failure.
fn no_errors(h: &H, step: &str) {
    let s = &h.state().session;
    assert!(
        s.cx.build.errors.is_empty(),
        "{step}: {:?}",
        s.cx.build
            .errors
            .iter()
            .map(|(f, e)| (s.cx.doc.feature(*f).map(|f| f.name.clone()), *e))
            .collect::<Vec<_>>()
    );
    assert_eq!(s.active_id(), None, "{step}: a dialog is still open");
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

/// The length of the curve feature `name`.
fn length(h: &H, name: &str) -> f64 {
    let s = &h.state().session;
    let shape =
        s.cx.build
            .shape(id(h, name))
            .unwrap_or_else(|| panic!("{name} has no result"));
    kangal_core::measure::wire_length(&shape.solid).0
}

/// The exact volume of PartBody's solid, which must be valid.
fn part_volume(h: &H) -> f64 {
    let s = &h.state().session;
    let body = s.cx.doc.main_body().expect("a PartBody");
    let shape = s.cx.build.shape(body).expect("PartBody has a solid");
    assert_eq!(kangal_core::kernel::check_solid(&shape.solid), Ok(()));
    kangal_core::measure::solid_properties(&shape.solid)
        .expect("measurable")
        .volume
}

fn near(got: f64, want: f64, rel: f64, step: &str) {
    assert!(
        (got - want).abs() <= rel * want.abs().max(1.0),
        "{step}: {got}, by hand {want}"
    );
}

/// Clicks the tree row `name`.
fn pick_row(h: &mut H, name: &str) {
    pause(h);
    let row = tree_row(h, name);
    click_at(h, row);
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

/// Starts the tool `label` with nothing selected: the feature made last
/// stays selected after OK and a tool takes the selection in, so a person who wants to pick every input clears it first.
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

/// A circle centred at the sketch point (x, y), its radius typed into the
/// value bar.
fn typed_circle(h: &mut H, x: f64, y: f64, r: f64) {
    press(h, "Circle");
    type_point(h, x, y);
    key(h, Key::Tab);
    key(h, Key::Tab);
    type_keys(h, &format!("{r}"));
    key(h, Key::Enter);
    key(h, Key::Escape);
}

/// An open profile through `points`, typed into the value bar, then an
/// axis from `axis.0` to `axis.1` from the CREATE menu.
fn typed_profile(h: &mut H, points: &[(f64, f64)], axis: Option<((f64, f64), (f64, f64))>) {
    press(h, "Profile");
    for &(x, y) in points {
        type_point(h, x, y);
    }
    key(h, Key::Escape);
    if let Some((a, b)) = axis {
        menu(h, "CREATE", "Axis");
        type_point(h, a.0, a.1);
        type_point(h, b.0, b.1);
        key(h, Key::Escape);
    }
    press(h, "Finish Sketch");
    pause(h);
}

/// Ctrl+Z, which takes the last feature back (PartBody's volume is
/// `undone`), and Ctrl+Y, after which `check` holds again; then the
/// document is saved and opened in the next run (while it is open, Open would
/// only show it) and `check` holds on the reopened part. A document just opened has nothing to undo: Ctrl+Z
/// leaves it as it is.
fn save_reopen_undo_redo(h: &mut H, files: &MemoryFiles, undone: f64, check: &dyn Fn(&H, &str)) {
    key_mod(h, Modifiers::COMMAND, Key::Z);
    near(part_volume(h), undone, 1e-6, "undone");
    key_mod(h, Modifiers::COMMAND, Key::Y);
    check(h, "redone");
    menu(h, "File", "Save As...");
    assert!(files.stored.borrow().is_some(), "saved");
    *h = harness_with(files.clone());
    press(h, "Open...");
    h.run_steps(10);
    check(h, "reopened");
    key_mod(h, Modifiers::COMMAND, Key::Z);
    check(h, "nothing to undo after Open");
}

// ------------------------------------------------------------------- Bottle
// housing

/// Bottle housing of surfaces. A wall and shoulder revolved from an open
/// profile, a bottom disc revolved from a line, joined; a neck extruded from a
/// circle on a plane offset from zx; Trim of the joined skin with the neck; a
/// plane offset 40 and the Intersection curve on the skin; Split by a plane at
/// the neck's top; Boundary of the rim and Extract of the bottom face; a
/// Translate copy of the extract and its Symmetry; Close Surface into PartBody,
/// a Pocket and an Edge Fillet on the closed solid.
#[test]
fn bottle_housing_of_surfaces() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    choose_workbench(&mut h, "wb_generative_shape_design");
    // Wall and shoulder: (30, 0) - (30, 80) - (0, 110) about the y axis.
    sketch_on_tree_plane(&mut h, "xy plane");
    typed_profile(
        &mut h,
        &[(30.0, 0.0), (30.0, 80.0), (0.0, 110.0)],
        Some(((0.0, -10.0), (0.0, 130.0))),
    );
    tool(&mut h, "Revolve");
    pick_row(&mut h, "Sketch.1");
    press(&mut h, "OK");
    no_errors(&h, "Revolute.1");
    let wall = 2.0 * PI * 30.0 * 80.0;
    let cone = PI * 30.0 * 30.0 * 2f64.sqrt();
    near(area(&h, "Revolute.1"), wall + cone, 1e-6, "wall and cone");

    // Bottom: the line (0, 0) - (30, 0) revolved: a disc R30.
    sketch_on_tree_plane(&mut h, "xy plane");
    typed_profile(
        &mut h,
        &[(0.0, 0.0), (30.0, 0.0)],
        Some(((0.0, -10.0), (0.0, 130.0))),
    );
    tool(&mut h, "Revolve");
    pick_row(&mut h, "Sketch.2");
    press(&mut h, "OK");
    no_errors(&h, "Revolute.2");
    let disc = PI * 900.0;
    near(area(&h, "Revolute.2"), disc, 1e-6, "bottom");

    // Join of the two, picked in the tree.
    tool(&mut h, "Join");
    pick_row(&mut h, "Revolute.1");
    pick_row(&mut h, "Revolute.2");
    press(&mut h, "OK");
    no_errors(&h, "Join.1");
    near(area(&h, "Join.1"), wall + cone + disc, 1e-6, "joined");

    // Neck: a circle R10 on a plane 90 up, extruded 40 (y 90 to 130).
    offset_plane(&mut h, "zx plane", 90.0);
    sketch_on_tree_plane(&mut h, "Plane.1");
    typed_circle(&mut h, 0.0, 0.0, 10.0);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    tool(&mut h, "Extrude");
    pick_row(&mut h, "Sketch.3");
    type_into(&mut h, "Limit 1", "40");
    press(&mut h, "OK");
    no_errors(&h, "Extrude.1");
    near(area(&h, "Extrude.1"), 2.0 * PI * 10.0 * 40.0, 1e-6, "neck");

    // Trim of the skin with the neck: the cone's tip and the neck inside
    // the skin go; the cone meets the neck at y = 100 (radius 10).
    tool(&mut h, "Trim");
    pick_row(&mut h, "Join.1");
    pick_row(&mut h, "Extrude.1");
    press(&mut h, "OK");
    no_errors(&h, "Trim.1");
    let frustum = PI * (30.0 + 10.0) * 20.0 * 2f64.sqrt();
    let neck = |top: f64| 2.0 * PI * 10.0 * (top - 100.0);
    near(
        area(&h, "Trim.1"),
        wall + frustum + disc + neck(130.0),
        1e-6,
        "trimmed",
    );

    // A plane 40 up and the Intersection with the skin: the circle R30.
    offset_plane(&mut h, "zx plane", 40.0);
    tool(&mut h, "Intersection");
    pick_row(&mut h, "Trim.1");
    pick_row(&mut h, "Plane.2");
    press(&mut h, "OK");
    no_errors(&h, "Intersect.1");
    let ring = names(&h).last().unwrap().clone();
    near(length(&h, &ring), 2.0 * PI * 30.0, 1e-6, "intersection");

    // Split by a plane at y = 120: the neck is 20 long. The plane's
    // normal (+y) side is kept first: the neck's top 10;
    // Other side keeps the bottle.
    offset_plane(&mut h, "zx plane", 120.0);
    tool(&mut h, "Split");
    pick_row(&mut h, "Trim.1");
    pick_row(&mut h, "Plane.3");
    pause(&mut h);
    press(&mut h, "Other side");
    press(&mut h, "OK");
    no_errors(&h, "Split.1");
    let skin = wall + frustum + disc + neck(120.0);
    near(area(&h, "Split.1"), skin, 1e-6, "split");

    // Boundary of the skin: the neck's rim; Extract of the bottom face.
    tool(&mut h, "Boundary");
    pick_row(&mut h, "Split.1");
    press(&mut h, "OK");
    no_errors(&h, "Boundary.1");
    near(length(&h, "Boundary.1"), 2.0 * PI * 10.0, 1e-6, "rim");
    tool(&mut h, "Extract");
    press(&mut h, "Left View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(10.0, 0.0, 5.0));
    press(&mut h, "Isometric View");
    press(&mut h, "OK");
    no_errors(&h, "Extract.1");
    near(area(&h, "Extract.1"), disc, 1e-6, "extract");

    // A copy of the bottom 100 along x (the yz plane's normal), and its
    // mirror image about the yz plane.
    tool(&mut h, "Translate");
    pick_row(&mut h, "Extract.1");
    let direction = field_of_slot(&h, "Direction");
    pause(&mut h);
    click_at(&mut h, direction);
    pick_row(&mut h, "yz plane");
    type_into(&mut h, "Distance", "100");
    press(&mut h, "OK");
    no_errors(&h, "Translat.1");
    near(area(&h, "Translat.1"), disc, 1e-6, "translated");
    tool(&mut h, "Symmetry");
    pick_row(&mut h, "Translat.1");
    pick_row(&mut h, "yz plane");
    press(&mut h, "OK");
    no_errors(&h, "Symmetry.1");
    near(area(&h, "Symmetry.1"), disc, 1e-6, "mirrored");

    // Close Surface into PartBody: the bottle as a solid.
    choose_workbench(&mut h, "wb_part_design");
    tool(&mut h, "Close Surface");
    pick_row(&mut h, "Split.1");
    press(&mut h, "OK");
    no_errors(&h, "CloseSurface.1");
    let cylinder = PI * 900.0 * 80.0;
    let shoulder = PI * 20.0 / 3.0 * (900.0 + 300.0 + 100.0);
    let neck_volume = PI * 100.0 * 20.0;
    let bottle = cylinder + shoulder + neck_volume;
    near(part_volume(&h), bottle, 1e-6, "closed");

    // A pocket R5, 10 deep, up from the bottom (a circle on the zx plane).
    sketch_on_tree_plane(&mut h, "zx plane");
    typed_circle(&mut h, 0.0, 0.0, 5.0);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Pocket");
    type_into(&mut h, "Length", "10");
    // The pocket goes against the sketch's normal (+y), out of the bottle:
    // Reverse direction sends it up into the material.
    press(&mut h, "Reverse direction");
    press(&mut h, "OK");
    no_errors(&h, "Pocket.1");
    let pocket = PI * 25.0 * 10.0;
    near(part_volume(&h), bottle - pocket, 1e-6, "pocket");

    // Edge Fillet R3 on the bottom rim. By Pappus: the corner's area
    // (1 - pi/4) r^2 about the axis at its centroid, d = r (10 - 3 pi) /
    // (12 - 3 pi) in from the rim.
    tool(&mut h, "Edge Fillet");
    type_into(&mut h, "Radius", "3");
    press(&mut h, "Left View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(0.0, 0.0, 30.0));
    press(&mut h, "Isometric View");
    press(&mut h, "OK");
    no_errors(&h, "EdgeFillet.1");
    let r = 3.0;
    let d = r * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);
    let fillet = (1.0 - PI / 4.0) * r * r * 2.0 * PI * (30.0 - d);
    let done = bottle - pocket - fillet;
    near(part_volume(&h), done, 1e-6, "fillet");

    save_reopen_undo_redo(&mut h, &files, bottle - pocket, &|h, step| {
        no_errors(h, step);
        near(part_volume(h), done, 1e-6, step);
        near(area(h, "Split.1"), skin, 1e-6, step);
    });
}

// ------------------------------------------------------------------- Cover

/// A line from the sketch point `a` to `b`, typed into the value bar.
fn typed_line(h: &mut H, a: (f64, f64), b: (f64, f64)) {
    press(h, "Line");
    type_point(h, a.0, a.1);
    type_point(h, b.0, b.1);
    key(h, Key::Escape);
}

/// Cover: a block 50 x 40 x 60 padded from a typed rectangle; Split by a sheet
/// extruded from an inclined line on the yz plane (the top then slopes from y =
/// 31.25 at z = 0 to 38.75 at z = 60); Shell 2 with the bottom removed; a Hole
/// Ø6 Up to last clicked on the cut face and a Rectangular Pattern of three
/// along -x, spacing 15; Draft Angle 2° on the two side faces x = ±25 from the
/// zx plane; a handle: a three point arc R12 on a plane at the front face,
/// extruded 20 out and thickened 3 (Thick Surface).
#[test]
fn cover_from_a_split_block_and_a_thickened_surface() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    sketch_on_tree_plane(&mut h, "xy plane");
    press(&mut h, "Rectangle");
    type_point(&mut h, -25.0, 0.0);
    type_point(&mut h, 25.0, 40.0);
    key(&mut h, Key::Escape);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Pad");
    type_into(&mut h, "Length", "60");
    press(&mut h, "OK");
    no_errors(&h, "Pad.1");
    near(part_volume(&h), 50.0 * 40.0 * 60.0, 1e-6, "block");

    // The cutting sheet: on the yz plane (sketch x is y, sketch y is z) a
    // line from (30, -10) to (40, 70), extruded 30 both ways along x.
    choose_workbench(&mut h, "wb_generative_shape_design");
    sketch_on_tree_plane(&mut h, "yz plane");
    typed_line(&mut h, (30.0, -10.0), (40.0, 70.0));
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    tool(&mut h, "Extrude");
    pick_row(&mut h, "Sketch.2");
    type_into(&mut h, "Limit 1", "30");
    type_into(&mut h, "Limit 2", "30");
    press(&mut h, "OK");
    no_errors(&h, "Extrude.1");
    near(area(&h, "Extrude.1"), 6500f64.sqrt() * 60.0, 1e-6, "sheet");

    // Split: the part under the sheet stays. Its top: y = 31.25 + z / 8.
    // The sheet's normal side (up) is kept first; the other side is the
    // block under it.
    choose_workbench(&mut h, "wb_part_design");
    tool(&mut h, "Split");
    pick_row(&mut h, "Extrude.1");
    press(&mut h, "Keep the other side");
    press(&mut h, "OK");
    no_errors(&h, "Split.1");
    let top = |z: f64| 31.25 + z / 8.0;
    let split = 50.0 * 60.0 * top(30.0);
    near(part_volume(&h), split, 1e-6, "split");

    // Shell 2 inside, the bottom face (y = 0) removed, picked in Left View
    // (from -y). The cavity is the block offset 2 in (x 46 wide, z 2 to 58, the
    // top plane moved 2 along its normal). (Shelling after the holes is
    // refused.)
    tool(&mut h, "Shell");
    press(&mut h, "Left View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(5.0, 0.0, 10.0));
    press(&mut h, "Isometric View");
    type_into(&mut h, "Default inside thickness", "2");
    press(&mut h, "OK");
    no_errors(&h, "Shell.1");
    let c = 31.25 - 65f64.sqrt() / 4.0;
    let inner = 46.0 * (56.0 * c + (58.0 * 58.0 - 2.0 * 2.0) / 16.0);
    let shelled = split - inner;
    near(part_volume(&h), shelled, 1e-6, "shell");

    // A hole Ø6 Up to last at (15, top(30), 30) on the cut face: along the
    // face's normal through the top wall, 2 thick, into the cavity.
    tool(&mut h, "Hole");
    click3d(&mut h, DVec3::new(15.0, top(30.0), 30.0));
    type_into(&mut h, "Diameter", "6");
    choose(&mut h, "Extension", "Up to last");
    press(&mut h, "OK");
    no_errors(&h, "Hole.1");
    let hole = PI * 9.0 * 2.0;
    near(part_volume(&h), shelled - hole, 1e-6, "hole");

    // Rectangular Pattern of the hole (still selected after its OK):
    // 3 along -x (the yz plane's normal, reversed), spacing 15.
    press(&mut h, "Rectangular Pattern");
    let reference = field_of_slot(&h, "Reference element");
    pause(&mut h);
    click_at(&mut h, reference);
    pick_row(&mut h, "yz plane");
    type_into(&mut h, "Instance(s)", "3");
    type_into(&mut h, "Spacing", "15");
    let reverse = field_of_check(&h, "Reverse");
    pause(&mut h);
    click_at(&mut h, reverse);
    press(&mut h, "OK");
    no_errors(&h, "RectPattern.1");
    let shelled = shelled - 3.0 * hole;
    near(part_volume(&h), shelled, 1e-6, "pattern");

    // Draft Angle 2° on the faces x = 25 (Front View) and x = -25 (Back
    // View), neutral the zx plane: each outer face loses a wedge,
    // 1/2 tan 2° top(z)^2 at each z.
    tool(&mut h, "Draft Angle");
    type_into(&mut h, "Angle", "2");
    press(&mut h, "Front View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(25.0, 10.0, 30.0));
    press(&mut h, "Back View");
    pause(&mut h);
    click3d(&mut h, DVec3::new(-25.0, 10.0, 30.0));
    press(&mut h, "Isometric View");
    let neutral = field_of_slot(&h, "Neutral element");
    pause(&mut h);
    click_at(&mut h, neutral);
    pick_row(&mut h, "zx plane");
    press(&mut h, "OK");
    no_errors(&h, "Draft.1");
    let t = 2f64.to_radians().tan();
    let wedge = 0.5 * t * 8.0 / 3.0 * (top(60.0).powi(3) - top(0.0).powi(3));
    let drafted = shelled - 2.0 * wedge;
    near(part_volume(&h), drafted, 1e-6, "draft");

    // The handle: an arc R12 about (0, 15) on a plane at the front face,
    // over the top from (12, 15) to (-12, 15), extruded 20 out and
    // thickened 3.
    offset_plane(&mut h, "xy plane", 60.0);
    choose_workbench(&mut h, "wb_generative_shape_design");
    sketch_on_tree_plane(&mut h, "Plane.1");
    press(&mut h, "Three Point Arc");
    type_point(&mut h, 12.0, 15.0);
    type_point(&mut h, 0.0, 27.0);
    type_point(&mut h, -12.0, 15.0);
    key(&mut h, Key::Escape);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    tool(&mut h, "Extrude");
    pick_row(&mut h, "Sketch.4");
    // (Sketch.3 is the hole's positioning sketch.)
    type_into(&mut h, "Limit 1", "20");
    press(&mut h, "OK");
    no_errors(&h, "Extrude.2");
    near(area(&h, "Extrude.2"), PI * 12.0 * 20.0, 1e-6, "arc sheet");
    choose_workbench(&mut h, "wb_part_design");
    tool(&mut h, "Thick Surface");
    pick_row(&mut h, "Extrude.2");
    type_into(&mut h, "First Offset", "3");
    press(&mut h, "OK");
    no_errors(&h, "ThickSurface.1");
    let handle = PI / 2.0 * (15.0 * 15.0 - 12.0 * 12.0) * 20.0;
    let done = drafted + handle;
    near(part_volume(&h), done, 1e-6, "handle");

    save_reopen_undo_redo(&mut h, &files, drafted, &|h, step| {
        no_errors(h, step);
        near(part_volume(h), done, 1e-6, step);
    });
}

// ------------------------------------------------------------------- Bracket
// of wireframe

/// A point by coordinates, typed into the Point dialog.
fn typed_point3(h: &mut H, x: f64, y: f64, z: f64) {
    tool(h, "Point");
    type_into(h, "X", &format!("{x}"));
    type_into(h, "Y", &format!("{y}"));
    type_into(h, "Z", &format!("{z}"));
    press(h, "OK");
}

/// Double-clicks the tree row `name` (its definition opens), types
/// `value` into the field `label` and confirms.
fn redefine(h: &mut H, name: &str, label: &str, value: &str) {
    let row = tree_row(h, name);
    double_click(h, row);
    pause(h);
    type_into(h, label, value);
    press(h, "OK");
    pause(h);
}

/// The position of the point feature `name`.
fn point_of(h: &H, name: &str) -> DVec3 {
    let s = &h.state().session;
    let f = id(h, name);
    if let Some(kangal_core::reference::Resolved::Point(p)) = s.cx.build.resolved(f) {
        return p;
    }
    let shape = s.cx.build.shape(f).expect("a point");
    shape.solid.vertices[0]
}

/// Bracket of wireframe: two nested geometrical sets holding three points by
/// coordinates, a line, a polyline with a corner radius, a circle on an offset
/// plane and a projection; PartBody back in work, a circle sketched on the yz
/// plane swept along the polyline (Rib), the rib mirrored; a point moved (the
/// change goes through the polyline, the rib and the mirror); then a point
/// moved so that the polyline's radius no longer fits: the update stops at the
/// polyline and Ctrl+Z mends it.
#[test]
fn bracket_driven_by_wireframe() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    // Two geometrical sets, the second inside the first (its Father is the set
    // in work), from the WIREFRAME group.
    choose_workbench(&mut h, "wb_generative_shape_design");
    tool(&mut h, "Geometrical Set");
    press(&mut h, "OK");
    tool(&mut h, "Geometrical Set");
    press(&mut h, "OK");
    pause(&mut h);
    let (outer, inner) = (id(&h, "Geometrical Set.1"), id(&h, "Geometrical Set.2"));
    let doc = &h.state().session.cx.doc;
    assert_eq!(doc.father_of(inner), Some(outer), "nested");

    // Three points, a line through two of them, a polyline through all.
    typed_point3(&mut h, 0.0, 0.0, 0.0);
    typed_point3(&mut h, 50.0, 0.0, 0.0);
    typed_point3(&mut h, 50.0, 0.0, 30.0);
    no_errors(&h, "Point.3");
    assert_eq!(point_of(&h, "Point.3"), DVec3::new(50.0, 0.0, 30.0));
    assert_eq!(
        h.state().session.cx.doc.container_of(id(&h, "Point.1")),
        Some(inner),
        "the points go into the set in work"
    );
    tool(&mut h, "Line");
    pick_row(&mut h, "Point.1");
    pick_row(&mut h, "Point.2");
    press(&mut h, "OK");
    no_errors(&h, "Line.1");
    tool(&mut h, "Polyline");
    pick_row(&mut h, "Point.1");
    pick_row(&mut h, "Point.2");
    pick_row(&mut h, "Point.3");
    type_into(&mut h, "Radius", "10");
    press(&mut h, "OK");
    no_errors(&h, "Polyline.1");
    // Two legs less the radius at the corner, plus the quarter arc.
    let path = |rise: f64| 50.0 + rise - 20.0 + 5.0 * PI;
    near(length(&h, "Polyline.1"), path(30.0), 1e-6, "polyline");

    // A plane through Point.2 parallel to yz, a circle R8 about Point.2
    // on it, and Point.3 projected onto the xy plane.
    offset_plane(&mut h, "yz plane", 50.0);
    tool(&mut h, "Circle");
    pick_row(&mut h, "Point.2");
    pick_row(&mut h, "Plane.1");
    type_into(&mut h, "Radius", "8");
    press(&mut h, "OK");
    no_errors(&h, "Circle.1");
    near(length(&h, "Circle.1"), 16.0 * PI, 1e-6, "circle");
    tool(&mut h, "Projection");
    pick_row(&mut h, "Point.3");
    // Projected takes several elements: its Support box is clicked
    // first.
    let support = field_of_slot(&h, "Support");
    click_at(&mut h, support);
    pick_row(&mut h, "xy plane");
    press(&mut h, "OK");
    no_errors(&h, "Project.1");
    let projected = names(&h).last().unwrap().clone();
    assert!(point_of(&h, &projected).distance(DVec3::new(50.0, 0.0, 0.0)) < 1e-9);

    // PartBody in work again (its tree menu); a circle R4 at the
    // polyline's start, on the yz plane; Rib along the polyline.
    choose_workbench(&mut h, "wb_part_design");
    pause(&mut h);
    h.get_by_label("PartBody").click_secondary();
    h.run_steps(3);
    press(&mut h, "Define In Work Object");
    sketch_on_tree_plane(&mut h, "yz plane");
    typed_circle(&mut h, 0.0, 0.0, 4.0);
    press(&mut h, "Finish Sketch");
    pause(&mut h);
    press(&mut h, "Rib");
    pick_row(&mut h, "Polyline.1");
    press(&mut h, "OK");
    no_errors(&h, "Rib.1");
    let rib = |rise: f64| 16.0 * PI * path(rise);
    near(part_volume(&h), rib(30.0), 1e-6, "rib");

    // Mirror about the yz plane: the copy meets the rib on its start disc.
    tool(&mut h, "Mirror");
    pick_row(&mut h, "yz plane");
    press(&mut h, "OK");
    no_errors(&h, "Mirror.1");
    near(part_volume(&h), 2.0 * rib(30.0), 1e-6, "mirror");

    // Point.3 moved up 10: the polyline, the rib and the mirror follow.
    redefine(&mut h, "Point.3", "Z", "40");
    no_errors(&h, "Point.3 moved");
    near(
        length(&h, "Polyline.1"),
        path(40.0),
        1e-6,
        "longer polyline",
    );
    near(part_volume(&h), 2.0 * rib(40.0), 1e-6, "longer rib");

    // Point.2 moved to x = 1: the corner needs 10 tan(θ/2) = 3.56 of the first
    // leg (1). The update stops at the polyline: the features after it are not
    // updated. Ctrl+Z mends it.
    redefine(&mut h, "Point.2", "X", "1");
    pause(&mut h);
    let s = &h.state().session;
    let poly = id(&h, "Polyline.1");
    assert!(
        s.cx.build.error(poly).is_some(),
        "the polyline fails: {:?}",
        s.cx.build.errors
    );
    let failed: Vec<FeatureId> = s.cx.build.errors.iter().map(|e| e.0).collect();
    assert_eq!(failed, vec![poly], "the update stops at the first failure");
    let mut not_updated = s.not_updated_features();
    not_updated.sort();
    let mut after = vec![id(&h, "Rib.1"), id(&h, "Mirror.1")];
    after.sort();
    assert!(
        after.iter().all(|f| not_updated.contains(f)),
        "the rib and the mirror are not updated: {not_updated:?}"
    );
    // The Update Diagnosis window names the polyline and why; Close.
    assert!(h.query_by_label("Update Diagnosis").is_some(), "the window");
    let reason = kangal_core::i18n::tr(kangal_core::i18n::Lang::En, "err_gsd_polyline_radius");
    assert!(shown(&h, reason), "the reason {reason}");
    press(&mut h, "Close");
    pause(&mut h);
    assert!(h.state().session.update_diagnosis().is_none(), "closed");
    key_mod(&mut h, Modifiers::COMMAND, Key::Z);
    pause(&mut h);
    no_errors(&h, "mended");
    near(part_volume(&h), 2.0 * rib(40.0), 1e-6, "mended");

    save_reopen_undo_redo(&mut h, &files, 2.0 * rib(30.0), &|h, step| {
        no_errors(h, step);
        near(part_volume(h), 2.0 * rib(40.0), 1e-6, step);
        near(length(h, "Polyline.1"), path(40.0), 1e-6, step);
    });
}
