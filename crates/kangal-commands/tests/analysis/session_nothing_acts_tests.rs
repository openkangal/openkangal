// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies in which nothing acts (docs/design/nothing-acts.md): they are refused with what
//! to type, or say in their result that nothing acted, and never that all is well.

use crate::analysis::Weight;
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, press, Made};
use crate::common::studies::begin_study;
use crate::fatigue_tests::{compute, material};
use crate::flow_tests::{block, oil, put};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

/// Why the current study was refused.
fn refused(ws: &mut Workspace) -> String {
    compute(ws);
    match ws.analysis_status() {
        Some(Status::Failed(why)) => why.to_string(),
        other => panic!("{other:?}"),
    }
}

/// A static case with a load of 0 carries nothing on to what judges it.
#[test]
fn a_case_without_stress_is_not_judged() {
    for command in ["ana_case_fatigue", "ana_case_buckling"] {
        let mut ws = analysis_of(Made::OneBody);
        material(&mut ws, "Steel S355");
        clamp(&mut ws);
        press(&mut ws, 0.0);
        assert!(begin_study(&mut ws, command));
        ws.ok();
        accepted(&ws);
        let why = refused(&mut ws);
        let known = ["Static", "strain it nowhere"];
        assert!(known.iter().any(|k| why.contains(k)), "{command}: {why}");
    }
}

/// Openings of one pressure drive nothing; with another pressure it flows as ever.
#[test]
fn a_flow_that_nothing_drives_is_refused() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_flow_through"));
    oil(&mut ws);
    ws.ok();
    accepted(&ws);
    for n in [0, 1] {
        put(&mut ws, "ana_open_end", n, &[]);
    }
    let why = refused(&mut ws);
    assert!(why.contains("same pressure"), "{why}");
}

#[test]
fn an_unbalance_of_nothing_is_refused() {
    let mut ws = crate::unbalance_tests::set_up_with(0.0);
    let why = refused(&mut ws);
    assert!(why.contains("the unbalance is 0"), "{why}");
}

/// Its capacitance is right, but no voltage says anything of its strength.
#[test]
fn a_capacitor_without_a_voltage_is_not_called_good() {
    let mut ws = crate::electric_tests::between(0.0);
    let v = crate::electric_tests::solved(&mut ws);
    assert!(v.numbers["capacitance"][0] > 0.0);
    assert!(v.said.iter().all(|s| s.weight != Weight::Good), "{v:?}");
    let told = |s: &str| v.said.iter().any(|own| own.text.contains(s));
    assert!(told("Nothing drives a field"), "{:?}", v.said);
}
