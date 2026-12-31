// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheared cloth: against plies worked out by hand, and back to the cloth.

use crate::cloth::{crossed, half_ply};
use crate::failure::Criterion;
use crate::test_materials::{close, fabric};
use crate::{Lamina, Laminate, Layer, Loads, Stack, Surroundings};

/// Fibres 230000, 15000, 20000 MPa and 0.2 in resin of 3500 MPa and 0.35, with
/// this share of fibres, by the plain rules of mixture.
fn ply(share: f64) -> Lamina {
    let rest = 1.0 - share;
    let resin = 3500.0 / 2.7;
    Lamina::new(
        share * 230e3 + rest * 3500.0,
        1.0 / (share / 15e3 + rest / 3500.0),
        share * 0.2 + rest * 0.35,
        1.0 / (share / 20e3 + rest / resin),
    )
}

#[test]
fn threads_that_close_stiffen_the_long_diagonal() {
    // Thickness held: the share of the fibres grows as the cloth is sheared.
    for (degrees, along, across, shear) in [
        (0.0f64, 9909.232, 9909.232, 32_833.297),
        (20.0, 22_533.260, 7201.986, 31_138.591),
        (40.0, 70_502.018, 8210.271, 26_658.639),
    ] {
        let half = ply(0.55 / degrees.to_radians().cos());
        // The angle between the threads gets smaller: axis 1 is the long one.
        let own = crossed(&half, -degrees.to_radians());
        close(own.e1, along, 1e-6);
        close(own.e2, across, 1e-6);
        close(own.g12, shear, 1e-6);
    }
}

fn laid(shear: f64, angle: f64) -> Laminate {
    let layer = Layer {
        shear,
        ..Layer::new(0, angle)
    };
    Laminate::new(&Stack::new(vec![layer]), &[fabric()]).unwrap()
}

#[test]
fn threads_at_a_right_angle_give_the_cloth_back() {
    let (woven, own) = (laid(0.0, 30.0), laid(1e-5, 30.0));
    let (a, b) = (woven.stiffness().a, own.stiffness().a);
    for i in 0..3 {
        for j in 0..3 {
            assert!((a[i][j] - b[i][j]).abs() < 1e-5 * a[0][0], "{i} {j}");
        }
    }
    // The strengths as well, in every direction.
    let around = Surroundings::default();
    for loads in [
        Loads::forces(10.0, 0.0, 0.0),
        Loads::forces(0.0, -10.0, 0.0),
        Loads::forces(3.0, 2.0, 10.0),
    ] {
        let of = |l: &Laminate| {
            let v = l.reserves(&loads, &around, Criterion::Puck).unwrap();
            v.critical().unwrap().reserve
        };
        close(of(&own).factor, of(&woven).factor, 1e-4);
        assert_eq!(of(&own).mode, of(&woven).mode);
    }
}

#[test]
fn turned_over_it_is_the_same_cloth() {
    let layer = Layer {
        shear: 25.0,
        ..Layer::new(0, 30.0)
    };
    let stack = Stack::new(vec![layer]);
    let of = |s: &Stack| Laminate::new(s, &[fabric()]).unwrap().stiffness().a;
    let (a, b) = (of(&stack), of(&stack.flipped()));
    // Seen from the other side only the sign of what couples to shear changes.
    close(b[0][0], a[0][0], 1e-9);
    close(b[1][1], a[1][1], 1e-9);
    close(b[0][2], -a[0][2], 1e-9);
}

#[test]
fn warp_and_weft_that_differ_stay_as_woven() {
    let mut one_way = fabric();
    one_way.lamina.e2 = 20e3;
    assert!(half_ply(&one_way.lamina).is_none());
    assert!(one_way.stays_woven(20.0) && !one_way.stays_woven(0.0));
    assert!(!fabric().stays_woven(20.0));
}

#[test]
fn resin_that_shrinks_presses_the_fibres() {
    let mut own = crate::test_materials::carbon();
    own.lamina = own.lamina.with_shrink(0.0, -0.003);
    let l = Laminate::new(&Stack::of(0, &[0.0, 90.0, 90.0, 0.0]), &[own]).unwrap();
    let around = Surroundings {
        shrunk: true,
        ..Surroundings::default()
    };
    let r = l.response(&Loads::default(), &around).unwrap();
    let states = l.states(&r, &around);
    assert!(states[1].stress[0] < 0.0 && states[1].stress[1] > 0.0);
    // Without the cure nothing is there.
    let dry = Surroundings::default();
    let r = l.response(&Loads::default(), &dry).unwrap();
    assert!(r.strain.iter().all(|e| *e == 0.0));
}
