// SPDX-License-Identifier: AGPL-3.0-or-later
//! When a field stands still, what is still missing, and the sizes that
//! follow from its mistakes.

use super::*;

fn round(elements: usize, change: Option<f64>) -> Round {
    Round {
        nodes: elements / 5,
        elements,
        error: None,
        value: None,
        change,
    }
}

#[test]
fn one_small_change_can_be_luck() {
    let refine = Refine {
        settles: Some(1.0),
        passes: 5,
        ..Refine::default()
    };
    let go = |rounds: &[Round], blind| go_on(&refine, rounds, blind, 0.5);
    let mut all = vec![round(100, None), round(300, Some(0.2))];
    assert_eq!(go(&all, false), Ok(0.5));
    all.push(round(900, Some(1.4)));
    all.push(round(2700, Some(0.5)));
    assert_eq!(go(&all, false), Ok(0.5));
    assert_eq!(go(&all, true), Err(Ending::NotEstimated));
    all.push(round(8100, Some(0.2)));
    assert_eq!(go(&all, false), Err(Ending::Reached));
    all[4].change = Some(1.2);
    assert_eq!(go(&all, false), Err(Ending::Rounds));
}

/// Twice the elements that were planned: the next plan is made up for that, and
/// stays so when the mesh after it is as planned.
#[test]
fn what_the_mesher_makes_too_much_is_made_up_for() {
    assert_eq!(over(1.0, 0.0, 100), 1.0);
    let known = over(1.0, 300.0, 600);
    assert_eq!(known, 2.0);
    assert_eq!(over(known, 1800.0, 1800), 2.0);
    // Never fewer elements than planned.
    assert_eq!(over(1.0, 300.0, 200), 1.0);
}

/// Eight times the elements with linear ones: the error falls to a quarter,
/// so a third of the last change is missing.
#[test]
fn what_is_missing_follows_from_the_last_change() {
    let all = [round(1000, None), round(8000, Some(3.0))];
    assert!((missing(&all, 1).unwrap() - 1.0).abs() < 1e-12);
    assert!((missing(&all, 2).unwrap() - 0.2).abs() < 1e-12);
    assert_eq!(missing(&all[1..], 1), None);
    assert_eq!(
        missing(&[round(1000, None), round(1010, Some(3.0))], 1),
        None
    );
}

/// Two elements far from each other, one of them wrong.
#[test]
fn the_wrong_element_becomes_smaller() {
    let nodes: Vec<V3> = [0.0, 100.0]
        .into_iter()
        .flat_map(|x| {
            [
                [x, 0.0, 0.0],
                [x + 1.0, 0.0, 0.0],
                [x, 1.0, 0.0],
                [x, 0.0, 1.0],
            ]
        })
        .collect();
    let tets = [[0, 1, 2, 3], [4, 5, 6, 7]];
    let on = Elements {
        nodes: &nodes,
        tets: &tets,
        region: &[0, 1],
    };
    let own = SizeLimits {
        step: STEP,
        ..SizeLimits::new(0.01, 1.3)
    };
    let found = sizes(&on, &[0.0, 4.0], &[own, own], 1, 0.5).unwrap().0;
    assert!(found.iter().all(|p| p.at.x > 50.0 && p.size < 1.0));
    // Nothing is wrong anywhere: nothing smaller is asked for.
    let same = sizes(&on, &[0.0, 0.0], &[own, own], 1, 0.5);
    assert!(same.is_none_or(|all| all.0.iter().all(|p| p.size >= 1.0)));
}

#[test]
fn a_matrix_is_measured_against_its_largest_entry() {
    let rows = vec![vec![[3.0, 4.0], [0.1, 0.0]], vec![[0.1, 0.0], [1.0, 0.0]]];
    let found = of_matrix(&rows);
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|f| f.against == 5.0));
    assert_eq!((found[0].value, found[0].aside), (3.0, 4.0));
}

#[test]
fn a_force_that_symmetry_takes_away_does_not_count() {
    let small = [glam::DVec3::new(1e-12, 0.0, 0.0)].into_iter();
    // 1 mJ in 100 mm: 0.01 N.
    let found = of_forces(small, 1e-3, 100.0);
    assert!((found[0].against - 0.01).abs() < 1e-15);
    assert_eq!(found.len(), 3);
}
