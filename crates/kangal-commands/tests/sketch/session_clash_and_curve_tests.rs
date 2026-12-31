// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clashes and free motions in Sketch Solving Status, the length of a chain,
//! corners of two arcs, bevels at arcs, curves from formulas, tidied
//! dimensions and other solutions, driven like a user.

use super::modify_tests::{count, elements, near, sketch, sketcher, v};
use crate::command::FieldValue;
use crate::session::Session;
use crate::sketch::{ConstraintId, ConstraintKind, ElementId, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::Status;

fn edit<T>(s: &mut Session, change: impl FnOnce(&mut Sketch) -> T) -> T {
    let id = s.cx.active_sketch.unwrap();
    let out = change(s.cx.doc.sketch_mut(id).unwrap());
    s.refresh();
    out
}

fn add_line(s: &mut Session, a: DVec2, b: DVec2) -> ElementId {
    edit(s, |k| k.add(SketchEntity::Line { a, b }))
}

fn length(s: &mut Session, id: ElementId, value: f64) -> ConstraintId {
    let line = Ref::curve(id);
    edit(s, |k| k.constrain(ConstraintKind::Length { line, value }))
}

fn field(s: &Session, key: &str) -> Option<FieldValue> {
    let rows = s.dialog().expect("a dialog");
    rows.into_iter().find(|f| f.key == key).map(|f| f.value)
}

fn rows_of(s: &Session, key: &str) -> usize {
    match field(s, key) {
        Some(FieldValue::List { rows, .. }) => rows,
        _ => 0,
    }
}

fn choose(s: &mut Session, key: &str, row: usize) {
    let rows = rows_of(s, key);
    let selected = Some(row);
    s.set_field(key, FieldValue::List { rows, selected });
}

/// Two joined lines, each asked to have two lengths: neither clash goes when
/// one constraint of the other is taken out.
#[test]
fn two_clashes_are_listed_and_each_has_a_way_out() {
    let mut s = sketcher();
    let a = add_line(&mut s, DVec2::ZERO, v(10.0, 0.0));
    let b = add_line(&mut s, v(10.0, 0.0), v(10.0, 20.0));
    edit(&mut s, |k| {
        k.constrain(ConstraintKind::Coincident {
            a: Ref::end(a),
            b: Ref::start(b),
        })
    });
    length(&mut s, a, 10.0);
    length(&mut s, a, 12.0);
    length(&mut s, b, 20.0);
    let last = length(&mut s, b, 25.0);
    let solved = s.sketch_solved.clone().unwrap();
    assert_eq!(solved.status, Status::Inconsistent);
    assert_eq!(solved.conflicting.len(), 4, "{solved:?}");
    assert!(s.run("sketch_status"));
    assert_eq!(rows_of(&s, "f_clash"), 4);
    // The value that fits for the last one is the other length of its line.
    choose(&mut s, "f_clash", 3);
    let undo = s.cx.doc.undo_depth();
    s.press("f_clash_fit");
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.undo_depth(), undo + 1);
    let kept = sketch(&s).constraint(last).unwrap().kind.value().unwrap();
    assert!((kept - 20.0).abs() < 1e-9, "{kept}");
    // One clash is left; taking a member out ends it.
    assert_eq!(rows_of(&s, "f_clash"), 2);
    choose(&mut s, "f_clash", 1);
    s.press("f_clash_take_out");
    assert_eq!(rows_of(&s, "f_clash"), 0);
    s.ok();
    let status = s.sketch_solved.as_ref().unwrap().status;
    assert_ne!(status, Status::Inconsistent);
}

#[test]
fn a_free_motion_is_shown_and_held() {
    let mut s = sketcher();
    let id = add_line(&mut s, DVec2::ZERO, v(30.0, 0.0));
    edit(&mut s, |k| {
        k.constrain(ConstraintKind::Horizontal {
            line: Ref::curve(id),
        });
        k.constrain(ConstraintKind::Coincident {
            a: Ref::start(id),
            b: Ref::ORIGIN,
        });
    });
    assert_eq!(s.sketch_solved.as_ref().unwrap().dof, 1);
    assert!(s.run("sketch_status"));
    assert_eq!(rows_of(&s, "f_motions"), 1);
    choose(&mut s, "f_motions", 0);
    s.press("f_motion_play");
    let before = elements(&s);
    s.tick(0.25);
    let moved = s.rubber();
    assert!(moved.iter().any(|c| *c != before[0].curve), "it moves");
    assert_eq!(elements(&s), before, "only the picture moves");
    s.press("f_motion_hold");
    assert_eq!(s.error, None);
    let is_30 = |k: &ConstraintKind| match k {
        ConstraintKind::Length { value, .. } => (value - 30.0).abs() < 1e-9,
        _ => false,
    };
    assert_eq!(count(&s, is_30), 1);
    assert_eq!(rows_of(&s, "f_motions"), 0);
}

/// The involute of a circle of 10 at 2 rad, and the length r t^2 / 2 there.
#[test]
fn an_involute_is_drawn_from_its_two_formulas() {
    let mut s = sketcher();
    let undo = s.cx.doc.undo_depth();
    assert!(s.run("sketch_formula_curve"));
    s.set_field_text("fc_x", "10 mm * (cos(t) + t / 1 rad * sin(t))");
    s.set_field_text("fc_y", "10 mm * (sin(t) - t / 1 rad * cos(t))");
    s.set_field("fc_to", FieldValue::Angle(2.0));
    s.point(v(5.0, 7.0), 0.0);
    assert_eq!(s.rubber().len(), 1);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.undo_depth(), undo + 1);
    let made = elements(&s).last().unwrap().curve.clone();
    let SketchEntity::Spline { points, .. } = &made else {
        panic!("a spline")
    };
    let (sin, cos) = 2f64.sin_cos();
    let end = v(5.0, 7.0) + 10.0 * v(cos + 2.0 * sin, sin - 2.0 * cos);
    assert!(near(*points.last().unwrap(), end));
    let long = crate::curve_offset::FreeCurve::of(&made).unwrap().length();
    assert!((long - 20.0).abs() < 2e-3, "{long}");
    let solved = s.sketch_solved.as_ref().unwrap();
    assert_eq!(solved.dof, 3, "it moves and turns as one");
}

#[test]
fn a_formula_that_gives_no_length_says_which_one() {
    let mut s = sketcher();
    let before = elements(&s).len();
    assert!(s.run("sketch_formula_curve"));
    s.set_field_text("fc_x", "10 mm * cos(t)");
    s.set_field_text("fc_y", "10 mm *");
    s.ok();
    assert_eq!(s.error, Some("err_formula_y"));
    assert_eq!(elements(&s).len(), before);
}

#[test]
fn dimensions_are_tidied_in_one_undo_step() {
    let mut s = sketcher();
    let long = add_line(&mut s, DVec2::ZERO, v(100.0, 0.0));
    let short = add_line(&mut s, v(20.0, 0.0), v(50.0, 0.0));
    add_line(&mut s, v(100.0, 0.0), v(100.0, 60.0));
    let [long, short] = [(long, 100.0), (short, 30.0)].map(|(id, l)| length(&mut s, id, l));
    let before = elements(&s);
    let undo = s.cx.doc.undo_depth();
    assert!(s.run("tidy_dimensions"));
    s.set_field("td_spacing", FieldValue::Length(6.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.undo_depth(), undo + 1);
    let at = |id| {
        let k = sketch(&s);
        k.constraint(id).unwrap().label_point(k).unwrap()
    };
    assert!(near(at(short), v(35.0, -6.0)), "{}", at(short));
    assert!(near(at(long), v(50.0, -12.0)), "{}", at(long));
    assert_eq!(elements(&s), before);
}

#[test]
fn a_circle_is_taken_to_the_other_side_of_its_line() {
    let mut s = sketcher();
    let id = edit(&mut s, |k| {
        let id = k.add(SketchEntity::Circle {
            center: v(12.0, 5.0),
            radius: 5.0,
        });
        let (circle, value) = (Ref::curve(id), 5.0);
        k.constrain(ConstraintKind::Radius { circle, value });
        let touch = ConstraintKind::Tangent {
            a: Ref::H_AXIS,
            b: circle,
            side: 1,
        };
        let touch = crate::constrain::on_current_branch(k, touch);
        k.constrain(touch);
        id
    });
    assert!(s.run("sketch_other_solutions"));
    s.click_element(id, false);
    assert_eq!(s.rubber().len(), elements(&s).len());
    s.ok();
    assert_eq!(s.error, None);
    let center = sketch(&s).point(&Ref::center(id)).unwrap();
    assert!((center.y + 5.0).abs() < 1e-6, "{center}");
    // It stays there: the side it keeps is the new one.
    s.refresh();
    let center = sketch(&s).point(&Ref::center(id)).unwrap();
    assert!((center.y + 5.0).abs() < 1e-6, "{center}");
}

/// Lines of 100 at a right angle, radii 20 and 10: the corner is cut at
/// 17.071068 and 12.928932.
#[test]
fn a_corner_of_two_radii() {
    let mut s = sketcher();
    let a = add_line(&mut s, v(100.0, 0.0), DVec2::ZERO);
    let b = add_line(&mut s, DVec2::ZERO, v(0.0, 100.0));
    assert!(s.run("corner"));
    s.set_field("sk_corner_second", FieldValue::Length(10.0));
    s.click_element(a, false);
    s.click_element(b, false);
    s.set_live("lf_radius", Some(FieldValue::Length(20.0)));
    assert_eq!(s.error, None);
    let arcs = elements(&s);
    let arcs = arcs
        .iter()
        .filter(|e| matches!(e.curve, SketchEntity::Arc { .. }));
    assert_eq!(arcs.count(), 2);
    let ends = |id| {
        let k = sketch(&s);
        [Ref::start(id), Ref::end(id)].map(|r| k.point(&r).unwrap())
    };
    let near_corner = |id| ends(id).into_iter().map(|p| p.length()).fold(1e9, f64::min);
    assert!((near_corner(a) - 17.071_067_812).abs() < 1e-5);
    assert!((near_corner(b) - 12.928_932_188).abs() < 1e-5);
}
