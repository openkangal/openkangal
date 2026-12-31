// SPDX-License-Identifier: AGPL-3.0-or-later
//! Variable Radius Fillet, driven through the session like a user: the
//! corner rounds of a cast housing that widen towards its top.

use crate::command::{FieldValue, Pick};
use crate::doc::{FeatureId, FeatureKind, Variation};
use crate::naming::{FaceName, Meet, Role, SubName};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;
use std::f64::consts::PI;

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// A 90 x 70 x 45 housing block padded from a rectangle on the xy plane:
/// elements 1..4 are the sides y = 0, x = 90, y = 70, x = 0.
fn housing() -> (Session, FeatureId) {
    let mut s = Session::new();
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let p = [
        DVec2::new(0.0, 0.0),
        DVec2::new(90.0, 0.0),
        DVec2::new(90.0, 70.0),
        DVec2::new(0.0, 70.0),
    ];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(45.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = last(&s);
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

fn sorted(mut faces: Vec<FaceName>) -> Meet {
    faces.sort();
    Meet::new(faces)
}

/// The vertical edge between sides `i` and `i + 1` (1..=4, cyclic).
fn corner_edge(pad: FeatureId, i: u32) -> SubName {
    let j = i % 4 + 1;
    SubName::Edge(sorted(vec![
        face(pad, Role::Side, i),
        face(pad, Role::Side, j),
    ]))
}

/// The bottom vertex of that edge.
fn foot(pad: FeatureId, i: u32) -> SubName {
    let j = i % 4 + 1;
    SubName::Vertex(sorted(vec![
        face(pad, Role::Side, i),
        face(pad, Role::Side, j),
        face(pad, Role::StartCap, 1),
    ]))
}

fn click(s: &mut Session, name: &SubName) {
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(name).expect("the name resolves");
    let feature = shape.feature;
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

fn slot(s: &Session, key: &str) -> (Option<usize>, bool) {
    match row(s, key) {
        FieldValue::Slot { filled, active } => (
            match filled {
                Some(Pick::Several(n)) => Some(n),
                Some(_) => Some(1),
                None => None,
            },
            active,
        ),
        other => panic!("{key} is {other:?}"),
    }
}

/// What a straight edge of length `len` loses to a fillet whose radius
/// goes from `r0` to `r1` by `kind` (Cubic is the quintic
/// smoothstep): (1 - pi/4) times the integral of r squared.
fn removed(r0: f64, r1: f64, cubic: bool, len: f64) -> f64 {
    let n = 2000;
    let r = |t: f64| {
        let s = if cubic {
            t * t * t * (10.0 - 15.0 * t + 6.0 * t * t)
        } else {
            t
        };
        r0 + (r1 - r0) * s
    };
    let h = 1.0 / n as f64;
    let mut sum = r(0.0).powi(2) + r(1.0).powi(2);
    for k in 1..n {
        sum += r(k as f64 * h).powi(2) * if k % 2 == 1 { 4.0 } else { 2.0 };
    }
    (1.0 - PI / 4.0) * sum * h / 3.0 * len
}

fn close(got: f64, want: f64, scale: f64) {
    assert!(
        (got - want).abs() < scale * 0.01,
        "got {got}, want {want} (of {scale})"
    );
}

#[test]
fn a_cast_housing_with_variable_corner_rounds() {
    let (mut s, pad) = housing();
    let block = 90.0 * 70.0 * 45.0;
    // The four corner edges first, then the command: the dialog opens with
    // them in the objects box and an empty points box.
    assert!(s.run("variable_fillet"));
    assert_eq!(s.active_id(), Some("variable_fillet"));
    for i in 1..=4 {
        click(&mut s, &corner_edge(pad, i));
    }
    assert_eq!(slot(&s, "f_fillet_objects"), (Some(4), true));
    assert_eq!(slot(&s, "f_fillet_points"), (None, false));
    // A vertex picked while the objects box is active is no object.
    click(&mut s, &foot(pad, 1));
    assert_eq!(slot(&s, "f_fillet_objects"), (Some(4), true));
    // Radius 4 at the feet: the points box, then the four bottom vertices.
    s.set_field("f_fillet_radius", FieldValue::Length(4.0));
    s.set_field(
        "f_fillet_points",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    assert_eq!(slot(&s, "f_fillet_points"), (None, true));
    assert_eq!(slot(&s, "f_fillet_objects").1, false);
    for i in 1..=4 {
        click(&mut s, &foot(pad, i));
    }
    // An edge clicked while the points box takes picks is a point on it
    // (its middle without a spot); clicked again it goes.
    click(&mut s, &corner_edge(pad, 1));
    assert_eq!(slot(&s, "f_fillet_objects").0, Some(4));
    assert_eq!(slot(&s, "f_fillet_points"), (Some(5), true));
    click(&mut s, &corner_edge(pad, 1));
    assert_eq!(slot(&s, "f_fillet_points"), (Some(4), true));
    assert_eq!(row(&s, "f_fillet_point_4"), FieldValue::Length(4.0));
    // A second click takes a point out, a third puts it back.
    click(&mut s, &foot(pad, 2));
    assert_eq!(slot(&s, "f_fillet_points").0, Some(3));
    click(&mut s, &foot(pad, 2));
    assert_eq!(slot(&s, "f_fillet_points").0, Some(4));
    // The tops take Radius 10.
    s.set_field("f_fillet_radius", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    let cubic = removed(4.0, 10.0, true, 45.0);
    close(volume(&s), block - 4.0 * cubic, 4.0 * cubic);
    let faces = &s.cx.build.shapes[0].faces;
    assert_eq!(faces.len(), 10, "six block faces and four fillet faces");
    let Some(FeatureKind::EdgeFillet(f)) = s.cx.doc.feature(id).map(|f| &f.kind) else {
        panic!("an edge fillet");
    };
    let v = f.variable.as_ref().expect("a variable fillet");
    assert_eq!(v.points.len(), 4);
    assert_eq!(v.variation, Variation::Cubic);

    // One undo step; redo brings it back.
    let filleted = volume(&s);
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    assert!(s.run("redo"));
    assert!((volume(&s) - filleted).abs() < 1e-9);

    // Saved and opened: the same body.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert!((volume(&t) - filleted).abs() < 1e-9);

    // A double-click opens the variable dialog with the stored values;
    // Linear and a smaller foot radius on one point.
    s.activate(id);
    assert_eq!(s.active_id(), Some("variable_fillet"));
    assert_eq!(s.editing(), Some(id));
    assert_eq!(slot(&s, "f_fillet_points").0, Some(4));
    s.set_field(
        "f_fillet_variation",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    s.ok();
    assert_eq!(s.cx.build.error(id), None);
    let linear = removed(4.0, 10.0, false, 45.0);
    close(volume(&s), block - 4.0 * linear, 4.0 * linear);
    assert_eq!(s.cx.doc.state.features.len(), 7, "redefined, not added");

    // The housing gets taller: the rounds follow, still from 4 to 10.
    s.cx.doc.checkpoint();
    if let Some(FeatureKind::Pad(p)) = s.cx.doc.feature_mut(pad).map(|f| &mut f.kind) {
        p.first.length = 60.0;
    }
    s.run("fit_all");
    assert_eq!(s.cx.build.error(id), None);
    let taller = removed(4.0, 10.0, false, 60.0);
    close(volume(&s), 90.0 * 70.0 * 60.0 - 4.0 * taller, 4.0 * taller);
}

/// The radius imposed between the ends of an edge: a point on the
/// edge, where the edge is clicked. A rib of a housing gets 3 at its foot,
/// 8 at its top and 4 a quarter of the way up; the point stays where it
/// was picked when the housing grows, and a closed rim takes none.
#[test]
fn points_between_the_vertices_of_an_edge() {
    let (mut s, pad) = housing();
    let block = 90.0 * 70.0 * 45.0;
    assert!(s.run("variable_fillet"));
    click(&mut s, &corner_edge(pad, 1));
    s.set_field("f_fillet_radius", FieldValue::Length(8.0));
    s.set_field(
        "f_fillet_points",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    click(&mut s, &foot(pad, 1));
    s.set_field("f_fillet_point_1", FieldValue::Length(3.0));
    // The click spot lies off the edge (a ray passes near it): it is
    // projected onto the edge.
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(&corner_edge(pad, 1)).unwrap();
    let feature = shape.feature;
    s.click_sub_at(feature, sub, glam::DVec3::new(90.2, -0.1, 11.25), false);
    assert_eq!(s.error, None);
    assert_eq!(slot(&s, "f_fillet_points").0, Some(2));
    s.set_field("f_fillet_point_2", FieldValue::Length(4.0));
    // A click near the point takes it out; a click elsewhere adds one.
    s.click_sub_at(feature, sub, glam::DVec3::new(90.0, 0.0, 11.4), false);
    assert_eq!(slot(&s, "f_fillet_points").0, Some(1));
    s.click_sub_at(feature, sub, glam::DVec3::new(90.0, 0.0, 11.25), false);
    s.set_field("f_fillet_point_2", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    let Some(FeatureKind::EdgeFillet(f)) = s.cx.doc.feature(id).map(|f| &f.kind) else {
        panic!("an edge fillet");
    };
    let v = f.variable.as_ref().unwrap();
    assert_eq!(v.points[1].at, Some(glam::DVec3::new(90.0, 0.0, 11.25)));
    assert_eq!(
        v.points[1].vertex,
        Meet::new(vec![face(pad, Role::Side, 1), face(pad, Role::Side, 2)])
    );
    // Between 3 and 8 with 4 at a quarter: more removed than a constant 3,
    // less than a constant 8, and not the law from 3 to 8 without the point
    // (the cubic law through an inner point bends past the plain blend).
    let lost = block - volume(&s);
    let straight = removed(3.0, 8.0, true, 45.0);
    let low = removed(3.0, 3.0, true, 45.0);
    let high = removed(8.0, 8.0, true, 45.0);
    assert!(lost < high && lost > low, "{low} < {lost} < {high}");
    assert!(
        (lost - straight).abs() > 0.02 * straight,
        "{lost} {straight}"
    );
    // Saved and opened: the same body.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert!((volume(&t) - volume(&s)).abs() < 1e-9);
    // Moved sideways the edge keeps the point (projected onto it).
    s.cx.doc.checkpoint();
    if let Some(FeatureKind::Pad(p)) = s.cx.doc.feature_mut(pad).map(|f| &mut f.kind) {
        p.first.length = 60.0;
    }
    s.run("fit_all");
    assert_eq!(s.cx.build.error(id), None);
}

/// A boss rim is one closed edge: the points box refuses a point on it,
/// and the fillet is made at the constant radius.
#[test]
fn a_closed_rim_takes_no_point_between() {
    let mut s = Session::new();
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(SketchEntity::Circle {
            center: DVec2::ZERO,
            radius: 20.0,
        });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let solid = &s.cx.build.shapes[0].solid;
    let rim = (0..solid.edges.len())
        .find(|&e| {
            let c = &solid.edges[e];
            !c.seam && c.is_closed() && (c.eval(c.t0).z - 10.0).abs() < 1e-9
        })
        .expect("the top rim");
    let feature = s.cx.build.shapes[0].feature;
    assert!(s.run("variable_fillet"));
    s.click_sub(feature, crate::naming::SubRef::Edge(rim), false);
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    s.set_field(
        "f_fillet_points",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.click_sub_at(
        feature,
        crate::naming::SubRef::Edge(rim),
        glam::DVec3::new(-20.0, 0.0, 10.0),
        false,
    );
    assert_eq!(slot(&s, "f_fillet_points").0, None);
    let note = s.field_text("f_fillet_state");
    assert!(note.contains("closed edge"), "{note}");
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.error(last(&s)), None);
}
