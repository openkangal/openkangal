// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edge Fillet, the Part Design dress-up, driven through the session like a
//! user.

use crate::command::{FieldValue, Pick, SelFilter, SelItem};
use crate::doc::{ChamferObject, EdgeFillet, FeatureId, FeatureKind};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;
use kangal_kernel::surface::Surface;
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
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
        sk.add((c).clone());
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(height));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// A 40 x 20 x 10 block: elements 1..4 are the sides y = 0, x = 40,
/// y = 20, x = 0; the top is EndCap 1.
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 20.0), v(0.0, 20.0)];
    let curves: Vec<SketchEntity> = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
    let pad = pad(&mut s, &curves, 10.0);
    (s, pad)
}

/// A cylinder of radius 10 and height 10 on the xy plane.
fn cylinder() -> (Session, FeatureId) {
    let mut s = Session::new();
    let circle = SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 10.0,
    };
    let pad = pad(&mut s, &[circle], 10.0);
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

/// The edge between two faces, as a name.
fn edge_name(a: FaceName, b: FaceName) -> SubName {
    let mut faces = vec![a, b];
    faces.sort();
    SubName::Edge(faces.into())
}

/// The top edge of the block at y = 0 (top / side 1).
fn top_front(pad: FeatureId) -> SubName {
    edge_name(face(pad, Role::EndCap, 1), face(pad, Role::Side, 1))
}

/// The top edge of the block at y = 20 (top / side 3).
fn top_back(pad: FeatureId) -> SubName {
    edge_name(face(pad, Role::EndCap, 1), face(pad, Role::Side, 3))
}

/// Clicks the face, edge or vertex called `name` in the view.
fn click(s: &mut Session, name: &SubName, additive: bool) {
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(name).expect("the name resolves");
    let feature = shape.feature;
    s.click_sub(feature, sub, additive);
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes[0].mesh.volume()
}

fn faces_of_role(s: &Session, feature: FeatureId, role: Role) -> Vec<FaceName> {
    let mut faces: Vec<FaceName> = s.cx.build.shapes[0]
        .faces
        .iter()
        .filter(|f| f.feature == feature && f.role == role)
        .copied()
        .collect();
    faces.sort();
    faces
}

/// The surface of the face called `name` in the body.
fn surface(s: &Session, name: FaceName) -> Surface {
    let shape = &s.cx.build.shapes[0];
    let SubRef::Face(f) = shape.resolve(&SubName::Face(name)).unwrap() else {
        unreachable!()
    };
    shape.solid.faces[f].surface.clone()
}

fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

fn objects_in_dialog(s: &Session) -> Option<usize> {
    match row(s, "f_fillet_objects") {
        FieldValue::Slot {
            filled: Some(Pick::Several(n)),
            ..
        } => Some(n),
        FieldValue::Slot {
            filled: Some(_), ..
        } => Some(1),
        _ => None,
    }
}

fn fillet_data(s: &Session, id: FeatureId) -> EdgeFillet {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::EdgeFillet(f) => f.clone(),
        k => panic!("not an edge fillet: {k:?}"),
    }
}

fn assert_valid(s: &Session) {
    for shape in &s.cx.build.shapes {
        assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    }
}

/// The section a fillet of radius `r` removes from a right-angled edge.
fn section(r: f64) -> f64 {
    r * r * (1.0 - PI / 4.0)
}

/// `got` within the tessellation's error of `expected`: the faceted fillet
/// face cuts a little deeper than the exact one (under 1% of the removed
/// volume at the default tessellation).
fn close(got: f64, expected: f64, removed: f64) {
    assert!(
        (got - expected).abs() < 1e-2 * removed + 1e-6,
        "{got} vs {expected} (removed {removed})"
    );
}

#[test]
fn command_first_opens_the_dialog_empty_and_fillets_a_block_edge() {
    let (mut s, pad) = block();
    s.click_empty();
    assert!(s.run("edge_fillet"));
    // The dialog is open at once, with an empty box: not an error.
    assert_eq!(s.active_id(), Some("edge_fillet"));
    assert_eq!(s.request().pick, Some(SelFilter::EdgeOrFace));
    assert_eq!(s.error, None);
    assert_eq!(s.prompt(), "Select the edges or faces to fillet");
    assert_eq!(
        row(&s, "f_fillet_objects"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    assert_eq!(row(&s, "f_fillet_radius"), FieldValue::Length(5.0));
    // Propagation: Tangency by default, Minimal offered as the chamfer's.
    assert_eq!(
        row(&s, "f_propagation"),
        FieldValue::Choice {
            options: crate::commands::chamfer::PROPAGATIONS,
            selected: 0
        }
    );
    assert!(s.preview.is_none());
    // OK without objects says what is missing and keeps the dialog.
    s.ok();
    assert_eq!(s.error, Some("err_fillet_no_objects"));
    assert_eq!(s.active_id(), Some("edge_fillet"));
    // The edge: the box shows it, the preview replaces the body.
    click(&mut s, &top_front(pad), false);
    assert!(matches!(
        row(&s, "f_fillet_objects"),
        FieldValue::Slot {
            filled: Some(Pick::Sub(_, SubRef::Edge(_))),
            ..
        }
    ));
    let body = s.cx.build.shapes[0].feature;
    assert!(s.preview.is_some());
    assert_eq!(s.preview_replaces(), Some(body));
    assert!(s
        .cx
        .selection
        .iter()
        .any(|i| matches!(i, SelItem::Sub { name, .. } if *name == top_front(pad))));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    let id = last(&s);
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "EdgeFillet.1");
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    let removed = section(2.0) * 40.0;
    close(volume(&s), 8000.0 - removed, removed);
    assert_eq!(s.cx.build.shapes[0].solid.faces.len(), 7);
    // The fillet face: a cylinder of radius 2 along the edge, its axis 2 mm
    // in from both faces.
    assert_eq!(
        faces_of_role(&s, id, Role::Fillet),
        vec![face(id, Role::Fillet, 1)]
    );
    let Surface::Cylinder(c) = surface(&s, face(id, Role::Fillet, 1)) else {
        panic!("the fillet face is a cylinder")
    };
    assert!((c.radius - 2.0).abs() < 1e-12);
    let o = c.frame.origin;
    assert!(
        (o.y - 2.0).abs() < 1e-9 && (o.z - 8.0).abs() < 1e-9,
        "{o:?}"
    );
    assert!(c.frame.z.x.abs() > 1.0 - 1e-12);
    // The tree shows it under the body; the selection is the new feature.
    assert!(s.cx.doc.tree().contains(&(id, 2)));
    assert!(s.cx.is_selected(id));
    // The fillet depends on the pad.
    assert!(s.cx.doc.users_of(pad).contains(&id));
}

#[test]
fn the_preview_stands_for_the_body_so_its_picked_edges_are_not_drawn_on_it() {
    let (mut s, pad) = block();
    let body = s.cx.build.shapes[0].feature;
    s.click_empty();
    assert!(s.run("edge_fillet"));
    assert!(!s.preview_shows_instead(body), "no preview yet");
    click(&mut s, &top_front(pad), false);
    assert!(s.preview_shows_instead(body));
    assert!(
        !s.preview_shows_instead(pad),
        "only the body the preview replaces"
    );
    // The edge stays picked (listed in the box).
    assert!(s
        .cx
        .selection
        .iter()
        .any(|i| matches!(i, SelItem::Sub { .. })));
    s.cancel();
    assert!(!s.preview_shows_instead(body), "the preview is gone");
}

#[test]
fn several_edges_and_a_selected_one_clicked_again() {
    let (mut s, pad) = block();
    // Selection first: two parallel top edges.
    click(&mut s, &top_front(pad), false);
    click(&mut s, &top_back(pad), true);
    assert!(s.run("edge_fillet"));
    assert_eq!(objects_in_dialog(&s), Some(2));
    assert_eq!(s.pick_name(&Pick::Several(1)), "1 element");
    assert_eq!(s.pick_name(&Pick::Several(2)), "2 elements");
    // Clicking a selected edge again takes it out, and back in.
    click(&mut s, &top_back(pad), false);
    assert_eq!(objects_in_dialog(&s), Some(1));
    click(&mut s, &top_back(pad), false);
    assert_eq!(objects_in_dialog(&s), Some(2));
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    s.ok();
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    let removed = 2.0 * section(3.0) * 40.0;
    close(volume(&s), 8000.0 - removed, removed);
    assert_eq!(
        faces_of_role(&s, id, Role::Fillet),
        vec![face(id, Role::Fillet, 1), face(id, Role::Fillet, 2)]
    );
}

#[test]
fn a_face_stands_for_all_its_edges() {
    let (mut s, pad) = block();
    assert!(s.run("edge_fillet"));
    click(&mut s, &SubName::Face(face(pad, Role::EndCap, 1)), false);
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    s.ok();
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    assert_eq!(
        fillet_data(&s, id).objects,
        vec![ChamferObject::Face(face(pad, Role::EndCap, 1))]
    );
    // Four edges, two meeting at each corner of the top: the two cylinders
    // meet in a mitre (fillet.md §3).
    let r = 2.0;
    let removed = section(r) * (2.0 * 40.0 + 2.0 * 20.0) - 4.0 * r * r * r * (5.0 / 3.0 - PI / 2.0);
    close(volume(&s), 8000.0 - removed, removed);
    // One object: the four fillet faces share its number, told apart by piece.
    let fillets = faces_of_role(&s, id, Role::Fillet);
    let pieces: Vec<u32> = fillets.iter().map(|f| f.piece).collect();
    assert_eq!(pieces, vec![0, 1, 2, 3]);
    assert!(fillets.iter().all(|f| f.element == ElementId(1)));
    assert!(faces_of_role(&s, id, Role::FilletCorner).is_empty());
}

#[test]
fn three_edges_at_a_corner_meet_in_a_sphere_patch() {
    let (mut s, pad) = block();
    let right = edge_name(face(pad, Role::EndCap, 1), face(pad, Role::Side, 2));
    let vertical = edge_name(face(pad, Role::Side, 1), face(pad, Role::Side, 2));
    assert!(s.run("edge_fillet"));
    for e in [top_front(pad), right, vertical] {
        click(&mut s, &e, false);
    }
    assert_eq!(objects_in_dialog(&s), Some(3));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    s.ok();
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    // A (a + b + c - 3r) + r^3 (1 - pi/6) removed (fillet.md §6).
    let r = 2.0;
    let removed = section(r) * (40.0 + 20.0 + 10.0 - 3.0 * r) + r * r * r * (1.0 - PI / 6.0);
    close(volume(&s), 8000.0 - removed, removed);
    assert_eq!(
        faces_of_role(&s, id, Role::FilletCorner),
        vec![face(id, Role::FilletCorner, 0)]
    );
    let Surface::Sphere(ball) = surface(&s, face(id, Role::FilletCorner, 0)) else {
        panic!("the corner is a sphere patch")
    };
    assert!((ball.radius - r).abs() < 1e-12);
    let c = ball.frame.origin;
    assert!(
        (c - glam::DVec3::new(38.0, 2.0, 8.0)).length() < 1e-9,
        "{c:?}"
    );
    assert_eq!(faces_of_role(&s, id, Role::Fillet).len(), 3);
    // Names in words for messages.
    let words = crate::body::face_words(&s.cx.doc, &face(id, Role::FilletCorner, 0));
    assert_eq!(words.text(s.lang), "EdgeFillet.1\\FilletCorner.0");
    assert_eq!(
        s.pick_name(&Pick::Face(face(id, Role::Fillet, 2))),
        "EdgeFillet.1\\Fillet.2"
    );
}

#[test]
fn the_rim_of_a_cylinder_becomes_a_torus() {
    let (mut s, pad) = cylinder();
    let before = volume(&s);
    let rim = edge_name(face(pad, Role::EndCap, 1), face(pad, Role::Side, 1));
    click(&mut s, &rim, false);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    s.ok();
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    let Surface::Torus(t) = surface(&s, face(id, Role::Fillet, 1)) else {
        panic!("the fillet of a circle is a torus")
    };
    assert!((t.major - 8.0).abs() < 1e-9 && (t.minor - 2.0).abs() < 1e-12);
    // Pappus: the section at its centroid's distance from the axis.
    let r = 2.0;
    let centroid = 10.0 - r * (5.0 / 6.0 - PI / 4.0) / (1.0 - PI / 4.0);
    let removed = 2.0 * PI * centroid * section(r);
    let got = before - volume(&s);
    assert!((got - removed).abs() < 1e-2 * removed, "{got} vs {removed}");
}

/// A stadium: two lines joined by tangent half circles (radius 5).
fn stadium() -> (Session, FeatureId) {
    let mut s = Session::new();
    let curves = [
        line(v(0.0, 0.0), v(20.0, 0.0)),
        SketchEntity::Arc {
            center: v(20.0, 5.0),
            start: v(20.0, 0.0),
            end: v(20.0, 10.0),
        },
        line(v(20.0, 10.0), v(0.0, 10.0)),
        SketchEntity::Arc {
            center: v(0.0, 5.0),
            start: v(0.0, 10.0),
            end: v(0.0, 0.0),
        },
    ];
    let pad = pad(&mut s, &curves, 5.0);
    (s, pad)
}

#[test]
fn tangency_propagation_fillets_the_whole_rim() {
    let (mut s, pad) = stadium();
    let before = volume(&s);
    click(&mut s, &top_front(pad), false);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(1.0));
    s.ok();
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(&s);
    // The selected edge is object 1; the three propagated ones are 0.
    let fillets = faces_of_role(&s, id, Role::Fillet);
    assert_eq!(fillets.len(), 4, "{fillets:?}");
    assert_eq!(
        fillets.iter().filter(|f| f.element == ElementId(1)).count(),
        1
    );
    // Two lines of 20 and a full turn of radius 5 (Pappus).
    let r = 1.0;
    let centroid = 5.0 - r * (5.0 / 6.0 - PI / 4.0) / (1.0 - PI / 4.0);
    let removed = section(r) * 2.0 * 20.0 + 2.0 * PI * centroid * section(r);
    let got = before - volume(&s);
    assert!((got - removed).abs() < 1e-2 * removed, "{got} vs {removed}");
}

#[test]
fn a_fillet_that_cannot_be_made_is_refused_at_ok_and_fails_later_in_words() {
    let (mut s, pad) = block();
    click(&mut s, &top_front(pad), false);
    assert!(s.run("edge_fillet"));
    let features = s.cx.doc.state.features.len();
    // As large as the block is high: the dialog already says so.
    s.set_field("f_fillet_radius", FieldValue::Length(10.0));
    assert!(s.preview.is_none());
    assert!(
        s.field_text("f_fillet_state").contains("does not fit"),
        "{}",
        s.field_text("f_fillet_state")
    );
    // OK is refused with the reason; the dialog keeps its values.
    s.ok();
    assert_eq!(s.error, Some("err_fillet_fit"));
    assert_eq!(s.active_id(), Some("edge_fillet"));
    assert_eq!(s.cx.doc.state.features.len(), features);
    // A fillet that fits now, then a lower pad: failed in the tree.
    s.set_field("f_fillet_radius", FieldValue::Length(6.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.error(id), Some("err_fillet_fit"));
    let text = s.cx.build.error_text(s.lang, id).unwrap();
    assert!(text.contains("Pad.1"), "{text}");
    assert!((volume(&s) - 4000.0).abs() < 1e-9);
    assert_valid(&s);
    // A radius out of range is refused at OK, the dialog stays.
    s.activate(id);
    s.set_field("f_fillet_radius", FieldValue::Length(-1.0));
    s.ok();
    assert_eq!(s.error, Some("err_fillet_radius"));
    assert_eq!(s.active_id(), Some("edge_fillet"));
    s.cancel();
    // An edge that no longer exists upstream: the fillet names it.
    s.cx.doc.checkpoint();
    if let Some(FeatureKind::EdgeFillet(f)) = s.cx.doc.feature_mut(id).map(|f| &mut f.kind) {
        f.radius = 1.0;
        f.objects = vec![ChamferObject::Edge(
            vec![face(pad, Role::EndCap, 1), face(pad, Role::Side, 9)].into(),
        )];
    }
    s.run("fit_all");
    assert_eq!(s.cx.build.error(id), Some("err_ref_missing"));
    assert!(s
        .cx
        .build
        .error_text(s.lang, id)
        .unwrap()
        .contains("Pad.1\\Side.9"));
}

#[test]
fn a_fillet_the_kernel_cannot_make_yet_says_so() {
    // Radius 12 on the rim of a cylinder of radius 10: no ball fits.
    let (mut s, pad) = cylinder();
    let rim = edge_name(face(pad, Role::EndCap, 1), face(pad, Role::Side, 1));
    click(&mut s, &rim, false);
    assert!(s.run("edge_fillet"));
    // The ball passes the axis at 6 (its centre 4 from it): the rim is swept.
    s.set_field("f_fillet_radius", FieldValue::Length(6.0));
    assert!(s.preview.is_some(), "{}", s.field_text("f_fillet_state"));
    s.set_field("f_fillet_radius", FieldValue::Length(12.0));
    assert!(s.preview.is_none());
    // What the note names is highlighted: the top and the side.
    assert_eq!(s.cx.highlighted_faces(&s.cx.build.shapes[0]).len(), 2);
    let note = s.field_text("f_fillet_state");
    assert!(
        note.starts_with("This edge cannot be filleted yet ("),
        "{note}"
    );
    assert!(note.contains("Pad.1"), "{note}");
    // Refused at OK with the same reason; nothing is added.
    let features = s.cx.doc.state.features.len();
    s.ok();
    assert_eq!(s.error, Some("err_fillet_unsupported"));
    assert_eq!(s.cx.doc.state.features.len(), features);
    s.cancel();
    assert_valid(&s);
    // No body at all: the fillet says there is nothing to fillet.
    let mut empty = Session::new();
    assert!(empty.run("edge_fillet"));
    empty.cx.doc.checkpoint();
    let body = empty.cx.doc.state.features[3].id;
    let id = empty.cx.doc.add(
        "EdgeFillet",
        FeatureKind::EdgeFillet(EdgeFillet::new(vec![ChamferObject::Face(face(
            body,
            Role::EndCap,
            1,
        ))])),
    );
    empty.cancel();
    empty.run("fit_all");
    assert_eq!(empty.cx.build.error(id), Some("err_fillet_no_body"));
}

#[test]
fn undo_redo_save_open_and_redefine() {
    let (mut s, pad) = block();
    click(&mut s, &top_front(pad), false);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    s.ok();
    let id = last(&s);
    let filleted = volume(&s);
    // One undo step.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    assert!((volume(&s) - 8000.0).abs() < 1e-9);
    assert!(s.run("redo"));
    assert!((volume(&s) - filleted).abs() < 1e-9);

    // Save and open: the same fillet, the same face names.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(fillet_data(&t, id), fillet_data(&s, id));
    assert!((volume(&t) - filleted).abs() < 1e-9);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);

    // Redefinition by double-click: the dialog shows the stored values.
    s.activate(id);
    assert_eq!(s.active_id(), Some("edge_fillet"));
    assert_eq!(s.editing(), Some(id));
    assert_eq!(row(&s, "f_fillet_radius"), FieldValue::Length(2.0));
    assert_eq!(objects_in_dialog(&s), Some(1));
    // A second edge, picked on the filleted solid, and a new radius.
    let side = edge_name(face(pad, Role::Side, 1), face(pad, Role::Side, 2));
    click(&mut s, &side, false);
    assert_eq!(objects_in_dialog(&s), Some(2));
    // The fillet face of the first edge stands for it: clicking it removes it.
    click(&mut s, &SubName::Face(face(id, Role::Fillet, 1)), false);
    assert_eq!(objects_in_dialog(&s), Some(1));
    s.set_field("f_fillet_radius", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.cx.build.error(id), None);
    let f = fillet_data(&s, id);
    assert_eq!(f.objects, vec![ChamferObject::from_sub(&side).unwrap()]);
    assert_eq!(f.radius, 1.0);
    // The vertical edge is 10 long.
    let removed = section(1.0) * 10.0;
    close(volume(&s), 8000.0 - removed, removed);
    assert_eq!(s.cx.doc.state.features.len(), 7, "redefined, not added");
    // The names survive the redefinition: the fillet face is again object 1.
    assert_eq!(
        faces_of_role(&s, id, Role::Fillet),
        vec![face(id, Role::Fillet, 1)]
    );
    // Cancel leaves it as it was.
    s.activate(id);
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    s.cancel();
    assert_eq!(fillet_data(&s, id).radius, 1.0);
}

#[test]
fn a_taller_pad_keeps_the_fillet_and_its_name() {
    let (mut s, pad) = block();
    click(&mut s, &top_front(pad), false);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    s.ok();
    let id = last(&s);
    let fillet_face = SubName::Face(face(id, Role::Fillet, 1));
    // The pad gets taller: the fillet follows its edge and keeps its name.
    s.cx.doc.checkpoint();
    if let Some(FeatureKind::Pad(p)) = s.cx.doc.feature_mut(pad).map(|f| &mut f.kind) {
        p.first.length = 15.0;
    }
    s.run("fit_all");
    assert_eq!(s.cx.build.errors, vec![]);
    assert!(s.cx.build.shapes[0].resolve(&fillet_face).is_ok());
    let removed = section(2.0) * 40.0;
    close(volume(&s), 12000.0 - removed, removed);
    let Surface::Cylinder(c) = surface(&s, face(id, Role::Fillet, 1)) else {
        panic!("a cylinder")
    };
    assert!((c.frame.origin.z - 13.0).abs() < 1e-9);
}

#[test]
fn cancel_of_a_fillet_or_a_chamfer_clears_the_edges_it_picked() {
    // Cancel leaves nothing of the dialog selected.
    for command in ["edge_fillet", "edge_chamfer"] {
        let (mut s, pad) = block();
        s.click_empty();
        assert!(s.run(command));
        click(&mut s, &top_front(pad), false);
        assert!(!s.cx.selection.is_empty(), "{command}: the edge is shown");
        s.cancel();
        assert_eq!(s.active_id(), None);
        assert!(s.cx.selection.is_empty(), "{command}: {:?}", s.cx.selection);
    }
}

/// The plate the reference values were measured on: a 50 x 30 outline, 10 high,
/// whose front edge (element 1, 40 long) goes on tangentially into a
/// quarter circle of radius 10 (element 2) at (40, 0).
fn tangent_plate() -> (Session, FeatureId) {
    let mut s = Session::new();
    let curves = [
        line(v(0.0, 0.0), v(40.0, 0.0)),
        SketchEntity::Arc {
            center: v(40.0, 10.0),
            start: v(40.0, 0.0),
            end: v(50.0, 10.0),
        },
        line(v(50.0, 10.0), v(50.0, 30.0)),
        line(v(50.0, 30.0), v(0.0, 30.0)),
        line(v(0.0, 30.0), v(0.0, 0.0)),
    ];
    let pad = pad(&mut s, &curves, 10.0);
    (s, pad)
}

/// The tangent plate with a Minimal fillet of radius 2 on its top front
/// edge.
fn minimal_fillet_part() -> Session {
    let (mut s, pad) = tangent_plate();
    click(&mut s, &top_front(pad), false);
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    s.set_field(
        "f_propagation",
        FieldValue::Choice {
            options: crate::commands::chamfer::PROPAGATIONS,
            selected: 1,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.cx.doc.state.name = "minimal fillet".into();
    s
}

/// Minimal propagation fillets the selected edge only. Where the edge goes on
/// tangentially into the arc, the fillet stops on the plane ⟂ the edge at the
/// vertex, with a step face. The reference runs on past the vertex and removes a
/// little more (radius 2: 36.615, radius 4: 150.025; fillet.md §1): here
/// exactly the 40 long prism of the section.
#[test]
fn minimal_propagation_stops_at_a_tangent_end() {
    for r in [2.0, 4.0] {
        let (mut s, pad) = tangent_plate();
        let before = volume(&s);
        click(&mut s, &top_front(pad), false);
        assert!(s.run("edge_fillet"));
        s.set_field("f_fillet_radius", FieldValue::Length(r));
        s.set_field(
            "f_propagation",
            FieldValue::Choice {
                options: crate::commands::chamfer::PROPAGATIONS,
                selected: 1,
            },
        );
        s.ok();
        let id = last(&s);
        assert_eq!(s.cx.build.error(id), None);
        assert_valid(&s);
        assert_eq!(
            fillet_data(&s, id).propagation,
            crate::doc::Propagation::Minimal
        );
        // One fillet face: the arc is not filleted; one step face.
        assert_eq!(faces_of_role(&s, id, Role::Fillet).len(), 1);
        assert_eq!(faces_of_role(&s, id, Role::FilletCorner).len(), 1);
        let removed = section(r) * 40.0;
        close(volume(&s), before - removed, removed);
    }
}

#[test]
fn a_saved_part_keeps_its_minimal_fillet() {
    let t = minimal_fillet_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert!(s.cx.doc.state.features.iter().any(|f| matches!(
        &f.kind,
        FeatureKind::EdgeFillet(k) if k.propagation == crate::doc::Propagation::Minimal
    )));
}
