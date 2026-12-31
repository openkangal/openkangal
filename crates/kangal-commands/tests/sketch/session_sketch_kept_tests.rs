// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a sketch keeps of how it was drawn, driven like a user: copies and
//! points spread along a curve, the foci of an ellipse, and segments aimed
//! from the contextual menu (docs/design/sketch-options.md,
//! docs/design/sketch-inference.md).

use crate::command::{AimKind, FieldValue, Hint};
use crate::constrain::focus::foci;
use crate::curve_steps::Run;
use crate::doc::FeatureId;
use crate::geom2;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, PatternLayout, Ref, Sketch, SketchEntity};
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

fn put(s: &mut Session, curve: SketchEntity) -> ElementId {
    let sk = s.cx.active_sketch.unwrap();
    let id = s.cx.doc.sketch_mut(sk).unwrap().add(curve);
    s.refresh();
    id
}

fn constrain(s: &mut Session, kind: ConstraintKind) {
    let kind = crate::constrain::on_current_branch(sketch(s), kind);
    let sk = s.cx.active_sketch.unwrap();
    s.cx.doc.sketch_mut(sk).unwrap().constrain(kind);
    s.refresh();
}

fn curve(s: &Session, id: ElementId) -> SketchEntity {
    sketch(s).element(id).unwrap().curve.clone()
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

fn oval(s: &mut Session, a: f64, b: f64) -> ElementId {
    put(
        s,
        SketchEntity::Ellipse {
            center: DVec2::ZERO,
            major: v(a, 0.0),
            minor: b,
            arc: None,
        },
    )
}

/// How far along `on`, as a share of its length, the points made after the
/// first `before` elements stand.
fn shares(s: &Session, on: ElementId, before: usize) -> Vec<f64> {
    let run = Run::of(&curve(s, on)).unwrap();
    (sketch(s).elements.iter().skip(before))
        .filter_map(|e| match e.curve {
            SketchEntity::Point { p } => {
                assert!(
                    geom2::distance(&curve(s, on), p) < 1e-6,
                    "{p} off the curve"
                );
                Some(run.nearest(p) / run.length())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn points_stay_evenly_spread_when_the_ellipse_changes() {
    let mut s = sketcher();
    let ring = oval(&mut s, 30.0, 20.0);
    let before = sketch(&s).elements.len();
    s.click_empty();
    assert!(s.run("points_on_curve"));
    s.click_element(ring, false);
    number(&mut s, "poc_number", 5);
    ok(&mut s);
    constrain(
        &mut s,
        ConstraintKind::SemiMinor {
            ellipse: Ref::curve(ring),
            value: 8.0,
        },
    );
    let SketchEntity::Ellipse { minor, .. } = curve(&s, ring) else {
        unreachable!()
    };
    assert!((minor - 8.0).abs() < 1e-6, "{minor}");
    let at = shares(&s, ring, before);
    assert_eq!(at.len(), 5);
    for w in at.windows(2) {
        let step = (w[1] - w[0]).rem_euclid(1.0);
        assert!((step - 0.2).abs() < 1e-5, "{at:?}");
    }
}

#[test]
fn points_without_the_ends_keep_their_place_on_a_spline() {
    let mut s = sketcher();
    assert!(s.run("spline"));
    for p in [v(0.0, 5.0), v(15.0, 25.0), v(40.0, 8.0), v(60.0, 30.0)] {
        s.point(p, 0.0);
    }
    s.double_click();
    let wave = sketch(&s).elements[0].id;
    let before = sketch(&s).elements.len();
    s.cancel();
    s.click_empty();
    assert!(s.run("points_on_curve"));
    s.click_element(wave, false);
    number(&mut s, "poc_number", 3);
    s.set_field("poc_ends", FieldValue::Bool(false));
    ok(&mut s);
    // The far end goes elsewhere: the quarters go with the curve.
    constrain(
        &mut s,
        ConstraintKind::DirectedDistance {
            a: Ref::end(wave),
            b: Ref::ORIGIN,
            value: 75.0,
            side: 1,
            dir: crate::sketch::Measure::Horizontal,
        },
    );
    for (k, share) in shares(&s, wave, before).iter().enumerate() {
        let want = (k + 1) as f64 / 4.0;
        assert!((share - want).abs() < 1e-5, "{k}: {share}");
    }
}

#[test]
fn copies_along_an_ellipse_are_spread_again_and_edited() {
    let mut s = sketcher();
    let ring = oval(&mut s, 30.0, 20.0);
    let hole = put(
        &mut s,
        SketchEntity::Circle {
            center: v(30.0, 0.0),
            radius: 2.0,
        },
    );
    s.click_empty();
    s.click_element(hole, false);
    assert!(s.run("sketch_pattern"));
    choose(&mut s, "skp_type", 2);
    s.click_element(ring, false);
    number(&mut s, "skp_curve_number", 6);
    ok(&mut s);
    let pattern = |s: &Session| {
        let mut all = sketch(s).constraints.iter();
        let found = all.find(|c| matches!(c.kind, ConstraintKind::Pattern { .. }));
        found.unwrap().clone()
    };
    let ConstraintKind::Pattern { layout, copies, .. } = pattern(&s).kind else {
        unreachable!()
    };
    assert!(matches!(layout, PatternLayout::Curve { .. }));
    assert_eq!(copies.len(), 5);
    let centres = |s: &Session| -> Vec<f64> {
        let run = Run::of(&curve(s, ring)).unwrap();
        let circles = sketch(s).elements.iter().filter_map(|e| match e.curve {
            SketchEntity::Circle { center, .. } => Some(center),
            _ => None,
        });
        circles.map(|c| run.nearest(c) / run.length()).collect()
    };
    let even = |at: &[f64], step: f64| {
        for w in at.windows(2) {
            let d = (w[1] - w[0]).rem_euclid(1.0);
            assert!((d - step).abs() < 1e-5, "{at:?}");
        }
    };
    constrain(
        &mut s,
        ConstraintKind::SemiMinor {
            ellipse: Ref::curve(ring),
            value: 45.0,
        },
    );
    even(&centres(&s), 1.0 / 6.0);
    // Its definition shows what was chosen, and takes another number.
    s.edit_constraint(pattern(&s).id);
    assert!(matches!(
        s.dialog_row("skp_curve_number").unwrap().value,
        FieldValue::Integer { value: 6, .. }
    ));
    number(&mut s, "skp_curve_number", 4);
    ok(&mut s);
    assert_eq!(centres(&s).len(), 4);
    even(&centres(&s), 0.25);
}

#[test]
fn an_ellipse_keeps_the_foci_it_was_drawn_from() {
    let mut s = sketcher();
    let f = put(&mut s, SketchEntity::Point { p: v(-20.0, 0.0) });
    s.click_empty();
    assert!(s.run("ellipse_foci"));
    s.set_field("ellipse_keep_foci", FieldValue::Bool(true));
    for p in [v(-20.0, 0.0), v(20.0, 0.0), v(5.0, 30.0)] {
        s.point(p, 0.0);
    }
    s.cancel();
    let held: Vec<Ref> = (sketch(&s).constraints.iter())
        .filter_map(|c| match c.kind {
            ConstraintKind::Focus { point, .. } => Some(point),
            _ => None,
        })
        .collect();
    assert_eq!(held.len(), 2, "{:?}", sketch(&s).constraints);
    assert_eq!(held[0].element(), Some(f));
    // One focus moves: the ellipse goes with it.
    let g = held[1];
    constrain(
        &mut s,
        ConstraintKind::DirectedDistance {
            a: g,
            b: Ref::ORIGIN,
            value: 26.0,
            side: 1,
            dir: crate::sketch::Measure::Horizontal,
        },
    );
    let ellipse = sketch(&s).elements.iter().find_map(|e| foci(&e.curve));
    let ellipse = ellipse.unwrap();
    for r in held {
        let p = sketch(&s).point(&r).unwrap();
        assert!(ellipse.iter().any(|q| q.distance(p) < 1e-6), "{p}");
    }
}

#[test]
fn a_line_is_aimed_at_what_is_under_the_menu() {
    let mut s = sketcher();
    let slant = put(
        &mut s,
        SketchEntity::Line {
            a: v(0.0, 40.0),
            b: v(40.0, 60.0),
        },
    );
    let ring = put(
        &mut s,
        SketchEntity::Circle {
            center: v(60.0, -20.0),
            radius: 10.0,
        },
    );
    s.click_empty();
    assert!(s.run("line"));
    assert!(!s.can_aim(), "no segment yet");
    s.point(v(-30.0, -7.0), 0.0);
    assert!(s.can_aim());
    s.menu_opened_at(v(21.0, 49.0));
    s.aim_snap(AimKind::Perpendicular);
    assert_eq!(s.hints(), vec![Hint::Perpendicular]);
    s.point(v(-45.0, 30.0), 0.0);
    s.cancel();
    let made = sketch(&s).elements.last().unwrap().id;
    let (a, b) = geom2::ends(&curve(&s, made)).unwrap();
    assert!((b - a).dot(v(2.0, 1.0)).abs() < 1e-9);
    let square = |c: &crate::sketch::Constraint| {
        matches!(c.kind, ConstraintKind::Perpendicular { a, b, .. }
            if a == Ref::curve(slant) && b == Ref::curve(made))
    };
    assert!(sketch(&s).constraints.iter().any(square));
    // Tangent: the end is the point of contact on the cursor's side.
    assert!(s.run("line"));
    s.point(v(0.0, -25.0), 0.0);
    s.menu_opened_at(v(60.0, -9.0));
    s.aim_snap(AimKind::Tangent);
    s.point(v(55.0, -2.0), 0.0);
    s.cancel();
    let made = sketch(&s).elements.last().unwrap().id;
    let (a, b) = geom2::ends(&curve(&s, made)).unwrap();
    assert!((b.distance(v(60.0, -20.0)) - 10.0).abs() < 1e-7 && b.y > -20.0);
    assert!((b - a).dot(b - v(60.0, -20.0)).abs() < 1e-6);
    let touches = |c: &crate::sketch::Constraint| {
        matches!(c.kind, ConstraintKind::Tangent { a, b, .. }
            if a == Ref::curve(made) && b == Ref::curve(ring))
    };
    assert!(sketch(&s).constraints.iter().any(touches));
    // From inside the circle no line touches it.
    assert!(s.run("line"));
    s.point(v(62.0, -21.0), 0.0);
    s.menu_opened_at(v(60.0, -9.0));
    s.aim_snap(AimKind::Tangent);
    assert_eq!(s.notice, Some("err_aim_no_touch"));
    assert!(!s.snap_is_held());
}

#[test]
fn a_connection_bends_as_the_curves_it_joins() {
    let mut s = sketcher();
    let arc = put(
        &mut s,
        SketchEntity::Arc {
            center: v(0.0, 20.0),
            start: v(0.0, 0.0),
            end: v(20.0, 20.0),
        },
    );
    let straight = put(
        &mut s,
        SketchEntity::Line {
            a: v(60.0, 60.0),
            b: v(90.0, 60.0),
        },
    );
    s.click_empty();
    assert!(s.run("sketch_connect"));
    choose(&mut s, "connect_type", 1);
    choose(&mut s, "connect_continuity", 2);
    s.set_field("connect_tension1", FieldValue::Number(1.5));
    s.point(v(20.0, 20.0), 0.1);
    s.point(v(60.0, 60.0), 0.1);
    let spline = sketch(&s).elements.last().unwrap().id;
    let bends = |s: &Session| {
        let free = crate::curve_offset::FreeCurve::of(&curve(s, spline)).unwrap();
        let [a, b] = free.domain();
        (free.curvature(a), free.curvature(b), free.tangent(a))
    };
    let (first, last, way) = bends(&s);
    assert!((first - 1.0 / 20.0).abs() < 1e-6, "{first}");
    assert!(last.abs() < 1e-6, "{last}");
    assert!(way.distance(DVec2::Y) < 1e-6, "{way}");
    // A smaller arc bends the spline more.
    constrain(
        &mut s,
        ConstraintKind::Radius {
            circle: Ref::curve(arc),
            value: 12.0,
        },
    );
    let (first, last, _) = bends(&s);
    assert!((first - 1.0 / 12.0).abs() < 1e-6, "{first}");
    assert!(last.abs() < 1e-6);
    let held = (sketch(&s).constraints.iter())
        .filter(|c| matches!(c.kind, ConstraintKind::SameCurvature { .. }))
        .count();
    assert_eq!(held, 2);
    assert!(sketch(&s).element(straight).is_some());
}

/// The kept part of a projected ellipse and spline goes with the part.
#[test]
fn pieces_of_projections_are_held_on_them() {
    use crate::sketch::LinkKind;
    let mut s = sketcher();
    let ring = oval(&mut s, 30.0, 20.0);
    let cut = put(
        &mut s,
        SketchEntity::Line {
            a: v(0.0, -40.0),
            b: v(0.0, 40.0),
        },
    );
    // Linked to an edge that is not there: it keeps its curve, and its place.
    let sk = s.cx.active_sketch.unwrap();
    let plane = id_of(&s, "yz plane");
    let sketch_mut = s.cx.doc.sketch_mut(sk).unwrap();
    sketch_mut.links.push(crate::sketch::Link {
        element: ring,
        kind: LinkKind::Projection,
        source: crate::doc::Reference::Plane(plane),
    });
    let _ = cut;
    s.click_empty();
    assert!(s.run("quick_trim"));
    s.point(v(-30.0, 0.0), 0.5);
    s.cancel();
    let kept = sketch(&s).elements.iter().find(|e| {
        matches!(e.curve, SketchEntity::Ellipse { arc: Some(_), .. }) && !sketch(&s).is_linked(e.id)
    });
    let kept = Ref::curve(kept.expect("the kept half").id);
    let tied = |kind: fn(&ConstraintKind) -> bool| {
        let mut all = sketch(&s).constraints.iter();
        all.any(|c| kind(&c.kind) && c.kind.refs().contains(&kept))
    };
    assert!(tied(|k| matches!(k, ConstraintKind::Concentric { .. })));
    assert!(tied(|k| matches!(k, ConstraintKind::Parallel { .. })));
    assert!(tied(|k| matches!(k, ConstraintKind::Equal { .. })));
}
