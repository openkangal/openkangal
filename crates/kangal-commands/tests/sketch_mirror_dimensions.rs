// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mirror and Symmetry of sketch elements that carry dimensions measured along
//! H or V. The profile is a flange-like stepped outline with a width and a
//! height dimension measured H and V between its corners and an H dimension
//! from a fixed point; it is mirrored and moved across the sketch's V axis and
//! across a 45-degree construction line.

#[path = "support/parts.rs"]
mod parts;

use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::session::Session;
use kangal_core::sketch::{ConstraintKind, ElementId, Ref};
use kangal_core::DVec2;
use parts::*;

kangal_commands::install_for_tests!();

/// The reference of the point of the active sketch at `p`.
fn point_ref(s: &Session, p: DVec2) -> Ref {
    let sk = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    for e in &sk.elements {
        for r in [Ref::start(e.id), Ref::end(e.id)] {
            if sk.point(&r).is_some_and(|q| q.distance(p) < 1e-6) {
                return r;
            }
        }
    }
    let all: Vec<String> = sk
        .elements
        .iter()
        .map(|e| format!("{:?}", e.curve))
        .collect();
    panic!("no point at {p}; elements {all:#?}");
}

fn pos(s: &Session, r: Ref) -> DVec2 {
    s.cx.doc
        .sketch(s.cx.active_sketch.unwrap())
        .unwrap()
        .point(&r)
        .unwrap()
}

fn status(s: &Session) -> String {
    format!("{:?}", s.sketch_solved.as_ref().expect("solved").status)
}

fn directed_count(s: &Session) -> usize {
    s.cx.doc
        .sketch(s.cx.active_sketch.unwrap())
        .unwrap()
        .constraints
        .iter()
        .filter(|c| matches!(c.kind, ConstraintKind::DirectedDistance { .. }))
        .count()
}

/// A solve of a copy of the active sketch moves no point by more than 1e-6
/// and finds no conflict: the stored geometry is the solved one.
fn assert_settled(s: &Session, what: &str) {
    let sk = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    let mut copy = sk.clone();
    let solved = kangal_core::constrain::solve(&mut copy, &[]);
    assert!(
        solved.conflicting.is_empty(),
        "{what}: conflicting {:?}",
        solved.conflicting
    );
    for e in &sk.elements {
        for r in [Ref::start(e.id), Ref::end(e.id)] {
            if let (Some(a), Some(b)) = (sk.point(&r), copy.point(&r)) {
                assert!(a.distance(b) < 1e-6, "{what}: {r:?} moves {a} -> {b}");
            }
        }
    }
    assert_ne!(status(s), "Inconsistent", "{what}");
}

/// The stepped outline (a flange's half section): width 30 (H) and height
/// 20 (V) between its corners, and its lower left corner placed 10 (H) and
/// 5 (V) from the sketch origin.
struct Profile {
    sketch: FeatureId,
    lines: Vec<ElementId>,
}

fn profile(s: &mut Session) -> Profile {
    let sketch = sketch_on(s, "xy plane");
    let lines = polygon(
        s,
        &[
            v2(10.0, 5.0),
            v2(40.0, 5.0),
            v2(40.0, 12.0),
            v2(22.0, 12.0),
            v2(22.0, 25.0),
            v2(10.0, 25.0),
        ],
    );
    let (ll, lr, ul) = (
        point_ref(s, v2(10.0, 5.0)),
        point_ref(s, v2(40.0, 5.0)),
        point_ref(s, v2(10.0, 25.0)),
    );
    dimension(s, 1, ll, lr, 30.0);
    dimension(s, 2, ll, ul, 20.0);
    dimension(s, 1, Ref::ORIGIN, ll, 10.0);
    dimension(s, 2, Ref::ORIGIN, ll, 5.0);
    assert_eq!(directed_count(s), 4);
    assert_settled(s, "the profile");
    Profile { sketch, lines }
}

fn select_lines(s: &mut Session, p: &Profile) {
    s.click_empty();
    for (i, l) in p.lines.iter().enumerate() {
        s.click_element(*l, i > 0);
    }
}

fn pick_axis(s: &mut Session, axis: Option<ElementId>) {
    s.set_field(
        "f_axis",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    match axis {
        Some(e) => s.click_element(e, false),
        None => s.click_point(Ref::V_AXIS, false),
    }
}

fn diagonal(s: &mut Session) -> ElementId {
    let l = line(s, v2(-50.0, -50.0), v2(60.0, 60.0));
    to_construction(s, l);
    l
}

#[test]
fn mirror_across_the_v_axis_keeps_the_directed_dimensions_satisfied() {
    let mut s = Session::new();
    let p = profile(&mut s);
    select_lines(&mut s, &p);
    run(&mut s, "mirror");
    pick_axis(&mut s, None);
    ok(&mut s, "mirror");
    assert_settled(&s, "after Mirror across V");
    // The copy's corners are the images of the originals.
    let ll2 = point_ref(&s, v2(-10.0, 5.0));
    point_ref(&s, v2(-22.0, 25.0));
    // Changing the width moves the copy with the original.
    let width = s
        .cx
        .doc
        .sketch(p.sketch)
        .unwrap()
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::DirectedDistance { value, .. } if (value - 30.0).abs() < 1e-9))
        .unwrap()
        .id;
    set_dimension(&mut s, width, 36.0);
    assert_settled(&s, "after the width change");
    assert!(pos(&s, ll2).distance(v2(-10.0, 5.0)) < 1e-6);
    // The mirrored lower right corner follows the width.
    point_ref(&s, v2(-46.0, 5.0));
}

#[test]
fn mirror_across_a_diagonal_keeps_the_directed_dimensions_satisfied() {
    let mut s = Session::new();
    let p = profile(&mut s);
    let axis = diagonal(&mut s);
    select_lines(&mut s, &p);
    run(&mut s, "mirror");
    pick_axis(&mut s, Some(axis));
    ok(&mut s, "mirror");
    assert_settled(&s, "after Mirror across y = x");
    // (10, 5) -> (5, 10), (40, 5) -> (5, 40).
    point_ref(&s, v2(5.0, 10.0));
    point_ref(&s, v2(5.0, 40.0));
}

/// Symmetry moves the outline across the V axis. The width and height
/// dimensions tie moved points to moved points and stay true (the width's side
/// flips with the move). Of the two dimensions from the origin, the vertical
/// one still holds after the move and is kept; the horizontal one no longer
/// does and is dropped (Symmetry keeps the ties to the origin and the
/// axes that still hold). An edit of the width afterwards keeps the outline
/// left of the axis and its width.
#[test]
fn symmetry_across_the_v_axis_moves_the_outline_with_its_directed_dimensions() {
    let mut s = Session::new();
    let p = profile(&mut s);
    select_lines(&mut s, &p);
    run(&mut s, "symmetry");
    pick_axis(&mut s, None);
    ok(&mut s, "symmetry");
    assert_settled(&s, "after Symmetry across V");
    assert_eq!(
        directed_count(&s),
        3,
        "the horizontal tie to the origin is dropped, the vertical one kept"
    );
    let ll = point_ref(&s, v2(-10.0, 5.0));
    let lr = point_ref(&s, v2(-40.0, 5.0));
    let width = s
        .cx
        .doc
        .sketch(p.sketch)
        .unwrap()
        .constraints
        .iter()
        .find(|c| matches!(c.kind, ConstraintKind::DirectedDistance { value, .. } if (value - 30.0).abs() < 1e-9))
        .expect("the width dimension is kept")
        .id;
    set_dimension(&mut s, width, 36.0);
    assert_settled(&s, "after the width change");
    let (a, b) = (pos(&s, ll), pos(&s, lr));
    assert!((a.x - b.x - 36.0).abs() < 1e-6, "{a} {b}");
    assert!(a.x < 0.0 && b.x < 0.0, "the outline stays left of the axis");
}

/// Profile closes on its first point with a vertical segment here ((10, 25) to
/// (10, 5)); every other segment parallel to an axis got its Horizontal /
/// Vertical constraint, the closing one gets none. SmartPick constrains
/// the closing segment like the others. Seen above: once the Symmetry dropped
/// the ties to the origin, the width edit tilts the left side. (Profile gives
/// the closing segment its Horizontal / Vertical constraint too.)
#[test]
fn the_closing_segment_of_a_profile_is_constrained_vertical() {
    let mut s = Session::new();
    let p = profile(&mut s);
    let closing = *p.lines.last().unwrap();
    let vertical = s.cx.doc.sketch(p.sketch).unwrap().constraints.iter().any(
        |c| matches!(c.kind, ConstraintKind::Vertical { line } if line == Ref::curve(closing)),
    );
    assert!(vertical, "the closing segment is vertical");
}

/// Symmetry across y = x turns the outline: its width now runs along V and
/// its height along H. A dimension measured H between two moved points
/// horizontal extent of 30 it no longer has); the moved geometry stays
/// where the symmetry put it.
#[test]
fn symmetry_across_a_diagonal_keeps_the_turned_outline_where_it_was_put() {
    let mut s = Session::new();
    let p = profile(&mut s);
    let axis = diagonal(&mut s);
    select_lines(&mut s, &p);
    run(&mut s, "symmetry");
    pick_axis(&mut s, Some(axis));
    ok(&mut s, "symmetry");
    // (10, 5) -> (5, 10), (40, 5) -> (5, 40), (10, 25) -> (25, 10).
    for q in [v2(5.0, 10.0), v2(5.0, 40.0), v2(25.0, 10.0)] {
        point_ref(&s, q);
    }
    assert_settled(&s, "after Symmetry across y = x");
}
