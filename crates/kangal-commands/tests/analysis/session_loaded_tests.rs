// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies about a loaded part against what is known
//! (docs/design/study-kinds.md, "Under load"): the buckling factor of a
//! column, and how pressure along it lowers its frequency.

use crate::analysis::{BucklingValues, ItemId};
use crate::analysis_state::{Missing, Status};
use crate::bars::{analysis_of, clamp, press, push_down, Made, LENGTH};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve};
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use std::f64::consts::PI;

/// The force at which the bar buckles over its thin side, clamped at one
/// end (L. Euler): 20 by 10 in steel, N.
fn euler() -> f64 {
    let inertia = 20.0 * 10.0_f64.powi(3) / 12.0;
    PI * PI * 210_000.0 * inertia / (2.0 * LENGTH).powi(2)
}

/// The same from how far a force across bends the bar: the clamp and the
/// mesh count in both. `P = pi² E I / (4 L²)` with `E I = F L³ / (3 d)`.
fn from_stiffness(made: Made) -> f64 {
    let force = 100.0;
    let mut ws = analysis_of(made);
    clamp(&mut ws);
    push_down(&mut ws, force);
    PI * PI / 12.0 * force * LENGTH / solve(&mut ws).max_displacement
}

/// Compute of the current study and what goes into it.
fn compute(ws: &mut Workspace) -> ItemId {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    ws.current_study().unwrap()
}

fn buckling_of(ws: &mut Workspace) -> BucklingValues {
    let id = compute(ws);
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    solution.as_buckling().unwrap().clone()
}

fn column(made: Made, force: f64) -> Workspace {
    let mut ws = analysis_of(made);
    clamp(&mut ws);
    press(&mut ws, force);
    ws
}

/// Of one body, and of two that are joined: the same column.
#[test]
fn a_column_buckles_at_the_load_of_euler() {
    for made in [Made::OneBody, Made::TwoBodies] {
        let stiff = from_stiffness(made);
        let mut ws = column(made, 1000.0);
        assert!(begin_study(&mut ws, "ana_case_buckling"));
        // The only static case is chosen by itself.
        ws.ok();
        accepted(&ws);
        // One Compute makes the static case too.
        assert!(ws.analysis_status().unwrap().waits());
        let v = buckling_of(&mut ws);
        let first = v.first().unwrap();
        let ratio = 1000.0 * first / euler();
        assert!((ratio - 1.0).abs() < 0.01, "{ratio}");
        let ratio = 1000.0 * first / stiff;
        assert!((ratio - 1.0).abs() < 0.005, "{ratio}");
        // The other way round it is twice as thick: four times as strong.
        let second = v.factors[1].factor / first;
        assert!((3.6..4.05).contains(&second), "{second}");
        assert!(v.complete && v.factors.iter().all(|f| f.remainder < 1e-4));
        // Results says so and shows the shape.
        assert!(ws.run("ana_results"));
        if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
            choose(&mut ws, "f_ana_cases", "Buckling.1");
        }
        assert_eq!(ws.list_rows("f_ana_mode").len(), 3);
        let shown: f64 = ws.field_text("f_ana_first_factor").parse().unwrap();
        assert!((shown / first - 1.0).abs() < 0.01, "{shown} for {first}");
        assert!(ws.preview.is_some());
        ws.cancel();
    }
}

/// Without a static case it says what is missing.
#[test]
fn a_buckling_case_needs_a_static_case() {
    let mut ws = column(Made::OneBody, 1000.0);
    assert!(begin_study(&mut ws, "ana_case_buckling"));
    choose(&mut ws, "f_ana_feed_loaded", "Nothing");
    ws.ok();
    accepted(&ws);
    let Some(Status::Incomplete(missing)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(matches!(missing[..], [Missing::Feed("ana_missing_loaded")]));
}

/// The square of the lowest frequency falls in a straight line with the
/// pressure, to zero at the load of Euler.
#[test]
fn pressure_along_a_column_lowers_its_frequency() {
    let part = 0.5;
    let mut ws = column(Made::OneBody, part * euler());
    let first = |ws: &Workspace, id| {
        let a = ws.cx.doc.analysis().unwrap();
        let solution = a.study(id).unwrap().solution.as_ref().unwrap();
        solution.as_frequency().unwrap().modes[0].frequency
    };
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.ok();
    accepted(&ws);
    let free = compute(&mut ws);
    let free = first(&ws, free);
    let row = crate::static_case_tests::tree_row(&ws, "Static.1").item;
    ws.click(row.unwrap(), false);
    // From the static case: its restraints and the link come by themselves.
    assert!(ws.run("ana_study_from"));
    choose(&mut ws, "f_ana_study_from", "Natural Frequencies");
    ws.ok();
    assert_eq!(ws.active_id(), Some("ana_case_frequency"));
    ws.ok();
    accepted(&ws);
    let pressed = compute(&mut ws);
    let pressed = first(&ws, pressed);
    let ratio = (pressed / free).powi(2);
    assert!((ratio - (1.0 - part)).abs() < 0.03, "{ratio}");
}

/// A bar clamped at one end and guided at the other cannot grow: its heat
/// alone buckles it when the strain is that of Euler, `pi² I / (A L²)`.
/// Warm at one end only, half as much of it.
#[test]
fn a_warm_bar_that_cannot_grow_buckles() {
    use crate::analysis_sensors::ZERO_CELSIUS;
    use crate::bolted_joint::click_at;
    use glam::DVec3;
    let ends = [
        (DVec3::new(0.0, 10.0, 5.0), -DVec3::X),
        (DVec3::new(LENGTH, 10.0, 5.0), DVec3::X),
    ];
    let factor = |made: Made, far: f64| {
        let mut ws = analysis_of(made);
        assert!(begin_study(&mut ws, "ana_case_heat"));
        ws.ok();
        accepted(&ws);
        for ((at, out), celsius) in ends.into_iter().zip([70.0, far]) {
            assert!(ws.run("ana_fixed_temperature"));
            click_at(&mut ws, at, out);
            ws.set_field("f_ana_degrees", FieldValue::Number(celsius + ZERO_CELSIUS));
            ws.ok();
            accepted(&ws);
        }
        assert!(ws.run("ana_study_from"));
        choose(&mut ws, "f_ana_study_from", "Static");
        ws.ok();
        ws.ok();
        accepted(&ws);
        clamp(&mut ws);
        assert!(ws.run("ana_slider"));
        click_at(&mut ws, ends[1].0, ends[1].1);
        ws.ok();
        accepted(&ws);
        assert!(ws.run("ana_study_from"));
        choose(&mut ws, "f_ana_study_from", "Buckling");
        ws.ok();
        assert_eq!(ws.active_id(), Some("ana_case_buckling"));
        ws.ok();
        accepted(&ws);
        // One Compute makes all three.
        let v = buckling_of(&mut ws);
        let a = ws.cx.doc.analysis().unwrap();
        let source = ws.cx.analysis.source.as_ref().unwrap();
        let own = if crate::analysis_bodies::is_structure(a) {
            let body = &a.bodies[0];
            crate::analysis_bodies::material_of_body(a, &a.studies[0], source, body)
        } else {
            crate::analysis_state::material(a, &a.studies[0], source)
        };
        let own = own.unwrap().into_owned();
        let kelvin = |c: f64| c + ZERO_CELSIUS;
        let strain = own
            .full_data()
            .thermal_strain_at(kelvin(70.0), kelvin(20.0));
        v.first().unwrap() * strain.unwrap()[0]
    };
    let euler = PI * PI * 10.0 * 10.0 / 12.0 / (LENGTH * LENGTH);
    let even = factor(Made::OneBody, 70.0);
    // The shear of so short a bar takes 2 % away.
    let ratio = even / euler;
    assert!((0.96..1.0).contains(&ratio), "{ratio}");
    for made in [Made::OneBody, Made::TwoBodies] {
        let half = factor(made, 20.0) / even;
        assert!((half - 2.0).abs() < 0.04, "{half}");
    }
}

/// Between two walls the warm bar is pressed until it buckles: the static
/// case brings the temperatures of its heat case along. The strain at which
/// it happens is `4 pi² I / (A L²)`, less what the shear takes.
#[test]
fn a_warm_column_between_walls_buckles() {
    use crate::analysis_sensors::ZERO_CELSIUS;
    use crate::heat_tests::{case, material, put};
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    let warm = [("f_ana_degrees", 70.0 + ZERO_CELSIUS)];
    for end in 0..2 {
        put(&mut ws, "ana_fixed_temperature", end, &warm);
    }
    assert!(ws.run("ana_study_from"));
    choose(&mut ws, "f_ana_study_from", "Static");
    ws.ok();
    ws.ok();
    accepted(&ws);
    for end in 0..2 {
        put(&mut ws, "ana_clamp", end, &[]);
    }
    assert!(begin_study(&mut ws, "ana_case_buckling"));
    // The first static case is the empty one every analysis begins with.
    choose(&mut ws, "f_ana_feed_loaded", "Static.2");
    ws.ok();
    accepted(&ws);
    let first = buckling_of(&mut ws).first().unwrap();
    let own = material(&ws).full_data();
    let [hot, room] = [70.0, 20.0].map(|c| c + ZERO_CELSIUS);
    let strain = own.thermal_strain_at(hot, room).unwrap()[0];
    let slender = 4.0 * PI * PI * 10.0 * 10.0 / 12.0 / (LENGTH * LENGTH);
    // So short a column gives way in shear too: `E / (k G)` with k = 5/6 and
    // Poisson's ratio 0.3, 7 % of the load.
    let want = slender / (1.0 + slender * 2.0 * 1.3 * 6.0 / 5.0);
    let ratio = first * strain / want;
    // 0.97: the ends are held sideways as well, so near them the bar can only
    // swell along itself and pushes harder than `E A alpha dT`.
    assert!((0.95..1.0).contains(&ratio), "{ratio}");
}
