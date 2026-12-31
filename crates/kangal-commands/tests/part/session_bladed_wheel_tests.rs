// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bladed Wheel (docs/design/bladed-wheel.md), driven through the session
//! like a user: the wheels of a small turbojet sized and made, changed,
//! saved and opened, a fan and a pump, the fluid and the housing of a
//! wheel, further features on it, and the refusals in words.

use crate::bladed_wheel::turbo::{WheelKind, WheelSpec};
use crate::bladed_wheel::{BladedWheel, WheelResult};
use crate::command::{split_more, FieldValue};
use crate::common::plates::field;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;
use std::f64::consts::PI;
use std::time::Instant;

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

fn volumes(s: &Session) -> Vec<f64> {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let shapes = &s.cx.build.shapes;
    shapes
        .iter()
        .map(|b| {
            assert_eq!(kangal_kernel::check_solid(&b.solid), Ok(()));
            crate::measure::solid_properties(&b.solid).unwrap().volume
        })
        .collect()
}

fn data(s: &Session, id: FeatureId) -> &BladedWheel {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::BladedWheel(x) => x,
        k => panic!("not a wheel: {k:?}"),
    }
}

/// Another entry of the list `key`.
fn choose(s: &mut Session, key: &str, at: usize) {
    let FieldValue::Choice { options, .. } = field(s, key) else {
        panic!("{key} is no list")
    };
    s.set_field(
        key,
        FieldValue::Choice {
            options,
            selected: at,
        },
    );
}

fn kind_at(kind: WheelKind) -> usize {
    WheelKind::ALL.iter().position(|k| *k == kind).unwrap()
}

fn number(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Number(value));
}

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

/// The dialog open on a wheel of `kind`.
fn started(kind: WheelKind) -> Session {
    let mut s = Session::new();
    assert!(s.run("bladed_wheel"));
    choose(&mut s, "f_bw_kind", kind_at(kind));
    s
}

fn accepted(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    last(s)
}

#[test]
fn a_compressor_wheel_is_sized_and_made() {
    let mut s = Session::new();
    assert!(s.run("bladed_wheel"));
    // The compressor of the turbojet: 0.23 kg/s, pressure ratio 2.2, 66 mm.
    number(&mut s, "f_bw_mass_flow", 0.23);
    number(&mut s, "f_bw_pressure_ratio", 2.2);
    length(&mut s, "f_bw_diameter", 66.0);
    let t = Instant::now();
    s.press("f_bw_size");
    println!("sized, with its preview: {:?}", t.elapsed());
    let FieldValue::Reading { value, approx, .. } = field(&s, "f_bw_efficiency") else {
        panic!("no efficiency")
    };
    assert!(approx && (0.65..0.88).contains(&value), "{value}");
    let FieldValue::Reading { value: rpm, .. } = field(&s, "f_bw_rpm") else {
        panic!("no speed")
    };
    assert!((90_000.0..130_000.0).contains(&rpm), "{rpm}");
    assert!(s.preview.is_some(), "a preview before OK");
    let id = accepted(&mut s);
    let spec = data(&s, id).spec.clone();
    assert!((spec.back_tip - 66.0).abs() < 1e-9);
    assert!(data(&s, id).duty.is_some());
    let v = volumes(&s);
    assert_eq!(v.len(), 1);
    // Less than the cylinder around it, more than its disc.
    let around = PI * 33.0 * 33.0 * (spec.length + spec.disc + spec.boss);
    assert!((0.15 * around..0.7 * around).contains(&v[0]), "{v:?}");
}

#[test]
fn a_wheel_is_undone_saved_and_changed() {
    let mut s = started(WheelKind::RadialCompressor);
    let id = accepted(&mut s);
    let v = volumes(&s)[0];
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    assert!(s.run("redo"));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(data(&t, id), data(&s, id));
    assert_eq!(volumes(&t)[0], v);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);

    s.activate(id);
    assert_eq!(s.active_id(), Some("bladed_wheel"));
    length(&mut s, "f_bw_bore", 0.0);
    s.ok();
    assert_eq!(s.error, None);
    let filled = volumes(&s)[0];
    assert!(filled > v, "{filled} {v}");
    s.activate(id);
    length(&mut s, "f_bw_bore", 5.0);
    s.cancel();
    assert_eq!(data(&s, id).spec.bore, 0.0);
}

#[test]
fn every_kind_of_wheel_is_sized_and_made() {
    for kind in WheelKind::ALL {
        let mut s = started(kind);
        s.press("f_bw_size");
        let t = Instant::now();
        accepted(&mut s);
        println!("{kind:?}: {:?}, {:?} mm3", t.elapsed(), volumes(&s));
    }
}

#[test]
fn the_first_rows_stay_few() {
    let mut s = Session::new();
    assert!(s.run("bladed_wheel"));
    let rows = s.dialog().unwrap();
    let (shown, more) = split_more(&rows);
    assert!(shown.len() <= 18, "{} rows before More", shown.len());
    assert!(more.len() > 20);
}

/// The turbine of the engine: its duty comes from the compressor.
#[test]
fn a_turbine_takes_its_duty_from_the_compressor() {
    let mut s = started(WheelKind::RadialCompressor);
    s.press("f_bw_size");
    let compressor = accepted(&mut s);
    assert!(s.run("insert_body"));
    if s.active_id().is_some() {
        s.ok();
    }
    assert!(s.run("bladed_wheel"));
    choose(&mut s, "f_bw_kind", kind_at(WheelKind::AxialTurbine));
    s.set_field(
        "f_bw_drives",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(compressor, false);
    assert_eq!(s.error, None);
    let FieldValue::Number(power) = field(&s, "f_bw_power") else {
        panic!("no power")
    };
    assert!((18.0..30.0).contains(&power), "{power}");
    s.press("f_bw_size");
    let turbine = accepted(&mut s);
    assert_eq!(volumes(&s).len(), 2);
    assert_eq!(data(&s, turbine).of, None);
}

/// What a click puts into the box of the plane, or takes out of it, can be
/// read at once: agents ask right after the click, before the next frame.
#[test]
fn the_box_of_the_plane_shows_a_click_at_once() {
    let mut s = started(WheelKind::AxialFan);
    let held = |s: &Session| match field(s, "f_bw_plane") {
        FieldValue::Slot { filled, .. } => filled.is_some(),
        v => panic!("no box: {v:?}"),
    };
    let xy = s.cx.doc.state.features[0].id;
    assert!(!held(&s));
    s.click(xy, false);
    assert!(held(&s));
    s.click(xy, false);
    assert!(!held(&s));
}

/// The fluid and the housing of a wheel, each in a body of its own.
#[test]
fn the_passage_and_the_housing_follow_their_wheel() {
    let mut s = started(WheelKind::RadialCompressor);
    let wheel = accepted(&mut s);
    let mut made = Vec::new();
    for result in [WheelResult::Passage, WheelResult::Casing] {
        assert!(s.run("insert_body"));
        if s.active_id().is_some() {
            s.ok();
        }
        assert!(s.run("bladed_wheel"));
        s.set_field(
            "f_bw_of",
            FieldValue::Slot {
                filled: None,
                active: true,
            },
        );
        s.click(wheel, false);
        assert_eq!(s.error, None);
        let at = WheelResult::ALL.iter().position(|r| *r == result).unwrap();
        choose(&mut s, "f_bw_result", at);
        made.push(accepted(&mut s));
        assert_eq!(data(&s, last(&s)).of, Some(wheel));
    }
    let before = volumes(&s);
    assert_eq!(before.len(), 3);
    // Seven sectors of fluid fill most of the flow path.
    assert!(before[1] * 7.0 > 10_000.0, "{before:?}");
    // A wider wheel: the fluid follows.
    s.activate(wheel);
    let w = data(&s, wheel).spec.width;
    length(&mut s, "f_bw_width", w + 0.5);
    s.ok();
    assert_eq!(s.error, None);
    let after = volumes(&s);
    assert!(after[1] > before[1], "{before:?} {after:?}");
    // Not a wheel: the box keeps what it had.
    s.activate(made[0]);
    let FieldValue::Slot { filled, .. } = field(&s, "f_bw_of") else {
        panic!("no box")
    };
    assert!(filled.is_some());
    let active = true;
    s.set_field("f_bw_of", FieldValue::Slot { filled, active });
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.ok();
    assert_eq!(data(&s, made[0]).of, Some(wheel));
}

/// A ring of holes' first hole through the disc, cut into the finished
/// wheel: later features take it like any solid.
#[test]
fn a_pocket_goes_through_the_disc() {
    let mut s = started(WheelKind::AxialTurbine);
    let wheel = accepted(&mut s);
    let v = volumes(&s)[0];
    let spec: WheelSpec = data(&s, wheel).spec.clone();
    let at = 0.25 * (spec.bore + spec.front_hub.min(spec.back_hub));
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    s.cx.doc.sketch_mut(id).unwrap().add(SketchEntity::Circle {
        center: DVec2::new(at, 0.0),
        radius: 1.0,
    });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    length(&mut s, "f_length", 100.0);
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let less = v - volumes(&s)[0];
    let hole = PI * spec.length;
    assert!((less - hole).abs() < 0.02 * hole, "{less} {hole}");
}

#[test]
fn values_that_make_no_wheel_are_refused_in_words() {
    let mut s = started(WheelKind::RadialCompressor);
    length(&mut s, "f_bw_bore", 60.0);
    s.ok();
    assert_eq!(s.error, Some("err_bw_bore"));
    length(&mut s, "f_bw_bore", 6.0);
    length(&mut s, "f_bw_fillet", 9.0);
    s.ok();
    assert!(s.error.is_some());
    length(&mut s, "f_bw_fillet", 0.5);
    accepted(&mut s);
    // A duty no wheel of this size can do: said, the dimensions stay.
    let mut s = started(WheelKind::RadialCompressor);
    let width = field(&s, "f_bw_width");
    number(&mut s, "f_bw_mass_flow", 5.0);
    s.press("f_bw_size");
    assert_eq!(field(&s, "f_bw_width"), width);
    assert!(matches!(field(&s, "f_bw_warnings"), FieldValue::Text));
}

/// Vanes for the compressor picked: around its rim, on its floor.
#[test]
fn a_diffuser_stands_behind_its_compressor() {
    let mut s = started(WheelKind::RadialCompressor);
    s.press("f_bw_size");
    let wheel = accepted(&mut s);
    assert!(s.run("insert_body"));
    if s.active_id().is_some() {
        s.ok();
    }
    assert!(s.run("bladed_wheel"));
    choose(&mut s, "f_bw_kind", kind_at(WheelKind::Diffuser));
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(!keys.contains(&"f_bw_splitters") && !keys.contains(&"f_bw_running"));
    s.set_field(
        "f_bw_behind",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(wheel, false);
    assert_eq!(s.error, None);
    let id = accepted(&mut s);
    let (w, d) = (data(&s, wheel).spec.clone(), data(&s, id).spec.clone());
    assert_eq!(d.kind, WheelKind::Diffuser);
    assert!((d.front_tip - 1.1 * w.back_tip).abs() < 1e-6);
    assert!(d.front_hub > w.back_tip && d.back_hub > d.back_tip);
    assert!((d.disc - w.disc).abs() < 1e-9);
    let v = volumes(&s);
    assert_eq!(v.len(), 2);
    let plate = PI / 4.0 * (d.back_hub.powi(2) - d.front_hub.powi(2)) * d.disc;
    println!("plate {plate:.0} mm3, with its vanes {:.0} mm3", v[1]);
    assert!(v[1] > plate && v[1] < 2.0 * plate);
}

/// The gap wanted while the wheel runs gives the one it is made with.
#[test]
fn the_clearance_comes_from_the_running_wheel() {
    let mut s = started(WheelKind::AxialTurbine);
    s.set_field("f_bw_running", FieldValue::Bool(true));
    length(&mut s, "f_bw_gap", 0.15);
    number(&mut s, "f_bw_run_speed", 105_000.0);
    number(&mut s, "f_bw_run_wheel", 893.15);
    number(&mut s, "f_bw_run_housing", 793.15);
    number(&mut s, "f_bw_expansion", 15.0);
    number(&mut s, "f_bw_housing_expansion", 17.0);
    let read = |s: &mut Session, key: &str| match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key}: {other:?}"),
    };
    assert!((read(&mut s, "f_bw_by_heat") - 0.297).abs() < 1e-6);
    let cold = read(&mut s, "f_bw_gap_cold");
    // 0.15 + 0.297 - 0.281 and some hundredths by the spin.
    assert!((0.18..0.30).contains(&cold), "{cold}");
    // A housing far hotter than the wheel leaves nothing.
    number(&mut s, "f_bw_run_housing", 1500.0);
    s.ok();
    assert_eq!(s.error, Some("err_bw_running"));
    number(&mut s, "f_bw_run_housing", 793.15);
    let id = accepted(&mut s);
    let made = data(&s, id);
    assert!((made.spec.clearance - cold).abs() < 1e-3);
    assert!(made.running.is_some());
}

/// The blade of a pump shaped in the chart and in the table, back to the sized
/// one, and kept in the file; the checks follow.
#[test]
fn a_pump_blade_is_shaped_by_hand() {
    let mut s = started(WheelKind::Pump);
    s.press("f_bw_size");
    s.set_field("f_bw_hand", FieldValue::Bool(true));
    s.set_field("f_bw_checks", FieldValue::Bool(true));
    let read = |s: &mut Session, key: &str| match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key}: {other:?}"),
    };
    let (wrap, throat) = (read(&mut s, "f_bw_wrap_hub"), read(&mut s, "f_bw_throat"));
    let areas = |s: &Session| s.chart("f_bw_checks_chart").series[0].points.clone();
    let speeds = areas(&s);
    assert_eq!(speeds.len(), 41);

    choose(&mut s, "f_bw_hand_curve", 2);
    s.press("f_bw_hand_add");
    let [x, y] = s.chart_handles("f_bw_hand_chart")[0];
    assert!((x - 50.0).abs() < 1e-9);
    s.set_field_text("f_bw_hand_chart[#0]", &format!("40; {}", y - 8.0));
    assert_eq!(s.error, None);
    let put = s.chart_handles("f_bw_hand_chart")[0];
    assert!((put[0] - 40.0).abs() < 1e-6 && (put[1] - (y - 8.0)).abs() < 1e-6);
    s.set_field_text("f_bw_hand_points[#0,#2]", &format!("{}", y - 5.0));
    assert_eq!(s.error, None);
    let less = read(&mut s, "f_bw_wrap_hub");
    println!("wrap {wrap:.4} then {less:.4} rad, throat {throat} mm2");
    assert!(less < wrap && areas(&s) != speeds);
    s.set_field_text("f_bw_hand_points[#0,#2]", "steep");
    assert_eq!(s.error, Some("err_bw_hand_number"));
    s.set_field_text("f_bw_hand_chart[#3]", "40; 60");
    assert_eq!(s.error, Some("err_field_disabled"));

    let id = accepted(&mut s);
    let shaped = volumes(&s);
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(data(&t, id).spec, data(&s, id).spec);
    assert_eq!(volumes(&t), shaped);

    // Opened again it shows its curve, and goes back to the sized shape.
    s.activate(id);
    s.press("f_bw_hand_reset_all");
    s.ok();
    assert_eq!(s.error, None);
    assert!(data(&s, id).spec.hand.is_none());
    assert!((volumes(&s)[0] - shaped[0]).abs() > 1e-6 * shaped[0]);
}

/// A fan drawn as it runs is made smaller; heated through, its volume grows
/// with the cube.
#[test]
fn a_fan_drawn_running_is_made_cold() {
    let mut s = started(WheelKind::AxialFan);
    let id = accepted(&mut s);
    let drawn = volumes(&s)[0];
    s.activate(id);
    s.set_field("f_bw_running", FieldValue::Bool(true));
    number(&mut s, "f_bw_run_speed", 0.0);
    number(&mut s, "f_bw_run_wheel", 393.15);
    number(&mut s, "f_bw_run_housing", 393.15);
    number(&mut s, "f_bw_expansion", 24.0);
    number(&mut s, "f_bw_housing_expansion", 24.0);
    s.set_field("f_bw_run_whole", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let made = volumes(&s)[0];
    let grown = 1.0f64 + 24e-6 * 100.0;
    println!("{drawn:.1} mm3 running, {made:.1} made");
    assert!((made * grown.powi(3) / drawn - 1.0).abs() < 1e-5);
}

/// Vanes behind a fan stand in its ring and take its swirl out.
#[test]
fn vanes_stand_behind_a_fan() {
    let mut s = started(WheelKind::AxialFan);
    s.press("f_bw_size");
    let fan = accepted(&mut s);
    assert!(s.run("insert_body"));
    if s.active_id().is_some() {
        s.ok();
    }
    assert!(s.run("bladed_wheel"));
    choose(&mut s, "f_bw_kind", kind_at(WheelKind::GuideVanes));
    let slot = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field("f_bw_after", slot);
    s.click(fan, false);
    assert_eq!(s.error, None);
    // The duty is the fan's: nothing to type.
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(!keys.contains(&"f_bw_power"));
    let id = accepted(&mut s);
    let (f, v) = (data(&s, fan).spec.clone(), data(&s, id).spec.clone());
    println!("{:?} vanes of {:?}", v.blades, v.front_angles);
    assert!((v.back_tip - f.back_tip).abs() < 1e-6);
    assert!(v.front_angles.iter().all(|a| *a > 0.05) && v.back_angles[1] < 0.0);
    assert_eq!(volumes(&s).len(), 2);
}

/// Four wheels sized for each other, each a body of its own along the axis,
/// in one undo step.
#[test]
fn the_stages_of_an_engine_are_made_together() {
    let mut s = Session::new();
    assert!(s.run("stages"));
    choose(&mut s, "f_es_kind", 3);
    assert!(s.preview.is_some());
    let FieldValue::Reading { value: thrust, .. } = field(&s, "f_es_thrust") else {
        panic!("no thrust")
    };
    println!("thrust {thrust} N");
    assert!((50.0..140.0).contains(&thrust));
    // Gas colder than the air behind the compressor drives nothing.
    number(&mut s, "f_es_hot", 350.0);
    s.ok();
    assert_eq!(s.error, Some("err_bw_duty"));
    number(&mut s, "f_es_hot", 1000.0);
    length(&mut s, "f_es_room", 80.0);
    let depth = s.cx.doc.undo_depth();
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    let v = volumes(&s);
    println!("volumes {v:?}");
    assert_eq!(v.len(), 4);
    // Apart from each other along the axis: compressor, vanes, turbine.
    let shapes = &s.cx.build.shapes;
    let ends: Vec<_> = shapes.iter().map(|b| b.mesh.bounds().unwrap()).collect();
    assert!((ends[0].0.z).abs() < 1e-6, "{}", ends[0].0);
    assert!((ends[2].1.z + 80.0).abs() < 1e-6, "{}", ends[2].1);
    assert!(ends[3].1.z < ends[2].0.z);
    assert!(s.run("undo"));
    assert!(s.cx.build.shapes.iter().all(|b| b.solid.faces.is_empty()));
}

/// The blades of a fan with a known section, shaped by their load: made, kept in the file, and
/// the flow from hub to tip beside them.
#[test]
fn a_fan_blade_takes_its_load_where_it_is_told_to() {
    let mut s = started(WheelKind::AxialFan);
    s.press("f_bw_size");
    choose(&mut s, "f_bw_section", 2);
    let shown = |s: &mut Session, key: &str| s.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(!shown(&mut s, "f_bw_nose") && shown(&mut s, "f_bw_loading"));
    choose(&mut s, "f_bw_middle", 2);
    assert!(!shown(&mut s, "f_bw_loading"));
    number(&mut s, "f_bw_load_tip_to", 0.8);

    s.set_field("f_bw_checks", FieldValue::Bool(true));
    choose(&mut s, "f_bw_checks_show", 2);
    let chart = s.chart("f_bw_checks_chart");
    assert_eq!(chart.series.len(), 3);
    assert!(chart.series[0].points.iter().all(|p| p[1] > 1.0));
    assert!(shown(&mut s, "f_bw_diffusion_tip"));

    // Full only behind where it already falls: refused in words.
    number(&mut s, "f_bw_load_tip_from", 0.9);
    s.ok();
    assert_eq!(s.error, Some("err_bw_load"));
    number(&mut s, "f_bw_load_tip_from", 0.3);
    let id = accepted(&mut s);
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(data(&t, id).spec, data(&s, id).spec);
    assert_eq!(volumes(&t), volumes(&s));
}

/// A flank of straight lines tells how deep the side of a cutter cuts in.
#[test]
fn a_straight_flank_tells_what_the_cutter_takes() {
    let mut s = started(WheelKind::RadialCompressor);
    choose(&mut s, "f_bw_fibres", 1);
    s.set_field("f_bw_checks", FieldValue::Bool(true));
    let read = |s: &mut Session, key: &str| match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key}: {other:?}"),
    };
    let first = read(&mut s, "f_bw_cuts_in");
    s.set_field("f_bw_cutter", FieldValue::Length(6.0));
    let second = read(&mut s, "f_bw_cuts_in");
    // Told with three digits.
    assert!(
        first > 0.0 && (second / first - 2.0).abs() < 0.02,
        "{first} {second}"
    );
}
