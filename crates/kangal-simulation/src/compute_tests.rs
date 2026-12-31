// SPDX-License-Identifier: AGPL-3.0-or-later
//! Order, partial Compute, failures, Cancel and results whose data is gone.

use crate::fixture::Bench;
use crate::*;
use serde_json::json;

fn only(b: &Bench, name: &str) -> Targets {
    Targets::Items(vec![b.id(name)])
}

fn names(b: &Bench, plan: &Plan) -> Vec<String> {
    plan.steps.iter().map(|s| b.name(s.item)).collect()
}

#[test]
fn a_study_takes_what_it_needs_and_nothing_else() {
    let b = Bench::new();
    let plan = b.plan(&only(&b, "Frequency.2"));
    assert_eq!(names(&b, &plan), ["Mesh.1", "Static.1", "Frequency.2"]);
    let last = &plan.steps[2];
    let inputs: Vec<ItemId> = last.inputs.iter().map(|i| i.item).collect();
    assert_eq!(inputs, [b.id("Mesh.1"), b.id("Static.1")]);
    assert_eq!(last.inputs[1].stamp, plan.steps[1].stamp);
    // A solution or a condition stands for its study.
    let study = b.doc.study(b.id("Frequency.2")).unwrap();
    let solution = Targets::Items(vec![study.solution.id, study.conditions[0].id]);
    assert_eq!(b.plan(&solution), plan);
    // Make Mesh.
    assert_eq!(names(&b, &b.plan(&only(&b, "Mesh.2"))), ["Mesh.2"]);
}

#[test]
fn sources_run_first_however_the_document_lists_them() {
    let mut b = Bench::new();
    b.doc.studies.reverse();
    let order = names(&b, &b.plan(&Targets::All));
    let at = |n: &str| order.iter().position(|o| o == n).unwrap();
    assert!(at("Mesh.1") < at("Static.1") && at("Static.1") < at("Frequency.2"));
    assert!(at("Thermal.1") < at("Static.3"));
    assert_eq!(order.len(), 9);
}

#[test]
fn a_failure_stops_its_dependants_only() {
    let mut b = Bench::new();
    let failing = b.id("Static.1");
    b.fails.insert(failing);
    let report = b.compute(&Targets::All);
    assert_eq!(report.finished.len(), 7);
    assert_eq!(report.failed.len(), 1);
    let skipped = Skipped {
        item: b.id("Frequency.2"),
        because: failing,
    };
    assert_eq!(report.skipped, [skipped]);
    assert_eq!(b.status("Static.1"), Status::Failed("no pivot".into()));
    assert_eq!(b.status("Frequency.2"), Status::Waiting(vec![failing]));
    // Another input is another computation.
    b.values("Pressure.1").insert("pressure".into(), json!(1));
    assert_eq!(b.status("Static.1"), Status::OutOfDate(Why::NeverComputed));
    b.fails.clear();
    let report = b.compute(&Targets::All);
    assert_eq!(b.made(&report).1, ["Static.1", "Frequency.2"]);
    assert!(b.failures.is_empty() && b.stale().is_empty());
}

#[test]
fn a_failed_mesh_stops_all_on_it_but_not_the_others() {
    let mut b = Bench::new();
    let mesh = b.id("Mesh.1");
    b.fails.insert(mesh);
    let report = b.compute(&Targets::All);
    assert_eq!(
        b.made(&report),
        (vec!["Mesh.2".to_owned()], vec!["Static.4".to_owned()])
    );
    assert_eq!(report.skipped.len(), 6);
    assert_eq!(b.status("Static.2"), Status::Waiting(vec![mesh]));
    // Compute tries again when it is asked to.
    b.fails.clear();
    b.compute(&only(&b, "Static.2"));
    assert_eq!(b.status("Static.2"), Status::UpToDate);
}

#[test]
fn cancel_keeps_what_is_finished() {
    let mut b = Bench::new();
    b.stop_in = Some(b.id("Frequency.1"));
    let report = b.compute(&Targets::All);
    assert!(report.cancelled && report.failed.is_empty());
    let (meshes, studies) = b.made(&report);
    assert_eq!(meshes, ["Mesh.1"]);
    assert_eq!(studies, ["Static.1", "Static.2"]);
    assert_eq!(report.left.len(), 6);
    assert_eq!(b.status("Static.1"), Status::UpToDate);
    assert_eq!(b.status("Mesh.2"), Status::OutOfDate(Why::NeverComputed));
    // The rest later, with the mesh that is there.
    b.stop_in = None;
    let report = b.compute(&Targets::All);
    assert_eq!(b.made(&report).0, ["Mesh.2"]);
    assert_eq!(b.made(&report).1.len(), 5);
}

#[test]
fn data_that_is_gone_is_made_again_only_when_it_is_read() {
    let mut b = Bench::computed();
    b.data.clear();
    assert_eq!(b.compute(&Targets::All), Report::default());
    // The prestressed modes need the mesh and the stress again.
    let id = b.id("Frequency.2");
    let options = &mut b.doc.study_mut(id).unwrap().options;
    options.insert("modes".into(), json!(4));
    let report = b.compute(&Targets::All);
    let (meshes, studies) = b.made(&report);
    assert_eq!(meshes, ["Mesh.1"]);
    assert_eq!(studies, ["Static.1", "Frequency.2"]);
}

#[test]
fn what_is_incomplete_is_refused_with_what_stands_on_it() {
    let mut b = Bench::new();
    b.values("Pressure.1").remove("pressure");
    let missing = Missing::Value {
        condition: b.id("Pressure.1"),
        value: "pressure".into(),
    };
    let plan = b.plan(&Targets::All);
    let refused = [
        Refused {
            item: b.id("Static.1"),
            why: Refusal::Incomplete(vec![missing]),
        },
        Refused {
            item: b.id("Frequency.2"),
            why: Refusal::Input(b.id("Static.1")),
        },
    ];
    assert_eq!(plan.refused, refused);
    assert_eq!(plan.steps.len(), 7);
    let geometry = b.plan(&only(&b, "Bracket"));
    assert_eq!(geometry.refused[0].why, Refusal::NothingToCompute);
}

#[test]
fn an_edit_during_the_computation_leaves_the_result_out_of_date() {
    let mut b = Bench::computed();
    b.values("Force.1").insert("force".into(), json!([1, 0, 0]));
    let plan = b.plan(&Targets::All);
    b.values("Force.1").insert("force".into(), json!([2, 0, 0]));
    let gone = b.id("Static.2");
    b.doc.delete(&[gone], true).unwrap();
    let report = run(plan, &mut |_| Outcome::Done(Settings::new()));
    assert!(report.store(&mut b.doc, &mut b.failures));
    assert_eq!(b.status("Static.4"), Status::OutOfDate(Why::Changed));
}

#[test]
fn a_circle_in_a_document_not_checked_ends_and_is_refused() {
    let mut b = Bench::new();
    let (a, c) = (b.id("Static.1"), b.id("Frequency.2"));
    let back = Feed::new(c, Quantity::Modes);
    b.doc.study_mut(a).unwrap().feeds.push(back);
    assert!(check(&b.doc, &b.kinds).is_err());
    let plan = b.plan(&Targets::All);
    assert_eq!(plan.refused.len(), 2);
    assert_eq!(plan.steps.len(), 7);
}
