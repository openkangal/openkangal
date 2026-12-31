// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fast Warmth and Fast Field (docs/design/fast-models.md) in the window: a
//! steel bar of 120 by 20 by 10, heated at one end and cooled at the other, or
//! held at one end and pulled at the other.

use super::heat_tests::{compute as compute_heat, material, put, SECTION};
use super::load_scatter_tests::{compute, take, values};
use crate::analysis::Weight;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bars::{analysis_of, clamp, press, Made, LENGTH};
use crate::command::{FieldValue, FileRequest};
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve};
use crate::studies_tests::choose;
use crate::workspace::Workspace;

const FILM: f64 = 500.0;
const AROUND: f64 = 20.0;
/// s; long enough to settle.
const LONG: f64 = 9000.0;

fn heated(ws: &mut Workspace, watts: f64, film: f64) {
    assert!(begin_study(ws, "ana_case_heat_time"));
    ws.set_field("f_ana_time_end", FieldValue::Number(LONG));
    ws.set_field("f_ana_time_accuracy", FieldValue::Number(0.005));
    let (value, min, max) = (60, 2, 200);
    ws.set_field("f_ana_time_kept", FieldValue::Integer { value, min, max });
    ws.ok();
    accepted(ws);
    put(ws, "ana_heat_flow", 0, &[("f_ana_heat_flow", watts)]);
    let air = [
        ("f_ana_film", film),
        ("f_ana_around", AROUND + ZERO_CELSIUS),
    ];
    put(ws, "ana_convection", 1, &air);
    compute_heat(ws);
}

fn name_now(ws: &Workspace) -> String {
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    a.study(id).unwrap().name.clone()
}

/// Through the bar and off its end: `L / (k A) + 1 / (h A)`, m, W, K.
fn resistance(ws: &Workspace) -> f64 {
    let data = material(ws).full_data();
    let k = data.conductivity_at(ZERO_CELSIUS + 25.0).unwrap()[0];
    LENGTH / 1000.0 / (k * SECTION) + 1.0 / (FILM * SECTION)
}

#[test]
fn a_bar_warms_as_its_network_says_at_twice_the_power() {
    let mut ws = analysis_of(Made::OneBody);
    heated(&mut ws, 0.4, FILM);
    let taught = name_now(&ws);
    heated(&mut ws, 0.2, FILM);
    let half = name_now(&ws);
    assert!(begin_study(&mut ws, "ana_case_fast_warmth"));
    take(&mut ws, "f_ana_feed_taught_warmth", &taught);
    take(&mut ws, "f_ana_feed_tested_warmth", &half);
    ws.set_field("f_ana_fast_times", FieldValue::Number(2.0));
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let v = values(&ws);
    assert!(v.numbers["error"][0] < 2.0, "{:?}", v.said);
    assert_eq!(v.said[0].weight, Weight::Good);
    let known = resistance(&ws);
    let found = v.numbers["resistance"][0];
    assert!((found / known - 1.0).abs() < 0.03, "{found} for {known}");
    let highest = v.numbers["highest"][0] - ZERO_CELSIUS - AROUND;
    assert!((highest / (0.8 * known) - 1.0).abs() < 0.04, "{highest}");
    // The resistances of both forms are the whole.
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(id).unwrap();
    let fields = crate::analysis_state::current_fields(a, study, &ws.cx.analysis).unwrap();
    assert_eq!(fields.steps.len(), 40);
    assert_eq!(v.charts["taught"].len(), 4);
    assert!((v.numbers["power"][0] / 0.4 - 1.0).abs() < 1e-3);
    give_out(&mut ws);
}

/// The same study as a file for other programs. What is in it and that it
/// runs is tested in `kangal-packed`; its library is built with this test.
fn give_out(ws: &mut Workspace) {
    assert!(ws.run("ana_give_out"));
    let has = |ws: &Workspace, key: &str, part: &str| {
        let text = ws.field_text(key);
        assert!(text.contains(part), "{key}: {text}");
    };
    has(ws, "f_ana_give_said", "Told error");
    has(ws, "f_ana_give_said", "It holds for the cooling");
    // 2.0 has a name only for the older processors.
    let three = FieldValue::Choice {
        options: &[],
        selected: 1,
    };
    ws.set_field("f_ana_give_form", three);
    has(ws, "f_ana_give_systems", std::env::consts::ARCH);
    ws.set_field("f_ana_give_most", FieldValue::Number(1.0));
    has(ws, "f_ana_give_said", "up to 1.0000 W");
    ws.set_field_text("f_ana_give_name", "Warm bar 1");
    ws.ok();
    accepted(ws);
    let Some(FileRequest::Export {
        name,
        extension,
        bytes,
    }) = ws.take_file_request()
    else {
        panic!("no file")
    };
    assert_eq!((name.as_str(), extension), ("Warm_bar_1", "fmu"));
    assert!(bytes.starts_with(b"PK"));
}

/// A run with another flow cannot test it: that it is wrong there is said and
/// not computed.
#[test]
fn another_film_than_taught_is_refused() {
    let mut ws = analysis_of(Made::OneBody);
    heated(&mut ws, 0.4, FILM);
    let taught = name_now(&ws);
    heated(&mut ws, 0.4, 2.0 * FILM);
    let other = name_now(&ws);
    assert!(begin_study(&mut ws, "ana_case_fast_warmth"));
    take(&mut ws, "f_ana_feed_taught_warmth", &taught);
    take(&mut ws, "f_ana_feed_tested_warmth", &other);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    assert!(a.study(id).unwrap().solution.is_none());
}

/// Stresses go evenly with the load: three runs foretell a fourth load, also
/// outside of them when that is allowed.
#[test]
fn the_stress_of_a_new_load_is_foretold() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, -1000.0);
    solve(&mut ws);
    // The copy brings the 1000 N along: with them 2000 and 4000 N pull.
    for (n, load) in [-1000.0, -3000.0].into_iter().enumerate() {
        assert!(begin_study(&mut ws, "ana_case_static"));
        choose(&mut ws, "f_ana_copy", "Static.1");
        ws.ok();
        accepted(&ws);
        press(&mut ws, load);
        solve(&mut ws);
        assert_eq!(name_now(&ws), format!("Static.{}", n + 2));
    }
    assert!(begin_study(&mut ws, "ana_case_fast_field"));
    let rows = [
        ("f_ana_feed_fast_run_1", "f_ana_fast_first_1", 1000.0),
        ("f_ana_feed_fast_run_2", "f_ana_fast_first_2", 2000.0),
        ("f_ana_feed_fast_run_3", "f_ana_fast_first_3", 4000.0),
    ];
    for (n, (run, input, load)) in rows.into_iter().enumerate() {
        take(&mut ws, run, &format!("Static.{}", n + 1));
        ws.set_field(input, FieldValue::Number(load));
    }
    ws.set_field("f_ana_fast_first", FieldValue::Number(8000.0));
    ws.set_field("f_ana_fast_outside", FieldValue::Bool(true));
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let v = values(&ws);
    assert!(v.numbers["error"][0] < 1e-3, "{:?}", v.numbers);
    assert!(v.said.iter().any(|s| s.weight == Weight::Critical));
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(id).unwrap();
    let fields = crate::analysis_state::current_fields(a, study, &ws.cx.analysis).unwrap();
    let step = &fields.steps[0];
    let mut looked = 0;
    for (n, p) in fields.skin.nodes.iter().enumerate() {
        // 8000 N on 200 mm² are 40 MPa.
        if (50.0..=70.0).contains(&p.x) {
            assert!((step.von_mises[n] / 40.0 - 1.0).abs() < 0.03);
            looked += 1;
        }
    }
    assert!(looked > 0);
}
