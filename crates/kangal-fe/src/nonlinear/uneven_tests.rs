// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies whose elements differ, and stress before the loads, against answers by
//! hand (docs/design/values-by-place.md, "Tests").

use super::super::test_parts::*;
use super::super::{run, Hardening, KeptStep, Law, Outcome, Study, Watch};
use super::Uneven;
use crate::coupling::Model;
use kangal_field::Mesh;

const LENGTH: f64 = 100.0;
const AREA: f64 = 100.0;

/// A bar of 100 by 10 by 10 that slides on two sides and is held at `x0`; its far
/// end is held at `end`, if at all.
fn bar(cells: usize, end: Option<f64>, load: f64) -> Model {
    let mesh = block([LENGTH, 10.0, 10.0], [cells, 1, 1], false, straight);
    let mut problem = empty();
    for (set, dof) in [("x0", 0), ("y0", 1), ("z0", 2)] {
        hold(&mut problem, &mesh, set, dof, 0.0);
    }
    if let Some(end) = end {
        hold(&mut problem, &mesh, "x1", 0, end);
    }
    if load != 0.0 {
        force_on(&mut problem, &mesh, "x1", [load, 0.0, 0.0]);
    }
    one(mesh, problem)
}

/// `of` in the middle of each element.
fn over<T>(mesh: &Mesh, of: impl Fn(f64) -> T) -> Vec<T> {
    let middle = |e: usize| {
        let c = &mesh.element(e)[..4];
        c.iter().map(|n| mesh.nodes[*n as usize][0]).sum::<f64>() / 4.0
    };
    (0..mesh.element_count()).map(|e| of(middle(e))).collect()
}

fn along(stress: f64) -> [f64; 6] {
    [stress, 0.0, 0.0, 0.0, 0.0, 0.0]
}

fn last(out: &Outcome) -> &KeptStep {
    out.kept.last().expect("a state")
}

/// `E = E0 (1 + x / L)`: the end goes by `F L ln 2 / (A E0)`.
#[test]
fn a_bar_that_gets_stiffer_along_its_length() {
    let model = bar(40, None, 10_000.0);
    let law = Law::Elastic {
        young: 1e5,
        poisson: 0.0,
    };
    for large in [false, true] {
        let mut study = Study {
            large,
            uneven: vec![Uneven {
                times: over(&model.bodies[0].mesh, |x| 1.0 + x / LENGTH),
                stress: Vec::new(),
            }],
            ..Study::new(&model, vec![law.clone()])
        };
        watch_node(&mut study, [LENGTH, 0.0, 0.0]);
        let out = compute(&study);
        let end = out.history.last().unwrap().watched[0][0];
        close(end, 0.069_314_718_1, 1.5e-3, "its end");
    }
}

/// 100 MPa in the left half of a bar held at both ends: 50 MPa everywhere and the
/// middle 0.0125 mm to the left. Of the energy, 125 N mm at the start, half is
/// left.
#[test]
fn a_stress_there_before_finds_its_balance() {
    let model = bar(2, Some(0.0), 0.0);
    let half = |x: f64| along(if x < 0.5 * LENGTH { 100.0 } else { 0.0 });
    let mut study = Study {
        uneven: vec![Uneven {
            times: Vec::new(),
            stress: over(&model.bodies[0].mesh, half),
        }],
        ..Study::new(
            &model,
            vec![Law::Elastic {
                young: 200_000.0,
                poisson: 0.0,
            }],
        )
    };
    watch_node(&mut study, [50.0, 0.0, 0.0]);
    let out = compute(&study);
    close(out.history[0].elastic_energy, 125.0, 1e-6, "at the start");
    let end = out.history.last().unwrap();
    close(end.watched[0][0], -0.0125, 1e-6, "its middle");
    close(end.elastic_energy, 62.5, 1e-6, "at the end");
    for stress in &last(&out).bodies[0].stress {
        close(stress[0], 50.0, 1e-6, "the stress along it");
    }
}

/// 100 MPa in the whole bar bring its yielding forward: pulled by twice the
/// strain that is left up to there, half of it is plastic.
#[test]
fn a_stress_there_before_counts_for_yielding() {
    let left = (YIELD - 100.0) / YOUNG;
    let model = bar(2, Some(2.0 * left * LENGTH), 0.0);
    let count = model.bodies[0].mesh.element_count();
    let study = |stress: f64| Study {
        uneven: vec![Uneven {
            times: Vec::new(),
            stress: vec![along(stress); count],
        }],
        ..Study::new(&model, vec![metal(Hardening::ideal(YIELD))])
    };
    let out = compute(&study(100.0));
    let body = &last(&out).bodies[0];
    for (stress, plastic) in body.stress.iter().zip(&body.plastic_strain) {
        close(stress[0], YIELD, 1e-4, "the stress along it");
        close(*plastic, left, 1e-3, "the plastic strain");
    }
    let pull = out.history.last().unwrap().held[0][0];
    assert!(
        pull.abs() < 1e-3 * YIELD * AREA,
        "both ends together: {pull}"
    );
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    let why = run(&study(1.1 * YIELD), &mut watch).unwrap_err();
    assert!(why.to_string().contains("yields"), "{why}");
}

#[test]
fn what_cannot_differ_is_refused() {
    let model = bar(1, Some(0.0), 0.0);
    let count = model.bodies[0].mesh.element_count();
    let refused = |law: Law, times: Vec<f64>, stress: Vec<[f64; 6]>| {
        let study = Study {
            large: true,
            uneven: vec![Uneven { times, stress }],
            ..Study::new(&model, vec![law])
        };
        super::check(&study).is_err()
    };
    let rubber = Law::neo_hooke(1.0, 100.0);
    assert!(!refused(steel(), vec![2.0; count], Vec::new()));
    assert!(!refused(rubber.clone(), vec![1.0; count], Vec::new()));
    assert!(refused(rubber, vec![2.0; count], Vec::new()));
    assert!(refused(steel(), vec![0.0; count], Vec::new()));
    assert!(refused(steel(), vec![2.0; count + 1], Vec::new()));
    assert!(refused(steel(), Vec::new(), vec![along(f64::NAN); count]));
}
