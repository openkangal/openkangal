// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Extrude and Surface Revolve (G4), driven through the session like a
//! user: open and closed profiles drawn in sketches, swept into sheets in a
//! geometrical set, edited, undone, saved, opened.

use crate::command::{FieldValue, Pick};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::Role;
use crate::session::Session;
use crate::sketch::{ElementId, ElementRole, SketchEntity};
use glam::DVec2;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::check::check_sheet;
use kangal_kernel::measure::sheet_properties;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * (1.0 + b.abs()), "{a} vs {b}");
}

/// A sketch on `plane` holding `curves` and, when given, an Axis line
/// (the last element). Leaves the Sketcher.
fn sketch_of(
    s: &mut Session,
    plane: &str,
    curves: &[SketchEntity],
    axis: Option<(DVec2, DVec2)>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, plane);
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    if let Some((a, b)) = axis {
        let e = sk.add(line(a, b));
        sk.set_role(e, ElementRole::Axis);
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    id
}

/// The open profile of a bent bracket wall, drawn with the Profile tool
/// on the xy plane: up 30, across 40, down 20 (three lines, one chain).
fn bracket_profile(s: &mut Session) -> FeatureId {
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    assert!(s.run("profile"));
    for (x, y) in [(0.0, 0.0), (0.0, 30.0), (40.0, 30.0), (40.0, 10.0)] {
        s.point(v(x, y), 0.0);
    }
    s.cancel();
    assert!(s.run("exit_sketch"));
    s.click_empty();
    assert_eq!(s.cx.doc.sketch(id).unwrap().elements.len(), 3);
    id
}

/// The sheet `feature` made, checked.
fn sheet(s: &Session, feature: FeatureId) -> &kangal_kernel::brep::Solid {
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    assert_eq!(check_sheet(&shape.solid), Ok(()));
    &shape.solid
}

fn area(s: &Session, feature: FeatureId) -> f64 {
    sheet_properties(sheet(s, feature)).unwrap().area
}

fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("a dialog")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no field {key}"))
        .value
}

fn filled(s: &Session, key: &str) -> Option<Pick> {
    match field(s, key) {
        FieldValue::Slot { filled, .. } => filled,
        other => panic!("{key} is {other:?}"),
    }
}

#[test]
fn an_open_bracket_profile_extrudes_into_a_surface_in_a_new_geometrical_set() {
    let mut s = Session::new();
    let sketch = bracket_profile(&mut s);
    // The dialog opens at once with an empty Profile box: no error.
    assert!(s.run("gsd_extrude"));
    assert_eq!(s.error, None);
    assert_eq!(filled(&s, "f_profile"), None);
    assert_eq!(
        s.prompt(),
        "Select the profile: a sketch, open or closed, or curves and edges"
    );
    // OK with the box empty says what is missing and keeps the dialog.
    s.ok();
    assert_eq!(s.error, Some("err_no_profile"));
    assert_eq!(s.active_id(), Some("gsd_extrude"));
    s.error = None;
    s.click(sketch, false);
    assert_eq!(filled(&s, "f_profile"), Some(Pick::Feature(sketch)));
    s.set_field("f_gsd_limit1", FieldValue::Length(25.0));
    assert!(s.preview.is_some(), "the sheet is previewed");
    s.ok();
    assert_eq!(s.error, None);
    let extrude = id_of(&s, "Extrude.1");
    // A body was in work: the surface went into a new geometrical set.
    let set = id_of(&s, "Geometrical Set.1");
    assert_eq!(s.cx.doc.container_of(extrude), Some(set));
    assert_eq!(s.result_kind(extrude), Some(BodyKind::Sheet));
    near(area(&s, extrude), (30.0 + 40.0 + 20.0) * 25.0);
    // One connected piece, a face per line named Side of its element.
    let shape = s.cx.build.shape(extrude).unwrap();
    assert_eq!(shape.solid.shells.len(), 1);
    let mut elements: Vec<u32> = shape.faces.iter().map(|f| f.element.0).collect();
    elements.sort_unstable();
    assert_eq!(elements, [1, 2, 3]);
    assert!(shape.faces.iter().all(|f| f.role == Role::Side));
    // The sketch stays shown in surface design.
    assert!(!s.cx.doc.feature(sketch).unwrap().hidden);
    // Selected, one undo step.
    assert!(s
        .cx
        .selection
        .contains(&crate::command::SelItem::Feature(extrude)));
    assert!(s.cx.doc.undo());
    s.rebuild();
    assert!(s.cx.doc.state.features.iter().all(|f| f.id != extrude));
}

#[test]
fn selecting_the_sketch_first_fills_the_profile_box() {
    let mut s = Session::new();
    let sketch = bracket_profile(&mut s);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    assert_eq!(filled(&s, "f_profile"), Some(Pick::Feature(sketch)));
    s.ok();
    assert_eq!(s.error, None);
    let extrude = id_of(&s, "Extrude.1");
    near(area(&s, extrude), 90.0 * 20.0);
}

#[test]
fn limits_mirror_and_reverse_set_where_the_surface_lies() {
    let mut s = Session::new();
    let sketch = bracket_profile(&mut s);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(10.0));
    s.set_field("f_gsd_limit2", FieldValue::Length(-4.0));
    s.ok();
    let extrude = id_of(&s, "Extrude.1");
    near(area(&s, extrude), 90.0 * 6.0);
    let z = |s: &Session| {
        let b = crate::body::bounds(&s.cx.build.shape(extrude).unwrap().solid).unwrap();
        (b.0.z, b.1.z)
    };
    let (lo, hi) = z(&s);
    near(lo, 4.0);
    near(hi, 10.0);
    // Reverse: below the sketch plane.
    s.activate(extrude);
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    let (lo, hi) = z(&s);
    near(lo, -10.0);
    near(hi, -4.0);
    // Mirrored: Limit 1 on both sides; Limit 2 leaves the dialog.
    s.activate(extrude);
    s.set_field("f_mirrored", FieldValue::Bool(true));
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "f_gsd_limit2"));
    s.ok();
    near(area(&s, extrude), 90.0 * 20.0);
    // Limits that give no length: the note says so and OK is refused.
    s.activate(extrude);
    s.set_field("f_mirrored", FieldValue::Bool(false));
    s.set_field("f_gsd_limit1", FieldValue::Length(3.0));
    s.set_field("f_gsd_limit2", FieldValue::Length(-3.0));
    assert_eq!(
        s.field_text("f_gsd_state"),
        "Limit 1 and Limit 2 together give no length"
    );
    s.ok();
    assert_eq!(s.error, Some("err_gsd_extrude_limits"));
    s.cancel();
    near(area(&s, extrude), 90.0 * 20.0);
}

#[test]
fn a_direction_element_makes_an_oblique_surface_and_one_in_the_plane_is_refused() {
    let mut s = Session::new();
    // The wall's profile on xy, and a line of a sketch on the yz plane
    // leaning 45 degrees: the direction.
    let sketch = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(40.0, 0.0))], None);
    let lean = sketch_of(
        &mut s,
        "yz plane",
        &[line(v(0.0, 0.0), v(10.0, 10.0))],
        None,
    );
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field(
        "f_gsd_direction",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(
        s.prompt(),
        "Select the direction: a line, an edge, a plane or an axis (empty: the sketch normal)"
    );
    s.click_sketch_element(lean, ElementId(1), false);
    assert!(filled(&s, "f_gsd_direction").is_some());
    s.set_field("f_gsd_limit1", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let extrude = id_of(&s, "Extrude.1");
    // The line along x swept along (0, 1, 1)/sqrt 2: a 40 x 10 rectangle.
    near(area(&s, extrude), 400.0);
    // A direction in the sketch plane: the xy plane's own x axis line.
    let flat = sketch_of(&mut s, "xy plane", &[line(v(0.0, 5.0), v(10.0, 5.0))], None);
    s.activate(extrude);
    s.set_field(
        "f_gsd_direction",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_sketch_element(flat, ElementId(1), false);
    assert_eq!(
        s.field_text("f_gsd_state"),
        "The direction lies in the plane of the profile"
    );
    s.ok();
    assert_eq!(s.error, Some("err_gsd_dir_in_plane"));
    s.cancel();
}

#[test]
fn several_chains_a_closed_loop_and_a_circle_make_one_surface_of_pieces() {
    let mut s = Session::new();
    let curves = [
        // An open chain.
        line(v(0.0, 0.0), v(20.0, 0.0)),
        line(v(20.0, 0.0), v(20.0, 10.0)),
        // A closed square.
        line(v(40.0, 0.0), v(50.0, 0.0)),
        line(v(50.0, 0.0), v(50.0, 10.0)),
        line(v(50.0, 10.0), v(40.0, 10.0)),
        line(v(40.0, 10.0), v(40.0, 0.0)),
        // A circle.
        SketchEntity::Circle {
            center: v(80.0, 5.0),
            radius: 5.0,
        },
    ];
    let sketch = sketch_of(&mut s, "xy plane", &curves, None);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let extrude = id_of(&s, "Extrude.1");
    let solid = sheet(&s, extrude);
    assert_eq!(solid.shells.len(), 3);
    near(area(&s, extrude), (30.0 + 40.0 + TAU * 5.0) * 10.0);
}

#[test]
fn sketch_edits_rebuild_the_surface_and_a_deleted_sketch_breaks_it() {
    let mut s = Session::new();
    let sketch = bracket_profile(&mut s);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.ok();
    let extrude = id_of(&s, "Extrude.1");
    near(area(&s, extrude), 90.0 * 20.0);
    // Closing the profile: a tube without caps.
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(line(v(40.0, 10.0), v(0.0, 0.0)));
    s.rebuild();
    let closing = 40.0f64.hypot(10.0);
    near(area(&s, extrude), (90.0 + closing) * 20.0);
    assert!(sheet(&s, extrude).free_edges().len() == 8);
    // A curve branching off a corner: refused with the curves named.
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(line(v(0.0, 30.0), v(-10.0, 40.0)));
    s.rebuild();
    assert_eq!(s.cx.build.error(extrude), Some("err_gsd_branch"));
    // Back to the closed profile.
    let last = s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id;
    s.cx.doc.sketch_mut(sketch).unwrap().remove(last);
    s.rebuild();
    assert_eq!(s.cx.build.error(extrude), None);
    // A sketch of points only has nothing to sweep.
    let points = sketch_of(
        &mut s,
        "xy plane",
        &[SketchEntity::Point { p: v(1.0, 1.0) }],
        None,
    );
    s.click(points, false);
    assert!(s.run("gsd_extrude"));
    assert_eq!(
        s.field_text("f_gsd_state"),
        "The sketch has no curve to make a surface of"
    );
    s.cancel();
    // Deleting the sketch but not its children: the surface fails with a
    // broken reference.
    s.cx.doc.checkpoint();
    s.cx.doc.delete_with(sketch, false);
    s.rebuild();
    assert_eq!(s.cx.build.error(extrude), Some("err_ref_missing"));
    assert!(s.cx.build.shape(extrude).is_none());
}

#[test]
fn extrude_round_trips_through_undo_redo_save_open_and_redefinition() {
    let mut s = Session::new();
    let sketch = bracket_profile(&mut s);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(12.0));
    s.set_field("f_gsd_limit2", FieldValue::Length(3.0));
    s.ok();
    let extrude = id_of(&s, "Extrude.1");
    near(area(&s, extrude), 90.0 * 15.0);
    assert!(s.cx.doc.undo());
    s.rebuild();
    assert!(s.cx.build.shape(extrude).is_none());
    assert!(s.cx.doc.redo());
    s.rebuild();
    near(area(&s, extrude), 90.0 * 15.0);
    // Save and open: the same document and the same sheet.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    near(area(&t, extrude), 90.0 * 15.0);
    assert_eq!(
        t.cx.build.shape(extrude).unwrap().faces,
        s.cx.build.shape(extrude).unwrap().faces
    );
    // Redefinition shows the stored values and changes them.
    t.activate(extrude);
    assert_eq!(t.active_id(), Some("gsd_extrude"));
    assert_eq!(field(&t, "f_gsd_limit1"), FieldValue::Length(12.0));
    assert_eq!(field(&t, "f_gsd_limit2"), FieldValue::Length(3.0));
    assert_eq!(filled(&t, "f_profile"), Some(Pick::Feature(sketch)));
    t.set_field("f_gsd_limit1", FieldValue::Length(27.0));
    t.ok();
    assert_eq!(t.error, None);
    near(area(&t, extrude), 90.0 * 30.0);
    // The limits are parameters.
    let FeatureKind::SurfaceExtrude(x) = &t.cx.doc.feature(extrude).unwrap().kind else {
        panic!("not an extrude");
    };
    assert_eq!((x.first, x.second), (27.0, 3.0));
}

/// The half profile of a bottle about the sketch's own axis (the y axis):
/// a bottom from the axis, the wall, a shoulder arc, a cone and the neck.
fn bottle(s: &mut Session) -> FeatureId {
    let curves = [
        line(v(0.0, 0.0), v(30.0, 0.0)),
        line(v(30.0, 0.0), v(30.0, 80.0)),
        // The shoulder: a quarter circle around (20, 80) from (30, 80)
        // to (20, 90).
        SketchEntity::Arc {
            center: v(20.0, 80.0),
            start: v(30.0, 80.0),
            end: v(20.0, 90.0),
        },
        line(v(20.0, 90.0), v(10.0, 100.0)),
        line(v(10.0, 100.0), v(10.0, 120.0)),
    ];
    sketch_of(s, "xy plane", &curves, Some((v(0.0, -10.0), v(0.0, 130.0))))
}

/// The area of the bottle's surface turned by `angle`.
fn bottle_area(angle: f64) -> f64 {
    let bottom = PI * 900.0;
    let wall = TAU * 30.0 * 80.0;
    // A torus band: the arc's points at r = 20 + 10 cos t, t in [0, π/2].
    let shoulder = TAU * 10.0 * (20.0 * FRAC_PI_2 + 10.0);
    let cone = PI * (20.0 + 10.0) * 200f64.sqrt();
    let neck = TAU * 10.0 * 20.0;
    (bottom + wall + shoulder + cone + neck) * angle / TAU
}

#[test]
fn a_bottle_half_profile_revolves_about_the_sketch_axis() {
    let mut s = Session::new();
    let sketch = bottle(&mut s);
    assert!(s.run("gsd_revolve"));
    assert_eq!(s.error, None);
    s.click(sketch, false);
    // The sketch's own axis fills the Axis box.
    assert_eq!(
        filled(&s, "f_revolve_axis"),
        Some(Pick::Element(sketch, ElementId(6)))
    );
    s.ok();
    assert_eq!(s.error, None);
    let rev = id_of(&s, "Revolute.1");
    near(area(&s, rev), bottle_area(TAU));
    // Closed around with a pole at the bottom: only the neck's rim is free.
    assert_eq!(sheet(&s, rev).free_edges().len(), 1);
    // Angle 1 and Angle 2: 90 and 30 degrees.
    s.activate(rev);
    s.set_field("f_first_angle", FieldValue::Angle(FRAC_PI_2));
    s.set_field("f_second_angle", FieldValue::Angle(PI / 6.0));
    s.ok();
    near(area(&s, rev), bottle_area(FRAC_PI_2 + PI / 6.0));
    // Save, open, undo.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    near(area(&t, rev), bottle_area(FRAC_PI_2 + PI / 6.0));
    assert!(s.cx.doc.undo());
    s.rebuild();
    near(area(&s, rev), bottle_area(TAU));
}

#[test]
fn revolve_waits_for_an_axis_and_refuses_a_profile_crossing_it() {
    let mut s = Session::new();
    // No sketch axis: two lines, the second one picked as the axis.
    let sketch = sketch_of(
        &mut s,
        "xy plane",
        &[
            line(v(10.0, 0.0), v(10.0, 20.0)),
            line(v(0.0, -5.0), v(0.0, 30.0)),
        ],
        None,
    );
    s.click(sketch, false);
    assert!(s.run("gsd_revolve"));
    assert_eq!(filled(&s, "f_revolve_axis"), None);
    assert!(s
        .prompt()
        .starts_with("Select the axis: a line of the profile's sketch"));
    s.ok();
    assert_eq!(s.error, Some("err_no_axis"));
    s.error = None;
    s.click_sketch_element(sketch, ElementId(2), false);
    s.ok();
    assert_eq!(s.error, None);
    let rev = id_of(&s, "Revolute.1");
    // The axis line is not part of the profile: a cylinder only.
    near(area(&s, rev), TAU * 10.0 * 20.0);
    // A profile crossing the axis.
    let crossing = sketch_of(
        &mut s,
        "xy plane",
        &[line(v(-5.0, 0.0), v(5.0, 10.0))],
        Some((v(0.0, -10.0), v(0.0, 20.0))),
    );
    s.click(crossing, false);
    assert!(s.run("gsd_revolve"));
    assert!(s
        .field_text("f_gsd_state")
        .starts_with("The profile crosses the axis"));
    s.ok();
    assert_eq!(s.error, Some("err_revolve_crosses_axis"));
    s.cancel();
    // Touching the axis between two curves.
    let vee = sketch_of(
        &mut s,
        "xy plane",
        &[
            line(v(10.0, 0.0), v(0.0, 5.0)),
            line(v(0.0, 5.0), v(10.0, 10.0)),
        ],
        Some((v(0.0, -10.0), v(0.0, 20.0))),
    );
    s.click(vee, false);
    assert!(s.run("gsd_revolve"));
    s.ok();
    assert_eq!(s.error, Some("err_gsd_revolve_touches_axis"));
    s.cancel();
}

#[test]
fn surface_features_join_the_set_in_work() {
    let mut s = Session::new();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    let set = id_of(&s, "Geometrical Set.1");
    let sketch = bottle(&mut s);
    assert_eq!(s.cx.doc.container_of(sketch), Some(set));
    s.click(sketch, false);
    assert!(s.run("gsd_revolve"));
    s.ok();
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.ok();
    for name in ["Revolute.1", "Extrude.1"] {
        assert_eq!(s.cx.doc.container_of(id_of(&s, name)), Some(set));
    }
    assert!(s.cx.doc.sets().len() == 1);
}

#[test]
fn the_surface_tab_of_the_ribbon_holds_extrude_and_revolve() {
    let mut s = Session::new();
    let names = |s: &Session| s.ribbon_layout().iter().map(|g| g.name).collect::<Vec<_>>();
    assert_eq!(
        s.ribbon_tabs(),
        [
            "tab_solid",
            "tab_composites",
            "tab_surface",
            "tab_sheet_metal",
            "tab_pipes",
            "tab_machines",
            "tab_freeform",
            "tab_gen_texture",
            "tab_artisan",
            "tab_manufacturing",
            "tab_machining"
        ]
    );
    assert_eq!(s.ribbon_tab(), Some("tab_solid"));
    assert!(names(&s).contains(&"tb_sketch_based"));
    assert!(!names(&s).contains(&"tb_surfaces"));
    assert!(s.set_ribbon_tab("tab_surface"));
    // SKETCH and REFERENCE are shared with the SOLID tab.
    let surface_tab = [
        "tb_sketcher",
        "tb_reference",
        "tb_wireframe",
        "tb_surfaces",
        "tb_gsd_operations",
        "tb_gsd_analysis",
    ];
    assert_eq!(names(&s), surface_tab);
    let surfaces = crate::ribbon::ribbon_group("tb_surfaces").unwrap();
    assert_eq!(
        surfaces.commands,
        [
            "gsd_extrude",
            "gsd_revolve",
            "gsd_sphere",
            "gsd_cylinder",
            "gsd_sweep",
            "gsd_fill",
            "gsd_form_finding",
            "gsd_multi_sections",
            "gsd_network",
            "gsd_cage",
            "gsd_offset",
            "gsd_variable_offset",
            "gsd_rough_offset",
            "gsd_blend"
        ]
    );
    // The Sketcher has one tab: no tabs, all its groups.
    assert!(!s.set_ribbon_tab("tab_tools"));
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.ribbon_tabs().is_empty());
    assert_eq!(s.ribbon_tab(), None);
    assert!(names(&s).contains(&"tb_profile"));
    // Back in Part Design the SURFACE tab is still the one shown.
    assert!(s.run("exit_sketch"));
    assert_eq!(names(&s), surface_tab);
    // A command of the other tab runs from the menus or by name all the same.
    assert!(s.set_ribbon_tab("tab_solid"));
    assert!(s.run("gsd_revolve"));
    assert_eq!(s.active_id(), Some("gsd_revolve"));
}

/// A part that holds both surface features.
fn whole_part() -> Session {
    let mut s = Session::new();
    let sketch = bottle(&mut s);
    s.click(sketch, false);
    assert!(s.run("gsd_revolve"));
    s.set_field("f_first_angle", FieldValue::Angle(PI));
    s.ok();
    let wall = sketch_of(
        &mut s,
        "yz plane",
        &[
            line(v(0.0, 0.0), v(30.0, 0.0)),
            SketchEntity::Arc {
                center: v(30.0, 10.0),
                start: v(30.0, 0.0),
                end: v(40.0, 10.0),
            },
        ],
        None,
    );
    s.click(wall, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(15.0));
    s.set_field("f_gsd_limit2", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    s
}

#[test]
fn a_saved_part_keeps_its_surfaces() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    near(area(&s, id_of(&s, "Revolute.1")), bottle_area(PI));
    let wall = 30.0 + 10.0 * FRAC_PI_2;
    near(area(&s, id_of(&s, "Extrude.1")), wall * 20.0);
}
