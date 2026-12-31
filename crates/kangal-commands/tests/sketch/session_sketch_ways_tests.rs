// SPDX-License-Identifier: AGPL-3.0-or-later
//! More ways to draw and to constrain, driven like a user
//! (docs/design/sketch-options.md): a profile typed as text, constraints over
//! several elements, conics and ellipses from what is known of them, splines
//! through points that are there, offsets with rounded corners.

use crate::command::FieldValue;
use crate::constrain;
use crate::doc::FeatureId;
use crate::geom2;
use crate::kernel::spline_shape::SplineForm;
use crate::session::Session;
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

fn ok(s: &mut Session) {
    s.ok();
    assert_eq!(s.error, None);
}

fn press(s: &mut Session, key: &str) {
    s.set_field(key, FieldValue::Button { enabled: true });
}

/// The volume of a pad of the whole sketch, 10 mm high.
fn padded(s: &mut Session) -> f64 {
    if s.cx.active_sketch.is_some() {
        s.run("exit_sketch");
    }
    let sk = id_of(s, "Sketch.1");
    s.click(sk, false);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    ok(s);
    let pad = id_of(s, "Pad.1");
    s.cx.build.shape(pad).expect("the pad").mesh.volume()
}

#[test]
fn a_profile_typed_as_text_is_closed_and_dimensioned() {
    let mut s = sketcher();
    assert!(s.run("profile"));
    s.set_field_text("profile_chain", "0 0; 60<0; 30<90; 60<");
    assert_eq!(s.error, Some("err_profile_chain"));
    // Kept, to be put right.
    assert_eq!(s.field_text("profile_chain"), "0 0; 60<0; 30<90; 60<");
    s.set_field_text("profile_chain", "0 0; 60<0; 0<<90; c");
    assert!(s.error.is_some());
    // An arc back over the end: a plate 60 x 30 with a half round end.
    s.set_field_text("profile_chain", "0 0; 60<0; ~@0 30; 60<180; c");
    assert_eq!(s.error, None);
    press(&mut s, "profile_chain_draw");
    assert_eq!(s.error, None);
    let sk = sketch(&s);
    assert_eq!(sk.elements.len(), 4);
    let lengths = sk.constraints.iter().filter_map(|c| match c.kind {
        ConstraintKind::Length { value, .. } => Some(value),
        _ => None,
    });
    assert_eq!(lengths.collect::<Vec<_>>(), [60.0, 60.0]);
    // One undo step.
    s.run("undo");
    assert_eq!(sketch(&s).elements.len(), 0);
    s.run("redo");
    let volume = padded(&mut s);
    let want = 10.0 * (1800.0 + 112.5 * std::f64::consts::PI);
    println!("volume {volume}, exactly {want}");
    assert!((volume - want).abs() < 0.005 * want);
}

#[test]
fn a_chain_that_leads_nowhere_draws_nothing() {
    for wrong in [
        "0 0; 0 0",
        "0 0; ~10 10",
        "10<20",
        "0 0; 10 0; 0 10; c; 5 5",
        "c",
    ] {
        let mut s = sketcher();
        assert!(s.run("profile"));
        s.set_field_text("profile_chain", wrong);
        press(&mut s, "profile_chain_draw");
        assert_eq!(s.error, Some("err_profile_chain_step"), "{wrong}");
        assert_eq!(sketch(&s).elements.len(), 0, "{wrong}");
    }
}

#[test]
fn several_lines_are_made_equal_and_free_again() {
    let mut s = sketcher();
    let ids: Vec<ElementId> = (0..5)
        .map(|k| {
            let (x, long) = (12.0 * f64::from(k), 10.0 + 3.0 * f64::from(k));
            put(
                &mut s,
                SketchEntity::Line {
                    a: v(x, 0.0),
                    b: v(x + 1.0, long),
                },
            )
        })
        .collect();
    for (k, id) in ids.iter().enumerate() {
        s.click_element(*id, k > 0);
    }
    assert!(s.run("constraint_dialog"));
    let more = s.dialog_row("f_element_more_count").map(|r| r.value);
    assert_eq!(more, Some(FieldValue::Count(2)));
    s.set_field("c_equal", FieldValue::Bool(true));
    s.set_field("c_vertical", FieldValue::Bool(true));
    ok(&mut s);
    let length = |s: &Session, id: ElementId| {
        let (a, b) = geom2::ends(&sketch(s).element(id).unwrap().curve).unwrap();
        a.distance(b)
    };
    let first = length(&s, ids[0]);
    for id in &ids {
        assert!((length(&s, *id) - first).abs() < 1e-7);
    }
    let count = |s: &Session| sketch(s).constraints.len();
    assert_eq!(count(&s), 4 + 5);
    // The dialog shows them as they are; unticked, they go.
    s.click_empty();
    for (k, id) in ids.iter().enumerate() {
        s.click_element(*id, k > 0);
    }
    assert!(s.run("constraint_dialog"));
    let ticked = s.dialog_row("c_equal").map(|r| r.value);
    assert_eq!(ticked, Some(FieldValue::Bool(true)));
    s.set_field("c_equal", FieldValue::Bool(false));
    ok(&mut s);
    assert_eq!(count(&s), 5);
}

#[test]
fn four_sides_of_a_rectangle_are_equal_without_over_constraining() {
    let mut s = sketcher();
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(30.0, 20.0), 0.0);
    s.click_empty();
    let ids: Vec<ElementId> = sketch(&s).elements.iter().map(|e| e.id).collect();
    for (k, id) in ids.iter().take(4).enumerate() {
        s.click_element(*id, k > 0);
    }
    assert!(s.run("constraint_dialog"));
    s.set_field("c_equal", FieldValue::Bool(true));
    ok(&mut s);
    let mut trial = sketch(&s).clone();
    let solved = constrain::solve(&mut trial, &[]);
    assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
    let sides: Vec<f64> = (ids.iter().take(4))
        .filter_map(|id| geom2::ends(&trial.element(*id)?.curve))
        .map(|(a, b)| a.distance(b))
        .collect();
    assert!(
        sides.iter().all(|l| (l - sides[0]).abs() < 1e-7),
        "{sides:?}"
    );
}

#[test]
fn an_ellipse_fills_a_typed_box() {
    let mut s = sketcher();
    assert!(s.run("ellipse_box"));
    s.point(v(10.0, 10.0), 0.0);
    s.hover(v(60.0, 90.0), 0.0);
    s.set_live("lf_width", Some(FieldValue::Length(24.0)));
    s.set_live("lf_height", Some(FieldValue::Length(50.0)));
    let sk = sketch(&s);
    let SketchEntity::Ellipse {
        center,
        major,
        minor,
        ..
    } = sk.elements[0].curve
    else {
        panic!("{:?}", sk.elements)
    };
    assert!(center.distance(v(22.0, 35.0)) < 1e-9);
    assert!((major.length() - 25.0).abs() < 1e-9 && (minor - 12.0).abs() < 1e-9);
    assert!(major.x.abs() < 1e-9);
    // Upright and both semi-axes held: only its place is free.
    assert_eq!(sk.constraints.len(), 3);
    let volume = padded(&mut s);
    let want = 10.0 * std::f64::consts::PI * 25.0 * 12.0;
    println!("volume {volume}, exactly {want}");
    assert!((volume - want).abs() < 0.01 * want);
}

#[test]
fn an_ellipse_by_its_foci_passes_through_a_point() {
    let mut s = sketcher();
    let on = put(&mut s, SketchEntity::Point { p: v(5.0, 30.0) });
    assert!(s.run("ellipse_foci"));
    for p in [v(-20.0, 0.0), v(20.0, 0.0), v(5.0, 30.0)] {
        s.point(p, 0.0);
    }
    let sk = sketch(&s);
    let SketchEntity::Ellipse { major, minor, .. } = sk.elements[1].curve else {
        panic!("{:?}", sk.elements)
    };
    // The half distance of the foci is what the semi-axes leave.
    let c = (major.length_squared() - minor * minor).sqrt();
    assert!((c - 20.0).abs() < 1e-9, "{c}");
    let held = sk.constraints.iter().any(|c| {
        matches!(c.kind, ConstraintKind::Coincident { .. })
            && c.kind.refs().iter().any(|r| r.element() == Some(on))
    });
    assert!(held, "{:?}", sk.constraints);
}

#[test]
fn a_conic_takes_five_points_or_four_and_a_tangent() {
    // Points of the circle of radius 50: their conic is a piece of it.
    let at = |degrees: f64| 50.0 * DVec2::from_angle(f64::to_radians(degrees));
    let ahead = at(10.0) + 30.0 * DVec2::from_angle(f64::to_radians(100.0));
    let ways: [(&str, [DVec2; 5]); 2] = [
        (
            "conic_5pt",
            [at(10.0), at(140.0), at(90.0), at(35.0), at(110.0)],
        ),
        (
            "conic_4pt",
            [at(10.0), ahead, at(140.0), at(50.0), at(110.0)],
        ),
    ];
    for (command, points) in ways {
        let mut s = sketcher();
        assert!(s.run(command));
        for p in points {
            s.point(p, 0.0);
        }
        let e = sketch(&s).elements.first().expect(command);
        let SketchEntity::Spline { shape, .. } = &e.curve else {
            panic!("{command}")
        };
        assert!(matches!(shape.form, SplineForm::Conic { .. }));
        let c = e.curve.spline_curve().unwrap();
        let [a, b] = c.domain();
        for k in 0..=50 {
            let r = c.eval(a + (b - a) * f64::from(k) / 50.0).length();
            assert!((r - 50.0).abs() < 1e-7, "{command}: {r}");
        }
    }
    // No such piece: said, and nothing made.
    let mut s = sketcher();
    assert!(s.run("conic_5pt"));
    for p in [at(10.0), at(80.0), at(90.0), at(35.0), at(110.0)] {
        s.point(p, 0.0);
    }
    assert_eq!(sketch(&s).elements.len(), 0);
    let why = crate::i18n::tr(crate::i18n::Lang::En, "prompt_conic_no_piece");
    assert_eq!(s.prompt(), why);
}

#[test]
fn a_spline_runs_through_the_points_selected_before_it() {
    let mut s = sketcher();
    let places = [v(0.0, 0.0), v(20.0, 15.0), v(45.0, 5.0), v(60.0, 25.0)];
    let ids: Vec<ElementId> = places
        .iter()
        .map(|p| put(&mut s, SketchEntity::Point { p: *p }))
        .collect();
    for (k, id) in ids.iter().take(3).enumerate() {
        s.click_element(*id, k > 0);
    }
    assert!(s.run("spline"));
    s.cancel();
    let spline = sketch(&s).elements.last().unwrap().id;
    let through = |s: &Session| match &sketch(s).element(spline).unwrap().curve {
        SketchEntity::Spline { points, .. } => points.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(through(&s), places[..3]);
    assert_eq!(sketch(&s).constraints.len(), 3);
    // The definition leads it through the fourth, after its last point.
    s.edit_point(Ref::curve(spline));
    s.set_field(
        "sp_point",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 3,
        },
    );
    s.click_point(Ref::start(ids[3]), false);
    ok(&mut s);
    assert_eq!(through(&s), places);
    assert_eq!(sketch(&s).constraints.len(), 4);
}

#[test]
fn a_rounded_offset_keeps_its_distance_at_every_corner() {
    let mut s = sketcher();
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(40.0, 20.0), 0.0);
    s.click_empty();
    let side = sketch(&s).elements[0].id;
    let old = sketch(&s).elements.len();
    s.click_element(side, false);
    assert!(s.run("offset"));
    let options = &[];
    s.set_field(
        "f_propagation",
        FieldValue::Choice {
            options,
            selected: 2,
        },
    );
    s.set_field("f_distance", FieldValue::Length(5.0));
    s.set_field("f_offset_round", FieldValue::Bool(true));
    s.hover(v(20.0, -10.0), 0.0);
    ok(&mut s);
    let mut trial = sketch(&s).clone();
    let solved = constrain::solve(&mut trial, &[]);
    println!(
        "redundant {:?}, conflicting {:?}",
        solved.redundant, solved.conflicting
    );
    assert!(solved.redundant.is_empty() && solved.conflicting.is_empty());
    let new: Vec<SketchEntity> = trial.elements[old..]
        .iter()
        .map(|e| e.curve.clone())
        .collect();
    let mut around = 0.0;
    let mut arcs = 0;
    for c in &new {
        match c {
            SketchEntity::Line { a, b } => around += a.distance(*b),
            SketchEntity::Arc { center, start, .. } => {
                arcs += 1;
                assert!((center.distance(*start) - 5.0).abs() < 1e-7);
                around += 5.0 * std::f64::consts::FRAC_PI_2;
            }
            other => panic!("{other:?}"),
        }
    }
    let want = 120.0 + 10.0 * std::f64::consts::PI;
    assert_eq!((new.len(), arcs), (8, 4));
    assert!((around - want).abs() < 1e-6, "{around}, exactly {want}");
}
