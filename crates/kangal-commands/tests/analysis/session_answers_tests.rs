// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies that answer each other (docs/design/study-loops.md): a piece of
//! copper that a current warms and whose resistance grows with that.

use crate::analysis::{BackWay, ItemId, Study, LOSSES, TEMPERATURE};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::Status;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::flow_tests::choose as choose_one;
use crate::heat_tests::compute;
use crate::magnetic_tests::{block, pick, HIGH, SIDE};
use crate::material::builtin;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::study_map::MapEdit;
use crate::workspace::Workspace;

/// A, effective.
const CURRENT: f64 = 3000.0;
/// W/(m² K), at one end.
const FILM: f64 = 100.0;
const AROUND: f64 = 20.0;

/// The field and the heat it makes, with nothing led back yet.
fn warmed() -> (Workspace, ItemId, ItemId) {
    let mut ws = block("Copper Cu-ETP");
    assert!(begin_study(&mut ws, "ana_case_alternating"));
    // So slow that the current is even.
    ws.set_field("f_ana_alternating_frequency", FieldValue::Number(0.1));
    choose_one(&mut ws, "f_ana_room_cut_z", 3);
    ws.ok();
    accepted(&ws);
    let field = ws.current_study().unwrap();
    assert!(ws.run("ana_alternating_in"));
    pick(&mut ws, false);
    ws.set_field("f_ana_current_effective", FieldValue::Number(CURRENT));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_alternating_out"));
    pick(&mut ws, true);
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_heat"));
    choose(&mut ws, "f_ana_feed_losses", "Alternating Field.1");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_convection"));
    pick(&mut ws, true);
    ws.set_field("f_ana_film", FieldValue::Number(FILM));
    let around = FieldValue::Number(AROUND + ZERO_CELSIUS);
    ws.set_field("f_ana_around", around);
    ws.ok();
    accepted(&ws);
    let heat = ws.current_study().unwrap();
    (ws, field, heat)
}

/// W at this temperature, °C.
fn made(celsius: f64) -> f64 {
    let copper = builtin("Copper Cu-ETP").unwrap().full_data();
    let resistivity = copper.resistivity_at(celsius + ZERO_CELSIUS).unwrap();
    CURRENT * CURRENT * resistivity * HIGH / (SIDE * SIDE)
}

/// °C of the piece, all of it alike, when so much heat leaves by the end.
fn warm_with(heat: f64) -> f64 {
    AROUND + heat / (FILM * SIDE * SIDE * 1e-6)
}

fn study(ws: &Workspace, id: ItemId) -> &Study {
    ws.cx.doc.analysis().unwrap().study(id).unwrap()
}

fn back(from: ItemId, to: ItemId) -> MapEdit {
    MapEdit::Join {
        from,
        to,
        what: TEMPERATURE,
    }
}

#[test]
fn a_warm_conductor_settles_at_its_own_resistance() {
    let (mut ws, field, heat) = warmed();
    let once = compute(&mut ws);
    let cold = warm_with(made(AROUND));
    assert!((once.highest - cold).abs() < 1.0, "{} C", once.highest);

    ws.map_edit(&back(heat, field)).unwrap();
    let map = ws.study_map();
    let led: Vec<_> = map.wires.iter().map(|w| (w.from, w.what, w.back)).collect();
    assert!(led.contains(&(field, LOSSES, false)) && led.contains(&(heat, TEMPERATURE, true)));
    // The static case that came with the analysis has no load and stays out.
    let own = |id: ItemId| map.cards.iter().find(|c| c.id == id).unwrap();
    assert!(own(field).computable && own(heat).computable);

    let both = compute(&mut ws);
    let mut wanted = AROUND;
    for _ in 0..200 {
        wanted = warm_with(made(wanted));
    }
    assert!(wanted > cold + 10.0, "the case shows something: {wanted}");
    let far = (both.highest - wanted).abs();
    assert!(
        far < 0.01 * (wanted - AROUND),
        "{} for {wanted}",
        both.highest
    );
    for id in [field, heat] {
        let own = study(&ws, id);
        let notes = &own.solution.as_ref().unwrap().notes;
        assert!(
            notes.iter().any(|n| n.contains("until they agreed")),
            "{notes:?}"
        );
    }
    // Both hold together, and a change of one asks for both again.
    let a = ws.cx.doc.analysis_mut().unwrap();
    a.study_mut(field).unwrap().back[0].limit = 0.01;
    let is_old = |ws: &Workspace, id| {
        let a = ws.cx.doc.analysis().unwrap();
        let own = a.study(id).unwrap();
        crate::analysis_state::status(a, own, &ws.cx.analysis) != Status::UpToDate
    };
    assert!(is_old(&ws, field) && is_old(&ws, heat));
}

#[test]
fn without_enough_rounds_none_has_a_result() {
    let (mut ws, field, heat) = warmed();
    ws.map_edit(&back(heat, field)).unwrap();
    let a = ws.cx.doc.analysis_mut().unwrap();
    let own = &mut a.study_mut(field).unwrap().back[0];
    (own.most, own.way, own.limit) = (2, BackWay::AsItIs, 1e-6);
    assert!(ws.run("ana_compute"));
    ws.ok();
    for id in [field, heat] {
        assert!(study(&ws, id).solution.is_none());
        assert!(ws.cx.analysis.failed[&id].1.contains("within 2 rounds"));
    }
}
