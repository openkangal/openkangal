// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies of heat in the window against what is known
//! (docs/design/study-kinds.md, "Temperatures"): a wall between a hot side
//! and moving air, how fast warmth goes through it, and the stress of a
//! warm bar that cannot grow.

use crate::analysis::{HeatPass, HeatValues, StudyKind};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::Status;
use crate::bars::{analysis_of, Made, LENGTH};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::material::Material;
use crate::static_case_tests::{accepted, solve};
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::DVec3;
use std::f64::consts::PI;

/// The two ends of the bar.
pub(super) const ENDS: [(DVec3, DVec3); 2] = [
    (DVec3::new(0.0, 10.0, 5.0), DVec3::new(-1.0, 0.0, 0.0)),
    (DVec3::new(LENGTH, 10.0, 5.0), DVec3::X),
];
/// m².
pub(super) const SECTION: f64 = 0.02 * 0.01;

/// The material of the only case there is so far.
pub(super) fn material(ws: &Workspace) -> Material {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let own = if crate::analysis_bodies::is_structure(a) {
        let body = &a.bodies[0];
        crate::analysis_bodies::material_of_body(a, &a.studies[0], source, body)
    } else {
        crate::analysis_state::material(a, &a.studies[0], source)
    };
    own.unwrap().into_owned()
}

/// A load of heat on one end of the bar with these values.
pub(super) fn put(ws: &mut Workspace, command: &str, end: usize, values: &[(&str, f64)]) {
    assert!(ws.run(command), "{command}");
    click_at(ws, ENDS[end].0, ENDS[end].1);
    for (key, value) in values {
        ws.set_field(key, FieldValue::Number(*value));
    }
    ws.ok();
    accepted(ws);
}

pub(super) fn case(ws: &mut Workspace, command: &str, values: &[(&str, f64)]) {
    assert!(begin_study(ws, command), "{command}");
    for (key, value) in values {
        ws.set_field(key, FieldValue::Number(*value));
    }
    ws.ok();
    accepted(ws);
}

pub(super) fn compute(ws: &mut Workspace) -> HeatValues {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    solution.as_heat().unwrap().clone()
}

/// How warm the far side of the wall is, °C, when it gives off `taken` W/m²
/// at a temperature: as much as goes through, the conductivity summed over
/// the temperatures.
pub(super) fn far_side(m: &Material, hot: f64, around: f64, taken: impl Fn(f64) -> f64) -> f64 {
    let data = m.full_data();
    let conductivity = |c: f64| data.conductivity_at(c + ZERO_CELSIUS).unwrap()[0];
    let through = |cold: f64| {
        let step = (hot - cold) / 200.0;
        let middles = (0..200).map(|i| conductivity(cold + (f64::from(i) + 0.5) * step));
        middles.sum::<f64>() * step / (LENGTH / 1000.0)
    };
    let (mut low, mut high) = (around, hot);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if through(middle) > taken(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// Of one body, and of two that touch: the same wall.
#[test]
fn a_wall_between_a_hot_side_and_air() {
    let (hot, around, film) = (100.0, 20.0, 500.0);
    for made in [Made::OneBody, Made::TwoBodies] {
        let mut ws = analysis_of(made);
        // Nothing takes heat yet, and the button says so.
        assert!(ws.disabled_reason("ana_convection").is_some());
        case(&mut ws, "ana_case_heat", &[]);
        assert_eq!(ws.disabled_reason("ana_convection"), None);
        put(
            &mut ws,
            "ana_fixed_temperature",
            0,
            &[("f_ana_degrees", hot + ZERO_CELSIUS)],
        );
        let air = [
            ("f_ana_film", film),
            ("f_ana_around", around + ZERO_CELSIUS),
        ];
        put(&mut ws, "ana_convection", 1, &air);
        let v = compute(&mut ws);
        let cold = far_side(&material(&ws), hot, around, |t| film * (t - around));
        assert!((v.highest - hot).abs() < 1e-6, "{}", v.highest);
        assert!((v.lowest - cold).abs() < 0.05, "{} for {cold}", v.lowest);
        let heat = film * SECTION * (cold - around);
        assert!(
            (v.quality.into / heat - 1.0).abs() < 2e-3,
            "{} for {heat}",
            v.quality.into
        );
        assert!(v.quality.balance_error < 1e-6);
        assert_eq!(v.flows.len(), 2);
        assert!((v.flows[0].heat + v.flows[1].heat).abs() < 1e-4 * heat);
        // Results shows temperatures and no displacement.
        assert!(ws.run("ana_results"));
        if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
            choose(&mut ws, "f_ana_cases", "Steady Heat.1");
        }
        assert!(!ws.field_text("f_ana_highest").is_empty());
        assert_eq!(ws.list_rows("f_ana_heat_flows").len(), 2);
        assert!(ws.preview.is_some());
        ws.cancel();
    }
}

/// One end jumps by 10 K, the other lets nothing through. After a while the
/// far end follows `4 / pi exp(-pi² a t / (4 L²))`.
#[test]
fn warmth_goes_through_a_bar_in_time() {
    let mut ws = analysis_of(Made::OneBody);
    let m = material(&ws);
    let data = m.full_data();
    let middle = ZERO_CELSIUS + 25.0;
    // mm²/s.
    let spread = data.conductivity_at(middle).unwrap()[0]
        / (m.density_per_mm3() * data.heat_capacity_at(middle).unwrap());
    let time = 0.5 * LENGTH * LENGTH / spread;
    let run = [("f_ana_time_end", time), ("f_ana_time_accuracy", 0.01)];
    case(&mut ws, "ana_case_heat_time", &run);
    put(
        &mut ws,
        "ana_fixed_temperature",
        0,
        &[("f_ana_degrees", 30.0 + ZERO_CELSIUS)],
    );
    let v = compute(&mut ws);
    let left = 4.0 / PI * (-PI * PI * 0.5 / 4.0).exp();
    let last = v.moments.last().unwrap();
    assert!((last.time / time - 1.0).abs() < 1e-9);
    let want = 30.0 - 10.0 * left;
    assert!(
        (last.lowest - want).abs() < 0.05,
        "{} for {want}",
        last.lowest
    );
    // Each moment kept is a step that can be played.
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(id).unwrap();
    assert!(matches!(study.kind, StudyKind::HeatOverTime(_)));
    let times = study.number("highest_over_time").unwrap();
    assert_eq!(times.len(), v.moments.len());
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let now = crate::analysis_state::stamp(a, study, source);
    let fields = ws.cx.analysis.fields(id, &now).unwrap();
    assert_eq!(fields.steps.len(), v.moments.len());
}

/// A bar that cannot grow along itself, with the temperatures of a heat case
/// in its static case; both ends are 70 °C when the heat case is `warm`, else
/// it has nothing that heats it.
pub(super) fn bar_that_cannot_grow(made: Made, warm: bool) -> Workspace {
    held_bar(made, warm, false)
}

/// The same; `by_place`: its stiffness and strength follow the temperature.
fn held_bar(made: Made, warm: bool, by_place: bool) -> Workspace {
    let mut ws = analysis_of(made);
    case(&mut ws, "ana_case_heat", &[]);
    for end in (0..2).filter(|_| warm) {
        put(
            &mut ws,
            "ana_fixed_temperature",
            end,
            &[("f_ana_degrees", 70.0 + ZERO_CELSIUS)],
        );
    }
    assert!(ws.run("ana_study_from"));
    choose(&mut ws, "f_ana_study_from", "Static");
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_case_static"));
    if by_place {
        ws.set_field("f_ana_by_place", FieldValue::Bool(true));
    }
    ws.ok();
    accepted(&ws);
    for (at, out) in ENDS {
        assert!(ws.run("ana_slider"));
        click_at(&mut ws, at, out);
        ws.ok();
        accepted(&ws);
    }
    // Held across, but free to grow there.
    assert!(ws.run("ana_slider"));
    click_at(&mut ws, DVec3::new(20.0, 0.0, 5.0), -DVec3::Y);
    click_at(&mut ws, DVec3::new(20.0, 10.0, 0.0), -DVec3::Z);
    ws.ok();
    accepted(&ws);
    ws
}

/// Its stress: `E` times the strain it wants to take.
pub(super) fn stress_of_warmth(ws: &Workspace) -> f64 {
    let m = material(ws);
    let kelvin = |c: f64| c + ZERO_CELSIUS;
    let data = m.full_data();
    let strain = data.thermal_strain_at(kelvin(70.0), kelvin(20.0)).unwrap()[0];
    m.young_modulus * strain
}

/// The static case is made from the heat case, and one Compute makes both.
#[test]
fn a_warm_bar_that_cannot_grow_is_pressed() {
    for made in [Made::OneBody, Made::TwoBodies] {
        let mut ws = bar_that_cannot_grow(made, true);
        assert!(ws.analysis_status().unwrap().waits());
        let v = solve(&mut ws);
        let want = stress_of_warmth(&ws);
        assert!(
            (v.max_von_mises / want - 1.0).abs() < 0.005,
            "{} for {want}",
            v.max_von_mises
        );
    }
}

/// With its stiffness and strength at 70 degrees the bar is pressed by that
/// stiffness, and its safety is told from that strength. Nothing doubts the
/// temperature its material is taken at any more.
#[test]
fn a_warm_bar_has_the_stiffness_and_strength_of_its_temperature() {
    use crate::analysis_state::{material_warnings, Warning};
    for made in [Made::OneBody, Made::TwoBodies] {
        let mut ws = held_bar(made, true, true);
        let v = solve(&mut ws);
        let m = material(&ws);
        let data = m.full_data();
        let [free, warm] = [20.0, 70.0].map(|c| c + ZERO_CELSIUS);
        let strain = data.thermal_strain_at(warm, free).unwrap()[0];
        let want = data.basic_at(warm).young * strain;
        assert!(
            (v.max_von_mises / want - 1.0).abs() < 0.005,
            "{} for {want}",
            v.max_von_mises
        );
        let factor = data.yield_strength_at(warm).unwrap() / v.max_von_mises;
        let told = v.safety.unwrap();
        assert!((told / factor - 1.0).abs() < 1e-3, "{told} for {factor}");

        let a = ws.cx.doc.analysis().unwrap();
        let source = ws.cx.analysis.source.as_ref().unwrap();
        let study = a.study(ws.current_study().unwrap()).unwrap();
        let doubts = material_warnings(a, study, source);
        let one = |w: &Warning| matches!(w, Warning::OneTemperature(_));
        assert!(!doubts.iter().any(one));
    }
}

fn conductivity(m: &Material, celsius: f64) -> f64 {
    m.full_data()
        .conductivity_at(celsius + ZERO_CELSIUS)
        .unwrap()[0]
}

/// One end gives off heat to cold surroundings: `e s (T⁴ - Tu⁴)`.
#[test]
fn a_hot_wall_radiates() {
    const STEFAN: f64 = 5.670_374e-8;
    let (hot, around, emissivity) = (400.0, 20.0, 0.8);
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    let to = [("f_ana_degrees", hot + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &to);
    let sees = [
        ("f_ana_emissivity", emissivity),
        ("f_ana_around", around + ZERO_CELSIUS),
    ];
    put(&mut ws, "ana_radiation", 1, &sees);
    let v = compute(&mut ws);
    let fourth = |celsius: f64| (celsius + ZERO_CELSIUS).powi(4);
    let given = |t: f64| emissivity * STEFAN * (fourth(t) - fourth(around));
    let cold = far_side(&material(&ws), hot, around, given);
    assert!((v.lowest - cold).abs() < 0.05, "{} for {cold}", v.lowest);
    let heat = given(cold) * SECTION;
    assert!((v.quality.into / heat - 1.0).abs() < 2e-3);
}

/// Heat put in at one end falls off evenly to the other: `Q L / (k A)`.
/// Made inside, it only has half the way on the average.
#[test]
fn heat_put_in_and_heat_made_inside() {
    let heat = 1.0;
    for (command, row, share) in [
        ("ana_heat_flow", "f_ana_heat_flow", 1.0),
        ("ana_heat_source", "f_ana_heat_made", 0.5),
    ] {
        let mut ws = analysis_of(Made::OneBody);
        case(&mut ws, "ana_case_heat", &[]);
        let to = [("f_ana_degrees", 20.0 + ZERO_CELSIUS)];
        put(&mut ws, "ana_fixed_temperature", 0, &to);
        assert!(ws.run(command));
        if share == 1.0 {
            click_at(&mut ws, ENDS[1].0, ENDS[1].1);
        }
        ws.set_field(row, FieldValue::Number(heat));
        ws.ok();
        accepted(&ws);
        let v = compute(&mut ws);
        let rise = share * heat * (LENGTH / 1000.0) / SECTION;
        // Its conductivity in the middle of the range it has.
        let rise = rise / conductivity(&material(&ws), 0.5 * (v.lowest + v.highest));
        let got = v.highest - v.lowest;
        assert!(
            (got / rise - 1.0).abs() < 5e-3,
            "{command}: {got} for {rise}"
        );
        assert!((v.quality.into - heat).abs() < 1e-6 * heat);
    }
}

/// Two halves that pass heat badly: the temperature jumps by `Q / (h A)`
/// between them.
#[test]
fn heat_through_a_poor_contact() {
    let (heat, film) = (0.5, 1000.0);
    let mut ws = analysis_of(Made::TwoBodies);
    case(&mut ws, "ana_case_heat", &[]);
    let to = [("f_ana_degrees", 20.0 + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &to);
    put(&mut ws, "ana_heat_flow", 1, &[("f_ana_heat_flow", heat)]);
    let perfect = compute(&mut ws);
    let c = ws.cx.doc.analysis().unwrap().connections[0].id;
    let study = ws.current_study();
    ws.click_empty();
    ws.click(crate::analysis::item(c), false);
    assert!(ws.run("ana_edit"));
    let options = HeatPass::KEYS;
    ws.set_field(
        "f_ana_heat_pass",
        FieldValue::Choice {
            options,
            selected: 1,
        },
    );
    ws.set_field("f_ana_conductance", FieldValue::Number(film));
    ws.ok();
    accepted(&ws);
    assert_eq!(ws.current_study(), study);
    // The temperatures no longer hold.
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
    let poor = compute(&mut ws);
    let jump = heat / (film * SECTION);
    let got = poor.highest - perfect.highest;
    assert!((got / jump - 1.0).abs() < 5e-3, "{got} for {jump}");
}
