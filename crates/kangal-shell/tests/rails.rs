// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holding along directions of their own is holding along the axes, turned.

use glam::{DMat3, DVec3};
use kangal_shell::grid::{grid, Cells};
use kangal_shell::*;

/// A plate pressed and pulled, its edge x = 0 on rails, at some angle in space;
/// back in the first axes.
fn answer(turn: DMat3, by_axes: bool) -> (Vec<DVec3>, DVec3) {
    let mut m = Model {
        layers: vec![Layers::even(2.0, Ply::even(210_000.0, 0.3, 0.0))],
        ..Model::default()
    };
    let along = turn * DVec3::X;
    let at = |s: f64, t: f64| turn * DVec3::new(60.0 * s, 40.0 * t, 0.0);
    grid(&mut m, [6, 4], Cells::Triangles, 0, |_| along, at).unwrap();
    for n in 0..5u32 {
        let place = Place::Point(7 * n);
        // The first point is held along its edge too; the edge is lifted.
        for (k, value) in [(0, 0.0), (1, 0.0), (2, 0.1), (4, 0.0)] {
            if k == 1 && n > 0 {
                continue;
            }
            if by_axes {
                m.holds.push(Hold {
                    place,
                    unknown: k,
                    value,
                });
            } else {
                m.rails.push(Rail {
                    place,
                    turn: k > 2,
                    direction: turn * DVec3::AXES[k % 3],
                    value,
                });
            }
        }
    }
    let load = Load::Force {
        place: Place::Point(34),
        force: turn * DVec3::new(300.0, 50.0, -20.0),
        moment: DVec3::ZERO,
    };
    let r = m.rest(&[vec![load]], &|| false).unwrap().remove(0);
    assert!(r.unbalanced < 1e-8, "{}", r.unbalanced);
    let back = turn.transpose();
    let moved = (0..35).map(|n| back * r.at(Place::Point(n)).unwrap()[0]);
    (moved.collect(), back * r.support)
}

#[test]
fn a_turned_model_on_rails_does_the_same() {
    let (want, support) = answer(DMat3::IDENTITY, true);
    let turn = DMat3::from_axis_angle(DVec3::new(1.0, -2.0, 0.7).normalize(), 0.9);
    for turn in [DMat3::IDENTITY, turn] {
        let (got, own) = answer(turn, false);
        let largest = want.iter().map(|u| u.length()).fold(0.0, f64::max);
        for (a, b) in got.iter().zip(&want) {
            assert!(a.distance(*b) < 1e-6 * largest, "{a} for {b}");
        }
        assert!(own.distance(support) < 1e-4, "{own} for {support}");
    }
}

#[test]
fn rails_that_contradict_each_other_are_refused() {
    let mut m = Model {
        points: vec![DVec3::ZERO],
        ..Model::default()
    };
    for value in [0.0, 1.0] {
        m.rails.push(Rail {
            place: Place::Point(0),
            turn: false,
            direction: DVec3::new(1.0, 1.0, 0.0),
            value,
        });
    }
    let e = m.rest(&[vec![]], &|| false).unwrap_err();
    assert_eq!(e, ShellError::TiedTwice(Place::Point(0)));
}
