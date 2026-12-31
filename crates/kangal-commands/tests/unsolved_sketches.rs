// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sketch left inconsistent outside the Sketcher is an update error on the
//! sketch (features.md §14, "An unsolved sketch"), and the features built from
//! it are not updated. Built on the parametric plate (`support/complex.rs`):
//! its pocket sketch is given a point on its circle at a distance from the
//! plate's edge, which repeats no constraint (a repeated dimension fails at
//! once) and holds until a parameter grows the circle away from it. Also a
//! feature after a failed one.

#[path = "support/complex.rs"]
mod complex;
#[path = "support/parts.rs"]
mod parts;

use complex::*;
use kangal_core::doc::FeatureId;
use kangal_core::params::{fields, ParamRef};
use kangal_core::session::Session;
use parts::*;

kangal_commands::install_for_tests!();

fn set_param(s: &mut Session, name: &str, text: &str) {
    let r = s
        .resolve_param(name)
        .unwrap_or_else(|| panic!("no parameter {name}"));
    s.set_parameter(&r, text)
        .unwrap_or_else(|e| panic!("{name} = {text}: {e:?}"));
}

fn dimension_ref(sketch: FeatureId, c: kangal_core::sketch::ConstraintId) -> ParamRef {
    ParamRef::feature(sketch, fields::dimension_path(c))
}

/// The value the document stores for the dimension `c` of `sketch`.
fn stored(s: &Session, sketch: FeatureId, c: kangal_core::sketch::ConstraintId) -> f64 {
    s.cx.doc.param_value(&dimension_ref(sketch, c)).unwrap().0
}

fn vol(s: &Session) -> f64 {
    let body = s.cx.doc.main_body().unwrap();
    s.cx.build
        .shapes
        .iter()
        .find(|sh| sh.feature == body)
        .and_then(|sh| kangal_core::measure::solid_properties(&sh.solid))
        .map_or(0.0, |p| p.volume)
}

fn text(s: &Session, f: FeatureId) -> String {
    s.cx.build
        .error_text(s.lang, f)
        .unwrap_or_else(|| "no error".into())
}

/// The plate with the conflict ready (consistent for now).
fn plate_with_conflict(s: &mut Session) -> (Plate, PlateConflict) {
    let p = plate(s);
    let c = plate_second_radius(s, &p);
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(s));
    assert!(rel_close(vol(s), plate_volume(PLATE), 1e-6));
    (p, c)
}

/// The sketch is unsolved: its error names the radius and the point's distance,
/// the update stops there (the pocket is not updated, no failure of its own),
/// the circle keeps its last geometry, the typed dimension follows its formula.
fn assert_unsolved(s: &Session, p: &Plate, c: &PlateConflict, typed_value: f64) {
    assert_eq!(
        s.cx.build.error(c.sketch),
        Some("err_sketch_unsolved"),
        "{:?}",
        errors(s)
    );
    let t = text(s, c.sketch);
    for id in [c.typed, c.second] {
        assert!(t.contains(&constraint_name(s, c.sketch, id)), "{t}");
    }
    assert!(t.contains("inconsistent"), "{t}");
    let u = s.cx.build.unsolved(c.sketch).expect("unsolved");
    assert!(u.constraints.contains(&c.typed) && u.constraints.contains(&c.second));
    assert_eq!(s.cx.build.error(p.pocket), None, "{:?}", errors(s));
    assert!(s.cx.build.not_updated.contains(&p.pocket));
    // The relation is the truth; the geometry is not solved.
    assert!((stored(s, c.sketch, c.typed) - typed_value).abs() < 1e-9);
    assert!((circle_radius(s, c.sketch, c.circle) - 20.0).abs() < 1e-9);
    // Only the sketch fails; what follows it in the body waits.
    let failed: Vec<FeatureId> = s.cx.build.errors.iter().map(|e| e.0).collect();
    assert_eq!(failed, [c.sketch], "{:?}", errors(s));
}

fn assert_clean(s: &Session, p: PlateParams) {
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(s));
    assert!(s.cx.build.unsolved.is_empty());
    assert!(
        rel_close(vol(s), plate_volume(p), 1e-6),
        "{} vs {}",
        vol(s),
        plate_volume(p)
    );
}

#[test]
fn a_formula_that_makes_the_plate_sketch_inconsistent_is_an_update_error() {
    let mut s = Session::new();
    let (p, c) = plate_with_conflict(&mut s);
    // H = 100: the typed radius follows H / 4 = 25 and the centre goes 50
    // up; the point 22 from the edge is out of the circle's reach.
    set_param(&mut s, "H", "100");
    assert_unsolved(&s, &p, &c, 25.0);
    let mut q = PLATE;
    q.h = 100.0;
    assert!(
        rel_close(vol(&s), plate_pad_only(q), 1e-6),
        "the plate as its pad leaves it: {} vs {}",
        vol(&s),
        plate_pad_only(q)
    );
    // Update Diagnosis lists the failure only: the sketch with its conflict.
    let rows = s.diagnosis_rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].feature, c.sketch);
    assert!(rows[0]
        .reason
        .contains(&constraint_name(&s, c.sketch, c.second)));
    assert!(rows[0].editable, "Edit opens the sketch");
    // Edit opens the Sketcher on it, which shows the conflict (red).
    assert!(s.diagnosis_edit());
    assert_eq!(s.cx.active_sketch, Some(c.sketch));
    let solved = s.sketch_solved.as_ref().unwrap();
    assert!(solved.conflicting.contains(&c.second), "{solved:?}");
    exit(&mut s);
    // Back to H = 80: the conflict is gone and the part updates.
    set_param(&mut s, "H", "80");
    assert_clean(&s, PLATE);
    assert!((circle_radius(&s, c.sketch, c.circle) - 20.0).abs() < 1e-9);
}

#[test]
fn removing_the_conflicting_dimension_mends_the_sketch() {
    let mut s = Session::new();
    let (p, c) = plate_with_conflict(&mut s);
    set_param(&mut s, "H", "100");
    assert_unsolved(&s, &p, &c, 25.0);
    // In the Sketcher, delete the point's distance: the sketch solves to
    // the formula's value and the pocket follows.
    s.click_empty();
    s.activate(c.sketch);
    s.click_constraint(c.second, false);
    run(&mut s, "delete");
    exit(&mut s);
    let mut q = PLATE;
    q.h = 100.0;
    assert_clean(&s, q);
    assert!((circle_radius(&s, c.sketch, c.circle) - 25.0).abs() < 1e-9);
}

#[test]
fn a_direct_edit_of_the_second_dimension_is_an_update_error() {
    let mut s = Session::new();
    let (p, c) = plate_with_conflict(&mut s);
    // The parameter of the second dimension itself, as the tree's
    // Parameters node or MCP set_parameter edit it: 15 from the edge is out
    // of the circle's reach.
    let r = dimension_ref(c.sketch, c.second);
    s.set_parameter(&r, &CONFLICT_OUT_OF_REACH.to_string())
        .unwrap();
    assert_eq!(s.cx.build.error(c.sketch), Some("err_sketch_unsolved"));
    assert!((stored(&s, c.sketch, c.second) - CONFLICT_OUT_OF_REACH).abs() < 1e-9);
    assert!((circle_radius(&s, c.sketch, c.circle) - 20.0).abs() < 1e-9);
    assert_eq!(s.cx.build.error(p.pocket), None);
    assert!(s.cx.build.not_updated.contains(&p.pocket));
    s.set_parameter(&r, &CONFLICT_DISTANCE.to_string()).unwrap();
    assert_clean(&s, PLATE);
}

#[test]
fn undo_and_redo_carry_the_unsolved_state() {
    let mut s = Session::new();
    let (p, c) = plate_with_conflict(&mut s);
    let before = s.cx.doc.undo_depth();
    set_param(&mut s, "H", "100");
    assert!(s.cx.doc.undo_depth() > before);
    assert_unsolved(&s, &p, &c, 25.0);
    while s.cx.doc.undo_depth() > before {
        assert!(s.run("undo"));
    }
    assert_clean(&s, PLATE);
    assert!(s.run("redo"));
    assert_unsolved(&s, &p, &c, 25.0);
}

#[test]
fn save_reopen_and_journal_replay_keep_the_unsolved_sketch() {
    let mut s = Session::new();
    let (p, c) = plate_with_conflict(&mut s);
    set_param(&mut s, "H", "100");
    assert_unsolved(&s, &p, &c, 25.0);
    // Nothing new is stored: the error is derived at update time.
    let t = reopen(&s);
    assert_unsolved(&t, &p, &c, 25.0);
    // Saved at one and the same time.
    let text = |s: &Session| s.cx.doc.to_json_at(Some("2026-01-01T00:00:00Z"));
    assert_eq!(text(&t), text(&s));
    let (mut r, result) = replayed(&s);
    result.expect("the journal replays");
    assert_unsolved(&r, &p, &c, 25.0);
    // The replayed part mends like the original.
    set_param(&mut r, "H", "80");
    assert_clean(&r, PLATE);
}

#[test]
fn manual_update_reports_the_unsolved_sketch_at_update() {
    let mut s = Session::new();
    let (p, c) = plate_with_conflict(&mut s);
    let mut o = s.options().clone();
    o.manual_update = true;
    s.set_options(o.clone());
    set_param(&mut s, "H", "100");
    // The value follows at once (the relation), the update waits.
    assert!((stored(&s, c.sketch, c.typed) - 25.0).abs() < 1e-9);
    assert!(s.needs_update());
    assert!(s.to_update().contains(&c.sketch));
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    assert!(s.run("update"));
    assert!(!s.needs_update());
    assert_unsolved(&s, &p, &c, 25.0);
    // Mended in manual mode: the error stays until Update.
    set_param(&mut s, "H", "80");
    assert!(s.needs_update());
    assert!(s.run("update"));
    assert_clean(&s, PLATE);
    // Automatic again.
    o.manual_update = false;
    s.set_options(o);
    set_param(&mut s, "H", "100");
    assert_unsolved(&s, &p, &c, 25.0);
}

/// The update's own re-solve (projected elements following their source,
/// sketch-projection.md): a point on the pocket's circle is dimensioned 50 from
/// the plate's projected right edge (reached while W = 120: the centre is at W
/// / 2 = 60, the radius 20). W = 200 moves that edge with the pad and the
/// centre to 100: the point 50 from the moved edge is out of the circle's
/// reach. (The centre dimensioned from both side edges instead would repeat its
/// W / 2 and fail at once.)
#[test]
fn a_projected_edge_that_moves_against_a_dimension_is_an_update_error() {
    let mut s = Session::new();
    let p = plate(&mut s);
    let sketch =
        s.cx.doc
            .feature(p.pocket)
            .unwrap()
            .kind
            .profile_sketch()
            .unwrap();
    s.click_empty();
    s.activate(sketch);
    let (circle, centre, radius) =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .find_map(|e| match e.curve {
                kangal_core::sketch::SketchEntity::Circle { center, radius } => {
                    Some((e.id, center, radius))
                }
                _ => None,
            })
            .unwrap();
    let edge = project_edges(&mut s, &[v3(PLATE.w, 40.0, PLATE.t)])[0];
    let (_, c) = point_on_circle_from(
        &mut s,
        circle,
        centre + radius * v2(0.5, 3.0f64.sqrt() / 2.0),
        edge,
        50.0,
    );
    exit(&mut s);
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    set_param(&mut s, "W", "200");
    assert_eq!(
        s.cx.build.error(sketch),
        Some("err_sketch_unsolved"),
        "{:?}",
        errors(&s)
    );
    let u = s.cx.build.unsolved(sketch).unwrap();
    assert!(u.constraints.contains(&c), "{u:?}");
    assert_eq!(s.cx.build.error(p.pocket), None);
    assert!(s.cx.build.not_updated.contains(&p.pocket));
    set_param(&mut s, "W", "120");
    assert_clean(&s, PLATE);
}

#[test]
fn a_sketch_used_by_two_features_stops_both() {
    let mut s = Session::new();
    let (p, c) = plate_with_conflict(&mut s);
    // A second body padded from the same sketch (a disc on the plate).
    run(&mut s, "insert_body");
    let body2 = s.cx.doc.in_work_body().unwrap();
    let disc = pad(&mut s, c.sketch, 5.0);
    assert_eq!(s.cx.doc.body_of(disc), Some(body2));
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    set_param(&mut s, "H", "100");
    assert_eq!(s.cx.build.error(c.sketch), Some("err_sketch_unsolved"));
    // The other body's disc reads the failed sketch: not updated either, and
    // neither is a failure of its own.
    for f in [p.pocket, disc] {
        assert_eq!(s.cx.build.error(f), None, "{:?}", errors(&s));
        assert!(s.cx.build.not_updated.contains(&f), "{}", name(&s, f));
    }
    set_param(&mut s, "H", "80");
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    assert!(s.cx.build.not_updated.is_empty());
}

/// After T = 0 the pad fails and the update stops there: the
/// features after it are not updated (no failure of their own, nothing sends
/// the user to "pad something first"), the pad is the only failure, and fixing
/// it updates them all.
#[test]
fn features_after_a_failed_pad_are_not_updated() {
    let mut s = Session::new();
    let p = plate(&mut s);
    set_param(&mut s, "T", "0");
    assert_eq!(s.cx.build.error(p.pad), Some("err_length"));
    for f in [p.pocket, p.hole, p.pattern] {
        assert_eq!(s.cx.build.error(f), None, "{:?}", errors(&s));
        assert!(s.cx.build.not_updated.contains(&f), "{}", name(&s, f));
    }
    assert_eq!(s.cx.build.errors.len(), 1, "{:?}", errors(&s));
    assert_eq!(s.not_updated_features().len(), s.cx.build.not_updated.len());
    set_param(&mut s, "T", "10");
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    assert!(s.cx.build.not_updated.is_empty());
}

/// The same for a dress-up and a transformation: a fillet, a chamfer and a
/// translation of the bracket after its pad failed are not updated.
#[test]
fn dress_ups_and_transformations_after_a_failed_pad_are_not_updated() {
    let mut s = Session::new();
    let b = bracket(&mut s);
    let pad = b.pad;
    let moved = translate(&mut s, v3(0.0, 0.0, 5.0)).expect("translation");
    // The first pad gets no length.
    s.click_empty();
    s.activate(pad);
    length(&mut s, "f_length", 0.0);
    s.ok();
    if s.active_id().is_some() {
        // The dialog refuses a zero length: break the pad through its
        // parameter instead.
        s.cancel();
        let r = ParamRef::feature(pad, "FirstLimit\\Length");
        s.set_parameter(&r, "0").unwrap();
    }
    assert!(s.cx.build.error(pad).is_some(), "{:?}", errors(&s));
    let dress_ups = [b.fillet.expect("fillet"), b.chamfer.expect("chamfer")];
    for f in dress_ups.into_iter().chain([moved]) {
        assert_eq!(
            s.cx.build.error(f),
            None,
            "{}: {}",
            name(&s, f),
            text(&s, f)
        );
        assert!(s.cx.build.not_updated.contains(&f), "{}", name(&s, f));
    }
}
