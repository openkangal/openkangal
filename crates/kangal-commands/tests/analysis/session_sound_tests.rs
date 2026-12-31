// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of sound in the window (docs/design/sound.md), on an open box
//! of 100 x 80 x 62 mm inside, without any material.

use crate::analysis::{FormCell, FormValues, Values, Weight};
use crate::analysis_state::Status;
use crate::bars::choose_row;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle, top_face};
use crate::common::studies::{begin_study, begin_with_static_case};
use crate::naming::SubRef;
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

#[path = "session_judged_sound_tests.rs"]
mod judged;

/// Of air at 20 °C, mm/s.
const SPEED: f64 = 343_230.0;

fn box_of_two(s: &mut Session) {
    let far = DVec2::new(104.0, 84.0);
    pad(s, false, rectangle(DVec2::ZERO, far), 64.0);
    let (f, top) = top_face(s);
    assert!(s.run("shell"));
    s.set_field("f_shell_inside", FieldValue::Length(2.0));
    s.click_sub(f, SubRef::Face(top), false);
    s.ok();
    assert_eq!(s.error, None);
}

/// An analysis of the part that `draw` makes.
fn analysed(draw: impl FnOnce(&mut Session)) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    draw(&mut ws);
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    ws
}

/// The box with a Room Resonances study.
fn started() -> Workspace {
    let mut ws = analysed(box_of_two);
    assert!(ws.disabled_reason("ana_room_opening").is_some());
    assert!(begin_study(&mut ws, "ana_case_room_modes"));
    let count = FieldValue::Integer {
        value: 4,
        min: 1,
        max: 100,
    };
    ws.set_field("f_ana_room_modes_count", count);
    ws.ok();
    accepted(&ws);
    ws
}

fn choice(selected: usize) -> FieldValue {
    let options = &[];
    FieldValue::Choice { options, selected }
}

/// Names the rim as the hole; `end`: 0 open, 1 closed by a lid.
fn with_opening(ws: &mut Workspace, end: usize) {
    assert!(ws.run("ana_room_opening"));
    click_at(ws, DVec3::new(1.0, 42.0, 64.0), DVec3::Z);
    ws.set_field("f_ana_room_opening_end", choice(end));
    ws.ok();
    accepted(ws);
}

fn solved(ws: &mut Workspace) -> FormValues {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_box_under_a_lid_rings_with_half_a_wave_along_it() {
    let mut ws = started();
    with_opening(&mut ws, 1);
    let v = solved(&mut ws);
    assert!((v.numbers["volume"][0] - 100.0 * 80.0 * 62.0).abs() < 1.0);
    let half = |length: f64| SPEED / (2.0 * length);
    let both = half(100.0).hypot(half(80.0));
    let known = [half(100.0), half(80.0), both, half(62.0)];
    let mut known = known.to_vec();
    known.sort_by(f64::total_cmp);
    for (found, known) in v.numbers["frequencies"].iter().zip(&known) {
        assert!((found / known - 1.0).abs() < 2e-3, "{found} {known}");
    }
    assert_eq!(v.said[0].weight, Weight::Good, "{:?}", v.said);

    assert!(ws.run("ana_results"));
    assert_eq!(ws.list_rows("f_ana_room_modes_table").len(), 4);
    choose_row(&mut ws, "f_ana_room_modes_table", 2);
    assert!(ws.preview.is_some());
    ws.cancel();
}

/// Without the lid a quarter of a wave stands in its depth.
#[test]
fn an_open_box_rings_lower() {
    let mut ws = started();
    with_opening(&mut ws, 0);
    let v = solved(&mut ws);
    let known = SPEED / (4.0 * 62.0);
    let found = v.numbers["lowest"][0];
    assert!((found / known - 1.0).abs() < 2e-3, "{found} {known}");
    assert!(v.said.iter().any(|s| s.weight == Weight::Note));
}

#[test]
fn a_space_whose_hole_is_not_named_is_refused() {
    let mut ws = started();
    assert!(ws.run("ana_compute"));
    ws.ok();
    let status = ws.analysis_status().map(|s| s.text(ws.lang));
    assert!(status.unwrap().contains("Room Opening"));
}

/// One frequency, the middle of the band of 500 Hz.
fn sound_case(ws: &mut Workspace, set: &[(&'static str, FieldValue)]) {
    assert!(begin_study(ws, "ana_case_room_sound"));
    ws.set_field("f_ana_sound_from", FieldValue::Number(450.0));
    ws.set_field("f_ana_sound_to", FieldValue::Number(550.0));
    ws.set_field("f_ana_sound_spacing", choice(1));
    for (key, value) in set {
        ws.set_field(key, value.clone());
    }
    ws.ok();
    accepted(ws);
}

/// The level of a pressure of this peak, Pa.
fn level(peak: f64) -> f64 {
    20.0 * (peak / std::f64::consts::SQRT_2 / 20e-6).log10()
}

/// A wall that swings at one end and a hard one at the other: the pressure
/// there is `rho c v / sin(k L)`.
#[test]
fn a_swinging_wall_fills_a_box() {
    let mut ws = analysed(box_of_two);
    sound_case(&mut ws, &[("f_ana_sound_loss", FieldValue::Number(0.0))]);
    with_opening(&mut ws, 1);
    assert!(ws.run("ana_room_source"));
    click_at(&mut ws, DVec3::new(2.0, 42.0, 32.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_sound_microphone"));
    for (key, v) in [
        ("f_ana_sound_x", 102.0),
        ("f_ana_sound_y", 42.0),
        ("f_ana_sound_z", 32.0),
    ] {
        ws.set_field(key, FieldValue::Length(v));
    }
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let frequency = v.numbers["loudest_at"][0];
    assert!((frequency - 501.187).abs() < 0.01, "{frequency}");
    let wave = std::f64::consts::TAU * frequency / SPEED;
    // 1 mm/s against 1.2041 kg/m³.
    let known = level(1.2041 * 1e-3 * SPEED * 1e-3 / (wave * 100.0).sin());
    let FormCell::Number(heard) = v.tables["microphones"][0][1] else {
        panic!("{:?}", v.tables)
    };
    assert!((heard - known).abs() < 0.05, "{heard} {known}");
    assert!(!v.numbers.contains_key("least_loss"));
}

fn a_bar(s: &mut Session) {
    let far = DVec2::new(200.0, 40.0);
    pad(s, false, rectangle(DVec2::ZERO, far), 30.0);
}

/// A straight duct keeps nothing back, and the wave is as loud everywhere.
#[test]
fn a_straight_duct_is_no_silencer() {
    let mut ws = analysed(a_bar);
    sound_case(&mut ws, &[("f_ana_sound_space", choice(1))]);
    assert!(ws.run("ana_room_source"));
    click_at(&mut ws, DVec3::new(0.0, 20.0, 15.0), -DVec3::X);
    ws.set_field("f_ana_room_source_moving", choice(1));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_room_endless"));
    click_at(&mut ws, DVec3::new(200.0, 20.0, 15.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let loss = v.numbers["least_loss"][0];
    // The usual loss of the air takes 2 pi 0.002 of the energy a wave length.
    assert!((0.0..0.03).contains(&loss), "{loss}");
    assert!((v.numbers["loudest"][0] - level(1.0)).abs() < 0.05);
    assert_eq!(v.charts["loss"].len(), 1);
}

fn a_block(s: &mut Session) {
    let far = DVec2::new(20.0, 20.0);
    pad(s, false, rectangle(DVec2::ZERO, far), 20.0);
    steel(s);
}

/// The top of a small block in a wide wall is shaken with 1 g: a piston whose
/// pressure at the distance r is `rho a A / (2 pi r)` at every frequency.
#[test]
fn a_shaken_block_in_a_wall_is_heard() {
    let mut ws = analysed(a_block);
    assert!(ws.disabled_reason("ana_sounding_faces").is_some());
    assert!(begin_study(&mut ws, "ana_case_harmonic"));
    ws.set_field("f_ana_sweep_from", FieldValue::Number(100.0));
    ws.set_field("f_ana_sweep_to", FieldValue::Number(400.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(10.0, 10.0, 0.0), -DVec3::Z);
    ws.ok();
    accepted(&ws);

    assert!(begin_study(&mut ws, "ana_case_sent_sound"));
    choose(&mut ws, "f_ana_feed_swinging", "Harmonic Response.1");
    ws.set_field("f_ana_sent_around", choice(3));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_sounding_faces"));
    click_at(&mut ws, DVec3::new(10.0, 10.0, 20.0), DVec3::Z);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_sound_microphone"));
    for (key, v) in [
        ("f_ana_sound_x", 10.0),
        ("f_ana_sound_y", 10.0),
        ("f_ana_sound_z", 1020.0),
    ] {
        ws.set_field(key, FieldValue::Length(v));
    }
    ws.ok();
    accepted(&ws);

    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(v) = &solution.values else {
        panic!("{:?}", solution.values)
    };
    let known = level(1.2041 * 9.80665 * 400e-6 / (std::f64::consts::TAU * 1.0));
    for (_, points) in &v.charts["levels"] {
        assert!(points.len() > 100);
        for [f, heard] in points {
            assert!((heard - known).abs() < 0.1, "{f} Hz: {heard} {known}");
        }
    }
    assert_eq!(v.said[0].weight, Weight::Good, "{:?}", v.said);
    // Behind the wall there is nothing to hear.
    let around = &v.charts["directions"];
    let half = around.iter().find(|l| l.0.starts_with("about X"));
    let half = &half.expect("the ring square to the wall").1;
    // The ends lie in the wall itself.
    let behind = |angle: f64| angle > 3.2 && angle < 6.2;
    assert!(half.len() > 30 && !half.iter().any(|p| behind(p[0])));
    assert!(ws.run("ana_results"));
    assert!(ws.preview.is_some());
    ws.cancel();
}

/// Water makes the walls of the open box heavy; half of it less so.
#[test]
fn a_filled_box_swings_slower() {
    let mut ws = analysed(|s| {
        box_of_two(s);
        steel(s);
    });
    assert!(begin_study(&mut ws, "ana_case_filled_part"));
    let three = FieldValue::Integer {
        value: 3,
        min: 1,
        max: 100,
    };
    ws.set_field("f_ana_filled_modes", three);
    ws.ok();
    accepted(&ws);
    with_opening(&mut ws, 0);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(52.0, 42.0, 0.0), -DVec3::Z);
    ws.ok();
    accepted(&ws);
    let full = solved(&mut ws);
    let of = |v: &FormValues, id: &str| v.numbers[id][0];
    // 998.2 kg/m³.
    let whole = 998.2 * 0.1 * 0.08 * 0.062;
    assert!((of(&full, "held_mass") / whole - 1.0).abs() < 1e-3);
    assert_eq!(full.numbers["frequencies"].len(), 3);
    assert!(of(&full, "lowest") < 0.8 * of(&full, "lowest_empty"));

    let id = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    ws.set_field("f_ana_filled_fill", choice(1));
    ws.set_field("f_ana_filled_level", FieldValue::Length(33.0));
    ws.ok();
    accepted(&ws);
    let half = solved(&mut ws);
    assert!((of(&half, "held_mass") / whole - 0.5).abs() < 1e-3);
    assert!(of(&half, "lowest") > of(&full, "lowest"));
    let same = of(&half, "lowest_empty") / of(&full, "lowest_empty");
    assert!((same - 1.0).abs() < 1e-9);
}

/// Walls that are pulled swing faster, filled and empty.
#[test]
fn a_filled_box_under_load_is_stiffer() {
    let lowest = |pulled: bool| {
        let mut ws = analysed(|s| {
            box_of_two(s);
            steel(s);
        });
        let hold = |ws: &mut Workspace| {
            assert!(ws.run("ana_clamp"));
            click_at(ws, DVec3::new(52.0, 42.0, 0.0), -DVec3::Z);
            ws.ok();
            accepted(ws);
        };
        hold(&mut ws);
        assert!(ws.run("ana_force"));
        click_at(&mut ws, DVec3::new(1.0, 42.0, 64.0), DVec3::Z);
        ws.set_field("f_ana_force_z", FieldValue::Number(50_000.0));
        ws.ok();
        accepted(&ws);
        assert!(begin_study(&mut ws, "ana_case_filled_part"));
        if pulled {
            choose(&mut ws, "f_ana_feed_loaded", "Static.1");
        } else {
            choose_row(&mut ws, "f_ana_feed_loaded", 0);
        }
        let one = FieldValue::Integer {
            value: 1,
            min: 1,
            max: 100,
        };
        ws.set_field("f_ana_filled_modes", one);
        choose_row(&mut ws, "f_ana_copy", 0);
        ws.ok();
        accepted(&ws);
        with_opening(&mut ws, 0);
        hold(&mut ws);
        let v = solved(&mut ws);
        [v.numbers["lowest"][0], v.numbers["lowest_empty"][0]]
    };
    let (slack, taut) = (lowest(false), lowest(true));
    assert!(taut[0] > 1.01 * slack[0], "{taut:?} {slack:?}");
    assert!(taut[1] > 1.01 * slack[1], "{taut:?} {slack:?}");
}

/// The same bar as a stack of narrow slits: what the walls take is the loss of
/// the duct. In a slit of 0.2 mm that is some 60 dB a metre at 500 Hz.
#[test]
fn narrow_slits_take_the_sound() {
    let mut ws = analysed(a_bar);
    sound_case(
        &mut ws,
        &[
            ("f_ana_sound_space", choice(1)),
            ("f_ana_sound_filled", choice(2)),
            ("f_ana_sound_slit", FieldValue::Length(0.2)),
            ("f_ana_sound_loss", FieldValue::Number(0.0)),
        ],
    );
    assert!(ws.run("ana_room_source"));
    click_at(&mut ws, DVec3::new(0.0, 20.0, 15.0), -DVec3::X);
    ws.set_field("f_ana_room_source_moving", choice(1));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_room_endless"));
    click_at(&mut ws, DVec3::new(200.0, 20.0, 15.0), DVec3::X);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    // From the formula of a slit, by hand, for a duct of 0.2 m.
    assert!((v.numbers["least_loss_at"][0] - 501.187).abs() < 0.01);
    let known = 0.2 * 59.6342;
    let loss = v.numbers["least_loss"][0];
    assert!((loss / known - 1.0).abs() < 0.02, "{loss} {known}");
}

/// A block of 200 x 40 x 30 mm in a tone whose wave is 7 m long is hardly
/// there; at 4 kHz its face towards the sound has more than the wave.
#[test]
fn a_block_in_a_sound_from_outside() {
    let mut ws = analysed(a_bar);
    assert!(begin_study(&mut ws, "ana_case_sound_on_body"));
    ws.set_field("f_ana_sound_to", FieldValue::Number(4000.0));
    ws.set_field("f_ana_sound_spacing", choice(0));
    ws.set_field("f_ana_sound_steps", FieldValue::Number(2.0));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    assert!((v.numbers["alone"][0] - level(1.0)).abs() < 1e-6);
    let gain = |row: usize| match v.tables["pictures"][row][3] {
        FormCell::Number(g) => g,
        _ => panic!("{:?}", v.tables),
    };
    assert!(gain(0).abs() < 0.5, "{}", gain(0));
    assert!((3.0..10.0).contains(&gain(1)), "{}", gain(1));
}

#[test]
fn a_panel_is_rated() {
    let mut ws = analysed(a_bar);
    assert!(begin_study(&mut ws, "ana_case_sound_through"));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    // A millimetre of steel.
    let rated = v.numbers["rated"][0];
    assert!((26.0..31.0).contains(&rated), "{rated}");
    assert!((v.numbers["critical"][0] - 11_977.0).abs() < 10.0);
}
