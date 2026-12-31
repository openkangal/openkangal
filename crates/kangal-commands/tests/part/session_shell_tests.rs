// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shell, the Part Design dress-up (docs/design/shell.md), driven through
//! the session like a user.

use crate::command::{FieldValue, Pick, SelFilter};
use crate::doc::{FeatureId, FeatureKind, OtherThickness, Shell};
use crate::naming::{FaceName, Role, SubName};
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;
use crate::shell::inner_name;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// A sketch on the xy plane with `curves` (element ids 1, 2, ...), padded
/// by `height`. Returns the pad.
fn pad(s: &mut Session, curves: &[SketchEntity], height: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(height));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// A 40 x 20 x 10 block: sides 1..4 at y = 0, x = 40, y = 20, x = 0; the
/// top is EndCap 1, the bottom StartCap 1.
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 20.0), v(0.0, 20.0)];
    let curves: Vec<SketchEntity> = (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect();
    let pad = pad(&mut s, &curves, 10.0);
    (s, pad)
}

fn face(feature: FeatureId, role: Role, element: u32) -> FaceName {
    FaceName {
        feature,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    }
}

fn top(pad: FeatureId) -> FaceName {
    face(pad, Role::EndCap, 1)
}

fn bottom(pad: FeatureId) -> FaceName {
    face(pad, Role::StartCap, 1)
}

/// Clicks the face called `name` in the view.
fn click(s: &mut Session, name: FaceName) {
    let shape = &s.cx.build.shapes[0];
    let name = SubName::Face(name);
    let sub = shape.resolve(&name).expect("the name resolves");
    let feature = shape.owner(&name);
    s.click_sub(feature, sub, false);
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes[0].mesh.volume()
}

fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

/// How many faces the box `key` holds, and whether it is active.
fn slot(s: &Session, key: &str) -> (usize, bool) {
    match row(s, key) {
        FieldValue::Slot { filled, active } => (
            match filled {
                None => 0,
                Some(Pick::Several(n)) => n,
                Some(_) => 1,
            },
            active,
        ),
        v => panic!("not a box: {v:?}"),
    }
}

fn shell_data(s: &Session, id: FeatureId) -> Shell {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Shell(sh) => sh.clone(),
        k => panic!("not a shell: {k:?}"),
    }
}

fn assert_valid(s: &Session) {
    for shape in &s.cx.build.shapes {
        assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    }
}

fn close(got: f64, expected: f64) {
    assert!((got - expected).abs() < 1e-6, "{got} vs {expected}");
}

#[test]
fn an_empty_dialog_makes_a_closed_hollow_block() {
    let (mut s, _pad) = block();
    s.click_empty();
    assert!(s.run("shell"));
    // The dialog opens at once with its two boxes empty: not an error.
    assert_eq!(s.active_id(), Some("shell"));
    assert_eq!(s.request().pick, Some(SelFilter::Face));
    assert_eq!(s.error, None);
    assert_eq!(
        s.prompt(),
        "Select the faces to remove (none: a closed hollow body); then OK"
    );
    assert_eq!(row(&s, "f_shell_inside"), FieldValue::Length(1.0));
    assert_eq!(row(&s, "f_shell_outside"), FieldValue::Length(0.0));
    assert_eq!(slot(&s, "f_shell_removed"), (0, true));
    assert_eq!(slot(&s, "f_shell_others"), (0, false));
    // Nothing removed is a closed hollow body: already previewed.
    assert!(s.preview.is_some());
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "Shell.1");
    assert_eq!(s.cx.build.error(id), None);
    close(volume(&s), 8000.0 - 38.0 * 18.0 * 8.0);
    assert_eq!(s.cx.build.shapes[0].solid.shells.len(), 2);
    assert_valid(&s);
}

#[test]
fn a_removed_face_opens_the_block_and_names_the_walls() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    assert_eq!(slot(&s, "f_shell_removed"), (1, true));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    close(volume(&s), 8000.0 - 38.0 * 18.0 * 9.0);
    assert_eq!(shell_data(&s, id).removed, vec![top(pad)]);
    // The outer faces keep the pad's names, the inner walls are the shell's
    // copies of them; the top is gone.
    let faces = &s.cx.build.shapes[0].faces;
    assert_eq!(faces.len(), 11);
    for f in [
        bottom(pad),
        face(pad, Role::Side, 1),
        face(pad, Role::Side, 4),
    ] {
        assert!(faces.contains(&f), "{f:?}");
        assert!(faces.contains(&inner_name(f, id)), "inner {f:?}");
    }
    assert!(!faces.contains(&inner_name(top(pad), id)));
    // Redefining, the box holds the face; a second click takes it out.
    s.activate(id);
    assert_eq!(s.editing(), Some(id));
    assert_eq!(slot(&s, "f_shell_removed"), (1, true));
    click(&mut s, top(pad));
    assert_eq!(slot(&s, "f_shell_removed"), (0, true));
    s.cancel();
    assert_eq!(shell_data(&s, id).removed, vec![top(pad)]);
    assert_valid(&s);
}

#[test]
fn selection_first_fills_the_faces_to_remove() {
    let (mut s, pad) = block();
    click(&mut s, top(pad));
    assert!(s.run("shell"));
    assert_eq!(slot(&s, "f_shell_removed"), (1, true));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 8000.0 - 38.0 * 18.0 * 9.0);
}

#[test]
fn other_thickness_faces_each_have_their_own_thickness() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    // The second box: its faces get the Other thickness row's value.
    s.set_field(
        "f_shell_others",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(slot(&s, "f_shell_others"), (0, true));
    assert_eq!(slot(&s, "f_shell_removed"), (1, false));
    assert_eq!(
        s.prompt(),
        "Select the faces with their own thickness, and set it in Other thickness; then OK"
    );
    s.set_field("f_shell_other_thickness", FieldValue::Length(3.0));
    click(&mut s, face(pad, Role::Side, 2));
    // The row edits the last face picked.
    click(&mut s, face(pad, Role::Side, 4));
    s.set_field("f_shell_other_thickness", FieldValue::Length(2.0));
    assert_eq!(slot(&s, "f_shell_others"), (2, true));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(
        shell_data(&s, id).others,
        vec![
            OtherThickness {
                face: face(pad, Role::Side, 2),
                thickness: 3.0,
                outside: None
            },
            OtherThickness {
                face: face(pad, Role::Side, 4),
                thickness: 2.0,
                outside: None
            },
        ]
    );
    // x from 2 to 37, y from 1 to 19, z from 1 to 10.
    close(volume(&s), 8000.0 - 35.0 * 18.0 * 9.0);
    // Each is a parameter of its own.
    let p1 = ParamRef::feature(id, "OtherThickness.1".to_owned());
    let p2 = ParamRef::feature(id, "OtherThickness.2".to_owned());
    assert_eq!(s.cx.doc.param_value(&p1).unwrap().0, 3.0);
    assert_eq!(s.cx.doc.param_value(&p2).unwrap().0, 2.0);
    s.set_parameter_value(&p1, 4.0).unwrap();
    close(volume(&s), 8000.0 - 34.0 * 18.0 * 9.0);
    // A face picked into the other box leaves the removed one.
    s.activate(id);
    s.set_field(
        "f_shell_others",
        FieldValue::Slot {
            filled: Some(Pick::Several(2)),
            active: true,
        },
    );
    click(&mut s, top(pad));
    assert_eq!(slot(&s, "f_shell_removed"), (0, false));
    assert_eq!(slot(&s, "f_shell_others"), (3, true));
    s.cancel();
    assert_valid(&s);
}

#[test]
fn the_thickness_follows_a_formula() {
    let (mut s, pad) = block();
    s.add_parameter(ParamKind::Length, Some("T"), Some("2"))
        .unwrap();
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    s.set_field_formula("f_shell_inside", "=T").unwrap();
    assert_eq!(row(&s, "f_shell_inside"), FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let inside = ParamRef::feature(id, "InsideThickness".to_owned());
    assert_eq!(s.cx.doc.formula_of(&inside).as_deref(), Some("T"));
    close(volume(&s), 8000.0 - 36.0 * 16.0 * 8.0);
    let t = s.resolve_param("T").unwrap();
    s.set_parameter(&t, "1.5").unwrap();
    close(volume(&s), 8000.0 - 37.0 * 17.0 * 8.5);
    // The outside thickness is a parameter too.
    let outside = ParamRef::feature(id, "OutsideThickness".to_owned());
    s.set_parameter_value(&outside, 1.0).unwrap();
    // Out by 1 everywhere but the open top: 42 x 22 x 11.
    close(volume(&s), 42.0 * 22.0 * 11.0 - 37.0 * 17.0 * 8.5);
    assert_valid(&s);
}

#[test]
fn undo_redo_save_open_and_redefine() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    s.ok();
    let id = last(&s);
    let shelled = volume(&s);
    // One undo step.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    close(volume(&s), 8000.0);
    assert!(s.run("redo"));
    close(volume(&s), shelled);

    // Save and open: the same shell, the same face names.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(shell_data(&t, id), shell_data(&s, id));
    close(volume(&t), shelled);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);

    // Redefinition: the inner floor stands for the bottom it was made
    // from; removing it too leaves a tube.
    s.activate(id);
    assert_eq!(s.active_id(), Some("shell"));
    click(&mut s, inner_name(bottom(pad), id));
    assert_eq!(slot(&s, "f_shell_removed"), (2, true));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.error(id), None);
    assert_eq!(shell_data(&s, id).removed, vec![top(pad), bottom(pad)]);
    close(volume(&s), 8000.0 - 38.0 * 18.0 * 10.0);
    assert_eq!(s.cx.doc.state.features.len(), 7, "redefined, not added");
    // Cancel leaves it as it was.
    s.activate(id);
    s.set_field("f_shell_inside", FieldValue::Length(3.0));
    s.cancel();
    assert_eq!(shell_data(&s, id).inside, 1.0);
    assert_valid(&s);
}

#[test]
fn an_upstream_edit_keeps_the_shell_and_its_names() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    s.ok();
    let id = last(&s);
    let floor = SubName::Face(inner_name(bottom(pad), id));
    assert!(s.cx.build.shapes[0].resolve(&floor).is_ok());
    // The pad gets taller: the shell follows and keeps its names.
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(15.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    close(volume(&s), 12000.0 - 38.0 * 18.0 * 14.0);
    assert!(s.cx.build.shapes[0].resolve(&floor).is_ok());
    assert_valid(&s);
}

#[test]
fn a_cylinder_cup() {
    let mut s = Session::new();
    let circle = SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 10.0,
    };
    let pad = pad(&mut s, &[circle], 10.0);
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    s.set_field("f_shell_inside", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    // Exact: 1000π − 64π·8; the mesh is a little smaller.
    let exact = PI * (1000.0 - 64.0 * 8.0);
    let got = volume(&s);
    assert!((got - exact).abs() < 1e-2 * exact, "{got} vs {exact}");
    assert_valid(&s);
}

#[test]
fn a_shell_that_cannot_be_made_is_refused_in_words() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    let features = s.cx.doc.state.features.len();
    // Walls as thick as the block is wide: the dialog already says so.
    s.set_field("f_shell_inside", FieldValue::Length(10.0));
    assert!(s.preview.is_none());
    let note = s.field_text("f_shell_state");
    assert!(note.contains("do not fit"), "{note}");
    s.ok();
    assert_eq!(s.error, Some("err_shell_fit"));
    assert_eq!(s.active_id(), Some("shell"));
    assert_eq!(s.cx.doc.state.features.len(), features);
    // No wall at all.
    s.set_field("f_shell_inside", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_shell_value"));
    // A negative thickness.
    s.set_field("f_shell_inside", FieldValue::Length(-1.0));
    s.ok();
    assert_eq!(s.error, Some("err_shell_value"));
    // Every face removed.
    s.set_field("f_shell_inside", FieldValue::Length(1.0));
    for f in [
        bottom(pad),
        face(pad, Role::Side, 1),
        face(pad, Role::Side, 2),
        face(pad, Role::Side, 3),
        face(pad, Role::Side, 4),
    ] {
        click(&mut s, f);
    }
    assert_eq!(slot(&s, "f_shell_removed"), (6, true));
    s.ok();
    assert_eq!(s.error, Some("err_shell_all_removed"));
    s.cancel();

    // A shell that fits, then a lower pad: failed in the tree, in words.
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    s.set_field("f_shell_inside", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.cx.build.error(id), Some("err_shell_fit"));
    let text = s.cx.build.error_text(s.lang, id).unwrap();
    assert!(text.contains("Pad.1"), "{text}");
    close(volume(&s), 3200.0);
    assert_valid(&s);
}

#[test]
fn a_thickness_beyond_a_round_is_refused_with_its_radius() {
    let mut s = Session::new();
    let circle = SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 3.0,
    };
    let pad = pad(&mut s, &[circle], 10.0);
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    s.set_field("f_shell_inside", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, Some("err_shell_curvature"));
    let note = s.field_text("f_shell_state");
    assert!(note.contains("radius 3"), "{note}");
    s.cancel();
}

#[test]
fn a_top_with_a_rounded_rim_is_opened_along_the_tangent_edge() {
    // The front top edge rounded (radius 3), then the top removed: the
    // round keeps its wall; the opening follows the tangent edge.
    let (mut s, pad) = block();
    let edge = {
        let mut faces = vec![top(pad), face(pad, Role::Side, 1)];
        faces.sort();
        SubName::Edge(faces.into())
    };
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(&edge).unwrap();
    let owner = shape.owner(&edge);
    s.click_sub(owner, sub, false);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    s.ok();
    assert_eq!(s.error, None);
    let fillet = last(&s);
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    // The round has its outer side and its inner wall.
    let round = face(fillet, Role::Fillet, 1);
    let faces = &s.cx.build.shapes[0].faces;
    assert!(faces.contains(&round));
    assert!(faces.contains(&inner_name(round, id)));
    // Exact: the rounded block, less the closed cavity (its edge rounded
    // with 2), less the opening above it (y from 3 to 19, z from 9 to 10).
    let q = 1.0 - PI / 4.0;
    let outer = 8000.0 - q * 9.0 * 40.0;
    let closed = 38.0 * 18.0 * 8.0 - q * 4.0 * 38.0;
    let opening = 38.0 * 16.0 * 1.0;
    let solid = &s.cx.build.shapes[0].solid;
    let exact = crate::measure::solid_properties(solid).unwrap().volume;
    assert!(
        (exact - (outer - closed - opening)).abs() < 1e-6,
        "{exact} vs {}",
        outer - closed - opening
    );
    assert_valid(&s);
    // Saved and opened, the same.
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(t.cx.build.errors, vec![]);
}

/// The block with its front top edge rounded by `radius`: the session,
/// the pad and the fillet.
fn block_with_a_rounded_edge(radius: f64) -> (Session, FeatureId, FeatureId) {
    let (mut s, pad) = block();
    let edge = {
        let mut faces = vec![top(pad), face(pad, Role::Side, 1)];
        faces.sort();
        SubName::Edge(faces.into())
    };
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(&edge).unwrap();
    let owner = shape.owner(&edge);
    s.click_sub(owner, sub, false);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(radius));
    s.ok();
    assert_eq!(s.error, None);
    let fillet = last(&s);
    s.click_empty();
    (s, pad, fillet)
}

/// A block with a round of 1 under a shell of 1.5, the round in Faces to
/// ignore, made from the dialog. Returns the session, the shell and the
/// round.
fn shell_ignoring_a_round() -> (Session, FeatureId, FaceName) {
    let (mut s, pad, fillet) = block_with_a_rounded_edge(1.0);
    assert!(s.run("shell"));
    s.set_field("f_shell_inside", FieldValue::Length(1.5));
    click(&mut s, top(pad));
    s.set_field(
        "f_shell_ignored",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(
        s.prompt(),
        "Select the faces to leave out of the walls (rounds thinner than the wall); then OK"
    );
    let round = face(fillet, Role::Fillet, 1);
    click(&mut s, round);
    assert_eq!(slot(&s, "f_shell_ignored"), (1, true));
    assert_eq!(slot(&s, "f_shell_removed"), (1, false));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    s.click_empty();
    (s, id, round)
}

#[test]
fn rounds_thinner_than_the_wall_are_ignored_from_the_dialog() {
    // A round of 1 under a wall of 1.5 cannot be offset; in the Faces to
    // ignore box, the walls are made as if it were not there.
    let (s, id, round) = shell_ignoring_a_round();
    assert_eq!(s.cx.build.error(id), None);
    assert_eq!(shell_data(&s, id).ignored, vec![round]);
    // The outside keeps the round; the cavity is a sharp box.
    let faces = &s.cx.build.shapes[0].faces;
    assert!(faces.contains(&round));
    assert!(!faces.contains(&inner_name(round, id)));
    let outer = 8000.0 - (1.0 - PI / 4.0) * 40.0;
    // The exact volume: the mesh cuts the round into chords.
    let exact = crate::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .expect("measurable")
        .volume;
    close(exact, outer - 37.0 * 17.0 * 8.5);
    assert_valid(&s);
    // Saved and opened, the same.
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(shell_data(&t, id).ignored, vec![round]);
}

#[test]
fn the_failing_faces_are_shown_and_ignored_with_one_button() {
    // The round of 1 cannot carry a wall of 1.5: the note names it, the view
    // shows it, and the button puts it into Faces to ignore.
    let (mut s, pad, fillet) = block_with_a_rounded_edge(1.0);
    assert!(s.run("shell"));
    s.set_field("f_shell_inside", FieldValue::Length(1.5));
    let has_button = |s: &Session| {
        s.dialog()
            .is_some_and(|rows| rows.iter().any(|f| f.key == "f_shell_ignore_failing"))
    };
    click(&mut s, top(pad));
    assert!(s.preview.is_none());
    let round = face(fillet, Role::Fillet, 1);
    let shape = &s.cx.build.shapes[0];
    let lit: Vec<FaceName> =
        s.cx.highlighted_faces(shape)
            .into_iter()
            .map(|f| shape.faces[f])
            .collect();
    assert!(lit.contains(&round), "{lit:?}");
    assert!(has_button(&s));
    s.press("f_shell_ignore_failing");
    assert_eq!(s.error, None);
    assert_eq!(slot(&s, "f_shell_ignored"), (1, false));
    assert!(!has_button(&s));
    assert!(s.preview.is_some(), "{}", s.field_text("f_shell_state"));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(shell_data(&s, last(&s)).ignored, vec![round]);
    assert_valid(&s);
}

#[test]
fn a_saved_part_keeps_the_faces_to_ignore() {
    let (t, id, round) = shell_ignoring_a_round();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert_eq!(shell_data(&s, id).ignored, vec![round]);
}

/// A rib of a circle (radius 2) along an open spline in the xy plane that
/// leaves the origin along x: a bent pipe whose sides are free-form faces.
/// Returns the session, the rib and the names of its side faces.
pub(crate) fn spline_pipe() -> (Session, FeatureId, Vec<FaceName>) {
    use super::rib_tests::{circle, sketch, sweep, XY, YZ};
    let mut s = Session::new();
    let center = sketch(
        &mut s,
        XY,
        &[SketchEntity::Spline {
            points: vec![v(0.0, 0.0), v(15.0, 2.0), v(28.0, 9.0), v(36.0, 22.0)],
            closed: false,
            start_tangent: Some(v(1.0, 0.0)),
            end_tangent: None,
            shape: Default::default(),
        }],
    );
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 2.0)]);
    let rib = sweep(&mut s, "rib", center, &[]);
    let solid = &s.cx.build.shapes[0].solid;
    assert!(solid
        .faces
        .iter()
        .all(|f| f.plane().is_some()
            || matches!(f.surface, kangal_kernel::surface::Surface::Bspline(_))));
    let sides: Vec<FaceName> = s.cx.build.shapes[0]
        .faces
        .iter()
        .copied()
        .filter(|f| f.feature == rib && f.role == Role::Side)
        .collect();
    assert_eq!(sides.len() + 2, solid.faces.len());
    (s, rib, sides)
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn a_rib_along_a_spline_shelled_open_at_both_ends_is_a_hollow_pipe() {
    let (mut s, rib, sides) = spline_pipe();
    let full = volume(&s);
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, face(rib, Role::StartCap, 1));
    click(&mut s, face(rib, Role::EndCap, 1));
    s.set_field("f_shell_inside", FieldValue::Length(0.5));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    // The free-form sides keep their names and have their inner walls;
    // each removed cap leaves its rim, a ring.
    let faces = &s.cx.build.shapes[0].faces;
    assert_eq!(faces.len(), 2 * sides.len() + 2);
    for &side in &sides {
        assert!(faces.contains(&side));
        assert!(faces.contains(&inner_name(side, id)));
    }
    // Pappus: the ring of radii 2 and 1.5 against the disc of radius 2,
    // along the same center curve (mesh volumes).
    let ratio = volume(&s) / full;
    assert!((ratio - 1.75 / 4.0).abs() < 1e-3, "{ratio}");
    assert_valid(&s);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid_deep(solid), Ok(()));
}

/// The block open at the top, 1 inside, the side at x = 0 an other-thickness
/// face with 1 inside and 2 outside: 42 x 20 x 10 less the 38 x 18 x 9 cavity.
fn shell_with_an_outside_face() -> (Session, FeatureId) {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("shell"));
    click(&mut s, top(pad));
    s.set_field(
        "f_shell_others",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.set_field("f_shell_other_thickness", FieldValue::Length(1.0));
    click(&mut s, face(pad, Role::Side, 4));
    s.set_field("f_shell_other_outside", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.doc.state.name = "shell with an outside face".into();
    let id = last(&s);
    (s, id)
}

#[test]
fn an_other_thickness_face_has_an_outside_thickness_of_its_own() {
    let (s, id) = shell_with_an_outside_face();
    assert_eq!(shell_data(&s, id).others[0].outside, Some(2.0));
    close(volume(&s), 42.0 * 20.0 * 10.0 - 38.0 * 18.0 * 9.0);
    assert_valid(&s);
}

#[test]
fn a_saved_part_keeps_the_outside_thickness() {
    let (t, id) = shell_with_an_outside_face();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert_eq!(shell_data(&s, id).others[0].outside, Some(2.0));
}
