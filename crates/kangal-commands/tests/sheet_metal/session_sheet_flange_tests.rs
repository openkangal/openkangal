// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cutout, Flange, Hem, Tear Drop and Bend From Flat driven through the
//! session like a user (docs/design/sheetmetal-flanges.md): a motor bracket
//! built step by step, unfolded against the bend allowance formula, folded
//! again, saved and reopened; a tab bent from a flat blank; the refusals.

use super::sheet_corner_tests::{bounds, click_edge};
use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::Role;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::sheet::{tear_drop_turn, KFactor};
use std::f64::consts::{FRAC_PI_2, PI};

const T: f64 = 2.0;
const R: f64 = 3.0;
/// The setback of a 90 degree bend.
const S: f64 = R + T;
const HEM_R: f64 = 1.0;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}");
}

fn allowance(turn: f64, r: f64) -> f64 {
    turn * (r + KFactor::din(r, T) * T)
}

fn parameters(s: &mut Session) {
    s.click_empty();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_thickness", FieldValue::Length(T));
    s.set_field("f_sm_bend_radius", FieldValue::Length(R));
    let options = match s
        .dialog()
        .expect("the dialog is open")
        .iter()
        .find(|f| f.key == "f_sm_corner_relief")
    {
        Some(crate::command::Field {
            value: FieldValue::Choice { options, .. },
            ..
        }) => *options,
        _ => panic!("the dialog has a corner relief list"),
    };
    s.set_field(
        "f_sm_corner_relief",
        FieldValue::Choice {
            options,
            selected: 2,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
}

/// A sketch on the xy plane holding `curves`.
fn sketch(s: &mut Session, curves: Vec<SketchEntity>) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for c in curves {
        sk.add(c);
    }
    assert!(s.run("exit_sketch"));
    sketch
}

fn rectangle(w: f64, h: f64) -> Vec<SketchEntity> {
    let p = [
        DVec2::new(0.0, 0.0),
        DVec2::new(w, 0.0),
        DVec2::new(w, h),
        DVec2::new(0.0, h),
    ];
    (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

fn circle(x: f64, y: f64, r: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: DVec2::new(x, y),
        radius: r,
    }
}

/// Runs `command`, clicks its sketch and accepts.
fn from_sketch(s: &mut Session, command: &str, sketch: FeatureId) -> FeatureId {
    s.click_empty();
    assert!(s.run(command), "{command}");
    // An empty box is no error: OK says what is missing.
    s.ok();
    assert!(s.error.is_some());
    s.click(sketch, false);
    s.ok();
    assert_eq!(s.error, None, "{command}");
    s.cx.committed.expect("made")
}

/// Runs a command that takes edges, with its length row `key`.
fn on_edges(
    s: &mut Session,
    command: &str,
    edges: &[(DVec3, DVec3)],
    key: &str,
    length: f64,
    own_radius: Option<(&str, &str, f64)>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run(command), "{command}");
    for &(a, b) in edges {
        click_edge(s, a, b);
    }
    s.set_field(key, FieldValue::Length(length));
    if let Some((toggle, row, r)) = own_radius {
        s.set_field(toggle, FieldValue::Bool(true));
        s.set_field(row, FieldValue::Length(r));
    }
    s.ok();
    assert_eq!(s.error, None, "{command}");
    s.cx.committed.expect("made")
}

fn volume(s: &Session) -> f64 {
    kangal_kernel::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .unwrap()
        .volume
}

fn named(s: &Session, feature: FeatureId, role: Role) -> usize {
    s.cx.build.shapes[0]
        .faces
        .iter()
        .filter(|f| f.feature == feature && f.role == role)
        .count()
}

/// The motor bracket: a 120 x 80 base, walls up on two neighbouring edges
/// (round corner relief), a flange with a hem on the third, and the spigot
/// and bolt holes cut through the base.
#[test]
fn motor_bracket_with_flange_hem_cutout_and_relief() {
    let mut s = Session::new();
    parameters(&mut s);
    let profile = sketch(&mut s, rectangle(120.0, 80.0));
    let base = from_sketch(&mut s, "sm_wall", profile);
    let walls = on_edges(
        &mut s,
        "sm_wall_on_edge",
        &[
            (DVec3::new(0.0, 0.0, T), DVec3::new(0.0, 80.0, T)),
            (DVec3::new(0.0, 80.0, T), DVec3::new(120.0, 80.0, T)),
        ],
        "f_sm_wall_on_edge_height",
        25.0,
        None,
    );
    let flange = on_edges(
        &mut s,
        "sm_flange",
        // The second wall cut the base back to y = 80 - (R + T).
        &[(DVec3::new(120.0, 0.0, T), DVec3::new(120.0, 80.0 - S, T))],
        "f_sm_flange_length",
        15.0,
        None,
    );
    // The flange's end: up at x = 120 + R + T, its free edge at z = T + R + 15.
    let top = T + R + 15.0;
    let x = 120.0 + R + T;
    let (_, hi) = bounds(&s);
    close(hi.x, x);
    let hem = on_edges(
        &mut s,
        "sm_hem",
        &[(
            DVec3::new(x - T, 0.0, top),
            DVec3::new(x - T, 80.0 - S, top),
        )],
        "f_sm_flange_length",
        6.0,
        Some(("f_sm_flange_own_radius", "f_sm_flange_radius", HEM_R)),
    );
    let before = volume(&s);
    let holes = sketch(
        &mut s,
        vec![
            circle(60.0, 40.0, 20.0),
            circle(35.0, 15.0, 3.25),
            circle(85.0, 15.0, 3.25),
            circle(85.0, 65.0, 3.25),
            circle(35.0, 65.0, 3.25),
        ],
    );
    let cut = from_sketch(&mut s, "sm_cutout", holes);
    assert_eq!(s.cx.build.errors, vec![]);
    let removed = T * PI * (400.0 + 4.0 * 3.25 * 3.25);
    assert!((before - volume(&s) - removed).abs() < 1e-3);
    for (feature, role) in [
        (base, Role::StartCap),
        (walls, Role::Bend),
        (flange, Role::Bend),
        (hem, Role::Bend),
        (hem, Role::StartCap),
    ] {
        assert!(named(&s, feature, role) > 0, "no {role:?} of {feature:?}");
    }
    assert_eq!(named(&s, cut, Role::Side), 5);

    // Unfold: the flat lengths from the K factor formula.
    let body = s.cx.build.shapes[0].feature;
    let ba = allowance(FRAC_PI_2, R);
    let wall_straight = 25.0 - S;
    let min_x = S - ba - wall_straight;
    let max_x = 120.0 + ba + 15.0 + allowance(PI, HEM_R) + 6.0;
    let max_y = 80.0 - S + ba + wall_straight;
    let flat = s.flat_pattern(body).expect("a flat pattern");
    close(flat.extent().x, max_x - min_x);
    close(flat.extent().y, max_y);
    assert!(s.run("sm_fold_unfold"));
    let (lo, hi) = bounds(&s);
    close(hi.x - lo.x, max_x - min_x);
    close(hi.y - lo.y, max_y);
    close(hi.z - lo.z, T);
    assert_eq!(named(&s, cut, Role::Side), 5, "the holes stay in the blank");
    // Each bend strip: inner and outer face and its two ends.
    assert_eq!(named(&s, flange, Role::Bend), 4);
    assert_eq!(named(&s, hem, Role::Bend), 4);
    // Fold again.
    assert!(s.run("sm_fold_unfold"));
    let (_, hi) = bounds(&s);
    close(hi.z, 25.0);

    // Save and open: the same part.
    let text = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert!((volume(&t) - volume(&s)).abs() < 1e-6);

    // Undo takes the cutout out; redo brings it back.
    let with_cut = volume(&s);
    assert!(s.run("undo"));
    assert!((volume(&s) - before).abs() < 1e-6);
    assert!(s.run("redo"));
    assert!((volume(&s) - with_cut).abs() < 1e-6);

    // Redefine the hem as longer.
    s.activate(hem);
    s.set_field("f_sm_flange_length", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None);
    let flat = s.flat_pattern(body).expect("a flat pattern");
    close(flat.extent().x, max_x - min_x + 2.0);
    assert!(matches!(
        s.cx.doc.feature(hem).map(|f| &f.kind),
        Some(FeatureKind::SmFlange(_))
    ));
}

/// A tear drop along a wall: past 180 degrees, down to the sheet.
#[test]
fn a_tear_drop_comes_down_to_the_sheet() {
    let mut s = Session::new();
    parameters(&mut s);
    let profile = sketch(&mut s, rectangle(60.0, 30.0));
    from_sketch(&mut s, "sm_wall", profile);
    let drop = on_edges(
        &mut s,
        "sm_tear_drop",
        &[(DVec3::new(60.0, 0.0, T), DVec3::new(60.0, 30.0, T))],
        "f_sm_flange_length",
        12.0,
        None,
    );
    assert_eq!(s.cx.build.errors, vec![]);
    let turn = tear_drop_turn(R, 12.0).unwrap();
    assert!(turn > PI && turn < 1.5 * PI);
    assert!(named(&s, drop, Role::Bend) >= 2);
    let (lo, _) = bounds(&s);
    close(lo.z, 0.0);
    let body = s.cx.build.shapes[0].feature;
    let flat = s.flat_pattern(body).expect("a flat pattern");
    close(flat.extent().x, 60.0 + allowance(turn, R) + 12.0);
}

/// A tab bent out of a flat blank along a sketch line.
#[test]
fn bend_from_flat_keeps_the_blank_and_folds_it() {
    let mut s = Session::new();
    parameters(&mut s);
    let profile = sketch(&mut s, rectangle(100.0, 40.0));
    from_sketch(&mut s, "sm_wall", profile);
    let line = sketch(
        &mut s,
        vec![SketchEntity::Line {
            a: DVec2::new(70.0, 0.0),
            b: DVec2::new(70.0, 40.0),
        }],
    );
    let bend = from_sketch(&mut s, "sm_bend_from_flat", line);
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(named(&s, bend, Role::Bend), 4);
    let ba = allowance(FRAC_PI_2, R);
    // The larger side stays: the bend starts BA/2 before the line, the
    // free leg is what remains of the 30 mm past it.
    let (lo, hi) = bounds(&s);
    close(lo.x, 0.0);
    close(hi.x, 70.0 - ba / 2.0 + S);
    close(hi.z, S + 30.0 - ba / 2.0);
    let body = s.cx.build.shapes[0].feature;
    let flat = s.flat_pattern(body).expect("a flat pattern");
    close(flat.extent().x, 100.0);
    close(flat.extent().y, 40.0);
    assert!(s.run("sm_fold_unfold"));
    let (lo, hi) = bounds(&s);
    close(hi.x - lo.x, 100.0);
    assert!(s.run("sm_fold_unfold"));
    // A hole cut in the leg that turned up, after the bend: it must not be
    // parallel to the sketch, so it is refused in words.
    let hole = sketch(&mut s, vec![circle(85.0, 20.0, 4.0)]);
    s.click_empty();
    assert!(s.run("sm_cutout"));
    s.click(hole, false);
    s.ok();
    assert!(s.error.is_some(), "the leg no longer lies under the sketch");
}

/// What cannot be built is said, and nothing is added.
#[test]
fn cutouts_and_flanges_that_cannot_be_made_are_refused() {
    let mut s = Session::new();
    parameters(&mut s);
    let profile = sketch(&mut s, rectangle(60.0, 30.0));
    from_sketch(&mut s, "sm_wall", profile);
    on_edges(
        &mut s,
        "sm_wall_on_edge",
        &[(DVec3::new(60.0, 0.0, T), DVec3::new(60.0, 30.0, T))],
        "f_sm_wall_on_edge_height",
        20.0,
        None,
    );
    let count = s.cx.doc.state.features.len();
    // A cut over the bent edge, one off the wall.
    for c in [circle(55.0, 15.0, 6.0), circle(200.0, 15.0, 6.0)] {
        let sk = sketch(&mut s, vec![c]);
        s.click_empty();
        assert!(s.run("sm_cutout"));
        s.click(sk, false);
        s.ok();
        assert!(s.error.is_some());
        s.cancel();
    }
    // A tear drop shorter than its radius.
    s.click_empty();
    assert!(s.run("sm_tear_drop"));
    click_edge(&mut s, DVec3::new(0.0, 0.0, T), DVec3::new(0.0, 30.0, T));
    s.set_field("f_sm_flange_length", FieldValue::Length(2.0));
    s.ok();
    assert!(s.error.is_some());
    s.cancel();
    assert_eq!(
        s.cx.doc.state.features.len(),
        count + 2,
        "only the sketches"
    );
}
