// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a study over its computations.

use super::super::{Analysis, FrequencyValues, ModeValue, StaticValues, StudyKind};
use super::*;

fn solved(stamp: &str, stress: f64) -> Solution {
    let values = Values::Static(StaticValues {
        max_displacement: 0.1,
        max_von_mises: stress,
        ..StaticValues::default()
    });
    Solution::new(stamp.into(), 100, 40, values)
}

fn study() -> Study {
    Analysis::with_static_case().studies[0].clone()
}

#[test]
fn each_computation_is_kept_and_the_same_one_only_once() {
    let mut s = study();
    s.keep_solution(solved("a", 10.0), &[("mass", 2.0)]);
    s.keep_solution(solved("b", 12.0), &[]);
    s.keep_solution(solved("b", 12.5), &[]);
    let told: Vec<_> = (s.runs.iter())
        .map(|r| (r.number, r.number_at("max_von_mises", 0).unwrap()))
        .collect();
    assert_eq!(told, [(1, 10.0), (2, 12.5)]);
    assert_eq!(s.runs[0].number_at("mass", 0), Some(2.0));
    assert_eq!(s.runs[1].number_at("mass", 0), None);
    assert_eq!(s.runs[1].number_at("reaction", 2), Some(0.0));
    assert_eq!(s.solution, Some(solved("b", 12.5)));
}

#[test]
fn the_oldest_goes_and_the_numbers_stay() {
    let mut s = study();
    for i in 0..Study::RUNS + 5 {
        s.keep_solution(solved(&i.to_string(), 1.0), &[]);
    }
    assert_eq!(s.runs.len(), Study::RUNS);
    assert_eq!(s.runs[0].number, 6);
    // What is no number is left out.
    s.keep_solution(solved("x", f64::NAN), &[("safety", f64::INFINITY)]);
    let last = s.runs.last().unwrap();
    assert_eq!(last.number_at("max_von_mises", 0), None);
    assert_eq!(last.number_at("safety", 0), None);
    assert_eq!(last.number_at("max_displacement", 0), Some(0.1));
}

#[test]
fn of_many_modes_the_first_are_kept() {
    let mut s = study();
    s.kind = StudyKind::Frequency { modes: 20 };
    let mode = |i: u32| ModeValue {
        frequency: f64::from(i),
        participation: [0.0; 3],
        turning: None,
    };
    let values = Values::Frequency(FrequencyValues {
        mass: 1.0,
        modes: (1..=20).map(mode).collect(),
    });
    s.keep_solution(Solution::new("a".into(), 1, 1, values), &[]);
    let lists = s.runs[0].numbers.values().map(Vec::len);
    assert_eq!(lists.max(), Some(LONGEST));
}
