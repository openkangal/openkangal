// SPDX-License-Identifier: AGPL-3.0-or-later
//! Worst Case study (docs/design/worst-case.md) in the window: a steel bar of
//! 120 by 20 by 10, held at one end, is pulled by one case and bent by the other.

use crate::analysis::{FormValues, ItemId, Study, Values};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, press, push_down, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;

/// Pulled by 4000 N it has 20 MPa everywhere; bent by 100 N at its end
/// `6 F x / (b h²)`, which is 0.3 MPa for each mm from there: more than the pull
/// beyond 66.7 mm.
fn two_cases() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, -4000.0);
    solve(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_static"));
    ws.ok();
    accepted(&ws);
    // Not copied from the first: that would bring its pull along.
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    solve(&mut ws);
    ws
}

fn compute(ws: &mut Workspace) -> (ItemId, FormValues) {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let id = ws.current_study().unwrap();
    let study: &Study = ws.cx.doc.analysis().unwrap().study(id).unwrap();
    let Values::Form(values) = &study.solution.as_ref().unwrap().values else {
        panic!("another kind of values");
    };
    (id, values.clone())
}

#[test]
fn every_place_has_its_worst_case() {
    let mut ws = two_cases();
    assert!(begin_study(&mut ws, "ana_case_worst"));
    // Both are taken without a word.
    assert_eq!(ws.ok_ready(), Some(Ok(())));
    assert_eq!(ws.list_rows("f_ana_parts").len(), 2);
    ws.ok();
    accepted(&ws);
    let (id, _) = compute(&mut ws);
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(id).unwrap();
    let fields = crate::analysis_state::current_fields(a, study, &ws.cx.analysis).unwrap();
    let step = &fields.steps[0];
    let of = |name: &str| {
        let own = step.forms.iter().find(|f| f.of.0.id == name).unwrap();
        &own.sizes
    };
    let (stress, rules) = (of("worst_stress"), of("rules_stress"));
    let mut looked = [0, 0];
    for (n, p) in fields.skin.nodes.iter().enumerate() {
        // On top, away from the held end and from the load.
        if (p.z - 10.0).abs() > 1e-6 || !(20.0..=100.0).contains(&p.x) {
            continue;
        }
        let bent = 0.3 * (120.0 - p.x);
        if (bent - 20.0).abs() < 3.0 {
            continue;
        }
        let case = if bent > 20.0 { 2.0 } else { 1.0 };
        assert_eq!(rules[n], case, "at {p}");
        assert!(
            (stress[n] / bent.max(20.0) - 1.0).abs() < 0.05,
            "{} at {p}",
            stress[n]
        );
        looked[case as usize - 1] += 1;
    }
    assert!(looked.iter().all(|n| *n > 5), "{looked:?}");
}

/// The factor counts, and a case with 0 is out.
#[test]
fn a_factor_makes_another_case_rule() {
    let mut ws = two_cases();
    assert!(begin_study(&mut ws, "ana_case_worst"));
    ws.set_field("f_ana_factor", FieldValue::Number(10.0));
    ws.ok();
    accepted(&ws);
    let (id, v) = compute(&mut ws);
    let said: Vec<&str> = v.said.iter().map(|s| s.text.as_str()).collect();
    assert!(
        said.iter().any(|s| s.contains("10 \u{d7} Static.1")),
        "{said:?}"
    );
    let inputs = &ws.cx.doc.analysis().unwrap().study(id).unwrap().inputs;
    assert_eq!(inputs.len(), 2);
}
