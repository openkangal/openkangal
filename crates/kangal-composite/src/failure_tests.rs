// SPDX-License-Identifier: AGPL-3.0-or-later
//! The criteria at points that are known, and what every one must do.

use crate::failure::{between_layers, exposure, Criterion, Mode, Slopes};
use crate::test_materials::{carbon, close, fabric, thin_carbon};
use crate::{CompositeError, Laminate, Loads, Place, Stack, Surroundings};

const ALL: [Criterion; 7] = [
    Criterion::LargestStress,
    Criterion::LargestStrain,
    Criterion::TsaiHill,
    Criterion::TSAI_WU,
    Criterion::Hashin,
    Criterion::Puck,
    Criterion::PuckWith(Slopes::GLASS),
];

fn at(c: Criterion, stress: [f64; 3]) -> f64 {
    exposure(c, &carbon(), stress).unwrap().value
}

#[test]
fn each_strength_alone_is_failure() {
    for c in ALL {
        for stress in [
            [1500.0, 0.0, 0.0],
            [-1500.0, 0.0, 0.0],
            [0.0, 40.0, 0.0],
            [0.0, -246.0, 0.0],
            [0.0, 0.0, 68.0],
            [0.0, 0.0, -68.0],
        ] {
            // The strains of the side contraction stay below their limits.
            close(at(c, stress), 1.0, 1e-9);
        }
        assert_eq!(at(c, [0.0; 3]), 0.0);
    }
}

#[test]
fn exposure_grows_in_proportion() {
    for c in ALL {
        for stress in [
            [300.0, 20.0, 30.0],
            [-800.0, -50.0, 40.0],
            [100.0, -150.0, -20.0],
            [0.0, -20.0, 60.0],
        ] {
            close(at(c, stress.map(|s| 2.5 * s)), 2.5 * at(c, stress), 1e-9);
        }
    }
}

#[test]
fn modes_carry_their_names() {
    let mode = |c, s| exposure(c, &carbon(), s).unwrap().mode;
    let puck = Criterion::Puck;
    assert_eq!(mode(puck, [1400.0, 1.0, 0.0]), Mode::FibrePull);
    assert_eq!(mode(puck, [0.0, 10.0, 30.0]), Mode::BetweenFibresA);
    assert_eq!(mode(puck, [0.0, -10.0, 60.0]), Mode::BetweenFibresB);
    let Mode::BetweenFibresC { crack } = mode(puck, [0.0, -200.0, 10.0]) else {
        panic!("a slanted crack");
    };
    // Tests show about 53 degrees for pressure alone.
    assert!((48.0..56.0).contains(&crack), "{crack}");
    assert_eq!(mode(Criterion::Hashin, [0.0, 0.0, 50.0]), Mode::AcrossPull);
}

/// The curves of Puck meet where the mode changes, and pressure across the
/// fibres first helps against shear.
#[test]
fn pucks_modes_meet() {
    let jump = |a: f64| {
        let e = |d: f64| {
            let (s, c) = (a + d).to_radians().sin_cos();
            at(Criterion::Puck, [0.0, 50.0 * c, 50.0 * s])
        };
        (e(0.01) - e(-0.01)).abs()
    };
    for n in 1..1800 {
        assert!(
            jump(0.1 * f64::from(n)) < 1e-3,
            "at {} degrees",
            0.1 * f64::from(n)
        );
    }
    let shear_at = |s2: f64| 68.0 / at(Criterion::Puck, [0.0, s2, 68.0]);
    assert!(shear_at(-30.0) > shear_at(0.0) && shear_at(0.0) > shear_at(10.0));
}

#[test]
fn reserve_stands_at_the_failure() {
    let stack = Stack::of(0, &[45.0, -45.0, 0.0, 90.0]).mirrored(false);
    let l = Laminate::new(&stack, &[thin_carbon()]).unwrap();
    let around = Surroundings {
        warmer: -100.0,
        moisture: 0.002,
        shrunk: false,
    };
    for loads in [
        Loads::forces(100.0, 20.0, -30.0),
        Loads::forces(-200.0, 0.0, 50.0),
        Loads::moments(3.0, 0.0, 1.0),
    ] {
        for c in ALL {
            let verdict = l.reserves(&loads, &around, c).unwrap();
            assert_eq!(verdict.layers.len(), 8);
            let critical = *verdict.critical().unwrap();
            let r = critical.reserve.factor;
            let grown = Loads {
                forces: loads.forces.map(|v| v * r),
                moments: loads.moments.map(|v| v * r),
            };
            let states = l.states(&l.response(&grown, &around).unwrap(), &around);
            let largest = states
                .iter()
                .map(|s| exposure(c, &thin_carbon(), s.stress).unwrap().value)
                .fold(0.0, f64::max);
            close(largest, 1.0, 1e-6);
        }
    }
}

#[test]
fn cooling_alone_can_fail_a_layer() {
    let l = Laminate::new(&Stack::of(0, &[0.0, 90.0, 0.0]), &[carbon()]).unwrap();
    let frozen = Surroundings {
        warmer: -400.0,
        moisture: 0.0,
        shrunk: false,
    };
    let v = l
        .reserves(
            &Loads::forces(1.0, 0.0, 0.0),
            &frozen,
            Criterion::LargestStress,
        )
        .unwrap();
    assert_eq!(v.critical().unwrap().reserve.factor, 0.0);
    let calm = l
        .reserves(&Loads::default(), &Surroundings::default(), Criterion::Puck)
        .unwrap();
    assert_eq!(calm.critical().unwrap().reserve.factor, f64::INFINITY);
}

#[test]
fn criteria_ask_for_what_they_need() {
    let refused = exposure(Criterion::Puck, &fabric(), [1.0, 0.0, 0.0]).unwrap_err();
    assert!(matches!(refused, CompositeError::OneDirectionOnly { .. }));
    close(
        exposure(Criterion::LargestStress, &fabric(), [0.0, 300.0, 0.0])
            .unwrap()
            .value,
        0.5,
        1e-12,
    );
    let mut bare = carbon();
    bare.strength = None;
    let refused = exposure(Criterion::TSAI_WU, &bare, [1.0; 3]).unwrap_err();
    assert_eq!(refused.to_string(), "Carbon has no strengths");
    let wild = Criterion::TsaiWu { interaction: 1.5 };
    assert!(exposure(wild, &carbon(), [1.0; 3]).is_err());
    let refused = between_layers(&fabric(), [1.0, 0.0]).unwrap_err();
    assert!(matches!(refused, CompositeError::Missing { .. }));
    let apart = between_layers(&carbon(), [34.0, 0.0]).unwrap();
    assert_eq!((apart.value, apart.mode), (0.5, Mode::LayersApart));
}

#[test]
fn bending_fails_the_outer_side() {
    let l = Laminate::new(&Stack::of(0, &[90.0, 0.0, 0.0, 90.0]), &[thin_carbon()]).unwrap();
    let v = l
        .reserves(
            &Loads::moments(10.0, 0.0, 0.0),
            &Surroundings::default(),
            Criterion::Puck,
        )
        .unwrap();
    let critical = v.critical().unwrap();
    // Positive moments pull the upper side.
    assert_eq!((critical.layer, critical.place), (3, Place::Top));
}
