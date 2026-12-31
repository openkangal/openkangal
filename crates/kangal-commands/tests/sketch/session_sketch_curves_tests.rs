// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free curves in the Sketcher driven like a user on a pump cover: Offset of
//! a spline outline and of a solid's spline edge, Trim, point on a spline and
//! tangency to it (docs/design/spline.md).

use crate::command::FieldValue;
use crate::curve_offset::{FreeCurve, TOLERANCE};
use crate::doc::{FeatureId, FeatureKind};
use crate::geom2;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, Ref, Sketch, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn sketcher(s: &mut Session) {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
}

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn draw(s: &mut Session, command: &str, points: &[DVec2]) -> ElementId {
    assert!(s.run(command));
    let before = sketch(s).elements.len();
    for &p in points {
        s.point(p, 0.0);
    }
    if command == "spline" {
        s.double_click();
    }
    sketch(s).elements[before].id
}

/// The cover's outline: three straight sides and a spline across the top.
fn outline(s: &mut Session) -> Vec<ElementId> {
    let bottom = draw(s, "line", &[v(0.0, 0.0), v(60.0, 0.0)]);
    let right = draw(s, "line", &[v(60.0, 0.0), v(60.0, 30.0)]);
    let top = [
        v(60.0, 30.0),
        v(45.0, 40.0),
        v(28.0, 36.0),
        v(14.0, 42.0),
        v(0.0, 30.0),
    ];
    // The last point twice: the double-click's first click lands on it.
    let mut clicks = top.to_vec();
    clicks.push(top[4]);
    let spline = draw(s, "spline", &clicks);
    let left = draw(s, "line", &[v(0.0, 30.0), v(0.0, 0.0)]);
    vec![bottom, right, spline, left]
}

/// Offset with Point propagation, clicked at `side`.
fn offset(s: &mut Session, element: ElementId, distance: f64, side: DVec2) {
    s.click_element(element, false);
    assert!(s.run("offset"));
    let options = match s
        .active
        .as_ref()
        .unwrap()
        .fields()
        .into_iter()
        .find_map(|f| match (f.key, f.value) {
            ("f_propagation", FieldValue::Choice { options, .. }) => Some(options),
            _ => None,
        }) {
        Some(options) => options,
        None => panic!("no propagation row"),
    };
    s.set_field(
        "f_propagation",
        FieldValue::Choice {
            options,
            selected: 2,
        },
    );
    s.set_field("f_distance", FieldValue::Length(distance));
    s.point(side, 0.0);
    s.ok();
}

/// How far the copies' own samples lie from the outline.
fn gaps(sk: &Sketch, outline: &[ElementId], copies: &[ElementId]) -> (f64, f64) {
    let curve = |id: &ElementId| sk.element(*id).unwrap().curve.clone();
    let mut range = (f64::MAX, 0.0_f64);
    for c in copies {
        // Inside offsets: every point of a copy is at the distance.
        for p in curve(c).polyline() {
            let d = outline
                .iter()
                .map(|o| geom2::distance(&curve(o), p))
                .fold(f64::MAX, f64::min);
            range = (range.0.min(d), range.1.max(d));
        }
    }
    range
}

#[test]
fn a_pump_cover_outline_with_a_spline_is_offset_inward_for_the_gasket_groove() {
    let mut s = Session::new();
    sketcher(&mut s);
    let outline = outline(&mut s);
    let before = sketch(&s).elements.len();
    offset(&mut s, outline[0], 4.0, v(30.0, 4.0));
    assert_eq!(s.error, None);
    let sk = sketch(&s);
    let copies: Vec<ElementId> = sk.elements[before..].iter().map(|e| e.id).collect();
    assert_eq!(copies.len(), 4);
    let (low, high) = gaps(sk, &outline, &copies);
    assert!(low > 4.0 - 0.01 && high < 4.0 + 0.01, "{low} {high}");
    let solved = s.sketch_solved.as_ref().unwrap();
    assert!(solved.conflicting.is_empty(), "{:?}", solved.conflicting);
    assert!(solved.redundant.is_empty(), "{:?}", solved.redundant);

    // The groove follows its dimension.
    let sid = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(sid).unwrap();
    for c in &mut sk.constraints {
        if let ConstraintKind::Offset { value, .. } = &mut c.kind {
            *value = 5.0;
        }
    }
    let solved = crate::constrain::solve(sk, &[]);
    assert!(solved.conflicting.is_empty(), "{:?}", solved.conflicting);
    let (low, high) = gaps(sk, &outline, &copies);
    assert!(low > 5.0 - 0.01 && high < 5.0 + 0.01, "{low} {high}");
}

#[test]
fn a_spline_edge_of_a_solid_is_offset_and_a_fold_says_why() {
    let mut s = Session::new();
    sketcher(&mut s);
    assert!(s.run("spline"));
    let rotor = [
        v(30.0, 0.0),
        v(12.0, 20.0),
        v(-20.0, 16.0),
        v(-22.0, -14.0),
        v(10.0, -22.0),
    ];
    for p in rotor.into_iter().chain([rotor[0]]) {
        s.point(p, 0.0);
    }
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.ok();
    let pad = id_of(&s, "Pad.1");
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    let low = solid
        .edges
        .iter()
        .position(|e| !e.seam && e.is_closed() && e.eval(e.t0).z.abs() < 1e-9)
        .expect("the lower spline edge");
    let edge = SubRef::Edge(low);
    sketcher(&mut s);
    assert!(s.run("offset"));
    s.click_sub(pad, edge, false);
    s.set_field("f_distance", FieldValue::Length(3.0));
    s.point(v(0.0, 0.0), 0.0);
    s.ok();
    assert_eq!(s.error, None);
    let copy = sketch(&s)
        .elements
        .iter()
        .rev()
        .find(|e| matches!(e.curve, SketchEntity::Spline { closed: true, .. }))
        .expect("the offset spline")
        .curve
        .clone();
    let source = SketchEntity::Spline {
        points: rotor.to_vec(),
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let (source, copy) = (
        FreeCurve::of(&source).unwrap(),
        FreeCurve::of(&copy).unwrap(),
    );
    let [a, b] = copy.domain();
    for t in copy.samples(a, b, 5) {
        let p = copy.point(t);
        let d = source.point(source.project(p)).distance(p);
        assert!((d - 3.0).abs() < 10.0 * TOLERANCE, "{d}");
    }

    // Farther than the curve is bent: refused, and the reason said.
    s.run("undo");
    assert!(s.run("offset"));
    s.click_sub(pad, SubRef::Edge(low), false);
    s.set_field("f_distance", FieldValue::Length(60.0));
    s.point(v(0.0, 0.0), 0.0);
    s.ok();
    assert_eq!(s.error, Some("err_offset_fold"));
    assert!(matches!(
        s.cx.doc.feature(pad).map(|f| &f.kind),
        Some(FeatureKind::Pad(_))
    ));
}

#[test]
fn quick_trim_cuts_a_spline_where_lines_cross_it() {
    let mut s = Session::new();
    sketcher(&mut s);
    let top = [
        v(0.0, 0.0),
        v(15.0, 12.0),
        v(30.0, 8.0),
        v(45.0, 14.0),
        v(60.0, 0.0),
    ];
    let mut clicks = top.to_vec();
    clicks.push(top[4]);
    let spline = draw(&mut s, "spline", &clicks);
    draw(&mut s, "line", &[v(22.0, -5.0), v(22.0, 25.0)]);
    let whole = sketch(&s).element(spline).unwrap().curve.clone();
    assert!(s.run("quick_trim"));
    s.point(v(45.0, 14.0), 0.0);
    assert_eq!(s.error, None);
    let SketchEntity::Spline { points, .. } = &sketch(&s).element(spline).unwrap().curve else {
        panic!("the spline is gone");
    };
    let end = points[points.len() - 1];
    assert!((end.x - 22.0).abs() < 1e-6, "{end}");
    // The piece kept is still the old curve.
    for p in sketch(&s).element(spline).unwrap().curve.polyline() {
        assert!(geom2::distance(&whole, p) < 3.0 * TOLERANCE);
    }
}

#[test]
fn a_point_lies_on_a_spline_and_a_line_touches_it() {
    let mut s = Session::new();
    sketcher(&mut s);
    let top = [v(0.0, 20.0), v(20.0, 32.0), v(40.0, 30.0), v(60.0, 20.0)];
    let mut clicks = top.to_vec();
    clicks.push(top[3]);
    let spline = draw(&mut s, "spline", &clicks);
    let point = draw(&mut s, "point", &[v(30.0, 45.0)]);
    let line = draw(&mut s, "line", &[v(5.0, 40.0), v(55.0, 38.0)]);
    let sid = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(sid).unwrap();
    sk.constrain(ConstraintKind::Coincident {
        a: Ref::start(point),
        b: Ref::curve(spline),
    });
    sk.constrain(ConstraintKind::Tangent {
        a: Ref::curve(line),
        b: Ref::curve(spline),
        side: 1,
    });
    let solved = crate::constrain::solve(sk, &[]);
    assert!(solved.conflicting.is_empty(), "{:?}", solved.conflicting);
    let curve = sk.element(spline).unwrap().curve.clone();
    let SketchEntity::Point { p } = sk.element(point).unwrap().curve else {
        panic!();
    };
    assert!(geom2::distance(&curve, p) < 1e-7);
    let SketchEntity::Line { a, b } = sk.element(line).unwrap().curve else {
        panic!();
    };
    // Touching: the closest the curve comes to the line's carrier is zero,
    // and it does not cross.
    let n = (b - a).normalize().perp();
    let free = FreeCurve::of(&curve).unwrap();
    let [t0, t1] = free.domain();
    let heights: Vec<f64> = free
        .samples(t0, t1, 200)
        .into_iter()
        .map(|t| n.dot(free.point(t) - a))
        .collect();
    let low = heights.iter().fold(f64::MAX, |m, h| m.min(h.abs()));
    assert!(low < 1e-3, "{low}");
}

/// A tilted flange with a positioned sketch on it, H along its front edge.
fn positioned_flange() -> Session {
    let mut s = Session::new();
    sketcher(&mut s);
    // A wedge-shaped flange: its front edge is tilted on the top face.
    let pts = [v(0.0, 0.0), v(60.0, 20.0), v(60.0, 50.0), v(0.0, 50.0)];
    for k in 0..4 {
        draw(&mut s, "line", &[pts[k], pts[(k + 1) % 4]]);
    }
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.ok();
    let pad = id_of(&s, "Pad.1");
    let solid = &s.cx.build.shape(pad).unwrap().solid;
    let front = solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            p.z.abs() < 1e-9 && q.z.abs() < 1e-9 && (p.y + q.y - 20.0).abs() < 1e-9
        })
        .expect("the tilted edge");
    s.click_empty();
    assert!(s.run("positioned_sketch"));
    s.click(id_of(&s, "xy plane"), false);
    s.set_field(
        "f_pos_along",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_sub(pad, SubRef::Edge(front), false);
    s.ok();
    assert_eq!(s.error, None);
    let sid = s.cx.active_sketch.expect("in the Sketcher");
    let plane = s.cx.sketch_plane(sid).unwrap();
    let want = glam::DVec3::new(60.0, 20.0, 0.0).normalize();
    assert!(plane.x.dot(want).abs() > 1.0 - 1e-9, "{}", plane.x);

    s
}

#[test]
fn a_positioned_sketch_runs_along_an_edge_and_follows_it() {
    let s = positioned_flange();
    let sid = s.cx.active_sketch.expect("in the Sketcher");
    let plane = s.cx.sketch_plane(sid).unwrap();
    // Saved and opened, the frame is the same.
    let text = s.cx.doc.to_json();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    let again = t.cx.sketch_plane(sid).unwrap();
    assert!(again.x.abs_diff_eq(plane.x, 1e-9));
}

#[test]
fn a_36_point_closed_spline_and_its_offset_solve_with_little_work() {
    let mut s = Session::new();
    sketcher(&mut s);
    assert!(s.run("spline"));
    let at = |k: usize| {
        let t = k as f64 * std::f64::consts::TAU / 36.0;
        v(t.cos(), t.sin()) * (60.0 + 6.0 * (3.0 * t).cos())
    };
    for k in 0..36 {
        s.point(at(k), 0.0);
    }
    s.point(at(0), 0.5);
    s.cancel();
    let source = sketch(&s).elements.last().unwrap().id;
    crate::constrain::BUILT.with(|b| b.set(0));
    offset(&mut s, source, 3.0, v(0.0, 0.0));
    assert_eq!(s.error, None);
    // Per solver step a curve is built for each of the 72 values moved up
    // and down, not for each equation (there are hundreds).
    let built = crate::constrain::BUILT.with(|b| b.get());
    assert!(built > 0 && built < 4000, "{built} curves built");
    let copy = sketch(&s).elements.last().unwrap();
    let points = match &copy.curve {
        SketchEntity::Spline { points, .. } => points.len(),
        other => panic!("{other:?}"),
    };
    assert!(points <= 300, "{points} points in the copy");
}
