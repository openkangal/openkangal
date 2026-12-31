// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers over the computations as they are shown.

use super::*;
use crate::analysis::{Analysis, Solution, StaticValues, Values};
use crate::test_words::words;

/// A static case computed with these largest stresses, MPa.
fn computed(stresses: &[f64]) -> Study {
    let mut study = Analysis::with_static_case().studies[0].clone();
    for (i, stress) in stresses.iter().enumerate() {
        let values = Values::Static(StaticValues {
            max_von_mises: *stress,
            ..StaticValues::default()
        });
        let solution = Solution::new(i.to_string(), 10, 100 * (i + 1), values);
        study.keep_solution(solution, &[("mass", 0.5)]);
    }
    study
}

fn stress(study: &Study) -> Followed {
    let all = followed(study, &words());
    all.into_iter().find(|f| f.id == "max_von_mises").unwrap()
}

#[test]
fn a_row_for_each_computation_and_a_column_for_each_value() {
    let study = computed(&[50.0, 40.0]);
    let table = table(&study, &words());
    assert_eq!(table.rows.len(), 2);
    assert!(table.rows.iter().all(|r| r.len() == table.heads.len()));
    // A list has a column for each of its values; nothing is asked for twice.
    let names: Vec<String> = followed(&study, &words())
        .into_iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(names.iter().filter(|n| n.ends_with(" 3")).count(), 1);
    assert_eq!(names.iter().filter(|n| *n == "Mass").count(), 1);
    assert_eq!(table.rows[1][1].shown(), "200");
}

#[test]
fn the_curve_needs_two_and_the_change_is_against_the_chosen_one() {
    let one = computed(&[50.0]);
    assert_eq!(chart(&one, &stress(&one), &words()), None);
    let study = computed(&[50.0, 45.0, 40.0]);
    let value = stress(&study);
    let curve = chart(&study, &value, &words()).unwrap();
    assert_eq!(curve.series[0].points.len(), 3);
    assert_eq!(curve.series[0].points[2][0], 3.0);
    let said = change(&study, &value, 0, &words()).unwrap();
    assert!(said.contains("(-20.0 %)"), "{said}");
    let zero = computed(&[0.0, 40.0]);
    let said = change(&zero, &stress(&zero), 0, &words()).unwrap();
    assert!(!said.contains('%'), "{said}");
}
