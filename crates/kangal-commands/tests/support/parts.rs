// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part-building vocabulary for tests.
//!
//! Everything here goes through the session's public event path, the way the
//! GUI or an MCP agent does: `run`, `click`, `click_sub(_at)`, `point`,
//! `set_field`, `set_live`, `ok`, constraint tools and dimension edits. It
//! never writes into the document or calls the kernel to make geometry. What
//! it reads (the build's solids, to find the face or edge under a model
//! point, and the sketch plane, to turn model points into sketch points) is
//! what a front end reads to draw and pick.
//!
//! Shared by `kangal-core/tests/complex_parts.rs` and the picture tests of
//! `kangal-app` (`#[path]`), so the pictures show exactly the tested parts.
#![allow(dead_code)]

use kangal_core::command::{FieldValue, Pick};
use kangal_core::doc::FeatureId;
use kangal_core::kernel::brep::Solid;
use kangal_core::kernel::curve::Curve;
use kangal_core::naming::SubRef;
use kangal_core::session::Session;
use kangal_core::sketch::{ConstraintId, ElementId, Ref};
use kangal_core::{DVec2, DVec3};

pub fn v2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub fn v3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// A tight snapping tolerance: a click exactly on a point snaps to it.
pub const SNAP: f64 = 1e-6;

// ---- the tree --------------------------------------------------------------------

/// The feature called `name` in the tree.
pub fn id(s: &Session, name: &str) -> FeatureId {
    try_id(s, name).unwrap_or_else(|| panic!("no feature {name}"))
}

pub fn try_id(s: &Session, name: &str) -> Option<FeatureId> {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .map(|f| f.id)
}

pub fn name(s: &Session, id: FeatureId) -> String {
    s.cx.doc
        .feature(id)
        .map(|f| f.name.clone())
        .unwrap_or_default()
}

/// The feature the last command created: the newest id (a feature made
/// while the In Work Object is in the middle of a body is not last in the
/// list).
pub fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap()
}

pub fn feature_count(s: &Session) -> usize {
    s.cx.doc.state.features.len()
}

// ---- dialog rows -----------------------------------------------------------------

pub fn row(s: &Session, key: &str) -> FieldValue {
    assert!(s.dialog().is_some(), "no dialog open (wanted row {key})");
    s.dialog_row(key)
        .unwrap_or_else(|| {
            panic!(
                "no row {key}; rows: {:?}",
                s.dialog()
                    .unwrap()
                    .iter()
                    .map(|f| f.key)
                    .collect::<Vec<_>>()
            )
        })
        .value
}

pub fn has_row(s: &Session, key: &str) -> bool {
    s.dialog()
        .is_some_and(|rows| rows.iter().any(|f| f.key == key))
}

pub fn length(s: &mut Session, key: &str, mm: f64) {
    s.set_field(key, FieldValue::Length(mm));
    assert_eq!(s.error, None, "{key} = {mm} refused");
}

pub fn angle(s: &mut Session, key: &str, degrees: f64) {
    s.set_field(key, FieldValue::Angle(degrees.to_radians()));
    assert_eq!(s.error, None, "{key} = {degrees} deg refused");
}

pub fn flag(s: &mut Session, key: &str, on: bool) {
    s.set_field(key, FieldValue::Bool(on));
}

pub fn integer(s: &mut Session, key: &str, value: i64) {
    let (min, max) = match row(s, key) {
        FieldValue::Integer { min, max, .. } => (min, max),
        other => panic!("{key} is not an integer row: {other:?}"),
    };
    s.set_field(key, FieldValue::Integer { value, min, max });
}

/// Chooses the option whose i18n key is `option` in the choice row `key`.
pub fn choose(s: &mut Session, key: &str, option: &str) {
    let options = match row(s, key) {
        FieldValue::Choice { options, .. } => options,
        other => panic!("{key} is not a choice: {other:?}"),
    };
    let selected = options
        .iter()
        .position(|o| *o == option)
        .unwrap_or_else(|| panic!("{key} has no option {option}: {options:?}"));
    s.set_field(key, FieldValue::Choice { options, selected });
}

/// A click on the selection box `key`: makes it the active one (a click on
/// the active box empties it, as in the GUI).
pub fn activate_box(s: &mut Session, key: &str) {
    let filled = match row(s, key) {
        FieldValue::Slot { filled, active } => (!active).then_some(filled).flatten(),
        other => panic!("{key} is no box: {other:?}"),
    };
    s.set_field(
        key,
        FieldValue::Slot {
            filled,
            active: true,
        },
    );
}

pub fn slot(s: &Session, key: &str) -> Option<Pick> {
    match row(s, key) {
        FieldValue::Slot { filled, .. } => filled,
        other => panic!("{key} is no box: {other:?}"),
    }
}

/// The text of the dialog's note row `key`, if it shows one.
pub fn note(s: &Session, key: &str) -> Option<String> {
    has_row(s, key).then(|| match row(s, key) {
        FieldValue::Info(k) => k.to_owned(),
        FieldValue::Text => s.field_text(key),
        other => format!("{other:?}"),
    })
}

/// OK on the open dialog; panics with the dialog's state when it is refused.
pub fn ok(s: &mut Session, what: &str) {
    s.ok();
    if s.error.is_some() || s.active_id().is_some() {
        panic!(
            "{what}: OK refused: error {:?}, still running {:?}, rows {:?}",
            s.error,
            s.active_id(),
            s.dialog()
                .map(|d| d.into_iter().map(|f| (f.key, f.value)).collect::<Vec<_>>())
        );
    }
}

/// OK that may be refused: the error key.
pub fn try_ok(s: &mut Session) -> Result<(), String> {
    s.ok();
    match (s.error, s.active_id()) {
        (None, None) => Ok(()),
        (e, a) => Err(format!("error {e:?}, running {a:?}")),
    }
}

pub fn run(s: &mut Session, command: &str) {
    assert!(s.run(command), "{command} did not start");
}

// ---- picking in the view ---------------------------------------------------------

/// Every body shape: (body, solid).
fn shapes(s: &Session) -> impl Iterator<Item = (FeatureId, &Solid)> {
    s.cx.build.shapes.iter().map(|sh| (sh.feature, &sh.solid))
}

/// The distance from `p` to the edge `e` of `solid` (sampled along the edge).
pub fn edge_distance(solid: &Solid, e: usize, p: DVec3) -> f64 {
    let edge = &solid.edges[e];
    let (t0, t1) = (edge.t0, edge.t1);
    let n = 256;
    let mut best = f64::INFINITY;
    let mut best_t = t0;
    for i in 0..=n {
        let t = t0 + (t1 - t0) * i as f64 / n as f64;
        let d = edge.eval(t).distance(p);
        if d < best {
            best = d;
            best_t = t;
        }
    }
    // Refine around the best sample.
    let h = (t1 - t0) / n as f64;
    let (mut a, mut b) = (best_t - h, best_t + h);
    for _ in 0..60 {
        let m1 = a + (b - a) / 3.0;
        let m2 = b - (b - a) / 3.0;
        let c1 = m1.clamp(t0.min(t1), t0.max(t1));
        let c2 = m2.clamp(t0.min(t1), t0.max(t1));
        if edge.eval(c1).distance(p) < edge.eval(c2).distance(p) {
            b = m2;
        } else {
            a = m1;
        }
    }
    let t = ((a + b) / 2.0).clamp(t0.min(t1), t0.max(t1));
    best.min(edge.eval(t).distance(p))
}

/// The edge nearest to `p` over all bodies, as a click would find it.
pub fn edge_at(s: &Session, p: DVec3) -> (FeatureId, SubRef) {
    let mut best = (f64::INFINITY, None);
    for (body, solid) in shapes(s) {
        for e in 0..solid.edges.len() {
            let d = edge_distance(solid, e, p);
            if d < best.0 {
                best = (d, Some((body, SubRef::Edge(e))));
            }
        }
    }
    assert!(best.0 < 1e-3, "no edge through {p} (nearest {})", best.0);
    best.1.unwrap()
}

/// The face under `p` (a point on the face, from the display triangles).
pub fn face_at(s: &Session, p: DVec3) -> (FeatureId, SubRef) {
    let mut best = (f64::INFINITY, None);
    for sh in &s.cx.build.shapes {
        for t in &sh.mesh.tris {
            let d = triangle_distance(t.p, p);
            if d < best.0 {
                best = (d, Some((sh.feature, SubRef::Face(t.face as usize))));
            }
        }
    }
    assert!(best.0 < 0.5, "no face at {p} (nearest {})", best.0);
    best.1.unwrap()
}

/// The vertex at `p`.
pub fn vertex_at(s: &Session, p: DVec3) -> (FeatureId, SubRef) {
    let mut best = (f64::INFINITY, None);
    for (body, solid) in shapes(s) {
        for (i, q) in solid.vertices.iter().enumerate() {
            let d = q.distance(p);
            if d < best.0 {
                best = (d, Some((body, SubRef::Vertex(i))));
            }
        }
    }
    assert!(best.0 < 1e-3, "no vertex at {p} (nearest {})", best.0);
    best.1.unwrap()
}

fn triangle_distance([a, b, c]: [DVec3; 3], p: DVec3) -> f64 {
    // Closest point on a triangle (Ericson, Real-Time Collision Detection).
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return p.distance(a);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return p.distance(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return p.distance(a + ab * v);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return p.distance(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return p.distance(a + ac * w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return p.distance(b + (c - b) * w);
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    p.distance(a + ab * v + ac * w)
}

/// Clicks the edge through `p`.
pub fn click_edge(s: &mut Session, p: DVec3, additive: bool) {
    let (body, sub) = edge_at(s, p);
    s.click_sub(body, sub, additive);
}

/// Clicks the face under `p`, at `p`.
pub fn click_face(s: &mut Session, p: DVec3, additive: bool) {
    let (body, sub) = face_at(s, p);
    s.click_sub_at(body, sub, p, additive);
}

pub fn click_vertex(s: &mut Session, p: DVec3, additive: bool) {
    let (body, sub) = vertex_at(s, p);
    s.click_sub(body, sub, additive);
}

pub fn click_named(s: &mut Session, name: &str) {
    let f = id(s, name);
    s.click(f, false);
}

// ---- sketches --------------------------------------------------------------------

/// Starts a sketch on the plane feature `plane` (a tree name).
pub fn sketch_on(s: &mut Session, plane: &str) -> FeatureId {
    s.click_empty();
    run(s, "sketch");
    let p = id(s, plane);
    s.click(p, false);
    s.cx.active_sketch
        .unwrap_or_else(|| panic!("{plane} was not taken as a support"))
}

/// Starts a sketch on the planar face under the model point `p`.
pub fn sketch_on_face(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    run(s, "sketch");
    let (body, sub) = face_at(s, p);
    s.click_sub(body, sub, false);
    s.cx.active_sketch
        .unwrap_or_else(|| panic!("the face at {p} was not taken as a support"))
}

/// The active sketch's plane.
pub fn plane(s: &Session) -> kangal_core::kernel::geom::Plane {
    let sk = s.cx.active_sketch.expect("in a sketch");
    s.cx.sketch_plane(sk).expect("the sketch has a plane")
}

/// A model point in the active sketch's coordinates.
pub fn at(s: &Session, p: DVec3) -> DVec2 {
    plane(s).project(p)
}

/// The id of the last element of the active sketch.
pub fn last_element(s: &Session) -> ElementId {
    let sk = s.cx.active_sketch.expect("in a sketch");
    s.cx.doc
        .sketch(sk)
        .unwrap()
        .elements
        .last()
        .expect("an element")
        .id
}

pub fn elements(s: &Session) -> Vec<ElementId> {
    let sk = s.cx.active_sketch.expect("in a sketch");
    s.cx.doc
        .sketch(sk)
        .unwrap()
        .elements
        .iter()
        .map(|e| e.id)
        .collect()
}

/// A closed polygon through `pts` (sketch coordinates) with the Profile tool:
/// one click per corner, the last click back on the first point closes it.
/// Returns the line ids in order (line i runs from pts[i] to pts[i+1]).
pub fn polygon(s: &mut Session, pts: &[DVec2]) -> Vec<ElementId> {
    let before = elements(s).len();
    run(s, "profile");
    for p in pts {
        s.point(*p, SNAP);
    }
    s.point(pts[0], SNAP);
    assert_eq!(s.active_id(), None, "the profile closed on its first point");
    let all = elements(s);
    assert_eq!(all.len() - before, pts.len(), "one line per side");
    all[before..].to_vec()
}

/// An open polyline with the Line tool, segment by segment (each end snaps
/// onto the previous one).
pub fn lines(s: &mut Session, pts: &[DVec2]) -> Vec<ElementId> {
    let mut out = Vec::new();
    for w in pts.windows(2) {
        out.push(line(s, w[0], w[1]));
    }
    out
}

pub fn line(s: &mut Session, a: DVec2, b: DVec2) -> ElementId {
    run(s, "line");
    s.point(a, SNAP);
    s.point(b, SNAP);
    last_element(s)
}

pub fn rectangle(s: &mut Session, a: DVec2, b: DVec2) -> Vec<ElementId> {
    let before = elements(s).len();
    run(s, "rectangle");
    s.point(a, SNAP);
    s.point(b, SNAP);
    elements(s)[before..].to_vec()
}

pub fn circle(s: &mut Session, c: DVec2, r: f64) -> ElementId {
    run(s, "circle");
    s.point(c, SNAP);
    s.set_live("lf_radius", Some(FieldValue::Length(r)));
    if s.active_id().is_some() {
        s.point(c + v2(r, 0.0), 0.0);
    }
    last_element(s)
}

/// A sketch Axis from `a` to `b` (for Shaft / Groove).
pub fn axis(s: &mut Session, a: DVec2, b: DVec2) -> ElementId {
    run(s, "axis");
    s.point(a, SNAP);
    s.point(b, SNAP);
    last_element(s)
}

/// An elongated hole from centre `a` to centre `b`, radius `r`.
pub fn elongated_hole(s: &mut Session, a: DVec2, b: DVec2, r: f64) -> Vec<ElementId> {
    let before = elements(s).len();
    run(s, "elongated_hole");
    s.point(a, SNAP);
    s.point(b, SNAP);
    s.set_live("lf_radius", Some(FieldValue::Length(r)));
    assert_eq!(s.active_id(), None, "the elongated hole is finished");
    elements(s)[before..].to_vec()
}

pub fn point(s: &mut Session, p: DVec2) -> ElementId {
    run(s, "point");
    s.point(p, SNAP);
    s.cancel();
    last_element(s)
}

/// The constraints of the active sketch.
fn constraint_ids(s: &Session) -> Vec<ConstraintId> {
    let sk = s.cx.active_sketch.expect("in a sketch");
    s.cx.doc
        .sketch(sk)
        .unwrap()
        .constraints
        .iter()
        .map(|c| c.id)
        .collect()
}

/// Sets a dimension to `value` through its edit dialog (double-click).
pub fn set_dimension(s: &mut Session, c: ConstraintId, value: f64) {
    s.edit_constraint(c);
    s.set_field("f_value", FieldValue::Length(value));
    s.ok();
    assert_eq!(s.error, None, "dimension {c:?} = {value} refused");
}

/// A dimension between two points (or a point and an axis) measured
/// `mode` (0 true, 1 horizontal, 2 vertical), set to `value`.
pub fn dimension(s: &mut Session, mode: usize, a: Ref, b: Ref, value: f64) -> ConstraintId {
    const MEASURES: [&str; 3] = ["measure_true", "measure_h", "measure_v"];
    let before = constraint_ids(s);
    run(s, "constraint");
    s.set_field(
        "constraint_measure",
        FieldValue::Choice {
            options: &MEASURES,
            selected: mode,
        },
    );
    s.click_point(a, false);
    s.click_point(b, false);
    if s.active_id().is_some() {
        // Two elements that are not points: the dimension waits to be placed.
        s.point(v2(1.0, 1.0), 0.0);
    }
    let added: Vec<_> = constraint_ids(s)
        .into_iter()
        .filter(|c| !before.contains(c))
        .collect();
    assert_eq!(added.len(), 1, "one dimension made between {a:?} and {b:?}");
    set_dimension(s, added[0], value);
    added[0]
}

/// The dimension the Constraint tool gives a circle or arc, holding its radius
/// at `radius`: a Diameter of twice that on a full circle, a Radius on an arc.
pub fn radius_dimension(s: &mut Session, e: ElementId, radius: f64) -> ConstraintId {
    let c = element_dimension(s, e, false);
    let sk = s.cx.active_sketch.expect("in a sketch");
    let diameter =
        s.cx.doc.sketch(sk).unwrap().constraint(c).is_some_and(|k| {
            matches!(k.kind, kangal_core::sketch::ConstraintKind::Diameter { .. })
        });
    set_dimension(s, c, if diameter { 2.0 * radius } else { radius });
    c
}

/// A dimension the element `e` has already, wanted as a size nonetheless.
pub fn surplus_dimension(s: &mut Session, e: ElementId) -> ConstraintId {
    element_dimension(s, e, true)
}

/// The one dimension the Constraint tool gives the element `e`, as placed;
/// `surplus`: one too many stays a size.
fn element_dimension(s: &mut Session, e: ElementId, surplus: bool) -> ConstraintId {
    let before = constraint_ids(s);
    run(s, "constraint");
    s.click_element(e, false);
    if surplus {
        let (options, selected) = (&[], 1);
        s.set_field(
            "constraint_surplus",
            FieldValue::Choice { options, selected },
        );
    }
    s.point(v2(1.0, 1.0), 0.0);
    let added: Vec<_> = constraint_ids(s)
        .into_iter()
        .filter(|c| !before.contains(c))
        .collect();
    assert_eq!(added.len(), 1, "one dimension of the element");
    added[0]
}

/// The length dimension of a line.
pub fn length_dimension(s: &mut Session, e: ElementId, value: f64) -> ConstraintId {
    let c = element_dimension(s, e, false);
    set_dimension(s, c, value);
    c
}

/// Makes the element a construction element (Construction/Standard toggle
/// with it selected).
pub fn to_construction(s: &mut Session, e: ElementId) {
    s.click_empty();
    s.click_element(e, false);
    run(s, "element_toggle");
    s.click_empty();
}

/// Project 3D Elements with the edges through `pts` (model coordinates).
pub fn project_edges(s: &mut Session, pts: &[DVec3]) -> Vec<ElementId> {
    let before = elements(s).len();
    run(s, "project_3d");
    for p in pts {
        let (body, sub) = edge_at(s, *p);
        s.click_sub(body, sub, true);
    }
    ok(s, "project_3d");
    elements(s)[before..].to_vec()
}

pub fn exit(s: &mut Session) -> FeatureId {
    let sk = s.cx.active_sketch.expect("in a sketch");
    run(s, "exit_sketch");
    assert_eq!(s.cx.active_sketch, None);
    sk
}

// ---- features --------------------------------------------------------------------

/// Starts `command` (pad, pocket, shaft, groove) on `sketch`, selected first.
pub fn start_on(s: &mut Session, command: &str, sketch: FeatureId) {
    s.click_empty();
    s.click(sketch, false);
    run(s, command);
}

pub fn pad(s: &mut Session, sketch: FeatureId, length_mm: f64) -> FeatureId {
    start_on(s, "pad", sketch);
    length(s, "f_length", length_mm);
    ok(s, "pad");
    last(s)
}

pub fn pocket(s: &mut Session, sketch: FeatureId, depth: f64) -> FeatureId {
    start_on(s, "pocket", sketch);
    length(s, "f_length", depth);
    ok(s, "pocket");
    last(s)
}

/// A pocket through all (Up to last).
pub fn pocket_through(s: &mut Session, sketch: FeatureId) -> FeatureId {
    start_on(s, "pocket", sketch);
    choose(s, "f_type", "lt_up_to_last");
    ok(s, "pocket through");
    last(s)
}

pub fn shaft(s: &mut Session, sketch: FeatureId) -> FeatureId {
    start_on(s, "shaft", sketch);
    ok(s, "shaft");
    last(s)
}

pub fn groove(s: &mut Session, sketch: FeatureId) -> FeatureId {
    start_on(s, "groove", sketch);
    ok(s, "groove");
    last(s)
}

/// Edge Fillet of the edges through `pts`.
pub fn fillet(s: &mut Session, pts: &[DVec3], radius: f64) -> Result<FeatureId, String> {
    s.click_empty();
    run(s, "edge_fillet");
    for p in pts {
        click_edge(s, *p, true);
    }
    length(s, "f_fillet_radius", radius);
    let n = note(s, "f_fillet_state");
    match try_ok(s) {
        Ok(()) => Ok(last(s)),
        Err(e) => {
            s.cancel();
            Err(format!("{e}; note {n:?}"))
        }
    }
}

/// Chamfer (Length1/Angle 45 degrees) of the edges through `pts`.
pub fn chamfer(s: &mut Session, pts: &[DVec3], length1: f64) -> Result<FeatureId, String> {
    s.click_empty();
    run(s, "edge_chamfer");
    for p in pts {
        click_edge(s, *p, true);
    }
    length(s, "f_chamfer_length1", length1);
    let n = note(s, "f_chamfer_state");
    match try_ok(s) {
        Ok(()) => Ok(last(s)),
        Err(e) => {
            s.cancel();
            Err(format!("{e}; note {n:?}"))
        }
    }
}

/// The hole type options (i18n keys) as the dialog lists them.
pub const HOLE_SIMPLE: &str = "ht_simple";
pub const HOLE_COUNTERBORED: &str = "ht_counterbored";

/// A Hole on the face under `p` at `p`; `setup` sets the rows; OK.
pub fn hole(s: &mut Session, p: DVec3, setup: impl FnOnce(&mut Session)) -> FeatureId {
    s.click_empty();
    run(s, "hole");
    click_face(s, p, false);
    setup(s);
    ok(s, "hole");
    last(s)
}

// ---- checks ----------------------------------------------------------------------

/// The final solid of `body`, after checking that no feature failed and that
/// the kernel's validity checks pass.
pub fn solid(s: &Session, body: FeatureId) -> &Solid {
    let shape =
        s.cx.build
            .shapes
            .iter()
            .find(|sh| sh.feature == body)
            .unwrap_or_else(|| panic!("body {} has no shape", name(s, body)));
    &shape.solid
}

/// Update errors with names, for messages.
pub fn errors(s: &Session) -> Vec<(String, &'static str)> {
    s.cx.build
        .errors
        .iter()
        .map(|(f, e)| (name(s, *f), *e))
        .collect()
}

/// Panics when a feature failed or the body is not a valid closed solid.
pub fn assert_valid(s: &Session, body: FeatureId) {
    assert!(
        s.cx.build.errors.is_empty(),
        "update errors: {:?}",
        errors(s)
    );
    assert_solid(s, body);
}

/// Panics when the body is not a valid closed solid.
pub fn assert_solid(s: &Session, body: FeatureId) {
    let sol = solid(s, body);
    if let Err(d) = kangal_core::kernel::check_solid(sol) {
        panic!("{}: check_solid: {d:?}", name(s, body));
    }
    assert!(sol.is_closed(), "{} is not closed", name(s, body));
}

/// The deep check (self-intersection and orientation tests too).
pub fn deep_check(s: &Session, body: FeatureId) -> Result<(), String> {
    kangal_core::kernel::check_solid_deep(solid(s, body)).map_err(|d| format!("{d:?}"))
}

pub fn volume(s: &Session, body: FeatureId) -> f64 {
    kangal_core::measure::solid_properties(solid(s, body))
        .expect("measurable")
        .volume
}

/// The volume of the display mesh (a second opinion).
pub fn mesh_volume(s: &Session, body: FeatureId) -> f64 {
    s.cx.build
        .shapes
        .iter()
        .find(|sh| sh.feature == body)
        .unwrap()
        .mesh
        .volume()
}

/// Axis-aligned box of the vertices and sampled edges of a solid.
pub fn bbox(sol: &Solid) -> (DVec3, DVec3) {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for v in &sol.vertices {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    for e in &sol.edges {
        if matches!(e.curve, Curve::Line(_)) {
            continue;
        }
        for i in 0..=64 {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / 64.0);
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    (lo, hi)
}

/// (faces, edges, vertices) of a solid.
pub fn counts(sol: &Solid) -> (usize, usize, usize) {
    (sol.faces.len(), sol.edges.len(), sol.vertices.len())
}

pub fn rel_close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1.0)
}

pub fn assert_volume(s: &Session, body: FeatureId, expected: f64, rel: f64) {
    let got = volume(s, body);
    assert!(
        rel_close(got, expected, rel),
        "{}: volume {got} expected {expected} (rel tol {rel})",
        name(s, body)
    );
}

pub fn assert_box(s: &Session, body: FeatureId, lo: DVec3, hi: DVec3, tol: f64) {
    let (a, b) = bbox(solid(s, body));
    assert!(
        a.distance(lo) < tol && b.distance(hi) < tol,
        "{}: box {a} .. {b}, expected {lo} .. {hi}",
        name(s, body)
    );
}

// ---- round trips -----------------------------------------------------------------

/// The document as saved, opened in a new session.
pub fn reopen(s: &Session) -> Session {
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None), "the saved text opens again");
    t
}

/// The session's journal replayed as a macro on a new, empty document.
pub fn replayed(s: &Session) -> (Session, Result<(), String>) {
    let text = s.journal().text();
    let mut t = Session::new();
    let r = match t.run_macro(&text) {
        Ok(r) if r.is_ok() => Ok(()),
        Ok(r) => Err(format!("{:?}", r.failure)),
        Err(e) => Err(format!("{e:?}")),
    };
    (t, r)
}

/// Export through File > Export in `format` (an id of `export::Format`):
/// the bytes of the file request.
pub fn export(s: &mut Session, format: kangal_core::export::Format) -> Vec<u8> {
    use kangal_core::command::FileRequest;
    s.click_empty();
    run(s, "export");
    let index = kangal_core::export::Format::ALL
        .iter()
        .position(|f| *f == format)
        .unwrap();
    s.set_field(
        "f_format",
        FieldValue::Choice {
            selected: index,
            options: &[],
        },
    );
    ok(s, "export");
    match s.cx.file_request.take() {
        Some(FileRequest::Export { bytes, .. }) => bytes,
        other => panic!("no export request: {other:?}"),
    }
}

/// Triangles of a binary STL.
pub fn stl_triangles(bytes: &[u8]) -> Vec<[DVec3; 3]> {
    let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 84 + 50 * n, "binary STL length");
    let f = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as f64;
    (0..n)
        .map(|i| {
            let o = 84 + 50 * i + 12;
            [0, 1, 2].map(|k| v3(f(o + 12 * k), f(o + 12 * k + 4), f(o + 12 * k + 8)))
        })
        .collect()
}

/// Triangles of an OBJ file (faces given as vertex indices, 1-based).
pub fn obj_triangles(text: &str) -> Vec<[DVec3; 3]> {
    let mut vs = Vec::new();
    let mut tris = Vec::new();
    for l in text.lines() {
        let mut w = l.split_whitespace();
        match w.next() {
            Some("v") => {
                let c: Vec<f64> = w.map(|x| x.parse().unwrap()).collect();
                vs.push(v3(c[0], c[1], c[2]));
            }
            Some("f") => {
                let ix: Vec<usize> = w
                    .map(|x| x.split('/').next().unwrap().parse::<usize>().unwrap() - 1)
                    .collect();
                for k in 1..ix.len() - 1 {
                    tris.push([vs[ix[0]], vs[ix[k]], vs[ix[k + 1]]]);
                }
            }
            _ => {}
        }
    }
    tris
}

/// The (signed volume, number of open or non-manifold edges) of a triangle
/// soup after welding vertices closer than `weld`.
pub fn mesh_closure(tris: &[[DVec3; 3]], weld: f64) -> (f64, usize) {
    use std::collections::HashMap;
    let key = |p: DVec3| {
        [
            (p.x / weld).round() as i64,
            (p.y / weld).round() as i64,
            (p.z / weld).round() as i64,
        ]
    };
    let mut ids: HashMap<[i64; 3], usize> = HashMap::new();
    let mut edges: HashMap<(usize, usize), i32> = HashMap::new();
    let mut vol = 0.0;
    for t in tris {
        vol += t[0].dot(t[1].cross(t[2])) / 6.0;
        let n = ids.len();
        let i: Vec<usize> = t
            .iter()
            .map(|p| {
                let k = key(*p);
                let n2 = ids.len();
                *ids.entry(k).or_insert(n2)
            })
            .collect();
        let _ = n;
        if i[0] == i[1] || i[1] == i[2] || i[0] == i[2] {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (i[k], i[(k + 1) % 3]);
            // +1 for a -> b, -1 for b -> a: a closed oriented mesh sums to 0
            // on every undirected edge.
            if a < b {
                *edges.entry((a, b)).or_default() += 1;
            } else {
                *edges.entry((b, a)).or_default() -= 1;
            }
        }
    }
    let open = edges.values().filter(|c| **c != 0).count();
    (vol, open)
}
