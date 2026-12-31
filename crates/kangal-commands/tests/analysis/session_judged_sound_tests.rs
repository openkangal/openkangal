// SPDX-License-Identifier: AGPL-3.0-or-later
//! Noise by estimate, sounds judged and written (docs/design/flow-noise.md,
//! docs/design/heard-sound.md).

use super::{a_bar, analysed, choice, solved};
use crate::analysis::Weight;
use crate::analysis_state::{Missing, Status};
use crate::command::{FieldValue, FileRequest};
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;

const TABLE: &str = "f_ana_judged_pressure";

/// A jet of 100 m/s, heard, and written as a file.
#[test]
fn a_jet_is_estimated_heard_and_written() {
    let mut ws = analysed(a_bar);
    assert!(begin_study(&mut ws, "ana_case_flow_noise"));
    ws.set_field("f_ana_flow_source", choice(1));
    ws.set_field("f_ana_flow_jet_velocity", FieldValue::Number(2e5));
    ws.ok();
    accepted(&ws);
    let jet = solved(&mut ws);
    // 1e-4 M⁵ of the power in a jet of 20 mm, in the octaves 84 % of it.
    let area = std::f64::consts::FRAC_PI_4 * 4e-4;
    let power = 1e-4 * (200.0f64 / 343.2).powi(5) * 0.5 * 1.204 * area * 200f64.powi(3);
    let known = 10.0 * (power / 1e-12).log10();
    let found = jet.numbers["power_level"][0];
    assert!((-1.0..0.0).contains(&(found - known)), "{found} {known}");
    assert!(ws.run("ana_results"));
    ws.cancel();

    ws.run("ana_sound_file");
    assert_eq!(ws.active_id(), None, "there is no sound to write yet");
    assert_eq!(ws.notice, Some("err_ana_no_judged_sound"));
    assert!(begin_study(&mut ws, "ana_case_judged_sound"));
    choose(&mut ws, "f_ana_feed_sounding", "Flow Noise.1");
    ws.set_field("f_ana_judged_length", FieldValue::Number(2.0));
    ws.ok();
    accepted(&ws);
    let own = solved(&mut ws);
    let (heard, told) = (own.numbers["level_a"][0], jet.numbers["level_a"][0]);
    assert!((heard - told).abs() < 1.0, "{heard} {told}");
    assert_eq!(own.numbers["prominent"], [0.0]);

    assert!(ws.run("ana_sound_file"));
    ws.ok();
    assert_eq!(ws.error, None);
    let Some(FileRequest::Export {
        name,
        extension,
        bytes,
    }) = ws.take_file_request()
    else {
        panic!("no file")
    };
    assert!(name.starts_with("Judged Sound.1, full ") && extension == "wav");
    assert_eq!(bytes.len(), 44 + 2 * 2 * 48_000);
}

fn with_table(ws: &mut Workspace) {
    assert!(begin_study(ws, "ana_case_judged_sound"));
    ws.set_field("f_ana_judged_source", choice(1));
    assert!(ws.dialog().unwrap().iter().any(|f| f.key == TABLE));
}

/// 94 dB at 1 kHz from a file of 16 000 values a second.
#[test]
fn a_table_from_a_file_is_judged() {
    let mut ws = analysed(a_bar);
    with_table(&mut ws);
    ws.ok();
    accepted(&ws);
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status())
    };
    assert_eq!(missing, [Missing::Shaking]);
    ws.click_empty();
    let id = ws.current_study().unwrap();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    ws.press("f_ana_table_file");
    let Some(FileRequest::Text { field, .. }) = ws.take_file_request() else {
        panic!("no file is asked for")
    };
    assert_eq!(field, TABLE);
    let line = |i: i32| {
        let t = f64::from(i) / 16_000.0;
        let p = std::f64::consts::SQRT_2 * (std::f64::consts::TAU * 1000.0 * t).sin();
        format!("{t},{p}\n")
    };
    let text: String = (0..16_000).map(line).collect();
    ws.text_file(field, "tone.csv", &format!("s,Pa\n{text}"));
    assert_eq!(ws.error, None);
    // It is too long to be typed.
    let shown = ws.dialog().unwrap();
    let row = shown.iter().find(|f| f.key == TABLE).unwrap();
    assert_eq!(row.value, FieldValue::Text);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let of = |id: &str| v.numbers[id][0];
    assert!((of("level") - 93.98).abs() < 0.05, "{}", of("level"));
    assert!((of("level_a") - of("level")).abs() < 0.05);
    // 5.4 times ten phon over 40.
    assert!((of("phon") - 94.0).abs() < 1.5, "{}", of("phon"));
    assert_eq!(of("prominent"), 1.0);
    // It cannot hold the highest bands.
    let warned = v.said.iter().filter(|s| s.weight == Weight::Warning);
    assert_eq!(warned.count(), 2, "{:?}", v.said);
}

/// A tone of 1 kHz with 60 dB that swells 70 times a second, as a file of the
/// recorder: chosen, kept in the document, judged.
#[test]
fn a_recording_is_judged() {
    let at = |i: u32| {
        let t = std::f64::consts::TAU * f64::from(i) / 48_000.0;
        // The mean square of the swelling is 1.5 times that of the tone.
        let size = 0.02 * (2.0f64 / 1.5).sqrt();
        size * (1.0 + (70.0 * t).sin()) * (1000.0 * t).sin()
    };
    let sound = kangal_sound::heard::Signal {
        rate: 48_000.0,
        values: (0..48_000).map(at).collect(),
    };
    let (bytes, full) = kangal_sound::heard::write_wave(&sound).unwrap();

    let mut ws = analysed(a_bar);
    assert!(begin_study(&mut ws, "ana_case_judged_sound"));
    assert!(!ws.takes_file("a.wav"));
    ws.set_field("f_ana_judged_source", choice(2));
    ws.press("f_ana_recording_file");
    assert_eq!(ws.take_file_request(), Some(FileRequest::Import));
    assert!(ws.takes_file("a.wav"));
    assert!(!ws.import_file("C:/sounds/notes.wav", b"no sound at all"));
    let said = ws.field_text("f_ana_judged_recording");
    assert!(said.contains("no WAV"), "{said}");
    assert!(ws.import_file(&format!("C:/sounds/a, full {full} Pa.wav"), &bytes));
    let said = ws.field_text("f_ana_judged_recording");
    assert!(said.contains("1 channel, 1.0 s, 48000"), "{said}");
    ws.set_field("f_ana_judged_hours", FieldValue::Number(8.0));
    ws.ok();
    accepted(&ws);

    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
    let v = solved(&mut ws);
    let of = |id: &str| v.numbers[id][0];
    assert!((of("level") - 60.0).abs() < 0.1, "{}", of("level"));
    assert!(
        (of("roughness") - 1.006).abs() < 0.03,
        "{}",
        of("roughness")
    );
    // 25 dB under what is allowed for 8 hours.
    assert!((of("day_level") - 60.0).abs() < 0.2 && of("dose") < 0.4);
    assert!(!v.numbers.contains_key("power_level") && !v.charts.contains_key("orders"));
    assert!(v.charts["spectrum"][0]
        .1
        .iter()
        .any(|p| (p[0] - 1000.0).abs() < 1.0));
}

/// Without a pressure for its highest value a recording says nothing.
#[test]
fn a_recording_is_missing_until_it_is_chosen() {
    let mut ws = analysed(a_bar);
    assert!(begin_study(&mut ws, "ana_case_judged_sound"));
    ws.set_field("f_ana_judged_source", choice(2));
    ws.ok();
    accepted(&ws);
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status())
    };
    assert_eq!(missing, [Missing::Feed("ana_missing_recording")]);
}
