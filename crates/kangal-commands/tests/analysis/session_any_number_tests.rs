// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameter Study over loads, materials and dimensions together (docs/
//! design/parameter-study.md): a steel bar that stands on its end and is
//! pushed at its top, and oil through a bore, against their formulas.

use super::bolted_joint::{click_at, steel};
use super::parameter_study_tests::{choose_named, judged_at_most, set_values, study};
use super::static_case_tests::accepted;
use crate::analysis::{DesignOutcome, DesignResult, StudyNumber};
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::{begin_study, begin_with_static_case};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const LENGTH: f64 = 120.0;
const FORCE: f64 = 100.0;

/// A bar of 20 by 10 and 120 long, held below and pushed along Y at its top.
/// Its mesh has no size of its own.
pub(super) fn standing() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::new(20.0, 10.0)),
        LENGTH,
    );
    steel(&mut ws);
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(10.0, 5.0, 0.0), -DVec3::Z);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    click_at(&mut ws, DVec3::new(10.0, 5.0, LENGTH), DVec3::Z);
    ws.set_field("f_ana_force_y", FieldValue::Number(FORCE));
    ws.ok();
    accepted(&ws);
    ws
}

/// What has every word of `find` in its name is varied over `values`.
fn vary(ws: &mut Workspace, find: &str, values: &str) {
    ws.set_field_text("f_ana_vary_find", find);
    let rows = ws.list_rows("f_ana_vary_offered");
    assert!(!rows.is_empty(), "nothing is called {find}");
    super::bars::choose_row(ws, "f_ana_vary_offered", 0);
    set_values(ws, values);
}

fn number(ws: &Workspace, id: &str) -> DesignResult {
    let a = ws.cx.doc.analysis().unwrap();
    let study = ws.current_study().unwrap_or(a.studies[0].id);
    DesignResult::Number(StudyNumber {
        study,
        id: id.into(),
        place: 0,
    })
}

/// `F L^3 / (3 E I)` and the shear, over loads and lengths; the energy is
/// half the load times the way. All designs have one element size.
#[test]
fn a_bar_follows_its_formula_over_load_and_length() {
    let mut ws = standing();
    assert!(ws.run("ana_vary"));
    vary(&mut ws, "Force Y", "100; 200");
    vary(&mut ws, "Pad FirstLimit", "100; 140");
    ws.press("f_ana_vary_compute");
    assert_eq!(ws.error, None);
    let made = study(&ws);
    let table = made.outcome.as_ref().expect("a table");
    assert_eq!(table.rows.len(), 4);
    assert_eq!(table.sizes.len(), 1, "one size for all");
    assert!(ws.field_text("f_ana_vary_sizes").contains("mm"));
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let steel = crate::analysis_state::material(a, &a.studies[0], source).expect("steel");
    let (e, nu) = (steel.young_modulus, steel.poisson_ratio);
    let energy = number(&ws, "energy");
    for row in &table.rows {
        let [force, length] = row.values[..] else {
            panic!("{:?}", row.values);
        };
        let inertia = 20.0 * 10.0_f64.powi(3) / 12.0;
        let bending = force * length.powi(3) / (3.0 * e * inertia);
        let shear = 1.2 * force * length * 2.0 * (1.0 + nu) / (e * 200.0);
        let theory = bending + shear;
        let found = row.worst(&DesignResult::Displacement).expect("solved");
        println!("{:?}: {found} mm, theory {theory} mm", row.values);
        assert!((found / theory - 1.0).abs() < 0.04, "{found} for {theory}");
        let work = 0.5 * force * theory / 1e3;
        let stored = row.worst(&energy).expect("every number is kept");
        assert!((stored / work - 1.0).abs() < 0.05, "{stored} J for {work}");
    }
}

/// The lightest bar within a limit: refused ones say by how much, the best
/// one is chosen and computed once more on a finer mesh.
#[test]
fn the_best_material_within_a_limit_is_found_and_looked_at_closer() {
    let mut ws = standing();
    assert!(ws.run("ana_vary"));
    ws.set_field_text("f_ana_vary_find", "material");
    super::bars::choose_row(&mut ws, "f_ana_vary_offered", 0);
    ws.set_field_text("f_ana_vary_list", "Steel; Aluminium 6061-T6");
    assert_eq!(ws.error, None);
    judged_at_most(&mut ws, "Displacement");
    // Aluminium gives about three times as much as steel.
    let e = crate::material::builtin("Steel").unwrap().young_modulus;
    let of_steel = FORCE * LENGTH.powi(3) / (3.0 * e * 20.0 * 1000.0 / 12.0);
    ws.set_field("f_ana_vary_limit", FieldValue::Number(1.5 * of_steel));
    choose_named(&mut ws, "f_ana_vary_results", "Mass");
    ws.set_field(
        "f_ana_vary_better",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    ws.press("f_ana_vary_compute");
    assert_eq!(ws.error, None);
    let made = study(&ws);
    let rows = &made.outcome.as_ref().unwrap().rows;
    assert_eq!(rows.len(), 2);
    let a = ws.cx.doc.analysis().unwrap();
    // The lighter one gives too much.
    assert_eq!(a.places(&made), [Some(1), None]);
    assert_eq!(a.broken(&made, &rows[1]).len(), 1);
    ws.press("f_ana_vary_finer");
    assert_eq!(ws.error, None);
    let made = study(&ws);
    let row = &made.outcome.as_ref().unwrap().rows[0];
    let finer = row.finer.as_ref().expect("computed once more");
    let before = row.worst(&DesignResult::Displacement).unwrap();
    let after = finer.worst(&DesignResult::Displacement).unwrap();
    assert!((after / before - 1.0).abs() < 0.03, "{before} and {after}");
    assert_ne!(after, before, "another mesh");
}

/// An input that follows from another, and a result worked out: the
/// stiffness does not change with the load.
#[test]
fn formulas_stand_between_inputs_and_over_results() {
    let mut ws = standing();
    assert!(ws.run("ana_vary"));
    vary(&mut ws, "Force Y", "100; 200");
    let force = study_name(&ws, 0);
    let text = format!("Stiffness = `{force}` / Displacement");
    ws.set_field_text("f_ana_vary_worked_out", &text);
    assert_eq!(
        ws.error,
        None,
        "{}",
        ws.field_text("f_ana_vary_worked_out_why")
    );
    ws.press("f_ana_vary_compute");
    assert_eq!(ws.error, None);
    let made = study(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let rows = &made.outcome.as_ref().unwrap().rows;
    let of = |i: usize| {
        a.result_of(&made, &rows[i], &DesignResult::Formula(1))
            .unwrap()
    };
    assert!((of(0) / of(1) - 1.0).abs() < 1e-3, "{} {}", of(0), of(1));
}

/// The short name of varied number `at`, as the list has it.
fn study_name(ws: &Workspace, at: usize) -> String {
    let rows = ws.list_rows("f_ana_varied");
    let text = rows[at].text.clone().unwrap();
    text.split('\t').next().unwrap().to_owned()
}

/// Between two lengths of a bore the loss grows by `32 mu v dL / D^2`: what
/// the inlet costs is the same in both.
#[test]
fn the_loss_of_a_pipe_grows_with_its_length() {
    use super::flow_tests::{block, oil, put};
    const SPEED: f64 = 0.2;
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    put(&mut ws, "ana_inlet", 0, &[("f_ana_inlet_speed", SPEED)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let flow = ws.current_study().unwrap();
    assert!(ws.run("ana_vary"));
    vary(&mut ws, "Pad FirstLimit", "60; 90");
    let a = ws.cx.doc.analysis().unwrap();
    let others = a.studies.iter().enumerate().filter(|(_, s)| s.id != flow);
    let others: Vec<usize> = others.map(|(i, _)| i).collect();
    for row in others {
        super::bars::choose_row(&mut ws, "f_ana_vary_cases", row);
    }
    ws.press("f_ana_vary_compute");
    assert_eq!(ws.error, None);
    let made = study(&ws);
    let loss = DesignResult::Number(StudyNumber {
        study: flow,
        id: "pressure_loss".into(),
        place: 0,
    });
    let rows = &made.outcome.as_ref().unwrap().rows;
    for r in rows {
        assert!(matches!(r.outcome, DesignOutcome::Solved { .. }), "{r:?}");
    }
    let of = |i: usize| rows[i].worst(&loss).expect("a loss");
    let theory = 32.0 * 0.05 * SPEED * 0.030 / 0.01_f64.powi(2);
    let found = of(1) - of(0);
    println!("{found} Pa for {theory}");
    assert!((found / theory - 1.0).abs() < 0.1, "{found} for {theory}");
}

/// A macro sets a study up by names and reads what came out.
#[test]
fn a_macro_sets_a_study_up_and_reads_it() {
    let mut ws = standing();
    let text = r#"
        run("ana_vary");
        set("f_ana_vary_find", "Force Y");
        set("f_ana_vary_offered", rows("f_ana_vary_offered")[1][0]);
        set("f_ana_vary_how", "ana_vary_values");
        set("f_ana_vary_list", "100; 200");
        set("f_ana_vary_results", "Displacement");
        set("f_ana_vary_side", "ana_vary_at_most");
        set("f_ana_vary_limit", 0.0001);
        set("f_ana_vary_compute", true);
        let all = rows("f_ana_vary_table");
        print(len(all));
        set("f_ana_vary_table", 1);
        print(shown("f_ana_vary_why"));
        ok();
    "#;
    let mut run = kangal_macro::Run::new(&ws, "Study", text).expect("compiles");
    let end = run.advance(&mut ws, u64::MAX);
    assert_eq!(end, kangal_macro::Progress::Done);
    let printed: Vec<&str> = run.printed().iter().map(|p| p.1.as_str()).collect();
    assert_eq!(printed[0], "3", "the heads and two designs");
    assert!(printed[1].contains("Displacement"), "{printed:?}");
}
