// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use Input::{Choice, Range};

const MOST: usize = 500;

fn plan(kind: Kind, runs: usize) -> Plan {
    Plan {
        kind,
        runs,
        seed: 1,
        middle: false,
    }
}

fn count(kind: Kind, inputs: usize) -> usize {
    let own = plan(kind, 1).laid(&vec![Range; inputs], MOST).unwrap();
    own.runs.len()
}

/// The numbers of runs of the open handbook, without repeats of the middle
/// (tables 5.3.3.6.1 and 5.3.3.6.2, and Box and Behnken 1960).
#[test]
fn the_plans_have_the_known_numbers_of_runs() {
    assert_eq!([1, 2, 3, 5].map(|n| count(Kind::Star, n)), [3, 5, 7, 11]);
    assert_eq!(
        [1, 2, 3, 8].map(|n| count(Kind::Corners, n)),
        [2, 4, 8, 256]
    );
    let both = [2, 3, 4, 5, 6].map(|n| count(Kind::CornersStar, n));
    assert_eq!(both, [9, 15, 25, 16 + 11, 32 + 13]);
    let edges = [3, 4, 5, 6, 7].map(|n| count(Kind::EdgeMiddles, n));
    assert_eq!(edges, [12, 24, 40, 48, 56]);
}

/// Corners, star and middle of two inputs, as the handbook has them for the
/// kind whose star stands on the sides.
#[test]
fn the_points_of_corners_and_star() {
    let own = plan(Kind::CornersStar, 1).laid(&[Range, Range], MOST);
    let known = [
        [0.0, 0.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [1.0, 1.0],
        [0.5, 0.5],
        [0.0, 0.5],
        [1.0, 0.5],
        [0.5, 0.0],
        [0.5, 1.0],
    ];
    assert_eq!(own.unwrap().runs, known);
}

/// Each input goes to its ends as often as every other, and with seven each
/// pair does so together just as often.
#[test]
fn the_edges_are_balanced() {
    for inputs in 3..=7 {
        let runs = edges(inputs).unwrap();
        let moved = |i: usize| runs.iter().filter(|r| r[i] != 0.5).count();
        assert!((1..inputs).all(|i| moved(i) == moved(0)), "{inputs}");
    }
    let runs = edges(7).unwrap();
    for a in 0..7 {
        for b in 0..a {
            let both = runs.iter().filter(|r| r[a] != 0.5 && r[b] != 0.5);
            assert_eq!(both.count(), 8);
        }
    }
}

#[test]
fn a_part_of_the_corners_says_what_it_leaves_open() {
    let of = |runs| {
        plan(Kind::PartCorners, runs)
            .laid(&[Range; 6], MOST)
            .unwrap()
    };
    let small = of(3);
    assert_eq!((small.runs.len(), small.resolution), (8, Some(3)));
    let half = of(30);
    assert_eq!((half.runs.len(), half.resolution), (32, Some(6)));
    let all = of(64);
    assert_eq!((all.runs.len(), all.resolution), (64, None));
}

#[test]
fn an_even_cover_has_every_part_of_every_range() {
    let own = plan(Kind::Even, 12)
        .laid(&[Range, Choice(3), Range], MOST)
        .unwrap();
    for i in [0, 2] {
        let mut all: Vec<usize> = own.runs.iter().map(|r| (r[i] * 12.0) as usize).collect();
        all.sort_unstable();
        assert_eq!(all, (0..12).collect::<Vec<_>>());
    }
    for c in 0..3 {
        let with = own.runs.iter().filter(|r| r[1] == f64::from(c));
        assert_eq!(with.count(), 4);
    }
    let other = Plan {
        seed: 2,
        ..plan(Kind::Even, 12)
    };
    assert_ne!(own, other.laid(&[Range, Choice(3), Range], MOST).unwrap());
}

#[test]
fn choices_go_with_every_plan() {
    let inputs = [Choice(3), Range, Range];
    let corners = plan(Kind::Corners, 1).laid(&inputs, MOST).unwrap();
    assert_eq!(corners.runs.len(), 12);
    assert_eq!(corners.runs[4], [1.0, 0.0, 0.0]);
    let star = plan(Kind::Star, 1).laid(&inputs, MOST).unwrap();
    assert_eq!(star.runs.len(), 5 + 2);
    assert_eq!(star.runs[6], [2.0, 0.5, 0.5]);
    let alone = plan(Kind::Corners, 1).laid(&[Choice(3), Choice(2)], MOST);
    assert_eq!(alone.unwrap().runs.len(), 6);
}

#[test]
fn what_cannot_be_is_told() {
    let of = |kind, inputs: usize| plan(kind, 1).laid(&vec![Range; inputs], MOST).err();
    assert_eq!(of(Kind::Star, 0), Some(PlanError::NoInput));
    assert_eq!(of(Kind::Corners, 9), Some(PlanError::TooMany));
    assert_eq!(of(Kind::EdgeMiddles, 2), Some(PlanError::EdgesFor));
    assert_eq!(of(Kind::EdgeMiddles, 8), Some(PlanError::EdgesFor));
    assert_eq!(
        plan(Kind::Even, 0).laid(&[Range], MOST).err(),
        Some(PlanError::NoRuns)
    );
}
