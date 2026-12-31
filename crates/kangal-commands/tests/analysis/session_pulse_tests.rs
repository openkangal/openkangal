// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pulse through a Wall and Cables in the window (docs/design/waves-over-time.md).

use crate::analysis::{FormValues, StudyForm, Values, CABLES, WAVE_PULSE};
use crate::bars::analyse;
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::material::{apply, builtin, Target};
use crate::rotor_tests::solution_of;
use crate::static_case_tests::accepted;
use crate::steps::choice;
use crate::workspace::Workspace;
use glam::DVec2;

fn solved(ws: &mut Workspace, form: &StudyForm) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => {
            assert!(v.fits(form));
            v
        }
        other => panic!("{other:?}"),
    }
}

/// A plate of PTFE, 10 mm: at half a wave in it all gets through, at a quarter most comes
/// back.
#[test]
fn a_plate_lets_half_a_wave_through() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::new(3.0, 3.0)),
        10.0,
    );
    let own = builtin("PTFE").unwrap();
    apply(&mut ws.cx.doc, &[Target::Part], Some(&own));
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_wave_pulse"));
    ws.set_field("f_ana_wave_pulse_along", choice(2));
    for (key, v) in [
        ("f_ana_wave_from", 5.0),
        ("f_ana_wave_to", 12.0),
        ("f_ana_wave_shown", 10.0),
    ] {
        ws.set_field(key, FieldValue::Number(v));
    }
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws, &WAVE_PULSE);
    let index = 2.05f64.sqrt();
    let half = 299.792_458 / (2.0 * 10.0 * index);
    assert!((v.numbers["through_at"][0] - half).abs() < 0.3, "{half}");
    assert!(v.numbers["through"][0].abs() < 0.05);
    let most = 20.0 * (1.05f64 / 3.05).log10();
    assert!((v.numbers["back"][0] - most).abs() < 0.1, "{most}");
    assert_eq!(v.tables["wave_pulse"].len(), 101);
    assert_eq!(v.charts.len(), 2);
}

#[test]
fn a_wire_is_heard_in_the_one_beside_it() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("new_analysis"));
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_cables"));
    let asks = |ws: &Workspace, key: &str| {
        let rows = ws.dialog().unwrap();
        rows.iter().any(|f| f.key == key)
    };
    assert!(asks(&ws, "f_ana_cables_apart") && !asks(&ws, "f_ana_cables_wall"));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws, &CABLES);
    // 1 V in 400 ns on 2 m, 10 mm apart.
    assert!((v.numbers["near"][0] / 7.34e-3 - 1.0).abs() < 0.01);
    assert!((v.numbers["far"][0] / 6.827e-3 - 1.0).abs() < 0.01);

    let id = ws.current_study().unwrap();
    assert!(ws.edit_study(id));
    ws.set_field("f_ana_cables_what", choice(1));
    assert!(!asks(&ws, "f_ana_cables_apart") && asks(&ws, "f_ana_cables_wall"));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws, &CABLES);
    assert!(!v.numbers.contains_key("near") && v.numbers["highest"][0] > 0.0);
}
