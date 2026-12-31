// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corner over a chain, with full circles, and rectangles drawn round.

use super::modify_tests::{arc, count, elements, near, sketch, sketcher, v};
use crate::command::FieldValue;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, SketchEntity};
use glam::DVec2;
use std::f64::consts::PI;

fn draw(s: &mut Session, tool: &str, points: &[DVec2]) -> ElementId {
    s.click_empty();
    assert!(s.run(tool));
    for p in points {
        s.point(*p, 0.0);
    }
    s.cancel();
    elements(s).last().unwrap().id
}

fn arcs(s: &Session) -> Vec<(DVec2, f64)> {
    let all = elements(s);
    let round = all
        .iter()
        .filter(|e| matches!(e.curve, SketchEntity::Arc { .. }));
    round
        .map(|e| {
            let (c, _, _, r, _) = arc(s, e.id);
            (c, r)
        })
        .collect()
}

/// The area the sketch pads to, from the volume of a pad.
fn area(s: &mut Session) -> f64 {
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    let solid = &s.cx.build.shape(pad).expect("a solid").solid;
    crate::measure::solid_properties(solid).unwrap().volume / 10.0
}

#[test]
fn all_corners_of_a_selected_chain_are_rounded_with_one_dimension() {
    let mut s = sketcher();
    // An L profile: six corners.
    let c = [
        v(0.0, 0.0),
        v(60.0, 0.0),
        v(60.0, 20.0),
        v(20.0, 20.0),
        v(20.0, 50.0),
        v(0.0, 50.0),
    ];
    assert!(s.run("profile"));
    for p in c {
        s.point(p, 1e-6);
    }
    s.point(c[0], 1e-6);
    s.cancel();
    let ids: Vec<ElementId> = elements(&s).iter().map(|e| e.id).collect();
    assert_eq!(ids.len(), 6);
    s.click_empty();
    for id in &ids {
        s.click_element(*id, true);
    }
    let undo = s.cx.doc.undo_depth();
    assert!(s.run("corner"));
    s.hover(v(5.0, 5.0), 0.5);
    assert_eq!(s.rubber().len(), 6, "every corner is shown");
    s.set_live("lf_radius", Some(FieldValue::Length(4.0)));
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.doc.undo_depth(), undo + 1);
    let made = arcs(&s);
    assert_eq!(made.len(), 6);
    assert!(made.iter().all(|(_, r)| (r - 4.0).abs() < 1e-7), "{made:?}");
    assert!(made
        .iter()
        .any(|(c, _)| near(*c, v(16.0, 24.0)) || near(*c, v(24.0, 24.0))));
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Radius { .. })), 1);
    // Five corners lose r²(1 - π/4), the inner one gains it.
    let expected = 60.0 * 20.0 + 20.0 * 30.0 - 4.0 * 16.0 * (1.0 - PI / 4.0);
    let got = area(&mut s);
    assert!((got - expected).abs() < 1e-6 * expected, "{got} {expected}");
}

#[test]
fn a_circle_and_a_line_are_joined_and_the_circle_stays_whole() {
    let mut s = sketcher();
    let circle = draw(&mut s, "circle", &[v(0.0, 10.0), v(4.0, 10.0)]);
    let line = draw(&mut s, "line", &[v(-30.0, 0.0), v(30.0, 0.0)]);
    s.click_empty();
    assert!(s.run("corner"));
    s.click_element(line, false);
    s.click_element(circle, false);
    s.set_live("lf_radius", Some(FieldValue::Length(5.0)));
    if s.active_id().is_some() {
        // On both sides of the circle: the click says which.
        s.point(v(8.0, 5.0), 0.5);
    }
    assert_eq!(s.active_id(), None);
    assert!(matches!(
        sketch(&s).element(circle).unwrap().curve,
        SketchEntity::Circle { center, radius }
            if near(center, v(0.0, 10.0)) && (radius - 4.0).abs() < 1e-7
    ));
    let [(c, r)] = arcs(&s)[..] else {
        panic!("one arc")
    };
    assert!((r - 5.0).abs() < 1e-7 && (c.y - 5.0).abs() < 1e-6, "{c}");
    assert!((c.distance(v(0.0, 10.0)) - 9.0).abs() < 1e-6, "touches it");
    assert_eq!(
        count(&s, |k| matches!(k, ConstraintKind::Tangent { .. })),
        2
    );
}

#[test]
fn a_rectangle_is_drawn_with_round_corners() {
    for (tool, points) in [
        ("rectangle", vec![v(0.0, 0.0), v(40.0, 30.0)]),
        ("rectangle_centered", vec![v(0.0, 0.0), v(20.0, 15.0)]),
        (
            "rectangle_oriented",
            vec![v(0.0, 0.0), v(32.0, 24.0), v(14.0, 48.0)],
        ),
    ] {
        let mut s = sketcher();
        let undo = s.cx.doc.undo_depth();
        assert!(s.run(tool));
        s.set_field("sk_rectangle_radius", FieldValue::Length(6.0));
        for p in points {
            s.point(p, 0.0);
        }
        assert_eq!(s.cx.doc.undo_depth(), undo + 1, "{tool}");
        let made = arcs(&s);
        assert_eq!(made.len(), 4, "{tool}");
        assert!(made.iter().all(|(_, r)| (r - 6.0).abs() < 1e-7), "{tool}");
        // The next one keeps the radius until it is set to 0.
        assert!(s.run("rectangle"));
        let settings = s.tool_settings().unwrap();
        let kept = settings
            .field("sk_rectangle_radius")
            .map(|f| f.value.clone());
        assert_eq!(kept, Some(FieldValue::Length(6.0)));
        s.cancel();
        let got = area(&mut s);
        let expected = 1200.0 - 4.0 * 36.0 * (1.0 - PI / 4.0);
        assert!((got - expected).abs() < 1e-6 * expected, "{tool}: {got}");
    }
}
