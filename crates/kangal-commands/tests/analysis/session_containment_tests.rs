// SPDX-License-Identifier: AGPL-3.0-or-later
//! Containment study (docs/design/impact-cases.md, "A piece that breaks
//! off"), in the window: a wheel in a ring that half of it, and a peg on it
//! that all of it, flies against.

use crate::analysis::{ElementOrder, Hit, ImpactValues, Piece, ShieldVerdict, StudyKind};
use crate::bars::analyse;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{circle, pad, rectangle};
use crate::common::studies::begin_study;
use crate::rotor_tests::click_seat;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// mm: bore and outside of the wheel, inside and outside of the ring.
const WHEEL: [f64; 2] = [5.0, 20.0];
const RING: [f64; 2] = [22.0, 24.0];
const THICK: f64 = 4.0;
/// kg/mm³.
const STEEL: f64 = 7.85e-6;

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// Two circles about the origin.
fn tube(ws: &mut Workspace, radii: [f64; 2], height: f64) {
    let draw = |s: &mut crate::session::Session| {
        circle(DVec2::ZERO, radii[0])(s);
        circle(DVec2::ZERO, radii[1])(s);
    };
    pad(ws, false, draw, height);
}

/// The wheel in its ring, with a peg on it when `with_peg`.
fn wheel_in_ring(with_peg: bool) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    tube(&mut ws, WHEEL, THICK);
    if with_peg {
        let corners = [DVec2::new(10.0, -3.0), DVec2::new(14.0, 3.0)];
        pad(&mut ws, true, rectangle(corners[0], corners[1]), 8.0);
    }
    ws.click_empty();
    assert!(ws.run("insert_body"));
    tube(&mut ws, RING, if with_peg { 12.0 } else { THICK });
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    // Halves fly for long: a step is as short as the smallest element, so
    // straight elements of nearly one size. The peg is thin and flies shortly.
    ws.set_field(
        "f_ana_size",
        FieldValue::Length(if with_peg { 2.0 } else { 3.0 }),
    );
    if !with_peg {
        ws.set_field("f_ana_min_size", FieldValue::Length(2.0));
        let options = ElementOrder::KEYS;
        let selected = 1;
        ws.set_field("f_ana_order", FieldValue::Choice { options, selected });
    }
    ws.ok();
    accepted(&ws);
    ws
}

fn hit(ws: &Workspace) -> Hit {
    let a = ws.cx.doc.analysis().unwrap();
    match a.study(ws.current_study().unwrap()).unwrap().kind {
        StudyKind::Impact(hit) => hit,
        other => panic!("{other:?}"),
    }
}

/// Opens the command with the wheel clicked; `time` in ms.
fn begin(ws: &mut Workspace, turns: f64, breaks_at: f64, time: f64) {
    assert!(begin_study(ws, "ana_case_containment"));
    // The first click is for the axis.
    click_seat(ws, 0.5 * THICK);
    number(ws, "f_ana_thrown_turns", turns);
    number(ws, "f_ana_breaks_at", breaks_at);
    number(ws, "f_ana_follow", time);
}

/// Holds the ring at its lower end and computes.
fn computed(ws: &mut Workspace) -> ImpactValues {
    assert!(ws.run("ana_clamp"));
    let middle = 0.5 * (RING[0] + RING[1]);
    click_at(ws, DVec3::new(middle, 0.0, 0.0), -DVec3::Z);
    ws.ok();
    accepted(ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let v = solution.as_impact().unwrap().clone();
    eprintln!("{:?}\n{:?}\n{:?}", v.shield, v.left, v.bearings);
    v
}

/// Half the wheel leaves with the speed of its middle; the ring stops it,
/// the bearing carries `m r w²` of what is left and up to twice that when it
/// comes at once.
///
/// The half goes straight on and turns on, so after the angle `a` it is off the
/// axis by `arm sqrt((1 - cos a)² + (a - sin a)²)`: 2 mm, the gap, after 0.65 ms.
/// It comes back to the other half after 0.9 ms at the earliest.
#[test]
fn half_a_wheel_is_held_and_leaves_its_unbalance() {
    /// 1/min.
    const TURNS: f64 = 10_000.0;
    let mut ws = wheel_in_ring(false);
    begin(&mut ws, TURNS, 20.0, 0.8);
    ws.ok();
    accepted(&ws);
    let own = hit(&ws);
    assert!(own.flies.is_some() && own.shields.ids().count() == 1);
    assert!(own.thrown.unwrap().piece.unwrap().of.is_none());
    assert!(ws.run("ana_shaft_bearing"));
    click_seat(&mut ws, 0.5 * THICK);
    number(&mut ws, "f_ana_bearing_stiffness", 1e5);
    ws.ok();
    accepted(&ws);
    let v = computed(&mut ws);

    let left = v.left.unwrap();
    let area = WHEEL[1].powi(2) - WHEEL[0].powi(2);
    let mass = 0.5 * PI * area * THICK * STEEL;
    // The middle of half a ring of such radii.
    let arm = 4.0 / (3.0 * PI) * (WHEEL[1].powi(3) - WHEEL[0].powi(3)) / area;
    // It breaks along the elements, 3 mm in size.
    assert!((left.mass / mass - 1.0).abs() < 0.06, "{left:?} for {mass}");
    assert!((left.offset / arm - 1.0).abs() < 0.06, "{left:?} for {arm}");
    let speed = TURNS * PI / 30.0;
    let pull = left.mass * left.offset * 1e-3 * speed * speed;
    assert!((left.force() / pull - 1.0).abs() < 1e-9);

    let shield = v.shield.unwrap();
    let verdict = shield.verdict();
    assert!(verdict <= ShieldVerdict::Bulged, "{verdict:?}");
    assert!(shield.hole().is_none() && shield.each[0].passed == 0.0);
    let brought = 0.5 * left.mass * (speed * left.offset * 1e-3).powi(2);
    assert!(shield.taken() < 2.0 * brought, "{} J", shield.taken());

    assert_eq!(v.bearings.len(), 1);
    let push = v.bearings[0].force / pull;
    // Twice from the balance that is gone (2.00 in the first 0.62 ms); the sides
    // of the crack may still brush each other when the piece strikes.
    assert!(push > 1.9 && push < 3.0, "{push} times m r w²");

    // Results say it, and an Unbalance Response study can take what is left.
    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Containment.1");
    assert_eq!(ws.list_rows("f_ana_shields").len(), 1);
    assert_eq!(ws.list_rows("f_ana_pushed_bearings").len(), 1);
    ws.cancel();
    assert!(begin_study(&mut ws, "ana_case_unbalance"));
    choose(&mut ws, "f_ana_feed_left", "Containment.1");
    ws.cancel();
}

#[test]
fn a_fast_half_goes_through_the_ring() {
    let mut ws = wheel_in_ring(false);
    begin(&mut ws, 300_000.0, 5.0, 0.06);
    ws.ok();
    accepted(&ws);
    let shield = computed(&mut ws).shield.unwrap();
    assert!(shield.verdict() >= ShieldVerdict::Torn, "{shield:?}");
    assert!(shield.taken() > 0.0 && shield.strain() > 0.0);
    let hole = shield.hole().expect("an opening");
    assert!(hole.area > 0.0 && hole.width > 0.0, "{hole:?}");
}

/// The peg by its faces: it breaks where it stands on the wheel.
#[test]
fn a_piece_is_said_by_its_faces() {
    let mut ws = wheel_in_ring(true);
    begin(&mut ws, 3000.0, 10.0, 0.002);
    let dialog = ws.dialog().unwrap();
    let row = dialog.iter().find(|f| f.key == "f_ana_piece").unwrap();
    let FieldValue::Choice { options, .. } = row.value else {
        panic!("{:?}", row.value)
    };
    let faces = FieldValue::Choice {
        options,
        selected: 2,
    };
    ws.set_field("f_ana_piece", faces);
    // Without its faces nothing is said.
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_piece_faces"));
    for (at, normal) in [
        (DVec3::new(14.0, 0.0, 8.0), DVec3::X),
        (DVec3::new(10.0, 0.0, 8.0), -DVec3::X),
        (DVec3::new(12.0, 3.0, 8.0), DVec3::Y),
        (DVec3::new(12.0, -3.0, 8.0), -DVec3::Y),
        (DVec3::new(12.0, 0.0, 12.0), DVec3::Z),
    ] {
        click_at(&mut ws, at, normal);
    }
    ws.ok();
    accepted(&ws);
    let Piece { at, toward, of } = hit(&ws).thrown.unwrap().piece.unwrap();
    assert!((at[2] - THICK).abs() < 1e-9 && of.is_some(), "{at:?}");
    assert!((DVec3::from_array(toward) - DVec3::Z).length() < 1e-9);
    let v = computed(&mut ws);
    let (left, mass) = (v.left.unwrap(), 4.0 * 6.0 * 8.0 * STEEL);
    assert!((left.mass / mass - 1.0).abs() < 0.15, "{left:?} for {mass}");
    assert!((left.offset - 12.0).abs() < 0.5, "{left:?}");
    // It did not get to the ring in that time.
    assert!(v.shield.is_none() && v.bearings.is_empty());
}

/// Whether it holds cannot be told of a wall that never breaks.
#[test]
fn a_wall_that_never_breaks_is_refused() {
    let mut ws = wheel_in_ring(false);
    begin(&mut ws, 10_000.0, 0.0, 0.1);
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_piece_no_break"));
}
