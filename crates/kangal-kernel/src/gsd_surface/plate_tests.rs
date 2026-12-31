// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heights of least bend against exact solutions.

use super::*;
use std::f64::consts::TAU;

fn square(half: f64, spans: usize) -> Square {
    Square {
        centre: DVec2::ZERO,
        half,
        spans,
    }
}

/// The opening of a ball of radius 30, 15.803 wide and 4.5 deep: with place and
/// slope the least bend gives `a r^2`, with the bend too the least change of it
/// `a r^2 + b r^4`. The round border cuts through the spans of the net, and what
/// lies inside is told at the points of the rule only: on 16 spans that alone
/// takes 0.025 of the height, on 24 it takes 0.001.
#[test]
fn an_opening_in_a_ball() {
    let c: f64 = (900.0_f64 - 25.5 * 25.5).sqrt();
    let (slope, bend) = (c / 25.5, 900.0 / 25.5_f64.powi(3));
    for (least, high) in [(Least::Bend, 4.897), (Least::Rate, 4.427)] {
        let mut wishes = Vec::new();
        for k in 0..80 {
            let way = DVec2::from_angle(TAU * f64::from(k) / 80.0);
            // Falling outwards from the middle.
            for (across, value) in [(0, 0.0), (1, -slope), (2, -bend)] {
                if across < 2 || least == Least::Rate {
                    wishes.push(Wish {
                        at: way * c,
                        way,
                        across,
                        value,
                        weight: 1.0,
                    });
                }
            }
        }
        let inside = |p: DVec2| p.length() < c;
        let plate = Plate::new(square(1.05 * c, 24), least, &inside, &wishes).unwrap();
        let z = plate.height(DVec2::ZERO);
        assert!((z - high).abs() < 0.02, "{least:?}: {z}");
    }
}

/// Three sides at the same height, the fourth free: flat all over.
#[test]
fn a_free_side_stays_flat() {
    let mut wishes = Vec::new();
    for k in 0..15 {
        let t = -20.0 + 40.0 * f64::from(k) / 14.0;
        for at in [
            DVec2::new(-20.0, t),
            DVec2::new(t, -20.0),
            DVec2::new(t, 20.0),
        ] {
            wishes.push(Wish {
                at,
                way: DVec2::X,
                across: 0,
                value: 3.0,
                weight: 1.0,
            });
        }
    }
    let plate = Plate::new(square(20.0, 8), Least::Bend, &|_| true, &wishes).unwrap();
    for at in [DVec2::new(20.0, 0.0), DVec2::ZERO, DVec2::new(20.0, 9.0)] {
        assert!((plate.height(at) - 3.0).abs() < 1e-6);
    }
    let up = DVec3::Z;
    let sheet = plate.sheet(DVec3::X, DVec3::X, DVec3::Y, up).unwrap();
    let p = sheet.eval(DVec2::new(5.0, -7.0));
    assert!(p.distance(DVec3::new(6.0, -7.0, 3.0)) < 1e-6);
}
