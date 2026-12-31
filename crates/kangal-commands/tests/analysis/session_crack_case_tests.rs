// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crack study in the window (docs/design/cracks.md): the pulled bar of the
//! Crack Growth study with a half circle in the middle of its top, now in the
//! mesh.

use crate::analysis::{FormValues, Weight};
use crate::analysis_state::Status;
use crate::bladed_wheel_tests::{change, solved};
use crate::command::FieldValue;
use crate::crack_growth_tests::{cracked, number, place};
use crate::studies_tests::choose;
use crate::workspace::Workspace;

/// MPa·√m, of a half circle of 2 mm in a wall 20 by 10 under 200 MPa by the
/// equation of Newman and Raju: at the face, where it is largest, and at the
/// deepest point.
const AT_FACE: f64 = 11.85;
const DEEPEST: f64 = 10.64;

fn bar() -> Workspace {
    let mut ws = cracked("Crack (");
    place(&mut ws);
    change(&mut ws, "f_ana_crack_elements", FieldValue::Number(4.0));
    ws
}

fn in_the_middle(v: &FormValues) -> f64 {
    let rows = &v.tables["front"];
    match rows[rows.len() / 2][1] {
        crate::analysis::FormCell::Number(k) => k,
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn a_crack_in_the_mesh_meets_its_formula() {
    let mut ws = bar();
    let v = solved(&mut ws);
    let k = in_the_middle(&v);
    assert!((k / DEEPEST - 1.0).abs() < 0.06, "{k}");
    let k = number(&v, "largest_k");
    assert!((k / AT_FACE - 1.0).abs() < 0.12, "{k}");
    // Half a circle of 2 mm.
    assert!((number(&v, "area") / 6.283 - 1.0).abs() < 0.05);
    assert!(number(&v, "spread") < 0.1);
    assert!(number(&v, "safety") > 1.0);
    assert!(!v.numbers.contains_key("life"));
    assert!(v.said.iter().any(|s| s.weight == Weight::Good));

    // The opened crack is a picture like that of any case.
    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Crack.1");
    }
    assert!(!ws.list_rows("f_ana_crack_front_table").is_empty());
    ws.cancel();
}

#[test]
fn it_grows_in_steps_and_says_how_far() {
    let mut ws = bar();
    change(&mut ws, "f_ana_crack_elements", FieldValue::Number(3.0));
    change(&mut ws, "f_ana_crack_repeats", FieldValue::Bool(true));
    change(&mut ws, "f_ana_crack_steps", FieldValue::Number(2.0));
    let v = solved(&mut ws);
    assert_eq!(v.tables["growth"].len(), 2);
    // A step of 0.15 of the 2 mm.
    assert!((number(&v, "moved") - 0.3).abs() < 1e-9);
    assert!(!v.charts["shape"].is_empty());
    assert!(!v.numbers.contains_key("life"));
}

#[test]
fn without_a_place_it_is_not_computed() {
    let mut ws = cracked("Crack (");
    let _ = ws.run("ana_compute");
    if ws.active_id().is_some() {
        ws.ok();
    }
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
}

/// Far below the yield strength metal that yields gives the K of the elastic
/// part, and the table shows how it rises with the load.
#[test]
fn metal_that_yields_starts_as_an_elastic_one() {
    let mut ws = bar();
    let yields = FieldValue::Choice {
        options: &[],
        selected: 1,
    };
    change(&mut ws, "f_ana_crack_metal", yields);
    change(&mut ws, "f_ana_crack_load_up_to", FieldValue::Number(0.2));
    change(&mut ws, "f_ana_crack_load_parts", FieldValue::Number(2.0));
    let v = solved(&mut ws);
    assert_eq!(v.tables["loads"].len(), 2);
    let k = in_the_middle(&v) / 0.2;
    assert!((k / DEEPEST - 1.0).abs() < 0.08, "{k}");
    assert!(v
        .said
        .iter()
        .any(|s| s.text.contains("energy at its front")));
}
