// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rotor Dynamics study in the window against a rigid shaft on two springs
//! (docs/design/study-kinds.md, "Rotors").

use crate::analysis::{CriticalValue, Judged, Restraint, RotorValues, Solution, StudyKind};
use crate::analysis_state::Status;
use crate::analysis_symbols::axis_of;
use crate::bars::analyse;
use crate::bolted_joint::steel;
use crate::command::FieldValue;
use crate::common::products::{circle, pad};
use crate::common::studies::begin_study;
use crate::naming::SubRef;
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::DVec2;
use std::f64::consts::PI;

/// N/mm of each bearing: soft against the short shaft.
pub(super) const STIFFNESS: f64 = 500.0;
/// Radius and length of the seats and of the thick middle.
pub(super) const SEAT: [f64; 2] = [6.0, 20.0];
pub(super) const MIDDLE: [f64; 2] = [15.0, 100.0];

/// A thick shaft along Z with a thinner seat at each end.
pub(super) fn shaft() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    shaft_of_steel(&mut ws);
    analyse(&mut ws);
    ws
}

/// The shaft as the active part.
pub(super) fn shaft_of_steel(s: &mut Session) {
    for (i, [r, length]) in [SEAT, MIDDLE, SEAT].into_iter().enumerate() {
        pad(s, i > 0, circle(DVec2::ZERO, r), length);
    }
    steel(s);
}

/// Mass (t), and the moments of inertia about the axis and across it
/// (t mm²) of the whole shaft.
pub(super) fn inertia(density: f64) -> [f64; 3] {
    let mut out = [0.0; 3];
    let off = 0.5 * (MIDDLE[1] + SEAT[1]);
    for ([r, length], away) in [(MIDDLE, 0.0), (SEAT, off), (SEAT, off)] {
        let m = density * PI * r * r * length;
        out[0] += m;
        out[1] += 0.5 * m * r * r;
        out[2] += m * ((3.0 * r * r + length * length) / 12.0 + away * away);
    }
    out
}

/// Clicks the round faces of the shaft that have their middle at `z`.
pub(super) fn click_seat(ws: &mut Workspace, z: f64) {
    let shape = &ws.cx.build.shapes[0];
    let (mut found, feature) = (Vec::new(), shape.feature);
    for face in 0..shape.solid.faces.len() {
        let own = shape.mesh.tris.iter().filter(|t| t.face as usize == face);
        let heights: Vec<f64> = own.flat_map(|t| t.p).map(|p| p.z).collect();
        let low = heights.iter().copied().fold(f64::MAX, f64::min);
        let high = heights.iter().copied().fold(f64::MIN, f64::max);
        if axis_of(shape, face).is_some() && (0.5 * (low + high) - z).abs() < 1e-6 {
            found.push(face);
        }
    }
    assert!(!found.is_empty(), "no seat at {z}");
    for face in found {
        ws.click_sub(feature, SubRef::Face(face), false);
    }
}

pub(super) fn bearing(ws: &mut Workspace, z: f64) {
    bearing_with(ws, z, &[]);
}

fn bearing_with(ws: &mut Workspace, z: f64, more: &[(&'static str, f64)]) {
    assert!(ws.run("ana_shaft_bearing"));
    click_seat(ws, z);
    ws.set_field("f_ana_bearing_stiffness", FieldValue::Number(STIFFNESS));
    ws.set_field("f_ana_bearing_changes", FieldValue::Bool(!more.is_empty()));
    for (key, value) in more {
        ws.set_field(key, FieldValue::Number(*value));
    }
    ws.ok();
    accepted(ws);
}

/// Computes the current study.
pub(super) fn solution_of(ws: &mut Workspace) -> Solution {
    assert!(ws.run("ana_compute"));
    ws.ok();
    let why: Vec<&String> = ws.cx.analysis.failed.values().map(|f| &f.1).collect();
    assert_eq!(ws.error, None, "{why:?}");
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    a.study(id).unwrap().solution.clone().unwrap()
}

fn solved(ws: &mut Workspace) -> RotorValues {
    solution_of(ws).as_rotor().unwrap().clone()
}

/// It bounces at `sqrt(2 k / m)`, whatever it turns; it tilts at
/// `sqrt(2 k a² / (I - J))` with the turning and `sqrt(2 k a² / (I + J))`
/// against it.
#[test]
fn a_stiff_shaft_on_soft_bearings() {
    let mut ws = shaft();
    assert!(ws.disabled_reason("ana_shaft_bearing").is_some());
    assert!(begin_study(&mut ws, "ana_case_rotor"));
    ws.ok();
    accepted(&ws);
    // A restraint of the static case does not stand in it.
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert!(!study.takes_restraint(&Restraint::Clamp));
    let whole = MIDDLE[1] + 2.0 * SEAT[1];
    bearing(&mut ws, 0.5 * SEAT[1]);
    bearing(&mut ws, whole - 0.5 * SEAT[1]);
    let v = solved(&mut ws);
    let [mass, polar, across] = inertia(7.85e-9);
    let arm = 0.5 * (MIDDLE[1] + SEAT[1]);
    let per_minute = |square: f64| square.sqrt() * 30.0 / PI;
    let tilting = 2.0 * STIFFNESS * arm * arm;
    let near = |got: f64, square: f64| {
        let want = per_minute(square);
        assert!((got / want - 1.0).abs() < 0.01, "{got} for {want}");
    };
    near(v.first().unwrap(), 2.0 * STIFFNESS / mass);
    let with: Vec<f64> = (v.criticals.iter())
        .filter(|c| c.sense > 0.9)
        .map(|c| c.speed)
        .collect();
    let against: Vec<f64> = (v.criticals.iter())
        .filter(|c| c.sense < -0.9)
        .map(|c| c.speed)
        .collect();
    near(with[1], tilting / (across - polar));
    near(against[1], tilting / (across + polar));
    assert_eq!(v.stable_up_to, None);
    // Results lists them and draws the motions over the speed.
    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Rotor Dynamics.1");
    }
    assert_eq!(ws.list_rows("f_ana_criticals").len(), v.criticals.len());
    assert!(!ws.field_text("f_ana_first_critical").is_empty());
    assert!(ws.preview.is_some());
    ws.cancel();
}

/// Bearings that are four times as stiff from a low speed on: the shaft
/// bounces at twice the speed, or at that over two when it is driven twice a
/// turn.
#[test]
fn bearings_that_stiffen_and_a_second_order() {
    let mut ws = shaft();
    assert!(begin_study(&mut ws, "ana_case_rotor"));
    let [mass, _, _] = inertia(7.85e-9);
    let bounce = (2.0 * 4.0 * STIFFNESS / mass).sqrt() * 30.0 / PI;
    for (key, value) in [
        ("f_ana_most_speed", 10.0 * bounce),
        ("f_ana_running_speed", 10.0 * bounce),
        ("f_ana_also_driven", 2.0),
    ] {
        ws.set_field(key, FieldValue::Number(value));
    }
    ws.ok();
    accepted(&ws);
    // A twentieth of the critical damping.
    let damping = 0.05 * (4.0 * STIFFNESS * mass / 2.0).sqrt() * 2.0;
    let then = [
        ("f_ana_bearing_damping", damping),
        ("f_ana_bearing_speed", 0.1 * bounce),
        ("f_ana_bearing_fast_stiffness", 4.0 * STIFFNESS),
        ("f_ana_bearing_fast_damping", damping),
    ];
    let whole = MIDDLE[1] + 2.0 * SEAT[1];
    bearing_with(&mut ws, 0.5 * SEAT[1], &then);
    bearing_with(&mut ws, whole - 0.5 * SEAT[1], &then);
    let v = solved(&mut ws);
    let near = |what: &str, got: f64, want: f64, off: f64| {
        assert!((got / want - 1.0).abs() < off, "{what}: {got} for {want}");
    };
    near("bounces", v.first().unwrap(), bounce, 0.02);
    let twice = v.criticals.iter().find(|c| c.order == 2.0).unwrap();
    near("driven twice", twice.speed, 0.5 * bounce, 0.02);
    assert!(!twice.is_driven());
}

/// Nothing critical was found: that is said, and no picture is missed, for there is
/// none to draw. The card of the study says it as well.
#[test]
fn a_rotor_without_a_critical_speed_misses_no_picture() {
    let mut ws = shaft();
    assert!(begin_study(&mut ws, "ana_case_rotor"));
    ws.set_field("f_ana_most_speed", FieldValue::Number(500.0));
    ws.ok();
    accepted(&ws);
    bearing(&mut ws, 0.5 * SEAT[1]);
    bearing(&mut ws, MIDDLE[1] + 1.5 * SEAT[1]);
    assert_eq!(solved(&mut ws).first(), None);
    let id = ws.current_study().unwrap();
    let cards = ws.study_map().cards;
    let own = cards.iter().find(|c| c.id == id).unwrap();
    let said = &own.figures[0];
    assert!(said.starts_with("No critical speed up to 500"), "{said}");
    assert_eq!(notes_of_results(&mut ws), ["ana_note_no_critical"]);
}

/// Driven twice a turn it is critical at half the speed it bounces at; unbalance
/// drives nothing there. The card does not say that nothing is critical.
#[test]
fn a_critical_speed_that_unbalance_does_not_drive_is_not_denied() {
    let mut ws = shaft();
    let [mass, _, _] = inertia(7.85e-9);
    let bounce = (2.0 * STIFFNESS / mass).sqrt() * 30.0 / PI;
    assert!(begin_study(&mut ws, "ana_case_rotor"));
    ws.set_field("f_ana_most_speed", FieldValue::Number(0.75 * bounce));
    ws.set_field("f_ana_also_driven", FieldValue::Number(2.0));
    ws.ok();
    accepted(&ws);
    bearing(&mut ws, 0.5 * SEAT[1]);
    bearing(&mut ws, MIDDLE[1] + 1.5 * SEAT[1]);
    let v = solved(&mut ws);
    assert!(!v.criticals.is_empty());
    assert_eq!(v.first(), None);
    let id = ws.current_study().unwrap();
    let cards = ws.study_map().cards;
    let said = &cards.iter().find(|c| c.id == id).unwrap().figures[0];
    assert!(
        said.starts_with("No critical speed driven by unbalance up to "),
        "{said}"
    );
}

/// The remarks Results opens with on the current study.
pub(super) fn notes_of_results(ws: &mut Workspace) -> Vec<String> {
    assert!(ws.run("ana_results"));
    let rows = ws.dialog().unwrap();
    let notes = rows.iter().filter_map(|f| match &f.value {
        FieldValue::Info(key) if f.key == "f_ana_note" => Some((*key).to_owned()),
        _ => None,
    });
    let notes = notes.collect();
    ws.cancel();
    notes
}

/// The study on two bearings of `STIFFNESS`, set by `settings`, with `more`
/// rows in each bearing.
fn on_two_bearings(
    settings: &[(&'static str, FieldValue)],
    more: &[(&'static str, FieldValue)],
) -> Workspace {
    let mut ws = shaft();
    assert!(begin_study(&mut ws, "ana_case_rotor"));
    for (key, value) in settings {
        ws.set_field(key, *value);
    }
    ws.ok();
    accepted(&ws);
    let whole = MIDDLE[1] + 2.0 * SEAT[1];
    for z in [0.5 * SEAT[1], whole - 0.5 * SEAT[1]] {
        assert!(ws.run("ana_shaft_bearing"));
        click_seat(&mut ws, z);
        ws.set_field("f_ana_bearing_stiffness", FieldValue::Number(STIFFNESS));
        for (key, value) in more {
            ws.set_field(key, *value);
        }
        ws.ok();
        accepted(&ws);
    }
    ws
}

/// The speed at which it bounces on two bearings of `k`, 1/min.
fn bounces(k: f64) -> f64 {
    (2.0 * k / inertia(7.85e-9)[0]).sqrt() * 30.0 / PI
}

/// The bounce goes with the root of the stiffness, so the bearings that keep
/// it 20 % off the running speed are known.
#[test]
fn a_map_names_the_bearings_that_keep_clear() {
    let number = FieldValue::Number;
    let runs = bounces(STIFFNESS);
    let settings = [
        ("f_ana_running_speed", number(runs)),
        ("f_ana_critical_apart", number(20.0)),
        ("f_ana_bearing_map", FieldValue::Bool(true)),
        ("f_ana_bearing_map_least", number(0.1 * STIFFNESS)),
        ("f_ana_bearing_map_most", number(3.0 * STIFFNESS)),
    ];
    let mut ws = on_two_bearings(&settings, &[]);
    let v = solved(&mut ws);
    let a = ws.cx.doc.analysis().unwrap();
    let StudyKind::Rotor(own) = a.study(ws.current_study().unwrap()).unwrap().kind else {
        panic!("no rotor");
    };
    // It stands on the running speed.
    let judged: Vec<_> = v.criticals.iter().map(|c| v.judged(c, &own)).collect();
    assert!(judged.contains(&Some(Judged::Near)), "{judged:?}");
    for [k, speed] in &v.map[0] {
        let want = bounces(*k);
        assert!((speed / want - 1.0).abs() < 0.015, "{speed} for {want}");
    }
    let clear = v.clear(&own).unwrap();
    let near = |got: f64, want: f64| assert!((got / want - 1.0).abs() < 0.04, "{got} {want}");
    // Below them the tilting shuts a piece too.
    near(clear[clear.len() - 2][1], 0.64 * STIFFNESS);
    near(clear[clear.len() - 1][0], 1.44 * STIFFNESS);
    assert!(ws.run("ana_results"));
    let keys: Vec<_> = ws.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(keys.contains(&"f_ana_map_chart") && keys.contains(&"f_ana_map_clear"));
    assert_eq!(ws.list_columns("f_ana_criticals").len(), 7);
}

/// Four times as stiff down as across: it bounces at two speeds, one twice
/// the other.
#[test]
fn an_uneven_bearing_bounces_twice() {
    let options = &["ana_down_x", "ana_down_y", "ana_down_z"];
    let down = |selected| {
        [
            ("f_ana_bearing_uneven", FieldValue::Bool(true)),
            (
                "f_ana_bearing_down",
                FieldValue::Choice { options, selected },
            ),
            (
                "f_ana_bearing_down_stiffness",
                FieldValue::Number(4.0 * STIFFNESS),
            ),
        ]
    };
    let mut ws = on_two_bearings(&[], &down(0));
    let v = solved(&mut ws);
    for want in [bounces(STIFFNESS), bounces(4.0 * STIFFNESS)] {
        let near = |c: &CriticalValue| (c.speed / want - 1.0).abs() < 0.015;
        assert!(
            v.criticals.iter().any(near),
            "none at {want}: {:?}",
            v.criticals
        );
    }
    // The shaft stands along Z: that way nothing goes down.
    let mut ws = on_two_bearings(&[], &down(2));
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert!(matches!(ws.analysis_status(), Some(Status::Failed(_))));
}
