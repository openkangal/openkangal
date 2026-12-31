// SPDX-License-Identifier: AGPL-3.0-or-later
//! The further restraints and loads, the mesh settings with Mesh Quality,
//! refinement, combined cases and what Results reads
//! (docs/design/analysis-options.md), as a user works on the bracket of
//! session_static_case_tests.rs.

use super::static_case_tests::{
    accepted, bracket_and_analysis, click_faces, hole_walls, plate_top, set_up, solve, tree_row,
};
use crate::analysis::{Divisions, Load, Restraint, StaticValues, SupportAxes};
use crate::analysis_state::{Missing, Status};
use crate::bars::choose_row;
use crate::command::FieldValue;
use crate::common::products::id_of;
use crate::common::studies::begin_study;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::workspace::Workspace;
use crate::RowMark;
use kangal_kernel::surface::Surface;

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

fn value(ws: &Workspace, key: &str) -> FieldValue {
    let fields = ws.dialog().expect("a dialog");
    let found = fields.iter().find(|f| f.key == key);
    found.unwrap_or_else(|| panic!("no row {key}")).value
}

fn has(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

/// Another option of the row.
fn choose(ws: &mut Workspace, key: &'static str, option: &str) {
    let FieldValue::Choice { options, .. } = value(ws, key) else {
        panic!("{key} is no choice");
    };
    let selected = options.iter().position(|o| *o == option);
    let selected = selected.unwrap_or_else(|| panic!("no {option} in {options:?}"));
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// What a click on the row of the tree selects.
fn item(ws: &Workspace, text: &str) -> FeatureId {
    tree_row(ws, text).item.expect("a row of an item")
}

fn sums(v: &StaticValues) {
    let applied = v.applied.expect("the loads' resultant");
    let size = applied.iter().map(|f| f.abs()).sum::<f64>().max(1.0);
    for k in 0..3 {
        assert!((applied[k] + v.reaction[k]).abs() < 1e-4 * size, "{v:?}");
        let parts: f64 = v.reactions.iter().map(|r| r.force[k]).sum();
        assert!((parts - v.reaction[k]).abs() < 1e-6 * size, "{v:?}");
    }
}

/// Every kind of load on one case, each with its row in the tree, opened
/// again with what was typed, computed in balance.
#[test]
fn every_kind_of_load_is_set_edited_and_computed() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.0);
    let top = plate_top(&ws);
    // The pressure as a total force: 0 MPa is 0 N, then 900 N.
    let pressure = item(&ws, "Pressure.1");
    ws.click(pressure, false);
    assert!(ws.run("ana_edit"));
    choose(&mut ws, "f_ana_pressure_as", "ana_as_force");
    number(&mut ws, "f_ana_normal_force", 900.0);
    ws.ok();
    accepted(&ws);
    let only = solve(&mut ws);
    assert!((only.applied.unwrap()[2] + 900.0).abs() < 0.5, "{only:?}");
    sums(&only);

    // A force on a lever, as seen from the plate.
    assert!(ws.run("ana_remote"));
    click_faces(&mut ws, &[top]);
    number(&mut ws, "f_ana_force_x", 100.0);
    number(&mut ws, "f_ana_moment_y", 4.0);
    assert!(!has(&ws, "f_ana_point_x"));
    ws.set_field("f_ana_own_point", FieldValue::Bool(true));
    ws.set_field("f_ana_point_z", FieldValue::Length(60.0));
    ws.ok();
    accepted(&ws);
    // The pin in one of the holes; the axis of the hole is X.
    assert!(ws.run("ana_bearing"));
    let holes = hole_walls(&ws);
    click_faces(&mut ws, &[top]);
    ws.ok();
    assert_eq!(
        ws.active_id(),
        Some("ana_bearing"),
        "a flat face has no axis"
    );
    click_faces(&mut ws, &[top, holes[0]]);
    number(&mut ws, "f_ana_force_z", -200.0);
    ws.ok();
    accepted(&ws);
    // The whole part: no face is asked for.
    assert!(ws.run("ana_acceleration"));
    assert!(!has(&ws, "f_ana_faces"));
    number(&mut ws, "f_ana_pull_x", 3.0);
    ws.press("f_ana_weight");
    assert_eq!(value(&ws, "f_ana_pull_x"), FieldValue::Number(0.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_rotation"));
    assert!(has(&ws, "f_ana_axis"), "no face: the axis is given");
    number(&mut ws, "f_ana_speed", 600.0);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_temperature"));
    number(&mut ws, "f_ana_warmer", 25.0);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_liquid"));
    click_faces(&mut ws, &[top]);
    ws.set_field("f_ana_level", FieldValue::Length(500.0));
    ws.ok();
    accepted(&ws);

    let a = ws.cx.doc.analysis().unwrap();
    let kinds: Vec<Load> = a.studies[0].loads.iter().map(|l| l.what).collect();
    assert_eq!(kinds.len(), 7);
    assert_eq!(kinds[3], Load::Acceleration([0.0, 0.0, -Load::GRAVITY]));
    let all = solve(&mut ws);
    sums(&all);
    // Its weight is in it: 7850 kg/m³ of about 49 cm³ is about 3.8 N.
    let hung = |z: f64| -(z + 900.0 + 200.0);
    let water = 1000.0 * 9.80665 * 0.492 * 0.046 * 0.05;
    let weight = hung(all.applied.unwrap()[2]) - water;
    assert!(2.0 < weight && weight < 6.0, "{weight}");

    // Opened again, a load shows what it holds.
    let lever = item(&ws, "Force and Moment.1");
    ws.click(lever, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.active_id(), Some("ana_remote"));
    assert_eq!(value(&ws, "f_ana_moment_y"), FieldValue::Number(4.0));
    assert_eq!(value(&ws, "f_ana_point_z"), FieldValue::Length(60.0));
    ws.cancel();
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}

/// A hinge: the holes held across and along their axes, free to turn about
/// them; two holes side by side then hold the part.
#[test]
fn faces_are_held_along_their_own_directions_or_on_springs() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    assert!(ws.run("ana_displacement"));
    let walls = hole_walls(&ws);
    click_faces(&mut ws, &walls[..1]);
    choose(&mut ws, "f_ana_axes", "ana_axes_face");
    let hold = ws.dialog().unwrap();
    let hold: Vec<&'static str> = (hold.iter())
        .filter(|f| f.key != "f_ana_from_point" && matches!(f.value, FieldValue::Bool(_)))
        .map(|f| f.key)
        .collect();
    assert_eq!(hold.len(), 3, "one switch for each direction");
    // Everything free: it says that it does nothing, OK still takes it.
    for key in &hold {
        ws.set_field(key, FieldValue::Bool(false));
    }
    assert!(has(&ws, "f_ana_note"));
    ws.set_field(hold[0], FieldValue::Bool(true));
    ws.set_field(hold[2], FieldValue::Bool(true));
    assert!(!has(&ws, "f_ana_note"));
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(
        a.studies[0].restraints[0].what,
        Restraint::Directions {
            axes: SupportAxes::Face,
            values: [Some(0.0), None, Some(0.0)],
        }
    );
    // Turning about the hole is left: refused in words, nothing computed.
    assert!(ws.run("ana_pressure"));
    let top = plate_top(&ws);
    click_faces(&mut ws, &[top]);
    number(&mut ws, "f_ana_pressure", 0.2);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(8.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    ws.cancel();
    let refused = |ws: &Workspace| matches!(ws.analysis_status(), Some(Status::Failed(_)));
    assert!(refused(&ws), "{:?}", ws.analysis_status());
    // The hole is square to the wall: the bed under the plate holds the turn
    // about it, one behind the wall would only slide along.
    assert!(ws.run("ana_elastic"));
    let under = super::static_case_tests::plane_at(&ws, glam::DVec3::ZERO, -glam::DVec3::Z);
    click_faces(&mut ws, &[under]);
    number(&mut ws, "f_ana_stiff_across", 100.0);
    ws.ok();
    accepted(&ws);
    let v = solve(&mut ws);
    sums(&v);
    assert_eq!(v.reactions.len(), 2);
    assert!(v.max_displacement > 0.0);
}

/// Mesh Quality makes the mesh, Compute takes the same one; the settings
/// under More and a number of elements on an edge change it.
#[test]
fn the_mesh_is_looked_at_before_it_is_computed_on() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    assert!(ws.run("ana_quality"));
    assert!(!has(&ws, "f_ana_worst"), "not made yet");
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.active_id(), Some("ana_quality"), "opens on the mesh");
    assert!(ws.preview.is_some());
    assert!(!ws.list_rows("f_ana_measures").is_empty());
    let worst = ws.list_rows("f_ana_worst").len();
    assert!(worst > 0);
    let marks = |ws: &Workspace| ws.preview.as_ref().map(|m| m.tris.len());
    let whole = marks(&ws);
    let selected = Some(0);
    ws.set_field(
        "f_ana_worst",
        FieldValue::List {
            rows: worst,
            selected,
        },
    );
    // Cut open there is less of it.
    choose(&mut ws, "f_ana_cut", "ana_cut_y");
    assert_ne!(marks(&ws), whole);
    let modified = ws.cx.doc.is_modified();
    ws.ok();
    accepted(&ws);
    assert_eq!(ws.cx.doc.is_modified(), modified, "looking changes nothing");
    let usual = solve(&mut ws);
    let elements = |ws: &Workspace| {
        let a = ws.cx.doc.analysis().unwrap();
        a.studies[0].solution.as_ref().unwrap().elements
    };
    let first = elements(&ws);

    // An edge gets a size by its number of elements; a face cannot.
    assert!(ws.run("ana_local_size"));
    let shape = &ws.cx.build.shapes[0];
    let far = shape.solid.edges.iter().position(|e| {
        let [a, b] = [e.start, e.end].map(|v| shape.solid.vertices[v]);
        a.x > 59.9 && b.x > 59.9 && a.z > 7.9 && b.z > 7.9
    });
    let body = shape.feature;
    assert!(!has(&ws, "f_ana_size_as"));
    ws.click_sub(
        body,
        SubRef::Edge(far.expect("the end's upper edge")),
        false,
    );
    choose(&mut ws, "f_ana_size_as", "ana_as_count");
    let count = FieldValue::Integer {
        value: 24,
        min: 1,
        max: 500,
    };
    ws.set_field("f_ana_count", count);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let size = &a.meshes[0].local_sizes[0];
    assert!(size.supports[0].edge.is_some());
    assert!(matches!(
        size.what.divisions,
        Some(Divisions { count: 24, .. })
    ));
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: true })
    );
    let finer = solve(&mut ws);
    assert!(elements(&ws) > first);
    let ratio = finer.max_displacement / usual.max_displacement;
    assert!((0.98..1.05).contains(&ratio), "{ratio}");
    // Opened again the edge is still there.
    let row = tree_row(&ws, "Local Size.1");
    assert_eq!(row.mark, RowMark::None);
    // More holds the finer settings; the usual ones are not written.
    assert!(ws.run("ana_mesh"));
    assert!(!ws.more_open());
    assert!(has(&ws, "f_ana_growth"));
    ws.ok();
    accepted(&ws);
    assert!(ws.cx.doc.analysis().unwrap().meshes[0].detail.is_usual());
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}

/// Two cases added up are what one case with both loads gives; when one of
/// them changes, the sum is out of date.
#[test]
fn a_combined_case_is_the_case_with_all_the_loads() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let first = ws.current_study().unwrap();
    // The second one: the same clamp, a force along the plate.
    assert!(begin_study(&mut ws, "ana_case_static"));
    ws.ok();
    accepted(&ws);
    let second = ws.current_study().unwrap();
    let walls = hole_walls(&ws);
    assert!(ws.run("ana_clamp"));
    click_faces(&mut ws, &walls);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    let top = plate_top(&ws);
    click_faces(&mut ws, &[top]);
    number(&mut ws, "f_ana_force_y", 400.0);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_case_combined"));
    assert_eq!(ws.field_text("f_ana_case_name"), "Load Combination.1");
    assert_eq!(ws.list_rows("f_ana_parts").len(), 2);
    // None is added up by itself: OK waits for one.
    assert_eq!(ws.ok_ready(), Some(Err("err_ana_no_parts")));
    number(&mut ws, "f_ana_factor", 2.0);
    choose_row(&mut ws, "f_ana_parts", 1);
    number(&mut ws, "f_ana_factor", 1.0);
    ws.ok();
    accepted(&ws);
    let sum = ws.current_study().unwrap();
    // It waits for its cases and for nothing else, no restraint of its own;
    // Compute makes them first.
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    let named = |m: &Missing, name: &str| matches!(m, Missing::Input(n) if n == name);
    assert_eq!(missing.len(), 2);
    assert!(named(&missing[0], "Static.1") && named(&missing[1], "Static.2"));
    let v = solve(&mut ws);
    assert_eq!(ws.current_study(), Some(sum));
    assert_eq!(v.energy, None);
    let parts = [first, second].map(|id| {
        let a = ws.cx.doc.analysis().unwrap();
        let s = a.study(id).unwrap().solution.as_ref().unwrap();
        s.as_static().unwrap().clone()
    });
    for k in 0..3 {
        let want = 2.0 * parts[0].reaction[k] + parts[1].reaction[k];
        assert!((v.reaction[k] - want).abs() < 1e-6 * 2300.0);
    }
    let most = 2.0 * parts[0].max_displacement + parts[1].max_displacement;
    assert!(v.max_displacement <= most * (1.0 + 1e-9));
    assert!(v.max_displacement > parts[0].max_displacement);
    // Its cases cannot be taken away from under it.
    let row = item(&ws, "Static.1");
    ws.click(row, false);
    ws.run("delete");
    assert!(ws.cx.doc.analysis().unwrap().study(first).is_some());
    if ws.active_id().is_some() {
        ws.cancel();
    }
    // The first one changes: so does the sum.
    let row = item(&ws, "Pressure.1");
    ws.click(row, false);
    assert!(ws.run("ana_edit"));
    number(&mut ws, "f_ana_pressure", 0.7);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let status = |id| crate::analysis_state::status(a, a.study(id).unwrap(), &ws.cx.analysis);
    assert!(!matches!(status(sum), Status::UpToDate));
    assert!(matches!(status(second), Status::UpToDate));
}

/// A refined case names its meshes; Results shows them, the safety, the
/// reactions, labels where it was clicked, a section and the movement.
#[test]
fn a_refined_case_is_read_in_results() {
    let (mut ws, _part, _ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    let row = item(&ws, "Static.1");
    ws.click(row, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.active_id(), Some("ana_case_static"));
    ws.set_field("f_ana_refine", FieldValue::Bool(true));
    number(&mut ws, "f_ana_refine_target", 15.0);
    number(&mut ws, "f_ana_refine_coarser", 1.0);
    let passes = FieldValue::Integer {
        value: 2,
        min: 2,
        max: 8,
    };
    ws.set_field("f_ana_refine_passes", passes);
    ws.ok();
    accepted(&ws);
    let v = solve(&mut ws);
    assert!((1..=2).contains(&v.passes.len()));
    assert!(v.error.unwrap() > 0.0);
    if let [a, b] = v.passes[..] {
        assert!(b.elements > a.elements && b.error < a.error);
    }

    assert!(ws.run("ana_results"));
    for key in ["f_ana_safety", "f_ana_error", "f_ana_applied"] {
        assert!(!ws.field_text(key).is_empty(), "{key}");
    }
    // What was wished and what the last mesh has left.
    let both = ws.field_text("f_ana_wished_error");
    let missed = v.passes.last().unwrap().error.unwrap() > 15.0;
    assert!(both.starts_with("15") && both.contains("wished"), "{both}");
    assert_eq!(both.contains("only"), missed, "{both}");
    // The clamp, all restraints together and all loads.
    assert_eq!(ws.list_rows("f_ana_reactions").len(), 3);
    assert_eq!(ws.list_rows("f_ana_passes").len(), v.passes.len());
    // A click on the part reads the value there, until it is forgotten.
    let (body, face) = plate_top(&ws);
    let at = glam::DVec3::new(45.0, 25.0, 8.0);
    ws.click_sub_at(body, SubRef::Face(face), at, false);
    assert_eq!(ws.list_rows("f_ana_probes").len(), 1);
    ws.press("f_ana_probes_clear");
    assert!(!has(&ws, "f_ana_probes"));
    ws.set_field("f_ana_extremes", FieldValue::Bool(true));
    let triangles = |ws: &Workspace| ws.preview.as_ref().unwrap().tris.len();
    let whole = triangles(&ws);
    choose(&mut ws, "f_ana_cut", "ana_cut_y");
    assert_ne!(triangles(&ws), whole);
    ws.press("f_ana_play");
    assert!(has(&ws, "f_ana_phase"));
    ws.press("f_ana_pause");
    ws.cancel();
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}

/// A counterdrilled hole has two cylinders and a cone on one axis: a pin
/// fits one of the cylinders, the others are refused in the dialog and not
/// after the mesh is made.
#[test]
fn a_bearing_load_takes_one_cylinder_of_a_stepped_hole() {
    let (mut ws, part, ana) = bracket_and_analysis(true);
    ws.activate_document(part);
    let hole = id_of(&ws, "Hole.2");
    ws.activate(hole);
    choose(&mut ws, "f_hole_type", "ht_counterdrilled");
    // The wall is 8 thick: room for both cylinders and the cone.
    ws.set_field("f_hole_head_diameter", FieldValue::Length(12.0));
    ws.set_field("f_hole_head_depth", FieldValue::Length(3.0));
    ws.ok();
    accepted(&ws);
    ws.activate_document(ana);
    ws.sync_products();
    let on_axis = |ws: &Workspace, wanted: &dyn Fn(&Surface) -> bool| {
        let shape = &ws.cx.build.shapes[0];
        let at = |f: glam::DVec3| (f.y - 37.5).abs() < 1e-6 && (f.z - 40.0).abs() < 1e-6;
        let found = shape.solid.faces.iter().position(|f| {
            wanted(&f.surface)
                && match &f.surface {
                    Surface::Cylinder(c) => at(c.frame.origin),
                    Surface::Cone(c) => at(c.frame.origin),
                    _ => false,
                }
        });
        (shape.feature, found.expect("a face of the hole"))
    };
    let radius = |f: &Surface| match f {
        Surface::Cylinder(c) => Some(c.radius),
        _ => None,
    };
    let bore = on_axis(&ws, &|f| radius(f).is_some_and(|r| (r - 4.5).abs() < 1e-6));
    let head = on_axis(&ws, &|f| radius(f).is_some_and(|r| r > 4.6));
    let cone = on_axis(&ws, &|f| matches!(f, Surface::Cone(_)));
    assert!(ws.run("ana_bearing"));
    number(&mut ws, "f_ana_force_z", -200.0);
    for wrong in [cone, head] {
        click_faces(&mut ws, &[bore, wrong]);
        assert!(has(&ws, "f_ana_problem"));
        ws.ok();
        assert_eq!(ws.active_id(), Some("ana_bearing"));
        click_faces(&mut ws, &[bore, wrong]);
    }
    click_faces(&mut ws, &[cone]);
    assert!(has(&ws, "f_ana_problem"), "a cone alone is no cylinder");
    click_faces(&mut ws, &[cone, bore]);
    assert!(!has(&ws, "f_ana_problem"));
    ws.ok();
    accepted(&ws);
}
