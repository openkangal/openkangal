// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Scatter study (docs/design/load-scatter.md) in the window: a steel bar
//! of 120 by 20 by 10, held at one end and pulled by a load that scatters.

use crate::analysis::{FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, press, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve};
use crate::workspace::Workspace;

/// 4000 N on 200 mm² are 20 MPa. With one load the spread is the same part of
/// the stress at every place, and half of the parts are above the mean.
#[test]
fn with_one_load_the_spread_is_its_part_of_the_stress() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, -4000.0);
    solve(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_load_scatter"));
    take(&mut ws, "f_ana_feed_scattered_1", "Static.1");
    ws.set_field("f_ana_scattered_1", FieldValue::Number(5.0));
    ws.set_field("f_ana_scattered_limit", FieldValue::Number(1000.0));
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let v = values(&ws);
    assert_eq!(v.numbers["failing"], [0.0]);
    assert_eq!(v.tables["cases"].len(), 1);
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let fields = crate::analysis_state::current_fields(a, study, &ws.cx.analysis).unwrap();
    let step = &fields.steps[0];
    let of = |name: &str| {
        let own = step.forms.iter().find(|f| f.of.0.id == name).unwrap();
        &own.sizes
    };
    let (mean, spread) = (of("scatter_mean"), of("scatter_spread"));
    let part = spread[0] / mean[0];
    // 1000 parts give a spread to within a few percent of itself.
    assert!((part - 0.05).abs() < 0.006, "{part}");
    let mut looked = 0;
    for (n, p) in fields.skin.nodes.iter().enumerate() {
        assert!((spread[n] / mean[n] - part).abs() < 1e-9 || mean[n] < 1e-6);
        if (50.0..=70.0).contains(&p.x) {
            assert!((mean[n] / 20.0 - 1.0).abs() < 0.03, "{} at {p}", mean[n]);
            looked += 1;
        }
    }
    assert!(looked > 0);
}

/// Row `key` takes the result of the study called `name`.
pub(super) fn take(ws: &mut Workspace, key: &'static str, name: &str) {
    let rows = ws.list_rows(key);
    let own = rows.iter().position(|r| r.text.as_deref() == Some(name));
    let (rows, selected) = (rows.len(), Some(own.expect("the study is offered")));
    ws.set_field(key, FieldValue::List { rows, selected });
    assert_eq!(ws.error, None);
}

pub(super) fn compute(ws: &mut Workspace) {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}

pub(super) fn values(ws: &Workspace) -> FormValues {
    let id = ws.current_study().unwrap();
    let study = ws.cx.doc.analysis().unwrap().study(id).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(values) => values.clone(),
        _ => panic!("another kind of values"),
    }
}
