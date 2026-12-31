// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arcs and splines drawn on from another element, tangent to it, the symbol
//! of a line that touches a circle, and Trim of several elements.

use super::modify_tests::{arc, count, elements, line, near, sketch, sketcher, v};
use crate::command::{FieldValue, Hint};
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, Ref, SketchEntity};
use glam::DVec2;

fn draw(s: &mut Session, tool: &str, points: &[DVec2], tol: f64) -> ElementId {
    s.click_empty();
    assert!(s.run(tool));
    for p in points {
        s.point(*p, tol);
    }
    s.cancel();
    elements(s).last().unwrap().id
}

fn tangents(s: &Session) -> usize {
    count(s, |k| matches!(k, ConstraintKind::Tangent { .. }))
}

#[test]
fn an_arc_drawn_on_from_a_line_is_tangent_to_it() {
    let mut s = sketcher();
    let l = draw(&mut s, "line", &[v(0.0, 0.0), v(40.0, 0.0)], 0.0);
    // Nearly a half circle: a tenth of a millimetre off the smooth one.
    let a = draw(
        &mut s,
        "arc_3pt",
        &[v(40.0, 0.0), v(50.1, 10.0), v(40.0, 20.0)],
        0.5,
    );
    assert_eq!(tangents(&s), 1);
    let (c, start, ..) = arc(&s, a);
    let (p, q) = line(&s, l);
    assert!(near(start, q));
    assert!((c - q).dot(q - p).abs() < 1e-6, "smooth: {c}");
    // An arc that turns away from the line stays as it was drawn.
    draw(
        &mut s,
        "arc_3pt",
        &[v(0.0, 0.0), v(5.0, 9.0), v(0.0, 18.0)],
        0.5,
    );
    assert_eq!(tangents(&s), 1);
}

#[test]
fn a_spline_drawn_on_from_an_arc_is_tangent_to_it() {
    let mut s = sketcher();
    let a = draw(
        &mut s,
        "arc",
        &[v(0.0, 0.0), v(20.0, 0.0), v(0.0, 20.0)],
        0.0,
    );
    s.click_empty();
    assert!(s.run("spline"));
    // It leaves the arc's end at (0, 20) to the left, as the arc arrives.
    for p in [v(0.0, 20.0), v(-10.0, 20.0), v(-20.0, 20.0), v(-30.0, 26.0)] {
        s.point(p, 0.5);
    }
    let undo = s.cx.doc.undo_depth();
    s.double_click();
    assert_eq!(s.cx.doc.undo_depth(), undo, "one step with the spline");
    assert_eq!(tangents(&s), 1);
    let e = elements(&s).last().unwrap().clone();
    assert_ne!(e.id, a);
    let dir = crate::geom2::travel_dir(&e.curve, false, false).unwrap();
    let (c, _, end, ..) = arc(&s, a);
    assert!(dir.dot((end - c).normalize()).abs() < 1e-6, "{dir}");
}

#[test]
fn the_symbol_of_a_tangency_shows_before_the_click() {
    let mut s = sketcher();
    draw(&mut s, "circle", &[v(0.0, 0.0), v(10.0, 0.0)], 0.0);
    assert!(s.run("line"));
    s.point(v(-30.0, 10.4), 0.5);
    s.hover(v(0.3, 10.2), 0.5);
    assert_eq!(s.hints(), vec![Hint::Tangent]);
    s.hover(v(7.0, 7.1), 0.5);
    assert!(!s.hints().contains(&Hint::Tangent));
}

/// A comb of five bars selected, then cut by one slanted line.
#[test]
fn several_selected_elements_are_trimmed_by_one() {
    let mut s = sketcher();
    let bars: Vec<ElementId> = (0..5)
        .map(|k| {
            let x = 10.0 * f64::from(k);
            draw(&mut s, "line", &[v(x, 0.0), v(x, 30.0)], 0.0)
        })
        .collect();
    let cutter = draw(&mut s, "line", &[v(-5.0, 10.0), v(35.0, 18.0)], 0.0);
    for b in &bars {
        s.click_element(*b, true);
    }
    let undo = s.cx.doc.undo_depth();
    assert!(s.run("trim"));
    assert!(s.prompt().contains("cuts the selected ones"));
    s.point(v(15.0, 14.0), 0.5);
    assert!(s.prompt().contains("side that stays"));
    // The preview holds the lower parts, then the click keeps them.
    s.hover(v(20.0, 1.0), 0.5);
    let below = |c: &SketchEntity| matches!(c, SketchEntity::Line { a, b } if a.y.max(b.y) < 18.0);
    assert_eq!(s.rubber().iter().filter(|c| below(c)).count(), 4);
    s.point(v(20.0, 1.0), 0.5);
    assert_eq!(s.cx.doc.undo_depth(), undo + 1);
    // Four bars end on the slanted line; the fifth does not reach it.
    let lines: Vec<(DVec2, DVec2)> = elements(&s)
        .iter()
        .filter(|e| e.id != cutter)
        .map(|e| line(&s, e.id))
        .collect();
    assert_eq!(lines.len(), 5);
    for k in 0..5 {
        let x = 10.0 * f64::from(k);
        let (a, b) = lines
            .iter()
            .find(|(a, _)| (a.x - x).abs() < 1e-6)
            .expect("the bar");
        let top = if k == 4 { 30.0 } else { 11.0 + 0.2 * x };
        assert!((a.y.max(b.y) - top).abs() < 1e-6, "{k}: {a} {b}");
        assert!(a.y.min(b.y).abs() < 1e-6);
    }
    assert!(sketch(&s).links.is_empty());
    let joined = count(&s, |k| {
        matches!(k, ConstraintKind::Coincident { a, b }
            if a.element() == Some(cutter) || b.element() == Some(cutter))
    });
    assert_eq!(joined, 4, "each new end stays on the line");
}

#[test]
fn a_line_is_drawn_both_ways_from_its_middle() {
    let mut s = sketcher();
    assert!(s.run("line"));
    s.set_field("sk_line_symmetric", FieldValue::Bool(true));
    s.point(DVec2::ZERO, 0.5);
    s.set_live("lf_length", Some(FieldValue::Length(50.0)));
    s.set_live("lf_angle", Some(FieldValue::Angle(30f64.to_radians())));
    assert_eq!(s.active_id(), None);
    let id = elements(&s)[0].id;
    let (a, b) = line(&s, id);
    assert!(near(a, -b) && (a.distance(b) - 50.0).abs() < 1e-9);
    let middle = count(
        &s,
        |k| matches!(k, ConstraintKind::Midpoint { point, .. } if *point == Ref::ORIGIN),
    );
    assert_eq!(middle, 1);
    assert_eq!(count(&s, |k| k.value() == Some(50.0)), 1);
}

#[test]
fn a_circle_takes_a_typed_diameter() {
    let mut s = sketcher();
    assert!(s.run("circle"));
    s.point(v(10.0, 5.0), 0.0);
    s.set_live("lf_diameter", Some(FieldValue::Length(12.0)));
    assert_eq!(s.active_id(), None);
    let SketchEntity::Circle { radius, .. } = elements(&s)[0].curve else {
        panic!("a circle")
    };
    assert!((radius - 6.0).abs() < 1e-12);
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Diameter { value, .. } if *value == 12.0)
        ),
        1
    );
}
