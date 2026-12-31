// SPDX-License-Identifier: AGPL-3.0-or-later
//! The response cases (docs/design/response-cases.md) in the window: a steel
//! bar of 120 by 20 by 10 held at one end, against the formulas of a beam
//! and of one mass on a spring.

use crate::analysis::{ResponseValues, Restraint};
use crate::analysis_state::{Missing, Status};
use crate::bars::{analysis_of, clamp, push_down, Made, LENGTH};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::study_map::{Step, StepState};
use crate::workspace::Workspace;
use std::f64::consts::PI;

/// mm/s².
const G: f64 = 9806.65;
/// How far the end of a held beam goes in its first motion when its base is
/// shaken, over the way of one mass on a spring (L. Meirovitch).
const FIRST: f64 = 1.566;
/// The damping of a new case.
const DAMPING: f64 = 0.02;

/// 1 g for every motion. Beyond a table its end counts, so one to 20 000 Hz says the
/// same as a longer one; but the natural motions have to go to 1.5 times its end, and
/// those taken here go to about 50 000 Hz.
const FLAT: &str = "10 1; 20000 1";

/// The bar with its end held; a load of 100 N on the other in `loaded`.
fn held_bar(loaded: bool) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    if loaded {
        push_down(&mut ws, 100.0);
    }
    ws
}

fn number(ws: &mut Workspace, key: &'static str, value: f64) {
    ws.set_field(key, FieldValue::Number(value));
}

/// Row `row` of the choice `key`.
fn pick(ws: &mut Workspace, key: &'static str, row: usize) {
    let dialog = ws.dialog().unwrap();
    let field = dialog.iter().find(|f| f.key == key).expect("the choice");
    let FieldValue::Choice { options, .. } = field.value else {
        panic!("{key} is no choice");
    };
    let selected = row;
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// Opens the dialog of `command` with what holds and loads the static case.
fn begin(ws: &mut Workspace, command: &'static str) {
    assert!(begin_study(ws, command));
    // Else it stands on the study before, which may have no body and no mesh of its own.
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_base") {
        choose(ws, "f_ana_base", "Static.1");
    }
    choose(ws, "f_ana_copy", "Static.1");
}

fn solved(ws: &mut Workspace) -> ResponseValues {
    ws.ok();
    accepted(ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let v = solution.as_response().unwrap().clone();
    assert!(v.enough, "reach {}", v.reach);
    eprintln!(
        "first {:.2} Hz, moved {:.5e} mm, {:.4} MPa, {:.3} g, worst {:?}, taken {:.4}",
        v.frequencies[0],
        v.displacement.value,
        v.von_mises.value,
        v.acceleration.value,
        v.worst,
        v.taken
    );
    v
}

fn near(what: &str, got: f64, want: f64, part: f64) {
    assert!(
        (got / want - 1.0).abs() < part,
        "{what}: {got} for {want}, {:.2} % off",
        100.0 * (got / want - 1.0)
    );
}

/// Young's modulus (MPa) and density (t/mm³) of the bar.
fn steel(ws: &Workspace) -> [f64; 2] {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let m = crate::analysis_state::material(a, &a.studies[0], source).unwrap();
    [m.young_modulus, m.density * 1e-12]
}

/// (rad/s)² of the first motion, up and down: a bar 10 thick is softest
/// that way.
fn square(v: &ResponseValues) -> f64 {
    (2.0 * PI * v.frequencies[0]).powi(2)
}

/// By the full equations the same bar swings at its first natural frequency as
/// one mass whose spring loses `2 zeta`: `1 / (2 zeta)`; the motion found has
/// that damping.
#[test]
fn a_bar_by_the_full_equations() {
    let mut ws = held_bar(false);
    begin(&mut ws, "ana_case_harmonic");
    number(&mut ws, "f_ana_sweep_from", 400.0);
    number(&mut ws, "f_ana_sweep_to", 800.0);
    pick(&mut ws, "f_ana_worked_by", 1);
    // How many natural motions there are does not matter now.
    let rows = ws.dialog().unwrap();
    assert!(rows.iter().all(|f| f.key != "f_ana_shaken_modes"));
    let v = solved(&mut ws);
    assert!(v.full);
    let once = FIRST * G / square(&v);
    let peak = once / (2.0 * DAMPING);
    near("at its peak", v.displacement.value, peak, 0.02);
    near("felt", v.acceleration.value, FIRST / (2.0 * DAMPING), 0.02);
    near("where", v.worst.unwrap(), v.frequencies[0], 0.01);
    let own = v.damped.iter().find(|m| m.frequency > 0.0).unwrap();
    near("how often", own.frequency, v.frequencies[0], 1e-3);
    near("its damping", own.ratio(), DAMPING, 1e-2);
}

/// Far below the first natural frequency it bends as under its own weight,
/// `rho A g L⁴ / (8 E I)`; at it as one mass with damping, `1 / (2 zeta)`.
#[test]
fn a_bar_beside_a_machine() {
    let mut ws = held_bar(false);
    let [young, density] = steel(&ws);
    begin(&mut ws, "ana_case_harmonic");
    number(&mut ws, "f_ana_sweep_from", 1.0);
    number(&mut ws, "f_ana_sweep_to", 20.0);
    let slow = solved(&mut ws);
    let bent = 12.0 * density * G * LENGTH.powi(4) / (8.0 * young * 100.0);
    near("bent slowly", slow.displacement.value, bent, 0.02);
    near("its end at rest", slow.acceleration.value, 1.0, 0.01);
    let own = 0.1615 * 10.0 / LENGTH.powi(2) * (young / density).sqrt();
    near("first natural frequency", slow.frequencies[0], own, 0.02);

    begin(&mut ws, "ana_case_harmonic");
    number(&mut ws, "f_ana_sweep_from", 400.0);
    number(&mut ws, "f_ana_sweep_to", 800.0);
    let v = solved(&mut ws);
    let once = FIRST * G / square(&v);
    near(
        "at its peak",
        v.displacement.value,
        once / (2.0 * DAMPING),
        0.02,
    );
    near("felt", v.acceleration.value, FIRST / (2.0 * DAMPING), 0.02);
    near("where", v.worst.unwrap(), v.frequencies[0], 0.01);
    // Results shows the numbers, a picture and the curve.
    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Harmonic Response.2");
    assert!(ws.preview.is_some());
    assert!(ws.field_text("f_ana_max_acceleration").ends_with(" g"));
    assert!(!ws.field_text("f_shake_worst_at").is_empty());
    let rows = ws.dialog().unwrap();
    assert!(rows.iter().any(|f| f.key == "f_ana_response_chart"));
    ws.cancel();
}

/// Miles: `g rms = sqrt(pi / 2 f Q G)`.
#[test]
fn a_bar_on_a_rough_ride() {
    let mut ws = held_bar(false);
    begin(&mut ws, "ana_case_random");
    // Without its table it cannot be computed, and the map says where.
    ws.ok();
    accepted(&ws);
    let id = ws.current_study().unwrap();
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("a table is needed");
    };
    assert_eq!(missing, [Missing::Shaking]);
    let map = ws.study_map();
    let card = map.cards.iter().find(|c| c.id == id).unwrap();
    let step = card.steps.iter().find(|s| s.step == Step::Shaking);
    assert_eq!(step.unwrap().state, StepState::Missing);
    // Its row opens the dialog the table is typed in.
    assert!(ws.open_step(id, Step::Shaking));
    ws.set_field_text("f_ana_table_random", "20,5 0.01");
    assert_eq!(ws.error, Some("err_ana_table"));
    ws.set_field_text("f_ana_table_random", "20 0.01; 2000 0.01");
    assert_eq!(ws.error, None);
    let level = ws.field_text("f_shake_level");
    assert!(level.starts_with("4.4") && level.ends_with(" g"), "{level}");
    let v = solved(&mut ws);
    assert!(v.is_rms);
    let quality = 1.0 / (2.0 * DAMPING);
    let miles = (0.5 * PI * v.frequencies[0] * quality * 0.01).sqrt();
    near(
        "rms",
        v.displacement.value,
        FIRST * miles * G / square(&v),
        0.03,
    );
}

/// One motion moves by its value in the spectrum over the square of its
/// frequency; the second adds less than 0.1 %.
#[test]
fn a_bar_and_a_shock_spectrum() {
    let mut ws = held_bar(false);
    begin(&mut ws, "ana_case_shock");
    ws.set_field_text("f_ana_table_shock", "10 10; 20000 10");
    let v = solved(&mut ws);
    near(
        "moved",
        v.displacement.value,
        FIRST * 10.0 * G / square(&v),
        0.02,
    );
    assert_eq!(v.worst, None);
}

/// How many times as far as at rest the end of a held beam goes at most when
/// a load comes to it at once: the sum over its motions, of which each takes
/// `12 / x⁴` of the way at rest and swings with the square of `x` (x: the
/// roots of `cos x cosh x = -1`). One mass goes `1 + exp(-pi zeta)` = 1.94
/// times as far; the faster motions are on their way back by then: 1.90.
fn farthest_at_once() -> f64 {
    const ROOTS: [f64; 5] = [1.875_104, 4.694_091, 7.854_757, 10.995_541, 14.137_168];
    let slower = (1.0 - DAMPING * DAMPING).sqrt();
    let end = |turned: f64| {
        let part = |x: &f64| {
            let a = turned * (x / ROOTS[0]).powi(2);
            let (sin, cos) = (a * slower).sin_cos();
            let swing = (-DAMPING * a).exp() * (cos + DAMPING / slower * sin);
            12.0 / x.powi(4) * (1.0 - swing)
        };
        ROOTS.iter().map(part).sum::<f64>()
    };
    (0..6000)
        .map(|i| end(f64::from(i) * 1e-3))
        .fold(0.0, f64::max)
}

/// A load that comes at once moves the bar nearly twice as far as one that
/// comes slowly, `F L³ / (3 E I)`.
#[test]
fn a_load_that_comes_at_once() {
    let mut ws = held_bar(true);
    let [young, _] = steel(&ws);
    begin(&mut ws, "ana_case_motion");
    pick(&mut ws, "f_ana_shaken_by", 0);
    number(&mut ws, "f_ana_time_end", 0.01);
    let v = solved(&mut ws);
    let inertia = 20.0 * 10.0_f64.powi(3) / 12.0;
    let rest = 100.0 * LENGTH.powi(3) / (3.0 * young * inertia);
    let farthest = farthest_at_once() * rest;
    near("at once", v.displacement.value, farthest, 0.03);
    near(
        "half a swing later",
        v.worst.unwrap(),
        0.5 / v.frequencies[0],
        0.05,
    );
    // A pulse much longer than a swing moves it hardly further than at rest.
    begin(&mut ws, "ana_case_motion");
    pick(&mut ws, "f_ana_shaken_by", 0);
    pick(&mut ws, "f_shake_course", 1);
    number(&mut ws, "f_ana_pulse_size", 1.0);
    number(&mut ws, "f_ana_pulse_length", 0.05);
    number(&mut ws, "f_ana_time_end", 0.06);
    let v = solved(&mut ws);
    near("slowly", v.displacement.value, rest, 0.03);
    // The study keeps the pulse as its table.
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert!(study.curve.len() > 20 && study.loads.len() == 1);
    assert!(study.takes_restraint(&Restraint::Clamp));
}

/// Pulled along itself with nothing to hold it, far below its natural
/// frequencies: it goes as one mass, `F / (m w²)`, farthest at the slowest.
#[test]
fn a_free_bar_goes_with_its_load() {
    let mut ws = analysis_of(Made::OneBody);
    crate::bars::press(&mut ws, 100.0);
    let [_, density] = steel(&ws);
    begin(&mut ws, "ana_case_harmonic");
    pick(&mut ws, "f_ana_shaken_by", 0);
    number(&mut ws, "f_ana_sweep_from", 1.0);
    number(&mut ws, "f_ana_sweep_to", 20.0);
    let v = solved(&mut ws);
    assert_eq!(v.frequencies[..6], [0.0; 6]);
    assert!(v.frequencies[6] > 1000.0, "{:?}", v.frequencies);
    let push = 100.0 / (density * 200.0 * LENGTH);
    near("felt", v.acceleration.value, push / G, 0.01);
    near(
        "moved",
        v.displacement.value,
        push / (2.0 * PI).powi(2),
        0.01,
    );
    near("where", v.worst.unwrap(), 1.0, 0.01);
    // Half the force is left in the middle, all of it at the end.
    assert!(v.von_mises.value < 2.0, "{}", v.von_mises.value);
    // A base that is not there cannot shake it.
    let study = ws.current_study().unwrap();
    ws.open_step(study, Step::Shaking);
    pick(&mut ws, "f_ana_shaken_by", 1);
    ws.ok();
    accepted(&ws);
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("it needs a support");
    };
    assert_eq!(missing, [Missing::Restraint]);
}

/// Two loads of one size at one place: together twice as much as one of them,
/// each by itself the root of two times.
#[test]
fn loads_that_come_at_random_together_or_not() {
    let mut ws = held_bar(true);
    push_down(&mut ws, 100.0);
    let mut run = |link: f64| {
        begin(&mut ws, "ana_case_random");
        pick(&mut ws, "f_ana_shaken_by", 0);
        ws.set_field_text("f_ana_table_random_loads", "20 0.01; 2000 0.01");
        number(&mut ws, "f_ana_loads_link", link);
        solved(&mut ws).displacement.value
    };
    let (all, none, half) = (run(1.0), run(0.0), run(0.5));
    near("strangers", none, all / 2.0_f64.sqrt(), 1e-4);
    near("half", half, all * 0.75_f64.sqrt(), 1e-4);
}

/// Held at both ends: when one end alone moves slowly along the bar with 1 g,
/// it goes `g / w²` and the bar is pulled by all of it.
#[test]
fn one_support_moves_alone() {
    let mut ws = held_bar(false);
    assert!(ws.run("ana_clamp"));
    crate::bolted_joint::click_at(&mut ws, glam::DVec3::new(LENGTH, 10.0, 5.0), glam::DVec3::X);
    ws.ok();
    accepted(&ws);
    begin(&mut ws, "ana_case_harmonic");
    pick(&mut ws, "f_ana_shaken_by", 1);
    number(&mut ws, "f_ana_sweep_from", 10.0);
    number(&mut ws, "f_ana_sweep_to", 20.0);
    let whole = solved(&mut ws);
    let study = ws.current_study().unwrap();
    ws.open_step(study, Step::Shaking);
    assert_eq!(ws.list_rows("f_ana_support_moves").len(), 3);
    crate::bars::choose_row(&mut ws, "f_ana_support_moves", 2);
    let alone = solved(&mut ws);
    let way = G / (2.0 * PI * 10.0).powi(2);
    near("the end", alone.displacement.value, way, 0.01);
    let [young, _] = steel(&ws);
    let stress = young * way / LENGTH;
    assert!(alone.von_mises.value > 0.95 * stress && alone.von_mises.value < 3.0 * stress);
    assert!(
        whole.von_mises.value < 1e-2 * stress,
        "{:?}",
        whole.von_mises
    );
}

/// Bent in one piece, the bar loses what its material loses: at its natural
/// frequency it goes `1 / (2 zeta)` as far.
#[test]
fn a_bar_is_damped_by_its_material() {
    let mut ws = held_bar(false);
    crate::bars::change_material(&mut ws, |m| {
        m.damping = Some(kangal_matdata::Damping::LossFactor(
            kangal_matdata::Value::constant(0.08, kangal_matdata::Unit::One),
        ));
    });
    begin(&mut ws, "ana_case_harmonic");
    number(&mut ws, "f_ana_sweep_from", 400.0);
    number(&mut ws, "f_ana_sweep_to", 800.0);
    ws.set_field("f_ana_damping_by_material", FieldValue::Bool(true));
    let v = solved(&mut ws);
    let want = FIRST * G / square(&v) / (2.0 * 0.04);
    near("at its peak", v.displacement.value, want, 0.02);
}

/// All at the same time is never less than by squares; both are never less than
/// the first motion alone, whose spectrum is 1 g.
#[test]
fn the_motions_of_a_shock_add_up_by_the_chosen_rule() {
    let mut ws = held_bar(false);
    let mut found = Vec::new();
    for rule in 0..4 {
        begin(&mut ws, "ana_case_shock");
        ws.set_field_text("f_ana_table_shock", FLAT);
        pick(&mut ws, "f_ana_motions_sum", rule);
        found.push(solved(&mut ws));
    }
    let stress = |i: usize| found[i].von_mises.value;
    let first = FIRST * G / square(&found[0]);
    near("the first motion", found[1].displacement.value, first, 0.03);
    // Well apart: by nearness is by squares.
    near("by nearness", stress(0), stress(1), 0.01);
    near("within 10 %", stress(2), stress(1), 0.02);
    assert!(stress(3) > 1.05 * stress(1), "{} {}", stress(3), stress(1));
}

/// One motion alone is a narrow band: by hand the life of the place with the
/// largest stress is `N0 / (f (sqrt 2 s / S0)^m Γ(1 + m / 2))`.
#[test]
fn a_bar_lasts_so_long_under_a_random_vibration() {
    let mut ws = held_bar(false);
    crate::fatigue_tests::material(&mut ws, "Steel S355");
    begin(&mut ws, "ana_case_random");
    ws.set_field_text("f_ana_table_random", "400 2; 800 2");
    let v = solved(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_random_life"));
    number(&mut ws, "f_ana_random_hours", 2.0);
    pick(&mut ws, "f_ana_random_band", 1);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let crate::analysis::Values::Form(own) = &study.solution.as_ref().unwrap().values else {
        panic!("another kind of values");
    };
    let of = |id: &str| own.numbers[id][0];
    near("its stress", of("rms"), v.von_mises.value, 1e-6);
    near("its pace", of("pace"), v.frequencies[0], 0.02);
    let data = crate::material::builtin("Steel S355").unwrap().full_data();
    let curve = kangal_analysis::fatigue::SnCurve::of(&data, kangal_matdata::ROOM_TEMPERATURE);
    let points = curve.unwrap().points;
    // Straight between its points in logarithms; no damage below the last one.
    let cycles = |s: f64| {
        let next = points.iter().position(|p| p[1] <= s)?.max(1);
        let [[n1, s1], [n2, s2]] = [points[next - 1], points[next]];
        Some(n1 * (n2 / n1).powf((s / s1).ln() / (s2 / s1).ln()))
    };
    // The sum over the peaks, cycle by cycle.
    let share = |a: f64| (-a * a / 2.0).exp();
    let damage: f64 = (0..500)
        .map(|i| 0.01 * f64::from(i))
        .filter_map(|a| Some((share(a) - share(a + 0.01)) / cycles((a + 0.005) * of("rms"))?))
        .sum();
    let hours = 1.0 / (3600.0 * of("pace") * damage);
    near("its life", of("hours"), hours, 0.05);
    near("used", of("used"), 2.0 / of("hours"), 1e-6);
}

/// One support alone is all there is: whether it shakes as one or by itself,
/// the strain is the same, seen from outside or not.
#[test]
fn supports_that_know_all_of_each_other_shake_as_one() {
    let mut ws = held_bar(false);
    let mut found = Vec::new();
    for beside in [None, Some(1.0)] {
        begin(&mut ws, "ana_case_random");
        ws.set_field_text("f_ana_table_random", "400 2; 800 2");
        if let Some(common) = beside {
            pick(&mut ws, "f_ana_supports_beside", 1);
            number(&mut ws, "f_ana_supports_common", common);
        }
        found.push(solved(&mut ws));
    }
    // One support that goes its way carries the bar along without strain.
    near(
        "stress",
        found[1].von_mises.value,
        found[0].von_mises.value,
        1e-3,
    );
    assert!(found[1].displacement.value > found[0].displacement.value);
    let bent = found[0].brings[0];
    near(
        "the first motion brings it",
        bent[0],
        found[0].frequencies[0],
        1e-9,
    );
    near("nearly all of it", bent[1], 1.0, 0.03);
}

/// The supports of a shock that go their own ways need the way of the ground.
#[test]
fn a_shock_of_single_supports_asks_how_far_the_ground_goes() {
    let mut ws = held_bar(false);
    let mut found = Vec::new();
    for beside in [0, 3] {
        begin(&mut ws, "ana_case_shock");
        ws.set_field_text("f_ana_table_shock", FLAT);
        pick(&mut ws, "f_ana_supports_beside", beside);
        if beside > 0 {
            number(&mut ws, "f_ana_ground_moves", 5.0);
        }
        found.push(solved(&mut ws));
    }
    // A single support: the same strain, whichever way the ground goes.
    near(
        "stress",
        found[1].von_mises.value,
        found[0].von_mises.value,
        0.05,
    );
}

/// A bar that a run through the frequencies shakes: at its natural frequency
/// it feels about `f / r` times `60 z sqrt(pi / k)` cycles' worth.
#[test]
fn a_bar_lasts_so_many_runs_through_its_frequency() {
    let mut ws = held_bar(false);
    crate::fatigue_tests::material(&mut ws, "Steel S355");
    let mut hours = Vec::new();
    for rate in [1.0, 2.0] {
        begin(&mut ws, "ana_case_harmonic");
        number(&mut ws, "f_ana_sweep_to", 1200.0);
        number(&mut ws, "f_ana_sweep_from", 300.0);
        number(&mut ws, "f_ana_sweep_rate", rate);
        ws.set_field_text("f_ana_table_sweep", "300 50; 1200 50");
        solved(&mut ws);
        assert!(begin_study(&mut ws, "ana_case_random_life"));
        // It can do without this one, so it is chosen by hand: the run made last.
        let runs = ws.list_rows("f_ana_feed_swung_stress").len();
        crate::bars::choose_row(&mut ws, "f_ana_feed_swung_stress", runs - 1);
        ws.ok();
        accepted(&ws);
        assert!(ws.run("ana_compute"));
        ws.ok();
        assert_eq!(ws.error, None);
        assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
        let a = ws.cx.doc.analysis().unwrap();
        let study = a.study(ws.current_study().unwrap()).unwrap();
        let crate::analysis::Values::Form(own) = &study.solution.as_ref().unwrap().values else {
            panic!("another kind of values");
        };
        hours.push(own.numbers["used"][0]);
    }
    // Twice as fast is twice as many runs with half the cycles each.
    assert!(hours[0] > 0.0);
    near("the life used", hours[1], hours[0], 1e-6);
}
