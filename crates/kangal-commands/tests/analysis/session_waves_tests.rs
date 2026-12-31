// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of electromagnetic waves in the window
//! (docs/design/waves.md): a block of an insulator as a resonator and as a
//! guide, what it loses as heat, and the file of its ports.

use crate::analysis::{FormCell, FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::click_at;
use crate::command::{FieldValue, FileRequest};
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::material::{apply, builtin, Target};
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const WIDE: f64 = 20.0;
const DEEP: f64 = 10.0;
const HIGH: f64 = 25.0;
/// GHz mm.
const LIGHT: f64 = 299.792_458;

fn block(material: &str) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let section = rectangle(DVec2::ZERO, DVec2::new(WIDE, DEEP));
    pad(&mut ws, false, section, HIGH);
    let own = builtin(material).unwrap();
    apply(&mut ws.cx.doc, &[Target::Part], Some(&own));
    analyse(&mut ws);
    ws
}

fn pick(ws: &mut Workspace, top: bool) {
    let (z, way) = if top {
        (HIGH, DVec3::Z)
    } else {
        (0.0, -DVec3::Z)
    };
    click_at(ws, DVec3::new(0.5 * WIDE, 0.5 * DEEP, z), way);
}

fn case(ws: &mut Workspace, id: &str, set: &[(&'static str, f64)]) {
    assert!(begin_study(ws, id));
    for (key, v) in set {
        ws.set_field(key, FieldValue::Number(*v));
    }
    ws.ok();
    accepted(ws);
}

fn compute(ws: &mut Workspace) {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}

fn solved(ws: &mut Workspace) -> FormValues {
    compute(ws);
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_block_in_a_box_of_metal_resonates() {
    let mut ws = block("PTFE");
    case(
        &mut ws,
        "ana_case_resonator",
        &[("f_ana_wave_outside", 0.0172)],
    );
    let v = solved(&mut ws);
    let slow = 2.05f64.sqrt();
    let across = (1.0 / (WIDE * WIDE) + 1.0 / (HIGH * HIGH)).sqrt();
    let wanted = 0.5 * LIGHT / slow * across;
    let lowest = v.numbers["lowest"][0];
    assert!((lowest / wanted - 1.0).abs() < 5e-3, "{lowest} {wanted}");
    assert_eq!(v.numbers["resonances"].len(), 6);
    // The filling alone: one over the loss tangent.
    let FormCell::Number(q) = v.tables["resonances"][0][3] else {
        panic!("no quality");
    };
    assert!((q * 2.8e-4 - 1.0).abs() < 1e-2, "{q}");
    assert!(v.numbers["quality"][0] < q);

    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Resonator.1");
    }
    assert_eq!(ws.list_rows("f_ana_resonances").len(), 6);
    assert!(ws.preview.is_some());
    ws.cancel();
}

#[test]
fn a_guide_lets_a_wave_through_and_warms() {
    let mut ws = block("PTFE");
    let range = [
        ("f_ana_wave_from", 6.0),
        ("f_ana_wave_to", 7.0),
        ("f_ana_wave_shown", 6.5),
        ("f_ana_wave_power", 100.0),
    ];
    case(&mut ws, "ana_case_wave_ports", &range);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    for top in [false, true] {
        assert!(ws.run("ana_wave_port"));
        pick(&mut ws, top);
        ws.ok();
        accepted(&ws);
    }
    let v = solved(&mut ws);
    assert!(v.numbers["back"][0] < -30.0, "{:?}", v.numbers);
    assert!(v.numbers["through"][0] > -0.2 && v.numbers["through"][0] < 0.0);
    assert_eq!(v.charts["wave_levels"].len(), 4);
    let FormCell::Number(lost) = v.tables["wave_lost"][0][1] else {
        panic!("nothing is lost");
    };
    assert!(lost > 0.0);

    // The file has two ports and all the frequencies.
    assert!(ws.run("ana_results"));
    ws.press("f_ana_save_file");
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = ws.take_file_request()
    else {
        panic!("no file");
    };
    assert_eq!(extension, "s2p");
    let text = String::from_utf8(bytes).unwrap();
    let points = text.lines().filter(|l| !l.starts_with(['!', '#']));
    assert_eq!(points.count(), 101);
    ws.cancel();

    // The same power warms the block.
    assert!(begin_study(&mut ws, "ana_case_heat"));
    choose(&mut ws, "f_ana_feed_losses", "Waves Through Ports.1");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_fixed_temperature"));
    pick(&mut ws, true);
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let Values::Heat(h) = &study.solution.as_ref().unwrap().values else {
        panic!("no heat");
    };
    let from_wave = h.flows.last().unwrap().heat;
    assert!((from_wave / lost - 1.0).abs() < 1e-6, "{from_wave} {lost}");
    assert!(h.highest > h.lowest);
}

/// The block of a board that loses, in a wave from above.
#[test]
fn a_block_takes_power_from_a_wave() {
    let mut ws = block("PTFE");
    case(&mut ws, "ana_case_wave_body", &[("f_ana_wave_from", 3.0)]);
    assert!(ws.run("ana_wave_material"));
    pick(&mut ws, true);
    choose(
        &mut ws,
        "f_ana_wave_material_law",
        "follow the frequency with an even loss, as boards",
    );
    ws.set_field("f_ana_wave_material_loss", FieldValue::Number(0.1));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let of = |id: &str| v.numbers[id][0];
    assert!(of("taken_in") > 0.0 && of("sent_back") > 0.0 && of("echo") > 0.0);
    assert_eq!(v.charts["wave_body_areas"].len(), 3);
    let FormCell::Number(out) = v.tables["wave_body"][0][4] else {
        panic!("no check");
    };
    let whole = of("taken_in") + of("sent_back");
    assert!((out / whole - 1.0).abs() < 0.1, "{out} {whole}");
}

#[test]
fn a_material_without_a_permittivity_is_asked_for() {
    let mut ws = block("Rubber");
    assert!(begin_study(&mut ws, "ana_case_resonator"));
    ws.ok();
    accepted(&ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
}

/// A plate alone: one conductor, its resistance `ρ L / A`.
#[test]
fn a_bar_has_a_resistance_in_the_matrix() {
    let mut ws = block("Copper Cu-ETP");
    case(&mut ws, "ana_case_conductors", &[]);
    for (id, top) in [("ana_conductor_start", false), ("ana_conductor_end", true)] {
        assert!(ws.run(id));
        pick(&mut ws, top);
        ws.ok();
        accepted(&ws);
    }
    let v = solved(&mut ws);
    let copper = builtin("Copper Cu-ETP").unwrap().full_data();
    let wanted = copper.resistivity_at(293.15).unwrap() * HIGH / (WIDE * DEEP);
    let found = v.numbers["largest_resistance"][0];
    assert!((found / wanted - 1.0).abs() < 1e-2, "{found} {wanted}");
    assert_eq!(v.tables["conductor_capacitances"].len(), 1);

    // Alone its current does not come back; its circuit file has it as it is.
    assert!(ws.run("ana_join_conductors"));
    assert_eq!(ws.list_rows("f_ana_join_wires").len(), 1);
    assert_eq!(ws.list_rows("f_ana_join_impedances").len(), 1);
    assert!(ws
        .field_text("f_ana_join_said")
        .contains("does not come back"));
    ws.press("f_ana_join_save");
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = ws.cx.file_request.take()
    else {
        panic!("no file: {:?}", ws.error);
    };
    let text = String::from_utf8(bytes).unwrap();
    assert!(extension == "cir" && text.contains(".subckt currents in1 out1"));
    assert!(text.contains(".subckt voltages p1 ground"), "{text}");
    ws.ok();
    assert_eq!(ws.active_id(), None);
}

#[test]
fn a_line_gets_the_width_for_its_impedance() {
    let mut ws = block("PTFE");
    assert!(ws.run("ana_line"));
    let shown = |ws: &Workspace| ws.list_rows("f_ana_line_results")[0].text.clone().unwrap();
    let before = shown(&ws);
    ws.set_field("f_ana_line_wanted", FieldValue::Number(75.0));
    ws.press("f_ana_line_find");
    assert_eq!(ws.error, None);
    let after = shown(&ws);
    assert!(before != after && after.contains("75"), "{after}");
    ws.set_field("f_ana_line_wanted", FieldValue::Number(1e5));
    ws.press("f_ana_line_find");
    assert_eq!(ws.error, Some("err_ana_line_wanted"));
}

/// 100 m through empty space at 2.4 GHz lose 80.05 dB.
#[test]
fn a_radio_link_says_what_arrives() {
    let mut ws = block("PTFE");
    assert!(ws.run("ana_radio_link"));
    let first = |ws: &Workspace| ws.list_rows("f_ana_link_results")[0].text.clone().unwrap();
    assert!(
        first(&ws).contains("80.05") || first(&ws).contains("80.1"),
        "{}",
        first(&ws)
    );
    choose(&mut ws, "f_ana_link_kind", "over a town or open land");
    // The law does not go down to this way.
    let rows = ws.dialog().unwrap();
    assert!(!rows.iter().any(|f| f.key == "f_ana_link_results"));
    ws.set_field("f_ana_link_frequency", FieldValue::Number(0.9));
    ws.set_field("f_ana_link_way", FieldValue::Number(5e6));
    assert!(first(&ws).contains("151"), "{}", first(&ws));
    ws.ok();
    assert_eq!(ws.active_id(), None);
}

/// Order 5, as flat as can be, 1 GHz, 50 ohm: 0.618 of the first capacitor's
/// unit `1 / (2π f R)`.
#[test]
fn a_filter_gets_its_elements() {
    let mut ws = block("PTFE");
    assert!(ws.run("ana_filter"));
    let rows = ws.list_rows("f_ana_filter_elements");
    assert_eq!(rows.len(), 7);
    let first = rows[1].text.clone().unwrap();
    assert!(first.contains("1.96") || first.contains("1.97"), "{first}");
    ws.set_field("f_ana_filter_held", FieldValue::Number(50.0));
    ws.press("f_ana_filter_take_order");
    assert_eq!(ws.list_rows("f_ana_filter_elements").len(), 11);
    ws.press("f_ana_filter_save");
    let Some(FileRequest::Export { extension, .. }) = ws.take_file_request() else {
        panic!("no file");
    };
    assert_eq!(extension, "csv");
}

/// What each mesh gave stays with the solution; the rows of an error in
/// percent are not there.
#[test]
fn a_resonator_refines_until_its_frequencies_stand() {
    let mut ws = block("PTFE");
    assert!(begin_study(&mut ws, "ana_case_resonator"));
    ws.set_field("f_ana_refine_stands", FieldValue::Bool(true));
    ws.set_field("f_ana_refine_change", FieldValue::Number(0.5));
    let rows = ws.dialog().unwrap();
    assert!(!rows.iter().any(|f| f.key == "f_ana_refine_target"));
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert_eq!(study.refine.unwrap().settles, Some(0.5));
    let rounds = &study.solution.as_ref().unwrap().rounds;
    assert!(rounds.len() >= 3, "{rounds:?}");
    assert!(rounds
        .iter()
        .all(|r| r.error.is_none() && r.value.is_some()));
    assert!(rounds.last().unwrap().change.unwrap() <= 0.5);
}

/// 40 dB at 1.45 times the edge with 0.1 dB of ripple: five parts.
#[test]
fn a_steep_filter_has_traps() {
    let mut ws = block("PTFE");
    assert!(ws.run("ana_filter"));
    let options = &[];
    let choice = |selected| FieldValue::Choice { options, selected };
    ws.set_field("f_ana_filter_response", choice(2));
    ws.set_field("f_ana_filter_ripple", FieldValue::Number(0.1));
    ws.set_field("f_ana_filter_held", FieldValue::Number(40.0));
    ws.set_field("f_ana_filter_stop", FieldValue::Number(1.45));
    ws.press("f_ana_filter_take_order");
    // Source, three capacitors and two traps, load.
    assert_eq!(ws.list_rows("f_ana_filter_elements").len(), 7);
}

#[test]
fn a_filter_of_lines_has_its_pieces() {
    let mut ws = block("PTFE");
    assert!(ws.run("ana_line_filter"));
    assert_eq!(ws.list_rows("f_ana_pieces_results").len(), 7);
    let options = &[];
    let kind = FieldValue::Choice {
        options,
        selected: 3,
    };
    ws.set_field("f_ana_pieces_kind", kind);
    let rows = ws.list_rows("f_ana_pieces_results");
    let first = rows[0].text.clone().unwrap();
    assert!(first.contains("70.7"), "{first}");
}

/// A file of two ports, read, turned to 75 ohm and saved again.
#[test]
fn a_table_of_ports_is_referred_and_saved() {
    let mut ws = block("PTFE");
    assert!(ws.run("ana_network"));
    ws.press("f_ana_network_first");
    let Some(FileRequest::Text { field, .. }) = ws.take_file_request() else {
        panic!("no file is asked for");
    };
    // 6 dB less both ways, nothing comes back.
    let line = |f: f64| format!("{f} 0 0 0.5 0 0.5 0 0 0\n");
    let text = format!("# GHz S RI R 50\n{}{}{}", line(1.0), line(2.0), line(3.0));
    ws.text_file(field, "C:/files/pad.s2p", &text);
    assert_eq!(ws.error, None);
    let files = ws.list_rows("f_ana_network_loaded");
    assert!(files[0].text.clone().unwrap().contains("pad.s2p"));
    let options = &[];
    let work = FieldValue::Choice {
        options,
        selected: 1,
    };
    ws.set_field("f_ana_network_do", work);
    ws.press("f_ana_network_save");
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = ws.take_file_request()
    else {
        panic!("no file");
    };
    assert_eq!(extension, "s2p");
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.starts_with("# HZ S RI R 75"), "{text}");
    // S11 = (1 - 0.25) g / (g^2/4 - 1), g = 0.2.
    let first: Vec<f64> = (text.lines().nth(1).unwrap().split_whitespace())
        .map(|v| v.parse().unwrap())
        .collect();
    assert!((first[1] + 0.15 / 0.99).abs() < 1e-9, "{first:?}");
}

fn number(cell: &FormCell) -> f64 {
    match cell {
        FormCell::Number(v) => *v,
        other => panic!("{other:?}"),
    }
}

/// Two short rods beside a block of copper (docs/design/waves-on-bodies.md).
#[test]
fn a_block_shades_the_antennas_beside_it() {
    let mut ws = block("Copper Cu-ETP");
    let asked = [
        ("f_ana_on_body_frequency", 5.0),
        ("f_ana_on_body_elements", 2.5),
    ];
    case(&mut ws, "ana_case_antenna_on_body", &asked);
    // One above the block, one below it, both standing.
    for z in [HIGH + 8.0, -8.0] {
        assert!(ws.run("ana_small_antenna"));
        ws.set_field("f_ana_antenna_x", FieldValue::Number(0.5 * WIDE));
        ws.set_field("f_ana_antenna_y", FieldValue::Number(0.5 * DEEP));
        ws.set_field("f_ana_antenna_z", FieldValue::Number(z));
        ws.ok();
        accepted(&ws);
    }
    let v = solved(&mut ws);
    assert!(v.numbers["left_inside"][0] < 0.05, "{:?}", v.numbers);
    assert!(v.numbers["per_wave"][0] > 10.0, "{:?}", v.numbers);
    let sent = &v.tables["on_body_sent"];
    assert_eq!(sent.len(), 2);
    // The block is the same from above and from below.
    let both = |column: usize| [0, 1].map(|row: usize| number(&sent[row][column]));
    let [a, b] = both(1);
    assert!((a - b).abs() < 0.3, "{a} {b} dBi");
    let [a, b] = both(2);
    assert!((a / b - 1.0).abs() < 0.06, "{a} {b}");
    assert_eq!(v.tables["on_body_heard"].len(), 1);
    assert_eq!(v.charts["on_body_pattern"].len(), 6);
}

#[test]
fn a_block_has_currents_of_its_own() {
    let mut ws = block("Copper Cu-ETP");
    assert!(begin_study(&mut ws, "ana_case_antenna_on_body"));
    let options = &[];
    let own = FieldValue::Choice {
        options,
        selected: 1,
    };
    ws.set_field("f_ana_on_body_find", own);
    ws.set_field("f_ana_on_body_frequency", FieldValue::Number(5.0));
    ws.set_field("f_ana_on_body_elements", FieldValue::Number(3.0));
    ws.set_field("f_ana_on_body_shapes", FieldValue::Number(4.0));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let rows = &v.tables["own_shapes"];
    assert_eq!(rows.len(), 4);
    let shares: Vec<f64> = rows.iter().map(|r| number(&r[1])).collect();
    assert!(shares.windows(2).all(|p| p[0] >= p[1]), "{shares:?}");
}

/// The block as one cell of a plate of itself: all that comes goes back or
/// through, but for a little that PTFE loses.
#[test]
fn a_plate_lets_a_wave_through() {
    let mut ws = block("PTFE");
    let set = [
        ("f_ana_wave_from", 3.0),
        ("f_ana_wave_body_theta", 0.5),
        ("f_ana_wave_pattern_shift", 4.0),
    ];
    case(&mut ws, "ana_case_wave_pattern", &set);
    let v = solved(&mut ws);
    let of = |id: &str| v.numbers[id][0];
    let whole = of("back") + of("through") + of("taken");
    assert!((whole - 1.0).abs() < 0.02, "{whole}");
    assert!(of("through") > of("back") && of("taken") < 0.05);
    // Two waves on each side: the one that comes, and none of the other field.
    assert_eq!(v.tables["wave_pattern_ways"].len(), 4);
    assert_eq!(v.charts["wave_pattern_shares"].len(), 3);
}
