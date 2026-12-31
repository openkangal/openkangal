// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanism study in the window (docs/design/motion.md): the slider-crank of
//! the kinematics tests, in steel, analysed in motion.

use super::kinematics_tests::{gear_pair_of, slider_crank_of, Make};
use crate::analysis::{FormCell, FormValues, Values};
use crate::analysis_state::Status;
use crate::command::FieldValue;
use crate::common::studies::{begin_study, begin_with_static_case};
use crate::naming::SubRef;
use crate::session::Session;
use crate::workspace::Workspace;
use kangal_kernel::surface::Surface;
use kangal_motion::hand::SliderCrank;
use std::f64::consts::{PI, TAU};

fn steel(s: &mut Session) {
    s.click_empty();
    assert!(s.run("apply_material"));
    let rows = s.list_rows("f_mat_list");
    let steel = crate::material::builtin("Steel").expect("steel").name;
    let selected = rows.iter().position(|r| r.text.as_deref() == Some(&steel));
    let rows = rows.len();
    s.set_field("f_mat_list", FieldValue::List { rows, selected });
    s.ok();
    assert_eq!(s.error, None);
}

pub(super) fn in_steel(part: Make) -> Make {
    Box::new(move |s| {
        part(s);
        steel(s);
    })
}

/// The slider-crank in an analysis, its Mechanism study open.
pub(super) fn case() -> Workspace {
    let (mut ws, _) = slider_crank_of(&in_steel);
    ws.click_empty();
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_mechanism"), "{:?}", ws.error);
    ws
}

pub(super) fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let options = &[];
    ws.set_field(key, FieldValue::Choice { options, selected });
}

pub(super) fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// A gear of 20 and 50 teeth in steel, its Mechanism study open.
fn gear_case() -> Workspace {
    let (mut ws, _) = gear_pair_of(&in_steel);
    ws.click_empty();
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_mechanism"), "{:?}", ws.error);
    ws
}

/// Clicks the cylinder of this radius.
fn click_cylinder(ws: &mut Workspace, radius: f64) {
    let of = |s: &Surface| matches!(s, Surface::Cylinder(c) if (c.radius - radius).abs() < 1e-6);
    let found = ws.cx.build.shapes.iter().find_map(|shape| {
        let face = shape.solid.faces.iter().position(|f| of(&f.surface))?;
        Some((shape.feature, face))
    });
    let (feature, face) = found.expect("a cylinder of this radius");
    ws.click_sub(feature, SubRef::Face(face), false);
}

/// The joint of this name in the list.
pub(super) fn joint(ws: &mut Workspace, name: &str) {
    let rows = ws.list_rows("f_ana_mec_joints");
    let selected = rows.iter().position(|r| r.text.as_deref() == Some(name));
    assert!(selected.is_some(), "no joint {name}");
    let rows = rows.len();
    ws.set_field("f_ana_mec_joints", FieldValue::List { rows, selected });
}

fn has_row(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

pub(super) fn solved(ws: &mut Workspace) -> FormValues {
    ws.ok();
    assert_eq!(ws.error, None);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

/// A plate of 5 mm: its mass, t, and its inertia about its middle.
pub(super) fn plate([a, b]: [f64; 2], holes: &[[f64; 2]], density: f64) -> [f64; 2] {
    let own = a * b * (a * a + b * b) / 12.0;
    let hole = |[x, r]: &[f64; 2]| [PI * r * r, PI * r * r * (0.5 * r * r + x * x)];
    let gone = holes.iter().map(hole);
    let [area, second] = gone.fold([a * b, own], |[s, i], [t, j]| [s - t, i - j]);
    [5.0 * density * area, 5.0 * density * second]
}

pub(super) const SPEED: f64 = 600.0;

/// The even crank needs the torque of the closed form, at every moment.
#[test]
fn a_slider_crank_needs_the_torque_of_its_formula() {
    let mut ws = case();
    number(&mut ws, "f_ana_mec_time", 0.1);
    choose(&mut ws, "f_ana_mec_down", 0);
    joint(&mut ws, "Revolute.1");
    assert!(!has_row(&ws, "f_ana_mec_turn_speed"));
    choose(&mut ws, "f_ana_mec_moves", 1);
    assert!(has_row(&ws, "f_ana_mec_turn_speed"));
    // Rows of the other motion are not asked for.
    assert!(!has_row(&ws, "f_ana_mec_slide_speed"));
    number(&mut ws, "f_ana_mec_turn_speed", SPEED);
    let v = solved(&mut ws);

    let density = crate::material::builtin("Steel").unwrap().density * 1e-12;
    let [rod_mass, rod_inertia] = plate([120.0, 16.0], &[[50.0, 4.0], [-50.0, 4.0]], density);
    let formula = SliderCrank {
        crank: 30.0,
        rod: 100.0,
        speed: SPEED * TAU / 60.0,
        slider_mass: plate([40.0, 40.0], &[[0.0, 4.0]], density)[0],
        rod_mass,
        rod_inertia,
    };
    let (name, course) = &v.charts["drive_torque"][0];
    assert_eq!((name.as_str(), course.len()), ("Revolute.1", 201));
    // N·mm to N·m.
    let want = |t: f64| formula.torque(formula.speed * t) / 1000.0;
    let most = course.iter().map(|p| want(p[0]).abs()).fold(0.0, f64::max);
    for [t, torque] in course {
        let off = (torque - want(*t)).abs();
        assert!(off < 1e-6 * most, "{torque} for {} at {t}", want(*t));
    }
    assert!((v.numbers["drive_torque"][0] / most - 1.0).abs() < 1e-6);
    assert_eq!(v.numbers["free"], [0.0]);
    assert!(v.numbers["imbalance"][0] < 1e-3);
    // Four joints in a plane hold it three times too often across it.
    assert!(v
        .said
        .iter()
        .any(|s| s.text.contains("held more than once")));
    assert_eq!(v.tables["joints"].len(), 4);
    assert_eq!(v.tables["parts"].len(), 3);
    assert!(matches!(&v.tables["drives"][0][3], FormCell::Text(t) if t == "-"));

    // Results show it, and the report tells what was asked of the joint.
    assert!(ws.run("ana_results"));
    assert!(!ws.field_text("ana_mec_drive_torque").is_empty());
    assert!(ws.preview.is_some());
    ws.cancel();
}

/// Let go without a drive it swings under its weight and keeps its energy;
/// what was typed comes back when the case is opened again.
#[test]
fn a_mechanism_without_a_drive_falls() {
    let mut ws = case();
    number(&mut ws, "f_ana_mec_time", 0.5);
    // Down is -Y: the crank starts level.
    choose(&mut ws, "f_ana_mec_down", 2);
    joint(&mut ws, "Revolute.1");
    choose(&mut ws, "f_ana_mec_moves", 4);
    let v = solved(&mut ws);
    assert_eq!(v.numbers["free"], [1.0]);
    assert!(v.numbers["imbalance"][0] < 0.01, "{:?}", v.numbers);
    assert!(!v.tables.contains_key("drives"));
    let angle = &v.charts["angle"][0].1;
    assert!(angle.iter().any(|p| p[1].abs() > 0.5), "it does not move");

    let id = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    joint(&mut ws, "Revolute.1");
    let row = ws.dialog().unwrap();
    let row = row.iter().find(|f| f.key == "f_ana_mec_moves");
    let selected = row.map(|f| f.value);
    assert!(matches!(
        selected,
        Some(FieldValue::Choice { selected: 4, .. })
    ));
    // A joint slowed down is another motion: the solution no longer holds.
    number(&mut ws, "f_ana_mec_damping_turn", 0.5);
    ws.ok();
    assert_eq!(ws.error, None);
    let changed = Status::OutOfDate { computed: true };
    assert_eq!(ws.analysis_status(), Some(changed));
}

/// The mechanism goes to the worker with its joints, groups and laws.
#[test]
fn a_mechanism_goes_over_the_border() {
    crate::border::watched(1, a_mechanism_without_a_drive_falls);
}

/// Without a drive the slider-crank comes to rest with its crank straight
/// down: all heights go with that of the crank pin.
#[test]
fn a_mechanism_starts_where_it_rests() {
    let mut ws = case();
    number(&mut ws, "f_ana_mec_time", 0.1);
    choose(&mut ws, "f_ana_mec_down", 2);
    ws.set_field("f_ana_mec_rest", FieldValue::Bool(true));
    joint(&mut ws, "Revolute.1");
    choose(&mut ws, "f_ana_mec_moves", 4);
    let v = solved(&mut ws);
    assert_eq!(v.tables["swings"].len(), 1);
    assert!(v.numbers["slowest_swing"][0] > 0.0);
    let angles = &v.charts["angle"];
    let crank = &angles.iter().find(|l| l.0 == "Revolute.1").unwrap().1;
    for [_, angle] in crank {
        assert!((angle - crank[0][1]).abs() < 1e-5, "{angle}");
    }
    assert!(v.said.iter().any(|s| s.text.contains("comes back there")));
    // The parts hang still, so the joints carry their weights and no more.
    let force = &v.charts["joint_force"][0].1;
    assert!(force
        .iter()
        .all(|p| (p[1] / force[0][1] - 1.0).abs() < 1e-3));
}

/// A torque by table in the joint of the drive takes its part off what the
/// drive needs.
#[test]
fn a_table_in_a_joint_helps_its_drive() {
    let mut ws = case();
    number(&mut ws, "f_ana_mec_time", 0.1);
    choose(&mut ws, "f_ana_mec_down", 0);
    joint(&mut ws, "Revolute.1");
    choose(&mut ws, "f_ana_mec_moves", 1);
    number(&mut ws, "f_ana_mec_turn_speed", SPEED);
    let rows = ws.list_rows("f_ana_mec_joints");
    let place = rows
        .iter()
        .position(|r| r.text.as_deref() == Some("Revolute.1"));
    let alone = solved(&mut ws).charts["drive_torque"][0].1.clone();

    ws.click_empty();
    assert!(ws.run("ana_mechanism_force"), "{:?}", ws.error);
    choose(&mut ws, "f_ana_mec_table_acts", 2);
    choose(&mut ws, "f_ana_mec_table_over", 1);
    let value = place.unwrap() as i64 + 1;
    ws.set_field(
        "f_ana_mec_table_of_joint",
        FieldValue::Integer {
            value,
            min: 1,
            max: 999,
        },
    );
    ws.set_field("f_ana_mec_table_repeats", FieldValue::Bool(true));
    ws.set_field_text("f_ana_mec_table_rows", "0 2; 360 2");
    let v = solved(&mut ws);
    let helped = v.charts["drive_torque"].iter();
    let helped = &helped.clone().find(|l| l.0 == "Revolute.1").unwrap().1;
    for (a, b) in alone.iter().zip(helped) {
        assert!((a[1] - b[1] - 2.0).abs() < 1e-6, "{a:?} {b:?}");
    }
}

/// The wheel is braked by 1 N·m·s/rad at two fifths of a turn a second: its
/// teeth push with that torque over the base circle, and so does its bearing.
/// It also holds the key of the wheel, 480 mm3 of steel 28 off the axis, which
/// has turned by 14.4 degrees and pulls outwards.
#[test]
fn teeth_push_the_bearings_of_their_wheels() {
    let mut ws = gear_case();
    number(&mut ws, "f_ana_mec_time", 0.1);
    choose(&mut ws, "f_ana_mec_down", 0);
    joint(&mut ws, "Revolute.1");
    choose(&mut ws, "f_ana_mec_moves", 1);
    number(&mut ws, "f_ana_mec_turn_speed", 60.0);
    joint(&mut ws, "Revolute.2");
    number(&mut ws, "f_ana_mec_damping_turn", 1.0);
    ws.ok();
    assert_eq!(ws.error, None);

    ws.click_empty();
    assert!(ws.run("ana_mechanism_teeth"), "{:?}", ws.error);
    click_cylinder(&mut ws, 20.0);
    click_cylinder(&mut ws, 50.0);
    assert!(!has_row(&ws, "f_ana_mec_teeth_play"));
    let count = |value| FieldValue::Integer {
        value,
        min: 5,
        max: 9999,
    };
    ws.set_field("f_ana_mec_teeth_first", count(20));
    ws.set_field("f_ana_mec_teeth_second", count(50));
    let v = solved(&mut ws);
    let push = 1000.0 * 0.4 * TAU / (50.0 * 20f64.to_radians().cos());
    let FormCell::Number(told) = v.tables["teeth"][0][1] else {
        panic!("{:?}", v.tables["teeth"]);
    };
    assert!((told.abs() / push - 1.0).abs() < 1e-6, "{told} for {push}");
    let force = &v.charts["joint_force"];
    let second = &force.iter().find(|l| l.0 == "Revolute.2").unwrap().1;
    let last = second[second.len() - 1][1];
    let pull = 7.85e-6 * 480.0 * 0.028 * (0.4 * TAU).powi(2);
    let (key, flank) = (14.4f64.to_radians(), 20f64.to_radians());
    let held = (push * flank.sin() + pull * key.cos()).hypot(push * flank.cos() - pull * key.sin());
    assert!((last / held - 1.0).abs() < 1e-8, "{last} for {held}");
}

/// What wears is told only for the joints that ask for it.
#[test]
fn a_pin_that_wears_has_its_row() {
    let mut ws = case();
    number(&mut ws, "f_ana_mec_time", 0.1);
    joint(&mut ws, "Revolute.1");
    choose(&mut ws, "f_ana_mec_moves", 1);
    number(&mut ws, "f_ana_mec_turn_speed", SPEED);
    assert!(!has_row(&ws, "f_ana_mec_radius"));
    number(&mut ws, "f_ana_mec_wear", 10.0);
    assert!(has_row(&ws, "f_ana_mec_radius"));
    ws.set_field("f_ana_mec_length", FieldValue::Length(5.0));
    let v = solved(&mut ws);
    let row = &v.tables["wear"];
    assert_eq!(row.len(), 1);
    let FormCell::Number(way) = row[0][1] else {
        panic!("{row:?}");
    };
    // The hole of 5 mm, over a tenth of a second.
    let want = 5.0 * SPEED * TAU / 60.0 * 0.1;
    assert!((way / want - 1.0).abs() < 1e-6, "{way} for {want}");
}
