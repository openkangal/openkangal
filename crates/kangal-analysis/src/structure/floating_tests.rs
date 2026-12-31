// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the choice of pins and of the small equations.

use super::*;

fn frame() -> Frame {
    Frame {
        centre: DVec3::ZERO,
        radius: 10.0,
    }
}

/// Six motions of a body need six freedoms that stop them all.
#[test]
fn pins_stop_every_motion() {
    let shift = DVec3::AXES.map(|shift| Rigid {
        shift,
        turn: DVec3::ZERO,
    });
    let turn = DVec3::AXES.map(|turn| Rigid {
        shift: DVec3::ZERO,
        turn,
    });
    let motions: Vec<Rigid> = shift.into_iter().chain(turn).collect();
    let corner = |i: usize| {
        let side = |bit: usize| if (i >> bit) & 1 == 1 { 5.0 } else { -5.0 };
        DVec3::new(side(0), side(1), side(2))
    };
    let places: Vec<DVec3> = (0..8).map(corner).collect();
    let found = pins(&frame(), &motions, &places).unwrap();
    assert_eq!(found.len(), 6);
    // The rows of the pins are independent: every motion is found from them.
    let row = |(i, d): &(usize, DVec3)| -> Vec<f64> {
        let each = motions.iter();
        each.map(|m| m.at(&frame(), places[*i]).dot(*d)).collect()
    };
    let rows: Vec<Vec<f64>> = found.iter().map(row).collect();
    let wanted = [0.3, -1.0, 2.0, 0.5, 0.25, -0.75];
    let of = |r: &Vec<f64>| r.iter().zip(wanted).map(|(a, b)| a * b).sum::<f64>();
    let moved: Vec<f64> = rows.iter().map(of).collect();
    let back = solve(rows, moved).unwrap();
    for (a, b) in back.iter().zip(wanted) {
        assert!((a - b).abs() < 1e-9, "{back:?}");
    }
}

/// A line of places cannot stop a turn about itself.
#[test]
fn a_line_stops_no_turn_about_itself() {
    let about = Rigid {
        shift: DVec3::ZERO,
        turn: DVec3::X,
    };
    let along = Rigid {
        shift: DVec3::X,
        turn: DVec3::ZERO,
    };
    let places = [DVec3::ZERO, DVec3::X, 2.0 * DVec3::X];
    assert!(pins(&frame(), &[along, about], &places).is_err());
}

#[test]
fn equations_without_a_solution_say_so() {
    assert!(solve(vec![vec![1.0, 2.0], vec![2.0, 4.0]], vec![1.0, 3.0]).is_none());
    let found = solve(vec![vec![0.0, 2.0], vec![1.0, 1.0]], vec![4.0, 3.0]).unwrap();
    assert_eq!(found, vec![1.0, 2.0]);
}
