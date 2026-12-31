// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finer edits of sketch elements, driven like a user
//! (docs/design/sketch-options.md): weights of control points, curves run on
//! by Trim, and the options of dimensions and transformations.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::geom2;
use crate::kernel::spline_shape::{SplineForm, SplineShape};
use crate::session::forced_snap::SnapKind;
use crate::session::Session;
use crate::session_projection::SnapTarget;
use crate::sketch::{ConstraintKind, ElementId, Ref, Sketch, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    let found = s.cx.doc.state.features.iter().find(|f| f.name == name);
    found.unwrap_or_else(|| panic!("no {name}")).id
}

fn sketcher() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    s
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn curve(s: &Session, id: ElementId) -> SketchEntity {
    sketch(s).element(id).unwrap().curve.clone()
}

/// An element put into the sketch as it is.
fn put(s: &mut Session, curve: SketchEntity) -> ElementId {
    let sk = s.cx.active_sketch.unwrap();
    let id = s.cx.doc.sketch_mut(sk).unwrap().add(curve);
    s.refresh();
    id
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    let options = &[];
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn number(s: &mut Session, key: &str, value: i64) {
    let (min, max) = (0, 1000);
    s.set_field(key, FieldValue::Integer { value, min, max });
}

fn ok(s: &mut Session) {
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn a_heavier_control_point_pulls_the_curve() {
    let mut s = sketcher();
    let points = vec![v(0.0, 0.0), v(0.0, 20.0), v(40.0, 20.0), v(40.0, 0.0)];
    let id = put(
        &mut s,
        SketchEntity::Spline {
            points: points.clone(),
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: SplineShape {
                form: SplineForm::Control { degree: 3 },
                ..Default::default()
            },
        },
    );
    let weigh = |s: &mut Session, w: f64| {
        s.edit_point(Ref::curve(id));
        assert_eq!(s.active_id(), Some("spline_edit"));
        number(s, "sp_point", 2);
        s.set_field("sp_weight", FieldValue::Number(w));
        ok(s);
    };
    let middle = |s: &Session| curve(s, id).spline_curve().unwrap().eval(0.5);
    assert!(middle(&s).distance(v(20.0, 15.0)) < 1e-9);
    weigh(&mut s, 2.0);
    let want = (points[0] + points[1] * 6.0 + points[2] * 3.0 + points[3]) / 11.0;
    assert!(middle(&s).distance(want) < 1e-9, "{}", middle(&s));
    // It is in the file, and 1 takes it out again.
    let mut t = Session::new();
    assert!(t.opened(&s.cx.doc.to_json(), None));
    let sk = s.cx.active_sketch.unwrap();
    let read = t.cx.doc.sketch(sk).unwrap().element(id).unwrap();
    assert_eq!(read.curve, curve(&s, id));
    weigh(&mut s, 1.0);
    assert!(middle(&s).distance(v(20.0, 15.0)) < 1e-9);
    assert!(!s.cx.doc.to_json().contains("\"weights\""));
}

#[test]
fn trim_runs_a_spline_and_an_arc_on_to_a_line() {
    let mut s = sketcher();
    let spline = put(
        &mut s,
        SketchEntity::Spline {
            points: vec![v(0.0, 0.0), v(10.0, 8.0), v(25.0, 5.0)],
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: SplineShape::default(),
        },
    );
    let arc = put(
        &mut s,
        SketchEntity::Arc {
            center: v(40.0, 60.0),
            start: v(40.0, 50.0),
            end: v(50.0, 60.0),
        },
    );
    let wall = put(&mut s, line(v(40.0, -30.0), v(40.0, 30.0)));
    let level = put(&mut s, line(v(20.0, 66.0), v(80.0, 66.0)));
    let before = curve(&s, spline);
    assert!(s.run("trim"));
    s.point(v(25.0, 5.0), 0.5);
    s.point(v(40.0, -20.0), 0.5);
    let made = curve(&s, spline);
    let (a, b) = geom2::ends(&made).unwrap();
    assert!(a.distance(v(0.0, 0.0)) < 1e-6);
    assert!((b.x - 40.0).abs() < 1e-6, "{b}");
    // What was there stays, and the end is on the wall's new end.
    for k in 0..=20 {
        let p = geom2::point_at(&before, geom2::param_span(&before) * f64::from(k) / 20.0);
        assert!(geom2::distance(&made, p) < 2e-3);
    }
    let (_, top) = geom2::ends(&curve(&s, wall)).unwrap();
    assert!(top.distance(b) < 1e-6, "{top} {b}");
    // The arc ends 6 above its centre: at x = 48 on its circle.
    assert!(s.run("trim"));
    s.point(v(50.0, 60.0), 0.5);
    s.point(v(30.0, 66.0), 0.5);
    let (_, end) = geom2::ends(&curve(&s, arc)).unwrap();
    assert!(end.distance(v(48.0, 66.0)) < 1e-6, "{end}");
    let (from, to) = geom2::ends(&curve(&s, level)).unwrap();
    assert!(from.distance(v(20.0, 66.0)) < 1e-6 && to.distance(end) < 1e-6);
}

/// The circle of the arc crosses the line twice; the line, whichever of the
/// two is clicked first, is cut where the arc ends, and the two are joined.
#[test]
fn trim_of_an_arc_run_on_and_a_line_makes_one_corner() {
    for arc_first in [true, false] {
        let mut s = sketcher();
        let arc = put(
            &mut s,
            SketchEntity::Arc {
                center: v(40.0, 60.0),
                start: v(40.0, 50.0),
                end: v(50.0, 60.0),
            },
        );
        let level = put(&mut s, line(v(20.0, 66.0), v(80.0, 66.0)));
        assert!(s.run("trim"));
        let mut clicks = [v(50.0, 60.0), v(30.0, 66.0)];
        if !arc_first {
            clicks.reverse();
        }
        for p in clicks {
            s.point(p, 0.5);
        }
        let (_, end) = geom2::ends(&curve(&s, arc)).unwrap();
        let (from, to) = geom2::ends(&curve(&s, level)).unwrap();
        assert!(from.distance(v(20.0, 66.0)) < 1e-6, "{arc_first}: {from}");
        assert!(end.distance(v(48.0, 66.0)) < 1e-6, "{arc_first}: {end}");
        assert!(to.distance(end) < 1e-6, "{arc_first}: {to}");
        let sk = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
        assert_eq!(sk.constraints.len(), 1, "{arc_first}: joined");
    }
}

#[test]
fn a_length_on_an_arc_goes_over_to_its_chord_and_back() {
    let mut s = sketcher();
    let arc = put(
        &mut s,
        SketchEntity::Arc {
            center: v(0.0, 0.0),
            start: v(20.0, 0.0),
            end: v(0.0, 20.0),
        },
    );
    let sk = s.cx.active_sketch.unwrap();
    let along = 10.0 * std::f64::consts::PI;
    let id = {
        let sketch = s.cx.doc.sketch_mut(sk).unwrap();
        sketch.constrain(ConstraintKind::Length {
            line: Ref::curve(arc),
            value: along,
        })
    };
    s.refresh();
    let value = |s: &Session| sketch(s).constraint(id).unwrap().kind.value().unwrap();
    s.edit_constraint(id);
    choose(&mut s, "f_arc_measure", 1);
    ok(&mut s);
    assert!((value(&s) - 800.0_f64.sqrt()).abs() < 1e-9, "{}", value(&s));
    s.edit_constraint(id);
    s.set_field("f_value", FieldValue::Length(20.0));
    ok(&mut s);
    let (a, b) = geom2::ends(&curve(&s, arc)).unwrap();
    assert!((a.distance(b) - 20.0).abs() < 1e-6, "{a} {b}");
    // Back: the length the arc has now.
    s.edit_constraint(id);
    choose(&mut s, "f_arc_measure", 0);
    ok(&mut s);
    let now = curve(&s, arc);
    let (_, r) = geom2::circle_of(&now).unwrap();
    assert!((value(&s) - r * geom2::param_span(&now)).abs() < 1e-6);
}

#[test]
fn the_factor_of_a_scale_is_given_by_two_points() {
    let mut s = sketcher();
    let id = put(&mut s, line(v(10.0, 0.0), v(20.0, 0.0)));
    s.click_empty();
    s.click_element(id, false);
    assert!(s.run("scale"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(0.0, 10.0), 0.0);
    // Two and a half times as far from the centre, in any direction.
    s.point(v(25.0, 0.0), 0.0);
    ok(&mut s);
    let (a, b) = geom2::ends(&curve(&s, id)).unwrap();
    assert!(a.distance(v(25.0, 0.0)) < 1e-9 && b.distance(v(50.0, 0.0)) < 1e-9);
}

#[test]
fn the_next_point_is_the_one_asked_for_from_the_menu() {
    let mut s = sketcher();
    let base = put(&mut s, line(v(0.0, 10.0), v(40.0, 10.0)));
    let rise = put(&mut s, line(v(30.0, 0.0), v(30.0, 50.0)));
    let ring = SketchEntity::Circle {
        center: v(-30.0, 30.0),
        radius: 5.0,
    };
    let ring = put(&mut s, ring);
    s.click_empty();
    let place = |s: &mut Session, kind: SnapKind, p: DVec2| {
        assert!(s.run("point"));
        s.force_snap(kind);
        s.point(p, 0.1);
        assert!(!s.snap_is_held(), "for one point only");
        s.cancel();
        let last = sketch(s).elements.last().unwrap();
        match last.curve {
            SketchEntity::Point { p } => (last.id, p),
            _ => panic!("no point"),
        }
    };
    let on = |s: &Session, id: ElementId, to: Ref| {
        let own = Ref::start(id);
        sketch(s).constraints.iter().any(|c| match c.kind {
            ConstraintKind::Coincident { a, b } => {
                a.element() == own.element() && b == to || b.element() == own.element() && a == to
            }
            _ => false,
        })
    };
    let (id, p) = place(&mut s, SnapKind::Middle, v(15.0, 3.0));
    assert!(p.distance(v(20.0, 10.0)) < 1e-9 && on(&s, id, Ref::curve(base)));
    let (id, p) = place(&mut s, SnapKind::EndPoint, v(25.0, 40.0));
    assert!(p.distance(v(30.0, 50.0)) < 1e-9 && on(&s, id, Ref::end(rise)));
    let (id, p) = place(&mut s, SnapKind::Center, v(0.0, 30.0));
    assert!(p.distance(v(-30.0, 30.0)) < 1e-9 && on(&s, id, Ref::center(ring)));
    let (_, p) = place(&mut s, SnapKind::Crossing, v(20.0, 20.0));
    assert!(p.distance(v(30.0, 10.0)) < 1e-9, "{p}");
}

#[test]
fn ctrl_holds_the_point_on_the_curve_and_on_the_direction() {
    let mut s = sketcher();
    let ring = SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 20.0,
    };
    let ring = put(&mut s, ring);
    put(&mut s, line(v(-50.0, 12.0), v(-40.0, 12.0)));
    s.click_empty();
    assert!(s.run("line"));
    s.hold_snap(true, Some(v(20.3, 1.0)), 1.0);
    // Far from the circle, but on it; close to the run of a line: where
    // the two cross.
    let (p, target) = s.snap_hit(v(3.0, 40.0), 1.0);
    assert!((p.length() - 20.0).abs() < 1e-9);
    assert_eq!(target, SnapTarget::Curve(Ref::curve(ring)));
    let (p, _) = s.snap_hit(v(16.3, 12.4), 1.0);
    assert!(p.distance(v(16.0, 12.0)) < 1e-9, "{p}");
    s.point(v(16.3, 12.4), 1.0);
    s.hold_snap(false, None, 1.0);
    // A level line is held level, however far the cursor goes up.
    s.hover(v(60.0, 12.3), 1.0);
    s.hold_snap(true, Some(v(60.0, 12.3)), 1.0);
    s.point(v(70.0, 33.0), 1.0);
    s.hold_snap(false, None, 1.0);
    s.cancel();
    let made = sketch(&s).elements.last().unwrap();
    let (a, b) = geom2::ends(&made.curve).unwrap();
    assert!(a.distance(v(16.0, 12.0)) < 1e-6 && b.distance(v(70.0, 12.0)) < 1e-6);
    let level = |c: &crate::sketch::Constraint| matches!(c.kind, ConstraintKind::Horizontal { line } if line == Ref::curve(made.id));
    assert!(sketch(&s).constraints.iter().any(level));
    // What each point was held to is in the journal, before the point.
    let steps = s.journal().steps;
    let held = |w: &&[crate::journal::Step]| {
        use crate::journal::Step;
        matches!(w, [Step::HoldSnap { .. }, Step::Point { .. }])
    };
    assert_eq!(steps.windows(2).filter(held).count(), 2);
}
