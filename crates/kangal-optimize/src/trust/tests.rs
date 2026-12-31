// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::sampling::spread;

fn two() -> Vec<Variable> {
    vec![Variable::new("a", 0.0, 10.0), Variable::new("b", -1.0, 1.0)]
}

/// `count` even places in two inputs.
fn even(count: usize) -> Vec<Vec<f64>> {
    let mut random = Random::new(4);
    let drawn = spread(count, 2, &[], &mut random);
    let at = |p: Vec<f64>| vec![10.0 * p[0], 2.0 * p[1] - 1.0];
    drawn.into_iter().map(at).collect()
}

fn law(p: &[f64]) -> f64 {
    3.0 + 0.5 * p[0] - 2.0 * p[1] + 0.1 * p[0] * p[0] + 0.7 * p[0] * p[1]
}

/// The closed way is the same as fitting anew without the runs.
#[test]
fn a_run_left_out_is_foretold_as_by_a_new_fit() {
    let at = even(14);
    let values: Vec<f64> = (at.iter().enumerate())
        .map(|(n, p)| law(p) + 0.3 * (n as f64 * 1.7).sin())
        .collect();
    let all = Trust::of(&two(), &at, &values, Fit::Square, 1).unwrap();
    for n in 0..at.len() {
        let without = |v: usize| v != n;
        let own: Vec<usize> = (0..at.len()).filter(|v| without(*v)).collect();
        let p: Vec<Vec<f64>> = own.iter().map(|v| at[*v].clone()).collect();
        let v: Vec<f64> = own.iter().map(|v| values[*v]).collect();
        let anew = Trust::of(&two(), &p, &v, Fit::Square, 1).unwrap();
        let off = anew.value(&at[n]) - all.foretold()[n];
        assert!(off.abs() < 1e-9, "{n}: {off}");
    }
}

#[test]
fn a_square_law_comes_back() {
    let at = even(12);
    let values: Vec<f64> = at.iter().map(|p| law(p)).collect();
    let own = Trust::of(&two(), &at, &values, Fit::Square, 2).unwrap();
    assert!(own.explained() > 1.0 - 1e-12 && own.level() == Level::Good);
    assert!((own.value(&[2.5, 0.25]) - law(&[2.5, 0.25])).abs() < 1e-9);
    let course = own.course(&[2.5, 0.25], 0, 4);
    assert_eq!(course.len(), 5);
    assert!((course[4][1] - law(&[10.0, 0.25])).abs() < 1e-9);
    assert!(own.unseen().is_empty());
}

/// A sum of two straight inputs: the shares are the squares of their
/// changes, 1 to 4.
#[test]
fn the_shares_of_a_plane() {
    let at = even(8);
    let values: Vec<f64> = at.iter().map(|p| 0.1 * p[0] + p[1]).collect();
    let own = Trust::of(&two(), &at, &values, Fit::Straight, 1).unwrap();
    let s = own.shares();
    assert!((s.own[0] - 0.2).abs() < 0.02 && (s.total[1] - 0.8).abs() < 0.02);
}

#[test]
fn a_smooth_course_is_foretold() {
    let at = even(24);
    let values: Vec<f64> = at
        .iter()
        .map(|p| (0.4 * p[0]).sin() + p[1] * p[1])
        .collect();
    let own = Trust::of(&two(), &at, &values, Fit::Smooth, 1).unwrap();
    assert!(own.level() == Level::Good, "{}", own.explained());
}

#[test]
fn values_without_a_law_are_not_believed() {
    let at = even(20);
    let mut random = Random::new(9);
    let values: Vec<f64> = at.iter().map(|_| random.sway()).collect();
    let own = Trust::of(&two(), &at, &values, Fit::Straight, 1).unwrap();
    assert_eq!(own.level(), Level::No);
}

#[test]
fn runs_that_cannot_tell_are_refused() {
    let v = two();
    let step: Vec<Vec<f64>> = (0..8)
        .map(|n| vec![n as f64, 0.2 * n as f64 - 0.8])
        .collect();
    let values: Vec<f64> = step.iter().map(|p| law(p)).collect();
    let of = |at: &[Vec<f64>], values: &[f64], fit| Trust::of(&v, at, values, fit, 1).err();
    assert_eq!(
        of(&step, &values, Fit::Straight),
        Some(NoTrust::Together(vec![0, 1]))
    );
    assert_eq!(
        of(&even(8), &[2.0; 8], Fit::Smooth),
        Some(NoTrust::Constant)
    );
    assert_eq!(
        of(&even(6), &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0], Fit::Square),
        Some(NoTrust::TooFew { needed: 7 })
    );
    let still: Vec<Vec<f64>> = (0..8).map(|n| vec![n as f64, 0.5]).collect();
    assert_eq!(
        of(&still, &values, Fit::Smooth),
        Some(NoTrust::Unchanged(1))
    );
}

/// One input at a time from the middle: what they do together is not seen.
#[test]
fn a_star_does_not_show_joint_effects() {
    let at: Vec<Vec<f64>> = [
        [5.0, 0.0],
        [0.0, 0.0],
        [2.0, 0.0],
        [10.0, 0.0],
        [5.0, -1.0],
        [5.0, 0.4],
        [5.0, 1.0],
    ]
    .map(|p| p.to_vec())
    .to_vec();
    let values: Vec<f64> = at.iter().map(|p| law(p)).collect();
    let own = Trust::of(&two(), &at, &values, Fit::Straight, 1).unwrap();
    assert_eq!(own.unseen(), [[0, 1]]);
}

#[test]
fn a_choice_beside_a_range() {
    let v = [Variable::new("a", 0.0, 1.0), Variable::of_choices("m", 3)];
    let mut at = Vec::new();
    for a in [0.0, 0.3, 0.7, 1.0] {
        at.extend((0..3).map(|m| vec![a, f64::from(m)]));
    }
    let shift = [0.0, 5.0, 2.0];
    let values: Vec<f64> = at.iter().map(|p| p[0] + shift[p[1] as usize]).collect();
    let own = Trust::of(&v, &at, &values, Fit::Straight, 1).unwrap();
    assert!((own.value(&[0.5, 1.0]) - 5.5).abs() < 1e-9);
    let s = own.shares();
    assert!(s.total[1] > 0.9 && s.total[0] < 0.1);
}
