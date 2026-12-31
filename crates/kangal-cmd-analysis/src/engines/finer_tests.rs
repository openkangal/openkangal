// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

const ASKED: Refinement = Refinement::USUAL;

#[test]
fn what_was_reached_needs_no_words() {
    assert_eq!(words_of(&Ending::Reached, ASKED, Some(4.0)), None);
}

#[test]
fn what_was_not_reached_is_said_with_what_is_left() {
    let said = |ending, left| words_of(&ending, ASKED, left).unwrap();
    let error = said(Ending::Rounds, Some(7.25));
    assert!(error.contains("4 meshes") && error.contains("the wanted error is not reached"));
    // The error is small enough: then it was the value.
    assert!(said(Ending::Rounds, Some(4.0)).contains("still changes"));
    assert!(said(Ending::TooMany(1234), Some(7.0)).contains("1234 nodes"));
    let failed = said(Ending::Failed(AnalysisError::Solve("no".into())), Some(7.0));
    assert!(failed.contains("solution: no") && failed.contains("7.0 %"));
    assert!(said(Ending::NotEstimated, None).contains("not made finer"));
}

#[test]
fn an_error_of_a_shape_is_half_its_square_in_a_frequency() {
    let frequency = Values::Frequency(crate::analysis::FrequencyValues {
        mass: 1.0,
        modes: Vec::new(),
    });
    assert!(too_high(&frequency, 10.0).unwrap().contains("0.50 %"));
    assert_eq!(too_high(&Values::Static(Default::default()), 10.0), None);
}
