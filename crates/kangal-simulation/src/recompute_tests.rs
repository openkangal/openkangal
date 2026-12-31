// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a change makes out of date, row by row of the table in
//! docs/design/study-frame.md ("What a change costs"), counting the meshes
//! and solutions the next Compute makes.

use crate::fixture::{settings, Bench};
use crate::*;
use serde_json::json;

const ON_BRACKET: [&str; 6] = [
    "Static.1",
    "Static.2",
    "Frequency.1",
    "Frequency.2",
    "Thermal.1",
    "Static.3",
];

/// Makes `change` on a computed document: exactly `meshes` and `studies`
/// are then not up to date, exactly they are computed by Compute All, each
/// once, and nothing is left to do.
fn costs(change: impl FnOnce(&mut Bench), meshes: &[&str], studies: &[&str]) {
    let mut b = Bench::computed();
    change(&mut b);
    let mut expected: Vec<&str> = meshes.to_vec();
    expected.extend(studies);
    assert_eq!(b.stale(), expected);
    let report = b.compute(&Targets::All);
    let (made, mut solved) = b.made(&report);
    assert_eq!(made, meshes);
    solved.sort_unstable();
    let mut studies = studies.to_vec();
    studies.sort_unstable();
    assert_eq!(solved, studies);
    assert!(report.refused.is_empty() && report.skipped.is_empty());
    assert_eq!(b.stale(), Vec::<String>::new());
}

#[test]
fn the_first_compute_makes_each_mesh_once() {
    let mut b = Bench::new();
    let report = b.compute(&Targets::All);
    let (meshes, studies) = b.made(&report);
    assert_eq!(meshes, ["Mesh.1", "Mesh.2"]);
    assert_eq!(studies.len(), 7);
    let again = b.compute(&Targets::All);
    assert_eq!(again, Report::default());
}

#[test]
fn a_load_value_costs_its_study_and_what_it_feeds() {
    costs(
        |b| {
            b.values("Pressure.1").insert("pressure".into(), json!(3));
            let from = b.id("Static.1");
            assert_eq!(b.status("Static.1"), Status::OutOfDate(Why::Changed));
            assert_eq!(b.status("Frequency.2"), Status::Waiting(vec![from]));
        },
        &[],
        &["Static.1", "Frequency.2"],
    );
    // A load of a study that feeds nobody.
    costs(
        |b| {
            let g = json!([0, 0, -20_000.0]);
            b.values("Acceleration.1").insert("acceleration".into(), g);
        },
        &[],
        &["Static.2"],
    );
    // The same value written another way is no change.
    costs(
        |b| {
            b.values("Force.1")
                .insert("force".into(), json!([0.0, 0, -100.0]));
        },
        &[],
        &[],
    );
}

#[test]
fn density_costs_frequencies_and_studies_with_acceleration() {
    costs(
        |b| b.property(property::DENSITY, json!(2700)),
        &[],
        &["Static.2", "Frequency.1", "Frequency.2"],
    );
}

#[test]
fn elastic_values_cost_every_solution_that_uses_them_but_no_mesh() {
    let elastic = [
        "Static.1",
        "Static.2",
        "Frequency.1",
        "Frequency.2",
        "Static.3",
    ];
    for p in [property::YOUNG_MODULUS, property::POISSON_RATIO] {
        costs(|b| b.property(p, json!(0.25)), &[], &elastic);
    }
}

#[test]
fn other_material_values_cost_only_who_reads_them() {
    costs(
        |b| b.property(property::THERMAL_EXPANSION, json!(2.3e-5)),
        &[],
        &["Static.3"],
    );
    // The heated static takes the new temperatures.
    costs(
        |b| b.property("conductivity", json!(160)),
        &[],
        &["Thermal.1", "Static.3"],
    );
    costs(|b| b.property("yield_strength", json!(355)), &[], &[]);
}

#[test]
fn a_mesh_size_costs_the_mesh_its_solutions_and_what_they_feed() {
    costs(
        |b| {
            let mesh = b.id("Mesh.1");
            let mesh = b.doc.mesh_mut(mesh).unwrap();
            mesh.settings.insert("size".into(), json!(3.5));
        },
        &["Mesh.1"],
        &ON_BRACKET,
    );
    // A local size too.
    costs(
        |b| {
            let mesh = b.id("Mesh.2");
            let id = b.doc.take_id();
            b.doc.mesh_mut(mesh).unwrap().local.push(Condition {
                id,
                name: "Local Size.1".into(),
                kind: "local_size".into(),
                supports: vec![crate::fixture::face(3)],
                values: settings(json!({ "size": 0.5 })),
                active: true,
            });
        },
        &["Mesh.2"],
        &["Static.4"],
    );
}

#[test]
fn the_shape_costs_everything_on_that_geometry_once_it_is_taken_over() {
    let mut b = Bench::computed();
    let bracket = b.id("Bracket");
    b.known.geometries.get_mut(&bracket).unwrap().changed = true;
    let mut all = vec!["Mesh.1"];
    all.extend(ON_BRACKET);
    assert_eq!(b.stale(), all);
    assert_eq!(b.status("Static.1"), Status::OutOfDate(Why::PartChanged));
    // Not computed on a shape the part no longer has.
    let report = b.compute(&Targets::All);
    assert!(report.finished.is_empty());
    assert!((report.refused.iter()).any(|r| r.why == Refusal::PartChanged));
    assert_eq!(report.refused.len(), 7);
    // The part changed back.
    b.known.geometries.get_mut(&bracket).unwrap().changed = false;
    assert_eq!(b.stale(), Vec::<String>::new());

    costs(
        |b| {
            let bracket = b.id("Bracket");
            b.known.geometries.get_mut(&bracket).unwrap().shape = Ok("bracket v2".into());
        },
        &["Mesh.1"],
        &ON_BRACKET,
    );
}

#[test]
fn views_names_labels_and_places_cost_nothing() {
    costs(
        |b| {
            let study = b.id("Static.1");
            let id = b.doc.take_id();
            let s = b.doc.study_mut(study).unwrap();
            s.name = "Wall load".into();
            s.views.push(View {
                id,
                name: "Probe.1".into(),
                kind: "probe".into(),
                settings: settings(json!({ "at": [1, 2, 3] })),
            });
            s.conditions[0].name = "Wall".into();
            s.conditions[0].supports[0].label = "Pad.7\\Side.1".into();
            b.doc.geometries[0].name = "Arm".into();
            b.doc.geometries[0].source = Some(json!({ "name": "arm.kpart" }));
            b.doc.meshes[0].name = "Fine".into();
            b.doc.layout.push(Position {
                item: study,
                at: [10.0, 20.0],
            });
        },
        &[],
        &[],
    );
}

#[test]
fn an_undone_change_needs_no_compute() {
    let mut b = Bench::computed();
    let before = b.doc.clone();
    b.values("Pressure.1").insert("pressure".into(), json!(9));
    assert_eq!(b.stale().len(), 2);
    b.doc = before;
    assert_eq!(b.stale(), Vec::<String>::new());
}

#[test]
fn options_and_switched_off_conditions_count_only_as_they_act() {
    // The default written out.
    costs(
        |b| {
            let id = b.id("Frequency.1");
            let options = &mut b.doc.study_mut(id).unwrap().options;
            options.insert("modes".into(), json!(kinds::DEFAULT_MODES));
        },
        &[],
        &[],
    );
    costs(
        |b| {
            let id = b.id("Frequency.1");
            let options = &mut b.doc.study_mut(id).unwrap().options;
            options.insert("modes".into(), json!(20));
        },
        &[],
        &["Frequency.1"],
    );
    // A mass at rest does nothing; under acceleration it does.
    let mass = |b: &mut Bench, study: &str| {
        b.condition(study, "point_mass", "Mass", 2, json!({ "mass": 1.5 }));
    };
    costs(|b| mass(b, "Static.1"), &[], &[]);
    costs(|b| mass(b, "Static.2"), &[], &["Static.2"]);
    // A load that is switched off when it is made.
    costs(
        |b| {
            let id = b.condition(
                "Static.4",
                "pressure",
                "Pressure",
                2,
                json!({ "pressure": 1 }),
            );
            b.doc.condition_mut(id).unwrap().active = false;
        },
        &[],
        &[],
    );
}

#[test]
fn the_factor_of_a_feed_costs_the_receiver() {
    costs(
        |b| {
            let id = b.id("Frequency.2");
            b.doc.study_mut(id).unwrap().feeds[0].scale = 2.0;
        },
        &[],
        &["Frequency.2"],
    );
}
