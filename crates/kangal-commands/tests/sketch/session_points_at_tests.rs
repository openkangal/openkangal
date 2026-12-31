// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points at the crossings of two curves and at the foot of a point
//! (docs/design/sketch-options.md, "Points at crossings").

use crate::command::FieldValue;
use crate::constrain::Drag;
use crate::parts::*;
use crate::session::Session;
use crate::sketch::{ElementId, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;

fn sketch(s: &Session) -> &Sketch {
    s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap()
}

fn begin(s: &mut Session, way: usize) {
    s.click_empty();
    run(s, "points_on_curve");
    let options = &[];
    let selected = way;
    s.set_field("poc_by", FieldValue::Choice { options, selected });
}

/// The standard points of the sketch.
fn points(s: &Session, from: usize) -> Vec<(ElementId, DVec2)> {
    let made = sketch(s).elements[from..].iter();
    made.filter_map(|e| match e.curve {
        SketchEntity::Point { p } => Some((e.id, p)),
        _ => None,
    })
    .collect()
}

fn drag(s: &mut Session, point: Ref, to: DVec2) {
    assert!(s.drag_start());
    s.drag(&[Drag { point, to }]);
    s.drag_end();
}

#[test]
fn points_at_the_crossings_of_two_circles() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    let a = circle(&mut s, v2(0.0, 0.0), 13.0);
    let b = circle(&mut s, v2(10.0, 0.0), 13.0);
    let before = sketch(&s).elements.len();
    begin(&mut s, 2);
    s.click_element(a, false);
    s.click_element(b, false);
    ok(&mut s, "crossings");
    let mut made = points(&s, before);
    made.sort_by(|x, y| y.1.y.total_cmp(&x.1.y));
    let [(up, p), (down, q)] = made[..] else {
        panic!("{made:?}");
    };
    assert!(p.distance(v2(5.0, 12.0)) < 1e-9, "{p}");
    assert!(q.distance(v2(5.0, -12.0)) < 1e-9, "{q}");
    // A centre moves: each stays on its side, on both circles.
    drag(&mut s, Ref::center(b), v2(16.0, 3.0));
    let curves = [a, b].map(|id| sketch(&s).element(id).unwrap().curve.clone());
    for (id, above) in [(up, true), (down, false)] {
        let at = sketch(&s).point(&Ref::start(id)).unwrap();
        assert_eq!(at.y > 0.0, above, "{at}");
        for c in &curves {
            assert!(crate::geom2::distance(c, at) < 1e-6);
        }
    }
}

#[test]
fn curves_apart_and_an_empty_box_are_said() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    let a = circle(&mut s, v2(0.0, 0.0), 5.0);
    let b = circle(&mut s, v2(30.0, 0.0), 5.0);
    begin(&mut s, 2);
    s.click_element(a, false);
    s.ok();
    assert_eq!(s.error, Some("err_poc_other"));
    s.click_element(b, false);
    s.ok();
    assert_eq!(s.error, Some("err_poc_no_crossing"));
    // The axis crosses it twice.
    activate_box(&mut s, "poc_other");
    s.click_point(Ref::H_AXIS, false);
    ok(&mut s, "with the axis");
    let made = points(&s, 2);
    assert_eq!(made.len(), 2);
    assert!(made
        .iter()
        .all(|(_, p)| p.y.abs() < 1e-9 && (p.x.abs() - 5.0).abs() < 1e-9));
}

#[test]
fn the_foot_of_a_point_stays_square() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    let base = line(&mut s, v2(0.0, 0.0), v2(40.0, 0.0));
    let free = point(&mut s, v2(12.0, 20.0));
    let before = sketch(&s).elements.len();
    begin(&mut s, 3);
    s.click_element(base, false);
    s.click_point(Ref::start(free), false);
    ok(&mut s, "foot");
    let made = points(&s, before);
    let [(foot, p)] = made[..] else {
        panic!("{made:?}");
    };
    assert!(p.distance(v2(12.0, 0.0)) < 1e-9, "{p}");
    let helper = sketch(&s).elements.last().unwrap();
    assert_eq!(helper.role, ElementRole::Construction);
    drag(&mut s, Ref::start(free), v2(25.0, 14.0));
    let sk = sketch(&s);
    let at = |r| sk.point(&r).unwrap();
    let along = at(Ref::end(base)) - at(Ref::start(base));
    let way = at(Ref::start(free)) - at(Ref::start(foot));
    assert!(way.dot(along).abs() < 1e-6 * along.length() * way.length());
    assert!(crate::geom2::distance(&sk.element(base).unwrap().curve, at(Ref::start(foot))) < 1e-6);
}

/// The place square to the point lies past the end of the line.
#[test]
fn a_foot_past_the_end_is_refused() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    let base = line(&mut s, v2(0.0, 0.0), v2(40.0, 0.0));
    let free = point(&mut s, v2(55.0, 20.0));
    begin(&mut s, 3);
    s.click_element(base, false);
    s.click_point(Ref::start(free), false);
    s.ok();
    assert_eq!(s.error, Some("err_poc_no_foot"));
}
