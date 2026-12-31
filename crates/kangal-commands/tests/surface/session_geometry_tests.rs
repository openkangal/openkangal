// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results that are not solids: an Extract makes a sheet, a wire or a point
//! body in a geometrical set; it is named, referenced, measured, updated,
//! undone, saved and opened like any result.

use crate::common::plates::{id_of, pad_of, v};
use crate::doc::{FeatureId, FeatureKind, Problem};
use crate::extract::element_name;
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use std::f64::consts::PI;

/// A plate 60 x 40 x 10 with a bore of radius 8 at (20, 20): Pad.1.
fn plate() -> (Session, FeatureId) {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 40.0, 10.0, Some((v(20.0, 20.0), 8.0)));
    let pad = id_of(&s, "Pad.1");
    (s, pad)
}

/// The shape that shows `feature`'s result.
fn shape(s: &Session, feature: FeatureId) -> &crate::build::Shape {
    s.cx.build.shape(feature).expect("a shape")
}

/// The name of the planar face of the pad's body with normal `n` at
/// height `z` (along `n`).
fn plane_face_name(s: &Session, pad: FeatureId, n: DVec3, at: f64) -> SubName {
    let body = shape(s, pad);
    let f = (0..body.solid.faces.len())
        .find(|&f| {
            body.solid.faces[f].plane().is_some_and(|pl| {
                pl.normal().dot(n) > 0.999 && (pl.origin.dot(n) - at).abs() < 1e-9
            })
        })
        .expect("a planar face");
    body.name_of(SubRef::Face(f))
}

/// The top face of the plate.
fn top(s: &Session, pad: FeatureId) -> SubName {
    plane_face_name(s, pad, DVec3::Z, 10.0)
}

/// The names of the straight edges of the pad's body that lie at height `z`.
fn straight_edges_at(s: &Session, pad: FeatureId, z: f64) -> Vec<SubName> {
    let body = shape(s, pad);
    (0..body.solid.edges.len())
        .filter(|&e| {
            let edge = &body.solid.edges[e];
            matches!(edge.curve, kangal_kernel::curve::Curve::Line(_))
                && (edge.eval(edge.t0).z - z).abs() < 1e-9
                && (edge.eval(edge.t1).z - z).abs() < 1e-9
        })
        .map(|e| body.name_of(SubRef::Edge(e)))
        .collect()
}

/// The names of the vertices of the pad's body at height `z`.
fn vertices_at(s: &Session, pad: FeatureId, z: f64) -> Vec<(SubName, DVec3)> {
    let body = shape(s, pad);
    (0..body.solid.vertices.len())
        .filter(|&i| (body.solid.vertices[i].z - z).abs() < 1e-9)
        .map(|i| (body.name_of(SubRef::Vertex(i)), body.solid.vertices[i]))
        .collect()
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{a} vs {b}");
}

#[track_caller]
fn near_v(a: DVec3, b: DVec3) {
    assert!(a.distance(b) <= 1e-9 * (1.0 + b.length()), "{a:?} vs {b:?}");
}

fn bounds(s: &Session, feature: FeatureId) -> (DVec3, DVec3) {
    crate::body::bounds(&shape(s, feature).solid).expect("bounds")
}

/// Measure's reading `key` of the whole result of `feature`.
fn reading(s: &Session, feature: FeatureId, key: &str) -> crate::command::FieldValue {
    let element = crate::measure::element_of(&s.cx, &crate::command::SelItem::Feature(feature))
        .expect("an element");
    crate::measure::item(&element)
        .rows
        .into_iter()
        .find(|r| r.key == key)
        .unwrap_or_else(|| panic!("no {key}"))
        .value
}

fn value(f: crate::command::FieldValue) -> f64 {
    match f {
        crate::command::FieldValue::Reading { value, .. } => value,
        other => panic!("{other:?}"),
    }
}

#[test]
fn extracting_the_top_face_makes_a_sheet_in_a_new_geometrical_set() {
    let (mut s, pad) = plate();
    let solids_before = s.cx.build.shapes.len();
    let x = s.extract(vec![top(&s, pad)]).unwrap();
    assert_eq!(s.cx.build.errors, vec![]);
    let f = s.cx.doc.feature(x).unwrap();
    assert_eq!(f.name, "Extract.1");
    assert!(matches!(f.kind, FeatureKind::Extract(_)));
    // In a geometrical set made for it, not in the body.
    let set = s.cx.doc.container_of(x).unwrap();
    assert!(s.cx.doc.is_set(set));
    assert_eq!(s.cx.doc.feature(set).unwrap().name, "Geometrical Set.1");
    assert_eq!(s.cx.doc.body_of(x), None);
    assert_eq!(s.cx.doc.check(), Ok(()));
    // A sheet beside the solid; the solid is unchanged.
    assert_eq!(s.cx.build.shapes.len(), solids_before + 1);
    assert_eq!(s.result_kind(x), Some(BodyKind::Sheet));
    assert_eq!(s.result_kind(pad), Some(BodyKind::Solid));
    let sheet = shape(&s, x);
    assert_eq!(kangal_kernel::check::check_sheet(&sheet.solid), Ok(()));
    assert_eq!(sheet.faces, vec![element_name(x, 0)]);
    assert_eq!(sheet.solid.free_edges().len(), sheet.solid.edges.len());
    // The Extract is selected, its sheet measured.
    assert!(s.cx.is_selected(x));
    near(value(reading(&s, x, "f_m_area")), 2400.0 - 64.0 * PI);
    near(
        value(reading(&s, x, "f_m_boundary_length")),
        200.0 + 16.0 * PI,
    );
    assert_eq!(
        reading(&s, x, "f_m_volume"),
        crate::command::FieldValue::Info("m_no_volume_sheet")
    );
    assert_eq!(
        reading(&s, x, "f_m_kind"),
        crate::command::FieldValue::Info("m_kind_sheet")
    );
    // Its bounding box is the face's.
    let (lo, hi) = bounds(&s, x);
    near_v(lo, DVec3::new(0.0, 0.0, 10.0));
    near_v(hi, DVec3::new(60.0, 40.0, 10.0));
    // Properties and Export count the solid only.
    assert_eq!(crate::commands::export::part_bodies(&s.cx).len(), 1);
}

#[test]
fn every_face_edge_and_vertex_of_a_sheet_has_a_name_that_resolves_to_it() {
    let (mut s, pad) = plate();
    let x = s.extract(vec![top(&s, pad)]).unwrap();
    let sheet = shape(&s, x);
    let solid = &sheet.solid;
    let mut names = Vec::new();
    let subs = (0..solid.faces.len())
        .map(SubRef::Face)
        .chain((0..solid.edges.len()).map(SubRef::Edge))
        .chain((0..solid.vertices.len()).map(SubRef::Vertex));
    for sub in subs {
        let name = sheet.name_of(sub);
        assert_eq!(sheet.resolve(&name), Ok(sub), "{name:?}");
        // Picked, it belongs to the Extract.
        match s.sub_item(x, sub) {
            Some(crate::command::SelItem::Sub { feature, .. }) => assert_eq!(feature, x),
            other => panic!("{other:?}"),
        }
        names.push(name);
    }
    let count = names.len();
    names.sort_by_key(|n| format!("{n:?}"));
    names.dedup();
    assert_eq!(names.len(), count, "names are unique");
}

#[test]
fn the_sheet_follows_its_face_at_update_and_keeps_its_names() {
    let (mut s, pad) = plate();
    let x = s.extract(vec![top(&s, pad)]).unwrap();
    let names = |s: &Session| {
        let sheet = shape(s, x);
        (0..sheet.solid.edges.len())
            .map(|e| sheet.name_of(SubRef::Edge(e)))
            .collect::<Vec<_>>()
    };
    let before = names(&s);
    s.cx.doc.checkpoint();
    if let Some(FeatureKind::Pad(p)) = s.cx.doc.feature_mut(pad).map(|f| &mut f.kind) {
        p.first.length = 15.0;
    }
    s.refresh();
    assert_eq!(s.cx.build.errors, vec![]);
    let (lo, hi) = bounds(&s, x);
    near(lo.z, 15.0);
    near(hi.z, 15.0);
    let mut after = names(&s);
    let mut sorted = before.clone();
    sorted.sort_by_key(|n| format!("{n:?}"));
    after.sort_by_key(|n| format!("{n:?}"));
    assert_eq!(after, sorted);
    // Deleting the pad deletes what it was extracted from.
    assert!(s.cx.doc.users_of(pad).contains(&x));
}

#[test]
fn extract_is_one_undo_step_with_the_set_made_for_it() {
    let (mut s, pad) = plate();
    let count = s.cx.doc.state.features.len();
    let x = s.extract(vec![top(&s, pad)]).unwrap();
    assert_eq!(s.cx.doc.state.features.len(), count + 2);
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.features.len(), count);
    assert!(s.cx.build.shape(x).is_none());
    assert!(s.run("redo"));
    assert_eq!(s.cx.doc.state.features.len(), count + 2);
    assert_eq!(s.result_kind(x), Some(BodyKind::Sheet));
    // A second Extract goes into the same set.
    let set = s.cx.doc.container_of(x).unwrap();
    let edges = straight_edges_at(&s, pad, 10.0);
    let w = s.extract(vec![edges[0].clone()]).unwrap();
    assert_eq!(s.cx.doc.container_of(w), Some(set));
    assert_eq!(s.cx.doc.state.features.len(), count + 3);
}

#[test]
fn a_sketch_on_the_extracted_face_takes_its_plane() {
    let (mut s, pad) = plate();
    let x = s.extract(vec![top(&s, pad)]).unwrap();
    s.click_empty();
    assert!(s.run("sketch"));
    s.click_sub(x, SubRef::Face(0), false);
    assert_eq!(s.error, None);
    let sketch = s.cx.active_sketch.expect("a sketch on the sheet");
    assert!(s.run("exit_sketch"));
    let plane = s.cx.sketch_plane(sketch).unwrap();
    near_v(plane.normal(), DVec3::Z);
    near(plane.origin.z, 10.0);
}

#[test]
fn edges_make_a_wire_and_vertices_a_point_body_with_names_of_their_own() {
    let (mut s, pad) = plate();
    let edges = straight_edges_at(&s, pad, 10.0);
    assert_eq!(edges.len(), 4);
    let w = s.extract(edges[..2].to_vec()).unwrap();
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.result_kind(w), Some(BodyKind::Wire));
    let wire = shape(&s, w);
    assert_eq!(kangal_kernel::check::check_wire(&wire.solid), Ok(()));
    assert_eq!(wire.solid.edges.len(), 2);
    for i in 0..2 {
        let name = wire.name_of(SubRef::Edge(i));
        assert_eq!(
            name,
            SubName::Edge(crate::naming::Meet::new(vec![element_name(w, i)]))
        );
        assert_eq!(wire.resolve(&name), Ok(SubRef::Edge(i)));
    }
    for i in 0..wire.solid.vertices.len() {
        let name = wire.name_of(SubRef::Vertex(i));
        assert_eq!(wire.resolve(&name), Ok(SubRef::Vertex(i)), "{name:?}");
    }
    let length = value(reading(&s, w, "f_m_length"));
    assert!(
        length == 100.0 || length == 120.0 || length == 80.0,
        "{length}"
    );
    assert_eq!(
        reading(&s, w, "f_m_volume"),
        crate::command::FieldValue::Info("m_no_volume_wire")
    );
    let (lo, hi) = bounds(&s, w);
    near(lo.z, 10.0);
    near(hi.z, 10.0);

    let corners = vertices_at(&s, pad, 10.0);
    let (a, b) = (&corners[0], &corners[1]);
    let p = s.extract(vec![a.0.clone(), b.0.clone()]).unwrap();
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.result_kind(p), Some(BodyKind::Point));
    let points = shape(&s, p);
    assert_eq!(kangal_kernel::check::check_point(&points.solid), Ok(()));
    assert_eq!(points.solid.vertices.len(), 2);
    near_v(points.solid.vertices[0], a.1);
    near_v(points.solid.vertices[1], b.1);
    for i in 0..2 {
        let name = points.name_of(SubRef::Vertex(i));
        assert_eq!(points.resolve(&name), Ok(SubRef::Vertex(i)));
        assert_eq!(
            s.sub_item(p, SubRef::Vertex(i)),
            Some(crate::command::SelItem::Sub { feature: p, name })
        );
    }
    assert_eq!(
        reading(&s, p, "f_m_kind"),
        crate::command::FieldValue::Info("m_kind_points")
    );
    let (lo, hi) = bounds(&s, p);
    near_v(lo, a.1.min(b.1));
    near_v(hi, a.1.max(b.1));
    assert_eq!(s.cx.doc.check(), Ok(()));
}

#[test]
fn the_user_selection_filter_takes_open_bodies_by_their_kind() {
    use crate::command::SelItem;
    let mut s = whole_part();
    let (sheet, wire, points) = (
        id_of(&s, "Extract.1"),
        id_of(&s, "Extract.2"),
        id_of(&s, "Extract.3"),
    );
    let sub = |s: &Session, f: FeatureId, r: SubRef| s.sub_item(f, r).expect("a sub-element");
    let items = [
        SelItem::Feature(sheet),
        SelItem::Feature(wire),
        SelItem::Feature(points),
        sub(&s, sheet, SubRef::Face(0)),
        sub(&s, wire, SubRef::Edge(0)),
        sub(&s, points, SubRef::Vertex(0)),
    ];
    let allowed = |s: &Session| items.iter().map(|i| s.pickable(i)).collect::<Vec<_>>();
    assert_eq!(allowed(&s), [true; 6]);
    // Each filter takes the features whose result is of its kind and the
    // sub-elements of its kind; Volume takes none of them.
    s.run("filter_volume");
    assert_eq!(allowed(&s), [true; 6]);
    s.run("filter_volume");
    s.run("filter_surface");
    assert_eq!(allowed(&s), [false, true, true, false, true, true]);
    s.run("filter_surface");
    s.run("filter_curve");
    assert_eq!(allowed(&s), [true, false, true, true, false, true]);
    s.run("filter_curve");
    s.run("filter_point");
    assert_eq!(allowed(&s), [true, true, false, true, true, false]);
    s.run("filter_point");
    s.run("filter_feature");
    assert_eq!(allowed(&s), [false, false, false, true, true, true]);
    s.run("filter_feature");
    s.run("filter_geometry");
    assert_eq!(allowed(&s), [true, true, true, false, false, false]);
}

#[test]
fn an_extract_that_cannot_be_made_fails_with_a_reason() {
    let (mut s, pad) = plate();
    assert_eq!(s.extract(vec![]), Err("err_extract_empty"));
    let face = top(&s, pad);
    let edge = straight_edges_at(&s, pad, 10.0).remove(0);
    let mixed = s.extract(vec![face.clone(), edge]).unwrap();
    assert_eq!(s.cx.build.error(mixed), Some("err_extract_mixed"));
    assert!(s.cx.build.shape(mixed).is_none());
    let twice = s.extract(vec![face.clone(), face]).unwrap();
    assert_eq!(s.cx.build.error(twice), Some("err_extract_twice"));
    let missing = s
        .extract(vec![SubName::Face(FaceName::new(
            pad,
            Role::Side,
            ElementId(99),
            0,
        ))])
        .unwrap();
    assert!(s.cx.build.error(missing).is_some());
    // The solid is not touched.
    assert_eq!(s.result_kind(pad), Some(BodyKind::Solid));
}

#[test]
fn save_and_open_keep_the_sheet_exactly() {
    let (mut s, pad) = plate();
    let x = s.extract(vec![top(&s, pad)]).unwrap();
    let w = s.extract(straight_edges_at(&s, pad, 10.0)).unwrap();
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    for id in [x, w] {
        let (a, b) = (shape(&s, id), shape(&t, id));
        assert_eq!(a.faces, b.faces);
        assert_eq!(a.lone, b.lone);
        assert_eq!(a.solid.vertices, b.solid.vertices);
        assert_eq!(a.solid.edges.len(), b.solid.edges.len());
        assert_eq!(bounds(&s, id), bounds(&t, id));
    }
    near(
        value(reading(&t, x, "f_m_area")),
        value(reading(&s, x, "f_m_area")),
    );
}

#[test]
fn a_sheet_feature_never_lies_in_a_body() {
    let (mut s, pad) = plate();
    let x = s.extract(vec![top(&s, pad)]).unwrap();
    // Reorder into the body is refused; inside sets it moves.
    let refused = s.cx.doc.plan_reorder(x, pad).unwrap_err();
    assert_eq!(refused.key, "err_reorder_geometry_into_body");
    // A file with the Extract in the body does not hold together.
    let set = s.cx.doc.container_of(x).unwrap();
    let mut doc = s.cx.doc.clone();
    doc.state.features.retain(|f| f.id != set);
    assert_eq!(
        doc.check(),
        Err(Problem::GeometryInBody("Extract.1".into()))
    );
}

#[test]
fn hiding_the_set_hides_the_sheet() {
    let (mut s, pad) = plate();
    let x = s.extract(vec![top(&s, pad)]).unwrap();
    let shown = |s: &Session| s.visible().solids.iter().any(|sh| sh.feature == x);
    assert!(shown(&s));
    let set = s.cx.doc.container_of(x).unwrap();
    s.cx.doc.feature_mut(set).unwrap().hidden = true;
    assert!(!shown(&s));
    let body = s.cx.doc.body_of(pad).unwrap();
    assert!(s.visible().solids.iter().any(|sh| sh.feature == body));
}

/// A whole part: the plate, a sheet of its top face, a
/// wire of two of its top edges and two of its corners.
pub(crate) fn whole_part() -> Session {
    let (mut s, pad) = plate();
    s.extract(vec![top(&s, pad)]).unwrap();
    s.extract(straight_edges_at(&s, pad, 10.0)[..2].to_vec())
        .unwrap();
    let corners = vertices_at(&s, pad, 10.0);
    s.extract(vec![corners[0].0.clone(), corners[1].0.clone()])
        .unwrap();
    assert_eq!(s.cx.build.errors, vec![]);
    s
}

#[test]
fn a_saved_part_keeps_its_sheet_wire_and_points() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let kinds: Vec<_> = ["Extract.1", "Extract.2", "Extract.3"]
        .iter()
        .map(|n| s.result_kind(id_of(&s, n)))
        .collect();
    assert_eq!(
        kinds,
        vec![
            Some(BodyKind::Sheet),
            Some(BodyKind::Wire),
            Some(BodyKind::Point)
        ]
    );
    near(
        value(reading(&s, id_of(&s, "Extract.1"), "f_m_area")),
        2400.0 - 64.0 * PI,
    );
}

#[test]
fn a_gsd_result_goes_into_the_set_in_work_else_the_last_set() {
    let (mut s, pad) = plate();
    // No set: a new one.
    let x1 = s.extract(vec![top(&s, pad)]).unwrap();
    let first = s.cx.doc.container_of(x1).unwrap();
    assert!(s.cx.doc.is_set(first));
    // A set nested in it (its Father clicked), in work: the next result
    // goes there.
    s.click_empty();
    assert!(s.run("insert_geometrical_set"));
    s.set_field(
        "f_gs_father",
        crate::command::FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(first, false);
    s.ok();
    assert_eq!(s.error, None);
    let nested = s.cx.doc.in_work_container().unwrap();
    assert_eq!(s.cx.doc.father_of(nested), Some(first));
    let x2 = s.extract(vec![top(&s, pad)]).unwrap();
    assert_eq!(s.cx.doc.container_of(x2), Some(nested));
    // A body in work: the last set, not the body (OpenKangal bodies are not
    // hybrid).
    let body = s.cx.doc.main_body().unwrap();
    s.click(body, false);
    assert!(s.run("define_in_work_object"));
    let x3 = s.extract(vec![top(&s, pad)]).unwrap();
    assert_eq!(s.cx.doc.container_of(x3), Some(nested));
    assert_eq!(s.cx.doc.body_of(x3), None);
    assert_eq!(s.cx.doc.check(), Ok(()));
}
