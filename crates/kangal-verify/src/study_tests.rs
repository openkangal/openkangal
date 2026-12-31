// SPDX-License-Identifier: AGPL-3.0-or-later
//! The runner on made-up solvers: what passes, what does not, and that a
//! wrong result cannot hide.

use super::*;
use crate::{Check, Physics, Source};

fn problem(solve: fn(f64) -> Result<Run, VerifyError>) -> Problem {
    Problem {
        id: "made-up",
        title: "Made up",
        physics: Physics::Static,
        about: "",
        source: Source::ClosedForm(""),
        inputs: Vec::new(),
        checks: vec![Check::exact("stress", "MPa", 100.0, 0.01)],
        status: Status::Solved(Method {
            sizes: &[4.0, 2.0, 1.0],
            judged_from: 1,
            solve,
        }),
    }
}

/// A cube of side 40 whose stress is off by `0.2 h²` percent.
fn second_order(h: f64) -> Result<Run, VerifyError> {
    Ok(Run {
        elements: (40.0 / h).powi(3) as usize,
        nodes: 1,
        values: vec![100.0 + 0.2 * h * h],
    })
}

#[test]
fn a_study_judges_from_the_agreed_size_on_and_finds_the_order() {
    let s = study(&problem(second_order), 9).unwrap();
    assert_eq!(s.runs.len(), 3);
    let o = s.outcomes()[0];
    // 3.2 % off at the coarsest size, which is not judged.
    assert!(o.passed && s.passed());
    assert!((o.error - 0.002).abs() < 1e-12);
    assert!((o.order.unwrap().value() - 2.0).abs() < 1e-9);
}

#[test]
fn a_study_that_stops_before_the_judged_size_does_not_pass() {
    assert!(!study(&problem(second_order), 1).unwrap().passed());
    assert!(study(&problem(second_order), 2).unwrap().passed());
}

#[test]
fn a_wrong_value_at_any_judged_size_fails() {
    fn wrong(h: f64) -> Result<Run, VerifyError> {
        let mut r = second_order(h)?;
        if h == 2.0 {
            r.values[0] = 102.0;
        }
        Ok(r)
    }
    assert!(!study(&problem(wrong), 3).unwrap().passed());
    fn not_a_number(_: f64) -> Result<Run, VerifyError> {
        Ok(Run {
            elements: 1,
            nodes: 1,
            values: vec![f64::NAN],
        })
    }
    assert!(!study(&problem(not_a_number), 3).unwrap().passed());
}

#[test]
fn an_open_problem_and_a_short_answer_are_errors() {
    let mut p = problem(second_order);
    p.checks.push(Check::zero("balance", 1e-9));
    assert!(matches!(
        study(&p, 1),
        Err(VerifyError::Values {
            expected: 2,
            got: 1
        })
    ));
    p.status = Status::Open("heat");
    assert!(matches!(study(&p, 1), Err(VerifyError::Open("heat"))));
}
