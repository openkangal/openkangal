// SPDX-License-Identifier: AGPL-3.0-or-later
//! Polygon (sides, inscribed / circumscribed) and Offset (propagation, both
//! sides) as settings of the tool, and a first click that survives a switch of
//! mode.

use super::modify_tests::{
    assert_consistent, count, curve, elements, ids, kinds, line, near, rectangle, sketch, sketcher,
    solved, v,
};
use crate::command::FieldValue;
use crate::constrain::on_current_branch;
use crate::session::{Session, MODE_ROW};
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::Status;
use std::f64::consts::PI;

fn number(n: usize) -> FieldValue {
    FieldValue::Integer {
        value: n as i64,
        min: 3,
        max: 64,
    }
}

fn choice(s: &Session, key: &str) -> (&'static [&'static str], usize) {
    match s.tool_settings().unwrap().field(key).unwrap().value {
        FieldValue::Choice { options, selected } => (options, selected),
        other => panic!("{key}: {other:?}"),
    }
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    let (options, _) = choice(s, key);
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn redundant(s: &Session) -> usize {
    let solved = s.sketch_solved.as_ref().unwrap();
    solved.redundant.len() + solved.conflicting.len()
}

fn lines(s: &Session) -> Vec<(DVec2, DVec2)> {
    elements(s)
        .iter()
        .filter_map(|e| match e.curve {
            SketchEntity::Line { a, b } if e.role == ElementRole::Standard => Some((a, b)),
            _ => None,
        })
        .collect()
}

// ---- Polygon ---------------------------------------------------------------------

fn polygon(s: &mut Session, sides: usize, circumscribed: bool, second: (f64, f64)) {
    assert!(s.run("polygon"));
    s.set_field("polygon_sides", number(sides));
    choose(s, "polygon_base", usize::from(circumscribed));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(second.0, second.1), 0.0);
    assert_eq!(s.active_id(), None);
}

#[test]
fn a_polygon_of_any_sides_is_closed_regular_and_solvable_in_both_modes() {
    for sides in [3usize, 4, 5, 8, 17] {
        for circumscribed in [false, true] {
            let mut s = sketcher();
            polygon(&mut s, sides, circumscribed, (10.0, 0.0));
            let what = format!("{sides} sides, circumscribed {circumscribed}");
            let l = lines(&s);
            assert_eq!(l.len(), sides, "{what}");
            // Closed, and all sides equal.
            for i in 0..sides {
                assert!(near(l[i].1, l[(i + 1) % sides].0), "{what}");
                let side = l[0].0.distance(l[0].1);
                assert!((l[i].0.distance(l[i].1) - side).abs() < 1e-9, "{what}");
            }
            // The click is the corner, or the middle of side 0.
            if circumscribed {
                assert!(near((l[0].0 + l[0].1) / 2.0, v(10.0, 0.0)), "{what}");
                let r = 10.0 / (std::f64::consts::PI / sides as f64).cos();
                assert!((l[0].0.length() - r).abs() < 1e-9, "{what}");
            } else {
                assert!(near(l[0].0, v(10.0, 0.0)), "{what}");
            }
            // A construction circle through every corner.
            let helper = elements(&s)
                .into_iter()
                .find(|e| e.role == ElementRole::Construction)
                .unwrap();
            let SketchEntity::Circle { radius, .. } = helper.curve else {
                panic!("{what}");
            };
            assert!(
                l.iter().all(|p| (p.0.length() - radius).abs() < 1e-9),
                "{what}"
            );
            let summary = crate::commands::summarize(sketch(&s));
            assert_eq!(summary.closed_profiles, 1, "{what}");
            // Solvable: nothing redundant, nothing in conflict.
            assert_ne!(solved(&s).0, Status::Inconsistent, "{what}");
            assert_eq!(redundant(&s), 0, "{what}");
            assert_eq!(
                kinds(&s)
                    .iter()
                    .filter(|k| matches!(k, ConstraintKind::Equal { .. }))
                    .count(),
                sides - 1,
                "{what}"
            );
            // One undo step.
            s.run("undo");
            assert!(elements(&s).is_empty(), "{what}");
        }
    }
}

#[test]
fn a_polygon_with_a_typed_radius_keeps_only_its_turn_free() {
    for (sides, circumscribed) in [(5usize, false), (5, true), (8, true)] {
        let mut s = sketcher();
        assert!(s.run("polygon"));
        s.set_field("polygon_sides", number(sides));
        choose(&mut s, "polygon_base", usize::from(circumscribed));
        s.point(v(0.0, 0.0), 0.0);
        s.set_live("lf_radius", Some(FieldValue::Length(10.0)));
        s.set_live("lf_angle", Some(FieldValue::Angle(0.0)));
        assert_eq!(s.active_id(), None);
        // The centre is on the origin, the radius is dimensioned: the turn
        // remains.
        assert_eq!(solved(&s), (Status::Under, 1), "{sides} {circumscribed}");
        assert_eq!(redundant(&s), 0);
        // Inscribed: the corners' circle has the typed radius. Circumscribed:
        // the typed value is the distance from the centre to a side, the
        // radius of the circle the polygon is drawn around, and the dimension
        // reads it.
        let typed = kinds(&s).into_iter().find_map(|k| match k {
            ConstraintKind::Radius { value, .. } if !circumscribed => Some(value),
            ConstraintKind::Distance { a, value, .. }
                if circumscribed && a.part == crate::sketch::Part::Center =>
            {
                Some(value)
            }
            _ => None,
        });
        assert_eq!(typed, Some(10.0), "{sides} {circumscribed}");
        if circumscribed {
            let mid = |l: (DVec2, DVec2)| (l.0 + l.1) / 2.0;
            for id in &ids(&s)[..sides] {
                let d = mid(line(&s, *id)).length();
                assert!((d - 10.0).abs() < 1e-9, "apothem {d}");
            }
        }
    }
}

#[test]
fn polygon_settings_are_rows_clamped_and_remembered() {
    let mut s = sketcher();
    assert!(s.run("polygon"));
    let settings = s.tool_settings().unwrap();
    assert_eq!(settings.rows.len(), 2);
    assert_eq!(
        settings.field("polygon_sides").unwrap().value,
        FieldValue::Integer {
            value: 6,
            min: 3,
            max: 64
        }
    );
    assert_eq!(choice(&s, "polygon_base").1, 0);
    // The rarely used row is under More, and found like the others.
    assert_eq!(settings.more.len(), 1);
    assert_eq!(settings.more[0].key, "polygon_constrain");
    s.set_field(
        "polygon_sides",
        FieldValue::Integer {
            value: 2,
            min: 3,
            max: 64,
        },
    );
    assert_eq!(
        s.tool_settings()
            .unwrap()
            .field("polygon_sides")
            .unwrap()
            .value,
        FieldValue::Integer {
            value: 3,
            min: 3,
            max: 64
        }
    );
    s.set_field(
        "polygon_sides",
        FieldValue::Integer {
            value: 500,
            min: 3,
            max: 64,
        },
    );
    assert_eq!(
        s.tool_settings()
            .unwrap()
            .field("polygon_sides")
            .unwrap()
            .value,
        FieldValue::Integer {
            value: 64,
            min: 3,
            max: 64
        }
    );
    s.set_field("polygon_sides", number(7));
    choose(&mut s, "polygon_base", 1);
    s.cancel();
    // The last values stay while the session runs.
    assert!(s.run("polygon"));
    assert_eq!(
        s.tool_settings()
            .unwrap()
            .field("polygon_sides")
            .unwrap()
            .value,
        FieldValue::Integer {
            value: 7,
            min: 3,
            max: 64
        }
    );
    assert_eq!(choice(&s, "polygon_base").1, 1);
}

#[test]
fn the_first_click_of_a_polygon_survives_a_change_of_type() {
    let mut s = sketcher();
    assert!(s.run("polygon"));
    s.point(v(3.0, 4.0), 0.0);
    choose(&mut s, "polygon_base", 1);
    s.set_field("polygon_sides", number(4));
    assert_eq!(s.active_id(), Some("polygon"));
    s.point(v(3.0, 9.0), 0.0);
    assert_eq!(s.active_id(), None);
    let l = lines(&s);
    assert_eq!(l.len(), 4);
    // Side 0 has its middle at the second click, the centre is the first.
    assert!(near((l[0].0 + l[0].1) / 2.0, v(3.0, 9.0)));
    let circle = elements(&s)
        .into_iter()
        .find_map(|e| match e.curve {
            SketchEntity::Circle { center, .. } => Some(center),
            _ => None,
        })
        .unwrap();
    assert!(near(circle, v(3.0, 4.0)));
}

#[test]
fn polygon_without_constraints_draws_plain_closed_lines() {
    let mut s = sketcher();
    assert!(s.run("polygon"));
    s.set_field("polygon_constrain", FieldValue::Bool(false));
    s.set_field("polygon_sides", number(5));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(10.0, 0.0), 0.0);
    assert_eq!(elements(&s).len(), 5, "no construction circle");
    assert_eq!(
        kinds(&s)
            .iter()
            .filter(|k| matches!(k, ConstraintKind::Equal { .. }))
            .count(),
        0
    );
    assert_eq!(crate::commands::summarize(sketch(&s)).closed_profiles, 1);
}

#[test]
fn polygon_is_found_by_its_old_name_and_by_polygon() {
    let s = Session::new();
    for q in ["polygon", "hexagon", "HEXAGON"] {
        assert!(s.search_tools(q).iter().any(|h| h.id == "polygon"), "{q}");
    }
}

#[test]
fn polygon_rows_are_set_through_set_field_like_the_others() {
    // The MCP server sets rows with set_field; a row that is not there is
    // ignored.
    let mut s = sketcher();
    assert!(s.run("polygon"));
    s.set_field("no_such_row", FieldValue::Number(9.0));
    assert_eq!(
        s.tool_settings()
            .unwrap()
            .field("polygon_sides")
            .unwrap()
            .value,
        FieldValue::Integer {
            value: 6,
            min: 3,
            max: 64
        }
    );
}

// ---- a first click across a mode switch ------------------------------------------

#[test]
fn a_first_click_that_means_the_same_in_the_next_mode_is_kept() {
    let mut s = sketcher();
    // Rectangle's corner is Oriented Rectangle's first corner.
    assert!(s.run("rectangle"));
    s.point(v(2.0, 3.0), 0.0);
    assert!(s.switch_mode("rectangle_oriented"));
    s.point(v(12.0, 3.0), 0.0);
    s.point(v(12.0, 9.0), 0.0);
    assert_eq!(s.active_id(), None);
    let l = lines(&s);
    assert_eq!(l.len(), 4);
    assert!(near(l[0].0, v(2.0, 3.0)) && near(l[0].1, v(12.0, 3.0)));

    // Three Point Arc's start is the start with limits.
    let mut s = sketcher();
    assert!(s.run("arc_3pt"));
    s.point(v(0.0, 0.0), 0.0);
    assert!(s.switch_mode("arc_3pt_limits"));
    s.point(v(10.0, 0.0), 0.0);
    s.point(v(5.0, 5.0), 0.0);
    assert_eq!(elements(&s).len(), 1);

    // A rectangle's first click is kept in all three modes, a corner or the
    // centre (it is where the rectangle is anchored).
    let mut s = sketcher();
    assert!(s.run("rectangle"));
    s.point(v(2.0, 3.0), 0.0);
    assert!(s.switch_mode("rectangle_centered"));
    s.point(v(6.0, 8.0), 0.0);
    assert_eq!(s.active_id(), None);
    // The centre is (2, 3): the rectangle spans x -2..6, y -2..8.
    let l = lines(&s);
    assert_eq!(l.len(), 4);
    let pts: Vec<DVec2> = l.iter().flat_map(|e| [e.0, e.1]).collect();
    let span = |f: fn(&DVec2) -> f64| {
        let lo = pts.iter().map(f).fold(f64::MAX, f64::min);
        let hi = pts.iter().map(f).fold(f64::MIN, f64::max);
        (lo, hi)
    };
    assert_eq!(span(|p| p.x), (-2.0, 6.0));
    assert_eq!(span(|p| p.y), (-2.0, 8.0));

    // Centered -> Oriented -> Rectangle keeps the point too.
    let mut s = sketcher();
    assert!(s.run("rectangle_centered"));
    s.point(v(2.0, 3.0), 0.0);
    assert!(s.switch_mode("rectangle_oriented"));
    assert!(s.switch_mode("rectangle"));
    s.point(v(7.0, 9.0), 0.0);
    let l = lines(&s);
    assert_eq!(l.len(), 4);
    assert!(l
        .iter()
        .any(|e| near(e.0, v(2.0, 3.0)) || near(e.1, v(2.0, 3.0))));

    // Circle and Three Point Circle keep the point, both ways.
    let mut s = sketcher();
    assert!(s.run("circle"));
    s.point(v(1.0, 1.0), 0.0);
    choose(&mut s, MODE_ROW, 1);
    assert_eq!(s.active_id(), Some("circle_3pt"));
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the second point of the circle"
    );
    choose(&mut s, MODE_ROW, 0);
    assert_eq!(s.active_id(), Some("circle"));
    assert_eq!(s.prompt(), "Select a point or click to define the radius");

    // Where the first click means another thing (an arc's centre is not its
    // start), the point is dropped.
    let mut s = sketcher();
    assert!(s.run("arc"));
    s.point(v(0.0, 0.0), 0.0);
    assert!(s.switch_mode("arc_3pt"));
    assert!(elements(&s).is_empty());
    assert_eq!(
        s.prompt(),
        "Select a point or click to locate the start point of the arc"
    );
}

// ---- Offset ----------------------------------------------------------------------

fn draw_line(s: &mut Session, a: (f64, f64), b: (f64, f64)) -> ElementId {
    assert!(s.run("line"));
    s.point(v(a.0, a.1), 0.0);
    s.point(v(b.0, b.1), 0.0);
    *ids(s).last().unwrap()
}

const NONE: usize = 0;
const TANGENT: usize = 1;
const POINT: usize = 2;

fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == key)
        .unwrap()
        .value
}

fn offset(s: &mut Session, element: ElementId, propagation: usize, distance: f64, click: DVec2) {
    s.click_element(element, false);
    assert!(s.run("offset"));
    let FieldValue::Choice { options, .. } = field(s, "f_propagation") else {
        panic!("no propagation row");
    };
    s.set_field(
        "f_propagation",
        FieldValue::Choice {
            options,
            selected: propagation,
        },
    );
    s.set_field("f_distance", FieldValue::Length(distance));
    s.point(click, 0.0);
}

fn bounds(points: &[DVec2]) -> (DVec2, DVec2) {
    let min = points.iter().fold(DVec2::splat(f64::MAX), |m, p| m.min(*p));
    let max = points.iter().fold(DVec2::splat(f64::MIN), |m, p| m.max(*p));
    (min, max)
}

fn assert_connected(l: &[(DVec2, DVec2)]) {
    for i in 0..l.len() {
        assert!(near(l[i].1, l[(i + 1) % l.len()].0), "{l:?}");
    }
}

#[test]
fn offset_rows_are_in_its_dialog() {
    let mut s = sketcher();
    assert!(s.run("offset"));
    let FieldValue::Choice { options, selected } = field(&s, "f_propagation") else {
        panic!()
    };
    assert_eq!(selected, 0);
    assert_eq!(options.len(), 3);
    assert_eq!(field(&s, "f_both_sides"), FieldValue::Bool(false));
    s.set_field("f_both_sides", FieldValue::Bool(true));
    assert_eq!(field(&s, "f_both_sides"), FieldValue::Bool(true));
}

#[test]
fn a_rectangle_is_offset_as_a_chain_outwards_and_inwards() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 20.0, 10.0);
    // Outwards: the click below the bottom side.
    offset(&mut s, r[0], POINT, 2.0, v(10.0, -5.0));
    // Four new sides, the preview shows them, they meet in sharp corners.
    assert_eq!(s.rubber().len(), 4);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(ids(&s).len(), 8);
    let new: Vec<_> = ids(&s)[4..].iter().map(|id| line(&s, *id)).collect();
    assert_connected(&new);
    let points: Vec<DVec2> = new.iter().flat_map(|l| [l.0, l.1]).collect();
    let (min, max) = bounds(&points);
    assert!(
        near(min, v(-2.0, -2.0)) && near(max, v(22.0, 12.0)),
        "{min} {max}"
    );
    assert_eq!(
        kinds(&s)
            .iter()
            .filter(|k| matches!(k, ConstraintKind::Offset { value, links } if (*value - 2.0).abs() < 1e-9 && links.len() == 4))
            .count(),
        1
    );
    assert_ne!(solved(&s).0, Status::Inconsistent);
    assert_eq!(redundant(&s), 0);
    assert_consistent(&s);
    // One undo step takes them all.
    s.run("undo");
    assert_eq!(ids(&s).len(), 4);

    // Inwards: the click inside, from another side of the rectangle.
    offset(&mut s, r[1], POINT, 2.0, v(15.0, 5.0));
    s.ok();
    let new: Vec<_> = ids(&s)[4..].iter().map(|id| line(&s, *id)).collect();
    assert_connected(&new);
    let points: Vec<DVec2> = new.iter().flat_map(|l| [l.0, l.1]).collect();
    let (min, max) = bounds(&points);
    assert!(
        near(min, v(2.0, 2.0)) && near(max, v(18.0, 8.0)),
        "{min} {max}"
    );
    assert_eq!(redundant(&s), 0);
    assert_consistent(&s);
}

#[test]
fn without_propagation_only_the_picked_element_is_offset() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 20.0, 10.0);
    offset(&mut s, r[0], NONE, 2.0, v(10.0, -5.0));
    s.ok();
    assert_eq!(ids(&s).len(), 5);
    assert_eq!(line(&s, ids(&s)[4]), (v(0.0, -2.0), v(20.0, -2.0)));
}

#[test]
fn both_sides_make_two_copies() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 20.0, 10.0);
    s.click_element(r[0], false);
    assert!(s.run("offset"));
    s.set_field("f_both_sides", FieldValue::Bool(true));
    s.set_field("f_distance", FieldValue::Length(3.0));
    s.point(v(10.0, -5.0), 0.0);
    s.ok();
    assert_eq!(ids(&s).len(), 6);
    let mut ys: Vec<f64> = ids(&s)[4..].iter().map(|id| line(&s, *id).0.y).collect();
    ys.sort_by(f64::total_cmp);
    assert_eq!(ys, vec![-3.0, 3.0]);

    // As a chain: an outer and an inner rectangle.
    let mut s = sketcher();
    let r = rectangle(&mut s, 20.0, 10.0);
    s.click_element(r[0], false);
    assert!(s.run("offset"));
    let FieldValue::Choice { options, .. } = field(&s, "f_propagation") else {
        panic!()
    };
    s.set_field(
        "f_propagation",
        FieldValue::Choice {
            options,
            selected: POINT,
        },
    );
    s.set_field("f_both_sides", FieldValue::Bool(true));
    s.set_field("f_distance", FieldValue::Length(2.0));
    s.point(v(10.0, -5.0), 0.0);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(ids(&s).len(), 12);
    let sizes: Vec<f64> = [4usize, 8]
        .iter()
        .map(|&from| {
            let l: Vec<_> = ids(&s)[from..from + 4]
                .iter()
                .map(|id| line(&s, *id))
                .collect();
            let points: Vec<DVec2> = l.iter().flat_map(|p| [p.0, p.1]).collect();
            let (min, max) = bounds(&points);
            (max - min).x
        })
        .collect();
    assert!(sizes.contains(&24.0) && sizes.contains(&16.0), "{sizes:?}");
    assert_eq!(redundant(&s), 0);
}

/// A slot: two lines and two arcs, tangent at the four joints, from the
/// Elongated Hole tool (its construction axis is not part of the chain).
fn slot(s: &mut Session) {
    assert!(s.run("elongated_hole"));
    s.point(v(0.0, 0.0), 0.0);
    s.set_live("lf_length", Some(FieldValue::Length(30.0)));
    s.set_live("lf_angle", Some(FieldValue::Angle(0.0)));
    s.hover(v(12.0, 8.0), 0.0);
    s.set_live("lf_radius", Some(FieldValue::Length(5.0)));
    assert_eq!(s.active_id(), None);
}

#[test]
fn a_slot_is_offset_along_its_tangent_chain() {
    let mut s = sketcher();
    slot(&mut s);
    let first = ids(&s)[0];
    assert_eq!(ids(&s).len(), 5);
    // Without propagation: one line. With tangent propagation: the whole
    // outline, from any element, but not the construction axis.
    offset(&mut s, first, TANGENT, 2.0, v(15.0, -9.0));
    assert_eq!(s.rubber().len(), 4);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(ids(&s).len(), 9);
    let new = &ids(&s)[5..];
    // Outwards: lines at y = -7 and 7, arcs of radius 7 about the same
    // centres, all connected.
    let mut radii = 0;
    for id in new {
        match curve(&s, *id) {
            SketchEntity::Line { a, b } => {
                assert!((a.y.abs() - 7.0).abs() < 1e-9 && (b.y.abs() - 7.0).abs() < 1e-9)
            }
            SketchEntity::Arc { center, start, end } => {
                radii += 1;
                assert!((start.distance(center) - 7.0).abs() < 1e-9);
                assert!((end.distance(center) - 7.0).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(radii, 2);
    // Every new end meets another new end.
    let mut points: Vec<DVec2> = Vec::new();
    for id in new {
        match curve(&s, *id) {
            SketchEntity::Line { a, b } => points.extend([a, b]),
            SketchEntity::Arc { start, end, .. } => points.extend([start, end]),
            _ => {}
        }
    }
    for p in &points {
        assert_eq!(points.iter().filter(|q| near(**q, *p)).count(), 2, "{p}");
    }
    assert_ne!(solved(&s).0, Status::Inconsistent);
    assert_eq!(redundant(&s), 0);
    assert_consistent(&s);
    s.run("undo");
    assert_eq!(ids(&s).len(), 5);

    // Inwards, from an arc.
    let arc = ids(&s)[1];
    offset(&mut s, arc, TANGENT, 2.0, v(30.0, 0.0));
    s.ok();
    assert_eq!(s.error, None);
    for id in &ids(&s)[5..] {
        if let SketchEntity::Line { a, .. } = curve(&s, *id) {
            assert!((a.y.abs() - 3.0).abs() < 1e-9);
        }
    }
    assert_eq!(redundant(&s), 0);
}

#[test]
fn tangent_propagation_stops_at_a_corner_and_point_propagation_does_not() {
    let mut s = sketcher();
    // An L of two lines meeting in a corner.
    let a = draw_line(&mut s, (0.0, 0.0), (10.0, 0.0));
    let _b = draw_line(&mut s, (10.0, 0.0), (10.0, 10.0));
    offset(&mut s, a, TANGENT, 1.0, v(5.0, -3.0));
    assert_eq!(s.rubber().len(), 1);
    s.ok();
    assert_eq!(ids(&s).len(), 3);
    s.run("undo");
    offset(&mut s, a, POINT, 1.0, v(5.0, -3.0));
    assert_eq!(s.rubber().len(), 2);
    s.ok();
    assert_eq!(ids(&s).len(), 4);
    let (l1, l2) = (line(&s, ids(&s)[2]), line(&s, ids(&s)[3]));
    // The corner is trimmed or extended to where the offsets meet.
    assert!(
        near(l1.0, v(0.0, -1.0)) && near(l1.1, v(11.0, -1.0)),
        "{l1:?}"
    );
    assert!(
        near(l2.0, v(11.0, -1.0)) && near(l2.1, v(11.0, 10.0)),
        "{l2:?}"
    );
    assert_eq!(redundant(&s), 0);
}

#[test]
fn an_offset_that_cannot_be_built_is_refused_with_a_message() {
    let mut s = sketcher();
    let r = rectangle(&mut s, 20.0, 10.0);
    // Inwards by more than half the height: the long sides would cross.
    offset(&mut s, r[0], POINT, 7.0, v(10.0, 5.0));
    assert!(s.rubber().is_empty());
    s.ok();
    assert_eq!(s.error, Some("err_offset_chain"));
    assert_eq!(s.active_id(), Some("offset"), "the dialog stays open");
    assert_eq!(ids(&s).len(), 4, "nothing was made");
    assert!(crate::i18n::tr(crate::i18n::Lang::En, "err_offset_chain").contains("cannot be built"));
    // A smaller distance works.
    s.set_field("f_distance", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(ids(&s).len(), 8);
}

#[test]
fn a_circle_is_offset_on_both_sides() {
    let mut s = sketcher();
    s.run("circle");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(5.0, 0.0), 0.0);
    let c = *ids(&s).last().unwrap();
    s.click_element(c, false);
    assert!(s.run("offset"));
    s.set_field("f_both_sides", FieldValue::Bool(true));
    s.set_field("f_distance", FieldValue::Length(2.0));
    s.point(v(30.0, 0.0), 0.0);
    s.ok();
    let mut radii: Vec<f64> = ids(&s)[1..]
        .iter()
        .map(|id| match curve(&s, *id) {
            SketchEntity::Circle { radius, .. } => radius,
            other => panic!("{other:?}"),
        })
        .collect();
    radii.sort_by(f64::total_cmp);
    assert_eq!(radii.len(), 2);
    assert!((radii[0] - 3.0).abs() < 1e-9 && (radii[1] - 7.0).abs() < 1e-9);
}

// ---- Offset of a bracket ------------------------

/// The bracket's open profile, drawn with Profile: a vertical line down from
/// (0, 40), a tangent arc R5 round the corner (centre (5, 5)) and a horizontal
/// line to (40, 0); then dimensioned until it is fully defined. Returns (first
/// line, arc, second line).
fn bracket_profile(s: &mut Session) -> [ElementId; 3] {
    assert!(s.run("profile"));
    s.point(v(0.0, 40.0), 0.0);
    s.point(v(0.0, 5.0), 0.0);
    assert!(s.run("profile_tangent_arc"));
    s.point(v(5.0, 0.0), 0.0);
    s.run("profile_line");
    s.point(v(40.0, 0.0), 0.0);
    s.double_click();
    assert_eq!(s.active_id(), None);
    let e = ids(s);
    assert_eq!(e.len(), 3);
    let (l1, arc, l2) = (e[0], e[1], e[2]);
    let sketch_id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(sketch_id).unwrap();
    let has = |sk: &Sketch, f: &dyn Fn(&ConstraintKind) -> bool| {
        sk.constraints.iter().any(|c| f(&c.kind))
    };
    // The clicks on the axes made point-on-axis coincidences, which held the
    // first line vertical; this bracket is dimensioned its own way instead, so
    // they go and the first line is made vertical.
    sk.constraints.retain(|c| {
        !matches!(c.kind, ConstraintKind::Coincident { b, .. } if b == Ref::H_AXIS || b == Ref::V_AXIS)
    });
    kangal_commands::auto_constraint::add(
        sk,
        ConstraintKind::Vertical {
            line: Ref::curve(l1),
        },
    );
    // The first line starts where it is and is 35 long;
    // the arc keeps R5 and meets the second line smoothly; the second line
    // is level and 35 long.
    let fix = on_current_branch(
        sk,
        ConstraintKind::Fix {
            geom: Ref::start(l1),
            values: Vec::new(),
        },
    );
    sk.constrain(fix);
    sk.constrain(ConstraintKind::Length {
        line: Ref::curve(l1),
        value: 35.0,
    });
    sk.constrain(ConstraintKind::Radius {
        circle: Ref::curve(arc),
        value: 5.0,
    });
    let tangent_l2 = |k: &ConstraintKind| matches!(k, ConstraintKind::Tangent { a, b, .. } if a.element() == Some(l2) || b.element() == Some(l2));
    if !has(sk, &tangent_l2) {
        let tangent = on_current_branch(
            sk,
            ConstraintKind::Tangent {
                a: Ref::curve(arc),
                b: Ref::curve(l2),
                side: 1,
            },
        );
        sk.constrain(tangent);
    }
    let level = |k: &ConstraintKind| matches!(k, ConstraintKind::Horizontal { line } if line.element() == Some(l2));
    if !has(sk, &level) {
        sk.constrain(ConstraintKind::Horizontal {
            line: Ref::curve(l2),
        });
    }
    sk.constrain(ConstraintKind::Length {
        line: Ref::curve(l2),
        value: 35.0,
    });
    s.run("sketch_status");
    s.cancel();
    assert_eq!(solved(s), (Status::Iso, 0), "{:?}", kinds(s));
    [l1, arc, l2]
}

/// The new elements after the three of the profile, as (line, arc, line).
type Bracket = ((DVec2, DVec2), (DVec2, f64), (DVec2, DVec2));

fn bracket_copies(s: &Session) -> Bracket {
    let new = &ids(s)[3..6];
    let l = |id| match curve(s, id) {
        SketchEntity::Line { a, b } => (a, b),
        other => panic!("{other:?}"),
    };
    let a = match curve(s, new[1]) {
        SketchEntity::Arc { center, start, end } => {
            assert!((end.distance(center) - start.distance(center)).abs() < 1e-9);
            (center, start.distance(center))
        }
        other => panic!("{other:?}"),
    };
    (l(new[0]), a, l(new[2]))
}

/// Every copy is `t` inside the R5 bracket: the lines parallel to their
/// sources at `t` and their free ends square to the sources' ends, the arc
/// concentric with radius 5 - t, all joined end to end.
fn assert_bracket_inside(s: &Session, t: f64) {
    let ((a1, b1), (c, r), (a2, b2)) = bracket_copies(s);
    assert!(near(a1, v(t, 40.0)) && near(b1, v(t, 5.0)), "{a1} {b1}");
    assert!(
        near(c, v(5.0, 5.0)) && (r - (5.0 - t)).abs() < 1e-9,
        "{c} {r}"
    );
    assert!(near(a2, v(5.0, t)) && near(b2, v(40.0, t)), "{a2} {b2}");
    // Connected: the arc's ends are the lines' inner ends.
    let (_, start, end, _, _) = super::modify_tests::arc(s, ids(s)[4]);
    let ends = [start, end];
    assert!(ends.iter().any(|p| near(*p, b1)) && ends.iter().any(|p| near(*p, a2)));
}

fn select(s: &mut Session, elements: &[ElementId]) {
    s.click_empty();
    for (i, id) in elements.iter().enumerate() {
        s.click_element(*id, i > 0);
    }
}

#[test]
fn a_selected_chain_without_propagation_goes_to_one_side_and_stays_joined() {
    let mut s = sketcher();
    let profile = bracket_profile(&mut s);
    // The chain selected, no propagation, 3 to the inside: the click is
    // inside the bracket but outside the arc's circle, where the old Offset
    // took each element's own side (the lines in, the arc out to R8).
    select(&mut s, &profile);
    assert!(s.run("offset"));
    s.set_field("f_distance", FieldValue::Length(3.0));
    s.point(v(20.0, 20.0), 0.0);
    assert_eq!(s.rubber().len(), 3);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(ids(&s).len(), 6);
    assert_bracket_inside(&s, 3.0);
    // Joined by coincidences, one offset constraint for the chain.
    let new = ids(&s)[3..6].to_vec();
    let joins = count(&s, |k| {
        matches!(k, ConstraintKind::Coincident { a, b }
            if a.element().is_some_and(|e| new.contains(&e))
                && b.element().is_some_and(|e| new.contains(&e)))
    });
    assert_eq!(joins, 2);
    assert_eq!(
        count(
            &s,
            |k| matches!(k, ConstraintKind::Offset { links, value } if links.len() == 3 && *value == 3.0)
        ),
        1
    );
    assert_eq!(solved(&s), (Status::Iso, 0));
    assert_eq!(redundant(&s), 0);
    assert_consistent(&s);

    // The side follows the click alone: a click outside the bracket, near
    // the arc, offsets the whole chain outwards.
    s.run("undo");
    select(&mut s, &profile);
    assert!(s.run("offset"));
    s.set_field("f_distance", FieldValue::Length(3.0));
    s.point(v(-1.0, -1.0), 0.0);
    s.ok();
    let ((a1, _), (_, r), (_, b2)) = bracket_copies(&s);
    assert!(
        near(a1, v(-3.0, 40.0)) && (r - 8.0).abs() < 1e-9 && near(b2, v(40.0, -3.0)),
        "{a1} {r} {b2}"
    );
    // And Reverse flips it back inside.
    s.run("undo");
    select(&mut s, &profile);
    assert!(s.run("offset"));
    s.set_field("f_distance", FieldValue::Length(3.0));
    s.point(v(-1.0, -1.0), 0.0);
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_bracket_inside(&s, 3.0);
}

#[test]
fn a_clicked_side_without_a_typed_distance_takes_the_distance_too() {
    let mut s = sketcher();
    let profile = bracket_profile(&mut s);
    select(&mut s, &profile);
    assert!(s.run("offset"));
    // 2 from the first line, nearer than any other element.
    s.point(v(2.0, 30.0), 0.0);
    assert_eq!(field(&s, "f_distance"), FieldValue::Length(2.0));
    s.ok();
    assert_bracket_inside(&s, 2.0);
}

fn draw_closing(s: &mut Session, a: (f64, f64), b: (f64, f64)) {
    assert!(s.run("line"));
    // Snapped onto the ends: coincidences with them.
    s.point(v(a.0, a.1), 0.5);
    s.point(v(b.0, b.1), 0.5);
}

/// The wall's area for thickness `t`: two legs 35 x t and a quarter ring
/// between R5 and R(5 - t).
fn bracket_area(t: f64) -> f64 {
    2.0 * 35.0 * t + PI / 4.0 * (25.0 - (5.0 - t) * (5.0 - t))
}

#[test]
fn the_offset_distance_drives_every_copy_and_the_pad_follows() {
    let mut s = sketcher();
    let profile = bracket_profile(&mut s);
    // One line picked, tangent propagation.
    select(&mut s, &profile[..1]);
    assert!(s.run("offset"));
    let FieldValue::Choice { options, .. } = field(&s, "f_propagation") else {
        panic!()
    };
    s.set_field(
        "f_propagation",
        FieldValue::Choice {
            options,
            selected: TANGENT,
        },
    );
    s.set_field("f_distance", FieldValue::Length(3.0));
    s.point(v(20.0, 20.0), 0.0);
    s.ok();
    assert_eq!(s.error, None);
    assert_bracket_inside(&s, 3.0);
    // Fully defined by the profile and the offset, nothing repeated.
    assert_eq!(solved(&s), (Status::Iso, 0));
    assert_eq!(redundant(&s), 0);
    draw_closing(&mut s, (0.0, 40.0), (3.0, 40.0));
    draw_closing(&mut s, (40.0, 0.0), (40.0, 3.0));
    assert_eq!(solved(&s), (Status::Iso, 0));
    let summary = crate::commands::summarize(sketch(&s));
    assert_eq!((summary.closed_profiles, summary.open_ends), (1, 0));
    let sketch_id = s.cx.active_sketch.unwrap();
    let pad = super::modify_tests::pad(&mut s, 50.0);
    let vol = |s: &Session| super::modify_tests::volume(s, pad);
    let exact = bracket_area(3.0) * 50.0;
    assert!((vol(&s) - exact).abs() < 2e-3 * exact, "{}", vol(&s));

    // Thickness 3 -> 4 through the one offset dimension.
    s.activate(sketch_id);
    let offset = sketch(&s)
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::Offset { .. }))
        .unwrap()
        .id;
    s.edit_constraint(offset);
    assert_eq!(s.active_id(), Some("dimension_edit"));
    s.set_field("f_value", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(solved(&s), (Status::Iso, 0));
    assert_bracket_inside(&s, 4.0);
    // The closing lines followed the copies' free ends.
    assert!(lines(&s)
        .iter()
        .any(|l| near(l.0, v(0.0, 40.0)) && near(l.1, v(4.0, 40.0))));
    s.run("exit_sketch");
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let exact = bracket_area(4.0) * 50.0;
    assert!((vol(&s) - exact).abs() < 2e-3 * exact, "{}", vol(&s));

    // Undo, redo, save and open keep it.
    s.run("undo");
    let exact3 = bracket_area(3.0) * 50.0;
    assert!((vol(&s) - exact3).abs() < 2e-3 * exact3, "{}", vol(&s));
    s.run("redo");
    assert!((vol(&s) - exact).abs() < 2e-3 * exact);
    let mut back = Session::new();
    assert!(back.opened(&s.document_text(), None));
    assert!((super::modify_tests::volume(&back, pad) - exact).abs() < 2e-3 * exact);

    // The parameter Thickness drives the offset, 4 -> 1.5.
    s.add_parameter(
        crate::params::ParamKind::Length,
        Some("Thickness"),
        Some("4"),
    )
    .unwrap();
    s.activate(sketch_id);
    s.edit_constraint(offset);
    s.set_field_formula("f_value", "Thickness").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    s.run("exit_sketch");
    let thickness = s.resolve_param("Thickness").unwrap();
    s.set_parameter(&thickness, "1.5").unwrap();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let exact = bracket_area(1.5) * 50.0;
    assert!((vol(&s) - exact).abs() < 2e-3 * exact, "{}", vol(&s));
    s.activate(sketch_id);
    assert_bracket_inside(&s, 1.5);
}

/// The bracket offset 3 inside (its arc copy R2); returns the offset constraint
/// and the R5 dimension.
fn bracket_offset_inside(
    s: &mut Session,
) -> (crate::sketch::ConstraintId, crate::sketch::ConstraintId) {
    let profile = bracket_profile(s);
    select(s, &profile[..1]);
    assert!(s.run("offset"));
    let FieldValue::Choice { options, .. } = field(s, "f_propagation") else {
        panic!()
    };
    s.set_field(
        "f_propagation",
        FieldValue::Choice {
            options,
            selected: TANGENT,
        },
    );
    s.set_field("f_distance", FieldValue::Length(3.0));
    s.point(v(20.0, 20.0), 0.0);
    s.ok();
    assert_eq!(s.error, None);
    let find = |s: &Session, f: &dyn Fn(&ConstraintKind) -> bool| {
        sketch(s)
            .constraints
            .iter()
            .find(|c| f(&c.kind))
            .unwrap()
            .id
    };
    (
        find(s, &|k| matches!(k, ConstraintKind::Offset { .. })),
        find(s, &|k| matches!(k, ConstraintKind::Radius { .. })),
    )
}

#[test]
fn an_offset_edit_that_would_turn_an_arc_inside_out_is_refused() {
    // The source radius made smaller than the offset distance (R5
    // -> R2 with the copy 3 inside), and the sibling: the distance made
    // larger than the radius (3 -> 6). Neither builds a reversed arc of
    // radius 1 that crosses the outline: nothing moves, the sketch is
    // inconsistent with the arc copy red, and outside the Sketcher the
    // sketch fails by name instead of a later "solid is not valid".
    for (pick_offset, value) in [(false, 2.0), (true, 6.0)] {
        let mut s = sketcher();
        let sketch_id = s.cx.active_sketch.unwrap();
        let (offset, radius) = bracket_offset_inside(&mut s);
        let before = bracket_copies(&s);
        let arc_copy = ids(&s)[4];
        s.edit_constraint(if pick_offset { offset } else { radius });
        assert_eq!(s.active_id(), Some("dimension_edit"));
        s.set_field("f_value", FieldValue::Length(value));
        s.ok();
        assert_eq!(bracket_copies(&s), before, "nothing moved: {value}");
        let solved = s.sketch_solved.as_ref().unwrap();
        assert_eq!(solved.status, Status::Inconsistent, "{pick_offset} {value}");
        assert_eq!(
            solved.element(arc_copy),
            Some(crate::constrain::ElementStatus::Inconsistent)
        );
        s.run("exit_sketch");
        assert!(
            s.cx.build.errors.iter().any(|e| e.0 == sketch_id),
            "{:?}",
            s.cx.build.errors
        );
        // A value that keeps the copy's radius positive works again: R4
        // with the copy 3 inside, or R5 with it 4 inside, both give R1.
        s.activate(sketch_id);
        s.edit_constraint(if pick_offset { offset } else { radius });
        s.set_field("f_value", FieldValue::Length(4.0));
        s.ok();
        assert_eq!(s.error, None);
        assert_ne!(solved_status(&s), Status::Inconsistent);
        let (_, (_, r), _) = bracket_copies(&s);
        assert!((r - 1.0).abs() < 1e-9, "{r}");
    }
}

fn solved_status(s: &Session) -> Status {
    s.sketch_solved.as_ref().unwrap().status
}

#[test]
fn an_offset_whose_line_copy_would_run_backwards_is_refused() {
    // The class sibling for lines: a 20 x 10 rectangle offset 2 inside,
    // then the distance raised to 6, past half the height: the long sides'
    // copies would cross and the short ones run backwards.
    let mut s = sketcher();
    let r = rectangle(&mut s, 20.0, 10.0);
    offset(&mut s, r[0], POINT, 2.0, v(10.0, 5.0));
    s.ok();
    assert_eq!(s.error, None);
    let copies: Vec<_> = ids(&s)[4..].iter().map(|id| curve(&s, *id)).collect();
    let offset = sketch(&s)
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::Offset { .. }))
        .unwrap()
        .id;
    s.edit_constraint(offset);
    s.set_field("f_value", FieldValue::Length(6.0));
    s.ok();
    let after: Vec<_> = ids(&s)[4..].iter().map(|id| curve(&s, *id)).collect();
    assert_eq!(after, copies, "nothing moved");
    assert_eq!(solved_status(&s), Status::Inconsistent);
    s.edit_constraint(offset);
    s.set_field("f_value", FieldValue::Length(4.0));
    s.ok();
    assert_ne!(solved_status(&s), Status::Inconsistent);
}

/// Offset Instance(s): three parallel copies, 2 apart, each tied to the one
/// before, so the solve keeps them where they are.
#[test]
fn offset_instances_make_parallel_copies_each_from_the_one_before() {
    let mut s = sketcher();
    let a = draw_line(&mut s, (0.0, 0.0), (10.0, 0.0));
    s.click_element(a, false);
    assert!(s.run("offset"));
    assert!(matches!(
        field(&s, "f_instances"),
        FieldValue::Integer { value: 1, .. }
    ));
    s.set_field(
        "f_instances",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 500,
        },
    );
    s.set_field("f_distance", FieldValue::Length(2.0));
    s.point(v(5.0, 1.0), 0.0);
    assert_eq!(s.rubber().len(), 3);
    s.ok();
    assert_eq!(s.error, None);
    let mut ys: Vec<f64> = lines(&s).iter().map(|l| l.0.y).collect();
    ys.sort_by(f64::total_cmp);
    assert_eq!(ys.len(), 4);
    for (y, want) in ys.iter().zip([0.0, 2.0, 4.0, 6.0]) {
        assert!((y - want).abs() < 1e-6, "{ys:?}");
    }
    assert_eq!(count(&s, |k| matches!(k, ConstraintKind::Offset { .. })), 3);
    assert_ne!(solved_status(&s), Status::Inconsistent);
}
