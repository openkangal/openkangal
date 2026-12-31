// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optimise Shape and Shape into Part in the window
//! (docs/design/optimise-shape.md): an arm held at one end and pressed at the
//! other.

use crate::analysis::{item, FormCell, FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::plates::field;
use crate::common::products::pad;
use crate::common::studies::begin_study;
use crate::doc::FeatureKind;
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const LONG: f64 = 60.0;
const HIGH: f64 = 20.0;
const THICK: f64 = 10.0;

fn side(s: &mut Session) {
    assert!(s.run("profile"));
    let corners = [(0.0, 0.0), (LONG, 0.0), (LONG, HIGH), (0.0, HIGH)];
    for (x, y) in corners.into_iter().chain([corners[0]]) {
        s.point(DVec2::new(x, y), 0.01);
    }
}

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// Chooses number `selected` of a row.
fn pick(ws: &mut Workspace, key: &'static str, selected: usize) {
    let FieldValue::Choice { options, .. } = field(ws, key) else {
        panic!("{key} is no choice");
    };
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// The middle of an end face.
fn middle(x: f64) -> DVec3 {
    DVec3::new(x, 0.5 * HIGH, 0.5 * THICK)
}

/// The arm with a case of the kind `command`; `more` fills its rows.
fn arm_with(command: &str, more: impl Fn(&mut Workspace)) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, side, THICK);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(begin_study(&mut ws, command));
    number(&mut ws, "f_ana_shape_volume", 40.0);
    ws.set_field("f_ana_shape_voxel", FieldValue::Length(2.0));
    let rounds = FieldValue::Integer {
        value: 30,
        min: 5,
        max: 1000,
    };
    ws.set_field("f_ana_shape_rounds", rounds);
    more(&mut ws);
    ws.ok();
    accepted(&ws);
    ws
}

/// Command `id` on the end at `x`, its numbers typed.
fn at_end(ws: &mut Workspace, id: &str, x: f64, values: &[(&'static str, f64)]) {
    assert!(ws.run(id), "{id}");
    let out = if x > 0.0 { DVec3::X } else { -DVec3::X };
    click_at(ws, middle(x), out);
    for (key, v) in values {
        number(ws, key, *v);
    }
    ws.ok();
    accepted(ws);
}

/// The arm, clamped at `x = 0` and pressed on its far end, with its case.
fn arm() -> Workspace {
    let mut ws = arm_with("ana_case_shape", |_| ());
    at_end(&mut ws, "ana_clamp", 0.0, &[]);
    at_end(&mut ws, "ana_pressure", LONG, &[("f_ana_pressure", 5.0)]);
    ws
}

fn solved(ws: &mut Workspace) -> FormValues {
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

#[test]
fn a_shape_goes_from_its_loads_into_the_part() {
    let mut ws = arm();
    // Nothing is worked out yet: the reason comes as a notice, no dialog.
    assert!(ws.run("ana_shape_to_part"));
    assert_eq!(ws.notice, Some("err_ana_shape_none"));
    assert_eq!(ws.active_id(), None);
    ws.notice = None;
    let v = solved(&mut ws);
    // A pulled bar can lose material evenly only: with 40 % it is at best
    // 2.5 times as soft.
    let softer = v.numbers["softer"][0];
    assert!((2.0..6.0).contains(&softer), "{softer}");
    let left = v.numbers["volume"][0];
    assert!((left - 40.0).abs() < 6.0, "{left}");
    assert_eq!(v.tables["cases"].len(), 1);
    let FormCell::Number(full) = v.tables["cases"][0][1] else {
        panic!("{:?}", v.tables["cases"]);
    };
    // Work of the full bar: p² A L / E, with E = 200 GPa, in J; the clamp
    // stiffens it a little.
    let by_hand = 5.0 * 5.0 * HIGH * THICK * LONG / 200_000.0 / 1000.0;
    assert!((full / by_hand - 1.0).abs() < 0.12, "{full} for {by_hand}");
    assert!(v.body.is_some());

    // Into the part, cut by its faces; Undo takes it out of both.
    let part = ws.cx.analysis.source.as_ref().unwrap().link.id.clone();
    let shapes = |ws: &Workspace| -> usize {
        let given = |f: &&crate::doc::Feature| matches!(&f.kind, FeatureKind::Implicit(b) if b.origin.is_some());
        let all = ws.documents().into_iter();
        let mut docs = all.filter_map(|d| ws.document(d.id)).map(|s| &s.cx.doc);
        let own = docs.find(|d| d.meta.id == part).unwrap();
        own.state.features.iter().filter(given).count()
    };
    assert_eq!(shapes(&ws), 0);
    assert!(ws.run("ana_shape_to_part"));
    ws.ok();
    ws.take_file_request();
    assert_eq!(ws.error, None);
    assert_eq!(shapes(&ws), 1);
    assert!(ws.run("undo"));
    assert_eq!(shapes(&ws), 0);
}

/// Faces nothing loads or holds can be kept too.
#[test]
fn faces_are_marked_to_keep_their_material() {
    let mut ws = arm();
    let id = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(item(id), false);
    assert!(ws.disabled_reason("ana_keep_material").is_none());
    assert!(ws.run("ana_keep_material"));
    click_at(&mut ws, DVec3::new(0.5 * LONG, 0.0, 0.5 * THICK), -DVec3::Y);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let loads = &a.study(ws.current_study().unwrap()).unwrap().loads;
    assert!(loads.iter().any(|l| l.name == "Keep Material.1"));
}

/// The part swings with a mass at its end: material goes to where it bends and
/// away from the end, so the lowest frequency falls by less than the material.
#[test]
fn a_part_with_a_mass_is_made_to_swing_fast() {
    let mut ws = arm_with("ana_case_shape", |ws| {
        pick(ws, "f_ana_shape_goal", 3);
        // The edges sharpen five times, each after a fifth of these at the latest. With 30
        // they do before the voxels have settled, and the arm falls into two pieces, which
        // is told. It ends by itself after about 42.
        let rounds = FieldValue::Integer {
            value: 150,
            min: 5,
            max: 1000,
        };
        ws.set_field("f_ana_shape_rounds", rounds);
    });
    at_end(&mut ws, "ana_clamp", 0.0, &[]);
    at_end(
        &mut ws,
        "ana_carried_mass",
        LONG,
        &[("f_ana_carried_mass", 2.0)],
    );
    let v = solved(&mut ws);
    let (tone, full) = (v.numbers["tone"][0], v.numbers["tone_full"][0]);
    // It bends the thin way: a beam with a mass at its end, whose own mass,
    // 94 g, hardly counts; shear softens it a little.
    let stiff = 3.0 * 200_000.0 * HIGH * THICK.powi(3) / 12.0 / LONG.powi(3);
    let by_hand = (stiff / 2.0e-3).sqrt() / std::f64::consts::TAU;
    assert!((full / by_hand - 1.0).abs() < 0.12, "{full} for {by_hand}");
    // Its ends alone, which are kept, would hold nothing up; 40 % of the width all
    // along gives 0.63, and voxels lose some of it.
    assert!(tone > 0.55 * full && tone < full, "{tone} of {full}");
    assert!(v.tables["tones"].len() >= 3 && !v.tables.contains_key("cases"));
    assert!(!v.numbers.contains_key("softer") && v.body.is_some());
}

/// Its own weight alone would leave nothing: it is refused with the reason, and
/// taken beside a pressure.
#[test]
fn a_part_is_not_shaped_by_its_own_weight_alone() {
    let mut ws = arm_with("ana_case_shape", |_| ());
    at_end(&mut ws, "ana_clamp", 0.0, &[]);
    assert!(ws.run("ana_acceleration"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    if ws.active_id().is_some() {
        ws.cancel();
    }
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(why.contains("only the mass of the part itself"), "{why}");
    at_end(&mut ws, "ana_pressure", LONG, &[("f_ana_pressure", 5.0)]);
    let v = solved(&mut ws);
    assert!(v.numbers["softer"][0] > 1.0);
}

/// Three pieces one after the other along the arm: X, the usual axis.
fn three_along(ws: &mut Workspace) {
    pick(ws, "f_ana_shape_copies", 1);
    let three = FieldValue::Integer {
        value: 3,
        min: 2,
        max: 360,
    };
    ws.set_field("f_ana_shape_copies_count", three);
}

/// A third of the 60 mm is 20 mm, ten of the voxels of 2 mm that are asked for:
/// they stay as large as they are, for the shape and for the path of heat.
#[test]
fn copies_along_the_arm_are_each_a_third_of_it() {
    let mut ws = arm_with("ana_case_shape", three_along);
    at_end(&mut ws, "ana_clamp", 0.0, &[]);
    at_end(&mut ws, "ana_pressure", LONG, &[("f_ana_pressure", 5.0)]);
    let shape = solved(&mut ws);
    let mut ws = arm_with("ana_case_heat_path", three_along);
    let cold = [(
        "f_ana_degrees",
        20.0 + crate::analysis_sensors::ZERO_CELSIUS,
    )];
    at_end(&mut ws, "ana_fixed_temperature", 0.0, &cold);
    at_end(&mut ws, "ana_heat_flow", LONG, &[("f_ana_heat_flow", 5.0)]);
    let heat = solved(&mut ws);
    for v in [shape, heat] {
        let voxel = v.numbers["voxel"][0];
        assert!((voxel - 2.0).abs() < 1e-6, "{voxel}");
        assert!(v.body.is_some());
    }
}

/// Heat goes along the arm from its far end to the cold one: with 40 % of the
/// material it is at best 2.5 times as warm.
#[test]
fn heat_finds_a_path_through_the_arm() {
    let mut ws = arm_with("ana_case_heat_path", |_| ());
    let cold = 20.0 + crate::analysis_sensors::ZERO_CELSIUS;
    at_end(
        &mut ws,
        "ana_fixed_temperature",
        0.0,
        &[("f_ana_degrees", cold)],
    );
    at_end(&mut ws, "ana_heat_flow", LONG, &[("f_ana_heat_flow", 5.0)]);
    let v = solved(&mut ws);
    let warmer = v.numbers["warmer"][0];
    assert!((2.2..4.0).contains(&warmer), "{warmer}");
    let rise = |id: &str| v.numbers[id][0] - cold;
    let times = rise("hottest") / rise("hottest_full");
    assert!(
        rise("hottest_full") > 0.0 && (2.2..5.0).contains(&times),
        "{times}"
    );
    assert!(v.body.is_some());
}
