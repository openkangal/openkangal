// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameter Study (docs/design/parameter-study.md) as a user works: a steel
//! bar held at one end and pushed down at the other. The height of its pad
//! is found by name and varied; the displacements are held against
//! F L^3 / (3 E I), whose I grows with the third power of the height. Then
//! the height for a displacement is looked for, a design that cannot be made
//! says why, and a row is given to the model and taken back.

use super::bars::{analysis_of, choose_row, clamp, push_down, Made, LENGTH};
use super::static_case_tests::accepted;
use crate::analysis::{DesignOutcome, DesignResult, ParameterStudy};
use crate::command::FieldValue;
use crate::workspace::Workspace;

const FORCE: f64 = 100.0;
const WIDTH: f64 = 20.0;

/// The bar with its load, and Parameter Study open on the height of the pad.
pub(super) fn opened() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    assert!(ws.run("ana_vary"));
    let all = ws.list_rows("f_ana_vary_offered").len();
    assert!(all > 1, "the sketch and the pad have parameters");
    let height = height_row(&ws);
    choose_row(&mut ws, "f_ana_vary_offered", height);
    ws
}

/// The row of the parameter that is 10 mm: the height of the pad.
fn height_row(ws: &Workspace) -> usize {
    let rows = ws.list_rows("f_ana_vary_offered");
    let texts: Vec<String> = rows.into_iter().filter_map(|r| r.text).collect();
    let row = texts
        .iter()
        .position(|t| t.contains("Pad") && t.contains("10"));
    row.unwrap_or_else(|| panic!("{texts:?}"))
}

pub(super) fn set_values(ws: &mut Workspace, text: &str) {
    ws.set_field(
        "f_ana_vary_how",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    ws.set_field_text("f_ana_vary_list", text);
    assert_eq!(ws.error, None);
}

/// The result whose name begins with `name` is chosen, and has a largest
/// value.
pub(super) fn judged_at_most(ws: &mut Workspace, name: &str) {
    choose_named(ws, "f_ana_vary_results", name);
    ws.set_field(
        "f_ana_vary_side",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    assert_eq!(ws.error, None);
}

/// The row of list `key` that begins with `name` is clicked.
pub(super) fn choose_named(ws: &mut Workspace, key: &'static str, name: &str) {
    let rows = ws.list_rows(key).into_iter();
    let texts: Vec<String> = rows.filter_map(|r| r.text).collect();
    let row = texts.iter().position(|t| t.starts_with(name));
    let row = row.unwrap_or_else(|| panic!("no {name} in {texts:?}"));
    choose_row(ws, key, row);
}

pub(super) fn study(ws: &Workspace) -> ParameterStudy {
    let a = ws.cx.doc.analysis().expect("an analysis");
    a.parameter_studies[0].clone()
}

/// The displacement at the free end of a bar `height` high, mm: bending and
/// shear.
fn deflection(ws: &Workspace, height: f64) -> f64 {
    let source = ws.cx.analysis.source.as_ref().expect("the part");
    let a = ws.cx.doc.analysis().unwrap();
    let steel = crate::analysis_state::material(a, &a.studies[0], source).expect("steel");
    let (e, nu) = (steel.young_modulus, steel.poisson_ratio);
    let inertia = WIDTH * height.powi(3) / 12.0;
    let bending = FORCE * LENGTH.powi(3) / (3.0 * e * inertia);
    let shear = 1.2 * FORCE * LENGTH * 2.0 * (1.0 + nu) / (e * WIDTH * height);
    bending + shear
}

#[test]
fn a_thickness_is_varied_and_the_design_stays() {
    let mut ws = opened();
    set_values(&mut ws, "8; 10; 12; -4");
    ws.press("f_ana_vary_compute");
    assert_eq!(ws.error, None);
    let made = study(&ws);
    let rows = &made.outcome.as_ref().expect("a table").rows;
    assert_eq!(rows.len(), 4);
    // The one that makes no solid says why; the others were computed.
    assert_eq!(rows[0].values, [-4.0]);
    let DesignOutcome::Failed(why) = &rows[0].outcome else {
        panic!("{:?}", rows[0]);
    };
    assert!(why.len() > 5, "{why}");
    let mut masses = Vec::new();
    for row in &rows[1..] {
        let found = row.worst(&DesignResult::Displacement).expect("solved");
        let theory = deflection(&ws, row.values[0]);
        let off = (found - theory).abs() / theory;
        println!("{:?}: {found} mm, theory {theory} mm", row.values);
        assert!(off < 0.03, "{:?}: {found} and {theory}", row.values);
        assert!(row.worst(&DesignResult::VonMises).is_some());
        assert!(row.worst(&DesignResult::Safety).is_some());
        masses.push(row.worst(&DesignResult::Mass).expect("weighed"));
    }
    assert!((masses[2] / masses[0] - 1.5).abs() < 1e-6, "{masses:?}");
    // The design is as it was; the chart has a line of three designs.
    let source = ws.cx.analysis.source.clone().unwrap();
    let varied = &made.varied[0];
    let now = || source.value_now(&varied.document, &varied.parameter);
    assert_eq!(now(), Some(10.0));
    let chart = ws.chart("f_ana_vary_chart");
    assert_eq!(chart.series[0].points.len(), 3);

    // The last row goes to the model; the table still holds, and undo takes
    // the change back.
    choose_row(&mut ws, "f_ana_vary_table", 3);
    ws.press("f_ana_vary_apply");
    ws.sync_products();
    assert_eq!(ws.error, None);
    let value = |ws: &Workspace| {
        let source = ws.cx.analysis.source.as_ref().unwrap();
        source.value_now(&varied.document, &varied.parameter)
    };
    assert_eq!(value(&ws), Some(12.0));
    assert!(ws.field_text("f_ana_vary_total").contains('4'));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(value(&ws), Some(10.0));
}

#[test]
fn the_height_for_a_displacement_is_found() {
    let mut ws = opened();
    set_values(&mut ws, "6; 14");
    judged_at_most(&mut ws, "Displacement");
    // What a bar 9 high does.
    let limit = deflection(&ws, 9.0);
    ws.set_field("f_ana_vary_limit", FieldValue::Number(limit));
    ws.press("f_ana_vary_search");
    assert_eq!(ws.error, None);
    let text = ws.field_text("f_ana_vary_found");
    let made = study(&ws);
    let rows = &made.outcome.as_ref().unwrap().rows;
    let keeps = |r: &&crate::analysis::DesignRow| {
        r.worst(&DesignResult::Displacement)
            .is_some_and(|d| d <= limit)
    };
    let thinnest = rows.iter().find(keeps).expect("one keeps it").values[0];
    println!("{text}; {} designs", rows.len());
    assert!((thinnest - 9.0).abs() < 0.1, "{thinnest}: {text}");
    assert!(rows.len() <= 9, "{} designs", rows.len());
}

/// The stiffness of a spring that holds the end of the bar up is varied; it
/// belongs to the analysis, and the part stays. The bar is of two bodies: an
/// analysis of a single one has no connections.
#[test]
fn a_number_of_a_connection_is_varied() {
    let mut ws = analysis_of(Made::TwoBodies);
    clamp(&mut ws);
    push_down(&mut ws, FORCE);
    assert!(ws.run("ana_connection"));
    assert_eq!(ws.error, None);
    super::bolted_joint::click_at(&mut ws, glam::DVec3::new(LENGTH, 10.0, 5.0), glam::DVec3::X);
    let options = crate::analysis::Behaviour::KEYS;
    ws.set_field(
        "f_ana_behaviour",
        FieldValue::Choice {
            options,
            selected: 6,
        },
    );
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_vary"));
    ws.set_field_text("f_ana_vary_find", "Stiffness Z");
    choose_row(&mut ws, "f_ana_vary_offered", 0);
    set_values(&mut ws, "100; 1000");
    ws.press("f_ana_vary_compute");
    assert_eq!(ws.error, None);
    let made = study(&ws);
    let rows = &made.outcome.as_ref().expect("a table").rows;
    let bar = FORCE / deflection(&ws, 10.0);
    for row in rows {
        let found = row.worst(&DesignResult::Displacement).expect("solved");
        // The bar and the spring share the load.
        let theory = FORCE / (bar + row.values[0]);
        let off = (found - theory).abs() / theory;
        println!("{:?}: {found} mm, theory {theory} mm", row.values);
        assert!(off < 0.03, "{:?}: {found} and {theory}", row.values);
    }
    let now = |ws: &Workspace| {
        let a = ws.cx.doc.analysis().unwrap();
        a.connection_number(&made.varied[0].parameter)
    };
    assert_eq!(now(&ws), Some(1000.0));
    choose_row(&mut ws, "f_ana_vary_table", 0);
    ws.press("f_ana_vary_apply");
    assert_eq!(ws.error, None);
    assert_eq!(now(&ws), Some(100.0));
}
