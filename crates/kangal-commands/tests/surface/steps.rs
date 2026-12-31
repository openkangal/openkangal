// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steps a user takes with surfaces and curves, for the tests of this
//! folder: points, sketches, picks by place, OK, and the results.

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::check::{check_sheet, check_wire};
use kangal_kernel::draw2d::{LineType, Prim, Stroke};
use kangal_kernel::wireframe::length;

pub fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub fn p3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

#[track_caller]
pub fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * (1.0 + b.abs()), "{a} vs {b}");
}

pub fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

pub fn whole_number(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: i64::MIN,
        max: i64::MAX,
    }
}

/// Makes box `key` the one the next pick fills.
pub fn into_box(s: &mut Session, key: &str) {
    s.set_field(
        key,
        FieldValue::Slot {
            filled: Some(Pick::Several(1)),
            active: true,
        },
    );
}

pub fn id_of(s: &Session, name: &str) -> FeatureId {
    let mut all = s.cx.doc.state.features.iter();
    all.find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

/// OK, accepted; the new feature, and nothing selected.
#[track_caller]
pub fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    };
    assert_eq!(s.cx.build.error(id), None);
    s.click_empty();
    id
}

/// OK refused for `why`; the dialog stays open.
#[track_caller]
pub fn refused(s: &mut Session, why: &str) {
    s.ok();
    assert_eq!(s.error, Some(why));
    s.error = None;
}

/// A reference point by coordinates.
pub fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    for (key, value) in [("f_pt_x", p.x), ("f_pt_y", p.y), ("f_pt_z", p.z)] {
        s.set_field(key, FieldValue::Length(value));
    }
    ok(s)
}

/// A sketch of `curves` on the plane named `plane`.
pub fn sketch_on(s: &mut Session, plane: &str, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, plane);
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    id
}

/// An open run of straight lines through `points`.
pub fn run_of_lines(points: &[DVec2]) -> Vec<SketchEntity> {
    let pairs = points.windows(2);
    pairs
        .map(|w| SketchEntity::Line { a: w[0], b: w[1] })
        .collect()
}

/// A surface: the curves of a sketch on `plane` extruded by `length`.
pub fn wall(s: &mut Session, plane: &str, curves: &[SketchEntity], length: f64) -> FeatureId {
    let sketch = sketch_on(s, plane, curves);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(length));
    ok(s)
}

/// Clicks the edge of `feature` that runs through `at`.
#[track_caller]
pub fn click_edge(s: &mut Session, feature: FeatureId, at: DVec3) {
    let solid = &s.cx.build.shape(feature).expect("a result").solid;
    let edge = solid
        .edges
        .iter()
        .position(|e| {
            let t = e.curve.project_in(at, e.t0, e.t1);
            e.curve.eval(t).distance(at) < 1e-6
        })
        .unwrap_or_else(|| panic!("no edge at {at}"));
    s.click_sub(feature, SubRef::Edge(edge), false);
}

/// Clicks the face of `feature` whose surface runs through `at`.
#[track_caller]
pub fn click_face(s: &mut Session, feature: FeatureId, at: DVec3) {
    let solid = &s.cx.build.shape(feature).expect("a result").solid;
    let face = solid
        .faces
        .iter()
        .position(|f| f.surface.eval(f.surface.project(at)).distance(at) < 1e-6)
        .unwrap_or_else(|| panic!("no face at {at}"));
    s.click_sub(feature, SubRef::Face(face), false);
}

/// The surface `feature` made, checked.
pub fn sheet(s: &Session, feature: FeatureId) -> &Solid {
    let solid = &s.cx.build.shape(feature).expect("a result").solid;
    assert_eq!(solid.kind(), Some(BodyKind::Sheet));
    assert_eq!(check_sheet(solid), Ok(()));
    solid
}

/// The curve `feature` made, checked.
pub fn wire(s: &Session, feature: FeatureId) -> &Solid {
    let solid = &s.cx.build.shape(feature).expect("a result").solid;
    assert_eq!(solid.kind(), Some(BodyKind::Wire));
    assert_eq!(check_wire(solid), Ok(()));
    solid
}

pub fn wire_length(s: &Session, feature: FeatureId) -> f64 {
    let edges = wire(s, feature).edges.iter();
    edges.map(|e| length(&e.curve, e.t0, e.t1)).sum()
}

/// How long all straight runs of the kind `line` in a drawing are together.
pub fn drawn_length(strokes: &[Stroke], line: LineType) -> f64 {
    let run = |s: &Stroke| match &s.prim {
        Prim::Line { a, b } => a.distance(*b),
        Prim::Polyline { points, closed } => {
            let last = points.first().filter(|_| *closed);
            let round: Vec<DVec2> = points.iter().chain(last).copied().collect();
            round.windows(2).map(|w| w[0].distance(w[1])).sum()
        }
        _ => 0.0,
    };
    let own = strokes.iter().filter(|s| s.pen.line == line);
    own.map(run).sum()
}

/// Undo takes the last feature away and redo brings it back; saved and
/// opened, the document has the same features and no errors. The opened one.
pub fn round_trip(s: &mut Session, feature: FeatureId) -> Session {
    assert!(s.cx.doc.undo());
    s.rebuild();
    assert!(s.cx.doc.feature(feature).is_none());
    assert!(s.cx.doc.redo());
    s.rebuild();
    saved_and_opened(s)
}

/// [`round_trip`] of a feature that was opened again and changed: undo takes
/// the change back and leaves the feature.
pub fn round_trip_of_edit(s: &mut Session, feature: FeatureId) -> Session {
    let changed = s.cx.doc.state.clone();
    assert!(s.cx.doc.undo());
    s.rebuild();
    assert!(s.cx.doc.feature(feature).is_some());
    assert_ne!(s.cx.doc.state, changed);
    assert!(s.cx.doc.redo());
    s.rebuild();
    assert_eq!(s.cx.doc.state, changed);
    saved_and_opened(s)
}

/// Saved and opened: the same features and no errors. The opened one.
pub fn saved_and_opened(s: &Session) -> Session {
    assert_eq!(s.cx.build.errors, vec![]);
    let mut opened = Session::new();
    assert!(opened.opened(&s.document_text(), None));
    assert_eq!(opened.cx.build.errors, vec![]);
    assert_eq!(opened.cx.doc.state, s.cx.doc.state);
    opened
}
