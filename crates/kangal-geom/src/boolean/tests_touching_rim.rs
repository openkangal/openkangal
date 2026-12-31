// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that touch the rim of the face they stand on from inside: the
//! crescent between two circles, pinched where they touch.

use super::{subtract, unite, BooleanResult};
use crate::brep::Solid;
use crate::curve::Curve;
use crate::measure::solid_properties;
use crate::testing::valid;
use crate::testing::{bx, cyl};
use std::f64::consts::PI;

fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

fn united(a: &Solid, b: &Solid) -> Solid {
    let r = unite(a, b);
    let r = r.unwrap_or_else(|e| panic!("{e}: {e:?}"));
    valid(&r, a, b).expect("a solid")
}

#[test]
fn an_eccentric_journal_touches_the_rim_of_its_disc() {
    let disc = cyl([0.0; 3], 16.5, 10.0);
    for radius in [2.0, 8.0, 13.5, 16.0, 16.4, 16.49] {
        for turn in [0.0, 0.7, PI] {
            let aside = 16.5 - radius;
            let at = [aside * f64::cos(turn), aside * f64::sin(turn), 10.0];
            let s = united(&disc, &cyl(at, radius, 30.0));
            let exact = PI * (16.5f64.powi(2) * 10.0 + radius * radius * 30.0);
            assert!((volume(&s) / exact - 1.0).abs() < 1e-9, "{radius}, {turn}");
            assert_eq!(s.lumps.len(), 1);
        }
    }
}

/// Two journals, both on the rim: the crescent is pinched twice.
#[test]
fn two_journals_touch_one_rim() {
    let disc = cyl([0.0; 3], 20.0, 8.0);
    let one = united(&disc, &cyl([12.0, 0.0, 8.0], 8.0, 20.0));
    let two = united(&one, &cyl([-11.0, 0.0, 8.0], 9.0, 15.0));
    let exact = PI * (400.0 * 8.0 + 64.0 * 20.0 + 81.0 * 15.0);
    assert!((volume(&two) / exact - 1.0).abs() < 1e-9);
}

/// The crescent cut across: its tips stay, each a corner of angle zero.
#[test]
fn a_crescent_with_free_tips_is_cut_and_joined() {
    let disc = cyl([0.0; 3], 16.5, 10.0);
    let stepped = united(&disc, &cyl([0.5, 0.0, 10.0], 16.0, 30.0));
    let slot = bx([-30.0, -3.0, 5.0], [60.0, 6.0, 60.0]);
    let r = subtract(&stepped, &slot).unwrap();
    let s = valid(&r, &stepped, &slot).unwrap();
    assert!(volume(&s) < volume(&stepped));
    let corner = bx([10.0, 0.0, -1.0], [20.0, 20.0, 12.0]);
    let r = subtract(&stepped, &corner).unwrap();
    valid(&r, &stepped, &corner).unwrap();
}

/// A boss that touches the edges of a square plate from inside.
#[test]
fn a_boss_as_wide_as_its_plate() {
    let plate = bx([-16.0, -16.0, 0.0], [32.0, 32.0, 6.0]);
    let r = unite(&plate, &cyl([0.0, 0.0, 6.0], 16.0, 20.0)).unwrap();
    let BooleanResult::Solid { solid, .. } = &r else {
        panic!()
    };
    let circles = (solid.edges.iter()).filter(|e| matches!(e.curve, Curve::Circle(_)));
    assert!(circles.count() >= 4);
    let exact = 32.0 * 32.0 * 6.0 + PI * 256.0 * 20.0;
    assert!((volume(solid) / exact - 1.0).abs() < 1e-9);
}
