// SPDX-License-Identifier: AGPL-3.0-or-later
//! Printing study in the window (docs/design/additive.md) on a steel bar of
//! 120 by 20 by 10 that lies on its plate: time, mass and cost by hand, its
//! stresses in a static and a fatigue case, and the bar bent against its
//! warping.

use crate::analysis::{FormValues, Values};
use crate::bars::{analysis_of, clamp, push_down, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::doc::FeatureKind;
use crate::fatigue_tests::edit;
use crate::rotor_tests::solution_of;
use crate::static_case_tests::{accepted, solve};
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::DVec3;

const VOLUME: f64 = LENGTH * 20.0 * 10.0;

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// The bar printed lying, in cubes of 2.5 mm.
fn printing() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.disabled_reason("ana_printing_kept").is_some());
    assert!(begin_study(&mut ws, "ana_case_printing"));
    ws.set_field("f_ana_printing_cell", FieldValue::Length(2.5));
    number(&mut ws, "f_ana_printing_rate", 40.0);
    number(&mut ws, "f_ana_printing_price", 60.0);
    ws.ok();
    accepted(&ws);
    ws
}

fn values(ws: &mut Workspace) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_bar_takes_the_time_and_cost_worked_out_by_hand() {
    let mut ws = printing();
    let v = values(&mut ws);
    let near = |id: &str, want: f64, within: f64| {
        let got = v.numbers[id][0];
        assert!((got / want - 1.0).abs() < within, "{id}: {got} for {want}");
    };
    // 6 cm³ an hour, and 10 s after each layer of 0.03 mm.
    let time = VOLUME / 6000.0 * 3600.0 + 10.0 * 10.0 / 0.03;
    near("time", time, 1e-6);
    let mass = VOLUME * 7.85e-6;
    near("mass", mass, 0.01);
    near("cost", 40.0 * time / 3600.0 + 60.0 * mass, 0.01);
    assert_eq!(v.numbers["support"][0], 0.0, "nothing hangs");
    // It yields on the plate, and where it is bent back when it is cut off:
    // in neither state does it hold more than its strength.
    let strength = crate::material::builtin("Steel").unwrap().yield_strength;
    for id in ["on_plate", "residual"] {
        let part = v.numbers[id][0] / strength;
        assert!(part > 0.8 && part < 1.02, "{id}: {part} of the strength");
    }
    assert!(v.numbers["warp"][0] > 0.0);
    assert!(v.numbers["hottest"][0] > 293.0);
    // Four pictures of the build, but no two of the same layer.
    assert_eq!(v.tables["build"].len(), 3 + 2);
    assert_eq!(v.step, 4, "the part cut off is shown first");
}

#[test]
fn a_bar_held_at_one_end_bends_up_at_the_other() {
    let mut ws = printing();
    let free = values(&mut ws).numbers["warp"][0];
    // Stood on its end, all of the foot stays on the plate.
    edit(&mut ws);
    let options = &[];
    ws.set_field(
        "f_ana_printing_up",
        FieldValue::Choice {
            options,
            selected: 2,
        },
    );
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_printing_kept"));
    click_at(&mut ws, DVec3::new(0.0, 10.0, 5.0), -DVec3::X);
    ws.ok();
    accepted(&ws);
    let v = values(&mut ws);
    let height = 120.0;
    let layers = &v.charts["warmth"][0].1;
    assert!((layers.last().unwrap()[0] / height - 1.0).abs() < 1e-6);
    assert!(free > 0.0 && v.numbers["warp"][0] > 0.0);
}

#[test]
fn its_stresses_go_into_a_static_and_a_fatigue_case() {
    let mut ws = printing();
    let residual = values(&mut ws).numbers["residual"][0];
    assert!(ws.run("ana_study_from"));
    choose(&mut ws, "f_ana_study_from", "Static");
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_case_static"));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    // So little that only what was there before counts.
    push_down(&mut ws, 0.01);
    let largest = solve(&mut ws).max_von_mises;
    assert!(
        (largest / residual - 1.0).abs() < 0.01,
        "{largest}, {residual}"
    );
    // Its stresses do not come and go: no fatigue case takes them from it.
    assert!(begin_study(&mut ws, "ana_case_fatigue"));
    let from = ws.list_rows("f_ana_feed_stresses");
    let has = |name: &str| {
        let mut all = from.iter().filter_map(|r| r.text.as_deref());
        all.any(|t| t.starts_with(name))
    };
    assert!(has("Static.1") && !has("Static.2"), "{from:?}");
    choose(&mut ws, "f_ana_feed_residual", "Printing");
    ws.cancel();
}

#[test]
fn a_printed_bar_is_bent_against_its_warping() {
    let mut ws = printing();
    assert!(ws.run("ana_against_warp"));
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_against_no_result"));
    ws.cancel();
    let warp = values(&mut ws).numbers["warp"][0];
    let ana = ws.active_document().unwrap();
    assert!(ws.run("ana_against_warp"));
    assert!(ws.field_text("f_ana_against_most").is_empty());
    number(&mut ws, "f_ana_against_times", 1.0);
    ws.ok();
    accepted(&ws);
    ws.sync_products();
    assert_eq!(ws.error, None);
    let part = ws.documents().into_iter().find(|d| d.id != ana).unwrap().id;
    let meshes = |ws: &mut Workspace| {
        assert!(ws.activate_document(part));
        let all = ws.cx.doc.state.features.iter();
        let mesh = |f: &crate::doc::Feature| match &f.kind {
            FeatureKind::Mesh(m) => Some(m.mesh.clone()),
            _ => None,
        };
        all.filter_map(mesh).collect::<Vec<_>>()
    };
    let made = meshes(&mut ws);
    assert_eq!(made.len(), 1);
    assert!(made[0].is_closed());
    let far = made[0].vertices.iter().map(|p| {
        let inside = p.clamp(DVec3::ZERO, DVec3::new(LENGTH, 20.0, 10.0));
        (*p - inside).length()
    });
    let far = far.fold(0.0, f64::max);
    assert!(far > 0.0 && far <= warp * (1.0 + 1e-9), "{far} for {warp}");
    assert!(ws.run("undo"));
    ws.sync_products();
    assert!(meshes(&mut ws).is_empty());
}

/// A strip that rose gives the strain of a layer to the study, in one step.
#[test]
fn a_test_strip_sets_the_strain_of_the_study() {
    let mut ws = printing();
    edit(&mut ws);
    ws.set_field("f_ana_printing_yields", FieldValue::Bool(false));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_test_strip"));
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_strip_first"));
    let length = |ws: &mut Workspace, key, v| ws.set_field(key, FieldValue::Length(v));
    length(&mut ws, "f_ana_strip_length", 40.0);
    length(&mut ws, "f_ana_strip_cut", 30.0);
    length(&mut ws, "f_ana_strip_width", 4.0);
    length(&mut ws, "f_ana_strip_legs", 3.0);
    let find = |ws: &mut Workspace, rose| {
        ws.set_field("f_ana_strip_rose", FieldValue::Length(rose));
        ws.set_field("f_ana_strip_find", FieldValue::Button { enabled: true });
        let text = ws.field_text("f_ana_strip_found");
        let first = text.split(' ').next().unwrap();
        first.parse::<f64>().unwrap_or_else(|_| panic!("{text}"))
    };
    let (half, whole) = (find(&mut ws, 0.5), find(&mut ws, 1.0));
    assert!((whole / half - 2.0).abs() < 0.02, "{whole} for {half}");
    ws.ok();
    accepted(&ws);
    let strain = |ws: &Workspace| {
        let a = ws.cx.doc.analysis().unwrap();
        let study = a.study(ws.current_study().unwrap()).unwrap();
        let s = study.kind.form().unwrap().settings;
        [s.get("along_x"), s.get("along_y"), s.get("found_cell")]
    };
    let [x, y, cell] = strain(&ws);
    // Legs and gaps of 1 mm, and a third of 3 mm: 30 cubes in 30 mm.
    assert_eq!(cell, 1.0);
    assert!(x == y && (x / whole - 1.0).abs() < 1e-2, "{x} for {whole}");
    assert!(ws.run("undo"));
    assert_eq!(strain(&ws), [0.01, 0.01, 0.0]);
}

/// The study corrects in rounds, and the shape it found goes into the part.
#[test]
fn a_bar_is_bent_in_rounds() {
    let mut ws = printing();
    edit(&mut ws);
    let has = |ws: &Workspace, key| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(!has(&ws, "f_ana_printing_rounds_limit"));
    ws.set_field("f_ana_printing_rounds", FieldValue::Bool(true));
    assert!(has(&ws, "f_ana_printing_rounds_limit"));
    ws.set_field("f_ana_printing_pictures", whole(0));
    ws.set_field("f_ana_printing_rounds_most", whole(3));
    ws.ok();
    accepted(&ws);
    let v = values(&mut ws);
    let course = &v.charts["rounds"][0].1;
    assert!(!course.is_empty() && course.len() <= 4, "{course:?}");
    let least = course.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let left = v.numbers["left"][0];
    assert!((left / least - 1.0).abs() < 1e-9 && left <= course[0][1]);
    assert!(ws.run("ana_against_warp"));
    assert!(has(&ws, "f_ana_against_rounds"));
    ws.cancel();
}

fn whole(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 0,
        max: 100,
    }
}
