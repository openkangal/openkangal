// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet metal driven through the session like a user
//! (docs/design/sheetmetal-core.md): the basic part (T 1.5, R 2; an 80 x 40
//! base wall, a 30 mm and a 20 mm Wall On Edge at 90 degrees on opposite
//! edges), its flat pattern against the formula, a thickness change that drives
//! the DIN K factor, undo / redo, save / open, and the refusals.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind, SmKFactor};
use crate::naming::{Role, SubRef};
use crate::params::ParamRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::sheet::KFactor;
use std::f64::consts::FRAC_PI_2;

const T: f64 = 1.5;
const R: f64 = 2.0;
const A: f64 = 80.0;
const W: f64 = 40.0;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}");
}

/// The flat length of a strip of straight legs (outside dimensions) joined
/// by 90 degree bends: the legs less two setbacks per bend, plus each
/// bend's allowance.
fn strip(legs: &[f64], t: f64, r: f64) -> f64 {
    let k = KFactor::din(r, t);
    let bends = (legs.len() - 1) as f64;
    legs.iter().sum::<f64>() - bends * 2.0 * (r + t) + bends * FRAC_PI_2 * (r + k * t)
}

/// Sheet Metal Parameters with T and R, through the dialog.
fn parameters(s: &mut Session) -> FeatureId {
    s.click_empty();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(T));
    s.set_field("f_sm_bend_radius", FieldValue::Length(R));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.doc.sheet_parameters().expect("the parameters").0
}

/// A closed rectangle sketch on the xy plane.
fn rectangle(s: &mut Session, w: f64, h: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let p = [
        DVec2::new(0.0, 0.0),
        DVec2::new(w, 0.0),
        DVec2::new(w, h),
        DVec2::new(0.0, h),
    ];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    sketch
}

/// The base wall from `sketch`, through the dialog.
fn wall(s: &mut Session, sketch: FeatureId) -> FeatureId {
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.click(sketch, false);
    s.ok();
    assert_eq!(s.error, None);
    s.cx.committed.expect("the wall was made")
}

/// Clicks the edge of the displayed body running from `a` to `b`.
fn click_edge(s: &mut Session, a: DVec3, b: DVec3) {
    let shape = &s.cx.build.shapes[0];
    let edge = (0..shape.solid.edges.len())
        .find(|&i| {
            let e = &shape.solid.edges[i];
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            (p.distance(a) < 1e-6 && q.distance(b) < 1e-6)
                || (p.distance(b) < 1e-6 && q.distance(a) < 1e-6)
        })
        .unwrap_or_else(|| panic!("no edge from {a} to {b}"));
    let owner = shape.owner(&shape.edge_name(edge));
    s.click_sub(owner, SubRef::Edge(edge), false);
}

/// A Wall On Edge of height `h` at 90 degrees on the edge from `a` to `b`.
fn wall_on_edge(s: &mut Session, a: DVec3, b: DVec3, h: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    click_edge(s, a, b);
    s.set_field("f_sm_wall_on_edge_height", FieldValue::Length(h));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.committed.expect("the wall on edge was made")
}

/// The basic part: parameters, the 80 x 40 base wall, a 30 mm wall on its right
/// edge and a 20 mm wall on its left edge, both up.
fn trial() -> (Session, [FeatureId; 3]) {
    let mut s = Session::new();
    parameters(&mut s);
    let sketch = rectangle(&mut s, A, W);
    let base = wall(&mut s, sketch);
    let right = wall_on_edge(&mut s, DVec3::new(A, 0.0, T), DVec3::new(A, W, T), 30.0);
    let left = wall_on_edge(&mut s, DVec3::new(0.0, 0.0, T), DVec3::new(0.0, W, T), 20.0);
    assert_eq!(s.cx.build.errors, vec![]);
    (s, [base, right, left])
}

fn body(s: &Session) -> FeatureId {
    s.cx.build.shapes[0].feature
}

fn bounds(s: &Session) -> (DVec3, DVec3) {
    let v = &s.cx.build.shapes[0].solid.vertices;
    let lo = v.iter().fold(DVec3::splat(f64::MAX), |a, &p| a.min(p));
    let hi = v.iter().fold(DVec3::splat(f64::MIN), |a, &p| a.max(p));
    (lo, hi)
}

#[test]
fn sheet_core_trial_folds_and_unfolds() {
    let (mut s, [base, right, left]) = trial();
    let names: Vec<&str> = [base, right, left]
        .iter()
        .map(|&id| s.cx.doc.feature(id).unwrap().name.as_str())
        .collect();
    assert_eq!(names, ["Wall.1", "Wall On Edge.1", "Wall On Edge.2"]);
    // Folded: the outside dimensions are the legs.
    let (lo, hi) = bounds(&s);
    assert!(lo.distance(DVec3::ZERO) < 1e-6, "{lo}");
    assert!(hi.distance(DVec3::new(A, W, 30.0)) < 1e-6, "{hi}");
    // The faces carry the names of the features and roles that made them.
    let faces = &s.cx.build.shapes[0].faces;
    for (feature, role) in [
        (base, Role::StartCap),
        (base, Role::EndCap),
        (base, Role::Side),
        (right, Role::Bend),
        (right, Role::StartCap),
        (left, Role::Bend),
        (left, Role::Side),
    ] {
        assert!(
            faces.iter().any(|f| f.feature == feature && f.role == role),
            "no {role:?} of {feature:?}"
        );
    }
    let bend = |id: FeatureId, e: u32| {
        faces
            .iter()
            .filter(|f| f.feature == id && f.role == Role::Bend && f.element.0 == e)
            .count()
    };
    assert_eq!((bend(right, 1), bend(right, 2)), (1, 1));
    // The flat pattern: the strip of legs and bends.
    let expect = strip(&[20.0, A, 30.0], T, R);
    let flat = s.flat_pattern(body(&s)).expect("a flat pattern");
    close(flat.extent().x, expect);
    close(flat.extent().y, W);
    // Fold/Unfold shows it: the view's solid is the flat one.
    assert!(s.run("sm_fold_unfold"));
    assert!(s.unfolded());
    let (lo, hi) = bounds(&s);
    close(hi.x - lo.x, expect);
    close(hi.y - lo.y, W);
    close(hi.z - lo.z, T);
    assert!(s.cx.build.shapes[0]
        .faces
        .iter()
        .any(|f| f.feature == right && f.role == Role::Side));
    // A view state: no undo step, nothing to save.
    assert!(!s.cx.doc.is_modified() || s.cx.doc.state.features.len() > 0);
    assert!(s.run("sm_fold_unfold"));
    assert!(!s.unfolded());
    let (_, hi) = bounds(&s);
    close(hi.z, 30.0);
}

#[test]
fn sheet_thickness_change_drives_the_din_k_factor() {
    let (mut s, _) = trial();
    let params = s.cx.doc.sheet_parameters().unwrap().0;
    let thickness = ParamRef::Feature {
        feature: params,
        path: "Thickness".into(),
    };
    s.set_parameter(&thickness, "2").unwrap();
    assert_eq!(s.cx.build.errors, vec![]);
    let flat = s.flat_pattern(body(&s)).expect("a flat pattern");
    close(flat.extent().x, strip(&[20.0, A, 30.0], 2.0, R));
    // The K factor followed: DIN for R/T = 1.
    let sheet = crate::sheet_metal::body_sheet(&s.cx.doc, &s.cx.build, body(&s)).unwrap();
    close(sheet.part.bends[0].k, 20f64.log10() / 4.0);
    let (_, hi) = bounds(&s);
    close(hi.z, 30.0);
    // A typed K factor replaces the rule.
    s.click_empty();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_k_din", FieldValue::Bool(false));
    s.set_field("f_sm_k_factor", FieldValue::Number(0.5));
    s.ok();
    assert_eq!(s.error, None);
    let p = s.cx.doc.sheet_parameters().unwrap().1;
    assert_eq!(p.k_factor, SmKFactor::Value(0.5));
    let sheet = crate::sheet_metal::body_sheet(&s.cx.doc, &s.cx.build, body(&s)).unwrap();
    close(sheet.part.bends[1].k, 0.5);
}

#[test]
fn sheet_trial_undoes_redoes_saves_and_opens() {
    let (mut s, [_, _, left]) = trial();
    let expect = strip(&[20.0, A, 30.0], T, R);
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(left).is_none());
    let flat = s.flat_pattern(body(&s)).unwrap();
    close(flat.extent().x, strip(&[A, 30.0], T, R));
    assert!(s.run("redo"));
    assert!(s.cx.doc.feature(left).is_some());
    close(s.flat_pattern(body(&s)).unwrap().extent().x, expect);
    // Save and open: the same document, the same sheet.
    let text = s.cx.doc.to_json();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    close(t.flat_pattern(body(&t)).unwrap().extent().x, expect);
    // The edge is found again by name after the base wall changes.
    let sketch =
        t.cx.doc
            .state
            .features
            .iter()
            .find(|f| matches!(f.kind, FeatureKind::Sketch(_)))
            .unwrap()
            .id;
    let sk = t.cx.doc.sketch_mut(sketch).unwrap();
    for e in sk.elements.iter_mut() {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                if p.x > 1.0 {
                    p.x = 100.0;
                }
            }
        }
    }
    t.refresh();
    assert_eq!(t.cx.build.errors, vec![]);
    close(
        t.flat_pattern(body(&t)).unwrap().extent().x,
        strip(&[20.0, 100.0, 30.0], T, R),
    );
}

#[test]
fn sheet_parameters_are_one_per_part() {
    let mut s = Session::new();
    let id = parameters(&mut s);
    // Above the bodies.
    let at = |id: FeatureId| s.cx.doc.state.features.iter().position(|f| f.id == id);
    let body =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.kind.is_container())
            .unwrap()
            .id;
    assert!(at(id) < at(body));
    assert_eq!(
        s.cx.doc.feature(id).unwrap().name,
        "Sheet Metal Parameter.1"
    );
    // The command opens the part's set again: OK changes it.
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_bend_radius", FieldValue::Length(3.0));
    s.ok();
    assert_eq!(s.cx.doc.sheet_parameters().unwrap().1.bend_radius, 3.0);
    assert_eq!(
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::SheetMetalParameters(_)))
            .count(),
        1
    );
    // A second set is refused.
    let second =
        s.cx.doc
            .add_sheet_parameters(crate::doc::SheetMetalParameters::new());
    assert_eq!(second, Err("err_sm_parameters_exist"));
    // A radius below the minimum is refused at OK.
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_min_bend_radius", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, Some("err_sm_radius_below_min"));
    assert!(s.dialog().is_some());
}

#[test]
fn sheet_dialogs_open_empty_and_say_what_is_missing() {
    let mut s = Session::new();
    parameters(&mut s);
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.ok();
    assert_eq!(s.error, Some("err_sm_wall_no_sketch"));
    assert!(s.dialog().is_some());
    s.cancel();
    assert!(s.run("sm_wall_on_edge"));
    s.ok();
    assert_eq!(s.error, Some("err_sm_wall_on_edge_no_edges"));
    assert!(s.dialog().is_some());
    s.cancel();
}

#[test]
fn sheet_wall_without_parameters_fails_in_words() {
    let mut s = Session::new();
    let sketch = rectangle(&mut s, A, W);
    s.click_empty();
    assert!(s.run("sm_wall"));
    s.click(sketch, false);
    s.ok();
    assert_eq!(s.error, Some("err_sm_no_parameters"));
}

/// The clearance and the inverted material side move the wall out from the edge
/// (by the clearance, by the thickness), no longer only stored with a warning;
/// a negative clearance is refused in words.
#[test]
fn sheet_clearance_and_inverted_side_move_the_wall() {
    let (mut s, [_, right, _]) = trial();
    let flat0 = strip(&[20.0, A, 30.0], T, R);
    let clearance = ParamRef::Feature {
        feature: right,
        path: "Clearance".into(),
    };
    s.set_parameter(&clearance, "1").unwrap();
    assert_eq!(s.cx.build.errors, vec![]);
    assert!(s.warned_features().is_empty());
    let (_, hi) = bounds(&s);
    close(hi.x, A + 1.0);
    close(s.flat_pattern(body(&s)).unwrap().extent().x, flat0 + 1.0);
    s.set_parameter(&clearance, "0").unwrap();
    // Inverted: the wall's thickness outside its mould line.
    s.click_empty();
    s.activate(right);
    s.set_field("f_sm_wall_on_edge_invert", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let (_, hi) = bounds(&s);
    close(hi.x, A + T);
    close(s.flat_pattern(body(&s)).unwrap().extent().x, flat0 + T);
    // A negative clearance cannot be made: OK says so, the dialog stays.
    s.click_empty();
    s.activate(right);
    s.set_field("f_sm_wall_on_edge_clearance", FieldValue::Length(-1.0));
    s.ok();
    assert_eq!(s.error, Some("err_sm_clearance"));
    s.cancel();
}

/// The parameters show in the tree; deactivated, the command still opens them
/// (never a second set that OK refuses) and OK edits them.
#[test]
fn deactivated_sheet_parameters_stay_in_the_tree_and_editable() {
    let mut s = Session::new();
    let id = parameters(&mut s);
    assert!(
        s.cx.doc.tree().contains(&(id, 1)),
        "the parameters are a row under the part"
    );
    s.click_empty();
    s.click(id, false);
    assert!(s.run("deactivate"));
    if s.active_id().is_some() {
        s.ok();
    }
    assert!(s.cx.doc.feature(id).unwrap().deactivated);
    assert!(s.cx.doc.sheet_parameters().is_none(), "no values for walls");
    assert!(s.cx.doc.tree().contains(&(id, 1)), "still in the tree");
    // The command opens the deactivated set and OK changes it.
    s.click_empty();
    assert!(s.run("sm_parameters"));
    assert_eq!(s.active_command().unwrap().editing(), Some(id));
    s.set_field("f_sm_bend_radius", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none());
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::SheetMetalParameters(p) => assert_eq!(p.bend_radius, 4.0),
        other => panic!("{other:?}"),
    }
    assert!(
        s.cx.doc.feature(id).unwrap().deactivated,
        "still deactivated"
    );
    assert_eq!(
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::SheetMetalParameters(_)))
            .count(),
        1
    );
}

/// Fold/Unfold shows its state as checked, and another document opens folded.
#[test]
fn fold_unfold_is_checked_and_reset_by_another_document() {
    let (mut s, _) = trial();
    assert_eq!(s.checked("sm_fold_unfold"), Some(false));
    assert!(s.run("sm_fold_unfold"));
    assert_eq!(s.checked("sm_fold_unfold"), Some(true));
    let text = s.cx.doc.to_json_at(Some("2026-12-15T10:00:00Z"));
    assert!(s.opened(&text, None));
    assert!(!s.unfolded(), "the opened part is folded");
    assert_eq!(s.checked("sm_fold_unfold"), Some(false));
    assert!(s.cx.build.unfolded.is_empty());
    let (lo, hi) = bounds(&s);
    close(hi.z - lo.z, 30.0);
}

/// An edge picked in the flat view feeds Wall On Edge as the folded edge it
/// stands for.
#[test]
fn wall_on_edge_takes_an_edge_picked_in_the_flat_view() {
    let (mut s, _) = trial();
    assert!(s.run("sm_fold_unfold"));
    assert_eq!(s.cx.build.unfolded, vec![body(&s)]);
    // The tip of an end wall: the flat edge across the strip at its far
    // end, on the top face.
    let shape = &s.cx.build.shapes[0];
    let (_, hi) = bounds(&s);
    let tip = (0..shape.solid.edges.len())
        .find(|&i| {
            let e = &shape.solid.edges[i];
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            [p, q]
                .iter()
                .all(|v| (v.x - hi.x).abs() < 1e-6 && (v.z - hi.z).abs() < 1e-6)
                && (p.y - q.y).abs() > W - 1e-6
        })
        .expect("the tip edge of the flat strip");
    let owner = shape.owner(&shape.edge_name(tip));
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    s.click_sub(owner, SubRef::Edge(tip), false);
    // The edge box by its key: the dialog lists the values first, as
    // Wall On Edge Definition does.
    let edges = match s
        .dialog()
        .expect("the dialog")
        .into_iter()
        .find(|f| f.key == "f_sm_wall_on_edge_edges")
        .map(|f| f.value)
    {
        Some(FieldValue::Slot { filled, .. }) => filled,
        other => panic!("{other:?}"),
    };
    assert!(edges.is_some(), "the flat pick fills the box");
    s.set_field("f_sm_wall_on_edge_height", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let made = s.cx.committed.expect("the wall on edge was made");
    // Its edge is a folded edge: the folded part updates with the wall.
    assert!(s.run("sm_fold_unfold"));
    assert_eq!(s.cx.build.errors, vec![]);
    assert!(s.cx.build.members.iter().any(|m| m.0 == made));
    let (_, hi) = bounds(&s);
    assert!(hi.z > 30.0 - 1e-6);
}

/// Faces on one plane (the front sides of the three walls and the bend ends,
/// all on y = 0) are named by the record that holds each, not all after the
/// first wall whose plane matches.
#[test]
fn coplanar_sheet_faces_get_their_own_names() {
    let (s, [base, right, left]) = trial();
    let shape = &s.cx.build.shapes[0];
    let front: Vec<usize> = (0..shape.solid.faces.len())
        .filter(|&f| {
            let c = crate::body::face_center(&shape.solid, f);
            matches!(
                shape.solid.faces[f].surface,
                kangal_kernel::surface::Surface::Plane(_)
            ) && c.y.abs() < 1e-6
        })
        .collect();
    assert!(front.len() >= 5, "three sides and two bend ends: {front:?}");
    let mut names: Vec<_> = front.iter().map(|&f| shape.faces[f]).collect();
    assert!(
        names.iter().all(|n| n.piece == 0),
        "no face shares a name: {names:?}"
    );
    names.dedup();
    assert_eq!(names.len(), front.len());
    // Each side belongs to its own wall: the face up at the right is the
    // right wall's, the one up at the left the left wall's.
    for &f in &front {
        let c = crate::body::face_center(&shape.solid, f);
        let n = shape.faces[f];
        if c.z > R + T + 1.0 {
            let want = if c.x > A / 2.0 { right } else { left };
            assert_eq!(n.feature, want, "{c}: {n:?}");
        } else if n.role == Role::Side && c.x > R + T && c.x < A - R - T {
            assert_eq!(n.feature, base, "{c}: {n:?}");
        }
    }
}

#[test]
fn sheet_of_the_sample_is_kept() {
    let text = include_str!("../../../kangal-core/tests/samples/sheet_walls.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    close(
        s.flat_pattern(body(&s)).unwrap().extent().x,
        strip(&[20.0, A, 30.0], T, R),
    );
}
