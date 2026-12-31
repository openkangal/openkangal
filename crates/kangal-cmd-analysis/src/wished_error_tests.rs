// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two meshes with 12.5 and then 4 % left, against what was wished.

use super::*;
use crate::analysis::{Analysis, FrequencyValues, PassValue, Refinement, RoundValue, StaticValues};
use crate::test_words::words;

fn study(target: f64) -> Study {
    let mut study = Analysis::with_static_case().studies[0].clone();
    study.refine = Some(Refinement {
        target,
        ..Refinement::USUAL
    });
    study
}

fn of_static(errors: &[Option<f64>]) -> Solution {
    let pass = |error: &Option<f64>| PassValue {
        elements: 100,
        error: *error,
        max_displacement: 0.1,
        max_von_mises: 50.0,
    };
    let values = StaticValues {
        passes: errors.iter().map(pass).collect(),
        ..StaticValues::default()
    };
    Solution::new("a".into(), 10, 100, Values::Static(values))
}

fn of_modes(errors: &[Option<f64>]) -> Solution {
    let values = FrequencyValues {
        mass: 1.0,
        modes: Vec::new(),
    };
    let mut out = Solution::new("a".into(), 10, 100, Values::Frequency(values));
    let round = |error: &Option<f64>| RoundValue {
        nodes: 10,
        elements: 100,
        error: *error,
        value: None,
        change: None,
    };
    out.rounds = errors.iter().map(round).collect();
    out
}

#[test]
fn the_last_mesh_stands_beside_the_wish() {
    for of in [of_static, of_modes] {
        let done = of(&[Some(12.5), Some(4.0)]);
        assert_eq!(both(&study(5.0), &done), Some([5.0, 4.0]));
        let met = said(&words(), &study(5.0), &done).unwrap();
        assert!(met.contains("wished") && !met.contains("only"), "{met}");
        let missed = said(&words(), &study(2.0), &done).unwrap();
        assert!(missed.contains("only"), "{missed}");
    }
}

#[test]
fn without_a_refinement_or_an_error_there_is_no_row() {
    let done = of_static(&[Some(4.0)]);
    let plain = Analysis::with_static_case().studies[0].clone();
    assert_eq!(said(&words(), &plain, &done), None);
    for of in [of_static, of_modes] {
        assert_eq!(said(&words(), &study(5.0), &of(&[])), None);
        assert_eq!(said(&words(), &study(5.0), &of(&[Some(9.0), None])), None);
    }
}
