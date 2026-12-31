// SPDX-License-Identifier: AGPL-3.0-or-later
//! False peaks and trust (docs/design/solution-quality.md, docs/design/
//! analysis-report.md) as a user works, on the clamped bar: its largest
//! stress lies at the border of the clamp; the one away from it is given
//! beside it; finer meshes are tried without touching the document; and the
//! report says what the strength behind the safety factor is worth.

use super::bars::{analysis_of, choose_row, clamp, push_down, Made};
use super::results_tests::report;
use super::static_case_tests::{accepted, solve};
use super::studies_tests::choose;
use crate::analysis::{FalseBy, Tried};
use crate::workspace::Workspace;
use kangal_matdata::{Quality, Unit, Value};

fn loaded() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    ws
}

/// 6 F L / (b h²) at the clamp, MPa.
const BY_HAND: f64 = 36.0;

#[test]
fn the_border_of_the_clamp_is_false_and_the_stress_away_from_it_is_given() {
    let mut ws = loaded();
    assert!(ws.run("ana_sensor"));
    choose(&mut ws, "f_ana_sensor", "Largest von Mises stress away");
    ws.ok();
    accepted(&ws);
    let v = solve(&mut ws);
    let a = ws.cx.doc.analysis().unwrap();
    let study = &a.studies[0];
    let peaks = study.peaks().expect("its highest stresses");
    let first = &peaks.highest[0];
    assert_eq!(first.false_by, Some(FalseBy::SupportBorder), "{first:?}");
    assert!((first.von_mises - v.max_von_mises).abs() < 1e-9);
    let away = peaks.away().unwrap();
    assert!(away.left_out > 0.0 && away.at[0] > 0.0, "{away:?}");
    assert!(away.von_mises < first.von_mises);
    assert!(
        away.von_mises > 0.65 * BY_HAND && away.von_mises < 1.05 * BY_HAND,
        "{away:?}"
    );
    let number = study.number("max_von_mises_away");
    assert_eq!(number, Some(vec![away.von_mises]));
    let sensor = &study.sensors.last().unwrap().what;
    let format = ws.cx.options.reading_format();
    let shown = crate::analysis_sensors::value(a, study, &ws.cx.analysis, *sensor, &format);
    assert!(shown.is_some_and(|t| t.contains("MPa")));

    assert!(ws.run("ana_results"));
    assert!(!ws.field_text("f_ana_von_mises_away").is_empty());
    assert!(!ws.field_text("f_ana_safety_away").is_empty());
    let rows = ws.list_rows("f_ana_high_places");
    let first = rows[0].text.clone().unwrap();
    assert!(first.contains("border of a support"), "{first}");
}

#[test]
fn a_peak_is_tried_on_finer_meshes_and_the_mesh_stays() {
    let mut ws = loaded();
    solve(&mut ws);
    let before = ws.cx.doc.analysis().unwrap().clone();
    assert!(ws.run("ana_solution_quality"));
    choose_row(&mut ws, "f_ana_high_places", 0);
    ws.press("f_ana_peak_try");
    assert_eq!(ws.error, None);
    assert!(!ws.field_text("f_ana_peak_meshes").is_empty());
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.meshes, before.meshes);
    let solution = a.studies[0].solution.as_ref().unwrap();
    assert_eq!(
        solution.values,
        before.studies[0].solution.as_ref().unwrap().values
    );
    let first = &solution.peaks.as_ref().unwrap().highest[0];
    let trial = first.trial.as_ref().expect("a trial");
    println!("{trial:?}");
    assert_eq!(trial.meshes.len(), 3);
    assert!(trial.meshes[2][0] < 0.6 * trial.meshes[0][0], "{trial:?}");
    // No mesh gives the stress at the border of a clamp.
    assert!(!matches!(trial.found, Tried::Settled { .. }), "{trial:?}");
}

/// The report on the bar of a material with a yield strength of such
/// quality; the number is the same.
fn told(quality: Quality) -> String {
    let mut ws = loaded();
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let own = crate::analysis_state::material(a, &a.studies[0], source);
    let mut own = own.unwrap().into_owned();
    let mut data = own.full_data();
    let strength = Value::constant(own.yield_strength, Unit::MPa);
    data.yield_strength = Some(strength.sourced(quality, "a test"));
    own.data = Some(Box::new(data));
    let a = ws.cx.doc.analysis_mut().unwrap();
    let first = a.studies[0].id;
    a.set_material(first, Some(own));
    solve(&mut ws);
    report(&mut ws)
}

#[test]
fn the_report_says_what_the_strength_is_worth() {
    let [sure, rough] = [Quality::Standard, Quality::Estimated].map(told);
    assert!(sure.contains("a value its standard states"));
    assert!(!sure.contains("an estimate from other values"));
    assert!(rough.contains("an estimate from other values"));
    // The conclusion up to the words on the strength.
    let factor = |page: &str| {
        let end = page.find("The yield strength of").unwrap();
        let start = page[..end].rfind('>').unwrap();
        page[start + 1..end].to_owned()
    };
    let said = factor(&sure);
    assert!(said.contains("factor") && rough.contains(&said), "{said}");
    for page in [&sure, &rough] {
        assert!(page.contains("id=\"section-trust\""));
        // Neither a second mesh nor a hand calculation was made.
        assert!(page.contains("not checked"));
        assert!(page.contains("the border of a support"));
    }
}
