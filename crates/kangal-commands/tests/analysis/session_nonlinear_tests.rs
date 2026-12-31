// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nonlinear Static study (docs/design/nonlinear-case.md) in the window, on a steel
//! bar of 120 by 20 by 10 held at one end.

use crate::analysis::{Behaviour, NonlinearValues};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, press, push_down, Made, LENGTH};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use kangal_matdata::{CreepRate, LawKind, LawNumber, SpecialLaw, Unit, Value};

const AREA: f64 = 200.0;

fn number(ws: &mut Workspace, key: &'static str, value: f64) {
    ws.set_field(key, FieldValue::Number(value));
}

fn way(ws: &mut Workspace, selected: usize) {
    let options = crate::analysis::Way::KEYS;
    ws.set_field("f_ana_way", FieldValue::Choice { options, selected });
}

/// The case with what holds and loads the static one; Compute.
fn solved(ws: &mut Workspace, set: impl Fn(&mut Workspace)) -> NonlinearValues {
    assert!(begin_study(ws, "ana_case_nonlinear"));
    choose(ws, "f_ana_copy", "Static.1");
    let (value, [min, max]) = (4, [1, 50]);
    ws.set_field("f_ana_states_kept", FieldValue::Integer { value, min, max });
    set(ws);
    ws.ok();
    accepted(ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let solution = ws
        .cx
        .doc
        .analysis()
        .unwrap()
        .study(id)
        .unwrap()
        .solution
        .as_ref();
    let v = solution.unwrap().as_nonlinear().unwrap().clone();
    for s in &v.states {
        eprintln!(
            "{:.4} times: {:.5} mm, {:.5} mm on its way, {:.3} MPa, plastic {:.3e}",
            s.factor, s.displacement.value, s.path, s.von_mises.value, s.plastic_strain.value
        );
    }
    eprintln!("reached {}, ended {:?}", v.reached, v.ended);
    v
}

/// Young's modulus and yield strength (MPa) of the bar.
fn steel(ws: &Workspace) -> [f64; 2] {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let m = crate::analysis_state::material(a, &a.studies[0], source).unwrap();
    [m.young_modulus, m.yield_strength]
}

/// Pulled with 80 % of what it yields at, it stays elastic and comes back;
/// with 5 times it gives way at `strength times area`, within the 0.1 % the
/// clamp and the steps cost.
#[test]
fn a_bar_is_pressed_until_it_gives_way() {
    let mut ws = analysis_of(Made::OneBody);
    let [young, strength] = steel(&ws);
    let whole = strength * AREA;
    clamp(&mut ws);
    press(&mut ws, whole);
    let v = solved(&mut ws, |ws| {
        way(ws, 1);
        number(ws, "f_ana_times", 0.8);
    });
    assert_eq!((v.states.len(), &v.ended), (8, &None));
    let short = 0.8 * strength / young * LENGTH;
    assert!((v.states[3].path / short - 1.0).abs() < 0.01, "{short}");
    let back = v.last().unwrap();
    assert!(back.displacement.value < 0.02 * short, "{back:?}");
    let v = solved(&mut ws, |ws| number(ws, "f_ana_times", 5.0));
    assert!(v.ended.is_some());
    assert!((v.reached - 1.0).abs() < 0.02, "{}", v.reached);
    assert!(v.yielded > 0.5, "{}", v.yielded);
    // Results opens on the last state, with its plastic strain and the curve.
    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Nonlinear Static.2");
    assert!(ws.preview.is_some());
    assert!(!ws.field_text("f_ana_ended").is_empty());
    assert_eq!(ws.list_rows("f_ana_states").len(), v.states.len());
    ws.cancel();
}

/// A load of `E I / L²` across the end bends a held beam by 0.3017 of its
/// length, a tenth less than the straight formula says.
#[test]
fn a_beam_that_bends_far() {
    let mut ws = analysis_of(Made::OneBody);
    let [young, _] = steel(&ws);
    let inertia = 20.0 * 10.0_f64.powi(3) / 12.0;
    clamp(&mut ws);
    push_down(&mut ws, young * inertia / LENGTH.powi(2));
    let set = |large| {
        move |ws: &mut Workspace| {
            ws.set_field("f_ana_yields", FieldValue::Bool(false));
            ws.set_field("f_ana_large", FieldValue::Bool(large));
        }
    };
    let straight = solved(&mut ws, set(false))
        .last()
        .unwrap()
        .displacement
        .value;
    assert!((straight / LENGTH * 3.0 - 1.0).abs() < 0.02, "{straight}");
    let v = solved(&mut ws, set(true));
    // Across 0.3017, along 0.0566 of the length.
    let far = 0.3017_f64.hypot(0.0566) * LENGTH;
    let got = v.last().unwrap().displacement.value;
    assert!((got / far - 1.0).abs() < 0.02, "{got} for {far}");
}

fn on(ws: &mut Workspace, key: &'static str) {
    ws.set_field(key, FieldValue::Bool(true));
}

/// A pressure of 100 MPa stands for 1000 h on a steel that then creeps by
/// 0.001: the bar shortens by that and by its elastic strain.
#[test]
fn a_bar_creeps_under_a_load_that_stands() {
    let mut ws = analysis_of(Made::OneBody);
    let [young, _] = steel(&ws);
    clamp(&mut ws);
    press(&mut ws, 100.0 * AREA);
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let mut own = crate::analysis_state::material(a, &a.studies[0], source)
        .unwrap()
        .into_owned();
    // 1e-6 per hour at 100 MPa and room temperature.
    let (n, joule) = (5.0, 100_000.0);
    let kelvin = 293.15;
    let factor = 1e-6_f64.ln() - n * 100.0_f64.ln() + joule / (8.314_462_618 * kelvin);
    let mut data = own.full_data();
    data.creep_rate = CreepRate {
        log_factor: Some(Value::constant(factor, Unit::One)),
        stress_exponent: Some(Value::constant(n, Unit::One)),
        activation: Some(Value::constant(joule / 1000.0, Unit::KJPerMol)),
        time_exponent: None,
    };
    own.data = Some(Box::new(data));
    let a = ws.cx.doc.analysis_mut().unwrap();
    let first = a.studies[0].id;
    a.set_material(first, Some(own));
    let v = solved(&mut ws, |ws| {
        ws.set_field("f_ana_yields", FieldValue::Bool(false));
        on(ws, "f_ana_creeps");
        number(ws, "f_ana_creep_hours", 1000.0);
    });
    assert_eq!(v.states.len(), 8, "four up, four while it stands");
    let last = v.last().unwrap();
    assert!((last.hours - 1000.0).abs() < 1e-6);
    let want = (100.0 / young + 1e-3) * LENGTH;
    assert!((last.path / want - 1.0).abs() < 0.02, "{want}");
    assert!(v.states[3].creep_strain.unwrap().value < 1e-6);
}

/// The same bar by a law with a first stage that ends at 0.0005 and an even
/// one that adds as much in 1000 h.
#[test]
fn a_bar_creeps_in_stages() {
    let mut ws = analysis_of(Made::OneBody);
    let [young, _] = steel(&ws);
    clamp(&mut ws);
    press(&mut ws, 100.0 * AREA);
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let mut own = crate::analysis_state::material(a, &a.studies[0], source)
        .unwrap()
        .into_owned();
    let mut law = SpecialLaw::new(LawKind::CreepInStages);
    let numbers = [
        ("reference", 100.0),
        ("celsius", 20.0),
        ("first", 5e-4),
        ("settles", 0.01),
        ("even", 5e-7),
        ("even_exponent", 5.0),
    ];
    for (key, v) in numbers {
        law.numbers.insert(key.into(), LawNumber::One(v));
    }
    let mut data = own.full_data();
    data.special_law = Some(law);
    own.data = Some(Box::new(data));
    let a = ws.cx.doc.analysis_mut().unwrap();
    let first = a.studies[0].id;
    a.set_material(first, Some(own));
    let v = solved(&mut ws, |ws| {
        ws.set_field("f_ana_yields", FieldValue::Bool(false));
        on(ws, "f_ana_creeps");
        number(ws, "f_ana_creep_hours", 1000.0);
    });
    let last = v.last().unwrap();
    let want = (100.0 / young + 1e-3) * LENGTH;
    assert!((last.path / want - 1.0).abs() < 0.03, "{want}");
    let creep = last.creep_strain.unwrap().value;
    assert!((creep / 1e-3 - 1.0).abs() < 0.2, "{creep}");
}

/// Bent by 1 mm at its free end, the bar gives way between the load its edge
/// first yields at and the smaller of Euler's load and the one it yields at
/// whole. Then the load falls.
#[test]
fn a_bent_column_gives_way_and_its_load_falls() {
    let mut ws = analysis_of(Made::OneBody);
    let [young, strength] = steel(&ws);
    let whole = strength * AREA;
    clamp(&mut ws);
    press(&mut ws, whole);
    let v = solved(&mut ws, |ws| {
        on(ws, "f_ana_large");
        number(ws, "f_ana_times", 1.5);
        on(ws, "f_ana_beyond_largest");
        number(ws, "f_ana_down_to", 80.0);
        on(ws, "f_ana_bent");
        number(ws, "f_ana_bent_by", 1.0);
    });
    let inertia = 20.0 * 10.0_f64.powi(3) / 12.0;
    let euler = std::f64::consts::PI.powi(2) * young * inertia / (2.0 * LENGTH).powi(2) / AREA;
    let off = 1.0 * 5.0 / (inertia / AREA);
    let half = (strength + (1.0 + off) * euler) / 2.0;
    let edge = half - (half * half - strength * euler).sqrt();
    let [least, most] = [edge, euler.min(strength)].map(|s| s / strength);
    assert!((least..most).contains(&v.reached), "{least} to {most}");
    assert!(v.last().unwrap().factor < 0.81 * v.reached);
    assert!(v.ended.as_ref().unwrap().contains("falls"), "{:?}", v.ended);
    assert!(v.curve.len() > v.states.len());
}

/// Two halves that only touch: all of the load goes through 200 mm².
#[test]
fn faces_that_touch_say_what_they_carry_in_each_state() {
    let mut ws = analysis_of(Made::TwoBodies);
    let a = ws.cx.doc.analysis_mut().unwrap();
    let joint = &mut a.connections[0];
    joint.behaviour = Behaviour::Rough;
    let id = joint.id;
    clamp(&mut ws);
    press(&mut ws, 2000.0);
    let v = solved(&mut ws, |ws| {
        ws.set_field("f_ana_yields", FieldValue::Bool(false));
    });
    assert_eq!(v.joints.len(), v.states.len());
    for (state, joints) in v.states.iter().zip(&v.joints) {
        let own = joints[0];
        assert_eq!((own.connection, own.tension), (id, None));
        let want = 2000.0 * state.factor;
        assert!((own.force / want - 1.0).abs() < 0.01, "{own:?} for {want}");
        assert!((own.area / AREA - 1.0).abs() < 0.02, "{own:?}");
    }
    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Nonlinear Static.1");
    assert_eq!(ws.list_rows("f_ana_state_joints").len(), 1);
    ws.cancel();
}

/// The same load on a bar that is drawn as it is under it. The moment is
/// `P (L - s)` on the straight bar, so without load it has the slope
/// `s - s^2 / 2` in lengths of the bar, against the load: its end is
/// 0.3239 across and 0.0656 along from the drawn one.
#[test]
fn the_shape_before_the_load_goes_into_the_part() {
    let mut ws = analysis_of(Made::OneBody);
    let [young, _] = steel(&ws);
    let inertia = 20.0 * 10.0_f64.powi(3) / 12.0;
    clamp(&mut ws);
    push_down(&mut ws, young * inertia / LENGTH.powi(2));
    let v = solved(&mut ws, |ws| {
        ws.set_field("f_ana_yields", FieldValue::Bool(false));
        on(ws, "f_ana_large");
        on(ws, "f_ana_drawn_loaded");
        number(ws, "f_ana_drawn_within", 0.05);
    });
    let free = v.free.as_ref().unwrap();
    assert!(*free.misses.last().unwrap() <= 0.05, "{:?}", free.misses);
    let far = 0.3305 * LENGTH;
    let got = free.away.value;
    // The far edges of the end turn with it.
    assert!((got / far - 1.0).abs() < 0.04, "{got} for {far}");
    assert!((v.last().unwrap().displacement.value / got - 1.0).abs() < 0.01);
    let ana = ws.active_document().unwrap();
    assert!(ws.run("ana_against_warp"));
    ws.ok();
    accepted(&ws);
    ws.sync_products();
    assert_eq!(ws.error, None);
    let part = ws.documents().into_iter().find(|d| d.id != ana).unwrap().id;
    assert!(ws.activate_document(part));
    let mut all = ws.cx.doc.state.features.iter();
    let made = all.any(|f| matches!(f.kind, crate::doc::FeatureKind::Mesh(_)));
    assert!(made, "the shape stands in the part");
}

/// The bar of a material with the special law `law`.
fn with_law(ws: &mut Workspace, law: SpecialLaw) {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let mut own = crate::analysis_state::material(a, &a.studies[0], source)
        .unwrap()
        .into_owned();
    let mut data = own.full_data();
    data.special_law = Some(law);
    own.data = Some(Box::new(data));
    let a = ws.cx.doc.analysis_mut().unwrap();
    let first = a.studies[0].id;
    a.set_material(first, Some(own));
}

/// Cast iron bears 450 MPa pressed; ordinary metal of its strength pulled
/// would give way at 150.
#[test]
fn a_bar_of_cast_iron_is_pressed_beyond_its_strength_pulled() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, 400.0 * AREA);
    let mut law = SpecialLaw::new(LawKind::CastIron);
    law.curves
        .insert("pulled".into(), vec![[0.0, 150.0], [0.1, 150.0]]);
    law.curves
        .insert("pressed".into(), vec![[0.0, 450.0], [0.1, 450.0]]);
    with_law(&mut ws, law);
    let v = solved(&mut ws, |ws| number(ws, "f_ana_times", 1.5));
    // It gives way at 450 of the 600 MPa asked for.
    assert!(v.ended.is_some());
    assert!((v.reached - 1.125).abs() < 0.03, "{}", v.reached);
}

/// A static result says how far concrete is from breaking, and the chance
/// that glass does.
#[test]
fn a_static_result_judges_concrete_and_glass() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, 10.0 * AREA);
    let id = ws.cx.doc.analysis().unwrap().studies[0].id;
    let judged = |ws: &mut Workspace, kind: LawKind, numbers: &[(&str, f64)]| {
        let mut law = SpecialLaw::new(kind);
        for (key, v) in numbers {
            law.numbers.insert((*key).to_owned(), LawNumber::One(*v));
        }
        with_law(ws, law);
        assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
        assert!(ws.compute_studies(Some(id)));
        ws.ok();
        assert_eq!(ws.error, None);
        let a = ws.cx.doc.analysis().unwrap();
        let solution = a.study(id).unwrap().solution.as_ref().unwrap();
        solution.notes.join("; ")
    };
    let concrete = [("pull", 3.0), ("push", 30.0), ("energy", 0.1)];
    let said = judged(&mut ws, LawKind::Concrete, &concrete);
    assert!(said.contains("times as large"), "{said}");
    let glass = [
        ("strength", 70.0),
        ("area", 1e4),
        ("seconds", 60.0),
        ("scatter", 7.0),
        ("tires", 16.0),
    ];
    let said = judged(&mut ws, LawKind::Glass, &glass);
    assert!(said.contains("with a chance of"), "{said}");
}
