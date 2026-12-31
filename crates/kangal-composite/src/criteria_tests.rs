// SPDX-License-Identifier: AGPL-3.0-or-later
//! LaRC03 at the values of its report, and all criteria side by side.

use crate::failure::{exposure, held_strengths, Criterion, Mode};
use crate::test_materials::{carbon, close, fabric};
use crate::{
    CompositeError, Kind, Lamina, Laminate, Loads, PlyMaterial, Stack, Strength, Surroundings,
};

/// Glass in epoxy of the round of failure theories. The ratio of the energies
/// is chosen: 0.3.
fn glass() -> PlyMaterial {
    let own = Lamina::new(53_480.0, 17_700.0, 0.278, 5830.0);
    let mut m = PlyMaterial::new("Glass", Kind::OneDirection, 0.2, own);
    m.strength = Some(Strength {
        pull1: 1140.0,
        push1: 570.0,
        pull2: 36.0,
        push2: 138.0,
        shear12: 61.0,
        between: None,
    });
    m.toughness = Some([0.3, 1.0]);
    m
}

const LARC: Criterion = Criterion::Larc03 { held: false };

#[test]
fn shear_under_pressure_is_that_of_the_formulas() {
    for (across, shear) in [
        (20.0, 43.925_020),
        (0.0, 61.0),
        (-40.0, 74.456_210),
        (-80.0, 87.912_421),
        (-120.0, 73.766_289),
    ] {
        let own = exposure(LARC, &glass(), [0.0, across, shear]).unwrap();
        close(own.value, 1.0, 1e-6);
    }
    let own = exposure(LARC, &glass(), [0.0, -120.0, 73.766_289]).unwrap();
    assert_eq!(own.mode, Mode::BetweenFibresC { crack: 51.0 });
}

#[test]
fn it_gives_its_own_strengths_back() {
    for (stress, mode) in [
        ([1140.0, 0.0, 0.0], Mode::FibrePull),
        ([-570.0, 0.0, 0.0], Mode::FibresKink),
        ([0.0, 36.0, 0.0], Mode::BetweenFibresA),
        ([0.0, -138.0, 0.0], Mode::BetweenFibresC { crack: 53.0 }),
    ] {
        let own = exposure(LARC, &glass(), stress).unwrap();
        close(own.value, 1.0, 1e-6);
        assert_eq!(own.mode, mode);
        // The factor on a tenth of it is ten.
        let small = exposure(LARC, &glass(), stress.map(|s| 0.1 * s)).unwrap();
        close(small.value, 0.1, 1e-6);
    }
}

#[test]
fn a_thin_layer_between_others_is_held() {
    let mut own = glass();
    own.toughness = Some([0.2, 0.8]);
    let [pull, shear] = held_strengths(&own, 0.2).unwrap();
    close(pull, 150.331_831, 1e-6);
    close(shear, 243.688_105, 1e-6);
    // Only between others: outside it has its plain strength.
    let l = Laminate::new(&Stack::of(0, &[0.0, 90.0, 0.0]), &[own]).unwrap();
    let factor = |held| {
        let by = Criterion::Larc03 { held };
        let loads = Loads::forces(10.0, 0.0, 0.0);
        let v = l.reserves(&loads, &Surroundings::default(), by).unwrap();
        v.layers
            .iter()
            .map(|r| r.reserve.factor)
            .collect::<Vec<_>>()
    };
    let (plain, held) = (factor(false), factor(true));
    close(held[0], plain[0], 1e-9);
    assert!(held[1] > 2.0 * plain[1], "{held:?} {plain:?}");
}

#[test]
fn a_criterion_without_its_strengths_says_so() {
    let materials = [carbon(), fabric()];
    let l = Laminate::new(&Stack::read("[0/45:2/90]s", 0).unwrap(), &materials).unwrap();
    let loads = Loads::forces(100.0, 0.0, 0.0);
    let all = l.by_all(&loads, &Surroundings::default()).unwrap();
    assert_eq!(all.len(), Criterion::USUAL.len());
    for own in &all {
        match own.criterion {
            Criterion::Larc03 { held: true } => {
                assert!(matches!(own.found, Err(CompositeError::Missing { .. })));
            }
            _ => assert!(matches!(own.found, Ok(Some(_))), "{own:?}"),
        }
    }
    // Cloth is judged by another one, and that one is named.
    let l = Laminate::new(&Stack::of(1, &[0.0]), &materials).unwrap();
    let all = l.by_all(&loads, &Surroundings::default()).unwrap();
    let Ok(Some((_, by))) = &all[0].found else {
        panic!("Puck answers");
    };
    assert_eq!(all[0].criterion, Criterion::Puck);
    assert_eq!(*by, Criterion::LargestStress);
}
