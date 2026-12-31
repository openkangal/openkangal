// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a turning body let go, and shields (docs/design/impact-cases.md), in
//! the window: the steel bar of 120 by 20 by 10, and a block against a strip.

use crate::analysis::{ImpactValues, ShieldVerdict, StudyKind, Toward, Values};
use crate::bars::{analyse, analysis_of, choose_row, clamp, press, Made, LENGTH};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{circle, pad, rectangle};
use crate::common::studies::begin_study;
use crate::naming::SubRef;
use crate::rotor_tests::{click_seat, solution_of, MIDDLE, SEAT, STIFFNESS};
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// mm, from the axis to the middle of the bar.
const ARM: f64 = 100.0;
/// 100 radians a second.
const TURNS: f64 = 3000.0 / PI;

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// Computes the current case; its numbers when there are any.
fn computed(ws: &mut Workspace) -> Option<ImpactValues> {
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    let study = ws.cx.doc.analysis().unwrap().study(id).unwrap();
    study.solution.as_ref()?.as_impact().cloned()
}

/// The bar is let go by something that turned about Z, so far beside its
/// middle, and flies with its end first against a wall.
fn thrown(ws: &mut Workspace, arm: f64) -> Option<ImpactValues> {
    assert!(begin_study(ws, "ana_case_impact"));
    ws.set_field("f_ana_thrown", FieldValue::Bool(true));
    // The speed comes from the turning now.
    let rows = ws.dialog().unwrap();
    assert!(rows
        .iter()
        .all(|f| f.key != "f_ana_hit_speed" && f.key != "f_ana_toward"));
    number(ws, "f_ana_thrown_turns", TURNS);
    let options = Toward::KEYS;
    let selected = Toward::Z.index();
    ws.set_field(
        "f_ana_thrown_about",
        FieldValue::Choice { options, selected },
    );
    ws.set_field("f_ana_thrown_x", FieldValue::Length(LENGTH / 2.0));
    ws.set_field("f_ana_thrown_y", FieldValue::Length(10.0 - arm));
    ws.ok();
    accepted(ws);
    computed(ws)
}

#[test]
fn a_bar_let_go_brings_its_speed_and_its_turning_and_leaves_an_unbalance() {
    let mut ws = analysis_of(Made::OneBody);
    let v = thrown(&mut ws, ARM).unwrap();
    // 100 rad/s times 100 mm.
    assert!((v.speed - 10.0).abs() < 0.01, "{}", v.speed);
    let left = v.left.unwrap();
    assert!((left.offset - ARM).abs() < 0.01, "{left:?}");
    // m v² / 2 and J w² / 2, with J of the bar about its middle, in kg m².
    let turning = left.mass * (LENGTH * LENGTH + 400.0) / 12.0 * 1e-6 * 1e4 / 2.0;
    let going = left.mass * 100.0 / 2.0;
    let brought = v.energy() / (going + turning);
    assert!((brought - 1.0).abs() < 0.03, "{} J", v.energy());
    // The mass of 24 000 mm³ of steel, and m r w².
    assert!((left.mass - 0.188).abs() < 0.003, "{left:?}");
    assert!((left.force() / (left.mass * 0.1 * 1e4) - 1.0).abs() < 1e-3);
    assert!(v.contact.is_some() && v.shield.is_none());
    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Impact.1");
    let said = ws.field_text("f_ana_left_unbalance");
    assert!(said.ends_with("g·mm"), "{said}");
    ws.cancel();
}

#[test]
fn what_turns_about_its_own_middle_does_not_reach_a_wall() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(thrown(&mut ws, 0.0).is_none());
}

/// A block of 10 in front of a strip 2 thick and 60 long, held at both ends.
fn block_and_strip() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let of = |ws: &mut Workspace, from: [f64; 2], to: [f64; 2]| {
        let corners = [from, to].map(DVec2::from_array);
        pad(ws, false, rectangle(corners[0], corners[1]), 10.0);
    };
    of(&mut ws, [0.0, 25.0], [10.0, 35.0]);
    ws.click_empty();
    assert!(ws.run("insert_body"));
    of(&mut ws, [10.2, 0.0], [12.2, 60.0]);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(2.0));
    ws.ok();
    accepted(&ws);
    ws
}

/// The block flies with `speed` m/s along X for `time` ms.
fn against_strip(ws: &mut Workspace, speed: f64, time: f64, breaks_at: f64) -> ImpactValues {
    assert!(begin_study(ws, "ana_case_impact"));
    // Everything but the shield flies.
    choose_row(ws, "f_ana_shield", 1);
    number(ws, "f_ana_hit_speed", speed);
    let options = Toward::KEYS;
    let selected = Toward::X.index();
    ws.set_field("f_ana_toward", FieldValue::Choice { options, selected });
    number(ws, "f_ana_breaks_at", breaks_at);
    number(ws, "f_ana_follow", time);
    ws.ok();
    accepted(ws);
    for (y, normal) in [(0.0, -DVec3::Y), (60.0, DVec3::Y)] {
        assert!(ws.run("ana_clamp"));
        click_at(ws, DVec3::new(11.2, y, 5.0), normal);
        ws.ok();
        accepted(ws);
    }
    let v = computed(ws).unwrap();
    eprintln!("{speed} m/s: {:?}", v.shield);
    assert!(v.left.is_none());
    v
}

#[test]
fn a_strip_holds_bulges_and_is_gone_through() {
    let mut ws = block_and_strip();
    let slow = against_strip(&mut ws, 1.0, 1.2, 0.0).shield.unwrap();
    assert_eq!(slow.verdict(), ShieldVerdict::Held, "{slow:?}");
    let hard = against_strip(&mut ws, 20.0, 1.2, 0.0).shield.unwrap();
    assert_eq!(hard.verdict(), ShieldVerdict::Bulged, "{hard:?}");
    assert!(hard.bulge() > slow.bulge() && hard.each[0].passed == 0.0);
    let fast = against_strip(&mut ws, 300.0, 0.3, 10.0).shield.unwrap();
    assert_eq!(fast.verdict(), ShieldVerdict::Through, "{fast:?}");
    assert!(fast.left > 100.0 && fast.left < 300.0, "{fast:?}");
    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Impact.3");
    assert!(ws.field_text("f_ana_shield_verdict").starts_with("Through"));
    assert_eq!(ws.list_rows("f_ana_shields").len(), 1);
    ws.cancel();
}

/// It does not get there in the time: no verdict.
#[test]
fn a_shield_nothing_reached_has_no_verdict() {
    let mut ws = block_and_strip();
    assert!(against_strip(&mut ws, 1.0, 0.05, 0.0).shield.is_none());
}

/// Pulled in a static case and let go: the blow starts with the stress and
/// the energy of that case, and with nothing that holds or pulls it.
#[test]
fn a_blow_starts_from_the_state_of_a_static_case() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, -20_000.0);
    assert!(begin_study(&mut ws, "ana_case_impact"));
    choose(&mut ws, "f_ana_feed_started", "Static");
    number(&mut ws, "f_ana_hit_speed", 1.0);
    number(&mut ws, "f_ana_follow", 0.02);
    ws.ok();
    accepted(&ws);
    let v = computed(&mut ws).unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let still = a.studies[0].solution.as_ref().unwrap();
    let still = still.as_static().unwrap();
    let kept = v.history[0].elastic / still.energy.unwrap();
    assert!((kept - 1.0).abs() < 0.03, "{kept} of the energy");
    let first = v.moments[0].von_mises.value / still.max_von_mises;
    assert!((first - 1.0).abs() < 0.05, "{first} of the stress");
    // Without it the bar starts free of stress.
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert!(study.restraints.is_empty() && study.loads.is_empty());
}

/// A straight edge along Z of the bar and a click on it.
#[test]
fn the_axis_is_taken_from_an_edge() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_impact"));
    ws.set_field("f_ana_thrown", FieldValue::Bool(true));
    let shape = &ws.cx.build.shapes[0];
    let corner = DVec3::new(LENGTH, 20.0, 0.0);
    let at = |e: &kangal_kernel::brep::Edge| [e.eval(e.t0), e.eval(e.t1)];
    let upright = |e: &kangal_kernel::brep::Edge| {
        at(e)
            .iter()
            .all(|p| (*p - corner).truncate().length() < 1e-6)
    };
    let edge = shape.solid.edges.iter().position(upright).unwrap();
    let feature = shape.feature;
    ws.click_sub(feature, SubRef::Edge(edge), false);
    let rows = ws.dialog().unwrap();
    let length = |key| {
        let row = rows.iter().find(|f| f.key == key).unwrap();
        match row.value {
            FieldValue::Length(v) => v,
            other => panic!("{other:?}"),
        }
    };
    assert!((length("f_ana_thrown_x") - LENGTH).abs() < 1e-9);
    assert!((length("f_ana_thrown_y") - 20.0).abs() < 1e-9);
    ws.ok();
    accepted(&ws);
    let study = ws.cx.doc.analysis().unwrap();
    let study = study.study(ws.current_study().unwrap()).unwrap();
    let StudyKind::Impact(hit) = study.kind else {
        panic!("{:?}", study.kind)
    };
    let own = hit.thrown.unwrap();
    assert_eq!((own.about, own.along), (Toward::Z, None));
}

/// A chip beside the shaft flies off; the shaft then swings with what is
/// missing. Far below its critical speed the bearings share `m r w²` by their
/// distances from it.
#[test]
fn the_unbalance_left_behind_goes_into_an_unbalance_case() {
    /// 1/min, of the shaft afterwards.
    const RUNS: f64 = 1000.0;
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    for (i, [r, length]) in [SEAT, MIDDLE, SEAT].into_iter().enumerate() {
        pad(&mut ws, i > 0, circle(DVec2::ZERO, r), length);
    }
    ws.click_empty();
    assert!(ws.run("insert_body"));
    // Its middle is 17.5 from the axis and 5 up.
    let corners = [DVec2::new(15.0, -2.5), DVec2::new(20.0, 2.5)];
    pad(&mut ws, false, rectangle(corners[0], corners[1]), 10.0);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_impact"));
    choose_row(&mut ws, "f_ana_flies", 2);
    ws.set_field("f_ana_thrown", FieldValue::Bool(true));
    number(&mut ws, "f_ana_follow", 0.002);
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_unbalance"));
    choose(&mut ws, "f_ana_feed_left", "Impact.1");
    number(&mut ws, "f_ana_unbalance_running", RUNS);
    ws.ok();
    accepted(&ws);
    let whole = MIDDLE[1] + 2.0 * SEAT[1];
    for z in [0.5 * SEAT[1], whole - 0.5 * SEAT[1]] {
        assert!(ws.run("ana_shaft_bearing"));
        click_seat(&mut ws, z);
        number(&mut ws, "f_ana_bearing_stiffness", STIFFNESS);
        ws.ok();
        accepted(&ws);
    }
    let Values::Form(v) = solution_of(&mut ws).values else {
        panic!("no values of a form")
    };
    let a = ws.cx.doc.analysis().unwrap();
    let blow = a.studies.iter().find(|s| s.name == "Impact.1").unwrap();
    let blow = blow.solution.as_ref().unwrap().as_impact().unwrap();
    let left = blow.left.unwrap();
    assert!((left.offset - 17.5).abs() < 0.01, "{left:?}");
    let speed = RUNS * PI / 30.0;
    let pull = left.amount() * 1e-6 * speed * speed;
    // The bearings stand at 10 and 130.
    let want = pull * 125.0 / 120.0;
    let got = v.numbers["running_force"][0];
    assert!((got / want - 1.0).abs() < 0.06, "{got} for {want}");
    // The chip is not a part of the shaft any more.
    let shaft = 7.85e-6 * PI * (2.0 * SEAT[0].powi(2) * SEAT[1] + MIDDLE[0].powi(2) * MIDDLE[1]);
    assert!((v.numbers["mass"][0] / shaft - 1.0).abs() < 0.005);
    assert_eq!(
        v.charts["swing"].len(),
        3,
        "two bearings and what is missing"
    );
}
