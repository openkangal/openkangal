// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural convection beyond what its formulas and its fluid are given for.

mod common;

use common::*;
use kangal_heat::*;

fn notes(surface: Surface, t: f64, around: f64) -> Vec<Note> {
    let mesh = block([0.0; 3], [10.0; 3], [1, 1, 1], true);
    let still = FaceAction::NaturalConvection {
        surface,
        fluid: Fluid::air(),
        around: around.into(),
    };
    let model = HeatModel {
        bodies: vec![body("Block", mesh, HeatMaterial::new(1e5))],
        conditions: vec![act("Hot", 0, "x0", held(t)), act("Air", 0, "x1", still)],
        ..HeatModel::default()
    };
    solve(&model).notes
}

#[test]
fn within_the_range_nothing_is_said() {
    let surface = Surface::Upright { height: 200.0 };
    assert_eq!(notes(surface, 400.0, 300.0), []);
    let ball = Surface::Ball { diameter: 50.0 };
    assert_eq!(notes(ball, 600.0, 300.0), []);
    // As warm as the air: nothing flows, whatever the formula.
    let level = Surface::LooksUp { size: 50.0 };
    assert_eq!(notes(level, 300.0, 300.0), []);
}

#[test]
fn beyond_it_the_user_hears() {
    let number = |surface| match notes(surface, 400.0, 300.0).as_slice() {
        [Note::OutsideFormula {
            condition,
            number: "Rayleigh",
            given,
            reached,
        }] if condition == "Air" => (*given, *reached),
        other => panic!("{other:?}"),
    };
    let (given, reached) = number(Surface::Upright { height: 1e4 });
    assert!(reached > 1e12 && given[1] == 1e12, "{reached}");
    let (given, reached) = number(Surface::LooksUp { size: 5.0 });
    assert!(reached < 1e4 && given[0] == 1e4, "{reached}");
    let (given, _) = number(Surface::LooksDown { size: 10.0 });
    assert_eq!(given[0], 1e5);
}

#[test]
fn air_that_is_too_cold() {
    let surface = Surface::Upright { height: 50.0 };
    let all = notes(surface, 90.0, 80.0);
    let [Note::OutsideFluid { given, reached, .. }] = all.as_slice() else {
        panic!("{all:?}");
    };
    assert_eq!(*given, [100.0, 2000.0]);
    assert!((reached[0] - 85.0).abs() < 0.1, "{reached:?}");
}
