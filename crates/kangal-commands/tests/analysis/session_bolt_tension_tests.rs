// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bolted joint under tension (docs/design/analysis-bodies.md): what the
//! bolts and the faces between the flanges carry agrees with statics.

use crate::analysis::{Behaviour, Connection, Demand, JointValue, Motion, MotionValues, Solution};
use crate::analysis_state::{structure_warnings, Warning};
use crate::bolted_joint::{bolted_analysis, click_at, hold_and_load};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;
use glam::DVec3;

const TENSION: f64 = 10_000.0;

/// Opens the first connection that `is` the one meant, as from the tree.
pub(super) fn edit(ws: &mut Workspace, is: impl Fn(&Connection) -> bool) {
    let a = ws.cx.doc.analysis().unwrap();
    let found = a.connections.iter().find(|c| is(c)).expect("it is there");
    let item = crate::analysis::item(found.id);
    ws.click_empty();
    ws.click(item, false);
    assert!(ws.run("ana_edit"));
}

/// Tightens all four bolts.
fn tighten(ws: &mut Workspace) {
    edit(ws, |c| c.bolt.is_some());
    ws.set_field("f_ana_preload", FieldValue::Number(TENSION));
    ws.set_field("f_ana_alike", FieldValue::Bool(true));
    ws.ok();
    accepted(ws);
}

/// What the joints of the first study carry: the bolts, and the others.
fn carried(ws: &Workspace) -> (Vec<JointValue>, Vec<JointValue>) {
    let a = ws.cx.doc.analysis().unwrap();
    let joints = &a.studies[0].solution.as_ref().unwrap().joints;
    joints.iter().cloned().partition(|j| j.tension.is_some())
}

fn close_to_tension(bolts: &[JointValue]) {
    assert_eq!(bolts.len(), 4);
    // 1000 N, 31 mm above the joint, turn the upper flange over: two bolts
    // 70 mm from the others take at most 31 000 / 70 / 2 = 221 N each.
    for b in bolts {
        let t = b.tension.unwrap();
        assert!((t - TENSION).abs() < 221.0, "{t}");
    }
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn flanges_that_only_touch_press_on_each_other_as_the_bolts_pull() {
    let mut ws = bolted_analysis();
    // Contact is solved in many steps; the balance does not need more.
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(15.0));
    ws.ok();
    accepted(&ws);
    hold_and_load(&mut ws);
    tighten(&mut ws);
    let between = |c: &Connection| c.name.contains("Lower") && c.name.contains("Upper");
    edit(&mut ws, between);
    let touching = FieldValue::Choice {
        options: Behaviour::KEYS,
        selected: 2,
    };
    ws.set_field("f_ana_behaviour", touching);
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let flanges = a.connections.iter().find(|c| between(c)).unwrap();
    assert_eq!(flanges.behaviour, Behaviour::Touching);
    let id = flanges.id;
    solve(&mut ws);
    let (bolts, faces) = carried(&ws);
    close_to_tension(&bolts);
    let pressed = faces.iter().find(|j| j.connection == id).unwrap();
    // Nothing else acts along the bolts, and faces that touch carry nothing
    // along themselves: the bolts take the 1000 N across.
    let pulled: f64 = bolts.iter().map(|b| b.force[2]).sum();
    let balance = pressed.force[2] + pulled;
    assert!(pressed.force[2].abs() > 3.9 * TENSION);
    assert!(balance.abs() < 1e-3 * pulled.abs(), "{balance} N along");
    assert!(pressed.force[0].abs() < 1.0, "{} N", pressed.force[0]);
    let across: f64 = bolts.iter().map(|b| b.force[0]).sum();
    assert!((across.abs() - 1000.0).abs() < 1.0, "{across} N across");

    // Faces that can part stay together in a vibration, and it is said.
    let solution = frequency_case(&mut ws);
    let tones = solution.as_frequency().unwrap();
    assert!(tones.modes[0].frequency > 1.0, "held: no rigid motion");
    let notes = &solution.notes;
    assert!(
        notes.iter().any(|n| n.contains("stay together")),
        "{notes:?}"
    );
    // As it was said before computing.
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let name = a.connection(id).unwrap().name.clone();
    let told = structure_warnings(a, &a.studies[1], source);
    assert_eq!(told, [Warning::StaysTogether(name, true)]);
    assert!(structure_warnings(a, &a.studies[0], source).is_empty());
}

/// Computes a frequency case of the joint clamped as before.
fn frequency_case(ws: &mut Workspace) -> Solution {
    assert!(begin_study(ws, "ana_case_frequency"));
    ws.ok();
    accepted(ws);
    assert!(ws.run("ana_clamp"));
    click_at(ws, DVec3::new(0.0, 0.0, 0.0), -DVec3::Z);
    ws.ok();
    accepted(ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    ws.cancel();
    let a = ws.cx.doc.analysis().unwrap();
    a.studies[1].solution.clone().expect("computed")
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn tightened_bolts_carry_their_tension_and_the_joint_vibrates() {
    let mut ws = bolted_analysis();
    hold_and_load(&mut ws);
    tighten(&mut ws);
    solve(&mut ws);
    close_to_tension(&carried(&ws).0);

    let solution = frequency_case(&mut ws);
    let tones = solution.as_frequency().unwrap();
    assert!(tones.modes[0].frequency > 1.0, "held: no rigid motion");
    // Two flanges with their holes and the bracket, without the bolts, kg.
    let holes = |d: f64| std::f64::consts::PI * d * d;
    let flanges = 12.0 * (20_000.0 - holes(9.0) - holes(8.0));
    let bracket = 60.0 * 40.0 * 8.0 + 8.0 * 40.0 * 30.0;
    let mass = (flanges + bracket) * 7850.0e-9;
    assert!((tones.mass / mass - 1.0).abs() < 0.002, "{}", tones.mass);
}

fn demand<'a>(of: &'a JointValue, what: &str) -> &'a Demand {
    let found = of.demands.iter().find(|d| d.what == what);
    found.unwrap_or_else(|| panic!("no {what}: {of:?}"))
}

/// The connections between the faces of the two flanges.
fn between_flanges(ws: &mut Workspace) -> impl Iterator<Item = &mut Connection> {
    let a = ws.cx.doc.analysis_mut().unwrap();
    let faces = a.connections.iter_mut().filter(|c| c.bolt.is_none());
    faces.filter(|c| c.name.contains("Lower") && c.name.contains("Upper"))
}

/// Four bolts that pull two flanges to each other with nothing between them have
/// no tension: it is refused, and said why.
#[test]
fn bolts_with_nothing_to_press_on_are_refused() {
    let mut ws = bolted_analysis();
    hold_and_load(&mut ws);
    tighten(&mut ws);
    between_flanges(&mut ws).for_each(|c| c.on = false);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_failed"));
    let why: Vec<&String> = ws.cx.analysis.failed.values().map(|f| &f.1).collect();
    assert!(
        why.iter()
            .any(|w| w.contains("nothing holds against its preload")),
        "{why:?}"
    );
}

/// Flanges that are kept apart but free to slide, with no faces that press on
/// each other: the shanks carry the force across, and that is in what they use.
#[test]
fn bolts_alone_are_judged_for_the_force_across_them() {
    let mut ws = bolted_analysis();
    hold_and_load(&mut ws);
    tighten(&mut ws);
    // Something has to hold against the preload: a guide along the bolts, which
    // leaves the flanges free to slide and to turn on each other.
    let (held, free) = (Motion::Held, Motion::Free);
    let guide = MotionValues {
        motions: [held, free, free, free, held, held],
        axis: Some([0.0, 0.0, 1.0]),
    };
    let mut guided = 0;
    for c in between_flanges(&mut ws) {
        c.behaviour = Behaviour::Joint(guide);
        guided += 1;
    }
    assert_eq!(guided, 1);
    solve(&mut ws);
    let bolts = carried(&ws).0;
    assert_eq!(bolts.len(), 4);
    let tensile = crate::material::builtin("Steel").unwrap();
    let tensile = tensile.tensile_strength().unwrap();
    for b in &bolts {
        let shear = b.force[0].hypot(b.force[1]);
        assert!(shear > 1.0, "{shear}");
        let hole = demand(b, "The shank against its hole");
        assert!((hole.acting / shear - 1.0).abs() < 1e-6, "{hole:?}");
        // The lower flange: 12 mm thick, holes of 9 for 8, 15 mm from the edge.
        let holds = 2.5 * 15.0 / 27.0 * tensile * 8.0 * 12.0 / 1.25;
        assert!((hole.allowed / holds - 1.0).abs() < 1e-3, "{hole:?}");
        assert!(demand(b, "Shear and pull of the shank").acting > 0.0);
        assert!(!b.demands.iter().any(|d| d.what == "The parts do not slip"));
        let said = |word: &str| b.remarks.iter().any(|r| r.contains(word));
        assert!(said("the shank carries the shear"), "{:?}", b.remarks);
        assert!(!said("at this joint"), "{:?}", b.remarks);
    }
    // Warm, with strengths that are known only cold: it is said.
    ws.cx.doc.analysis_mut().unwrap().temperature = Some(200.0);
    solve(&mut ws);
    for b in &carried(&ws).0 {
        let warm = |r: &&String| r.contains("is at 200 \u{b0}C");
        let said: Vec<&String> = b.remarks.iter().filter(warm).collect();
        // Both flanges and the bolt.
        assert_eq!(said.len(), 3, "{:?}", b.remarks);
        assert!(said.iter().all(|r| r.contains("room")), "{said:?}");
    }
}
