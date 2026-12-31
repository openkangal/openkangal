// SPDX-License-Identifier: AGPL-3.0-or-later
//! The runs of a problem as a small text, so that the table, which takes
//! hours, goes on after a break where it stood (docs/design/verification.md,
//! "Commands").

use crate::{Problem, Run, Status, Study};
use std::fmt::Write;

/// The runs of `study`: a line for each size.
pub fn text(study: &Study) -> String {
    let mut out = String::new();
    for (size, run) in &study.runs {
        // Written like this a number is read back as the same one.
        let _ = write!(out, "{size} {} {}", run.elements, run.nodes);
        for v in &run.values {
            let _ = write!(out, " {v}");
        }
        out.push('\n');
    }
    out
}

/// The study of `problem` that `text` keeps; `None` when it is not that of
/// every size and check the problem has now.
pub fn read(problem: &Problem, text: &str) -> Option<Study> {
    let Status::Solved(method) = problem.status else {
        return None;
    };
    let line = |line: &str| {
        let mut words = line.split(' ');
        let size: f64 = words.next()?.parse().ok()?;
        let elements = words.next()?.parse().ok()?;
        let nodes = words.next()?.parse().ok()?;
        let values: Result<Vec<f64>, _> = words.map(str::parse).collect();
        let values = values.ok()?;
        let run = Run {
            elements,
            nodes,
            values,
        };
        Some((size, run))
    };
    let runs: Vec<(f64, Run)> = text.lines().map(line).collect::<Option<_>>()?;
    let sizes = runs.iter().map(|r| r.0).eq(method.sizes.iter().copied());
    let checks = |r: &(f64, Run)| r.1.values.len() == problem.checks.len();
    (sizes && runs.iter().all(checks)).then(|| Study {
        problem: problem.clone(),
        runs,
        judged_from: method.judged_from,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Check, Method, Physics, Source};

    #[test]
    fn a_study_comes_back_and_an_old_one_does_not_count() {
        let mut problem = Problem {
            id: "made-up",
            title: "Made up",
            physics: Physics::Static,
            about: "",
            source: Source::ClosedForm(""),
            inputs: Vec::new(),
            checks: vec![Check::exact("stress", "MPa", 0.3, 0.02)],
            status: Status::Solved(Method {
                sizes: &[4.0, 0.1],
                judged_from: 1,
                solve: |_| unreachable!(),
            }),
        };
        let run = |v: f64| Run {
            elements: 100,
            nodes: 200,
            values: vec![v],
        };
        let study = Study {
            problem: problem.clone(),
            runs: vec![(4.0, run(0.1 + 0.2)), (0.1, run(-1e-300))],
            judged_from: 1,
        };
        let kept = text(&study);
        let back = read(&problem, &kept).unwrap();
        assert_eq!(text(&back), kept);
        assert_eq!(back.runs[0].1.values, [0.1 + 0.2]);
        assert!(read(&problem, "").is_none());
        assert!(read(&problem, kept.lines().next().unwrap()).is_none());
        problem.checks.push(Check::zero("balance", 1e-9));
        assert!(read(&problem, &kept).is_none(), "another check");
    }
}
