// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::failure::{Criterion, Mode};
use crate::progressive::Rests;
use crate::test_materials::{carbon, close, foam, thin_carbon};
use crate::{Laminate, Layer, Loads, Stack, Surroundings};

const NONE: Surroundings = Surroundings {
    warmer: 0.0,
    moisture: 0.0,
    shrunk: false,
};

/// [0/90/0] of 5 mm: the middle layer cracks, then the fibres along the load
/// carry everything: 2 * 5 mm * 1500 MPa.
#[test]
fn fibres_along_the_load_carry_last() {
    let l = Laminate::new(&Stack::of(0, &[0.0, 90.0, 0.0]), &[carbon()]).unwrap();
    let gone = Rests {
        matrix: 1e-5,
        fibre: 1e-5,
    };
    let loads = Loads::forces(1.0, 0.0, 0.0);
    let course = l
        .failures(&loads, &NONE, Criterion::LargestStress, gone)
        .unwrap();
    let first = course.first().unwrap();
    assert_eq!((first.layer, first.mode), (1, Mode::AcrossPull));
    close(first.factor, 40.0 / 5.472139550e-3, 1e-7);
    close(course.last_factor().unwrap(), 15_000.0, 1e-3);
    let broken = course.failures.iter().filter(|f| f.mode == Mode::FibrePull);
    assert!(broken.count() >= 2);
}

#[test]
fn first_failure_is_that_of_the_reserve() {
    let stack = Stack::of(0, &[45.0, -45.0, 0.0, 90.0]).mirrored(false);
    let l = Laminate::new(&stack, &[thin_carbon()]).unwrap();
    let cooled = Surroundings {
        warmer: -100.0,
        moisture: 0.0,
        shrunk: false,
    };
    let loads = Loads::forces(100.0, 0.0, 20.0);
    for c in [Criterion::Puck, Criterion::Hashin, Criterion::TSAI_WU] {
        let course = l.failures(&loads, &cooled, c, Rests::default()).unwrap();
        let verdict = l.reserves(&loads, &cooled, c).unwrap();
        let first = course.first().unwrap();
        close(
            first.factor,
            verdict.critical().unwrap().reserve.factor,
            1e-9,
        );
        // The height of the load never sinks, and the end is above the start.
        let reached: Vec<f64> = course.failures.iter().map(|f| f.reached).collect();
        assert!(reached.windows(2).all(|w| w[0] <= w[1]));
        assert!(course.last_factor().unwrap() > 1.3 * first.factor, "{c:?}");
        assert!(course.failures.len() <= 2 * 8);
    }
}

#[test]
fn a_core_is_left_alone_and_rests_are_checked() {
    let stack = Stack::new(vec![
        Layer::new(0, 0.0),
        Layer::new(1, 0.0),
        Layer::new(0, 0.0),
    ]);
    let l = Laminate::new(&stack, &[thin_carbon(), foam()]).unwrap();
    let loads = Loads::forces(1.0, 0.0, 0.0);
    let run = |r| l.failures(&loads, &NONE, Criterion::Puck, r);
    let course = run(Rests::default()).unwrap();
    assert!(!course.failures.is_empty());
    assert!(course.failures.iter().all(|f| f.layer != 1));
    let zero = Rests {
        matrix: 0.0,
        fibre: 0.1,
    };
    assert!(run(zero).is_err());
}
