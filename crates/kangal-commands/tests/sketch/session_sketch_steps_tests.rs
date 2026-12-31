// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points, copies and letters set along something, driven like a user
//! (docs/design/sketch-options.md, sketch-text.md).

use crate::command::FieldValue;
use crate::curve_steps::Run;
use crate::doc::FeatureId;
use crate::geom2;
use crate::session::Session;
use crate::sketch::{
    ConstraintKind, ElementId, ElementRole, PatternLayout, Ref, Sketch, SketchEntity,
};
use glam::DVec2;
use std::f64::consts::{FRAC_PI_2, PI};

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

fn draw(s: &mut Session, command: &str, points: &[DVec2]) -> ElementId {
    assert!(s.run(command), "{command}");
    let before = sketch(s).elements.len();
    for &p in points {
        s.point(p, 0.0);
    }
    if command == "spline" {
        s.double_click();
    }
    let id = sketch(s).elements[before].id;
    s.click_empty();
    id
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

fn points_after(s: &Session, before: usize) -> Vec<DVec2> {
    let made = sketch(s).elements.iter().skip(before);
    made.filter_map(|e| match e.curve {
        SketchEntity::Point { p } => Some(p),
        _ => None,
    })
    .collect()
}

/// Centres of the circles, by rows.
fn centres(s: &Session) -> Vec<DVec2> {
    let mut all: Vec<DVec2> = (sketch(s).elements.iter())
        .filter_map(|e| match e.curve {
            SketchEntity::Circle { center, .. } => Some(center),
            _ => None,
        })
        .collect();
    all.sort_by(|p, q| (p.y.round(), p.x).partial_cmp(&(q.y.round(), q.x)).unwrap());
    all
}

/// An arc about the origin, radius 20, from +x to +y.
fn quarter(s: &mut Session) -> ElementId {
    draw(s, "arc", &[v(0.0, 0.0), v(20.0, 0.0), v(0.0, 20.0)])
}

fn stands_at(found: &[DVec2], want: &[DVec2]) {
    assert_eq!(found.len(), want.len(), "{found:?}");
    for (p, q) in found.iter().zip(want) {
        assert!(p.distance(*q) < 1e-6, "{found:?} for {want:?}");
    }
}

#[test]
fn points_divide_an_arc_evenly_and_stay_even() {
    let mut s = sketcher();
    let arc = quarter(&mut s);
    let before = sketch(&s).elements.len();
    assert!(s.run("points_on_curve"));
    s.click_element(arc, false);
    number(&mut s, "poc_number", 4);
    ok(&mut s);
    let on = |r: f64, a: f64| DVec2::from_angle(a) * r;
    let want: Vec<DVec2> = (0..4)
        .map(|k| on(20.0, FRAC_PI_2 * f64::from(k) / 3.0))
        .collect();
    stands_at(&points_after(&s, before), &want);
    // The end moves on: the steps are even again.
    let sk = s.cx.active_sketch.unwrap();
    let on_arc = |s: &Session| {
        let run = Run::of(&sketch(s).element(arc).unwrap().curve).unwrap();
        let at: Vec<f64> = points_after(s, before)
            .iter()
            .map(|p| run.nearest(*p) / run.length())
            .collect();
        (run.length(), at)
    };
    let kind = crate::constrain::on_current_branch(
        sketch(&s),
        ConstraintKind::Radius {
            circle: Ref::curve(arc),
            value: 26.0,
        },
    );
    s.cx.doc.sketch_mut(sk).unwrap().constrain(kind);
    s.refresh();
    let (length, at) = on_arc(&s);
    println!("length {length}, shares {at:?}");
    for (k, share) in at.iter().enumerate() {
        assert!((share - k as f64 / 3.0).abs() < 1e-6, "{k}: {at:?}");
    }
}

#[test]
fn points_at_a_spacing_and_without_the_ends() {
    let mut s = sketcher();
    let line = draw(&mut s, "line", &[v(0.0, 0.0), v(35.0, 0.0)]);
    let before = sketch(&s).elements.len();
    s.click_element(line, false);
    assert!(s.run("points_on_curve"));
    choose(&mut s, "poc_by", 1);
    s.set_field("poc_spacing", FieldValue::Length(10.0));
    s.set_field("poc_ends", FieldValue::Bool(false));
    ok(&mut s);
    stands_at(
        &points_after(&s, before),
        &[v(10.0, 0.0), v(20.0, 0.0), v(30.0, 0.0)],
    );
    // An empty box is no error until OK, which says what is missing.
    s.click_empty();
    assert!(s.run("points_on_curve"));
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, Some("err_points_on_curve"));
}

#[test]
fn points_along_a_spline_are_as_far_apart_along_it() {
    let mut s = sketcher();
    let curve = draw(
        &mut s,
        "spline",
        &[v(0.0, 5.0), v(15.0, 25.0), v(40.0, 8.0), v(60.0, 30.0)],
    );
    let before = sketch(&s).elements.len();
    assert!(s.run("points_on_curve"));
    s.click_element(curve, false);
    number(&mut s, "poc_number", 7);
    ok(&mut s);
    let run = Run::of(&sketch(&s).element(curve).unwrap().curve).unwrap();
    let found = points_after(&s, before);
    assert_eq!(found.len(), 7);
    for (k, p) in found.iter().enumerate() {
        let share = run.nearest(*p) / run.length();
        assert!((share - k as f64 / 6.0).abs() < 1e-6, "{k}: {share}");
    }
}

#[test]
fn staggered_rows_stand_half_a_spacing_further() {
    let mut s = sketcher();
    let hole = draw(&mut s, "circle", &[v(10.0, 10.0), v(13.0, 10.0)]);
    s.click_element(hole, false);
    assert!(s.run("sketch_pattern"));
    number(&mut s, "skp_number1", 3);
    s.set_field("skp_spacing1", FieldValue::Length(16.0));
    number(&mut s, "skp_number2", 2);
    s.set_field("skp_spacing2", FieldValue::Length(12.0));
    s.set_field("skp_staggered", FieldValue::Bool(true));
    ok(&mut s);
    let row = |y: f64, from: f64, step: f64| (0..3).map(move |k| v(from + f64::from(k) * step, y));
    let want: Vec<DVec2> = row(10.0, 10.0, 16.0).chain(row(22.0, 18.0, 16.0)).collect();
    stands_at(&centres(&s), &want);
    // The definition shows what was typed, and takes other values.
    let mut all = sketch(&s).constraints.iter();
    let pattern = all.find(|c| matches!(c.kind, ConstraintKind::Pattern { .. }));
    let pattern = pattern.unwrap().id;
    s.edit_constraint(pattern);
    let shown = |s: &Session, key: &str| s.dialog_row(key).unwrap().value;
    assert_eq!(shown(&s, "skp_staggered"), FieldValue::Bool(true));
    for (key, want) in [("skp_spacing1", 16.0), ("skp_spacing2", 12.0)] {
        match shown(&s, key) {
            FieldValue::Length(l) => assert!((l - want).abs() < 1e-6, "{key}: {l}"),
            other => panic!("{key}: {other:?}"),
        }
    }
    s.set_field("skp_spacing2", FieldValue::Length(9.0));
    ok(&mut s);
    let want: Vec<DVec2> = row(10.0, 10.0, 16.0).chain(row(19.0, 18.0, 16.0)).collect();
    stands_at(&centres(&s), &want);
    // Straight rows again.
    s.edit_constraint(pattern);
    s.set_field("skp_staggered", FieldValue::Bool(false));
    ok(&mut s);
    let want: Vec<DVec2> = row(10.0, 10.0, 16.0).chain(row(19.0, 10.0, 16.0)).collect();
    stands_at(&centres(&s), &want);
}

#[test]
fn copies_follow_an_arc_and_turn_with_it() {
    let mut s = sketcher();
    let arc = quarter(&mut s);
    let hole = draw(&mut s, "circle", &[v(24.0, 0.0), v(25.0, 0.0)]);
    s.click_element(hole, false);
    assert!(s.run("sketch_pattern"));
    choose(&mut s, "skp_type", 2);
    // Without a curve OK says what is missing.
    s.ok();
    assert_eq!(s.error, Some("err_skp_curve"));
    s.click_element(arc, false);
    number(&mut s, "skp_curve_number", 4);
    ok(&mut s);
    // They keep their distance of 4 from the arc.
    let mut found = centres(&s);
    found.sort_by(|p, q| p.to_angle().total_cmp(&q.to_angle()));
    let want: Vec<DVec2> = (0..4)
        .map(|k| DVec2::from_angle(FRAC_PI_2 * f64::from(k) / 3.0) * 24.0)
        .collect();
    stands_at(&found, &want);
    // The relation is that of a pattern around the arc's centre: the
    // original moves outwards, the copies with it.
    let kept = sketch(&s).constraints.iter().any(|c| {
        matches!(c.kind, ConstraintKind::Pattern { layout: PatternLayout::Circle { center, .. }, .. }
            if center == Ref::center(arc))
    });
    assert!(kept);
    s.edit_point(Ref::curve(hole));
    s.set_field("ee_centre_h", FieldValue::Length(30.0));
    ok(&mut s);
    let far = centres(&s);
    assert!(
        far.iter().all(|c| (c.length() - 30.0).abs() < 1e-6),
        "{far:?}"
    );
    // More than the curve holds at a spacing is refused with the reason.
    s.click_empty();
    s.click_element(hole, false);
    assert!(s.run("sketch_pattern"));
    choose(&mut s, "skp_type", 2);
    s.click_element(arc, false);
    s.set_field("skp_whole", FieldValue::Bool(false));
    s.set_field("skp_curve_spacing", FieldValue::Length(10.0 * PI));
    s.ok();
    assert_eq!(s.error, Some("err_skp_curve_short"));
}

/// The area inside the outlines, those inside others taken off: the letters
/// of a font run round the ink one way and round the holes the other.
fn ink(sketch: &Sketch) -> f64 {
    let mut sum = 0.0;
    for e in &sketch.elements {
        if e.role == ElementRole::Construction {
            continue;
        }
        let span = geom2::param_span(&e.curve);
        let at = |k: i32| geom2::point_at(&e.curve, span * f64::from(k) / 200.0);
        for k in 0..200 {
            sum += 0.5 * at(k).perp_dot(at(k + 1));
        }
    }
    sum.abs()
}

#[test]
fn a_word_is_padded_with_the_area_of_its_letters() {
    let mut s = sketcher();
    let corner = draw(&mut s, "point", &[v(12.0, 7.0)]);
    assert!(s.run("sketch_text"));
    s.set_field_text("txt_text", "Rib8");
    assert_eq!(s.error, None);
    s.set_field("txt_height", FieldValue::Length(10.0));
    s.click_point(Ref::curve(corner), false);
    let start = std::time::Instant::now();
    ok(&mut s);
    println!(
        "{} elements in {:?}",
        sketch(&s).elements.len(),
        start.elapsed()
    );
    let base = sketch(&s).elements.last().unwrap();
    assert_eq!(base.role, ElementRole::Construction);
    let ends = geom2::ends(&base.curve).unwrap();
    assert!(ends.0.distance(v(12.0, 7.0)) < 1e-6 && (ends.1.y - 7.0).abs() < 1e-6);
    let area = ink(sketch(&s));
    s.run("exit_sketch");
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(2.0));
    ok(&mut s);
    let pad = id_of(&s, "Pad.1");
    let volume = s.cx.build.shape(pad).expect("the pad").mesh.volume();
    println!("area {area}, volume {volume}");
    assert!((volume / (2.0 * area) - 1.0).abs() < 5e-3);
}

#[test]
fn a_text_that_cannot_be_set_says_why() {
    let mut s = sketcher();
    let before = sketch(&s).elements.len();
    assert!(s.run("sketch_text"));
    s.ok();
    assert_eq!(s.error, Some("err_text_empty"));
    s.set_field_text("txt_text", "\u{4e2d}");
    s.ok();
    assert_eq!(s.error, Some("err_text_letter"));
    s.set_field_text("txt_font", "no such file.ttf");
    assert_eq!(s.error, Some("err_text_file"));
    s.set_field_text("txt_text", "A");
    s.set_field("txt_together", FieldValue::Bool(false));
    ok(&mut s);
    // A: two outlines, each closed by constraints of its own.
    let made = sketch(&s).elements.len() - before;
    let closing = sketch(&s).constraints.iter();
    let closing = closing.filter(|c| matches!(c.kind, ConstraintKind::Coincident { .. }));
    assert_eq!(closing.count(), made);
}
