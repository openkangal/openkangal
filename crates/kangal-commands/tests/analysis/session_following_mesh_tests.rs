// SPDX-License-Identifier: AGPL-3.0-or-later
//! The designs of a parameter study on one mesh that follows their shape
//! (docs/design/mesh-follow.md): the height of a bar, held at one end and pushed down at the
//! other.

use super::parameter_study_tests::{opened, set_values, study};
use crate::analysis::{DesignResult, DesignRow, ParameterStudy};
use crate::command::FieldValue;
use crate::workspace::Workspace;

fn compute(ws: &mut Workspace, values: &str) -> Vec<DesignRow> {
    set_values(ws, values);
    ws.press("f_ana_vary_compute");
    assert_eq!(ws.error, None);
    study(ws).outcome.expect("a table").rows
}

fn deflection(row: &DesignRow) -> f64 {
    row.worst(&DesignResult::Displacement).expect("solved")
}

/// Heights a hundredth apart: on one mesh the third differences are next to nothing, as
/// those of 1/h³ are. The numbers do not depend on what was computed before.
#[test]
fn small_changes_of_a_dimension_give_a_smooth_course() {
    let mut ws = opened();
    let rows = compute(&mut ws, "10; 10.01; 10.02; 10.03");
    assert_eq!(study(&ws).follow, Some(ParameterStudy::KEPT));
    for r in &rows {
        assert!(r.meshed_anew.is_none(), "{r:?}");
        assert!(r.mesh_kept.is_some_and(|k| k > 0.95 && k < 1.01), "{r:?}");
    }
    let u: Vec<f64> = rows.iter().map(deflection).collect();
    let bend = u[3] - 3.0 * u[2] + 3.0 * u[1] - u[0];
    assert!(bend.abs() < 1e-6 * u[0], "{u:?}");
    let slope = (u[1] - u[0]) / 0.01 / u[0];
    // -3/h but for shear.
    assert!((slope + 0.3).abs() < 0.01, "{slope}");

    let mut other = opened();
    let alone = compute(&mut other, "10.02");
    assert!((deflection(&alone[0]) / u[2] - 1.0).abs() < 1e-9);
}

/// Off, the mesh of each design is made anew and the rows say nothing of it; another
/// choice begins a new table.
#[test]
fn the_choice_is_kept_with_the_table() {
    let mut ws = opened();
    ws.set_field("f_ana_vary_follow", FieldValue::Bool(false));
    let rows = compute(&mut ws, "10; 11");
    let silent = |r: &DesignRow| r.mesh_kept.is_none() && r.meshed_anew.is_none();
    assert!(rows.iter().all(silent));
    assert_eq!(study(&ws).outcome.unwrap().follow, None);
    ws.set_field("f_ana_vary_follow", FieldValue::Bool(true));
    let kept = FieldValue::Integer {
        value: 70,
        min: 10,
        max: 100,
    };
    ws.set_field("f_ana_vary_follow_kept", kept);
    let rows = compute(&mut ws, "10; 11");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| !silent(r)));
    assert_eq!(study(&ws).outcome.unwrap().follow, Some(0.7));
}
