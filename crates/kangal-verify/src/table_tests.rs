// SPDX-License-Identifier: AGPL-3.0-or-later
//! The document from made-up studies.

use super::*;
use crate::{Input, Method, Physics, Run};

fn made_up(values: [f64; 2]) -> Study {
    let sizes: &'static [f64] = &[4.0, 2.0];
    Study {
        problem: Problem {
            id: "made-up",
            title: "Made up, twice",
            physics: Physics::Static,
            about: "A test.",
            source: Source::ClosedForm("nothing"),
            inputs: vec![Input::new("length", 60.0, "mm")],
            checks: vec![Check::exact("stress", "MPa", 100.0, 0.02)],
            status: Status::Solved(Method {
                sizes,
                judged_from: 1,
                solve: |_| unreachable!(),
            }),
        },
        runs: (sizes.iter().zip([100, 800]).zip(values))
            .map(|((&size, elements), v)| {
                let run = Run {
                    elements,
                    nodes: 2 * elements,
                    values: vec![v],
                };
                (size, run)
            })
            .collect(),
        judged_from: 1,
    }
}

#[test]
fn a_study_becomes_rows() {
    let mut waiting = made_up([0.0; 2]).problem;
    waiting.title = "Made up, waiting";
    waiting.status = Status::Open("a solver");
    let text = render(&[made_up([104.0, 101.0])], &[waiting]);
    for line in [
        "| [Made up, twice](#made-up-twice) | Static | 1 % | 2 % | passed |",
        "Inputs: length 60 mm.",
        "| Size (mm) | Elements | Nodes | stress (MPa) |",
        "| 4 | 100 | 200 | 104 (4 %) |",
        "| 2* | 800 | 1600 | 101 (1 %) |",
        "| **Reference** | | | 100 |",
        "| **Accepted** | | | 2 % |",
        "| **Order** | | | 2.0 |",
        "| Made up, waiting | Static | stress | 100 MPa | nothing | a solver |",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}\n{text}");
    }
    assert!(!text.contains("FAILED"));
}

#[test]
fn a_wrong_result_is_plain_to_see() {
    let text = render(&[made_up([104.0, 103.0])], &[]);
    assert_eq!(text.matches("**FAILED**").count(), 2);
}

#[test]
fn numbers_have_five_digits() {
    for (v, want) in [
        (0.0, "0"),
        (210_000.0, "210000"),
        (1.919_619, "1.9196"),
        (-1440.0, "-1440"),
        (0.004_539_683, "0.0045397"),
        (1.142_857e-4, "1.1429e-4"),
        (84_581.6, "84582"),
    ] {
        assert_eq!(number(v), want);
    }
    assert_eq!(percent(0.01234), "1.234 %");
    assert_eq!(percent(3e-10), "3e-8 %");
    assert_eq!(percent(0.0), "0 %");
}
